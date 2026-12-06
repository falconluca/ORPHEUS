//! Generic room-authoritative pets (`STUStatescriptStatePet`) and projectile
//! impact deployables (`ImpactSpawn` / `m_49CBA3BC`) driven directly by retail
//! 1.74 entity definitions and StateScript graphs.

use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

mod amplification;
mod companion;
mod fuse;
mod motion;
mod proximity;
mod receivers;
mod remote_control;
#[cfg(test)]
mod ownership;
mod sight_queries;
#[cfg(test)]
mod barrier_tests;
#[cfg(test)]
mod pet_model_attachment;
#[cfg(test)]
mod pet_visibility;

use bevy_ecs::entity::Entity;
use indexmap::IndexMap;
use serde_json::Value as Json;

use super::{RoomScriptRequest, RoomScriptRequests, RoomSimulation, RoomSpatialFrame, Stun, Vec3};
use crate::{
    game_body::yaw_rotation,
    game_projectiles::ImpactSpawn,
    match_scene::{HERO_BIT, team_filter_component},
    script_expr::{self, EmptyContext, EntityRelation, SpatialCandidate, valid_entity},
    script_graph::{GraphStore, asset_guid, graph_asset_index},
    script_init::{
        Component, MAX_INIT_WORK, PlayScript, ReportedShot, RoomMessage, Site,
        World as ScriptWorld,
    },
    script_wire::{Value, Variables},
    vitals::{Death, Vitals},
    world::{Create, EntityUpdate, GAME_MODE_ENTITY, Movement, Operation},
};

#[cfg(test)]
use crate::script_init::Root;

const FIRST_PET_WIRE: u32 = 0xc008_0000;
const PET_WIRE_SPAN: u32 = 0x0008_0000;
const FIRST_DEPLOYABLE_WIRE: u32 = 0xc010_0000;
const DEPLOYABLE_WIRE_SPAN: u32 = 0x0008_0000;
const MAX_DEPLOYABLES_PER_OWNER: usize = 24;
const SCRIPTLESS_DEPLOYABLE_TICKS: u32 = 62 * 20; // 20s default lifetime when no script expires it
const SCRIPTED_DEPLOYABLE_MAX_TICKS: u32 = 62 * 600; // 10m safety cap so permanent deployables stay active until destroyed/replaced
const SHARED_STUN_GRAPH: u32 = 0x224e;
const STUN_DURATION_VAR: u64 = 0x0d80_0000_0000_00d7;

static NEXT_PET_WIRE: AtomicU32 = AtomicU32::new(0);
static NEXT_DEPLOYABLE_WIRE: AtomicU32 = AtomicU32::new(0);

pub(crate) fn next_pet_wire_id() -> u32 {
    let seq = NEXT_PET_WIRE.fetch_add(1, Ordering::Relaxed) % PET_WIRE_SPAN;
    FIRST_PET_WIRE | seq
}

#[cfg(test)]
fn trace_pet_motion(tick: u32) -> bool {
    let Ok(spec) = std::env::var("ORPHEUS_PET_MOTION_TRACE") else { return false };
    if let Some((start, end)) = spec.split_once(':') {
        return start.parse::<u32>().ok().zip(end.parse::<u32>().ok())
            .is_some_and(|(start, end)| (start..=end).contains(&tick));
    }
    tick % 32 == 0
}

fn next_deployable_wire_id() -> u32 {
    let seq = NEXT_DEPLOYABLE_WIRE.fetch_add(1, Ordering::Relaxed) % DEPLOYABLE_WIRE_SPAN;
    FIRST_DEPLOYABLE_WIRE | seq
}

/// Extract an authored stun duration in simulation ticks from a `PlayScript`
/// invocation targeting the retail shared stun control graph (`0x224E`).
pub(crate) fn extract_play_script_stun_ticks(
    graphs: &GraphStore,
    request: &PlayScript,
) -> Option<u32> {
    if request.graph != SHARED_STUN_GRAPH {
        return None;
    }
    let override_seconds = request
        .overrides
        .iter()
        .find(|(id, _)| *id == STUN_DURATION_VAR)
        .and_then(|(_, val)| match *val {
            Value::Float(v) => Some(v),
            Value::Integer(v) => Some(v as f64),
            _ => None,
        });
    let seconds = override_seconds.or_else(|| {
        let entries = graphs
            .graph(SHARED_STUN_GRAPH)?
            .fields
            .get("m_publicSchema")?
            .get("m_entries")?
            .as_array()?;
        let row = entries
            .iter()
            .find(|row| row.get("m_0D09D2D9").and_then(asset_guid) == Some(STUN_DURATION_VAR))?;
        let val = script_expr::evaluate(row.get("m_value")?, &mut EmptyContext).ok()?;
        match val {
            Value::Float(v) => Some(v),
            Value::Integer(v) => Some(v as f64),
            _ => None,
        }
    })?;
    Stun::from_seconds(seconds).map(|stun| stun.ticks)
}

pub(super) struct RoomPet {
    /// The summoned character definition declares a pet owner and a mover.
    pub(super) summoned_character: bool,
    /// Native mover presence is independent of AI/summon/possession policy.
    has_character_mover: bool,
    pub(super) owner_component: bool,
    /// Captured authored ownership; creator/credit remains `owner`.
    authored_owner: Option<u32>,
    /// A freely placed pet has a script pose or its own character mover.
    world_movement: bool,
    hidden_by_script: bool,
    script_velocity: Vec3,
    script_pitch: i32,
    /// Presentation retains the native live bone frame; physics remains world-space.
    relative_model_pose: Option<Movement>,
    /// Initial named-bone presentation; authoritative physics stays world-space.
    spawn_model_pose: Option<Movement>,
    pub(super) owner: u32,
    pub(super) ecs_entity: Entity,
    pub(super) team: u8,
    pub(super) definition: u64,
    receiver: Option<Arc<receivers::ReceiverShape>>,
    pub(super) attach: Option<u32>,
    pub(super) local_offset: Option<Vec3>,
    pub(super) position: Vec3,
    pub(super) yaw: i32,
    pub(super) vitals: Option<Vitals>,
    pub(super) create_components: (bool, bool),
    pub(super) published_movement: bool,
    /// Solid world obstacle (e.g. Mei Ice Wall pillar) that blocks movement & shots for both teams.
    pub(super) solid_wall: bool,
    projected_graph: Option<u32>,
    /// Autonomous combat turret / companion (Torbjörn Turret / Ashe B.O.B.) fire cooldown in ticks.
    pub(super) ai_fire_cooldown: u16,
    companion: Option<companion::Companion>,
    control_mover: Option<crate::mover::Mover>,
    pub(super) component: Option<Component>,
    pub(super) world: Option<DeployableWorld>,
}

impl RoomPet {
    pub(super) fn pet_owner(&self) -> Option<u32> {
        self.owner_component.then_some(self.authored_owner.unwrap_or(self.owner))
    }

    fn advance_script_motion(&mut self, dt: f64) {
        if self.attach.is_some() || self.summoned_character || self.control_mover.is_some() {
            return;
        }
        let Some((component, world)) = self.component.as_ref().zip(self.world.as_mut()) else {
            return;
        };
        let Some(snapshot) = component.snapshot() else { return };
        let active: Vec<_> = snapshot.instances.iter().flat_map(|(&instance, state)| {
            let graph = state.graph;
            state.states.iter().filter(|(_, state)| state.active)
                .map(move |(&raw, state)| (instance, graph, raw, state.kind))
        }).collect();
        #[cfg(test)]
        if trace_pet_motion(world.tick) {
            let controls: Vec<_> = active.iter().filter_map(|(instance, graph, raw, kind)| {
                let node = world.graphs.graph(*graph)?.state(usize::from(*raw))?;
                Some((*instance, format!("{graph:04X}"), node.pos, node.class.clone(), *kind))
            }).collect();
            eprintln!("pet motion frame={} at {:?} hidden={} moving={} controls={controls:?}",
                world.tick, self.position, self.hidden_by_script, self.world_movement);
        }
        let mut hidden = false;
        let mut velocity = None;
        let mut position = None;
        let mut facing = None;
        let mut relative_model_pose = None;
        for (instance, graph, raw, kind) in active {
            let Some(node) = world.graphs.graph(graph).and_then(|graph| graph.state(usize::from(raw))) else {
                continue;
            };
            let hides_model = node.class == "STU_33A46033";
            let config = node.field("m_7E42F868").cloned().unwrap_or(Json::Null);
            let direction = node.field("m_direction").cloned().unwrap_or(Json::Null);
            let speed = node.field("m_speed").cloned().unwrap_or(Json::Null);
            let reference = node.field("m_3E3E203A").cloned().unwrap_or(Json::Null);
            let bone = node.field("m_888BCD8B").cloned().unwrap_or(Json::Null);
            let offset = node.field("m_4B679A9F").cloned().unwrap_or(Json::Null);
            let target = node.field("m_target").cloned().unwrap_or(Json::Null);
            let point = node.field("m_BD2A95EE").cloned().unwrap_or(Json::Null);
            let yaw = node.field("m_E3779CD0").cloned().unwrap_or(Json::Null);
            let pitch = node.field("m_C0EDD7EC").cloned().unwrap_or(Json::Null);
            let class = node.class.clone();
            if hides_model {
                hidden |= component.evaluate_state_config(instance, raw, &config, world)
                    .is_ok_and(|value| script_expr::truthy(&value));
            }
            if class == "STU_72DDE005" {
                // Native D30200 supplies a zero vector for a missing offset and
                // resolves the named bone before the model-to-world transform.
                let offset = if offset.is_null() { Some([0.0; 3]) } else {
                    match component.evaluate_state_config(instance, raw, &offset, world) {
                        Ok(Value::Vector(value)) if value.iter().all(|v| v.is_finite()) => Some(value),
                        _ => None,
                    }
                };
                let bone = if bone.is_null() { Some(0) } else {
                    match component.evaluate_state_config(instance, raw, &bone, world) {
                        Ok(Value::Asset(value)) if value == 0 || value >> 48 == 0x0880 => Some(value),
                        Ok(Value::Null) => Some(0),
                        _ => None,
                    }
                };
                if let (Ok(Value::Entity(reference)), Some(offset), Some(bone)) = (
                    component.evaluate_state_config(instance, raw, &reference, world), offset, bone,
                ) {
                    if let Some(point) = world.body_bone_point(reference, bone, offset) {
                        position = Some(point);
                        facing = world.forward(reference).and_then(crate::facing::angles);
                        relative_model_pose = Some(Movement {
                            position: offset,
                            parent: Some((reference, bone as u32)),
                            ..Movement::default()
                        });
                        #[cfg(test)] if trace_pet_motion(world.tick) {
                            eprintln!("pet relative frame={} graph={graph:04X} raw={raw} reference={reference:08X} bone={bone:016X} offset={offset:?} result={position:?}",world.tick);
                        }
                    }
                }
            }
            if class == "STU_FA98335E"
                && component.evaluate_state_config(instance, raw, &target, world)
                    .is_ok_and(|target| target == Value::Entity(world.entity))
            {
                if let Ok(Value::Vector(point)) = component.evaluate_state_config(instance, raw, &point, world) {
                    position = Some(point).filter(|point| point.iter().all(|axis| axis.is_finite()));
                    if position.is_some() { relative_model_pose = None; }
                    #[cfg(test)] if trace_pet_motion(world.tick) {
                        eprintln!("pet absolute frame={} graph={graph:04X} raw={raw} point={point:?}",world.tick);
                    }
                }
                if let (Ok(yaw), Ok(pitch)) = (
                    component.evaluate_state_config(instance, raw, &yaw, world),
                    component.evaluate_state_config(instance, raw, &pitch, world),
                ) {
                    let yaw = script_expr::to_float(&yaw);
                    let pitch = script_expr::to_float(&pitch);
                    if yaw.is_finite() && pitch.is_finite() {
                        let units = 65_536.0 / 360.0;
                        facing = Some([(yaw * units).round_ties_even() as i32,
                            (-pitch * units).round_ties_even() as i32]);
                    }
                }
            }
            if matches!(kind, crate::script_init::StateKind::KinematicsControl { mode: 7 }) {
                if let Ok(Value::Vector(direction)) = component.evaluate_state_config(instance, raw, &direction, world) {
                    if let Ok(speed) = component.evaluate_state_config(instance, raw, &speed, world) {
                        let speed = script_expr::to_float(&speed);
                        let length = crate::static_ray::norm(direction);
                        if speed.is_finite() && speed > 0.0 && length.is_finite() && length > 0.0001 {
                            velocity = Some(direction.map(|axis| axis * speed / length));
                        }
                    }
                }
            }
        }
        #[cfg(test)] if trace_pet_motion(world.tick) {
            eprintln!("pet motion resolved frame={} before={:?} world={:?} character={:?} placement={position:?} facing={facing:?} velocity={velocity:?} hidden={hidden} dt={dt}",world.tick,self.position,world.position,world.character_pose);
        }
        // Placement can end before flight becomes visible. Preserve its last
        // authored pose through that transition; following the creator requires
        // an active attachment/position control, including while hidden.
        if let Some(position) = position {
            self.position = position;
            self.world_movement = true;
            self.published_movement = true;
        }
        if let Some([yaw, pitch]) = facing {
            self.yaw = yaw;
            self.script_pitch = pitch;
        }
        // A hidden Create may omit its transform. A stationary pet still
        // needs its admitted authored pose when the hide control releases.
        if self.hidden_by_script && !hidden && self.world_movement {
            self.published_movement = true;
        }
        self.hidden_by_script = hidden;
        self.relative_model_pose = relative_model_pose;
        self.script_velocity = [0.0; 3];
        if let Some(velocity) = velocity.filter(|_| !hidden) {
            self.relative_model_pose = None;
            self.script_velocity = velocity;
            self.world_movement = true;
            self.published_movement = true;
            self.position = std::array::from_fn(|i| self.position[i] + velocity[i] * dt);
            if let Some([yaw, pitch]) = crate::facing::angles(velocity) {
                self.yaw = yaw;
                self.script_pitch = pitch;
            }
        }
        world.position = self.position;
        world.character_pose = Some((Movement {
            position: self.position, yaw: self.yaw, pitch: self.script_pitch,
            body_pitch: self.script_pitch, velocity: self.script_velocity,
            ..Movement::default()
        }, 0.0));
        #[cfg(test)] if trace_pet_motion(world.tick) {
            eprintln!("pet motion integrated frame={} position={:?} velocity={:?}",world.tick,self.position,self.script_velocity);
        }
    }

    fn presentation_movement(&self) -> Movement {
        self.control_mover.as_ref().map(|mover| mover.pose())
            .or_else(|| self.companion.as_ref().and_then(|c| c.pose()))
            .or(self.relative_model_pose)
            .or(self.spawn_model_pose)
            .unwrap_or(Movement {
                position: self.position,
                yaw: self.yaw,
                pitch: self.script_pitch,
                body_pitch: self.script_pitch,
                velocity: self.script_velocity,
                ..Movement::default()
            })
    }

    fn create(&self, wire: u32) -> Option<EntityUpdate> {
        let mut update = entity_create_update_ext(
            wire, self.team, HERO_BIT, self.definition, self.attach, self.position,
            self.yaw, self.local_offset, self.vitals.as_ref(), self.create_components,
            self.pet_owner(), self.world_movement && !self.hidden_by_script,
        )?;
        if self.attach.is_none() && (!self.world_movement || self.hidden_by_script) {
            if let Some(Operation::Create(create)) = &mut update.operation {
                create.flags &= !(crate::world::WITH_TRANSFORM | crate::world::WITH_SCALE);
            }
        }
        if self.attach.is_none() && self.world_movement && !self.hidden_by_script {
            update.movement = Some(self.presentation_movement());
        }
        if self.has_character_mover {
            if let Some(Operation::Create(create)) = &mut update.operation {
                // A character's initial mover state belongs to its creation
                // record. The separate movement channel carries later poses.
                create.movement = update.movement;
            }
        }
        if let Some(pose) = self.relative_model_pose.or(self.spawn_model_pose)
            .filter(|_| !self.hidden_by_script) {
            if let Some(Operation::Create(create)) = &mut update.operation {
                create.position = pose.position.map(|axis| axis as f32);
                create.rotation = [0.0, 0.0, 0.0, 1.0];
                create.movement_parent = pose.parent.map(|(entity, _)| entity);
                create.movement = Some(pose);
            }
        }
        if let Some(Operation::Create(create)) = &mut update.operation {
            if create.movement.is_some() {
                // All embedded poses use the room packet's clock. The fixed
                // create reference is FFFFFFFF; its default one-tick delta
                // would otherwise date an attached pet at FFFFFFFE.
                create.frame_lead = Some(0);
            }
        }
        Some(update)
    }
}

fn resolve_entity_vitals(
    graphs: Option<&GraphStore>,
    definition: u64,
    max_health: Option<f64>,
) -> (Option<Vitals>, bool) {
    if let Some(pools) = graphs
        .and_then(|g| {
            g.entity_body(definition)
                .or_else(|| g.bodies().get(&definition))
        })
        .and_then(|body| {
            crate::game_pools::authored_pools(graphs?, body)
                .ok()
                .flatten()
        })
        .filter(|pools| pools.total() > 0.0)
    {
        return (Some(pools.vitals()), true);
    }
    (
        max_health
            .filter(|hp| hp.is_finite() && *hp > 0.0)
            .map(|hp| Vitals::new(hp, 0.0, 0.0)),
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn start_entity_vm(
    graphs: Arc<GraphStore>,
    mode: u64,
    entity: u32,
    owner: u32,
    pet_owner: Option<u32>,
    team: u8,
    definition: u64,
    position: Vec3,
    creation_pose: Option<(Movement,f64)>,
    tick: u32,
    spatial_frame: Option<Arc<RoomSpatialFrame>>,
    vitals: Option<&Vitals>,
    extra_graph: Option<u64>,
    allow_empty: bool,
) -> (Option<Component>, Option<DeployableWorld>) {
    let body = graphs
        .entity_body(definition)
        .or_else(|| graphs.bodies().get(&definition));
    let character = body.is_some_and(|body| {
        body.pet_component_absent == Some(false) && (body.ai_association.is_some() || body.character_mover)
    });
    let projectile = graphs.persistent_projectile(definition);
    let scene_pet = projectile.is_some_and(|tpl| tpl.components.contains("STUPetComponent"));
    let fused = projectile.and_then(|tpl| fuse::script(&graphs, tpl)).is_some();
    let impact_script = super::projectile_controllers::has_termination_script(&graphs, definition);
    let Ok(roots) = body.map(crate::script_init::body_roots)
        .or_else(|| projectile.map(|p| crate::script_init::roots_from_bindings(&p.graphs)))
        .transpose() else {
        return (None, None);
    };
    let mut roots = roots.unwrap_or_default();
    roots.retain(|root| graphs.graph(root.graph).is_some());
    let played = extra_graph.and_then(graph_asset_index).filter(|g| graphs.graph(*g).is_some());
    if roots.is_empty() && !allow_empty && played.is_none() {
        return (None, None);
    }
    // Health-driven model controls run during initialization as well as damage.
    // Publish the host pools for every health-bearing entity, including barriers.
    let initial = vitals.map(|hp| Variables::from([
            (crate::script_init::OWNER_HEALTH, Value::Float(hp.total())),
            (crate::script_init::HUD_HEALTH, Value::Float(hp.total())),
            (crate::script_init::HUD_MAX_HEALTH, Value::Float(hp.maximum())),
            // Native entity max-health value consumed by authored damage ratios.
            (1762, Value::Float(hp.maximum())),
        ])).unwrap_or_default();
    let mut world = DeployableWorld {
        graphs: Arc::clone(&graphs),
        mode,
        entity,
        owner,
        pet_owner,
        team,
        definition,
        position,
        tick,
        character_pose: creation_pose,
        projectile_pose: None,
        pending_pets: BTreeSet::new(),
        active_auras: IndexMap::new(),
        combat_mods: IndexMap::new(),
        projectile_amplification: None,
        projectile_combat_owner: None,
        spatial_frame: spatial_frame.clone(),
        own_health: vitals.map(super::ActorHealthSnapshot::from_vitals),
        script_pools: (vitals.is_none() && projectile.is_some_and(|p| p.components.contains("STUHealthComponent")))
            .then(Vitals::empty),
        retire_requested: false,
        controlled_flight: fused || impact_script,
        reference_source: projectile.filter(|p| p.components.contains("STUProjectileVisualComponent"))
            .and_then(|_| spatial_frame.as_deref()?.script_targets.get(&owner))
            .map(|actor| (owner, actor.script_state.clone())),
        controlled_by: None,
        target_tag_effects: Default::default(),
        script_requests: RoomScriptRequests::default(),
    };
    match Component::start_with_public_schema_policy(
        graphs,
        entity,
        initial,
        roots,
        tick,
        &mut world,
        (MAX_INIT_WORK, !character && !scene_pet && !fused && !impact_script),
    ) {
        Ok(mut started) => {
            if let Some(graph) = played {
                let caller=Site {entity: owner, instance: 0, graph, node: None};
                let effect = PlayScript {source: owner, graph, policy: 2, auto_retire: false, parameters: Vec::new(), overrides: Vec::new()};
                if started.receive_play_script(caller, &effect, &mut world).is_err() { return (None, None); }
            }
            (Some(started), Some(world))
        }
        Err(error) => {
            if cfg!(test) && std::env::var_os("ORPHEUS_TRACE_PROJECTILE_VM").is_some() {
                eprintln!("projectile {definition:016X} start: {error:?}");
            }
            (None, None)
        }
    }
}

/// CASC-verified (`0x0400` entity blueprint) support for Mirror components:
/// `(has_target_tag_filter_26, has_health_51)`.
///
/// Only entities verified to carry these components in retail 1.74 CASC may
/// receive them on `Create` so we never trigger a Mirror deserialization crash
/// while ensuring all barriers, turrets, and companions receive friendly blue
/// team coloring (component 26) and health bars (component 51).
fn casc_verified_entity_components(definition: u64, authored_body_vitals: bool) -> (bool, bool) {
    if authored_body_vitals {
        return (true, true);
    }
    match definition {
        // Barriers & destructible turrets/companions verified with STUTargetTagComponent + STUHealthComponent:
        0x0400_0000_0000_0932 // Mei Ice Wall pillar
        | 0x0400_0000_0000_011a // Reinhardt Barrier Field
        | 0x0400_0000_0000_2284 // Brigitte Barrier Shield
        | 0x0400_0000_0000_2d25 // Sigma Experimental Barrier
        | 0x0400_0000_0000_26b0 // Symmetra Photon Barrier
        | 0x0400_0000_0000_1941 // Barrier / Shield Pet
        | 0x0400_0000_0000_03da // Torbjörn Turret
        | 0x0400_0000_0000_13f4 // Torbjörn Turret
        | 0x0400_0000_0000_0223 // Symmetra Pet / Teleporter
        | 0x0400_0000_0000_2533 // Ashe Dynamite
        => (true, true),
        // Entities verified with STUTargetTagComponent (26) only (no component 51):
        0x0400_0000_0000_090b // Mei Cryo-Freeze
        | 0x0400_0000_0000_1846 // Orisa Barrier
        | 0x0400_0000_0000_2902 // Torbjörn Thrown Turret
        | 0x0400_0000_0000_2b61
        | 0x0400_0000_0000_3d10 // Companion Pet
        => (true, false),
        _ => (false, false),
    }
}

#[allow(clippy::too_many_arguments)]
fn entity_create_update_ext(
    wire: u32,
    team: u8,
    actor_flags: u64,
    definition: u64,
    attach: Option<u32>,
    position: Vec3,
    yaw: i32,
    local_offset: Option<Vec3>,
    vitals: Option<&Vitals>,
    supported: (bool, bool),
    pet_owner: Option<u32>,
    with_movement: bool,
) -> Option<EntityUpdate> {
    if definition >> 48 != 0x0400 || !position.into_iter().all(f64::is_finite) {
        return None;
    }
    let mut components = Vec::new();
    let (has_filter_26, has_health_51) = supported;
    if has_filter_26 {
        components.push(team_filter_component(team, actor_flags).ok()?);
    }
    if has_health_51 {
        if let Some(vitals) = vitals {
            components.push(vitals.component());
        }
    }
    if let Some(owner) = pet_owner {
        components.push(crate::world::Component {
            index: 72,
            fields: vec![Some(crate::world::ComponentValue::Entity(owner))],
        });
    }
    let mut create = Create::new(definition, components);
    let mut update_movement = None;
    if let Some(parent) = attach {
        create.movement_parent = Some(parent);
        let offset = local_offset
            .filter(|v| v.iter().all(|a| a.is_finite()))
            .unwrap_or([0.0; 3]);
        // Attached pets (e.g. Reinhardt/Brigitte barriers) use local transforms
        // relative to `movement_parent`: setting world `yaw` here double-rotates
        // the shield (180° backwards when facing South).
        create.position = offset.map(|v| v as f32);
        create.rotation = [0.0, 0.0, 0.0, 1.0];
        create.movement = Some(Movement {
            flags: 0,
            position: offset,
            yaw: 0,
            ..Movement::default()
        });
    } else {
        create.position = position.map(|v| v as f32);
        create.rotation = yaw_rotation(f64::from(yaw));
        if with_movement {
            update_movement = Some(Movement {
                flags: 0,
                position,
                yaw,
                ..Movement::default()
            });
        }
    }
    Some(EntityUpdate {
        entity: wire,
        operation: Some(Operation::Create(Box::new(create))),
        movement: update_movement,
        ..EntityUpdate::default()
    })
}

fn take_entity_health(wire: u32, vitals: &mut Vitals, wire_vitals: bool) -> Option<EntityUpdate> {
    if !wire_vitals {
        vitals.clear_changed();
        return None;
    }
    let health = vitals.take_cumulative_update()?;
    Some(EntityUpdate {
        entity: wire,
        operation: Some(Operation::Update(vec![health])),
        ..EntityUpdate::default()
    })
}

pub(super) struct DeployableWorld {
    graphs: Arc<GraphStore>,
    mode: u64,
    entity: u32,
    owner: u32,
    pet_owner: Option<u32>,
    team: u8,
    definition: u64,
    position: Vec3,
    tick: u32,
    character_pose: Option<(Movement, f64)>,
    projectile_pose: Option<Movement>,
    pending_pets: BTreeSet<u32>,
    active_auras: IndexMap<Site, (Vec<u32>, u64)>,
    combat_mods: IndexMap<Site, crate::script_init::CombatModEntry>,
    projectile_amplification: Option<Arc<crate::game_hitscan::RayAmplification>>,
    projectile_combat_owner: Option<u32>,
    spatial_frame: Option<Arc<RoomSpatialFrame>>,
    own_health: Option<super::ActorHealthSnapshot>,
    script_pools: Option<Vitals>,
    retire_requested: bool,
    pub(super) controlled_flight: bool,
    reference_source: Option<(u32, crate::script_entity_state::EntityScriptState)>,
    pub(super) controlled_by: Option<u32>,
    target_tag_effects: crate::script_init::TargetTagEffects,
    script_requests: RoomScriptRequests,
}

impl ScriptWorld for DeployableWorld {
    fn set_combat_mod(&mut self, site: Site, entry: Option<crate::script_init::CombatModEntry>) -> bool {
        if site.entity != self.entity { return false; }
        if let Some(entry) = entry { self.combat_mods.insert(site, entry); }
        else { self.combat_mods.shift_remove(&site); }
        true
    }

    fn room_body_generation(&self, wire: u32) -> Option<u64> {
        self.spatial_frame.as_deref()?.body_generation(wire)
    }

    fn set_target_tag_effect(&mut self,site:Site,effect:crate::script_init::TargetTagEffect,active:bool)->bool {
        if site.entity!=self.entity {return false;}
        if effect.entity!=self.entity {
            return !active || self.spatial_frame.as_deref()
                .and_then(|frame|frame.body_generation(effect.entity)).is_some();
        }
        self.target_tag_effects.apply(effect,active)
    }
    fn request_corpse_retirement(&mut self, site: Site, entity: u32, _phase_exit: bool) -> bool {
        if site.entity != self.entity || entity != self.entity { return false; }
        self.retire_requested = true;
        #[cfg(test)]
        if std::env::var_os("ORPHEUS_TRACE_PROJECTILE_VM").is_some() {
            eprintln!("entity {:08x} requested script retirement at frame{} from{:04x}:{:?} pools{:?}",
                self.entity,self.tick,site.graph,site.node,self.own_health.map(|hp|(hp.total,hp.max_total)));
        }
        true
    }
    fn add_health_pool(&mut self, site: Site, kind: crate::vitals::PoolKind, maximum: f64, current: f64) -> Option<u32> {
        (site.entity == self.entity).then_some(())?;
        self.script_pools.as_mut()?.add_pool(kind, maximum, current)
    }

    fn health_pool_current(&self, site: Site, pool: u32) -> Option<f64> {
        (site.entity == self.entity).then_some(())?;
        self.script_pools.as_ref()?.pool_current(pool)
    }

    fn remove_health_pool(&mut self, site: Site, pool: u32) -> Option<f64> {
        (site.entity == self.entity).then_some(())?;
        self.script_pools.as_mut()?.remove_pool(pool)
    }

    fn admits_generic_player_runtime(&self, site: Site) -> bool {
        site.entity == self.entity
    }

    fn native_model_animation_lifecycle(&self, site: Site) -> bool {
        site.entity == self.entity && self.graphs.persistent_projectile(self.definition)
            .is_some_and(|template| template.components.contains("STUModelComponent"))
    }

    fn accepts_client_self_message(&self, site: Site, topic: u64) -> bool {
        site.entity == self.entity && !self.graphs.has_server_message_receiver(topic)
    }

    fn entity_variable(&mut self, entity: u32, id: u32) -> Option<Value> {
        if let Some((source, state)) = &self.reference_source {
            if *source == entity { return state.read(id); }
        }
        if entity == GAME_MODE_ENTITY {
            return self
                .graphs
                .mode_variables(self.mode)
                .map(|variables| variables.get(&id).copied().map_or(Value::Null, Value::from));
        }
        self.spatial_frame.as_deref()?.actor_variable(entity, id)
    }

    fn entity_ruleset(&mut self, site: Site, entity: u32, id: u32) -> Option<Value> {
        if site.entity != self.entity || entity != self.owner { return None; }
        let frame = self.spatial_frame.as_deref()?;
        let controller = frame.actor_controller(entity)?;
        let hero = *frame.controller_heroes.get(&controller)?;
        crate::body_ruleset::get(&self.graphs, self.mode, hero, crate::body_ruleset::ActorKind::Player, id)
    }

    fn known_position(&self, entity: u32) -> Option<[f64; 3]> {
        (entity == self.entity).then_some(self.position)
    }

    fn entity_velocity(&self, entity: u32) -> crate::script_expr::VelocityQuery {
        use crate::script_expr::VelocityQuery;
        if entity == 0 {
            return VelocityQuery::Unbound;
        }
        let velocity = if entity == self.entity {
            self.projectile_pose.map(|pose|pose.velocity)
                .or_else(||self.character_pose.map(|(pose, _)|pose.velocity))
        } else {
            self.spatial_frame.as_deref().and_then(|frame| frame.actor_velocity(entity))
        };
        velocity.map_or(VelocityQuery::Unavailable, VelocityQuery::Present)
    }

    fn set_cinematic_aim_lock(&mut self, site: Site, _active: bool) -> bool {
        // An independent character summon has no player camera. Its room
        // controller already holds the authored charge facing for this phase.
        site.entity == self.entity && self.character_pose.is_some()
    }

    fn set_captured_aim_lock(&mut self, site: Site, degrees: Option<[f64; 2]>) -> bool {
        if site.entity != self.entity {
            return false;
        }
        let Some((pose, _)) = self.character_pose.as_mut() else { return false };
        if let Some(degrees) = degrees {
            let Some([yaw, pitch]) = crate::linked_aim::unparented_lock(degrees) else { return false };
            pose.yaw = yaw;
            pose.pitch = pitch;
        }
        true
    }

    fn emit_contact_effect(&mut self, site: Site, source: u32, _resource: u64, targets: &[u32]) -> bool {
        site.entity == self.entity && source == self.entity
            && targets.iter().all(|&target| self.position(target).is_some())
    }

    fn body_scale(&mut self, site: Site, target:u32, value:&Value) -> Option<f64> {
        if site.entity != self.entity || (target != self.entity && self.spatial_frame.as_deref()?.actor_pose(target).is_none()) {
            return None;
        }
        match value {
            Value::Null => Some(1.0),
            value => Some(crate::script_expr::to_float(value)).filter(|s| s.is_finite() && *s>0.0),
        }
    }

    fn position(&mut self, entity: u32) -> Option<[f64; 3]> {
        if entity == self.entity {
            return Some(self.position);
        }
        self.spatial_frame
            .as_deref()?
            .actor_pose(entity)
            .map(|(pos, _)| pos)
    }

    fn body_hardpoint_frame(&self,entity:u32,hardpoint:u64)->Option<[f64;16]> {
        if let Some(frame)=self.spatial_frame.as_deref() {
            if frame.is_retired(entity) {return None;}
            if frame.actor_alive(entity) {
                return frame.actor_hardpoint_frame(&self.graphs,entity,hardpoint);
            }
        }
        if entity!=self.entity {return None;}
        let model=self.graphs.entity_body(self.definition).or_else(||self.graphs.bodies().get(&self.definition))?
            .model_geometry(0)?;
        let local=if hardpoint==0||!model.contains(&hardpoint) {crate::script_expr::IDENTITY_FRAME}
            else {model.reference_frame(hardpoint)?};
        crate::script_expr::body_space_frame(self.position,self.forward(self.entity),local)
    }

    fn body_hardpoint_fallback_position(&self, entity: u32, hardpoint: u64) -> Option<Vec3> {
        if let Some(frame) = self.spatial_frame.as_deref() {
            if frame.is_retired(entity) { return None; }
            if frame.actor_alive(entity) {
                return frame.actor_hardpoint_fallback_position(&self.graphs, entity, hardpoint);
            }
        }
        if entity != self.entity { return None; }
        super::hardpoint_position_fallback(&self.graphs, self.definition, hardpoint, self.position)
    }

    fn body_bone_point(&mut self, entity: u32, bone: u64, local: Vec3) -> Option<Vec3> {
        if let Some(frame) = self.spatial_frame.as_ref() {
            if frame.is_retired(entity) {
                return None;
            }
            if frame.actor_alive(entity) {
                return frame.actor_bone_point(&self.graphs, entity, bone, local);
            }
        }
        if entity != self.entity {
            return None;
        }
        let point = if bone == 0 {
            local
        } else {
            self.graphs
                .bone_reference_point(self.definition, 0, bone, local)?
        };
        // Before its first room frame only the spawn position is observable.
        crate::script_expr::body_space_point(self.position, None, point)
    }

    fn entity_exists(&self, entity: u32) -> Option<bool> {
        if entity == self.entity {
            return Some(true);
        }
        if entity == GAME_MODE_ENTITY {
            return Some(self.graphs.mode_variables(self.mode).is_some());
        }
        if valid_entity(entity)
            && self
                .spatial_frame
                .as_deref()
                .is_some_and(|frame| frame.candidates().iter().any(|c| c.entity == entity))
        {
            return Some(true);
        }
        None
    }

    fn entity_alive(&self, site: Site, entity: u32) -> bool {
        if site.entity != self.entity {
            return false;
        }
        entity == self.entity
            || self
                .spatial_frame
                .as_deref()
                .is_some_and(|frame| frame.candidates().iter().any(|c| c.entity == entity))
    }

    fn entity_team(&self, site: Site, entity: u32) -> Option<i8> {
        if site.entity != self.entity {
            return None;
        }
        if entity == self.entity {
            return i8::try_from(self.team).ok();
        }
        self.spatial_frame
            .as_deref()?
            .candidates()
            .iter()
            .find(|c| c.entity == entity)
            .and_then(|c| c.team)
            .and_then(|team| i8::try_from(team).ok())
    }

    fn entities_hostile(
        &self, site: Site, source: u32, target: u32, _option: bool,
    ) -> Option<bool> {
        if site.entity != self.entity { return None; }
        if !valid_entity(source) || !valid_entity(target) || source == target {
            return Some(false);
        }
        // The creator's team is published locally before a new pet enters the
        // room snapshot. A missing team on a captured living actor denotes FFA.
        let team_of = |entity| -> Option<Option<u8>> {
            if entity == self.entity { return Some(Some(self.team)); }
            let frame = self.spatial_frame.as_deref()?;
            frame.actor_alive(entity).then(|| frame.entity_team(entity))
        };
        let (source, target) = (team_of(source)?, team_of(target)?);
        Some(source.is_none() || target.is_none() || source != target)
    }

    fn entity_hero(&self, site: Site, entity: u32) -> Option<u64> {
        if site.entity != self.entity { return None; }
        if entity==self.entity {
            let body=self.graphs.entity_body(self.definition)?;
            return match &body.hero {
                None=>Some(0),
                Some(hero)=>crate::accounts::parse_guid(hero),
            };
        }
        self.spatial_frame.as_deref()?.actor_hero(entity)
    }

    fn entity_definition(&self, site: Site, entity: u32) -> Option<u64> {
        (site.entity == self.entity && entity == self.entity).then_some(self.definition)
    }

    fn creation_primary_possessor(&mut self,site:Site,entity:u32)->Option<u32> {
        if site.entity!=self.entity {return None;}
        if entity==0 {return Some(0);}
        if entity==self.entity {return Some(self.controlled_by.unwrap_or(0));}
        self.spatial_frame.as_deref()?.primary_possessor(entity)
    }

    fn related_entity(&mut self, site: Site, relation: EntityRelation, entity: u32) -> Option<u32> {
        if site.entity != self.entity {
            return None;
        }
        let controller = self
            .spatial_frame
            .as_deref()
            .and_then(|frame| frame.actor_controller(self.owner))
            .unwrap_or(0);
        match relation {
            EntityRelation::Participant => self.spatial_frame.as_deref()?.actor_participant(entity)
                .or_else(||(entity==self.entity).then_some(0)),

            EntityRelation::ScriptReferenceEntity if entity == self.entity =>
                Some(self.reference_source.as_ref().map_or(self.entity, |(source, _)| *source)),
            EntityRelation::ScriptOriginalSourceEntity if entity == self.entity =>
                Some(self.reference_source.as_ref().map_or(self.owner, |(source, _)| *source)),
            EntityRelation::AiControlEntity if entity == 0 || entity == self.entity || entity == self.owner => Some(0),
            EntityRelation::CreatorBody if entity == self.entity => Some(self.owner),
            EntityRelation::CurrentPossessor if entity == self.entity => Some(
                self.controlled_by.or_else(|| self.spatial_frame.as_deref()
                    .and_then(|frame| frame.actor_controller(entity))).unwrap_or(0)
            ),
            EntityRelation::CurrentPossessor if entity == self.owner => Some(controller),
            // F76C486C/CE2CF0 returns the raw component72 link. A controller
            // resolves its current body only through the separate 0AC15F78 query.
            EntityRelation::OwningController if entity == self.entity => Some(self.pet_owner.unwrap_or(0)),
            EntityRelation::PossessedBody if entity == 0 => Some(0),
            EntityRelation::PossessedBody if entity == controller => Some(
                if self.controlled_by == Some(controller) {self.entity} else {self.owner}),
            _ => None,
        }
    }

    fn body_on_fire(&mut self, site: Site, entity: u32) -> Option<crate::script_expr::OnFire> {
        (site.entity == self.entity && entity == self.entity)
            .then_some(crate::script_expr::OnFire::NoStats)
    }

    fn spatial_candidates(&self) -> Option<&[SpatialCandidate]> {
        self.spatial_frame
            .as_deref()
            .map(RoomSpatialFrame::candidates)
    }

    fn spatial_line_clear(&self, origin: [f64; 3], target: [f64; 3]) -> Option<bool> {
        self.spatial_frame.as_deref()?.line_clear(origin, target)
    }

    fn scene_filter_policy(
        &self,
        site: Site,
        filter: &Json,
    ) -> Option<crate::script_expr::SceneFilterPolicy> {
        use crate::script_expr::{FilterPredicate, FilterRelation, SceneFilterPolicy};
        if site.entity != self.entity || self.spatial_frame.is_none() {
            return None;
        }
        let team_mode = filter.get("m_66747E7D").and_then(Json::as_u64).unwrap_or(0);
        let hostile_flag = filter.get("m_89831602").and_then(Json::as_u64).unwrap_or(0);
        let relation = match (team_mode, hostile_flag) {
            (1, 0) => Some(FilterRelation::Friendly),
            (2, _) | (_, 1) => Some(FilterRelation::Hostile),
            (0, 0) => Some(FilterRelation::Any),
            _ => None,
        }?;
        let predicate = if filter.get("m_condition").is_none_or(Json::is_null) {
            FilterPredicate::None
        } else {
            FilterPredicate::Target
        };
        Some(SceneFilterPolicy {
            relation,
            predicate,
        })
    }

    fn entity_filter_flags(&self, site: Site, entity: u32) -> Option<u64> {
        if site.entity != self.entity { return None; }
        if entity == self.entity {
            return crate::match_scene::team_bit(self.team).ok();
        }
        self.spatial_frame.as_deref()?.actor_filter_flags(entity)
    }

    fn has_target_tag(&self,site:Site,entity:u32,tag:u64)->Option<bool> {
        if site.entity!=self.entity {return None;}
        if entity!=self.entity {
            return self.spatial_frame.as_deref()?.entity_facts()?.get(&entity)?.tags.presence(tag);
        }
        let local=self.target_tag_effects.presence(tag);
        if let Some(effect)=self.spatial_frame.as_deref()
            .map_or(local,|frame|frame.target_tag_override(entity,tag,local)) {return Some(effect);}
        Some(self.graphs.entity_body(self.definition)?.target_tags.as_ref()?.contains(&tag))
    }

    fn swept_tracked_targets(
        &mut self, site: Site, origin: u32, offset: Vec3, end: Option<Vec3>,
        local: bool, radius: f64, visible: bool, filter: &Json,
    ) -> Option<Vec<crate::script_init::TrackedTarget>> {
        if site.entity != self.entity || !radius.is_finite() || radius <= 0.0 { return None; }
        let frame = self.spatial_frame.as_deref()?;
        let pose = if origin == self.entity {
            frame.actor_pose(origin).unwrap_or((self.position, [0, 0]))
        } else if origin == 0 {
            ([0.; 3], [0, 0])
        } else {
            frame.actor_pose(origin)?
        };
        let point = |offset: Vec3| {
            let yaw = if local { f64::from(pose.1[0]) * std::f64::consts::TAU / 65536.0 } else { 0. };
            let (sin, cos) = yaw.sin_cos();
            [pose.0[0]+offset[0]*cos+offset[2]*sin, pose.0[1]+offset[1], pose.0[2]+offset[2]*cos-offset[0]*sin]
        };
        Some(frame.swept_body_targets(self.entity, Some(self.team), point(offset), end.map(point), radius, visible, filter))
    }

    fn tracked_targets(
        &mut self,
        site: Site,
        origin: u32,
        offset: [f64; 3],
        radius: f64,
        filter: &Json,
    ) -> Option<Vec<u32>> {
        if site.entity != self.entity || !radius.is_finite() || radius < 0.0 {
            return None;
        }
        let frame = self.spatial_frame.as_deref()?;
        let base = if origin == 0 {
            [0.0; 3]
        } else if origin == self.entity {
            self.position
        } else {
            frame
                .actor_pose(origin)
                .map(|(p, _)| p)
                .unwrap_or(self.position)
        };
        let center = [
            base[0] + offset[0],
            base[1] + offset[1],
            base[2] + offset[2],
        ];
        let team_mode = filter.get("m_66747E7D").and_then(Json::as_u64).unwrap_or(0);
        let hostile_flag = filter.get("m_89831602").and_then(Json::as_u64).unwrap_or(0);
        let relation = match (team_mode, hostile_flag) {
            (1, 0) => 1u64,
            (2, _) | (_, 1) => 2u64,
            _ => 0u64,
        };
        let mut hits = Vec::new();
        for candidate in frame.candidates() {
            let team_ok = match relation {
                1 => candidate.team == Some(self.team),
                2 => candidate.team != Some(self.team),
                _ => true,
            };
            if !team_ok {
                continue;
            }
            let cap_r = 0.45;
            let cap_a = [
                candidate.position[0],
                candidate.position[1] + cap_r,
                candidate.position[2],
            ];
            let cap_b = [
                candidate.position[0],
                candidate.position[1] + 1.45,
                candidate.position[2],
            ];
            if crate::static_ray::segment_distance(center, cap_a, cap_b) <= radius + cap_r {
                hits.push(candidate.entity);
            }
        }
        Some(hits)
    }

    fn queue_health_change(&mut self, site: Site, target: u32, delta: f64) -> bool {
        self.queue_modify_health(site, target, delta, None)
    }

    fn queue_health_changes(&mut self, site: Site, changes: &[(u32, f64)]) -> bool {
        if site.entity != self.entity {
            return false;
        }
        let mut any = false;
        for &(target, delta) in changes {
            any |= self.queue_modify_health(site, target, delta, None);
        }
        any
    }

    fn queue_modify_health(
        &mut self,
        site: Site,
        target: u32,
        delta: f64,
        impulse: Option<[f64; 3]>,
    ) -> bool {
        self.queue_modify_health_with_meta(
            site,
            target,
            delta,
            impulse,
            None,
            crate::script_init::HitTags::EMPTY,
        )
    }

    fn queue_modify_health_with_meta(
        &mut self,
        site: Site,
        target: u32,
        delta: f64,
        impulse: Option<[f64; 3]>,
        loadout: Option<u64>,
        tags: crate::script_init::HitTags,
    ) -> bool {
        if site.entity != self.entity || !delta.is_finite() {
            return false;
        }
        let Some(frame) = self.spatial_frame.as_deref() else {
            return false;
        };
        // Pet timeouts and voluntary removal change the pet's own health.
        // The room credits external contacts to the owner, who shares its team.
        if target == self.entity && impulse.is_none() && delta < 0.0 {
            return self.script_requests.queue_health_with_tags(frame, target, delta, tags);
        }
        let reflected=if let Some(wire)=self.projectile_combat_owner {
            let Some(actor)=frame.script_targets.get(&wire) else {return false;};
            Some(super::SampledBody{wire,entity:actor.entity})
        } else {None};
        let queued=if delta < 0.0 || (delta == 0.0 && impulse.is_some()) {
            self.script_requests.queue_contact_damage_with_meta(
                frame,
                self.tick,
                (-delta).max(0.0),
                loadout,
                tags,
                &[(target, impulse)],
            )
        } else if delta > 0.0 {
            self.script_requests.queue_health_with_tags(frame, target, delta, tags)
        } else {
            false
        };
        if queued {self.script_requests.capture_last_projectile_context(self.projectile_amplification.clone(),reflected);}
        queued
    }

    fn queue_modify_health_from(
        &mut self,
        site: Site,
        instigator: Option<u32>,
        target: u32,
        delta: f64,
        impulse: Option<[f64; 3]>,
        loadout: Option<u64>,
        tags: crate::script_init::HitTags,
    ) -> bool {
        let Some(instigator) = instigator.filter(|&source| source != site.entity) else {
            return self.queue_modify_health_with_meta(site, target, delta, impulse, loadout, tags);
        };
        let Some(frame)=self.spatial_frame.as_deref() else {return false;};
        let reflected=if let Some(wire)=self.projectile_combat_owner {
            let Some(actor)=frame.script_targets.get(&wire) else {return false;};
            Some(super::SampledBody{wire,entity:actor.entity})
        } else {None};
        let queued=site.entity == self.entity && self.script_requests.queue_modify_health_from(
            frame,reflected.map_or(instigator,|source|source.wire),self.tick,target,delta,impulse,loadout,tags,
        );
        if queued {self.script_requests.capture_last_projectile_context(self.projectile_amplification.clone(),reflected);}
        queued
    }

    fn send_message(&mut self,site:Site,target:u32,id:u64,parameters:&Variables)->bool {
        #[cfg(test)]
        if std::env::var_os("ORPHEUS_TEMPORARY_CONTROL_TRACE").is_some()
            && (0x13d..=0x13f).contains(&(id & 0xffff)) {
            eprintln!("pet message {:08x}->{target:08x} {id:016x} frame{} site{:04x}:{:?} params{parameters:?}",
                self.entity,self.tick,site.graph,site.node);
        }
        site.entity==self.entity && self.spatial_frame.as_deref().is_some_and(|frame|
            frame.is_retired(target) || self.script_requests.queue_authored_message(
                frame,target,RoomMessage{id,parameters:parameters.clone()}))
    }

    fn persistent_message_policy(&self, site: Site) -> Option<crate::script_init::PersistentMessagePolicy> {
        (site.entity == self.entity).then_some(crate::script_init::PersistentMessagePolicy::DEDICATED_SERVER)
    }

    fn persistent_message_identity(&self, entity: u32) -> Option<u64> {
        let frame = self.spatial_frame.as_deref()?;
        (!frame.is_retired(entity)).then(|| frame.body_generation(entity)).flatten()
    }

    fn publish_persistent_message(
        &mut self, site: Site, sender: crate::script_init::PersistentMessageSender,
    ) -> bool {
        (site.entity == self.entity) && sender.token.site == site
            && self.spatial_frame.as_deref().is_some_and(|frame|
                self.script_requests.publish_persistent_message(frame, sender))
    }

    fn clear_persistent_message(
        &mut self, site: Site, token: crate::script_init::PersistentMessageToken,
    ) -> bool {
        (site.entity == self.entity) && token.site == site
            && self.spatial_frame.as_deref().is_some_and(|frame|
                self.script_requests.clear_persistent_message(frame, token))
    }

    fn persistent_message_candidates(
        &self, site: Site, topic: u32, flags: u32,
    ) -> Option<Vec<crate::script_init::PersistentMessageSender>> {
        (site.entity == self.entity).then(|| self.spatial_frame.as_deref()
            .map(|frame| frame.message_state_candidates(site, topic, flags)).unwrap_or_default())
    }

    fn queue_room_message(&mut self, site: Site, target: u32, message: RoomMessage) -> bool {
        site.entity == self.entity
            && self
                .spatial_frame
                .as_deref()
                .is_some_and(|frame| self.script_requests.queue_message(frame, target, message))
    }

    fn spawn_pet(&mut self,site:Site,spawn:crate::script_init::PetSpawn)->Option<u32> {
        if site.entity!=self.entity {return None;}
        let native_pose=spawn.bone_local_offset(self).zip(spawn.attach).zip(spawn.bone)
            .map(|((position,parent),bone)|Movement {
                position,parent:Some((parent,bone as u32)),..Movement::default()
            });
        let frame=self.spatial_frame.as_deref()?;
        let pet_id=next_pet_wire_id();
        let direction=spawn.direction.or_else(||self.forward(self.entity));
        let yaw=direction.and_then(crate::facing::angles).map_or(0,|angles|angles[0]);
        let max_health=self.graphs.entity_body(spawn.definition)
            .and_then(|body|crate::game_pools::authored_pools(&self.graphs,body).ok().flatten())
            .map(|pools|pools.total()).filter(|hp|*hp>0.0);
        let local_offset=spawn.attach.and_then(|parent| {
            let (origin,_)=frame.actor_pose(parent)?;
            spawn.position.map(|point|std::array::from_fn(|axis|point[axis]-origin[axis]))
        });
        if !self.script_requests.queue_spawn_pet(frame,self.owner,pet_id,spawn.definition,
            spawn.attach,spawn.position,yaw,max_health,local_offset,spawn.owner,native_pose) {return None;}
        self.pending_pets.insert(pet_id);
        Some(pet_id)
    }

    fn set_target_aura(
        &mut self, site: Site, targets: &[u32], effect: u64, _param: Option<f64>,
        parameters: &Variables, _elapsed_ms: u64,
    ) -> bool {
        if site.entity != self.entity { return false; }
        let Some(frame) = self.spatial_frame.as_deref() else { return false; };
        let previous = self.active_auras.get(&site).cloned().unwrap_or_default();
        for &target in &previous.0 {
            if previous.1 != effect || !targets.contains(&target) {
                self.script_requests.queue_detach_aura_status(frame, target, site, previous.1);
            }
        }
        for &target in targets {
            if valid_entity(target) && (previous.1 != effect || !previous.0.contains(&target)) {
                let queued = self.script_requests.queue_attach_aura_status(frame, target, site, effect, parameters.clone());
                #[cfg(test)]
                if std::env::var_os("ORPHEUS_TRACE_ENTITY_SIGHT").is_some() {
                    eprintln!("AURA queue {site:?} target{target:08X} effect{effect:016X} accepted{queued}");
                }
                let _ = queued;
            }
        }
        if targets.is_empty() { self.active_auras.shift_remove(&site); }
        else { self.active_auras.insert(site, (targets.to_vec(), effect)); }
        true
    }

    fn play_script(&mut self, site: Site, target: u32, request: PlayScript) -> bool {
        if site.entity != self.entity {
            return false;
        }
        if self.pending_pets.contains(&target) {
            return self.spatial_frame.as_deref().is_some_and(|frame|
                self.script_requests.queue_pet_script(frame,site,target,request));
        }
        if target != self.entity && valid_entity(target) {
            if self.controlled_flight {
                return self.spatial_frame.as_deref().is_some_and(|frame|
                    self.script_requests.queue_play_script(frame, site, target, request));
            }
            if let Some(ticks) = extract_play_script_stun_ticks(&self.graphs, &request) {
                if let Some(frame) = self.spatial_frame.as_deref() {
                    let _ = self.script_requests.queue_stun(frame, target, ticks);
                }
            }
        }
        self.graphs.is_client_only_graph(request.graph)
            || self.graphs.graph(request.graph).is_some()
    }

    fn forward(&self, entity: u32) -> Option<[f64; 3]> {
        if entity == self.entity {
            if let Some(pose) = self.projectile_pose {
                return Some(crate::game_hitscan::direction_for_angles(pose.yaw,pose.pitch));
            }
            if let Some((pose, _)) = self.character_pose {
                return Some(crate::game_hitscan::direction_for_angles(pose.yaw, pose.pitch));
            }
            if let Some(frame) = self.spatial_frame.as_deref() {
                if let Some(target) = frame.candidates().iter().find(|c| {
                    c.entity != self.entity && c.entity != self.owner && c.team != Some(self.team)
                }) {
                    let dx = target.position[0] - self.position[0];
                    let dy = (target.position[1] + 1.0) - (self.position[1] + 0.8);
                    let dz = target.position[2] - self.position[2];
                    let len = dx.hypot(dy).hypot(dz);
                    if len > 1e-4 {
                        return Some([dx / len, dy / len, dz / len]);
                    }
                }
            }
            return Some([0.0, 0.0, 1.0]);
        }
        let (_, [yaw, pitch]) = self.spatial_frame.as_deref()?.actor_pose(entity)?;
        Some(crate::game_hitscan::direction_for_angles(yaw, pitch))
    }

    fn body_angle(&self, entity:u32, axis:script_expr::BodyAngle)->script_expr::AngleQuery {
        use script_expr::{AngleQuery,BodyAngle};
        if entity==0 {return AngleQuery::Unbound;}
        let angles=if entity==self.entity {
            self.projectile_pose.or_else(||self.character_pose.map(|(pose,_)|pose))
                .map(|pose|[pose.yaw,pose.pitch])
        } else {self.spatial_frame.as_deref().and_then(|frame|frame.actor_pose(entity).map(|(_,angles)|angles))};
        angles.map_or(AngleQuery::Unavailable,|angles|AngleQuery::from_packed(match axis {
            BodyAngle::Yaw=>angles[0],BodyAngle::Pitch=>angles[1],
        }))
    }

    fn authored_forward(&self, entity: u32) -> Option<[f64; 3]> {
        self.forward(entity)
    }

    fn body_eye_position(&self, entity: u32) -> Option<[f64; 3]> {
        if entity == self.entity {
            let height = self.character_pose.map_or(0.8, |(_, eye_height)| eye_height);
            return Some([self.position[0], self.position[1] + height, self.position[2]]);
        }
        self.spatial_frame.as_deref()?.actor_eye_position(entity)
    }

    fn movement_sample(&self, site: Site) -> Option<crate::script_init::MovementSample> {
        (site.entity == self.entity).then_some(())?;
        let (pose, _) = self.character_pose?;
        Some(crate::script_init::MovementSample {
            flags: crate::mover::sample_movement_flags(&pose)?,
            air_ticks: pose.air_ticks,
            pose_frame: pose.frame,
        })
    }

    fn body_health(
        &self,
        site: Site,
        pool: Option<crate::vitals::PoolKind>,
        maximum: bool,
    ) -> Option<f64> {
        if site.entity == self.entity {
            return self.own_health.map(|hp| hp.amount(pool, maximum));
        }
        self.spatial_frame
            .as_deref()?
            .actor_health(site.entity, pool, maximum)
    }

    fn spatial_ray_cast(
        &self,
        site: Site,
        frame: u32,
        origin: [f64; 3],
        direction: [f64; 3],
        max_distance: f64,
    ) -> Option<Option<crate::script_expr::SpatialRayHit>> {
        self.spatial_frame
            .as_deref()?
            .ray_cast(site, frame, origin, direction, max_distance)
    }

    fn cone_targets(
        &self,
        site: Site,
        origin_entity: u32,
        offset: [f64; 3],
        range: f64,
        half_angle_deg: f64,
        visible: bool,
        filter: &Json,
    ) -> Option<Vec<u32>> {
        if site.entity != self.entity || !range.is_finite() || range <= 0.0 {
            return None;
        }
        let frame = self.spatial_frame.as_deref()?;
        let base = if origin_entity == 0 {
            [0.0; 3]
        } else if origin_entity == self.entity {
            self.position
        } else {
            frame
                .actor_pose(origin_entity)
                .map(|(p, _)| p)
                .unwrap_or(self.position)
        };
        let origin = [
            base[0] + offset[0],
            base[1] + offset[1],
            base[2] + offset[2],
        ];
        let direction = self.forward(self.entity).unwrap_or([0.0, 0.0, 1.0]);
        let team_mode = filter.get("m_66747E7D").and_then(Json::as_u64).unwrap_or(0);
        let hostile_flag = filter.get("m_89831602").and_then(Json::as_u64).unwrap_or(0);
        let min_dot = half_angle_deg.clamp(0.0, 180.0).to_radians().cos();
        let mut hits = Vec::new();
        for c in frame.candidates() {
            if c.entity == self.entity {
                continue;
            }
            let team_ok = match (team_mode, hostile_flag) {
                (1, 0) => c.team == Some(self.team),
                (2, _) | (_, 1) => c.team != Some(self.team),
                _ => true,
            };
            if !team_ok {
                continue;
            }
            let dx = c.position[0] - origin[0];
            let dy = (c.position[1] + 1.0) - origin[1];
            let dz = c.position[2] - origin[2];
            let dist = dx.hypot(dy).hypot(dz);
            if dist <= range && dist > 1e-5 {
                let dir = [dx / dist, dy / dist, dz / dist];
                let dot = dir[0] * direction[0] + dir[1] * direction[1] + dir[2] * direction[2];
                if dot >= min_dot {
                    if visible {
                        if let Some(Some(hit)) = frame.ray_cast(site, self.tick, origin, dir, dist)
                        {
                            if hit.distance + 0.35 < dist {
                                continue;
                            }
                        }
                    }
                    hits.push((dist, c.entity));
                }
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        Some(hits.into_iter().map(|(_, e)| e).collect())
    }

    #[allow(clippy::too_many_arguments)]
    fn cone_targets_with_sight_origin(
        &self, site: Site, origin: u32, offset: Vec3, radius: f64, angle: f64,
        cylinder_radius: f64, yaw_deg: Option<f64>, pitch_deg: Option<f64>,
        sight_origin: Option<Vec3>, visible: bool, filter: &Json,
    ) -> Option<Vec<crate::script_init::TrackedTarget>> {
        sight_queries::cone_targets(self, site, origin, offset, radius, angle,
            cylinder_radius, yaw_deg, pitch_deg, sight_origin, visible, filter)
    }

    fn generic_beam_contact(
        &self,
        site: Site,
        origin: Option<[f64; 3]>,
        direction: Option<[f64; 3]>,
        length: Option<f64>,
        radius: f64,
        filter: &Json,
    ) -> Option<crate::script_init::GenericBeamContact> {
        if site.entity != self.entity {
            return None;
        }
        let Some(frame) = self.spatial_frame.as_deref() else {
            return Some(crate::script_init::GenericBeamContact::default());
        };
        let origin = origin.unwrap_or([self.position[0], self.position[1] + 0.8, self.position[2]]);
        let direction = direction
            .or_else(|| self.forward(self.entity))
            .unwrap_or([0.0, 0.0, 1.0]);
        let reach = length.filter(|l| l.is_finite() && *l > 0.0).unwrap_or(15.0);
        let radius = if radius.is_finite() && radius > 0.0 {
            radius
        } else {
            0.0
        };
        let team_mode = filter.get("m_66747E7D").and_then(Json::as_u64).unwrap_or(0);
        let hostile_flag = filter.get("m_89831602").and_then(Json::as_u64).unwrap_or(0);
        let candidates: Vec<u32> = frame
            .candidates()
            .iter()
            .filter(|c| c.entity != self.entity && c.entity != self.owner)
            .filter(|c| match (team_mode, hostile_flag) {
                (1, 0) => c.team == Some(self.team),
                (2, _) | (_, 1) => c.team != Some(self.team),
                _ => c.team != Some(self.team),
            })
            .map(|c| c.entity)
            .collect();
        frame.script_ray_contact(site,self.tick,origin,direction,reach,radius,filter,&candidates)
    }

    fn native(&mut self, site: Site, config: &Json) -> Option<Value> {
        if site.entity != self.entity {
            return None;
        }
        match config.get("$")?.as_str()? {
            "STU_1FF67CA6" => Some(Value::Entity(self.entity)),
            "STU_37F20D24" => Some(Value::Asset(self.mode)),
            "STU_A3DEF368" if self.graphs.mode_variables(self.mode).is_some() => {
                Some(Value::Entity(GAME_MODE_ENTITY))
            }
            "STU_4A101787" | "STU_A77AC2AC" | "STU_D3EB8D87" => Some(Value::Bool(false)),
            _ => None,
        }
    }
}

pub(super) struct RoomDeployable {
    script_motion: motion::ScriptMotion,
    fuse: Option<fuse::Fuse>,
    native_projectile_token: Option<crate::game_projectiles::ProjectileToken>,
    projectile_termination_queued: bool,
    pub(super) pull: Option<super::projectile_controllers::FlightPull>,
    pub(super) owner: u32,
    pub(super) ecs_entity: Entity,
    pub(super) team: u8,
    pub(super) definition: u64,
    receiver: Option<Arc<receivers::ReceiverShape>>,
    pub(super) position: Vec3,
    pub(super) yaw: i32,
    pub(super) vitals: Option<Vitals>,
    create_components: (bool, bool),
    /// Raw component72 captured at creation, independent of creator/damage credit.
    pub(super) pet_owner: Option<u32>,
    has_projectile_visual: bool,
    proximity: Option<proximity::Proximity>,
    spawned_tick: u32,
    max_ticks: u32,
    armed_effects: Option<crate::script_snapshot_wire::ArmingEffects>,
    observer_baseline: Option<crate::script_snapshot_wire::StaticSceneBaseline>,
    pub(super) component: Option<Component>,
    pub(super) world: Option<DeployableWorld>,
}

impl RoomDeployable {
    pub(super) fn sync_projectile_pose(&mut self,point:Vec3,velocity:Vec3,tick:u32) {
        self.set_moving_position(point);
        if let Some(world)=self.world.as_mut() {
            let [yaw,pitch]=crate::facing::angles(velocity).unwrap_or_else(||
                world.projectile_pose.map_or([self.yaw,0],|pose|[pose.yaw,pose.pitch]));
            world.projectile_pose=Some(Movement{position:point,velocity,yaw,pitch,
                frame:Some(tick),..Default::default()});
        }
    }

    pub(super) fn retains_projectile_after_contact(&self) -> bool {
        self.fuse.is_some() || self.pull.is_some() || self.projectile_termination_queued
    }

    pub(super) fn queue_projectile_termination(&mut self, tick: u32) -> bool {
        if self.projectile_termination_queued { return true; }
        self.projectile_termination_queued = self.component.as_mut().is_some_and(|component|
            component.queue_frame_message_from(tick.saturating_add(1), self.owner,
                super::projectile_controllers::PROJECTILE_TERMINATED, Variables::new())
                .is_ok_and(|receivers|receivers>0));
        self.projectile_termination_queued
    }

    pub(super) fn projectile_controller_stopped(&self) -> bool {
        self.projectile_termination_queued || self.fuse_motion_stopped()
            || self.pull.as_ref().is_some_and(|pull|pull.triggered())
    }

    pub(super) fn bind_projectile_controller(&mut self, token: crate::game_projectiles::ProjectileToken) {
        self.native_projectile_token = Some(token);
        if let Some(fuse) = &mut self.fuse { fuse.token = Some(token); }
    }
    pub(super) fn fuse_motion_stopped(&self) -> bool {
        self.fuse.as_ref().is_some_and(|fuse| fuse.token.is_some() && (fuse.shot || fuse.stopped))
    }
    pub(super) fn stop_projectile_fuse(&mut self) -> bool {
        if let Some(fuse) = self.fuse.as_mut().filter(|fuse| fuse.token.is_some()) {
            fuse.stopped = true;
            true
        } else { false }
    }

    pub(super) fn start_landed_fuse(&mut self, tick: u32) {
        if let Some((fuse, vm)) = self.fuse.as_mut().zip(self.component.as_mut()) {
            if !fuse.shot && !fuse.landed {
                fuse.landed = vm.queue_frame_message_from(
                    tick.saturating_add(1), self.owner, fuse::LANDED, Variables::new(),
                ).is_ok_and(|count| count > 0);
            }
        }
    }

    pub(super) fn set_moving_position(&mut self, point: Vec3) {
        self.position = point;
        if let Some(world) = self.world.as_mut() {world.position = point;}
    }

    fn is_expired(&self, tick: u32) -> bool {
        if let Some(fuse) = &self.fuse {
            // The fuse graph owns the retirement wait following its explosion.
            return self.world.as_ref().is_some_and(|world| world.retire_requested)
                || tick.saturating_sub(self.spawned_tick) >= self.max_ticks
                || (fuse.shot && self.component.is_none());
        }
        if self.pull.is_some() {return tick.saturating_sub(self.spawned_tick) >= self.max_ticks;}
        if self.world.as_ref().is_some_and(|world| world.retire_requested) { return true; }
        if self.vitals.as_ref().is_some_and(|v| v.death().is_some()) {
            return true;
        }
        if tick.saturating_sub(self.spawned_tick) >= self.max_ticks {
            return true;
        }
        if let Some(component) = &self.component {
            match component.snapshot() {
                None => return true,
                Some(snapshot) => {
                    let any_active = snapshot
                        .instances
                        .values()
                        .any(|inst| inst.states.values().any(|state| state.active));
                    if self.native_projectile_token.is_none() && !any_active && tick > self.spawned_tick.saturating_add(4) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

impl RoomSimulation {
    #[cfg(test)]
    pub(crate) fn observed_flights_for_test(&self) -> Vec<(u64, Vec3, Vec3)> {
        self.projectiles
            .values()
            .flat_map(|batch| &batch.order)
            .filter_map(|&id| {
                let admitted = self.world.get::<super::AdmittedFlight>(id)?;
                let shot = admitted.presentation.as_ref()?;
                Some((
                    shot.definition,
                    admitted.flight.position(),
                    admitted.flight.velocity(),
                ))
            })
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn enemy_barrier_contact_for_test(
        &self,
        origin: Vec3,
        direction: Vec3,
        distance: f64,
    ) -> Option<u32> {
        self.probe_barrier_ray(Some(1), false, origin, direction, distance)
            .map(|hit| hit.0)
    }

    pub(super) fn initial_deployable_creates(&self) -> impl Iterator<Item = EntityUpdate> + '_ {
        let pets = self.room_pets.iter().filter_map(|(&wire, pet)| {
            if pet
                .vitals
                .as_ref()
                .is_some_and(|vitals| vitals.death().is_some())
            {
                return None;
            }
            pet.create(wire)
        });
        let deployables = self
            .room_deployables
            .iter()
            .filter_map(|(&wire, deployable)| {
                if deployable.native_projectile_token.is_some() { return None; }
                if deployable
                    .vitals
                    .as_ref()
                    .is_some_and(|vitals| vitals.death().is_some())
                {
                    return None;
                }
                entity_create_update_ext(
                    wire,
                    deployable.team,
                    0,
                    deployable.definition,
                    None,
                    deployable.position,
                    deployable.yaw,
                    None,
                    deployable.vitals.as_ref(),
                    deployable.create_components,
                    deployable.pet_owner,
                    deployable.has_projectile_visual,
                )
            });
        pets.chain(deployables).chain(
            self.self_destruct_bombs
                .iter()
                .filter_map(Self::bomb_create),
        )
    }

    pub(crate) fn published_pet_movements(&self) -> impl Iterator<Item = EntityUpdate> + '_ {
        self.room_pets
            .iter()
            .filter(|(_, pet)| pet.published_movement && !pet.hidden_by_script && pet.attach.is_none())
            .map(|(&entity, pet)| EntityUpdate {
                entity,
                movement: Some(pet.presentation_movement()),
                ..EntityUpdate::default()
            }).chain(self.room_deployables.iter().filter(|(_, dep)| dep.pull.is_some() && dep.native_projectile_token.is_none()).map(|(&entity, dep)| EntityUpdate {
                entity, movement: Some(Movement {position: dep.position, yaw: dep.yaw, ..Movement::default()}), ..EntityUpdate::default()
            })).chain(self.self_destruct_bombs.iter().map(|bomb| EntityUpdate {
                entity: bomb.entity,
                movement: Some(Movement {
                    position: bomb.position,
                    yaw: bomb.yaw,
                    ..Movement::default()
                }),
                ..EntityUpdate::default()
            }))
    }

    #[cfg(test)]
    pub(crate) fn proximity_readout(&self) -> Vec<Json> {
        self.room_deployables
            .values()
            .filter_map(|dep| {
                let p = dep.proximity.as_ref()?;
                Some(serde_json::json!({"arm":p.arm_ticks,"health":p.health,
                "trigger":p.trigger_radius,"damage_radius":p.damage_radius,
                "damage":p.hit.amount,"loadout":p.hit.loadout,"lifetime":p.lifetime,
                "unit_x_impulse":p.impulse.as_ref().and_then(|force| force.radial_delta([1.0, 0.0], p.damage_radius * 0.5, true, 1.0))}))
            })
            .collect()
    }

    /// A new observer needs the current health and transform even after the spawn tick.
    #[cfg(test)]
    pub(crate) fn deployable_creates(&self) -> impl Iterator<Item = EntityUpdate> + '_ {
        self.room_deployables.iter().filter_map(|(&entity, dep)| {
            entity_create_update_ext(
                entity,
                dep.team,
                0,
                dep.definition,
                None,
                dep.position,
                dep.yaw,
                None,
                dep.vitals.as_ref(),
                dep.create_components,
                dep.pet_owner,
                dep.has_projectile_visual,
            )
        })
    }

    pub(crate) fn deployable_baselines(
        &self,
    ) -> impl Iterator<Item = &crate::script_snapshot_wire::StaticSceneBaseline> {
        self.room_deployables
            .values()
            .filter_map(|dep| dep.observer_baseline.as_ref())
    }

    #[cfg(test)]
    pub(crate) fn projectile_fuse_sample(&self) -> Option<(u32, Vec3, bool)> {
        self.room_deployables.iter().find_map(|(&wire, dep)| {
            Some((wire, dep.position, dep.fuse.as_ref()?.landed))
        })
    }

    /// Script actors stay internal. Each peer binds their presentation to its
    /// acknowledged native projectile, rather than creating a second grenade.
    pub(crate) fn projectile_script_binding(&self, entity: u32)
        -> Option<(u32, crate::game_projectiles::ProjectileToken, Vec3)> {
        let dep = self.room_deployables.get(&entity)?;
        Some((dep.owner, dep.native_projectile_token?, dep.position))
    }

    pub(crate) fn scripted_projectile_positions(&self)
        -> impl Iterator<Item = (u32, u32, crate::game_projectiles::ProjectileToken, Vec3)> + '_ {
        self.room_deployables.iter().filter_map(|(&entity, dep)| {
            Some((entity, dep.owner, dep.native_projectile_token?, dep.position))
        })
    }

    /// A stopped controller can receive a zero-velocity native position state.
    /// Moving native flights still own their launch motion.
    pub(crate) fn settled_scripted_projectile_positions(&self)
        -> impl Iterator<Item = (u32, u32, crate::game_projectiles::ProjectileToken, Vec3, Vec3)> + '_ {
        self.room_deployables.iter().filter_map(|(&entity, dep)| {
            if !dep.projectile_controller_stopped() && !dep.script_motion.controlled { return None; }
            Some((entity, dep.owner, dep.native_projectile_token?, dep.position,
                dep.script_motion.velocity))
        })
    }

    pub(crate) fn projectile_actor_projections(
        &self,
    ) -> impl Iterator<Item = (crate::script_snapshot_wire::SceneProjection<'_>, Option<u16>)> {
        self.room_deployables.values().filter_map(|deployable| {
            let world = deployable.world.as_ref()?;
            let definition = world.graphs.persistent_projectile(deployable.definition)?;
            // Static authored actors need their native script roots too; a
            // contact-set, flight alias or weapon-specific controller is not
            // a prerequisite for presenting a declared StateScript component.
            let scripted = definition.components.contains("STUStatescriptComponent");
            if !scripted && deployable.native_projectile_token.is_none()
                && deployable.pull.is_none() && deployable.fuse.is_none()
            {
                return None;
            }
            let snapshot = deployable.component.as_ref()?.snapshot()?;
            let root = if let Some(fuse) = &deployable.fuse {
                Some(*snapshot.instances.iter().find(|(_, inst)| inst.graph == fuse.graph)?.0)
            } else if deployable.native_projectile_token.is_none() && snapshot.initialization_complete() {
                None
            } else {
                let primary = definition.graphs.first().and_then(|binding|binding.graph);
                let (&id, _) = snapshot.instances.iter().find(|(id, inst)| {
                    primary.is_none_or(|primary|inst.graph == primary) && inst.parent.is_none()
                        && !snapshot.diagnostics.iter().any(|d| {
                            d.site.instance == **id && d.issue != crate::script_init::Issue::ObservationUnavailable
                        })
                })?;
                Some(id)
            };
            Some((crate::script_snapshot_wire::SceneProjection {
                snapshot,
                encoder: crate::script_snapshot_wire::SnapshotEncoder::new(
                    &world.graphs, self.script_codecs.as_deref()?,
                ),
            }, root))
        })
    }

    fn deployable_graphs(&self) -> Option<(Arc<GraphStore>, u64)> {
        self.script_graphs
            .as_ref()
            .map(|(g, m)| (Arc::clone(g), *m))
            .or_else(|| {
                self.stock_bots
                    .as_ref()
                    .map(|c| (Arc::clone(&c.graphs), c.mode))
            })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn_room_pet(
        &mut self,
        owner: u32,
        team: u8,
        pet_id: u32,
        definition: u64,
        attach: Option<u32>,
        position: impl Into<Option<Vec3>>,
        yaw: i32,
        max_health: Option<f64>,
        local_offset: Option<Vec3>,
        tick: u32,
    ) {
        self.spawn_room_pet_with_owner(owner,team,pet_id,definition,attach,position,
            yaw,max_health,local_offset,tick,None);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn_room_pet_with_owner(
        &mut self, owner:u32, team:u8, pet_id:u32, definition:u64,
        attach:Option<u32>, position:impl Into<Option<Vec3>>, yaw:i32,
        max_health:Option<f64>, local_offset:Option<Vec3>, tick:u32,
        authored_owner:Option<u32>,
    ) {
        self.spawn_room_pet_with_native_pose(owner,team,pet_id,definition,attach,position,
            yaw,max_health,local_offset,tick,authored_owner,None);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn_room_pet_with_native_pose(
        &mut self, owner:u32, team:u8, pet_id:u32, definition:u64,
        attach:Option<u32>, position:impl Into<Option<Vec3>>, yaw:i32,
        max_health:Option<f64>, local_offset:Option<Vec3>, tick:u32,
        authored_owner:Option<u32>, native_pose:Option<Movement>,
    ) {
        if self.room_pets.contains_key(&pet_id) {
            return;
        }
        let authored_position = position.into();
        let Some(position) = authored_position.or_else(|| {
            self.spatial_frame.as_ref()?.1.actor_pose(owner).map(|(position, _)| position)
        }) else {
            return;
        };
        let graphs_and_mode = self.deployable_graphs();
        let ice_wall = self.ability_rules.ice_wall.clone();
        let is_wall_pillar = definition == ice_wall.entity && attach.is_none();
        let (vitals, authored_body_vitals) = if is_wall_pillar {
            (Some(Vitals::new(ice_wall.pillar_health, 0.0, 0.0)), false)
        } else {
            resolve_entity_vitals(
                graphs_and_mode.as_ref().map(|(g, _)| g.as_ref()),
                definition,
                max_health,
            )
        };
        // Brigitte's personal barrier (`0x2284`) spawns without `m_888BCD8B`, so
        // attach it cleanly to Brigitte's front left arm on the wire.
        const BRIG_SHIELD_DEF: u64 = 0x0400_0000_0000_2284;
        let (attach, local_offset) = if definition == BRIG_SHIELD_DEF && attach.is_none() {
            (Some(owner), Some([0.0, 1.0, 0.95]))
        } else {
            (attach, local_offset)
        };
        let summoned_character = graphs_and_mode
            .as_ref()
            .and_then(|(graphs, _)| graphs.entity_body(definition))
            .is_some_and(|body| {
                body.pet_component_absent == Some(false) && (body.ai_association.is_some() || body.character_mover)
            })
            && attach.is_none();
        let autonomous_character = summoned_character && graphs_and_mode.as_ref()
            .and_then(|(graphs, _)| graphs.entity_body(definition))
            .is_some_and(|body| body.ai_association.is_some());
        // The summon expression uses the caster's model origin minus half a
        // metre. Both Rust movers take feet coordinates, including in mid-air.
        let position = if autonomous_character {
            self.players_by_wire.get(&owner)
                .and_then(|id| self.world.get::<super::PlayerBodyState>(*id))
                .map_or(position, |b| b.mover.pose().position)
        } else {
            position
        };
        let template = graphs_and_mode.as_ref().and_then(|(g, _)| g.persistent_projectile(definition));
        // Native pet ownership is authored independently of an AI association
        // or a landed-projectile template. Ordinary shield pets also resolve
        // their caster through this component in their client StateScript.
        let owner_component = graphs_and_mode.as_ref()
            .and_then(|(graphs, _)| graphs.entity_body(definition)
                .or_else(|| graphs.bodies().get(&definition)))
            .is_some_and(|body| body.pet_component_absent == Some(false))
            || template.is_some_and(|t| t.components.contains("STUPetComponent"));
        let has_character_mover = summoned_character || graphs_and_mode.as_ref()
            .and_then(|(graphs, _)| graphs.entity_body(definition).or_else(|| graphs.bodies().get(&definition)))
            .is_some_and(|body| body.character_mover)
            || template.is_some_and(|t| t.components.contains("STUCharacterMoverComponent"));
        let world_movement = attach.is_none() && (authored_position.is_some() || has_character_mover);
        if definition >> 48 != 0x0400 || !position.into_iter().all(f64::is_finite) {
            return;
        }
        let creation_pose=has_character_mover.then(|| {
            let settings=self.spatial_queries.as_ref().and_then(|q|q.actor_movers.as_ref())
                .map(|catalog|*catalog.for_body(Some(definition))).unwrap_or_default();
            (Movement{position,yaw,frame:Some(tick),..Default::default()},settings.eye_height(false))
        });
        let receiver = graphs_and_mode.as_ref()
            .and_then(|(graphs, _)| receivers::ReceiverShape::from_definition(graphs, definition));
        let (component, world_opt) = if let Some((graphs, mode)) = graphs_and_mode {
            start_entity_vm(
                graphs,
                mode,
                pet_id,
                owner,
                owner_component.then_some(authored_owner.unwrap_or(owner)),
                team,
                definition,
                position,
                creation_pose,
                tick,
                self.spatial_frame.as_ref().map(|(_, f)| Arc::clone(f)),
                vitals.as_ref(),
                None,
                false,
            )
        } else {
            (None, None)
        };
        let ecs_entity = self.world.spawn_empty().id();
        let create_components = casc_verified_entity_components(definition, authored_body_vitals);
        let solid_wall = is_wall_pillar;
        let mut pet = RoomPet {
                summoned_character,
                has_character_mover,
                owner_component,
                authored_owner,
                world_movement,
                hidden_by_script: false,
                script_velocity: [0.0; 3],
                script_pitch: 0,
                relative_model_pose: None,
                spawn_model_pose: native_pose,
                owner,
                ecs_entity,
                team,
                definition,
                receiver,
                attach,
                local_offset,
                position,
                yaw,
                vitals,
                create_components,
                published_movement: false,
                solid_wall,
                projected_graph: None,
                ai_fire_cooldown: 16,
                companion: None,
                control_mover: None,
                component,
                world: world_opt,
        };
        pet.advance_script_motion(0.0);
        if let Some(update) = pet.create(pet_id) {
            self.room_pets.insert(pet_id, pet);
            self.created.push(update);
        } else {
            let _ = self.world.despawn(ecs_entity);
        }
    }

    pub(super) fn play_pet_script(
        &mut self, wire: u32, caller: Site, request: &crate::script_init::PlayScript, tick: u32,
    ) {
        let Some((graphs, mode)) = self.deployable_graphs() else { return };
        let Some(pet) = self.room_pets.get_mut(&wire) else { return };
        if pet.component.is_none() {
            (pet.component, pet.world) = start_entity_vm(
                graphs, mode, wire, pet.owner, pet.pet_owner(), pet.team, pet.definition, pet.position,
                pet.world.as_ref().and_then(|world|world.character_pose).or_else(||pet.summoned_character
                    .then(|| {
                        let settings=self.spatial_queries.as_ref().and_then(|q|q.actor_movers.as_ref())
                            .map(|catalog|*catalog.for_body(Some(pet.definition))).unwrap_or_default();
                        (Movement{position:pet.position,yaw:pet.yaw,frame:Some(tick),..Default::default()},
                            settings.eye_height(false))
                    })), tick,
                self.spatial_frame.as_ref().map(|(_, f)| Arc::clone(f)), pet.vitals.as_ref(), None, true,
            );
        }
        if let (Some(component), Some(world)) = (&mut pet.component, &mut pet.world) {
            let result = component.receive_play_script(caller, request, world);
            #[cfg(test)] if matches!(request.graph,0x0623|0x0636|0x0132) {eprintln!("scene script {:#x} result {result:?} at tick {tick}",request.graph);}
            if result.is_ok() {
                pet.projected_graph = Some(request.graph);
            }
        }
    }

    /// Spawn a 5-pillar solid destructible Ice Wall perpendicular to `yaw`,
    /// where each pillar has independent HP and blocks movement + rays for both teams.
    #[cfg(test)]
    pub(super) fn spawn_ice_wall_pillars(
        &mut self,
        owner: u32,
        team: u8,
        definition: u64,
        center: Vec3,
        yaw: i32,
        tick: u32,
        test_spacing: f64,
    ) -> Vec<u32> {
        let ice_wall = self.ability_rules.ice_wall.clone();
        let rad = f64::from(yaw) * std::f64::consts::TAU / 65_536.0;
        let (sin_y, cos_y) = rad.sin_cos();
        let right = [cos_y, 0.0, -sin_y];
        let mut ids = Vec::with_capacity(5);
        for idx in -2i32..=2i32 {
            let offset = f64::from(idx) * test_spacing;
            let pos = [
                center[0] + right[0] * offset,
                center[1],
                center[2] + right[2] * offset,
            ];
            let id = next_pet_wire_id();
            self.spawn_room_pet(
                owner,
                team,
                id,
                definition,
                None,
                pos,
                yaw,
                Some(ice_wall.pillar_health),
                None,
                tick,
            );
            if let Some(pet) = self.room_pets.get_mut(&id) {
                pet.solid_wall = true;
            }
            ids.push(id);
        }
        ids
    }

    /// Return solid blocking capsules for all living wall pillars so players
    /// cannot clip through them and can stand on top of them.
    pub(super) fn solid_wall_capsules(&self) -> Vec<(u32, crate::contact_cache::CapsulePose)> {
        self.room_pets
            .iter()
            .filter(|(_, pet)| {
                pet.solid_wall && pet.vitals.as_ref().is_none_or(|v| v.death().is_none())
            })
            .map(|(&wire, pet)| {
                (
                    wire,
                    crate::contact_cache::CapsulePose {
                        position: pet.position.map(|v| v as f32),
                        radius: 0.78,
                        top: 2.6,
                    },
                )
            })
            .collect()
    }

    pub(super) fn despawn_room_pet(&mut self, pet_id: u32) {
        if let Some(pet) = self.room_pets.shift_remove(&pet_id) {
            let _ = self.world.despawn(pet.ecs_entity);
            Arc::make_mut(&mut self.retired_entity_ids).insert(pet_id);
            self.retired_enemies.push(pet_id);
        }

    }

    pub(super) fn retire_owner_pets_and_deployables(&mut self, owner: u32) {
        let dead_pets: Vec<u32> = self
            .room_pets
            .iter()
            .filter(|(_, pet)| pet.owner == owner)
            .map(|(&id, _)| id)
            .collect();
        for pet_id in dead_pets {
            self.despawn_room_pet(pet_id);
        }
        let dead_deployables: Vec<u32> = self
            .room_deployables
            .iter()
            .filter(|(_, d)| d.owner == owner)
            .map(|(&id, _)| id)
            .collect();
        for id in dead_deployables {
            if let Some(dep) = self.room_deployables.shift_remove(&id) {
                let _ = self.world.despawn(dep.ecs_entity);
                Arc::make_mut(&mut self.retired_entity_ids).insert(id);
                self.retired_enemies.push(id);
            }
        }
    }

    pub(super) fn spawn_impact_deployable(
        &mut self,
        owner: u32,
        team: u8,
        spawn: ImpactSpawn,
        position: Vec3,
        yaw: i32,
        tick: u32,
    ) -> Option<u32> {
        self.spawn_projectile_actor(owner, team, spawn, position, yaw, tick, false)
    }

    pub(super) fn has_projectile_fuse(&self, definition: u64) -> bool {
        self.script_graphs.as_ref().is_some_and(|(graphs, _)| {
            graphs.persistent_projectile(definition).and_then(|body| fuse::script(graphs, body)).is_some()
        })
    }

    pub(super) fn spawn_projectile_actor(
        &mut self, owner: u32, team: u8, spawn: ImpactSpawn, position: Vec3, yaw: i32,
        tick: u32, flying: bool,
    ) -> Option<u32> {
        // Bound active deployables per owner by retiring the oldest if needed.
        let owner_ids: Vec<u32> = self
            .room_deployables
            .iter()
            .filter(|(_, d)| d.owner == owner)
            .map(|(&id, _)| id)
            .collect();
        if owner_ids.len() >= MAX_DEPLOYABLES_PER_OWNER {
            if let Some(&oldest) = owner_ids.first() {
                if let Some(dep) = self.room_deployables.shift_remove(&oldest) {
                    let _ = self.world.despawn(dep.ecs_entity);
                    self.retired_enemies.push(oldest);
                }
            }
        }
        let entity = next_deployable_wire_id();
        let graphs_and_mode = self.deployable_graphs();
        let body = graphs_and_mode
            .as_ref()
            .and_then(|(graphs, _)| graphs.persistent_projectile(spawn.definition));
        let fuse = graphs_and_mode.as_ref().and_then(|(graphs, _)| {
            fuse::script(graphs, body?).map(fuse::Fuse::new)
        });
        let proximity = graphs_and_mode.as_ref().and_then(|(graphs, mode)| {
            let hero = self
                .players_by_wire
                .get(&owner)
                .and_then(|&e| self.world.get::<super::PlayerBodyState>(e))
                .map_or(0, |p| p.hero);
            proximity::Proximity::from_definition(
                body?,
                proximity::Inputs {
                    entity,
                    creator: owner,
                    frame: self.spatial_frame.as_ref().map(|(_, f)| f.as_ref()),
                    rules: graphs,
                    mode: *mode,
                    hero,
                    tick,
                },
            )
        });
        let receiver = graphs_and_mode.as_ref()
            .and_then(|(graphs, _)| receivers::ReceiverShape::from_definition(graphs, spawn.definition));
        let (vitals, authored_body_vitals) = resolve_entity_vitals(
            graphs_and_mode.as_ref().map(|(g, _)| g.as_ref()),
            spawn.definition,
            proximity.as_ref().map(|p| p.health),
        );
        let supported = body.map(|body| &body.components).map_or_else(
            || casc_verified_entity_components(spawn.definition, authored_body_vitals),
            |components| {
                (
                    components.contains("STUTargetTagComponent"),
                    components.contains("STUHealthComponent"),
                )
            },
        );
        let has_pet_owner = body.is_some_and(|b| b.components.contains("STUPetComponent"));
        // Ordinary projectile creation has no authored D749 override. A Pet's
        // visual roots consume raw72 as a controller (e.g.25B4 ->0AC); retain
        // that captured identity rather than the physical creator/credit body.
        // Unknown creation context stays unavailable instead of fabricating a
        // body-to-controller conversion in the getter.
        let pet_owner = has_pet_owner.then(|| self.spatial_frame.as_ref()
            .and_then(|(_, frame)| frame.primary_possessor(owner))).flatten();
        let has_projectile_visual =
            body.is_some_and(|b| b.components.contains("STUProjectileVisualComponent"));
        // An empty authored component can receive PlayScript during flight.
        let allow_empty_script = flying
            && body.is_some_and(|b| b.components.contains("STUStatescriptComponent"));
        let armed_effects = graphs_and_mode.as_ref().and_then(|(graphs, _)| {
            crate::script_snapshot_wire::ArmingEffects::from_definition(graphs, body?)
        });
        let (component, world_opt) = if proximity.is_some() {
            // The room owns the authored tracking and radial damage.
            (None, None)
        } else if let Some((graphs, mode)) = graphs_and_mode {
            start_entity_vm(
                graphs,
                mode,
                entity,
                owner,
                pet_owner,
                team,
                spawn.definition,
                position,
                None,
                tick,
                self.spatial_frame.as_ref().map(|(_, f)| Arc::clone(f)),
                vitals.as_ref(),
                spawn.on_spawn_graph,
                allow_empty_script,
            )
        } else {
            (None, None)
        };
        let vitals = vitals.or_else(|| world_opt.as_ref()?.script_pools.as_ref()
            .filter(|v| v.maximum() > 0.0).cloned());
        let Some(update) = entity_create_update_ext(
            entity,
            team,
            0, // A deployed projectile inherits team affiliation alone.
            spawn.definition,
            None,
            position,
            yaw,
            None,
            vitals.as_ref(),
            supported,
            pet_owner,
            has_projectile_visual,
        ) else {
            return None;
        };
        let max_ticks = if let Some(p) = &proximity {
            p.lifetime
        } else if component.is_some() {
            SCRIPTED_DEPLOYABLE_MAX_TICKS
        } else {
            SCRIPTLESS_DEPLOYABLE_TICKS
        };
        let ecs_entity = self.world.spawn_empty().id();
        self.room_deployables.insert(
            entity,
            RoomDeployable {
                script_motion: Default::default(),
                fuse,
                native_projectile_token: None,
                projectile_termination_queued: false,
                pull: None,
                owner,
                ecs_entity,
                team,
                definition: spawn.definition,
                receiver,
                position,
                yaw,
                vitals,
                create_components: supported,
                pet_owner,
                has_projectile_visual,
                proximity,
                spawned_tick: tick,
                max_ticks,
                armed_effects,
                observer_baseline: None,
                component,
                world: world_opt,
            },
        );
        if !flying { self.created.push(update); }
        if !flying {
            self.room_deployables.get_mut(&entity)?.start_landed_fuse(tick);
        }
        Some(entity)
    }

    pub(super) fn transfer_owner_pets_and_deployables(&mut self, old_owner: u32, new_owner: u32) {
        for pet in self.room_pets.values_mut() {
            if pet.owner == old_owner {
                pet.owner = new_owner;
                let pet_owner = pet.pet_owner();
                if let Some(world) = pet.world.as_mut() {
                    world.owner = new_owner;
                    world.pet_owner = pet_owner;
                }
            }
            if pet.attach == Some(old_owner) {
                pet.attach = Some(new_owner);
            }
        }
        for dep in self.room_deployables.values_mut() {
            if dep.owner == old_owner {
                dep.owner = new_owner;
                if let Some(world) = dep.world.as_mut() {
                    world.owner = new_owner;
                    world.pet_owner = dep.pet_owner;
                }
            }
        }
    }

    pub(super) fn probe_barrier_ray(
        &self,
        attacker_team: Option<u8>,
        ffa: bool,
        origin: Vec3,
        direction: Vec3,
        max_dist: f64,
    ) -> Option<(u32, bool, f64, Vec3)> {
        Self::probe_barrier_ray_in(
            &self.room_pets,
            &self.room_deployables,
            None,
            attacker_team,
            ffa,
            origin,
            direction,
            max_dist,
        )
    }

    pub(super) fn probe_barrier_ray_in(
        room_pets: &IndexMap<u32, RoomPet>,
        room_deployables: &IndexMap<u32, RoomDeployable>,
        emitter: Option<u32>,
        attacker_team: Option<u8>,
        ffa: bool,
        origin: Vec3,
        direction: Vec3,
        max_dist: f64,
    ) -> Option<(u32, bool, f64, Vec3)> {
        if max_dist <= 0.0 || !max_dist.is_finite() {
            return None;
        }
        let mut best: Option<(u32, bool, f64, Vec3)> = None;
        for (&wire, pet) in room_pets {
            if Some(wire) == emitter {
                continue;
            }
            if pet.hidden_by_script || pet.attach.is_none() && !pet.world_movement {
                continue;
            }
            let Some(vitals) = pet.vitals.as_ref() else {
                continue;
            };
            if vitals.death().is_some() {
                continue;
            }
            if !pet.solid_wall && !ffa && attacker_team == Some(pet.team) {
                continue;
            }
            let hit = if let Some(receiver) = &pet.receiver {
                if !receiver.policy.has_default_response() { continue; }
                let position = if pet.attach.is_some() {
                    receivers::attached_origin(pet.position, pet.yaw, pet.local_offset.unwrap_or([0.0; 3]))
                } else {
                    pet.position
                };
                receiver.cast(position, pet.yaw, pet.script_pitch, origin, direction, max_dist)
            } else if pet.attach.is_some() && vitals.maximum() >= 200.0 {
                // Oriented barrier panel in front of the owner (e.g. Reinhardt / Brigitte shields).
                let yaw = f64::from(pet.yaw) * std::f64::consts::TAU / 65_536.0;
                let (sin_y, cos_y) = yaw.sin_cos();
                let fwd = [sin_y, 0.0, cos_y];
                let right = [cos_y, 0.0, -sin_y];
                let offset = pet.local_offset.unwrap_or([0.0, 1.15, 1.1]);
                let fwd_dist = offset[2].max(0.85);
                let center = [
                    pet.position[0] + right[0] * offset[0] + fwd[0] * fwd_dist,
                    pet.position[1] + offset[1],
                    pet.position[2] + right[2] * offset[0] + fwd[2] * fwd_dist,
                ];
                let (half_w, half_h) = if vitals.maximum() >= 800.0 {
                    (2.8, 1.65)
                } else {
                    (0.95, 1.15)
                };
                let denom = direction[0] * fwd[0] + direction[2] * fwd[2];
                if denom.abs() > 1e-5 {
                    let t = ((center[0] - origin[0]) * fwd[0] + (center[2] - origin[2]) * fwd[2])
                        / denom;
                    if t >= 0.0 && t <= max_dist {
                        let p = [
                            origin[0] + direction[0] * t,
                            origin[1] + direction[1] * t,
                            origin[2] + direction[2] * t,
                        ];
                        let dx = p[0] - center[0];
                        let dy = p[1] - center[1];
                        let dz = p[2] - center[2];
                        let along_r = dx * right[0] + dz * right[2];
                        if along_r.abs() <= half_w && dy.abs() <= half_h {
                            let normal = if denom < 0.0 {
                                fwd
                            } else {
                                [-fwd[0], 0.0, -fwd[2]]
                            };
                            Some((t, normal))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                let (radius, height): (f64, f64) = if vitals.maximum() >= 250.0 {
                    (1.9, 2.5)
                } else {
                    (0.65, 1.4)
                };
                let bottom = [
                    pet.position[0],
                    pet.position[1] + radius.min(0.6),
                    pet.position[2],
                ];
                let top = [pet.position[0], pet.position[1] + height, pet.position[2]];
                crate::static_ray::capsule_entry_distance(
                    origin, direction, max_dist, bottom, top, radius,
                )
                .map(|dist| {
                    let hit_pt = crate::static_ray::along(origin, direction, dist);
                    let nx = hit_pt[0] - pet.position[0];
                    let nz = hit_pt[2] - pet.position[2];
                    let nlen = nx.hypot(nz).max(1e-5);
                    (dist, [nx / nlen, 0.0, nz / nlen])
                })
            };
            if let Some((dist, normal)) = hit {
                if best.is_none_or(|(_, _, prev, _)| dist < prev) {
                    best = Some((wire, true, dist, normal));
                }
            }
        }
        for (&wire, dep) in room_deployables {
            let Some(vitals) = dep.vitals.as_ref() else {
                continue;
            };
            if vitals.death().is_some() {
                continue;
            }
            if !ffa && attacker_team == Some(dep.team) {
                continue;
            }
            let hit = if let Some(receiver) = &dep.receiver {
                if !receiver.policy.has_default_response() { continue; }
                let pitch = dep.world.as_ref()
                    .and_then(|world| world.projectile_pose.or_else(|| world.character_pose.map(|(pose, _)| pose)))
                    .map_or(0, |pose| pose.pitch);
                receiver.cast(dep.position, dep.yaw, pitch, origin, direction, max_dist)
            } else {
                // Preserve the legacy path only for definitions whose native
                // receiver has not been supplied by the extracted catalog.
                let (radius, bottom_y, height) = if dep.proximity.is_some() {
                    (0.28, 0.0, 0.35)
                } else if vitals.maximum() >= 250.0 {
                    (1.6, 0.3, 2.3)
                } else {
                    (0.55, 0.3, 1.1)
                };
                let bottom = [dep.position[0], dep.position[1] + bottom_y, dep.position[2]];
                let top = [dep.position[0], dep.position[1] + height, dep.position[2]];
                crate::static_ray::capsule_entry_distance(
                    origin, direction, max_dist, bottom, top, radius,
                ).map(|distance| {
                    let point = crate::static_ray::along(origin, direction, distance);
                    let nx = point[0] - dep.position[0];
                    let nz = point[2] - dep.position[2];
                    let norm = nx.hypot(nz).max(1e-5);
                    (distance, [nx / norm, 0.0, nz / norm])
                })
            };
            if let Some((dist, normal)) = hit {
                if best.is_none_or(|(_, _, prev, _)| dist < prev) {
                    best = Some((wire, false, dist, normal));
                }
            }
        }
        best
    }

    pub(super) fn damage_barrier_or_deployable(
        &mut self,
        wire: u32,
        is_pet: bool,
        damage: f64,
        source: u32,
        tick: u32,
        now: Duration,
    ) -> f64 {
        let death = Death {
            time: now.as_secs_f64(),
            frame: tick,
            killer: source,
        };
        self.damage_deployable_with_tags(wire, is_pet, damage, death, &crate::script_init::HitTags::EMPTY)
    }

    pub(super) fn damage_deployable_with_tags(
        &mut self, wire: u32, is_pet: bool, damage: f64, death: Death, tags: &crate::script_init::HitTags,
    ) -> f64 {
        if damage <= 0.0 || !damage.is_finite() {
            return 0.0;
        }
        let source = death.killer;
        let tick = death.frame;
        let health = if is_pet {
            self.room_pets.get_mut(&wire).and_then(|pet| {
                let owner = pet.owner;
                let is_barrier = pet.attach.is_some()
                    || pet.solid_wall
                    || pet
                        .vitals
                        .as_ref()
                        .is_some_and(|v| v.maximum() >= 450.0 && pet.ai_fire_cooldown == 0);
                pet.vitals
                    .as_mut()
                    .map(|vitals| (vitals, pet.create_components.1, owner, is_barrier))
            })
        } else {
            self.room_deployables.get_mut(&wire).and_then(|dep| {
                let owner = dep.owner;
                let is_barrier = dep
                    .vitals
                    .as_ref()
                    .is_some_and(|v| v.maximum() >= 450.0 && dep.proximity.is_none());
                dep.vitals
                    .as_mut()
                    .map(|vitals| (vitals, dep.create_components.1, owner, is_barrier))
            })
        };
        let Some((vitals, wire_vitals, prop_owner, is_barrier)) = health else {
            return 0.0;
        };
        if vitals.death().is_some() {
            return 0.0;
        }
        let max_hp = vitals.maximum();
        let outcome = vitals.damage_with_tags(damage, death, tags);
        if outcome.dealt > 0.0 || outcome.killed {
            self.scripted_health
                .extend(take_entity_health(wire, vitals, wire_vitals));
        }
        if outcome.dealt > 0.0 && is_barrier && source != prop_owner {
            let now_secs = Self::sim_now_secs(tick);
            if let Some((blocker_owner, _)) = self.resolve_player_owner(prop_owner) {
                self.scoreboard
                    .record_damage_blocked(blocker_owner, outcome.dealt, now_secs);
            }
            if let Some((attacker_owner, _)) = self.resolve_player_owner(source) {
                self.scoreboard
                    .record_barrier_damage(attacker_owner, outcome.dealt, now_secs);
            }
        }
        if outcome.killed && !is_barrier && source != prop_owner {
            let points = if max_hp >= 500.0 { 50 } else { 25 };
            self.award_retail_score_event(
                source,
                points,
                crate::game_progression::SCORE_LABEL_PET_ELIMINATION,
                tick,
            );
        }
        outcome.dealt
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn intercept_barrier_ray(
        &mut self,
        attacker_team: Option<u8>,
        ffa: bool,
        origin: Vec3,
        direction: Vec3,
        max_dist: f64,
        damage: f64,
        source: u32,
        tick: u32,
        now: Duration,
    ) -> Option<(u32, f64)> {
        let (wire, is_pet, dist, _) =
            self.probe_barrier_ray(attacker_team, ffa, origin, direction, max_dist)?;
        self.damage_barrier_or_deployable(wire, is_pet, damage, source, tick, now);
        Some((wire, dist))
    }

    /// Distance to the nearest projectile whose graph accepts a hit from its creator.
    pub(super) fn owner_fuse_ray(
        &self, shooter: u32, origin: Vec3, direction: Vec3, reach: f64,
    ) -> Option<(u32, f64)> {
        self.room_deployables.iter().filter_map(|(&wire, dep)| {
            let fuse = dep.fuse.as_ref()?;
            if dep.owner != shooter || fuse.shot { return None; }
            let center = [dep.position[0], dep.position[1] + 0.2, dep.position[2]];
            let distance = crate::static_ray::capsule_entry_distance(
                origin, direction, reach, center, center, 0.3,
            )?;
            Some((wire, distance))
        }).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    pub(super) fn shoot_owner_fuse(&mut self, wire: u32, shooter: u32, tick: u32) {
        let Some(dep) = self.room_deployables.get_mut(&wire) else { return };
        if dep.owner != shooter { return; }
        let Some((fuse, vm)) = dep.fuse.as_mut().zip(dep.component.as_mut()) else { return };
        if !fuse.shot {
            let parameters = Variables::from([(0x12, Value::Entity(shooter))]);
            fuse.shot = vm.queue_frame_message_from(tick.saturating_add(1), shooter, fuse::DAMAGED, parameters)
                .is_ok_and(|receivers| receivers > 0);
        }
    }

    /// Teleporter interact (`F`): when an allied player presses Interact within 2.5m
    /// of one pad of a paired allied deployable/pet (e.g. Symmetra Teleporter),
    /// return the paired exit pad position.
    pub(super) fn teleporter_exit_for(&self, position: Vec3, team: u8) -> Option<(Vec3, u32)> {
        let pads: Vec<(u32, u64, Vec3, u32)> = self
            .room_pets
            .iter()
            .filter(|(_, p)| p.team == team && p.attach.is_none())
            .map(|(&w, p)| (w, p.definition, p.position, p.owner))
            .chain(
                self.room_deployables
                    .iter()
                    .filter(|(_, d)| d.team == team)
                    .map(|(&w, d)| (w, d.definition, d.position, d.owner)),
            )
            .collect();
        for &(wire, def, pos, owner) in &pads {
            let dist = (pos[0] - position[0])
                .hypot(pos[2] - position[2])
                .hypot(pos[1] - position[1]);
            if dist <= 2.5 {
                if let Some(&(_, _, dest, _)) = pads
                    .iter()
                    .find(|&&(other_w, other_def, _, _)| other_w != wire && other_def == def)
                {
                    return Some(([dest[0], dest[1] + 0.1, dest[2]], owner));
                }
            }
        }
        None
    }

    #[cfg(test)]
    pub(super) fn advance_deployables(&mut self, tick: u32) {
        let now =
            Duration::from_secs_f64(f64::from(tick) * crate::game_clock::TICK_PERIOD.as_secs_f64());
        self.advance_deployables_at(tick, now);
    }

    pub(super) fn advance_deployables_at(&mut self, tick: u32, now: Duration) {
        self.step_status_effects(tick);
        self.advance_scheduled_voices(tick);
        self.advance_progression_and_replay(tick);
        self.step_hero_mechanics(tick, now);
        let frame = self.spatial_frame.as_ref().map(|(_, f)| Arc::clone(f));

        // Step active room pets (barriers, turrets, walls, teleporters).
        if !self.room_pets.is_empty() {
            let mut dead_pets = Vec::new();
            let attached_poses: Vec<(u32, Vec3, i32)> = self
                .room_pets
                .iter()
                .filter_map(|(&id, pet)| {
                    let parent = pet.attach?;
                    let (pos, angles) = frame.as_deref()?.actor_pose(parent)?;
                    Some((id, pos, angles[0]))
                })
                .collect();
            for (id, pos, yaw) in attached_poses {
                if let Some(pet) = self.room_pets.get_mut(&id) {
                    pet.position = pos;
                    pet.yaw = yaw;
                }
            }
            for (&id, pet) in &mut self.room_pets {
                if let (Some(component), Some(world)) = (pet.component.as_mut(), pet.world.as_mut())
                {
                    world.tick = tick;
                    world.position = pet.position;
                    world.own_health = pet
                        .vitals
                        .as_ref()
                        .map(super::ActorHealthSnapshot::from_vitals);
                    world.spatial_frame = frame.clone();
                    #[cfg(test)] if trace_pet_motion(tick) {
                        eprintln!("pet VM before frame={tick} entity={id:08X} position={:?} character={:?} vm_ms={:?}",pet.position,world.character_pose,component.snapshot().map(|s|s.now_ms));
                    }
                    // The component-51 update alone does not update StateScript model
                    // thresholds. Synchronize before evaluating damage-driven branches.
                    if pet.vitals.is_some() {
                        if let Err(_error)=component.sync_body_health(world) {
                            #[cfg(test)]
                            if std::env::var_os("ORPHEUS_TRACE_PROJECTILE_VM").is_some() {
                                eprintln!("pet {:016X} frame{tick} sync health: {_error:?}",pet.definition);
                            }
                            pet.component = None;
                            continue;
                        }
                    }
                    // A movement command already advances its VM through this frame.
                    // Advance passive timers only beyond that frontier; repeating the
                    // same frame would halt the component with FrameOrder. Reports
                    // produced by either path are drained below.
                    if pet.companion.is_none() {
                        let frame_start=u64::from(tick).saturating_mul(crate::script_runtime::FRAME_MS);
                        let already_advanced=component.snapshot().is_some_and(|s|s.now_ms>frame_start);
                        let advanced=if already_advanced {Ok(())}
                            else {component.advance_unposed(tick,false,world)};
                        if let Err(_error)=advanced {
                            #[cfg(test)]
                            if std::env::var_os("ORPHEUS_TRACE_PROJECTILE_VM").is_some() {
                                eprintln!("pet {:016X} frame{tick} advance: {_error:?}",pet.definition);
                            }
                            pet.component = None;
                        } else if let Some(shots) = component.take_reported_shots() {
                            if !shots.is_empty() {
                                queue_deployable_volley_hits(component, world, &shots, tick);
                            }
                        }
                    }
                }
                pet.advance_script_motion(crate::game_clock::TICK_PERIOD.as_secs_f64());
                if let Some(vitals) = pet.vitals.as_mut() {
                    self.scripted_health.extend(take_entity_health(
                        id,
                        vitals,
                        pet.create_components.1,
                    ));
                    if vitals.death().is_some() {
                        dead_pets.push(id);
                    }
                }
            }
            for id in dead_pets {
                self.despawn_room_pet(id);
            }
        }

        if self.room_deployables.is_empty() {
            return;
        }
        let encoder = self
            .script_graphs
            .as_ref()
            .map(|(g, _)| g.as_ref())
            .zip(self.script_codecs.as_deref())
            .or_else(|| {
                self.stock_bots
                    .as_ref()
                    .map(|c| (c.graphs.as_ref(), c.codecs.as_ref()))
            })
            .map(|(graphs, codecs)| {
                crate::script_snapshot_wire::SnapshotEncoder::new(graphs, codecs)
            });
        let mut expired = Vec::new();
        for (&id, deployable) in &mut self.room_deployables {
            if let (Some(component), Some(world)) =
                (deployable.component.as_mut(), deployable.world.as_mut())
            {
                world.tick = tick;
                world.position = deployable.position;
                world.spatial_frame = frame.clone();
                world.own_health = deployable.vitals.as_ref().map(super::ActorHealthSnapshot::from_vitals);
                if deployable.vitals.is_some() && component.sync_body_health(world).is_err() {
                    deployable.component = None;
                    continue;
                }
                let has_script_pools = world.script_pools.is_some() && deployable.vitals.is_some();
                if has_script_pools {
                    std::mem::swap(&mut world.script_pools, &mut deployable.vitals);
                }
                let advanced = component.advance_unposed(tick, false, world);
                if has_script_pools {
                    std::mem::swap(&mut world.script_pools, &mut deployable.vitals);
                }
                if advanced.is_err() {
                    deployable.component = None;
                } else if let Some(shots) = component.take_reported_shots() {
                    if !shots.is_empty() {
                        queue_deployable_volley_hits(component, world, &shots, tick);
                    }
                }
            }
            deployable.advance_script_motion(tick, crate::game_clock::TICK_PERIOD.as_secs_f64());
            if let (Some(effects), Some(encoder)) = (&deployable.armed_effects, &encoder) {
                if deployable.observer_baseline.is_none()
                    && tick.saturating_sub(deployable.spawned_tick) >= effects.ticks
                    && effects.enabled(deployable.component.as_ref().and_then(Component::snapshot))
                {
                    let snapshot = effects.snapshot(id);
                    if let Ok(payload) = encoder.full(&snapshot) {
                        deployable.observer_baseline =
                            Some(crate::script_snapshot_wire::StaticSceneBaseline {
                                snapshot,
                                payload,
                            });
                    }
                }
            }
            if let Some(vitals) = deployable.vitals.as_mut() {
                self.scripted_health.extend(take_entity_health(
                    id,
                    vitals,
                    deployable.create_components.1,
                ));
            }
            if deployable.is_expired(tick) {
                expired.push(id);
            }
        }
        for id in expired {
            if let Some(dep) = self.room_deployables.shift_remove(&id) {
                let _ = self.world.despawn(dep.ecs_entity);
                Arc::make_mut(&mut self.retired_entity_ids).insert(id);
                self.retired_enemies.push(id);
            }
        }
    }

    /// Step specialized data-driven hero mechanics each tick:
    /// - Autonomous combat turrets / B.O.B. (charge + knockup + LOS target acquisition & cadence fire)
    /// - Gliding Self-Destruct bombs (3s glide + 1000-dmg 20m LOS/barrier-occluded blast)
    /// - Echo Duplicate 15s expiry revert
    /// - Mercy Resurrect soul anchor expiry
    fn step_hero_mechanics(&mut self, tick: u32, now: Duration) {
        let dt = crate::game_clock::TICK_PERIOD.as_secs_f64();

        // 1. Expire old fallen-ally Soul Anchors (10s window).
        self.soul_anchors
            .retain(|anchor| tick < anchor.expires_tick);

        // 2. Expire timed Echo Duplicates -> revert cleanly to original hero body.
        let expired_dups: Vec<(u32, u64)> = self
            .active_duplicates
            .iter()
            .filter(|(_, dup)| tick >= dup.expires_tick)
            .map(|(&owner, dup)| (owner, dup.original_body))
            .collect();
        for (owner, orig_body) in expired_dups {
            self.active_duplicates.remove(&owner);
            self.pending_duplicate_reverts.insert(owner, orig_body);
        }

        // 3. Step gliding Self-Destruct bombs and detonate with LOS + barrier occlusion.
        let mut detonated_bombs = Vec::new();
        let frame_arc = self.spatial_frame.as_ref().map(|(_, f)| Arc::clone(f));
        for bomb in &mut self.self_destruct_bombs {
            let speed = bomb.velocity[0].hypot(bomb.velocity[2]);
            if speed > 0.1 {
                let step = [
                    bomb.velocity[0] * dt,
                    bomb.velocity[1] * dt,
                    bomb.velocity[2] * dt,
                ];
                let step_len = step[0].hypot(step[1]).hypot(step[2]);
                let blocked = if step_len > 1e-4 {
                    let dir = [step[0] / step_len, step[1] / step_len, step[2] / step_len];
                    frame_arc.as_deref().is_some_and(|frame| {
                        let origin = [bomb.position[0], bomb.position[1] + 0.9, bomb.position[2]];
                        let site = Site {
                            entity: bomb.owner,
                            instance: 0,
                            graph: 0,
                            node: None,
                        };
                        frame
                            .ray_cast(site, tick, origin, dir, step_len + 0.7)
                            .flatten()
                            .is_some()
                    })
                } else {
                    false
                };
                if blocked {
                    bomb.velocity = [0.0; 3];
                } else {
                    bomb.position[0] += step[0];
                    bomb.position[1] += step[1];
                    bomb.position[2] += step[2];
                    // Gentle drag + gravity settling
                    bomb.velocity[0] *= 0.97;
                    bomb.velocity[2] *= 0.97;
                }
            }
            if let Some((_, position, _)) = self.detached_body_views.get_mut(&bomb.entity) {
                *position = bomb.position;
            }
            if tick >= bomb.detonate_tick {
                detonated_bombs.push(*bomb);
            }
        }
        self.self_destruct_bombs
            .retain(|bomb| tick < bomb.detonate_tick);

        self.detached_body_views
            .retain(|&entity, (view, position, deadline)| {
                if tick >= *deadline {
                    Arc::make_mut(&mut self.retired_entity_ids).insert(entity);
                    self.retired_enemies.push(entity);
                    return false;
                }
                let _ = view.advance(tick, *position);
                true
            });
        for bomb in detonated_bombs {
            if !self.detached_body_views.contains_key(&bomb.entity) {
                Arc::make_mut(&mut self.retired_entity_ids).insert(bomb.entity);
                self.retired_enemies.push(bomb.entity);
            }
            let pilot_definition = self.ability_rules.dva_mech.pilot_body;
            let owner = self
                .player_body_by_owner_mut(bomb.controller)
                .filter(|body| {
                    body.id.entity == bomb.owner && body.body_template == pilot_definition
                });
            if let Some(runtime) = owner.and_then(|body| body.runtime.as_mut()) {
                // 104319 Self-Destruct sends 0592 to the pilot at the end of its fuse.
                let _ = runtime.receive_room_message(
                    bomb.entity,
                    RoomMessage {
                        id: 0x0240_0000_0000_0592,
                        parameters: Default::default(),
                    },
                );
                let _ = runtime.refill_ultimate();
            }
            let origin = [bomb.position[0], bomb.position[1] + 1.0, bomb.position[2]];
            let radius = 20.0_f64;
            let targets: Vec<(u32, Vec3, f64)> = frame_arc
                .as_deref()
                .map(|frame| {
                    frame
                        .candidates()
                        .iter()
                        .filter(|c| {
                            c.entity != bomb.owner
                                && (self.free_for_all || c.team != Some(bomb.team))
                        })
                        .filter_map(|c| {
                            let target_pos = [c.position[0], c.position[1] + 1.0, c.position[2]];
                            let dx = target_pos[0] - origin[0];
                            let dy = target_pos[1] - origin[1];
                            let dz = target_pos[2] - origin[2];
                            let d = dx.hypot(dy).hypot(dz);
                            (d <= radius).then_some((c.entity, target_pos, d))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let death = Death {
                time: now.as_secs_f64(),
                frame: tick,
                killer: bomb.owner,
            };
            for (target, target_pos, d) in targets {
                let dir = if d > 1e-4 {
                    [
                        (target_pos[0] - origin[0]) / d,
                        (target_pos[1] - origin[1]) / d,
                        (target_pos[2] - origin[2]) / d,
                    ]
                } else {
                    [0.0, 1.0, 0.0]
                };
                // Strict world LOS check
                let world_blocked = d > 0.5
                    && frame_arc.as_deref().is_some_and(|frame| {
                        let site = Site {
                            entity: bomb.owner,
                            instance: 0,
                            graph: 0,
                            node: None,
                        };
                        frame
                            .ray_cast(site, tick, origin, dir, d - 0.35)
                            .flatten()
                            .is_some()
                    });
                if world_blocked {
                    continue;
                }
                // Barrier occlusion (Reinhardt/Sigma/Orisa/Winston/Mei Wall blocks Self-Destruct!)
                if let Some((barrier_wire, is_pet, bdist, _)) =
                    self.probe_barrier_ray(Some(bomb.team), self.free_for_all, origin, dir, d)
                {
                    if bdist < d {
                        let dmg = (1000.0 * (1.0 - (bdist / radius) * 0.9)).clamp(100.0, 1000.0);
                        self.damage_barrier_or_deployable(
                            barrier_wire,
                            is_pet,
                            dmg,
                            bomb.owner,
                            tick,
                            now,
                        );
                        continue;
                    }
                }
                let dmg = (1000.0 * (1.0 - (d / radius) * 0.9)).clamp(100.0, 1000.0);
                if let Ok(Some(outcome)) = self.apply_health(
                    target,
                    crate::game_combat::HealthEffect::Damage(dmg),
                    death,
                    now,
                    None,
                ) {
                    if outcome.delta < 0.0 {
                        self.emit_ability_damage_feedback(
                            bomb.owner,
                            target,
                            tick,
                            -outcome.delta,
                            outcome.killed,
                            outcome.elim_fire,
                            None,
                        );
                    }
                }
                let _ =
                    self.queue_combat_impulse(target, tick, [dir[0] * 12.0, 7.5, dir[2] * 12.0]);
            }
        }

        // 4. Autonomous combat pets (Torbjörn Turret 250 HP & Ashe B.O.B. >= 800 HP),
        //    Wrecking Ball Minefield proximity detonation, and
        //    Junkrat Steel Trap proximity root from HeroAbilityRules.
        if let Some(frame) = frame_arc {
            // 4a. Proximity damage retains its existing bounds independently of the observer.
            let mut triggered_mines = Vec::new();
            for (&dep_wire, dep) in &mut self.room_deployables {
                let Some(profile) = &dep.proximity else {
                    continue;
                };
                if dep.vitals.as_ref().is_some_and(|v| v.death().is_some())
                    || tick.saturating_sub(dep.spawned_tick) < profile.arm_ticks
                    || profile
                        .inhibit
                        .and_then(|id| frame.actor_variable(dep_wire, id))
                        .is_some_and(|v| crate::script_expr::truthy(&v))
                {
                    continue;
                }
                let center = [dep.position[0], dep.position[1] + 0.1, dep.position[2]];
                let mut triggered = false;
                let mut victims = Vec::new();
                for c in frame.candidates() {
                    if c.entity == dep.owner
                        || c.entity == dep_wire
                        || (!self.free_for_all && c.team == Some(dep.team))
                    {
                        continue;
                    }
                    let target = frame.actor_target_pose(c.entity, c.position);
                    let distance = target.surface_distance(center, None);
                    if distance > profile.trigger_radius.max(profile.damage_radius)
                        || !frame.aim_point_visible(center, target)
                    {
                        continue;
                    }
                    triggered |= distance <= profile.trigger_radius;
                    if distance <= profile.damage_radius {
                        victims.push((c.entity, target.feet, distance));
                    }
                }
                if triggered {
                    triggered_mines.push((
                        dep_wire,
                        dep.owner,
                        center,
                        profile.hit,
                        profile.impulse.clone(),
                        victims,
                    ));
                }
            }
            for (wire, owner, center, hit, impulse, victims) in triggered_mines {
                if let Some(dep) = self.room_deployables.shift_remove(&wire) {
                    let _ = self.world.despawn(dep.ecs_entity);
                    Arc::make_mut(&mut self.retired_entity_ids).insert(wire);
                    self.retired_enemies.push(wire);
                }
                let death = Death {
                    time: now.as_secs_f64(),
                    frame: tick,
                    killer: owner,
                };
                for (entity, position, distance) in victims {
                    let damage = hit.damage_at(distance, false);
                    let velocity = impulse
                        .as_ref()
                        .and_then(|force| force.delta(center, position, distance, true, 1.0));
                    let impact = crate::game_hitscan::Impact {
                        boost_sources: Default::default(),
                        tags: hit.tags,
                        entity,
                        distance,
                        damage,
                        critical: false,
                        loadout: hit.loadout,
                        impulse: velocity,
                        geometry: None,
                    };
                    if let Ok(Some(outcome)) = self.apply_health(
                        entity,
                        crate::game_combat::HealthEffect::Damage(damage),
                        death,
                        now,
                        Some(&impact),
                    ) {
                        if outcome.delta < 0.0 {
                            self.emit_ability_damage_feedback(
                                death.killer,
                                entity,
                                tick,
                                -outcome.delta,
                                outcome.killed,
                                outcome.elim_fire,
                                impact.loadout,
                            );
                        }
                    }
                    if let Some(velocity) = velocity {
                        let _ = self.queue_combat_impulse(entity, tick, velocity);
                    }
                }
            }

            let trap_rule = self.ability_rules.junkrat_trap.clone();
            let mut triggered_traps: Vec<(u32, u32, u32)> = Vec::new();
            for (&dep_wire, dep) in &self.room_deployables {
                let is_trap = trap_rule.matches_entity(dep.definition)
                    || dep.vitals.as_ref().is_some_and(|v| {
                        (90.0..=110.0).contains(&v.maximum()) && dep.component.is_none()
                    });
                if !is_trap || dep.vitals.as_ref().is_some_and(|v| v.death().is_some()) {
                    continue;
                }
                for c in frame.candidates() {
                    if c.entity == dep.owner || c.entity == dep_wire {
                        continue;
                    }
                    if !self.free_for_all && c.team == Some(dep.team) {
                        continue;
                    }
                    let dist =
                        (c.position[0] - dep.position[0]).hypot(c.position[2] - dep.position[2]);
                    if dist <= trap_rule.trigger_radius
                        && (c.position[1] - dep.position[1]).abs() <= trap_rule.trigger_height
                    {
                        triggered_traps.push((dep_wire, dep.owner, c.entity));
                        break;
                    }
                }
            }
            for (trap_wire, trap_owner, victim) in triggered_traps {
                if let Some(dep) = self.room_deployables.shift_remove(&trap_wire) {
                    let _ = self.world.despawn(dep.ecs_entity);
                    Arc::make_mut(&mut self.retired_entity_ids).insert(trap_wire);
                    self.retired_enemies.push(trap_wire);
                }
                let death = Death {
                    time: now.as_secs_f64(),
                    frame: tick,
                    killer: trap_owner,
                };
                if let Ok(Some(outcome)) = self.apply_health(
                    victim,
                    crate::game_combat::HealthEffect::Damage(trap_rule.damage),
                    death,
                    now,
                    None,
                ) {
                    if outcome.delta < 0.0 {
                        self.emit_ability_damage_feedback(
                            trap_owner,
                            victim,
                            tick,
                            -outcome.delta,
                            outcome.killed,
                            outcome.elim_fire,
                            None,
                        );
                    }
                }
                let st = self.actor_statuses.entry(victim).or_default();
                st.rooted_until = Some(
                    st.rooted_until
                        .unwrap_or(0)
                        .max(tick.saturating_add(trap_rule.root_ticks)),
                );
                self.award_retail_score_event(
                    trap_owner,
                    25,
                    crate::game_progression::SCORE_LABEL_ENEMY_TRAPPED,
                    tick,
                );
                if let Some((owner, _)) = self.resolve_player_owner(trap_owner) {
                    self.scoreboard.record_offensive_assist_link(
                        owner,
                        victim,
                        Self::sim_now_secs(tick),
                    );
                }
            }

            let mut turret_hits = Vec::new();
            for (&pet_wire, pet) in &mut self.room_pets {
                if pet.attach.is_some() || pet.solid_wall {
                    continue;
                }
                let Some(max_hp) = pet
                    .vitals
                    .as_ref()
                    .filter(|v| v.death().is_none())
                    .map(Vitals::maximum)
                else {
                    continue;
                };
                let is_turret = (180.0..=300.0).contains(&max_hp) && pet.component.is_none();
                if pet.summoned_character || !is_turret {
                    continue;
                }

                if pet.ai_fire_cooldown > 0 {
                    pet.ai_fire_cooldown -= 1;
                    continue;
                }
                let origin = [pet.position[0], pet.position[1] + 1.1, pet.position[2]];
                let site = Site {
                    entity: pet_wire,
                    instance: 0,
                    graph: 0,
                    node: None,
                };
                let mut best: Option<(f64, u32, f64, f64)> = None;
                for c in frame.candidates() {
                    if c.entity == pet.owner || c.entity == pet_wire {
                        continue;
                    }
                    if !self.free_for_all && c.team == Some(pet.team) {
                        continue;
                    }
                    let tpos = [c.position[0], c.position[1] + 1.0, c.position[2]];
                    let dx = tpos[0] - origin[0];
                    let dy = tpos[1] - origin[1];
                    let dz = tpos[2] - origin[2];
                    let dist = dx.hypot(dy).hypot(dz);
                    if dist <= 0.1 || dist > 40.0 || best.is_some_and(|(prev, ..)| dist >= prev) {
                        continue;
                    }
                    let dir = [dx / dist, dy / dist, dz / dist];
                    if frame
                        .ray_cast(site, tick, origin, dir, dist - 0.3)
                        .flatten()
                        .is_some()
                    {
                        continue;
                    }
                    best = Some((dist, c.entity, dx, dz));
                }
                if let Some((_, target, dx, dz)) = best {
                    let yaw_rad = dx.atan2(dz);
                    let new_yaw = (yaw_rad * 65_536.0 / std::f64::consts::TAU).round() as i32;
                    if new_yaw != pet.yaw {
                        pet.yaw = new_yaw;
                        pet.published_movement = true;
                    }
                    pet.ai_fire_cooldown = 15;
                    turret_hits.push((pet.owner, target, 14.0));
                } else {
                    pet.ai_fire_cooldown = 6;
                }
            }
            for (owner, target, dmg) in turret_hits {
                let death = Death {
                    time: now.as_secs_f64(),
                    frame: tick,
                    killer: owner,
                };
                if let Ok(Some(outcome)) = self.apply_health(
                    target,
                    crate::game_combat::HealthEffect::Damage(dmg),
                    death,
                    now,
                    None,
                ) {
                    if outcome.delta < 0.0 {
                        self.emit_ability_damage_feedback(
                            owner,
                            target,
                            tick,
                            -outcome.delta,
                            outcome.killed,
                            outcome.elim_fire,
                            None,
                        );
                    }
                }
            }
        }
    }

    /// Scale continuous beam weapon ticks cleanly from `HeroAbilityRules`:
    /// - Symmetra LMB: 1.0x -> 2.0x -> 3.0x (`beam_charge` ramp)
    /// - Echo Focusing Beam: execute multiplier when target HP <= configured ratio
    pub(super) fn scale_continuous_beam_damage(
        &mut self,
        source_wire: u32,
        target_wire: u32,
        base_damage: f64,
        tick: u32,
    ) -> f64 {
        let beam = self.ability_rules.beam_scaling;
        if base_damage <= 0.0
            || base_damage > beam.max_base_tick_damage
            || source_wire == target_wire
        {
            return base_damage;
        }
        let source_body = self
            .players_by_wire
            .get(&source_wire)
            .and_then(|&ent| self.world.get::<super::PlayerBodyState>(ent))
            .map(|p| p.body_template);
        if source_body == Some(beam.symmetra_body) {
            let st = self.actor_statuses.entry(source_wire).or_default();
            st.beam_charge =
                (st.beam_charge + beam.symmetra_charge_per_tick).min(beam.symmetra_max_charge);
            st.beam_last_hit_tick = tick;
            let mult = 1.0 + f64::from(st.beam_charge.floor());
            base_damage * mult
        } else if source_body == Some(beam.echo_body) {
            let low_hp = self
                .by_wire
                .get(&target_wire)
                .and_then(|&ent| self.world.get::<super::BotState>(ent))
                .is_some_and(|b| {
                    b.vitals.total() <= b.vitals.maximum() * beam.echo_execute_hp_ratio
                })
                || self
                    .players_by_wire
                    .get(&target_wire)
                    .and_then(|&ent| self.world.get::<super::PlayerBodyState>(ent))
                    .and_then(|p| p.vitals())
                    .is_some_and(|v| v.total() <= v.maximum() * beam.echo_execute_hp_ratio);
            if low_hp {
                base_damage * beam.echo_execute_multiplier
            } else {
                base_damage
            }
        } else {
            base_damage
        }
    }

    /// Engage Roadhog 2-stage Chain Hook pull (with LOS check in `step_status_effects`).
    pub(super) fn attach_roadhog_hook_pull(
        &mut self,
        puller_wire: u32,
        victim_wire: u32,
        tick: u32,
    ) {
        if puller_wire == victim_wire || self.actor_is_cc_immune(victim_wire, tick) {
            return;
        }
        let hook = self.ability_rules.roadhog_hook;
        let Some((puller_pos, puller_yaw)) = self
            .players_by_wire
            .get(&puller_wire)
            .and_then(|&ent| self.world.get::<super::PlayerBodyState>(ent))
            .map(|p| {
                let pose = p.mover.pose();
                (pose.position, pose.yaw)
            })
        else {
            return;
        };
        let Some(victim_pos) = self
            .sample_health_body(victim_wire)
            .and_then(|s| s.position(&self.world))
        else {
            return;
        };
        let dist = (victim_pos[0] - puller_pos[0]).hypot(victim_pos[2] - puller_pos[2]);
        if !(hook.min_distance..=hook.max_distance).contains(&dist) {
            return;
        }
        let rad = f64::from(puller_yaw) * std::f64::consts::TAU / 65_536.0;
        let (sin_y, cos_y) = rad.sin_cos();
        let dest = [
            puller_pos[0] + sin_y * hook.pull_stop_distance,
            puller_pos[1],
            puller_pos[2] + cos_y * hook.pull_stop_distance,
        ];
        self.apply_actor_stun(victim_wire, tick, hook.pull_ticks);
        let st = self.actor_statuses.entry(victim_wire).or_default();
        st.hook_pull = Some((puller_wire, dest, tick.saturating_add(hook.pull_ticks)));
        self.award_retail_score_event(
            puller_wire,
            25,
            crate::game_progression::SCORE_LABEL_ENEMY_HOOKED,
            tick,
        );
        if let Some((owner, _)) = self.resolve_player_owner(puller_wire) {
            self.scoreboard.record_offensive_assist_link(
                owner,
                victim_wire,
                Self::sim_now_secs(tick),
            );
        }
    }

    /// Detonate owner's oldest Junkrat Concussion Mine for AoE damage +
    /// knockback and zero-self-damage mine-jumping impulse.
    pub(super) fn detonate_owner_concussion_mine(
        &mut self,
        owner_wire: u32,
        tick: u32,
        now: Duration,
    ) {
        let mine = self.ability_rules.junkrat_mine;
        let Some((mine_wire, mine_team, center)) = self
            .room_deployables
            .iter()
            .find(|(_, d)| d.owner == owner_wire && d.definition == mine.entity)
            .map(|(&w, d)| (w, d.team, d.position))
        else {
            return;
        };
        if let Some(dep) = self.room_deployables.shift_remove(&mine_wire) {
            let _ = self.world.despawn(dep.ecs_entity);
            Arc::make_mut(&mut self.retired_entity_ids).insert(mine_wire);
            self.retired_enemies.push(mine_wire);
        }
        let targets: Vec<(u32, Vec3, f64)> = self
            .spatial_frame
            .as_ref()
            .map(|(_, frame)| {
                frame
                    .candidates()
                    .iter()
                    .filter(|c| {
                        c.entity == owner_wire || self.free_for_all || c.team != Some(mine_team)
                    })
                    .filter_map(|c| {
                        let d = (c.position[0] - center[0])
                            .hypot(c.position[2] - center[2])
                            .hypot((c.position[1] + 0.8) - center[1]);
                        (d <= mine.blast_radius).then_some((c.entity, c.position, d))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let death = Death {
            time: now.as_secs_f64(),
            frame: tick,
            killer: owner_wire,
        };
        let falloff_span = 1.0 - mine.min_damage_ratio;
        for (target, pos, d) in targets {
            let dx = pos[0] - center[0];
            let dz = pos[2] - center[2];
            let hlen = dx.hypot(dz).max(1e-4);
            if target == owner_wire {
                // Zero self-damage mine jump!
                let _ = self.queue_combat_impulse(
                    owner_wire,
                    tick,
                    [
                        dx / hlen * mine.self_horizontal_impulse,
                        mine.self_vertical_impulse,
                        dz / hlen * mine.self_horizontal_impulse,
                    ],
                );
            } else {
                let falloff = (1.0 - (d / mine.blast_radius) * falloff_span)
                    .clamp(mine.min_damage_ratio, 1.0);
                if let Ok(Some(outcome)) = self.apply_health(
                    target,
                    crate::game_combat::HealthEffect::Damage(mine.max_damage * falloff),
                    death,
                    now,
                    None,
                ) {
                    if outcome.delta < 0.0 {
                        self.emit_ability_damage_feedback(
                            owner_wire,
                            target,
                            tick,
                            -outcome.delta,
                            outcome.killed,
                            outcome.elim_fire,
                            None,
                        );
                    }
                }
                let _ = self.queue_combat_impulse(
                    target,
                    tick,
                    [
                        dx / hlen * mine.enemy_horizontal_impulse,
                        mine.enemy_vertical_impulse,
                        dz / hlen * mine.enemy_horizontal_impulse,
                    ],
                );
            }
        }
    }

    /// Activate Echo Duplicate (`STUStatescriptStateCreateEntity` -> `STU_0AC15F78`):
    /// look up `target_wire`'s hero body definition, schedule body swap into that hero,
    /// and register the 15s / 0-HP revert back to `original_body`.
    pub(super) fn activate_echo_duplicate(
        &mut self,
        echo_wire: u32,
        target_wire: u32,
        original_body: u64,
        tick: u32,
    ) {
        let Some(owner) = self
            .players_by_wire
            .get(&echo_wire)
            .and_then(|&ent| self.world.get::<super::PlayerBodyState>(ent))
            .map(|p| p.owner)
        else {
            return;
        };
        let target_body = self
            .players_by_wire
            .get(&target_wire)
            .and_then(|&ent| self.world.get::<super::PlayerBodyState>(ent))
            .map(|p| p.body_template)
            .or_else(|| {
                self.by_wire
                    .get(&target_wire)
                    .and_then(|&ent| self.world.get::<super::BotState>(ent))
                    .map(|b| b.bot.spawn.body)
            });
        let Some(target_body) = target_body.filter(|&b| b != 0 && b != original_body) else {
            return;
        };
        let valid_body = self
            .deployable_graphs()
            .is_some_and(|(g, _)| g.bodies().contains_key(&target_body) || g.entity_body(target_body).is_some());
        if !valid_body {
            return;
        }
        self.start_echo_duplicate(owner, original_body, tick);
        self.pending_duplicate_reverts.insert(owner, target_body);
    }

    /// Mercy Resurrect: revive the nearest fallen ally soul anchor (player or
    /// friendly bot) within 5.5m by clearing their respawn timer immediately.
    pub(super) fn try_resurrect_nearest_ally(
        &mut self,
        healer_wire: u32,
        healer_team: u8,
        healer_pos: Vec3,
        tick: u32,
        now: Duration,
    ) -> Option<super::SoulAnchor> {
        let idx = self
            .soul_anchors
            .iter()
            .enumerate()
            .filter(|(_, a)| a.team == healer_team && tick < a.expires_tick)
            .filter_map(|(i, a)| {
                let d = (a.position[0] - healer_pos[0])
                    .hypot(a.position[2] - healer_pos[2])
                    .hypot(a.position[1] - healer_pos[1]);
                (d <= 5.5).then_some((i, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)?;
        let anchor = self.soul_anchors.swap_remove(idx);
        if let Some(bot_wire) = anchor.bot {
            if let Ok(Some(state)) = self.state_mut(bot_wire) {
                if state.bot.dead {
                    state.resurrect_pending = Some((anchor.position, state.bot.yaw, healer_wire));
                    state.respawn_at = Some(now);
                }
            }
        } else {
            self.schedule_player_respawn(anchor.body, now);
        }
        Some(anchor)
    }

    /// Register an active Echo Duplicate transform.
    pub(super) fn start_echo_duplicate(&mut self, owner: u32, original_body: u64, tick: u32) {
        let duration = self.ability_rules.echo_duplicate.duration_ticks;
        self.active_duplicates.insert(
            owner,
            super::DuplicateState {
                original_body,
                expires_tick: tick.saturating_add(duration),
            },
        );
    }

    pub(crate) fn take_pending_duplicate_revert(&mut self, owner: u32) -> Option<u64> {
        self.pending_duplicate_reverts.remove(&owner)
    }

    fn bomb_create(bomb: &super::SelfDestructBomb) -> Option<EntityUpdate> {
        entity_create_update_ext(
            bomb.entity,
            bomb.team,
            HERO_BIT,
            bomb.definition,
            None,
            bomb.position,
            bomb.yaw,
            None,
            None,
            (true, false),
            Some(bomb.controller),
            true,
        )
    }

    pub(super) fn detached_body_projections(
        &self,
    ) -> impl Iterator<Item = crate::script_snapshot_wire::SceneProjection<'_>> {
        self.detached_body_views
            .values()
            .filter_map(|(view, _, _)| view.projection())
    }

    #[cfg(test)]
    pub(crate) fn pet_script_snapshot_for_test(&self, wire: u32) -> Option<&crate::script_init::Snapshot> {
        self.room_pets.get(&wire).and_then(|pet| pet.component.as_ref())
            .or_else(|| self.room_deployables.get(&wire).and_then(|pet| pet.component.as_ref()))?
            .snapshot()
    }

    #[cfg(test)]
    pub(crate) fn room_entity_script_snapshot_for_test(&self, wire: u32) -> Option<&crate::script_init::Snapshot> {
        self.room_pets.get(&wire).and_then(|pet| pet.component.as_ref())
            .or_else(|| self.room_deployables.get(&wire).and_then(|dep| dep.component.as_ref()))
            .and_then(|component| component.snapshot())
    }

    #[cfg(test)]
    pub(crate) fn pet_health_for_test(&self, wire: u32) -> Option<(f64, f64)> {
        let hp = self.room_pets.get(&wire).and_then(|pet| pet.vitals.as_ref())
            .or_else(|| self.room_deployables.get(&wire).and_then(|pet| pet.vitals.as_ref()))?;
        Some((hp.total(), hp.maximum()))
    }

    pub(crate) fn summoned_character_projections(
        &self,
    ) -> impl Iterator<Item = (crate::script_snapshot_wire::SceneProjection<'_>, Option<Vec<u16>>)> {
        self.room_pets
            .values()
            // Ordinary pets carry authored visual roots too. An AI association
            // or a later PlayScript is not a prerequisite for delivering them.
            .filter_map(|pet| {
                let snapshot = pet.component.as_ref()?.snapshot()?;
                let graphs = &pet.world.as_ref()?.graphs;
                // The mover, model controls and weapon are independent scripts on
                // the same actor. Keep complete branches when a utility root
                // lacks a server observation.
                let selected = if snapshot.initialization_complete() {
                    None
                } else {
                    let mut ids = Vec::new();
                    for &id in snapshot.instances.keys() {
                        let mut ancestor = Some(id);
                        while let Some(current) = ancestor {
                            let branch = snapshot.instances.get(&current)?;
                            if branch.is_server_only() || graphs.graph(branch.graph).is_none_or(|graph|
                                snapshot.diagnostics.iter().any(|d| d.site.instance == current &&
                                    crate::script_snapshot_wire::SnapshotEncoder::scene_diagnostic_blocks(graph, d)))
                            {
                                break;
                            }
                            ancestor = branch.parent.map(|parent| parent.0);
                        }
                        if ancestor.is_none() {
                            ids.push(id);
                        }
                    }
                    if ids.is_empty() {
                        return None;
                    }
                    Some(ids)
                };
                #[cfg(test)]
                if pet.summoned_character
                    && (snapshot.now_ms / 16) % 64 == 0
                    && std::env::var_os("ORPHEUS_COMPANION_PRESENTATION_TRACE").is_some()
                {
                    let branches: Vec<_> = snapshot.instances.iter().map(|(&id, instance)| {
                        let included = selected.as_ref().is_none_or(|ids| ids.contains(&id));
                        let active: Vec<_> = instance.states.iter().filter(|(_, state)| state.active)
                            .filter_map(|(&raw, _)| Some(graphs.graph(instance.graph)?.state(usize::from(raw))?.pos))
                            .take(14).collect();
                        (id, format!("{:04X}", instance.graph), instance.parent, included, active)
                    }).collect();
                    eprintln!("companion presentation time={} branches={branches:?} diagnostics={:?}",
                        snapshot.now_ms, snapshot.diagnostics.iter().take(10).collect::<Vec<_>>());
                }
                Some((crate::script_snapshot_wire::SceneProjection {
                    snapshot,
                    encoder: crate::script_snapshot_wire::SnapshotEncoder::new(
                        graphs,
                        self.script_codecs.as_deref()?,
                    ),
                }, selected))
            })
    }

    /// Keep the abandoned mech visible to current and joining peers throughout its fuse.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn_self_destruct_bomb(
        &mut self,
        detached: (u32, Option<crate::script_player::DetachedBodyPresentation>),
        controller: u32,
        team: u8,
        position: Vec3,
        velocity: Vec3,
        yaw: i32,
        tick: u32,
    ) {
        let Some(owner) = self
            .player_body_by_owner(controller)
            .map(|body| body.id.entity)
        else {
            return;
        };
        let rule = self.ability_rules.dva_mech;
        let bomb = super::SelfDestructBomb {
            entity: detached.0,
            controller,
            owner,
            definition: rule.meka_body,
            yaw,
            team,
            position,
            velocity: if velocity[0].hypot(velocity[2]) > rule.self_destruct_min_speed {
                velocity
            } else {
                [0.0; 3]
            },
            detonate_tick: tick.saturating_add(rule.self_destruct_fuse_ticks),
        };
        if let Some(update) = Self::bomb_create(&bomb) {
            if let Some(view) = detached.1 {
                // The 3s authored timer runs on integral 16ms frames. Keep the
                // terminal action available across the following send intervals.
                self.detached_body_views.insert(
                    bomb.entity,
                    (view, position, bomb.detonate_tick.saturating_add(12)),
                );
            }
            self.created.push(update);
            self.self_destruct_bombs.push(bomb);
        }
    }

    /// D.Va Call Mech crush: AoE damage + knockback to nearby enemies.
    pub(crate) fn apply_call_mech_crush(
        &mut self,
        owner_wire: u32,
        team: u8,
        center: Vec3,
        tick: u32,
        now: Duration,
    ) {
        let dva = self.ability_rules.dva_mech;
        let targets: Vec<(u32, Vec3)> = self
            .spatial_frame
            .as_ref()
            .map(|(_, frame)| {
                frame
                    .candidates()
                    .iter()
                    .filter(|c| {
                        c.entity != owner_wire && (self.free_for_all || c.team != Some(team))
                    })
                    .filter_map(|c| {
                        let d = (c.position[0] - center[0])
                            .hypot(c.position[2] - center[2])
                            .hypot(c.position[1] - center[1]);
                        (d <= dva.call_mech_crush_radius).then_some((c.entity, c.position))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let death = Death {
            time: now.as_secs_f64(),
            frame: tick,
            killer: owner_wire,
        };
        for (target, pos) in targets {
            let dx = pos[0] - center[0];
            let dz = pos[2] - center[2];
            let len = dx.hypot(dz).max(1e-4);
            if let Ok(Some(outcome)) = self.apply_health(
                target,
                crate::game_combat::HealthEffect::Damage(dva.call_mech_crush_damage),
                death,
                now,
                None,
            ) {
                if outcome.delta < 0.0 {
                    self.emit_ability_damage_feedback(
                        owner_wire,
                        target,
                        tick,
                        -outcome.delta,
                        outcome.killed,
                        outcome.elim_fire,
                        None,
                    );
                }
            }
            let _ = self.queue_combat_impulse(target, tick, [dx / len * 9.0, 5.5, dz / len * 9.0]);
        }
    }

    /// Retire only after the actor's final effects/messages have settled.
    pub(super) fn retire_scripted_pets(&mut self) {
        let retired:Vec<_> = self.room_pets.iter().filter_map(|(&wire,pet)|
            pet.world.as_ref().is_some_and(|world|world.retire_requested).then_some(wire)
        ).collect();
        for wire in retired {
            #[cfg(test)]
            if std::env::var_os("ORPHEUS_TEMPORARY_CONTROL_TRACE").is_some() {
                let pet=&self.room_pets[&wire];
                eprintln!("pet {:08x} retirement final pools{:?} source{:08x}",wire,
                    pet.vitals.as_ref().map(|hp|(hp.total(),hp.death())),pet.owner);
            }
            self.despawn_room_pet(wire);
        }
    }

    pub(super) fn drain_deployable_script_requests(
        &mut self,
    ) -> Vec<(u32, Vec<RoomScriptRequest>)> {
        let mut out = Vec::new();
        for (&wire,pet) in &mut self.room_pets {
            if let Some(world) = pet.world.as_mut() {
                let mut reqs = world.script_requests.take();
                for request in &mut reqs {
                    request.retain_authored_sender(super::SampledBody {wire,entity:pet.ecs_entity});
                }
                if !reqs.is_empty() {
                    out.push((pet.owner, reqs));
                }
            }
        }
        for (&wire,deployable) in &mut self.room_deployables {
            if let Some(world) = deployable.world.as_mut() {
                let mut reqs = world.script_requests.take();
                for request in &mut reqs {
                    request.retain_authored_sender(super::SampledBody {wire,entity:deployable.ecs_entity});
                }
                if !reqs.is_empty() {
                    out.push((deployable.owner, reqs));
                }
            }
        }
        out
    }

    #[cfg(test)]
    pub(crate) fn active_room_pets(&self) -> usize {
        self.room_pets.len()
    }

    #[cfg(test)]
    pub(crate) fn active_room_deployables(&self) -> usize {
        self.room_deployables.len()
    }
}

fn queue_deployable_volley_hits(
    component: &Component,
    world: &mut DeployableWorld,
    shots: &[ReportedShot],
    tick: u32,
) {
    let Some(frame) = world.spatial_frame.clone() else {
        return;
    };
    let origin = [
        world.position[0],
        world.position[1] + 0.85,
        world.position[2],
    ];
    for report in shots {
        let shot = report.event;
        let Some(node) = component.shot_node(&shot) else {
            continue;
        };
        let amount = node
            .field("m_6396149F")
            .and_then(|v| v.get("m_modifyHealth"))
            .and_then(|v| v.get("m_amount"))
            .or_else(|| node.field("m_modifyHealth").and_then(|v| v.get("m_amount")))
            .and_then(|expr| component.evaluate_shot_config(&shot, expr, world).ok())
            .and_then(|v| match v {
                Value::Float(n) if n.is_finite() => Some(n),
                Value::Integer(n) => Some(n as f64),
                _ => None,
            })
            .unwrap_or(0.0);
        if amount == 0.0 {
            continue;
        }
        let max_range = node
            .field("m_range")
            .or_else(|| node.field("m_244723D6"))
            .and_then(|expr| component.evaluate_shot_config(&shot, expr, world).ok())
            .and_then(|v| match v {
                Value::Float(n) if n.is_finite() && n > 0.0 => Some(n),
                Value::Integer(n) if n > 0 => Some(n as f64),
                _ => None,
            })
            .unwrap_or(40.0);
        let filter = node.field("m_filter");
        let team_mode = filter
            .and_then(|f| f.get("m_66747E7D"))
            .and_then(Json::as_u64)
            .unwrap_or(0);
        let hostile_flag = filter
            .and_then(|f| f.get("m_89831602"))
            .and_then(Json::as_u64)
            .unwrap_or(0);
        let site = Site {
            entity: world.entity,
            instance: shot.instance,
            graph: shot.graph,
            node: Some(shot.raw_state),
        };
        let mut best: Option<(f64, u32)> = None;
        for candidate in frame.candidates() {
            if candidate.entity == world.entity || candidate.entity == world.owner {
                continue;
            }
            let team_ok = match (team_mode, hostile_flag) {
                (1, 0) => candidate.team == Some(world.team),
                (2, _) | (_, 1) => candidate.team != Some(world.team),
                _ if amount > 0.0 => candidate.team == Some(world.team),
                _ => candidate.team != Some(world.team),
            };
            if !team_ok {
                continue;
            }
            let target_pos = [
                candidate.position[0],
                candidate.position[1] + 1.0,
                candidate.position[2],
            ];
            let dx = target_pos[0] - origin[0];
            let dy = target_pos[1] - origin[1];
            let dz = target_pos[2] - origin[2];
            let dist = dx.hypot(dy).hypot(dz);
            if dist <= 1e-4 || dist > max_range {
                continue;
            }
            if best.is_some_and(|(prev, _)| dist >= prev) {
                continue;
            }
            let dir = [dx / dist, dy / dist, dz / dist];
            if let Some(Some(hit)) = frame.ray_cast(site, tick, origin, dir, dist) {
                if hit.distance + 0.35 < dist {
                    continue;
                }
            }
            best = Some((dist, candidate.entity));
        }
        if let Some((_, target)) = best {
            if amount < 0.0 {
                let _ = world.script_requests.queue_contact_damage(
                    &frame,
                    tick,
                    -amount,
                    &[(target, None)],
                );
            } else {
                let _ = world.script_requests.queue_health(&frame, target, amount);
            }
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn declared_static_actor_scripts_publish_without_combat_special_cases() {
        let contract: Json = serde_json::from_str(include_str!(
            "../../../fixtures/behavior/room-script-actor-publication-v1.json"
        ))
        .unwrap();
        let definition = asset_guid(&contract["definition"]).unwrap();
        let position: Vec3 = serde_json::from_value(contract["position"].clone()).unwrap();
        for case in contract["cases"].as_array().unwrap() {
            let mut bundle = contract["bundle"].clone();
            bundle["persistent_projectiles"][contract["definition"].as_str().unwrap()] = json!({
                "graphs":[{"graph":case["graph"],"m_75408640":0,"m_1EB5A024":[]}],
                "graph_refs":[], "components":case["components"]
            });
            let graphs = Arc::new(GraphStore::from_json(bundle.to_string().as_bytes()).unwrap());
            let mut room = RoomSimulation::new(Vec::new()).unwrap();
            room.set_script_graphs(graphs, 1);
            if case["codecs"] == true {
                room.set_script_codecs(Arc::new(
                    crate::script_codecs::CodecTable::from_json(
                        crate::script_snapshot_wire::FIXTURE_CODECS,
                    )
                    .unwrap(),
                ));
            }
            let actor = room
                .spawn_projectile_actor(
                    0xa000_0101,
                    0,
                    ImpactSpawn {
                        definition,
                        on_spawn_graph: None,
                    },
                    position,
                    0,
                    100,
                    false,
                )
                .unwrap();
            assert!(
                room.room_deployables[&actor]
                    .native_projectile_token
                    .is_none()
            );
            assert!(room.room_deployables[&actor].pull.is_none());
            assert!(room.room_deployables[&actor].fuse.is_none());
            let published = room
                .projectile_actor_projections()
                .any(|(view, _)| view.snapshot.entity == actor);
            assert_eq!(
                published,
                case["published"].as_bool().unwrap(),
                "{}",
                case["name"]
            );
            if published {
                room.retire_projectile_controller(actor);
                assert!(
                    !room
                        .projectile_actor_projections()
                        .any(|(view, _)| view.snapshot.entity == actor)
                );
            }
        }
    }

    const WRECKING_BALL_MINE_DEF: u64 = 0x0400_0000_0000_2578;
    const MINE_ARM_TICKS: u32 = 94;
    use super::*;
    use crate::{
        mover::VelocityChange,
        mover_modifiers::{Operation as ModOp, SPEED_SLOT},
        script_init::{PetSpawn, VelocityOp},
    };
    use serde_json::json;

    #[derive(Default)]
    struct StubWorld {
        owner: u32,
        spawned: Vec<(u32, PetSpawn)>,
        despawned: Vec<u32>,
        velocity_ops: Vec<(u32, Vec<VelocityOp>)>,
    }

    impl ScriptWorld for StubWorld {
        fn admits_generic_player_runtime(&self, site: Site) -> bool {
            site.entity == self.owner
        }

        fn entity_variable(&mut self, _entity: u32, _id: u32) -> Option<Value> {
            None
        }

        fn position(&mut self, entity: u32) -> Option<[f64; 3]> {
            (entity == self.owner).then_some([1.0, 2.0, 3.0])
        }

        fn spawn_pet(&mut self, site: Site, spawn: PetSpawn) -> Option<u32> {
            if site.entity != self.owner {
                return None;
            }
            let id = 0xc008_0042;
            self.spawned.push((id, spawn));
            Some(id)
        }

        fn despawn_pet(&mut self, site: Site, entity: u32) -> bool {
            if site.entity != self.owner {
                return false;
            }
            self.despawned.push(entity);
            true
        }

        fn apply_velocity_ops(&mut self, site: Site, frame: u32, ops: &[VelocityOp]) -> bool {
            if site.entity != self.owner {
                return false;
            }
            self.velocity_ops.push((frame, ops.to_vec()));
            true
        }
    }

    pub(super) fn single_state_store(state_node: Json) -> Arc<GraphStore> {
        let bundle = json!({
            "version": 1,
            "bodies": {},
            "missing": [],
            "graphs": [{
                "index": 1,
                "items": 2,
                "states": [1],
                "entries": [0],
                "remote": [],
                "sync_vars": [],
                "containers": {},
                "unknown_nodes": [],
                "fields": {},
                "header": {
                    "m_nodesBitCount": 4,
                    "m_statesBitCount": 4,
                    "m_remoteSyncNodesBitCount": 4,
                    "m_syncVarsBitCount": 4
                },
                "nodes": [
                    {
                        "pos": 0, "uid": 0, "rid": 0, "remote": -1,
                        "class": "STUStatescriptEntry",
                        "state": null, "server_only": false, "client_only": false,
                        "fields": {
                            "m_outPlug": {
                                "$": "STUStatescriptOutputPlug",
                                "links": [[1, "m_beginPlug"]]
                            }
                        }
                    },
                    state_node
                ]
            }]
        });
        Arc::new(GraphStore::from_json(bundle.to_string().as_bytes()).unwrap())
    }

    #[test]
    fn summoned_entity_hostility_uses_its_team_and_captured_free_for_all_rules() {
        let fixture: Json = serde_json::from_str(include_str!(
            "../../../fixtures/behavior/pet-hostility-filter-v1.json"
        )).unwrap();
        let graphs = single_state_store(json!({
            "pos":1,"uid":1,"rid":1,"remote":-1,
            "class":"STUStatescriptState","state":0,
            "server_only":false,"client_only":false,"fields":{
                "m_2BBEEAB8":1,"m_beginPlug":{"$":"STUStatescriptInputPlug","links":[]}
            }
        }));
        let wire = 0xc008_7100;
        let site = Site { entity:wire, instance:1, graph:1, node:Some(1) };
        for case in fixture["cases"].as_array().unwrap() {
            let bots = super::super::tests::fixture_bots();
            let target = bots[0].entity;
            let mut room = RoomSimulation::new(bots).unwrap();
            room.enable_spatial_queries(case["free_for_all"].as_bool().unwrap(),
                Arc::new(super::super::tests::fixture_ground()), super::super::RoomSpatialNeeds::Queries);
            let frame = room.capture_spatial_frame(10).unwrap().unwrap();
            let (_, world) = start_entity_vm(Arc::clone(&graphs),1,wire,0xa000_0101,None,
                case["pet_team"].as_u64().unwrap() as u8,0x0400_0000_0000_7110,
                [0.;3],None,10,Some(frame),None,Some(1),true);
            let world = world.unwrap();
            let expected = Some(case["hostile"].as_bool().unwrap());
            assert_eq!(world.entities_hostile(site,wire,target,false),expected,"{case}");
            assert_eq!(world.entities_hostile(site,target,wire,false),expected,"{case}");
            assert_eq!(world.entities_hostile(site,wire,wire,false),Some(false));
            assert_eq!(world.entities_hostile(site,wire,0,false),Some(false));
            assert_eq!(world.entities_hostile(site,wire,0xa000_ffff,false),None);
            assert_eq!(world.entities_hostile(Site { entity:wire+1,..site },wire,target,false),None);
        }
    }

    #[test]
    fn summoned_entity_retirement_preserves_its_final_authored_effects() {
        let contract:Json=serde_json::from_str(include_str!(
            "../../../fixtures/behavior/pet-script-retirement-v1.json"
        )).unwrap();
        let mut bots=super::super::tests::fixture_bots();
        Arc::get_mut(&mut bots[1].spawn).expect("unshared synthetic spawn").team=0;
        let (owner,target)=(bots[0].entity,bots[1].entity);
        let graphs=single_state_store(json!({
            "pos":1,"uid":1,"rid":1,"remote":-1,
            "class":"STUStatescriptState","state":0,
            "server_only":false,"client_only":false,"fields":{
                "m_2BBEEAB8":1,"m_beginPlug":{"$":"STUStatescriptInputPlug","links":[]}
            }
        }));
        let mut room=RoomSimulation::new(bots).unwrap();
        room.enable_spatial_queries(false,Arc::new(super::super::tests::fixture_ground()),
            super::super::RoomSpatialNeeds::Queries);
        room.set_script_graphs(graphs,1);
        let wire=0xc008_7100;
        room.spawn_room_pet(owner,1,wire,0x0400_0000_0000_7110,None,[0.;3],0,Some(100.),None,10);
        let caller=Site {entity:owner,instance:1,graph:1,node:None};
        room.play_pet_script(wire,caller,&PlayScript {source:owner,graph:1,policy:2,
            auto_retire:false,parameters:Vec::new(),overrides:Vec::new()},10);
        room.prepare_spatial_frame(11).unwrap();
        let frame=room.spatial_frame().unwrap();
        let site=Site {entity:wire,instance:1,graph:1,node:Some(1)};
        let damage=contract["input"]["final_damage"].as_f64().unwrap();
        let world=room.room_pets.get_mut(&wire).unwrap().world.as_mut().unwrap();
        world.spatial_frame=Some(frame);
        assert!(world.queue_health_change(site,target,-damage));
        assert!(world.request_corpse_retirement(site,wire,false));
        room.advance_deployables(11);
        assert!(room.room_pets.contains_key(&wire),"final requests must retain their emitter until settlement");
        assert_eq!(room.body_healths().unwrap()[&target],100.);
        room.settle_authored_requests(11,Duration::from_millis(176)).unwrap();
        assert_eq!(room.body_healths().unwrap()[&target],100.-damage);
        assert!(!room.room_pets.contains_key(&wire),"DeleteSelf must retire a living summoned body");
        assert!(room.take_retired_enemies().contains(&wire));
        room.settle_authored_requests(12,Duration::from_millis(192)).unwrap();
        assert_eq!(room.body_healths().unwrap()[&target],100.-damage,"the final effect is applied once");
        assert!(room.take_retired_enemies().is_empty());
    }

    #[test]
    fn summoned_entity_acknowledgement_keeps_its_sender_and_rejects_retired_generations() {
        use crate::{mover_settings::MoverCatalog,scene_assets::BotQueries};
        let contract:Json=serde_json::from_str(include_str!(
            "../../../fixtures/behavior/pet-authored-message-sender-v1.json"
        )).unwrap();
        let input=&contract["input"];
        let topic=asset_guid(&input["topic"]).unwrap();
        let sender_var=input["sender_variable"].as_u64().unwrap() as u32;
        let payload_var=input["payload_variable"].as_u64().unwrap() as u32;
        let parameter=input["payload_parameter"].as_u64().unwrap() as u32;
        let graphs=Arc::new(GraphStore::from_json(&serde_json::to_vec(&input["bundle"]).unwrap()).unwrap());
        let bots=super::super::tests::fixture_bots();
        let owner=bots[0].entity;
        let ground=Arc::new(super::super::tests::fixture_ground());
        let movers=MoverCatalog::default();
        let queries=BotQueries::new(false,&movers,&ground,None);
        let mut room=RoomSimulation::new(bots).unwrap();
        room.enable_stock_bot_scripts(graphs,Arc::new(crate::script_codecs::CodecTable::from_json(
            r#"{"classes":{}}"#).unwrap()),1);
        room.enable_spatial_queries(false,Arc::clone(&ground),super::super::RoomSpatialNeeds::Queries);
        let frame=crate::game_clock::FIRST_TICK+1;
        let pet=0xc008_7100;
        room.spawn_room_pet(owner,1,pet,0x0400_0000_0000_7110,None,[0.;3],0,Some(100.),None,frame);
        let send=|room:&mut RoomSimulation,wire,payload,tick| {
            room.prepare_spatial_frame(tick).unwrap();
            let spatial=room.spatial_frame().unwrap();
            let world=room.room_pets.get_mut(&wire).unwrap().world.as_mut().unwrap();
            world.spatial_frame=Some(spatial);
            let site=Site {entity:wire,instance:1,graph:1,node:Some(1)};
            assert!(world.send_message(site,owner,topic,&Variables::from([(parameter,payload)])));
        };
        let read=|room:&RoomSimulation,id| room.enemy_projections().unwrap()
            .find(|projection|projection.snapshot.entity==owner).unwrap()
            .snapshot.instances.values().find_map(|instance|instance.variables.get(&id)).cloned();
        send(&mut room,pet,Value::Entity(pet),frame);
        room.settle_authored_requests(frame,Duration::ZERO).unwrap();
        assert_eq!(read(&room,sender_var),None,"the acknowledgement is queued for the next frame");
        room.finish_tick(&queries,frame+1,Duration::ZERO).unwrap();
        assert_eq!(read(&room,sender_var),Some(Value::Entity(pet)),
            "crediting the owner must not turn its pet's acknowledgement into a rejected self-message");
        assert_eq!(read(&room,payload_var),Some(Value::Entity(pet)));

        let reused=pet+1;
        room.spawn_room_pet(owner,1,reused,0x0400_0000_0000_7110,None,[0.;3],0,Some(100.),None,frame+2);
        send(&mut room,reused,Value::Integer(99),frame+2);
        let mut pending=room.drain_deployable_script_requests();
        assert_eq!(pending.len(),1);
        let (_,requests)=pending.pop().unwrap();
        room.despawn_room_pet(reused);
        room.spawn_room_pet(owner,1,reused,0x0400_0000_0000_7110,None,[0.;3],0,Some(100.),None,frame+2);
        room.settle_test_script_requests(owner,requests,frame+2).unwrap();
        room.finish_tick(&queries,frame+3,Duration::ZERO).unwrap();
        assert_eq!(read(&room,sender_var),Some(Value::Entity(pet)));
        assert_eq!(read(&room,payload_var),Some(Value::Entity(pet)),
            "a replacement with the same wire ID cannot revive the old emitter's pending message");
    }

    #[test]
    fn health_bearing_pets_publish_damage_ratio_inputs() {
        let fixture: Json = serde_json::from_str(include_str!(
            "../../../fixtures/behavior/entity-health-presentation-v1.json"
        )).unwrap();
        let initial = fixture["initial_health"].as_f64().unwrap();
        let damage = fixture["damage"].as_f64().unwrap();
        let definition = 0x0400_0000_0000_7110;
        let wire = 0xc008_7100;
        let owner = 0xa000_0101;
        let graphs = single_state_store(json!({
            "pos":1,"uid":1,"rid":1,"remote":-1,
            "class":"STUStatescriptState","state":0,
            "server_only":false,"client_only":false,"fields":{
                "m_2BBEEAB8":1,"m_beginPlug":{"$":"STUStatescriptInputPlug","links":[]}
            }
        }));
        let mut room = RoomSimulation::new(Vec::new()).unwrap();
        room.set_script_graphs(graphs,1);
        room.spawn_room_pet(owner,0,wire,definition,None,[0.,0.,0.],0,Some(initial),None,10);
        let caller = Site {entity:owner,instance:1,graph:1,node:None};
        let played = PlayScript {source:owner,graph:1,policy:2,auto_retire:false,
            parameters:Vec::new(),overrides:Vec::new()};
        room.play_pet_script(wire,caller,&played,10);
        let hp = |room: &RoomSimulation| {
            let snapshot = room.room_pets[&wire].component.as_ref().unwrap().snapshot().unwrap();
            (snapshot.variables.get(&crate::script_init::OWNER_HEALTH).cloned(),
             snapshot.variables.get(&1762).cloned())
        };
        assert_eq!(hp(&room),(Some(Value::Float(initial)),Some(Value::Float(initial))));
        assert_eq!(room.damage_barrier_or_deployable(wire,true,damage,owner+1,11,Duration::ZERO),damage);
        room.advance_deployables(12);
        assert_eq!(hp(&room),(Some(Value::Float(initial-damage)),Some(Value::Float(initial))));
        assert_eq!(room.room_pets[&wire].vitals.as_ref().unwrap().maximum(),initial);
    }

    #[test]
    fn ordinary_pet_ownership_is_published_from_authored_component_metadata() {
        let fixture: Json = serde_json::from_str(include_str!(
            "../../../fixtures/behavior/pet-owner-presentation-v1.json"
        )).unwrap();
        let graphs = Arc::new(GraphStore::from_json(
            fixture["bundle"].to_string().as_bytes()
        ).unwrap());
        let owner = 0xa000_0101;
        let mut room = RoomSimulation::new(Vec::new()).unwrap();
        room.set_script_graphs(graphs, 1);
        room.set_script_codecs(Arc::new(crate::script_codecs::CodecTable::from_json(
            r#"{"classes":{}}"#
        ).unwrap()));
        for (index, case) in fixture["cases"].as_array().unwrap().iter().enumerate() {
            let definition = asset_guid(&case["definition"]).unwrap();
            let wire = 0xc008_7100 + index as u32;
            room.spawn_room_pet(owner, 0, wire, definition, Some(owner),
                [0., 0., 0.], 0, None, Some([0., 1., 1.]), 10);
            assert!(room.summoned_character_projections().any(|(view, _)| view.snapshot.entity == wire),
                "an ordinary pet's authored root must reach scene delivery without a later PlayScript");
            let pet = &room.room_pets[&wire];
            assert!(!pet.summoned_character);
            let update = pet.create(wire).unwrap();
            let Some(Operation::Create(create)) = update.operation else { panic!("pet create") };
            let ownership = create.components.iter().find(|c| c.index == 72);
            if case["owner_component"] == true {
                assert_eq!(ownership.unwrap().fields,
                    [Some(crate::world::ComponentValue::Entity(owner))]);
            } else {
                assert!(ownership.is_none());
            }
        }
    }

    #[test]
    fn pet_state_spawns_writes_output_variable_and_despawns_on_end() {
        let graphs = single_state_store(json!({
            "pos": 1, "uid": 1, "rid": 1, "remote": -1,
            "class": "STUStatescriptStatePet",
            "state": 0, "server_only": false, "client_only": false,
            "fields": {
                "m_2BBEEAB8": 1,
                "m_beginPlug": { "$": "STUStatescriptInputPlug", "links": [] },
                "m_entityDefinition": { "$": "STU_8556841E", "m_entityDef": "0x040000000000011A" },
                "m_position": { "$": "STUConfigVarDynamic", "m_60DB8F99": 1, "m_identifier": 70 },
                "m_AD8E614B": { "$": "STUConfigVarDynamic", "m_60DB8F99": 1, "m_identifier": 71 },
                "m_888BCD8B": { "$": "STUConfigVarBone", "m_bone": "0x088000000000008C" },
                "m_AA26E7DD": { "$": "STU_B5A0CAF0" },
                "m_B3019338": { "$": "STUConfigVarDynamic", "m_60DB8F99": 0, "m_identifier": 38 }
            }
        }));
        let owner = 0xa000_0101;
        let mut world = StubWorld {
            owner,
            ..Default::default()
        };
        let point = [31., 3., -22.];
        let axis = [0., 0., -1.];
        let mut component = Component::start(
            graphs,
            owner,
            Variables::from([
                (70, Value::Array(vec![Value::Vector(point)])),
                (71, Value::Array(vec![Value::Vector(axis)])),
            ]),
            vec![Root::new(1, 1)],
            1,
            &mut world,
            MAX_INIT_WORK,
        )
        .unwrap();
        assert_eq!(world.spawned.len(), 1);
        assert_eq!(world.spawned[0].0, 0xc008_0042);
        assert_eq!(world.spawned[0].1.definition, 0x0400_0000_0000_011a);
        assert_eq!(world.spawned[0].1.attach, Some(owner));
        assert_eq!(world.spawned[0].1.position, Some(point));
        assert_eq!(world.spawned[0].1.direction, Some(axis));
        let snap = component.snapshot().unwrap();
        assert_eq!(
            snap.instances[&1].variables.get(&38),
            Some(&Value::Entity(0xc008_0042))
        );

        component.debug_end_state(1, 0, &mut world).unwrap();
        assert_eq!(world.despawned, vec![0xc008_0042]);
        let snap = component.snapshot().unwrap();
        assert_eq!(snap.instances[&1].variables.get(&38), Some(&Value::Null));
    }

    #[test]
    fn landed_projectile_target_filter_inherits_each_owner_team() {
        use crate::world::{ComponentValue, Operation};
        use sha2::{Digest, Sha256};

        let fixture: Json = serde_json::from_str(include_str!(
            "../../../fixtures/behavior/projectile-impact-spawn-v1.json"
        ))
        .unwrap();
        let mut sim = RoomSimulation::new(Vec::new()).unwrap();
        sim.set_script_graphs(proximity::fixture(WRECKING_BALL_MINE_DEF), 1);
        for case in fixture["landed_team_filters"].as_array().unwrap() {
            let team = u8::try_from(case["owner_team"].as_u64().unwrap()).unwrap();
            let expected = case["component_26"].as_u64().unwrap();
            sim.spawn_impact_deployable(
                0xa000_0101,
                team,
                ImpactSpawn {
                    definition: WRECKING_BALL_MINE_DEF,
                    on_spawn_graph: None,
                },
                [1.0, 2.0, 3.0],
                0,
                1,
            );
            let updates = sim.take_created();
            assert_eq!(updates.len(), 1);
            let Some(Operation::Create(create)) = &updates[0].operation else {
                panic!("expected the landed projectile create");
            };
            let filter = create.components.iter().find(|c| c.index == 26).unwrap();
            assert_eq!(filter.fields, [Some(ComponentValue::Id(expected))]);
            // The pinned Python writer accepts components in caller order. Encode 26 then 51 on both sides.
            let wire = crate::world::create(0, create).unwrap();
            assert_eq!(wire.bit_len(), 632);
            assert_eq!(
                format!("{:x}", Sha256::digest(wire.into_bytes())),
                case["aligned_create_sha256"].as_str().unwrap()
            );
            let entity = updates[0].entity;
            let damage = fixture["late_observer"]["damage"].as_f64().unwrap();
            assert_eq!(
                sim.damage_barrier_or_deployable(entity, false, damage, 2, 2, Duration::ZERO),
                damage
            );
            let current = fixture["late_observer"]["remaining_health"]
                .as_f64()
                .unwrap();
            let mut expected = create.clone();
            let health = expected
                .components
                .iter_mut()
                .find(|c| c.index == 51)
                .unwrap();
            let Some(ComponentValue::Blob20(pool)) = &mut health.fields[0] else {
                panic!("missing base health pool");
            };
            pool[8..12].copy_from_slice(&(current as f32).to_le_bytes());
            let late = sim
                .deployable_creates()
                .find(|u| u.entity == entity)
                .unwrap();
            assert_eq!(late.operation, Some(Operation::Create(expected)));
        }
    }

    #[test]
    fn room_pet_and_impact_deployable_replicate_and_expire() {
        let mut sim = RoomSimulation::new(Vec::new()).unwrap();
        let owner = 0xa000_0101;
        let pet_id = next_pet_wire_id();
        sim.spawn_room_pet(
            owner,
            0,
            pet_id,
            0x0400_0000_0000_0223,
            None,
            [3.0, 1.0, -4.0],
            0,
            None,
            None,
            10,
        );
        assert_eq!(sim.active_room_pets(), 1);
        let created = sim.take_created();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].entity, pet_id);

        sim.spawn_impact_deployable(
            owner,
            0,
            ImpactSpawn {
                definition: 0x0400_0000_0000_14a1,
                on_spawn_graph: None,
            },
            [5.0, 0.0, 2.0],
            0,
            10,
        );
        assert_eq!(sim.active_room_deployables(), 1);
        let dep_creates = sim.take_created();
        assert_eq!(dep_creates.len(), 1);
        let dep_wire = dep_creates[0].entity;

        // Advancing past scriptless TTL retires the deployable automatically.
        sim.advance_deployables(10 + SCRIPTLESS_DEPLOYABLE_TICKS);
        assert_eq!(sim.active_room_deployables(), 0);
        assert!(sim.take_retired_enemies().contains(&dep_wire));

        // Retiring the owner cleans up active pets cleanly.
        sim.retire_owner_pets_and_deployables(owner);
        assert_eq!(sim.active_room_pets(), 0);
        assert!(sim.take_retired_enemies().contains(&pet_id));
    }

    #[test]
    fn late_observers_receive_live_deployables_and_their_retirement() {
        use std::borrow::Borrow;

        use crate::{
            game_egress::GameEgress,
            game_heroes::HeroCatalog,
            game_replication::WorldDelivery,
            match_scene::{PlayerAppearance, PlayerCard},
            scene_assets::PreparedScene,
            world::health,
        };

        #[derive(serde::Deserialize)]
        struct Input {
            spawn_tick: u32,
            join_tick: u32,
            expire_tick: u32,
            definition: String,
            health: f64,
            positions: [[f64; 3]; 2],
            observed_positions: [[f64; 3]; 2],
            observed_yaws: [i32; 2],
            damage_before_join: [f64; 2],
            damage_before_create_ack: f64,
        }
        let fixture: Json = serde_json::from_str(include_str!(
            "../../../fixtures/behavior/late-join-deployables-v1.json"
        ))
        .unwrap();
        assert_eq!(fixture["schema_version"], 1);
        assert_eq!(fixture["evidence"], "synthetic-rust");
        let case: Input = serde_json::from_value(fixture["input"].clone()).unwrap();
        let definition = crate::accounts::parse_guid(&case.definition).unwrap();
        let body_graph = crate::game_pools::BODY_GRAPH;
        let schema = json!({
            "version": 1, "missing": [], "bodies": {},
            "graphs": [{
                "index": body_graph, "items": 0,
                "nodes": [], "states": [], "entries": [], "remote": [], "sync_vars": [],
                "containers": {}, "unknown_nodes": [],
                "header": {"m_nodesBitCount": 1, "m_statesBitCount": 1,
                    "m_remoteSyncNodesBitCount": 1, "m_syncVarsBitCount": 1},
                "fields": {"m_publicSchema": {"m_entries": [{
                    "m_0D09D2D9": "0x0D800000000000C7",
                    "m_value": {"m_value": case.health}
                }]}}
            }],
            "entities": {
                (case.definition.clone()): {
                    "name": "Synthetic deployable", "weapons": [], "graphs": [{"graph": body_graph, "m_75408640": 0}]
                }
            }
        });
        let graphs =
            Arc::new(GraphStore::from_json(&serde_json::to_vec(&schema).unwrap()).unwrap());
        let mut scene = PreparedScene::fixture_for_owner_admission(HeroCatalog::default());
        let sim = scene.simulation_mut();
        sim.set_script_graphs(graphs, 1);
        let peer = 0xa000_0100;
        let owner = 0xa000_0201;
        let pet = next_pet_wire_id();
        sim.spawn_room_pet(
            owner,
            1,
            pet,
            definition,
            None,
            case.positions[0],
            0,
            None,
            None,
            case.spawn_tick,
        );
        sim.spawn_impact_deployable(
            owner,
            1,
            ImpactSpawn {
                definition,
                on_spawn_graph: None,
            },
            case.positions[1],
            0,
            case.spawn_tick,
        );
        let created = sim.take_created();
        assert_eq!(created.len(), 2);
        assert_eq!(created[0].entity, pet);
        let deployable = created[1].entity;
        let wires = [pet, deployable];
        let room_pet = sim.room_pets.get_mut(&pet).unwrap();
        room_pet.position = case.observed_positions[0];
        room_pet.yaw = case.observed_yaws[0];
        let room_deployable = sim.room_deployables.get_mut(&deployable).unwrap();
        room_deployable.position = case.observed_positions[1];
        room_deployable.yaw = case.observed_yaws[1];
        for (index, wire) in wires.into_iter().enumerate() {
            let damage = case.damage_before_join[index];
            assert_eq!(
                sim.damage_barrier_or_deployable(
                    wire,
                    index == 0,
                    damage,
                    peer,
                    case.join_tick - 1,
                    Duration::ZERO
                ),
                damage
            );
        }
        assert_eq!(sim.take_scripted_health().len(), 2);
        assert!(sim.take_created().is_empty());

        let card = PlayerCard::default();
        let viewer = PlayerAppearance {
            entity: peer,
            slot: 0,
            team: 0,
            card: &card,
        };
        let mut delivery = WorldDelivery::new(peer);
        let mut egress = GameEgress::default();
        delivery.start(&scene, &viewer, case.join_tick).unwrap();
        for wire in wires {
            assert!(delivery.tracks_current_bot(wire));
            assert!(!delivery.identity_ready(wire));
        }
        let sim = scene.simulation_mut();
        assert_eq!(
            sim.damage_barrier_or_deployable(
                pet,
                true,
                case.damage_before_create_ack,
                peer,
                case.join_tick,
                Duration::ZERO
            ),
            case.damage_before_create_ack
        );
        for update in sim.take_scripted_health() {
            delivery.queue_health(update);
        }
        assert!(delivery.health_pending(pet));

        let ready = delivery.ready();
        for (index, wire) in wires.into_iter().enumerate() {
            let mut pending = ready.iter().filter_map(|item| {
                let update: &EntityUpdate = item.borrow();
                (update.entity == wire).then_some(update)
            });
            let Some(Operation::Create(create)) =
                &pending.next().expect("late-join create").operation
            else {
                panic!("expected durable deployable create");
            };
            assert!(pending.next().is_none(), "health must wait for create ACK");
            assert_eq!(create.definition, definition);
            assert_eq!(
                create.position,
                case.observed_positions[index].map(|axis| axis as f32)
            );
            assert_eq!(
                create.rotation,
                yaw_rotation(f64::from(case.observed_yaws[index]))
            );
            assert!(create.movement_parent.is_none());
            assert!(create.components.contains(&health(
                (case.health - case.damage_before_join[index]) as f32,
                case.health as f32,
                0.0,
                0.0
            )));
        }

        let send = |delivery: &mut WorldDelivery, egress: &mut GameEgress<_>, tick, sequence| {
            delivery
                .send_frame(tick, Vec::new(), false, None, egress, |_| {
                    Ok::<_, ()>(sequence)
                })
                .unwrap();
            delivery.acknowledge(egress.acknowledge(sequence + 1, 1), Duration::ZERO);
        };
        let mut sequence = 0;
        for _ in 0..8 {
            send(&mut delivery, &mut egress, case.join_tick, sequence);
            sequence += 1;
            if wires.into_iter().all(|wire| delivery.identity_ready(wire)) {
                break;
            }
        }
        assert!(wires.into_iter().all(|wire| delivery.identity_ready(wire)));
        assert!(delivery.ready().iter().any(|item| {
            let update: &EntityUpdate = item.borrow();
            update.entity == pet && matches!(update.operation, Some(Operation::Update(_)))
        }));
        send(&mut delivery, &mut egress, case.join_tick + 1, sequence);
        assert!(!delivery.health_pending(pet));

        let sim = scene.simulation_mut();
        sim.advance_deployables(case.expire_tick);
        sim.despawn_room_pet(pet);
        let retired = sim.take_retired_enemies();
        assert_eq!(retired.len(), 2);
        for wire in wires {
            assert!(retired.contains(&wire));
            delivery.retire_enemy(wire);
            assert!(!delivery.tracks_current_bot(wire));
            assert!(delivery.identity_ready(wire));
        }
        let pending = delivery.ready();
        assert!(wires.into_iter().all(|wire| pending.iter().any(|item| {
            let update: &EntityUpdate = item.borrow();
            update.entity == wire && update.operation == Some(Operation::Destroy)
        })));
        send(&mut delivery, &mut egress, case.expire_tick, sequence + 1);
        assert!(wires.into_iter().all(|wire| !delivery.identity_ready(wire)));

        let mut later = WorldDelivery::new(peer);
        later.start(&scene, &viewer, case.expire_tick + 1).unwrap();
        assert!(
            wires
                .into_iter()
                .all(|wire| !later.tracks_current_bot(wire))
        );
    }

    #[test]
    fn movement_mod_handles_forced_velocity_and_inline_mover_component() {
        let graphs = single_state_store(json!({
            "pos": 1, "uid": 1, "rid": 1, "remote": -1,
            "class": "STU_316CFEF2",
            "state": 0, "server_only": false, "client_only": false,
            "fields": {
                "m_2BBEEAB8": 1,
                "m_beginPlug": { "$": "STUStatescriptInputPlug", "links": [] },
                "m_BC5E91CF": [
                    {
                        "$": "STU_09F9B1FE",
                        "m_CFEC5F76": 1,
                        "m_9B7A63EA": {
                            "$": "STUConfigVarDynamic",
                            "m_60DB8F99": 1,
                            "m_identifier": 100
                        }
                    },
                    {
                        "$": "STU_ED2B22BD",
                        "m_9B7A63EA": {
                            "$": "STUCharacterMoverComponent",
                            "m_19452F15": 11.0,
                            "m_E631BA84": 7.0,
                            "m_1FF06061": 0
                        }
                    }
                ]
            }
        }));
        let owner = 0xa000_0101;
        let mut world = StubWorld {
            owner,
            ..Default::default()
        };
        let mut component = Component::start(
            graphs,
            owner,
            Variables::from([(100, Value::Vector([12.0, 99.0, -4.0]))]),
            vec![Root::new(1, 1)],
            1,
            &mut world,
            MAX_INIT_WORK,
        )
        .unwrap();
        assert_eq!(world.velocity_ops.len(), 1);
        assert_eq!(
            world.velocity_ops[0].1,
            vec![VelocityOp::SetHorizontalVector([12.0, -4.0])]
        );
        // Verify horizontal velocity change preserves Y component.
        let mut vel = [0.0, -7.5, 0.0];
        VelocityChange::SetHorizontalVelocity([12.0, -4.0]).apply(&mut vel);
        assert_eq!(vel, [12.0, -7.5, -4.0]);

        // Verify inline STUCharacterMoverComponent modifiers were published.
        let mods = component.movement_modifiers(&mut world).unwrap().unwrap();
        assert!(mods.values().any(|m| {
            m.index == SPEED_SLOT && m.operation == ModOp::Multiply && (m.value - 2.0).abs() < 1e-4
        }));
        assert!(mods.values().any(|m| {
            m.index == 2 && m.operation == ModOp::Multiply && (m.value - 2.0).abs() < 1e-4
        }));
        assert!(
            mods.values()
                .any(|m| m.index == 22 && m.operation == ModOp::Set && m.value == 0.0)
        );

        // Verify next tick re-applies continuous forced velocity automatically.
        component.advance_unposed(2, false, &mut world).unwrap();
        assert!(world.velocity_ops.len() >= 2);
    }

    #[test]
    fn play_script_stun_extracts_authored_duration_from_shared_control_graph() {
        let graphs =
            GraphStore::from_json(br#"{"version":1,"graphs":[],"bodies":{},"missing":[]}"#)
                .unwrap();
        let req = PlayScript {
            policy: 0,
            overrides: vec![(STUN_DURATION_VAR, Value::Float(0.8))],
            graph: SHARED_STUN_GRAPH,
            source: 0xa000_0101,
            parameters: vec![],
            auto_retire: false,
        };
        assert_eq!(extract_play_script_stun_ticks(&graphs, &req), Some(50));

        let other = PlayScript {
            graph: 0x1234,
            ..req
        };
        assert_eq!(extract_play_script_stun_ticks(&graphs, &other), None);
    }

    #[test]
    fn ice_wall_pillars_block_both_teams_and_expose_solid_capsules() {
        let mut sim = RoomSimulation::new(Vec::new()).unwrap();
        let owner = 0xa000_0101;
        let pillars =
            sim.spawn_ice_wall_pillars(owner, 0, 0x0400_0000_0000_08ba, [0.0, 0.0, 6.0], 0, 10, 1.6);
        assert_eq!(pillars.len(), 5);
        assert_eq!(sim.solid_wall_capsules().len(), 5);
        // Rays from BOTH allied (team 0) and enemy (team 1) are blocked by the solid wall.
        assert!(
            sim.probe_barrier_ray(Some(0), false, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], 20.0)
                .is_some()
        );
        assert!(
            sim.probe_barrier_ray(Some(1), false, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], 20.0)
                .is_some()
        );
        // Breaking the center pillar opens a gap while the remaining 4 pillars stay solid.
        let center_wire = pillars[2];
        let now = Duration::from_secs(1);
        sim.damage_barrier_or_deployable(center_wire, true, 450.0, 0xa000_0201, 12, now);
        sim.advance_deployables(13);
        assert_eq!(sim.solid_wall_capsules().len(), 4);
    }

    #[test]
    fn duplicate_expiry_and_soul_anchor_resurrect_settle_cleanly() {
        let mut sim = RoomSimulation::new(Vec::new()).unwrap();
        let owner = 0xa000_0100;
        let orig_body = 0x0400_0000_0000_2593;
        sim.start_echo_duplicate(owner, orig_body, 100);
        sim.advance_deployables(100 + 62 * 14);
        assert_eq!(sim.take_pending_duplicate_revert(owner), None);
        sim.advance_deployables(100 + 62 * 15);
        assert_eq!(sim.take_pending_duplicate_revert(owner), Some(orig_body));

        let body = crate::game_replication::BodyId {
            entity: 0xa000_0101,
            generation: 1,
        };
        sim.soul_anchors.push(crate::game_combat::SoulAnchor {
            body,
            bot: None,
            team: 0,
            position: [10.0, 0.0, 10.0],
            expires_tick: 1000,
        });
        assert!(
            sim.try_resurrect_nearest_ally(0, 0, [25.0, 0.0, 25.0], 200, Duration::from_secs(3))
                .is_none()
        );
        let revived =
            sim.try_resurrect_nearest_ally(0, 0, [12.0, 0.0, 11.0], 200, Duration::from_secs(3));
        assert_eq!(revived.map(|a| a.body), Some(body));
        assert!(sim.soul_anchors.is_empty());
    }

    #[test]
    fn cryo_and_confirmed_wall_pillar_have_distinct_collision_and_lifetimes() {
        let mut sim = RoomSimulation::new(Vec::new()).unwrap();
        let owner = 0xa000_0101;
        let cryo = next_pet_wire_id();
        let column = next_pet_wire_id();
        for (wire, definition, point) in [
            (cryo, 0x0400_0000_0000_090b, [0., 0., 0.]),
            (column, 0x0400_0000_0000_0932, [0., 0., 8.]),
        ] {
            sim.spawn_room_pet(owner, 0, wire, definition, None, point, 0, None, None, 20);
        }
        assert_eq!(sim.active_room_pets(), 2);
        assert_eq!(sim.solid_wall_capsules().len(), 1);
        sim.despawn_room_pet(column);
        assert_eq!(sim.active_room_pets(), 1);
        assert!(sim.solid_wall_capsules().is_empty());
        sim.despawn_room_pet(cryo);
        assert_eq!(sim.active_room_pets(), 0);
    }

    #[test]
    fn wrecking_ball_minefield_spawns_fifteen_shootable_mines_and_detonates_after_arming() {
        use crate::game_combat::tests::{fixture_bots, fixture_ground};
        use crate::game_projectiles::ImpactSpawn;
        use crate::script_graph::RoomSpatialNeeds;

        let mut enemy = fixture_bots().remove(0);
        enemy.position = [0.0, 0.0, 0.5];
        let enemy_wire = enemy.entity;
        let mut sim = RoomSimulation::new(vec![enemy]).unwrap();
        sim.enable_spatial_queries(
            false,
            Arc::new(fixture_ground()),
            RoomSpatialNeeds::EntityFacts,
        );
        sim.set_script_graphs(proximity::fixture(WRECKING_BALL_MINE_DEF), 1);
        let owner = 0xa000_0101;
        let spawn = ImpactSpawn {
            definition: WRECKING_BALL_MINE_DEF,
            on_spawn_graph: None,
        };
        // Spawn all 15 retail Minefield mines and verify none are prematurely evicted.
        for i in 0..15u32 {
            let pos = if i == 0 {
                [0.0, 0.0, 0.0]
            } else {
                [10.0 + f64::from(i), 0.0, 10.0]
            };
            sim.spawn_impact_deployable(owner, 0, spawn, pos, 0, 10);
        }
        assert_eq!(sim.room_deployables.len(), 15);
        let (&first_mine, first_dep) = sim.room_deployables.iter().next().unwrap();
        assert_eq!(first_dep.vitals.as_ref().map(Vitals::maximum), Some(50.0));

        // An owned mine without a shoot-to-ignite script cannot intercept its owner's shot.
        assert!(sim.owner_fuse_ray(owner, [0.0,0.25,-1.0], [0.0,0.0,1.0], 2.0).is_none());
        assert_eq!(sim.room_deployables.len(), 15);

        // Enemy shots hit the mine hitbox and destroy a 50 HP mine cleanly.
        let (&shootable_wire, shootable_dep) = sim.room_deployables.iter().nth(1).unwrap();
        let target_pos = shootable_dep.position;
        let probe = sim.probe_barrier_ray(
            Some(1),
            false,
            [target_pos[0], target_pos[1] + 0.15, target_pos[2] - 2.0],
            [0.0, 0.0, 1.0],
            10.0,
        );
        assert_eq!(
            probe.map(|(w, is_pet, _, _)| (w, is_pet)),
            Some((shootable_wire, false))
        );
        sim.damage_barrier_or_deployable(
            shootable_wire,
            false,
            50.0,
            enemy_wire,
            25,
            Duration::from_secs(1),
        );
        sim.advance_deployables(26);
        assert!(!sim.room_deployables.contains_key(&shootable_wire));
        assert_eq!(sim.room_deployables.len(), 14);

        // Before the 1.5s arming delay (`MINE_ARM_TICKS = 94`), enemy at 0.5m does NOT detonate mine 0.
        sim.prepare_spatial_frame(10 + 60).unwrap();
        sim.advance_deployables(10 + 60);
        assert!(sim.room_deployables.contains_key(&first_mine));

        // After 1.5s arming (`tick >= 10 + 94`), mine 0 arms and detonates for 130 damage (killing 100 HP bot).
        sim.prepare_spatial_frame(10 + MINE_ARM_TICKS).unwrap();
        sim.advance_deployables(10 + MINE_ARM_TICKS);
        assert!(!sim.room_deployables.contains_key(&first_mine));
        let enemy_entity = sim.by_wire[&enemy_wire];
        let enemy_state = sim
            .world
            .get::<crate::game_combat::BotState>(enemy_entity)
            .unwrap();
        assert!(
            enemy_state.vitals.death().is_some(),
            "130-dmg mine detonation must kill 100 HP bot, remaining HP = {}",
            enemy_state.vitals.total()
        );
    }

    #[test]
    fn piledriver_velocity_slots_and_world_space_launch_direction() {
        use std::collections::BTreeMap;

        use crate::mover_modifiers::{Modifier, ModifierKey, ModifierTimeline, Operation};
        use crate::projectile_flight::direct_projectile_direction;

        // 1. Piledriver velocity slots 33 (horizontal stop) & 34 (-98 m/s straight down).
        let mut timeline = ModifierTimeline::default();
        timeline.track(
            1,
            &BTreeMap::from([
                (
                    ModifierKey {
                        instance: 1,
                        state: 5,
                        slot: 0,
                    },
                    Modifier {
                        index: 33,
                        operation: Operation::Set,
                        value: 0.0,
                        priority: 10.0,
                    },
                ),
                (
                    ModifierKey {
                        instance: 1,
                        state: 5,
                        slot: 1,
                    },
                    Modifier {
                        index: 34,
                        operation: Operation::Set,
                        value: -98.0,
                        priority: 10.0,
                    },
                ),
            ]),
        );
        let mut vel = [12.0, 4.0, -8.0];
        timeline.at(2).apply_velocity(&mut vel, 6.0);
        assert_eq!(vel, [0.0, -98.0, 0.0]);

        // 2. Minefield `m_E2FD6F04` world-space upward launch direction.
        let launch = json!({
            "$": "STU_239B571E",
            "m_E2FD6F04": { "$": "STUConfigVarVec3", "m_value": [0.0, 4.0, 0.0] }
        });
        let dir = direct_projectile_direction(&launch, [0.0, 0.0, 1.0], |cfg| {
            let v = cfg["m_value"].as_array().unwrap();
            Ok(Value::Vector([
                v[0].as_f64().unwrap(),
                v[1].as_f64().unwrap(),
                v[2].as_f64().unwrap(),
            ]))
        })
        .expect("m_E2FD6F04 upward axis must normalize");
        assert!((dir[1] - 1.0).abs() < 1e-6 && dir[0].abs() < 1e-6 && dir[2].abs() < 1e-6);
    }
}

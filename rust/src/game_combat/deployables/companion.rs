//! Grounded, independently controlled character summons. The source graph supplies
//! phase durations and the recipient graph supplies the two movement profiles.
use super::*;
use crate::{
    commands::Command,
    game_clock::TICK_PERIOD,
    game_hitscan::{HitDefinition, HitscanShot, Impact},
    mover::Mover,
    mover_posture::IN_AIR,
    mover_settings::MoverSettings,
    scene_assets::BotQueries,
    script_modifiers::MoverProfile,
    script_runtime::held_button_mask,
};

const CHARGE_DURATION: u64 = 0x0a40_0000_0000_05d4;
const GUN_DURATION: u64 = 0x0a40_0000_0000_05d3;
const UPPERCUT_TAG: u64 = 0x0d80_0000_0000_4489;

struct PhaseSettings {
    charge: MoverSettings,
    idle: MoverSettings,
    uppercut: Uppercut,
    fire: u32,
    range: f64,
}

#[derive(Clone, Copy)]
struct Uppercut {
    damage: f64,
    horizontal: f64,
    lift: f64,
    loadout: Option<u64>,
}

pub(super) struct Companion {
    settings: PhaseSettings,
    mover: Option<Mover>,
    charge_end: u32,
    gun_duration: u32,
    gun_at: Option<u32>,
    charge_yaw: i32,
}

impl Companion {
    fn from_script(pet: &RoomPet, request: &PlayScript, tick: u32) -> Option<Self> {
        let graphs = &pet.world.as_ref()?.graphs;
        let graph = graphs.graph(request.graph)?;
        let ticks = |key| {
            let (_, value) = request.parameters.iter().find(|(id, _)| *id == key)?;
            let seconds = script_expr::to_float(value);
            (seconds.is_finite() && seconds >= 0.0)
                .then(|| (seconds / TICK_PERIOD.as_secs_f64()).ceil() as u32)
        };
        let charge_end = tick.saturating_add(ticks(CHARGE_DURATION)?);
        let gun_duration = ticks(GUN_DURATION)?;
        let mut profiles = graph
            .nodes
            .iter()
            .filter_map(|n| n.field("m_BC5E91CF")?.as_array())
            .flatten()
            .filter(|row| row["$"] == "STU_ED2B22BD")
            .filter_map(|row| MoverProfile::from_stu_component(&row["m_9B7A63EA"]))
            .map(MoverSettings::from);
        let first = profiles.next()?;
        let second = profiles.next()?;
        if profiles.next().is_some() || first.run_forward == second.run_forward {
            return None;
        }
        let (charge, idle) = if first.run_forward > second.run_forward {
            (first, second)
        } else {
            (second, first)
        };
        let strike = graph
            .nodes
            .iter()
            .filter_map(|node| node.field("m_modifyHealth"))
            .find(|hit| {
                hit["m_148F3152"].as_array().is_some_and(|tags| {
                    tags.iter()
                        .any(|t| asset_guid(&t["m_EE3055BD"]["m_identifier"]) == Some(UPPERCUT_TAG))
                })
            })?;
        let [ring] = strike["m_knockbackRings"].as_array()?.as_slice() else {
            return None;
        };
        let uppercut = Uppercut {
            damage: strike["m_amount"]["m_value"].as_f64()?,
            horizontal: strike["m_E33EFEE1"]["m_value"].as_f64()?
                * ring["m_579D7CFF"]["m_value"].as_f64()?,
            lift: strike["m_583C208B"]["m_value"].as_f64()?,
            loadout: asset_guid(&strike["m_loadout"]["m_loadout"]),
        };
        let body = graphs.entity_body(pet.definition)?;
        let button = body.ai_weapon_buttons.get("0")?.as_u64()?;
        let range = body
            .graphs
            .iter()
            .filter_map(|root| graphs.graph(root.graph?))
            .flat_map(|g| &g.nodes)
            .find(|node| node.class == "STUStatescriptStateWeaponVolley")?
            .field("m_FEC435C6")?
            .get("m_value")?
            .as_f64()?;
        Some(Self {
            settings: PhaseSettings {
                charge,
                idle,
                uppercut,
                fire: held_button_mask(u8::try_from(button).ok()?)?,
                range,
            },
            mover: None,
            charge_end,
            gun_duration,
            gun_at: None,
            charge_yaw: pet.yaw,
        })
    }

    pub(super) fn pose(&self) -> Option<Movement> {
        self.mover.as_ref().map(Mover::pose)
    }

    fn stop(&mut self, tick: u32) {
        self.gun_at = Some(tick.saturating_add((1.0 / TICK_PERIOD.as_secs_f64()).ceil() as u32));
        if let Some(mover) = &mut self.mover {
            mover.set_mover_override(Some(self.settings.idle));
        }
    }

    fn can_shoot(&self, tick: u32) -> bool {
        self.gun_at.is_some_and(|ready| tick >= ready)
            && self
                .pose()
                .is_some_and(|p| p.flags & IN_AIR == 0 && p.velocity[0].hypot(p.velocity[2]) < 0.1)
    }
}

#[derive(Clone, Copy)]
struct Aim {
    origin: Vec3,
    direction: Vec3,
    yaw: i32,
    pitch: i32,
}

impl RoomSimulation {
    pub(in crate::game_combat) fn start_summoned_controller(
        &mut self,
        owner: u32,
        pet_wire: u32,
        request: &PlayScript,
        tick: u32,
    ) {
        let Some(pet) = self
            .room_pets
            .get_mut(&pet_wire)
            .filter(|p| p.summoned_character && p.owner == owner)
        else {
            return;
        };
        let Some(companion) = Companion::from_script(pet, request, tick) else {
            return;
        };
        pet.companion.get_or_insert(companion);
    }

    pub(in crate::game_combat) fn advance_summoned_characters(
        &mut self,
        queries: &BotQueries<'_>,
        tick: u32,
        now: Duration,
    ) {
        if !self.room_pets.values().any(|p| p.companion.is_some()) {
            return;
        }
        let Some(frame) = self.spatial_frame.as_ref().map(|(_, f)| Arc::clone(f)) else {
            return;
        };
        let walls: Vec<_> = self
            .solid_wall_capsules()
            .into_iter()
            .map(|(_, pose)| pose)
            .collect();
        let ids: Vec<_> = self
            .room_pets
            .iter()
            .filter_map(|(&id, p)| p.companion.is_some().then_some(id))
            .collect();
        let codecs = self.script_codecs.clone();
        for wire in ids {
            let pet = &self.room_pets[&wire];
            let controller = pet.companion.as_ref().unwrap();
            if controller
                .gun_at
                .is_some_and(|t| tick >= t.saturating_add(controller.gun_duration))
            {
                self.despawn_room_pet(wire);
                continue;
            }
            if pet.vitals.as_ref().is_some_and(|v| v.death().is_some()) {
                continue;
            }
            let team = pet.team;
            let owner = pet.owner;
            let aim = controller
                .can_shoot(tick)
                .then(|| self.companion_aim(queries, &frame, wire, pet))
                .flatten();
            let pet = self.room_pets.get_mut(&wire).unwrap();
            let controller = pet.companion.as_mut().unwrap();
            if controller.mover.is_none() {
                controller.mover = queries.summoned_mover(
                    controller.settings.charge,
                    team,
                    pet.position,
                    controller.charge_yaw,
                );
            }
            if controller.gun_at.is_none() && tick >= controller.charge_end {
                controller.stop(tick);
            }
            let Some(mover) = controller.mover.as_mut() else {
                continue;
            };
            let charging = controller.gun_at.is_none();
            let command = Command {
                frame: tick,
                forward: if charging { 127 } else { 0 },
                yaw: aim.map_or(
                    if charging {
                        controller.charge_yaw
                    } else {
                        pet.yaw
                    },
                    |a| a.yaw,
                ),
                pitch: aim.map_or(0, |a| a.pitch),
                buttons: if aim.is_some() {
                    controller.settings.fire
                } else {
                    0
                },
                ..Default::default()
            };
            let previous = pet.position;
            if mover
                .step_against(
                    frame.ground.triangles(),
                    command,
                    TICK_PERIOD.as_secs_f64(),
                    &walls,
                    |_, _| {},
                )
                .is_err()
            {
                continue;
            }
            let pose = mover.pose();
            let eye_height = mover.eye_height();
            pet.position = pose.position;
            pet.yaw = pose.yaw;
            pet.published_movement = true;
            let mut uppercut = None;
            if charging {
                let radius = controller.settings.charge.stand_radius;
                let height = controller.settings.charge.stand_height;
                let direction = forward(controller.charge_yaw);
                let target = frame
                    .candidates()
                    .iter()
                    .filter(|c| {
                        c.entity != owner
                            && c.entity != wire
                            && (self.free_for_all || c.team != Some(team))
                    })
                    .filter_map(|c| {
                        let t = frame.actor_target_pose(c.entity, c.position);
                        let d = [
                            c.position[0] - pose.position[0],
                            c.position[1] - pose.position[1],
                            c.position[2] - pose.position[2],
                        ];
                        let distance = d[0].hypot(d[2]);
                        if d[1] >= height
                            || d[1] + t.height <= 0.0
                            || distance > radius + t.radius + 0.08
                            || d[0] * direction[0] + d[2] * direction[2] < -0.05
                        {
                            return None;
                        }
                        let chest = [
                            pose.position[0],
                            pose.position[1] + height * 0.5,
                            pose.position[2],
                        ];
                        let to_target = [d[0], d[1] + (t.height - height) * 0.5, d[2]];
                        let ray_length = crate::static_ray::norm(to_target);
                        let visible = ray_length < 0.01
                            || queries
                                .hitscan_wall(
                                    chest,
                                    to_target.map(|axis| axis / ray_length),
                                    (ray_length - t.radius).max(0.0),
                                )
                                .is_ok_and(|wall| wall.is_none());
                        visible.then_some((c.entity, distance))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let advance = (pose.position[0] - previous[0]) * direction[0]
                    + (pose.position[2] - previous[2]) * direction[2];
                let blocked = pose.flags & IN_AIR == 0 && advance < 0.01;
                if let Some((target, _)) = target {
                    uppercut = Some((target, controller.settings.uppercut, direction));
                    controller.stop(tick);
                } else if blocked {
                    controller.stop(tick);
                }
            }
            let mut shots = Vec::new();
            if let (Some(component), Some(world)) = (&mut pet.component, &mut pet.world) {
                world.position = pet.position;
                world.tick = tick;
                world.character_pose = Some((pose, eye_height));
                world.spatial_frame = Some(Arc::clone(&frame));
                if component.advance_command(command, world).is_ok() {
                    for report in component.take_reported_root_shots() {
                        if let Some(aim) = aim {
                            if let Some(shot) = weapon_shot(component, world, codecs.as_deref(), report, aim) {
                                shots.push(shot);
                            }
                        }
                    }
                }
            }
            if let Some((target, strike, dir)) = uppercut {
                if self.companion_damage(
                    owner,
                    target,
                    strike.damage,
                    strike.loadout,
                    None,
                    tick,
                    now,
                ) {
                    let delta = [
                        dir[0] * strike.horizontal,
                        strike.lift,
                        dir[2] * strike.horizontal,
                    ];
                    let _ = self.queue_combat_impulse(target, tick, delta);
                }
            }
            for (shot, presentation) in shots {
                if let Some(presentation) = presentation {
                    self.report_hitscan_volley(presentation);
                }
                let candidates = frame
                    .candidates()
                    .iter()
                    .filter(|c| {
                        c.entity != owner
                            && c.entity != wire
                            && (self.free_for_all || c.team != Some(team))
                    })
                    .map(|c| (c.entity, frame.actor_target_pose(c.entity, c.position)));
                let hit = shot.resolve(candidates, |origin, direction, reach| {
                    let wall = queries.hitscan_wall(origin, direction, reach)?;
                    let barrier = self.companion_obstruction(wire, team, origin, direction, reach);
                    Ok(wall.into_iter().chain(barrier).min_by(f64::total_cmp))
                });
                if let Ok(Some(impact)) = hit {
                    self.companion_damage(
                        owner,
                        impact.entity,
                        impact.damage,
                        impact.loadout,
                        Some(&impact),
                        tick,
                        now,
                    );
                }
            }
        }
    }

    fn companion_aim(
        &self,
        queries: &BotQueries<'_>,
        frame: &RoomSpatialFrame,
        wire: u32,
        pet: &RoomPet,
    ) -> Option<Aim> {
        let companion = pet.companion.as_ref()?;
        let mover = companion.mover.as_ref()?;
        let origin = [
            pet.position[0],
            pet.position[1] + mover.eye_height(),
            pet.position[2],
        ];
        frame
            .candidates()
            .iter()
            .filter(|c| {
                c.entity != wire
                    && c.entity != pet.owner
                    && (self.free_for_all || c.team != Some(pet.team))
            })
            .filter_map(|c| {
                let t = frame.actor_target_pose(c.entity, c.position);
                let target = [t.feet[0], t.feet[1] + t.height / 2., t.feet[2]];
                let delta = std::array::from_fn(|i| target[i] - origin[i]);
                let dist = crate::static_ray::norm(delta);
                if !(0.01..=companion.settings.range).contains(&dist) {
                    return None;
                }
                let direction = delta.map(|v| v / dist);
                let reach = (dist - t.radius).max(0.);
                if queries
                    .hitscan_wall(origin, direction, reach)
                    .ok()?
                    .is_some()
                    || self
                        .companion_obstruction(wire, pet.team, origin, direction, reach)
                        .is_some()
                {
                    return None;
                }
                let unit = 65_536.0 / std::f64::consts::TAU;
                Some((
                    dist,
                    Aim {
                        origin,
                        direction,
                        yaw: (direction[0].atan2(direction[2]) * unit).round() as i32,
                        pitch: ((-direction[1]).clamp(-1., 1.).asin() * unit).round() as i32,
                    },
                ))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, aim)| aim)
    }

    fn companion_obstruction(
        &self,
        wire: u32,
        team: u8,
        origin: Vec3,
        direction: Vec3,
        reach: f64,
    ) -> Option<f64> {
        Self::probe_barrier_ray_in(
            &self.room_pets,
            &self.room_deployables,
            Some(wire),
            Some(team),
            self.free_for_all,
            origin,
            direction,
            reach,
        )
        .map(|hit| hit.2)
    }

    fn companion_damage(
        &mut self,
        owner: u32,
        target: u32,
        amount: f64,
        loadout: Option<u64>,
        impact: Option<&Impact>,
        tick: u32,
        now: Duration,
    ) -> bool {
        let death = Death {
            time: now.as_secs_f64(),
            frame: tick,
            killer: owner,
        };
        if let Ok(Some(hit)) = self.apply_health(
            target,
            crate::game_combat::HealthEffect::Damage(amount),
            death,
            now,
            impact,
        ) {
            if hit.delta < 0. {
                self.emit_ability_damage_feedback(
                    owner,
                    target,
                    tick,
                    -hit.delta,
                    hit.killed,
                    hit.elim_fire,
                    loadout,
                );
                return !hit.killed;
            }
        }
        false
    }
}

fn forward(yaw: i32) -> Vec3 {
    let (x, z) = (f64::from(yaw) * std::f64::consts::TAU / 65536.).sin_cos();
    [x, 0., z]
}

fn weapon_shot(
    component: &Component,
    world: &mut DeployableWorld,
    codecs: Option<&crate::script_codecs::CodecTable>,
    report: ReportedShot,
    aim: Aim,
) -> Option<(HitscanShot, Option<crate::game_combat::ObservedShot>)> {
    let event = report.event;
    let node = component.shot_node(&event)?;
    let mut eval = |config: &Json| component.evaluate_shot_config(&event, config, world);
    let hit = HitDefinition::from_authored(node.field("m_6396149F")?, &mut eval).ok()??;
    let reach = script_expr::to_float(&eval(node.field("m_FEC435C6")?).ok()?);
    if !(hit.amount > 0. && reach.is_finite() && reach > 0.) {
        return None;
    }
    let presentation = codecs.and_then(|codecs| {
        let snapshot = component.snapshot()?;
        // Freeze only the weapon's ancestry. An unrelated utility root can lack
        // a host observation without suppressing an otherwise valid muzzle effect.
        let mut instances = Vec::new();
        let mut current = Some(event.instance);
        while let Some(id) = current {
            instances.push(id);
            current = snapshot.instances.get(&id)?.parent.map(|p| p.0);
        }
        let projected = crate::script_snapshot_wire::SnapshotEncoder::new(&world.graphs, codecs)
            .scene_instances(snapshot, &instances, None).ok()?;
        let volley = projected.freeze_volley_with_states(
            event, report.presentation, &report.presentation_states,
        )?;
        Some(crate::game_combat::ObservedShot::new(
            volley, 0, aim.origin, aim.direction, event.frame, 0.0,
        ))
    });
    Some((HitscanShot {
        origin: aim.origin,
        direction: aim.direction,
        hit,
        reach,
    }, presentation))
}

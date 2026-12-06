//! Lifetimes for recipient-side scripts attached by an admitted status effect.
use super::{Entity, RoomSimulation};
use crate::script_init::{Component, InitFault, World};
use crate::script_wire::Variables;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    Stun,
    Sleep,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum StatusScriptOp<'a> {
    Play {
        caller: crate::script_init::Site,
        request: &'a crate::script_init::PlayScript,
    },
    Attach {
        graph: u32,
        source: u32,
        parameters: Option<&'a Variables>,
    },
    AttachTarget {
        graph: u32,
        source: u32,
        parameters: &'a Variables,
    },
    Detach {
        graph: u32,
        instance: u16,
    },
}

impl StatusScriptOp<'_> {
    pub(crate) fn run(
        self,
        body: &mut Component,
        world: &mut impl World,
    ) -> Result<Option<u16>, InitFault> {
        match self {
            Self::Play { caller, request } => body
                .receive_room_play_script(caller, request, world)
                .map(|()| None),
            Self::Attach { graph, source, parameters } => body
                .attach_status_script(graph, source, parameters.cloned().unwrap_or_default(), world)
                .map(Some),
            Self::AttachTarget { graph, source, parameters } => {
                // Native recipient parameters are message-parameter resources;
                // the room outbox stores their identifier in its Variables map.
                let values: Vec<_> = parameters.iter().map(|(&key, value)|
                    (0x0A40_0000_0000_0000 | u64::from(key), value.clone())).collect();
                body.attach_target_subscript(graph, source, &values, world).map(Some)
            }
            Self::Detach { graph, instance } => body
                .detach_status_script(instance, graph, world)
                .map(|()| None),
        }
    }
}

pub(super) struct ActiveStatusScript {
    body: Entity,
    instance: u16,
    kind: Control,
    until: u32,
    retirement_failed: bool,
}

pub(super) struct ActiveAuraStatusScript {
    source_body: Entity,
    target_body: Entity,
    instance: u16,
    caster_team_visual: bool,
    carrier_bone: Option<u64>,
    /// Applied projectile statuses persist for their authored duration even if
    /// their source body is replaced; continuous auras remain source-bound.
    expires_at: Option<u32>,
    retirement_failed: bool,
}

pub(super) type AuraStatusKey = (u32, crate::script_init::Site, u32, u32);

impl RoomSimulation {
    /// The authored recipient script attaches the affected body to a bone on its caster.
    /// Both ECS identities must still match before a room tick can move either actor.
    pub(super) fn attached_bodies(&self) -> impl Iterator<Item = (u32, u32, u64)> + '_ {
        self.aura_status_scripts.iter().filter_map(|(&(source, _, target, _), link)| {
            let bone = link.carrier_bone?;
            (self.status_body(source) == Some(link.source_body)
                && self.status_body(target) == Some(link.target_body)
                && !link.retirement_failed)
                .then_some((source, target, bone))
        })
    }

    /// Observer presentation follows the stock effect's caster/local-viewer
    /// relationship. The target still owns its authoritative status instance.
    pub(crate) fn hidden_aura_instances(
        &self,
        target: u32,
        viewer: u32,
        team: u8,
    ) -> Option<Vec<u16>> {
        let mut hidden = None;
        for (&(source, _, recipient, _), link) in &self.aura_status_scripts {
            if target != recipient || !link.caster_team_visual {
                continue;
            }
            let audience = hidden.get_or_insert_with(Vec::new);
            let owner = self
                .player_body_by_owner(viewer)
                .is_some_and(|body| body.id.entity == source);
            let allied = !self.free_for_all && self.actor_team(source) == Some(team);
            if !owner && !allied {
                audience.push(link.instance);
            }
        }
        hidden
    }

    pub(super) fn admits_projectile_control(&mut self, wire: u32, effect: u64) -> bool {
        let legacy = &crate::script_control::LEGACY_PROJECTILE_CONTROL;
        if !legacy.has_effect_marker(&crate::script_wire::Value::Asset(effect)) {
            return true;
        }
        let Ok(Some(bot)) = self.state_mut(wire) else {
            return true;
        };
        let Some(enemy) = bot
            .enemy
            .as_mut()
            .filter(|e| legacy.matches_recipient_mode(e.binding.mode))
        else {
            return true;
        };
        match enemy
            .scripts
            .legacy_projectile_control_allowed(&enemy.graphs, &enemy.binding)
        {
            Ok(allowed) => allowed,
            Err(error) => {
                enemy.halt(&mut bot.bot, error);
                false
            }
        }
    }
    fn status_body(&self, wire: u32) -> Option<Entity> {
        self.players_by_wire
            .get(&wire)
            .or_else(|| self.by_wire.get(&wire))
            .copied()
            .or_else(|| self.room_pets.get(&wire).map(|pet| pet.ecs_entity))
            .or_else(|| self.room_deployables.get(&wire).map(|dep| dep.ecs_entity))
    }

    pub(super) fn run_status_script(&mut self, wire: u32, op: StatusScriptOp<'_>) -> Option<u16> {
        self.try_status_script(wire, op)
            .and_then(Result::ok)
            .flatten()
    }

    fn try_status_script(
        &mut self,
        wire: u32,
        op: StatusScriptOp<'_>,
    ) -> Option<Result<Option<u16>, String>> {
        // A preceding request can create an entity used by the new script's
        // parameters. Refresh only the recipient's admission context, keeping
        // the room's published frame and the other actors' contexts frozen.
        let admission_frame = if !matches!(op, StatusScriptOp::Detach { .. }) {
            if let Some((frame, _)) = self.spatial_frame.as_ref() {
                match self.capture_spatial_frame(*frame) {
                    Ok(snapshot) => snapshot,
                    Err(error) => {
                        eprintln!("status script {wire:08X} admission frame: {error}");
                        return Some(Err(error.to_string()));
                    }
                }
            } else {
                None
            }
        } else {
            None
        };
        let result = if let Some(id) = self.player_handle_for_wire(wire) {
            let player = self.player_body_mut(id)?;
            let runtime = player.runtime.as_mut()?;
            if let Some(frame) = &admission_frame {
                runtime.set_spatial_frame(std::sync::Arc::clone(frame));
            }
            let outcome = runtime.status_script(op);
            if outcome.is_ok() {
                player.mover.set_cinematic_aim(runtime.cinematic_aim());
                player.mover.set_authored_facing(runtime.authored_facing());
                player.mover.set_tether(runtime.active_tether());
                player.mover.set_ball_roll_speed(runtime.ball_roll_speed());
                player.mover.set_mover_override(runtime.mover_override());
                let velocity_changes = runtime.take_velocity_changes();
                if runtime
                    .vitals()
                    .is_some_and(|vitals| vitals.death().is_some())
                {
                    player.mover.clear_pending_motion();
                } else if !player.mover.is_stunned() {
                    player.mover.set_move_request(runtime.move_request());
                    for (frame, change) in velocity_changes {
                        player.mover.queue_status_velocity_change(frame, change);
                    }
                }
                if let Some(modifiers) = runtime.movement_modifiers() {
                    let frame = player.mover.pose().frame.unwrap_or(player.frame);
                    player.mover.track_modifiers(frame, modifiers);
                }
            }
            outcome
        } else {
            let mut synced_health = None;
            let outcome = {
                let bot = self.state_mut(wire).ok()??;
                if let Some(script) = bot.stock_script.as_mut() {
                    if let Some(frame) = &admission_frame {
                        script.set_spatial_frame(std::sync::Arc::clone(frame));
                    }
                    let before_vitals = script.vitals_snapshot();
                    let outcome = script.status_script(op);
                    if outcome.is_ok() {
                        if let Some(modifiers) = script.movement_modifiers() {
                            bot.bot.track_movement_modifiers(script.frame(), &modifiers);
                        }
                        let changes = script.take_velocity_changes();
                        if !changes.is_empty() && !bot.bot.dead && bot.vitals.death().is_none() {
                            bot.bot.queue_status_velocity_changes(changes);
                        }
                        if script.sync_vitals_into(&before_vitals, &mut bot.vitals) {
                            synced_health = Some(super::bot_health_update(bot, false));
                        }
                    }
                    outcome
                } else {
                    let enemy = bot.enemy.as_mut().filter(|enemy| enemy.fault.is_none())?;
                    if let Some(frame) = &admission_frame {
                        enemy.binding.spatial_frame = Some(std::sync::Arc::clone(frame));
                    }
                    enemy
                        .scripts
                        .status_script(&enemy.graphs, &enemy.binding, &mut bot.vitals, op)
                }
            };
            if let Some(update) = synced_health {
                self.scripted_health.push(update);
            }
            outcome
        };
        if let Err(error) = &result {
            eprintln!("status script {wire:08X} {op:?}: {error}");
        }
        Some(result)
    }

    pub(super) fn attach_control_script(
        &mut self,
        wire: u32,
        graph: Option<u32>,
        source: u32,
        kind: Control,
        tick: u32,
        ticks: u32,
    ) {
        let (Some(graph), Some(body)) = (graph, self.status_body(wire)) else {
            return;
        };
        let key = (wire, graph);
        let until = tick.saturating_add(ticks);
        if let Some(link) = self.status_scripts.get_mut(&key) {
            if link.body == body && link.until > tick {
                link.until = link.until.max(until);
                return;
            }
        }
        if !self.detach_control_script(key) {
            return;
        }
        if let Some(instance) =
            self.run_status_script(wire, StatusScriptOp::Attach { graph, source, parameters: None })
        {
            self.status_scripts.insert(
                key,
                ActiveStatusScript {
                    body,
                    instance,
                    kind,
                    until,
                    retirement_failed: false,
                },
            );
        }
    }

    fn detach_control_script(&mut self, key: (u32, u32)) -> bool {
        let Some(link) = self.status_scripts.get(&key) else {
            return true;
        };
        if self.status_body(key.0) == Some(link.body) {
            if link.retirement_failed {
                return false;
            }
            let op = StatusScriptOp::Detach {
                graph: key.1,
                instance: link.instance,
            };
            if self
                .try_status_script(key.0, op)
                .is_some_and(|result| result.is_err())
            {
                // The host/VM transaction rolled back. Keep the instance identity
                // until this body retires, without replaying a broken exit each tick.
                if let Some(link) = self.status_scripts.get_mut(&key) {
                    link.retirement_failed = true;
                }
                return false;
            }
        }
        self.status_scripts.shift_remove(&key);
        true
    }

    #[cfg(test)]
    #[cfg(test)]
    pub(super) fn attach_aura_status_script(
        &mut self,
        source: u32,
        site: crate::script_init::Site,
        target: u32,
        effect: u64,
    ) -> Vec<super::RoomScriptRequest> {
        self.attach_aura_status_from(source,site,target,effect,source)
    }

    pub(super) fn attach_aura_status_from(
        &mut self, source:u32, site:crate::script_init::Site, target:u32, effect:u64, emitter:u32,
    ) -> Vec<super::RoomScriptRequest> {
        self.attach_aura_status_with_parameters(source, site, target, effect, emitter, &Variables::new())
    }

    fn recipient_script_graph(&self, effect: u64) -> Option<u32> {
        if effect >> 48 == 0x0580 {
            let graph = crate::script_graph::graph_asset_index(effect)?;
            self.script_graphs.as_ref()?.0.graph(graph).map(|_| graph)
        } else {
            self.ability_rules.status_script(effect)
        }
    }

    pub(super) fn attach_timed_recipient_effect(
        &mut self, source:u32, target:u32, effect:u64, tick:u32, ticks:u32,
    ) -> bool {
        let Some(graph)=self.recipient_script_graph(effect) else { return false; };
        let (Some(source_body),Some(target_body))=(self.status_body(source),self.status_body(target))
            else { return false; };
        let site=crate::script_init::Site {entity:source,instance:0,graph,node:None};
        let key=(source,site,target,graph);
        // A fresh application restarts the authored child and its presentation,
        // instead of extending only a server-side status flag.
        if !self.detach_aura_status_key(key) { return false; }
        let Some(instance)=self.run_status_script(target,
            StatusScriptOp::Attach {graph,source,parameters:None}) else { return false; };
        self.aura_status_scripts.insert(key,ActiveAuraStatusScript {
            source_body,target_body,instance,caster_team_visual:false,carrier_bone:None,
            expires_at:Some(tick.saturating_add(ticks)),retirement_failed:false,
        });
        true
    }

    pub(super) fn attach_aura_status_with_parameters(
        &mut self, source: u32, site: crate::script_init::Site, target: u32,
        effect: u64, emitter: u32, parameters: &Variables,
    ) -> Vec<super::RoomScriptRequest> {
        let Some(graph) = self.recipient_script_graph(effect) else {
            #[cfg(test)]
            if std::env::var_os("ORPHEUS_TRACE_ENTITY_SIGHT").is_some() {
                eprintln!("AURA no recipient graph {effect:016X}");
            }
            return Vec::new();
        };
        let (Some(source_body), Some(target_body)) =
            (self.status_body(source), self.status_body(target))
        else {
            return Vec::new();
        };
        let key = (source, site, target, graph);
        if self
            .aura_status_scripts
            .get(&key)
            .is_some_and(|link| link.source_body == source_body && link.target_body == target_body)
        {
            return Vec::new();
        }
        if !self.detach_aura_status_key(key) {
            return Vec::new();
        }
        let operation = if effect >> 48 == 0x0580 {
            StatusScriptOp::AttachTarget { graph, source: emitter, parameters }
        } else {
            StatusScriptOp::Attach { graph, source: emitter, parameters: Some(parameters) }
        };
        let attached = self.run_status_script(target, operation);
        #[cfg(test)]
        if std::env::var_os("ORPHEUS_TRACE_ENTITY_SIGHT").is_some() {
            eprintln!("AURA attachment source{source:08X} target{target:08X} graph{graph:04X} instance{attached:?}");
        }
        let Some(instance) = attached else { return Vec::new(); };
        let caster_team_visual = self
            .script_graphs
            .as_ref()
            .and_then(|(graphs, _)| graphs.graph(graph))
            .is_some_and(|status| {
                status.nodes.iter().any(|node| {
                    node.class == "STU_691BFA55"
                        && node.fields["m_89C93A57"]["m_configVars"]
                            .as_array()
                            .is_some_and(|args| {
                                args.iter().any(|arg| {
                                    let source = &arg["m_source"];
                                    let effect = crate::script_graph::asset_guid(&node.fields["m_effect"]["m_effect"]);
                                    arg["$"] == "STU_A58C1E63" && arg["m_target"]["$"] == "STU_1FF67CA6"
                                        && match effect {
                                            Some(0x0300_0000_0000_02FF) => source["$"] == "STUConfigVarDynamic" && source["m_identifier"] == 27,
                                            Some(0x0300_0000_0000_0520) => source["$"] == "STU_2B2E2F6D" && source["m_7BDB02D1"] == 0
                                                && source["m_81A364DE"]["m_identifier"] == 40,
                                            _ => false,
                                        }
                                })
                            })
                })
            });
        let carrier_bone = self.script_graphs.as_ref()
            .and_then(|(graphs, _)| graphs.graph(graph))
            .and_then(|status| status.nodes.iter().find_map(|node| {
                let source = &node.fields["m_3E3E203A"];
                (node.class == "STU_72DDE005" && source["$"] == "STUConfigVarDynamic"
                    && source["m_identifier"] == 27)
                    .then(|| crate::script_graph::asset_guid(&node.fields["m_888BCD8B"]["m_bone"]))
                    .flatten()
            }));
        self.aura_status_scripts.insert(
            key,
            ActiveAuraStatusScript {
                source_body,
                target_body,
                instance,
                caster_team_visual,
                carrier_bone,
                expires_at: None,
                retirement_failed: false,
            },
        );
        self.take_immediate_status_requests(target)
    }

    pub(super) fn detach_aura_status_script(
        &mut self,
        source: u32,
        site: crate::script_init::Site,
        target: u32,
        effect: u64,
    ) {
        let Some(graph) = self.recipient_script_graph(effect) else {
            return;
        };
        self.detach_aura_status_key((source, site, target, graph));
    }

    fn detach_aura_status_key(&mut self, key: AuraStatusKey) -> bool {
        let Some(link) = self.aura_status_scripts.get(&key) else {
            return true;
        };
        let (_, _, target, graph) = key;
        if self.status_body(target) == Some(link.target_body) {
            if link.retirement_failed {
                return false;
            }
            let op = StatusScriptOp::Detach {
                graph,
                instance: link.instance,
            };
            if self
                .try_status_script(target, op)
                .is_some_and(|result| result.is_err())
            {
                if let Some(link) = self.aura_status_scripts.get_mut(&key) {
                    link.retirement_failed = true;
                }
                return false;
            }
        }
        self.aura_status_scripts.shift_remove(&key);
        true
    }

    fn take_immediate_status_requests(&mut self, wire: u32) -> Vec<super::RoomScriptRequest> {
        if let Some(id) = self.player_handle_for_wire(wire) {
            return self
                .player_body_mut(id)
                .and_then(|player| player.runtime.as_mut())
                .map(|runtime| runtime.take_script_requests())
                .unwrap_or_default();
        }
        if let Ok(Some(bot)) = self.state_mut(wire) {
            if let Some(script) = bot.stock_script.as_mut() {
                return script.take_script_requests();
            }
            if let Some(enemy) = bot.enemy.as_mut().filter(|e| e.fault.is_none()) {
                return enemy.scripts.take_script_requests();
            }
        }
        Vec::new()
    }

    pub(super) fn settle_control_scripts(&mut self, tick: u32) {
        let expired: Vec<_> = self
            .status_scripts
            .iter()
            .filter_map(|(&key, link)| {
                if link.retirement_failed && self.status_body(key.0) == Some(link.body) {
                    return None;
                }
                let state = self.actor_statuses.get(&key.0);
                let deadline = state.and_then(|s| match link.kind {
                    Control::Sleep => s.sleep_until,
                    Control::Stun => s.stunned_until,
                });
                (tick >= link.until
                    || deadline.is_none_or(|t| t <= tick)
                    || self.status_body(key.0) != Some(link.body))
                .then_some(key)
            })
            .collect();
        for key in expired {
            self.detach_control_script(key);
        }
        let expired_auras: Vec<_> = self
            .aura_status_scripts
            .iter()
            .filter_map(|(&key, link)| {
                let (source, _, target, _) = key;
                if link.retirement_failed && self.status_body(target) == Some(link.target_body) {
                    return None;
                }
                (link.expires_at.is_some_and(|until|tick>=until)
                    || link.expires_at.is_none() && self.status_body(source) != Some(link.source_body)
                    || self.status_body(target) != Some(link.target_body))
                .then_some(key)
            })
            .collect();
        for key in expired_auras {
            self.detach_aura_status_key(key);
        }
    }
}

#[cfg(test)]
mod rally_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game_content::GameMap, scene_assets::SceneAssets, vitals::Death};
    use std::{path::PathBuf, time::Duration};

    #[test]
    #[ignore = "requires 104319 Practice Range and the extracted status script catalog"]
    fn prepared_room_attaches_admitted_sleep_and_stun_once_and_retires_each_effect() {
        let dir = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
        let scene = SceneAssets::load(&dir).unwrap();
        let mut scene = scene.prepare(GameMap::practice_range()).unwrap();
        let room = scene.simulation_mut();
        let opponent = room
            .states()
            .flatten()
            .find(|s| s.stock_script.is_some())
            .unwrap();
        let target = opponent.bot.entity;
        let team = opponent.bot.spawn.team;
        let attacker = room
            .bodies()
            .unwrap()
            .find(|bot| bot.spawn.team != team)
            .unwrap();
        let (source, source_hero) = (attacker.entity, attacker.spawn.hero);
        let sleep = 0x04a0_0000_0000_026f;
        let stun = 0x04a0_0000_0000_0079;
        let contract: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/behavior/recipient-control-caster-v1.json"
        ))
        .unwrap();
        let reaction = u32::try_from(contract["reaction_graph"].as_u64().unwrap()).unwrap();
        let variable = u32::try_from(contract["possessor_variable"].as_u64().unwrap()).unwrap();
        let hero_variable = u32::try_from(contract["caster_hero_variable"].as_u64().unwrap()).unwrap();
        let casters = contract["caster_cases"].as_array().unwrap();
        for (effect, tick, caster) in [
            (sleep, 300, Some(&casters[0])),
            (stun, 800, None),
            (sleep, 1000, Some(&casters[1])),
        ] {
            if let Some(caster) = caster {
                room.body_mut(source).unwrap().slot = caster["slot"]
                    .as_u64()
                    .map(|slot| u8::try_from(slot).unwrap());
            }
            let graph = room.ability_rules.status_script(effect).unwrap();
            let key = (target, graph);
            room.prepare_spatial_frame(tick).unwrap();
            room.actor_statuses
                .entry(target)
                .or_default()
                .cc_immune_until = Some(tick + 3);
            room.apply_projectile_status_effect(effect, source, target, false, tick);
            room.apply_projectile_status_effect(effect, source, target, true, tick + 3);
            assert!(!room.status_scripts.contains_key(&key));
            room.apply_projectile_status_effect(effect, source, target, false, tick + 4);
            let instance = room.status_scripts[&key].instance;
            let observed = room
                .state_mut(target)
                .unwrap()
                .unwrap()
                .stock_script
                .as_ref()
                .unwrap()
                .projection()
                .unwrap();
            if let Some(caster) = caster {
                let expected =
                    u32::try_from(caster["expected_possessor"].as_u64().unwrap()).unwrap();
                let child = observed
                    .snapshot
                    .instances
                    .values()
                    .find(|instance| instance.graph == reaction)
                    .unwrap();
                assert_eq!(
                    child.variables.get(&variable),
                    Some(&crate::script_wire::Value::Entity(expected))
                );
                if expected != 0 {
                    assert_eq!(
                        child.variables.get(&hero_variable),
                        Some(&crate::script_wire::Value::Asset(source_hero))
                    );
                }
            }
            let branches: Vec<_> = observed
                .snapshot
                .instances
                .iter()
                .filter(|(_, i)| i.graph == graph || i.graph == reaction)
                .map(|(id, i)| {
                    (
                        id,
                        i.graph,
                        i.states
                            .iter()
                            .filter(|(_, state)| state.active)
                            .map(|(slot, _)| *slot)
                            .collect::<Vec<_>>(),
                    )
                })
                .collect();
            eprintln!("status {graph:04X} application instance/graph/active states {branches:X?}");
            let count = |room: &RoomSimulation, wanted| {
                let e = room.by_wire[&target];
                let bot = room.world.get::<super::super::BotState>(e).unwrap();
                let projection = bot.stock_script.as_ref().unwrap().projection().unwrap();
                projection
                    .snapshot
                    .instances
                    .values()
                    .filter(|i| i.graph == wanted)
                    .count()
            };
            // The flashbang wrapper ends at its output plug immediately after
            // playing the shared reaction. The sleep wrapper also owns a timer.
            assert_eq!(count(room, graph), usize::from(effect == sleep));
            assert_eq!(count(room, reaction), 1);
            room.apply_projectile_status_effect(effect, source, target, false, tick + 5);
            assert_eq!(room.status_scripts[&key].instance, instance);
            assert_eq!(count(room, reaction), 1);
            let deadline = room.status_scripts[&key].until;
            if effect == sleep {
                let frame = tick + 6;
                room.settle_health(
                    target,
                    super::super::HealthEffect::Damage(1.0),
                    Death {
                        time: 0.0,
                        frame,
                        killer: source,
                    },
                    Duration::ZERO,
                )
                .unwrap();
            } else {
                room.step_status_effects(deadline);
            }
            assert!(!room.status_scripts.contains_key(&key));
            assert_eq!(count(room, graph), 0, "retired wrapper is still mounted");
            assert_eq!(count(room, reaction), 0, "active reaction survived its effect");
        }

        let frame = 1200;
        let graph = room.ability_rules.status_script(stun).unwrap();
        room.prepare_spatial_frame(frame).unwrap();
        room.apply_projectile_status_effect(stun, source, target, false, frame);
        assert!(room.status_scripts.contains_key(&(target, graph)));
        room.kill_bot_for_test(target, frame + 1, Duration::ZERO);
        let deadline = room.state_mut(target).unwrap().unwrap().respawn_at.unwrap();
        let replaced = room.respawn_due(frame + 2, deadline).unwrap();
        assert!(replaced.iter().any(|change| change.retired == target));
        assert!(!room.status_scripts.contains_key(&(target, graph)));
        assert!(room.status_body(target).is_none());
        room.apply_projectile_status_effect(stun, source, target, false, frame + 3);
        assert!(!room.status_scripts.contains_key(&(target, graph)));
    }
}

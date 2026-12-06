//! Moving projectile actors addressed by a second activation of the firing ability.
use super::{AdmittedFlight, BodyId, CombatError, Entity, RoomSimulation, Vec3};
use crate::{
    game_clock::TICK_PERIOD,
    game_projectiles::ImpactSpawn,
    script_graph::{GraphStore, asset_guid, graph_asset_index},
};

// Native projectile termination notification. The receiving graph supplies
// health/status effects, targets and its own post-impact cleanup.
pub(super) const PROJECTILE_TERMINATED: u64 = 0x0240_0000_0000_059d;

pub(super) fn has_termination_script(graphs: &GraphStore, definition: u64) -> bool {
    graphs.persistent_projectile(definition).is_some_and(|body| {
        body.graphs.iter().filter_map(|binding| graphs.graph(binding.graph?)).any(|graph| {
            graph.nodes.iter().any(|node| node.class == "STUStatescriptEntryGameMessage"
                && node.field("m_gameMessage.m_gameMessage").and_then(asset_guid)
                    == Some(PROJECTILE_TERMINATED))
        })
    })
}

pub(super) struct FlightPull {
    activate: u64,
    radius: f64,
    speed: f64,
    delay: u32,
    move_timeout: u32,
    requested: bool,
    since: Option<u32>,
    targets: Vec<u32>,
}

impl FlightPull {
    fn from_definition(graphs: &GraphStore, definition: u64) -> Option<Self> {
        let binding = graphs.persistent_projectile(definition)?;
        binding
            .graphs
            .iter()
            .filter_map(|b| graphs.graph(b.graph?))
            .find_map(|graph| {
                let (entry, tracker) = graph.nodes.iter().find_map(|entry| {
                    if entry.class != "STUStatescriptEntryGameMessage" {
                        return None;
                    }
                    entry
                        .links("m_outPlug")
                        .filter(|(_, plug)| *plug == "m_F198FD3A")
                        .filter_map(|(pos, _)| graph.node(pos?))
                        .find(|n| n.class == "STUStatescriptStateTrackTargets")
                        .map(|n| (entry, n))
                })?;
                let (play, speed, timeout) = graph.nodes.iter().find_map(|n| {
                    if n.class != "STUStatescriptActionPlayScript" {
                        return None;
                    }
                    let recipient = graphs.graph(graph_asset_index(asset_guid(
                        n.field("m_script.m_graph")?,
                    )?)?)?;
                    let movement = recipient
                        .nodes
                        .iter()
                        .find(|m| m.class == "STUStatescriptStateMoveTo")?;
                    let lifetime = recipient.nodes.iter().find(|node| {
                        node.class == "STUStatescriptStateWait"
                            && node
                                .links("m_subgraphPlug")
                                .any(|(pos, _)| pos == Some(movement.pos))
                    })?;
                    Some((
                        n,
                        movement.field("m_speed.m_value")?.as_f64()?,
                        lifetime.field("m_timeout.m_value")?.as_f64()?,
                    ))
                })?;
                let wait = play
                    .links("m_outPlug")
                    .filter_map(|(pos, _)| graph.node(pos?))
                    .find(|n| n.class == "STUStatescriptStateWait")?;
                let seconds = wait.field("m_timeout.m_value")?.as_f64()?;
                let radius = tracker.field("m_radius.m_value")?.as_f64()?;
                if [seconds, timeout, radius, speed]
                    .iter()
                    .any(|value| !value.is_finite() || *value < 0.0)
                    || radius == 0.0
                    || speed == 0.0
                {
                    return None;
                }
                Some(Self {
                    activate: asset_guid(entry.field("m_gameMessage.m_gameMessage")?)?,
                    radius,
                    speed,
                    delay: (seconds / TICK_PERIOD.as_secs_f64()).ceil() as u32,
                    move_timeout: (timeout / TICK_PERIOD.as_secs_f64()).ceil() as u32,
                    requested: false,
                    since: None,
                    targets: Vec::new(),
                })
            })
    }
    pub(super) fn receive(&mut self, message: u64) {
        if message == self.activate {
            self.requested = true;
        }
    }
    pub(super) fn triggered(&self) -> bool {
        self.requested
    }
}

impl RoomSimulation {
    #[cfg(test)]
    pub(crate) fn projectile_pull_sample(&self) -> Option<(Vec3, bool)> {
        self.room_deployables
            .values()
            .find_map(|dep| Some((dep.position, dep.pull.as_ref()?.triggered())))
    }
    pub(super) fn start_projectile_controller(
        &mut self,
        owner: BodyId,
        team: u8,
        tick: u32,
        launch: &mut AdmittedFlight,
    ) {
        let Some((shot, definition)) = launch.flight.source_volley.zip(launch.flight.definition())
        else {
            return;
        };
        let Some(state) = self.player_body(owner) else {
            return;
        };
        let yaw = state.mover.pose().yaw;
        let output = state.runtime.as_ref().and_then(|runtime| runtime.projectile_output(&shot));
        if self.has_projectile_fuse(definition) {
            if let Some(wire) = self.spawn_projectile_actor(
                owner.entity, team, ImpactSpawn { definition, on_spawn_graph: None },
                launch.flight.position(), yaw, tick, true,
            ) {
                if !self.bind_launched_projectile_reference(owner, shot.instance, output, wire) {
                    self.retire_projectile_controller(wire);
                    return;
                }
                launch.flight.script_entity = Some(wire);
                if let Some(dep)=self.room_deployables.get_mut(&wire) {
                    dep.bind_projectile_controller(launch.token);
                    dep.set_script_motion_radius(launch.flight.terrain_radius());
                    dep.sync_projectile_pose(launch.flight.position(),launch.flight.velocity(),tick);
                }
                launch.impact_spawn = None;
                if let Some(presentation) = launch.presentation.as_mut() {
                    std::sync::Arc::make_mut(presentation).script_actor = Some(wire);
                }
            }
            return;
        }
        if self.script_graphs.as_ref()
            .is_some_and(|(graphs, _)| has_termination_script(graphs, definition))
        {
            if let Some(wire) = self.spawn_projectile_actor(
                owner.entity, team, ImpactSpawn { definition, on_spawn_graph: None },
                launch.flight.position(), yaw, tick, true,
            ) {
                if !self.bind_launched_projectile_reference(owner, shot.instance, output, wire) {
                    self.retire_projectile_controller(wire);
                    return;
                }
                launch.flight.script_entity = Some(wire);
                if let Some(dep)=self.room_deployables.get_mut(&wire) {
                    dep.bind_projectile_controller(launch.token);
                    dep.set_script_motion_radius(launch.flight.terrain_radius());
                    dep.sync_projectile_pose(launch.flight.position(),launch.flight.velocity(),tick);
                }
                if let Some(presentation) = launch.presentation.as_mut() {
                    std::sync::Arc::make_mut(presentation).script_actor = Some(wire);
                }
                if launch.impact_spawn.is_some_and(|spawn| spawn.definition == definition) {
                    // This is the same persistent entity before and after contact.
                    // Keep its identity instead of creating a second landed copy.
                    launch.impact_spawn = None;
                }
            }
            return;
        }
        let pull = self.script_graphs.as_ref()
            .and_then(|(graphs, _)| FlightPull::from_definition(graphs, definition));
        if output.is_none() && pull.is_none() { return; }
        let spawn = ImpactSpawn { definition, on_spawn_graph: None };
        let Some(wire) = self.spawn_projectile_actor(owner.entity, team, spawn,
            launch.flight.position(), yaw, tick, true) else { return };
        if self.bind_launched_projectile_reference(owner, shot.instance, output, wire) {
            let projectile = self.room_deployables.get_mut(&wire).expect("spawned projectile");
            projectile.bind_projectile_controller(launch.token);
            projectile.set_script_motion_radius(launch.flight.terrain_radius());
            projectile.sync_projectile_pose(launch.flight.position(), launch.flight.velocity(), tick);
            if pull.is_some() {
                projectile.pull = pull;
                if let Some(world) = projectile.world.as_mut() { world.controlled_flight = true; }
            }
            if let Some(presentation) = launch.presentation.as_mut() {
                std::sync::Arc::make_mut(presentation).script_actor = Some(wire);
            }
            launch.flight.script_entity = Some(wire);
            if launch.impact_spawn.is_some_and(|spawn| spawn.definition == definition) {
                launch.impact_spawn = None;
            }
        } else {
            self.retire_projectile_controller(wire);
        }
    }

    fn bind_launched_projectile_reference(
        &mut self, owner: BodyId, instance: u16, output: Option<crate::script_expr::Variable>, wire: u32,
    ) -> bool {
        output.is_none_or(|variable| self.player_body_mut(owner)
            .and_then(|body| body.runtime.as_mut())
            .is_some_and(|runtime| runtime.bind_projectile_output(instance, variable, wire)))
    }

    pub(super) fn position_projectile_controller(&mut self, flight: Entity, tick: u32) {
        let Some((wire, point, velocity, bounced)) = self
            .world
            .get::<AdmittedFlight>(flight)
            .and_then(|a| Some((a.flight.script_entity?, a.flight.position(), a.flight.velocity(), a.flight.has_rebounded())))
        else {
            return;
        };
        if let Some(dep) = self.room_deployables.get_mut(&wire) {
            dep.sync_projectile_pose(point,velocity,tick);
            if bounced { dep.start_landed_fuse(tick); }
        }
    }

    pub(super) fn finish_projectile_controller(
        &mut self,flight:Entity,point:Vec3,impact:bool,expired:bool,tick:u32,
    )->bool {
        let Some((wire,velocity))=self.world.get::<AdmittedFlight>(flight)
            .and_then(|a|Some((a.flight.script_entity?,a.flight.velocity()))) else {return false;};
        if !impact && !expired {
            self.retire_projectile_controller(wire);
            return false;
        }
        let mut queued=false;
        let mut retained=false;
        if let Some(dep) = self.room_deployables.get_mut(&wire) {
            dep.sync_projectile_pose(point,velocity,tick);
            if impact {dep.start_landed_fuse(tick);}
            queued = dep.queue_projectile_termination(tick);
            retained = dep.retains_projectile_after_contact();
            if let Some(pull) = dep.pull.as_mut() {
                pull.requested = true;
                if let Some(component) = dep.component.as_mut() {
                    let _ = component.queue_room_message_from(
                        dep.owner,
                        crate::script_init::RoomMessage {
                            id: pull.activate,
                            parameters: Default::default(),
                        },
                    );
                }
            }
        }
        if !retained && !queued {
            self.retire_projectile_controller(wire);
        }
        queued
    }

    pub(super) fn retire_projectile_controller(&mut self, wire: u32) {
        if let Some(dep) = self.room_deployables.shift_remove(&wire) {
            self.world.despawn(dep.ecs_entity);
            std::sync::Arc::make_mut(&mut self.retired_entity_ids).insert(wire);
            self.retired_enemies.push(wire);
        }
    }

    pub(super) fn advance_projectile_pulls(
        &mut self,
        queries: &crate::scene_assets::BotQueries<'_>,
        tick: u32,
    ) -> Result<(), CombatError> {
        let Some(frame) = self.spatial_frame() else {
            return Ok(());
        };
        let mut moves = Vec::new();
        let mut retire = Vec::new();
        for (&wire, dep) in &mut self.room_deployables {
            let Some(pull) = dep.pull.as_mut().filter(|p| p.requested) else {
                continue;
            };
            let since = *pull.since.get_or_insert(tick);
            if tick == since {
                for candidate in frame.candidates() {
                    if candidate.entity == dep.owner
                        || (!self.free_for_all && candidate.team == Some(dep.team))
                    {
                        continue;
                    }
                    let Some((feet, _)) = frame.actor_pose(candidate.entity) else {
                        continue;
                    };
                    let pose = frame.actor_target_pose(candidate.entity, feet);
                    let centre = [feet[0], feet[1] + pose.height * 0.5, feet[2]];
                    if pose.surface_distance(dep.position, None) <= pull.radius
                        && frame.line_clear(dep.position, centre) == Some(true)
                    {
                        pull.targets.push(candidate.entity);
                    }
                }
            }
            let age = tick.saturating_sub(since);
            if age < pull.delay {
                continue;
            }
            let step = pull.speed * TICK_PERIOD.as_secs_f64();
            if age > pull.delay.saturating_add(pull.move_timeout) {
                retire.push(wire);
                continue;
            }
            let before = moves.len();
            for &target in &pull.targets {
                let Some((feet, _)) = frame.actor_pose(target) else {
                    continue;
                };
                let pose = frame.actor_target_pose(target, feet);
                let delta = [
                    dep.position[0] - feet[0],
                    dep.position[1] - (feet[1] + pose.height * 0.5),
                    dep.position[2] - feet[2],
                ];
                let distance = crate::static_ray::norm(delta);
                if distance > 0.05 {
                    moves.push((
                        target,
                        std::array::from_fn(|i| feet[i] + delta[i] * step.min(distance) / distance),
                    ));
                }
            }
            if moves.len() == before {
                retire.push(wire);
            }
        }
        for (target, point) in moves {
            if !self.actor_is_cc_immune(target, tick) {
                self.sweep_actor_to(queries, target, point, tick)?;
            }
        }
        for wire in retire {
            self.retire_projectile_controller(wire);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

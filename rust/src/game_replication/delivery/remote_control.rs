//! Temporary possession keeps the player's original ECS body and VM alive.
use super::*;

impl WorldDelivery {
    #[cfg(test)]
    pub(crate) fn acknowledged_controlled_script(
        &self, target: u32,
    ) -> Option<&crate::script_snapshot_wire::ProjectedSnapshot> {
        Some(self.acknowledged_controlled_script_chunk(target)?.1)
    }

    #[cfg(test)]
    pub(crate) fn acknowledged_controlled_script_chunk(
        &self, target: u32,
    ) -> Option<(u32, &crate::script_snapshot_wire::ProjectedSnapshot)> {
        let control = self.temporary_control.as_ref().filter(|control|control.lease.target == target)?;
        control.stream.base()
    }

    fn queue_temporary_possession(&mut self) {
        let Some(control) = &self.temporary_control else { return };
        let Some(body) = self.body.filter(|b| b.id == control.source) else { return };
        let target = if control.active {control.lease.target} else {control.source.entity};
        self.push(Record {
            update: EntityUpdate {
                entity: self.owner,
                operation: Some(Operation::Update(Possession {
                    body: target, hero: body.hero, skin: None,
                }.components().to_vec())),
                ..Default::default()
            },
            delivery: Delivery::TemporaryPossession {source: body.id, target},
        });
    }

    pub(super) fn refresh_temporary_control(&mut self, scene: &mut PreparedScene) -> io::Result<()> {
        let Some(source) = self.body.map(|b| b.id) else { return Ok(()) };
        let requested = scene.simulation_mut().temporary_control_request(source)
            .filter(|lease| scene.simulation().controllable_pet(source, lease.target).is_some());
        let current = self.temporary_control.as_ref()
            .filter(|control| control.active && control.source == source).map(|control| control.lease);
        if current == requested {return Ok(());}
        if let Some(control) = &mut self.temporary_control {
            scene.simulation_mut().stop_temporary_control(control.source, control.lease.target);
            control.active = false;
            control.possession_acked = false;
        }
        if let Some(lease) = requested {
            let Some((definition, position, yaw, team)) = scene.simulation().controllable_pet(source, lease.target) else {return Ok(())};
            let mover = scene.player_spawn_mover_at(definition, team, position, yaw)?;
            if scene.simulation_mut().start_temporary_control(source, lease.target, mover) {
                self.temporary_control = Some(TemporaryControlDelivery {
                    source, lease, active: true, possession_acked: false,
                    stream: BodyStream::new(lease.target),
                });
            }
        }
        self.queue_temporary_possession();
        self.remove_stale();
        Ok(())
    }

    pub(super) fn drive_temporary_control(
        &mut self, scene: &mut PreparedScene, command: Command, frame_us: u32, budget: usize,
    ) -> io::Result<Command> {
        self.refresh_temporary_control(scene)?;
        let Some((source, lease)) = self.temporary_control.as_ref()
            .filter(|control| control.active).map(|control| (control.source, control.lease)) else {return Ok(command)};
        let team = scene.simulation().player_body(source).map_or(self.viewer_team, |p| p.team);
        let frame = scene.simulation().movement_contact_frame();
        let blockers = frame.as_ref().map_or_else(Vec::new, |frame|
            self.owner_movement_blockers(frame, lease.target, team));
        let (simulation, rays) = scene.simulation_and_rays();
        simulation.advance_temporary_control(source, lease.target, command, rays,
            f64::from(frame_us) / 1_000_000.0, budget, &blockers)?;
        let pose = simulation.player_body(source).unwrap().mover.pose();
        Ok(Command {frame: command.frame, yaw: pose.yaw, pitch: pose.pitch, ..Default::default()})
    }

    pub(super) fn present_temporary_control(&mut self, scene: &PreparedScene, _tick: u32) -> io::Result<()> {
        let references = self.projectile_reference_aliases(scene.simulation());
        let Some(control) = &mut self.temporary_control else { return Ok(()) };
        if !control.active || !control.possession_acked || !self.created.contains(&control.lease.target) {
            return Ok(());
        }
        if control.stream.pending().next().is_some() {return Ok(());}
        control.stream.create_arrived();
        let Some(projection) = scene.simulation().temporary_control_projection(control.lease.target) else {return Ok(())};
        let encoder = projection.encoder;
        let chunk = if let Some((_, base)) = control.stream.base() {
            let command_frame=scene.simulation().temporary_control_command_frame(control.lease.target).unwrap_or(0);
            let same_frame=command_frame>0&&command_frame==control.stream.command_frame();
            let Some(kind) = control.stream.owner_kind(command_frame, same_frame, false).map_err(invalid)? else {return Ok(())};
            let mut snapshot = encoder.project_next(projection.snapshot, base).map_err(invalid)?;
            snapshot.map_entity_references(|id| references.resolve(id));
            if same_frame && &snapshot==control.stream.latest_snapshot().unwrap_or(base) {return Ok(());}
            encoder.queue_delta(&mut control.stream, &snapshot, kind, 16).map_err(invalid)?
        } else {
            let mut snapshot = encoder.project(projection.snapshot, View::Owner).map_err(invalid)?;
            snapshot.map_entity_references(|id| references.resolve(id));
            Some(encoder.queue_full(&mut control.stream, &snapshot).map_err(invalid)?)
        };
        let Some(chunk) = chunk else {return Ok(())};
        ensure_script_chunk_fits(&chunk.update, "controlled character owner frame exceeds datagram budget")?;
        let source = control.source;
        let target = control.lease.target;
        self.push(Record {update: chunk.update,
            delivery: Delivery::TemporaryControlScript {source, target, last: chunk.last}});
        Ok(())
    }
}

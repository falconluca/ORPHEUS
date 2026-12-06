//! State-scoped control of an owned character while its original body stays alive.
use super::*;
use std::io;
use crate::{commands::Command, game_replication::{BodyId, TemporaryControl},
    mover::Mover, collision_index::TriangleIndex, script_snapshot_wire::{SceneProjection, SnapshotEncoder}};

impl RoomSimulation {
    pub(crate) fn temporary_control_request(&mut self, source: BodyId) -> Option<TemporaryControl> {
        let state = self.player_body_mut(source)?;
        if !state.alive() { return None; }
        state.runtime.as_mut()?.temporary_control()
    }

    pub(crate) fn controllable_pet(
        &self, source: BodyId, target: u32,
    ) -> Option<(u64, Vec3, i32, u8)> {
        self.player_body(source).filter(|s| s.alive())?;
        let pet = self.room_pets.get(&target)?;
        #[cfg(test)]
        if std::env::var_os("ORPHEUS_TEMPORARY_CONTROL_TRACE").is_some()
            && self.player_body(source).unwrap().frame%32==0 {
            eprintln!("control target{target:08x} owner{:08x} source{:08x} attach{:?} health{:?} vm{} world{} companion{}",
                pet.owner,source.entity,pet.attach,pet.vitals.as_ref().map(|v|(v.total(),v.death())),
                pet.component.is_some(),pet.world.is_some(),pet.companion.is_some());
        }
        (pet.owner == source.entity && pet.attach.is_none()
            && pet.vitals.as_ref().is_none_or(|v| v.death().is_none())
            && pet.component.is_some() && pet.companion.is_none())
            .then_some((pet.definition, pet.position, pet.yaw, pet.team))
    }

    pub(crate) fn start_temporary_control(
        &mut self, source: BodyId, target: u32, mover: Mover,
    ) -> bool {
        if self.controllable_pet(source, target).is_none() { return false; }
        let controller = self.player_body(source).unwrap().owner;
        let pet = self.room_pets.get_mut(&target).unwrap();
        pet.summoned_character = true;
        pet.world_movement = true;
        pet.published_movement = true;
        pet.control_mover = Some(mover);
        if let Some(world) = &mut pet.world {
            world.controlled_by = Some(controller);
        }
        true
    }

    pub(crate) fn stop_temporary_control(&mut self, source: BodyId, target: u32) {
        if let Some(pet) = self.room_pets.get_mut(&target).filter(|p| p.owner == source.entity) {
            pet.control_mover = None;
            pet.script_velocity = [0.0; 3];
            if let Some(world) = &mut pet.world { world.controlled_by = None; }
        }
    }

    pub(crate) fn advance_temporary_control(
        &mut self, source: BodyId, target: u32, command: Command,
        rays: &TriangleIndex, dt: f64, budget: usize, blockers: &[crate::contact_cache::CapsulePose],
    ) -> io::Result<bool> {
        if self.controllable_pet(source, target).is_none() { return Ok(false); }
        let frame = self.spatial_frame.as_ref().map(|(_, frame)| Arc::clone(frame));
        let pet = self.room_pets.get_mut(&target).unwrap();
        let Some((mover, (component, world))) = pet.control_mover.as_mut()
            .zip(pet.component.as_mut().zip(pet.world.as_mut())) else {return Ok(false)};
        world.tick = command.frame;
        world.spatial_frame = frame;
        world.own_health = pet.vitals.as_ref().map(super::super::ActorHealthSnapshot::from_vitals);
        if let Some(modifiers) = component.published_movement_modifiers() {
            mover.track_modifiers(command.frame, modifiers);
        }
        let mut fault = None;
        let mut poses = mover.pending_poses(command);
        mover.step_pending(rays, &mut poses, dt, budget, || blockers, |mover, command| {
            let pose = mover.pose();
            world.tick = command.frame;
            world.position = pose.position;
            world.character_pose = Some((pose, mover.eye_height()));
            if fault.is_none() {
                fault = component.advance_command(command, world).err();
            }
        }).map_err(io::Error::other)?;
        if let Some(error) = fault { return Err(io::Error::other(error)); }
        #[cfg(test)]
        if command.frame%16==0 && std::env::var_os("ORPHEUS_TEMPORARY_CONTROL_TRACE").is_some() {
            if let Some(snapshot)=component.snapshot() {
                let branches:Vec<_>=snapshot.instances.iter()
                    .filter(|(_,instance)|matches!(instance.graph,0x233|0x234))
                    .map(|(id,instance)|(*id,instance.graph,
                        instance.states.iter().filter(|(_,state)|state.active)
                            .map(|(raw,state)|(*raw,format!("{:?}",state.kind))).collect::<Vec<_>>(),
                        instance.variables.clone())).collect();
                eprintln!("controlled pet {target:08x} frame{} buttons{:x} pools{:?} branches{branches:?}",
                    command.frame,command.buttons,pet.vitals.as_ref().map(|hp|(hp.total(),hp.death())));
            }
        }
        let pose = mover.pose();
        pet.position = pose.position;
        pet.yaw = pose.yaw;
        pet.script_pitch = pose.pitch;
        pet.script_velocity = pose.velocity;
        Ok(true)
    }

    pub(crate) fn temporary_control_command_frame(&self, target: u32) -> Option<u32> {
        self.room_pets.get(&target)?.control_mover.as_ref()?.pose().frame
    }

    pub(crate) fn temporary_control_projection(&self, target: u32) -> Option<SceneProjection<'_>> {
        let pet = self.room_pets.get(&target)?;
        let snapshot = pet.component.as_ref()?.snapshot()?;
        let graphs = &pet.world.as_ref()?.graphs;
        let codecs = self.script_codecs.as_deref().or_else(|| self.stock_bots.as_ref().map(|c| c.codecs.as_ref()))?;
        Some(SceneProjection {snapshot, encoder: SnapshotEncoder::new(graphs, codecs)})
    }
}

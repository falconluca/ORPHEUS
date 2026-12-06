//! Native component74 participant bindings, captured with the room frame.
//! Possession/controller relations alone do not establish a scene participant.
use super::RoomSpatialFrame;

impl RoomSpatialFrame {
    /// Some(0): known entity without a scene participant. None: unknown entity.
    pub(crate) fn actor_participant(&self, entity:u32) -> Option<u32> {
        if self.is_retired(entity) {
            return Some(0);
        }
        if let Some(&participant)=self.participant_bindings.get(&entity) {
            return Some(participant);
        }
        (entity==0
            || self.script_targets.contains_key(&entity)
            || self.dead_bodies.contains_key(&entity)
            || self.controller_heroes.contains_key(&entity)
            || self.entity_facts.as_ref().is_some_and(|facts|facts.contains_key(&entity))
            || self.is_retired(entity))
            .then_some(0)
    }
}

#[cfg(test)]
mod tests {
    use crate::{game_combat::RoomSimulation,script_graph::RoomSpatialNeeds};
    use std::sync::Arc;

    #[test]
    fn room_participant_binding_distinguishes_real_participant_pve_absence_and_unknown() {
        let fixture:serde_json::Value=serde_json::from_str(include_str!(
            "../../../fixtures/behavior/statescript-participant-query-v1.json")).unwrap();
        let mut room=RoomSimulation::new(Vec::new()).unwrap();
        room.enable_spatial_queries(false,Arc::new(crate::game_combat::tests::fixture_ground()),
            RoomSpatialNeeds::Queries);
        let mut frame=room.capture_spatial_frame(10).unwrap().unwrap().as_ref().clone();
        let body=fixture["source"].as_u64().unwrap()as u32;
        let controller=fixture["real_participant"].as_u64().unwrap()as u32;
        frame.participant_bindings.insert(body,controller);
        frame.participant_bindings.insert(controller,controller);
        let pve=fixture["pve_controller"].as_u64().unwrap()as u32;
        // Its owning controller is known; no actual participant binding exists.
        frame.controller_heroes.insert(pve,0);
        assert_eq!(frame.actor_participant(body),Some(controller));
        assert_eq!(frame.actor_participant(controller),Some(controller));
        assert_eq!(frame.actor_participant(pve),Some(0));
        assert_eq!(frame.actor_participant(0),Some(0));
        assert_eq!(frame.actor_participant(0xa000_9901),None);
        // A stale cached binding cannot resurrect a tombstoned body.
        Arc::make_mut(&mut frame.retired).insert(body);
        assert_eq!(frame.actor_participant(body),Some(0),"retired body must not resolve its former participant");
        assert_eq!(frame.actor_participant(controller),Some(controller),
            "retiring a body does not retire its real scene participant");
    }
}

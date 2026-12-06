use super::*;
use crate::{contact_world::ContactWorld, mover_settings::MoverSettings};

#[test]
fn room_hardpoint_position_fallback_rejects_unknown_partial_and_retired_models() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/hardpoint-position-fallback-v1.json")).unwrap();
    let graphs = crate::script_graph::GraphStore::from_json(
        fixture["bundle"].to_string().as_bytes()).unwrap();
    let point = crate::script_graph::asset_guid(&fixture["hardpoint"]).unwrap();
    let position: Vec3 = serde_json::from_value(fixture["position"].clone()).unwrap();
    let contact = Arc::new(ContactWorld::new(Vec::new()).unwrap());
    for case in fixture["models"].as_array().unwrap() {
        let definition = crate::script_graph::asset_guid(&case["definition"]).unwrap();
        let skin = case["skin"].as_u64().unwrap();
        let expected = case["fallback"].as_bool().unwrap().then_some(position);
        let mut room = RoomSimulation::new(Vec::new()).unwrap();
        room.enable_spatial_queries(false, Arc::new(fixture_ground()), RoomSpatialNeeds::EntityFacts);
        let body = BodyId { entity: 71, generation: 1 };
        let mut create = crate::world::Create::new(definition, vec![]);
        create.skin.guid = skin;
        let update = EntityUpdate {
            entity: body.entity,
            operation: Some(Operation::Create(Box::new(create))),
            ..Default::default()
        };
        let mover = crate::mover::Mover::new(MoverSettings::default(), Arc::clone(&contact),
            position, 16384, 0x08).unwrap();
        room.spawn_player_body(PlayerBodyState::new(
            body, 70, 0, 0, 1, mover, None, 10, Some(update))).unwrap();
        room.prepare_spatial_frame(10).unwrap();
        let initial = room.spatial_frame().unwrap();
        assert_eq!(initial.actor_hardpoint_frame(&graphs, body.entity, point), None);
        assert_eq!(initial.actor_hardpoint_fallback_position(&graphs, body.entity, point),
            expected, "{}", case["name"]);
        assert_eq!(initial.actor_hardpoint_fallback_position(&graphs, 72, point), None);
        assert_eq!(hardpoint_position_fallback(&graphs, definition, point,
            [f64::INFINITY, 4.0, 5.0]), None);
        assert!(room.retire_player_body(body));
        room.prepare_spatial_frame(11).unwrap();
        assert_eq!(room.spatial_frame().unwrap()
            .actor_hardpoint_fallback_position(&graphs, body.entity, point), None);
        assert_eq!(initial.actor_hardpoint_fallback_position(&graphs, body.entity, point), expected,
            "a frozen living snapshot must preserve its own position");
    }
}

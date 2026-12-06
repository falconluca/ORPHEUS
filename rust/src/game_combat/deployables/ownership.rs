//! Authored ownership is independent of the room's creator and credit identity.
use super::*;
use serde_json::json;

#[test]
fn pet_owner_wire_and_expression_keep_raw_controller_body_and_zero_distinct() {
    let contract:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-authored-owner-v1.json")).unwrap();
    let metadata:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-owner-presentation-v1.json")).unwrap();
    let graphs=Arc::new(GraphStore::from_json(metadata["bundle"].to_string().as_bytes()).unwrap());
    for (index,case) in contract["room_cases"].as_array().unwrap().iter().enumerate() {
        let bots=super::super::tests::fixture_bots();
        let creator=bots[0].entity;
        let controller=contract["input"]["controller"].as_u64().unwrap() as u32;
        let mut room=RoomSimulation::new(bots).unwrap();
        room.set_script_graphs(Arc::clone(&graphs),1);
        room.enable_spatial_queries(false,Arc::new(super::super::tests::fixture_ground()),
            super::super::RoomSpatialNeeds::Queries);
        let mut frame=room.capture_spatial_frame(10).unwrap().unwrap();
        let sampled=Arc::make_mut(&mut frame);
        sampled.script_targets.get_mut(&creator).unwrap().controller=Some(controller);
        sampled.player_wires.insert(controller,creator);
        room.spatial_frame=Some((10,frame));
        let raw=case["authored_owner"].as_u64().map(|n|n as u32);
        let wire=0xc008_7200+index as u32;
        room.spawn_room_pet_with_owner(creator,0,wire,0x0400_0000_0000_7101,None,
            [0.,0.,0.],0,Some(100.),None,10,raw);
        let expected=raw.unwrap_or(creator);
        let pet=room.room_pets.get_mut(&wire).unwrap();
        assert_eq!(pet.owner,creator,"authored ownership must not replace creator/credit");
        let Some(Operation::Create(create))=pet.create(wire).unwrap().operation else {panic!("create")};
        assert_eq!(create.components.iter().find(|c|c.index==72).unwrap().fields,
            [Some(crate::world::ComponentValue::Entity(expected))]);
        let component=pet.component.as_mut().unwrap();
        let world=pet.world.as_mut().unwrap();
        assert_eq!(world.owner,creator);
        let site=Site{entity:wire,instance:1,graph:1,node:Some(1)};
        assert_eq!(world.creation_primary_possessor(site,creator),Some(controller));
        assert_eq!(world.creation_primary_possessor(site,0),Some(0));
        assert_eq!(world.creation_primary_possessor(site,0xa000_ffff),None);
        assert_eq!(world.related_entity(site,EntityRelation::AiControlEntity,creator),Some(0),
            "legacy query contexts keep their previous semantics");
        let owner=json!({"$":"STU_F76C486C","m_D63CBEC2":{"$":"STU_B5A0CAF0"}});
        assert_eq!(component.evaluate_state_config(1,0,&owner,world),Ok(Value::Entity(expected)));
        let body=json!({"$":"STU_0AC15F78","m_entity":owner});
        let resolved=component.evaluate_state_config(1,0,&body,world);
        if expected==controller {
            assert_eq!(resolved,Ok(Value::Entity(creator)));
            world.controlled_by=Some(controller);
            assert_eq!(component.evaluate_state_config(1,0,&body,world),Ok(Value::Entity(wire)),
                "temporary control resolves the current body through0AC, without changing raw72");
        } else if expected==0 {
            assert_eq!(resolved,Ok(Value::Entity(0)));
        } else {
            assert!(resolved.is_err(),"a creator body must not be implicitly converted into a controller");
        }
        let mut published=room.capture_spatial_frame(11).unwrap().unwrap();
        assert_eq!(published.actor_owner(wire),Some(expected));
        assert_eq!(published.actor_creator(wire),Some(creator));
        Arc::make_mut(&mut published).player_wires.insert(controller,creator);
        if expected!=0 {
            assert_eq!(published.entity_team(wire),published.entity_team(creator),
                "team queries explicitly resolve controller ownership without changing raw72");
        }
    }
}


#[test]
fn persistent_projectile_owner_captures_primary_possessor_without_replacing_credit() {
    let fixture: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/persistent-projectile-owner-v1.json")).unwrap();
    let graphs = Arc::new(GraphStore::from_json(fixture["bundle"].to_string().as_bytes()).unwrap());
    for case in fixture["cases"].as_array().unwrap() {
        let bots = super::super::tests::fixture_bots();
        let known_creator = bots[0].entity;
        let creator = if case["known_creator"] == true { known_creator } else { 0xa000_ffff };
        let controller = fixture["controller"].as_u64().unwrap() as u32;
        let mut room = RoomSimulation::new(bots).unwrap();
        room.set_script_graphs(Arc::clone(&graphs), 1);
        room.enable_spatial_queries(false, Arc::new(super::super::tests::fixture_ground()),
            super::super::RoomSpatialNeeds::Queries);
        let mut frame = room.capture_spatial_frame(10).unwrap().unwrap();
        if case["controller"] == true {
            let sampled = Arc::make_mut(&mut frame);
            sampled.script_targets.get_mut(&known_creator).unwrap().controller = Some(controller);
            sampled.player_wires.insert(controller, known_creator);
        }
        room.spatial_frame = Some((10, frame));
        let expected = match case["owner"].as_str().unwrap() {
            "controller" => Some(controller), "zero" => Some(0), "absent" => None,
            other => panic!("unknown owner case {other}"),
        };
        let definition = crate::accounts::parse_guid(case["definition"].as_str().unwrap()).unwrap();
        let wire = room.spawn_projectile_actor(creator, 0,
            ImpactSpawn { definition, on_spawn_graph: None }, [0.;3], 0, 10, false).unwrap();
        let dep = room.room_deployables.get_mut(&wire).unwrap();
        assert_eq!(dep.owner, creator, "damage credit keeps the physical creator");
        assert_eq!(dep.pet_owner, expected, "{}", case["name"]);
        let component = dep.component.as_mut().unwrap();
        let world = dep.world.as_mut().unwrap();
        assert_eq!((world.owner, world.pet_owner), (creator, expected));
        let config = json!({"$":"STU_F76C486C","m_D63CBEC2":{"$":"STU_B5A0CAF0"}});
        let raw = component.evaluate_state_config(1, 0, &config, world);
        if let Some(expected) = expected { assert_eq!(raw, Ok(Value::Entity(expected))); }
        else { assert_eq!(raw, Ok(Value::Entity(0)),
            "F76 returns native null for a known actor without component72"); }
        if expected == Some(controller) {
            let body = json!({"$":"STU_0AC15F78","m_entity":config});
            assert_eq!(component.evaluate_state_config(1, 0, &body, world),
                Ok(Value::Entity(known_creator)));
        }
        let published = room.capture_spatial_frame(11).unwrap().unwrap();
        assert_eq!(published.actor_owner(wire), expected);
        assert_eq!(published.actor_creator(wire), Some(creator));
        let read_owner = |update: EntityUpdate| {
            let Some(Operation::Create(create)) = update.operation else { panic!("Create") };
            create.components.iter().find(|component| component.index == 72)
                .map(|component| component.fields.clone())
        };
        let expected_fields = expected.map(|owner|vec![Some(crate::world::ComponentValue::Entity(owner))]);
        assert_eq!(read_owner(room.deployable_creates().find(|update|update.entity == wire).unwrap()), expected_fields);
        room.spatial_frame = None;
        room.transfer_owner_pets_and_deployables(creator, creator + 0x1000);
        let dep = &room.room_deployables[&wire];
        assert_eq!((dep.owner, dep.pet_owner), (creator + 0x1000, expected));
        assert_eq!(dep.world.as_ref().unwrap().pet_owner, expected);
        assert_eq!(read_owner(room.initial_deployable_creates().find(|update|update.entity == wire).unwrap()), expected_fields,
            "a late observer uses the captured raw owner after creator-body replacement");
    }
}

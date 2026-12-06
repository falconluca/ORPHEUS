use super::*;
use crate::{contact_world::ContactWorld, game_combat::{BodyId,PlayerBodyState},
    mover::Mover,mover_settings::MoverSettings,script_graph::RoomSpatialNeeds};

#[test]
fn hidden_stationary_pet_publishes_its_admitted_pose_on_reveal_and_recast() {
    let contract:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-model-reveal-v1.json")).unwrap();
    let base:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-model-attachment-v1.json")).unwrap();
    for positioned in [true,false] {
        let mut bundle=base["bundle"].clone();
        let graph=&mut bundle["graphs"][0];
        graph["items"]=serde_json::json!(3);
        graph["states"]=serde_json::json!([1,2]);
        graph["remote"]=serde_json::json!([2]);
        graph["header"]["m_statesBitCount"]=serde_json::json!(2);
        graph["header"]["m_remoteSyncNodesBitCount"]=serde_json::json!(1);
        graph["nodes"]=serde_json::json!([
            {"pos":0,"uid":0,"rid":0,"remote":-1,"state":null,"client_only":false,"server_only":false,
             "class":"STUStatescriptEntry","fields":{"m_outPlug":{"$":"STUStatescriptOutputPlug","links":[[1,"m_beginPlug"]]}}},
            {"pos":1,"uid":1,"rid":1,"remote":-1,"state":0,"client_only":false,"server_only":false,
             "class":"STUStatescriptStateWait","fields":{"m_2BBEEAB8":1,
                "m_timeout":{"$":"STUConfigVarFloat","m_value":contract["hide_seconds"]},
                "m_subgraphPlug":{"$":"STU_904BFCEC","links":[[2,"m_beginPlug"]],"m_FF3DAF1E":[1]},
                "m_onFinishedPlug":{"$":"STUStatescriptOutputPlug","links":[]},
                "m_onAbortPlug":{"$":"STUStatescriptOutputPlug","links":[]}}},
            {"pos":2,"uid":2,"rid":2,"remote":0,"state":1,"client_only":false,"server_only":false,
             "class":"STU_33A46033","fields":{"m_2BBEEAB8":1,
                "m_381879C1":{"$":"STUConfigVarBool","m_value":true},
                "m_7E42F868":{"$":"STUConfigVarBool","m_value":true}}}
        ]);
        // Policy2 reuses a matching instance without replaying Entry. A
        // distinct played graph provides the second real timed hide.
        let mut rehide=graph.clone();
        rehide["index"]=contract["rehide_graph"].clone();
        bundle["graphs"].as_array_mut().unwrap().push(rehide);
        let graphs=Arc::new(GraphStore::from_json(bundle.to_string().as_bytes()).unwrap());
        let mut room=RoomSimulation::new(Vec::new()).unwrap();
        room.set_script_graphs(graphs,1);
        room.enable_spatial_queries(false,Arc::new(super::super::tests::fixture_ground()),RoomSpatialNeeds::EntityFacts);
        let vec3=|key:&str|serde_json::from_value::<Vec3>(contract[key].clone()).unwrap();
        let owner=BodyId{entity:0xa000_0101,generation:1};
        let contact=Arc::new(ContactWorld::new(Vec::new()).unwrap());
        let mover=Mover::new(MoverSettings::default(),contact,vec3("owner_position"),0,0x08).unwrap();
        let definition=|key:&str|crate::accounts::parse_guid(base[key].as_str().unwrap()).unwrap();
        let create=EntityUpdate{entity:owner.entity,operation:Some(Operation::Create(Box::new(
            Create::new(definition("parent_definition"),vec![])))),..Default::default()};
        room.spawn_player_body(PlayerBodyState::new(owner,70,0,0,1,mover,None,100,Some(create))).unwrap();
        room.prepare_spatial_frame(100).unwrap();
        let wire=0xc008_7115;
        let point=vec3("pet_position");
        let yaw=contract["yaw"].as_i64().unwrap() as i32;
        room.spawn_room_pet(owner.entity,0,wire,definition("pet_definition"),None,
            positioned.then_some(point),yaw,None,None,100);
        let pet=&room.room_pets[&wire];
        let snapshot=pet.component.as_ref().unwrap().snapshot().unwrap();
        assert!(snapshot.diagnostics.is_empty(),"timed hide prerequisite failed: {:?}",snapshot.diagnostics);
        assert!(snapshot.instances[&1].states[&1].active,"the networked model-control state must begin through Wait's subtree");
        assert!(pet.hidden_by_script,"the actual timed hide must be active during Create");
        assert_eq!(pet.world_movement,positioned);
        assert!(!pet.published_movement);
        let create=pet.create(wire).unwrap();
        let Some(Operation::Create(c))=&create.operation else {panic!("pet Create")};
        assert_eq!(c.flags&crate::world::WITH_TRANSFORM,0);
        assert!(c.movement.is_none()&&create.movement.is_none());
        assert!(!room.published_pet_movements().any(|update|update.entity==wire));

        for tick in 101..=120 {room.advance_deployables(tick);}
        assert!(!room.room_pets[&wire].hidden_by_script,"the authored delay must expire");
        for (start,end) in [(120,120),(121,141)] {
            if start!=end {
                let rehide_graph=contract["rehide_graph"].as_u64().unwrap() as u32;
                room.play_pet_script(wire,Site{entity:owner.entity,instance:0,graph:1,node:None},
                    &PlayScript{source:owner.entity,graph:rehide_graph,policy:2,auto_retire:false,parameters:vec![],overrides:vec![]},start);
                room.advance_deployables(start);
                let snapshot=room.room_pets[&wire].component.as_ref().unwrap().snapshot().unwrap();
                assert!(snapshot.diagnostics.is_empty(),"second timed hide prerequisite failed: {:?}",snapshot.diagnostics);
                assert!(snapshot.instances.values().any(|instance|instance.graph==rehide_graph
                    &&instance.states.get(&1).is_some_and(|state|state.active)),
                    "the newly played graph must start its own timed hide");
                assert!(room.room_pets[&wire].hidden_by_script,"recast must hide the stationary pet again");
                assert!(!room.published_pet_movements().any(|update|update.entity==wire));
                for tick in start+1..=end {room.advance_deployables(tick);}
            }
            let pet=&room.room_pets[&wire];
            assert!(!pet.hidden_by_script);
            let movement=room.published_pet_movements().find(|update|update.entity==wire);
            if !positioned {
                assert!(movement.is_none(),"owner fallback coordinates never admit an unpositioned pet");
                assert!(!pet.world_movement);
                continue;
            }
            assert_eq!(pet.position,point);
            let movement=movement.expect("reveal must publish a stationary authored pose without another motion control");
            let payload=crate::world::frame(end,end,&[],&[],&[&movement]).unwrap();
            let received=crate::game_service::tests::harness::world_records(
                &crate::game_service::tests::harness::fixture(),
                &crate::game_link::Packet{payload,..Default::default()});
            let native=received[0].movement_pose.unwrap();
            assert!(native.position.iter().zip(point).all(|(a,b)|(a-b).abs()<1./1024.));
            assert_eq!(native.yaw,yaw);
            assert_eq!(native.parent,None);
            assert_eq!(received[0].movement_frame,Some(end));
            assert_eq!(native.velocity,[0.;3]);
        }
        room.despawn_room_pet(wire);
        assert!(!room.published_pet_movements().any(|update|update.entity==wire));
        assert!(room.take_retired_enemies().contains(&wire));
    }
}

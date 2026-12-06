use super::*;
use crate::script_init::{PetSpawn, World};

#[test]
fn body_world_pet_creation_preserves_authored_attachment_coordinates() {
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-model-attachment-v1.json")).unwrap();
    for case in fixture["creation_cases"].as_array().unwrap() {
        let (factory,spawn)=crate::script_player::fixture_body_factory();
        let mut body=factory.start(spawn).unwrap();
        body.world.position=[3.,4.,5.];
        body.world.movement.yaw=16384;
        let authored=case["position"].as_array().map(|_|serde_json::from_value(case["position"].clone()).unwrap());
        let site=Site{entity:spawn.entity,instance:1,graph:42,node:None};
        let wire=body.world.spawn_pet(site,PetSpawn{definition:0x0400_0000_0000_7106,
            owner:Some(spawn.controller),attach:Some(spawn.entity),position:authored,direction:None,
            up:None,bone:None,bone_attached:true,possessable:false}).unwrap();
        let pending=&body.world.pending_room_pets[&wire];
        let expected:[f64;3]=serde_json::from_value(case["local"].clone()).unwrap();
        assert!(pending.local_offset.unwrap().iter().zip(expected).all(|(a,b)|(a-b).abs()<1e-8),
            "{}: attachment {:?}, expected {expected:?}",case["name"],pending.local_offset);
        assert_eq!(pending.position,authored);
        assert_eq!(pending.pet_owner,Some(spawn.controller));
    }
}

#[test]
fn body_world_hardpoint_provider_preserves_selected_frame_and_body_yaw() {
    let frame_case:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/hardpoint-frame-v1.json")).unwrap();
    let mut fixture:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-model-attachment-v1.json")).unwrap();
    let body_key=fixture["parent_definition"].as_str().unwrap().to_string();
    let hp=frame_case["hardpoint"].as_str().unwrap();
    fixture["bundle"]["bodies"][&body_key]["model_hardpoints"]=serde_json::json!([{
        "skin":"0x0000000000000000","hardpoints":[hp],
        "reference_positions":{(hp):[11,12,13]},"reference_frames":{(hp):frame_case["frame"]}
    }]);
    let graphs=crate::script_graph::GraphStore::from_json(fixture["bundle"].to_string().as_bytes()).unwrap();
    let definition=crate::accounts::parse_guid(&body_key).unwrap();
    let model=graphs.bodies()[&definition].model_geometry(0).unwrap();
    let point=crate::accounts::parse_guid(hp).unwrap();
    for case in frame_case["body_transforms"].as_array().unwrap() {
        let (factory,spawn)=crate::script_player::fixture_body_factory();
        let mut body=factory.start(spawn).unwrap();
        body.world.position=serde_json::from_value(case["position"].clone()).unwrap();
        body.world.movement.yaw=case["yaw"].as_i64().unwrap() as i32;
        body.world.model_hardpoints=Some(Arc::clone(&model));
        let expected:[f64;16]=serde_json::from_value(case["expected"].clone()).unwrap();
        let actual=body.world.body_hardpoint_frame(spawn.entity,point).unwrap();
        assert!(actual.into_iter().zip(expected).all(|(a,b)|(a-b).abs()<1e-10));
        let site=Site{entity:spawn.entity,instance:1,graph:42,node:None};
        for class in ["STU_FC99C77E","STU_EE66D6C3","STU_24087C9E"] {
            let configured=serde_json::json!({"$":class,"m_entity":{"$":"STU_B5A0CAF0"},
                "m_hardPoint":{"$":"STUConfigVarHardPoint","m_hardPoint":hp}});
            assert!(body.world.native(site,&configured).is_none(),"configured hardpoints must reach the shared evaluator");
        }
    }
}

#[test]
fn body_world_named_bone_pet_keeps_world_physics_and_bone_local_native_pose() {
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-bone-frame-v1.json")).unwrap();
    let spec=&fixture["synthetic"];
    let mut bundle:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-model-attachment-v1.json")).unwrap();
    let key=bundle["parent_definition"].as_str().unwrap().to_owned();
    bundle["bundle"]["bodies"][&key]["model_hardpoints"]=serde_json::json!([{
        "skin":"0x0000000000000000","hardpoints":[],"reference_bones":[[17,spec["bone_frame"]]]
    }]);
    let graphs=crate::script_graph::GraphStore::from_json(bundle["bundle"].to_string().as_bytes()).unwrap();
    let definition=crate::accounts::parse_guid(&key).unwrap();
    let (factory,spawn)=crate::script_player::fixture_body_factory();
    let mut body=factory.start(spawn).unwrap();
    let root:[f64;16]=serde_json::from_value(spec["parent_frame"].clone()).unwrap();
    body.world.position=[root[12],root[13],root[14]];body.world.movement.yaw=16384;
    body.world.model_hardpoints=graphs.bodies()[&definition].model_geometry(0);
    let point:[f64;3]=serde_json::from_value(spec["world_position"].clone()).unwrap();
    let site=Site{entity:spawn.entity,instance:1,graph:42,node:None};
    let wire=body.world.spawn_pet(site,PetSpawn{definition:0x0400_0000_0000_7106,
        owner:Some(spawn.controller),attach:Some(spawn.entity),position:Some(point),
        direction:Some(serde_json::from_value(spec["world_forward"].clone()).unwrap()),
        up:Some(serde_json::from_value(spec["world_up"].clone()).unwrap()),
        bone:Some(0x0880_0000_0000_0011),bone_attached:true,possessable:false}).unwrap();
    let pending=&body.world.pending_room_pets[&wire];
    assert_eq!(pending.position,Some(point));
    let native=pending.native_pose.expect("the named bone must survive the deferred spawn");
    let local:[f64;3]=serde_json::from_value(spec["local_position"].clone()).unwrap();
    assert!(native.position.into_iter().zip(local).all(|(a,b)|(a-b).abs()<1e-12));
    assert_eq!(native.parent,Some((spawn.entity,17)));
    assert_ne!(pending.local_offset,Some(local),"physics root offset remains a separate frame");
}

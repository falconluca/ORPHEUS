use super::*;
use crate::{contact_world::ContactWorld, game_combat::{BodyId, PlayerBodyState},
    mover::Mover, mover_settings::MoverSettings, script_graph::RoomSpatialNeeds};

#[test]
fn room_pet_relative_model_pose_defaults_zero_offset_and_publishes_bone_motion() {
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-model-attachment-v1.json")).unwrap();
    let guid=|key:&str|crate::accounts::parse_guid(fixture[key].as_str().unwrap()).unwrap();
    for case in fixture["pose_cases"].as_array().unwrap() {
        let mut bundle=fixture["bundle"].clone();
        bundle["graphs"][0]["nodes"][1]["fields"]["m_4B679A9F"]=if case["offset"].is_null() {Json::Null}
            else {serde_json::json!({"$":"STUConfigVarVec3","m_value":{"X":case["offset"][0],"Y":case["offset"][1],"Z":case["offset"][2]}})};
        let graphs=Arc::new(GraphStore::from_json(bundle.to_string().as_bytes()).unwrap());
        let mut room=RoomSimulation::new(Vec::new()).unwrap();
        room.set_script_graphs(Arc::clone(&graphs),1);
        room.enable_spatial_queries(false,Arc::new(super::super::tests::fixture_ground()),RoomSpatialNeeds::EntityFacts);
        let owner=BodyId{entity:0xa000_0101,generation:1};
        let wire=0xc008_7106;
        let contact=Arc::new(ContactWorld::new(Vec::new()).unwrap());
        let mover=|pose:&Json|Mover::new(MoverSettings::default(),Arc::clone(&contact),
            serde_json::from_value(pose["position"].clone()).unwrap(),pose["yaw"].as_i64().unwrap() as i32,0x08).unwrap();
        let create=EntityUpdate{entity:owner.entity,operation:Some(Operation::Create(Box::new(
            Create::new(guid("parent_definition"),vec![])))),..Default::default()};
        room.spawn_player_body(PlayerBodyState::new(owner,70,0,0,1,mover(&fixture["poses"][0]),
            None,10,Some(create))).unwrap();
        room.prepare_spatial_frame(10).unwrap();
        room.spawn_room_pet(owner.entity,0,wire,guid("pet_definition"),None,
            [-50.,-50.,-50.],0,None,None,10);
        let pet=room.room_pets.get_mut(&wire).unwrap();
        pet.component.as_mut().unwrap().set_instance_variable(1,40,Value::Entity(owner.entity),pet.world.as_mut().unwrap()).unwrap();
        assert!(pet.component.as_ref().unwrap().snapshot().unwrap().instances[&1].states[&0].active,
            "the authored entry must actually activate the relative pose control before measuring it");
        for (index,pose) in fixture["poses"].as_array().unwrap().iter().enumerate() {
            let tick=11+index as u32;
            room.player_body_mut(owner).unwrap().mover=mover(pose);
            room.prepare_spatial_frame(tick).unwrap();
            room.advance_deployables(tick);
            let expected:Vec3=serde_json::from_value(case["expected"][index].clone()).unwrap();
            let pet=&room.room_pets[&wire];
            assert!(pet.position.iter().zip(expected).all(|(a,b)|(a-b).abs()<1e-8),
                "{} at pose{index}: authored model point {:?}, expected {expected:?}",case["name"],pet.position);
            let update=room.published_pet_movements().find(|u|u.entity==wire)
                .expect("an applied pose control must publish the actor movement");
            let local=case["offset"].as_array().map(|values|std::array::from_fn(|axis|
                values[axis].as_f64().unwrap())).unwrap_or([0.0;3]);
            let pose=update.movement.unwrap();
            assert_eq!(pose.position,local,"the wire retains model-local XYZ, not baked world XYZ");
            assert_eq!(pose.parent,Some((owner.entity,guid("bone") as u32)));
            assert_eq!((pose.yaw,pose.pitch,pose.body_pitch),(0,0,0));
            assert_eq!(pose.velocity,[0.0;3]);
            let create=pet.create(wire).unwrap();
            let Some(Operation::Create(c))=&create.operation else {panic!("model Create")};
            assert_eq!(c.position,local.map(|axis|axis as f32));
            assert_eq!(c.rotation,[0.0,0.0,0.0,1.0]);
            assert_eq!(c.movement,Some(pose));
            let payload=crate::world::frame(tick,tick,&[],&[],&[&create,&update]).unwrap();
            let packets=crate::game_service::tests::harness::world_records(
                &crate::game_service::tests::harness::fixture(),
                &crate::game_link::Packet {payload,..Default::default()});
            for received in [packets[0].create_movement.unwrap(),packets[1].movement_pose.unwrap()] {
                assert_eq!(received.parent,pose.parent);
                assert!(received.position.iter().zip(local).all(|(a,b)|(a-b).abs()<1.0/1024.0));
                assert_eq!((received.yaw,received.pitch,received.body_pitch),(0,0,0));
            }
            assert!(!pet.hidden_by_script);
        }
    }
}

#[test]
fn native_mover_template_embeds_creation_pose_without_promoting_summon_control() {
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-model-attachment-v1.json")).unwrap();
    let key=fixture["pet_definition"].as_str().unwrap();
    let definition=crate::accounts::parse_guid(key).unwrap();
    for case in fixture["layout_cases"].as_array().unwrap() {
        let mut bundle=fixture["bundle"].clone();
        bundle["entities"][key]["graphs"]=serde_json::json!([]);
        bundle["persistent_projectiles"]=serde_json::json!({(key):{
            "graphs":[],"components":case["components"]}});
        let graphs=Arc::new(GraphStore::from_json(bundle.to_string().as_bytes()).unwrap());
        let mut room=RoomSimulation::new(Vec::new()).unwrap();room.set_script_graphs(graphs,1);
        let wire=0xc008_7107;let position=[3.,4.,5.];let yaw=16384;
        room.spawn_room_pet(0xa000_0101,0,wire,definition,None,position,yaw,None,None,100);
        let pet=&room.room_pets[&wire];
        assert!(!pet.summoned_character,"native mover metadata must not invent AI/control eligibility");
        assert!(pet.control_mover.is_none());
        let create=pet.create(wire).unwrap();
        let Some(Operation::Create(native))=create.operation else {panic!("create")};
        if case["embedded_pose"]==true {
            let pose=native.movement.expect("CharacterMover blueprint requires the initial mover in Create");
            assert_eq!(pose.position,position);assert_eq!(pose.yaw,yaw);
            assert_eq!(native.frame_lead,Some(0),"the initial mover uses its actual packet tick");
            assert_eq!(Some(pose),create.movement);
        } else {
            assert!(native.movement.is_none(),"a static model must keep its static create layout");
        }
    }
}


#[test]
fn room_pet_native_animation_hold_requires_an_authored_model_component() {
    let base:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-model-attachment-v1.json")).unwrap();
    let spec:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/persistent-model-animation-v1.json")).unwrap();
    let key=base["pet_definition"].as_str().unwrap();
    let definition=crate::accounts::parse_guid(key).unwrap();
    for case in spec["host_controls"].as_array().unwrap() {
        let mut bundle=base["bundle"].clone();
        bundle["graphs"][0]["nodes"][1]["class"]=serde_json::json!("STUStatescriptStateAnim");
        bundle["graphs"][0]["nodes"][1]["fields"]=serde_json::json!({
            "m_2BBEEAB8":1,"m_86701C3E":spec["duration_seconds"],
            "m_2DEAE6A9":{"$":"STUConfigVarBool","m_value":true},
            "m_154DBA91":null,
            "m_A3B86BB0":{"$":"STUStatescriptOutputPlug","links":[]},
            "m_onFinishedPlug":{"$":"STUStatescriptOutputPlug","links":[]},
            "m_onEndPlug":{"$":"STUStatescriptOutputPlug","links":[]}
        });
        bundle["persistent_projectiles"]=serde_json::json!({(key):{
            "graphs":[],"components":case["components"]}});
        let graphs=Arc::new(GraphStore::from_json(bundle.to_string().as_bytes()).unwrap());
        let mut room=RoomSimulation::new(Vec::new()).unwrap();room.set_script_graphs(graphs,1);
        let wire=0xc008_7108;
        room.spawn_room_pet(0xa000_0101,0,wire,definition,None,[1.,2.,3.],0,None,None,0);
        assert!(room.room_pets[&wire].component.as_ref().unwrap().snapshot().unwrap()
            .instances[&1].states[&0].active,"the entry must activate the animation");
        for tick in 1..=20 {room.advance_deployables(tick);}
        let snapshot=room.room_pets[&wire].component.as_ref().unwrap().snapshot().unwrap();
        assert_eq!(snapshot.instances[&1].states[&0].active,
            case["active_after_duration"].as_bool().unwrap(),"{case}");
        assert!(snapshot.pending_timers.is_empty());
        assert!(snapshot.diagnostics.is_empty(),"{:?}",snapshot.diagnostics);
    }
}


#[test]
fn relative_model_wire_frame_tracks_animated_volume_instead_of_physical_roots() {
    let spec:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/relative-model-frame-volume-v1.json")).unwrap();
    let base:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-model-attachment-v1.json")).unwrap();
    let vec3=|value:&Json|serde_json::from_value::<Vec3>(value.clone()).unwrap();
    let owner=BodyId {entity:spec["parent_entity"].as_u64().unwrap() as u32,generation:1};
    let bone=spec["bone"].as_u64().unwrap() as u32;
    let physical_root=vec3(&spec["physical_root"]);
    let offset=vec3(&spec["local_position"]);
    let mut bundle=base["bundle"].clone();
    let key=base["parent_definition"].as_str().unwrap();
    bundle["bodies"][key]["model_hardpoints"][0]["reference_bones"]=
        serde_json::json!([[bone,[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1]]]);
    bundle["graphs"][0]["nodes"][1]["fields"]["m_888BCD8B"]["m_bone"]=
        serde_json::json!(format!("0x{:016X}",0x0880_0000_0000_0000_u64|u64::from(bone)));
    let graphs=Arc::new(GraphStore::from_json(bundle.to_string().as_bytes()).unwrap());
    let mut room=RoomSimulation::new(Vec::new()).unwrap();room.set_script_graphs(graphs,1);
    room.enable_spatial_queries(false,Arc::new(super::super::tests::fixture_ground()),RoomSpatialNeeds::EntityFacts);
    let contact=Arc::new(ContactWorld::new(Vec::new()).unwrap());
    let mover=Mover::new(MoverSettings::default(),contact,physical_root,0,0x08).unwrap();
    let parent_definition=crate::accounts::parse_guid(base["parent_definition"].as_str().unwrap()).unwrap();
    let create=EntityUpdate{entity:owner.entity,operation:Some(Operation::Create(Box::new(
        Create::new(parent_definition,vec![])))),..Default::default()};
    room.spawn_player_body(PlayerBodyState::new(owner,70,0,0,1,mover,None,10,Some(create))).unwrap();
    room.prepare_spatial_frame(10).unwrap();
    let pet_definition=crate::accounts::parse_guid(base["pet_definition"].as_str().unwrap()).unwrap();
    let wire=0xc008_7109;
    room.spawn_room_pet(owner.entity,0,wire,pet_definition,None,physical_root,0,None,None,10);
    let pet=room.room_pets.get_mut(&wire).unwrap();
    pet.component.as_mut().unwrap().set_instance_variable(1,40,Value::Entity(owner.entity),pet.world.as_mut().unwrap()).unwrap();
    room.prepare_spatial_frame(11).unwrap();room.advance_deployables(11);
    let update=room.published_pet_movements().find(|u|u.entity==wire).unwrap();
    let payload=crate::world::frame(11,11,&[],&[],&[&update]).unwrap();
    let received=crate::game_service::tests::harness::world_records(
        &crate::game_service::tests::harness::fixture(),
        &crate::game_link::Packet {payload,..Default::default()})[0].movement_pose.unwrap();
    assert_eq!(received.parent,Some((owner.entity,bone)));
    assert_eq!(received.position,offset);
    assert_eq!(room.room_pets[&wire].position,physical_root,
        "the authoritative physics root remains world-space");
    let low=vec3(&spec["model_bounds"]["min"]);let high=vec3(&spec["model_bounds"]["max"]);
    let endpoints=[vec3(&spec["body_capsule_local"]["bottom"]),vec3(&spec["body_capsule_local"]["top"])];
    let radius=spec["body_capsule_local"]["radius"].as_f64().unwrap();
    let reference: [f64;16]=serde_json::from_value(spec["reference_frame"].clone()).unwrap();
    let wrong_bone:[f64;16]=serde_json::from_value(spec["wrong_bone_frame"].clone()).unwrap();
    // Independent column-major affine evaluator: the receiver's local pose is
    // composed through the selected current bone frame once, not a server helper.
    let apply=|m:[f64;16],p:Vec3|std::array::from_fn::<_,3,_>(|axis|
        m[12+axis]+(0..3).map(|column|m[column*4+axis]*p[column]).sum::<f64>());
    let contains=|m:[f64;16],origin:Vec3|endpoints.iter().all(|&local| {
        let point=apply(m,local);
        (0..3).all(|column| {
            let x=(0..3).map(|axis|(point[axis]-origin[axis])*m[column*4+axis]).sum::<f64>();
            low[column]-1e-8<=x-radius && x+radius<=high[column]+1e-8
        })
    });
    let mut failed_controls=[false;4];
    for frame in spec["live_frames"].as_array().unwrap() {
        let matrix:[f64;16]=serde_json::from_value(frame.clone()).unwrap();
        let origin=apply(matrix,received.position);
        assert!(contains(matrix,origin),"received native bone-local pose must enclose the animated body");
        let transposed=std::array::from_fn(|i|matrix[(i%4)*4+i/4]);
        let mutants=[
            apply(reference,offset), // baked reference/world pose
            apply(matrix,physical_root), // world XYZ plus parent
            apply(transposed,offset), // wrong affine convention
            apply(wrong_bone,received.position), // wrong named bone frame
        ];
        for (index,mutant) in mutants.into_iter().enumerate() {
            failed_controls[index]|=!contains(matrix,mutant);
        }
    }
    assert!(failed_controls.into_iter().all(|failed|failed),
        "each documented wrong-frame control must fail the volume contract");
}

#[test]
fn room_pet_named_bone_create_retains_world_physics_and_local_receiver_geometry() {
    let spec:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-bone-frame-v1.json")).unwrap();
    let input=&spec["synthetic"];
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/pet-model-attachment-v1.json")).unwrap();
    let graphs=Arc::new(GraphStore::from_json(fixture["bundle"].to_string().as_bytes()).unwrap());
    let definition=crate::accounts::parse_guid(fixture["pet_definition"].as_str().unwrap()).unwrap();
    let owner=0xa000_0101;let wire=0xc008_7110;
    let position:Vec3=serde_json::from_value(input["world_position"].clone()).unwrap();
    let local:Vec3=serde_json::from_value(input["local_position"].clone()).unwrap();
    let native=Movement {position:local,parent:Some((owner,17)),..Movement::default()};
    let mut room=RoomSimulation::new(Vec::new()).unwrap();room.set_script_graphs(graphs,1);
    room.spawn_room_pet_with_native_pose(owner,0,wire,definition,Some(owner),position,
        16384,None,Some([0.4,1.3,0.2]),10,None,Some(native));
    let pet=&room.room_pets[&wire];
    assert_eq!(pet.position,position);
    let update=pet.create(wire).unwrap();
    let Some(Operation::Create(create))=&update.operation else {panic!("create");};
    assert_eq!(create.position,local.map(|axis|axis as f32));
    assert_eq!(create.rotation,[0.,0.,0.,1.]);
    assert_eq!(create.movement_parent,Some(owner));
    let payload=crate::world::frame(10,10,&[],&[],&[&update]).unwrap();
    let records=crate::game_service::tests::harness::world_records(
        &crate::game_service::tests::harness::fixture(),
        &crate::game_link::Packet{payload,..Default::default()});
    let received=records[0].create_movement.unwrap();
    assert_eq!(received.parent,Some((owner,17)));
    let frame:[f64;16]=serde_json::from_value(input["bone_world_frame"].clone()).unwrap();
    let world:[f64;3]=std::array::from_fn(|axis|frame[12+axis]+(0..3)
        .map(|column|frame[column*4+axis]*received.position[column]).sum::<f64>());
    assert!(world.into_iter().zip(position).all(|(a,b)|(a-b).abs()<0.001));
    assert_eq!(pet.position,position,"native serialization must not move world physics");
}

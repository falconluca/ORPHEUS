use super::*;
use crate::game_clock::TICK_PERIOD;
use std::collections::BTreeSet;

#[test]
#[ignore = "requires the 104319 Barrier Field and two Practice Range peers"]
fn prepared_reinhardt_shield_owner_and_observer_raise_release_and_raise_again() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/pet-owner-presentation-v1.json"
    )).unwrap();
    let case = &contract["prepared_104319"];
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = scene.heroes().find_hero(case["hero"].as_str().unwrap()).unwrap().guid;
    let runtime=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let schemas=crate::jam_codec::Schemas::load(runtime.join("data/game_schemas_174.json")).unwrap();
    let graphs=crate::script_graph::GraphStore::load(runtime.join("data/game_graphs_174.json.gz")).unwrap();
    let body=graphs.hero_gameplay_entity(hero).unwrap();
    let native_frame=graphs.bodies()[&body].model_geometry(0).unwrap()
        .reference_frame(0x0dc0_0000_0000_0029).expect("104319 shield hardpoint frame must be exported");
    // Authored095:51 supplies HP29 position plus0.2*its forward. Compare the
    // body-relative creation directly so eye/body-axis shortcuts cannot pass.
    let expected_offset:[f64;3]=std::array::from_fn(|axis|native_frame[12+axis]+0.2*native_frame[8+axis]);
    let attachment=graphs.bodies()[&body].model_geometry(0).unwrap();
    let resolve_model_point=|point:[f64;3],parent:Option<(u32,u32)>| {
        if let Some((_,bone))=parent.filter(|(_,bone)|*bone!=0) {
            attachment.bone_reference_point(0x0880_0000_0000_0000|u64::from(bone),point).unwrap()
        } else {point}
    };
    let mut received_offsets=[BTreeSet::new(),BTreeSet::new()];
    let card = PlayerCard::default();
    let viewers = [0_u8,1].map(|i| PlayerAppearance {
        entity: crate::game_service::player_entity(usize::from(i)), slot: i as i8,
        team: 0, card: &card
    });
    let (mut peers, ids, mut tick) = select_practice_peers(&mut scene, &viewers, [hero,crate::game_heroes::SOLDIER]);
    let definition = crate::script_graph::asset_guid(&case["definition"]).unwrap();
    let graph = case["graph"].as_u64().unwrap() as u32;
    let mut seen = [BTreeSet::new(),BTreeSet::new()];
    let mut created = BTreeSet::new();
    let mut owner_holds = [false,false];
    let mut cleared = [false,false];
    for step in 0..=270 {
        tick += 1;
        let hold = (85..155).contains(&step) || (200..240).contains(&step);
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        for (i,(world,_)) in peers.iter_mut().enumerate() {
            world.queue_commands(tick, &[Command {
                frame:tick, yaw: if step < 190 {0} else {0x8000},
                buttons:if i==0 && hold {SECONDARY} else {0}, ..Default::default()
            }]);
            world.advance_input(&mut scene,&viewers[i],RETAIL_QUANTA,16).unwrap();
            assert!(world.owner_script_fault.is_none());
        }
        let (room,query) = scene.bot_simulation();
        room.finish_tick(&query,tick,TICK_PERIOD*tick).unwrap();
        for update in room.initial_creates().unwrap() {
            let Some(Operation::Create(create)) = update.operation else {continue};
            if create.definition != definition {continue;}
            created.insert(update.entity);
            if step==110 || step==220 {
                let snapshot = room.pet_script_snapshot_for_test(update.entity);
                eprintln!("Barrier Field at {step}: create={create:?}");
                if let Some(snapshot) = snapshot {
                    eprintln!("Barrier Field at {step}: diagnostics {:?}",snapshot.diagnostics);
                    eprintln!("Barrier Field at {step}: entity variables {:?}",snapshot.variables);
                    for (&id, instance) in &snapshot.instances {
                        let active: Vec<_> = instance.states.iter().filter(|(_, state)| state.active)
                            .map(|(&raw, state)| (raw, state.kind)).collect();
                        eprintln!("Barrier Field at {step}: instance={id} graph={:04X} parent={:?} variables={:?} active={active:?}",
                            instance.graph,instance.parent,instance.variables);
                    }
                }
            }
            assert_eq!(create.movement_parent,Some(ids[0].entity));
            assert_eq!(create.rotation,[0.,0.,0.,1.]);
            let authored=resolve_model_point(create.position.map(f64::from),create.movement.and_then(|pose|pose.parent));
            assert!(authored.into_iter().zip(expected_offset).all(|(a,b)|(a-b).abs()<0.0001),
                "shield creation must preserve the authored hardpoint offset: {:?} vs{expected_offset:?}",create.position);
            // The authored D749 owner is the controller. The movement parent
            // and the creator credited for gameplay remain the body above.
            assert_eq!(create.components.iter().find(|c| c.index==72).unwrap().fields,
                [Some(crate::world::ComponentValue::Entity(viewers[0].entity))]);
        }
        if hold {
            let runtime = room.player_body(ids[0]).unwrap().runtime.as_ref().unwrap().snapshot().unwrap();
            let raised = runtime.instances.values().any(|i| i.graph==case["owner_graph"].as_u64().unwrap() as u32
                && i.states.get(&(case["owner_pet_state"].as_u64().unwrap() as u16)).is_some_and(|s|s.active));
            if step==110 {owner_holds[0]=raised;}
            if step==220 {owner_holds[1]=raised;}
        }
        // Relay the room lifecycle through the same delivery entry points
        // used by the worker before presenting each peer's scene scripts.
        let retired = room.take_retired_enemies();
        let spawned = room.take_created();
        for (i,(world,egress)) in peers.iter_mut().enumerate() {
            for &wire in &retired {world.retire_enemy(wire);}
            for update in &spawned {world.create_bot(update.clone());}
            world.present(&scene,tick).unwrap();
            world.present_scene_scripts(&scene,tick).unwrap();
            let (payload,sent)=transmit(world,Some(scene.simulation_mut()),egress,tick,tick-FIRST_TICK);
            transport_outcome(world,egress,sent.sequence,true);
            for record in crate::game_service::tests::harness::world_records(&schemas,
                &crate::game_link::Packet{payload,..Default::default()}) {
                if record.definition!=Some(definition as u32) {continue;}
                let mover=record.create_movement.expect("attached shield needs its parent-relative mover");
                let offset=record.create_position.expect("attached shield needs a native creation transform");
                let authored=resolve_model_point(offset.map(f64::from),mover.parent);
                assert!(authored.into_iter().zip(expected_offset).all(|(a,b)|(a-b).abs()<0.0001),
                    "owner and observer must receive the authored hardpoint position, peer{i}");
                assert_eq!(record.create_rotation,Some([0.,0.,0.,1.]));
                assert!(mover.position.into_iter().all(|v|v*crate::world::POSITION_UNITS==
                    (v*crate::world::POSITION_UNITS).round_ties_even()),
                    "embedded mover must preserve the exact native1/1024m position grid");
                assert!(resolve_model_point(mover.position,mover.parent).into_iter().zip(expected_offset)
                    .all(|(a,b)|(a-b).abs()<0.001),"native bone-local grid must resolve to the authored point");
                received_offsets[i].insert(record.entity);
            }
            for &wire in &created {
                if world.acknowledged_scene_script(wire).is_some_and(|snap|snap.has_graph(graph)) {
                    seen[i].insert(wire);
                }
            }
            if step==185 {
                cleared[i]=created.iter().all(|&wire|world.acknowledged_scene_script(wire).is_none());
            }
        }
    }
    eprintln!("Barrier Field created {created:?}, acknowledged owner {:?} observer {:?}, holds {owner_holds:?}, release clears {cleared:?}",seen[0],seen[1]);
    assert_eq!(created.len(),2,"each raising creates a new pet lifetime");
    assert_eq!(seen[0],created);
    assert_eq!(seen[1],created);
    assert_eq!(received_offsets[0],created,"both casts must deliver owner transforms");
    assert_eq!(received_offsets[1],created,"both casts must deliver observer transforms");
    assert_eq!(owner_holds,[true,true]);
    assert_eq!(cleared,[true,true]);
}


#[test]
#[ignore = "requires the 104319 Barrier Field, receiver model and two Practice Range peers"]
fn prepared_reinhardt_shield_native_bone_frame_matches_owner_and_observer_geometry() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/pet-bone-frame-v1.json"
    )).unwrap();
    let case = &contract["prepared_104319"];
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let graphs = assets.graphs();
    let hero = assets.heroes().find_hero(case["hero"].as_str().unwrap()).unwrap().guid;
    let body_definition = graphs.hero_gameplay_entity(hero).unwrap();
    let source = graphs.graph(case["graph"].as_u64().unwrap() as u32).unwrap()
        .node(case["pet_node"].as_u64().unwrap() as u16).unwrap();
    assert_eq!(source.class, "STUStatescriptStatePet");
    let bone = crate::script_graph::asset_guid(&source.fields["m_888BCD8B"]["m_bone"])
        .expect("the authored pet must retain its named bone, not a boolean attachment");
    assert_eq!(Some(bone),crate::script_graph::asset_guid(&case["bone"]));
    let hardpoint = crate::script_graph::asset_guid(&case["hardpoint"]).unwrap();
    let geometry = graphs.bodies()[&body_definition].model_geometry(0).unwrap();
    let hardpoint_frame = geometry.reference_frame(hardpoint).unwrap();
    // Recover the pinned bone matrix from independent basis probes. The public
    // geometry API returns transformed points, rather than a wire/mover helper.
    let bone_origin = geometry.bone_reference_point(bone,[0.;3]).unwrap();
    let mut bone_frame = [0.;16];
    for column in 0..3 {
        let mut unit = [0.;3];unit[column]=1.;
        let point = geometry.bone_reference_point(bone,unit).unwrap();
        for axis in 0..3 {bone_frame[column*4+axis]=point[axis]-bone_origin[axis];}
    }
    bone_frame[12..15].copy_from_slice(&bone_origin);bone_frame[15]=1.;
    assert!(bone_frame.iter().zip(hardpoint_frame).all(|(a,b)|(a-b).abs()<1e-7),
        "104319 HP29 equals Bone8C before the authored 0.2m forward offset");
    let offset = case["forward_offset"].as_f64().unwrap();
    let mut expected_model_frame = hardpoint_frame;
    for axis in 0..3 {expected_model_frame[12+axis]+=offset*hardpoint_frame[8+axis];}
    let model:Json=serde_json::from_slice(&std::fs::read(
        std::env::var_os("ORPHEUS_BARRIER_MODEL").unwrap()).unwrap()).unwrap();
    assert_eq!(model["build"],104319);assert_eq!(model["model"],"000000000A3C.00C");
    assert_eq!(model["parent_bone"],bone as u32);
    let triangles:Vec<[f64;9]>=serde_json::from_value(model["triangles"].clone()).unwrap();
    assert_eq!(triangles.len(),192);
    let vertices:Vec<[f64;3]>=triangles.iter().flat_map(|triangle|
        [[triangle[0],triangle[1],triangle[2]],[triangle[3],triangle[4],triangle[5]],
         [triangle[6],triangle[7],triangle[8]]]).collect();
    let identity=[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.];
    // Receiver-side column-major affine composition, independent of the server
    // attachment implementation. A parentless mover remains world-space.
    let apply=|matrix:[f64;16],point:[f64;3]|std::array::from_fn::<_,3,_>(|axis|
        matrix[12+axis]+(0..3).map(|column|matrix[column*4+axis]*point[column]).sum::<f64>());
    let rotate=|quaternion:[f32;4],point:[f64;3]| {
        let [x,y,z,w]=quaternion.map(f64::from);
        let norm=x*x+y*y+z*z+w*w;
        assert!((norm-1.).abs()<1e-5,"received model quaternion must be normalized");
        let cross=|a:[f64;3],b:[f64;3]|[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
        let twice=cross([x,y,z],point).map(|v|2.*v);let second=cross([x,y,z],twice);
        std::array::from_fn::<_,3,_>(|axis|point[axis]+w*twice[axis]+second[axis])
    };
    let schemas=crate::jam_codec::Schemas::load(
        std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap())
            .join("data/game_schemas_174.json")).unwrap();
    let definition=crate::script_graph::asset_guid(&case["definition"]).unwrap();
    let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
    let card=PlayerCard::default();
    let viewers=[0_u8,1].map(|i|PlayerAppearance {
        entity:crate::game_service::player_entity(usize::from(i)),slot:i as i8,team:0,card:&card
    });
    let (mut peers,ids,mut tick)=select_practice_peers(&mut scene,&viewers,[hero,crate::game_heroes::SOLDIER]);
    let mut received=[BTreeSet::new(),BTreeSet::new()];
    let mut receipts=Vec::new();let mut failures=Vec::new();
    for step in 0..=270 {
        tick+=1;
        let hold=(85..155).contains(&step)||(200..240).contains(&step);
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        for (i,(world,_)) in peers.iter_mut().enumerate() {
            world.queue_commands(tick,&[Command {frame:tick,yaw:if step<190 {0} else {0x8000},
                buttons:if i==0&&hold {SECONDARY} else {0},..Default::default()}]);
            world.advance_input(&mut scene,&viewers[i],RETAIL_QUANTA,16).unwrap();
            assert!(world.owner_script_fault.is_none());
        }
        let (room,query)=scene.bot_simulation();
        room.finish_tick(&query,tick,TICK_PERIOD*tick).unwrap();
        let retired=room.take_retired_enemies();let spawned=room.take_created();
        let body_pose=room.player_body(ids[0]).unwrap().mover.pose();
        let (s,c)=(f64::from(body_pose.yaw)*std::f64::consts::TAU/65536.).sin_cos();
        let root_frame=[c,0.,-s,0.,0.,1.,0.,0.,s,0.,c,0.,
            body_pose.position[0],body_pose.position[1],body_pose.position[2],1.];
        for (peer,(world,egress)) in peers.iter_mut().enumerate() {
            for &wire in &retired {world.retire_enemy(wire);}
            for update in &spawned {world.create_bot(update.clone());}
            world.present(&scene,tick).unwrap();world.present_scene_scripts(&scene,tick).unwrap();
            let (payload,sent)=transmit(world,Some(scene.simulation_mut()),egress,tick,tick-FIRST_TICK);
            transport_outcome(world,egress,sent.sequence,true);
            for record in crate::game_service::tests::harness::world_records(&schemas,
                &crate::game_link::Packet {payload,..Default::default()}) {
                if record.definition!=Some(definition as u32) {continue;}
                let pose=record.create_movement.expect("attached shield needs its received initial mover");
                let quaternion=record.create_rotation.expect("attached model quaternion");
                let create_origin=record.create_position.expect("attached model position").map(f64::from);
                let correct_parent=pose.parent==Some((ids[0].entity,bone as u32));
                let received_parent=if pose.parent.is_some_and(|(entity,_)|entity==ids[0].entity) {
                    if pose.parent.unwrap().1==bone as u32 {bone_frame} else {identity}
                } else {identity};
                let received_root=if pose.parent.is_some() {root_frame} else {identity};
                let mut vertex_error=0_f64;let mut origin_error=0_f64;
                for (index,vertex) in std::iter::once([0.;3]).chain(vertices.iter().copied()).enumerate() {
                    let rotated=rotate(quaternion,vertex);
                    let local=std::array::from_fn(|axis|pose.position[axis]+rotated[axis]);
                    let actual=apply(received_root,apply(received_parent,local));
                    let expected=apply(root_frame,apply(expected_model_frame,vertex));
                    let error=(0..3).map(|axis|(actual[axis]-expected[axis]).powi(2)).sum::<f64>().sqrt();
                    if index==0 {origin_error=error;} else {vertex_error=vertex_error.max(error);}
                }
                let same_create_origin=create_origin.iter().zip(pose.position)
                    .all(|(a,b)|(a-b).abs()<0.002);
                let local_orientation=(pose.yaw,pose.pitch,pose.body_pitch)==(0,0,0)
                    &&quaternion==[0.,0.,0.,1.];
                let correct=correct_parent&&same_create_origin&&local_orientation&&vertex_error<0.003;
                if !correct {failures.push(format!("peer{peer} frame{step} entity{:08X}: parent={:?}, origin_error={origin_error:.6}m, mesh_error={vertex_error:.6}m",
                    record.entity,pose.parent));}
                receipts.push(json!({"step":step,"peer":peer,"entity":record.entity,
                    "packet_frame":record.packet_frame,"body_position":body_pose.position,"body_yaw":body_pose.yaw,
                    "received_parent":pose.parent,"received_position":pose.position,
                    "received_create_position":create_origin,"received_quaternion":quaternion,
                    "received_angles":[pose.yaw,pose.pitch,pose.body_pitch],"expected_parent":[ids[0].entity,bone as u32],
                    "origin_error":origin_error,"max_mesh_vertex_error":vertex_error,"mesh_vertices":vertices.len(),
                    "passes":correct}));
                received[peer].insert(record.entity);
            }
        }
    }
    let directory=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").map(std::path::PathBuf::from)
        .unwrap_or_else(||std::path::PathBuf::from("target/reinhardt-bone-frame"));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("reinhardt-bone8c-native-receipts.json"),serde_json::to_vec_pretty(&json!({
        "build":104319,"coordinates":"Y-up; column-major affine; metres; XYZ/W quaternion",
        "source":{"graph":case["graph"],"node":case["pet_node"],"bone":bone,"hardpoint":hardpoint},
        "bone_reference_frame":bone_frame,"authored_hardpoint_frame":hardpoint_frame,
        "expected_model_frame":expected_model_frame,"receipts":receipts,"failures":failures,
        "acceptance":"headless native receiver geometry; original-client rendering remains unverified"
    })).unwrap()).unwrap();
    assert_eq!(received[0].len(),2,"owner must receive both authored cast lifetimes");
    assert_eq!(received[1],received[0],"observer must receive the same two lifetimes");
    assert!(failures.is_empty(),"native attachment receiver contract failed:\n{}",failures.join("\n"));
}

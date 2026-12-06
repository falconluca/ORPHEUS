//! Two-peer native context capture. Receiving a valid context is not rendered acceptance.
use super::*;
use crate::{game_clock::TICK_PERIOD, script_wire::Value as V};
use crate::script_snapshot_wire::ProjectedSnapshot;
use std::{collections::BTreeSet, io::Write};
fn typed(value: &V) -> Json {
    match value {
        V::Null => json!({"type":"null"}),
        V::Bool(value) => json!({"type":"bool","value":value}),
        V::Integer(value) => json!({"type":"int","value":value}),
        // Native script numbers and vectors are stored in float32.
        V::Float(value) => {
            let value=f64::from(*value as f32);
            json!({"type":"float","value":if value.is_finite(){json!(value)}else{json!(value.to_string())}})
        }
        V::Asset(value) => json!({"type":"asset","value":value}),
        V::Entity(value) => json!({"type":"entity","value":value}),
        V::Vector(value) => json!({"type":"vector","value":value.map(|v|f64::from(v as f32))}),
        V::String(value) => json!({"type":"string","value":value}),
        V::Handle{kind,instance,state,extra} => json!({"type":"handle",
            "kind":kind,"instance":instance,"state":state,"extra":extra}),
        V::Array(values) => json!({"type":"array","value":values.iter().map(typed).collect::<Vec<_>>()}),
        V::Map(values) => json!({"type":"map","value":values.iter().map(|(k,v)|
            json!([typed(k),typed(v)])).collect::<Vec<_>>()}),
        V::IdentifierMap(_) => json!({"type":"private_identifier_map"}),
    }
}


fn projected(frame:u32,last:u32,peer:usize,snapshot:&ProjectedSnapshot)->Json {
    let mut vars=Vec::new();
    let mut append=|instance:u16,bag:&crate::script_snapshot_wire::ProjectedVariables| {
        let keys:BTreeSet<_>=bag.values.keys().chain(bag.bindings.keys()).copied().collect();
        for key in keys {
            let links=bag.bindings.get(&key).map(Vec::as_slice).unwrap_or(&[]).iter().map(|link|
                json!({"instance":link.instance,"state":link.state,"slot":link.slot,
                    "priority":link.priority,"above":link.above,"dynamic":false,"frame_cached":false})).collect::<Vec<_>>();
            vars.push(json!({"instance":instance,"variable":key,
                "value":typed(bag.values.get(&key).unwrap_or(&V::Null)),"bindings":links}));
        }
    };
    append(0,&snapshot.variables);
    let instances=snapshot.instances.iter().map(|(&id,instance)| {
        append(id,&instance.variables);
        json!({"id":id,"graph":instance.graph,"start_ms":instance.start_ms,"parent":instance.parent,
            "states":instance.states.iter().map(|(&raw,state)|json!({
                "raw":raw,"active":state.active,
                "payload":state.payload.iter().map(|(key,value)|(key,typed(value))).collect::<std::collections::BTreeMap<_,_>>()
            })).collect::<Vec<_>>()})
    }).collect::<Vec<_>>();
    json!({"frame":frame,"last":last,"peer":peer,"entity":snapshot.entity,
        "instances":instances,"variables":vars})
}

fn source(snapshot:&crate::script_init::Snapshot)->Json {
    json!({"entity":snapshot.entity,"now_ms":snapshot.now_ms,
        "variables":snapshot.effective_entity_variables().iter().map(|(key,value)|
            (key.to_string(),typed(value))).collect::<std::collections::BTreeMap<_,_>>(),
        "instances":snapshot.instances.iter().map(|(&id,instance)|
            json!({"id":id,"graph":instance.graph,"start_ms":instance.started_at_ms(),
                "parent":instance.parent,"variables":instance.variables.iter().map(|(key,value)|
                    (key.to_string(),typed(value))).collect::<std::collections::BTreeMap<_,_>>(),
                "states":instance.states.iter().map(|(&raw,state)|json!({
                    "raw":raw,"active":state.active,"activation":state.activation,
                    "start_ms":state.start_ms,"kind":format!("{:?}",state.kind)
                })).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "diagnostics":snapshot.diagnostics.iter().map(|d|format!("{d:?}")).collect::<Vec<_>>()})
}


fn capture_startup(peers:&mut [(WorldDelivery,GameEgress<Arc<Record>>);2],
    scene:&mut PreparedScene,viewers:&[PlayerAppearance<'_>;2],heroes:[u64;2],
    schemas:&crate::jam_codec::Schemas,receipts:&mut Vec<Json>)->([BodyId;2],u32) {
    let roster=crate::game_instance::TeamMemberCounts::from_teams(scene.map().free_for_all,
        viewers.each_ref().map(|v|v.team));
    scene.simulation_mut().set_team_member_counts(roster);
    let mut tick=FIRST_TICK;
    let ids=std::array::from_fn(|peer| {
        let (world,egress)=&mut peers[peer];
        world.start(scene,&viewers[peer],tick).unwrap();
        fn deliver(world:&mut WorldDelivery,scene:&mut PreparedScene,egress:&mut GameEgress<Arc<Record>>,
            tick:&mut u32,peer:usize,schemas:&crate::jam_codec::Schemas,receipts:&mut Vec<Json>,
            ready:fn(&WorldDelivery)->bool) {
            for _ in 0..32 {
                world.present(scene,*tick).unwrap();
                if ready(world) {return;}
                let (payload,sent)=transmit(world,Some(scene.simulation_mut()),egress,*tick,*tick-FIRST_TICK);
                for record in crate::game_service::tests::harness::world_records(schemas,
                    &crate::game_link::Packet{payload,..Default::default()}) {
                    if let Some(chunk)=record.script {
                        receipts.push(json!({"frame":Json::Null,"room_frame":*tick,"peer":peer,
                            "entity":record.entity,"startup":true,
                            "script":{"first":chunk.first,"span":chunk.span,"width":chunk.width,
                                "data":chunk.data,"wire_width":chunk.wire_width,"wire":chunk.wire}}));
                    }
                }
                let receipt=egress.acknowledge(sent.sequence+1,1);
                world.acknowledge(receipt,Duration::ZERO);*tick+=1;
            }
            assert!(ready(world),"startup receipt did not converge");
        }
        deliver(world,scene,egress,&mut tick,peer,schemas,receipts,controller_acked);
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        world.queue_game_message(scene.heroes(),tick,tick*TICK_PERIOD,pick_hero(viewers[peer].entity,heroes[peer]));
        world.advance_input(scene,&viewers[peer],RETAIL_QUANTA,16).unwrap();
        deliver(world,scene,egress,&mut tick,peer,schemas,receipts,possession_acked);
        world.active_body_id().unwrap()
    });
    (ids,tick)
}

#[test]
#[ignore="requires prepared104319 Practice Range; capture does not establish rendered visibility"]
fn prepared_reinhardt_barrier_full_native_context() {
    let contract:Json=serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/reinhardt-native-visual-context-v1.json")).unwrap();
    let root=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let graphs=GraphStore::load(root.join("data/game_graphs_174.json.gz")).unwrap();
    let schemas=crate::jam_codec::Schemas::load(root.join("data/game_schemas_174.json")).unwrap();
    let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
    let hero=assets.heroes().find_hero("Reinhardt").unwrap().guid;
    let card=PlayerCard::default();
    let viewers=[0_u8,1].map(|i|PlayerAppearance {
        entity:crate::game_service::player_entity(usize::from(i)),
        slot:i as i8,team:0,card:&card
    });
    let mut peers=viewers.each_ref().map(|viewer|(WorldDelivery::new(viewer.entity),GameEgress::default()));
    let mut receipts=Vec::new();let mut samples=Vec::new();
    let (ids,mut tick)=capture_startup(&mut peers,&mut scene,&viewers,[hero,crate::game_heroes::SOLDIER],&schemas,&mut receipts);
    let mut pets=BTreeSet::new();
    let mut records=Vec::new();let mut sources=Vec::new();
    let end=contract["end_frame"].as_u64().unwrap() as u32;
    for elapsed in 0..=end {
        tick+=1;
        let held=contract["holds"].as_array().unwrap().iter().any(|pair|
            (pair[0].as_u64().unwrap()..pair[1].as_u64().unwrap()).contains(&u64::from(elapsed)));
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        for (i,(world,_)) in peers.iter_mut().enumerate() {
            world.queue_commands(tick,&[Command {frame:tick,
                yaw:if elapsed<190 {0}else{0x8000},
                buttons:if i==0&&held {SECONDARY}else{0},..Default::default()}]);
            world.advance_input(&mut scene,&viewers[i],RETAIL_QUANTA,16).unwrap();
            assert!(world.owner_script_fault.is_none());
            scene.simulation_mut().player_body_mut(ids[i]).unwrap().sample_observer_clock(tick);
        }
        let (room,queries)=scene.bot_simulation();
        room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
        for update in room.initial_creates().unwrap() {
            if matches!(update.operation,Some(Operation::Create(ref create)) if create.definition as u32==0x11a) {
                pets.insert(update.entity);
            }
        }
        let caster=room.player_body(ids[0]).unwrap();
        sources.push(json!({"frame":elapsed,"room_frame":tick,"held":held,
            "body_position":caster.mover.pose().position,"body_yaw":caster.mover.pose().yaw,
            "body":caster.runtime.as_ref().unwrap().snapshot().map(source),
            "pets":pets.iter().filter_map(|&entity|
                room.pet_script_snapshot_for_test(entity).map(|s|json!({"entity":entity,"snapshot":source(s)})))
                .collect::<Vec<_>>()}));
        let retired=room.take_retired_enemies();let created=room.take_created();
        for (peer,(world,egress)) in peers.iter_mut().enumerate() {
            for &wire in &retired {world.retire_enemy(wire);}
            for update in &created {world.create_bot(update.clone());}
            world.present(&scene,tick).unwrap();world.present_scene_scripts(&scene,tick).unwrap();
            // Include the production movement list; the old geometry helper omitted it.
            let movement=world.movement(&scene,tick).unwrap();
            let mut payload=Vec::new();
            let sent=world.send_frame(tick,movement,false,Some(scene.simulation_mut()),egress,|bytes|{
                payload=bytes;Ok::<_,()>(tick-FIRST_TICK)
            }).unwrap();
            transport_outcome(world,egress,sent.sequence,true);
            for record in crate::game_service::tests::harness::world_records(&schemas,
                &crate::game_link::Packet{payload,..Default::default()}) {
                if record.entity!=ids[0].entity && !pets.contains(&record.entity) {continue;}
                if let Some(chunk)=record.script {
                    receipts.push(json!({"frame":elapsed,"room_frame":tick,"peer":peer,"entity":record.entity,
                        "script":{"first":chunk.first,"span":chunk.span,"width":chunk.width,
                            "data":chunk.data,"wire_width":chunk.wire_width,"wire":chunk.wire}}));
                }
                let mover=record.movement_pose.or(record.create_movement);
                records.push(json!({"frame":elapsed,"room_frame":tick,"peer":peer,
                    "entity":record.entity,"packet_frame":record.packet_frame,"operation":record.operation,
                    "definition":record.definition,"position":record.create_position,
                    "rotation":record.create_rotation,"scale":record.create_scale,
                    "pet_owner":record.pet_owner,"filter":record.create_filter,"health":record.total_health,
                    "movement":mover.map(|pose|json!({"position":pose.position,"yaw":pose.yaw,
                        "pitch":pose.pitch,"body_pitch":pose.body_pitch,"velocity":pose.velocity,
                        "parent":pose.parent}))}));
            }
            if peer==0 {
                if let Some((last,snapshot))=world.acknowledged_owner_script_chunk() {
                    samples.push(projected(elapsed,last,peer,snapshot));
                }
            } else if let Some((last,snapshot))=world.acknowledged_scene_script_chunk(ids[0].entity) {
                samples.push(projected(elapsed,last,peer,snapshot));
            }
            for &entity in &pets {
                if let Some((last,snapshot))=world.acknowledged_scene_script_chunk(entity) {
                    samples.push(projected(elapsed,last,peer,snapshot));
                }
            }
        }
    }
    receipts.retain(|receipt|receipt["entity"]==ids[0].entity||
        receipt["entity"].as_u64().is_some_and(|entity|pets.contains(&(entity as u32))));
    let report=json!({"target_build":104319,"capture_only":true,
        "acceptance":"native context and lifecycle; original first-person visibility unresolved",
        "controller":viewers[0].entity,"body":ids[0].entity,"peers":[viewers[0].entity,viewers[1].entity],
        "pets":pets,"receipts":receipts,"samples":samples,"records":records,"sources":sources});
    let directory=std::path::PathBuf::from(std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").unwrap());
    std::fs::create_dir_all(&directory).unwrap();
    let path=directory.join("Reinhardt-full-native-context.json");let tmp=path.with_extension("json.tmp");
    {let mut file=std::fs::File::create(&tmp).unwrap();
        file.write_all(&serde_json::to_vec_pretty(&report).unwrap()).unwrap();file.sync_all().unwrap();}
    std::fs::rename(tmp,&path).unwrap();
    std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap().sync_all().unwrap();
    assert_eq!(pets.len(),contract["expected_lifetimes"].as_u64().unwrap() as usize);
    for peer in [0,1] {for &entity in &pets {
        assert!(samples.iter().any(|s|s["peer"]==peer&&s["entity"]==entity),
            "missing full native context: peer{peer}, entity{entity:08X}");
    }}
    // Verify the pinned authored hiding gate, not a reconstructed rendered image.
    let graph=graphs.graph(0x96).unwrap();
    assert_eq!(graph.node(25).unwrap().fields["m_timeout"]["m_value"],0.0875);
    assert_eq!(graph.node(24).unwrap().class,"STU_33A46033");
}

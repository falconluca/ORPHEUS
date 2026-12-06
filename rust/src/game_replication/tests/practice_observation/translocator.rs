use super::*;
use crate::{game_clock::TICK_PERIOD,game_combat::ShotContext,static_ray::norm};

#[test]
#[ignore="requires the 104319 Translocator graphs and Practice Range"]
fn prepared_translocator_bounces_settles_and_teleports_on_the_second_press() {
    let case:Json=serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/practice-translocator-v1.json")).unwrap();
    let assets=SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let report=translocator_recall_case(&assets,&case,"stock_table");
    assert!(report["checks"].as_object().unwrap().values().all(|value|value==true),"{report:#}");
}

#[test]
#[ignore="requires authored104319 Sombra and Practice Range collision"]
fn prepared_translocator_recall_repeats_across_surfaces_and_input_delivery() {
    let matrix:Json=serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/practice-translocator-recall-matrix-v1.json")).unwrap();
    let base:Json=serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/practice-translocator-v1.json")).unwrap();
    let root=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let mut reports=Vec::new();
    for item in matrix["cases"].as_array().unwrap() {
        let mut case=base.clone();
        for (key,value) in item["input"].as_object().unwrap() {
            case["input"][key]=value.clone();
        }
        reports.push(translocator_recall_case(&assets,&case,item["name"].as_str().unwrap()));
    }
    let report_dir=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").map(std::path::PathBuf::from)
        .unwrap_or_else(||root.parent().unwrap().to_path_buf());
    std::fs::create_dir_all(&report_dir).unwrap();
    let destination=report_dir.join("translocator-recall-matrix.json");
    let temporary=destination.with_extension("json.tmp");
    {
        use std::io::Write;
        let mut file=std::fs::File::create(&temporary).unwrap();
        file.write_all(&serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
        file.sync_all().unwrap();
    }
    std::fs::rename(&temporary,&destination).unwrap();
    std::fs::OpenOptions::new().read(true).write(true).open(&destination).unwrap().sync_all().unwrap();
    assert!(reports.iter().all(|row|row["checks"].as_object().unwrap().values().all(|value|value==true)),
        "Sombra recall regression: see {}",destination.display());
}

fn translocator_recall_case(assets:&SceneAssets,case:&Json,name:&str)->Json {
    let runtime=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let schemas=crate::jam_codec::Schemas::load(runtime.join("data/game_schemas_174.json")).unwrap();
    let input=&case["input"];
    let throw=input["throw_frame"].as_u64().unwrap() as u32;
    let teleport=input["teleport_frame"].as_u64().unwrap() as u32;
    let definition=crate::accounts::parse_guid(input["projectile_definition"].as_str().unwrap()).unwrap();
    let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
    let hero=scene.heroes().find_hero("Sombra").unwrap().guid;
    let card=PlayerCard::default();
    let viewer=PlayerAppearance{entity:OWNER,slot:0,team:0,card:&card};
    let mut egress=GameEgress::default();
    let (mut world,id,mut tick)=select_practice_hero(&mut scene,&viewer,hero,&mut egress);
    let capture=input["capture_range"].as_array().map(|range| {
        let first=range[0].as_u64().unwrap() as u32;
        let path=std::env::var_os("ORPHEUS_INPUT_CAPTURE_FILE").expect("private capture file");
        let bytes=std::fs::read(path).unwrap();
        let mut data=bytes.strip_prefix(b"OWINPUT1\n").expect("OWINPUT1 capture");
        let mut commands=std::collections::BTreeMap::new();
        while let Some((header,rest))=data.split_at_checked(20) {
            let word=|at|u32::from_le_bytes(header[at..at+4].try_into().unwrap()) as usize;
            let Some((payload,next))=rest.split_at_checked(word(16)) else {break};
            let mut reader=crate::bits::BitReader::with_range(payload,word(8),word(12)).unwrap();
            for command in crate::commands::read_commands(&mut reader).unwrap() {
                commands.entry(command.frame).or_insert(command);
            }
            data=next;
        }
        (first,commands)
    });
    let pitch=input["pitch"].as_i64().unwrap_or(0) as i32;
    let floor=input["surface"]=="floor";
    let (origin,yaw)=if floor {
        let origins:Vec<_>=scene.simulation().bodies().unwrap().map(|body|body.position).collect();
        let (_,queries)=scene.bot_simulation();
        origins.iter().find_map(|&point|(0..32).find_map(|index|{
            let yaw=index*2048;
            let dir=crate::game_hitscan::direction_for_angles(yaw,0);
            let clear=[-0.5,0.,0.5].into_iter().all(|side|queries.combat_wall(
                [point[0]+dir[2]*side,point[1]+1.,point[2]-dir[0]*side],dir,24.).unwrap().is_none());
            let grounded=(0..=24).all(|step|{
                let p=crate::static_ray::along(point,dir,step as f64);
                queries.combat_wall([p[0],p[1]+0.75,p[2]],[0.,-1.,0.],1.1).unwrap()
                    .is_some_and(|hit|hit.normal[1]>0.9&&(hit.distance-0.75).abs()<0.15)
            });
            (clear&&grounded).then_some((point,yaw))
        })).expect("a flat24m lane for the recall control")
    } else {
        let origin=scene.simulation().player_body(id).unwrap().mover.pose().position;
        let eye=[origin[0],origin[1]+1.6,origin[2]];
        let yaw=(0..16).find_map(|i| {
            let yaw=i*4096;
            let direction=crate::game_hitscan::direction_for_angles(yaw,pitch);
            let wall=scene.bot_simulation().1.combat_wall(eye,direction,12.).unwrap()?;
            (wall.distance>2.).then_some(yaw)
        }).expect("a wall near the stock spawn");
        (origin,yaw)
    };
    let template=scene.simulation().player_body(id).unwrap().body_template;
    if floor {
        let mover=scene.player_spawn_mover_at(template,0,origin,yaw).unwrap();
        scene.simulation_mut().player_body_mut(id).unwrap().mover=mover;
    }
    let bots:Vec<_>=scene.simulation().bodies().unwrap().map(|body|body.entity).collect();
    for (index,wire) in bots.into_iter().enumerate() {
        scene.simulation_mut().body_mut(wire).unwrap().position=
            [origin[0]+1000.+index as f64*4.,origin[1],origin[2]+1000.];
    }
    let eye=[origin[0],origin[1]+1.6,origin[2]];
    let direction=crate::game_hitscan::direction_for_angles(yaw,pitch);
    let wall=scene.bot_simulation().1.combat_wall(eye,direction,24.).unwrap()
        .filter(|hit|hit.normal[1].abs()<0.5 && capture.is_none()).map(|hit|hit.distance);
    let mut poses=Vec::new();
    let mut corrections=Vec::new();
    let mut lost=false;
    let lag=input["command_lag_frames"].as_u64().unwrap_or(0) as u32;
    let throw_frames:Vec<u32>=std::iter::once(throw).chain(input["extra_throw_frames"].as_array()
        .into_iter().flatten().map(|value|value.as_u64().unwrap() as u32)).collect();
    let recall_frames:Vec<u32>=std::iter::once(teleport).chain(input["extra_recall_frames"].as_array()
        .into_iter().flatten().map(|value|value.as_u64().unwrap() as u32)).collect();
    let mut cycles=Vec::new();
    let mut snap_cycles=Vec::new();
    let mut cycle_starts=std::collections::BTreeMap::new();
    let early:Vec<u32>=input["extra_press_frames"].as_array().map(|items|items.iter()
        .map(|value|value.as_u64().unwrap() as u32).collect()).unwrap_or_default();
    let hold=input["hold_recall_frames"].as_u64().unwrap_or(1) as u32;
    let mut projectile=None;
    let mut actors=std::collections::BTreeSet::new();
    let mut delivered_creates=std::collections::BTreeSet::new();
    let mut delivered_positions=std::collections::BTreeSet::new();
    let mut delivered_launches=std::collections::BTreeSet::new();
    let mut native_recall_evidence=Vec::new();
    let mut reference_seen=false;
    let mut owner_seen=false;
    let mut raw_owners=std::collections::BTreeSet::new();
    let mut creator_seen=false;
    let mut samples=Vec::new();
    let mut beacon_before=None;
    let mut before=None;
    let mut after=None;
    let mut maximum_forward=0.0_f64;
    let mut shots=0;
    for step in 0..=input["end_frame"].as_u64().unwrap() as u32 {
        if input["relocate_before_recall"]==true && step==teleport-50 {
            let horizontal=crate::game_hitscan::direction_for_angles(yaw,0);
            let point=crate::static_ray::along(origin,horizontal,18.);
            let mover=scene.player_spawn_mover_at(template,0,point,yaw).unwrap();
            scene.simulation_mut().player_body_mut(id).unwrap().mover=mover;
        }
        tick+=1;
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        if step==teleport-1 {
            before=Some(scene.simulation().player_body(id).unwrap().mover.pose().position);
        }
        if recall_frames.iter().any(|frame|step+1==*frame) {
            let position=scene.simulation().player_body(id).unwrap().mover.pose().position;
            cycle_starts.insert(step+1,(position,samples.last().map(|(_,point)|*point),projectile));
        }
        let mut command=Command{frame:tick.saturating_sub(lag),yaw,pitch,
            forward:if input["moving_recall"]==true && (teleport-10..=teleport+2).contains(&step) {127}else{0},
            buttons:if throw_frames.contains(&step) || recall_frames.iter().any(|frame|(*frame..*frame+hold).contains(&step)) || early.contains(&step) {16}
                else if step>teleport+35 {FIRE} else {0},..Default::default()};
        if let Some((first,commands))=&capture {
            let recorded=commands.get(&(first+step)).unwrap_or_else(||panic!("missing recorded frame{}",first+step));
            command=Command{frame:command.frame,..*recorded};
        }
        world.queue_commands(tick,&[command]);
        world.advance_input(&mut scene,&viewer,RETAIL_QUANTA,16).unwrap();
        shots+=world.take_hitscan(scene.simulation_mut()).len();
        if let Some((owner,launches))=world.take_projectile_launches(scene.simulation_mut()) {
            let (room,queries)=scene.bot_simulation();
            let (outcomes,hits)=room.advance_projectiles(&queries,1,owner,launches,
                ShotContext{team:0,quanta:RETAIL_QUANTA,tick,now:tick*TICK_PERIOD},
                |wire|world.actor_contact_ready(wire)).unwrap();
            room.deliver_coalesced_hits(viewer.entity,&hits);
            // Production retains native aliases while their script actor lives.
            world.retain_scripted_projectiles(room,tick);
            world.finish_projectiles(owner,tick,outcomes).unwrap();
        }
        let (room,queries)=scene.bot_simulation();
        room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
        for retired in room.take_retired_enemies() {world.retire_enemy(retired);}
        for create in room.take_created() {world.create_bot(create);}
        // Native script actors intentionally have no standalone Create. The
        // authored volley output identifies the authoritative actor instead.
        let snapshot=room.player_body(id).unwrap().runtime.as_ref().unwrap().snapshot().unwrap();
        for (instance,branch) in snapshot.instances.iter().filter(|(_,branch)|branch.graph==0xc19) {
            let value=snapshot.resolved_bindings.get(&(*instance,5875)).or_else(||branch.variables.get(&5875));
            if let Some(crate::script_wire::Value::Entity(wire))=value {
                if crate::script_expr::valid_entity(*wire) {
                    projectile=Some(*wire);
                    actors.insert(*wire);
                }
            }
        }
        if let Some(wire)=projectile {
            let frame=room.capture_spatial_frame(tick).unwrap().unwrap();
            if let Some(raw_owner)=frame.actor_owner(wire) {
                raw_owners.insert(raw_owner);
                owner_seen|=crate::script_expr::valid_entity(raw_owner);
            }
            creator_seen|=frame.actor_creator(wire)==Some(id.entity);
            if let Some((position,_))=frame.actor_pose(wire) {
                let forward=(0..3).map(|axis|(position[axis]-eye[axis])*direction[axis]).sum::<f64>();
                maximum_forward=maximum_forward.max(forward);
                samples.push((step,position));
                if step==teleport-1 {beacon_before=Some(position);}
            }
            if recall_frames.iter().any(|press|step+1==*press) {
                let binding=room.projectile_script_binding(wire);
                let aliases=binding.map(|(owner,token,_)|world.projectile_script_aliases(wire,owner,token))
                    .unwrap_or_default();
                let script_ack=aliases.iter().any(|alias|world.scene_views.get(alias)
                    .and_then(|stream|stream.base()).is_some_and(|(_,snapshot)|snapshot.has_graph(0xc1a)));
                let created=aliases.iter().any(|alias|delivered_creates.contains(alias));
                let positioned=aliases.iter().any(|alias|delivered_positions.contains(alias));
                let owner_output=world.acknowledged_owner_script().and_then(|snapshot|
                    snapshot.instances.values().find(|instance|instance.graph==0xc19))
                    .and_then(|instance|instance.variables.values.get(&5875)).cloned();
                let owner_reference_is_alias=matches!(&owner_output,
                    Some(crate::script_wire::Value::Entity(entity)) if aliases.contains(entity));
                let evidence=json!({"step":step,"tick":tick,"actor":wire,"pose":frame.actor_pose(wire),
                    "native_binding":binding.map(|(owner,_,position)|(owner,position)),"aliases":aliases,
                    "script_ack":script_ack,"create_received":created,"position_received":positioned,
                    "owner_output5875":format!("{owner_output:?}"),
                    "owner_reference_is_native_alias":owner_reference_is_alias,
                    "server_launch_received":aliases.iter().any(|alias|delivered_launches.contains(alias))});
                eprintln!("SOMBRA_NATIVE_RECALL {evidence}");
                assert!(frame.actor_pose(wire).is_some()&&binding.is_some(),
                    "authoritative beacon missing before recall: {evidence}");
                assert!(script_ack&&created&&positioned,
                    "native beacon alias was not delivered before recall: {evidence}");
                assert!(owner_reference_is_alias,
                    "owner5875 references an entity outside the confirmed native aliases: {evidence}");
                native_recall_evidence.push(evidence);
            }
        }
        if let Some(wire)=projectile {
            let snapshot=room.player_body(id).unwrap().runtime.as_ref().unwrap().snapshot().unwrap();
            for (instance,branch) in snapshot.instances.iter().filter(|(_,branch)|branch.graph==0xc19) {
                let value=snapshot.resolved_bindings.get(&(*instance,5875)).or_else(||branch.variables.get(&5875));
                reference_seen|=(throw..teleport).contains(&step)
                    && value==Some(&crate::script_wire::Value::Entity(wire));
            }
        }
        let owner_pose=room.player_body(id).unwrap().mover.pose();
        if step>=teleport-5 && step<=teleport+35 {
            poses.push(json!({"step":step,"tick":tick,"position":owner_pose.position,
                "velocity":owner_pose.velocity,"correction":room.player_body(id).unwrap().mover.needs_owner_correction_at(tick)}));
        }
        if step==teleport+25 {after=Some(owner_pose.position);}
        for &frame in &recall_frames {
            if step==frame+1 {
                let (before,beacon,actor)=cycle_starts[&frame];
                let error=beacon.map(|point|(owner_pose.position[0]-point[0]).hypot(owner_pose.position[2]-point[2]));
                let moved=norm(std::array::from_fn(|axis|owner_pose.position[axis]-before[axis]));
                snap_cycles.push(json!({"press":frame,"before":before,"beacon":beacon,"actor":actor,
                    "after":owner_pose.position,"moved":moved,"planar_error":error}));
            }
            if step==frame+25 {
                let (before,beacon,actor)=cycle_starts[&frame];
                let error=beacon.map(|point|(owner_pose.position[0]-point[0]).hypot(owner_pose.position[2]-point[2]));
                let moved=norm(std::array::from_fn(|axis|owner_pose.position[axis]-before[axis]));
                cycles.push(json!({"press":frame,"before":before,"beacon":beacon,"actor":actor,
                    "after":owner_pose.position,"moved":moved,"planar_error":error}));
            }
        }
        if step%60==0 || [throw,teleport,teleport+25].contains(&step) {
            let snapshot=room.player_body(id).unwrap().runtime.as_ref().unwrap().snapshot().unwrap();
            eprintln!("Translocator frame{step} beacon{projectile:?}/{:?} body{:?} vars{:?} diagnostics{:?}",
                samples.last(),room.player_body(id).unwrap().mover.pose().position,
                snapshot.instances.values().find(|branch|branch.graph==0xc19).map(|branch|&branch.variables),
                snapshot.diagnostics);
            if let Some(branch)=snapshot.instances.values().find(|branch|branch.graph==0xc19) {
                let graph=assets.graphs().graph(0xc19).unwrap();
                let active:Vec<_>=branch.states.iter().filter(|(_,state)|state.active)
                    .map(|(raw,state)|(graph.state(usize::from(*raw)).map(|n|n.pos),state.kind)).collect();
                eprintln!("Translocator active{active:?}");
                if let Some((_,position))=samples.last() {
                    let request=crate::script_init::CapsulePlacement{point:*position,height:2.,radius:0.55,vertical_offset:-1.1,allow_adjustment:true};
                    eprintln!("Translocator clearance {:?}",room.capture_spatial_frame(tick).unwrap().unwrap().capsule_placement(id.entity,request));
                }
            }
        }
        let reports=scene.simulation_mut().take_projectile_reports();
        world.observe_projectiles(&reports);
        world.present(&scene,tick).unwrap();
        world.present_scene_scripts(&scene,tick).unwrap();
        let (packet,sent)=transmit(&mut world,Some(scene.simulation_mut()),&mut egress,tick,tick-FIRST_TICK);
        let correction=sent.records.contains(&RecordSource::Movement(0));
        let arrived=!(input["lose_first_correction"]==true && !lost && step>teleport && correction);
        if !arrived {lost=true;}
        if arrived {
            for record in crate::game_service::tests::harness::world_records(&schemas,
                &crate::game_link::Packet{payload:packet.clone(),..Default::default()}) {
                if record.definition==Some(definition as u32) {delivered_creates.insert(record.entity);}
                if record.projectile_position.is_some() {delivered_positions.insert(record.entity);}
                if record.entity==id.entity {delivered_launches.extend(record.launched_projectiles);}
            }
        }
        if step>=teleport-5 && step<=teleport+35 {
            corrections.push(json!({"step":step,"sequence":sent.sequence,"ack":read_ack(&packet),
                "movement":correction,"arrived":arrived}));
        }
        transport_outcome(&mut world,&mut egress,sent.sequence,arrived);
        assert!(world.owner_script_fault.is_none(),"frame{step}: {:?}",world.owner_script_fault.as_ref().map(|f|&f.error));
    }
    let lower=input["settle_window"][0].as_u64().unwrap() as u32;
    let upper=input["settle_window"][1].as_u64().unwrap() as u32;
    let settled=samples.iter().filter(|(frame,_)|*frame>=lower && *frame<=upper)
        .map(|(_,point)|*point).collect::<Vec<_>>();
    assert!(settled.len()>25,"beacon did not remain alive until the second press");
    let drift=settled.iter().map(|point|norm(std::array::from_fn(|axis|point[axis]-settled[0][axis])))
        .fold(0.0_f64,f64::max);
    let before=before.unwrap();let after=after.unwrap();let beacon=beacon_before.expect("missing recall destination");
    let moved=norm(std::array::from_fn(|axis|after[axis]-before[axis]));
    let destination_error=(after[0]-beacon[0]).hypot(after[2]-beacon[2]);
    eprintln!("Translocator wall{wall:?}, maximum_forward{maximum_forward}, drift{drift}, before{before:?} beacon{beacon:?} after{after:?}, moved{moved}, destination_error{destination_error}, recovered shots{shots}");
    let checks=json!({
        "one_persistent_actor_per_throw":actors.len()==throw_frames.len(),
        "native_alias_delivery_before_each_recall":native_recall_evidence.len()==recall_frames.len(),
        "owner_reference_uses_native_alias":native_recall_evidence.iter().all(|row|row["owner_reference_is_native_alias"]==true),
        "no_standalone_beacon_create":actors.iter().all(|actor|!delivered_creates.contains(actor)),
        "repeated_recalls":snap_cycles.len()==recall_frames.len() && snap_cycles.iter().all(|row|
            row["planar_error"].as_f64().is_some_and(|error|error<1.0)
                && row["moved"].as_f64().is_some_and(|moved|moved>0.35)),
        "authored_output_identity":reference_seen,
        "owner_component_published":owner_seen,
        "creator_body_preserved":creator_seen,
        "solid_impact":wall.is_none_or(|wall|maximum_forward<=wall+0.35),
        "settled":input["require_settled"]==false || drift<case["expected"]["settled_drift_metres"].as_f64().unwrap(),
        "recall_moves_owner":moved>case["expected"]["minimum_teleport_distance_metres"].as_f64().unwrap(),
        "recall_reaches_beacon":capture.is_some() || destination_error<case["expected"]["teleport_destination_tolerance_metres"].as_f64().unwrap(),
        "recovers_weapon":shots>=case["expected"]["post_teleport_shots_min"].as_u64().unwrap() as usize,
        "packet_loss_exercised":input["lose_first_correction"]!=true || lost,
    });
    let row=json!({"case":name,"wall":wall,"maximum_forward":maximum_forward,
        "settled_drift":drift,"before":before,"beacon":beacon,"after":after,
        "raw_owners":raw_owners,"controller":viewer.entity,"creator_body":id.entity,
        "moved":moved,"planar_error":destination_error,"recovered_shots":shots,
        "native_recall_evidence":native_recall_evidence,
        "poses":poses,"corrections":corrections,"cycles":cycles,"snap_cycles":snap_cycles,"checks":checks});
    eprintln!("Sombra recall {name}: {}",row["checks"]);
    row
}

#[test]
#[ignore="requires the authored104319 Sombra passive, health components and Practice Range"]
fn prepared_sombra_uncast_passive_keeps_health_pools_and_team_reveal_separate() {
    let contract:Json=serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/practice-sombra-passive-v1.json")).unwrap();
    let root=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
    let sombra=scene.heroes().find_hero("Sombra").unwrap().guid;
    let card=PlayerCard::default();
    let viewers=std::array::from_fn::<_,3,_>(|index|PlayerAppearance {
        entity:crate::game_service::player_entity(index),slot:if index==2 {1}else{0},
        team:if index==1 {1}else{0},card:&card,
    });
    let (mut peers,ids,mut tick)=select_practice_peers(&mut scene,&viewers,
        [sombra,crate::game_heroes::SOLDIER,crate::game_heroes::SOLDIER]);
    let source=scene.simulation().player_body(ids[0]).unwrap().mover.pose().position;
    let positions:Vec<_>=scene.simulation().bodies().unwrap()
        .filter(|bot|bot.spawn.team==1 && bot.spawn.route.is_empty()).map(|bot|bot.position).collect();
    let target=positions.into_iter().find(|position|{
        let eye=[source[0],source[1]+1.5,source[2]];
        let aim=[position[0],position[1]+1.5,position[2]];
        let delta=std::array::from_fn(|axis|aim[axis]-eye[axis]);
        let distance=norm(delta);
        scene.bot_simulation().1.combat_wall(eye,delta.map(|n|n/distance),distance-0.5)
            .unwrap().is_some()
    }).expect("an occluded training position");
    let template=scene.simulation().player_body(ids[1]).unwrap().body_template;
    let mover=scene.player_spawn_mover_at(template,1,target,0).unwrap();
    scene.simulation_mut().player_body_mut(ids[1]).unwrap().mover=mover;
    let bots:Vec<_>=scene.simulation().bodies().unwrap().map(|body|body.entity).collect();
    for (index,wire) in bots.into_iter().enumerate() {
        scene.simulation_mut().body_mut(wire).unwrap().position=
            [source[0]+1000.+index as f64*4.,source[1],source[2]+1000.];
    }
    let maximum=scene.simulation().player_body(ids[1]).unwrap().vitals().unwrap().maximum();
    let mut reports=Vec::new();
    let levels=contract["health_percentages"].as_array().unwrap();
    let mut expected=maximum;
    for step in 0..225_u32 {
        tick+=1;
        if step>=60 && (step-60)%40==0 {
            let index=((step-60)/40) as usize;
            if let Some(percentage)=levels.get(index).and_then(Json::as_f64) {
                expected=maximum*percentage/100.;
                let current=scene.simulation().player_body(ids[1]).unwrap().vitals().unwrap().total();
                let component=if current>expected {
                    let (_,_,update)=scene.simulation_mut().damage_player_body_by_wire(ids[1],current-expected,
                        crate::vitals::Death{time:(tick*TICK_PERIOD).as_secs_f64(),frame:tick,killer:ids[1].entity},None).unwrap();
                    let update=update.unwrap();
                    let Some(Operation::Update(components))=&update.operation else {panic!("damage did not publish pools");};
                    let component=components.iter().find(|component|component.index==51).unwrap().clone();
                    for (world,_) in &mut peers {world.queue_health(update.clone());}
                    component
                } else {scene.simulation().player_body(ids[1]).unwrap().vitals().unwrap().component()};
                let mut wire_current=0.;let mut wire_maximum=0.;
                for field in component.fields.iter().flatten() {
                    if let crate::world::ComponentValue::Blob20(bytes)=field {
                        if u32::from_le_bytes(bytes[..4].try_into().unwrap())!=0 {
                            wire_maximum+=f64::from(f32::from_le_bytes(bytes[4..8].try_into().unwrap()));
                            wire_current+=f64::from(f32::from_le_bytes(bytes[8..12].try_into().unwrap()));
                        }
                    }
                }
                assert_eq!((wire_current,wire_maximum),(expected,maximum));
                reports.push(json!({"step":step,"health_percentage":percentage,
                    "wire_current":wire_current,"wire_maximum":wire_maximum}));
            }
        }
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        for (index,(world,_)) in peers.iter_mut().enumerate() {
            world.queue_commands(tick,&[Command{frame:tick,..Default::default()}]);
            world.advance_input(&mut scene,&viewers[index],RETAIL_QUANTA,16).unwrap();
        }
        let (room,queries)=scene.bot_simulation();
        room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
        let frame=room.capture_spatial_frame(tick).unwrap().unwrap();
        assert_eq!(frame.actor_health(ids[1].entity,None,false),Some(expected));
        assert_eq!(frame.actor_health(ids[1].entity,None,true),Some(maximum));
        for (index,(world,egress)) in peers.iter_mut().enumerate() {
            world.present(&scene,tick).unwrap();
            world.present_scene_scripts(&scene,tick).unwrap();
            let (_,sent)=transmit(world,Some(scene.simulation_mut()),egress,tick,tick-FIRST_TICK);
            transport_outcome(world,egress,sent.sequence,true);
            assert!(world.owner_script_fault.is_none(),"Sombra passive observer{index} frame{step}");
            for target in [ids[1].entity,ids[2].entity] {
                assert!(world.scene_views.get(&target).and_then(|stream|stream.base())
                    .is_none_or(|(_,snapshot)|!snapshot.has_graph_effect_from(0x006a,5,ids[0].entity)),
                    "uncast Sombra granted team reveal to observer{index} at frame{step}");
            }
        }
    }
    assert_eq!(reports.len(),levels.len());
    eprintln!("Sombra passive input/health boundary: {reports:#?}; no cast and no server team reveal; native outline rendering remains manual");
}

/// Reuse real aim, held-key durations and movement from a private local capture.
/// The initial scene is reconstructed; this does not claim client-state replay.
#[test]
#[ignore="requires private Sombra OWINPUT1 input capture and104319 runtime"]
fn prepared_sombra_first_two_recorded_recall_cycles() {
    let assets=SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut case:Json=serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/practice-translocator-v1.json")).unwrap();
    case["input"]=json!({"throw_frame":130,"teleport_frame":247,"end_frame":1020,
        "projectile_definition":"0x0400000000001575","settle_window":[215,245],
        "capture_range":[4406,5426],"require_settled":false,
        "extra_throw_frames":[854],"extra_recall_frames":[943]});
    case["expected"]["post_teleport_shots_min"]=json!(0);
    let report=translocator_recall_case(&assets,&case,"recorded_sombra_first_two_cycles");
    eprintln!("Sombra private input replay: {report:#}");
    assert!(report["checks"].as_object().unwrap().values().all(|value|value==true),"{report:#}");
}

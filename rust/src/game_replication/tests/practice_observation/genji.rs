use super::*;
use crate::game_clock::TICK_PERIOD;

#[test]
#[ignore="requires authored104319 Genji and Practice Range collision"]
fn prepared_genji_dash_obeys_authored_range_and_releases_its_drive() {
    let case:Json=serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/genji-authored-dash-v1.json")).unwrap();
    let root=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let mut reports=Vec::new();
    let mut failures=Vec::new();
    for mode in case["input"]["cases"].as_array().unwrap() {
        let airborne=mode=="airborne";
        let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
        let hero=scene.heroes().find_hero("Genji").unwrap().guid;
        let card=PlayerCard::default();
        let viewer=PlayerAppearance{entity:OWNER,team:0,slot:0,card:&card};
        let mut egress=GameEgress::default();
        let (mut world,id,mut tick)=select_practice_hero(&mut scene,&viewer,hero,&mut egress);
        let origins:Vec<_>=scene.simulation().bodies().unwrap().map(|body|body.position).collect();
        let lane={
            let (_,queries)=scene.bot_simulation();
            origins.iter().find_map(|&point|(0..32).find_map(|index|{
                let yaw=index*2048;
                let dir=crate::game_hitscan::direction_for_angles(yaw,0);
                let clear=[-0.5,0.,0.5].into_iter().all(|side|{
                    queries.combat_wall([point[0]+dir[2]*side,point[1]+1.,point[2]-dir[0]*side],
                        dir,24.).unwrap().is_none()
                });
                let ground=(0..=24).all(|step|{
                    let p=crate::static_ray::along(point,dir,step as f64);
                    queries.combat_wall([p[0],p[1]+0.75,p[2]],[0.,-1.,0.],1.1).unwrap()
                        .is_some_and(|hit|hit.normal[1]>0.9&&(hit.distance-0.75).abs()<0.15)
                });
                (clear&&ground).then_some((point,yaw,dir))
            })).expect("a flat24m dash lane")
        };
        let (origin,yaw,_direction)=lane;
        let bots:Vec<_>=scene.simulation().bodies().unwrap().map(|body|body.entity).collect();
        for (index,wire) in bots.into_iter().enumerate() {
            scene.simulation_mut().body_mut(wire).unwrap().position=
                [origin[0]+1000.+index as f64*4.,origin[1],origin[2]+1000.];
        }
        let template=scene.simulation().player_body(id).unwrap().body_template;
        let cast=case["input"]["cast_frame"].as_u64().unwrap() as u32;
        let mut start=origin;
        let mut end_pose=None;
        let mut last_active=false;
        let mut active_ticks=0;
        let mut maximum_range=0.0_f64;
        let mut maximum_speed=0.0_f64;
        let mut maximum_target_range=0.0_f64;
        let mut post_drift=0.0_f64;
        let mut samples=Vec::new();
        for step in 0..=case["input"]["end_frame"].as_u64().unwrap() as u32 {
            if step==cast-5 {
                let mut point=origin;
                if airborne {point[1]+=case["input"]["airborne_lift_metres"].as_f64().unwrap();}
                let mover=scene.player_spawn_mover_at(template,0,point,yaw).unwrap();
                scene.simulation_mut().player_body_mut(id).unwrap().mover=mover;
            }
            tick+=1;
            scene.simulation_mut().prepare_movement_frame(tick).unwrap();
            scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
            if step==cast-1 {start=scene.simulation().player_body(id).unwrap().mover.pose().position;}
            world.queue_commands(tick,&[Command{frame:tick,yaw,buttons:if step==cast {8}else{0},..Default::default()}]);
            world.advance_input(&mut scene,&viewer,RETAIL_QUANTA,16).unwrap();
            let (room,queries)=scene.bot_simulation();
            room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
            let actor=room.player_body(id).unwrap();
            let pose=actor.mover.pose();
            let request=actor.runtime.as_ref().unwrap().owner_move();
            let active=request.is_some();
            let range=(pose.position[0]-start[0]).hypot(pose.position[2]-start[2]);
            if step>=cast {
                maximum_range=maximum_range.max(range);
                if let Some((_key,target,speed))=request {
                    active_ticks+=1;
                    maximum_speed=maximum_speed.max(speed);
                    maximum_target_range=maximum_target_range.max(
                        (target[0]-start[0]).hypot(target[2]-start[2]));
                }
                if last_active&&!active {end_pose=Some(pose.position);}
                if let Some(end)=end_pose {post_drift=post_drift.max(
                    (pose.position[0]-end[0]).hypot(pose.position[2]-end[2]));}
            }
            if (cast-2..cast+55).contains(&step)||step%20==0 {
                samples.push(json!({"frame":step,"position":pose.position,"velocity":pose.velocity,
                    "request":request.map(|(_,point,speed)|(point,speed)),"alive":actor.alive()}));
            }
            last_active=active;
            world.present(&scene,tick).unwrap();
            world.present_scene_scripts(&scene,tick).unwrap();
            let (_,sent)=transmit(&mut world,Some(scene.simulation_mut()),&mut egress,tick,tick-FIRST_TICK);
            transport_outcome(&mut world,&mut egress,sent.sequence,true);
            assert!(world.owner_script_fault.is_none(),"Genji{mode} frame{step}: {:?}",
                world.owner_script_fault.as_ref().map(|fault|&fault.error));
        }
        let row=json!({"case":mode,"start":start,"active_ticks":active_ticks,"maximum_range":maximum_range,
            "maximum_speed":maximum_speed,"maximum_target_range":maximum_target_range,
            "post_dash_drift":post_drift,"drive_released":end_pose.is_some(),"samples":samples});
        eprintln!("Genji{mode}: ticks{active_ticks}, target{maximum_target_range}, range{maximum_range}, speed{maximum_speed}, postdrift{post_drift}, released{}",end_pose.is_some());
        let range_tolerance=case["expected"]["target_range_tolerance_metres"].as_f64().unwrap();
        if active_ticks<case["expected"]["minimum_active_ticks"].as_u64().unwrap() as u32
            ||(maximum_target_range-case["authored"]["range_metres"].as_f64().unwrap()).abs()>range_tolerance
            ||maximum_range>case["expected"]["maximum_planar_range_metres"].as_f64().unwrap()
            ||post_drift>case["expected"]["maximum_post_dash_planar_drift_metres"].as_f64().unwrap()
            ||!end_pose.is_some() {failures.push(row.clone());}
        reports.push(row);
    }
    std::fs::write(root.parent().unwrap().join("genji-dash.json"),serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
    assert!(failures.is_empty(),"Genji authored dash regression failed; see genji-dash.json");
}


#[test]
#[ignore = "requires authored104319 Genji and Practice Range collision"]
fn prepared_genji_dash_cooldown_rejects_repeated_presses_without_eliminations() {
    run_prepared_genji_dash_cooldown(None);
}

#[test]
#[ignore = "requires authored104319 Genji and Practice Range collision"]
fn prepared_genji_dash_rearms_cooldown_after_an_elimination() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/genji-authored-cooldown-v1.json")).unwrap();
    for frame in case["input"]["elimination_frames"].as_array().unwrap() {
        run_prepared_genji_dash_cooldown(Some(frame.as_u64().unwrap() as u32));
    }
}

fn run_prepared_genji_dash_cooldown(elimination_frame: Option<u32>) {
    let with_elimination = elimination_frame.is_some();
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/genji-authored-cooldown-v1.json")).unwrap();
    let root = std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = scene.heroes().find_hero("Genji").unwrap().guid;
    let card = PlayerCard::default();
    let viewer = PlayerAppearance { entity: OWNER, team: 0, slot: 0, card: &card };
    let mut egress = GameEgress::default();
    let (mut world, id, mut tick) = select_practice_hero(&mut scene, &viewer, hero, &mut egress);
    let origin = scene.simulation().bodies().unwrap().next().unwrap().position;
    let reset_target = scene.simulation().bodies().unwrap()
        .find(|body|body.spawn.team == 1 && body.spawn.route.is_empty()).unwrap().entity;
    let bots: Vec<_> = scene.simulation().bodies().unwrap().map(|body|body.entity).collect();
    for (index, wire) in bots.into_iter().enumerate() {
        scene.simulation_mut().body_mut(wire).unwrap().position =
            [origin[0] + 1000. + index as f64 * 4., origin[1], origin[2] + 1000.];
    }
    let template = scene.simulation().player_body(id).unwrap().body_template;
    let cast = case["input"]["first_press_frame"].as_u64().unwrap() as u32;
    let interval = case["input"]["press_interval_frames"].as_u64().unwrap() as u32;
    let end = case["input"]["end_frame"].as_u64().unwrap() as u32;
    let mut elimination_confirmed = false;
    let mut last_start = None;
    let mut starts = Vec::new();
    let mut samples = Vec::new();
    for step in 0..=end {
        if step == cast - 5 {
            let mover = scene.player_spawn_mover_at(template, 0, origin, 0).unwrap();
            scene.simulation_mut().player_body_mut(id).unwrap().mover = mover;
        }
        tick += 1;
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        let pressed = step >= cast && (step - cast) % interval == 0;
        world.queue_commands(tick, &[Command { frame: tick,
            buttons: if pressed { 8 } else { 0 }, ..Default::default() }]);
        world.advance_input(&mut scene, &viewer, RETAIL_QUANTA, 16).unwrap();
        let (room, queries) = scene.bot_simulation();
        room.finish_tick(&queries, tick, tick * TICK_PERIOD).unwrap();
        if elimination_frame == Some(step) {
            use crate::{game_combat::{PosedHitscan, ShotContext}, game_hitscan::{HitDefinition, DamageTags}};
            let target = room.bodies().unwrap().find(|body|body.entity == reset_target).unwrap().position;
            let hit = room.hitscan(&queries, PosedHitscan {
                source: id.entity, command: Command { frame: tick, ..Default::default() },
                shot_frame: tick, origin: [target[0] - 2., target[1] + 0.8, target[2]],
                direction: [1.,0.,0.], reach: 4., hit: HitDefinition {
                    tags: DamageTags::EMPTY, amount: 1000., loadout: None,
                    critical: 1., falloff: None,
                },
            }, ShotContext { team: 0, quanta: RETAIL_QUANTA, tick, now: tick * TICK_PERIOD },
                |wire|wire == reset_target).unwrap().expect("the synthetic lethal hit must contact its bot");
            elimination_confirmed = hit.notices.iter().flatten().any(|notice| matches!(notice,
                crate::game_combat_messages::CombatNotice::Hit { killed: true, .. }));
            room.deliver_coalesced_hits(OWNER, &[hit]);
            assert!(elimination_confirmed, "exercise the production elimination-reset path");
        }
        let actor = room.player_body(id).unwrap();
        let snap = actor.runtime.as_ref().unwrap().snapshot().unwrap();
        let (&instance_id, instance) = snap.instances.iter()
            .find(|(_, instance)|instance.graph == 0x01db).unwrap();
        let value = |var| snap.resolved_bindings.get(&(instance_id, var))
            .or_else(||instance.variables.get(&var)).cloned();
        let move_start = instance.states.get(&1).filter(|state|state.active)
            .map(|state|state.start_ms);
        if move_start.is_some() && move_start != last_start {
            starts.push(json!({"frame":step, "now_ms":snap.now_ms, "move_start_ms":move_start,
                "cooldown":format!("{:?}",value(61)), "duration":format!("{:?}",value(472))}));
            last_start = move_start;
        }
        if pressed || step % 20 == 0 {
            let projected = actor.runtime.as_ref().unwrap().encoder().project(
                snap, crate::script_snapshot_wire::View::Owner).unwrap();
            let owner_cooldown = projected.instances[&instance_id].variables.values.get(&61).cloned();
            assert_eq!(owner_cooldown, value(61),
                "the owner's native counter must receive the live cooldown, including after an elimination reset");
            samples.push(json!({"frame":step, "now_ms":snap.now_ms,"pressed":pressed,
                "owner_cooldown":format!("{owner_cooldown:?}"),
                "cooldown":format!("{:?}",value(61)), "duration":format!("{:?}",value(472)),
                "earned_reset":format!("{:?}",value(4072)),
                "ability":format!("{:?}",instance.states.get(&0)),
                "owner_move":actor.runtime.as_ref().unwrap().owner_move().is_some(),
                "alive":actor.alive()}));
        }
        world.present(&scene, tick).unwrap();
        world.present_scene_scripts(&scene, tick).unwrap();
        let (_, sent) = transmit(&mut world, Some(scene.simulation_mut()), &mut egress,
            tick, tick - FIRST_TICK);
        transport_outcome(&mut world, &mut egress, sent.sequence, true);
        assert!(world.owner_script_fault.is_none(), "Genji cooldown frame{step}: {:?}",
            world.owner_script_fault.as_ref().map(|fault|&fault.error));
    }
    let report = json!({"starts":starts,"samples":samples,"with_elimination":with_elimination,
        "elimination_confirmed":elimination_confirmed});
    let report_name = elimination_frame.map_or_else(|| "genji-cooldown.json".to_string(),
        |frame|format!("genji-cooldown-elimination-{frame}.json"));
    std::fs::write(root.parent().unwrap().join(report_name),
        serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    eprintln!("Genji cooldown dash starts: {}",report["starts"]);
    assert_eq!(report["starts"].as_array().unwrap().len(),
        case["expected"][if with_elimination { "dash_activations_with_elimination" } else { "dash_activations" }].as_u64().unwrap() as usize,
        "a fresh press must remain blocked during the authored cooldown without an elimination; see genji-cooldown.json");
    for (index, pair) in report["starts"].as_array().unwrap().windows(2).enumerate() {
        // The first elimination legitimately resets Swift Strike once. Every
        // subsequent dash must again enforce its full authored cooldown.
        if with_elimination && index == 0 { continue; }
        let elapsed = pair[1]["now_ms"].as_u64().unwrap() - pair[0]["now_ms"].as_u64().unwrap();
        assert!(elapsed >= case["authored"]["minimum_cooldown_ms"].as_u64().unwrap(),
            "dash restarted early after{elapsed}ms");
    }
}

use super::*;
use crate::{game_clock::TICK_PERIOD, patrol_script::PatrolScript, mover::VelocityChange};

#[test]
#[ignore = "requires the prepared 104319 Primal Rage and character movement data"]
fn prepared_primal_swings_queue_one_authored_impulse_per_hit_on_ground_and_air() {
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/winston-primal-knockback-v1.json")).unwrap();
    let root=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let hero=assets.heroes().find_hero("Winston").unwrap().guid;
    let patrol=PatrolScript::load().unwrap();
    let mut reports=Vec::new();
    let mut failures=Vec::new();
    for plan in fixture["cases"].as_array().unwrap() {
        let bot_target=plan["kind"]=="bot";
        let airborne=plan["airborne"].as_bool().unwrap();
        let follow=plan["follow"].as_bool().unwrap_or(false);
        let fire=fixture["fire_start"].as_u64().unwrap() as u32;
        let fire_end=plan["fire_end"].as_u64().or_else(||fixture["fire_end"].as_u64()).unwrap() as u32;
        let end=plan["end_frame"].as_u64().or_else(||fixture["end_frame"].as_u64()).unwrap() as u32;
        let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
        let card=PlayerCard::default();
        let viewers=[PlayerAppearance{entity:OWNER,slot:0,team:0,card:&card},
            PlayerAppearance{entity:OWNER+0x100,slot:0,team:1,card:&card}];
        let victim_hero=if follow {assets.heroes().find_hero("Roadhog").unwrap().guid}
            else {crate::game_heroes::SOLDIER};
        let (mut peers,ids,mut tick)=select_practice_peers(&mut scene,&viewers,[hero,victim_hero]);
        let bot=scene.simulation().bodies().unwrap()
            .find(|b|b.spawn.team==1&&b.spawn.route.is_empty()).unwrap().entity;
        let source_template=scene.simulation().player_body(ids[0]).unwrap().body_template;
        let (origin,yaw,ahead)=primal_lane(&mut scene,source_template);
        let point=|distance:f64,side:f64,height:f64|[origin[0]+ahead[0]*distance+ahead[2]*side,
            origin[1]+height,origin[2]+ahead[2]*distance-ahead[0]*side];
        let initial=point(2.,0.,0.);
        for (index,position) in [(0,origin),(1,if bot_target {point(12.,4.,0.)}else{initial})] {
            let template=scene.simulation().player_body(ids[index]).unwrap().body_template;
            let mover=scene.player_spawn_mover_at(template,viewers[index].team,position,yaw).unwrap();
            scene.simulation_mut().player_body_mut(ids[index]).unwrap().mover=mover;
        }

        let target=if bot_target {bot}else{ids[1].entity};
        let mut damage_hits=Vec::new();
        let mut other_damage=Vec::new();
        let mut queued=Vec::new();
        let mut samples=Vec::new();
        let mut charge=100f64;
        let mut maximum_travel=0f64;
        let mut maximum_horizontal=0f64;
        let mut last_health=0f64;
        let mut first_position=None;
        for step in 0..=end {
            tick+=1;
            if step==60 {
                scene.simulation_mut().player_body_mut(ids[0]).unwrap().runtime.as_mut().unwrap()
                    .set_ult_charge_percent(100.).unwrap();
            }
            if bot_target&&step==fire-12 {
                let actor=scene.simulation_mut().body_mut(bot).unwrap();
                actor.position=initial;actor.velocity=[0.;3];actor.clear_velocity_changes();
            }
            if bot_target&&airborne&&step==fire-10 {
                scene.simulation_mut().body_mut(bot).unwrap().queue_velocity_changes(
                    vec![(tick,VelocityChange::Impulse([0.,6.,0.]))]);
            }
            scene.simulation_mut().prepare_movement_frame(tick).unwrap();
            scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
            let (target_point,before_velocity,before_health)=if bot_target {
                let body=scene.simulation().bodies().unwrap().find(|b|b.entity==bot).unwrap();
                (body.position,body.velocity,scene.simulation().body_healths().unwrap()[&bot])
            } else {
                let body=scene.simulation().player_body(ids[1]).unwrap();
                (body.mover.pose().position,body.mover.pose().velocity,body.vitals().unwrap().total())
            };
            let source=scene.simulation().player_body(ids[0]).unwrap();
            let eye=crate::game_combat::script_eye_position(hero,&source.mover).unwrap();
            let aim=crate::facing::angles([target_point[0]-eye[0],target_point[1]+1.-eye[1],
                target_point[2]-eye[2]]).unwrap_or([yaw,0]);
            for (index,(world,_)) in peers.iter_mut().enumerate() {
                let buttons=if index==1&&airborne&&step==fire-10 {crate::commands::JUMP}
                    else if index==0&&step==fixture["cast_frame"].as_u64().unwrap() as u32 {32}
                    else if index==0&&plan["jump_frame"].as_u64()==Some(u64::from(step)) {8}
                    else if index==0&&(fire..fire_end).contains(&step) {FIRE}else{0};
                world.queue_commands(tick,&[Command{frame:tick,yaw:if index==0 {aim[0]}else{0},
                    pitch:if index==0 {aim[1]}else{0},
                    forward:if index==0&&follow&&(fire..fire_end).contains(&step){127}else{0},
                    buttons,..Default::default()}]);
                world.advance_input(&mut scene,&viewers[index],RETAIL_QUANTA,16).unwrap();
                assert!(world.owner_script_fault.is_none(),"Primal owner fault {step}");
            }
            scene.step_bots(tick,&patrol).unwrap();
            let (room,queries)=scene.bot_simulation();
            room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
            let (position,velocity,health)=if bot_target {
                let body=room.bodies().unwrap().find(|b|b.entity==bot).unwrap();
                (body.position,body.velocity,room.body_healths().unwrap()[&bot])
            } else {
                let body=room.player_body(ids[1]).unwrap();
                (body.mover.pose().position,body.mover.pose().velocity,body.vitals().unwrap().total())
            };
            let source_position=room.player_body(ids[0]).unwrap().mover.pose().position;
            let snapshot=room.player_body(ids[0]).unwrap().runtime.as_ref().unwrap().snapshot().unwrap();
            let weapon=snapshot.instances.values().find(|i|i.graph==0xfe);
            let active=weapon.map(|i|i.states.iter().filter_map(|(raw,state)|state.active
                .then_some(*raw)).collect::<Vec<_>>());
            let scale10620=format!("{:?}",snapshot.variables.get(&10620));
            if step>=fixture["cast_frame"].as_u64().unwrap() as u32 {
                charge=charge.min(room.player_body(ids[0]).unwrap().runtime.as_ref().unwrap().ult_charge_percent());
            }
            let events=room.take_combat_impulse_trace_for_test().into_iter().filter(|e|e.0==target)
                .map(|(_,frame,delta)|(step,frame,delta)).collect::<Vec<_>>();
            queued.extend(events.iter().copied());
            if step>=fire {
                let start=*first_position.get_or_insert(target_point);
                maximum_travel=maximum_travel.max((position[0]-start[0]).hypot(position[2]-start[2]));
                maximum_horizontal=maximum_horizontal.max(velocity[0].hypot(velocity[2]));
                if health<before_health {
                    let observed=json!({"frame":step,"damage":before_health-health,
                        "before_velocity":before_velocity,"after_velocity":velocity,"position":position,
                        "active":active,"impulses":events,"scale10620":scale10620,"source":source_position});
                    if (before_health-health-fixture["authored"]["expected_damage"].as_f64().unwrap()).abs()<0.001 {
                        damage_hits.push(observed);
                    } else {
                        // In particular, a later fall-volume death is not another Primal hit.
                        other_damage.push(observed);
                    }
                }
                samples.push(json!({"frame":step,"position":position,"velocity":velocity,
                    "before_velocity":before_velocity,"health":health,"impulses":events,"active":active,"source":source_position}));
            }
            last_health=health;
            if tick%crate::game_clock::SEND_EVERY==0 {
                for (index,(world,egress)) in peers.iter_mut().enumerate() {
                    world.present(&scene,tick).unwrap();
                    for (id,update) in scene.simulation().observer_player_creates(viewers[index].entity) {
                        world.create_remote_player(id,update);
                    }
                    world.present_scene_scripts(&scene,tick).unwrap();
                    let movement=world.movement(&scene,tick).unwrap();
                    let sent=world.send_frame(tick,movement,false,Some(scene.simulation_mut()),egress,
                        |_|Ok::<_,()>(tick-FIRST_TICK)).unwrap();
                    transport_outcome(world,egress,sent.sequence,true);
                }
            }
        }
        for hit in &mut damage_hits {
            let next=hit["frame"].as_u64().unwrap()+1;
            if let Some(sample)=samples.iter().find(|s|s["frame"].as_u64()==Some(next)) {
                hit["first_pose_after"]=sample.clone();
            }
        }
        let report=json!({"plan":plan,"origin":origin,"yaw":yaw,"charge_remaining":charge,"damage_hits":damage_hits,"other_damage":other_damage,
            "queued_impulses":queued,"maximum_planar_travel":maximum_travel,
            "maximum_horizontal_speed":maximum_horizontal,"last_health":last_health,"samples":samples});
        eprintln!("PRIMAL {} hits{} impulses{:?} travel{maximum_travel:.3} speed{maximum_horizontal:.3}",
            plan,report["damage_hits"],queued);
        if charge>1.||damage_hits.is_empty()||queued.len()!=damage_hits.len() {
            failures.push(format!("{plan}: charge{charge}, hits{}, impulses{}",damage_hits.len(),queued.len()));
        }
        if !follow&&damage_hits.len()!=fixture["expected"]["single_press_damage_hits"].as_u64().unwrap() as usize {
            failures.push(format!("{plan}: single trigger produced {} damage events",damage_hits.len()));
        }
        if airborne&&!damage_hits.iter().any(|h| h["before_velocity"][1].as_f64().unwrap()>0.1) {
            failures.push(format!("{plan}: the hit did not exercise an ascending target"));
        }
        if follow&&damage_hits.len()<2 {
            failures.push(format!("{plan}: the cadence control did not land a second hit"));
        }
        if queued.windows(2).any(|pair|pair[0].1==pair[1].1) {
            failures.push(format!("{plan}: more than one impulse was queued for the same frame"));
        }
        reports.push(report);
    }
    std::fs::write(root.parent().unwrap().join("winston-primal-knockback.json"),
        serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
    assert!(failures.is_empty(),"Primal impulse multiplicity failures: {failures:#?}");
}


// Keep both capsules and the rising victim clear of the map's low rails and
// other training bots. A ground-level ray alone does not certify this setup.

fn primal_lane(scene: &mut PreparedScene, template:u64) -> ([f64;3],i32,[f64;3]) {
    let bots:Vec<_>=scene.simulation().bodies().unwrap().map(|b|b.position).collect();
    let terrain=scene.movement_index();
    let mut candidates=Vec::new();
    for at in &bots {
        for dx in [-6.,-3.,0.,3.,6.] {
            for dz in [-6.,-3.,0.,3.,6.] {
                let Some(floor)=terrain.ground(at[0]+dx,at[2]+dz,at[1]+0.5,at[1]-0.5,
                    crate::scene_assets::MOVER_CATEGORY) else {continue};
                let p=[at[0]+dx,floor.y,at[2]+dz];
                for yaw in (0..32).map(|i|i*2048) {
                    let dir=crate::game_hitscan::direction_for_angles(yaw,0);
                    if bots.iter().any(|b| {
                        let delta=[b[0]-p[0],b[2]-p[2]];
                        let along=delta[0]*dir[0]+delta[1]*dir[2];
                        let across=(delta[0]*dir[2]-delta[1]*dir[0]).abs();
                        (-2.5..18.5).contains(&along)&&across<2.5&&(b[1]-p[1]).abs()<3.
                    }) {continue;}
                    let grounded=(0..16).all(|d| {
                        let at=crate::static_ray::along(p,dir,f64::from(d));
                        terrain.ground(at[0],at[2],p[1]+0.5,p[1]-0.5,
                            crate::scene_assets::MOVER_CATEGORY)
                            .is_some_and(|g|(g.y-p[1]).abs()<0.2)
                    });
                    if grounded {candidates.push((p,yaw,dir));}
                }
            }
        }
    }
    candidates.sort_by(|(a,_,_),(b,_,_)|a[1].total_cmp(&b[1]));
    let candidates={
        let (_,query)=scene.bot_simulation();
        candidates.into_iter().filter(|&(p,_,dir)| {
            [0.7,1.8,2.8].into_iter().all(|h| query.combat_wall(
                [p[0],p[1]+h,p[2]],dir,16.).ok().flatten().is_none())
            &&[0.,2.].into_iter().all(|d| {
                let at=crate::static_ray::along(p,dir,d);
                query.combat_wall([at[0],at[1]+1.5,at[2]],[0.,1.,0.],5.).ok().flatten().is_none()
                &&(0..8).all(|i| {
                    let ray=crate::game_hitscan::direction_for_angles(i*8192,0);
                    [0.7,1.8,2.8].into_iter().all(|h| query.combat_wall(
                        [at[0],at[1]+h,at[2]],ray,1.2).ok().flatten().is_none())
                })
            })
        }).collect::<Vec<_>>()
    };
    for (p,yaw,dir) in candidates {
        // Certify the actual authored Winston capsule against ContactWorld.
        // Combat-wall rays alone can miss a wider movement hull at doorways.
        let mut mover=scene.player_spawn_mover_at(template,0,p,yaw).unwrap();
        let mut clear=true;
        let mut reached=false;
        for frame in 1..=240 {
            mover.step(scene.movement_index(),Command{frame,yaw,forward:127,
                ..Default::default()},0.016,|_,_|{}).unwrap();
            let pos=mover.pose().position;
            let delta=[pos[0]-p[0],pos[2]-p[2]];
            let along=delta[0]*dir[0]+delta[1]*dir[2];
            let across=(delta[0]*dir[2]-delta[1]*dir[0]).abs();
            if across>0.15||(pos[1]-p[1]).abs()>0.3 {clear=false;break;}
            if along>=16. {reached=true;break;}
        }
        if clear&&reached {return(p,yaw,dir);}
    }
    panic!("empty supported runway for genuine Primal knockback");
}

use super::*;
use crate::{game_bots::BOT_ENTITY, game_clock::TICK_PERIOD, patrol_script::PatrolScript};

#[test]
#[ignore = "requires build 104319 Roadhog and Practice Range runtime"]
fn prepared_chain_hook_floor_hit_reports_world_point_and_surface_normal() {
    use crate::script_expr::Value;
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let viewer = PlayerAppearance {
        entity: OWNER,
        slot: 0,
        team: 0,
        card: &PlayerCard::default(),
    };
    let (mut world, player, mut tick) = select_practice_hero(
        &mut scene,
        &viewer,
        crate::pve_encounter::navigation::ROADHOG,
        &mut GameEgress::default(),
    );
    let patrol = PatrolScript::load().unwrap();
    let hook = crate::script_runtime::held_button_mask(35).unwrap();
    const PRESS: u32 = 560;
    let mut observed = None;

    for step in 0..PRESS + 72 {
        if step == PRESS - 10 {
            let [bx, by, bz] = scene
                .simulation_mut()
                .body_mut(BOT_ENTITY + 7)
                .unwrap()
                .position;
            let position = (0..32)
                .find_map(|heading| {
                    let [dx, _, dz] = crate::game_hitscan::direction_for_angles(heading * 2048, 0);
                    let (x, z) = (bx - 5.0 * dx, bz - 5.0 * dz);
                    let floor = scene
                        .movement_index()
                        .ground(x, z, by + 0.3, by - 0.3, 0x08)?;
                    Some([x, floor.y, z])
                })
                .unwrap();
            let hero = scene
                .heroes()
                .get(crate::pve_encounter::navigation::ROADHOG)
                .unwrap();
            let mover = scene
                .player_spawn_mover_at(hero.body, 0, position, 0)
                .unwrap();
            scene
                .simulation_mut()
                .player_body_mut(player)
                .unwrap()
                .mover = mover;
        }
        tick += 1;
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        world.queue_commands(
            tick,
            &[Command {
                frame: tick,
                pitch: 12000,
                buttons: if (PRESS..PRESS + 4).contains(&step) {
                    hook
                } else {
                    0
                },
                ..Default::default()
            }],
        );
        world
            .advance_input(&mut scene, &viewer, RETAIL_QUANTA, 16)
            .unwrap();
        if step >= PRESS - 1 {
            let actor = scene.simulation().player_body(player).unwrap();
            let feet = actor.mover.pose().position;
            let snapshot = actor.runtime.as_ref().unwrap().snapshot().unwrap();
            let (&id, instance) = snapshot
                .instances
                .iter()
                .find(|(_, instance)| instance.graph == 0x1c8)
                .unwrap();
            let binding = |var| {
                snapshot
                    .resolved_bindings
                    .get(&(id, var))
                    .or_else(|| instance.variables.get(&var))
            };
            if step == PRESS - 1 {
                assert_ne!(
                    binding(2413),
                    Some(&Value::Bool(true)),
                    "unexpected hit before the ability was pressed"
                );
            }
            // The graph copies the transient ray result into its persistent hook-tip state on contact.
            if let (
                Some(Value::Bool(true)),
                Some(Value::Vector(point)),
                Some(Value::Vector(normal)),
            ) = (binding(2413), binding(431), binding(434))
            {
                observed = Some((*point, *normal, feet));
                break;
            }
        }
        scene.step_bots(tick, &patrol).unwrap();
        let (room, queries) = scene.bot_simulation();
        room.finish_tick(&queries, tick, TICK_PERIOD * tick)
            .unwrap();
        room.take_player_cues();
    }
    let (point, normal, feet) = observed.expect("the active hook must contact the stock map floor");
    assert!(
        normal[1] > 0.9 && (normal[0].hypot(normal[1]).hypot(normal[2]) - 1.0).abs() < 0.01,
        "expected floor normal, got {normal:?} at {point:?}"
    );
    let ground = scene
        .movement_index()
        .ground(point[0], point[2], point[1] + 0.35, point[1] - 0.35, 0x08)
        .expect("world contact must agree with the 104319 scene geometry");
    assert!(
        (feet[0] - point[0]).hypot(feet[2] - point[2]) < 3.0 && (point[1] - ground.y).abs() < 0.3,
        "point={point:?}, feet={feet:?}, floor={}",
        ground.y
    );
}


#[test]
#[ignore = "requires build104319 Roadhog and Practice Range runtime"]
fn prepared_chain_hook_pulls_player_and_training_bot_and_releases_weapon() {
    use crate::script_wire::Value as ScriptValue;
    let root=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=crate::jam_codec::Schemas::load(root.join("data/game_schemas_174.json")).unwrap();
    let contract:serde_json::Value=serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/chain-hook-recipient-pull-v1.json")).unwrap();
    let input=&contract["input"];
    let cast=input["cast_frame"].as_u64().unwrap() as u32;
    let end=input["end_frame"].as_u64().unwrap() as u32;
    let weapon=input["weapon_frame"].as_u64().unwrap() as u32;
    let hook=crate::script_runtime::held_button_mask(35).unwrap();
    let card=PlayerCard::default();
    let mut failures=Vec::new();
    for bot_target in [false,true] {
        let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
        let hog=scene.heroes().find_hero("Roadhog").unwrap().guid;
        let viewers=[PlayerAppearance{entity:OWNER,team:0,slot:0,card:&card},
            PlayerAppearance{entity:OWNER+0x100,team:1,slot:0,card:&card}];
        let (mut peers,ids,mut tick)=select_practice_peers(&mut scene,&viewers,[hog,crate::game_heroes::SOLDIER]);
        let target_bot=scene.simulation().bodies().unwrap()
            .find(|body|body.spawn.team==1&&body.spawn.route.is_empty()).unwrap().entity;
        let anchor=scene.simulation_mut().body_mut(target_bot).unwrap().position;
        let (yaw,ahead)=grounded_practice_lane(&mut scene,anchor);
        let point=|distance:f64,side:f64| [anchor[0]+ahead[0]*distance+ahead[2]*side,
            anchor[1],anchor[2]+ahead[2]*distance-ahead[0]*side];
        let caster=point(2.,0.);
        let target=point(2.+input["target_distance_m"].as_f64().unwrap(),0.);
        for (index,position) in [(0,caster),(1,if bot_target {point(12.,4.)}else{target})] {
            let template=scene.simulation().player_body(ids[index]).unwrap().body_template;
            let mover=scene.player_spawn_mover_at(template,viewers[index].team,position,yaw).unwrap();
            scene.simulation_mut().player_body_mut(ids[index]).unwrap().mover=mover;
        }
        if bot_target {scene.simulation_mut().body_mut(target_bot).unwrap().position=target;}
        let target_wire=if bot_target {target_bot}else{ids[1].entity};
        let patrol=PatrolScript::load().unwrap();
        let mut initial_distance=0f64;
        let mut minimum_distance=f64::INFINITY;
        let mut before=0f64;
        let mut minimum_health=f64::INFINITY;
        let mut recipient_started=false;
        let mut weapon_ready=false;
        let mut samples=Vec::new();
        let mut caster_start=caster;
        let mut victim_start=target;
        let mut victim_travel=0f64;
        let mut caster_travel=0f64;
        let mut received_victim_travel=[0f64;2];
        let mut received_movements=[0u32;2];
        for step in 0..=end {
            tick+=1;
            scene.simulation_mut().prepare_movement_frame(tick).unwrap();
            scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
            let victim=if bot_target {
                scene.simulation_mut().body_mut(target_bot).unwrap().position
            }else {scene.simulation().player_body(ids[1]).unwrap().mover.pose().position};
            let actor=scene.simulation().player_body(ids[0]).unwrap();
            let eye=crate::game_combat::script_eye_position(hog,&actor.mover).unwrap();
            let aim=crate::facing::angles([victim[0]-eye[0],victim[1]+1.-eye[1],victim[2]-eye[2]]).unwrap();
            for (index,(world,_)) in peers.iter_mut().enumerate() {
                let buttons=if index==0&&step==cast {hook}
                    else if index==0&&(weapon..weapon+8).contains(&step) {FIRE}else{0};
                world.queue_commands(tick,&[Command{frame:tick,yaw:aim[0],pitch:aim[1],
                    buttons,..Default::default()}]);
                world.advance_input(&mut scene,&viewers[index],RETAIL_QUANTA,16).unwrap();
                assert!(world.owner_script_fault.is_none(),"step{step}: {:?}",world.owner_script_fault.as_ref().map(|fault|&fault.error));
            }
            if step>=weapon {
                weapon_ready|=!scene.simulation().player_body(ids[0]).unwrap().hitscan.is_empty();
            }
            for (index,(world,_)) in peers.iter_mut().enumerate() {
                if let Some((owner,shots))=world.take_projectile_launches(scene.simulation_mut()) {
                    weapon_ready|=index==0&&step>=weapon&&!shots.is_empty();
                    let (room,queries)=scene.bot_simulation();
                    let (outcomes,hits)=room.advance_projectiles(&queries,index as u32+1,owner,shots,
                        crate::game_combat::ShotContext{team:viewers[index].team,quanta:RETAIL_QUANTA,
                            tick,now:tick*TICK_PERIOD},|entity|world.actor_contact_ready(entity)).unwrap();
                    room.deliver_coalesced_hits(viewers[index].entity,&hits);
                    world.finish_projectiles(owner,tick,outcomes).unwrap();
                }
            }
            let reports=scene.simulation_mut().take_projectile_reports();
            for (world,_) in &mut peers {world.observe_projectiles(&reports);}
            scene.step_bots(tick,&patrol).unwrap();
            let (room,queries)=scene.bot_simulation();
            room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
            let victim=if bot_target {room.bodies().unwrap().find(|b|b.entity==target_bot).unwrap().position}
                else {room.player_body(ids[1]).unwrap().mover.pose().position};
            let hp=if bot_target {room.body_healths().unwrap()[&target_bot]}
                else {room.player_body(ids[1]).unwrap().vitals().unwrap().total()};
            let caster=room.player_body(ids[0]).unwrap().mover.pose().position;
            let distance=(victim[0]-caster[0]).hypot(victim[1]-caster[1]).hypot(victim[2]-caster[2]);
            let snapshot=room.player_body(ids[0]).unwrap().runtime.as_ref().unwrap().snapshot().unwrap();
            let (&hook_id,hook_instance)=snapshot.instances.iter().find(|(_,instance)|instance.graph==0x1c8).unwrap();
            let selected_value=snapshot.resolved_bindings.get(&(hook_id,375))
                .or_else(||hook_instance.variables.get(&375));
            if step==cast-1 {
                initial_distance=distance;before=hp;
                caster_start=caster;victim_start=victim;
                assert!(room.spatial_frame().unwrap().actor_filter_flags(target_wire).unwrap()
                    &crate::game_combat::CHARACTER_MOVER_MASK!=0,
                    "the actual target capsule must admit authored physical control");
            }
            if (cast..weapon).contains(&step) {
                minimum_distance=minimum_distance.min(distance);
                minimum_health=minimum_health.min(hp);
                let delta=|a:[f64;3],b:[f64;3]|
                    (a[0]-b[0]).hypot(a[1]-b[1]).hypot(a[2]-b[2]);
                victim_travel=victim_travel.max(delta(victim,victim_start));
                caster_travel=caster_travel.max(delta(caster,caster_start));
                recipient_started|=if bot_target {
                    room.enemy_projections().unwrap().find(|p|p.snapshot.entity==target_wire)
                        .is_some_and(|p|p.snapshot.instances.values().any(|instance|instance.graph==0x1c9))
                }else {
                    room.player_body(ids[1]).unwrap().runtime.as_ref().unwrap().snapshot()
                        .is_some_and(|s|s.instances.values().any(|instance|instance.graph==0x1c9))
                };
                recipient_started|=selected_value
                    .is_some_and(|value| match value {
                        ScriptValue::Entity(entity)=>*entity==target_wire,
                        ScriptValue::Array(entities)=>entities.contains(&ScriptValue::Entity(target_wire)),
                        _=>false,
                    });
                if step%8==0 {
                    samples.push((step,distance,hp,format!("{selected_value:?}")));
                }
            }
            if step%10==0 && (cast..weapon).contains(&step) {
                let hp=room.player_body(ids[0]).unwrap().vitals().unwrap().total();
                eprintln!("HOOK poses bot{bot_target} frame{step}: caster{caster:?} hp{hp} victim{victim:?}");
            }
            if matches!(step,620|690|710) {
                let state=room.player_body(ids[0]).unwrap();
                let source=state.runtime.as_ref().unwrap().snapshot().unwrap();
                let states:Vec<_>=source.instances.iter().filter(|(_,i)|i.graph==0x1c8)
                    .map(|(id,i)|(*id,i.states.iter().filter(|(_,s)|s.active)
                        .map(|(raw,s)|(*raw,format!("{:?}",s.kind))).collect::<Vec<_>>(),
                        i.variables.clone())).collect();
                let controls:Vec<_>=source.resolved_bindings.iter()
                    .filter(|((instance,var),_)|*instance==0&&[33,1593,7605].contains(var))
                    .collect();
                eprintln!("HOOK caster bot{bot_target} frame{step} states={states:?} controls={controls:?} timers={:?}",source.pending_timers);
            }
            if matches!(step,578|584|590|600|620) {
                let describe=|snapshot:&crate::script_init::Snapshot| {
                    let recipients=snapshot.instances.iter().filter(|(_,instance)|instance.graph==0x1c9)
                        .map(|(id,instance)|(*id,
                            instance.states.iter().filter(|(_,state)|state.active)
                                .map(|(raw,state)|(*raw,format!("{:?}",state.kind))).collect::<Vec<_>>(),
                            format!("{:?}",instance.variables))).collect::<Vec<_>>();
                    format!("recipients={recipients:?} diagnostics={:?}",snapshot.diagnostics)
                };
                let recipient=if bot_target {
                    room.enemy_projections().unwrap().find(|p|p.snapshot.entity==target_wire)
                        .map(|p|describe(p.snapshot))
                }else {
                    room.player_body(ids[1]).unwrap().runtime.as_ref().unwrap().snapshot().map(describe)
                };
                eprintln!("HOOK recipient bot{bot_target} frame{step} {recipient:?}");
            }
            if tick%crate::game_clock::SEND_EVERY==0 {
                for (index,(world,egress)) in peers.iter_mut().enumerate() {
                    world.present(&scene,tick).unwrap();
                    for (id,update) in scene.simulation().observer_player_creates(viewers[index].entity) {
                        world.create_remote_player(id,update);
                    }
                    world.present_scene_scripts(&scene,tick).unwrap();
                    let movement=world.movement(&scene,tick).unwrap();
                    let mut payload=Vec::new();
                    let sent=world.send_frame(tick,movement,false,Some(scene.simulation_mut()),egress,|bytes|{
                        payload=bytes;Ok::<_,()>(tick-FIRST_TICK)
                    }).unwrap();
                    let packet=crate::game_link::Packet{payload,..Default::default()};
                    for record in crate::game_service::tests::world_records(&schemas,&packet) {
                        if record.entity!=target_wire || !(cast..weapon).contains(&step) {continue;}
                        if let Some(pose)=record.movement_pose.or(record.create_movement) {
                            assert!(record.movement_frame.or(record.create_movement_frame).unwrap_or(tick)<=tick);
                            let [dx,dy,dz]=std::array::from_fn(|axis|pose.position[axis]-victim_start[axis]);
                            received_victim_travel[index]=received_victim_travel[index].max(dx.hypot(dy).hypot(dz));
                            received_movements[index]+=1;
                        }
                    }
                    transport_outcome(world,egress,sent.sequence,true);
                }
            }
        }
        eprintln!("HOOK bot{bot_target} initial{initial_distance} minimum{minimum_distance} health{before}->{minimum_health} recipient{recipient_started} weapon{weapon_ready} victim_travel{victim_travel} caster_travel{caster_travel} {samples:?}");
        eprintln!("HOOK received bot{bot_target}: travel{received_victim_travel:?} updates{received_movements:?}");
        let pull=initial_distance-minimum_distance;
        if !recipient_started||pull<contract["expected"]["minimum_pull_m"].as_f64().unwrap()
            ||minimum_distance>contract["expected"]["maximum_final_distance_m"].as_f64().unwrap()
            ||before-minimum_health<contract["expected"]["minimum_contact_damage"].as_f64().unwrap()
            ||!weapon_ready
            ||victim_travel<contract["expected"]["minimum_victim_travel_m"].as_f64().unwrap()
            ||caster_travel>contract["expected"]["maximum_caster_displacement_m"].as_f64().unwrap()
            ||received_victim_travel.iter().any(|&travel|travel<3.)
            ||received_movements.iter().any(|&count|count==0) {
            failures.push(format!("bot{bot_target}: selected{recipient_started}, pull{pull}, distance{minimum_distance}, health{before}->{minimum_health}, weapon{weapon_ready}, victim_travel{victim_travel}, caster_travel{caster_travel}"));
        }
    }
    assert!(failures.is_empty(),"{}",failures.join("\\n"));
}

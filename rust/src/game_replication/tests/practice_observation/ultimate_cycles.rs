use super::*;
use crate::{game_clock::TICK_PERIOD, game_combat::ShotContext};

fn ultimate_cycle(hero_name: &str, frames: u32) -> Json {
    ultimate_cycle_at(hero_name, frames, false)
}

fn ultimate_cycle_at(hero_name: &str, frames: u32, covered: bool) -> Json {
    let fixture: Json = serde_json::from_str(include_str!("../../../../../fixtures/behavior/targeted-ultimate-cycles-v1.json")).unwrap();
    let cast_frame=fixture[if hero_name=="Echo" {"duplicate"} else {"meteor"}]["cast_frame"].as_u64().unwrap() as u32;
    let confirm_frame=fixture["meteor"]["confirm_frame"].as_u64().unwrap() as u32;
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = scene.heroes().find_hero(hero_name).unwrap().clone();
    let soldier = scene.heroes().get(crate::game_heroes::SOLDIER).unwrap().clone();
    let card = PlayerCard::default();
    let viewers = std::array::from_fn::<_, 2, _>(|i| PlayerAppearance {
        entity: crate::game_service::player_entity(i), team: i as u8, slot: 0, card: &card,
    });
    let (mut peers, ids, mut tick) = select_practice_peers(
        &mut scene, &viewers, [hero.guid, soldier.guid],
    );
    let (anchor_bot,mut origin)=scene.simulation().bodies().unwrap()
        .find(|body|body.spawn.team==1 && body.spawn.route.is_empty())
        .map(|body|(body.entity,body.position)).unwrap();
    if covered { origin = scene.map().spawn_point(0, 0).unwrap().0; }
    let roof = if covered {
        let start = [origin[0], origin[1] + 1.7, origin[2]];
        Some(scene.bot_simulation().1.combat_wall(start, [0., 1., 0.], 12.).unwrap()
            .expect("the covered regression must begin beneath solid authored geometry").distance)
    } else { None };
    let (yaw,forward)=grounded_practice_lane(&mut scene,origin);
    let enemy=crate::static_ray::along(origin,forward,fixture["target_distance"].as_f64().unwrap());
    let side=[forward[2],0.,-forward[0]];
    scene.simulation_mut().body_mut(anchor_bot).unwrap().position=crate::static_ray::along(origin,side,2.);
    for (i,(template,point)) in [(hero.body,origin),(soldier.body,enemy)].into_iter().enumerate() {
        let mover=scene.player_spawn_mover_at(template,viewers[i].team,point,yaw).unwrap();
        scene.simulation_mut().player_body_mut(ids[i]).unwrap().mover=mover;
    }
    let ult_graph = if hero_name=="Echo" {0x19eb} else {0xc51};
    let mut samples=Vec::new();
    let mut minimum_charge: f64=100.;
    let mut copied_at=None;
    let mut reverted_at=None;
    let mut copied_weapon_shots=0u32;
    let mut restored_weapon_shots=0u32;
    let mut first_target_health: f64=0.;
    let mut least_target_health: f64=f64::MAX;
    let mut last_template=hero.body;
    let mut copied_hero=None;
    let mut last_hero=hero.guid;
    let mut maximum_rise=0.0_f64;
    let mut maximum_planar_travel=0.0_f64;
    let mut voice_events=Vec::new();
    for frame in 0..=frames {
        tick+=1;
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        if frame==60 {
            for id in ids {
                assert!(scene.simulation().player_body(id).unwrap().alive(),"scenario fell off the map before Q");
            }
            scene.simulation_mut().player_body_by_owner_mut(viewers[0].entity).unwrap()
                .runtime.as_mut().unwrap().set_ult_charge_percent(100.).unwrap();
            first_target_health=scene.simulation().player_body(ids[1]).unwrap().vitals().unwrap().total();
        }
        let current = scene.simulation().player_body_by_owner(viewers[0].entity).unwrap();
        let position=current.mover.pose().position;
        let eye=crate::game_combat::script_eye_position(current.hero,&current.mover).unwrap();
        let aim=crate::facing::angles([enemy[0]-eye[0],enemy[1]+1.-eye[1],enemy[2]-eye[2]]).unwrap();
        let buttons=match frame {
            frame if frame==cast_frame=>32,
            frame if hero_name=="Doomfist" && (confirm_frame..=confirm_frame+2).contains(&frame)=>FIRE,
            300..=315 | 450..=465 | 1130..=1145 =>FIRE,
            _=>0,
        };
        for (i,(world,_)) in peers.iter_mut().enumerate() {
            world.queue_commands(tick,&[Command {
                frame:tick,yaw:if i==0{aim[0]}else{0},
                pitch:if i==0 && hero_name=="Doomfist" && frame>=90 {4500}else if i==0{aim[1]}else{0},
                forward:if i==0 && covered && (146..169).contains(&frame) {127} else {0},
                buttons:if i==0{buttons}else{0},..Default::default()
            }]);
            world.advance_input(&mut scene,&viewers[i],RETAIL_QUANTA,16).unwrap();
            if let Some(fault)=world.owner_script_fault.as_ref() {
                let report=json!({"hero":hero_name,"status":"script_fault","frame":frame,
                    "error":format!("{:?}",fault.error),"samples":&samples});
                write_cycle(if hero_name=="Echo" {"echo-duplicate-cycle.json"} else {"doomfist-meteor-cycle.json"},&report);
                panic!("{} frame{frame}: {:?}",hero_name,fault.error);
            }
        }
        for (i,(world,_)) in peers.iter_mut().enumerate() {
            let copied=scene.simulation().player_body_by_owner(viewers[i].entity).unwrap().body_template!=hero.body;
            let mut shot_count=world.take_hitscan(scene.simulation_mut()).len() as u32;
            if let Some((owner,shots))=world.take_projectile_launches(scene.simulation_mut()) {
                shot_count+=shots.len() as u32;
                let (room,queries)=scene.bot_simulation();
                let (outcomes,hits)=room.advance_projectiles(&queries,i as u32+1,owner,shots,
                    ShotContext {team:viewers[i].team,quanta:RETAIL_QUANTA,tick,now:tick*TICK_PERIOD},
                    |entity|world.actor_contact_ready(entity)).unwrap();
                room.deliver_coalesced_hits(viewers[i].entity,&hits);
                world.finish_projectiles(owner,tick,outcomes).unwrap();
            }
            if i==0 {
                if copied {copied_weapon_shots+=shot_count;} else {restored_weapon_shots+=shot_count;}
            }
        }
        let (room,queries)=scene.bot_simulation();
        room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
        for cue in room.take_player_cues() {
            if let crate::game_combat_messages::CombatNotice::Voice {speaker,listener,stimulus,line,..}=cue.notice {
                if frame >= cast_frame && speaker == ids[0].entity {
                    voice_events.push(json!({"frame":frame,"listener":listener,
                        "stimulus":format!("{stimulus:016X}"),"line":format!("{line:016X}")}));
                }
            }
        }
        for (i,(world,_)) in peers.iter_mut().enumerate() {
            world.advance_body_swap(&mut scene,&viewers[i],tick,RETAIL_QUANTA,tick*TICK_PERIOD).unwrap();
        }
        let current=scene.simulation().player_body_by_owner(viewers[0].entity).unwrap();
        maximum_rise=maximum_rise.max(current.mover.pose().position[1]-origin[1]);
        maximum_planar_travel=maximum_planar_travel.max(
            (current.mover.pose().position[0]-origin[0]).hypot(current.mover.pose().position[2]-origin[2]));
        let template=current.body_template;
        let Some(runtime)=current.runtime.as_ref() else {
            write_cycle(if hero_name=="Echo" {"echo-duplicate-cycle.json"} else {"doomfist-meteor-cycle.json"},
                &json!({"status":"missing_runtime","frame":frame,"hero":hero_name,
                    "body":format!("{template:016X}"),"effective_hero":format!("{:016X}",current.hero)}));
            panic!("{hero_name} frame{frame}: transferred body has no runtime");
        };
        if frame>=cast_frame {minimum_charge=minimum_charge.min(runtime.ult_charge_percent());}
        if template!=hero.body {copied_at.get_or_insert(frame);copied_hero=Some(current.hero);}
        if copied_at.is_some() && template==hero.body {reverted_at.get_or_insert(frame);}
        if (60..300).contains(&frame) {
            least_target_health=least_target_health.min(scene.simulation().player_body(ids[1]).unwrap().vitals().unwrap().total());
        }
        if frame%20==0 || template!=last_template {
            let snapshot=runtime.snapshot().unwrap();
            let instance=snapshot.instances.values().find(|instance|instance.graph==ult_graph);
            samples.push(json!({"frame":frame,"body":format!("{template:016X}"),
                "effective_hero":format!("{:016X}",current.hero),"position":position,"meter":runtime.ult_charge_percent(),
                "health":current.vitals().map(|v|v.total()),"maximum":current.vitals().map(|v|v.maximum()),
                "states":instance.map(|instance|instance.states.iter().filter(|(_,state)|state.active)
                    .map(|(&raw,_)|raw).collect::<Vec<_>>()),
                "vars":instance.map(|instance|format!("{:?}",instance.variables)),
                "shared":format!("{:?}",snapshot.variables.iter().filter(|(key,_)|[33,338,342,5995,7605,11264,29053].contains(key)).collect::<Vec<_>>()),
                "diagnostics":format!("{:?}",snapshot.diagnostics)}));
        }
        last_template=template;
        last_hero=current.hero;
        if tick%crate::game_clock::SEND_EVERY==0 {
            for (world,egress) in &mut peers {
                world.present(&scene,tick).unwrap();
                let (_,sent)=transmit(world,Some(scene.simulation_mut()),egress,tick,tick-FIRST_TICK);
                transport_outcome(world,egress,sent.sequence,true);
            }
        }
    }
    json!({"status":"captured","target_build":104319,"hero":hero_name,
        "covered":covered,"roof_distance":roof,"maximum_rise":maximum_rise,"maximum_planar_travel":maximum_planar_travel,"voice_events":voice_events,"minimum_charge":minimum_charge,"copied_at":copied_at,"reverted_at":reverted_at,
        "original_body":format!("{:016X}",hero.body),"copy_body":format!("{:016X}",soldier.body),
        "last_body":format!("{last_template:016X}"),"original_hero":format!("{:016X}",hero.guid),
        "last_hero":format!("{last_hero:016X}"),"copied_hero":copied_hero.map(|hero|format!("{hero:016X}")),
        "expected_copied_hero":format!("{:016X}",soldier.guid),"copied_weapon_shots":copied_weapon_shots,
        "restored_weapon_shots":restored_weapon_shots,
        "target_health_before":first_target_health,"least_target_health":least_target_health,"samples":samples})
}

fn write_cycle(name:&str,data:&Json) {
    let root=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let path=root.parent().unwrap().join(name);
    std::fs::write(&path,serde_json::to_vec_pretty(data).unwrap()).unwrap();
    eprintln!("ultimate cycle {}",path.display());
}

#[test]
#[ignore="requires the prepared build104319 Practice Range and Echo/Soldier graphs"]
fn prepared_echo_duplicate_copies_and_returns_to_its_original_kit() {
    write_cycle("echo-duplicate-cycle.json",&json!({"hero":"Echo","status":"running"}));
    let data=ultimate_cycle("Echo",1180);
    write_cycle("echo-duplicate-cycle.json",&data);
    assert!(data["copied_at"].is_u64(),"Duplicate never copied a target; see echo-duplicate-cycle.json");
    assert!(data["reverted_at"].is_u64(),"Duplicate never restored Echo; see echo-duplicate-cycle.json");
    assert_eq!(data["last_body"],data["original_body"]);
    assert_eq!(data["copied_hero"],data["expected_copied_hero"]);
    assert_eq!(data["last_hero"],data["original_hero"]);
    assert!(data["copied_weapon_shots"].as_u64().unwrap()>0,"copied kit could not fire");
    assert!(data["restored_weapon_shots"].as_u64().unwrap()>0,"restored kit could not fire");
}

#[test]
#[ignore="requires the prepared build104319 Practice Range and Doomfist graphs"]
fn prepared_doomfist_meteor_strike_confirms_hits_and_restores_controls() {
    write_cycle("doomfist-meteor-cycle.json",&json!({"hero":"Doomfist","status":"running"}));
    let data=ultimate_cycle("Doomfist",500);
    write_cycle("doomfist-meteor-cycle.json",&data);
    assert!(data["minimum_charge"].as_f64().unwrap()<1.,"confirmed strike did not consume charge; see doomfist-meteor-cycle.json");
    assert!(data["least_target_health"].as_f64().unwrap()<data["target_health_before"].as_f64().unwrap(),
        "confirmed strike did not damage an enemy; see doomfist-meteor-cycle.json");
    assert!(data["restored_weapon_shots"].as_u64().unwrap()>0,"Doomfist could not fire after impact");
}

#[test]
#[ignore = "requires build 104319 Meteor Strike and covered Practice Range geometry"]
fn prepared_doomfist_meteor_strike_exits_covered_geometry_and_restores_control() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/meteor-obstacle-recovery-v1.json")).unwrap();
    let data=ultimate_cycle_at("Doomfist",500,true);
    write_cycle("doomfist-meteor-covered-cycle.json",&data);
    assert!(data["roof_distance"].as_f64().unwrap() > 0.);
    assert!(data["maximum_rise"].as_f64().unwrap() >= case["minimum_ascent_m"].as_f64().unwrap(),
        "the authored ascent was suppressed under cover: {}",data["maximum_rise"]);
    assert!(data["maximum_planar_travel"].as_f64().unwrap()>0.5,
        "the target never moved horizontally under cover");
    assert!(data["minimum_charge"].as_f64().unwrap()<1., "covered strike did not commit");
    assert!(data["restored_weapon_shots"].as_u64().unwrap()>0,
        "controls did not recover after the covered strike");
    assert!(!data["voice_events"].as_array().unwrap().is_empty(),
        "the authored ultimate criteria emitted no voice event");
}

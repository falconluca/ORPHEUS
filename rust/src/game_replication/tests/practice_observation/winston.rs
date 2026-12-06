use super::*;
use crate::game_clock::TICK_PERIOD;

fn winston_cycle(primal: bool) -> Json {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/winston-jump-cycle-v1.json"
    )).unwrap();
    let plan = &contract[if primal { "primal" } else { "normal" }];
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = scene.heroes().find_hero("Winston").unwrap().guid;
    let viewer = PlayerAppearance { entity: OWNER, slot: 0, team: 0, card: &PlayerCard::default() };
    let mut egress = GameEgress::default();
    let (mut world, id, mut tick) = select_practice_hero(&mut scene, &viewer, hero, &mut egress);
    // Choose empty ground beside the authored bot routes. Starting inside a
    // bot's own capsule clips the impulse and is not a valid jump scenario.
    let bots: Vec<_> = scene.simulation().bodies().unwrap().map(|b|b.position).collect();
    let terrain = scene.movement_index();
    let mut lanes = Vec::new();
    for at in &bots {
        for dx in [-6.,-3.,0.,3.,6.] {
            for dz in [-6.,-3.,0.,3.,6.] {
                let Some(floor) = terrain.ground(at[0]+dx,at[2]+dz,at[1]+0.5,at[1]-0.5,
                    crate::scene_assets::MOVER_CATEGORY) else {continue};
                let p = [at[0]+dx,floor.y,at[2]+dz];
                if bots.iter().any(|b|(b[0]-p[0]).hypot(b[2]-p[2])<2.5 && (b[1]-p[1]).abs()<3.) {continue;}
                for yaw in (0..32).map(|i|i*2048) {
                    let direction = crate::game_hitscan::direction_for_angles(yaw,0);
                    let supported = [8.,16.,24.].into_iter().all(|distance| {
                        let end = crate::static_ray::along(p,direction,distance);
                        terrain.ground(end[0],end[2],p[1]+1.,p[1]-2.,
                            crate::scene_assets::MOVER_CATEGORY).is_some()
                    });
                    if supported {lanes.push((p,yaw));}
                }
            }
        }
    }
    lanes.sort_by(|(a,_),(b,_)|a[1].total_cmp(&b[1]));
    let (origin,yaw) = {
        let (_,query) = scene.bot_simulation();
        lanes.into_iter().find(|&(p,yaw)| {
            if query.combat_wall([p[0],p[1]+1.5,p[2]],[0.,1.,0.],12.).ok().flatten().is_some() {return false;}
            let clear_capsule = (0..8).all(|i| {
                let direction = crate::game_hitscan::direction_for_angles(i*8192,0);
                [0.7,1.8].into_iter().all(|y|query.combat_wall([p[0],p[1]+y,p[2]],direction,1.2).ok().flatten().is_none())
            });
            clear_capsule && query.combat_wall([p[0],p[1]+1.5,p[2]],
                crate::game_hitscan::direction_for_angles(yaw,0),24.).ok().flatten().is_none()
        }).expect("an empty, supported Practice Range jump lane")
    };
    let body = scene.simulation().player_body(id).unwrap().body_template;
    let mover = scene.player_spawn_mover_at(body, 0, origin, yaw).unwrap();
    scene.simulation_mut().player_body_mut(id).unwrap().mover = mover;
    let jumps: Vec<u32> = plan["jump_frames"].as_array().unwrap().iter()
        .map(|v| v.as_u64().unwrap() as u32).collect();
    let restore = plan["restore_walk_frame"].as_u64().unwrap() as u32;
    let end = plan["end_frame"].as_u64().unwrap() as u32;
    let mut activations = Vec::new();
    let mut samples = Vec::new();
    let mut jump_charge = 100.0_f64;
    let mut jumping = false;
    for step in 0..=end {
        tick += 1;
        if primal && step == 64 {
            scene.simulation_mut().player_body_mut(id).unwrap().runtime.as_mut().unwrap()
                .set_ult_charge_percent(100.).unwrap();
        }
        // Reset only after the complete previous jump, preserving script timers.
        if step == (if primal { 290 } else { 490 }) || step == restore - 5 {
            let mover = scene.player_spawn_mover_at(body, 0, origin, yaw).unwrap();
            scene.simulation_mut().player_body_mut(id).unwrap().mover = mover;
        }
        let jump = jumps.iter().any(|first| (*first..=*first+2).contains(&step));
        let buttons = if primal && (85..=87).contains(&step) { 32 } else if jump { 8 } else { 0 };
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        world.queue_commands(tick, &[Command {
            frame: tick, yaw, buttons,
            forward: if (restore..restore+25).contains(&step) { 127 } else { 0 },
            right: if (jumps[0]+10..jumps[0]+25).contains(&step) {127} else {0},
            ..Default::default()
        }]);
        world.advance_input(&mut scene, &viewer, RETAIL_QUANTA, 16).unwrap();
        let (room, query) = scene.bot_simulation();
        room.finish_tick(&query, tick, TICK_PERIOD * tick).unwrap();
        let actor = room.player_body_mut(id).unwrap();
        let pose = actor.mover.pose();
        let runtime = actor.runtime.as_mut().unwrap();
        if primal && step > 85 { jump_charge = jump_charge.min(runtime.ult_charge_percent()); }
        let snapshot = runtime.snapshot().unwrap();
        let leap = snapshot.instances.values().any(|i|i.graph==0x10a
            && i.states.get(&2).is_some_and(|s|s.active));
        if leap && !jumping {activations.push(step);}
        jumping = leap;
        let contacts: Vec<_> = actor.mover.debug_contact_normals(id.entity).map(|c|c.normal).collect();
        let active = snapshot.instances.iter().filter(|(_, i)| matches!(i.graph,0x109|0x10a))
            .map(|(&id,i)| (id,i.graph,i.states.iter().filter_map(|(&r,s)| s.active.then_some(r)).collect::<Vec<_>>(),format!("{:?}",i.variables)))
            .collect::<Vec<_>>();
        samples.push(json!({"frame":step,"position":pose.position,"velocity":pose.velocity,
            "flags":pose.flags,"contacts":contacts,"active":active,"diagnostics":format!("{:?}",snapshot.diagnostics)}));
        world.present(&scene, tick).unwrap();
        world.present_scene_scripts(&scene, tick).unwrap();
        let (_, sent) = transmit(&mut world, Some(scene.simulation_mut()), &mut egress,
            tick, tick-FIRST_TICK);
        transport_outcome(&mut world, &mut egress, sent.sequence, true);
        assert!(world.owner_script_fault.is_none(), "Winston fault at {step}");
    }
    json!({"primal":primal,"origin":origin,"yaw":yaw,"activations":activations,
        "charge_remaining":jump_charge,"samples":samples})
}

#[test]
#[ignore = "requires stock 104319 Practice Range, Jump Pack and Primal Rage graphs"]
fn prepared_winston_jump_pack_and_primal_recast_then_restore_movement() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/winston-jump-cycle-v1.json"
    )).unwrap();
    let normal = winston_cycle(false);
    let primal = winston_cycle(true);
    if let Some(path) = std::env::var_os("ORPHEUS_WINSTON_REPORT") {
        std::fs::write(path, serde_json::to_vec_pretty(&json!({"normal":normal,"primal":primal})).unwrap()).unwrap();
    }
    for (name, data) in [("normal", &normal), ("primal", &primal)] {
        let plan = &contract[name];
        let starts = data["activations"].as_array().unwrap();
        eprintln!("Winston {name}: activations={starts:?}, remaining Q={}", data["charge_remaining"]);
        assert_eq!(starts.len() as u64, plan["valid_jumps"].as_u64().unwrap(), "{name} jump admission");
        let samples = data["samples"].as_array().unwrap();
        for start in [plan["jump_frames"][0].as_u64().unwrap(), plan["jump_frames"][2].as_u64().unwrap()] {
            let baseline = samples[start as usize]["position"][1].as_f64().unwrap();
            let jump = &samples[start as usize..(start+110) as usize];
            let rise = jump.iter().map(|s|s["position"][1].as_f64().unwrap()-baseline).fold(0.0_f64,f64::max);
            let speed = jump.iter().map(|s|s["velocity"][1].as_f64().unwrap()).fold(0.0_f64,f64::max);
            eprintln!("Winston {name} jump{start}: rise={rise:.3}, peak up={speed:.3}");
            assert!(rise > contract["minimum_rise"].as_f64().unwrap(), "{name} jump {start} failed to lift");
            assert!(speed > contract["minimum_up_velocity"].as_f64().unwrap());
            assert!(jump[50..].iter().any(|s| s["flags"].as_u64().unwrap() & u64::from(crate::mover_posture::IN_AIR) == 0), "{name} jump did not land");
        }
        let air_start = plan["jump_frames"][0].as_u64().unwrap() as usize;
        let yaw = data["yaw"].as_f64().unwrap() * std::f64::consts::TAU / 65536.;
        let air_control = samples[air_start+10..air_start+30].iter().filter(|s|
            s["flags"].as_u64().unwrap() & u64::from(crate::mover_posture::IN_AIR) != 0)
            .map(|s| {
                let v: [f64;3] = serde_json::from_value(s["velocity"].clone()).unwrap();
                (v[0]*yaw.cos()-v[2]*yaw.sin()).abs()
            }).fold(0.0_f64,f64::max);
        assert!(air_control > contract["minimum_air_control_speed"].as_f64().unwrap(),
            "{name} lateral input had no airborne effect: {air_control}");
        let walk = plan["restore_walk_frame"].as_u64().unwrap() as usize + 20;
        let velocity: [f64;3] = serde_json::from_value(samples[walk]["velocity"].clone()).unwrap();
        assert!((velocity[0].hypot(velocity[2])-contract["normal_speed"].as_f64().unwrap()).abs()<0.05,
            "ordinary speed was not restored: {name} {velocity:?}");
    }
    assert!(primal["charge_remaining"].as_f64().unwrap()<1.);
}

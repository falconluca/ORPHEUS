use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[test]
#[ignore = "requires the build 104319 projectile, effects and Practice Range"]
fn prepared_ashe_dynamite_detonates_on_its_fuse_and_when_shot() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/projectile-fuse-and-burn-v1.json"
    )).unwrap();
    let path = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let schemas = Arc::new(Schemas::load(path.join("data/game_schemas_174.json")).unwrap());
    let assets = SceneAssets::load(&path).unwrap();
    for trigger in ["timer", "landed shot", "air shot"] {
        let scene = assets.prepare(GameMap::practice_range()).unwrap();
        let hero = assets.heroes().find_hero(case["hero"].as_str().unwrap()).unwrap().guid;
        let bot = |team| scene.simulation().bodies().unwrap()
            .find(|b| b.spawn.team == team && b.spawn.route.is_empty()).unwrap().entity;
        let (enemy, ally) = (bot(1), bot(0));
        let mut state = State::new(Arc::clone(&schemas), PatrolScript::load().unwrap());
        let ticket = state.open_match(MATCH, GameMap::practice_range(), player(),
            Some(WorldStart::new(scene, PlayerCard::default())), Duration::ZERO).unwrap().remove(0);
        let server = UdpSocket::bind(local()).unwrap();
        let mut client = Client::new(server.local_addr().unwrap(), &ticket);
        let setup = startup::join_observed(&mut state, &server, &mut client, &schemas, (ally, hero),
            &mut Default::default(), |_, _, _| {});
        let definition = case["definition"].as_u64().unwrap() as u32;
        let mut flight_at = None;
        let mut actor = None;
        let mut landing = None;
        let mut landed_at = None;
        let mut retired = false;
        let mut creates = BTreeSet::new();
        let mut script = false;
        let mut positions = 0;
        let mut position_history = BTreeMap::new();
        let mut dropped_position = false;
        let mut wire_states = BTreeSet::new();
        let mut callouts = BTreeSet::new();
        let mut before = [0.; 2];
        let mut damage = Vec::new();
        let mut last_hp = 0.;
        let mut shot_frame = None;
        let mut launch_yaw = -16384;
        if trigger == "air shot" {
            let scene = &mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
            let anchor = scene.simulation().bodies().unwrap().find(|bot| bot.entity == enemy).unwrap().position;
            let (yaw, direction) = crate::game_replication::tests::practice_observation::grounded_practice_lane(scene, anchor);
            launch_yaw = yaw;
            let template = scene.simulation().player_body_by_owner(player_entity(0)).unwrap().body_template;
            let mover = scene.player_spawn_mover_at(template, 0, anchor, yaw).unwrap();
            scene.simulation_mut().player_body_by_owner_mut(player_entity(0)).unwrap().mover = mover;
            for entity in [enemy, ally] {
                scene.simulation_mut().body_mut(entity).unwrap().position = crate::static_ray::along(anchor, direction, 20.);
            }
        }
        let initial_damage_credit = state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap()
            .scene.simulation_mut().scoreboard_mut().player(player_entity(0)).unwrap()
            .stats.value(crate::game_stats::HERO_DAMAGE);
        let launch_direction = crate::game_hitscan::direction_for_angles(launch_yaw, 0);
        for step in 1..=850 {
            let frame = setup.tick + step;
            let now = setup.now + Duration::from_micros(u64::from(step) * u64::from(RETAIL_QUANTA));
            let sim = state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene.simulation_mut();
            let active = sim.projectile_fuse_sample();
            if let Some((wire, p, landed)) = active {
                actor = Some(wire);
                let first = flight_at.is_none();
                flight_at.get_or_insert(step);
                if landed && landed_at.is_none() {
                    landed_at = Some(step);
                    landing = Some(p);
                }
                // Keep the two stationary targets at equal lateral distances from
                // the live trajectory so both see the same explosion.
                for (entity, offset) in [(enemy, 1.4), (ally, -1.4)] {
                    sim.body_mut(entity).unwrap().position = [
                        p[0] + launch_direction[2] * offset, p[1],
                        p[2] - launch_direction[0] * offset,
                    ];
                }
                if first {
                    let hp = sim.body_healths().unwrap();
                    before = [hp[&enemy], hp[&ally]];
                    last_hp = before[0];
                }
            } else if actor.is_some() { retired = true; }
            let mut angles = [launch_yaw, if trigger == "air shot" { -2000 } else { 4800 }];
            let mut buttons = if step == 85 {case["ability_button"].as_u64().unwrap() as u32} else {0};
            if let Some((_, p, landed)) = active.filter(|_| trigger != "timer") {
                let owner = sim.player_body_by_owner(player_entity(0)).unwrap();
                let eye = crate::game_combat::script_eye_position(hero, &owner.mover).unwrap();
                angles = crate::facing::angles([p[0]-eye[0],p[1]+0.05-eye[1],p[2]-eye[2]]).unwrap();
                if (trigger == "landed shot" && landed_at.is_some_and(|f| step == f+35))
                    || (trigger == "air shot" && !landed && step == flight_at.unwrap()+28)
                {
                    buttons = 1;
                    shot_frame = Some(step);
                }
            }
            client.send(ACK, command_batch_with_pitch(frame, 1, angles[0] as i16, angles[1] as i16, buttons, false));
            startup::receive_request(&mut state, &server, now);
            while state.advance_input(now).unwrap() {}
            let previous = state.clock.frame();
            state.tick(&server, now, 0).unwrap();
            let sim = state.rooms[&MATCH].world.as_ref().unwrap().scene.simulation();
            if let Some((_, point, _)) = sim.projectile_fuse_sample() {
                position_history.insert(state.clock.frame(), point);
            }
            if std::env::var_os("ORPHEUS_TRACE_PROJECTILE_VM").is_some() && landed_at.is_some_and(|f| matches!(step-f, 0|4|45|125|132|155)) {
                for (view, _) in sim.projectile_actor_projections() {
                    let snap = view.snapshot;
                    let sample = snap.instances.values().filter(|i| i.graph == 0x1502)
                        .map(|i| (i.variables.clone(),i.states.iter().filter_map(|(id,state)|state.active.then_some(*id)).collect::<Vec<_>>())).collect::<Vec<_>>();
                    eprintln!("frame {step} projectile {sample:?}, diag {:?}",snap.diagnostics.iter().take(18).collect::<Vec<_>>());
                }
            }
            if flight_at.is_some() {
                let hp = sim.body_healths().unwrap();
                if hp[&enemy] < last_hp - 0.01 {damage.push((step, last_hp - hp[&enemy]));}
                last_hp = hp[&enemy];
                assert_eq!(hp[&ally],before[1], "friendly damage at {step}");
            }
            if state.clock.frame() / SEND_EVERY == previous / SEND_EVERY {continue;}
            for &alias in &creates {
                if let Some(snapshot) = state.rooms[&MATCH].members[&ticket.conn].peer.as_ref()
                    .and_then(|peer| peer.world.acknowledged_scene_script(alias)) {
                    wire_states.extend(snapshot.instance_states(2).unwrap_or_default());
                    callouts.extend(snapshot.scene_action_positions(0x1502));
                }
            }
            let packet = client.receive();
            let records = world_records(&schemas, &packet);
            if !dropped_position && records.iter().any(|record| record.projectile_position.is_some()) {
                dropped_position = true;
                continue; // Receiver drops this packet; its reliable records must retry.
            }
            assert!(client.window.accept(packet.seq));
            for r in records {
                if r.definition == Some(definition) { creates.insert(r.entity); }
                if creates.contains(&r.entity) {
                    script |= r.script.is_some();
                    assert!(!r.movement, "grenade must use projectile channel, not character mover");
                    if r.operation != Some(1) {
                        if let Some((sample_frame, point)) = r.projectile_position {
                            assert!(sample_frame <= r.packet_frame);
                            if let Some(expected) = position_history.get(&sample_frame) {
                                assert!(point.into_iter().zip(*expected).all(|(a,b)| (f64::from(a)-b).abs() < 0.001),
                                    "visible projectile position {point:?} differs from blast source {expected:?}");
                            }
                            positions += 1;
                        }
                    }
                }
            }
        }
        eprintln!("dynamite trigger={trigger}, flight={flight_at:?}, states={wire_states:?} events={callouts:?}, landed={landed_at:?} at {landing:?}, shot={shot_frame:?}, retired={retired}, received={creates:X?} script={script}, hits {} first={:?} last={:?} total={:.2}",damage.len(),damage.first(),damage.last(),damage.iter().map(|v|v.1).sum::<f64>());
        assert!(flight_at.is_some() && retired && script && positions > 15 && dropped_position);
        assert!(actor.is_some_and(|wire| !creates.contains(&wire)), "VM actor must stay internal");
        assert!(creates.iter().all(|wire| (0xa010_0000..0xb000_0000).contains(wire)),
            "owner effects must bind native leased projectiles {creates:X?}");
        assert!(wire_states.contains(&23), "airborne burning fuse");
        if trigger != "air shot" { assert!(wire_states.contains(&22), "landed burning fuse"); }
        assert!(callouts.contains(&2) && callouts.contains(&44), "explosion presentation {callouts:?}");
        if trigger != "timer" { assert!(shot_frame.is_some(), "{trigger}"); }
        let (blast,amount) = *damage.first().expect("explosion damage");
        assert!((18.0..=52.0).contains(&amount));
        let expected = shot_frame.unwrap_or_else(|| landed_at.unwrap() + case["fuse_seconds"].as_u64().unwrap() as u32 * 1000 / 16);
        assert!(blast.abs_diff(expected) <= 5, "blast frame {blast}, expected {expected}");
        let credited = state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap()
            .scene.simulation_mut().scoreboard_mut().player(player_entity(0)).unwrap()
            .stats.value(crate::game_stats::HERO_DAMAGE) - initial_damage_credit;
        let total: f64 = damage.iter().map(|hit| hit.1).sum();
        assert!(credited + 0.01 >= total, "Ashe credited {credited} for {total} damage");
        let burn = &damage[1..];
        assert!((burn.iter().map(|v| v.1).sum::<f64>() - case["burn_damage"].as_f64().unwrap()).abs() < 1.);
        assert!(burn.last().unwrap().0.abs_diff(blast + case["burn_seconds"].as_u64().unwrap() as u32 * 1000 / 16) < 15);
    }
}

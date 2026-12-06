use super::*;
use crate::{commands::JUMP, game_clock::TICK_PERIOD};

fn contract() -> Json {
    serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/lucio-movement-v1.json"
    ))
    .unwrap()
}

fn place(scene: &mut PreparedScene, id: BodyId, team: u8, pos: [f64; 3], yaw: i32) {
    let template = scene.simulation().player_body(id).unwrap().body_template;
    let mover = scene
        .player_spawn_mover_at(template, team, pos, yaw)
        .unwrap();
    scene.simulation_mut().player_body_mut(id).unwrap().mover = mover;
}

#[test]
#[ignore = "requires the prepared 104319 Sound Barrier and Practice Range"]
fn prepared_sound_barrier_grants_and_expires_on_nearby_allies() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/sound-barrier-v1.json"
    ))
    .unwrap();
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = scene.heroes().find_hero("Lúcio").unwrap().guid;
    let card = PlayerCard::default();
    let viewers = std::array::from_fn::<_, 2, _>(|i| PlayerAppearance {
        entity: crate::game_service::player_entity(i),
        slot: i as i8,
        team: 0,
        card: &card,
    });
    let (mut peers, ids, mut tick) =
        select_practice_peers(&mut scene, &viewers, [hero, crate::game_heroes::SOLDIER]);
    let [x, y, z] = scene
        .simulation()
        .player_body(ids[0])
        .unwrap()
        .mover
        .pose()
        .position;
    let close = case["close_distance"].as_f64().unwrap();
    let far = case["outside_distance"].as_f64().unwrap();
    place(&mut scene, ids[1], 0, [x - close, y, z], -16384);
    let mut allies = scene
        .simulation()
        .bodies()
        .unwrap()
        .filter(|b| b.spawn.team == 0)
        .map(|b| (b.spawn.route.is_empty(), b.entity))
        .collect::<Vec<_>>();
    allies.sort_by_key(|(still, _)| !still);
    let near_bot = allies[0].1;
    let far_bot = allies[1].1;
    let enemy = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|b| b.spawn.team == 1 && b.spawn.route.is_empty())
        .unwrap()
        .entity;
    for (wire, location) in [
        (near_bot, [x - close, y, z + 1.]),
        (far_bot, [x - far, y, z]),
        (enemy, [x - close, y, z - 1.]),
    ] {
        scene.simulation_mut().body_mut(wire).unwrap().position = location;
    }
    let totals = |room: &crate::game_combat::RoomSimulation| {
        let bots = room.body_healths().unwrap();
        let [owner, ally] = ids.map(|id| {
            room.player_body(id)
                .unwrap()
                .runtime
                .as_ref()
                .unwrap()
                .vitals()
                .unwrap()
                .total()
        });
        [owner, ally, bots[&near_bot], bots[&far_bot], bots[&enemy]]
    };
    let baseline = totals(scene.simulation());
    let mut peak = [0.0_f64; 5];
    let mut samples = Vec::new();
    let mut active_window = None;
    for step in 0..=550 {
        tick += 1;
        if step == 64 {
            scene
                .simulation_mut()
                .player_body_mut(ids[0])
                .unwrap()
                .runtime
                .as_mut()
                .unwrap()
                .set_ult_charge_percent(100.0)
                .unwrap();
        }
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        for (idx, (world, _)) in peers.iter_mut().enumerate() {
            world.queue_commands(
                tick,
                &[Command {
                    frame: tick,
                    yaw: -16384,
                    buttons: if idx == 0 && (85..=89).contains(&step) {
                        32
                    } else {
                        0
                    },
                    ..Default::default()
                }],
            );
            world
                .advance_input(&mut scene, &viewers[idx], RETAIL_QUANTA, 16)
                .unwrap();
            assert!(world.owner_script_fault.is_none());
        }
        let (room, queries) = scene.bot_simulation();
        room.finish_tick(&queries, tick, tick * TICK_PERIOD)
            .unwrap();
        let hp = totals(room);
        let extra: [f64; 5] = std::array::from_fn(|i| hp[i] - baseline[i]);
        if extra[0] > 0.0 {
            if active_window.is_none() {
                let caster = room.player_body(ids[0]).unwrap().mover.pose().position;
                let radius = case["radius"].as_f64().unwrap();
                for (wire, in_range) in [(near_bot, true), (far_bot, false), (enemy, true)] {
                    let bot = room.bodies().unwrap().find(|b| b.entity == wire).unwrap();
                    let distance = (bot.position[0] - caster[0]).hypot(bot.position[2] - caster[2]);
                    assert_eq!(distance <= radius, in_range);
                }
            }
            let (_, last) = active_window.get_or_insert((step, step));
            *last = step;
        }
        for i in 0..5 {
            peak[i] = peak[i].max(extra[i]);
        }
        if matches!(step, 84 | 145 | 220 | 300 | 440 | 550) {
            samples.push(extra);
        }
    }
    eprintln!(
        "Sound Barrier bonus [caster, allied player, allied bot, distant ally, enemy]: peak {peak:?}, samples {samples:?}, active ticks {active_window:?}"
    );
    let bonus = case["maximum_bonus"].as_f64().unwrap();
    assert!(peak[..3].iter().all(|amount| (amount - bonus).abs() <= 3.0));
    assert_eq!(&peak[3..], &[0., 0.]);
    for i in 0..3 {
        assert!(samples[2][i] > samples[3][i] && samples[3][i] > 0.);
    }
    assert_eq!(samples.last().unwrap(), &[0.; 5]);
    let (first, last) = active_window.unwrap();
    let seconds = f64::from(last - first + 1) * TICK_PERIOD.as_secs_f64();
    assert!((seconds - case["duration_seconds"].as_f64().unwrap()).abs() < 0.1);
}

#[test]
#[ignore = "requires the prepared 104319 hero graphs and Practice Range"]
fn prepared_lucio_crossfade_and_amp_change_owner_and_ally_running_speed() {
    let case = contract();
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let lucio = scene
        .heroes()
        .find_hero(case["hero"].as_str().unwrap())
        .unwrap()
        .guid;
    let teams = [0, 0, 1];
    let card = PlayerCard::default();
    let viewers = std::array::from_fn::<_, 3, _>(|i| PlayerAppearance {
        entity: crate::game_service::player_entity(i),
        slot: i8::from(i == 1),
        team: teams[i],
        card: &card,
    });
    let (mut peers, bodies, mut tick) = select_practice_peers(
        &mut scene,
        &viewers,
        [
            lucio,
            crate::game_heroes::SOLDIER,
            crate::game_heroes::SOLDIER,
        ],
    );
    let [x, y, z] = scene
        .simulation()
        .player_body(bodies[0])
        .unwrap()
        .mover
        .pose()
        .position;
    for (i, dx) in [0.0, 2.0, -2.0].into_iter().enumerate() {
        place(&mut scene, bodies[i], teams[i], [x + dx, y, z], 0);
    }
    let mut samples = Vec::new();
    let windows = [80, 155, 245, 349, 549, 625, 706];
    for step in 0..=706 {
        tick += 1;
        if step == 550 {
            let far: [f64; 3] = serde_json::from_value(case["wall_lane"]["feet"].clone()).unwrap();
            assert!((far[0] - x).hypot(far[2] - z) > 20.0);
            place(&mut scene, bodies[0], teams[0], far, 0);
        } else if step == 638 {
            place(&mut scene, bodies[0], teams[0], [x, y, z], 0);
        }
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        let buttons = match step {
            100 | 185 => 8,
            285 => 16,
            _ => 0,
        };
        let window = windows
            .into_iter()
            .position(|end| (end - 18..=end).contains(&step));
        for i in 0..3 {
            let (world, _) = &mut peers[i];
            world.queue_commands(
                tick,
                &[Command {
                    frame: tick,
                    yaw: if window.is_some_and(|n| n % 2 == 0) {
                        0x8000
                    } else {
                        0
                    },
                    forward: if window.is_some() && !(i == 0 && window == Some(5)) {
                        127
                    } else {
                        0
                    },
                    buttons: if i == 0 { buttons } else { 0 },
                    ..Default::default()
                }],
            );
            world
                .advance_input(&mut scene, &viewers[i], RETAIL_QUANTA, 16)
                .unwrap();
            assert!(world.owner_script_fault.is_none());
        }
        let (room, queries) = scene.bot_simulation();
        room.finish_tick(&queries, tick, tick * TICK_PERIOD)
            .unwrap();
        if windows.contains(&step) {
            let speeds = bodies.map(|id| {
                let pose = scene.simulation().player_body(id).unwrap().mover.pose();
                pose.velocity[0].hypot(pose.velocity[2])
            });
            samples.push(speeds);
        }
    }
    eprintln!("running speeds [owner, ally, enemy]: {samples:?}");
    let base = case["ordinary_speed"].as_f64().unwrap();
    let song = case["speed_song_bonus"].as_f64().unwrap();
    let amp = case["amplified_bonus"].as_f64().unwrap();
    let song_speed = base * (1.0 + song);
    let amp_speed = base * (1.0 + amp);
    for (speeds, [caster, ally]) in samples.into_iter().zip([
        [song_speed; 2],
        [base; 2],
        [song_speed; 2],
        [amp_speed; 2],
        [song_speed; 2],
        [0.0, base],
        [song_speed; 2],
    ]) {
        for (actual, wanted) in speeds.into_iter().zip([caster, ally, base]) {
            assert!(
                (actual - wanted).abs() < 0.08,
                "measured {actual}, expected {wanted}"
            );
        }
    }
}

#[test]
#[ignore = "requires the prepared 104319 wall controller and Practice Range geometry"]
fn prepared_lucio_wall_ride_and_release() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let case = contract();
    let lane = &case["wall_lane"];
    let start: [f64; 3] = serde_json::from_value(lane["feet"].clone()).unwrap();
    let tangent: [f64; 3] = serde_json::from_value(lane["tangent"].clone()).unwrap();
    let normal: [f64; 3] = serde_json::from_value(lane["outward"].clone()).unwrap();
    let yaw = (tangent[0].atan2(tangent[2]) * 65536.0 / std::f64::consts::TAU).round() as i32;
    let mut results = Vec::new();
    for (offset, jump) in [(0.0, true), (2.4, true), (0.0, false)] {
        let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
        let lucio = scene
            .heroes()
            .find_hero(case["hero"].as_str().unwrap())
            .unwrap()
            .guid;
        let viewer = PlayerAppearance {
            entity: OWNER,
            slot: 0,
            team: 0,
            card: &PlayerCard::default(),
        };
        let (mut world, id, mut tick) =
            select_practice_hero(&mut scene, &viewer, lucio, &mut GameEgress::default());
        let pos = [
            start[0] + normal[0] * offset,
            start[1],
            start[2] + normal[2] * offset,
        ];
        place(&mut scene, id, 0, pos, yaw);
        let (_, q) = scene.bot_simulation();
        assert_eq!(
            q.combat_wall([pos[0], pos[1] + 1., pos[2]], normal.map(|v| -v), 0.65)
                .unwrap()
                .is_some(),
            offset == 0.
        );
        let mut contact_frames = 0;
        let mut distance = 0.;
        let mut peak_after_release = 0.0_f64;
        let mut riding_speed = 0.;
        let mut last_position: Option<[f64; 3]> = None;
        let mut start_y = 0.;
        let mut rise = 0.0_f64;
        const PRESS: u32 = 80;
        const RELEASE: u32 = 109;
        for step in 0..172 {
            tick += 1;
            scene.simulation_mut().prepare_movement_frame(tick).unwrap();
            scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
            let input = Command {
                frame: tick,
                yaw,
                forward: if step >= 70 { 127 } else { 0 },
                buttons: if jump && (PRESS..RELEASE).contains(&step) {
                    JUMP
                } else {
                    0
                },
                ..Default::default()
            };
            world.queue_commands(tick, &[input]);
            world
                .advance_input(&mut scene, &viewer, RETAIL_QUANTA, 16)
                .unwrap();
            let (room, queries) = scene.bot_simulation();
            room.finish_tick(&queries, tick, tick * TICK_PERIOD)
                .unwrap();
            let body = scene.simulation().player_body(id).unwrap();
            let pose = body.mover.pose();
            let snapshot = body.runtime.as_ref().unwrap().snapshot().unwrap();
            let touching = snapshot.variables.get(&1204) == Some(&ScriptValue::Bool(true));
            if step == PRESS - 1 {
                start_y = pose.position[1];
            }
            if touching {
                assert!((PRESS..RELEASE).contains(&step));
                assert_ne!(pose.flags & crate::mover_posture::IN_AIR, 0);
                contact_frames += 1;
                rise = rise.max(pose.position[1] - start_y);
                if let Some([x, _, z]) = last_position {
                    distance +=
                        (pose.position[0] - x) * tangent[0] + (pose.position[2] - z) * tangent[2];
                }
            }
            if step == RELEASE - 1 {
                riding_speed = pose.velocity[0].hypot(pose.velocity[2]);
            }
            if (RELEASE + 1..=RELEASE + 5).contains(&step) {
                peak_after_release =
                    peak_after_release.max(pose.velocity[0].hypot(pose.velocity[2]));
            }
            assert!(world.owner_script_fault.is_none());
            last_position = Some(pose.position);
        }
        results.push((
            contact_frames,
            distance,
            rise,
            riding_speed,
            peak_after_release,
        ));
    }
    eprintln!(
        "wall [contact ticks, travel, rise, horizontal speed before/after release]: {results:?}"
    );
    let (frames, distance, rise, attached, released) = results[0];
    assert!(frames >= 24 && distance > 3.0 && rise > 0.8);
    assert!(
        released > attached + 1.5,
        "missing stock wall jump: {attached} -> {released}"
    );
    for &(frames, _, _, before, after) in &results[1..] {
        assert_eq!(frames, 0);
        assert!(after < before + 0.5);
        assert!(attached > before + 1.0);
    }
}

use super::*;
use crate::{game_clock::TICK_PERIOD, vitals::Death};

#[test]
#[ignore = "requires the prepared 104319 Nano Boost, recipients and Practice Range"]
fn prepared_nano_input_heals_and_boosts_a_friendly_player() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/practice-nano-boost-v1.json"
    ))
    .unwrap();
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let ana = scene.heroes().find_hero("Ana").unwrap().guid;
    let ally_hero = scene
        .heroes()
        .find_hero(contract["ally"].as_str().unwrap())
        .unwrap()
        .guid;
    let graph = contract["recipient_graph"].as_u64().unwrap() as u32;
    let card = PlayerCard::default();
    let viewers = [0_i8, 1].map(|slot| PlayerAppearance {
        entity: crate::game_service::player_entity(slot as usize),
        team: 0,
        slot,
        card: &card,
    });
    let (mut peers, ids, mut tick) = select_practice_peers(&mut scene, &viewers, [ana, ally_hero]);
    let (enemy, anchor) = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|b| b.spawn.team == 1 && b.spawn.route.is_empty())
        .map(|b| (b.entity, b.position))
        .unwrap();
    let (yaw, forward) = grounded_practice_lane(&mut scene, anchor);
    let distance = contract["ally_distance_metres"].as_f64().unwrap();
    for (i, offset) in [0., distance].into_iter().enumerate() {
        let template = scene
            .simulation()
            .player_body(ids[i])
            .unwrap()
            .body_template;
        let pos = crate::static_ray::along(anchor, forward, offset);
        let mover = scene.player_spawn_mover_at(template, 0, pos, yaw).unwrap();
        scene
            .simulation_mut()
            .player_body_mut(ids[i])
            .unwrap()
            .mover = mover;
    }
    scene.simulation_mut().body_mut(enemy).unwrap().position = [
        anchor[0] + 2. * forward[2],
        anchor[1],
        anchor[2] - 2. * forward[0],
    ];
    let start_health = contract["wounded_health"].as_f64().unwrap();
    let expected_health = start_health + contract["instant_heal"].as_f64().unwrap();
    let bonus = (
        contract["outgoing_multiplier"].as_f64().unwrap(),
        contract["incoming_multiplier"].as_f64().unwrap(),
    );
    let expected_ticks = contract["duration_seconds"].as_u64().unwrap() * 1000 / 16;
    let mut charged_minimum = 100.0_f64;
    let mut healed = 0.0_f64;
    let mut boosted = Vec::new();
    let mut received = false;
    for frame in 0..780 {
        tick += 1;
        if frame == 55 {
            let room = scene.simulation_mut();
            let total = room.player_body(ids[1]).unwrap().vitals().unwrap().total();
            assert!(total > expected_health);
            room.damage_player_body_by_wire(
                ids[1],
                total - start_health,
                Death {
                    time: (tick * TICK_PERIOD).as_secs_f64(),
                    frame: tick,
                    killer: enemy,
                },
                None,
            )
            .unwrap();
            room.player_body_mut(ids[0])
                .unwrap()
                .runtime
                .as_mut()
                .unwrap()
                .set_ult_charge_percent(100.)
                .unwrap();
        }
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        for (i, (world, _)) in peers.iter_mut().enumerate() {
            world.queue_commands(
                tick,
                &[Command {
                    frame: tick,
                    yaw,
                    pitch: if i == 0 && frame < 125 { -16000 } else { 0 },
                    buttons: if i == 0 && matches!(frame, 80 | 92 | 170 | 180 | 195) {
                        32
                    } else {
                        0
                    },
                    ..Default::default()
                }],
            );
            world
                .advance_input(&mut scene, &viewers[i], RETAIL_QUANTA, 16)
                .unwrap();
        }
        let (room, queries) = scene.bot_simulation();
        room.finish_tick(&queries, tick, tick * TICK_PERIOD)
            .unwrap();
        if std::env::var_os("ORPHEUS_NANO_TRACE").is_some() && matches!(frame, 80 | 170 | 171 | 195) {
            if let Some(snap) = room.player_body(ids[0]).unwrap().runtime.as_ref().and_then(|r| r.snapshot()) {
                for inst in snap.instances.values().filter(|inst| inst.graph == 0x0b9e) {
                    let reads = [9602, 1691, 2172, 375, 8070].map(|v| (v, inst.variables.get(&v), snap.variables.get(&v)));
                    let active: Vec<_> = inst.states.iter().filter(|(_, s)| s.active).map(|(i, _)| i).collect();
                    eprintln!("Nano {frame} active {active:?}, values {reads:?}");
                }
            }
        }
        let charge = room
            .player_body(ids[0])
            .unwrap()
            .runtime
            .as_ref()
            .unwrap()
            .ult_charge_percent();
        let hp = room.player_body(ids[1]).unwrap().vitals().unwrap().total();
        let (outgoing, incoming, ..) = room.actor_combat_modifiers(ids[1].entity);
        let (enemy_out, enemy_in, ..) = room.actor_combat_modifiers(enemy);
        let (self_out, self_in, ..) = room.actor_combat_modifiers(ids[0].entity);
        assert_eq!((enemy_out, enemy_in, self_out, self_in), (1., 1., 1., 1.));
        if (55..170).contains(&frame) {
            assert_eq!(
                (charge, hp, outgoing, incoming),
                (100., start_health, 1., 1.),
                "aim with no friendly target, frame {frame}"
            );
        }
        if frame >= 170 {
            charged_minimum = charged_minimum.min(charge);
            healed = healed.max(hp);
            if (outgoing, incoming) == bonus {
                boosted.push(frame);
            } else {
                assert_eq!(
                    (outgoing, incoming),
                    (1., 1.),
                    "partial modifier at {frame}"
                );
            }
        }
        for (i, (world, egress)) in peers.iter_mut().enumerate() {
            world.present(&scene, tick).unwrap();
            world.present_scene_scripts(&scene, tick).unwrap();
            let (_, sent) = transmit(
                world,
                Some(scene.simulation_mut()),
                egress,
                tick,
                tick - FIRST_TICK,
            );
            transport_outcome(world, egress, sent.sequence, true);
            assert!(
                world.owner_script_fault.is_none(),
                "peer {i} frame {frame}: {:?}",
                world.owner_script_fault.as_ref().map(|f| &f.error)
            );
            if i == 1 {
                received |= world
                    .body_script
                    .as_ref()
                    .and_then(|body| body.stream.base())
                    .is_some_and(|(_, s)| s.has_graph(graph));
            }
        }
    }
    eprintln!(
        "Nano Boost charge {charged_minimum:.1}%, friendly health {start_health} -> {healed:.0}, modifiers {bonus:?} on frames {:?}..{:?}, recipient received {received}",
        boosted.first(),
        boosted.last()
    );
    assert!(charged_minimum < 1.0 && received);
    assert_eq!(healed, expected_health);
    assert!(boosted.first().is_some_and(|f| (170..228).contains(f)));
    assert!((boosted.len() as i64 - expected_ticks as i64).abs() <= 3);
    assert_eq!(
        boosted.last().unwrap() - boosted.first().unwrap() + 1,
        boosted.len() as u32
    );
}

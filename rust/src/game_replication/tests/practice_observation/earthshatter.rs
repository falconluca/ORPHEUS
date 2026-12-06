use super::*;
use crate::game_clock::TICK_PERIOD;
use std::collections::BTreeSet;

#[test]
#[ignore = "requires the prepared 104319 Practice Range and recipient animation graphs"]
fn prepared_earthshatter_knocks_down_enemies_and_restores_movement() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/reinhardt-earthshatter-wave-v1.json"
    ))
    .unwrap();
    let expected = &contract["expected"];
    let recipient_graph = expected["recipient_graph"].as_u64().unwrap() as u32;
    let reaction: [u16; 3] = serde_json::from_value(expected["reaction_states"].clone()).unwrap();
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = scene.heroes().find_hero("Reinhardt").unwrap().guid;
    let card = PlayerCard::default();
    let viewers = [0_u8, 1].map(|team| PlayerAppearance {
        entity: crate::game_service::player_entity(usize::from(team)),
        slot: 0,
        team,
        card: &card,
    });
    let (mut peers, bodies, mut tick) =
        select_practice_peers(&mut scene, &viewers, [hero, crate::game_heroes::SOLDIER]);
    // Choose an open, grounded lane at a stationary enemy's normal combat position.
    let bot = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|bot| bot.spawn.team == 1 && bot.spawn.route.is_empty())
        .unwrap();
    let (enemy, anchor) = (bot.entity, bot.position);
    let ally = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|bot| bot.spawn.team == 0 && bot.spawn.route.is_empty())
        .unwrap()
        .entity;
    let (yaw, direction) = grounded_practice_lane(&mut scene, anchor);
    let spot = |d| crate::static_ray::along(anchor, direction, d);
    for (i, d) in [0., 10.].into_iter().enumerate() {
        let template = scene
            .simulation()
            .player_body(bodies[i])
            .unwrap()
            .body_template;
        let mover = scene
            .player_spawn_mover_at(template, viewers[i].team, spot(d), yaw)
            .unwrap();
        scene
            .simulation_mut()
            .player_body_mut(bodies[i])
            .unwrap()
            .mover = mover;
    }
    scene.simulation_mut().body_mut(enemy).unwrap().position = spot(7.);
    let [x, y, z] = spot(6.);
    scene.simulation_mut().body_mut(ally).unwrap().position =
        [x + 0.8 * direction[2], y, z - 0.8 * direction[0]];
    let initial = scene.simulation().body_healths().unwrap();
    let mut held = [Vec::new(), Vec::new()];
    let mut bot_states = BTreeSet::new();
    let mut owner_states = BTreeSet::new();
    let mut speed_during = 0.0_f64;
    let mut speed_after = 0.0_f64;
    for step in 0..370 {
        tick += 1;
        if step == 55 {
            scene
                .simulation_mut()
                .player_body_mut(bodies[0])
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
                    buttons: if i == 0 && step == 60 { 32 } else { 0 },
                    forward: if i == 1 && ((150..170).contains(&step) || (320..341).contains(&step))
                    {
                        127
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
        let bot = room.bodies().unwrap().find(|b| b.entity == enemy).unwrap();
        if bot.is_stunned(tick) {
            held[0].push(step);
        }
        assert!(
            !room
                .bodies()
                .unwrap()
                .find(|b| b.entity == ally)
                .unwrap()
                .is_stunned(tick)
        );
        let player = room.player_body(bodies[1]).unwrap();
        if player.mover.is_stunned() {
            held[1].push(step);
        }
        let pose = player.mover.pose();
        let speed = pose.velocity[0].hypot(pose.velocity[2]);
        if (154..169).contains(&step) {
            speed_during = speed_during.max(speed);
        }
        if (324..341).contains(&step) {
            speed_after = speed_after.max(speed);
        }
        for (i, (world, egress)) in peers.iter_mut().enumerate() {
            world.present(&scene, tick).unwrap();
            world.present_scene_scripts(&scene, tick).unwrap();
            world.present_bot_controllers(&scene).unwrap();
            let (_, sent) = transmit(
                world,
                Some(scene.simulation_mut()),
                egress,
                tick,
                tick - FIRST_TICK,
            );
            transport_outcome(world, egress, sent.sequence, true);
            assert!(world.owner_script_fault.is_none());
            let received = if i == 0 {
                world
                    .scene_views
                    .get(&enemy)
                    .and_then(|stream| stream.base())
            } else {
                world
                    .body_script
                    .as_ref()
                    .and_then(|script| script.stream.base())
            };
            if let Some((_, snap)) = received {
                let states = if i == 0 {
                    &mut bot_states
                } else {
                    &mut owner_states
                };
                for inst in snap
                    .instances
                    .values()
                    .filter(|v| v.graph == recipient_graph)
                {
                    for (&raw, _) in inst.states.iter().filter(|(_, state)| state.active) {
                        states.insert(raw);
                        assert!(
                            step < 320 || !reaction[..2].contains(&raw),
                            "prone state {raw} held at {step}"
                        );
                    }
                }
            }
        }
    }
    let latest = scene.simulation().body_healths().unwrap();
    let windows = held.map(|v| (v.first().copied(), v.last().copied(), v.len()));
    eprintln!(
        "Earthshatter enemy health {} -> {}, stun [bot,player] {windows:?}, movement {speed_during:.2} -> {speed_after:.2}, observer states {bot_states:?}, recipient states {owner_states:?}",
        initial[&enemy], latest[&enemy]
    );
    assert_eq!(
        initial[&enemy] - latest[&enemy],
        expected["base_damage"].as_f64().unwrap()
    );
    assert_eq!(initial[&ally], latest[&ally]);
    let duration = (expected["knockdown_seconds"].as_f64().unwrap() / TICK_PERIOD.as_secs_f64())
        .ceil() as usize;
    for (first, last, n) in windows {
        assert!(
            first.is_some_and(|t| t > 60)
                && last.is_some_and(|t| t < 320)
                && n == duration
                && last
                    .zip(first)
                    .is_some_and(|(end, start)| (end - start + 1) as usize == n),
            "stun window {first:?}..{last:?} for {n} frames"
        );
    }
    assert!(speed_during < 0.1 && speed_after > 5.0);
    for state in reaction {
        assert!(
            owner_states.contains(&state) && bot_states.contains(&state),
            "missing state {state}"
        );
    }
}

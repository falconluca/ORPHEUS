use super::*;
use crate::{game_clock::TICK_PERIOD, vitals::PoolKind};

#[test]
#[ignore = "requires the prepared 104319 EMP, recipient and Practice Range assets"]
fn prepared_emp_disables_an_enemy_ability_until_recovery() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/practice-emp-v1.json"
    ))
    .unwrap();
    let cast = case["cast_frame"].as_u64().unwrap() as u32;
    let during = case["sprint_attempt_while_hacked"].as_u64().unwrap() as u32;
    let after = case["sprint_attempt_after_recovery"].as_u64().unwrap() as u32;
    let hack_state = case["ability_lock_state"].as_u64().unwrap() as u16;
    let graph = case["recipient_graph"].as_u64().unwrap() as u32;
    let distance = case["target_distance_metres"].as_f64().unwrap();
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let sombra = scene.heroes().find_hero("Sombra").unwrap().guid;
    let zenyatta = scene.heroes().find_hero("Zenyatta").unwrap().guid;
    let card = PlayerCard::default();
    let viewers = std::array::from_fn::<_, 3, _>(|i| PlayerAppearance {
        entity: crate::game_service::player_entity(i),
        slot: i8::from(i == 2),
        team: u8::from(i != 0),
        card: &card,
    });
    let (mut peers, ids, mut tick) = select_practice_peers(
        &mut scene,
        &viewers,
        [sombra, crate::game_heroes::SOLDIER, zenyatta],
    );
    let [friendly, enemy] = [0_u8, 1].map(|team| {
        scene
            .simulation()
            .bodies()
            .unwrap()
            .find(|bot| bot.spawn.team == team && bot.spawn.route.is_empty())
            .unwrap()
            .entity
    });
    let anchor = scene.simulation_mut().body_mut(enemy).unwrap().position;
    let (yaw, direction) = grounded_practice_lane(&mut scene, anchor);
    let spot = |distance| crate::static_ray::along(anchor, direction, distance);
    for (i, offset) in [0., distance, 11.].into_iter().enumerate() {
        let template = scene
            .simulation()
            .player_body(ids[i])
            .unwrap()
            .body_template;
        let feet = spot(offset);
        let mover = scene
            .player_spawn_mover_at(template, viewers[i].team, feet, yaw)
            .unwrap();
        scene
            .simulation_mut()
            .player_body_mut(ids[i])
            .unwrap()
            .mover = mover;
    }
    let side = [direction[2], 0., -direction[0]];
    scene.simulation_mut().body_mut(enemy).unwrap().position =
        crate::static_ray::along(spot(6.), side, 1.25);
    scene.simulation_mut().body_mut(friendly).unwrap().position =
        crate::static_ray::along(spot(8.), side, -1.25);
    let target_pools = |room: &crate::game_combat::RoomSimulation| {
        let soldier = room.player_body(ids[1]).unwrap().vitals().unwrap();
        let zen = room.player_body(ids[2]).unwrap().vitals().unwrap();
        [
            soldier.amount(Some(PoolKind::Health), false),
            zen.amount(Some(PoolKind::Health), false),
            zen.amount(Some(PoolKind::Shields), false),
        ]
    };
    let mut initial_pools = [0.; 3];
    let mut minimum_pools = [f64::INFINITY; 3];
    let mut hack_frames = Vec::new();
    let mut speeds = [0.0_f64; 3];
    let attempts = [25, during, after];
    let mut bot_received = false;
    let mut minimum_charge = 100.0_f64;
    for step in 0..after + 128 {
        tick += 1;
        if step + 20 == cast {
            scene
                .simulation_mut()
                .player_body_mut(ids[0])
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
            let running = i == 1
                && attempts
                    .iter()
                    .any(|&start| (start..start + 20).contains(&step));
            let buttons = if i == 0 && step == cast {
                32
            } else if running {
                8
            } else {
                0
            };
            world.queue_commands(
                tick,
                &[Command {
                    frame: tick,
                    yaw,
                    forward: if running { 127 } else { 0 },
                    buttons,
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
        if step + 1 == cast {
            initial_pools = target_pools(room);
        }
        if step >= cast {
            // The recovery Sprint can enter ordinary training-bot fire.
            // Measure EMP pools through the full effect and recovery interval,
            // before that independent movement control begins.
            if step < after {
                for (minimum, amount) in minimum_pools.iter_mut().zip(target_pools(room)) {
                    *minimum = minimum.min(amount);
                }
            }
            minimum_charge = minimum_charge.min(
                room.player_body(ids[0])
                    .unwrap()
                    .runtime
                    .as_ref()
                    .unwrap()
                    .ult_charge_percent(),
            );
        }
        let velocity = room.player_body(ids[1]).unwrap().mover.pose().velocity;
        for (i, start) in attempts.into_iter().enumerate() {
            if (start + 7..start + 20).contains(&step) {
                speeds[i] = speeds[i].max(velocity[0].hypot(velocity[2]));
            }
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
            assert!(
                world.owner_script_fault.is_none(),
                "peer {i} frame {step}, pools {initial_pools:?} to {minimum_pools:?}: {:?}",
                world.owner_script_fault.as_ref().map(|fault| &fault.error)
            );
            let received = if i == 0 {
                assert!(
                    !world
                        .scene_views
                        .get(&friendly)
                        .and_then(|stream| stream.base())
                        .is_some_and(|(_, snap)| snap.has_graph(graph))
                );
                world
                    .scene_views
                    .get(&enemy)
                    .and_then(|stream| stream.base())
            } else {
                world
                    .body_script
                    .as_ref()
                    .and_then(|body| body.stream.base())
            };
            if let Some((_, snap)) = received {
                if i == 0 {
                    bot_received |= snap.has_graph(graph);
                } else if i == 1
                    && snap.instances.values().any(|inst| {
                        inst.graph == graph
                            && inst
                                .states
                                .get(&hack_state)
                                .is_some_and(|state| state.active)
                    })
                {
                    hack_frames.push(step);
                }
            }
        }
    }
    eprintln!(
        "EMP charge {minimum_charge:.1}, opposing bot received {bot_received}, player hack {:?}-{:?}, Sprint [before, during, after] {speeds:?}, [Soldier health, Zen health, Zen shield] {initial_pools:?} to {minimum_pools:?}",
        hack_frames.first(),
        hack_frames.last()
    );
    assert!(minimum_charge < 1.0 && bot_received);
    assert!(initial_pools.iter().all(|&v| v > 0.));
    assert_eq!(initial_pools[..2], minimum_pools[..2]);
    assert_eq!(minimum_pools[2], 0.);
    assert!(hack_frames.contains(&during) && !hack_frames.contains(&after));
    assert!((hack_frames.len() as i32 - (5_000 / 16)).abs() <= 2);
    assert!(speeds[0] > 7.0 && speeds[2] > 7.0);
    assert!((speeds[0] - speeds[2]).abs() < 0.1 && (speeds[1] - 5.5).abs() < 0.1);
}

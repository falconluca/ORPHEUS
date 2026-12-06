use super::*;
use crate::{game_clock::TICK_PERIOD, game_instance::TeamMemberCounts, vitals::Death};

#[test]
#[ignore = "requires the build 104319 stock hero graphs and Practice Range geometry"]
fn prepared_ultimates_use_a_player_target_or_confirmed_ground_placement() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let card = PlayerCard::default();
    let mut pending = Vec::new();
    for (name, target_team, ground) in [
        ("Ana", 0u8, false),
        ("Echo", 1, false),
        ("Baptiste", 0, true),
        ("Symmetra", 0, true),
        ("Doomfist", 0, true),
    ] {
        let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
        let caster = scene.heroes().find_hero(name).unwrap().guid;
        let teams = [0, target_team];
        scene
            .simulation_mut()
            .set_team_member_counts(TeamMemberCounts::from_teams(false, teams));
        let viewers = std::array::from_fn::<_, 2, _>(|i| PlayerAppearance {
            entity: crate::game_service::player_entity(i),
            slot: if i == 1 && target_team == 0 { 1 } else { 0 },
            team: teams[i],
            card: &card,
        });
        let mut peers = viewers
            .each_ref()
            .map(|viewer| (WorldDelivery::new(viewer.entity), GameEgress::default()));
        let mut tick = FIRST_TICK;
        let bodies = std::array::from_fn::<_, 2, _>(|i| {
            let (world, egress) = &mut peers[i];
            let viewer = &viewers[i];
            world.start(&scene, viewer, tick).unwrap();
            assert!(
                deliver_until(world, &mut scene, egress, &mut tick, controller_acked),
                "{name} controller {i}"
            );
            scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
            let chosen = [caster, crate::game_heroes::SOLDIER][i];
            world.queue_game_message(
                scene.heroes(),
                tick,
                tick * TICK_PERIOD,
                pick_hero(viewer.entity, chosen),
            );
            world
                .advance_input(&mut scene, viewer, RETAIL_QUANTA, 8)
                .unwrap();
            assert!(
                deliver_until(world, &mut scene, egress, &mut tick, possession_acked),
                "{name} possession {i}"
            );
            world.active_body_id().unwrap()
        });
        let [x, y, z] = scene
            .simulation_mut()
            .body_mut(crate::game_bots::BOT_ENTITY + 7)
            .unwrap()
            .position;
        for (i, offset) in [(0, 6.0), (1, 2.0)] {
            let template = scene
                .simulation()
                .player_body(bodies[i])
                .unwrap()
                .body_template;
            let mover = scene
                .player_spawn_mover_at(
                    template,
                    teams[i],
                    [x + 2.0, y, z + offset],
                    if i == 0 { 0x8000 } else { 0 },
                )
                .unwrap();
            scene
                .simulation_mut()
                .player_body_mut(bodies[i])
                .unwrap()
                .mover = mover;
        }
        let mut minimum: f64 = 100.0;
        let mut best_health: f64 = 0.0;
        let mut wounded: f64 = 0.0;
        let mut max_deployables = 0;
        let mut max_pets = 0;
        for elapsed in 0..290 {
            tick += 1;
            if elapsed == 75 {
                let room = scene.simulation_mut();
                let rt = room
                    .player_body_mut(bodies[0])
                    .unwrap()
                    .runtime
                    .as_mut()
                    .unwrap();
                rt.set_ult_charge_percent(100.0).unwrap();
                assert_eq!(rt.ult_charge_percent(), 100.0);
                if name == "Ana" {
                    room.damage_player_body_by_wire(
                        bodies[1],
                        100.0,
                        Death {
                            time: (tick * TICK_PERIOD).as_secs_f64(),
                            frame: tick,
                            killer: crate::game_bots::BOT_ENTITY + 7,
                        },
                        None,
                    )
                    .unwrap();
                    wounded = room
                        .player_body(bodies[1])
                        .unwrap()
                        .vitals()
                        .unwrap()
                        .total();
                }
            }
            scene.simulation_mut().prepare_movement_frame(tick).unwrap();
            scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
            for i in 0..2 {
                let (world, _) = &mut peers[i];
                let buttons = if i != 0 {
                    0
                } else {
                    match elapsed {
                        90..=96 => 0x20,
                        130..=135 | 195..=200 if ground => FIRE,
                        _ => 0,
                    }
                };
                world.queue_commands(
                    tick,
                    &[Command {
                        frame: tick,
                        yaw: if i == 0 { 0x8000 } else { 0 },
                        pitch: if i == 0 && ground && elapsed >= 80 {
                            4500
                        } else {
                            0
                        },
                        buttons,
                        ..Default::default()
                    }],
                );
                world
                    .advance_input(&mut scene, &viewers[i], RETAIL_QUANTA, 16)
                    .unwrap();
                world.advance_body_swap(&mut scene, &viewers[i], tick, RETAIL_QUANTA, tick*TICK_PERIOD).unwrap();
            }
            let (room, queries) = scene.bot_simulation();
            room.finish_tick(&queries, tick, tick * TICK_PERIOD)
                .unwrap();
            for (world, egress) in &mut peers {
                world.present(&scene, tick).unwrap();
                let (_, sent) = transmit(
                    world,
                    Some(scene.simulation_mut()),
                    egress,
                    tick,
                    tick - FIRST_TICK,
                );
                transport_outcome(world, egress, sent.sequence, true);
                if let Some(fault) = &world.owner_script_fault {
                    panic!("{name} frame {elapsed}: {:?}", fault.error);
                }
            }
            if elapsed >= 90 {
                let sim = scene.simulation();
                if let Some(runtime) = sim
                    .player_body_by_owner(viewers[0].entity)
                    .and_then(|b| b.runtime.as_ref())
                {
                    minimum = minimum.min(runtime.ult_charge_percent());
                }
                best_health = best_health.max(
                    sim.player_body(bodies[1])
                        .unwrap()
                        .vitals()
                        .unwrap()
                        .total(),
                );
                max_deployables = max_deployables.max(sim.active_room_deployables());
                max_pets = max_pets.max(sim.active_room_pets());
            }
        }
        eprintln!(
            "{name}: minimum charge {minimum}%, target health {wounded} -> {best_health}, deployables {max_deployables}, pets {max_pets}"
        );
        if minimum >= 99.999 || (name == "Ana" && best_health <= wounded) {
            pending.push(name);
        }
    }
    assert!(
        pending.is_empty(),
        "unconfirmed targeted ultimate activation: {pending:?}"
    );
}

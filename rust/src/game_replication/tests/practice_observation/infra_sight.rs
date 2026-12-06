use super::*;
use crate::{game_clock::TICK_PERIOD, game_instance::TeamMemberCounts};

#[test]
#[ignore = "requires the retail 104319 status graphs and Practice Range collision"]
fn prepared_infra_sight_marks_an_occluded_enemy_for_the_casting_team() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/team-reveal-v1.json"
    ))
    .unwrap();
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let widow = scene
        .heroes()
        .find_hero(contract["hero"].as_str().unwrap())
        .unwrap()
        .guid;
    let card = PlayerCard::default();
    let teams = [0, 0, 1];
    scene
        .simulation_mut()
        .set_team_member_counts(TeamMemberCounts::from_teams(false, teams));
    let viewers = std::array::from_fn::<_, 3, _>(|i| PlayerAppearance {
        entity: crate::game_service::player_entity(i),
        slot: i8::from(i == 1),
        team: teams[i],
        card: &card,
    });
    let mut peers = viewers
        .each_ref()
        .map(|viewer| (WorldDelivery::new(viewer.entity), GameEgress::default()));
    let mut tick = FIRST_TICK;
    let mut bodies = Vec::new();
    for (i, (world, egress)) in peers.iter_mut().enumerate() {
        let viewer = &viewers[i];
        world.start(&scene, viewer, tick).unwrap();
        assert!(deliver_until(
            world,
            &mut scene,
            egress,
            &mut tick,
            controller_acked
        ));
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        let chosen = if i == 0 {
            widow
        } else {
            crate::game_heroes::SOLDIER
        };
        world.queue_game_message(
            scene.heroes(),
            tick,
            tick * TICK_PERIOD,
            pick_hero(viewer.entity, chosen),
        );
        world
            .advance_input(&mut scene, viewer, RETAIL_QUANTA, 8)
            .unwrap();
        assert!(deliver_until(
            world,
            &mut scene,
            egress,
            &mut tick,
            possession_acked
        ));
        bodies.push(world.active_body_id().unwrap());
    }
    let origin = scene
        .simulation()
        .player_body(bodies[0])
        .unwrap()
        .mover
        .pose()
        .position;
    let available: Vec<_> = scene
        .simulation()
        .bodies()
        .unwrap()
        .filter(|bot| bot.spawn.team == 1 && bot.spawn.route.is_empty())
        .map(|bot| (bot.entity, bot.position))
        .collect();
    let (enemy, _) = available
        .into_iter()
        .find(|(_, pos)| {
            let delta = std::array::from_fn(|i| pos[i] - origin[i]);
            let len = crate::static_ray::norm(delta);
            len > 1.0
                && len < contract["radius_metres"].as_f64().unwrap()
                && scene
                    .bot_simulation()
                    .1
                    .combat_wall(
                        [origin[0], origin[1] + 1.5, origin[2]],
                        delta.map(|a| a / len),
                        len - 0.5,
                    )
                    .unwrap()
                    .is_some()
        })
        .expect("an enemy training bot behind a solid wall within the authored radius");
    let ally = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|bot| bot.spawn.team == 0 && bot.spawn.route.is_empty())
        .unwrap()
        .entity;
    let window =
        (contract["duration_seconds"].as_f64().unwrap() / TICK_PERIOD.as_secs_f64()).ceil() as u32;
    let warmup = 90;
    let cast =
        (contract["cast_seconds"].as_f64().unwrap() / TICK_PERIOD.as_secs_f64()).ceil() as u32;
    let mut first = [None; 3];
    let mut last = [None; 3];
    for elapsed in 0..warmup + cast + window + 60 {
        tick += 1;
        if elapsed == warmup - 5 {
            scene
                .simulation_mut()
                .player_body_mut(bodies[0])
                .unwrap()
                .runtime
                .as_mut()
                .unwrap()
                .set_ult_charge_percent(100.0)
                .unwrap();
        }
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        for (i, (world, _)) in peers.iter_mut().enumerate() {
            world.queue_commands(
                tick,
                &[Command {
                    frame: tick,
                    buttons: if i == 0 && elapsed == warmup { 32 } else { 0 },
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
            let seen = |entity| {
                world
                    .scene_views
                    .get(&entity)
                    .and_then(|stream| stream.base())
                    .map(|(_, snapshot)| snapshot)
            };
            assert!(
                seen(ally).is_none_or(|snapshot| !snapshot.has_graph(0x006a)),
                "a friendly body was marked"
            );
            if i == 2 {
                assert!(
                    seen(enemy).is_none_or(|snapshot| !snapshot.has_graph(0x006a)),
                    "opposing viewer received the reveal instance"
                );
            }
            if seen(enemy)
                .is_some_and(|snapshot| snapshot.has_graph_effect_from(0x006a, 5, bodies[0].entity))
            {
                first[i].get_or_insert(elapsed);
                last[i] = Some(elapsed);
            }
        }
    }
    eprintln!("Occluded target {enemy:08X}, start {first:?}, end {last:?}");
    for i in [0, 1] {
        let began = first[i].unwrap_or_else(|| panic!("viewer {i} missed the occluded target"));
        let ended = last[i].unwrap();
        assert!(
            began >= warmup + cast - 2 && began <= warmup + cast + 16,
            "start {began}"
        );
        assert!(
            (window as i32 - (ended - began) as i32).abs() <= 18,
            "duration {}",
            ended - began
        );
    }
    assert_eq!(first[2], None, "enemy observer received the allied reveal");
}

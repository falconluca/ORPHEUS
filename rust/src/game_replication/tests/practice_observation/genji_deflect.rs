//! Real Genji E, an enemy weapon input and a third target through the room path.
use super::*;
use crate::{
    game_clock::TICK_PERIOD,
    game_combat::{FlightOutcome, ObservedProjectileEvent, ShotContext},
};

#[test]
#[ignore = "requires authored104319 Genji, Zenyatta and Practice Range; native rendering separate"]
fn prepared_genji_deflect_input_redirects_an_enemy_orb_to_a_third_target() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/genji-authored-deflect-v1.json"
    ))
    .unwrap();
    let root = std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let graphs = assets.graphs();
    let graph = case["authored"]["genji_graph"].as_u64().unwrap() as u32;
    let node = graphs
        .graph(graph)
        .unwrap()
        .node(case["authored"]["deflect_pos"].as_u64().unwrap() as u16)
        .unwrap();
    assert_eq!(node.class, "STUStatescriptStateDeflectProjectiles");
    assert_eq!(node.fields["m_82DA44E0"], 1);
    let raw = node.state.unwrap();
    let expected_definition =
        crate::script_graph::asset_guid(&case["authored"]["projectile"]).unwrap();
    let expected_loadout = crate::script_graph::asset_guid(&case["authored"]["loadout"]).unwrap();
    // FIRE is Logical20. Both authored muzzle-selection branches reach
    // Volley30; Volley35 belongs to the charge/secondary path.
    let weapon = graphs
        .graph(case["authored"]["weapon_graph"].as_u64().unwrap() as u32)
        .unwrap();
    let primary = weapon.node(27).unwrap();
    assert_eq!(primary.class, "STUStatescriptStateLogicalButton");
    let logical = case["authored"]["primary_logical_button"].as_u64().unwrap() as u8;
    assert_eq!(
        primary.fields["m_logicalButton"]["m_logicalButton"],
        logical
    );
    assert_eq!(
        crate::script_runtime::held_button_mask(logical),
        Some(case["input"]["fire_buttons"].as_u64().unwrap() as u32)
    );
    for link in case["authored"]["primary_links"].as_array().unwrap() {
        let from = link[0].as_u64().unwrap() as u16;
        let field = link[1].as_str().unwrap();
        let to = link[2].as_u64().unwrap() as u16;
        let node = weapon.node(from).unwrap();
        assert!(
            node.fields[field]["links"]
                .as_array()
                .unwrap()
                .iter()
                .any(|edge| edge[0] == to),
            "authored primary route must retain{from}.{field}->{to}"
        );
    }
    let input = &case["input"];
    let frame = |name: &str| input[name].as_u64().unwrap() as u32;
    let cast = frame("cast_frame");
    let fire = frame("shot_frame");
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    for cast_e in [false, true] {
        let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
        let heroes = ["Genji", "Zenyatta", "Roadhog"]
            .map(|name| scene.heroes().find_hero(name).unwrap().guid);
        let card = PlayerCard::default();
        let viewers = std::array::from_fn::<_, 3, _>(|i| PlayerAppearance {
            entity: crate::game_service::player_entity(i),
            slot: i as i8,
            team: u8::from(i != 0),
            card: &card,
        });
        let (mut peers, ids, mut tick) = select_practice_peers(&mut scene, &viewers, heroes);
        assert!(
            scene
                .simulation()
                .player_body(ids[0])
                .unwrap()
                .runtime
                .as_ref()
                .unwrap()
                .snapshot()
                .unwrap()
                .instances
                .values()
                .any(|i| i.graph == graph),
            "selected Genji must mount its actual E graph"
        );
        let mut origins: Vec<_> = scene
            .simulation()
            .bodies()
            .unwrap()
            .map(|b| b.position)
            .collect();
        origins.push(
            scene
                .simulation()
                .player_body(ids[0])
                .unwrap()
                .mover
                .pose()
                .position,
        );
        let positions = {
            let (_, queries) = scene.bot_simulation();
            origins
                .iter()
                .find_map(|&origin| {
                    (0..32).find_map(|index| {
                        let dir = crate::game_hitscan::direction_for_angles(index * 2048, 0);
                        let side = [dir[2], 0., -dir[0]];
                        let forward = input["shooter_forward"].as_f64().unwrap();
                        let target_forward = input["target_forward"].as_f64().unwrap();
                        let target_side = input["target_side"].as_f64().unwrap();
                        let proposed = [
                            origin,
                            crate::static_ray::along(origin, dir, forward),
                            std::array::from_fn(|a| {
                                origin[a] + dir[a] * target_forward + side[a] * target_side
                            }),
                        ];
                        let mut points = proposed;
                        for point in &mut points {
                            let floor = queries
                                .combat_wall(
                                    [point[0], point[1] + 0.8, point[2]],
                                    [0., -1., 0.],
                                    2.,
                                )
                                .ok()??;
                            if floor.normal[1] < 0.9 {
                                return None;
                            }
                            point[1] += 0.8 - floor.distance;
                            if (point[1] - origin[1]).abs() > 0.2 {
                                return None;
                            }
                        }
                        for destination in &points[1..] {
                            let delta =
                                std::array::from_fn::<_, 3, _>(|a| destination[a] - points[0][a]);
                            let distance = delta.iter().map(|v| v * v).sum::<f64>().sqrt();
                            let ray = delta.map(|v| v / distance);
                            let eye = [points[0][0], points[0][1] + 1.2, points[0][2]];
                            if queries.combat_wall(eye, ray, distance).ok()?.is_some() {
                                return None;
                            }
                        }
                        Some(points)
                    })
                })
                .expect("three grounded points with clear incoming and reflected paths")
        };
        let health = |scene: &PreparedScene, i: usize| {
            scene
                .simulation()
                .player_body(ids[i])
                .unwrap()
                .vitals()
                .unwrap()
                .total()
        };
        let mut before = None;
        let mut launched = Vec::new();
        let mut ended = Vec::new();
        let mut positions_after_redirect = Vec::new();
        let mut kills = Vec::new();
        let mut damage_sources = Vec::new();
        let mut samples = Vec::new();
        let mut active_frames = Vec::new();
        let mut received = [false; 2];
        let mut killed_at = None;
        let mut first_speed = None;
        let mut expected_batch = None;
        let mut target_healthy_at_redirect = false;
        for step in 0..=frame("end_frame") {
            tick += 1;
            if step == frame("place_frame") {
                // Clear unrelated training bodies from this measured lane.
                let bodies: Vec<_> = scene
                    .simulation()
                    .bodies()
                    .unwrap()
                    .map(|b| b.entity)
                    .collect();
                for (index, wire) in bodies.into_iter().enumerate() {
                    scene.simulation_mut().body_mut(wire).unwrap().position = [
                        positions[0][0] + 1000. + 4. * index as f64,
                        positions[0][1],
                        positions[0][2] + 1000.,
                    ];
                }
                for i in 0..3 {
                    let template = scene
                        .simulation()
                        .player_body(ids[i])
                        .unwrap()
                        .body_template;
                    let mover = scene
                        .player_spawn_mover_at(template, viewers[i].team, positions[i], 0)
                        .unwrap();
                    scene
                        .simulation_mut()
                        .player_body_mut(ids[i])
                        .unwrap()
                        .mover = mover;
                }
            }
            if step == frame("wound_frame") {
                let amount = health(&scene, 2) - input["target_health"].as_f64().unwrap();
                scene
                    .simulation_mut()
                    .damage_player_body_by_wire(
                        ids[2],
                        amount,
                        crate::vitals::Death {
                            frame: tick,
                            time: (tick * TICK_PERIOD).as_secs_f64(),
                            killer: 0,
                        },
                        None,
                    )
                    .unwrap();
                assert_eq!(health(&scene, 2), input["target_health"].as_f64().unwrap());
            }
            if step == fire - 1 {
                before = Some([health(&scene, 0), health(&scene, 1), health(&scene, 2)]);
            }
            scene.simulation_mut().prepare_movement_frame(tick).unwrap();
            scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
            let aims = std::array::from_fn::<_, 3, _>(|i| {
                if i == 2 {
                    return [0, 0];
                }
                let actor = scene.simulation().player_body(ids[i]).unwrap();
                let eye =
                    crate::game_combat::script_eye_position(actor.hero, &actor.mover).unwrap();
                let target = scene
                    .simulation()
                    .player_body(ids[if i == 1 { 0 } else { 2 }])
                    .unwrap()
                    .mover
                    .pose()
                    .position;
                crate::facing::angles([
                    target[0] - eye[0],
                    target[1] + 1.2 - eye[1],
                    target[2] - eye[2],
                ])
                .unwrap()
            });
            for (i, (world, _)) in peers.iter_mut().enumerate() {
                let buttons = if i == 0 && cast_e && step == cast {
                    frame("deflect_buttons")
                } else if i == 1 && step == fire {
                    frame("fire_buttons")
                } else {
                    0
                };
                world.queue_commands(
                    tick,
                    &[Command {
                        frame: tick,
                        yaw: aims[i][0],
                        pitch: aims[i][1],
                        buttons,
                        ..Default::default()
                    }],
                );
                world
                    .advance_input(&mut scene, &viewers[i], RETAIL_QUANTA, 16)
                    .unwrap();
                scene
                    .simulation_mut()
                    .player_body_mut(ids[i])
                    .unwrap()
                    .sample_observer_clock(tick);
                assert!(
                    world.owner_script_fault.is_none(),
                    "GenjiE={cast_e} step{step} peer{i}: {:?}",
                    world.owner_script_fault.as_ref().map(|f| &f.error)
                );
            }
            let runtime = scene
                .simulation()
                .player_body(ids[0])
                .unwrap()
                .runtime
                .as_ref()
                .unwrap();
            if let Some(state) = runtime.deflect_state() {
                assert!(state.reflect);
                assert_eq!(state.half_angle_deg, 90.);
                active_frames.push(step);
            }
            for (i, (world, _)) in peers.iter_mut().enumerate() {
                assert!(
                    world.take_hitscan(scene.simulation_mut()).is_empty(),
                    "this case requires a physical orb"
                );
                if let Some((owner, shots)) = world.take_projectile_launches(scene.simulation_mut())
                {
                    for shot in &shots {
                        let actual_event = shot.presentation.as_ref().map(|p| p.volley.event);
                        let actual_node = actual_event.and_then(|event| {
                            graphs
                                .graph(event.graph)
                                .and_then(|graph| graph.state(usize::from(event.raw_state)))
                        });
                        let actual_loadout = actual_node.and_then(|node|crate::script_graph::asset_guid(
                            &node.fields["m_6396149F"]["m_modifyHealth"]["m_loadout"]["m_loadout"]));
                        eprintln!(
                            "genji-deflect first-shot cast_e={cast_e} step={step} tick={tick} owner={owner:?} launch_frame={} definition={:?} loadout={actual_loadout:?} event={actual_event:?} authored_node={:?} actors={ids:?}",
                            shot.launch_frame,
                            shot.flight.definition(),
                            actual_node.map(|node| node.pos)
                        );
                        assert_eq!(i, 1, "only the enemy weapon receives a firing input");
                        assert_eq!(shot.flight.definition(), Some(expected_definition));
                        assert!(
                            shot.flight
                                .direct_profile_amount()
                                .is_some_and(|n| n > input["target_health"].as_f64().unwrap())
                        );
                        let event = shot
                            .presentation
                            .as_ref()
                            .expect("authored orb presentation")
                            .volley
                            .event;
                        assert_eq!(event.entity, ids[1].entity);
                        assert_eq!(
                            event.graph,
                            case["authored"]["weapon_graph"].as_u64().unwrap() as u32
                        );
                        let volley = graphs
                            .graph(event.graph)
                            .unwrap()
                            .state(event.raw_state as usize)
                            .unwrap();
                        assert_eq!(
                            volley.pos,
                            case["authored"]["primary_pos"].as_u64().unwrap() as u16
                        );
                        let loadout=crate::script_graph::asset_guid(&volley.fields["m_6396149F"]["m_modifyHealth"]["m_loadout"]["m_loadout"]).unwrap();
                        assert_eq!(loadout, expected_loadout);
                        first_speed = Some(
                            shot.flight
                                .velocity()
                                .iter()
                                .map(|v| v * v)
                                .sum::<f64>()
                                .sqrt(),
                        );
                        launched.push((step, format!("{:?}", shot.token)));
                        assert!(
                            world.actor_contact_ready(ids[0].entity)
                                && world.actor_contact_ready(ids[2].entity),
                            "shooter must receive both actor creates before contact"
                        );
                    }
                    let (room, queries) = scene.bot_simulation();
                    let (outcomes, hits) = room
                        .advance_projectiles(
                            &queries,
                            i as u32 + 1,
                            owner,
                            shots,
                            ShotContext {
                                team: viewers[i].team,
                                quanta: RETAIL_QUANTA,
                                tick,
                                now: tick * TICK_PERIOD,
                            },
                            |entity| world.actor_contact_ready(entity),
                        )
                        .unwrap();
                    for hit in &hits {
                        damage_sources.push((
                            step,
                            hit.damage.source,
                            hit.damage.target_facts.target,
                        ));
                        for notice in hit.notices.iter().flatten() {
                            if let crate::game_combat_messages::CombatNotice::Elimination {
                                killer,
                                victim,
                                loadout,
                                assist: false,
                                ..
                            } = notice
                            {
                                if *victim == ids[2].entity {
                                    kills.push((*killer, *victim, *loadout));
                                }
                            }
                        }
                    }
                    for outcome in &outcomes {
                        match outcome {
                            FlightOutcome::Ended { token, impact, .. } => {
                                ended.push((step, format!("{token:?}"), *impact))
                            }
                            FlightOutcome::Failed(token) => {
                                panic!("authored orb failed: {token:?}")
                            }
                        }
                    }
                    room.deliver_coalesced_hits(viewers[i].entity, &hits);
                    world.finish_projectiles(owner, tick, outcomes).unwrap();
                }
            }
            let (room, queries) = scene.bot_simulation();
            room.finish_tick(&queries, tick, tick * TICK_PERIOD)
                .unwrap();
            let current = [health(&scene, 0), health(&scene, 1), health(&scene, 2)];
            if current[2] <= 0. && killed_at.is_none() {
                killed_at = Some(step);
            }
            let reports = scene.simulation_mut().take_projectile_reports();
            for report in &reports {
                match report {
                    ObservedProjectileEvent::Launched {
                        id,
                        presentation,
                        count,
                    } => {
                        assert_eq!(presentation.volley.event.entity, ids[1].entity);
                        assert_eq!(*count, 1);
                        expected_batch = Some(*id);
                    }
                    ObservedProjectileEvent::Position {
                        id,
                        ordinal,
                        point,
                        velocity,
                        ..
                    } => {
                        assert_eq!(
                            Some(*id),
                            expected_batch,
                            "reflection must retain the original batch"
                        );
                        if positions_after_redirect.is_empty() {
                            target_healthy_at_redirect =
                                current[2] == input["target_health"].as_f64().unwrap();
                        }
                        let speed = velocity
                            .iter()
                            .map(|v| f64::from(*v).powi(2))
                            .sum::<f64>()
                            .sqrt();
                        assert!(
                            (speed - first_speed.unwrap()).abs() < 0.001,
                            "redirect must retain speed"
                        );
                        let target = scene
                            .simulation()
                            .player_body(ids[2])
                            .unwrap()
                            .mover
                            .pose()
                            .position;
                        let delta = std::array::from_fn::<_, 3, _>(|axis| {
                            target[axis] + if axis == 1 { 1.2 } else { 0. } - f64::from(point[axis])
                        });
                        let length = delta.iter().map(|v| v * v).sum::<f64>().sqrt();
                        let cosine = delta
                            .iter()
                            .zip(velocity)
                            .map(|(a, b)| a * f64::from(*b))
                            .sum::<f64>()
                            / (length * speed);
                        assert!(
                            cosine > 0.95,
                            "the continuing native flight must head toward the third target"
                        );
                        positions_after_redirect.push(json!({"step":step,"batch":id,"ordinal":ordinal,"point":point,"velocity":velocity}));
                    }
                    _ => {}
                }
            }
            for (world, _) in &mut peers {
                world.observe_projectiles(&reports);
            }
            let retired = scene.simulation_mut().take_retired_enemies();
            let spawned = scene.simulation_mut().take_created();
            for (i, (world, egress)) in peers.iter_mut().enumerate() {
                for &entity in &retired {
                    world.retire_enemy(entity);
                }
                for update in &spawned {
                    world.create_bot(update.clone());
                }
                world.present(&scene, tick).unwrap();
                // This is the room's ordinary remote-body admission path,
                // not a fabricated created/visibility flag for the shot.
                for (id, update) in scene.simulation().observer_player_creates(viewers[i].entity) {
                    world.create_remote_player(id, update);
                }
                world.present_scene_scripts(&scene, tick).unwrap();
                let movement = world.movement(&scene, tick).unwrap();
                let sent = world.send_frame(
                    tick, movement, false, Some(scene.simulation_mut()), egress,
                    |_| Ok::<_, ()>(tick - FIRST_TICK),
                ).unwrap();
                transport_outcome(world, egress, sent.sequence, true);
                if i < 2 {
                    let projection = if i == 0 {
                        world
                            .body_script
                            .as_ref()
                            .and_then(|s| s.stream.base())
                            .map(|(_, s)| s)
                    } else {
                        world.acknowledged_scene_script(ids[0].entity)
                    };
                    received[i] |= projection.is_some_and(|p| p.graph_has_active_state(graph, raw));
                }
            }
            if step >= cast - 2 {
                samples.push(json!({"step":step,"health":current,
                "deflect_state":scene.simulation().player_body(ids[0]).unwrap().runtime.as_ref().unwrap().deflect_state().map(|s|(s.reflect,s.half_angle_deg)),"received":received}));
            }
        }
        let before = before.unwrap();
        let final_hp = [health(&scene, 0), health(&scene, 1), health(&scene, 2)];
        let final_state = scene
            .simulation()
            .player_body(ids[0])
            .unwrap()
            .runtime
            .as_ref()
            .unwrap()
            .deflect_state();
        let common = launched.len() == 1
            && ended.len() == 1
            && ended[0].1 == launched[0].1
            && ended[0].2
            && final_state.is_none()
            && final_hp[1] == before[1];
        let passed = if cast_e {
            common
                && !active_frames.is_empty()
                && received == [true, true]
                && positions_after_redirect.len() >= 2
                && target_healthy_at_redirect
                && killed_at.is_some_and(|at| {
                    at >= launched[0].0 + input["minimum_flight_frames"].as_u64().unwrap() as u32
                })
                && final_hp[0] == before[0]
                && final_hp[2] == 0.
                && !kills.is_empty()
                && kills
                    .iter()
                    .all(|row| *row == (ids[0].entity, ids[2].entity, expected_loadout))
                && damage_sources
                    .iter()
                    .any(|(_, source, target)| *source == ids[0].entity && *target == ids[2].entity)
                && scene
                    .simulation()
                    .player_body(ids[2])
                    .unwrap()
                    .vitals()
                    .unwrap()
                    .death()
                    .is_some_and(|d| d.killer == ids[0].entity)
        } else {
            common
                && active_frames.is_empty()
                && received == [false, false]
                && positions_after_redirect.is_empty()
                && final_hp[0] < before[0]
                && final_hp[2] == before[2]
                && kills.is_empty()
                && damage_sources
                    .iter()
                    .any(|(_, source, target)| *source == ids[1].entity && *target == ids[0].entity)
        };
        let row = json!({"cast_e":cast_e,"passed":passed,"positions":positions,"ids":ids.map(|id|id.entity),
            "before":before,"final_health":final_hp,"active_frames":active_frames,"received":received,
            "launches":launched,"ended":ended,"positions_after_redirect":positions_after_redirect,
            "killed_at":killed_at,"target_healthy_at_redirect":target_healthy_at_redirect,"kills":kills,
            "damage_sources":damage_sources,"samples":samples,"scope":"authored input and physical reports; native rendering unverified"});
        if !passed {
            failures.push(cast_e);
        }
        rows.push(row);
    }
    let dir = std::path::PathBuf::from(
        std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR")
            .unwrap_or_else(|| root.parent().unwrap().as_os_str().to_owned()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("genji-authored-deflect.json");
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&temp).unwrap();
        f.write_all(&serde_json::to_vec_pretty(&rows).unwrap())
            .unwrap();
        f.sync_all().unwrap();
    }
    std::fs::rename(temp, &path).unwrap();
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap()
        .sync_all()
        .unwrap();
    assert!(
        failures.is_empty(),
        "authored Genji E failed controls{failures:?}; see {}",
        path.display()
    );
}

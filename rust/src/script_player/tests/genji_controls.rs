//! Prepared authored controller plus real command/mover/collision regression.
use super::*;
use crate::{
    game_clock::{FIRST_TICK, TICK_PERIOD},
    game_combat::RoomSimulation,
    game_content::GameMap,
    scene_assets::SceneAssets,
    script_graph::RoomSpatialNeeds,
};

#[test]
#[ignore = "requires prepared104319 Genji and Practice Range collision"]
fn prepared_genji_climb_input_moves_and_drives_native_animation_inputs() {
    let root = std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = assets.heroes().find_hero("Genji").unwrap();
    let rays = scene.test_combat_rays();
    let mut origins: Vec<_> = scene
        .simulation()
        .bodies()
        .unwrap()
        .map(|b| b.position)
        .collect();
    origins.push(
        scene
            .player_spawn_mover(hero.body, 0)
            .unwrap()
            .pose()
            .position,
    );
    let (point, yaw, wall_normal) = {
        let (_, queries) = scene.bot_simulation();
        origins
            .iter()
            .find_map(|&feet| {
                (0..32).find_map(|i| {
                    let yaw = i * 2048;
                    let direction = crate::game_hitscan::direction_for_angles(yaw, 0);
                    let eye = [feet[0], feet[1] + 1., feet[2]];
                    let hit = queries.combat_wall(eye, direction, 25.).ok()??;
                    let facing = -(hit.normal[0] * direction[0] + hit.normal[2] * direction[2]);
                    if hit.normal[1].abs() > 0.1 || hit.distance < 1. || facing < 0.95 {
                        return None;
                    }
                    let near = crate::static_ray::along(feet, direction, hit.distance - 0.55);
                    let floor = queries
                        .combat_wall([near[0], near[1] + 1., near[2]], [0., -1., 0.], 3.)
                        .ok()??;
                    if floor.normal[1] < 0.9 {
                        return None;
                    }
                    let point = [near[0], near[1] + 1. - floor.distance, near[2]];
                    // A coarse search angle can add sustained tangential input
                    // and walk off a finite wall before its climb budget expires.
                    let yaw = crate::facing::angles([-hit.normal[0], 0., -hit.normal[2]])?[0];
                    let direction = crate::game_hitscan::direction_for_angles(yaw, 0);
                    // Keep the complete climb inside authored reach on a wall tall
                    // enough to distinguish continuous climbing from the jump arc.
                    for height in [1., 2., 3., 4., 5., 6., 7.] {
                        let upper = queries
                            .combat_wall([point[0], point[1] + height, point[2]], direction, 0.6)
                            .ok()??;
                        if upper.normal[1].abs() >= 0.1
                            || upper.normal[0] * hit.normal[0] + upper.normal[2] * hit.normal[2] < 0.99
                        {
                            return None;
                        }
                    }
                    Some((point, yaw, hit.normal))
                })
            })
            .expect("native Practice Range has a tall vertical wall with standing clearance")
    };
    let mut room = RoomSimulation::new(Vec::new()).unwrap();
    room.enable_spatial_queries(false, Arc::clone(&rays), RoomSpatialNeeds::Queries);
    room.prepare_spatial_frame(FIRST_TICK).unwrap();
    let factory = assets.compile_owner_factory(&scene, hero).unwrap();
    // The selected body binds its public graph slots. An unused graph containing
    // a similar controller is not evidence that this player's animation ran.
    let climb_graphs: Vec<_> = factory
        .roots
        .iter()
        .filter_map(|binding| {
            let graph = assets.graphs().graph(binding.graph)?;
            (graph.nodes.iter().any(|n| n.class == "STU_92ED01D0")
                && graph.nodes.iter().any(|n| n.class == "STU_54A1A6B6"))
            .then_some(graph)
        })
        .collect();
    assert_eq!(
        climb_graphs.len(),
        1,
        "the actual Genji body has one climb graph"
    );
    let climb_graph = climb_graphs[0];
    let consumer = climb_graph
        .nodes
        .iter()
        .find(|n| n.class == "STU_54A1A6B6")
        .unwrap();
    let consumer_raw = consumer.state.unwrap();
    let animation = climb_graph
        .nodes
        .iter()
        .find(|n| {
            n.class == "STUStatescriptStateAnim"
                && n.fields["m_11E0A658"]["m_animAlias"] == "0x0C800000000000A0"
        })
        .unwrap();
    let animation_raw = animation.state.unwrap();
    let mut mover = scene
        .player_spawn_mover_at(hero.body, 0, point, yaw)
        .unwrap();
    let mut player = factory
        .start_with_setup(
            OwnerBodySpawn {
                controller: 0xa0000100,
                entity: 0xa0000101,
                body_filter: crate::match_scene::team_bit(0).unwrap(),
                slot: 0,
                frame: FIRST_TICK,
                pose: mover.pose(),
                eye_position: None,
                quanta: RETAIL_QUANTA,
                skin: 0,
            },
            OwnerBodySetup {
                spatial_frame: room.spatial_frame(),
                team_member_counts: Some(TeamMemberCounts::from_teams(false, [0])),
                room_activity: Some(scene.owner_room_activity()),
                mover_settings: *crate::mover_settings::MoverCatalog::load(
                    root.join("data/game_movers_174.json"),
                )
                .unwrap()
                .for_body(Some(hero.body)),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(
        player
            .component
            .snapshot()
            .unwrap()
            .instances
            .values()
            .any(|instance| instance.graph == climb_graph.index),
        "the prepared player must mount its authored climb root before input"
    );
    let budget_node=climb_graph.nodes.iter().find(|node|node.class=="STU_798B41F4")
        .expect("actual Genji climb graph must provide its native finite profile");
    let budget_config=budget_node.fields.pointer("/m_82B8DE3B/0/m_49138914").unwrap();
    let budget_instance=player.component.snapshot().unwrap().instances.iter()
        .find(|(_,instance)|instance.graph==climb_graph.index).map(|(&id,_)|id).unwrap();
    let budget_seconds=match player.component.evaluate_state_config(
        budget_instance,budget_node.state.unwrap(),budget_config,&mut player.world).unwrap() {
        Value::Float(value)=>value,
        Value::Integer(value)=>value as f64,
        value=>panic!("authored climb duration must be numeric: {value:?}"),
    };
    assert!(budget_seconds.is_finite() && budget_seconds>0.);
    let budget_ticks=(budget_seconds/TICK_PERIOD.as_secs_f64()).ceil() as u32;
    let mut contact_frames=Vec::new();
    let mut exhausted_against_wall=false;
    let direction_input = consumer.fields["m_0D0DCEF0"].clone();
    let scalar_input = consumer.fields["m_FB4A1297"].clone();
    let start = mover.pose().position;
    let mut maximum_y = start[1];
    let mut animated_contacts = 0;
    let mut typed_contacts = 0;
    let mut report = Vec::new();
    for offset in 1..=105 {
        let frame = FIRST_TICK + offset;
        room.prepare_spatial_frame(frame).unwrap();
        player.set_spatial_frame(room.spatial_frame().unwrap());
        let held = (6..=85).contains(&offset);
        let command = Command {
            frame,
            yaw,
            buttons: if held { crate::commands::JUMP } else { 0 },
            forward: if held { 127 } else { 0 },
            ..Default::default()
        };
        mover
            .step(
                scene.movement_index(),
                command,
                TICK_PERIOD.as_secs_f64(),
                |mover, command| {
                    player.advance(command, mover, BodyStep::Posed).unwrap();
                    if let Some(mods) = player.movement_modifiers() {
                        mover.track_modifiers(command.frame, mods);
                    }
                    for (due, change) in player.take_velocity_changes() {
                        mover.queue_velocity_change(due, change);
                    }
                },
            )
            .unwrap();
        maximum_y = maximum_y.max(mover.pose().position[1]);
        let snapshot = player.component.snapshot().unwrap();
        let contact = snapshot.variables.get(&1204) == Some(&Value::Bool(true));
        if contact {contact_frames.push(offset);}
        if let Some(&first)=contact_frames.first() {
            if held && offset>first+budget_ticks && mover.pose().flags & crate::mover_posture::IN_AIR != 0 {
                let feet=mover.pose().position;
                let direction=crate::game_hitscan::direction_for_angles(yaw,0);
                let (_,queries)=scene.bot_simulation();
                if queries.combat_wall([feet[0],feet[1]+1.,feet[2]],direction,0.8)
                    .unwrap().is_some_and(|wall|wall.normal[1].abs()<0.1) {
                    exhausted_against_wall=true;
                }
            }
        }
        let climb = snapshot
            .instances
            .iter()
            .find(|(_, i)| i.graph == climb_graph.index)
            .map(|(&id, i)| (id, i.states.get(&animation_raw).is_some_and(|s| s.active)));
        if let Some((instance, animated)) = climb {
            if contact && animated {
                // The same authored Anim state must be available to both native views;
                // physical rise and its real config inputs are checked independently.
                for view in [View::Owner, View::Observer] {
                    let projected = player
                        .encoder()
                        .project(player.component.snapshot().unwrap(), view)
                        .unwrap();
                    assert!(
                        projected
                            .instances
                            .get(&instance)
                            .is_some_and(|i| i.states.contains_key(&animation_raw)),
                        "native A0 climb animation must be projected to {view:?}"
                    );
                }
                animated_contacts += 1;
            }
            if contact {
                let normal = player
                    .component
                    .evaluate_state_config(
                        instance,
                        consumer_raw,
                        &direction_input,
                        &mut player.world,
                    )
                    .unwrap();
                let scalar = player
                    .component
                    .evaluate_state_config(instance, consumer_raw, &scalar_input, &mut player.world)
                    .unwrap();
                assert!(matches!(normal,Value::Vector(v) if v.into_iter().all(f64::is_finite)));
                assert!(
                    matches!(scalar,Value::Float(v) if v.is_finite()),
                    "native animation scalar input: {scalar:?}"
                );
                typed_contacts += 1;
            }
            if offset % 5 == 0 {
                report.push(serde_json::json!({"offset":offset,"position":mover.pose().position,"flags":mover.pose().flags,"contact":contact,"animated":animated}));
            }
        }
        assert!(player.component.snapshot().unwrap().diagnostics.is_empty());
    }
    let result = serde_json::json!({"point":point,"yaw":yaw,"wall_normal":wall_normal,"body":format!("{:016X}",hero.body),"climb_graph":climb_graph.index,"animation_raw":animation_raw,"consumer_raw":consumer_raw,"rise":maximum_y-start[1],"animated_contact_frames":animated_contacts,"typed_contact_frames":typed_contacts,"budget_seconds":budget_seconds,"budget_ticks":budget_ticks,"contact_frames":contact_frames,"exhausted_against_wall":exhausted_against_wall,"samples":report});
    let report_dir = std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.parent().unwrap().to_owned());
    std::fs::create_dir_all(&report_dir).unwrap();
    std::fs::write(
        report_dir.join("genji-climb-native.json"),
        serde_json::to_vec_pretty(&result).unwrap(),
    )
    .unwrap();
    assert!(
        maximum_y - start[1] > 3.,
        "a jump alone is insufficient: {result}"
    );
    assert!(
        animated_contacts >= 2 && typed_contacts >= 2,
        "climbing must feed and enter the native animation graph: {result}"
    );
    let first=*contact_frames.first().expect("native wall contact is a budget prerequisite");
    assert!(first+budget_ticks+4<85,
        "the held-input interval must continue past exhaustion: {result}");
    assert!(contact_frames.iter().all(|&frame|frame<=first+budget_ticks),
        "real host input must not refresh the finite airborne climb budget: {result}");
    assert!(report.iter().any(|sample| {
        let offset=sample["offset"].as_u64().unwrap() as u32;
        offset>first+budget_ticks && offset<=85
            && sample["flags"].as_u64().is_some_and(|flags|
                flags & u64::from(crate::mover_posture::IN_AIR) != 0)
    }),"the tall-wall control must remain airborne after the budget, excluding a landing reset");
    assert!(exhausted_against_wall,
        "the finite budget must stop contact while a reachable wall still exists; losing the wall is not exhaustion: {result}");
    assert_eq!(
        player.component.snapshot().unwrap().variables.get(&1204),
        Some(&Value::Bool(false)),
        "jump release retires climb contact"
    );
}

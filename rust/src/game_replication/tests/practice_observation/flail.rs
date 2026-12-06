use super::*;
use crate::game_clock::TICK_PERIOD;

#[test]
#[ignore = "requires the 104319 Practice Range and Brigitte's Rocket Flail"]
fn prepared_rocket_flail_hits_on_repeated_primary_swings() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = scene.heroes().find_hero("Brigitte").unwrap().guid;
    let card = PlayerCard::default();
    let viewers = [PlayerAppearance {
        entity: OWNER,
        slot: 0,
        team: 0,
        card: &card,
    }];
    let ([(mut world, mut egress)], [body], mut tick) =
        select_practice_peers(&mut scene, &viewers, [hero]);
    let (target, anchor) = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|b| b.spawn.team == 1 && b.spawn.route.is_empty())
        .map(|b| (b.entity, b.position))
        .unwrap();
    let (yaw, direction) = grounded_practice_lane(&mut scene, anchor);
    let template = scene.simulation().player_body(body).unwrap().body_template;
    let mover = scene
        .player_spawn_mover_at(template, 0, anchor, yaw)
        .unwrap();
    scene.simulation_mut().player_body_mut(body).unwrap().mover = mover;
    let mut hits = Vec::new();
    let mut previous = scene.simulation().body_healths().unwrap()[&target];
    let mut trace = Vec::new();
    for step in 0..250 {
        tick += 1;
        if matches!(step, 0 | 143 | 206) {
            let range = if step == 206 { 9. } else { 2. };
            scene.simulation_mut().body_mut(target).unwrap().position =
                crate::static_ray::along(anchor, direction, range);
        }
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        world.queue_commands(
            tick,
            &[Command {
                frame: tick,
                yaw,
                buttons: if matches!(step, 80..=84 | 148..=152 | 210..=214) {
                    FIRE
                } else {
                    0
                },
                ..Default::default()
            }],
        );
        world
            .advance_input(&mut scene, &viewers[0], RETAIL_QUANTA, 16)
            .unwrap();
        let (room, queries) = scene.bot_simulation();
        room.finish_tick(&queries, tick, tick * TICK_PERIOD)
            .unwrap();
        let hp = room.body_healths().unwrap()[&target];
        if hp != previous {
            hits.push((step, previous - hp));
            previous = hp;
        }
        if std::env::var_os("ORPHEUS_FLAIL_TRACE").is_some() && (78..145).contains(&step) {
            let snap = room
                .player_body(body)
                .unwrap()
                .runtime
                .as_ref()
                .and_then(|r| r.snapshot())
                .unwrap();
            if let Some(inst) = snap.instances.values().find(|inst| inst.graph == 0x1248) {
                let states: Vec<_> = inst
                    .states
                    .iter()
                    .filter_map(|(&s, v)| v.active.then_some(s))
                    .collect();
                if states != trace {
                    eprintln!(
                        "Flail {step} active {states:?} vars {:?} diag {:?}",
                        [59, 215, 375, 476, 567, 13761, 154, 10349]
                            .map(|n| (n, inst.variables.get(&n))),
                        snap.diagnostics
                    );
                    trace = states;
                }
            }
        }
        world.present(&scene, tick).unwrap();
        world.present_scene_scripts(&scene, tick).unwrap();
        let (_, sent) = transmit(
            &mut world,
            Some(scene.simulation_mut()),
            &mut egress,
            tick,
            tick - FIRST_TICK,
        );
        transport_outcome(&mut world, &mut egress, sent.sequence, true);
        assert!(world.owner_script_fault.is_none(), "owner fault at {step}");
    }
    eprintln!("Rocket Flail front target damage {hits:?}");
    assert_eq!(
        hits.iter().map(|(_, amount)| *amount).collect::<Vec<_>>(),
        [35., 35.]
    );
    assert!((80..143).contains(&hits[0].0) && (148..206).contains(&hits[1].0));
}

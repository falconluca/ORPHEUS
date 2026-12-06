use super::*;
use crate::game_heroes::HeroCatalog;

#[test]
fn deferred_hero_pick_keeps_the_latest_valid_owner_choice() {
    #[derive(serde::Deserialize)]
    struct Pick {
        controller: u32,
        hero: u64,
    }
    #[derive(serde::Deserialize)]
    struct Contract {
        catalog: serde_json::Value,
        before_controller_ack: Vec<Pick>,
        selected: u64,
    }
    let contract: Contract = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/deferred-hero-pick-v1.json"
    ))
    .unwrap();

    for role in [None, Some(1)] {
        let mut scene = PreparedScene::fixture_for_owner_admission(
            HeroCatalog::from_json(&contract.catalog.to_string()).unwrap(),
        );
        let card = PlayerCard {
            role,
            ..Default::default()
        };
        let viewer = PlayerAppearance {
            entity: OWNER,
            slot: 0,
            team: 0,
            card: &card,
        };
        let mut world = WorldDelivery::new(OWNER);
        world.started = Some(FIRST_TICK);
        for pick in &contract.before_controller_ack {
            world.queue_game_message(
                scene.heroes(),
                FIRST_TICK,
                Duration::ZERO,
                pick_hero(pick.controller, pick.hero),
            );
        }
        assert!(!world.has_input_work());
        assert!(world.active_body_id().is_none());
        world.created.insert(OWNER);
        world.present(&scene, FIRST_TICK + 5).unwrap();
        assert!(world.controller_skins, "initial Practice Range selection");
        assert_eq!(
            world
                .advance_input(&mut scene, &viewer, RETAIL_QUANTA, 8)
                .unwrap(),
            (1, false)
        );
        assert_eq!(
            world.body.map(|body| body.hero),
            role.is_none().then_some(contract.selected)
        );
        if role.is_none() {
            let close = world
                .controller_pending
                .expect("first pick awaits the opening frame");
            assert!(
                !close.select_open && !close.skins,
                "first possession must enable the H binding"
            );
        }
        world.present(&scene, FIRST_TICK + 6).unwrap();
        assert!(!world.has_input_work());
    }
}

#[test]
fn deferred_hero_pick_respects_seat_ack_and_expires_on_a_new_team_or_world() {
    let heroes = serde_json::json!({
        format!("0x{SOLDIER:016X}"): {"name":"Synthetic", "class":"Damage", "body":"0x0400000000002F01"},
    });
    let mut scene = PreparedScene::fixture_for_owner_admission(
        HeroCatalog::from_json(&heroes.to_string()).unwrap(),
    );
    let mut world = WorldDelivery::new(OWNER);
    let choose = |world: &mut WorldDelivery, scene: &PreparedScene, hero| {
        world.queue_game_message(
            scene.heroes(),
            FIRST_TICK,
            Duration::ZERO,
            pick_hero(OWNER, hero),
        );
    };
    choose(&mut world, &scene, SOLDIER);
    assert!(world.deferred_hero_pick.is_none());
    world.started = Some(FIRST_TICK);
    world.created.insert(OWNER);
    world.present(&scene, FIRST_TICK).unwrap();
    world.queue_player_seat(
        crate::match_scene::player_seat_update(OWNER, 0, 0, false, false).unwrap(),
    );
    choose(&mut world, &scene, SOLDIER);
    assert!(!world.has_input_work());
    choose(&mut world, &scene, 0);
    assert!(world.deferred_hero_pick.is_none());
    choose(&mut world, &scene, SOLDIER);
    let seat = world
        .ready()
        .into_iter()
        .find(|r| matches!(r.record.delivery, Delivery::PlayerSeat { .. }))
        .unwrap();
    let record = seat.tracked();
    world.sent(&[seat.index]);
    world.acknowledge(outcome(Arc::clone(&record), false), Duration::ZERO);
    assert!(!world.has_input_work());
    let retry = world
        .ready()
        .into_iter()
        .find(|r| matches!(r.record.delivery, Delivery::PlayerSeat { .. }))
        .unwrap();
    world.sent(&[retry.index]);
    world.presentation_due = false;
    world.acknowledge(outcome(record, true), Duration::ZERO);
    assert!(world.presentation_due);
    world.present(&scene, FIRST_TICK + 2).unwrap();
    assert!(world.has_input_work());
    world.change_viewer_team(1, scene.simulation_mut());
    assert!(!world.has_input_work());
    world.queue_player_seat(
        crate::match_scene::player_seat_update(OWNER, 1, 0, false, true).unwrap(),
    );
    choose(&mut world, &scene, SOLDIER);
    world.change_viewer_team(
        crate::room_primitives::SPECTATOR_TEAM,
        scene.simulation_mut(),
    );
    choose(&mut world, &scene, SOLDIER);
    assert!(world.deferred_hero_pick.is_none());
    world.change_viewer_team(0, scene.simulation_mut());
    choose(&mut world, &scene, SOLDIER);
    assert!(world.deferred_hero_pick.is_some());
    world.clear();
    assert!(world.deferred_hero_pick.is_none());
}

#[test]
fn same_hero_pick_retries_a_halted_script() {
    #[derive(serde::Deserialize)]
    struct Contract {
        schema_version: u32,
        input: Input,
        expected: Vec<u64>,
    }

    #[derive(serde::Deserialize)]
    struct Input {
        hero: u64,
        cases: Vec<Case>,
    }

    #[derive(serde::Deserialize)]
    struct Case {
        scripted: bool,
        input_fault: bool,
    }

    let Contract {
        schema_version,
        input,
        expected,
    } = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/owner-hero-reselect-v1.json"
    ))
    .unwrap();
    assert_eq!(schema_version, 1);
    assert_eq!(input.cases.len(), expected.len());

    let hero = input.hero;
    let heroes = serde_json::json!({
        format!("0x{hero:016X}"): {
            "name": "Synthetic tank", "class": "Tank", "body": "0x0400000000000713",
        },
    });
    let viewer = PlayerAppearance {
        entity: OWNER,
        slot: 0,
        team: 0,
        card: &PlayerCard::default(),
    };
    let choose = |world: &mut WorldDelivery, scene: &mut PreparedScene, tick| {
        world.queue_game_message(scene.heroes(), tick, Duration::ZERO, pick_hero(OWNER, hero));
        assert_eq!(
            world
                .advance_input(scene, &viewer, RETAIL_QUANTA, 16)
                .unwrap(),
            (1, false)
        );
    };

    for (case, generation) in input.cases.into_iter().zip(expected) {
        let mut scene = PreparedScene::fixture_for_owner_admission(
            HeroCatalog::from_json(&heroes.to_string()).unwrap(),
        );
        let input_fault = Arc::new(AtomicBool::new(false));
        let startup_fault = Arc::new(AtomicBool::new(false));
        let reject = Arc::clone(&startup_fault);
        let fail = Arc::clone(&input_fault);
        let scripted = case.scripted;
        scene.owner_body_factory = Some(Arc::new(move |_, spawn, _| {
            if reject.load(Ordering::Relaxed) {
                return Err(io::Error::other("synthetic startup failure"));
            }
            Ok(scripted.then(|| {
                let runtime: Box<dyn OwnerBodyRuntime> = Box::new(synthetic_owner(
                    spawn.entity,
                    spawn.frame,
                    Arc::clone(&fail),
                ));
                runtime
            }))
        }));
        let mut world = WorldDelivery::new(OWNER);
        world.started = Some(FIRST_TICK);
        world.created.insert(OWNER);
        world.input.processed = Some(FIRST_TICK);
        world
            .controller
            .full_owner(FIRST_TICK, |_| Ok(crate::bits::BitWriter::new()))
            .unwrap();
        choose(&mut world, &mut scene, FIRST_TICK);
        let original = world.active_body_id().unwrap();
        assert_eq!(world.body_script.is_some(), scripted);

        let command = forward(FIRST_TICK + 1);
        input_fault.store(case.input_fault, Ordering::Relaxed);
        world.queue_commands(command.frame, &[command]);
        assert_eq!(
            world
                .advance_input(&mut scene, &viewer, RETAIL_QUANTA, 16)
                .unwrap(),
            (1, false)
        );
        assert_eq!(world.body_script.is_some(), scripted && !case.input_fault);
        assert_eq!(world.active_body_id(), Some(original));
        input_fault.store(false, Ordering::Relaxed);

        world.select_open = true;
        if case.input_fault {
            startup_fault.store(true, Ordering::Relaxed);
            choose(&mut world, &mut scene, command.frame);
            assert_eq!(world.active_body_id(), Some(original));
            assert!(world.select_open);
            startup_fault.store(false, Ordering::Relaxed);
        }

        choose(&mut world, &mut scene, command.frame);
        let selected = world.active_body_id().unwrap();
        assert_eq!(selected.generation, generation);
        assert_eq!(world.body.unwrap().hero, hero);
        assert_eq!(world.command_ack(command.frame + 1), command.frame);
        assert_eq!(world.body_script.is_some(), scripted);
        assert!(!world.select_open);
        assert_eq!(selected != original, case.input_fault);
        assert_eq!(
            scene.simulation().player_body(original).is_none(),
            case.input_fault
        );
        assert_eq!(
            scene
                .simulation()
                .player_body(selected)
                .unwrap()
                .runtime
                .is_some(),
            scripted
        );

        if case.input_fault {
            let next = forward(command.frame + 1);
            world.queue_commands(next.frame, &[next]);
            assert_eq!(
                world
                    .advance_input(&mut scene, &viewer, RETAIL_QUANTA, 16)
                    .unwrap(),
                (1, false)
            );
            assert_eq!(world.body_script.as_ref().unwrap().frame, next.frame);
        }
    }
}


#[test]
fn hero_change_revalidates_room_on_open_and_confirmation() {
    use crate::{game_parameters::OPEN_OR_CLOSE, map_environment::EnvironmentCatalog};
    let case: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/hero-change-room-v1.json"
    )).unwrap();
    let first = SOLDIER;
    let second = CASSIDY;
    let heroes = serde_json::json!({
        format!("0x{first:016X}"): {"name":"First","class":"Damage","body":"0x0400000000000711"},
        format!("0x{second:016X}"): {"name":"Second","class":"Damage","body":"0x0400000000000712"}
    });
    let mut scene = PreparedScene::fixture_for_owner_admission(
        HeroCatalog::from_json(&heroes.to_string()).unwrap()
    );
    // Shift the synthetic volume to this fixture's configured spawn.
    let spawn = scene.map().spawn_point(0, 0).unwrap().0;
    let mut room = case["room"].clone();
    for axis in 0..3 { room["boxes"][0][4+axis] = serde_json::json!(spawn[axis]); }
    let env = serde_json::json!({"version":1,"maps":{
        format!("0x{:016X}",scene.map().map_guid): {"lethal_volumes":[], "hero_rooms":[room]}
    }});
    let environment = EnvironmentCatalog::from_json(&env.to_string()).unwrap().for_map(scene.map().map_guid);
    scene.simulation_mut().set_environment(environment);
    let viewer = PlayerAppearance {entity:OWNER,slot:0,team:0,card:&PlayerCard::default()};
    let mut world = WorldDelivery::new(OWNER);
    world.started = Some(FIRST_TICK);
    world.created.insert(OWNER);
    world.controller.full_owner(FIRST_TICK, |_| Ok(crate::bits::BitWriter::new())).unwrap();
    world.controller.arrived(1);
    let send = |world: &mut WorldDelivery, scene: &mut PreparedScene, message: Message| {
        world.queue_game_message(scene.heroes(), FIRST_TICK, Duration::ZERO, message);
        world.advance_input(scene, &viewer, RETAIL_QUANTA, 16).unwrap();
    };
    send(&mut world, &mut scene, pick_hero(OWNER,first));
    let original = world.active_body_id().expect("initial pick remains possible");
    assert!(scene.can_change_hero(original,0));
    send(&mut world, &mut scene, picker_message(OWNER,OPEN_OR_CLOSE,picker_open_parameters(OWNER)));
    assert!(world.select_open);
    let outside = [spawn[0]+5.0,spawn[1],spawn[2]];
    let mover = scene.player_spawn_mover_at(0x0400_0000_0000_0711,0,outside,0).unwrap();
    scene.simulation_mut().player_body_mut(original).unwrap().mover = mover;
    assert!(!scene.can_change_hero(original,0));
    send(&mut world, &mut scene, pick_hero(OWNER,second));
    assert_eq!(world.active_body_id(),Some(original),"late confirmation is refused");
    assert!(!world.select_open);
    send(&mut world, &mut scene, picker_message(OWNER,OPEN_OR_CLOSE,picker_open_parameters(OWNER)));
    assert!(!world.select_open,"H outside must not reopen");
    send(&mut world, &mut scene, pick_hero(OWNER,second));
    assert_eq!(world.active_body_id(),Some(original),"direct request is refused");
    let mover = scene.player_spawn_mover_at(0x0400_0000_0000_0711,0,spawn,0).unwrap();
    scene.simulation_mut().player_body_mut(original).unwrap().mover = mover;
    send(&mut world, &mut scene, picker_message(OWNER,OPEN_OR_CLOSE,picker_open_parameters(OWNER)));
    assert!(world.select_open,"returning to spawn re-enables H");
    world.temporary_control = Some(TemporaryControlDelivery {
        source: original,
        lease: TemporaryControl {
            key: crate::script_init::MoveToKey {instance:1,raw:0,activation:1,start_ms:0},
            target: 0xc010_7100,
        },
        active: true,
        possession_acked: true,
        stream: BodyStream::new(0xc010_7100),
    });
    send(&mut world, &mut scene, picker_message(OWNER,OPEN_OR_CLOSE,picker_open_parameters(OWNER)));
    assert!(!world.select_open,"remote control does not authorize the picker at the original body");
    send(&mut world, &mut scene, pick_hero(OWNER,second));
    assert_eq!(world.active_body_id(),Some(original),"cannot switch while a remote vehicle is controlled");
    world.temporary_control = None;
    send(&mut world, &mut scene, pick_hero(OWNER,second));
    assert_ne!(world.active_body_id(),Some(original));
    assert_eq!(world.body.unwrap().hero,second);
}

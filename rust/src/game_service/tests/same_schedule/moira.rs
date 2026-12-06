use super::*;
use crate::game_combat::RoomScriptRequests;

#[test]
#[ignore = "requires the 104319 Practice Range and Moira's stock weapon graphs"]
fn prepared_moira_spray_heals_a_living_ally_without_a_kill_feed_entry() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/npc-nameplate-staged-admission-v1.json"
    ))
    .unwrap();
    let wound = contract["allied_health"]["bot_damage"].as_f64().unwrap();
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let moira = scene.heroes().find_hero("Moira").unwrap().guid;
    let (ally, maximum) = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|bot| bot.spawn.team == 0 && bot.spawn.route.is_empty())
        .map(|bot| (bot.entity, bot.spawn.health))
        .unwrap();
    let attacker = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|bot| bot.spawn.team == 1)
        .unwrap()
        .entity;
    let [x, y, z] = scene.map().spawn_point(0, 0).unwrap().0;
    scene.simulation_mut().body_mut(ally).unwrap().position = [x - 3.5, y, z];
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let mut state = State::new(Arc::clone(&schemas), PatrolScript::load().unwrap());
    let ticket = state
        .open_match(
            MATCH,
            GameMap::practice_range(),
            player(),
            Some(WorldStart::new(scene, PlayerCard::default())),
            Duration::ZERO,
        )
        .unwrap()
        .remove(0);
    let server = UdpSocket::bind(local()).unwrap();
    let mut client = Client::new(server.local_addr().unwrap(), &ticket);
    let setup = startup::join_observed(
        &mut state,
        &server,
        &mut client,
        &schemas,
        (ally, moira),
        &mut Default::default(),
        |_, _, _| {},
    );
    state.rooms.get_mut(&MATCH).unwrap().members[&ticket.conn]
        .peer
        .as_mut()
        .unwrap()
        .observed_receipts = None;
    let mut heals = std::collections::BTreeSet::new();
    let mut hurt_on_wire = false;
    let mut full_on_wire = false;
    let mut first_full = None;
    for elapsed in 1..=220_u32 {
        let now = setup.now + Duration::from_micros(u64::from(elapsed) * u64::from(RETAIL_QUANTA));
        let frame = setup.tick + elapsed;
        if elapsed == 65 {
            let room = state
                .rooms
                .get_mut(&MATCH)
                .unwrap()
                .world
                .as_mut()
                .unwrap()
                .scene
                .simulation_mut();
            room.prepare_spatial_frame(frame).unwrap();
            let mut damage = RoomScriptRequests::default();
            assert!(damage.queue_health(&room.spatial_frame().unwrap(), ally, -wound));
            room.settle_test_script_requests(attacker, damage.take(), frame)
                .unwrap();
            assert_eq!(room.body_healths().unwrap()[&ally], maximum - wound);
        }
        let buttons = if (78..200).contains(&elapsed) {
            crate::commands::FIRE
        } else {
            0
        };
        client.send(ACK, command_batch(frame, 1, -16384, buttons, false));
        startup::receive_request(&mut state, &server, now);
        while state.advance_input(now).unwrap() {}
        let previous = state.clock.frame();
        state.tick(&server, now, 0).unwrap();
        let room = state.rooms[&MATCH]
            .world
            .as_ref()
            .unwrap()
            .scene
            .simulation();
        if elapsed >= 65 {
            let health = room.body_healths().unwrap()[&ally];
            assert!(
                (maximum - wound..=maximum).contains(&health),
                "ally health {health}"
            );
            let projection = room
                .enemy_projections()
                .unwrap()
                .find(|p| p.snapshot.entity == ally)
                .unwrap();
            let bot = projection
                .snapshot
                .instances
                .values()
                .find(|i| i.graph == 0x0c18)
                .unwrap();
            assert!(
                !matches!(bot.states.get(&8).map(|s| &s.kind),
                Some(crate::script_init::StateKind::ClientPulse { count, .. }) if *count > 0),
                "Moira's healing spray triggered the friendly bot's kill feed at frame {frame}"
            );
            if elapsed >= 78 && health == maximum {
                first_full.get_or_insert(elapsed);
            }
        }
        if state.clock.frame() / SEND_EVERY == previous / SEND_EVERY {
            continue;
        }
        let packet = client.receive();
        assert!(client.window.accept(packet.seq));
        for record in world_records(&schemas, &packet)
            .into_iter()
            .filter(|r| r.entity == ally)
        {
            let Some(health) = record.total_health else {
                continue;
            };
            hurt_on_wire |= f64::from(health) == maximum - wound;
            full_on_wire |= hurt_on_wire && f64::from(health) == maximum;
        }
        for item in messages(&schemas, &packet) {
            if item.message.id != 25002 {
                continue;
            }
            let Value::Struct(heal) = &item.message.fields[&0x78] else {
                panic!("heal confirmation")
            };
            let Value::Struct(target) = &heal[&0] else {
                panic!("healed target")
            };
            if target[&0] == Value::Unsigned(u64::from(ally)) && heals.insert(item.sequence) {
                assert!(matches!(heal[&4], Value::Unsigned(amount) if amount > 0));
                assert!(
                    first_full.is_none_or(|full| elapsed <= full + 16),
                    "continuing to spray a full-health ally produced extra healing credit"
                );
            }
        }
        client.send(ACK, Vec::new());
        startup::receive_request(&mut state, &server, now);
    }
    assert!(
        first_full.is_some() && hurt_on_wire && full_on_wire && !heals.is_empty(),
        "healing spray: first full {first_full:?}, hurt frame {hurt_on_wire}, full frame {full_on_wire}, notices {heals:?}"
    );
    let room = state
        .rooms
        .get_mut(&MATCH)
        .unwrap()
        .world
        .as_mut()
        .unwrap()
        .scene
        .simulation_mut();
    let stats = &room
        .scoreboard_mut()
        .player(player_entity(0))
        .unwrap()
        .stats;
    let credited = stats.value(crate::game_stats::HEALING);
    assert!(
        (credited - wound).abs() < 0.001,
        "credited {credited} HP for a {wound} HP wound"
    );
    assert_eq!(stats.value(crate::game_stats::ELIMINATIONS), 0.0);
}

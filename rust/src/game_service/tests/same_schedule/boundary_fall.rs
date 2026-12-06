use super::*;
use crate::game_stats::DEATHS;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

fn check_fall(assets: &SceneAssets, schemas: &Arc<Schemas>, hero: u64, route: usize) {
    let scene = assets.prepare(GameMap::practice_range()).unwrap();
    let bot = scene.simulation().bodies().unwrap().next().unwrap().entity;
    let mut state = State::new(Arc::clone(schemas), PatrolScript::load().unwrap());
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
        schemas,
        (bot, hero),
        &mut Default::default(),
        |_, _, _| {},
    );
    let owner = player_entity(0);
    let mut generations = BTreeSet::new();
    let mut death = None;
    let mut respawn = None;
    // Public 104319 regression routes recorded in issue 13. Start over the
    // landing surfaces so the actual mover, map collision and gravity run.
    let exterior = [[22.081, -6.0, 27.876], [97.860, -6.0, 0.615]][route % 2];
    for elapsed in 1..=360_u32 {
        let now = setup.now + Duration::from_micros(u64::from(elapsed) * u64::from(RETAIL_QUANTA));
        let tick = setup.tick + elapsed;
        if elapsed == 5 || elapsed == 65 {
            let scene = &mut state
                .rooms
                .get_mut(&MATCH)
                .unwrap()
                .world
                .as_mut()
                .unwrap()
                .scene;
            let template = scene
                .simulation()
                .player_body_by_owner(owner)
                .unwrap()
                .body_template;
            let start = if elapsed == 5 {
                [66.530, 0.0, 32.664]
            } else {
                exterior
            };
            let mover = scene.player_spawn_mover_at(template, 0, start, 0).unwrap();
            scene
                .simulation_mut()
                .player_body_by_owner_mut(owner)
                .unwrap()
                .mover = mover;
        }
        client.send(ACK, command_batch(tick, 1, 0, 0, false));
        startup::receive_request(&mut state, &server, now);
        while state.advance_input(now).unwrap() {}
        let previous = state.clock.frame();
        state.tick(&server, now, 0).unwrap();
        let sim = state
            .rooms
            .get_mut(&MATCH)
            .unwrap()
            .world
            .as_mut()
            .unwrap()
            .scene
            .simulation_mut();
        let actor = sim.player_body_by_owner(owner).unwrap();
        assert_eq!(actor.hero, hero);
        generations.insert(actor.id.generation);
        if elapsed == 64 {
            assert!(
                actor.alive() && (actor.mover.pose().position[1] + 2.0).abs() < 0.25,
                "hero {hero:X} must stand on the lower walkway, got {:?}",
                actor.mover.pose().position
            );
        }
        if !actor.alive() {
            assert!(elapsed >= 65, "safe walkway killed {hero:X}");
            assert!(actor.mover.pose().position[1] <= -10.0);
            death.get_or_insert(tick);
        } else if death.is_some() {
            respawn.get_or_insert(tick);
        }
        if state.clock.frame() / SEND_EVERY != previous / SEND_EVERY {
            let packet = client.receive();
            assert!(client.window.accept(packet.seq));
            client.send(ACK, Vec::new());
            startup::receive_request(&mut state, &server, now);
        }
    }
    let elapsed =
        respawn.expect("missing replacement") - death.expect("missing environmental death");
    assert!(
        (187..=189).contains(&elapsed),
        "hero {hero:X} respawn delay {elapsed}"
    );
    assert_eq!(
        generations.len(),
        2,
        "hero {hero:X} received extra replacements"
    );
    let sim = state
        .rooms
        .get_mut(&MATCH)
        .unwrap()
        .world
        .as_mut()
        .unwrap()
        .scene
        .simulation_mut();
    assert_eq!(
        sim.scoreboard_mut()
            .player(owner)
            .unwrap()
            .stats
            .value(DEATHS),
        1.0
    );
}

#[test]
#[ignore = "requires 104319 map boundaries and the retail hero runtimes"]
fn prepared_all_heroes_fall_die_once_and_respawn_after_three_seconds() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let roster: Vec<_> = assets
        .heroes()
        .heroes()
        .map(|h| (h.guid, h.name.clone()))
        .collect();
    assert_eq!(roster.len(), 32);
    let cursor = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let i = cursor.fetch_add(1, Ordering::Relaxed);
                    let Some((guid, name)) = roster.get(i) else {
                        break;
                    };
                    check_fall(&assets, &schemas, *guid, i);
                    eprintln!("{name} survived the walkway and respawned once after the fall");
                }
            });
        }
    });
}

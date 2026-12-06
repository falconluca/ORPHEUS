use super::*;
use crate::{
    game_clock::TICK_PERIOD, game_link::Packet, game_service::tests::harness::world_records,
    jam_codec::Schemas, room_primitives::MAP_ENTITY_BIT, vitals::Death,
};
use std::collections::{BTreeMap, BTreeSet};

#[test]
#[ignore = "requires the 104319 Practice Range with authored health pack identities"]
fn prepared_health_packs_use_their_map_transforms_and_respawn_after_pickup() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/map-health-pack-lifecycle-v1.json"
    ))
    .unwrap();
    let dir = std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&dir).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let map_key = format!("0x{:016X}", scene.map().map_guid);
    let load = |name| -> Json {
        serde_json::from_slice(&std::fs::read(dir.join("data").join(name)).unwrap()).unwrap()
    };
    let maps = load("game_maps_174.json");
    let placements: BTreeMap<u32, &str> = maps[&map_key]["health_packs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["placeable"].as_u64().unwrap() as u32,
                row["kind"].as_str().unwrap(),
            )
        })
        .collect();
    let environment = load("map_environment_174.json");
    let positions: BTreeMap<u32, [f64; 3]> = environment["maps"][&map_key]["health_packs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["placeable"].as_u64().unwrap() as u32,
                serde_json::from_value(row["position"].clone()).unwrap(),
            )
        })
        .collect();
    assert_eq!(positions.len(), placements.len());
    let schemas = Schemas::load(dir.join("data/game_schemas_174.json")).unwrap();
    let hero = scene.heroes().find_hero("Roadhog").unwrap().guid;
    let viewer = PlayerAppearance {
        entity: OWNER,
        slot: 0,
        team: 0,
        card: &PlayerCard::default(),
    };
    let mut egress = GameEgress::default();
    let (mut world, body, mut tick) = select_practice_hero(&mut scene, &viewer, hero, &mut egress);
    let mut sequence = tick - FIRST_TICK;
    let mut dropped = false;
    let mut deliver = |scene: &mut PreparedScene, world: &mut WorldDelivery, tick: u32| {
        let mut operations = BTreeSet::new();
        for _ in 0..48 {
            sequence += 1;
            world.present(scene, tick).unwrap();
            world
                .queue_custom_mode_presentation(scene, tick, viewer.team, tick * TICK_PERIOD)
                .unwrap();
            let (payload, sent) = transmit(
                world,
                Some(scene.simulation_mut()),
                &mut egress,
                tick,
                sequence,
            );
            let packet = Packet {
                payload,
                ..Default::default()
            };
            let mut frame = Vec::new();
            for record in world_records(&schemas, &packet) {
                let flat = record.entity ^ MAP_ENTITY_BIT;
                if !placements.contains_key(&flat) {
                    continue;
                }
                if let Some(op) = record.operation {
                    if op == 1 {
                        assert_eq!(record.map_placement, Some((flat, false)));
                    } else {
                        assert_eq!(op, 3);
                    }
                    frame.push((flat, op));
                }
            }
            let lose = !dropped && !frame.is_empty();
            transport_outcome(world, &mut egress, sent.sequence, !lose);
            dropped |= lose;
            if !lose {
                operations.extend(frame);
            }
        }
        operations
    };
    let initial = deliver(&mut scene, &mut world, tick);
    assert_eq!(initial, placements.keys().map(|&k| (k, 1)).collect());
    let template = scene.simulation().player_body(body).unwrap().body_template;
    let spawn = scene
        .simulation()
        .player_body(body)
        .unwrap()
        .mover
        .pose()
        .position;
    let put_at = |scene: &mut PreparedScene, pos| {
        let mover = scene.player_spawn_mover_at(template, 0, pos, 0).unwrap();
        scene.simulation_mut().player_body_mut(body).unwrap().mover = mover;
    };
    let health = |scene: &PreparedScene| {
        scene
            .simulation()
            .player_body(body)
            .unwrap()
            .vitals()
            .unwrap()
            .total()
    };
    let step = |scene: &mut PreparedScene, tick| {
        let (room, queries) = scene.bot_simulation();
        room.finish_tick(&queries, tick, tick * TICK_PERIOD)
            .unwrap();
    };
    for kind in ["small", "large"] {
        let (&flat, _) = placements.iter().find(|(_, size)| **size == kind).unwrap();
        let position = positions[&flat];
        assert_ne!(position, [0.; 3]);
        let start_hp = contract["starting_health"].as_f64().unwrap();
        let difference = health(&scene) - start_hp;
        tick += 1;
        scene
            .simulation_mut()
            .damage_player_body_by_wire(
                body,
                difference,
                Death {
                    time: (tick * TICK_PERIOD).as_secs_f64(),
                    frame: tick,
                    killer: 0,
                },
                None,
            )
            .unwrap();
        put_at(&mut scene, position);
        step(&mut scene, tick);
        let healed = health(&scene) - start_hp;
        assert_eq!(healed, contract[kind]["heal"].as_f64().unwrap());
        assert_eq!(
            deliver(&mut scene, &mut world, tick),
            BTreeSet::from([(flat, 3)])
        );
        put_at(&mut scene, spawn);
        let millis = contract[kind]["respawn_ms"].as_u64().unwrap();
        let duration = millis.div_ceil(TICK_PERIOD.as_millis() as u64) as u32;
        tick += duration - 1;
        step(&mut scene, tick);
        assert!(deliver(&mut scene, &mut world, tick).is_empty());
        tick += 1;
        step(&mut scene, tick);
        assert_eq!(
            deliver(&mut scene, &mut world, tick),
            BTreeSet::from([(flat, 1)])
        );
        eprintln!(
            "{kind} pack {flat} at {position:?}: healed {healed} HP and reappeared after {duration} ticks"
        );
    }
    assert!(dropped);
}

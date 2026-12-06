use super::*;
use crate::{
    collision_cache::{CollisionCache, Mesh, Triangle},
    collision_scene::CollisionScene,
    commands::Command,
    game_bots::BotCatalog,
    game_combat::{PosedHitscan, ShotContext},
    game_hitscan::{HitDefinition, HitTargetPolicy, Impact, RayAmplification, TargetPose},
    mover_settings::MoverCatalog,
    projectile_flight::{ProjectileBallistics, ProjectileFlight},
    scene_assets::BotQueries,
};
use serde_json::json;

const SOURCE: u32 = 0xa000_0201;
const RECEIVER: u32 = 0xc008_7110;
const DEFINITION: u64 = 0x0400_0000_0000_7110;
const LOADOUT: u64 = 0x0b90_0000_0000_7110;

fn contract() -> Json {
    serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/ray-amplification-surface-v1.json"
    ))
    .unwrap()
}

fn graphs(no_modifiers: bool) -> Arc<GraphStore> {
    let fixture = contract();
    let modifier = |pos, state, stat, children: Json| {
        let child_states: Vec<_> = children
            .as_array()
            .unwrap()
            .iter()
            .map(|link| link[0].as_u64().unwrap() - 1)
            .collect();
        json!({
            "pos":pos,"state":state,"rid":pos,"class":"STUStatescriptStateCombatModFilter",
            "fields":{"m_2BBEEAB8":1,"m_60703B1E":stat,"m_41B10FF2":0,
                "m_50530EAB":{"$":"STUConfigVarInt","m_value":1},
                "m_5CFFCBAE":fixture["modifiers"]["excluded_tags"],
                "m_F7872851":{"$":"STU_B5A0CAF0"},
                "m_subgraphPlug":{"$":"Plug","links":children,"m_FF3DAF1E":child_states}}
        })
    };
    let mut nodes = if no_modifiers {
        json!([])
    } else {
        json!([
            {"pos":0,"rid":0,"state":null,"class":"STUStatescriptEntry",
                "fields":{"m_outPlug":{"$":"Plug","links":[[3,"m_beginPlug"]]}}},
            modifier(1,0,"0x0D80000000000317",json!([[2,"m_beginPlug"]])),
            modifier(2,1,"0x0D80000000000319",json!([])),
            {"pos":3,"rid":3,"state":2,"class":"STUStatescriptStateWait",
                "fields":{"m_2BBEEAB8":1,"m_timeout":{"$":"STUConfigVarFloat","m_value":8.0},
                    "m_subgraphPlug":{"$":"Plug","links":[[1,"m_beginPlug"]],"m_FF3DAF1E":[0]}}}
        ])
    };
    for node in nodes.as_array_mut().unwrap() {
        node["uid"] = json!(node["pos"].as_u64().unwrap() + 1);
        node["remote"] = json!(-1);
        node["client_only"] = json!(0);
        node["server_only"] = json!(0);
    }
    let receiver = json!({"model":"000000007110.00C","resource":"000000007110.098",
        "triangles":fixture["surface"]["triangles"],"default_flags":7});
    Arc::new(GraphStore::from_json(&serde_json::to_vec(&json!({
        "version":1,"missing":[],"bodies":{},"graphs":[{
            "index":0x7110,"items":4,"nodes":nodes,"entries":if no_modifiers {json!([])} else {json!([0])},
            "states":if no_modifiers {json!([])} else {json!([1,2,3])},"remote":[],"sync_vars":[],"containers":{},"unknown_nodes":[],"fields":{},
            "header":{"m_nodesBitCount":3,"m_statesBitCount":3,"m_remoteSyncNodesBitCount":3,"m_syncVarsBitCount":1}
        }],"entities":{"0x0400000000007110":{
            "name":"Synthetic amplifier","graphs":[{"graph":0x7110,"m_75408640":0}],
            "manager":null,"weapons":[],"pet_component_absent":false,
            "raycast_receiver":{"model":"000000007110.00C","resource":"000000007110.098",
                "triangles":fixture["surface"]["triangles"],"default_flags":0,
                "overrides":[{"queries":["00000000010B.097"],"m_8EB25F67":1,"m_C258455A":1}]}
        },"0x0400000000007111":{"name":"Synthetic barrier","graphs":[],"weapons":[],
            "pet_component_absent":false,"raycast_receiver":receiver}}
    })).unwrap()).unwrap())
}

fn room(team: u8, position: Vec3, no_modifiers: bool) -> (RoomSimulation, u32) {
    let bots = BotCatalog::from_json(
        &json!({
            "heroes":{"0x01":{"name":"Fixture target","body":"0x0400000000007120","health":100}},
            "maps":{"0x03":{"hints":{},"spawners":[{"hero":"0x01","team":team,
                "position":position,"rotation":[0,0,0,1],"graphs":[]}]}}
        })
        .to_string(),
    )
    .unwrap()
    .make(3, |_| Default::default());
    let target = bots[0].entity;
    let mut room = RoomSimulation::new(bots).unwrap();
    room.script_graphs = Some((graphs(no_modifiers), 0));
    (room, target)
}

fn surface(room: &mut RoomSimulation, team: u8, z: f64, health: Option<f64>) {
    room.spawn_room_pet(
        SOURCE,
        team,
        RECEIVER,
        DEFINITION,
        None,
        [0., 0., z],
        0,
        health,
        None,
        1,
    );
    assert!(room.room_pets.contains_key(&RECEIVER));
}

fn hit() -> HitDefinition {
    HitDefinition {
        tags: DamageTags::EMPTY,
        amount: 20.,
        loadout: Some(LOADOUT),
        critical: 1.,
        falloff: None,
    }
}

fn impact() -> Impact {
    Impact {
        boost_sources: Default::default(),
        tags: DamageTags::EMPTY,
        entity: 7,
        distance: 10.,
        damage: 20.,
        critical: false,
        loadout: Some(LOADOUT),
        impulse: None,
        geometry: None,
    }
}

fn target(z: f64) -> TargetPose {
    TargetPose {
        feet: [0., 0., z],
        height: 2.,
        radius: 0.3,
        eye: 1.5,
    }
}

fn ballistics(speed: f64) -> ProjectileBallistics {
    ProjectileBallistics {
        speed,
        lifetime: 2.,
        max_distance: None,
        radius: 0.,
        terrain_radius: 0.,
        definition: None,
        direct: Some(hit()),
        blast: None,
        terrain_rebound: None,
    }
}

fn ground(wall: Option<f64>) -> CollisionScene {
    let Some(z) = wall else {
        return crate::game_combat::tests::fixture_ground();
    };
    let cache = CollisionCache {
        header: serde_json::from_value(
            json!({"meshes":[[4,2]],"hulls":0,"models":0,"placements":0,"identifiers":[]}),
        )
        .unwrap(),
        meshes: vec![Mesh {
            vertices: vec![
                [-5., -2., z as f32],
                [-5., 5., z as f32],
                [5., 5., z as f32],
                [5., -2., z as f32],
            ],
            triangles: vec![
                Triangle {
                    corners: [0, 1, 2],
                    wings: [-1; 3],
                    mask: 0x18,
                    surface: 0,
                },
                Triangle {
                    corners: [0, 2, 3],
                    wings: [-1; 3],
                    mask: 0x18,
                    surface: 0,
                },
            ],
        }],
        hulls: vec![],
        models: vec![],
        placements: vec![],
    };
    CollisionScene::movement_probe(&cache, &Default::default()).unwrap()
}

#[test]
fn ray_amplification_fixture_settles_only_crossed_allied_surfaces() {
    let fixture = contract();
    let movers = MoverCatalog::default();
    for case in fixture["cases"].as_array().unwrap() {
        let side = case["side"].as_f64().unwrap();
        let (mut room, target) = room(
            case["target_team"].as_u64().unwrap() as u8,
            [side, 0., 10.],
            case["no_modifiers"].as_bool().unwrap_or(false),
        );
        surface(
            &mut room,
            case["surface_team"].as_u64().unwrap() as u8,
            case["surface_z"].as_f64().unwrap(),
            None,
        );
        if case["retire"].as_bool() == Some(true) {
            room.despawn_room_pet(RECEIVER);
        }
        let healing = case["healing"].as_bool().unwrap_or(false);
        if healing {
            room.state_mut(target).unwrap().unwrap().vitals.damage(
                60.,
                Death {
                    time: 0.,
                    frame: 1,
                    killer: SOURCE,
                },
            );
        }
        let initial = room.body_healths().unwrap()[&target];
        let ground = ground(case["wall_z"].as_f64());
        let queries = BotQueries::new(false, &movers, &ground, None);
        let mut hit = hit();
        if let Some(tag) = case["tag"].as_str() {
            assert!(hit.tags.push(crate::accounts::parse_guid(tag).unwrap()));
        }
        let policy = HitTargetPolicy {
            healing,
            affects_allies: healing,
            affects_enemies: !healing,
        };
        let result = room
            .hitscan_with_policy(
                &queries,
                PosedHitscan {
                    source: SOURCE,
                    origin: [side, 1., 0.],
                    direction: [0., 0., 1.],
                    command: Command {
                        frame: 10,
                        ..Default::default()
                    },
                    shot_frame: 10,
                    reach: 30.,
                    hit,
                },
                policy,
                ShotContext {
                    team: 0,
                    quanta: 16,
                    tick: 10,
                    now: Duration::from_secs(1),
                },
                |_| true,
            )
            .unwrap();
        let actual = room.body_healths().unwrap()[&target] - initial;
        let expected = case["amount"].as_f64().unwrap() * if healing { 1. } else { -1. };
        assert_eq!(actual, expected, "{}", case["name"]);
        if let Some(result) = result {
            assert_eq!(result.notices[0].is_some(), true);
            assert_eq!(result.damage.amount, expected.abs());
        }
    }
}

#[test]
fn projectile_amplification_orders_targets_and_keeps_a_crossing_after_retirement() {
    let (mut room, _) = room(1, [0., 0., 10.], false);
    surface(&mut room, 0, 5., None);
    let surfaces = room.amplification_surfaces(SOURCE, Some(0), false, 1);
    let mut piercing =
        ProjectileFlight::new(ballistics(1000.), [0., 1., 0.], [0., 0., 1.], Some(0))
            .unwrap()
            .with_piercing(true);
    let targets = [(8, target(10.)), (7, target(3.))];
    piercing
        .advance_combat_amplified(
            1,
            &targets,
            None,
            |_, _, _, _| Ok(None),
            |origin, direction, reach| surfaces.crossings(origin, direction, reach),
            |_| false,
        )
        .unwrap();
    let impacts = piercing.drain_piercing_impacts();
    assert_eq!(
        impacts
            .iter()
            .map(|hit| (hit.entity, hit.damage))
            .collect::<Vec<_>>(),
        vec![(7, 20.), (8, 40.)]
    );
    assert!(impacts[0].boost_sources.as_slice().is_empty());
    assert_eq!(impacts[1].boost_sources.as_slice(), &[RECEIVER]);
    assert_eq!(impacts[1].loadout, Some(LOADOUT));

    let mut flight =
        ProjectileFlight::new(ballistics(200.), [0., 1., 0.], [0., 0., 1.], Some(0)).unwrap();
    for tick in 1..=2 {
        assert!(
            flight
                .advance_combat_amplified(
                    tick,
                    &[(8, target(10.))],
                    None,
                    |_, _, _, _| Ok(None),
                    |origin, direction, reach| surfaces.crossings(origin, direction, reach),
                    |_| false
                )
                .unwrap()
                .is_none()
        );
    }
    room.despawn_room_pet(RECEIVER);
    let retired = room.amplification_surfaces(SOURCE, Some(0), false, 3);
    let mut end = None;
    for tick in 3..=4 {
        end = flight
            .advance_combat_amplified(
                tick,
                &[(8, target(10.))],
                None,
                |_, _, _, _| Ok(None),
                |origin, direction, reach| retired.crossings(origin, direction, reach),
                |_| false,
            )
            .unwrap();
        if end.is_some() {
            break;
        }
    }
    let end = end.unwrap();
    assert_eq!(end.impacts[0].damage, 40.);
    assert_eq!(end.impacts[0].loadout, Some(LOADOUT));
    assert_eq!(end.impacts[0].boost_sources.as_slice(), &[RECEIVER]);
}

#[test]
fn amplification_uses_native_any_required_exclusion_added_tags_and_receiver_dedup() {
    let mut modifier = RayModifier {
        stat: DAMAGE,
        multiplicative: false,
        value: 1.,
        required: DamageTags::EMPTY,
        excluded: DamageTags::EMPTY,
        added: DamageTags::EMPTY,
        source: Some(SOURCE),
    };
    for tag in [1, 2] {
        assert!(modifier.required.push(tag));
    }
    assert!(modifier.excluded.push(3));
    assert!(modifier.added.push(4));
    let mut amplification = RayAmplification::default();
    for _ in 0..2 {
        amplification.cross(SurfaceCrossing {
            distance: 5.,
            receiver: RECEIVER,
            modifiers: vec![modifier.clone()],
        });
    }
    let mut absent = impact();
    amplification.apply(&mut absent, false);
    assert_eq!(absent.damage, 20.);
    let mut eligible = impact();
    assert!(eligible.tags.push(2));
    amplification.apply(&mut eligible, false);
    assert_eq!(eligible.damage, 40.);
    assert_eq!(eligible.tags.as_slice(), &[2, 4]);
    assert_eq!(eligible.boost_sources.as_slice(), &[SOURCE]);
    assert_eq!(eligible.loadout, Some(LOADOUT));
    let mut excluded = impact();
    assert!(excluded.tags.push(2));
    assert!(excluded.tags.push(3));
    amplification.apply(&mut excluded, false);
    assert_eq!(excluded.damage, 20.);
    assert!(excluded.boost_sources.as_slice().is_empty());
    let mut heal = impact();
    assert!(heal.tags.push(2));
    amplification.apply(&mut heal, true);
    assert_eq!(heal.damage, 20.);
}

#[test]
fn amplification_stops_for_destroyed_and_expired_receiver_lifetimes() {
    for destroyed in [false, true] {
        let (mut room, _) = room(1, [0., 0., 10.], false);
        surface(&mut room, 0, 5., destroyed.then_some(100.));
        assert_eq!(
            room.amplification_surfaces(SOURCE, Some(0), false, 1)
                .crossings([0., 1., 0.], [0., 0., 1.], 10.)
                .len(),
            1
        );
        if destroyed {
            room.damage_barrier_or_deployable(RECEIVER, true, 100., SOURCE, 2, Duration::ZERO);
        } else {
            room.advance_deployables_at(600, Duration::from_millis(9600));
        }
        assert!(
            room.amplification_surfaces(SOURCE, Some(0), false, 600)
                .crossings([0., 1., 0.], [0., 0., 1.], 10.)
                .is_empty()
        );
    }
}

#[test]
fn projectile_amplification_follows_bounced_segments_and_ignores_splash_rays() {
    let (mut room, _) = room(1, [0., 0., 10.], false);
    surface(&mut room, 0, 5., None);
    let surfaces = room.amplification_surfaces(SOURCE, Some(0), false, 1);
    let mut bounced = ProjectileBallistics::from_fields(
        &json!({
            "m_projectileSpeed":{"$":"STUConfigVarFloat","m_value":2000.},
            "m_projectileLifetime":{"$":"STUConfigVarFloat","m_value":1.},
            "m_E365DB20":{"$":"STU_3FE1A93B",
                "m_D9EFD182":{"$":"STUConfigVarBool","m_value":1},
                "m_360294F0":{"$":"STUConfigVarInt","m_value":1}}
        }),
        |config| script_expr::evaluate(config, &mut EmptyContext),
    )
    .unwrap()
    .unwrap();
    bounced.direct = Some(hit());
    let mut flight = ProjectileFlight::new(bounced, [0., 1., 0.], [0., 0., 1.], Some(0)).unwrap();
    let mut segments = Vec::new();
    let end = flight
        .advance_combat_amplified(
            1,
            &[(8, target(-3.))],
            None,
            |origin, direction, reach, _| {
                let distance = (8. - origin[2]) / direction[2];
                Ok(
                    (direction[2] > 0. && (0.0..=reach).contains(&distance)).then_some(
                        crate::static_ray::SurfaceHit {
                            distance,
                            normal: [0., 0., -1.],
                        },
                    ),
                )
            },
            |origin, direction, reach| {
                segments.push((origin, direction, reach));
                surfaces.crossings(origin, direction, reach)
            },
            |_| false,
        )
        .unwrap()
        .unwrap();
    assert!(segments.len() >= 2);
    assert!(segments[0].1[2] > 0. && segments[1].1[2] < 0.);
    assert_eq!(
        end.impacts[0].damage, 40.,
        "crossing the same panel on the return path must not stack"
    );
    assert_eq!(end.impacts[0].boost_sources.as_slice(), &[RECEIVER]);

    let mut splash = ballistics(200.);
    splash.direct = None;
    splash.lifetime = 0.016;
    splash.blast = Some(crate::projectile_flight::Blast {
        hit: hit(),
        rings: vec![(20., 1.)],
        self_damage_scale: 0.,
        self_knockback_scale: 0.,
        knockback: None,
        detonate_on_expiry: true,
    });
    let mut flight = ProjectileFlight::new(splash, [0., 1., 0.], [0., 0., 1.], Some(0)).unwrap();
    let end = flight
        .advance_combat_amplified(
            1,
            &[(8, target(10.))],
            None,
            |_, _, _, _| Ok(None),
            |origin, direction, reach| surfaces.crossings(origin, direction, reach),
            |_| false,
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        end.impacts[0].damage, 20.,
        "a blast visibility ray cannot amplify a projectile that expired before the panel"
    );
    assert!(end.impacts[0].boost_sources.as_slice().is_empty());
}

#[test]
fn ana_projectile_keeps_amplified_instant_and_timer_amounts_and_weapon_credit() {
    use crate::{
        contact_world::ContactWorld,
        game_combat::{AdmittedFlight, PlayerBodyState},
        game_replication::BodyId,
        mover::Mover,
        mover_settings::MoverSettings,
    };
    let movers = MoverCatalog::default();
    let ground = ground(None);
    let queries = BotQueries::new(false, &movers, &ground, None);
    for healing in [false, true] {
        let (mut room, target) = room(if healing { 0 } else { 1 }, [0., 0., 10.], false);
        if healing {
            room.state_mut(target).unwrap().unwrap().vitals.damage(
                80.,
                Death {
                    time: 0.,
                    frame: 1,
                    killer: SOURCE,
                },
            );
        }
        let owner = BodyId {
            entity: SOURCE,
            generation: 1,
        };
        let mover = Mover::new(
            MoverSettings::default(),
            Arc::new(ContactWorld::new(Vec::new()).unwrap()),
            [0., 0., 0.],
            0,
            0,
        )
        .unwrap();
        room.spawn_player_body(
            PlayerBodyState::new(owner, SOURCE - 1, 0, 0, 0, mover, None, 9, None)
                .with_body_template(0x0400_0000_0000_1424),
        )
        .unwrap();
        surface(&mut room, 0, 5., None);
        let mut profile = ballistics(2000.);
        profile.direct.as_mut().unwrap().amount = 75.;
        let flight = ProjectileFlight::new(profile, [0., 1., 0.], [0., 0., 1.], Some(9))
            .unwrap()
            .with_target_policy(HitTargetPolicy {
                healing,
                affects_allies: healing,
                affects_enemies: !healing,
            });
        let template = crate::game_combat::tests::flight_fixture(owner, 1.);
        let launch = AdmittedFlight {
            expiry_volley: None,
            flight,
            presentation: None,
            ..template
        };
        let before = room.body_healths().unwrap()[&target];
        room.advance_projectiles(
            &queries,
            1,
            owner,
            vec![launch],
            ShotContext {
                team: 0,
                quanta: 16,
                tick: 10,
                now: Duration::from_secs(1),
            },
            |_| true,
        )
        .unwrap();
        let after = room.body_healths().unwrap()[&target];
        assert_eq!(
            (after - before).abs(),
            37.5,
            "amplified Ana instant quarter"
        );
        let status = &room.actor_statuses[&target];
        let delayed = if healing {
            status.hot_per_tick
        } else {
            status.dot_per_tick
        };
        assert!((delayed - 112.5 / 37.).abs() < 1e-8);
        if !healing {
            let provenance = status.dot_impact.unwrap();
            assert_eq!(provenance.loadout, Some(LOADOUT));
            assert_eq!(provenance.boost_sources.as_slice(), &[RECEIVER]);
            assert!(
                !provenance.critical
                    && provenance.impulse.is_none()
                    && provenance.geometry.is_none()
            );
        }
        room.step_status_effects(11);
        let after_tick = room.body_healths().unwrap()[&target];
        assert!(
            ((after_tick - after).abs() - delayed).abs() < 1e-5,
            "timer must consume the amplified remainder once"
        );
    }
}

#[test]
fn amplification_reaches_barriers_only_after_the_shared_receiver_crossing() {
    use crate::{
        contact_world::ContactWorld,
        game_combat::{AdmittedFlight, PlayerBodyState},
        game_replication::BodyId,
        mover::Mover,
        mover_settings::MoverSettings,
    };
    let movers = MoverCatalog::default();
    let ground = ground(None);
    let queries = BotQueries::new(false, &movers, &ground, None);
    for projectile in [false, true] {
        for (z, expected) in [(3., 20.), (8., 40.)] {
            let (mut room, _) = room(1, [0., 0., 10.], false);
            let owner = BodyId {
                entity: SOURCE,
                generation: 1,
            };
            if projectile {
                let mover = Mover::new(
                    MoverSettings::default(),
                    Arc::new(ContactWorld::new(Vec::new()).unwrap()),
                    [0., 0., 0.],
                    0,
                    0,
                )
                .unwrap();
                room.spawn_player_body(PlayerBodyState::new(
                    owner,
                    SOURCE - 1,
                    0,
                    0,
                    0,
                    mover,
                    None,
                    9,
                    None,
                ))
                .unwrap();
            }
            surface(&mut room, 0, 5., None);
            let barrier = RECEIVER + 1;
            room.spawn_room_pet(
                SOURCE + 100,
                1,
                barrier,
                DEFINITION + 1,
                None,
                [0., 0., z],
                0,
                Some(100.),
                None,
                1,
            );
            if projectile {
                let flight =
                    ProjectileFlight::new(ballistics(1000.), [0., 1., 0.], [0., 0., 1.], Some(9))
                        .unwrap();
                let template = crate::game_combat::tests::flight_fixture(owner, 1.);
                room.advance_projectiles(
                    &queries,
                    1,
                    owner,
                    vec![AdmittedFlight {
                        expiry_volley: None,
                        flight,
                        presentation: None,
                        ..template
                    }],
                    ShotContext {
                        team: 0,
                        quanta: 16,
                        tick: 10,
                        now: Duration::from_secs(1),
                    },
                    |_| true,
                )
                .unwrap();
            } else {
                room.hitscan(
                    &queries,
                    PosedHitscan {
                        source: SOURCE,
                        origin: [0., 1., 0.],
                        direction: [0., 0., 1.],
                        command: Command {
                            frame: 10,
                            ..Default::default()
                        },
                        shot_frame: 10,
                        reach: 30.,
                        hit: hit(),
                    },
                    ShotContext {
                        team: 0,
                        quanta: 16,
                        tick: 10,
                        now: Duration::from_secs(1),
                    },
                    |_| true,
                )
                .unwrap();
            }
            let health = room.room_pets[&barrier].vitals.as_ref().unwrap().total();
            assert_eq!(
                100. - health,
                expected,
                "projectile={projectile}, barrier z={z}"
            );
        }
    }
}

#[test]
#[ignore = "requires the prepared 104319 authored Matrix graph and receiver metadata"]
fn prepared_matrix_transfers_native_modifiers_and_caster_credit_without_changing_weapon() {
    use crate::{
        contact_world::ContactWorld, game_combat::PlayerBodyState, game_replication::BodyId,
        mover::Mover, mover_settings::MoverSettings, script_graph::RoomSpatialNeeds,
    };
    let root = std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let graphs = Arc::new(GraphStore::load(root.join("data/game_graphs_174.json.gz")).unwrap());
    let native = contract()["prepared_104319"].clone();
    let definition = asset_guid(&native["definition"]).unwrap();
    let receiver = graphs.raycast_receiver(definition).unwrap();
    assert_eq!(
        receiver.resource,
        native["receiver_resource"].as_str().unwrap()
    );
    assert_eq!(receiver.default_flags, 0);
    assert_eq!(receiver.triangles.len(), 4);
    let mut room = RoomSimulation::new(Vec::new()).unwrap();
    room.script_graphs = Some((graphs, crate::game_content::PRACTICE_RANGE_MODE));
    room.enable_spatial_queries(false, Arc::new(ground(None)), RoomSpatialNeeds::Queries);
    let owner = BodyId {
        entity: SOURCE,
        generation: 1,
    };
    let mover = Mover::new(
        MoverSettings::default(),
        Arc::new(ContactWorld::new(Vec::new()).unwrap()),
        [0., 0., 0.],
        0,
        0,
    )
    .unwrap();
    room.spawn_player_body(PlayerBodyState::new(
        owner,
        SOURCE - 1,
        0,
        0,
        0,
        mover,
        None,
        10,
        None,
    ))
    .unwrap();
    room.prepare_spatial_frame(10).unwrap();
    room.spawn_room_pet_with_owner(
        SOURCE,
        0,
        RECEIVER,
        definition,
        None,
        [0., 0., 5.],
        0,
        None,
        None,
        10,
        Some(SOURCE - 1),
    );
    let caller = Site {
        entity: SOURCE,
        instance: 1,
        graph: 0x1902,
        node: Some(54),
    };
    room.play_pet_script(
        RECEIVER,
        caller,
        &PlayScript {
            source: SOURCE,
            graph: native["lifetime_graph"].as_u64().unwrap() as u32,
            policy: 2,
            auto_retire: false,
            parameters: vec![(0x2b, Value::Float(8.))],
            overrides: vec![],
        },
        10,
    );
    assert!(
        room.room_pets[&RECEIVER].component.is_some(),
        "native Matrix must keep its room VM"
    );
    for healing in [false, true] {
        let mut hit = impact();
        room.amplify_ray_impact(
            SOURCE + 100,
            Some(0),
            false,
            10,
            [0., 1., 0.],
            [0., 0., 1.],
            &mut hit,
            healing,
        );
        assert_eq!(
            hit.damage, 40.,
            "native authored outgoing modifier healing={healing}"
        );
        assert_eq!(hit.loadout, Some(LOADOUT));
        assert_eq!(
            hit.boost_sources.as_slice(),
            &[SOURCE],
            "0AC(F76) resolves the caster body"
        );
        for tag in [0x0d80_0000_0000_3fce, 0x0d80_0000_0000_54aa] {
            let mut excluded = impact();
            assert!(excluded.tags.push(tag));
            room.amplify_ray_impact(
                SOURCE + 100,
                Some(0),
                false,
                10,
                [0., 1., 0.],
                [0., 0., 1.],
                &mut excluded,
                healing,
            );
            assert_eq!(excluded.damage, 20.);
            assert!(excluded.boost_sources.as_slice().is_empty());
        }
    }
    room.advance_deployables_at(611, Duration::from_millis(9776));
    let mut expired = impact();
    room.amplify_ray_impact(
        SOURCE + 100,
        Some(0),
        false,
        611,
        [0., 1., 0.],
        [0., 0., 1.],
        &mut expired,
        false,
    );
    assert_eq!(
        expired.damage, 20.,
        "the authored timer must release amplification"
    );
    eprintln!(
        "prepared 104319 Matrix receiver0051/query010B, outgoing0317+0319, exclusion3FCE+54AA and source0AC(F76) passed headless"
    );
}

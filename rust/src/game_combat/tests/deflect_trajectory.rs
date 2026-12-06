use super::*;
use crate::{
    commands::Command,
    game_clock::TICK_PERIOD,
    contact_world::ContactWorld,
    game_replication::{BodyStep, OwnerBodyRuntime},
    mover::Mover,
    mover_settings::{MoverCatalog, MoverSettings},
    script_init::{DeflectState, HitTags, InitFault, Snapshot},
    script_player::fixture_body_factory,
    script_snapshot_wire::SnapshotEncoder,
    vitals::{Damage, Death, Vitals},
};
use serde_json::{Value as Json, json};

// The authored VM publishes this exact control API. Keep all health and
// damage processing in the real body runtime and room production path.
struct Deflector(Box<dyn OwnerBodyRuntime>, bool);
impl OwnerBodyRuntime for Deflector {
    fn receive_applied_damage(
        &mut self,
        damage: crate::game_combat::AppliedDamage,
    ) -> std::io::Result<()> {
        self.0.receive_applied_damage(damage)
    }
    fn begin_state(&mut self, instance: u16, raw: u16) -> Result<(), InitFault> {
        self.0.begin_state(instance, raw)
    }
    fn receive_room_message(
        &mut self,
        sender: u32,
        message: crate::script_init::RoomMessage,
    ) -> Result<usize, InitFault> {
        self.0.receive_room_message(sender, message)
    }
    fn receive_host_event(
        &mut self,
        event: crate::script_init::HostEvent,
        context: crate::script_init::HostHealthContext,
    ) -> Result<usize, InitFault> {
        self.0.receive_host_event(event, context)
    }
    fn receive_authored_hit_feedback(
        &mut self,
        event: crate::script_init::HostEvent,
        context: &crate::script_init::HostHealthContext,
        variant: f32,
    ) -> Result<usize, InitFault> {
        self.0
            .receive_authored_hit_feedback(event, context, variant)
    }
    fn receive_authored_elimination_feedback(
        &mut self,
        target: Arc<crate::script_init::HealthTargetFacts>,
    ) -> Result<usize, InitFault> {
        self.0.receive_authored_elimination_feedback(target)
    }
    fn deflect_state(&self) -> Option<DeflectState> {
        Some(DeflectState {
            reflect: self.1,
            half_angle_deg: 90.,
        })
    }
    fn snapshot(&self) -> Option<&Snapshot> {
        self.0.snapshot()
    }
    fn encoder(&self) -> SnapshotEncoder<'_> {
        self.0.encoder()
    }
    fn advance(&mut self, c: Command, m: &Mover, s: BodyStep) -> std::io::Result<()> {
        self.0.advance(c, m, s)
    }
    fn frame_ms(&self) -> u32 {
        self.0.frame_ms()
    }
    fn vitals(&self) -> Option<&Vitals> {
        self.0.vitals()
    }
    fn take_vitals(&mut self) -> Option<Vitals> {
        self.0.take_vitals()
    }
    fn heal(&mut self, amount: f64) -> f64 {
        self.0.heal(amount)
    }
    fn receive_damage(&mut self, amount: f64, source: Death, tags: &HitTags) -> Damage {
        self.0.receive_damage(amount, source, tags)
    }
    fn publish_death(
        &mut self,
        killer: u32,
        impact: Option<&Impact>,
        source: Option<DeathSourceFacts>,
    ) -> Result<(), InitFault> {
        self.0.publish_death(killer, impact, source)
    }
    fn take_health_update(&mut self) -> Option<crate::world::Component> {
        self.0.take_health_update()
    }
}

fn fixture() -> Json {
    serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/deflect-aimed-trajectory-v1.json"
    ))
    .unwrap()
}

fn setup(case: &Json) -> (RoomSimulation, [BodyId; 3]) {
    let (factory, spawn) = fixture_body_factory();
    let mut room = RoomSimulation::new(Vec::new()).unwrap();
    let ids = std::array::from_fn(|i| BodyId {
        entity: spawn.entity + i as u32,
        generation: 1,
    });
    for (index, key) in ["shooter", "deflector", "aimed_target"]
        .into_iter()
        .enumerate()
    {
        let point: Vec3 = serde_json::from_value(case["input"][key].clone()).unwrap();
        let yaw = if index == 1 {
            case["input"]["deflector_yaw"].as_i64().unwrap() as i32
        } else {
            0
        };
        let mover = Mover::new(
            MoverSettings::default(),
            Arc::new(ContactWorld::new(Vec::new()).unwrap()),
            point,
            yaw,
            0x18,
        )
        .unwrap();
        let mut owner_spawn = spawn;
        owner_spawn.entity = ids[index].entity;
        owner_spawn.controller += index as u32;
        owner_spawn.slot = index as u8;
        owner_spawn.pose = mover.pose();
        let runtime: Box<dyn OwnerBodyRuntime> = Box::new(factory.start(owner_spawn).unwrap());
        let runtime: Box<dyn OwnerBodyRuntime> = if index == 1 {
            Box::new(Deflector(
                runtime,
                case["input"]
                    .get("reflect")
                    .and_then(Json::as_bool)
                    .unwrap_or(true),
            ))
        } else {
            runtime
        };
        room.spawn_player_body(PlayerBodyState::new(
            ids[index],
            owner_spawn.controller,
            index as u8,
            if index == 1 { 0 } else { 1 },
            crate::game_heroes::SOLDIER,
            mover,
            Some(runtime),
            FIXTURE_CONTEXT.tick,
            None,
        ))
        .unwrap();
    }
    (room, ids)
}

fn wall(case: &Json, enabled: bool) -> crate::collision_scene::CollisionScene {
    use crate::collision_cache::{CollisionCache, Mesh, Triangle};
    if !enabled {
        return fixture_ground();
    }
    let x = case["input"]["wall_x"].as_f64().unwrap() as f32;
    let cache = CollisionCache {
        header: serde_json::from_value(
            json!({"meshes":[[4,2]],"hulls":0,"models":0,"placements":0,"identifiers":[]}),
        )
        .unwrap(),
        meshes: vec![Mesh {
            vertices: vec![[x, 0., -20.], [x, 5., -20.], [x, 5., 1.], [x, 0., 1.]],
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
    crate::collision_scene::CollisionScene::movement_probe(&cache, &Default::default()).unwrap()
}

fn health(room: &RoomSimulation, id: BodyId) -> f64 {
    room.player_body(id).unwrap().vitals().unwrap().total()
}

fn run_projectile(blocked: bool) {
    let case = fixture();
    let (mut room, ids) = setup(&case);
    let ground = wall(&case, blocked);
    let movers = MoverCatalog::default();
    let queries = BotQueries::new(false, &movers, &ground, None);
    let mut context = ShotContext {
        team: 1,
        ..FIXTURE_CONTEXT
    };
    let mut launch = flight_fixture(ids[0], case["input"]["speed"].as_f64().unwrap());
    let token = launch.token;
    let mut point: Vec3 = serde_json::from_value(case["input"]["shooter"].clone()).unwrap();
    point[1] += 1.;
    let damage = case["input"]["damage"].as_f64().unwrap();
    launch.flight = ProjectileFlight::new(
        ProjectileBallistics {
            speed: case["input"]["speed"].as_f64().unwrap(),
            lifetime: 3.,
            max_distance: None,
            radius: 0.,
            terrain_radius: 0.,
            definition: Some(0x0400_0000_0000_072c),
            terrain_rebound: None,
            direct: Some(HitDefinition {
                tags: HitTags::EMPTY,
                amount: damage,
                loadout: Some(0x0b40_0000_0000_0234),
                critical: 1.,
                falloff: None,
            }),
            blast: None,
        },
        point,
        [0., 0., 1.],
        Some(context.tick),
    )
    .unwrap();
    let before = ids.map(|id| health(&room, id));
    let mut launches = vec![launch];
    let mut observed_continuation = false;
    let mut terminal = Vec::new();
    let mut kill_feed = Vec::new();
    for offset in 1..=case["input"]["ticks"].as_u64().unwrap() as u32 {
        context.tick = FIXTURE_CONTEXT.tick + offset;
        context.now = FIXTURE_CONTEXT.now + TICK_PERIOD * offset;
        let (outcomes, hits) = room
            .advance_projectiles(
                &queries,
                7,
                ids[0],
                std::mem::take(&mut launches),
                context,
                |_| true,
            )
            .unwrap();
        assert_eq!(
            health(&room, ids[0]),
            before[0],
            "a reflection must never apply immediate fake damage to the original shooter"
        );
        assert_eq!(
            health(&room, ids[1]),
            before[1],
            "deflector remains protected"
        );
        if offset == 12 {
            assert!(
                outcomes.is_empty(),
                "transport cannot complete the projectile at the reflection point"
            );
            assert_eq!(
                health(&room, ids[2]),
                before[2],
                "the aimed target is reached after actual flight time"
            );
            observed_continuation = true;
        }
        terminal.extend(outcomes);
        for hit in hits {
            for notice in hit.notices.into_iter().flatten() {
                if let crate::game_combat_messages::CombatNotice::Elimination {
                    killer,
                    victim,
                    loadout,
                    ..
                } = notice
                {
                    kill_feed.push((killer, victim, loadout));
                }
            }
        }
    }
    assert!(observed_continuation);
    assert_eq!(
        terminal.len(),
        1,
        "one terminal outcome after reflected wall/actor contact"
    );
    assert!(
        matches!(terminal[0],FlightOutcome::Ended {token:observed,impact:true,..} if observed==token)
    );
    if blocked {
        assert!(kill_feed.is_empty());
        assert_eq!(
            health(&room, ids[2]),
            before[2],
            "the reflected ray must obey a wall between Genji and the aimed target"
        );
    } else {
        assert_eq!(
            kill_feed,
            vec![(ids[1].entity, ids[2].entity, 0x0b40_0000_0000_0234)],
            "reflected kill feed retains the actual weapon and credits Genji"
        );
        let vitals = room.player_body(ids[2]).unwrap().vitals().unwrap();
        assert_eq!(vitals.total(), 0.);
        assert_eq!(
            vitals.death().unwrap().killer,
            ids[1].entity,
            "kill credit follows the deflector, independently of the transport owner"
        );
    }
}

#[test]
fn deflect_projectile_continues_toward_aimed_third_actor_with_deflector_credit() {
    run_projectile(false)
}
#[test]
fn deflect_projectile_continues_until_a_wall_and_cannot_damage_through_it() {
    run_projectile(true)
}

#[test]
fn deflect_hitscan_resolves_the_aimed_third_actor_and_obeys_walls() {
    for blocked in [false, true] {
        let case = fixture();
        let (mut room, ids) = setup(&case);
        let ground = wall(&case, blocked);
        let movers = MoverCatalog::default();
        let queries = BotQueries::new(false, &movers, &ground, None);
        let mut origin: Vec3 = serde_json::from_value(case["input"]["shooter"].clone()).unwrap();
        origin[1] += 1.;
        let before = ids.map(|id| health(&room, id));
        let _ = room
            .hitscan(
                &queries,
                PosedHitscan {
                    source: ids[0].entity,
                    origin,
                    direction: [0., 0., 1.],
                    command: Command {
                        frame: FIXTURE_CONTEXT.tick,
                        ..Default::default()
                    },
                    shot_frame: FIXTURE_CONTEXT.tick,
                    reach: 50.,
                    hit: HitDefinition {
                        tags: HitTags::EMPTY,
                        amount: 250.,
                        critical: 1.,
                        loadout: Some(0x0b40_0000_0000_0234),
                        falloff: None,
                    },
                },
                ShotContext {
                    team: 1,
                    ..FIXTURE_CONTEXT
                },
                |_| true,
            )
            .unwrap();
        assert_eq!(health(&room, ids[0]), before[0]);
        assert_eq!(health(&room, ids[1]), before[1]);
        if blocked {
            assert_eq!(health(&room, ids[2]), before[2]);
        } else {
            assert_eq!(health(&room, ids[2]), 0.);
            assert_eq!(
                room.player_body(ids[2])
                    .unwrap()
                    .vitals()
                    .unwrap()
                    .death()
                    .unwrap()
                    .killer,
                ids[1].entity
            );
        }
    }
}

#[test]
fn deflect_npc_projectile_uses_the_same_aimed_trajectory_and_wall_limit() {
    for blocked in [false, true] {
        let case = fixture();
        let (mut room, ids) = setup(&case);
        let ground = wall(&case, blocked);
        let movers = MoverCatalog::default();
        let queries = BotQueries::new(false, &movers, &ground, None);
        let mut point: Vec3 = serde_json::from_value(case["input"]["shooter"].clone()).unwrap();
        point[1] += 1.;
        let flight = ProjectileFlight::new(
            ProjectileBallistics {
                speed: 60.,
                lifetime: 3.,
                max_distance: None,
                radius: 0.,
                terrain_radius: 0.,
                terrain_rebound: None,
                definition: Some(0x0400_0000_0000_072c),
                direct: Some(HitDefinition {
                    tags: HitTags::EMPTY,
                    amount: 250.,
                    critical: 1.,
                    falloff: None,
                    loadout: Some(0x0b40_0000_0000_0234),
                }),
                blast: None,
            },
            point,
            [0., 0., 1.],
            Some(FIXTURE_CONTEXT.tick),
        )
        .unwrap();
        let handle = room
            .world
            .spawn(crate::script_enemy::EnemyProjectile {
                source: ids[0].entity,
                team: 1,
                flight,
                damage_tags: Arc::from([]),
                split: None,
            })
            .id();
        room.enemy_projectiles.push(handle);
        let mut damage = Vec::new();
        for offset in 1..=70 {
            room.advance_enemy_projectiles(&queries, FIXTURE_CONTEXT.tick + offset, &mut damage)
                .unwrap();
            assert!(
                damage.iter().all(|hit| hit.target == ids[2].entity),
                "a reflection never creates direct damage against the old source"
            );
            if offset == 12 {
                assert_eq!(
                    room.enemy_projectiles.len(),
                    1,
                    "NPC projectile remains alive during the physical return"
                );
                assert!(damage.is_empty());
            }
        }
        if blocked {
            assert!(damage.is_empty());
        } else {
            assert_eq!(damage.len(), 1);
            assert_eq!(
                (damage[0].source, damage[0].target, damage[0].amount),
                (ids[1].entity, ids[2].entity, 250.)
            );
            assert_eq!(
                damage[0].impact.unwrap().loadout,
                Some(0x0b40_0000_0000_0234)
            );
        }
    }
}

#[test]
fn projectile_absorption_ends_token_without_damage_splash_status_or_impact_spawn() {
    let mut case = fixture();
    case["input"]["reflect"] = json!(false);
    let (mut room, ids) = setup(&case);
    // Both downstream actors can receive the large hostile splash if the
    // absorption hook ever executes impact delivery before retiring the shot.
    room.player_body_mut(ids[2]).unwrap().team = 0;
    let ground = fixture_ground();
    let movers = MoverCatalog::default();
    let queries = BotQueries::new(false, &movers, &ground, None);
    let mut launch = flight_fixture(ids[0], 60.);
    let token = launch.token;
    let hit = HitDefinition {
        tags: HitTags::EMPTY,
        amount: 25.,
        critical: 1.,
        falloff: None,
        loadout: Some(0x0b40_0000_0000_0234),
    };
    launch.flight = ProjectileFlight::new(
        ProjectileBallistics {
            speed: 60.,
            lifetime: 3.,
            max_distance: None,
            radius: 0.,
            terrain_radius: 0.,
            terrain_rebound: None,
            definition: Some(0x0400_0000_0000_072c),
            direct: Some(hit),
            blast: Some(crate::projectile_flight::Blast {
                hit,
                rings: vec![(20., 1.)],
                self_damage_scale: 1.,
                self_knockback_scale: 0.,
                knockback: None,
                detonate_on_expiry: false,
            }),
        },
        [0., 1., -8.],
        [0., 0., 1.],
        Some(FIXTURE_CONTEXT.tick),
    )
    .unwrap();
    launch.stun = Some(Stun { ticks: 60 });
    launch.impact_spawn = Some(crate::game_projectiles::ImpactSpawn {
        definition: 0x0400_0000_00aa_0172,
        on_spawn_graph: None,
    });
    let before = ids.map(|id| health(&room, id));
    let before_objects = (room.room_pets.len(), room.room_deployables.len());
    let mut launches = vec![launch];
    let mut terminal = Vec::new();
    for offset in 1..=70 {
        let context = ShotContext {
            team: 1,
            tick: FIXTURE_CONTEXT.tick + offset,
            now: FIXTURE_CONTEXT.now + TICK_PERIOD * offset,
            ..FIXTURE_CONTEXT
        };
        let (outcomes, hits) = room
            .advance_projectiles(
                &queries,
                7,
                ids[0],
                std::mem::take(&mut launches),
                context,
                |_| true,
            )
            .unwrap();
        assert!(
            hits.is_empty(),
            "absorption cannot produce a direct or splash hit"
        );
        assert_eq!(
            ids.map(|id| health(&room, id)),
            before,
            "no actor is damaged by an absorbed projectile"
        );
        assert!(
            room.actor_statuses.is_empty() && room.status_scripts.is_empty(),
            "absorbed control payload must not apply status"
        );
        assert!(
            ids.into_iter()
                .all(|id| !room.player_body(id).unwrap().mover.is_stunned())
        );
        assert_eq!(
            (room.room_pets.len(), room.room_deployables.len()),
            before_objects,
            "no impact actor may be spawned"
        );
        terminal.extend(outcomes);
    }
    assert_eq!(terminal.len(), 1);
    assert!(
        matches!(terminal[0],FlightOutcome::Ended {token:observed,impact:false,..} if observed==token),
        "absorption terminates the original token without an impact"
    );
    assert!(
        !room.projectiles.contains_key(&7),
        "absorbed flight cannot remain alive or reflect later"
    );
    assert!(
        room.player_cues.is_empty(),
        "absorption emits no hit or elimination feedback"
    );
}

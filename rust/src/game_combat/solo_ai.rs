//! Server-controlled player bodies for the local Play vs AI queue.

use std::{f64::consts::TAU, io, sync::Arc, time::Duration};

use crate::{
    commands::{Command, FIRE},
    game_body::{BodyCreate, BodyView, body_create},
    game_bots::BOT_CONTROLLER_BASE,
    game_content::SOLO_AI_TEAM_SIZE,
    game_heroes::SOLDIER,
    game_instance::RETAIL_QUANTA,
    game_replication::{
        BodyId, BodyStep, OwnerBodyRuntime, advance_body_runtime, stage_scripted_motion,
    },
    match_scene::team_bit,
    projectile_flight::ProjectileFlight,
    scene_assets::{BotQueries, PreparedScene},
    script_enemy::{EnemyProjectile, EnemyTarget},
    script_player::OwnerBodySpawn,
    script_snapshot_wire::View,
    world::SkinTheme,
};

use super::{
    BOT_RESPAWN_TIME, PlayerBodyState, PosedProjectile, PosedShot, RoomSimulation, SeatedBotInfo,
    ShotContext, norm,
    observed_projectiles::{ObservedShot, StockShotBatch},
    script_eye_position,
};

const AIM_UNITS: f64 = 65_536.0 / TAU;
const FIRE_RANGE: f64 = 21.0;
const APPROACH_RANGE: f64 = 11.0;

pub(super) struct HeroPilot {
    seat: SeatedBotInfo,
    spawn: usize,
}

impl PreparedScene {
    pub(crate) fn prepare_solo_heroes(&mut self) -> io::Result<()> {
        if self.owner_body_factory.is_none() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the local AI queue requires native hero scripts",
            ));
        }
        let hero = self.heroes().get(SOLDIER).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "missing Soldier: 76 for the local AI queue",
            )
        })?;
        let mut pilots = Vec::new();
        for (team, spawn) in (1..SOLO_AI_TEAM_SIZE)
            .map(|spawn| (0, spawn))
            .chain((0..SOLO_AI_TEAM_SIZE).map(|spawn| (1, spawn)))
        {
            let slot = pilots.len() as u8 + 1;
            let controller = BOT_CONTROLLER_BASE | (u32::from(slot) << 8);
            self.player_spawn_mover_at(hero.body, team, usize::from(spawn))?;
            pilots.push(HeroPilot {
                seat: SeatedBotInfo {
                    slot,
                    controller,
                    body: controller | 1,
                    hero: hero.guid,
                    team,
                    name: format!("{} ({slot})", hero.name),
                },
                spawn: usize::from(spawn),
            });
        }
        self.simulation_mut().solo_ai = pilots;
        Ok(())
    }

    pub(crate) fn advance_solo_heroes(&mut self, tick: u32, now: Duration) -> io::Result<()> {
        if !self.simulation().solo_ai_has_human() {
            return Ok(());
        }
        let due: Vec<_> = self
            .simulation()
            .solo_ai
            .iter()
            .filter(|pilot| {
                self.simulation()
                    .player_body_by_owner(pilot.seat.controller)
                    .is_none_or(|body| {
                        body.vitals()
                            .and_then(|vitals| vitals.death())
                            .is_some_and(|death| {
                                now.as_secs_f64() >= death.time + BOT_RESPAWN_TIME.as_secs_f64()
                            })
                    })
            })
            .map(|pilot| (pilot.seat.clone(), pilot.spawn))
            .collect();
        for (seat, spawn) in due {
            self.spawn_solo_hero(seat, spawn, tick.saturating_sub(1))?;
        }

        let (room, queries) = self.bot_simulation();
        room.step_solo_heroes(&queries, tick, now)
    }

    fn spawn_solo_hero(&mut self, seat: SeatedBotInfo, spawn: usize, frame: u32) -> io::Result<()> {
        let hero = self.heroes().get(seat.hero).expect("prepared AI hero");
        let mover = self.player_spawn_mover_at(hero.body, seat.team, spawn)?;
        let movement = mover.pose();
        let generation = self
            .simulation()
            .next_player_generation(seat.controller, 0)?;
        let entity = seat.controller | (((generation - 1) % 255 + 1) as u32);
        let id = BodyId { entity, generation };
        let team_bit = team_bit(seat.team)?;
        let runtime = self
            .owner_body_runtime(
                hero,
                OwnerBodySpawn {
                    slot: seat.slot,
                    controller: seat.controller,
                    entity,
                    body_filter: team_bit,
                    frame,
                    pose: movement,
                    eye_position: script_eye_position(hero.guid, &mover),
                    skin: 0,
                    quanta: RETAIL_QUANTA,
                },
            )?
            .ok_or_else(|| {
                io::Error::other(format!("{} has no usable AI body runtime", hero.name))
            })?;
        let create = body_create(
            BodyCreate {
                entity,
                hero,
                team_bit,
                position: movement.position,
                yaw: movement.yaw,
                skin: SkinTheme::default(),
                vitals: runtime.vitals(),
            },
            BodyView::Observer,
            self.pools(),
        );
        let state = PlayerBodyState::new(
            id,
            seat.controller,
            seat.slot,
            seat.team,
            hero.guid,
            mover,
            Some(runtime),
            frame,
            Some(create),
        )
        .with_body_template(hero.body);
        self.simulation_mut().spawn_player_body(state)?;
        Ok(())
    }
}

impl RoomSimulation {
    pub(crate) fn solo_ai_enabled(&self) -> bool {
        !self.solo_ai.is_empty()
    }

    fn solo_ai_has_human(&self) -> bool {
        self.solo_ai_enabled()
            && self.players_by_owner.keys().any(|owner| {
                self.solo_ai
                    .iter()
                    .all(|pilot| pilot.seat.controller != *owner)
            })
    }

    pub(super) fn seated_heroes(&self) -> Vec<SeatedBotInfo> {
        self.solo_ai
            .iter()
            .map(|pilot| {
                let mut seat = pilot.seat.clone();
                if let Some(body) = self.player_body_by_owner(seat.controller) {
                    seat.body = body.id.entity;
                }
                seat
            })
            .collect()
    }

    pub(super) fn solo_hero_teams(&self) -> impl Iterator<Item = u8> + '_ {
        self.solo_ai.iter().map(|pilot| pilot.seat.team)
    }

    fn step_solo_heroes(
        &mut self,
        queries: &BotQueries<'_>,
        tick: u32,
        now: Duration,
    ) -> io::Result<()> {
        self.prepare_movement_frame(tick)
            .map_err(io::Error::other)?;
        self.prepare_spatial_frame(tick).map_err(io::Error::other)?;
        let motion = self.movement_contact_frame();
        let targets = self.collect_player_enemy_targets();
        let bodies: Vec<_> = self
            .solo_ai
            .iter()
            .filter_map(|pilot| {
                self.players_by_owner
                    .get(&pilot.seat.controller)
                    .map(|h| h.id)
            })
            .collect();
        let mut hitscan = Vec::new();
        let mut projectiles = Vec::new();
        for id in bodies {
            let Some(state) = self.player_body_mut(id).filter(|state| state.alive()) else {
                continue;
            };
            let command = ai_command(queries, state, tick, &targets);
            let team = state.team;
            let owner = state.owner;
            let blockers = motion
                .as_ref()
                .map_or_else(Vec::new, |frame| frame.blockers(id.entity, team));
            match advance_hero(queries, state, command, &blockers) {
                Ok(outputs) => {
                    for shot in outputs {
                        match shot {
                            PosedShot::Hitscan(shot) => hitscan.push((owner, team, *shot)),
                            PosedShot::Projectile(shot) | PosedShot::ServerProjectile(shot) => {
                                if let Some(batch) = observed_launch(
                                    *shot,
                                    state.runtime.as_deref().unwrap(),
                                    team,
                                    tick,
                                ) {
                                    projectiles.push(batch);
                                }
                            }
                            PosedShot::BioticField(_) => {}
                        }
                    }
                }
                Err(error) => {
                    eprintln!("AI body {:08x} stopped at frame {tick}: {error}", id.entity);
                    self.clear_player_runtime(id);
                }
            }
        }
        if !projectiles.is_empty() {
            self.activate_combat();
            self.spawn_stock_shots(projectiles);
        }
        for (owner, team, shot) in hitscan {
            self.activate_combat();
            let context = ShotContext {
                team,
                quanta: RETAIL_QUANTA,
                tick,
                now,
            };
            if let Some(hit) = self
                .hitscan(queries, shot, context, |_| true)
                .map_err(io::Error::other)?
            {
                self.deliver_applied_damage(owner, hit.damage);
            }
        }
        Ok(())
    }
}

fn ai_command(
    queries: &BotQueries<'_>,
    body: &PlayerBodyState,
    frame: u32,
    targets: &[EnemyTarget],
) -> Command {
    let pose = body.mover.pose();
    let mut command = Command {
        frame,
        yaw: pose.yaw,
        pitch: pose.pitch,
        ..Command::default()
    };
    let Some(origin) = script_eye_position(body.hero, &body.mover) else {
        return command;
    };
    let mut nearest = None::<(f64, [f64; 3])>;
    let mut visible = None::<(f64, [f64; 3])>;
    for target in targets
        .iter()
        .filter(|target| target.team != body.team && target.alive)
    {
        let delta = std::array::from_fn(|axis| target.pose.feet[axis] - pose.position[axis]);
        let distance = norm(delta);
        if nearest.is_none_or(|(best, _)| distance < best) {
            nearest = Some((distance, delta));
        }
        if distance <= FIRE_RANGE && visible.is_none_or(|(best, _)| distance < best) {
            if let Some(direction) = queries.visible_aim(origin, target.pose) {
                visible = Some((distance, direction));
            }
        }
    }
    let Some((distance, [dx, dy, dz])) = visible.or(nearest) else {
        return command;
    };
    command.yaw = (dx.atan2(dz) * AIM_UNITS).round_ties_even() as i32;
    command.pitch = (-dy.atan2(dx.hypot(dz)) * AIM_UNITS).round_ties_even() as i32;
    if visible.is_none() || distance > APPROACH_RANGE {
        command.forward = 127;
    }
    if visible.is_some() {
        command.buttons = FIRE;
    }
    command
}

fn advance_hero(
    queries: &BotQueries<'_>,
    body: &mut PlayerBodyState,
    command: Command,
    blockers: &[crate::contact_cache::CapsulePose],
) -> io::Result<Vec<PosedShot>> {
    let Some(runtime) = body.runtime.as_deref_mut() else {
        return Ok(Vec::new());
    };
    let dt = f64::from(RETAIL_QUANTA) / 1_000_000.0;
    stage_scripted_motion(runtime, &mut body.mover);
    let mut output = Ok(());
    let mut shots = Vec::new();
    body.mover
        .step_against(
            queries.movement_triangles(),
            command,
            dt,
            blockers,
            |mover, command| {
                if output.is_err() {
                    return;
                }
                output =
                    advance_body_runtime(runtime, mover, &mut body.frame, command, BodyStep::Posed);
                if output.is_ok() {
                    if let Some(modifiers) = runtime.movement_modifiers() {
                        mover.track_modifiers(command.frame, modifiers);
                    }
                    shots.extend(runtime.take_shots(Some(command), mover));
                }
            },
        )
        .map_err(io::Error::other)?;
    output?;
    Ok(shots)
}

pub(crate) fn observed_launch(
    projectile: PosedProjectile,
    runtime: &dyn OwnerBodyRuntime,
    team: u8,
    tick: u32,
) -> Option<StockShotBatch> {
    let piercing = projectile.ballistics.definition == Some(super::FIRE_STRIKE_ENTITY);
    let presentation = projectile.ballistics.definition.and_then(|definition| {
        let snapshot = runtime
            .encoder()
            .project(runtime.snapshot()?, View::Observer)
            .ok()?;
        let mut record = ObservedShot::new(
            snapshot.freeze_volley(projectile.shot)?,
            definition,
            projectile.origin,
            projectile.direction,
            tick,
            projectile.ballistics.lifetime,
        ).with_non_explosive_contact(projectile.ballistics.blast.is_none());
        if piercing {
            let owner = runtime
                .encoder()
                .project(runtime.snapshot()?, View::Owner)
                .ok()?;
            record.owner_volley = Some(owner.freeze_volley(projectile.shot)?);
        }
        Some(record)
    });
    let mut flight = ProjectileFlight::new(
        projectile.ballistics,
        projectile.origin,
        projectile.direction,
        None,
    )?;
    if let Some(gravity) = projectile.gravity {
        flight = flight.with_gravity(gravity);
    }
    if piercing {
        flight = flight.with_penetrating_contacts();
    }
    Some(StockShotBatch {
        flights: vec![EnemyProjectile {
            source: projectile.shot.entity,
            team,
            flight,
            damage_tags: Arc::from([]),
            split: None,
        }],
        presentation,
    })
}

#[cfg(test)]
#[test]
#[ignore = "requires the prepared 104319 local AI runtime and King's Row collision"]
fn prepared_solo_ai_bots_move_fight_and_respawn_on_both_teams() {
    use crate::{
        game_clock::{FIRST_TICK, TICK_PERIOD},
        game_content::MapCatalog,
        game_instance::TeamMemberCounts,
        scene_assets::SceneAssets,
    };
    use std::{collections::HashSet, path::PathBuf};

    let runtime = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let maps = MapCatalog::load(runtime.join("data/game_maps_174.json")).unwrap();
    let assets = SceneAssets::load(runtime).unwrap();
    let mut scene = assets.prepare_solo_ai(maps.solo_ai_map().unwrap()).unwrap();
    let hero = scene.heroes().get(SOLDIER).unwrap();
    let mover = scene.player_spawn_mover(hero.body, 0).unwrap();
    let body_template = hero.body;
    let controller = 0xa000_0100;
    let id = BodyId {
        entity: controller | 1,
        generation: 1,
    };
    let runtime = scene
        .owner_body_runtime(
            hero,
            OwnerBodySpawn {
                slot: 0,
                controller,
                entity: id.entity,
                body_filter: team_bit(0).unwrap(),
                frame: FIRST_TICK,
                pose: mover.pose(),
                eye_position: script_eye_position(SOLDIER, &mover),
                skin: 0,
                quanta: RETAIL_QUANTA,
            },
        )
        .unwrap()
        .expect("Soldier is playable on the local AI map");
    let room = scene.simulation_mut();
    let seats = room.seated_bots();
    assert_eq!(
        seats.iter().map(|bot| bot.slot).collect::<Vec<_>>(),
        (1..=11).collect::<Vec<_>>()
    );
    let contract: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/behavior/lobby-solo-ai-v1.json"
    ))
    .unwrap();
    let heroes: HashSet<_> = contract["expected"]["heroes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hero| crate::runtime::format::parse_guid(hero.as_str().unwrap()).unwrap())
        .collect();
    assert_eq!(
        seats.iter().map(|seat| seat.hero).collect::<HashSet<_>>(),
        heroes
    );
    assert!(
        room.bodies().unwrap().next().is_none(),
        "training bots in the local AI roster"
    );
    room.set_team_member_counts(TeamMemberCounts::from_teams(false, [0]));
    room.spawn_player_body(
        PlayerBodyState::new(
            id,
            controller,
            0,
            0,
            SOLDIER,
            mover,
            Some(runtime),
            FIRST_TICK,
            None,
        )
        .with_body_template(body_template),
    )
    .unwrap();

    let mut moved = HashSet::new();
    let mut lost_health = [false; 2];
    let mut replaced = [false; 2];
    let mut first_positions = std::collections::HashMap::new();
    for step in 1..=1250 {
        let tick = FIRST_TICK + step;
        let now = step * TICK_PERIOD;
        scene.advance_solo_heroes(tick, now).unwrap();
        let (room, queries) = scene.bot_simulation();
        room.finish_tick(&queries, tick, now).unwrap();
        for seat in &seats {
            let body = room
                .player_body_by_owner(seat.controller)
                .expect("AI hero body");
            assert_eq!((body.hero, body.team), (seat.hero, seat.team));
            assert!(
                body.runtime.is_some(),
                "AI hero lost its native runtime: {}",
                seat.name
            );
            let team = usize::from(seat.team);
            let current = body.mover.pose().position;
            let first = first_positions.entry(seat.slot).or_insert(current);
            if norm(std::array::from_fn(|axis| current[axis] - first[axis])) > 1.0 {
                moved.insert(seat.slot);
            }
            let vitals = body.vitals().unwrap();
            lost_health[team] |= vitals.total() < vitals.maximum();
            replaced[team] |= body.id.generation > 1;
        }
        if moved.len() == seats.len() && lost_health == [true; 2] && replaced == [true; 2] {
            break;
        }
    }
    let summary = format!("moved={moved:?}, damaged teams={lost_health:?}, respawns={replaced:?}");
    assert_eq!(lost_health, [true; 2], "{summary}");
    assert_eq!(replaced, [true; 2], "{summary}");
    assert_eq!(moved.len(), seats.len(), "moved: {moved:?}");
}

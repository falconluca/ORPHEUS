use super::*;
use crate::{
    game_combat::RoomScriptRequests,
    game_stats::{HEALING, HERO_DAMAGE},
};
use std::{
    collections::BTreeSet,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::atomic::{AtomicUsize, Ordering},
};

const SLOTS: [(&str, u32); 7] = [
    ("primary", 1),
    ("secondary", 2),
    ("ability1", 8),
    ("ability2", 16),
    ("ultimate", 32),
    ("melee", 0x800),
    ("reload", 0x400),
];

mod pet_poses;
mod orisa;
mod support_healing;
mod ana;
mod rip_tire;
mod barrier_contract;
mod projectile_motion;
mod predicted_release;
mod blizzard_status;

// Each slot gets a new connection, fresh cooldowns and separate targets. Account
// feedback, body transfers and room entities pass through the normal worker.
fn trial(
    assets: &SceneAssets,
    schemas: &Arc<Schemas>,
    hero: u64,
    name: &str,
    slot: &str,
    mask: u32,
) -> Json {
    trial_with_pitch(assets, schemas, hero, name, slot, mask, 0)
}

fn trial_with_pitch(
    assets: &SceneAssets,
    schemas: &Arc<Schemas>,
    hero: u64,
    name: &str,
    slot: &str,
    mask: u32,
    aim_pitch: i16,
) -> Json {
    trial_with_input_schedule(assets,schemas,hero,name,slot,mask,aim_pitch,0,1)
}

#[allow(clippy::too_many_arguments)]
fn trial_with_input_schedule(
    assets:&SceneAssets,schemas:&Arc<Schemas>,hero:u64,name:&str,slot:&str,mask:u32,
    aim_pitch:i16,input_lead:u32,input_burst:u8,
)->Json {
    assert!(input_lead<=16&&(1..=2).contains(&input_burst));
    let blizzard_recovery=slot=="blizzard_recovery";
    let blizzard_firing=slot=="blizzard_firing";
    let blizzard_cold=slot=="blizzard_cold";
    let slot=if blizzard_recovery||blizzard_firing||blizzard_cold {"ultimate"}else{slot};
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let bob = matches!(slot, "bob" | "bob_drop" | "bob_wall");
    let tire = slot == "tire";
    let bot = |team| {
        scene
            .simulation()
            .bodies()
            .unwrap()
            .find(|b| b.spawn.team == team && b.spawn.route.is_empty())
            .unwrap()
            .entity
    };
    let ally = bot(0);
    let mut enemy = bot(1);
    let [mut x,mut y,mut z] = scene.map().spawn_point(0, 0).unwrap().0;
    let mut scenario_yaw=-16384;
    let aim_ally = matches!(
        (name, slot),
        ("Ana" | "Moira" | "Mercy", "primary")
            | ("Baptiste", "secondary")
            | ("Mercy", "ability1" | "secondary")
            | ("Ana" | "Brigitte", "ultimate")
            | ("Ana", "nano")
            | ("Brigitte", "rally")
            | ("Zarya", "ability2" | "barrier_ally")
            | ("Brigitte", "ability2")
            | ("Zenyatta", "ability1")
    );
    let (direct, lateral) = if aim_ally {
        (ally, enemy)
    } else {
        (enemy, ally)
    };
    let distance = if slot == "melee" || matches!(name, "Reinhardt" | "Brigitte") {
        std::env::var("ORPHEUS_TRIAL_MELEE_DISTANCE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.8)
    } else {
        4.0
    };
    let distance = if slot == "bob_wall" {
        scene.bot_simulation().1.combat_wall([x,y+1.4,z],[-1.,0.,0.],60.).unwrap()
            .expect("a solid wall down the charge lane").distance + 4.
    } else {distance};
    if !blizzard_recovery&&!blizzard_firing {
        scene.simulation_mut().body_mut(direct).unwrap().position = [x - distance, y, z];
        scene.simulation_mut().body_mut(lateral).unwrap().position = [x - distance, y, z + 3.0];
    }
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
    let focused = !SLOTS.iter().any(|(key, _)| key == &slot);
    let track_pet_poses = bob || tire || slot == "barrier" || name == "Orisa";
    let mut pet_wire = pet_poses::PetObservations::default();
    let mut tire_observations = rip_tire::TireObservations::with_target(enemy);
    let mut orisa_observations = orisa::Observations::default();
    let mut native_motion = projectile_motion::Observations::default();
    let mut blizzard_observations=blizzard_status::Observations::default();
    let mut received = BTreeSet::new();
    let mut setup = startup::join_observed(
        &mut state,
        &server,
        &mut client,
        schemas,
        (ally, hero),
        &mut Default::default(),
        |packet, _, _| {
            if tire { tire_observations.read(0, schemas, packet); }
            if track_pet_poses {
                pet_wire.read(0, schemas, packet, slot == "barrier" || name == "Orisa");
            }
            if focused {
                received.extend(
                    world_records(schemas, packet)
                        .into_iter()
                        .filter(|r| r.definition.is_some())
                        .map(|r| r.entity),
                );
            }
        },
    );
    state.rooms.get_mut(&MATCH).unwrap().members[&ticket.conn]
        .peer
        .as_mut()
        .unwrap()
        .observed_receipts = None;
    if blizzard_recovery||blizzard_firing {
        let scenario=if blizzard_firing{"native-firing"}else{"firing"};
        enemy=blizzard_observations.warmup_native_shooter(&mut state,&server,&mut client,schemas,&mut setup,mask,scenario);
        let scene=&mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
        let (position,yaw)=blizzard_observations.prepare_recovery_fixture(scene,setup.tick,enemy,ally,hero,mask,!blizzard_firing);
        [x,y,z]=position;scenario_yaw=yaw;
    }
    if name == "Reinhardt" && matches!(slot, "barrier" | "walk") {
        let scene = &mut state
            .rooms
            .get_mut(&MATCH)
            .unwrap()
            .world
            .as_mut()
            .unwrap()
            .scene;
        let bot = scene.simulation().body_healths().unwrap();
        assert!(bot.contains_key(&enemy));
        let start = scene
            .simulation()
            .bodies()
            .unwrap()
            .find(|b| b.spawn.team == 1 && !b.spawn.route.is_empty())
            .unwrap()
            .position;
        let template = scene
            .simulation()
            .player_body_by_owner(player_entity(0))
            .unwrap()
            .body_template;
        let mover = scene
            .player_spawn_mover_at(template, 0, [start[0] + 2.5, start[1], start[2]], 0)
            .unwrap();
        scene
            .simulation_mut()
            .player_body_by_owner_mut(player_entity(0))
            .unwrap()
            .mover = mover;
    }
    let flux = slot == "flux";
    let orb = matches!(slot, "orb_damage" | "orb_heal");
    let ground = matches!(
        (name, slot),
        ("Baptiste" | "Doomfist" | "Symmetra", "ultimate")
            | ("Mei" | "Symmetra", "ability2")
            | ("Symmetra" | "Mei", "barrier")
    );
    let mut lamp_observations = support_healing::LampObservations::default();
    let mut grenade_observations = ana::GrenadeObservations::default();
    let mut nano_observations = ana::NanoObservations::default();
    let mut casts = 0u64;
    let mut launches = BTreeSet::new();
    let mut forms = BTreeSet::new();
    let mut pets = 0usize;
    let mut objects = 0usize;
    let mut modifiers = false;
    let mut travel = 0.0_f64;
    let mut lowest_charge = 100.0_f64;
    let mut magazines = BTreeSet::new();
    let mut anchor = [x, y, z];
    let mut caster_eye = [x, y, z];
    let mut stats_before = [0.0; 2];
    let mut stats_after = [0.0; 2];
    let mut feedback = BTreeSet::new();
    let mut charge = None;
    let mut health_before = [0.0; 2];
    let mut target_damage = 0.0_f64;
    let mut target_healing = 0.0_f64;
    let mut last_health = [0.0; 2];
    let mut created = std::collections::BTreeMap::new();
    let mut blocking = BTreeSet::new();
    let mut beam = Vec::new();
    let mut flights = Vec::new();
    let mut orb_wire = Vec::new();
    let mut strides = Vec::new();
    let mut companion = Vec::new();
    let mut gun_instance = None;
    let mut gun_activations = BTreeSet::new();
    let mut gun_animation = false;
    let mut companion_native_shots = Vec::new();
    let mut cast_gesture = false;
    let mut companion_visual = Vec::new();
    let mut hit_ticks = Vec::new();
    let mut hit_amounts = Vec::new();
    let mut companion_wire_movement = 0;
    let mut companion_script = false;
    let mut companion_wire_health = None;
    let mut pull_samples = Vec::new();
    let mut barrier_position = None;
    let mut barrier_contacts = Vec::new();
    let mut barrier_script = Vec::new();
    let mut flux_samples = Vec::new();
    let mut rally_armour = [BTreeSet::new(), BTreeSet::new()];
    let mut tag_samples = Vec::new();
    let mut recipient_samples = Vec::new();
    let mut diagnostic_keys = BTreeSet::new();
    let mut owner_diagnostics = Vec::new();
    let mut last_owner_snapshot = None;
    let end = if blizzard_recovery||blizzard_firing {650} else if blizzard_cold {430} else if slot == "supercharger_boost" {430} else if slot == "lamp" {750} else if slot == "grenade" {420} else if slot == "nano" {1820} else if tire {
        430
    } else if flux {
        650
    } else if bob && mask != 0 {
        1050
    } else if slot == "rally" {
        430
    } else if focused {
        260
    } else if slot == "ultimate" {
        310
    } else {
        180
    };
    for elapsed in 1..=end {
        let now = setup.now + Duration::from_micros(u64::from(elapsed) * u64::from(RETAIL_QUANTA));
        let frame = setup.tick + elapsed;
        if elapsed == 60 {
            let sim = state
                .rooms
                .get_mut(&MATCH)
                .unwrap()
                .world
                .as_mut()
                .unwrap()
                .scene
                .simulation_mut();
            sim.prepare_spatial_frame(frame).unwrap();
            if !blizzard_firing {
                let mut wound = RoomScriptRequests::default();
                assert!(wound.queue_health(&sim.spatial_frame().unwrap(), ally, -70.0));
                sim.settle_test_script_requests(enemy, wound.take(), frame)
                    .unwrap();
            }
            if matches!(slot, "ultimate" | "rally" | "flux" | "nano" | "supercharger_boost") || bob || tire || (slot == "barrier" && name == "Symmetra") {
                sim.player_body_by_owner_mut(player_entity(0))
                    .unwrap()
                    .runtime
                    .as_mut()
                    .unwrap()
                    .set_ult_charge_percent(100.0)
                    .unwrap();
            }
        }
        if slot=="nano" && matches!(elapsed,875|1690) {
            state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene.simulation_mut()
                .player_body_by_owner_mut(player_entity(0)).unwrap().runtime.as_mut().unwrap()
                .set_ult_charge_percent(100.).unwrap();
        }
        if elapsed == 70 && std::env::var("ORPHEUS_TRIAL_SHIFT").is_ok_and(|v| v == format!("{name}:{slot}")) {
            let scene = &mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
            let template = scene.simulation().player_body_by_owner(player_entity(0)).unwrap().body_template;
            let mover = scene.player_spawn_mover_at(template, 0, [x - 8.0, y, z], -16384).unwrap();
            scene.simulation_mut().player_body_by_owner_mut(player_entity(0)).unwrap().mover = mover;
        }
        if slot == "bob_drop" && elapsed == 85 {
            let scene = &mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
            let template = scene.simulation().player_body_by_owner(player_entity(0)).unwrap().body_template;
            let mover = scene.player_spawn_mover_at(template,0,[x+1.,y+3.,z],-16384).unwrap();
            scene.simulation_mut().player_body_by_owner_mut(player_entity(0)).unwrap().mover=mover;
        }
        if slot == "beam" && elapsed == 125 {
            state
                .rooms
                .get_mut(&MATCH)
                .unwrap()
                .world
                .as_mut()
                .unwrap()
                .scene
                .simulation_mut()
                .body_mut(enemy)
                .unwrap()
                .position = [x - 4.0, y, z + 0.6];
        }
        if slot == "pull" && elapsed == 122 {
            let sim = state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene.simulation_mut();
            if let Some((orb, _)) = sim.projectile_pull_sample() {
                // Put the enemy in the corridor the projectile has already traversed.
                sim.body_mut(enemy).unwrap().position = [orb[0] + 1.0, y, orb[2]];
                sim.body_mut(ally).unwrap().position = [orb[0], y, orb[2] - 3.0];
            }
        }
        let buttons = match elapsed {
            85..=88 | 900..=903 | 1715..=1718 if slot=="nano"=>mask,
            _ if slot=="nano"=>0,
            85..=88 if tire => mask,
            260..=263 | 380..=388 if tire && mask != 0 => 1,
            _ if tire => 0,
            85..=88 if flux => mask,
            150..=153 if flux && mask != 0 => 1,
            500..=510 if flux => 1,
            _ if flux => 0,
            220..=221 if slot == "barrier" && name == "Sigma" => mask,
            85..=88 | 123..=125 if slot == "pull" => mask,
            _ if slot == "pull" => 0,
            85..=93 if orb => 16,
            116..=122 if orb => mask,
            _ if orb => 0,
            85..=180
                if slot == "beam"
                    || (slot == "barrier"
                        && matches!(name, "Reinhardt" | "Brigitte" | "Sigma")) =>
            {
                mask
            }
            50..=63 if slot == "reload" => 1,
            85..=122 => mask,
            150..=153 if ground && mask != 0 => 1,
            _ => 0,
        };
        let yaw = if tire && (185..260).contains(&elapsed) {
            0
        } else if slot == "beam" && elapsed >= 145 {
            0
        } else {
            scenario_yaw
        };
        let moving = tire && (140..240).contains(&elapsed)
            || matches!(slot, "barrier" | "walk" | "fade")
                && (94..124).contains(&elapsed)
                && (name == "Reinhardt" || name == "Moira");
        if input_burst==1||elapsed%u32::from(input_burst)==1 {
            client.send(
                ACK,
                command_batch_with_pitch(
                    frame+input_lead-u32::from(input_burst-1),
                    input_burst,
                    yaw,
                    if ground || orb || (slot == "barrier" && name == "Orisa") {
                        4800
                    } else {
                        aim_pitch
                    },
                    buttons,
                    moving,
                ),
            );
            startup::receive_request(&mut state, &server, now);
        }
        while state.advance_input(now).unwrap() {}
        let prev = state.clock.frame();
        state.tick(&server, now, 0).unwrap();
        let room_frame = state.clock.frame();
        let sim = state
            .rooms
            .get_mut(&MATCH)
            .unwrap()
            .world
            .as_mut()
            .unwrap()
            .scene
            .simulation_mut();
        if tire { tire_observations.capture(elapsed, sim); }
        if name == "Orisa" { orisa_observations.capture(elapsed,sim); }
        if matches!(name,"Sombra"|"Orisa"|"Mei") {native_motion.capture(elapsed,room_frame,sim);}
        if name=="Mei"&&slot=="ultimate" {blizzard_observations.capture(elapsed,room_frame,sim,enemy,ally);}
        if slot == "supercharger_boost" { orisa_observations.probe_boost(elapsed,frame,sim,ally,enemy); }
        if slot == "lamp" { lamp_observations.capture(elapsed, room_frame, sim, ally, enemy); }
        if slot == "grenade" { grenade_observations.capture(elapsed, room_frame, sim, ally, enemy); }
        if slot=="nano" {nano_observations.capture(elapsed,sim);}
        if track_pet_poses { pet_wire.capture(elapsed, room_frame, sim, slot == "barrier" || name == "Orisa"); }
        if std::env::var("ORPHEUS_TRIAL_TRACE").is_ok_and(|v| v == format!("{name}:{slot}")) && (84..=130).contains(&elapsed) {
            let hp = sim.body_healths().unwrap();
            let bot = sim.bodies().unwrap().find(|b| b.entity == enemy).map(|b| b.position);
            eprintln!("HP f{elapsed} enemy {:?} at {bot:?} ally {:?}", hp.get(&enemy), hp.get(&ally));
        }
        if elapsed % 10 == 0 && std::env::var("ORPHEUS_TRIAL_TRACE").is_ok_and(|v| v == format!("{name}:{slot}")) {
            for update in sim.initial_creates().unwrap() {
                if (0xc0080000..0xc0180000).contains(&update.entity) {
                    if let Some(crate::world::Operation::Create(create)) = &update.operation {
                        eprintln!("CREATE f{elapsed} {:08X} def {:X} position {:?} rotation {:?} parent {:?} movement {:?} components {:?}",
                            update.entity, create.definition, create.position, create.rotation, create.movement_parent,
                            create.movement.as_ref().map(|m| m.position),
                            create.components.iter().map(|c| c.index).collect::<Vec<_>>());
                    }
                }
            }
        }
        if name == "Zarya" && slot == "barrier_ally" {
            let spatial = sim.spatial_frame().unwrap();
            let present = |entity| spatial.entity_facts()
                .and_then(|facts| facts.get(&entity))
                .and_then(|body| body.tags.presence(0x0d60_0000_0000_02ef))
                .unwrap_or(false);
            tag_samples.push(json!([elapsed, present(ally), present(enemy)]));
            let mut active = false;
            let mut visual = false;
            let mut fault = false;
            for projection in sim.enemy_projections().unwrap().filter(|p| p.snapshot.entity == ally) {
                let snapshot = projection.snapshot;
                for instance in snapshot.instances.values().filter(|instance| instance.graph == 0x025d) {
                    active |= instance.states.values().any(|state| state.active);
                    visual |= [1, 8].iter().any(|state| instance.states.get(state).is_some_and(|s| s.active));
                }
                fault |= snapshot.diagnostics.iter().any(|diagnostic| diagnostic.site.graph == 0x025d
                    && diagnostic.issue != crate::script_init::Issue::ObservationUnavailable);
            }
            recipient_samples.push(json!([elapsed, active, visual, fault]));
        }
        if flux {
            let positions: Vec<_> = sim.bodies().unwrap().filter(|b| b.entity == enemy || b.entity == ally)
                .map(|b| (b.entity,b.position)).collect();
            let hp = sim.body_healths().unwrap();
            let recipients: Vec<_> = sim.enemy_projections().unwrap().filter(|p| p.snapshot.entity == enemy)
                .flat_map(|p| p.snapshot.instances.values().filter(|i| i.graph == 0x1dbc)
                    .map(|i| (i.graph,i.states.iter().filter_map(|(raw,state)|state.active.then_some(*raw)).collect::<Vec<_>>(),format!("{:?}",i.variables))))
                .collect();
            let recipient_diagnostics: Vec<_> = sim.enemy_projections().unwrap().filter(|p| p.snapshot.entity == enemy)
                .flat_map(|p|p.snapshot.diagnostics.iter().map(|d|format!("{d:?}"))).collect();
            let enemy_motion = sim.bodies().unwrap().find(|b| b.entity==enemy).map(|b|b.movement(frame));
            let owner_damage = sim.scoreboard_mut().player(player_entity(0)).unwrap().stats.value(HERO_DAMAGE);
            let runtime = sim.player_body_by_owner(player_entity(0)).unwrap().runtime.as_ref().unwrap();
            let owner = runtime.snapshot().unwrap();
            let graphs: Vec<_> = owner.instances.values().filter(|i| i.graph == 0x1e41).map(|i| (
                i.graph, i.states.iter().filter_map(|(raw,state)|state.active.then_some(*raw)).collect::<Vec<_>>(),
                format!("{:?}",i.variables),
            )).collect();
            flux_samples.push(json!({"frame":elapsed,"positions":positions,
                "enemy_position":positions.iter().find(|(wire,_)|*wire==enemy).map(|(_,pos)|pos),
                "enemy_health":hp.get(&enemy),"ally_health":hp.get(&ally),"recipients":recipients,
                "enemy_velocity":enemy_motion.as_ref().map(|p|p.velocity),"enemy_gravity":enemy_motion.as_ref().map(|p|p.gravity),
                "recipient_diagnostics":recipient_diagnostics,"owner_damage_credit":owner_damage,
                "owner":graphs,"diagnostics":owner.diagnostics.iter().map(|d|format!("{d:?}")).collect::<Vec<_>>()}));
        }
        let actor = sim
            .player_body_by_owner_mut(player_entity(0))
            .expect("owner lost possession");
        let pos = actor.mover.pose().position;
        let eye = [pos[0], pos[1] + actor.mover.eye_height(), pos[2]];
        if std::env::var("ORPHEUS_TRIAL_TRACE").is_ok_and(|v| v == format!("{name}:{slot}")) && elapsed >= 80 {
            let pose = actor.mover.pose();
            let states = actor.runtime.as_ref().and_then(|rt| rt.snapshot()).map(|snap| {
                snap.instances.values().map(|i| (i.graph, i.states.iter().filter_map(|(k, s)| s.active.then_some(*k)).collect::<Vec<_>>()))
                    .filter(|(_, s)| !s.is_empty()).collect::<Vec<_>>()
            });
            let diagnostics = actor.runtime.as_ref().and_then(|rt| rt.snapshot()).map(|snap| snap.diagnostics.clone());
            eprintln!("TRACE f{elapsed} pos {:?} vel {:?} flags {:#x} override {:?}", pose.position, pose.velocity, pose.flags, actor.runtime.as_ref().and_then(|rt| rt.mover_override()).is_some());
            if elapsed % 10 == 0 { eprintln!("TRACE f{elapsed} states {states:?} diag {diagnostics:?}"); }
            if let (Ok(spec), Some(snap)) = (std::env::var("ORPHEUS_TRIAL_VARS"), actor.runtime.as_ref().and_then(|rt| rt.snapshot())) {
                if let Some((graph, ids)) = spec.split_once(':') {
                    let graph: u32 = graph.parse().unwrap();
                    for (id, inst) in snap.instances.iter().filter(|(_, i)| i.graph == graph) {
                        let values: Vec<_> = ids.split(',').map(|v| {
                            let key: u32 = v.parse().unwrap();
                            (key, snap.resolved_bindings.get(&(*id, key)).or_else(|| inst.variables.get(&key)).cloned())
                        }).collect();
                        let active: Vec<_> = inst.states.iter().filter_map(|(k, s)| s.active.then_some(*k)).collect();
                        eprintln!("VARS f{elapsed} inst {id} {values:?} active {active:?}");
                    }
                }
            }
        }
        if actor.runtime.is_none() {
            let failure = json!({"hero":name,"slot":slot,"mask":mask,"elapsed":elapsed,
                "room_frame":room_frame,"body":actor.id.entity,"generation":actor.id.generation,
                "position":pos,"alive":actor.alive(),"runtime_halted":actor.needs_runtime_restart(),
                "health":actor.vitals().map(|vitals|vitals.total()),
                "last_snapshot_frame":last_owner_snapshot,"diagnostics":owner_diagnostics});
            projectile_motion::save_report(&format!("{hero:016X}-{slot}-{mask}-failure.json"),&failure);
            panic!("authored owner execution stopped: {failure}");
        }
        let rt = actor.runtime.as_mut().unwrap();
        if let Some(snapshot) = rt.snapshot() {
            last_owner_snapshot = Some(room_frame);
            for diagnostic in &snapshot.diagnostics {
                let detail = format!("{diagnostic:?}");
                if diagnostic_keys.insert(detail.clone()) {
                    owner_diagnostics.push(json!({"elapsed":elapsed,"frame":room_frame,"diagnostic":detail}));
                }
            }
        }
        if elapsed == 84 {
            anchor = pos;
            caster_eye = eye;
            charge = Some(rt.ult_charge_percent());
            rt.take_started_abilities();
        }
        if elapsed >= 84 {
            forms.insert(actor.body_template);
            casts |= rt.take_started_abilities();
            lowest_charge = lowest_charge.min(rt.ult_charge_percent());
            travel = travel.max(
                (pos[0] - anchor[0])
                    .hypot(pos[2] - anchor[2])
                    .hypot(pos[1] - anchor[1]),
            );
            modifiers |= rt.combat_modifiers() != (1.0, 1.0, 1.0, 1.0, false)
                || rt.deflect_state().is_some()
                || rt.active_tether().is_some()
                || rt.mover_override().is_some();
            if let Some(snap) = rt.snapshot() {
                if bob {
                    cast_gesture |= snap.instances.values().any(|instance|
                        instance.graph == 0x1536 && instance.states.get(&3).is_some_and(|state| state.active));
                }
                if slot == "beam" && matches!(elapsed, 105 | 120 | 130 | 142 | 155 | 172) {
                    if let Some((id, inst)) = snap.instances.iter().find(|(_, i)| i.graph == 0x0f76)
                    {
                        let read = |key| {
                            snap.resolved_bindings
                                .get(&(*id, key))
                                .or_else(|| inst.variables.get(&key))
                        };
                        let target_locked = matches!(read(375), Some(crate::script_wire::Value::Array(ids)) if ids.contains(&crate::script_wire::Value::Entity(enemy)));
                        let contact = match read(1181) {
                            Some(crate::script_wire::Value::Vector(point)) => Some(*point),
                            _ => None,
                        };
                        beam.push(json!({"frame":elapsed,"target_locked":target_locked,"contact":contact}));
                    }
                }
                for inst in snap.instances.values() {
                    if let Some(crate::script_wire::Value::Integer(n)) = inst.variables.get(&53) {
                        if *n >= 0 {
                            magazines.insert((inst.graph, *n));
                        }
                    }
                }
            }
            pets = pets.max(sim.active_room_pets());
            objects = objects.max(sim.active_room_deployables());
            if slot == "pull" {
                if let Some((orb, triggered)) = sim.projectile_pull_sample() {
                    let bots = sim.bodies().unwrap().map(|bot| (bot.entity, bot.position))
                        .collect::<std::collections::BTreeMap<_, _>>();
                    pull_samples.push(json!([elapsed, orb, triggered, bots[&enemy], bots[&ally]]));
                }
            }
            if focused {
                if (102..124).contains(&elapsed) {
                    strides.push(actor_speed(pos, anchor));
                }
                for update in sim.initial_creates().unwrap() {
                    if !(0xc0080000..0xc0180000).contains(&update.entity) {
                        continue;
                    }
                    if let Some(crate::world::Operation::Create(create)) = update.operation {
                        created.insert(update.entity, create.definition as u32);
                        if name == "Orisa" && slot == "barrier" && create.definition as u32 == 0x14a1 {
                            barrier_position = Some(create.position.map(f64::from));
                        }
                        if bob && elapsed % 5 == 0 {
                            if gun_instance.is_none() {
                                gun_instance = sim.summoned_character_projections().find_map(|(view, _)| {
                                    view.snapshot.instances.iter().find(|(_,i)| i.graph == 0x153b)
                                        .map(|(&i,_)|(update.entity,i))
                                });
                            }
                            let movement = update.movement.unwrap_or_default();
                            companion.push(json!([
                                elapsed,
                                create.definition as u32,
                                create.position,
                                pos,
                                movement.velocity,
                                movement.throttles,
                                movement.flags
                            ]));
                        }
                        let centre = if create.movement_parent.is_some() {
                            pos
                        } else {
                            create.position.map(f64::from)
                        };
                        if let Some(hit) = sim.enemy_barrier_contact_for_test(
                            [centre[0] - 8.0, centre[1] + 1.0, centre[2]],
                            [1.0, 0.0, 0.0],
                            15.0,
                        ) {
                            blocking.insert(hit);
                            barrier_contacts.push(json!([elapsed, created.get(&hit)]));
                        }
                    }
                }
                for (def, point, vel) in sim.observed_flights_for_test() {
                    if orb && matches!(def as u32, 0x1e60 | 0x1e61) {
                        flights.push(json!([elapsed, def as u32, point, vel]));
                    }
                }
            }
            let hp = sim.body_healths().unwrap();
            let current = [
                hp.get(&enemy).copied().unwrap_or(0.0),
                hp.get(&ally).copied().unwrap_or(0.0),
            ];
            if elapsed == 84 {
                health_before = current;
            } else {
                if bob && current[0] < last_health[0] {
                    hit_ticks.push(elapsed);
                    hit_amounts.push(last_health[0] - current[0]);
                }
                target_damage += (last_health[0] - current[0]).max(0.0);
                target_healing += (current[1] - last_health[1]).max(0.0);
            }
            last_health = current;
            let stats = &sim.scoreboard_mut().player(player_entity(0)).unwrap().stats;
            stats_after = [stats.value(HERO_DAMAGE), stats.value(HEALING)];
            if elapsed == 84 {
                stats_before = stats_after;
            }
        }
        if name == "Orisa" {
            let peer = state.rooms[&MATCH].members[&ticket.conn].peer.as_ref().unwrap();
            orisa_observations.read_delivery(elapsed,&peer.world);
        }
        if state.clock.frame() / SEND_EVERY == prev / SEND_EVERY {
            continue;
        }
        if let Some((wire, instance)) = gun_instance {
            let peer = state.rooms[&MATCH].members[&ticket.conn].peer.as_ref().unwrap();
            if let Some(snapshot) = peer.world.acknowledged_scene_script(wire) {
                if let Some(activation) = snapshot.volley_identity(instance, 11) {
                    gun_activations.insert(activation);
                }
                gun_animation |= snapshot.instance_states(instance).is_some_and(|s| s.contains(&23));
                if elapsed % 5 == 0 {
                    let animations: Vec<_> = [27,28,30,39,41,44,45,55,61,69].into_iter()
                        .filter(|raw| snapshot.graph_has_active_state(0x1537, *raw)).collect();
                    companion_visual.push(json!({"frame":elapsed,"graph":snapshot.has_graph(0x1537),"animations":animations}));
                }
            }
        }
        if name == "Sigma" && slot == "barrier" {
            if let Some((&wire, _)) = created.iter().find(|(_, definition)| **definition == 0x2d25) {
                let peer = state.rooms[&MATCH].members[&ticket.conn].peer.as_ref().unwrap();
                if let Some(snapshot) = peer.world.acknowledged_scene_script(wire) {
                    barrier_script.push(json!({
                        "frame": elapsed,
                        "graph": snapshot.has_graph(0x1a2a),
                        "hidden": snapshot.graph_has_active_state(0x1a2a, 31),
                        "damaged": snapshot.graph_has_active_state(0x1a2a, 9),
                    }));
                }
            }
        }
        if slot == "grenade" {
            let peer=state.rooms[&MATCH].members[&ticket.conn].peer.as_ref().unwrap();
            grenade_observations.read(&peer.world,ally,enemy);
        }
        if slot=="nano" {
            let peer=state.rooms[&MATCH].members[&ticket.conn].peer.as_ref().unwrap();
            nano_observations.read_owner(elapsed,&peer.world);
        }
        if tire {
            let peer=state.rooms[&MATCH].members[&ticket.conn].peer.as_ref().unwrap();
            tire_observations.read_acknowledged(elapsed,&peer.world);
        }
        if name=="Mei"&&slot=="ultimate" {
            let world=&state.rooms[&MATCH].members[&ticket.conn].peer.as_ref().unwrap().world;
            blizzard_observations.acknowledged(elapsed,world,enemy);
        }
        let packet = client.receive();
        assert!(client.window.accept(packet.seq));
        if slot=="nano" {nano_observations.read_voice(elapsed,schemas,&packet);}
        if track_pet_poses {
            pet_wire.read(elapsed, schemas, &packet, slot == "barrier" || name == "Orisa");
        }
        if tire { tire_observations.read(elapsed, schemas, &packet); }
        if elapsed <= 84 {
            if focused {
                received.extend(
                    world_records(schemas, &packet)
                        .into_iter()
                        .filter(|r| r.definition.is_some())
                        .map(|r| r.entity),
                );
            }
            continue;
        }
        for item in messages(schemas, &packet) {
            if matches!(item.message.id, 25001 | 25002 | 25005) {
                feedback.insert(item.message.id);
            }
        }
        for rec in world_records(schemas, &packet) {
            native_motion.read(elapsed,&rec);
            if name=="Mei"&&slot=="ultimate" {blizzard_observations.read(elapsed,&rec);}
            if name == "Orisa" { orisa_observations.read_wire(elapsed,&rec); }
            if slot == "rally" && (rec.entity == ally || rec.entity == enemy) {
                let observed = &mut rally_armour[usize::from(rec.entity == enemy)];
                observed.extend(
                    rec.armour_pools.iter()
                        .filter(|(id, _)| *id == 0x32b3)
                        .map(|(_, amount)| *amount as u32),
                );
            }
            if rec.entity & !0xff == player_entity(0) {
                launches.extend(rec.launched_projectiles.iter().copied());
            }
            if focused && rec.definition.is_some() {
                received.insert(rec.entity);
            }
            if bob && created.contains_key(&rec.entity) && rec.has_projectile_launch {
                assert!(rec.launched_projectiles.is_empty(), "companion gun is authored hitscan");
                companion_native_shots.push(json!([elapsed,rec.entity]));
            }
            if (bob || matches!(slot, "barrier" | "pull")) && created.contains_key(&rec.entity) {
                companion_script |= rec.script.is_some();
                companion_wire_movement += u32::from(rec.movement);
                if let Some(hp) = rec.total_health.or(rec.base_health) {
                    companion_wire_health = Some(hp);
                }
            }
            if orb && launches.contains(&rec.entity) {
                if let Some((sample, point)) = rec.projectile_position {
                    orb_wire.push(json!([sample, point]));
                }
            }
        }
    }
    let barrier_floor_distance = barrier_position.and_then(|point| {
        let scene = &mut state.rooms.get_mut(&MATCH)?.world.as_mut()?.scene;
        let origin = [point[0], point[1] + 0.5, point[2]];
        let floor = scene.bot_simulation().1.combat_wall(origin, [0., -1., 0.], 3.).ok()??;
        (floor.normal[1].abs() > 0.7).then_some((floor.distance - 0.5).abs())
    });
    let mut result = json!({"slot":slot,"aim":if ground {"ground with confirmation"} else if aim_ally {"wounded ally"} else {"enemy"},
        "accepted_logical_buttons":(1..64).filter(|i|casts & (1u64<<i)!=0).collect::<Vec<_>>(),
        "damage_credit":stats_after[0]-stats_before[0],"healing_credit":stats_after[1]-stats_before[1],
        "feedback":feedback,"projectiles":launches.len(),"forms":forms.len(),"pets":pets,"deployables":objects,
        "enemy_health_lost":target_damage,"ally_health_gained":target_healing,"initial_target_health":health_before,
        "movement_m":(travel*100.0).round()/100.0,"combat_modifier":modifiers,
        "charge_spent":if matches!(slot,"ultimate"|"rally"|"flux"|"tire"){charge.unwrap_or_default()-lowest_charge}else{0.0},
        "rally_armour":rally_armour,"tag_samples":tag_samples,"recipient_samples":recipient_samples,
        "magazine_samples":magazines,"scene":created.values().collect::<BTreeSet<_>>(),
        "owner_creates":created.iter().filter_map(|(wire,def)| received.contains(wire).then_some(def)).collect::<BTreeSet<_>>(),
        "blocked":blocking.iter().filter_map(|wire|created.get(wire)).collect::<BTreeSet<_>>(),
        "beam":beam,"orb_flight":flights,"orb_wire":orb_wire,"walk_samples":strides,
        "companion":companion,"pet_wire":pet_wire.samples,"caster_origin":[x,y,z],"companion_health":companion_wire_health,"gun_activations":gun_activations,"pull_samples":pull_samples,"barrier_floor_distance":barrier_floor_distance,"barrier_contacts":barrier_contacts,
        "companion_movement_updates":companion_wire_movement,"companion_script":companion_script,"gun_animation":gun_animation,"hit_ticks":hit_ticks,"hit_amounts":hit_amounts,"barrier_script":barrier_script});
    result["owner_diagnostics"] = json!(owner_diagnostics);
    result["last_owner_snapshot_frame"] = json!(last_owner_snapshot);
    result["ana_nano"] = nano_observations.result();
    result["ana_grenade"] = grenade_observations.result();
    result["lamp"] = lamp_observations.result();
    result["tire"] = tire_observations.result();
    result["orisa"] = orisa_observations.result();
    result["native_motion"] = native_motion.result();
    result["blizzard_status"]=blizzard_observations.result();
    result["input_lead_frames"]=json!(input_lead);
    result["input_burst"]=json!(input_burst);
    result["pet_simulation"] = json!(pet_wire.simulated);
    result["pet_script_health"] = json!(pet_wire.script_health);
    result["caster_eye"] = json!(caster_eye);
    result["flux_samples"] = json!(flux_samples);
    result["cast_gesture"] = json!(cast_gesture);
    result["companion_native_shots"] = json!(companion_native_shots);
    result["companion_visual"] = json!(companion_visual);
    result
}

fn actor_speed(pos: [f64; 3], anchor: [f64; 3]) -> f64 {
    (pos[0] - anchor[0]).hypot(pos[2] - anchor[2])
}

#[test]
#[ignore = "requires Brigitte and Practice Range in the prepared 104319 runtime"]
fn prepared_rally_input_delivers_named_armour_to_allies() {
    let dir = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&dir).unwrap();
    let schemas = Arc::new(Schemas::load(dir.join("data/game_schemas_174.json")).unwrap());
    let hero = assets.heroes().find_hero("Brigitte").unwrap().guid;
    let result = trial(&assets, &schemas, hero, "Brigitte", "rally", 32);
    eprintln!("Rally charge spent {}, nearby ally/enemy armour {}", result["charge_spent"], result["rally_armour"]);
    let contract: Json = serde_json::from_str(include_str!("../../../../../fixtures/behavior/named-rally-armour-v1.json")).unwrap();
    assert!(result["charge_spent"].as_f64().unwrap() > 95.0);
    let ally = result["rally_armour"][0].as_array().unwrap();
    assert!(ally.contains(&contract["input"]["pulse_amount"]));
    assert_eq!(ally.last(), Some(&contract["input"]["cap"]));
    assert!(result["rally_armour"][1].as_array().unwrap().is_empty());
}

fn orisa_trial(slot: &str, buttons: u32) -> (Json, Json) {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero = assets.heroes().find_hero("Orisa").unwrap().guid;
    let contract = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/charge-and-controlled-projectiles-v1.json"
    )).unwrap();
    (trial(&assets, &schemas, hero, "Orisa", slot, buttons), contract)
}

#[test]
#[ignore = "requires the prepared 104319 projectile controller and Practice Range"]
fn prepared_orisa_halt_freezes_its_orb_then_pulls_only_the_enemy() {
    let (data, contract) = orisa_trial("pull", 2);
    assert!(!data["owner_creates"].as_array().unwrap().contains(&json!(0x172c)),
        "the script controller must not create a standalone copy of the native orb");
    assert_eq!(data["projectiles"],1);
    assert!(data["orisa"]["wire"].as_array().unwrap().iter().any(|sample|
        sample["definition"]==0x172c && sample["position"].is_array()),
        "the acknowledged native orb must receive its controller position");
    let samples = data["pull_samples"].as_array().unwrap();
    let point = |row: &Json, col: usize| serde_json::from_value::<[f64; 3]>(row[col].clone()).unwrap();
    let frozen = samples.iter().find(|row| row[2] == true)
        .expect("second press must reach the moving orb");
    let end = samples.last().unwrap();
    let enemy = actor_speed(point(frozen, 3), point(end, 3));
    let ally = actor_speed(point(frozen, 4), point(end, 4));
    let remaining = actor_speed(point(end, 3), point(end, 1));
    eprintln!("Halt: {} samples, freeze frame {}, enemy moved {enemy:.2} m, remaining {remaining:.2} m, ally moved {ally:.2} m", samples.len(), frozen[0]);
    assert!((123..=135).contains(&frozen[0].as_u64().unwrap()));
    assert!(actor_speed(point(&samples[0], 1), point(frozen, 1)) > 2.0);
    assert_eq!(point(frozen, 1), point(end, 1));
    assert!(enemy > 1.7 && remaining < 0.35);
    assert!(ally <= contract["halt"]["ally_displacement_max"].as_f64().unwrap());
    assert_eq!(data["damage_credit"], 0.0);
}

#[test]
#[ignore = "requires build 104319 impact entity bindings and Practice Range"]
fn prepared_orisa_grounded_barrier_reaches_owner_and_blocks_enemy_fire() {
    let (data, contract) = orisa_trial("barrier", 16);
    eprintln!("Orisa barrier: creates {}, blocked {}, HP {}, script {}, floor distance {} m", data["owner_creates"], data["blocked"], data["companion_health"], data["companion_script"], data["barrier_floor_distance"]);
    assert!(data["owner_creates"].as_array().unwrap().contains(&json!(0x14a1)));
    assert!(data["barrier_floor_distance"].as_f64().is_some_and(|height| height < 0.25));
    assert_eq!(data["companion_health"], contract["barrier"]["health"]);
    assert_eq!(data["companion_script"], true);
    assert!(data["blocked"].as_array().unwrap().contains(&json!(0x14a1)));
}

#[test]
#[ignore = "requires the prepared 104319 summoned actor and Practice Range"]
fn prepared_bob_is_received_and_attacks_without_ashe_firing() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero = assets.heroes().find_hero("Ashe").unwrap().guid;
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/summoned-character-v1.json"
    ))
    .unwrap();
    let def = &contract["definition"];
    let data = trial(&assets, &schemas, hero, "Ashe", "bob", 32);
    pet_poses::assert_companion_ground_run(&data, &contract);
    let clips: BTreeSet<_> = data["companion_visual"].as_array().unwrap().iter()
        .flat_map(|sample| sample["animations"].as_array().unwrap())
        .filter_map(Json::as_u64).collect();
    eprintln!("Ashe authored cast gesture {}, companion animation states {clips:?}", data["cast_gesture"]);
    assert!(clips.contains(&contract["charge_animation_state"].as_u64().unwrap()),
        "the acknowledged phase script omitted its charge animation");
    assert!(clips.contains(&contract["charge_end_animation_state"].as_u64().unwrap()),
        "the acknowledged phase script omitted its authored charge-ending animation");
    assert_eq!(data["cast_gesture"], true, "authored cast gesture did not become active");
    assert!(data["companion_visual"].as_array().unwrap().iter().any(|sample| sample["graph"] == true),
        "observer received the gun but lost the movement and phase script");
    assert!(data["owner_creates"].as_array().unwrap().contains(def));
    assert_eq!(
        data["companion_health"].as_f64(),
        contract["max_health"].as_f64()
    );
    assert!(data["companion_movement_updates"].as_u64().unwrap() > 1);
    assert_eq!(
        data["companion_script"], true,
        "the companion's observer script must reach the peer"
    );
    assert!(
        data["hit_ticks"].as_array().unwrap().len() >= 2,
        "expected gun hits after the uppercut, hits {}, amounts {}, volleys {}, animation {}, last pose {}",
        data["hit_ticks"], data["hit_amounts"], data["gun_activations"].as_array().unwrap().len(), data["gun_animation"],
        data["companion"].as_array().unwrap().last().unwrap()
    );
    assert!(
        data["companion_native_shots"].as_array().unwrap().len() >= 2,
        "gun damage without native shot/tracer events: {}", data["companion_native_shots"]
    );
    let samples = data["companion"].as_array().unwrap();
    let hits = data["hit_ticks"].as_array().unwrap();
    assert_eq!(
        data["hit_amounts"][0],
        contract["uppercut_damage"].as_f64().unwrap()
    );
    assert!(
        data["hit_amounts"]
            .as_array()
            .unwrap()
            .iter()
            .skip(1)
            .any(|hp| hp.as_f64() == contract["weapon_damage"].as_f64())
    );
    assert_eq!(
        data["gun_animation"], true,
        "observer never received the arm-gun animation"
    );
    let first = &samples[0];
    let point = |v: &Json| serde_json::from_value::<[f64; 3]>(v.clone()).unwrap();
    let start = point(&first[2]);
    let caster = point(&first[3]);
    assert!(
        actor_speed(start, caster) < 0.5 && (start[1] - caster[1]).abs() < 0.12,
        "spawn {start:?}, caster {caster:?}"
    );
    let fastest = samples
        .iter()
        .filter(|s| s[5][1].as_i64().unwrap() > 0)
        .map(|s| {
            let [x, _, z] = point(&s[4]);
            x.hypot(z)
        })
        .fold(0.0, f64::max);
    assert!(
        fastest > contract["charge_speed"].as_f64().unwrap() * 0.8,
        "forward running pose, speed {fastest}"
    );
    let last = samples.last().unwrap();
    assert!(actor_speed(point(&last[2]), caster) > 1.0);
    assert_eq!(last[5], json!([0, 0]));
    let tick_seconds = f64::from(RETAIL_QUANTA) / 1_000_000.0;
    let gun_ticks =
        (contract["gun_lifetime_seconds"].as_f64().unwrap() / tick_seconds).round() as i64;
    let last_sample = last[0].as_i64().unwrap();
    assert!(
        (last_sample - hits[1].as_i64().unwrap() - gun_ticks).abs() <= 5,
        "the gun should retire ten seconds after it is ready, last pose {last_sample}"
    );
    assert!(
        data["gun_activations"].as_array().unwrap().len() >= 2,
        "no repeated acknowledged weapon activations: {}",
        data["gun_activations"]
    );
    eprintln!(
        "B.O.B. {fastest:.2} m/s, {} received volleys, damage at {hits:?}, last pose {last_sample}",
        data["gun_activations"].as_array().unwrap().len()
    );
    let control = trial(&assets, &schemas, hero, "Ashe", "bob", 0);
    assert!(control["companion"].as_array().unwrap().is_empty());
    assert!(control["hit_ticks"].as_array().unwrap().is_empty());
    let dropped = trial(&assets, &schemas, hero, "Ashe", "bob_drop", 32);
    pet_poses::assert_companion_lands(&dropped, &contract);
    let air = dropped["companion"].as_array().unwrap();
    let highest_y = point(&air[0][2])[1];
    assert!(
        air.iter().any(|s| point(&s[4])[1] < -1.0),
        "the companion should fall after an airborne cast"
    );
    assert!(
        air.iter().any(|s| {
            highest_y - point(&s[2])[1] > 1.5
                && s[6].as_u64().unwrap() & u64::from(crate::mover_posture::IN_AIR) == 0
        }),
        "the companion should land on the map"
    );
    let blocked = trial(&assets, &schemas, hero, "Ashe", "bob_wall", 32);
    assert!(
        blocked["hit_ticks"].as_array().unwrap().is_empty(),
        "enemy hit through the solid wall"
    );
}

#[test]
#[ignore = "requires the retail 104319 hero and collision records"]
fn prepared_field_barriers_and_moira_casts() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/hero-field-effects-v1.json"
    ))
    .unwrap();
    let mut shield_stride = None;
    for (hero, slot, button) in [
        ("Reinhardt", "barrier", 2),
        ("Reinhardt", "walk", 0),
        ("Brigitte", "barrier", 2),
        ("Sigma", "barrier", 2),
        ("Orisa", "barrier", 16),
        ("Winston", "barrier", 16),
        ("Symmetra", "barrier", 32),
        ("Zarya", "barrier", 8),
        ("Zarya", "barrier_ally", 16),
        ("Mei", "barrier", 8),
        ("Moira", "orb_damage", 2),
        ("Moira", "orb_heal", 1),
        ("Moira", "beam", 2),
        ("Moira", "fade", 8),
        ("Moira", "walk", 0),
    ] {
        let guid = assets.heroes().find_hero(hero).unwrap().guid;
        let data = trial(&assets, &schemas, guid, hero, slot, button);
        if let Some(dir) = std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR") {
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join(format!("{hero}-{slot}.json")),
                serde_json::to_vec_pretty(&data).unwrap(),
            )
            .unwrap();
        }
        eprintln!(
            "{hero} {slot}: scene {} received {} script {} blocked {} motion {} flights {} beam {}",
            data["scene"],
            data["owner_creates"],
            data["companion_script"],
            data["blocked"],
            data["movement_m"],
            data["orb_flight"].as_array().unwrap().len(),
            data["beam"]
        );
        if slot == "beam" {
            let samples = data["beam"].as_array().unwrap();
            assert_eq!(samples.len(), 6);
            assert!(samples[..4].iter().all(|s| s["target_locked"] == true));
            assert!(samples[4..].iter().all(|s| s["target_locked"] == false));
            let from = &samples[0]["contact"];
            let to = &samples[3]["contact"];
            assert_eq!(from[0], to[0]);
            assert_eq!(from[1], to[1]);
            let shift = to[2].as_f64().unwrap() - from[2].as_f64().unwrap();
            assert!(
                shift
                    >= contract["grasp"]["minimum_endpoint_shift_metres"]
                        .as_f64()
                        .unwrap()
            );
            assert!(
                shift
                    <= contract["grasp"]["target_lateral_step_metres"]
                        .as_f64()
                        .unwrap()
            );
        }
        if slot.starts_with("orb_") {
            let kind = slot.trim_start_matches("orb_");
            let definition = &contract["orbs"][kind]["entity"];
            let mut last: Option<[f64; 3]> = None;
            let mut bounces = 0;
            for row in data["orb_flight"].as_array().unwrap() {
                assert_eq!(&row[1], definition);
                let velocity: [f64; 3] = serde_json::from_value(row[3].clone()).unwrap();
                assert!(
                    (crate::static_ray::norm(velocity)
                        - contract["orbs"]["speed"].as_f64().unwrap())
                    .abs()
                        < 0.001
                );
                if last
                    .is_some_and(|prev| prev.iter().zip(velocity).any(|(a, b)| (a - b).abs() > 0.1))
                {
                    bounces += 1;
                }
                last = Some(velocity);
            }
            assert!(
                bounces >= contract["orbs"]["minimum_reflections"].as_u64().unwrap(),
                "{slot} ricochets {bounces}"
            );
            assert!(
                data["orb_wire"].as_array().unwrap().len() > 1,
                "the owner must receive positions after a rebound"
            );
        }
        if let Some(def) = contract["barriers"].get(hero).filter(|_| slot == "barrier") {
            for field in ["scene", "owner_creates", "blocked"] {
                assert!(
                    data[field].as_array().unwrap().contains(def),
                    "{hero} missing from {field}"
                );
            }
        }
        if hero == "Reinhardt" {
            let samples = data["walk_samples"].as_array().unwrap();
            let distance = samples[4].as_f64().unwrap() - samples[0].as_f64().unwrap();
            if slot == "barrier" {
                shield_stride = Some(distance);
            } else {
                assert!(
                    (shield_stride.unwrap() / distance
                        - contract["held_shield_speed_fraction"].as_f64().unwrap())
                    .abs()
                        < 0.01
                );
            }
        }
    }
}

#[test]
#[ignore = "requires the 104319 Practice Range and Zarya's Projected Barrier"]
fn prepared_zarya_projected_barrier_tags_only_its_ally_until_expiry() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero = assets.heroes().find_hero("Zarya").unwrap().guid;
    let cast = trial(&assets, &schemas, hero, "Zarya", "barrier_ally", 16);
    let control = trial(&assets, &schemas, hero, "Zarya", "barrier_ally", 0);
    let samples = cast["tag_samples"].as_array().unwrap();
    let held: Vec<_> = samples.iter().filter(|sample| sample[1] == true).collect();
    assert!(!held.is_empty(), "ally never received the barrier tag");
    assert!(samples.iter().all(|sample| sample[2] == false), "enemy received the barrier tag");
    assert!(samples.iter().filter(|sample| sample[0].as_u64().unwrap() < 85)
        .all(|sample| sample[1] == false));
    assert_eq!(samples.last().unwrap()[1], false, "barrier tag survived expiry");
    assert!(control["tag_samples"].as_array().unwrap().iter()
        .all(|sample| sample[1] == false && sample[2] == false));
    let recipient = cast["recipient_samples"].as_array().unwrap();
    assert!(recipient.iter().any(|sample| sample[1] == true && sample[2] == true),
        "ally's recipient script never activated its barrier visual");
    assert!(recipient.iter().all(|sample| sample[3] == false), "recipient script fault");
    assert_eq!(recipient.last().unwrap()[2], false, "barrier visual survived expiry");
    assert!(control["recipient_samples"].as_array().unwrap().iter()
        .all(|sample| sample[1] == false), "recipient script without a cast");
    eprintln!("Zarya Projected Barrier tag first={:?}, last={:?}, active frames={}",
        held.first(), held.last(), held.len());
}

#[test]
#[ignore = "requires the 104319 stock Practice Range runtime"]
fn prepared_all_32_hero_ability_effects() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let heroes: Vec<_> = assets
        .heroes()
        .heroes()
        .map(|h| (h.guid, h.name.clone()))
        .collect();
    assert_eq!(heroes.len(), 32);
    let dir = std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").map(PathBuf::from);
    if let Some(dir) = &dir {
        std::fs::create_dir_all(dir).unwrap();
    }
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let cursor = AtomicUsize::new(0);
    let errors = AtomicUsize::new(0);
    let excluded = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let i=cursor.fetch_add(1,Ordering::Relaxed);
                    let Some((guid,name))=heroes.get(i) else {break};
                    let mut rows=Vec::new();
                    for (slot,mask) in SLOTS {
                        if name == "Doomfist" && slot == "ultimate" {
                            excluded.fetch_add(1, Ordering::Relaxed);
                            rows.push(json!({"slot":slot,"status":"excluded_by_user"}));
                            continue;
                        }
                        let result=catch_unwind(AssertUnwindSafe(||{
                            let mut data = trial(&assets,&schemas,*guid,name,slot,mask);
                            data["neutral"] = trial(&assets,&schemas,*guid,name,slot,0);
                            data
                        }));
                        rows.push(result.unwrap_or_else(|e| {
                            errors.fetch_add(1,Ordering::Relaxed);
                            json!({"slot":slot,"error":e.downcast_ref::<String>().map(String::as_str).or_else(||e.downcast_ref::<&str>().copied()).unwrap_or("trial interrupted")})
                        }));
                    }
                    let failures=rows.iter().filter(|row|!row["error"].is_null()).count();
                    let diagnostics:usize=rows.iter().map(|row|row["owner_diagnostics"].as_array().map_or(0,Vec::len)
                        +row["neutral"]["owner_diagnostics"].as_array().map_or(0,Vec::len)).sum();
                    let report=json!({"build":104319,"hero":name,"abilities":rows,
                        "scope":"authored command/control execution smoke; original-client acceptance remains open"});
                    if dir.is_some() {
                        projectile_motion::save_report(&format!("{guid:016X}.json"),&report);
                    }
                    println!("hero={name}; scenarios={}; interrupted={failures}; diagnostic_sites={diagnostics}",SLOTS.len());
                }
            });
        }
    });
    assert_eq!(excluded.load(Ordering::Relaxed), 1,
        "the excluded Doomfist ultimate must not run in this regression milestone");
    assert_eq!(
        errors.load(Ordering::Relaxed),
        0,
        "one or more roster scenarios could not be completed"
    );
}

//! Repeated Scrap Gun alternate fire against a naturally placed, hooked NPC.
use super::*;
type Vec3 = [f64; 3];
fn distance(a: Vec3, b: Vec3) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
}

fn nearby_caster(
    scene: &mut PreparedScene,
    hero: u64,
    target: u32,
    range: f64,
) -> Option<(crate::mover::Mover, [i32; 2], Json)> {
    let exact_sector = std::env::var("ORPHEUS_HOOK_CASTER_SECTOR")
        .ok()
        .map(|value| {
            value
                .parse::<u32>()
                .expect("caster sector must be in 0..64")
        });
    nearby_caster_in_sector(scene, hero, target, range, exact_sector)
}

fn nearby_caster_in_sector(
    scene: &mut PreparedScene,
    hero: u64,
    target: u32,
    range: f64,
    exact_sector: Option<u32>,
) -> Option<(crate::mover::Mover, [i32; 2], Json)> {
    let (at, shape, template, target_yaw) = {
        let (room, queries) = scene.bot_simulation();
        let bot = room
            .bodies()
            .ok()?
            .find(|bot| bot.entity == target && !bot.dead)?;
        (
            bot.position,
            queries.target(bot),
            room.player_body_by_owner(player_entity(0))?.body_template,
            bot.yaw,
        )
    };
    assert!(exact_sector.is_none_or(|sector| sector < 64));
    let sectors: Vec<u32> = exact_sector.map_or_else(|| (0..64).collect(), |sector| vec![sector]);
    for sector in sectors {
        let heading = i32::from((sector * 1024) as i16);
        let forward = crate::game_hitscan::direction_for_angles(heading, 0);
        let probe = [
            at[0] + forward[0] * range,
            at[1] + 3.,
            at[2] + forward[2] * range,
        ];
        let Some(floor) = scene
            .bot_simulation()
            .1
            .combat_wall(probe, [0., -1., 0.], 6.)
            .unwrap()
        else {
            continue;
        };
        let ground = probe[1] - floor.distance;
        if floor.normal[1] < 0.9 {
            continue;
        }
        let position = [probe[0], ground, probe[2]];
        let yaw = crate::facing::angles([at[0] - position[0], 0., at[2] - position[2]])?[0];
        let Ok(mover) = scene.player_spawn_mover_at(template, 0, position, yaw) else {
            continue;
        };
        let Some(eye) = crate::game_combat::script_eye_position(hero, &mover) else {
            continue;
        };
        let center = [at[0], at[1] + shape.height * 0.5, at[2]];
        let length = distance(center, eye);
        let direction = std::array::from_fn(|i| (center[i] - eye[i]) / length);
        if scene
            .bot_simulation()
            .1
            .combat_wall(eye, direction, length)
            .unwrap()
            .is_some()
        {
            continue;
        }
        let aim = crate::facing::angles(std::array::from_fn(|i| center[i] - eye[i]))?;
        let target_forward =
            crate::game_hitscan::direction_for_angles(target_yaw.round_ties_even() as i32, 0);
        let relative_heading = (forward[0] * target_forward[0] + forward[2] * target_forward[2])
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees();
        return Some((
            mover,
            aim,
            json!({"target":target,"target_position":at,
            "target_height":shape.height,"target_radius":shape.radius,
            "caster_position":position,"caster_eye":eye,"aim":aim,
            "measured_eye_range":length,"requested_planar_range":range,"sector":sector,
            "target_yaw":target_yaw,"relative_target_heading_degrees":relative_heading,
            "requested_exact_sector":exact_sector}),
        ));
    }
    None
}

fn save(name: &str, report: &Json) {
    let dir = PathBuf::from(std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let temporary = path.with_extension("json.tmp");
    {
        let mut file = File::create(&temporary).unwrap();
        file.write_all(&serde_json::to_vec_pretty(report).unwrap())
            .unwrap();
        file.sync_all().unwrap();
    }
    std::fs::rename(temporary, &path).unwrap();
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap()
        .sync_all()
        .unwrap();
}

#[test]
#[ignore = "requires prepared104319 map collision and original stationary NPCs"]
fn prepared_hook_side_positions_require_valid_floor_and_native_npc_yaw() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/hook-side-placement-v1.json"
    ))
    .unwrap();
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero = assets.heroes().find_hero("Roadhog").unwrap().guid;
    let scene = assets.prepare(GameMap::practice_range()).unwrap();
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
    let _setup = startup::join_observed(
        &mut state,
        &server,
        &mut client,
        &schemas,
        (0xc000_1002, hero),
        &mut Default::default(),
        |_, _, _| {},
    );
    let scene = &mut state
        .rooms
        .get_mut(&MATCH)
        .unwrap()
        .world
        .as_mut()
        .unwrap()
        .scene;
    let npc_layout = |scene: &PreparedScene| {
        scene
            .simulation()
            .bodies()
            .unwrap()
            .map(|bot| (bot.entity, bot.position, bot.yaw, bot.dead))
            .collect::<Vec<_>>()
    };
    let before = npc_layout(scene);
    let mut placements = Vec::new();
    let mut unavailable = Vec::new();
    let low = contract["side_angle_degrees"][0].as_f64().unwrap();
    let high = contract["side_angle_degrees"][1].as_f64().unwrap();
    for target in contract["stationary_targets"].as_array().unwrap() {
        let target =
            u32::from_str_radix(target.as_str().unwrap().trim_start_matches("0x"), 16).unwrap();
        for range in contract["ranges_m"].as_array().unwrap() {
            let range = range.as_f64().unwrap();
            for sector in 0..contract["sector_count"].as_u64().unwrap() as u32 {
                match nearby_caster_in_sector(scene, hero, target, range, Some(sector)) {
                    Some((_, _, mut evidence)) => {
                        let angle = evidence["relative_target_heading_degrees"]
                            .as_f64()
                            .unwrap();
                        evidence["side_case"] = json!((low..=high).contains(&angle));
                        placements.push(evidence);
                    }
                    None => {
                        unavailable.push(json!({"target":target,"range_m":range,"sector":sector}))
                    }
                }
            }
        }
    }
    assert_eq!(
        before,
        npc_layout(scene),
        "placement probes must preserve every NPC"
    );
    let sides = placements.iter().filter(|p| p["side_case"] == true).count();
    save(
        "hook-side-placements.json",
        &json!({
            "build":104319,"scope":"placement prerequisites, not cast acceptance",
            "valid":placements,"unavailable":unavailable,"side_count":sides
        }),
    );
    assert!(
        sides
            >= contract["expected"]["minimum_valid_side_placements"]
                .as_u64()
                .unwrap() as usize,
        "no valid side placement was found; this is not a Hook physics result"
    );
}

fn describe(snapshot: &crate::script_init::Snapshot) -> Json {
    json!({"clock":snapshot.now_ms,"revision":snapshot.revision,
        "globals":snapshot.variables.iter().filter(|(key,_)|[33,338,342,375,7605].contains(key))
            .map(|(key,value)|(*key,format!("{value:?}"))).collect::<Vec<_>>(),
        "instances":snapshot.instances.iter().filter(|(_,instance)|
            matches!(instance.graph,0x1c8|0x1c9|0x1c6|0x1ed|0x1ee|0x1ef|0x1f1)||instance.variables.contains_key(&53))
            .map(|(id,instance)|json!({"id":id,"graph":instance.graph,
                "states":instance.states.iter().filter(|(_,state)|state.active)
                    .map(|(raw,state)|json!({"raw":raw,"kind":format!("{:?}",state.kind),"start":state.start_ms})).collect::<Vec<_>>(),
                "variables":instance.variables.iter().filter(|(key,_)|[33,53,61,338,342,375,431,434,7605].contains(key))
                    .map(|(key,value)|(*key,format!("{value:?}"))).collect::<Vec<_>>() })).collect::<Vec<_>>(),
        "diagnostics":snapshot.diagnostics.iter().map(|value|format!("{value:?}")).collect::<Vec<_>>(),
        "timers":format!("{:?}",snapshot.pending_timers)})
}

fn trial(
    assets: &SceneAssets,
    schemas: &Arc<Schemas>,
    contract: &Json,
    target: u32,
    mode: &str,
) -> Json {
    let rehook = mode == "rehook-secondary";
    let far_no_hook = mode == "far-no-hook";
    let move_far = mode == "hook-far-secondary";
    let hook = !matches!(mode, "no-hook" | "far-no-hook");
    let shoot = mode != "hook-only";
    let scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = assets.heroes().find_hero("Roadhog").unwrap().guid;
    let initial = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|bot| bot.entity == target && !bot.dead)
        .unwrap();
    assert!(initial.spawn.route.is_empty() && initial.spawn.team == 1);
    let spawn = Arc::clone(&initial.spawn);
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
        (target, hero),
        &mut Default::default(),
        |_, _, _| {},
    );
    state.rooms.get_mut(&MATCH).unwrap().members[&ticket.conn]
        .peer
        .as_mut()
        .unwrap()
        .observed_receipts = None;
    let mut aim = [-16384, 0];
    let mut rows = Vec::new();
    let mut wire = Vec::new();
    let mut commands = Vec::new();
    let mut stopped = None;
    let mut start_target = None;
    let mut far_setups = Vec::new();
    let mut caster_setups = Vec::new();
    let setup_range_override = std::env::var("ORPHEUS_HOOK_SETUP_RANGE_M")
        .ok()
        .map(|value| {
            value
                .parse::<f64>()
                .expect("setup range must be a finite distance")
        });
    assert!(
        setup_range_override.is_none_or(|range| range.is_finite() && range > 0.0 && range <= 20.0)
    );
    let mut max_pull = 0.0_f64;
    let flick_degrees = std::env::var("ORPHEUS_HOOK_FLICK_DEGREES")
        .ok()
        .map(|value| {
            value
                .parse::<i32>()
                .expect("Hook flick must be an integer angle")
        });
    assert!(flick_degrees.is_none_or(|angle| matches!(angle, -90 | 90 | 180)));
    let mut contact_elapsed = None;
    let mut previous_health = None;
    let mut flick_yaw = None;
    let plan = if rehook {
        &contract["rehook"]
    } else {
        &contract["input"]
    };
    let hook_frames: Vec<u32> = if rehook { vec![85, 885] } else { vec![85] };
    let first = plan["secondary_frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_u64().unwrap() as u32)
        .collect::<Vec<_>>();
    let press = contract["input"]["press_frames"].as_u64().unwrap() as u32;
    let end = plan["end_frame"].as_u64().unwrap() as u32;
    for elapsed in 1..=end {
        let frame = setup.tick + elapsed;
        let now = setup.now + Duration::from_micros(u64::from(elapsed) * u64::from(RETAIL_QUANTA));
        let scene = &mut state
            .rooms
            .get_mut(&MATCH)
            .unwrap()
            .world
            .as_mut()
            .unwrap()
            .scene;
        if elapsed == contract["input"]["setup_frame"].as_u64().unwrap() as u32 {
            let requested = if far_no_hook {
                contract["far"]["range_m"].as_f64().unwrap()
            } else {
                contract["input"][if hook {
                    "hook_range_m"
                } else {
                    "unhooked_weapon_range_m"
                }]
                .as_f64()
                .unwrap()
            };
            let requested = setup_range_override.unwrap_or(requested);
            let before = scene
                .simulation()
                .bodies()
                .unwrap()
                .map(|bot| (bot.entity, bot.position, bot.yaw, bot.dead))
                .collect::<Vec<_>>();
            let placement = if let Some(sector) = contract["scenario_setup_sector"].as_u64() {
                nearby_caster_in_sector(scene, hero, target, requested, Some(sector as u32))
            } else {
                nearby_caster(scene, hero, target, requested)
            };
            let Some((mover, direction, evidence)) = placement else {
                stopped = Some(json!({"frame":elapsed,"phase":"caster placement"}));
                break;
            };
            caster_setups.push(json!({"frame":elapsed,"evidence":evidence.clone()}));
            if far_no_hook {
                assert!(
                    evidence["measured_eye_range"].as_f64().unwrap()
                        > contract["far"]["minimum_eye_range_m"].as_f64().unwrap()
                );
                far_setups.push(json!({"frame":elapsed,"evidence":evidence}));
            }
            aim = direction;
            scene
                .simulation_mut()
                .player_body_by_owner_mut(player_entity(0))
                .unwrap()
                .mover = mover;
            let after = scene
                .simulation()
                .bodies()
                .unwrap()
                .map(|bot| (bot.entity, bot.position, bot.yaw, bot.dead))
                .collect::<Vec<_>>();
            assert_eq!(before, after, "caster setup must preserve every NPC");
            scene
                .simulation_mut()
                .body_mut(target)
                .unwrap()
                .enable_contact_trace();
        }
        if move_far && elapsed == contract["far"]["setup_before_second_m2"].as_u64().unwrap() as u32
        {
            let before_generation = scene
                .simulation()
                .spatial_frame()
                .as_ref()
                .and_then(|frame| frame.body_generation(target));
            let before = (
                scene
                    .simulation()
                    .bodies()
                    .unwrap()
                    .map(|bot| (bot.entity, bot.position, bot.yaw, bot.dead))
                    .collect::<Vec<_>>(),
                scene.simulation().body_healths().unwrap(),
            );
            let requested = contract["far"]["range_m"].as_f64().unwrap();
            let Some((mover, direction, evidence)) = nearby_caster(scene, hero, target, requested)
            else {
                stopped = Some(json!({"frame":elapsed,"phase":"far caster placement"}));
                break;
            };
            aim = direction;
            scene
                .simulation_mut()
                .player_body_by_owner_mut(player_entity(0))
                .unwrap()
                .mover = mover;
            let after = (
                scene
                    .simulation()
                    .bodies()
                    .unwrap()
                    .map(|bot| (bot.entity, bot.position, bot.yaw, bot.dead))
                    .collect::<Vec<_>>(),
                scene.simulation().body_healths().unwrap(),
            );
            assert_eq!(before, after, "far setup may move only the caster");
            assert_eq!(
                before_generation,
                scene
                    .simulation()
                    .spatial_frame()
                    .as_ref()
                    .and_then(|frame| frame.body_generation(target)),
                "far placement cannot replace the target generation"
            );
            let observed = evidence["measured_eye_range"].as_f64().unwrap();
            assert!(
                observed > contract["far"]["minimum_eye_range_m"].as_f64().unwrap(),
                "far M2 must be beyond the direct orb phase: {evidence}"
            );
            far_setups.push(json!({"frame":elapsed,"evidence":evidence}));
        }
        let mut aim_geometry = None;
        if elapsed >= contract["input"]["setup_frame"].as_u64().unwrap() as u32 {
            let (eye, position, height) = {
                let (sim, queries) = scene.bot_simulation();
                let source = sim.player_body_by_owner(player_entity(0)).unwrap();
                let Some(bot) = sim.bodies().unwrap().find(|bot| bot.entity == target) else {
                    stopped = Some(
                        json!({"frame":elapsed,"phase":"target body retired","target":target}),
                    );
                    break;
                };
                (
                    crate::game_combat::script_eye_position(hero, &source.mover).unwrap(),
                    bot.position,
                    queries.target(bot).height,
                )
            };
            aim = crate::facing::angles([
                position[0] - eye[0],
                position[1] + height * 0.5 - eye[1],
                position[2] - eye[2],
            ])
            .unwrap();
            let center = [position[0], position[1] + height * 0.5, position[2]];
            let length = distance(eye, center);
            let direction = std::array::from_fn(|axis| (center[axis] - eye[axis]) / length);
            let obstruction = scene.bot_simulation().1.combat_wall(eye, direction, length)
                .unwrap().map(|hit| json!({"distance":hit.distance,"normal":hit.normal,
                    "point":std::array::from_fn::<_,3,_>(|axis|eye[axis]+direction[axis]*hit.distance)}));
            aim_geometry = Some(json!({"eye":eye,"target_center":center,"distance":length,
                "terrain":obstruction}));
            if let (Some(contact), Some(degrees)) = (contact_elapsed, flick_degrees) {
                if elapsed > contact && elapsed <= contact + 12 {
                    let yaw = *flick_yaw.get_or_insert_with(|| {
                        (aim[0] as i16).wrapping_add(
                            (f64::from(degrees) * 65536.0 / 360.0).round_ties_even() as i16,
                        )
                    });
                    aim[0] = i32::from(yaw);
                }
            }
        }
        let pressed = shoot && first.iter().any(|&at| (at..at + press).contains(&elapsed));
        let buttons = if hook
            && hook_frames
                .iter()
                .any(|&at| (at..at + 4).contains(&elapsed))
        {
            8
        } else if pressed {
            2
        } else {
            0
        };
        let payload =
            command_batch_with_pitch(frame, 1, aim[0] as i16, aim[1] as i16, buttons, false);
        let mut reader = BitReader::new(&payload);
        read_channel(&mut reader, schemas).unwrap();
        let decoded = crate::commands::read_commands(&mut reader).unwrap();
        assert_eq!((decoded[0].frame, decoded[0].buttons), (frame, buttons));
        commands.push(
            json!({"elapsed":elapsed,"frame":frame,"buttons":buttons,"yaw":aim[0],"pitch":aim[1]}),
        );
        client.send(ACK, payload);
        startup::receive_request(&mut state, &server, now);
        while state.advance_input(now).unwrap() {}
        let previous = state.clock.frame();
        state.tick(&server, now, 0).unwrap();
        let tick = state.clock.frame();
        let nearby_bodies = {
            let scene = &mut state
                .rooms
                .get_mut(&MATCH)
                .unwrap()
                .world
                .as_mut()
                .unwrap()
                .scene;
            let (sim, queries) = scene.bot_simulation();
            if let Some(bot) = sim.body_mut(target) {
                bot.enable_contact_trace();
            }
            let target_point = sim
                .bodies()
                .unwrap()
                .find(|bot| bot.entity == target)
                .map(|bot| bot.position);
            sim.bodies()
                .unwrap()
                .filter(|bot| target_point.is_some_and(|at| distance(bot.position, at) < 4.0))
                .map(|bot| {
                    let shape = queries.target(bot);
                    json!({"entity":bot.entity,"position":bot.position,"dead":bot.dead,
                        "height":shape.height,"radius":shape.radius,"team":bot.spawn.team})
                })
                .collect::<Vec<_>>()
        };
        let sim = state.rooms[&MATCH]
            .world
            .as_ref()
            .unwrap()
            .scene
            .simulation();
        let source = sim.player_body_by_owner(player_entity(0)).unwrap();
        let target_body = sim.bodies().unwrap().find(|bot| bot.entity == target);
        let hp = sim.body_healths().unwrap().get(&target).copied();
        if hook
            && contact_elapsed.is_none()
            && (85..=145).contains(&elapsed)
            && hp
                .zip(previous_health)
                .is_some_and(|(now, previous)| now < previous)
        {
            contact_elapsed = Some(elapsed);
        }
        previous_health = hp;
        let generation = sim
            .spatial_frame()
            .as_ref()
            .and_then(|frame| frame.body_generation(target));
        let mut ammunition = Vec::new();
        let snapshot = source
            .runtime
            .as_ref()
            .and_then(|runtime| runtime.snapshot());
        if let Some(snapshot) = snapshot {
            ammunition = snapshot
                .instances
                .iter()
                .filter_map(|(id, instance)| match instance.variables.get(&53) {
                    Some(crate::script_wire::Value::Integer(value)) => {
                        Some(json!({"id":id,"graph":instance.graph,"ammo":value}))
                    }
                    _ => None,
                })
                .collect();
        }
        let position = target_body.map(|bot| bot.position);
        if elapsed == 84 {
            start_target = position;
        }
        if let (Some(start), Some(position)) = (start_target, position) {
            max_pull = max_pull.max(
                distance(start, source.mover.pose().position)
                    - distance(position, source.mover.pose().position),
            );
        }
        let row = json!({"elapsed":elapsed,"room_frame":tick,"source":source.id.entity,"source_generation":source.id.generation,
            "source_position":source.mover.pose().position,"source_alive":source.alive(),"target":target,
            "target_position":position,"target_health":hp,"target_dead":target_body.map(|bot|bot.dead),
            "aim_geometry_before_input":aim_geometry,
            "target_contact_clip":target_body.and_then(|bot|bot.last_contact_clip()),
            "nearby_bodies":nearby_bodies,
            "same_spawn":target_body.is_some_and(|bot|Arc::ptr_eq(&spawn,&bot.spawn)),"target_generation":generation,
            "target_flags":sim.spatial_frame().as_ref().and_then(|frame|frame.actor_filter_flags(target)),
            "ammo":ammunition,"owner":if elapsed%3==0||pressed {snapshot.map(describe)}else{None},
            "recipient":if elapsed%6==0 {sim.enemy_projections().unwrap().find(|projection|projection.snapshot.entity==target).map(|projection|describe(projection.snapshot))}else{None},
            "physical_flights":sim.observed_flights_for_test().into_iter().map(|(definition,point,velocity)|json!({"definition":definition,"point":point,"velocity":velocity})).collect::<Vec<_>>()});
        rows.push(row);
        if tick / SEND_EVERY != previous / SEND_EVERY {
            let packet = client.receive();
            assert!(client.window.accept(packet.seq));
            let ack = input_ack(schemas, &packet);
            for record in world_records(schemas, &packet) {
                if record.entity == target
                    || !record.launched_projectiles.is_empty()
                    || record.projectile_release.is_some()
                    || record.projectile_position.is_some()
                {
                    wire.push(json!({"elapsed":elapsed,"command_ack":ack,"entity":record.entity,"health":record.total_health,
                        "definition":record.definition,"operation":record.operation,"launches":record.launched_projectiles,
                        "release":record.projectile_release,"release_point":record.projectile_release_position,
                        "projectile_position":record.projectile_position,"projectile_velocity":record.projectile_velocity}));
                }
            }
        }
        if !source.alive() || snapshot.is_none() {
            stopped = Some(json!({"frame":elapsed,"phase":"source died or VM stopped"}));
            break;
        }
    }
    let mut metrics = Vec::new();
    let mut failures = Vec::new();
    if hook && max_pull < contract["expected"]["minimum_pull_m"].as_f64().unwrap() {
        failures.push(format!(
            "Hook prerequisite: target approached only{max_pull}m"
        ));
    }
    if hook {
        for &at in &hook_frames {
            let before = rows.iter().find(|row| row["elapsed"] == at - 1);
            let minimum = rows
                .iter()
                .filter(|row| {
                    row["elapsed"]
                        .as_u64()
                        .is_some_and(|frame| (u64::from(at)..=u64::from(at + 60)).contains(&frame))
                })
                .filter_map(|row| row["target_health"].as_f64())
                .fold(f64::INFINITY, f64::min);
            if let Some(before) = before {
                let hp = before["target_health"].as_f64().unwrap_or(0.);
                if before["target_dead"] != false
                    || before["same_spawn"] != true
                    || before["target_generation"].is_null()
                    || hp - minimum < 1.
                {
                    failures.push(format!("Hook contact at{at} requires a living same-spawn body and real damage; health{hp}->{minimum}"));
                }
            } else {
                failures.push(format!("missing Hook baseline at{at}"));
            }
        }
    }
    for &at in &first {
        let Some(before) = rows.iter().find(|row| row["elapsed"] == at - 1) else {
            failures.push(format!("no baseline before shot{at}"));
            continue;
        };
        if before["target_dead"] != false
            || before["target_health"].as_f64().is_none_or(|hp| hp <= 0.)
            || before["same_spawn"] != true
            || before["target_generation"].is_null()
        {
            failures.push(format!(
                "shot{at} requires living admitted same body: {before}"
            ));
            continue;
        }
        let initial = before["target_health"].as_f64().unwrap();
        let last = at + contract["input"]["window_frames"].as_u64().unwrap() as u32;
        let minimum = rows
            .iter()
            .filter(|row| {
                row["elapsed"]
                    .as_u64()
                    .is_some_and(|frame| (u64::from(at)..=u64::from(last)).contains(&frame))
            })
            .filter_map(|row| row["target_health"].as_f64())
            .fold(initial, f64::min);
        let amount = initial - minimum;
        let before_wire = wire
            .iter()
            .filter(|row| {
                row["entity"] == target
                    && row["elapsed"]
                        .as_u64()
                        .is_some_and(|frame| frame < u64::from(at))
            })
            .filter_map(|row| row["health"].as_f64())
            .last();
        let wire_minimum = wire
            .iter()
            .filter(|row| {
                row["entity"] == target
                    && row["elapsed"]
                        .as_u64()
                        .is_some_and(|frame| (u64::from(at)..=u64::from(last)).contains(&frame))
            })
            .filter_map(|row| row["health"].as_f64())
            .fold(before_wire.unwrap_or(f64::INFINITY), f64::min);
        if !wire_minimum.is_finite() || (wire_minimum - minimum).abs() > 0.05 {
            failures.push(format!("secondary window{at} received health{wire_minimum} differs from settled health{minimum}"));
        }
        let original_generation = rows
            .iter()
            .find(|row| row["elapsed"] == 84)
            .map(|row| &row["target_generation"]);
        if original_generation != Some(&before["target_generation"]) {
            failures.push(format!(
                "shot{at} changed target generation instead of exercising the same recipient"
            ));
        }
        let ammo_used = before["ammo"].as_array().unwrap().iter().any(|baseline| {
            let Some(initial) = baseline["ammo"].as_i64() else {
                return false;
            };
            rows.iter()
                .filter(|row| {
                    row["elapsed"]
                        .as_u64()
                        .is_some_and(|frame| (u64::from(at)..=u64::from(last)).contains(&frame))
                })
                .flat_map(|row| row["ammo"].as_array().unwrap())
                .any(|after| {
                    after["id"] == baseline["id"]
                        && after["graph"] == baseline["graph"]
                        && after["ammo"]
                            .as_i64()
                            .is_some_and(|remaining| remaining < initial)
                })
        });
        if shoot && !ammo_used {
            failures.push(format!("secondary at{at} consumed no ammunition"));
        }
        metrics.push(json!({"frame":at,"before":initial,"minimum":minimum,"damage":amount,"wire_minimum":wire_minimum,"before_wire":before_wire,"ammo_used":ammo_used,"before_ammo":before["ammo"]}));
        if shoot
            && amount
                < contract["expected"]["minimum_damage_each_secondary"]
                    .as_f64()
                    .unwrap()
        {
            failures.push(format!("secondary at{at} caused{amount} damage"));
        }
        if !shoot && amount > 0.001 {
            failures.push(format!("neutral Hook-only window{at} lost{amount} health"));
        }
    }
    if let Some(reason) = &stopped {
        failures.push(format!("scenario prerequisite:{reason}"));
    }
    json!({"mode":mode,"target":target,"hook":hook,"shoot":shoot,"pull":max_pull,"metrics":metrics,
        "flick_degrees":flick_degrees,"flick_contact_elapsed":contact_elapsed,
        "caster_setups":caster_setups,"setup_range_override":setup_range_override,
        "rows":rows,"wire":wire,"commands":commands,"far_setups":far_setups,"failures":failures,"stopped":stopped})
}

#[test]
#[ignore = "requires104319 natural stationary NPCs and real State/UDP Hook+repeated secondary input"]
fn prepared_hook_recipient_takes_repeated_secondary_damage() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/hook-repeated-secondary-v1.json"
    ))
    .unwrap();
    let selected = std::env::var("ORPHEUS_HOOK_DAMAGE_TARGET")
        .ok()
        .unwrap_or_else(|| contract["primary_target"].as_str().unwrap().to_owned());
    assert!(
        contract["stationary_targets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|target| target.as_str() == Some(selected.as_str()))
    );
    let target = u32::from_str_radix(selected.trim_start_matches("0x"), 16).unwrap();
    let mut cases = Vec::new();
    let mut failures = Vec::new();
    for mode in [
        "hook-only",
        "no-hook",
        "hook-secondary",
        "rehook-secondary",
        "far-no-hook",
        "hook-far-secondary",
    ] {
        if std::env::var("ORPHEUS_HOOK_DAMAGE_MODE").is_ok_and(|selected| selected != mode) {
            continue;
        }
        let result = trial(&assets, &schemas, &contract, target, mode);
        eprintln!(
            "HOOK_SECONDARY {mode} {target:08X} metrics{} failures{}",
            result["metrics"],
            result["failures"].as_array().unwrap().len()
        );
        failures.extend(
            result["failures"]
                .as_array()
                .unwrap()
                .iter()
                .map(|failure| format!("{mode}: {failure}")),
        );
        save(&format!("hook-secondary-{target:08x}-{mode}.json"), &result);
        cases.push(result);
    }
    assert!(!cases.is_empty(), "unknown Hook damage mode selector");
    save(
        "hook-repeated-secondary.json",
        &json!({"build":104319,"cases":cases,"failures":failures}),
    );
    assert!(
        failures.is_empty(),
        "repeated Hook secondary damage failures: {}",
        failures.join("; ")
    );
}

#[test]
#[ignore = "requires prepared104319 actual blocked Hook and clear-line recovery controls"]
fn prepared_blocked_hook_preserves_damage_after_clear_reposition() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let mut contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/hook-repeated-secondary-v1.json"
    ))
    .unwrap();
    let scenario: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/hook-blocked-recovery-v1.json"
    ))
    .unwrap();
    assert!(
        std::env::var_os("ORPHEUS_HOOK_CASTER_SECTOR").is_none(),
        "this control specifies its own initial sector and a free clear recovery sector"
    );
    contract["scenario_setup_sector"] = scenario["sector"].clone();
    // This is an obstacle negative control, separate from the unchanged
    // free-space pull/damage gate. Its explicit assertions follow below.
    contract["expected"]["minimum_pull_m"] = json!(0.0);
    contract["expected"]["minimum_damage_each_secondary"] = json!(0.0);
    contract["far"]["range_m"] = scenario["clear_recovery_range_m"].clone();
    contract["far"]["minimum_eye_range_m"] = json!(0.0);
    let target = u32::from_str_radix(
        scenario["target"]
            .as_str()
            .unwrap()
            .trim_start_matches("0x"),
        16,
    )
    .unwrap();
    let blocked = trial(&assets, &schemas, &contract, target, "hook-far-secondary");
    save("hook-blocked-recovery.json", &blocked);
    assert!(
        blocked["failures"].as_array().unwrap().is_empty(),
        "{}",
        blocked["failures"]
    );
    assert!(
        blocked["rows"].as_array().unwrap().iter().any(|row| {
            row["target_contact_clip"]["fraction"]
                .as_f64()
                .is_some_and(|fraction| fraction < 1.0)
        }),
        "the control must encounter a real swept map obstruction"
    );
    let before = blocked["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["elapsed"] == 179)
        .unwrap();
    assert!(
        before["aim_geometry_before_input"]["terrain"].is_object(),
        "the first shot must have actual intervening terrain"
    );
    assert!(
        blocked["metrics"][0]["damage"].as_f64().unwrap() < 0.001,
        "the first shot must not deal damage through terrain"
    );
    assert!(
        blocked["metrics"][1]["damage"].as_f64().unwrap() >= 1.0,
        "the same living target must take damage after only the caster finds a clear angle"
    );
    contract["input"]["unhooked_weapon_range_m"] = contract["input"]["hook_range_m"].clone();
    let control = trial(&assets, &schemas, &contract, target, "no-hook");
    save("hook-blocked-no-hook-control.json", &control);
    assert!(
        control["failures"].as_array().unwrap().is_empty(),
        "{}",
        control["failures"]
    );
    assert!(
        control["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .all(|shot| shot["damage"].as_f64().unwrap() >= 1.0),
        "without a pull behind the prop, the same initial caster sector must hit both shots"
    );
}

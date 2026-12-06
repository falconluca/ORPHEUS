//! Real-worker wall climb, finite airborne episodes and received animation evidence.
use super::indicators::native_wire;
use super::*;
use crate::script_wire::Value as V;

fn save_report(name: &str, report: &Json) {
    let directory =
        PathBuf::from(std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").expect("report directory"));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join(name);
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

fn packet(commands: &[Command], schemas: &Schemas) -> Vec<u8> {
    assert!(!commands.is_empty() && commands.len() <= 32);
    let first = commands[0];
    let throttle = |bits: &mut BitWriter, forward: i8| {
        assert!(matches!(forward, 0 | 127));
        bits.bit(true);
        bits.bit(true);
        bits.bit(forward != 0);
        if forward != 0 {
            bits.bits(2, 3).unwrap();
        }
    };
    let mut input = BitWriter::new();
    input.bits(0, 24).unwrap();
    input.bits(commands.len() as u64, 8).unwrap();
    input.bits(u64::from(first.frame), 32).unwrap();
    throttle(&mut input, first.forward);
    input.signed(i64::from(first.yaw as i16), 16).unwrap();
    input.signed(i64::from(first.pitch as i16), 16).unwrap();
    input.bits(u64::from(first.buttons), 24).unwrap();
    input.bits(0, 8).unwrap();
    input.bits(0, 16).unwrap();
    for pair in commands.windows(2) {
        let (old, next) = (pair[0], pair[1]);
        assert_eq!(next.frame, old.frame + 1);
        input.bit(false);
        let pitch = (next.pitch as i16).wrapping_sub(old.pitch as i16);
        let yaw = (next.yaw as i16).wrapping_sub(old.yaw as i16);
        let changed =
            next.forward != old.forward || pitch != 0 || yaw != 0 || next.buttons != old.buttons;
        input.bit(changed);
        if !changed {
            continue;
        }
        if next.forward != old.forward {
            throttle(&mut input, next.forward);
        } else {
            input.bit(false);
        }
        for delta in [pitch, yaw] {
            input.bit(delta != 0);
            if delta != 0 {
                input.bit(false);
                input.bit(false);
                input.signed(i64::from(delta), 16).unwrap();
            }
        }
        input.bit(false);
        input.bit(next.buttons != old.buttons);
        if next.buttons != old.buttons {
            input.bits(u64::from(next.buttons), 24).unwrap();
        }
        input.bit(false);
    }
    let mut output = BitWriter::new();
    write_channel(&mut output, &[], &[]).unwrap();
    output.bit(true);
    output.bits(input.bit_len() as u64, 32).unwrap();
    output.raw_bits(input.as_bytes(), input.bit_len()).unwrap();
    let bytes = output.into_bytes();
    let mut reader = BitReader::new(&bytes);
    read_channel(&mut reader, schemas).unwrap();
    let decoded = crate::commands::read_commands(&mut reader).unwrap();
    assert_eq!(decoded.len(), commands.len());
    for (actual, expected) in decoded.iter().zip(commands) {
        assert_eq!(
            (actual.frame, actual.buttons, actual.forward, actual.right),
            (
                expected.frame,
                expected.buttons,
                expected.forward,
                expected.right
            )
        );
        assert_eq!(
            (actual.yaw as i16, actual.pitch as i16),
            (expected.yaw as i16, expected.pitch as i16)
        );
    }
    bytes
}

fn find_wall(scene: &mut PreparedScene, template: u64, distance: f64) -> ([f64; 3], i32, [f64; 3]) {
    let mut origins = vec![
        scene
            .player_spawn_mover(template, 0)
            .unwrap()
            .pose()
            .position,
    ];
    origins.extend(scene.simulation().bodies().unwrap().map(|bot| bot.position));
    let (_, queries) = scene.bot_simulation();
    origins
        .iter()
        .find_map(|&feet| {
            (0..32).find_map(|index| {
                let yaw = index * 2048;
                let direction = crate::game_hitscan::direction_for_angles(yaw, 0);
                let wall = queries
                    .combat_wall([feet[0], feet[1] + 1., feet[2]], direction, 25.)
                    .ok()??;
                let facing = -(wall.normal[0] * direction[0] + wall.normal[2] * direction[2]);
                if wall.normal[1].abs() > 0.1 || wall.distance < 1. || facing < 0.95 {
                    return None;
                }
                let surface = crate::static_ray::along(feet, direction, wall.distance);
                let near = [
                    surface[0] + wall.normal[0] * distance,
                    feet[1],
                    surface[2] + wall.normal[2] * distance,
                ];
                let floor = queries
                    .combat_wall([near[0], near[1] + 1., near[2]], [0., -1., 0.], 3.)
                    .ok()??;
                if floor.normal[1] < 0.9 {
                    return None;
                }
                let point = [near[0], near[1] + 1. - floor.distance, near[2]];
                let yaw = crate::facing::angles([-wall.normal[0], 0., -wall.normal[2]])?[0];
                let direction = crate::game_hitscan::direction_for_angles(yaw, 0);
                for height in [1., 2., 3., 4., 5., 6., 7.] {
                    let upper = queries
                        .combat_wall(
                            [point[0], point[1] + height, point[2]],
                            direction,
                            distance + 0.05,
                        )
                        .ok()??;
                    if upper.normal[1].abs() >= 0.1
                        || upper.normal[0] * wall.normal[0] + upper.normal[2] * wall.normal[2]
                            < 0.99
                    {
                        return None;
                    }
                }
                Some((point, yaw, wall.normal))
            })
        })
        .expect(
            "native Practice Range must provide a tall wall and a real floor for this exact reach",
        )
}

#[test]
fn climb_batch_preserves_short_release_and_look_away() {
    let schemas = Schemas::from_json("{}").unwrap();
    let commands: Vec<_> = (0..6)
        .map(|index| Command {
            frame: 100 + index,
            yaw: if index >= 3 { i32::from(i16::MIN) } else { 0 },
            buttons: if matches!(index, 0 | 5) {
                crate::commands::JUMP
            } else {
                0
            },
            forward: if index == 0 { 127 } else { 0 },
            ..Default::default()
        })
        .collect();
    packet(&commands, &schemas);
}

fn run(
    assets: &SceneAssets,
    schemas: &Arc<Schemas>,
    contract: &Json,
    geometry: &Json,
    lead: u32,
    burst: u32,
) -> Json {
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = assets.heroes().find_hero("Genji").unwrap();
    let (point, yaw, normal) = find_wall(
        &mut scene,
        hero.body,
        geometry["wall_distance"].as_f64().unwrap(),
    );
    let roots = crate::script_init::player_roots(
        assets.graphs().bodies().get(&hero.body).unwrap(),
        assets.graphs(),
    )
    .unwrap();
    let graph = roots
        .iter()
        .filter_map(|root| assets.graphs().graph(root.graph))
        .find(|graph| {
            graph.nodes.iter().any(|node| node.class == "STU_798B41F4")
                && graph.nodes.iter().any(|node| node.class == "STU_92ED01D0")
        })
        .unwrap();
    let animation_node = graph
        .nodes
        .iter()
        .find(|node| {
            node.class == "STUStatescriptStateAnim"
                && node
                    .fields
                    .pointer("/m_11E0A658/m_animAlias")
                    .and_then(Json::as_str)
                    == Some("0x0C800000000000A0")
        })
        .unwrap();
    let animation = animation_node.state.unwrap();
    let animation_window_ms = animation_node
        .fields
        .pointer("/m_86701C3E/m_value")
        .and_then(Json::as_f64)
        .unwrap()
        * 1000.;
    let budget = graph
        .nodes
        .iter()
        .find(|node| node.class == "STU_798B41F4")
        .unwrap()
        .fields
        .pointer("/m_82B8DE3B/0/m_49138914")
        .unwrap();
    assert!(
        matches!(
            budget["$"].as_str(),
            Some("STUConfigVarInt" | "STUConfigVarFloat")
        ),
        "unsupported nonliteral authored climb limit"
    );
    let duration_ms = budget["m_value"].as_f64().unwrap() * 1000.;
    let budget_frames = (duration_ms * 1000. / f64::from(RETAIL_QUANTA)).ceil() as u32;
    let graph_index = graph.index;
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
    let mut receipts = Vec::new();
    let setup = startup::join_observed(
        &mut state,
        &server,
        &mut client,
        schemas,
        (bot, hero.guid),
        &mut Default::default(),
        |packet, body, _| {
            for record in world_records(schemas, packet)
                .into_iter()
                .filter(|record| record.entity == body.entity)
            {
                if let Some(chunk) = record.script {
                    let mut receipt = native_wire::receipt(record.entity, &chunk);
                    receipt["elapsed"] = json!(0);
                    receipt["source_clock"] = Json::Null;
                    receipts.push(receipt);
                }
            }
        },
    );
    state.rooms.get_mut(&MATCH).unwrap().members[&ticket.conn]
        .peer
        .as_mut()
        .unwrap()
        .observed_receipts = None;
    {
        let scene = &mut state
            .rooms
            .get_mut(&MATCH)
            .unwrap()
            .world
            .as_mut()
            .unwrap()
            .scene;
        let id = scene
            .simulation()
            .player_body_by_owner(player_entity(0))
            .unwrap()
            .id;
        let template = scene.simulation().player_body(id).unwrap().body_template;
        let mover = scene
            .player_spawn_mover_at(template, 0, point, yaw)
            .unwrap();
        scene.simulation_mut().player_body_mut(id).unwrap().mover = mover;
    }
    let end = contract["input"]["end_frame"].as_u64().unwrap() as u32;
    let start = contract["input"]["start_frame"].as_u64().unwrap() as u32;
    let detach = contract["input"]["detach_after_contact"].as_u64().unwrap() as u32;
    let release = contract["input"]["release_frames"].as_u64().unwrap() as u32;
    let away = contract["input"]["look_away_frames"].as_u64().unwrap() as u32;
    let jump = contract["input"]["jump_button"].as_u64().unwrap() as u32;
    let attempts = contract["input"]["post_budget_attempt_frames"]
        .as_u64()
        .unwrap() as u32;
    let landing_release = contract["input"]["landing_release_frames"]
        .as_u64()
        .unwrap() as u32;
    let mut first_contact: Option<u32> = None;
    let mut landed = None;
    let mut cycle_start = None;
    let mut epoch_first_ms: Option<u64> = None;
    let mut previous_contact = false;
    let mut seen_air = false;
    let mut previous_ground = true;
    let mut cycles = 0_u32;
    let mut maximum_y = point[1];
    let mut samples = Vec::new();
    let mut checkpoints = Vec::new();
    let mut inputs = Vec::new();
    let mut pending = Vec::new();
    let mut failures = Vec::new();
    let mut stopped = None;
    for elapsed in 1..=end {
        let frame = setup.tick + elapsed;
        let now = setup.now + Duration::from_micros(u64::from(elapsed) * u64::from(RETAIL_QUANTA));
        let contact_age = first_contact.map(|first| elapsed.saturating_sub(first));
        let releasing = contact_age.is_some_and(|age| (detach..detach + release).contains(&age));
        let looking_away = contact_age
            .is_some_and(|age| (detach + release..detach + release + away).contains(&age));
        let first_done = contact_age.is_some_and(|age| age > budget_frames + attempts);
        let second = landed.is_some_and(|at| elapsed >= at + landing_release);
        let held = elapsed >= start && (!first_done || second) && !releasing;
        let forward = geometry["forward"].as_bool().unwrap() && held && !looking_away;
        let command = Command {
            frame: frame + lead,
            yaw: if looking_away {
                (yaw as i16).wrapping_add(i16::MIN) as i32
            } else {
                yaw
            },
            forward: if forward { 127 } else { 0 },
            buttons: if held { jump } else { 0 },
            ..Default::default()
        };
        pending.push((elapsed, command));
        if burst == 1 || elapsed % burst == 1 || elapsed == end {
            let commands: Vec<_> = pending.iter().map(|(_, command)| *command).collect();
            let payload = packet(&commands, schemas);
            inputs.push(
                json!({"elapsed":elapsed,"commands":pending.iter().map(|(sample,command)|
                json!({"sample_elapsed":sample,"frame":command.frame,"buttons":command.buttons,
                    "yaw":command.yaw,"forward":command.forward})).collect::<Vec<_>>()}),
            );
            client.send(ACK, payload);
            startup::receive_request(&mut state, &server, now);
            pending.clear();
        }
        while state.advance_input(now).unwrap() {}
        let before = state.clock.frame();
        state.tick(&server, now, 0).unwrap();
        let tick = state.clock.frame();
        let scene = &mut state
            .rooms
            .get_mut(&MATCH)
            .unwrap()
            .world
            .as_mut()
            .unwrap()
            .scene;
        let (
            pose,
            alive,
            clock,
            contact,
            mantle,
            animated,
            animation_activation,
            animation_start_ms,
            instance,
            climb_direction,
            mantle_point,
            mantle_orientation,
            diagnostics,
        ) = {
            let actor = scene
                .simulation()
                .player_body_by_owner(player_entity(0))
                .unwrap();
            let snapshot = actor.runtime.as_ref().unwrap().snapshot().unwrap();
            let (&instance, climb) = snapshot
                .instances
                .iter()
                .find(|(_, instance)| instance.graph == graph_index)
                .unwrap();
            let value = |var| {
                snapshot
                    .resolved_bindings
                    .get(&(instance, var))
                    .or_else(|| climb.variables.get(&var))
                    .cloned()
            };
            (
                actor.mover.pose(),
                actor.alive(),
                snapshot.now_ms,
                snapshot.variables.get(&1204) == Some(&V::Bool(true)),
                snapshot.variables.get(&474) == Some(&V::Bool(true)),
                climb
                    .states
                    .get(&animation)
                    .is_some_and(|state| state.active),
                climb.states.get(&animation).map(|state| state.activation),
                climb.states.get(&animation).map(|state| state.start_ms),
                instance,
                value(1207),
                value(1630),
                value(1631),
                snapshot
                    .diagnostics
                    .iter()
                    .map(|value| format!("{value:?}"))
                    .collect::<Vec<_>>(),
            )
        };
        let airborne = pose.flags & crate::mover_posture::IN_AIR != 0;
        let floor = scene
            .bot_simulation()
            .1
            .combat_wall(
                [pose.position[0], pose.position[1] + 0.25, pose.position[2]],
                [0., -1., 0.],
                0.75,
            )
            .unwrap();
        let grounded =
            !airborne && floor.is_some_and(|hit| hit.normal[1] > 0.9 && hit.distance <= 0.5);
        if grounded {
            if seen_air && !previous_ground {
                landed.get_or_insert(elapsed);
            }
            epoch_first_ms = None;
            cycle_start = None;
        } else if airborne {
            seen_air = true;
        }
        if contact {
            first_contact.get_or_insert(elapsed);
            if cycle_start.is_none() {
                cycles += 1;
                cycle_start = Some(elapsed);
            }
            let initial = *epoch_first_ms.get_or_insert(clock);
            if clock.saturating_sub(initial) as f64
                > duration_ms + 2. * f64::from(RETAIL_QUANTA) / 1000.
            {
                failures.push(format!("frame{elapsed}: climb contact refreshed beyond authored limit without a physical landing"));
            }
            if previous_contact && !animated {
                failures.push(format!("frame{elapsed}: consecutive climb contacts have no active authored A0 animation"));
            }
            if !matches!(mantle_point,Some(V::Vector(direction)) if direction.into_iter().all(f64::is_finite))
            {
                failures.push(format!("frame{elapsed}: native mantle point1630 is not a finite vector: {mantle_point:?}"));
            }
            if !matches!(mantle_orientation,Some(V::Float(progress)) if progress.is_finite()) {
                failures.push(format!(
                    "frame{elapsed}: native mantle orientation1631 is not a finite scalar"
                ));
            }
        }
        maximum_y = maximum_y.max(pose.position[1]);
        samples.push(json!({"frame":elapsed,"room_frame":tick,"owner_pose_frame":pose.frame,"now_ms":clock,
            "position":pose.position,"velocity":pose.velocity,"flags":pose.flags,"airborne":airborne,
            "grounded_physical":grounded,"contact":contact,"mantle":mantle,"animated":animated,
            "animation_activation":animation_activation,"animation_counter":animation_activation.map(|value|value&7),
            "animation_start_ms":animation_start_ms,
            "climb_direction1207":format!("{climb_direction:?}"),"mantle_point":format!("{mantle_point:?}"),
            "mantle_orientation":format!("{mantle_orientation:?}"),"jump":held,"looking_away":looking_away,"cycles":cycles,
            "diagnostics":diagnostics}));
        previous_contact = contact;
        previous_ground = grounded;
        if tick / SEND_EVERY != before / SEND_EVERY {
            let received = client.receive();
            assert!(client.window.accept(received.seq));
            let body = state.rooms[&MATCH]
                .world
                .as_ref()
                .unwrap()
                .scene
                .simulation()
                .player_body_by_owner(player_entity(0))
                .unwrap()
                .id
                .entity;
            for record in world_records(schemas, &received)
                .into_iter()
                .filter(|record| record.entity == body)
            {
                if let Some(chunk) = record.script {
                    let mut receipt = native_wire::receipt(record.entity, &chunk);
                    receipt["elapsed"] = json!(elapsed);
                    receipt["source_clock"] = json!(clock);
                    receipts.push(receipt);
                }
            }
            let peer = state.rooms[&MATCH].members[&ticket.conn]
                .peer
                .as_ref()
                .unwrap();
            if let Some((last, acknowledged)) = peer.world.acknowledged_owner_script_chunk() {
                let mut checkpoint =
                    native_wire::sample(elapsed, last, acknowledged, &[graph_index]);
                let payload = acknowledged.state_payload(instance, animation);
                let number = |field: &str| {
                    payload
                        .and_then(|values| values.get(field))
                        .and_then(|value| {
                            if let V::Integer(number) = value {
                                Some(*number)
                            } else {
                                None
                            }
                        })
                };
                checkpoint["animations"] = json!([{"instance":instance,"raw":animation,
                    "active":acknowledged.graph_has_active_state(graph_index,animation),
                    "counter":number("counter"),"time":number("time")}]);
                checkpoints.push(checkpoint);
            }
        }
        if !alive {
            stopped = Some(
                json!({"phase":"source prerequisite","frame":elapsed,"reason":"Genji died naturally"}),
            );
            break;
        }
    }
    if maximum_y - point[1] < contract["expected"]["minimum_rise_m"].as_f64().unwrap() {
        failures.push(format!(
            "climb failed physical rise: {}m",
            maximum_y - point[1]
        ));
    }
    if cycles < contract["expected"]["minimum_cycles"].as_u64().unwrap() as u32 || landed.is_none()
    {
        failures.push(format!(
            "no second climb after physical landing: cycles{cycles}, landed{landed:?}"
        ));
    }
    if stopped.is_some() {
        failures.push(format!("source prerequisite: {stopped:?}"));
    }
    json!({"lead":lead,"burst":burst,"distance_case":geometry["name"],"point":point,"yaw":yaw,
        "normal":normal,"duration_ms":duration_ms,"budget_frames":budget_frames,"graph":graph_index,
        "animation_raw":animation,"animation_window_ms":animation_window_ms,
        "send_every":SEND_EVERY,"quanta":RETAIL_QUANTA,"first_contact":first_contact,"landed":landed,"cycles":cycles,
        "rise":maximum_y-point[1],"inputs":inputs,"samples":samples,"failures":failures,"stopped":stopped,
        "native":{"receipts":receipts,"samples":checkpoints}})
}

#[test]
#[ignore = "requires prepared104319 Genji, native wall collision and production State/UDP"]
fn prepared_genji_climb_worker_keeps_animation_and_airborne_budget() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/genji-climb-worker-v1.json"
    ))
    .unwrap();
    let mut runs = Vec::new();
    let mut failures = Vec::new();
    for geometry in contract["distances"].as_array().unwrap() {
        for schedule in contract["schedules"].as_array().unwrap() {
            let (lead, burst) = (
                schedule[0].as_u64().unwrap() as u32,
                schedule[1].as_u64().unwrap() as u32,
            );
            let name = format!(
                "{}-lead{lead}-burst{burst}",
                geometry["name"].as_str().unwrap()
            );
            if std::env::var("ORPHEUS_GENJI_CLIMB_CASE").is_ok_and(|selected| selected != name) {
                continue;
            }
            let report = run(&assets, &schemas, &contract, geometry, lead, burst);
            failures.extend(
                report["failures"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|failure| format!("{name}: {failure}")),
            );
            eprintln!(
                "GENJI_CLIMB {name}: rise{}m cycles{} failures{}",
                report["rise"],
                report["cycles"],
                report["failures"].as_array().unwrap().len()
            );
            save_report(&format!("genji-climb-{name}.json"), &report);
            runs.push(report);
        }
    }
    assert!(!runs.is_empty(), "unknown Genji climb case selector");
    save_report(
        "genji-climb-worker.json",
        &json!({"build":104319,"runs":runs,"failures":failures,
        "acceptance":"headless input/physics/native animation evidence; original-client image remains separate"}),
    );
    assert!(
        failures.is_empty(),
        "Genji worker climb failures: {}",
        failures.join("; ")
    );
}

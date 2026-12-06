//! Hook must pull an authored stationary NPC through the production room worker.
use super::*;

type Vec3 = [f64; 3];

// The harness's constant-field batch helper cannot represent a press and release
// between datagrams. Preserve every sampled command using the retail delta layout.
fn sampled_batch(commands: &[Command], schemas: &Schemas) -> (Vec<u8>, Vec<Command>) {
    assert!(!commands.is_empty() && commands.len() <= usize::from(crate::commands::MAX_COMMANDS));
    let first = commands[0];
    assert!(commands.iter().all(|command| command.forward == 0 && command.right == 0
        && command.action == 0 && command.extra == 0 && command.click.is_none()
        && command.buttons < SUBFRAME));
    let mut input = BitWriter::new();
    input.bits(0, 24).unwrap();
    input.bits(commands.len() as u64, 8).unwrap();
    input.bits(u64::from(first.frame), 32).unwrap();
    input.bit(false);
    input.signed(i64::from(first.yaw as i16), 16).unwrap();
    input.signed(i64::from(first.pitch as i16), 16).unwrap();
    input.bits(u64::from(first.buttons), 24).unwrap();
    input.bits(0, 8).unwrap();
    input.bits(0, 16).unwrap();
    for pair in commands.windows(2) {
        let (previous, next) = (pair[0], pair[1]);
        assert_eq!(next.frame, previous.frame.wrapping_add(1));
        input.bit(false);
        let pitch = (next.pitch as i16).wrapping_sub(previous.pitch as i16);
        let yaw = (next.yaw as i16).wrapping_sub(previous.yaw as i16);
        let changed = pitch != 0 || yaw != 0 || next.buttons != previous.buttons;
        input.bit(changed);
        if !changed { continue }
        input.bit(false); // Throttles unchanged.
        for delta in [pitch, yaw] {
            input.bit(delta != 0);
            if delta != 0 {
                input.bit(false); input.bit(false); // Signed 16-bit delta.
                input.signed(i64::from(delta), 16).unwrap();
            }
        }
        input.bit(false); // Extra unchanged.
        input.bit(next.buttons != previous.buttons);
        if next.buttons != previous.buttons {input.bits(u64::from(next.buttons), 24).unwrap();}
        input.bit(false); // Action unchanged; no subframe click.
    }
    let mut payload = BitWriter::new();
    write_channel(&mut payload, &[], &[]).unwrap();
    payload.bit(true);
    payload.bits(input.bit_len() as u64, 32).unwrap();
    payload.raw_bits(input.as_bytes(), input.bit_len()).unwrap();
    let payload = payload.into_bytes();
    let mut reader = BitReader::new(&payload);
    read_channel(&mut reader, schemas).unwrap();
    let decoded = crate::commands::read_commands(&mut reader).unwrap();
    assert_eq!(decoded.len(), commands.len());
    for (actual, expected) in decoded.iter().zip(commands) {
        assert_eq!((actual.frame, actual.buttons, actual.forward, actual.right,
            actual.action, actual.extra, actual.click),
            (expected.frame, expected.buttons, expected.forward, expected.right,
            expected.action, expected.extra, expected.click));
        assert_eq!((actual.yaw as i16, actual.pitch as i16),
            (expected.yaw as i16, expected.pitch as i16));
    }
    (payload, decoded)
}

fn witnessed_hook_commands(batches: &[Json], first: u64, mask: u32) -> Vec<u32> {
    batches.iter().flat_map(|batch|batch["commands"].as_array().unwrap())
        .filter(|command|command["sample_elapsed"].as_u64()
            .is_some_and(|elapsed|(first..=first+3).contains(&elapsed))
            && command["buttons"].as_u64().unwrap() & u64::from(mask) != 0)
        .map(|command|command["frame"].as_u64().unwrap() as u32).collect()
}

#[test]
fn sampled_batches_preserve_hook_between_datagrams() {
    let schemas = Schemas::from_json("{}").unwrap();
    for burst in [1,2,6] {
        let mut pending = Vec::new();
        let mut batches = Vec::new();
        for elapsed in 1_u32..=901 {
            let buttons = if [85,885].iter().any(|&first|(first..=first+3).contains(&elapsed)) {8} else {0};
            let yaw = if elapsed % 2 == 0 {32760} else {-32760};
            pending.push((elapsed,Command {frame:1000+elapsed+16,yaw,pitch:elapsed as i32,
                buttons,..Default::default()}));
            if burst == 1 || elapsed % burst == 1 || elapsed == 901 {
                let commands:Vec<_> = pending.iter().map(|(_,command)|*command).collect();
                let (_,decoded) = sampled_batch(&commands,&schemas);
                batches.push(json!({"commands":decoded.iter().zip(&pending).map(|(command,(sample_elapsed,_))|
                    json!({"sample_elapsed":sample_elapsed,"frame":command.frame,
                        "buttons":command.buttons})).collect::<Vec<_>>()}));
                pending.clear();
            }
        }
        for first in [85,885] {
            assert_eq!(witnessed_hook_commands(&batches,first,8).len(),4,
                "burst{burst} must carry every sampled Hook command at{first}");
        }
    }
}

#[test]
fn hook_input_witness_rejects_press_dropped_by_constant_batches() {
    let schemas = Schemas::from_json("{}").unwrap();
    let mut batches = Vec::new();
    for elapsed in [883_u32,889] {
        // The old generator sampled only on datagram times. Both are outside885..888.
        let payload = command_batch_with_pitch(1000+elapsed-5,6,0,0,0,false);
        let mut reader = BitReader::new(&payload);
        read_channel(&mut reader,&schemas).unwrap();
        let decoded = crate::commands::read_commands(&mut reader).unwrap();
        batches.push(json!({"commands":decoded.iter().map(|command|
            json!({"sample_elapsed":command.frame-1000,"frame":command.frame,
                "buttons":command.buttons})).collect::<Vec<_>>()}));
    }
    assert!(witnessed_hook_commands(&batches,885,8).is_empty(),
        "missing input must fail the Hook prerequisite rather than implicate physics");
}

fn distance(a: Vec3, b: Vec3) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
}

fn save(name: &str, value: &Json) {
    let Some(dir) = std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR") else { return };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let temporary = path.with_extension("json.tmp");
    {
        let mut file = File::create(&temporary).unwrap();
        file.write_all(&serde_json::to_vec_pretty(value).unwrap()).unwrap();
        file.sync_all().unwrap();
    }
    std::fs::rename(&temporary, &path).unwrap();
    std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap().sync_all().unwrap();
}

fn npc_layout(scene: &PreparedScene) -> Json {
    json!(scene.simulation().bodies().unwrap().map(|bot| json!({
        "entity":bot.entity,"body":bot.spawn.body,"team":bot.spawn.team,
        "position":bot.position,"yaw":bot.yaw,"route":format!("{:?}",bot.spawn.route),
        "placement_graphs":bot.spawn.placement_graphs,"dead":bot.dead
    })).collect::<Vec<_>>())
}

fn nearby_caster(scene: &mut PreparedScene, hero: u64, target: u32, range: f64)
    -> Option<(crate::mover::Mover, [i32; 2], Json)>
{
    let (at,shape,template) = {
        let (room,queries)=scene.bot_simulation();
        let bot=room.bodies().ok()?.find(|bot|bot.entity==target&&!bot.dead)?;
        (bot.position,queries.target(bot),room.player_body_by_owner(player_entity(0))?.body_template)
    };
    let exact_sector = std::env::var("ORPHEUS_HOOK_CASTER_SECTOR").ok()
        .map(|value|value.parse::<u32>().expect("caster sector must be an integer in 0..64"));
    assert!(exact_sector.is_none_or(|sector|sector < 64));
    let sectors: Vec<u32> = exact_sector.map_or_else(||(0..64).collect(),|sector|vec![sector]);
    for sector in sectors {
        let heading = i32::from((sector * 1024) as i16);
        let forward = crate::game_hitscan::direction_for_angles(heading, 0);
        let probe = [at[0] + forward[0] * range, at[1] + 3., at[2] + forward[2] * range];
        let Some(floor) = scene.bot_simulation().1.combat_wall(probe, [0., -1., 0.], 6.).unwrap() else { continue };
        let ground = probe[1] - floor.distance;
        if floor.normal[1] < 0.9 { continue }
        let position = [probe[0], ground, probe[2]];
        let yaw = crate::facing::angles([at[0] - position[0], 0., at[2] - position[2]])?[0];
        let Ok(mover) = scene.player_spawn_mover_at(template, 0, position, yaw) else { continue };
        let Some(eye) = crate::game_combat::script_eye_position(hero, &mover) else { continue };
        let center = [at[0], at[1] + shape.height * 0.5, at[2]];
        let length = distance(center, eye);
        let direction = std::array::from_fn(|i|(center[i] - eye[i]) / length);
        if scene.bot_simulation().1.combat_wall(eye, direction, length).unwrap().is_some() { continue }
        let aim = crate::facing::angles(std::array::from_fn(|i|center[i] - eye[i]))?;
        return Some((mover, aim, json!({"target":target,"target_position":at,
            "target_height":shape.height,"target_radius":shape.radius,
            "caster_position":position,"caster_eye":eye,"aim":aim,
            "measured_eye_range":length,"requested_planar_range":range,"sector":sector,
            "requested_exact_sector":exact_sector})));
    }
    None
}

fn script(snapshot: &crate::script_init::Snapshot, graph: u32) -> Json {
    json!({"now_ms":snapshot.now_ms,"revision":snapshot.revision,
        "frame_actions":snapshot.frame_actions.iter().take(16).map(|a|format!("{a:?}")).collect::<Vec<_>>(),
        "instances":snapshot.instances.iter().filter(|(_,instance)|instance.graph == graph)
        .map(|(&id,instance)|json!({"id":id,"graph":instance.graph,
            "active":instance.states.iter().filter(|(_,state)|state.active)
                .map(|(&raw,state)|json!({"raw":raw,"kind":format!("{:?}",state.kind)})).collect::<Vec<_>>(),
            "variables":instance.variables.iter().filter(|(var,_)|
                [27,40,41,375,431,434,2413,9424,9482,9483,10532,10533,10535].contains(var))
                .map(|(var,value)|(*var,format!("{value:?}"))).collect::<Vec<_>>(),
            "resolved":snapshot.resolved_bindings.iter().filter(|((owner,var),_)|*owner == id && [27,40,41,375,431,434,2413,9424,9482,9483,10532,10533,10535].contains(var))
                .map(|((_,var),value)|(*var,format!("{value:?}"))).collect::<Vec<_>>()
        })).collect::<Vec<_>>(),
        "diagnostics":snapshot.diagnostics.iter().map(|d|format!("{d:?}")).collect::<Vec<_>>(),
        "timers":format!("{:?}",snapshot.pending_timers)})
}

fn trial(assets: &SceneAssets, schemas: &Arc<Schemas>, contract: &Json,
    range: f64, lead: u32, burst: u8, cast: bool, target: u32) -> Json
{
    let scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = assets.heroes().find_hero("Roadhog").unwrap().guid;
    let initial_target = target;
    let (target_spawn,target_slot) = {
        let bot=scene.simulation().bodies().unwrap()
            .find(|bot|bot.entity == initial_target && bot.spawn.team == 1 && !bot.dead)
            .expect("configured natural hostile NPC must exist in prepared104319");
        (Arc::clone(&bot.spawn),bot.slot)
    };
    let mut target = initial_target;
    let original_layout = npc_layout(&scene);
    let mut state = State::new(Arc::clone(schemas), PatrolScript::load().unwrap());
    let ticket = state.open_match(MATCH, GameMap::practice_range(), player(),
        Some(WorldStart::new(scene,PlayerCard::default())),Duration::ZERO).unwrap().remove(0);
    let server = UdpSocket::bind(local()).unwrap();
    let mut client = Client::new(server.local_addr().unwrap(), &ticket);
    let setup = startup::join_observed(&mut state,&server,&mut client,schemas,
        (target,hero),&mut Default::default(),|_,_,_|{});
    state.rooms.get_mut(&MATCH).unwrap().members[&ticket.conn]
        .peer.as_mut().unwrap().observed_receipts = None;
    let casts: Vec<u32> = contract["cast_frames"].as_array().unwrap().iter()
        .map(|v|v.as_u64().unwrap() as u32).collect();
    let setup_lead = contract["setup_lead_frames"].as_u64().unwrap() as u32;
    let window = contract["pull_window_frames"].as_u64().unwrap() as u32;
    let end = contract["end_frame"].as_u64().unwrap() as u32;
    let mask = contract["hook_button"].as_u64().unwrap() as u32;
    let mut aim = [-16384,0];
    let mut positions = Vec::new();
    let mut samples = Vec::new();
    let mut received = Vec::new();
    let mut setups = Vec::new();
    let mut stopped = None;
    let mut input_batches = Vec::new();
    let mut pending_commands = Vec::new();
    let mut input_acks = Vec::new();
    let mut target_lifecycle = Vec::new();
    let mut last_lifecycle = None;
    let mut target_selections = Vec::new();
    for elapsed in 1..=end {
        let now = setup.now + Duration::from_micros(u64::from(elapsed)*u64::from(RETAIL_QUANTA));
        let frame = setup.tick + elapsed;
        if casts.iter().any(|&at|elapsed == at - setup_lead) {
            let scene = &mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
            let before = npc_layout(scene);
            let previous_target = target;
            let sim = scene.simulation();
            let healths = sim.body_healths().unwrap();
            let frozen = sim.spatial_frame();
            let mut candidates:Vec<_> = sim.bodies().unwrap()
                .filter(|bot|Arc::ptr_eq(&bot.spawn,&target_spawn) && !bot.dead
                    && healths.get(&bot.entity).is_some_and(|health|*health > 0.)
                    && frozen.as_ref().and_then(|frame|frame.body_generation(bot.entity)).is_some())
                .map(|bot|bot.entity).collect();
            candidates.sort_by_key(|wire|(*wire != previous_target,*wire));
            let selected=candidates.first().copied();
            target_selections.push(json!({"elapsed":elapsed,"original_target":initial_target,
                "previous_target":previous_target,"selected_target":selected,"original_slot":target_slot,
                "same_spawn_arc_candidates":candidates,
                "selected_generation":selected.and_then(|wire|frozen.as_ref().and_then(|frame|frame.body_generation(wire))),
                "selected_health":selected.and_then(|wire|healths.get(&wire).copied()),
                "selected_slot":selected.and_then(|wire|sim.bodies().unwrap().find(|bot|bot.entity == wire).and_then(|bot|bot.slot)),
                "previous_death":sim.observed_bot_death(previous_target).unwrap().map(|(death,due)|
                    json!({"frame":death.frame,"time":death.time,"respawn_due_us":u64::try_from(due.as_micros()).unwrap()}))}));
            let Some(selected)=selected else {
                stopped=Some(json!({"phase":"target lifecycle prerequisite","elapsed":elapsed,
                    "original_target":initial_target,"previous_target":previous_target,
                    "error":"no living admitted replacement of the exact original spawn Arc",
                    "npc_layout":before}));
                break;
            };
            target=selected;
            let Some((mover,direction,evidence)) = nearby_caster(scene,hero,target,range) else {
                stopped = Some(json!({"phase":"caster setup","elapsed":elapsed,
                    "error":"no grounded eye-to-natural-target clear position","npc_layout":before}));
                break;
            };
            aim = direction;
            scene.simulation_mut().player_body_by_owner_mut(player_entity(0)).unwrap().mover = mover;
            let after = npc_layout(scene);
            assert_eq!(before,after,"caster setup cannot mutate a natural NPC");
            setups.push(json!({"elapsed":elapsed,"evidence":evidence,"npc_layout":after}));
        }
        if elapsed == contract["retreat_frame"].as_u64().unwrap() as u32 {
            let scene = &mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
            let (position,yaw) = scene.map().spawn_point(0,0).unwrap();
            let template = scene.simulation().player_body_by_owner(player_entity(0)).unwrap().body_template;
            let yaw = yaw.round_ties_even() as i32;
            let mover = scene.player_spawn_mover_at(template,0,position,yaw).unwrap();
            scene.simulation_mut().player_body_by_owner_mut(player_entity(0)).unwrap().mover = mover;
            aim = [yaw,0];
        }
        let pressing = cast && casts.iter().any(|&at|(at..=at+3).contains(&elapsed));
        let weapon = contract["weapon_frames"].as_array().unwrap();
        let buttons = if pressing {mask} else if cast &&
            (weapon[0].as_u64().unwrap()..=weapon[1].as_u64().unwrap()).contains(&u64::from(elapsed)) {1} else {0};
        pending_commands.push((elapsed, Command {frame:frame + lead,
            yaw:aim[0],pitch:aim[1],buttons,..Default::default()}));
        if burst == 1 || elapsed % u32::from(burst) == 1 || elapsed == end {
            let commands: Vec<_> = pending_commands.iter().map(|(_,command)|*command).collect();
            let (payload,decoded) = sampled_batch(&commands,schemas);
            input_batches.push(json!({"elapsed":elapsed,"receipt_room_frame":state.clock.frame(),
                "first_command":decoded.first().unwrap().frame,"last_command":decoded.last().unwrap().frame,
                "commands":decoded.iter().zip(&pending_commands).map(|(command,(sample_elapsed,_))|
                    json!({"sample_elapsed":sample_elapsed,"frame":command.frame,
                        "buttons":command.buttons,"yaw":command.yaw,"pitch":command.pitch,
                        "forward":command.forward,"right":command.right})).collect::<Vec<_>>()}));
            client.send(ACK,payload);
            startup::receive_request(&mut state,&server,now);
            pending_commands.clear();
        }
        while state.advance_input(now).unwrap() {}
        let previous = state.clock.frame();
        state.tick(&server,now,0).unwrap();
        let tick = state.clock.frame();
        let sim = state.rooms[&MATCH].world.as_ref().unwrap().scene.simulation();
        let source = sim.player_body_by_owner(player_entity(0)).unwrap();
        let target_body = sim.bodies().unwrap().find(|body|body.entity == target);
        let healths = sim.body_healths().unwrap();
        let target_health = healths.get(&target).copied();
        let target_family:Vec<_> = sim.bodies().unwrap()
            .filter(|bot|Arc::ptr_eq(&bot.spawn,&target_spawn))
            .map(|bot|(bot.entity,bot.dead,sim.spatial_frame().as_ref()
                .and_then(|frame|frame.body_generation(bot.entity))))
            .collect();
        if last_lifecycle.as_ref() != Some(&target_family) {
            let family:Vec<_> = sim.bodies().unwrap()
                .filter(|bot|Arc::ptr_eq(&bot.spawn,&target_spawn))
                .map(|bot|json!({"wire":bot.entity,"slot":bot.slot,"dead":bot.dead,
                    "health":healths.get(&bot.entity),"position":bot.position,
                    "generation":sim.spatial_frame().as_ref().and_then(|frame|frame.body_generation(bot.entity)),
                    "death":sim.observed_bot_death(bot.entity).unwrap().map(|(death,due)|json!({
                        "frame":death.frame,"time":death.time,"respawn_due_us":u64::try_from(due.as_micros()).unwrap()}))}))
                .collect();
            target_lifecycle.push(json!({"elapsed":elapsed,"room_frame":tick,"same_original_spawn_arc":family}));
            last_lifecycle=Some(target_family);
        }
        let source_pose = source.mover.pose();
        let snapshot = source.runtime.as_ref().and_then(|runtime|runtime.snapshot());
        let frame_facts = sim.spatial_frame();
        let row = json!({"elapsed":elapsed,"command_frame":frame + lead,"room_frame":tick,
            "source_entity":source.id.entity,"source_generation":source.id.generation,
            "source_position":source_pose.position,"source_velocity":source_pose.velocity,
            "source_pose_frame":source_pose.frame,"source_snapshot_ms":snapshot.map(|s|s.now_ms),"source_alive":source.alive(),
            "source_health":source.vitals().map(|v|v.total()),"source_runtime":snapshot.is_some(),
            "target":target,"target_position":target_body.map(|b|b.position),
            "target_velocity":target_body.map(|b|b.movement(tick).velocity),
            "target_dead":target_body.map(|b|b.dead),"target_health":target_health,
            "target_generation":frame_facts.as_ref().and_then(|f|f.body_generation(target)),
            "target_filter_flags":frame_facts.as_ref().and_then(|f|f.actor_filter_flags(target))});
        positions.push(row.clone());
        if elapsed % SEND_EVERY == 0 || casts.iter().any(|&at|elapsed == at-1 || elapsed == at || elapsed == at+window) {
            let recipient = sim.enemy_projections().unwrap().find(|p|p.snapshot.entity == target)
                .map(|p|script(p.snapshot,0x1c9));
            samples.push(json!({"facts":row,"source":snapshot.map(|s|script(s,0x1c8)),"recipient":recipient}));
        }
        if snapshot.is_none() || !source.alive() {
            stopped = Some(json!({"elapsed":elapsed,"phase":"source execution",
                "facts":row,"error":"owner runtime missing or player died"}));
        }
        if tick/SEND_EVERY != previous/SEND_EVERY {
            let packet = client.receive();
            assert!(client.window.accept(packet.seq));
            input_acks.push(json!({"elapsed":elapsed,"command_ack":input_ack(schemas,&packet)}));
            for record in world_records(schemas,&packet).into_iter().filter(|r|r.entity == target) {
                if let Some(pose) = record.movement_pose.or(record.create_movement) {
                    received.push(json!({"elapsed":elapsed,"entity":record.entity,
                        "packet_frame":record.packet_frame,"movement_frame":record.movement_frame.or(record.create_movement_frame),
                        "position":pose.position,"velocity":pose.velocity,"parent":pose.parent,
                        "total_health":record.total_health}));
                }
            }
        }
        if stopped.is_some() {break;}
    }
    json!({"distance":range,"lead":lead,"burst":burst,"cast":cast,"target":target,
        "initial_target":initial_target,"original_slot":target_slot,
        "target_selections":target_selections,"target_lifecycle":target_lifecycle,
        "original_npc_layout":original_layout,"setups":setups,"positions":positions,
        "samples":samples,"input_batches":input_batches,"input_acks":input_acks,
        "received":received,"stopped":stopped})
}

#[test]
#[ignore="requires prepared104319 natural Practice Range NPCs and production room ingress"]
fn prepared_natural_stationary_hook_runs_through_room_worker() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/hook-natural-worker-v1.json")).unwrap();
    let mut reports = Vec::new();
    let mut errors = Vec::new();
    let parse_target = |text:&str|u32::from_str_radix(text.trim_start_matches("0x"),16).unwrap();
    let primary = parse_target(contract["primary_target"].as_str().unwrap());
    let selected_target = std::env::var("ORPHEUS_HOOK_NATURAL_TARGET").ok().map(|s|parse_target(&s));
    for target in contract["stationary_targets"].as_array().unwrap().iter()
        .map(|value|parse_target(value.as_str().unwrap())) {
      if selected_target.is_some_and(|selected|selected != target) {continue;}
      for range in contract["ranges"].as_array().unwrap() {
        for schedule in contract["schedules"].as_array().unwrap() {
            let at = range["distance"].as_f64().unwrap();
            let lead = schedule["lead"].as_u64().unwrap() as u32;
            let burst = schedule["burst"].as_u64().unwrap() as u8;
            if target != primary && selected_target.is_none() && (at != 8. || lead != 0 || burst != 1) {continue;}
            let name = format!("range{}-lead{lead}-burst{burst}",at as u32);
            if std::env::var("ORPHEUS_HOOK_NATURAL_CASE").is_ok_and(|selected|selected != name) {continue;}
            let control = trial(&assets,&schemas,&contract,at,lead,burst,false,target);
            let cast = trial(&assets,&schemas,&contract,at,lead,burst,true,target);
            let report = json!({"case":name,"target":target,"control":control,"cast":cast});
            save(&format!("hook-natural-{target:08x}-{name}.json"),&report);
            for side in ["control","cast"] {
                if !report[side]["stopped"].is_null() {
                    errors.push(format!("{name}/{side}: {}",report[side]["stopped"]));
                }
            }
            for expected_frame in contract["cast_frames"].as_array().unwrap() {
                let first = expected_frame.as_u64().unwrap();
                let last = first + contract["pull_window_frames"].as_u64().unwrap();
                let commands = witnessed_hook_commands(report["cast"]["input_batches"].as_array().unwrap(),
                    first,contract["hook_button"].as_u64().unwrap() as u32);
                let acked = commands.first().is_some_and(|&command|
                    report["cast"]["input_acks"].as_array().unwrap().iter().any(|ack|
                        ack["elapsed"].as_u64().is_some_and(|elapsed|(first..=last).contains(&elapsed))
                        && ack["command_ack"].as_u64().is_some_and(|frame|frame >= u64::from(command))));
                if commands.is_empty() || !acked {
                    errors.push(format!("{name}: frame{first} input prerequisite missing decoded/acknowledged Hook command: {commands:?}"));
                }
                if !witnessed_hook_commands(report["control"]["input_batches"].as_array().unwrap(),
                    first,contract["hook_button"].as_u64().unwrap() as u32).is_empty() {
                    errors.push(format!("{name}: frame{first} neutral control contains Hook input"));
                }
                let mut metrics = Vec::new();
                for side in ["control","cast"] {
                    let rows = report[side]["positions"].as_array().unwrap();
                    let Some(before) = rows.iter().find(|r|r["elapsed"].as_u64() == Some(first-1)) else {
                        errors.push(format!("{name}/{side}: missing pre-cast frame{first}"));continue;
                    };
                    if before["target_dead"] != false || before["target_health"].as_f64().is_none_or(|health|health <= 0.)
                        || before["target_generation"].is_null() {
                        errors.push(format!("{name}/{side}: frame{first} requires a living admitted original-spawn target: {before}"));
                        continue;
                    }
                    let point = |key:&str|serde_json::from_value::<Vec3>(before[key].clone()).ok();
                    let Some(target_before) = point("target_position") else {
                        errors.push(format!("{name}/{side}: target absent before frame{first}"));continue;
                    };
                    let source_before = point("source_position").unwrap();
                    let health = before["target_health"].as_f64().unwrap();
                    let initial_gap = distance(target_before,source_before);
                    let mut closest_gap = initial_gap;
                    let mut travelled = 0.0_f64;
                    let mut caster_travel = 0.0_f64;
                    let mut minimum_health = health;
                    for row in rows.iter().filter(|r|r["elapsed"].as_u64().is_some_and(|f|(first..=last).contains(&f))) {
                        if let Ok(point) = serde_json::from_value::<Vec3>(row["target_position"].clone()) {
                            travelled = travelled.max(distance(point,target_before));
                            let source:Vec3=serde_json::from_value(row["source_position"].clone()).unwrap();
                            closest_gap=closest_gap.min(distance(point,source));
                        }
                        let point:Vec3 = serde_json::from_value(row["source_position"].clone()).unwrap();
                        caster_travel = caster_travel.max(distance(point,source_before));
                        if let Some(hp) = row["target_health"].as_f64() {minimum_health = minimum_health.min(hp);}
                    }
                    let wire = report[side]["received"].as_array().unwrap().iter()
                        .filter(|r|r["elapsed"].as_u64().is_some_and(|f|(first..=last).contains(&f)))
                        .map(|r|distance(serde_json::from_value(r["position"].clone()).unwrap(),target_before))
                        .fold(0.0_f64,f64::max);
                    let wire_gap=report[side]["received"].as_array().unwrap().iter()
                        .filter(|r|r["elapsed"].as_u64().is_some_and(|f|(first..=last).contains(&f)))
                        .map(|r|distance(serde_json::from_value(r["position"].clone()).unwrap(),source_before))
                        .fold(initial_gap,f64::min);
                    metrics.push((travelled,wire,caster_travel,health-minimum_health,
                        initial_gap-closest_gap,initial_gap-wire_gap));
                }
                if metrics.len() != 2 {continue;}
                let (neutral,_,_,_,neutral_pull,_) = metrics[0];
                let (movement,wire,caster_movement,damage,pull,wire_pull) = metrics[1];
                let min_pull = range["minimum_pull"].as_f64().unwrap();
                if neutral > contract["expected"]["maximum_neutral_target_displacement"].as_f64().unwrap() {
                    errors.push(format!("{name}: frame{first} natural neutral actor moved{neutral}m"));
                }
                if damage < contract["expected"]["minimum_contact_damage"].as_f64().unwrap()
                    || movement < min_pull || movement-neutral < min_pull || pull-neutral_pull < min_pull
                    || wire_pull + contract["expected"]["wire_quantization_margin"].as_f64().unwrap() < min_pull
                    || wire + contract["expected"]["wire_quantization_margin"].as_f64().unwrap() < min_pull
                    || caster_movement > contract["expected"]["maximum_caster_displacement"].as_f64().unwrap() {
                    errors.push(format!("{name}: frame{first} damage{damage}, target{movement}m, pull{pull}m, neutral{neutral}m, wire{wire}m/wire_pull{wire_pull}m, caster{caster_movement}m"));
                }
                eprintln!("HOOK_NATURAL {name} frame{first}: damage{damage}, target{movement}m, pull{pull}m, neutral{neutral}m, wire{wire}m/wire_pull{wire_pull}m, caster{caster_movement}m");
            }
            reports.push(report);
            save("hook-natural-worker-summary.json",&json!({"build":104319,"reports":reports,"errors":errors,
                "scope":"normal State/UDP scheduling; original NPC positions/routes/yaws; no forced recipient"}));
        }
    }
    }
    assert!(!reports.is_empty(),"unknown natural Hook case/target filter");
    if std::env::var_os("ORPHEUS_HOOK_NATURAL_CASE").is_none() && selected_target.is_none() {
        assert_eq!(reports.len(),13,"nine primary-target schedules plus four other stationary NPCs");
    }
    assert!(errors.is_empty(),"natural stationary Hook failures: {}",errors.join("\n"));
}

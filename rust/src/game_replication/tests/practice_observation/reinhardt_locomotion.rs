//! Delivered locomotion inputs and clocks; native stride rendering remains separate.
use super::*;
use crate::game_clock::TICK_PERIOD;
use crate::game_service::tests::harness::{ReceivedMovement, world_records};
use crate::script_snapshot_wire::entity_test_reader::{OwnerEntityInputs, remote_entity_variables};
use crate::script_wire::{Value as V, Variables};

// The common transmit() helper supplies no observer movements. This gate must
// collect the exact production movement list before serializing both views.
fn transmit_locomotion(
    world: &mut WorldDelivery,
    scene: &mut PreparedScene,
    egress: &mut GameEgress<Arc<Record>>,
    tick: u32,
    sequence: u32,
) -> (Vec<u8>, SentFrame) {
    let movements = world.movement(scene, tick).unwrap();
    let mut bytes = Vec::new();
    let sent = world
        .send_frame(
            tick,
            movements,
            false,
            Some(scene.simulation_mut()),
            egress,
            |payload| {
                bytes = payload;
                Ok::<_, ()>(sequence)
            },
        )
        .unwrap();
    (bytes, sent)
}

#[derive(Clone, Copy, Debug)]
struct ReceivedPose {
    packet: u32,
    frame: u32,
    command: u32,
    sampled_at: u32,
    pose: ReceivedMovement,
}
#[derive(Default)]
struct LocomotionInputs {
    owner: OwnerEntityInputs,
    observer: Variables,
    observer_last: u32,
    moves: Vec<ReceivedPose>,
    saw_slow: bool,
    saw_release: bool,
}
impl LocomotionInputs {
    fn receive(
        &mut self,
        schemas: &crate::jam_codec::Schemas,
        graphs: &GraphStore,
        payload: Vec<u8>,
        peer: usize,
        owner: u32,
        command: Option<(u32, u32)>,
        actual: Option<crate::world::Movement>,
        stack_raw: u16,
        released: bool,
    ) {
        for rec in world_records(
            schemas,
            &crate::game_link::Packet {
                payload,
                ..Default::default()
            },
        ) {
            if rec.entity == owner || rec.entity & !0xff != owner {
                continue;
            }
            if let Some(chunk) = rec.script {
                if peer == 0 {
                    self.owner
                        .apply(chunk.bits(), chunk.first, chunk.span, |g| {
                            graphs.graph(g).map(|g| g.header.states_bits)
                        });
                    // Owner globals preserve a binding to the authored stack;
                    // the scalar is resolved by that native state, not in this reader.
                    let bound = self
                        .owner
                        .bindings
                        .get(&23184)
                        .is_some_and(|links| links.iter().any(|link| link.state == stack_raw));
                    self.saw_slow |= bound;
                    self.saw_release |= released && self.saw_slow && !bound;
                } else if chunk.first + chunk.span > self.observer_last {
                    let vars = remote_entity_variables(chunk.bits(), chunk.first == 0);
                    if chunk.first == 0 {
                        self.observer.clear();
                    }
                    self.observer.extend(vars);
                    self.observer_last = chunk.first + chunk.span;
                    let slow = self.observer.get(&23184).map_or(0., |v| match v {
                        V::Float(v) => *v,
                        V::Integer(v) => *v as f64,
                        V::Null => 0.,
                        other => panic!("unexpected received slow scalar {other:?}"),
                    });
                    self.saw_slow |= (slow - 0.3).abs() < 1e-6;
                    self.saw_release |= released && self.saw_slow && slow.abs() < 1e-6;
                }
            }
            let Some(pose) = rec.movement_pose else {
                continue;
            };
            let frame = rec.movement_frame.unwrap();
            let Some((command, sampled_at)) = (if peer == 0 {
                Some((frame, frame))
            } else {
                command
            }) else {
                continue;
            };
            if peer == 1 {
                assert_eq!(
                    frame, rec.packet_frame,
                    "observer uses the received room clock"
                );
            }
            assert_eq!(pose.speed_scale, 1., "slot12 is not shield slot0");
            if let Some(actual) = actual.filter(|_| peer == 1) {
                assert_eq!(
                    pose.position, actual.position,
                    "observer must receive the authoritative position"
                );
                assert_eq!(
                    pose.velocity, actual.velocity,
                    "observer velocity must not be scaled a second time"
                );
            }
            self.moves.push(ReceivedPose {
                packet: rec.packet_frame,
                frame,
                command,
                sampled_at,
                pose,
            });
        }
    }
}

#[test]
#[ignore = "requires 104319 Reinhardt and the prepared Practice Range; decoded inputs only, stride render remains manual"]
fn prepared_reinhardt_locomotion_received_inputs_keep_command_and_room_clocks() {
    let fixture: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/reinhardt-locomotion-coherence-v1.json"
    ))
    .unwrap();
    let root = std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = crate::jam_codec::Schemas::load(root.join("data/game_schemas_174.json")).unwrap();
    let graphs = GraphStore::load(root.join("data/game_graphs_174.json.gz")).unwrap();
    let stack = graphs.graph(0x95).unwrap().node(133).unwrap();
    assert_eq!(stack.class, "STUStatescriptStateStack");
    let stack_raw = stack.state.unwrap();
    let slow = graphs.graph(0x1c7).unwrap().node(152).unwrap();
    assert_eq!(slow.class, "STU_316CFEF2");
    assert_eq!(slow.fields["m_BC5E91CF"][0]["m_A9561CA0"], 0);
    let slow_raw = slow.state.unwrap();
    let input = &fixture["input"];
    let number = |name: &str| input[name].as_u64().unwrap() as u32;
    let forward = i8::try_from(input["forward"].as_i64().unwrap()).unwrap();
    let warmup = number("warmup");
    let raise = number("raise");
    let hold_settled = number("hold_settled");
    let release = number("release");
    let release_settled = number("release_settled");
    let stop = number("stop");
    let finish = number("finish");
    let fraction = fixture["expected_held_fraction"].as_f64().unwrap();
    let drop_ordinals: [u32; 2] =
        serde_json::from_value(fixture["drop_world_send_ordinals"].clone()).unwrap();
    let mut report = Vec::new();
    for schedule in fixture["schedules"].as_array().unwrap() {
        let batch = schedule["batch"].as_u64().unwrap() as u32;
        let period = schedule["period"].as_u64().unwrap() as u32;
        let lead = schedule["lead"].as_u64().unwrap() as u32;
        assert_eq!(
            batch, period,
            "balanced packet schedules preserve the average command rate"
        );
        for loss in [false, true] {
            let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
            let rein = scene.heroes().find_hero("Reinhardt").unwrap().guid;
            let card = PlayerCard::default();
            let viewers = [0_u8, 1].map(|i| PlayerAppearance {
                entity: crate::game_service::player_entity(i as usize),
                slot: i as i8,
                team: 0,
                card: &card,
            });
            let roster = crate::game_instance::TeamMemberCounts::from_teams(false, [0, 0]);
            scene.simulation_mut().set_team_member_counts(roster);
            let mut peers = viewers
                .each_ref()
                .map(|v| (WorldDelivery::new(v.entity), GameEgress::default()));
            let mut received = [LocomotionInputs::default(), LocomotionInputs::default()];
            let mut tick = FIRST_TICK;
            // Capture from the first real baseline. Reusing select_practice_peers
            // here would hide those packets from the independent entity reader.
            for i in 0..2 {
                let (world, egress) = &mut peers[i];
                world.start(&scene, &viewers[i], tick).unwrap();
                for selected in [false, true] {
                    if selected {
                        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
                        world.queue_game_message(
                            scene.heroes(),
                            tick,
                            tick * TICK_PERIOD,
                            pick_hero(
                                viewers[i].entity,
                                if i == 0 {
                                    rein
                                } else {
                                    crate::game_heroes::SOLDIER
                                },
                            ),
                        );
                        world
                            .advance_input(&mut scene, &viewers[i], RETAIL_QUANTA, 16)
                            .unwrap();
                    }
                    let mut ready = false;
                    for _ in 0..64 {
                        world.present(&scene, tick).unwrap();
                        world.present_scene_scripts(&scene, tick).unwrap();
                        let (payload, sent) =
                            transmit_locomotion(world, &mut scene, egress, tick, tick - FIRST_TICK);
                        received[i].receive(
                            &schemas,
                            &graphs,
                            payload,
                            i,
                            viewers[0].entity,
                            None,
                            None,
                            stack_raw,
                            false,
                        );
                        transport_outcome(world, egress, sent.sequence, true);
                        tick += 1;
                        if if selected {
                            possession_acked(world)
                        } else {
                            controller_acked(world)
                        } {
                            ready = true;
                            break;
                        }
                    }
                    assert!(
                        ready,
                        "bootstrap never received its controller/body baseline"
                    );
                }
            }
            let ids = peers
                .each_ref()
                .map(|(world, _)| world.active_body_id().unwrap());
            let origin = scene
                .simulation()
                .player_body(ids[0])
                .unwrap()
                .mover
                .pose()
                .position;
            let (yaw, ahead) = grounded_practice_lane(&mut scene, origin);
            // Keep the observing player outside the walking capsule's lane.
            let observer_start = [
                origin[0] + 3. * ahead[2],
                origin[1],
                origin[2] - 3. * ahead[0],
            ];
            let observer = scene
                .player_spawn_mover_at(
                    scene
                        .simulation()
                        .player_body(ids[1])
                        .unwrap()
                        .body_template,
                    0,
                    observer_start,
                    yaw,
                )
                .unwrap();
            scene
                .simulation_mut()
                .player_body_mut(ids[1])
                .unwrap()
                .mover = observer;
            let start = tick;
            let mut next_command = start + lead + 1;
            let mut world_sends = 0_u32;
            let mut dropped = [0_usize; 2];
            let mut authored = Vec::new();
            let mut animation_inputs = Vec::new();
            let mut observer_sample = None;
            for room_step in 0..=finish {
                tick += 1;
                scene.simulation_mut().prepare_movement_frame(tick).unwrap();
                scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
                for (i, (world, _)) in peers.iter_mut().enumerate() {
                    let commands = if i == 0 && room_step % period == 0 {
                        (0..batch)
                            .map(|_| {
                                let frame = next_command;
                                next_command += 1;
                                let relative = frame - start - lead;
                                Command {
                                    frame,
                                    yaw,
                                    forward: if (warmup..stop).contains(&relative) {
                                        forward
                                    } else {
                                        0
                                    },
                                    buttons: if (raise..release).contains(&relative) {
                                        SECONDARY
                                    } else {
                                        0
                                    },
                                    ..Default::default()
                                }
                            })
                            .collect::<Vec<_>>()
                    } else if i == 1 {
                        vec![Command {
                            frame: tick,
                            ..Default::default()
                        }]
                    } else {
                        Vec::new()
                    };
                    world.queue_commands(tick, &commands);
                    world
                        .advance_input(&mut scene, &viewers[i], RETAIL_QUANTA, 16)
                        .unwrap();
                    assert!(
                        world.owner_script_fault.is_none(),
                        "schedule{schedule:?} room{room_step} peer{i}"
                    );
                    // This is the production room.rs:910 hook, after all steps
                    // in the received packet, once per peer/room work boundary.
                    scene
                        .simulation_mut()
                        .player_body_mut(ids[i])
                        .unwrap()
                        .sample_observer_clock(tick);
                }
                let (room, queries) = scene.bot_simulation();
                room.finish_tick(&queries, tick, tick * TICK_PERIOD)
                    .unwrap();
                let state = room.player_body(ids[0]).unwrap();
                let actual = state.mover.pose();
                let command = actual.frame.unwrap();
                if observer_sample.is_none_or(|(last, _)| last != command) {
                    observer_sample = Some((command, tick));
                }
                let relative = command.saturating_sub(start + lead);
                let runtime = state.runtime.as_ref().unwrap();
                let mut mods = runtime
                    .movement_modifiers()
                    .unwrap()
                    .values()
                    .filter(|m| m.index == 0)
                    .collect::<Vec<_>>();
                mods.sort_by(|a, b| a.priority.total_cmp(&b.priority));
                let factor = mods.iter().fold(1., |v, m| m.apply(v));
                if (hold_settled..release - 5).contains(&relative) {
                    assert!((factor - fraction).abs() < 1e-6);
                }
                if (warmup + 20..raise - 5).contains(&relative)
                    || (release_settled + 5..stop - 5).contains(&relative)
                {
                    assert!((factor - 1.).abs() < 1e-6);
                }
                authored.push(json!([
                    tick,
                    command,
                    relative,
                    factor,
                    actual.position,
                    actual.velocity
                ]));
                if room_step % 6 == 0
                    || [raise, hold_settled, release, release_settled, stop].contains(&relative)
                {
                    let snapshot = runtime.snapshot().unwrap();
                    let value = |id| {
                        format!(
                            "{:?}",
                            snapshot
                                .resolved_bindings
                                .get(&(0, id))
                                .or_else(|| snapshot.variables.get(&id))
                                .unwrap_or(&V::Null)
                        )
                    };
                    let mut states = Vec::new();
                    for (&instance, data) in &snapshot.instances {
                        let graph = graphs.graph(data.graph).unwrap();
                        for (&raw, state) in &data.states {
                            let Some(node) = graph.state(usize::from(raw)) else {
                                continue;
                            };
                            let anim = matches!(state.kind, crate::script_init::StateKind::Anim);
                            let for_code =
                                matches!(state.kind, crate::script_init::StateKind::ForCode);
                            let shield_category =
                                data.graph == 0x95 && [103, 119].contains(&node.pos);
                            if state.active && (anim || for_code) || shield_category {
                                states.push(
                                    json!({"instance":instance,"graph":data.graph,"raw":raw,
                                    "pos":node.pos,"class":node.class,"active":state.active,
                                    "activation":state.activation,"start_ms":state.start_ms,
                                    "kind":format!("{:?}",state.kind)}),
                                );
                            }
                        }
                    }
                    animation_inputs.push(json!({"room_tick":tick,"command_frame":command,
                        "relative":relative,"entity1273":value(1273),"entity7605":value(7605),"states":states}));
                }
                let retired = room.take_retired_enemies();
                let spawned = room.take_created();
                for (world, _) in &mut peers {
                    for &entity in &retired {
                        world.retire_enemy(entity);
                    }
                    for update in &spawned {
                        world.create_bot(update.clone());
                    }
                    world.present(&scene, tick).unwrap();
                    world.present_scene_scripts(&scene, tick).unwrap();
                }
                if tick % crate::game_clock::SEND_EVERY != 0 {
                    continue;
                }
                world_sends += 1;
                for (i, (world, egress)) in peers.iter_mut().enumerate() {
                    let (payload, sent) =
                        transmit_locomotion(world, &mut scene, egress, tick, tick - FIRST_TICK);
                    let arrived = !(loss
                        && ((world_sends == drop_ordinals[0] && i == 0)
                            || (world_sends == drop_ordinals[1] && i == 1)));
                    if arrived {
                        received[i].receive(
                            &schemas,
                            &graphs,
                            payload,
                            i,
                            viewers[0].entity,
                            observer_sample,
                            Some(actual),
                            stack_raw,
                            relative > release_settled,
                        );
                    } else {
                        dropped[i] += 1;
                    }
                    transport_outcome(world, egress, sent.sequence, arrived);
                    if (hold_settled + 15..release - 5).contains(&relative) {
                        let projected = if i == 0 {
                            world
                                .body_script
                                .as_ref()
                                .and_then(|s| s.stream.base())
                                .map(|(_, s)| s)
                        } else {
                            world.acknowledged_scene_script(ids[0].entity)
                        };
                        assert!(
                            projected.is_some_and(|s| s.graph_has_active_state(0x1c7, slow_raw)),
                            "received stream must retain the authored slot0 state, peer{i}"
                        );
                    }
                }
            }
            let mut metrics = Vec::new();
            for (i, inputs) in received.iter().enumerate() {
                assert!(
                    inputs.saw_slow && inputs.saw_release,
                    "native slow inputs did not arrive and retire, peer{i}"
                );
                for (label, lo, hi) in [
                    ("down", warmup + 15, raise - 5),
                    ("hold", hold_settled + 10, release - 5),
                    ("release", release_settled + 5, stop - 5),
                ] {
                    let samples = inputs
                        .moves
                        .iter()
                        .filter(|s| {
                            let relative = s.command.saturating_sub(start + lead);
                            (lo..hi).contains(&relative)
                        })
                        .collect::<Vec<_>>();
                    assert!(
                        samples.len() >= 3,
                        "missing delivered {label} movement peer{i}"
                    );
                    let first = samples[0];
                    let last = *samples.last().unwrap();
                    let command_delta = last.command - first.command;
                    let record_delta = last.frame - first.frame;
                    assert!(command_delta >= 12 && record_delta >= 12);
                    if i == 0 {
                        assert_eq!(command_delta, record_delta);
                    } else {
                        assert!(
                            command_delta.abs_diff(record_delta) <= 1,
                            "balanced schedules must settle their input/room clock ratio"
                        );
                    }
                    for s in &samples {
                        assert_eq!(s.pose.throttles, [0, forward]);
                        assert_eq!(s.pose.input_throttles, [0, forward]);
                        assert_eq!(
                            s.pose.input_frame, None,
                            "held input uses the record's own clock"
                        );
                    }
                    let along = |a: [f64; 3]| a[0] * ahead[0] + a[2] * ahead[2];
                    let distance = along(std::array::from_fn(|axis| {
                        last.pose.position[axis] - first.pose.position[axis]
                    }));
                    let command_seconds =
                        f64::from(command_delta) * f64::from(RETAIL_QUANTA) / 1_000_000.;
                    let received_speed =
                        samples.iter().map(|s| along(s.pose.velocity)).sum::<f64>()
                            / samples.len() as f64;
                    assert!(
                        (distance / command_seconds - received_speed).abs() < 0.06,
                        "received stride inputs disagree with displacement on the command clock: {label} peer{i}"
                    );
                    metrics.push(json!({"peer":i,"phase":label,"command_delta":command_delta,
                        "record_delta":record_delta,"packet_delta":last.packet-first.packet,
                        "command_to_record_ratio":f64::from(command_delta)/f64::from(record_delta),
                        "displacement":distance,"velocity":received_speed,
                        "native_velocity_input":received_speed/f64::from(last.pose.speed_scale)}));
                }
                let stopped = inputs
                    .moves
                    .iter()
                    .filter(|s| {
                        (stop + 10..finish).contains(&s.command.saturating_sub(start + lead))
                    })
                    .collect::<Vec<_>>();
                assert!(
                    stopped.len() >= 2,
                    "no stopped history samples after release, peer{i}"
                );
                for sample in stopped {
                    assert_eq!(sample.pose.throttles, [0, 0]);
                    assert_eq!(sample.pose.input_throttles, [0, forward]);
                    let last_input = sample
                        .pose
                        .input_frame
                        .expect("stopped mover needs its historical input clock");
                    assert_ne!(last_input, crate::world::NO_INPUT);
                    let source_age = sample.command - (start + lead + stop - 1);
                    let extra_room_age = if i == 0 {
                        0
                    } else {
                        sample.frame - sample.sampled_at
                    };
                    assert_eq!(
                        sample.frame - last_input,
                        source_age + extra_room_age,
                        "historical throttles and native0.1s hold age must share the decoded clock"
                    );
                }
                let down = metrics
                    .iter()
                    .find(|m| m["peer"] == i && m["phase"] == "down")
                    .unwrap()["velocity"]
                    .as_f64()
                    .unwrap();
                let held = metrics
                    .iter()
                    .find(|m| m["peer"] == i && m["phase"] == "hold")
                    .unwrap()["velocity"]
                    .as_f64()
                    .unwrap();
                let released = metrics
                    .iter()
                    .find(|m| m["peer"] == i && m["phase"] == "release")
                    .unwrap()["velocity"]
                    .as_f64()
                    .unwrap();
                assert!((held / down - fraction).abs() < 0.01);
                assert!((released / down - 1.).abs() < 0.01);
            }
            assert_eq!(dropped, if loss { [1, 1] } else { [0, 0] });
            report.push(json!({"schedule":schedule,"loss":loss,"metrics":metrics,"authored":authored,"animation_inputs":animation_inputs,
                "scope":"received locomotion inputs coherent; native stride rendering not accepted"}));
        }
    }
    let dir = std::path::PathBuf::from(
        std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR")
            .unwrap_or_else(|| root.parent().unwrap().as_os_str().to_owned()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("reinhardt-locomotion-coherence.json");
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&temporary).unwrap();
        f.write_all(&serde_json::to_vec_pretty(&report).unwrap())
            .unwrap();
        f.sync_all().unwrap();
    }
    std::fs::rename(&temporary, &path).unwrap();
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap()
        .sync_all()
        .unwrap();
}

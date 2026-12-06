use super::*;
use crate::{game_clock::TICK_PERIOD, game_link::Packet, jam_codec::Schemas, vitals::Death, world::Operation};
use std::collections::BTreeMap;

fn settings() -> Json {
    serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/practice-ice-and-arrows-v1.json"
    ))
    .unwrap()
}

fn active_states(
    snapshot: &crate::script_snapshot_wire::ProjectedSnapshot,
    graph: u32,
    states: &[u16],
) -> usize {
    snapshot
        .instances
        .values()
        .filter(|i| i.graph == graph)
        .flat_map(|i| i.states.iter())
        .filter(|(id, s)| s.active && states.contains(id))
        .count()
}

#[test]
#[ignore = "requires the stock 104319 scene, ice abilities and projectile continuations"]
fn prepared_mei_ice_wall_preview_and_cryo_shell_are_distinct() {
    let cases = settings();
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let schemas=Schemas::load(std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap())
        .join("data/game_schemas_174.json")).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = scene.heroes().find_hero("Mei").unwrap().guid;
    let card = PlayerCard::default();
    let viewer = PlayerAppearance {
        entity: OWNER,
        slot: 0,
        team: 0,
        card: &card,
    };
    let mut egress = GameEgress::default();
    let (mut world, id, mut tick) = select_practice_hero(&mut scene, &viewer, hero, &mut egress);
    let shell = cases["cryo"]["shell"].as_u64().unwrap();
    let pillar = cases["wall"]["pillar"].as_u64().unwrap();
    let mut columns = BTreeMap::new();
    let mut preview = 0;
    let mut cryo_frames = 0;
    let mut shell_visible = false;
    let mut wall_visible = false;
    let mut wall_native_samples = Vec::new();
    let mut wall_rise_received = BTreeMap::new();
    let mut last_wall = 0;
    let mut closest = f64::INFINITY;
    let mut shell_max_origin_error=0.0_f64;
    let mut shell_wire_creates=0;
    let mut shell_wire_pose_samples=Vec::new();
    let mut shell_native_frames=Vec::new();
    let mut wire_definitions=BTreeMap::new();
    let mut received_scene_records=Vec::new();
    let mut wounded = 0.;
    let mut healed = 0.;
    for i in 0..625 {
        tick += 1;
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        if i == 291 {
            scene
                .simulation_mut()
                .damage_player_body_by_wire(
                    id,
                    220.,
                    Death {
                        time: (tick * TICK_PERIOD).as_secs_f64(),
                        frame: tick,
                        killer: crate::game_bots::BOT_ENTITY + 7,
                    },
                    None,
                )
                .unwrap();
            wounded = scene
                .simulation()
                .player_body(id)
                .unwrap()
                .vitals()
                .unwrap()
                .total();
        }
        world.queue_commands(
            tick,
            &[Command {
                frame: tick,
                yaw: -16384,
                pitch: 4800,
                buttons: match i {
                    80 => 16,
                    140 => FIRE,
                    310 => 8,
                    _ => 0,
                },
                forward: if (285..310).contains(&i) {80} else {0},
                right: 0,
                ..Default::default()
            }],
        );
        world
            .advance_input(&mut scene, &viewer, RETAIL_QUANTA, 16)
            .unwrap();
        let (room, queries) = scene.bot_simulation();
        room.finish_tick(&queries, tick, tick * TICK_PERIOD)
            .unwrap();
        for retired in room.take_retired_enemies() {
            world.retire_enemy(retired);
        }
        for create in room.take_created() {
            world.create_bot(create);
        }
        world.present(&scene, tick).unwrap();
        world.present_scene_scripts(&scene, tick).unwrap();
        // Mirror the worker's world-send path: transmit() supplies an empty
        // movement batch, which cannot exercise following model actors.
        let movements=world.movement(&scene,tick).unwrap();
        let mut payload=Vec::new();
        let sent=world.send_frame(tick,movements,false,Some(scene.simulation_mut()),&mut egress,|bytes| {
            payload=bytes;
            Ok::<_,()>(tick-FIRST_TICK)
        }).unwrap();
        transport_outcome(&mut world, &mut egress, sent.sequence, true);
        let body = scene.simulation().player_body(id).unwrap();
        let body_pose=body.mover.pose();
        let pos = body_pose.position;
        // The cached 104319 Mei body BoneGUID1 is identity in reference pose.
        // Rendered animation is separately tested through synthetic live matrices;
        // this conversion preserves the existing physical-root bound only.
        let resolve_cryo_point=|point:[f64;3],parent:Option<(u32,u32)>| {
            if let Some((reference,bone))=parent {
                assert_eq!((reference,bone),(id.entity,1));
                let (s,c)=(f64::from(body_pose.yaw)*std::f64::consts::TAU/65_536.0).sin_cos();
                [pos[0]+c*point[0]+s*point[2],pos[1]+point[1],pos[2]-s*point[0]+c*point[2]]
            } else {point}
        };
        for record in crate::game_service::tests::harness::world_records(&schemas,&Packet{payload,..Default::default()}) {
            if let Some(definition)=record.definition {wire_definitions.insert(record.entity,definition);}
            // Keep the actual H0 envelope and payload before consulting ACK
            // projections. Filter after the cast so a chunk preceding Create
            // in the same received batch cannot disappear from this probe.
            if record.script.is_some() || record.operation.is_some() || record.movement {
                received_scene_records.push(json!({"frame":i,"packet_frame":record.packet_frame,
                    "entity":record.entity,"definition":record.definition,"operation":record.operation,
                    "movement":record.movement,"movement_frame":record.movement_frame,
                    "movement_pose":record.movement_pose.map(|m|json!({"position":m.position,
                        "velocity":m.velocity,"yaw":m.yaw,"pitch":m.pitch,
                        "body_pitch":m.body_pitch,"flags":m.flags,"throttles":m.throttles,
                        "parent":m.parent})),
                    "create_position":record.create_position,"create_rotation":record.create_rotation,
                    "create_movement_frame":record.create_movement_frame,
                    "create_movement":record.create_movement.map(|m|json!({"position":m.position,
                        "yaw":m.yaw,"pitch":m.pitch,"body_pitch":m.body_pitch,"flags":m.flags,
                        "parent":m.parent})),
                    "script":record.script.as_ref().map(|chunk|json!({"first":chunk.first,
                        "span":chunk.span,"width":chunk.width,"data":chunk.data,
                        "wire_width":chunk.wire_width,"wire":chunk.wire}))}));
            }
            if wire_definitions.get(&record.entity).copied()!=Some(shell as u32) {continue;}
            if record.definition.is_some() {
                let initial=record.create_movement.expect("Cryo CharacterMover must receive its initial pose inside Create");
                assert_eq!(record.create_movement_frame,Some(record.packet_frame),
                    "Cryo initial mover must share the received packet clock");
                let origin=record.create_position.expect("Cryo model origin");
                assert!((0..3).all(|axis|(origin[axis] as f64-initial.position[axis]).abs()<0.002));
                shell_wire_creates+=1;
            }
            if let Some(pose)=record.movement_pose {
                if i>=316 {shell_native_frames.push((i,pose.parent));}
                let shell_world=resolve_cryo_point(pose.position,pose.parent);
                let error=(shell_world[0]-pos[0]).hypot(shell_world[1]-pos[1]).hypot(shell_world[2]-pos[2]);
                shell_wire_pose_samples.push(json!({"frame":i,"packet_frame":record.packet_frame,
                    "body":pos,"shell":shell_world,"received_position":pose.position,
                    "origin_error":error,"parent":pose.parent}));
                if i>=316 {assert!(error<0.03,"received Cryo shell trails its protected body by {error}m at{i}");}
            }
        }
        if i > 310 {
            healed = body.vitals().unwrap().total();
        }
        for update in scene.simulation().initial_creates().unwrap() {
            let Some(Operation::Create(c)) = update.operation else {
                continue;
            };
            let def = c.definition & 0xffff_ffff;
            if def != shell && def != pillar {
                continue;
            }
            let script = world
                .scene_views
                .get(&update.entity)
                .and_then(|s| s.base())
                .map(|(_, s)| s);
            let centre = c.position.map(f64::from);
            let centre=if def==shell {
                resolve_cryo_point(centre,c.movement.and_then(|pose|pose.parent))
            } else {centre};
            if (80..140).contains(&i) {
                preview += 1;
            }
            if def == pillar {
                last_wall = i;
                columns
                    .entry(update.entity)
                    .or_insert((centre, c.movement_parent));
                wall_visible |= script.is_some_and(|s| active_states(s, 0x636, &[9, 12, 14]) > 0);
                if let Some(script) = script {
                    for instance in script.instances.values().filter(|instance|instance.graph == 0x636) {
                        if i >= cases["wall"]["pose_retained_after_frame"].as_u64().unwrap() as u32 {
                            assert!(instance.states.get(&9).is_some_and(|state|state.active),
                                "received wall animation must retain its final pose after the rise duration, entity{} frame{i}",update.entity);
                        }
                        if let Some(rise) = instance.states.get(&9).filter(|state|state.active) {
                            assert_eq!(instance.variables.values.get(&6292),
                                Some(&crate::script_wire::Value::Float(1.0)),
                                "a received pillar animation must retain its authored end pose");
                            wall_rise_received.entry(update.entity).or_insert_with(||json!({
                                "first_received_frame":i,"payload":format!("{:?}",rise.payload),
                                "end_parameter":format!("{:?}",instance.variables.values.get(&6292)),
                                "creation_position":centre}));
                        }
                    }
                }
                if i % 10 == 0 {
                    let native=scene.simulation().room_entity_script_snapshot_for_test(update.entity);
                    let instances=native.map(|snap|snap.instances.iter().filter(|(_,instance)|instance.graph==0x636)
                        .map(|(id,instance)| {
                            let values:Vec<_>=[215,6292,921,6485,8117,2101,253,1762].iter().map(|key| {
                                (*key,format!("{:?}",snap.resolved_bindings.get(&(*id,*key)).or_else(||instance.variables.get(key))))
                            }).collect();
                            json!({"instance":id,"values":values,
                                "active":instance.states.iter().filter(|(_,state)|state.active)
                                    .map(|(raw,state)|json!({"raw":raw,"start_ms":state.start_ms,
                                        "kind":format!("{:?}",state.kind)})).collect::<Vec<_>>()})
                        }).collect::<Vec<_>>());
                    wall_native_samples.push(json!({"frame":i,"tick":tick,"entity":update.entity,
                        "position":centre,"flags":c.flags,"parent":c.movement_parent,
                        "create_movement":c.movement.map(|m|json!({"pos":m.position,"frame":m.frame,"flags":m.flags})),
                        "separate_movement":update.movement.map(|m|json!({"pos":m.position,"frame":m.frame,"flags":m.flags})),
                        "snapshot_ms":native.map(|s|s.now_ms),"instances":instances,
                        "entity_vars":native.map(|s|format!("{:?}",s.effective_entity_variables())),
                        "projected":script.map(|s|format!("{:?}",s))}));
                }
            } else {
                assert!(
                    (310..570).contains(&i),
                    "shell outside the active Cryo-Freeze window: {i}"
                );
                cryo_frames += 1;
                closest = closest.min((pos[0] - centre[0]).hypot(pos[2] - centre[2]));
                let error=(pos[0]-centre[0]).hypot(pos[1]-centre[1]).hypot(pos[2]-centre[2]);
                shell_max_origin_error=shell_max_origin_error.max(error);
                if i>=316 {assert!(error<0.03,"Cryo model root must stay with the entire protected body, error{error} at{i}");}
                shell_visible |= script.is_some_and(|s| active_states(s, 0x623, &[1]) > 0);
            }
        }
    }
    let report_dir=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").map(std::path::PathBuf::from)
        .unwrap_or_else(||std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap())
            .parent().unwrap().to_path_buf());
    let report=report_dir.join("mei-wall-native.json");
    let received_shell_records=received_scene_records.iter().filter(|record| {
        let entity=record["entity"].as_u64().unwrap() as u32;
        wire_definitions.get(&entity).copied()==Some(shell as u32)
    }).cloned().collect::<Vec<_>>();
    std::fs::write(report.with_file_name("mei-cryo-wire-receipts.json"),
        serde_json::to_vec_pretty(&received_shell_records).unwrap()).unwrap();
    let received_wall_records=received_scene_records.into_iter().filter(|record| {
        let entity=record["entity"].as_u64().unwrap() as u32;
        wire_definitions.get(&entity).copied()==Some(pillar as u32)
    }).collect::<Vec<_>>();
    std::fs::write(report.with_file_name("mei-wall-wire-receipts.json"),
        serde_json::to_vec_pretty(&received_wall_records).unwrap()).unwrap();
    std::fs::write(&report,serde_json::to_vec_pretty(&wall_native_samples).unwrap()).unwrap();
    std::fs::write(report.with_file_name("mei-wall-rise-delivery.json"),
        serde_json::to_vec_pretty(&wall_rise_received).unwrap()).unwrap();
    assert_eq!(wall_rise_received.len() as u64, cases["wall"]["pillars"].as_u64().unwrap(),
        "each pillar must deliver the actual rise animation, not merely another wall effect");
    eprintln!(
        "Mei: preview {preview}, columns {columns:?}, last wall {last_wall}, wall script {wall_visible}, shell frames {cryo_frames} offset {closest}, shell script {shell_visible}, HP {wounded} -> {healed}"
    );
    std::fs::write(report.with_file_name("mei-cryo-pose.json"),
        serde_json::to_vec_pretty(&json!({"wire_creates":shell_wire_creates,
            "max_origin_error":shell_max_origin_error,"received":shell_wire_pose_samples})).unwrap()).unwrap();
    assert!(shell_native_frames.iter().all(|(_,parent)|*parent==Some((id.entity,1))),
        "Cryo native relative control must preserve its parent body and BoneGUID1, not flatten the model frame to world XYZ: {:?}",
        shell_native_frames.iter().filter(|(_,parent)|*parent!=Some((id.entity,1))).take(3).collect::<Vec<_>>());
    assert!(shell_wire_creates>0,"the actual Cryo create must reach the receiver");
    assert!(shell_wire_pose_samples.len()>5,"Cryo pose controls must publish repeated authoritative model positions");
    assert_eq!(preview, 0);
    assert_eq!(
        columns.len() as u64,
        cases["wall"]["pillars"].as_u64().unwrap()
    );
    assert!(columns.values().all(|(_, parent)| parent.is_none()));
    assert!(columns.values().enumerate().all(|(i, (p, _))| {
        columns
            .values()
            .skip(i + 1)
            .all(|(q, _)| (p[0] - q[0]).hypot(p[2] - q[2]) > 1.)
    }));
    assert!(cryo_frames > 200 && closest < 0.1 && shell_visible && wall_visible);
    assert!((healed - wounded - cases["cryo"]["healing"].as_f64().unwrap()).abs() < 1.0);
    assert!((420..=480).contains(&last_wall));
}

#[test]
#[ignore = "requires the stock 104319 scene, status effects and arrow continuations"]
fn prepared_hanzo_arrows_reveal_and_damage_beyond_a_wall() {
    use crate::{game_combat::ShotContext, static_ray::along};
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = scene.heroes().find_hero("Hanzo").unwrap().guid;
    let card = PlayerCard::default();
    let viewer = PlayerAppearance {
        entity: OWNER,
        slot: 0,
        team: 0,
        card: &card,
    };
    let mut egress = GameEgress::default();
    let (mut world, id, mut tick) = select_practice_hero(&mut scene, &viewer, hero, &mut egress);
    let feet = scene
        .simulation()
        .player_body(id)
        .unwrap()
        .mover
        .pose()
        .position;
    let eye = [feet[0], feet[1] + 1.6, feet[2]];
    let (yaw, forward, wall) = (0..16)
        .find_map(|i| {
            let yaw = i * 4096;
            let forward = crate::game_hitscan::direction_for_angles(yaw, 0);
            let wall = scene
                .bot_simulation()
                .1
                .combat_wall(eye, forward, 19.)
                .unwrap()?;
            (wall.distance > 2.).then_some((yaw, forward, wall.distance))
        })
        .expect("a wall near the stock spawn");
    let near = along(feet, forward, wall + 3.);
    let enemy = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|b| b.spawn.team == 1 && b.spawn.route.is_empty())
        .unwrap()
        .entity;
    let ally = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|b| b.spawn.team == 0 && b.spawn.route.is_empty())
        .unwrap()
        .entity;
    scene.simulation_mut().body_mut(enemy).unwrap().position = near;
    scene.simulation_mut().body_mut(ally).unwrap().position = [
        near[0] + forward[2] * 2.,
        near[1],
        near[2] - forward[0] * 2.,
    ];
    let mut sonic = None;
    let mut sonic_end = None;
    let mut visuals = 0;
    let mut dragon_frames = Vec::new();
    let mut native_continuations=std::collections::BTreeSet::new();
    let mut complete_parameters=false;
    let mut startup_effect_received=false;
    let mut launches = Vec::new();
    let mut killed = false;
    for i in 0..875 {
        tick += 1;
        if i == 495 {
            scene
                .simulation_mut()
                .player_body_mut(id)
                .unwrap()
                .runtime
                .as_mut()
                .unwrap()
                .set_ult_charge_percent(100.)
                .unwrap();
        }
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        let buttons = match i {
            85 => 8,
            100..=163 => FIRE,
            510..=516 => 32,
            _ => 0,
        };
        world.queue_commands(
            tick,
            &[Command {
                frame: tick,
                yaw,
                buttons,
                ..Default::default()
            }],
        );
        world
            .advance_input(&mut scene, &viewer, RETAIL_QUANTA, 16)
            .unwrap();
        if let Some((owner, shots)) = world.take_projectile_launches(scene.simulation_mut()) {
            launches.extend(shots.iter().map(|s| (i, s.flight.definition())));
            let (room, queries) = scene.bot_simulation();
            let (outcomes, hits) = room
                .advance_projectiles(
                    &queries,
                    1,
                    owner,
                    shots,
                    ShotContext {
                        team: 0,
                        quanta: RETAIL_QUANTA,
                        tick,
                        now: tick * TICK_PERIOD,
                    },
                    |e| world.actor_contact_ready(e),
                )
                .unwrap();
            room.deliver_coalesced_hits(viewer.entity, &hits);
            world.finish_projectiles(owner, tick, outcomes).unwrap();
        }
        let (room, queries) = scene.bot_simulation();
        room.finish_tick(&queries, tick, tick * TICK_PERIOD)
            .unwrap();
        if i > 510 {
            killed |= room.is_bot_dead(enemy);
        }
        for retired in room.take_retired_enemies() {
            world.retire_enemy(retired);
        }
        for create in room.take_created() {
            world.create_bot(create);
        }
        world.present(&scene, tick).unwrap();
        world.present_scene_scripts(&scene, tick).unwrap();
        let (_, sent) = transmit(
            &mut world,
            Some(scene.simulation_mut()),
            &mut egress,
            tick,
            tick - FIRST_TICK,
        );
        transport_outcome(&mut world, &mut egress, sent.sequence, true);
        let seen = |e| {
            world
                .scene_views
                .get(&e)
                .and_then(|s| s.base())
                .map(|(_, snap)| snap)
        };
        if seen(enemy).is_some_and(|s| active_states(s, 0x10e, &[1]) > 0) {
            sonic.get_or_insert(i);
            sonic_end = Some(i);
            assert!(
                scene
                    .simulation()
                    .hidden_aura_instances(enemy, 0x900, 1)
                    .is_some_and(|h| !h.is_empty()),
                "Sonic audience missing at frame{i}, dead={}, hidden={:?}",
                scene.simulation().is_bot_dead(enemy),
                scene.simulation().hidden_aura_instances(enemy,0x900,1),
            );
        }
        assert!(seen(ally).is_none_or(|s| !s.has_graph(0x10e)));
        for update in scene.simulation().initial_creates().unwrap() {
            let Some(Operation::Create(c)) = update.operation else {
                continue;
            };
            if c.definition == 0x0400_0000_0000_02ba {
                native_continuations.insert(update.entity);
                assert!(c.movement_parent.is_none(),"continuation subject became a movement parent");
                if let Some(raw)=scene.simulation().pet_script_snapshot_for_test(update.entity) {
                    if let Some((&instance,_))=raw.instances.iter().find(|(_,branch)|branch.graph==0x132) {
                        if let Some(ack)=seen(update.entity) {
                            if let Some(vars)=ack.instance_variables(instance) {
                                complete_parameters|=[433,501,502,1175,1040,21709,2712].into_iter()
                                    .all(|key|vars.get(&key).is_some_and(|value|*value!=crate::script_wire::Value::Null));
                            }
                            startup_effect_received|=ack.scene_action_positions(0x132).any(|pos|pos==59);
                        }
                    }
                }
                if std::env::var_os("ORPHEUS_HANZO_PRESENTATION_TRACE").is_some()
                    && (dragon_frames.is_empty() || i%60==0) {
                    let raw=scene.simulation().pet_script_snapshot_for_test(update.entity);
                    let raw_branches=raw.map(|snap|snap.instances.iter().filter(|(_,inst)|inst.graph==0x132)
                        .map(|(id,inst)|(*id,inst.parent,inst.variables.clone(),
                            inst.states.iter().filter(|(_,state)|state.active)
                                .map(|(raw,_)|*raw).collect::<Vec<_>>())).collect::<Vec<_>>());
                    let ack=seen(update.entity);
                    let ack_vars=raw.and_then(|snap|snap.instances.iter().find(|(_,inst)|inst.graph==0x132))
                        .and_then(|(id,_)|ack.and_then(|ack|ack.instance_variables(*id)));
                    let ack_position=ack.and_then(|ack|ack.entity_variables().get(&432));
                    let actions=ack.map(|ack|ack.scene_action_positions(0x132).collect::<Vec<_>>());
                    eprintln!("Hanzo wire frame{i} create={c:?} raw={raw_branches:?} ackvars={ack_vars:?} ack432={ack_position:?} actions={actions:?} diagnostics={:?}",
                        raw.map(|snap|&snap.diagnostics));
                }
                dragon_frames.push((i, c.position));
                if seen(update.entity)
                    .is_some_and(|s| active_states(s, 0x132, &[22, 23, 39, 40]) >= 2)
                {
                    visuals += 1;
                }
            }
        }
    }
    eprintln!(
        "Hanzo wall {wall}m, target {near:?}, launches {launches:?}, Sonic {sonic:?}..{sonic_end:?}, dragons {:?}..{:?} (script {visuals} frames), killed={killed}",
        dragon_frames.first(),
        dragon_frames.last()
    );
    let duration = sonic_end.unwrap_or(0) - sonic.unwrap_or(0);
    assert!(
        (350..=385).contains(&duration),
        "Sonic reveal duration: {duration} ticks"
    );
    assert!(visuals > 15 && dragon_frames.len() > 90 && killed);
    assert_eq!(native_continuations.len(),1,"one arrow created duplicate native/manual continuations");
    assert!(complete_parameters,"the native continuation lost its source/controller parameters");
    assert!(startup_effect_received,"the authored travelling effect/audio event was not received");
}

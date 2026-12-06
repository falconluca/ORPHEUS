use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct PetObservations {
    definitions: BTreeMap<u32, u32>,
    pub(super) samples: Vec<Json>,
    pub(super) simulated: Vec<Json>,
    pub(super) script_health: Vec<Json>,
}

impl PetObservations {
    pub(super) fn capture(&mut self, frame: u32, room_frame: u32, sim: &crate::game_combat::RoomSimulation, presentation: bool) {
        for update in sim.initial_creates().unwrap() {
            if !(0xc008_0000..0xc018_0000).contains(&update.entity) { continue; }
            let Some(crate::world::Operation::Create(create)) = update.operation else { continue };
            let script = presentation.then(|| sim.pet_script_snapshot_for_test(update.entity)).flatten();
            let number = |value: Option<&crate::script_wire::Value>| match value {
                Some(crate::script_wire::Value::Float(v)) => Some(*v),
                Some(crate::script_wire::Value::Integer(v)) => Some(*v as f64),
                _ => None,
            };
            self.simulated.push(json!({
                "frame":frame,"room_frame":room_frame,"entity":update.entity,
                "definition":create.definition as u32,"position":create.position,
                "pose":update.movement.map(|p|json!({"position":p.position,"velocity":p.velocity})),
                "health":sim.pet_health_for_test(update.entity),
                "script":script.map(|s|json!({
                    "health_current":number(s.variables.get(&253)),
                    "health_hud_max":number(s.variables.get(&1737)),
                    "health_native_max":number(s.variables.get(&1762)),
                    "graphs":s.instances.iter().map(|(id,i)|json!({"id":id,"graph":i.graph,
                        "active":i.states.iter().filter_map(|(raw,s)|s.active.then_some(*raw)).collect::<Vec<_>>(),
                        "max_parameter":number(s.resolved_bindings.get(&(*id,587))
                            .or_else(||i.variables.get(&587)))})).collect::<Vec<_>>(),
                    "diagnostics":s.diagnostics.iter().map(|d|format!("{d:?}")).collect::<Vec<_>>()
                }))
            }));
        }
    }

    pub(super) fn read(&mut self, frame: u32, schemas: &Schemas, packet: &Packet, presentation: bool) {
        for record in world_records(schemas, packet) {
            if !(0xc008_0000..0xc018_0000).contains(&record.entity) {
                continue;
            }
            if let Some(definition) = record.definition {
                self.definitions.insert(record.entity, definition);
            }
            let Some(definition) = self.definitions.get(&record.entity) else { continue };
            if let Some(script) = record.script.as_ref().filter(|_| presentation) {
                let vars = crate::script_snapshot_wire::entity_test_reader::remote_entity_variables(
                    script.bits(), script.first == 0);
                let number = |id| match vars.get(&id) {
                    Some(crate::script_wire::Value::Float(v)) => Some(*v),
                    Some(crate::script_wire::Value::Integer(v)) => Some(*v as f64),
                    _ => None,
                };
                self.script_health.push(json!({"frame":frame,"entity":record.entity,"definition":definition,
                    "baseline":script.first == 0,"health_current":number(253),
                    "health_hud_max":number(1737),"health_native_max":number(1762)}));
            }
            if record.definition.is_some() || record.movement_pose.is_some() || record.operation == Some(3) {
                self.samples.push(json!({
                    "frame": frame, "definition": definition, "entity": record.entity,
                    "operation": record.operation, "origin": record.create_position, "rotation": record.create_rotation,
                    "owner":record.pet_owner,
                    "initial_frame": record.create_movement_frame, "packet_frame": record.packet_frame,
                    "initial_pose": record.create_movement.map(|p| json!({
                        "position": p.position, "yaw": p.yaw, "pitch": p.pitch,
                        "body_pitch": p.body_pitch, "flags": p.flags,
                        "velocity": p.velocity, "throttles": p.throttles
                    })),
                    "pose": record.movement_pose.map(|p| json!({
                        "position": p.position, "yaw": p.yaw, "pitch": p.pitch, "body_pitch": p.body_pitch, "flags": p.flags,
                        "velocity": p.velocity, "throttles": p.throttles
                    }))
                }));
            }
        }
    }
}

fn metres(v: &Json) -> [f64; 3] {
    serde_json::from_value(v.clone()).unwrap()
}

fn samples_for<'a>(data: &'a Json, definition: &Json) -> Vec<&'a Json> {
    data["pet_wire"].as_array().unwrap().iter().filter(|s| s["definition"] == *definition).collect()
}

pub(super) fn assert_companion_ground_run(data: &Json, contract: &Json) {
    let received = samples_for(data, &contract["definition"]);
    let creation = received.iter().find(|sample| sample["operation"] == 1)
        .expect("companion creation on the wire");
    assert_eq!(creation["owner"],player_entity(0),
        "the companion's authored primary possessor must reach component72 as the controller");
    let initial = &creation["initial_pose"];
    assert!(initial.is_object(), "character creation omitted its initial mover state");
    assert_eq!(creation["initial_frame"], creation["packet_frame"],
        "initial mover frame differs from the packet that created its character");
    let create_position = metres(&creation["origin"]);
    let initial_position = metres(&initial["position"]);
    assert!((0..3).all(|axis| (create_position[axis] - initial_position[axis]).abs() < 0.002));
    assert_eq!(initial["flags"].as_u64().unwrap() & u64::from(crate::mover_posture::IN_AIR), 0);
    let poses: Vec<_> = received.iter().map(|s| &s["pose"]).filter(|p| p.is_object()).collect();
    let first = metres(&poses.first().expect("first companion pose on the wire")["position"]);
    let last = metres(&poses.last().unwrap()["position"]);
    let caster = metres(&data["caster_origin"]);
    assert!((first[0] - caster[0]).hypot(first[2] - caster[2]) < 1.2);
    assert!((first[1] - caster[1]).abs() < 0.35, "caster feet {caster:?}, companion {first:?}");
    let speed = contract["charge_speed"].as_f64().unwrap();
    assert!(poses.iter().any(|p| {
        let v = metres(&p["velocity"]);
        (v[0].hypot(v[2]) - speed).abs() < 0.25
            && p["throttles"][1] == 127
            && p["flags"].as_u64().unwrap() & u64::from(crate::mover_posture::IN_AIR) == 0
    }), "run speed and held-forward command must reach the same grounded network pose");
    assert!((last[0] - first[0]).hypot(last[2] - first[2]) > 0.7);
    assert_eq!(poses.last().unwrap()["throttles"], json!([0, 0]));
    eprintln!("B.O.B. received {} movement samples, from {first:?} to {last:?}, caster feet {caster:?}", poses.len());
}

pub(super) fn assert_companion_lands(data: &Json, contract: &Json) {
    let received = samples_for(data, &contract["definition"]);
    let poses: Vec<_> = received.iter().map(|s| &s["pose"]).filter(|p| p.is_object()).collect();
    let initial_y = poses.first().expect("airborne companion creation")["position"][1].as_f64().unwrap();
    let airborne = u64::from(crate::mover_posture::IN_AIR);
    assert!(poses.iter().any(|p| p["velocity"][1].as_f64().unwrap() < -1. && p["flags"].as_u64().unwrap() & airborne != 0));
    assert!(poses.iter().any(|p| initial_y - p["position"][1].as_f64().unwrap() > 1.5
        && p["flags"].as_u64().unwrap() & airborne == 0));
}

#[test]
#[ignore = "requires the prepared 104319 Practice Range, Photon Barrier and Experimental Barrier"]
fn prepared_barrier_placement_writes_the_world_pose_only_when_placed() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/pet-placement-pose-v1.json"
    )).unwrap();
    let symmetra = assets.heroes().find_hero("Symmetra").unwrap().guid;
    let played = trial(&assets, &schemas, symmetra, "Symmetra", "barrier", 32);
    let barrier = samples_for(&played, &case["photon_barrier"]);
    eprintln!("Photon Barrier viewer origin {}, packet {:?}", played["caster_origin"], barrier.first());
    let creation = barrier.iter().find(|s| s["origin"].is_array()).expect("placed barrier reaches client");
    let position = metres(&creation["origin"]);
    let pose = &creation["pose"];
    let movement = metres(&pose["position"]);
    let caster = metres(&played["caster_origin"]);
    assert!(crate::static_ray::norm(position) > 10.0);
    assert!((0..3).all(|i| (position[i] - movement[i]).abs() < 0.002));
    assert!((1.0..8.0).contains(&(caster[0] - position[0])), "expected placement ahead of caster facing west");
    assert!((position[2] - caster[2]).abs() < 0.1 && (position[1] - caster[1]).abs() < 0.15);
    let yaw = pose["yaw"].as_i64().unwrap() as i32;
    let rotation = crate::game_body::yaw_rotation(f64::from(yaw));
    let received_rotation: [f32; 4] = serde_json::from_value(creation["rotation"].clone()).unwrap();
    let alignment = rotation.iter().zip(received_rotation).map(|(a,b)| a*b).sum::<f32>().abs();
    assert!((alignment - 1.).abs() < 0.001);
    let control = trial(&assets, &schemas, symmetra, "Symmetra", "barrier", 0);
    assert!(samples_for(&control, &case["photon_barrier"]).is_empty());
    let sigma = assets.heroes().find_hero("Sigma").unwrap().guid;
    let control = trial(&assets, &schemas, sigma, "Sigma", "barrier", 0);
    let dormant = samples_for(&control, &case["experimental_barrier"]);
    eprintln!("Experimental Barrier at spawn, packet {:?}", dormant.first());
    assert!(dormant.iter().all(|s| s["pose"].is_null() && s["origin"].is_null() && s["rotation"].is_null()),
        "dormant barrier received a world transform");
    assert!(!control["blocked"].as_array().unwrap().contains(&case["experimental_barrier"]),
        "guarded barrier intercepted an enemy ray at its spawn point");
    let active = trial(&assets, &schemas, sigma, "Sigma", "barrier", 2);
    let deployed = samples_for(&active, &case["experimental_barrier"]);
    eprintln!("Experimental Barrier after input {} received samples, last {:?}", deployed.len(), deployed.last());
    let poses: Vec<_> = deployed.iter().filter(|s| s["pose"].is_object()).collect();
    assert!(poses.len() > 4, "launched barrier never received movement");
    let first = metres(&poses.first().unwrap()["pose"]["position"]);
    let last = metres(&poses.last().unwrap()["pose"]["position"]);
    let caster = metres(&active["caster_origin"]);
    assert!((first[0] - caster[0]).abs() < 4.0 && (first[2] - caster[2]).abs() < 0.2,
        "barrier must launch from its caster, got {first:?} and {caster:?}");
    assert!(first[1] - caster[1] >= case["experimental_barrier_min_launch_height"].as_f64().unwrap(),
        "barrier must launch above the caster's feet: {first:?}, {caster:?}");
    assert!(first[0] - last[0] > 3.0, "launched barrier did not travel along its authored direction");
    assert!(poses.iter().any(|sample| {
        let velocity = metres(&sample["pose"]["velocity"]);
        (crate::static_ray::norm(velocity) - case["experimental_barrier_launch_speed"].as_f64().unwrap()).abs() < 0.05
    }), "authored launch speed was absent from the movement stream");
    let stopped: Vec<_> = poses.iter().filter(|sample| {
        (190..215).contains(&sample["frame"].as_u64().unwrap())
    }).collect();
    assert!(stopped.len() > 2);
    assert!(stopped.iter().all(|sample| crate::static_ray::norm(metres(&sample["pose"]["velocity"])) < 0.001));
    let stopped_position = metres(&stopped[0]["pose"]["position"]);
    assert!(stopped.iter().all(|sample| {
        let position = metres(&sample["pose"]["position"]);
        (0..3).all(|axis| (position[axis] - stopped_position[axis]).abs() < 0.002)
    }), "released barrier kept drifting");
    assert!(poses.iter().all(|sample| sample["frame"].as_u64().unwrap() <= 225),
        "recalled barrier kept publishing a world pose");
    let contacts = active["barrier_contacts"].as_array().unwrap();
    assert!(contacts.iter().any(|sample| sample[1] == case["experimental_barrier"]),
        "deployed barrier did not intercept the enemy probe");
    assert!(contacts.iter().filter(|sample| sample[1] == case["experimental_barrier"])
        .all(|sample| (85..225).contains(&sample[0].as_u64().unwrap())),
        "guarded barrier still intercepted a ray");
    assert_barrier_model_recalled(&active);
}

fn assert_barrier_model_recalled(data: &Json) {
    let snapshots = data["barrier_script"].as_array().unwrap();
    assert!(snapshots.iter().any(|s| s["frame"].as_u64().unwrap() < 85
        && s["graph"] == true && s["hidden"] == true),
        "the stored model must reach the observer with its hide state active");
    assert!(snapshots.iter().any(|s| (100..175).contains(&s["frame"].as_u64().unwrap())
        && s["graph"] == true && s["hidden"] == false),
        "the deployed model must have an acknowledged visible script");
    assert!(snapshots.iter().any(|s| s["frame"].as_u64().unwrap() >= 230 && s["hidden"] == true),
        "recall must deliver the hidden state to the observer");
    assert!(snapshots.iter().filter(|s| s["graph"] == true).all(|s| s["damaged"] == false),
        "a full-health barrier must not publish its damaged-model override");
}

#[test]
#[ignore = "requires the prepared 104319 Practice Range and Experimental Barrier"]
fn prepared_sigma_barrier_follows_vertical_aim_and_hides_on_recall() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/pet-placement-pose-v1.json"
    )).unwrap();
    let hero = assets.heroes().find_hero("Sigma").unwrap().guid;
    let placement = &case["experimental_barrier_placement"];
    let graph = assets.graphs().graph(placement["graph"].as_u64().unwrap() as u32).unwrap();
    let ray = graph.node(placement["ray_node"].as_u64().unwrap() as u16).unwrap();
    let control = graph.node(placement["position_node"].as_u64().unwrap() as u16).unwrap();
    let ray_length = ray.field("m_F5732403.m_6A79BD98.m_value").and_then(Json::as_f64).unwrap();
    let setback = control.field("m_BD2A95EE.m_expression.m_D99EF254").and_then(Json::as_array).unwrap()[0].as_f64().unwrap();
    assert!((ray_length - placement["ray_length"].as_f64().unwrap()).abs() < 0.0001);
    assert!((setback - placement["setback"].as_f64().unwrap()).abs() < 0.0001);
    for pitch in [-5500, 5500] {
        let data = trial_with_pitch(&assets, &schemas, hero, "Sigma", "barrier", 2, pitch);
        if let Some(dir) = std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR") {
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("Sigma-barrier-pitch-{pitch}.json")),
                serde_json::to_vec_pretty(&data).unwrap()).unwrap();
        }
        let received = samples_for(&data, &case["experimental_barrier"]);
        let poses: Vec<_> = received.iter().filter(|s| s["pose"].is_object()).collect();
        let upward = pitch < 0;
        let moving: Vec<_> = poses.iter().filter(|s| {
            crate::static_ray::norm(metres(&s["pose"]["velocity"])) > 1.0
        }).collect();
        assert!(!moving.is_empty(), "pitched barrier never launched, pitch {pitch}");
        let sign = if upward { 1.0 } else { -1.0 };
        assert!(moving.iter().all(|s| metres(&s["pose"]["velocity"])[1] * sign > 4.0),
            "vertical launch direction did not follow pitch {pitch}");
        assert!(moving.iter().all(|s| {
            (s["pose"]["pitch"].as_i64().unwrap() - i64::from(pitch)).abs() <= 2
                && s["pose"]["body_pitch"] == s["pose"]["pitch"]
        }), "pitched model orientation did not reach the observer");
        let first = metres(&poses.first().unwrap()["pose"]["position"]);
        let caster = metres(&data["caster_origin"]);
        let eye = metres(&data["caster_eye"]);
        assert!(eye[1] - caster[1] >= case["experimental_barrier_min_launch_height"].as_f64().unwrap());
        let simulated: Vec<_> = data["pet_simulation"].as_array().unwrap().iter()
            .filter(|s| s["definition"] == case["experimental_barrier"] && s["pose"].is_object()
                && crate::static_ray::norm(metres(&s["pose"]["velocity"])) > 1.0).collect();
        let initial = simulated.first().expect("barrier flight in room simulation");
        let dt = crate::game_clock::TICK_PERIOD.as_secs_f64();
        let velocity = metres(&initial["pose"]["velocity"]);
        let position = metres(&initial["pose"]["position"]);
        let launch: [f64;3] = std::array::from_fn(|i| position[i] - velocity[i] * dt);
        let direction = crate::game_hitscan::direction_for_angles(-16384, i32::from(pitch));
        let speed = case["experimental_barrier_launch_speed"].as_f64().unwrap();
        assert!((0..3).all(|i| (velocity[i] - direction[i] * speed).abs() < 0.002));
        let expected: [f64;3] = std::array::from_fn(|i| eye[i] + direction[i] * (ray_length - setback));
        assert!((0..3).all(|i| (launch[i] - expected[i]).abs() < 0.002),
            "barrier must preserve its authored ray placement: {launch:?}, expected {expected:?}, eye {eye:?}, pitch {pitch}");
        for pair in simulated.windows(2) {
            let before = metres(&pair[0]["pose"]["position"]);
            let after = metres(&pair[1]["pose"]["position"]);
            let ticks = pair[1]["room_frame"].as_u64().unwrap() - pair[0]["room_frame"].as_u64().unwrap();
            assert!(ticks > 0);
            assert!((0..3).all(|i| (after[i] - before[i] - velocity[i] * dt * ticks as f64).abs() < 0.002),
                "room movement must integrate once per tick, pitch {pitch}");
        }
        for sample in &moving {
            let frame = sample["packet_frame"].as_u64().unwrap();
            let room = simulated.iter().find(|s| s["room_frame"] == frame)
                .expect("received movement must have a matching room frame");
            let room_position = metres(&room["pose"]["position"]);
            let received_position = metres(&sample["pose"]["position"]);
            assert!((0..3).all(|i| (room_position[i] - received_position[i]).abs() < 0.002),
                "wire movement differs from simulation at frame {frame}, pitch {pitch}");
        }
        assert!(moving[0]["packet_frame"].as_u64().unwrap() - initial["room_frame"].as_u64().unwrap() < 3,
            "first barrier flight pose missed its send interval");
        eprintln!("Sigma pitch {pitch}: first {first:?}, caster {caster:?}, velocity {}, script {}",
            moving[0]["pose"]["velocity"], data["barrier_script"]);
        assert_barrier_model_recalled(&data);
    }
}


#[test]
#[ignore = "requires the prepared 104319 Practice Range and Gravitic Flux"]
fn prepared_sigma_flux_completes_lift_slam_and_restores_weapons() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/sigma-flux-cycle-v1.json"
    )).unwrap();
    let expected = &case["expected"];
    let hero = assets.heroes().find_hero("Sigma").unwrap().guid;
    let data = trial_with_pitch(&assets,&schemas,hero,"Sigma","flux",
        case["input"]["ultimate_button"].as_u64().unwrap() as u32,
        case["input"]["pitch"].as_i64().unwrap() as i16);
    let log = root.parent().unwrap().join("sigma-flux-replay.json");
    std::fs::write(&log,serde_json::to_vec_pretty(&data).unwrap()).unwrap();
    eprintln!("Flux replay {} charge {} damage {}",log.display(),data["charge_spent"],data["damage_credit"]);
    assert!(data["charge_spent"].as_f64().unwrap()>99.0,"a committed cast must spend its charge");
    let samples = data["flux_samples"].as_array().unwrap();
    assert!(samples.iter().any(|s| s["recipients"].as_array().is_some_and(|r|!r.is_empty())),
        "confirmed area must run the authored recipient graph");
    assert!(data["damage_credit"].as_f64().unwrap()>0., "lift must apply authored damage");
    let initial = samples.iter().find(|s| s["frame"] == 84).unwrap();
    let ground = initial["enemy_position"][1].as_f64().unwrap();
    let high = samples.iter().map(|s| s["enemy_position"][1].as_f64().unwrap()).fold(ground,f64::max);
    assert!(high-ground>expected["min_lift_metres"].as_f64().unwrap(),"recipient never lifted: ground {ground}, highest {high}");
    let landed = samples.iter().find(|s| s["frame"] == 450).unwrap();
    assert!((landed["enemy_position"][1].as_f64().unwrap()-ground).abs()<expected["landed_tolerance_metres"].as_f64().unwrap(),"recipient must land");
    let initial_health = initial["enemy_health"].as_f64().unwrap();
    let total_damage = expected["lift_damage"].as_f64().unwrap()
        + initial_health*expected["slam_max_health_fraction"].as_f64().unwrap();
    assert!((initial_health-landed["enemy_health"].as_f64().unwrap()-total_damage).abs()<0.1,
        "slam must deal its authored max-health fraction after the initial hit");
    assert_eq!(landed["ally_health"],initial["ally_health"],"same-team bodies must be unaffected");
    let before_shot = samples.iter().find(|s|s["frame"]==499).unwrap();
    let after_shot = samples.iter().find(|s|s["frame"]==550).unwrap();
    let recovered_damage = after_shot["owner_damage_credit"].as_f64().unwrap()
        - before_shot["owner_damage_credit"].as_f64().unwrap();
    assert!(samples.iter().filter(|s|(499..=550).contains(&s["frame"].as_u64().unwrap()))
        .all(|s|s["recipients"].as_array().unwrap().is_empty()),
        "the old ultimate must have retired before the weapon-recovery control");
    assert!(recovered_damage>=expected["weapon_damage_after_recovery_min"].as_f64().unwrap()
        && after_shot["enemy_health"].as_f64().unwrap()<before_shot["enemy_health"].as_f64().unwrap(),
        "primary input after recovery must damage the target and credit the owner");
}

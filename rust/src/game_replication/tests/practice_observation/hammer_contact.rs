use super::*;

pub(super) fn locate_wall(scene: &mut PreparedScene, feet: [f64; 3]) -> (i32, f64) {
    let (_, queries) = scene.bot_simulation();
    let triangles = queries.movement_triangles();
    let category = crate::scene_assets::MOVER_CATEGORY;
    // Choose a near-vertical face in the loaded map at both capsule heights.
    // These are test placement criteria, independent of the ability's wall logic.
    let ray = |height: f64, direction| {
        let origin = [feet[0], feet[1] + height, feet[2]];
        triangles
            .cast_ray(origin, direction, 18.0, category)
            .ok()
            .flatten()
    };
    (0..32)
        .filter_map(|i| {
            let yaw = i * 2048;
            let direction = crate::game_hitscan::direction_for_angles(yaw, 0);
            let low = ray(0.5, direction)?;
            let high = ray(1.5, direction)?;
            let facing = (high.normal[0] * direction[0] + high.normal[2] * direction[2]).abs();
            ((3.0..=18.0).contains(&high.distance)
                && (high.distance - low.distance).abs() < 0.25
                && facing > 0.9)
                .then_some((yaw, high.distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("frontal wall in the prepared Practice Range")
}

fn contract() -> Json {
    serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/reinhardt-contact-recast-v1.json"
    ))
    .unwrap()
}

pub(super) fn place_targets(
    scene: &mut PreparedScene,
    owner: BodyId,
    seen: &mut InputObservation,
    scenario: &str,
) {
    let room = scene.simulation_mut();
    let pose = room.player_body(owner).unwrap().mover.pose();
    let direction = crate::game_hitscan::direction_for_angles(pose.yaw, 0);
    let right = [direction[2], 0., -direction[0]];
    let records: Vec<_> = room
        .bodies()
        .unwrap()
        .map(|bot| (bot.entity, bot.spawn.team))
        .collect();
    let enemies: Vec<_> = records
        .iter()
        .filter(|(_, team)| *team == 1)
        .map(|&(id, _)| id)
        .take(3)
        .collect();
    assert_eq!(enemies.len(), 3);
    let ally = records.iter().find(|(_, team)| *team == 0).unwrap().0;
    let placements = if scenario == "charge contact" {
        let distance = seen.charge_wall.unwrap().1;
        [
            (enemies[0], distance * 0.5, 0.),
            (enemies[1], 0., 7.),
            (enemies[2], 0., -7.),
            (ally, -3., 0.),
        ]
    } else if scenario == "fire contact" {
        [
            (enemies[0], 2.8, 0.),
            (enemies[1], 5., 0.),
            (enemies[2], 3., 6.),
            (ally, 1.8, 0.),
        ]
    } else {
        [
            (enemies[0], 2., 0.),
            (enemies[1], 2., 0.5),
            (enemies[2], 9., 0.),
            (ally, 2., -0.5),
        ]
    };
    for (id, forward, side) in placements {
        let bot = room.body_mut(id).unwrap();
        bot.position =
            std::array::from_fn(|i| pose.position[i] + direction[i] * forward + right[i] * side);
        if !seen.hammer_contact_bots.contains(&id) {
            seen.hammer_contact_bots.push(id);
        }
    }
    let health = room.body_healths().unwrap();
    seen.hammer_health.push(
        seen.hammer_contact_bots
            .iter()
            .map(|id| health[id])
            .collect(),
    );
}

#[test]
#[ignore = "requires a prepared retail 104319 Practice Range"]
fn prepared_rocket_hammer_reduces_two_bots_health_once_per_swing() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let mut seen = InputObservation::default();
    let result = observe_prepared_actor_input(
        &mut scene,
        crate::game_heroes::REINHARDT,
        &mut seen,
        &[
            ("idle", 30, 0, 0),
            ("hammer contact", 1, 0, FIRE),
            ("follow through", 65, 0, 0),
        ],
    );
    let fault = seen.script_fault.as_ref().map(|v| v.error.to_string());
    let mut ledger = seen.hammer_health.clone();
    ledger.dedup();
    println!("Hammer room result {result:?}, fault {fault:?}, bot health {ledger:?}");
    assert!(result.is_ok(), "{result:?} {fault:?}");
    let (first, last) = (ledger.first().unwrap(), ledger.last().unwrap());
    assert_eq!(
        [
            first[0] - last[0],
            first[1] - last[1],
            first[2] - last[2],
            first[3] - last[3]
        ],
        serde_json::from_value::<[f64; 4]>(contract()["expected"]["hammer_health_loss"].clone())
            .unwrap()
    );
    assert!(seen.owner_delta_ack);
}

#[test]
#[ignore = "requires a prepared retail 104319 Practice Range"]
fn prepared_next_hammer_swing_can_damage_the_same_bodies_again() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let mut seen = InputObservation::default();
    let phases: &[InputPhase] = &[
        ("idle", 30, 0, 0),
        ("hammer contact", 1, 0, FIRE),
        ("follow through", 62, 0, 0),
        ("hammer contact", 1, 0, FIRE),
        ("follow through", 65, 0, 0),
    ];
    let result =
        observe_prepared_actor_input(&mut scene, crate::game_heroes::REINHARDT, &mut seen, phases);
    let fault = seen.script_fault.as_ref().map(|f| f.error.to_string());
    assert!(result.is_ok(), "{result:?} {fault:?}");
    assert_eq!(seen.hammer_sweeps.len(), 2);
    let mut ledger = seen.hammer_health;
    ledger.dedup();
    println!("Two hammer swings with the same bot bodies: {ledger:?}");
    let first = ledger.first().unwrap();
    let last = ledger.last().unwrap();
    let loss: [f64; 4] =
        serde_json::from_value(contract()["expected"]["hammer_health_loss"].clone()).unwrap();
    for i in 0..4 {
        assert_eq!(first[i] - last[i], 2. * loss[i]);
    }
    assert!(seen.owner_delta_ack);
}

#[test]
#[ignore = "requires a prepared retail 104319 Practice Range"]
fn prepared_hammer_kills_both_bots_and_accepts_a_fourth_attack() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let mut seen = InputObservation::default();
    let phases: &[InputPhase] = &[
        ("idle", 30, 0, 0),
        ("hammer contact", 1, 0, FIRE),
        ("recovery", 62, 0, 0),
        ("hammer contact", 1, 0, FIRE),
        ("recovery", 62, 0, 0),
        ("hammer contact", 1, 0, FIRE),
        ("recovery", 62, 0, 0),
        ("fourth attack", 1, 0, FIRE),
        ("follow through", 65, 0, 0),
    ];
    let result =
        observe_prepared_actor_input(&mut scene, crate::game_heroes::REINHARDT, &mut seen, phases);
    assert!(
        result.is_ok(),
        "{result:?} {:?}",
        seen.script_fault.as_ref().map(|f| &f.error)
    );
    let mut ledger = seen.hammer_health;
    ledger.dedup();
    println!(
        "Four hammer presses: {:?}, bot health {ledger:?}",
        seen.hammer_sweeps
    );
    let expected: Vec<f64> =
        serde_json::from_value(contract()["expected"]["hammer_lethal_health"].clone()).unwrap();
    assert_eq!(
        ledger.iter().map(|row| row[0]).collect::<Vec<_>>(),
        expected
    );
    assert!(
        ledger
            .iter()
            .all(|row| row[1] == row[0] && row[2..] == ledger[0][2..])
    );
    assert_eq!(seen.hammer_sweeps.len(), 4);
    assert!(seen.owner_delta_ack);
}

#[test]
#[ignore = "requires a prepared retail 104319 Practice Range"]
fn prepared_fire_strike_cooldown_and_hammer_recovery() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let mut seen = InputObservation::default();
    let phases: &[InputPhase] = &[
        ("idle", 30, 0, 0),
        ("cast", 6, 0, 16),
        ("wind-up", 72, 0, 0),
        ("premature cast", 6, 0, 16),
        ("release", 10, 0, 0),
        ("hammer after E", 90, 0, FIRE),
        ("cooldown", 325, 0, 0),
        ("second cast", 6, 0, 16),
        ("release", 90, 0, 0),
    ];
    let result =
        observe_prepared_actor_input(&mut scene, crate::game_heroes::REINHARDT, &mut seen, phases);
    let fault = seen.script_fault.as_ref().map(|f| f.error.to_string());
    println!(
        "Fire Strike {result:?}, volleys {:?}, hammer {:?}, fault {fault:?}",
        seen.fire_volleys, seen.hammer_sweeps
    );
    assert!(result.is_ok(), "{result:?}, {fault:?}");
    assert_eq!(
        seen.fire_volleys.len() as u64,
        contract()["expected"]["accepted_volleys"].as_u64().unwrap()
    );
    let interval = seen.fire_volleys[1].1 - seen.fire_volleys[0].1;
    assert!(
        interval
            >= contract()["expected"]["minimum_cast_interval_ms"]
                .as_u64()
                .unwrap()
    );
    assert!(
        seen.hammer_sweep_phases
            .iter()
            .any(|(phase, _)| *phase == "hammer after E")
    );
    assert!(seen.owner_delta_ack);
}

#[test]
#[ignore = "requires a prepared retail 104319 Practice Range"]
fn prepared_fire_strike_spawns_pierces_bots_and_reaches_owner() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let mut seen = InputObservation::default();
    let result = observe_prepared_actor_input(
        &mut scene,
        crate::game_heroes::REINHARDT,
        &mut seen,
        &[
            ("idle", 25, 0, 0),
            ("fire contact", 7, 0, 16),
            ("flight", 125, 0, 0),
        ],
    );
    let mut ledger = seen.hammer_health.clone();
    ledger.dedup();
    let fault = seen.script_fault.as_ref().map(|f| f.error.to_string());
    println!(
        "Fire Strike room {result:?}, {fault:?}, shot reports {}, owner launch {}, health {ledger:?}",
        seen.server_fire_shots, seen.owner_fire_presented
    );
    assert!(result.is_ok(), "{result:?} {fault:?}");
    assert_eq!(seen.server_fire_shots, 1);
    assert!(seen.owner_fire_presented);
    let (first, last) = (ledger.first().unwrap(), ledger.last().unwrap());
    assert_eq!(
        std::array::from_fn::<_, 4, _>(|i| first[i] - last[i]),
        serde_json::from_value::<[f64; 4]>(
            contract()["expected"]["fire_strike_health_loss"].clone()
        )
        .unwrap()
    );
}

#[test]
#[ignore = "requires a prepared retail 104319 Practice Range"]
fn prepared_charge_travels_from_input_and_releases_hammer() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let mut seen = InputObservation::default();
    let result = observe_prepared_actor_input(
        &mut scene,
        crate::game_heroes::REINHARDT,
        &mut seen,
        &[
            ("idle", 30, 0, 0),
            ("charge", 8, 0, 8),
            ("travel", 265, 0, 0),
            ("after charge", 95, 0, FIRE),
        ],
    );
    let fault = seen.script_fault.as_ref().map(|f| f.error.to_string());
    let distance: f64 = seen
        .charge_positions
        .windows(2)
        .map(|pair| {
            let a = pair[0].1;
            let b = pair[1].1;
            (a[0] - b[0]).hypot(a[2] - b[2])
        })
        .sum();
    println!(
        "Charge {result:?}, {fault:?}, distance {distance:.3}, frames {}, retired {:?}, held states {:?}, hammer {:?}",
        seen.charge_positions.len(),
        seen.retired_equipment,
        seen.reinhardt_states,
        seen.hammer_sweeps
    );
    assert!(result.is_ok(), "{result:?}, {fault:?}");
    assert!(distance > 1.);
    assert!(!seen.retired_equipment.contains(&0x007d));
    assert!(
        seen.hammer_sweep_phases
            .iter()
            .any(|(phase, _)| *phase == "after charge")
    );
}

#[test]
#[ignore = "requires a prepared retail 104319 Practice Range"]
fn prepared_charge_through_a_bot_leaves_the_room_and_hammer_operational() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let mut seen = InputObservation::default();
    let phases: &[InputPhase] = &[
        ("face range wall", 30, 0, 0),
        ("charge contact", 8, 0, 8),
        ("towards wall", 230, 0, 0),
        ("after wall", 95, 0, FIRE),
        ("cooldown", 620, 0, 0),
        ("second drive", 8, 0, 8),
        ("drive recovery", 240, 0, 0),
    ];
    let result =
        observe_prepared_actor_input(&mut scene, crate::game_heroes::REINHARDT, &mut seen, phases);
    let fault = seen.script_fault.as_ref().map(|f| f.error.to_string());
    let mut health = seen.hammer_health;
    health.dedup();
    println!(
        "Charge into positioned enemy: {result:?}, {fault:?}, health {health:?}, wall {:?}, impact {:?}, retired {:?}, hammer {:?}",
        seen.charge_wall, seen.charge_wall_impact, seen.retired_equipment, seen.hammer_sweeps
    );
    assert!(result.is_ok(), "{result:?} {fault:?}");
    assert!(seen.owner_delta_ack);
    assert_eq!(
        seen.charge_drive_starts.len() as u64,
        contract()["expected"]["charge_casts_after_contact"]
    );
    assert!(
        !seen.retired_equipment.contains(&0x007d),
        "the next cast needs its mounted root"
    );
    assert!(
        seen.hammer_sweep_phases
            .iter()
            .any(|(phase, _)| *phase == "after wall")
    );
}

#[test]
#[ignore = "requires a prepared retail 104319 Practice Range"]
fn prepared_charge_stops_on_a_range_wall_and_hands_back_the_weapon() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let mut seen = InputObservation::default();
    let phases: &[InputPhase] = &[
        ("face range wall", 30, 0, 0),
        ("charge", 8, 0, 8),
        ("towards wall", 230, 0, 0),
        ("after wall", 95, 0, FIRE),
    ];
    let result =
        observe_prepared_actor_input(&mut scene, crate::game_heroes::REINHARDT, &mut seen, phases);
    let fault = seen.script_fault.as_ref().map(|f| f.error.to_string());
    assert!(result.is_ok(), "{result:?} {fault:?}");
    let (_, wall_distance) = seen.charge_wall.unwrap();
    let (impact, dot) = seen
        .charge_wall_impact
        .expect("the mover must contact the selected wall");
    let (start, a) = seen.charge_positions.first().copied().unwrap();
    let (end, b) = seen.charge_positions.last().copied().unwrap();
    let displacement = (a[0] - b[0]).hypot(a[2] - b[2]);
    println!(
        "Charge wall {wall_distance:.3} m, body travelled {displacement:.3} m at ticks {start}..{end}, contact {impact} at cosine {dot:.3}"
    );
    assert!(start < impact && impact.abs_diff(end) <= 3);
    assert!(displacement > 1.0 && displacement <= wall_distance);
    assert!(seen.owner_delta_ack && !seen.retired_equipment.contains(&0x007d));
    assert!(
        seen.hammer_sweep_phases
            .iter()
            .any(|(phase, _)| *phase == "after wall")
    );
}

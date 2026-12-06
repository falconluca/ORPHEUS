use super::*;
use crate::game_clock::TICK_PERIOD;

#[test]
#[ignore = "requires the prepared build 104319 Practice Range"]
fn prepared_pin_carries_one_enemy_to_wall_then_releases_weapons() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let contract: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/charge-and-controlled-projectiles-v1.json"
    ))
    .unwrap();
    let impact = assets.graphs().graph(0x7d).unwrap().node(30).unwrap();
    assert_eq!(impact.class, "STUStatescriptStateModifyHealth");
    assert_eq!(
        impact.field("m_modifyHealth.m_amount.m_value").and_then(|v| v.as_f64()),
        contract["charge"]["impact_damage"].as_f64()
    );
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let viewer = PlayerAppearance {
        entity: OWNER,
        slot: 0,
        team: 0,
        card: &PlayerCard::default(),
    };
    let mut egress = GameEgress::default();
    let hero = scene.heroes().find_hero("Reinhardt").unwrap().guid;
    let (mut world, id, mut tick) = select_practice_hero(&mut scene, &viewer, hero, &mut egress);
    let start = scene
        .simulation()
        .player_body(id)
        .unwrap()
        .mover
        .pose()
        .position;
    let target = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|b| b.spawn.team == 1 && b.spawn.route.is_empty())
        .unwrap()
        .entity;
    let (yaw, wall) = (0..64)
        .map(|i| i * 1024)
        .find_map(|yaw| {
            let direction = crate::game_hitscan::direction_for_angles(yaw, 0);
            let (_, q) = scene.bot_simulation();
            let wall = q
                .combat_wall([start[0], start[1] + 1.3, start[2]], direction, 18.)
                .ok()??;
            ((7.0..=16.).contains(&wall.distance)
                && wall.normal[1].abs() < 0.08
                && (wall.normal[0] * direction[0] + wall.normal[2] * direction[2]).abs() > 0.85)
                .then_some((yaw, wall.distance))
        })
        .unwrap();
    let direction = crate::game_hitscan::direction_for_angles(yaw, 0);
    let initial = crate::static_ray::along(
        start,
        direction,
        contract["charge"]["initial_victim_distance"]
            .as_f64()
            .unwrap(),
    );
    scene.simulation_mut().body_mut(target).unwrap().position = initial;
    let hammer_target = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|b| b.entity != target && b.spawn.team == 1 && b.spawn.route.is_empty())
        .unwrap()
        .entity;
    let mut travel = 0.0_f64;
    let starting_hp = contract["charge"]["victim_health"].as_f64().unwrap();
    let mut preimpact_hp = starting_hp;
    let mut impact_at = None;
    let mut landed = false;
    let mut swings = false;
    let mut carry_pose = false;
    let mut launches = 0;
    let mut runs = 0;
    let mut running = false;
    for step in 0..1010 {
        tick += 1;
        let buttons = match step {
            65..=67 | 900..=902 => 8,
            320..=390 => FIRE,
            420..=424 => 16,
            _ => 0,
        };
        let look = if step >= 285 {
            (yaw + 32768) & 65535
        } else {
            yaw
        };
        if step == 310 {
            let player = scene
                .simulation()
                .player_body(id)
                .unwrap()
                .mover
                .pose()
                .position;
            let near = crate::static_ray::along(
                player,
                crate::game_hitscan::direction_for_angles(look, 0),
                1.8,
            );
            scene
                .simulation_mut()
                .body_mut(hammer_target)
                .unwrap()
                .position = near;
        }
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        world.queue_commands(
            tick,
            &[Command {
                frame: tick,
                yaw: look,
                buttons,
                ..Default::default()
            }],
        );
        world
            .advance_input(&mut scene, &viewer, RETAIL_QUANTA, 16)
            .unwrap();
        let (room, q) = scene.bot_simulation();
        room.finish_tick(&q, tick, tick * TICK_PERIOD).unwrap();
        if step >= 420 {
            launches += room
                .take_player_projectile_launches(id)
                .unwrap_or_default()
                .len();
        }
        if (90..210).contains(&step) {
            carry_pose |= room.enemy_projections().unwrap().any(|p| {
                p.snapshot.entity == target
                    && p.snapshot.instances.values().any(|inst| {
                        inst.graph == 0x83 && inst.states.get(&6).is_some_and(|s| s.active)
                    })
            });
        }
        if let Some(bot) = room
            .bodies()
            .unwrap()
            .find(|b| step < 300 && b.entity == target)
        {
            let dx = bot.position[0] - initial[0];
            let dz = bot.position[2] - initial[2];
            travel = travel.max(dx * direction[0] + dz * direction[2]);
            landed |= bot.dead;
            let hp = room.body_healths().unwrap()[&target];
            if step >= 90 && travel < wall - 5.0 && !bot.dead {
                preimpact_hp = preimpact_hp.min(hp);
            }
            if bot.dead && impact_at.is_none() {
                impact_at = Some((step, travel, hp));
            }
        }
        let body = room.player_body(id).unwrap();
        let snap = body.runtime.as_ref().unwrap().snapshot().unwrap();
        let root = snap
            .instances
            .values()
            .find(|inst| inst.graph == 0x7d)
            .unwrap();
        let active = root.states.get(&3).is_some_and(|v| v.active);
        runs += usize::from(active && !running);
        running = active;
        if (320..390).contains(&step) {
            swings |= room.body_healths().unwrap()[&hammer_target] < starting_hp;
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
        assert!(
            world.owner_script_fault.is_none(),
            "owner script stopped at {step}"
        );
    }
    eprintln!(
        "wall {wall:.2}, carried {travel:.2}, HP before impact {preimpact_hp}, wall impact {impact_at:?}, recipient effect {carry_pose}, hammer damage {swings}, fire strikes {launches}, drives {runs}"
    );
    assert!(
        travel > wall - 6.0
            && landed
            && carry_pose
            && preimpact_hp == starting_hp
            && swings
            && launches > 0
            && runs as u64
                == contract["charge"]["require_distinct_activations"]
                    .as_u64()
                    .unwrap()
    );
}

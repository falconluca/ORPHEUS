use super::*;
use crate::game_clock::TICK_PERIOD;

#[test]
#[ignore = "requires the build 104319 Practice Range and D.Va's two authored forms"]
fn prepared_stationary_self_destruct_ejects_and_detonates_once() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/dva-self-destruct-v1.json"
    ))
    .unwrap();
    let asset = |key: &str| crate::accounts::parse_guid(case[key].as_str().unwrap()).unwrap();
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let viewer = PlayerAppearance {
        entity: OWNER,
        slot: 0,
        team: 0,
        card: &PlayerCard::default(),
    };
    let hero = scene
        .heroes()
        .find_hero(case["hero"].as_str().unwrap())
        .unwrap()
        .guid;
    let mut egress = GameEgress::default();
    let (mut world, first, mut tick) = select_practice_hero(&mut scene, &viewer, hero, &mut egress);
    let (target, position) = scene
        .simulation()
        .bodies()
        .unwrap()
        .find(|b| b.spawn.team == 1 && b.spawn.route.is_empty())
        .map(|b| (b.entity, b.position))
        .unwrap();
    let [x, y, z] = position;
    let mech = asset("mech");
    let pilot = asset("pilot");
    let pose = scene
        .player_spawn_mover_at(
            mech,
            0,
            [x, y, z + case["target_distance"].as_f64().unwrap()],
            0x8000,
        )
        .unwrap();
    scene.simulation_mut().player_body_mut(first).unwrap().mover = pose;
    let mut accepted_at = None;
    let mut retired_at = None;
    let mut bomb_ids = std::collections::BTreeSet::new();
    let mut damaged = Vec::new();
    let mut previous = scene.simulation().body_healths().unwrap()[&target];
    let mut pilot_shots = 0;
    let mut returned = false;
    let mut pilot_charge = 0.0_f64;
    let mut blast_actions = std::collections::BTreeSet::new();
    for elapsed in 0..720 {
        tick += 1;
        if elapsed == 70 {
            scene
                .simulation_mut()
                .player_body_mut(first)
                .unwrap()
                .runtime
                .as_mut()
                .unwrap()
                .set_ult_charge_percent(100.0)
                .unwrap();
        }
        let buttons = match elapsed {
            45..=47 | 95..=108 | 390..=396 => 0x20,
            325..=360 => FIRE,
            _ => 0,
        };
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        let command = Command {
            frame: tick,
            yaw: 0,
            buttons,
            ..Default::default()
        };
        world.queue_commands(tick, &[command]);
        if elapsed == 95 {
            world.queue_commands(tick, &[command]);
        }
        world
            .advance_input(&mut scene, &viewer, RETAIL_QUANTA, 16)
            .unwrap();
        world
            .advance_body_swap(&mut scene, &viewer, tick, RETAIL_QUANTA, tick * TICK_PERIOD)
            .unwrap();
        let (room, queries) = scene.bot_simulation();
        room.finish_tick(&queries, tick, tick * TICK_PERIOD)
            .unwrap();
        let state = scene.simulation().player_body_by_owner(OWNER).unwrap();
        if state.body_template == pilot {
            assert!(elapsed >= 95, "uncharged input ejected the pilot");
            assert_eq!(
                state.vitals().unwrap().maximum(),
                case["expected_pilot_health"].as_f64().unwrap()
            );
            accepted_at.get_or_insert(tick);
            if elapsed > 300 {
                pilot_charge =
                    pilot_charge.max(state.runtime.as_ref().unwrap().ult_charge_percent());
            }
        } else {
            assert_eq!(state.body_template, mech);
            if accepted_at.is_some() {
                assert!(
                    elapsed >= 390,
                    "the pilot automatically re-entered a mech at {elapsed}"
                );
                returned = true;
            }
        }
        if (325..=375).contains(&elapsed) {
            pilot_shots += world.take_hitscan(scene.simulation_mut()).len()
                + world
                    .take_projectile_launches(scene.simulation_mut())
                    .map_or(0, |(_, flights)| flights.len());
        }
        // The room retires a lethally hit training bot on the blast tick.
        let current = scene
            .simulation()
            .body_healths()
            .unwrap()
            .get(&target)
            .copied()
            .unwrap_or(0.0);
        if current < previous {
            damaged.push((tick, previous - current));
        }
        previous = current;
        let active: Vec<_> = scene
            .simulation()
            .initial_creates()
            .unwrap()
            .into_iter()
            .filter(|u| matches!(&u.operation, Some(Operation::Create(c)) if c.definition == mech))
            .map(|u| u.entity)
            .collect();
        assert!(active.len() <= 1);
        if active.is_empty() && !bomb_ids.is_empty() {
            retired_at.get_or_insert(tick);
        }
        bomb_ids.extend(active);
        for view in scene
            .enemy_projections()
            .unwrap()
            .filter(|v| bomb_ids.contains(&v.snapshot.entity))
        {
            for action in &view.snapshot.frame_actions {
                let call = &action.callout;
                let inst = &view.snapshot.instances[&call.instance];
                let graph = view.encoder.graphs.graph(inst.graph).unwrap();
                if graph
                    .node(call.position)
                    .and_then(|n| n.fields.get("m_effect"))
                    .and_then(|f| f.get("m_effect"))
                    .and_then(Json::as_str)
                    == Some("0x0300000000001703")
                {
                    blast_actions.insert((view.snapshot.entity, call.serial));
                }
            }
        }
        world.present(&scene, tick).unwrap();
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
            "at {elapsed}: {:?}",
            world.owner_script_fault.as_ref().map(|f| &f.error)
        );
    }
    eprintln!(
        "D.Va ejected {accepted_at:?}, detached {bomb_ids:?}, retired {retired_at:?}, damage {damaged:?}, pilot shots {pilot_shots}, Call Mech {pilot_charge}% returned {returned}"
    );
    let cast = accepted_at.expect("Self-Destruct must transfer possession to the pilot");
    assert_eq!(bomb_ids.len(), case["casts"].as_u64().unwrap() as usize);
    let blast = cast + case["fuse_ticks"].as_u64().unwrap() as u32;
    assert_eq!(retired_at, Some(blast));
    assert_eq!(
        damaged
            .iter()
            .filter(|(at, _)| *at <= blast + 60)
            .map(|(at, _)| *at)
            .collect::<Vec<_>>(),
        [blast]
    );
    assert!(pilot_shots > 0, "pilot Light Gun must fire after ejecting");
    assert_eq!(
        blast_actions.len(),
        1,
        "the detached observer must receive a single stock blast action"
    );
    assert!(
        returned,
        "Call Mech must become available after the explosion"
    );
}

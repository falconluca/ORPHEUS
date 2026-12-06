use super::*;

struct TimedWorld {
    source: u32,
    source_alive: bool,
    frame_start_ms: u64,
    changes: Vec<(u64, Option<u32>, u32, f64)>,
}

impl World for TimedWorld {
    fn entity_variable(&mut self, _: u32, _: u32) -> Option<Value> {
        None
    }

    fn position(&mut self, _: u32) -> Option<[f64; 3]> {
        None
    }

    fn admits_generic_player_runtime(&self, _: Site) -> bool {
        true
    }

    fn entity_exists(&self, entity: u32) -> Option<bool> {
        Some(entity != self.source || self.source_alive)
    }

    fn queue_modify_health_from(
        &mut self,
        _: Site,
        instigator: Option<u32>,
        target: u32,
        delta: f64,
        _: Option<[f64; 3]>,
        _: Option<u64>,
        _: HitTags,
    ) -> bool {
        self.changes
            .push((self.frame_start_ms, instigator, target, delta));
        true
    }
}

#[test]
fn timed_health_keeps_its_instigator_and_duration_after_the_source_retires() {
    let fixture: Json = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/script-timed-health-instigator-v1.json"
    )))
    .unwrap();
    let input = &fixture["input"];
    let expected = &fixture["expected"];
    let recipient = input["recipient"].as_u64().unwrap() as u32;
    let instigator = input["instigator"].as_u64().unwrap() as u32;
    let source = input["source"].as_u64().unwrap() as u32;
    let retire_at = input["source_retirement_frame"].as_u64().unwrap() as u32;
    let authored = graph(
        0x4401,
        vec![
            node(
                0,
                "STUStatescriptEntry",
                None,
                json!({"m_outPlug":plug(&[(1, "m_beginPlug")], &[])}),
            ),
            node(
                1,
                "STU_85124386",
                Some(0),
                json!({
                    "m_source":{"$":"STU_111DA905", "m_81A364DE":var(40, false)},
                    "m_B049E822":var(18779, false),
                    "m_subgraphPlug":plug(&[(2, "m_beginPlug")], &[1])
                }),
            ),
            node(
                2,
                "STUStatescriptStateModifyHealth",
                Some(1),
                json!({
                    "m_DD792FF0":3, "m_8B707686":1, "m_7B2B3F5C":0,
                    "m_95F1FB0B":{"$":"STUConfigVarFloat", "m_value":input["period_seconds"]},
                    "m_modifyHealth":{
                        "$":"STUStatescriptModifyHealth", "m_93CDFD2F":1,
                        "m_amount":{"$":"STUConfigVarFloat", "m_value":input["amount"]},
                        "m_instigator":var(8049, false)
                    },
                    "m_onFinishedPlug":plug(&[(3, "m_inPlug")], &[])
                }),
            ),
            node(
                3,
                "STUStatescriptActionSetVar",
                None,
                json!({"m_out_Var":var(77, true), "m_value":true}),
            ),
        ],
        json!([1, 2]),
        json!([0]),
    );
    let mut root = Root::new(1, 0x4401);
    root.variables.insert(40, Value::Entity(source));
    root.variables.insert(8049, Value::Entity(instigator));
    let mut world = TimedWorld {
        source,
        source_alive: true,
        frame_start_ms: 0,
        changes: Vec::new(),
    };
    let mut component = Component::start(
        Arc::new(store(vec![authored])),
        recipient,
        Variables::new(),
        vec![root],
        0,
        &mut world,
        MAX_INIT_WORK,
    )
    .unwrap();
    let mut first_callback_frame = None;
    let mut last_callback_frame = None;
    for frame in 1..=input["observe_frames"].as_u64().unwrap() as u32 {
        world.frame_start_ms = u64::from(frame) * crate::script_runtime::FRAME_MS;
        world.source_alive = frame < retire_at;
        let previous = world.changes.len();
        component.advance_frame(frame, &mut world).unwrap();
        if world.changes.len() > previous {
            // advance_frame processes the whole frame, including events after
            // its start. The host callback has no separate clock argument.
            let window = (world.frame_start_ms, component.now_ms());
            first_callback_frame.get_or_insert(window);
            last_callback_frame = Some(window);
        }
    }
    assert!(!world.changes.is_empty());
    assert!(world.changes.iter().all(|&(_, credit, target, delta)| {
        credit == Some(instigator) && target == recipient && delta < 0.0
    }));
    let total: f64 = world.changes.iter().map(|change| -change.3).sum();
    assert!(
        (total - expected["total_damage"].as_f64().unwrap()).abs() < 0.001,
        "{total}"
    );
    eprintln!(
        "timed health total={total}, first callback frame={first_callback_frame:?}, last callback frame={last_callback_frame:?}"
    );
    let last = last_callback_frame.unwrap();
    assert_eq!(
        last.0,
        expected["last_callback_frame_start_ms"].as_u64().unwrap()
    );
    assert_eq!(
        last.1,
        expected["last_callback_frame_end_ms"].as_u64().unwrap()
    );
    assert!(
        (last.0..=last.1).contains(&expected["duration_ms"].as_u64().unwrap()),
        "last callback frame {last:?} must contain the authored expiry"
    );
    assert!(
        world
            .changes
            .iter()
            .any(|change| change.0 > u64::from(retire_at) * 16)
    );
    let snapshot = component.snapshot().unwrap();
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    assert_eq!(
        snapshot.instances[&1].variables.get(&18779),
        Some(&Value::Entity(source))
    );
    assert_eq!(snapshot.variables.get(&77), Some(&Value::Bool(true)));
    assert!(!snapshot.instances[&1].states[&1].active);
}

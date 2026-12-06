use super::*;

const ENTER: u64 = 0x0240_0000_0000_8231;

fn lifecycle_fixture() -> Json {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/script-logical-input-owner-lifecycle-v1.json"
    )))
    .unwrap()
}

#[test]
fn logical_button_buffer_keeps_its_original_input_owner_after_rebinding() {
    const BINDING: u32 = 71;
    const PRESSED: u32 = 72;
    let fixture = lifecycle_fixture();
    let input = &fixture["input"]["buffered_input"];
    let graph_index = u32::try_from(input["graph"].as_u64().unwrap()).unwrap();
    let body = u32::try_from(input["body"].as_u64().unwrap()).unwrap();
    let button = input["button"].as_i64().unwrap();
    let new_button = input["new_button"].as_i64().unwrap();
    let command_mask = u32::try_from(input["command_mask"].as_u64().unwrap()).unwrap();
    let buffer_seconds = input["buffer_ms"].as_f64().unwrap() / 1000.0;
    let mut listener = node(
        1,
        "STUStatescriptStateLogicalButton",
        Some(0),
        json!({
            "m_logicalButton":var(BINDING,true),
            "m_246438AD":{"$":"STUConfigVarFloat","m_value":buffer_seconds},
            "m_onGoingDownPlug":plug(&[(3,"m_inPlug")],&[]),
            "m_80AF45FB":plug(&[(2,"m_beginPlug")],&[1])
        }),
    );
    listener["server_only"] = json!(true);
    let mut scale = node(2, "AuthoredBufferedScale", Some(1), json!({"factor":0.5}));
    scale["state_behavior"] = json!("movement_scale");
    scale["server_only"] = json!(true);
    let mut model = graph(
        graph_index,
        vec![
            node(
                0,
                "STUStatescriptEntryGameMessage",
                None,
                json!({
                    "m_gameMessage":{"m_gameMessage":format!("0x{ENTER:016X}")},
                    "m_outPlug":plug(&[(1,"m_beginPlug")],&[])
                }),
            ),
            listener,
            scale,
            node(
                3,
                "STUStatescriptActionSetVar",
                None,
                json!({"m_out_Var":var(PRESSED,true),"m_value":true}),
            ),
        ],
        json!([1, 2]),
        json!([0]),
    );
    model["fields"]["m_680A2CB2"] = json!([0]);
    let graphs = Arc::new(store(vec![model]));
    for (binding, expected, rebind_active) in [
        (button, true, false),
        (new_button, false, false),
        (button, true, true),
    ] {
        let mut component = Component::start(
            Arc::clone(&graphs),
            body,
            Variables::from([(BINDING, Value::Integer(button))]),
            vec![Root::new(1, graph_index)],
            0,
            &mut EmptyWorld,
            MAX_INIT_WORK,
        )
        .unwrap();
        component
            .advance_command(
                Command {
                    frame: 1,
                    buttons: command_mask,
                    ..Command::default()
                },
                &mut EmptyWorld,
            )
            .unwrap();
        component
            .advance_command(
                Command {
                    frame: 2,
                    ..Command::default()
                },
                &mut EmptyWorld,
            )
            .unwrap();
        assert!(component.machine.held_buttons.is_empty());
        component
            .set_entity_variable(BINDING, Value::Integer(binding), &mut EmptyWorld)
            .unwrap();
        assert_eq!(
            component.queue_message(1, ENTER, Variables::new()).unwrap(),
            1
        );
        component.run_now(&mut EmptyWorld).unwrap();
        let snapshot = component.snapshot().unwrap();
        assert_eq!(
            snapshot.instances[&1].states[&0].kind,
            StateKind::LogicalButton { down: expected }
        );
        assert_eq!(
            snapshot.variables.get(&PRESSED),
            expected.then_some(&Value::Bool(true)),
            "binding {binding}"
        );
        assert_eq!(
            snapshot.instances[&1]
                .states
                .get(&1)
                .is_some_and(|state| state.active),
            expected
        );
        assert_eq!(
            component
                .movement_modifiers(&mut EmptyWorld)
                .unwrap()
                .unwrap()
                .len(),
            usize::from(expected)
        );
        if rebind_active {
            component
                .set_entity_variable(BINDING, Value::Integer(new_button), &mut EmptyWorld)
                .unwrap();
            component.run_now(&mut EmptyWorld).unwrap();
            let states = &component.snapshot().unwrap().instances[&1].states;
            assert_eq!(states[&0].kind, StateKind::LogicalButton { down: false });
            assert!(states[&0].buffered_press.is_none());
            assert!(!states[&1].active);
            assert!(
                !component
                    .machine
                    .queues
                    .iter(1)
                    .any(|(_, event)| { matches!(event, Event::Timer(0, 1)) })
            );
        }
        component.advance_frame(3, &mut EmptyWorld).unwrap();
        assert_eq!(
            component.snapshot().unwrap().instances[&1].states[&0].kind,
            StateKind::LogicalButton { down: false }
        );
        assert!(
            component
                .movement_modifiers(&mut EmptyWorld)
                .unwrap()
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn active_logical_button_rebinding_reconciles_the_held_branch() {
    const BINDING: u32 = 71;
    const EDGE: u32 = 72;

    let fixture = lifecycle_fixture();
    let input = &fixture["input"]["live_rebinding"];
    let graph_index = u32::try_from(input["graph"].as_u64().unwrap()).unwrap();
    let body = u32::try_from(input["body"].as_u64().unwrap()).unwrap();
    let mark_edge = |position, held| {
        node(
            position,
            "STUStatescriptActionSetVar",
            None,
            json!({"m_out_Var": var(EDGE, true), "m_value": held}),
        )
    };
    let mut listener = node(
        1,
        "STUStatescriptStateLogicalButton",
        Some(0),
        json!({
            "m_logicalButton": var(BINDING, true),
            "m_onGoingDownPlug": plug(&[(3, "m_inPlug")], &[]),
            "m_onComingUpPlug": plug(&[(4, "m_inPlug")], &[]),
            "m_80AF45FB": plug(&[(2, "m_beginPlug")], &[1]),
        }),
    );
    listener["server_only"] = json!(true);
    let mut scale = node(2, "AuthoredReboundScale", Some(1), json!({"factor": 0.5}));
    scale["state_behavior"] = json!("movement_scale");
    scale["server_only"] = json!(true);
    let mut model = graph(
        graph_index,
        vec![
            node(
                0,
                "STUStatescriptEntry",
                None,
                json!({"m_outPlug": plug(&[(1, "m_beginPlug")], &[])}),
            ),
            listener,
            scale,
            mark_edge(3, true),
            mark_edge(4, false),
        ],
        json!([1, 2]),
        json!([0]),
    );
    model["fields"]["m_680A2CB2"] = json!([0]);
    let mut component = Component::start(
        Arc::new(store(vec![model])),
        body,
        Variables::from([
            (
                BINDING,
                Value::Integer(input["initial_button"].as_i64().unwrap()),
            ),
            (EDGE, Value::Bool(false)),
        ]),
        vec![Root::new(1, graph_index)],
        0,
        &mut EmptyWorld,
        MAX_INIT_WORK,
    )
    .unwrap();
    for (index, step) in input["steps"].as_array().unwrap().iter().enumerate() {
        if let Some(binding) = step["binding"].as_i64() {
            component
                .set_entity_variable(BINDING, Value::Integer(binding), &mut EmptyWorld)
                .unwrap();
            component.run_now(&mut EmptyWorld).unwrap();
        } else {
            component
                .advance_command(
                    Command {
                        frame: u32::try_from(step["frame"].as_u64().unwrap()).unwrap(),
                        buttons: u32::try_from(step["buttons"].as_u64().unwrap()).unwrap(),
                        ..Command::default()
                    },
                    &mut EmptyWorld,
                )
                .unwrap();
        }
        let held = step["held"].as_bool().unwrap();
        let snapshot = component.snapshot().unwrap();
        let states = &snapshot.instances[&1].states;
        assert_eq!(
            states[&0].kind,
            StateKind::LogicalButton { down: held },
            "step {index}"
        );
        assert_eq!(snapshot.variables[&EDGE], Value::Bool(held), "step {index}");
        assert_eq!(states[&1].active, held, "step {index}");
        assert_eq!(
            u64::from(states[&1].activation),
            step["held_starts"].as_u64().unwrap(),
            "step {index}"
        );
        assert_eq!(
            component
                .movement_modifiers(&mut EmptyWorld)
                .unwrap()
                .unwrap()
                .len(),
            usize::from(held),
            "step {index}"
        );
    }
    assert!(component.machine.held_buttons.is_empty());
    component.debug_end_state(1, 0, &mut EmptyWorld).unwrap();
    assert!(
        !component
            .machine
            .watchers
            .contains_key(&VarKey::Entity(BINDING))
    );
}

#[test]
fn authored_held_input_registers_without_legacy_graph_metadata_and_releases_owned_states() {
    const EDGE: u32 = 73;
    let fixture = lifecycle_fixture();
    let input = &fixture["input"]["authored_input"];
    let graph_index = u32::try_from(input["graph"].as_u64().unwrap()).unwrap();
    let body = u32::try_from(input["body"].as_u64().unwrap()).unwrap();
    let command_mask = u32::try_from(input["command_mask"].as_u64().unwrap()).unwrap();
    let mut listener = node(
        1,
        "AuthoredHeldInput",
        Some(0),
        json!({
            "button":input["button"],
            "held_states":[1,3],
            "idle_states":[2],
            "on_press":plug(&[(4,"m_inPlug")],&[]),
            "on_release":plug(&[(5,"m_inPlug")],&[])
        }),
    );
    listener["state_behavior"] = json!("held_input");
    listener["server_only"] = json!(true);
    let mut scale = node(
        2,
        "AuthoredHeldScale",
        Some(1),
        json!({"factor":input["held_scale"]}),
    );
    scale["state_behavior"] = json!("movement_scale");
    scale["server_only"] = json!(true);
    let mut idle = node(
        3,
        "AuthoredIdle",
        Some(2),
        json!({"factor":input["idle_scale"]}),
    );
    idle["state_behavior"] = json!("movement_scale");
    idle["server_only"] = json!(true);
    let mut restart_peer = node(
        6,
        "AuthoredHeldEnd",
        Some(3),
        json!({"m_onEndPlug":plug(&[(2,"m_beginPlug")],&[])}),
    );
    restart_peer["state_behavior"] = json!("plain");
    restart_peer["server_only"] = json!(true);
    let setter = |position, value| {
        node(
            position,
            "STUStatescriptActionSetVar",
            None,
            json!({"m_out_Var":var(EDGE,true),"m_value":value}),
        )
    };
    let model = graph(
        graph_index,
        vec![
            node(
                0,
                "STUStatescriptEntry",
                None,
                json!({"m_outPlug":plug(&[(1,"m_beginPlug")],&[])}),
            ),
            listener,
            scale,
            idle,
            setter(4, true),
            setter(5, false),
            restart_peer,
        ],
        json!([1, 2, 3, 6]),
        json!([0]),
    );
    assert!(model["fields"].get("m_680A2CB2").is_none());
    let graphs = Arc::new(store(vec![model]));
    let mut component = Component::start(
        graphs,
        body,
        Variables::new(),
        vec![Root::new(1, graph_index)],
        0,
        &mut EmptyWorld,
        MAX_INIT_WORK,
    )
    .unwrap();
    let initial = &component.snapshot().unwrap().instances[&1].states;
    assert!(initial[&0].active && initial[&2].active);
    assert!(!initial.get(&1).is_some_and(|state| state.active));
    component
        .advance_command(
            Command {
                frame: 1,
                buttons: command_mask,
                ..Command::default()
            },
            &mut EmptyWorld,
        )
        .unwrap();
    let snapshot = component.snapshot().unwrap();
    assert_eq!(snapshot.variables[&EDGE], Value::Bool(true));
    assert!(snapshot.instances[&1].states[&1].active);
    assert!(!snapshot.instances[&1].states[&2].active);
    assert!(snapshot.instances[&1].states[&3].active);
    let held_activation = snapshot.instances[&1].states[&1].activation;
    assert_eq!(
        component
            .movement_modifiers(&mut EmptyWorld)
            .unwrap()
            .unwrap()
            .len(),
        1
    );
    component
        .advance_command(
            Command {
                frame: 2,
                buttons: command_mask,
                ..Command::default()
            },
            &mut EmptyWorld,
        )
        .unwrap();
    assert_eq!(
        component.snapshot().unwrap().instances[&1].states[&1].activation,
        held_activation
    );
    component
        .advance_command(
            Command {
                frame: 3,
                ..Command::default()
            },
            &mut EmptyWorld,
        )
        .unwrap();
    let snapshot = component.snapshot().unwrap();
    assert_eq!(snapshot.variables[&EDGE], Value::Bool(false));
    assert!(!snapshot.instances[&1].states[&1].active);
    assert!(snapshot.instances[&1].states[&2].active);
    assert!(!snapshot.instances[&1].states[&3].active);
    assert_eq!(
        component
            .movement_modifiers(&mut EmptyWorld)
            .unwrap()
            .unwrap()
            .len(),
        1
    );

    component
        .advance_command(
            Command {
                frame: 4,
                buttons: command_mask,
                ..Command::default()
            },
            &mut EmptyWorld,
        )
        .unwrap();
    assert!(component.snapshot().unwrap().instances[&1].states[&1].active);
    component.debug_end_state(1, 0, &mut EmptyWorld).unwrap();
    let states = &component.snapshot().unwrap().instances[&1].states;
    assert!(!states[&0].active && !states[&1].active && !states[&2].active);
    assert!(!states[&3].active);
    assert!(
        component
            .movement_modifiers(&mut EmptyWorld)
            .unwrap()
            .unwrap()
            .is_empty()
    );
    component.teardown(&mut EmptyWorld).unwrap();
    assert!(component.snapshot().unwrap().instances.is_empty());
}

#[test]
fn logical_hold_applies_death_admission_to_edges_entry_and_lock_resync() {
    let fixture: Json = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/script-logical-input-owner-lifecycle-v1.json"
    )))
    .unwrap();
    assert_eq!(fixture["schema_version"], 1);
    assert_eq!(
        fixture["case_id"],
        "script-logical-input-owner-lifecycle.synthetic.v1"
    );
    let input = &fixture["input"];
    let number = |name| u32::try_from(input[name].as_u64().unwrap()).unwrap();
    let body = number("body");
    let graph_index = number("graph");
    let button = number("button");
    let held = Command {
        frame: 1,
        buttons: number("command_mask"),
        ..Command::default()
    };
    let enter = |component: &mut Component| {
        assert_eq!(
            component.queue_message(1, ENTER, Variables::new()).unwrap(),
            1
        );
        component.run_now(&mut EmptyWorld).unwrap();
    };
    let check = |component: &mut Component, expected: bool| {
        let snapshot = component.snapshot().unwrap();
        assert!(snapshot.initialization_complete());
        let states = &snapshot.instances[&1].states;
        assert_eq!(states[&0].kind, StateKind::LogicalButton { down: expected });
        assert_eq!(states.get(&1).is_some_and(|state| state.active), expected);
        assert_eq!(
            component
                .movement_modifiers(&mut EmptyWorld)
                .unwrap()
                .unwrap()
                .len(),
            usize::from(expected)
        );
    };

    for (field, allow_dead) in [
        ("default_dead_listener", false),
        ("allow_dead_listener", true),
    ] {
        let expected = fixture["expected"][field].as_bool().unwrap();
        let mut listener = node(
            1,
            "STUStatescriptStateLogicalButton",
            Some(0),
            json!({
                "m_logicalButton":{"$":"STUConfigVarLogicalButton","m_logicalButton":button},
                "m_80AF45FB":plug(&[(2,"m_beginPlug")],&[1])
            }),
        );
        if allow_dead {
            listener["fields"]["m_5AE05408"] = json!(true);
        }
        let mut scale = node(
            2,
            "AuthoredHoldScale",
            Some(1),
            json!({"factor":input["hold_scale"]}),
        );
        scale["state_behavior"] = json!("movement_scale");
        scale["server_only"] = json!(true);
        let mut lock = node(3, "AuthoredHoldLock", Some(2), json!({"button":button}));
        lock["state_behavior"] = json!("button_lock");
        lock["server_only"] = json!(true);
        let mut model = graph(
            graph_index,
            vec![
                node(
                    0,
                    "STUStatescriptEntryGameMessage",
                    None,
                    json!({
                        "m_gameMessage":{"m_gameMessage":format!("0x{ENTER:016X}")},
                        "m_outPlug":plug(&[(1,"m_beginPlug")],&[])
                    }),
                ),
                listener,
                scale,
                lock,
            ],
            json!([1, 2, 3]),
            json!([0]),
        );
        model["fields"]["m_680A2CB2"] = json!([0]);
        let graphs = Arc::new(store(vec![model]));
        let start = || {
            Component::start(
                Arc::clone(&graphs),
                body,
                Variables::new(),
                vec![Root::new(1, graph_index)],
                0,
                &mut EmptyWorld,
                MAX_INIT_WORK,
            )
            .unwrap()
        };

        let mut late_listener = start();
        late_listener.set_owner_dead(true);
        late_listener
            .advance_command(held, &mut EmptyWorld)
            .unwrap();
        enter(&mut late_listener);
        check(&mut late_listener, expected);

        let mut alive_hold = start();
        enter(&mut alive_hold);
        alive_hold.advance_command(held, &mut EmptyWorld).unwrap();
        check(&mut alive_hold, true);
        alive_hold.set_owner_dead(true);
        alive_hold.advance_frame(2, &mut EmptyWorld).unwrap();
        check(&mut alive_hold, expected);
        alive_hold
            .advance_command(
                Command {
                    frame: 3,
                    ..Command::default()
                },
                &mut EmptyWorld,
            )
            .unwrap();
        check(&mut alive_hold, false);

        let mut locked_hold = start();
        enter(&mut locked_hold);
        locked_hold.advance_command(held, &mut EmptyWorld).unwrap();
        locked_hold.begin_state(1, 2, &mut EmptyWorld).unwrap();
        check(&mut locked_hold, false);
        locked_hold.set_owner_dead(true);
        locked_hold.debug_end_state(1, 2, &mut EmptyWorld).unwrap();
        assert_eq!(
            locked_hold.snapshot().unwrap().instances[&1].states[&0].kind,
            StateKind::LogicalButton { down: expected }
        );
        locked_hold.advance_frame(2, &mut EmptyWorld).unwrap();
        check(&mut locked_hold, expected);
    }
}


#[test]
fn authored_button_conditions_recheck_their_active_transition_owners_on_press() {
    let fixture:Json=serde_json::from_str(include_str!("../../../../../../fixtures/behavior/targeted-ultimate-cycles-v1.json")).unwrap();
    let input=&fixture["meteor"]["confirmation"];
    for graph_index in [311,419] {
        let graphs=Arc::new(store(vec![graph(graph_index,vec![
            node(0,"STUStatescriptEntry",None,json!({"m_outPlug":plug(&[(1,"m_beginPlug")],&[])})),
            node(1,"STUStatescriptStateChaseVar",Some(0),json!({
                "m_out_Var":var(215,true),"m_destination":{"$":"STUConfigVarInt","m_value":0},
                "m_EB0FC261":{"$":"STUConfigVarFloat","m_value":input["duration_seconds"]},
                "m_transitionPlug":[plug(&[(2,"m_inPlug")],&[])]
            })),
            node(2,"STU_7DEB522D",None,json!({
                "m_00994FF0":0,"m_87F97379":1,"m_122DF0CA":[0],
                "m_logicalButton":{"$":"STUConfigVarLogicalButton","m_logicalButton":input["logical_button"]},
                "m_truePlug":plug(&[(3,"m_inPlug")],&[])
            })),
            node(3,"STUStatescriptActionSetVar",None,json!({"m_out_Var":var(216,true),"m_value":true})),
        ],json!([1]),json!([0]))]));
        let mut component=Component::start(graphs,17,Variables::from([(215,Value::Float(4.))]),vec![Root::new(1,graph_index)],0,&mut EmptyWorld,MAX_INIT_WORK).unwrap();
        component.advance_command(Command {frame:1,buttons:input["physical_buttons"].as_u64().unwrap() as u32,..Command::default()},&mut EmptyWorld).unwrap();
        let snapshot=component.snapshot().unwrap();
        assert!(snapshot.diagnostics.is_empty(),"{:?}",snapshot.diagnostics);
        assert_eq!(snapshot.variables.get(&216),Some(&Value::Bool(true)),"graph{graph_index}");
        assert!(!snapshot.instances[&1].states[&0].active,"confirmation waited for the chase timeout");
    }
}

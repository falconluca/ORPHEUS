use super::*;

fn contract() -> Json {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/script-authored-entity-message-v1.json"
    )))
    .unwrap()
}

fn receiver(placement: &Json, contract: &Json) -> Component {
    let input = &contract["input"];
    let expected = &contract["expected"];
    let base = placement["node_base"].as_u64().unwrap() as u16;
    let p = |offset| base + offset;
    let topic = input["topic"].as_str().unwrap();
    let payload = expected["payload_variable"].as_u64().unwrap() as u32;
    let sender = expected["sender_variable"].as_u64().unwrap() as u32;
    let strict = expected["strict_marker"].as_u64().unwrap() as u32;
    let complete = expected["completion_marker"].as_u64().unwrap() as u32;
    let set = |position, variable| {
        node(position, "STUStatescriptActionSetVar", None, json!({
            "m_out_Var":var(variable,true),"m_value":true
        }))
    };
    let mut end = node(p(5), "STU_187D5125", None, json!({
        "m_ADEB6E05":true,"m_outPlug":plug(&[(p(6),"m_inPlug")],&[])
    }));
    // This inherited action has an opaque retail class name.
    end["fields"]["m_ADEB6E05"] = json!(true);
    let mut room = node(p(7), "STUStatescriptEntryGameMessage", None, json!({
        "m_gameMessage":{"m_gameMessage":topic},
        "m_outPlug":plug(&[(p(2),"m_inPlug")],&[])
    }));
    room["server_only"] = json!(true);
    room["room_message_entry"] = json!(true);
    let mut fixture = graph(
        placement["graph"].as_u64().unwrap() as u32,
        vec![
            node(p(0),"STUStatescriptEntry",None,json!({
                "m_outPlug":plug(&[(p(1),"m_beginPlug")],&[])
            })),
            node(p(1),"STUStatescriptStateAbility",Some(0),json!({
                "m_A5F1A77B":35,
                "m_out_StackVar":var(33,true),
                "m_5E561E77":{"m_priority":"0x0C40000000000001"},
                "m_EF3C5C73":[{"m_out_Var":var(62,true),"m_value":true}],
                "m_19899EAC":[{"m_out_Var":var(62,true),"m_value":false}]
            })),
            set(p(2),strict),
            node(p(3),"STUStatescriptEntryGameMessage",None,json!({
                "m_gameMessage":{"m_gameMessage":topic},
                "m_params":[{
                    "m_B5051BCE":format!("0x0A4000000000{:04X}",input["parameter"].as_u64().unwrap()),
                    "m_out_Var":var(payload,false)
                }],
                "m_B60ABDA4":var(sender,false),
                "m_outPlug":plug(&[(p(4),"m_beginPlug")],&[])
            })),
            node(p(4),"STUStatescriptStateWait",Some(1),json!({
                "m_timeout":input["wait_seconds"],
                "m_onFinishedPlug":plug(&[(p(5),"m_inPlug")],&[])
            })),
            end,
            set(p(6),complete),
            room,
        ],
        json!([p(1),p(4)]),
        json!([p(0),p(3),p(7)]),
    );
    fixture["items"] = json!(base + 8);
    fixture["header"]["m_nodesBitCount"] = json!(6);
    fixture["fields"]["m_680A2CB2"] = json!([0,1]);
    let graphs = Arc::new(store(vec![fixture]));
    let mut component = Component::start(
        graphs,
        input["recipient"].as_u64().unwrap() as u32,
        Variables::new(),
        vec![Root::new(1,placement["graph"].as_u64().unwrap() as u32)],
        0,
        &mut EmptyWorld,
        MAX_INIT_WORK,
    ).unwrap();
    for frame in 0..=input["queued_after_frame"].as_u64().unwrap() as u32 {
        component.advance_command(Command {frame, buttons:8,..Command::default()},
            &mut EmptyWorld).unwrap();
    }
    assert!(component.snapshot().unwrap().instances[&1].states[&0].ability_running());
    assert_eq!(component.snapshot().unwrap().resolved_bindings.get(&(0,33)),Some(&Value::Bool(true)));
    component
}

fn envelope(contract: &Json) -> RoomMessage {
    let input=&contract["input"];
    RoomMessage {
        id:u64::from_str_radix(&input["topic"].as_str().unwrap()[2..],16).unwrap(),
        parameters:Variables::from([(
            input["parameter"].as_u64().unwrap() as u32,
            Value::Integer(input["payload"].as_i64().unwrap()),
        )]),
    }
}

#[test]
fn authored_entity_completion_reaches_ordinary_entries_without_widening_room_dispatch() {
    let contract=contract();
    assert_eq!(contract["evidence"],"synthetic-rust");
    let input=&contract["input"];
    let expected=&contract["expected"];
    let sender=input["sender"].as_u64().unwrap() as u32;
    let strict=expected["strict_marker"].as_u64().unwrap() as u32;
    let complete=expected["completion_marker"].as_u64().unwrap() as u32;
    for placement in input["placements"].as_array().unwrap() {
        let mut component=receiver(placement,&contract);
        assert_eq!(component.queue_authored_entity_message_from(sender,envelope(&contract)).unwrap(),
            expected["ordinary_receiver_count"].as_u64().unwrap() as usize);
        component.run_now(&mut EmptyWorld).unwrap();
        assert!(!component.snapshot().unwrap().variables.contains_key(&complete));
        assert!(!component.snapshot().unwrap().instances[&1].variables.contains_key(
            &(expected["sender_variable"].as_u64().unwrap() as u32)));
        for frame in input["queued_after_frame"].as_u64().unwrap() as u32+1
            ..=input["last_frame"].as_u64().unwrap() as u32 {
            component.advance_frame(frame,&mut EmptyWorld).unwrap();
        }
        let snapshot=component.snapshot().unwrap();
        assert!(!snapshot.instances[&1].states[&0].ability_running());
        assert!(!snapshot.resolved_bindings.contains_key(&(0,33)));
        assert_eq!(snapshot.variables.get(&62),Some(&Value::Bool(false)));
        assert_eq!(snapshot.variables.get(&complete),Some(&Value::Bool(true)));
        assert!(!snapshot.variables.contains_key(&strict));
        assert_eq!(snapshot.instances[&1].variables.get(
            &(expected["payload_variable"].as_u64().unwrap() as u32)),
            Some(&Value::Integer(input["payload"].as_i64().unwrap())));
        assert_eq!(snapshot.instances[&1].variables.get(
            &(expected["sender_variable"].as_u64().unwrap() as u32)),
            Some(&Value::Entity(sender)));
        assert!(snapshot.diagnostics.is_empty(),"{:?}",snapshot.diagnostics);

        let mut strict_receiver=receiver(placement,&contract);
        assert_eq!(strict_receiver.queue_room_message_from(sender,envelope(&contract)).unwrap(),
            expected["strict_room_receiver_count"].as_u64().unwrap() as usize);
        for frame in input["queued_after_frame"].as_u64().unwrap() as u32+1
            ..=input["last_frame"].as_u64().unwrap() as u32 {
            strict_receiver.advance_frame(frame,&mut EmptyWorld).unwrap();
        }
        let snapshot=strict_receiver.snapshot().unwrap();
        assert!(snapshot.instances[&1].states[&0].ability_running());
        assert_eq!(snapshot.variables.get(&strict),Some(&Value::Bool(true)));
        assert!(!snapshot.variables.contains_key(&complete));
    }
}

#[test]
fn authored_entity_messages_keep_sender_payload_lifetime_and_atomic_queue_guards() {
    let contract=contract();
    let input=&contract["input"];
    let placement=&input["placements"][0];
    let sender=input["sender"].as_u64().unwrap() as u32;
    let mut component=receiver(placement,&contract);
    for invalid in [0,input["recipient"].as_u64().unwrap() as u32,0xFFFF_FFFF] {
        assert_eq!(component.queue_authored_entity_message_from(invalid,envelope(&contract)).unwrap(),0);
    }
    for parameters in [
        Variables::from([(0,Value::Integer(1))]),
        Variables::from([(1,Value::Float(f64::NAN))]),
        Variables::from([(1,Value::Array(vec![Value::Integer(1)]))]),
    ] {
        let mut invalid=envelope(&contract);invalid.parameters=parameters;
        assert_eq!(component.queue_authored_entity_message_from(sender,invalid).unwrap(),0);
    }
    assert_eq!(component.queue_authored_entity_message_from(sender,envelope(&contract)).unwrap(),1);
    component.set_owner_dead(true);
    assert_eq!(component.queue_authored_entity_message_from(sender,envelope(&contract)).unwrap(),0);
    for frame in input["queued_after_frame"].as_u64().unwrap() as u32+1
        ..=input["last_frame"].as_u64().unwrap() as u32 {
        component.advance_frame(frame,&mut EmptyWorld).unwrap();
    }
    assert!(!component.snapshot().unwrap().variables.contains_key(
        &(contract["expected"]["completion_marker"].as_u64().unwrap() as u32)));
    assert!(!component.snapshot().unwrap().instances[&1].variables.contains_key(
        &(contract["expected"]["sender_variable"].as_u64().unwrap() as u32)));

    let mut full=receiver(placement,&contract);
    for _ in full.machine.queues.iter(1).count()..MAX_PENDING_EVENTS {
        full.machine.queues.push(1,999_999,machine::Event::Finish(1)).unwrap();
    }
    assert!(matches!(full.queue_authored_entity_message_from(sender,envelope(&contract)),
        Err(InitFault::PendingEvents{..})));
    assert_eq!(full.machine.queues.iter(1).count(),MAX_PENDING_EVENTS);
}

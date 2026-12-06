use super::*;
use crate::script_expr::Scope;

#[test]
fn null_priority_locks_recheck_availability_on_push_and_removal() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/statescript-priority-watch-v1.json"
    )).unwrap();
    let lock = u32::try_from(case["variable"].as_u64().unwrap()).unwrap();
    let available = u32::try_from(case["available"].as_u64().unwrap()).unwrap();
    let priority = json!({"$":"STU_8A491388","m_priority":case["priority"]});
    let model = graph(42, vec![
        node(0,"STUStatescriptEntry",None,json!({"m_outPlug":plug(&[(1,"m_beginPlug")],&[])})),
        node(1,"STUStatescriptStateBooleanSwitch",Some(0),json!({
            "m_condition":{"$":"STU_3ACE35FB","m_E50CF556":var(lock,true),"m_012B7AF7":priority},
            "m_trueSubgraphPlug":plug(&[(5,"m_beginPlug")],&[]),
            "m_falseSubgraphPlug":plug(&[(6,"m_beginPlug")],&[])
        })),
        node(2,"STUStatescriptStateStack",Some(1),json!({
            "m_out_Var":var(lock,true),"m_value":null,"m_priority":priority
        })),
        node(3,"STUStatescriptEntryGameMessage",None,json!({
            "m_gameMessage":{"m_gameMessage":"0x0240000000000001"},
            "m_outPlug":plug(&[(2,"m_beginPlug")],&[])
        })),
        node(4,"STUStatescriptEntryGameMessage",None,json!({
            "m_gameMessage":{"m_gameMessage":"0x0240000000000002"},
            "m_outPlug":plug(&[(2,ABORT_PLUG)],&[])
        })),
        node(5,"STUStatescriptActionSetVar",None,json!({"m_out_Var":var(available,true),"m_value":true})),
        node(6,"STUStatescriptActionSetVar",None,json!({"m_out_Var":var(available,true),"m_value":false})),
    ],json!([1,2]),json!([0,3,4]));
    let mut component = Component::start(
        Arc::new(store(vec![model])),42,Variables::from([(lock,Value::Null)]),
        vec![Root::new(1,42)],0,&mut EmptyWorld,MAX_INIT_WORK,
    ).unwrap();
    let mut observed = vec![component.snapshot().unwrap().variables[&available].clone()];
    for message in case["messages"].as_array().unwrap() {
        component.queue_message(1,0x0240_0000_0000_0000|message.as_u64().unwrap(),Variables::new()).unwrap();
        component.run_now(&mut EmptyWorld).unwrap();
        let snapshot = component.snapshot().unwrap();
        assert!(snapshot.diagnostics.is_empty(),"{:?}",snapshot.diagnostics);
        assert_eq!(component.resolved_variable(1,Variable {scope:Scope::Entity,id:lock}),Some(Value::Null));
        observed.push(snapshot.variables[&available].clone());
    }
    let expected = case["expected"].as_array().unwrap().iter().map(|v|Value::Bool(v.as_bool().unwrap())).collect::<Vec<_>>();
    assert_eq!(observed,expected);
}

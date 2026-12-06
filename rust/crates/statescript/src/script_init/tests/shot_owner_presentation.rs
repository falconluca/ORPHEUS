use super::*;

#[test]
fn final_shot_keeps_live_owner_stack_after_its_subgraph_retires() {
    let case: Json = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/shot-owner-presentation-capture-v1.json"
    ))).unwrap();
    let input=&case["input"];
    let variable=input["owner_only_variable"].as_u64().unwrap() as u32;
    let index=input["graph"].as_u64().unwrap() as u32;
    let mut weapon=graph(index,vec![
        node(0,"STUStatescriptEntry",None,json!({
            "m_outPlug":plug(&[(1,"m_beginPlug")],&[])
        })),
        node(1,"STUStatescriptStateWeaponVolley",Some(0),json!({
            "m_A17BE89B":input["shots"],
            "m_numShotsPerSecond":input["shots_per_second"],
            "m_subgraphPlug":plug(&[(2,"m_beginPlug")],&[1]),
            "m_BF5B22B7":[{
                "$":"STUStatescriptRemoteSyncVar",
                "m_0D09D2D9":"0x0D800000000000FD","m_56341592":1
            }]
        })),
        // No remote slot: this child's memento is specifically required by H1.
        node(2,"STUStatescriptStateStack",Some(1),json!({
            "m_out_Var":var(variable,false),"m_value":input["stack_value"]
        })),
    ],json!([1,2]),json!([0]));
    weapon["sync_vars"]=json!([[variable,0,1],[OWNER_HEALTH,1,1]]);
    weapon["owner_only_instance_vars"]=json!([variable]);
    let mut root=Root::new(1,index);
    root.variables.insert(variable,Value::Integer(input["base"].as_i64().unwrap()));
    let mut component=Component::start(
        Arc::new(store(vec![weapon])),input["entity"].as_u64().unwrap() as u32,
        Variables::from([(OWNER_HEALTH,Value::Float(100.))]),
        vec![root],0,&mut EmptyWorld,MAX_INIT_WORK,
    ).unwrap();
    component.advance_frame(0,&mut EmptyWorld).unwrap();
    let mut reports=component.take_reported_shots().unwrap();
    component.advance_frame(input["final_frame"].as_u64().unwrap() as u32,&mut EmptyWorld).unwrap();
    reports.extend(component.take_reported_shots().unwrap());
    assert_eq!(reports.iter().map(|shot|shot.event.time_ms).collect::<Vec<_>>(),
        serde_json::from_value::<Vec<u64>>(case["expected"]["report_times_ms"].clone()).unwrap());
    let last=reports.last().unwrap();
    assert!(last.presentation_states.is_empty(), "the fixture has no remote children");
    assert!(last.presentation.iter().all(|(var,_)|var.id!=variable));
    let captured=last.owner_presentation.as_ref().expect("owner memento at emission");
    assert!(captured.now_ms >= last.event.time_ms);
    assert!(captured.now_ms <= component.snapshot().unwrap().now_ms);
    let main=captured.states.iter().find(|(id,raw,_)|*id==1&&*raw==0).unwrap();
    assert!(main.2.active&&matches!(main.2.kind,StateKind::WeaponVolley{..}));
    let stack=captured.states.iter().find(|(id,raw,_)|*id==1&&*raw==1).unwrap();
    assert!(stack.2.active);
    assert_eq!(stack.2.kind,StateKind::Stack {top:true,under:false});
    let (owner,value,bindings)=captured.variables.iter().find(|(var,_,_)|var.id==variable).unwrap();
    assert_eq!(owner.scope,crate::script_expr::Scope::Instance);
    assert_eq!(*value,Value::Integer(input["stack_value"].as_i64().unwrap()));
    assert_eq!(bindings.len(),1);
    assert_eq!((bindings[0].instance,bindings[0].raw_state,bindings[0].slot),(1,1,0));
    assert!(captured.variables.iter().all(|(var,_,_)|
        var.scope!=crate::script_expr::Scope::Entity
            || ![OWNER_HEALTH,HUD_HEALTH,HUD_MAX_HEALTH].contains(&var.id)));
    let live=component.snapshot().unwrap();
    assert!(!live.instances[&1].states[&1].active);
    assert_eq!(live.instances[&1].variables[&variable],
        Value::Integer(case["expected"]["live_base_after_finish"].as_i64().unwrap()));
    assert!(!live.bindings.contains_key(&(1,variable)));
    assert!(live.initialization_complete(),"{:?}",live.diagnostics);
}

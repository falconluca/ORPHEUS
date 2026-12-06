use super::*;

#[test]
fn owner_volley_keeps_its_h1_stack_payload_and_native_binding() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/owner-volley-context-v1.json"
    )).unwrap();
    let entity=case["source"].as_u64().unwrap() as u32;
    let graph=case["graph"].as_u64().unwrap() as u32;
    let id=case["instance"].as_u64().unwrap() as u16;
    let raw=case["volley_state"].as_u64().unwrap() as u16;
    let stack=case["stack_state"].as_u64().unwrap() as u16;
    let variable=case["variable"].as_u64().unwrap() as u32;
    let counter=case["counter"].as_u64().unwrap() as u16;
    let time=case["time_ms"].as_u64().unwrap();
    let key=Variable {scope:Scope::Instance,id:variable};
    let event=ShotEvent {entity,instance:id,graph,raw_state:raw,frame:(time/16) as u32,
        time_ms:time,activation:counter,activation_ms:time,ordinal:0};
    let mut observer=ProjectedSnapshot::scene(entity,Variables::new());
    observer.instances.insert(id,ProjectedInstance {
        graph,start_ms:time,parent:None,variables:Default::default(),events:Vec::new(),
        states:BTreeMap::from([
            (raw,ProjectedState {active:true,payload:StatePayload::from([
                ("counter".into(),Value::Integer(i64::from(counter))),
                ("volleys".into(),Value::Integer(1)),
            ]),link:None,volley:Some(VolleyActivation {identity:(counter,time),ammo:None})}),
            (stack,ProjectedState {active:true,payload:StatePayload::new(),link:None,volley:None}),
        ]),
    });
    observer.instances.get_mut(&id).unwrap().variables.values.insert(variable,Value::Bool(true));
    let mut frozen=observer.freeze_volley_with_states(event,vec![(key,Value::Bool(true))],&[stack]).unwrap();
    let mut owner=observer.clone();
    owner.view=View::Owner;
    let binding=script_wire::Binding {instance:id,state:stack,state_bits:4,slot:0,priority:0,above:false};
    let instance=owner.instances.get_mut(&id).unwrap();
    instance.variables.bindings.insert(variable,vec![binding]);
    instance.states.get_mut(&stack).unwrap().payload=StatePayload::from([
        ("top".into(),Value::Bool(true)),("under".into(),Value::Bool(false)),
    ]);
    assert!(owner.capture_owner_volley(&mut frozen));
    assert!(owner.has_volley(&frozen));
    assert!(observer.has_volley(&frozen), "H0 keeps its independent empty stack payload");
    let mut live=owner.clone();
    let instance=live.instances.get_mut(&id).unwrap();
    instance.variables.values.insert(variable,Value::Bool(false));
    instance.variables.bindings.remove(&variable);
    instance.states.get_mut(&stack).unwrap().active=false;
    instance.states.get_mut(&raw).unwrap().payload.insert("volleys".into(),Value::Integer(2));
    assert!(!live.has_volley(&frozen));
    let mut queued=live.clone();
    assert!(queued.retain_volley(&frozen));
    assert!(queued.has_volley(&frozen));
    assert_eq!(queued.instances[&id].variables.bindings.get(&variable),Some(&vec![binding]));
    assert_eq!(queued.instances[&id].states[&stack].payload["top"],Value::Bool(true));
    assert_eq!(live.instances[&id].variables.values[&variable],Value::Bool(false));
    assert!(!live.instances[&id].states[&stack].active, "pinning must not change live gameplay");
    let mut observer_next=observer.clone();
    observer_next.instances.get_mut(&id).unwrap().variables.values.insert(variable,Value::Bool(false));
    assert!(observer_next.retain_volley(&frozen));
    assert!(observer_next.has_volley(&frozen));
    assert!(observer_next.instances[&id].states[&stack].payload.is_empty());
    assert!(observer_next.instances[&id].variables.bindings.is_empty());

    let mut missing=frozen.clone();
    missing.owner=None;
    assert!(!live.capture_owner_volley(&mut missing), "an expired child cannot fabricate H1 state");
    assert!(!live.clone().retain_volley(&missing));
}

#[test]
fn owner_volley_ammo_seed_does_not_pin_a_decreasing_live_clip() {
    let case:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/owner-volley-ammo-seed-v1.json")).unwrap();
    let entity=case["source"].as_u64().unwrap() as u32;
    let id=case["instance"].as_u64().unwrap() as u16;
    let raw=case["raw"].as_u64().unwrap() as u16;
    let graph=case["graph"].as_u64().unwrap() as u32;
    let activation=case["activation"].as_u64().unwrap() as u16;
    let time=case["time_ms"].as_u64().unwrap();
    let ammo=Variable{scope:Scope::Instance,id:case["ammo_variable"].as_u64().unwrap() as u32};
    let firing=Variable{scope:Scope::Instance,id:case["presentation_variable"].as_u64().unwrap() as u32};
    let ammo0=case["ammo0"].as_i64().unwrap();
    let mut owner=ProjectedSnapshot::scene(entity,Variables::new());
    owner.view=View::Owner;
    owner.instances.insert(id,ProjectedInstance{graph,start_ms:time,parent:None,
        variables:Default::default(),events:Vec::new(),states:BTreeMap::from([(raw,ProjectedState{
            active:true,payload:StatePayload::from([("counter".into(),Value::Integer(i64::from(activation))),
                ("volleys".into(),Value::Integer(1))]),link:None,
            volley:Some(VolleyActivation{identity:(activation,time),ammo:Some((ammo,ammo0))})})])});
    let mut rounds=Vec::new();
    for (ordinal,value) in case["round_ammo"].as_array().unwrap().iter().enumerate() {
        owner.instances.get_mut(&id).unwrap().variables.values.insert(ammo.id,Value::Integer(value.as_i64().unwrap()));
        owner.instances.get_mut(&id).unwrap().variables.values.insert(firing.id,Value::Bool(true));
        let mut observer=owner.clone();observer.view=View::Observer;
        let event=ShotEvent{entity,instance:id,graph,raw_state:raw,frame:(time/16)as u32+ordinal as u32,
            time_ms:time+ordinal as u64*16,activation,activation_ms:time,ordinal:ordinal as u32};
        let mut frozen=observer.freeze_volley(event,vec![(ammo,Value::Integer(value.as_i64().unwrap())),
            (firing,Value::Bool(true))]).unwrap();
        assert!(owner.capture_owner_volley(&mut frozen));
        assert!(frozen.owner.as_ref().unwrap().presentation.iter().any(|(variable,value,_)|
            *variable==ammo && *value==Some(Value::Integer(ammo0))));
        rounds.push(frozen);
    }
    let current=case["round_ammo"].as_array().unwrap().last().unwrap().as_i64().unwrap();
    let mut live=owner.clone();
    live.instances.get_mut(&id).unwrap().states.get_mut(&raw).unwrap().active=false;
    live.instances.get_mut(&id).unwrap().variables.values.insert(firing.id,Value::Bool(false));
    let mut retained=live.clone();
    assert!(retained.retain_volley(&rounds[0]));
    assert_eq!(retained.instances[&id].variables.values[&ammo.id],Value::Integer(current));
    assert!(rounds.iter().all(|round|retained.has_volley(round)));
    for amount in [ammo0,current,current-1] {
        retained.instances.get_mut(&id).unwrap().variables.values.insert(ammo.id,Value::Integer(amount));
        assert!(rounds.iter().all(|round|retained.has_volley(round)));
    }
    retained.instances.get_mut(&id).unwrap().variables.bindings.insert(ammo.id,vec![script_wire::Binding{
        instance:id,state:raw,state_bits:4,slot:0,priority:0,above:false}]);
    assert!(!retained.has_volley(&rounds[0]),"ammunition bindings remain exact");
    assert!(!live.has_volley(&rounds[0]),"other presentation inputs remain exact");
    assert_eq!(live.instances[&id].variables.values[&ammo.id],Value::Integer(current));
    assert!(!live.instances[&id].states[&raw].active);
}

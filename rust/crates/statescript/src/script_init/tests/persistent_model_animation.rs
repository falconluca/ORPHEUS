use super::*;

struct ModelWorld;
impl World for ModelWorld {
    fn entity_variable(&mut self, _entity: u32, _id: u32) -> Option<Value> { None }
    fn position(&mut self, _entity: u32) -> Option<[f64; 3]> { None }
    fn native_model_animation_lifecycle(&self, site: Site) -> bool {
        site.entity == 4242
    }
}

fn model_graph(spec: &Json, placement: &Json, flag: &Json, m154: &Json) -> Json {
    let base=placement["node_base"].as_u64().unwrap() as u16;
    let raw=placement["state"].as_u64().unwrap() as u16;
    let bool_config=|value:&Json| if value.is_null() {Json::Null}
        else {json!({"$":"STUConfigVarBool","m_value":value})};
    let entry=|pos,topic,input|node(pos,"STUStatescriptEntryGameMessage",None,json!({
        "m_gameMessage":{"m_gameMessage":topic},"m_outPlug":plug(&[(base+2,input)],&[])
    }));
    let count=|pos,id|node(pos,"STUStatescriptActionSetVar",None,json!({
        "m_out_Var":var(id,true),"m_value":{"$":"STU_919FD47C","m_expression":{
            "m_opcodes":[8,0,6,0,23,0],"m_dynamicVars":[var(id,true)],"m_D99EF254":[1]}}
    }));
    let mut states=vec![Json::Null;usize::from(raw)+1];states[usize::from(raw)]=json!(base+2);
    let mut g=graph(placement["graph"].as_u64().unwrap() as u32,vec![
        entry(base,spec["start_topic"].clone(),"m_beginPlug"),
        entry(base+1,spec["stop_topic"].clone(),ABORT_PLUG),
        node(base+2,"STUStatescriptStateAnim",Some(raw),json!({
            "m_86701C3E":spec["duration_seconds"],"m_2DEAE6A9":bool_config(flag),
            "m_154DBA91":bool_config(m154),"m_A3B86BB0":plug(&[(base+3,"m_inPlug")],&[]),
            "m_onEndPlug":plug(&[(base+4,"m_inPlug")],&[]),
            "m_onFinishedPlug":plug(&[(base+5,"m_inPlug")],&[])
        })),count(base+3,701),count(base+4,702),count(base+5,703)
    ],json!(states),json!([base,base+1]));
    g["items"]=json!(base+6);g["header"]["m_nodesBitCount"]=json!(6);g
}

fn send(c: &mut Component, world: &mut impl World, frame: u32, topic: &Json) {
    let message=u64::from_str_radix(&topic.as_str().unwrap()[2..],16).unwrap();
    assert_eq!(c.queue_frame_message(frame,17,message,Variables::new()).unwrap(),1);
    c.advance_frame(frame,world).unwrap();
}
fn counter(c: &Component, id: u32) -> f64 {
    c.snapshot().unwrap().variables.get(&id).map_or(0.0,crate::script_expr::to_float)
}
fn run_control(spec:&Json,placement:&Json,case:&Json,m154:&Json,world:&mut impl World) {
    let graph=model_graph(spec,placement,&case["m2de"],m154);
    let mut c=Component::start(Arc::new(store(vec![graph])),4242,Variables::new(),
        vec![Root::new(17,placement["graph"].as_u64().unwrap() as u32)],0,world,MAX_INIT_WORK).unwrap();
    let raw=placement["state"].as_u64().unwrap() as u16;
    let held=case["active_after_duration"].as_bool().unwrap();
    send(&mut c,world,1,&spec["start_topic"]);
    assert!(c.snapshot().unwrap().instances[&17].states[&raw].active);
    for frame in 2..=spec["after_duration_frame"].as_u64().unwrap() as u32 {
        c.advance_frame(frame,world).unwrap();
    }
    assert_eq!(c.snapshot().unwrap().instances[&17].states[&raw].active,held,"{placement} {case} m154={m154}");
    assert_eq!(counter(&c,701),1.0,"Timer1 must fire exactly once, including held clips");
    assert_eq!(counter(&c,702),if held {0.0}else{1.0});
    assert_eq!(counter(&c,703),if held {0.0}else{1.0});
    assert!(c.snapshot().unwrap().pending_timers.is_empty());
    send(&mut c,world,21,&spec["stop_topic"]);
    assert!(!c.snapshot().unwrap().instances[&17].states[&raw].active);
    assert_eq!(counter(&c,702),1.0,"authored end cleans up once");
    assert_eq!(counter(&c,703),if held {0.0}else{1.0},"abort must not forge a finished callback");
    send(&mut c,world,30,&spec["start_topic"]);
    assert_eq!(c.snapshot().unwrap().instances[&17].states[&raw].activation,2);
    // End before Timer1, then advance beyond both deadlines. No stale event
    // from either activation may call the graph after cleanup.
    send(&mut c,world,31,&spec["stop_topic"]);
    c.advance_frame(50,world).unwrap();
    assert!(!c.snapshot().unwrap().instances[&17].states[&raw].active);
    assert_eq!(counter(&c,701),1.0);
    assert_eq!(counter(&c,702),2.0);
    assert_eq!(counter(&c,703),if held {0.0}else{1.0});
    assert!(c.snapshot().unwrap().pending_timers.is_empty());
    assert!(c.snapshot().unwrap().diagnostics.is_empty(),"{:?}",c.snapshot().unwrap().diagnostics);
}

#[test]
fn persistent_model_animation_preserves_native_hold_timer_and_explicit_cleanup() {
    let spec:Json=serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/persistent-model-animation-v1.json"))).unwrap();
    for placement in spec["placements"].as_array().unwrap() {
        for case in spec["controls"].as_array().unwrap() {
            for m154 in spec["m154_controls"].as_array().unwrap() {
                if case["world"]=="model" {run_control(&spec,placement,case,m154,&mut ModelWorld);}
                else {run_control(&spec,placement,case,m154,&mut EmptyWorld);}
            }
        }
    }
}

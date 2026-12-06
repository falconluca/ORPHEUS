use super::*;

#[test]
fn client_removing_one_shots_finish_and_reenter_at_relocated_graphs() {
    let fixture:Json=serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),"/../../../fixtures/behavior/client-ended-animation-v1.json"
    ))).unwrap();
    for placement in fixture["input"]["placements"].as_array().unwrap() {
        let base=placement["node_base"].as_u64().unwrap() as u16;
        let index=placement["graph"].as_u64().unwrap() as u32;
        let topic=u64::from_str_radix(&fixture["input"]["topic"].as_str().unwrap()[2..],16).unwrap();
        let make=|looping:bool,timed:bool| {
            let mut model=graph(index,vec![
                node(base,"STUStatescriptEntryGameMessage",None,json!({
                    "m_gameMessage":{"m_gameMessage":fixture["input"]["topic"]},
                    "m_outPlug":plug(&[(base+1,"m_beginPlug")],&[])
                })),
                node(base+1,"STUStatescriptStateAnim",Some(0),json!({
                    "m_37EE887D":{"$":"STUConfigVarBool","m_value":looping},
                    "m_154DBA91":{"$":"STUConfigVarBool","m_value":true},
                    "m_86701C3E":if timed {fixture["input"]["duration_seconds"].clone()} else {Json::Null},
                    "m_onFinishedPlug":plug(&[(base+2,"m_inPlug")],&[])
                })),
                node(base+2,"STUStatescriptActionSetVar",None,json!({
                    "m_out_Var":var(901,true),"m_value":true
                }))
            ],json!([base+1]),json!([base]));
            model["items"]=json!(base+3);
            Component::start(Arc::new(store(vec![model])),4242,Variables::new(),
                vec![Root::new(1,index)],0,&mut EmptyWorld,MAX_INIT_WORK).unwrap()
        };
        let mut component=make(false,true);
        for (ordinal,cast) in fixture["input"]["casts"].as_array().unwrap().iter().enumerate() {
            let frame=cast.as_u64().unwrap() as u32;
            component.queue_frame_message(frame,1,topic,Variables::new()).unwrap();
            component.advance_frame(frame,&mut EmptyWorld).unwrap();
            let state=&component.snapshot().unwrap().instances[&1].states[&0];
            assert!(state.active);
            assert_eq!(state.activation,fixture["expected"]["activations"][ordinal].as_u64().unwrap() as u16);
            assert_eq!(state.start_ms,crate::script_runtime::frame_start(frame));
            component.advance_frame(frame+fixture["input"]["finished_after_ticks"].as_u64().unwrap() as u32,&mut EmptyWorld).unwrap();
            let snap=component.snapshot().unwrap();
            assert!(!snap.instances[&1].states[&0].active,"client-removing clip stayed active after its authored end");
            assert_eq!(snap.variables.get(&901),Some(&Value::Bool(true)));
            assert!(snap.diagnostics.is_empty(),"{:?}",snap.diagnostics);
        }
        let mut looping=make(true,true);
        looping.queue_frame_message(0,1,topic,Variables::new()).unwrap();
        looping.advance_frame(0,&mut EmptyWorld).unwrap();
        looping.advance_frame(100,&mut EmptyWorld).unwrap();
        assert!(looping.snapshot().unwrap().instances[&1].states[&0].active);
        let mut untimed=make(false,false);
        untimed.queue_frame_message(0,1,topic,Variables::new()).unwrap();
        untimed.advance_frame(0,&mut EmptyWorld).unwrap();
        untimed.advance_frame(100,&mut EmptyWorld).unwrap();
        assert!(untimed.snapshot().unwrap().instances[&1].states[&0].active);
    }
}

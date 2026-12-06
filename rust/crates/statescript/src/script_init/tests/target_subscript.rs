use super::*;

#[test]
fn target_subscripts_follow_recipient_arrays_and_end_with_parent() {
    struct Host(Vec<(Vec<u32>,u64)>);
    impl World for Host {
        fn entity_variable(&mut self,_:u32,_:u32)->Option<Value>{None}
        fn position(&mut self,_:u32)->Option<[f64;3]>{None}
        fn admits_generic_player_runtime(&self,_:Site)->bool{true}
        fn set_target_aura(&mut self,_:Site,targets:&[u32],effect:u64,_:Option<f64>,
            _:&Variables,_:u64)->bool {
            self.0.push((targets.to_vec(),effect)); true
        }
    }
    let fixture:Json=serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/target-subscript-recipient-v1.json"))).unwrap();
    let input=&fixture["input"];
    let targets=|key:&str| input[key].as_array().unwrap().iter()
        .map(|id|Value::Entity(id.as_u64().unwrap() as u32)).collect::<Vec<_>>();
    for placement in input["placements"].as_array().unwrap() {
        let base=placement["node_base"].as_u64().unwrap() as u16;
        let index=placement["graph"].as_u64().unwrap() as u32;
        let child=placement["child"].as_u64().unwrap() as u32;
        let effect=0x0580_0000_0000_0000|u64::from(child);
        let mut model=graph(index,vec![
            node(base,"STUStatescriptEntry",None,json!({
                "m_outPlug":plug(&[(base+1,"m_beginPlug")],&[])})),
            node(base+1,"STU_CB4905E9",Some(0),json!({
                "m_targets":var(901,true),
                "m_script":{"$":"STU_105E1BCC","m_graph":format!("0x{effect:016X}")},
                "m_F198FD3A":plug(&[],&[])})),
            node(base+2,"STUStatescriptEntryGameMessage",None,json!({
                "m_gameMessage":{"m_gameMessage":input["end_topic"]},
                "m_outPlug":plug(&[(base+1,"m_F198FD3A")],&[])}))
        ],json!([base+1]),json!([base,base+2]));
        model["items"]=json!(base+3);
        let mut host=Host(Vec::new());
        let mut component=Component::start(Arc::new(store(vec![model,
            graph(child,vec![node(0,"STUStatescriptEntry",None,json!({}))],json!([]),json!([0]))])),
            input["entity"].as_u64().unwrap() as u32,
            Variables::from([(901,Value::Array(targets("targets")))]),vec![Root::new(1,index)],
            0,&mut host,MAX_INIT_WORK).unwrap();
        assert_eq!(host.0.last(),Some(&(vec![4002,4003],effect)));
        assert_eq!(component.snapshot().unwrap().instances.len(),1);
        component.set_entity_variable(901,Value::Array(targets("replacement_targets")),&mut host).unwrap();
        component.advance_frame(2,&mut host).unwrap();
        assert_eq!(host.0.last(),Some(&(vec![4003,4004],effect)));
        component.queue_frame_message(3,1,0x0240_0000_0000_7061,Variables::new()).unwrap();
        component.advance_frame(3,&mut host).unwrap();
        assert_eq!(host.0.last(),Some(&(vec![],effect)));
        assert!(!component.snapshot().unwrap().instances[&1].states[&0].active);
    }
}

#[test]
fn recipient_graph_start_binds_source_and_parameters_and_detaches_its_stack() {
    let data: Json = serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/target-subscript-start-v1.json"))).unwrap();
    let input = &data["input"];
    let source = input["source"].as_u64().unwrap() as u32;
    let target = input["target"].as_u64().unwrap() as u32;
    let parameter = crate::script_graph::asset_guid(&input["parameter"]).unwrap();
    let value = Value::Float(input["value"].as_f64().unwrap());
    for case in input["cases"].as_array().unwrap() {
        let root = case["root"].as_u64().unwrap() as u32;
        let child = case["child"].as_u64().unwrap() as u32;
        let base = case["base"].as_u64().unwrap() as u16;
        let mut played = graph(child, vec![
            node(base, "STUStatescriptEntry", None, json!({})),
            node(base+1, "STU_BB4AC733", None, json!({
                "m_B60ABDA4":var(40,false),
                "m_params":[{"m_B5051BCE":input["parameter"],"m_out_Var":var(902,false)}],
                "m_outPlug":plug(&[(base+2,"m_beginPlug")],&[])})),
            node(base+2, "STUStatescriptStateStack", Some(0), json!({
                "m_out_Var":var(901,true),"m_value":var(902,false)})),
            node(base+3, "STUStatescriptEntryGameMessage", None, json!({
                "m_gameMessage":{"m_gameMessage":"0x024000000000000F"},
                "m_outPlug":plug(&[(base+4,"m_inPlug")],&[])})),
            node(base+4, "STUStatescriptActionSetVar", None, json!({
                "m_out_Var":var(903,false),"m_value":1}))
        ],json!([base+2]),json!([base,base+1,base+3]));
        played["items"]=json!(base+5);
        let mut host=EmptyWorld;
        let base_value=Value::Float(input["base_value"].as_f64().unwrap());
        let mut component=Component::start(Arc::new(store(vec![
            graph(root,vec![],json!([]),json!([])),played])),target,
            Variables::from([(901,base_value.clone())]),
            vec![Root::new(1,root)],0,&mut host,MAX_INIT_WORK).unwrap();
        let id=component.attach_target_subscript(child,source,&[(parameter,value.clone())],&mut host).unwrap();
        let snap=component.snapshot().unwrap();
        assert_eq!(snap.instances[&id].variables[&40],Value::Entity(source));
        assert_eq!(snap.instances[&id].variables[&902],value);
        assert!(!snap.instances[&id].variables.contains_key(&903));
        assert_eq!(snap.effective_entity_variables().get(&901),Some(&value));
        component.detach_status_script(id,child,&mut host).unwrap();
        assert_eq!(component.snapshot().unwrap().effective_entity_variables().get(&901),Some(&base_value));
        let ordinary=component.attach_status_script(child,source,Variables::new(),&mut host).unwrap();
        let snap=component.snapshot().unwrap();
        assert_eq!(snap.instances[&ordinary].variables[&903],Value::Integer(1));
        assert!(!snap.instances[&ordinary].states.get(&0).is_some_and(|state|state.active));
    }
}

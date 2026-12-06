use super::*;
use std::{cell::Cell, collections::BTreeSet};

struct RetiredTargetWorld { existence_reads: Cell<u32> }
impl World for RetiredTargetWorld {
    fn entity_exists(&self, _: u32) -> Option<bool> {
        self.existence_reads.set(self.existence_reads.get() + 1);
        Some(false)
    }
    fn entity_variable(&mut self, _: u32, _: u32) -> Option<Value> { None }
    fn position(&mut self, _: u32) -> Option<[f64; 3]> { None }
}

#[test]
fn confirmed_elimination_reaches_complete_gameplay_listeners_with_sampled_dead_target() {
    let fixture: Json = serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/confirmed-elimination-gameplay-v1.json"))).unwrap();
    let message = crate::script_graph::asset_guid(&fixture["input"]["native_message"]).unwrap();
    let separate = crate::script_graph::asset_guid(&fixture["input"]["separate_message"]).unwrap();
    let mut models = Vec::new();
    let mut roots = Vec::new();
    let cases = fixture["cases"].as_array().unwrap();
    for case in cases {
        let index = case["graph"].as_u64().unwrap() as u32;
        let id = case["instance"].as_u64().unwrap() as u16;
        let base = case["var_base"].as_u64().unwrap() as u32;
        let parameter = |key: u32, var_id|json!({"m_B5051BCE":format!("0x{:016X}",0x0a40_0000_0000_0000u64 | u64::from(key)),
            "m_out_Var":var(var_id,false)});
        let entry = |pos, topic, params, destination|node(pos,"STUStatescriptEntryGameMessage",None,json!({
            "m_gameMessage":{"$":"STUConfigVarGameMessage","m_gameMessage":format!("0x{topic:016X}")},"m_params":params,
            "m_outPlug":plug(&[(destination,"m_inPlug")],&[])}));
        let mut server = entry(6,message,json!([parameter(0x15,base+7)]),7);
        server["server_only"] = json!(true);
        let model = graph(index,vec![
            entry(0,message,json!([parameter(0x15,base)]),1),
            node(1,"STU_3387AB5D",None,json!({"m_condition":{"$":"STU_AC829876",
                "m_entity":var(base,false),"m_filter":{"$":"STUConfigVarFilter",
                    "m_84065FD1":1,"m_4EA686DB":case["exclude_mask"]}},
                "m_truePlug":plug(&[(2,"m_inPlug")],&[]),"m_falsePlug":plug(&[],&[])})),
            node(2,"STUStatescriptActionSetVar",None,json!({"m_out_Var":var(base+1,false),"m_value":true})),
            entry(3,message,json!([parameter(0x91,base+2)]),8),
            entry(4,message,json!([parameter(0x12,base+3)]),9),
            entry(5,separate,json!([parameter(0x45,base+4)]),10),
            server,
            node(7,"STUStatescriptActionSetVar",None,json!({"m_out_Var":var(base+8,false),"m_value":true})),
            node(8,"STUStatescriptActionSetVar",None,json!({"m_out_Var":var(base+9,false),"m_value":true})),
            node(9,"STUStatescriptActionSetVar",None,json!({"m_out_Var":var(base+5,false),"m_value":true})),
            node(10,"STUStatescriptActionSetVar",None,json!({"m_out_Var":var(base+6,false),"m_value":true})),
        ],json!([]),json!([0,3,4,5,6]));
        models.push(model);
        let mut root=Root::new(id,index);
        root.variables=Variables::from([
            (base+1,Value::Bool(false)),(base+3,Value::Integer(77)),
            (base+5,Value::Bool(false)),(base+6,Value::Bool(false)),
            (base+8,Value::Bool(false)),(base+9,Value::Bool(false)),
        ]);
        roots.push(root);
    }
    let source=fixture["input"]["source"].as_u64().unwrap() as u32;
    let victim=fixture["input"]["target"].as_u64().unwrap() as u32;
    let mut world=RetiredTargetWorld { existence_reads:Cell::new(0) };
    let mut component=Component::start(Arc::new(store(models)),source,Variables::new(),roots,0,
        &mut world,MAX_INIT_WORK).unwrap();
    let facts=Arc::new(HealthTargetFacts {
        target:victim,filter_flags:Some(fixture["input"]["target_filter_flags"].as_u64().unwrap()),
        room_status:Some(RoomEntityStatus {team:Some(1),alive:false}),
        tags:TargetTagEffects::default().snapshot(Some(&BTreeSet::new())),
        script_state:crate::script_entity_state::EntityScriptState::Running(Arc::new(Variables::new())),
    });
    assert_eq!(component.queue_authored_elimination_feedback(Arc::clone(&facts),true).unwrap(),0,
        "the legacy presentation-only API remains narrow");
    assert_eq!(component.queue_authored_elimination_event(Arc::clone(&facts),true).unwrap(),
        cases.len()*fixture["expected"]["queued_per_instance"].as_u64().unwrap() as usize);
    component.run_now(&mut world).unwrap();
    for case in cases {
        let id=case["instance"].as_u64().unwrap() as u16;
        let base=case["var_base"].as_u64().unwrap() as u32;
        let vars=&component.snapshot().unwrap().instances[&id].variables;
        assert_eq!(vars[&base],Value::Entity(victim));
        assert_eq!(vars[&(base+1)],Value::Bool(case["filter_accepts"].as_bool().unwrap()),
            "captured identity must survive death, while explicit dead-mask exclusions remain effective");
        assert_eq!(vars[&(base+2)],Value::Bool(true));
        assert_eq!(vars[&(base+3)],Value::Integer(77));
        assert_eq!(vars[&(base+5)],Value::Bool(false));
        assert_eq!(vars[&(base+6)],Value::Bool(false));
        assert_eq!(vars[&(base+8)],Value::Bool(true));
        assert_eq!(vars[&(base+9)],Value::Bool(true));
    }
    assert_eq!(world.existence_reads.get(),0,"sampled target identity must not be replaced by a later live-frame miss");
    for target in [source,0] {
        let mut invalid=(*facts).clone();invalid.target=target;
        assert_eq!(component.queue_authored_elimination_event(Arc::new(invalid),true).unwrap(),0);
    }
    let mut unavailable=(*facts).clone();
    unavailable.script_state=crate::script_entity_state::EntityScriptState::Unavailable;
    assert_eq!(component.queue_authored_elimination_event(Arc::new(unavailable),true).unwrap(),0);
}

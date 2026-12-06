use super::*;
use crate::bits::BitReader;
use crate::script_codecs::PayloadMode;

#[test]
fn animation_elapsed_time_resets_and_resynchronizes_in_both_layouts() {
    let fixture: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/animation-elapsed-time-v1.json"
    )).unwrap();
    let input = &fixture["input"];
    let entity = input["entity"].as_u64().unwrap() as u32;
    let index = input["graph"].as_u64().unwrap() as u32;
    let mut animation = node(1, "STUStatescriptStateAnim", Some(0), json!({
        "m_37EE887D":{"$":"STUConfigVarBool","m_value":true},
        "m_11E0A658":{"$":"STUConfigVarAnimAlias","m_animAlias":input["alias"]}
    }));
    animation["remote"] = json!(0);
    let graphs = GraphStore::from_json(&serde_json::to_vec(&json!({
        "version":1,"graphs":[graph(index, vec![
            node(0, "STUStatescriptEntry", None, json!({
                "m_outPlug":{"$":"Plug","links":[[1,"m_beginPlug"]]}
            })), animation
        ], json!([1]), json!([0]), json!([1]), json!([]))],
        "bodies":{},"missing":[]
    })).unwrap()).unwrap();
    let template = initialize(
        &graphs, entity, Variables::new(), vec![Root::new(1,index)],
        &mut EmptyWorld, MAX_INIT_WORK,
    ).unwrap();
    assert!(template.initialization_complete(), "{:?}", template.diagnostics);
    let codecs = CodecTable::from_json(&fixture["codec"].to_string()).unwrap();
    let encoder = SnapshotEncoder::new(&graphs, &codecs);
    let codec = codecs.codec("STUStatescriptStateAnim").unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let mut raw = template.clone();
        raw.now_ms = case["now_ms"].as_u64().unwrap();
        let state = raw.instances.get_mut(&1).unwrap().states.get_mut(&0).unwrap();
        state.start_ms = case["start_ms"].as_u64().unwrap();
        state.activation = case["activation"].as_u64().unwrap() as u16;
        state.active = case["active"].as_bool().unwrap();
        for view in [View::Owner, View::Observer] {
            let projected = encoder.project(&raw, view).unwrap();
            if !case["active"].as_bool().unwrap() {
                assert!(projected.state_payload(1,0).is_none());
                continue;
            }
            let payload = projected.state_payload(1,0).unwrap();
            let expected = case["expected_elapsed"].as_u64().unwrap();
            assert_eq!(payload["time"], Value::Integer(expected as i64));
            let mode = match view {
                View::Owner => PayloadMode::Owner { full:false, frame_time:0, frame_ms:16 },
                View::Observer => PayloadMode::Remote { full:false },
            };
            let bits = codec.payload(payload,mode).unwrap();
            let mut reader = BitReader::new(bits.as_bytes());
            assert!(!reader.bit().unwrap(), "no linked state");
            assert_eq!(reader.bits(3).unwrap(),case["expected_counter"].as_u64().unwrap());
            assert!(reader.bit().unwrap(), "elapsed field omitted for {view:?} {case}");
            assert_eq!(reader.bit().unwrap(),expected!=0);
            if expected!=0 { assert_eq!(u64::from(reader.var_b().unwrap()),expected); }
            assert_eq!(reader.position(),bits.bit_len(), "unread animation payload bits");
            encoder.full(&projected).unwrap();
        }
    }
}

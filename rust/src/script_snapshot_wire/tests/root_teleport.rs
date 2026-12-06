use super::*;
use crate::{bits::BitReader,script_codecs::PayloadMode};

struct RootTeleportWorld;
impl crate::script_init::World for RootTeleportWorld {
    fn position(&mut self,_entity:u32)->Option<[f64;3]> {None}
    fn entity_variable(&mut self,_entity:u32,_id:u32)->Option<Value> {None}
    fn admits_generic_player_runtime(&self,_site:Site)->bool {true}
}

#[test]
fn root_teleport_end_clock_resynchronizes_in_both_layouts_without_changing_scoped_payloads() {
    let fixture:Json=serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"),
        "/fixtures/behavior/root-teleport-lifecycle-v1.json"))).unwrap();
    let graphs=GraphStore::from_json(fixture["bundle"].to_string().as_bytes()).unwrap();
    let codecs=CodecTable::from_json(&fixture["codec"].to_string()).unwrap();
    let codec=codecs.codec("STU_746F8777").unwrap();
    let encoder=SnapshotEncoder::new(&graphs,&codecs);
    for case in fixture["cases"].as_array().unwrap() {
        let template=initialize(&graphs,ENTITY,Variables::new(),
            vec![Root::new(1,case["graph"].as_u64().unwrap() as u32)],
            &mut RootTeleportWorld,MAX_INIT_WORK).unwrap();
        assert!(template.initialization_complete(),"{:?}",template.diagnostics);
        for now_ms in [0,128] {
            let mut raw=template.clone();raw.now_ms=now_ms;
            for view in [View::Owner,View::Observer] {
                let projected=encoder.project(&raw,view).unwrap();
                let payload=projected.state_payload(1,0).unwrap();
                let expected=case["end_ms"].as_u64().unwrap_or(0);
                if case["managed_root"]==true {
                    assert_eq!(payload.get("m_0007BF47"),Some(&Value::Integer(expected as i64)));
                } else {
                    assert!(payload.is_empty(),"a scoped or legacy teleport changed payload");
                }
                assert!(!payload.contains_key("a") && !payload.contains_key("b"),
                    "unverified vector flags were fabricated");
                let mode=match view {
                    View::Owner=>PayloadMode::Owner{full:false,frame_time:i64::try_from(now_ms).unwrap(),frame_ms:16},
                    View::Observer=>PayloadMode::Remote{full:false},
                };
                let bits=codec.payload(payload,mode).unwrap();
                let mut reader=BitReader::new(bits.as_bytes());
                assert_eq!(reader.bits(64).unwrap(),expected);
                assert!(!reader.bit().unwrap());
                assert!(!reader.bit().unwrap());
                assert_eq!(reader.position(),bits.bit_len());
                encoder.full(&projected).unwrap();
            }
        }
    }
}

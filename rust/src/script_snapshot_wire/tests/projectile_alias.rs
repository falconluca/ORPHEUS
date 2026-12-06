use super::super::*;
use serde_json::Value as Json;

#[test]
fn projectile_alias_binds_captured_effects_without_retargeting_the_creator() {
    let fixture: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/projectile-script-alias-v1.json"
    )).unwrap();
    let input = &fixture["input"];
    let actor = input["actor"].as_u64().unwrap() as u32;
    let alias = input["wire_entity"].as_u64().unwrap() as u32;
    let creator = input["creator"].as_u64().unwrap() as u32;
    let nested = Value::Array(vec![Value::Entity(actor), Value::Map(vec![
        (Value::Entity(actor), Value::Entity(creator)),
    ])]);
    let mut source = ProjectedSnapshot::scene(actor,
        Variables::from([(27, Value::Entity(creator)), (101, nested.clone())]));
    source.instances.insert(1, ProjectedInstance {
        graph: 7, start_ms: 0, parent: None,
        variables: ProjectedVariables {
            values: Variables::from([(102, Value::Entity(actor))]), ..Default::default()
        },
        states: BTreeMap::from([(0, ProjectedState {
            active: true, payload: StatePayload::from([("parent".into(), Value::Entity(actor))]),
            link: None, volley: None,
        })]), events: Vec::new(),
    });
    source.callouts.push(FrameAction {
        callout: FrameCallout { serial: 1, instance: 1, position: 2 },
        values: BTreeMap::from([((1, 103), Value::Entity(actor)), ((0, 27), Value::Entity(creator))]),
    });
    let mut bound = source.clone();
    bound.rebind_entity(alias);
    assert_eq!(bound.entity(), alias);
    assert_eq!(bound.variables.values[&101], Value::Array(vec![
        Value::Entity(alias), Value::Map(vec![(Value::Entity(alias), Value::Entity(creator))])
    ]));
    assert_eq!(bound.instances[&1].variables.values[&102], Value::Entity(alias));
    assert_eq!(bound.instances[&1].states[&0].payload["parent"], Value::Entity(alias));
    assert_eq!(bound.callouts[0].values[&(1, 103)], Value::Entity(alias));
    assert_eq!(bound.callouts[0].values[&(0, 27)], Value::Entity(creator));
    assert_eq!(source.entity(), actor);
    assert_eq!(source.variables.values[&101], nested);
    let mut second = source.clone();
    second.rebind_entity(alias + 1);
    assert_eq!(second.instances[&1].variables.values[&102], Value::Entity(alias + 1));
    assert_eq!(bound.instances[&1].variables.values[&102], Value::Entity(alias));
}


#[test]
fn source_body_references_encode_the_peer_alias_without_changing_vm_identity() {
    use crate::script_snapshot_wire::entity_test_reader::remote_entity_variables;
    use crate::bits::BitReader;
    let fixture: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/projectile-reference-projection-v1.json"
    )).unwrap();
    let input = &fixture["input"];
    let body = input["body"].as_u64().unwrap() as u32;
    let actor = input["actor"].as_u64().unwrap() as u32;
    let creator = input["creator"].as_u64().unwrap() as u32;
    let variable = input["reference_variable"].as_u64().unwrap() as u32;
    let original = ProjectedSnapshot::scene(body, Variables::from([
        (variable, Value::Entity(actor)), (27, Value::Entity(creator)),
        (91, Value::Integer(i64::from(actor))),
    ]));
    let graphs = GraphStore::from_json(br#"{"version":1,"graphs":[],"bodies":{},"missing":[]}"#).unwrap();
    let codecs = CodecTable::from_json(super::CODECS).unwrap();
    let encoder = SnapshotEncoder::new(&graphs, &codecs);
    for alias in std::iter::once(0).chain(input["aliases"].as_array().unwrap().iter()
        .map(|value| value.as_u64().unwrap() as u32)).chain(std::iter::once(0)) {
        let mut peer = original.clone();
        peer.map_entity_references(|id| (id == actor).then_some(alias));
        assert_eq!(peer.entity(), body);
        assert_eq!(peer.variables.values[&91], Value::Integer(i64::from(actor)));
        let mut stream = crate::script_stream::BodyStream::new(body);
        let initial = encoder.queue_full(&mut stream, &peer).unwrap();
        let bits = initial.update.chunk.as_ref().unwrap();
        let mut reader = BitReader::with_range(bits.as_bytes(),0,bits.bit_len()).unwrap();
        reader.w_u32().unwrap();
        reader.w_var().unwrap();
        assert!(!reader.bit().unwrap());
        let width = reader.w_var().unwrap() as usize;
        assert_eq!(width,reader.left());
        let received = remote_entity_variables(reader,true);
        assert_eq!(received[&variable],Value::Entity(alias));
        assert_eq!(received[&27],Value::Entity(creator));
    }
    assert_eq!(original.variables.values[&variable],Value::Entity(actor));
}

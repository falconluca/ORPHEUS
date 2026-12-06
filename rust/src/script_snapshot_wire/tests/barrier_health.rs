use super::*;
use crate::bits::BitReader;
use crate::script_snapshot_wire::entity_test_reader::remote_entity_variables;

fn health_graph(remote: bool, server_only: bool) -> GraphStore {
    let mut graph = graph(192, vec![], json!([]), json!([]), json!([]),
        json!([[253, 1, u8::from(remote)], [1737, 1, 1], [1762, 1, 1]]));
    if server_only {
        graph["fields"]["m_9CEC6985"] = json!(["0x0D800000000000FD"]);
    }
    let presentation = super::graph(193, vec![], json!([]), json!([]), json!([]),
        json!([[253,1,1],[1762,1,1]]));
    GraphStore::from_json(&serde_json::to_vec(&json!({
        "version":1,"graphs":[graph,presentation],"bodies":{},"missing":[]
    })).unwrap()).unwrap()
}

fn health_snapshot(graphs: &GraphStore, health: f64) -> Snapshot {
    initialize(graphs, ENTITY, Variables::from([
        (253, Value::Float(health)), (1737, Value::Float(health)), (1762, Value::Float(health)),
    ]), vec![Root::new(1,192)], &mut EmptyWorld, MAX_INIT_WORK).unwrap()
}

fn captured(chunk: &BitWriter) -> BitReader<'_> {
    let mut reader = BitReader::with_range(chunk.as_bytes(),0,chunk.bit_len()).unwrap();
    reader.w_u32().unwrap();
    reader.w_var().unwrap();
    assert!(!reader.bit().unwrap());
    let width = reader.w_var().unwrap() as usize;
    assert_eq!(width,reader.left());
    reader
}

#[test]
fn authored_remote_health_reaches_observer_baselines_and_damage_deltas() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/universal-barrier-presentation-health-v1.json"
    )).unwrap();
    let graphs = health_graph(true, false);
    let codecs = CodecTable::from_json(CODECS).unwrap();
    let encoder = SnapshotEncoder::new(&graphs, &codecs);
    for case in contract["synthetic"].as_array().unwrap() {
        let maximum = case["maximum"].as_f64().unwrap();
        let mut snapshot = health_snapshot(&graphs, maximum);
        let full = encoder.project(&snapshot, View::Observer).unwrap();
        let mut stream = BodyStream::new(ENTITY);
        let initial = encoder.queue_full(&mut stream, &full).unwrap();
        let received = remote_entity_variables(captured(initial.update.chunk.as_ref().unwrap()),true);
        for id in [253,1737,1762] {
            assert_eq!(received.get(&id),Some(&Value::Float(maximum)), "full-health shader input {id}");
        }
        stream.create_arrived();
        stream.sent(initial.last);
        assert!(stream.arrived(initial.last).advanced);
        snapshot.variables.insert(253, Value::Float(case["after"].as_f64().unwrap()));
        let damaged = encoder.project_next(&snapshot,&full).unwrap();
        let delta = encoder.queue_delta(&mut stream,&damaged,DeltaKind::Observer{resend:false},16)
            .unwrap().expect("damage must update the observer's health ratio");
        let changed = remote_entity_variables(captured(delta.update.chunk.as_ref().unwrap()),false);
        assert_eq!(changed.get(&253),snapshot.variables.get(&253));
        assert!(!changed.contains_key(&1737) && !changed.contains_key(&1762), "damage must preserve maximum health");
        stream.sent(delta.last);
        assert!(stream.arrived(delta.last).advanced);
        assert_eq!(stream.base().unwrap().1.entity_variables().get(&253),snapshot.variables.get(&253));
    }
}

#[test]
fn health_without_remote_sync_and_server_only_health_remain_private() {
    let codecs = CodecTable::from_json(CODECS).unwrap();
    for (remote,server_only) in [(false,false),(true,true)] {
        let graphs = health_graph(remote,server_only);
        let snapshot = health_snapshot(&graphs,700.0);
        let encoder = SnapshotEncoder::new(&graphs,&codecs);
        for view in [View::Owner,View::Observer] {
            let projected = encoder.project(&snapshot,view).unwrap();
            let payload = encoder.full(&projected).unwrap();
            let received = remote_entity_variables(BitReader::with_range(payload.as_bytes(),0,payload.bit_len()).unwrap(),true);
            assert_eq!(received.contains_key(&253),view == View::Owner && !server_only);
        }
    }
}


#[test]
fn late_presentation_publishes_health_without_reopening_explicit_server_only_inputs() {
    let codecs = CodecTable::from_json(CODECS).unwrap();
    for server_only in [false,true] {
        let graphs = health_graph(false,server_only);
        let encoder = SnapshotEncoder::new(&graphs,&codecs);
        let mut snapshot = health_snapshot(&graphs,700.0);
        snapshot.variables.insert(420,Value::Integer(99));
        let initial = encoder.project(&snapshot,View::Observer).unwrap();
        let mut stream = BodyStream::new(ENTITY);
        let full = encoder.queue_full(&mut stream,&initial).unwrap();
        assert!(!remote_entity_variables(captured(full.update.chunk.as_ref().unwrap()),true).contains_key(&253));
        stream.create_arrived();
        stream.sent(full.last);
        assert!(stream.arrived(full.last).advanced);
        let presentation = initialize(&graphs,ENTITY,Variables::new(),vec![Root::new(2,193)],
            &mut EmptyWorld,MAX_INIT_WORK).unwrap();
        snapshot.instances.extend(presentation.instances);
        if server_only { snapshot.instances.shift_remove(&1); }
        let current = encoder.project_next(&snapshot,&initial).unwrap();
        let introduced = encoder.queue_delta(&mut stream,&current,DeltaKind::Observer{resend:false},16)
            .unwrap().expect("new presentation graph must be delivered");
        let received = remote_entity_variables(captured(introduced.update.chunk.as_ref().unwrap()),false);
        assert_eq!(received.get(&253),(!server_only).then_some(&Value::Float(700.0)));
        assert!(!received.contains_key(&420),"initial server-only variables remain excluded");
        stream.sent(introduced.last);
        assert!(stream.arrived(introduced.last).advanced);
        snapshot.variables.insert(253,Value::Float(600.0));
        let damaged = encoder.project_next(&snapshot,&current).unwrap();
        let delta = encoder.queue_delta(&mut stream,&damaged,DeltaKind::Observer{resend:false},16).unwrap();
        if server_only {
            assert!(delta.is_none(),"private health changes must not leak after their graph ends");
        } else {
            let delta = delta.expect("introduced health must continue updating");
            let received = remote_entity_variables(captured(delta.update.chunk.as_ref().unwrap()),false);
            assert_eq!(received.get(&253),Some(&Value::Float(600.0)));
        }
    }
}

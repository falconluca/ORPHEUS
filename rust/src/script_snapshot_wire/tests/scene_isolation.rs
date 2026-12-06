use super::*;

#[test]
fn isolated_visual_stack_failure_preserves_independent_states_without_stale_values() {
    let fixture: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/scene-isolated-stack-projection-v1.json"
    )).unwrap();
    let input = &fixture["input"];
    let entity = input["entity"].as_u64().unwrap() as u32;
    let index = input["graph"].as_u64().unwrap() as u32;
    let variable = input["stale_variable"].as_u64().unwrap() as u32;
    let stale = input["stale_value"].as_i64().unwrap();
    for dependency in ["isolated", "shared value", "child flow"] {
        let mut visible = node(1, "STUStatescriptState", Some(0), json!({}));
        visible["remote"] = json!(0);
        if dependency == "shared value" {
            visible["fields"]["m_consumer"] = json!({"$":"STUConfigVarDynamic", "m_identifier":variable});
        }
        let mut failed = node(2, "STUStatescriptStateStack", Some(1), json!({
            "m_out_Var":{"$":"STUConfigVarDynamic", "m_identifier":variable},
            "m_value":{"$":"SyntheticUnavailableVisualVector"}
        }));
        failed["remote"] = json!(1);
        if dependency == "child flow" {
            failed["fields"]["m_subgraphPlug"] = json!({"$":"Plug","links":[[1,"m_beginPlug"]]});
        }
        let raw = graph(index, vec![
            node(0, "STUStatescriptEntry", None, json!({
                "m_outPlug":{"$":"Plug","links":[[1,"m_beginPlug"],[2,"m_beginPlug"]]}
            })),
            visible, failed,
            // Marks the graph as a scene visual; this dormant state never runs.
            node(3, "STUStatescriptStateCosmeticEntity", Some(2), json!({})),
        ], json!([1,2,3]), json!([0]), json!([1,2]), json!([[variable,0,1]]));
        let graphs = GraphStore::from_json(&serde_json::to_vec(&json!({
            "version":1,"graphs":[raw],"bodies":{},"missing":[]
        })).unwrap()).unwrap();
        let mut root = Root::new(1, index);
        root.variables.insert(variable, Value::Integer(stale));
        let mut snapshot = initialize(&graphs, entity, Variables::new(), vec![root], &mut EmptyWorld, MAX_INIT_WORK).unwrap();
        snapshot.frame_actions.push_back(crate::script_init::FrameAction {
            callout: crate::script_init::FrameCallout { serial: 1, instance: 1, position: 1 },
            values: BTreeMap::from([
                ((1, variable), Value::Integer(stale)),
                ((0, variable), Value::Integer(73)),
            ]),
        });
        assert!(!snapshot.diagnostics.is_empty());
        let diagnostics = snapshot.diagnostics.clone();
        let codecs = CodecTable::from_json(CODECS).unwrap();
        let encoder = SnapshotEncoder::new(&graphs, &codecs);
        assert!(matches!(encoder.project(&snapshot, View::Observer), Err(SnapshotError::Incomplete { .. })));
        let projected = encoder.scene_instances(&snapshot, &[1], None);
        if dependency != "isolated" {
            assert!(matches!(projected, Err(SnapshotError::Incomplete { .. })), "{dependency}");
            continue;
        }
        let projected = projected.unwrap();
        assert!(projected.graph_has_active_state(index, 0));
        assert!(!projected.graph_has_active_state(index, 1));
        assert!(!projected.instances[&1].variables.values.contains_key(&variable));
        assert!(!projected.callouts[0].values.contains_key(&(1, variable)));
        assert_eq!(projected.callouts[0].values[&(0, variable)], Value::Integer(73));
        assert_eq!(snapshot.instances[&1].variables[&variable], Value::Integer(stale));
        assert_eq!(snapshot.diagnostics, diagnostics);
        assert!(!snapshot.initialization_complete());
    }
}

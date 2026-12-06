use super::*;

#[test]
#[ignore = "requires the prepared 104319 native shield graphs"]
fn prepared_native_barriers_publish_their_presentation_graph_and_health_inputs() {
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/universal-barrier-presentation-health-v1.json"
    )).unwrap();
    let mut failures = Vec::new();
    for case in contract["prepared_104319"].as_array().unwrap() {
        let name = case["hero"].as_str().unwrap();
        let hero = assets.heroes().find_hero(name).unwrap().guid;
        let data = trial(&assets, &schemas, hero, name, "barrier", case["button"].as_u64().unwrap() as u32);
        if let Some(dir) = std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR") {
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("{name}-native-barrier.json")), serde_json::to_vec_pretty(&data).unwrap()).unwrap();
        }
        let samples: Vec<_> = data["pet_simulation"].as_array().unwrap().iter()
            .filter(|s| s["definition"] == case["definition"] && s["frame"].as_u64().unwrap() >= 85).collect();
        let found = samples.iter().find(|s| s["script"]["graphs"].as_array().is_some_and(|graphs|
            graphs.iter().any(|g| g["graph"] == case["presentation_graph"])));
        let Some(first) = found else {
            failures.push(format!("{name}: missing authored presentation graph {}",case["presentation_graph"]));
            eprintln!("{name} first shield sample {:?}",samples.first());
            continue;
        };
        eprintln!("{name} native shield first sample {first}");
        let creations: Vec<_> = data["pet_wire"].as_array().unwrap().iter()
            .filter(|sample| sample["definition"] == case["definition"] && sample["operation"] == 1)
            .collect();
        if case["attached_creation"].as_bool().unwrap() {
            assert_eq!(contract["attached_create_clock"]["movement_frame"], "packet_frame");
            if creations.is_empty() {
                failures.push(format!("{name}: no decoded attached Create"));
            }
            for creation in creations {
                if !creation["initial_pose"].is_object()
                    || creation["initial_frame"] != creation["packet_frame"]
                {
                    failures.push(format!("{name}: embedded movement uses the wrong clock: {creation}"));
                }
                let position = creation["initial_pose"]["position"].as_array();
                let origin = creation["origin"].as_array();
                if !position.zip(origin).is_some_and(|(position, origin)|
                    position.iter().zip(origin).all(|(a,b)|
                        a.as_f64().zip(b.as_f64()).is_some_and(|(a,b)|(a-b).abs() <= 1./1024.)))
                {
                    failures.push(format!("{name}: attached Create changed its local offset: {creation}"));
                }
                if creation["rotation"] != json!([0.,0.,0.,1.]) {
                    failures.push(format!("{name}: attached Create changed its relative rotation: {creation}"));
                }
                eprintln!("{name} decoded owner Create frame={} packet={} offset={}",
                    creation["initial_frame"],creation["packet_frame"],creation["initial_pose"]["position"]);
            }
        }
        let hp = case["health"].as_f64().unwrap();
        let wire_health: Vec<_> = data["pet_script_health"].as_array().unwrap().iter()
            .filter(|sample| sample["definition"] == case["definition"]).collect();
        eprintln!("{name} decoded observer frames {}, first current-health input {:?}",wire_health.len(),
            wire_health.iter().find(|sample| !sample["health_current"].is_null()));
        if !wire_health.iter().any(|sample| sample["health_current"].as_f64() == Some(hp)) {
            failures.push(format!("{name}: authored remote253 absent or incorrect in actual observer packets"));
        }
        if first["health"] != json!([hp,hp]) {
            failures.push(format!("{name}: native shield did not start at full health: {}",first["health"]));
        }
        for field in ["health_current","health_hud_max"] {
            if first["script"][field].as_f64() != Some(hp) {
                failures.push(format!("{name}: {field}={}, expected {hp}",first["script"][field]));
            }
        }
        let maximum = &case["maximum_input"];
        let max_id = maximum["variable"].as_u64().unwrap() as u32;
        let is_entity = maximum["scope"] == "entity";
        let graph_id = case["presentation_graph"].as_u64().unwrap() as u32;
        let graph = assets.graphs().graph(graph_id).unwrap();
        let slot = &graph.sync_vars[maximum["sync_slot"].as_u64().unwrap() as usize];
        assert_eq!((slot.0,slot.1,slot.2),(Some(max_id),u8::from(is_entity),1),
            "fixture maximum must match the authored public synchronization slot");
        let value = if is_entity {
            first["script"]["health_native_max"].as_f64()
        } else {
            first["script"]["graphs"].as_array().unwrap().iter()
                .find(|g| g["graph"] == case["presentation_graph"])
                .and_then(|g| g["max_parameter"].as_f64())
        };
        if value != Some(hp) {
            failures.push(format!("{name}: authored {} maximum {max_id} is {value:?}, expected {hp}",
                maximum["scope"]));
        }
        if is_entity && !wire_health.iter().any(|s|s["health_native_max"].as_f64()==Some(hp)) {
            failures.push(format!("{name}: authored entity maximum absent or incorrect on actual wire"));
        }
        eprintln!("{name} authored {} maximum {max_id}={value:?}",maximum["scope"]);
    }
    assert!(failures.is_empty(),"native shield presentation/health gaps: {failures:#?}");
}

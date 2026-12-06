//! Raw native chunks and expected projected inputs are recorded separately.
//! The independent Python reader obtains all lengths/values from received bytes.
use super::*;

pub(crate) fn receipt(entity: u32, chunk: &crate::game_service::tests::harness::ReceivedChunk) -> Json {
    json!({"entity":entity,"script":{"first":chunk.first,"span":chunk.span,
        "width":chunk.width,"data":chunk.data,"wire_width":chunk.wire_width,"wire":chunk.wire}})
}

fn typed(value: &V) -> Json {
    match value {
        V::Null => json!({"type":"null"}),
        V::Bool(value) => json!({"type":"bool","value":value}),
        V::Integer(value) => json!({"type":"int","value":value}),
        // Native script numbers and vectors are stored in float32.
        V::Float(value) => {
            let value=f64::from(*value as f32);
            json!({"type":"float","value":if value.is_finite(){json!(value)}else{json!(value.to_string())}})
        }
        V::Asset(value) => json!({"type":"asset","value":value}),
        V::Entity(value) => json!({"type":"entity","value":value}),
        V::Vector(value) => json!({"type":"vector","value":value.map(|v|f64::from(v as f32))}),
        V::String(value) => json!({"type":"string","value":value}),
        V::Handle{kind,instance,state,extra} => json!({"type":"handle",
            "kind":kind,"instance":instance,"state":state,"extra":extra}),
        V::Array(values) => json!({"type":"array","value":values.iter().map(typed).collect::<Vec<_>>()}),
        V::Map(values) => json!({"type":"map","value":values.iter().map(|(k,v)|
            json!([typed(k),typed(v)])).collect::<Vec<_>>()}),
        V::IdentifierMap(_) => panic!("projected native inputs cannot contain an unencoded mutable identifier map"),
    }
}

pub(crate) fn sample(frame:u32,last:u32,snapshot:&ProjectedSnapshot,only_graphs:&[u32])->Json {
    let mut variables=Vec::new();
    let mut append=|instance:u16,vars:&crate::script_snapshot_wire::ProjectedVariables| {
        let keys:BTreeSet<_>=vars.values.keys().chain(vars.bindings.keys()).copied().collect();
        for variable in keys {
            let bindings=vars.bindings.get(&variable).map(Vec::as_slice).unwrap_or(&[]).iter()
                .map(|b|json!({"instance":b.instance,"state":b.state,"slot":b.slot,
                    "priority":b.priority,"above":b.above,"dynamic":false,"frame_cached":false})).collect::<Vec<_>>();
            variables.push(json!({"instance":instance,"variable":variable,
                "value":typed(vars.values.get(&variable).unwrap_or(&V::Null)),"bindings":bindings}));
        }
    };
    append(0,&snapshot.variables);
    let mut instances=Vec::new();
    for (&id,instance) in &snapshot.instances {
        if !only_graphs.is_empty()&&!only_graphs.contains(&instance.graph){continue;}
        append(id,&instance.variables);
        instances.push(json!({"id":id,"graph":instance.graph}));
    }
    json!({"frame":frame,"last":last,"entity":snapshot.entity,"instances":instances,"variables":variables})
}

pub(crate) fn write(root:&std::path::Path,name:&str,receipts:&[Json],samples:&[Json]) {
    let directory=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").map(PathBuf::from)
        .unwrap_or_else(||root.parent().unwrap().to_path_buf());
    std::fs::create_dir_all(&directory).unwrap();
    let path=directory.join(name);let temporary=path.with_extension("json.tmp");
    {
        let mut file=File::create(&temporary).unwrap();
        file.write_all(&serde_json::to_vec_pretty(&json!({"receipts":receipts,"samples":samples})).unwrap()).unwrap();
        file.sync_all().unwrap();
    }
    std::fs::rename(&temporary,&path).unwrap();
    std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap().sync_all().unwrap();
}

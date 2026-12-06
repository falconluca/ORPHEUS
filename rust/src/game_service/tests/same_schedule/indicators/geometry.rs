//! Consumer replay using authored selector configs and received foreign poses.
use super::*;
use crate::{game_combat::RoomSpatialFrame,script_graph::{GraphStore,Node},script_init::ViewTargetQuery};
type Poses=BTreeMap<u32,([f64;3],[i32;2])>;
type Tags=BTreeMap<(u32,u64),bool>;

#[allow(clippy::too_many_arguments)]
pub(super) fn sample(graphs:&GraphStore,spatial:&RoomSpatialFrame,selector:&Node,filter:&Json,
    owner:&ProjectedSnapshot,instance:u16,authored:&ProjectedSnapshot,server_instance:u16,local_body:u32,
    poses:&Poses,server_poses:&Poses,flags:&BTreeMap<u32,u64>,server_flags:&BTreeMap<u32,u64>,
    foreign:&BTreeMap<u32,Variables>,server_foreign:&BTreeMap<u32,Variables>,tags:&Tags,server_tags:&Tags,
    elapsed:u32,graph:u32,expected:Option<u32>,empty_expected:bool,failures:&mut Vec<String>)->Json {
    let mut peer=Consumer{owner,instance,candidate:0,local_body,flags,foreign,poses,tags};
    let mut room=Consumer{owner:authored,instance:server_instance,candidate:0,local_body:authored.entity,
        flags:server_flags,foreign:server_foreign,poses:server_poses,tags:server_tags};
    let mut evaluate=|name:&str| {
        let a=crate::script_expr::evaluate(&selector.fields[name],&mut peer);
        let b=crate::script_expr::evaluate(&selector.fields[name],&mut room);
        match (a,b) {
            (Ok(a),Ok(b))=>Some((a,b)),
            (a,b)=>{failures.push(format!("frame{elapsed} graph{graph:04x} selector{name}: peer{a:?}, room{b:?}"));None}
        }
    };
    let (offset,server_offset)=match evaluate("m_05BE62DD") {
        Some((V::Vector(a),V::Vector(b)))=>(a,b),
        other=>{return json!({"frame":elapsed,"graph":graph,"error":"selector origin unavailable","values":format!("{other:?}")});}
    };
    let number=|value:V|match value {V::Integer(n)=>Some(n as f64),V::Float(n)=>Some(n),_=>None};
    let mut numbers=Vec::new();
    for field in ["m_D45E22FA","m_radius","m_A30B383E","m_C39691D9"] {
        if let Some((Some(a),Some(b)))=evaluate(field).map(|(a,b)|(number(a),number(b))) {numbers.push((a,b));}
        else {return json!({"frame":elapsed,"graph":graph,"error":format!("selector {field} unavailable")});}
    }
    let profile_config=&selector.fields["m_3D667CE3"]["m_C1903771"];
    let profile=|value:V|match value{V::Asset(guid)=>Some(guid),V::Null=>Some(0),_=>None};
    let a=crate::script_expr::evaluate(profile_config,&mut peer).ok().and_then(profile);
    let b=crate::script_expr::evaluate(profile_config,&mut room).ok().and_then(profile);
    let (Some(profile),Some(server_profile))=(a,b) else {
        failures.push(format!("frame{elapsed} graph{graph:04x}: selector sight resource unavailable"));
        return json!({"frame":elapsed,"graph":graph,"error":"sight resource unavailable"});};
    let masks=["m_84065FD1","m_1E14CCA8","m_4EA686DB"].map(|name|selector.fields["m_filter"][name].as_u64().unwrap());
    let query=ViewTargetQuery{source:owner.entity,offset,eye_heading:Some(numbers[0].0),
        eye_pitch:peer.pitch(owner.entity),range:numbers[1].0,aperture:numbers[2].0,limit:usize::MAX,
        profile,masks,ranking:&selector.fields["m_84E5DE4E"],sight:None};
    let server_query=ViewTargetQuery{source:authored.entity,offset:server_offset,eye_heading:Some(numbers[0].1),
        eye_pitch:room.pitch(authored.entity),range:numbers[1].1,aperture:numbers[2].1,limit:usize::MAX,
        profile:server_profile,masks,ranking:&selector.fields["m_84E5DE4E"],sight:None};
    let peer_spatial=spatial.marker_peer_frame_for_test(poses,flags);
    let candidates=peer_spatial.view_targets(&query);
    let server_candidates=spatial.view_targets(&server_query);
    let mut gates=Vec::new();let mut ready=true;let mut server_ready=true;
    for pos in if graph==0x2f3{[79,23]}else if graph==0x176{[80,7]}else{[8,7]} {
        let condition=&graphs.graph(graph).unwrap().node(pos).unwrap().fields["m_condition"];
        let value=crate::script_expr::evaluate(condition,&mut peer).map(|value|truthy(&value));
        let server=crate::script_expr::evaluate(condition,&mut room).map(|value|truthy(&value));
        ready&=value==Ok(true);server_ready&=server==Ok(true);
        gates.push(json!({"position":pos,"peer":format!("{value:?}"),"room":format!("{server:?}")}));
    }
    let mut accepted=BTreeSet::new();let mut server_accepted=BTreeSet::new();let mut actor_rows=Vec::new();
    for &wire in flags.keys() {
        if !poses.contains_key(&wire) {continue;}
        peer.candidate=wire;room.candidate=wire;
        let filter_value=crate::script_expr::evaluate(filter,&mut peer).map(|value|truthy(&value));
        let server_filter=crate::script_expr::evaluate(filter,&mut room).map(|value|truthy(&value));
        if filter_value==Ok(true){accepted.insert(wire);}if server_filter==Ok(true){server_accepted.insert(wire);}
        let geometry=peer_spatial.marker_geometry_for_test(&query,wire);
        let static_line=graphs.static_ray_category(profile).and_then(|_|{
            let target=poses[&wire].0;
            spatial.line_clear(offset,[target[0],target[1]+1.0,target[2]])
        });
        actor_rows.push(json!({"actor":wire,"filter":format!("{filter_value:?}"),"room_filter":format!("{server_filter:?}"),
            "range_cone_native_los":geometry,"static_los_diagnostic":static_line}));
    }
    let limit=numbers[3].0 as usize;let server_limit=numbers[3].1 as usize;
    let selected:Option<Vec<_>>=candidates.as_ref().map(|candidates|candidates.iter().copied()
        .filter(|wire|ready&&accepted.contains(wire)).take(limit).collect());
    let server_selected:Option<Vec<_>>=server_candidates.as_ref().map(|candidates|candidates.iter().copied()
        .filter(|wire|server_ready&&server_accepted.contains(wire)).take(server_limit).collect());
    if selected.is_none()||selected!=server_selected {
        failures.push(format!("frame{elapsed} graph{graph:04x}: ranked peer{selected:?}, room{server_selected:?}"));
    }
    if let Some(expected)=expected {
        if selected.as_ref().is_none_or(|selected|selected.first()!=Some(&expected)) {
            failures.push(format!("frame{elapsed} graph{graph:04x}: aim/transfer expected{expected:08x}, selected{selected:?}, ready{ready}"));
        }
    }
    if empty_expected&&selected.as_ref().is_none_or(|selected|!selected.is_empty()) {
        failures.push(format!("frame{elapsed} graph{graph:04x}: ground aim selected{selected:?}"));
    }
    json!({"frame":elapsed,"graph":graph,"source_pose":"fixture camera position and actual command angles; foreign poses decoded",
        "query_offset":offset,"heading":numbers[0].0,"pitch":query.eye_pitch,"range":query.range,"aperture":query.aperture,
        "profile":profile,"native_los_metadata_available":profile==0,"gates":gates,
        "candidates":candidates,"room_candidates":server_candidates,"selected":selected,"room_selected":server_selected,
        "expected":expected,"ground_aim_expects_empty":empty_expected,"actors":actor_rows})
}

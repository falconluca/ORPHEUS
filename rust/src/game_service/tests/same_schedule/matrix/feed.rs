//! Terminal weapon and independent native boost fields from an actual Matrix kill.
use super::*;
use super::super::indicators::native_wire;
#[derive(Default)]
pub(super) struct Observations {vm:Vec<Json>,ack:Vec<Json>,jam:Vec<Json>,wire:Vec<Json>,native_receipts:Vec<Json>,native_samples:Vec<Json>}
fn value(v:Option<&crate::script_wire::Value>)->Json {
    use crate::script_wire::Value as V;
    match v {None|Some(V::Null)=>Json::Null,Some(V::Entity(n))=>json!(*n),Some(V::Asset(n))=>json!(*n),
        Some(V::Array(a))=>json!(a.iter().map(|v|value(Some(v))).collect::<Vec<_>>()),other=>json!(format!("{other:?}"))}
}
impl Observations {
    pub(super) fn capture(&mut self,frame:u32,target:u32,sim:&crate::game_combat::RoomSimulation) {
        if !sim.is_bot_dead(target)||frame%3!=0{return;}
        if let Some(p)=sim.enemy_projections().unwrap().find(|p|p.snapshot.entity==target) {
            for (&id,i) in p.snapshot.instances.iter().filter(|(_,i)|matches!(i.graph,0xc18|0x1cf)) {
                let fields:Vec<_>=[392,9300,9296,9297,1821,510].into_iter().map(|v|(v,value(i.variables.get(&v)))).collect();
                self.vm.push(json!({"frame":frame,"instance":id,"graph":i.graph,"target":target,
                    "fields":fields,"pulses":i.states.iter().filter_map(|(raw,s)|match s.kind{
                        crate::script_init::StateKind::ClientPulse{count,..}=>Some((*raw,count)),_=>None}).collect::<Vec<_>>(),
                    "diagnostics":format!("{:?}",p.snapshot.diagnostics)}));
            }
        }
    }
    pub(super) fn received(&mut self,frame:u32,target:u32,schemas:&Schemas,packet:&Packet) {
        use crate::jam_codec::Value as V;
        for row in messages(schemas,packet).into_iter().filter(|row|row.message.id==25005) {
            let fields=&row.message.fields;let entity=|off|fields.get(&off).and_then(|v|if let V::Struct(f)=v{f.get(&0)}else{None})
                .and_then(|v|if let V::Unsigned(n)=v{Some(*n)}else{None});
            let scalar=|off|fields.get(&off).and_then(|v|if let V::Unsigned(n)=v{Some(*n)}else{None});
            self.jam.push(json!({"frame":frame,"killer":entity(0x80),"victim":entity(0x84),"loadout":scalar(0x78),
                "fields":format!("{fields:?}"),"sequence":row.sequence}));
        }
        for r in world_records(schemas,packet).into_iter().filter(|r|r.entity==target) {
            if let Some(chunk)=&r.script {self.native_receipts.push(native_wire::receipt(target,chunk));}
            self.wire.push(json!({"frame":frame,"health":r.total_health,"chunk":r.script.map(|s|(s.first,s.span))}));
        }
    }
    pub(super) fn acknowledged(&mut self,frame:u32,target:u32,world:&crate::game_replication::WorldDelivery) {
        // This callback already runs on actual sends. A second elapsed%6
        // filter can miss every packet when SEND_EVERY has a different phase.
        if let Some((last,snapshot))=world.acknowledged_scene_script_chunk(target) {
            self.native_samples.push(native_wire::sample(frame,last,snapshot,&[0xc18,0x1cf]));
            for (&id,i) in snapshot.instances.iter().filter(|(_,i)|matches!(i.graph,0xc18|0x1cf)) {
                let fields:Vec<_>=[392,9300,9296,9297,1821,510].into_iter().map(|v|(v,value(i.variables.values.get(&v)))).collect();
                self.ack.push(json!({"frame":frame,"target":target,"instance":id,"graph":i.graph,"fields":fields,
                    "active":snapshot.instance_states(id)}));
            }
        }
    }
    pub(super) fn result(self)->Json{json!({"vm":self.vm,"owner_observer_ack":self.ack,"jam":self.jam,"wire":self.wire,
        "native":{"receipts":self.native_receipts,"samples":self.native_samples}})}
}
#[test]
#[ignore="requires104319 actual Matrix cast and a lethal primary through production UDP ingress"]
fn prepared_matrix_lethal_keeps_weapon_and_native_boost_feed_fields() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let geometry=MatrixGeometry{name:"lethal_feed",lethal:true,..Default::default()};
    let control=matrix_weapon_trial(&assets,&schemas,false,geometry);let cast=matrix_weapon_trial(&assets,&schemas,true,geometry);
    let report=json!({"control":control,"cast":cast});matrix_trial_evidence("matrix-lethal-feed",&report);
    assert_eq!(report["control"]["enemy_dead"],false,"72damage must leave the90HP control alive");
    assert_eq!(report["cast"]["enemy_dead"],true,"native Matrix amplification must produce actual lethal health");
    assert_eq!(report["cast"]["panels_received"],1,"actual cast must create panel");
    let feed=&report["cast"]["feed"];let jam=feed["jam"].as_array().unwrap();
    native_wire::write(&root,"matrix-death-native-inputs.json",
        feed["native"]["receipts"].as_array().unwrap(),feed["native"]["samples"].as_array().unwrap());
    assert!(!feed["owner_observer_ack"].as_array().unwrap().is_empty(),
        "ACK observation prerequisite missing: inspect stream readiness and callback schedule");
    let row=jam.iter().find(|r|r["victim"]==report["cast"]["enemy"]).expect("lethal primary must deliver25005");
    let weapon=row["loadout"].as_u64().expect("actual weapon loadout");
    let authored_weapon=crate::script_graph::asset_guid(&assets.graphs().graph(0x1932).unwrap().node(10).unwrap().fields["m_6396149F"]["m_modifyHealth"]["m_loadout"]["m_loadout"]).unwrap();
    assert_eq!(weapon,authored_weapon,"native feed must retain the authored primary weapon");
    for kind in ["vm","owner_observer_ack"] {
        assert!(feed[kind].as_array().unwrap().iter().any(|r|r["fields"].as_array().unwrap().iter().any(|pair|
            pair[0]==9300&&pair[1]==weapon)),"native feed must carry the exact terminal weapon on{kind}");
    }
}

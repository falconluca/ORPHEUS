//! Actual input casts must not receive a blank motion state during native flight.
use super::*;
use std::collections::BTreeMap;
#[derive(Default)]
pub(super) struct Observations {
    native: BTreeMap<u32,u32>,
    frames: BTreeMap<u32,Json>,
    flights: Vec<Json>,
    positions: Vec<Json>,
    latest: Option<Json>,
    authored_states:Vec<Json>,
    release_definitions:BTreeMap<u32,u32>,
    predicted_releases:Vec<Json>,
}
impl Observations {
    pub(super) fn capture(&mut self, elapsed:u32, tick:u32, sim:&crate::game_combat::RoomSimulation) {
        let actors:Vec<_>=sim.scripted_projectile_positions()
            .map(|(actor,owner,_,point)| {
                if elapsed%6==0 {
                    if let Some(snapshot)=sim.room_entity_script_snapshot_for_test(actor) {
                        self.authored_states.push(json!({"elapsed":elapsed,"tick":tick,"actor":actor,
                            "diagnostics":format!("{:?}",snapshot.diagnostics),
                            "instances":snapshot.instances.iter().map(|(id,instance)|json!({
                                "id":id,"graph":instance.graph,
                                "variables":format!("{:?}",instance.variables),
                                "states":instance.states.iter().filter(|(_,state)|state.active)
                                    .map(|(raw,state)|json!({"raw":raw,"kind":format!("{:?}",state.kind)}))
                                    .collect::<Vec<_>>()
                            })).collect::<Vec<_>>()}));
                    }
                }
                json!({"actor":actor,"owner":owner,"point":point})
            }).collect();
        let physical:Vec<_>=sim.observed_flights_for_test().into_iter()
            .filter(|(def,_,_)|matches!(*def as u32,0x0946|0x1575|0x1ccb|0x1846))
            .map(|(def,point,velocity)|json!({"definition":def as u32,"point":point,"velocity":velocity})).collect();
        if actors.is_empty()&&physical.is_empty(){self.latest=None;return;}
        let settled=sim.settled_scripted_projectile_positions().next().is_some();
        let sample=json!({"elapsed":elapsed,"tick":tick,"actors":actors,"physical":physical,"settled":settled});
        self.frames.insert(tick,sample.clone());self.flights.push(sample.clone());self.latest=Some(sample);
    }
    pub(super) fn read(&mut self, elapsed:u32, record:&crate::game_service::tests::harness::WorldRecord) {
        if let Some(definition)=record.definition {
            self.release_definitions.insert(record.entity,definition);
        }
        if record.entity & 0xf000_0000 == 0xa000_0000 {
            if let Some(frame)=record.projectile_release {
                self.predicted_releases.push(json!({
                    "elapsed":elapsed,"entity":record.entity,
                    "delivery":if crate::game_replication::WorldDelivery::is_server_projectile_copy(record.entity) {
                        "observed"
                    } else { "predicted" },
                    "definition":self.release_definitions.get(&record.entity),
                    "frame":frame,"point":record.projectile_release_position,
                    "operation":record.operation
                }));
            }
        }
        if let Some(definition)=record.definition.filter(|d|matches!(*d,0x0946|0x1575|0x1ccb|0x1846)) {
            self.native.insert(record.entity,definition);
        }
        let Some(definition)=self.native.get(&record.entity) else{return;};
        if let Some((sample,point))=record.projectile_position {
            let state=self.frames.get(&sample).or(self.latest.as_ref());
            let moving=state.filter(|state|state["settled"]!=true)
                .and_then(|state|state["physical"].as_array()).is_some_and(|rows|
                rows.iter().filter(|row|row["definition"]==*definition).any(|row|
                    row["velocity"].as_array().is_some_and(|v|
                        v.iter().map(|x|x.as_f64().unwrap().powi(2)).sum::<f64>()>0.01)));
            self.positions.push(json!({"elapsed":elapsed,"sample":sample,"definition":definition,
                "entity":record.entity,"point":point,"physical_moving":moving,"native_velocity":record.projectile_velocity,
                "zeroes_motion":record.projectile_velocity.is_none_or(|v|v.iter().map(|x|x*x).sum::<f32>()<0.01),"authority":state}));
        }
    }
    pub(super) fn result(self)->Json {json!({"flights":self.flights,"positions":self.positions,"received":self.native,"authored_states":self.authored_states,"predicted_releases":self.predicted_releases})}
}
pub(super) fn save_report(name:&str,report:&Json) {
    if let Some(dir)=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR") {
        let dir=PathBuf::from(dir);std::fs::create_dir_all(&dir).unwrap();
        let destination=dir.join(name);let temporary=destination.with_extension("tmp");
        {let mut file=File::create(&temporary).unwrap();
         file.write_all(&serde_json::to_vec_pretty(report).unwrap()).unwrap();file.sync_all().unwrap();}
        std::fs::rename(&temporary,&destination).unwrap();
        std::fs::OpenOptions::new().read(true).write(true).open(&destination).unwrap().sync_all().unwrap();
    }
}
#[test]
#[ignore="requires prepared104319 and the real input/flight/native projection paths"]
fn prepared_native_projectile_corrections_preserve_airborne_motion() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let mut reports=Vec::new();
    for (name,slot,button) in [("Sombra","ability2",16),("Orisa","ultimate",32),("Mei","ultimate",32)] {
        let hero=assets.heroes().find_hero(name).unwrap().guid;
        let mut report=trial_with_pitch(&assets,&schemas,hero,name,slot,button,4800);
        report["hero"]=json!(name);reports.push(report);
    }
    save_report("projectile-motion-production.json",&json!(reports));
    for report in &reports {
        let motion=&report["native_motion"];
        assert!(motion["flights"].as_array().unwrap().iter().any(|frame|
            frame["physical"].as_array().is_some_and(|flights|!flights.is_empty())),
            "actual cast produced no physical flight: {}",report["hero"]);
        let premature:Vec<_>=motion["positions"].as_array().unwrap().iter()
            .filter(|sample|sample["physical_moving"]==true && sample["zeroes_motion"]==true).collect();
        assert!(premature.is_empty(),"{} receives blank-baseline position updates while still moving: {:?}",
            report["hero"],premature);
    }
}
#[test]
#[ignore="requires prepared104319 real Blizzard cast, map contact and authored field"]
fn prepared_mei_blizzard_applies_its_field_after_real_input_and_contact() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero=assets.heroes().find_hero("Mei").unwrap().guid;
    let control=trial_with_pitch(&assets,&schemas,hero,"Mei","ultimate",0,4800);
    let cast=trial_with_pitch(&assets,&schemas,hero,"Mei","ultimate",32,4800);
    let report=json!({"control":control,"cast":cast});
    save_report("mei-blizzard-production.json",&report);
    assert!(report["cast"]["charge_spent"].as_f64().unwrap()>90.,"Blizzard must consume ultimate charge");
    // The legacy launch counter filters the player's body prefix and excludes
    // predicted-owner paths. Require the actual native definition Create instead.
    assert!(report["cast"]["native_motion"]["received"].as_object().unwrap()
        .values().any(|definition|*definition==json!(0x0946)),
        "Blizzard must deliver its native flying entity");
    assert!(report["cast"]["native_motion"]["flights"].as_array().unwrap().iter().any(|frame|
        frame["physical"].as_array().unwrap().iter().any(|flight|flight["definition"]==0x0946)),
        "Blizzard must enter the ordinary physical flight path");
    // Authored65E:0 raises the actor by[0,2,0] after landing. Damage
    // alone cannot prove that MoveTo actually travelled rather than timed out.
    let samples=report["cast"]["native_motion"]["flights"].as_array().unwrap();
    let landed=samples.iter().find(|sample|sample["settled"]==true
        &&sample["actors"].as_array().is_some_and(|actors|!actors.is_empty()))
        .expect("Blizzard must settle before its authored rise");
    let actor=landed["actors"][0]["actor"].as_u64().unwrap();
    let landing_y=landed["actors"][0]["point"][1].as_f64().unwrap();
    let final_y=samples.iter().rev().flat_map(|sample|sample["actors"].as_array().unwrap())
        .find(|entry|entry["actor"].as_u64()==Some(actor)).unwrap()["point"][1].as_f64().unwrap();
    assert!((final_y-landing_y-2.0).abs()<0.03,
        "Blizzard must physically complete its authored2m rise: landed{landing_y}, final{final_y}");
    assert!(report["cast"]["enemy_health_lost"].as_f64().unwrap()
        >report["control"]["enemy_health_lost"].as_f64().unwrap()+10.,
        "authored Blizzard must affect its nearby enemy after collision: {report}");
}

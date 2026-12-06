use super::*;
use super::super::indicators::native_wire;

#[derive(Default)]
pub(super) struct Observations {
    flights: Vec<Json>,
    owner: Vec<Json>,
    delivery: Vec<Json>,
    native: std::collections::BTreeMap<u32,u32>,
    wire: Vec<Json>,
    boost: Vec<Json>,
    native_receipts: Vec<Json>,
    native_samples: Vec<Json>,
}
impl Observations {
    pub(super) fn capture(&mut self, frame:u32, sim:&crate::game_combat::RoomSimulation) {
        for (definition,position,velocity) in sim.observed_flights_for_test() {
            self.flights.push(json!({"frame":frame,"definition":definition as u32,
                "position":position,"velocity":velocity}));
        }
        let Some(snapshot)=sim.player_body_by_owner(player_entity(0))
            .and_then(|body|body.runtime.as_ref()).and_then(|rt|rt.snapshot()) else {return};
        let states:Vec<_>=snapshot.instances.iter().filter(|(_,i)|matches!(i.graph,0x0bd4|0x0cf5|0x0ccb))
            .map(|(&id,i)|json!({"instance":id,"graph":i.graph,
                "active":i.states.iter().filter_map(|(&raw,s)|s.active.then_some(raw)).collect::<Vec<_>>() }))
            .collect();
        self.owner.push(json!({"frame":frame,"states":states,
            "muzzle_handle":format!("{:?}",snapshot.effective_entity_variables().get(&49)),
            "diagnostics":snapshot.diagnostics.iter().map(|d|format!("{d:?}")).collect::<Vec<_>>() }));
    }
    pub(super) fn read_wire(&mut self, frame:u32, record:&crate::game_service::tests::harness::WorldRecord) {
        if let Some(definition)=record.definition.filter(|definition|
            matches!(definition,0x1729|0x172c|0x1846|0x1ccb|0x174e|0x14a1)) {
            self.native.insert(record.entity,definition);
        }
        let Some(definition)=self.native.get(&record.entity) else {return;};
        if let Some(chunk) = record.script.as_ref() {
            let mut receipt = native_wire::receipt(record.entity, chunk);
            receipt["frame"] = json!(frame);
            receipt["definition"] = json!(definition);
            receipt["packet_frame"] = json!(record.packet_frame);
            self.native_receipts.push(receipt);
        }
        if record.definition.is_some() || record.projectile_position.is_some()
            || record.projectile_release.is_some() || record.operation==Some(3) {
            self.wire.push(json!({"frame":frame,"entity":record.entity,"definition":definition,
                "create":record.definition.is_some(),"destroy":record.operation==Some(3),
                "release":record.projectile_release,"release_position":record.projectile_release_position,
                "position":record.projectile_position.map(|(_,point)|point)}));
        }
    }

    pub(super) fn probe_boost(&mut self, elapsed:u32, frame:u32,
        sim:&mut crate::game_combat::RoomSimulation, ally:u32, enemy:u32) {
        let caster=sim.player_body_by_owner(player_entity(0)).unwrap().mover.pose().position;
        if elapsed==200 {sim.body_mut(ally).unwrap().position=[caster[0]+60.,caster[1],caster[2]];}
        if elapsed==260 {sim.body_mut(ally).unwrap().position=[caster[0]-4.,caster[1],caster[2]+3.];}
        if elapsed==320 {
            let devices:Vec<_>=sim.initial_creates().unwrap().into_iter().filter_map(|update|
                matches!(update.operation.as_ref(),Some(crate::world::Operation::Create(create))
                    if create.definition as u32==0x174e).then_some(update.entity)).collect();
            let spatial=sim.spatial_frame().unwrap();
            let mut damage=RoomScriptRequests::default();
            for device in devices {assert!(damage.queue_health(&spatial,device,-1000.));}
            sim.settle_test_script_requests(enemy,damage.take(),frame).unwrap();
        }
        if !matches!(elapsed,80|180|240|300|380) {return;}
        let before=sim.body_healths().unwrap()[&enemy];
        let status=sim.enemy_projections().unwrap().find(|projection|projection.snapshot.entity==ally)
            .map(|projection|projection.snapshot.instances.values().filter(|instance|instance.graph==0x0d01)
                .map(|instance|json!({"active":instance.states.get(&3).is_some_and(|state|state.active),
                    "variables":([27,40,41,174].into_iter().map(|key|
                        (key,format!("{:?}",instance.variables.get(&key)))).collect::<Vec<_>>())})).collect::<Vec<_>>())
            .unwrap_or_default();
        let device:Vec<_>=sim.initial_creates().unwrap().into_iter().filter_map(|update|
            match update.operation {Some(crate::world::Operation::Create(create)) if create.definition as u32==0x174e
                =>Some(json!({"entity":update.entity,"position":create.position})),_=>None}).collect();
        let spatial=sim.spatial_frame().unwrap();
        let mut damage=RoomScriptRequests::default();
        assert!(damage.queue_contact_damage(&spatial,frame,20.,&[(enemy,None)]));
        sim.settle_test_script_requests(ally,damage.take(),frame).unwrap();
        let after=sim.body_healths().unwrap()[&enemy];
        self.boost.push(json!({"frame":elapsed,"source":ally,"target":enemy,"caster":caster,
            "recipient":sim.body_mut(ally).unwrap().position,"device":device,"status":status,
            "requested_damage":20.,"health_before":before,"health_after":after,"damage":before-after}));
    }

    pub(super) fn read_delivery(&mut self, frame:u32, world:&crate::game_replication::WorldDelivery) {
        self.delivery.push(json!({"frame":frame,"received":world.owner_projectile_diagnostics_for_test()}));
        for (&wire, &definition) in &self.native {
            if !matches!(definition, 0x174e | 0x14a1) { continue; }
            if let Some((last, snapshot)) = world.acknowledged_scene_script_chunk(wire) {
                let mut sample = native_wire::sample(frame, last, snapshot, &[]);
                sample["definition"] = json!(definition);
                sample["states"] = json!(snapshot.instances.iter().map(|(&id, instance)| {
                    json!({"instance":id, "graph":instance.graph,
                        "active":instance.states.iter().filter_map(|(&raw, state)| state.active.then_some(raw)).collect::<Vec<_>>()})
                }).collect::<Vec<_>>());
                self.native_samples.push(sample);
            }
        }
    }
    pub(super) fn result(self)->Json {json!({"flights":self.flights,"owner_states":self.owner,"delivery":self.delivery,"wire":self.wire,"boost":self.boost,
        "native_receipts":self.native_receipts,"native_samples":self.native_samples})}
}

#[test]
#[ignore="requires the prepared 104319 Orisa and Practice Range"]
fn prepared_orisa_supercharger_and_weapon_pose_diagnostics() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero=assets.heroes().find_hero("Orisa").unwrap().guid;
    let mut reports=Vec::new();
    for (slot,button) in [("ultimate",32),("primary",1),("pull",2),("barrier",16)] {
        let data=trial(&assets,&schemas,hero,"Orisa",slot,button);
        eprintln!("Orisa {slot}: casts={} flights={} creates={} simulation={}",
            data["accepted_logical_buttons"],data["orisa"]["flights"].as_array().unwrap().len(),
            data["pet_wire"].as_array().unwrap().len(),data["pet_simulation"].as_array().unwrap().len());
        reports.push(data);
    }
    if let Some(dir)=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR") {
        let dir=PathBuf::from(dir);std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Orisa-presentation-diagnostics.json"),
            serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
    }
    for (index, report) in reports.iter().enumerate() {
        let receipts = report["orisa"]["native_receipts"].as_array().unwrap();
        let samples = report["orisa"]["native_samples"].as_array().unwrap();
        native_wire::write(&root, &format!("Orisa-native-presentation-{index}.json"), receipts, samples);
    }
    let native_contract: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/orisa-native-actor-presentation-v1.json")).unwrap();
    for actor in native_contract["prepared_104319"].as_array().unwrap() {
        let report = &reports[actor["report_index"].as_u64().unwrap() as usize];
        let definition = actor["definition"].as_u64().unwrap();
        let receipts: Vec<_> = report["orisa"]["native_receipts"].as_array().unwrap().iter()
            .filter(|row| row["definition"].as_u64() == Some(definition)).collect();
        let samples: Vec<_> = report["orisa"]["native_samples"].as_array().unwrap().iter()
            .filter(|row| row["definition"].as_u64() == Some(definition)).collect();
        assert!(receipts.len() >= actor["minimum_received_chunks"].as_u64().unwrap() as usize,
            "placed {} actor{definition:04X} receives no native StateScript presentation",
            actor["slot"]);
        assert!(samples.len() >= actor["minimum_acknowledged_samples"].as_u64().unwrap() as usize,
            "placed {} actor{definition:04X} never receives an acknowledged presentation",
            actor["slot"]);
        assert!(samples.iter().any(|sample| sample["instances"].as_array().unwrap().iter()
            .any(|instance| instance["graph"] == actor["root_graph"])),
            "placed actor{definition:04X} is missing its authored native presentation graph");
    }
    let ult=&reports[0];
    let caster=serde_json::from_value::<[f64;3]>(ult["caster_origin"].clone()).unwrap();
    let device:Vec<_>=ult["pet_simulation"].as_array().unwrap().iter()
        .filter(|s|s["definition"]==0x174e).collect();
    assert!(!device.is_empty(),"Supercharger never reaches a room actor");
    let first=serde_json::from_value::<[f64;3]>(device[0]["position"].clone()).unwrap();
    eprintln!("Supercharger first model origin {first:?}; caster {caster:?}");
    assert!((first[0]-caster[0]).hypot(first[2]-caster[2])<5.,
        "Supercharger appears far from its cast: {first:?} versus {caster:?}");
    let wire=ult["orisa"]["wire"].as_array().unwrap();
    let aliases:Vec<_>=wire.iter().filter(|sample|sample["definition"]==0x1ccb && sample["create"]==true)
        .filter_map(|sample|sample["entity"].as_u64()).collect();
    assert!(!aliases.is_empty(),"the predicted Supercharger throw needs a native confirmation");
    assert!(aliases.iter().all(|entity|wire.iter().any(|sample|sample["entity"]==*entity
        && (sample["release"].is_number() || sample["destroy"]==true))),
        "the travelling throw must retire independently of the landed device");
    // Predicted impact releases suppress an extra native world-space effect.
    // The physical throw and landed actor must meet independently of that wire XYZ.
    let release_fixture:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/projectile-predicted-release-visual-v1.json")).unwrap();
    let hidden=&release_fixture["expected"]["suppressed_extra_effect_position"];
    for alias in &aliases {
        let ended=wire.iter().find(|sample|sample["entity"]==*alias && sample["release"].is_number())
            .expect("each native prediction must receive a terminal state");
        assert_eq!(ended["destroy"],true,"the confirmed travelling alias must retire");
        assert_eq!(&ended["release_position"],hidden,
            "the predicted throw must not replay its impact at world XYZ: alias{alias:x}");
    }
    let landed_frame=device[0]["frame"].as_u64().unwrap();
    let landing_flight=ult["native_motion"]["flights"].as_array().unwrap().iter().rev()
        .find_map(|sample|sample["physical"].as_array().unwrap().iter()
            .find(|flight|flight["definition"]==0x1ccb).map(|flight|(sample,flight)))
        .expect("the authored Supercharger throw must traverse physical space");
    assert_eq!(landing_flight.0["elapsed"].as_u64().unwrap()+1,landed_frame,
        "the landed device must appear on the physical contact tick");
    let contact=serde_json::from_value::<[f64;3]>(landing_flight.1["point"].clone()).unwrap();
    assert!((contact[0]-first[0]).hypot(contact[1]-first[1]).hypot(contact[2]-first[2])<0.01,
        "the physical throw must meet its landed device: contact{contact:?}, device{first:?}");
    let device_entity=device[0]["entity"].as_u64().unwrap();
    for sample in &device {
        let point=serde_json::from_value::<[f64;3]>(sample["position"].clone()).unwrap();
        assert_eq!(sample["entity"].as_u64(),Some(device_entity));
        assert!((point[0]-first[0]).hypot(point[1]-first[1]).hypot(point[2]-first[2])<0.001,
            "the landed Supercharger must stay at its physical landing point");
    }
    let device_creates:Vec<_>=ult["pet_wire"].as_array().unwrap().iter()
        .filter(|sample|sample["definition"]==0x174e && sample["operation"]==1).collect();
    assert_eq!(device_creates.len(),1,"one landed device must be delivered");
    assert_eq!(device_creates[0]["entity"].as_u64(),Some(device_entity));
    let received=serde_json::from_value::<[f64;3]>(device_creates[0]["origin"].clone()).unwrap();
    assert!((received[0]-first[0]).hypot(received[1]-first[1]).hypot(received[2]-first[2])<0.001,
        "the received device origin must match the physical landing point");
    let delivery=reports[1]["orisa"]["delivery"].as_array().unwrap();
    assert!(delivery.iter().filter(|sample|sample["frame"].as_u64().unwrap()>=140).all(|sample|
        sample["received"]["orisa_firing"]==false && sample["received"]["orisa_muzzle"]==json!([])),
        "the acknowledged owner firing presentation lingers after release");
    let primary=&reports[1]["orisa"]["owner_states"];
    let active_after_release:Vec<_>=primary.as_array().unwrap().iter()
        .filter(|s|s["frame"].as_u64().unwrap()>=140)
        .filter(|s|s["states"].as_array().unwrap().iter().any(|i|i["graph"]==0x0bd4
            &&i["active"].as_array().unwrap().contains(&json!(24)))).collect();
    assert!(active_after_release.is_empty(),"Orisa volley remains active after FIRE release");
}

#[test]
#[ignore="requires prepared104319 Supercharger and Practice Range"]
fn prepared_supercharger_boosts_an_allied_recipient_only_while_its_device_aura_applies() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero=assets.heroes().find_hero("Orisa").unwrap().guid;
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/orisa-supercharger-aura-v1.json")).unwrap();
    let data=trial(&assets,&schemas,hero,"Orisa","supercharger_boost",32);
    if let Some(dir)=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR") {
        let dir=PathBuf::from(dir);std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Orisa-supercharger-boost.json"),serde_json::to_vec_pretty(&data).unwrap()).unwrap();
    }
    let samples=data["orisa"]["boost"].as_array().unwrap();
    eprintln!("Supercharger mechanical boost samples {samples:?}");
    assert_eq!(samples.len(),5);
    for (sample,expected) in samples.iter().zip(fixture["expected_damage"].as_array().unwrap()) {
        assert!((sample["damage"].as_f64().unwrap()-expected.as_f64().unwrap()).abs()<0.01,
            "unexpected mechanical boost at frame{}",sample["frame"]);
    }
    for index in [1,3] {assert!(samples[index]["status"].as_array().unwrap().iter()
        .any(|status|status["active"]==true));}
    assert!(samples[4]["device"].as_array().unwrap().is_empty());
}

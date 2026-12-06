use super::*;

#[test]
#[ignore = "requires the stock 104319 support graphs and Practice Range"]
fn prepared_support_healing_reaches_wounded_allies() {
    let cases: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/support-healing-coverage-v1.json"
    )).unwrap();
    let root = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&root).unwrap();
    let schemas = Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let mut failures = Vec::new();
    let mut report = Vec::new();
    for case in cases["cases"].as_array().unwrap() {
        let name = case["hero"].as_str().unwrap();
        let slot = case["slot"].as_str().unwrap();
        let hero = assets.heroes().find_hero(name).unwrap().guid;
        let pitch = case["pitch"].as_i64().unwrap() as i16;
        let cast = trial_with_pitch(&assets, &schemas, hero, name, slot,
            case["buttons"].as_u64().unwrap() as u32, pitch);
        let healed = cast["ally_health_gained"].as_f64().unwrap();
        let credited = cast["healing_credit"].as_f64().unwrap();
        if healed < case["minimum_healing"].as_f64().unwrap() || credited <= 0. {
            failures.push(format!("{name} {slot} pitch{pitch}: health+{healed:.2}, credit+{credited:.2}"));
        }
        let row = json!({"hero":name,"slot":slot,"pitch":pitch,"healed":healed,
            "credited":credited,"enemy_loss":cast["enemy_health_lost"],
            "feedback":cast["feedback"],"scene":cast["scene"]});
        eprintln!("{row}");
        report.push(row);
    }
    std::fs::write(root.parent().unwrap().join("support-healing.json"),
        serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    assert!(failures.is_empty(), "healing did not reach the wounded ally: {failures:?}");
}

#[derive(Default)]
pub(super) struct LampObservations {
    samples: Vec<Json>,
    inside_damage: Option<(f64,f64)>,
    player_inside_damage: Option<(f64,f64,f64)>,
    player_floor_at_end: Option<f64>,
    outside_damage: Option<f64>,
    recipient_seen: bool,
    enemy_floor: bool,
    device_seen: bool,
    device_at_end: bool,
}

impl LampObservations {
    pub(super) fn capture(&mut self, elapsed:u32, frame:u32,
        sim:&mut crate::game_combat::RoomSimulation, ally:u32, enemy:u32) {
        use crate::script_wire::Value as V;
        let read_floor=|wire| {
            sim.enemy_projections().unwrap().find(|p|p.snapshot.entity==wire).and_then(|p|{
                let snapshot=p.snapshot;
                let variables=snapshot.effective_entity_variables();
                let value=variables.get(&19452);
                match value {Some(V::Float(n))=>Some(*n),Some(V::Integer(n))=>Some(*n as f64),_=>None}
            })
        };
        let floor=read_floor(ally).filter(|v|*v>0.);
        let player=sim.player_body_by_owner(player_entity(0)).and_then(|actor| {
            let hp=actor.vitals()?;
            let snapshot=actor.runtime.as_ref()?.snapshot()?;
            let value=snapshot.effective_entity_variables().get(&19452)?.clone();
            let floor=match value { V::Float(n)=>n, V::Integer(n)=>n as f64,_=>return None };
            (floor>0.).then_some((actor.id.entity,floor,hp.maximum()))
        });
        self.player_floor_at_end=player.map(|(_,floor,_)|floor);
        self.enemy_floor|=read_floor(enemy).is_some_and(|n|n>0.);
        self.recipient_seen|=sim.enemy_projections().unwrap().find(|p|p.snapshot.entity==ally)
            .is_some_and(|p|p.snapshot.instances.values().any(|i|i.graph==0x1763&&i.states.values().any(|s|s.active)));
        let devices:Vec<_>=sim.initial_creates().unwrap().into_iter().filter_map(|u|{
            let crate::world::Operation::Create(c)=u.operation? else{return None;};
            (c.definition as u16==0x29a9).then_some((u.entity,c.position))
        }).collect();
        self.device_seen|=!devices.is_empty();
        self.device_at_end=!devices.is_empty();
        if self.inside_damage.is_none() && elapsed>=180 && floor.is_some() {
            let mut request=RoomScriptRequests::default();
            assert!(request.queue_health(&sim.spatial_frame().unwrap(),ally,-5000.));
            sim.settle_test_script_requests(enemy,request.take(),frame).unwrap();
            self.inside_damage=Some((sim.body_healths().unwrap()[&ally],floor.unwrap()));
        }
        if self.player_inside_damage.is_none() && elapsed>=190 {
            if let Some((wire,floor,max))=player {
                let mut request=RoomScriptRequests::default();
                assert!(request.queue_health(&sim.spatial_frame().unwrap(),wire,-5000.));
                sim.settle_test_script_requests(enemy,request.take(),frame).unwrap();
                let hp=sim.player_body_by_owner(player_entity(0)).unwrap().vitals().unwrap().total();
                self.player_inside_damage=Some((hp,floor,max));
            }
        }
        if elapsed==350 {
            let body=sim.body_mut(ally).unwrap();
            body.position[0]-=40.;
        }
        if elapsed>=375 && self.inside_damage.is_some() && self.outside_damage.is_none() && floor.is_none() {
            let mut request=RoomScriptRequests::default();
            assert!(request.queue_health(&sim.spatial_frame().unwrap(),ally,-5000.));
            sim.settle_test_script_requests(enemy,request.take(),frame).unwrap();
            self.outside_damage=Some(sim.body_healths().unwrap()[&ally]);
        }
        if elapsed%10==0 {
            let scripts:Vec<_>=devices.iter().map(|(wire,_)| {
                let snapshot=sim.room_entity_script_snapshot_for_test(*wire);
                json!({"entity":wire,"graphs":snapshot.map(|s|s.instances.values().map(|i|i.graph).collect::<Vec<_>>()),
                    "diagnostics":snapshot.map(|s|format!("{:?}",s.diagnostics)),
                    "variables":snapshot.map(|s|format!("{:?}",s.effective_entity_variables())),
                    "instances":snapshot.map(|s|s.instances.iter().map(|(id,i)|json!({
                        "id":id,"graph":i.graph,"variables":format!("{:?}",i.variables),
                        "resolved":format!("{:?}",s.resolved_bindings.iter().filter(|((source,_),_)|source==id).collect::<Vec<_>>()),
                        "active":i.states.iter().filter_map(|(raw,state)|state.active.then_some(json!([raw,format!("{:?}",state.kind)]))).collect::<Vec<_>>()
                    })).collect::<Vec<_>>())})
            }).collect();
            self.samples.push(json!({"frame":elapsed,"devices":devices,"scripts":scripts,"floor":floor,
                "ally_health":sim.body_healths().unwrap().get(&ally)}));
        }
    }
    pub(super) fn result(&self)->Json {
        json!({"inside_damage":self.inside_damage,"player_inside_damage":self.player_inside_damage,
            "player_floor_at_end":self.player_floor_at_end,"outside_damage":self.outside_damage,
            "recipient_seen":self.recipient_seen,"enemy_floor":self.enemy_floor,"device_seen":self.device_seen,
            "device_at_end":self.device_at_end,"samples":self.samples})
    }
}

#[test]
#[ignore="requires the prepared build104319 field, recipient and Practice Range"]
fn prepared_baptiste_field_applies_and_removes_authored_minimum_health() {
    let case:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/baptiste-authored-health-floor-v1.json")).unwrap();
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero=assets.heroes().find_hero("Baptiste").unwrap().guid;
    let data=trial_with_pitch(&assets,&schemas,hero,"Baptiste","lamp",16,4800);
    std::fs::write(root.parent().unwrap().join("baptiste-field.json"),serde_json::to_vec_pretty(&data).unwrap()).unwrap();
    let field=&data["lamp"];
    eprintln!("Baptiste field result seen{} recipient{} inside{} outside{} last{}",field["device_seen"],field["recipient_seen"],field["inside_damage"],field["outside_damage"],field["device_at_end"]);
    assert!(field["device_seen"].as_bool().unwrap(),"E never created the native device");
    assert!(data["owner_creates"].as_array().unwrap().contains(&case["field_definition"]),"device was not delivered");
    assert!(field["recipient_seen"].as_bool().unwrap(),"recipient script never reached an ally");
    let inside=field["inside_damage"].as_array().expect("no protection inside authored field");
    assert!((inside[0].as_f64().unwrap()-inside[1].as_f64().unwrap()).abs()<0.01);
    let player=field["player_inside_damage"].as_array().expect("player did not receive field protection");
    assert!((player[0].as_f64().unwrap()-player[1].as_f64().unwrap()).abs()<0.01);
    assert!((player[1].as_f64().unwrap()-player[2].as_f64().unwrap()*case["fraction"].as_f64().unwrap()).abs()<0.01);
    assert_eq!(field["player_floor_at_end"],Json::Null);
    assert_eq!(field["outside_damage"],json!(0.));
    assert_eq!(field["enemy_floor"],json!(false));
    assert_eq!(field["device_at_end"],json!(false));
}

use super::*;

struct PetOwnerHost {
    creator:u32,
    controller:u32,
    spawns:Vec<PetSpawn>,
    primary_unavailable:bool,
}

impl World for PetOwnerHost {
    fn admits_generic_player_runtime(&self,site:Site)->bool {site.entity==self.creator}
    fn related_entity(&mut self,site:Site,relation:script_expr::EntityRelation,entity:u32)->Option<u32> {
        if site.entity!=self.creator || entity!=self.creator {return None;}
        match relation {
            script_expr::EntityRelation::CurrentPossessor=>Some(self.controller),
            script_expr::EntityRelation::AiControlEntity=>Some(0),
            _=>None,
        }
    }
    fn creation_primary_possessor(&mut self,site:Site,entity:u32)->Option<u32> {
        (!self.primary_unavailable && site.entity==self.creator && entity==self.creator)
            .then_some(self.controller)
    }
    fn spawn_pet(&mut self,site:Site,spawn:PetSpawn)->Option<u32> {
        assert_eq!(site.entity,self.creator);
        self.spawns.push(spawn);
        Some(0xc008_7100)
    }
    fn position(&mut self,_:u32)->Option<[f64;3]> {None}
    fn entity_variable(&mut self,_:u32,_:u32)->Option<Value> {None}
}

#[test]
fn authored_pet_owner_is_captured_for_action_and_state_without_replacing_creator() {
    let contract:Json=serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/pet-authored-owner-v1.json"))).unwrap();
    let input=&contract["input"];
    let creator=input["creator"].as_u64().unwrap() as u32;
    let controller=input["controller"].as_u64().unwrap() as u32;
    let foreign=input["foreign"].as_u64().unwrap() as u32;
    for stateful in [false,true] {
        for case in input["cases"].as_array().unwrap() {
            let owner_config=match case["config"].as_str().unwrap() {
                "controller"=>json!({"$":"STU_F7262B36","m_801B298F":{"$":"STU_B5A0CAF0"}}),
                "primary"=>json!({"$":"STU_DB742151","m_entity":{"$":"STU_B5A0CAF0"}}),
                "primary-wrapped"=>json!({"$":"STU_06610EBC","m_configVars":[
                    {"$":"STU_DB742151","m_entity":{"$":"STU_B5A0CAF0"}},
                    {"$":"STUConfigVarInt","m_value":-1}]}),
                "variable"=>var(700,false),
                "absent"=>Json::Null,
                _=>unreachable!(),
            };
            let value=match case["value"].as_str().unwrap() {
                "controller"=>Value::Entity(controller),
                "foreign"=>Value::Entity(foreign),
                "array"=>Value::Array(vec![Value::Array(vec![Value::Entity(foreign)]),Value::Entity(controller)]),
                "zero"=>Value::Entity(0),
                "invalid"=>Value::Entity(u32::MAX),
                "integer"=>Value::Integer(i64::from(controller)),
                _=>unreachable!(),
            };
            let mut spawn=node(1,if stateful {"STUStatescriptStatePet"} else {"STU_B6E3C77D"},
                stateful.then_some(0),json!({
                    "m_entityDefinition":{"$":"STU_8556841E","m_entityDef":input["definition"]},
                    "m_D749D7D8":owner_config,
                    "m_B3019338":var(701,false),
                }));
            spawn["fields"]["m_ADEB6E05"]=json!(!stateful);
            let graphs=store(vec![graph(1,vec![node(0,"STUStatescriptEntry",None,
                json!({"m_outPlug":plug(&[(1,if stateful {"m_beginPlug"} else {"m_inPlug"}),
                    (2,"m_beginPlug")],&[])})),spawn,
                node(2,"STUStatescriptState",Some(u16::from(stateful)),json!({}))],
                if stateful {json!([1,2])} else {json!([2])},json!([0]))]);
            let mut root=Root::new(1,1);
            root.variables.insert(700,value);
            let mut host=PetOwnerHost{creator,controller,spawns:Vec::new(),
                primary_unavailable:case["primary_unavailable"].as_bool().unwrap_or(false)};
            let component=Component::start(Arc::new(graphs),creator,Variables::new(),vec![root],0,
                &mut host,MAX_INIT_WORK).unwrap();
            let snapshot=component.snapshot().unwrap();
            assert_eq!(host.spawns.len(),usize::from(case["spawn"].as_bool().unwrap()),"{stateful} {case}");
            if let Some(spawn)=host.spawns.first() {
                assert_eq!(spawn.owner,case["owner"].as_u64().map(|n|n as u32),"{case}");
                assert_eq!(snapshot.instances[&1].variables.get(&701),Some(&Value::Entity(0xc008_7100)));
                assert!(snapshot.diagnostics.is_empty(),"{case}: {:?}",snapshot.diagnostics);
            } else {
                assert!(!snapshot.diagnostics.is_empty(),"invalid owner must not become a creator fallback");
                assert!(!snapshot.instances[&1].variables.contains_key(&701));
            }
            let legacy=json!({"$":"STU_DB742151","m_entity":{"$":"STU_B5A0CAF0"}});
            assert_eq!(component.evaluate_state_config(1,u16::from(stateful),&legacy,&mut host),
                Ok(Value::Entity(0)),"the new creation API must not alter the general expression provider");
        }
    }
}

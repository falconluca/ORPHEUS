use super::*;

#[test]
fn create_subject_is_independent_of_authored_hardpoint_and_support_attachment() {
    let case:Json=serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),"/../../../fixtures/behavior/projectile-native-continuation-v1.json"
    ))).unwrap();
    #[derive(Default)]
    struct Pets(Vec<PetSpawn>);
    impl World for Pets {
        fn position(&mut self,_entity:u32)->Option<[f64;3]> {None}
        fn entity_variable(&mut self,_entity:u32,_id:u32)->Option<Value> {None}
        fn admits_generic_player_runtime(&self,_site:Site)->bool {true}
        fn spawn_pet(&mut self,_site:Site,spawn:PetSpawn)->Option<u32> {
            self.0.push(spawn);Some(500)
        }
    }
    for placement in case["input"]["placements"].as_array().unwrap() {
        let base=placement["node_base"].as_u64().unwrap() as u16;
        for input in case["input"]["cases"].as_array().unwrap() {
            let mut fields=json!({
                "m_entityDefinition":{"$":"STU_8556841E","m_entityDef":"0x0400000000007D01"},
                "m_AA26E7DD":{"$":"STU_B5A0CAF0"},
                "m_position":{"$":"STUConfigVarVec3","m_value":{"$":"teVec3","X":3,"Y":4,"Z":5}},
                "m_B3019338":var(101,true)
            });
            if input["kind"]=="hardpoint" {
                fields["m_888BCD8B"]=json!({"$":"STUConfigVarHardPoint","m_hardPoint":"0x0DC0000000000001"});
            }
            if input["kind"]=="support" {fields["m_822A9EA3"]=json!({"$":"STU_B5A0CAF0"});}
            let mut create=node(base+1,"STU_B6E3C77D",None,fields);
            create["fields"]["m_ADEB6E05"]=json!(true);
            let index=placement["graph"].as_u64().unwrap() as u32;
            let mut model=graph(index,vec![
                node(base,"STUStatescriptEntry",None,json!({
                    "m_outPlug":plug(&[(base+1,"m_inPlug")],&[])
                })),create
            ],json!([]),json!([base]));
            model["items"]=json!(base+2);
            let mut world=Pets::default();
            let component=Component::start(Arc::new(store(vec![model])),42,Variables::new(),
                vec![Root::new(1,index)],0,&mut world,MAX_INIT_WORK).unwrap();
            let [spawn]=world.0.as_slice() else {panic!("expected one authored creation");};
            assert_eq!(spawn.attach,if input["attach"]==true {Some(42)}else{None});
            assert_eq!(spawn.bone_attached,input["bone"].as_bool().unwrap());
            assert_eq!(spawn.position,Some([3.,4.,5.]));
            assert_eq!(component.snapshot().unwrap().variables.get(&101),Some(&Value::Entity(500)));
            assert!(component.snapshot().unwrap().diagnostics.is_empty());
        }
    }
}

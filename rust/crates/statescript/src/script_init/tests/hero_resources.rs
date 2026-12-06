use super::*;
use crate::script_graph::asset_guid;

#[test]
fn hero_resources_follow_authored_primary_bodies_and_preserve_caller_values() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/script-hero-gameplay-resource-v1.json"
    )).unwrap();
    let hero_resource = |hero| json!({"$":"STUConfigVarHero","m_hero":hero,"m_resourceKey":null});
    let primary = |hero: Json| json!({"$":"STU_94AED9DC","m_hero":hero,"m_resourceKey":null});
    let literal = |asset| json!({"$":"STU_43CF7A79","m_entityDef":asset,"m_resourceKey":null});
    let current_hero = json!({"$":"STU_93DCDDFD","m_entity":{"$":"STU_B5A0CAF0"},"m_resourceKey":null});
    let values = [primary(current_hero),literal(case["literal"].clone()),
        primary(hero_resource(case["unknown_hero"].clone())),
        primary(hero_resource(Json::Null)),literal(Json::Null)];
    let mut nodes=vec![node(0,"STUStatescriptEntry",None,json!({
        "m_outPlug":{"$":"Plug","links":[[1,"m_inPlug"]]}
    }))];
    for (index,value) in values.into_iter().enumerate() {
        let position=index as u16+1;
        let links=if index<4 {json!([[position+1,"m_inPlug"]])} else {json!([])};
        nodes.push(node(position,"STUStatescriptActionSetVar",None,json!({
            "m_out_Var":{"$":"STUConfigVarDynamic","m_identifier":920+index,"m_60DB8F99":0},
            "m_value":value,"m_outPlug":{"$":"Plug","links":links}
        })));
    }
    let mut bodies=serde_json::Map::new();
    for pair in case["pairs"].as_array().unwrap() {
        bodies.insert(pair["body"].as_str().unwrap().into(),json!({
            "hero":pair["hero"],"name":"synthetic primary body","graphs":[],"manager":null,"weapons":[]
        }));
    }
    let mut bundle=json!({"version":1,"graphs":[graph(24,nodes,json!([]),json!([0]))],
        "bodies":bodies,"missing":[]});
    struct Subject {hero:u64}
    impl World for Subject {
        fn entity_variable(&mut self, _entity: u32, _id: u32) -> Option<Value> { None }
        fn position(&mut self, _entity: u32) -> Option<[f64; 3]> { None }
        fn entity_hero(&self,site:Site,entity:u32)->Option<u64> {
            (entity==site.entity).then_some(self.hero)
        }
    }
    for pair in case["pairs"].as_array().unwrap() {
        let hero=asset_guid(&pair["hero"]).unwrap();
        let body=asset_guid(&pair["body"]).unwrap();
        let graphs=GraphStore::from_json(&serde_json::to_vec(&bundle).unwrap()).unwrap();
        assert_eq!(graphs.hero_gameplay_entity(hero),Some(body));
        let snapshot=initialize(&graphs,0xa000_0101,Variables::new(),vec![Root::new(1,24)],
            &mut Subject {hero},MAX_INIT_WORK).unwrap();
        assert!(snapshot.diagnostics.is_empty(),"{:?}",snapshot.diagnostics);
        let variables=&snapshot.instances[&1].variables;
        assert_eq!(variables.get(&920),Some(&Value::Asset(body)));
        assert_eq!(variables.get(&921),Some(&Value::Asset(asset_guid(&case["literal"]).unwrap())));
        // SetVar seeds evaluation with integer zero; failed native resource
        // lookup preserves that caller value rather than imposing a null.
        assert_eq!(variables.get(&922),Some(&Value::Integer(0)));
        assert_eq!(variables.get(&923),Some(&Value::Integer(0)));
        assert_eq!(variables.get(&924),Some(&Value::Asset(0)));
    }
    struct Catalog<'a>(&'a GraphStore);
    impl crate::script_expr::Context for Catalog<'_> {
        fn hero_gameplay_entity(&mut self,hero:u64)->Option<u64> {
            self.0.hero_gameplay_entity(hero)
        }
    }
    let graphs=GraphStore::from_json(&serde_json::to_vec(&bundle).unwrap()).unwrap();
    let unknown=primary(hero_resource(case["unknown_hero"].clone()));
    let initial=case["failed_lookup_initial_value"].as_i64().unwrap();
    assert_eq!(crate::script_expr::evaluate_scalar_with_initial(&unknown,&mut Catalog(&graphs),
        Value::Integer(initial)).unwrap(),Value::Integer(initial));
    assert_eq!(crate::script_expr::evaluate(&unknown,&mut Catalog(&graphs)).unwrap(),Value::Null);

    // Ambiguous input metadata cannot silently pick a different hero form.
    bundle["bodies"]["0x0400000000007111"]=bundle["bodies"][case["pairs"][0]["body"].as_str().unwrap()].clone();
    let graphs=GraphStore::from_json(&serde_json::to_vec(&bundle).unwrap()).unwrap();
    assert_eq!(graphs.hero_gameplay_entity(asset_guid(&case["pairs"][0]["hero"]).unwrap()),None);
}

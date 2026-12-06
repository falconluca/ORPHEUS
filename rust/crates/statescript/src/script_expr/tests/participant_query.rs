use super::*;

#[derive(Default)]
struct Participants {
    result: Option<u32>,
    queried: Vec<(EntityRelation, u32)>,
}
impl Context for Participants {
    fn owner(&mut self) -> Value { Value::Entity(0xa000_0101) }
    fn strict(&self) -> bool { true }
    fn related_entity(&mut self, relation: EntityRelation, entity: u32) -> Option<u32> {
        self.queried.push((relation,entity));
        self.result
    }
}

fn query(operand: Json) -> Json {
    json!({"$":"STU_0340A42A","m_EE729DCB":0,"m_entity":operand})
}

#[test]
fn native_participant_query_uses_its_own_relation_and_preserves_absence_initial() {
    let fixture: Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/statescript-participant-query-v1.json")).unwrap();
    let config=query(json!({"$":"STU_B5A0CAF0","m_EE729DCB":0}));
    let source=fixture["source"].as_u64().unwrap()as u32;
    for case in fixture["cases"].as_array().unwrap() {
        let mut world=Participants{result:case["participant"].as_u64().map(|id|id as u32),..Default::default()};
        let initial=case["initial"].as_i64().map_or(Value::Null,Value::Integer);
        let result=evaluate_with_initial(&config,&mut world,initial.clone());
        if case["unavailable"]==true {
            assert_eq!(result,Err(EvalError::UnsupportedConfig("STU_0340A42A".into())),"{}",case["name"]);
        } else {
            let expected=case["participant"].as_u64().filter(|id|*id!=0)
                .map_or(initial,|id|Value::Entity(id as u32));
            assert_eq!(result,Ok(expected),"{}",case["name"]);
        }
        assert_eq!(world.queried,vec![(EntityRelation::Participant,source)],
            "participant is not an alias for ownership or current possession");
    }
}

#[test]
fn native_participant_query_rejects_unknown_shape_and_does_not_query_invalid_entity() {
    let mut world=Participants{result:Some(0xa000_0100),..Default::default()};
    let mut config=query(json!({"$":"STU_B5A0CAF0","m_EE729DCB":0}));
    config["m_unknown"]=json!(1);
    assert_eq!(evaluate(&config,&mut world),
        Err(EvalError::UnsupportedConfig("STU_0340A42A".into())));
    assert!(world.queried.is_empty());
    for operand in [Json::Null,
        json!({"$":"STUConfigVarInt","m_value":0,"m_EE729DCB":0})] {
        let query=query(operand);
        assert_eq!(evaluate_with_initial(&query,&mut world,Value::Integer(37)),Ok(Value::Integer(37)));
        assert!(world.queried.is_empty());
    }
    world.result=Some(0x9fff_ffff);
    assert_eq!(evaluate(&query(json!({"$":"STU_B5A0CAF0","m_EE729DCB":0})),&mut world),
        Err(EvalError::UnsupportedConfig("STU_0340A42A".into())),
        "an invalid native entity cannot be published as a participant");
}

use super::*;

#[test]
fn direction_limits_match_the_python_reference_evaluator() {
    #[derive(serde::Deserialize)]
    struct Contract {
        schema_version: u8,
        input: Vec<Case>,
    }

    #[derive(serde::Deserialize)]
    struct Case {
        name: String,
        direction: [f64; 3],
        reference: [f64; 3],
        limits: [Option<f64>; 2],
        expected: Option<[f64; 3]>,
    }

    let fixture: Contract = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/statescript-direction-limits-v1.json"
    )))
    .unwrap();
    assert_eq!(fixture.schema_version, 1);
    let vector =
        |[x, y, z]: [f64; 3]| json!({"$": "STUConfigVarVec3", "m_value": {"X": x, "Y": y, "Z": z}});
    let degrees = |value: f64| json!({"$": "STUConfigVarFloat", "m_value": value});

    for case in fixture.input {
        let config = json!({
            "$": "STU_0762B33A",
            "m_32B00625": vector(case.direction),
            "m_3661BC45": vector(case.reference),
            "m_5023B9B0": case.limits[0].map_or(Json::Null, degrees),
            "m_E26E5E09": case.limits[1].map_or(Json::Null, degrees),
            "m_EE729DCB": 0,
        });
        let actual = evaluate(&config, &mut Vars::default()).unwrap();
        if let Some(expected) = case.expected {
            let Value::Vector(actual) = actual else {
                panic!("{}: expected a direction, got {actual:?}", case.name);
            };
            for (actual, expected) in actual.into_iter().zip(expected) {
                assert!(
                    (actual - expected).abs() < 1e-6,
                    "{}: {actual} != {expected}",
                    case.name
                );
            }
        } else {
            assert_eq!(actual, Value::Null, "{}", case.name);
        }
    }
}

#[test]
fn missing_direction_limit_keeps_the_relative_move_target_away_from_its_actor() {
    struct Actor {
        origin: [f64; 3],
    }
    impl Context for Actor {
        fn variable(&mut self, variable: Variable) -> Value {
            assert_eq!(variable.id, 40);
            Value::Entity(831)
        }
        fn authored_forward(&mut self, entity: u32) -> Option<[f64; 3]> {
            assert_eq!(entity, 831);
            Some([0.0, 0.0, 1.0])
        }
        fn authored_position(&mut self, entity: u32) -> Option<[f64; 3]> {
            assert_eq!(entity, 831);
            Some(self.origin)
        }
    }
    let fixture: Json = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/statescript-direction-limits-v1.json"
    ))).unwrap();
    let case = &fixture["relative_target"];
    let vector = |key: &str| json!({"$":"STUConfigVarVec3", "m_value":{
        "X":case[key][0], "Y":case[key][1], "Z":case[key][2]}});
    let direction = json!({"$":"STU_0762B33A",
        "m_32B00625":vector("direction"), "m_3661BC45":vector("reference"),
        "m_5023B9B0":{"$":"STUConfigVarFloat", "m_value":case["yaw_limit"]},
        "m_E26E5E09":case["pitch_limit"]});
    let config = json!({"$":"STU_588FF314",
        "m_entity":{"$":"STUConfigVarDynamic", "m_identifier":40, "m_60DB8F99":1},
        "m_64E06CA4":{"$":"STU_919FD47C", "m_configVars":[direction],
            "m_expression":{"$":"STUConfigVarExpressionData", "m_D99EF254":[case["distance"]],
                "m_dynamicVars":[], "m_fragments":null, "m_opcodes":[14,0,6,0,25,0]}},
        "m_1FDD7084":{"$":"STUConfigVarBool", "m_value":true},
        "m_AEE599AA":1, "m_hardPoint":null});
    let origin = serde_json::from_value(case["origin"].clone()).unwrap();
    let expected: [f64; 3] = serde_json::from_value(case["expected"].clone()).unwrap();
    let Value::Vector(actual) = evaluate(&config, &mut Actor { origin }).unwrap() else {
        panic!("expected a world movement target");
    };
    assert!(actual.into_iter().zip(expected).all(|(a, b)| (a-b).abs() < 2e-6),
        "target={actual:?}, expected={expected:?}");
    assert!((actual[0]-origin[0]).hypot(actual[1]-origin[1]).hypot(actual[2]-origin[2]) > 2.9,
        "the missing limit must not collapse the displacement onto the actor");
}

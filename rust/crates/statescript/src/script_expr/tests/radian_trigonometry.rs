use super::*;

#[test]
fn radian_sine_and_cosine_preserve_units_and_float32_values() {
    let contract: Json = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/script-radian-trigonometry-v1.json"
    )))
    .unwrap();
    assert_eq!(contract["case_id"], "script-radian-trigonometry-v1");
    for case in contract["scalar_cases"].as_array().unwrap() {
        let opcode = &case["opcode"];
        let config = if let Some(radians) = case["radians"].as_f64() {
            expression(json!([6, 0, opcode, 0]), &[], &[radians], &[])
        } else {
            assert!(case["radians"].is_null());
            expression(json!([14, 0, opcode, 0]), &[], &[], &[Json::Null])
        };
        let expected_bits=u32::from_str_radix(case["expected_bits"].as_str().unwrap()
            .trim_start_matches("0x"),16).unwrap();
        let Value::Float(actual)=evaluate(&config,&mut EmptyContext).unwrap() else {
            panic!("native numeric operator must return a float");
        };
        assert_eq!((actual as f32).to_bits(),expected_bits,"{case}");
        assert_eq!(actual,f64::from(f32::from_bits(expected_bits)),
            "the portable value must remain the native float32 result widened exactly");
    }
}

#[test]
fn radian_trigonometry_composes_in_status_vector_expressions() {
    let contract: Json = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/script-radian-trigonometry-v1.json"
    )))
    .unwrap();
    let input = &contract["vector"];
    let floats = [input["radians"].as_f64().unwrap(), input["vertical"].as_f64().unwrap()];
    let config = expression(json!([6, 0, 42, 6, 1, 6, 0, 43, 58, 0]), &[], &floats, &[]);
    let expected: [f64;3]=std::array::from_fn(|axis| {
        let bits=u32::from_str_radix(input["expected_bits"][axis].as_str().unwrap()
            .trim_start_matches("0x"),16).unwrap();
        f64::from(f32::from_bits(bits))
    });
    assert_eq!(evaluate(&config, &mut EmptyContext), Ok(Value::Vector(expected)));
}

#[test]
fn radian_trigonometry_keeps_stack_faults_and_native_nonfinite_results() {
    for opcode in [42, 43] {
        assert_eq!(
            evaluate(&expression(json!([opcode, 0]), &[], &[], &[]), &mut EmptyContext),
            Err(EvalError::MalformedBytecode {
                offset: 0,
                reason: "expression stack underflow",
            })
        );
        for value in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            let mut context = Vars::default();
            context.instance.insert(777, Value::Float(value));
            let config = expression(json!([8, 0, opcode, 0]),
                &[variable(777, Scope::Instance)], &[], &[]);
            let Value::Float(result) = evaluate(&config, &mut context).unwrap() else {
                panic!("native numeric operator must return a float");
            };
            assert!(result.is_nan());
            assert_eq!(context.reads, vec![Variable { scope: Scope::Instance, id: 777 }]);
        }
    }
    assert_eq!(
        evaluate(&expression(json!([6, 0, 44, 0]), &[], &[0.5], &[]), &mut EmptyContext),
        Err(EvalError::UnsupportedOpcode { opcode: 44, offset: 2 })
    );
}

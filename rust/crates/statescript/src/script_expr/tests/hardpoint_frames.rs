use super::*;

struct Frames {
    entity: u32,
    point: u64,
    frame: Option<[f64;16]>,
    calls: Vec<(u32,u64)>,
}

impl Context for Frames {
    fn variable(&mut self, variable:Variable)->Value {
        assert_eq!(variable.id,40);
        Value::Entity(self.entity)
    }
    fn body_eye_position(&mut self,_:u32)->Option<[f64;3]> {Some([100.,102.,103.])}
    fn authored_position(&mut self,_:u32)->Option<[f64;3]> {Some([100.,101.,103.])}
    fn authored_forward(&mut self,_:u32)->Option<[f64;3]> {Some([0.,0.,1.])}
    fn body_hardpoint_frame(&mut self,entity:u32,point:u64)->Option<[f64;16]> {
        self.calls.push((entity,point));
        (entity==self.entity&&point==self.point).then_some(self.frame).flatten()
    }
}

#[test]
fn configured_hardpoint_getters_read_selected_frame_and_preserve_unconfigured_controls() {
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/hardpoint-frame-v1.json")).unwrap();
    let point=crate::script_graph::asset_guid(&fixture["hardpoint"]).unwrap();
    let frame: [f64;16]=serde_json::from_value(fixture["frame"].clone()).unwrap();
    for target in fixture["targets"].as_array().unwrap() {
        let entity=target.as_u64().unwrap() as u32;
        let mut host=Frames {entity,point,frame:Some(frame),calls:Vec::new()};
        for query in fixture["queries"].as_array().unwrap() {
            let mut config=json!({"$":query["class"],"m_entity":{
                "$":"STUConfigVarDynamic","m_60DB8F99":1,"m_identifier":40}});
            let expected=|key:&str|Value::Vector(serde_json::from_value(query[key].clone()).unwrap());
            assert_eq!(evaluate(&config,&mut host),Ok(expected("unconfigured")));
            assert!(host.calls.is_empty(),"unconfigured controls must not query model frames");
            config["m_hardPoint"]=json!({"$":"STUConfigVarHardPoint","m_hardPoint":fixture["hardpoint"]});
            assert_eq!(evaluate(&config,&mut host),Ok(expected("configured")),
                "configured model frame was ignored by {}",query["class"]);
            assert_eq!(host.calls,[(entity,point)]);
            host.calls.clear();
            host.frame=None;
            assert_eq!(evaluate(&config,&mut host),Err(EvalError::UnavailableBodyHardpoint {entity,hardpoint:point}));
            host.frame=Some(frame);
            host.calls.clear();
        }
    }
}

#[test]
fn hardpoint_frames_keep_tilt_scale_translation_and_selected_model_validation() {
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/hardpoint-frame-v1.json")).unwrap();
    let point=crate::script_graph::asset_guid(&fixture["hardpoint"]).unwrap();
    let local:[f64;16]=serde_json::from_value(fixture["frame"].clone()).unwrap();
    for case in fixture["body_transforms"].as_array().unwrap() {
        let origin=serde_json::from_value(case["position"].clone()).unwrap();
        let forward=serde_json::from_value(case["forward"].clone()).unwrap();
        let expected:[f64;16]=serde_json::from_value(case["expected"].clone()).unwrap();
        assert_eq!(body_space_frame(origin,Some(forward),local),Some(expected));
    }
    let mut input:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/pet-model-attachment-v1.json")).unwrap();
    let body=input["parent_definition"].as_str().unwrap().to_string();
    let mut bundle=input["bundle"].take();
    bundle["bodies"][&body]["model_hardpoints"]=json!([{
        "skin":"0x0000000000000000","hardpoints":[fixture["hardpoint"]],
        "reference_positions":{(fixture["hardpoint"].as_str().unwrap()):[11,12,13]},
        "reference_frames":{(fixture["hardpoint"].as_str().unwrap()):local}
    },{"skin":"0x0A50000000007135","hardpoints":[],"reference_positions":{}}]);
    let load=|value:&Json|crate::script_graph::GraphStore::from_json(value.to_string().as_bytes());
    let graphs=load(&bundle).unwrap();
    let body_id=crate::script_graph::asset_guid(&json!(body)).unwrap();
    let model=graphs.bodies()[&body_id].model_geometry(0).unwrap();
    assert_eq!(model.reference_frame(point),Some(local));
    assert_eq!(graphs.bodies()[&body_id].model_geometry(0x0a50_0000_0000_7135).unwrap().reference_frame(point),None);
    assert!(graphs.bodies()[&body_id].model_geometry(123).is_none());
    for (index,value) in [(3,1.),(15,0.),(12,100.)] {
        let mut invalid=bundle.clone();
        invalid["bodies"][&body]["model_hardpoints"][0]["reference_frames"][fixture["hardpoint"].as_str().unwrap()][index]=json!(value);
        assert!(load(&invalid).is_err(),"invalid affine or mismatched hardpoint position must be rejected");
    }
}

#[test]
fn hardpoint_position_fallback_is_explicit_and_cannot_supply_basis_or_hide_bad_frames() {
    struct Position {
        frame: Option<[f64; 16]>,
        fallback: Option<[f64; 3]>,
        fallback_calls: usize,
    }
    impl Context for Position {
        fn variable(&mut self, _: Variable) -> Value { Value::Entity(831) }
        fn body_hardpoint_frame(&mut self, entity: u32, _: u64) -> Option<[f64; 16]> {
            assert_eq!(entity, 831);
            self.frame
        }
        fn body_hardpoint_fallback_position(&mut self, entity: u32, _: u64) -> Option<[f64; 3]> {
            assert_eq!(entity, 831);
            self.fallback_calls += 1;
            self.fallback
        }
    }
    let fixture: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/hardpoint-position-fallback-v1.json")).unwrap();
    let hardpoint = crate::script_graph::asset_guid(&fixture["hardpoint"]).unwrap();
    let point: [f64; 3] = serde_json::from_value(fixture["position"].clone()).unwrap();
    let mut host = Position { frame: None, fallback: Some(point), fallback_calls: 0 };
    let mut config = json!({"$":"STU_FC99C77E", "m_entity":{
        "$":"STUConfigVarDynamic", "m_identifier":40, "m_60DB8F99":1},
        "m_hardPoint":{"$":"STUConfigVarHardPoint", "m_hardPoint":fixture["hardpoint"]}});
    assert_eq!(evaluate(&config, &mut host), Ok(Value::Vector(point)));
    assert_eq!(host.fallback_calls, 1);
    let missing = Err(EvalError::UnavailableBodyHardpoint { entity: 831, hardpoint });
    for class in ["STU_EE66D6C3", "STU_24087C9E"] {
        config["$"] = json!(class);
        assert_eq!(evaluate(&config, &mut host), missing);
        assert_eq!(host.fallback_calls, 1, "basis getters must not request a position");
    }
    config["$"] = json!("STU_FC99C77E");
    host.frame = Some(IDENTITY_FRAME);
    assert_eq!(evaluate(&config, &mut host), Ok(Value::Vector([0.0; 3])));
    assert_eq!(host.fallback_calls, 1, "a real frame takes precedence");
    host.frame.as_mut().unwrap()[0] = f64::NAN;
    assert_eq!(evaluate(&config, &mut host), missing);
    assert_eq!(host.fallback_calls, 1, "invalid frames must not hide behind fallback");
    host.frame = None;
    host.fallback = Some([f64::INFINITY, 0.0, 0.0]);
    assert_eq!(evaluate(&config, &mut host), missing);
    host.fallback = None;
    assert_eq!(evaluate(&config, &mut host), missing);
}

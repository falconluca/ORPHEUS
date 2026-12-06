use super::*;
use std::cell::RefCell;

struct PlacementWorld {
    blocked: bool,
    requests: RefCell<Vec<CapsulePlacement>>,
}
impl World for PlacementWorld {
    fn admits_generic_player_runtime(&self, _: Site) -> bool { true }
    fn position(&mut self, _: u32) -> Option<[f64; 3]> { Some([99.0; 3]) }
    fn forward(&self, _: u32) -> Option<[f64; 3]> { Some([0.0, 0.0, 1.0]) }
    fn entity_variable(&mut self, _: u32, _: u32) -> Option<Value> { None }
    fn capsule_placement(&self, _: Site, request: CapsulePlacement) -> Option<Option<[f64; 3]>> {
        self.requests.borrow_mut().push(request);
        Some((!self.blocked).then_some([
            request.point[0], request.point[1] + request.vertical_offset, request.point[2],
        ]))
    }
}

#[test]
fn authored_capsule_placement_keeps_vector_and_validity_outputs_distinct() {
    let fixture: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/capsule-placement-v1.json")).unwrap();
    let input = &fixture["input"];
    let point: [f64; 3] = serde_json::from_value(input["point"].clone()).unwrap();
    let fields = json!({
        "m_69232622":{"$":"STUConfigVarVec3","m_value":{"X":point[0],"Y":point[1],"Z":point[2]}},
        "m_21A537D3":{"$":"STUConfigVarFloat","m_value":input["height"]},
        "m_69DB3949":{"$":"STUConfigVarFloat","m_value":input["radius"]},
        "m_D30B4E6C":{"$":"STUConfigVarFloat","m_value":input["vertical_offset"]},
        "m_CC27E08A":var(100,false), "m_264326B3":var(101,false),
    });
    let graphs = Arc::new(store(vec![graph(73,vec![node(0,"STU_C3CA88AA",Some(0),fields)],json!([0]),json!([]))]));
    let mut world = PlacementWorld { blocked: false, requests: RefCell::new(Vec::new()) };
    let mut component = Component::start(graphs,71,Variables::new(),vec![Root::new(9,73)],0,&mut world,MAX_INIT_WORK).unwrap();
    component.begin_state(9,0,&mut world).unwrap();
    let expected: [f64; 3] = serde_json::from_value(fixture["expected"]["feet"].clone()).unwrap();
    let snapshot = component.snapshot().unwrap();
    let actual = &snapshot.instances[&9].variables;
    assert_eq!(actual.get(&101),Some(&Value::Bool(true)));
    let Some(Value::Vector(actual)) = actual.get(&100) else { panic!("missing destination vector"); };
    assert!(actual.iter().zip(expected).all(|(actual,expected)| (actual-expected).abs()<1e-6));
    assert_eq!(world.requests.borrow()[0].point,point);
    world.blocked = true;
    component.advance_frame(1,&mut world).unwrap();
    assert_eq!(component.snapshot().unwrap().instances[&9].variables.get(&101),Some(&Value::Bool(false)));
    assert!(world.requests.borrow().len()>=2,"the query must follow a changing destination each frame");
}

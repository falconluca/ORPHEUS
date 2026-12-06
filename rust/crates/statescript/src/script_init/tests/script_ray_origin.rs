use std::cell::Cell;
use super::*;
struct RayWorld {feet:[f64;3],eye:[f64;3],sample:Cell<Option<([f64;3],[f64;3],f64)>>}
impl World for RayWorld {
    fn position(&mut self,_:u32)->Option<[f64;3]>{Some(self.feet)}
    fn entity_variable(&mut self,_:u32,_:u32)->Option<Value>{None}
    fn admits_generic_player_runtime(&self,_:Site)->bool{true}
    fn body_bone_point(&mut self,_:u32,_:u64,offset:[f64;3])->Option<[f64;3]> {
        Some(std::array::from_fn(|i|self.feet[i]+offset[i]))
    }
    fn body_eye_position(&self,_:u32)->Option<[f64;3]>{Some(self.eye)}
    fn generic_beam_contact(&self,_:Site,origin:Option<[f64;3]>,direction:Option<[f64;3]>,
        length:Option<f64>,_:f64,_:&Json)->Option<crate::script_init::GenericBeamContact> {
        let (origin,direction,length)=(origin?,direction?,length?);
        self.sample.set(Some((origin,direction,length)));
        Some(crate::script_init::GenericBeamContact {
            point:Some(std::array::from_fn(|i|origin[i]+direction[i]*length)),..Default::default()
        })
    }
}
#[test]
fn authored_ray_reference_offsets_are_transformed_once_and_keep_the_world_endpoint() {
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/script-ray-reference-origin-v1.json")).unwrap();
    let input=&fixture["input"];
    let vector=|p:&Json|json!({"$":"STUConfigVarVec3","m_value":{"X":p[0],"Y":p[1],"Z":p[2]}});
    for mode in ["relative","world","eye"] {
        let reference=if mode=="world" {Json::Null}else{json!({"$":"STU_B5A0CAF0"})};
        let origin=match mode {
            "world"=>vector(&fixture["expected"]["world_origin"]),
            "eye"=>Json::Null,
            _=>vector(&input["offset"]),
        };
        let graphs=Arc::new(store(vec![graph(1919,vec![node(0,"STUStatescriptStateTrackRay",Some(0),
            json!({"m_56B8547E":reference,"m_3BC31C57":origin,
                "m_F5732403":{"$":"STU_E5D454BA","m_BD631144":vector(&input["end"])},
                "m_target":{"m_F2F8606D":var(8,false)}}))],json!([0]),json!([]))]));
        let mut world=RayWorld {feet:serde_json::from_value(input["feet"].clone()).unwrap(),
            eye:serde_json::from_value(input["eye"].clone()).unwrap(),sample:Cell::new(None)};
        let mut component=Component::start(graphs,input["owner"].as_u64().unwrap() as u32,
            Variables::new(),vec![Root::new(1,1919)],0,&mut world,MAX_INIT_WORK).unwrap();
        component.begin_state(1,0,&mut world).unwrap();
        let (origin,direction,length)=world.sample.get().expect("ray reaches shared host geometry");
        let expected:[f64;3]=serde_json::from_value(fixture["expected"][format!("{mode}_origin")].clone()).unwrap();
        assert_eq!(origin,expected, "{mode}");
        let end:[f64;3]=serde_json::from_value(input["end"].clone()).unwrap();
        assert!((0..3).all(|i|(origin[i]+direction[i]*length-end[i]).abs()<1e-6),"{mode}");
        let snapshot=component.snapshot().unwrap();
        assert!(snapshot.diagnostics.is_empty(),"{:?}",snapshot.diagnostics);
        let Some(Value::Vector(point))=snapshot.instances[&1].variables.get(&8) else {panic!("point output")};
        assert!((0..3).all(|i|(point[i]-end[i]).abs()<1e-6));
    }
}

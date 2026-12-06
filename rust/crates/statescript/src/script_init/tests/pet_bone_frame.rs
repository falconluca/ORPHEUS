use super::*;

#[test]
fn pet_named_bone_creation_keeps_guid_and_up_axes() {
    struct Pets(Vec<PetSpawn>);
    impl World for Pets {
        fn position(&mut self,_:u32)->Option<[f64;3]> {None}
        fn entity_variable(&mut self,_:u32,_:u32)->Option<Value> {None}
        fn admits_generic_player_runtime(&self,_:Site)->bool {true}
        fn spawn_pet(&mut self,_:Site,spawn:PetSpawn)->Option<u32> {
            self.0.push(spawn);Some(0xc008_7101)
        }
    }
    for stateful in [false,true] {
        let mut spawn=node(1,if stateful {"STUStatescriptStatePet"} else {"STU_B6E3C77D"},
            stateful.then_some(0),json!({
                "m_entityDefinition":{"$":"STU_8556841E","m_entityDef":"0x0400000000007106"},
                "m_AA26E7DD":{"$":"STU_B5A0CAF0"},
                "m_888BCD8B":{"$":"STUConfigVarBone","m_bone":"0x0880000000000011"},
                "m_position":{"$":"STUConfigVarVec3","m_value":{"X":10.2,"Y":3.3,"Z":19.6}},
                "m_AD8E614B":{"$":"STUConfigVarVec3","m_value":{"X":0,"Y":-1,"Z":0}},
                "m_552BADA4":{"$":"STUConfigVarVec3","m_value":{"X":1,"Y":0,"Z":0}}
            }));
        spawn["fields"]["m_ADEB6E05"]=json!(!stateful);
        let model=graph(1,vec![node(0,"STUStatescriptEntry",None,json!({
            "m_outPlug":plug(&[(1,if stateful {"m_beginPlug"} else {"m_inPlug"})],&[])
        })),spawn],if stateful {json!([1])} else {json!([])},json!([0]));
        let mut world=Pets(Vec::new());
        let component=Component::start(Arc::new(store(vec![model])),42,Variables::new(),
            vec![Root::new(1,1)],0,&mut world,MAX_INIT_WORK).unwrap();
        assert!(component.snapshot().unwrap().diagnostics.is_empty());
        let [spawn]=world.0.as_slice() else {panic!("expected one authored pet");};
        assert_eq!(spawn.bone,Some(0x0880_0000_0000_0011));
        assert_eq!(spawn.up,Some([1.,0.,0.]));
        assert_eq!(spawn.direction,Some([0.,-1.,0.]));
        assert_eq!(spawn.attach,Some(42));
    }
}

#[test]
fn pet_named_bone_inverse_frame_requires_authored_identity_local_orientation() {
    let fixture:Json=serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/pet-bone-frame-v1.json"))).unwrap();
    let spec=&fixture["synthetic"];
    let frame:[f64;16]=serde_json::from_value(spec["bone_world_frame"].clone()).unwrap();
    struct BoneFrame {matrix:Option<[f64;16]>}
    impl World for BoneFrame {
        fn position(&mut self,_:u32)->Option<[f64;3]> {None}
        fn entity_variable(&mut self,_:u32,_:u32)->Option<Value> {None}
        fn body_bone_point(&mut self,entity:u32,bone:u64,point:[f64;3])->Option<[f64;3]> {
            if entity!=42||bone!=0x0880_0000_0000_0011 {return None;}
            let matrix=self.matrix?;
            Some(std::array::from_fn(|axis|matrix[12+axis]+(0..3)
                .map(|column|matrix[column*4+axis]*point[column]).sum::<f64>()))
        }
    }
    let spawn=PetSpawn {definition:0x0400_0000_0000_7106,owner:None,attach:Some(42),
        position:Some(serde_json::from_value(spec["world_position"].clone()).unwrap()),
        direction:Some(serde_json::from_value(spec["world_forward"].clone()).unwrap()),
        up:Some(serde_json::from_value(spec["world_up"].clone()).unwrap()),
        bone:Some(0x0880_0000_0000_0011),bone_attached:true,possessable:false};
    let mut world=BoneFrame {matrix:Some(frame)};
    let expected:[f64;3]=serde_json::from_value(spec["local_position"].clone()).unwrap();
    assert!(spawn.bone_local_offset(&mut world).unwrap().into_iter().zip(expected)
        .all(|(a,b)|(a-b).abs()<1e-12));
    // A matrix transpose, dropped named-bone binding or an unsupported local
    // roll must never be accepted as the evidenced identity-orientation path.
    world.matrix=Some(std::array::from_fn(|index|frame[(index%4)*4+index/4]));
    assert!(spawn.bone_local_offset(&mut world).is_none());
    world.matrix=Some(frame);
    for invalid in [PetSpawn{bone:None,..spawn},
        PetSpawn{bone:Some(0x0dc0_0000_0000_0011),..spawn},
        PetSpawn{up:Some([0.,0.,1.]),..spawn},
        PetSpawn{direction:Some([0.,1.,0.]),..spawn},
        PetSpawn{position:Some([f64::NAN,0.,0.]),..spawn},
        PetSpawn{direction:None,..spawn}] {
        assert!(invalid.bone_local_offset(&mut world).is_none());
    }
    world.matrix=Some([0.;16]);assert!(spawn.bone_local_offset(&mut world).is_none());
    world.matrix=None;assert!(spawn.bone_local_offset(&mut world).is_none());
}

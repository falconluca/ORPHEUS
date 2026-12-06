use super::*;

fn contract() -> Json {
    serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/script-persistent-message-v1.json"))).unwrap()
}

#[derive(Default)]
struct MessageWorld {
    published:Vec<(u32,RoomMessage)>,
    ordinary_calls:usize,
    records:BTreeMap<PersistentMessageToken,PersistentMessageSender>,
    pending:Vec<(PersistentMessageToken,Option<PersistentMessageSender>)>,
    identities:Option<BTreeMap<u32,u64>>,
    next_sequence:i32,
}
impl MessageWorld {
    fn identity(&self,entity:u32)->Option<u64> {
        self.identities.as_ref().map_or_else(||Some(u64::from(entity)),|ids|ids.get(&entity).copied())
    }
    fn commit(&mut self) {
        let pending=std::mem::take(&mut self.pending);
        for (token,record) in pending {
            if self.identity(token.site.entity)!=Some(token.generation) {continue;}
            if let Some(mut record)=record {
                record.targets.retain(|&(target,generation)|target==0||self.identity(target)==Some(generation));
                if let Some(old)=self.records.get(&token) {record.frame=old.frame;record.sequence=old.sequence;}
                else{record.sequence=self.next_sequence;self.next_sequence+=1;}
                self.records.insert(token,record);
            }else{self.records.remove(&token);}
        }
        let ids=self.identities.as_ref();
        self.records.retain(|token,_|ids.is_none_or(|ids|ids.get(&token.site.entity)==Some(&token.generation)));
    }
}
impl World for MessageWorld {
    fn native(&mut self,_:Site,config:&Json)->Option<Value> {
        (config["$"]=="STU_A3DEF368").then_some(Value::Entity(7000))
    }
    fn position(&mut self,_:u32)->Option<[f64;3]>{None}
    fn entity_variable(&mut self,_:u32,_:u32)->Option<Value>{None}
    fn admits_generic_player_runtime(&self,_:Site)->bool{true}
    fn room_actor_identity(&self,entity:u32)->Option<u64>{self.identity(entity)}
    fn persistent_message_identity(&self,entity:u32)->Option<u64>{self.identity(entity)}
    fn persistent_message_policy(&self,_:Site)->Option<PersistentMessagePolicy>{Some(PersistentMessagePolicy::DEDICATED_SERVER)}
    fn publish_persistent_message(&mut self,_:Site,record:PersistentMessageSender)->bool {
        for &(entity,_) in &record.targets {
            self.published.push((entity,RoomMessage{id:0x0240_0000_0000_0000|u64::from(record.topic),parameters:record.parameters.clone()}));
        }
        self.pending.push((record.token,Some(record)));true
    }
    fn clear_persistent_message(&mut self,_:Site,token:PersistentMessageToken)->bool{
        self.pending.push((token,None));true
    }
    fn persistent_message_candidates(&self,site:Site,topic:u32,flags:u32)->Option<Vec<PersistentMessageSender>> {
        Some(self.records.values().filter(|s|s.topic==topic&&s.flags==flags
            &&s.targets.iter().any(|&(target,_)|target==0||target==site.entity)).cloned().collect())
    }
    fn queue_room_message(&mut self,_:Site,target:u32,message:RoomMessage)->bool {
        self.ordinary_calls+=1;self.published.push((target,message));true
    }
}

#[test]
fn persistent_message_tracks_targets_added_after_begin_at_two_graphs() {
    let fixture=contract();
    let input=&fixture["input"];
    let source=input["source"].as_u64().unwrap() as u32;
    let target=input["target"].as_u64().unwrap() as u32;
    let variable=input["targets_variable"].as_u64().unwrap() as u32;
    let mut failures=Vec::new();
    for case in input["placements"].as_array().unwrap() {
        let index=case["graph"].as_u64().unwrap() as u32;
        let base=case["node_base"].as_u64().unwrap() as u16;
        let mut model=graph(index,vec![
            node(base,"STUStatescriptEntry",None,json!({
                "m_outPlug":plug(&[(base+1,"m_beginPlug")],&[])})),
            node(base+1,"STU_38EE1100",Some(0),json!({
                "m_gameMessage":{"$":"STUConfigVarGameMessage","m_gameMessage":case["topic"],"m_resourceKey":null,"m_EE729DCB":0},
                "m_target":{"$":"STU_9B213168","m_targets":var(variable,true)},
                "m_params":null,"m_priority":null,"m_67FD6A60":0,"m_AED90719":0,
                "m_F198FD3A":plug(&[],&[])})),
        ],json!([base+1]),json!([base]));
        model["items"]=json!(base+2);
        let mut host=MessageWorld::default();
        let mut sender=Component::start(Arc::new(store(vec![model])),source,
            Variables::from([(variable,Value::Array(Vec::new()))]),
            vec![Root::new(1,index)],0,&mut host,MAX_INIT_WORK).unwrap();
        sender.advance_frame(1,&mut host).unwrap();
        assert!(host.published.is_empty(),"empty target set must not fabricate a recipient");
        sender.set_entity_variable(variable,Value::Array(vec![Value::Entity(target)]),&mut host).unwrap();
        sender.advance_frame(2,&mut host).unwrap();
        if !host.published.iter().any(|(entity,_)|*entity==target) {
            failures.push(format!("graph{index} base{base}: target added after begin was never published"));
        }
        assert!(sender.snapshot().unwrap().diagnostics.is_empty(),"{:?}",sender.snapshot().unwrap().diagnostics);
    }
    assert!(failures.is_empty(),"persistent receiver-set refresh missing: {failures:?}");
}


fn lifecycle_graphs(sender_index:u32,base:u16,receiver_index:u32,topic:&Json)->Arc<GraphStore> {
    let mut sender=graph(sender_index,vec![
        node(base,"STUStatescriptEntry",None,json!({"m_outPlug":plug(&[(base+1,"m_beginPlug")],&[])})),
        node(base+1,"STU_38EE1100",Some(0),json!({
            "m_gameMessage":{"$":"STUConfigVarGameMessage","m_gameMessage":topic,"m_resourceKey":null,"m_EE729DCB":0},
            "m_target":{"$":"STU_9B213168","m_targets":var(901,true)},
            "m_params":[{"m_B5051BCE":"0x0A40000000000808","m_value":var(990,true)}],
            "m_priority":null,"m_67FD6A60":0,"m_AED90719":0,
            "m_F198FD3A":plug(&[],&[])})),
        node(base+2,"STUStatescriptEntryGameMessage",None,json!({
            "m_gameMessage":{"m_gameMessage":"0x0240000000007E11"},
            "m_outPlug":plug(&[(base+1,"m_F198FD3A")],&[])}))
    ],json!([base+1]),json!([base,base+2]));
    sender["items"]=json!(base+3);
    let receiver=graph(receiver_index,vec![
        node(0,"STUStatescriptEntry",None,json!({"m_outPlug":plug(&[(1,"m_beginPlug")],&[])})),
        node(1,"STUStatescriptStateGameMessageEntry",Some(0),json!({
            "m_gameMessage":{"$":"STUConfigVarGameMessage","m_gameMessage":topic,"m_resourceKey":null,"m_EE729DCB":0},
            "m_B60ABDA4":var(40,false),"m_FF703F20":var(41,false),
            "m_params":[{"m_B5051BCE":"0x0A40000000000808","m_out_Var":var(903,false)}],
            "m_filter":null,"m_39B47960":0,"m_586B4905":0,
            "m_452862E6":plug(&[(2,"m_inPlug"),(4,"m_beginPlug")],&[1]),
            "m_33DA5163":plug(&[(3,"m_inPlug")],&[])})),
        node(2,"STUStatescriptActionSetVar",None,json!({"m_out_Var":var(904,true),"m_value":true})),
        node(3,"STUStatescriptActionSetVar",None,json!({"m_out_Var":var(904,true),"m_value":false})),
        node(4,"STUStatescriptStateWait",Some(1),json!({"m_timeout":0.2,
            "m_onFinishedPlug":plug(&[(5,"m_inPlug"),(4,"m_beginPlug")],&[])})),
        node(5,"STUStatescriptActionSetVar",None,json!({"m_out_Var":var(905,true),"m_value":true}))
    ],json!([1,4]),json!([0]));
    Arc::new(store(vec![sender,receiver]))
}

fn receiver(graphs:Arc<GraphStore>,index:u32,entity:u32,world:&mut MessageWorld)->Component {
    Component::start(graphs,entity,Variables::new(),vec![Root::new(1,index)],0,world,MAX_INIT_WORK).unwrap()
}
fn receiving(component:&Component)->bool {
    component.snapshot().unwrap().variables.get(&904)==Some(&Value::Bool(true))
}

#[test]
fn persistent_receiver_keeps_wait_lifetime_retargets_and_ends_without_packet_dispatch() {
    let fixture=contract();
    for case in fixture["input"]["placements"].as_array().unwrap() {
        let index=case["graph"].as_u64().unwrap() as u32;
        let base=case["node_base"].as_u64().unwrap() as u16;
        let receiver_index=index+100;
        let graphs=lifecycle_graphs(index,base,receiver_index,&case["topic"]);
        let mut world=MessageWorld::default();
        let mut root=Root::new(1,index);root.variables.insert(27,Value::Entity(5001));
        let mut sender=Component::start(Arc::clone(&graphs),4001,
            Variables::from([(901,Value::Array(Vec::new())),(990,Value::Integer(7))]),
            vec![root],0,&mut world,MAX_INIT_WORK).unwrap();
        let mut a=receiver(Arc::clone(&graphs),receiver_index,4002,&mut world);
        let mut b=receiver(Arc::clone(&graphs),receiver_index,4003,&mut world);
        assert!(!receiving(&a)&&!receiving(&b));
        sender.set_entity_variable(901,Value::Array(vec![Value::Entity(4002)]),&mut world).unwrap();
        sender.advance_frame(1,&mut world).unwrap();
        assert!(world.records.is_empty(),"uncommitted candidate requests must not publish into the frozen snapshot");
        world.commit();a.advance_frame(1,&mut world).unwrap();b.advance_frame(1,&mut world).unwrap();
        assert!(receiving(&a));assert!(!receiving(&b));
        let wait_start=a.snapshot().unwrap().instances[&1].states[&1].start_ms;
        assert_eq!(a.snapshot().unwrap().instances[&1].variables[&40],Value::Entity(4001));
        assert_eq!(a.snapshot().unwrap().instances[&1].variables[&41],Value::Entity(5001));
        assert_eq!(a.snapshot().unwrap().instances[&1].variables[&903],Value::Integer(7));
        for frame in 2..=5 {
            sender.advance_frame(frame,&mut world).unwrap();world.commit();
            a.advance_frame(frame,&mut world).unwrap();b.advance_frame(frame,&mut world).unwrap();
            assert_eq!(a.snapshot().unwrap().instances[&1].states[&1].start_ms,wait_start,
                "unchanged selected sender must not restart the authored wait");
        }
        sender.set_entity_variable(990,Value::Integer(9),&mut world).unwrap();
        sender.advance_frame(6,&mut world).unwrap();world.commit();a.advance_frame(6,&mut world).unwrap();
        assert_eq!(a.snapshot().unwrap().instances[&1].variables[&903],Value::Integer(9));
        assert_eq!(a.snapshot().unwrap().instances[&1].states[&1].start_ms,wait_start);
        sender.set_entity_variable(901,Value::Array(vec![Value::Entity(4003)]),&mut world).unwrap();
        sender.advance_frame(7,&mut world).unwrap();world.commit();
        a.advance_frame(7,&mut world).unwrap();b.advance_frame(7,&mut world).unwrap();
        assert!(!receiving(&a));assert!(receiving(&b));
        assert!(!a.snapshot().unwrap().instances[&1].states[&1].active);
        assert_eq!(a.snapshot().unwrap().instances[&1].variables[&40],Value::Entity(0));
        assert!(!a.snapshot().unwrap().variables.contains_key(&905),"leaving range must cancel the first unfinished wait");
        for frame in 8..=24 {
            sender.advance_frame(frame,&mut world).unwrap();world.commit();
            a.advance_frame(frame,&mut world).unwrap();b.advance_frame(frame,&mut world).unwrap();
        }
        assert_eq!(b.snapshot().unwrap().variables.get(&905),Some(&Value::Bool(true)),
            "the authored0.2s wait must fire while a live registration remains selected");
        sender.queue_frame_message(25,1,0x0240_0000_0000_7e11,Variables::new()).unwrap();
        sender.advance_frame(25,&mut world).unwrap();world.commit();
        b.advance_frame(25,&mut world).unwrap();assert!(!receiving(&b));
        assert!(!b.snapshot().unwrap().instances[&1].states[&1].active);
        assert!(world.records.is_empty(),"ending the sender must withdraw its active registration");
        assert_eq!(world.ordinary_calls,0,"persistent State selection must not call ordinary room Entry dispatch");
        for component in [&sender,&a,&b] {assert!(component.snapshot().unwrap().diagnostics.is_empty(),"{:?}",component.snapshot().unwrap().diagnostics);}
    }
}

#[test]
fn persistent_sender_defers_unpublished_identity_and_retirement_cancels_receiver() {
    let fixture=contract();let case=&fixture["input"]["placements"][0];
    let graphs=lifecycle_graphs(7201,0,7301,&case["topic"]);
    let mut world=MessageWorld{identities:Some(BTreeMap::from([(4002,2)])),..Default::default()};
    let mut sender=Component::start(Arc::clone(&graphs),4001,
        Variables::from([(901,Value::Array(vec![Value::Entity(4002)])),(990,Value::Integer(7))]),
        vec![Root::new(1,7201)],0,&mut world,MAX_INIT_WORK).unwrap();
    world.commit();assert!(world.records.is_empty());assert!(sender.snapshot().unwrap().diagnostics.is_empty());
    let mut target=receiver(Arc::clone(&graphs),7301,4002,&mut world);
    world.identities.as_mut().unwrap().insert(4001,1);
    sender.advance_frame(1,&mut world).unwrap();world.commit();target.advance_frame(1,&mut world).unwrap();
    assert!(receiving(&target));
    assert_eq!(world.records.values().next().unwrap().frame,0,"a deferred publication retains the first valid native refresh frame");
    world.identities.as_mut().unwrap().remove(&4001);world.commit();
    target.advance_frame(2,&mut world).unwrap();assert!(!receiving(&target));
    assert!(!target.snapshot().unwrap().instances[&1].states[&1].active);
    assert_eq!(target.snapshot().unwrap().instances[&1].variables[&40],Value::Entity(0));
}


#[test]
fn persistent_receiver_capability_fallback_preserves_legacy_state_headers() {
    for (mode,filter,subject) in [(1,Json::Null,Json::Null),(2,Json::Null,Json::Null),
        (0,json!(true),Json::Null),(0,Json::Null,var(42,false))] {
        let model=graph(7420,vec![
            node(0,"STUStatescriptEntry",None,json!({"m_outPlug":plug(&[(1,"m_beginPlug")],&[])})),
            node(1,"STUStatescriptStateGameMessageEntry",Some(0),json!({
                "m_gameMessage":{"m_gameMessage":"0x0240000000007E01"},
                "m_39B47960":mode,"m_filter":filter,"m_44D0D060":subject,
                "m_33DA5163":plug(&[],&[]),"m_452862E6":plug(&[],&[])}))
        ],json!([1]),json!([0]));
        let mut world=MessageWorld::default();
        let component=Component::start(Arc::new(store(vec![model])),4002,Variables::new(),
            vec![Root::new(1,7420)],0,&mut world,MAX_INIT_WORK).unwrap();
        let snapshot=component.snapshot().unwrap();
        assert_eq!(snapshot.instances[&1].states[&0].kind,StateKind::MessageIdle,
            "unsupported native receiver capabilities must keep their pre-existing header/lifecycle path");
        assert!(snapshot.diagnostics.is_empty(),"{:?}",snapshot.diagnostics);
    }
}

#[test]
fn persistent_sender_first_nonzero_topic_defines_registration_frame() {
    let model=graph(7440,vec![
        node(0,"STUStatescriptEntry",None,json!({"m_outPlug":plug(&[(1,"m_beginPlug")],&[])})),
        node(1,"STU_38EE1100",Some(0),json!({"m_gameMessage":var(991,true),
            "m_target":{"$":"STU_9B213168","m_targets":var(901,true)},"m_params":null,"m_priority":null}))
    ],json!([1]),json!([0]));
    let mut world=MessageWorld::default();
    let mut sender=Component::start(Arc::new(store(vec![model])),4001,
        Variables::from([(901,Value::Array(vec![Value::Entity(4002)])),(991,Value::Asset(0))]),
        vec![Root::new(1,7440)],0,&mut world,MAX_INIT_WORK).unwrap();
    sender.advance_frame(3,&mut world).unwrap();world.commit();assert!(world.records.is_empty());
    sender.set_entity_variable(991,Value::Asset(0x0240_0000_0000_7e01),&mut world).unwrap();
    // The setter queues Changed; execute the operation at frame3 explicitly.
    sender.run_now(&mut world).unwrap();
    sender.advance_frame(4,&mut world).unwrap();world.commit();
    assert_eq!(world.records.values().next().unwrap().frame,3,
        "a zero topic returns before the native frame callback; activation frame must not be fabricated");
    assert!(sender.snapshot().unwrap().diagnostics.is_empty());
}

#[test]
fn explicit_scene_namespace_sender_keeps_legacy_route_and_actor_targets_use_registry() {
    for scene in [true,false] {
        let targets=if scene {json!({"$":"STU_A3DEF368","m_EE729DCB":0})}else{var(901,true)};
        let model=graph(7450,vec![
            node(0,"STUStatescriptEntry",None,json!({"m_outPlug":plug(&[(1,"m_beginPlug")],&[])})),
            node(1,"STU_38EE1100",Some(0),json!({
                "m_gameMessage":{"$":"STUConfigVarGameMessage","m_gameMessage":"0x0240000000007E20","m_resourceKey":null,"m_EE729DCB":0},
                "m_target":{"$":"STU_9B213168","m_targets":targets},"m_priority":null,"m_67FD6A60":0,
                "m_params":[{"m_B5051BCE":"0x0A40000000000008","m_value":{"$":"STU_B5A0CAF0","m_EE729DCB":0}}]}))
        ],json!([1]),json!([0]));
        let mut world=MessageWorld{identities:Some(BTreeMap::from([(4001,1),(4002,2)])),..Default::default()};
        let component=Component::start(Arc::new(store(vec![model])),4001,
            Variables::from([(901,Value::Array(vec![Value::Entity(4002)]))]),
            vec![Root::new(1,7450)],0,&mut world,MAX_INIT_WORK).unwrap();
        assert!(component.snapshot().unwrap().diagnostics.is_empty(),"{:?}",component.snapshot().unwrap().diagnostics);
        if scene {
            assert_eq!(component.snapshot().unwrap().instances[&1].states[&0].kind,StateKind::SendMessage);
            assert_eq!(world.ordinary_calls,1,"retain the pre-existing recipient-set callback route");
            assert_eq!(world.published.len(),1);assert_eq!(world.published[0].0,7000);
            assert_eq!(world.published[0].1.id,0x0240_0000_0000_7e20);
            assert_eq!(world.published[0].1.parameters.get(&8),Some(&Value::Entity(4001)));
            assert!(world.pending.is_empty()&&world.records.is_empty(),"scene namespace must not acquire a fabricated ECS token");
        }else{
            assert_eq!(component.snapshot().unwrap().instances[&1].states[&0].kind,StateKind::PersistentMessageSend);
            assert_eq!(world.ordinary_calls,0);assert!(!world.pending.is_empty());world.commit();
            assert_eq!(world.records.len(),1);assert_eq!(world.records.values().next().unwrap().targets,vec![(4002,2)]);
        }
    }
}


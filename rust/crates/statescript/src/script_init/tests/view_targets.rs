use std::cell::Cell;

use super::*;
use crate::script_init::ViewTargetQuery;

struct AimedWorld {
    ranked: Vec<u32>,
    enemy: u32,
    immune: u32,
    candidate_variable: u32,
}

impl World for AimedWorld {
    fn position(&mut self, _: u32) -> Option<[f64; 3]> {
        None
    }

    fn body_eye_position(&self, _: u32) -> Option<[f64; 3]> {
        Some([0., 1.5, 0.])
    }

    fn forward(&self, _: u32) -> Option<[f64; 3]> {
        Some([0., 0., 1.])
    }

    fn entity_variable(&mut self, entity: u32, id: u32) -> Option<Value> {
        (id == self.candidate_variable).then_some(Value::Bool(entity == self.immune))
    }

    fn entities_hostile(&self, _: Site, _: u32, target: u32, _: bool) -> Option<bool> {
        Some(target == self.enemy)
    }

    fn entity_team(&self, _: Site, entity: u32) -> Option<i8> {
        Some(i8::from(entity == self.enemy))
    }

    fn view_targets(&self, _: Site, query: &ViewTargetQuery<'_>) -> Option<Vec<u32>> {
        assert_eq!(query.eye_heading, Some(0.));
        assert_eq!(query.offset, [0., 1.5, 0.]);
        assert!(query.sight.is_some());
        Some(self.ranked.iter().take(query.limit).copied().collect())
    }
}

struct ViewWorld {
    expected: Json,
    responses: Option<Vec<u32>>,
    calls: Cell<usize>,
    owner: u32,
}

impl World for ViewWorld {
    fn entity_variable(&mut self, _entity: u32, _id: u32) -> Option<Value> {
        None
    }

    fn position(&mut self, _entity: u32) -> Option<[f64; 3]> {
        None
    }

    fn view_targets(&self, site: Site, query: &ViewTargetQuery<'_>) -> Option<Vec<u32>> {
        let value = |key| self.expected[key].as_f64().unwrap();
        assert_eq!((site.entity, query.source), (self.owner, self.owner));
        assert_eq!(query.range, value("range"));
        assert_eq!(query.aperture, value("aperture"));
        assert_eq!(query.limit as f64, value("limit"));
        assert_eq!(
            query.offset,
            serde_json::from_value::<[f64; 3]>(self.expected["offset"].clone()).unwrap()
        );
        assert_eq!(
            query.profile,
            crate::script_graph::asset_guid(&self.expected["profile"]).unwrap()
        );
        assert_eq!(query.masks, [1, 0, 16]);
        assert_eq!(query.ranking["$"], "STU_B61DA2A5");
        let sight = query.sight.unwrap();
        assert_eq!(sight.static_mask, 2);
        assert_eq!(sight.block_actor_flags, 0);
        assert_eq!(sight.samples, [0.5]);
        self.calls.set(self.calls.get() + 1);
        self.responses.clone()
    }
}

#[test]
fn view_tracker_keeps_order_resamples_and_distinguishes_unavailable() {
    let fixture: Json = serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/script-view-targets-v1.json"
    ))
    .unwrap();
    let input = &fixture["input"];
    let expected = &fixture["expected"];
    let owner = u32::try_from(input["owner"].as_u64().unwrap()).unwrap();
    let output = u32::try_from(expected["output_variable"].as_u64().unwrap()).unwrap();
    let period = u32::try_from(expected["period_frames"].as_u64().unwrap()).unwrap();
    let targets: Vec<u32> = serde_json::from_value(input["targets"].clone()).unwrap();
    let expected_targets = Value::Array(targets.iter().copied().map(Value::Entity).collect());
    let make = |index, fields: Json| {
        let data = json!({"version":1,"bodies":{},"missing":[],
            "view_sight_profiles":{(expected["profile"].as_str().unwrap()):{
                "static_mask":2,"block_actor_flags":0,"samples":[0.5]
            }},
            "graphs":[{
            "index":index,"items":3,"entries":[0],"states":[1],"remote":[],"sync_vars":[],
            "containers":{},"unknown_nodes":[],"fields":{},
            "header":{"m_nodesBitCount":2,"m_statesBitCount":2,"m_remoteSyncNodesBitCount":2,"m_syncVarsBitCount":2},
            "nodes":[
                {"pos":0,"rid":0,"uid":0,"remote":-1,"state":null,"server_only":false,"client_only":false,
                 "class":"STUStatescriptEntry","fields":{"m_outPlug":{"$":"Plug","links":[[1,"m_beginPlug"]]}}},
                {"pos":1,"rid":1,"uid":1,"remote":-1,"state":0,"server_only":false,"client_only":false,
                 "class":"STUStatescriptStateTrackTargets","fields":fields},
                {"pos":2,"rid":2,"uid":2,"remote":-1,"state":null,"server_only":false,"client_only":false,
                 "class":"STUStatescriptActionSetVar","fields":{
                    "m_ADEB6E05":true,
                    "m_out_Var":{"$":"STUConfigVarDynamic","m_identifier":65,"m_60DB8F99":false},
                    "m_value":17
                 }}
            ]
        }]});
        Arc::new(GraphStore::from_json(&serde_json::to_vec(&data).unwrap()).unwrap())
    };
    for index in [607, 816] {
        let graphs = make(index, input["field_shape"].clone());
        assert!(graphs.uses_room_spatial_frame());
        assert!(graphs.uses_spatial_actor_rays());
        let mut world = ViewWorld {
            expected: expected.clone(),
            responses: Some(targets.clone()),
            calls: Cell::new(0),
            owner,
        };
        let mut component = Component::start(
            graphs,
            owner,
            Variables::new(),
            vec![Root::new(1, index)],
            10,
            &mut world,
            MAX_INIT_WORK,
        )
        .unwrap();
        let published = |component: &Component| {
            component.snapshot().unwrap().instances[&1]
                .variables
                .get(&output)
                .cloned()
        };
        assert_eq!(published(&component), Some(expected_targets.clone()));
        world.responses = Some(Vec::new());
        component
            .advance_frame(10 + period - 1, &mut world)
            .unwrap();
        assert_eq!(world.calls.get(), 1);
        assert_eq!(published(&component), Some(expected_targets.clone()));
        component.advance_frame(10 + period, &mut world).unwrap();
        assert_eq!(world.calls.get(), 2);
        assert_eq!(published(&component), Some(Value::Array(Vec::new())));
        world.responses = None;
        component
            .advance_frame(10 + 2 * period, &mut world)
            .unwrap();
        assert!(
            component
                .snapshot()
                .unwrap()
                .diagnostics
                .iter()
                .any(|entry| {
                    entry.issue == Issue::ObservationUnavailable
                })
        );
        assert_eq!(published(&component), Some(Value::Array(Vec::new())));
    }

    let mut fields = input["field_shape"].clone();
    let aimed = &input["aimed"];
    let number = |key: &str| aimed[key].as_u64().unwrap() as u32;
    let mut world = AimedWorld {
        ranked: serde_json::from_value(aimed["ranked"].clone()).unwrap(),
        enemy: number("enemy"),
        immune: number("immune_ally"),
        candidate_variable: number("candidate_variable"),
    };
    fields["m_1C2A9945"] = json!(0);
    fields["m_8DCA77B6"] = Json::Null;
    fields["m_05BE62DD"] = json!({"$":"STU_21A13145","m_entity":{"$":"STU_B5A0CAF0"}});
    fields["m_D45E22FA"] = json!({"$":"STU_C8C4C20D","m_entity":{"$":"STU_B5A0CAF0"}});
    fields["m_C39691D9"]["m_value"] = aimed["limit"].clone();
    fields["m_filter"]["m_condition"] = json!({"$":"STU_919FD47C",
        "m_expression":{"$":"STUConfigVarExpressionData","m_opcodes":[13,0,7,1,15,30,0],
        "m_dynamicVars":[{"$":"STUConfigVarDynamic","m_identifier":8,"m_60DB8F99":0},
                         {"$":"STUConfigVarDynamic","m_identifier":number("candidate_variable"),"m_60DB8F99":0}]}});
    for (mode, selected) in [(1, number("eligible_ally")), (2, number("enemy"))] {
        fields["m_filter"]["m_27CF71D5"] = json!(mode);
        let component = Component::start(
            make(608, fields.clone()),
            owner,
            Variables::new(),
            vec![Root::new(1, 608)],
            10,
            &mut world,
            MAX_INIT_WORK,
        )
        .unwrap();
        let snapshot = component.snapshot().unwrap();
        assert_eq!(
            snapshot.instances[&1].variables.get(&output),
            Some(&Value::Array(vec![Value::Entity(selected)])),
            "{:?}",
            snapshot.diagnostics
        );
    }

    let mut fields = input["field_shape"].clone();
    fields["m_transitionPlug"] = json!([{"$":"Plug","links":[[2,"m_inPlug"]]}]);
    let graphs = make(915, fields);
    for response in [Some(Vec::new()), None] {
        let available = response.is_some();
        let mut world = ViewWorld {
            expected: expected.clone(),
            responses: response,
            calls: Cell::new(0),
            owner,
        };
        let component = Component::start(
            Arc::clone(&graphs),
            owner,
            Variables::new(),
            vec![Root::new(1, 915)],
            10,
            &mut world,
            MAX_INIT_WORK,
        )
        .unwrap();
        let snapshot = component.snapshot().unwrap();
        assert_eq!(
            snapshot.instances[&1].variables.get(&65),
            available.then_some(&Value::Integer(17))
        );
    }
}

struct DynamicSightWorld {
    owner: u32,
    ranked: Vec<u32>,
    blocked: Vec<u32>,
    expected_profile: u64,
    excluded_tag: u64,
}

impl World for DynamicSightWorld {
    fn position(&mut self, _: u32) -> Option<[f64; 3]> { Some([0.;3]) }
    fn body_eye_position(&self, _: u32) -> Option<[f64;3]> { Some([0.,1.5,0.]) }
    fn forward(&self, _: u32) -> Option<[f64;3]> { Some([0.,0.,1.]) }
    fn entity_variable(&mut self, _:u32, _:u32) -> Option<Value> { None }
    fn entity_team(&self, _:Site, entity:u32) -> Option<i8> { Some(i8::from(entity!=self.owner)) }
    fn entities_hostile(&self, _:Site, _:u32, entity:u32, _:bool) -> Option<bool> { Some(entity!=self.owner) }
    fn entity_filter_flags(&self, _:Site, _:u32) -> Option<u64> { Some(1) }
    fn has_target_tag(&self, _:Site, entity:u32, tag:u64) -> Option<bool> {
        assert_eq!(tag,self.excluded_tag);
        Some(self.blocked.contains(&entity))
    }
    fn view_targets(&self, _:Site, query:&ViewTargetQuery<'_>) -> Option<Vec<u32>> {
        assert_eq!(query.profile,self.expected_profile);
        assert_eq!(query.sight.is_some(),self.expected_profile!=0,
            "the dynamic resource must follow its current provider");
        Some(self.ranked.iter().copied().take(query.limit).collect())
    }
    fn admits_generic_player_runtime(&self, _:Site) -> bool { true }
    fn cone_targets_directed(&self, _:Site, _:u32, _:[f64;3], _:f64, _:f64, _:f64,
        _:Option<f64>, _:Option<f64>, _:bool, _: &Json) -> Option<Vec<crate::script_init::TrackedTarget>> {
        Some(self.ranked.iter().copied().map(Into::into).collect())
    }
}

#[test]
fn dynamic_view_tracker_filters_tags_before_limit_and_retargets() {
    let case:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/view-target-dynamic-profile-v1.json")).unwrap();
    let original:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/script-view-targets-v1.json")).unwrap();
    let input=&case["input"];
    let number=|name|u32::try_from(input[name].as_u64().unwrap()).unwrap();
    let profile=|i|crate::script_graph::asset_guid(&input["profiles"][i]).unwrap();
    let output=number("output_variable");
    let mut fields=original["input"]["field_shape"].clone();
    fields["m_8DCA77B6"]=Json::Null;
    fields["m_05BE62DD"]=json!({"$":"STU_21A13145","m_entity":{"$":"STU_B5A0CAF0"}});
    fields["m_D45E22FA"]=json!({"$":"STU_C8C4C20D","m_entity":{"$":"STU_B5A0CAF0"}});
    fields["m_C39691D9"]=var(number("limit_variable"),false);
    fields["m_filter"]["m_27CF71D5"]=json!(2);
    fields["m_filter"]["m_8B2A4DF3"]=json!({"$":"STU_357DABBB","m_7D7C86A1":input["excluded_tag"]});
    fields["m_3D667CE3"]["m_C1903771"]=var(number("profile_variable"),false);
    let make=|fields:Json| {
        let mut tracker=node(1,"STUStatescriptStateTrackTargets",Some(0),fields);
        // The general test helper writes a JSON bool. This native field
        // layout requires the numeric state flag present in extracted data.
        tracker["fields"]["m_2BBEEAB8"]=json!(1);
        Arc::new(GraphStore::from_json(&serde_json::to_vec(&json!({
        "version":1,"bodies":{},"missing":[],
        "view_sight_profiles":{
            (input["profiles"][0].as_str().unwrap()):{"static_mask":2,"block_actor_flags":0,"samples":[0.5]},
            (input["profiles"][1].as_str().unwrap()):{"static_mask":4,"block_actor_flags":0,"samples":[0.5]}
        },
        "graphs":[{"index":809,"items":2,"entries":[0],"states":[1],"remote":[],"sync_vars":[],
            "containers":{},"unknown_nodes":[],"fields":{},
            "header":{"m_nodesBitCount":2,"m_statesBitCount":2,"m_remoteSyncNodesBitCount":2,"m_syncVarsBitCount":2},
            "nodes":[node(0,"STUStatescriptEntry",None,json!({"m_outPlug":plug(&[(1,"m_beginPlug")],&[])})),
                tracker]}]
    })).unwrap()).unwrap())
    };
    let world=||DynamicSightWorld {
        owner:number("owner"),ranked:serde_json::from_value(input["ranked"].clone()).unwrap(),
        blocked:serde_json::from_value(input["blocked_before"].clone()).unwrap(),
        expected_profile:profile(0),excluded_tag:crate::script_graph::asset_guid(&input["excluded_tag"]).unwrap(),
    };
    let root=||{
        let mut root=Root::new(1,809);
        root.variables=Variables::from([(number("profile_variable"),Value::Asset(profile(0))),
            (number("limit_variable"),Value::Integer(input["limit"].as_i64().unwrap()))]);
        root
    };
    let published=|component:&Component|component.snapshot().unwrap().instances[&1].variables.get(&output).cloned();
    let targets=|key|Some(Value::Array(serde_json::from_value::<Vec<u32>>(case["expected"][key].clone())
        .unwrap().into_iter().map(Value::Entity).collect()));
    let mut aimed_world=world();
    let graphs=make(fields.clone());
    assert!(graphs.uses_spatial_actor_rays());
    let mut component=Component::start(graphs,number("owner"),Variables::new(),vec![root()],
        10,&mut aimed_world,MAX_INIT_WORK).unwrap();
    assert_eq!(published(&component),targets("initial"));
    aimed_world.blocked=serde_json::from_value(input["blocked_after"].clone()).unwrap();
    aimed_world.expected_profile=profile(1);
    component.set_instance_variable(1,number("profile_variable"),Value::Asset(profile(1)),&mut aimed_world).unwrap();
    component.advance_frame(16,&mut aimed_world).unwrap();
    assert_eq!(published(&component),targets("after_profile_and_recipient_change"));
    aimed_world.expected_profile=0;
    component.set_instance_variable(1,number("profile_variable"),Value::Null,&mut aimed_world).unwrap();
    component.advance_frame(22,&mut aimed_world).unwrap();
    assert_eq!(published(&component),targets("after_profile_and_recipient_change"));
    component.set_instance_variable(1,number("limit_variable"),Value::Integer(0),&mut aimed_world).unwrap();
    component.advance_frame(28,&mut aimed_world).unwrap();
    assert_eq!(published(&component),targets("zero_limit"));
    assert!(component.snapshot().unwrap().initialization_complete(),"{:?}",component.snapshot().unwrap().diagnostics);

    // A less specialized spatial shape still enforces the same count and tags.
    fields["m_08285CD6"]=json!(0);
    let mut generic_world=world();
    let mut component=Component::start(make(fields),number("owner"),Variables::new(),vec![root()],
        10,&mut generic_world,MAX_INIT_WORK).unwrap();
    assert_eq!(published(&component),targets("initial"));
    component.set_instance_variable(1,number("limit_variable"),Value::Integer(2),&mut generic_world).unwrap();
    component.advance_frame(11,&mut generic_world).unwrap();
    assert_eq!(published(&component),targets("generic_limit_two"));
    component.set_instance_variable(1,number("limit_variable"),Value::Integer(0),&mut generic_world).unwrap();
    component.advance_frame(12,&mut generic_world).unwrap();
    assert_eq!(published(&component),targets("zero_limit"));
    assert!(component.snapshot().unwrap().initialization_complete(),"{:?}",component.snapshot().unwrap().diagnostics);
}


#[test]
fn generic_trackers_preserve_native_relationship_or_after_spatial_candidates() {
    struct NativeFilterWorld<'a> {fixture:&'a Json,case:&'a Json}
    impl World for NativeFilterWorld<'_> {
        fn position(&mut self,_:u32)->Option<[f64;3]> {Some([0.;3])}
        fn forward(&self,_:u32)->Option<[f64;3]> {Some([0.,0.,1.])}
        fn entity_variable(&mut self,_:u32,_:u32)->Option<Value> {None}
        fn entity_filter_flags(&self,_:Site,entity:u32)->Option<u64> {
            if entity==self.fixture["source"].as_u64().unwrap() as u32 {self.fixture["source_flags"].as_u64()}
            else {self.case["target_flags"].as_u64()}
        }
        fn entities_hostile(&self,_:Site,_:u32,_:u32,_:bool)->Option<bool> {self.case["hostile"].as_bool()}
        fn admits_generic_player_runtime(&self,_:Site)->bool {true}
        fn cone_targets_directed(&self,_:Site,_:u32,_:[f64;3],_:f64,_:f64,_:f64,
            _:Option<f64>,_:Option<f64>,_:bool,_:&Json)->Option<Vec<crate::script_init::TrackedTarget>> {
            Some(vec![(self.case["target"].as_u64().unwrap() as u32).into()])
        }
    }
    let fixture:Json=serde_json::from_str(include_str!("../../../../../../fixtures/behavior/native-filter-masks-v1.json")).unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let masks=&case["entity_masks"];
        let relationships=&case["relationship_masks"];
        let fields=json!({
            "m_08285CD6":0,"m_8DCA77B6":{"$":"STU_B5A0CAF0"},
            "m_radius":{"$":"STUConfigVarInt","m_value":40},
            "m_A30B383E":{"$":"STUConfigVarInt","m_value":20},
            "m_8A2905A0":var(700,false),
            "m_filter":{"$":"STUConfigVarFilter",
                "m_84065FD1":masks[0],"m_1E14CCA8":masks[1],"m_4EA686DB":masks[2],
                "m_27CF71D5":relationships[0],"m_66747E7D":relationships[1],"m_89831602":relationships[2]}
        });
        let graphs=Arc::new(store(vec![graph(611,vec![
            node(0,"STUStatescriptEntry",None,json!({"m_outPlug":plug(&[(1,"m_beginPlug")],&[])})),
            node(1,"STUStatescriptStateTrackTargets",Some(0),fields)
        ],json!([1]),json!([0]))]));
        let mut world=NativeFilterWorld {fixture:&fixture,case};
        let component=Component::start(graphs,fixture["source"].as_u64().unwrap() as u32,
            Variables::new(),vec![Root::new(1,611)],0,&mut world,MAX_INIT_WORK).unwrap();
        let snapshot=component.snapshot().unwrap();
        assert!(snapshot.diagnostics.is_empty(),"{:?}",snapshot.diagnostics);
        let expected=if case["expected"].as_bool().unwrap() {
            vec![Value::Entity(case["target"].as_u64().unwrap() as u32)]
        } else {Vec::new()};
        assert_eq!(snapshot.instances[&1].variables.get(&700),Some(&Value::Array(expected)),"{}",case["name"]);
    }
}

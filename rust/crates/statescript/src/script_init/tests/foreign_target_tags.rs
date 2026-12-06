use super::*;

struct TagWorld {
    target: u32,
    generation: u64,
}

impl World for TagWorld {
    fn entity_variable(&mut self, _: u32, _: u32) -> Option<Value> {
        None
    }

    fn position(&mut self, _: u32) -> Option<[f64; 3]> {
        None
    }

    fn room_body_generation(&self, wire: u32) -> Option<u64> {
        (wire == self.target).then_some(self.generation)
    }

    fn set_target_tag_effect(&mut self, _: Site, effect: TargetTagEffect, _: bool) -> bool {
        effect.entity == self.target
    }

    fn admits_generic_player_runtime(&self, _: Site) -> bool {
        true
    }
}

#[test]
fn foreign_target_tags_release_by_state_and_preserve_target_generation() {
    let fixture: Json = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/script-foreign-target-tags-v1.json"
    )))
    .unwrap();
    let input = &fixture["input"];
    let expected = &fixture["expected"];
    let source = input["source"].as_u64().unwrap() as u32;
    let target = input["target"].as_u64().unwrap() as u32;
    let tag = crate::script_graph::asset_guid(&input["tag"]).unwrap();
    let nodes = (0..3)
        .map(|position| {
            let field = if position == 2 {
                "m_44D1BE94"
            } else {
                "m_targetTags"
            };
            let mut fields = json!({"m_31714AFC":var(9, false)});
            fields[field] = json!({"$":"STU_357DABBB", "m_7D7C86A1":input["tag"]});
            node(position, "STU_E56BA8D8", Some(position), fields)
        })
        .collect();
    let mut root = Root::listener(1, 0x4402, None);
    root.variables.insert(9, Value::Entity(target));
    let mut world = TagWorld {
        target,
        generation: input["target_generation"].as_u64().unwrap(),
    };
    let mut component = Component::start(
        Arc::new(store(vec![graph(
            0x4402,
            nodes,
            json!([0, 1, 2]),
            json!([]),
        )])),
        source,
        Variables::new(),
        vec![root],
        0,
        &mut world,
        MAX_INIT_WORK,
    )
    .unwrap();
    let records = |component: &Component, world: &TagWorld| {
        component
            .snapshot()
            .unwrap()
            .foreign_target_tag_effects(|wire| world.room_body_generation(wire))
            .collect::<Vec<_>>()
    };
    let presence = |records: &[TargetTagEffect]| {
        let mut effects = TargetTagEffects::default();
        for &effect in records {
            effects.apply(effect, true);
        }
        let mut snapshot = TargetTagSnapshot::default();
        snapshot.apply_effects(&effects);
        snapshot.presence(tag)
    };
    for raw in [0, 1] {
        component
            .run(&mut world, |vm| vm.begin(StateKey { instance: 1, raw }, 0))
            .unwrap();
    }
    assert_eq!(
        records(&component, &world).len() as u64,
        expected["overlapping_grants"].as_u64().unwrap()
    );
    component
        .run(&mut world, |vm| {
            vm.end(
                StateKey {
                    instance: 1,
                    raw: 0,
                },
                true,
                0,
            )
        })
        .unwrap();
    assert_eq!(
        records(&component, &world).len() as u64,
        expected["after_one_grant_ends"].as_u64().unwrap()
    );
    component
        .run(&mut world, |vm| {
            vm.begin(
                StateKey {
                    instance: 1,
                    raw: 2,
                },
                0,
            )
        })
        .unwrap();
    assert_eq!(
        presence(&records(&component, &world)),
        expected["while_suppressed"].as_bool()
    );
    component
        .run(&mut world, |vm| {
            vm.end(
                StateKey {
                    instance: 1,
                    raw: 2,
                },
                true,
                0,
            )
        })
        .unwrap();
    assert_eq!(
        presence(&records(&component, &world)),
        expected["after_suppression_ends"].as_bool()
    );
    world.generation = input["replacement_generation"].as_u64().unwrap();
    assert_eq!(
        records(&component, &world).len() as u64,
        expected["inherited_by_replacement"].as_u64().unwrap()
    );
    component
        .run(&mut world, |vm| {
            vm.begin(
                StateKey {
                    instance: 1,
                    raw: 0,
                },
                0,
            )
        })
        .unwrap();
    assert_eq!(
        records(&component, &world).len() as u64,
        expected["reapplied_to_replacement"].as_u64().unwrap()
    );
    component.teardown(&mut world).unwrap();
    assert_eq!(
        records(&component, &world).len() as u64,
        expected["after_teardown"].as_u64().unwrap()
    );
}

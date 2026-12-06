use super::*;

#[test]
fn resetting_a_cooldown_keeps_later_activations_timed_in_both_scopes() {
    let graphs = Arc::new(GraphStore::from_json(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"), "/../../../fixtures/behavior/ability-cooldown-reset-v1.json"
    ))).unwrap());
    for graph in [86, 87] {
        let mut world = EmptyWorld;
        let mut component = Component::start(Arc::clone(&graphs), 0xa000_0101,
            Variables::from([(830, Value::Float(0.0)), (831, Value::Bool(false))]),
            vec![Root::new(2, graph)], 0, &mut world, MAX_INIT_WORK).unwrap();
        let owner = if graph == 87 { 0 } else { 2 };
        let read = |component: &Component| {
            let snapshot = component.snapshot().unwrap();
            let value = snapshot.resolved_bindings.get(&(owner, 830))
                .or_else(|| if owner == 0 { snapshot.variables.get(&830) }
                    else { snapshot.instances[&owner].variables.get(&830) });
            match value { Some(Value::Float(seconds)) => *seconds,
                other => panic!("expected cooldown seconds, got {other:?}") }
        };
        let command = |component: &mut Component, world: &mut EmptyWorld, frame, buttons| {
            component.advance_command(Command { frame, buttons, ..Default::default() }, world).unwrap();
        };
        component.set_instance_variable(2, 831, Value::Bool(true), &mut world).unwrap();
        command(&mut component, &mut world, 1, 8);
        command(&mut component, &mut world, 2, 0);
        assert!(read(&component) > 4.9);
        component.set_instance_variable(2, 831, Value::Bool(false), &mut world).unwrap();
        command(&mut component, &mut world, 3, 8);
        command(&mut component, &mut world, 4, 0);
        for reset_frame in [5, 100] {
            assert_eq!(component.reset_all_cooldowns(&mut world).unwrap(), 1);
            assert_eq!(read(&component), 0.0);
            assert!(component.snapshot().unwrap().resolved_bindings.contains_key(&(owner, 830)),
                "a reset must keep the live cooldown slot for the next authored write");
            component.set_instance_variable(2, 831, Value::Bool(true), &mut world).unwrap();
            command(&mut component, &mut world, reset_frame, 8);
            command(&mut component, &mut world, reset_frame + 1, 0);
            assert!(component.snapshot().unwrap().instances[&2].states[&0].ability_running());
            assert!(read(&component) > 4.9, "the next activation must re-arm its cooldown");
            component.set_instance_variable(2, 831, Value::Bool(false), &mut world).unwrap();
            command(&mut component, &mut world, reset_frame + 2, 8);
            command(&mut component, &mut world, reset_frame + 3, 0);
            let armed = read(&component);
            let now = component.now_ms();
            for frame in reset_frame + 4..=reset_frame + 40 {
                command(&mut component, &mut world, frame, 0);
            }
            let remaining = read(&component);
            let elapsed = (component.now_ms() - now) as f64 / 1000.;
            assert!(remaining > 0. && (armed - elapsed - remaining).abs() < 0.02,
                "the new timer must decay: armed{armed}, elapsed{elapsed}, left{remaining}");
            component.set_instance_variable(2, 831, Value::Bool(true), &mut world).unwrap();
            command(&mut component, &mut world, reset_frame + 41, 8);
            command(&mut component, &mut world, reset_frame + 42, 0);
            assert!(!component.snapshot().unwrap().instances[&2].states[&0].ability_running(),
                "an early press after a reset/restart must still be rejected");
            assert!(read(&component) <= remaining);
        }
    }
}

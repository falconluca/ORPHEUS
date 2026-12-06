use super::*;
use crate::script_init::machine::Event;

#[derive(Default)]
struct TeleportWorld(Vec<(u32,[f64;3])>);
impl World for TeleportWorld {
    fn position(&mut self,_entity:u32)->Option<[f64;3]> {None}
    fn entity_variable(&mut self,_entity:u32,_id:u32)->Option<Value> {None}
    fn admits_generic_player_runtime(&self,_site:Site)->bool {true}
    fn queue_scripted_motion(&mut self,_site:Site,frame:u32,motion:ScriptedMotion)->Option<bool> {
        if let ScriptedMotion::Teleport(relocation)=motion {
            self.0.push((frame,relocation.teleport_destination().unwrap()));
        }
        Some(true)
    }
}

#[test]
fn root_teleport_expires_by_authored_duration_and_accepts_a_later_destination() {
    let fixture:Json=serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/behavior/root-teleport-lifecycle-v1.json"))).unwrap();
    let graphs=Arc::new(GraphStore::from_json(fixture["bundle"].to_string().as_bytes()).unwrap());
    let destination:[f64;3]=serde_json::from_value(fixture["second_destination"].clone()).unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let mut world=TeleportWorld::default();
        let mut component=Component::start(Arc::clone(&graphs),10,Variables::new(),
            vec![Root::new(1,case["graph"].as_u64().unwrap() as u32)],0,&mut world,MAX_INIT_WORK).unwrap();
        assert!(component.snapshot().unwrap().diagnostics.is_empty());
        assert_eq!(world.0,vec![(1,[8.,2.,9.])]);
        let deadline=case["end_ms"].as_u64();
        assert_eq!(component.snapshot().unwrap().instances[&1].states[&0].teleport_end_ms,deadline);
        // advance_frame completes the inclusive [frame*16, frame*16+15]
        // interval. Choose the interval containing the authored deadline.
        let frame=deadline.map_or(40,|deadline|u32::try_from(deadline/FRAME_MS).unwrap());
        if let Some(deadline)=deadline {
            component.advance_frame(frame-1,&mut world).unwrap();
            assert!(component.now_ms()<deadline,
                "before-expiry sample advanced to {} past {deadline}",component.now_ms());
            assert!(component.snapshot().unwrap().instances[&1].states[&0].active);
        }
        component.advance_frame(frame,&mut world).unwrap();
        if let Some(deadline)=deadline {
            assert!(component.now_ms()>=deadline,
                "expiry sample ended at {} before {deadline}",component.now_ms());
        }
        let managed=case["managed_root"]==true;
        assert_eq!(component.snapshot().unwrap().instances[&1].states[&0].active,!managed);
        let restart_clock=component.now_ms();
        component.run(&mut world,|vm| {
            vm.write(VarKey::Instance(1,501),Value::Vector(destination))?;
            vm.machine.queues.push(1,vm.machine.now_ms,Event::Begin(0))?;
            Ok(())
        }).unwrap();
        component.run_now(&mut world).unwrap();
        let state=&component.snapshot().unwrap().instances[&1].states[&0];
        if managed {
            assert!(state.active);
            assert_eq!(state.activation,2);
            assert_eq!(world.0.len(),2);
            assert_eq!(world.0[1],(frame+1,destination));
            assert_eq!(state.start_ms,restart_clock);
            assert_eq!(state.teleport_end_ms,Some(restart_clock+deadline.unwrap()));
        } else {
            let golden=&fixture["scoped_golden"];
            assert_eq!(state.active,golden["active"].as_bool().unwrap());
            assert_eq!(state.activation,u16::try_from(golden["activation"].as_u64().unwrap()).unwrap());
            assert_eq!(state.start_ms,golden["start_ms"].as_u64().unwrap());
            assert_eq!(state.teleport_end_ms,None);
            assert_eq!(world.0.len(),golden["teleports"].as_u64().unwrap() as usize);
        }
    }
}

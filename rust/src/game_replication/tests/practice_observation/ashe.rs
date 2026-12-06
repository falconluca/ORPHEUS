use super::*;
use crate::game_clock::TICK_PERIOD;

#[test]
#[ignore = "requires the 104319 Ashe graphs and Practice Range"]
fn prepared_ashe_cast_receives_owner_animation_during_cast() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let hero = scene.heroes().find_hero("Ashe").unwrap().guid;
    let viewer = PlayerAppearance {entity:OWNER,team:0,slot:0,card:&PlayerCard::default()};
    let (mut peers,bodies,mut tick)=select_practice_peers(&mut scene,&[PlayerAppearance {entity:OWNER,team:0,slot:0,card:viewer.card}], [hero]);
    let mut samples = Vec::new();
    let mut first_native_active = None;
    let mut first_acknowledged_active = None;
    for frame in 0..=160_u32 {
        tick+=1;
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        if frame==50 {
            scene.simulation_mut().player_body_mut(bodies[0]).unwrap().runtime.as_mut().unwrap()
                .set_ult_charge_percent(100.).unwrap();
        }
        peers[0].0.queue_commands(tick,&[Command {
            frame:tick,yaw:-16384,buttons:if frame==85{32}else{0},..Default::default()
        }]);
        peers[0].0.advance_input(&mut scene,&viewer,RETAIL_QUANTA,16).unwrap();
        let (room,queries)=scene.bot_simulation();
        room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
        let raw=room.player_body(bodies[0]).unwrap().runtime.as_ref().unwrap().snapshot().unwrap();
        let cast=raw.instances.iter().find(|(_,instance)|instance.graph==0x1536).unwrap();
        let active=cast.1.states.get(&3).is_some_and(|state|state.active);
        if active {first_native_active.get_or_insert(frame);}
        if frame>=80 && frame<=125 && frame%5==0 {
            let stacks=raw.bindings.iter().filter(|((_,key),_)|matches!(*key,33|338|342|7605))
                .map(|(key,value)|(*key,format!("{value:?}"))).collect::<Vec<_>>();
            samples.push(json!({"f":frame,"raw":active,"start":cast.1.states.get(&3).map(|s|s.start_ms),
                "shared":raw.variables.iter().filter(|(key,_)|matches!(**key,33|338|342|7605))
                    .map(|(key,value)|(*key,format!("{value:?}"))).collect::<Vec<_>>(),
                "stacks":stacks}));
        }
        if tick%crate::game_clock::SEND_EVERY==0 {
            let (world,egress)=&mut peers[0];
            world.present(&scene,tick).unwrap();
            let (_,sent)=transmit(world,Some(scene.simulation_mut()),egress,tick,tick-FIRST_TICK);
            transport_outcome(world,egress,sent.sequence,true);
            if let Some((_,base))=world.body_script.as_ref().and_then(|body|body.stream.base()) {
                if base.graph_has_active_state(0x1536,3) {
                    first_acknowledged_active.get_or_insert(frame);
                }
            }
        }
    }
    eprintln!("Ashe animation begin {first_native_active:?}, acknowledged {first_acknowledged_active:?}, {samples:?}");
    let raw=first_native_active.expect("Ashe gesture never began");
    let acknowledged=first_acknowledged_active.expect("owner never acknowledged the cast gesture");
    assert!(acknowledged<=raw+crate::game_clock::SEND_EVERY+1,
        "cast gesture arrived after its 0.5s authored clip: raw{raw} ack{acknowledged}");
}


#[test]
#[ignore = "requires the 104319 Ashe graphs and Practice Range"]
fn prepared_ashe_repeated_casts_refresh_owner_animation_after_loss_and_late_ack() {
    use crate::script_wire::Value;
    let case:Json=serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/repeated-ultimate-cast-presentation-v1.json"
    )).unwrap();
    let casts:Vec<u32>=case["input"]["casts"].as_array().unwrap().iter()
        .map(|v|v.as_u64().unwrap() as u32).collect();
    let assets=SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
    let hero=scene.heroes().find_hero("Ashe").unwrap().guid;
    let card=PlayerCard::default();
    let viewer=PlayerAppearance{entity:OWNER,team:0,slot:0,card:&card};
    let (mut peers,bodies,mut tick)=select_practice_peers(&mut scene,&[PlayerAppearance{entity:OWNER,team:0,slot:0,card:&card}],[hero]);
    let mut native=vec![None;casts.len()];
    let mut acknowledged=vec![None;casts.len()];
    let mut delayed=None;
    let mut samples=Vec::new();
    for frame in 0..=case["input"]["end_frame"].as_u64().unwrap() as u32 {
        tick+=1;
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        if casts.iter().any(|cast|frame+15==*cast) {
            scene.simulation_mut().player_body_mut(bodies[0]).unwrap().runtime.as_mut().unwrap()
                .set_ult_charge_percent(100.).unwrap();
        }
        let (world,egress)=&mut peers[0];
        world.queue_commands(tick,&[Command{frame:tick,yaw:-16384,
            buttons:if casts.contains(&frame){32}else{0},..Default::default()}]);
        world.advance_input(&mut scene,&viewer,RETAIL_QUANTA,16).unwrap();
        assert!(world.owner_script_fault.is_none());
        let (room,queries)=scene.bot_simulation();
        room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
        let raw=room.player_body(bodies[0]).unwrap().runtime.as_ref().unwrap().snapshot().unwrap();
        let (&instance,branch)=raw.instances.iter().find(|(_,i)|i.graph==0x1536).unwrap();
        let state=branch.states.get(&3);
        for (ordinal,&cast) in casts.iter().enumerate() {
            if frame==cast {
                let state=state.expect("cast did not instantiate its gesture");
                native[ordinal]=Some((state.activation,state.start_ms,state.active));
            }
            if frame==cast+45 {
                assert!(state.is_none_or(|state|!state.active),"cast{ordinal} left animation active after authored500ms");
            }
        }
        if tick%crate::game_clock::SEND_EVERY==0 {
            world.present(&scene,tick).unwrap();
            let (_,sent)=transmit(world,Some(scene.simulation_mut()),egress,tick,tick-FIRST_TICK);
            let drop=frame>=casts[1] && frame<casts[1]+case["input"]["second_cast_drop_frames"].as_u64().unwrap() as u32;
            let delay=frame>=casts[2] && frame<casts[2]+case["input"]["third_cast_ack_delay_frames"].as_u64().unwrap() as u32;
            if drop {transport_outcome(world,egress,sent.sequence,false);}
            else if delay {delayed.get_or_insert(sent.sequence);}
            else {
                if let Some(sequence)=delayed.take() {transport_outcome(world,egress,sequence,true);}
                transport_outcome(world,egress,sent.sequence,true);
            }
            if let Some((_,base))=world.body_script.as_ref().and_then(|body|body.stream.base()) {
                let payload=base.state_payload(instance,3);
                let counter=payload.and_then(|p|p.get("counter")).and_then(|v|
                    if let Value::Integer(v)=v{Some(*v)}else{None});
                let elapsed=payload.and_then(|p|p.get("time")).and_then(|v|
                    if let Value::Integer(v)=v{Some(*v)}else{None});
                for (ordinal,&cast) in casts.iter().enumerate() {
                    if (cast..cast+40).contains(&frame) {
                        if base.graph_has_active_state(0x1536,3)
                            && counter==Some(case["expected"]["activation_counters"][ordinal].as_i64().unwrap()) {
                            acknowledged[ordinal].get_or_insert((frame,counter,elapsed));
                        }
                        samples.push(json!({"frame":frame,"cast":ordinal,"counter":counter,
                            "elapsed":elapsed,"drop":drop,"delay":delay}));
                    }
                }
            }
        }
    }
    let report=json!({"native":native,"acknowledged":acknowledged,"samples":samples});
    let root=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    std::fs::write(root.parent().unwrap().join("ashe-repeat-casts.json"),
        serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    eprintln!("Ashe repeat native{native:?} ack{acknowledged:?}");
    for (ordinal,&cast) in casts.iter().enumerate() {
        let (activation,start,active)=native[ordinal].expect("missing cast sample");
        assert!(active,"cast{ordinal} did not animate");
        assert_eq!(u64::from(activation),case["expected"]["activation_counters"][ordinal].as_u64().unwrap());
        if ordinal>0 {assert!(start>native[ordinal-1].unwrap().1);}
        let (ack,_,elapsed)=acknowledged[ordinal].expect("fresh activation was not acknowledged");
        assert!(ack<=cast+case["expected"]["max_ack_delay_frames"].as_u64().unwrap() as u32);
        assert!(elapsed.is_some_and(|v|v>=0 && v<case["expected"]["clip_milliseconds"].as_i64().unwrap()),
            "cast{ordinal} reused an old animation seek {elapsed:?}");
    }
}

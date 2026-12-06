use super::*;

#[test]
#[ignore = "requires the prepared 104319 Practice Range and Zenyatta's ultimate graph"]
fn prepared_transcendence_heals_allies_in_range_and_protects_only_the_caster() {
    use crate::{game_clock::TICK_PERIOD, game_combat::RoomScriptRequests};
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/transcendence-aura-v1.json"
    )).unwrap();
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let zen = scene.heroes().find_hero("Zenyatta").unwrap().guid;
    let tank = scene.heroes().find_hero("Roadhog").unwrap().guid;
    let card = PlayerCard::default();
    let viewers = std::array::from_fn::<_,4,_>(|i| PlayerAppearance {
        entity: crate::game_service::player_entity(i), team: u8::from(i == 3), slot: i as i8, card: &card,
    });
    let (mut peers, ids, mut tick) = select_practice_peers(&mut scene, &viewers, [zen,tank,tank,tank]);
    let bot = scene.simulation().bodies().unwrap().find(|b| b.spawn.team == 1 && b.spawn.route.is_empty()).unwrap();
    let origin = bot.position;
    let (yaw, ahead) = grounded_practice_lane(&mut scene, origin);
    let radius = case["radius"].as_f64().unwrap();
    let probe = case["damage_probe"].as_f64().unwrap();
    let set_pos = |scene: &mut PreparedScene, i: usize, along: f64, side: f64| {
        let mover = scene.player_spawn_mover_at(scene.simulation().player_body(ids[i]).unwrap().body_template,
            viewers[i].team, [origin[0] + ahead[0]*along + ahead[2]*side, origin[1], origin[2]+ahead[2]*along-ahead[0]*side], i32::from(yaw)).unwrap();
        scene.simulation_mut().player_body_mut(ids[i]).unwrap().mover = mover;
    };
    for (i,d,s) in [(0,0.,0.),(1,4.,0.),(2,radius+12.,0.),(3,3.,2.)] {set_pos(&mut scene,i,d,s);}
    let hp = |scene:&PreparedScene,i:usize| scene.simulation().player_body(ids[i]).unwrap().vitals().unwrap().total();
    let mut samples = Vec::new();
    let mut probe_loss = Vec::new();
    let mut min_charge = 100_f64;
    let mut window = Vec::new();
    let mut final_diagnostics = None;
    for frame in 0..=562_u32 {
        tick+=1;
        if frame==175 {set_pos(&mut scene, 1, radius+12., 2.); set_pos(&mut scene,2,5.,0.);}
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        if frame == 55 {
            scene.simulation_mut().player_body_mut(ids[0]).unwrap().runtime.as_mut().unwrap().set_ult_charge_percent(100.).unwrap();
            for i in 1..4 {
                let wound = hp(&scene,i)-70.;
                scene.simulation_mut().damage_player_body_by_wire(ids[i],wound,crate::vitals::Death{frame:tick,time:(tick*TICK_PERIOD).as_secs_f64(),killer:0},None).unwrap();
            }
        }
        if frame == 130 || frame == 540 {
            let snapshot = scene.simulation().spatial_frame().unwrap();
            let before = [hp(&scene,0),hp(&scene,1)];
            let mut damage=RoomScriptRequests::default();
            for target in &ids[..2] {assert!(damage.queue_health(&snapshot,target.entity,-probe));}
            scene.simulation_mut().settle_test_script_requests(ids[3].entity,damage.take(),tick).unwrap();
            probe_loss.push([before[0]-hp(&scene,0),before[1]-hp(&scene,1)]);
        }
        for (i,(world,_)) in peers.iter_mut().enumerate() {
            world.queue_commands(tick,&[Command{frame:tick,yaw,buttons:if i==0 && frame==85 {32}else{0},..Default::default()}]);
            world.advance_input(&mut scene,&viewers[i],RETAIL_QUANTA,16).unwrap();
            assert!(world.owner_script_fault.is_none(),"{frame}, peer {i}: {:?}",world.owner_script_fault.as_ref().map(|f| &f.error));
        }
        let (room,queries)=scene.bot_simulation();
        room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
        let runtime=room.player_body(ids[0]).unwrap().runtime.as_ref().unwrap();
        if frame>=85 {min_charge=min_charge.min(runtime.ult_charge_percent());}
        let snap=runtime.snapshot().unwrap();
        let zen_g=snap.instances.values().find(|i| i.graph==0x017b).unwrap();
        if zen_g.states.get(&3).is_some_and(|s| s.active){window.push(frame);}
        if frame==130 {
            final_diagnostics=Some((snap.diagnostics.iter().filter(|d|d.site.graph==0x017b).map(|d|format!("{:?}",d)).collect::<Vec<_>>(),
                zen_g.variables.clone(),zen_g.states.iter().filter(|(_,v)|v.active).map(|(k,_)|*k).collect::<Vec<_>>()));
        }
        if matches!(frame,80|99|120|165|220|325|505|562){samples.push([hp(&scene,1),hp(&scene,2),hp(&scene,3)]);}
        for (world,egress) in &mut peers {
            world.present(&scene,tick).unwrap();
            let (_,sent)=transmit(world,Some(scene.simulation_mut()),egress,tick,tick-FIRST_TICK);
            transport_outcome(world,egress,sent.sequence,true);
        }
    }
    eprintln!("Transcendence charge {min_charge}, active {:?}..{:?}, allies/far/enemy {samples:?}, damage during/after {probe_loss:?}, script at +45 {final_diagnostics:?}",window.first(),window.last());
    assert!(min_charge<1.);
    let seconds=case["seconds"].as_u64().unwrap();
    assert!((window.len() as i64-(seconds*1000/TICK_PERIOD.as_millis() as u64) as i64).abs()<=2);
    assert_eq!(samples[0],[70.;3]);
    let rate=case["healing_per_second"].as_f64().unwrap();
    let expected=rate*21.*TICK_PERIOD.as_secs_f64();
    assert!((samples[2][0]-samples[1][0]-expected).abs()<8.);
    assert!(samples[3][0]>samples[2][0]); 
    assert_eq!(samples[3][1],70.);
    assert!(samples[4][1]>samples[3][1]+100.);
    assert!((samples[5][0]-samples[4][0]).abs()<1.);
    assert_eq!(samples[5][1],600.);
    assert!(samples.iter().all(|s|s[2]==70.));
    assert_eq!(probe_loss,vec![[0.,probe],[probe,probe]]);
}
use crate::{game_clock::TICK_PERIOD, vitals::Death};

#[test]
#[ignore = "requires the prepared 104319 hero and Practice Range assets"]
fn prepared_zenyatta_death_resolves_tagged_allies_without_emp() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/hero-death-ally-selection-v1.json"
    ))
    .unwrap();
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let roster = case["players"].as_array().unwrap();
    let heroes = std::array::from_fn::<_, 4, _>(|i| {
        scene.heroes().find_hero(roster[i]["hero"].as_str().unwrap()).unwrap().guid
    });
    let card = PlayerCard::default();
    let viewers = std::array::from_fn(|i| PlayerAppearance {
        entity: crate::game_service::player_entity(i),
        team: roster[i]["team"].as_u64().unwrap() as u8,
        slot: roster[i]["slot"].as_i64().unwrap() as i8,
        card: &card,
    });
    let (_peers, bodies, mut tick) = select_practice_peers(&mut scene, &viewers, heroes);
    for death in case["ordinary_deaths"].as_array().unwrap() {
        tick += 1;
        let index = death["player"].as_u64().unwrap() as usize;
        let room = scene.simulation_mut();
        room.prepare_spatial_frame(tick).unwrap();
        let (_, outcome, _) = room.damage_player_body_by_wire(bodies[index], f64::MAX, Death {
            time: (tick * TICK_PERIOD).as_secs_f64(), frame: tick, killer: 0,
        }, None).unwrap();
        assert!(outcome.killed);
        let Some(expected) = death["expected_allies"].as_array() else { continue };
        let runtime = room.player_body(bodies[index]).unwrap().runtime.as_ref()
            .expect("the authoritative death must keep the receiver's script alive");
        let snapshot = runtime.snapshot().unwrap();
        assert!(snapshot.initialization_complete(), "{:?}", snapshot.diagnostics);
        let graph = snapshot.instances.values().find(|instance| instance.graph == 0x018d).unwrap();
        for (variable, player) in [38, 2_318].into_iter().zip(expected) {
            let entity = player.as_u64().map_or(0, |i| bodies[i as usize].entity);
            assert_eq!(graph.variables.get(&variable), Some(&ScriptValue::Entity(entity)),
                "player {index}, query assigned to {variable}");
        }
    }
}

#[test]
#[ignore = "requires prepared build 104319 Zenyatta and Practice Range"]
fn prepared_zenyatta_orbs_keep_target_and_presentation_states() {
    use std::{collections::BTreeSet, path::PathBuf};
    use crate::{game_combat::ShotContext, game_service::tests::harness::world_records,
        jam_codec::Schemas, game_link::Packet, script_snapshot_wire::View};
    let path = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let schemas = Schemas::load(path.join("data/game_schemas_174.json")).unwrap();
    let assets = SceneAssets::load(&path).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let zen = scene.heroes().find_hero("Zenyatta").unwrap().guid;
    let soldier = crate::game_heroes::SOLDIER;
    let card = PlayerCard::default();
    let viewers = std::array::from_fn::<_, 3, _>(|i| PlayerAppearance {
        entity: crate::game_service::player_entity(i), team: u8::from(i == 2),
        slot: i as i8, card: &card,
    });
    let (mut peers, ids, mut tick) = select_practice_peers(&mut scene, &viewers, [zen, soldier, soldier]);
    let origin = scene.simulation().bodies().unwrap()
        .find(|b| b.spawn.team == 1 && b.spawn.route.is_empty()).unwrap().position;
    let (yaw, ahead) = grounded_practice_lane(&mut scene, origin);
    for (i, distance, side) in [(0, 0., 0.), (1, 5., 0.), (2, 6., 3.)] {
        let template = scene.simulation().player_body(ids[i]).unwrap().body_template;
        let point = [origin[0]+ahead[0]*distance+ahead[2]*side, origin[1],
            origin[2]+ahead[2]*distance-ahead[0]*side];
        let mover = scene.player_spawn_mover_at(template, viewers[i].team, point, i32::from(yaw)).unwrap();
        scene.simulation_mut().player_body_mut(ids[i]).unwrap().mover = mover;
    }
    scene.simulation_mut().damage_player_body_by_wire(ids[1], 100., Death {
        frame:tick, time:(tick*TICK_PERIOD).as_secs_f64(),killer:0 },None).unwrap();
    let mut selected = [false; 2];
    let mut gesture = [false; 2];
    let mut travel = [false; 2];
    let mut gesture_wire = [[false; 2]; 2];
    let mut travel_wire = [[false; 2]; 2];
    let mut charged_float_wire = [false; 2];
    let mut charged_launches = 0;
    let mut primary_launches = 0;
    let mut confirms: [BTreeSet<u32>; 3] = std::array::from_fn(|_| BTreeSet::new());
    let mut launched: [BTreeSet<u32>; 3] = std::array::from_fn(|_| BTreeSet::new());
    let mut remote_creates = [0; 3];
    let mut early_healing = 100.;
    let mut before_harmony = 100.;
    let mut lost_owner_orb_create = false;
    for frame in 0..=550u32 {
        tick += 1;
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        let target = if frame < 150 {ids[1]} else {ids[2]};
        let owner = scene.simulation().player_body(ids[0]).unwrap();
        let eye = crate::game_combat::script_eye_position(zen,&owner.mover).unwrap();
        let victim = scene.simulation().player_body(target).unwrap().mover.pose().position;
        let aim = crate::facing::angles([victim[0]-eye[0],victim[1]+1.2-eye[1],victim[2]-eye[2]]).unwrap();
        for (i,(world,_)) in peers.iter_mut().enumerate() {
            let buttons = if i == 0 {
                match frame {85=>8,175=>16,260=>FIRE,300..=429=>SECONDARY,_=>0}
            } else {0};
            world.queue_commands(tick,&[Command {frame:tick,yaw:aim[0],pitch:aim[1],
                buttons,..Default::default()}]);
            world.advance_input(&mut scene,&viewers[i],RETAIL_QUANTA,16).unwrap();
            assert!(world.owner_script_fault.is_none(),"{frame} peer{i} {:?}",
                world.owner_script_fault.as_ref().map(|f|&f.error));
        }
        for (i,(world,_)) in peers.iter_mut().enumerate() {
            if let Some((owner, shots)) = world.take_projectile_launches(scene.simulation_mut()) {
                for shot in &shots {
                    if std::env::var_os("ORPHEUS_ZEN_TRACE").is_some() && shot.flight.definition().map(|d|d as u32)==Some(0x261) {
                        if let Some(presentation)=&shot.presentation {
                            let runtime=scene.simulation().player_body(owner).unwrap().runtime.as_ref().unwrap();
                            let view=runtime.encoder().project(runtime.snapshot().unwrap(),View::Owner).unwrap();
                            eprintln!("ZEN charged source frame{frame} ownerhas{} frozen{:?}",
                                view.has_volley(&presentation.volley),presentation.volley);
                        }
                    }
                    match shot.flight.definition().map(|d|d as u32) {
                        Some(0x236)=>primary_launches+=1,
                        Some(0x261)=>charged_launches+=1,
                        _=>{}
                    }
                }
                let (room,queries)=scene.bot_simulation();
                let (outcomes,hits)=room.advance_projectiles(&queries,i as u32+1,owner,shots,
                    ShotContext {team:viewers[i].team,quanta:RETAIL_QUANTA,tick,now:tick*TICK_PERIOD},
                    |entity|world.actor_contact_ready(entity)).unwrap();
                room.deliver_coalesced_hits(viewers[i].entity,&hits);
                world.finish_projectiles(owner,tick,outcomes).unwrap();
            }
        }
        let (room,queries)=scene.bot_simulation();
        room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
        if frame == 84 {before_harmony=room.player_body(ids[1]).unwrap().vitals().unwrap().total();}
        if frame == 145 {early_healing=room.player_body(ids[1]).unwrap().vitals().unwrap().total();}
        let runtime=room.player_body(ids[0]).unwrap().runtime.as_ref().unwrap();
        let snapshot=runtime.snapshot().unwrap();
        assert!(snapshot.initialization_complete(),"{:?}",snapshot.diagnostics);
        for (slot,graph,anim,cosmetic,target) in [(0,0x2f3,10,5,ids[1]),(1,0x176,11,3,ids[2])] {
            let (&id,instance)=snapshot.instances.iter().find(|(_,instance)|instance.graph==graph).unwrap();
            let active=|raw|instance.states.get(&raw).is_some_and(|state|state.active);
            selected[slot] |= instance.variables.get(&1606)==Some(&ScriptValue::Entity(target.entity));
            gesture[slot] |= active(anim);
            travel[slot] |= active(cosmetic);
            for (view_slot,view) in [View::Owner,View::Observer].into_iter().enumerate() {
                let projected=runtime.encoder().project(snapshot,view).unwrap();
                gesture_wire[slot][view_slot] |= projected.graph_has_active_state(graph,anim);
                travel_wire[slot][view_slot] |= projected.graph_has_active_state(graph,cosmetic);
                if (300..430).contains(&frame) {
                    charged_float_wire[view_slot] |= (77..=84).any(|raw|
                        projected.graph_has_active_state(0x164,raw));
                }
            }
            if std::env::var_os("ORPHEUS_ZEN_TRACE").is_some() && active(cosmetic) {
                eprintln!("ZEN travel frame{frame} graph{graph:04x} inst{id} {:?}",instance.variables.get(&1612));
            }
        }
        let reports=room.take_projectile_reports();
        for (world,_) in &mut peers {world.observe_projectiles(&reports);}
        if tick % crate::game_clock::SEND_EVERY != 0 {continue;}
        for (i,(world,egress)) in peers.iter_mut().enumerate() {
            world.present(&scene,tick).unwrap();
            world.present_scene_scripts(&scene,tick).unwrap();
            let (payload,sent)=transmit(world,Some(scene.simulation_mut()),egress,tick,tick-FIRST_TICK);
            let mut lose = false;
            for record in world_records(&schemas,&Packet {payload,..Default::default()}) {
                if i == 0 && !lost_owner_orb_create && record.definition == Some(0x261)
                    && (0xa00c_0000..0xa010_0000).contains(&record.entity) {
                    lose = true;
                    lost_owner_orb_create = true;
                }
                if matches!(record.definition,Some(0x236|0x261)) {
                    if confirms[i].insert(record.entity) && (0xa00c_0000..0xa010_0000).contains(&record.entity) {
                        remote_creates[i]+=1;
                    }
                }
                if record.entity==ids[0].entity {launched[i].extend(record.launched_projectiles);}
            }
            transport_outcome(world,egress,sent.sequence,!lose);
        }
    }
    let healed=scene.simulation().player_body(ids[1]).unwrap().vitals().unwrap().total();
    eprintln!("ZEN selected{selected:?} gestures{gesture:?} travel{travel:?} wire{gesture_wire:?}/{travel_wire:?} floating{charged_float_wire:?} primary{primary_launches} charged{charged_launches} remote{remote_creates:?} creates{confirms:?} launches{launched:?} allyhealth{healed}");
    assert!(lost_owner_orb_create,"the owner orb-create retry control was not exercised");
    assert_eq!(selected,[true;2]);
    assert_eq!(gesture,[true;2]);
    assert_eq!(travel,[true;2],"both authored flying cosmetics must activate");
    assert_eq!(gesture_wire,[[true;2];2]);
    assert_eq!(travel_wire,[[true;2];2]);
    assert_eq!(charged_float_wire,[true;2]);
    assert_eq!((primary_launches,charged_launches),(1,5));
    assert_eq!(remote_creates,[5,6,6],"owner needs its five server-controlled charged orbs; primary keeps its lease");
    // The predicted primary can retain several valid frame aliases after a
    // lost owner report. Its server-controlled burst still has exactly five.
    assert!(confirms[0].len()>=6);
    assert_eq!(confirms[1].len(),6);
    assert_eq!(confirms[2].len(),6);
    assert_eq!(launched.iter().map(BTreeSet::len).collect::<Vec<_>>(),[5,6,6]);
    assert_eq!(before_harmony,100., "the idle control before Harmony must remain wounded");
    assert!(early_healing>before_harmony+10. && early_healing<200.,
        "Harmony must heal its wounded ally soon after the cast: {early_healing}");
    assert!(healed>=199.9,"Harmony did not heal its ally: {healed}");
}

// Resolve the authored client gates from acknowledged inputs. This does not
// execute the native HUD, target geometry, stealth, or rendering code.
struct ZenMarkerClientInputs<'a> {
    snapshot: &'a crate::script_snapshot_wire::ProjectedSnapshot,
    instance: u16,
    local_body: u32,
    candidate: u32,
    foreign: &'a std::collections::BTreeMap<u32, crate::script_wire::Variables>,
}

impl crate::script_expr::Context for ZenMarkerClientInputs<'_> {
    fn strict(&self) -> bool { true }

    fn owner(&mut self) -> ScriptValue { ScriptValue::Entity(self.snapshot.entity) }

    fn variable(&mut self, variable: Variable) -> ScriptValue {
        let values = match variable.scope {
            Scope::Entity => self.snapshot.entity_variables(),
            Scope::Instance => self.snapshot.instance_variables(self.instance).unwrap(),
        };
        values.get(&variable.id).cloned().unwrap_or(ScriptValue::Null)
    }

    fn parameter(&mut self, id: u32) -> ScriptValue {
        if id == 8 { ScriptValue::Entity(self.candidate) } else { ScriptValue::Null }
    }

    fn entity_member(&mut self, entity: u32, id: u32) -> Option<ScriptValue> {
        let values = if entity == self.snapshot.entity {
            self.snapshot.entity_variables()
        } else { self.foreign.get(&entity)? };
        Some(values.get(&id).cloned().unwrap_or(ScriptValue::Null))
    }

    fn native(&mut self, config: &Json) -> Option<ScriptValue> {
        (config["$"] == "STU_1FF67CA6").then_some(ScriptValue::Entity(self.local_body))
    }

    fn would_stack_to_top(&mut self, variable: Variable,
        priority: crate::script_expr::StackPriority) -> Option<bool> {
        let variables = match variable.scope {
            Scope::Entity => &self.snapshot.variables,
            Scope::Instance => &self.snapshot.instances[&self.instance].variables,
        };
        Some(variables.bindings.get(&variable.id).is_none_or(|links| links.iter().all(|link|
            link.priority < priority.level
                || link.priority == priority.level && priority.above_equals)))
    }
}

// Retarget while each orb remains attached; the owner UI must retain its
// client-driven candidate selection throughout authoritative cast updates.
#[test]
#[ignore = "requires prepared build 104319 Zenyatta and Practice Range"]
fn prepared_zenyatta_can_retarget_attached_orbs() {
    use crate::{script_snapshot_wire::View, game_combat::ShotContext,
        game_service::tests::harness::world_records, jam_codec::Schemas, game_link::Packet};
    let path=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let schemas=Schemas::load(path.join("data/game_schemas_174.json")).unwrap();
    let marker_contract: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/zenyatta-marker-input-delivery-v1.json")).unwrap();
    let assets=SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
    let zen=scene.heroes().find_hero("Zenyatta").unwrap().guid;
    let soldier=crate::game_heroes::SOLDIER;
    let card=PlayerCard::default();
    let viewers=std::array::from_fn::<_,5,_>(|i|PlayerAppearance {
        entity:crate::game_service::player_entity(i),team:u8::from(i>=3),slot:i as i8,card:&card,
    });
    let (mut peers,ids,mut tick)=select_practice_peers(&mut scene,&viewers,[zen,soldier,soldier,soldier,soldier]);
    let origin=scene.simulation().bodies().unwrap().find(|b|b.spawn.team==1&&b.spawn.route.is_empty()).unwrap().position;
    let (yaw,ahead)=grounded_practice_lane(&mut scene,origin);
    for (i,distance,side) in [(0,0.,0.),(1,5.,-3.),(2,5.,3.),(3,8.,-3.),(4,8.,3.)] {
        let template=scene.simulation().player_body(ids[i]).unwrap().body_template;
        let point=[origin[0]+ahead[0]*distance+ahead[2]*side,origin[1],origin[2]+ahead[2]*distance-ahead[0]*side];
        let mover=scene.player_spawn_mover_at(template,viewers[i].team,point,i32::from(yaw)).unwrap();
        scene.simulation_mut().player_body_mut(ids[i]).unwrap().mover=mover;
    }
    for i in [1,2] {scene.simulation_mut().damage_player_body_by_wire(ids[i],100.,Death {
        frame:tick,time:(tick*TICK_PERIOD).as_secs_f64(),killer:0},None).unwrap();}
    let mut selected=[false;6];
    let mut shots_before_retarget=0;
    let mut owner_native_shots=std::collections::BTreeSet::new();
    let mut lost_owner_create=false;
    let mut sampled=Vec::new();
    let mut transferred_healing=Vec::new();
    let mut foreign_received=std::collections::BTreeMap::<u32,crate::script_wire::Variables>::new();
    let mut wire_possessions=Vec::new();
    let mut owner_frames=Vec::new();
    let mut marker_inputs=Vec::new();
    for frame in 0..=750u32 {
        tick+=1;
        scene.simulation_mut().prepare_movement_frame(tick).unwrap();
        scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
        let target=match frame {0..=139=>1,140..=219=>2,220..=299=>3,300..=559=>4,560..=639=>1,_=>3};
        let owner=scene.simulation().player_body(ids[0]).unwrap();
        let eye=crate::game_combat::script_eye_position(zen,&owner.mover).unwrap();
        let victim=scene.simulation().player_body(ids[target]).unwrap().mover.pose().position;
        let aim=crate::facing::angles([victim[0]-eye[0],victim[1]+1.2-eye[1],victim[2]-eye[2]]).unwrap();
        for (i,(world,_)) in peers.iter_mut().enumerate() {
            let buttons=if i==0 {match frame {85|175|590=>8,255|335|670=>16,430..=559=>SECONDARY,_=>0}} else {0};
            world.queue_commands(tick,&[Command {frame:tick,yaw:aim[0],pitch:aim[1],buttons,..Default::default()}]);
            world.advance_input(&mut scene,&viewers[i],RETAIL_QUANTA,16).unwrap();
            assert!(world.owner_script_fault.is_none(),"frame{frame} peer{i}: {:?}",world.owner_script_fault.as_ref().map(|f|&f.error));
        }
        for (i,(world,_)) in peers.iter_mut().enumerate() {
            if let Some((owner,shots))=world.take_projectile_launches(scene.simulation_mut()) {
                shots_before_retarget+=shots.len();
                let (room,queries)=scene.bot_simulation();
                let (outcomes,hits)=room.advance_projectiles(&queries,i as u32+1,owner,shots,
                    ShotContext {team:viewers[i].team,quanta:RETAIL_QUANTA,tick,now:tick*TICK_PERIOD},
                    |entity|world.actor_contact_ready(entity)).unwrap();
                room.deliver_coalesced_hits(viewers[i].entity,&hits);
                world.finish_projectiles(owner,tick,outcomes).unwrap();
            }
        }
        let (room,queries)=scene.bot_simulation();
        room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
        if matches!(frame,220|300) {
            transferred_healing.push([1,2].map(|i|room.player_body(ids[i]).unwrap().vitals().unwrap().total()));
        }
        let runtime=room.player_body(ids[0]).unwrap().runtime.as_ref().unwrap();
        let snapshot=runtime.snapshot().unwrap();
        let projected=runtime.encoder().project(snapshot,View::Owner).unwrap();
        if marker_contract["settled_sample_frames"].as_array().unwrap().contains(&json!(frame)) {
            let world=&peers[0].0;
            assert_eq!(world.bound,Some(ids[0]),"frame{frame}: owner lost its body");
            assert!(world.temporary_control.is_none(),"orbs must not transfer possession");
            let acknowledged=world.acknowledged_owner_script().unwrap();
            let mut filters=Vec::new();
            for (graph,gate,ready,hover) in [(0x2f3,79,23,1),(0x176,80,7,0)] {
                let (&id,_)=acknowledged.instances.iter().find(|(_,instance)|instance.graph==graph).unwrap();
                let authored=assets.graphs().graph(graph).unwrap();
                let mut client=ZenMarkerClientInputs {snapshot:acknowledged,instance:id,
                    local_body:ids[0].entity,candidate:ids[1].entity,foreign:&foreign_received};
                for position in [gate,ready] {
                    let condition=&authored.node(position).unwrap().fields["m_condition"];
                    let value=crate::script_expr::evaluate(condition,&mut client).unwrap();
                    if !truthy(&value) {
                        eprintln!("ZEN_GATE {}",json!({"frame":frame,"graph":graph,"gate":position,
                            "value":format!("{value:?}"),"local_body":ids[0].entity,
                            "owner33":format!("{:?}",acknowledged.variables.values.get(&33)),
                            "owner33_bindings":format!("{:?}",acknowledged.variables.bindings.get(&33)),
                            "owner842":format!("{:?}",acknowledged.variables.values.get(&842)),
                            "instance61":format!("{:?}",acknowledged.instances[&id].variables.values.get(&61)),
                            "instance9570":format!("{:?}",acknowledged.instances[&id].variables.values.get(&9570))}));
                    }
                    assert!(truthy(&value),"frame{frame} graph{graph:04x} gate{position}: {value:?}");
                }
                assert!(acknowledged.graph_has_active_state(graph,if graph==0x2f3 {48}else{51}));
                for raw in if graph==0x2f3 {[0,8,17,38,45]}else{[0,5,19,38,46]} {
                    assert!(!acknowledged.instance_states(id).unwrap().contains(&raw),
                        "client-only marker state {graph:04x}:{raw} entered an owner correction");
                }
                let condition=&authored.node(hover).unwrap().fields["m_filter"]["m_condition"];
                let variables: &[u32]=if graph==0x2f3 {&[4437,11264]}else{&[4152,11264,7982]};
                for target in &ids[1..] {
                    assert!(foreign_received.contains_key(&target.entity),
                        "frame{frame}: target{:08x} baseline was not serialized; received {:?}",
                        target.entity,foreign_received.keys().copied().collect::<Vec<_>>());
                    for &variable in variables {
                        let authoritative=room.spatial_frame().unwrap().actor_variable(target.entity,variable).unwrap();
                        let received=foreign_received[&target.entity].get(&variable).cloned().unwrap_or(ScriptValue::Null);
                        assert_eq!(truthy(&received),truthy(&authoritative),
                            "frame{frame}: target{:08x} filter{variable}: received{received:?}, room{authoritative:?}",target.entity);
                    }
                    client.candidate=target.entity;
                    filters.push((graph,target.entity,truthy(&crate::script_expr::evaluate(condition,&mut client).unwrap())));
                }
            }
            marker_inputs.push((frame,filters));
        }
        for (slot,graph,target,start,end) in [(0,0x2f3,1,85,140),(1,0x2f3,2,175,220),
            (2,0x176,3,255,300),(3,0x176,4,335,420),
            (4,0x2f3,1,590,640),(5,0x176,3,670,750)] {
            if !(start..end).contains(&frame) {continue;}
            let (&id,instance)=snapshot.instances.iter().find(|(_,inst)|inst.graph==graph).unwrap();
            selected[slot]|=instance.variables.get(&1606)==Some(&ScriptValue::Entity(ids[target].entity));
            if matches!(frame,120|200|280|380|620|710) {
                let owner=&projected.instances[&id];
                assert_eq!(owner.variables.values.get(&9570),Some(&ScriptValue::Bool(true)),
                    "frame{frame}: target marker availability was disabled");
                assert!(projected.graph_has_active_state(graph,if graph==0x2f3 {48} else {51}),
                    "frame{frame}: client marker controller must survive the cast");
                for variable in [1691,2172] {
                    assert!(!owner.variables.values.contains_key(&variable)
                        &&!owner.variables.bindings.contains_key(&variable),
                        "the client owns marker/candidate variable {variable}");
                }
                let mut pinned=projected.clone();
                peers[0].0.observed_projectiles.retain_volleys(&mut pinned);
                for variable in [33,1593] {
                    assert_eq!(pinned.variables.bindings.get(&variable),projected.variables.bindings.get(&variable),
                        "frame{frame}: an acknowledged projectile must release casting input {variable}; {:?}",
                        peers[0].0.observed_projectiles.pending_diagnostics(
                            peers[0].0.body_script.as_ref().unwrap().stream.base().unwrap().1));
                    assert_eq!(pinned.variables.values.get(&variable),projected.variables.values.get(&variable),
                        "frame{frame}: an acknowledged projectile must release casting value {variable}");
                }
                sampled.push((frame,graph,instance.variables.clone(),instance.states.iter()
                    .filter(|(_,state)|state.active).map(|(raw,_)|*raw).collect::<Vec<_>>(),
                    projected.instances[&id].variables.clone(),
                    projected.variables.values.get(&33).cloned(),
                    projected.variables.bindings.get(&33).cloned(),
                    projected.graph_has_active_state(graph, if graph==0x2f3 {48} else {51})));
            }
        }
        let reports=scene.simulation_mut().take_projectile_reports();
        for (world,_) in &mut peers {world.observe_projectiles(&reports);}
        if tick%crate::game_clock::SEND_EVERY==0 {
            for (index,(world,egress)) in peers.iter_mut().enumerate() {
                world.present(&scene,tick).unwrap();
                // The room publishes foreign player identities before their
                // observer scripts, as game_service::state does for Created events.
                for (id,update) in scene.simulation().observer_player_creates(viewers[index].entity) {
                    world.create_remote_player(id,update);
                }
                // This production stage advances native projectile delivery.
                world.present_scene_scripts(&scene,tick).unwrap();
                world.present_bot_controllers(&scene).unwrap();
                let (payload,sent)=transmit(world,Some(scene.simulation_mut()),egress,tick,tick-FIRST_TICK);
                let mut lose=false;
                let mut foreign_updates=Vec::new();
                for record in world_records(&schemas,&Packet{payload,..Default::default()}) {
                    if index==0 {
                        if record.entity==viewers[0].entity {
                            if let Some(body)=record.possessed_body {
                                wire_possessions.push((frame,body));
                                assert_eq!(body,ids[0].entity,"native controller possession changed after an orb");
                            }
                        }
                        if let Some(chunk)=record.script.as_ref().filter(|chunk|chunk.first>0) {
                            let mut bits=chunk.bits();
                            let kind=bits.bits(3).unwrap() as u8;
                            if matches!(kind,2|6) {
                                assert_eq!(record.entity,ids[0].entity,"a projectile received the owner's H1 stream");
                                owner_frames.push((frame,kind,bits.w_var().unwrap()));
                            }
                        }
                        if ids[1..].iter().any(|id|id.entity==record.entity) {
                            if let Some(chunk)=record.script.as_ref() {
                                let values=crate::script_snapshot_wire::entity_test_reader::remote_entity_variables(
                                    chunk.bits(),chunk.first==0);
                                foreign_updates.push((record.entity,chunk.first==0,values));
                            }
                        }
                        if !lost_owner_create && record.definition==Some(0x261)
                            && (0xa00c_0000..0xa010_0000).contains(&record.entity) {
                            lose=true;
                            lost_owner_create=true;
                        }
                        if record.entity==ids[0].entity {
                            owner_native_shots.extend(record.launched_projectiles);
                        }
                    }
                }
                if !lose {
                    for (entity,baseline,values) in foreign_updates {
                        let received=foreign_received.entry(entity).or_default();
                        if baseline {received.clear();}
                        received.extend(values);
                    }
                }
                transport_outcome(world,egress,sent.sequence,!lose);
            }
        }
    }
    eprintln!("ZEN marker acknowledged inputs{marker_inputs:?}; wire possessions{wire_possessions:?}; H1 frames{} after burst{}",
        owner_frames.len(),owner_frames.iter().filter(|(frame,_,_)|*frame>560).count());
    assert_eq!(marker_inputs.len(),marker_contract["settled_sample_frames"].as_array().unwrap().len());
    assert!(owner_frames.iter().any(|(frame,kind,_)|*frame>560&&*kind==6),
        "continuing H1 corrections must reach Zenyatta after the charged volley");
    eprintln!("ZEN retarget selected{selected:?} sampled{sampled:?}");
    assert_eq!(transferred_healing.len(),2);
    assert!((transferred_healing[1][0]-transferred_healing[0][0]).abs()<0.1,
        "Harmony must stop healing its old recipient: {transferred_healing:?}");
    assert!(transferred_healing[1][1]>transferred_healing[0][1]+20.,
        "Harmony must heal its replacement recipient: {transferred_healing:?}");
    assert_eq!(shots_before_retarget,5,"retarget control must follow a full charged volley");
    assert!(lost_owner_create,"exercise owner projectile-create retry before retargeting");
    assert_eq!(owner_native_shots.len(),5,"all five owner launches must finish delivery before claiming control release");
    assert_eq!(selected,[true;6],"initial cast and transfer must both select the intended ally/enemy");
}

#[test]
#[ignore="requires the prepared104319 support target selectors and Practice Range"]
fn prepared_support_target_markers_cover_players_and_practice_bot_classes() {
    use crate::{game_clock::TICK_PERIOD,script_wire::Value as V,script_snapshot_wire::View};
    let root=std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let contract:Json=serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/support-target-marker-coverage-v1.json")).unwrap();
    let card=PlayerCard::default();
    let mut report=Vec::new();
    let mut failures=Vec::new();
    for caster in contract["casters"].as_array().unwrap() {
        let name=caster["hero"].as_str().unwrap();
        let hero=assets.heroes().find_hero(name).unwrap().guid;
        let viewers=std::array::from_fn::<_,3,_>(|i|PlayerAppearance {
            entity:crate::game_service::player_entity(i),team:u8::from(i==2),slot:i as i8,card:&card});
        let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
        let spawn=scene.map().spawn_point(0,0).unwrap().0;
        let (mut peers,ids,mut tick)=select_practice_peers(&mut scene,&viewers,
            [hero,crate::game_heroes::SOLDIER,crate::game_heroes::SOLDIER]);
        let origin=scene.simulation().bodies().unwrap()
            .find(|b|b.spawn.team==1&&b.spawn.route.is_empty()).unwrap().position;
        let (yaw,ahead)=grounded_practice_lane(&mut scene,origin);
        let point=|distance:f64,side:f64| [origin[0]+ahead[0]*distance+ahead[2]*side,origin[1],
            origin[2]+ahead[2]*distance-ahead[0]*side];
        let owner_point=point(2.,0.);
        let target_point=point(7.,0.);
        let npcs:Vec<_>=scene.simulation().bodies().unwrap()
            .map(|b|(b.entity,b.spawn.team,b.spawn.body,b.spawn.hero)).collect();
        let mut targets=Vec::new();
        for graph_case in caster["selectors"].as_array().unwrap() {
            let graph=graph_case["graph"].as_u64().unwrap() as u32;
            let team=graph_case["target_team"].as_u64().unwrap() as u8;
            targets.push((graph,ids[if team==0 {1}else{2}].entity,team,0u64,0u64));
            let mut classes=std::collections::BTreeSet::new();
            for &(wire,npc_team,body,npc_hero) in &npcs {
                if npc_team==team&&classes.insert(body) {targets.push((graph,wire,team,body,npc_hero));}
            }
        }
        for (case_index,(graph,target,team,definition,npc_hero)) in targets.into_iter().enumerate() {
            for aimed_at_torso in [true,false] {
                for (index,position) in [(0,owner_point),(1,if target==ids[1].entity {target_point}else{spawn}),
                    (2,if target==ids[2].entity {target_point}else{spawn})] {
                    let template=scene.simulation().player_body(ids[index]).unwrap().body_template;
                    let mover=scene.player_spawn_mover_at(template,viewers[index].team,position,yaw).unwrap();
                    scene.simulation_mut().player_body_mut(ids[index]).unwrap().mover=mover;
                }
                for (index,&(wire,_,_,_)) in npcs.iter().enumerate() {
                    scene.simulation_mut().body_mut(wire).unwrap().position=if wire==target {target_point}
                        else {[origin[0]+1000.+index as f64*4.,origin[1],origin[2]+1000.]};
                }
                if name=="Ana" {
                    scene.simulation_mut().player_body_mut(ids[0]).unwrap().runtime.as_mut().unwrap()
                        .set_ult_charge_percent(100.).unwrap();
                }
                let mut hovered=false;
                let mut direct_candidate=false;
                let mut cast_candidate=false;
                let mut source_available=false;
                let mut last=Json::Null;
                let mut eligible=false;
                let steps=if case_index==0&&aimed_at_torso {120}else{30};
                for phase in 0..steps {
                    tick+=1;
                    scene.simulation_mut().prepare_movement_frame(tick).unwrap();
                    scene.simulation_mut().prepare_spatial_frame(tick).unwrap();
                    let owner=scene.simulation().player_body(ids[0]).unwrap();
                    let eye=crate::game_combat::script_eye_position(hero,&owner.mover).unwrap();
                    let live_target=scene.simulation().player_handle_for_wire(target)
                        .and_then(|id|scene.simulation().player_body(id).map(|p|p.mover.pose().position))
                        .or_else(||scene.simulation().bodies().ok()?.find(|b|b.entity==target).map(|b|b.position))
                        .expect("the selected target remains a room actor");
                    let aim=crate::facing::angles([live_target[0]-eye[0],live_target[1]+1.2-eye[1],
                        live_target[2]-eye[2]]).unwrap();
                    for (i,(world,_)) in peers.iter_mut().enumerate() {
                        world.queue_commands(tick,&[Command {frame:tick,yaw:aim[0],
                            pitch:if aimed_at_torso {aim[1]}else{0},..Default::default()}]);
                        world.advance_input(&mut scene,&viewers[i],RETAIL_QUANTA,16).unwrap();
                        assert!(world.owner_script_fault.is_none(),"{name} marker phase{phase}: {:?}",
                            world.owner_script_fault.as_ref().map(|f|&f.error));
                    }
                    let (room,queries)=scene.bot_simulation();
                    room.finish_tick(&queries,tick,tick*TICK_PERIOD).unwrap();
                    let spatial=room.spatial_frame().unwrap();
                    let runtime=room.player_body(ids[0]).unwrap().runtime.as_ref().unwrap();
                    let snapshot=runtime.snapshot().unwrap();
                    let (&id,instance)=snapshot.instances.iter().find(|(_,instance)|instance.graph==graph).unwrap();
                    let value=|variable| snapshot.resolved_bindings.get(&(id,variable))
                        .or_else(||instance.variables.get(&variable));
                    let includes=|value:Option<&V>|value.is_some_and(|value| match value {
                        V::Entity(wire)=>*wire==target,V::Array(targets)=>targets.contains(&V::Entity(target)),_=>false});
                    hovered|=includes(value(1691));
                    cast_candidate|=includes(value(375));
                    // The hover tracker is explicitly client-only in104319.
                    // Exercise its host geometry directly without inventing a
                    // server-owned1691 value or changing the native projection.
                    let selector=assets.graphs().graph(graph).unwrap().node(match graph {
                        0x2f3=>1,0x176=>0,0xb9e=>8,_=>1}).unwrap();
                    let number=|value:Option<&V>|value.and_then(|value|match value {
                        V::Integer(value)=>Some(*value as f64),V::Float(value)=>Some(*value),_=>None});
                    let read=|variable|value(variable).or_else(||snapshot.variables.get(&variable));
                    let range=selector.fields["m_radius"]["m_value"].as_f64()
                        .or_else(||number(read(1648))).expect("authored targeting range");
                    let aperture_var=match graph {0x2f3=>9596,0x176=>9597,0xb9e=>9602,_=>16597};
                    let aperture=10.*number(read(aperture_var)).expect("authored targeting aperture");
                    let profile=if graph==0x176 {match read(10018) {
                        Some(V::Asset(profile))=>*profile,Some(V::Null)|None=>0,
                        other=>panic!("unavailable Discord sight resource: {other:?}")}}
                        else {0x0690_0000_0000_002c};
                    let sight=crate::script_init::ViewSightProfile {
                        static_mask:assets.graphs().static_ray_category(profile)
                            .unwrap_or_else(||spatial.terrain_category()),
                        block_actor_flags:0,samples:vec![0.5]};
                    let pose=room.player_body(ids[0]).unwrap().mover.pose();
                    let direct=spatial.view_targets(&crate::script_init::ViewTargetQuery {
                        source:ids[0].entity,offset:pose.position,
                        eye_heading:Some(f64::from(pose.yaw)*360./65536.),
                        eye_pitch:Some(f64::from(pose.pitch)*360./65536.),
                        range,aperture,limit:usize::MAX,profile,
                        masks:[0,1,selector.fields["m_filter"]["m_4EA686DB"].as_u64().unwrap()],
                        ranking:&selector.fields["m_84E5DE4E"],
                        sight:(profile!=0).then_some(&sight),
                    });
                    direct_candidate|=direct.as_ref().is_some_and(|targets|targets.contains(&target));
                    let projected=runtime.encoder().project(snapshot,View::Owner).unwrap();
                    source_available|=projected.instances.get(&id).is_some_and(|instance|
                        instance.variables.values.get(&9570)==Some(&V::Bool(true)))
                        ||name=="Ana"&&runtime.ult_charge_percent()>99.;
                    if phase==steps-1 {
                        let excluded_vars:&[u32]=match graph {
                            0x2f3=>&[4437,11264],0x176=>&[4152,11264],0xb9e=>&[8193,11264],_=>&[11264]};
                        let blocked=excluded_vars.iter().any(|&variable|spatial.actor_variable(target,variable)
                            .is_some_and(|value|crate::script_expr::truthy(&value)));
                        let clear=spatial.line_clear(eye,[live_target[0],live_target[1]+1.2,live_target[2]]);
                        let flags=spatial.actor_filter_flags(target);
                        eligible=!blocked&&clear==Some(true)&&flags.is_some_and(|flags|flags&1!=0&&flags&16==0);
                        last=json!({"hero":name,"graph":graph,"case":case_index,"target":target,
                            "target_team":team,"npc_body":definition,"npc_hero":npc_hero,
                            "torso":aimed_at_torso,"pitch":aim[1],"eligible":eligible});
                        last["flags"]=json!(flags);
                        last["capsule"]=json!(format!("{:?}",spatial.measured_actor_pose(target)));
                        last["foreign_vars"]=json!([4437,8193,11264,4152,7982].map(|v|
                            (v,format!("{:?}",spatial.actor_variable(target,v)))));
                        last["line_clear"]=json!(clear);
                        last["direct_candidates"]=json!(direct);
                        last["query_range"]=json!(range);
                        last["query_aperture"]=json!(aperture);
                        last["source_position"]=json!(pose.position);
                        last["source_eye"]=json!(eye);
                        last["source_angles"]=json!([pose.yaw,pose.pitch]);
                        last["hover1691"]=json!(format!("{:?}",value(1691)));
                        last["cast375"]=json!(format!("{:?}",value(375)));
                        last["active"]=json!(instance.states.iter().filter_map(|(raw,state)|state.active.then_some(*raw)).collect::<Vec<_>>());
                        last["diagnostics"]=json!(snapshot.diagnostics.iter().filter(|d|d.site.graph==graph)
                            .map(|d|format!("{d:?}")).collect::<Vec<_>>());
                    }
                    if tick%crate::game_clock::SEND_EVERY==0 {
                        for (index,(world,egress)) in peers.iter_mut().enumerate() {
                            world.present(&scene,tick).unwrap();
                            for (id,update) in scene.simulation().observer_player_creates(viewers[index].entity) {
                                world.create_remote_player(id,update);
                            }
                            world.present_scene_scripts(&scene,tick).unwrap();
                            world.present_bot_controllers(&scene).unwrap();
                            let (_,sent)=transmit(world,Some(scene.simulation_mut()),egress,tick,tick-FIRST_TICK);
                            transport_outcome(world,egress,sent.sequence,true);
                        }
                    }
                }
                last["hovered"]=json!(hovered);
                last["direct_candidate"]=json!(direct_candidate);
                last["cast_candidate"]=json!(cast_candidate);
                last["source_available"]=json!(source_available);
                if eligible&&source_available&&!direct_candidate {failures.push(format!("{name} graph{graph:04x} target{target:08x} body{definition:x} torso{aimed_at_torso}"));}
                eprintln!("MARKER {last}");
                report.push(last);
            }
        }
    }
    std::fs::write(root.parent().unwrap().join("support-target-markers.json"),
        serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    assert!(failures.is_empty(),"eligible target marker coverage failed: {failures:?}");
}

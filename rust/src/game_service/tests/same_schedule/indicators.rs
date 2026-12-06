//! Authored target-filter consumers over every room body received by one peer.
//! Native HUD/rendering acceptance remains separate from this decoded-wire test.
use super::*;
use crate::{script_expr::{Context,Scope,Variable,StackPriority,SceneFilterPolicy,FilterRelation,FilterPredicate,truthy},
    script_wire::{Value as V,Variables},script_snapshot_wire::{ProjectedSnapshot,View},
    game_combat::RoomScriptRequests};
use std::collections::{BTreeMap,BTreeSet};
mod geometry;
pub(super) mod native_wire;
use crate::script_snapshot_wire::entity_test_reader::OwnerEntityInputs;

#[derive(Default)]
struct Inputs {
    target_definitions:BTreeSet<u32>,target_ids:BTreeSet<u32>,
    definitions:BTreeMap<u32,u32>, flags:BTreeMap<u32,u64>,
    positions:BTreeMap<u32,[f64;3]>, foreign:BTreeMap<u32,Variables>,
    retired:BTreeSet<u32>, launches:BTreeSet<u32>,owner_launches:BTreeSet<u32>,
    owner:BTreeMap<u32,OwnerEntityInputs>,local_body:Option<u32>,angles:BTreeMap<u32,[i32;2]>,
    owner_history:BTreeMap<(u32,u32),OwnerEntityInputs>,
    native_receipts:Vec<Json>,
}
impl Inputs {
    fn read(&mut self,schemas:&Schemas,packet:&Packet,graphs:&crate::script_graph::GraphStore) {
        for rec in world_records(schemas,packet) {
            if rec.entity==player_entity(0) {if let Some(body)=rec.possessed_body {self.local_body=Some(body);}}
            if rec.operation==Some(3) {self.retired.insert(rec.entity);}
            if let Some(definition)=rec.definition {
                self.definitions.insert(rec.entity,definition);self.retired.remove(&rec.entity);
                if self.target_definitions.contains(&definition){self.target_ids.insert(rec.entity);}
            }
            if let Some(flags)=rec.create_filter {self.flags.insert(rec.entity,flags);}
            if let Some(at)=rec.create_position {self.positions.insert(rec.entity,at.map(f64::from));}
            if let Some(pose)=rec.movement_pose {self.positions.insert(rec.entity,pose.position);self.angles.insert(rec.entity,[pose.yaw,pose.pitch]);}
            if let Some(pose)=rec.create_movement {self.positions.insert(rec.entity,pose.position);self.angles.insert(rec.entity,[pose.yaw,pose.pitch]);}
            self.launches.extend(rec.launched_projectiles.iter().copied());
            if rec.entity&!0xff==player_entity(0) {self.owner_launches.extend(rec.launched_projectiles.iter().copied());}
            if rec.entity&!0xff==player_entity(0)&&rec.entity!=player_entity(0) {
                if let Some(chunk)=&rec.script {
                    self.native_receipts.push(native_wire::receipt(rec.entity,chunk));
                    let owner=self.owner.entry(rec.entity).or_default();
                    owner.apply(chunk.bits(),chunk.first,chunk.span,|graph|graphs.graph(graph).map(|graph|graph.header.states_bits));
                    self.owner_history.insert((rec.entity,owner.last),owner.clone());
                }
            }
            if rec.entity&!0xff==player_entity(0)||!self.target_ids.contains(&rec.entity) {continue;}
            if let Some(chunk)=rec.script {
                let values=crate::script_snapshot_wire::entity_test_reader::remote_entity_variables(chunk.bits(),chunk.first==0);
                let target=self.foreign.entry(rec.entity).or_default();
                if chunk.first==0 {target.clear();}target.extend(values);
            }
        }
    }
}
struct Consumer<'a> {
    owner:&'a ProjectedSnapshot,instance:u16,candidate:u32,local_body:u32,
    flags:&'a BTreeMap<u32,u64>,foreign:&'a BTreeMap<u32,Variables>,
    poses:&'a BTreeMap<u32,([f64;3],[i32;2])>,tags:&'a BTreeMap<(u32,u64),bool>,
}
impl Context for Consumer<'_> {
    fn strict(&self)->bool {true}
    fn owner(&mut self)->V {V::Entity(self.owner.entity)}
    fn parameter(&mut self,id:u32)->V {if id==8 {V::Entity(self.candidate)}else{V::Null}}
    fn variable(&mut self,var:Variable)->V {
        let values=match var.scope {Scope::Entity=>self.owner.entity_variables(),
            Scope::Instance=>self.owner.instance_variables(self.instance).unwrap()};
        values.get(&var.id).cloned().unwrap_or(V::Null)
    }
    fn entity_member(&mut self,entity:u32,id:u32)->Option<V> {
        let values=if entity==self.owner.entity {self.owner.entity_variables()}else{self.foreign.get(&entity)?};
        Some(values.get(&id).cloned().unwrap_or(V::Null))
    }
    fn body_eye_position(&mut self,entity:u32)->Option<[f64;3]> {
        self.poses.get(&entity).map(|pose|[pose.0[0],pose.0[1]+crate::game_combat::eye_height(0,false),pose.0[2]])
    }
    fn position(&mut self,entity:u32)->Option<[f64;3]> {self.poses.get(&entity).map(|pose|pose.0)}
    fn forward(&mut self,entity:u32)->Option<[f64;3]> {self.poses.get(&entity).map(|pose|crate::game_hitscan::direction_for_angles(pose.1[0],0))}
    fn pitch(&mut self,entity:u32)->Option<f64> {self.poses.get(&entity).map(|pose|f64::from(pose.1[1])*360./65536.)}
    fn has_target_tag(&mut self,entity:u32,tag:u64)->Option<bool> {self.tags.get(&(entity,tag)).copied()}
    fn entity_filter_flags(&mut self,entity:u32)->Option<u64> {self.flags.get(&entity).copied()}
    fn entity_exists(&mut self,entity:u32)->Option<bool> {Some(self.flags.contains_key(&entity))}
    fn scene_filter_policy(&mut self,filter:&Json)->Option<SceneFilterPolicy> {
        Some(SceneFilterPolicy{relation:FilterRelation::Any,predicate:if filter["m_condition"].is_null(){FilterPredicate::None}else{FilterPredicate::Target}})
    }
    fn entities_hostile(&mut self,source:u32,target:u32,_:bool)->Option<bool> {
        let a=(self.flags.get(&source)?>>23)&31;let b=(self.flags.get(&target)?>>23)&31;
        Some(source!=target&&a!=0&&b!=0&&a.trailing_zeros()!=b.trailing_zeros())
    }
    fn native(&mut self,config:&Json)->Option<V> {
        (config["$"]=="STU_1FF67CA6").then_some(V::Entity(self.local_body))
    }
    fn would_stack_to_top(&mut self,var:Variable,priority:StackPriority)->Option<bool> {
        let values=match var.scope {Scope::Entity=>&self.owner.variables,
            Scope::Instance=>&self.owner.instances[&self.instance].variables};
        Some(values.bindings.get(&var.id).is_none_or(|links|links.iter().all(|link|
            link.priority<priority.level||link.priority==priority.level&&priority.above_equals)))
    }
}
fn target_operand()->Json {
    json!({"$":"STU_919FD47C","m_EE729DCB":0,"m_configVars":null,"m_expression":{
        "$":"STUConfigVarExpressionData","m_D99EF254":null,"m_fragments":null,
        "m_dynamicVars":[{"$":"STUConfigVarDynamic","m_identifier":8,"m_60DB8F99":0,"m_EE729DCB":0}],"m_opcodes":[13,0,0]}})
}

fn write_marker_report(root:&std::path::Path,report:&Json) {
    let dir=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").map(PathBuf::from).unwrap_or_else(||root.parent().unwrap().to_path_buf());
    std::fs::create_dir_all(&dir).unwrap();let path=dir.join("support-marker-consumers.json");let temporary=path.with_extension("json.tmp");
    {let mut file=File::create(&temporary).unwrap();file.write_all(&serde_json::to_vec_pretty(report).unwrap()).unwrap();file.sync_all().unwrap();}
    std::fs::rename(&temporary,&path).unwrap();std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap().sync_all().unwrap();
}

#[test]
#[ignore="requires prepared104319 Zen/Brigitte, every Practice Range actor and production input ingress"]
fn prepared_support_marker_consumers_cover_all_room_bodies_and_hero_swaps() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
    let zen=scene.heroes().find_hero("Zenyatta").unwrap().guid;
    let brig=scene.heroes().find_hero("Brigitte").unwrap().guid;
    let allies:Vec<_>=scene.simulation().bodies().unwrap().filter(|b|b.spawn.team==0&&b.spawn.route.is_empty()).map(|b|b.entity).collect();
    let enemies:Vec<_>=scene.simulation().bodies().unwrap().filter(|b|b.spawn.team==1&&b.spawn.route.is_empty()).map(|b|b.entity).collect();
    let actors:Vec<_>=scene.simulation().bodies().unwrap().map(|b|(b.entity,b.spawn.body,b.spawn.team)).collect();
    assert!(allies.len()>=2&&enemies.len()>=2);
    let anchor=scene.simulation().bodies().unwrap().find(|b|b.entity==enemies[0]).unwrap().position;
    let (yaw,ahead)=crate::game_replication::tests::practice_observation::grounded_practice_lane(&mut scene,anchor);
    for (wire,distance,side) in [(allies[0],5.,-0.4),(allies[1],5.,0.4),(enemies[0],8.,-0.4),(enemies[1],8.,0.4)] {
        scene.simulation_mut().body_mut(wire).unwrap().position=std::array::from_fn(|axis|
            anchor[axis]+ahead[axis]*distance+[ahead[2],0.,-ahead[0]][axis]*side);
    }
    let mut state=State::new(Arc::clone(&schemas),PatrolScript::load().unwrap());
    let ticket=state.open_match(MATCH,GameMap::practice_range(),player(),Some(WorldStart::new(scene,PlayerCard::default())),Duration::ZERO).unwrap().remove(0);
    let server=UdpSocket::bind(local()).unwrap();let mut client=Client::new(server.local_addr().unwrap(),&ticket);
    let mut inputs=Inputs{target_definitions:actors.iter().map(|(_,definition,_)|*definition as u32).collect(),
        target_ids:actors.iter().map(|(wire,_,_)|*wire).collect(),..Default::default()};
    let setup=startup::join_all_observed(&mut state,&server,&mut client,&schemas,(allies[0],zen),
        &mut Default::default(),|packet,_,_|inputs.read(&schemas,packet,assets.graphs()));
    state.rooms.get_mut(&MATCH).unwrap().members[&ticket.conn].peer.as_mut().unwrap().observed_receipts=None;
    let mut body_seen=BTreeSet::new();let mut rows=Vec::new();let mut failures=Vec::new();let mut selected=[false;6];let mut geometry_rows=Vec::new();let mut owner_rows=Vec::new();let mut native_samples=Vec::new();let mut brig_charges=[None;4];let mut observed_charge_lock=false;
    for elapsed in 0..=1350u32 {
        let frame=setup.tick+elapsed+1;let now=setup.now+Duration::from_micros(u64::from(elapsed+1)*u64::from(RETAIL_QUANTA));
        if matches!(elapsed,751|1151) {
            // Hero confirmation is authorized only inside the authored spawn room.
            // Reset geometry there, then use the real UDP selection request.
            let scene=&mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
            let previous=scene.simulation().player_body_by_owner(player_entity(0)).unwrap().id;
            let template=scene.simulation().player_body(previous).unwrap().body_template;
            let mover=scene.player_spawn_mover_for_slot(template,0,0).unwrap();
            scene.simulation_mut().player_body_mut(previous).unwrap().mover=mover;
            assert!(scene.can_change_hero(previous,0),"hero-swap setup must satisfy the authored spawn-room gate");
            send_game_message(&mut client,&schemas,if elapsed==751{2}else{3},crate::game_parameters::PICK_HERO,
                if elapsed==751{brig}else{zen}.to_le_bytes().to_vec());
            startup::receive_request(&mut state,&server,now);
            while state.advance_input(now).unwrap(){}
        }
        let scene=&mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
        let id=scene.simulation().player_body_by_owner(player_entity(0)).unwrap().id;
        if body_seen.insert(id.entity) {
            let template=scene.simulation().player_body(id).unwrap().body_template;
            let mover=scene.player_spawn_mover_at(template,0,anchor,yaw).unwrap();
            scene.simulation_mut().player_body_mut(id).unwrap().mover=mover;
        }
        if elapsed==50||elapsed==860 {
            scene.simulation_mut().prepare_spatial_frame(frame).unwrap();
            let mut request=RoomScriptRequests::default();
            for wire in &allies[..2] {assert!(request.queue_health(&scene.simulation().spatial_frame().unwrap(),*wire,-80.));}
            scene.simulation_mut().settle_test_script_requests(enemies[0],request.take(),frame).unwrap();
        }
        let target=match elapsed {0..=139=>allies[0],140..=204=>allies[1],205..=219=>allies[0],220..=299=>enemies[0],300..=339=>enemies[1],340..=429=>enemies[0],430..=559=>enemies[1],560..=599=>allies[0],600..=639=>allies[1],640..=699=>enemies[0],700..=750=>enemies[1],751..=940=>allies[0],941..=1150=>allies[1],1151..=1280=>allies[0],_=>enemies[0]};
        let body=scene.simulation().player_body(id).unwrap();let hero=if (751..1151).contains(&elapsed){brig}else{zen};
        let eye=crate::game_combat::script_eye_position(hero,&body.mover).unwrap();
        let Some(point)=scene.simulation().bodies().unwrap().find(|b|b.entity==target).map(|body|body.position) else {
            failures.push(format!("frame{elapsed}: fixture aim target{target:08x} is no longer alive"));break;};
        let aim=crate::facing::angles([point[0]-eye[0],point[1]+1.2-eye[1],point[2]-eye[2]]).unwrap();
        let buttons=match elapsed {85|175|590|1236=>8,255|335|670|1286=>16,430..=559=>2,881|951|1021=>16,_=>0};
        // Keep the charged volley aimed at the floor through release, so the
        // transfer targets survive for the post-volley marker assertions.
        let pitch=if (430..=580).contains(&elapsed)||(751..850).contains(&elapsed){11000}else{aim[1]};
        client.send(ACK,command_batch_with_pitch(frame,1,aim[0]as i16,pitch as i16,buttons,false));
        startup::receive_request(&mut state,&server,now);while state.advance_input(now).unwrap(){}
        let previous=state.clock.frame();state.tick(&server,now,0).unwrap();let current=state.clock.frame();
        if current/SEND_EVERY!=previous/SEND_EVERY {let packet=client.receive();assert!(client.window.accept(packet.seq));inputs.read(&schemas,&packet,assets.graphs());}
        if elapsed<751 {
            let room=state.rooms[&MATCH].world.as_ref().unwrap().scene.simulation();
            let snapshot=room.player_body_by_owner(player_entity(0)).unwrap().runtime.as_ref().unwrap().snapshot().unwrap();
            for (slot,graph,victim,start,end) in [(0,0x2f3,allies[0],85,140),(1,0x2f3,allies[1],175,220),
                (2,0x176,enemies[0],255,300),(3,0x176,enemies[1],335,420),(4,0x2f3,allies[0],590,640),(5,0x176,enemies[0],670,750)] {
                if (start..end).contains(&elapsed) {selected[slot]|=snapshot.instances.values().any(|i|i.graph==graph&&i.variables.get(&1606)==Some(&V::Entity(victim)));}
            }
        }
        if ![70,120,160,200,215,280,320,380,450,555,565,585,620,710,830,910,990,1110,1220,1270,1320].contains(&elapsed) {continue;}
        let room=state.rooms[&MATCH].world.as_ref().unwrap().scene.simulation();let spatial=room.spatial_frame().unwrap();
        let actor=room.player_body_by_owner(player_entity(0)).unwrap();let runtime=actor.runtime.as_ref().unwrap();
        let projected=runtime.encoder().project(runtime.snapshot().unwrap(),View::Owner).unwrap();
        let peer=state.rooms[&MATCH].members[&ticket.conn].peer.as_ref().unwrap();
        let Some((acknowledged_last,acknowledged))=peer.world.acknowledged_owner_script_chunk() else {
            failures.push(format!("frame{elapsed}: owner ACK has no script"));continue;};
        if acknowledged.entity!=actor.id.entity {failures.push(format!("frame{elapsed} stale owner identity"));continue;}
        // A received H1 may be newer than the acknowledged base. Pair globals
        // and instance bindings from the same native chunk and body generation.
        let Some(wire_inputs)=inputs.owner_history.get(&(actor.id.entity,acknowledged_last)) else {
            failures.push(format!("frame{elapsed}: no serialized owner globals for {:08x} ACK{acknowledged_last}",actor.id.entity));continue;};
        assert_eq!(wire_inputs.last,acknowledged_last);
        if (430..=580).contains(&elapsed)&&wire_inputs.bindings.get(&33).is_some_and(|links|!links.is_empty()) {
            observed_charge_lock=true;
        }
        native_samples.push(native_wire::sample(elapsed,acknowledged_last,acknowledged,&[0x2f3,0x176,0xedd]));
        let mut received_owner=acknowledged.clone();
        received_owner.variables.values=wire_inputs.values.clone();received_owner.variables.bindings=wire_inputs.bindings.clone();
        let local_body=inputs.local_body.unwrap_or(0);
        if local_body!=actor.id.entity {failures.push(format!("frame{elapsed}: received44={local_body:08x}, active={:08x}",actor.id.entity));}
        for variable in [33,7605] {
            if wire_inputs.values.get(&variable).cloned().unwrap_or(V::Null)!=acknowledged.variables.values.get(&variable).cloned().unwrap_or(V::Null)
                ||wire_inputs.bindings.get(&variable).map(Vec::as_slice).unwrap_or(&[])!=acknowledged.variables.bindings.get(&variable).map(Vec::as_slice).unwrap_or(&[]) {
                failures.push(format!("frame{elapsed}: serialized global{variable} or priority bindings disagree with ACK"));
            }
        }
        let owner_variables=[33,7605,842,338,342].map(|v|json!({"variable":v,"value":format!("{:?}",wire_inputs.values.get(&v)),
            "bindings":format!("{:?}",wire_inputs.bindings.get(&v))}));
        owner_rows.push(json!({"frame":elapsed,"expected_hero":hero,"actual_hero":actor.hero,
            "owner":actor.id.entity,"received44":inputs.local_body,"serialized_last":wire_inputs.last,
            "acknowledged_last":acknowledged_last,"latest_received_last":inputs.owner[&actor.id.entity].last,
            "serialized_command_frame":wire_inputs.command_frame,"graphs":acknowledged.instances.values().map(|i|i.graph).collect::<Vec<_>>(),
            "variables":owner_variables}));
        let mut live_actors:Vec<_>=room.bodies().unwrap().map(|body|(body.entity,body.spawn.body,body.spawn.team)).collect();
        live_actors.push((actor.id.entity,actor.body_template,0));
        let mut authored_flags=inputs.flags.clone();let mut authored_foreign=BTreeMap::new();
        for &(wire,_,_) in &live_actors {
            if let Some(flags)=spatial.actor_filter_flags(wire) {authored_flags.insert(wire,flags);}
            let vars=Variables::from_iter([4437,11264,4152,7982,8193].into_iter().filter_map(|v|spatial.actor_variable(wire,v).map(|value|(v,value))));
            authored_foreign.insert(wire,vars);
        }
        if let Some(flags)=spatial.actor_filter_flags(actor.id.entity){authored_flags.insert(actor.id.entity,flags);}
        let mut received_poses:BTreeMap<_,_>=inputs.positions.iter().map(|(&wire,&position)|(wire,(position,inputs.angles.get(&wire).copied().unwrap_or([0,0])))).collect();
        // The fixture seeds the local camera position; its angles are the actual
        // client commands. Foreign transforms are decoded from datagrams.
        received_poses.insert(actor.id.entity,(anchor,[aim[0],pitch]));
        let authored_poses:BTreeMap<_,_>=live_actors.iter().filter_map(|(wire,_,_)|spatial.actor_pose(*wire).map(|pose|(*wire,pose))).collect();
        let mut received_tags=BTreeMap::new();let mut authored_tags=BTreeMap::new();
        let excluded_tag=0x0d60_0000_0000_02efu64;
        for &(wire,_,_) in &live_actors {
            if let Some(&definition)=inputs.definitions.get(&wire) {
                let body=0x0400_0000_0000_0000u64|u64::from(definition);
                if let Some(metadata)=assets.graphs().entity_body(body) {
                    received_tags.insert((wire,excluded_tag),metadata.target_tags.as_ref().is_some_and(|tags|tags.contains(&excluded_tag)));
                }
            }
            if let Some(present)=spatial.entity_facts().and_then(|facts|facts.get(&wire)).and_then(|fact|fact.tags.presence(excluded_tag)) {
                authored_tags.insert((wire,excluded_tag),present);
            }else if let Some(present)=received_tags.get(&(wire,excluded_tag)) {authored_tags.insert((wire,excluded_tag),*present);}
        }
        for graph in if hero==brig {vec![0xedd]}else{vec![0x2f3,0x176]} {
            let instance=acknowledged.instances.iter().find_map(|(&id,i)|(i.graph==graph).then_some(id));
            let server_instance=projected.instances.iter().find_map(|(&id,i)|(i.graph==graph).then_some(id));
            let (Some(instance),Some(server_instance))=(instance,server_instance) else {
                failures.push(format!("frame{elapsed}: expected graph{graph:04x} missing, peer{instance:?}, room{server_instance:?}, actualhero{:016x}, graphs{:?}",
                    actor.hero,acknowledged.instances.values().map(|i|i.graph).collect::<Vec<_>>()));continue;};
            if graph==0xedd {
                let charge=acknowledged.instance_variables(instance).unwrap().get(&11).and_then(|value|match value {V::Integer(n)=>Some(*n as f64),V::Float(n)=>Some(*n),_=>None});
                if let Some(slot)=[830,910,990,1110].iter().position(|frame|*frame==elapsed) {brig_charges[slot]=charge;}
            }
            let selector=assets.graphs().graph(graph).unwrap().node(if graph==0x176{0}else{1}).unwrap();
            let filter=json!({"$":"STU_AC829876","m_EE729DCB":0,"m_entity":target_operand(),"m_filter":selector.fields["m_filter"]});
            let mut gate_values=Vec::new();
            for position in if graph==0x2f3{[79,23]}else if graph==0x176{[80,7]}else{[8,7]} {
                let config=&assets.graphs().graph(graph).unwrap().node(position).unwrap().fields["m_condition"];
                let mut received=Consumer{owner:&received_owner,instance,candidate:0,local_body,flags:&inputs.flags,foreign:&inputs.foreign,poses:&received_poses,tags:&received_tags};
                let mut authoritative=Consumer{owner:&projected,instance:server_instance,candidate:0,local_body:actor.id.entity,flags:&authored_flags,foreign:&authored_foreign,poses:&authored_poses,tags:&authored_tags};
                let client=crate::script_expr::evaluate(config,&mut received).map(|v|truthy(&v));
                let server=crate::script_expr::evaluate(config,&mut authoritative).map(|v|truthy(&v));
                if client.as_ref().ok()!=server.as_ref().ok()||client.is_err(){
                    failures.push(format!("frame{elapsed} graph{graph:04x} gate{position} peer{client:?} room{server:?}"));
                }
                gate_values.push(json!({"position":position,"peer":format!("{client:?}"),"room":format!("{server:?}")}));
            }
            let expected=match (elapsed,graph) {
                (160,0x2f3)=>Some(allies[1]),(215,0x2f3)=>Some(allies[0]),
                (320,0x176)=>Some(enemies[1]),(380,0x176)=>Some(enemies[0]),
                (620,0x2f3)=>Some(allies[1]),(710,0x176)=>Some(enemies[1]),_=>None};
            let empty_expected=elapsed==830&&graph==0xedd;
            geometry_rows.push(geometry::sample(assets.graphs(),&spatial,selector,&filter,
                &received_owner,instance,&projected,server_instance,local_body,
                &received_poses,&authored_poses,&inputs.flags,&authored_flags,&inputs.foreign,&authored_foreign,
                &received_tags,&authored_tags,elapsed,graph,expected,empty_expected,&mut failures));
            for &(wire,definition,team) in &live_actors {
                let mut received=Consumer{owner:&received_owner,instance,candidate:wire,local_body,flags:&inputs.flags,foreign:&inputs.foreign,poses:&received_poses,tags:&received_tags};
                let mut authoritative=Consumer{owner:&projected,instance:server_instance,candidate:wire,local_body:actor.id.entity,flags:&authored_flags,foreign:&authored_foreign,poses:&authored_poses,tags:&authored_tags};
                let client_value=crate::script_expr::evaluate(&filter,&mut received).map(|v|truthy(&v));
                let server_value=crate::script_expr::evaluate(&filter,&mut authoritative).map(|v|truthy(&v));
                let comparisons:Vec<_>=[4437,11264,4152,7982,8193].into_iter().map(|v|{
                    let a=authored_foreign[&wire].get(&v).cloned().unwrap_or(V::Null);
                    let b=if wire==actor.id.entity {received_owner.entity_variables().get(&v)}else{
                        inputs.foreign.get(&wire).and_then(|vars|vars.get(&v))}.cloned().unwrap_or(V::Null);
                    (v,truthy(&a),truthy(&b))}).collect();
                let agrees=client_value.as_ref().ok()==server_value.as_ref().ok()&&client_value.is_ok()
                    &&(wire==actor.id.entity||inputs.foreign.contains_key(&wire))&&inputs.flags.contains_key(&wire)&&comparisons.iter().all(|(_,a,b)|a==b);
                if !agrees {failures.push(format!("frame{elapsed} graph{graph:04x} actor{wire:08x} peer{client_value:?} room{server_value:?}"));}
                let received_position=inputs.positions.get(&wire).copied();
                let line_clear=received_position.and_then(|p|spatial.line_clear(eye,[p[0],p[1]+1.2,p[2]]));
                rows.push(json!({"frame":elapsed,"hero":if hero==brig{"Brigitte"}else{"Zenyatta"},"graph":graph,
                    "actor":wire,"definition":definition,"team":team,"received_definition":inputs.definitions.get(&wire),
                    "received_flags":inputs.flags.get(&wire),"room_flags":authored_flags.get(&wire),
                    "received_position":received_position,"line_clear_from_received_position":line_clear,
                    "local_body":actor.id.entity,"gates":gate_values,
                    "native_controller_active":acknowledged.graph_has_active_state(graph,if graph==0x2f3{48}else if graph==0x176{51}else{6}),
                    "client_authored_filter":format!("{client_value:?}"),"room_authored_filter":format!("{server_value:?}"),
                    "foreign_truthiness":comparisons,"agrees":agrees}));
            }
        }
        write_marker_report(&root,&json!({"partial":true,"completed_frame":elapsed,"owner_inputs":owner_rows,
            "geometry":geometry_rows,"samples":rows,"failures":failures}));
    }
    native_wire::write(&root,"support-marker-native-inputs.json",&inputs.native_receipts,&native_samples);
    let report=json!({"scope":"authored full target filters over decoded peer inputs; HUD rendering not executed",
        "owner_inputs":owner_rows,"geometry":geometry_rows,"native_los_profile_metadata":"unavailable in prepared104319 bundle; static LoS diagnostic only",
        "npc_catalog":actors.len(),"actors_per_sample":actors.len()+1,"body_generations":body_seen,"selected_casts_and_transfers":selected,
        "native_launches":inputs.owner_launches.len(),"all_actor_native_launches":inputs.launches.len(),"brigitte_charges":brig_charges,"observed_serialized_charge_lock":observed_charge_lock,"samples":rows,"failures":failures});
    write_marker_report(&root,&report);
    eprintln!("MARKER_CONSUMERS actors{} samples{} failures{} casts{selected:?}",actors.len(),report["samples"].as_array().unwrap().len(),failures.len());
    assert_eq!(selected,[true;6],"real input must cast/transfer before claiming consumer coverage");
    assert_eq!(report["body_generations"].as_array().unwrap().len(),3,"Zen?Brig?Zen must replace the native body");
    assert!(inputs.owner_launches.len()>=5,"charged volley must execute before the hero swap");
    assert!(observed_charge_lock,"charged input must expose an actual serialized33 priority binding");
    assert_eq!(brig_charges,[Some(3.),Some(2.),Some(1.),Some(0.)],"three real Repair Pack casts must spend the authored charges");
    assert!(failures.is_empty(),"peer target-consumer mismatch: {failures:?}");
}

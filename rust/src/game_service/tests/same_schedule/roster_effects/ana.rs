use super::*;
use super::super::indicators::native_wire;
use crate::{script_expr::{Context,Variable,Scope,StackPriority,SceneFilterPolicy,FilterRelation,FilterPredicate,truthy},
    script_snapshot_wire::{ProjectedSnapshot,View},script_wire::{Value as SV,Variables},
    script_snapshot_wire::entity_test_reader::OwnerEntityInputs};
use std::collections::BTreeMap;

#[derive(Default)]
struct PresentationWire {
    owner:OwnerEntityInputs,
    history:BTreeMap<(u32,u32),OwnerEntityInputs>,
    flags:BTreeMap<u32,u64>,
    poses:BTreeMap<u32,([f64;3],[i32;2])>,
    foreign:BTreeMap<u32,Variables>,
    definitions:BTreeMap<u32,u32>,
    receipts:Vec<Json>,
    records:Vec<Json>,
    packets:Vec<Json>,
    possession:Option<u32>,
}
impl PresentationWire {
    fn read(&mut self,elapsed:u32,schemas:&Schemas,packet:&Packet,graphs:&crate::script_graph::GraphStore) {
        // Keep actual packet bytes for an independent native channel consumer.
        if (70..=170).contains(&elapsed) {self.packets.push(json!({"elapsed":elapsed,
            "sequence":packet.seq,"payload":packet.payload}));}
        for record in world_records(schemas,packet) {
            if record.entity==player_entity(0) {
                if let Some(body)=record.possessed_body {self.possession=Some(body);}
            }
            if let Some(definition)=record.definition {self.definitions.insert(record.entity,definition);}
            if let Some(flags)=record.create_filter {self.flags.insert(record.entity,flags);}
            if let Some(position)=record.create_position {
                self.poses.insert(record.entity,(position.map(f64::from),[0,0]));
            }
            if let Some(pose)=record.movement_pose.or(record.create_movement) {
                self.poses.insert(record.entity,(pose.position,[pose.yaw,pose.pitch]));
            }
            if let Some(chunk)=&record.script {
                let mut receipt=native_wire::receipt(record.entity,chunk);
                receipt["elapsed"]=json!(elapsed);self.receipts.push(receipt);
                if record.entity&!0xff==player_entity(0)&&record.entity!=player_entity(0) {
                    self.owner.apply(chunk.bits(),chunk.first,chunk.span,
                        |graph|graphs.graph(graph).map(|graph|graph.header.states_bits));
                    self.history.insert((record.entity,self.owner.last),self.owner.clone());
                } else if record.entity&0xf000_0000==0xc000_0000 {
                    let values=crate::script_snapshot_wire::entity_test_reader::remote_entity_variables(
                        chunk.bits(),chunk.first==0);
                    let foreign=self.foreign.entry(record.entity).or_default();
                    if chunk.first==0 {foreign.clear();}foreign.extend(values);
                }
            }
            let grenade=self.definitions.get(&record.entity)==Some(&0x1426);
            if grenade || !record.launched_projectiles.is_empty() {
                self.records.push(json!({"elapsed":elapsed,"packet_frame":record.packet_frame,
                    "entity":record.entity,"definition":self.definitions.get(&record.entity),
                    "operation":record.operation,"create_position":record.create_position,
                    "launches":record.launched_projectile_frames,"flight":record.projectile_position,
                    "velocity":record.projectile_velocity,"release":record.projectile_release,
                    "release_position":record.projectile_release_position}));
            }
            if record.operation==Some(3) {self.flags.remove(&record.entity);self.poses.remove(&record.entity);}
        }
    }
}

struct MarkerConsumer<'a> {
    owner:&'a ProjectedSnapshot,instance:u16,target:u32,local:u32,
    flags:&'a BTreeMap<u32,u64>,poses:&'a BTreeMap<u32,([f64;3],[i32;2])>,
    foreign:&'a BTreeMap<u32,Variables>,
}
impl Context for MarkerConsumer<'_> {
    fn strict(&self)->bool {true}
    fn owner(&mut self)->SV {SV::Entity(self.owner.entity)}
    fn parameter(&mut self,id:u32)->SV {if id==8 {SV::Entity(self.target)}else{SV::Null}}
    fn variable(&mut self,var:Variable)->SV {
        let values=match var.scope {Scope::Entity=>self.owner.entity_variables(),
            Scope::Instance=>self.owner.instance_variables(self.instance).unwrap()};
        values.get(&var.id).cloned().unwrap_or(SV::Null)
    }
    fn entity_member(&mut self,entity:u32,id:u32)->Option<SV> {
        let values=if entity==self.owner.entity {self.owner.entity_variables()}else{self.foreign.get(&entity)?};
        Some(values.get(&id).cloned().unwrap_or(SV::Null))
    }
    fn position(&mut self,entity:u32)->Option<[f64;3]> {self.poses.get(&entity).map(|pose|pose.0)}
    fn forward(&mut self,entity:u32)->Option<[f64;3]> {self.poses.get(&entity)
        .map(|pose|crate::game_hitscan::direction_for_angles(pose.1[0],0))}
    fn pitch(&mut self,entity:u32)->Option<f64> {self.poses.get(&entity).map(|pose|f64::from(pose.1[1])*360./65536.)}
    fn entity_filter_flags(&mut self,entity:u32)->Option<u64> {self.flags.get(&entity).copied()}
    fn entity_exists(&mut self,entity:u32)->Option<bool> {Some(self.flags.contains_key(&entity))}
    fn entities_hostile(&mut self,a:u32,b:u32,_:bool)->Option<bool> {
        let a=(self.flags.get(&a)?>>23)&31;let b=(self.flags.get(&b)?>>23)&31;
        Some(a!=0&&b!=0&&a.trailing_zeros()!=b.trailing_zeros())
    }
    fn scene_filter_policy(&mut self,filter:&Json)->Option<SceneFilterPolicy> {
        Some(SceneFilterPolicy{relation:FilterRelation::Any,
            predicate:if filter["m_condition"].is_null(){FilterPredicate::None}else{FilterPredicate::Target}})
    }
    fn native(&mut self,config:&Json)->Option<SV> {
        (config["$"]=="STU_1FF67CA6").then_some(SV::Entity(self.local))
    }
    fn would_stack_to_top(&mut self,var:Variable,priority:StackPriority)->Option<bool> {
        let values=match var.scope {Scope::Entity=>&self.owner.variables,
            Scope::Instance=>&self.owner.instances[&self.instance].variables};
        Some(values.bindings.get(&var.id).is_none_or(|links|links.iter().all(|link|
            link.priority<priority.level||link.priority==priority.level&&priority.above_equals)))
    }
}

fn presentation_caster(scene:&mut PreparedScene,hero:u64,target:u32)
    ->(crate::mover::Mover,[i32;2],Json) {
    let (point,height,template)={
        let (room,queries)=scene.bot_simulation();
        let body=room.bodies().unwrap().find(|body|body.entity==target&&!body.dead).unwrap();
        (body.position,queries.target(body).height,room.player_body_by_owner(player_entity(0)).unwrap().body_template)
    };
    for sector in 0..64 {
        let direction=crate::game_hitscan::direction_for_angles(i32::from((sector*1024)as i16),0);
        let probe=[point[0]+direction[0]*8.,point[1]+3.,point[2]+direction[2]*8.];
        let Some(hit)=scene.bot_simulation().1.combat_wall(probe,[0.,-1.,0.],6.).unwrap()else{continue;};
        if hit.normal[1]<0.9 {continue;}
        let position=[probe[0],probe[1]-hit.distance,probe[2]];
        let Ok(mover)=scene.player_spawn_mover_at(template,0,position,0)else{continue;};
        let eye=crate::game_combat::script_eye_position(hero,&mover).unwrap();
        let destination=[point[0],point[1]+height*0.5,point[2]];
        let delta:[f64;3]=std::array::from_fn(|axis|destination[axis]-eye[axis]);
        let length=delta[0].hypot(delta[1]).hypot(delta[2]);
        if scene.bot_simulation().1.combat_wall(eye,delta.map(|n|n/length),length).unwrap().is_some(){continue;}
        let aim=crate::facing::angles(delta).unwrap();
        return(mover,aim,json!({"target":target,"target_position":point,"height":height,
            "caster":position,"eye":eye,"sector":sector,"aim":aim}));
    }
    panic!("Ana presentation fixture needs ground and eye LoS to natural target{target:08x}");
}

fn ana_marker_sample(elapsed:u32,state:&State,connection:u32,wire:&PresentationWire,
    graphs:&crate::script_graph::GraphStore,aim:[i32;2])->(Json,Option<Json>,Vec<String>) {
    let room=state.rooms[&MATCH].world.as_ref().unwrap().scene.simulation();
    let actor=room.player_body_by_owner(player_entity(0)).unwrap();
    let runtime=actor.runtime.as_ref().unwrap();let snapshot=runtime.snapshot().unwrap();
    let peer=state.rooms[&MATCH].members[&connection].peer.as_ref().unwrap();
    let Some((last,ack))=peer.world.acknowledged_owner_script_chunk()else{
        return(json!({"elapsed":elapsed,"error":"no acknowledged owner"}),None,vec!["no acknowledged owner".into()]);};
    let Some(inputs)=wire.history.get(&(actor.id.entity,last))else{
        return(json!({"elapsed":elapsed,"error":"no matching raw globals","last":last}),None,vec!["no matching raw globals".into()]);};
    let mut received=ack.clone();received.variables.values=inputs.values.clone();received.variables.bindings=inputs.bindings.clone();
    let (&instance,_)=received.instances.iter().find(|(_,i)|i.graph==0xb9e).unwrap();
    let projected=runtime.encoder().project(snapshot,View::Owner).unwrap();
    let mut poses=wire.poses.clone();poses.insert(actor.id.entity,(actor.mover.pose().position,aim));
    let mut context=MarkerConsumer{owner:&received,instance,target:0,local:wire.possession.unwrap_or(0),
        flags:&wire.flags,poses:&poses,foreign:&wire.foreign};
    let mut gates=Vec::new();let mut ready=true;let mut errors=Vec::new();
    for pos in [9,7,106] {
        let condition=&graphs.graph(0xb9e).unwrap().node(pos).unwrap().fields["m_condition"];
        let evaluated=crate::script_expr::evaluate(condition,&mut context).map(|value|truthy(&value));
        // Node106 enters the ordinary selector on its FALSE branch.
        let enabled=if pos==106 {evaluated==Ok(false)}else{evaluated==Ok(true)};
        ready&=enabled;gates.push(json!({"node":pos,"value":format!("{evaluated:?}"),"enabled":enabled}));
        if evaluated.is_err(){errors.push(format!("gate{pos}: {evaluated:?}"));}
    }
    let selector=graphs.graph(0xb9e).unwrap().node(8).unwrap();
    let mut targets=Vec::new();
    for bot in room.bodies().unwrap().filter(|bot|!bot.dead&&bot.spawn.route.is_empty()) {
        context.target=bot.entity;
        let filter=json!({"$":"STU_AC829876","m_EE729DCB":0,
            "m_entity":{"$":"STU_919FD47C","m_EE729DCB":0,"m_configVars":null,
                "m_expression":{"$":"STUConfigVarExpressionData","m_D99EF254":null,"m_fragments":null,
                    "m_dynamicVars":[{"$":"STUConfigVarDynamic","m_identifier":8,"m_60DB8F99":0,"m_EE729DCB":0}],"m_opcodes":[13,0,0]}},
            "m_filter":selector.fields["m_filter"]});
        let admitted=crate::script_expr::evaluate(&filter,&mut context).map(|value|truthy(&value));
        targets.push(json!({"target":bot.entity,"team":bot.spawn.team,"filter":format!("{admitted:?}"),
            "received_flags":wire.flags.get(&bot.entity),"received_pose":wire.poses.get(&bot.entity),
            "foreign":wire.foreign.get(&bot.entity).map(|v|[8193,11264].map(|id|
                (id,format!("{:?}",v.get(&id)))))}));
        if admitted.is_err(){errors.push(format!("target{:08x}: {admitted:?}",bot.entity));}
    }
    let variables=[33,7605,338,342,842,9602,29052].map(|id|json!({"scope":"entity","variable":id,
        "raw_value":format!("{:?}",inputs.values.get(&id)),"raw_bindings":format!("{:?}",inputs.bindings.get(&id)),
        "resolved":format!("{:?}",received.entity_variables().get(&id))}));
    let local_variables=[61,1648,699].map(|id|json!({"variable":id,
        "resolved":format!("{:?}",received.instance_variables(instance).unwrap().get(&id)),
        "bindings":format!("{:?}",received.instances[&instance].variables.bindings.get(&id))}));
    let sample=native_wire::sample(elapsed,last,ack,&[0xb9e]);
    (json!({"elapsed":elapsed,"owner":actor.id.entity,"generation":actor.id.generation,
        "received44":wire.possession,"serialized_last":inputs.last,"ack_last":last,
        "command_frame":inputs.command_frame,"charge":runtime.ult_charge_percent(),
        "marker_ready":ready,"gates":gates,"entity_inputs":variables,"instance_inputs":local_variables,
        "targets":targets,"projected_owner_graph":projected.has_graph(0xb9e)}),Some(sample),errors)
}

fn ana_presentation_trial(root:&std::path::Path,grenade:bool,cast:bool)->Json {
    let contract:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/ana-native-presentation-consumers-v1.json")).unwrap();
    let assets=SceneAssets::load(root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let scene=assets.prepare(GameMap::practice_range()).unwrap();
    let hero=assets.heroes().find_hero("Ana").unwrap().guid;
    let native_grenade=assets.graphs().persistent_projectile(0x0400_0000_0000_1426).unwrap();
    for component in contract["grenade"]["components"].as_array().unwrap() {
        assert!(native_grenade.components.contains(component.as_str().unwrap()),
            "fixture must match the actual prepared104319 grenade component map");
    }
    let grenade_node=assets.graphs().graph(0xb97).unwrap().node(1).unwrap();
    assert_eq!(grenade_node.fields["m_projectileEntity"]["m_entityDef"]["m_entityDef"],
        contract["grenade"]["definition"]);
    assert!(!crate::game_projectiles::local_prediction(grenade_node),
        "the native Ana grenade is authored without local prediction");
    let target=scene.simulation().bodies().unwrap().find(|bot|bot.spawn.team==u8::from(grenade)
        &&bot.spawn.route.is_empty()&&!bot.dead).unwrap().entity;
    let original:Vec<_>=scene.simulation().bodies().unwrap().map(|bot|(bot.entity,bot.position,bot.yaw)).collect();
    let mut state=State::new(Arc::clone(&schemas),PatrolScript::load().unwrap());
    let ticket=state.open_match(MATCH,GameMap::practice_range(),player(),
        Some(WorldStart::new(scene,PlayerCard::default())),Duration::ZERO).unwrap().remove(0);
    let server=UdpSocket::bind(local()).unwrap();let mut client=Client::new(server.local_addr().unwrap(),&ticket);
    let mut wire=PresentationWire::default();
    let setup=startup::join_all_observed(&mut state,&server,&mut client,&schemas,(target,hero),
        &mut Default::default(),|packet,_,_|wire.read(0,&schemas,packet,assets.graphs()));
    state.rooms.get_mut(&MATCH).unwrap().members[&ticket.conn].peer.as_mut().unwrap().observed_receipts=None;
    let mut aim=[0,0];let mut placement=Json::Null;let mut inputs=Vec::new();
    let mut marker=Vec::new();let mut native_samples=Vec::new();let mut physical=Vec::new();let mut errors=Vec::new();
    let mut volley_samples=Vec::new();
    let mut received_volleys=Vec::new();
    let mut received_volley_cursors=BTreeSet::new();
    for elapsed in 1..=250 {
        let now=setup.now+Duration::from_micros(u64::from(elapsed)*u64::from(RETAIL_QUANTA));
        let frame=setup.tick+elapsed;
        if elapsed==40 {
            let scene=&mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
            let before:Vec<_>=scene.simulation().bodies().unwrap().map(|bot|(bot.entity,bot.position,bot.yaw)).collect();
            let (mover,direction,evidence)=presentation_caster(scene,hero,target);
            aim=direction;placement=evidence;
            if grenade {aim[1]=-2000;}
            scene.simulation_mut().player_body_by_owner_mut(player_entity(0)).unwrap().mover=mover;
            let after:Vec<_>=scene.simulation().bodies().unwrap().map(|bot|(bot.entity,bot.position,bot.yaw)).collect();
            assert_eq!(before,after,"Ana fixture cannot reposition NPCs");
        }
        if !grenade&&matches!(elapsed,40|60|140|180) {
            state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene.simulation_mut()
                .player_body_by_owner_mut(player_entity(0)).unwrap().runtime.as_mut().unwrap()
                .set_ult_charge_percent(if matches!(elapsed,60|180){100.}else{0.}).unwrap();
        }
        let buttons=if grenade&&cast&&(85..=88).contains(&elapsed){16}else{0};
        let payload=command_batch_with_pitch(frame,1,aim[0]as i16,aim[1]as i16,buttons,false);
        let mut reader=BitReader::new(&payload);read_channel(&mut reader,&schemas).unwrap();
        let decoded=crate::commands::read_commands(&mut reader).unwrap();
        assert_eq!(decoded[0].frame,frame);assert_eq!(decoded[0].buttons,buttons);
        inputs.push(json!({"elapsed":elapsed,"frame":frame,"buttons":decoded[0].buttons,
            "yaw":decoded[0].yaw,"pitch":decoded[0].pitch}));
        client.send(ACK,payload);startup::receive_request(&mut state,&server,now);
        while state.advance_input(now).unwrap(){}
        let before=state.clock.frame();state.tick(&server,now,0).unwrap();let tick=state.clock.frame();
        let room=state.rooms[&MATCH].world.as_ref().unwrap().scene.simulation();
        if grenade {
            for (definition,position,velocity) in room.observed_flights_for_test()
                .into_iter().filter(|(definition,_,_)|*definition as u32==0x1426) {
                physical.push(json!({"elapsed":elapsed,"tick":tick,"definition":definition,"position":position,"velocity":velocity}));
            }
            let runtime=room.player_body_by_owner(player_entity(0)).unwrap().runtime.as_ref().unwrap();
            let snapshot=runtime.snapshot().unwrap();
            if (80..=150).contains(&elapsed) {
                for (&instance,graph) in snapshot.instances.iter().filter(|(_,instance)|instance.graph==0xb97) {
                    volley_samples.push(json!({"elapsed":elapsed,"instance":instance,
                        "active":graph.states.get(&0).is_some_and(|state|state.active),
                        "resolved":([49,6368,7389].map(|id|(id,format!("{:?}",snapshot.resolved_bindings.get(&(instance,id))
                            .or_else(||graph.variables.get(&id)))))),
                        "diagnostics":snapshot.diagnostics.iter().filter(|d|d.site.graph==0xb97).map(|d|format!("{d:?}")).collect::<Vec<_>>()}));
                }
            }
        }
        if tick/SEND_EVERY!=before/SEND_EVERY {
            let packet=client.receive();assert!(client.window.accept(packet.seq));wire.read(elapsed,&schemas,&packet,assets.graphs());
        }
        if grenade {
            let peer=state.rooms[&MATCH].members[&ticket.conn].peer.as_ref().unwrap();
            if let Some((last,ack))=peer.world.acknowledged_owner_script_chunk() {
                if ack.graph_has_active_state(0xb97,0)&&received_volley_cursors.insert(last) {
                    let (&instance,_)=ack.instances.iter().find(|(_,instance)|instance.graph==0xb97).unwrap();
                    let values=ack.instance_variables(instance).unwrap();
                    let number=|id|values.get(&id).and_then(|value|match value {
                        SV::Integer(value)=>Some(*value as f64),SV::Float(value)if value.is_finite()=>Some(*value),_=>None});
                    received_volleys.push(json!({"elapsed":elapsed,"last":last,"owner":ack.entity,
                        "instance":instance,"identity":ack.volley_identity(instance,0),
                        "payload":format!("{:?}",ack.state_payload(instance,0)),
                        "speed":number(6368),"gravity":number(7389)}));
                    native_samples.push(native_wire::sample(elapsed,last,ack,&[0xb97]));
                }
            }
        }
        if !grenade&&[50,100,160,220].contains(&elapsed) {
            let (sample,native,failures)=ana_marker_sample(elapsed,&state,ticket.conn,&wire,assets.graphs(),aim);
            marker.push(sample);native_samples.extend(native);errors.extend(failures);
        } else if grenade&&[90,100,110,125,150,200].contains(&elapsed) {
            let peer=state.rooms[&MATCH].members[&ticket.conn].peer.as_ref().unwrap();
            if let Some((last,ack))=peer.world.acknowledged_owner_script_chunk() {
                native_samples.push(native_wire::sample(elapsed,last,ack,&[0xb97]));
            }
        }
    }
    let suffix=if grenade {if cast{"grenade-cast"}else{"grenade-control"}}else{"nano-markers"};
    native_wire::write(root,&format!("ana-{suffix}-native-inputs.json"),&wire.receipts,&native_samples);
    json!({"scenario":suffix,"build":104319,"client_acceptance":false,"original_npcs":original,
        "target":target,"placement":placement,"inputs":inputs,"marker":marker,"errors":errors,
        "physical_flights":physical,"native_records":wire.records,"volley_samples":volley_samples,
        "received_owner_volleys":received_volleys,
        "authored_local_prediction":false,
        "native_packet_payloads":wire.packets})
}

#[test]
#[ignore="requires prepared104319 Ana and real owner H0/H1 datagrams"]
fn prepared_ana_nano_marker_consumer_uses_received_availability_and_target_filters() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let report=ana_presentation_trial(&root,false,false);
    super::projectile_motion::save_report("ana-nano-marker-consumer.json",&report);
    assert!(report["errors"].as_array().unwrap().is_empty(),"Ana marker inputs unavailable: {}",report["errors"]);
    let samples=report["marker"].as_array().unwrap();assert_eq!(samples.len(),4);
    for (sample,ready) in samples.iter().zip([false,true,false,true]) {
        assert_eq!(sample["marker_ready"],ready,"Ana native marker gate mismatch: {sample}");
        assert!(sample["targets"].as_array().unwrap().iter().any(|target|
            target["target"]==report["target"]&&target["filter"]=="Ok(true)"),
            "the aimed natural ally must pass its full authored target predicate: {sample}");
        assert!(sample["targets"].as_array().unwrap().iter().filter(|target|target["team"]==1)
            .all(|target|target["filter"]=="Ok(false)"),"Nano cannot mark hostile NPCs: {sample}");
    }
}

#[test]
#[ignore="requires prepared104319 Ana grenade input, predicted confirmation and native H1"]
fn prepared_ana_grenade_native_prediction_has_its_real_flight_and_owner_inputs() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let control=ana_presentation_trial(&root,true,false);
    let cast=ana_presentation_trial(&root,true,true);
    let report=json!({"control":control,"cast":cast});
    super::projectile_motion::save_report("ana-grenade-native-prediction.json",&report);
    assert!(report["control"]["physical_flights"].as_array().unwrap().is_empty());
    assert!(!report["cast"]["physical_flights"].as_array().unwrap().is_empty(),"real E produced no grenade flight");
    let records=report["cast"]["native_records"].as_array().unwrap();
    let aliases:BTreeSet<_>=records.iter().filter(|record|record["definition"]==0x1426&&record["operation"]==1)
        .map(|record|record["entity"].as_u64().unwrap()).collect();
    assert!(!aliases.is_empty(),"grenade requires its native1426 prediction confirmation");
    assert!(records.iter().flat_map(|record|record["launches"].as_array().unwrap()).any(|launch|
        launch[0].as_u64().is_some_and(|alias|aliases.contains(&alias))),
        "the confirmed grenade requires the native source launch; a hidden Create alone cannot render it");
    assert!(!report["cast"]["received_owner_volleys"].as_array().unwrap().is_empty(),
        "the grenade's transient authored volley must reach the native owner before claiming its visual inputs");
    for volley in report["cast"]["received_owner_volleys"].as_array().unwrap() {
        assert!(volley["identity"].as_array().is_some_and(|identity|identity[0]==1),
            "the received grenade needs the fresh native volley counter: {volley}");
        assert!(volley["speed"].as_f64().is_some_and(|speed|speed>0.)
            &&volley["gravity"].as_f64().is_some_and(|gravity|gravity>=0.),
            "the native projectile providers need finite numeric inputs: {volley}");
    }
}

#[derive(Default)]
pub(super) struct GrenadeObservations {
    native:[bool;2],
    acknowledged:[bool;2],
    inside:Option<[f64;2]>,
    after:Option<[f64;2]>,
    samples:Vec<Json>,
}
impl GrenadeObservations {
    pub(super) fn capture(&mut self,elapsed:u32,frame:u32,
        room:&mut crate::game_combat::RoomSimulation,ally:u32,enemy:u32) {
        for (index,(wire,graph,variable)) in [(ally,0xb99,8203),(enemy,0xc72,8202)].into_iter().enumerate() {
            let snapshot=room.enemy_projections().unwrap().find(|p|p.snapshot.entity==wire);
            let active=snapshot.as_ref().is_some_and(|p|p.snapshot.instances.values()
                .any(|i|i.graph==graph&&i.states.get(&2).is_some_and(|s|s.active)));
            self.native[index]|=active;
            if elapsed%10==0 {
                let vars=snapshot.as_ref().map(|p|p.snapshot.effective_entity_variables());
                let modifier=room.actor_combat_modifiers(wire).3;
                self.samples.push(json!({"frame":elapsed,"entity":wire,"graph":graph,"active":active,
                    "variable":vars.as_ref().and_then(|v|v.get(&variable)).map(|v|format!("{v:?}")),
                    "incoming_heal":modifier,
                    "diagnostics":snapshot.as_ref().map(|p|format!("{:?}",p.snapshot.diagnostics))}));
            }
        }
        if matches!(elapsed,150|360) {
            let mut wound=RoomScriptRequests::default();
            let spatial=room.spatial_frame().unwrap();
            for wire in [ally,enemy] {assert!(wound.queue_health(&spatial,wire,-50.));}
            room.settle_test_script_requests(enemy,wound.take(),frame).unwrap();
            let before=room.body_healths().unwrap();
            let mut heal=RoomScriptRequests::default();
            for wire in [ally,enemy] {assert!(heal.queue_health(&spatial,wire,25.));}
            room.settle_test_script_requests(enemy,heal.take(),frame).unwrap();
            let after=room.body_healths().unwrap();
            let measured=[after[&ally]-before[&ally],after[&enemy]-before[&enemy]];
            if elapsed==150 {self.inside=Some(measured);} else {self.after=Some(measured);}
        }
    }
    pub(super) fn read(&mut self,world:&crate::game_replication::WorldDelivery,ally:u32,enemy:u32) {
        for (index,(wire,graph)) in [(ally,0xb99),(enemy,0xc72)].into_iter().enumerate() {
            self.acknowledged[index]|=world.acknowledged_scene_script(wire)
                .is_some_and(|s|s.graph_has_active_state(graph,2));
        }
    }
    pub(super) fn result(&self)->Json {
        json!({"native":self.native,"acknowledged":self.acknowledged,
            "inside_healing":self.inside,"after_healing":self.after,"samples":self.samples})
    }
}

#[test]
#[ignore="requires build104319 Ana effects and the prepared Practice Range"]
fn prepared_ana_grenade_delivers_recipient_effects_and_restores_healing_at_expiry() {
    let contract:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/ana-grenade-recipient-presentation-v1.json")).unwrap();
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero=assets.heroes().find_hero("Ana").unwrap().guid;
    let result=trial_with_pitch(&assets,&schemas,hero,"Ana","grenade",16,4800);
    let data=&result["ana_grenade"];
    std::fs::write(root.parent().unwrap().join("ana-grenade-recipient.json"),
        serde_json::to_vec_pretty(&result).unwrap()).unwrap();
    eprintln!("Ana grenade native{} acknowledged{} during{} after{}",
        data["native"],data["acknowledged"],data["inside_healing"],data["after_healing"]);
    assert!(result["projectiles"].as_u64().unwrap()>0);
    assert_eq!(data["native"],json!([true,true]),"the authored recipient effect never started");
    assert_eq!(data["acknowledged"],json!([true,true]),"the recipient effects did not reach the observer");
    let inside=data["inside_healing"].as_array().unwrap();
    for (index,key) in ["ally","enemy"].into_iter().enumerate() {
        assert!((inside[index].as_f64().unwrap()-contract[key]["during_healing"].as_f64().unwrap()).abs()<0.01,
            "healing was missing, unblocked or amplified twice: {inside:?}");
    }
    assert_eq!(data["after_healing"],json!([25.,25.]));
    let late:Vec<_>=data["samples"].as_array().unwrap().iter()
        .filter(|s|s["frame"].as_u64().unwrap()>=360).collect();
    assert!(!late.is_empty()&&late.iter().all(|s|s["active"]==false&&s["incoming_heal"]==1.));
}

const NANO_CASTS:[u32;3]=[85,900,1715];
#[derive(Default)]
pub(super) struct NanoObservations {
    native:[Option<(u16,u64)>;3],
    acknowledged:[Option<(u32,i64,i64)>;3],
    voices:Vec<Json>,
    minimum_charge:[Option<f64>;3],
    samples:Vec<Json>,
}
impl NanoObservations {
    pub(super) fn capture(&mut self,elapsed:u32,room:&crate::game_combat::RoomSimulation) {
        let actor=room.player_body_by_owner(player_entity(0)).unwrap();
        let runtime=actor.runtime.as_ref().unwrap();
        let snapshot=runtime.snapshot().unwrap();
        let Some(instance)=snapshot.instances.values().find(|i|i.graph==0xb9e) else {return;};
        let state=instance.states.get(&7);
        for (ordinal,cast) in NANO_CASTS.into_iter().enumerate() {
            if !(cast..cast+60).contains(&elapsed) {continue;}
            self.minimum_charge[ordinal]=Some(self.minimum_charge[ordinal].unwrap_or(100.).min(runtime.ult_charge_percent()));
            if let Some(state)=state.filter(|s|s.active) {
                self.native[ordinal].get_or_insert((state.activation,state.start_ms));
            }
            if elapsed%5==0 {
                self.samples.push(json!({"frame":elapsed,"cast":ordinal,"active":state.is_some_and(|s|s.active),
                    "activation":state.map(|s|s.activation),"start":state.map(|s|s.start_ms),
                    "charge":runtime.ult_charge_percent(),"diagnostics":format!("{:?}",snapshot.diagnostics)}));
            }
        }
    }
    pub(super) fn read_owner(&mut self,elapsed:u32,world:&crate::game_replication::WorldDelivery) {
        use crate::script_wire::Value as V;
        let Some(base)=world.acknowledged_owner_script() else{return;};
        let Some((id,_))=base.instances.iter().find(|(_,i)|i.graph==0xb9e) else{return;};
        let Some(payload)=base.state_payload(*id,7) else{return;};
        let integer=|key|payload.get(key).and_then(|v|if let V::Integer(n)=v{Some(*n)}else{None});
        if !base.graph_has_active_state(0xb9e,7) {return;}
        for (ordinal,cast) in NANO_CASTS.into_iter().enumerate() {
            if (cast..cast+60).contains(&elapsed) {
                if let (Some(counter),Some(time))=(integer("counter"),integer("time")) {
                    self.acknowledged[ordinal].get_or_insert((elapsed,counter,time));
                }
            }
        }
    }
    pub(super) fn read_voice(&mut self,elapsed:u32,schemas:&Schemas,packet:&Packet) {
        use crate::jam_codec::Value as V;
        for message in messages(schemas,packet) {
            if message.message.id!=27500 {continue;}
            let fields=&message.message.fields;
            let number=|key|fields.get(&key).and_then(|v|if let V::Unsigned(n)=v{Some(*n)}else{None});
            let stimulus=number(0x88);
            if !stimulus.is_some_and(|s|matches!(s,0x0ee0_0000_0000_0678|0x0ee0_0000_0000_05f6)) {continue;}
            self.voices.push(json!({"frame":elapsed,"stimulus":stimulus,"line":number(0x90)}));
        }
    }
    pub(super) fn result(&self)->Json {
        json!({"native":self.native,"acknowledged":self.acknowledged,"voices":self.voices,
            "minimum_charge":self.minimum_charge,"samples":self.samples})
    }
}
#[test]
#[ignore="requires the prepared104319 Ana, friendly targets and full voice catalog"]
fn prepared_ana_three_nanos_deliver_fresh_cast_gesture_and_reliable_voice() {
    let contract:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/ana-nano-presentation-cycles-v1.json")).unwrap();
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero=assets.heroes().find_hero("Ana").unwrap().guid;
    let result=trial(&assets,&schemas,hero,"Ana","nano",32);
    let data=&result["ana_nano"];
    std::fs::write(root.parent().unwrap().join("ana-nano-presentation.json"),
        serde_json::to_vec_pretty(&result).unwrap()).unwrap();
    eprintln!("Nano native{} acknowledged{} voices{} charges{}",data["native"],
        data["acknowledged"],data["voices"],data["minimum_charge"]);
    for (index,cast) in NANO_CASTS.into_iter().enumerate() {
        let native=data["native"][index].as_array().expect("cast did not start the authored gesture");
        assert_eq!(native[0],contract["activation_counters"][index]);
        let ack=data["acknowledged"][index].as_array().expect("cast gesture was not acknowledged");
        assert_eq!(ack[1],contract["activation_counters"][index]);
        assert!(ack[2].as_i64().unwrap()>=0&&ack[2].as_i64().unwrap()<1000,
            "cast started from a stale animation seek: {ack:?}");
        assert!(data["minimum_charge"][index].as_f64().unwrap()<1.);
        assert!(data["voices"].as_array().unwrap().iter().any(|v|
            v["frame"].as_u64().is_some_and(|frame|(u64::from(cast)..u64::from(cast)+100).contains(&frame))),
            "cast{index} had no reliable authored Nano voice");
    }
}

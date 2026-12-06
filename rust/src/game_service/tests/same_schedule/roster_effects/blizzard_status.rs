//! A Blizzard cast must reach native cold accumulation and its recipient freeze.
use super::*;
const STATUS_SAMPLE_EVERY:u32=SEND_EVERY;
#[derive(Default)]
pub(super) struct Observations {samples:Vec<Json>,owner_received:Vec<Json>,outside:Option<u32>,fixture:Vec<Json>,launches:Vec<Json>,seen_launches:BTreeSet<(u32,u32)>,projectile_definitions:BTreeMap<u32,u32>,last_lifecycle:BTreeMap<u32,(bool,f64)>}
impl Observations {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn warmup_native_shooter(&mut self,state:&mut State,server:&UdpSocket,client:&mut Client,
        schemas:&Schemas,setup:&mut startup::Startup,mask:u32,scenario:&str)->u32 {
        // A one-off launch can be the end of a firing lifecycle. Require
        // separate, definition-backed projectiles on three native ShotRecord frames.
        let mut launches:BTreeMap<u32,BTreeMap<u32,(u32,u32,u32)>>=BTreeMap::new();
        let mut selected=None;let mut used=0;
        for elapsed in 1..=600u32 {
            let now=setup.now+Duration::from_micros(u64::from(elapsed)*u64::from(RETAIL_QUANTA));
            let frame=setup.tick+elapsed;
            client.send(ACK,command_batch_with_pitch(frame,1,-16384,0,0,false));
            startup::receive_request(state,server,now);while state.advance_input(now).unwrap(){}
            let before=state.clock.frame();state.tick(server,now,0).unwrap();let current=state.clock.frame();used=elapsed;
            if current/SEND_EVERY!=before/SEND_EVERY {
                let packet=client.receive();assert!(client.window.accept(packet.seq));
                let records=world_records(schemas,&packet);
                for record in &records {
                    if let Some(definition)=record.definition {
                        self.projectile_definitions.insert(record.entity,definition);
                    }
                }
                for record in &records {
                    for &(launch,native_frame) in &record.launched_projectile_frames {
                        launches.entry(record.entity).or_default().entry(launch).or_insert((elapsed,record.packet_frame,native_frame));
                    }
                }
            }
            let sim=state.rooms[&MATCH].world.as_ref().unwrap().scene.simulation();
            selected=sim.bodies().unwrap().filter(|bot|!bot.dead&&bot.spawn.team==1&&!bot.spawn.placement_graphs.is_empty())
                .filter_map(|bot|{
                    let events=launches.get(&bot.entity)?;
                    let frames:BTreeSet<_>=events.iter().filter_map(|(&launch,&(_,packet_frame,native_frame))|
                        (crate::game_replication::WorldDelivery::is_server_projectile_copy(launch)
                            &&self.projectile_definitions.contains_key(&launch)
                            &&native_frame>=setup.tick&&native_frame<=packet_frame).then_some(native_frame)).collect();
                    (frames.len()>=3).then_some((frames.len(),bot.entity))
                }).max_by_key(|&(count,entity)|(count,std::cmp::Reverse(entity))).map(|(_,entity)|entity);
            if selected.is_some(){break;}
        }
        setup.tick=state.clock.frame();setup.now+=Duration::from_micros(u64::from(used)*u64::from(RETAIL_QUANTA));
        let sim=state.rooms[&MATCH].world.as_ref().unwrap().scene.simulation();
        let actors:Vec<_>=sim.bodies().unwrap().filter_map(|bot|{
            let events=launches.get(&bot.entity)?;
            let evidence:Vec<_>=events.iter().map(|(&launch,&(frame,packet_frame,native_frame))|
                json!({"launch":launch,"first_seen_frame":frame,"packet_frame":packet_frame,"native_frame":native_frame,
                    "definition":self.projectile_definitions.get(&launch),
                    "server_projectile_copy":crate::game_replication::WorldDelivery::is_server_projectile_copy(launch)})).collect();
            Some(json!({"actor":bot.entity,"team":bot.spawn.team,"hero":bot.spawn.hero,"body":bot.spawn.body,
                "placement_graphs":bot.spawn.placement_graphs,"position":bot.position,"yaw":bot.yaw,
                "native_launches":events.len(),"launch_evidence":evidence,"alive":!bot.dead}))
        }).collect();
        let proof=json!({"scope":"actual neutral input and native map AI; no manual shots or attack flags",
            "scenario":scenario,"required_unique_launch_frames":3,"warmup_frames":used,"selected_hostile_actor":selected,"actors":actors});
        super::projectile_motion::save_report(&format!("blizzard-{scenario}-warmup-{mask}.json"),&proof);
        self.fixture.push(proof);
        for (&actor,events) in &launches {self.seen_launches.extend(events.keys().map(|&event|(actor,event)));}
        selected.expect("fixture prerequisite: no living hostile authored AI emitted three definition-backed native launches on distinct frames within600 neutral warmup frames; inventory saved")
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_recovery_fixture(&mut self,scene:&mut crate::scene_assets::PreparedScene,tick:u32,
        enemy:u32,ally:u32,hero:u64,mask:u32,patrol:bool)->([f64;3],i16) {
        let native_before=(!patrol).then(||native_npc_layout(scene));
        let layout_name=format!("blizzard-{}-layout-{mask}.json",if patrol{"firing"}else{"native-firing"});
        let (at,native_yaw,height,radius)={let (sim,queries)=scene.bot_simulation();
            let bot=sim.bodies().unwrap().find(|bot|bot.entity==enemy&&!bot.dead).expect("observed shooter remains alive");
            let pose=queries.target(bot);(bot.position,bot.yaw,pose.height,pose.radius)};
        // Patrol steering turns the actor toward its goal. Keep the observed
        // firing direction instead of selecting an unrelated clear compass lane.
        let enemy_goal=if patrol{grounded_patrol_goal(scene,at,height,radius,native_yaw.round_ties_even() as i32,5.)}else{Some(at)};
        self.fixture.push(json!({"actor":enemy,"role":"enemy","position":at,"native_yaw":native_yaw,
            "goal":enemy_goal,"synthetic_walk_speed":patrol.then_some(0.5),"native_position_preserved":true,
            "patrol_follows_native_yaw":patrol,"configured_tick":tick}));
        super::projectile_motion::save_report(&layout_name,&json!({"fixture":self.fixture}));
        let enemy_goal=enemy_goal.expect("fixture prerequisite: observed shooter's native forward has no grounded, clear5m patrol lane; layout saved");
        let id=scene.simulation().player_body_by_owner(player_entity(0)).unwrap().id;
        let template=scene.simulation().player_body(id).unwrap().body_template;
        let mut caster=None;
        for distance in [4.,5.,6.] {
            for sector in 0..32 {
                let candidate_yaw=i32::from((sector*2048) as i16);
                let direction=crate::game_hitscan::direction_for_angles(candidate_yaw,0);
                let point=[at[0]+direction[0]*distance,at[1]+3.,at[2]+direction[2]*distance];
                let Some(floor)=scene.bot_simulation().1.combat_wall(point,[0.,-1.,0.],6.).unwrap() else{continue;};
                let floor_y=point[1]-floor.distance;
                if floor.normal[1]<0.9||(floor_y-at[1]).abs()>0.6 {continue;}
                let position=[point[0],floor_y,point[2]];
                let yaw=crate::facing::angles([at[0]-position[0],0.,at[2]-position[2]]).unwrap()[0];
                let Ok(mover)=scene.player_spawn_mover_at(template,0,position,yaw) else{continue;};
                let Some(eye)=crate::game_combat::script_eye_position(hero,&mover)else{continue;};
                let target=[at[0],at[1]+height*0.5,at[2]];
                let delta: [f64;3]=std::array::from_fn(|axis|target[axis]-eye[axis]);
                let length=delta[0].hypot(delta[1]).hypot(delta[2]);
                if scene.bot_simulation().1.combat_wall(eye,delta.map(|v|v/length),length).unwrap().is_some(){continue;}
                let visible=(0..=10).all(|step|{
                    let fraction=f64::from(step)/10.;
                    let target: [f64;3]=std::array::from_fn(|axis|at[axis]+(enemy_goal[axis]-at[axis])*fraction
                        +if axis==1{height*0.5}else{0.});
                    let delta: [f64;3]=std::array::from_fn(|axis|target[axis]-eye[axis]);
                    let length=delta[0].hypot(delta[1]).hypot(delta[2]);
                    scene.bot_simulation().1.combat_wall(eye,delta.map(|v|v/length),length).unwrap().is_none()
                });
                if !visible{continue;}
                // Clear the approach at fixture margins, in addition to its
                // real downward ground probe and measured eye-to-target ray.
                let lane=crate::game_hitscan::direction_for_angles(yaw,0);
                let clear=[-0.5,0.,0.5].into_iter().all(|side|[0.2,1.2].into_iter().all(|height|{
                    let from=[position[0]+lane[2]*side,position[1]+height,position[2]-lane[0]*side];
                    scene.bot_simulation().1.combat_wall(from,lane,distance-0.8).unwrap().is_none()}));
                if !clear{continue;}
                caster=Some((position,yaw,mover));break;
            }
            if caster.is_some(){break;}
        }
        self.fixture.push(json!({"role":"caster","grounded_position":caster.as_ref().map(|(at,_,_)|*at),
            "yaw":caster.as_ref().map(|(_,yaw,_)|*yaw),"line_of_sight_checked_along_patrol":patrol,"native_shooter_line_of_sight_checked":true}));
        super::projectile_motion::save_report(&layout_name,&json!({"fixture":self.fixture}));
        let (position,yaw,mover)=caster.expect("fixture prerequisite: no grounded, flat caster point with clear LoS along the shooter's native forward; layout saved");
        scene.simulation_mut().player_body_mut(id).unwrap().mover=mover;
        if !patrol {
            // Native firing can depend on the other actors' authored poses and
            // routes. Only the actual player caster is repositioned in this case.
            let native_after=native_npc_layout(scene);
            self.fixture.push(json!({"role":"native_npc_preservation","before":native_before,"after":native_after}));
            super::projectile_motion::save_report(&layout_name,&json!({"fixture":self.fixture}));
            assert_eq!(native_before.as_ref().unwrap(),&native_after,"firing fixture must preserve every native NPC position, yaw and route; layout saved");
            return (position,yaw as i16);
        }
        scene.simulation_mut().body_mut(enemy).unwrap().fixture_patrol_goal(tick,enemy_goal,0.5);
        let forward=crate::game_hitscan::direction_for_angles(yaw,0);
        let mut ally_setup=None;
        for side in [3.,-3.,2.,-2.] {
            let probe=[position[0]+forward[2]*side,position[1]+2.,position[2]-forward[0]*side];
            let Some(floor)=scene.bot_simulation().1.combat_wall(probe,[0.,-1.,0.],4.).unwrap()else{continue;};
            let ground=probe[1]-floor.distance;
            if floor.normal[1]<0.9||(ground-at[1]).abs()>0.6 {continue;}
            let point=[probe[0],ground,probe[2]];
            let dims={let (sim,queries)=scene.bot_simulation();let bot=sim.bodies().unwrap().find(|bot|bot.entity==ally).unwrap();queries.target(bot)};
            if let Some(goal)=flat_patrol_goal(scene,point,dims.height,dims.radius,5.) {ally_setup=Some((point,goal));break;}
        }
        self.fixture.push(json!({"actor":ally,"role":"ally_candidate","grounded_patrol":ally_setup}));
        super::projectile_motion::save_report(&layout_name,&json!({"fixture":self.fixture}));
        let (ally_at,ally_goal)=ally_setup.expect("fixture prerequisite: no grounded allied movement control away from shooter; layout saved");
        {let bot=scene.simulation_mut().body_mut(ally).unwrap();bot.position=ally_at;bot.fixture_patrol_goal(tick,ally_goal,0.5);}
        let outside=scene.simulation().bodies().unwrap().find(|bot|!bot.dead&&bot.entity!=enemy&&bot.spawn.team==1
            &&!bot.spawn.route.is_empty()&&planar_distance(bot.position,at)>15.
            &&bot.spawn.route.iter().all(|&point|planar_distance(point,at)>15.)).map(|bot|bot.entity);
        self.fixture.push(json!({"role":"outside_candidate","actor":outside}));
        super::projectile_motion::save_report(&layout_name,&json!({"fixture":self.fixture}));
        let outside=outside.expect("fixture prerequisite: no native hostile patrol whose complete route stays outside the field; layout saved");
        self.outside=Some(outside);
        self.fixture.push(json!({"actor":ally,"role":"ally","position":ally_at,"goal":ally_goal,"synthetic_walk_speed":0.5}));
        let bot=scene.simulation().bodies().unwrap().find(|bot|bot.entity==outside).unwrap();
        self.fixture.push(json!({"actor":outside,"role":"outside","position":bot.position,"route":bot.spawn.route,"native_patrol_preserved":true}));
        super::projectile_motion::save_report(&layout_name,&json!({"fixture":self.fixture}));
        (position,yaw as i16)
    }
    pub(super) fn read(&mut self,elapsed:u32,record:&crate::game_service::tests::harness::WorldRecord) {
        if let Some(definition)=record.definition {self.projectile_definitions.insert(record.entity,definition);}
        for &(launch,native_frame) in &record.launched_projectile_frames {
            if self.seen_launches.insert((record.entity,launch)) {
                self.launches.push(json!({"frame":elapsed,"actor":record.entity,"launch":launch,
                    "packet_frame":record.packet_frame,"native_frame":native_frame}));
            }
        }
    }

    pub(super) fn capture(&mut self,elapsed:u32,tick:u32,sim:&crate::game_combat::RoomSimulation,enemy:u32,ally:u32) {
        if elapsed%STATUS_SAMPLE_EVERY!=0{return;}
        let healths=sim.body_healths().unwrap();
        let recipients:Vec<_>=[Some(enemy),Some(ally),self.outside].into_iter().flatten().map(|entity| {
            let body=sim.bodies().unwrap().find(|b|b.entity==entity);
            let health=healths.get(&entity).copied();
            if let Some((bot,health))=body.zip(health) {
                self.last_lifecycle.insert(entity,(bot.dead,health));
            }
            let previous=self.last_lifecycle.get(&entity).copied();
            let alive=body.is_some_and(|b|!b.dead)&&health.is_some_and(|hp|hp>0.);
            let dead=body.map(|b|b.dead).or_else(||previous.map(|(dead,_)|dead));
            let lifecycle=if body.is_some(){if alive{"alive"}else{"dead"}}
                else if dead==Some(true){"retired_after_observed_death"}else{"unexplained_absence"};
            let (stopped,snapshot)=sim.stock_bot_diagnostic_snapshot_for_test(entity).unwrap_or((false,None));
            let Some(snapshot)=snapshot else {
                return json!({"actor":entity,"ally":entity==ally,"outside":self.outside==Some(entity),
                    "script_stopped":stopped,"script_snapshot_missing":true,"cold":null,"frozen":null,
                    "alive":alive,"dead":dead,"health":health,"body_present":body.is_some(),"lifecycle":lifecycle,
                    "last_known_health":previous.map(|(_,hp)|hp),
                    "position":body.map(|b|b.position),"velocity":body.map(|b|b.velocity),
                    "diagnostics":"no VM snapshot; see script_stopped and preserved server log"});
            };
            let globals=snapshot.effective_entity_variables();
            let status:Vec<_>=snapshot.instances.iter().filter(|(_,i)|matches!(i.graph,0xb77|0x5e7|0x224e)).map(|(&id,i)| {
                let vars:Vec<_>=[27,40,41,392,499,2427,6074,10386,10409,215,567,6604,8440,2547,888,1903,27561,27606].into_iter().map(|v|
                    json!({"variable":v,"value":format!("{:?}",snapshot.resolved_bindings.get(&(id,v)).or_else(||i.variables.get(&v)))})).collect();
                json!({"instance":id,"graph":i.graph,"variables":vars,"active":i.states.iter().filter(|(_,s)|s.active)
                    .map(|(raw,s)|json!({"raw":raw,"kind":format!("{:?}",s.kind)})).collect::<Vec<_>>()})
            }).collect();
            let native_values:Vec<_>=[2427,6074,6604,8440,9161,2547,23186,888,2575,7539].into_iter().map(|v|
                json!({"variable":v,"value":format!("{:?}",globals.get(&v))})).collect();
            let cold=globals.get(&2427).and_then(|v|match v {crate::script_wire::Value::Float(n)=>Some(*n),crate::script_wire::Value::Integer(n)=>Some(*n as f64),_=>None}).unwrap_or(0.);
            // Native05E7:23 passes freeze identifier0E34 to224E parameter6BD6.
            // The generic control graph owns entity stack888 at raw6. Variables
            //6604/8440 are independent exclusion gates (also used by barriers).
            let frozen=globals.get(&888).is_some_and(crate::script_expr::truthy)
                &&snapshot.instances.iter().any(|(&id,i)|i.graph==0x224e
                    &&i.states.get(&6).is_some_and(|state|state.active)
                    &&matches!(snapshot.resolved_bindings.get(&(id,27606)).or_else(||i.variables.get(&27606)),
                        Some(crate::script_wire::Value::Asset(0x0d80_0000_0000_0e34))));
            json!({"actor":snapshot.entity,"ally":snapshot.entity==ally,"outside":self.outside==Some(snapshot.entity),"cold":cold,"frozen":frozen,
                "script_stopped":stopped,"script_snapshot_missing":false,
                "alive":alive,"dead":dead,"health":health,"body_present":body.is_some(),"lifecycle":lifecycle,
                "last_known_health":previous.map(|(_,hp)|hp),
                "raw_throttles":body.map(|b|b.movement(tick).throttles),"effective_throttles":body.map(|b|b.fixture_effective_throttles(tick)),
                "patrol_active":body.is_some_and(|b|b.patrol_active()),
                "host_stunned":body.is_some_and(|b|b.is_stunned(tick)),"position":body.map(|b|b.position),"velocity":body.map(|b|b.velocity),
                "status":status,"globals":native_values,"diagnostics":format!("{:?}",snapshot.diagnostics)})
        }).collect();
        let fields:Vec<_>=sim.scripted_projectile_positions().filter_map(|(actor,_,_,at)|{
            let snap=sim.room_entity_script_snapshot_for_test(actor)?;
            let instance=snap.instances.values().find(|i|i.graph==0x65e)?;
            Some(json!({"actor":actor,"position":at,"active_nodes":instance.states.iter().filter(|(_,s)|s.active)
                .map(|(raw,s)|json!({"raw":raw,"kind":format!("{:?}",s.kind)})).collect::<Vec<_>>(),
                "diagnostics":format!("{:?}",snap.diagnostics)}))
        }).collect();
        self.samples.push(json!({"frame":elapsed,"tick":tick,"recipients":recipients,"fields":fields}));
    }
    pub(super) fn acknowledged(&mut self,elapsed:u32,world:&crate::game_replication::WorldDelivery,enemy:u32) {
        if let Some(snapshot)=world.acknowledged_scene_script(enemy) {
            let globals=snapshot.entity_variables();
            self.owner_received.push(json!({"frame":elapsed,"actor":enemy,"native_cold":format!("{:?}",globals.get(&2427)),
                "native_control_stack":format!("{:?}",globals.get(&888)),"graphs":snapshot.instances.values().map(|i|i.graph).collect::<Vec<_>>()}));
        }
    }
    pub(super) fn result(mut self)->Json {
        let origin=self.samples.first().and_then(|sample|sample["tick"].as_u64()?.checked_sub(sample["frame"].as_u64()?));
        for launch in &mut self.launches {
            let entity=launch["launch"].as_u64().unwrap() as u32;
            let native=launch["native_frame"].as_u64().unwrap();
            let packet=launch["packet_frame"].as_u64().unwrap();
            let delivered=launch["frame"].as_u64().unwrap();
            launch["definition"]=json!(self.projectile_definitions.get(&entity));
            launch["native_elapsed"]=json!(origin.and_then(|base|native.checked_sub(base)));
            launch["clock_valid"]=json!(native>=u64::from(FIRST_TICK)&&native<=packet
                &&origin.and_then(|base|base.checked_add(delivered))==Some(packet));
        }
        json!({"samples":self.samples,"owner_received":self.owner_received,"fixture":self.fixture,"launches":self.launches,
            "frame_origin":origin,"status_sample_every":STATUS_SAMPLE_EVERY})
    }
}

fn native_npc_layout(scene:&crate::scene_assets::PreparedScene)->Json {
    json!(scene.simulation().bodies().unwrap().map(|bot|json!({"actor":bot.entity,"team":bot.spawn.team,
        "position":bot.position,"yaw":bot.yaw,"spawn_position":bot.spawn.position,"spawn_yaw":bot.spawn.yaw,
        "route":bot.spawn.route,"placement_graphs":bot.spawn.placement_graphs})).collect::<Vec<_>>())
}
fn planar_distance(a:[f64;3],b:[f64;3])->f64 {(a[0]-b[0]).hypot(a[2]-b[2])}
fn grounded_patrol_goal(scene:&mut crate::scene_assets::PreparedScene,anchor:[f64;3],height:f64,radius:f64,yaw:i32,reach:f64)->Option<[f64;3]> {
    let dir=crate::game_hitscan::direction_for_angles(yaw,0);
    let clear=[-radius,0.,radius].into_iter().all(|side|[0.2,height*0.5,height].into_iter().all(|up|{
        let origin=[anchor[0]+dir[2]*side,anchor[1]+up,anchor[2]-dir[0]*side];
        scene.bot_simulation().1.combat_wall(origin,dir,reach).unwrap().is_none()}));
    if !clear{return None;}
    let grounded=(0..=10).all(|step|{
        let point=crate::static_ray::along(anchor,dir,reach*f64::from(step)/10.);
        scene.bot_simulation().1.combat_wall([point[0],point[1]+0.9,point[2]],[0.,-1.,0.],1.3).unwrap()
            .is_some_and(|hit|hit.normal[1]>0.9&&(hit.distance-0.9).abs()<0.2)});
    grounded.then(||crate::static_ray::along(anchor,dir,reach))
}
fn flat_patrol_goal(scene:&mut crate::scene_assets::PreparedScene,anchor:[f64;3],height:f64,radius:f64,reach:f64)->Option<[f64;3]> {
    (0..32).find_map(|sector|grounded_patrol_goal(scene,anchor,height,radius,i32::from((sector*2048) as i16),reach))
}

#[test]
#[ignore="requires104319 real Blizzard cast/contact plus cold,freeze and unaffected ally control"]
fn prepared_blizzard_real_cast_accumulates_cold_and_freezes_recipient() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero=assets.heroes().find_hero("Mei").unwrap().guid;
    let control=trial_with_pitch(&assets,&schemas,hero,"Mei","blizzard_cold",0,4800);
    let cast=trial_with_pitch(&assets,&schemas,hero,"Mei","blizzard_cold",32,4800);
    let report=json!({"window":"430 frames; native0.04 cold increments reach0.98 at369-381 and attempt freeze at384 in preserved candidate8", "control":control,"cast":cast});
    super::projectile_motion::save_report("blizzard-cold-production.json",&report);
    let recipients=|kind:&str|report[kind]["blizzard_status"]["samples"].as_array().unwrap().iter()
        .flat_map(|s|s["recipients"].as_array().unwrap()).filter(|r|r["ally"]==false).collect::<Vec<_>>();
    let enemies=recipients("cast");let controls=recipients("control");
    let stopped:Vec<_>=report["cast"]["blizzard_status"]["samples"].as_array().unwrap().iter().flat_map(|sample|
        sample["recipients"].as_array().unwrap().iter().filter(|r|r["script_stopped"]==true||r["script_snapshot_missing"]==true)
            .map(move|r|json!({"frame":sample["frame"],"actor":r["actor"],"diagnostics":r["diagnostics"]}))).take(8).collect();
    assert!(stopped.is_empty(),"native freeze recipient lifecycle stopped; full cold report saved: {stopped:?}");
    assert!(!report["cast"]["blizzard_status"]["owner_received"].as_array().unwrap().is_empty(),"the client ACK observation schedule must actually contain samples");
    assert!(report["cast"]["charge_spent"].as_f64().is_some_and(|spent|spent>90.),"realQ must spend charge");
    assert!(report["cast"]["enemy_health_lost"].as_f64().unwrap()>report["control"]["enemy_health_lost"].as_f64().unwrap()+10.,"real field must damage");
    assert!(enemies.iter().any(|r|r["cold"].as_f64().is_some_and(|cold|cold>0.)),"recipient cold must accumulate before claiming freeze");
    assert!(enemies.iter().any(|r|r["frozen"]==true),"native cold threshold must enter frozen recipient status");
    let first_frozen=report["cast"]["blizzard_status"]["samples"].as_array().unwrap().iter().find(|s|s["recipients"].as_array().unwrap().iter().any(|r|r["ally"]==false&&r["frozen"]==true)).unwrap()["frame"].as_u64().unwrap();
    assert!(report["cast"]["blizzard_status"]["samples"].as_array().unwrap().iter().filter(|s|s["frame"].as_u64().unwrap()<first_frozen)
        .flat_map(|s|s["recipients"].as_array().unwrap()).filter(|r|r["ally"]==false).any(|r|r["cold"].as_f64().is_some_and(|cold|cold>0.&&cold<1.)),
        "native cold must visibly accumulate below its threshold before entering frozen status");
    assert!(!controls.iter().any(|r|r["cold"].as_f64().is_some_and(|cold|cold>0.)||r["frozen"]==true),"no-cast control cannot freeze");
    assert!(report["cast"]["blizzard_status"]["samples"].as_array().unwrap().iter().flat_map(|s|s["recipients"].as_array().unwrap())
        .filter(|r|r["ally"]==true).all(|r|r["frozen"]!=true),"friendly recipient must remain unfrozen");
}


#[test]
#[ignore="requires104319 actual Blizzard, moving/firing recipients and authored freeze expiry"]
fn prepared_blizzard_freeze_suppresses_active_npc_inputs_and_recovers_after_expiry() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero=assets.heroes().find_hero("Mei").unwrap().guid;
    let control=trial_with_pitch(&assets,&schemas,hero,"Mei","blizzard_recovery",0,4800);
    let cast=trial_with_pitch(&assets,&schemas,hero,"Mei","blizzard_recovery",32,4800);
    let firing_control=trial_with_pitch(&assets,&schemas,hero,"Mei","blizzard_firing",0,4800);
    let firing_cast=trial_with_pitch(&assets,&schemas,hero,"Mei","blizzard_firing",32,4800);
    let mut report=json!({"scope":"real authored cast; separate continuous patrol and unmodified native AI firing scenarios; no client rendering acceptance",
        "control":control,"cast":cast,"firing_control":firing_control,"firing_cast":firing_cast});
    let frozen_ticks:Vec<_>=report["firing_cast"]["blizzard_status"]["samples"].as_array().unwrap().iter()
        .filter(|sample|sample["recipients"].as_array().unwrap().iter().any(|r|r["ally"]==false&&r["outside"]==false&&r["frozen"]==true))
        .map(|sample|sample["tick"].as_u64().unwrap()).collect();
    report["native_shot_window"]=json!({"clock":"absolute native ShotRecord.frame compared with authoritative sample.tick",
        "first_frozen_tick":frozen_ticks.first(),"last_frozen_tick":frozen_ticks.last(),
        "forbidden_start_tick":frozen_ticks.first().and_then(|tick|tick.checked_add(1)),"forbidden_end_tick":frozen_ticks.last(),
        "basis":"exclude only the first snapshot's activation-frame ordering; include every later native frame through the last confirmed frozen snapshot",
        "status_sample_every":STATUS_SAMPLE_EVERY});
    super::projectile_motion::save_report("blizzard-input-recovery.json",&report);
    let samples=|kind:&str|report[kind]["blizzard_status"]["samples"].as_array().unwrap();
    fn enemy(sample:&Json)->Option<&Json> {sample["recipients"].as_array()?.iter().find(|r|r["ally"]==false&&r["outside"]==false)}
    let sample_clock_errors:Vec<_>=["control","cast","firing_control","firing_cast"].into_iter().flat_map(|kind|{
        let origin=report[kind]["blizzard_status"]["frame_origin"].as_u64();
        samples(kind).iter().filter(move|sample|sample["tick"].as_u64()!=origin
            .and_then(|base|sample["frame"].as_u64().and_then(|frame|base.checked_add(frame))))
            .map(move|sample|json!({"kind":kind,"frame":sample["frame"],"tick":sample["tick"]}))
    }).take(8).collect();
    assert!(sample_clock_errors.is_empty(),"status sample ticks must agree with each trial's room origin; full report saved: {sample_clock_errors:?}");
    let clock_errors:Vec<_>=["control","cast","firing_control","firing_cast"].into_iter().flat_map(|kind|
        report[kind]["blizzard_status"]["launches"].as_array().unwrap().iter().filter(|shot|shot["clock_valid"]!=true)
            .map(move|shot|json!({"kind":kind,"shot":shot}))).take(8).collect();
    assert!(clock_errors.is_empty(),"native shot frames must use the room base and never exceed their delivery packet; full report saved: {clock_errors:?}");
    let missing:Vec<_>=["control","cast","firing_control","firing_cast"].into_iter().flat_map(|kind|samples(kind).iter()
        .filter(|sample|!enemy(sample).is_some_and(|r|r["alive"]==true))
        .map(move|sample|json!({"kind":kind,"frame":sample["frame"],"recipient":enemy(sample)}))).collect();
    assert!(missing.is_empty(),"tested recipient must remain present and alive throughout freeze/recovery; full report saved: {missing:?}");
    let stopped:Vec<_>=["control","cast","firing_control","firing_cast"].into_iter().flat_map(|kind|samples(kind).iter().flat_map(move|sample|
        sample["recipients"].as_array().unwrap().iter().filter(|r|r["script_stopped"]==true
            ||(r["script_snapshot_missing"]==true&&(r["alive"]==true||r["dead"]!=true)))
            .map(move|r|json!({"kind":kind,"frame":sample["frame"],"actor":r["actor"],"alive":r["alive"],"dead":r["dead"],
                "health":r["health"],"lifecycle":r["lifecycle"],"script_stopped":r["script_stopped"],"diagnostics":r["diagnostics"]})))).take(8).collect();
    assert!(stopped.is_empty(),"recipient VM stopped before a complete freeze/recovery; full report saved: {stopped:?}");
    let frozen:Vec<_>=samples("cast").iter().filter(|s|enemy(s).is_some_and(|r|r["frozen"]==true)).collect();
    assert!(!report["cast"]["blizzard_status"]["owner_received"].as_array().unwrap().is_empty(),"ACK sampling prerequisite");
    assert!(report["cast"]["charge_spent"].as_f64().is_some_and(|spent|spent>90.),"real Q must spend charge");
    assert!(!frozen.is_empty(),"real cold must first reach the native224E frozen status");
    let first=frozen.first().unwrap()["frame"].as_u64().unwrap();let last=frozen.last().unwrap()["frame"].as_u64().unwrap();
    let distance=|a:&Json,b:&Json|{let a=a["position"].as_array().unwrap();let b=b["position"].as_array().unwrap();
        (a[0].as_f64().unwrap()-b[0].as_f64().unwrap()).hypot(a[2].as_f64().unwrap()-b[2].as_f64().unwrap())};
    let movement=|kind:&str,start:u64,end:u64|->f64 {samples(kind).windows(2).filter(|pair|{
        let frame=pair[1]["frame"].as_u64().unwrap();frame>=start&&frame<=end}).filter_map(|pair|Some(distance(enemy(&pair[0])?,enemy(&pair[1])?))).sum()};
    assert!(movement("control",first+6,last.saturating_sub(6))>0.1,"fixture prerequisite: no-cast NPC must continue walking during the measured freeze window");
    assert!(frozen.iter().any(|sample|enemy(sample).is_some_and(|r|r["raw_throttles"].as_array().is_some_and(|a|a.iter().any(|n|n.as_i64()!=Some(0))))),
        "fixture prerequisite: frozen recipient must still request ordinary walking input");
    assert!(frozen.iter().all(|sample|enemy(sample).is_some_and(|r|r["effective_throttles"]==json!([0.,0.]))),"native224E must publish actual zero input throttles");
    assert!(movement("cast",first+6,last.saturating_sub(6))<0.01,"frozen NPC must not walk despite its AI continuing to request movement");
    let recovered:Vec<_>=samples("cast").iter().filter(|s|s["frame"].as_u64().unwrap()>last+12).collect();
    assert!(recovered.len()>10,"run enough real frames after the authored freeze expires");
    assert!(recovered.iter().all(|sample|enemy(sample).is_some_and(|r|r["frozen"]==false)),"frozen control must expire");
    assert!(movement("cast",last+12,650)>0.1,"ordinary walking must recover after the actual status expires");
    // Measure weapon actions in an independent real cast with every NPC left
    // native. The movement case above retains its continuous patrol input.
    let firing_frozen:Vec<_>=samples("firing_cast").iter().filter(|s|enemy(s).is_some_and(|r|r["frozen"]==true)).collect();
    assert!(!report["firing_cast"]["blizzard_status"]["owner_received"].as_array().unwrap().is_empty(),"native firing ACK sampling prerequisite");
    assert!(report["firing_cast"]["charge_spent"].as_f64().is_some_and(|spent|spent>90.),"native firing scenario must spend charge through real Q");
    assert!(!firing_frozen.is_empty(),"native firing recipient must enter real224E frozen status");
    let firing_first=firing_frozen.first().unwrap()["tick"].as_u64().unwrap();
    let firing_last=firing_frozen.last().unwrap()["tick"].as_u64().unwrap();
    assert!(frozen_ticks.windows(2).all(|pair|pair[1]-pair[0]==u64::from(STATUS_SAMPLE_EVERY)),
        "native shot window must be covered by consecutive frozen snapshots");
    // Exact native event frames remove delivery/ACK latency from this check.
    // Start after the first frozen snapshot's within-frame activation order;
    // the final frozen snapshot still proves blocking, so keep that full tick.
    let forbidden_start=firing_first+1;
    let expiry_tick=samples("firing_cast").iter().find(|s|s["tick"].as_u64().unwrap()>firing_last
        &&enemy(s).is_some_and(|r|r["frozen"]==false)).map(|s|s["tick"].as_u64().unwrap())
        .expect("native firing scenario must observe authored expiry; full report saved");
    let firing_recovered:Vec<_>=samples("firing_cast").iter().filter(|s|s["tick"].as_u64().unwrap()>=expiry_tick).collect();
    assert!(firing_recovered.len()>10,"native firing scenario must run enough real frames after authored expiry");
    assert!(firing_recovered.iter().all(|s|enemy(s).is_some_and(|r|r["frozen"]==false)),"native firing recipient's freeze must expire");
    assert!(samples("firing_control").iter().all(|s|enemy(s).is_some_and(|r|r["frozen"]==false
        &&r["cold"].as_f64().is_some_and(|cold|cold==0.))),"native no-cast firing control must stay free of cold/freeze");
    let actor=|kind:&str|samples(kind).first().and_then(|sample|enemy(sample)).and_then(|r|r["actor"].as_u64()).unwrap();
    assert_eq!(actor("firing_control"),actor("firing_cast"),"native firing control and cast must observe the same selected shooter");
    let origin=|kind:&str|report[kind]["blizzard_status"]["frame_origin"].as_u64().unwrap();
    let shots=|kind:&str,start:u64,end:u64|{
        let victim=actor(kind);
        report[kind]["blizzard_status"]["launches"].as_array().unwrap().iter().filter(|shot|
            shot["actor"].as_u64()==Some(victim)&&shot["native_frame"].as_u64().is_some_and(|frame|frame>=start&&frame<=end)).count()};
    let control_start=origin("firing_control")+(forbidden_start-origin("firing_cast"));
    let control_end=origin("firing_control")+(firing_last-origin("firing_cast"));
    assert!(shots("firing_cast",origin("firing_cast")+1,firing_first.saturating_sub(u64::from(STATUS_SAMPLE_EVERY)))>0,
        "fixture prerequisite: native cast recipient must emit fresh weapon projectiles after setup and before confirmed freeze");
    assert!(shots("firing_control",control_start,control_end)>0,
        "fixture prerequisite: native control NPC must actually emit weapon projectiles in the same native frame interval");
    assert_eq!(shots("firing_cast",forbidden_start,firing_last),0,"frozen native NPC must stop fresh weapon actions");
    assert!(shots("firing_cast",expiry_tick+1,origin("firing_cast")+650)>0,"native weapon actions must recover after observed authored expiry");
    for kind in ["cast","firing_cast"] {
        for sample in samples(kind) {
            for recipient in sample["recipients"].as_array().unwrap().iter().filter(|r|(r["ally"]==true||r["outside"]==true)&&r["alive"]==true) {
                assert_eq!(recipient["frozen"],false,"friendly and out-of-field controls must remain unfrozen");
            }
        }
    }
}

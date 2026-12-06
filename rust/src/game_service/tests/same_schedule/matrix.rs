//! Matrix acceptance through the production ingress, cast and weapon paths.
use super::*;
use crate::game_combat::RoomScriptRequests;
use crate::game_replication::tests::practice_observation::grounded_practice_lane;
use std::collections::{BTreeSet,BTreeMap};
mod feed;
use crate::game_stats::{HEALING,HERO_DAMAGE};

#[derive(Clone,Copy)]
struct MatrixGeometry {name:&'static str,reverse:bool,side:f64,distance:f64,delay:u32,pitch:i16,lethal:bool}
impl Default for MatrixGeometry {
    fn default()->Self {Self{name:"through_panel",reverse:false,side:0.,distance:12.,delay:0,pitch:4800,lethal:false}}
}

// Both the cast lane and the parallel weapon lane must have ground and clear
// projectile paths. A lateral translation of one verified lane proves neither.
fn matrix_parallel_lanes(scene:&mut crate::scene_assets::PreparedScene,anchor:[f64;3],side:f64)->([f64;3],i32,[f64;3]) {
    let (_,queries)=scene.bot_simulation();
    for radius in 0..=4i32 {
        for x in -radius..=radius {for z in -radius..=radius {
            if x.abs().max(z.abs())!=radius {continue;}
            let origin=[anchor[0]+f64::from(x)*4.,anchor[1],anchor[2]+f64::from(z)*4.];
            for step in 0..32 {
                let yaw=i32::from((step*2048)as i16);
                let forward=crate::game_hitscan::direction_for_angles(yaw,0);
                let right=[forward[2],0.,-forward[0]];
                let clear=[0.,side].into_iter().all(|lane| {
                    let start=crate::static_ray::along(origin,right,lane);
                    let open=[0.9,1.6].into_iter().all(|height|queries.combat_wall(
                        [start[0],start[1]+height,start[2]],forward,15.).unwrap().is_none());
                    open&&(0..15).all(|distance| {
                        let at=crate::static_ray::along(start,forward,f64::from(distance));
                        queries.combat_wall([at[0],at[1]+0.9,at[2]],[0.,-1.,0.],1.2).unwrap()
                            .is_some_and(|hit|hit.normal[1]>0.9&&(hit.distance-0.9).abs()<0.2)
                    })
                });
                if clear{return(origin,yaw,forward);}
            }
        }}
    }
    panic!("Matrix control needs two grounded open parallel lanes {side}m apart");
}

fn matrix_trial_evidence(name:&str,evidence:&Json) {
    let runtime=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let dir=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").map(PathBuf::from).unwrap_or_else(||runtime.parent().unwrap().to_path_buf());
    std::fs::create_dir_all(&dir).unwrap();let path=dir.join(format!("{name}.json"));let tmp=path.with_extension("json.tmp");
    {let mut file=File::create(&tmp).unwrap();file.write_all(&serde_json::to_vec_pretty(evidence).unwrap()).unwrap();file.sync_all().unwrap();}
    std::fs::rename(tmp,&path).unwrap();std::fs::OpenOptions::new().read(true).write(true).open(path).unwrap().sync_all().unwrap();
}

fn matrix_live_probe(sim:&mut crate::game_combat::RoomSimulation,preferred:u32,team:u8,definition:u64,frame:u32,minimum_health:f64)->(Option<u32>,Json) {
    sim.prepare_spatial_frame(frame).unwrap();let frozen=sim.spatial_frame().unwrap();let healths=sim.body_healths().unwrap();
    let mut live:Vec<_>=sim.bodies().unwrap().filter(|body|body.spawn.team==team&&body.spawn.body==definition&&body.spawn.route.is_empty()
        &&!body.dead&&healths.get(&body.entity).is_some_and(|hp|*hp>minimum_health)&&frozen.actor_pose(body.entity).is_some()).map(|body|body.entity).collect();
    live.sort_by_key(|wire|(*wire!=preferred,*wire));
    let candidates:Vec<_>=sim.bodies().unwrap().filter(|body|body.spawn.team==team&&body.spawn.body==definition)
        .map(|body|json!({"actor":body.entity,"health":healths.get(&body.entity),"dead":body.dead,
            "position":body.position,"frozen_identity":frozen.actor_identity(body.entity),"flags":frozen.actor_filter_flags(body.entity)})).collect();
    let caster=sim.player_body_by_owner(player_entity(0));
    let source=caster.map(|body|json!({"actor":body.id.entity,"generation":body.id.generation,
        "health":body.vitals().map(|hp|hp.total()),"position":body.mover.pose().position}));
    let source_frozen=sim.amplification_probe_facts_for_test(&caster.map(|body|body.id.entity).into_iter().collect::<Vec<_>>());
    (live.first().copied(),json!({"preferred":preferred,"team":team,"definition":definition,"minimum_health":minimum_health,
        "source":source,"source_frozen":source_frozen,"candidates":candidates}))
}

fn matrix_weapon_trial(assets:&SceneAssets,schemas:&Arc<Schemas>,cast:bool,geometry:MatrixGeometry)->Json {
    let mut scene=assets.prepare(GameMap::practice_range()).unwrap();
    let bot=|team|scene.simulation().bodies().unwrap()
        .find(|body|body.spawn.team==team&&body.spawn.route.is_empty()).unwrap().entity;
    let mut ally=bot(0); let mut enemy=bot(1);
    let ally_definition=scene.simulation().bodies().unwrap().find(|b|b.entity==ally).unwrap().spawn.body;
    let enemy_definition=scene.simulation().bodies().unwrap().find(|b|b.entity==enemy).unwrap().spawn.body;
    let ally_max=scene.simulation().bodies().unwrap().find(|b|b.entity==ally).unwrap().spawn.health;
    let mut origin=scene.simulation().bodies().unwrap().find(|b|b.entity==enemy).unwrap().position;
    let (mut yaw,mut forward)=grounded_practice_lane(&mut scene,origin);
    if geometry.side!=0. {
        (origin,yaw,forward)=matrix_parallel_lanes(&mut scene,origin,geometry.side);
    }
    if geometry.reverse {
        origin=crate::static_ray::along(origin,forward,12.);
        yaw=i32::from((yaw.wrapping_add(32768))as i16);
        forward=crate::game_hitscan::direction_for_angles(yaw,0);
    }
    let right=[forward[2],0.,-forward[0]];
    let target=|side:f64|std::array::from_fn::<_,3,_>(|axis|
        origin[axis]+forward[axis]*geometry.distance+right[axis]*(side+geometry.side));
    // Long expiry trials leave probes in their authored safe spawn positions
    // until each real weapon window. They are neither invulnerable nor inert.
    if geometry.delay==0 {
        scene.simulation_mut().body_mut(enemy).unwrap().position=target(0.);
        scene.simulation_mut().body_mut(ally).unwrap().position=target(0.);
    }
    let hero=assets.heroes().find_hero("Baptiste").unwrap().guid;
    let mut state=State::new(Arc::clone(schemas),PatrolScript::load().unwrap());
    let ticket=state.open_match(MATCH,GameMap::practice_range(),player(),
        Some(WorldStart::new(scene,PlayerCard::default())),Duration::ZERO).unwrap().remove(0);
    let server=UdpSocket::bind(local()).unwrap();
    let mut client=Client::new(server.local_addr().unwrap(),&ticket);
    let mut feed_observations=feed::Observations::default();
    let setup=startup::join_all_observed(&mut state,&server,&mut client,schemas,
        (ally,hero),&mut Default::default(),|packet,_,_|{
            if geometry.lethal {feed_observations.received(0,enemy,schemas,packet);}
        });
    state.rooms.get_mut(&MATCH).unwrap().members[&ticket.conn].peer.as_mut().unwrap().observed_receipts=None;
    {
        let scene=&mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
        let template=scene.simulation().player_body_by_owner(player_entity(0)).unwrap().body_template;
        let mover=scene.player_spawn_mover_at(template,0,origin,yaw).unwrap();
        scene.simulation_mut().player_body_by_owner_mut(player_entity(0)).unwrap().mover=mover;
    }
    let mut panels=BTreeSet::new();let mut wire_panels:BTreeMap<u32,([f64;3],[f64;4],[f64;3])>=BTreeMap::new();
    let mut panel_scales:BTreeMap<u32,[f64;3]>=BTreeMap::new();
    let mut creates=Vec::new(); let mut samples=Vec::new();let mut placement_samples=Vec::new();
    let mut actual_rays=Vec::new();let mut ray_keys=BTreeSet::new();let mut flight_samples=Vec::new();let mut surface_samples=Vec::new();let mut live_surface_seen=false;
    let mut launches=BTreeSet::new(); let mut health_before=None; let mut damage=None;
    let primary=225+geometry.delay; let secondary=285+geometry.delay;
    let mut heal_before=None; let mut healing=None; let mut healing_credit_before=0.;
    let mut damage_credit_before=0.; let mut damage_credit=None; let mut heal_events=Vec::new();let mut probe_samples=Vec::new();
    let last_frame=if geometry.lethal {primary+50}else {secondary+75};
    for elapsed in 0..=last_frame {
        let frame=setup.tick+elapsed+1;
        let now=setup.now+Duration::from_micros(u64::from(elapsed+1)*u64::from(RETAIL_QUANTA));
        if elapsed==70 {
            state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene.simulation_mut()
                .player_body_by_owner_mut(player_entity(0)).unwrap().runtime.as_mut().unwrap()
                .set_ult_charge_percent(100.).unwrap();
        }
        if geometry.delay!=0&&elapsed==180 {
            let scene=&mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
            let template=scene.simulation().player_body_by_owner(player_entity(0)).unwrap().body_template;
            let mover=scene.player_spawn_mover_for_slot(template,0,0).unwrap();
            scene.simulation_mut().player_body_by_owner_mut(player_entity(0)).unwrap().mover=mover;
        }
        if geometry.delay!=0&&elapsed==primary-15 {
            let scene=&mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
            let template=scene.simulation().player_body_by_owner(player_entity(0)).unwrap().body_template;
            let mover=scene.player_spawn_mover_at(template,0,origin,yaw).unwrap();
            scene.simulation_mut().player_body_by_owner_mut(player_entity(0)).unwrap().mover=mover;
        }
        if elapsed==primary-15 {
            let sim=state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene.simulation_mut();
            if geometry.delay!=0 {
                let (chosen,facts)=matrix_live_probe(sim,enemy,1,enemy_definition,frame,160.);probe_samples.push(facts);
                matrix_trial_evidence(&format!("matrix-{}-{cast}-probes",geometry.name),&json!({"frame":elapsed,"probes":probe_samples}));
                enemy=chosen.expect("expiry primary requires a current healthy matching-definition probe");
                sim.body_mut(enemy).unwrap().position=target(0.);
            }
            if geometry.lethal {
                sim.prepare_spatial_frame(frame).unwrap();let hp=sim.body_healths().unwrap()[&enemy];
                let mut wound=RoomScriptRequests::default();assert!(wound.queue_health(&sim.spatial_frame().unwrap(),enemy,90.-hp));
                sim.settle_test_script_requests(ally,wound.take(),frame).unwrap();
            }
            health_before=Some(sim.body_healths().unwrap()[&enemy]);
            damage_credit_before=sim.scoreboard_mut().player(player_entity(0)).unwrap().stats.value(HERO_DAMAGE);
        }
        if elapsed==secondary-1 {
            let sim=state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene.simulation_mut();
            if geometry.delay!=0 {
                let (chosen,facts)=matrix_live_probe(sim,ally,0,ally_definition,frame,20.);probe_samples.push(facts);
                matrix_trial_evidence(&format!("matrix-{}-{cast}-probes",geometry.name),&json!({"frame":elapsed,"probes":probe_samples}));
                ally=chosen.expect("expiry secondary requires a current healthy matching-definition probe");
                sim.body_mut(ally).unwrap().position=target(0.);
            }
            let current=sim.body_healths().unwrap()[&ally];
            sim.prepare_spatial_frame(frame).unwrap();
            let mut wound=RoomScriptRequests::default();
            let caster=sim.player_body_by_owner(player_entity(0)).unwrap();
            let caster_facts=json!({"actor":caster.id.entity,"generation":caster.id.generation,"health":caster.vitals().map(|v|v.total()),"position":caster.mover.pose().position});
            let frozen=sim.amplification_probe_facts_for_test(&[caster.id.entity,ally,enemy]);
            let queued=wound.queue_health(&sim.spatial_frame().unwrap(),ally,20.-current);
            matrix_trial_evidence(&format!("matrix-{}-{cast}-probes",geometry.name),&json!({"frame":elapsed,"target":ally,"health":current,"delta":20.-current,
                "wound_queued":queued,"caster":caster_facts,"frozen":frozen,"probes":probe_samples}));
            assert!(caster_facts["health"].as_f64().is_some_and(|hp|hp>0.),"Matrix caster must be alive at actual healing window; inspect source/frozen evidence");
            assert!(queued,"actual probe wound prerequisite rejected; inspect per-trial probe evidence");
            sim.settle_test_script_requests(enemy,wound.take(),frame).unwrap();
            heal_before=Some(sim.body_healths().unwrap()[&ally]);
            healing_credit_before=sim.scoreboard_mut().player(player_entity(0)).unwrap().stats.value(HEALING);
        }
        if elapsed==180&&geometry.side!=0. {
            let scene=&mut state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene;
            let template=scene.simulation().player_body_by_owner(player_entity(0)).unwrap().body_template;
            let at=crate::static_ray::along(origin,right,geometry.side);
            let mover=scene.player_spawn_mover_at(template,0,at,yaw).unwrap();
            scene.simulation_mut().player_body_by_owner_mut(player_entity(0)).unwrap().mover=mover;
        }
        if [0,primary-16,primary-15,secondary-2,secondary-1].contains(&elapsed) {
            let sim=state.rooms[&MATCH].world.as_ref().unwrap().scene.simulation();
            let healths=sim.body_healths().unwrap();
            probe_samples.push(json!({"frame":elapsed,"enemy_health":healths.get(&enemy),"ally_health":healths.get(&ally),
                "enemy_position":sim.bodies().unwrap().find(|body|body.entity==enemy).map(|body|body.position),
                "ally_position":sim.bodies().unwrap().find(|body|body.entity==ally).map(|body|body.position)}));
        }
        if cast&&([220,primary-1,secondary-1].contains(&elapsed)) {
            let sim=state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene.simulation_mut();
            let source=sim.player_body_by_owner(player_entity(0)).unwrap().id.entity;
            let status=sim.amplification_surface_state_for_test(source,frame,&panels.iter().copied().collect::<Vec<_>>());
            let any=status["active_surfaces"].as_array().unwrap().iter().any(|id|panels.contains(&(id.as_u64().unwrap()as u32)));
            live_surface_seen|=any;surface_samples.push(json!({"frame":elapsed,"status":status}));
            matrix_trial_evidence(&format!("matrix-{}-{cast}-surfaces",geometry.name),&json!({"samples":surface_samples}));
            if geometry.name=="after_authored_expiry"&&elapsed==primary-1 {
                assert!(live_surface_seen&&panels.len()==1,"expiry needs an actual prior cast and active surface");
                assert!(!any,"expired shot must start after the actual native receiver ends");
                assert!(status["panels"].as_array().unwrap().iter().all(|p|p["inactive"]==true),
                    "expired shot must start after the native panel retires or hides");
            }
        }
        let buttons=match elapsed {
            85..=88 if cast=>32,
            150..=153 if cast=>1,
            value if value==primary=>1,
            value if value==secondary=>2,
            _=>0,
        };
        let target_point=target(0.);
        let aim=if elapsed<180 {[yaw,i32::from(geometry.pitch)]}else {
            let scene=&state.rooms[&MATCH].world.as_ref().unwrap().scene;
            let actor=scene.simulation().player_body_by_owner(player_entity(0)).unwrap();
            let eye=crate::game_combat::script_eye_position(hero,&actor.mover).unwrap();
            crate::facing::angles([target_point[0]-eye[0],target_point[1]+0.9-eye[1],target_point[2]-eye[2]]).unwrap()
        };
        let (prior_health,prior_credit)={
            let sim=state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene.simulation_mut();
            (sim.body_healths().unwrap().get(&ally).copied(),sim.scoreboard_mut().player(player_entity(0)).unwrap().stats.value(HEALING))
        };
        client.send(ACK,command_batch_with_pitch(frame,1,aim[0]as i16,aim[1]as i16,buttons,false));
        startup::receive_request(&mut state,&server,now);
        while state.advance_input(now).unwrap(){}
        let previous=state.clock.frame(); state.tick(&server,now,0).unwrap();
        let room_frame=state.clock.frame();
        let sim=state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap().scene.simulation_mut();
        if geometry.lethal {feed_observations.capture(elapsed,enemy,sim);}
        let source=sim.player_body_by_owner(player_entity(0)).unwrap().id.entity;
        if elapsed>=primary&&elapsed<=primary+40 {
            let rays=sim.debug_physics().unwrap().map(|p|p.rays).unwrap_or_default();
            for ray in rays.into_iter().filter(|ray|ray.source==source&&ray.kind=="hitscan"&&ray.tick>=setup.tick+primary+1) {
                if !ray_keys.insert(serde_json::to_string(&ray).unwrap()) {continue;}
                let receivers:Vec<_>=panels.iter().map(|wire|sim.amplification_receiver_probe_for_test(*wire,source,room_frame,
                    [ray.origin,ray.end],wire_panels.get(wire).copied())).collect();
                actual_rays.push(json!({"ray":ray,"receivers":receivers}));
            }
        }
        if (secondary..=secondary+25).contains(&elapsed) {
            let probes=sim.amplification_flight_probes_for_test(source);
            if !probes.is_empty(){flight_samples.push(json!({"frame":elapsed,"flights":probes}));}
        }
        if [140,150,151,152,160,180].contains(&elapsed) {
            let snapshot=sim.player_body_by_owner(player_entity(0)).unwrap().runtime.as_ref().unwrap().snapshot().unwrap();
            let values:Vec<_>=snapshot.instances.iter().filter(|(_,instance)|instance.graph==0x1902).map(|(&id,instance)| {
                let vars:Vec<_>=[1883,2478,17096,17097,17098,2483,38,215,567].into_iter().map(|v|json!({"variable":v,
                    "value":format!("{:?}",snapshot.resolved_bindings.get(&(id,v)).or_else(||instance.variables.get(&v)))})).collect();
                json!({"instance":id,"variables":vars})
            }).collect();
            placement_samples.push(json!({"frame":elapsed,"instances":values,"diagnostics":format!("{:?}",snapshot.diagnostics)}));
        }
        if elapsed==primary+40 {
            damage=Some(health_before.unwrap()-sim.body_healths().unwrap()[&enemy]);
            damage_credit=Some(sim.scoreboard_mut().player(player_entity(0)).unwrap().stats.value(HERO_DAMAGE)-damage_credit_before);
        }
        let credit=sim.scoreboard_mut().player(player_entity(0)).unwrap().stats.value(HEALING);
        if elapsed>=secondary {
            healing=Some(credit-healing_credit_before);
            if credit>prior_credit {
                heal_events.push(json!({"frame":elapsed,"before":prior_health.expect("applied healing has a living probe in the previous frame"),"maximum":ally_max,
                    "after":sim.body_healths().unwrap()[&ally],"credited":credit-prior_credit}));
            }
        }
        if [140,180,primary-5,primary+35,secondary+35].contains(&elapsed) {
            let actors:Vec<_>=panels.iter().map(|wire|(*wire,sim.spatial_frame().unwrap().actor_pose(*wire))).collect();
            let scripts:Vec<_>=panels.iter().map(|wire|{
                let snapshot=sim.room_entity_script_snapshot_for_test(*wire);
                json!({"actor":wire,"graphs":snapshot.map(|s|s.instances.values().map(|i|i.graph).collect::<Vec<_>>()),
                    "states":snapshot.map(|s|s.instances.values().map(|i|json!({"graph":i.graph,
                        "active":i.states.iter().filter_map(|(raw,state)|state.active.then_some(*raw)).collect::<Vec<_>>()})).collect::<Vec<_>>()),
                    "diagnostics":snapshot.map(|s|format!("{:?}",s.diagnostics))})
            }).collect();
            samples.push(json!({"frame":elapsed,"actors":actors,"scripts":scripts}));
        }
        if room_frame/SEND_EVERY==previous/SEND_EVERY {continue;}
        if geometry.lethal {feed_observations.acknowledged(elapsed,enemy,&state.rooms[&MATCH].members[&ticket.conn].peer.as_ref().unwrap().world);}
        let packet=client.receive(); assert!(client.window.accept(packet.seq));
        if geometry.lethal {feed_observations.received(elapsed,enemy,schemas,&packet);}
        for record in world_records(schemas,&packet) {
            if record.operation==Some(3) {
                wire_panels.remove(&record.entity);
                panel_scales.remove(&record.entity);
            }
            if record.definition==Some(0x2b50) {
                panels.insert(record.entity);
                // With no native scale override, creation starts at unit scale.
                let scale=record.create_scale.unwrap_or([1.;3]).map(f64::from);
                panel_scales.insert(record.entity,scale);
                if let (Some(p),Some(q))=(record.create_position,record.create_rotation) {
                    wire_panels.insert(record.entity,(p.map(f64::from),q.map(f64::from),scale));
                }
                creates.push(json!({"frame":elapsed,"actor":record.entity,
                    "position":record.create_position,"rotation":record.create_rotation,"scale":record.create_scale,
                    "embedded_movement":record.create_movement.map(|pose|json!({"position":pose.position,
                        "yaw":pose.yaw,"pitch":pose.pitch,"body_pitch":pose.body_pitch,"parent":pose.parent}))}));
            }
            if let Some(scale)=panel_scales.get(&record.entity).copied() {
                if let Some(pose)=record.movement_pose.or(record.create_movement) {
                    // A hidden create can acquire its world model pose later in
                    // the movement channel. Never substitute the simulation pose.
                    assert!(pose.parent.is_none()&&pose.body_pitch==0&&pose.pitch==0,
                        "this Matrix mesh probe requires a received upright world frame: {pose:?}");
                    let half_yaw=f64::from(pose.yaw)*std::f64::consts::PI/65536.;
                    wire_panels.insert(record.entity,(pose.position,
                        [0.,half_yaw.sin(),0.,half_yaw.cos()],scale));
                }
            }
            launches.extend(record.launched_projectiles);
        }
        let actor=state.rooms[&MATCH].world.as_ref().unwrap().scene.simulation()
            .player_body_by_owner(player_entity(0)).expect("Matrix caster lost its body");
        assert!(actor.runtime.as_ref().and_then(|runtime|runtime.snapshot())
            .is_some_and(|snapshot|snapshot.initialization_complete()),
            "Matrix caster VM stopped at frame {elapsed}");
    }
    let enemy_dead=state.rooms[&MATCH].world.as_ref().unwrap().scene.simulation().is_bot_dead(enemy);
    let feed=feed_observations.result();
    json!({"case":geometry.name,"cast":cast,"origin":origin,"yaw":yaw,"forward":forward,"enemy":enemy,"ally":ally,
        "source_side":geometry.side,"deferred_probe_placement":geometry.delay!=0,"probe_samples":probe_samples,"target_distance":geometry.distance,"shot_delay":geometry.delay,"cast_pitch":geometry.pitch,
        "damage":damage,"damage_credit":damage_credit,"enemy_dead":enemy_dead,"feed":feed,"healing":healing,"healing_health_before":heal_before,
        "healing_events":heal_events,"native_launches":launches.len(),"placement_samples":placement_samples,
        "actual_weapon_rays":actual_rays,"secondary_flights":flight_samples,"surface_samples":surface_samples,"live_surface_seen":live_surface_seen,
        "panels_received":panels.len(),"panel_creates":creates,"panel_samples":samples})
}

#[test]
#[ignore="requires prepared104319 Matrix and production Practice Range input/weapon paths"]
fn prepared_matrix_cast_amplifies_primary_and_secondary_through_production_ingress() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let contract:Json=serde_json::from_str(include_str!("../../../../../fixtures/behavior/baptiste-matrix-production-v1.json")).unwrap();
    let control=matrix_weapon_trial(&assets,&schemas,false,MatrixGeometry::default());
    let matrix=matrix_weapon_trial(&assets,&schemas,true,MatrixGeometry::default());
    let report=json!({"control":control,"matrix":matrix});
    eprintln!("MATRIX_PRODUCTION {report}");
    let destination=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").map(PathBuf::from)
        .unwrap_or_else(||root.parent().unwrap().to_path_buf()).join("matrix-production.json");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    let temporary=destination.with_extension("json.tmp");
    {let mut file=File::create(&temporary).unwrap();file.write_all(&serde_json::to_vec_pretty(&report).unwrap()).unwrap();file.sync_all().unwrap();}
    std::fs::rename(&temporary,&destination).unwrap();
    std::fs::OpenOptions::new().read(true).write(true).open(&destination).unwrap().sync_all().unwrap();
    assert_eq!(report["control"]["panels_received"],0);
    assert_eq!(report["matrix"]["panels_received"],1,"authored cast must deliver the native panel");
    for field in ["damage","healing"] {
        let baseline=report["control"][field].as_f64().unwrap();
        let amplified=report["matrix"][field].as_f64().unwrap();
        if field=="healing" {
            for row in report["matrix"]["healing_events"].as_array().unwrap() {
                let amount=row["credited"].as_f64().unwrap();
                assert!(row["maximum"].as_f64().unwrap()-row["before"].as_f64().unwrap()>=amount-0.01,
                    "healing must have enough headroom before the actual hit: {row}");
                assert!(row["after"].as_f64().unwrap()-row["before"].as_f64().unwrap()>=amount-0.01,
                    "credited projectile heal must reach health: {row}");
            }
        }
        assert!(baseline>contract["minimum_control_amount"].as_f64().unwrap(),"control {field}: {report}");
        assert!((amplified/baseline-contract["multiplier"].as_f64().unwrap()).abs()
            <contract["ratio_tolerance"].as_f64().unwrap(),"production Matrix {field}: {report}");
    }
}


#[test]
#[ignore="requires prepared104319 Matrix casts, weapon ingress and Practice Range geometry controls"]
fn prepared_matrix_cast_checks_orientation_height_and_non_crossing_controls() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let mut reports=Vec::new();
    for (geometry,expected) in [
        (MatrixGeometry{name:"level_placement",pitch:0,..Default::default()},2.),
        (MatrixGeometry{name:"opposite_yaw",reverse:true,..Default::default()},2.),
        (MatrixGeometry{name:"shallower_placement",pitch:3200,..Default::default()},2.),
        (MatrixGeometry{name:"target_before_panel",distance:1.5,..Default::default()},1.),
        (MatrixGeometry{name:"outside_panel_width",side:6.,..Default::default()},1.),
        (MatrixGeometry{name:"after_authored_expiry",delay:750,..Default::default()},1.),
    ] {
        if std::env::var("ORPHEUS_MATRIX_CASE").is_ok_and(|name|name!=geometry.name) {continue;}
        let trial=|cast|std::panic::catch_unwind(std::panic::AssertUnwindSafe(||matrix_weapon_trial(&assets,&schemas,cast,geometry)))
            .unwrap_or_else(|error|json!({"trial_error":error.downcast_ref::<String>().cloned().or_else(||error.downcast_ref::<&str>().map(|s|s.to_string())).unwrap_or_else(||"panic without text".to_string())}));
        let control=trial(false);let matrix=trial(true);
        let report=json!({"case":geometry.name,"expected_multiplier":expected,"control":control,"matrix":matrix});
        eprintln!("MATRIX_PRODUCTION_GEOMETRY {report}");
        reports.push(report);
        let dir=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").map(PathBuf::from)
            .unwrap_or_else(||root.parent().unwrap().to_path_buf());
        std::fs::create_dir_all(&dir).unwrap();
        let path=dir.join("matrix-production-geometry.json");let temporary=path.with_extension("json.tmp");
        {let mut file=File::create(&temporary).unwrap();file.write_all(&serde_json::to_vec_pretty(&reports).unwrap()).unwrap();file.sync_all().unwrap();}
        std::fs::rename(&temporary,&path).unwrap();
        std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap().sync_all().unwrap();
    }
    // Complete every orientation/lifetime trial before asserting the group.
    // A broken control must not prevent collecting expiry evidence.
    let mut errors=Vec::new();
    for row in &reports {
        let name=row["case"].as_str().unwrap();let expected=row["expected_multiplier"].as_f64().unwrap();
        if ["control","matrix"].into_iter().any(|kind|!row[kind]["trial_error"].is_null()) {
            errors.push(format!("{name}: trial prerequisite failure control{}, matrix{}",row["control"]["trial_error"],row["matrix"]["trial_error"]));continue;
        }
        if row["case"]=="level_placement" {
            let rays=row["matrix"]["actual_weapon_rays"].as_array().unwrap();
            let crossing=rays.iter().any(|r|r["receivers"].as_array().unwrap().iter().any(|p|
                !p["live_receiver"]["wire_model_hit"].is_null()&&!p["live_receiver"]["physical_hit"].is_null()
                    &&p["admitted_crossings"].as_array().is_some_and(|c|!c.is_empty())));
            if !crossing {errors.push("level_placement: actual muzzle ray must cross received model mesh and admitted physical receiver".to_string());}
        }
        if row["control"]["panels_received"]!=0 {errors.push(format!("{name}: control unexpectedly has a panel"));}
        if row["matrix"]["panels_received"]!=1 {errors.push(format!("{name}: cast did not create one actual panel"));}
        for field in ["damage","healing"] {
            let baseline=row["control"][field].as_f64().unwrap();
            let amplified=row["matrix"][field].as_f64().unwrap();
            if baseline<=1. {errors.push(format!("{name}: real weapon control {field} did not reach target ({baseline})"));}
            if baseline<=1.||(amplified/baseline-expected).abs()>=0.02 {
                errors.push(format!("{name}: Matrix {field} expected{expected}x, control{baseline}, actual{amplified}"));
            }
        }
        for kind in ["control","matrix"] {
            let side=&row[kind];
            if (side["damage"].as_f64().unwrap()-side["damage_credit"].as_f64().unwrap()).abs()>=0.01 {
                errors.push(format!("{name}/{kind}: health and weapon damage feed disagree"));
            }
            if side["healing_events"].as_array().unwrap().is_empty(){errors.push(format!("{name}/{kind}: no applied projectile heal"));}
            for heal in side["healing_events"].as_array().unwrap() {
                let amount=heal["credited"].as_f64().unwrap();
                if heal["maximum"].as_f64().unwrap()-heal["before"].as_f64().unwrap()<amount-0.01 {
                    errors.push(format!("{name}/{kind}: healing control saturated before actual hit: {heal}"));
                }
                if heal["after"].as_f64().unwrap()-heal["before"].as_f64().unwrap()<amount-0.01 {
                    errors.push(format!("{name}/{kind}: credited heal did not reach health: {heal}"));
                }
            }
        }
    }
    assert!(errors.is_empty(),"Matrix production geometry/lifetime failures: {errors:?}");
    assert!(!reports.is_empty(),"unknown Matrix geometry case filter");
    if std::env::var_os("ORPHEUS_MATRIX_CASE").is_none() {
        assert_eq!(reports.len(),6,"all Matrix geometry cases must execute without an override");
    }
}

use super::*;
use std::{sync::Arc, time::Duration};
use crate::{
    commands::Command, contact_world::ContactWorld,
    game_combat::{ObservedProjectileEvent, PlayerBodyState, PosedShot, ShotContext},
    game_replication::{BodyStep, OwnerBodyRuntime},
    game_projectiles::ProjectileToken, mover::Mover, mover_settings::{MoverCatalog, MoverSettings},
    projectile_flight::ProjectileFlight, scene_assets::BotQueries,
    script_codecs::CodecTable, script_player::{fixture_body_factory, fixture_projectile_factory},
};

#[test]
fn controlled_flight_preserves_native_presentation_until_pull_cleanup() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/projectile-controlled-presentation-v1.json"
    )).unwrap();
    let graphs = Arc::new(GraphStore::from_json(fixture["bundle"].to_string().as_bytes()).unwrap());
    let definition = crate::accounts::parse_guid(fixture["definition"].as_str().unwrap()).unwrap();
    let activation = crate::accounts::parse_guid(fixture["activation"].as_str().unwrap()).unwrap();
    assert!(FlightPull::from_definition(&graphs, definition).is_some());
    let (_, spawn) = fixture_body_factory();
    let mover = Mover::new(MoverSettings::default(),
        Arc::new(ContactWorld::new(Vec::new()).unwrap()), spawn.pose.position, 0, 0x18).unwrap();
    let fire = Command { frame: spawn.frame + 1, buttons: crate::commands::SECONDARY,
        ..Default::default() };
    let mut runtime = fixture_projectile_factory(0.0).start(spawn).unwrap();
    runtime.advance(fire, &mover, BodyStep::Posed).unwrap();
    let mut shots = runtime.take_shots(Some(fire), &mover);
    let PosedShot::Projectile(projectile) = shots.remove(0) else { panic!("projectile") };
    let mut flight = ProjectileFlight::new(projectile.ballistics.clone(), projectile.origin,
        projectile.direction, Some(fire.frame)).unwrap();
    flight.source_volley = Some(projectile.shot);
    let token = ProjectileToken::server_only(7101);
    let launch = AdmittedFlight { expiry_volley: None, flight, token, launch_frame: fire.frame, stun: None,
        hit_effect: None, impact_spawn: None, presentation: projectile.presentation.clone() };
    let owner = BodyId {entity:spawn.entity, generation:1};
    let mut room = RoomSimulation::new(Vec::new()).unwrap();
    room.set_script_graphs(graphs, 1);
    room.set_script_codecs(Arc::new(CodecTable::from_json(crate::script_snapshot_wire::FIXTURE_CODECS).unwrap()));
    room.spawn_player_body(PlayerBodyState::new(owner, spawn.controller, 0, 0, 1,
        mover, None, spawn.frame, None)).unwrap();
    let ground = super::super::tests::fixture_ground();
    let movers = MoverCatalog::default();
    let queries = BotQueries::new(false, &movers, &ground, None);
    let mut context = ShotContext {team:0, quanta:16, tick:fire.frame, now:Duration::ZERO};
    let (outcomes, hits) = room.advance_projectiles(&queries, 7, owner, vec![launch], context, |_|true).unwrap();
    assert!(outcomes.is_empty() && hits.is_empty());
    let handle = room.projectiles[&7].order[0];
    let active = room.world.get::<AdmittedFlight>(handle).unwrap();
    let actor = active.flight.script_entity.expect("controller");
    let position = active.flight.position();
    assert_eq!(room.projectile_script_binding(actor), Some((owner.entity, token, position)));
    assert!(!room.created.iter().any(|update| update.entity == actor), "internal actor must not create a second projectile");
    assert!(!room.initial_deployable_creates().any(|update|update.entity == actor));
    assert!(!room.published_pet_movements().any(|update|update.entity == actor));
    assert!(room.projectile_actor_projections().any(|(projection, root)|
        projection.snapshot.entity == actor && root.is_some()));
    let events = room.take_projectile_reports();
    let [ObservedProjectileEvent::Launched {presentation, count:1, ..}] = events.as_slice()
        else {panic!("one native projectile launch")};
    assert_eq!(presentation.script_actor, Some(actor));
    assert_eq!(presentation.volley.event, projectile.shot);
    let controller = room.room_deployables.get_mut(&actor).unwrap();
    assert!(controller.world.as_ref().unwrap().controlled_flight);
    controller.pull.as_mut().unwrap().receive(activation);
    context.tick += 1;
    let (outcomes, _) = room.advance_projectiles(&queries, 7, owner, Vec::new(), context, |_|true).unwrap();
    assert!(outcomes.is_empty(), "stopped pull retains the native alias");
    assert_eq!(room.world.get::<AdmittedFlight>(handle).unwrap().flight.position(), position);
    assert!(room.take_projectile_reports().is_empty());
    room.retire_projectile_controller(actor);
    context.tick += 1;
    let (outcomes, _) = room.advance_projectiles(&queries, 7, owner, Vec::new(), context, |_|true).unwrap();
    assert_eq!(outcomes.len(), 1);
    assert!(room.world.get::<AdmittedFlight>(handle).is_none());
    assert!(matches!(room.take_projectile_reports().as_slice(),
        [ObservedProjectileEvent::Completed {..}]));
}

#[test]
fn empty_projectile_script_component_receives_a_native_alias_and_retires_at_contact() {
    let mut fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/projectile-controlled-presentation-v1.json"
    )).unwrap();
    fixture["bundle"]["persistent_projectiles"]["0x040000000000072C"]["graphs"] = serde_json::json!([]);
    fixture["bundle"]["persistent_projectiles"]["0x040000000000072C"]["graph_refs"] = serde_json::json!([]);
    let graphs = Arc::new(GraphStore::from_json(fixture["bundle"].to_string().as_bytes()).unwrap());
    let mut room = RoomSimulation::new(Vec::new()).unwrap();
    room.set_script_graphs(graphs, 1);
    room.set_script_codecs(Arc::new(CodecTable::from_json(crate::script_snapshot_wire::FIXTURE_CODECS).unwrap()));
    let owner = BodyId{entity:0xa000_0101,generation:1};
    let definition = 0x0400_0000_0000_072c;
    let actor = room.spawn_projectile_actor(owner.entity, 0,
        ImpactSpawn{definition,on_spawn_graph:None}, [0.,2.,0.], 0, 100, true).unwrap();
    let token = ProjectileToken::server_only(7102);
    let dep = room.room_deployables.get_mut(&actor).unwrap();
    dep.bind_projectile_controller(token);
    let component = dep.component.as_mut().expect("empty blueprint StateScript component");
    let world = dep.world.as_mut().unwrap();
    let request = crate::script_init::PlayScript{source:owner.entity,graph:3,policy:2,
        auto_retire:false,parameters:Vec::new(),overrides:Vec::new()};
    component.receive_play_script(crate::script_init::Site{entity:owner.entity,
        instance:1,graph:42,node:None},&request,world).unwrap();
    assert!(room.projectile_actor_projections().any(|(projection,root)|
        projection.snapshot.entity==actor && root.is_some()));
    assert!(!room.initial_deployable_creates().any(|update|update.entity==actor));
    let mut launch = super::super::tests::flight_fixture(owner, 1.0);
    launch.flight.script_entity=Some(actor);
    let handle = room.world.spawn(launch).id();
    assert!(!room.finish_projectile_controller(handle,[0.,1.,0.],true,false,110));
    assert!(!room.room_deployables.contains_key(&actor));
    assert!(room.projectile_script_binding(actor).is_none());
}

#[test]
fn termination_continuation_holds_the_native_alias_until_authored_retirement() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/projectile-termination-lifetime-v1.json"
    )).unwrap();
    let graphs = Arc::new(GraphStore::from_json(fixture["bundle"].to_string().as_bytes()).unwrap());
    let definition = crate::script_player::FIXTURE_PROJECTILE_DEFINITION;
    assert!(has_termination_script(&graphs,definition));
    let impact_definition=crate::accounts::parse_guid(fixture["impact_spawn_definition"].as_str().unwrap()).unwrap();
    assert_ne!(definition,impact_definition);
    for case in fixture["terminal_cases"].as_array().unwrap() {
        let (_,spawn)=fixture_body_factory();
        let mover=Mover::new(MoverSettings::default(),Arc::new(ContactWorld::new(Vec::new()).unwrap()),
            spawn.pose.position,0,0x18).unwrap();
        let fire=Command{frame:spawn.frame+1,buttons:crate::commands::SECONDARY,..Default::default()};
        let mut runtime=fixture_projectile_factory(0.).start(spawn).unwrap();
        runtime.advance(fire,&mover,BodyStep::Posed).unwrap();
        let mut shots=runtime.take_shots(Some(fire),&mover);
        let PosedShot::Projectile(projectile)=shots.remove(0) else {panic!("projectile")};
        let expired=case=="expiry";
        // fixture_ground is the vertical triangle at x=-1, not a y=0 floor.
        let origin=if expired {[0.,2.,0.]}else{[-0.75,0.5,0.25]};
        let direction=if expired {[0.,0.,1.]}else{[-1.,0.,0.]};
        let mut ballistics=projectile.ballistics.clone();
        ballistics.direct=None;ballistics.blast=None;
        if expired {ballistics.lifetime=0.001;}
        let mut flight=ProjectileFlight::new(ballistics,origin,direction,Some(fire.frame-1)).unwrap();
        flight.source_volley=Some(projectile.shot);
        let token=ProjectileToken::server_only(7103);
        let mut presentation=projectile.presentation.clone();
        if let Some(native)=presentation.as_mut() {
            let native=Arc::make_mut(native);native.origin=origin.map(|axis|axis as f32);native.direction=direction;
        }
        let launch=AdmittedFlight{ expiry_volley: None,flight,token,launch_frame:fire.frame,stun:None,hit_effect:None,
            impact_spawn:Some(ImpactSpawn{definition:impact_definition,on_spawn_graph:None}),presentation};
        let owner=BodyId{entity:spawn.entity,generation:1};
        let mut room=RoomSimulation::new(Vec::new()).unwrap();
        room.set_script_graphs(Arc::clone(&graphs),1);
        room.spawn_player_body(PlayerBodyState::new(owner,spawn.controller,0,0,1,
            mover,None,spawn.frame,None)).unwrap();
        let ground=super::super::tests::fixture_ground();
        let movers=MoverCatalog::default();
        let queries=BotQueries::new(false,&movers,&ground,None);
        if !expired {
            let reach=projectile.ballistics.speed*crate::game_clock::TICK_PERIOD.as_secs_f64();
            assert!(queries.projectile_wall(origin,direction,reach,0.).unwrap().is_some(),
                "the synthetic impact ray must reach the fixture triangle in its first tick");
        }
        let mut context=ShotContext{team:0,quanta:16,tick:fire.frame,now:Duration::ZERO};
        let (outcomes,hits)=room.advance_projectiles(&queries,7,owner,vec![launch],context,|_|true).unwrap();
        assert!(outcomes.is_empty()&&hits.is_empty(),"contact must retain the native flight: {case}");
        let handle=room.projectiles[&7].order[0];
        let active=room.world.get::<AdmittedFlight>(handle).unwrap();
        let actor=active.flight.script_entity.unwrap();
        let contact=active.flight.position();
        let landed:Vec<_>=room.room_deployables.iter().filter(|(_,dep)|dep.definition==impact_definition)
            .map(|(&wire,dep)|(wire,dep.position)).collect();
        assert_eq!(landed.len(),1,"physical contact must still create its distinct landed actor: {case}");
        let landed_actor=landed[0].0;
        assert_eq!(landed[0].1,contact);
        assert_eq!(room.created.iter().filter(|update|update.entity==landed_actor).count(),1);
        assert_eq!(room.projectile_script_binding(actor),Some((owner.entity,token,contact)));
        assert!(room.room_deployables[&actor].projectile_controller_stopped());
        assert!(room.finish_projectile_controller(handle,contact,!expired,expired,fire.frame),
            "a repeated completion recognizes the existing notification");
        let launches=room.take_projectile_reports();
        assert!(matches!(launches.as_slice(),[ObservedProjectileEvent::Launched{..}]));
        let mut notified=false;
        let mut retired=false;
        for tick in fire.frame+1..=fire.frame+20 {
            room.advance_deployables(tick);
            let live=room.room_deployables.contains_key(&actor);
            if let Some(dep)=room.room_deployables.get(&actor) {
                let snapshot=dep.component.as_ref().unwrap().snapshot().unwrap();
                let counter=fixture["counter"].as_u64().unwrap() as u32;
                let value=snapshot.instances.values().find(|instance|instance.graph==1).unwrap()
                    .variables.get(&counter).cloned();
                assert_eq!(value.map(|value|crate::script_expr::to_float(&value)),Some(1.0),
                    "termination must be delivered exactly once: {case}, tick{tick}");
                notified=true;
            }
            context.tick=tick;
            let (outcomes,hits)=room.advance_projectiles(&queries,7,owner,Vec::new(),context,|_|true).unwrap();
            assert!(hits.is_empty());
            assert_eq!(room.room_deployables.values().filter(|dep|dep.definition==impact_definition).count(),1,
                "stopped flight must not repeat the physical contact spawn: {case}, tick{tick}");
            assert_eq!(room.room_deployables[&landed_actor].position,contact);
            assert_eq!(room.created.iter().filter(|update|update.entity==landed_actor).count(),1);
            if live {
                assert!(outcomes.is_empty());
                assert_eq!(room.world.get::<AdmittedFlight>(handle).unwrap().flight.position(),contact);
                assert!(room.take_projectile_reports().is_empty());
            } else {
                assert_eq!(outcomes.len(),1);
                assert!(room.world.get::<AdmittedFlight>(handle).is_none());
                assert!(room.projectile_script_binding(actor).is_none());
                assert!(matches!(room.take_projectile_reports().as_slice(),
                    [ObservedProjectileEvent::Completed{..}]));
                retired=true;break;
            }
        }
        assert!(notified&&retired,"the authored wait/retire path must own the lifetime: {case}");
    }
}

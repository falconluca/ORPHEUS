use std::sync::Arc;

use super::*;
use crate::{
    collision_cache::{CollisionCache, Mesh, Triangle},
    collision_scene::CollisionScene,
    contact_world::ContactWorld,
    game_combat::{PlayerBodyState, RoomSimulation},
    game_replication::BodyId,
    match_scene::team_bit,
    mover::Mover,
    mover_settings::{MoverCatalog, MoverSettings},
    script_graph::RoomSpatialNeeds,
};

#[test]
fn view_query_ranks_visible_actors_and_rejects_unavailable_profiles() {
    let fixture: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/script-view-targets-v1.json"
    ))
    .unwrap();
    let data = &fixture["room"];
    let ground = CollisionScene::movement_probe(
        &CollisionCache {
            header: serde_json::from_str(
                r#"{"meshes":[[4,2]],"hulls":0,"models":0,"placements":0,"identifiers":[]}"#,
            )
            .unwrap(),
            meshes: vec![Mesh {
                vertices: vec![
                    [-0.4, -1.0, 3.0],
                    [0.4, -1.0, 3.0],
                    [0.4, 4.0, 3.0],
                    [-0.4, 4.0, 3.0],
                ],
                triangles: [[0, 2, 1], [0, 3, 2]]
                    .into_iter()
                    .map(|corners| Triangle {
                        corners,
                        wings: [-1; 3],
                        mask: 1,
                        surface: 0,
                    })
                    .collect(),
            }],
            hulls: Vec::new(),
            models: Vec::new(),
            placements: Vec::new(),
        },
        &Default::default(),
    )
    .unwrap();
    let mut room = RoomSimulation::new(Vec::new()).unwrap();
    room.enable_spatial_queries(false, Arc::new(ground), RoomSpatialNeeds::Queries);
    room.enable_spatial_actor_rays(Arc::new(MoverCatalog::default()));
    let add_actor = |room: &mut RoomSimulation, slot, entry: &Json| {
        let (entity, team, position): (u32, u8, [f64; 3]) =
            serde_json::from_value(entry.clone()).unwrap();
        let mover = Mover::new(
            MoverSettings::default(),
            Arc::new(ContactWorld::new(Vec::new()).unwrap()),
            position,
            0,
            0x18,
        )
        .unwrap();
        room.spawn_player_body(PlayerBodyState::new(
            BodyId {
                entity,
                generation: 1,
            },
            entity + 1000,
            slot,
            team,
            1,
            mover,
            None,
            100,
            None,
        ))
        .unwrap();
    };
    for (slot, entry) in data["positions"].as_array().unwrap().iter().enumerate() {
        add_actor(&mut room, slot as u8, entry);
    }
    let source = u32::try_from(data["source"].as_u64().unwrap()).unwrap();
    let mut query = ViewTargetQuery {
        source,
        offset: [0.0, 1.0, 0.0],
        eye_heading: None,
        eye_pitch: None,
        range: 23.0,
        aperture: 34.0,
        limit: 8,
        profile: 0x0690_0000_0000_ff11,
        masks: [1, team_bit(0).unwrap(), 0],
        ranking: &data["ranking"],
        sight: None,
    };
    let frame = room.capture_spatial_frame(100).unwrap().unwrap();
    assert_eq!(frame.view_targets(&query), None);
    let sample = |static_mask, block_actor_flags| ViewSightProfile {
        static_mask,
        block_actor_flags,
        samples: vec![0.5],
    };
    let unobstructed = sample(2, 0);
    let wall = sample(1, 0);
    let actor = sample(2, team_bit(1).unwrap());
    let listed = |key: &str| serde_json::from_value::<Vec<u32>>(data[key].clone()).unwrap();
    query.sight = Some(&unobstructed);
    assert_eq!(frame.view_targets(&query), Some(listed("unblocked_order")));
    query.limit = 1;
    assert_eq!(
        frame.view_targets(&query),
        Some(vec![listed("unblocked_order")[0]])
    );
    query.limit = 8;
    query.sight = Some(&wall);
    assert_eq!(frame.view_targets(&query), Some(listed("blocked_order")));
    add_actor(&mut room, 6, &data["blocker"]);
    let frame = room.capture_spatial_frame(101).unwrap().unwrap();
    query.sight = Some(&actor);
    assert_eq!(frame.view_targets(&query), Some(listed("blocked_order")));

    query.sight = None;
    query.eye_heading = data["explicit_eye_heading"].as_f64();
    query.profile = 0;
    assert_eq!(
        frame.view_targets(&query),
        Some(listed("explicit_eye_order"))
    );
    query.sight = Some(&unobstructed);
    query.profile = 0x0690_0000_0000_ff11;
    query.eye_pitch = data["pitch_above_targets"].as_f64();
    assert_eq!(frame.view_targets(&query), Some(Vec::new()));
}

#[test]
fn native_signed_health_ranking_selects_the_wounded_actor_and_keeps_component_penalty() {
    use crate::game_combat::script_requests::ActorHealthSnapshot;
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/view-target-health-ranking-v1.json")).unwrap();
    let config=&fixture["metric"];
    let ranking=serde_json::json!({
        "$":"STU_2399BBA2",
        "m_84E5DE4E":{"$":"STU_153DF0E5",
            "m_9EAAA93E":{"$":"STUConfigVarFloat","m_value":config["minimum"]},
            "m_66B151A2":{"$":"STUConfigVarFloat","m_value":config["maximum"]}},
        "m_weight":{"$":"STUConfigVarFloat","m_value":config["weight"]}
    });
    let term=Score::parse(&ranking).expect("native signed health rank must be admitted");
    let camera=Camera::new([0.;3],[0.,1.5,0.],[0,0],[0.,1.5,0.]);
    let pose=TargetPose {feet:[0.,0.,6.],radius:0.4,height:1.8,eye:1.5};
    let health=|total:f64,max_total:f64|ActorHealthSnapshot {
        total,max_total,health:total,max_health:max_total,armour:0.,max_armour:0.,
        shields:0.,max_shields:0.
    };
    for case in fixture["cases"].as_array().unwrap() {
        let pools=case["health"].as_f64().map(|hp|health(hp,case["maximum"].as_f64().unwrap()));
        let actual=term.evaluate(&camera,pose,pools);
        assert!((actual-case["score"].as_f64().unwrap()).abs()<1e-9,"{}: {actual}",case["name"]);
    }
    let mut room=RoomSimulation::new(Vec::new()).unwrap();
    room.enable_spatial_queries(false,Arc::new(crate::game_combat::tests::fixture_ground()),RoomSpatialNeeds::Queries);
    room.enable_spatial_actor_rays(Arc::new(MoverCatalog::default()));
    let source=fixture["query"]["source"].as_u64().unwrap() as u32;
    for (slot,(entity,z)) in [(source,0.),(9501,6.),(9502,6.)].into_iter().enumerate() {
        let mover=Mover::new(MoverSettings::default(),Arc::new(ContactWorld::new(Vec::new()).unwrap()),
            [0.,0.,z],0,0x18).unwrap();
        room.spawn_player_body(PlayerBodyState::new(BodyId{entity,generation:1},entity+1000,
            slot as u8,0,1,mover,None,100,None)).unwrap();
    }
    let mut frame=room.capture_spatial_frame(100).unwrap().unwrap().as_ref().clone();
    for actor in fixture["query"]["actors"].as_array().unwrap() {
        frame.script_targets.get_mut(&(actor[0].as_u64().unwrap() as u32)).unwrap().health_snapshot=
            Some(health(actor[1].as_f64().unwrap(),actor[2].as_f64().unwrap()));
    }
    let ranks=serde_json::json!({"$":"STU_B61DA2A5","m_503F0304":[ranking.clone()]});
    let mut query=ViewTargetQuery {
        source,offset:[0.,1.5,0.],eye_heading:Some(0.),eye_pitch:Some(0.),range:20.,aperture:20.,
        limit:2,profile:0,masks:[0,0,0],ranking:&ranks,sight:None
    };
    assert_eq!(frame.view_targets(&query),Some(vec![9502,9501]));
    query.limit=1;
    assert_eq!(frame.view_targets(&query),Some(vec![9502]));
    frame.script_targets.get_mut(&9502).unwrap().health_snapshot=None;
    assert_eq!(frame.view_targets(&query),Some(vec![9501]),
        "an actor without native health must receive the100-point penalty");
    let mut invalid=ranking.clone();
    invalid["m_84E5DE4E"]["m_66B151A2"]["m_value"]=serde_json::json!(0);
    assert!(Score::parse(&invalid).is_none(),"an empty normalization span is malformed");
    invalid=ranking.clone();
    invalid["m_84E5DE4E"]["unexpected"]=serde_json::json!(1);
    assert!(Score::parse(&invalid).is_none(),"unknown authored fields cannot silently change scoring");
}

#[test]
fn a_capsule_intersecting_the_aim_axis_stays_inside_the_authored_cone() {
    let fixture:Json=serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/view-target-capsule-cone-v1.json")).unwrap();
    let input=&fixture["input"];
    let vec3=|v:&Json|serde_json::from_value::<Vec3>(v.clone()).unwrap();
    let camera=Camera::new(vec3(&input["source_feet"]),vec3(&input["source_eye"]),[0,0],
        vec3(&input["offset"]));
    let cosine=(input["aperture_degrees"].as_f64().unwrap().to_radians()*0.5).cos();
    for case in fixture["cases"].as_array().unwrap() {
        let target=TargetPose {
            feet:vec3(&case["feet"]),height:input["height"].as_f64().unwrap(),
            radius:input["radius"].as_f64().unwrap(),eye:input["eye"].as_f64().unwrap()
        };
        assert_eq!(camera.contains(target,input["range"].as_f64().unwrap(),cosine),
            case["admit"].as_bool().unwrap(),"{}",case["name"]);
    }
}

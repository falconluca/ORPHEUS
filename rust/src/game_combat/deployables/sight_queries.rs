//! Authored shape and sight origins are independent for ordinary script actors.
use super::{DeployableWorld, Json, ScriptWorld, Site, Vec3};

#[allow(clippy::too_many_arguments)]
pub(super) fn cone_targets(
    world: &DeployableWorld, site: Site, origin: u32, offset: Vec3, radius: f64,
    angle: f64, cylinder_radius: f64, yaw_deg: Option<f64>, pitch_deg: Option<f64>,
    sight_origin: Option<Vec3>, visible: bool, filter: &Json,
) -> Option<Vec<crate::script_init::TrackedTarget>> {
    if site.entity != world.entity || !radius.is_finite() || radius < 0.0
        || !offset.into_iter().all(f64::is_finite)
        || sight_origin.is_some_and(|p| !p.into_iter().all(f64::is_finite)) {
        return None;
    }
    let frame=world.spatial_frame.as_deref()?;
    let own_angles=world.projectile_pose.or_else(||world.character_pose.map(|(p,_)|p))
        .map(|p|[p.yaw,p.pitch])
        .or_else(||frame.actor_pose(world.entity).map(|(_,angles)|angles))
        .unwrap_or([0,0]);
    let (point,angles)=if origin==0 {
        (offset,own_angles)
    } else {
        let (position,angles)=if origin==world.entity {(world.position,own_angles)}
            else {frame.actor_pose(origin)?};
        (std::array::from_fn(|axis|position[axis]+offset[axis]),angles)
    };
    let units=|degrees:f64|(degrees*(65536.0/360.0)).round() as i32;
    let yaw=match yaw_deg {
        Some(degrees) if origin!=0=>angles[0].wrapping_add(units(degrees)),
        Some(degrees)=>units(degrees),
        None=>angles[0],
    };
    let pitch=pitch_deg.map_or(angles[1],|degrees|-units(degrees)).clamp(-16384,16384);
    let forward=crate::game_hitscan::direction_for_angles(yaw,pitch);
    let candidates=frame.cone_targets_from(world.entity,Some(world.team),point,forward,radius,angle,cylinder_radius,
        visible&&sight_origin.is_none(),0)?;
    #[cfg(test)]
    if std::env::var_os("ORPHEUS_TRACE_ENTITY_SIGHT").is_some() && world.tick%30==0 {
        eprintln!("SIGHT frame{} graph{:04X} source{:08X} point{point:?} forward{forward:?} radius{radius} angle{angle} cylinder{cylinder_radius} sight{sight_origin:?} visible{visible} candidates{candidates:?}",world.tick,site.graph,world.entity);
    }
    Some(candidates.into_iter().filter(|&entity|{
        let masks=["m_84065FD1","m_1E14CCA8","m_4EA686DB"]
            .map(|name|filter[name].as_u64().unwrap_or(0));
        let relationships=["m_27CF71D5","m_66747E7D","m_89831602"]
            .map(|name|filter[name].as_u64().unwrap_or(0));
        if relationships.iter().any(|&mask|mask&!7!=0) {return false;}
        let flags=world.entity_filter_flags(site,entity).unwrap_or(0);
        let admitted=if relationships.iter().all(|&mask|mask==0) {
            let [any,all,exclude]=masks;
            (any==0 || any==0x3fff_ffff || flags&any!=0) && flags&all==all && flags&exclude==0
        } else {
            let hostile=world.entities_hostile(site,world.entity,entity,false).unwrap_or(false);
            crate::script_expr::matches_native_filter_masks(flags,masks,relationships,
                hostile,world.entity==entity)
        };
        if !admitted {return false;}
        let Some(sight)=sight_origin.filter(|_|visible) else{return true;};
        frame.actor_pose(entity).is_some_and(|(position,_)|
            frame.aim_point_visible(sight,frame.actor_target_pose(entity,position)))
    }).map(|entity|crate::script_init::TrackedTarget {
        entity,surface_distance:frame.measured_actor_pose(entity)
            .map(|pose|pose.surface_distance(point,None)),
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_combat::{RoomSimulation,RoomSpatialNeeds};
    use std::sync::Arc;
    use serde_json::json;

    #[test]
    fn ordinary_actor_queries_keep_shape_and_sight_origins_separate() {
        let contract:Json=serde_json::from_str(include_str!(
            "../../../../fixtures/behavior/deployable-sight-origin-v1.json")).unwrap();
        let mut bots=crate::game_combat::tests::fixture_bots();
        let source=bots[0].entity;
        let target=bots[1].entity;
        bots[0].position=[0.;3];
        bots[1].position=[0.,0.,4.];
        let mut room=RoomSimulation::new(bots).unwrap();
        use crate::{collision_cache::{CollisionCache,Mesh,Triangle},collision_scene::CollisionScene};
        let cache=CollisionCache {
            header:serde_json::from_value(json!({"meshes":[[4,4]],"hulls":0,"models":0,
                "placements":0,"identifiers":[]})).unwrap(),
            meshes:vec![Mesh {
                vertices:vec![[-1.,-3.,2.],[1.,-3.,2.],[1.,3.,2.],[-1.,3.,2.]],
                triangles:[[0,1,2],[0,2,3],[2,1,0],[3,2,0]].into_iter()
                    .map(|corners|Triangle{corners,wings:[-1;3],mask:0xffff,surface:0}).collect(),
            }],hulls:vec![],models:vec![],placements:vec![],
        };
        room.enable_spatial_queries(false,Arc::new(CollisionScene::movement_probe(
            &cache,&Default::default()).unwrap()),RoomSpatialNeeds::Queries);
        let mut frame=room.capture_spatial_frame(10).unwrap().unwrap();
        // A script source is published but deliberately has no target capsule.
        Arc::make_mut(&mut frame).script_targets.get_mut(&source).unwrap().candidate_index=None;
        assert!(frame.actor_pose(source).is_some());
        assert!(frame.actor_identity(source).is_none());
        let graphs=super::super::tests::single_state_store(json!({
            "pos":1,"uid":1,"rid":1,"remote":-1,"class":"STUStatescriptState","state":0,
            "server_only":false,"client_only":false,"fields":{"m_2BBEEAB8":1}
        }));
        let (_,world)=super::super::start_entity_vm(graphs,1,source,0xa000_0101,None,1,
            0x0400_0000_0000_7110,[0.;3],None,10,Some(frame),None,Some(1),true);
        let world=world.unwrap();
        let site=Site{entity:source,instance:1,graph:1,node:Some(1)};
        for case in contract["cases"].as_array().unwrap() {
            let vec=|key:&str|serde_json::from_value::<Vec3>(case[key].clone()).unwrap();
            let found=world.cone_targets_with_sight_origin(site,0,vec("shape"),10.,
                case["angle"].as_f64().unwrap(),0.,case["yaw"].as_f64(),case["pitch"].as_f64(),
                Some(vec("sight")),true,&json!({})).expect("supported sight-origin query");
            assert_eq!(found.iter().any(|p|p.entity==target),case["target"].as_bool().unwrap(),"{case}");
        }
    }
}

//! Authored capsule placement using the same immutable geometry as the owner mover.

use super::RoomSpatialFrame;
use crate::{contact_cache::CapsulePose, script_init::CapsulePlacement};

impl RoomSpatialFrame {
    pub(crate) fn capsule_placement(
        &self,
        source: u32,
        request: CapsulePlacement,
    ) -> Option<Option<[f64; 3]>> {
        let probe = self.placement_bodies.get(&source)?;
        let CapsulePlacement { point, height, radius, vertical_offset, allow_adjustment } = request;
        if !point.into_iter().chain([height, radius, vertical_offset]).all(f64::is_finite)
            || radius <= 0.0 || height < 2.0 * radius
        {
            return Some(None);
        }
        let original = point.map(|value| value as f32);
        let height = height as f32;
        let radius = radius as f32;
        let offset = vertical_offset as f32;
        if !original.into_iter().chain([height,radius,offset]).all(f32::is_finite) {
            return Some(None);
        }
        let at = |point: [f32;3]| CapsulePose {
            position: [point[0],point[1]+offset,point[2]], radius, top: height-radius,
        };
        let fits = |point: [f32;3]| -> Option<bool> {
            let pose = at(point);
            probe.fresh_capsule(pose).fits(pose.radius,pose.top).ok()
        };
        // A caller that does not request the authored adjustment keeps the
        // exact anchor and only asks whether its capsule fits there.
        if !allow_adjustment {
            return fits(original).map(|clear| clear.then_some(at(original).position.map(f64::from)));
        }

        // 104319 CB3800 first bounds an anchor along the capsule's up axis.
        // The first-pass padding is radius/2 + 0.01, not an aim-ray range.
        let padding = radius * 0.5 + 0.01;
        let upper = height + offset + padding;
        let mut candidate = original;
        if upper.abs() >= padding {
            let direction = [0.0, f64::from(upper.signum()), 0.0];
            let hit = self.ground.checked_cast_ray_with_breakables(
                original.map(f64::from), direction, f64::from(upper.abs()),
                probe.collision_category(), self.breakables.as_deref(),
            )?;
            let distance = hit.map_or(upper.abs(), |hit| hit.distance as f32);
            if distance >= padding {
                candidate[1] += upper.signum() * (distance-padding);
            }
        }
        if fits(candidate)? {
            return Some(Some(at(candidate).position.map(f64::from)));
        }

        // CABCB0 grows the authored capsule about that anchor in three
        // one-third steps, using a 1.25 radius and a 1/60 query step. Reuse
        // the contact solver so floors, hulls, meshes and intact props all
        // contribute the same collision constraints as the character mover.
        let base = candidate;
        let grown_radius = radius * 1.25;
        for index in 1..=3 {
            let scale = index as f32 * (1.0_f32/3.0);
            let scaled_radius = grown_radius * scale;
            let bottom = (radius+offset) * scale;
            let top = (height-radius+offset) * scale;
            let feet_offset = bottom-scaled_radius;
            let pose = CapsulePose {
                position: [candidate[0], candidate[1]+feet_offset, candidate[2]],
                radius: scaled_radius, top: top-bottom+scaled_radius,
            };
            let mut growing = probe.fresh_capsule(pose);
            let placed = growing.move_capsule([0.0;3],1.0_f32/60.0).ok()?.position;
            candidate = [placed[0],placed[1]-feet_offset,placed[2]];
        }
        let delta = std::array::from_fn::<_,3,_>(|axis| candidate[axis]-base[axis]);
        let limit = (height-2.0*radius)*0.5 + grown_radius;
        if delta.iter().map(|value| value*value).sum::<f32>() >= limit*limit + 0.004
            || !fits(candidate)?
        {
            return Some(None);
        }
        // Reject a solution on the far side of a solid partition. The native
        // helper rechecks its adjusted anchor after the local solve too.
        if !self.ground.segment_clear_with_breakables(
            base.map(f64::from), candidate.map(f64::from), probe.collision_category(),
            self.breakables.as_deref(),
        )? {
            return Some(None);
        }
        Some(Some(at(candidate).position.map(f64::from)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet,sync::Arc};
    use crate::{
        contact_round::{RoundShape,Sphere},
        contact_world::{ContactWorld,StaticGeometry,StaticShape},
        game_combat::{RoomSimulation,tests::fixture_ground},
        game_projectiles::ImpactSpawn,
        mover::Mover,
        mover_settings::MoverSettings,
        script_graph::{GraphStore,RoomSpatialNeeds},
    };

    #[test]
    fn capsule_destination_rejects_solid_geometry_without_an_aim_ray() {
        let fixture:serde_json::Value=serde_json::from_str(include_str!(
            "../../../fixtures/behavior/capsule-placement-v1.json")).unwrap();
        let obstacle=&fixture["input"]["obstacle"];
        let shape=StaticShape::new(StaticGeometry::Round{shape:RoundShape::Sphere(Sphere{
            center:serde_json::from_value(obstacle["center"].clone()).unwrap(),
            radius:obstacle["radius"].as_f64().unwrap() as f32,
        }),mask:0x18},None).unwrap();
        let mover=Mover::new(MoverSettings::default(),Arc::new(ContactWorld::new(vec![shape]).unwrap()),
            [0.;3],0,0x18).unwrap();
        let mut room=RoomSimulation::new(Vec::new()).unwrap();
        room.enable_spatial_queries(false,Arc::new(fixture_ground()),RoomSpatialNeeds::Queries);
        let mut frame=Arc::try_unwrap(room.capture_spatial_frame(1).unwrap().unwrap()).ok().unwrap();
        frame.placement_bodies.insert(1,Arc::new(mover.placement_probe()));
        let request=|point|CapsulePlacement{point,height:2.,radius:0.55,vertical_offset:-1.1,allow_adjustment:false};
        let blocked: [f64;3]=serde_json::from_value(fixture["input"]["blocked_point"].clone()).unwrap();
        let clear: [f64;3]=serde_json::from_value(fixture["input"]["clear_point"].clone()).unwrap();
        assert_eq!(frame.capsule_placement(1,request(blocked)),Some(None));
        let Some(Some(actual))=frame.capsule_placement(1,request(clear)) else {panic!("clear authored destination rejected");};
        assert!((actual[1]-(clear[1]-1.1)).abs()<1e-8);
        assert_eq!(frame.capsule_placement(2,request(clear)),None,"no owner probe is unavailable");
        let adjusted: [f64;3]=serde_json::from_value(fixture["input"]["adjust_point"].clone()).unwrap();
        let mut adjusted_request=request(adjusted);
        adjusted_request.allow_adjustment=true;
        let Some(Some(destination))=frame.capsule_placement(1,adjusted_request) else {
            panic!("the local native capsule solve must clear a nearby walkable surface");
        };
        assert!(destination[1]>=obstacle["center"][1].as_f64().unwrap()+obstacle["radius"].as_f64().unwrap());
        assert!(destination[0].abs()<0.05 && destination[2].abs()<0.05);

        let deep=StaticShape::new(StaticGeometry::Round{shape:RoundShape::Sphere(Sphere{
            center:serde_json::from_value(obstacle["center"].clone()).unwrap(),
            radius:fixture["input"]["deep_solid_radius"].as_f64().unwrap() as f32,
        }),mask:0x18},None).unwrap();
        let solid=Mover::new(MoverSettings::default(),Arc::new(ContactWorld::new(vec![deep]).unwrap()),
            [0.;3],0,0x18).unwrap();
        frame.placement_bodies.insert(3,Arc::new(solid.placement_probe()));
        assert_eq!(frame.capsule_placement(3,adjusted_request),Some(None),"a deep solid cannot produce a nearby clear capsule");
    }

    #[test]
    fn noncandidate_projectile_ownership_uses_authored_component72() {
        let fixture:serde_json::Value=serde_json::from_str(include_str!(
            "../../../fixtures/behavior/projectile-owner-existence-v1.json")).unwrap();
        let graphs=Arc::new(GraphStore::from_json(fixture["bundle"].to_string().as_bytes()).unwrap());
        let mut room=RoomSimulation::new(Vec::new()).unwrap();
        room.set_script_graphs(graphs,1);
        room.set_script_codecs(Arc::new(crate::script_codecs::CodecTable::from_json(r#"{"classes":{}}"#).unwrap()));
        room.enable_spatial_queries(false,Arc::new(fixture_ground()),RoomSpatialNeeds::Queries);
        let owner=fixture["owner"].as_u64().unwrap() as u32;
        let mut actors=BTreeSet::new();
        for case in fixture["cases"].as_array().unwrap() {
            let definition=crate::accounts::parse_guid(case["definition"].as_str().unwrap()).unwrap();
            let wire=room.spawn_projectile_actor(owner,0,ImpactSpawn{definition,on_spawn_graph:None},[0.;3],0,1,true).unwrap();
            actors.insert(wire);
            let frame=room.capture_spatial_frame(1).unwrap().unwrap();
            assert!(frame.actor_alive(wire));
            assert!(!frame.candidates().iter().any(|candidate|candidate.entity==wire));
            assert_eq!(frame.actor_owner(wire),None,
                "an unknown source has no captured primary possessor");
            assert_eq!(frame.actor_creator(wire),Some(owner),
                "creator identity remains available independently of component72");
            assert_eq!(frame.actor_variable(wire,253),Some(crate::script_wire::Value::Float(10.0)));
        }
        assert_eq!(actors.len(),2);
    }
}

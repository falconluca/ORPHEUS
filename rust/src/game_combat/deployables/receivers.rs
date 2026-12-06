//! Model-space ray receivers for room pets and landed projectiles.

use std::sync::Arc;

use crate::{
    collision_index::{SceneTriangle, TriangleIndex},
    script_graph::{GraphStore, RaycastReceiver},
};

type Vec3 = [f64; 3];

#[derive(Debug)]
pub(super) struct ReceiverShape {
    pub(super) policy: RaycastReceiver,
    triangles: TriangleIndex,
}

impl ReceiverShape {
    pub(super) fn from_definition(graphs: &GraphStore, definition: u64) -> Option<Arc<Self>> {
        Self::new(graphs.raycast_receiver(definition)?.clone()).map(Arc::new)
    }

    fn new(policy: RaycastReceiver) -> Option<Self> {
        let triangles = TriangleIndex::new(policy.triangles.iter().map(|vertices| SceneTriangle {
            vertices: *vertices,
            mask: u16::MAX,
            surface: 0,
        })).ok()?;
        Some(Self { policy, triangles })
    }

    /// Return the actual surface intersection. Team eligibility and response
    /// policy belong to the caller; a pass-through query may use the same mesh.
    pub(super) fn cast(
        &self, position: Vec3, yaw: i32, pitch: i32, origin: Vec3,
        direction: Vec3, reach: f64,
    ) -> Option<(f64, Vec3)> {
        if !position.into_iter().chain(origin).chain(direction).all(f64::is_finite) {
            return None;
        }
        let basis = basis(yaw, pitch);
        let dot = |a: Vec3, b: Vec3| a.iter().zip(b).map(|(a,b)| a*b).sum();
        let offset = std::array::from_fn(|axis| origin[axis] - position[axis]);
        let local_origin = basis.map(|axis| dot(offset, axis));
        let local_direction = basis.map(|axis| dot(direction, axis));
        let hit = self.triangles.cast_ray(local_origin, local_direction, reach, u16::MAX).ok()??;
        let normal = std::array::from_fn(|axis| {
            hit.normal[0] * basis[0][axis]
                + hit.normal[1] * basis[1][axis]
                + hit.normal[2] * basis[2][axis]
        });
        Some((hit.distance, normal))
    }
}

fn basis(yaw: i32, pitch: i32) -> [Vec3; 3] {
    let unit = std::f64::consts::TAU / 65_536.0;
    let (sin_y, cos_y) = (f64::from(yaw) * unit).sin_cos();
    let (sin_p, cos_p) = (f64::from(pitch) * unit).sin_cos();
    [
        [cos_y, 0.0, -sin_y],
        [sin_y * sin_p, cos_p, cos_y * sin_p],
        [sin_y * cos_p, -sin_p, cos_y * cos_p],
    ]
}

pub(super) fn attached_origin(position: Vec3, yaw: i32, offset: Vec3) -> Vec3 {
    // Create transmits the attachment's offset in the parent's model space.
    // The parent body root uses yaw; the receiver keeps its own script pitch.
    let [right, up, forward] = basis(yaw, 0);
    std::array::from_fn(|axis| position[axis] + right[axis]*offset[0]
        + up[axis]*offset[1] + forward[axis]*offset[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn fixture() -> Value {
        serde_json::from_str(include_str!(
            "../../../../fixtures/behavior/native-receiver-mesh-v1.json"
        )).unwrap()
    }

    #[test]
    fn native_receiver_mesh_keeps_lower_edges_holes_and_pitched_pose() {
        let fixture = fixture();
        for case in fixture["cases"].as_array().unwrap() {
            let receiver = ReceiverShape::new(serde_json::from_value(json!({
                "model":"000000007101.00C","resource":"000000007102.098",
                "triangles": fixture[case["mesh"].as_str().unwrap()],
                "default_flags":case["default_flags"]
            })).unwrap()).unwrap();
            let vector = |key| serde_json::from_value::<Vec3>(case[key].clone()).unwrap();
            let hit = receiver.policy.has_default_response().then(|| receiver.cast(
                vector("position"),case["yaw"].as_i64().unwrap() as i32,
                case["pitch"].as_i64().unwrap() as i32,vector("origin"),
                vector("direction"),case["reach"].as_f64().unwrap()
            )).flatten();
            if let Some(distance) = case["distance"].as_f64() {
                let (actual,normal) = hit.unwrap_or_else(||panic!("missing intersection: {}",case["name"]));
                assert!((actual-distance).abs()<1e-8,"{}: {actual} != {distance}",case["name"]);
                if let Some(expected) = case["normal"].as_array() {
                    for axis in 0..3 {
                        assert!((normal[axis]-expected[axis].as_f64().unwrap()).abs()<1e-8,
                            "{}: normal {normal:?}",case["name"]);
                    }
                }
            } else {
                assert!(hit.is_none(),"unexpected receiver hit: {} {hit:?}",case["name"]);
            }
        }
    }

    #[test]
    fn room_receivers_keep_surface_shape_across_health_and_lifetime() {
        use crate::{game_combat::RoomSimulation, game_projectiles::ImpactSpawn, vitals::Vitals};
        let fixture = fixture();
        let policy = json!({"model":"000000007101.00C","resource":"000000007102.098",
            "triangles":fixture["panel"],"default_flags":7});
        let pass_through = json!({"model":"000000007101.00C","resource":"000000007102.098",
            "triangles":fixture["panel"],"default_flags":0});
        let bundle = json!({
            "version":1,"graphs":[],"bodies":{},"missing":[],
            "entities":{"0x0400000000007102":{
                "name":"Synthetic receiver","graphs":[],"manager":null,"weapons":[],
                "raycast_receiver":policy
            }},
            "persistent_projectiles":{
                "0x0400000000007103":{"graphs":[],"components":[],"raycast_receiver":policy},
                "0x0400000000007104":{"graphs":[],"components":[],"raycast_receiver":pass_through}
            }
        });
        let graphs=Arc::new(GraphStore::from_json(&serde_json::to_vec(&bundle).unwrap()).unwrap());
        let cast=|room:&RoomSimulation,team,ffa| room.probe_barrier_ray(
            Some(team),ffa,[0.,1.1,0.],[0.,0.,1.],10.);
        for health in [1.,900.] {
            let mut room=RoomSimulation::new(Vec::new()).unwrap();
            room.script_graphs=Some((Arc::clone(&graphs),0));
            let wire=0xc008_7102;
            room.spawn_room_pet(0xa000_0101,0,wire,0x0400_0000_0000_7102,None,
                [0.,3.,5.],0,Some(health),None,1);
            assert!(room.room_pets[&wire].component.is_none(),"receiver must not depend on a VM");
            let hit=cast(&room,1,false).expect("native lower edge must intercept regardless of HP");
            assert_eq!((hit.0,hit.1,hit.2),(wire,true,5.));
            assert!(cast(&room,0,false).is_none(),"allied shots must pass");
            assert!(cast(&room,0,true).is_some(),"FFA must use ordinary hostile admission");
            room.damage_barrier_or_deployable(wire,true,health,0xa000_0201,2,
                std::time::Duration::ZERO);
            assert!(cast(&room,1,false).is_none(),"a destroyed mesh must stop intercepting");
        }
        for (definition,blocks) in [(0x0400_0000_0000_7103,true),(0x0400_0000_0000_7104,false)] {
            let mut room=RoomSimulation::new(Vec::new()).unwrap();
            room.script_graphs=Some((Arc::clone(&graphs),0));
            let wire=room.spawn_projectile_actor(0xa000_0101,0,
                ImpactSpawn{definition,on_spawn_graph:None},[0.,3.,5.],0,1,false).unwrap();
            room.room_deployables.get_mut(&wire).unwrap().vitals=Some(Vitals::new(900.,0.,0.));
            assert_eq!(cast(&room,1,false).is_some(),blocks,
                "default response must not be inferred from this object's HP");
        }
    }

    #[test]
    fn receiver_metadata_is_shared_by_bodies_and_projectile_definitions() {
        let fixture = fixture();
        let policy = json!({"model":"000000007101.00C","resource":"000000007102.098",
            "triangles":fixture["panel"],"default_flags":7});
        let mut bundle = json!({
            "version":1,"graphs":[],"bodies":{},"entities":{},"missing":[],
            "persistent_projectiles":{"0x0400000000007103":{
                "graphs":[],"components":[],"raycast_receiver":policy
            }}
        });
        let body = json!({"name":"Synthetic receiver","graphs":[],"manager":null,"weapons":[],
            "raycast_receiver":policy});
        bundle["bodies"]["0x0400000000007101"] = body.clone();
        bundle["entities"]["0x0400000000007102"] = body;
        let graphs=GraphStore::from_json(&serde_json::to_vec(&bundle).unwrap()).unwrap();
        for index in 0x7101..=0x7103 {
            let shape = ReceiverShape::from_definition(&graphs,0x0400_0000_0000_0000|index).unwrap();
            assert_eq!(shape.policy.default_flags,7);
            assert!(shape.cast([0.;3],0,0,[0.,-1.9,-4.],[0.,0.,1.],8.).is_some());
        }
    }
}

use super::*;
use orpheus_collision::collision_index::{SceneTriangle, TriangleIndex};

#[test]
#[ignore = "requires the 104319 pet records and private receiver model"]
fn prepared_reinhardt_barrier_records_and_model_space_rays() {
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let graphs = assets.graphs();
    let field = graphs.entity_body(0x0400_0000_0000_011a).unwrap();
    assert!(
        field
            .graphs
            .iter()
            .any(|binding| binding.graph == Some(0x25b4))
    );
    // The native 011A blueprint owns its scriptless 0262 effect child; the
    // server only needs the pet's own simulation and component metadata.
    assert_eq!(field.pet_component_absent, Some(false));
    let hardpoints = graphs.bodies()[&0x0400_0000_0000_0024]
        .model_hardpoints(0)
        .unwrap();
    assert!(hardpoints.contains(&0x0dc0_0000_0000_0029));
    let bytes = std::fs::read(std::env::var_os("ORPHEUS_BARRIER_MODEL").unwrap()).unwrap();
    let mesh: Json = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(mesh["build"], 104319);
    assert_eq!(mesh["model"], "000000000A3C.00C");
    assert_eq!(mesh["parent_bone"], 0x8c);
    let triangles: Vec<[f64; 9]> = serde_json::from_value(mesh["triangles"].clone()).unwrap();
    assert_eq!(triangles.len(), 192);
    let index = TriangleIndex::new(triangles.into_iter().map(
        |[ax, ay, az, bx, by, bz, cx, cy, cz]| SceneTriangle {
            vertices: [[ax, ay, az], [bx, by, bz], [cx, cy, cz]],
            mask: u16::MAX,
            surface: 0,
        },
    ))
    .unwrap();
    // Independent Python RayWorld measurements, in the shield's own coordinates.
    for (origin, dz, distance) in [
        ([0., 0., -5.], 1., Some(4.99311)),
        ([0., 0., 5.], -1., Some(4.97816)),
        ([2., 0., 5.], -1., Some(5.14064)),
        ([4., 0., 5.], -1., None),
        ([0., 3., 5.], -1., None),
    ] {
        let hit = index.cast_ray(origin, [0., 0., dz], 10., u16::MAX).unwrap();
        match distance {
            Some(expected) => assert!((hit.unwrap().distance - expected).abs() < 0.0001),
            None => assert!(hit.is_none()),
        }
    }
}

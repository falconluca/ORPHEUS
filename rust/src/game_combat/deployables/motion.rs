//! Physical travel requested by authored states on persistent projectile actors.
use super::*;
use crate::script_init::{MoveOutcome, MoveToKey};

#[derive(Default)]
pub(super) struct ScriptMotion {
    pub(super) radius: f32,
    pub(super) controlled: bool,
    pub(super) velocity: Vec3,
    completed: Option<MoveToKey>,
}

impl RoomDeployable {
    pub(in crate::game_combat) fn set_script_motion_radius(&mut self, radius: f32) {
        if radius.is_finite() && radius >= 0.0 {
            self.script_motion.radius = radius;
        }
    }

    pub(super) fn advance_script_motion(&mut self, tick: u32, dt: f64) {
        if self.vitals.as_ref().is_some_and(|v| v.death().is_some())
            || self
                .world
                .as_ref()
                .is_some_and(|world| world.retire_requested)
        {
            self.script_motion.velocity = [0.; 3];
            return;
        }
        if self.native_projectile_token.is_some() && !self.projectile_controller_stopped() {
            return;
        }
        let Some((component, world)) = self.component.as_mut().zip(self.world.as_mut()) else {
            self.script_motion.velocity = [0.; 3];
            return;
        };
        let Some(snapshot) = component.snapshot() else {
            return;
        };
        let mut requests = snapshot.instances.iter().flat_map(|(&instance, branch)| {
            branch.states.iter().filter_map(move |(&raw, state)| {
                let (destination, speed) = state.move_request()?;
                Some((
                    MoveToKey {
                        instance,
                        raw,
                        activation: state.activation,
                        start_ms: state.start_ms,
                    },
                    branch.graph,
                    destination,
                    speed,
                ))
            })
        });
        let request = requests.next();
        let ambiguous = requests.next().is_some();
        drop(requests);
        self.script_motion.velocity = [0.; 3];
        let Some((key, graph, destination, speed)) = request.filter(|_| !ambiguous) else {
            return;
        };
        if self.script_motion.completed == Some(key) || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.script_motion.controlled = true;
        let delta = std::array::from_fn::<_, 3, _>(|i| destination[i] - self.position[i]);
        let distance = crate::static_ray::norm(delta);
        if !distance.is_finite() || !speed.is_finite() || speed < 0.0 {
            return;
        }
        let (point, outcome) = if distance <= 1e-6 {
            (destination, Some(MoveOutcome::Arrived))
        } else {
            let travel = (speed * dt).min(distance);
            if travel <= 0.0 {
                return;
            }
            let direction = delta.map(|axis| axis / distance);
            let Some(frame) = world.spatial_frame.as_deref() else {
                return;
            };
            let site = Site {
                entity: world.entity,
                instance: key.instance,
                graph,
                node: world
                    .graphs
                    .graph(graph)
                    .and_then(|g| g.state(usize::from(key.raw)))
                    .map(|n| n.pos),
            };
            let hit = if self.script_motion.radius > 0.0 {
                // The same scene and authored terrain radius as the original
                // projectile sweep, including intact breakable geometry.
                let Some(body) = frame
                    .placement_bodies
                    .get(&self.owner)
                    .or_else(|| frame.placement_bodies.values().next())
                else {
                    return;
                };
                let end = crate::static_ray::along(self.position, direction, travel);
                let Ok(hit) = body.world().projectile_sweep_with_breakables(
                    crate::contact_gjk::sweep::MeshProbe {
                        points: &[[0.; 3]],
                        radius: self.script_motion.radius,
                        start: self.position.map(|axis| axis as f32),
                        end: end.map(|axis| axis as f32),
                        category: frame.terrain_category(),
                    },
                    frame.breakables.as_deref(),
                ) else {
                    return;
                };
                hit.map(|hit| {
                    (
                        travel * f64::from(hit.hit.fraction),
                        hit.hit.normal.map(f64::from),
                    )
                })
            } else {
                let Some(hit) = frame.ray_cast(site, tick, self.position, direction, travel) else {
                    return;
                };
                hit.map(|hit| (hit.distance, hit.normal))
            };
            // The native cast already rejects initial overlap and separating
            // motion. Keep its nearest hit: discarding it here could hide a
            // second obstacle in the same segment.
            if let Some((at, _)) = hit {
                let at = (at - 1e-4).clamp(0.0, travel);
                (
                    crate::static_ray::along(self.position, direction, at),
                    Some(MoveOutcome::Blocked),
                )
            } else {
                (
                    crate::static_ray::along(self.position, direction, travel),
                    (travel >= distance).then_some(MoveOutcome::Arrived),
                )
            }
        };
        self.script_motion.velocity = if outcome.is_some() {
            [0.; 3]
        } else {
            std::array::from_fn(|i| (point[i] - self.position[i]) / dt)
        };
        self.position = point;
        world.position = point;
        if let Some(pose) = world.projectile_pose.as_mut() {
            pose.position = point;
            pose.velocity = self.script_motion.velocity;
            pose.frame = Some(tick);
        }
        if let Some(outcome) = outcome {
            if component
                .queue_move_result(tick.saturating_add(1), key, outcome)
                .is_ok()
            {
                self.script_motion.completed = Some(key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        collision_cache::{CollisionCache, Mesh, Triangle},
        collision_scene::CollisionScene,
        contact_body::CharacterBody,
        contact_cache::CapsulePose,
        contact_world::ContactWorld,
    };
    use serde_json::json;

    fn fixture_room(placement: &Json, fixture: &Json, blocked: bool) -> (RoomSimulation, u32) {
        fixture_room_with_surfaces(placement, fixture, blocked, false, false)
    }

    fn fixture_room_with_surfaces(
        placement: &Json,
        fixture: &Json,
        blocked: bool,
        overlap_floor: bool,
        ceiling: bool,
    ) -> (RoomSimulation, u32) {
        let graphs =
            Arc::new(GraphStore::from_json(fixture["bundle"].to_string().as_bytes()).unwrap());
        let x = if blocked {
            fixture["input"]["wall_x"].as_f64().unwrap() as f32
        } else {
            1000.
        };
        let mut vertices = vec![[x, -5., -5.], [x, 5., -5.], [x, 5., 5.], [x, -5., 5.]];
        let mut triangles = vec![
            Triangle {
                corners: [0, 1, 2],
                wings: [-1; 3],
                mask: 0x18,
                surface: 0,
            },
            Triangle {
                corners: [0, 2, 3],
                wings: [-1; 3],
                mask: 0x18,
                surface: 0,
            },
        ];
        for y in overlap_floor
            .then(|| fixture["input"]["overlapped_floor_y"].as_f64().unwrap() as f32)
            .into_iter()
            .chain(ceiling.then(|| fixture["input"]["ceiling_y"].as_f64().unwrap() as f32))
        {
            let first = vertices.len() as i32;
            vertices.extend([[-5., y, -5.], [-5., y, 5.], [5., y, 5.], [5., y, -5.]]);
            triangles.extend([
                Triangle {
                    corners: [first, first + 1, first + 2],
                    wings: [-1; 3],
                    mask: 0x18,
                    surface: 0,
                },
                Triangle {
                    corners: [first, first + 2, first + 3],
                    wings: [-1; 3],
                    mask: 0x18,
                    surface: 0,
                },
            ]);
        }
        let cache = CollisionCache {
            header: serde_json::from_value(
                json!({"meshes":[[vertices.len(),triangles.len()]],"hulls":0,"models":0,"placements":0,"identifiers":[]}),
            ).unwrap(),
            meshes:vec![Mesh{vertices,triangles}],hulls:vec![],models:vec![],placements:vec![],
        };
        let rays = Arc::new(CollisionScene::movement_probe(&cache, &Default::default()).unwrap());
        let contacts =
            Arc::new(ContactWorld::from_movement_cache(cache, &Default::default()).unwrap());
        let owner = 0xa0000101;
        let mut room = RoomSimulation::new(Vec::new()).unwrap();
        room.set_script_graphs(graphs, 1);
        room.enable_spatial_queries(false, rays, super::super::super::RoomSpatialNeeds::Queries);
        room.prepare_spatial_frame(10).unwrap();
        let frame = &mut room.spatial_frame.as_mut().unwrap().1;
        Arc::make_mut(frame).placement_bodies.insert(
            owner,
            Arc::new(CharacterBody::new(
                contacts,
                CapsulePose {
                    position: [0.; 3],
                    radius: 0.4,
                    top: 1.4,
                },
                0x18,
            )),
        );
        let start = serde_json::from_value(fixture["input"]["start"].clone()).unwrap();
        let wire = room
            .spawn_projectile_actor(
                owner,
                0,
                ImpactSpawn {
                    definition: placement["definition"].as_u64().unwrap(),
                    on_spawn_graph: None,
                },
                start,
                0,
                10,
                false,
            )
            .unwrap();
        let dep = room.room_deployables.get_mut(&wire).unwrap();
        dep.bind_projectile_controller(crate::game_projectiles::ProjectileToken::server_only(1));
        // Unit placement starts at the native ballistic-to-script handoff;
        // the prepared Blizzard input test exercises the real059D notification.
        dep.projectile_termination_queued = true;
        dep.set_script_motion_radius(fixture["input"]["radius"].as_f64().unwrap() as f32);
        (room, wire)
    }

    #[test]
    fn persistent_move_to_travels_with_native_radius_and_reports_arrival_or_blockage() {
        let fixture: Json = serde_json::from_str(include_str!(
            "../../../../fixtures/behavior/statescript-move-to-duration-v1.json"
        ))
        .unwrap();
        for placement in fixture["placements"].as_array().unwrap() {
            for blocked in [false, true] {
                let (mut room, wire) = fixture_room(placement, &fixture, blocked);
                let raw = placement["move_raw"].as_u64().unwrap() as u16;
                assert_eq!(room.room_deployables[&wire].position, [0., 1., 0.]);
                room.advance_deployables(11);
                let (_, _, _, point, velocity) = room
                    .settled_scripted_projectile_positions()
                    .find(|(actor, ..)| *actor == wire)
                    .unwrap();
                assert!(
                    point[0] > 0. && point[0] < 0.3,
                    "first pose must travel, not snap: {point:?}"
                );
                assert!(
                    (velocity[0] - 10.).abs() < 1e-5,
                    "native correction carries motion: {velocity:?}"
                );
                for tick in 12..=30 {
                    room.advance_deployables(tick);
                }
                let dep = &room.room_deployables[&wire];
                let snapshot = dep.component.as_ref().unwrap().snapshot().unwrap();
                assert!(!snapshot.instances[&1].states[&raw].active);
                assert_eq!(
                    snapshot.variables.get(&8171),
                    Some(&Value::Integer(1)),
                    "physical outcome must fire OnEnd"
                );
                if blocked {
                    assert!(
                        dep.position[0] > 0.8 && dep.position[0] < 0.999,
                        "radius sweep must stop before the wall: {:?}",
                        dep.position
                    );
                    assert_eq!(snapshot.variables.get(&8172), None);
                    assert_eq!(snapshot.variables.get(&8173), Some(&Value::Integer(1)));
                } else {
                    assert_eq!(dep.position, [2., 1., 0.]);
                    assert_eq!(snapshot.variables.get(&8172), Some(&Value::Integer(1)));
                    assert_eq!(snapshot.variables.get(&8173), None);
                }
                assert_eq!(
                    dep.world.as_ref().unwrap().position,
                    dep.position,
                    "VM and published actor share one pose"
                );
                assert_eq!(
                    dep.script_motion.velocity, [0.; 3],
                    "terminal correction must stop native extrapolation"
                );
                assert!(snapshot.diagnostics.is_empty());
            }
        }
    }

    #[test]
    fn persistent_move_to_expiry_retires_motion_and_never_fabricates_arrival() {
        let fixture: Json = serde_json::from_str(include_str!(
            "../../../../fixtures/behavior/statescript-move-to-duration-v1.json"
        ))
        .unwrap();
        for placement in fixture["placements"].as_array().unwrap() {
            let (mut room, wire) = fixture_room(placement, &fixture, false);
            let expiry = fixture["input"]["expiry_ticks"].as_u64().unwrap() as u32;
            room.room_deployables.get_mut(&wire).unwrap().max_ticks = expiry;
            for tick in 11..10 + expiry {
                room.advance_deployables(tick);
                let dep = &room.room_deployables[&wire];
                assert!(dep.position[0] < 2.);
                assert_eq!(
                    dep.component
                        .as_ref()
                        .unwrap()
                        .snapshot()
                        .unwrap()
                        .variables
                        .get(&8171),
                    None
                );
            }
            room.advance_deployables(10 + expiry);
            assert!(!room.room_deployables.contains_key(&wire));
            assert!(room.take_retired_enemies().contains(&wire));
            for tick in 11 + expiry..=30 {
                room.advance_deployables(tick);
            }
            assert!(
                room.settled_scripted_projectile_positions()
                    .all(|(actor, ..)| actor != wire)
            );
            assert!(
                room.scripted_health.is_empty(),
                "expiry must not create combat effects"
            );
        }
    }

    #[test]
    fn persistent_move_to_leaves_overlapped_floor_but_keeps_the_nearest_wall_and_ceiling() {
        let fixture: Json = serde_json::from_str(include_str!(
            "../../../../fixtures/behavior/statescript-move-to-duration-v1.json"
        ))
        .unwrap();
        let radius = fixture["input"]["radius"].as_f64().unwrap();
        let start_y = fixture["input"]["start"][1].as_f64().unwrap();
        let separation = start_y - fixture["input"]["overlapped_floor_y"].as_f64().unwrap();
        assert!(
            separation > 0. && separation < radius,
            "precondition: sphere overlaps the floor"
        );
        for placement in fixture["placements"].as_array().unwrap() {
            for obstacle in ["none", "wall", "ceiling"] {
                let mut case = fixture.clone();
                if obstacle == "ceiling" {
                    let graph = case["bundle"]["graphs"]
                        .as_array_mut()
                        .unwrap()
                        .iter_mut()
                        .find(|graph| graph["index"] == placement["graph"])
                        .unwrap();
                    let node = graph["nodes"]
                        .as_array_mut()
                        .unwrap()
                        .iter_mut()
                        .find(|node| node["pos"] == placement["move_pos"])
                        .unwrap();
                    node["fields"]["m_865F3D01"] =
                        json!({"$":"STUConfigVarVec3","m_value":{"X":0,"Y":3,"Z":0}});
                }
                let (mut room, wire) = fixture_room_with_surfaces(
                    placement,
                    &case,
                    obstacle == "wall",
                    true,
                    obstacle == "ceiling",
                );
                room.advance_deployables(11);
                let first = room.room_deployables[&wire].position;
                if obstacle == "ceiling" {
                    let ceiling = fixture["input"]["ceiling_y"].as_f64().unwrap();
                    assert!(
                        first[1] > start_y + 0.05 && first[1] < ceiling - radius * 0.5,
                        "the first step must leave the floor and hit the ceiling in that same segment: {first:?}"
                    );
                } else {
                    assert!(
                        first[0] > 0.1,
                        "initial floor overlap must not prevent travel: {first:?}"
                    );
                }
                for tick in 12..=30 {
                    room.advance_deployables(tick);
                }
                let dep = &room.room_deployables[&wire];
                let vars = &dep
                    .component
                    .as_ref()
                    .unwrap()
                    .snapshot()
                    .unwrap()
                    .variables;
                assert_eq!(vars.get(&8171), Some(&Value::Integer(1)));
                if obstacle == "none" {
                    assert_eq!(dep.position, [2., 1., 0.]);
                    assert_eq!(vars.get(&8172), Some(&Value::Integer(1)));
                    assert_eq!(vars.get(&8173), None);
                } else {
                    let (axis, boundary) = if obstacle == "wall" {
                        (0, fixture["input"]["wall_x"].as_f64().unwrap())
                    } else {
                        (1, fixture["input"]["ceiling_y"].as_f64().unwrap())
                    };
                    assert!(
                        dep.position[axis] < boundary - radius * 0.5,
                        "floor contact cannot hide the next {obstacle}: {:?}",
                        dep.position
                    );
                    assert_eq!(vars.get(&8172), None);
                    assert_eq!(vars.get(&8173), Some(&Value::Integer(1)));
                }
                assert_eq!(dep.script_motion.velocity, [0.; 3]);
            }
        }
    }
}

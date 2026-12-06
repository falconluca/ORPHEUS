//! Authored pass-through receivers transfer outgoing combat modifiers to a shot.
//! Query 010B is the native ray/projectile crossing channel; neither health nor
//! a hero identifier determines eligibility or the amplification amount.

use super::*;
use crate::game_hitscan::{DamageTags, RayModifier, SurfaceCrossing};

const DAMAGE: u64 = 0x0d80_0000_0000_0317;
const HEAL: u64 = 0x0d80_0000_0000_0319;

struct Surface {
    entity: u32,
    receiver: Arc<receivers::ReceiverShape>,
    position: Vec3,
    yaw: i32,
    pitch: i32,
    modifiers: Vec<RayModifier>,
}

pub(crate) struct AmplificationSurfaces(Vec<Surface>);

impl AmplificationSurfaces {
    pub(crate) fn crossings(
        &self,
        origin: Vec3,
        direction: Vec3,
        reach: f64,
    ) -> Vec<SurfaceCrossing> {
        let mut hits: Vec<_> = self
            .0
            .iter()
            .filter_map(|surface| {
                let (distance, _) = surface.receiver.cast(
                    surface.position,
                    surface.yaw,
                    surface.pitch,
                    origin,
                    direction,
                    reach,
                )?;
                Some(SurfaceCrossing {
                    distance,
                    receiver: surface.entity,
                    modifiers: surface.modifiers.clone(),
                })
            })
            .collect();
        hits.sort_by(|a, b| {
            a.distance
                .total_cmp(&b.distance)
                .then_with(|| a.receiver.cmp(&b.receiver))
        });
        hits
    }
}

fn crossing_receiver(receiver: &receivers::ReceiverShape) -> bool {
    receiver.policy.overrides.iter().any(|entry| {
        entry
            .queries
            .iter()
            .any(|query| query.eq_ignore_ascii_case("00000000010B.097"))
            && entry.flags_8eb25f67 == Some(1)
            && entry.flags_c258455a == Some(1)
    })
}

fn identifier_array(node: &crate::script_graph::Node, field: &str) -> Option<DamageTags> {
    let mut tags = DamageTags::EMPTY;
    let Some(rows) = node.field(field).filter(|rows| !rows.is_null()) else {
        return Some(tags);
    };
    for row in rows.as_array()? {
        let tag = asset_guid(row).filter(|&tag| tag != 0)?;
        if !tags.push(tag) {
            return None;
        }
    }
    Some(tags)
}

fn modifiers(component: &Component, world: &mut DeployableWorld) -> Vec<RayModifier> {
    let Some(snapshot) = component.snapshot() else {
        return Vec::new();
    };
    let entries: Vec<_> = world
        .combat_mods
        .iter()
        .map(|(&site, &entry)| (site, entry))
        .collect();
    let mut modifiers = Vec::new();
    for (site, entry) in entries {
        if !matches!(entry.stat, DAMAGE | HEAL) {
            continue;
        }
        let Some(node) = world
            .graphs
            .graph(site.graph)
            .and_then(|graph| graph.node(site.node?))
        else {
            continue;
        };
        let Some(raw) = node.state else {
            continue;
        };
        if !snapshot
            .instances
            .get(&site.instance)
            .and_then(|instance| instance.states.get(&raw))
            .is_some_and(|state| state.active)
        {
            continue;
        }
        // These authored entity/predicate filters need their own hit context.
        // Do not broaden a filter that this crossing host cannot yet evaluate.
        if ["m_5E6F1B8B", "m_6AA5D70F", "m_893AABFC", "m_E9517777"]
            .into_iter()
            .any(|field| node.field(field).is_some_and(|value| !value.is_null()))
        {
            continue;
        }
        let Some((required, excluded, added)) = identifier_array(node, "m_F60AA143")
            .zip(identifier_array(node, "m_5CFFCBAE"))
            .zip(identifier_array(node, "m_029060AC"))
            .map(|((required, excluded), added)| (required, excluded, added))
        else {
            continue;
        };
        let source_config = node.field("m_F7872851").cloned().unwrap_or(Json::Null);
        let source = if source_config.is_null() {
            None
        } else {
            component
                .evaluate_state_config(site.instance, raw, &source_config, world)
                .ok()
                .and_then(|value| match value {
                    Value::Entity(entity) if valid_entity(entity) => Some(entity),
                    _ => None,
                })
        };
        modifiers.push(RayModifier {
            stat: entry.stat,
            multiplicative: entry.multiplicative,
            value: entry.value,
            required,
            excluded,
            added,
            source,
        });
    }
    modifiers
}

impl RoomSimulation {
    /// Freeze the physical flight's bounded outgoing context before its actor
    /// handles contact/expiry. Existing queued requests retain their own Arc.
    pub(in crate::game_combat) fn refresh_projectile_amplification(&mut self,flight:bevy_ecs::entity::Entity) {
        let Some(active)=self.world.get::<super::super::AdmittedFlight>(flight) else {return;};
        let Some(actor)=active.flight.script_entity else {return;};
        let context=active.flight.amplification();
        let Some(world)=self.room_deployables.get_mut(&actor).and_then(|dep|dep.world.as_mut()) else {return;};
        world.projectile_combat_owner=active.flight.combat_owner().map(|(owner,_)|owner);
        if !context.is_empty() && world.projectile_amplification.as_deref()!=Some(context) {
            world.projectile_amplification=Some(Arc::new(context.clone()));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::game_combat) fn amplify_ray_impact(
        &mut self,
        source: u32,
        team: Option<u8>,
        ffa: bool,
        tick: u32,
        origin: Vec3,
        direction: Vec3,
        impact: &mut crate::game_hitscan::Impact,
        healing: bool,
    ) {
        let mut amplification = crate::game_hitscan::RayAmplification::default();
        for crossing in self
            .amplification_surfaces(source, team, ffa, tick)
            .crossings(origin, direction, impact.distance)
        {
            amplification.cross(crossing);
        }
        amplification.apply(impact, healing);
    }

    pub(in crate::game_combat) fn amplification_surfaces(
        &mut self,
        source: u32,
        team: Option<u8>,
        ffa: bool,
        tick: u32,
    ) -> AmplificationSurfaces {
        let admitted = |owner, surface_team| {
            if ffa {
                owner == source
            } else {
                team == Some(surface_team)
            }
        };
        let mut surfaces = Vec::new();
        for (&wire, pet) in &mut self.room_pets {
            if !admitted(pet.owner, pet.team)
                || pet.hidden_by_script
                || pet.vitals.as_ref().is_some_and(|hp| hp.death().is_some())
                || (pet.attach.is_none() && !pet.world_movement)
            {
                continue;
            }
            let Some(receiver) = pet
                .receiver
                .as_ref()
                .filter(|receiver| crossing_receiver(receiver))
            else {
                continue;
            };
            let Some((component, world)) = pet.component.as_ref().zip(pet.world.as_mut()) else {
                continue;
            };
            if world.retire_requested {
                continue;
            }
            let modifiers = modifiers(component, world);
            if modifiers.is_empty() {
                continue;
            }
            let position = if pet.attach.is_some() {
                receivers::attached_origin(
                    pet.position,
                    pet.yaw,
                    pet.local_offset.unwrap_or([0.; 3]),
                )
            } else {
                pet.position
            };
            surfaces.push(Surface {
                entity: wire,
                receiver: Arc::clone(receiver),
                position,
                yaw: pet.yaw,
                pitch: pet.script_pitch,
                modifiers,
            });
        }
        for (&wire, dep) in &mut self.room_deployables {
            if !admitted(dep.owner, dep.team) || dep.is_expired(tick) {
                continue;
            }
            let Some(receiver) = dep
                .receiver
                .as_ref()
                .filter(|receiver| crossing_receiver(receiver))
            else {
                continue;
            };
            let Some((component, world)) = dep.component.as_ref().zip(dep.world.as_mut()) else {
                continue;
            };
            let pitch = world
                .projectile_pose
                .or_else(|| world.character_pose.map(|(pose, _)| pose))
                .map_or(0, |pose| pose.pitch);
            let modifiers = modifiers(component, world);
            if modifiers.is_empty() {
                continue;
            }
            surfaces.push(Surface {
                entity: wire,
                receiver: Arc::clone(receiver),
                position: dep.position,
                yaw: dep.yaw,
                pitch,
                modifiers,
            });
        }
        AmplificationSurfaces(surfaces)
    }
}

#[cfg(test)]
mod tests;

// Inspect both the live admitted surface and the independently received model
// transform. This probe never applies damage or changes the modifier ledger.
#[cfg(test)]
impl RoomSimulation {
    pub(crate) fn amplification_receiver_probe_for_test(&mut self,entity:u32,source:u32,tick:u32,
        ray:[Vec3;2],wire_pose:Option<(Vec3,[f64;4],Vec3)>)->serde_json::Value {
        use serde_json::json;
        let [origin,end]=ray;let delta:Vec3=std::array::from_fn(|i|end[i]-origin[i]);
        let reach=delta.iter().map(|v|v*v).sum::<f64>().sqrt();
        if reach<=0. {return json!({"error":"empty actual shot ray"});}
        let direction=delta.map(|v|v/reach);
        let direct=self.room_pets.get(&entity).map(|pet| {
            let position=if pet.attach.is_some(){receivers::attached_origin(pet.position,pet.yaw,pet.local_offset.unwrap_or([0.;3]))}else{pet.position};
            let receiver=pet.receiver.as_ref();
            let physical_hit=receiver.and_then(|r|r.cast(position,pet.yaw,pet.script_pitch,origin,direction,reach));
            let mut wire_hit=None;let mut local_bounds=None;let mut wire_bounds=None;
            if let Some(receiver)=receiver {
                let bounds=|points:Vec<Vec3>|std::array::from_fn::<_,2,_>(|side|std::array::from_fn::<_,3,_>(|axis|
                    points.iter().map(|p|p[axis]).reduce(|a,b|if side==0{a.min(b)}else{a.max(b)}).unwrap()));
                local_bounds=Some(bounds(receiver.policy.triangles.iter().flatten().copied().collect()));
                if let Some((at,q,scale))=wire_pose {
                    let cross=|a:Vec3,b:Vec3|[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
                    let vertices:Vec<_>=receiver.policy.triangles.iter().map(|triangle|triangle.map(|point|{
                        let point=std::array::from_fn::<_,3,_>(|i|point[i]*scale[i]);let xyz=[q[0],q[1],q[2]];
                        let twice=cross(xyz,point).map(|v|2.*v);let extra=cross(xyz,twice);
                        std::array::from_fn::<_,3,_>(|i|at[i]+point[i]+q[3]*twice[i]+extra[i])
                    })).collect();
                    wire_bounds=Some(bounds(vertices.iter().flatten().copied().collect()));
                    let triangles=vertices.into_iter().map(|vertices|crate::collision_index::SceneTriangle{vertices,mask:u16::MAX,surface:0});
                    wire_hit=crate::collision_index::TriangleIndex::new(triangles).unwrap()
                        .cast_ray(origin,direction,reach,u16::MAX).unwrap().map(|hit|hit.distance);
                }
            }
            json!({"definition":pet.definition,"position":position,"angles":[pet.yaw,pet.script_pitch],
                "hidden":pet.hidden_by_script,"world_movement":pet.world_movement,"attached":pet.attach,
                "receiver_model":receiver.map(|r|&r.policy.model),"receiver_model_sha256":receiver.map(|r|&r.policy.model_sha256),
                "receiver_resource":receiver.map(|r|&r.policy.resource),"local_bounds":local_bounds,"wire_bounds":wire_bounds,
                "physical_hit":physical_hit,"wire_model_hit":wire_hit})
        });
        let team=self.actor_team(source);let ffa=self.spatial_queries.as_ref().is_some_and(|queries|queries.free_for_all);
        let crossings=self.amplification_surfaces(source,team,ffa,tick).crossings(origin,direction,reach);
        let admitted:Vec<_>=crossings.into_iter().map(|crossing|json!({"actor":crossing.receiver,"distance":crossing.distance,
            "modifiers":format!("{:?}",crossing.modifiers)})).collect();
        json!({"actor":entity,"source":source,"team":team,"tick":tick,"origin":origin,"end":end,
            "wire_pose":wire_pose,"live_receiver":direct,"admitted_crossings":admitted})
    }

    pub(crate) fn amplification_flight_probes_for_test(&self,source:u32)->Vec<serde_json::Value> {
        self.projectiles.values().filter(|batch|batch.owner.entity==source).flat_map(|batch|&batch.order)
            .filter_map(|&id|{
                let flight=self.world.get::<super::super::AdmittedFlight>(id)?;
                let shot=flight.presentation.as_ref()?;
                Some(serde_json::json!({"definition":shot.definition,"script_entity":flight.flight.script_entity,
                    "position":flight.flight.position(),"velocity":flight.flight.velocity(),
                    "amplification":format!("{:?}",flight.flight.amplification())}))
            }).collect()
    }
}

#[cfg(test)]
impl RoomSimulation {
    pub(crate) fn amplification_probe_facts_for_test(&self,wires:&[u32])->serde_json::Value {
        use serde_json::json;
        let frame=self.spatial_frame();
        let actors:Vec<_>=wires.iter().map(|wire| {
            let target=frame.as_ref().and_then(|frame|frame.script_targets.get(wire));
            json!({"actor":wire,"frozen_identity":target.map(|t|t.entity.to_bits()),
                "frozen_health_capability":target.map(|t|t.health),"frozen_health":target.and_then(|t|t.health_snapshot).map(|h|h.total),
                "frozen_flags":target.and_then(|t|t.filter_flags),"frozen_position":target.map(|t|t.position),
                "frozen_retired":frame.as_ref().map(|f|f.is_retired(*wire))})
        }).collect();
        json!({"captured_frame":frame.as_ref().map(|frame|frame.captured_tick),"actors":actors})
    }
}

#[cfg(test)]
impl RoomSimulation {
    pub(crate) fn amplification_surface_state_for_test(&mut self,source:u32,tick:u32,panels:&[u32])->serde_json::Value {
        use serde_json::json;
        let team=self.actor_team(source);let ffa=self.spatial_queries.as_ref().is_some_and(|q|q.free_for_all);
        let active:Vec<_>=self.amplification_surfaces(source,team,ffa,tick).0.into_iter().map(|s|s.entity).collect();
        let actors:Vec<_>=panels.iter().map(|id| {
            let pet=self.room_pets.get(id);
            let inactive=pet.is_none_or(|pet|pet.hidden_by_script||pet.world.as_ref().is_some_and(|w|w.retire_requested)
                ||pet.vitals.as_ref().is_some_and(|hp|hp.death().is_some()));
            let vars:Vec<_>=pet.and_then(|p|p.component.as_ref()).and_then(|c|c.snapshot()).into_iter()
                .flat_map(|snapshot|snapshot.instances.iter().filter(|(_,i)|i.graph==0x1909).map(move |(&instance,i)|
                    json!({"instance":instance,"remaining215":format!("{:?}",snapshot.resolved_bindings.get(&(instance,215)).or_else(||i.variables.get(&215)))}))).collect();
            json!({"actor":id,"exists":pet.is_some(),"inactive":inactive,"lifetime":vars})
        }).collect();
        json!({"tick":tick,"active_surfaces":active,"panels":actors})
    }
}

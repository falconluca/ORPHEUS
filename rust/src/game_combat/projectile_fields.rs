//! The thrown entity can leave an authored area effect when its flight ends.
use super::{
    BodyId, CombatError, Death, HealthEffect, RoomSimulation, TargetPose, Vec3, next_pet_wire_id,
};
use crate::{
    game_clock::TICK_PERIOD,
    projectile_flight::FlightEnd,
    script_graph::ProjectileField,
    script_init::{PlayScript, Site},
    script_wire::Value,
    static_ray::{along, norm},
};
use std::{collections::BTreeSet, time::Duration};

pub(super) struct ActiveField {
    source: BodyId,
    team: u8,
    site: Site,
    origin: Vec3,
    direction: Vec3,
    attached: Option<(u32, u64, Vec3)>,
    targets: BTreeSet<u32>,
    profile: ProjectileField,
    born: u32,
    last_tick: u32,
}

fn difference(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn travelling_sections_dose_the_core_and_edge_once_and_pass_the_target() {
        let field = ActiveField {
            source: BodyId {
                entity: 1,
                generation: 1,
            },
            team: 0,
            site: Site {
                entity: 2,
                graph: 3,
                instance: 0,
                node: None,
            },
            origin: [0.0; 3],
            direction: [0., 0., 1.],
            attached: None,
            targets: BTreeSet::new(),
            born: 0,
            last_tick: 0,
            profile: ProjectileField::Travel {
                duration: 20.,
                radius: 4.,
                entity: 2,
                graph: 3,
                speed: 12.,
                segments: 7,
                spacing: 5.,
                core_scale: 0.6,
                forward_gate: 1.,
                core_damage: 300.,
                outer_damage: 150.,
            },
        };
        let target = |x, z| TargetPose {
            feet: [x, 0., z],
            radius: 0.4,
            height: 1.8,
            eye: 1.5,
        };
        assert_eq!(field.rate(target(0., 10.), 0.2), 0.);
        assert_eq!(field.rate(target(0., 10.), 1.), 300.);
        assert_eq!(field.rate(target(3., 10.), 1.), 150.);
        assert_eq!(field.rate(target(6., 10.), 1.), 0.);
        assert_eq!(field.rate(target(0., 0.), 1.), 0.);
        assert_eq!(field.rate(target(0., 10.), 2.), 300.);
        assert_eq!(field.rate(target(0., 10.), 5.), 0.);
    }
}

impl ActiveField {
    fn rate(&self, target: TargetPose, age: f64) -> f64 {
        let ProjectileField::Travel {
            radius,
            speed,
            segments,
            spacing,
            core_scale,
            forward_gate,
            core_damage,
            outer_damage,
            ..
        } = self.profile
        else {
            return 0.0;
        };
        let delta = difference(target.feet, self.origin);
        let forward: f64 = delta.iter().zip(self.direction).map(|(a, b)| a * b).sum();
        if forward <= forward_gate {
            return 0.0;
        }
        let distance = speed * age;
        let touched = (0..segments).any(|section| {
            let offset = distance - f64::from(section) * spacing;
            offset >= 0.0
                && target.surface_distance(along(self.origin, self.direction, offset), None)
                    <= radius
        });
        if !touched {
            return 0.0;
        }
        let axis = along(self.origin, self.direction, forward);
        if norm(difference(target.feet, axis)) < radius * core_scale {
            core_damage
        } else {
            outer_damage
        }
    }
}

impl RoomSimulation {
    pub(super) fn begin_projectile_field(
        &mut self,
        source: BodyId,
        team: u8,
        definition: u64,
        profile: ProjectileField,
        end: &FlightEnd,
        velocity: Vec3,
        tick: u32,
    ) {
        let distance = norm(velocity);
        if !distance.is_finite() || distance < 1e-6 || !end.point.iter().all(|n| n.is_finite()) {
            return;
        }
        let direction = velocity.map(|v| v / distance);
        let id = next_pet_wire_id();
        let mut site = Site {
            entity: id,
            graph: 0,
            instance: 0,
            node: None,
        };
        let mut attached = None;
        match profile {
            ProjectileField::Reveal { effect, .. } => {
                if !end.impact {
                    return;
                }
                let yaw = direction[0].atan2(direction[2]) * 65536.0 / std::f64::consts::TAU;
                self.spawn_room_pet(
                    source.entity,
                    team,
                    id,
                    definition,
                    None,
                    end.point,
                    yaw.round() as i32,
                    None,
                    None,
                    tick,
                );
                site.graph = self.ability_rules.status_script(effect).unwrap_or(0);
                if let Some((wire, frame)) = end.contact.zip(self.spatial_frame()) {
                    attached = frame.actor_pose(wire).zip(frame.body_generation(wire)).map(
                        |((position, _), generation)| {
                            (wire, generation, difference(end.point, position))
                        },
                    );
                }
            }
            ProjectileField::Travel { entity, graph, .. } => {
                if !end.impact && !end.expired {
                    return;
                }
                let yaw = direction[0].atan2(direction[2]);
                let pitch = direction[1].clamp(-1., 1.).asin();
                self.spawn_room_pet(
                    source.entity,
                    team,
                    id,
                    entity,
                    None,
                    end.point,
                    (yaw * 65536.0 / std::f64::consts::TAU).round() as i32,
                    None,
                    None,
                    tick,
                );
                site.graph = graph;
                // The arrow's impact graph passes its direction, transform, and original owner to the travelling entity.
                let param = |key| 0x0A40_0000_0000_0000_u64 | key;
                let request = PlayScript {
                    policy: 0,
                    graph,
                    source: source.entity,
                    auto_retire: false,
                    overrides: Vec::new(),
                    parameters: vec![
                        (param(0x92), Value::Vector(direction)),
                        (param(0x72), Value::Float(yaw.to_degrees())),
                        (param(0x94), Value::Float(pitch.to_degrees())),
                        (param(0x78), Value::Vector(end.point)),
                        (param(0x34f), Value::Entity(source.entity)),
                    ],
                };
                self.play_pet_script(id, site, &request, tick);
            }
        }
        self.projectile_fields.push(ActiveField {
            source,
            team,
            site,
            origin: end.point,
            direction,
            attached,
            targets: BTreeSet::new(),
            profile,
            born: tick,
            last_tick: tick,
        });
    }

    pub(super) fn advance_projectile_fields(
        &mut self,
        tick: u32,
        now: Duration,
    ) -> Result<(), CombatError> {
        if self.projectile_fields.is_empty() {
            return Ok(());
        }
        let Some(frame) = self.spatial_frame() else {
            return Ok(());
        };
        let step = TICK_PERIOD.as_secs_f64();
        let mut active = std::mem::take(&mut self.projectile_fields);
        for mut field in active.drain(..) {
            let duration = match field.profile {
                ProjectileField::Reveal { duration, .. }
                | ProjectileField::Travel { duration, .. } => duration,
            };
            let age = f64::from(tick.saturating_sub(field.born)) * step;
            let retained = self.player_body_generation_current(field.source) && age < duration;
            let source = field.source.entity;
            let enemies = frame
                .candidates()
                .iter()
                .filter(|candidate| {
                    candidate.entity != source
                        && (self.free_for_all || candidate.team != Some(field.team))
                })
                .map(|c| (c.entity, frame.actor_target_pose(c.entity, c.position)))
                .collect::<Vec<_>>();
            match field.profile {
                ProjectileField::Reveal { radius, effect, .. } => {
                    if let Some((target, generation, offset)) = field.attached {
                        if let Some((p, _)) = frame
                            .actor_pose(target)
                            .filter(|_| frame.body_generation(target) == Some(generation))
                        {
                            field.origin = std::array::from_fn(|i| p[i] + offset[i]);
                        } else {
                            field.attached = None;
                        }
                    }
                    let active = retained && frame.actor_creator(field.site.entity) == Some(source);
                    let selected: BTreeSet<_> = enemies
                        .iter()
                        .filter(|(_, pose)| {
                            active && pose.surface_distance(field.origin, None) <= radius
                        })
                        .map(|(wire, _)| *wire)
                        .collect();
                    for &target in field.targets.difference(&selected) {
                        self.detach_aura_status_script(source, field.site, target, effect);
                    }
                    for &target in &selected {
                        if let Some(body) = self.sample_health_body(source) {
                            for request in self.attach_aura_status_from(
                                source,
                                field.site,
                                target,
                                effect,
                                field.site.entity,
                            ) {
                                self.settle_script_request(request, body, tick, now)?;
                            }
                        }
                    }
                    field.targets = selected;
                    if !retained {
                        self.despawn_room_pet(field.site.entity);
                    } else if let Some(pet) = self.room_pets.get_mut(&field.site.entity) {
                        if pet.position != field.origin {
                            pet.position = field.origin;
                            pet.published_movement = true;
                        }
                    }
                }
                ProjectileField::Travel { speed, .. } => {
                    if self.player_body_generation_current(field.source) {
                        let until = age.min(duration);
                        let mut at = f64::from(field.last_tick.saturating_sub(field.born)) * step;
                        let death = Death {
                            frame: tick,
                            time: now.as_secs_f64(),
                            killer: source,
                        };
                        while at + 1e-9 < until {
                            let part = (until - at).min(step);
                            for &(target, pose) in &enemies {
                                let damage = field.rate(pose, at + part * 0.5) * part;
                                if damage <= 0. {
                                    continue;
                                }
                                if let Some(outcome) = self.apply_health(
                                    target,
                                    HealthEffect::Damage(damage),
                                    death,
                                    now,
                                    None,
                                )? {
                                    self.emit_ability_damage_feedback(
                                        source,
                                        target,
                                        tick,
                                        -outcome.delta,
                                        outcome.killed,
                                        outcome.elim_fire,
                                        None,
                                    );
                                }
                            }
                            at += part;
                        }
                    }
                    if retained {
                        if let Some(pet) = self.room_pets.get_mut(&field.site.entity) {
                            pet.position = along(field.origin, field.direction, speed * age);
                            pet.published_movement = true;
                        }
                    } else {
                        self.despawn_room_pet(field.site.entity);
                    }
                }
            }
            if retained {
                field.last_tick = tick;
                self.projectile_fields.push(field);
            }
        }
        Ok(())
    }
}

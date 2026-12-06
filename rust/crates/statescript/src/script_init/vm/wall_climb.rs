//! Native wall-contact feedback shared by authored climbing controllers.
use super::super::{
    machine::{StateKey, VarKey},
    shapes::{field, pool_number, same, source_key},
    types::{InitFault, StateKind},
    world::{VelocityAxis, VelocityOp, World},
};
use super::Vm;
use crate::{script_expr, script_graph::Node, script_wire::Value};

impl<W: World> Vm<'_, '_, '_, W> {
    // Landing rearms the body's physical record even while the authored
    // controllers are stopped after a jump release (native104319 C50DB0).
    pub(in crate::script_init) fn observe_wall_climb_lifetime(&mut self) {
        let generation = self.machine.life_generation;
        let grounded = self.machine.wall_climb.sample_site
            .and_then(|site| self.world.movement_sample(site))
            .is_some_and(|sample| sample.flags < 1 << 13 && sample.flags & 3 == 2);
        if grounded || self.machine.wall_climb.life_generation != generation {
            self.machine.wall_climb = super::super::machine::WallClimbBudget {
                life_generation: generation,
                ..Default::default()
            };
        }
        if let Some(start) = self.machine.wall_climb.started_ms {
            let elapsed = self.machine.now_ms.saturating_sub(start) as f32 * 0.001_f32;
            self.machine.wall_climb.spent |= elapsed >= self.machine.wall_climb.duration;
        }
    }

    pub(in crate::script_init) fn clear_wall_climb(
        &mut self,
        key: StateKey,
        node: &Node,
    ) -> Result<(), InitFault> {
        self.publish_climb_contact(key, node, None)
    }

    fn publish_climb_contact(
        &mut self,
        key: StateKey,
        node: &Node,
        normal: Option<[f64; 3]>,
    ) -> Result<(), InitFault> {
        if node.class != "STU_92ED01D0" {
            let contact = self
                .world
                .set_wall_contact_state(self.site(key.instance, node), normal.is_some())
                .unwrap_or(normal.is_some());
            let body = VarKey::Entity(1204);
            let value = Value::Bool(contact);
            if !same(&self.machine.value(body, None), &value) {
                self.write(body, value)?;
            }
        }
        let vector = Value::Vector(normal.unwrap_or([0.; 3]));
        // 104319 D28C4F writes +128 with1B95660(vector), +130 with1B949A0(float).
        // The scalar belongs to the separate native mantle/path record; a plain
        // wall contact has its native inactive value rather than a normal vector.
        let outputs = if node.class == "STU_92ED01D0" {
            vec![("m_EE855797", vector), ("m_DF4A5F82", Value::Float(0.))]
        } else {
            vec![("m_7F8E47ED", vector)]
        };
        for (name, value) in outputs {
            if let Ok(Some(slot)) = script_expr::lvalue(field(&node.fields, name)) {
                let variable = source_key(key.instance, slot);
                if !same(&self.machine.value(variable, None), &value) {
                    self.write(variable, value)?;
                }
            }
        }
        Ok(())
    }

    // D906F79D+60 -> D2AABD runtime row+34 -> C50222. The nearby
    // +68/+70 values bound an adjustment window; they are not the limit.
    fn authored_climb_duration(&mut self) -> Option<f32> {
        let controllers: Vec<_> = self
            .machine
            .snapshot
            .instances
            .iter()
            .flat_map(|(&instance, value)| {
                value.states.iter().filter_map(move |(&raw, state)| {
                    (state.active && matches!(state.kind, StateKind::WallClimb))
                        .then_some(StateKey { instance, raw })
                })
            })
            .collect();
        let mut selected: Option<(f64, f32)> = None;
        for key in controllers {
            let Some(node) = self.graph(key.instance).state(usize::from(key.raw)) else {
                continue;
            };
            if node.class != "STU_798B41F4" {
                continue;
            }
            let Some(config) = node.fields.pointer("/m_82B8DE3B/0/m_49138914") else {
                continue;
            };
            let Some(duration) = self
                .evaluate(key.instance, node, config, None)
                .and_then(pool_number)
                .map(|value| value as f32)
                .filter(|value| value.is_finite() && *value >= 0.)
            else {
                continue;
            };
            let priority = self
                .evaluate(key.instance, node, field(&node.fields, "m_priority"), None)
                .and_then(pool_number)
                .filter(|value| value.is_finite())
                .unwrap_or(0.);
            if selected.is_none_or(|(old, _)| priority > old) {
                selected = Some((priority, duration));
            }
        }
        selected.map(|(_, duration)| duration)
    }

    pub(in crate::script_init) fn tick_wall_climb(
        &mut self,
        key: StateKey,
        node: &Node,
    ) -> Result<(), InitFault> {
        if node.class == "STU_92ED01D0" {
            // Native104319 D28B75 requires an admitted kind2 path record.
            // A wall ray cannot supply its point/orientation or kind3 contact.
            // The host has no admitted mantle record; retain inactive outputs.
            return self.publish_climb_contact(key, node, None);
        }
        let site = self.site(key.instance, node);
        let sample = self.world.movement_sample(site);
        self.observe_wall_climb_lifetime();
        // The native physical record enters spent mode6 at expiry. C4B449
        // rejects that mode before another wall probe, and C50DB0 rearms it
        // only after IN_AIR (0x80000C) clears. A missing sample is not ground.
        let held = !self.machine.owner_dead && self.effective_button_held(11);
        let airborne = sample.is_some_and(|value| value.flags & 1 != 0);
        if !held || !airborne || self.machine.wall_climb.spent {
            return self.publish_climb_contact(key, node, None);
        }
        let Some(position) = self.world.position(site.entity) else {
            return self.publish_climb_contact(key, node, None);
        };
        let Some(forward) = self.world.forward(site.entity) else {
            return self.publish_climb_contact(key, node, None);
        };
        let length = forward[0].hypot(forward[2]);
        if !length.is_finite() || length < 1e-5 {
            return self.publish_climb_contact(key, node, None);
        }
        let forward = [forward[0] / length, 0., forward[2] / length];
        let right = [forward[2], 0., -forward[0]];
        let reach = self
            .evaluate(key.instance, node, field(&node.fields, "m_BC8CFAF7"), None)
            .and_then(pool_number)
            .filter(|v| v.is_finite() && (0.05..=4.).contains(v))
            .unwrap_or(0.8);
        let angle = self
            .evaluate(key.instance, node, field(&node.fields, "m_0495F9E1"), None)
            .and_then(pool_number)
            .filter(|v| v.is_finite() && (0.1..=90.).contains(v))
            .unwrap_or(45.);
        let origin = [position[0], position[1] + 1., position[2]];
        let mut contact = None;
        for degrees in [0_f64, 30., -30.] {
            let (sin, cos) = degrees.to_radians().sin_cos();
            let direction = [
                forward[0] * cos + right[0] * sin,
                0.,
                forward[2] * cos + right[2] * sin,
            ];
            let Some(Some(hit)) =
                self.world
                    .spatial_ray_cast(site, self.machine.frame, origin, direction, reach)
            else {
                continue;
            };
            let length = hit.normal.into_iter().map(|v| v * v).sum::<f64>().sqrt();
            if !length.is_finite()
                || length < 1e-5
                || !hit.distance.is_finite()
                || !(0.0..=reach).contains(&hit.distance)
            {
                continue;
            }
            let normal = hit.normal.map(|v| v / length);
            if normal[1].abs() >= 0.55
                || -(normal[0] * forward[0] + normal[2] * forward[2]) < angle.to_radians().cos()
            {
                continue;
            }
            contact = Some(normal);
            break;
        }
        if contact.is_some() && self.machine.wall_climb.started_ms.is_none() {
            if let Some(duration) = self.authored_climb_duration() {
                self.machine.wall_climb.started_ms = Some(self.machine.now_ms);
                self.machine.wall_climb.duration = duration;
                self.machine.wall_climb.spent = duration <= 0.;
                self.machine.wall_climb.sample_site = Some(site);
            }
        }
        if self.machine.wall_climb.spent {
            contact = None;
        }
        self.publish_climb_contact(key, node, contact)?;
        // 92ED01D0 is the companion native mantle/path controller. Its speed
        // field alone does not author an unlimited independent wall drive.
        // Native kind2 uses m_4E3BB2CE to derive duration from an admitted
        // ledge path (C4EB35..C4EB47). An active State alone is no such path.
        // Keep the host's existing kind3 drive approximation separate; native
        // profile weighting/convergence is not implemented by this adapter.
        if node.class == "STU_798B41F4"
            && contact.is_some()
            && self.machine.wall_climb.started_ms.is_some()
        {
            let value = node.fields
                .pointer("/m_82B8DE3B/0/m_82BF9656")
                .unwrap_or(&serde_json::Value::Null);
            if let Some(speed) = self
                .evaluate(key.instance, node, value, None)
                .and_then(pool_number)
                .filter(|s| s.is_finite() && *s > 0. && *s <= 20.)
            {
                self.world.apply_velocity_ops(
                    site,
                    self.machine.frame,
                    &[VelocityOp::SetSpeed {
                        axis: VelocityAxis::Vertical,
                        value: speed,
                    }],
                );
            }
        }
        Ok(())
    }
}

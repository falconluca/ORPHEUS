use crate::{script_expr, script_graph::Node, script_wire::Value};

use super::super::{
    machine::{StateKey, VarKey},
    shapes::{field, pool_number, same, source_key},
    types::{InitFault, StateKind},
    world::{Site, VelocityAxis, VelocityOp, World},
};
use super::Vm;

// Movement feedback read by the stock wall-contact switch on the body.
const WALL_CONTACT: u32 = 1204;
const BACKWARDS_WALL_RIDE: u32 = 9473;

impl<W: World> Vm<'_, '_, '_, W> {
    pub(in crate::script_init) fn set_wall_contact(
        &mut self,
        key: StateKey,
        node: &Node,
        contact: Option<([f64; 3], i64, i64)>,
    ) -> Result<(), InitFault> {
        let (normal, side, phase) = contact.unwrap_or(([0., 1., 0.], 0, 1));
        for (name, value) in [
            ("m_7F8E47ED", Value::Vector(normal)),
            ("m_24680BA9", Value::Integer(side)),
            ("m_BA4F8248", Value::Integer(phase)),
        ] {
            if let Ok(Some(slot)) = script_expr::lvalue(field(&node.fields, name)) {
                let variable = source_key(key.instance, slot);
                if !same(&self.machine.value(variable, None), &value) {
                    self.write(variable, value)?;
                }
            }
        }
        let variable = VarKey::Entity(WALL_CONTACT);
        let value = Value::Bool(contact.is_some());
        if !same(&self.machine.value(variable, None), &value) {
            self.write(variable, value)?;
        }
        Ok(())
    }

    pub(in crate::script_init) fn tick_wall_ride(
        &mut self,
        key: StateKey,
        node: &Node,
        elapsed_ms: u64,
    ) -> Result<(), InitFault> {
        let Some(StateKind::WallRide { contact_since }) = self.state(key).map(|s| s.kind) else {
            return Ok(());
        };
        let site = self.site(key.instance, node);
        let can_ride = !self.machine.owner_dead
            && self.effective_button_held(11)
            && self
                .world
                .movement_sample(site)
                .is_some_and(|s| s.flags & 1 != 0);
        let contact = if can_ride {
            let reach = self
                .evaluate(key.instance, node, field(&node.fields, "m_BC8CFAF7"), None)
                .and_then(pool_number)
                .unwrap_or_default();
            self.ride_contact(site, reach)
        } else {
            None
        };
        let now = self.machine.now_ms;
        let since = contact.map(|_| contact_since.unwrap_or(now));
        self.state_mut(key).expect("wall controller").kind = StateKind::WallRide {
            contact_since: since,
        };
        if let (Some((normal, side, vel)), Some(start)) = (contact, since) {
            let crossing = now.saturating_sub(start);
            let settle_ms = node
                .fields
                .pointer("/m_82B8DE3B/0/m_5B7874B5")
                .and_then(|v| self.evaluate(key.instance, node, v, None))
                .and_then(pool_number)
                .unwrap_or_default()
                * 1000.0;
            let phase = if crossing == 0 {
                2
            } else if (crossing as f64) < settle_ms {
                3
            } else {
                4
            };
            self.set_wall_contact(key, node, Some((normal, side, phase)))?;
            if elapsed_ms != 0 {
                let rise = node
                    .fields
                    .pointer("/m_82B8DE3B/0/m_82BF9656")
                    .and_then(|v| self.evaluate(key.instance, node, v, None))
                    .and_then(pool_number)
                    .unwrap_or_default();
                // The active contact switch applies the authored run-speed modifier.
                // Remove the normal velocity while preserving tangential momentum.
                let dot = vel[0] * normal[0] + vel[2] * normal[2];
                let ops = [
                    VelocityOp::AddVector([-dot * normal[0], 0., -dot * normal[2]]),
                    VelocityOp::SetSpeed {
                        axis: VelocityAxis::Vertical,
                        value: vel[1].max(rise),
                    },
                ];
                self.world
                    .apply_velocity_ops(site, self.machine.frame, &ops);
            }
        } else if contact_since.is_some() {
            self.set_wall_contact(key, node, None)?;
        }
        Ok(())
    }

    fn ride_contact(&mut self, site: Site, reach: f64) -> Option<([f64; 3], i64, [f64; 3])> {
        let pos = self.world.position(site.entity)?;
        let fwd = self.world.forward(site.entity)?;
        let script_expr::VelocityQuery::Present(velocity) = self.world.entity_velocity(site.entity)
        else {
            return None;
        };
        let horizontal = fwd[0].hypot(fwd[2]);
        if !(0.0..=4.0).contains(&reach)
            || reach == 0.0
            || horizontal < 1e-5
            || velocity[0].hypot(velocity[2]) < 0.01
        {
            return None;
        }
        let forward = [fwd[0] / horizontal, 0., fwd[2] / horizontal];
        let right = [forward[2], 0., -forward[0]];
        let allow_backwards = script_expr::truthy(
            &self
                .machine
                .value(VarKey::Entity(BACKWARDS_WALL_RIDE), None),
        );
        let mut nearest = f64::INFINITY;
        let mut selected = None;
        // Use the lower and upper face so a ledge below the skates cannot sustain a ride.
        for angle in [90_f64, -90., 45., -45., 0., 135., -135., 180.] {
            if angle.abs() > 90. && !allow_backwards {
                continue;
            }
            let (sin, cos) = angle.to_radians().sin_cos();
            let dir = [
                forward[0] * cos + right[0] * sin,
                0.,
                forward[2] * cos + right[2] * sin,
            ];
            let probe = |height| {
                self.world
                    .spatial_ray_cast(
                        site,
                        self.machine.frame,
                        [pos[0], pos[1] + height, pos[2]],
                        dir,
                        reach + 0.1,
                    )
                    .flatten()
            };
            let Some(low) = probe(0.35) else { continue };
            if low.distance >= nearest || low.normal[1].abs() > 0.5 {
                continue;
            }
            let Some(high) = probe(0.9) else { continue };
            if high.normal[1].abs() > 0.5
                || low.normal[0] * high.normal[0] + low.normal[2] * high.normal[2] < 0.9
            {
                continue;
            }
            nearest = low.distance;
            let length = low.normal[0].hypot(low.normal[2]);
            let normal = [low.normal[0] / length, 0., low.normal[2] / length];
            let lateral = right[0] * normal[0] + right[2] * normal[2];
            let side = if lateral < -0.1 {
                1
            } else if lateral > 0.1 {
                2
            } else {
                0
            };
            selected = Some((normal, side, velocity));
        }
        selected
    }
}

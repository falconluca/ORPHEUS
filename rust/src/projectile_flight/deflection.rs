//! A reflected flight changes combat ownership while retaining its launch identity.
use super::*;

impl ProjectileFlight {
    pub(crate) fn combat_owner(&self) -> Option<(u32, u8)> {
        self.deflected_owner
    }

    /// The room admits facing-valid controllers for this physical segment.
    /// Interception precedes attachment, direct effects, and splash delivery.
    pub(crate) fn set_contact_interceptors(&mut self, actors: impl IntoIterator<Item = u32>) {
        self.contact_interceptors.clear();
        for actor in actors {
            if actor != 0 && !self.contact_interceptors.contains(&actor) {
                self.contact_interceptors.push(actor);
                if self.contact_interceptors.len() == 32 {
                    break;
                }
            }
        }
    }

    /// Resume a contacted projectile along the defender's aim. The original
    /// source volley, script actor and transport token remain attached to it.
    pub(crate) fn redirect(
        &mut self,
        source: u32,
        team: u8,
        point: Vec3,
        direction: Vec3,
        tick: u32,
    ) -> bool {
        let length = norm(direction);
        let speed = norm(self.velocity);
        if !self.ended
            || source == 0
            || self.remaining <= 0.0
            || !point.into_iter().chain(direction).all(f64::is_finite)
            || !length.is_finite()
            || length <= EPSILON
            || !speed.is_finite()
            || speed <= EPSILON
        {
            return false;
        }
        let direction = direction.map(|v| v / length);
        self.deflected_owner = Some((source, team));
        self.position = along(point, direction, REBOUND_SEPARATION);
        self.direction = direction;
        self.velocity = direction.map(|v| v * speed);
        self.last_tick = Some(tick);
        self.ended = false;
        self.stuck = None;
        self.hit_actors.clear();
        self.contact_interceptors.clear();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interception_precedes_sticky_blast_and_redirect_preserves_physical_payload() {
        let hit = HitDefinition {
            tags: crate::script_init::HitTags::EMPTY,
            amount: 20.,
            loadout: Some(0xb40000000000023),
            critical: 1.,
            falloff: None,
        };
        let mut flight = ProjectileFlight::new(
            ProjectileBallistics {
                speed: 20.,
                lifetime: 2.,
                max_distance: Some(30.),
                radius: 0.,
                terrain_radius: 0.,
                terrain_rebound: None,
                definition: Some(0x400000000000123),
                direct: Some(hit),
                blast: Some(Blast {
                    hit,
                    rings: vec![(3., 1.)],
                    self_damage_scale: 0.,
                    self_knockback_scale: 0.,
                    knockback: None,
                    detonate_on_expiry: false,
                }),
            },
            [0., 1., 0.],
            [0., 0., 1.],
            Some(10),
        )
        .unwrap()
        .with_sticky_delay(Some(0.5));
        flight.script_entity = Some(0x70000123);
        flight.set_contact_interceptors([2]);
        let target = TargetPose {
            feet: [0., 0., 2.],
            height: 2.,
            radius: 0.3,
            eye: 1.6,
        };
        let end = flight
            .advance(20, &[(2, target)], |_, _, _| Ok(None))
            .unwrap()
            .unwrap();
        assert_eq!(end.contact, Some(2));
        assert!(end.impacts.is_empty());
        assert!(flight.drain_piercing_impacts().is_empty());
        assert!(
            flight.stuck.is_none(),
            "reflection precedes sticky attachment"
        );
        let remaining = flight.remaining;
        assert!(remaining < 2.);
        assert!(flight.redirect(2, 0, end.point, [1., 0., 0.], 20));
        assert_eq!(flight.script_entity, Some(0x70000123));
        assert_eq!(flight.combat_owner(), Some((2, 0)));
        assert_eq!(flight.remaining, remaining);
        assert_eq!(flight.ballistics.direct, Some(hit));
        assert_eq!(norm(flight.velocity), 20.);
        assert_eq!(flight.sticky_delay, Some(0.5));
        let point = flight.position;
        assert!(
            flight
                .advance(21, &[], |_, _, _| Ok(None))
                .unwrap()
                .is_none()
        );
        assert!(flight.position[0] > point[0]);
        assert_eq!(flight.position[2], point[2]);
    }
}

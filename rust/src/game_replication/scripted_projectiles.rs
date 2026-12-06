//! Script effects share the identity and transform of the native projectile.
use super::*;
use crate::script_snapshot_wire::SceneProjection;

/// Confirmed aliases are peer-local. Remember native actor identities until
/// leaving the room so delayed captured effects cannot expose a retired actor.
/// The actor allocator bounds this ledger to its existing finite ID pool.
#[derive(Clone, Default)]
pub(super) struct ProjectileReferences {
    known: Arc<HashSet<u32>>,
    active: BTreeMap<u32, u32>,
}

impl ProjectileReferences {
    pub(super) fn remember(&mut self, actor: u32) -> bool {
        if self.known.contains(&actor) { return false; }
        Arc::make_mut(&mut self.known).insert(actor)
    }

    pub(super) fn refresh(&mut self, active: BTreeMap<u32, u32>) -> bool {
        let changed = active != self.active;
        for actor in active.keys() { self.remember(*actor); }
        self.active = active;
        changed
    }

    pub(super) fn resolve(&self, actor: u32) -> Option<u32> {
        self.active.get(&actor).copied()
            .or_else(|| self.known.contains(&actor).then_some(0))
    }
}

impl WorldDelivery {
    pub(super) fn projectile_reference_aliases(
        &mut self, simulation: &RoomSimulation,
    ) -> ProjectileReferences {
        let active: BTreeMap<_, _> = simulation.scripted_projectile_positions()
            .map(|(actor, owner, token, _)| {
                let alias = self.projectile_script_aliases(actor, owner, token)
                    .into_iter().filter(|alias| self.projectile_scene_ready(*alias))
                    .min().unwrap_or(0);
                (actor, alias)
            }).collect();
        if self.projectile_references.refresh(active) {
            // Alias receipt can change a reference without changing the VM's
            // revision, so a previously clean observer projection is now stale.
            for stream in self.scene_views.values_mut() { stream.invalidate_observer_clean(); }
        }
        self.projectile_references.clone()
    }

    pub(crate) fn retain_scripted_projectiles(&mut self, simulation: &RoomSimulation, tick: u32) {
        let Some(script) = self.body_script.as_mut() else { return; };
        let Some(projectiles) = script.projectiles.as_mut() else { return; };
        for (_, owner, token, _) in simulation.scripted_projectile_positions() {
            if owner == script.id.entity { projectiles.retain_scripted_flight(token, tick); }
        }
    }

    pub(super) fn present_projectile_positions(
        &mut self, simulation: &RoomSimulation, tick: u32,
    ) -> io::Result<()> {
        // Predict the original airborne flight. After contact, authored motion
        // supplies both pose and velocity; a blank-baseline position alone would
        // stop that motion in the native consumer.
        for (actor, owner, token, position, velocity) in simulation.settled_scripted_projectile_positions() {
            for entity in self.projectile_script_aliases(actor, owner, token) {
                if self.projectile_scene_ready(entity) {
                    self.projectile_position_frames.insert(entity, tick);
                    let ch2 = crate::projectile_wire::flight_motion(tick, position.map(|v| v as f32), velocity.map(|v| v as f32))
                        .map_err(delivery::invalid)?;
                    self.push(Record {
                        update: EntityUpdate { entity, ch2: Some(ch2), ..Default::default() },
                        delivery: Delivery::ProjectilePosition { frame: tick },
                    });
                }
            }
        }
        self.remove_stale();
        Ok(())
    }

    pub(super) fn projectile_scene_ready(&self, entity: u32) -> bool {
        self.body_script.as_ref().and_then(|script| script.projectiles.as_ref())
            .is_some_and(|projectiles| projectiles.confirmed_entity(entity))
            || self.observed_projectiles.script_entity_ready(entity)
    }

    pub(super) fn projectile_script_aliases(
        &self, actor: u32, owner: u32, token: ProjectileToken,
    ) -> Vec<u32> {
        let mut aliases = self.observed_projectiles.script_entities(actor).collect::<Vec<_>>();
        if let Some(projectiles) = self.body_script.as_ref()
            .filter(|script| script.id.entity == owner).and_then(|script| script.projectiles.as_ref()) {
            aliases.extend(projectiles.confirmed_entities(token));
        }
        aliases
    }

    pub(super) fn present_projectile_script(
        &mut self, projection: SceneProjection<'_>, root: u16, alias: u32,
        references: &ProjectileReferences,
    ) -> io::Result<()> {
        if !self.projectile_scene_ready(alias) { return Ok(()); }
        let stream = self.scene_views.entry(alias).or_insert_with(|| BodyStream::new(alias));
        stream.create_arrived();
        if stream.pending().next().is_some() { return Ok(()); }
        let mut snapshot = projection.encoder.scene_instances(
            projection.snapshot, &[root], stream.base().map(|(_, base)| base),
        ).map_err(delivery::invalid)?;
        snapshot.rebind_entity(alias);
        snapshot.map_entity_references(|id| references.resolve(id));
        let chunk = if stream.base().is_some() {
            projection.encoder.queue_delta(stream, &snapshot, DeltaKind::Observer { resend: true }, 16)
                .map_err(delivery::invalid)?
        } else {
            Some(projection.encoder.queue_full(stream, &snapshot).map_err(delivery::invalid)?)
        };
        if let Some(chunk) = chunk {
            delivery::ensure_script_chunk_fits(&chunk.update, "projectile script exceeds datagram budget")?;
            self.push(Record { update: chunk.update, delivery: Delivery::SceneScript { last: chunk.last } });
        }
        Ok(())
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_projectile_references_wait_for_receipt_and_remember_retired_captures() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/behavior/projectile-reference-projection-v1.json"
        )).unwrap();
        let input = &fixture["input"];
        let actor = input["actor"].as_u64().unwrap() as u32;
        let creator = input["creator"].as_u64().unwrap() as u32;
        let aliases = input["aliases"].as_array().unwrap();
        let mut instantaneous = ProjectileReferences::default();
        assert!(instantaneous.remember(actor));
        assert_eq!(instantaneous.resolve(actor), Some(0),
            "a launch and retirement in the same frame must not expose its captured internal reference");
        assert!(!instantaneous.remember(actor));
        let mut peers = [ProjectileReferences::default(), ProjectileReferences::default()];
        for (peer, alias) in peers.iter_mut().zip(aliases) {
            assert!(peer.refresh(BTreeMap::from([(actor, 0)])));
            assert_eq!(peer.resolve(actor), Some(0));
            assert_eq!(peer.resolve(creator), None);
            let pending_capture = peer.clone();
            let alias = alias.as_u64().unwrap() as u32;
            assert!(peer.refresh(BTreeMap::from([(actor, alias)])));
            assert_eq!(peer.resolve(actor), Some(alias));
            assert_eq!(pending_capture.resolve(actor), Some(0));
            assert!(!peer.refresh(BTreeMap::from([(actor, alias)])));
            assert!(peer.refresh(BTreeMap::new()));
            assert_eq!(peer.resolve(actor), Some(0), "late captured actor must never become an internal reference");
            assert_eq!(peer.resolve(creator), None);
        }
    }
}

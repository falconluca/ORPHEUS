//! Project an initialized statescript body into the client baseline stream.
//!
//! The owner receives an H0 tree with all networked states off. An observer
//! receives the same tree and the initialized remote-synced states.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
};

use crate::bits::{BitError, BitWriter};
use crate::script_codecs::{Codec, CodecTable, PayloadError, PayloadMode, StatePayload};
use crate::script_expr::{Scope, Variable};
use crate::script_graph::{Graph, GraphStore};
pub use crate::script_init::FrameCallout;
use crate::script_init::{ChasePayload, FrameAction, ShotEvent, Snapshot, StackBinding, StateKind};
use crate::script_stream::StreamError;
use crate::script_wire::{self, Bindings, Value, ValueEncoding, Variables, WireError};

pub(super) const OWNER_HEALTH: u32 = 253;
pub(crate) const COUNTDOWN_VAR: u32 = 1303;
// Hero readiness, battle countdown, and overtime all write entity clock 1303.
pub(crate) const COUNTDOWN_STATES: [u16; 4] = [52, 53, 37, 60];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CountdownFrame {
    pub value: Value,
    pub states: [Option<ChasePayload>; 4],
}

mod arming;
mod encode;
pub(crate) use arming::ArmingEffects;
pub(crate) use arming::{inactive_gate, initial_operand, runs_at_creation};
#[cfg(test)]
pub(crate) mod identity_test_reader;
#[cfg(test)]
pub(crate) mod entity_test_reader;
mod projection;
#[cfg(test)]
mod tests;

pub(crate) use encode::{
    binding_delta, encounter_countdown_delta, encounter_message_delta, mode_action_delta,
};
#[cfg(test)]
pub(crate) use projection::uncertain_polled_switch;
#[cfg(test)]
pub(crate) use tests::CODECS as FIXTURE_CODECS;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum View {
    Owner,
    Observer,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectedSnapshot {
    pub(super) entity: u32,
    pub(super) view: View,
    pub(super) entity_exclusions: BTreeSet<u32>,
    pub(super) default_health_exclusion: bool,
    pub(super) variables: ProjectedVariables,
    pub(super) instances: BTreeMap<u16, ProjectedInstance>,
    pub(super) callout: u32,
    pub(super) callouts: Vec<FrameAction>,
    pub(super) emit_events: bool,
}

impl FrozenVolley {
    /// Compare a captured launch against the peer's projected inputs without
    /// changing the authoritative memento used by other peers or later retries.
    pub(crate) fn map_entity_references(&mut self, resolve: impl Fn(u32) -> Option<u32>) {
        fn state(state: &mut ProjectedState, resolve: &impl Fn(u32) -> Option<u32>) {
            for value in state.payload.values_mut() { map_entity_value(value, resolve); }
        }
        state(&mut self.state, &resolve);
        for (_, extra) in &mut self.extra_states { state(extra, &resolve); }
        for (_, value) in &mut self.presentation { map_entity_value(value, &resolve); }
        if let Some(owner) = &mut self.owner {
            state(&mut owner.state, &resolve);
            for extra in &mut owner.extra_states { state(&mut extra.state, &resolve); }
            for (_, value, _) in &mut owner.presentation {
                if let Some(value) = value { map_entity_value(value, &resolve); }
            }
        }
    }

    pub(crate) fn presentation_keys_for(&self, view:View) -> Vec<(u16,u32)> {
        if view==View::Owner {
            if let Some(owner)=&self.owner {
                return owner.presentation.iter().map(|(variable,_,_)| {
                    (if variable.scope==Scope::Entity {0}else{self.event.instance},variable.id)
                }).collect();
            }
        }
        self.presentation_keys().collect()
    }

    pub(crate) fn presentation_keys(&self) -> impl Iterator<Item = (u16, u32)> + '_ {
        self.presentation.iter().map(|(variable, _)| {
            let owner = match variable.scope {
                Scope::Entity => 0,
                Scope::Instance => self.event.instance,
            };
            (owner, variable.id)
        })
    }
}

fn map_entity_value(v: &mut Value, resolve: &impl Fn(u32) -> Option<u32>) {
    match v {
        Value::Entity(id) => {
            if let Some(alias) = resolve(*id) {
                *id = alias;
            }
        }
        Value::Array(items) => { for item in items { map_entity_value(item, resolve); } }
        Value::Map(items) => {
            for (key, item) in items { map_entity_value(key, resolve); map_entity_value(item, resolve); }
        }
        _ => {}
    }
}

impl ProjectedSnapshot {
    pub(crate) fn scene(entity: u32, values: Variables) -> Self {
        Self {
            entity,
            view: View::Observer,
            entity_exclusions: BTreeSet::new(),
            default_health_exclusion: false,
            variables: ProjectedVariables {
                values,
                ..Default::default()
            },
            instances: BTreeMap::new(),
            callout: 0,
            callouts: Vec::new(),
            emit_events: false,
        }
    }

    pub(crate) fn mount(
        &mut self,
        id: u16,
        graph: &Graph,
        parent: Option<(u16, u16)>,
        values: Variables,
        states: impl IntoIterator<Item = (u16, StatePayload)>,
    ) -> Result<(), SnapshotError> {
        let states = states
            .into_iter()
            .map(|(state, payload)| {
                let site = StateSite {
                    instance: id,
                    graph: graph.index,
                    state,
                };
                graph
                    .state(usize::from(state))
                    .filter(|node| graph.remote_positions().contains(&node.pos))
                    .ok_or(SnapshotError::MissingState(site))?;
                Ok((
                    state,
                    ProjectedState {
                        active: true,
                        payload,
                        link: None,
                        volley: None,
                    },
                ))
            })
            .collect::<Result<_, SnapshotError>>()?;
        self.instances.insert(
            id,
            ProjectedInstance {
                graph: graph.index,
                start_ms: 0,
                parent,
                variables: ProjectedVariables {
                    values,
                    ..Default::default()
                },
                states,
                events: Vec::new(),
            },
        );
        Ok(())
    }

    pub(crate) fn mark_state_inactive(&mut self, instance: u16, state: u16) {
        if let Some(state) = self
            .instances
            .get_mut(&instance)
            .and_then(|instance| instance.states.get_mut(&state))
        {
            state.active = false;
        }
    }

    const PRACTICE_NAMEPLATE: u32 = 0x0d24;

    /// Rewrite only typed entity references for this peer. Authoritative VM
    /// identities and non-entity values are not changed.
    pub(crate) fn map_entity_references(&mut self, resolve: impl Fn(u32) -> Option<u32>) {
        for v in self.variables.values.values_mut() { map_entity_value(v, &resolve); }
        for instance in self.instances.values_mut() {
            for v in instance.variables.values.values_mut() { map_entity_value(v, &resolve); }
            for state in instance.states.values_mut() {
                for v in state.payload.values_mut() { map_entity_value(v, &resolve); }
            }
        }
        for action in &mut self.callouts {
            for v in action.values.values_mut() { map_entity_value(v, &resolve); }
        }
    }

    /// Bind the projectile's own script to the same native entity its peer sees.
    pub(crate) fn rebind_entity(&mut self, entity: u32) {
        let from = self.entity;
        self.entity = entity;
        self.map_entity_references(|id| (id == from).then_some(entity));
    }

    pub fn entity(&self) -> u32 {
        self.entity
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn instance_count(&self) -> usize {
        self.instances.len()
    }

    pub(crate) fn has_instance(&self, instance: u16) -> bool {
        self.instances.contains_key(&instance)
    }

    pub(crate) fn state_payload(&self, instance: u16, state: u16) -> Option<&StatePayload> {
        Some(&self.instances.get(&instance)?.states.get(&state)?.payload)
    }

    pub fn acknowledged_callout(&self) -> u32 {
        self.callout
    }

    pub fn with_callout(mut self, callout: FrameCallout) -> Self {
        self.callouts.push(FrameAction {
            callout,
            values: BTreeMap::new(),
        });
        self
    }

    /// Omit per-instance event queues when matching action-only owner deltas.
    pub fn without_events(mut self) -> Self {
        self.emit_events = false;
        self
    }

    pub(crate) fn has_graph(&self, graph: u32) -> bool {
        self.instances
            .values()
            .any(|instance| instance.graph == graph)
    }

    #[cfg(test)]
    pub(crate) fn scene_action_positions(&self, graph: u32) -> impl Iterator<Item = u16> + '_ {
        self.callouts.iter().map(|action| action.callout).filter_map(move |action| {
            (self.instances.get(&action.instance)?.graph == graph).then_some(action.position)
        })
    }

    #[cfg(test)]
    pub(crate) fn graph_has_active_state(&self, graph: u32, state: u16) -> bool {
        self.instances.values().any(|instance| instance.graph == graph
            && instance.states.get(&state).is_some_and(|state| state.active))
    }

    #[cfg(test)]
    pub(crate) fn has_graph_effect_from(&self, graph: u32, state: u16, caster: u32) -> bool {
        self.instances.values().any(|instance| {
            instance.graph == graph
                && instance
                    .states
                    .get(&state)
                    .is_some_and(|state| state.active)
                && instance.variables.values.get(&27) == Some(&Value::Entity(caster))
        })
    }

    pub(crate) fn omit_status_instances(&mut self, hidden: &[u16], raw: &crate::script_init::Snapshot) {
        if !hidden.is_empty() {
            self.instances.retain(|id, _| !hidden.contains(id));
            // A hidden effect's entity-wide flag is also visible on the wire.
            // Restore the unbound base when every provider is hidden for this peer.
            for (&(owner, variable), providers) in &raw.bindings {
                if owner == 0 && !providers.is_empty() && providers.iter().all(|p| hidden.contains(&p.instance)) {
                    if let Some(value) = raw.variables.get(&variable).filter(|v| **v != Value::Null) {
                        self.variables.seed_value(variable,value.clone());
                    } else {
                        self.variables.values.shift_remove(&variable);
                        self.variables.bindings.remove(&variable);
                    }
                }
            }
            self.callouts
                .retain(|action| !hidden.contains(&action.callout.instance));
        }
    }

    pub(crate) fn has_practice_nameplate(&self) -> bool {
        self.has_graph(Self::PRACTICE_NAMEPLATE)
    }

    /// Introduce a Practice Range nameplate after the viewer has acknowledged
    /// both the mode HUD and its body-script parent. The introducing delta
    /// changes only the deferred subtree.
    pub(crate) fn stage_practice_nameplates(&mut self, base: Option<&Self>, can_introduce: bool) {
        let mut unseen: BTreeSet<_> = self
            .instances
            .iter()
            .filter_map(|(&id, instance)| {
                (instance.graph == Self::PRACTICE_NAMEPLATE
                    && base.is_none_or(|base| !base.instances.contains_key(&id)))
                .then_some(id)
            })
            .collect();
        if unseen.is_empty() {
            return;
        }
        if let Some(base) = base.filter(|_| can_introduce) {
            let mut ready: BTreeSet<_> = unseen
                .iter()
                .copied()
                .filter(|id| {
                    let Some((parent, _)) = self.instances[id].parent else {
                        return false;
                    };
                    base.instances
                        .get(&parent)
                        .zip(self.instances.get(&parent))
                        .is_some_and(|(previous, current)| {
                            previous.graph == current.graph && previous.parent == current.parent
                        })
                })
                .collect();
            if !ready.is_empty() {
                self.extend_descendants(&mut ready);
                let mut introduction = base.clone();
                for id in ready {
                    if let Some(instance) = self.instances.remove(&id) {
                        introduction.instances.insert(id, instance);
                    }
                }
                introduction.callouts.clear();
                *self = introduction;
                return;
            }
        }
        self.extend_descendants(&mut unseen);
        self.instances.retain(|id, _| !unseen.contains(id));
        for instance in self.instances.values_mut() {
            for state in instance.states.values_mut() {
                if state
                    .link
                    .is_some_and(|link| unseen.contains(&link.instance))
                {
                    state.link = None;
                }
            }
        }
        self.callouts
            .retain(|action| !unseen.contains(&action.callout.instance));
    }

    fn extend_descendants(&self, selected: &mut BTreeSet<u16>) {
        loop {
            let mut changed = false;
            for (&id, instance) in &self.instances {
                if instance
                    .parent
                    .is_some_and(|(parent, _)| selected.contains(&parent))
                {
                    changed |= selected.insert(id);
                }
            }
            if !changed {
                break;
            }
        }
    }

    pub(crate) fn active_spray(&self, instance: u16, state: u16) -> Option<(u64, u64)> {
        let owner = self.instances.get(&instance)?;
        let state = owner.states.get(&state)?;
        match state.payload.get("unlock") {
            Some(Value::Asset(unlock)) if state.active => Some((owner.start_ms, *unlock)),
            _ => None,
        }
    }

    /// The activation counter and absolute start in milliseconds from this frame.
    pub fn volley_identity(&self, instance: u16, state: u16) -> Option<(u16, u64)> {
        self.instances
            .get(&instance)?
            .states
            .get(&state)?
            .volley
            .map(|volley| volley.identity)
    }

    #[cfg(test)]
    pub(crate) fn freeze_volley(
        &self,
        event: ShotEvent,
        presentation: Vec<(Variable, Value)>,
    ) -> Option<FrozenVolley> {
        self.freeze_volley_with_states(event, presentation, &[])
    }

    pub(crate) fn freeze_volley_with_states(
        &self,
        event: ShotEvent,
        presentation: Vec<(Variable, Value)>,
        presentation_states: &[u16],
    ) -> Option<FrozenVolley> {
        let instance = self.instances.get(&event.instance)?;
        let state = instance.states.get(&event.raw_state)?;
        let identity = state.volley?.identity;
        if self.entity != event.entity
            || self.view != View::Observer
            || instance.graph != event.graph
            || identity != (event.activation, event.activation_ms)
        {
            return None;
        }
        let Value::Integer(count) = state.payload.get("volleys")? else {
            return None;
        };
        let mut extra_states = Vec::new();
        for &raw in presentation_states {
            if raw == event.raw_state {
                continue;
            }
            if !extra_states.iter().any(|(existing, _)| *existing == raw) {
                extra_states.push((
                    raw,
                    ProjectedState {
                        active: true,
                        payload: StatePayload::new(),
                        link: None,
                        volley: None,
                    },
                ));
            }
        }
        Some(FrozenVolley {
            event,
            parent: instance.parent,
            state: state.clone(),
            count: u16::try_from(*count).ok()?,
            presentation: presentation
                .into_iter()
                .filter(|(variable, value)| {
                    !matches!(value, Value::Null | Value::Map(_) | Value::IdentifierMap(_))
                        && !(variable.scope == Scope::Entity
                            && self.entity_exclusions.contains(&variable.id))
                })
                .collect(),
            extra_states,
            owner: None,
        })
    }

    /// Preserve the H1 memento sampled for the same shot. Observer stacks have
    /// empty H0 payloads and unbound values, so they cannot stand in for H1.
    pub(crate) fn capture_owner_volley(&self, volley: &mut FrozenVolley) -> bool {
        if self.view != View::Owner || self.entity != volley.event.entity {return false;}
        let Some(instance) = self.instances.get(&volley.event.instance).filter(|instance|
            instance.graph == volley.event.graph && instance.parent == volley.parent) else {return false;};
        let Some(state) = instance.states.get(&volley.event.raw_state).filter(|state|
            state.volley.map(|v|v.identity) == volley.state.volley.map(|v|v.identity)
                && state.payload.get("volleys") == volley.state.payload.get("volleys")) else {return false;};
        let mut extra_states = Vec::new();
        for (raw, _) in &volley.extra_states {
            let Some(extra) = instance.states.get(raw).filter(|state|state.active) else {return false;};
            extra_states.push(OwnerVolleyState {
                instance:volley.event.instance,raw:*raw,graph:instance.graph,
                parent:instance.parent,state:extra.clone(),
            });
        }
        let presentation = volley.presentation.iter().map(|(variable,_)| {
            let values = match variable.scope {Scope::Entity=>&self.variables,Scope::Instance=>&instance.variables};
            (*variable,values.values.get(&variable.id).cloned(),values.bindings.get(&variable.id).cloned())
        }).collect();
        volley.owner = Some(OwnerVolley::new(state.clone(),extra_states,presentation));
        true
    }

    fn retain_owner_volley(&mut self, volley: &FrozenVolley) -> bool {
        let Some(owner) = &volley.owner else {return false;};
        let Some(_instance) = self.instances.get(&volley.event.instance).filter(|instance|
            instance.graph == volley.event.graph && instance.parent == volley.parent) else {return false;};
        if !owner.extra_states.iter().all(|state|self.instances.get(&state.instance)
            .is_some_and(|instance|instance.graph==state.graph && instance.parent==state.parent)) {
            return false;
        }
        let instance=self.instances.get_mut(&volley.event.instance).expect("validated source");
        instance.states.insert(volley.event.raw_state,owner.state.clone());
        for state in &owner.extra_states {
            self.instances.get_mut(&state.instance).expect("validated provider").states.insert(state.raw,state.state.clone());
        }
        let instance=self.instances.get_mut(&volley.event.instance).expect("validated source");
        for (variable,value,bindings) in &owner.presentation {
            let values = match variable.scope {Scope::Entity=>&mut self.variables,Scope::Instance=>&mut instance.variables};
            // StartFiring's pre-volley seed is emitted once by the encoder.
            // Ammunition remains live while later rounds await native creates.
            if !owner.is_ammo(*variable) {
                if let Some(value)=value {values.values.insert(variable.id,value.clone());}
                else {values.values.shift_remove(&variable.id);}
            }
            if let Some(bindings)=bindings {values.bindings.insert(variable.id,bindings.clone());}
            else {values.bindings.remove(&variable.id);}
        }
        true
    }

    fn has_owner_volley(&self, volley: &FrozenVolley) -> bool {
        let Some(owner)=&volley.owner else {return false;};
        self.instances.get(&volley.event.instance).is_some_and(|instance| {
            instance.graph == volley.event.graph && instance.parent == volley.parent
                && instance.states.get(&volley.event.raw_state)==Some(&owner.state)
                && owner.extra_states.iter().all(|state|self.instances.get(&state.instance)
                    .is_some_and(|provider|provider.graph==state.graph && provider.parent==state.parent
                        && provider.states.get(&state.raw)==Some(&state.state)))
                && owner.presentation.iter().all(|(variable,value,bindings)| {
                    let values=match variable.scope {Scope::Entity=>&self.variables,Scope::Instance=>&instance.variables};
                    (owner.is_ammo(*variable) || values.values.get(&variable.id)==value.as_ref())
                        && values.bindings.get(&variable.id)==bindings.as_ref()
                })
        })
    }

    #[cfg(test)]
    pub(crate) fn volley_mismatch(&self, volley: &FrozenVolley) -> Vec<String> {
        let mut problems=Vec::new();
        let Some(owner)=&volley.owner else {return vec!["no H1 capture".into()];};
        let Some(instance)=self.instances.get(&volley.event.instance) else {
            return vec!["source instance missing".into()];
        };
        if instance.graph != volley.event.graph || instance.parent != volley.parent {
            problems.push("source graph/parent differs".into());
        }
        if instance.states.get(&volley.event.raw_state)!=Some(&owner.state) {
            problems.push(format!("volley state {:?} != {:?}",instance.states.get(&volley.event.raw_state),owner.state));
        }
        for state in &owner.extra_states {
            if !self.instances.get(&state.instance).is_some_and(|provider|
                provider.graph==state.graph && provider.parent==state.parent
                    && provider.states.get(&state.raw)==Some(&state.state)) {
                problems.push(format!("provider {}:{} expected {:?} got {:?}",
                    state.instance,state.raw,state.state,self.instances.get(&state.instance)
                        .and_then(|provider|provider.states.get(&state.raw))));
            }
        }
        for (variable,value,bindings) in &owner.presentation {
            let values=match variable.scope {Scope::Entity=>&self.variables,Scope::Instance=>&instance.variables};
            if (!owner.is_ammo(*variable) && values.values.get(&variable.id)!=value.as_ref())
                || values.bindings.get(&variable.id)!=bindings.as_ref() {
                problems.push(format!("var {:?} expected {:?}/{:?} got {:?}/{:?}",variable,value,bindings,
                    values.values.get(&variable.id),values.bindings.get(&variable.id)));
            }
        }
        problems
    }

    pub(crate) fn retain_volley(&mut self, volley: &FrozenVolley) -> bool {
        if self.entity != volley.event.entity {
            return false;
        }
        if self.view == View::Owner {return self.retain_owner_volley(volley);}
        if let Some(instance) = self
            .instances
            .get_mut(&volley.event.instance)
            .filter(|instance| {
                instance.graph == volley.event.graph && instance.parent == volley.parent
            })
        {
            instance
                .states
                .insert(volley.event.raw_state, volley.state.clone());
            for (raw, extra) in &volley.extra_states {
                instance.states.insert(*raw, extra.clone());
            }
            for (variable, value) in &volley.presentation {
                let variables = match variable.scope {
                    Scope::Entity => &mut self.variables,
                    Scope::Instance => &mut instance.variables,
                };
                variables.seed_value(variable.id, value.clone());
            }
            true
        } else {
            false
        }
    }

    pub(crate) fn has_volley(&self, volley: &FrozenVolley) -> bool {
        if self.view == View::Owner {
            return self.entity == volley.event.entity && self.has_owner_volley(volley);
        }
        let event = volley.event;
        self.entity == event.entity
            && self
                .instances
                .get(&event.instance)
                .filter(|instance| {
                    instance.graph == event.graph && instance.parent == volley.parent
                })
                .is_some_and(|instance| {
                    let state_matches = instance.states.get(&event.raw_state) == Some(&volley.state);
                    state_matches
                        && volley
                            .extra_states
                            .iter()
                            .all(|(raw, extra)| instance.states.get(raw) == Some(extra))
                        && volley.presentation.iter().all(|(variable, value)| {
                            let variables = match variable.scope {
                                Scope::Entity => &self.variables,
                                Scope::Instance => &instance.variables,
                            };
                            variables.values.get(&variable.id) == Some(value)
                                && !variables.bindings.contains_key(&variable.id)
                        })
                })
    }

    #[cfg(feature = "inspector")]
    pub(crate) fn trace_owner_volley_delta(
        &self,
        chunk: u32,
        frame: u32,
        changes: &BTreeSet<crate::script_stream::ChangeKey>,
        detailed: bool,
        playtest: bool,
    ) {
        use crate::script_expr::Scope;
        use crate::script_stream::ChangeKey;

        for (&id, instance) in &self.instances {
            for (&raw, state) in &instance.states {
                let Some(volley) = state.volley else {
                    continue;
                };
                let sent_state = changes.contains(&ChangeKey::State(id, raw));
                let written_ammo = volley.ammo.and_then(|(variable, _)| {
                    let (owner, variables) = match variable.scope {
                        Scope::Entity => (0, &self.variables.values),
                        Scope::Instance => (id, &instance.variables.values),
                    };
                    if !changes.contains(&ChangeKey::Variable(owner, variable.id)) {
                        return None;
                    }
                    match variables.get(&variable.id) {
                        Some(Value::Integer(ammo)) => Some(*ammo),
                        _ => None,
                    }
                });
                if detailed && (sent_state || written_ammo.is_some()) {
                    let (counter, start_ms) = volley.identity;
                    let introduced = changes.contains(&ChangeKey::VolleyIntroduction(id, raw));
                    crate::owner_trace::record(format_args!(
                        "owner-volley delta body={:08x} chunk={chunk} frame={frame} instance={id} state={raw} sent_state={sent_state} active={} counter={counter} start_ms={start_ms} introduced={introduced} written_ammo={written_ammo:?}",
                        self.entity, state.active
                    ));
                }
                if let Some(ammo) = written_ammo.filter(|_| playtest) {
                    let (counter, start_ms) = volley.identity;
                    crate::owner_trace::playtest(format_args!(
                        "owner-ammo body={:08x} chunk={chunk} frame={frame} instance={id} state={raw} active={} counter={counter} start_ms={start_ms} sent_ammo={ammo}",
                        self.entity, state.active,
                    ));
                }
            }
        }
    }

    pub(crate) fn entity_variables(&self) -> &Variables {
        &self.variables.values
    }

    pub(crate) fn instance_variables(&self, instance: u16) -> Option<&Variables> {
        Some(&self.instances.get(&instance)?.variables.values)
    }

    /// The raw indices of the states this frame lists for the instance.
    #[cfg(test)]
    pub(crate) fn instance_states(&self, instance: u16) -> Option<BTreeSet<u16>> {
        Some(
            self.instances
                .get(&instance)?
                .states
                .keys()
                .copied()
                .collect(),
        )
    }
}

#[derive(Clone, Debug)]
pub(crate) struct FrozenVolley {
    pub(crate) event: ShotEvent,
    pub(crate) count: u16,
    parent: Option<(u16, u16)>,
    state: ProjectedState,
    presentation: Vec<(Variable, Value)>,
    extra_states: Vec<(u16, ProjectedState)>,
    owner: Option<OwnerVolley>,
}

#[derive(Clone, Debug)]
struct OwnerVolley {
    state: ProjectedState,
    extra_states: Vec<OwnerVolleyState>,
    presentation: Vec<(Variable, Option<Value>, Option<Vec<script_wire::Binding>>)>,
}

impl OwnerVolley {
    fn new(state: ProjectedState, extra_states: Vec<OwnerVolleyState>,
        mut presentation: Vec<(Variable, Option<Value>, Option<Vec<script_wire::Binding>>)>) -> Self {
        if let Some((ammo_var, ammo0)) = state.volley.and_then(|volley|volley.ammo) {
            if let Some((_, value, _)) = presentation.iter_mut().find(|(variable,_,_)|*variable==ammo_var) {
                *value = Some(Value::Integer(ammo0));
            }
        }
        Self {state, extra_states, presentation}
    }

    fn is_ammo(&self, variable: Variable) -> bool {
        self.state.volley.and_then(|volley|volley.ammo).is_some_and(|(ammo,_)|ammo==variable)
    }
}

#[derive(Clone, Debug)]
struct OwnerVolleyState {
    instance: u16,
    raw: u16,
    graph: u32,
    parent: Option<(u16,u16)>,
    state: ProjectedState,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ProjectedInstance {
    pub(super) graph: u32,
    pub(super) start_ms: u64,
    pub(super) parent: Option<(u16, u16)>,
    pub(super) variables: ProjectedVariables,
    pub(super) states: BTreeMap<u16, ProjectedState>,
    pub(super) events: Vec<ProjectedEvent>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ProjectedState {
    pub(super) active: bool,
    pub(super) payload: StatePayload,
    pub(super) link: Option<ProjectedStateLink>,
    pub(super) volley: Option<VolleyActivation>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ProjectedStateLink {
    pub(super) instance: u16,
    pub(super) index: u16,
    pub(super) width: u8,
}

impl ProjectedState {
    pub(super) fn encode_payload(
        &self,
        codec: &Codec,
        mode: PayloadMode,
    ) -> Result<BitWriter, PayloadError> {
        let Some(link) = self.link else {
            return codec.payload(&self.payload, mode);
        };
        codec.payload_with_link(&self.payload, mode, |out, _| {
            out.bit(true);
            out.w_u16(link.instance);
            out.bits(u64::from(link.index), usize::from(link.width))?;
            Ok(())
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct VolleyActivation {
    pub(super) identity: (u16, u64), // activation counter and start time
    pub(super) ammo: Option<(Variable, i64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ProjectedVariables {
    pub(super) values: Variables,
    pub(super) bindings: Bindings,
}

impl ProjectedVariables {
    pub(super) fn write(&self, out: &mut BitWriter, owner: u16) -> Result<(), WireError> {
        script_wire::bound_variable_list(
            out,
            &self.values,
            ValueEncoding::Compact,
            owner,
            &self.bindings,
        )
    }

    pub(super) fn seed_value(&mut self, variable: u32, value: Value) {
        self.values.insert(variable, value);
        self.bindings.remove(&variable);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ProjectedEvent {
    pub(super) due_ms: u64,
    pub(super) raw_state: u16,
    pub(super) finish: bool,
    pub(super) parameter: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StateSite {
    pub instance: u16,
    pub graph: u32,
    pub state: u16,
}

#[derive(Debug)]
pub enum SnapshotError {
    Incomplete {
        entity: u32,
        diagnostics: Vec<crate::script_init::Diagnostic>,
    },
    MissingBoundValue {
        owner: u16,
        variable: u32,
    },
    UnsupportedMap {
        owner: u16,
        variable: u32,
    },
    InvalidBinding {
        owner: u16,
        variable: u32,
        binding: StackBinding,
    },
    MissingGraph {
        instance: u16,
        graph: u32,
    },
    MissingState(StateSite),
    MissingStateIndex {
        instance: u16,
        graph: u32,
        node: u16,
    },
    UnsupportedState {
        site: StateSite,
        class: String,
        /// Boxed: the payload variants of `StateKind` include the full
        /// static-trace record; the error must stay below Clippy's
        /// large-`Err` threshold that every projection result carries.
        kind: Box<StateKind>,
    },
    UnsupportedTimer {
        site: StateSite,
        class: String,
    },
    Payload {
        site: StateSite,
        source: PayloadError,
    },
    DifferentStream,
    ReboundInstance(u16),
    FrameTime,
    Wire(WireError),
    Stream(StreamError),
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete {
                entity,
                diagnostics,
            } => {
                write!(
                    f,
                    "body {entity:08X} has {} initialization diagnostics: ",
                    diagnostics.len()
                )?;
                for (index, diagnostic) in diagnostics.iter().enumerate() {
                    if index != 0 {
                        f.write_str(", ")?;
                    }
                    let site = diagnostic.site;
                    match site.node {
                        Some(node) => {
                            write!(f, "{:04X}:{node}:{:?}", site.graph, diagnostic.issue)?
                        }
                        None => write!(f, "{:04X}:-:{:?}", site.graph, diagnostic.issue)?,
                    }
                }
                Ok(())
            }
            Self::MissingBoundValue { owner, variable } => {
                write!(
                    f,
                    "missing resolved value for bound variable {owner}:{variable}"
                )
            }
            Self::UnsupportedMap { owner, variable } => {
                write!(
                    f,
                    "variable {owner}:{variable} holds a map without a verified wire form"
                )
            }
            Self::InvalidBinding {
                owner,
                variable,
                binding,
            } => {
                write!(
                    f,
                    "invalid stack binding {binding:?} for variable {owner}:{variable}"
                )
            }
            Self::MissingGraph { instance, graph } => {
                write!(f, "instance {instance} has no graph {graph:04X}")
            }
            Self::MissingState(site) => write!(f, "missing statescript state {site:?}"),
            Self::MissingStateIndex {
                instance,
                graph,
                node,
            } => {
                write!(
                    f,
                    "instance {instance} graph {graph:04X} remote node {node} has no state index"
                )
            }
            Self::UnsupportedState { site, class, kind } => {
                write!(f, "unsupported active state {class} ({kind:?}) at {site:?}")
            }
            Self::UnsupportedTimer { site, class } => {
                write!(f, "unsupported owner timer for {class} at {site:?}")
            }
            Self::Payload { site, source } => write!(f, "statescript state {site:?}: {source}"),
            Self::DifferentStream => f.write_str(
                "statescript baseline belongs to a different body, view or variable scope",
            ),
            Self::ReboundInstance(id) => {
                write!(f, "statescript instance {id} changed its definition")
            }
            Self::FrameTime => f.write_str("statescript frame time is outside the supported range"),
            Self::Wire(error) => error.fmt(f),
            Self::Stream(error) => error.fmt(f),
        }
    }
}

impl Error for SnapshotError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Payload { source, .. } => Some(source),
            Self::Wire(error) => Some(error),
            Self::Stream(error) => Some(error),
            _ => None,
        }
    }
}

impl From<WireError> for SnapshotError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

impl From<BitError> for SnapshotError {
    fn from(error: BitError) -> Self {
        Self::Wire(error.into())
    }
}

impl From<StreamError> for SnapshotError {
    fn from(error: StreamError) -> Self {
        Self::Stream(error)
    }
}

pub(crate) struct SceneProjection<'a> {
    pub snapshot: &'a Snapshot,
    pub encoder: SnapshotEncoder<'a>,
}

/// A room actor's immutable observer frame, shared by all its viewers.
pub(crate) struct StaticSceneBaseline {
    pub snapshot: ProjectedSnapshot,
    pub payload: crate::bits::BitWriter,
}

#[derive(Clone, Copy)]
pub struct SnapshotEncoder<'a> {
    pub(super) graphs: &'a GraphStore,
    pub(super) codecs: &'a CodecTable,
}

impl<'a> SnapshotEncoder<'a> {
    pub fn new(graphs: &'a GraphStore, codecs: &'a CodecTable) -> Self {
        Self { graphs, codecs }
    }

    pub(super) fn graph(&self, instance: u16, graph: u32) -> Result<&Graph, SnapshotError> {
        self.graphs
            .graph(graph)
            .ok_or(SnapshotError::MissingGraph { instance, graph })
    }
}

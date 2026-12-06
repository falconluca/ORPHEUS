//! Snapshots of authored outgoing modifiers carried by a shot after a receiver crossing.

use super::{DamageTags, Impact};

pub(crate) const MAX_BOOST_SOURCES: usize = 8;
const MAX_CROSSED_RECEIVERS: usize = 64;
const MAX_RAY_MODIFIERS: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BoostSources {
    values: [u32; MAX_BOOST_SOURCES],
    len: usize,
}

impl BoostSources {
    pub(crate) fn as_slice(&self) -> &[u32] {
        &self.values[..self.len]
    }

    pub(crate) fn push(&mut self, source: u32) {
        if crate::script_expr::valid_entity(source)
            && self.len < MAX_BOOST_SOURCES
            && !self.as_slice().contains(&source)
        {
            self.values[self.len] = source;
            self.len += 1;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RayModifier {
    pub(crate) stat: u64,
    pub(crate) multiplicative: bool,
    pub(crate) value: f64,
    pub(crate) required: DamageTags,
    pub(crate) excluded: DamageTags,
    pub(crate) added: DamageTags,
    pub(crate) source: Option<u32>,
}

#[derive(Clone, Debug)]
pub(crate) struct SurfaceCrossing {
    pub(crate) distance: f64,
    pub(crate) receiver: u32,
    pub(crate) modifiers: Vec<RayModifier>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RayAmplification {
    receivers: Vec<u32>,
    modifiers: Vec<RayModifier>,
}

impl RayAmplification {
    pub(crate) fn is_empty(&self)->bool {self.modifiers.is_empty()}

    pub(crate) fn cross(&mut self, crossing: SurfaceCrossing) {
        if self.receivers.len() >= MAX_CROSSED_RECEIVERS
            || self.receivers.contains(&crossing.receiver)
        {
            return;
        }
        self.receivers.push(crossing.receiver);
        let remaining = MAX_RAY_MODIFIERS.saturating_sub(self.modifiers.len());
        self.modifiers
            .extend(crossing.modifiers.into_iter().take(remaining));
    }

    /// Native D275A0 requires any tag in the first array, rejects any in the
    /// second, then appends the third array. Empty required arrays admit a hit.
    pub(crate) fn apply(&self, impact: &mut Impact, healing: bool) {
        let stat = if healing {
            0x0d80_0000_0000_0319
        } else {
            0x0d80_0000_0000_0317
        };
        let (mut additive, mut multiplicative) = (0.0_f32, 1.0_f32);
        let mut applied = false;
        let mut sources = BoostSources::default();
        for modifier in self
            .modifiers
            .iter()
            .filter(|modifier| modifier.stat == stat)
        {
            let tags = impact.tags.as_slice();
            if (!modifier.required.as_slice().is_empty()
                && !modifier
                    .required
                    .as_slice()
                    .iter()
                    .any(|tag| tags.contains(tag)))
                || modifier
                    .excluded
                    .as_slice()
                    .iter()
                    .any(|tag| tags.contains(tag))
            {
                continue;
            }
            let value = modifier.value as f32;
            if !value.is_finite() {
                continue;
            }
            applied = true;
            if modifier.multiplicative {
                multiplicative *= value.max(0.0);
            } else {
                additive += value;
            }
            for &tag in modifier.added.as_slice() {
                if !impact.tags.as_slice().contains(&tag) {
                    let _ = impact.tags.push(tag);
                }
            }
            if (!modifier.multiplicative && value > 0.0) || (modifier.multiplicative && value > 1.0)
            {
                if let Some(source) = modifier.source {
                    sources.push(source);
                }
            }
        }
        if !applied {
            return;
        }
        let before = impact.damage;
        let amount = (before as f32) * (1.0 + additive).max(0.0) * multiplicative;
        if !amount.is_finite() {
            return;
        }
        impact.damage = f64::from(amount.max(0.0));
        if impact.damage > before && before > 0.0 {
            for &source in sources.as_slice() {
                impact.boost_sources.push(source);
            }
        }
    }
}

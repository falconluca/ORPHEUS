//! Frame-aligned owner movement corrections and the command replay window.
//!
//! Follows `ow174/game/correction.py`. A correction describes the state after
//! its command frame. The packet can carry it once that frame has passed and
//! the owner has acknowledged this body's create.

use std::collections::VecDeque;

use orpheus_core::Movement;

const HISTORY: usize = 64;
// The client retains input from ACK - 1. To replay after F it needs F + 1.
const ACK_LEAD: u32 = 2;
const SERVER_MOTION_TAIL_US: u32 = 250_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct BodyLifetime {
    entity: u32,
    generation: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Correction {
    body: BodyLifetime,
    frame: u32,
    pose: Movement,
}

impl Correction {
    pub fn frame(&self) -> u32 {
        self.frame
    }

    pub fn limit_replay_ack(&self, newest: u32) -> u32 {
        newest.min(self.frame.saturating_add(ACK_LEAD))
    }

    pub fn entity(&self) -> u32 {
        self.body.entity
    }

    pub fn pose(&self) -> Movement {
        self.pose
    }
}

/// State for a body whose mover and statescript are eligible for correction.
/// Renew the generation when replacing the mover or reusing the entity ID.
pub struct CorrectionHistory {
    body: BodyLifetime,
    poses: VecDeque<Movement>,
    corrected: Option<u32>,
    processed_at_spawn: Option<u32>,
    impulse_correction: Option<(u32, u32)>,
}

impl CorrectionHistory {
    pub fn new(entity: u32, generation: u64) -> Self {
        Self {
            body: BodyLifetime { entity, generation },
            poses: VecDeque::with_capacity(HISTORY),
            corrected: None,
            processed_at_spawn: None,
            impulse_correction: None,
        }
    }

    /// Commands consumed before this body was created do not belong in its replay window.
    pub fn with_processed_at_spawn(mut self, processed: Option<u32>) -> Self {
        self.processed_at_spawn = processed;
        self
    }

    /// Open or extend the server-only motion correction window through this frame's tail.
    pub fn server_motion(&mut self, frame: u32, frame_us: u32) {
        self.motion_correction_window(frame.saturating_add(1), frame_us, false);
    }

    /// Correct a swept displacement starting with the pose where it actually moved.
    pub fn swept_motion(&mut self, first_moved_frame: u32, frame_us: u32) {
        self.motion_correction_window(first_moved_frame, frame_us, true);
    }

    fn motion_correction_window(&mut self, first: u32, frame_us: u32, include_earlier_frame: bool) {
        if frame_us == 0 {
            return;
        }
        let through = first.saturating_add((SERVER_MOTION_TAIL_US - 1) / frame_us);
        self.impulse_correction = Some(match self.impulse_correction {
            Some((prev_first, prev_through)) => (
                if include_earlier_frame {
                    prev_first.min(first)
                } else {
                    prev_first
                },
                prev_through.max(through),
            ),
            None => (first, through),
        });
    }

    pub fn impulse_correction(&self) -> Option<(u32, u32)> {
        self.impulse_correction
    }

    /// Save each simulated pose, including recovered poses in a command gap.
    /// Only increasing, explicit command frames belong to this lifetime.
    pub fn record(&mut self, pose: Movement) -> bool {
        let Some(frame) = pose.frame else {
            return false;
        };
        if self.processed_at_spawn.is_some_and(|spawn| frame < spawn)
            || self
                .poses
                .back()
                .and_then(|pose| pose.frame)
                .is_some_and(|last| frame <= last)
        {
            return false;
        }
        if self.poses.len() == HISTORY {
            self.poses.pop_front();
        }
        self.poses.push_back(pose);
        true
    }

    pub fn corrected(&self) -> Option<u32> {
        self.corrected
    }

    fn snapshot_for(&self, tick: u32) -> Option<(u32, Movement)> {
        self.poses
            .iter()
            .rev()
            .find_map(|&pose| {
                let frame = pose.frame?;
                (frame <= tick).then_some((frame, pose))
            })
            .filter(|&(frame, _)| {
                self.corrected.is_none_or(|sent| frame > sent)
                    && self
                        .impulse_correction
                        .is_none_or(|(first, _)| frame >= first)
            })
    }

    pub fn candidate(&self, tick: u32, create_arrived: bool) -> Option<Correction> {
        self.candidate_with_hero(tick, create_arrived, true)
    }

    /// Return a correction candidate only when `create_arrived` and either the hero
    /// is always corrected or a server-only `impulse_correction` window is open.
    pub fn candidate_with_hero(
        &self,
        tick: u32,
        create_arrived: bool,
        hero_eligible: bool,
    ) -> Option<Correction> {
        if !create_arrived || (!hero_eligible && self.impulse_correction.is_none()) {
            return None;
        }
        let (frame, pose) = self.snapshot_for(tick)?;
        Some(Correction {
            body: self.body,
            frame,
            pose,
        })
    }

    /// Use the correction only if this exact candidate is in the packet under
    /// consideration. Until the first send, a usable pose already caps the ACK
    /// even when the body create or packet budget holds that pose back.
    ///
    /// A sent correction holds the replay point only while a newer usable pose
    /// is still waiting to go out. Once every recorded pose at or before the
    /// tick has been sent (a command gap inside an open impulse window), the
    /// client already applied that correction and re-pinpointing the ACK at
    /// its frame rewinds the client to the stale pose on every later packet.
    /// In-flight protection is the caller's delivery-tracked pending correction.
    pub fn command_ack(
        &self,
        tick: u32,
        latest_input: Option<u32>,
        selected: Option<&Correction>,
    ) -> u32 {
        let newest = latest_input.unwrap_or(tick);
        let replay_from = selected
            .filter(|candidate| candidate.body == self.body)
            .map(Correction::frame)
            .or_else(|| {
                self.snapshot_for(tick)
                    .map(|(frame, _)| self.corrected.unwrap_or(frame))
            })
            .unwrap_or(tick);
        // A fresh body can have no usable pose yet while the room clock trails
        // the input stream. Its initial pose already replaces the earlier history.
        let replay_from = replay_from.max(self.processed_at_spawn.unwrap_or_default());
        newest.min(replay_from.saturating_add(ACK_LEAD))
    }

    /// Commit after the selected datagram has been sent successfully.
    pub fn sent(&mut self, correction: &Correction) -> bool {
        if correction.body != self.body
            || self.corrected.is_some_and(|sent| correction.frame <= sent)
        {
            return false;
        }
        self.corrected = Some(correction.frame);
        if self
            .impulse_correction
            .is_some_and(|(_, through)| correction.frame >= through)
        {
            self.impulse_correction = None;
        }
        true
    }
}

//! Room-local execution and fault types. Unwinding never resumes a damaged room.

use super::*;
use crate::game_instance::TeamMemberCounts;
use std::panic::{AssertUnwindSafe, catch_unwind};
use thiserror::Error;

pub(super) struct WorldStart {
    pub(super) scene: Box<PreparedScene>,
    pub(super) cards: Vec<PlayerCard>,
    pub(super) slots: Vec<Option<i8>>,
}

#[cfg(test)]
impl WorldStart {
    pub(super) fn new(scene: PreparedScene, card: PlayerCard) -> Self {
        let slot = scene.custom_slot;
        Self {
            scene: Box::new(scene),
            cards: vec![card],
            slots: vec![slot],
        }
    }
}

pub(super) struct RoomWorld {
    pub(super) scene: Box<PreparedScene>,
    pub(super) cards: Vec<PlayerCard>,
    pub(super) patrol: PatrolScript,
    #[cfg(any(test, feature = "inspector", feature = "lua-debug"))]
    pub(super) patrol_generation: u64,
}

pub(super) struct Player {
    pub(super) info: MatchPlayer,
    pub(super) entity: u32,
    pub(super) gone: bool,
    pub(super) room_slot: Option<i8>,
}

impl Player {
    pub(super) fn quanta(&self) -> u32 {
        if self.info.tournament {
            TOURNAMENT_QUANTA
        } else {
            RETAIL_QUANTA
        }
    }
}

pub(super) struct Room {
    pub(super) map: GameMap,
    pub(super) players: Vec<Player>,
    pub(super) members: IndexMap<u32, RoomMember>,
    pub(super) world: Option<RoomWorld>,
    #[cfg(any(test, feature = "inspector"))]
    pub(super) debug_control: RoomDebugControl,
    #[cfg(test)]
    pub(super) injection: Option<(RoomStage, InjectedFault)>,
}

#[cfg(any(test, feature = "inspector"))]
#[derive(Clone, Copy, Debug)]
pub(super) struct RoomDebugControl {
    paused: bool,
    pending_steps: u32,
    stepped_ticks: u64,
    sim_tick: u32,
    sim_now: Duration,
    last_global_tick: u32,
    last_global_now: Duration,
    step_send_pending: bool,
}

#[cfg(any(test, feature = "inspector"))]
#[derive(Clone, Copy, Debug)]
pub(super) struct RoomTickPlan {
    pub(super) tick: u32,
    pub(super) now: Duration,
    pub(super) simulate: bool,
    pub(super) stepped: bool,
    pub(super) send_world: bool,
}

#[cfg(any(test, feature = "inspector"))]
impl RoomDebugControl {
    pub(super) fn new(tick: u32, now: Duration) -> Self {
        Self {
            paused: false,
            pending_steps: 0,
            stepped_ticks: 0,
            sim_tick: tick,
            sim_now: now,
            last_global_tick: tick,
            last_global_now: now,
            step_send_pending: false,
        }
    }

    pub(super) fn paused(&self) -> bool {
        self.paused
    }

    pub(super) fn sim_tick(&self) -> u32 {
        self.sim_tick
    }

    pub(super) fn sim_now(&self) -> Duration {
        self.sim_now
    }

    pub(super) fn status(&self) -> game_debug::RoomControlStatus {
        game_debug::RoomControlStatus {
            paused: self.paused,
            pending_steps: self.pending_steps,
            sim_tick: self.sim_tick,
            stepped_ticks: self.stepped_ticks,
            max_step_budget: game_debug::MAX_DEBUG_STEP_BUDGET,
        }
    }

    pub(super) fn apply(
        &mut self,
        command: game_debug::RoomControlCommand,
    ) -> io::Result<game_debug::RoomControlStatus> {
        match command {
            game_debug::RoomControlCommand::Pause => {
                self.paused = true;
                self.pending_steps = 0;
            }
            game_debug::RoomControlCommand::Resume => {
                self.paused = false;
                self.pending_steps = 0;
                self.step_send_pending = false;
            }
            game_debug::RoomControlCommand::Step(steps) => {
                if !self.paused {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "room must be paused before stepping",
                    ));
                }
                if steps == 0 || steps > game_debug::MAX_DEBUG_STEP_BUDGET {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "step count out of bounds",
                    ));
                }
                let next = self
                    .pending_steps
                    .checked_add(steps)
                    .filter(|&total| total <= game_debug::MAX_DEBUG_STEP_BUDGET)
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "room step budget exceeded")
                    })?;
                self.pending_steps = next;
            }
        }
        Ok(self.status())
    }

    pub(super) fn plan_tick(
        &mut self,
        global_tick: u32,
        global_now: Duration,
        send_frames: bool,
    ) -> RoomTickPlan {
        let tick_delta = global_tick.saturating_sub(self.last_global_tick);
        let now_delta = global_now.saturating_sub(self.last_global_now);
        self.last_global_tick = global_tick;
        self.last_global_now = global_now;
        if !self.paused {
            self.sim_tick = self.sim_tick.saturating_add(tick_delta);
            self.sim_now = self.sim_now.saturating_add(now_delta);
            self.step_send_pending = false;
            RoomTickPlan {
                tick: self.sim_tick,
                now: self.sim_now,
                simulate: true,
                stepped: false,
                send_world: send_frames,
            }
        } else if self.pending_steps > 0 {
            self.pending_steps -= 1;
            self.stepped_ticks = self.stepped_ticks.saturating_add(1);
            self.sim_tick = self.sim_tick.saturating_add(1);
            self.sim_now = self.sim_now.saturating_add(crate::game_clock::TICK_PERIOD);
            self.step_send_pending = !send_frames;
            RoomTickPlan {
                tick: self.sim_tick,
                now: self.sim_now,
                simulate: true,
                stepped: true,
                send_world: send_frames,
            }
        } else {
            let send_world = if send_frames && self.step_send_pending {
                self.step_send_pending = false;
                true
            } else {
                false
            };
            RoomTickPlan {
                tick: self.sim_tick,
                now: self.sim_now,
                simulate: false,
                stepped: false,
                send_world,
            }
        }
    }

    pub(super) fn reset_on_drain(&mut self) {
        self.paused = false;
        self.pending_steps = 0;
        self.step_send_pending = false;
    }
}

impl Room {
    pub(super) fn member_loaded(&self, connection: u32) -> bool {
        self.members
            .get(&connection)
            .and_then(|member| member.peer.as_ref())
            .is_some_and(|peer| peer.world.world_started())
    }

    pub(super) fn is_paused(&self) -> bool {
        #[cfg(any(test, feature = "inspector"))]
        {
            self.debug_control.paused()
        }
        #[cfg(not(any(test, feature = "inspector")))]
        {
            false
        }
    }

    pub(super) fn sim_tick(&self, global_tick: u32) -> u32 {
        #[cfg(any(test, feature = "inspector"))]
        {
            let _ = global_tick;
            self.debug_control.sim_tick()
        }
        #[cfg(not(any(test, feature = "inspector")))]
        {
            global_tick
        }
    }

    pub(super) fn sim_now(&self, global_now: Duration) -> Duration {
        #[cfg(any(test, feature = "inspector"))]
        {
            let _ = global_now;
            self.debug_control.sim_now()
        }
        #[cfg(not(any(test, feature = "inspector")))]
        {
            global_now
        }
    }
}

pub(super) struct RoomMember {
    pub(super) slot: usize,
    pub(super) peer: Option<Peer>,
}

impl Room {
    pub(super) fn team_member_counts(&self) -> TeamMemberCounts {
        TeamMemberCounts::from_teams(
            self.map.free_for_all,
            self.players
                .iter()
                .filter(|player| !player.gone)
                .map(|player| player.info.team),
        )
    }

    pub(super) fn appearance(&self, slot: usize) -> Option<PlayerAppearance<'_>> {
        let player = self.players.get(slot).filter(|player| !player.gone)?;
        let world = self.world.as_ref()?;
        Some(PlayerAppearance {
            entity: player.entity,
            slot: player.room_slot.or_else(|| i8::try_from(slot).ok())?,
            team: player.info.team,
            card: world.cards.get(slot)?,
        })
    }

    pub(super) fn message(&self, slot: usize, initial: bool) -> Result<Message, RoomError> {
        let members: Vec<_> = self
            .players
            .iter()
            .map(|player| InstanceMember {
                entity: player.entity,
                name: &player.info.name,
                team: player.info.team,
                gone: player.gone,
                ranked: player.info.ranked,
            })
            .collect();
        let seated = if initial {
            Vec::new()
        } else {
            self.world
                .as_ref()
                .map(|world| world.scene.simulation().seated_bots())
                .unwrap_or_default()
        };
        let bots: Vec<_> = seated
            .iter()
            .map(|bot| crate::game_instance::SeatedBot {
                slot: bot.slot,
                controller: bot.controller,
                name: &bot.name,
                team: bot.team,
            })
            .collect();
        let instance = Instance {
            map: &self.map,
            members: &members,
            bots: &bots,
        };
        let player = self
            .players
            .get(slot)
            .ok_or(RoomError::Invariant("member slot outside roster"))?;
        Ok(if initial {
            instance.load(player.entity, player.quanta())
        } else {
            instance.update(player.entity)
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum RoomStage {
    Admission,
    Routing,
    Receive,
    Input,
    Bots,
    Projectiles,
    FinishTick,
    Loading,
    Send,
    Retire,
    Skin,
    #[cfg(any(test, feature = "inspector"))]
    Debug,
    Drain,
}

impl RoomStage {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Admission => "admission",
            Self::Routing => "routing",
            Self::Receive => "receive",
            Self::Input => "input",
            Self::Bots => "bots",
            Self::Projectiles => "projectiles",
            Self::FinishTick => "finish_tick",
            Self::Loading => "loading",
            Self::Send => "send",
            Self::Retire => "retire",
            Self::Skin => "skin",
            #[cfg(any(test, feature = "inspector"))]
            Self::Debug => "debug",
            Self::Drain => "drain",
        }
    }
}

#[derive(Debug, Error)]
pub(super) enum RoomError {
    #[error("room invariant: {0}")]
    Invariant(&'static str),
    #[error("room operation: {0}")]
    Operation(#[from] io::Error),
    #[error("room combat: {0}")]
    Combat(#[from] crate::game_combat::CombatError),
    #[error("room frame: {0}")]
    Frame(#[from] crate::world::WorldError),
    #[error("room message: {0}")]
    Channel(#[from] crate::game_messages::ChannelError),
    #[error("room reliable stream: {0}")]
    Reliable(#[from] crate::game_egress::OrdinalExhausted),
    #[error("room link: {0:?}")]
    Link(crate::game_connection::TransmitError),
    #[error("socket transport: {0}")]
    Transport(#[source] io::Error),
    #[error("room operation panicked")]
    Panicked,
}

#[derive(Debug, Error)]
pub(super) enum WorkerError {
    #[error("game worker routing invariant: {0}")]
    Routing(&'static str),
    #[error("game worker transport: {0}")]
    Transport(#[source] io::Error),
}

impl From<WorkerError> for io::Error {
    fn from(error: WorkerError) -> Self {
        Self::other(error)
    }
}

#[derive(Clone, Debug)]
pub(super) struct FaultRecord {
    pub(super) id: MatchId,
    pub(super) stage: RoomStage,
    pub(super) connection: Option<u32>,
    pub(super) tick: u32,
    pub(super) reason: &'static str,
}

impl RoomError {
    pub(super) fn category(&self) -> &'static str {
        match self {
            Self::Invariant(_) => "invariant",
            Self::Operation(_) => "operation",
            Self::Combat(_) => "combat",
            Self::Frame(_) => "frame",
            Self::Channel(_) => "message",
            Self::Reliable(_) => "reliable",
            Self::Link(_) => "link",
            Self::Transport(_) => "transport",
            Self::Panicked => "panic",
        }
    }
}

#[cfg(test)]
#[derive(Clone, Copy)]
pub(super) enum InjectedFault {
    Error,
    Panic,
    BrokenBot,
}

/// The closure may borrow only this room, immutable catalogs and the current
/// connection's Sender. On unwind the caller removes the room and its links;
/// neither its peer nor ECS state is reused. Global routing is outside this
/// boundary. This fallback requires panic=unwind; abort/OOM remain fatal.
pub(super) fn guard_room<T>(
    room: &mut Room,
    stage: RoomStage,
    operation: impl FnOnce(&mut Room) -> Result<T, RoomError>,
) -> Result<T, RoomError> {
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(test)]
        if room.injection.is_some_and(|(at, _)| at == stage) {
            match room.injection.take().map(|(_, fault)| fault) {
                Some(InjectedFault::Error) => {
                    return Err(RoomError::Invariant("injected room failure"));
                }
                Some(InjectedFault::Panic) => panic!("injected room failure"),
                Some(InjectedFault::BrokenBot) => {
                    let scene = &mut room
                        .world
                        .as_mut()
                        .ok_or(RoomError::Invariant("bot fault requires a prepared room"))?
                        .scene;
                    if !scene.invalidate_bot_component() {
                        return Err(RoomError::Invariant("bot fault requires a bot"));
                    }
                }
                None => (),
            }
        }
        #[cfg(not(test))]
        let _ = stage;
        operation(room)
    }))
    .unwrap_or(Err(RoomError::Panicked))
}

impl Room {
    /// Temporarily detach just this peer to permit simultaneous room simulation
    /// and delivery borrows. Failure leaves it detached, and retires the room.
    pub(super) fn with_peer<T>(
        &mut self,
        connection: u32,
        operation: impl FnOnce(&mut Room, &mut Peer, usize) -> Result<T, RoomError>,
    ) -> Result<T, RoomError> {
        let member = self
            .members
            .get_mut(&connection)
            .ok_or(RoomError::Invariant("routed member is missing"))?;
        let slot = member.slot;
        let mut peer = member
            .peer
            .take()
            .ok_or(RoomError::Invariant("active peer is missing"))?;
        if self.players.get(slot).is_none_or(|player| player.gone) {
            return Err(RoomError::Invariant(
                "active member has no live roster slot",
            ));
        }
        let result = operation(self, &mut peer, slot)?;
        self.members
            .get_mut(&connection)
            .ok_or(RoomError::Invariant("member disappeared during room work"))?
            .peer = Some(peer);
        Ok(result)
    }

    pub(super) fn admit(&mut self, connection: u32) -> Result<(), RoomError> {
        let member = self
            .members
            .get_mut(&connection)
            .ok_or(RoomError::Invariant("admitted connection has no member"))?;
        if member.peer.is_some() {
            return Err(RoomError::Invariant("connection admitted twice"));
        }
        let player = self
            .players
            .get(member.slot)
            .filter(|player| !player.gone)
            .ok_or(RoomError::Invariant(
                "admitted member has no live roster slot",
            ))?;
        let entity = player.entity;
        let team = player.info.team;
        member.peer = Some(Peer::new(entity));
        if let Some(world) = &mut self.world {
            world
                .scene
                .simulation_mut()
                .voice_chat_mut()
                .join(entity, crate::game_replay::VoiceChannel::Team(team));
        }
        Ok(())
    }

    pub(super) fn retire_member(
        &mut self,
        connection: u32,
        now_secs: f64,
    ) -> Result<(), RoomError> {
        if let Some(member) = self.members.shift_remove(&connection) {
            let player = self
                .players
                .get_mut(member.slot)
                .ok_or(RoomError::Invariant("retired member has no roster slot"))?;
            if player.gone {
                return Err(RoomError::Invariant("retired roster slot already gone"));
            }
            player.gone = true;
            let entity = player.entity;
            let counts = self.team_member_counts();
            if let Some(world) = &mut self.world {
                world.scene.retire_projectiles(connection);
                let simulation = world.scene.simulation_mut();
                simulation.flush_leaving_player_career(entity, &self.map.mode_name, now_secs);
                simulation.voice_chat_mut().leave(entity);
                simulation.retire_player_owner(entity);
                simulation.set_team_member_counts(counts);
                for other in self
                    .members
                    .values_mut()
                    .filter_map(|member| member.peer.as_mut())
                {
                    other.world.retire_participant(entity);
                }
            }
        }
        Ok(())
    }

    pub(super) fn move_custom_seat(
        &mut self,
        connection: u32,
        lobby_team: u8,
        requested: Option<u8>,
        spectator_capacity: u8,
        schemas: &Schemas,
    ) -> Result<Option<u8>, RoomError> {
        use crate::room_primitives::{FREE_FOR_ALL_ROSTER_TEAM, SPECTATOR_TEAM, choose_seat};
        let Some(member) = self.members.get(&connection) else {
            return Ok(None);
        };
        let index = member.slot;
        let Some(player) = self.players.get(index).filter(|player| !player.gone) else {
            return Ok(None);
        };
        let Some(prior_slot) = player.room_slot else {
            return Ok(None);
        };
        let (team, capacity) = match lobby_team {
            SPECTATOR_TEAM => (SPECTATOR_TEAM, spectator_capacity),
            FREE_FOR_ALL_ROSTER_TEAM if self.map.free_for_all => {
                (0, self.map.team_sizes.first().copied().unwrap_or(0))
            }
            0 | 1 if !self.map.free_for_all => (
                lobby_team,
                self.map
                    .team_sizes
                    .get(usize::from(lobby_team))
                    .copied()
                    .unwrap_or(0),
            ),
            _ => return Ok(None),
        };
        let Some(slot) = choose_seat(
            capacity,
            requested,
            (team == player.info.team).then_some(prior_slot as u8),
            |slot| {
                self.players.iter().enumerate().any(|(other, player)| {
                    other != index
                        && !player.gone
                        && player.info.team == team
                        && player.room_slot == Some(slot as i8)
                })
            },
        ) else {
            return Ok(None);
        };
        let crossed = player.info.team != team;
        if !crossed && prior_slot == slot as i8 {
            return Ok(Some(slot));
        }
        let entity = player.entity;
        let update = crate::match_scene::player_seat_update(
            entity,
            team,
            slot as i8,
            self.map.free_for_all,
            crossed,
        )?;
        self.players[index].info.team = team;
        self.players[index].room_slot = Some(slot as i8);
        let counts = self.team_member_counts();
        if let Some(world) = &mut self.world {
            let simulation = world.scene.simulation_mut();
            simulation.set_team_member_counts(counts);
            if crossed {
                let voice = simulation.voice_chat_mut();
                voice.leave(entity);
                if team != SPECTATOR_TEAM {
                    voice.join(entity, crate::game_replay::VoiceChannel::Team(team));
                }
                if let Some(peer) = self
                    .members
                    .get_mut(&connection)
                    .and_then(|member| member.peer.as_mut())
                {
                    peer.world.change_viewer_team(team, simulation);
                }
            }
        }
        // Build each roster from its viewer's perspective, then enqueue to existing peers.
        let viewers: Vec<_> = self
            .members
            .iter()
            .filter_map(|(&connection, member)| {
                member.peer.as_ref().map(|_| (connection, member.slot))
            })
            .collect();
        for (connection, slot) in viewers {
            let roster = self.message(slot, false)?;
            if let Some(peer) = self
                .members
                .get_mut(&connection)
                .and_then(|member| member.peer.as_mut())
            {
                peer.reliable(schemas, roster)?;
                peer.world.queue_player_seat(update.clone());
            }
        }
        Ok(Some(slot))
    }

    pub(super) fn receive(
        &mut self,
        connection: u32,
        received: &crate::game_connection::Received,
        schemas: &Schemas,
        tick: u32,
        now: Duration,
        draining: bool,
    ) -> Result<(), RoomError> {
        if received.admitted {
            self.admit(connection)?;
        }
        self.with_peer(connection, |room, peer, slot| {
            if let Some((ack, bits)) = received.ack {
                let report = peer.acknowledge(ack, bits);
                #[cfg(test)]
                if let Some(sink) = &mut peer.observed_receipts {
                    sink.push(report.clone());
                }
                if !draining {
                    peer.world.acknowledge(report, now);
                }
            }
            if received.closed {
                return Ok(());
            }
            peer.open |= received.opened;
            if draining {
                return Ok(());
            }
            if received.opened {
                peer.reliable(schemas, room.message(slot, true)?)?;
            }
            if let Some(payload) = &received.payload {
                let Peer {
                    ingress,
                    egress,
                    loading,
                    world,
                    combat_ui,
                    ..
                } = peer;
                let mut response_error = None;
                let commands = ingress.receive(schemas, payload, |message, command_frame| {
                    match MessageKind::from(message.id) {
                        MessageKind::Ping => {
                            let received = wall_nanoseconds();
                            if let Ok(pong) = pong(&message.fields, received, wall_nanoseconds()) {
                                let result = encode(schemas, pong.id, &pong.fields)
                                    .map_err(RoomError::from)
                                    .and_then(|bytes| {
                                        egress.queue_reliable(bytes).map_err(RoomError::from)
                                    });
                                if let Err(error) = result {
                                    response_error.get_or_insert(error);
                                }
                            }
                        }
                        MessageKind::MapLoaded => {
                            loading.mark_loaded(now);
                        }
                        MessageKind::GameMessage => {
                            if let Some(room_world) = &room.world {
                                world.queue_game_message(
                                    room_world.scene.heroes(),
                                    tick,
                                    now,
                                    message,
                                );
                            }
                        }
                        MessageKind::WheelAction => {
                            if let Some(world_state) = &room.world {
                                world.queue_wheel_action(
                                    world_state.scene.simulation(),
                                    &message,
                                    command_frame,
                                );
                            }
                        }
                        MessageKind::CardVote => {
                            let card_id = message
                                .fields
                                .get(&0x80)
                                .and_then(|v| match *v {
                                    crate::jam_codec::Value::Unsigned(id) => Some(id as usize),
                                    crate::jam_codec::Value::Signed(id) if id >= 0 => {
                                        Some(id as usize)
                                    }
                                    _ => None,
                                })
                                .unwrap_or(0);
                            if let Some(world_state) = &mut room.world {
                                let voter = world.owner();
                                if let Some(card) = world_state
                                    .scene
                                    .simulation_mut()
                                    .scoreboard_mut()
                                    .vote_card(voter, card_id)
                                {
                                    let vote_notice = CombatNotice::CardVoteUpdate {
                                        card_index: card.card_id as u32,
                                        votes: card.votes,
                                        epic: card.epic(),
                                    };
                                    combat_ui.queue_legacy(vote_notice);
                                    for member in room.members.values_mut() {
                                        if let Some(other) = &mut member.peer {
                                            other.queue_combat_notice(vote_notice);
                                        }
                                    }
                                }
                            }
                        }
                        _ => (),
                    }
                });
                if let Some(error) = response_error {
                    return Err(error);
                }
                // Invalid external input remains a rejected packet, not a room fault.
                if let (Ok(commands), Some(_)) = (commands, &room.world) {
                    world.queue_commands(tick, &commands);
                }
            }
            Ok(())
        })
    }

    pub(super) fn input(
        &mut self,
        connection: u32,
        tick: u32,
        now: Duration,
        budget: usize,
    ) -> Result<(usize, bool), RoomError> {
        self.with_peer(connection, |room, peer, slot| {
            let (quanta, player_entity, team, room_slot) = {
                let player = room
                    .players
                    .get(slot)
                    .ok_or(RoomError::Invariant("input without viewer"))?;
                (player.quanta(), player.entity, player.info.team, player.room_slot)
            };
            let world = room
                .world
                .as_mut()
                .ok_or(RoomError::Invariant("input without world"))?;
            let viewer = PlayerAppearance {
                entity: player_entity,
                slot: room_slot.or_else(|| i8::try_from(slot).ok())
                    .ok_or(RoomError::Invariant("input without viewer"))?,
                team,
                card: &world.cards[slot],
            };
            let context = ShotContext {
                team: viewer.team,
                quanta,
                tick,
                now,
            };
            world
                .scene
                .simulation_mut()
                .prepare_peer_movement_frame(tick)?;
            world.scene.simulation_mut().prepare_spatial_frame(tick)?;
            // Movement/input failure previously closes this member. Keep that
            // scope and report the cause; body-script failures are handled locally.
            let activity = world.scene.owner_room_activity();
            if let Some(id) = peer.world.active_body_id() {
                world
                    .scene
                    .simulation_mut()
                    .set_player_activity(id, activity);
            }
            let mut used = 0;
            let leave = loop {
                let remaining = budget - used;
                let (steps, leave) = match peer.world.advance_input(
                    &mut world.scene,
                    &viewer,
                    context.quanta,
                    remaining,
                ) {
                    Ok(result) => result,
                    Err(error) => {
                        eprintln!(
                            "Game input for connection {connection} at frame {tick} stopped: {error}"
                        );
                        (remaining, true)
                    }
                };
                if steps > remaining {
                    return Err(RoomError::Invariant("input exceeded assigned budget"));
                }
                used += steps;
                let shots = peer.world.take_hitscan(world.scene.simulation_mut());
                let settled_shots = !shots.is_empty();
                if (!leave && peer.world.combat_body_active()) || settled_shots {
                    let (bots, queries) = world.scene.bot_simulation();
                    bots.activate_combat();
                    let mut settled_hits = Vec::new();
                    for (shot, policy) in shots {
                        if let Some(hit) =
                            bots.hitscan_with_policy(&queries, shot, policy, context, |entity| {
                                peer.world.actor_contact_ready(entity)
                            })?
                        {
                            settled_hits.push(hit);
                        }
                    }
                    bots.deliver_coalesced_hits(peer.world.owner(), &settled_hits);
                    for hit in settled_hits {
                        peer.bot_hit(hit);
                    }
                }
                // A batch may have yielded before a body selection so these
                // shots could settle. Resume within the same peer budget.
                if leave || used == budget || !settled_shots || !peer.world.has_input_work() {
                    break leave;
                }
            };
            if leave {
                peer.clear_world_in_room(world.scene.simulation_mut());
                world.scene.retire_projectiles(connection);
                peer.loading = MapReadiness::default();
            } else if let Some(body) = peer
                .world
                .active_body_id()
                .and_then(|id| world.scene.simulation_mut().player_body_mut(id))
            {
                body.sample_observer_clock(tick);
            }
            Ok((used, leave))
        })
    }
}

#[derive(Default)]
pub(super) struct RoomUpdates {
    pub(super) replacements: Vec<BotReplacement>,
    pub(super) created: Vec<EntityUpdate>,
    pub(super) health: Vec<EntityUpdate>,
    pub(super) retired: Vec<u32>,
    pub(super) player_events: Vec<crate::game_combat::PlayerBodyEvent>,
    pub(super) observer_player_health: Vec<(u32, EntityUpdate)>,
}

impl Room {
    pub(super) fn advance_custom_mode(&mut self, now: Duration) -> Result<(), RoomError> {
        let Some(world) = self.world.as_mut() else {
            return Ok(());
        };
        if world.scene.custom_mode_view().is_none() {
            return Ok(());
        }
        let mut loaded = [0; 2];
        for member in self.members.values() {
            let player = &self.players[member.slot];
            if !player.gone
                && member
                    .peer
                    .as_ref()
                    .is_some_and(|peer| peer.world.world_started())
            {
                if let Some(count) = loaded.get_mut(usize::from(player.info.team)) {
                    *count += 1;
                }
            }
        }
        world.scene.advance_custom_mode(now, loaded)?;
        Ok(())
    }

    pub(super) fn finish_simulation(
        &mut self,
        tick: u32,
        now: Duration,
    ) -> Result<RoomUpdates, RoomError> {
        let Some(world) = &mut self.world else {
            return Ok(RoomUpdates::default());
        };
        world.scene.simulation_mut().prepare_spatial_frame(tick)?;
        let junkenstein = world.scene.map().is_junkenstein();
        let respawn_delay = world
            .scene
            .simulation()
            .player_respawn_delay(world.scene.map().mode_guid);
        let activity = world.scene.owner_room_activity();
        world.scene.simulation_mut().sync_player_activity(activity);

        let (
            replacements,
            health,
            retired,
            messages,
            bot_sightings,
            deaths,
            observer_player_health,
            player_cues,
            projectile_reports,
        ) = {
            let (bots, queries) = world.scene.bot_simulation();
            let sightings = bots.take_player_defender_sightings();
            let replacements = bots.finish_tick(&queries, tick, now)?;
            let mut all_sightings = sightings;
            all_sightings.extend(bots.take_defender_sightings());
            (
                replacements,
                bots.take_scripted_health(),
                bots.take_retired_enemies(),
                bots.take_defender_messages(),
                all_sightings,
                bots.take_player_deaths(),
                bots.take_observer_player_health(),
                bots.take_player_cues(),
                bots.take_projectile_reports(),
            )
        };
        for death in deaths {
            if let Some(delay) = respawn_delay {
                world
                    .scene
                    .simulation_mut()
                    .schedule_player_respawn(death.body, now.saturating_add(delay));
            }
            let killcam_header = world
                .scene
                .simulation()
                .replay()
                .killcam(death.body.entity)
                .filter(|clip| clip.killer != clip.victim && !clip.frames.is_empty())
                .map(|clip| CombatNotice::HighlightHeader {
                    star_entity: clip.killer,
                    target_entity: clip.victim,
                    category: 0,
                    star_hero: clip
                        .frames
                        .last()
                        .and_then(|f| f.actors.iter().find(|a| a.entity == clip.killer))
                        .map_or(0, |a| a.hero),
                    start_tick: clip.start_tick,
                    end_tick: clip.end_tick,
                });
            for member in self.members.values_mut() {
                if let Some(peer) = &mut member.peer {
                    peer.queue_player_death(death);
                    if let Some(header) = killcam_header {
                        if peer.world.active_body_id() == Some(death.body) {
                            peer.queue_combat_notice(header);
                        }
                    }
                }
            }
        }
        if let Some(winner) = world.scene.simulation_mut().take_match_winner() {
            let mode_name = self.map.mode_name.clone();
            let sim_now_secs = f64::from(tick) * crate::game_clock::TICK_PERIOD.as_secs_f64();
            let sim = world.scene.simulation_mut();
            let card_notices: Vec<CombatNotice> = sim
                .scoreboard_mut()
                .generate_commendation_cards()
                .iter()
                .map(|card| CombatNotice::CommendationCardNotice {
                    card_index: card.card_id as u32,
                    owner: card.owner,
                    hero: card.hero,
                    stat_guid: card.stat_guid,
                    value: card.value as f32,
                })
                .collect();
            sim.record_completed_career_matches(winner, &mode_name, sim_now_secs);
            let potg_notice = sim.replay().potg().map(|potg| {
                let category = match potg.category {
                    crate::game_replay::PotgCategory::HighScore => 1,
                    crate::game_replay::PotgCategory::Lifesaver => 2,
                    crate::game_replay::PotgCategory::Sharpshooter => 3,
                    crate::game_replay::PotgCategory::Shutdown => 4,
                };
                CombatNotice::HighlightHeader {
                    star_entity: potg.star_entity,
                    target_entity: potg.star_entity,
                    category,
                    star_hero: potg.star_hero,
                    start_tick: potg.start_tick,
                    end_tick: potg.end_tick,
                }
            });
            for member in self.members.values_mut() {
                if let Some(peer) = &mut member.peer {
                    if let Some(potg) = potg_notice {
                        peer.queue_combat_notice(potg);
                    }
                    for card in &card_notices {
                        peer.queue_combat_notice(*card);
                    }
                }
            }
        }
        if !projectile_reports.is_empty() {
            for peer in self
                .members
                .values_mut()
                .filter_map(|member| member.peer.as_mut())
            {
                peer.world.observe_projectiles(&projectile_reports);
            }
        }
        for cue in player_cues {
            let peer = self.members.values_mut().find_map(|member| {
                self.players
                    .get(member.slot)
                    .filter(|player| !player.gone)?;
                member.peer.as_mut().filter(|peer| {
                    peer.world.owner() == cue.owner
                        && peer.world.active_body_id() == Some(cue.listener)
                })
            });
            if let Some(peer) = peer {
                match cue.notice {
                    CombatNotice::Hit { .. }
                    | CombatNotice::HealConfirm { .. }
                    | CombatNotice::HealEvent { .. }
                    | CombatNotice::Elimination { .. }
                    | CombatNotice::ScorePopup { .. } => {
                        peer.queue_shooter_notice(cue.listener, cue.notice);
                    }
                    _ => peer.queue_player_cue(cue.listener, cue.source, cue.notice),
                }
            }
        }
        if junkenstein {
            if !messages.is_empty() {
                world
                    .scene
                    .simulation_mut()
                    .deliver_player_defender_messages(None, &messages);
            }
            let voice_targets: Vec<u32> = self
                .members
                .values()
                .filter_map(|member| {
                    let player = self.players.get(member.slot)?;
                    if player.gone || player.info.team != 0 {
                        return None;
                    }
                    let peer = member.peer.as_ref()?;
                    world
                        .scene
                        .simulation()
                        .player_body_by_owner(peer.world.owner())
                        .map(|state| state.id.entity)
                })
                .collect();
            for request in world.scene.simulation_mut().take_encounter_voice_requests() {
                for &listener in &voice_targets {
                    for member in self.members.values_mut() {
                        if let Some(peer) = &mut member.peer {
                            if peer.world.spawned_body() == Some(listener) {
                                peer.queue_combat_notice(CombatNotice::Voice {
                                    anchor: request.anchor,
                                    speaker: request.speaker,
                                    listener,
                                    stimulus: request.stimulus,
                                    line: request.line,
                                });
                            }
                        }
                    }
                }
            }
            for message in bot_sightings {
                world
                    .scene
                    .simulation_mut()
                    .deliver_player_defender_sighting(message);
            }
        }
        if world
            .scene
            .control_round()
            .is_some_and(|round| round.round_index > 0)
        {
            for member in self.members.values_mut() {
                let Some(peer) = &mut member.peer else {
                    continue;
                };
                let Some(player) = self.players.get(member.slot).filter(|player| !player.gone)
                else {
                    continue;
                };
                let viewer = PlayerAppearance {
                    entity: player.entity,
                    slot: player
                        .room_slot
                        .or_else(|| i8::try_from(member.slot).ok())
                        .ok_or(RoomError::Invariant(
                            "control member has invalid roster slot",
                        ))?,
                    team: player.info.team,
                    card: &world.cards[member.slot],
                };
                peer.world.advance_control_round_spawn(
                    &mut world.scene,
                    &viewer,
                    tick,
                    player.quanta(),
                    now,
                )?;
            }
        }
        if respawn_delay.is_some() && !world.scene.simulation().encounter_screens_complete() {
            for member in self.members.values_mut() {
                let Some(peer) = &mut member.peer else {
                    continue;
                };
                let Some(victim) = peer.world.active_body_id() else {
                    continue;
                };
                let Some(due) = world.scene.simulation().pending_player_respawn(victim) else {
                    continue;
                };
                // Keep the victim notice eligible until reliable admission.
                // An unavailable UI identity cannot block respawn indefinitely.
                if now < due
                    || (now < due.saturating_add(SILENCE_TIME) && peer.death_notice_pending(victim))
                {
                    continue;
                }
                let Some(player) = self.players.get(member.slot).filter(|player| !player.gone)
                else {
                    continue;
                };
                let viewer = PlayerAppearance {
                    entity: player.entity,
                    slot: player
                        .room_slot
                        .or_else(|| i8::try_from(member.slot).ok())
                        .ok_or(RoomError::Invariant(
                            "respawn member has invalid roster slot",
                        ))?,
                    team: player.info.team,
                    card: &world.cards[member.slot],
                };
                if let Err(error) = peer.world.advance_player_respawn(
                    &mut world.scene,
                    &viewer,
                    tick,
                    player.quanta(),
                    now,
                ) {
                    eprintln!("player {:08X} respawn rejected: {error}", viewer.entity);
                }
            }
        }
        if !world.scene.simulation().encounter_screens_complete() {
            for member in self.members.values_mut() {
                let Some(peer) = &mut member.peer else {
                    continue;
                };
                let Some(player) = self.players.get(member.slot).filter(|player| !player.gone)
                else {
                    continue;
                };
                let Some(slot) = player.room_slot.or_else(|| i8::try_from(member.slot).ok()) else {
                    continue;
                };
                let viewer = PlayerAppearance {
                    entity: player.entity,
                    slot,
                    team: player.info.team,
                    card: &world.cards[member.slot],
                };
                if let Err(error) = peer.world.advance_assembly_selection(
                    &mut world.scene,
                    &viewer,
                    tick,
                    player.quanta(),
                    now,
                ) {
                    eprintln!(
                        "player {:08X} assembly spawn rejected: {error}",
                        viewer.entity
                    );
                }
                if let Err(error) = peer.world.advance_body_swap(
                    &mut world.scene,
                    &viewer,
                    tick,
                    player.quanta(),
                    now,
                ) {
                    eprintln!("player {:08X} body swap rejected: {error}", viewer.entity);
                }
                #[cfg(feature = "lua-mods")]
                if let Err(error) = peer.world.advance_mod_hero_switch(
                    &mut world.scene,
                    &viewer,
                    tick,
                    player.quanta(),
                    now,
                ) {
                    eprintln!(
                        "player {:08X} mod hero switch rejected: {error}",
                        viewer.entity
                    );
                }
            }
        }
        Ok(RoomUpdates {
            replacements,
            created: world.scene.take_enemy_creates(),
            health,
            retired,
            player_events: world.scene.simulation_mut().take_player_events(),
            observer_player_health,
        })
    }
}

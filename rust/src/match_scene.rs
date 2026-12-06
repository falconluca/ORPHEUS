//! Match entity baselines and the shared mode presentation frame.

use std::{collections::HashMap, io};

use crate::{
    bits::BitWriter,
    game_body::yaw_rotation,
    game_bots::Bot,
    game_content::GameMap,
    game_instance::FREE_FOR_ALL_TEAM,
    game_stats::GMP_STATS,
    pvp_mode::MatchPhase,
    script_graph::{Graph, GraphStore, asset_guid},
    script_init::{Snapshot, StateKind},
    script_wire::{self, Instance, Layout, Variables},
    world::{
        Component, ComponentValue, Create, EQUIPPED_COSMETICS, EntityUpdate, GAME_MODE_ENTITY,
        Operation, PLAYER_PATH, SkinTheme, WITH_PARTICIPANT, WITH_SCALE, WITH_TRANSFORM, health,
    },
};

const PLAYER_DEFINITION: u64 = 0x0400_0000_0000_000e;
const GAME_MODE_DEFINITION: u64 = 0x0400_0000_0000_16b2;
const PLAYER_FILTER: u64 = 0x0004_0001;
const TEAM_BIT: u64 = 0x0080_0000;
pub(crate) const HERO_BIT: u64 = 0x1;
pub(crate) const DEAD_BIT: u64 = 0x10;
const MODE_UI: u32 = 0x0cb6;
const MODE_UI_STATE: usize = 21;
const MODE_PHASE_RECEIVER: u32 = 0x0cbb;
const MODE_WAIT_HUD: u32 = 0x1feb;
const MODE_COUNTDOWN: u32 = 1303;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Possession {
    pub body: u32,
    pub hero: u64,
    pub skin: Option<u64>,
}

impl Possession {
    pub(crate) const CLEARED: Self = Self {
        body: 0,
        hero: 0,
        skin: Some(0),
    };

    pub fn components(self) -> [Component; 2] {
        [
            fields(44, vec![Some(ComponentValue::Entity(self.body)); 3]),
            fields(
                75,
                vec![
                    Some(ComponentValue::Id(self.hero)),
                    self.skin.map(ComponentValue::Id),
                    None,
                    Some(ComponentValue::Id(self.hero)),
                ],
            ),
        ]
    }
}

pub struct PlayerAppearance<'a> {
    pub entity: u32,
    pub slot: i8,
    pub team: u8,
    pub card: &'a PlayerCard,
}

#[derive(Clone, Debug, Default)]
pub struct PlayerCard {
    pub account: [u64; 2],
    pub battle_tag: String,
    pub level: Option<u32>,
    pub portrait_frame: Option<u64>,
    pub ranked: Option<(i16, i16, i8)>,
    pub role: Option<i8>,
    pub skins: HashMap<u64, SkinTheme>,
    pub(crate) wheel_cosmetics: HashMap<u64, WheelCosmetics>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WheelCosmetics {
    pub sprays: [u64; 4],
    pub emotes: [u64; 4],
    pub emote_aliases: [u64; 4],
    pub emote_blend_trees: [u64; 4],
    pub voice_effects: [u64; 4],
}

impl PlayerCard {
    pub(crate) fn possession_components(&self, possession: Possession) -> Vec<Component> {
        let mut components = possession.components().to_vec();
        if !self.wheel_cosmetics.is_empty() {
            let loadout = self
                .wheel_cosmetics
                .get(&possession.hero)
                .copied()
                .unwrap_or_default();
            let slots = |guids: [u64; 4]| guids.map(|guid| Some(ComponentValue::Id(guid)));
            let mut values = slots(loadout.sprays).to_vec();
            // Field four is outside the four spray and four emote slots.
            values.push(None);
            values.extend(slots(loadout.emotes));
            components.push(fields(EQUIPPED_COSMETICS, values));
        }
        components
    }
}

pub fn player_create(
    map: &GameMap,
    player: &PlayerAppearance<'_>,
    possession: Option<Possession>,
    owner_board: Option<Component>,
) -> io::Result<EntityUpdate> {
    use ComponentValue::*;
    let card = player.card;
    let team = if map.free_for_all && player.team != crate::room_primitives::SPECTATOR_TEAM {
        FREE_FOR_ALL_TEAM
    } else {
        player.team
    };
    let mut components = vec![
        fields(26, vec![Some(Id(PLAYER_FILTER | team_bit(team)?))]),
        fields(
            29,
            vec![
                Some(DbId(card.account[0], card.account[1])),
                (!card.battle_tag.is_empty()).then(|| Text(card.battle_tag.clone())),
                card.level.map(U32),
                None,
                None,
                None,
                None,
                card.ranked.map(|rank| I16(rank.0)),
                card.ranked.map(|rank| I16(rank.1)),
                card.ranked.map(|rank| I8(rank.2)),
            ],
        ),
        fields(
            74,
            vec![
                card.portrait_frame.filter(|&guid| guid != 0).map(Id),
                None,
                Some(I8(player.slot)),
                None,
                None,
                card.role.filter(|&role| role != 0).map(I8),
                Some(U8(1)),
                Some(U8(1)),
            ],
        ),
    ];
    if let Some(possession) = possession {
        components.extend(card.possession_components(possession));
    }
    if let Some(board) = owner_board {
        if board.index != GMP_STATS {
            return Err(invalid("the player board requires component 64"));
        }
        components.push(board);
    }
    let mut definition = Create::new(PLAYER_DEFINITION, components);
    definition.flags = WITH_PARTICIPANT | PLAYER_PATH | WITH_TRANSFORM | WITH_SCALE;
    Ok(create(player.entity, definition))
}

pub(crate) fn player_seat_update(
    entity: u32,
    team: u8,
    slot: i8,
    free_for_all: bool,
    clear_possession: bool,
) -> io::Result<EntityUpdate> {
    use ComponentValue::*;
    let wire_team = if free_for_all && team != crate::room_primitives::SPECTATOR_TEAM {
        FREE_FOR_ALL_TEAM
    } else {
        team
    };
    let mut components = vec![
        fields(26, vec![Some(Id(PLAYER_FILTER | team_bit(wire_team)?))]),
        fields(
            74,
            vec![None, None, Some(I8(slot)), None, None, None, None, None],
        ),
    ];
    if clear_possession {
        components.extend(Possession::CLEARED.components());
    }
    Ok(EntityUpdate {
        entity,
        operation: Some(Operation::Update(components)),
        ..Default::default()
    })
}

pub fn mode_create(mode: u64, preset: u64) -> EntityUpdate {
    create(
        GAME_MODE_ENTITY,
        Create::new(
            GAME_MODE_DEFINITION,
            vec![fields(
                114,
                vec![
                    None,
                    Some(ComponentValue::Id(mode)),
                    (preset != 0).then_some(ComponentValue::Id(preset)),
                ],
            )],
        ),
    )
}

pub(crate) fn bot_filter_component(team: u8, dead: bool) -> io::Result<Component> {
    team_filter_component(team, HERO_BIT | if dead { DEAD_BIT } else { 0 })
}

pub(crate) fn team_filter_component(team: u8, actor_flags: u64) -> io::Result<Component> {
    let filter = team_bit(team)? | actor_flags;
    Ok(fields(26, vec![Some(ComponentValue::Id(filter))]))
}

/// The match freezes each bot's pose and pools when it queues the create.
pub fn bot_create(bot: &Bot, vitals: Option<&crate::vitals::Vitals>) -> io::Result<EntityUpdate> {
    let pools = vitals.map_or_else(
        || health(bot.spawn.health as f32, bot.spawn.health as f32, 0.0, 0.0),
        crate::vitals::Vitals::component,
    );
    let team = bot_filter_component(bot.spawn.team, bot.dead)?;
    let mut definition = Create::new(bot.spawn.body, vec![pools, team]);
    definition.position = bot.position.map(|position| position as f32);
    definition.rotation = yaw_rotation(bot.yaw.round_ties_even());
    Ok(create(bot.entity, definition))
}

/// Create a seated bot's controller entity carrying team filter (26) and roster slot (74).
pub fn bot_controller_create(controller: u32, slot: u8, team: u8) -> io::Result<EntityUpdate> {
    use ComponentValue::*;
    let seat = i8::try_from(slot).map_err(|_| invalid("invalid bot seat"))?;
    let mut definition = Create::new(
        PLAYER_DEFINITION,
        vec![
            fields(26, vec![Some(Id(PLAYER_FILTER | team_bit(team)?))]),
            fields(
                74,
                vec![
                    None,
                    None,
                    Some(I8(seat)),
                    None,
                    None,
                    None,
                    Some(U8(1)),
                    Some(U8(1)),
                ],
            ),
        ],
    );
    definition.flags = WITH_PARTICIPANT | WITH_TRANSFORM | WITH_SCALE;
    Ok(create(controller, definition))
}

/// Bind a seated bot's controller to its current body entity and hero definition.
pub fn bot_controller_possession(controller: u32, body: u32, hero: u64) -> EntityUpdate {
    EntityUpdate {
        entity: controller,
        operation: Some(Operation::Update(
            Possession {
                body,
                hero,
                skin: None,
            }
            .components()
            .to_vec(),
        )),
        ..EntityUpdate::default()
    }
}

/// Build the initial world before the local player picks a hero.
pub fn initial_world<'a>(
    map: &GameMap,
    player: &PlayerAppearance<'_>,
    board: Component,
    bots: impl IntoIterator<Item = &'a Bot>,
) -> io::Result<Vec<EntityUpdate>> {
    let bots = bots.into_iter();
    let mut updates = Vec::with_capacity(map.placeables.len() + 2 + bots.size_hint().0);
    updates.extend(map.placeables.iter().map(|&index| EntityUpdate {
        entity: 0x8000_0000 | index,
        operation: Some(Operation::Placeable(index)),
        ..EntityUpdate::default()
    }));
    updates.push(player_create(map, player, None, Some(board))?);
    updates.push(mode_create(map.mode_guid, map.preset_guid));
    for bot in bots {
        updates.push(bot_create(bot, None)?);
    }
    Ok(updates)
}

/// H=0 game mode graph with its client-only UI entry dependencies retained.
pub fn mode_ui(graphs: &GraphStore, variables: &Variables) -> io::Result<BitWriter> {
    mode_presentation(graphs, variables, None)
}

pub(crate) const MATCH_ELAPSED_VAR: u32 = 2499;
const MODE_UI_GUID: u64 = 0x0580_0000_0000_0cb6;
const MSG_SCOREBOARD_ENABLE: u64 = 0x0240_0000_0000_06df;
const MSG_PHASE_WAITING: u64 = 0x0240_0000_0000_0692;
const MSG_PHASE_ASSEMBLE: u64 = 0x0240_0000_0000_0700;
const MSG_PHASE_SETUP: u64 = 0x0240_0000_0000_0701;
const MSG_PHASE_ACTIVE: u64 = 0x0240_0000_0000_0694;
const MSG_PHASE_COMPLETE: u64 = 0x0240_0000_0000_0695;

enum ModeUiChain {
    Direct {
        host_state: u16,
        client_only: bool,
    },
    Wrapped {
        wrapper_state: u16,
        wrapper_client_only: bool,
        wrapper_graph: u32,
        host_state: u16,
        host_client_only: bool,
    },
}

fn phase_message(phase: crate::pvp_mode::MatchPhase) -> u64 {
    use crate::pvp_mode::MatchPhase;
    match phase {
        MatchPhase::Waiting => MSG_PHASE_WAITING,
        MatchPhase::Assemble => MSG_PHASE_ASSEMBLE,
        MatchPhase::Setup => MSG_PHASE_SETUP,
        MatchPhase::Active | MatchPhase::Unlock => MSG_PHASE_ACTIVE,
        MatchPhase::Complete | MatchPhase::RoundEnd => MSG_PHASE_COMPLETE,
    }
}

fn remote_message_slot(graph: &crate::script_graph::Graph, message: u64) -> Option<usize> {
    graph
        .remote_positions()
        .iter()
        .enumerate()
        .find_map(|(slot, &pos)| {
            let node = graph.node(pos)?;
            (node.class == "STU_38EE1100"
                && node
                    .field("m_gameMessage.m_gameMessage")
                    .and_then(crate::script_graph::asset_guid)
                    == Some(message))
            .then_some(slot)
        })
}

fn enable_remote_message(
    instance: &mut Instance,
    graph: &crate::script_graph::Graph,
    message: u64,
) -> io::Result<bool> {
    let Some(slot) = remote_message_slot(graph, message) else {
        return Ok(false);
    };
    let mut bits = BitWriter::new();
    // Verified STU_38EE1100 remote-full record: X=1, A=1, optional integer absent (0).
    bits.bits(3, 3).map_err(invalid)?;
    instance.states.insert(slot, bits);
    Ok(true)
}

fn subscript_graph_guid(node: &crate::script_graph::Node) -> Option<u64> {
    if node.class != "STU_37D754C8" {
        return None;
    }
    node.field("m_36F7B64C.m_36F7B64C.m_C974E369.m_graph")
        .and_then(serde_json::Value::as_str)
        .and_then(crate::accounts::parse_guid)
}

fn direct_mode_ui_host(graph: &crate::script_graph::Graph) -> Option<(u16, bool)> {
    graph.nodes.iter().find_map(|node| {
        (subscript_graph_guid(node) == Some(MODE_UI_GUID))
            .then_some(node.state.map(|state| (state, node.client_only)))
            .flatten()
    })
}

fn mode_ui_chain(graphs: &GraphStore, graph: &crate::script_graph::Graph) -> Option<ModeUiChain> {
    if let Some((host_state, client_only)) = direct_mode_ui_host(graph) {
        return Some(ModeUiChain::Direct {
            host_state,
            client_only,
        });
    }
    graph.nodes.iter().find_map(|node| {
        let state = node.state?;
        let guid = subscript_graph_guid(node)?;
        if guid >> 48 != 0x0580 {
            return None;
        }
        let child_index = (guid & 0xffff_ffff) as u32;
        let child = graphs.graph(child_index)?;
        let (host_state, host_client_only) = direct_mode_ui_host(child)?;
        Some(ModeUiChain::Wrapped {
            wrapper_state: state,
            wrapper_client_only: node.client_only,
            wrapper_graph: child_index,
            host_state,
            host_client_only,
        })
    })
}

fn mode_instances_for_mode(
    graphs: &GraphStore,
    mode_guid: u64,
    phase: Option<crate::pvp_mode::MatchPhase>,
    encounter: Option<u32>,
) -> io::Result<Vec<Instance>> {
    if encounter.is_some() {
        return mode_instances(graphs, encounter);
    }
    let Some(mode_graph) = graphs
        .mode_scripts(mode_guid)
        .and_then(|scripts| scripts.graph)
        .and_then(|index| graphs.graph(index))
    else {
        return mode_instances(graphs, None);
    };
    let Some(chain) = mode_ui_chain(graphs, mode_graph) else {
        return mode_instances(graphs, None);
    };
    let Some(ui_graph) = graphs.graph(MODE_UI) else {
        return mode_instances(graphs, None);
    };
    match chain {
        ModeUiChain::Direct {
            host_state,
            client_only: false,
        } => {
            if remote_message_slot(mode_graph, MSG_SCOREBOARD_ENABLE).is_none() {
                return mode_instances(graphs, None);
            }
            let mut root = Instance::new(1, Layout::try_from(mode_graph).map_err(invalid)?, None);
            enable_remote_message(&mut root, mode_graph, MSG_SCOREBOARD_ENABLE)?;
            if let Some(phase) = phase {
                let _ = enable_remote_message(&mut root, mode_graph, phase_message(phase))?;
            }
            // When 0CB6 is nested under the mode graph, its own remote state stays off.
            let ui = Instance::new(
                2,
                Layout::try_from(ui_graph).map_err(invalid)?,
                Some((1, host_state)),
            );
            Ok(vec![root, ui])
        }
        ModeUiChain::Direct {
            client_only: true, ..
        }
        | ModeUiChain::Wrapped {
            wrapper_client_only: true,
            ..
        } => {
            if remote_message_slot(mode_graph, MSG_SCOREBOARD_ENABLE).is_none() {
                return mode_instances(graphs, None);
            }
            let mut root = Instance::new(1, Layout::try_from(mode_graph).map_err(invalid)?, None);
            enable_remote_message(&mut root, mode_graph, MSG_SCOREBOARD_ENABLE)?;
            // Client-wrapped objective graphs (e.g. 0F4A -> 1FEB, 0EC2 -> 1FEE) expect
            // an active phase message so the objective header binds its authored label
            // instead of showing "UNSPECIFIED 0.0".
            let desired_phase = phase.unwrap_or(crate::pvp_mode::MatchPhase::Assemble);
            if !enable_remote_message(&mut root, mode_graph, phase_message(desired_phase))? {
                let _ = enable_remote_message(&mut root, mode_graph, MSG_PHASE_ASSEMBLE)?;
            }
            Ok(vec![root])
        }
        ModeUiChain::Wrapped {
            wrapper_state,
            wrapper_client_only: false,
            wrapper_graph,
            host_state,
            host_client_only,
        } => {
            let Some(wrapper) = graphs.graph(wrapper_graph) else {
                return mode_instances(graphs, None);
            };
            let has_root_board = remote_message_slot(mode_graph, MSG_SCOREBOARD_ENABLE).is_some();
            let has_wrapper_board = remote_message_slot(wrapper, MSG_SCOREBOARD_ENABLE).is_some();
            if !has_root_board && !has_wrapper_board {
                return mode_instances(graphs, None);
            }
            let mut root = Instance::new(1, Layout::try_from(mode_graph).map_err(invalid)?, None);
            if has_root_board {
                enable_remote_message(&mut root, mode_graph, MSG_SCOREBOARD_ENABLE)?;
            }
            let mut mid = Instance::new(
                2,
                Layout::try_from(wrapper).map_err(invalid)?,
                Some((1, wrapper_state)),
            );
            if has_wrapper_board {
                enable_remote_message(&mut mid, wrapper, MSG_SCOREBOARD_ENABLE)?;
            }
            let mut instances = vec![root, mid];
            if !host_client_only {
                instances.push(Instance::new(
                    3,
                    Layout::try_from(ui_graph).map_err(invalid)?,
                    Some((2, host_state)),
                ));
            }
            Ok(instances)
        }
    }
}

pub(crate) fn mode_presentation_for_mode(
    graphs: &GraphStore,
    mode_guid: u64,
    phase: Option<crate::pvp_mode::MatchPhase>,
    variables: &Variables,
    encounter: Option<u32>,
) -> io::Result<BitWriter> {
    let instances = mode_instances_for_mode(graphs, mode_guid, phase, encounter)?;
    script_wire::remote_full(&instances, variables).map_err(invalid)
}

pub(crate) fn mode_presentation(
    graphs: &GraphStore,
    variables: &Variables,
    encounter: Option<u32>,
) -> io::Result<BitWriter> {
    let instances = mode_instances(graphs, encounter)?;
    script_wire::remote_full(&instances, variables).map_err(invalid)
}

pub(crate) fn custom_mode_presentation(
    graphs: &GraphStore,
    mode: u64,
    variables: &Variables,
    phase: MatchPhase,
    seconds: u32,
) -> io::Result<BitWriter> {
    use script_wire::Value;
    let mut instances = mode_instances(graphs, None)?;
    let mut values = variables.clone();
    values.insert(MODE_COUNTDOWN, Value::Float(f64::from(seconds)));
    values.insert(19529, Value::Bool(phase == MatchPhase::Waiting));
    values.insert(19528, Value::Bool(phase == MatchPhase::Assemble));

    let phase_message = match phase {
        MatchPhase::Waiting => Some((0x0700, 11, 12, 51)),
        MatchPhase::Assemble => Some((0x0692, 5, 1, 52)),
        MatchPhase::Setup => Some((0x0701, 9, 10, 53)),
        MatchPhase::Active => Some((0x0694, 4, 2, 54)),
        _ => None,
    };
    if let Some((message, listener, for_code, stack)) = phase_message {
        let message = 0x0240_0000_0000_0000 | message;
        let sender = |graph: &Graph| {
            graph.remote_positions().iter().find_map(|&pos| {
                let node = graph.node(pos)?;
                if node.class != "STU_38EE1100"
                    || node
                        .field("m_gameMessage.m_gameMessage")
                        .and_then(asset_guid)
                        != Some(message)
                {
                    return None;
                }
                node.state
            })
        };
        // The shared custom-game waiting and assembly UX is also used for
        // maps whose selected mode has no authored phase publisher.
        let authored = graphs.mode_scripts(mode).and_then(|mode| mode.graph);
        let candidate = authored.and_then(|id| graphs.graph(id));
        let phase_sender = candidate
            .and_then(|graph| sender(graph).map(|state| (graph, state)))
            .or_else(|| {
                matches!(phase, MatchPhase::Waiting | MatchPhase::Assemble)
                    .then(|| graphs.graph(0x0f4a))
                    .flatten()
                    .and_then(|graph| sender(graph).map(|state| (graph, state)))
            });
        if let Some((graph, state)) = phase_sender {
            let mut instance = Instance::new(2, Layout::try_from(graph).map_err(invalid)?, None);
            activate_mode_state(&mut instance, graph, usize::from(state), false)?;
            instances.push(instance);
            let graph = graphs
                .graph(MODE_PHASE_RECEIVER)
                .ok_or_else(|| invalid("missing 0CBB"))?;
            let mut receiver = Instance::new(3, Layout::try_from(graph).map_err(invalid)?, None);
            activate_mode_state(&mut receiver, graph, listener, true)?;
            for state in [for_code, stack] {
                // These children can run locally after the listener receives
                // its provider. Only the remote children have wire slots.
                if graph
                    .state(state)
                    .is_some_and(|node| graph.remote_positions().contains(&node.pos))
                {
                    activate_mode_state(&mut receiver, graph, state, false)?;
                }
            }
            instances.push(receiver);
        }
    }
    if phase == MatchPhase::Waiting {
        let graph = graphs
            .graph(MODE_WAIT_HUD)
            .ok_or_else(|| invalid("missing 1FEB"))?;
        let mut hud = Instance::new(4, Layout::try_from(graph).map_err(invalid)?, None);
        hud.variables
            .insert(1923, Value::Asset(0x0de0_0000_0000_0105));
        hud.variables.insert(19529, Value::Bool(true));
        activate_mode_state(&mut hud, graph, 16, false)?;
        instances.push(hud);
    }
    script_wire::remote_full(&instances, &values).map_err(invalid)
}

fn activate_mode_state(
    instance: &mut Instance,
    graph: &Graph,
    state: usize,
    stacked: bool,
) -> io::Result<()> {
    let node = graph
        .state(state)
        .ok_or_else(|| invalid("missing mode phase state"))?;
    let slot = graph
        .remote_positions()
        .iter()
        .position(|&pos| pos == node.pos)
        .ok_or_else(|| invalid("missing mode phase state wire slot"))?;
    let mut bits = BitWriter::new();
    bits.bits(3, 2).map_err(invalid)?; // X and A
    match node.class.as_str() {
        "STU_38EE1100" => bits.bit(false), // No reply handle.
        "STUStatescriptStateGameMessageEntry" => bits.bit(stacked),
        "STUStatescriptStateUXPresenter" | "STU_CD46AF93" | "STUStatescriptStateStack" => {}
        _ => return Err(invalid("unexpected mode phase state class")),
    }
    instance.states.insert(slot, bits);
    Ok(())
}

pub(crate) fn custom_countdown_delta(seconds: u32) -> io::Result<BitWriter> {
    let mut bits = BitWriter::new();
    bits.bits(0, 2).map_err(invalid)?; // H=0
    bits.w_u16(0); // No changed instances.
    script_wire::variable_list(
        &mut bits,
        &Variables::from([(
            MODE_COUNTDOWN,
            script_wire::Value::Float(f64::from(seconds)),
        )]),
        script_wire::ValueEncoding::Compact,
    )
    .map_err(invalid)?;
    bits.bits(0, 2).map_err(invalid)?; // No frame actions.
    Ok(bits)
}

pub(crate) fn junkenstein_presentation(
    graphs: &GraphStore,
    encounter: &Snapshot,
) -> io::Result<BitWriter> {
    let instances = junkenstein_presentation_instances(graphs, encounter)?;
    script_wire::remote_full(&instances, &Variables::new()).map_err(invalid)
}

fn junkenstein_presentation_instances(
    graphs: &GraphStore,
    encounter: &Snapshot,
) -> io::Result<Vec<Instance>> {
    let root = encounter
        .instances
        .get(&2)
        .filter(|instance| instance.parent.is_none())
        .ok_or_else(|| invalid("missing Junkenstein presentation root"))?;
    let mut instances = mode_instances(graphs, Some(root.graph))?;
    if let (Some(root_graph), Some(root_wire)) = (
        graphs.graph(root.graph),
        instances.iter_mut().find(|instance| instance.id == 2),
    ) {
        let _ = enable_remote_message(root_wire, root_graph, MSG_SCOREBOARD_ENABLE)?;
    }
    // The outcome voice entries and the post-match screen manager are
    // separate children of the common HUD in the authored mode tree.
    let mut mount = |index, parent, listener| {
        let (&id, instance) = encounter
            .instances
            .iter()
            .find(|(_, instance)| instance.graph == index && instance.parent == Some(parent))
            .ok_or_else(|| invalid(format!("missing Junkenstein HUD graph {index:04X}")))?;
        let graph = graphs
            .graph(index)
            .ok_or_else(|| invalid(format!("missing graph {index:04X}")))?;
        let mut wire = Instance::new(id, Layout::try_from(graph).map_err(invalid)?, Some(parent));
        if let Some(raw) = listener {
            let node = graph
                .state(usize::from(raw))
                .filter(|node| {
                    node.class == "STUStatescriptStateGameMessageEntry"
                        && node
                            .field("m_gameMessage.m_gameMessage")
                            .and_then(crate::script_graph::asset_guid)
                            == Some(crate::pve_encounter::messages::POST_MATCH_PHASE)
                })
                .ok_or_else(|| invalid("missing Junkenstein post-match listener"))?;
            if !instance
                .states
                .get(&raw)
                .is_some_and(|state| state.active && state.kind == StateKind::MessageIdle)
            {
                return Err(invalid("Junkenstein post-match listener is inactive"));
            }
            let slot = graph
                .remote_positions()
                .iter()
                .position(|&pos| pos == node.pos)
                .ok_or_else(|| invalid("Junkenstein post-match listener is local"))?;
            // The verified remote-full message entry has X, A and stacked bits.
            let mut bits = BitWriter::new();
            bits.bits(3, 3).map_err(invalid)?;
            wire.states.insert(slot, bits);
        }
        instances.push(wire);
        Ok::<u16, io::Error>(id)
    };
    let hud = mount(0x0cbb, (2, 6), Some(0))?;
    mount(0x03f2, (hud, 44), None)?;
    mount(0x180a, (hud, 45), Some(2))?;
    // This sibling owns the authored mission notifications. Its client-only
    // presenters start locally, while the two server message entries must be
    // present before they can drive those presenters.
    let notifications = mount(0x1188, (2, 68), None)?;
    let instance = &encounter.instances[&notifications];
    let graph = graphs
        .graph(instance.graph)
        .expect("mounted notification graph");
    let wire = instances.last_mut().expect("mounted notification instance");
    for (&raw, state) in &instance.states {
        if !(state.active && state.kind == StateKind::MessageIdle) {
            continue;
        }
        let node = graph
            .state(usize::from(raw))
            .filter(|node| node.class == "STUStatescriptStateGameMessageEntry")
            .ok_or_else(|| invalid("invalid Junkenstein notification listener"))?;
        let slot = graph
            .remote_positions()
            .iter()
            .position(|&pos| pos == node.pos)
            .ok_or_else(|| invalid("Junkenstein notification listener is local"))?;
        let mut bits = BitWriter::new();
        bits.bits(3, 3).map_err(invalid)?;
        wire.states.insert(slot, bits);
    }
    Ok(instances)
}

fn mode_instances(graphs: &GraphStore, encounter: Option<u32>) -> io::Result<Vec<Instance>> {
    let graph = graphs
        .graph(MODE_UI)
        .ok_or_else(|| invalid("missing game mode UI graph 0CB6"))?;
    let state = graph
        .state(MODE_UI_STATE)
        .filter(|node| node.class == "STU_9D7BF987")
        .ok_or_else(|| invalid("missing verified mode UI shared-variable state"))?;
    let slot = graph
        .remote_positions()
        .iter()
        .position(|&pos| pos == state.pos)
        .ok_or_else(|| invalid("mode UI shared-variable state has no remote slot"))?;
    let mut instance = Instance::new(1, Layout::try_from(graph).map_err(invalid)?, None);
    let mut active = BitWriter::new();
    // The verified 9D7BF987 remote-full layout has X/A bits and no payload.
    active.bits(3, 2).map_err(invalid)?;
    instance.states.insert(slot, active);
    let mut instances = vec![instance];
    if let Some(encounter) = encounter {
        // Keep the retail entrance's UI root and mount the authored mission root.
        // The list scopes are owned by the server simulation, outside this bootstrap.
        let encounter = graphs
            .graph(encounter)
            .ok_or_else(|| invalid("missing Junkenstein encounter graph"))?;
        let ui = encounter.state(67).filter(|node| {
            node.class == "STU_37D754C8"
                && node
                    .field("m_36F7B64C.m_36F7B64C.m_C974E369.m_graph")
                    .and_then(serde_json::Value::as_str)
                    .and_then(crate::accounts::parse_guid)
                    == Some(0x0580_0000_0000_0cb6)
        });
        if ui.is_none() {
            return Err(invalid("missing Junkenstein common UI SubScript"));
        }
        instances.push(Instance::new(
            2,
            Layout::try_from(encounter).map_err(invalid)?,
            None,
        ));
    }
    Ok(instances)
}

fn create(entity: u32, definition: Create) -> EntityUpdate {
    EntityUpdate {
        entity,
        operation: Some(Operation::Create(Box::new(definition))),
        ..EntityUpdate::default()
    }
}

fn fields(index: u8, fields: Vec<Option<ComponentValue>>) -> Component {
    Component { index, fields }
}

pub(crate) fn team_bit(team: u8) -> io::Result<u64> {
    if team > FREE_FOR_ALL_TEAM {
        return Err(invalid("invalid team for a player or bot"));
    }
    Ok(TEAM_BIT << team)
}

/// Recover the assigned slot from a canonical spawn team bit (with optional HERO_BIT/DEAD_BIT).
pub(crate) fn team_from_spawn_filter(filter: u64) -> Option<u8> {
    let team_bits = filter & !(HERO_BIT | DEAD_BIT);
    if team_bits == 0 {
        return None;
    }
    let slot = team_bits
        .trailing_zeros()
        .checked_sub(TEAM_BIT.trailing_zeros())?;
    let team = u8::try_from(slot).ok()?;
    (team_bit(team).ok()? == team_bits).then_some(team)
}

fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        game_bots::{BOT_ENTITY, BotCatalog, BotWalk},
        game_stats::{PlayerStats, StatsCatalog},
        mover_settings::MoverCatalog,
        script_wire::Value,
        world::{FrameCandidates, MAX_PAYLOAD, frame, select_frame},
    };

    fn runtime() -> std::path::PathBuf {
        std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).join("data")
    }

    #[test]
    #[ignore = "requires the separately prepared 104319 spawn and stat catalogs"]
    fn matches_the_python_practice_range_create_frame_and_budget() {
        let data = runtime();
        let movers = MoverCatalog::load(data.join("game_movers_174.json")).unwrap();
        let bots = BotCatalog::load(data.join("ai_spawners_174.json")).unwrap();
        let stats = StatsCatalog::load(data.join("game_stats_174.json")).unwrap();
        let map = GameMap::practice_range();
        let bots = bots.make(map.map_guid, |body| {
            let mover = movers.for_body(Some(body));
            BotWalk::from_mover(
                mover.run_forward,
                mover.accel_ground,
                mover.decel_ground_base,
            )
        });
        let card = PlayerCard {
            account: [0x1234_5678, 0x0100_0000_0000_0000],
            battle_tag: "rust#2345".into(),
            level: Some(3000),
            portrait_frame: Some(0x0250_0000_0000_0f97),
            ranked: Some((3200, 120, 4)),
            role: Some(1),
            ..PlayerCard::default()
        };
        let player = PlayerAppearance {
            entity: 0xa000_0100,
            slot: 0,
            team: 1,
            card: &card,
        };
        let board = stats.component(&PlayerStats::default(), map.mode_guid, None, None);
        let updates = initial_world(&map, &player, board, &bots).unwrap();
        let expected: Vec<_> = [
            0x8000_0088,
            0x8000_022e,
            0x8000_0234,
            0x8000_0289,
            player.entity,
            GAME_MODE_ENTITY,
        ]
        .into_iter()
        .chain(BOT_ENTITY..BOT_ENTITY + 15)
        .collect();
        assert_eq!(
            updates
                .iter()
                .map(|update| update.entity)
                .collect::<Vec<_>>(),
            expected
        );
        for (bot, update) in bots.iter().zip(&updates[6..]) {
            let Some(Operation::Create(definition)) = &update.operation else {
                panic!("expected bot create");
            };
            let filter = definition
                .components
                .iter()
                .find(|component| component.index == 26)
                .expect("bot component 26");
            assert_eq!(
                filter.fields,
                vec![Some(ComponentValue::Id(
                    HERO_BIT | team_bit(bot.spawn.team).unwrap()
                ))]
            );
        }
        let encoded = frame(1234, 1234, &[], &[], &updates.iter().collect::<Vec<_>>()).unwrap();
        assert_eq!(encoded.len(), 1689);
        let mut remaining = updates.as_slice();
        let mut transmitted = Vec::new();
        while !remaining.is_empty() {
            let selected = select_frame(
                FrameCandidates {
                    tick: 1234,
                    reliable: &[],
                    unreliable: &[],
                    queued: remaining,
                    movements: &[],
                    owner_correction: false,
                    reliable_only: false,
                },
                |_| 1234,
            )
            .unwrap();
            assert!(selected.payload.len() <= MAX_PAYLOAD && !selected.entities.is_empty());
            transmitted.extend(selected.entities.iter().map(|update| update.entity));
            remaining = &remaining[selected.entities.len()..];
        }
        assert_eq!(transmitted, expected);
    }

    #[test]
    #[ignore = "requires the separately prepared 104319 Junkenstein runtime"]
    fn junkenstein_entrance_mounts_mission_notification_receivers() {
        use crate::{
            game_content::{JUNKENSTEIN_MAP, JunkensteinCard, MapCatalog},
            scene_assets::SceneAssets,
        };
        let runtime = runtime().parent().unwrap().to_path_buf();
        let assets = SceneAssets::load(&runtime).unwrap();
        let maps = MapCatalog::load(runtime.join("data/game_maps_174.json")).unwrap();
        for index in [
            0x3c, 0x3d, 0x3e, 0x4a, 0x43, 0x44, 0x45, 0x49, 0x16b, 0x16c, 0x16d, 0x16e, 0x16f,
            0x170,
        ] {
            let card = JunkensteinCard::from_index(index).unwrap();
            let map = maps
                .game_map(
                    JUNKENSTEIN_MAP,
                    card.mode,
                    "Junkenstein's Revenge",
                    false,
                    &[card.players, 0],
                )
                .unwrap();
            let scene = assets.prepare_junkenstein(map, card, 0).unwrap();
            let snapshot = scene.encounter_snapshot().unwrap();
            let instances = junkenstein_presentation_instances(assets.graphs(), snapshot).unwrap();
            let notifications = instances.iter().find(|i| i.layout.graph == 0x1188).unwrap();
            assert_eq!(notifications.parent, Some((2, 68)));
            let graph = assets.graphs().graph(0x1188).unwrap();
            let messages: Vec<_> = notifications
                .states
                .keys()
                .map(|&slot| {
                    let node = graph.node(graph.remote_positions()[slot]).unwrap();
                    crate::script_graph::asset_guid(
                        node.field("m_gameMessage.m_gameMessage").unwrap(),
                    )
                    .unwrap()
                })
                .collect();
            assert!(messages.contains(&0x0240_0000_0000_0694));
            assert!(messages.contains(&0x0240_0000_0000_06a8));
            assert!(instances.iter().any(|i| i.layout.graph == 0x180a));
            assert!(instances.iter().any(|i| i.layout.graph == 0x03f2));
            assert!(
                junkenstein_presentation(assets.graphs(), snapshot)
                    .unwrap()
                    .bit_len()
                    > 112
            );
        }
    }

    #[test]
    #[ignore = "requires the separately prepared 104319 graph bundle"]
    fn junkenstein_mode_entrance_matches_reference_frame() {
        let graphs = GraphStore::load(runtime().join("game_graphs_174.json.gz")).unwrap();
        for mode in [
            crate::game_content::JUNKENSTEIN_REVENGE,
            crate::game_content::JUNKENSTEIN_ENDLESS,
        ] {
            let encounter = graphs.mode_scripts(mode).unwrap().graph.unwrap();
            let frame = mode_presentation(&graphs, &Variables::new(), Some(encounter)).unwrap();
            assert_eq!(frame.bit_len(), 112);
            assert_eq!(
                frame.as_bytes(),
                [8, 91, 6, 16, 140, 12, 0, 24, 0, 0, 0, 0, 0, 0]
            );
        }
    }

    #[test]
    #[ignore = "requires the separately prepared 104319 graph bundle"]
    fn mode_ui_preserves_its_shared_variable_state_with_or_without_countdown() {
        let graphs = GraphStore::load(runtime().join("game_graphs_174.json.gz")).unwrap();
        let cases = [
            (Variables::new(), 38, "085b06000c"),
            (
                Variables::from([(15545, Value::Float(3.0))]),
                74,
                "085b0600cbe5a901c000",
            ),
        ];
        for (vars, length, expected) in cases {
            let frame = mode_ui(&graphs, &vars).unwrap();
            let actual: String = frame
                .as_bytes()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!((frame.bit_len(), actual.as_str()), (length, expected));
        }
    }

    #[test]
    #[ignore = "requires the separately prepared 104319 graph bundle"]
    fn mode_presentation_for_mode_discovers_06df_and_0cb6_dynamically() {
        let graphs = GraphStore::load(runtime().join("game_graphs_174.json.gz")).unwrap();
        // Practice Range (0x18): 0x13C0 instance 1 with 06DF slot 4 active + 0x0CB6 child on st 21
        // must match the live 104319 96-bit reference capture byte-for-byte.
        let practice = mode_presentation_for_mode(
            &graphs,
            0x0230_0000_0000_0018,
            None,
            &Variables::new(),
            None,
        )
        .unwrap();
        let hex: String = practice
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(practice.bit_len(), 96);
        assert_eq!(hex, "08e00910b60c14a002003000");

        // Direct 0CB6 child modes (Elim, CTF, Skirmish, DM, TDM, Freeze, Practice 0x5A)
        for mode in [
            0x0230_0000_0000_0007u64,
            0x0230_0000_0000_0008,
            0x0230_0000_0000_0009,
            0x0230_0000_0000_0010,
            0x0230_0000_0000_001d,
            0x0230_0000_0000_001e,
            0x0230_0000_0000_0046,
            0x0230_0000_0000_005a,
            0x0230_0000_0000_0070,
        ] {
            let instances = mode_instances_for_mode(&graphs, mode, None, None).unwrap();
            assert_eq!(
                instances.len(),
                2,
                "expected mode graph + 0CB6 for {mode:#x}"
            );
            assert_eq!(instances[1].layout.graph, MODE_UI as u16);
            assert!(
                !instances[0].states.is_empty(),
                "expected 06DF active for {mode:#x}"
            );
            assert!(
                instances[1].states.is_empty(),
                "0CB6 remote state must stay off for {mode:#x}"
            );
        }

        // Client-wrapped modes (Control 0x17, Assault 0x14, Escort 0x15, Hybrid 0x16)
        for mode in [
            0x0230_0000_0000_0014u64,
            0x0230_0000_0000_0015,
            0x0230_0000_0000_0016,
            0x0230_0000_0000_0017,
        ] {
            let instances = mode_instances_for_mode(
                &graphs,
                mode,
                Some(crate::pvp_mode::MatchPhase::Active),
                None,
            )
            .unwrap();
            assert_eq!(
                instances.len(),
                1,
                "expected client-wrapped root for {mode:#x}"
            );
            assert!(
                instances[0].states.len() >= 2,
                "expected 06DF + phase message active for {mode:#x}"
            );
        }
    }
}

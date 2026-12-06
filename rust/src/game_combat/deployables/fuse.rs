use crate::script_graph::{GraphStore, ProjectileDefinition, asset_guid};

// Engine notifications consumed by retail projectile scripts. The script
// chooses its timer, eligible shooter, explosion effects and target damage.
pub(super) const LANDED: u64 = 0x0240_0000_0000_05d4;
pub(super) const DAMAGED: u64 = 0x0240_0000_0000_00c8;

pub(super) struct Fuse {
    pub(super) graph: u32,
    pub(super) shot: bool,
    pub(super) landed: bool,
    pub(super) token: Option<crate::game_projectiles::ProjectileToken>,
    pub(super) stopped: bool,
}

impl Fuse {
    pub(super) fn new(graph: u32) -> Self {
        Self { graph, shot: false, landed: false, token: None, stopped: false }
    }
}

pub(super) fn script(graphs: &GraphStore, body: &ProjectileDefinition) -> Option<u32> {
    body.graphs.iter().filter_map(|binding| graphs.graph(binding.graph?)).find_map(|graph| {
        let listens = |topic| graph.nodes.iter().any(|node| {
            node.class == "STUStatescriptEntryGameMessage"
                && node.field("m_gameMessage.m_gameMessage").and_then(asset_guid) == Some(topic)
        });
        let timer = graph.nodes.iter().any(|n| n.class == "STUStatescriptStateChaseVar"
            && n.links("m_onFinishedPlug").filter_map(|(pos, _)| graph.node(pos?))
                .any(|next| next.class == "STUStatescriptStateWait"));
        (timer && listens(LANDED) && listens(DAMAGED)).then_some(graph.index)
    })
}

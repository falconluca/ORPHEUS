//! Build104319 persistent State messages, separate from packet Entry dispatch.
use crate::script_wire::Variables;
use super::world::Site;

/// Server admission budget shared with ordinary authored message parameters.
pub const MAX_PERSISTENT_MESSAGE_PARAMETERS:usize=crate::script_graph::MAX_ROOM_MESSAGE_PARAMETERS;

/// An explicit engine-role policy; no authored client/server flags infer it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PersistentMessagePolicy {
    /// Instance mode=false, State mode=false, authoritative=true: native flag1.
    DedicatedServer,
}
impl PersistentMessagePolicy {
    pub const DEDICATED_SERVER:Self=Self::DedicatedServer;
    pub(crate) const fn channel(self)->u32 {match self {Self::DedicatedServer=>1}}
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PersistentMessageToken {
    pub site:Site,
    pub activation:u16,
    pub generation:u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PersistentMessagePriority {
    pub value:f32,
    pub prefer_later:bool,
}
impl Default for PersistentMessagePriority {
    fn default()->Self {Self{value:0.0,prefer_later:false}}
}

/// A sender registration in one raw native channel. The room authenticates its
/// source and recipient generations before admitting this deferred intent.
#[derive(Clone, Debug, PartialEq)]
pub struct PersistentMessageSender {
    pub token:PersistentMessageToken,
    pub topic:u32,
    pub flags:u32,
    pub targets:Vec<(u32,u64)>,
    pub priority:f32,
    pub prefer_later:bool,
    pub frame:i32,
    /// -1 is unassigned. The authoritative room manager assigns and retains it.
    pub sequence:i32,
    /// Native Instance::source_entity (builtin001B), separate from component owner.
    pub source:u32,
    /// None means the native source-to-subject service is unavailable.
    pub subject:Option<u32>,
    pub parameters:Variables,
}
impl PersistentMessageSender {
    fn order(&self)->u64 {
        ((u64::from(self.frame as u32))<<32)|((self.sequence as i64) as u64)
    }
    /// D9AD40/D9AE6B: native float priority, flag and unsigned order.
    pub(crate) fn better_than(&self,current:&Self)->bool {
        if current.priority>self.priority {return false;}
        let equal=self.priority==current.priority||self.priority.is_nan()||current.priority.is_nan();
        if !equal {return true;}
        if !self.prefer_later&&current.prefer_later {return false;}
        if self.prefer_later==current.prefer_later {
            return (self.order()<current.order())!=current.prefer_later;
        }
        true
    }
}

pub(super) fn select(candidates:&[PersistentMessageSender])->Option<&PersistentMessageSender> {
    let mut current:Option<&PersistentMessageSender>=None;
    for candidate in candidates {
        if current.is_none_or(|selected|candidate.better_than(selected)) {current=Some(candidate);}
    }
    current
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistent_selection_matches_pinned_native_python_priority_vectors() {
        let contract:serde_json::Value=serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"),
            "/../../../fixtures/behavior/script-persistent-message-v1.json"))).unwrap();
        for case in contract["priority_cases"].as_array().unwrap() {
            let senders:Vec<_>=case["senders"].as_array().unwrap().iter().enumerate().map(|(index,row)|
                PersistentMessageSender{token:PersistentMessageToken{site:Site{entity:4001,instance:1,graph:7201,node:Some(index as u16)},
                    activation:1,generation:1},topic:0x7e01,flags:1,targets:vec![(4002,2)],
                    priority:if row["priority"]=="nan"{f32::NAN}else{row["priority"].as_f64().unwrap() as f32},
                    prefer_later:row["prefer_later"].as_bool().unwrap(),frame:row["frame"].as_i64().unwrap() as i32,
                    sequence:row["sequence"].as_i64().unwrap() as i32,source:4001,subject:None,parameters:Variables::new()}).collect();
            let selected=select(&senders).unwrap().token.site.node.unwrap() as usize;
            assert_eq!(case["senders"][selected]["name"],case["selected"],"native priority vector {}",case["name"]);
        }
    }
}

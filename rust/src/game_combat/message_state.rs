//! Authoritative room storage for persistent State messages. A spatial sample
//! receives cloned records; speculative VM requests never mutate this registry.
use std::collections::BTreeMap;
use crate::script_init::{PersistentMessageSender,PersistentMessageToken};

const MAX_SENDERS:usize=1024;
const MAX_TARGETS:usize=4096;

#[derive(Default)]
pub(crate) struct PersistentMessageRegistry {
    senders:BTreeMap<PersistentMessageToken,PersistentMessageSender>,
    frame:Option<i32>,
    next_sequence:i32,
}
impl PersistentMessageRegistry {
    pub(crate) fn publish(&mut self,mut sender:PersistentMessageSender,
        mut identity:impl FnMut(u32)->Option<u64>)->bool {
        if !crate::script_expr::valid_entity(sender.token.site.entity)
            ||identity(sender.token.site.entity)!=Some(sender.token.generation)
            ||sender.token.site.node.is_none()||sender.topic==0
            ||!matches!(sender.flags,1|2|4|8|16|32)
            ||sender.targets.len()>MAX_TARGETS
            ||sender.parameters.len()>crate::script_init::MAX_PERSISTENT_MESSAGE_PARAMETERS {
            return false;
        }
        sender.targets.retain(|&(entity,generation)|entity==0||identity(entity)==Some(generation));
        if let Some(previous)=self.senders.get(&sender.token) {
            sender.frame=previous.frame;sender.sequence=previous.sequence;
        } else if self.senders.len()>=MAX_SENDERS {return false;}
        // D9A770 runs for every native key registration. Empty recipient sets
        // retain an unassigned sequence until the first key actually exists.
        for _ in &sender.targets {
            if self.frame!=Some(sender.frame) {self.frame=Some(sender.frame);self.next_sequence=0;}
            if sender.sequence==-1 {sender.sequence=self.next_sequence;}
            self.next_sequence=sender.sequence.max(self.next_sequence).wrapping_add(1);
        }
        sender.targets.sort_unstable();sender.targets.dedup();
        self.senders.insert(sender.token,sender);true
    }
    pub(crate) fn clear(&mut self,token:PersistentMessageToken) {
        self.senders.remove(&token);
    }
    pub(crate) fn retain_live(&mut self,mut identity:impl FnMut(u32)->Option<u64>) {
        self.senders.retain(|token,sender| {
            if identity(token.site.entity)!=Some(token.generation) {return false;}
            sender.targets.retain(|&(entity,generation)|entity==0||identity(entity)==Some(generation));
            true
        });
    }
    pub(crate) fn snapshot(&self)->Vec<PersistentMessageSender> {
        self.senders.values().cloned().collect()
    }
}

impl super::RoomSpatialFrame {
    pub(crate) fn message_state_candidates(&self,site:crate::script_init::Site,topic:u32,flags:u32)
        ->Vec<PersistentMessageSender> {
        if self.is_retired(site.entity) {return Vec::new();}
        let Some(target_generation)=self.body_generation(site.entity) else {return Vec::new();};
        self.persistent_messages.iter().filter(|sender|sender.topic==topic&&sender.flags==flags
            &&!self.is_retired(sender.token.site.entity)&&self.body_generation(sender.token.site.entity)==Some(sender.token.generation)
            &&sender.targets.iter().any(|&(entity,generation)|entity==0
                ||entity==site.entity&&generation==target_generation))
            .cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script_init::{Site,PersistentMessageToken};
    fn sender(raw:u16,targets:Vec<(u32,u64)>)->PersistentMessageSender {
        PersistentMessageSender{token:PersistentMessageToken{site:Site{entity:4001,instance:1,graph:7201,node:Some(raw)},
            activation:1,generation:1},topic:0x7e01,flags:1,targets,priority:0.,prefer_later:false,frame:10,sequence:-1,
            source:5001,subject:None,parameters:Default::default()}
    }
    #[test]
    fn persistent_registry_preserves_native_sequence_refresh_and_rejects_replaced_owners() {
        let fixture:serde_json::Value=serde_json::from_str(include_str!(
            "../../../fixtures/behavior/script-persistent-message-v1.json")).unwrap();
        let sequence=|step:usize|fixture["registry_sequence_cases"][step]["expected_sequence"].as_i64().unwrap() as i32;
        let identity=|entity|match entity{4001=>Some(1),4002=>Some(2),4003=>Some(3),_=>None};
        let mut registry=PersistentMessageRegistry::default();
        let a=sender(1,Vec::new());let b=sender(2,vec![(4002,2)]);let c=sender(3,vec![(4002,2)]);
        assert!(registry.publish(a.clone(),identity));assert_eq!(registry.senders[&a.token].sequence,sequence(0));
        assert!(registry.publish(b.clone(),identity));assert_eq!(registry.senders[&b.token].sequence,sequence(1));
        let mut targeted=a.clone();targeted.targets=vec![(4002,2)];
        assert!(registry.publish(targeted,identity));assert_eq!(registry.senders[&a.token].sequence,sequence(2));
        let mut refreshed=b.clone();refreshed.targets=vec![(4002,2),(4003,3)];refreshed.frame=99;
        assert!(registry.publish(refreshed,identity));assert_eq!(registry.senders[&b.token].sequence,sequence(3));
        assert_eq!(registry.senders[&b.token].frame,10,"refresh must retain the State's first native frame");
        assert!(registry.publish(c.clone(),identity));assert_eq!(registry.senders[&c.token].sequence,sequence(4));
        let replaced=|entity|match entity{4001=>Some(9),4002=>Some(2),4003=>Some(3),_=>None};
        assert!(!registry.publish(b.clone(),replaced));registry.retain_live(replaced);assert!(registry.snapshot().is_empty());
        let mut replacement=b.clone();replacement.token.generation=9;
        assert!(registry.publish(replacement.clone(),replaced));registry.clear(b.token);
        assert_eq!(registry.snapshot().len(),1,"an old activation clear cannot remove a new generation");
        assert_eq!(registry.snapshot()[0].token,replacement.token);
        registry.clear(replacement.token);assert!(registry.snapshot().is_empty());
    }
}

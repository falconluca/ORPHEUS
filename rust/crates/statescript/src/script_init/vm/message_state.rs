//! Native D4C3E0 sender refresh and D51420 single-source receiver lifetime.
use crate::{script_expr,script_graph::{Node,asset_guid},script_wire::{Value,Variables}};
use super::super::{machine::{StateKey,VarKey},types::{InitFault,Issue,StateKind},shapes::{array_field,field,source_key},
    message_state::{PersistentMessagePolicy,PersistentMessagePriority,PersistentMessageSender,PersistentMessageToken,select},
    world::World};
use super::Vm;

const MAX_TARGETS:usize=4096;

fn native_byte(value:&serde_json::Value,default:bool)->Option<bool> {
    if value.is_null(){Some(default)}else{value.as_bool().or_else(||value.as_u64().filter(|v|*v<=255).map(|v|v!=0))}
}
fn parameter_key(row:&serde_json::Value)->Option<u32> {
    let key=field(row,"m_B5051BCE");
    if key.is_null(){return Some(0);}
    let key=asset_guid(key)?;
    if key==0{return Some(0);}
    // Variables use u32 IDs. Refuse full GUIDs from another namespace rather
    // than aliasing them onto a named0A4 parameter's low16 bits.
    (key&!0xffff==0x0a40_0000_0000_0000).then_some((key&0xffff) as u32)
}

// Native target-expression capability. The actor registry authenticates ECS
// generations; the scene's GameMode namespace currently keeps its legacy host.
pub(super) fn sender_shape(node:&Node)->bool {
    let target=field(&node.fields,"m_target");
    !(script_expr::native_shape(target,"STU_9B213168",Some("m_targets"))
        &&script_expr::native_shape(field(target,"m_targets"),"STU_A3DEF368",None))
}

pub(super) fn receiver_shape(node:&Node)->bool {
    let mode=field(&node.fields,"m_39B47960");
    if (!mode.is_null()&&mode.as_u64()!=Some(0))||!field(&node.fields,"m_filter").is_null()
        ||!field(&node.fields,"m_44D0D060").is_null() {return false;}
    let rows=field(&node.fields,"m_params");
    if !rows.is_null()&&rows.as_array().is_none() {return false;}
    array_field(&node.fields,"m_params").iter().all(|row|row.is_null()
        ||row.is_object()&&parameter_key(row).is_some()
            &&script_expr::lvalue(field(row,"m_out_Var")).is_ok())
}

fn entity(value:&Value)->u32 {
    match value {Value::Entity(entity)=>*entity,Value::Array(items)=>items.first().map(entity).unwrap_or(0),_=>0}
}

impl<W:World> Vm<'_,'_,'_,W> {
    pub(in crate::script_init) fn begin_persistent_sender(&mut self,key:StateKey,node:&Node)->Result<(),InitFault> {
        if let Some(state)=self.state_mut(key) {
            state.message_registration=None;state.message_frame=None;state.message_source=None;
        }
        self.refresh_persistent_sender(key,node)?;
        self.register_tick(key,self.machine.now_ms);Ok(())
    }

    pub(in crate::script_init) fn clear_persistent_sender(&mut self,key:StateKey,node:&Node) {
        let token=self.state_mut(key).and_then(|state|state.message_registration.take());
        if let Some(token)=token {
            // A retired generation may reject this intent; authoritative pruning
            // still removes it without executing a callback on a replaced actor.
            self.world.clear_persistent_message(self.site(key.instance,node),token);
        }
    }

    fn persistent_topic(&mut self,key:StateKey,node:&Node)->Option<u32> {
        match self.evaluate(key.instance,node,field(&node.fields,"m_gameMessage"),Some(key))? {
            Value::Asset(asset)=>Some(asset as u32),Value::Null=>Some(0),_=>{
                self.report(self.site(key.instance,node),Issue::UnsupportedField("persistent message topic"));None
            }
        }
    }

    pub(in crate::script_init) fn refresh_persistent_sender(&mut self,key:StateKey,node:&Node)->Result<(),InitFault> {
        let site=self.site(key.instance,node);
        let Some(PersistentMessagePolicy::DedicatedServer)=self.world.persistent_message_policy(site) else {
            self.report(site,Issue::UnsupportedField("persistent message engine policy"));return Ok(());
        };
        let Some(topic)=self.persistent_topic(key,node) else {
            self.clear_persistent_sender(key,node);return Ok(());
        };
        if topic==0 {self.clear_persistent_sender(key,node);return Ok(());}
        let priority_cfg=field(&node.fields,"m_priority");
        let priority=if priority_cfg.is_null() {PersistentMessagePriority::default()} else {
            let resource=asset_guid(field(priority_cfg,"m_priority")).or_else(||asset_guid(priority_cfg));
            let resource=if let Some(resource)=resource {resource} else {
                match self.evaluate(key.instance,node,priority_cfg,Some(key)) {
                    Some(Value::Asset(resource))=>resource,Some(Value::Null)=>0,_=>{
                        self.report(site,Issue::UnsupportedField("persistent message priority operand"));
                        self.clear_persistent_sender(key,node);return Ok(());
                    }
                }
            };
            if resource==0 {PersistentMessagePriority::default()} else {
                let Some(priority)=self.world.persistent_message_priority(site,resource) else {
                    self.report(site,Issue::UnsupportedField("persistent message priority resource"));
                    self.clear_persistent_sender(key,node);return Ok(());
                };priority
            }
        };
        // Begin/on_enter resolves the first valid topic's native frame even
        // when the authoritative room sample has not admitted the owner yet.
        let current_frame=self.machine.frame as i32;
        let frame={let state=self.state_mut(key).expect("active sender");*state.message_frame.get_or_insert(current_frame)};
        let Some(generation)=self.world.persistent_message_identity(site.entity) else {
            return Ok(());
        };
        let target=field(&node.fields,"m_target");
        let mut targets=Vec::new();
        match target.get("$").and_then(serde_json::Value::as_str) {
            Some("STU_9B213168") if script_expr::native_shape(target,"STU_9B213168",Some("m_targets"))=>{
                let Some(values)=self.evaluate(key.instance,node,field(target,"m_targets"),Some(key)) else {
                    self.clear_persistent_sender(key,node);return Ok(());
                };
                let values=match values {Value::Array(items)=>items,Value::Null=>Vec::new(),value=>vec![value]};
                if values.len()>MAX_TARGETS {
                    self.report(site,Issue::UnsupportedField("persistent message target bound"));
                    self.clear_persistent_sender(key,node);return Ok(());
                }
                for value in values {
                    self.spend("persistent message target")?;
                    let target=entity(&value);
                    if script_expr::valid_entity(target) {
                        if let Some(identity)=self.world.persistent_message_identity(target) {targets.push((target,identity));}
                    }
                }
            }
            Some("STU_1D719351")=>{
                // Dedicated server mode=false only registers the primary path.
                // The other bytes refer to mode-specific notification channels.
                let enabled=native_byte(field(target,"m_6A8DB059"),true);
                let Some(enabled)=enabled else {
                    self.report(site,Issue::UnsupportedField("persistent message target policy"));
                    self.clear_persistent_sender(key,node);return Ok(());
                };
                if enabled {targets.push((0,0));}
            }
            Some("STU_F121C8C5")=>(),
            _=>{
                self.report(site,Issue::UnsupportedField("persistent message target policy"));
                self.clear_persistent_sender(key,node);return Ok(());
            }
        }
        let raw_params=field(&node.fields,"m_params");
        if !raw_params.is_null()&&raw_params.as_array().is_none()
            ||raw_params.as_array().is_some_and(|rows|rows.len()>crate::script_graph::MAX_ROOM_MESSAGE_PARAMETERS) {
            self.report(site,Issue::UnsupportedField("persistent message parameter rows"));
            self.clear_persistent_sender(key,node);return Ok(());
        }
        let mut parameters=Variables::new();
        for row in array_field(&node.fields,"m_params") {
            self.spend("persistent message parameter")?;
            if row.is_null() {continue;}
            if !row.is_object() {
                self.report(site,Issue::UnsupportedField("persistent message parameter row"));
                self.clear_persistent_sender(key,node);return Ok(());
            }
            let Some(parameter)=parameter_key(row) else {
                self.report(site,Issue::UnsupportedField("persistent message parameter key"));
                self.clear_persistent_sender(key,node);return Ok(());
            };
            if parameter==0||parameters.contains_key(&parameter) {continue;}
            let cfg=field(row,"m_value");
            let value=if cfg.is_null(){Value::Integer(0)}else{
                let Some(value)=self.evaluate(key.instance,node,cfg,Some(key)) else {
                    self.clear_persistent_sender(key,node);return Ok(());
                };value
            };
            parameters.insert(parameter,value);
        }
        let token=PersistentMessageToken{site,activation:self.state(key).expect("active sender").activation,generation};
        if self.state(key).and_then(|s|s.message_registration).is_some_and(|old|old!=token) {
            self.clear_persistent_sender(key,node);
        }
        let cached=self.state(key).and_then(|s|s.message_source).filter(|source|script_expr::valid_entity(*source));
        let source=cached.unwrap_or_else(||entity(&self.machine.value(VarKey::Instance(key.instance,27),None)));
        if script_expr::valid_entity(source) {self.state_mut(key).expect("active sender").message_source=Some(source);}
        let subject=self.world.persistent_message_subject(site,source);
        let sender=PersistentMessageSender{token,topic,flags:PersistentMessagePolicy::DedicatedServer.channel(),targets,
            priority:priority.value,prefer_later:priority.prefer_later,frame,sequence:-1,source,subject,parameters};
        if self.world.publish_persistent_message(site,sender) {
            self.state_mut(key).expect("active sender").message_registration=Some(token);
        } else {self.report(site,Issue::UnsupportedField("persistent message publication"));}
        Ok(())
    }

    pub(in crate::script_init) fn refresh_persistent_receiver(&mut self,key:StateKey,node:&Node,begin:bool,depth:usize)->Result<(),InitFault> {
        let site=self.site(key.instance,node);
        let Some(policy)=self.world.persistent_message_policy(site) else {
            self.report(site,Issue::UnsupportedField("persistent message receiver policy"));return Ok(());
        };
        let mode=field(&node.fields,"m_39B47960");
        if !mode.is_null()&&mode.as_u64()!=Some(0) {
            self.report(site,Issue::UnsupportedField("persistent message receiver aggregate mode"));return Ok(());
        }
        if !field(&node.fields,"m_filter").is_null() {
            self.report(site,Issue::UnsupportedField("persistent message receiver compiled filter"));return Ok(());
        }
        let Some(restart)=native_byte(field(&node.fields,"m_586B4905"),false) else {
            self.report(site,Issue::UnsupportedField("persistent message source-change policy"));return Ok(());
        };
        let Some(topic)=self.persistent_topic(key,node) else {return Ok(());};
        let mut candidates=if topic==0 {Vec::new()}else{
            let Some(candidates)=self.world.persistent_message_candidates(site,topic,policy.channel()) else {
                self.report(site,Issue::UnsupportedField("persistent message receiver selection"));return Ok(());
            };candidates
        };
        if candidates.len()>1024 {
            self.report(site,Issue::UnsupportedField("persistent message candidate bound"));return Ok(());
        }
        let own_identity=self.world.persistent_message_identity(site.entity);
        candidates.retain(|sender|sender.topic==topic&&sender.flags==policy.channel()
            &&self.world.persistent_message_identity(sender.token.site.entity)==Some(sender.token.generation)
            &&sender.targets.iter().any(|&(target,generation)|target==0
                ||target==site.entity&&Some(generation)==own_identity));
        for _ in &candidates {self.spend("persistent message selection")?;}
        let selected=select(&candidates);
        let sender=selected.map_or(0,|sender|sender.token.site.entity);
        let previous=match self.state(key).expect("active receiver").kind {
            StateKind::PersistentReceive{sender}=>sender,_=>return Ok(())
        };
        let rows=field(&node.fields,"m_params");
        if !rows.is_null()&&rows.as_array().is_none()
            ||rows.as_array().is_some_and(|rows|rows.len()>crate::script_graph::MAX_ROOM_MESSAGE_PARAMETERS) {
            self.report(site,Issue::UnsupportedField("persistent message receiver parameter rows"));return Ok(());
        }
        let mut writes=Vec::new();
        for row in array_field(&node.fields,"m_params") {
            self.spend("persistent message receiver parameter")?;
            if row.is_null() {continue;}
            if !row.is_object() {self.report(site,Issue::UnsupportedField("persistent message receiver parameter row"));return Ok(());}
            let Some(parameter)=parameter_key(row) else {
                self.report(site,Issue::UnsupportedField("persistent message receiver parameter key"));return Ok(());
            };
            if let Some(value)=selected.and_then(|sender|sender.parameters.get(&parameter)).filter(|_|parameter!=0) {
                writes.push((field(row,"m_out_Var"),value.clone()));
            }
        }
        if sender!=previous {writes.push((field(&node.fields,"m_B60ABDA4"),Value::Entity(sender)));}
        writes.push((field(&node.fields,"m_FF703F20"),Value::Entity(selected.map_or(0,|sender|sender.source))));
        if !field(&node.fields,"m_44D0D060").is_null() {
            let subject=if let Some(selected)=selected {
                let Some(subject)=selected.subject else {
                    self.report(site,Issue::UnsupportedField("persistent message source subject"));return Ok(());
                };subject
            }else{0};
            writes.push((field(&node.fields,"m_44D0D060"),Value::Entity(subject)));
        }
        writes.push((field(&node.fields,"m_82B03EC1"),Value::Integer(candidates.len() as i64)));
        let mut resolved=Vec::new();
        for (cfg,value) in writes {
            if cfg.is_null() {continue;}
            match script_expr::lvalue(cfg) {
                Ok(Some(target)) if target.id!=0=>resolved.push((source_key(key.instance,target),value)),
                Ok(_)=>(),Err(error)=>{self.report(site,Issue::Expression(error));return Ok(());}
            }
        }
        for (target,value) in resolved {self.write(target,value)?;}
        self.state_mut(key).expect("active receiver").kind=StateKind::PersistentReceive{sender};
        if begin {
            self.follow(key.instance,node,if sender==0{"m_33DA5163"}else{"m_452862E6"},Some(key),depth)?;
        } else if previous!=sender {
            match (script_expr::valid_entity(previous),script_expr::valid_entity(sender)) {
                (false,true)=>{
                    self.exit_subgraph(key.instance,node,"m_33DA5163",depth+1)?;
                    self.follow(key.instance,node,"m_452862E6",Some(key),depth)?;
                }
                (true,false)=>{
                    self.exit_subgraph(key.instance,node,"m_452862E6",depth+1)?;
                    self.follow(key.instance,node,"m_33DA5163",Some(key),depth)?;
                }
                (true,true)=>{
                    if restart {
                        self.exit_subgraph(key.instance,node,"m_452862E6",depth+1)?;
                        self.follow(key.instance,node,"m_452862E6",Some(key),depth)?;
                    }
                }
                _=>()
            }
        }
        Ok(())
    }
}

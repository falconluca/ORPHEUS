use super::*;
use super::super::indicators::native_wire;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct TireObservations {
    definitions: BTreeMap<u32,u32>,
    original: Option<u32>,
    original_present: bool,
    original_origin: Option<[f64;3]>,
    original_displacement: f64,
    original_destroyed: bool,
    possessions: Vec<(u32,u32)>,
    poses: Vec<Json>,
    primary_ammo: Option<i64>,
    primary_ammo_spent: i64,
    primary_creates: Vec<(u32,u32)>,
    owner_frames: Vec<(u32,u32,u8,u32)>,
    presentation: Vec<Json>,
    acknowledged: Vec<Json>,
    voices: Vec<Json>,
    owner_links:Vec<(u32,u32,u32)>,
    target: u32,
    target_health_before: Option<f64>,
    target_death_frame: Option<u32>,
    target_death_instances: BTreeMap<u16,(u32,u16)>,
    eliminations: Vec<Json>,
    deaths: Vec<Json>,
    target_wire: Vec<Json>,
    target_death_vm: Vec<Json>,
    target_death_ack: Vec<Json>,
    controlled_receipts: Vec<Json>,
    camera_samples: Vec<Json>,
    retirements: Vec<(u32,u32)>,
}

impl TireObservations {
    pub(super) fn with_target(target:u32)->Self {Self {target,..Self::default()}}

    pub(super) fn read(&mut self, elapsed:u32, schemas:&Schemas, packet:&Packet) {
        use crate::jam_codec::Value as V;
        for message in messages(schemas,packet) {
            if !matches!(message.message.id,25004|25005|27500) {continue;}
            let field = |key| message.message.fields.get(&key).and_then(|value|
                if let V::Unsigned(value)=value {Some(*value)} else {None});
            let handle=|key|message.message.fields.get(&key).and_then(|value|
                if let V::Struct(fields)=value {fields.get(&0)} else {None}).and_then(|value|
                    if let V::Unsigned(value)=value {Some(*value)} else {None});
            match message.message.id {
                25005=>self.eliminations.push(json!({"frame":elapsed,"sequence":message.sequence,
                    "killer":handle(0x80),"victim":handle(0x84),"loadout":field(0x78),
                    "fire":field(0x88),"assist":message.message.fields.get(&0x89).and_then(|v|
                        if let V::Bool(v)=v {Some(*v)} else {None})})),
                25004=>self.deaths.push(json!({"frame":elapsed,"sequence":message.sequence,
                    "source":handle(0x7c),"flags":field(0x78)})),
                _=>self.voices.push(json!({"frame":elapsed,"speaker":handle(0x78),"subject":handle(0x7c),
                    "stimulus":field(0x88),"line":field(0x90)})),
            }
        }
        for record in world_records(schemas,packet) {
            if record.entity==self.target && (record.script.is_some()||record.total_health.is_some()) {
                self.target_wire.push(json!({"frame":elapsed,"packet_frame":record.packet_frame,
                    "entity":record.entity,"health":record.total_health,
                    "script_first":record.script.as_ref().map(|s|s.first),
                    "script_span":record.script.as_ref().map(|s|s.span)}));
            }
            if let Some(definition)=record.definition {
                self.definitions.insert(record.entity,definition);
                if elapsed>=380&&definition==0x385 {self.primary_creates.push((elapsed,record.entity));}
            }
            if record.entity==player_entity(0) {
                if let Some(body)=record.possessed_body {self.possessions.push((elapsed,body));}
            }
            if self.definitions.get(&record.entity)==Some(&0x39c) {
                if let Some(owner)=record.pet_owner {self.owner_links.push((elapsed,record.entity,owner));}
                if record.operation==Some(3) {self.retirements.push((elapsed,record.entity));}
                // The scene observer stream and the controlled owner stream have
                // separate cursors. Only the latter starts after possession.
                if self.possessions.last().is_some_and(|(_,body)|*body==record.entity) {
                    if let Some(chunk)=&record.script {
                        let mut receipt=native_wire::receipt(record.entity,chunk);
                        receipt["frame"]=json!(elapsed);
                        self.controlled_receipts.push(receipt);
                    }
                }
                if let Some(script)=record.script.as_ref().filter(|script|script.first>0) {
                    let mut bits=script.bits();
                    if let Ok(kind)=bits.bits(3) {
                        if matches!(kind,2|6) {
                            if let Ok(command_frame)=bits.w_var() {
                                self.owner_frames.push((elapsed,record.packet_frame,kind as u8,command_frame));
                            }
                        }
                    }
                }
            }
            if record.operation==Some(3)&&Some(record.entity)==self.original&&elapsed<260 {
                self.original_destroyed=true;
            }
        }
    }

    pub(super) fn capture(&mut self, elapsed:u32, room:&crate::game_combat::RoomSimulation) {
        if elapsed<84 {return;}
        let target_health=room.body_healths().unwrap().get(&self.target).copied();
        if elapsed==84 {self.target_health_before=target_health;}
        if (260..380).contains(&elapsed)&&room.is_bot_dead(self.target) {
            self.target_death_frame.get_or_insert(elapsed);
        }
        if let Some(projection)=room.enemy_projections().unwrap().find(|p|p.snapshot.entity==self.target) {
            for (&instance_id,instance) in &projection.snapshot.instances {
                let raw=match instance.graph {0x0c18=>8,0x01cf=>108,_=>continue};
                self.target_death_instances.insert(instance_id,(instance.graph,raw));
                let pulse=instance.states.get(&raw).and_then(|state|match state.kind {
                    crate::script_init::StateKind::ClientPulse {count,..}=>Some(count),_=>None});
                if elapsed%6==0 && pulse.is_some_and(|count|count>0) {
                    self.target_death_vm.push(json!({"frame":elapsed,"entity":self.target,
                        "instance":instance_id,"graph":instance.graph,"raw":raw,"pulse_count":pulse,
                        "killer":match instance.variables.get(&392) {
                            Some(crate::script_wire::Value::Entity(v))=>Some(*v),_=>None},
                        "loadout":match instance.variables.get(&9300) {
                            Some(crate::script_wire::Value::Asset(v))=>Some(*v),_=>None}}));
                }
            }
        }
        let Some(actor)=room.player_body_by_owner(player_entity(0)) else {
            self.original_present=false;
            return;
        };
        if elapsed==84 {
            self.original=Some(actor.id.entity);
            self.original_origin=Some(actor.mover.pose().position);
            self.original_present=true;
        }
        if elapsed<260 {
            self.original_present&=Some(actor.id.entity)==self.original;
            if let Some(origin)=self.original_origin {
                let position=actor.mover.pose().position;
                self.original_displacement=self.original_displacement.max(
                    (position[0]-origin[0]).hypot(position[1]-origin[1]).hypot(position[2]-origin[2]));
            }
        }
        if elapsed>=379 {
            let ammo=actor.runtime.as_ref().and_then(|runtime|runtime.snapshot())
                .and_then(|snapshot|snapshot.instances.values().find(|instance|instance.graph==0x22b))
                .and_then(|instance|instance.variables.get(&53))
                .and_then(|value|match value {crate::script_wire::Value::Integer(n)=>Some(*n),_=>None});
            if let (Some(before),Some(after))=(self.primary_ammo,ammo) {
                if elapsed>=380&&before>after {self.primary_ammo_spent+=before-after;}
            }
            self.primary_ammo=ammo;
        }
        if elapsed%6==0 {
            let original = actor.id.entity;
            if let Some(snapshot) = actor.runtime.as_ref().and_then(|runtime|runtime.snapshot()) {
                self.capture_snapshot(elapsed, "original", original, snapshot, None);
            }
            for (projection, _) in room.summoned_character_projections() {
                let wire=projection.snapshot.entity;
                if !room.initial_creates().unwrap().iter().any(|update|
                    update.entity==wire && matches!(update.operation.as_ref(),
                        Some(crate::world::Operation::Create(create)) if create.definition==0x0400_0000_0000_039c)) {
                    continue;
                }
                let projected = [crate::script_snapshot_wire::View::Owner,crate::script_snapshot_wire::View::Observer]
                    .map(|view| projection.encoder.project(projection.snapshot,view).map(|s| {
                        let graphs:Vec<_>=projection.snapshot.instances.values().map(|instance| {
                            let active:Vec<_>=instance.states.keys().copied()
                                .filter(|raw|s.graph_has_active_state(instance.graph,*raw)).collect();
                            let actions:Vec<_>=s.scene_action_positions(instance.graph).collect();
                            json!({"graph":instance.graph,"active":active,"actions":actions})
                        }).collect();
                        json!({"view":format!("{view:?}"),"graphs":graphs})
                    }).unwrap_or_else(|error|json!({"view":format!("{view:?}"),"error":format!("{error:?}")})));
                self.capture_snapshot(elapsed,"tire",wire,projection.snapshot,Some(json!(projected)));
            }
            for update in room.initial_creates().unwrap() {
                if let Some(crate::world::Operation::Create(create))=update.operation {
                    if create.definition==0x0400_0000_0000_039c {
                        self.poses.push(json!({"frame":elapsed,"entity":update.entity,
                            "position":create.position,"template":create.definition,"flags":create.flags,
                            "components":create.components.iter().map(|component|
                                json!({"index":component.index,"fields":format!("{:?}",component.fields)})).collect::<Vec<_>>()}));
                    }
                }
            }
        }
    }

    fn capture_snapshot(&mut self,frame:u32,role:&str,entity:u32,
        snapshot:&crate::script_init::Snapshot,projected:Option<Json>) {
        self.presentation.push(json!({"frame":frame,"role":role,"entity":entity,
            "strict":snapshot.strict,"diagnostics":format!("{:?}",snapshot.diagnostics),
            "bindings":format!("{:?}",snapshot.resolved_bindings),
            "actions":snapshot.frame_actions.iter().map(|action|json!({
                "serial":action.callout.serial,"instance":action.callout.instance,
                "graph":snapshot.instances.get(&action.callout.instance).map(|i|i.graph),
                "node":action.callout.position,"values":format!("{:?}",action.values)
            })).collect::<Vec<_>>(),
            "instances":snapshot.instances.iter().map(|(id,instance)|json!({
                "id":id,"graph":instance.graph,"parent":format!("{:?}",instance.parent),
                "variables":format!("{:?}",instance.variables),
                "active":instance.states.iter().filter(|(_,state)|state.active)
                    .map(|(raw,state)|json!({"raw":raw,"kind":format!("{:?}",state.kind)})).collect::<Vec<_>>()
            })).collect::<Vec<_>>(),"projected":projected}));
    }

    pub(super) fn read_acknowledged(&mut self,frame:u32,world:&crate::game_replication::WorldDelivery) {
        if let Some(tire)=self.definitions.iter().find_map(|(wire,definition)|(*definition==0x39c).then_some(*wire)) {
            if self.possessions.last().is_some_and(|(_,body)|*body==tire) {
                if let Some((last,snapshot))=world.acknowledged_controlled_script_chunk(tire) {
                    let mut sample=native_wire::sample(frame,last,snapshot,&[0x233]);
                    let cameras:Vec<_>=snapshot.instances.iter().filter(|(_,instance)|instance.graph==0x233)
                        .map(|(&id,instance)|json!({"instance":id,"graph":0x233,"raw":1,
                            "active":instance.states.get(&1).is_some_and(|state|state.active)})).collect();
                    let variables=sample["variables"].as_array_mut().unwrap();
                    for camera in &cameras {
                        let id=camera["instance"].as_u64().unwrap();
                        // Authored sync7E0 is instance-scoped; sync1DE is
                        // entity-scoped. Missing scalar/binding means Null.
                        for (scope,variable) in [(id,0x7e0u32),(0,0x1de)] {
                            if !variables.iter().any(|row|row["instance"]==scope&&row["variable"]==variable) {
                                variables.push(json!({"instance":scope,"variable":variable,
                                    "value":{"type":"null"},"bindings":[]}));
                            }
                        }
                    }
                    sample["cameras"]=json!(cameras);
                    self.camera_samples.push(sample);
                }
            }
        }
        if frame%6!=0 {return;}
        if let Some(snapshot)=world.acknowledged_scene_script(self.target) {
            for (&instance,(graph,raw)) in &self.target_death_instances {
                let Some(vars)=snapshot.instance_variables(instance) else {continue;};
                if vars.contains_key(&392)||vars.contains_key(&9300) {
                    self.target_death_ack.push(json!({"frame":frame,"entity":self.target,
                        "instance":instance,"graph":graph,"raw":raw,
                        "pulse_present":snapshot.instance_states(instance).is_some_and(|s|s.contains(raw)),
                        "killer":match vars.get(&392) {
                            Some(crate::script_wire::Value::Entity(v))=>Some(*v),_=>None},
                        "loadout":match vars.get(&9300) {
                            Some(crate::script_wire::Value::Asset(v))=>Some(*v),_=>None}}));
                }
            }
        }
        let tire = self.definitions.iter().find_map(|(wire,definition)|(*definition==0x39c).then_some(*wire));
        for (role,snapshot) in [("original",world.acknowledged_owner_script()),
            ("tire",tire.and_then(|wire|world.acknowledged_controlled_script(wire)))] {
            if let Some(snapshot)=snapshot {
                self.acknowledged.push(json!({"frame":frame,"role":role,
                    "body_graph":snapshot.has_graph(0x234),
                    "body_actions":snapshot.scene_action_positions(0x234).collect::<Vec<_>>(),
                    "source_actions":snapshot.scene_action_positions(0x233).collect::<Vec<_>>(),
                    "caster_effect":snapshot.graph_has_active_state(0x233,9),
                    "animations":([2,4,12,15].into_iter().filter(|raw|
                        snapshot.graph_has_active_state(0x234,*raw)).collect::<Vec<_>>())}));
            }
        }
    }

    pub(super) fn result(&self)->Json {
        json!({"original":self.original,"original_present":self.original_present,
            "original_destroyed":self.original_destroyed,"original_displacement":self.original_displacement,
            "possessions":self.possessions,"poses":self.poses,
            "primary_after_return":self.primary_ammo_spent>0&&!self.primary_creates.is_empty(),
            "primary_ammo_spent":self.primary_ammo_spent,"primary_creates":self.primary_creates,
            "owner_frames":self.owner_frames,"presentation":self.presentation,
            "acknowledged":self.acknowledged,"voices":self.voices,"owner_links":self.owner_links,
            "definitions":self.definitions,"target":self.target,
            "target_health_before":self.target_health_before,"target_death_frame":self.target_death_frame,
            "eliminations":self.eliminations,"deaths":self.deaths,"target_wire":self.target_wire,
            "target_death_vm":self.target_death_vm,"target_death_ack":self.target_death_ack,
            "native_camera":{"receipts":self.controlled_receipts,"samples":self.camera_samples,
                "possessions":self.possessions,"retirements":self.retirements}})
    }
}

#[test]
#[ignore="requires build104319 RIP-Tire character and Practice Range"]
fn prepared_rip_tire_steers_detonates_and_returns_to_live_junkrat() {
    let root=PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets=SceneAssets::load(&root).unwrap();
    let schemas=Arc::new(Schemas::load(root.join("data/game_schemas_174.json")).unwrap());
    let hero=assets.heroes().find_hero("Junkrat").unwrap().guid;
    let contract:Json=serde_json::from_str(include_str!(
        "../../../../../../fixtures/behavior/rip-tire-control-cycle-v1.json")).unwrap();
    let mut native_runs=Vec::new();
    for schedule in contract["input"]["schedules"].as_array().unwrap() {
        let lead=schedule["lead"].as_u64().unwrap() as u32;
        let burst=schedule["burst"].as_u64().unwrap() as u8;
        let data=trial_with_input_schedule(&assets,&schemas,hero,"Junkrat","tire",32,0,lead,burst);
        let report_dir=std::env::var_os("ORPHEUS_ABILITY_REPORT_DIR").map(PathBuf::from)
            .unwrap_or_else(||root.parent().unwrap().to_path_buf());
        let path=report_dir.join(format!("rip-tire-replay-lead{lead}-burst{burst}.json"));
        std::fs::write(&path,serde_json::to_vec_pretty(&data).unwrap()).unwrap();
        std::fs::write(report_dir.join("rip-tire-replay.json"),
            serde_json::to_vec_pretty(&data).unwrap()).unwrap();
    let observed=&data["tire"];
    native_runs.push(json!({"lead":lead,"burst":burst,"native":observed["native_camera"]}));
    projectile_motion::save_report("tire-controlled-native-inputs.json",&json!({"build":104319,"runs":native_runs}));
    let camera_samples=observed["native_camera"]["samples"].as_array().unwrap();
    assert!(!observed["native_camera"]["receipts"].as_array().unwrap().is_empty(),
        "controlled Tire needs actual received native chunks for independent camera verification");
    assert!(camera_samples.iter().filter(|sample|sample["frame"].as_u64().is_some_and(|f|(120..=240).contains(&f)))
        .filter(|sample|sample["cameras"].as_array().unwrap().iter().any(|camera|camera["active"]==true)).count()>=2,
        "the controlled ACK snapshot must retain the authored camera during active steering; native receipt comparison remains independent");
    let definitions=observed["definitions"].as_object().unwrap();
    let tires:Vec<_>=definitions.iter().filter(|(_,definition)|**definition==json!(0x39c))
        .filter_map(|(entity,_)|entity.parse::<u32>().ok()).collect();
    let possessions=observed["possessions"].as_array().unwrap();
    let controlled=possessions.iter().any(|row|row[0].as_u64().unwrap()>85
        &&tires.contains(&(row[1].as_u64().unwrap() as u32)));
    let returned=possessions.iter().any(|row|row[0].as_u64().unwrap()>260&&row[1]==observed["original"]);
    eprintln!("RIP-Tire replay {}: controlled{controlled} returned{returned} damage{} presentation_samples{} acknowledged_samples{} voices{}",
        path.display(),data["enemy_health_lost"],observed["presentation"].as_array().unwrap().len(),
        observed["acknowledged"].as_array().unwrap().len(),observed["voices"].as_array().unwrap().len());
    assert!(!tires.is_empty(),"RIP-Tire character must reach its owner");
    let links=observed["owner_links"].as_array().unwrap();
    assert!(!links.is_empty(),"Tire create must carry its authored ownership on the encrypted wire");
    assert!(links.iter().all(|link|link[2]==player_entity(0)),
        "TireD749 selects the controller; component72 must not contain the parked creator body: {links:?}");
    assert!(observed["voices"].as_array().unwrap().iter().any(|voice|
        voice["stimulus"]==json!(0x0ee0_0000_0000_0247u64)&&voice["speaker"]==observed["original"]),
        "authored cast voice must keep Junkrat as its speaker while the Tire has separate ownership");
    assert!(controlled,"cast must give temporary control of the tire to its owner");
    assert_eq!(observed["original_present"],true,"Junkrat must remain alive while piloting");
    assert_eq!(observed["original_destroyed"],false,"control must not retire Junkrat's original body");
    assert!(observed["original_displacement"].as_f64().unwrap()<1.,
        "tire controls must not move the parked Junkrat body");
    let wire=data["pet_wire"].as_array().unwrap();
    let poses:Vec<_>=wire.iter().filter(|sample|sample["definition"]==0x39c
        &&sample["pose"].is_object()&&sample["frame"].as_u64().is_some_and(|f|(140..260).contains(&f)))
        .map(|sample|&sample["pose"]).collect();
    assert!(poses.len()>4,"tire needs repeated authoritative movement samples");
    let point=|pose:&Json|serde_json::from_value::<[f64;3]>(pose["position"].clone()).unwrap();
    let start=point(poses[0]);
    assert!(poses.iter().any(|pose|{let p=point(pose);(p[0]-start[0]).hypot(p[2]-start[2])>3.}),
        "held forward must move the tire");
    assert!(returned,"detonation must return possession to original Junkrat");
    assert!(observed["target_health_before"].as_f64().is_some_and(|hp|hp>0.),
        "a living hostile target must be present before the cast; no fixture damage may create the kill");
    assert!(observed["target_death_frame"].as_u64().is_some_and(|frame|(260..380).contains(&frame)),
        "the authored detonation must kill the hostile target before the follow-up primary; see {path:?}");
    assert!(data["enemy_health_lost"].as_f64().unwrap()>=observed["target_health_before"].as_f64().unwrap(),
        "detonation must remove the target's full pre-cast health");
    let loadout=contract["expected"]["detonation_loadout"].as_u64().unwrap();
    let eliminations:Vec<_>=observed["eliminations"].as_array().unwrap().iter()
        .filter(|row|row["victim"]==observed["target"]&&row["frame"].as_u64().is_some_and(|f|(260..380).contains(&f)))
        .collect();
    assert!(!eliminations.is_empty(),
        "the owner's encrypted JAM stream must carry 25005 for the target killed by detonation; see {path:?}");
    assert!(eliminations.iter().all(|row|row["killer"]==observed["original"]
        &&row["loadout"]==json!(loadout)&&row["assist"]==false),
        "elimination must name the original Junkrat body and authored ultimate loadout, not the temporary Tire/controller: {eliminations:?}");
    let death_valid=|row:&Json|row["killer"]==observed["original"]&&row["loadout"]==json!(loadout);
    assert!(observed["target_death_vm"].as_array().unwrap().iter().any(|row|
        death_valid(row)&&row["pulse_count"].as_u64().is_some_and(|count|count>0)),
        "the killed target's authored Died handler must retain Junkrat/loadout and pulse its native killfeed state");
    assert!(observed["target_death_ack"].as_array().unwrap().iter().any(|row|
        death_valid(row)&&row["pulse_present"]==true),
        "the target's acknowledged observer script must carry the same death attribution and killfeed pulse");
    assert!(observed["target_wire"].as_array().unwrap().iter().any(|row|
        row["frame"].as_u64().is_some_and(|f|(260..380).contains(&f))
        &&row["health"].as_f64().is_some_and(|hp|hp==0.)),
        "the actual encrypted world stream must publish the killed target at zero health");
    assert_eq!(observed["primary_after_return"],true,"primary weapon must work after returning");
    let owner_frames=observed["owner_frames"].as_array().unwrap();
    assert!(owner_frames.iter().any(|row|row[2]==2),"controlled body needs its initial owner frame");
    assert!(owner_frames.iter().any(|row|row[2]==6),"controlled body needs continuing owner corrections");
    if lead>0 {
        let max_lead=owner_frames.iter().map(|row|
            row[3].as_i64().unwrap()-row[1].as_i64().unwrap()).max().unwrap();
        assert!(max_lead>=i64::from(lead.saturating_sub(u32::from(burst))),
            "owner corrections must acknowledge the input clock (lead{lead},burst{burst},observed{max_lead})");
    }
    }
}

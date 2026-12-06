use super::*;
use crate::{
    contact_world::ContactWorld,
    game_bots::BotCatalog,
    game_combat::{BotQueries, PlayerBodyState, tests::fixture_ground},
    game_heroes::SOLDIER,
    game_replication::BodyId,
    mover::Mover,
    mover_settings::{MoverCatalog, MoverSettings},
    script_codecs::CodecTable,
    script_player::fixture_body_factory,
};
use serde_json::json;

#[test]
#[ignore = "requires the prepared 104319 native receivers and firing training NPC"]
fn prepared_native_barriers_absorb_stock_bot_projectiles_before_the_protected_body() {
    let root = std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let graphs = Arc::new(GraphStore::load(root.join("data/game_graphs_174.json.gz")).unwrap());
    let codecs = Arc::new(CodecTable::load(root.join("data/statescript_codecs_174.json")).unwrap());
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/universal-barrier-presentation-health-v1.json"
    )).unwrap();
    let ground = fixture_ground();
    let movers = MoverCatalog::default();
    let queries = BotQueries::new(false,&movers,&ground,None);
    let mut failures = Vec::new();
    for case in std::iter::once(None).chain(contract["prepared_104319"].as_array().unwrap().iter().map(Some)) {
        let bots = BotCatalog::from_json(&json!({
            "heroes":{"0x02E000000000016B":{"name":"Firing NPC","body":"0x0400000000001403","health":200}},
            "maps":{"0x03":{"hints":{},"spawners":[
                {"hero":"0x02E000000000016B","team":1,"position":[0,0,0],
                 "rotation":[0,0,0,1],"graphs":["0x0580000000000B92"]}
            ]}}
        }).to_string()).unwrap().make(3,|_|Default::default());
        let mut room = RoomSimulation::new(bots).unwrap();
        room.enable_stock_bot_scripts(Arc::clone(&graphs),Arc::clone(&codecs),crate::game_content::PRACTICE_RANGE_MODE);
        let start = crate::game_clock::FIRST_TICK;
        let (factory, mut spawn) = fixture_body_factory();
        spawn.frame = start;
        spawn.pose.position = [0.,0.,8.];
        spawn.body_filter = crate::match_scene::team_bit(0).unwrap();
        let id = BodyId{entity:spawn.entity,generation:1};
        let mover = Mover::new(MoverSettings::default(),Arc::new(ContactWorld::new(Vec::new()).unwrap()),
            spawn.pose.position,32768,0).unwrap();
        let player = PlayerBodyState::new(id,spawn.controller,spawn.slot,0,SOLDIER,mover,
            Some(Box::new(factory.start(spawn).unwrap())),start,None);
        let initial = player.vitals().unwrap().total();
        room.spawn_player_body(player).unwrap();
        let wire = 0xc008_7a00;
        let mut shield_initial = None;
        if let Some(case) = case {
            let definition = 0x0400_0000_0000_0000 | case["definition"].as_u64().unwrap();
            let name = case["hero"].as_str().unwrap();
            let health = case["health"].as_f64().unwrap();
            // The authored held-shield offsets and a released floating panel.
            // Presentation and real hero input are independently checked by the
            // four-hero encrypted worker regression, rather than faked here.
            let offset = match name {
                "Reinhardt" => Some([0.,1.45,1.35]),
                "Brigitte" => Some([0.,1.,0.95]),
                _ => None,
            };
            let position = if offset.is_some() {spawn.pose.position}
                else if name == "Sigma" {[0.,3.05,4.]}
                else {[0.,0.,4.]};
            room.spawn_room_pet(spawn.entity,0,wire,definition,offset.map(|_|spawn.entity),
                position,32768,Some(health),offset,start);
            assert!(room.room_pets.contains_key(&wire),"native shield must be admitted");
            shield_initial = Some(room.room_pets[&wire].vitals.as_ref().unwrap().total());
        }
        let mut first_contact = None;
        for tick in start+1..=start+800 {
            room.finish_tick(&queries,tick,Duration::from_millis(u64::from(tick-start)*16)).unwrap();
            let player_hp = room.player_body(id).unwrap().vitals().unwrap().total();
            let shield_hp = room.room_pets.get(&wire).and_then(|pet|pet.vitals.as_ref()).map(Vitals::total);
            if player_hp < initial || shield_hp.zip(shield_initial).is_some_and(|(now,initial)|now<initial) {
                first_contact = Some((tick-start,player_hp,shield_hp));
                break;
            }
        }
        let name = case.map_or("unprotected control",|case|case["hero"].as_str().unwrap());
        eprintln!("NPC receiver case {name}: first contact {first_contact:?}, initial player {initial}, initial shield {shield_initial:?}");
        match (case,first_contact) {
            (None,Some((_,hp,_))) if hp < initial => {}
            (Some(_),Some((_,hp,Some(shield)))) if hp == initial && shield < shield_initial.unwrap() => {}
            _ => failures.push(format!("{name}: native NPC fire did not reach the expected first recipient: {first_contact:?}")),
        }
    }
    assert!(failures.is_empty(),"native projectile interception failures: {failures:#?}");
}

#[test]
fn attached_pet_create_movement_matches_native_order_room_clock_fixture() {
    let contract: Json = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/attached-pet-create-clock-v1.json"
    )).unwrap();
    let input = &contract["input"];
    let definition = asset_guid(&input["definition"]).unwrap();
    let owner = input["owner"].as_u64().unwrap() as u32;
    let wire = input["entity"].as_u64().unwrap() as u32;
    let graphs = Arc::new(GraphStore::from_json(&serde_json::to_vec(&json!({
        "version":1,"graphs":[],"bodies":{},"missing":[],
        "entities":{(input["definition"].as_str().unwrap()):{
            "name":"Synthetic attached entity","graphs":[],"weapons":[],
            "pet_component_absent":true
        }}
    })).unwrap()).unwrap());
    let mut room = RoomSimulation::new(Vec::new()).unwrap();
    room.script_graphs = Some((graphs,0));
    room.spawn_room_pet(owner,input["team"].as_u64().unwrap() as u8,wire,definition,
        Some(owner),serde_json::from_value::<Vec3>(input["position"].clone()).unwrap(),
        input["yaw"].as_i64().unwrap() as i32,None,
        Some(serde_json::from_value::<Vec3>(input["offset"].clone()).unwrap()),
        input["spawn_tick"].as_u64().unwrap() as u32);
    let create = room.take_created().pop().expect("synthetic attached Create");
    for case in input["cases"].as_array().unwrap() {
        let tick = case["packet_tick"].as_u64().unwrap() as u32;
        let payload = crate::world::frame(tick,tick,&[],&[],&[&create]).unwrap();
        let expected: Vec<u8> = case["frame_hex"].as_str().unwrap().as_bytes().chunks_exact(2)
            .map(|pair|u8::from_str_radix(std::str::from_utf8(pair).unwrap(),16).unwrap()).collect();
        // These complete bytes were independently decoded in the client order,
        // including CREATE_BASE - delta, parent entity and matrix index zero.
        // Using one queued Create at all three ticks also covers retransmission.
        assert_eq!(payload,expected,"native-order Create fixture at packet {tick}");
    }
}

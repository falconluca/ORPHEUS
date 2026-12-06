use super::*;
use crate::actor_voice::ActorVoiceCatalog;
use crate::jam_codec::{Fields, Value};
use std::collections::BTreeSet;

#[test]
#[ignore = "requires the 104319 Practice Range and the localized retail voice catalog"]
fn prepared_summon_delivers_ashes_cast_line_in_the_reliable_channel() {
    let case: Json = serde_json::from_str(include_str!(
        "../../../../../fixtures/behavior/summon-cast-voice-v1.json"
    )).unwrap();
    let path = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let schemas = Arc::new(Schemas::load(path.join("data/game_schemas_174.json")).unwrap());
    let assets = SceneAssets::load(&path).unwrap();
    let hero = assets.heroes().find_hero(case["hero"].as_str().unwrap()).unwrap().guid;
    let stimulus = u64::from_str_radix(case["stimulus"].as_str().unwrap().trim_start_matches("0x"), 16).unwrap();
    let voices = ActorVoiceCatalog::load(&path.join(crate::runtime::ACTOR_VOICE_CATALOG)).unwrap().unwrap();
    let (_, line) = voices.stimulus_options(hero, 0, stimulus).and_then(|v| v.choose(&mut |_| 0))
        .expect("the default skin has an authored line for the cast stimulus");
    assert!(voices.line_duration(line) > 0.);
    let scene = assets.prepare(GameMap::practice_range()).unwrap();
    let bot = scene.simulation().bodies().unwrap().find(|b| b.spawn.team == 0).unwrap().entity;
    let mut state = State::new(Arc::clone(&schemas), PatrolScript::load().unwrap());
    let ticket = state.open_match(MATCH, GameMap::practice_range(), player(),
        Some(WorldStart::new(scene, PlayerCard::default())), Duration::ZERO).unwrap().remove(0);
    let server = UdpSocket::bind(local()).unwrap();
    let mut client = Client::new(server.local_addr().unwrap(), &ticket);
    let setup = startup::join_observed(&mut state, &server, &mut client, &schemas, (bot, hero),
        &mut Default::default(), |_, _, _| {});
    let mut calls = BTreeSet::new();
    let mut meter = 100.;
    for elapsed in 1..=240 {
        let frame = setup.tick + elapsed;
        let now = setup.now + Duration::from_micros(u64::from(elapsed) * u64::from(RETAIL_QUANTA));
        let actor = state.rooms.get_mut(&MATCH).unwrap().world.as_mut().unwrap()
            .scene.simulation_mut().player_body_by_owner_mut(player_entity(0)).unwrap();
        let speaker = actor.id.entity;
        let runtime = actor.runtime.as_mut().unwrap();
        if elapsed == 15 || elapsed == 60 {
            runtime.set_ult_charge_percent(if elapsed == 15 { 0. } else { 100. }).unwrap();
        }
        if elapsed > 85 {
            meter = f64::min(meter, runtime.ult_charge_percent());
        }
        let buttons = if matches!(elapsed, 32 | 85 | 155) { 32 } else { 0 };
        client.send(ACK, command_batch_with_pitch(frame, 1, -16384, 0, buttons, false));
        startup::receive_request(&mut state, &server, now);
        while state.advance_input(now).unwrap() {}
        let previous = state.clock.frame();
        state.tick(&server, now, 0).unwrap();
        if state.clock.frame() / SEND_EVERY == previous / SEND_EVERY {continue;}
        let packet = client.receive();
        assert!(client.window.accept(packet.seq));
        for reliable in messages(&schemas, &packet) {
            let msg = reliable.message;
            if msg.id != 27500 || msg.fields.get(&0x88) != Some(&Value::Unsigned(stimulus)) {continue;}
            assert!(elapsed >= 85, "the uncharged Q spoke at frame {elapsed}");
            let handle = Value::Struct(Fields::from([(0, Value::Unsigned(u64::from(speaker)))]));
            assert_eq!(msg.fields[&0x78], handle);
            assert_eq!(msg.fields[&0x7c], handle);
            assert_eq!(msg.fields[&0x90], Value::Unsigned(line));
            calls.insert(reliable.sequence);
        }
    }
    eprintln!("Ashe Q cast stimulus {stimulus:016X}, line {line:016X}, received {} calls, minimum charge {meter:.1}%", calls.len());
    assert!(meter < 1.);
    assert_eq!(calls.len() as u64, case["expected_cast_calls"].as_u64().unwrap());
}

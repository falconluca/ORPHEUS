use super::{RoomSimulation, StatusScriptOp};
use crate::{
    game_content::GameMap,
    scene_assets::SceneAssets,
    script_init::{PlayScript, Site},
    script_wire::Value,
    vitals::PoolKind,
};
use std::path::PathBuf;

#[test]
#[ignore = "requires the 104319 Practice Range and authored Rally recipient graph"]
fn prepared_rally_recipient_caps_and_expires_each_named_armour_grant() {
    let contract: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/named-rally-armour-v1.json"
    ))
    .unwrap();
    let input = &contract["input"];
    let expected = &contract["expected"];
    let named = crate::accounts::parse_guid(input["identifier"].as_str().unwrap()).unwrap();
    let dir = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&dir).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let room = scene.simulation_mut();
    let candidate = room
        .states()
        .flatten()
        .find(|s| s.stock_script.is_some())
        .unwrap();
    let target = candidate.bot.entity;
    let team = candidate.bot.spawn.team;
    let source = room
        .bodies()
        .unwrap()
        .find(|b| b.entity != target && b.spawn.team == team)
        .unwrap()
        .entity;
    let caller = Site {
        entity: source,
        instance: 8,
        graph: 0x12be,
        node: Some(33),
    };
    let parameter = |number| Value::Array(vec![Value::Float(number)]);
    let request = PlayScript {
        source,
        graph: 0x12c1,
        policy: 1,
        auto_retire: false,
        overrides: Vec::new(),
        parameters: vec![
            (
                0x0a40_0000_0000_008f,
                parameter(input["cap"].as_f64().unwrap()),
            ),
            (
                0x0a40_0000_0000_002a,
                parameter(input["pulse_amount"].as_f64().unwrap()),
            ),
        ],
    };
    let step = |room: &mut RoomSimulation, tick| {
        room.prepare_spatial_frame(tick).unwrap();
        let state = room.state_mut(target).unwrap().unwrap();
        let script = state.stock_script.as_mut().unwrap();
        let before = script.vitals_snapshot();
        script.advance(tick, &state.bot);
        script.sync_vitals_into(&before, &mut state.vitals);
    };
    let current = |room: &mut RoomSimulation| {
        room.state_mut(target)
            .unwrap()
            .unwrap()
            .vitals
            .named_pool_current(PoolKind::Armour, named)
    };
    let offsets: Vec<u32> = serde_json::from_value(input["pulse_frames"].clone()).unwrap();
    let frames: Vec<_> = offsets
        .into_iter()
        .map(|offset| crate::game_clock::FIRST_TICK + offset)
        .collect();
    let balances: Vec<f64> = serde_json::from_value(expected["balances"].clone()).unwrap();
    for (&frame, &balance) in frames.iter().zip(&balances) {
        step(room, frame);
        room.try_status_script(
            target,
            StatusScriptOp::Play {
                caller,
                request: &request,
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(current(room), balance, "Rally pulse at frame {frame}");
    }
    let lifetime =
        input["lifetime_ms"].as_u64().unwrap() as u32 / crate::script_runtime::FRAME_MS as u32;
    step(room, frames[0] + lifetime - 1);
    assert_eq!(current(room), input["cap"].as_f64().unwrap());
    step(room, frames[0] + lifetime);
    assert_eq!(
        current(room),
        expected["after_first_expiry"].as_f64().unwrap()
    );
    let shields = room
        .state_mut(target)
        .unwrap()
        .unwrap()
        .vitals
        .amount(Some(PoolKind::Shields), false);
    let hit_frame = frames[0] + lifetime + 1;
    room.settle_health(
        target,
        super::super::HealthEffect::Damage(shields + 20.0),
        crate::vitals::Death {
            time: 0.0,
            frame: hit_frame,
            killer: source,
        },
        std::time::Duration::ZERO,
    )
    .unwrap();
    let state = room.state_mut(target).unwrap().unwrap();
    let balance = state.vitals.named_pool_current(PoolKind::Armour, named);
    assert_eq!(balance, 70.0);
    assert_eq!(
        state
            .stock_script
            .as_ref()
            .unwrap()
            .vitals_snapshot()
            .named_pool_current(PoolKind::Armour, named),
        balance
    );
    step(room, frames.last().unwrap() + lifetime);
    assert_eq!(
        current(room),
        expected["after_final_expiry"].as_f64().unwrap()
    );
}

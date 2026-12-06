//! Optional replay of the game-command reader's local 104319 capture.

use super::*;
use std::collections::BTreeMap;

fn captured_commands(bytes: &[u8]) -> (usize, BTreeMap<u32, Command>) {
    let mut data = bytes.strip_prefix(b"OWINPUT1\n").expect("OWINPUT1 header");
    let mut commands = BTreeMap::new();
    let mut records = 0;
    while !data.is_empty() {
        // Each record stores the receipt time, bit reader bounds and original bytes.
        let (header, rest) = data.split_at_checked(20).expect("complete capture header");
        let word = |offset| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap());
        let (payload, next) = rest
            .split_at_checked(word(16) as usize)
            .expect("complete capture payload");
        let mut reader =
            crate::bits::BitReader::with_range(payload, word(8) as usize, word(12) as usize)
                .expect("valid captured bit bounds");
        for command in crate::commands::read_commands(&mut reader).expect("valid retail inputs") {
            // Retransmissions include older commands. Keep the first received copy for each frame.
            commands.entry(command.frame).or_insert(command);
        }
        records += 1;
        data = next;
    }
    (records, commands)
}

#[test]
#[ignore = "requires the private OWINPUT1 file, a frame interval and the prepared 104319 runtime"]
fn prepared_reinhardt_local_input_replay() {
    let path = std::env::var_os("ORPHEUS_INPUT_CAPTURE").expect("set ORPHEUS_INPUT_CAPTURE");
    let range = std::env::var("ORPHEUS_INPUT_RANGE")
        .expect("set ORPHEUS_INPUT_RANGE to FIRST..LAST, inclusive");
    let (start, end) = range.split_once("..").unwrap();
    let first: u32 = start.parse().unwrap();
    let last: u32 = end.parse().unwrap();
    let (records, commands) = captured_commands(&std::fs::read(path).unwrap());
    let count = last
        .wrapping_sub(first)
        .checked_add(1)
        .expect("valid frame interval");
    assert!(count as usize <= commands.len(), "interval exceeds capture");
    let stream: Vec<_> = (0..count)
        .map(|i| {
            let frame = first.wrapping_add(i);
            *commands
                .get(&frame)
                .unwrap_or_else(|| panic!("missing capture frame {frame}"))
        })
        .collect();
    let assets = SceneAssets::load(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap()).unwrap();
    let mut scene = assets.prepare(GameMap::practice_range()).unwrap();
    let mut seen = InputObservation::default();
    let phase = ("recorded inputs", count, 0, 0);
    // The room starts at its own tick and spawn pose. Retain aim, click timing, movement and buttons.
    let result = observe_prepared_commands(
        &mut scene,
        crate::game_heroes::REINHARDT,
        &mut seen,
        [&phase],
        |i, command| Command {
            frame: command.frame,
            ..stream[i as usize]
        },
    );
    let fault = seen
        .script_fault
        .as_ref()
        .map(|fault| fault.error.to_string());
    let sweeps: Vec<_> = seen.hammer_sweeps.iter().map(|(side, _)| side).collect();
    let next_frame = first.wrapping_add(seen.completed_frames);
    println!(
        "capture {records} records, {} unique frames, {first}..{last}: {}/{} processed, owner ack {}, hammer {sweeps:?}, states {:?}, fault {fault:?}",
        commands.len(),
        seen.completed_frames,
        count,
        seen.owner_delta_ack,
        seen.reinhardt_states
    );
    assert!(
        result.is_ok(),
        "capture frame {next_frame}, result {result:?}, fault {fault:?}"
    );
    assert_eq!(seen.completed_frames, count);
    assert!(seen.owner_delta_ack);
}

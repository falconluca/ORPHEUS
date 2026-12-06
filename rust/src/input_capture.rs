//! Opt-in `OWINPUT1` recording of received game packets for headless replay.
//!
//! Set `ORPHEUS_INPUT_CAPTURE_FILE`, or `ORPHEUS_INPUT_CAPTURE_DIR` for one new
//! file per server process, before starting the server. Each record is
//! the receipt time in microseconds (u64), the command bit range (u32, u32),
//! the payload length (u32) and the original payload, all little-endian.
//! The match worker only enqueues; a separate thread writes the file.

use std::{
    io::{BufWriter, Write},
    sync::{
        OnceLock,
        mpsc::{self, SyncSender},
    },
    thread,
    time::Instant,
};

const CAPACITY: usize = 4096;
const MAX_PAYLOAD: usize = 64 * 1024;

struct Capture {
    sender: SyncSender<Vec<u8>>,
    started: Instant,
}

static CAPTURE: OnceLock<Option<Capture>> = OnceLock::new();

fn capture() -> Option<&'static Capture> {
    CAPTURE
        .get_or_init(|| {
            let path = match std::env::var_os("ORPHEUS_INPUT_CAPTURE_FILE") {
                Some(path) => std::path::PathBuf::from(path),
                None => {
                    let dir = std::path::PathBuf::from(std::env::var_os("ORPHEUS_INPUT_CAPTURE_DIR")?);
                    let stamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |elapsed| elapsed.as_secs());
                    if let Err(error) = std::fs::create_dir_all(&dir) {
                        eprintln!("input capture unavailable: {error}");
                        return None;
                    }
                    dir.join(format!("session-{stamp}-{}.owinput", std::process::id()))
                }
            };
            let file = match std::fs::OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&path)
            {
                Ok(file) => file,
                Err(error) => {
                    eprintln!("input capture unavailable: {error}");
                    return None;
                }
            };
            let (sender, receiver) = mpsc::sync_channel::<Vec<u8>>(CAPACITY);
            let spawned = thread::Builder::new()
                .name("orpheus-input-capture".into())
                .spawn(move || {
                    let mut output = BufWriter::new(file);
                    let mut result = output.write_all(b"OWINPUT1\n");
                    while result.is_ok() {
                        let Ok(record) = receiver.recv() else { break };
                        result = output
                            .write_all(&record)
                            .and_then(|()| output.flush());
                    }
                    if let Err(error) = result.and_then(|()| output.flush()) {
                        eprintln!("input capture stopped: {error}");
                    }
                });
            if let Err(error) = spawned {
                eprintln!("input capture unavailable: {error}");
                return None;
            }
            eprintln!("input capture writing to {}", path.display());
            Some(Capture {
                sender,
                started: Instant::now(),
            })
        })
        .as_ref()
}

/// Encode one `OWINPUT1` record. Kept pure so the layout can be checked without I/O.
pub(crate) fn encode_record(micros: u64, payload: &[u8], start_bit: usize, end_bit: usize) -> Option<Vec<u8>> {
    if payload.len() > MAX_PAYLOAD || start_bit > end_bit || end_bit > payload.len() * 8 {
        return None;
    }
    let mut record = Vec::with_capacity(20 + payload.len());
    record.extend_from_slice(&micros.to_le_bytes());
    record.extend_from_slice(&u32::try_from(start_bit).ok()?.to_le_bytes());
    record.extend_from_slice(&u32::try_from(end_bit).ok()?.to_le_bytes());
    record.extend_from_slice(&u32::try_from(payload.len()).ok()?.to_le_bytes());
    record.extend_from_slice(payload);
    Some(record)
}

/// Record a received payload whose commands start at `start_bit`.
pub(crate) fn record(payload: &[u8], start_bit: usize) {
    let Some(capture) = capture() else { return };
    let micros = u64::try_from(capture.started.elapsed().as_micros()).unwrap_or(u64::MAX);
    if let Some(record) = encode_record(micros, payload, start_bit, payload.len() * 8) {
        // A full queue drops the record rather than delaying the match.
        let _ = capture.sender.try_send(record);
    }
}

#[cfg(test)]
mod tests {
    use super::encode_record;

    /// Print a timeline of one recorded session: client messages and button changes.
    #[test]
    #[ignore = "requires ORPHEUS_INPUT_CAPTURE_FILE and the 104319 game schemas in ORPHEUS_RUNTIME_DIR"]
    fn recorded_session_timeline() {
        let path = std::env::var_os("ORPHEUS_INPUT_CAPTURE_FILE").expect("capture file");
        let root = std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").expect("runtime"));
        let schemas = crate::jam_codec::Schemas::load(root.join("data/game_schemas_174.json")).unwrap();
        let bytes = std::fs::read(path).unwrap();
        let mut data = bytes.strip_prefix(b"OWINPUT1\n").expect("OWINPUT1 header");
        let mut buttons = 0u32;
        let mut last_frame: Option<u32> = None;
        let mut seen = std::collections::BTreeSet::new();
        let mut records = 0usize;
        let mut ids = std::collections::BTreeMap::<u32, usize>::new();
        while let Some((header, rest)) = data.split_at_checked(20) {
            let word = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
            let micros = u64::from_le_bytes(header[0..8].try_into().unwrap());
            let Some((payload, next)) = rest.split_at_checked(word(16) as usize) else { break };
            data = next;
            records += 1;
            let seconds = micros as f64 / 1e6;
            let mut reader = crate::bits::BitReader::new(payload);
            if let Ok(channel) = crate::game_messages::read_channel(&mut reader, &schemas) {
                for reliable in channel.reliable {
                    if seen.insert(reliable.sequence) {
                        let message = reliable.message;
                        *ids.entry(message.id).or_default() += 1;
                        if message.id != 21610 {
                            println!("{seconds:9.3}s reliable {} {:?}", message.id, message.fields);
                        }
                    }
                }
                for message in channel.unreliable {
                    *ids.entry(message.id).or_default() += 1;
                }
            }
            let Ok(mut commands) = crate::bits::BitReader::with_range(payload, word(8) as usize, word(12) as usize) else { continue };
            for command in crate::commands::read_commands(&mut commands).unwrap_or_default() {
                // Packets repeat recent commands; keep each frame once.
                if last_frame.is_some_and(|last| command.frame <= last) {
                    continue;
                }
                last_frame = Some(command.frame);
                if command.buttons != buttons {
                    println!(
                        "{seconds:9.3}s frame {} buttons {:#06x} -> {:#06x} action {} extra {}",
                        command.frame, buttons, command.buttons, command.action, command.extra
                    );
                    buttons = command.buttons;
                }
            }
        }
        println!("records {records}, message counts {ids:?}");
    }

    #[test]
    fn record_layout_matches_the_replay_reader() {
        let record = encode_record(7, &[0xab, 0xcd], 3, 16).unwrap();
        assert_eq!(&record[0..8], &7u64.to_le_bytes());
        assert_eq!(&record[8..12], &3u32.to_le_bytes());
        assert_eq!(&record[12..16], &16u32.to_le_bytes());
        assert_eq!(&record[16..20], &2u32.to_le_bytes());
        assert_eq!(&record[20..], &[0xab, 0xcd]);
        assert!(encode_record(0, &[0], 9, 8).is_none());
        assert!(encode_record(0, &[0], 0, 9).is_none());
    }
}

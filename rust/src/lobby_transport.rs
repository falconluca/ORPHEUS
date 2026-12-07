//! Encrypted lobby connection and its negotiated group indexes.

use std::collections::{HashMap, VecDeque};
use std::io::{self, Read};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use orpheus_macro::OpcodeEnum;
use orpheus_wire::jam_codec::Value;
use crate::jam_cipher::Jam;
use crate::jam_codec::{Fields, Schemas};
use crate::jam_framing::{self, FrameReader};
use crate::jam_handshake::Channel;
use crate::service_tcp::PeerStream;

const KEEPALIVE: Duration = Duration::from_secs(10);

/// Protocol CRC, message ID and its decoded fields.
pub type LobbyMessage = (u32, u32, Fields);
#[derive(OpcodeEnum)]
#[repr(u32)]
pub enum Crc {
    SocialOut = 0x75d3_2ae2,
    RankedOut = 0x17cc_bfb2,
    Ranked =0x2372_a2e8,
    GalleryOut = 0xb688_70b8,
    ProgressionOut = 0x7f4f_46cb,
    NameQuery = 0x46dc_9706,
    Owl = 0xeb45_ad29,
    CustomGameBrowser =  0x783e_e77a,
    CustomGames = 0x2128_6b49,
    Game =  0xa6e5_3896,
    MatchLobbyOut = 0x8887_16d3,
    MatchLobby =  0x1cfb_43cd,
    MatchMake = 0x1c6e_c712,
    Queue = 0xb4f8_bc62,
}
#[repr(u64)]
#[derive(OpcodeEnum, Eq, Hash, PartialEq, Copy, Clone)]
pub enum Opcode{
    Unknown = 0,
    ReqChatPost =make_opcode(Crc::SocialOut, 21700),
    ReqChatGetMember = make_opcode(Crc::SocialOut, 21701),

    ReqSettingsBlock78 = make_opcode(Crc::SocialOut, 22200),
    ReqSettingsBlock108 = make_opcode(Crc::SocialOut, 22201),
    ReqSettingsBlock10D = make_opcode(Crc::SocialOut, 22202),
    ReqSettingsBlock120 = make_opcode(Crc::SocialOut, 22203),
    ReqSettingsValues = make_opcode(Crc::SocialOut, 22204),

    ReqCareerProfile = make_opcode(Crc::SocialOut, 22206),

    ReqUxState = make_opcode(Crc::SocialOut, 22207),


    ReqSeasonSeen = make_opcode(Crc::RankedOut, 36200),

    ReqEquip = make_opcode(Crc::GalleryOut, 24500),

    ReqOpenBox = make_opcode(Crc::ProgressionOut, 24201),
    ReqPurchase = make_opcode(Crc::ProgressionOut, 24203),

    ReqNameQuery = make_opcode(Crc::NameQuery, 58202),

    ReqOwlLive = make_opcode(Crc::Owl, 42600),

    ReqCustomGameBrowserAll = make_opcode(Crc::CustomGameBrowser, 40700),
    ReqCustomGameBrowser1 = make_opcode(Crc::CustomGameBrowser, 40701),
    ReqCustomGameBrowser2 = make_opcode(Crc::CustomGameBrowser, 40702),
    ReqCustomGameBrowserFilter = make_opcode(Crc::CustomGameBrowser, 40703),

    ReqCustomGameCreate = make_opcode(Crc::Game, 24000),
    ReqCustomGameMovePlayer = make_opcode(Crc::Game, 24017),
    ReqCustomGameSaveSettings = make_opcode(Crc::Game, 24008),
    ReqCustomGameRename = make_opcode(Crc::Game, 24019),
    ReqCustomGameLastSettingsPart = make_opcode(Crc::Game, 24013),
    ReqCustomGameJoinId = make_opcode(Crc::MatchLobbyOut, 52900),
    ReqCustomGameLeave = make_opcode(Crc::MatchLobbyOut, 52902),
    ReqCustomGameJoinId1 = make_opcode(Crc::Game, 24001), //unknown
    ReqCustomGameRoomAction = make_opcode(Crc::Game, 24018),
    ReqArcade = make_opcode(Crc::MatchMake, 44100),
}
const fn make_opcode(crc: Crc, id: u32) -> u64 {
    ((crc as u64) << 32) | (id as u64)
}
fn hex_bytes(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn dump_value(val: &Value, indent: usize) {
    let pad = "  ".repeat(indent);
    match val {
        Value::Bool(v) => println!("{pad}Bool: {}", *v as u8),
        Value::Unsigned(v) => println!("{pad}Unsigned: {v:#018x} ({v})"),
        Value::Signed(v) => println!("{pad}Signed:   {v:#018x} ({v})"),
        Value::Float32(v) => {
            let bits = v.to_bits();
            println!("{pad}Float32:  {bits:#010x} ({v})");
        }
        Value::Float64(v) => {
            let bits = v.to_bits();
            println!("{pad}Float64:  {bits:#018x} ({v})");
        }
        Value::String(s) => {
            println!("{pad}String \"{s}\" -> [{}]", hex_bytes(s.as_bytes()));
        }
        Value::Blob(b) => {
            println!("{pad}Blob [{}B]: {}", b.len(), hex_bytes(b));
        }
        Value::Struct(sub) => {
            println!("{pad}Struct {{");
            dump_fields(sub, indent + 1);
            println!("{pad}}}");
        }
        Value::Array(arr) => {
            println!("{pad}Array [{}]:", arr.len());
            for (idx, item) in arr.iter().enumerate() {
                println!("{pad}  [{idx}]:");
                dump_value(item, indent + 2);
            }
        }
    }
}

fn dump_fields(fields: &Fields, indent: usize) {
    let pad = "  ".repeat(indent);
    for (k, v) in fields {
        println!("{pad}<{k:#04x}>:");
        dump_value(v, indent + 1);
    }
}
static DUMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_dump_seq() -> u64 {
    DUMP_SEQ.fetch_add(1, Ordering::Relaxed)
}
pub fn dump_lobby_message((crc, id, fields): &LobbyMessage) {
    #[cfg(not(debug_assertions))]
    let _ = (crc, id, fields);

    #[cfg(debug_assertions)]
    {
        let seq = next_dump_seq();
        let rawopcode = ((*crc as u64) << 32) | (*id as u64);
        if let Some(opc)=Opcode::from_value(rawopcode){
            let name = Opcode::get_name(opc.value()).unwrap_or("Unknown");
            println!(
                "=== [#{seq}] | {name:^25} | Fields={} ===",
                fields.len()
            );
        }else {
            match Crc::get_name(*crc as u32) {
                Some(name) => println!(
                    "=== [#{seq}] | CRC={name} | ID={id:#010x} | Fields={} ===",
                    fields.len()
                ),
                None => println!(
                    "=== [#{seq}] | CRC={:#010x} | ID={id:#010x} | Fields={} ===",
                    *crc,
                    fields.len()
                ),
            }
        }
        dump_fields(fields, 1);
        println!("=== [#{seq}] end ===");
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Announced,
    Message { crc: u32, offset: u8, body: Vec<u8> },
}

pub struct LobbyTransport {
    stream: PeerStream,
    reader: FrameReader,
    tx: Jam,
    pending: VecDeque<Vec<u8>>,
    groups: Vec<u32>,
    wire_of: HashMap<u32, u8>,
    last_keepalive: Instant,
    pub sequence: u32,
}

impl LobbyTransport {
    pub fn new(stream: TcpStream, channel: Channel) -> io::Result<Self> {
        Ok(Self::from_peer(
            PeerStream::new(stream, Arc::default())?,
            channel,
        ))
    }

    pub(crate) fn from_peer(stream: PeerStream, channel: Channel) -> Self {
        Self {
            stream,
            reader: FrameReader::new(channel.rx),
            tx: channel.tx,
            pending: VecDeque::new(),
            groups: Vec::new(),
            wire_of: HashMap::new(),
            last_keepalive: Instant::now(),
            sequence: channel.seq,
        }
    }

    pub(crate) fn set_deadline(&mut self, deadline: Option<Instant>) {
        self.stream.set_deadline(deadline);
    }

    pub fn groups(&self) -> &[u32] {
        &self.groups
    }

    pub fn wire_for(&self, crc: u32) -> Option<u8> {
        self.wire_of.get(&crc).copied()
    }

    pub fn send(&mut self, payload: &[u8]) -> io::Result<()> {
        jam_framing::send_frame(&mut self.stream, &mut self.tx, payload)
    }

    pub(crate) fn send_message(
        &mut self,
        schemas: &Schemas,
        (crc, id, fields): &LobbyMessage,
    ) -> io::Result<bool> {
        let Some(wire) = self.wire_for(*crc) else {
            return Ok(false);
        };
        let mut frame = schemas
            .header(*crc, wire, *id)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        frame.extend(
            schemas
                .encode(*crc, *id, fields)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?,
        );
        self.send(&frame)?;
        Ok(true)
    }

    /// Handle control traffic in frame order and return the next lobby event.
    pub fn receive(&mut self) -> io::Result<Option<Event>> {
        self.receive_until(|_| Ok(true))
    }

    pub(crate) fn receive_until(
        &mut self,
        mut poll: impl FnMut(&mut Self) -> io::Result<bool>,
    ) -> io::Result<Option<Event>> {
        let mut data = [0; 65_536];
        while poll(self)? {
            while let Some(frame) = self.pending.pop_front() {
                if let Some(event) = self.handle_frame(frame)? {
                    return Ok(Some(event));
                }
            }

            match self.stream.read(&mut data) {
                Ok(0) => return Ok(None),
                Ok(count) => self.pending.extend(self.reader.feed(&data[..count])),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    if self.stream.deadline_expired() {
                        return Err(error);
                    }
                    if self.last_keepalive.elapsed() > KEEPALIVE {
                        self.send(&jam_framing::PONG)?;
                        self.last_keepalive = Instant::now();
                    }
                }
                Err(error) => return Err(error),
            }
        }
        Ok(None)
    }

    fn handle_frame(&mut self, frame: Vec<u8>) -> io::Result<Option<Event>> {
        let [wire, offset, ..] = frame.as_slice() else {
            return Ok(None);
        };
        if *wire != jam_framing::CONTROL_WIRE {
            let Some(&crc) = self.groups.get(usize::from(*wire) - 1) else {
                return Ok(None);
            };
            return Ok(Some(Event::Message {
                crc,
                offset: *offset,
                body: frame[2..].to_vec(),
            }));
        }

        match *offset {
            jam_framing::ANNOUNCE => {
                let groups = jam_framing::parse_announcement(&frame)?;
                // Zero is reserved for controls. A later duplicate CRC wins outbound mapping.
                self.wire_of = groups
                    .iter()
                    .take(usize::from(u8::MAX))
                    .enumerate()
                    .map(|(index, &crc)| (crc, (index + 1) as u8))
                    .collect();
                self.groups = groups;
                self.send(&jam_framing::CONNECTED)?;
                Ok(Some(Event::Announced))
            }
            jam_framing::PING => {
                self.last_keepalive = Instant::now();
                self.send(&jam_framing::PONG)?;
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, TcpListener};
    use std::thread;

    #[test]
    fn negotiates_groups_before_dispatching_and_handles_reannouncement() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let channel = Channel {
                rx: Jam::new(&[1; 32]),
                tx: Jam::new(&[2; 32]),
                seq: 42,
            };
            let mut transport = LobbyTransport::new(stream, channel).unwrap();

            assert_eq!(transport.receive().unwrap(), Some(Event::Announced));
            assert_eq!(transport.groups(), [1, 2, 1]);
            assert_eq!(transport.wire_for(1), Some(3));
            assert_eq!(
                transport.receive().unwrap(),
                Some(Event::Message {
                    crc: 2,
                    offset: 7,
                    body: b"abc".to_vec(),
                })
            );
            assert_eq!(transport.receive().unwrap(), Some(Event::Announced));
            assert_eq!(transport.groups(), [4]);
            assert_eq!(transport.wire_for(2), None);
            assert_eq!(transport.wire_for(4), Some(1));
            assert_eq!(transport.receive().unwrap(), None);
        });

        let mut client = TcpStream::connect(address).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut tx = Jam::new(&[1; 32]);
        let mut outgoing = Vec::new();
        for frame in [
            b"\x02\x06ignored".as_slice(),
            b"\x00\x00\x03\x00\x00\x00\x01\x00\x00\x00\x02\x00\x00\x00\x01\x00\x00\x00",
            &jam_framing::PONG,
            b"\x02\x07abc",
            b"\x00\x00\x01\x00\x00\x00\x04\x00\x00\x00",
        ] {
            jam_framing::send_frame(&mut outgoing, &mut tx, frame).unwrap();
        }
        use std::io::Write;
        client.write_all(&outgoing).unwrap();
        let mut replies = [0; 15];
        client.read_exact(&mut replies).unwrap();
        let mut reader = FrameReader::new(Jam::new(&[2; 32]));
        assert_eq!(
            reader.feed(&replies),
            [
                jam_framing::CONNECTED,
                jam_framing::PONG,
                jam_framing::CONNECTED,
            ]
        );

        drop(client);
        server.join().unwrap();
    }
}

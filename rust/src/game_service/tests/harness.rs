use super::*;

pub const MATCH: MatchId = [5, 8];

pub fn local() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

pub fn player() -> Vec<MatchPlayer> {
    vec![MatchPlayer {
        name: "Protocol fixture".into(),
        team: 0,
        tournament: false,
        ranked: false,
    }]
}

pub fn fixture() -> Schemas {
    Schemas::from_json(
        r#"{
            "C77F6403": {
                "20300": [{"type":8,"off":1192,"size":8,"count":0,"array":false}],
                "20301": [], "20302": [], "20304": [],
                "20306": [
                    {"type":6,"off":120,"size":4,"count":0,"array":false},
                    {"type":8,"off":128,"size":8,"count":-1,"array":true}
                ]
            },
            "A7FBBD0C": {
                "21601": [], "21602": [],
                "21610": [
                    {"type":6,"off":120,"size":4,"count":0,"array":false},
                    {"type":8,"off":128,"size":8,"count":-1,"array":true}
                ]
            }
        }"#,
    )
    .unwrap()
}

pub struct Client {
    pub socket: ClientSocket,
    pub cipher: LinkCipher,
    pub connection: u32,
    pub next: u32,
    pub window: ReceiveWindow,
}

impl Client {
    pub fn new(address: SocketAddr, ticket: &Handoff) -> Self {
        let socket = ClientSocket::bind(local()).unwrap();
        socket.connect(address).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        Self {
            socket,
            cipher: LinkCipher::new(ticket.key_out, ticket.key_in),
            connection: ticket.conn,
            next: 0,
            window: ReceiveWindow::default(),
        }
    }

    pub fn send(&mut self, flags: u8, payload: Vec<u8>) {
        let packet = Packet {
            conn: self.connection,
            kind: if payload.is_empty() {
                KIND_CONTROL
            } else {
                KIND_FRAME
            },
            seq: self.next,
            ack: self.window.expected,
            ack_bits: self.window.bits,
            flags,
            payload,
        };
        self.next += 1;
        self.socket
            .send(&self.cipher.seal(&packet).unwrap())
            .unwrap();
    }

    #[track_caller]
    pub fn receive(&self) -> Packet {
        let mut bytes = [0; MAX_DATAGRAM];
        let count = self.socket.recv(&mut bytes).unwrap();
        let packet = self.cipher.open(&bytes[..count]).unwrap();
        assert_eq!(packet.conn, self.connection);
        packet
    }

    pub fn handshake(&mut self) {
        self.send(SYN, Vec::new());
        let response = self.receive();
        assert_eq!((response.kind, response.flags), (KIND_CONTROL, SYN | ACK));
        assert!(self.window.accept(response.seq));
        self.send(ACK, Vec::new());
    }
}

pub fn messages(schemas: &Schemas, packet: &Packet) -> Vec<crate::game_messages::ReliableMessage> {
    assert_eq!(packet.kind, KIND_FRAME);
    let mut reader = BitReader::new(&packet.payload);
    reader.var_a().unwrap();
    read_channel(&mut reader, schemas).unwrap().reliable
}

pub fn exercise_loading(schemas: Schemas) {
    let schemas = Arc::new(schemas);
    let mut server = GameService::bind(local(), Arc::clone(&schemas)).unwrap();
    let mut tickets = server
        .open_match(MATCH, GameMap::practice_range(), player())
        .unwrap();
    let ticket = tickets.pop().unwrap();
    assert!(server.handoff_pending(ticket.conn).unwrap());
    let mut client = Client::new(server.local_addr(), &ticket);
    client.handshake();
    assert!(!server.handoff_pending(ticket.conn).unwrap());

    let first = client.receive();
    let initial = messages(&schemas, &first);
    assert_eq!((initial[0].sequence, initial[0].message.id), (0, 20300));
    assert_eq!(
        initial[0].message.fields[&0x4a8],
        Value::Unsigned(PRACTICE_RANGE_MAP)
    );
    // Drop the first instance datagram, then ACK the following heartbeat.
    let heartbeat = client.receive();
    assert!(messages(&schemas, &heartbeat).is_empty());
    assert!(client.window.accept(heartbeat.seq));
    client.send(ACK, Vec::new());
    let until = Instant::now() + Duration::from_secs(2);
    let retry = loop {
        let packet = client.receive();
        if !messages(&schemas, &packet).is_empty() {
            break packet;
        }
        assert!(Instant::now() < until, "waiting for retransmitted instance");
    };
    assert_eq!(messages(&schemas, &retry), initial);
    assert!(client.window.accept(retry.seq));

    let loaded = encode(&schemas, 21602, &Fields::new()).unwrap();
    let ping = encode(
        &schemas,
        21610,
        &Fields::from([
            (0x78, Value::Unsigned(17)),
            (0x80, Value::Array(vec![Value::Unsigned(25)])),
        ]),
    )
    .unwrap();
    let mut payload = BitWriter::new();
    write_channel(&mut payload, &[(0, loaded)], &[ping]).unwrap();
    let start = Instant::now();
    client.send(ACK, payload.into_bytes());
    let mut received = Vec::new();
    while received.len() < 3 && start.elapsed() < Duration::from_secs(2) {
        let packet = client.receive();
        assert!(client.window.accept(packet.seq));
        received.extend(messages(&schemas, &packet));
        client.send(ACK, Vec::new());
    }
    assert_eq!(
        received
            .iter()
            .map(|message| (message.sequence, message.message.id))
            .collect::<Vec<_>>(),
        [(1, 20306), (2, 20302), (3, 20301)]
    );
    assert!(start.elapsed() >= Duration::from_millis(400));
    assert_eq!(received[0].message.fields[&0x78], Value::Unsigned(17));
    let Value::Array(stamps) = &received[0].message.fields[&0x80] else {
        panic!("expected ping timestamps");
    };
    assert_eq!(stamps.len(), 3);
    assert_eq!(stamps[0], Value::Unsigned(25));

    client.send(FIN | ACK, Vec::new());
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        let packet = client.receive();
        if packet.kind == KIND_CONTROL {
            assert_eq!(packet.flags, FIN | ACK);
            break;
        }
        assert!(Instant::now() < until, "waiting for FIN acknowledgement");
    }
    let address = server.local_addr();
    server.stop().unwrap();
    assert!(ClientSocket::bind(address).is_ok());
    assert_eq!(
        server
            .open_match(MATCH, GameMap::practice_range(), player())
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::BrokenPipe
    );
}

#[derive(Debug)]
pub struct WorldRecord {
    pub packet_frame: u32,
    pub entity: u32,
    pub operation: Option<u8>,
    /// Authored map index and whether the create overrides its baked transform.
    pub map_placement: Option<(u32, bool)>,
    pub definition: Option<u32>,
    pub create_position: Option<[f32; 3]>,
    pub create_rotation: Option<[f32; 4]>,
    pub create_scale: Option<[f32; 3]>,
    pub create_movement: Option<ReceivedMovement>,
    pub create_movement_frame: Option<u32>,
    pub create_filter: Option<u64>,
    pub pet_owner: Option<u32>,
    pub movement: bool,
    pub movement_frame: Option<u32>,
    pub movement_pose: Option<ReceivedMovement>,
    pub skin: Option<(u32, bool)>,
    pub script: Option<ReceivedChunk>,
    pub has_projectile_launch: bool,
    pub launched_projectiles: Vec<u32>,
    /// Projectile IDs paired with the absolute native ShotRecord frame.
    pub launched_projectile_frames: Vec<(u32,u32)>,
    pub projectile_release: Option<u32>,
    pub projectile_release_position: Option<[f32; 3]>,
    pub projectile_position: Option<(u32, [f32;3])>,
    pub projectile_velocity:Option<[f32;3]>,
    pub base_health: Option<f32>,
    pub total_health: Option<f32>,
    pub armour_pools: Vec<(u32, f32)>,
    pub possessed_body: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct ReceivedMovement {
    pub flags: u32,
    pub yaw: i32,
    pub pitch: i32,
    pub body_pitch: i32,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub throttles: [i8; 2],
    /// None means the movement record's own decoded clock.
    pub input_frame: Option<u32>,
    pub input_throttles: [i8; 2],
    /// The current production writer emits the native default for slot12.
    pub speed_scale: f32,
    /// Native movement-state +360/+364: parent entity and authored BoneGUID index.
    /// These fields change the frame in which position and orientation are read.
    pub parent: Option<(u32, u32)>,
}

fn read_movement_pose(r: &mut BitReader<'_>, flags: u32) -> ReceivedMovement {
    fn signed_axis(r: &mut BitReader<'_>, width: usize) -> i64 {
        if !r.bit().unwrap() { return 0; }
        assert_eq!(r.bits(3).unwrap(), 4);
        r.signed(width).unwrap()
    }
    fn delta(r: &mut BitReader<'_>, widths: &[usize]) {
        if !r.bit().unwrap() { return; }
        let width = widths.iter().copied().find(|_| r.bit().unwrap()).unwrap_or(32);
        r.advance(width).unwrap();
    }
    let throttle = |r: &mut BitReader<'_>| if r.bit().unwrap() {r.signed(8).unwrap() as i8} else {0};
    assert!(!r.bit().unwrap()); // timed override
    let pitch = signed_axis(r, 16) as i32;
    delta(r, &[4, 10]);
    assert!(!r.bit().unwrap()); // movement event
    delta(r, &[8, 10, 24]);
    assert!(!r.bit().unwrap(), "this receiver currently supports native default slot12 only");
    let speed_scale = 1.0;
    let historical_input = r.bit().unwrap();
    let input_frame = historical_input.then(|| {
        if r.bit().unwrap() {
            assert!(!r.bit().unwrap());
            r.bits(32).unwrap() as u32
        } else {
            crate::world::NO_INPUT
        }
    });
    if r.bit().unwrap() {
        assert!(!r.bit().unwrap());
        r.advance(32).unwrap();
    }
    let throttles = std::array::from_fn(|_| throttle(r));
    let input_throttles = if historical_input {
        std::array::from_fn(|_| throttle(r))
    } else {
        throttles
    };
    let yaw = signed_axis(r, 16) as i32;
    let body_pitch = signed_axis(r, 16) as i32;
    assert!(!r.bit().unwrap()); // roll
    let axis = |r: &mut BitReader<'_>| signed_axis(r, crate::world::MOVEMENT_AXIS_BITS) as f64 / crate::world::POSITION_UNITS;
    let position = std::array::from_fn(|_| axis(r));
    let velocity = if r.bit().unwrap() {std::array::from_fn(|_| axis(r))} else {[0.0; 3]};
    assert_eq!(r.bits(9).unwrap(), 0);
    let parent = r.bit().unwrap().then(|| {
        (r.bits(32).unwrap() as u32, r.bits(32).unwrap() as u32)
    });
    ReceivedMovement { flags, yaw, pitch, body_pitch, position, velocity, throttles,
        input_frame, input_throttles, speed_scale, parent }
}

fn read_created_movement(r: &mut BitReader<'_>) -> (u32, ReceivedMovement) {
    let mut flags = 0;
    if r.bit().unwrap() {
        for byte in 0..4 {
            if r.bit().unwrap() {
                flags |= (r.bits(8).unwrap() as u32) << (byte * 8);
            }
        }
    }
    assert!(!r.bit().unwrap());
    let frame_back = if r.bit().unwrap() {
        let width = if r.bit().unwrap() { 4 } else if r.bit().unwrap() { 10 } else { 32 };
        r.bits(width).unwrap() as u32
    } else { 0 };
    let pose = read_movement_pose(r, flags);
    for widths in [[8, 12, 17], [8, 10, 24], [8, 12, 17]] {
        if r.bit().unwrap() {
            let width = widths.into_iter().find(|_| r.bit().unwrap()).unwrap_or(32);
            r.advance(width).unwrap();
        }
    }
    assert!(!r.bit().unwrap());
    if r.bit().unwrap() {
        assert!(!r.bit().unwrap());
        assert!(r.bit().unwrap());
        r.f32().unwrap();
        assert!(!r.bit().unwrap());
    }
    (crate::world::CREATE_BASE.wrapping_sub(frame_back), pose)
}

#[derive(Eq, PartialEq)]
pub struct ReceivedChunk {
    pub first: u32,
    pub span: u32,
    pub width: usize,
    pub data: Vec<u8>,
    pub wire_width: usize,
    pub wire: Vec<u8>,
}

impl std::fmt::Debug for ReceivedChunk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReceivedChunk")
            .field("first", &self.first)
            .field("span", &self.span)
            .field("width", &self.width)
            .field("wire_width", &self.wire_width)
            .finish_non_exhaustive()
    }
}

#[test]
fn received_chunk_debug_redacts_bytes_without_changing_equality() {
    let chunk = ReceivedChunk {
        first: 2,
        span: 3,
        width: 8,
        data: vec![222],
        wire_width: 16,
        wire: vec![173, 239],
    };
    assert_eq!(
        format!("{chunk:?}"),
        "ReceivedChunk { first: 2, span: 3, width: 8, wire_width: 16, .. }"
    );
    let make = |data, wire| ReceivedChunk {
        first: 2,
        span: 3,
        width: 8,
        data: vec![data],
        wire_width: 16,
        wire: vec![wire, 239],
    };
    assert_eq!(chunk, make(222, 173));
    assert_ne!(chunk, make(221, 173));
    assert_ne!(chunk, make(222, 172));
}

impl ReceivedChunk {
    pub fn bits(&self) -> BitReader<'_> {
        BitReader::with_range(&self.data, 0, self.width).unwrap()
    }
}

impl WorldRecord {
    pub fn is_create(&self) -> bool {
        self.operation == Some(1)
    }
}

fn read_health_component(components: &mut BitReader<'_>, record: &mut WorldRecord) {
    components.align();
    assert_eq!(components.bits(8).unwrap(), 7);
    let mut fields = components.bits(56).unwrap();
    let mut total = 0.0;
    while fields != 0 {
        let field = fields.trailing_zeros();
        fields &= fields - 1;
        let pool_id = components.bits(32).unwrap() as u32;
        components.advance(32).unwrap(); // maximum
        let current = components.f32().unwrap();
        let kind = components.bits(32).unwrap();
        components.advance(32).unwrap(); // padding
        if kind == crate::vitals::PoolKind::Armour as u64 {
            record.armour_pools.push((pool_id, current));
        }
        if field == 0 {
            record.base_health = Some(current);
        }
        total += current;
    }
    record.total_health = Some(total);
}

fn read_projectile_launch(reader: &mut BitReader<'_>, entities: &mut Vec<u32>, frames:&mut Vec<(u32,u32)>) -> bool {
    if !reader.bit().unwrap() {
        return false;
    }
    let mut first = true;
    let mut last_frame=0u32;
    while reader.bit().unwrap() {
        let frame=if first {
            first = false;
            reader.var_b().unwrap()
        } else {
            let width = if !reader.bit().unwrap() {
                4
            } else if !reader.bit().unwrap() {
                8
            } else {
                32
            };
            last_frame.checked_add(reader.bits(width).unwrap() as u32).unwrap()
        };
        last_frame=frame;
        read_projectile_escape(reader, 4, 8);
        assert_eq!(reader.bits(2).unwrap(), 0); // no spread, volley form
        reader.w_u16().unwrap(); // instance
        reader.w_u16().unwrap(); // state
        reader.advance(6).unwrap(); // activation
        if !reader.bit().unwrap() {
            reader.w_u16().unwrap(); // volley count
        }
        reader.w_u16().unwrap(); // counter
        reader.advance(96 + 32).unwrap(); // origin and direction
        if reader.bit().unwrap() {
            let count = reader.w_u16().unwrap();
            assert_ne!(count, 0);
            let namespace = reader.bits(2).unwrap() as u32;
            let mut entity =
                0x8000_0000 | (namespace << 29) | read_projectile_escape(reader, 8, 16);
            entities.push(entity);
            frames.push((entity,frame));
            for _ in 1..count {
                entity = if reader.bit().unwrap() {
                    entity.checked_add(1)
                } else {
                    let negative = reader.bit().unwrap();
                    let step = read_projectile_escape(reader, 4, 8);
                    if negative {
                        entity.checked_sub(step)
                    } else {
                        entity.checked_add(step)
                    }
                }
                .unwrap();
                entities.push(entity);
                frames.push((entity,frame));
            }
        }
    }
    !first
}

fn read_projectile_escape(reader: &mut BitReader<'_>, short: usize, middle: usize) -> u32 {
    if !reader.bit().unwrap() {
        return reader.bits(short).unwrap() as u32;
    }
    let value = reader.bits(middle).unwrap() as u32;
    if value == (1 << middle) - 1 {
        reader.bits(32).unwrap() as u32
    } else {
        value
    }
}

pub fn world_records(schemas: &Schemas, packet: &Packet) -> Vec<WorldRecord> {
    let mut reader = BitReader::new(&packet.payload);
    let tick = reader.var_a().unwrap();
    read_channel(&mut reader, schemas).unwrap();
    reader.var_a().unwrap();
    assert_eq!(reader.bits(7).unwrap(), 0b010_0000);
    let count = reader.bits(7).unwrap();
    (0..count)
        .map(|_| {
            let mut record = WorldRecord {
                packet_frame: tick,
                entity: reader.entity_id().unwrap().unwrap(),
                operation: None,
                map_placement: None,
                definition: None,
                create_position: None,
                create_rotation: None,
                create_scale: None,
                create_movement: None,
                create_movement_frame: None,
                create_filter: None,
                pet_owner: None,
                movement: false,
                movement_frame: None,
                movement_pose: None,
                skin: None,
                script: None,
                has_projectile_launch: false,
                launched_projectiles: Vec::new(),
                launched_projectile_frames: Vec::new(),
                projectile_release: None,
                projectile_release_position: None,
                projectile_position: None,
                projectile_velocity:None,
                base_health: None,
                total_health: None,
                armour_pools: Vec::new(),
                possessed_body: None,
            };
            assert!(reader.bit().unwrap());
            if !reader.bit().unwrap() {
                return record;
            }
            if reader.bit().unwrap() {
                assert!(!reader.bit().unwrap());
                let mut wire = reader;
                let start = reader.position();
                let first = reader.w_u32().unwrap();
                let span = reader.w_var().unwrap();
                assert!(!reader.bit().unwrap());
                let width = reader.w_var().unwrap() as usize;
                let wire_width = reader.position() - start + width;
                record.script = Some(ReceivedChunk {
                    first,
                    span,
                    width,
                    data: reader.raw_bits(width).unwrap(),
                    wire_width,
                    wire: wire.raw_bits(wire_width).unwrap(),
                });
            }
            if !reader.bit().unwrap() {
                return record;
            }
            record.has_projectile_launch =
                read_projectile_launch(&mut reader, &mut record.launched_projectiles, &mut record.launched_projectile_frames);
            if reader.bit().unwrap() {
                assert_eq!(reader.var_b().unwrap(), u32::MAX);
                let frame_delta = reader.var_b().unwrap();
                assert_eq!(reader.bits(2).unwrap(), 0);
                // A release may carry the authoritative impact position or a
                // hidden sentinel for predicted projectiles.
                let point = std::array::from_fn(|_| reader.f32().unwrap());
                assert!(point.into_iter().all(f32::is_finite));
                if reader.bit().unwrap() {
                    let velocity=std::array::from_fn(|_|reader.f32().unwrap());
                    assert!(velocity.into_iter().all(f32::is_finite));
                    record.projectile_velocity=Some(velocity);
                }
                assert_eq!(reader.bits(4).unwrap(), 0);
                if reader.bit().unwrap() {
                    record.projectile_release = Some(frame_delta);
                    record.projectile_release_position = Some(point);
                    let count_width = if reader.bit().unwrap() {
                    4
                } else if reader.bit().unwrap() {
                    8
                } else {
                    32
                };
                    assert!(reader.bits(count_width).unwrap() > 0);
                } else {
                    record.projectile_position=Some((frame_delta.wrapping_sub(1),point));
                }
                assert_eq!(reader.bits(6).unwrap(), 0);
            }
            assert!(reader.bit().unwrap());
            record.movement = reader.bit().unwrap();
            if record.movement {
                let length = reader.bits(12).unwrap() as usize;
                let mut movement = reader;
                assert!(!movement.bit().unwrap()); // movement header
                let mut flags = 0;
                if movement.bit().unwrap() {
                    for byte in 0..4 {
                        if movement.bit().unwrap() {
                            flags |= (movement.bits(8).unwrap() as u32) << (byte * 8);
                        }
                    }
                }
                assert!(!movement.bit().unwrap()); // fixed-precision grid
                let frame_back = if movement.bit().unwrap() {
                    let width = if movement.bit().unwrap() {
                        4
                    } else if movement.bit().unwrap() {
                        10
                    } else {
                        32
                    };
                    movement.bits(width).unwrap() as u32
                } else {
                    0
                };
                record.movement_frame = Some(tick.checked_sub(frame_back).unwrap());
                record.movement_pose = Some(read_movement_pose(&mut movement, flags));
                reader.advance(length - 12).unwrap();
            }
            if reader.bit().unwrap() {
                let operation = reader.bits(2).unwrap() as u8;
                record.operation = Some(operation);
                if operation != 3 {
                    let length = reader.bits(14).unwrap() as usize;
                    let start = reader.position();
                    let map_placement = operation == 1 && reader.bit().unwrap();
                    if map_placement {
                        record.map_placement = Some((reader.bits(32).unwrap() as u32, reader.bit().unwrap()));
                    } else if operation == 1 {
                        record.definition = Some(reader.guid_index().unwrap());
                        let flags = reader.bits(8).unwrap() as u8;
                        if flags & crate::world::SKIN_THEME != 0 {
                            assert_ne!(flags & crate::world::WITH_SKIN, 0);
                            record.skin =
                                Some((reader.bits(32).unwrap() as u32, reader.bit().unwrap()));
                        }
                        if flags & crate::world::WITH_TRANSFORM != 0 {
                            record.create_position =
                                Some(std::array::from_fn(|_| reader.f32().unwrap()));
                            record.create_rotation = Some(std::array::from_fn(|_| reader.f32().unwrap()));
                        }
                        if flags & (crate::world::WITH_TRANSFORM | crate::world::WITH_SCALE) != 0 {
                            record.create_scale=Some(std::array::from_fn(|_|reader.f32().unwrap()));
                        }
                        if flags & crate::world::WITH_MOVEMENT != 0 {
                            let (frame, pose) = read_created_movement(&mut reader);
                            record.create_movement_frame = Some(frame);
                            record.create_movement = Some(pose);
                        }
                        {
                            let mut data = reader;
                            let mut count = data.bits(8).unwrap();
                            let mut first = if count != 0 { data.bits(8).unwrap() } else { 0 };
                            // Player and NPC bodies publish health before their filter.
                            if count != 0 && first == 51 {
                                read_health_component(&mut data, &mut record);
                                count -= 1;
                                if count != 0 { first = data.bits(8).unwrap(); }
                            }
                            if count != 0 && first == 26 {
                                data.align();
                                assert_eq!(data.bits(8).unwrap(), 1);
                                assert_eq!(data.bits(8).unwrap(), 1);
                                let present = data.bits(8).unwrap();
                                let mut filter = 0;
                                for byte in 0..8 {
                                    if present & (1 << byte) != 0 {
                                        filter |= data.bits(8).unwrap() << (byte * 8);
                                    }
                                }
                                record.create_filter = Some(filter);
                                for _ in 1..count {
                                    match data.bits(8).unwrap() {
                                        51 => read_health_component(&mut data, &mut record),
                                        72 => {
                                            data.align();
                                            assert_eq!(data.bits(8).unwrap(),1);
                                            assert_eq!(data.bits(8).unwrap(),1);
                                            record.pet_owner=Some(data.bits(32).unwrap() as u32);
                                        }
                                        _ => break,
                                    }
                                }
                            }
                        }
                    } else if operation == 2 {
                        let mut components = reader;
                        let mut count = components.bits(8).unwrap();
                        let mut index = if count != 0 {components.bits(8).unwrap()} else {0};
                        if count != 0 && index == 51 {
                            read_health_component(&mut components, &mut record);
                            count -= 1;
                            if count != 0 {index=components.bits(8).unwrap();}
                        }
                        if count != 0 && index == 26 {
                            components.align();
                            assert_eq!(components.bits(8).unwrap(),1);
                            assert_eq!(components.bits(8).unwrap(),1);
                            let present=components.bits(8).unwrap();let mut flags=0;
                            for byte in 0..8 {
                                if present&(1<<byte)!=0 {flags|=components.bits(8).unwrap()<<(byte*8);}
                            }
                            record.create_filter=Some(flags);
                        } else if count != 0 && index == 44 {
                            components.align();
                            if components.bits(8).unwrap() == 1
                                && (components.bits(8).unwrap() & 1) != 0
                            {
                                record.possessed_body = Some(components.bits(32).unwrap() as u32);
                            }
                        }
                    }
                    reader
                        .advance(length - (reader.position() - start))
                        .unwrap();
                }
                assert!(!reader.bit().unwrap());
            }
            record
        })
        .collect()
}

pub fn input_batch(first: u32, count: u8, yaw: i16) -> Vec<u8> {
    command_batch(first, count, yaw, 0, true)
}

pub fn command_batch(first: u32, count: u8, yaw: i16, buttons: u32, forward: bool) -> Vec<u8> {
    command_batch_with_pitch(first, count, yaw, 0, buttons, forward)
}

pub fn command_batch_with_pitch(
    first: u32,
    count: u8,
    yaw: i16,
    pitch: i16,
    buttons: u32,
    forward: bool,
) -> Vec<u8> {
    let mut input = BitWriter::new();
    input.bits(0, 24).unwrap(); // latency and key flags
    input.bits(u64::from(count), 8).unwrap();
    input.bits(u64::from(first), 32).unwrap();
    input.bit(forward); // new throttles
    if forward {
        input.bit(true); // compact throttle direction
        input.bit(true); // moving
        input.bits(2, 3).unwrap();
    }
    input.signed(i64::from(yaw), 16).unwrap();
    input.signed(i64::from(pitch), 16).unwrap();
    input.bits(u64::from(buttons), 24).unwrap();
    input.bits(0, 8).unwrap(); // action
    input.bits(0, 16).unwrap(); // extra
    for _ in 1..count {
        input.bit(false); // next consecutive frame
        input.bit(false); // no changed fields
    }
    let mut payload = BitWriter::new();
    write_channel(&mut payload, &[], &[]).unwrap();
    payload.bit(true);
    payload.bits(input.bit_len() as u64, 32).unwrap();
    payload.raw_bits(input.as_bytes(), input.bit_len()).unwrap();
    payload.into_bytes()
}

pub fn input_ack(schemas: &Schemas, packet: &Packet) -> u32 {
    let mut reader = BitReader::new(&packet.payload);
    reader.var_a().unwrap();
    read_channel(&mut reader, schemas).unwrap();
    reader.var_a().unwrap()
}


#[test]
fn world_records_reads_health_then_filter_and_later_filter_updates() {
    use crate::world::{Create,EntityUpdate,Operation};
    let entity=0xc000_1234;
    let created=EntityUpdate{entity,operation:Some(Operation::Create(Box::new(Create::new(
        0x0400_0000_0000_03cf,vec![crate::world::health(150.,200.,0.,0.),
            crate::match_scene::bot_filter_component(1,false).unwrap()])))),..Default::default()};
    let changed=EntityUpdate{entity,operation:Some(Operation::Update(vec![crate::world::health(0.,200.,0.,0.),
        crate::match_scene::bot_filter_component(1,true).unwrap()])),..Default::default()};
    let payload=crate::world::frame(1200,1199,&[],&[],&[&created,&changed]).unwrap();
    let schemas=Schemas::from_json("{}").unwrap();
    let records=world_records(&schemas,&Packet{payload,..Default::default()});
    assert_eq!(records.len(),2);
    assert_eq!(records[0].create_filter,Some(0x0100_0001));
    assert_eq!(records[0].total_health,Some(150.));
    assert_eq!(records[1].create_filter,Some(0x0100_0011));
    assert_eq!(records[1].total_health,Some(0.));
}


#[test]
fn world_records_preserve_native_launch_frames_and_all_delta_widths() {
    use crate::{projectile_wire::{self,ShotRecord},world::EntityUpdate};
    fn shot(frame:u32,entities:&[u32])->ShotRecord<'_> {
        ShotRecord{frame,instance:1,state:2,activation:3,ordinal:0,volleys:1,
            origin:[0.,1.,0.],direction:[0.,0.,1.],entities}
    }
    let ids=[0xa00c_0001,0xa00c_0002,0xa00c_0005,0xa00c_0009,0xa00c_000e];
    // Absolute1250, then deltas7 (4 bits),71 (8 bits),572 (32 bits).
    // Deliberately unsorted input also checks the writer's chronological order.
    let update=EntityUpdate{entity:0xc000_1001,ch2:Some(projectile_wire::shot_events(&[
        shot(1328,&ids[3..4]),shot(1250,&ids[..2]),shot(1900,&ids[4..]),shot(1257,&ids[2..3]),
    ]).unwrap()),..Default::default()};
    let payload=crate::world::frame(2000,1999,&[],&[],&[&update]).unwrap();
    let records=world_records(&Schemas::from_json("{}").unwrap(),&Packet{payload,..Default::default()});
    assert_eq!(records.len(),1);
    assert_eq!(records[0].packet_frame,2000);
    assert_eq!(records[0].launched_projectiles,ids);
    assert_eq!(records[0].launched_projectile_frames,[
        (ids[0],1250),(ids[1],1250),(ids[2],1257),(ids[3],1328),(ids[4],1900),
    ]);
}

#[test]
fn independently_pinned_movement_packets_decode_velocity_and_input_history() {
    // These literal synthetic packets come from the pinned Python reference.
    // This test must never call the Rust movement/frame writer to make its input.
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/native-movement-receiver-goldens-v1.json"
    )).unwrap();
    assert_eq!(fixture["evidence"], "independent-pinned-reference-bytes");
    let schemas = Schemas::from_json("{}").unwrap();
    for row in fixture["cases"].as_array().unwrap() {
        let hex = row["packet_hex"].as_str().unwrap();
        assert_eq!(hex.len()%2, 0);
        let payload = (0..hex.len()).step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i+2], 16).unwrap()).collect();
        let records = world_records(&schemas, &Packet { payload, ..Default::default() });
        assert_eq!(records.len(), 1);
        let record = &records[0];let expected = &row["expected"];
        assert_eq!(record.entity, expected["entity"].as_u64().unwrap() as u32);
        assert_eq!(record.packet_frame, expected["packet_frame"].as_u64().unwrap() as u32);
        assert_eq!(record.movement_frame, Some(expected["record_frame"].as_u64().unwrap() as u32));
        let pose = record.movement_pose.expect("literal packet must contain a movement record");
        let vector = |key: &str| serde_json::from_value::<[f64;3]>(expected[key].clone()).unwrap();
        assert_eq!(pose.position, vector("position"), "{} position", row["name"]);
        assert_eq!(pose.velocity, vector("velocity"), "{} velocity", row["name"]);
        assert_eq!(pose.flags, expected["flags"].as_u64().unwrap() as u32);
        assert_eq!(pose.yaw, expected["yaw"].as_i64().unwrap() as i32);
        assert_eq!(pose.pitch, expected["pitch"].as_i64().unwrap() as i32);
        assert_eq!(pose.body_pitch, expected["body_pitch"].as_i64().unwrap() as i32);
        assert_eq!(pose.throttles, serde_json::from_value::<[i8;2]>(expected["throttles"].clone()).unwrap());
        assert_eq!(pose.input_throttles, serde_json::from_value::<[i8;2]>(expected["input_throttles"].clone()).unwrap());
        assert_eq!(pose.input_frame, expected["input_frame"].as_u64().map(|n|n as u32));
        assert_eq!(pose.speed_scale, expected["speed_scale"].as_f64().unwrap() as f32);
    }
}

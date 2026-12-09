//! Wire-encoding tests for mover_correction and mover extracted to the root
//! crate so orpheus-physics stays decoupled from world/game_egress.

trait CorrectionUpdateExt {
    fn to_entity_update(&self) -> crate::world::EntityUpdate;
}

impl CorrectionUpdateExt for crate::mover_correction::Correction {
    fn to_entity_update(&self) -> crate::world::EntityUpdate {
        crate::world::EntityUpdate {
            entity: self.entity(),
            movement: Some(self.pose()),
            ..crate::world::EntityUpdate::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CorrectionUpdateExt;
    use crate::mover_correction::*;
    use crate::world::Movement;
    use crate::{
        bits::BitReader,
        game_egress::{FrameRecords, GameEgress, RecordSource, SendError},
        world::{EntityUpdate, MAX_ENTITY_RECORDS, NO_INPUT, Operation, movement_record},
    };
    use sha2::{Digest, Sha256};

    const ENTITY: u32 = 0xa000_0101;

    fn pose(frame: u32) -> Movement {
        Movement {
            position: [f64::from(frame) / 1024.0, 1.0, -2.0],
            frame: Some(frame),
            ..Movement::default()
        }
    }

    #[test]
    fn selects_one_newest_eligible_pose_after_create_ack() {
        let mut history = CorrectionHistory::new(ENTITY, 1);
        for frame in 7000..7010 {
            assert!(history.record(pose(frame)));
        }
        assert!(history.candidate(7005, false).is_none());
        assert!(history.candidate(6999, true).is_none());
        let first = history.candidate(7005, true).unwrap();
        assert_eq!(first.to_entity_update().movement, Some(pose(7005)));
        assert!(history.sent(&first));
        assert!(!history.sent(&first));
        assert!(history.candidate(7005, true).is_none());
        let next = history.candidate(7006, true).unwrap();
        assert_eq!(next.frame(), 7006);
        assert!(history.sent(&next));
        let latest = history.candidate(7020, true).unwrap();
        assert_eq!(latest.frame(), 7009);
        assert!(history.sent(&latest));
        assert!(history.candidate(7021, true).is_none());
    }

    #[test]
    fn preserves_the_python_correction_bytes_for_all_input_frame_encodings() {
        // `correction.movement(Snapshot(...))`, then `world.movement_record(..., 7010)`.
        for (input_frame, length, expected) in [
            (
                Some(NO_INPUT),
                448,
                "93062ff28740128476ab865a0845be78031fe954fe6643382270370eb6da1d42",
            ),
            (
                Some(7001),
                481,
                "608555899c859da761a3861c111bc78a572fc464e9432c659838b93a34220248",
            ),
            (
                None,
                429,
                "c906c01d81bc869fc93a6fbb87b64779fced1bcdb463b621050ac4aa90b2ce26",
            ),
        ] {
            let mut history = CorrectionHistory::new(ENTITY, 1);
            assert!(history.record(Movement {
                position: [3.125, 0.5, -3.75],
                velocity: [0.25, 0.75, -2.125],
                yaw: 12_000,
                body_pitch: 0,
                pitch: -3000,
                flags: 0x0400_0002,
                air_ticks: 11,
                gravity: 0.875,
                throttles: [3, -127],
                input_frame,
                input_throttles: [3, -127],
                frame: Some(7007),
                crouch_frame: Some(6999),
                spring: [-13, 27],
                spring_speed: 0.25,
                fall: -0.125,
            }));
            let correction = history.candidate(7010, true).unwrap().to_entity_update();
            assert_eq!(correction.entity, ENTITY);
            let record = movement_record(&correction.movement.unwrap(), Some(7010)).unwrap();
            assert_eq!(record.bit_len(), length);
            assert_eq!(format!("{:x}", Sha256::digest(record.as_bytes())), expected);
        }
    }

    #[test]
    fn retains_the_last_64_explicit_command_poses() {
        let mut history = CorrectionHistory::new(ENTITY, 1);
        assert!(!history.record(Movement::default()));
        for frame in 1000..1070 {
            assert!(history.record(pose(frame)));
        }
        assert!(!history.record(pose(1068)));
        assert!(!history.record(pose(1069)));
        assert!(history.candidate(1005, true).is_none());
        assert_eq!(history.candidate(1006, true).unwrap().frame(), 1006);
        assert_eq!(history.candidate(1080, true).unwrap().frame(), 1069);
    }

    #[test]
    fn caps_ack_while_waiting_for_the_first_pose_or_create() {
        let mut history = CorrectionHistory::new(ENTITY, 1);
        assert_eq!(history.command_ack(100, None, None), 100);
        history.record(pose(113));
        history.record(pose(179));
        assert!(history.candidate(140, false).is_none());
        assert_eq!(history.command_ack(107, Some(179), None), 109);
        assert_eq!(history.command_ack(140, Some(179), None), 115);
        let last = history.candidate(180, true).unwrap();
        assert_eq!(history.command_ack(180, Some(179), Some(&last)), 179);
        assert_eq!(history.corrected(), None);
    }

    #[test]
    fn stale_tokens_do_not_commit_or_change_the_ack() {
        let mut old = CorrectionHistory::new(ENTITY, 1);
        old.record(pose(125));
        let stale = old.candidate(130, true).unwrap();
        for (entity, generation) in [(ENTITY, 2), (ENTITY + 1, 1)] {
            let mut current = CorrectionHistory::new(entity, generation);
            current.record(pose(110));
            let valid = current.candidate(130, true).unwrap();
            assert!(current.sent(&valid));
            assert!(!current.sent(&stale));
            assert_eq!(current.corrected(), Some(110));
            // The correction at 110 has no newer usable pose at tick 130, so
            // the history no longer pins the ACK at it; while the packet is
            // still in flight the delivery layer's pending correction cap
            // (arrival tracked) keeps the wire ACK at 112.
            assert_eq!(current.command_ack(130, Some(129), None), 129);
            assert_eq!(current.command_ack(130, Some(129), Some(&stale)), 129);
        }
    }

    #[test]
    fn gap_inside_an_open_impulse_window_does_not_pin_the_ack_at_the_sent_correction() {
        // Issue #217 (Doomfist Uppercut edge bounce into Rocket Punch):
        // consecutive movement abilities open overlapping impulse windows.
        // When the client's command stream gaps inside such a window, no new
        // posed frames are recorded and no newer candidate exists. The last
        // sent correction must not keep capping the ACK at its own frame:
        // the client already applied it, and the pin rewinds it to the stale
        // bounce pose on every later packet (the reported rollback).
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../fixtures/behavior/owner-impulse-window-gap-ack-v1.json"
        ))
        .unwrap();
        assert_eq!(fixture["schema_version"], 1);
        assert_eq!(fixture["evidence"], "synthetic-rust");
        let input = &fixture["input"];
        let expected = &fixture["expected"];
        let impulse_frame = u32::try_from(input["impulse_frame"].as_u64().unwrap()).unwrap();
        let quanta = u32::try_from(input["frame_quanta_us"].as_u64().unwrap()).unwrap();
        let posed_frames = u32::try_from(input["posed_frames"].as_u64().unwrap()).unwrap();
        let gap_tick = u32::try_from(input["gap_tick"].as_u64().unwrap()).unwrap();
        let last_pose = impulse_frame + posed_frames - 1;
        let window: (u32, u32) = (
            u32::try_from(expected["impulse_window"][0].as_u64().unwrap()).unwrap(),
            u32::try_from(expected["impulse_window"][1].as_u64().unwrap()).unwrap(),
        );
        let tail = u32::try_from(input["window_tail_frames"].as_u64().unwrap()).unwrap();
        assert_eq!((window.1 - window.0, window.0), (tail, impulse_frame));

        let mut history = CorrectionHistory::new(ENTITY, 1);
        history.swept_motion(impulse_frame, quanta);
        assert_eq!(history.impulse_correction(), Some(window));
        for frame in impulse_frame..=last_pose {
            assert!(history.record(pose(frame)));
        }
        let correction = history
            .candidate_with_hero(last_pose, true, false)
            .unwrap();
        assert_eq!(
            correction.frame(),
            u32::try_from(expected["sent_correction_frame"].as_u64().unwrap()).unwrap()
        );
        assert!(history.sent(&correction));
        assert_eq!(history.impulse_correction(), Some(window));

        // The command stream gaps while the room tick keeps advancing far
        // past the delivered correction and its still-open window tail.
        assert!(history.candidate_with_hero(gap_tick, true, false).is_none());
        assert!(expected["gap_candidate"].is_null());
        assert_eq!(history.command_ack(gap_tick, None, None), gap_tick);
        assert_eq!(
            history.command_ack(gap_tick, Some(gap_tick), None),
            u32::try_from(expected["ack_after_gap"].as_u64().unwrap()).unwrap()
        );
    }

    #[test]
    fn selected_send_advances_ack_only_after_budget_and_transport_succeed() {
        let mut history = CorrectionHistory::new(ENTITY, 1);
        history.record(pose(100));
        assert!(history.sent(&history.candidate(100, true).unwrap()));
        for frame in 101..114 {
            history.record(pose(frame));
        }
        let own = history.candidate(107, true).unwrap();
        let movement = [own.to_entity_update()];
        let queued: Vec<_> = (0..MAX_ENTITY_RECORDS)
            .map(|index| EntityUpdate {
                entity: 0x8000_0001 + index as u32,
                operation: Some(Operation::Destroy),
                ..EntityUpdate::default()
            })
            .collect();
        fn candidates<'a>(
            queued: &'a [EntityUpdate],
            movements: &'a [EntityUpdate],
        ) -> FrameRecords<'a> {
            FrameRecords {
                tick: 107,
                queued,
                movements,
                owner_correction: true,
                reliable_only: false,
            }
        }
        let ack = |records: &[&EntityUpdate]| {
            let selected = records
                .iter()
                .any(|record| std::ptr::eq(*record, &movement[0]));
            history.command_ack(107, Some(113), selected.then_some(&own))
        };
        let decode_ack = |bytes: Vec<u8>| {
            let mut reader = BitReader::new(&bytes);
            assert_eq!(reader.var_a().unwrap(), 107);
            assert!(!reader.bit().unwrap()); // empty JAM channel
            reader.var_a().unwrap()
        };
        let mut egress = GameEgress::default();
        let crowded = egress
            .send_frame(
                candidates(&queued, &movement),
                ack,
                |_| (),
                |bytes| {
                    assert_eq!(decode_ack(bytes), 102);
                    Ok::<_, ()>(0)
                },
            )
            .unwrap();
        assert_eq!(crowded.records.len(), MAX_ENTITY_RECORDS);
        assert!(!crowded.records.contains(&RecordSource::Movement(0)));
        assert_eq!(history.corrected(), Some(100));

        let failed = egress.send_frame(
            candidates(&[], &movement),
            ack,
            |_| (),
            |bytes| {
                assert_eq!(decode_ack(bytes), 109);
                Err(())
            },
        );
        assert!(matches!(failed, Err(SendError::Transport(()))));
        assert_eq!(history.corrected(), Some(100));
        let sent = egress
            .send_frame(
                candidates(&[], &movement),
                ack,
                |_| (),
                |bytes| {
                    assert_eq!(decode_ack(bytes), 109);
                    Ok::<_, ()>(2)
                },
            )
            .unwrap();
        assert_eq!(sent.records, [RecordSource::Movement(0)]);
        assert!(history.sent(&own));
        assert_eq!(history.corrected(), Some(107));
        assert_eq!(history.command_ack(108, Some(113), None), 109);
    }

    #[test]
    fn candidate_defaults_hero_eligible_and_candidate_with_hero_gates_on_window() {
        let mut history = CorrectionHistory::new(ENTITY, 1);
        assert!(history.record(pose(10)));
        assert_eq!(history.candidate(10, true).map(|c| c.frame()), Some(10));
        assert!(history.candidate_with_hero(10, true, false).is_none());

        history.server_motion(10, 160_000);
        assert!(history.record(pose(11)));
        assert_eq!(
            history
                .candidate_with_hero(11, true, false)
                .map(|c| c.frame()),
            Some(11)
        );
    }

    #[test]
    fn server_motion_ignores_zero_frame_us_and_saturates_frame_bounds() {
        let mut history = CorrectionHistory::new(ENTITY, 1);
        history.server_motion(10, 0);
        assert_eq!(history.impulse_correction(), None);

        history.server_motion(u32::MAX, 16_000);
        assert_eq!(history.impulse_correction(), Some((u32::MAX, u32::MAX)));
    }

    #[test]
    fn swept_motion_includes_first_moved_pose_without_repeating_old_frames() {
        let mut history = CorrectionHistory::new(ENTITY, 1);
        assert!(history.record(pose(9)));
        history.swept_motion(10, 100_000);
        assert_eq!(history.impulse_correction(), Some((10, 12)));
        assert!(history.candidate_with_hero(9, true, false).is_none());

        assert!(history.record(pose(10)));
        assert!(history.candidate_with_hero(10, false, false).is_none());
        let moved = history.candidate_with_hero(10, true, false).unwrap();
        assert_eq!(moved.frame(), 10);
        assert!(history.sent(&moved));
        assert!(!history.sent(&moved));
        assert!(history.candidate_with_hero(9, true, false).is_none());
        assert!(history.candidate_with_hero(10, true, false).is_none());
        assert!(!history.record(pose(9)));
        assert!(!history.record(pose(10)));
        assert_eq!(history.impulse_correction(), Some((10, 12)));
    }

    #[test]
    fn swept_motion_window_expires_only_after_sending_its_bounded_tail() {
        let mut history = CorrectionHistory::new(ENTITY, 1);
        history.swept_motion(10, 100_000);
        for frame in 10..=13 {
            assert!(history.record(pose(frame)));
        }

        let before_tail = history.candidate_with_hero(11, true, false).unwrap();
        assert!(history.sent(&before_tail));
        assert_eq!(history.impulse_correction(), Some((10, 12)));

        let tail = history.candidate_with_hero(12, true, false).unwrap();
        assert_eq!(tail.frame(), 12);
        // Selecting a packet held back by budget or transport does not commit it.
        assert_eq!(history.corrected(), Some(11));
        assert_eq!(history.impulse_correction(), Some((10, 12)));
        assert_eq!(
            history
                .candidate_with_hero(12, true, false)
                .unwrap()
                .frame(),
            12
        );

        assert!(history.sent(&tail));
        assert_eq!(history.impulse_correction(), None);
        assert!(!history.sent(&tail));
        assert!(!history.sent(&before_tail));
        assert!(history.candidate_with_hero(13, true, false).is_none());
        assert_eq!(history.candidate(13, true).unwrap().frame(), 13);
    }

    #[test]
    fn swept_motion_preserves_zero_duration_saturation_and_existing_window_extension() {
        let mut history = CorrectionHistory::new(ENTITY, 1);
        history.swept_motion(10, 0);
        assert_eq!(history.impulse_correction(), None);

        history.server_motion(9, 100_000);
        history.swept_motion(12, 100_000);
        assert_eq!(history.impulse_correction(), Some((10, 14)));
        history.server_motion(14, 100_000);
        assert_eq!(history.impulse_correction(), Some((10, 17)));

        let mut overlapping = CorrectionHistory::new(ENTITY, 1);
        overlapping.server_motion(10, 100_000);
        assert_eq!(overlapping.impulse_correction(), Some((11, 13)));
        overlapping.server_motion(8, 100_000);
        assert_eq!(overlapping.impulse_correction(), Some((11, 13)));
        overlapping.swept_motion(10, 100_000);
        assert_eq!(overlapping.impulse_correction(), Some((10, 13)));
        assert!(overlapping.record(pose(10)));
        assert_eq!(
            overlapping
                .candidate_with_hero(10, true, false)
                .unwrap()
                .frame(),
            10
        );

        let mut saturated = CorrectionHistory::new(ENTITY, 1);
        saturated.swept_motion(u32::MAX, 16_000);
        assert_eq!(saturated.impulse_correction(), Some((u32::MAX, u32::MAX)));
    }
}

#[cfg(test)]
mod mover_wire_tests {
    use crate::{
        collision_cache::read_movement_cache,
        collision_scene::CollisionScene,
        commands::{CROUCH, Command, JUMP},
        contact_world::ContactWorld,
        mover::Mover,
        mover_modifiers::{Modifier, ModifierKey, Operation},
        mover_settings::MoverCatalog,
        world::movement_record,
    };
    use sha2::{Digest, Sha256};
    use std::{
        collections::{BTreeMap, BTreeSet},
        fs::{self, File},
        path::PathBuf,
        sync::Arc,
    };

    #[test]
    #[ignore = "requires a prepared 104319 Practice Range movement cache"]
    fn practice_range_player_movement_records_match_python() {
        let runtime = PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
        let cache =
            read_movement_cache(File::open(runtime.join("collision/0688.col")).unwrap()).unwrap();
        let ids = BTreeSet::new();
        let scene = CollisionScene::movement_probe(&cache, &ids).unwrap();
        let world = Arc::new(ContactWorld::from_movement_cache(cache, &ids).unwrap());
        let catalog_path = runtime.join("data/game_movers_174.json");
        let settings = MoverCatalog::load(&catalog_path).unwrap();
        let records: BTreeMap<String, serde_json::Value> =
            serde_json::from_slice(&fs::read(catalog_path).unwrap()).unwrap();
        let expected = match records.len() {
            // Combined Python cc620be includes normalized spring bounds.
            38 => Some("1db24f3d6b8bbda247fcf7db88134d4ad88c5b27b05453d3f7a777f97c4ee9fd"),
            41 => None,
            43 => Some("289ba18c0a1af9e621c4cc72d5e51a8acf45d1fb7a5806af7e866313c26c9e8e"),
            count => panic!("no Python reference vector for the {count}-mover replay"),
        };
        let sprint = BTreeMap::from([(
            ModifierKey {
                instance: 1,
                state: 1,
                slot: 0,
            },
            Modifier {
                index: 0,
                operation: Operation::Multiply,
                value: 1.5,
                priority: 0.0,
            },
        )]);
        let released = BTreeMap::new();
        let mut combined = Sha256::new();
        for (i, guid) in records.keys().enumerate() {
            let body = orpheus_core::parse_guid(guid).unwrap();
            let spawn = if i % 3 == 2 {
                [45.5, 2.5, 34.75]
            } else {
                [54.56507, 1.0, 42.14788]
            };
            let category = [0x08, 0x10, 0x18][i % 3];
            let mut mover = Mover::new(
                *settings.for_body(Some(body)),
                Arc::clone(&world),
                spawn,
                -31010,
                category,
            )
            .unwrap();
            let first = 4000 + i as u32 * 500;
            let mut digest = Sha256::new();
            let mut visited = 0;
            for n in 0..304 {
                if (20..24).contains(&n) || (80..118).contains(&n) || (210..278).contains(&n) {
                    continue;
                }
                let jump = (24..29).contains(&n) || (138..153).contains(&n);
                let crouch = (45..75).contains(&n) || (121..136).contains(&n);
                let command = Command {
                    frame: first + n,
                    forward: [127, -127, 58, 0][(n as usize / 16) % 4],
                    right: [0, 0, -127, 111][(n as usize / 20) % 4],
                    yaw: (n as i32 / 12) * 4096 - 31010,
                    pitch: (n as i32 % 28) * 2500 - 32000,
                    buttons: (u32::from(jump) * JUMP) | (u32::from(crouch) * CROUCH),
                    ..Command::default()
                };
                mover
                    .step(scene.triangles(), command, 0.016, |mover, pose| {
                        visited += 1;
                        let record = movement_record(&mover.pose(), Some(pose.frame + 2)).unwrap();
                        digest.update((record.bit_len() as u32).to_le_bytes());
                        digest.update(record.as_bytes());
                        let active = if (12..35).contains(&((pose.frame - first) % 72)) {
                            &sprint
                        } else {
                            &released
                        };
                        mover.track_modifiers(pose.frame, active);
                    })
                    .unwrap();
            }
            assert_eq!(visited, 236);
            combined.update(body.to_le_bytes());
            combined.update(digest.finalize());
        }
        if let Some(expected) = expected {
            assert_eq!(format!("{:x}", combined.finalize()), expected);
        }
    }
}

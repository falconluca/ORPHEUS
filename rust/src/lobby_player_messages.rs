//! The player's initial lobby messages and saved settings.

use std::{collections::BTreeMap, io};

use crate::{
    accounts::{Account, Profile, battle_tag, normalize_setting_entries, normalize_setting_key},
    catalog::{game_region_number, region_of},
    jam_codec::{
        Fields, Schemas,
        Value::{self, Array, Bool, Float32, Signed, Struct, Unsigned},
        id16,
    },
    lobby_login::Identity,
    lobby_transport::LobbyMessage,
    retail_templates::{LOBBY, restore_fields, restore_value, value_to_json},
};

pub const ENDORSEMENTS: u32 = 0x79bf_ddbe;
pub const PERMISSIONS: u32 = 0xbcd5_7a46;
pub const SOCIAL_OUT: u32 = 0x75d3_2ae2;

const SETTINGS_BLOCKS: [(u32, &str); 4] = [
    (22200, "+0x78"),
    (22201, "+0x108"),
    (22202, "+0x10D"),
    (22203, "+0x120"),
];
const SETTINGS_VALUES_MSG: u32 = 22204;
const UX_STATE_MSG: u32 = 22207;
const UX_STATES_REPLY: u32 = 20812;

const ACCOUNT_FEATURES: [u64; 8] = [
    0x0d80_0000_0000_55ed,
    0x0d80_0000_0000_55ee,
    0x0d80_0000_0000_55eb,
    0x0d80_0000_0000_55ec,
    0x0d80_0000_0000_55f9,
    0x0d80_0000_0000_56f2,
    0x0d80_0000_0000_56f3,
    0x0d80_0000_0000_948d,
];
const ACCOUNT_FEATURE_VALUE: u64 = 0xff00_0000_0000_0006;

const SAVED_SETTINGS: [&str; 5] = ["+0x78", "+0x108", "+0x10D", "+0x120", "+0x130"];

const ENDORSEMENT_CATEGORIES: [(u64, u64); 3] = [
    (0x0d80_0000_0000_3946, 40),
    (0x0d80_0000_0000_3945, 35),
    (0x0d80_0000_0000_3944, 25),
];

pub fn hello(profile: &Profile, identity: Identity) -> Fields {
    let account = identity.account();
    let tag = battle_tag(&profile.player_name, identity.account_lo);
    let session = identity.session.into_iter().map(Unsigned).collect();
    let game_region = u64::from(game_region_number(&profile.game_region));
    Fields::from([
        (0x78, Struct(account.clone())),
        (0x88, Struct(account)),
        (0x98, Struct(Fields::from([(0, Array(session))]))),
        (0xa8, Value::String(tag.clone())),
        (0xd0, Value::String(tag)),
        (
            0xf8,
            Value::String(region_of(&profile.region).country.into()),
        ),
        (0x120, Value::String(String::new())),
        (0x14c, Unsigned(game_region)),
        (0x150, Unsigned(game_region)),
    ])
}

pub fn record(profile: &Profile, identity: Identity, portrait_frame: u64, now: u64) -> Fields {
    let account = identity.account();
    Fields::from([
        (0x00, Struct(account.clone())),
        (0x10, Struct(account)),
        (0x20, Unsigned(profile.icon_guid)),
        (0x28, Unsigned(portrait_frame)),
        (0x30, Unsigned(now)),
        (0x38, Signed(profile.level)),
        (0x3c, Unsigned(1)),
        (
            0x40,
            Value::String(battle_tag(&profile.player_name, identity.account_lo)),
        ),
    ])
}

pub fn friend_card(profile: &Profile, identity: Identity, portrait_frame: u64, now: u64) -> Fields {
    Fields::from([
        (0x00, Struct(record(profile, identity, portrait_frame, now))),
        (0x68, Struct(endorsement(profile.endorsement_level))),
        (0x88, Struct(id16(0, 0))),
        (0x98, Unsigned(0)),
        (0xa0, Bool(false)),
        (0xa1, Bool(false)),
    ])
}

pub fn endorsement(level: i64) -> Fields {
    let counts = ENDORSEMENT_CATEGORIES
        .into_iter()
        .map(|(category, count)| {
            Struct(Fields::from([
                (0, Unsigned(category)),
                (8, Unsigned(count)),
            ]))
        })
        .collect();
    Fields::from([(0, Array(counts)), (0x18, Signed(level))])
}

pub fn summary(profile: &Profile, identity: Identity, portrait_frame: u64, now: u64) -> Fields {
    Fields::from([
        (0x78, Struct(identity.account())),
        (
            0x88,
            Struct(Fields::from([
                (0x00, Struct(record(profile, identity, portrait_frame, now))),
                (0x68, Struct(Fields::new())),
                (0x80, Struct(endorsement(profile.endorsement_level))),
                (0xa0, Array(Vec::new())),
                (0xb8, Value::Float64(0.0)),
                (0xc0, Array(Vec::new())),
                (0xd8, Array(Vec::new())),
            ])),
        ),
    ])
}

pub fn endorsements(profile: &Profile, identity: Identity, now: u64) -> [LobbyMessage; 3] {
    let level = endorsement(profile.endorsement_level);
    [
        (
            ENDORSEMENTS,
            52002,
            Fields::from([
                (0x78, Struct(identity.account())),
                (0x88, Struct(level.clone())),
                (0xa8, Signed(1)),
                (0xac, Float32(15.0)),
                (0xb0, Unsigned(1)),
                (0xb4, Unsigned(0)),
            ]),
        ),
        (
            ENDORSEMENTS,
            52005,
            Fields::from([
                (0x78, Struct(level)),
                (0x98, Signed(1)),
                (0x9c, Float32(15.0)),
                (0xa0, Unsigned(1)),
                (0xa4, Unsigned(0)),
                (0xa8, Unsigned(1)),
                (0xb0, Unsigned(now)),
                (0xb8, Unsigned(0)),
                (0xbc, Unsigned(0)),
            ]),
        ),
        (
            ENDORSEMENTS,
            52006,
            Fields::from([(0x78, Array(Vec::new()))]),
        ),
    ]
}

pub fn ux_states(profile: &Profile) -> io::Result<Fields> {
    let mut states = BTreeMap::from([(0u8, Unsigned(2)), (4, Unsigned(0))]);
    for (index, value) in &profile.ux_states {
        let index = index.trim().parse::<u8>().map_err(invalid)?;
        states.insert(index, restore_value(value.clone())?);
    }
    let states = states
        .into_iter()
        .map(|(index, value)| Struct(Fields::from([(0, value), (4, Unsigned(u64::from(index)))])))
        .collect();
    Ok(Fields::from([(0x78, Array(states))]))
}

pub fn settings(schemas: &Schemas, profile: &Profile) -> io::Result<Fields> {
    let saved = &profile.settings;
    let blocks = SAVED_SETTINGS
        .into_iter()
        .filter_map(|key| {
            saved
                .get(key)
                .filter(|value| !value.is_null())
                .map(|value| (key.into(), value.clone()))
        })
        .collect();
    let mut fields = schemas.empty(LOBBY, 20802).map_err(invalid)?;
    fields.extend(restore_fields(blocks)?);
    if !saved.contains_key("+0x10D") {
        let social = settings_block(&mut fields, 0x10d)?;
        social.insert(0, Bool(true)); // Party members may invite.
        social.insert(5, Unsigned(1)); // Receive whispers from anyone.
    }
    if !saved.contains_key("+0x108") {
        settings_block(&mut fields, 0x108)?.insert(4, Bool(true));
    }
    if saved.get("+0x120").is_none_or(serde_json::Value::is_null) {
        let gameplay = settings_block(&mut fields, 0x120)?;
        gameplay.insert(4, Bool(true)); // Kill feed display.
        gameplay.insert(7, Bool(true)); // Gameplay tips.
    }
    Ok(fields)
}

fn settings_block(fields: &mut Fields, offset: u32) -> io::Result<&mut Fields> {
    if let Some(Struct(block)) = fields.get_mut(&offset) {
        Ok(block)
    } else {
        Err(invalid(format!(
            "missing lobby settings block +0x{offset:X}"
        )))
    }
}

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

pub enum SettingsRequest {
    Block { field: &'static str, payload: Value },
    Values { entries: Vec<Value> },
}

impl SettingsRequest {
    /// Parse an incoming SOCIAL_OUT settings update (22200-22204).
    pub fn read((crc, id, fields): &LobbyMessage) -> Option<Self> {
        if *crc != SOCIAL_OUT {
            return None;
        }
        if let Some((_, field)) = SETTINGS_BLOCKS.iter().find(|(msg_id, _)| msg_id == id) {
            return Some(Self::Block {
                field,
                payload: fields.get(&0x78)?.clone(),
            });
        }
        if *id == SETTINGS_VALUES_MSG {
            let Array(entries) = fields.get(&0x78)? else {
                return None;
            };
            return Some(Self::Values {
                entries: entries.clone(),
            });
        }
        None
    }

    /// Persist a settings block (full replacement) or key-value delta (merge by +0x8).
    pub fn apply(&self, account: &Account) -> io::Result<()> {
        account.edit_profile(|profile| {
            match self {
                Self::Block { field, payload } => {
                    profile
                        .settings
                        .insert((*field).into(), value_to_json(payload)?);
                }
                Self::Values { entries } => {
                    let existing = match profile.settings.get("+0x130") {
                        Some(raw) if !raw.is_null() => normalize_setting_entries(raw)?,
                        _ => Vec::new(),
                    };
                    let incoming_json = serde_json::Value::Array(
                        entries
                            .iter()
                            .map(value_to_json)
                            .collect::<io::Result<Vec<_>>>()?,
                    );
                    let incoming = normalize_setting_entries(&incoming_json)?;
                    let mut merged: Vec<serde_json::Value> = Vec::new();
                    let mut index_by_key: BTreeMap<i32, usize> = BTreeMap::new();
                    for entry in existing.into_iter().chain(incoming) {
                        let key = normalize_setting_key(&entry["+0x8"])?;
                        if let Some(&idx) = index_by_key.get(&key) {
                            merged[idx] = entry;
                        } else {
                            index_by_key.insert(key, merged.len());
                            merged.push(entry);
                        }
                    }
                    profile
                        .settings
                        .insert("+0x130".into(), serde_json::Value::Array(merged));
                }
            }
            Ok(Some(()))
        })?;
        Ok(())
    }
}

/// Incoming SOCIAL_OUT UX state update (22207), e.g. dismissing the new-player
/// tutorial / Practice Range prompt ("don't ask again").
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UxStateRequest {
    pub index: u8,
    pub value: i32,
}

impl UxStateRequest {
    pub fn read((crc, id, fields): &LobbyMessage) -> Option<Self> {
        if (*crc, *id) != (SOCIAL_OUT, UX_STATE_MSG) {
            return None;
        }
        let index = match fields.get(&0x78)? {
            Unsigned(v) => u8::try_from(*v).ok()?,
            Signed(v) => u8::try_from(*v).ok()?,
            _ => return None,
        };
        let value = match fields.get(&0x7c)? {
            Signed(v) => i32::try_from(*v).ok()?,
            Unsigned(v) => i32::try_from(*v).ok()?,
            _ => return None,
        };
        Some(Self { index, value })
    }

    pub fn apply(&self, account: &Account) -> io::Result<LobbyMessage> {
        let updated = account.edit_profile(|profile| {
            profile
                .ux_states
                .insert(self.index.to_string(), serde_json::json!(self.value));
            Ok(Some(ux_states(profile)?))
        })?;
        let fields = updated.ok_or_else(|| invalid("missing UX state reply"))?;
        Ok((LOBBY, UX_STATES_REPLY, fields))
    }
}

pub fn features() -> Fields {
    let features = ACCOUNT_FEATURES
        .into_iter()
        .map(|feature| {
            Struct(Fields::from([
                (0x00, Unsigned(feature)),
                (0x08, Unsigned(0)),
                (0x10, Unsigned(ACCOUNT_FEATURE_VALUE)),
            ]))
        })
        .collect();
    Fields::from([(0x78, Struct(Fields::from([(0, Array(features))])))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retail_templates::IN_CONNECT;
    use serde_json::json;
    use sha2::{Digest, Sha256};

    #[test]
    fn hello_uses_account_session_nickname_and_region() {
        let profile = Profile {
            player_name: "Local".into(),
            region: "GB".into(),
            game_region: "europe".into(),
            ..Profile::default()
        };
        let identity = Identity::for_account(42);
        let fields = hello(&profile, identity);
        assert_eq!(fields[&0x78], Struct(identity.account()));
        assert_eq!(fields[&0x88], fields[&0x78]);
        assert_eq!(
            fields[&0x98],
            Struct(Fields::from([(0, Array(vec![Unsigned(42), Unsigned(1)]))]))
        );
        assert_eq!(fields[&0xa8], Value::String("Local#1042".into()));
        assert_eq!(fields[&0xf8], Value::String("GBR".into()));
        assert_eq!(fields[&0x14c], Unsigned(2));
        assert_eq!(fields[&0x150], Unsigned(2));
    }

    #[test]
    fn saved_settings_override_only_selected_blocks() {
        let schemas = Schemas::from_json(
            r#"{"1A9879A4":{"20802":[
                {"type":14,"off":264,"count":0,"array":false,"fields":[
                    {"type":0,"off":0,"count":0,"array":false},
                    {"type":0,"off":4,"count":0,"array":false}
                ]},
                {"type":14,"off":269,"count":0,"array":false,"fields":[
                    {"type":0,"off":0,"count":0,"array":false},
                    {"type":2,"off":5,"count":0,"array":false}
                ]},
                {"type":14,"off":288,"count":0,"array":false,"fields":[
                    {"type":0,"off":4,"count":0,"array":false},
                    {"type":0,"off":7,"count":0,"array":false}
                ]}
            ]}}"#,
        )
        .unwrap();
        let mut profile = Profile::default();
        let defaults = settings(&schemas, &profile).unwrap();
        let Value::Struct(social) = &defaults[&0x10d] else {
            panic!("missing social settings")
        };
        assert_eq!(social[&0], Bool(true));
        assert_eq!(social[&5], Unsigned(1));
        let Value::Struct(flags) = &defaults[&0x108] else {
            panic!("missing flags")
        };
        assert_eq!(flags[&4], Bool(true));

        profile
            .settings
            .insert("+0x10D".into(), json!({"+0x0": false, "+0x5": 2}));
        profile
            .settings
            .insert("ignore_me".into(), json!("not a protocol field"));
        let loaded = settings(&schemas, &profile).unwrap();
        assert_eq!(
            loaded[&0x10d],
            Struct(Fields::from([(0, Bool(false)), (5, Unsigned(2))]))
        );
        assert_eq!(loaded[&0x108], defaults[&0x108]);
    }

    #[test]
    fn saved_ux_values_replace_defaults_and_use_wire_index_order() {
        let mut profile = Profile::default();
        profile.ux_states.insert("10".into(), json!(-3));
        profile.ux_states.insert("0".into(), json!(9));
        profile.ux_states.insert("2".into(), json!(1));
        let fields = ux_states(&profile).unwrap();
        let Value::Array(values) = &fields[&0x78] else {
            panic!("missing UX array")
        };
        assert_eq!(
            values,
            &[
                Struct(Fields::from([(0, Unsigned(9)), (4, Unsigned(0))])),
                Struct(Fields::from([(0, Unsigned(1)), (4, Unsigned(2))])),
                Struct(Fields::from([(0, Unsigned(0)), (4, Unsigned(4))])),
                Struct(Fields::from([(0, Signed(-3)), (4, Unsigned(10))])),
            ]
        );
    }

    #[test]
    fn ux_state_request_persists_tutorial_dismissal_and_returns_updated_ux_states() {
        let dir = tempfile::tempdir().unwrap();
        let store =
            crate::accounts::Accounts::new(dir.path(), dir.path().join("template.json")).unwrap();
        let account = store.get("Tester").unwrap();
        let message = (
            SOCIAL_OUT,
            UX_STATE_MSG,
            Fields::from([(0x78, Unsigned(0)), (0x7c, Signed(1))]),
        );
        let request = UxStateRequest::read(&message).unwrap();
        assert_eq!(request, UxStateRequest { index: 0, value: 1 });
        let (crc, id, reply) = request.apply(&account).unwrap();
        assert_eq!((crc, id), (LOBBY, UX_STATES_REPLY));
        let Value::Array(values) = &reply[&0x78] else {
            panic!("missing UX array")
        };
        assert!(values.contains(&Struct(Fields::from([(0, Unsigned(1)), (4, Unsigned(0))]))));
        let reloaded = crate::accounts::Accounts::new(dir.path(), dir.path().join("template.json"))
            .unwrap()
            .get("Tester")
            .unwrap();
        assert_eq!(reloaded.profile().ux_states.get("0"), Some(&json!(1)));
    }

    #[test]
    #[ignore = "requires the separately prepared 104319 lobby schemas"]
    fn prepared_player_message_wire_bytes_match_python() {
        let root = std::env::var_os("ORPHEUS_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
        let schemas = Schemas::load(root.join("data/schemas_174.json")).unwrap();
        let digest = |messages: &[LobbyMessage]| {
            let mut hash = Sha256::new();
            for (crc, id, fields) in messages {
                let body = schemas.encode(*crc, *id, fields).unwrap();
                hash.update(crc.to_le_bytes());
                hash.update(id.to_le_bytes());
                hash.update(u32::try_from(body.len()).unwrap().to_le_bytes());
                hash.update(body);
            }
            format!("{:x}", hash.finalize())
        };
        let mut profile = Profile {
            player_name: "Parity".into(),
            region: "GB".into(),
            game_region: "europe".into(),
            level: 42,
            endorsement_level: 4,
            ..Profile::default()
        };
        let identity = Identity {
            session: [0x1122_3344, 1],
            ..Identity::for_account(0x1234_5678)
        };
        let now = 1_800_000_000;
        let frame = 0x0250_0000_0000_02aa;
        // The historical Python baseline used zeroed gameplay settings.
        profile
            .settings
            .insert("+0x120".into(), json!({"+0x4": false, "+0x7": false}));
        let mut messages = vec![
            (IN_CONNECT, 20500, hello(&profile, identity)),
            (
                IN_CONNECT,
                20502,
                Fields::from([(0x78, Struct(record(&profile, identity, frame, now)))]),
            ),
            (LOBBY, 20802, settings(&schemas, &profile).unwrap()),
            (LOBBY, 20812, ux_states(&profile).unwrap()),
            (PERMISSIONS, 55500, features()),
        ];
        messages.extend(endorsements(&profile, identity, now));
        assert_eq!(
            digest(&messages),
            "04a4bc2ade095867821fa2b2c35fa006c7a74424408aec7b73708817e76d3a55"
        );

        profile.settings = serde_json::from_value(json!({
            "+0x108": {"+0x0": true},
            "+0x10D": {"+0x0": false, "+0x5": 2},
            "+0x120": {"+0x4": false, "+0x7": false},
            "+0x130": [{"+0x0": u64::MAX, "+0x8": 0xe0b03a}]
        }))
        .unwrap();
        profile.ux_states = serde_json::from_value(json!({"7": -4, "0": 9})).unwrap();
        assert_eq!(
            digest(&[
                (LOBBY, 20802, settings(&schemas, &profile).unwrap()),
                (LOBBY, 20812, ux_states(&profile).unwrap()),
            ]),
            "c22c0478c94df785719930c95019a75754b75e82418d8e9a65a2fd2d1c9657a7"
        );
    }
}

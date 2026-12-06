//! Brief, scripted exchanges for the local General channel.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{
    accounts::Profile, collection::Collection, jam_codec::Value, lobby_login::Identity,
    lobby_player_messages as player,
};

use super::member;

const FIRST_LINE_SECONDS: (u32, u32) = (25, 40);
const REPLY_SECONDS: (u32, u32) = (15, 25);
const BETWEEN_EXCHANGES_SECONDS: (u32, u32) = (150, 240);
// Saved accounts use the 0x1 prefix. These IDs belong to the chat roster.
const CHAT_ACCOUNT_BASE: u32 = 0x2a00_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Speaker {
    NightBus,
    Clover,
    Westwind,
    Juniper,
    Greyfin,
    Kestrel,
    Rook,
    Meadow,
}

const SPEAKERS: [(&str, i64); 8] = [
    ("NightBus", 415),
    ("Clover", 182),
    ("Westwind", 624),
    ("Juniper", 269),
    ("Greyfin", 333),
    ("Kestrel", 538),
    ("Rook", 107),
    ("Meadow", 296),
];

use Speaker::{Clover, Greyfin, Juniper, Kestrel, Meadow, NightBus, Rook, Westwind};

const EXCHANGES: &[[(Speaker, &str); 2]] = &[
    [
        (NightBus, "man, i missed this menu music"),
        (Clover, "same. feels good to be back on ow1"),
    ],
    [
        (Westwind, "i forgot how much i missed 6v6"),
        (
            Juniper,
            "yeah, playing off another tank was always my favorite part",
        ),
    ],
    [
        (
            Greyfin,
            "just spent way too long looking through my old skins lol",
        ),
        (
            Meadow,
            "first thing i did too. some of those event skins still look great",
        ),
    ],
    [
        (Rook, "the old menu sounds are such a throwback"),
        (
            Kestrel,
            "right? that little click when you pick a hero took me back immediately",
        ),
    ],
    [
        (
            Clover,
            "i used to warm up in the range for like half an hour",
        ),
        (
            Greyfin,
            "same, just shooting bots and talking in chat. good times",
        ),
    ],
    [
        (
            Juniper,
            "this feels like opening my old game after school again",
        ),
        (
            NightBus,
            "yeah. i didn't realize how much i missed just hanging out here",
        ),
    ],
    [
        (Kestrel, "wild how fast the old muscle memory comes back"),
        (
            Westwind,
            "for real. the movement felt familiar as soon as i loaded in",
        ),
    ],
    [
        (
            Meadow,
            "anyone else remember spending more time in custom games than quick play?",
        ),
        (Rook, "that was basically my whole summer one year"),
    ],
    [
        (Westwind, "i could sit on this title screen for a while tbh"),
        (
            Meadow,
            "same. it's nice being back without feeling like i have to queue right away",
        ),
    ],
    [
        (
            NightBus,
            "i keep remembering little things i forgot about ow1",
        ),
        (
            Greyfin,
            "the old hero gallery did that to me. so many good memories in there",
        ),
    ],
    [
        (Juniper, "forgot how much i liked warming up with soldier"),
        (
            Rook,
            "yeah, a few minutes in the old range and i feel right at home",
        ),
    ],
    [
        (
            Kestrel,
            "ow1 feels good to come back to after all this time",
        ),
        (Clover, "it really does. i missed this more than i thought"),
    ],
];

pub(crate) fn members(collection: &Collection) -> Vec<Value> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    SPEAKERS
        .iter()
        .enumerate()
        .map(|(index, &(name, level))| {
            let profile = Profile {
                player_name: name.into(),
                level,
                ..Profile::default()
            };
            let identity = Identity::for_account(CHAT_ACCOUNT_BASE + index as u32);
            member(player::record(
                &profile,
                identity,
                collection.portrait_frame(&profile),
                now,
            ))
        })
        .collect()
}

pub(crate) struct Conversation {
    exchange: usize,
    has_audience: bool,
    next_start: Instant,
    reply_at: Option<Instant>,
}

impl Conversation {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            exchange: getrandom::u32().unwrap_or(0) as usize % EXCHANGES.len(),
            has_audience: false,
            next_start: now,
            reply_at: None,
        }
    }

    pub(crate) fn poll(
        &mut self,
        now: Instant,
        has_audience: bool,
    ) -> Option<(usize, &'static str)> {
        if !has_audience {
            if self.reply_at.is_some() {
                self.finish_exchange(now);
            }
            self.has_audience = false;
            return None;
        }
        if !self.has_audience {
            self.has_audience = true;
            self.next_start = self.next_start.max(now + delay(FIRST_LINE_SECONDS));
        }

        let [first, reply] = EXCHANGES[self.exchange];
        let (speaker, text) = match self.reply_at {
            Some(at) if now >= at => {
                self.finish_exchange(now);
                reply
            }
            None if now >= self.next_start => {
                self.reply_at = Some(now + delay(REPLY_SECONDS));
                first
            }
            _ => return None,
        };
        Some((speaker as usize, text))
    }

    fn finish_exchange(&mut self, now: Instant) {
        self.reply_at = None;
        self.next_start = now + delay(BETWEEN_EXCHANGES_SECONDS);
        self.exchange = (self.exchange + 1) % EXCHANGES.len();
    }
}

fn delay((min, max): (u32, u32)) -> Duration {
    let offset = getrandom::u32().unwrap_or(0) % (max - min + 1);
    Duration::from_secs(u64::from(min + offset))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambient_conversations_wait_for_audience_and_space_posts() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/behavior/lobby-ambient-chat-v1.json"
        ))
        .unwrap();
        let start = Instant::now();
        let mut chat = Conversation::new(start);
        let first_exchange = chat.exchange;
        let actual: Vec<_> = fixture["input"]["ticks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tick| {
                let seconds = tick["seconds"].as_u64().unwrap();
                let audience = tick["audience"].as_bool().unwrap();
                chat.poll(start + Duration::from_secs(seconds), audience)
                    .map(|(speaker, text)| (seconds, speaker, text))
            })
            .collect();
        let expected: Vec<_> = fixture["expected"]["posts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|post| {
                let seconds = post["seconds"].as_u64().unwrap();
                let offset = usize::try_from(post["exchange_offset"].as_u64().unwrap()).unwrap();
                let line = usize::try_from(post["line"].as_u64().unwrap()).unwrap();
                let (speaker, text) = EXCHANGES[(first_exchange + offset) % EXCHANGES.len()][line];
                (seconds, speaker as usize, text)
            })
            .collect();
        assert_eq!(actual, expected);
        assert!(EXCHANGES.iter().all(|[first, reply]| first.0 != reply.0));
        assert!(
            SPEAKERS
                .iter()
                .all(|(name, _)| !name.to_lowercase().contains("bot"))
        );
    }
}

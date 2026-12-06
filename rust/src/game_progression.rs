//! Live On-Fire scoring, TAB scoreboard & medals, end-of-match commendation cards,
//! XP/level progression, and career profile summary generation.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::{
    game_stats::{
        ALL_DAMAGE, BRONZE, CRITICAL_HITS, DAMAGE_BLOCKED_STATS, DEATHS, DEFENSIVE_ASSISTS,
        ELIMINATIONS, ENEMIES_FROZEN, ENEMIES_HACKED, ENEMIES_HOOKED, ENEMIES_SLEPT,
        ENEMIES_TRAPPED, FINAL_BLOWS_ALL, FINAL_BLOWS_HERO, FREEZE_ENEMIES_FROZEN, GOLD, HEALING,
        HERO_DAMAGE, KILL_STREAK_BEST_HERO, MELEE_KILLS, Medals, OBJECTIVE_KILLS, OBJECTIVE_TIME,
        OFFENSIVE_ASSISTS, PLAYERS_RESURRECTED, PLAYERS_TELEPORTED, PRIMARY_FIRE_ACCURACY,
        PVE_DAMAGE_DONE, PVE_DAMAGE_TAKEN, PlayerStats, RECON_ASSISTS, SCOPED_ACCURACY,
        SECONDARY_FIRE_ACCURACY, SELF_HEALING, SILVER, SNOWBALL_ACCURACY,
        SNOWBALL_KILL_STREAK_BEST, SNOWBALL_SHOTS_FIRED, SOLO_KILLS_ALL, StatsCatalog,
        TURRETS_DESTROYED, UNSCOPED_ACCURACY, WEAPON_ACCURACY, on_fire_component, with_on_fire,
    },
    world::{EntityUpdate, Operation},
};

pub const MULTIKILL_WINDOW_SECS: f64 = 3.0;

pub const ON_FIRE_THRESHOLD: f32 = 250.0;
pub const ON_FIRE_EXIT_THRESHOLD: f32 = 200.0;
pub const ON_FIRE_MAX_SCORE: f32 = 350.0;
pub const ON_FIRE_DECAY_PER_SEC: f32 = 5.0;
pub const ON_FIRE_IDLE_DELAY_SECS: f64 = 3.0;
pub const ASSIST_WINDOW_SECS: f64 = 5.0;
pub const XP_PER_LEVEL: u64 = 20_000;

/// Retail 1.74 (`00000000003F.054`) On-Fire score popup label GUIDs (`25007` -> `0x0240000000000F72`).
pub const SCORE_LABEL_ELIMINATION: u64 = 0x0de0_0000_0000_1c55;
pub const SCORE_LABEL_PET_ELIMINATION: u64 = 0x0de0_0000_0000_1c58;
pub const SCORE_LABEL_PAYLOAD: u64 = 0x0de0_0000_0000_1c59;
pub const SCORE_LABEL_CAPTURE_POINT: u64 = 0x0de0_0000_0000_1c5a;
pub const SCORE_LABEL_HEAL: u64 = 0x0de0_0000_0000_1c5b;
pub const SCORE_LABEL_RESURRECTION: u64 = 0x0de0_0000_0000_1c5c;
pub const SCORE_LABEL_BLOCKING: u64 = 0x0de0_0000_0000_1c5d;
pub const SCORE_LABEL_RECON: u64 = 0x0de0_0000_0000_1c5e;
pub const SCORE_LABEL_ULTIMATE_SHUTDOWN: u64 = 0x0de0_0000_0000_4aa5;
pub const SCORE_LABEL_ENEMY_TRAPPED: u64 = 0x0de0_0000_0000_4aa6;
pub const SCORE_LABEL_ENEMY_FROZEN: u64 = 0x0de0_0000_0000_4aa7;
pub const SCORE_LABEL_ENEMY_SLEPT: u64 = 0x0de0_0000_0000_4aa8;
pub const SCORE_LABEL_ENEMY_STUNNED: u64 = 0x0de0_0000_0000_4aa9;
pub const SCORE_LABEL_HEALTH_RECALLED: u64 = 0x0de0_0000_0000_4aae;
pub const SCORE_LABEL_DAMAGE_REFLECTED: u64 = 0x0de0_0000_0000_4aaf;
pub const SCORE_LABEL_ENEMY_HOOKED: u64 = 0x0de0_0000_0000_4ab1;
pub const SCORE_LABEL_ARMOR: u64 = 0x0de0_0000_0000_4ab5;
pub const SCORE_LABEL_SHIELDS: u64 = 0x0de0_0000_0000_4ab6;
pub const SCORE_LABEL_PLAYER_TELEPORTED: u64 = 0x0de0_0000_0000_4ab7;
pub const SCORE_LABEL_ASSIST: u64 = 0x0de0_0000_0000_4abd;
pub const SCORE_LABEL_OBJECTIVE_DEFENSE: u64 = 0x0de0_0000_0000_4ac9;
pub const SCORE_LABEL_PET_ASSIST: u64 = 0x0de0_0000_0000_4bdd;
pub const SCORE_LABEL_ENEMY_HACKED: u64 = 0x0de0_0000_0000_516d;
/// Alias for capture-point objective score popup label.
pub const SCORE_LABEL_OBJECTIVE: u64 = SCORE_LABEL_CAPTURE_POINT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScorePopupEvent {
    pub owner: u32,
    pub score: u16,
    pub label: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EliminationAward {
    pub owner: u32,
    pub fire: u8,
    pub is_assist: bool,
    pub ignited: bool,
}

#[derive(Clone, Debug, Default)]
struct PopupBucket {
    pending: f32,
    last_emit_secs: f64,
}

impl PopupBucket {
    fn accumulate(
        &mut self,
        points: f32,
        min_score: f32,
        cooldown_secs: f64,
        now_secs: f64,
    ) -> Option<u16> {
        if !points.is_finite() || points <= 0.0 {
            return None;
        }
        self.pending += points;
        if self.pending >= min_score && now_secs - self.last_emit_secs >= cooldown_secs {
            let emit = self.pending.floor().clamp(1.0, f32::from(u16::MAX)) as u16;
            self.pending = (self.pending - f32::from(emit)).max(0.0);
            self.last_emit_secs = now_secs;
            return Some(emit);
        }
        None
    }
}

#[derive(Clone, Debug)]
pub struct OnFireState {
    pub score: f32,
    pub threshold: f32,
    pub on_fire: bool,
    pub last_gain_secs: f64,
    pub total_on_fire_secs: f64,
    pub last_published_score: f32,
    pub last_published_on_fire: bool,
}

impl Default for OnFireState {
    fn default() -> Self {
        Self {
            score: 0.0,
            threshold: ON_FIRE_THRESHOLD,
            on_fire: false,
            last_gain_secs: 0.0,
            total_on_fire_secs: 0.0,
            last_published_score: 0.0,
            last_published_on_fire: false,
        }
    }
}

impl OnFireState {
    /// Add fire points and return `true` if the player just transitioned into On-Fire.
    pub fn add_score(&mut self, points: f32, now_secs: f64) -> bool {
        if !points.is_finite() || points <= 0.0 {
            return false;
        }
        let was_on_fire = self.on_fire;
        self.score = (self.score + points).min(ON_FIRE_MAX_SCORE);
        self.last_gain_secs = now_secs;
        if self.score >= self.threshold {
            self.on_fire = true;
        }
        !was_on_fire && self.on_fire
    }

    /// Decay idle fire score and return `true` if the HUD meter or flame flag needs publishing.
    pub fn tick(&mut self, dt_secs: f64, now_secs: f64) -> bool {
        if dt_secs <= 0.0 || !dt_secs.is_finite() {
            return false;
        }
        if self.on_fire {
            self.total_on_fire_secs += dt_secs;
        }
        if self.score > 0.0 && now_secs - self.last_gain_secs >= ON_FIRE_IDLE_DELAY_SECS {
            self.score = (self.score - ON_FIRE_DECAY_PER_SEC * dt_secs as f32).max(0.0);
            if self.on_fire && self.score < ON_FIRE_EXIT_THRESHOLD {
                self.on_fire = false;
            }
        }
        self.on_fire != self.last_published_on_fire
            || (self.score - self.last_published_score).abs() >= 1.0
            || (self.score == 0.0 && self.last_published_score > 0.0)
    }

    pub fn mark_published(&mut self) {
        self.last_published_score = self.score;
        self.last_published_on_fire = self.on_fire;
    }
}

/// Per-hero combat & time deltas accumulated during a match (split cleanly on hero switches).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeroCareerDelta {
    pub time_played_secs: f64,
    pub eliminations: u64,
    pub deaths: u64,
    pub hero_damage: f64,
    pub all_damage: f64,
    pub barrier_damage: f64,
    pub damage_taken: f64,
    pub healing: f64,
    pub self_healing: f64,
    pub damage_blocked: f64,
    pub objective_kills: u64,
    pub objective_time_secs: f64,
    pub final_blows: u64,
    pub solo_kills: u64,
    pub critical_hits: u64,
    pub critical_hit_kills: u64,
    pub defensive_assists: u64,
    pub offensive_assists: u64,
    pub environmental_kills: u64,
    pub melee_final_blows: u64,
    pub turrets_destroyed: u64,
    pub shots_fired: u64,
    pub shots_hit: u64,
    pub time_on_fire_secs: f64,
    pub kill_streak_best: u64,
    pub multikill_best: u64,
    pub multikills: u64,
    pub most_elims_in_life: u64,
    pub most_hero_damage_in_life: f64,
    /// Additional hero-specific retail `062` stat counters (e.g. resurrections, hooks, traps).
    pub custom_stats: BTreeMap<u64, f64>,
}

impl HeroCareerDelta {
    pub fn weapon_accuracy(&self) -> f64 {
        if self.shots_fired == 0 {
            0.0
        } else {
            (self.shots_hit as f64 / self.shots_fired as f64).clamp(0.0, 1.0)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.time_played_secs <= 0.0
            && self.eliminations == 0
            && self.deaths == 0
            && self.hero_damage <= 0.0
            && self.all_damage <= 0.0
            && self.healing <= 0.0
            && self.damage_blocked <= 0.0
            && self.damage_taken <= 0.0
            && self.shots_fired == 0
            && self.custom_stats.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct TrackedPlayerBoard {
    pub owner: u32,
    pub team: u8,
    pub hero: u64,
    pub name: String,
    pub stats: PlayerStats,
    pub on_fire: OnFireState,
    pub final_blows: u32,
    pub solo_kills: u32,
    pub critical_hits: u32,
    pub critical_hit_kills: u32,
    pub defensive_assists: u32,
    pub offensive_assists: u32,
    pub environmental_kills: u32,
    pub melee_final_blows: u32,
    pub turrets_destroyed: u32,
    pub shots_fired: u32,
    pub shots_hit: u32,
    pub current_kill_streak: u32,
    pub best_kill_streak: u32,
    pub current_life_elims: u32,
    pub most_elims_in_life: u32,
    pub current_life_hero_damage: f64,
    pub most_hero_damage_in_life: f64,
    pub last_elim_secs: Option<f64>,
    pub recent_multikill_count: u32,
    pub best_multikill: u32,
    pub multikills: u32,
    pub damage_taken: f64,
    pub all_damage: f64,
    pub barrier_damage: f64,
    pub damage_blocked: f64,
    pub self_healing: f64,
    pub active_hero_since: Option<f64>,
    pub per_hero: BTreeMap<u64, HeroCareerDelta>,
    pub career_flushed: bool,
    pub dirty: bool,
    pub last_publish_tick: u32,
    popup_buckets: HashMap<u64, PopupBucket>,
}

impl TrackedPlayerBoard {
    pub fn new(owner: u32, team: u8, hero: u64, name: String) -> Self {
        Self {
            owner,
            team,
            hero,
            name,
            stats: PlayerStats::default(),
            on_fire: OnFireState::default(),
            final_blows: 0,
            solo_kills: 0,
            critical_hits: 0,
            critical_hit_kills: 0,
            defensive_assists: 0,
            offensive_assists: 0,
            environmental_kills: 0,
            melee_final_blows: 0,
            turrets_destroyed: 0,
            shots_fired: 0,
            shots_hit: 0,
            current_kill_streak: 0,
            best_kill_streak: 0,
            current_life_elims: 0,
            most_elims_in_life: 0,
            current_life_hero_damage: 0.0,
            most_hero_damage_in_life: 0.0,
            last_elim_secs: None,
            recent_multikill_count: 0,
            best_multikill: 0,
            multikills: 0,
            damage_taken: 0.0,
            all_damage: 0.0,
            barrier_damage: 0.0,
            damage_blocked: 0.0,
            self_healing: 0.0,
            active_hero_since: None,
            per_hero: BTreeMap::new(),
            career_flushed: false,
            dirty: true,
            last_publish_tick: 0,
            popup_buckets: HashMap::new(),
        }
    }

    fn active_hero_mut(&mut self) -> Option<&mut HeroCareerDelta> {
        if self.hero == 0 {
            None
        } else {
            Some(self.per_hero.entry(self.hero).or_default())
        }
    }

    fn flush_active_hero_time(&mut self, now_secs: f64) {
        if self.hero != 0 {
            if let Some(since) = self.active_hero_since {
                let dt = (now_secs - since).max(0.0);
                if dt > 0.0 && dt.is_finite() {
                    self.per_hero.entry(self.hero).or_default().time_played_secs += dt;
                }
            }
            self.active_hero_since = Some(now_secs);
        }
    }

    fn update_accuracy_stats(&mut self) {
        if self.shots_fired == 0 {
            return;
        }
        let ratio = (f64::from(self.shots_hit) / f64::from(self.shots_fired)).clamp(0.0, 1.0);
        for stat in [
            WEAPON_ACCURACY,
            PRIMARY_FIRE_ACCURACY,
            SECONDARY_FIRE_ACCURACY,
            SCOPED_ACCURACY,
            UNSCOPED_ACCURACY,
            SNOWBALL_ACCURACY,
        ] {
            self.stats.set(stat, ratio);
        }
        self.stats
            .set(SNOWBALL_SHOTS_FIRED, f64::from(self.shots_fired));
    }

    fn snapshot_per_hero(&self, now_secs: f64) -> BTreeMap<u64, HeroCareerDelta> {
        let mut out = self.per_hero.clone();
        if self.hero != 0 {
            let entry = out.entry(self.hero).or_default();
            if let Some(since) = self.active_hero_since {
                let dt = (now_secs - since).max(0.0);
                if dt > 0.0 && dt.is_finite() {
                    entry.time_played_secs += dt;
                }
            }
            entry.most_elims_in_life = entry
                .most_elims_in_life
                .max(u64::from(self.current_life_elims));
            entry.most_hero_damage_in_life = entry
                .most_hero_damage_in_life
                .max(self.current_life_hero_damage);
        }
        out.retain(|_, delta| !delta.is_empty());
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommendationCard {
    pub card_id: usize,
    pub owner: u32,
    pub player_name: String,
    pub hero: u64,
    pub category: &'static str,
    pub stat_guid: u64,
    pub value: f64,
    pub votes: u32,
}

impl CommendationCard {
    pub fn epic(&self) -> bool {
        self.votes >= 5
    }

    pub fn legendary(&self) -> bool {
        self.votes >= 10
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchXpBreakdown {
    pub time_played_xp: u64,
    pub match_finish_xp: u64,
    pub win_bonus_xp: u64,
    pub medal_bonus_xp: u64,
    pub consecutive_match_xp: u64,
    pub total_xp: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CareerMatchRecord {
    pub mode_name: String,
    pub mode_guid: u64,
    /// `true` when the match completed normally (awards games played/won, medals, XP);
    /// `false` on mid-match or training-room departure (persists per-hero time & combat stats only).
    pub completed: bool,
    pub won: bool,
    pub card_awarded: bool,
    pub duration_secs: f64,
    pub eliminations: u64,
    pub deaths: u64,
    pub hero_damage: u64,
    pub all_damage: u64,
    pub barrier_damage: u64,
    pub damage_taken: u64,
    pub healing: u64,
    pub self_healing: u64,
    pub damage_blocked: u64,
    pub objective_kills: u64,
    pub objective_time_secs: u64,
    pub final_blows: u64,
    pub solo_kills: u64,
    pub critical_hits: u64,
    pub critical_hit_kills: u64,
    pub defensive_assists: u64,
    pub offensive_assists: u64,
    pub environmental_kills: u64,
    pub melee_final_blows: u64,
    pub turrets_destroyed: u64,
    pub shots_fired: u64,
    pub shots_hit: u64,
    pub time_on_fire_secs: f64,
    pub kill_streak_best: u64,
    pub multikill_best: u64,
    pub multikills: u64,
    pub most_elims_in_life: u64,
    pub most_hero_damage_in_life: u64,
    pub gold_medals: u32,
    pub silver_medals: u32,
    pub bronze_medals: u32,
    pub per_hero: BTreeMap<u64, HeroCareerDelta>,
    pub xp: MatchXpBreakdown,
}

pub type BoardUpdateList = Vec<(u32, EntityUpdate)>;

#[derive(Default)]
pub struct MatchScoreboard {
    players: BTreeMap<u32, TrackedPlayerBoard>,
    cards: Vec<CommendationCard>,
    card_voters: HashMap<u32, usize>,
    /// Tracks `(victim_wire -> (attacker_owner -> recent_damage_sum))` for elimination share.
    damage_credit: HashMap<u32, HashMap<u32, f64>>,
    /// Tracks `(victim_wire -> (attacker_owner -> last_debuff_secs))` for offensive assists.
    offensive_assists: HashMap<u32, HashMap<u32, f64>>,
    /// Tracks `(ally_owner -> (supporter_owner -> last_support_secs))` for defensive assists.
    defensive_assists: HashMap<u32, HashMap<u32, f64>>,
    pending_popups: Vec<ScorePopupEvent>,
    match_start_secs: Option<f64>,
}

impl MatchScoreboard {
    pub fn register_player(
        &mut self,
        owner: u32,
        team: u8,
        hero: u64,
        name: String,
        now_secs: f64,
    ) {
        self.match_start_secs.get_or_insert(now_secs);
        let entry = self
            .players
            .entry(owner)
            .or_insert_with(|| TrackedPlayerBoard::new(owner, team, hero, name.clone()));
        entry.team = team;
        if hero != 0 {
            if entry.hero != 0 && entry.hero != hero {
                entry.flush_active_hero_time(now_secs);
                entry.hero = hero;
                entry.active_hero_since = Some(now_secs);
                entry.per_hero.entry(hero).or_default();
            } else {
                entry.hero = hero;
                entry.active_hero_since.get_or_insert(now_secs);
                entry.per_hero.entry(hero).or_default();
            }
        }
        if !name.is_empty() {
            entry.name = name;
        }
        entry.dirty = true;
    }

    pub fn record_shot_fired(&mut self, owner: u32, now_secs: f64) {
        self.match_start_secs.get_or_insert(now_secs);
        if let Some(board) = self.players.get_mut(&owner) {
            board.shots_fired = board.shots_fired.saturating_add(1);
            if let Some(hero) = board.active_hero_mut() {
                hero.shots_fired = hero.shots_fired.saturating_add(1);
            }
            board.update_accuracy_stats();
            board.dirty = true;
        }
    }

    pub fn record_shot_hit(&mut self, owner: u32, now_secs: f64) {
        self.match_start_secs.get_or_insert(now_secs);
        if let Some(board) = self.players.get_mut(&owner) {
            board.shots_hit = board
                .shots_hit
                .saturating_add(1)
                .min(board.shots_fired.max(1));
            if let Some(hero) = board.active_hero_mut() {
                hero.shots_hit = hero
                    .shots_hit
                    .saturating_add(1)
                    .min(hero.shots_fired.max(1));
            }
            board.update_accuracy_stats();
            board.dirty = true;
        }
    }

    pub fn record_barrier_damage(&mut self, attacker_owner: u32, amount: f64, now_secs: f64) {
        if !amount.is_finite() || amount <= 0.0 {
            return;
        }
        self.match_start_secs.get_or_insert(now_secs);
        if let Some(board) = self.players.get_mut(&attacker_owner) {
            board.barrier_damage += amount;
            board.all_damage += amount;
            board.stats.add(ALL_DAMAGE, amount);
            board.stats.add(PVE_DAMAGE_DONE, amount);
            if let Some(hero) = board.active_hero_mut() {
                hero.barrier_damage += amount;
                hero.all_damage += amount;
            }
            board.dirty = true;
        }
    }

    pub fn record_damage_taken(&mut self, victim_owner: u32, amount: f64, now_secs: f64) {
        if !amount.is_finite() || amount <= 0.0 {
            return;
        }
        self.match_start_secs.get_or_insert(now_secs);
        if let Some(board) = self.players.get_mut(&victim_owner) {
            board.damage_taken += amount;
            board.stats.add(PVE_DAMAGE_TAKEN, amount);
            if let Some(hero) = board.active_hero_mut() {
                hero.damage_taken += amount;
            }
            board.dirty = true;
        }
    }

    /// Increment an arbitrary retail `062` hero-specific TAB & career stat counter.
    pub fn record_hero_stat(&mut self, owner: u32, stat_guid: u64, amount: f64, now_secs: f64) {
        if stat_guid == 0 || !amount.is_finite() || amount <= 0.0 {
            return;
        }
        self.match_start_secs.get_or_insert(now_secs);
        if let Some(board) = self.players.get_mut(&owner) {
            board.stats.add(stat_guid, amount);
            if let Some(hero) = board.active_hero_mut() {
                *hero.custom_stats.entry(stat_guid).or_default() += amount;
            }
            board.dirty = true;
        }
    }

    /// Record elimination-specific detail counters (critical kill, environmental, melee).
    pub fn record_elimination_detail(
        &mut self,
        killer_owner: u32,
        critical: bool,
        environmental: bool,
        melee: bool,
        now_secs: f64,
    ) {
        self.match_start_secs.get_or_insert(now_secs);
        if let Some(board) = self.players.get_mut(&killer_owner) {
            if critical {
                board.critical_hit_kills = board.critical_hit_kills.saturating_add(1);
                if let Some(hero) = board.active_hero_mut() {
                    hero.critical_hit_kills = hero.critical_hit_kills.saturating_add(1);
                }
            }
            if environmental {
                board.environmental_kills = board.environmental_kills.saturating_add(1);
                if let Some(hero) = board.active_hero_mut() {
                    hero.environmental_kills = hero.environmental_kills.saturating_add(1);
                }
            }
            if melee {
                board.melee_final_blows = board.melee_final_blows.saturating_add(1);
                board.stats.add(MELEE_KILLS, 1.0);
                if let Some(hero) = board.active_hero_mut() {
                    hero.melee_final_blows = hero.melee_final_blows.saturating_add(1);
                }
            }
            if critical || environmental || melee {
                board.dirty = true;
            }
        }
    }

    pub fn player(&self, owner: u32) -> Option<&TrackedPlayerBoard> {
        self.players.get(&owner)
    }

    pub fn take_score_popups(&mut self) -> Vec<ScorePopupEvent> {
        std::mem::take(&mut self.pending_popups)
    }

    /// Preview the retail 1..=100 On-Fire elimination share byte (`25005 @0x88`) for `owner`
    /// killing `victim_wire` right before `record_elimination` consumes `damage_credit`.
    pub fn preview_elimination_fire(&self, owner: u32, victim_wire: u32) -> u8 {
        let Some(credits) = self.damage_credit.get(&victim_wire) else {
            return 100;
        };
        let dealt = credits.get(&owner).copied().unwrap_or(0.0);
        if dealt <= 0.0 {
            return 100;
        }
        let total: f64 = credits.values().copied().sum::<f64>().max(dealt);
        if credits.len() <= 1 || dealt + 1e-6 >= total {
            100
        } else {
            ((dealt / total) * 100.0).round().clamp(1.0, 100.0) as u8
        }
    }

    /// Record hero damage dealt to `victim_wire`.
    ///
    /// Retail Overwatch 1 does NOT grant On-Fire points on raw non-lethal damage hits;
    /// instead it tracks `damage_credit` to award `1..=100` On-Fire points when the
    /// target is eliminated.
    pub fn record_damage(
        &mut self,
        attacker_owner: u32,
        victim_wire: u32,
        amount: f64,
        critical: bool,
        now_secs: f64,
    ) {
        if !amount.is_finite() || amount <= 0.0 {
            return;
        }
        self.match_start_secs.get_or_insert(now_secs);
        if let Some(board) = self.players.get_mut(&attacker_owner) {
            board.stats.add(HERO_DAMAGE, amount);
            board.stats.add(ALL_DAMAGE, amount);
            board.stats.add(PVE_DAMAGE_DONE, amount);
            board.all_damage += amount;
            board.current_life_hero_damage += amount;
            if board.current_life_hero_damage > board.most_hero_damage_in_life {
                board.most_hero_damage_in_life = board.current_life_hero_damage;
            }
            if critical {
                board.critical_hits = board.critical_hits.saturating_add(1);
                board.stats.add(CRITICAL_HITS, 1.0);
            }
            let life_dmg = board.current_life_hero_damage;
            if let Some(hero) = board.active_hero_mut() {
                hero.hero_damage += amount;
                hero.all_damage += amount;
                if life_dmg > hero.most_hero_damage_in_life {
                    hero.most_hero_damage_in_life = life_dmg;
                }
                if critical {
                    hero.critical_hits = hero.critical_hits.saturating_add(1);
                }
            }
            board.dirty = true;
        }
        *self
            .damage_credit
            .entry(victim_wire)
            .or_default()
            .entry(attacker_owner)
            .or_default() += amount;
    }

    /// Record an offensive CC/debuff assist link (stun, sleep, freeze, trap, hook, hack, anti-heal).
    pub fn record_offensive_assist_link(
        &mut self,
        attacker_owner: u32,
        victim_wire: u32,
        now_secs: f64,
    ) {
        self.match_start_secs.get_or_insert(now_secs);
        self.offensive_assists
            .entry(victim_wire)
            .or_default()
            .insert(attacker_owner, now_secs);
    }

    /// Record a defensive support link (healing, shielding, armoring, or buffing an ally).
    pub fn record_defensive_assist_link(
        &mut self,
        supporter_owner: u32,
        ally_owner: u32,
        now_secs: f64,
    ) {
        if supporter_owner == ally_owner {
            return;
        }
        self.match_start_secs.get_or_insert(now_secs);
        self.defensive_assists
            .entry(ally_owner)
            .or_default()
            .insert(supporter_owner, now_secs);
    }

    /// Record healing (`HEALING` = `+1` fire per `5` HP healed, accumulating into a `25007`
    /// `0x1C5B` popup with retail `003F.054` `min=25, cd=3.5s`).
    pub fn record_heal(&mut self, healer_owner: u32, amount: f64, now_secs: f64) -> bool {
        self.record_heal_kind(healer_owner, amount, false, now_secs)
    }

    pub fn record_self_heal(&mut self, healer_owner: u32, amount: f64, now_secs: f64) -> bool {
        self.record_heal_kind(healer_owner, amount, true, now_secs)
    }

    fn record_heal_kind(
        &mut self,
        healer_owner: u32,
        amount: f64,
        self_heal: bool,
        now_secs: f64,
    ) -> bool {
        if !amount.is_finite() || amount <= 0.0 {
            return false;
        }
        self.match_start_secs.get_or_insert(now_secs);
        let points = (amount * 0.2) as f32;
        if let Some(board) = self.players.get_mut(&healer_owner) {
            board.stats.add(HEALING, amount);
            if self_heal {
                board.self_healing += amount;
                board.stats.add(SELF_HEALING, amount);
            }
            if let Some(hero) = board.active_hero_mut() {
                hero.healing += amount;
                if self_heal {
                    hero.self_healing += amount;
                }
            }
            let ignited = board.on_fire.add_score(points, now_secs);
            if let Some(emit) = board
                .popup_buckets
                .entry(SCORE_LABEL_HEAL)
                .or_default()
                .accumulate(points, 25.0, 3.5, now_secs)
            {
                self.pending_popups.push(ScorePopupEvent {
                    owner: healer_owner,
                    score: emit,
                    label: SCORE_LABEL_HEAL,
                });
            }
            board.dirty = true;
            return ignited;
        }
        false
    }

    /// Record barrier/mitigation damage blocked (`BLOCKING` = `+1` fire per `20` HP blocked,
    /// accumulating into a `25007` `0x1C5D` popup with retail `003F.054` `min=25, cd=2.5s`).
    pub fn record_damage_blocked(
        &mut self,
        blocker_owner: u32,
        amount: f64,
        now_secs: f64,
    ) -> bool {
        if !amount.is_finite() || amount <= 0.0 {
            return false;
        }
        self.match_start_secs.get_or_insert(now_secs);
        let points = (amount * 0.05) as f32;
        if let Some(board) = self.players.get_mut(&blocker_owner) {
            board.damage_blocked += amount;
            for &stat in DAMAGE_BLOCKED_STATS {
                board.stats.add(stat, amount);
            }
            if let Some(hero) = board.active_hero_mut() {
                hero.damage_blocked += amount;
            }
            let ignited = board.on_fire.add_score(points, now_secs);
            if let Some(emit) = board
                .popup_buckets
                .entry(SCORE_LABEL_BLOCKING)
                .or_default()
                .accumulate(points, 25.0, 2.5, now_secs)
            {
                self.pending_popups.push(ScorePopupEvent {
                    owner: blocker_owner,
                    score: emit,
                    label: SCORE_LABEL_BLOCKING,
                });
            }
            board.dirty = true;
            return ignited;
        }
        false
    }

    /// Record an immediate discrete retail `003F.054` On-Fire score event (resurrection,
    /// turret/deployable elimination, ultimate shutdown, stun/sleep/freeze/trap/hook/hack,
    /// teleporter, shields/armor granted, deflect, health recall, recon).
    pub fn record_score_event(
        &mut self,
        owner: u32,
        points: u16,
        label: u64,
        now_secs: f64,
    ) -> bool {
        if points == 0 {
            return false;
        }
        self.match_start_secs.get_or_insert(now_secs);
        if let Some(board) = self.players.get_mut(&owner) {
            let extra_stats: &[u64] = match label {
                SCORE_LABEL_RESURRECTION => &[PLAYERS_RESURRECTED],
                SCORE_LABEL_PLAYER_TELEPORTED => &[PLAYERS_TELEPORTED],
                SCORE_LABEL_ENEMY_HOOKED => &[ENEMIES_HOOKED],
                SCORE_LABEL_ENEMY_TRAPPED => &[ENEMIES_TRAPPED],
                SCORE_LABEL_ENEMY_FROZEN => &[ENEMIES_FROZEN, FREEZE_ENEMIES_FROZEN],
                SCORE_LABEL_ENEMY_SLEPT => &[ENEMIES_SLEPT],
                SCORE_LABEL_ENEMY_HACKED => &[ENEMIES_HACKED],
                SCORE_LABEL_RECON => &[RECON_ASSISTS],
                SCORE_LABEL_PET_ELIMINATION => &[TURRETS_DESTROYED],
                _ => &[],
            };
            if label == SCORE_LABEL_PET_ELIMINATION {
                board.turrets_destroyed = board.turrets_destroyed.saturating_add(1);
                if let Some(hero) = board.active_hero_mut() {
                    hero.turrets_destroyed = hero.turrets_destroyed.saturating_add(1);
                }
            }
            for &stat in extra_stats {
                board.stats.add(stat, 1.0);
                if stat != TURRETS_DESTROYED {
                    if let Some(hero) = board.active_hero_mut() {
                        *hero.custom_stats.entry(stat).or_default() += 1.0;
                    }
                }
            }
            let ignited = board.on_fire.add_score(f32::from(points), now_secs);
            board.dirty = true;
            self.pending_popups.push(ScorePopupEvent {
                owner,
                score: points,
                label,
            });
            return ignited;
        }
        false
    }

    /// Record an elimination, crediting the killer, all damage contributors (`1..=100` fire share,
    /// `is_assist = false`), and recent offensive/defensive supporters (`+25` fire, `is_assist = true`).
    pub fn record_elimination(
        &mut self,
        killer_owner: u32,
        victim_wire: u32,
        on_objective: bool,
        now_secs: f64,
    ) -> Vec<EliminationAward> {
        self.match_start_secs.get_or_insert(now_secs);
        let mut credits = self.damage_credit.remove(&victim_wire).unwrap_or_default();
        credits.entry(killer_owner).or_insert(1.0);
        let total_dmg: f64 = credits.values().copied().sum::<f64>().max(1.0);
        let contributors = credits.len();
        let mut awarded = Vec::new();
        let mut credited_owners: HashSet<u32> = HashSet::new();

        for (owner, dealt) in credits {
            let Some(board) = self.players.get_mut(&owner) else {
                continue;
            };
            credited_owners.insert(owner);
            board.stats.add(ELIMINATIONS, 1.0);
            board.current_kill_streak = board.current_kill_streak.saturating_add(1);
            board.current_life_elims = board.current_life_elims.saturating_add(1);
            if board.current_kill_streak > board.best_kill_streak {
                board.best_kill_streak = board.current_kill_streak;
            }
            if board.current_life_elims > board.most_elims_in_life {
                board.most_elims_in_life = board.current_life_elims;
            }
            board
                .stats
                .set_max(KILL_STREAK_BEST_HERO, f64::from(board.best_kill_streak));
            board
                .stats
                .set_max(SNOWBALL_KILL_STREAK_BEST, f64::from(board.best_kill_streak));
            let in_multi = board
                .last_elim_secs
                .is_some_and(|prev| now_secs - prev <= MULTIKILL_WINDOW_SECS);
            board.recent_multikill_count = if in_multi {
                board.recent_multikill_count.saturating_add(1)
            } else {
                1
            };
            board.last_elim_secs = Some(now_secs);
            let mut crossed_multikill = false;
            if board.recent_multikill_count >= 2 {
                if board.recent_multikill_count == 2 {
                    board.multikills = board.multikills.saturating_add(1);
                    crossed_multikill = true;
                }
                if board.recent_multikill_count > board.best_multikill {
                    board.best_multikill = board.recent_multikill_count;
                }
            }
            if on_objective {
                board.stats.add(OBJECTIVE_KILLS, 1.0);
            }
            let is_killer = owner == killer_owner;
            let is_solo = is_killer && contributors == 1;
            if is_killer {
                board.final_blows = board.final_blows.saturating_add(1);
                board.stats.add(FINAL_BLOWS_ALL, 1.0);
                board.stats.add(FINAL_BLOWS_HERO, 1.0);
                if is_solo {
                    board.solo_kills = board.solo_kills.saturating_add(1);
                    board.stats.add(SOLO_KILLS_ALL, 1.0);
                }
            }
            let cur_streak = u64::from(board.current_kill_streak);
            let cur_life = u64::from(board.current_life_elims);
            let cur_multi = u64::from(board.recent_multikill_count);
            if let Some(hero) = board.active_hero_mut() {
                hero.eliminations = hero.eliminations.saturating_add(1);
                if on_objective {
                    hero.objective_kills = hero.objective_kills.saturating_add(1);
                }
                if is_killer {
                    hero.final_blows = hero.final_blows.saturating_add(1);
                    if is_solo {
                        hero.solo_kills = hero.solo_kills.saturating_add(1);
                    }
                }
                hero.kill_streak_best = hero.kill_streak_best.max(cur_streak);
                hero.most_elims_in_life = hero.most_elims_in_life.max(cur_life);
                if crossed_multikill {
                    hero.multikills = hero.multikills.saturating_add(1);
                }
                if cur_multi >= 2 {
                    hero.multikill_best = hero.multikill_best.max(cur_multi);
                }
            }
            let fire = if contributors == 1 || dealt + 1e-6 >= total_dmg {
                100u8
            } else {
                ((dealt / total_dmg) * 100.0).round().clamp(1.0, 100.0) as u8
            };
            let bonus = if on_objective { 25.0 } else { 0.0 };
            let ignited = board.on_fire.add_score(f32::from(fire) + bonus, now_secs);
            if on_objective {
                self.pending_popups.push(ScorePopupEvent {
                    owner,
                    score: 25,
                    label: SCORE_LABEL_OBJECTIVE_DEFENSE,
                });
            }
            board.dirty = true;
            awarded.push(EliminationAward {
                owner,
                fire,
                is_assist: false,
                ignited,
            });
        }

        // Retail Offensive & Defensive Assists (`+25` fire, `25005` `assist = true`):
        // credit supporters who did not already receive a direct elimination credit,
        // and track separate offensive vs defensive assist counts for TAB & career stats.
        let mut assist_kinds: BTreeMap<u32, (bool, bool)> = BTreeMap::new();
        if let Some(off) = self.offensive_assists.remove(&victim_wire) {
            for (owner, ts) in off {
                if !credited_owners.contains(&owner) && now_secs - ts <= ASSIST_WINDOW_SECS {
                    assist_kinds.entry(owner).or_default().0 = true;
                }
            }
        }
        if let Some(def) = self.defensive_assists.get(&killer_owner) {
            for (&supporter, &ts) in def {
                if !credited_owners.contains(&supporter) && now_secs - ts <= ASSIST_WINDOW_SECS {
                    assist_kinds.entry(supporter).or_default().1 = true;
                }
            }
        }
        for (owner, (is_off, is_def)) in assist_kinds {
            let Some(board) = self.players.get_mut(&owner) else {
                continue;
            };
            if is_off {
                board.offensive_assists = board.offensive_assists.saturating_add(1);
                board.stats.add(OFFENSIVE_ASSISTS, 1.0);
                if let Some(hero) = board.active_hero_mut() {
                    hero.offensive_assists = hero.offensive_assists.saturating_add(1);
                }
            }
            if is_def {
                board.defensive_assists = board.defensive_assists.saturating_add(1);
                board.stats.add(DEFENSIVE_ASSISTS, 1.0);
                if let Some(hero) = board.active_hero_mut() {
                    hero.defensive_assists = hero.defensive_assists.saturating_add(1);
                }
            }
            let ignited = board.on_fire.add_score(25.0, now_secs);
            board.dirty = true;
            awarded.push(EliminationAward {
                owner,
                fire: 25,
                is_assist: true,
                ignited,
            });
        }
        awarded
    }

    pub fn record_death(&mut self, victim_owner: u32, victim_wire: u32) {
        self.damage_credit.remove(&victim_wire);
        self.offensive_assists.remove(&victim_wire);
        if let Some(board) = self.players.get_mut(&victim_owner) {
            board.stats.add(DEATHS, 1.0);
            board.current_kill_streak = 0;
            board.current_life_elims = 0;
            board.current_life_hero_damage = 0.0;
            board.recent_multikill_count = 0;
            if let Some(hero) = board.active_hero_mut() {
                hero.deaths = hero.deaths.saturating_add(1);
            }
            board.dirty = true;
        }
    }

    pub fn record_objective_time(&mut self, owner: u32, dt_secs: f64, now_secs: f64) -> bool {
        self.record_objective_progress(
            owner,
            dt_secs,
            SCORE_LABEL_CAPTURE_POINT,
            25.0,
            2.5,
            now_secs,
        )
    }

    pub fn record_objective_progress(
        &mut self,
        owner: u32,
        dt_secs: f64,
        label: u64,
        popup_min: f32,
        popup_cooldown: f64,
        now_secs: f64,
    ) -> bool {
        if dt_secs <= 0.0 || !dt_secs.is_finite() {
            return false;
        }
        self.match_start_secs.get_or_insert(now_secs);
        let points = (dt_secs * 10.0) as f32;
        if let Some(board) = self.players.get_mut(&owner) {
            board.stats.add(OBJECTIVE_TIME, dt_secs);
            if let Some(hero) = board.active_hero_mut() {
                hero.objective_time_secs += dt_secs;
            }
            let ignited = board.on_fire.add_score(points, now_secs);
            if let Some(emit) = board.popup_buckets.entry(label).or_default().accumulate(
                points,
                popup_min,
                popup_cooldown,
                now_secs,
            ) {
                self.pending_popups.push(ScorePopupEvent {
                    owner,
                    score: emit,
                    label,
                });
            }
            board.dirty = true;
            return ignited;
        }
        false
    }

    pub fn tick_on_fire(&mut self, dt_secs: f64, now_secs: f64) {
        for board in self.players.values_mut() {
            let was_on_fire = board.on_fire.on_fire;
            if board.on_fire.tick(dt_secs, now_secs) {
                board.dirty = true;
            }
            if was_on_fire && dt_secs > 0.0 && dt_secs.is_finite() {
                if let Some(hero) = board.active_hero_mut() {
                    hero.time_on_fire_secs += dt_secs;
                }
            }
        }
    }

    /// Build dirty Component 64 (`GMP_STATS`) + On-Fire `EntityUpdate`s for each
    /// player controller entity, throttled cleanly so TAB and On-Fire stay live.
    pub fn collect_board_updates(
        &mut self,
        catalog: &StatsCatalog,
        mode: u64,
        tick: u32,
        min_interval_ticks: u32,
    ) -> Vec<(u32, EntityUpdate)> {
        self.collect_board_updates_with_observers(catalog, mode, tick, min_interval_ticks)
            .0
    }

    /// Build owner Component 64 updates plus observer-safe `ON_FIRE`-only updates whenever
    /// any player's portrait flame transitions on or off.
    pub fn collect_board_updates_with_observers(
        &mut self,
        catalog: &StatsCatalog,
        mode: u64,
        tick: u32,
        min_interval_ticks: u32,
    ) -> (BoardUpdateList, BoardUpdateList) {
        let mut by_team: BTreeMap<u8, Vec<u32>> = BTreeMap::new();
        for (&owner, board) in &self.players {
            by_team.entry(board.team).or_default().push(owner);
        }
        let mut medals_by_owner: HashMap<u32, Medals> = HashMap::new();
        for owners in by_team.values() {
            let team_stats: Vec<&PlayerStats> = owners
                .iter()
                .filter_map(|owner| self.players.get(owner).map(|b| &b.stats))
                .collect();
            let team_medals = catalog.medals(&team_stats, mode);
            for (&owner, medals) in owners.iter().zip(team_medals) {
                medals_by_owner.insert(owner, medals);
            }
        }
        let mut owner_updates = Vec::new();
        let mut observer_updates = Vec::new();
        for (&owner, board) in &mut self.players {
            let flame_changed = board.on_fire.on_fire != board.on_fire.last_published_on_fire;
            if !board.dirty && !flame_changed {
                continue;
            }
            if !flame_changed && tick.saturating_sub(board.last_publish_tick) < min_interval_ticks {
                continue;
            }
            board.dirty = false;
            board.last_publish_tick = tick;
            board.on_fire.mark_published();
            let stats_comp = with_on_fire(
                catalog.component(
                    &board.stats,
                    mode,
                    (board.hero != 0).then_some(board.hero),
                    medals_by_owner.get(&owner),
                ),
                Some(board.on_fire.score),
                Some(board.on_fire.threshold),
                Some(board.on_fire.on_fire),
            );
            owner_updates.push((
                owner,
                EntityUpdate {
                    entity: owner,
                    operation: Some(Operation::Update(vec![stats_comp])),
                    ..EntityUpdate::default()
                },
            ));
            if flame_changed {
                observer_updates.push((
                    owner,
                    EntityUpdate {
                        entity: owner,
                        operation: Some(Operation::Update(vec![on_fire_component(
                            None,
                            None,
                            Some(board.on_fire.on_fire),
                        )])),
                        ..EntityUpdate::default()
                    },
                ));
            }
        }
        (owner_updates, observer_updates)
    }

    /// Generate up to 4 end-of-match commendation cards (one per category, distinct players when possible).
    pub fn generate_commendation_cards(&mut self) -> &[CommendationCard] {
        self.cards.clear();
        self.card_voters.clear();
        let categories: [(&'static str, u64); 4] = [
            ("Eliminations", ELIMINATIONS),
            ("Hero Damage Done", HERO_DAMAGE),
            ("Healing Done", HEALING),
            ("Objective Time", OBJECTIVE_TIME),
        ];
        let mut featured: HashSet<u32> = HashSet::new();
        for (category, stat_guid) in categories {
            let best = self
                .players
                .values()
                .filter(|b| !featured.contains(&b.owner) && b.stats.value(stat_guid) > 0.0)
                .max_by(|a, b| {
                    a.stats
                        .value(stat_guid)
                        .total_cmp(&b.stats.value(stat_guid))
                })
                .or_else(|| {
                    self.players
                        .values()
                        .filter(|b| b.stats.value(stat_guid) > 0.0)
                        .max_by(|a, b| {
                            a.stats
                                .value(stat_guid)
                                .total_cmp(&b.stats.value(stat_guid))
                        })
                });
            if let Some(winner) = best {
                featured.insert(winner.owner);
                let card_id = self.cards.len();
                self.cards.push(CommendationCard {
                    card_id,
                    owner: winner.owner,
                    player_name: winner.name.clone(),
                    hero: winner.hero,
                    category,
                    stat_guid,
                    value: winner.stats.value(stat_guid),
                    votes: 0,
                });
            }
        }
        &self.cards
    }

    pub fn vote_card(&mut self, voter_owner: u32, card_id: usize) -> Option<&CommendationCard> {
        if card_id >= self.cards.len() {
            return None;
        }
        if let Some(prev) = self.card_voters.insert(voter_owner, card_id) {
            if prev == card_id {
                return self.cards.get(card_id);
            }
            if let Some(old_card) = self.cards.get_mut(prev) {
                old_card.votes = old_card.votes.saturating_sub(1);
            }
        }
        let card = self.cards.get_mut(card_id)?;
        card.votes = card.votes.saturating_add(1);
        Some(card)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_career_record(
        &self,
        catalog: &StatsCatalog,
        mode: u64,
        mode_name: &str,
        owner: u32,
        won: bool,
        consecutive: bool,
        now_secs: f64,
    ) -> Option<CareerMatchRecord> {
        let board = self.players.get(&owner)?;
        let team_owners: Vec<u32> = self
            .players
            .values()
            .filter(|b| b.team == board.team)
            .map(|b| b.owner)
            .collect();
        let team_stats: Vec<&PlayerStats> = team_owners
            .iter()
            .filter_map(|o| self.players.get(o).map(|b| &b.stats))
            .collect();
        let all_medals = catalog.medals(&team_stats, mode);
        let my_medals = team_owners
            .iter()
            .position(|&o| o == owner)
            .and_then(|idx| all_medals.get(idx));
        let (mut gold, mut silver, mut bronze) = (0u32, 0u32, 0u32);
        if let Some(medals) = my_medals {
            for &m in medals.values() {
                match m {
                    GOLD => gold += 1,
                    SILVER => silver += 1,
                    BRONZE => bronze += 1,
                    _ => {}
                }
            }
        }
        let duration_secs = (now_secs - self.match_start_secs.unwrap_or(now_secs)).max(1.0);
        let time_played_xp = (duration_secs * 3.4).round() as u64;
        let match_finish_xp = 250;
        let win_bonus_xp = if won { 500 } else { 0 };
        let medal_bonus_xp = if gold > 0 {
            150
        } else if silver > 0 {
            100
        } else if bronze > 0 {
            50
        } else {
            0
        };
        let consecutive_match_xp = if consecutive { 200 } else { 0 };
        let total_xp =
            time_played_xp + match_finish_xp + win_bonus_xp + medal_bonus_xp + consecutive_match_xp;
        let card_awarded = self.cards.iter().any(|card| card.owner == owner);
        let per_hero = board.snapshot_per_hero(now_secs);
        Some(CareerMatchRecord {
            mode_name: mode_name.to_owned(),
            mode_guid: mode,
            completed: true,
            won,
            card_awarded,
            duration_secs,
            eliminations: board.stats.value(ELIMINATIONS).round() as u64,
            deaths: board.stats.value(DEATHS).round() as u64,
            hero_damage: board.stats.value(HERO_DAMAGE).round() as u64,
            all_damage: board.all_damage.round() as u64,
            barrier_damage: board.barrier_damage.round() as u64,
            damage_taken: board.damage_taken.round() as u64,
            healing: board.stats.value(HEALING).round() as u64,
            self_healing: board.self_healing.round() as u64,
            damage_blocked: board.damage_blocked.round() as u64,
            objective_kills: board.stats.value(OBJECTIVE_KILLS).round() as u64,
            objective_time_secs: board.stats.value(OBJECTIVE_TIME).round() as u64,
            final_blows: u64::from(board.final_blows),
            solo_kills: u64::from(board.solo_kills),
            critical_hits: u64::from(board.critical_hits),
            critical_hit_kills: u64::from(board.critical_hit_kills),
            defensive_assists: u64::from(board.defensive_assists),
            offensive_assists: u64::from(board.offensive_assists),
            environmental_kills: u64::from(board.environmental_kills),
            melee_final_blows: u64::from(board.melee_final_blows),
            turrets_destroyed: u64::from(board.turrets_destroyed),
            shots_fired: u64::from(board.shots_fired),
            shots_hit: u64::from(board.shots_hit),
            time_on_fire_secs: board.on_fire.total_on_fire_secs,
            kill_streak_best: u64::from(board.best_kill_streak),
            multikill_best: u64::from(board.best_multikill),
            multikills: u64::from(board.multikills),
            most_elims_in_life: u64::from(board.most_elims_in_life),
            most_hero_damage_in_life: board.most_hero_damage_in_life.round() as u64,
            gold_medals: gold,
            silver_medals: silver,
            bronze_medals: bronze,
            per_hero,
            xp: MatchXpBreakdown {
                time_played_xp,
                match_finish_xp,
                win_bonus_xp,
                medal_bonus_xp,
                consecutive_match_xp,
                total_xp,
            },
        })
    }

    pub fn mark_career_flushed(&mut self, owner: u32) {
        if let Some(board) = self.players.get_mut(&owner) {
            board.career_flushed = true;
        }
    }

    /// Build a partial career snapshot when a player leaves mid-match or exits Practice Range
    /// so hero time played and combat stats persist without awarding bogus match wins or XP.
    pub fn build_leave_career_record(
        &mut self,
        mode: u64,
        mode_name: &str,
        owner: u32,
        now_secs: f64,
    ) -> Option<CareerMatchRecord> {
        let board = self.players.get_mut(&owner)?;
        if board.career_flushed {
            return None;
        }
        board.flush_active_hero_time(now_secs);
        let per_hero = board.snapshot_per_hero(now_secs);
        let total_hero_time: f64 = per_hero.values().map(|h| h.time_played_secs).sum();
        if per_hero.is_empty()
            || (total_hero_time < 1.0
                && board.stats.value(ELIMINATIONS) <= 0.0
                && board.stats.value(HERO_DAMAGE) <= 0.0
                && board.stats.value(HEALING) <= 0.0
                && board.stats.value(DEATHS) <= 0.0)
        {
            return None;
        }
        board.career_flushed = true;
        let duration_secs = total_hero_time.max(0.0);
        Some(CareerMatchRecord {
            mode_name: mode_name.to_owned(),
            mode_guid: mode,
            completed: false,
            won: false,
            card_awarded: false,
            duration_secs,
            eliminations: board.stats.value(ELIMINATIONS).round() as u64,
            deaths: board.stats.value(DEATHS).round() as u64,
            hero_damage: board.stats.value(HERO_DAMAGE).round() as u64,
            all_damage: board.all_damage.round() as u64,
            barrier_damage: board.barrier_damage.round() as u64,
            damage_taken: board.damage_taken.round() as u64,
            healing: board.stats.value(HEALING).round() as u64,
            self_healing: board.self_healing.round() as u64,
            damage_blocked: board.damage_blocked.round() as u64,
            objective_kills: board.stats.value(OBJECTIVE_KILLS).round() as u64,
            objective_time_secs: board.stats.value(OBJECTIVE_TIME).round() as u64,
            final_blows: u64::from(board.final_blows),
            solo_kills: u64::from(board.solo_kills),
            critical_hits: u64::from(board.critical_hits),
            critical_hit_kills: u64::from(board.critical_hit_kills),
            defensive_assists: u64::from(board.defensive_assists),
            offensive_assists: u64::from(board.offensive_assists),
            environmental_kills: u64::from(board.environmental_kills),
            melee_final_blows: u64::from(board.melee_final_blows),
            turrets_destroyed: u64::from(board.turrets_destroyed),
            shots_fired: u64::from(board.shots_fired),
            shots_hit: u64::from(board.shots_hit),
            time_on_fire_secs: board.on_fire.total_on_fire_secs,
            kill_streak_best: u64::from(board.best_kill_streak),
            multikill_best: u64::from(board.best_multikill),
            multikills: u64::from(board.multikills),
            most_elims_in_life: u64::from(board.most_elims_in_life),
            most_hero_damage_in_life: board.most_hero_damage_in_life.round() as u64,
            gold_medals: 0,
            silver_medals: 0,
            bronze_medals: 0,
            per_hero,
            xp: MatchXpBreakdown::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_fire_ignites_at_250_and_decays_smoothly_after_idle_window() {
        let mut fire = OnFireState::default();
        assert!(!fire.add_score(100.0, 1.0));
        assert!(!fire.on_fire);
        assert!(fire.add_score(160.0, 2.0));
        assert!(fire.on_fire);
        fire.mark_published();
        // Within 3.0s idle delay: no decay yet.
        assert!(!fire.tick(2.0, 4.0));
        assert!(fire.on_fire);
        // Simulate 62.5Hz ticks after the 3s idle window; smooth decay must dirty
        // periodically (even though each 16ms tick decays only 0.08 points).
        let dt = 0.016;
        let mut now = 5.0;
        let mut dirty_ticks = 0;
        let mut extinguished = false;
        for _ in 0..1000 {
            now += dt;
            if fire.tick(dt, now) {
                dirty_ticks += 1;
                fire.mark_published();
                if !fire.on_fire {
                    extinguished = true;
                }
            }
        }
        assert!(
            dirty_ticks >= 50,
            "expected smooth decay publishes, got {dirty_ticks}"
        );
        assert!(extinguished);
        assert!(!fire.on_fire);
        assert!(fire.score < ON_FIRE_EXIT_THRESHOLD);
    }

    #[test]
    fn scoreboard_tracks_stats_medals_cards_voting_assists_popups_and_xp() {
        let catalog = StatsCatalog::from_json(
            r#"{
                "player": {"default": [["0x0860000000000025",0],["0x08600000000004B8",0],["0x08600000000001D1",0],["0x0860000000000029",1]], "modes": {}},
                "heroes": {},
                "stats": {}
            }"#,
        )
        .unwrap();
        let mut board = MatchScoreboard::default();
        board.register_player(1, 0, 0x10, "Alice".into(), 0.0);
        board.register_player(2, 0, 0x20, "Bob".into(), 0.0);
        board.register_player(3, 0, 0x30, "Mercy".into(), 0.0);
        // Non-lethal damage records HERO_DAMAGE & credit without directly awarding fire.
        board.record_damage(1, 99, 150.0, true, 1.0);
        assert_eq!(board.player(1).unwrap().on_fire.score, 0.0);
        assert_eq!(board.preview_elimination_fire(1, 99), 100);
        board.record_damage(2, 99, 50.0, false, 1.2);
        assert_eq!(board.preview_elimination_fire(1, 99), 75);
        assert_eq!(board.preview_elimination_fire(2, 99), 25);
        // Mercy heals Alice -> defensive assist link + healing fire & popup.
        board.record_defensive_assist_link(3, 1, 1.3);
        board.record_heal(3, 150.0, 4.0);
        let popups = board.take_score_popups();
        assert_eq!(
            popups,
            vec![ScorePopupEvent {
                owner: 3,
                score: 30,
                label: SCORE_LABEL_HEAL,
            }]
        );
        // Alice finishes victim 99 on objective: Alice gets 75+25, Bob gets 25+25 (both
        // direct eliminations, is_assist=false), Mercy gets +25 defensive assist (is_assist=true).
        let awards = board.record_elimination(1, 99, true, 4.5);
        assert_eq!(awards.len(), 3);
        let alice = awards.iter().find(|a| a.owner == 1).unwrap();
        let bob = awards.iter().find(|a| a.owner == 2).unwrap();
        let mercy = awards.iter().find(|a| a.owner == 3).unwrap();
        assert_eq!((alice.fire, alice.is_assist), (75, false));
        assert_eq!((bob.fire, bob.is_assist), (25, false));
        assert_eq!((mercy.fire, mercy.is_assist), (25, true));
        // Blocking & discrete retail score events
        board.record_damage_blocked(2, 500.0, 5.0);
        board.record_score_event(1, 50, SCORE_LABEL_ULTIMATE_SHUTDOWN, 5.1);
        let popups = board.take_score_popups();
        assert!(
            popups
                .iter()
                .any(|p| p.label == SCORE_LABEL_BLOCKING && p.score == 25)
        );
        assert!(
            popups
                .iter()
                .any(|p| p.label == SCORE_LABEL_ULTIMATE_SHUTDOWN && p.score == 50)
        );
        // Push Alice over 250 -> ignites On-Fire and emits an observer-safe ON_FIRE update!
        board.record_score_event(1, 150, SCORE_LABEL_RESURRECTION, 5.2);
        assert!(board.player(1).unwrap().on_fire.on_fire);
        let (owner_updates, observer_updates) =
            board.collect_board_updates_with_observers(&catalog, 0, 62, 10);
        assert_eq!(owner_updates.len(), 3);
        assert_eq!(observer_updates.len(), 1);
        assert_eq!(observer_updates[0].0, 1);
        let cards = board.generate_commendation_cards();
        assert!(!cards.is_empty());
        for voter in 1..=5 {
            board.vote_card(voter, 0);
        }
        assert!(board.cards[0].epic());
        let career = board
            .build_career_record(&catalog, 0, "quickplay", 1, true, true, 120.0)
            .unwrap();
        assert_eq!(career.eliminations, 1);
        assert_eq!(career.gold_medals, 2);
        assert!(career.xp.total_xp >= 1000);
    }

    #[test]
    fn scoreboard_tracks_live_hero_stats_hero_switches_and_leave_flush_without_double_count() {
        let catalog = StatsCatalog::from_json(
            r#"{
                "player": {"default": [["0x0860000000000025",0],["0x08600000000004B8",0],["0x08600000000001D1",0],["0x0860000000000029",1]], "modes": {}},
                "heroes": {
                    "0x02E000000000006E": {"default": [["0x086000000000002F",1],["0x0860000000000223",1],["0x086000000000002B",1],["0x08600000000003E6",1]], "modes": {}},
                    "0x02E0000000000007": {"default": [["0x0860000000000259",1],["0x0860000000000223",1]], "modes": {}}
                },
                "stats": {"0x086000000000002F": 2}
            }"#,
        )
        .unwrap();
        let soldier = 0x02e0_0000_0000_006eu64;
        let rein = 0x02e0_0000_0000_0007u64;
        let mut board = MatchScoreboard::default();
        board.register_player(1, 0, soldier, "Soldier".into(), 10.0);

        // 4 shots fired, 2 hits -> 0.50 weapon accuracy fraction.
        for t in 0..4 {
            board.record_shot_fired(1, 11.0 + f64::from(t) * 0.2);
        }
        board.record_shot_hit(1, 11.0);
        board.record_shot_hit(1, 11.2);
        board.record_damage(1, 50, 200.0, true, 12.0);
        board.record_elimination(1, 50, false, 12.1);
        board.record_damage(1, 51, 200.0, false, 13.0);
        board.record_elimination(1, 51, false, 13.2);
        board.record_self_heal(1, 120.0, 14.0);
        board.record_death(1, 100);
        board.record_damage(1, 52, 200.0, false, 25.0);
        board.record_elimination(1, 52, false, 25.2);

        let p = board.player(1).unwrap();
        assert!((p.stats.value(WEAPON_ACCURACY) - 0.5).abs() < 1e-6);
        assert_eq!(p.stats.value(KILL_STREAK_BEST_HERO), 2.0);
        assert_eq!(p.stats.value(FINAL_BLOWS_HERO), 3.0);
        assert_eq!(p.stats.value(SELF_HEALING), 120.0);
        assert_eq!(p.best_multikill, 2);
        assert_eq!(p.multikills, 1);

        // Switch hero at t=40s (30s played on Soldier) -> play Rein until t=85s (45s on Rein).
        board.register_player(1, 0, rein, "Soldier".into(), 40.0);
        board.record_damage_blocked(1, 600.0, 50.0);
        assert_eq!(
            board.player(1).unwrap().stats.value(0x0860_0000_0000_0259),
            600.0
        );

        let leave = board
            .build_leave_career_record(0x0230_0000_0000_0018, "Practice Range", 1, 85.0)
            .expect("partial leave career record");
        assert!(!leave.completed);
        assert!(!leave.won);
        assert_eq!(leave.xp.total_xp, 0);
        assert_eq!(leave.per_hero.len(), 2);
        assert!((leave.per_hero[&soldier].time_played_secs - 30.0).abs() < 1e-6);
        assert_eq!(leave.per_hero[&soldier].eliminations, 3);
        assert!((leave.per_hero[&rein].time_played_secs - 45.0).abs() < 1e-6);
        assert_eq!(leave.per_hero[&rein].damage_blocked, 600.0);

        // Calling leave flush again must not double-count.
        assert!(
            board
                .build_leave_career_record(0x0230_0000_0000_0018, "Practice Range", 1, 90.0)
                .is_none()
        );
        let _ = catalog;
    }
}

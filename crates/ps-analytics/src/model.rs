//! What the collector extracts from a re-simulated match. Every record comes from
//! an authoritative simulation event or state read at the tick it happened.
//! Player references (`pid`) index [`MatchLog::players`], not simulation slots:
//! a slot can be reused by another player after a disconnection.

use serde::{Deserialize, Serialize};

/// Version of the analysis output (`match.json`). Bumped on any breaking change.
pub const ANALYSIS_VERSION: u32 = 1;

pub type Pid = u16;
pub type Pos = [f32; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Attack,
    Defense,
    Spectator,
}

impl From<ps_sim_core::Team> for Side {
    fn from(t: ps_sim_core::Team) -> Self {
        match t {
            ps_sim_core::Team::Attack => Side::Attack,
            ps_sim_core::Team::Defense => Side::Defense,
            ps_sim_core::Team::Spectator => Side::Spectator,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchMeta {
    /// SHA-256 of the replay file (hex, 32 first characters): idempotency key.
    pub match_id: String,
    pub analysis_version: u32,
    pub game_version: String,
    pub map: String,
    pub profile: String,
    pub mode: String,
    pub tick_rate: u32,
    pub seed: u64,
    pub data_fingerprint: String,
    pub started_unix: u64,
    pub ticks: u32,
    pub duration_s: f64,
    /// Every human slot was a bot: development or test data, never ranked.
    pub bots_only: bool,
    /// The replay file was cut (crash): data stops at the last complete frame.
    pub truncated: bool,
    /// Final score per squad (squad 0 starts as attackers).
    pub score: [u16; 2],
    /// Winning squad, `None` for a draw or an unfinished match.
    pub winner_squad: Option<u8>,
    pub finished: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerInfo {
    pub pid: Pid,
    pub slot: u8,
    pub name: String,
    pub bot: bool,
    pub squad: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoundLog {
    pub number: u16,
    pub freeze_tick: u32,
    pub live_tick: Option<u32>,
    pub end_tick: Option<u32>,
    pub winner: Option<Side>,
    pub winner_squad: Option<u8>,
    pub reason: Option<String>,
    pub mvp: Option<Pid>,
    /// Side played by squad 0 during this round.
    pub squad0_side: Side,
    pub score_after: [u16; 2],
    /// Players on a team when the round went live, with their state.
    pub roster: Vec<RoundPlayer>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoundPlayer {
    pub pid: Pid,
    pub side: Side,
    /// Money at the start of the freeze time.
    pub money_start: u32,
    /// Spent during the freeze time (money start − money when the round went live).
    pub spent: u32,
    /// Equipment value when the round went live (weapons, armor, kit, grenades).
    pub equipment_value: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KillRec {
    pub tick: u32,
    pub round: u16,
    pub killer: Option<Pid>,
    pub victim: Pid,
    pub assister: Option<Pid>,
    pub weapon: Option<String>,
    pub headshot: bool,
    pub penetrated: bool,
    pub team_kill: bool,
    pub killer_side: Option<Side>,
    pub victim_side: Side,
    pub killer_pos: Option<Pos>,
    pub victim_pos: Pos,
    pub distance: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageRec {
    pub tick: u32,
    pub round: u16,
    pub attacker: Option<Pid>,
    pub victim: Pid,
    /// Health removed, capped to the health the victim had.
    pub amount: u16,
    pub group: Option<String>,
    pub team_damage: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShotRec {
    pub tick: u32,
    pub round: u16,
    pub shooter: Pid,
    pub weapon: String,
    pub origin: Pos,
    pub end: Pos,
    /// Horizontal speed of the shooter when firing (u/s).
    pub speed: f32,
    /// Fired at or under the weapon's accurate speed (`accurate_fraction × max_speed`).
    pub accurate_speed: bool,
    pub on_ground: bool,
    /// Index in the spray (0 = first bullet).
    pub recoil_index: f32,
    pub spread_deg: f32,
    pub hit: Option<ShotHitRec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShotHitRec {
    pub victim: Pid,
    pub group: String,
    pub distance: f32,
    pub damage: u32,
    pub killed: bool,
    /// The victim was on the shooter's side (never true in deathmatch).
    pub teammate: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrenadeRec {
    pub id: u16,
    pub kind: String,
    pub thrower: Option<Pid>,
    pub round: u16,
    pub throw_tick: u32,
    pub detonate_tick: Option<u32>,
    pub detonate_pos: Option<Pos>,
    /// Effect end (smoke dissipated, fire extinguished).
    pub effect_end_tick: Option<u32>,
    /// Smoke: horizontal half-extent of the simulated volume (u), after it was
    /// shaped by the level geometry.
    pub radius: Option<f32>,
    /// Flight path sampled with the track: `[tick, x, y, z]`, positions
    /// rounded to the game unit.
    pub path: Vec<[i32; 4]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlashRec {
    pub tick: u32,
    pub round: u16,
    pub victim: Pid,
    pub thrower: Option<Pid>,
    pub duration: f32,
    pub enemy: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BombRec {
    pub tick: u32,
    pub round: u16,
    pub kind: String,
    pub player: Option<Pid>,
    pub pos: Option<Pos>,
    pub site: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuyRec {
    pub tick: u32,
    pub round: u16,
    pub player: Pid,
    pub item: String,
}

/// One sample of every player, taken every `Track::every` ticks.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerSample {
    pub pos: Pos,
    pub yaw: f32,
    pub pitch: f32,
    pub health: u8,
    pub armor: u8,
    pub weapon: u8,
    pub flags: u8,
}

pub mod flags {
    pub const PRESENT: u8 = 1;
    pub const ALIVE: u8 = 2;
    pub const DUCKED: u8 = 4;
    pub const ON_GROUND: u8 = 8;
    pub const FLASHED: u8 = 16;
    pub const HAS_BOMB: u8 = 32;
    pub const PLANTING: u8 = 64;
    pub const DEFUSING: u8 = 128;
}

#[derive(Debug, Clone, Default)]
pub struct Track {
    pub every: u32,
    /// (tick, one sample per pid; absent players have `flags == 0`).
    pub samples: Vec<(u32, Vec<PlayerSample>)>,
}

#[derive(Debug, Clone, Default)]
pub struct MatchLog {
    pub players: Vec<PlayerInfo>,
    pub rounds: Vec<RoundLog>,
    pub kills: Vec<KillRec>,
    pub damages: Vec<DamageRec>,
    pub shots: Vec<ShotRec>,
    pub grenades: Vec<GrenadeRec>,
    pub flashes: Vec<FlashRec>,
    pub bomb: Vec<BombRec>,
    pub buys: Vec<BuyRec>,
    pub track: Track,
    /// Weapon names by simulation id (index = `WeaponId.0`).
    pub weapons: Vec<String>,
    pub tick_rate: u32,
    /// Counters read from the simulation at the end (`Player::stats`), per pid,
    /// used to cross-check the derived statistics.
    pub sim_stats: Vec<Option<SimCounters>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimCounters {
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub headshots: u32,
    pub damage: u32,
    pub shots: u32,
    pub hits: u32,
    pub mvps: u32,
}

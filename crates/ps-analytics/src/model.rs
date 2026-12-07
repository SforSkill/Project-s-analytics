//! What the collector extracts from a re-simulated match. Every record comes from
//! an authoritative simulation event or state read at the tick it happened.
//! Player references (`pid`) index [`MatchLog::players`], not simulation slots:
//! a slot can be reused by another player after a disconnection.

use serde::{Deserialize, Serialize};

/// Version of the analysis output (`match.json`). Bumped on any breaking change.
pub const ANALYSIS_VERSION: u32 = 4;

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
    /// Origin of the match (`identity::MatchSource`), set by the ingestion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<crate::identity::MatchSource>,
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
    /// Buy of the round from `equipment_value` (see [`BuyKind`]).
    pub buy: BuyKind,
}

/// Buy of a player for a round, from the value of what they carry when the
/// round goes live, at catalog prices: `eco` under the price of a helmet and
/// armor, `full` from the price of a rifle plus helmet and armor, `force` in
/// between. Thresholds come from the game data loaded for the analysis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuyKind {
    #[default]
    Eco,
    Force,
    Full,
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
    /// Equipment value the victim carried when they died (catalog prices).
    pub victim_value: u32,
    pub context: KillContext,
}

/// State of the killer and the victim at the tick of the kill.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KillContext {
    /// The segment from the killer's eye to the victim crosses an active smoke.
    pub through_smoke: bool,
    /// Flash opacity above [`BLIND_ALPHA`] on the killer's screen.
    pub killer_blind: bool,
    pub victim_blind: bool,
    pub killer_airborne: bool,
    pub killer_crouched: bool,
    /// Horizontal speed of the killer (u/s).
    pub killer_speed: f32,
    /// The victim was blinded by a flash of one of the killer's teammates
    /// (not the killer); its thrower gets the flash assist.
    pub flash_assist: Option<Pid>,
}

/// Flash opacity from which a player counts as blinded (0–1, the sim's scale).
pub const BLIND_ALPHA: f32 = 0.5;
/// Flash opacity from which the screen counts as fully white.
pub const WHITE_ALPHA: f32 = 0.95;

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
    /// What the shooter's movement was doing when the shot left (see [`ShotMove`]).
    pub movement: ShotMove,
    /// Time since the shooter was last above the weapon's accurate speed (ms),
    /// when it was within [`STOP_WINDOW_S`].
    pub stop_ms: Option<f32>,
    pub hit: Option<ShotHitRec>,
}

/// How the direction of a shot was built, exactly as the simulation does it:
/// angles of the bullet = view + recoil + spread (degrees, pitch up / yaw
/// left). Same index as [`MatchLog::shots`]; in memory only.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ShotAim {
    pub view_pitch: f32,
    pub view_yaw: f32,
    pub recoil_pitch: f32,
    pub recoil_yaw: f32,
    pub spread_pitch: f32,
    pub spread_yaw: f32,
}

/// Window before a shot in which a stop counts as part of the shot.
pub const STOP_WINDOW_S: f64 = 0.3;

/// Movement at a shot.
/// - `air`: shooter off the ground;
/// - `moving`: on the ground, above the weapon's accurate speed;
/// - `counter_strafe`: at or under the accurate speed, above it within
///   [`STOP_WINDOW_S`], and a movement key opposed to the velocity was held
///   during that stop;
/// - `stopped`: same, without an opposed key (friction alone);
/// - `static`: at or under the accurate speed for the whole window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShotMove {
    Air,
    Moving,
    CounterStrafe,
    Stopped,
    #[default]
    Static,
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
    /// Price paid, at catalog prices (a helmet bought over full armor costs
    /// the upgrade price).
    pub price: u32,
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

/// Seconds of live round time a player spent alive, by state; measured on
/// every tick. Movement states are exclusive: `air`, else `crouch`, else
/// `still` (horizontal speed under [`STILL_SPEED`]), else `walk` (walk key
/// held), else `run`. Flash states overlap them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerTime {
    pub alive: f64,
    pub still: f64,
    pub walk: f64,
    pub run: f64,
    pub crouch: f64,
    pub air: f64,
    /// Flash opacity above [`BLIND_ALPHA`].
    pub blind: f64,
    /// Flash opacity above [`WHITE_ALPHA`] (white screen).
    pub white: f64,
    /// Distance travelled on the plan (u).
    pub distance: f64,
}

/// Horizontal speed under which a player counts as still (u/s).
pub const STILL_SPEED: f32 = 10.0;

/// An enemy coming into a player's line of sight (eye to eye, through walls
/// and smokes as the simulation computes it), after being out of it for at
/// least [`SIGHTING_GAP_S`]. Measures the crosshair placement at that moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sighting {
    pub tick: u32,
    pub round: u16,
    pub observer: Pid,
    pub enemy: Pid,
    /// Angle between the view and the enemy's eye (degrees).
    pub error: f32,
    /// Horizontal part, signed: positive when the enemy is to the left.
    pub yaw_error: f32,
    /// Vertical part, signed: positive when the crosshair is above the eye.
    pub pitch_error: f32,
    pub distance: f32,
    /// The enemy was in front of the observer (error under 90°).
    pub in_front: bool,
    /// The enemy saw the observer at the same tick or earlier, in this exposure.
    pub mutual: bool,
    /// Ticks to the observer's first shot, within [`REACTION_WINDOW_S`].
    pub shot_after: Option<u32>,
    /// Ticks to the observer's first damage on this enemy, within the window.
    pub damage_after: Option<u32>,
    /// Who died first between the two within [`DUEL_WINDOW_S`].
    pub outcome: SightOutcome,
}

pub const SIGHTING_GAP_S: f64 = 0.5;
pub const REACTION_WINDOW_S: f64 = 1.5;
pub const DUEL_WINDOW_S: f64 = 3.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SightOutcome {
    Kill,
    Death,
    #[default]
    None,
}

/// A continuous period during which `enemy` was in `observer`'s line of
/// sight (eye to eye, gaps under [`SIGHTING_GAP_S`] bridged), with the aim
/// of the observer at **every tick** (the simulation's resolution): the raw
/// material of acquisition, flick, tracking, time to kill and duels.
/// Kept in memory for the analysis; not written to `match.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct Exposure {
    pub observer: Pid,
    pub enemy: Pid,
    pub round: u16,
    pub start: u32,
    /// Last tick the enemy was visible.
    pub end: u32,
    pub frames: Vec<AimFrame>,
    /// More than [`EXPOSURE_FRAMES`] ticks: later frames dropped.
    pub capped: bool,
}

/// Frames kept per exposure (8 s at 128 ticks/s).
pub const EXPOSURE_FRAMES: usize = 1024;

/// Aim of the observer on the enemy at one tick of an exposure. Angles in
/// degrees, in the simulation's convention (`ViewAngles`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AimFrame {
    pub tick: u32,
    /// The enemy was visible at this tick (inside bridged gaps it is not).
    pub visible: bool,
    pub view_yaw: f32,
    pub view_pitch: f32,
    /// Direction from the observer's eye to the centre of the enemy's head
    /// hitbox, as angles.
    pub target_yaw: f32,
    pub target_pitch: f32,
    /// Angle between the view and that direction (atan2 of cross and dot:
    /// exact near 0°).
    pub error: f32,
    /// Angular radius of the head hitbox seen from the eye.
    pub head_radius: f32,
    /// Hitbox group under the crosshair (ray from the eye along the view
    /// against the enemy's posed hitboxes), `None` when off the body.
    pub on_target: Option<HitGroupId>,
    pub distance: f32,
    /// Horizontal speeds (u/s).
    pub observer_speed: f32,
    pub enemy_speed: f32,
    pub observer_alive: bool,
    pub enemy_alive: bool,
}

/// Compact hit group: 0 head, 1 chest, 2 stomach, 3 arms, 4 legs.
pub type HitGroupId = u8;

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
    /// Live time of every player, by state (index = pid).
    pub time: Vec<PlayerTime>,
    pub sightings: Vec<Sighting>,
    /// Aim decomposition of every shot (same index as `shots`).
    pub shot_aim: Vec<ShotAim>,
    /// Every line-of-sight period with per-tick aim (see [`Exposure`]).
    pub exposures: Vec<Exposure>,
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

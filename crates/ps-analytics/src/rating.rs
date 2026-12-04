//! S-Rating: a performance rating per match, separate from any ranking (Elo/MMR).
//!
//! Version `0.1-uncalibrated`: a transparent weighted mean of six components,
//! each divided by a reference value so that 1.00 means "reference level". The
//! reference values are provisional (orders of magnitude of 5v5 tactical
//! shooters), **not** calibrated on Project S data: there are not yet enough
//! real matches. They must be recalibrated from real data before the rating is
//! shown as a comparison between players (see `docs/s-rating.md`).

use crate::stats::PlayerStats;
use serde::{Deserialize, Serialize};

pub const VERSION: &str = "0.1-uncalibrated";

pub const REF_KPR: f64 = 0.68;
pub const REF_SURVIVAL: f64 = 0.32;
pub const REF_ADR: f64 = 75.0;
pub const REF_KAST: f64 = 0.70;
/// Weights: kills, survival, damage, KAST, opening duels, trades + clutches.
pub const WEIGHTS: [f64; 6] = [0.25, 0.15, 0.20, 0.15, 0.15, 0.10];
/// Below this many rounds the rating is not computed.
pub const MIN_ROUNDS: u32 = 5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rating {
    pub version: String,
    pub value: f64,
    /// Same order as [`WEIGHTS`]; each is 1.0 at the reference level.
    pub components: [f64; 6],
}

pub fn rating(s: &PlayerStats) -> Option<Rating> {
    if s.rounds < MIN_ROUNDS {
        return None;
    }
    let r = s.rounds as f64;
    let kills = s.kpr? / REF_KPR;
    let survival = s.survival? / REF_SURVIVAL;
    let damage = s.adr? / REF_ADR;
    let kast = s.kast? / REF_KAST;
    // Net opening duels per round, centred on 1.0 (±0.25 per round ⇒ ±1.0).
    let opening =
        (1.0 + 4.0 * (s.opening_kills as f64 - s.opening_deaths as f64) / r).clamp(0.0, 2.0);
    let clutch_won: u32 = s.clutches.iter().map(|c| c.won * c.opponents as u32).sum();
    let support = (1.0 + 4.0 * (s.trade_kills as f64 + clutch_won as f64) / r
        - 2.0 * s.team_kills as f64 / r)
        .clamp(0.0, 2.0);
    let components = [kills, survival, damage, kast, opening, support];
    let value = components
        .iter()
        .zip(WEIGHTS)
        .map(|(c, w)| c * w)
        .sum::<f64>();
    Some(Rating {
        version: VERSION.into(),
        value: (value * 100.0).round() / 100.0,
        components: components.map(|c| (c * 1000.0).round() / 1000.0),
    })
}

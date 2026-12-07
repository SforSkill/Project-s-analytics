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

/// S-Rating 0.2: fixes the defects of 0.1 found by the audit
/// (`ALGORITHM_VALIDATION.md`), still **uncalibrated** (experimental):
///
/// - **bounded**: every component goes through `c(x) = 2x / (x + ref)`:
///   1 at the reference, 0 at 0, under 2 whatever x (no hard clip, monotone;
///   0 deaths in a few rounds can no longer weigh 0.47 on its own);
/// - **no double counting**: kills are counted once (frag component); the
///   damage component counts only damage that did not end in the player's own
///   kill (damage to enemies another player finished, or who survived);
///   KAST is replaced by a support component counting only rounds with an
///   assist, a flash assist or a traded death **and no kill or survival**;
/// - **anti-farming**: a kill on a victim carrying under
///   [`FARM_VALUE`] credits while the killer's side carried at least
///   [`FARM_VALUE`] × 3 counts half;
/// - **support players**: non-lethal damage, support rounds and flash time
///   on enemies (utility component) carry 40 % of the weight;
/// - **uncertainty**: shrunk towards the reference (1.00) with a prior of
///   [`PRIOR_ROUNDS`] rounds: `(n·S + k) / (n + k)`; the raw value is kept.
///
/// The weights are a documented definition, not fitted coefficients: once a
/// validated round-win model exists, the impact rating replaces them by WPA
/// (`docs/s-rating.md`).
pub const VERSION_V2: &str = "0.2-uncalibrated";
pub const MIN_ROUNDS_V2: u32 = 10;
pub const PRIOR_ROUNDS: f64 = 10.0;
pub const FARM_VALUE: f64 = 1000.0;
pub const V2_REFS: [f64; 6] = [0.68, 40.0, 0.32, 0.12, 0.10, 1.5];
/// Frags, non-lethal damage, survival, support rounds, net openings, utility.
pub const V2_WEIGHTS: [f64; 6] = [0.25, 0.15, 0.15, 0.15, 0.15, 0.15];

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct V2Inputs {
    pub rounds: u32,
    /// Kills with the anti-farming weights (full = 1, farm = 0.5).
    pub weighted_kills: f64,
    pub non_lethal_damage: f64,
    pub rounds_survived: u32,
    pub support_rounds: u32,
    pub opening_kills: u32,
    pub opening_deaths: u32,
    pub enemy_flash_seconds: f64,
    pub utility_damage: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RatingV2 {
    pub version: String,
    /// Shrunk value (shown).
    pub value: f64,
    pub raw: f64,
    pub rounds: u32,
    pub components: [f64; 6],
}

pub fn bounded(x: f64, reference: f64) -> f64 {
    if x <= 0.0 {
        0.0
    } else {
        2.0 * x / (x + reference)
    }
}

pub fn rating_v2(i: &V2Inputs) -> Option<RatingV2> {
    if i.rounds < MIN_ROUNDS_V2 {
        return None;
    }
    let n = i.rounds as f64;
    let net_open = (i.opening_kills as f64 - i.opening_deaths as f64) / n;
    let components = [
        bounded(i.weighted_kills / n, V2_REFS[0]),
        bounded(i.non_lethal_damage / n, V2_REFS[1]),
        bounded(i.rounds_survived as f64 / n, V2_REFS[2]),
        bounded(i.support_rounds as f64 / n, V2_REFS[3]),
        // Net openings are signed: 1 + bounded excess, symmetric, in (0, 2).
        1.0 + net_open / (net_open.abs() + V2_REFS[4]),
        bounded(
            (i.enemy_flash_seconds + i.utility_damage / 25.0) / n,
            V2_REFS[5],
        ),
    ];
    let raw: f64 = components.iter().zip(V2_WEIGHTS).map(|(c, w)| c * w).sum();
    let value = (n * raw + PRIOR_ROUNDS) / (n + PRIOR_ROUNDS);
    let r3 = |x: f64| (x * 1000.0).round() / 1000.0;
    Some(RatingV2 {
        version: VERSION_V2.into(),
        value: (value * 100.0).round() / 100.0,
        raw: (raw * 100.0).round() / 100.0,
        rounds: i.rounds,
        components: components.map(r3),
    })
}

#[cfg(test)]
mod v2_tests {
    use super::*;

    fn base() -> V2Inputs {
        V2Inputs {
            rounds: 20,
            weighted_kills: 0.68 * 20.0,
            non_lethal_damage: 40.0 * 20.0,
            rounds_survived: (0.32f64 * 20.0) as u32,
            support_rounds: (0.12f64 * 20.0) as u32,
            opening_kills: 2,
            opening_deaths: 2,
            enemy_flash_seconds: 1.5 * 20.0,
            utility_damage: 0.0,
        }
    }

    #[test]
    fn reference_player_is_near_one_and_components_are_bounded() {
        let r = rating_v2(&base()).unwrap();
        assert!((r.raw - 1.0).abs() < 0.06, "{r:?}");
        // Never dead in 10 rounds: survival under 2, total far from 0.1's blow-up.
        let mut i = base();
        i.rounds = 10;
        i.rounds_survived = 10;
        i.weighted_kills = 30.0;
        let r = rating_v2(&i).unwrap();
        assert!(r.components.iter().all(|c| (0.0..2.0).contains(c)), "{r:?}");
        assert!(r.raw < 2.0);
    }

    #[test]
    fn support_player_can_beat_a_farmer_and_shrinkage_pulls_to_one() {
        let mut farmer = base();
        farmer.weighted_kills = 0.9 * 20.0 * 0.5; // farm kills count half
        farmer.non_lethal_damage = 10.0 * 20.0;
        farmer.support_rounds = 0;
        farmer.enemy_flash_seconds = 0.0;
        let mut support = base();
        support.weighted_kills = 0.5 * 20.0;
        support.non_lethal_damage = 60.0 * 20.0;
        support.support_rounds = 6;
        support.enemy_flash_seconds = 3.0 * 20.0;
        assert!(rating_v2(&support).unwrap().value > rating_v2(&farmer).unwrap().value);
        let r = rating_v2(&support).unwrap();
        assert!((r.value - 1.0).abs() < (r.raw - 1.0).abs());
        let mut few = base();
        few.rounds = 9;
        assert!(rating_v2(&few).is_none());
    }
}

//! Coach: deterministic advice drawn from the statistics of one match.
//!
//! Version `0.1`. No model, no language generation: each tip is a documented
//! rule on statistics computed by [`crate::stats`] or on the shot records,
//! with its sample size and up to [`MAX_EXAMPLES`] moments to open in the
//! replay. Thresholds either follow a rule of the simulation (accurate speed)
//! or compare the player to themself (first bullet against spray, opening
//! duels won against lost). None compares the player to a population: there
//! are no real matches to calibrate one yet. Rules and thresholds:
//! `docs/coach.md`. The text of each tip is written by the site, from `code`
//! and `params`.

use crate::model::*;
use crate::stats::{PlayerStats, in_live, live_rounds};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const VERSION: &str = "0.1";

/// No advice below this many rounds played.
pub const MIN_ROUNDS: u32 = 5;
pub const MAX_EXAMPLES: usize = 3;

/// `shooting_while_moving`: share of shots at or under the weapon's accurate speed.
pub const MOVING_MIN_SHOTS: u32 = 30;
pub const MOVING_MAX_ACCURATE_PCT: f64 = 0.70;

/// `spray_control`: accuracy after the first bullet against the first bullet.
pub const SPRAY_MIN_FIRST: u32 = 20;
pub const SPRAY_MIN_SPRAY: u32 = 40;
pub const SPRAY_MIN_DROP: f64 = 0.15;

/// `opening_duels_lost` / `opening_duels_won`.
pub const OPENING_MIN: u32 = 3;
pub const OPENING_RATIO: u32 = 2;

/// `team_flashes`.
pub const TEAM_FLASH_MIN: u32 = 3;

/// `team_damage`.
pub const TEAM_DAMAGE_MIN: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipKind {
    Strength,
    Improve,
}

/// A moment of the match the tip refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moment {
    pub round: u16,
    pub tick: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tip {
    pub code: String,
    pub kind: TipKind,
    /// Number of events the rule was evaluated on (shots, duels, flashes…).
    pub sample: u32,
    /// Values shown by the site; ratios are in 0–1.
    pub params: BTreeMap<String, f64>,
    pub examples: Vec<Moment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Coaching {
    pub version: String,
    pub tips: Vec<Tip>,
}

fn ratio(n: u32, d: u32) -> Option<f64> {
    (d > 0).then(|| n as f64 / d as f64)
}

/// Up to [`MAX_EXAMPLES`] moments, one per round, earliest rounds first.
fn pick(mut moments: Vec<Moment>) -> Vec<Moment> {
    moments.sort_by_key(|m| (m.round, m.tick));
    moments.dedup_by_key(|m| m.round);
    moments.truncate(MAX_EXAMPLES);
    moments
}

fn tip(code: &str, kind: TipKind, sample: u32, params: &[(&str, f64)], ex: Vec<Moment>) -> Tip {
    Tip {
        code: code.into(),
        kind,
        sample,
        params: params.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        examples: pick(ex),
    }
}

/// Advice for every player, in the order of `log.players` (and of `stats`).
pub fn coaching(log: &MatchLog, stats: &[PlayerStats]) -> Vec<Option<Coaching>> {
    let rounds: Vec<&RoundLog> = live_rounds(log).collect();
    let live = |round: u16, tick: u32| {
        rounds
            .iter()
            .find(|r| r.number == round)
            .is_some_and(|r| in_live(r, tick))
    };
    stats
        .iter()
        .map(|s| {
            (s.rounds >= MIN_ROUNDS).then(|| Coaching {
                version: VERSION.into(),
                tips: player_tips(log, s, &live),
            })
        })
        .collect()
}

fn player_tips(log: &MatchLog, s: &PlayerStats, live: &dyn Fn(u16, u32) -> bool) -> Vec<Tip> {
    let p = s.pid;
    let mut tips = Vec::new();

    // Shots, counted exactly as in `stats` (live only, a teammate hit is a miss).
    let shots: Vec<&ShotRec> = log
        .shots
        .iter()
        .filter(|x| x.shooter == p && live(x.round, x.tick))
        .collect();
    let hit = |x: &ShotRec| x.hit.as_ref().is_some_and(|h| !h.teammate);
    let count = |f: &dyn Fn(&ShotRec) -> bool| {
        let all = shots.iter().filter(|x| f(x)).count() as u32;
        let hits = shots.iter().filter(|x| f(x) && hit(x)).count() as u32;
        (all, hits)
    };

    // 1. Shooting above the weapon's accurate speed (rule of the simulation).
    let (still, still_hits) = count(&|x| x.accurate_speed);
    let (moving, moving_hits) = count(&|x| !x.accurate_speed);
    let total = still + moving;
    if total >= MOVING_MIN_SHOTS
        && let Some(pct) = ratio(still, total)
        && pct < MOVING_MAX_ACCURATE_PCT
    {
        let mut params = vec![("accurate_pct", pct)];
        if let Some(a) = ratio(moving_hits, moving) {
            params.push(("moving_accuracy", a));
        }
        if let Some(a) = ratio(still_hits, still) {
            params.push(("still_accuracy", a));
        }
        let ex = shots
            .iter()
            .filter(|x| !x.accurate_speed && !hit(x))
            .map(|x| Moment {
                round: x.round,
                tick: x.tick,
            })
            .collect();
        tips.push(tip(
            "shooting_while_moving",
            TipKind::Improve,
            total,
            &params,
            ex,
        ));
    }

    // 2. Accuracy falls after the first bullet of a spray.
    let (first, first_hits) = count(&|x| x.recoil_index < 1.0);
    let (spray, spray_hits) = count(&|x| x.recoil_index >= 1.0);
    if first >= SPRAY_MIN_FIRST
        && spray >= SPRAY_MIN_SPRAY
        && let (Some(fa), Some(sa)) = (ratio(first_hits, first), ratio(spray_hits, spray))
        && fa - sa >= SPRAY_MIN_DROP
    {
        let ex = shots
            .iter()
            .filter(|x| x.recoil_index >= 1.0 && !hit(x))
            .map(|x| Moment {
                round: x.round,
                tick: x.tick,
            })
            .collect();
        tips.push(tip(
            "spray_control",
            TipKind::Improve,
            first + spray,
            &[
                ("first_accuracy", fa),
                ("spray_accuracy", sa),
                ("spray_share", spray as f64 / (first + spray) as f64),
            ],
            ex,
        ));
    }

    // 3. Opening duels, compared with the player's own record. Same rule as
    // `stats`: the first kill of the round opens it, unless it is a team kill.
    let mut opening_won = Vec::new();
    let mut opening_lost = Vec::new();
    for r in log.rounds.iter().filter(|r| r.live_tick.is_some()) {
        let first = log
            .kills
            .iter()
            .find(|k| k.round == r.number && live(k.round, k.tick))
            .filter(|k| !k.team_kill);
        if let Some(k) = first {
            let m = Moment {
                round: k.round,
                tick: k.tick,
            };
            if k.killer == Some(p) {
                opening_won.push(m);
            } else if k.victim == p {
                opening_lost.push(m);
            }
        }
    }
    let (ok, od) = (s.opening_kills, s.opening_deaths);
    let params = [("won", ok as f64), ("lost", od as f64)];
    if od >= OPENING_MIN && od >= OPENING_RATIO * ok {
        tips.push(tip(
            "opening_duels_lost",
            TipKind::Improve,
            ok + od,
            &params,
            opening_lost,
        ));
    } else if ok >= OPENING_MIN && ok >= OPENING_RATIO * od {
        tips.push(tip(
            "opening_duels_won",
            TipKind::Strength,
            ok + od,
            &params,
            opening_won,
        ));
    }

    // 4. Flashes that blind more teammates than opponents.
    if s.teammates_flashed >= TEAM_FLASH_MIN && s.teammates_flashed > s.enemies_flashed {
        let ex = log
            .flashes
            .iter()
            .filter(|f| f.thrower == Some(p) && f.victim != p && f.enemy == Some(false))
            .filter(|f| live(f.round, f.tick))
            .map(|f| Moment {
                round: f.round,
                tick: f.tick,
            })
            .collect();
        tips.push(tip(
            "team_flashes",
            TipKind::Improve,
            s.teammates_flashed + s.enemies_flashed,
            &[
                ("teammates", s.teammates_flashed as f64),
                ("enemies", s.enemies_flashed as f64),
            ],
            ex,
        ));
    }

    // 5. Damage to teammates.
    if s.team_damage >= TEAM_DAMAGE_MIN || s.team_kills > 0 {
        let ex = log
            .damages
            .iter()
            .filter(|d| d.attacker == Some(p) && d.team_damage && live(d.round, d.tick))
            .map(|d| Moment {
                round: d.round,
                tick: d.tick,
            })
            .collect();
        tips.push(tip(
            "team_damage",
            TipKind::Improve,
            s.rounds,
            &[
                ("damage", s.team_damage as f64),
                ("team_kills", s.team_kills as f64),
            ],
            ex,
        ));
    }

    tips
}

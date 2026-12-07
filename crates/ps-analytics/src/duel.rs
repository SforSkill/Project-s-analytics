//! Duel Detection (E-016) and Expected Duel (xD, DAE): F-015, F-019.
//!
//! A duel is a pair of opposing players with line of sight on each other:
//! it starts at the first tick one of them sees the other (from the
//! [`Exposure`]s) and is decided by the first kill between them within
//! [`crate::model::DUEL_WINDOW_S`] after the later of the two exposures
//! started (one-sided exposures count: an enemy who never saw his killer
//! lost a duel he could not take). Undecided duels are kept with no winner
//! and do not enter the win counts.
//!
//! Features are read at the duel start only (no information from later
//! ticks), from the side of `a`, the player listed first (the lower pid):
//! the model is symmetric by construction because every duel is recorded
//! once per side when building the training rows.

use crate::learn::{Logistic, Row};
use crate::model::*;
use crate::state::sample_at;
use serde::{Deserialize, Serialize};

pub const DUEL_FEATURES: [&str; 12] = [
    "log_distance",
    "health_diff_100",
    "armor_diff_100",
    "weapon_value_diff_1000",
    "first_sight_ms",
    "mutual",
    "error_self",
    "error_enemy",
    "speed_self_100",
    "speed_enemy_100",
    "blind_diff",
    "height_diff_100",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Duel {
    pub a: Pid,
    pub b: Pid,
    pub round: u16,
    pub start: u32,
    /// Winner (killer of the other) within the window, if any.
    pub winner: Option<Pid>,
    pub decided_tick: Option<u32>,
    /// Features from `a`'s side, at `start`.
    pub features: Vec<f64>,
    /// `a` moved into the duel (above the walk speed at the start) while
    /// `b` held: a duel `a` chose to take.
    pub a_peeked: bool,
    pub b_peeked: bool,
}

/// Mirror of the features: the same duel from `b`'s side.
pub fn mirror(f: &[f64]) -> Vec<f64> {
    vec![
        f[0], -f[1], -f[2], -f[3], -f[4], f[5], f[7], f[6], f[9], f[8], -f[10], -f[11],
    ]
}

/// Weapon value of a sampled weapon id, from the catalog prices.
pub type Prices<'a> = &'a dyn Fn(u8) -> f64;

/// Detects every duel of the match.
pub fn duels(log: &MatchLog, prices: Prices) -> Vec<Duel> {
    let rate = log.tick_rate as f64;
    let window = (DUEL_WINDOW_S * rate).round() as u32;
    // Pairs → exposures (observer, enemy).
    let mut out: Vec<Duel> = Vec::new();
    let mut used = vec![false; log.exposures.len()];
    for (i, x) in log.exposures.iter().enumerate() {
        if used[i]
            || x.frames
                .first()
                .is_none_or(|f| !f.observer_alive || !f.enemy_alive)
        {
            continue;
        }
        used[i] = true;
        // The reverse exposure overlapping this one, if any.
        let rev = log.exposures.iter().enumerate().find(|(j, y)| {
            !used[*j]
                && y.observer == x.enemy
                && y.enemy == x.observer
                && y.start <= x.end + window
                && x.start <= y.end + window
        });
        let (y, ystart) = match rev {
            Some((j, y)) => {
                used[j] = true;
                (Some(y), Some(y.start))
            }
            None => (None, None),
        };
        let start = x.start.min(ystart.unwrap_or(u32::MAX));
        let later = x.start.max(ystart.unwrap_or(x.start));
        let (a, b) = if x.observer < x.enemy {
            (x.observer, x.enemy)
        } else {
            (x.enemy, x.observer)
        };
        let k = log
            .kills
            .iter()
            .filter(|k| k.tick >= start && k.tick <= later + window)
            .find(|k| {
                (k.victim == a && k.killer == Some(b))
                    || (k.victim == b && k.killer == Some(a))
                    || k.victim == a
                    || k.victim == b
            });
        let winner = k.and_then(|k| {
            if k.killer == Some(a) && k.victim == b {
                Some(a)
            } else if k.killer == Some(b) && k.victim == a {
                Some(b)
            } else {
                None
            }
        });
        // Exposures from each side.
        let (xa, xb) = if x.observer == a {
            (Some(x), y)
        } else {
            (y, Some(x))
        };
        let err_at = |e: Option<&Exposure>| -> f64 {
            e.and_then(|e| e.frames.iter().find(|f| f.tick >= start))
                .map(|f| f.error as f64)
                .unwrap_or(90.0)
                .min(90.0)
        };
        let s = sample_at(&log.track, start);
        let get = |p: Pid| {
            s.and_then(|s| s.get(p as usize))
                .copied()
                .unwrap_or_default()
        };
        let (sa, sb) = (get(a), get(b));
        let speed = |e: Option<&Exposure>, own: bool| -> f64 {
            e.and_then(|e| e.frames.iter().find(|f| f.tick >= start))
                .map(|f| if own { f.observer_speed } else { f.enemy_speed } as f64)
                .unwrap_or(0.0)
        };
        let va = xa
            .map(|_| speed(xa, true))
            .unwrap_or_else(|| speed(xb, false));
        let vb = xb
            .map(|_| speed(xb, true))
            .unwrap_or_else(|| speed(xa, false));
        let first_a = xa.map(|e| e.start).unwrap_or(u32::MAX);
        let first_b = xb.map(|e| e.start).unwrap_or(u32::MAX);
        let adv_ticks = (first_b.min(later + window) as i64 - first_a.min(later + window) as i64)
            .clamp(-(window as i64), window as i64);
        let distance = xa
            .or(xb)
            .and_then(|e| e.frames.first())
            .map(|f| f.distance as f64)
            .unwrap_or(1000.0);
        let blind = |s: &PlayerSample| {
            if s.flags & flags::FLASHED != 0 {
                1.0
            } else {
                0.0
            }
        };
        let features = vec![
            distance.max(16.0).ln(),
            (sa.health as f64 - sb.health as f64) / 100.0,
            (sa.armor as f64 - sb.armor as f64) / 100.0,
            (prices(sa.weapon) - prices(sb.weapon)) / 1000.0,
            adv_ticks as f64 * 1000.0 / rate,
            if xa.is_some() && xb.is_some() {
                1.0
            } else {
                0.0
            },
            err_at(xa),
            err_at(xb),
            va / 100.0,
            vb / 100.0,
            blind(&sa) - blind(&sb),
            (sa.pos[1] - sb.pos[1]) as f64 / 100.0,
        ];
        // Walking speed of the simulation: 0.52 × 250 u/s ≈ 130 u/s.
        let peek = 135.0;
        out.push(Duel {
            a,
            b,
            round: x.round,
            start,
            winner,
            decided_tick: k.map(|k| k.tick),
            features,
            a_peeked: va > peek && vb <= peek,
            b_peeked: vb > peek && va <= peek,
        });
    }
    out.sort_by_key(|d| (d.start, d.a, d.b));
    out
}

/// Training rows: every decided duel, once from each side.
pub fn duel_rows(duels: &[Duel], group: &str, time: u64) -> Vec<Row> {
    let mut rows = Vec::new();
    for d in duels {
        let Some(w) = d.winner else { continue };
        rows.push(Row {
            x: d.features.clone(),
            y: w == d.a,
            group: group.into(),
            time,
        });
        rows.push(Row {
            x: mirror(&d.features),
            y: w == d.b,
            group: group.into(),
            time,
        });
    }
    rows
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerDuels {
    pub pid: Pid,
    pub duels: u32,
    pub decided: u32,
    pub wins: u32,
    /// Σ xD over decided duels (Expected Duel Wins).
    pub expected_wins: f64,
    pub favorable: u32,
    pub favorable_won: u32,
    pub unfavorable: u32,
    pub unfavorable_won: u32,
    /// Duels this player chose to take (peeked while the enemy held): count
    /// and Σ xD (selection quality = mean xD of chosen duels).
    pub chosen: u32,
    pub chosen_xd: f64,
    /// Decided duels with xD ≥ 0.6 that were lost (Lost Advantage).
    pub lost_advantage: u32,
}

impl PlayerDuels {
    /// Duel Wins Above Expected (DAE).
    pub fn dae(&self) -> f64 {
        self.wins as f64 - self.expected_wins
    }
}

pub const FAVORABLE: f64 = 0.6;
pub const UNFAVORABLE: f64 = 0.4;

/// Per-player xD aggregates with a fitted model.
pub fn player_duels(log: &MatchLog, duels: &[Duel], model: &Logistic) -> Vec<PlayerDuels> {
    let mut out: Vec<PlayerDuels> = log
        .players
        .iter()
        .map(|p| PlayerDuels {
            pid: p.pid,
            ..Default::default()
        })
        .collect();
    for d in duels {
        let pa = model.predict(&d.features);
        let pb = model.predict(&mirror(&d.features));
        // Symmetrised: the two sides of the same duel add up to one.
        let xa = (pa + 1.0 - pb) / 2.0;
        for (p, x, peeked) in [(d.a, xa, d.a_peeked), (d.b, 1.0 - xa, d.b_peeked)] {
            let s = &mut out[p as usize];
            s.duels += 1;
            if peeked {
                s.chosen += 1;
                s.chosen_xd += x;
            }
            let Some(w) = d.winner else { continue };
            let won = w == p;
            s.decided += 1;
            s.expected_wins += x;
            if won {
                s.wins += 1;
            }
            if x >= FAVORABLE {
                s.favorable += 1;
                if won {
                    s.favorable_won += 1;
                } else {
                    s.lost_advantage += 1;
                }
            }
            if x <= UNFAVORABLE {
                s.unfavorable += 1;
                if won {
                    s.unfavorable_won += 1;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_is_an_involution_and_swaps_sides() {
        let f: Vec<f64> = (0..12).map(|i| i as f64 + 0.5).collect();
        assert_eq!(mirror(&mirror(&f)), f);
        let m = mirror(&f);
        assert_eq!((m[6], m[7]), (f[7], f[6]));
        assert_eq!(m[1], -f[1]);
        assert_eq!(m[0], f[0]);
    }

    #[test]
    fn rows_are_recorded_from_both_sides() {
        let d = Duel {
            a: 0,
            b: 1,
            round: 1,
            start: 10,
            winner: Some(1),
            decided_tick: Some(20),
            features: vec![1.0; 12],
            a_peeked: false,
            b_peeked: true,
        };
        let rows = duel_rows(&[d.clone(), Duel { winner: None, ..d }], "m", 0);
        assert_eq!(rows.len(), 2);
        assert!(!rows[0].y && rows[1].y);
    }
}

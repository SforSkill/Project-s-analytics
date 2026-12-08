//! Sub-scores S-Aim, S-Movement… (analysis v4, `docs/s-scores.md`).
//!
//! No coefficient is chosen by hand: each component compares the player to
//! the **lobby mean of the same match** with the bounded transform of
//! S-Rating 0.2, `c = 2x / (x + m)` (higher is better) or `2m / (x + m)`
//! (lower is better). 1.00 is the lobby mean, the value stays in [0, 2).
//! A sub-score is the plain mean of its available components (equal weights,
//! documented, not fitted) and needs at least [`MIN_PARTS`] of them; a
//! component needs [`MIN_SAMPLE`] observations for the player.
//!
//! The lobby reference makes the scores comparable within a match and
//! self-normalising across maps and versions (contextual normalisation), but
//! not across lobbies of different strength: once enough human matches
//! exist, the reference becomes the population of the pool.
//!
//! Model-based metrics are never used (a sub-score never depends on an
//! experimental model). Components are summed over matches as
//! `(Σ rounds·S, Σ rounds)`: a round-weighted mean.

use crate::registry::Comp;
use std::collections::BTreeMap;

pub const MIN_PARTS: usize = 2;
pub const MIN_SAMPLE: f64 = 5.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Better {
    Higher,
    Lower,
}

#[derive(Clone, Copy, Debug)]
pub enum Read {
    /// `n / d` of a ratio component; the sample is `d`.
    Ratio,
    /// Median of the pooled samples (uncensored only); the sample is their count.
    Median,
}

pub struct Part {
    pub metric: &'static str,
    pub read: Read,
    pub better: Better,
}

const fn hi(metric: &'static str) -> Part {
    Part {
        metric,
        read: Read::Ratio,
        better: Better::Higher,
    }
}
const fn lo(metric: &'static str) -> Part {
    Part {
        metric,
        read: Read::Ratio,
        better: Better::Lower,
    }
}
const fn med_lo(metric: &'static str) -> Part {
    Part {
        metric,
        read: Read::Median,
        better: Better::Lower,
    }
}

pub struct SubScore {
    pub id: &'static str,
    pub parts: &'static [Part],
}

/// The sub-scores and their components (all model-free).
pub const SUBSCORES: &[SubScore] = &[
    SubScore {
        id: "rating.s_aim",
        parts: &[
            hi("aim.first_shot_hit_rate"),
            hi("aim.head_hit_rate"),
            hi("aim.engagement_kill_rate"),
            hi("aim.time_on_target"),
            hi("aim.flick_accuracy"),
            hi("aim.tracking_on_target"),
            med_lo("aim.shot_aim_error"),
        ],
    },
    SubScore {
        id: "rating.s_movement",
        parts: &[
            hi("movement.counter_strafe_rate"),
            hi("movement.accurate_speed_rate"),
            lo("movement.moving_shot_rate"),
            med_lo("movement.stop_to_shot"),
        ],
    },
    SubScore {
        id: "rating.s_position",
        parts: &[
            lo("positioning.isolated_death_rate"),
            lo("positioning.multi_exposure_death_rate"),
            hi("crosshair.preaim_rate"),
            med_lo("crosshair.error"),
        ],
    },
    SubScore {
        id: "rating.s_impact",
        parts: &[
            hi("general.kpr"),
            hi("general.adr"),
            hi("general.multikill_rate"),
            hi("opening.success_rate"),
            hi("clutch.win_rate"),
        ],
    },
    SubScore {
        id: "rating.s_decision",
        parts: &[
            lo("death.cause_decision"),
            lo("death.cause_economy"),
            lo("utility.unused_value_per_death"),
        ],
    },
    SubScore {
        id: "rating.s_space",
        parts: &[
            hi("opening.attempt_rate"),
            hi("space.attention_time"),
            hi("objective.plant_rate"),
        ],
    },
    SubScore {
        id: "rating.s_team",
        parts: &[
            hi("trading.traded_death_rate"),
            hi("trading.trade_kills_per_round"),
            hi("teamplay.cover_rate"),
            hi("general.apr"),
            lo("teamplay.interference_score"),
        ],
    },
    SubScore {
        id: "rating.s_awareness",
        parts: &[
            lo("awareness.blindside_death_rate"),
            lo("awareness.unaddressed_threats"),
            lo("death.cause_awareness"),
        ],
    },
    SubScore {
        id: "rating.s_utility",
        parts: &[
            hi("utility.enemies_flashed_per_round"),
            hi("utility.blind_time_per_flash"),
            hi("utility.damage_per_round"),
            hi("utility.flash_conversion"),
            lo("utility.teammates_flashed_per_round"),
        ],
    },
    SubScore {
        id: "rating.s_economy",
        parts: &[
            hi("economy.damage_per_1000"),
            hi("economy.value_ratio"),
            hi("economy.upset_rate"),
        ],
    },
    SubScore {
        id: "rating.s_adapt",
        parts: &[
            hi("adapt.after_loss_kast"),
            lo("adapt.position_repeat_rate"),
            hi("adapt.after_streak_kast"),
        ],
    },
];

/// The value of one component for one player, if observed enough.
pub fn value(
    part: &Part,
    comps: &BTreeMap<String, Comp>,
    samples: &BTreeMap<String, Vec<f32>>,
) -> Option<f64> {
    match part.read {
        Read::Ratio => {
            let c = comps.get(part.metric)?;
            let d = c.d?;
            (d >= MIN_SAMPLE).then(|| c.n / d)
        }
        Read::Median => {
            let mut v: Vec<f64> = samples
                .get(part.metric)?
                .iter()
                .filter(|x| **x >= 0.0)
                .map(|x| *x as f64)
                .collect();
            if (v.len() as f64) < MIN_SAMPLE {
                return None;
            }
            v.sort_by(|a, b| a.total_cmp(b));
            let n = v.len();
            Some(if n % 2 == 1 {
                v[n / 2]
            } else {
                (v[n / 2 - 1] + v[n / 2]) / 2.0
            })
        }
    }
}

/// Bounded comparison to the lobby mean `m`; `None` when both are 0.
pub fn compare(x: f64, m: f64, better: Better) -> Option<f64> {
    let (x, m) = (x.max(0.0), m.max(0.0));
    if x + m <= 0.0 {
        return None;
    }
    Some(match better {
        Better::Higher => 2.0 * x / (x + m),
        Better::Lower => 2.0 * m / (x + m),
    })
}

/// One player's sub-score in one match, with the components it used.
#[derive(Debug, Clone, PartialEq)]
pub struct Scored {
    pub value: f64,
    pub parts: Vec<(&'static str, f64)>,
}

/// Sub-scores of every player of a match. `players[i]` = (comps, samples,
/// live rounds). Returns, per player, sub-score id → result.
pub fn subscores(
    players: &[(&BTreeMap<String, Comp>, &BTreeMap<String, Vec<f32>>, f64)],
) -> Vec<BTreeMap<&'static str, Scored>> {
    let mut out = vec![BTreeMap::new(); players.len()];
    for s in SUBSCORES {
        // Lobby means of each component (players who have it).
        let vals: Vec<Vec<Option<f64>>> = s
            .parts
            .iter()
            .map(|p| players.iter().map(|(c, sm, _)| value(p, c, sm)).collect())
            .collect();
        let means: Vec<Option<f64>> = vals
            .iter()
            .map(|v| {
                let got: Vec<f64> = v.iter().flatten().copied().collect();
                (got.len() >= 2).then(|| got.iter().sum::<f64>() / got.len() as f64)
            })
            .collect();
        for (i, (_, _, rounds)) in players.iter().enumerate() {
            if *rounds <= 0.0 {
                continue;
            }
            let parts: Vec<(&'static str, f64)> = s
                .parts
                .iter()
                .enumerate()
                .filter_map(|(j, p)| {
                    let c = compare(vals[j][i]?, means[j]?, p.better)?;
                    Some((p.metric, c))
                })
                .collect();
            if parts.len() >= MIN_PARTS {
                let value = parts.iter().map(|(_, c)| c).sum::<f64>() / parts.len() as f64;
                out[i].insert(s.id, Scored { value, parts });
            }
        }
    }
    out
}

/// Registry component of a sub-score: `(rounds · S, rounds)`.
pub fn comp(s: &Scored, rounds: f64) -> Comp {
    Comp {
        n: s.value * rounds,
        d: Some(rounds),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ratio(n: f64, d: f64) -> Comp {
        Comp {
            n,
            d: Some(d),
            ..Default::default()
        }
    }

    #[test]
    fn compare_is_bounded_and_one_at_the_mean() {
        assert_eq!(compare(0.5, 0.5, Better::Higher), Some(1.0));
        assert_eq!(compare(0.5, 0.5, Better::Lower), Some(1.0));
        assert_eq!(compare(0.0, 0.5, Better::Higher), Some(0.0));
        assert_eq!(compare(0.0, 0.5, Better::Lower), Some(2.0));
        assert!(compare(1e9, 1.0, Better::Higher).unwrap() < 2.0);
        assert_eq!(compare(0.0, 0.0, Better::Higher), None);
    }

    #[test]
    fn subscores_compare_to_the_lobby_and_need_two_parts() {
        let empty = BTreeMap::new();
        let mk = |a: f64, b: f64| {
            let mut m = BTreeMap::new();
            m.insert("economy.damage_per_1000".to_string(), ratio(a, 10.0));
            m.insert("economy.value_ratio".to_string(), ratio(b, 10.0));
            m
        };
        let (p0, p1) = (mk(30.0, 10.0), mk(10.0, 10.0));
        // Too small a sample: ignored.
        let mut p2 = BTreeMap::new();
        p2.insert("economy.value_ratio".to_string(), ratio(1.0, 2.0));
        let got = subscores(&[
            (&p0, &empty, 20.0),
            (&p1, &empty, 20.0),
            (&p2, &empty, 20.0),
        ]);
        let s0 = &got[0]["rating.s_economy"];
        // mean dpk = 2, p0 = 3 → 2·3/5 = 1.2 ; value ratio equal → 1.0.
        assert!((s0.value - 1.1).abs() < 1e-12, "{s0:?}");
        let s1 = &got[1]["rating.s_economy"];
        assert!((s1.value - (2.0 / 3.0 + 1.0) / 2.0).abs() < 1e-12);
        assert!(!got[2].contains_key("rating.s_economy"));
        assert_eq!(comp(s0, 20.0).n, 22.0);
    }
}

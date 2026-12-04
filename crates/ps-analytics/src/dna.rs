//! Player DNA: a player's style as a vector of percentiles on fixed axes,
//! against a population of players, with the reliability of every axis.
//!
//! Version `0.1`. Each axis is a ratio of sums from [`PlayerStats`] (one match
//! or the sums of several, see [`DnaCounts`]); its percentile is computed only
//! when the player's sample reaches the axis minimum **and** the population
//! holds at least [`MIN_POPULATION`] players. Without human matches there is
//! no population: every percentile is then `None` and the DNA shows the raw
//! values only. Axes and minimums: `docs/statistics.md`, « ADN joueur ».

use crate::inference::{Reliability, percentile_rank, reliability};
use crate::stats::PlayerStats;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const VERSION: &str = "0.1";

/// No percentile against fewer players than this.
pub const MIN_POPULATION: usize = 30;
/// No similarity on fewer common axes than this.
pub const MIN_COMMON_AXES: usize = 4;

/// The axes: (id, unit of the sample, minimum sample).
pub const AXES: [(&str, &str, f64); 10] = [
    ("kills_per_round", "rounds", 20.0),
    ("damage_per_round", "rounds", 20.0),
    ("survival", "rounds", 20.0),
    ("opening_rate", "rounds", 20.0),
    ("opening_success", "opening duels", 10.0),
    ("trade_rate", "rounds", 20.0),
    ("first_bullet_accuracy", "first bullets", 50.0),
    ("head_hit_share", "hits", 50.0),
    ("accurate_speed_share", "shots", 100.0),
    ("enemies_flashed_per_round", "rounds", 20.0),
];

/// Additive counts behind the axes: summed over matches, never averaged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct DnaCounts {
    pub rounds: u32,
    pub kills: u32,
    pub damage: u32,
    pub rounds_survived: u32,
    pub opening_kills: u32,
    pub opening_deaths: u32,
    pub trade_kills: u32,
    pub first_shots: u32,
    pub first_hits: u32,
    pub hits: u32,
    pub head_hits: u32,
    pub shots: u32,
    pub accurate_shots: u32,
    pub enemies_flashed: u32,
}

impl DnaCounts {
    pub fn from_stats(s: &PlayerStats) -> DnaCounts {
        DnaCounts {
            rounds: s.rounds,
            kills: s.kills,
            damage: s.damage,
            rounds_survived: s.counts.rounds_survived,
            opening_kills: s.opening_kills,
            opening_deaths: s.opening_deaths,
            trade_kills: s.trade_kills,
            first_shots: s.counts.first_shots,
            first_hits: s.counts.first_hits,
            hits: s.hits,
            head_hits: s.counts.head_hits,
            shots: s.shots,
            accurate_shots: s.counts.accurate_shots,
            enemies_flashed: s.enemies_flashed,
        }
    }

    pub fn add(&mut self, o: &DnaCounts) {
        self.rounds += o.rounds;
        self.kills += o.kills;
        self.damage += o.damage;
        self.rounds_survived += o.rounds_survived;
        self.opening_kills += o.opening_kills;
        self.opening_deaths += o.opening_deaths;
        self.trade_kills += o.trade_kills;
        self.first_shots += o.first_shots;
        self.first_hits += o.first_hits;
        self.hits += o.hits;
        self.head_hits += o.head_hits;
        self.shots += o.shots;
        self.accurate_shots += o.accurate_shots;
        self.enemies_flashed += o.enemies_flashed;
    }

    /// (value, sample) of every axis, in the order of [`AXES`]; the value is
    /// `None` when the denominator is 0.
    pub fn values(&self) -> [(Option<f64>, f64); 10] {
        let r = |n: u32, d: u32| ((d > 0).then(|| n as f64 / d as f64), d as f64);
        let duels = self.opening_kills + self.opening_deaths;
        [
            r(self.kills, self.rounds),
            r(self.damage, self.rounds),
            r(self.rounds_survived, self.rounds),
            r(duels, self.rounds),
            r(self.opening_kills, duels),
            r(self.trade_kills, self.rounds),
            r(self.first_hits, self.first_shots),
            r(self.head_hits, self.hits),
            r(self.accurate_shots, self.shots),
            r(self.enemies_flashed, self.rounds),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DnaAxis {
    pub id: String,
    pub value: Option<f64>,
    pub sample: f64,
    pub reliability: Reliability,
    /// Percentile among the population (0–1); `None` under the axis minimum
    /// or under [`MIN_POPULATION`] players.
    pub percentile: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dna {
    pub version: String,
    pub axes: Vec<DnaAxis>,
}

/// The DNA of `counts` against `population` (axis id → values of the other
/// players, each already above the axis minimum).
pub fn dna(counts: &DnaCounts, population: &BTreeMap<String, Vec<f64>>) -> Dna {
    let axes = AXES
        .iter()
        .zip(counts.values())
        .map(|(&(id, _, min), (value, sample))| {
            let rel = reliability(sample, min);
            let ranked = matches!(rel, Reliability::Low | Reliability::Good);
            let percentile = value
                .filter(|_| ranked)
                .and_then(|v| {
                    let pop = population.get(id)?;
                    (pop.len() >= MIN_POPULATION).then_some((v, pop))
                })
                .and_then(|(v, pop)| percentile_rank(v, pop));
            DnaAxis {
                id: id.into(),
                value,
                sample,
                reliability: rel,
                percentile,
            }
        })
        .collect();
    Dna {
        version: VERSION.into(),
        axes,
    }
}

fn percentiles(d: &Dna) -> BTreeMap<&str, f64> {
    d.axes
        .iter()
        .filter_map(|a| Some((a.id.as_str(), a.percentile?)))
        .collect()
}

/// Cosine similarity of two DNAs on their common ranked axes, percentiles
/// centred on 0.5 (−1: opposite styles, 1: same style). `None` under
/// [`MIN_COMMON_AXES`] common axes or when a player is exactly median on all.
pub fn similarity(a: &Dna, b: &Dna) -> Option<f64> {
    let (pa, pb) = (percentiles(a), percentiles(b));
    let common: Vec<(f64, f64)> = pa
        .iter()
        .filter_map(|(k, x)| Some((x - 0.5, pb.get(k)? - 0.5)))
        .collect();
    if common.len() < MIN_COMMON_AXES {
        return None;
    }
    let dot: f64 = common.iter().map(|(x, y)| x * y).sum();
    let na: f64 = common.iter().map(|(x, _)| x * x).sum::<f64>().sqrt();
    let nb: f64 = common.iter().map(|(_, y)| y * y).sum::<f64>().sqrt();
    (na > 0.0 && nb > 0.0).then(|| dot / (na * nb))
}

/// The `k` ranked axes furthest from the median: (id, percentile), most
/// distinctive first, ties by id.
pub fn traits(d: &Dna, k: usize) -> Vec<(String, f64)> {
    let mut v: Vec<(String, f64)> = percentiles(d)
        .into_iter()
        .map(|(id, p)| (id.to_string(), p))
        .collect();
    v.sort_by(|a, b| {
        (b.1 - 0.5)
            .abs()
            .total_cmp(&(a.1 - 0.5).abs())
            .then(a.0.cmp(&b.0))
    });
    v.truncate(k);
    v
}

//! Consistency checks between what was derived and what the simulation itself
//! counted. A failed check means a bug in the collector or in a formula.

use crate::model::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Validation {
    pub checks: Vec<Check>,
}

impl Validation {
    pub fn ok(&self) -> bool {
        self.checks.iter().all(|c| c.ok)
    }

    /// The re-simulation reached the native state the server recorded at
    /// every checkpoint (replays written before PSRP v2 have none).
    pub fn push_native_state(&mut self, checks: u32, mismatch: Option<u32>) {
        let detail = match mismatch {
            Some(t) => format!("re-simulated state differs from the server's at tick {t}"),
            None if checks == 0 => "no native state hash in this replay (older recorder)".into(),
            None => format!("{checks} native states reproduced exactly"),
        };
        self.push("native_state", mismatch.is_none(), detail);
    }

    fn push(&mut self, name: &str, ok: bool, detail: String) {
        self.checks.push(Check {
            name: name.into(),
            ok,
            detail,
        });
    }
}

/// Counters re-derived from the event log with the simulation's own rules
/// (`Sim::apply_damage`): a team kill removes a kill (never below 0), damage
/// counts every hit including team and self damage, an assist is credited on
/// every death that has one.
pub fn derived_counters(log: &MatchLog) -> Vec<SimCounters> {
    let mut c = vec![SimCounters::default(); log.players.len()];
    for k in &log.kills {
        c[k.victim as usize].deaths += 1;
        if let Some(a) = k.assister {
            c[a as usize].assists += 1;
        }
        if let Some(p) = k.killer {
            let x = &mut c[p as usize];
            if k.team_kill {
                x.kills = x.kills.saturating_sub(1);
            } else {
                x.kills += 1;
                if k.headshot {
                    x.headshots += 1;
                }
            }
        }
    }
    for d in &log.damages {
        if let Some(a) = d.attacker {
            c[a as usize].damage += d.amount as u32;
        }
    }
    c
}

pub fn validate(log: &MatchLog, meta: &MatchMeta, clamped: u32) -> Validation {
    let mut v = Validation::default();
    v.push(
        "complete_file",
        !meta.truncated,
        if meta.truncated {
            "replay cut before its end: data stops at the last complete frame".into()
        } else {
            "every frame checksum is valid".into()
        },
    );
    let derived = derived_counters(log);
    let mut diffs = Vec::new();
    for (pid, (d, s)) in derived.iter().zip(&log.sim_stats).enumerate() {
        let Some(s) = s else { continue };
        for (name, a, b) in [
            ("kills", d.kills, s.kills),
            ("deaths", d.deaths, s.deaths),
            ("assists", d.assists, s.assists),
            ("headshots", d.headshots, s.headshots),
            ("damage", d.damage, s.damage),
        ] {
            if a != b {
                diffs.push(format!(
                    "{}: {name} derived {a} ≠ sim {b}",
                    log.players[pid].name
                ));
            }
        }
    }
    v.push(
        "counters_match_simulation",
        diffs.is_empty(),
        if diffs.is_empty() {
            format!(
                "kills, deaths, assists, headshots and damage of {} players",
                derived.len()
            )
        } else {
            diffs.join("; ")
        },
    );
    let mut wins = [0u16; 2];
    for r in &log.rounds {
        if let Some(s) = r.winner_squad {
            wins[s as usize & 1] += 1;
        }
    }
    v.push(
        "score_matches_rounds",
        wins == meta.score,
        format!("round winners {wins:?}, final score {:?}", meta.score),
    );
    let mut gaps = 0;
    for w in log.track.samples.windows(2) {
        if w[1].0 != w[0].0 + log.track.every {
            gaps += 1;
        }
    }
    v.push(
        "track_continuous",
        gaps == 0,
        format!(
            "{} samples every {} ticks, {gaps} gaps",
            log.track.samples.len(),
            log.track.every
        ),
    );
    v.push(
        "positions_in_range",
        clamped == 0,
        format!("{clamped} coordinates outside the i16 range of the web track"),
    );
    let mut order = 0;
    for w in log.kills.windows(2) {
        if w[1].tick < w[0].tick {
            order += 1;
        }
    }
    v.push(
        "events_ordered",
        order == 0,
        format!("{order} kills out of order"),
    );
    v
}

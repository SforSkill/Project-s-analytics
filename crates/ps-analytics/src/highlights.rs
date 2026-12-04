//! Highlights detected from real kills of the match. Each one points to the
//! ticks to open in the replay.

use crate::model::*;
use crate::stats::{RoundFacts, clutches, round_facts};
use serde::{Deserialize, Serialize};

/// Seconds of context shown before the first and after the last action.
pub const LEAD_S: f64 = 3.0;
pub const TAIL_S: f64 = 2.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Highlight {
    pub kind: String,
    pub pid: Pid,
    pub round: u16,
    pub start_tick: u32,
    pub end_tick: u32,
    pub kills: u32,
    /// For clutches: number of opponents.
    pub opponents: Option<u8>,
    /// Ordering score (higher = more remarkable).
    pub score: u32,
}

fn span(log: &MatchLog, first: u32, last: u32) -> (u32, u32) {
    let r = log.tick_rate as f64;
    (
        first.saturating_sub((LEAD_S * r) as u32),
        last + (TAIL_S * r) as u32,
    )
}

fn round_highlights(log: &MatchLog, f: &RoundFacts, out: &mut Vec<Highlight>) {
    let mut by: Vec<(Pid, Vec<u32>)> = Vec::new();
    for k in &f.kills {
        let Some(p) = k.killer.filter(|_| !k.team_kill) else {
            continue;
        };
        match by.iter_mut().find(|(q, _)| *q == p) {
            Some((_, v)) => v.push(k.tick),
            None => by.push((p, vec![k.tick])),
        }
    }
    for (pid, ticks) in &by {
        let n = ticks.len() as u32;
        let side_opponents = if f.attack.contains(pid) {
            f.defense.len()
        } else {
            f.attack.len()
        } as u32;
        let ace = side_opponents >= 3 && n >= side_opponents;
        if n >= 3 || ace {
            let (a, b) = span(log, ticks[0], *ticks.last().unwrap());
            out.push(Highlight {
                kind: if ace { "ace" } else { "multi_kill" }.into(),
                pid: *pid,
                round: f.number,
                start_tick: a,
                end_tick: b,
                kills: n,
                opponents: None,
                score: n * 10 + if ace { 20 } else { 0 },
            });
        }
    }
    for (pid, opp, won) in clutches(f) {
        if !won {
            continue;
        }
        // From the death that left the player alone to the last kill of the round.
        let alone = f
            .kills
            .iter()
            .find(|k| {
                let mates = if f.attack.contains(&pid) {
                    &f.attack
                } else {
                    &f.defense
                };
                mates.contains(&k.victim) && k.victim != pid
            })
            .map(|k| k.tick);
        let kills: Vec<u32> = f
            .kills
            .iter()
            .filter(|k| k.killer == Some(pid) && !k.team_kill)
            .map(|k| k.tick)
            .collect();
        let start = f
            .kills
            .iter()
            .rev()
            .filter(|k| {
                let mates = if f.attack.contains(&pid) {
                    &f.attack
                } else {
                    &f.defense
                };
                mates.contains(&k.victim) && k.victim != pid
            })
            .map(|k| k.tick)
            .next()
            .or(alone)
            .unwrap_or(0);
        let end = f.kills.last().map(|k| k.tick).unwrap_or(start).max(start);
        let (a, b) = span(log, start, end);
        out.push(Highlight {
            kind: "clutch".into(),
            pid,
            round: f.number,
            start_tick: a,
            end_tick: b,
            kills: kills.len() as u32,
            opponents: Some(opp),
            score: 15 + opp as u32 * 12,
        });
    }
}

pub fn highlights(log: &MatchLog) -> Vec<Highlight> {
    let mut out = Vec::new();
    for f in round_facts(log) {
        round_highlights(log, &f, &mut out);
    }
    out.sort_by(|a, b| b.score.cmp(&a.score).then(a.start_tick.cmp(&b.start_tick)));
    out
}

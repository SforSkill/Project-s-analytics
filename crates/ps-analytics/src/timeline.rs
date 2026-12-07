//! Annotated match timeline (analysis v4): the key moments of each round,
//! detected by rules on the log, for the match page. Nothing is a judgment:
//! each annotation states a fact (who, when) and, when a win-probability
//! model was loaded, the probability swing it carried (with that model's
//! status shown by the page).

use crate::model::*;
use crate::stats::{clutches, live_rounds, round_facts, trades};
use crate::winprob::Wpa;
use serde::{Deserialize, Serialize};

/// A kill whose probability swing is at least this big gets a `swing` tag.
pub const SWING: f64 = 0.20;
/// A player with at least this many kills in a round gets a `multikill`.
pub const MULTIKILL: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moment {
    OpeningKill,
    Trade,
    FlashAssist,
    Multikill,
    Clutch,
    Plant,
    Defuse,
    Swing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    pub round: u16,
    pub tick: u32,
    /// Seconds since the round went live.
    pub t: f32,
    pub kind: Moment,
    /// Main player first (killer, planter, clutcher…), then the others involved.
    pub players: Vec<Pid>,
    /// Kills of a multikill, opponents of a clutch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u8>,
    /// Attack-side probability change of the moment, from the win model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swing: Option<f64>,
}

struct Ctx<'a> {
    round: u16,
    live: u32,
    rate: f64,
    wpa: Option<&'a Wpa>,
}

fn push(
    out: &mut Vec<Annotation>,
    c: &Ctx,
    tick: u32,
    kind: Moment,
    players: Vec<Pid>,
    count: Option<u8>,
) {
    let swing = c.wpa.and_then(|w| {
        let ev: Vec<f64> = w
            .events
            .iter()
            .filter(|e| {
                e.round == c.round
                    && e.tick == tick
                    && e.actor.is_some()
                    && e.actor == players.first().copied()
            })
            .map(|e| e.share_attack)
            .collect();
        (!ev.is_empty()).then(|| ev.iter().sum())
    });
    out.push(Annotation {
        round: c.round,
        tick,
        t: (tick.saturating_sub(c.live) as f64 / c.rate) as f32,
        kind,
        players,
        count,
        swing,
    });
}

pub fn timeline(log: &MatchLog, wpa: Option<&Wpa>) -> Vec<Annotation> {
    let rate = log.tick_rate as f64;
    let mut out = Vec::new();
    for (r, f) in live_rounds(log).zip(round_facts(log)) {
        let live = r.live_tick.unwrap_or(r.freeze_tick);
        let c = Ctx {
            round: r.number,
            live,
            rate,
            wpa,
        };
        let kills: Vec<&KillRec> = f.kills.iter().filter(|k| !k.team_kill).collect();
        if let Some(k) = kills.first()
            && let Some(killer) = k.killer
        {
            push(
                &mut out,
                &c,
                k.tick,
                Moment::OpeningKill,
                vec![killer, k.victim],
                None,
            );
        }
        for (avenging, avenged) in trades(&f, log.tick_rate) {
            let (a, d) = (&f.kills[avenging], &f.kills[avenged]);
            if let Some(killer) = a.killer {
                push(
                    &mut out,
                    &c,
                    a.tick,
                    Moment::Trade,
                    vec![killer, a.victim, d.victim],
                    None,
                );
            }
        }
        for k in &kills {
            if let (Some(thrower), Some(killer)) = (k.context.flash_assist, k.killer) {
                push(
                    &mut out,
                    &c,
                    k.tick,
                    Moment::FlashAssist,
                    vec![thrower, killer, k.victim],
                    None,
                );
            }
        }
        let mut by_killer: std::collections::BTreeMap<Pid, Vec<&KillRec>> = Default::default();
        for k in &kills {
            if let Some(p) = k.killer {
                by_killer.entry(p).or_default().push(k);
            }
        }
        for (p, ks) in by_killer {
            if ks.len() >= MULTIKILL {
                let last = ks.last().unwrap();
                let mut players = vec![p];
                players.extend(ks.iter().map(|k| k.victim));
                push(
                    &mut out,
                    &c,
                    last.tick,
                    Moment::Multikill,
                    players,
                    Some(ks.len() as u8),
                );
            }
        }
        for (pid, opp, won) in clutches(&f) {
            if won {
                push(
                    &mut out,
                    &c,
                    r.end_tick.unwrap_or(live),
                    Moment::Clutch,
                    vec![pid],
                    Some(opp),
                );
            }
        }
        for b in log.bomb.iter().filter(|b| b.round == r.number) {
            let kind = match b.kind.as_str() {
                "planted" => Moment::Plant,
                "defused" => Moment::Defuse,
                _ => continue,
            };
            if let Some(p) = b.player {
                push(&mut out, &c, b.tick, kind, vec![p], None);
            }
        }
        // Big swings not already annotated.
        if let Some(w) = wpa {
            for e in w
                .events
                .iter()
                .filter(|e| e.round == r.number && e.share_attack.abs() >= SWING)
            {
                let Some(actor) = e.actor else { continue };
                let known = out.iter().any(|a| {
                    a.round == r.number && a.tick == e.tick && a.players.first() == Some(&actor)
                });
                if !known {
                    let mut players = vec![actor];
                    players.extend(e.victim);
                    push(&mut out, &c, e.tick, Moment::Swing, players, None);
                }
            }
        }
    }
    out.sort_by_key(|a| (a.round, a.tick));
    out
}

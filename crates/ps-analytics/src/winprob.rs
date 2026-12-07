//! Round win probability, Expected Round (xR), Expected Clutch (xC) and
//! Win Probability Added (WPA): F-016, F-017, F-018.
//!
//! `P(attack wins | state)` comes from a registered model ([`crate::models`]):
//! a logistic regression on [`crate::state::WIN_FEATURES`] fitted on recorded
//! rounds, with its provenance and test scores. Without a model every value
//! here is `None` (DATA_REQUIRED): nothing is guessed.
//!
//! WPA of an event = P(after) − P(before), from the actor's side. Events:
//! kills, plants, defuses. Events of the same tick are attributed by the
//! exact Shapley value over the orders of those events (≤ 6 events: every
//! permutation), so the shares add up to the change of the tick. A kill's
//! change goes to the killer's side and is split two ways, both kept:
//! - `marginal`: everything to the killer;
//! - `damage_share`: by the damage each teammate dealt to the victim in that
//!   round (the killer's lethal damage included).
//!
//! The victim's side loses the same amount (`death_cost`). Per round,
//! `P(live) + Σ events + residual = outcome`: the residual (time, positions,
//! everything without an event) is reported, never spread over players.
//! WPA measures the change of a *predicted* probability: it is not a proof
//! that the action caused the win.

use crate::learn::{Logistic, Row};
use crate::model::*;
use crate::state::{RoundState, Timers, model_rounds, round_state, side_index, win_features};
use serde::{Deserialize, Serialize};

/// Training rows: every second of live time of every decided round, plus
/// the tick of every kill, labelled with the round winner.
pub fn win_rows(log: &MatchLog, timers: Timers, group: &str, time: u64, limited: bool) -> Vec<Row> {
    let rate = log.tick_rate;
    let mut rows = Vec::new();
    for r in model_rounds(log) {
        let (Some(live), Some(end)) = (r.live_tick, r.end_tick) else {
            continue;
        };
        let y = r.winner == Some(Side::Attack);
        let mut ticks: Vec<u32> = (live..end).step_by(rate as usize).collect();
        ticks.extend(
            log.kills
                .iter()
                .filter(|k| k.round == r.number)
                .map(|k| k.tick),
        );
        ticks.sort();
        ticks.dedup();
        for t in ticks {
            let s = round_state(log, r, t, timers);
            if s.alive[0].is_empty() || s.alive[1].is_empty() {
                continue;
            }
            rows.push(Row {
                x: features(&s, limited),
                y,
                group: group.into(),
                time,
            });
        }
    }
    rows
}

/// Limited-information variant: what a player knows from the interface
/// (alive counts, bomb, clock), without health or equipment.
pub const LIMITED_FEATURES: [&str; 6] = [
    "alive_diff",
    "alive_attack",
    "alive_defense",
    "planted",
    "time_left_60",
    "planted_x_time_left_60",
];

pub fn features(s: &RoundState, limited: bool) -> Vec<f64> {
    let f = win_features(s);
    if limited {
        vec![f[0], f[1], f[2], f[6], f[7], f[8]]
    } else {
        f
    }
}

/// Attack-side win probability of a state; certain outcomes when a side is empty.
pub fn p_attack(model: &Logistic, s: &RoundState, limited: bool) -> f64 {
    match (s.alive[0].is_empty(), s.alive[1].is_empty()) {
        // Attackers eliminated: lost, unless the bomb is planted (the
        // defenders still have to defuse it).
        (true, false) if !s.planted => 0.0,
        (true, false) => model.predict(&features(s, limited)),
        (false, true) => {
            // Defenders dead before a plant still lose; after a plant too.
            1.0
        }
        (true, true) => 0.5,
        _ => model.predict(&features(s, limited)),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Kill,
    Plant,
    Defuse,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WpaEvent {
    pub tick: u32,
    pub round: u16,
    pub kind: EventKind,
    pub actor: Option<Pid>,
    pub victim: Option<Pid>,
    /// Attack-side probability before and after the tick of the event.
    pub p_before: f64,
    pub p_after: f64,
    /// Change attributed to this event, from the actor's side (Shapley
    /// share when several events share the tick).
    pub delta: f64,
    /// The same share from the attackers' side (shares of a tick add up to
    /// `p_after − p_before`).
    pub share_attack: f64,
    /// `damage_share` credits: (player, share of `delta`).
    pub credits: Vec<(Pid, f64)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoundWpa {
    pub round: u16,
    /// xR: attack-side probability when the round went live.
    pub p_live: f64,
    pub outcome_attack: bool,
    /// Σ changes between events (time, health, positions: no actor).
    pub drift: f64,
    /// Outcome − probability after the last event.
    pub residual: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerWpa {
    pub pid: Pid,
    pub positive_swing: f64,
    pub negative_swing: f64,
    /// Kills: marginal and damage-share attribution.
    pub kill_value: f64,
    pub kill_value_shared: f64,
    pub death_cost: f64,
    /// Damage-share credits received on teammates' kills.
    pub assist_value: f64,
    pub objective_value: f64,
    /// Changes of the kills of victims blinded by this player's flashes
    /// (counted apart: not part of the conserved sum).
    pub utility_value: f64,
    /// Changes of teammates' kills on enemies who had damaged this player in
    /// the [`SPACE_S`] before (the player drew their attention), when this
    /// player did not damage the victim (not part of the conserved sum).
    #[serde(default)]
    pub space_value: f64,
    /// Marginal value of the player's equipment when the round went live:
    /// p(side wins) − p(side wins without this player's equipment value),
    /// summed over rounds. A marginal, not an additive share. Zero with the
    /// limited-information model (it does not see equipment).
    #[serde(default)]
    pub economic_value: f64,
    pub high_leverage: f64,
    pub kills: u32,
    pub low_impact_kills: u32,
    /// Σ (round won − xR of the player's side) over the rounds played.
    pub rounds_above_expected: f64,
    pub rounds: u32,
}

impl PlayerWpa {
    /// Net impact with the damage-share attribution.
    pub fn net(&self) -> f64 {
        self.kill_value_shared + self.assist_value + self.objective_value + self.death_cost
    }
}

/// Window before a kill in which an enemy's damage on a player counts as
/// attention drawn by that player (space value).
pub const SPACE_S: f64 = 3.0;

/// A change of at least this probability is high leverage.
pub const HIGH_LEVERAGE: f64 = 0.15;
/// A kill changing the probability by less than this is low impact.
pub const LOW_IMPACT: f64 = 0.05;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wpa {
    pub events: Vec<WpaEvent>,
    pub rounds: Vec<RoundWpa>,
    pub players: Vec<PlayerWpa>,
}

/// Exact Shapley shares of `n` events applied together: the value of a
/// subset is the probability change when only those events happened.
fn shapley(n: usize, value: &dyn Fn(&[usize]) -> f64) -> Vec<f64> {
    let mut perms: Vec<Vec<usize>> = vec![vec![]];
    for _ in 0..n {
        let mut next = Vec::new();
        for p in &perms {
            for i in 0..n {
                if !p.contains(&i) {
                    let mut q = p.clone();
                    q.push(i);
                    next.push(q);
                }
            }
        }
        perms = next;
    }
    let mut out = vec![0.0; n];
    for p in &perms {
        let mut prev = value(&[]);
        for k in 0..n {
            let v = value(&p[..=k]);
            out[p[k]] += v - prev;
            prev = v;
        }
    }
    for o in &mut out {
        *o /= perms.len() as f64;
    }
    out
}

pub fn wpa(log: &MatchLog, timers: Timers, model: &Logistic, limited: bool) -> Wpa {
    let mut events = Vec::new();
    let mut rounds = Vec::new();
    let mut players: Vec<PlayerWpa> = log
        .players
        .iter()
        .map(|p| PlayerWpa {
            pid: p.pid,
            ..Default::default()
        })
        .collect();
    for r in model_rounds(log) {
        let (Some(live), Some(end)) = (r.live_tick, r.end_tick) else {
            continue;
        };
        let p_live = p_attack(model, &round_state(log, r, live, timers), limited);
        let outcome = r.winner == Some(Side::Attack);
        let side_of = |pid: Pid| r.roster.iter().find(|p| p.pid == pid).map(|p| p.side);
        for rp in &r.roster {
            let Some(i) = side_index(rp.side) else {
                continue;
            };
            let px = if i == 0 { p_live } else { 1.0 - p_live };
            let won = (i == 0) == outcome;
            let pl = &mut players[rp.pid as usize];
            pl.rounds += 1;
            pl.rounds_above_expected += if won { 1.0 } else { 0.0 } - px;
            if !limited {
                let mut without = round_state(log, r, live, timers);
                without.equipment[i] -= rp.equipment_value as f64;
                let p0 = p_attack(model, &without, limited);
                pl.economic_value += if i == 0 { p_live - p0 } else { p0 - p_live };
            }
        }
        // Events of the round, by tick.
        let mut ticks: Vec<u32> = log
            .kills
            .iter()
            .filter(|k| k.round == r.number && !k.team_kill)
            .map(|k| k.tick)
            .chain(
                log.bomb
                    .iter()
                    .filter(|b| b.round == r.number && (b.kind == "planted" || b.kind == "defused"))
                    .map(|b| b.tick),
            )
            .collect();
        ticks.sort();
        ticks.dedup();
        let mut p_prev = p_live;
        let mut drift = 0.0;
        for t in ticks {
            let kills: Vec<&KillRec> = log
                .kills
                .iter()
                .filter(|k| k.round == r.number && k.tick == t && !k.team_kill)
                .collect();
            let bombs: Vec<&BombRec> = log
                .bomb
                .iter()
                .filter(|b| {
                    b.round == r.number
                        && b.tick == t
                        && (b.kind == "planted" || b.kind == "defused")
                })
                .collect();
            let before = round_state(log, r, t.saturating_sub(1), timers);
            let n = kills.len() + bombs.len();
            // State with only a subset of this tick's events applied.
            let value = |subset: &[usize]| -> f64 {
                let mut s = before.clone();
                for &i in subset {
                    if i < kills.len() {
                        let v = kills[i].victim;
                        for side in &mut s.alive {
                            side.retain(|p| *p != v);
                        }
                    } else if bombs[i - kills.len()].kind == "planted" {
                        s.planted = true;
                        s.time_left_s = timers.bomb_s;
                    } else {
                        // Defused: the defenders win.
                        return 0.0;
                    }
                }
                p_attack(model, &s, limited)
            };
            let p_before = value(&[]);
            drift += p_before - p_prev;
            let all: Vec<usize> = (0..n).collect();
            let p_after = value(&all);
            let shares = shapley(n, &value);
            for (i, share) in shares.into_iter().enumerate() {
                if i < kills.len() {
                    let k = kills[i];
                    let killer_side = k.killer_side.or_else(|| k.killer.and_then(side_of));
                    let sign = match killer_side {
                        Some(Side::Attack) => 1.0,
                        Some(Side::Defense) => -1.0,
                        // Death without an enemy killer (fall, bomb): the
                        // change goes to the victim's opponents, no actor.
                        _ if k.victim_side == Side::Attack => -1.0,
                        _ => 1.0,
                    };
                    let delta = sign * share;
                    // Damage share among the killer's teammates on this victim.
                    let mut dmg: Vec<(Pid, f64)> = Vec::new();
                    for d in log.damages.iter().filter(|d| {
                        d.round == r.number && d.victim == k.victim && d.tick <= t && !d.team_damage
                    }) {
                        let Some(a) = d.attacker else { continue };
                        if side_of(a) != killer_side {
                            continue;
                        }
                        match dmg.iter_mut().find(|x| x.0 == a) {
                            Some(x) => x.1 += d.amount as f64,
                            None => dmg.push((a, d.amount as f64)),
                        }
                    }
                    let total: f64 = dmg.iter().map(|x| x.1).sum();
                    let credits: Vec<(Pid, f64)> = if total > 0.0 {
                        dmg.iter().map(|(p, a)| (*p, delta * a / total)).collect()
                    } else {
                        k.killer.map(|p| vec![(p, delta)]).unwrap_or_default()
                    };
                    if let Some(killer) = k.killer {
                        let pl = &mut players[killer as usize];
                        pl.kills += 1;
                        pl.kill_value += delta;
                        if delta.abs() < LOW_IMPACT {
                            pl.low_impact_kills += 1;
                        }
                    }
                    for (p, c) in &credits {
                        if Some(*p) == k.killer {
                            players[*p as usize].kill_value_shared += c;
                        } else {
                            players[*p as usize].assist_value += c;
                        }
                    }
                    let v = &mut players[k.victim as usize];
                    v.death_cost -= delta;
                    if let Some(f) = k.context.flash_assist {
                        players[f as usize].utility_value += delta;
                    }
                    // Space: teammates of the killer whom the victim had
                    // damaged in the window, and who did not damage it.
                    let window = (SPACE_S * log.tick_rate as f64) as u32;
                    let mut drew: Vec<Pid> = log
                        .damages
                        .iter()
                        .filter(|d| {
                            d.round == r.number
                                && d.attacker == Some(k.victim)
                                && !d.team_damage
                                && d.tick + window >= t
                                && d.tick <= t
                                && Some(d.victim) != k.killer
                                && side_of(d.victim) == killer_side
                                && !dmg.iter().any(|x| x.0 == d.victim)
                        })
                        .map(|d| d.victim)
                        .collect();
                    drew.sort_unstable();
                    drew.dedup();
                    for p in &drew {
                        players[*p as usize].space_value += delta / drew.len() as f64;
                    }
                    for (p, c) in credits
                        .iter()
                        .map(|(p, c)| (*p, *c))
                        .chain([(k.victim, -delta)])
                    {
                        let pl = &mut players[p as usize];
                        if c > 0.0 {
                            pl.positive_swing += c;
                        } else {
                            pl.negative_swing += c;
                        }
                        if c.abs() >= HIGH_LEVERAGE {
                            pl.high_leverage += c;
                        }
                    }
                    events.push(WpaEvent {
                        tick: t,
                        round: r.number,
                        kind: EventKind::Kill,
                        actor: k.killer,
                        victim: Some(k.victim),
                        p_before,
                        p_after,
                        delta,
                        share_attack: share,
                        credits,
                    });
                } else {
                    let b = bombs[i - kills.len()];
                    let (kind, sign) = if b.kind == "planted" {
                        (EventKind::Plant, 1.0)
                    } else {
                        (EventKind::Defuse, -1.0)
                    };
                    let delta = sign * share;
                    if let Some(p) = b.player {
                        let pl = &mut players[p as usize];
                        pl.objective_value += delta;
                        if delta > 0.0 {
                            pl.positive_swing += delta;
                        } else {
                            pl.negative_swing += delta;
                        }
                        if delta.abs() >= HIGH_LEVERAGE {
                            pl.high_leverage += delta;
                        }
                    }
                    events.push(WpaEvent {
                        tick: t,
                        round: r.number,
                        kind,
                        actor: b.player,
                        victim: None,
                        p_before,
                        p_after,
                        delta,
                        share_attack: share,
                        credits: b.player.map(|p| vec![(p, delta)]).unwrap_or_default(),
                    });
                }
            }
            p_prev = p_after;
        }
        let _ = end;
        rounds.push(RoundWpa {
            round: r.number,
            p_live,
            outcome_attack: outcome,
            drift,
            residual: if outcome { 1.0 } else { 0.0 } - p_prev,
        });
    }
    Wpa {
        events,
        rounds,
        players,
    }
}

/// Expected Clutch: for every clutch (last alive of its side against N
/// enemies, once per round), the clutcher's win probability when it began.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClutchX {
    pub pid: Pid,
    pub round: u16,
    pub enemies: u8,
    pub tick: u32,
    pub xc: f64,
    pub won: bool,
}

pub fn expected_clutches(log: &MatchLog, timers: Timers, model: &Logistic) -> Vec<ClutchX> {
    let mut out = Vec::new();
    for r in model_rounds(log) {
        let Some(live) = r.live_tick else { continue };
        let mut kills: Vec<&KillRec> = log.kills.iter().filter(|k| k.round == r.number).collect();
        kills.sort_by_key(|k| k.tick);
        let mut done = false;
        for k in std::iter::once(None).chain(kills.iter().map(|k| Some(*k))) {
            if done {
                break;
            }
            let tick = k.map(|k| k.tick).unwrap_or(live);
            let s = round_state(log, r, tick, timers);
            for side in 0..2 {
                if s.alive[side].len() == 1 && !s.alive[1 - side].is_empty() {
                    let pa = p_attack(model, &s, false);
                    let pid = s.alive[side][0];
                    let won = r.winner.and_then(side_index) == Some(side);
                    out.push(ClutchX {
                        pid,
                        round: r.number,
                        enemies: s.alive[1 - side].len() as u8,
                        tick,
                        xc: if side == 0 { pa } else { 1.0 - pa },
                        won,
                    });
                    // One episode per round: the first time a side is down to one.
                    done = true;
                    break;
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
    fn shapley_shares_add_up_and_are_symmetric() {
        // Two identical kills: the value depends on how many happened.
        let v = |s: &[usize]| [0.5, 0.7, 0.95][s.len()];
        let sh = shapley(2, &v);
        assert!((sh[0] - sh[1]).abs() < 1e-12);
        assert!((sh.iter().sum::<f64>() - 0.45).abs() < 1e-12);
        // Three events, non additive: efficiency still holds.
        let v3 = |s: &[usize]| {
            let mut x = 0.2;
            for &i in s {
                x += [0.1, 0.25, -0.05][i];
            }
            if s.len() == 3 { x + 0.1 } else { x }
        };
        let sh = shapley(3, &v3);
        assert!((sh.iter().sum::<f64>() - (v3(&[0, 1, 2]) - v3(&[]))).abs() < 1e-12);
        // One event: its whole change.
        let one = shapley(1, &|s: &[usize]| if s.is_empty() { 0.3 } else { 0.6 });
        assert!((one[0] - 0.3).abs() < 1e-12);
    }
}

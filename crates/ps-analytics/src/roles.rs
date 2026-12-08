//! Role Intelligence v1: ten roles inferred from what a player did, at the
//! level of the action, the round phase, the round, the side, the map and the
//! match, several roles at once, each with a probability.
//!
//! Version `1.0`. Every role is defined by *evidence events* found in the
//! match log (an opening duel, a trade kill, an enemy flashed, a round spent
//! on one site…). In a scope (a match, a side, a phase, a map…), the player's
//! share of their team's events of a role is compared with an even share
//! `1 / team size`: the role probability is the posterior probability, under
//! a Jeffreys Beta prior, that the share exceeds [`LIFT`] × even. All
//! probabilities are reported (multi-label); a role is *held* when its
//! probability reaches [`HELD`]. Too few team events give no probability
//! (`None`), never a zero. Thresholds are reasoned, **not calibrated** on human
//! matches (`docs/roles.md`). A call (IGL) cannot be seen in a replay and is not
//! a role here.

use crate::experiment::inc_beta;
use crate::model::*;
use crate::stats::{clutches, round_facts, trades};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const VERSION: &str = "1.0";

/// Share of the team's events, as a multiple of an even share, for a role.
pub const LIFT: f64 = 1.25;
/// Probability from which a role counts as held.
pub const HELD: f64 = 0.5;
/// No probability under this many team events of the role in the scope.
pub const MIN_TEAM_EVENTS: u32 = 5;
/// Lurker: farther than this from every alive teammate (units).
pub const LURK_DISTANCE: f32 = 1100.0;
/// Lurker / anchor: share of the round's live samples.
pub const ROUND_SHARE: f64 = 0.5;
/// Anchor / rotator: margin around a bomb site (units).
pub const SITE_MARGIN: f32 = 400.0;
/// Phases of a round, seconds after it went live.
pub const EARLY_S: f64 = 25.0;
pub const LATE_S: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Takes the opening duel of the round.
    Entry,
    /// Kills the enemy who just killed a teammate.
    Trader,
    /// Utility for the team: enemies flashed, smokes and fire thrown.
    Support,
    /// Plays far from every teammate on attack.
    Lurker,
    /// Holds one bomb site for the round on defense.
    Anchor,
    /// Moves between bomb sites during a defense round.
    Rotator,
    /// Plays the last-alive situations.
    Closer,
    /// Kills with a scoped rifle.
    Sniper,
    /// Multi-kill rounds.
    Playmaker,
    /// Plants and defuses.
    Objective,
}

pub const ROLES: [Role; 10] = [
    Role::Entry,
    Role::Trader,
    Role::Support,
    Role::Lurker,
    Role::Anchor,
    Role::Rotator,
    Role::Closer,
    Role::Sniper,
    Role::Playmaker,
    Role::Objective,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Early,
    Mid,
    Late,
}

/// One action that is evidence of a role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    pub role: Role,
    pub pid: Pid,
    pub round: u16,
    pub tick: u32,
    pub side: Side,
    pub phase: Phase,
    /// What happened, for the site (`opening_kill`, `trade_kill`, …).
    pub what: String,
}

/// A bomb site as an axis-aligned box (world units).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Site {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Site {
    fn near(&self, p: Pos, margin: f32) -> bool {
        (0..3).all(|i| p[i] >= self.min[i] - margin && p[i] <= self.max[i] + margin)
    }
}

fn phase(r: &RoundLog, tick: u32, rate: u32, planted: Option<u32>) -> Phase {
    let live = r.live_tick.unwrap_or(r.freeze_tick);
    let s = tick.saturating_sub(live) as f64 / rate.max(1) as f64;
    if planted.is_some_and(|p| tick >= p) || s >= LATE_S {
        Phase::Late
    } else if s < EARLY_S {
        Phase::Early
    } else {
        Phase::Mid
    }
}

fn side_in(r: &RoundLog, pid: Pid) -> Option<Side> {
    r.roster.iter().find(|p| p.pid == pid).map(|p| p.side)
}

/// Every evidence event of the match.
pub fn evidence(log: &MatchLog, sites: &[Site]) -> Vec<Evidence> {
    let rate = log.tick_rate;
    let mut out = Vec::new();
    let rounds: BTreeMap<u16, &RoundLog> = log.rounds.iter().map(|r| (r.number, r)).collect();
    let plant_tick = |n: u16| {
        log.bomb
            .iter()
            .find(|b| b.round == n && b.kind == "planted")
            .map(|b| b.tick)
    };
    let mut push = |role, pid: Pid, round: u16, tick: u32, what: &str| {
        let Some(r) = rounds.get(&round) else { return };
        let Some(side) = side_in(r, pid) else { return };
        out.push(Evidence {
            role,
            pid,
            round,
            tick,
            side,
            phase: phase(r, tick, rate, plant_tick(round)),
            what: what.into(),
        });
    };
    for f in round_facts(log) {
        // Entry: both sides of the opening duel.
        if let Some(k) = f.kills.iter().find(|k| !k.team_kill && k.killer.is_some()) {
            push(
                Role::Entry,
                k.killer.unwrap_or(0),
                f.number,
                k.tick,
                "opening_kill",
            );
            push(Role::Entry, k.victim, f.number, k.tick, "opening_death");
        }
        for (i, _) in trades(&f, rate) {
            let k = &f.kills[i];
            if let Some(p) = k.killer {
                push(Role::Trader, p, f.number, k.tick, "trade_kill");
            }
        }
        let mut per: BTreeMap<Pid, (u32, u32)> = BTreeMap::new();
        for k in &f.kills {
            if let Some(p) = k.killer.filter(|_| !k.team_kill) {
                let e = per.entry(p).or_default();
                e.0 += 1;
                e.1 = k.tick;
                if k.weapon.as_deref().is_some_and(|w| w.starts_with("sniper")) {
                    push(Role::Sniper, p, f.number, k.tick, "scoped_kill");
                }
            }
        }
        for (p, (n, t)) in per {
            if n >= 2 {
                push(Role::Playmaker, p, f.number, t, "multi_kill");
            }
        }
        for (p, _, _) in clutches(&f) {
            let t = f.kills.last().map_or(0, |k| k.tick);
            push(Role::Closer, p, f.number, t, "clutch");
        }
    }
    for fl in &log.flashes {
        if fl.enemy == Some(true)
            && let Some(t) = fl.thrower
        {
            push(Role::Support, t, fl.round, fl.tick, "enemy_flashed");
        }
    }
    for g in &log.grenades {
        if matches!(g.kind.as_str(), "smoke" | "molotov")
            && let Some(t) = g.thrower
        {
            push(
                Role::Support,
                t,
                g.round,
                g.throw_tick,
                &format!("{}_thrown", g.kind),
            );
        }
    }
    for b in &log.bomb {
        if matches!(b.kind.as_str(), "planted" | "defused")
            && let Some(p) = b.player
        {
            push(Role::Objective, p, b.round, b.tick, &b.kind);
        }
    }
    // Positional roles, from the track, per round.
    for r in &log.rounds {
        let (Some(live), Some(end)) = (r.live_tick, r.end_tick) else {
            continue;
        };
        let samples: Vec<&(u32, Vec<PlayerSample>)> = log
            .track
            .samples
            .iter()
            .filter(|(t, _)| *t >= live && *t <= end)
            .collect();
        if samples.is_empty() {
            continue;
        }
        for rp in &r.roster {
            let pid = rp.pid as usize;
            let mut alive = 0u32;
            let mut isolated = 0u32;
            let mut on_site = vec![0u32; sites.len()];
            let mut first_site: Option<(usize, u32)> = None;
            let mut rotated: Option<u32> = None;
            for (t, s) in &samples {
                let Some(me) = s.get(pid) else { continue };
                if me.flags & flags::ALIVE == 0 {
                    continue;
                }
                alive += 1;
                if rp.side == Side::Attack {
                    let mates: Vec<&PlayerSample> = r
                        .roster
                        .iter()
                        .filter(|o| o.side == rp.side && o.pid != rp.pid)
                        .filter_map(|o| s.get(o.pid as usize))
                        .filter(|o| o.flags & flags::ALIVE != 0)
                        .collect();
                    let near = mates.iter().any(|o| dist(o.pos, me.pos) <= LURK_DISTANCE);
                    if !mates.is_empty() && !near {
                        isolated += 1;
                    }
                } else {
                    for (i, site) in sites.iter().enumerate() {
                        if site.near(me.pos, SITE_MARGIN) {
                            on_site[i] += 1;
                            match first_site {
                                None => first_site = Some((i, *t)),
                                Some((j, _)) if j != i && rotated.is_none() => rotated = Some(*t),
                                _ => {}
                            }
                        }
                    }
                }
            }
            if alive == 0 {
                continue;
            }
            let mid = samples[samples.len() / 2].0;
            if isolated as f64 / alive as f64 >= ROUND_SHARE {
                push(Role::Lurker, rp.pid, r.number, mid, "isolated_round");
            }
            if let Some(t) = rotated {
                push(Role::Rotator, rp.pid, r.number, t, "rotation");
            } else if on_site
                .iter()
                .any(|&n| n as f64 / alive as f64 >= ROUND_SHARE)
            {
                push(Role::Anchor, rp.pid, r.number, mid, "site_held");
            }
        }
    }
    out.sort_by_key(|e| (e.round, e.tick, e.pid));
    out
}

fn dist(a: Pos, b: Pos) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// What a probability is computed from: the player's events of the role and
/// their team's, in the scope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Counts {
    pub player: u32,
    pub team: u32,
    pub team_size: u32,
}

impl Counts {
    pub fn add(&mut self, o: &Counts) {
        self.player += o.player;
        self.team += o.team;
        self.team_size = self.team_size.max(o.team_size);
    }
}

/// P(share > LIFT / team size), Jeffreys prior. `None` under [`MIN_TEAM_EVENTS`].
pub fn probability(c: &Counts) -> Option<f64> {
    if c.team < MIN_TEAM_EVENTS || c.team_size < 2 {
        return None;
    }
    let t = (LIFT / c.team_size as f64).min(0.999);
    let a = c.player as f64 + 0.5;
    let b = (c.team - c.player.min(c.team)) as f64 + 0.5;
    Some(1.0 - inc_beta(t, a, b))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoleScore {
    pub role: Role,
    pub counts: Counts,
    pub probability: Option<f64>,
    pub held: bool,
}

/// The ten roles of one player in one scope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoleProfile {
    pub pid: Pid,
    /// `match`, `side:attack`, `phase:early`, `round:7`, `map:ps_citadel`…
    pub scope: String,
    pub roles: Vec<RoleScore>,
}

impl RoleProfile {
    pub fn held(&self) -> Vec<Role> {
        self.roles
            .iter()
            .filter(|r| r.held)
            .map(|r| r.role)
            .collect()
    }
}

/// Counts per (pid, scope, role) from the evidence: teams are the squads.
pub fn counts(log: &MatchLog, ev: &[Evidence]) -> BTreeMap<(Pid, String, Role), Counts> {
    let squad: BTreeMap<Pid, u8> = log.players.iter().map(|p| (p.pid, p.squad)).collect();
    let size: BTreeMap<u8, u32> = log.players.iter().fold(BTreeMap::new(), |mut m, p| {
        *m.entry(p.squad).or_insert(0) += 1;
        m
    });
    let scopes = |e: &Evidence| {
        vec![
            "match".to_string(),
            format!(
                "side:{}",
                if e.side == Side::Attack {
                    "attack"
                } else {
                    "defense"
                }
            ),
            format!(
                "phase:{}",
                match e.phase {
                    Phase::Early => "early",
                    Phase::Mid => "mid",
                    Phase::Late => "late",
                }
            ),
            format!("round:{}", e.round),
        ]
    };
    // Team totals per (squad, scope, role).
    let mut team: BTreeMap<(u8, String, Role), u32> = BTreeMap::new();
    let mut mine: BTreeMap<(Pid, String, Role), u32> = BTreeMap::new();
    let mut seen_scopes: BTreeMap<u8, std::collections::BTreeSet<String>> = BTreeMap::new();
    for e in ev {
        let Some(&sq) = squad.get(&e.pid) else {
            continue;
        };
        for s in scopes(e) {
            *team.entry((sq, s.clone(), e.role)).or_insert(0) += 1;
            *mine.entry((e.pid, s.clone(), e.role)).or_insert(0) += 1;
            seen_scopes.entry(sq).or_default().insert(s);
        }
    }
    let mut out = BTreeMap::new();
    for p in &log.players {
        let sz = size.get(&p.squad).copied().unwrap_or(1);
        for s in seen_scopes.get(&p.squad).into_iter().flatten() {
            for role in ROLES {
                out.insert(
                    (p.pid, s.clone(), role),
                    Counts {
                        player: mine.get(&(p.pid, s.clone(), role)).copied().unwrap_or(0),
                        team: team.get(&(p.squad, s.clone(), role)).copied().unwrap_or(0),
                        team_size: sz,
                    },
                );
            }
        }
    }
    out
}

/// Profiles of every player for every scope of the counts.
pub fn profiles(c: &BTreeMap<(Pid, String, Role), Counts>) -> Vec<RoleProfile> {
    let mut by: BTreeMap<(Pid, String), Vec<RoleScore>> = BTreeMap::new();
    for ((pid, scope, role), counts) in c {
        let probability = probability(counts);
        by.entry((*pid, scope.clone()))
            .or_default()
            .push(RoleScore {
                role: *role,
                counts: *counts,
                probability,
                held: probability.is_some_and(|p| p >= HELD),
            });
    }
    by.into_iter()
        .map(|((pid, scope), roles)| RoleProfile { pid, scope, roles })
        .collect()
}

/// Sums the match-level counts of several matches under `map:<id>` and
/// `all` scopes (the same player across matches: the caller keys by account).
pub fn merge_matches<'a>(
    per_match: impl IntoIterator<Item = (&'a str, &'a BTreeMap<Role, Counts>)>,
) -> BTreeMap<(String, Role), Counts> {
    let mut out: BTreeMap<(String, Role), Counts> = BTreeMap::new();
    for (map, roles) in per_match {
        for (role, c) in roles {
            out.entry((format!("map:{map}"), *role)).or_default().add(c);
            out.entry(("all".into(), *role)).or_default().add(c);
        }
    }
    out
}

/// A player's value of a metric among the players who hold the same role:
/// percentile, or `None` with fewer than `min_population` such players.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InRole {
    pub role: Role,
    pub metric: String,
    pub value: f64,
    pub population: usize,
    pub percentile: Option<f64>,
}

pub fn compare_in_role(
    role: Role,
    metric: &str,
    value: f64,
    peers: &[f64],
    min_population: usize,
) -> InRole {
    InRole {
        role,
        metric: metric.into(),
        value,
        population: peers.len(),
        percentile: if peers.len() >= min_population {
            crate::inference::percentile_rank(value, peers)
        } else {
            None
        },
    }
}

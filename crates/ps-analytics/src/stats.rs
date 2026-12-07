//! Player statistics derived from a [`MatchLog`]. Every formula is documented in
//! `docs/statistics.md`; the constants below are referenced there by name.
//!
//! Rules shared by every statistic:
//! - only rounds that went live count (`RoundLog::live_tick`); warmup is never
//!   collected;
//! - a team kill is never a kill: it is counted apart (`team_kills`);
//! - ratios with a zero denominator are `None`, never 0 or infinity.

use crate::model::*;
use serde::{Deserialize, Serialize};

/// A kill avenges a teammate's death if it happens within this window after it
/// and the victim is the teammate's killer.
pub const TRADE_WINDOW_S: f64 = 5.0;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Clutch {
    /// N in 1vN.
    pub opponents: u8,
    pub attempts: u32,
    pub won: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerStats {
    pub pid: Pid,
    pub rounds: u32,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub team_kills: u32,
    pub suicides: u32,
    pub headshot_kills: u32,
    pub damage: u32,
    pub team_damage: u32,
    pub damage_taken: u32,
    pub kd: Option<f64>,
    pub adr: Option<f64>,
    pub kast: Option<f64>,
    pub hs_pct: Option<f64>,
    pub kpr: Option<f64>,
    pub dpr: Option<f64>,
    pub survival: Option<f64>,
    pub opening_kills: u32,
    pub opening_deaths: u32,
    pub trade_kills: u32,
    pub traded_deaths: u32,
    /// `multi[k]` = rounds with exactly k kills (index 0 and 1 unused for k < 2).
    pub multi: [u32; 6],
    pub clutches: Vec<Clutch>,
    pub mvps: u32,
    pub shots: u32,
    pub hits: u32,
    pub accuracy: Option<f64>,
    pub head_hit_pct: Option<f64>,
    /// Share of first bullets (spray index 0) that hit a player.
    pub first_bullet_accuracy: Option<f64>,
    /// Share of shots fired at or under the weapon's accurate speed.
    pub accurate_speed_pct: Option<f64>,
    pub mean_speed_at_shot: Option<f64>,
    pub enemies_flashed: u32,
    pub teammates_flashed: u32,
    pub enemy_flash_seconds: f64,
    pub money_spent: u32,
    /// Raw counts behind the ratios above, so that a ratio over several
    /// matches is recomputed from sums (`registry`), never averaged.
    pub counts: StatCounts,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StatCounts {
    /// Rounds with a kill, an assist, a survival or a traded death (KAST).
    pub kast_rounds: u32,
    /// Rounds the player was alive at the end of.
    pub rounds_survived: u32,
    /// First bullets of a spray (recoil index under 1) and those that hit an enemy.
    pub first_shots: u32,
    pub first_hits: u32,
    /// Enemy hits in the head group.
    pub head_hits: u32,
    /// Shots fired at or under the weapon's accurate speed.
    pub accurate_shots: u32,
    /// Sum of the horizontal speeds at every shot (u/s).
    pub speed_sum: f64,
    /// Rounds played right after the team lost / won the previous round,
    /// after two or more losses in a row, and the KAST rounds among them.
    #[serde(default)]
    pub after_loss_rounds: u32,
    #[serde(default)]
    pub after_loss_kast: u32,
    #[serde(default)]
    pub after_win_rounds: u32,
    #[serde(default)]
    pub after_win_kast: u32,
    #[serde(default)]
    pub after_streak_rounds: u32,
    #[serde(default)]
    pub after_streak_kast: u32,
}

fn ratio(n: f64, d: f64) -> Option<f64> {
    (d > 0.0).then(|| n / d)
}

/// Rounds that went live, in order.
pub fn live_rounds(log: &MatchLog) -> impl Iterator<Item = &RoundLog> {
    log.rounds.iter().filter(|r| r.live_tick.is_some())
}

/// Whether `tick` is between the start of the live phase and the end of round `r`.
pub fn in_live(r: &RoundLog, tick: u32) -> bool {
    match (r.live_tick, r.end_tick) {
        (Some(a), Some(b)) => tick >= a && tick <= b,
        (Some(a), None) => tick >= a,
        _ => false,
    }
}

/// Per-round view used by several statistics.
#[derive(Debug, Clone, Default)]
pub struct RoundFacts {
    pub number: u16,
    pub kills: Vec<KillRec>,
    /// Pids alive when the round went live, by side.
    pub attack: Vec<Pid>,
    pub defense: Vec<Pid>,
    pub winner: Option<Side>,
}

pub fn round_facts(log: &MatchLog) -> Vec<RoundFacts> {
    live_rounds(log)
        .map(|r| RoundFacts {
            number: r.number,
            kills: log
                .kills
                .iter()
                .filter(|k| k.round == r.number && in_live(r, k.tick))
                .cloned()
                .collect(),
            attack: r
                .roster
                .iter()
                .filter(|p| p.side == Side::Attack)
                .map(|p| p.pid)
                .collect(),
            defense: r
                .roster
                .iter()
                .filter(|p| p.side == Side::Defense)
                .map(|p| p.pid)
                .collect(),
            winner: r.winner,
        })
        .collect()
}

/// Trades of a round: (index of the avenging kill, index of the avenged kill)
/// in `facts.kills`.
pub fn trades(facts: &RoundFacts, tick_rate: u32) -> Vec<(usize, usize)> {
    let window = (TRADE_WINDOW_S * tick_rate as f64).round() as u32;
    let mut out = Vec::new();
    for (i, k) in facts.kills.iter().enumerate() {
        let Some(avenger) = k.killer else { continue };
        if k.team_kill {
            continue;
        }
        // The earliest unavenged teammate death caused by this victim.
        for (j, d) in facts.kills.iter().enumerate().take(i) {
            if d.killer == Some(k.victim)
                && !d.team_kill
                && d.victim != avenger
                && d.victim_side == k.killer_side.unwrap_or(Side::Spectator)
                && k.tick.saturating_sub(d.tick) <= window
                && !out.iter().any(|&(_, b)| b == j)
            {
                out.push((i, j));
                break;
            }
        }
    }
    out
}

/// Clutch situations of a round: (pid, opponents alive, won).
pub fn clutches(facts: &RoundFacts) -> Vec<(Pid, u8, bool)> {
    let mut alive_a: Vec<Pid> = facts.attack.clone();
    let mut alive_d: Vec<Pid> = facts.defense.clone();
    let mut out: Vec<(Pid, u8, bool)> = Vec::new();
    let mut seen = [false, false];
    let check = |alive: &[Pid], other: &[Pid], side: Side, seen: &mut bool, out: &mut Vec<_>| {
        if !*seen && alive.len() == 1 && !other.is_empty() {
            *seen = true;
            out.push((alive[0], other.len() as u8, facts.winner == Some(side)));
        }
    };
    for k in &facts.kills {
        alive_a.retain(|p| *p != k.victim);
        alive_d.retain(|p| *p != k.victim);
        check(&alive_a, &alive_d, Side::Attack, &mut seen[0], &mut out);
        check(&alive_d, &alive_a, Side::Defense, &mut seen[1], &mut out);
    }
    out
}

pub fn player_stats(log: &MatchLog) -> Vec<PlayerStats> {
    let n = log.players.len();
    let mut st: Vec<PlayerStats> = (0..n)
        .map(|i| PlayerStats {
            pid: i as Pid,
            ..Default::default()
        })
        .collect();
    let facts = round_facts(log);
    let rounds: Vec<&RoundLog> = live_rounds(log).collect();
    // Per squad: did it win the previous round, and its current loss streak.
    let mut prev_won: [Option<bool>; 2] = [None, None];
    let mut losses = [0u32; 2];

    for (r, f) in rounds.iter().zip(&facts) {
        let mut kast = vec![false; n];
        let mut died = vec![false; n];
        let mut round_kills = vec![0u32; n];
        for rp in &r.roster {
            st[rp.pid as usize].rounds += 1;
            st[rp.pid as usize].money_spent += rp.spent;
        }
        for (i, k) in f.kills.iter().enumerate() {
            died[k.victim as usize] = true;
            st[k.victim as usize].deaths += 1;
            match k.killer {
                Some(kp) if k.team_kill => st[kp as usize].team_kills += 1,
                Some(kp) => {
                    let s = &mut st[kp as usize];
                    s.kills += 1;
                    round_kills[kp as usize] += 1;
                    if k.headshot {
                        s.headshot_kills += 1;
                    }
                    kast[kp as usize] = true;
                    if i == 0 {
                        s.opening_kills += 1;
                    }
                }
                None => st[k.victim as usize].suicides += 1,
            }
            if i == 0 && !k.team_kill {
                st[k.victim as usize].opening_deaths += 1;
            }
            if let Some(a) = k.assister
                && !k.team_kill
            {
                st[a as usize].assists += 1;
                kast[a as usize] = true;
            }
        }
        for (avenging, avenged) in trades(f, log.tick_rate) {
            let a = &f.kills[avenging];
            let d = &f.kills[avenged];
            st[a.killer.unwrap() as usize].trade_kills += 1;
            st[d.victim as usize].traded_deaths += 1;
            kast[d.victim as usize] = true;
        }
        for rp in &r.roster {
            let p = rp.pid as usize;
            if !died[p] {
                kast[p] = true;
                st[p].counts.rounds_survived += 1;
            }
            if kast[p] {
                st[p].counts.kast_rounds += 1;
            }
            if let Some(sq) = log
                .players
                .get(p)
                .map(|i| i.squad as usize)
                .filter(|s| *s < 2)
            {
                let c = &mut st[p].counts;
                match prev_won[sq] {
                    Some(false) => {
                        c.after_loss_rounds += 1;
                        c.after_loss_kast += kast[p] as u32;
                        if losses[sq] >= 2 {
                            c.after_streak_rounds += 1;
                            c.after_streak_kast += kast[p] as u32;
                        }
                    }
                    Some(true) => {
                        c.after_win_rounds += 1;
                        c.after_win_kast += kast[p] as u32;
                    }
                    None => {}
                }
            }
            let k = round_kills[p].min(5) as usize;
            if k >= 2 {
                st[p].multi[k] += 1;
            }
        }
        for (pid, opp, won) in clutches(f) {
            let s = &mut st[pid as usize];
            let c = match s.clutches.iter_mut().position(|c| c.opponents == opp) {
                Some(i) => &mut s.clutches[i],
                None => {
                    s.clutches.push(Clutch {
                        opponents: opp,
                        ..Default::default()
                    });
                    s.clutches.last_mut().unwrap()
                }
            };
            c.attempts += 1;
            if won {
                c.won += 1;
            }
        }
        if let Some(m) = r.mvp {
            st[m as usize].mvps += 1;
        }
        for sq in 0..2 {
            let won = r.winner_squad.map(|w| w as usize == sq);
            prev_won[sq] = won;
            losses[sq] = match won {
                Some(false) => losses[sq] + 1,
                _ => 0,
            };
        }
    }

    for d in &log.damages {
        let Some(r) = rounds.iter().find(|r| r.number == d.round) else {
            continue;
        };
        if !in_live(r, d.tick) {
            continue;
        }
        st[d.victim as usize].damage_taken += d.amount as u32;
        if let Some(a) = d.attacker {
            if d.team_damage {
                st[a as usize].team_damage += d.amount as u32;
            } else if a != d.victim {
                st[a as usize].damage += d.amount as u32;
            }
        }
    }

    let mut first = vec![(0u32, 0u32); n];
    let mut head = vec![0u32; n];
    let mut speed = vec![(0.0f64, 0u32); n];
    for s in &log.shots {
        let Some(r) = rounds.iter().find(|r| r.number == s.round) else {
            continue;
        };
        if !in_live(r, s.tick) {
            continue;
        }
        let p = s.shooter as usize;
        // A hit on a teammate is not a hit for accuracy.
        let enemy_hit = s.hit.as_ref().filter(|h| !h.teammate);
        st[p].shots += 1;
        if enemy_hit.is_some() {
            st[p].hits += 1;
        }
        if enemy_hit.map(|h| h.group == "head").unwrap_or(false) {
            head[p] += 1;
        }
        if s.recoil_index < 1.0 {
            first[p].0 += 1;
            if enemy_hit.is_some() {
                first[p].1 += 1;
            }
        }
        speed[p].0 += s.speed as f64;
        if s.accurate_speed {
            speed[p].1 += 1;
        }
    }

    for f in &log.flashes {
        let Some(t) = f.thrower else { continue };
        if f.victim == t {
            continue;
        }
        match f.enemy {
            Some(true) => {
                st[t as usize].enemies_flashed += 1;
                st[t as usize].enemy_flash_seconds += f.duration as f64;
            }
            Some(false) => st[t as usize].teammates_flashed += 1,
            None => {}
        }
    }

    for (p, s) in st.iter_mut().enumerate() {
        let r = s.rounds as f64;
        s.kd = ratio(s.kills as f64, s.deaths as f64);
        s.adr = ratio(s.damage as f64, r);
        s.kast = ratio(s.counts.kast_rounds as f64, r);
        s.hs_pct = ratio(s.headshot_kills as f64, s.kills as f64);
        s.kpr = ratio(s.kills as f64, r);
        s.dpr = ratio(s.deaths as f64, r);
        // Rounds survived, not rounds − deaths: a mode with respawns can have
        // several deaths in one round.
        s.survival = ratio(s.counts.rounds_survived as f64, r);
        s.accuracy = ratio(s.hits as f64, s.shots as f64);
        s.counts.head_hits = head[p];
        s.counts.first_shots = first[p].0;
        s.counts.first_hits = first[p].1;
        s.counts.accurate_shots = speed[p].1;
        s.counts.speed_sum = speed[p].0;
        s.head_hit_pct = ratio(head[p] as f64, s.hits as f64);
        s.first_bullet_accuracy = ratio(first[p].1 as f64, first[p].0 as f64);
        s.accurate_speed_pct = ratio(speed[p].1 as f64, s.shots as f64);
        s.mean_speed_at_shot = ratio(speed[p].0, s.shots as f64);
        s.clutches.sort_by_key(|c| c.opponents);
    }
    st
}

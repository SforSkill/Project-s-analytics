//! Detailed statistics of a player for one match: movement at the shot,
//! spray, hit groups, weapons, crosshair placement, kill context, entries,
//! time by state, utility and economy. Every rule and threshold is in
//! `docs/statistics.md` (section « Statistiques détaillées »).
//!
//! Same rules as [`crate::stats`]: live rounds only, a teammate hit is a miss,
//! a team kill is not a kill, a ratio without denominator is `None`.

use crate::model::*;
use crate::stats::{PlayerStats, in_live, live_rounds};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A sighting with a view error at most this (degrees) counts as pre-aimed.
pub const PREAIM_DEG: f32 = 5.0;
/// A vertical error beyond this (degrees) counts as too high or too low.
pub const HEIGHT_TOLERANCE_DEG: f32 = 2.0;
/// Bullet ranks of the spray buckets (first rank of each bucket).
pub const SPRAY_BUCKETS: [u32; 5] = [1, 2, 4, 7, 11];
/// Kill distance buckets (u): close under the first, long from the second.
pub const DISTANCE_BUCKETS: [f32; 2] = [500.0, 1500.0];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Count {
    pub shots: u32,
    pub hits: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MovementAtShot {
    pub air: Count,
    pub moving: Count,
    pub counter_strafe: Count,
    pub stopped: Count,
    #[serde(rename = "static")]
    pub still: Count,
    /// counter_strafe / (counter_strafe + stopped).
    pub counter_strafe_pct: Option<f64>,
    /// (moving + air) / shots.
    pub moving_pct: Option<f64>,
    /// Mean time from the last tick above the accurate speed to the shot, over
    /// counter-strafed and stopped shots (ms).
    pub mean_stop_ms: Option<f64>,
    /// Sum and count behind `mean_stop_ms`.
    pub stop_ms_sum: f64,
    pub stops: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SprayBucket {
    /// First bullet rank of the bucket (1 = first bullet); the bucket runs to
    /// the next one, the last is open.
    pub from: u32,
    pub shots: u32,
    pub hits: u32,
    pub accuracy: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WeaponLine {
    pub weapon: String,
    pub kills: u32,
    pub headshot_kills: u32,
    pub shots: u32,
    pub hits: u32,
    pub head_hits: u32,
    pub damage: u32,
    pub accuracy: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Crosshair {
    pub sightings: u32,
    /// Sightings with the enemy in front (error under 90°): the base of the
    /// placement figures below.
    pub in_front: u32,
    pub preaim_pct: Option<f64>,
    pub median_error: Option<f64>,
    /// Median signed vertical error: positive above the eye, negative below.
    pub median_pitch_error: Option<f64>,
    pub too_high_pct: Option<f64>,
    pub too_low_pct: Option<f64>,
    pub median_yaw_error: Option<f64>,
    /// Median ticks-to-ms from sighting to first shot, over sightings in front
    /// with a shot inside the window.
    pub median_reaction_ms: Option<f64>,
    pub median_damage_ms: Option<f64>,
    /// Sightings in front decided within the duel window.
    pub duels_won: u32,
    pub duels_lost: u32,
    /// The observer saw the enemy first (not `mutual`) and won / lost.
    pub seen_first_won: u32,
    pub seen_first_lost: u32,
    /// Counts behind `preaim_pct`, `too_high_pct` and `too_low_pct`.
    pub preaimed: u32,
    pub too_high: u32,
    pub too_low: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KillTypes {
    pub through_smoke: u32,
    pub while_blind: u32,
    pub blind_victim: u32,
    pub airborne: u32,
    pub crouched: u32,
    /// The killing shot was fired above the accurate speed or in the air.
    pub moving: u32,
    pub wallbang: u32,
    pub close: u32,
    pub mid: u32,
    pub long: u32,
    pub flash_assists: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Rounds where the player took the round's first duel (kill or death).
    pub attempts: u32,
    pub won: u32,
    /// attempts / rounds.
    pub attempt_pct: Option<f64>,
    /// won / attempts.
    pub success_pct: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Utility {
    pub thrown: BTreeMap<String, u32>,
    /// Damage dealt to enemies without a hit group: grenades and fire.
    pub damage: u32,
    pub enemies_flashed: u32,
    pub enemy_blind_seconds: f64,
    pub flash_assists: u32,
    /// Value of grenades still carried at death.
    pub unused_at_death: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BuyLine {
    pub rounds: u32,
    pub won: u32,
    pub kills: u32,
    pub damage: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Economy {
    pub eco: BuyLine,
    pub force: BuyLine,
    pub full: BuyLine,
    pub spent: u32,
    pub equipment: u32,
    /// Equipment value of the enemies the player killed.
    pub value_killed: u32,
    /// Equipment value the player carried at their deaths.
    pub value_lost: u32,
    /// value_killed / value_lost.
    pub value_ratio: Option<f64>,
    /// damage / (equipment / 1000).
    pub damage_per_1000: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Detail {
    pub movement: MovementAtShot,
    pub spray: Vec<SprayBucket>,
    /// Enemy hits by hit group.
    pub hit_groups: BTreeMap<String, u32>,
    pub weapons: Vec<WeaponLine>,
    pub crosshair: Crosshair,
    pub kills: KillTypes,
    pub entry: Entry,
    pub time: PlayerTime,
    pub utility: Utility,
    pub economy: Economy,
    /// Per-observation values behind the medians, written apart from the
    /// detail (`PlayerEntry::samples`).
    #[serde(skip)]
    pub samples: Samples,
}

/// Values of every observation behind a median, so that a median over several
/// matches is computed on the pooled values. Rounded to 0.01 (degrees) and
/// 0.1 (ms): far under the resolution of a tick.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Samples {
    /// View error at sightings in front (degrees).
    pub error: Vec<f32>,
    /// Signed vertical error (degrees, positive above).
    pub pitch: Vec<f32>,
    /// Absolute horizontal error (degrees).
    pub yaw: Vec<f32>,
    /// Sighting to first shot (ms).
    pub reaction: Vec<f32>,
    /// Sighting to first damage (ms).
    pub damage: Vec<f32>,
}

fn round_to(x: f64, step: f64) -> f32 {
    ((x / step).round() * step) as f32
}

fn ratio(n: f64, d: f64) -> Option<f64> {
    (d > 0.0).then(|| n / d)
}

pub fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let m = v.len() / 2;
    Some(if v.len().is_multiple_of(2) {
        (v[m - 1] + v[m]) / 2.0
    } else {
        v[m]
    })
}

/// Bullet rank of a shot (1 = first bullet), from the recoil index.
pub fn bullet_rank(recoil_index: f32) -> u32 {
    recoil_index.max(0.0).floor() as u32 + 1
}

fn bucket_of(rank: u32) -> usize {
    SPRAY_BUCKETS.iter().rposition(|&b| rank >= b).unwrap_or(0)
}

pub fn detail(
    log: &MatchLog,
    stats: &[PlayerStats],
    prices: &BTreeMap<String, u32>,
) -> Vec<Detail> {
    let n = log.players.len();
    let rounds: Vec<&RoundLog> = live_rounds(log).collect();
    let live = |round: u16, tick: u32| {
        rounds
            .iter()
            .find(|r| r.number == round)
            .is_some_and(|r| in_live(r, tick))
    };
    let ms = |ticks: u32| ticks as f64 * 1000.0 / log.tick_rate as f64;
    let mut out: Vec<Detail> = (0..n)
        .map(|p| Detail {
            spray: SPRAY_BUCKETS
                .iter()
                .map(|&from| SprayBucket {
                    from,
                    ..Default::default()
                })
                .collect(),
            time: log.time.get(p).cloned().unwrap_or_default(),
            ..Default::default()
        })
        .collect();
    let weapon = |d: &mut Detail, w: &str| -> usize {
        match d.weapons.iter().position(|l| l.weapon == w) {
            Some(i) => i,
            None => {
                d.weapons.push(WeaponLine {
                    weapon: w.into(),
                    ..Default::default()
                });
                d.weapons.len() - 1
            }
        }
    };

    // Shots: movement, spray, hit groups, weapons; and the killing shots.
    let mut stop = vec![(0.0f64, 0u32); n];
    let mut killing_move: Vec<(u32, Pid, Pid, ShotMove)> = Vec::new();
    for s in log.shots.iter().filter(|s| live(s.round, s.tick)) {
        let d = &mut out[s.shooter as usize];
        let hit = s.hit.as_ref().filter(|h| !h.teammate);
        let h = hit.is_some() as u32;
        let c = match s.movement {
            ShotMove::Air => &mut d.movement.air,
            ShotMove::Moving => &mut d.movement.moving,
            ShotMove::CounterStrafe => &mut d.movement.counter_strafe,
            ShotMove::Stopped => &mut d.movement.stopped,
            ShotMove::Static => &mut d.movement.still,
        };
        c.shots += 1;
        c.hits += h;
        if let Some(t) = s.stop_ms {
            stop[s.shooter as usize].0 += t as f64;
            stop[s.shooter as usize].1 += 1;
        }
        let b = &mut d.spray[bucket_of(bullet_rank(s.recoil_index))];
        b.shots += 1;
        b.hits += h;
        let i = weapon(d, &s.weapon);
        let w = &mut d.weapons[i];
        w.shots += 1;
        w.hits += h;
        if let Some(hr) = hit {
            *d.hit_groups.entry(hr.group.clone()).or_default() += 1;
            w.damage += hr.damage;
            if hr.group == "head" {
                w.head_hits += 1;
            }
            if hr.killed {
                killing_move.push((s.tick, s.shooter, hr.victim, s.movement));
            }
        }
    }

    // Kills: weapon, context, distance, economy value.
    for k in log.kills.iter().filter(|k| live(k.round, k.tick)) {
        if let Some(t) = k.context.flash_assist
            && !k.team_kill
        {
            out[t as usize].kills.flash_assists += 1;
            out[t as usize].utility.flash_assists += 1;
        }
        if k.killer != Some(k.victim) {
            out[k.victim as usize].economy.value_lost += k.victim_value;
        }
        let Some(kp) = k.killer.filter(|_| !k.team_kill) else {
            continue;
        };
        let d = &mut out[kp as usize];
        if let Some(w) = &k.weapon {
            let i = weapon(d, w);
            d.weapons[i].kills += 1;
            if k.headshot {
                d.weapons[i].headshot_kills += 1;
            }
        }
        let t = &mut d.kills;
        t.through_smoke += k.context.through_smoke as u32;
        t.while_blind += k.context.killer_blind as u32;
        t.blind_victim += k.context.victim_blind as u32;
        t.airborne += k.context.killer_airborne as u32;
        t.crouched += k.context.killer_crouched as u32;
        t.wallbang += k.penetrated as u32;
        if killing_move.iter().any(|&(tick, sh, v, m)| {
            tick == k.tick
                && sh == kp
                && v == k.victim
                && matches!(m, ShotMove::Moving | ShotMove::Air)
        }) {
            t.moving += 1;
        }
        match k.distance {
            Some(x) if x < DISTANCE_BUCKETS[0] => t.close += 1,
            Some(x) if x < DISTANCE_BUCKETS[1] => t.mid += 1,
            Some(_) => t.long += 1,
            None => {}
        }
        d.economy.value_killed += k.victim_value;
    }

    // Crosshair placement at sightings.
    let mut errs: Vec<Vec<(f64, f64, f64)>> = vec![Vec::new(); n];
    let mut react: Vec<Vec<f64>> = vec![Vec::new(); n];
    let mut dmg: Vec<Vec<f64>> = vec![Vec::new(); n];
    for s in log.sightings.iter().filter(|s| live(s.round, s.tick)) {
        let p = s.observer as usize;
        let c = &mut out[p].crosshair;
        c.sightings += 1;
        if !s.in_front {
            continue;
        }
        c.in_front += 1;
        errs[p].push((s.error as f64, s.pitch_error as f64, s.yaw_error as f64));
        if let Some(t) = s.shot_after {
            react[p].push(ms(t));
        }
        if let Some(t) = s.damage_after {
            dmg[p].push(ms(t));
        }
        match s.outcome {
            SightOutcome::Kill => {
                c.duels_won += 1;
                c.seen_first_won += !s.mutual as u32;
            }
            SightOutcome::Death => {
                c.duels_lost += 1;
                c.seen_first_lost += !s.mutual as u32;
            }
            SightOutcome::None => {}
        }
    }

    // Grenades thrown, utility damage, buys.
    for g in &log.grenades {
        if let Some(t) = g.thrower
            && live(g.round, g.throw_tick)
        {
            *out[t as usize]
                .utility
                .thrown
                .entry(g.kind.clone())
                .or_default() += 1;
        }
    }
    for dm in log.damages.iter().filter(|d| live(d.round, d.tick)) {
        if let Some(a) = dm.attacker
            && dm.group.is_none()
            && !dm.team_damage
            && a != dm.victim
        {
            out[a as usize].utility.damage += dm.amount as u32;
        }
    }
    let grenades_at_death = grenades_carried_at_death(log, prices, &live);
    for r in &rounds {
        for rp in &r.roster {
            let d = &mut out[rp.pid as usize];
            let line = match rp.buy {
                BuyKind::Eco => &mut d.economy.eco,
                BuyKind::Force => &mut d.economy.force,
                BuyKind::Full => &mut d.economy.full,
            };
            line.rounds += 1;
            line.won += (r.winner == Some(rp.side)) as u32;
            line.kills += log
                .kills
                .iter()
                .filter(|k| k.round == r.number && in_live(r, k.tick))
                .filter(|k| k.killer == Some(rp.pid) && !k.team_kill)
                .count() as u32;
            line.damage += log
                .damages
                .iter()
                .filter(|x| x.round == r.number && in_live(r, x.tick))
                .filter(|x| x.attacker == Some(rp.pid) && !x.team_damage && x.victim != rp.pid)
                .map(|x| x.amount as u32)
                .sum::<u32>();
            d.economy.spent += rp.spent;
            d.economy.equipment += rp.equipment_value;
        }
    }

    for (p, d) in out.iter_mut().enumerate() {
        let s = &stats[p];
        let m = &mut d.movement;
        let stops = (m.counter_strafe.shots + m.stopped.shots) as f64;
        m.counter_strafe_pct = ratio(m.counter_strafe.shots as f64, stops);
        m.moving_pct = ratio((m.moving.shots + m.air.shots) as f64, s.shots as f64);
        m.mean_stop_ms = ratio(stop[p].0, stop[p].1 as f64);
        m.stop_ms_sum = stop[p].0;
        m.stops = stop[p].1;
        for b in &mut d.spray {
            b.accuracy = ratio(b.hits as f64, b.shots as f64);
        }
        for w in &mut d.weapons {
            w.accuracy = ratio(w.hits as f64, w.shots as f64);
        }
        d.weapons.sort_by(|a, b| {
            b.kills
                .cmp(&a.kills)
                .then(b.shots.cmp(&a.shots))
                .then(a.weapon.cmp(&b.weapon))
        });
        let c = &mut d.crosshair;
        let e = &errs[p];
        let f = c.in_front as f64;
        c.preaimed = e.iter().filter(|x| x.0 <= PREAIM_DEG as f64).count() as u32;
        c.preaim_pct = ratio(c.preaimed as f64, f);
        c.median_error = median(e.iter().map(|x| x.0).collect());
        c.median_pitch_error = median(e.iter().map(|x| x.1).collect());
        c.median_yaw_error = median(e.iter().map(|x| x.2.abs()).collect());
        let tol = HEIGHT_TOLERANCE_DEG as f64;
        c.too_high = e.iter().filter(|x| x.1 > tol).count() as u32;
        c.too_low = e.iter().filter(|x| x.1 < -tol).count() as u32;
        c.too_high_pct = ratio(c.too_high as f64, f);
        c.too_low_pct = ratio(c.too_low as f64, f);
        d.samples = Samples {
            error: e.iter().map(|x| round_to(x.0, 0.01)).collect(),
            pitch: e.iter().map(|x| round_to(x.1, 0.01)).collect(),
            yaw: e.iter().map(|x| round_to(x.2.abs(), 0.01)).collect(),
            reaction: react[p].iter().map(|x| round_to(*x, 0.1)).collect(),
            damage: dmg[p].iter().map(|x| round_to(*x, 0.1)).collect(),
        };
        let c = &mut d.crosshair;
        c.median_reaction_ms = median(std::mem::take(&mut react[p]));
        c.median_damage_ms = median(std::mem::take(&mut dmg[p]));
        let en = &mut d.entry;
        en.won = s.opening_kills;
        en.attempts = s.opening_kills + s.opening_deaths;
        en.attempt_pct = ratio(en.attempts as f64, s.rounds as f64);
        en.success_pct = ratio(en.won as f64, en.attempts as f64);
        d.utility.enemies_flashed = s.enemies_flashed;
        d.utility.enemy_blind_seconds = s.enemy_flash_seconds;
        d.utility.unused_at_death = grenades_at_death[p];
        let ec = &mut d.economy;
        ec.value_ratio = ratio(ec.value_killed as f64, ec.value_lost as f64);
        ec.damage_per_1000 = ratio(s.damage as f64, ec.equipment as f64 / 1000.0);
    }
    out
}

/// Value of the grenades each player still carried when they died: grenades
/// bought or held at the start of the round minus those thrown before death.
/// Only purchases are recorded, so grenades kept from an earlier round count
/// only through the round they were bought in.
fn grenades_carried_at_death(
    log: &MatchLog,
    prices: &BTreeMap<String, u32>,
    live: &dyn Fn(u16, u32) -> bool,
) -> Vec<u32> {
    let mut out = vec![0u32; log.players.len()];
    for k in log.kills.iter().filter(|k| live(k.round, k.tick)) {
        let p = k.victim;
        let mut held: BTreeMap<&str, i32> = BTreeMap::new();
        for b in log
            .buys
            .iter()
            .filter(|b| b.player == p && b.round == k.round && b.tick <= k.tick)
        {
            if ["flash", "smoke", "molotov", "he"].contains(&b.item.as_str()) {
                *held.entry(b.item.as_str()).or_default() += 1;
            }
        }
        for g in log
            .grenades
            .iter()
            .filter(|g| g.thrower == Some(p) && g.round == k.round && g.throw_tick <= k.tick)
        {
            *held.entry(g.kind.as_str()).or_default() -= 1;
        }
        out[p as usize] += held
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(item, n)| prices.get(*item).copied().unwrap_or(0) * *n as u32)
            .sum::<u32>();
    }
    out
}

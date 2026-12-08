//! Spatial and tactical intelligence: Positioning (E-015), Death Cause
//! Analysis (E-024, F-022), Teammate Interference Score (F-020), Space
//! Creation (E-018), Teamplay (E-026) and heatmaps (G-011).
//!
//! Everything is computed from authoritative events, exposures (simulation
//! line of sight) and the track. The information a player could have is
//! taken from [`crate::info`], never from the omniscient state. Thresholds
//! are named constants: definitions of what is measured, not calibrated
//! coefficients. Incidents and causes keep their round and tick so the site
//! can open the replay at that moment.

use crate::aim::{Engagement, ShotError};
use crate::info::InfoIndex;
use crate::model::*;
use crate::state::sample_at;
use serde::{Deserialize, Serialize};

/// A teammate this close (u) is support; farther, the player is isolated.
pub const SUPPORT_RANGE: f32 = 800.0;
/// Window after a death in which a teammate seeing the killer could trade.
pub const TRADE_SIGHT_S: f64 = 2.0;
/// Body block: two teammates closer than this (u)...
pub const BLOCK_DISTANCE: f32 = 40.0;
/// ...for at least this long.
pub const BLOCK_MIN_S: f64 = 0.4;
/// Redundant angle: teammates within this distance (u), view yaws within
/// this angle (degrees), for at least this long, no enemy in sight.
pub const REDUNDANT_DISTANCE: f32 = 300.0;
pub const REDUNDANT_YAW: f32 = 10.0;
pub const REDUNDANT_MIN_S: f64 = 2.0;
/// Heatmap cell size (u).
pub const CELL: f32 = 128.0;

fn dist(a: Pos, b: Pos) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn side_of(r: &RoundLog, pid: Pid) -> Option<Side> {
    r.roster.iter().find(|p| p.pid == pid).map(|p| p.side)
}

fn teammates(r: &RoundLog, pid: Pid) -> Vec<Pid> {
    let s = side_of(r, pid);
    r.roster
        .iter()
        .filter(|p| Some(p.side) == s && p.pid != pid)
        .map(|p| p.pid)
        .collect()
}

/// Enemies with line of sight on `pid` at `tick`.
/// Visible (observer, enemy) pairs at the track sample ticks, built once:
/// the per-sample lookups of interference and space then cost a hash
/// lookup instead of a scan of every exposure (`ps-analyze costs`).
struct SampleSight(std::collections::HashMap<u32, Vec<(Pid, Pid)>>);

impl SampleSight {
    fn new(log: &MatchLog) -> Self {
        let ticks: std::collections::HashSet<u32> =
            log.track.samples.iter().map(|(t, _)| *t).collect();
        let mut m: std::collections::HashMap<u32, Vec<(Pid, Pid)>> = Default::default();
        for x in &log.exposures {
            for f in x
                .frames
                .iter()
                .filter(|f| f.visible && ticks.contains(&f.tick))
            {
                m.entry(f.tick).or_default().push((x.observer, x.enemy));
            }
        }
        SampleSight(m)
    }
    /// The player sees at least one enemy.
    fn sees_any(&self, pid: Pid, tick: u32) -> bool {
        self.0
            .get(&tick)
            .is_some_and(|v| v.iter().any(|(o, _)| *o == pid))
    }
    /// Distinct enemies that see the player.
    fn seen_by(&self, pid: Pid, tick: u32) -> usize {
        let mut v: Vec<Pid> = self
            .0
            .get(&tick)
            .map(|v| {
                v.iter()
                    .filter(|(_, e)| *e == pid)
                    .map(|(o, _)| *o)
                    .collect()
            })
            .unwrap_or_default();
        v.sort_unstable();
        v.dedup();
        v.len()
    }
}

fn exposed_to(log: &MatchLog, pid: Pid, tick: u32) -> Vec<Pid> {
    log.exposures
        .iter()
        .filter(|x| x.enemy == pid && x.start <= tick && x.end >= tick)
        .filter(|x| {
            let k = x.frames.partition_point(|f| f.tick < tick);
            x.frames.get(k).is_some_and(|f| f.tick == tick && f.visible)
        })
        .map(|x| x.observer)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathPosition {
    pub victim: Pid,
    pub killer: Option<Pid>,
    pub round: u16,
    pub tick: u32,
    pub enemies_in_sight: u32,
    pub nearest_teammate: Option<f32>,
    pub isolated: bool,
    /// A teammate saw the killer within [`TRADE_SIGHT_S`] after the death.
    pub tradable: bool,
    /// Teammates who had the killer in sight in the second before the death.
    pub crossfire: u32,
}

pub fn death_positions(log: &MatchLog, info: &InfoIndex) -> Vec<DeathPosition> {
    let rate = log.tick_rate as f64;
    let after = (TRADE_SIGHT_S * rate).round() as u32;
    let before = rate.round() as u32;
    let mut out = Vec::new();
    for k in &log.kills {
        let Some(r) = log.rounds.iter().find(|r| r.number == k.round) else {
            continue;
        };
        let mates = teammates(r, k.victim);
        let s = sample_at(&log.track, k.tick);
        let nearest = s.and_then(|s| {
            mates
                .iter()
                .filter_map(|m| s.get(*m as usize))
                .filter(|p| p.flags & flags::ALIVE != 0)
                .map(|p| dist(p.pos, k.victim_pos))
                .min_by(f32::total_cmp)
        });
        let (tradable, crossfire) = match k.killer.filter(|_| !k.team_kill) {
            Some(killer) => (
                mates.iter().any(|m| {
                    info.first_seen(*m, killer, k.tick, k.tick + after)
                        .is_some()
                }),
                mates
                    .iter()
                    .filter(|m| {
                        info.last_seen(**m, killer, k.tick)
                            .is_some_and(|t| k.tick - t <= before)
                    })
                    .count() as u32,
            ),
            None => (false, 0),
        };
        out.push(DeathPosition {
            victim: k.victim,
            killer: k.killer,
            round: k.round,
            tick: k.tick,
            enemies_in_sight: exposed_to(log, k.victim, k.tick.saturating_sub(1)).len() as u32,
            nearest_teammate: nearest,
            isolated: nearest.is_none_or(|d| d > SUPPORT_RANGE),
            tradable,
            crossfire,
        });
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Aim,
    Recoil,
    Movement,
    Placement,
    Decision,
    Awareness,
    Utility,
    Support,
    Economy,
    OpponentExecution,
    Undetermined,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Factor {
    pub cause: Cause,
    /// Rule-based strength of the evidence, 0–1 (not a calibrated probability).
    pub confidence: f32,
    pub evidence: String,
    /// Tick the evidence refers to.
    pub tick: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathAnalysis {
    pub victim: Pid,
    pub killer: Option<Pid>,
    pub round: u16,
    pub tick: u32,
    pub factors: Vec<Factor>,
    /// Technical factors (network, frame time) are not measurable from a
    /// replay: always listed as unknown, never asserted.
    pub technical: String,
}

fn push(f: &mut Vec<Factor>, cause: Cause, confidence: f32, evidence: String, tick: u32) {
    f.push(Factor {
        cause,
        confidence: confidence.clamp(0.0, 1.0),
        evidence,
        tick,
    })
}

/// Death Cause Analysis: every factor whose evidence is present, none
/// forced. `Undetermined` when no factor applies.
pub fn death_causes(
    log: &MatchLog,
    info: &InfoIndex,
    eng: &[Engagement],
    shot_err: &[ShotError],
    positions: &[DeathPosition],
    prices: &dyn Fn(u8) -> f64,
) -> Vec<DeathAnalysis> {
    let rate = log.tick_rate as f64;
    let ms = |t: u32| t as f64 * 1000.0 / rate;
    let mut out = Vec::new();
    for (k, pos) in log.kills.iter().zip(positions) {
        let Some(killer) = k.killer.filter(|_| !k.team_kill) else {
            continue;
        };
        let Some(r) = log.rounds.iter().find(|r| r.number == k.round) else {
            continue;
        };
        let mut f: Vec<Factor> = Vec::new();
        // The victim's own engagement on the killer, the latest before the death.
        let own = eng
            .iter()
            .filter(|e| e.observer == k.victim && e.enemy == killer && e.start <= k.tick)
            .max_by_key(|e| e.start);
        let theirs = eng
            .iter()
            .filter(|e| e.observer == killer && e.enemy == k.victim && e.start <= k.tick)
            .max_by_key(|e| e.start);
        let v_shots: Vec<(usize, &ShotRec)> = log
            .shots
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.shooter == k.victim && s.tick <= k.tick && own.is_some_and(|e| s.tick >= e.start)
            })
            .collect();
        match own {
            None => {
                let mates = teammates(r, k.victim);
                let kn = info.knows(k.victim, killer, k.tick, &mates);
                if kn.heard || kn.team {
                    push(
                        &mut f,
                        Cause::Awareness,
                        0.7,
                        format!(
                            "jamais vu le tueur avant la mort, alors qu'il était {}",
                            if kn.heard {
                                "audible"
                            } else {
                                "signalé par l'équipe (hypothèse : information partagée)"
                            }
                        ),
                        k.tick,
                    );
                } else {
                    push(
                        &mut f,
                        Cause::Awareness,
                        0.4,
                        "tué par un ennemi jamais vu ni entendu (angle non couvert)".into(),
                        k.tick,
                    );
                }
            }
            Some(e) => {
                let seen_ms = ms(k.tick - e.start);
                let hits = v_shots
                    .iter()
                    .filter(|(_, s)| s.hit.as_ref().is_some_and(|h| h.victim == killer))
                    .count();
                if e.initial_error >= 15.0 {
                    push(
                        &mut f,
                        Cause::Placement,
                        ((e.initial_error - 15.0) / 30.0 + 0.5).min(1.0),
                        format!(
                            "viseur à {:.0}° du tueur quand il est apparu",
                            e.initial_error
                        ),
                        e.start,
                    );
                }
                if seen_ms >= 300.0 && !v_shots.is_empty() && hits == 0 {
                    push(
                        &mut f,
                        Cause::Aim,
                        0.6,
                        format!(
                            "{} tirs sans toucher en {:.0} ms de duel",
                            v_shots.len(),
                            seen_ms
                        ),
                        e.start,
                    );
                } else if seen_ms >= 300.0 && v_shots.is_empty() {
                    push(
                        &mut f,
                        Cause::Aim,
                        0.4,
                        format!("aucun tir en {seen_ms:.0} ms avec le tueur en vue"),
                        e.start,
                    );
                }
                let spray: Vec<f32> = v_shots
                    .iter()
                    .filter(|(_, s)| s.recoil_index >= 3.0)
                    .filter_map(|(i, _)| {
                        shot_err
                            .iter()
                            .find(|x| x.shot == *i)
                            .and_then(|x| x.compensation)
                    })
                    .collect();
                if spray.len() >= 3 {
                    let m = spray.iter().sum::<f32>() / spray.len() as f32;
                    if m < 0.3 {
                        push(
                            &mut f,
                            Cause::Recoil,
                            0.5 + (0.3 - m),
                            format!(
                                "recul compensé à {:.0} % sur {} balles de spray",
                                m * 100.0,
                                spray.len()
                            ),
                            v_shots[0].1.tick,
                        );
                    }
                }
                let moving = v_shots
                    .iter()
                    .filter(|(_, s)| matches!(s.movement, ShotMove::Moving | ShotMove::Air))
                    .count();
                if v_shots.len() >= 2 && moving * 2 >= v_shots.len() {
                    push(
                        &mut f,
                        Cause::Movement,
                        moving as f32 / v_shots.len() as f32,
                        format!("{moving} tirs sur {} en mouvement", v_shots.len()),
                        v_shots[0].1.tick,
                    );
                }
                // Opponent was simply fast and precise.
                if let Some(t) = theirs
                    && t.kill.observed
                    && ms(t.kill.ticks) <= 350.0
                    && e.initial_error < 5.0
                {
                    push(
                        &mut f,
                        Cause::OpponentExecution,
                        0.6,
                        format!(
                            "tué en {:.0} ms après être apparu, viseur bien placé",
                            ms(t.kill.ticks)
                        ),
                        t.start,
                    );
                }
            }
        }
        if pos.enemies_in_sight >= 2 {
            push(
                &mut f,
                Cause::Decision,
                0.4 + 0.15 * (pos.enemies_in_sight - 2) as f32,
                format!(
                    "exposé à {} ennemis au moment de la mort",
                    pos.enemies_in_sight
                ),
                k.tick,
            );
        }
        if k.context.victim_blind {
            push(
                &mut f,
                Cause::Utility,
                0.7,
                "aveuglé au moment de la mort".into(),
                k.tick,
            );
        } else if k.context.through_smoke {
            push(
                &mut f,
                Cause::Utility,
                0.4,
                "tué à travers une fumée".into(),
                k.tick,
            );
        }
        if !pos.tradable && pos.isolated {
            push(
                &mut f,
                Cause::Support,
                0.5,
                format!(
                    "aucun coéquipier à moins de {:.0} u ni en vue du tueur dans les {:.0} s",
                    SUPPORT_RANGE, TRADE_SIGHT_S
                ),
                k.tick,
            );
        }
        let s = sample_at(&log.track, k.tick.saturating_sub(1));
        if let Some(s) = s {
            let vw = s
                .get(k.victim as usize)
                .map(|p| prices(p.weapon))
                .unwrap_or(0.0);
            let kw = s
                .get(killer as usize)
                .map(|p| prices(p.weapon))
                .unwrap_or(0.0);
            if kw >= 1000.0 && vw <= kw * 0.5 {
                push(
                    &mut f,
                    Cause::Economy,
                    0.5,
                    format!("arme de {vw:.0} contre {kw:.0}"),
                    k.tick,
                );
            }
        }
        if f.is_empty() {
            push(
                &mut f,
                Cause::Undetermined,
                0.0,
                "aucun facteur observable".into(),
                k.tick,
            );
        }
        out.push(DeathAnalysis {
            victim: k.victim,
            killer: k.killer,
            round: k.round,
            tick: k.tick,
            factors: f,
            technical: "non mesurable depuis un replay".into(),
        });
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncidentKind {
    /// A shot of the player hit a teammate (line of fire obstructed).
    LineOfFire,
    /// Two teammates in contact long enough to hinder each other.
    BodyBlock,
    /// Teammates holding the same angle from the same spot.
    RedundantAngle,
    /// A flash of the player blinded a teammate.
    TeamFlash,
    /// Two teammates close together killed by the same enemy within
    /// [`STACK_S`]: spacing that let one enemy take both.
    BadSpacing,
    /// The player died while a teammate's flash was in the air, before it
    /// burst ([`PREMATURE_S`]): exposed before the support arrived.
    PrematureExposure,
}

/// Two deaths to the same enemy within this delay, victims closer than
/// [`STACK_DISTANCE`], are a spacing incident.
pub const STACK_S: f64 = 2.0;
pub const STACK_DISTANCE: f32 = 300.0;
/// A teammate flash bursting within this delay after a death, closer than
/// [`PREMATURE_DISTANCE`] to it, makes the death premature.
pub const PREMATURE_S: f64 = 1.5;
pub const PREMATURE_DISTANCE: f32 = 1200.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Incident {
    pub kind: IncidentKind,
    pub player: Pid,
    pub teammate: Pid,
    pub round: u16,
    pub tick: u32,
    pub seconds: f64,
    /// 0–1, from the duration or damage, and the consequence below.
    pub severity: f32,
    /// One of the two died within 2 s with an enemy in sight: observable
    /// consequence (not proof of causation).
    pub consequence: bool,
}

/// Incidents of the Teammate Interference Score. The score describes
/// friction in team play; it is never an accusation of intent.
pub fn interference(log: &MatchLog) -> Vec<Incident> {
    let rate = log.tick_rate as f64;
    let mut out = Vec::new();
    let died_soon = |p: Pid, tick: u32| {
        log.kills
            .iter()
            .any(|k| k.victim == p && k.tick >= tick && (k.tick - tick) as f64 <= 2.0 * rate)
    };
    for s in &log.shots {
        if let Some(h) = s.hit.as_ref().filter(|h| h.teammate) {
            out.push(Incident {
                kind: IncidentKind::LineOfFire,
                player: s.shooter,
                teammate: h.victim,
                round: s.round,
                tick: s.tick,
                seconds: 0.0,
                severity: (h.damage as f32 / 100.0).clamp(0.1, 1.0),
                consequence: h.killed || died_soon(h.victim, s.tick),
            });
        }
    }
    for fl in log.flashes.iter().filter(|f| f.enemy == Some(false)) {
        let Some(t) = fl.thrower.filter(|t| *t != fl.victim) else {
            continue;
        };
        out.push(Incident {
            kind: IncidentKind::TeamFlash,
            player: t,
            teammate: fl.victim,
            round: fl.round,
            tick: fl.tick,
            seconds: fl.duration as f64,
            severity: (fl.duration / 3.0).clamp(0.1, 1.0),
            consequence: died_soon(fl.victim, fl.tick),
        });
    }
    // Spacing: one enemy kills two close teammates in quick succession.
    let enemy_kills: Vec<&KillRec> = log
        .kills
        .iter()
        .filter(|k| !k.team_kill && k.killer.is_some())
        .collect();
    for (i, a) in enemy_kills.iter().enumerate() {
        for b in &enemy_kills[i + 1..] {
            if b.round == a.round
                && b.killer == a.killer
                && b.victim_side == a.victim_side
                && b.victim != a.victim
                && b.tick >= a.tick
                && (b.tick - a.tick) as f64 <= STACK_S * rate
                && dist(a.victim_pos, b.victim_pos) < STACK_DISTANCE
            {
                out.push(Incident {
                    kind: IncidentKind::BadSpacing,
                    player: a.victim,
                    teammate: b.victim,
                    round: a.round,
                    tick: a.tick,
                    seconds: (b.tick - a.tick) as f64 / rate,
                    severity: 0.5,
                    consequence: true,
                });
            }
        }
    }
    // Premature exposure: death just before a teammate's flash burst nearby.
    for k in &enemy_kills {
        for g in log.grenades.iter().filter(|g| {
            g.kind == "flash"
                && g.round == k.round
                && g.thrower.is_some_and(|t| t != k.victim)
                && g.throw_tick <= k.tick
        }) {
            let (Some(t), Some(pos), Some(thrower)) = (g.detonate_tick, g.detonate_pos, g.thrower)
            else {
                continue;
            };
            let mate = log
                .rounds
                .iter()
                .find(|r| r.number == k.round)
                .and_then(|r| r.roster.iter().find(|p| p.pid == thrower))
                .is_some_and(|p| p.side == k.victim_side);
            if mate
                && t > k.tick
                && (t - k.tick) as f64 <= PREMATURE_S * rate
                && dist(pos, k.victim_pos) < PREMATURE_DISTANCE
            {
                out.push(Incident {
                    kind: IncidentKind::PrematureExposure,
                    player: k.victim,
                    teammate: thrower,
                    round: k.round,
                    tick: k.tick,
                    seconds: (t - k.tick) as f64 / rate,
                    severity: 0.5,
                    consequence: true,
                });
                break;
            }
        }
    }
    // Track-based incidents: runs of consecutive samples.
    let sight = SampleSight::new(log);
    let every = log.track.every.max(1) as f64;
    let block_n = ((BLOCK_MIN_S * rate) / every).ceil() as usize;
    let red_n = ((REDUNDANT_MIN_S * rate) / every).ceil() as usize;
    for r in crate::stats::live_rounds(log) {
        let (Some(live), Some(end)) = (r.live_tick, r.end_tick) else {
            continue;
        };
        let rows: Vec<&(u32, Vec<PlayerSample>)> = log
            .track
            .samples
            .iter()
            .filter(|(t, _)| *t >= live && *t <= end)
            .collect();
        for (i, a) in r.roster.iter().enumerate() {
            for b in r.roster.iter().skip(i + 1).filter(|b| b.side == a.side) {
                let mut block = 0usize;
                let mut red = 0usize;
                let flush = |out: &mut Vec<Incident>, kind, n: usize, t_end: u32| {
                    let secs = n as f64 * every / rate;
                    let start = t_end.saturating_sub((n as f64 * every) as u32);
                    out.push(Incident {
                        kind,
                        player: a.pid,
                        teammate: b.pid,
                        round: r.number,
                        tick: start,
                        seconds: secs,
                        severity: (secs / 3.0).clamp(0.1, 1.0) as f32,
                        consequence: died_soon(a.pid, t_end) || died_soon(b.pid, t_end),
                    });
                };
                for (t, row) in &rows {
                    let (Some(pa), Some(pb)) = (row.get(a.pid as usize), row.get(b.pid as usize))
                    else {
                        continue;
                    };
                    let alive = pa.flags & flags::ALIVE != 0 && pb.flags & flags::ALIVE != 0;
                    let d = dist(pa.pos, pb.pos);
                    let in_block = alive && d < BLOCK_DISTANCE;
                    if in_block {
                        block += 1;
                    } else {
                        if block >= block_n {
                            flush(&mut out, IncidentKind::BodyBlock, block, *t);
                        }
                        block = 0;
                    }
                    let yaw = ps_sim_core::math::wrap_degrees(pa.yaw - pb.yaw).abs();
                    let quiet = !sight.sees_any(a.pid, *t) && !sight.sees_any(b.pid, *t);
                    let in_red = alive && d < REDUNDANT_DISTANCE && yaw < REDUNDANT_YAW && quiet;
                    if in_red {
                        red += 1;
                    } else {
                        if red >= red_n {
                            flush(&mut out, IncidentKind::RedundantAngle, red, *t);
                        }
                        red = 0;
                    }
                }
            }
        }
    }
    out.sort_by_key(|i| (i.tick, i.player));
    out
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Space {
    pub pid: Pid,
    /// Seconds of live time with two or more enemies looking at the player
    /// while at least one teammate was alive (attention drawn).
    pub attention_s: f64,
    /// Mean distance to the nearest enemy minus the team's mean, at the
    /// track samples (negative = ahead of the team).
    pub lead_u: Option<f64>,
}

pub fn space(log: &MatchLog) -> Vec<Space> {
    let rate = log.tick_rate as f64;
    let every = log.track.every.max(1) as f64;
    let mut out: Vec<Space> = log
        .players
        .iter()
        .map(|p| Space {
            pid: p.pid,
            ..Default::default()
        })
        .collect();
    let mut lead: Vec<(f64, u32)> = vec![(0.0, 0); log.players.len()];
    let sight = SampleSight::new(log);
    for r in crate::stats::live_rounds(log) {
        let (Some(live), Some(end)) = (r.live_tick, r.end_tick) else {
            continue;
        };
        for (t, row) in log
            .track
            .samples
            .iter()
            .filter(|(t, _)| *t >= live && *t <= end)
        {
            let alive = |p: &RoundPlayer| {
                row.get(p.pid as usize)
                    .is_some_and(|s| s.flags & flags::ALIVE != 0)
            };
            for side in [Side::Attack, Side::Defense] {
                let team: Vec<&RoundPlayer> = r
                    .roster
                    .iter()
                    .filter(|p| p.side == side && alive(p))
                    .collect();
                let foes: Vec<&RoundPlayer> = r
                    .roster
                    .iter()
                    .filter(|p| p.side != side && p.side != Side::Spectator && alive(p))
                    .collect();
                if team.is_empty() || foes.is_empty() {
                    continue;
                }
                let near: Vec<f64> = team
                    .iter()
                    .map(|p| {
                        foes.iter()
                            .map(|f| dist(row[p.pid as usize].pos, row[f.pid as usize].pos) as f64)
                            .fold(f64::MAX, f64::min)
                    })
                    .collect();
                let mean = near.iter().sum::<f64>() / near.len() as f64;
                for (p, n) in team.iter().zip(&near) {
                    let l = &mut lead[p.pid as usize];
                    l.0 += n - mean;
                    l.1 += 1;
                    if team.len() >= 2 && sight.seen_by(p.pid, *t) >= 2 {
                        out[p.pid as usize].attention_s += every / rate;
                    }
                }
            }
        }
    }
    for (o, (s, n)) in out.iter_mut().zip(lead) {
        o.lead_u = (n > 0).then(|| s / n as f64);
    }
    out
}

/// Heatmap of one player: counts per cell `(x, z)` of the plan.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Heatmap {
    pub pid: Pid,
    pub cell: f32,
    /// `[cell_x, cell_z, samples alive]`, sorted.
    pub presence: Vec<[i32; 3]>,
    /// `[cell_x, cell_z, count]`, sorted.
    pub kills: Vec<[i32; 3]>,
    pub deaths: Vec<[i32; 3]>,
}

fn cell(p: Pos) -> [i32; 2] {
    [(p[0] / CELL).floor() as i32, (p[2] / CELL).floor() as i32]
}

pub fn heatmaps(log: &MatchLog) -> Vec<Heatmap> {
    let mut out: Vec<Heatmap> = log
        .players
        .iter()
        .map(|p| Heatmap {
            pid: p.pid,
            cell: CELL,
            ..Default::default()
        })
        .collect();
    let mut pres: Vec<std::collections::BTreeMap<[i32; 2], i32>> =
        vec![Default::default(); log.players.len()];
    for r in crate::stats::live_rounds(log) {
        let (Some(live), Some(end)) = (r.live_tick, r.end_tick) else {
            continue;
        };
        for (_, row) in log
            .track
            .samples
            .iter()
            .filter(|(t, _)| *t >= live && *t <= end)
        {
            for (pid, s) in row.iter().enumerate() {
                if s.flags & flags::ALIVE != 0 {
                    *pres[pid].entry(cell(s.pos)).or_insert(0) += 1;
                }
            }
        }
    }
    for (h, p) in out.iter_mut().zip(pres) {
        h.presence = p.into_iter().map(|(c, n)| [c[0], c[1], n]).collect();
    }
    let n = log.players.len();
    let mut kills: Vec<std::collections::BTreeMap<[i32; 2], i32>> = vec![Default::default(); n];
    let mut deaths: Vec<std::collections::BTreeMap<[i32; 2], i32>> = vec![Default::default(); n];
    for k in &log.kills {
        if let (Some(killer), Some(kp)) = (k.killer.filter(|_| !k.team_kill), k.killer_pos) {
            *kills[killer as usize].entry(cell(kp)).or_insert(0) += 1;
        }
        *deaths[k.victim as usize]
            .entry(cell(k.victim_pos))
            .or_insert(0) += 1;
    }
    for ((h, k), d) in out.iter_mut().zip(kills).zip(deaths) {
        h.kills = k.into_iter().map(|(c, n)| [c[0], c[1], n]).collect();
        h.deaths = d.into_iter().map(|(c, n)| [c[0], c[1], n]).collect();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_floor_negative_coordinates() {
        assert_eq!(cell([0.0, 0.0, 0.0]), [0, 0]);
        assert_eq!(cell([-1.0, 0.0, 127.9]), [-1, 0]);
        assert_eq!(cell([256.0, 9.0, -128.0]), [2, -1]);
    }
}

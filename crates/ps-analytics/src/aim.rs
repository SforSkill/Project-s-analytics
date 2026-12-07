//! Aim reconstruction (E-010), flick detection (E-011), tracking (E-012),
//! recoil reconstruction (E-013) and the aim metrics built on them.
//!
//! Inputs are authoritative: the per-tick [`Exposure`] frames (view, the
//! direction to the centre of the enemy's head hitbox, the hitbox group under
//! the crosshair against the posed hitboxes) and the [`ShotAim`] of every
//! shot (view + recoil + spread, as the simulation builds the bullet). The
//! time resolution is the tick (7.8 ms at 128 Hz); no value is interpolated
//! below it.
//!
//! Conventions:
//! - angular errors are `atan2(|u×v|, u·v)` ([`crate::inference::angle_deg`]):
//!   exact near 0°;
//! - the 2-D error of a frame is `(yaw, pitch)` in degrees from the view to
//!   the target, positive to the left / up;
//! - an exposure belongs to the observer; it starts when the enemy comes into
//!   sight. Times measured from that start are **censored** when the event
//!   did not happen before the exposure ended (enemy out of sight, a death):
//!   their medians use the Kaplan–Meier estimator, never the observed
//!   values only (which would be biased towards fast events).
//!
//! Every threshold is a named constant documented in `docs/aim.md`; they are
//! definitions of the measurement, not calibrated skill coefficients.

use crate::inference::angle_deg;
use crate::model::*;
use glam::Vec3;
use ps_sim_core::math::wrap_degrees;
use serde::{Deserialize, Serialize};

/// Flick: view angular speed above which a movement starts (°/s)...
pub const FLICK_ON_DEG_S: f32 = 300.0;
/// ...and under which it ends.
pub const FLICK_OFF_DEG_S: f32 = 60.0;
/// A flick starts at least this far from the target (degrees)...
pub const FLICK_MIN_ERROR: f32 = 2.0;
/// ...and halves the error at least (it goes towards the target).
pub const FLICK_MIN_PROGRESS: f32 = 0.5;
/// Tracking: the target moves across the view at least this fast (°/s).
pub const TRACK_TARGET_DEG_S: f32 = 15.0;
/// Tracking segments shorter than this are ignored (ticks at 128 Hz ≈ 0.25 s).
pub const TRACK_MIN_TICKS: usize = 32;
/// Largest lag searched between the target and the view (ticks).
pub const TRACK_MAX_LAG: usize = 32;
/// On target lost for at least this many visible ticks before a reacquisition.
pub const REACQUIRE_GAP: usize = 4;
/// Micro-adjustment: view speed between these bounds (°/s), on target.
pub const MICRO_MIN_DEG_S: f32 = 5.0;
pub const MICRO_MAX_DEG_S: f32 = 120.0;
/// Recoil compensation is measured on bullets whose uncompensated error is
/// at least this (degrees): before that the pattern has not moved.
pub const RECOIL_MIN_DEG: f32 = 0.5;

/// A duration that may be censored: `observed = false` means the event had
/// not happened after `ticks` when observation stopped.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Timed {
    pub ticks: u32,
    pub observed: bool,
}

/// Kaplan–Meier median of censored durations (ticks); `None` when the
/// survival curve never goes under one half.
pub fn km_median(v: &[Timed]) -> Option<f64> {
    let mut d: Vec<Timed> = v.to_vec();
    d.sort_by_key(|t| (t.ticks, !t.observed));
    let mut at_risk = d.len() as f64;
    let mut s = 1.0;
    let mut i = 0;
    while i < d.len() {
        let t = d[i].ticks;
        let mut events = 0.0;
        let mut leaving = 0.0;
        while i < d.len() && d[i].ticks == t {
            if d[i].observed {
                events += 1.0;
            }
            leaving += 1.0;
            i += 1;
        }
        if events > 0.0 {
            s *= 1.0 - events / at_risk;
            if s <= 0.5 {
                return Some(t as f64);
            }
        }
        at_risk -= leaving;
    }
    None
}

/// A detected flick.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Flick {
    pub tick: u32,
    /// Error when it started (degrees).
    pub amplitude: f32,
    /// Error when it ended.
    pub end_error: f32,
    /// Peak and mean view speed (°/s).
    pub peak_speed: f32,
    pub mean_speed: f32,
    pub ticks: u32,
    /// Hitbox under the crosshair when it ended.
    pub on_target: bool,
    pub on_head: bool,
    /// Past the target along the starting error (degrees), or short of it.
    pub overshoot: f32,
    pub undershoot: f32,
}

/// One tracking segment.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrackSeg {
    pub tick: u32,
    pub ticks: u32,
    /// Share of the segment with the crosshair on a hitbox.
    pub on_target: f32,
    /// RMS of the error (degrees).
    pub rms_error: f32,
    /// Lag of the view behind the target that best explains the view (ticks).
    pub lag_ticks: u32,
    pub target_speed: f32,
}

/// The aim of one exposure, from the observer's side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Engagement {
    pub observer: Pid,
    pub enemy: Pid,
    pub round: u16,
    pub start: u32,
    pub end: u32,
    pub initial_error: f32,
    pub initial_pitch_error: f32,
    pub first_shot: Timed,
    pub first_hit: Timed,
    pub first_damage: Timed,
    pub kill: Timed,
    /// Crosshair first on a hitbox.
    pub acquisition: Timed,
    /// Straight angular distance over the path of the view until acquisition.
    pub path_efficiency: Option<f32>,
    pub flicks: Vec<Flick>,
    pub tracking: Vec<TrackSeg>,
    /// Reacquisitions of the same target after losing it (ticks each).
    pub reacquisitions: Vec<u32>,
    pub micro_adjustments: u32,
    pub on_target_ticks: u32,
    pub visible_ticks: u32,
}

fn err2(f: &AimFrame) -> (f32, f32) {
    (
        wrap_degrees(f.target_yaw - f.view_yaw),
        f.target_pitch - f.view_pitch,
    )
}

fn fwd(pitch: f32, yaw: f32) -> Vec3 {
    ps_sim_core::ViewAngles { pitch, yaw }.forward()
}

/// View angular speed at every frame (°/s), 0 for the first.
pub fn view_speeds(frames: &[AimFrame], rate: f32) -> Vec<f32> {
    let mut out = vec![0.0; frames.len()];
    for i in 1..frames.len() {
        let a = fwd(frames[i - 1].view_pitch, frames[i - 1].view_yaw);
        let b = fwd(frames[i].view_pitch, frames[i].view_yaw);
        let dt = (frames[i].tick - frames[i - 1].tick).max(1) as f32;
        out[i] = angle_deg(a, b).unwrap_or(0.0) * rate / dt;
    }
    out
}

fn target_speeds(frames: &[AimFrame], rate: f32) -> Vec<f32> {
    let mut out = vec![0.0; frames.len()];
    for i in 1..frames.len() {
        let a = fwd(frames[i - 1].target_pitch, frames[i - 1].target_yaw);
        let b = fwd(frames[i].target_pitch, frames[i].target_yaw);
        let dt = (frames[i].tick - frames[i - 1].tick).max(1) as f32;
        out[i] = angle_deg(a, b).unwrap_or(0.0) * rate / dt;
    }
    out
}

/// Flicks of an exposure (see the constants for the definition).
pub fn flicks(frames: &[AimFrame], rate: f32) -> Vec<Flick> {
    let w = view_speeds(frames, rate);
    let mut out = Vec::new();
    let mut i = 1;
    while i < frames.len() {
        if w[i] < FLICK_ON_DEG_S {
            i += 1;
            continue;
        }
        let s = i - 1;
        let mut e = i;
        while e + 1 < frames.len() && w[e + 1] >= FLICK_OFF_DEG_S {
            e += 1;
        }
        let start = &frames[s];
        let end = &frames[e];
        let amplitude = start.error;
        if amplitude >= FLICK_MIN_ERROR && end.error <= amplitude * FLICK_MIN_PROGRESS {
            // Progress along the starting error: 1 = exactly on target.
            let (sy, sp) = err2(start);
            let (ey, ep) = err2(end);
            let n2 = sy * sy + sp * sp;
            let r = if n2 > 0.0 {
                1.0 - (ey * sy + ep * sp) / n2
            } else {
                1.0
            };
            let seg = &w[s + 1..=e];
            out.push(Flick {
                tick: start.tick,
                amplitude,
                end_error: end.error,
                peak_speed: seg.iter().copied().fold(0.0, f32::max),
                mean_speed: seg.iter().sum::<f32>() / seg.len() as f32,
                ticks: end.tick - start.tick,
                on_target: end.on_target.is_some(),
                on_head: end.on_target == Some(0),
                overshoot: ((r - 1.0) * amplitude).max(0.0),
                undershoot: ((1.0 - r) * amplitude).max(0.0),
            });
        }
        i = e + 1;
    }
    out
}

fn unwrap_series(v: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(v.len());
    let mut acc = 0.0;
    for (i, x) in v.iter().enumerate() {
        if i == 0 {
            acc = *x;
        } else {
            acc += wrap_degrees(x - v[i - 1]);
        }
        out.push(acc);
    }
    out
}

/// Tracking segments: visible, already acquired (error under three head
/// radii, at least 1°) when the target starts moving across the view.
pub fn tracking(frames: &[AimFrame], rate: f32) -> Vec<TrackSeg> {
    let ts = target_speeds(frames, rate);
    let mut out = Vec::new();
    let mut i = 1;
    while i < frames.len() {
        let near = |f: &AimFrame| f.error <= (3.0 * f.head_radius).max(1.0);
        if !(frames[i].visible && ts[i] >= TRACK_TARGET_DEG_S && near(&frames[i])) {
            i += 1;
            continue;
        }
        let s = i;
        while i < frames.len() && frames[i].visible && ts[i] >= TRACK_TARGET_DEG_S * 0.5 {
            i += 1;
        }
        let seg = &frames[s..i];
        if seg.len() < TRACK_MIN_TICKS {
            continue;
        }
        let on = seg.iter().filter(|f| f.on_target.is_some()).count();
        let rms = (seg.iter().map(|f| f.error * f.error).sum::<f32>() / seg.len() as f32).sqrt();
        let vy = unwrap_series(&seg.iter().map(|f| f.view_yaw).collect::<Vec<_>>());
        let ty = unwrap_series(&seg.iter().map(|f| f.target_yaw).collect::<Vec<_>>());
        let vp: Vec<f32> = seg.iter().map(|f| f.view_pitch).collect();
        let tp: Vec<f32> = seg.iter().map(|f| f.target_pitch).collect();
        let mut best = (f32::MAX, 0usize);
        for lag in 0..=TRACK_MAX_LAG.min(seg.len() / 2) {
            let n = seg.len() - lag;
            let mse = (0..n)
                .map(|k| {
                    let dy = vy[k + lag] - ty[k];
                    let dp = vp[k + lag] - tp[k];
                    dy * dy + dp * dp
                })
                .sum::<f32>()
                / n as f32;
            if mse < best.0 {
                best = (mse, lag);
            }
        }
        out.push(TrackSeg {
            tick: seg[0].tick,
            ticks: seg.len() as u32,
            on_target: on as f32 / seg.len() as f32,
            rms_error: rms,
            lag_ticks: best.1 as u32,
            target_speed: ts[s..i].iter().sum::<f32>() / seg.len() as f32,
        });
    }
    out
}

/// Builds the engagement of every exposure.
pub fn engagements(log: &MatchLog) -> Vec<Engagement> {
    let rate = log.tick_rate as f32;
    let mut out = Vec::with_capacity(log.exposures.len());
    for x in &log.exposures {
        let Some(first) = x.frames.first() else {
            continue;
        };
        if !first.observer_alive {
            continue;
        }
        // Observation window: until the last visible tick (a death ends it).
        let horizon = x.end - x.start;
        let timed = |t: Option<u32>| match t {
            Some(t) if t >= x.start && t <= x.end => Timed {
                ticks: t - x.start,
                observed: true,
            },
            _ => Timed {
                ticks: horizon,
                observed: false,
            },
        };
        let from = log.shots.partition_point(|s| s.tick < x.start);
        let shots = log.shots[from..]
            .iter()
            .take_while(|s| s.tick <= x.end)
            .filter(|s| s.shooter == x.observer);
        let mut first_shot = None;
        let mut first_hit = None;
        for s in shots {
            first_shot.get_or_insert(s.tick);
            if first_hit.is_none() && s.hit.as_ref().is_some_and(|h| h.victim == x.enemy) {
                first_hit = Some(s.tick);
            }
        }
        let from = log.damages.partition_point(|d| d.tick < x.start);
        let first_damage = log.damages[from..]
            .iter()
            .take_while(|d| d.tick <= x.end)
            .find(|d| d.attacker == Some(x.observer) && d.victim == x.enemy)
            .map(|d| d.tick);
        let from = log.kills.partition_point(|k| k.tick < x.start);
        let kill = log.kills[from..]
            .iter()
            .take_while(|k| k.tick <= x.end)
            .find(|k| k.killer == Some(x.observer) && k.victim == x.enemy)
            .map(|k| k.tick);
        let acq = x
            .frames
            .iter()
            .position(|f| f.visible && f.on_target.is_some());
        let w = view_speeds(&x.frames, rate);
        let path_efficiency = acq.filter(|&a| a > 0).and_then(|a| {
            let path: f32 = w[1..=a].iter().map(|v| v / rate).sum();
            (path > 1e-3).then(|| (first.error / path).min(1.0))
        });
        let mut reacq = Vec::new();
        let mut off_run = 0usize;
        let mut acquired = false;
        let mut micro = 0u32;
        let mut on_ticks = 0u32;
        let mut prev_sign: Option<(f32, f32)> = None;
        for (i, f) in x.frames.iter().enumerate() {
            if !f.visible {
                continue;
            }
            if f.on_target.is_some() {
                on_ticks += 1;
                if acquired && off_run >= REACQUIRE_GAP {
                    reacq.push(off_run as u32);
                }
                acquired = true;
                off_run = 0;
                // Micro-adjustments: direction changes of a slow view movement on target.
                if i > 0 && w[i] >= MICRO_MIN_DEG_S && w[i] <= MICRO_MAX_DEG_S {
                    let d = (
                        wrap_degrees(f.view_yaw - x.frames[i - 1].view_yaw),
                        f.view_pitch - x.frames[i - 1].view_pitch,
                    );
                    if let Some(p) = prev_sign
                        && p.0 * d.0 + p.1 * d.1 < 0.0
                    {
                        micro += 1;
                    }
                    prev_sign = Some(d);
                }
            } else if acquired {
                off_run += 1;
            }
        }
        let (_, pe) = err2(first);
        out.push(Engagement {
            observer: x.observer,
            enemy: x.enemy,
            round: x.round,
            start: x.start,
            end: x.end,
            initial_error: first.error,
            initial_pitch_error: -pe,
            first_shot: timed(first_shot),
            first_hit: timed(first_hit),
            first_damage: timed(first_damage),
            kill: timed(kill),
            acquisition: timed(acq.map(|a| x.frames[a].tick)),
            path_efficiency,
            flicks: flicks(&x.frames, rate),
            tracking: tracking(&x.frames, rate),
            reacquisitions: reacq,
            micro_adjustments: micro,
            on_target_ticks: on_ticks,
            visible_ticks: x.frames.iter().filter(|f| f.visible).count() as u32,
        });
    }
    out
}

/// Error decomposition of one shot at the enemy it was aimed at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShotError {
    pub shot: usize,
    pub target: Pid,
    /// View to target (the player's aim).
    pub aim: f32,
    /// Recoil offset and spread offset (magnitudes, degrees).
    pub recoil: f32,
    pub spread: f32,
    /// Bullet to target.
    pub total: f32,
    /// Spray bullets: what the error would have been without moving the
    /// mouse since the first bullet, and the compensation achieved
    /// (`1 − total_without_spread / uncompensated`, clipped to [−1, 1]).
    pub uncompensated: Option<f32>,
    pub compensation: Option<f32>,
    /// Bullet without its spread to target (view + recoil).
    pub no_spread: f32,
    /// Spray bullets with a recoil offset of at least [`RECOIL_MIN_DEG`] on
    /// the axis: |view change since the first bullet + recoil offset|, the
    /// part of the recoil left uncorrected (or corrected too much), degrees.
    pub vertical_residual: Option<f32>,
    pub horizontal_residual: Option<f32>,
    /// Vertical correction past the recoil by more than 25 %.
    pub overcompensated: Option<bool>,
}

/// The target of a shot: among the exposures of the shooter at that tick, the
/// enemy whose head direction is closest to the bullet direction.
pub fn shot_errors(log: &MatchLog) -> Vec<ShotError> {
    let mut out = Vec::new();
    // Exposures by observer, for lookup.
    let mut by_obs: Vec<Vec<&Exposure>> = vec![Vec::new(); log.players.len()];
    for x in &log.exposures {
        if let Some(v) = by_obs.get_mut(x.observer as usize) {
            v.push(x);
        }
    }
    // First bullet of the current spray of each shooter: (view pitch, view yaw).
    let mut spray_start: Vec<Option<(f32, f32)>> = vec![None; log.players.len()];
    for (i, (s, a)) in log.shots.iter().zip(&log.shot_aim).enumerate() {
        let sh = s.shooter as usize;
        if s.recoil_index < 0.5 {
            spray_start[sh] = Some((a.view_pitch, a.view_yaw));
        }
        let Some(cands) = by_obs.get(sh) else {
            continue;
        };
        let bullet = (
            a.view_pitch + a.recoil_pitch + a.spread_pitch,
            a.view_yaw + a.recoil_yaw + a.spread_yaw,
        );
        let mut best: Option<(f32, &AimFrame, Pid)> = None;
        for x in cands {
            if s.tick < x.start || s.tick > x.end {
                continue;
            }
            let k = x.frames.partition_point(|f| f.tick < s.tick);
            let Some(f) = x.frames.get(k).filter(|f| f.tick == s.tick && f.visible) else {
                continue;
            };
            let e = angle_deg(fwd(bullet.0, bullet.1), fwd(f.target_pitch, f.target_yaw))
                .unwrap_or(180.0);
            if best.is_none_or(|b| e < b.0) {
                best = Some((e, f, x.enemy));
            }
        }
        let Some((total, f, target)) = best else {
            continue;
        };
        let t = fwd(f.target_pitch, f.target_yaw);
        let aim = angle_deg(fwd(a.view_pitch, a.view_yaw), t).unwrap_or(180.0);
        let no_spread = angle_deg(
            fwd(a.view_pitch + a.recoil_pitch, a.view_yaw + a.recoil_yaw),
            t,
        )
        .unwrap_or(180.0);
        let mut vertical_residual = None;
        let mut horizontal_residual = None;
        let mut overcompensated = None;
        if let Some((p0, y0)) = spray_start[sh].filter(|_| s.recoil_index >= 0.5) {
            let dp = a.view_pitch - p0;
            let dy = wrap_degrees(a.view_yaw - y0);
            if a.recoil_pitch.abs() >= RECOIL_MIN_DEG {
                vertical_residual = Some((dp + a.recoil_pitch).abs());
                overcompensated = Some(-dp * a.recoil_pitch.signum() > 1.25 * a.recoil_pitch.abs());
            }
            if a.recoil_yaw.abs() >= RECOIL_MIN_DEG {
                horizontal_residual = Some((dy + a.recoil_yaw).abs());
            }
        }
        let (uncompensated, compensation) = match spray_start[sh] {
            Some((p0, y0)) if s.recoil_index >= 0.5 => {
                let u = angle_deg(fwd(p0 + a.recoil_pitch, y0 + a.recoil_yaw), t).unwrap_or(180.0);
                (
                    Some(u),
                    (u >= RECOIL_MIN_DEG).then(|| (1.0 - no_spread / u).clamp(-1.0, 1.0)),
                )
            }
            _ => (None, None),
        };
        out.push(ShotError {
            shot: i,
            target,
            aim,
            recoil: (a.recoil_pitch.powi(2) + a.recoil_yaw.powi(2)).sqrt(),
            spread: (a.spread_pitch.powi(2) + a.spread_yaw.powi(2)).sqrt(),
            total,
            uncompensated,
            compensation,
            no_spread,
            vertical_residual,
            horizontal_residual,
            overcompensated,
        });
    }
    out
}

/// One spray: consecutive shots of a shooter from a first bullet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spray {
    pub shooter: Pid,
    pub round: u16,
    pub first_tick: u32,
    pub bullets: u32,
    /// Enemies hit, in order of first hit, with the tick of that hit.
    pub victims: Vec<(Pid, u32)>,
    pub killed: u32,
    /// Bullets fired after the spray's last kill that hit no enemy.
    pub after_kill_misses: u32,
}

/// Every spray of the match (a new spray starts at a bullet with recoil index 0).
pub fn sprays(log: &MatchLog) -> Vec<Spray> {
    let mut out: Vec<Spray> = Vec::new();
    let mut cur: Vec<Option<usize>> = vec![None; log.players.len()];
    for s in &log.shots {
        let sh = s.shooter as usize;
        if sh >= cur.len() {
            continue;
        }
        if s.recoil_index < 0.5 || cur[sh].is_none() {
            out.push(Spray {
                shooter: s.shooter,
                round: s.round,
                first_tick: s.tick,
                bullets: 0,
                victims: Vec::new(),
                killed: 0,
                after_kill_misses: 0,
            });
            cur[sh] = Some(out.len() - 1);
        }
        let sp = &mut out[cur[sh].unwrap()];
        sp.bullets += 1;
        match s.hit.as_ref().filter(|h| !h.teammate) {
            Some(h) => {
                if !sp.victims.iter().any(|v| v.0 == h.victim) {
                    sp.victims.push((h.victim, s.tick));
                }
                if h.killed {
                    sp.killed += 1;
                    sp.after_kill_misses = 0;
                }
            }
            None if sp.killed > 0 => sp.after_kill_misses += 1,
            None => {}
        }
    }
    out
}

/// Sprays that hit two different enemies (spray transfer), per shooter.
pub fn spray_transfers(log: &MatchLog) -> Vec<(Pid, u32, u32)> {
    // (shooter, transfers attempted = sprays with hits on ≥ 2 enemies, sprays with a hit)
    let mut out: Vec<(Pid, u32, u32)> = log.players.iter().map(|p| (p.pid, 0, 0)).collect();
    let mut cur: Vec<Vec<Pid>> = vec![Vec::new(); log.players.len()];
    let close = |out: &mut Vec<(Pid, u32, u32)>, cur: &mut Vec<Pid>, sh: usize| {
        if !cur.is_empty() {
            out[sh].2 += 1;
            let mut v = cur.clone();
            v.sort();
            v.dedup();
            if v.len() >= 2 {
                out[sh].1 += 1;
            }
        }
        cur.clear();
    };
    for s in &log.shots {
        let sh = s.shooter as usize;
        if sh >= cur.len() {
            continue;
        }
        if s.recoil_index < 0.5 {
            let mut c = std::mem::take(&mut cur[sh]);
            close(&mut out, &mut c, sh);
        }
        if let Some(h) = s.hit.as_ref().filter(|h| !h.teammate) {
            cur[sh].push(h.victim);
        }
    }
    for (sh, slot) in cur.iter_mut().enumerate() {
        let mut c = std::mem::take(slot);
        close(&mut out, &mut c, sh);
    }
    out
}

/// Time from a kill to the crosshair on another visible enemy (target
/// switching), per killer, in ticks; censored when no other enemy was
/// visible or none was acquired.
pub fn target_switches(log: &MatchLog) -> Vec<(Pid, Timed)> {
    let mut out = Vec::new();
    for k in &log.kills {
        let Some(killer) = k.killer.filter(|_| !k.team_kill) else {
            continue;
        };
        let mut best: Option<Timed> = None;
        for x in log
            .exposures
            .iter()
            .filter(|x| x.observer == killer && x.enemy != k.victim)
            .filter(|x| x.start <= k.tick && x.end > k.tick)
        {
            let after = x.frames.iter().filter(|f| f.tick > k.tick);
            let t = match after.clone().find(|f| f.visible && f.on_target.is_some()) {
                Some(f) => Timed {
                    ticks: f.tick - k.tick,
                    observed: true,
                },
                None => Timed {
                    ticks: x.end - k.tick,
                    observed: false,
                },
            };
            best = Some(match best {
                None => t,
                Some(b) if t.observed && (!b.observed || t.ticks < b.ticks) => t,
                Some(b) => b,
            });
        }
        if let Some(b) = best {
            out.push((killer, b));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(tick: u32, view_yaw: f32, target_yaw: f32) -> AimFrame {
        let err = wrap_degrees(target_yaw - view_yaw).abs();
        AimFrame {
            tick,
            visible: true,
            view_yaw,
            view_pitch: 0.0,
            target_yaw,
            target_pitch: 0.0,
            error: err,
            head_radius: 0.5,
            on_target: (err <= 0.5).then_some(0),
            distance: 800.0,
            observer_speed: 0.0,
            enemy_speed: 0.0,
            observer_alive: true,
            enemy_alive: true,
        }
    }

    #[test]
    fn km_median_handles_censoring() {
        let obs = |t| Timed {
            ticks: t,
            observed: true,
        };
        let cen = |t| Timed {
            ticks: t,
            observed: false,
        };
        assert_eq!(km_median(&[obs(1), obs(2), obs(3)]), Some(2.0));
        // Censored short observations do not pull the median down:
        // S(5) = 2/3, S(6) = 1/3.
        assert_eq!(
            km_median(&[cen(1), cen(1), obs(5), obs(6), obs(7)]),
            Some(6.0)
        );
        // Mostly censored: no median.
        assert_eq!(km_median(&[obs(1), cen(2), cen(3), cen(4)]), None);
        assert_eq!(km_median(&[]), None);
    }

    #[test]
    fn flick_with_overshoot_is_measured() {
        // Target 20° to the left; the view jumps 22° in 4 ticks, then settles.
        let mut f = vec![frame(0, 0.0, 20.0)];
        for (i, y) in [6.0, 13.0, 19.0, 22.0, 22.0, 21.9].iter().enumerate() {
            f.push(frame(i as u32 + 1, *y, 20.0));
        }
        let fl = flicks(&f, 128.0);
        assert_eq!(fl.len(), 1);
        let x = fl[0];
        assert_eq!(x.amplitude, 20.0);
        assert!((x.overshoot - 2.0).abs() < 1e-3, "{x:?}");
        assert_eq!(x.undershoot, 0.0);
        assert!(x.peak_speed > 800.0);
        // Same flick stopping short: undershoot.
        let mut g = vec![frame(0, 0.0, 20.0)];
        for (i, y) in [6.0, 12.0, 17.0, 17.0].iter().enumerate() {
            g.push(frame(i as u32 + 1, *y, 20.0));
        }
        let x = flicks(&g, 128.0)[0];
        assert!((x.undershoot - 3.0).abs() < 1e-3);
        // Slow movement: no flick. Movement away from the target: no flick.
        let slow: Vec<AimFrame> = (0..40).map(|i| frame(i, i as f32 * 0.5, 20.0)).collect();
        assert!(flicks(&slow, 128.0).is_empty());
        let away: Vec<AimFrame> = (0..5).map(|i| frame(i, -(i as f32) * 8.0, 20.0)).collect();
        assert!(flicks(&away, 128.0).is_empty());
    }

    #[test]
    fn tracking_lag_is_recovered() {
        // Target moves 0.5°/tick (64°/s); the view follows 6 ticks late.
        let f: Vec<AimFrame> = (0..100)
            .map(|t| {
                let target = t as f32 * 0.5;
                let view = (t as f32 - 6.0).max(0.0) * 0.5;
                let mut fr = frame(t, view, target);
                fr.head_radius = 2.0;
                fr.on_target = (fr.error <= 2.0).then_some(1);
                fr
            })
            .collect();
        // Error 3° > head radius × 3? 3 ≤ 6: acquired.
        let segs = tracking(&f, 128.0);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].lag_ticks, 6);
        assert!((segs[0].target_speed - 64.0).abs() < 1.0);
    }

    #[test]
    fn view_speed_crosses_the_yaw_seam() {
        let f = vec![frame(0, 179.0, 0.0), frame(1, -179.0, 0.0)];
        let w = view_speeds(&f, 128.0);
        assert!((w[1] - 256.0).abs() < 1.0, "{}", w[1]);
    }
}

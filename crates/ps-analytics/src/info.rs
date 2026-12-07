//! Information State Engine (E-021): what a player could reasonably know
//! about an enemy at a tick, as opposed to the server's omniscient state.
//!
//! Channels, from the most to the least certain:
//! - `visible`: in line of sight at this tick (simulation visibility);
//! - `remembered`: seen by the player within [`MEMORY_S`];
//! - `team`: seen by an alive teammate within [`TEAM_S`] (assumes the team
//!   shares what it sees; marked as an assumption wherever it is used);
//! - `heard`: the enemy fired within [`SHOT_RANGE`] in the last [`SOUND_S`],
//!   or moved at running speed on the ground within [`STEP_RANGE`] (the
//!   ranges are the game server's own sound ranges).
//!
//! Decision and death analyses compare a player only with what these
//! channels made available, never with the omniscient positions.

use crate::model::*;
use crate::state::sample_at;
use std::collections::HashMap;

pub const MEMORY_S: f64 = 3.0;
pub const TEAM_S: f64 = 2.0;
pub const SOUND_S: f64 = 1.0;
/// Server sound ranges (Project-s-server `FOOTSTEP_RANGE`, `SHOT_RANGE`).
pub const STEP_RANGE: f32 = 1100.0;
pub const SHOT_RANGE: f32 = 3500.0;
/// Footsteps are audible above this horizontal speed (u/s): running, not
/// walking (the walk key keeps a player silent).
pub const STEP_SPEED: f32 = 150.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Knowledge {
    pub visible: bool,
    pub remembered: bool,
    pub team: bool,
    pub heard: bool,
}

impl Knowledge {
    /// Any channel at all.
    pub fn any(&self) -> bool {
        self.visible || self.remembered || self.team || self.heard
    }

    /// Without the team assumption.
    pub fn own(&self) -> bool {
        self.visible || self.remembered || self.heard
    }
}

pub struct InfoIndex<'a> {
    log: &'a MatchLog,
    rate: f64,
    /// Visible ticks of each (observer, enemy), sorted.
    vis: HashMap<(Pid, Pid), Vec<u32>>,
    /// Shots by shooter: (tick, origin).
    shots: HashMap<Pid, Vec<(u32, Pos)>>,
}

impl<'a> InfoIndex<'a> {
    pub fn new(log: &'a MatchLog) -> Self {
        let mut vis: HashMap<(Pid, Pid), Vec<u32>> = HashMap::new();
        for x in &log.exposures {
            let v = vis.entry((x.observer, x.enemy)).or_default();
            v.extend(x.frames.iter().filter(|f| f.visible).map(|f| f.tick));
        }
        for v in vis.values_mut() {
            v.sort_unstable();
            v.dedup();
        }
        let mut shots: HashMap<Pid, Vec<(u32, Pos)>> = HashMap::new();
        for s in &log.shots {
            shots.entry(s.shooter).or_default().push((s.tick, s.origin));
        }
        InfoIndex {
            log,
            rate: log.tick_rate as f64,
            vis,
            shots,
        }
    }

    fn ticks(&self, s: f64) -> u32 {
        (s * self.rate).round() as u32
    }

    /// Last tick at or before `tick` at which `obs` saw `enemy`.
    pub fn last_seen(&self, obs: Pid, enemy: Pid, tick: u32) -> Option<u32> {
        let v = self.vis.get(&(obs, enemy))?;
        let i = v.partition_point(|t| *t <= tick);
        (i > 0).then(|| v[i - 1])
    }

    /// First tick at or after `from` (and at or before `to`) at which `obs` saw `enemy`.
    pub fn first_seen(&self, obs: Pid, enemy: Pid, from: u32, to: u32) -> Option<u32> {
        let v = self.vis.get(&(obs, enemy))?;
        let i = v.partition_point(|t| *t < from);
        v.get(i).copied().filter(|t| *t <= to)
    }

    pub fn knows(&self, obs: Pid, enemy: Pid, tick: u32, teammates: &[Pid]) -> Knowledge {
        let mem = self.ticks(MEMORY_S);
        let team_w = self.ticks(TEAM_S);
        let snd = self.ticks(SOUND_S);
        let last = self.last_seen(obs, enemy, tick);
        let visible = last == Some(tick);
        let remembered = last.is_some_and(|t| tick - t <= mem);
        let team = teammates.iter().any(|m| {
            *m != obs
                && self
                    .last_seen(*m, enemy, tick)
                    .is_some_and(|t| tick - t <= team_w)
        });
        let heard = self.heard(obs, enemy, tick, snd);
        Knowledge {
            visible,
            remembered,
            team,
            heard,
        }
    }

    fn heard(&self, obs: Pid, enemy: Pid, tick: u32, window: u32) -> bool {
        let Some(s) = sample_at(&self.log.track, tick) else {
            return false;
        };
        let Some(o) = s.get(obs as usize) else {
            return false;
        };
        let dist = |p: Pos| {
            let d = [p[0] - o.pos[0], p[1] - o.pos[1], p[2] - o.pos[2]];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        };
        if let Some(v) = self.shots.get(&enemy) {
            let i = v.partition_point(|(t, _)| *t + window < tick);
            if v[i..]
                .iter()
                .take_while(|(t, _)| *t <= tick)
                .any(|(_, p)| dist(*p) <= SHOT_RANGE)
            {
                return true;
            }
        }
        // Footsteps: running on the ground near the observer, between the
        // two samples around `tick`.
        let tr = &self.log.track;
        let i = tr.samples.partition_point(|(t, _)| *t <= tick);
        if i < 2 {
            return false;
        }
        let (t1, r1) = &tr.samples[i - 1];
        let (t0, r0) = &tr.samples[i - 2];
        let (Some(a), Some(b)) = (r0.get(enemy as usize), r1.get(enemy as usize)) else {
            return false;
        };
        if b.flags & flags::ALIVE == 0 || b.flags & flags::ON_GROUND == 0 || *t1 <= *t0 {
            return false;
        }
        let dt = (*t1 - *t0) as f32 / self.rate as f32;
        let dx = b.pos[0] - a.pos[0];
        let dz = b.pos[2] - a.pos[2];
        let speed = (dx * dx + dz * dz).sqrt() / dt;
        speed >= STEP_SPEED && dist(b.pos) <= STEP_RANGE
    }
}

//! Temporal reconstruction helpers (E-008): the state of a round at any tick,
//! from the recorded events and the track, using **only what happened at or
//! before that tick** (no future information leaks into a model feature).
//!
//! - alive players: roster when the round went live minus the kills at or
//!   before the tick (exact, from events);
//! - health and armor: the latest track sample at or before the tick
//!   (sampled every `Track::every` ticks; the kill events override it);
//! - equipment: value carried when the round went live, for the players
//!   still alive (purchases during the live round are rare and ignored);
//! - bomb: planted / defused from the bomb events;
//! - time left: round time from the live tick, or the bomb timer once planted.

use crate::model::*;
use crate::stats::live_rounds;

/// Seconds of a live round and of the bomb timer, from the rules of the
/// match (read from the replay header by the analysis).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timers {
    pub round_s: f64,
    pub bomb_s: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoundState {
    pub tick: u32,
    pub round: u16,
    /// Alive players by side.
    pub alive: [Vec<Pid>; 2],
    pub hp: [f64; 2],
    pub armor: [f64; 2],
    pub equipment: [f64; 2],
    pub planted: bool,
    pub time_left_s: f64,
}

/// Index of a side in [`RoundState`] arrays: attack 0, defense 1.
pub fn side_index(s: Side) -> Option<usize> {
    match s {
        Side::Attack => Some(0),
        Side::Defense => Some(1),
        Side::Spectator => None,
    }
}

/// Latest track sample at or before `tick`.
pub fn sample_at(track: &Track, tick: u32) -> Option<&Vec<PlayerSample>> {
    let i = track.samples.partition_point(|(t, _)| *t <= tick);
    (i > 0).then(|| &track.samples[i - 1].1)
}

pub fn round_state(log: &MatchLog, r: &RoundLog, tick: u32, timers: Timers) -> RoundState {
    let rate = log.tick_rate as f64;
    let dead: Vec<Pid> = log
        .kills
        .iter()
        .filter(|k| k.round == r.number && k.tick <= tick)
        .map(|k| k.victim)
        .collect();
    let mut st = RoundState {
        tick,
        round: r.number,
        alive: [Vec::new(), Vec::new()],
        hp: [0.0; 2],
        armor: [0.0; 2],
        equipment: [0.0; 2],
        planted: false,
        time_left_s: 0.0,
    };
    let sample = sample_at(&log.track, tick);
    for rp in &r.roster {
        let Some(i) = side_index(rp.side) else {
            continue;
        };
        if dead.contains(&rp.pid) {
            continue;
        }
        st.alive[i].push(rp.pid);
        let (hp, ar) = sample
            .and_then(|s| s.get(rp.pid as usize))
            .filter(|s| s.flags & flags::PRESENT != 0)
            .map(|s| (s.health as f64, s.armor as f64))
            .unwrap_or((100.0, 0.0));
        st.hp[i] += hp.max(1.0);
        st.armor[i] += ar;
        st.equipment[i] += rp.equipment_value as f64;
    }
    let plant = log
        .bomb
        .iter()
        .filter(|b| b.round == r.number && b.tick <= tick)
        .find(|b| b.kind == "planted");
    let live = r.live_tick.unwrap_or(r.freeze_tick);
    match plant {
        Some(p) => {
            st.planted = true;
            st.time_left_s = (timers.bomb_s - (tick.saturating_sub(p.tick)) as f64 / rate).max(0.0);
        }
        None => {
            st.time_left_s = (timers.round_s - (tick.saturating_sub(live)) as f64 / rate).max(0.0);
        }
    }
    st
}

/// Features of the round-win model, from the attackers' side.
pub const WIN_FEATURES: [&str; 9] = [
    "alive_diff",
    "alive_attack",
    "alive_defense",
    "hp_attack_100",
    "hp_defense_100",
    "equipment_diff_1000",
    "planted",
    "time_left_60",
    "planted_x_time_left_60",
];

pub fn win_features(s: &RoundState) -> Vec<f64> {
    let a = s.alive[0].len() as f64;
    let d = s.alive[1].len() as f64;
    let t = s.time_left_s / 60.0;
    let p = if s.planted { 1.0 } else { 0.0 };
    vec![
        a - d,
        a,
        d,
        s.hp[0] / 100.0,
        s.hp[1] / 100.0,
        (s.equipment[0] - s.equipment[1]) / 1000.0,
        p,
        t,
        p * t,
    ]
}

/// Rounds that can feed the win model: live, decided, with players on both sides.
pub fn model_rounds(log: &MatchLog) -> impl Iterator<Item = &RoundLog> {
    live_rounds(log).filter(|r| {
        r.winner.is_some()
            && r.roster.iter().any(|p| p.side == Side::Attack)
            && r.roster.iter().any(|p| p.side == Side::Defense)
    })
}

//! Counterfactual retries (« et si ? ») of the deaths of a match, on the
//! replay branching of the simulation (`ps_sim_net::branch`).
//!
//! Version `0.1`. For every death of a human player, the match is branched a
//! little before the death and replayed with one change: the victim **holds
//! position** (movement keys released, aim, crouch and shots kept as
//! recorded). Every other human keeps their recorded inputs; bots re-decide,
//! since they are part of the simulation. The result says whether the victim
//! survives the window, which kills happen instead, from which tick the match
//! differs, and the paths of the victim and the killer in both lines.
//!
//! Bots cannot be retried: their commands are recomputed by the simulation at
//! every tick, so an edit of their commands has no effect. A bots-only match
//! therefore has no retry. Rules: `docs/whatif.md`.

use crate::model::{KillRec, PlayerInfo, Pos};
use ps_sim::GameData;
use ps_sim::GameEvent;
use ps_sim::sim::Sim;
use ps_sim_core::PlayerId;
use ps_sim_core::cmd::{Buttons, UserCmd};
use ps_sim_net::branch::{Cursor, Timeline};
use ps_sim_net::record::state_hash;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const VERSION: &str = "0.1";
/// Branch start, before the death (1.5 s at 128 Hz).
pub const BEFORE_TICKS: u32 = 192;
/// Branch end, after the death (3 s at 128 Hz).
pub const AFTER_TICKS: u32 = 384;
/// Most retries computed for one match (cost: two short re-simulations each).
pub const MAX_RETRIES: usize = 64;
/// Keyframe spacing of the timeline (5 s at 128 Hz).
pub const KEYFRAME_EVERY: u32 = 640;
/// Path sampling, in ticks (16 Hz at 128 Hz).
pub const PATH_EVERY: u32 = 8;
/// Movement keys released by the « hold position » change.
pub const MOVE_KEYS: u32 =
    Buttons::FORWARD | Buttons::BACK | Buttons::LEFT | Buttons::RIGHT | Buttons::JUMP;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    /// The victim releases the movement keys for the whole window.
    Hold,
}

/// A kill inside a branch window, with player references (`pid`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowKill {
    pub tick: u32,
    pub killer: Option<u16>,
    pub victim: u16,
}

/// Positions of one player every [`PATH_EVERY`] ticks from `from`; `None`
/// while dead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Path {
    pub pid: u16,
    pub recorded: Vec<Option<Pos>>,
    pub alternative: Vec<Option<Pos>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Retry {
    /// Index of the death in `match.json` `kills`.
    pub kill: usize,
    pub round: u16,
    pub victim: u16,
    pub killer: Option<u16>,
    pub death_tick: u32,
    pub from: u32,
    pub until: u32,
    pub change: Change,
    /// First tick whose state differs from the recording; `None`: the change
    /// had no effect (the victim was not moving).
    pub diverged_at: Option<u32>,
    /// The victim is alive at `until` in the branch.
    pub survived: bool,
    pub recorded_kills: Vec<WindowKill>,
    pub alternative_kills: Vec<WindowKill>,
    /// Victim first, then the killer.
    pub paths: Vec<Path>,
    /// Recorded inputs refused in the branch (a buy by a player now dead).
    pub refused_inputs: u32,
}

/// `whatif.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WhatIf {
    pub version: String,
    pub path_every: u32,
    pub retries: Vec<Retry>,
    /// Deaths not retried: bot victims.
    pub skipped_bots: u32,
    /// Deaths not retried past [`MAX_RETRIES`].
    pub skipped_limit: u32,
}

/// The « hold position » edit of one slot.
pub fn hold(cmd: &mut UserCmd) {
    cmd.buttons_start = Buttons(cmd.buttons_start.0 & !MOVE_KEYS);
    for e in &mut cmd.events {
        e.buttons = Buttons(e.buttons.0 & !MOVE_KEYS);
    }
}

fn pos(sim: &Sim, slot: u8) -> Option<Pos> {
    let p = sim.player(PlayerId(slot))?;
    p.alive.then(|| p.mv.origin.to_array())
}

fn alive(sim: &Sim, slot: u8) -> bool {
    sim.player(PlayerId(slot)).is_some_and(|p| p.alive)
}

/// Retries every death of a human in `kills`. `players` maps the `pid` of
/// the kill records to simulation slots.
pub fn retries(
    data: Arc<GameData>,
    replay: &[u8],
    players: &[PlayerInfo],
    kills: &[KillRec],
) -> Result<WhatIf, String> {
    let mut out = WhatIf {
        version: VERSION.into(),
        path_every: PATH_EVERY,
        retries: Vec::new(),
        skipped_bots: 0,
        skipped_limit: 0,
    };
    let human = |pid: u16| players.get(pid as usize).is_some_and(|p| !p.bot);
    if !kills.iter().any(|k| human(k.victim)) {
        out.skipped_bots = kills.len() as u32;
        return Ok(out);
    }
    let tl = Timeline::load(data, replay, KEYFRAME_EVERY)?;
    // Slot → pid at a tick: slots can be reused after a disconnection, so
    // the pid of a slot is the last player of that slot seen in the kills
    // or the player list; for the paths and window kills, the player list
    // order is enough (one pid per slot in practice).
    let pid_of =
        |slot: u8| -> Option<u16> { players.iter().rev().find(|p| p.slot == slot).map(|p| p.pid) };
    for (i, k) in kills.iter().enumerate() {
        if !human(k.victim) {
            out.skipped_bots += 1;
            continue;
        }
        if out.retries.len() >= MAX_RETRIES {
            out.skipped_limit += 1;
            continue;
        }
        let victim_slot = players[k.victim as usize].slot;
        let killer_slot = k
            .killer
            .and_then(|p| players.get(p as usize))
            .map(|p| p.slot);
        let from = k.tick.saturating_sub(BEFORE_TICKS);
        let until = (k.tick + AFTER_TICKS).min(tl.end());
        let mut rec = tl.at(from)?;
        let mut alt: Cursor = rec.clone();
        let mut slots = vec![victim_slot];
        slots.extend(killer_slot.filter(|&s| s != victim_slot));
        let mut paths: Vec<Path> = slots
            .iter()
            .filter_map(|&s| {
                Some(Path {
                    pid: pid_of(s)?,
                    recorded: Vec::new(),
                    alternative: Vec::new(),
                })
            })
            .collect();
        let mut recorded_kills = Vec::new();
        let mut alternative_kills = Vec::new();
        let mut diverged_at = None;
        let mut no_edit = |_: u32, _: &mut [Option<UserCmd>]| {};
        let mut edit = |_: u32, cmds: &mut [Option<UserCmd>]| {
            if let Some(Some(c)) = cmds.get_mut(victim_slot as usize) {
                hold(c);
            }
        };
        while rec.sim.tick < until {
            let t = rec.sim.tick;
            if (t - from) % PATH_EVERY == 0 {
                for (p, &s) in paths.iter_mut().zip(&slots) {
                    p.recorded.push(pos(&rec.sim, s));
                    p.alternative.push(pos(&alt.sim, s));
                }
            }
            let ev_rec = tl.step(&mut rec, &mut no_edit, true)?;
            let ev_alt = tl.step(&mut alt, &mut edit, false)?;
            collect_kills(rec.sim.tick, &ev_rec, &pid_of, &mut recorded_kills);
            collect_kills(alt.sim.tick, &ev_alt, &pid_of, &mut alternative_kills);
            if diverged_at.is_none()
                && tl
                    .recorded_hash(alt.sim.tick)
                    .is_none_or(|h| h != state_hash(&alt.sim))
            {
                diverged_at = Some(alt.sim.tick);
            }
        }
        out.retries.push(Retry {
            kill: i,
            round: k.round,
            victim: k.victim,
            killer: k.killer,
            death_tick: k.tick,
            from,
            until,
            change: Change::Hold,
            diverged_at,
            survived: alive(&alt.sim, victim_slot),
            recorded_kills,
            alternative_kills,
            paths,
            refused_inputs: alt.refused_inputs,
        });
    }
    Ok(out)
}

fn collect_kills(
    tick: u32,
    events: &[GameEvent],
    pid_of: &dyn Fn(u8) -> Option<u16>,
    out: &mut Vec<WindowKill>,
) {
    for e in events {
        if let GameEvent::Kill { killer, victim, .. } = e
            && let Some(v) = pid_of(victim.0)
        {
            out.push(WindowKill {
                tick,
                killer: killer.and_then(|k| pid_of(k.0)),
                victim: v,
            });
        }
    }
}

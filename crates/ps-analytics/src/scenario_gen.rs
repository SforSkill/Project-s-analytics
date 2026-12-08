//! Scenario Generator: turns a real death into an exercise the game can play
//! (`ps_sim_net::scenario::Scenario`, run by the server's `--scenario` mode,
//! the client's `scenario` command and the website's Academy).
//!
//! Version `1.0`. A death with a death-cause factor gives one scenario: the
//! victim becomes the player, placed where they stood [`LEAD_S`] seconds
//! before dying, with their view, stance, health, armor and active weapon;
//! the killer and every enemy who damaged them in that window become
//! opponents, placed and armed as they were. The opponents are bots: they
//! react, they do not replay what the humans did (a bot is not a human).
//! Helmets are not in the track and are left off. The success rule is to
//! survive and kill every opponent; the measured metrics follow the cause.
//! Each scenario is checked against the game data before it is returned.

use crate::model::*;
use crate::tactics::{Cause, DeathAnalysis};
use ps_sim::GameData;
use ps_sim::training::Loadout;
use ps_sim_net::scenario::{
    Actor, Control, Opponent, Scenario, Source, Success, VERSION as SCENARIO_VERSION,
};
use serde::{Deserialize, Serialize};

pub const VERSION: &str = "1.0";
/// The scenario starts this long before the death.
pub const LEAD_S: f64 = 3.0;
pub const TIME_LIMIT_S: f32 = 15.0;
/// Factors weaker than this do not make a scenario.
pub const MIN_CONFIDENCE: f32 = 0.5;

/// Metrics an attempt is measured on, by cause.
pub fn metrics_for(cause: Cause) -> Vec<String> {
    let v: &[&str] = match cause {
        Cause::Aim => &[
            "aim.time_to_damage",
            "aim.first_bullet_accuracy",
            "aim.head_hit_rate",
        ],
        Cause::Recoil => &["recoil.spray_accuracy"],
        Cause::Movement => &[
            "movement.counter_strafe_rate",
            "movement.accurate_speed_rate",
        ],
        Cause::Placement | Cause::Awareness => &["crosshair.error", "crosshair.preaim_rate"],
        Cause::Decision | Cause::Support | Cause::Utility | Cause::Economy => &["duels.win_rate"],
        Cause::OpponentExecution | Cause::Undetermined => &["duels.win_rate"],
    };
    v.iter().map(|s| s.to_string()).collect()
}

fn cause_id(c: Cause) -> String {
    serde_json::to_value(c)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Why a death gave no scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skipped {
    pub round: u16,
    pub tick: u32,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Generated {
    pub scenarios: Vec<Scenario>,
    pub skipped: Vec<Skipped>,
}

fn sample_at(log: &MatchLog, tick: u32) -> Option<&(u32, Vec<PlayerSample>)> {
    let i = log.track.samples.partition_point(|(t, _)| *t <= tick);
    log.track.samples.get(i.checked_sub(1)?)
}

fn loadout(log: &MatchLog, s: &PlayerSample) -> Loadout {
    let w = log
        .weapons
        .get(s.weapon as usize)
        .filter(|w| {
            !matches!(
                w.as_str(),
                "knife" | "flash" | "smoke" | "molotov" | "he" | "bomb"
            )
        })
        .cloned()
        .unwrap_or_else(|| "pistol".into());
    Loadout {
        health: (s.health as i32).clamp(1, 100),
        armor: s.armor,
        helmet: false,
        weapons: vec![w],
    }
}

fn actor(log: &MatchLog, s: &PlayerSample) -> Actor {
    Actor {
        feet: s.pos,
        view: [s.pitch, s.yaw],
        crouched: s.flags & flags::DUCKED != 0,
        loadout: loadout(log, s),
    }
}

/// Scenarios from the deaths of `player` (all deaths with `None`), the
/// strongest cause of each death first. `difficulty` 0–1 (adaptive training).
pub fn generate(
    data: &GameData,
    log: &MatchLog,
    deaths: &[DeathAnalysis],
    map: &str,
    match_id: &str,
    replay_digest: Option<&str>,
    player: Option<Pid>,
    difficulty: f32,
) -> Generated {
    let rate = log.tick_rate.max(1) as f64;
    let lead = (LEAD_S * rate) as u32;
    let mut out = Generated {
        scenarios: vec![],
        skipped: vec![],
    };
    for d in deaths
        .iter()
        .filter(|d| player.is_none_or(|p| p == d.victim))
    {
        let skip = |reason: &str| Skipped {
            round: d.round,
            tick: d.tick,
            reason: reason.into(),
        };
        let Some(f) = d
            .factors
            .iter()
            .filter(|f| f.cause != Cause::Undetermined && f.confidence >= MIN_CONFIDENCE)
            .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
        else {
            out.skipped.push(skip("aucune cause assez sûre"));
            continue;
        };
        let Some(killer) = d.killer else {
            out.skipped.push(skip("mort sans tueur"));
            continue;
        };
        let live = log
            .rounds
            .iter()
            .find(|r| r.number == d.round)
            .and_then(|r| r.live_tick)
            .unwrap_or(0);
        let start = d.tick.saturating_sub(lead).max(live);
        let Some((_, row)) = sample_at(log, start) else {
            out.skipped.push(skip("pas d'échantillon de position"));
            continue;
        };
        let Some(me) = row
            .get(d.victim as usize)
            .filter(|s| s.flags & flags::ALIVE != 0)
        else {
            out.skipped.push(skip("victime absente de l'échantillon"));
            continue;
        };
        // The killer and every enemy who damaged the victim in the window.
        let mut enemies: Vec<Pid> = vec![killer];
        for dm in &log.damages {
            if dm.victim == d.victim
                && dm.tick >= start
                && dm.tick <= d.tick
                && let Some(a) = dm.attacker
                && a != d.victim
                && !enemies.contains(&a)
            {
                enemies.push(a);
            }
        }
        let opponents: Vec<Opponent> = enemies
            .iter()
            .filter_map(|e| row.get(*e as usize))
            .filter(|s| s.flags & flags::ALIVE != 0)
            .take(ps_sim_net::scenario::MAX_OPPONENTS)
            .map(|s| Opponent {
                actor: actor(log, s),
                control: Control::Bot { tuning: None },
                delay_s: 0.0,
            })
            .collect();
        if opponents.is_empty() {
            out.skipped.push(skip("tueur absent de l'échantillon"));
            continue;
        }
        let cause = cause_id(f.cause);
        let sc = Scenario {
            version: SCENARIO_VERSION,
            id: format!(
                "gen.{}.{}.{}",
                &match_id[..match_id.len().min(12)],
                d.round,
                d.tick
            ),
            title: format!("Round {} : {}", d.round, f.evidence),
            map: map.into(),
            source: Some(Source {
                replay_digest: replay_digest.map(str::to_string),
                match_id: Some(match_id.into()),
                tick: start,
                slot: log.players.get(d.victim as usize).map_or(0, |p| p.slot),
                finding: format!("death_cause.{cause}"),
            }),
            player: actor(log, me),
            opponents,
            time_limit_s: TIME_LIMIT_S,
            success: Success {
                kill_all: true,
                survive: true,
                max_damage_taken: None,
                min_hits: None,
            },
            metrics: metrics_for(f.cause),
            difficulty: difficulty.clamp(0.0, 1.0),
        };
        match sc.validate(data) {
            Ok(()) => out.scenarios.push(sc),
            Err(e) => out.skipped.push(skip(&format!("scénario invalide : {e}"))),
        }
    }
    out
}

//! Entry point: re-simulates a `.psrp` replay and produces the analysis.

use crate::adv::{AdvancedMatch, advanced};
use crate::coach::{Coaching, coaching};
use crate::collect::{Collector, mode_name};
use crate::detail::{Detail, detail};
use crate::dna::{Dna, DnaCounts, dna};
use crate::drills::{Session, session};
use crate::highlights::{Highlight, highlights};
use crate::model::*;
use crate::models::ModelSet;
use crate::quality::{Lineage, Quality, lineage, quality};
use crate::rating::{Rating, rating};
use crate::registry::{Comp, Ctx, components};
use crate::role::{RoleCounts, Roles, infer};
use crate::state::Timers;
use crate::stats::{PlayerStats, player_stats};
use crate::validate::{Validation, validate};
use crate::webreplay::{Chunk, chunks};
use ps_sim::level::Level;
use ps_sim::sim::Sim;
use ps_sim::{GameData, GameEvent};
use ps_sim_core::MAX_PLAYERS;
use ps_sim_core::cmd::UserCmd;
use ps_sim_net::record::{ReplayFrame, ReplayHeader, apply, state_hash};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum AnalyzeError {
    #[error("replay: {0}")]
    Replay(String),
    #[error(
        "game data differ from the recording (fingerprint {recorded:016x}, loaded {loaded:016x})"
    )]
    Fingerprint { recorded: u64, loaded: u64 },
    #[error("simulation: {0}")]
    Sim(String),
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Track sampling interval in ticks (4 = 32 Hz at 128 ticks/s).
    pub sample_every: u32,
    /// Registered models (xD, win probability). Without them the
    /// model-based values are unavailable (DATA_REQUIRED), never guessed.
    pub models: Option<Arc<ModelSet>>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            sample_every: 4,
            models: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerEntry {
    #[serde(flatten)]
    pub info: PlayerInfo,
    pub stats: PlayerStats,
    pub rating: Option<Rating>,
    /// Deterministic advice (`coach`); `None` under `coach::MIN_ROUNDS` rounds.
    pub coach: Option<Coaching>,
    /// Detailed statistics (`detail`).
    pub detail: Detail,
    /// Additive components of every computed metric of the registry
    /// (`registry`), keyed by metric id: what the website sums over matches.
    pub metrics: BTreeMap<String, Comp>,
    /// Per-observation values behind the median metrics, keyed by metric id.
    pub samples: BTreeMap<String, Vec<f32>>,
    /// Roles inside the player's squad (`role`); absent before this field
    /// existed. Thresholds not calibrated: shown as such.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Roles>,
    /// Player DNA of this match (`dna`). One match has no population: the
    /// percentiles are `None`; the website ranks summed counts instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dna: Option<Dna>,
    /// Counts behind the DNA, summed by the website over matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dna_counts: Option<DnaCounts>,
    /// Training drills generated from the coach tips (`drills`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drills: Option<Session>,
    /// Verified identity (`identity`), set by the ingestion from the game
    /// server's identity document; absent for a file analysed by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<crate::identity::PlayerIdentity>,
    /// S-Rating 0.2 (experimental, `rating::rating_v2`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating_v2: Option<crate::rating::RatingV2>,
}

/// The public analysis of a match (`match.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchDocument {
    pub meta: MatchMeta,
    pub players: Vec<PlayerEntry>,
    pub rounds: Vec<RoundLog>,
    pub kills: Vec<KillRec>,
    pub bomb: Vec<BombRec>,
    pub grenades: Vec<GrenadeRec>,
    pub flashes: Vec<FlashRec>,
    pub buys: Vec<BuyRec>,
    pub highlights: Vec<Highlight>,
    pub weapons: Vec<String>,
    pub validation: Validation,
    /// Web replay chunks: (round, first tick, last tick, file name, bytes).
    pub replay: Vec<ReplayChunkRef>,
    pub track_every: u32,
    pub final_state_hash: String,
    /// What this analysis may be used for (`quality`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<Quality>,
    /// Inputs and module versions that produced it (`quality::lineage`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lineage: Option<Lineage>,
    /// Duels, WPA timeline, death analyses, incidents, heatmaps and the
    /// models used (analysis v4). Per-player components are in `players[].metrics`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advanced: Option<AdvancedMatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayChunkRef {
    pub round: u16,
    pub first_tick: u32,
    pub last_tick: u32,
    pub file: String,
    pub bytes: usize,
}

pub struct Analysis {
    pub document: MatchDocument,
    /// Round and bomb timers of the replay's rules (model features).
    pub timers: Timers,
    pub log: MatchLog,
    pub chunks: Vec<Chunk>,
    /// Shots are kept out of `match.json` (size): written apart.
    pub shots: Vec<ShotRec>,
    pub damages: Vec<DamageRec>,
    /// Crosshair placement when an enemy comes into sight: written apart.
    pub sightings: Vec<Sighting>,
}

pub fn match_id(replay: &[u8]) -> String {
    let h = Sha256::digest(replay);
    h.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// Whether the file stops before its end. Version 2: no verified trailer
/// (unfinished or damaged). Version 1 has no trailer at all: its checked
/// frames must cover the file to its last byte.
fn is_truncated(bytes: &[u8], status: ps_replay::Status) -> bool {
    match status {
        ps_replay::Status::Complete => false,
        ps_replay::Status::Unfinished | ps_replay::Status::Corrupt => true,
        ps_replay::Status::Legacy => {
            let Ok(f) = ps_replay::ReplayFile::parse(bytes) else {
                return true;
            };
            let head_end = f.header.as_ptr() as usize - bytes.as_ptr() as usize + f.header.len();
            let frames: usize = f
                .frames()
                .map(|v| v.iter().map(|fr| 8 + fr.payload.len()).sum())
                .unwrap_or(usize::MAX / 2);
            head_end + frames != bytes.len()
        }
    }
}

pub fn analyze(
    data: Arc<GameData>,
    replay: &[u8],
    opts: Options,
) -> Result<Analysis, AnalyzeError> {
    let rd = ps_sim_net::record::read_replay(replay).map_err(AnalyzeError::Replay)?;
    let header: ReplayHeader = rd.header.clone();
    if header.data_fingerprint != data.fingerprint() {
        return Err(AnalyzeError::Fingerprint {
            recorded: header.data_fingerprint,
            loaded: data.fingerprint(),
        });
    }
    let prices: std::collections::BTreeMap<String, u32> = data
        .catalog
        .weapons
        .iter()
        .map(|w| (w.id.clone(), w.price))
        .collect();
    let def = data
        .maps
        .get(&header.map)
        .ok_or_else(|| AnalyzeError::Sim(format!("unknown map {}", header.map)))?
        .clone();
    let level = Arc::new(
        Level::build(def, &data.materials, &data.movement)
            .map_err(|e| AnalyzeError::Sim(e.to_string()))?,
    );
    let mut sim = Sim::new(
        data,
        level,
        header.rules.clone(),
        header.sim.clone(),
        header.seed,
    )
    .map_err(AnalyzeError::Sim)?;
    let mut col = Collector::new(&sim, opts.sample_every);
    let mut cmds: Vec<Option<UserCmd>> = (0..MAX_PLAYERS).map(|_| None).collect();
    let mut humans = 0usize;
    let step = |sim: &mut Sim, cmds: &mut Vec<Option<UserCmd>>, col: &mut Collector| {
        sim.step(cmds);
        let (events, shots): (Vec<GameEvent>, _) = sim.drain();
        col.on_tick(sim, &events, &shots);
    };
    // Native state hashes recorded by the server, checked after the frame's
    // inputs are applied (as `record::play` does).
    let mut state_checks = 0u32;
    let mut state_mismatch: Option<u32> = None;
    for (frame, recorded) in rd.frames.into_iter().zip(rd.states) {
        let frame: ReplayFrame = frame;
        while sim.tick < frame.tick {
            step(&mut sim, &mut cmds, &mut col);
        }
        if frame.inputs.is_empty() && frame.cmds.is_empty() && recorded.is_none() {
            continue;
        }
        for i in &frame.inputs {
            if let ps_sim_net::record::SimInput::Join { bot: false, .. } = i {
                humans += 1;
            }
            apply(&mut sim, i).map_err(AnalyzeError::Sim)?;
        }
        if let Some(h) = recorded {
            state_checks += 1;
            if state_mismatch.is_none() && ps_sim_net::record::deep_state_hash(&sim) != h {
                state_mismatch = Some(frame.tick);
            }
        }
        for (slot, c) in frame.cmds {
            if let Some(x) = cmds.get_mut(slot as usize) {
                *x = Some(c);
            }
        }
        step(&mut sim, &mut cmds, &mut col);
    }
    let truncated = is_truncated(replay, rd.status);
    let final_hash = state_hash(&sim);
    let log = col.finish(&sim);
    let score = sim.rules.scores;
    let finished = sim.rules.phase == ps_rules::Phase::GameOver;
    let winner_squad = if !finished || score[0] == score[1] {
        None
    } else if score[0] > score[1] {
        Some(0)
    } else {
        Some(1)
    };
    let meta = MatchMeta {
        match_id: match_id(replay),
        analysis_version: ANALYSIS_VERSION,
        game_version: header.game_version.clone(),
        map: header.map.clone(),
        profile: header.profile.clone(),
        mode: mode_name(sim.mode()).into(),
        tick_rate: sim.rate.0,
        seed: header.seed,
        data_fingerprint: format!("{:016x}", header.data_fingerprint),
        started_unix: header.started_unix,
        ticks: sim.tick,
        duration_s: sim.tick as f64 / sim.rate.0 as f64,
        bots_only: humans == 0,
        truncated,
        score,
        winner_squad,
        finished,
        source: None,
    };
    let chunks = chunks(&log);
    let clamped = chunks.iter().map(|c| c.clamped).sum();
    let mut validation = validate(&log, &meta, clamped);
    validation.push_native_state(state_checks, state_mismatch);
    let stats = player_stats(&log);
    let coach = coaching(&log, &stats);
    let details = detail(&log, &stats, &prices);
    let roles = squad_roles(&log.players, &stats);
    let weapon_prices: Vec<f64> = log
        .weapons
        .iter()
        .map(|w| prices.get(w).copied().unwrap_or(0) as f64)
        .collect();
    let timers = Timers {
        round_s: header.rules.round_time as f64,
        bomb_s: header.rules.bomb.timer as f64,
    };
    let adv = advanced(&log, timers, opts.models.as_deref(), &|w: u8| {
        weapon_prices.get(w as usize).copied().unwrap_or(0.0)
    });
    let no_population = BTreeMap::new();
    let players = log
        .players
        .iter()
        .cloned()
        .zip(stats)
        .zip(coach)
        .zip(details)
        .zip(roles)
        .map(|((((info, stats), coach), detail), role)| {
            let rating = rating(&stats);
            let won = winner_squad.map(|w| w == info.squad);
            let (metrics, samples) = components(&Ctx {
                pid: info.pid,
                stats: &stats,
                detail: &detail,
                rating: rating.as_ref().map(|r| r.value),
                won,
                adv: adv.players.get(info.pid as usize),
            });
            let counts = DnaCounts::from_stats(&stats);
            let player_dna = dna(&counts, &no_population);
            let drills = session(coach.as_ref(), Some(&player_dna));
            PlayerEntry {
                rating,
                role,
                dna: Some(player_dna),
                dna_counts: Some(counts),
                drills: Some(drills),
                identity: None,
                rating_v2: adv
                    .players
                    .get(info.pid as usize)
                    .and_then(|p| p.rating_v2.clone()),
                coach,
                detail,
                info,
                stats,
                metrics,
                samples,
            }
        })
        .collect();
    let mut players: Vec<PlayerEntry> = players;
    // Sub-scores: each player against the lobby of this match (scores.rs).
    let scored = crate::scores::subscores(
        &players
            .iter()
            .map(|p| (&p.metrics, &p.samples, p.stats.rounds as f64))
            .collect::<Vec<_>>(),
    );
    for (p, sc) in players.iter_mut().zip(scored) {
        let rounds = p.stats.rounds as f64;
        for (id, s) in sc {
            p.metrics
                .insert(id.to_string(), crate::scores::comp(&s, rounds));
        }
    }
    let replay_refs = chunks
        .iter()
        .map(|c| ReplayChunkRef {
            round: c.round,
            first_tick: c.first_tick,
            last_tick: c.last_tick,
            file: format!("r{:02}.pswr", c.round),
            bytes: c.bytes.len(),
        })
        .collect();
    let mut document = MatchDocument {
        meta,
        players,
        rounds: log.rounds.clone(),
        kills: log.kills.clone(),
        bomb: log.bomb.clone(),
        grenades: log.grenades.clone(),
        flashes: log.flashes.clone(),
        buys: log.buys.clone(),
        highlights: highlights(&log),
        weapons: log.weapons.clone(),
        validation,
        replay: replay_refs,
        track_every: log.track.every,
        final_state_hash: format!("{final_hash:016x}"),
        quality: None,
        lineage: None,
        advanced: Some(AdvancedMatch {
            players: Vec::new(),
            ..adv
        }),
    };
    document.quality = Some(quality(&document));
    document.lineage = Some(lineage(&document));
    Ok(Analysis {
        timers,
        shots: log.shots.clone(),
        damages: log.damages.clone(),
        sightings: log.sightings.clone(),
        document,
        log,
        chunks,
    })
}

/// Roles of every player, inferred inside their squad.
fn squad_roles(players: &[PlayerInfo], stats: &[PlayerStats]) -> Vec<Option<Roles>> {
    let mut out: Vec<Option<Roles>> = vec![None; players.len()];
    let mut squads: Vec<u8> = players.iter().map(|p| p.squad).collect();
    squads.sort_unstable();
    squads.dedup();
    for squad in squads {
        let members: Vec<usize> = (0..players.len())
            .filter(|&i| players[i].squad == squad)
            .collect();
        let counts: Vec<RoleCounts> = members
            .iter()
            .map(|&i| RoleCounts::from_stats(&stats[i]))
            .collect();
        for (&i, r) in members.iter().zip(infer(&counts)) {
            out[i] = Some(r);
        }
    }
    out
}

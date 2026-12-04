//! Data Quality Engine and lineage: what a match's analysis may be used for,
//! and exactly which inputs and versions produced it.
//!
//! Version `0.1`. Rules only, from the match document: the consistency checks
//! of [`crate::validate`], the replay's state (cut, unfinished, bots only) and
//! its length. The lineage records the replay hash, the game version, the
//! data fingerprint, the final state hash and the version of every analysis
//! module, so that a stored analysis can be found stale and recomputed when
//! one of them changes. Rules: `docs/statistics.md`, « Qualité des données ».

use crate::analyze::MatchDocument;
use crate::model::{MatchMeta, PlayerInfo};
use crate::validate::Validation;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const VERSION: &str = "0.1";

/// A match shorter than this (live rounds) never enters a population.
pub const MIN_LIVE_ROUNDS: usize = crate::rating::MIN_ROUNDS as usize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lineage {
    /// SHA-256 of the replay (first 32 hex digits).
    pub match_id: String,
    pub game_version: String,
    pub data_fingerprint: String,
    /// State hash at the end of the re-simulation (`ps_sim_net::record::state_hash`).
    pub final_state_hash: String,
    pub analysis_version: u32,
    /// Version of every analysis module, by name.
    pub modules: BTreeMap<String, String>,
}

/// The versions of the modules that derive data from a match.
pub fn module_versions() -> BTreeMap<String, String> {
    [
        ("coach", crate::coach::VERSION),
        ("dna", crate::dna::VERSION),
        ("drills", crate::drills::VERSION),
        ("experiment", crate::experiment::VERSION),
        ("quality", VERSION),
        ("role", crate::role::VERSION),
        ("skills", crate::skills::VERSION),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

pub fn lineage(doc: &MatchDocument) -> Lineage {
    Lineage {
        match_id: doc.meta.match_id.clone(),
        game_version: doc.meta.game_version.clone(),
        data_fingerprint: doc.meta.data_fingerprint.clone(),
        final_state_hash: doc.final_state_hash.clone(),
        analysis_version: doc.meta.analysis_version,
        modules: module_versions(),
    }
}

/// Why a stored analysis must be recomputed against `current` (empty: up to
/// date). Same replay required: another `match_id` is a different match.
pub fn stale(stored: &Lineage, current: &Lineage) -> Result<Vec<String>, String> {
    if stored.match_id != current.match_id {
        return Err("lignées de deux matchs différents".into());
    }
    let mut why = Vec::new();
    if stored.analysis_version != current.analysis_version {
        why.push(format!(
            "analysis_version {} → {}",
            stored.analysis_version, current.analysis_version
        ));
    }
    if stored.data_fingerprint != current.data_fingerprint {
        why.push("données de jeu différentes".into());
    }
    if stored.final_state_hash != current.final_state_hash {
        why.push("re-simulation différente (état final)".into());
    }
    for (k, v) in &current.modules {
        match stored.modules.get(k) {
            Some(s) if s == v => {}
            Some(s) => why.push(format!("{k} {s} → {v}")),
            None => why.push(format!("{k} absent → {v}")),
        }
    }
    Ok(why)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Shown, changes no use.
    Info,
    /// Kept out of populations and rankings; the match's own statistics stand.
    Exclude,
    /// The statistics themselves are unreliable.
    Blocking,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub code: String,
    pub severity: Severity,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quality {
    pub version: String,
    pub issues: Vec<Issue>,
    /// The match's own statistics can be shown.
    pub stats: bool,
    /// The match may enter populations (percentiles, DNA) and rankings.
    pub population: bool,
    /// Players whose numbers may enter a population: humans only, and only
    /// when `population` holds.
    pub population_pids: Vec<u32>,
}

pub fn quality(doc: &MatchDocument) -> Quality {
    let live = doc.rounds.iter().filter(|r| r.live_tick.is_some()).count();
    let players: Vec<PlayerInfo> = doc.players.iter().map(|p| p.info.clone()).collect();
    assess(&doc.meta, &doc.validation, live, &players)
}

/// [`quality`] from its inputs: the match metadata, the consistency checks,
/// the number of rounds that went live and the players.
pub fn assess(
    m: &MatchMeta,
    validation: &Validation,
    live: usize,
    players: &[PlayerInfo],
) -> Quality {
    let mut issues = Vec::new();
    let mut issue = |code: &str, severity, detail: String| {
        issues.push(Issue {
            code: code.into(),
            severity,
            detail,
        })
    };
    let failed: Vec<&str> = validation
        .checks
        .iter()
        .filter(|c| !c.ok)
        .map(|c| c.name.as_str())
        .collect();
    if !failed.is_empty() {
        issue("validation_failed", Severity::Blocking, failed.join(", "));
    }
    if m.truncated {
        issue("truncated", Severity::Exclude, "replay coupé".into());
    }
    if m.bots_only {
        issue("bots_only", Severity::Exclude, "aucun humain".into());
    }
    if !m.finished {
        issue("unfinished", Severity::Exclude, "match non terminé".into());
    }
    if live < MIN_LIVE_ROUNDS {
        issue(
            "short_match",
            Severity::Exclude,
            format!("{live} manches jouées (minimum {MIN_LIVE_ROUNDS})"),
        );
    }
    let bots = players.iter().filter(|p| p.bot).count();
    if bots > 0 && !m.bots_only {
        issue(
            "bots_present",
            Severity::Info,
            format!("{bots} bots : exclus des populations"),
        );
    }
    let worst = issues.iter().map(|i| i.severity).max();
    let stats = worst != Some(Severity::Blocking);
    let population = worst.is_none_or(|w| w == Severity::Info);
    let population_pids = if population {
        players
            .iter()
            .filter(|p| !p.bot)
            .map(|p| p.pid as u32)
            .collect()
    } else {
        Vec::new()
    };
    Quality {
        version: VERSION.into(),
        issues,
        stats,
        population,
        population_pids,
    }
}

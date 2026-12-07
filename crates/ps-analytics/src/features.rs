//! Feature store: the model features of a match, computed once when the
//! match is ingested and stored next to `match.json` (`features.json`).
//! Training (`models fit --features DIR`) and drift checks read them
//! instead of re-simulating every replay: the shared features are computed
//! once per match, and a new match never recomputes the history.
//!
//! A file is only reused when its format, analysis version and feature
//! names match the current code; otherwise the match must be reprocessed
//! (`ingest reprocess`), never silently mixed.

use crate::analyze::Analysis;
use crate::model::ANALYSIS_VERSION;
use crate::models::MatchRows;
use ps_sim::GameData;
use serde::{Deserialize, Serialize};

pub const FEATURES_FORMAT: u32 = 1;
pub const FILE_NAME: &str = "features.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeatureFile {
    pub format: u32,
    pub analysis_version: u32,
    pub match_id: String,
    pub map: String,
    /// Test pool (bots, test servers): kept, flagged, never official.
    pub test: bool,
    pub win_features: Vec<String>,
    pub duel_features: Vec<String>,
    pub win: MatchRows,
    pub duel: MatchRows,
}

impl FeatureFile {
    /// The file was written by this code (format, version and features).
    pub fn current(&self) -> bool {
        self.format == FEATURES_FORMAT
            && self.analysis_version == ANALYSIS_VERSION
            && self.win_features == crate::state::WIN_FEATURES
            && self.duel_features == crate::duel::DUEL_FEATURES
    }
}

/// Features of an analysed match.
pub fn of(a: &Analysis, data: &GameData, test: bool) -> FeatureFile {
    let meta = &a.document.meta;
    let id = meta.match_id.clone();
    let time = meta.started_unix;
    let prices: Vec<f64> = a
        .log
        .weapons
        .iter()
        .map(|w| {
            data.catalog
                .weapons
                .iter()
                .find(|x| &x.id == w)
                .map(|x| x.price as f64)
                .unwrap_or(0.0)
        })
        .collect();
    let p = |w: u8| prices.get(w as usize).copied().unwrap_or(0.0);
    let duels = crate::duel::duels(&a.log, &p);
    let mk = |rows| MatchRows {
        match_id: id.clone(),
        started_unix: time,
        // Recordings made by `record-bots` (also with `--as-humans`) are
        // development data: never human, whatever their join messages say.
        human: !meta.bots_only && !meta.game_version.starts_with("bots/"),
        data_fingerprint: meta.data_fingerprint.clone(),
        map: meta.map.clone(),
        rows,
    };
    FeatureFile {
        format: FEATURES_FORMAT,
        analysis_version: ANALYSIS_VERSION,
        match_id: id.clone(),
        map: meta.map.clone(),
        test,
        win_features: crate::state::WIN_FEATURES
            .iter()
            .map(|s| s.to_string())
            .collect(),
        duel_features: crate::duel::DUEL_FEATURES
            .iter()
            .map(|s| s.to_string())
            .collect(),
        win: mk(crate::winprob::win_rows(&a.log, a.timers, &id, time, false)),
        duel: mk(crate::duel::duel_rows(&duels, &id, time)),
    }
}

/// Every current feature file under `dir/*/features.json`; stale ones are
/// counted apart (they need a reprocess).
pub fn load_dir(dir: &std::path::Path) -> Result<(Vec<FeatureFile>, usize), String> {
    let mut out = Vec::new();
    let mut stale = 0;
    let rd = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths: Vec<_> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path().join(FILE_NAME))
        .filter(|p| p.is_file())
        .collect();
    paths.sort();
    for p in paths {
        let f: FeatureFile = match std::fs::read(&p)
            .map_err(|e| e.to_string())
            .and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string()))
        {
            Ok(f) => f,
            Err(_) => {
                stale += 1;
                continue;
            }
        };
        if f.current() {
            out.push(f);
        } else {
            stale += 1;
        }
    }
    Ok((out, stale))
}

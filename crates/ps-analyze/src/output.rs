//! Writing an analysed match to its directory (`<out>/<match_id>/`), shared by
//! `analyze --out` and the ingestion.

use ps_analytics::Analysis;
use ps_sim::GameData;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    // Write then rename: a reader never sees a half-written file.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn catalog_json() -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(&ps_analytics::registry::catalog()).map_err(|e| e.to_string())
}

/// Writes every file of the match, `match.json` last (its presence means the
/// directory is complete). Returns the directory.
pub fn write_match(
    out: &Path,
    data: Arc<GameData>,
    replay: &[u8],
    a: &Analysis,
    quiet: bool,
) -> Result<PathBuf, String> {
    let doc = &a.document;
    let dir = out.join(&doc.meta.match_id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (c, r) in a.chunks.iter().zip(&doc.replay) {
        write(&dir.join(&r.file), &c.bytes)?;
    }
    let shots = serde_json::to_vec(&a.shots).map_err(|e| e.to_string())?;
    write(&dir.join("shots.json"), &shots)?;
    let damages = serde_json::to_vec(&a.damages).map_err(|e| e.to_string())?;
    write(&dir.join("damage.json"), &damages)?;
    let sightings = serde_json::to_vec(&a.sightings).map_err(|e| e.to_string())?;
    write(&dir.join("sightings.json"), &sightings)?;
    // Counterfactual retries of the human deaths (`whatif`): a second,
    // shorter pass on the replay. Bots-only matches have none.
    let data_ref = data.clone();
    let w = ps_analytics::whatif::retries(data, replay, &a.log.players, &doc.kills)?;
    if !quiet {
        eprintln!(
            "  whatif: {} retries ({} bot deaths skipped, {} past the limit)",
            w.retries.len(),
            w.skipped_bots,
            w.skipped_limit
        );
    }
    let whatif = serde_json::to_vec(&w).map_err(|e| e.to_string())?;
    write(&dir.join("whatif.json"), &whatif)?;
    // Roles and training scenarios (phase 3), and the replay itself for the
    // exact player of the website (ps-sim-wasm re-simulates it).
    let digest = ps_replay::ReplayFile::parse(replay)
        .ok()
        .and_then(|f| f.digest)
        .map(hex::encode);
    let intel = ps_analytics::intelligence::of(&data_ref, a, digest.as_deref());
    let intel_json = serde_json::to_vec(&intel).map_err(|e| e.to_string())?;
    write(&dir.join("intelligence.json"), &intel_json)?;
    write(&dir.join("replay.psrp"), replay)?;
    // The registry that defines the metrics of this output, beside the
    // match directories: the website reads it with the matches.
    write(&out.join("catalog.json"), &catalog_json()?)?;
    let json = serde_json::to_vec(doc).map_err(|e| e.to_string())?;
    write(&dir.join("match.json"), &json)?;
    if !quiet {
        let total: usize = doc.replay.iter().map(|r| r.bytes).sum();
        eprintln!(
            "  wrote {} (match.json {} KB, shots {} KB, track {} KB in {} chunks; replay {} KB)",
            dir.display(),
            json.len() / 1024,
            shots.len() / 1024,
            total / 1024,
            doc.replay.len(),
            replay.len() / 1024
        );
    }
    Ok(dir)
}

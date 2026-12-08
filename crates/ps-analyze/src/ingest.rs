//! `ps-analyze ingest`: the automatic pipeline from the game servers' replay
//! folders to the website's match folder.
//!
//! ```text
//! ps-analyze ingest --config ingest.toml [run] [--watch SECONDS] [--max N]
//! ps-analyze ingest --config ingest.toml status
//! ps-analyze ingest --config ingest.toml reprocess [--all]
//! ```
//!
//! One `run`:
//! 1. **collect**: every `*.psrp` of the sources that is ready (its
//!    `.identity.json` says it was closed, or, for servers without identity
//!    documents, it has not changed for `min_age_s`), not empty and under
//!    `max_bytes`, is hashed (SHA-256) and copied with its identity document
//!    into the content-addressed `store`; the job queue (`state`, JSON) gets
//!    one job per distinct file, so a file is never processed twice;
//! 2. **validate**: magic, format version, header, data fingerprint; the
//!    game data whose fingerprint matches is picked among `data_dirs` (one
//!    folder per published content/server version); a replay without
//!    matching data waits as `unsupported` and is retried when data is added;
//! 3. **analyse** (the library, in process: no shell), resolve the verified
//!    identities, set `meta.source` (official only for a listed server, not
//!    a test source, with humans), and write `<matches>/<match_id>/` with
//!    `match.json` last. The website's `matches:sync` (every minute) then
//!    updates profiles and the personal hub.
//!
//! `reprocess` queues again every analysed job whose analysis version is
//! older than this binary's (or all of them): the history is rebuilt from
//! the store, never from the servers' folders.
//!
//! The pipeline runs outside the game server process (systemd timer, see
//! `deploy/`): nothing is added to the 128 Hz loop. Only one instance must
//! run at a time (the unit wraps it in `flock`).

use crate::output;
use ps_analytics::identity::{IdentityDoc, MatchSource, Trust, resolve};
use ps_analytics::model::ANALYSIS_VERSION;
use ps_analytics::{Options, analyze};
use ps_sim::GameData;
use ps_sim_net::record::ReplayHeader;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const PIPELINE: &str = concat!("ps-ingest/", env!("CARGO_PKG_VERSION"));
/// Attempts before a failing job stays `failed` (until `reprocess --all`).
pub const MAX_ATTEMPTS: u32 = 3;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub path: PathBuf,
    /// Controlled or simulated matches: never official.
    #[serde(default)]
    pub test: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub sources: Vec<Source>,
    pub store: PathBuf,
    pub matches: PathBuf,
    pub state: PathBuf,
    pub data_dirs: Vec<PathBuf>,
    /// Server ids (`[core].server_id` of their `server.toml`) whose matches
    /// may be official.
    #[serde(default)]
    pub official_servers: Vec<String>,
    /// Public Ed25519 keys (hex) of the servers' `replay_signing_key`, by
    /// server id. A server listed here has official matches only when the
    /// signature of the replay verifies.
    #[serde(default)]
    pub replay_keys: std::collections::BTreeMap<String, String>,
    #[serde(default = "default_min_age")]
    pub min_age_s: u64,
    #[serde(default = "default_max_bytes")]
    pub max_bytes: u64,
    /// Track sampling interval of the analysis (ticks).
    #[serde(default = "default_every")]
    pub sample_every: u32,
    /// Registered models (`ps-analyze models fit` output). Optional: without
    /// it the model-based metrics are unavailable.
    #[serde(default)]
    pub models: Option<PathBuf>,
}

fn default_min_age() -> u64 {
    120
}
fn default_max_bytes() -> u64 {
    512 << 20
}
fn default_every() -> u32 {
    4
}

/// Models of the configuration, read once per process.
fn load_models(cfg: &Config) -> Option<std::sync::Arc<ps_analytics::models::ModelSet>> {
    static CACHE: std::sync::OnceLock<Option<std::sync::Arc<ps_analytics::models::ModelSet>>> =
        std::sync::OnceLock::new();
    CACHE
        .get_or_init(|| {
            let p = cfg.models.as_ref()?;
            let text = std::fs::read_to_string(p).ok()?;
            serde_json::from_str(&text).ok().map(std::sync::Arc::new)
        })
        .clone()
}

impl Config {
    pub fn load(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Queued,
    Done,
    /// The analysis failed; retried up to [`MAX_ATTEMPTS`] times.
    Failed,
    /// Not a valid replay: never retried.
    Rejected,
    /// No game data with the replay's fingerprint: retried at every run.
    Unsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub sha256: String,
    /// Where the file was found first.
    pub source: PathBuf,
    pub test: bool,
    pub status: Status,
    pub attempts: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis_version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_fingerprint: Option<String>,
    #[serde(default)]
    pub seconds: f64,
    pub updated_unix: u64,
}

/// A file already seen (path → size, mtime, hash): no hashing at every run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Seen {
    pub size: u64,
    pub mtime: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    pub version: u32,
    pub jobs: BTreeMap<String, Job>,
    pub seen: BTreeMap<PathBuf, Seen>,
}

impl State {
    pub fn load(path: &Path) -> Result<State, String> {
        match std::fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State {
                version: 1,
                ..Default::default()
            }),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        output::write(path, &json)
    }

    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        let mut c = BTreeMap::new();
        for j in self.jobs.values() {
            let k = match j.status {
                Status::Queued => "queued",
                Status::Done => "done",
                Status::Failed => "failed",
                Status::Rejected => "rejected",
                Status::Unsupported => "unsupported",
            };
            *c.entry(k).or_insert(0) += 1;
        }
        c
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn identity_path(replay: &Path) -> PathBuf {
    let mut s = replay.as_os_str().to_owned();
    s.push(".identity.json");
    PathBuf::from(s)
}

fn stored_path(store: &Path, sha: &str) -> PathBuf {
    store.join(&sha[..2]).join(format!("{sha}.psrp"))
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn read_identity(path: &Path) -> Option<IdentityDoc> {
    let b = std::fs::read(path).ok()?;
    serde_json::from_slice(&b).ok()
}

/// Is this replay complete? Closed identity document, or (servers that do not
/// write one) unchanged for `min_age_s`.
fn ready(replay: &Path, mtime: u64, now: u64, min_age: u64) -> bool {
    match read_identity(&identity_path(replay)) {
        Some(doc) => doc.closed_unix.is_some(),
        None => now.saturating_sub(mtime) >= min_age,
    }
}

/// Step 1: new complete files become jobs (copied into the store).
pub fn collect(cfg: &Config, state: &mut State, now: u64) -> Result<usize, String> {
    let mut added = 0;
    for src in &cfg.sources {
        let Ok(entries) = std::fs::read_dir(&src.path) else {
            eprintln!("ingest: source illisible {}", src.path.display());
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "psrp"))
            .collect();
        files.sort();
        for path in files {
            let Ok(md) = std::fs::metadata(&path) else {
                continue;
            };
            let size = md.len();
            let mtime = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if size == 0 || size > cfg.max_bytes || !ready(&path, mtime, now, cfg.min_age_s) {
                continue;
            }
            if let Some(s) = state.seen.get(&path)
                && s.size == size
                && s.mtime == mtime
            {
                continue;
            }
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let sha = sha256_hex(&bytes);
            state.seen.insert(
                path.clone(),
                Seen {
                    size,
                    mtime,
                    sha256: sha.clone(),
                },
            );
            if state.jobs.contains_key(&sha) {
                continue;
            }
            let dest = stored_path(&cfg.store, &sha);
            if let Some(d) = dest.parent() {
                std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
            }
            output::write(&dest, &bytes)?;
            if let Ok(id) = std::fs::read(identity_path(&path)) {
                output::write(&identity_path(&dest), &id)?;
            }
            state.jobs.insert(
                sha.clone(),
                Job {
                    sha256: sha,
                    source: path,
                    test: src.test,
                    status: Status::Queued,
                    attempts: 0,
                    error: None,
                    match_id: None,
                    analysis_version: None,
                    data_fingerprint: None,
                    seconds: 0.0,
                    updated_unix: now,
                },
            );
            added += 1;
        }
    }
    Ok(added)
}

/// Game data by fingerprint, loaded once per run.
pub struct DataSets {
    sets: Vec<(u64, PathBuf, Arc<GameData>)>,
}

impl DataSets {
    pub fn load(dirs: &[PathBuf]) -> DataSets {
        let mut sets = Vec::new();
        for d in dirs {
            match GameData::load(d) {
                Ok(g) => sets.push((g.fingerprint(), d.clone(), Arc::new(g))),
                Err(e) => eprintln!("ingest: données ignorées {}: {e}", d.display()),
            }
        }
        DataSets { sets }
    }

    /// Weapon prices of the newest data set (meta statistics).
    pub fn prices(&self) -> BTreeMap<String, u32> {
        self.sets
            .last()
            .map(|(_, _, g)| {
                g.catalog
                    .weapons
                    .iter()
                    .map(|w| (w.id.clone(), w.price))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn get(&self, fingerprint: u64) -> Option<Arc<GameData>> {
        self.sets
            .iter()
            .find(|(f, _, _)| *f == fingerprint)
            .map(|(_, _, g)| g.clone())
    }

    pub fn fingerprints(&self) -> Vec<String> {
        self.sets
            .iter()
            .map(|(f, _, _)| format!("{f:016x}"))
            .collect()
    }
}

/// Step 2: a structural check before any analysis. `Err` = not a replay,
/// or a practice replay (Replay & Retry, branch, scenario): those carry an
/// origin and never enter the match pool.
pub fn validate(bytes: &[u8]) -> Result<ReplayHeader, String> {
    let f = ps_replay::ReplayFile::parse(bytes).map_err(|e| format!("replay invalide : {e}"))?;
    let (header, origin) = ps_sim_net::record::decode_header(f.header)?;
    if let Some(o) = origin {
        return Err(format!(
            "replay d'entraînement ({:?}, tick {} d'un autre replay) : jamais ingéré comme match",
            o.kind, o.parent_tick
        ));
    }
    Ok(header)
}

/// Signature state of a replay for `server_id` (see `MatchSource::signature`).
pub fn signature_state(cfg: &Config, server_id: Option<&str>, bytes: &[u8]) -> &'static str {
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let Some(key_hex) = server_id.and_then(|s| cfg.replay_keys.get(s)) else {
        return "no_key";
    };
    let Ok(f) = ps_replay::ReplayFile::parse(bytes) else {
        return "invalid";
    };
    let (Some(digest), Some(sig)) = (f.digest, f.signature.as_ref()) else {
        return "absent";
    };
    let key = hex::decode(key_hex.trim())
        .ok()
        .and_then(|b| <[u8; 32]>::try_from(b).ok())
        .and_then(|b| VerifyingKey::from_bytes(&b).ok());
    match (key, Signature::from_slice(sig)) {
        (Some(k), Ok(s)) if k.verify(&digest, &s).is_ok() => "verified",
        _ => "invalid",
    }
}

pub enum Outcome {
    Done { match_id: String, dir: PathBuf },
    Rejected(String),
    Unsupported(String),
    Failed(String),
}

/// Steps 2 and 3 for one stored replay.
pub fn process(
    cfg: &Config,
    data: &DataSets,
    sha: &str,
    test: bool,
    now: u64,
) -> (Outcome, Option<String>) {
    let path = stored_path(&cfg.store, sha);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => return (Outcome::Failed(format!("{}: {e}", path.display())), None),
    };
    let header = match validate(&bytes) {
        Ok(h) => h,
        Err(e) => return (Outcome::Rejected(e), None),
    };
    let fp = format!("{:016x}", header.data_fingerprint);
    let Some(game) = data.get(header.data_fingerprint) else {
        return (
            Outcome::Unsupported(format!(
                "aucune donnée de jeu d'empreinte {fp} (serveur {}, disponibles : {})",
                header.game_version,
                data.fingerprints().join(", ")
            )),
            Some(fp),
        );
    };
    let mut a = match analyze(
        game.clone(),
        &bytes,
        Options {
            sample_every: cfg.sample_every,
            models: load_models(cfg),
        },
    ) {
        Ok(a) => a,
        Err(e) => return (Outcome::Failed(e.to_string()), Some(fp)),
    };
    let id_doc = read_identity(&identity_path(&path));
    let ids = resolve(&a.log.players, id_doc.as_ref());
    let verified = ids.iter().filter(|i| i.trust == Trust::Verified).count() as u32;
    for (p, id) in a.document.players.iter_mut().zip(ids) {
        p.identity = Some(id);
    }
    let server_id = id_doc.as_ref().and_then(|d| d.server_id.clone());
    let signature = signature_state(cfg, server_id.as_deref(), &bytes);
    let official = !test
        && !a.document.meta.bots_only
        && matches!(signature, "verified" | "no_key")
        && server_id
            .as_ref()
            .is_some_and(|s| cfg.official_servers.iter().any(|o| o == s));
    a.document.meta.source = Some(MatchSource {
        server_id,
        server_version: id_doc.as_ref().map(|d| d.server_version.clone()),
        official,
        test,
        identity_document: id_doc.is_some(),
        verified_players: verified,
        replay_sha256: sha.to_string(),
        ingested_unix: now,
        pipeline: PIPELINE.into(),
        signature: signature.into(),
    });
    let features = ps_analytics::features::of(&a, &game, test || a.document.meta.bots_only);
    match output::write_match(&cfg.matches, game, &bytes, &a, true) {
        Ok(dir) => {
            // Feature store: written after match.json, in the same folder.
            let fpath = dir.join(ps_analytics::features::FILE_NAME);
            if let Err(e) = serde_json::to_vec(&features)
                .map_err(|e| e.to_string())
                .and_then(|b| output::write(&fpath, &b))
            {
                return (Outcome::Failed(e), Some(fp));
            }
            (
                Outcome::Done {
                    match_id: a.document.meta.match_id.clone(),
                    dir,
                },
                Some(fp),
            )
        }
        Err(e) => (Outcome::Failed(e), Some(fp)),
    }
}

/// One full run: collect, then process the queue (at most `max` jobs).
pub fn run(cfg: &Config, max: usize) -> Result<BTreeMap<&'static str, usize>, String> {
    let now = now_unix();
    let mut state = State::load(&cfg.state)?;
    let added = collect(cfg, &mut state, now)?;
    state.save(&cfg.state)?;
    let todo: Vec<(String, bool)> = state
        .jobs
        .values()
        .filter(|j| {
            j.status == Status::Queued
                || j.status == Status::Unsupported
                || (j.status == Status::Failed && j.attempts < MAX_ATTEMPTS)
        })
        .map(|j| (j.sha256.clone(), j.test))
        .take(max)
        .collect();
    let data = if todo.is_empty() {
        DataSets { sets: Vec::new() }
    } else {
        DataSets::load(&cfg.data_dirs)
    };
    let processed = todo.len();
    for (sha, test) in todo {
        let t = Instant::now();
        let (outcome, fp) = process(cfg, &data, &sha, test, now);
        let job = state.jobs.get_mut(&sha).expect("queued job");
        job.attempts += 1;
        job.seconds = t.elapsed().as_secs_f64();
        job.updated_unix = now_unix();
        job.data_fingerprint = fp.or(job.data_fingerprint.take());
        match outcome {
            Outcome::Done { match_id, dir } => {
                eprintln!(
                    "ingest: {sha:.12} → {} ({:.1} s)",
                    dir.display(),
                    job.seconds
                );
                job.status = Status::Done;
                job.error = None;
                job.match_id = Some(match_id);
                job.analysis_version = Some(ANALYSIS_VERSION);
            }
            Outcome::Rejected(e) => {
                eprintln!("ingest: {sha:.12} refusé : {e}");
                job.status = Status::Rejected;
                job.error = Some(e);
            }
            Outcome::Unsupported(e) => {
                job.status = Status::Unsupported;
                job.error = Some(e);
                // Not an attempt: it waits for data.
                job.attempts -= 1;
            }
            Outcome::Failed(e) => {
                eprintln!("ingest: {sha:.12} échec : {e}");
                job.status = Status::Failed;
                job.error = Some(e);
            }
        }
        // Saved after every job: a crash loses at most the job in progress.
        state.save(&cfg.state)?;
    }
    if processed > 0 {
        let prices = data.prices();
        match write_meta(&cfg.matches, &prices, now_unix()) {
            Ok(n) => eprintln!("ingest: meta.json ({n} documents)"),
            Err(e) => eprintln!("ingest: meta.json non écrit : {e}"),
        }
    }
    let mut c = state.counts();
    c.insert("added", added);
    Ok(c)
}

/// Rebuilds `<matches>/meta.json` from every `match.json` (written to a
/// temporary file, then renamed). Returns the number of documents read.
pub fn write_meta(
    matches: &Path,
    prices: &BTreeMap<String, u32>,
    now: u64,
) -> Result<usize, String> {
    let mut docs = Vec::new();
    let rd = std::fs::read_dir(matches).map_err(|e| format!("{}: {e}", matches.display()))?;
    for e in rd.flatten() {
        let f = e.path().join("match.json");
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        match serde_json::from_str::<ps_analytics::MatchDocument>(&text) {
            Ok(d) => docs.push(d),
            Err(err) => eprintln!("meta: ignoré {} ({err})", f.display()),
        }
    }
    let m = ps_analytics::meta::meta(&docs, prices, now);
    let tmp = matches.join("meta.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&m).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, matches.join("meta.json")).map_err(|e| e.to_string())?;
    Ok(docs.len())
}

/// Queues again the analysed jobs older than this analysis version (or all).
pub fn reprocess(cfg: &Config, all: bool) -> Result<usize, String> {
    let mut state = State::load(&cfg.state)?;
    let mut n = 0;
    for j in state.jobs.values_mut() {
        let stale = j.analysis_version.is_none_or(|v| v < ANALYSIS_VERSION);
        let again = match j.status {
            Status::Done => all || stale,
            Status::Failed => all,
            _ => false,
        };
        if again {
            j.status = Status::Queued;
            j.attempts = 0;
            n += 1;
        }
    }
    state.save(&cfg.state)?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ps-ingest-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn cfg(root: &Path) -> Config {
        Config {
            sources: vec![Source {
                path: root.join("replays"),
                test: true,
            }],
            store: root.join("store"),
            matches: root.join("matches"),
            state: root.join("state.json"),
            data_dirs: vec![],
            official_servers: vec![],
            replay_keys: Default::default(),
            min_age_s: 120,
            max_bytes: 1 << 20,
            sample_every: 4,
            models: None,
        }
    }

    #[test]
    fn replay_signatures_are_checked_against_the_server_key() {
        use ed25519_dalek::{Signer, SigningKey};
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let replay = |sign: Option<&SigningKey>| {
            let mut w = ps_replay::ReplayWriter::new(Vec::new(), b"header").unwrap();
            w.frame(0, b"frame").unwrap();
            let digest = w.close().unwrap();
            let sig = sign.map(|k| k.sign(&digest).to_bytes().to_vec());
            w.finish(sig.as_deref()).unwrap();
            w.into_inner()
        };
        let root = tmp("signature");
        let mut c = cfg(&root);
        let signed = replay(Some(&key));
        // No key configured for the server: not checked.
        assert_eq!(signature_state(&c, Some("s1"), &signed), "no_key");
        c.replay_keys
            .insert("s1".into(), hex::encode(key.verifying_key().to_bytes()));
        assert_eq!(signature_state(&c, Some("s1"), &signed), "verified");
        assert_eq!(signature_state(&c, Some("s1"), &replay(None)), "absent");
        // Signed by another key, or altered after signing.
        let other = replay(Some(&SigningKey::from_bytes(&[9u8; 32])));
        assert_eq!(signature_state(&c, Some("s1"), &other), "invalid");
        let mut altered = signed.clone();
        let at = altered.len() / 3;
        altered[at] ^= 1;
        assert_ne!(signature_state(&c, Some("s1"), &altered), "verified");
    }

    #[test]
    fn collect_takes_complete_files_once() {
        let root = tmp("collect");
        let c = cfg(&root);
        std::fs::create_dir_all(&c.sources[0].path).unwrap();
        let dir = &c.sources[0].path;
        // Open replay (identity document not closed): not taken.
        std::fs::write(dir.join("a.psrp"), b"PSRPopen").unwrap();
        std::fs::write(
            dir.join("a.psrp.identity.json"),
            r#"{"format":1,"replay":"a.psrp","server_id":null,"server_version":"0.3.0","game_protocol":2,"data_fingerprint":"00","started_unix":0,"closed_unix":null,"end_tick":null,"events":[]}"#,
        )
        .unwrap();
        // Empty file: never taken.
        std::fs::write(dir.join("b.psrp"), b"").unwrap();
        // Recent file without identity document: waits for min_age.
        std::fs::write(dir.join("c.psrp"), b"PSRPrecent").unwrap();
        let now = now_unix();
        let mut st = State::default();
        assert_eq!(collect(&c, &mut st, now).unwrap(), 0);
        // Later: c is old enough; a is closed.
        std::fs::write(
            dir.join("a.psrp.identity.json"),
            r#"{"format":1,"replay":"a.psrp","server_id":null,"server_version":"0.3.0","game_protocol":2,"data_fingerprint":"00","started_unix":0,"closed_unix":5,"end_tick":9,"events":[]}"#,
        )
        .unwrap();
        assert_eq!(collect(&c, &mut st, now + 1000).unwrap(), 2);
        // Same content under another name: same job.
        std::fs::write(dir.join("d.psrp"), b"PSRPrecent").unwrap();
        assert_eq!(collect(&c, &mut st, now + 2000).unwrap(), 0);
        assert_eq!(st.jobs.len(), 2);
        // The identity document is stored with the replay.
        let sha_a = sha256_hex(b"PSRPopen");
        assert!(identity_path(&stored_path(&c.store, &sha_a)).is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn invalid_files_are_rejected_not_retried() {
        let root = tmp("reject");
        let c = cfg(&root);
        std::fs::create_dir_all(&c.sources[0].path).unwrap();
        std::fs::write(c.sources[0].path.join("x.psrp"), b"not a replay").unwrap();
        let mut st = State::default();
        collect(&c, &mut st, now_unix() + 1000).unwrap();
        st.save(&c.state).unwrap();
        let counts = run(&c, 10).unwrap();
        assert_eq!(counts.get("rejected"), Some(&1));
        let st = State::load(&c.state).unwrap();
        let j = st.jobs.values().next().unwrap();
        assert!(j.error.as_deref().unwrap().contains("replay invalide"));
        // A second run does not touch it again.
        run(&c, 10).unwrap();
        assert_eq!(
            State::load(&c.state)
                .unwrap()
                .jobs
                .values()
                .next()
                .unwrap()
                .attempts,
            1
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reprocess_requeues_stale_and_all() {
        let root = tmp("reprocess");
        let c = cfg(&root);
        let mut st = State::default();
        for (sha, v) in [("a", ANALYSIS_VERSION), ("b", ANALYSIS_VERSION - 1)] {
            st.jobs.insert(
                sha.into(),
                Job {
                    sha256: sha.into(),
                    source: "x".into(),
                    test: false,
                    status: Status::Done,
                    attempts: 1,
                    error: None,
                    match_id: None,
                    analysis_version: Some(v),
                    data_fingerprint: None,
                    seconds: 0.0,
                    updated_unix: 0,
                },
            );
        }
        st.save(&c.state).unwrap();
        assert_eq!(reprocess(&c, false).unwrap(), 1);
        assert_eq!(
            State::load(&c.state).unwrap().jobs["b"].status,
            Status::Queued
        );
        assert_eq!(reprocess(&c, true).unwrap(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}

//! `ps-analyze`: offline tool around `ps-analytics`.
//!
//! ```text
//! ps-analyze analyze  <replay.psrp> --out DIR [--data DIR] [--every N]
//! ps-analyze validate <replay.psrp> [--data DIR]
//! ps-analyze record-bots --map MAP --bots N --out FILE [--profile P] [--seed S] [--minutes M] [--data DIR] [--as-humans FILE] [--started-unix T]
//! ps-analyze catalog [--out FILE]
//! ps-analyze ingest --config FILE [run [--watch S] [--max N] | status | reprocess [--all]]
//! ```
//! `--data` defaults to `PS_CONTENT_DIR`, then to a `Project-s-content`
//! checkout next to the working directory (same lookup as the server).

mod ingest;
mod output;

use ps_analytics::{Options, analyze};
use ps_sim::{GameData, Level, Sim, SimConfig};
use ps_sim_core::cmd::UserCmd;
use ps_sim_net::record::{Recorder, ReplayHeader, SimInput, apply};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

struct Args {
    pos: Vec<String>,
    opts: Vec<(String, String)>,
}

impl Args {
    fn parse() -> Args {
        let mut pos = Vec::new();
        let mut opts = Vec::new();
        let mut it = std::env::args().skip(1);
        while let Some(a) = it.next() {
            if let Some(k) = a.strip_prefix("--") {
                opts.push((k.to_string(), it.next().unwrap_or_default()));
            } else {
                pos.push(a);
            }
        }
        Args { pos, opts }
    }

    fn get(&self, k: &str) -> Option<&str> {
        self.opts
            .iter()
            .rev()
            .find(|(x, _)| x == k)
            .map(|(_, v)| v.as_str())
    }

    fn num<T: std::str::FromStr>(&self, k: &str, default: T) -> Result<T, String> {
        match self.get(k) {
            Some(v) => v.parse().map_err(|_| format!("--{k}: invalid number {v}")),
            None => Ok(default),
        }
    }
}

fn data(args: &Args) -> Result<Arc<GameData>, String> {
    let dir = match args.get("data") {
        Some(d) => PathBuf::from(d),
        None => ps_sim_core::config::find_data_dir(),
    };
    GameData::load(&dir)
        .map(Arc::new)
        .map_err(|e| format!("{}: {e}", dir.display()))
}

fn cmd_analyze(args: &Args, out: Option<&str>) -> Result<bool, String> {
    let file = args.pos.get(1).ok_or("missing replay file")?;
    let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let data = data(args)?;
    let t = Instant::now();
    let a = analyze(
        data.clone(),
        &bytes,
        Options {
            sample_every: args.num("every", 4)?,
            models: match args.get("models") {
                Some(p) => Some(std::sync::Arc::new(
                    serde_json::from_str(&std::fs::read_to_string(p).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?,
                )),
                None => None,
            },
        },
    )
    .map_err(|e| e.to_string())?;
    let elapsed = t.elapsed();
    let doc = &a.document;
    eprintln!(
        "{} · {} · {} ticks ({:.0} s of play) analysed in {:.2} s ({:.0}× real time) · score {:?}",
        doc.meta.match_id,
        doc.meta.map,
        doc.meta.ticks,
        doc.meta.duration_s,
        elapsed.as_secs_f64(),
        doc.meta.duration_s / elapsed.as_secs_f64().max(1e-9),
        doc.meta.score
    );
    for c in &doc.validation.checks {
        eprintln!(
            "  [{}] {}: {}",
            if c.ok { "ok" } else { "FAIL" },
            c.name,
            c.detail
        );
    }
    if let Some(out) = out {
        let dir = output::write_match(Path::new(out), data.clone(), &bytes, &a, false)?;
        println!("{}", dir.display());
    }
    Ok(doc.validation.ok())
}

/// The Metric Registry as JSON: to stdout, or to `--out`.
fn cmd_catalog(args: &Args) -> Result<bool, String> {
    let json = output::catalog_json()?;
    match args.get("out") {
        Some(path) => output::write(Path::new(path), &json)?,
        None => println!("{}", String::from_utf8_lossy(&json)),
    }
    Ok(true)
}

fn cmd_record(args: &Args) -> Result<bool, String> {
    let d = data(args)?;
    let map = args.get("map").ok_or("--map required")?.to_string();
    let profile = args.get("profile").unwrap_or("competitive").to_string();
    let bots: u8 = args.num("bots", 10)?;
    let seed: u64 = args.num("seed", 1)?;
    let minutes: f64 = args.num("minutes", 60.0)?;
    let out = args.get("out").ok_or("--out required")?;
    let def = d
        .maps
        .get(&map)
        .ok_or(format!("unknown map {map}"))?
        .clone();
    let level = Arc::new(Level::build(def, &d.materials, &d.movement).map_err(|e| e.to_string())?);
    let mut rules = d.rules_profile(&profile)?;
    rules.warmup_time = 0.0;
    let cfg = SimConfig::default();
    let header = ReplayHeader {
        game_version: format!("bots/{}", env!("CARGO_PKG_VERSION")),
        map: map.clone(),
        profile,
        rules: rules.clone(),
        sim: cfg.clone(),
        seed,
        data_fingerprint: d.fingerprint(),
        // The recording time (models split their data by time; the meta
        // groups matches by month). `--started-unix 0` keeps a recording
        // byte-identical for a given seed.
        started_unix: args.num(
            "started-unix",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        )?,
    };
    let mut sim = Sim::new(d.clone(), level, rules, cfg, seed)?;
    let file = std::fs::File::create(out).map_err(|e| format!("{out}: {e}"))?;
    let mut rec =
        Recorder::new(std::io::BufWriter::new(file), &header).map_err(|e| e.to_string())?;
    let mut cmds: Vec<Option<UserCmd>> = (0..ps_sim_core::MAX_PLAYERS).map(|_| None).collect();
    // `--as-humans FILE`: the same match recorded as if every bot were a
    // human player (joins as humans, the commands the bots produced written
    // every tick). Analysable: its players can be retried (`whatif`), which
    // bots cannot. Development data, like every bot match.
    let mut as_humans = match args.get("as-humans") {
        Some(path) => {
            let mut h = header.clone();
            h.game_version = format!("bots-as-humans/{}", env!("CARGO_PKG_VERSION"));
            let f = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
            Some(Recorder::new(std::io::BufWriter::new(f), &h).map_err(|e| e.to_string())?)
        }
        None => None,
    };
    for i in 0..bots {
        let input = SimInput::Join {
            slot: i,
            name: format!("Bot {}", i + 1),
            bot: true,
            team: None,
        };
        apply(&mut sim, &input)?;
        rec.input(sim.tick, input);
        if let Some(h) = &mut as_humans {
            h.input(
                sim.tick,
                SimInput::Join {
                    slot: i,
                    name: format!("Joueur {}", i + 1),
                    bot: false,
                    team: None,
                },
            );
        }
    }
    apply(&mut sim, &SimInput::ForceStart)?;
    rec.input(sim.tick, SimInput::ForceStart);
    if let Some(h) = &mut as_humans {
        h.input(sim.tick, SimInput::ForceStart);
    }
    // Size measurement: the same match written as if every bot were a human
    // (the commands the bots really produced, recorded every tick). Never
    // analysable as is: bots would replay twice.
    let mut human = match args.get("human-equivalent") {
        Some(path) => {
            let f = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
            Some(Recorder::new(std::io::BufWriter::new(f), &header).map_err(|e| e.to_string())?)
        }
        None => None,
    };
    // Time of each `Recorder::step` of the human-equivalent stream: what the
    // game server pays per tick to record (encoding + buffered write).
    let mut step_times: Vec<f64> = Vec::new();
    let mut bot_cmds: Vec<Option<UserCmd>> = (0..ps_sim_core::MAX_PLAYERS).map(|_| None).collect();
    let limit = (minutes * 60.0 * sim.rate.0 as f64) as u32;
    let t = Instant::now();
    let mut step_max = 0f64;
    while sim.tick < limit && sim.rules.phase != ps_rules::Phase::GameOver {
        rec.step(sim.tick, &cmds).map_err(|e| e.to_string())?;
        let s = Instant::now();
        sim.step(&mut cmds);
        step_max = step_max.max(s.elapsed().as_secs_f64());
        sim.drain();
        if human.is_some() || as_humans.is_some() {
            let t = sim.tick - 1;
            for (i, c) in bot_cmds.iter_mut().enumerate() {
                *c = sim
                    .players
                    .get(i)
                    .and_then(|p| p.as_ref())
                    .filter(|p| p.last_cmd_tick == t)
                    .map(|p| p.last_cmd.clone());
            }
            if let Some(h) = &mut as_humans {
                h.step(t, &bot_cmds).map_err(|e| e.to_string())?;
            }
            if let Some(h) = &mut human {
                let w = Instant::now();
                h.step(t, &bot_cmds).map_err(|e| e.to_string())?;
                step_times.push(w.elapsed().as_secs_f64());
            }
        }
    }
    if let Some(mut h) = as_humans {
        h.finish(sim.tick).map_err(|e| e.to_string())?;
        eprintln!(
            "as-humans replay: {} frames, {} KB",
            h.frames(),
            h.bytes() / 1024
        );
    }
    if let Some(mut h) = human {
        h.finish(sim.tick).map_err(|e| e.to_string())?;
        eprintln!(
            "human-equivalent replay: {} frames, {} KB",
            h.frames(),
            h.bytes() / 1024
        );
        step_times.sort_by(f64::total_cmp);
        let q = |x: f64| step_times[((step_times.len() - 1) as f64 * x) as usize] * 1e6;
        let mean = step_times.iter().sum::<f64>() / step_times.len().max(1) as f64 * 1e6;
        eprintln!(
            "Recorder::step: mean {mean:.1} µs, p50 {:.1} µs, p99 {:.1} µs, p99.9 {:.1} µs, max {:.1} µs over {} ticks",
            q(0.5),
            q(0.99),
            q(0.999),
            q(1.0),
            step_times.len()
        );
    }
    rec.finish(sim.tick).map_err(|e| e.to_string())?;
    eprintln!(
        "{out}: {map}, {bots} bots, {} ticks ({:.0} s of play) in {:.1} s, score {:?}, {} frames, {} KB, slowest step {:.2} ms",
        sim.tick,
        sim.tick as f64 / sim.rate.0 as f64,
        t.elapsed().as_secs_f64(),
        sim.rules.scores,
        rec.frames(),
        rec.bytes() / 1024,
        step_max * 1000.0
    );
    Ok(true)
}

/// The automatic pipeline (`ingest`): see `ingest.rs`.
fn cmd_ingest(args: &Args) -> Result<bool, String> {
    let cfg = ingest::Config::load(Path::new(args.get("config").ok_or("--config required")?))?;
    match args.pos.get(1).map(String::as_str).unwrap_or("run") {
        "run" => {
            let watch: u64 = args.num("watch", 0)?;
            let max: usize = args.num("max", usize::MAX)?;
            loop {
                let c = ingest::run(&cfg, max)?;
                eprintln!("ingest: {c:?}");
                if watch == 0 {
                    return Ok(c.get("failed").copied().unwrap_or(0) == 0);
                }
                std::thread::sleep(std::time::Duration::from_secs(watch));
            }
        }
        "status" => {
            let st = ingest::State::load(&cfg.state)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&st.counts()).map_err(|e| e.to_string())?
            );
            for j in st.jobs.values().filter(|j| j.error.is_some()) {
                println!(
                    "{:.12} {:?}: {}",
                    j.sha256,
                    j.status,
                    j.error.as_deref().unwrap_or("")
                );
            }
            Ok(true)
        }
        "reprocess" => {
            let n = ingest::reprocess(&cfg, args.get("all").is_some())?;
            eprintln!("ingest: {n} jobs queued again");
            Ok(true)
        }
        other => Err(format!("ingest: unknown command {other}")),
    }
}

/// `costs <replay> [--models FILE] [--reps N]`: time of the replay
/// re-simulation, then of each statistic family on its own (median of N).
fn cmd_costs(args: &Args) -> Result<bool, String> {
    let file = args.pos.get(1).ok_or("missing replay file")?;
    let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let data = data(args)?;
    let models: Option<ps_analytics::models::ModelSet> = match args.get("models") {
        Some(p) => Some(
            serde_json::from_str(&std::fs::read_to_string(p).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?,
        ),
        None => None,
    };
    let t = Instant::now();
    let a = analyze(data.clone(), &bytes, Options::default()).map_err(|e| e.to_string())?;
    let total = t.elapsed().as_secs_f64() * 1000.0;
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
    let costs = ps_analytics::costs::measure(&a, &prices, models.as_ref(), args.num("reps", 5)?);
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "match_id": a.document.meta.match_id,
            "duration_s": a.document.meta.duration_s,
            "analysis_total_ms": total,
            "families": costs,
        }))
        .map_err(|e| e.to_string())?
    );
    Ok(true)
}

/// Rows of every model for one replay.
struct ReplayRows {
    win: ps_analytics::models::MatchRows,
    duel: ps_analytics::models::MatchRows,
}

fn replay_rows(data: &Arc<GameData>, file: &str) -> Result<ReplayRows, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let a =
        analyze(data.clone(), &bytes, Options::default()).map_err(|e| format!("{file}: {e}"))?;
    let f = ps_analytics::features::of(&a, data, false);
    Ok(ReplayRows {
        win: f.win,
        duel: f.duel,
    })
}

/// `models fit <replays…> --out models.json` and
/// `models drift --models models.json <replays…>`.
fn cmd_models(args: &Args) -> Result<bool, String> {
    let mut rows = Vec::new();
    if let Some(dir) = args.get("features") {
        // Feature store: rows written by the ingestion, no re-simulation.
        let (files, stale) = ps_analytics::features::load_dir(std::path::Path::new(dir))?;
        eprintln!(
            "features: {} matches from {dir}, {stale} stale (run `ingest reprocess --all`)",
            files.len()
        );
        rows.extend(files.into_iter().map(|f| ReplayRows {
            win: f.win,
            duel: f.duel,
        }));
    } else {
        let data = data(args)?;
        let files: Vec<&String> = args.pos.iter().skip(2).collect();
        if files.is_empty() {
            return Err("models: no replay given (or --features DIR)".into());
        }
        for f in &files {
            match replay_rows(&data, f) {
                Ok(r) => rows.push(r),
                Err(e) => eprintln!("skipped: {e}"),
            }
        }
    }
    let (win, duel): (Vec<_>, Vec<_>) = rows.into_iter().map(|r| (r.win, r.duel)).unzip();
    match args.pos.get(1).map(String::as_str) {
        Some("fit") => {
            let out = args.get("out").ok_or("--out required")?;
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let mut set = ps_analytics::models::ModelSet {
                format: ps_analytics::models::MODELS_FORMAT,
                models: Vec::new(),
            };
            for (id, feats, rows) in [
                ("win", &ps_analytics::state::WIN_FEATURES[..], &win),
                ("duel", &ps_analytics::duel::DUEL_FEATURES[..], &duel),
            ] {
                match ps_analytics::models::fit(id, feats, rows, now) {
                    Ok(m) => {
                        eprintln!(
                            "{id}: {:?}, {} matches ({} human), test Brier {:.4} (base {:.4}), log loss {:.4}, AUC {}, calibration slope {}",
                            m.status,
                            m.training.matches,
                            m.training.human_matches,
                            m.test.brier,
                            m.test.brier_base,
                            m.test.log_loss,
                            m.test.roc_auc.map(|x| format!("{x:.3}")).unwrap_or("—".into()),
                            m.test.calibration_slope.map(|x| format!("{x:.2}")).unwrap_or("—".into()),
                        );
                        set.models.push(m);
                    }
                    Err(e) => eprintln!("{id}: {e}"),
                }
            }
            let json = serde_json::to_string_pretty(&set).map_err(|e| e.to_string())?;
            std::fs::write(out, json).map_err(|e| format!("{out}: {e}"))?;
            Ok(true)
        }
        Some("drift") => {
            let path = args.get("models").ok_or("--models required")?;
            let set: ps_analytics::models::ModelSet = serde_json::from_str(
                &std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?,
            )
            .map_err(|e| e.to_string())?;
            let mut out = Vec::new();
            for (id, rows) in [("win", &win), ("duel", &duel)] {
                if let Some(m) = set.get(id) {
                    let r: Vec<_> = rows.iter().flat_map(|m| m.rows.iter().cloned()).collect();
                    out.push(ps_analytics::models::drift(m, &r));
                }
            }
            println!("{}", serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?);
            Ok(true)
        }
        _ => Err("usage: ps-analyze models fit (<replays…> | --features DIR) --out FILE | models drift --models FILE (<replays…> | --features DIR)".into()),
    }
}

fn main() -> ExitCode {
    let args = Args::parse();
    let r = match args.pos.first().map(String::as_str) {
        Some("analyze") => {
            let out = args.get("out").map(str::to_string);
            cmd_analyze(&args, out.as_deref())
        }
        Some("validate") => cmd_analyze(&args, None),
        Some("record-bots") => cmd_record(&args),
        Some("catalog") => cmd_catalog(&args),
        Some("ingest") => cmd_ingest(&args),
        Some("models") => cmd_models(&args),
        Some("costs") => cmd_costs(&args),
        Some("meta") => {
            let dir = args.pos.get(1).ok_or("meta: missing matches directory");
            dir.map_err(str::to_string).and_then(|dir| {
                let prices = data(&args)
                    .map(|d| d.catalog.weapons.iter().map(|w| (w.id.clone(), w.price)).collect())
                    .unwrap_or_default();
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                ingest::write_meta(Path::new(dir), &prices, now).map(|n| {
                    eprintln!("meta.json: {n} documents");
                    true
                })
            })
        }
        _ => Err("usage: ps-analyze analyze|validate <replay.psrp> [--out DIR] | record-bots --map MAP --out FILE | catalog [--out FILE] | ingest --config FILE [run|status|reprocess] | models fit|drift … | meta <matches dir> | costs <replay> [--models FILE] [--reps N]".into()),
    };
    match r {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("validation failed");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

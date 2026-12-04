//! `ps-analyze`: offline tool around `ps-analytics`.
//!
//! ```text
//! ps-analyze analyze  <replay.psrp> --out DIR [--data DIR] [--every N]
//! ps-analyze validate <replay.psrp> [--data DIR]
//! ps-analyze record-bots --map MAP --bots N --out FILE [--profile P] [--seed S] [--minutes M] [--data DIR] [--as-humans FILE]
//! ps-analyze catalog [--out FILE]
//! ```
//! `--data` defaults to `PS_CONTENT_DIR`, then to a `Project-s-content`
//! checkout next to the working directory (same lookup as the server).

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

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    // Write then rename: a reader never sees a half-written file.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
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
        let dir = Path::new(out).join(&doc.meta.match_id);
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
        let w = ps_analytics::whatif::retries(data.clone(), &bytes, &a.log.players, &doc.kills)?;
        eprintln!(
            "  whatif: {} retries ({} bot deaths skipped, {} past the limit)",
            w.retries.len(),
            w.skipped_bots,
            w.skipped_limit
        );
        let whatif = serde_json::to_vec(&w).map_err(|e| e.to_string())?;
        write(&dir.join("whatif.json"), &whatif)?;
        // The registry that defines the metrics of this output, beside the
        // match directories: the website reads it with the matches.
        write(&Path::new(out).join("catalog.json"), &catalog_json()?)?;
        // Written last: its presence means the match directory is complete.
        let json = serde_json::to_vec(doc).map_err(|e| e.to_string())?;
        write(&dir.join("match.json"), &json)?;
        let total: usize = doc.replay.iter().map(|r| r.bytes).sum();
        eprintln!(
            "  wrote {} (match.json {} KB, shots {} KB, track {} KB in {} chunks; replay {} KB)",
            dir.display(),
            json.len() / 1024,
            shots.len() / 1024,
            total / 1024,
            doc.replay.len(),
            bytes.len() / 1024
        );
        println!("{}", dir.display());
    }
    Ok(doc.validation.ok())
}

fn catalog_json() -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(&ps_analytics::registry::catalog()).map_err(|e| e.to_string())
}

/// The Metric Registry as JSON: to stdout, or to `--out`.
fn cmd_catalog(args: &Args) -> Result<bool, String> {
    let json = catalog_json()?;
    match args.get("out") {
        Some(path) => write(Path::new(path), &json)?,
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
        started_unix: 0,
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
        _ => Err("usage: ps-analyze analyze|validate <replay.psrp> [--out DIR] | record-bots --map MAP --out FILE | catalog [--out FILE]".into()),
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

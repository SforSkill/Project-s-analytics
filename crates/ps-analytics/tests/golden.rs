//! Golden dataset: real bot matches recorded with `ps-analyze record-bots` on
//! the content version of `.content-version`. The expected results are the
//! analysis output at the time the dataset was frozen; any change must be
//! deliberate (`UPDATE_GOLDEN=1 cargo test --release --test golden`, then
//! review the diff of `tests/golden/*.expected.json`).
//!
//! Development data only: these matches are bots, never shown as real players.

use ps_analytics::{Options, analyze};
use ps_sim::GameData;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn data() -> Arc<GameData> {
    let dir = ps_sim_core::config::find_data_dir();
    Arc::new(GameData::load(&dir).unwrap_or_else(|e| {
        panic!(
            "game data ({}): {e}; set PS_CONTENT_DIR to Project-s-content at .content-version",
            dir.display()
        )
    }))
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

/// What is frozen: everything a player sees on the match page.
fn summary(doc: &ps_analytics::MatchDocument) -> Value {
    let r3 = |x: Option<f64>| x.map(|v| (v * 1000.0).round() / 1000.0);
    json!({
        "match_id": doc.meta.match_id,
        "map": doc.meta.map,
        "ticks": doc.meta.ticks,
        "score": doc.meta.score,
        "rounds": doc.rounds.iter().map(|r| json!([r.number, r.winner, r.reason, r.end_tick])).collect::<Vec<_>>(),
        "kills": doc.kills.len(),
        "highlights": doc.highlights.iter().map(|h| json!([h.kind, h.pid, h.round, h.kills])).collect::<Vec<_>>(),
        "players": doc.players.iter().map(|p| {
            let s = &p.stats;
            json!({
                "name": p.info.name, "squad": p.info.squad, "rounds": s.rounds,
                "k": s.kills, "d": s.deaths, "a": s.assists, "hs": s.headshot_kills,
                "dmg": s.damage, "adr": r3(s.adr), "kast": r3(s.kast),
                "ok": s.opening_kills, "od": s.opening_deaths,
                "tk": s.trade_kills, "td": s.traded_deaths, "multi": s.multi,
                "clutches": s.clutches.iter().map(|c| [c.opponents as u32, c.attempts, c.won]).collect::<Vec<_>>(),
                "shots": s.shots, "hits": s.hits,
                "rating": p.rating.as_ref().map(|r| r.value),
                "coach": p.coach.as_ref().map(|c| c.tips.iter().map(|t| json!([t.code, t.sample, t.examples.len()])).collect::<Vec<_>>()),
                "detail": detail(&p.detail),
                // Every registry metric of this match, as its single-match value.
                "metrics": p.metrics.iter().map(|(k, c)| (k.clone(), json!(r3(c.value())))).collect::<serde_json::Map<_, _>>(),
                "samples": p.samples.iter().map(|(k, v)| (k.clone(), json!(v.len()))).collect::<serde_json::Map<_, _>>(),
            })
        }).collect::<Vec<_>>(),
    })
}

/// The counts behind the detailed statistics (times rounded to 0.1 s).
fn detail(d: &ps_analytics::detail::Detail) -> Value {
    let m = &d.movement;
    let c = &d.crosshair;
    let k = &d.kills;
    let t = &d.time;
    let s1 = |x: f64| (x * 10.0).round() / 10.0;
    json!({
        "move": [m.air.shots, m.moving.shots, m.counter_strafe.shots, m.stopped.shots, m.still.shots],
        "spray": d.spray.iter().map(|b| [b.shots, b.hits]).collect::<Vec<_>>(),
        "sight": [c.sightings, c.in_front, c.duels_won, c.duels_lost],
        "kills": [k.through_smoke, k.while_blind, k.blind_victim, k.airborne, k.crouched, k.moving, k.wallbang, k.flash_assists],
        "time": [s1(t.alive), s1(t.still), s1(t.walk), s1(t.run), s1(t.crouch), s1(t.air), s1(t.blind), s1(t.white)],
        "eco": [d.economy.eco.rounds, d.economy.force.rounds, d.economy.full.rounds, d.economy.spent, d.economy.value_killed, d.economy.value_lost],
        "utility": [d.utility.damage, d.utility.unused_at_death],
    })
}

fn check(name: &str) {
    let dir = golden_dir();
    let replay = std::fs::read(dir.join(format!("{name}.psrp"))).unwrap();
    let a = analyze(data(), &replay, Options::default()).unwrap_or_else(|e| {
        panic!("{name}: {e}. If the content version changed, re-record the golden replays (docs/testing.md).")
    });
    let doc = &a.document;
    for c in &doc.validation.checks {
        assert!(c.ok, "{name}: check {} failed: {}", c.name, c.detail);
    }
    components_match_player_stats(doc);
    let got = summary(doc);
    let path = dir.join(format!("{name}.expected.json"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
        return;
    }
    let want: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(got, want, "{name}: analysis differs from the golden result");

    // Idempotent: a second analysis of the same file gives the same document.
    let b = analyze(data(), &replay, Options::default()).unwrap();
    assert_eq!(
        serde_json::to_string(&b.document).unwrap(),
        serde_json::to_string(doc).unwrap()
    );
}

/// Single source of truth: the registry's components give back, for one
/// match, exactly the ratios the statistics modules computed. If one changes
/// without the other, this fails.
fn components_match_player_stats(doc: &ps_analytics::MatchDocument) {
    for p in &doc.players {
        let s = &p.stats;
        let d = &p.detail;
        let v = |id: &str| {
            p.metrics
                .get(id)
                .unwrap_or_else(|| panic!("{id} missing"))
                .value()
        };
        let pairs: [(&str, Option<f64>); 14] = [
            ("general.kd", s.kd),
            ("general.adr", s.adr),
            ("general.kast", s.kast),
            ("general.kpr", s.kpr),
            ("general.dpr", s.dpr),
            ("general.survival", s.survival),
            ("general.hs_kill_rate", s.hs_pct),
            ("aim.accuracy", s.accuracy),
            ("aim.head_hit_rate", s.head_hit_pct),
            ("aim.first_bullet_accuracy", s.first_bullet_accuracy),
            ("movement.accurate_speed_rate", s.accurate_speed_pct),
            ("movement.speed_at_shot", s.mean_speed_at_shot),
            (
                "movement.counter_strafe_rate",
                d.movement.counter_strafe_pct,
            ),
            ("crosshair.preaim_rate", d.crosshair.preaim_pct),
        ];
        for (id, want) in pairs {
            let got = v(id);
            assert!(
                match (got, want) {
                    (Some(a), Some(b)) => (a - b).abs() < 1e-9,
                    (None, None) => true,
                    _ => false,
                },
                "{} {id}: registry {got:?} vs stats {want:?}",
                p.info.name
            );
        }
        let med = |id: &str| {
            let mut x: Vec<f64> = p.samples[id].iter().map(|v| *v as f64).collect();
            ps_analytics::inference::median_interval(&mut x, 0.0).map(|m| m.0)
        };
        // Samples are rounded to 0.01° / 0.1 ms: the medians agree to that.
        for (id, want) in [
            ("crosshair.error", d.crosshair.median_error),
            ("aim.time_to_shot", d.crosshair.median_reaction_ms),
            ("aim.time_to_damage", d.crosshair.median_damage_ms),
        ] {
            match (med(id), want) {
                (Some(a), Some(b)) => assert!((a - b).abs() < 0.06, "{id}: {a} vs {b}"),
                (None, None) => {}
                (a, b) => panic!("{id}: {a:?} vs {b:?}"),
            }
        }
    }
}

#[test]
fn golden_foundry() {
    check("de_foundry-s7");
}

#[test]
fn golden_redline() {
    check("aim_redline_ps-s7");
}

/// Fidelity of the web track: positions sampled every 4 ticks and linearly
/// interpolated, compared with the true position at every tick.
#[test]
fn track_interpolation_error() {
    let replay = std::fs::read(golden_dir().join("de_foundry-s7.psrp")).unwrap();
    let full = analyze(
        data(),
        &replay,
        Options {
            sample_every: 1,
            ..Default::default()
        },
    )
    .unwrap();
    let s = &full.log.track.samples;
    let mut errs: Vec<f32> = Vec::new();
    let mut teleports = 0;
    let every = 4usize;
    let mut i = 0;
    while i + every < s.len() {
        let (a, b) = (&s[i].1, &s[i + every].1);
        for k in 1..every {
            let t = k as f32 / every as f32;
            let truth = &s[i + k].1;
            for p in 0..truth.len() {
                let alive = |x: &ps_analytics::model::PlayerSample| {
                    x.flags & ps_analytics::model::flags::ALIVE != 0
                };
                // Only continuous motion: a respawn or a death is a cut, not a path.
                if !(alive(&a[p]) && alive(&b[p]) && alive(&truth[p])) {
                    continue;
                }
                // Teleport (new round spawn): the viewer snaps instead of interpolating.
                let jump: f32 = (0..3)
                    .map(|c| (b[p].pos[c] - a[p].pos[c]).powi(2))
                    .sum::<f32>()
                    .sqrt();
                if jump > ps_analytics::webreplay::TELEPORT_UNITS {
                    teleports += 1;
                    continue;
                }
                let mut d2 = 0.0;
                for c in 0..3 {
                    let lerp = a[p].pos[c] + (b[p].pos[c] - a[p].pos[c]) * t;
                    d2 += (lerp - truth[p].pos[c]).powi(2);
                }
                errs.push(d2.sqrt());
            }
        }
        i += every;
    }
    errs.sort_by(f32::total_cmp);
    let pct = |q: f64| errs[((errs.len() - 1) as f64 * q) as usize];
    let (p50, p99, max) = (pct(0.5), pct(0.99), *errs.last().unwrap());
    eprintln!(
        "interpolation error over {} points: p50 {p50:.3} u, p99 {p99:.3} u, max {max:.2} u; {teleports} teleports snapped",
        errs.len()
    );
    // 1 u ≈ 2.5 cm; a player hull is 32 u wide. Tolerances from docs/web-replay-format.md.
    assert!(p99 < 2.0, "p99 {p99}");
    assert!(max < 16.0, "max {max}");
}

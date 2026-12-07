//! Advanced engines (analysis v4) on the golden bot matches: every declared
//! component is produced, the invariants of each engine hold (conservation
//! of WPA, duel winners, censoring, error decomposition), and model-based
//! values exist only with a model.
//!
//! The models fitted here are pipeline checks on bot data: they validate
//! nothing about human play.

use ps_analytics::adv::advanced;
use ps_analytics::learn::Logistic;
use ps_analytics::model::MatchLog;
use ps_analytics::models::{ModelSet, RegisteredModel};
use ps_analytics::registry::{Aggregation, Source, Status, metrics};
use ps_analytics::state::{Timers, WIN_FEATURES};
use ps_analytics::{Options, aim, analyze, duel, winprob};
use ps_sim::GameData;
use std::path::Path;
use std::sync::Arc;

fn data() -> Arc<GameData> {
    let dir = ps_sim_core::config::find_data_dir();
    Arc::new(GameData::load(&dir).expect("game data: set PS_CONTENT_DIR"))
}

fn golden(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden")
            .join(name),
    )
    .unwrap()
}

const TIMERS: Timers = Timers {
    round_s: 115.0,
    bomb_s: 40.0,
};

fn analysed() -> (ps_analytics::Analysis, Arc<GameData>) {
    let data = data();
    let a = analyze(
        data.clone(),
        &golden("de_foundry-s7.psrp"),
        Options::default(),
    )
    .unwrap();
    (a, data)
}

fn price_fn(log: &MatchLog, data: &GameData) -> Vec<f64> {
    log.weapons
        .iter()
        .map(|w| {
            data.catalog
                .weapons
                .iter()
                .find(|x| &x.id == w)
                .map(|x| x.price as f64)
                .unwrap_or(0.0)
        })
        .collect()
}

fn models(log: &MatchLog, prices: &[f64]) -> ModelSet {
    let rows = winprob::win_rows(log, TIMERS, "m", 0, false);
    let win = Logistic::fit(&WIN_FEATURES, &rows, 1.0).expect("win model");
    let p = |w: u8| prices.get(w as usize).copied().unwrap_or(0.0);
    let d = duel::duels(log, &p);
    let drows = duel::duel_rows(&d, "m", 0);
    let dm = Logistic::fit(&duel::DUEL_FEATURES, &drows, 1.0).expect("duel model");
    ModelSet {
        format: 1,
        models: vec![
            RegisteredModel::unvalidated("win", win, "test: bot data, in-sample"),
            RegisteredModel::unvalidated("duel", dm, "test: bot data, in-sample"),
        ],
    }
}

#[test]
fn components_match_the_engines() {
    let (a, data) = analysed();
    let log = &a.log;
    let prices = price_fn(log, &data);
    let p = |w: u8| prices.get(w as usize).copied().unwrap_or(0.0);
    let adv_ids: Vec<&str> = metrics()
        .iter()
        .filter(|m| matches!(m.source, Source::Adv))
        .map(|m| m.id)
        .collect();
    assert!(adv_ids.len() >= 120, "{}", adv_ids.len());
    let model_ids: Vec<&str> = metrics()
        .iter()
        .filter(|m| matches!(m.source, Source::Adv) && m.status == Status::NeedsData)
        .map(|m| m.id)
        .collect();

    // Without models: every rule-based component, no model-based one.
    let plain = advanced(log, TIMERS, None, &p);
    for (pid, pl) in plain.players.iter().enumerate() {
        for id in &adv_ids {
            let present = pl.comps.contains_key(*id) || pl.samples.contains_key(*id);
            assert_eq!(
                present,
                !model_ids.contains(id),
                "player {pid} metric {id} present={present}"
            );
        }
        for k in pl.comps.keys().chain(pl.samples.keys()) {
            assert!(adv_ids.contains(&k.as_str()), "undeclared component {k}");
        }
    }
    assert!(plain.wpa.is_none() && plain.models.is_empty());

    // With models: everything, and the models are recorded.
    let set = models(log, &prices);
    let full = advanced(log, TIMERS, Some(&set), &p);
    assert_eq!(full.models.len(), 2);
    for pl in &full.players {
        for id in &adv_ids {
            assert!(
                pl.comps.contains_key(*id) || pl.samples.contains_key(*id),
                "{id} missing with models"
            );
        }
    }
    // The analysis document carries the same components.
    for e in &a.document.players {
        for id in &adv_ids {
            if model_ids.contains(id) {
                continue;
            }
            assert!(
                e.metrics.contains_key(*id) || e.samples.contains_key(*id),
                "{id}"
            );
        }
    }
    // Survival samples: negative ⇔ censored.
    let km: Vec<&str> = metrics()
        .iter()
        .filter(|m| matches!(m.source, Source::Adv) && m.aggregation == Aggregation::SurvivalMedian)
        .map(|m| m.id)
        .collect();
    assert!(km.contains(&"aim.time_to_kill"));
    let eng = aim::engagements(log);
    let ttk: Vec<f32> = full
        .players
        .iter()
        .flat_map(|p| p.samples["aim.time_to_kill"].clone())
        .collect();
    assert_eq!(ttk.len(), eng.len());
    assert_eq!(
        ttk.iter().filter(|v| **v >= 0.0).count(),
        eng.iter().filter(|e| e.kill.observed).count()
    );
}

#[test]
fn wpa_is_conserved_round_by_round() {
    let (a, data) = analysed();
    let log = &a.log;
    let prices = price_fn(log, &data);
    let set = models(log, &prices);
    let w = winprob::wpa(log, TIMERS, &set.get("win").unwrap().model, false);
    assert!(!w.rounds.is_empty());
    for r in &w.rounds {
        let ev: Vec<&winprob::WpaEvent> = w.events.iter().filter(|e| e.round == r.round).collect();
        let shares: f64 = ev.iter().map(|e| e.share_attack).sum();
        let total = r.p_live + r.drift + shares + r.residual;
        let outcome = if r.outcome_attack { 1.0 } else { 0.0 };
        assert!(
            (total - outcome).abs() < 1e-9,
            "round {}: {total} vs {outcome}",
            r.round
        );
        // Shares of a tick add up to the tick's change.
        let mut ticks: Vec<u32> = ev.iter().map(|e| e.tick).collect();
        ticks.dedup();
        for t in ticks {
            let same: Vec<&&winprob::WpaEvent> = ev.iter().filter(|e| e.tick == t).collect();
            let s: f64 = same.iter().map(|e| e.share_attack).sum();
            assert!((s - (same[0].p_after - same[0].p_before)).abs() < 1e-9);
        }
    }
    // Credits: kill credits add up to the kill's delta.
    for e in w
        .events
        .iter()
        .filter(|e| e.kind == winprob::EventKind::Kill && !e.credits.is_empty())
    {
        let c: f64 = e.credits.iter().map(|x| x.1).sum();
        assert!((c - e.delta).abs() < 1e-9);
    }
}

#[test]
fn duel_winners_killed_the_other_and_shot_errors_decompose() {
    let (a, data) = analysed();
    let log = &a.log;
    let prices = price_fn(log, &data);
    let p = |w: u8| prices.get(w as usize).copied().unwrap_or(0.0);
    let d = duel::duels(log, &p);
    assert!(!d.is_empty());
    for x in &d {
        if let Some(w) = x.winner {
            let loser = if w == x.a { x.b } else { x.a };
            assert!(
                log.kills.iter().any(|k| k.killer == Some(w)
                    && k.victim == loser
                    && Some(k.tick) == x.decided_tick),
                "{x:?}"
            );
        }
        assert_eq!(x.features.len(), duel::DUEL_FEATURES.len());
        assert!(x.a < x.b);
    }
    // Total error ≤ aim + recoil + spread (triangle inequality on the sphere).
    let se = aim::shot_errors(log);
    assert!(!se.is_empty());
    for s in &se {
        assert!(s.total <= s.aim + s.recoil + s.spread + 0.05, "{s:?}");
        if let Some(c) = s.compensation {
            assert!((-1.0..=1.0).contains(&c));
        }
    }
    // Death analyses: one per kill with an enemy killer, never an empty list.
    let n = log
        .kills
        .iter()
        .filter(|k| k.killer.is_some() && !k.team_kill)
        .count();
    let full = advanced(log, TIMERS, None, &p);
    assert_eq!(full.deaths.len(), n);
    let pairs: u32 = full
        .duel_matrix
        .iter()
        .map(|p| p.a_wins + p.b_wins + p.undecided)
        .sum();
    assert_eq!(pairs as usize, full.duels.len());
    assert!(full.deaths.iter().all(|x| !x.factors.is_empty()));
}

#[test]
fn subscores_are_bounded_and_centred_on_the_lobby() {
    let (a, _) = analysed();
    let players = &a.document.players;
    let mut computed = 0;
    for s in ps_analytics::scores::SUBSCORES {
        let vals: Vec<f64> = players
            .iter()
            .filter_map(|p| p.metrics.get(s.id))
            .map(|c| c.n / c.d.unwrap())
            .collect();
        // A component that is 0 for the whole lobby has no reference (bots
        // never die from a blindside, for instance): the score is absent.
        if vals.is_empty() {
            continue;
        }
        computed += 1;
        assert!(
            vals.iter().all(|v| (0.0..2.0).contains(v)),
            "{} {vals:?}",
            s.id
        );
        // Each component is centred on the lobby: the scores spread on both sides of 1.
        let mean = vals.iter().sum::<f64>() / vals.len() as f64;
        assert!((0.5..1.5).contains(&mean), "{} mean {mean}", s.id);
    }
    assert!(computed >= 8, "{computed} sub-scores computed");
    // Every declared sub-score is in SUBSCORES and vice versa.
    let declared: Vec<&str> = ps_analytics::registry::metrics()
        .iter()
        .filter(|m| matches!(m.source, Source::Score))
        .map(|m| m.id)
        .collect();
    let defined: Vec<&str> = ps_analytics::scores::SUBSCORES
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(declared.len(), defined.len());
    assert!(defined.iter().all(|d| declared.contains(d)));
}

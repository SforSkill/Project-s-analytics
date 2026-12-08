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
    // Space value: split among the players concerned, never more than the
    // kills' changes of their team; economic value is a marginal: it needs
    // the equipment feature and vanishes with the limited model.
    let space: f64 = w.players.iter().map(|p| p.space_value.abs()).sum();
    let kills: f64 = w
        .events
        .iter()
        .filter(|e| e.kind == winprob::EventKind::Kill)
        .map(|e| e.delta.abs())
        .sum();
    assert!(space <= kills + 1e-9);
    assert!(w.players.iter().any(|p| p.economic_value != 0.0));
    let lrows = winprob::win_rows(log, TIMERS, "m", 0, true);
    let lfeat: Vec<&str> = [0, 1, 2, 6, 7, 8]
        .iter()
        .map(|i| WIN_FEATURES[*i])
        .collect();
    let lm = Logistic::fit(&lfeat, &lrows, 1.0).expect("limited model");
    let limited = winprob::wpa(log, TIMERS, &lm, true);
    assert!(limited.players.iter().all(|p| p.economic_value == 0.0));
    // Contribution above expected is centred on the lobby: Σ over players of
    // (net/rounds − mean) = 0.
    let per: Vec<f64> = w
        .players
        .iter()
        .filter(|p| p.rounds > 0)
        .map(|p| p.net() / p.rounds as f64)
        .collect();
    let mean = per.iter().sum::<f64>() / per.len() as f64;
    assert!(per.iter().map(|x| x - mean).sum::<f64>().abs() < 1e-9);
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

#[test]
fn timeline_states_facts_and_swings_need_a_model() {
    use ps_analytics::timeline::{Moment, timeline};
    let (a, data) = analysed();
    let log = &a.log;
    let plain = timeline(log, None);
    let rounds_with_kills = log
        .rounds
        .iter()
        .filter(|r| r.live_tick.is_some())
        .filter(|r| {
            log.kills
                .iter()
                .any(|k| k.round == r.number && !k.team_kill && k.killer.is_some())
        })
        .count();
    let openings = plain
        .iter()
        .filter(|x| x.kind == Moment::OpeningKill)
        .count();
    assert!(openings > 0 && openings <= rounds_with_kills);
    // Every annotation is in a live round, sorted, at or after the round went live.
    let mut last = (0u16, 0u32);
    for x in &plain {
        assert!(x.t >= 0.0, "{x:?}");
        assert!((x.round, x.tick) >= last);
        last = (x.round, x.tick);
        assert!(x.swing.is_none());
        if x.kind == Moment::Multikill {
            assert!(x.count.unwrap() >= 3);
            assert_eq!(x.players.len(), 1 + x.count.unwrap() as usize);
        }
    }
    assert!(plain.iter().all(|x| x.kind != Moment::Swing));
    // With a win model: kills carry their swing, big swings are tagged.
    let prices = price_fn(log, &data);
    let m = models(log, &prices);
    let wpa = winprob::wpa(log, TIMERS, &m.get("win").unwrap().model, false);
    let full = timeline(log, Some(&wpa));
    assert!(full.iter().any(|x| x.swing.is_some()));
    assert!(full.len() >= plain.len());
}

#[test]
fn meta_pools_explorer_balance_and_leaderboard() {
    use ps_analytics::identity::{MatchSource, PlayerIdentity, Trust};
    use ps_analytics::meta::meta;
    let (a, _) = analysed();
    let doc = a.document.clone();
    let prices = std::collections::BTreeMap::new();

    // Bots: test pool only, no leaderboard, one version, every explorer
    // ratio equal to the ratio of sums over the players.
    let m = meta(std::slice::from_ref(&doc), &prices, 0);
    assert_eq!(m.pools.keys().collect::<Vec<_>>(), vec!["test"]);
    let t = &m.pools["test"];
    assert!(t.leaderboard.is_empty());
    assert_eq!(t.by_version.len(), 1);
    assert!(t.balance.iter().all(|b| b.signal == "insufficient"));
    let kpr = t.metrics["general.kpr"].overall.as_ref().unwrap();
    let (n, d) = doc.players.iter().fold((0.0, 0.0), |acc, p| {
        let c = &p.metrics["general.kpr"];
        (acc.0 + c.n, acc.1 + c.d.unwrap())
    });
    assert!((kpr.value.unwrap() - n / d).abs() < 1e-12);
    assert!(t.metrics.len() > 100, "{}", t.metrics.len());
    assert!(!t.roles.is_empty());

    // The same match as 12 official matches with verified humans: official
    // pool, leaderboard of the verified accounts with ≥ 200 rounds.
    let docs: Vec<_> = (0..12)
        .map(|i| {
            let mut d = doc.clone();
            d.meta.match_id = format!("m{i}");
            d.meta.bots_only = false;
            d.meta.game_version = "0.6.1".into();
            d.meta.source = Some(MatchSource {
                server_id: Some("duel1".into()),
                server_version: None,
                official: true,
                test: false,
                identity_document: true,
                verified_players: d.players.len() as u32,
                replay_sha256: String::new(),
                ingested_unix: 0,
                pipeline: String::new(),
                signature: String::new(),
            });
            for p in &mut d.players {
                p.info.bot = false;
                p.identity = Some(PlayerIdentity {
                    trust: Trust::Verified,
                    account_id: Some(format!("acc-{}", p.info.pid)),
                    verified_tick: Some(0),
                    rejected: Vec::new(),
                });
            }
            d
        })
        .collect();
    let m = meta(&docs, &prices, 0);
    let o = &m.pools["official"];
    assert!(!m.pools.contains_key("test"));
    assert_eq!(o.matches, 12);
    let rounds = doc.players[0].stats.rounds as f64 * 12.0;
    let expected = doc
        .players
        .iter()
        .filter(|p| {
            p.metrics.contains_key("rating.s_rating_v2") && p.stats.rounds as f64 * 12.0 >= 200.0
        })
        .count();
    assert_eq!(o.leaderboard.len(), expected, "rounds {rounds}");
    assert!(
        o.leaderboard
            .windows(2)
            .all(|w| w[0].rating.value >= w[1].rating.value)
    );
    // 12 matches: the map line is reliable and carries a balance signal.
    assert!(o.balance.iter().all(|b| b.signal != "insufficient"));
}

/// Metamorphic properties of the meta aggregation (document order, doubling
/// the data, adding test matches) and the feature store round trip.
#[test]
fn metamorphic_meta_and_feature_store() {
    use ps_analytics::features::{self, FeatureFile};
    use ps_analytics::meta::meta;
    let (a, data) = analysed();
    let prices = std::collections::BTreeMap::new();
    let copy = |i: usize| {
        let mut d = a.document.clone();
        d.meta.match_id = format!("m{i}");
        d
    };
    let docs: Vec<_> = (0..3).map(copy).collect();
    let json = |m: &ps_analytics::meta::Meta| serde_json::to_string(m).unwrap();
    // Order of the documents: same meta.
    let mut rev = docs.clone();
    rev.reverse();
    assert_eq!(
        json(&meta(&docs, &prices, 0)),
        json(&meta(&rev, &prices, 0))
    );
    // Doubling the data: counts double, ratios of sums stay.
    let doubled: Vec<_> = (0..6).map(copy).collect();
    let (m1, m2) = (meta(&docs, &prices, 0), meta(&doubled, &prices, 0));
    let (p1, p2) = (&m1.pools["test"], &m2.pools["test"]);
    assert_eq!(p2.matches, 2 * p1.matches);
    assert_eq!(p2.kills, 2 * p1.kills);
    for id in ["general.kpr", "general.adr", "general.kast"] {
        let v =
            |p: &ps_analytics::meta::Pool| p.metrics[id].overall.as_ref().unwrap().value.unwrap();
        assert!((v(p1) - v(p2)).abs() < 1e-12, "{id}");
    }
    // Test matches never change another pool.
    let mut casual = a.document.clone();
    casual.meta.match_id = "c".into();
    casual.meta.bots_only = false;
    casual.meta.game_version = "0.6.1".into();
    for p in &mut casual.players {
        p.info.bot = false;
    }
    let alone = meta(std::slice::from_ref(&casual), &prices, 0);
    let mixed = meta(&[casual.clone(), copy(9)], &prices, 0);
    for (k, p) in &alone.pools {
        assert_eq!(
            serde_json::to_string(p).unwrap(),
            serde_json::to_string(&mixed.pools[k]).unwrap(),
            "{k}"
        );
    }

    // Feature store: the stored rows are the rows the models are fitted on.
    let f = features::of(&a, &data, true);
    assert!(f.current() && f.test);
    assert!(!f.win.rows.is_empty() && !f.duel.rows.is_empty());
    assert!(f.win.rows.iter().all(|r| r.x.len() == f.win_features.len()));
    let back: FeatureFile = serde_json::from_slice(&serde_json::to_vec(&f).unwrap()).unwrap();
    assert_eq!(back, f);
    let dir = std::env::temp_dir().join(format!("ps-features-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (name, file) in [
        ("a", f.clone()),
        (
            "b",
            FeatureFile {
                analysis_version: 0,
                ..f.clone()
            },
        ),
    ] {
        std::fs::create_dir_all(dir.join(name)).unwrap();
        std::fs::write(
            dir.join(name).join(features::FILE_NAME),
            serde_json::to_vec(&file).unwrap(),
        )
        .unwrap();
    }
    let (ok, stale) = features::load_dir(&dir).unwrap();
    assert_eq!((ok.len(), stale), (1, 1));
    std::fs::remove_dir_all(&dir).unwrap();
}

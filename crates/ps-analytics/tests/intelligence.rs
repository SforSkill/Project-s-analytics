//! Phase 3 engines on the golden bot match: scenarios generated from real
//! deaths are valid and playable in the native simulation, and the ten roles
//! come with probabilities. Bot data: this checks the pipeline, it validates
//! no threshold about human play.

use ps_analytics::adv::advanced;
use ps_analytics::model::MatchLog;
use ps_analytics::roles::{self, ROLES, Site};
use ps_analytics::scenario_gen;
use ps_analytics::state::Timers;
use ps_analytics::{Options, analyze};
use ps_sim::GameData;
use std::path::Path;
use std::sync::Arc;

fn data() -> Arc<GameData> {
    let dir = ps_sim_core::config::find_data_dir();
    Arc::new(GameData::load(&dir).expect("game data: set PS_CONTENT_DIR"))
}

fn golden() -> (ps_analytics::Analysis, Arc<GameData>) {
    let data = data();
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/de_foundry-s7.psrp"),
    )
    .unwrap();
    (
        analyze(data.clone(), &bytes, Options::default()).unwrap(),
        data,
    )
}

fn prices(log: &MatchLog, data: &GameData) -> Vec<f64> {
    log.weapons
        .iter()
        .map(|w| {
            data.catalog
                .weapons
                .iter()
                .find(|x| &x.id == w)
                .map_or(0.0, |x| x.price as f64)
        })
        .collect()
}

#[test]
fn scenarios_from_real_deaths_are_valid_and_playable() {
    let (a, data) = golden();
    let log = &a.log;
    let p = prices(log, &data);
    let adv = advanced(
        log,
        Timers {
            round_s: 115.0,
            bomb_s: 40.0,
        },
        None,
        &|w: u8| p.get(w as usize).copied().unwrap_or(0.0),
    );
    let map = a.document.meta.map.clone();
    let g = scenario_gen::generate(
        &data,
        log,
        &adv.deaths,
        &map,
        &a.document.meta.match_id,
        None,
        None,
        0.4,
    );
    assert!(
        g.scenarios.len() >= 5,
        "{} scénarios, ignorés : {:?}",
        g.scenarios.len(),
        &g.skipped[..g.skipped.len().min(5)]
    );
    for s in &g.scenarios {
        s.validate(&data).unwrap();
        assert!(!s.opponents.is_empty() && !s.metrics.is_empty());
        assert!(
            s.source
                .as_ref()
                .unwrap()
                .finding
                .starts_with("death_cause.")
        );
    }
    // Played headless with an idle player: the attempt ends (death or time),
    // and its replay reproduces its own native states.
    let (attempt, replay) =
        ps_sim_net::scenario::run(data.clone(), g.scenarios[0].clone(), |_, _| None).unwrap();
    assert!(!attempt.success);
    let summary = ps_sim_net::record::play(data, &replay[..], |_| {}).unwrap();
    assert_eq!(summary.first_state_mismatch, None);
    assert!(summary.state_checks > 0);
}

#[test]
fn ten_roles_with_probabilities() {
    let (a, data) = golden();
    let log = &a.log;
    let def = &data.maps[&a.document.meta.map];
    let sites: Vec<Site> = def
        .bomb_sites
        .iter()
        .map(|z| Site {
            min: z.min.to_array(),
            max: z.max.to_array(),
        })
        .collect();
    let ev = roles::evidence(log, &sites);
    let kinds: std::collections::BTreeSet<_> = ev.iter().map(|e| e.role).collect();
    assert!(kinds.len() >= 6, "{kinds:?}");
    let profiles = roles::profiles(&roles::counts(log, &ev));
    let m: Vec<_> = profiles.iter().filter(|p| p.scope == "match").collect();
    assert_eq!(m.len(), log.players.len());
    for p in &m {
        assert_eq!(p.roles.len(), ROLES.len());
        for r in &p.roles {
            if let Some(x) = r.probability {
                assert!((0.0..=1.0).contains(&x));
            } else {
                assert!(!r.held, "no probability must not hold a role");
            }
        }
    }
    assert!(profiles.iter().any(|p| p.scope.starts_with("side:")));
    assert!(profiles.iter().any(|p| p.scope.starts_with("phase:")));
    assert!(profiles.iter().any(|p| p.scope.starts_with("round:")));
    // Entry evidence: two per round with an opening kill.
    let entries = ev.iter().filter(|e| e.role == roles::Role::Entry).count();
    assert_eq!(entries % 2, 0);
}

//! Metric Registry: every declaration is complete and consistent, references
//! real tests, and `docs/metrics.md` is up to date.

use ps_analytics::registry::*;
use std::collections::BTreeSet;
use std::path::Path;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

#[test]
fn ids_are_unique_stable_and_namespaced() {
    let mut seen = BTreeSet::new();
    for m in metrics() {
        assert!(seen.insert(m.id), "duplicate id {}", m.id);
        let (ns, rest) =
            m.id.split_once('.')
                .unwrap_or_else(|| panic!("{}: no namespace", m.id));
        assert!(!ns.is_empty() && !rest.is_empty(), "{}", m.id);
        assert!(
            m.id.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.'),
            "{}: ids are lowercase snake_case",
            m.id
        );
        assert!(m.version >= 1);
    }
}

#[test]
fn every_category_is_covered() {
    let used: BTreeSet<Category> = metrics().iter().map(|m| m.category).collect();
    for c in Category::ALL {
        assert!(used.contains(&c), "{c:?} has no metric");
    }
}

#[test]
fn declarations_are_complete() {
    for m in metrics() {
        assert!(
            !m.name.fr.is_empty() && !m.name.en.is_empty(),
            "{}: name",
            m.id
        );
        assert!(
            !m.description.fr.is_empty() && !m.description.en.is_empty(),
            "{}: description",
            m.id
        );
        if m.computed() {
            assert!(
                matches!(
                    m.status,
                    Status::Tested | Status::Experimental | Status::NeedsData
                ),
                "{}",
                m.id
            );
            assert!(!m.formula.is_empty(), "{}: formula", m.id);
            assert!(m.blocked_by.is_empty(), "{}: computed but blocked", m.id);
            assert!(!m.views.is_empty(), "{}: no view", m.id);
            if m.aggregation != Aggregation::Sum {
                assert!(
                    !m.sample_unit.is_empty() && m.min_sample > 0,
                    "{}: sample",
                    m.id
                );
            }
            // Classes C, D and E carry interpretation: never « tested » as if exact,
            // unless their rule is a fixed documented parameter.
            // A model-based value exists only with a registered model, and is
            // never « tested »: its status is the model's.
            if matches!(m.class, Class::Probabilistic | Class::Counterfactual) {
                assert_eq!(m.status, Status::NeedsData, "{}: model-based", m.id);
                assert!(
                    m.parameters.iter().any(|p| p.starts_with("model = ")),
                    "{}: which model",
                    m.id
                );
            }
            if m.status == Status::NeedsData {
                assert!(
                    matches!(m.class, Class::Probabilistic | Class::Counterfactual),
                    "{}: needs_data is for model-based metrics",
                    m.id
                );
            }
            if m.class == Class::Contextual && m.status == Status::Tested {
                assert!(
                    !m.parameters.is_empty(),
                    "{}: contextual metric without its parameters",
                    m.id
                );
            }
        } else {
            assert_eq!(m.status, Status::Planned, "{}", m.id);
            assert!(
                !m.blocked_by.is_empty(),
                "{}: planned without blocker",
                m.id
            );
            assert!(
                m.views.is_empty(),
                "{}: a planned metric is never drawn",
                m.id
            );
        }
        if m.unit == Unit::Proportion && m.computed() && m.aggregation == Aggregation::Ratio {
            assert_eq!(m.interval, IntervalKind::Proportion, "{}", m.id);
        }
        if m.dims.is_empty() {
            assert!(!m.views.contains(&"breakdown"), "{}", m.id);
        }
    }
}

#[test]
fn referenced_tests_exist() {
    for m in metrics() {
        for t in &m.tests {
            let (file, func) = t
                .split_once("::")
                .unwrap_or_else(|| panic!("{}: test {t}", m.id));
            let path = root().join(format!("crates/ps-analytics/tests/{file}.rs"));
            let src = std::fs::read_to_string(&path)
                .unwrap_or_else(|_| panic!("{}: no test file {file}", m.id));
            assert!(
                src.contains(&format!("fn {func}(")),
                "{}: test {t} does not exist",
                m.id
            );
        }
    }
}

#[test]
fn empty_player_gives_unavailable_ratios_not_zero() {
    let stats = ps_analytics::stats::PlayerStats::default();
    let detail = ps_analytics::detail::Detail::default();
    let (comps, samples) = components(&Ctx {
        pid: 0,
        stats: &stats,
        detail: &detail,
        rating: None,
        won: None,
        adv: None,
    });
    for m in metrics().iter().filter(|m| m.computed()) {
        match m.aggregation {
            Aggregation::Ratio => {
                assert_eq!(comps.get(m.id).and_then(|c| c.value()), None, "{}", m.id)
            }
            Aggregation::Sum => {}
            Aggregation::Median | Aggregation::SurvivalMedian => {
                assert!(samples.get(m.id).is_none_or(|s| s.is_empty()), "{}", m.id)
            }
        }
    }
}

#[test]
fn breakdowns_sum_to_the_total() {
    // A per-dimension breakdown never counts an observation twice: the parts'
    // numerators add up to the total (or less, when a part has no key).
    let mut stats = ps_analytics::stats::PlayerStats {
        rounds: 10,
        shots: 30,
        hits: 12,
        kills: 4,
        ..Default::default()
    };
    stats.clutches = vec![
        ps_analytics::stats::Clutch {
            opponents: 1,
            attempts: 2,
            won: 1,
        },
        ps_analytics::stats::Clutch {
            opponents: 3,
            attempts: 1,
            won: 0,
        },
    ];
    let mut detail = ps_analytics::detail::Detail::default();
    detail.movement.moving = ps_analytics::detail::Count { shots: 10, hits: 2 };
    detail.movement.still = ps_analytics::detail::Count {
        shots: 20,
        hits: 10,
    };
    detail.weapons = vec![
        ps_analytics::detail::WeaponLine {
            weapon: "a".into(),
            kills: 3,
            shots: 18,
            hits: 8,
            ..Default::default()
        },
        ps_analytics::detail::WeaponLine {
            weapon: "b".into(),
            kills: 1,
            shots: 12,
            hits: 4,
            ..Default::default()
        },
    ];
    let (comps, _) = components(&Ctx {
        pid: 0,
        stats: &stats,
        detail: &detail,
        rating: None,
        won: Some(true),
        adv: None,
    });
    for (id, c) in &comps {
        for (dim, parts) in &c.by {
            let n: f64 = parts.values().map(|p| p[0]).sum();
            assert!(
                n <= c.n + 1e-9,
                "{id} by {dim:?}: parts {n} > total {}",
                c.n
            );
        }
    }
    let acc = &comps["aim.accuracy"];
    assert_eq!(acc.value(), Some(0.4));
    assert_eq!(acc.by[&Dim::Movement]["moving"], [2.0, 10.0]);
    assert_eq!(acc.by[&Dim::Weapon]["b"], [4.0, 12.0]);
    assert_eq!(comps["clutch.win_rate"].value(), Some(1.0 / 3.0));
    assert_eq!(comps["general.win_rate"].value(), Some(1.0));
}

#[test]
fn catalog_serializes() {
    let v = serde_json::to_value(catalog()).unwrap();
    assert_eq!(v["catalog_version"], CATALOG_VERSION);
    assert_eq!(v["categories"].as_array().unwrap().len(), 25);
    assert_eq!(v["metrics"].as_array().unwrap().len(), metrics().len());
    let adr = v["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "general.adr")
        .unwrap();
    assert_eq!(adr["aggregation"], "ratio");
    assert_eq!(adr["interval"], "rate");
    assert_eq!(adr["status"], "tested");
}

#[test]
fn docs_are_generated_from_the_registry() {
    let path = root().join("docs/metrics.md");
    let got = markdown();
    if std::env::var_os("UPDATE_DOCS").is_some() {
        std::fs::write(&path, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        got == want,
        "docs/metrics.md is out of date: UPDATE_DOCS=1 cargo test --release --test registry"
    );
}

#[test]
fn traceability_matrix_is_generated_from_the_registry() {
    let path = root().join("docs/metric-matrix.md");
    let got = matrix_markdown();
    if std::env::var_os("UPDATE_DOCS").is_some() {
        std::fs::write(&path, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        got == want,
        "docs/metric-matrix.md is out of date: UPDATE_DOCS=1 cargo test --release --test registry"
    );
    // One line per metric.
    assert_eq!(
        got.lines().filter(|l| l.starts_with("| `")).count(),
        metrics().len()
    );
}

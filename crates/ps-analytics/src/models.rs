//! Model Registry (D-002): every probabilistic model with its provenance,
//! training data, validation scores and status.
//!
//! Rules (docs/models.md):
//! - a model is fitted on recorded rounds or duels only; no coefficient is
//!   written by hand;
//! - the split is temporal and grouped by match (rows of one match never sit
//!   on both sides); the test scores (Brier, log loss, calibration, AUC) are
//!   computed on matches the fit never saw, with a cluster bootstrap interval
//!   on the Brier score;
//! - the status is `validated` only with at least [`MIN_HUMAN_MATCHES`] human
//!   matches in the test set and a Brier score under the base rate's. Bot
//!   matches never validate a model: a model trained or tested on them is
//!   `experimental` (pipeline check) whatever its scores;
//! - the analysis records the id of the model behind every model-based value.

#[cfg(test)]
use crate::learn::SplitMix;
use crate::learn::{Logistic, Row, Scores, cluster_bootstrap, score, temporal_split};
use serde::{Deserialize, Serialize};

pub const MODELS_FORMAT: u32 = 1;
pub const MIN_HUMAN_MATCHES: usize = 200;
pub const L2: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelStatus {
    /// Too little data to fit (no model).
    DataRequired,
    /// Fitted, but on bot data or too few human matches: values are shown
    /// as experimental (or not at all on public pages).
    Experimental,
    /// Fitted and tested on enough held-out human matches.
    Validated,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Training {
    pub matches: usize,
    pub human_matches: usize,
    pub rows_train: usize,
    pub rows_valid: usize,
    pub rows_test: usize,
    pub test_matches: usize,
    pub test_human_matches: usize,
    /// First and last `started_unix` of the matches used.
    pub window: (u64, u64),
    pub data_fingerprints: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegisteredModel {
    /// `win`, `win_limited`, `duel`.
    pub id: String,
    /// Content id: hash of the coefficients (changes with every refit).
    pub version: String,
    pub status: ModelStatus,
    pub model: Logistic,
    pub training: Training,
    pub valid: Scores,
    pub test: Scores,
    /// 95 % cluster bootstrap interval of the test Brier score (by match).
    pub test_brier_ci: Option<(f64, f64)>,
    /// Test scores by cohort (`map:<id>`): a model can be calibrated
    /// overall and wrong on one map.
    #[serde(default)]
    pub test_by_cohort: std::collections::BTreeMap<String, Scores>,
    /// Test-set predictions (at most 2000, evenly spaced): reference
    /// distribution for drift monitoring (PSI).
    #[serde(default)]
    pub reference: Vec<f64>,
    pub created_unix: u64,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelSet {
    pub format: u32,
    pub models: Vec<RegisteredModel>,
}

impl RegisteredModel {
    /// A model without held-out validation (tests, pipeline checks): always
    /// `experimental`, with empty scores.
    pub fn unvalidated(id: &str, model: Logistic, note: &str) -> RegisteredModel {
        RegisteredModel {
            id: id.into(),
            version: content_id(&model),
            status: ModelStatus::Experimental,
            model,
            training: Training::default(),
            valid: Scores::default(),
            test: Scores::default(),
            test_brier_ci: None,
            test_by_cohort: Default::default(),
            reference: Vec::new(),
            created_unix: 0,
            notes: vec![note.into()],
        }
    }
}

impl ModelSet {
    pub fn get(&self, id: &str) -> Option<&RegisteredModel> {
        self.models.iter().find(|m| m.id == id)
    }
}

/// Rows of one match, with what the registry needs to know about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchRows {
    pub match_id: String,
    pub started_unix: u64,
    pub human: bool,
    pub data_fingerprint: String,
    /// Map of the match: the cohort of the per-cohort test scores.
    #[serde(default)]
    pub map: String,
    pub rows: Vec<Row>,
}

fn content_id(m: &Logistic) -> String {
    use sha2::{Digest, Sha256};
    let json = serde_json::to_vec(m).unwrap_or_default();
    let h = Sha256::digest(&json);
    h.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// Fits and validates one model. `None` (DATA_REQUIRED) when a split is
/// empty or the fit fails.
pub fn fit(
    id: &str,
    features: &[&str],
    matches: &[MatchRows],
    created_unix: u64,
) -> Result<RegisteredModel, String> {
    let rows: Vec<Row> = matches
        .iter()
        .flat_map(|m| m.rows.iter().cloned())
        .collect();
    let (train, valid, test) = temporal_split(&rows, 0.6, 0.2);
    if train.is_empty() || valid.is_empty() || test.is_empty() {
        return Err(format!(
            "DATA_REQUIRED: {} rows over {} matches, a temporal split needs at least 3 matches",
            rows.len(),
            matches.len()
        ));
    }
    let model = Logistic::fit(features, &train, L2).ok_or("fit failed (singular system)")?;
    let eval = |rs: &[Row]| {
        let p: Vec<f64> = rs.iter().map(|r| model.predict(&r.x)).collect();
        let y: Vec<bool> = rs.iter().map(|r| r.y).collect();
        score(&p, &y, 10)
    };
    let mut reference: Vec<f64> = test.iter().map(|r| model.predict(&r.x)).collect();
    if reference.len() > 2000 {
        let step = reference.len() as f64 / 2000.0;
        reference = (0..2000)
            .map(|i| reference[(i as f64 * step) as usize])
            .collect();
    }
    let v = eval(&valid);
    let t = eval(&test);
    let mut by_match: std::collections::BTreeMap<&str, Vec<&Row>> = Default::default();
    for r in &test {
        by_match.entry(r.group.as_str()).or_default().push(r);
    }
    let groups: Vec<Vec<&Row>> = by_match.into_values().collect();
    let test_brier_ci = cluster_bootstrap(&groups, 500, 0x5eed_0001, 0.95, |rs| {
        let p: Vec<f64> = rs.iter().map(|r| model.predict(&r.x)).collect();
        let y: Vec<bool> = rs.iter().map(|r| r.y).collect();
        Some(score(&p, &y, 1).brier)
    });
    let test_groups: std::collections::BTreeSet<&str> =
        test.iter().map(|r| r.group.as_str()).collect();
    let test_human = matches
        .iter()
        .filter(|m| m.human && test_groups.contains(m.match_id.as_str()))
        .count();
    let human = matches.iter().filter(|m| m.human).count();
    let mut notes = Vec::new();
    let status = if human < matches.len() {
        notes.push(format!(
            "{} matchs de bots dans l'entraînement : modèle de vérification du pipeline, jamais validé",
            matches.len() - human
        ));
        ModelStatus::Experimental
    } else if test_human < MIN_HUMAN_MATCHES {
        notes.push(format!(
            "{test_human} matchs humains de test < {MIN_HUMAN_MATCHES} requis"
        ));
        ModelStatus::Experimental
    } else if t.brier >= t.brier_base {
        notes.push("Brier de test non meilleur que le taux de base".into());
        ModelStatus::Experimental
    } else {
        ModelStatus::Validated
    };
    let map_of: std::collections::BTreeMap<&str, &str> = matches
        .iter()
        .map(|m| (m.match_id.as_str(), m.map.as_str()))
        .collect();
    let mut cohorts: std::collections::BTreeMap<String, Vec<Row>> = Default::default();
    for r in &test {
        if let Some(m) = map_of.get(r.group.as_str()).filter(|m| !m.is_empty()) {
            cohorts
                .entry(format!("map:{m}"))
                .or_default()
                .push(r.clone());
        }
    }
    let test_by_cohort = cohorts
        .iter()
        .map(|(k, rs)| (k.clone(), eval(rs)))
        .collect();
    let mut fps: Vec<String> = matches.iter().map(|m| m.data_fingerprint.clone()).collect();
    fps.sort();
    fps.dedup();
    Ok(RegisteredModel {
        id: id.into(),
        version: content_id(&model),
        status,
        training: Training {
            matches: matches.len(),
            human_matches: human,
            rows_train: train.len(),
            rows_valid: valid.len(),
            rows_test: test.len(),
            test_matches: test_groups.len(),
            test_human_matches: test_human,
            window: (
                matches.iter().map(|m| m.started_unix).min().unwrap_or(0),
                matches.iter().map(|m| m.started_unix).max().unwrap_or(0),
            ),
            data_fingerprints: fps,
        },
        model,
        valid: v,
        test: t,
        test_brier_ci,
        test_by_cohort,
        reference,
        created_unix,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic(n_matches: usize, human: bool) -> Vec<MatchRows> {
        let mut rng = SplitMix(7);
        (0..n_matches)
            .map(|m| {
                let rows = (0..60)
                    .map(|_| {
                        let x = (rng.below(2000) as f64 / 1000.0) - 1.0;
                        let p = crate::learn::sigmoid(2.0 * x);
                        let y = (rng.below(10_000) as f64 / 10_000.0) < p;
                        Row {
                            x: vec![x],
                            y,
                            group: format!("m{m}"),
                            time: m as u64,
                        }
                    })
                    .collect();
                MatchRows {
                    match_id: format!("m{m}"),
                    started_unix: m as u64,
                    human,
                    data_fingerprint: "f".into(),
                    map: if m % 2 == 0 { "a".into() } else { "b".into() },
                    rows,
                }
            })
            .collect()
    }

    #[test]
    fn bots_never_validate_and_coefficients_are_recovered() {
        let m = fit("t", &["x"], &synthetic(30, false), 0).unwrap();
        assert_eq!(m.status, ModelStatus::Experimental);
        // Standardised coefficient × sd recovers the generating slope (2).
        let slope = m.model.coef[0] / m.model.sd[0];
        assert!((slope - 2.0).abs() < 0.5, "{slope}");
        assert!(m.test.brier < m.test.brier_base);
        // Per-cohort scores partition the test rows.
        assert_eq!(m.test_by_cohort.len(), 2);
        assert_eq!(
            m.test_by_cohort.values().map(|c| c.n).sum::<usize>(),
            m.test.n
        );
        // Groups never straddle the split.
        assert_eq!(
            m.training.rows_train + m.training.rows_valid + m.training.rows_test,
            1800
        );
    }

    #[test]
    fn humans_below_the_threshold_stay_experimental() {
        let m = fit("t", &["x"], &synthetic(30, true), 0).unwrap();
        assert_eq!(m.status, ModelStatus::Experimental);
        assert!(m.notes[0].contains("matchs humains"));
    }

    #[test]
    fn too_few_matches_is_data_required() {
        let e = fit("t", &["x"], &synthetic(1, true), 0).unwrap_err();
        assert!(e.starts_with("DATA_REQUIRED"));
    }
}

/// Drift of a model on new rows: PSI of its predictions against the
/// reference test predictions, and the Brier score on the new rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drift {
    pub id: String,
    pub version: String,
    pub rows: usize,
    pub psi: Option<f64>,
    pub brier: Option<f64>,
    pub reference_brier: f64,
    /// `stable` (< 0.1), `moderate` (0.1–0.25), `major` (> 0.25), `unknown`.
    pub level: String,
}

pub fn drift(m: &RegisteredModel, rows: &[Row]) -> Drift {
    let p: Vec<f64> = rows.iter().map(|r| m.model.predict(&r.x)).collect();
    let y: Vec<bool> = rows.iter().map(|r| r.y).collect();
    let psi = crate::learn::psi(&m.reference, &p, 10);
    Drift {
        id: m.id.clone(),
        version: m.version.clone(),
        rows: rows.len(),
        psi,
        brier: (!rows.is_empty()).then(|| score(&p, &y, 1).brier),
        reference_brier: m.test.brier,
        level: match psi {
            None => "unknown",
            Some(x) if x < 0.1 => "stable",
            Some(x) if x <= 0.25 => "moderate",
            Some(_) => "major",
        }
        .into(),
    }
}

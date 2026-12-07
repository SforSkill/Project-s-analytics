//! Statistical learning and model validation, without dependencies.
//!
//! - [`Logistic`]: L2-regularised logistic regression fitted by Newton's
//!   method (IRLS) on standardised features: the explainable baseline of
//!   every probability model (xD, xR, xC, win probability). Deterministic:
//!   the same rows give the same coefficients, bit for bit.
//! - Validation: Brier score, log loss, calibration slope and intercept
//!   (logistic recalibration of the outcome on the logit of the prediction),
//!   ROC-AUC (Mann-Whitney), reliability bins.
//! - Splits: temporal, grouped by match (no match on both sides of a split),
//!   and a cluster bootstrap for intervals.
//! - Drift: population stability index.
//!
//! Nothing here invents a coefficient: a model is either fitted on recorded
//! rows (with its provenance) or not available.

use serde::{Deserialize, Serialize};

/// One labelled observation. `group` ties rows of the same match (splits and
/// bootstrap never separate them); `time` orders matches for temporal splits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub x: Vec<f64>,
    pub y: bool,
    pub group: String,
    pub time: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Logistic {
    pub features: Vec<String>,
    /// Standardisation applied before the coefficients: `(x − mean) / sd`.
    pub mean: Vec<f64>,
    pub sd: Vec<f64>,
    pub intercept: f64,
    /// One coefficient per standardised feature.
    pub coef: Vec<f64>,
    pub l2: f64,
    pub iterations: u32,
    pub converged: bool,
    pub rows: usize,
}

pub fn sigmoid(z: f64) -> f64 {
    if z >= 0.0 {
        1.0 / (1.0 + (-z).exp())
    } else {
        let e = z.exp();
        e / (1.0 + e)
    }
}

pub fn logit(p: f64) -> f64 {
    let p = p.clamp(1e-9, 1.0 - 1e-9);
    (p / (1.0 - p)).ln()
}

/// Solves `A x = b` (symmetric positive definite) by Cholesky. `None` when
/// the matrix is not positive definite.
fn cholesky_solve(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let s: f64 = (0..j).map(|k| l[i][k] * l[j][k]).sum();
            if i == j {
                let d = a[i][i] - s;
                if d <= 1e-12 {
                    return None;
                }
                l[i][j] = d.sqrt();
            } else {
                l[i][j] = (a[i][j] - s) / l[j][j];
            }
        }
    }
    let mut y = vec![0.0; n];
    for i in 0..n {
        let s: f64 = (0..i).map(|k| l[i][k] * y[k]).sum();
        y[i] = (b[i] - s) / l[i][i];
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|k| l[k][i] * x[k]).sum();
        x[i] = (y[i] - s) / l[i][i];
    }
    Some(x)
}

impl Logistic {
    /// Fits on `rows` (every `x` of the same length as `features`). `None`
    /// without both outcomes or with fewer rows than parameters.
    pub fn fit(features: &[&str], rows: &[Row], l2: f64) -> Option<Logistic> {
        let k = features.len();
        let n = rows.len();
        if n <= k + 1 || rows.iter().any(|r| r.x.len() != k) {
            return None;
        }
        let pos = rows.iter().filter(|r| r.y).count();
        if pos == 0 || pos == n {
            return None;
        }
        let mut mean = vec![0.0; k];
        let mut sd = vec![0.0; k];
        for j in 0..k {
            mean[j] = rows.iter().map(|r| r.x[j]).sum::<f64>() / n as f64;
            let v = rows.iter().map(|r| (r.x[j] - mean[j]).powi(2)).sum::<f64>() / n as f64;
            sd[j] = if v > 1e-12 { v.sqrt() } else { 1.0 };
        }
        let z: Vec<Vec<f64>> = rows
            .iter()
            .map(|r| {
                std::iter::once(1.0)
                    .chain((0..k).map(|j| (r.x[j] - mean[j]) / sd[j]))
                    .collect()
            })
            .collect();
        let d = k + 1;
        let mut w = vec![0.0; d];
        w[0] = logit(pos as f64 / n as f64);
        let mut converged = false;
        let mut it = 0;
        while it < 50 {
            it += 1;
            let mut g = vec![0.0; d];
            let mut h = vec![vec![0.0; d]; d];
            for (zi, r) in z.iter().zip(rows) {
                let p = sigmoid(zi.iter().zip(&w).map(|(a, b)| a * b).sum());
                let e = p - if r.y { 1.0 } else { 0.0 };
                let s = (p * (1.0 - p)).max(1e-10);
                for a in 0..d {
                    g[a] += e * zi[a];
                    for b in 0..=a {
                        h[a][b] += s * zi[a] * zi[b];
                    }
                }
            }
            for a in 0..d {
                for b in 0..a {
                    h[b][a] = h[a][b];
                }
                // The intercept is not penalised.
                if a > 0 {
                    g[a] += l2 * w[a];
                    h[a][a] += l2;
                }
            }
            let step = cholesky_solve(&h, &g)?;
            let mut delta: f64 = 0.0;
            for a in 0..d {
                w[a] -= step[a];
                delta = delta.max(step[a].abs());
            }
            if delta < 1e-10 {
                converged = true;
                break;
            }
        }
        Some(Logistic {
            features: features.iter().map(|s| s.to_string()).collect(),
            mean,
            sd,
            intercept: w[0],
            coef: w[1..].to_vec(),
            l2,
            iterations: it,
            converged,
            rows: n,
        })
    }

    pub fn predict(&self, x: &[f64]) -> f64 {
        let z = self.intercept
            + self
                .coef
                .iter()
                .enumerate()
                .map(|(j, c)| c * (x[j] - self.mean[j]) / self.sd[j])
                .sum::<f64>();
        sigmoid(z)
    }

    /// Contribution of every feature to the logit of `x` (explanations): the
    /// logit is `intercept + Σ contributions`.
    pub fn contributions(&self, x: &[f64]) -> Vec<(String, f64)> {
        self.features
            .iter()
            .enumerate()
            .map(|(j, f)| (f.clone(), self.coef[j] * (x[j] - self.mean[j]) / self.sd[j]))
            .collect()
    }
}

/// Validation of probabilistic predictions against outcomes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scores {
    pub n: usize,
    pub positives: usize,
    pub brier: f64,
    pub log_loss: f64,
    /// Brier score of the constant base rate (a model must beat it).
    pub brier_base: f64,
    /// Slope and intercept of `logit P(y) = a + b·logit(p)`; a calibrated
    /// model has `b ≈ 1`, `a ≈ 0`. `None` when the recalibration cannot be
    /// fitted (one outcome only).
    pub calibration_slope: Option<f64>,
    pub calibration_intercept: Option<f64>,
    /// `None` with a single outcome class.
    pub roc_auc: Option<f64>,
    pub bins: Vec<Bin>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bin {
    pub lo: f64,
    pub hi: f64,
    pub n: usize,
    pub mean_p: f64,
    pub rate: f64,
}

/// Area under the ROC curve by the Mann-Whitney statistic (ties count half).
pub fn roc_auc(p: &[f64], y: &[bool]) -> Option<f64> {
    let mut idx: Vec<usize> = (0..p.len()).collect();
    idx.sort_by(|&a, &b| p[a].total_cmp(&p[b]));
    let pos = y.iter().filter(|v| **v).count() as f64;
    let neg = y.len() as f64 - pos;
    if pos == 0.0 || neg == 0.0 {
        return None;
    }
    // Average ranks for ties.
    let mut rank_sum = 0.0;
    let mut i = 0;
    while i < idx.len() {
        let mut j = i;
        while j + 1 < idx.len() && p[idx[j + 1]] == p[idx[i]] {
            j += 1;
        }
        let r = (i + j) as f64 / 2.0 + 1.0;
        for &k in &idx[i..=j] {
            if y[k] {
                rank_sum += r;
            }
        }
        i = j + 1;
    }
    Some((rank_sum - pos * (pos + 1.0) / 2.0) / (pos * neg))
}

pub fn score(p: &[f64], y: &[bool], bins: usize) -> Scores {
    let n = p.len();
    let positives = y.iter().filter(|v| **v).count();
    let yf = |v: bool| if v { 1.0 } else { 0.0 };
    let brier = p
        .iter()
        .zip(y)
        .map(|(p, y)| (p - yf(*y)).powi(2))
        .sum::<f64>()
        / n.max(1) as f64;
    let log_loss = p
        .iter()
        .zip(y)
        .map(|(p, y)| {
            let p = p.clamp(1e-12, 1.0 - 1e-12);
            -(if *y { p.ln() } else { (1.0 - p).ln() })
        })
        .sum::<f64>()
        / n.max(1) as f64;
    let base = positives as f64 / n.max(1) as f64;
    let brier_base = y.iter().map(|y| (base - yf(*y)).powi(2)).sum::<f64>() / n.max(1) as f64;
    let rows: Vec<Row> = p
        .iter()
        .zip(y)
        .map(|(p, y)| Row {
            x: vec![logit(*p)],
            y: *y,
            group: String::new(),
            time: 0,
        })
        .collect();
    // Recalibration on the raw logit: undo the standardisation.
    let (slope, intercept) = match Logistic::fit(&["logit_p"], &rows, 0.0) {
        Some(m) => {
            let b = m.coef[0] / m.sd[0];
            (Some(b), Some(m.intercept - b * m.mean[0]))
        }
        None => (None, None),
    };
    let bins = (0..bins)
        .filter_map(|b| {
            let lo = b as f64 / bins as f64;
            let hi = (b + 1) as f64 / bins as f64;
            let sel: Vec<usize> = (0..n)
                .filter(|&i| p[i] >= lo && (p[i] < hi || (b + 1 == bins && p[i] <= hi)))
                .collect();
            (!sel.is_empty()).then(|| Bin {
                lo,
                hi,
                n: sel.len(),
                mean_p: sel.iter().map(|&i| p[i]).sum::<f64>() / sel.len() as f64,
                rate: sel.iter().filter(|&&i| y[i]).count() as f64 / sel.len() as f64,
            })
        })
        .collect();
    Scores {
        n,
        positives,
        brier,
        log_loss,
        brier_base,
        calibration_slope: slope,
        calibration_intercept: intercept,
        roc_auc: roc_auc(p, y),
        bins,
    }
}

/// Train / validation / test split by time, whole matches only: the oldest
/// matches train, the newest test (no future information in training).
pub fn temporal_split(rows: &[Row], train: f64, valid: f64) -> (Vec<Row>, Vec<Row>, Vec<Row>) {
    let mut groups: Vec<(u64, &str)> = rows.iter().map(|r| (r.time, r.group.as_str())).collect();
    groups.sort();
    groups.dedup_by(|a, b| a.1 == b.1);
    let mut order: Vec<&str> = Vec::new();
    for (_, g) in &groups {
        if !order.contains(g) {
            order.push(g);
        }
    }
    let n = order.len();
    let a = (n as f64 * train).round() as usize;
    let b = (n as f64 * (train + valid)).round() as usize;
    let part = |lo: usize, hi: usize| -> Vec<Row> {
        let set: Vec<&str> = order[lo.min(n)..hi.min(n)].to_vec();
        rows.iter()
            .filter(|r| set.contains(&r.group.as_str()))
            .cloned()
            .collect()
    };
    (part(0, a), part(a, b), part(b, n))
}

/// Small deterministic generator (SplitMix64) for resampling.
pub struct SplitMix(pub u64);

impl SplitMix {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }
}

/// Percentile interval of `stat` over a bootstrap that resamples whole
/// groups (matches): observations of the same match are not independent.
pub fn cluster_bootstrap<T>(
    groups: &[Vec<T>],
    reps: usize,
    seed: u64,
    level: f64,
    stat: impl Fn(&[&T]) -> Option<f64>,
) -> Option<(f64, f64)> {
    if groups.is_empty() {
        return None;
    }
    let mut rng = SplitMix(seed);
    let mut vals = Vec::with_capacity(reps);
    for _ in 0..reps {
        let mut sample: Vec<&T> = Vec::new();
        for _ in 0..groups.len() {
            sample.extend(groups[rng.below(groups.len())].iter());
        }
        if let Some(v) = stat(&sample) {
            vals.push(v);
        }
    }
    if vals.len() < reps / 2 {
        return None;
    }
    vals.sort_by(f64::total_cmp);
    let q = |a: f64| vals[((vals.len() - 1) as f64 * a).round() as usize];
    let alpha = (1.0 - level) / 2.0;
    Some((q(alpha), q(1.0 - alpha)))
}

/// Population stability index between a reference and a current sample on
/// the reference deciles: < 0.1 stable, 0.1–0.25 moderate drift, > 0.25
/// major drift (usual reading).
pub fn psi(reference: &[f64], current: &[f64], bins: usize) -> Option<f64> {
    if reference.len() < bins * 2 || current.is_empty() {
        return None;
    }
    let mut r = reference.to_vec();
    r.sort_by(f64::total_cmp);
    let cuts: Vec<f64> = (1..bins)
        .map(|i| r[(r.len() * i / bins).min(r.len() - 1)])
        .collect();
    let hist = |v: &[f64]| {
        let mut h = vec![0usize; bins];
        for x in v {
            let b = cuts.iter().take_while(|c| x >= c).count();
            h[b] += 1;
        }
        h
    };
    let hr = hist(reference);
    let hc = hist(current);
    let eps = 1e-4;
    Some(
        (0..bins)
            .map(|i| {
                let a = (hr[i] as f64 / reference.len() as f64).max(eps);
                let b = (hc[i] as f64 / current.len() as f64).max(eps);
                (b - a) * (b / a).ln()
            })
            .sum(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows_from(f: impl Fn(f64) -> f64, n: usize, seed: u64) -> Vec<Row> {
        let mut rng = SplitMix(seed);
        (0..n)
            .map(|i| {
                let x = (rng.next_u64() % 2000) as f64 / 1000.0 - 1.0;
                let u = (rng.next_u64() % 1_000_000) as f64 / 1_000_000.0;
                Row {
                    x: vec![x],
                    y: u < f(x),
                    group: format!("m{}", i / 10),
                    time: (i / 10) as u64,
                }
            })
            .collect()
    }

    #[test]
    fn logistic_recovers_known_coefficients() {
        // True model: logit p = 0.5 + 2x.
        let rows = rows_from(|x| sigmoid(0.5 + 2.0 * x), 20_000, 1);
        let m = Logistic::fit(&["x"], &rows, 0.0).unwrap();
        assert!(m.converged);
        let b = m.coef[0] / m.sd[0];
        let a = m.intercept - b * m.mean[0];
        assert!((b - 2.0).abs() < 0.12, "{b}");
        assert!((a - 0.5).abs() < 0.08, "{a}");
        // Deterministic.
        assert_eq!(Logistic::fit(&["x"], &rows, 0.0).unwrap(), m);
        // Contributions add up to the logit.
        let x = [0.3];
        let z = m.intercept + m.contributions(&x).iter().map(|c| c.1).sum::<f64>();
        assert!((sigmoid(z) - m.predict(&x)).abs() < 1e-12);
    }

    #[test]
    fn logistic_refuses_degenerate_data() {
        let mut rows = rows_from(|_| 1.0, 50, 2);
        assert!(Logistic::fit(&["x"], &rows, 1.0).is_none());
        rows.truncate(1);
        assert!(Logistic::fit(&["x"], &rows, 1.0).is_none());
        // Perfect separation: the L2 penalty keeps the fit finite.
        let sep: Vec<Row> = (0..40)
            .map(|i| Row {
                x: vec![i as f64],
                y: i >= 20,
                group: String::new(),
                time: 0,
            })
            .collect();
        let m = Logistic::fit(&["x"], &sep, 1.0).unwrap();
        assert!(m.coef[0].is_finite());
    }

    #[test]
    fn scores_of_a_calibrated_model() {
        let rows = rows_from(|x| sigmoid(2.0 * x), 20_000, 3);
        let p: Vec<f64> = rows.iter().map(|r| sigmoid(2.0 * r.x[0])).collect();
        let y: Vec<bool> = rows.iter().map(|r| r.y).collect();
        let s = score(&p, &y, 10);
        assert!(s.brier < s.brier_base);
        assert!((s.calibration_slope.unwrap() - 1.0).abs() < 0.08);
        assert!(s.calibration_intercept.unwrap().abs() < 0.06);
        let auc = s.roc_auc.unwrap();
        assert!(auc > 0.7 && auc < 0.85, "{auc}");
        // An overconfident model has a slope under 1.
        let over: Vec<f64> = rows.iter().map(|r| sigmoid(6.0 * r.x[0])).collect();
        assert!(score(&over, &y, 10).calibration_slope.unwrap() < 0.5);
    }

    #[test]
    fn auc_reference_values() {
        assert_eq!(
            roc_auc(&[0.1, 0.2, 0.8, 0.9], &[false, false, true, true]),
            Some(1.0)
        );
        assert_eq!(
            roc_auc(&[0.9, 0.8, 0.2, 0.1], &[false, false, true, true]),
            Some(0.0)
        );
        assert_eq!(roc_auc(&[0.5, 0.5], &[false, true]), Some(0.5));
        assert_eq!(roc_auc(&[0.5, 0.6], &[true, true]), None);
    }

    #[test]
    fn temporal_split_keeps_matches_whole_and_ordered() {
        let rows = rows_from(|_| 0.5, 1000, 4);
        let (tr, va, te) = temporal_split(&rows, 0.6, 0.2);
        assert_eq!(tr.len() + va.len() + te.len(), rows.len());
        let max_tr = tr.iter().map(|r| r.time).max().unwrap();
        let min_te = te.iter().map(|r| r.time).min().unwrap();
        assert!(max_tr < min_te);
        for r in &va {
            assert!(!tr.iter().any(|t| t.group == r.group));
        }
    }

    #[test]
    fn cluster_bootstrap_and_psi() {
        let groups: Vec<Vec<f64>> = (0..50).map(|g| vec![g as f64; 3]).collect();
        let (lo, hi) = cluster_bootstrap(&groups, 500, 9, 0.95, |s| {
            Some(s.iter().map(|v| **v).sum::<f64>() / s.len() as f64)
        })
        .unwrap();
        assert!(lo < 24.5 && hi > 24.5 && lo > 15.0 && hi < 34.0);
        let a: Vec<f64> = (0..1000).map(|i| i as f64).collect();
        assert!(psi(&a, &a, 10).unwrap() < 1e-9);
        let shifted: Vec<f64> = a.iter().map(|v| v + 400.0).collect();
        assert!(psi(&a, &shifted, 10).unwrap() > 0.25);
    }
}

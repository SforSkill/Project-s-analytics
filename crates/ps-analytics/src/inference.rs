//! Statistical building blocks shared by every metric: intervals, shrinkage,
//! streaming moments, robust scores, smoothing, diversity and angles.
//!
//! Everything here is deterministic (no random resampling) so that a value
//! computed twice, or on another machine, is the same. The website mirrors
//! [`wilson`], [`cluster_ratio`] and [`median_interval`] for aggregations over
//! several matches; `tests/vectors/inference.json` (generated from this
//! module, see `tests/inference.rs`) keeps both implementations in step.
//!
//! Formulas are in `docs/inference.md`.

use glam::Vec3;
use ps_types::DetMath;
use serde::{Deserialize, Serialize};

/// z for a two-sided 95 % interval.
pub const Z95: f64 = 1.959_963_984_540_054;

/// An interval around an estimate, with how it was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Interval {
    pub lo: f64,
    pub hi: f64,
    pub method: IntervalMethod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntervalMethod {
    /// Wilson score interval: proportion of independent trials.
    Wilson,
    /// Ratio estimator Σn/Σd with matches as clusters (linearisation).
    ClusterRatio,
    /// Distribution-free interval of a median from order statistics.
    OrderStatistic,
    /// Student's t interval (xperiment: Welch, ABBA).
    StudentT,
    /// Seeded percentile bootstrap (xperiment::bootstrap_diff).
    Bootstrap,
}

/// Wilson score interval of `k` successes out of `n` trials.
///
/// `None` when `n == 0`. Assumes independent trials: shots of one match are
/// not, so for several matches prefer [`cluster_ratio`].
pub fn wilson(k: f64, n: f64, z: f64) -> Option<Interval> {
    if n <= 0.0 || !(0.0..=n).contains(&k) {
        return None;
    }
    let p = k / n;
    let z2 = z * z;
    let den = 1.0 + z2 / n;
    let centre = (p + z2 / (2.0 * n)) / den;
    let half = z * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / den;
    Some(Interval {
        lo: (centre - half).max(0.0),
        hi: (centre + half).min(1.0),
        method: IntervalMethod::Wilson,
    })
}

/// Ratio of sums R = Σnᵢ / Σdᵢ over clusters (one cluster = one match) and its
/// normal interval from the linearised variance
/// `Var(R) ≈ m / (m − 1) · Σ(nᵢ − R·dᵢ)² / (Σdᵢ)²`.
///
/// `None` under two clusters with a denominator, or when Σd is 0. `bounds`
/// clamps the interval (e.g. `Some((0, 1))` for a proportion).
pub fn cluster_ratio(
    clusters: &[(f64, f64)],
    z: f64,
    bounds: Option<(f64, f64)>,
) -> Option<(f64, Interval)> {
    let used: Vec<(f64, f64)> = clusters.iter().copied().filter(|c| c.1 > 0.0).collect();
    let m = used.len() as f64;
    let sd: f64 = used.iter().map(|c| c.1).sum();
    if used.len() < 2 || sd <= 0.0 {
        return None;
    }
    let r = used.iter().map(|c| c.0).sum::<f64>() / sd;
    let ss: f64 = used.iter().map(|(n, d)| (n - r * d).powi(2)).sum();
    let se = (m / (m - 1.0) * ss).sqrt() / sd;
    let (mut lo, mut hi) = (r - z * se, r + z * se);
    if let Some((a, b)) = bounds {
        lo = lo.max(a);
        hi = hi.min(b);
    }
    Some((
        r,
        Interval {
            lo,
            hi,
            method: IntervalMethod::ClusterRatio,
        },
    ))
}

/// Median of `v` (sorted in place) with its distribution-free interval: the
/// order statistics at ranks `⌊n/2 − z√n/2⌋` and `⌈1 + n/2 + z√n/2⌉` (1-based,
/// clamped). `None` for an empty slice.
pub fn median_interval(v: &mut [f64], z: f64) -> Option<(f64, Interval)> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let m = n / 2;
    let median = if n.is_multiple_of(2) {
        (v[m - 1] + v[m]) / 2.0
    } else {
        v[m]
    };
    let nf = n as f64;
    let half = z * nf.sqrt() / 2.0;
    let lo_rank = ((nf / 2.0 - half).floor() as i64).clamp(1, n as i64) as usize;
    let hi_rank = ((1.0 + nf / 2.0 + half).ceil() as i64).clamp(1, n as i64) as usize;
    Some((
        median,
        Interval {
            lo: v[lo_rank - 1],
            hi: v[hi_rank - 1],
            method: IntervalMethod::OrderStatistic,
        },
    ))
}

/// Beta prior fitted to a population of proportions (kᵢ successes of nᵢ) by
/// the method of moments on the pooled rate and the between-unit variance,
/// discounting binomial noise. `None` under 3 units, or when the observed
/// variance is no larger than binomial noise (no detectable spread: shrink
/// fully, or do not shrink, is then a choice for the caller).
pub fn beta_prior(units: &[(f64, f64)]) -> Option<(f64, f64)> {
    let used: Vec<(f64, f64)> = units.iter().copied().filter(|u| u.1 > 0.0).collect();
    if used.len() < 3 {
        return None;
    }
    let total_n: f64 = used.iter().map(|u| u.1).sum();
    let mu = used.iter().map(|u| u.0).sum::<f64>() / total_n;
    if mu <= 0.0 || mu >= 1.0 {
        return None;
    }
    // Weighted variance of the observed rates, minus the expected binomial part.
    let var_obs = used
        .iter()
        .map(|(k, n)| n * (k / n - mu).powi(2))
        .sum::<f64>()
        / total_n;
    // E[Σ nᵢ(pᵢ − θᵢ)²] / N = m · μ(1 − μ) / N for m units of N trials in all.
    let noise = used.len() as f64 * mu * (1.0 - mu) / total_n;
    let var_true = var_obs - noise;
    if var_true <= 0.0 {
        return None;
    }
    let common = mu * (1.0 - mu) / var_true - 1.0;
    if common <= 0.0 {
        return None;
    }
    Some((mu * common, (1.0 - mu) * common))
}

/// Posterior mean of a proportion under a Beta(α, β) prior:
/// `(k + α) / (n + α + β)`.
pub fn shrink(k: f64, n: f64, alpha: f64, beta: f64) -> f64 {
    (k + alpha) / (n + alpha + beta)
}

/// Streaming mean and variance (Welford), mergeable (Chan et al.).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Welford {
    pub n: u64,
    pub mean: f64,
    pub m2: f64,
}

impl Welford {
    pub fn push(&mut self, x: f64) {
        self.n += 1;
        let d = x - self.mean;
        self.mean += d / self.n as f64;
        self.m2 += d * (x - self.mean);
    }

    pub fn merge(&mut self, o: &Welford) {
        if o.n == 0 {
            return;
        }
        if self.n == 0 {
            *self = *o;
            return;
        }
        let n = self.n + o.n;
        let d = o.mean - self.mean;
        self.mean += d * o.n as f64 / n as f64;
        self.m2 += o.m2 + d * d * self.n as f64 * o.n as f64 / n as f64;
        self.n = n;
    }

    /// Sample variance (n − 1); `None` under two values.
    pub fn variance(&self) -> Option<f64> {
        (self.n >= 2).then(|| self.m2 / (self.n - 1) as f64)
    }
}

/// Median absolute deviation (unscaled) of `v` around its median.
pub fn mad(v: &[f64]) -> Option<(f64, f64)> {
    let mut s: Vec<f64> = v.to_vec();
    let (med, _) = median_interval(&mut s, 0.0)?;
    let mut dev: Vec<f64> = v.iter().map(|x| (x - med).abs()).collect();
    let (m, _) = median_interval(&mut dev, 0.0)?;
    Some((med, m))
}

/// Robust z-score `0.6745 · (x − median) / MAD`; `None` when MAD is 0 (more
/// than half the values are equal: no robust spread to scale by).
pub fn robust_z(x: f64, median: f64, mad: f64) -> Option<f64> {
    (mad > 0.0).then(|| 0.6745 * (x - median) / mad)
}

/// Classic z-score; `None` when the standard deviation is 0.
pub fn z_score(x: f64, mean: f64, sd: f64) -> Option<f64> {
    (sd > 0.0).then(|| (x - mean) / sd)
}

/// Empirical percentile rank of `x` among `pop` (0–1), mid-rank for ties.
pub fn percentile_rank(x: f64, pop: &[f64]) -> Option<f64> {
    if pop.is_empty() {
        return None;
    }
    let below = pop.iter().filter(|v| **v < x).count() as f64;
    let equal = pop.iter().filter(|v| **v == x).count() as f64;
    Some((below + 0.5 * equal) / pop.len() as f64)
}

/// Exponentially weighted moving average: `eₜ = α·xₜ + (1 − α)·eₜ₋₁`, seeded
/// with the first value.
pub fn ewma(xs: &[f64], alpha: f64) -> Vec<f64> {
    let mut out = Vec::with_capacity(xs.len());
    let mut e: Option<f64> = None;
    for &x in xs {
        let v = match e {
            None => x,
            Some(p) => alpha * x + (1.0 - alpha) * p,
        };
        e = Some(v);
        out.push(v);
    }
    out
}

/// Shannon entropy of `counts` normalised by `ln(available)`, in 0–1.
/// `available` is the number of categories the player could choose from, not
/// only those observed. `None` without observations or with fewer than two
/// available categories.
pub fn normalized_entropy(counts: &[f64], available: usize) -> Option<f64> {
    let total: f64 = counts.iter().sum();
    if total <= 0.0 || available < 2 {
        return None;
    }
    let h: f64 = counts
        .iter()
        .filter(|c| **c > 0.0)
        .map(|c| {
            let p = c / total;
            -p * p.det_ln()
        })
        .sum();
    Some(h / (available as f64).det_ln())
}

/// Angle between two directions in degrees, `atan2(|u × v|, u · v)`: accurate
/// for small angles, unlike `acos(u · v)`. Inputs need not be normalised.
/// `None` when either vector is zero.
pub fn angle_deg(u: Vec3, v: Vec3) -> Option<f32> {
    if u.length_squared() == 0.0 || v.length_squared() == 0.0 {
        return None;
    }
    let (u, v) = (u.as_dvec3(), v.as_dvec3());
    Some(u.cross(v).length().det_atan2(u.dot(v)).to_degrees() as f32)
}

/// Reliability label from an effective sample size and the metric's minimum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reliability {
    /// No observation: the value is unavailable, never 0.
    None,
    /// Under the minimum: shown, never ranked or compared.
    Insufficient,
    /// From the minimum to four times it.
    Low,
    Good,
}

pub fn reliability(n: f64, minimum: f64) -> Reliability {
    if n <= 0.0 {
        Reliability::None
    } else if n < minimum {
        Reliability::Insufficient
    } else if n < 4.0 * minimum {
        Reliability::Low
    } else {
        Reliability::Good
    }
}

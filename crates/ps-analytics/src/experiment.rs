//! Experiment lab: compare two conditions (A/B) on a metric, with the
//! uncertainty of the comparison.
//!
//! Version `0.1`. Pure and deterministic: the resampling methods take a seed
//! and use [`Rng`] (SplitMix64), so the same inputs give the same answer on
//! every machine; transcendental functions go through `ps_types::DetMath`.
//! Formulas and when to use which test: `docs/statistics.md`, section
//! « Laboratoire d'expériences ».
//!
//! - [`welch`]: difference of means, unequal variances (Welch–Satterthwaite).
//! - [`bootstrap_diff`]: percentile interval of the difference of means.
//! - [`permutation_test`]: distribution-free p-value of that difference.
//! - [`beta_binomial`]: Bayesian probability that B's success rate beats A's.
//! - [`abba`]: within-subject design A, B, B, A, which cancels a linear drift
//!   (warm-up, fatigue) between the four blocks.
//!
//! No result here has been calibrated on human matches yet: every function
//! is checked on closed-form cases (`tests/formulas.rs`), not on real data.

use crate::inference::{Interval, IntervalMethod};
use ps_types::DetMath;
use serde::{Deserialize, Serialize};

pub const VERSION: &str = "0.1";

/// Deterministic generator (SplitMix64): the same seed gives the same draws
/// on every platform.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform index in `0..n` (`n > 0`), by multiply-shift.
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next_u64() as u128 * n as u128) >> 64) as usize
    }

    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

/// Arm of an A/B experiment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Arm {
    A,
    B,
}

/// Balanced random assignment of `n` subjects (or sessions): `n / 2` in A,
/// the rest in B, in a seeded random order.
pub fn assign(n: usize, seed: u64) -> Vec<Arm> {
    let mut v: Vec<Arm> = (0..n)
        .map(|i| if i < n / 2 { Arm::A } else { Arm::B })
        .collect();
    Rng::new(seed).shuffle(&mut v);
    v
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

/// Unbiased sample variance; `None` under two values.
fn variance(v: &[f64]) -> Option<f64> {
    if v.len() < 2 {
        return None;
    }
    let m = mean(v);
    Some(v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (v.len() - 1) as f64)
}

// ------------------------------------------------------------- special functions

/// ln Γ(x), x > 0 (Lanczos, g = 7, 9 terms: relative error under 1e-13).
pub fn ln_gamma(x: f64) -> f64 {
    const G: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        // Reflection: Γ(x)Γ(1 − x) = π / sin(πx).
        let pi = std::f64::consts::PI;
        return (pi / (pi * x).det_sin()).det_ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = G[0];
    let t = x + 7.5;
    for (i, g) in G.iter().enumerate().skip(1) {
        a += g / (x + i as f64);
    }
    0.5 * (2.0 * std::f64::consts::PI).det_ln() + (x + 0.5) * t.det_ln() - t + a.det_ln()
}

fn ln_beta(a: f64, b: f64) -> f64 {
    ln_gamma(a) + ln_gamma(b) - ln_gamma(a + b)
}

/// Continued fraction of the incomplete beta function (modified Lentz).
fn beta_cf(a: f64, b: f64, x: f64) -> f64 {
    const TINY: f64 = 1e-300;
    let (qab, qap, qam) = (a + b, a + 1.0, a - 1.0);
    let mut c = 1.0;
    let mut d = 1.0 - qab * x / qap;
    if d.abs() < TINY {
        d = TINY;
    }
    d = 1.0 / d;
    let mut h = d;
    for m in 1..=300 {
        let m = m as f64;
        let m2 = 2.0 * m;
        let aa = m * (b - m) * x / ((qam + m2) * (a + m2));
        d = 1.0 + aa * d;
        d = if d.abs() < TINY { TINY } else { d };
        c = 1.0 + aa / c;
        c = if c.abs() < TINY { TINY } else { c };
        d = 1.0 / d;
        h *= d * c;
        let aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2));
        d = 1.0 + aa * d;
        d = if d.abs() < TINY { TINY } else { d };
        c = 1.0 + aa / c;
        c = if c.abs() < TINY { TINY } else { c };
        d = 1.0 / d;
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < 1e-15 {
            break;
        }
    }
    h
}

/// Regularized incomplete beta function I_x(a, b), a, b > 0, x in 0–1.
pub fn inc_beta(x: f64, a: f64, b: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let front = (a * x.det_ln() + b * (1.0 - x).det_ln() - ln_beta(a, b)).det_exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        front * beta_cf(a, b, x) / a
    } else {
        1.0 - front * beta_cf(b, a, 1.0 - x) / b
    }
}

/// Two-sided p-value of Student's t with `df` degrees of freedom.
pub fn student_p(t: f64, df: f64) -> f64 {
    inc_beta(df / (df + t * t), df / 2.0, 0.5)
}

/// Quantile of |t| for a two-sided level (0.95 → t such that P(|T| > t) =
/// 0.05), by bisection on [`student_p`].
pub fn student_quantile(level: f64, df: f64) -> f64 {
    let alpha = 1.0 - level;
    let (mut lo, mut hi) = (0.0, 1.0);
    while student_p(hi, df) > alpha {
        hi *= 2.0;
    }
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if student_p(mid, df) > alpha {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

// ---------------------------------------------------------------------- tests

/// Welch's test of mean(B) − mean(A).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Welch {
    pub n_a: usize,
    pub n_b: usize,
    pub diff: f64,
    pub se: f64,
    pub df: f64,
    pub t: f64,
    pub p: f64,
    pub interval: Interval,
}

/// `None` under two observations per arm or when both arms are constant.
pub fn welch(a: &[f64], b: &[f64], level: f64) -> Option<Welch> {
    let (va, vb) = (variance(a)?, variance(b)?);
    let (na, nb) = (a.len() as f64, b.len() as f64);
    let (sa, sb) = (va / na, vb / nb);
    let se2 = sa + sb;
    if se2 <= 0.0 {
        return None;
    }
    let se = se2.sqrt();
    let df = se2 * se2 / (sa * sa / (na - 1.0) + sb * sb / (nb - 1.0));
    let diff = mean(b) - mean(a);
    let t = diff / se;
    let q = student_quantile(level, df);
    Some(Welch {
        n_a: a.len(),
        n_b: b.len(),
        diff,
        se,
        df,
        t,
        p: student_p(t, df),
        interval: Interval {
            lo: diff - q * se,
            hi: diff + q * se,
            method: IntervalMethod::StudentT,
        },
    })
}

/// Percentile bootstrap interval of mean(B) − mean(A): `resamples` draws with
/// replacement inside each arm. `None` if an arm is empty or `resamples < 100`.
pub fn bootstrap_diff(
    a: &[f64],
    b: &[f64],
    resamples: usize,
    level: f64,
    seed: u64,
) -> Option<Interval> {
    if a.is_empty() || b.is_empty() || resamples < 100 {
        return None;
    }
    let mut rng = Rng::new(seed);
    let mut draw =
        |v: &[f64]| (0..v.len()).map(|_| v[rng.below(v.len())]).sum::<f64>() / v.len() as f64;
    let mut diffs: Vec<f64> = (0..resamples).map(|_| -draw(a) + draw(b)).collect();
    diffs.sort_by(f64::total_cmp);
    let tail = (1.0 - level) / 2.0;
    let at = |q: f64| diffs[((q * resamples as f64).floor() as usize).min(resamples - 1)];
    Some(Interval {
        lo: at(tail),
        hi: at(1.0 - tail),
        method: IntervalMethod::Bootstrap,
    })
}

/// Two-sided permutation p-value of |mean(B) − mean(A)|, `(c + 1) / (R + 1)`
/// with `c` the relabellings at least as extreme out of `R`. `None` if an arm
/// is empty or `rounds < 100`.
pub fn permutation_test(a: &[f64], b: &[f64], rounds: usize, seed: u64) -> Option<f64> {
    if a.is_empty() || b.is_empty() || rounds < 100 {
        return None;
    }
    let observed = (mean(b) - mean(a)).abs();
    let mut pool: Vec<f64> = a.iter().chain(b).copied().collect();
    let mut rng = Rng::new(seed);
    let mut extreme = 0usize;
    for _ in 0..rounds {
        rng.shuffle(&mut pool);
        let (pa, pb) = pool.split_at(a.len());
        if (mean(pb) - mean(pa)).abs() >= observed - 1e-12 * observed.max(1.0) {
            extreme += 1;
        }
    }
    Some((extreme + 1) as f64 / (rounds + 1) as f64)
}

/// Beta–Binomial comparison of two success rates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BetaBinomial {
    /// Posterior means of A and B.
    pub mean_a: f64,
    pub mean_b: f64,
    /// P(p_B > p_A) under the posteriors.
    pub p_b_better: f64,
}

/// `k` successes out of `n` per arm, prior Beta(α, β) for both. Exact sum
/// (Miller 2015): needs an integer posterior α for B, so `prior.0` must be an
/// integer (Beta(1, 1) is the uniform prior). `None` otherwise, or if k > n.
pub fn beta_binomial(
    ka: u32,
    na: u32,
    kb: u32,
    nb: u32,
    prior: (f64, f64),
) -> Option<BetaBinomial> {
    let (a0, b0) = prior;
    if ka > na || kb > nb || a0 <= 0.0 || b0 <= 0.0 || a0.fract() != 0.0 {
        return None;
    }
    let (aa, ba) = (a0 + ka as f64, b0 + (na - ka) as f64);
    let (ab, bb) = (a0 + kb as f64, b0 + (nb - kb) as f64);
    let lb_a = ln_beta(aa, ba);
    let mut p = 0.0;
    for i in 0..ab as u64 {
        let i = i as f64;
        p += (ln_beta(aa + i, ba + bb) - (bb + i).det_ln() - ln_beta(1.0 + i, bb) - lb_a).det_exp();
    }
    Some(BetaBinomial {
        mean_a: aa / (aa + ba),
        mean_b: ab / (ab + bb),
        p_b_better: p.clamp(0.0, 1.0),
    })
}

/// Within-subject ABBA design: each subject plays four blocks in the order
/// A, B, B, A. With a linear drift δ per block (warm-up, fatigue), the
/// subject's effect `((B₁ + B₂) − (A₁ + A₂)) / 2` is free of δ, and
/// `(A₂ − A₁) / 3` estimates δ.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Abba {
    pub subjects: usize,
    /// Mean effect of B over A.
    pub effect: f64,
    /// Mean drift per block.
    pub drift: f64,
    /// One-sample t on the subjects' effects; `None` under two subjects or
    /// when every subject has the same effect.
    pub t: Option<f64>,
    pub p: Option<f64>,
    pub interval: Option<Interval>,
}

/// `blocks[i]` = subject i's metric in the blocks A₁, B₁, B₂, A₂. `None`
/// without subjects.
pub fn abba(blocks: &[[f64; 4]], level: f64) -> Option<Abba> {
    if blocks.is_empty() {
        return None;
    }
    let effects: Vec<f64> = blocks
        .iter()
        .map(|x| (x[1] + x[2] - x[0] - x[3]) / 2.0)
        .collect();
    let drifts: Vec<f64> = blocks.iter().map(|x| (x[3] - x[0]) / 3.0).collect();
    let effect = mean(&effects);
    let test = variance(&effects).filter(|v| *v > 0.0).map(|v| {
        let df = (effects.len() - 1) as f64;
        let se = (v / effects.len() as f64).sqrt();
        let t = effect / se;
        let q = student_quantile(level, df);
        (t, student_p(t, df), effect - q * se, effect + q * se)
    });
    Some(Abba {
        subjects: blocks.len(),
        effect,
        drift: mean(&drifts),
        t: test.map(|t| t.0),
        p: test.map(|t| t.1),
        interval: test.map(|t| Interval {
            lo: t.2,
            hi: t.3,
            method: IntervalMethod::StudentT,
        }),
    })
}

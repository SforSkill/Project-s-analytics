//! Project S Lab: personal experiments (sensitivity, crosshair, resolution,
//! configuration, routine) planned and analysed with the tools of
//! [`crate::experiment`].
//!
//! Version `1.0`. A plan fixes the design before any data: A/B with
//! randomised sessions, ABBA blocks, or randomised blocks of both
//! conditions. Each session has a condition and a washout flag; sessions in
//! washout (the first sessions after a switch) are played but excluded from
//! the analysis. The analysis reports the effect of B over A, its 95 %
//! interval, the p-value, Hedges' g and, for proportions, a Bayesian
//! posterior. Outcomes come from the Academy or training only; competitive
//! matches are never a lab session (`docs/lab.md`).

use crate::experiment::{Arm, Rng, abba, beta_binomial, bootstrap_diff, welch};
use crate::inference::Interval;
use crate::progress::hedges_g;
use serde::{Deserialize, Serialize};

pub const VERSION: &str = "1.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Design {
    /// Sessions assigned to A or B in a seeded random balanced order.
    AbRandom,
    /// Blocks A, B, B, A (each block = `sessions_per_block` sessions).
    Abba,
    /// Blocks of one A and one B in a random order within each block.
    RandomisedBlocks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Factor {
    Sensitivity,
    Crosshair,
    Resolution,
    Configuration,
    Routine,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub factor: Factor,
    pub design: Design,
    /// Human-readable conditions (e.g. "0.9 @ 800 dpi").
    pub a: String,
    pub b: String,
    /// Outcome: an Academy exercise metric (e.g. `academy.flick.hits_per_min`).
    pub outcome: String,
    pub proportion: bool,
    pub sessions: usize,
    pub sessions_per_block: usize,
    /// Sessions excluded after each switch of condition.
    pub washout: usize,
    pub seed: u64,
    pub created_unix: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub index: usize,
    pub arm: Arm,
    /// Block number (ABBA, randomised blocks); 0 for A/B.
    pub block: usize,
    pub washout: bool,
}

/// The session schedule of a plan.
pub fn schedule(p: &Plan) -> Result<Vec<Slot>, String> {
    if p.sessions < 4 {
        return Err("au moins 4 sessions".into());
    }
    let per = p.sessions_per_block.max(1);
    let arms: Vec<(Arm, usize)> = match p.design {
        Design::AbRandom => crate::experiment::assign(p.sessions, p.seed)
            .into_iter()
            .map(|a| (a, 0))
            .collect(),
        Design::Abba => {
            if !p.sessions.is_multiple_of(4 * per) {
                return Err(format!("ABBA : un multiple de {} sessions", 4 * per));
            }
            (0..p.sessions)
                .map(|i| {
                    let block = i / per;
                    let arm = match block % 4 {
                        0 | 3 => Arm::A,
                        _ => Arm::B,
                    };
                    (arm, block / 4)
                })
                .collect()
        }
        Design::RandomisedBlocks => {
            if !p.sessions.is_multiple_of(2 * per) {
                return Err(format!("blocs : un multiple de {} sessions", 2 * per));
            }
            let mut rng = Rng::new(p.seed);
            let mut v = Vec::new();
            for b in 0..p.sessions / (2 * per) {
                let first = if rng.below(2) == 0 { Arm::A } else { Arm::B };
                let second = if first == Arm::A { Arm::B } else { Arm::A };
                v.extend(std::iter::repeat_n((first, b), per));
                v.extend(std::iter::repeat_n((second, b), per));
            }
            v
        }
    };
    // Washout: the first `washout` sessions of every run that starts with a
    // switch of condition (the very first run has nothing to wash out).
    let mut prev: Option<Arm> = None;
    let mut run_pos = 0usize;
    let mut after_switch = false;
    Ok(arms
        .into_iter()
        .enumerate()
        .map(|(index, (arm, block))| {
            if prev == Some(arm) {
                run_pos += 1;
            } else {
                after_switch = prev.is_some();
                run_pos = 0;
            }
            prev = Some(arm);
            Slot {
                index,
                arm,
                block,
                washout: after_switch && run_pos < p.washout,
            }
        })
        .collect())
}

/// One completed session: its outcome (a rate or a mean), and for
/// proportions the counts behind it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub index: usize,
    pub value: f64,
    pub successes: Option<u32>,
    pub trials: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub version: String,
    pub plan: String,
    pub used: usize,
    pub excluded_washout: usize,
    pub missing: usize,
    pub mean_a: Option<f64>,
    pub mean_b: Option<f64>,
    /// B − A.
    pub effect: Option<f64>,
    pub interval: Option<Interval>,
    pub p: Option<f64>,
    pub hedges_g: Option<f64>,
    pub bootstrap: Option<Interval>,
    /// Proportions: P(rate B > rate A) under uniform priors.
    pub p_b_better: Option<f64>,
    /// ABBA: drift per block (warm-up or fatigue).
    pub drift: Option<f64>,
    /// Plain-language reading, from the numbers only.
    pub verdict: Verdict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Fewer than two usable sessions in an arm.
    NotEnoughData,
    /// The interval contains 0.
    Inconclusive,
    BBetter,
    ABetter,
}

pub fn analyse(p: &Plan, slots: &[Slot], obs: &[Observation]) -> Analysis {
    let mut a = Vec::new();
    let mut b = Vec::new();
    let (mut sa, mut ta, mut sb, mut tb) = (0u32, 0u32, 0u32, 0u32);
    let mut excluded = 0;
    let mut missing = 0;
    for s in slots {
        let Some(o) = obs.iter().find(|o| o.index == s.index) else {
            missing += 1;
            continue;
        };
        if s.washout {
            excluded += 1;
            continue;
        }
        let (v, sx, tx) = match s.arm {
            Arm::A => (&mut a, &mut sa, &mut ta),
            Arm::B => (&mut b, &mut sb, &mut tb),
        };
        v.push(o.value);
        *sx += o.successes.unwrap_or(0);
        *tx += o.trials.unwrap_or(0);
    }
    let mean = |v: &[f64]| (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64);
    let w = welch(&a, &b, 0.95);
    let (mut effect, mut interval, mut pval) =
        (w.map(|w| w.diff), w.map(|w| w.interval), w.map(|w| w.p));
    let mut drift = None;
    if p.design == Design::Abba {
        // Per block-group means A₁ B₁ B₂ A₂ → within-subject ABBA analysis.
        let per = p.sessions_per_block.max(1);
        let groups = slots.iter().map(|s| s.block).max().map_or(0, |m| m + 1);
        let blocks: Vec<[f64; 4]> = (0..groups)
            .filter_map(|g| {
                let mut out = [0.0; 4];
                for (k, item) in out.iter_mut().enumerate() {
                    let vals: Vec<f64> = slots
                        .iter()
                        .filter(|s| s.block == g && (s.index / per) % 4 == k && !s.washout)
                        .filter_map(|s| obs.iter().find(|o| o.index == s.index).map(|o| o.value))
                        .collect();
                    *item = mean(&vals)?;
                }
                Some(out)
            })
            .collect();
        if let Some(r) = abba(&blocks, 0.95)
            && r.subjects >= 2
        {
            effect = Some(r.effect);
            interval = r.interval;
            pval = r.p;
            drift = Some(r.drift);
        }
    }
    let p_b_better = (p.proportion && ta > 0 && tb > 0)
        .then(|| beta_binomial(sa, ta, sb, tb, (1.0, 1.0)).map(|r| r.p_b_better))
        .flatten();
    let verdict = if a.len() < 2 || b.len() < 2 {
        Verdict::NotEnoughData
    } else {
        match interval {
            Some(iv) if iv.lo > 0.0 => Verdict::BBetter,
            Some(iv) if iv.hi < 0.0 => Verdict::ABetter,
            _ => Verdict::Inconclusive,
        }
    };
    Analysis {
        version: VERSION.into(),
        plan: p.id.clone(),
        used: a.len() + b.len(),
        excluded_washout: excluded,
        missing,
        mean_a: mean(&a),
        mean_b: mean(&b),
        effect,
        interval,
        p: pval,
        hedges_g: hedges_g(&a, &b),
        bootstrap: bootstrap_diff(&a, &b, 2000, 0.95, p.seed),
        p_b_better,
        drift,
        verdict,
    }
}

/// One finished experiment, kept in the player's history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub plan: Plan,
    pub analysis: Analysis,
    pub finished_unix: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(design: Design, sessions: usize, per: usize, washout: usize) -> Plan {
        Plan {
            id: "e1".into(),
            factor: Factor::Sensitivity,
            design,
            a: "1.0".into(),
            b: "0.8".into(),
            outcome: "academy.flick.hits".into(),
            proportion: false,
            sessions,
            sessions_per_block: per,
            washout,
            seed: 7,
            created_unix: 0,
        }
    }

    #[test]
    fn schedules_are_balanced_and_mark_washout() {
        let s = schedule(&plan(Design::AbRandom, 10, 1, 0)).unwrap();
        assert_eq!(s.iter().filter(|x| x.arm == Arm::A).count(), 5);
        assert!(s.iter().all(|x| !x.washout));
        let s = schedule(&plan(Design::Abba, 8, 2, 1)).unwrap();
        let arms: Vec<Arm> = s.iter().map(|x| x.arm).collect();
        use Arm::*;
        assert_eq!(arms, vec![A, A, B, B, B, B, A, A]);
        // Washout: the first session after each switch (indices 2 and 6).
        let w: Vec<usize> = s.iter().filter(|x| x.washout).map(|x| x.index).collect();
        assert_eq!(w, vec![2, 6]);
        assert!(schedule(&plan(Design::Abba, 6, 2, 0)).is_err());
        let s = schedule(&plan(Design::RandomisedBlocks, 8, 1, 0)).unwrap();
        for b in 0..4 {
            let blk: Vec<Arm> = s.iter().filter(|x| x.block == b).map(|x| x.arm).collect();
            assert!(blk.contains(&A) && blk.contains(&B));
        }
        assert_eq!(
            schedule(&plan(Design::AbRandom, 10, 1, 0)).unwrap(),
            schedule(&plan(Design::AbRandom, 10, 1, 0)).unwrap()
        );
    }

    #[test]
    fn analysis_reports_effect_uncertainty_and_excludes_washout() {
        let p = plan(Design::AbRandom, 12, 1, 0);
        let s = schedule(&p).unwrap();
        let obs: Vec<Observation> = s
            .iter()
            .map(|x| Observation {
                index: x.index,
                value: if x.arm == Arm::B { 30.0 } else { 25.0 } + (x.index % 3) as f64,
                successes: None,
                trials: None,
            })
            .collect();
        let r = analyse(&p, &s, &obs);
        assert_eq!(r.verdict, Verdict::BBetter);
        assert!((r.effect.unwrap() - 5.0).abs() < 1.5);
        assert!(r.hedges_g.unwrap() > 1.0 && r.bootstrap.is_some());
        let r = analyse(&p, &s, &obs[..3]);
        assert_eq!(r.verdict, Verdict::NotEnoughData);
        assert_eq!(r.missing, 9);
    }

    #[test]
    fn abba_removes_a_linear_drift() {
        // Warm-up drift of +2 per block, true effect of B = +1.
        let p = plan(Design::Abba, 16, 2, 0);
        let s = schedule(&p).unwrap();
        let obs: Vec<Observation> = s
            .iter()
            .map(|x| {
                let block = x.index / 2;
                Observation {
                    index: x.index,
                    value: 2.0 * block as f64
                        + if x.arm == Arm::B { 1.0 } else { 0.0 }
                        + (x.index % 2) as f64 * 0.1,
                    successes: None,
                    trials: None,
                }
            })
            .collect();
        let r = analyse(&p, &s, &obs);
        assert!((r.effect.unwrap() - 1.0).abs() < 1e-6, "{:?}", r.effect);
        assert!((r.drift.unwrap() - 2.0).abs() < 1e-6);
    }
}

//! Skill Tree: skills unlocked by measured play, each with prerequisites.
//!
//! Version `0.1`. The tree itself (skills, criteria, thresholds) is content,
//! given by the caller: this module only checks that it is well formed and
//! evaluates it on measurements (metric id → value and sample, e.g. from the
//! registry sums or [`crate::dna::DnaCounts::values`]). A criterion with too
//! small a sample is « not enough data », never failed. No threshold has been
//! calibrated on human matches yet (`docs/statistics.md`, « Arbre de
//! compétences »).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const VERSION: &str = "0.1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Criterion {
    pub metric: String,
    /// Inclusive bounds on the value; at least one is given.
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Sample needed before the criterion is judged.
    pub min_sample: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    pub id: String,
    pub requires: Vec<String>,
    pub criteria: Vec<Criterion>,
}

/// A measured metric: value (`None` without denominator) and sample.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    pub value: Option<f64>,
    pub sample: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// A prerequisite is not mastered.
    Locked,
    /// Prerequisites mastered, some criterion not met.
    Available,
    /// Prerequisites mastered, no criterion failed, but some lacks data.
    NotEnoughData,
    Mastered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CriterionStatus {
    Met,
    NotMet,
    NotEnoughData,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillState {
    pub id: String,
    pub status: Status,
    pub criteria: Vec<CriterionStatus>,
}

/// Checks the tree: unique ids, known prerequisites, no cycle, bounded
/// criteria. Returns the skills in an order where prerequisites come first.
pub fn check(tree: &[Skill]) -> Result<Vec<usize>, String> {
    let mut index = BTreeMap::new();
    for (i, s) in tree.iter().enumerate() {
        if index.insert(s.id.as_str(), i).is_some() {
            return Err(format!("compétence en double « {} »", s.id));
        }
        for c in &s.criteria {
            let finite = |b: Option<f64>| b.is_none_or(f64::is_finite);
            if (c.min.is_none() && c.max.is_none()) || !finite(c.min) || !finite(c.max) {
                return Err(format!("critère sans borne valide dans « {} »", s.id));
            }
        }
    }
    for s in tree {
        if let Some(r) = s.requires.iter().find(|r| !index.contains_key(r.as_str())) {
            return Err(format!("« {} » requiert « {r} », inconnue", s.id));
        }
    }
    // Kahn, smallest index first: deterministic order.
    let mut indegree: Vec<usize> = tree.iter().map(|s| s.requires.len()).collect();
    let mut ready: BTreeSet<usize> = (0..tree.len()).filter(|&i| indegree[i] == 0).collect();
    let mut order = Vec::with_capacity(tree.len());
    while let Some(i) = ready.pop_first() {
        order.push(i);
        for (j, s) in tree.iter().enumerate() {
            let n = s.requires.iter().filter(|r| **r == tree[i].id).count();
            if n > 0 {
                indegree[j] -= n;
                if indegree[j] == 0 {
                    ready.insert(j);
                }
            }
        }
    }
    if order.len() != tree.len() {
        return Err("cycle dans les prérequis".into());
    }
    Ok(order)
}

fn judge(c: &Criterion, m: Option<&Measure>) -> CriterionStatus {
    match m {
        Some(Measure {
            value: Some(v),
            sample,
        }) if *sample >= c.min_sample => {
            let ok = c.min.is_none_or(|lo| *v >= lo) && c.max.is_none_or(|hi| *v <= hi);
            if ok {
                CriterionStatus::Met
            } else {
                CriterionStatus::NotMet
            }
        }
        _ => CriterionStatus::NotEnoughData,
    }
}

/// States of every skill, in the order of `tree`.
pub fn evaluate(
    tree: &[Skill],
    measures: &BTreeMap<String, Measure>,
) -> Result<Vec<SkillState>, String> {
    let order = check(tree)?;
    let mut states: Vec<Option<SkillState>> = vec![None; tree.len()];
    let mut mastered = BTreeSet::new();
    for i in order {
        let s = &tree[i];
        let criteria: Vec<CriterionStatus> = s
            .criteria
            .iter()
            .map(|c| judge(c, measures.get(&c.metric)))
            .collect();
        let status = if !s.requires.iter().all(|r| mastered.contains(r.as_str())) {
            Status::Locked
        } else if criteria.contains(&CriterionStatus::NotMet) {
            Status::Available
        } else if criteria.contains(&CriterionStatus::NotEnoughData) {
            Status::NotEnoughData
        } else {
            Status::Mastered
        };
        if status == Status::Mastered {
            mastered.insert(s.id.as_str());
        }
        states[i] = Some(SkillState {
            id: s.id.clone(),
            status,
            criteria,
        });
    }
    Ok(states.into_iter().flatten().collect())
}

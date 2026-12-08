//! Skill Tree v1: mechanical, tactical and collective skills measured from
//! matches, each with a mastery level, its uncertainty, its history, its
//! prerequisites, the exercises that train it and the replay moments that
//! show it.
//!
//! Version `1.0`. The tree is content (`data/skill-tree.json`, checked by
//! [`load`]). A skill's level is read from registry metrics: each metric has
//! five ordered thresholds (levels 1–5); the level of a metric is the number of
//! thresholds its value passes. The skill level is the lowest level among its
//! metrics (a skill is as strong as its weakest part). Uncertainty comes from
//! the 95 % interval of each metric: `level_low`/`level_high` are the levels of
//! the interval bounds. A metric without enough sample gives **no level**
//! (`None`), never a zero, and a skill without data is « not measured ». There
//! is no experience point: nothing is earned by playing time. Thresholds are
//! reasoned, not calibrated on human matches (`docs/skill-tree.md`).

use crate::inference::Interval;
use crate::scores::Better;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const VERSION: &str = "1.0";
pub const LEVELS: usize = 5;

/// The tree shipped with the analysis.
pub const TREE_JSON: &str = include_str!("../data/skill-tree.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Mechanical,
    Tactical,
    Collective,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricLevels {
    pub metric: String,
    pub better: Better,
    /// Five thresholds, ordered from level 1 to level 5 in the metric's
    /// direction (increasing for `higher`, decreasing for `lower`).
    pub thresholds: [f64; LEVELS],
    /// Sample (registry denominator) under which the metric is not judged.
    pub min_sample: f64,
}

impl MetricLevels {
    pub fn level_of(&self, v: f64) -> u8 {
        self.thresholds
            .iter()
            .filter(|t| match self.better {
                Better::Higher => v >= **t,
                Better::Lower => v <= **t,
            })
            .count() as u8
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillDef {
    pub id: String,
    pub category: Category,
    pub requires: Vec<String>,
    pub metrics: Vec<MetricLevels>,
    /// Academy exercises and scenario templates that train the skill.
    pub exercises: Vec<String>,
    /// Death causes and role evidence whose moments illustrate the skill.
    pub replay_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tree {
    pub version: String,
    pub skills: Vec<SkillDef>,
}

/// Parses and checks a tree: unique ids, known prerequisites, no cycle,
/// ordered thresholds, at least one metric per skill.
pub fn load(json: &str) -> Result<Tree, String> {
    let t: Tree = serde_json::from_str(json).map_err(|e| format!("arbre : {e}"))?;
    let ids: BTreeSet<&str> = t.skills.iter().map(|s| s.id.as_str()).collect();
    if ids.len() != t.skills.len() {
        return Err("arbre : identifiant en double".into());
    }
    for s in &t.skills {
        if s.metrics.is_empty() {
            return Err(format!("{} : aucune métrique", s.id));
        }
        for r in &s.requires {
            if !ids.contains(r.as_str()) {
                return Err(format!("{} : prérequis inconnu {r}", s.id));
            }
        }
        for m in &s.metrics {
            let ok = m.thresholds.windows(2).all(|w| match m.better {
                Better::Higher => w[0] < w[1],
                Better::Lower => w[0] > w[1],
            });
            if !ok {
                return Err(format!("{} / {} : seuils non ordonnés", s.id, m.metric));
            }
        }
    }
    order(&t)?;
    Ok(t)
}

/// Skills in an order where prerequisites come first; `Err` on a cycle.
pub fn order(t: &Tree) -> Result<Vec<usize>, String> {
    let idx: BTreeMap<&str, usize> = t
        .skills
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.as_str(), i))
        .collect();
    let mut state = vec![0u8; t.skills.len()];
    let mut out = Vec::new();
    fn visit(
        i: usize,
        t: &Tree,
        idx: &BTreeMap<&str, usize>,
        st: &mut [u8],
        out: &mut Vec<usize>,
    ) -> Result<(), String> {
        match st[i] {
            2 => return Ok(()),
            1 => return Err(format!("arbre : cycle par {}", t.skills[i].id)),
            _ => {}
        }
        st[i] = 1;
        for r in &t.skills[i].requires {
            visit(idx[r.as_str()], t, idx, st, out)?;
        }
        st[i] = 2;
        out.push(i);
        Ok(())
    }
    for i in 0..t.skills.len() {
        visit(i, t, &idx, &mut state, &mut out)?;
    }
    Ok(out)
}

/// A measured metric: value, sample and 95 % interval when known.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    pub value: f64,
    pub sample: f64,
    pub interval: Option<Interval>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricState {
    pub metric: String,
    pub value: Option<f64>,
    pub sample: f64,
    pub level: Option<u8>,
    pub level_low: Option<u8>,
    pub level_high: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    /// No metric measured.
    None,
    /// Some metrics measured, or intervals spanning two levels or more.
    Low,
    /// Every metric measured; intervals span at most one level.
    Medium,
    /// Every metric measured; the interval stays within the level.
    High,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillState {
    pub id: String,
    pub category: Category,
    /// Lowest metric level; `None` = not measured (never 0 for no data).
    pub level: Option<u8>,
    pub level_low: Option<u8>,
    pub level_high: Option<u8>,
    pub confidence: Confidence,
    /// A prerequisite is below level 1 or not measured.
    pub locked: bool,
    pub metrics: Vec<MetricState>,
    pub exercises: Vec<String>,
    pub replay_tags: Vec<String>,
}

pub fn evaluate(t: &Tree, m: &BTreeMap<String, Measured>) -> Vec<SkillState> {
    let order = order(t).unwrap_or_default();
    let mut out: Vec<Option<SkillState>> = vec![None; t.skills.len()];
    for i in order {
        let s = &t.skills[i];
        let metrics: Vec<MetricState> = s
            .metrics
            .iter()
            .map(|ml| {
                let x = m.get(&ml.metric).filter(|x| x.sample >= ml.min_sample);
                let (lo, hi) = x
                    .and_then(|x| x.interval)
                    .map(|iv| {
                        let (a, b) = (ml.level_of(iv.lo), ml.level_of(iv.hi));
                        (Some(a.min(b)), Some(a.max(b)))
                    })
                    .unwrap_or((None, None));
                MetricState {
                    metric: ml.metric.clone(),
                    value: x.map(|x| x.value),
                    sample: m.get(&ml.metric).map_or(0.0, |x| x.sample),
                    level: x.map(|x| ml.level_of(x.value)),
                    level_low: lo,
                    level_high: hi,
                }
            })
            .collect();
        let measured: Vec<&MetricState> = metrics.iter().filter(|x| x.level.is_some()).collect();
        let level = measured.iter().filter_map(|x| x.level).min();
        let level_low = measured
            .iter()
            .map(|x| x.level_low.or(x.level))
            .min()
            .flatten();
        let level_high = measured
            .iter()
            .map(|x| x.level_high.or(x.level))
            .min()
            .flatten();
        let spread = match (level_low, level_high) {
            (Some(a), Some(b)) => b - a,
            _ => u8::MAX,
        };
        let confidence = if measured.is_empty() {
            Confidence::None
        } else if measured.len() < metrics.len() || spread >= 2 {
            Confidence::Low
        } else if spread == 1 {
            Confidence::Medium
        } else {
            Confidence::High
        };
        let locked = s.requires.iter().any(|r| {
            let j = t.skills.iter().position(|x| &x.id == r).unwrap_or(0);
            out[j]
                .as_ref()
                .is_none_or(|st| st.level.is_none_or(|l| l == 0))
        });
        out[i] = Some(SkillState {
            id: s.id.clone(),
            category: s.category,
            level: if measured.len() == metrics.len() {
                level
            } else {
                None
            },
            level_low,
            level_high,
            confidence,
            locked,
            metrics,
            exercises: s.exercises.clone(),
            replay_tags: s.replay_tags.clone(),
        });
    }
    out.into_iter().flatten().collect()
}

/// One point of a skill's history (after the matches up to `unix`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryPoint {
    pub unix: u64,
    pub level: Option<u8>,
    pub level_low: Option<u8>,
    pub level_high: Option<u8>,
}

/// History of every skill from successive measurement snapshots (each
/// snapshot = the measures of a rolling window ending at `unix`).
pub fn history(
    t: &Tree,
    snapshots: &[(u64, BTreeMap<String, Measured>)],
) -> BTreeMap<String, Vec<HistoryPoint>> {
    let mut out: BTreeMap<String, Vec<HistoryPoint>> = BTreeMap::new();
    for (unix, m) in snapshots {
        for s in evaluate(t, m) {
            out.entry(s.id).or_default().push(HistoryPoint {
                unix: *unix,
                level: s.level,
                level_low: s.level_low,
                level_high: s.level_high,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inference::IntervalMethod;

    fn measured(v: f64, n: f64, lo: f64, hi: f64) -> Measured {
        Measured {
            value: v,
            sample: n,
            interval: Some(Interval {
                lo,
                hi,
                method: IntervalMethod::Wilson,
            }),
        }
    }

    #[test]
    fn shipped_tree_is_valid_and_covers_the_three_categories() {
        let t = load(TREE_JSON).unwrap();
        for c in [
            Category::Mechanical,
            Category::Tactical,
            Category::Collective,
        ] {
            assert!(
                t.skills.iter().filter(|s| s.category == c).count() >= 3,
                "{c:?}"
            );
        }
        assert!(
            t.skills
                .iter()
                .all(|s| !s.exercises.is_empty() && !s.replay_tags.is_empty())
        );
        // Every metric of the tree exists in the registry, in its direction.
        for s in &t.skills {
            for m in &s.metrics {
                let r = crate::registry::find(&m.metric)
                    .unwrap_or_else(|| panic!("{} : {} absent du registre", s.id, m.metric));
                let dir = serde_json::to_value(r.direction).unwrap();
                let want = if m.better == Better::Higher {
                    "higher_is_better"
                } else {
                    "lower_is_better"
                };
                assert_eq!(dir, want, "{} / {}", s.id, m.metric);
            }
        }
    }

    #[test]
    fn no_data_is_not_a_zero_and_uncertainty_is_reported() {
        let t = load(TREE_JSON).unwrap();
        let none = evaluate(&t, &BTreeMap::new());
        assert!(
            none.iter()
                .all(|s| s.level.is_none() && s.confidence == Confidence::None)
        );
        let ml = MetricLevels {
            metric: "aim.first_bullet_accuracy".into(),
            better: Better::Higher,
            thresholds: [0.1, 0.2, 0.3, 0.4, 0.5],
            min_sample: 50.0,
        };
        assert_eq!(ml.level_of(0.35), 3);
        assert_eq!(ml.level_of(0.05), 0);
        let tree = Tree {
            version: "t".into(),
            skills: vec![
                SkillDef {
                    id: "a".into(),
                    category: Category::Mechanical,
                    requires: vec![],
                    metrics: vec![ml.clone()],
                    exercises: vec!["x".into()],
                    replay_tags: vec!["aim".into()],
                },
                SkillDef {
                    id: "b".into(),
                    category: Category::Mechanical,
                    requires: vec!["a".into()],
                    metrics: vec![ml],
                    exercises: vec!["x".into()],
                    replay_tags: vec!["aim".into()],
                },
            ],
        };
        let m: BTreeMap<String, Measured> = [(
            "aim.first_bullet_accuracy".to_string(),
            measured(0.35, 200.0, 0.28, 0.42),
        )]
        .into_iter()
        .collect();
        let st = evaluate(&tree, &m);
        assert_eq!(st[0].level, Some(3));
        assert_eq!((st[0].level_low, st[0].level_high), (Some(2), Some(4)));
        assert_eq!(st[0].confidence, Confidence::Low);
        assert!(!st[1].locked);
        // Under the minimum sample: not judged, and the dependant is locked.
        let small: BTreeMap<String, Measured> = [(
            "aim.first_bullet_accuracy".to_string(),
            measured(0.9, 10.0, 0.5, 1.0),
        )]
        .into_iter()
        .collect();
        let st = evaluate(&tree, &small);
        assert_eq!(st[0].level, None);
        assert!(st[1].locked);
        let h = history(&tree, &[(1, small), (2, m)]);
        assert_eq!(
            h["a"].iter().map(|p| p.level).collect::<Vec<_>>(),
            vec![None, Some(3)]
        );
    }

    #[test]
    fn cycles_and_unordered_thresholds_are_refused() {
        let bad = r#"{"version":"t","skills":[
          {"id":"a","category":"tactical","requires":["b"],"metrics":[{"metric":"general.kast","better":"higher","thresholds":[1,2,3,4,5],"min_sample":1}],"exercises":["x"],"replay_tags":["y"]},
          {"id":"b","category":"tactical","requires":["a"],"metrics":[{"metric":"general.kast","better":"higher","thresholds":[1,2,3,4,5],"min_sample":1}],"exercises":["x"],"replay_tags":["y"]}]}"#;
        assert!(load(bad).unwrap_err().contains("cycle"));
        let bad = r#"{"version":"t","skills":[
          {"id":"a","category":"tactical","requires":[],"metrics":[{"metric":"general.kast","better":"higher","thresholds":[1,3,2,4,5],"min_sample":1}],"exercises":["x"],"replay_tags":["y"]}]}"#;
        assert!(load(bad).unwrap_err().contains("ordonnés"));
    }
}

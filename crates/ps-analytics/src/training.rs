//! Adaptive Training: spaced repetition of exercises, adaptive difficulty, a
//! curriculum from the Skill Tree, and the measured transfer of training to
//! real matches.
//!
//! Version `1.0`. Training results (scenario [`Attempt`]s from the game or the
//! Academy) and match statistics are kept apart: training never changes a
//! match statistic, and the transfer is measured on matches only, as a
//! difference-in-differences between the trained skill's metric and the
//! untrained ones over the same period (`docs/training.md`).

use crate::experiment::{Welch, welch};
use crate::scores::Better;
use crate::skilltree::{SkillState, Tree};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const VERSION: &str = "1.0";
const DAY: u64 = 86_400;

/// Spaced repetition state of one exercise (SM-2 family).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub exercise: String,
    pub repetitions: u32,
    /// Days until the next review.
    pub interval_days: f64,
    pub ease: f64,
    pub due_unix: u64,
    /// Adaptive difficulty, 0–1, passed to the scenario generator.
    pub difficulty: f64,
    /// Consecutive successes at the current difficulty (staircase).
    pub streak: u32,
    pub attempts: u32,
    pub successes: u32,
}

impl Card {
    pub fn new(exercise: &str, now: u64) -> Card {
        Card {
            exercise: exercise.into(),
            repetitions: 0,
            interval_days: 0.0,
            ease: 2.5,
            due_unix: now,
            difficulty: 0.3,
            streak: 0,
            attempts: 0,
            successes: 0,
        }
    }

    /// One review session: `quality` 0–5 from the attempts of the session
    /// (see [`quality`]).
    pub fn review(&mut self, quality: u8, now: u64) {
        let q = quality.min(5) as f64;
        if quality < 3 {
            self.repetitions = 0;
            self.interval_days = 1.0;
        } else {
            self.repetitions += 1;
            self.interval_days = match self.repetitions {
                1 => 1.0,
                2 => 6.0,
                _ => (self.interval_days * self.ease).round(),
            };
        }
        self.ease = (self.ease + 0.1 - (5.0 - q) * (0.08 + (5.0 - q) * 0.02)).max(1.3);
        self.due_unix = now + (self.interval_days * DAY as f64) as u64;
    }

    /// Adaptive difficulty: a 2-up / 1-down staircase (converges to about
    /// 71 % success, Levitt 1971), step [`STEP`].
    pub fn attempt(&mut self, success: bool) {
        self.attempts += 1;
        if success {
            self.successes += 1;
            self.streak += 1;
            if self.streak >= 2 {
                self.difficulty = (self.difficulty + STEP).min(1.0);
                self.streak = 0;
            }
        } else {
            self.streak = 0;
            self.difficulty = (self.difficulty - STEP).max(0.0);
        }
    }
}

pub const STEP: f64 = 0.05;

/// Review quality from a session's successes: 5 all, 4 ≥ 80 %, 3 ≥ 60 %,
/// 2 ≥ 40 %, 1 > 0, 0 none.
pub fn quality(successes: u32, attempts: u32) -> u8 {
    if attempts == 0 {
        return 0;
    }
    let r = successes as f64 / attempts as f64;
    match r {
        r if r >= 1.0 => 5,
        r if r >= 0.8 => 4,
        r if r >= 0.6 => 3,
        r if r >= 0.4 => 2,
        r if r > 0.0 => 1,
        _ => 0,
    }
}

/// Cards due at `now`, most overdue first.
pub fn due(cards: &[Card], now: u64) -> Vec<&Card> {
    let mut v: Vec<&Card> = cards.iter().filter(|c| c.due_unix <= now).collect();
    v.sort_by_key(|c| (c.due_unix, c.exercise.clone()));
    v
}

/// A step of the curriculum: a skill to train now, why, and its exercises.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub skill: String,
    pub reason: String,
    pub level: Option<u8>,
    pub exercises: Vec<String>,
}

/// Curriculum: unlocked skills in prerequisite order, weakest first; skills
/// not measured come after measured weak ones (measure them by playing), and
/// skills at the top level are left out.
pub fn curriculum(tree: &Tree, states: &[SkillState], max: usize) -> Vec<Step> {
    let order = crate::skilltree::order(tree).unwrap_or_default();
    let rank: BTreeMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(r, &i)| (tree.skills[i].id.as_str(), r))
        .collect();
    let mut v: Vec<&SkillState> = states
        .iter()
        .filter(|s| {
            !s.locked
                && s.level
                    .is_none_or(|l| (l as usize) < crate::skilltree::LEVELS)
        })
        .collect();
    v.sort_by_key(|s| {
        (
            s.level.unwrap_or(u8::MAX),
            rank.get(s.id.as_str()).copied().unwrap_or(0),
        )
    });
    v.into_iter()
        .take(max)
        .map(|s| Step {
            skill: s.id.clone(),
            reason: match s.level {
                Some(l) => format!("niveau {l} sur {}", crate::skilltree::LEVELS),
                None => "pas encore mesuré : jouer des matchs pour le mesurer".into(),
            },
            level: s.level,
            exercises: s.exercises.clone(),
        })
        .collect()
}

/// Transfer of training to matches for one trained metric: the change of
/// the metric between the matches before and after the training period,
/// minus the mean change of control metrics that were not trained, in units
/// of each metric's baseline standard deviation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transfer {
    pub metric: String,
    pub before_n: usize,
    pub after_n: usize,
    /// Standardised change of the trained metric (positive = better).
    pub trained_change: f64,
    /// Mean standardised change of the control metrics.
    pub control_change: f64,
    pub transfer: f64,
    pub test: Option<Welch>,
    /// Matches on both sides and a significant test: a measured transfer.
    /// Otherwise the site says « not measured yet », never « no effect ».
    pub measured: bool,
}

pub const TRANSFER_MIN_MATCHES: usize = 5;

/// `before`/`after`: per-match values (matches only, never training) of
/// each metric; `trained` with its direction, `controls` likewise.
pub fn transfer(
    before: &BTreeMap<String, Vec<f64>>,
    after: &BTreeMap<String, Vec<f64>>,
    trained: (&str, Better),
    controls: &[(&str, Better)],
) -> Option<Transfer> {
    let z = |m: &str, b: Better| -> Option<(f64, Option<Welch>)> {
        let (x, y) = (before.get(m)?, after.get(m)?);
        if x.len() < 2 || y.is_empty() {
            return None;
        }
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let mx = mean(x);
        let sd = (x.iter().map(|v| (v - mx).powi(2)).sum::<f64>() / (x.len() - 1) as f64).sqrt();
        if sd <= 0.0 {
            return None;
        }
        let sign = if b == Better::Higher { 1.0 } else { -1.0 };
        Some((sign * (mean(y) - mx) / sd, welch(x, y, 0.95)))
    };
    let (tc, test) = z(trained.0, trained.1)?;
    let ctrl: Vec<f64> = controls
        .iter()
        .filter_map(|(m, b)| z(m, *b).map(|v| v.0))
        .collect();
    let cc = if ctrl.is_empty() {
        0.0
    } else {
        ctrl.iter().sum::<f64>() / ctrl.len() as f64
    };
    let (bn, an) = (before[trained.0].len(), after[trained.0].len());
    Some(Transfer {
        metric: trained.0.into(),
        before_n: bn,
        after_n: an,
        trained_change: tc,
        control_change: cc,
        transfer: tc - cc,
        measured: bn >= TRANSFER_MIN_MATCHES
            && an >= TRANSFER_MIN_MATCHES
            && !ctrl.is_empty()
            && test.as_ref().is_some_and(|t| t.p < 0.05),
        test,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaced_repetition_grows_and_resets() {
        let mut c = Card::new("academy.flick", 0);
        c.review(5, 0);
        assert_eq!(c.interval_days, 1.0);
        c.review(4, DAY);
        assert_eq!(c.interval_days, 6.0);
        c.review(4, 7 * DAY);
        assert!(c.interval_days >= 14.0);
        let before = c.ease;
        c.review(1, 30 * DAY);
        assert_eq!((c.repetitions, c.interval_days), (0, 1.0));
        assert!(c.ease < before && c.ease >= 1.3);
        assert_eq!(due(&[c.clone()], 30 * DAY).len(), 0);
        assert_eq!(due(&[c], 31 * DAY).len(), 1);
        assert_eq!(
            (quality(0, 0), quality(4, 5), quality(5, 5), quality(1, 5)),
            (0, 4, 5, 1)
        );
    }

    #[test]
    fn staircase_tracks_about_seventy_percent() {
        // A player who succeeds when difficulty < their skill (0.6).
        let mut c = Card::new("x", 0);
        let mut r = crate::cluster::Rng::new(4);
        for _ in 0..2000 {
            let p = (1.0 / (1.0 + ((c.difficulty - 0.6) * 12.0).exp())).clamp(0.0, 1.0);
            c.attempt(r.f64() < p);
        }
        let rate = c.successes as f64 / c.attempts as f64;
        assert!((0.62..0.80).contains(&rate), "{rate}");
        assert!((0.5..0.75).contains(&c.difficulty), "{}", c.difficulty);
    }

    #[test]
    fn transfer_is_a_difference_in_differences() {
        let before: BTreeMap<String, Vec<f64>> = [
            (
                "aim.first_bullet_accuracy".to_string(),
                vec![0.30, 0.32, 0.28, 0.31, 0.29, 0.30],
            ),
            (
                "general.kast".to_string(),
                vec![0.6, 0.7, 0.65, 0.62, 0.68, 0.66],
            ),
        ]
        .into_iter()
        .collect();
        let after: BTreeMap<String, Vec<f64>> = [
            (
                "aim.first_bullet_accuracy".to_string(),
                vec![0.38, 0.40, 0.37, 0.39, 0.41, 0.38],
            ),
            (
                "general.kast".to_string(),
                vec![0.6, 0.7, 0.65, 0.62, 0.68, 0.66],
            ),
        ]
        .into_iter()
        .collect();
        let t = transfer(
            &before,
            &after,
            ("aim.first_bullet_accuracy", Better::Higher),
            &[("general.kast", Better::Higher)],
        )
        .unwrap();
        assert!(t.trained_change > 3.0 && t.control_change.abs() < 1e-9);
        assert!(t.measured);
        // Without control metrics or with too few matches: not measured.
        let t = transfer(
            &before,
            &after,
            ("aim.first_bullet_accuracy", Better::Higher),
            &[],
        )
        .unwrap();
        assert!(!t.measured);
    }

    #[test]
    fn curriculum_takes_weak_unlocked_skills_first() {
        let tree = crate::skilltree::load(crate::skilltree::TREE_JSON).unwrap();
        let states = crate::skilltree::evaluate(&tree, &BTreeMap::new());
        let c = curriculum(&tree, &states, 3);
        assert_eq!(c.len(), 3);
        assert!(
            c.iter()
                .all(|s| s.level.is_none() && !s.exercises.is_empty())
        );
        // Locked skills (prerequisite unmeasured) never appear.
        assert!(c.iter().all(|s| s.skill != "headshot_aim"));
    }
}

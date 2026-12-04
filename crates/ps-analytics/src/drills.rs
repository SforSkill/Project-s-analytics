//! Auto-generated training: turns the coach's « improve » tips and the
//! weakest ranked axes of the Player DNA into a short training session.
//!
//! Version `0.1`. Deterministic table, no model: each source maps to one
//! exercise of the training mode (`training` rules profile; lineups through
//! the lineup engine and the `setpos`/`setang`/`setstance` commands), with a
//! success criterion. Criteria follow a rule of the simulation (accurate
//! speed) or the player's own numbers from the tip; none compares with a
//! population. Table: `docs/statistics.md`, « Entraînement généré ».

use crate::coach::{Coaching, Moment, TipKind};
use crate::dna::Dna;
use crate::inference::Reliability;
use serde::{Deserialize, Serialize};

pub const VERSION: &str = "0.1";

/// Most drills in one session.
pub const MAX_DRILLS: usize = 3;
/// A DNA axis is weak at or under this percentile (only with a good sample).
pub const WEAK_PERCENTILE: f64 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Exercise {
    /// Stop before shooting: shots must stay at or under the accurate speed.
    CounterStrafe,
    /// Long sprays on a wall target.
    SprayControl,
    /// Pre-aimed angles on common entry spots, against bots.
    PrefireAngles,
    /// Grenade lineups found by the lineup engine, placed with `setpos`.
    LineupPractice,
    /// Crosshair kept off team mates while moving through a site with bots.
    CrosshairDiscipline,
    /// First-bullet flicks on appearing targets.
    Flicks,
    /// Crosshair at head level while clearing angles.
    HeadLevel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum Source {
    Tip { code: String },
    Dna { axis: String, percentile: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Success {
    pub metric: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drill {
    pub exercise: Exercise,
    pub source: Source,
    pub reps: u32,
    pub success: Success,
    /// Moments of the match to watch before the drill.
    pub moments: Vec<Moment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub version: String,
    pub profile: String,
    pub drills: Vec<Drill>,
}

fn success(metric: &str, min: Option<f64>, max: Option<f64>) -> Success {
    Success {
        metric: metric.into(),
        min,
        max,
    }
}

/// The drill of a coach tip; `None` for a code without one.
fn from_tip(
    code: &str,
    params: &std::collections::BTreeMap<String, f64>,
) -> Option<(Exercise, u32, Success)> {
    Some(match code {
        // The simulation's rule: every shot under the accurate speed.
        "shooting_while_moving" => (
            Exercise::CounterStrafe,
            50,
            success(
                "accurate_speed_share",
                Some(crate::coach::MOVING_MAX_ACCURATE_PCT + 0.15),
                None,
            ),
        ),
        // Close the gap between the player's own first bullet and spray.
        "spray_control" => {
            let first = *params.get("first_accuracy")?;
            (
                Exercise::SprayControl,
                30,
                success(
                    "spray_accuracy",
                    Some(first - crate::coach::SPRAY_MIN_DROP),
                    None,
                ),
            )
        }
        "opening_duels_lost" => (
            Exercise::PrefireAngles,
            40,
            success("opening_success", Some(0.5), None),
        ),
        "team_flashes" => (
            Exercise::LineupPractice,
            20,
            success("teammates_flashed", None, Some(0.0)),
        ),
        "team_damage" => (
            Exercise::CrosshairDiscipline,
            20,
            success("team_damage", None, Some(0.0)),
        ),
        _ => return None,
    })
}

fn from_axis(axis: &str) -> Option<(Exercise, u32)> {
    Some(match axis {
        "first_bullet_accuracy" => (Exercise::Flicks, 60),
        "head_hit_share" => (Exercise::HeadLevel, 40),
        "accurate_speed_share" => (Exercise::CounterStrafe, 50),
        "enemies_flashed_per_round" => (Exercise::LineupPractice, 20),
        "opening_success" => (Exercise::PrefireAngles, 40),
        _ => return None,
    })
}

/// The training session of one player: tips first (in the coach's order),
/// then weak DNA axes (weakest first), one drill per exercise, at most
/// [`MAX_DRILLS`].
pub fn session(coach: Option<&Coaching>, dna: Option<&Dna>) -> Session {
    let mut drills: Vec<Drill> = Vec::new();
    let mut push = |d: Drill| {
        if drills.len() < MAX_DRILLS && !drills.iter().any(|x| x.exercise == d.exercise) {
            drills.push(d);
        }
    };
    for tip in coach.iter().flat_map(|c| &c.tips) {
        if tip.kind != TipKind::Improve {
            continue;
        }
        if let Some((exercise, reps, success)) = from_tip(&tip.code, &tip.params) {
            push(Drill {
                exercise,
                source: Source::Tip {
                    code: tip.code.clone(),
                },
                reps,
                success,
                moments: tip.examples.clone(),
            });
        }
    }
    let mut weak: Vec<(&str, f64)> = dna
        .iter()
        .flat_map(|d| &d.axes)
        .filter(|a| a.reliability == Reliability::Good)
        .filter_map(|a| Some((a.id.as_str(), a.percentile?)))
        .filter(|(_, p)| *p <= WEAK_PERCENTILE)
        .collect();
    weak.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(b.0)));
    for (axis, percentile) in weak {
        if let Some((exercise, reps)) = from_axis(axis) {
            push(Drill {
                exercise,
                source: Source::Dna {
                    axis: axis.into(),
                    percentile,
                },
                reps,
                // Reach the population median on that axis.
                success: success(&format!("{axis}_percentile"), Some(0.5), None),
                moments: Vec::new(),
            });
        }
    }
    Session {
        version: VERSION.into(),
        profile: "training".into(),
        drills,
    }
}

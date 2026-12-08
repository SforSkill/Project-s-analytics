//! Metric Registry: the one official definition of every statistic.
//!
//! Each [`Metric`] declares what it measures, its scientific class (A–E), its
//! unit, direction, aggregation, minimum sample, compatible views, and, when it
//! is computed, the function that extracts its **additive components** from a
//! player's match. Components (`n`, `d`, per-dimension breakdowns, raw
//! samples) are what the website stores and sums across matches: a ratio over
//! several matches is Σn / Σd, a median is taken on the pooled samples. No
//! other place computes these values; the site only aggregates them.
//!
//! The registry is exported as `catalog.json` (`ps-analyze catalog`, and next
//! to every analysis output) and rendered to `docs/metrics.md`. A metric that
//! is declared but not computed (`Status::Planned`) has no extractor: it is
//! listed with what blocks it and is never shown as a value, let alone 0.

use crate::detail::{Detail, Samples};
use crate::model::Pid;
use crate::stats::PlayerStats;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

mod adv_defs;

/// Version of the catalog format (not of the metrics: each has its own).
pub const CATALOG_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    General,
    Rating,
    Aim,
    Crosshair,
    Recoil,
    Movement,
    Duels,
    Opening,
    Trading,
    Clutch,
    Kills,
    Weapons,
    Positioning,
    Space,
    Utility,
    Economy,
    Teamplay,
    Awareness,
    Decision,
    Impact,
    Objective,
    DeathAnalysis,
    Adaptability,
    Progression,
    Technical,
}

impl Category {
    pub const ALL: [Category; 25] = [
        Category::General,
        Category::Rating,
        Category::Aim,
        Category::Crosshair,
        Category::Recoil,
        Category::Movement,
        Category::Duels,
        Category::Opening,
        Category::Trading,
        Category::Clutch,
        Category::Kills,
        Category::Weapons,
        Category::Positioning,
        Category::Space,
        Category::Utility,
        Category::Economy,
        Category::Teamplay,
        Category::Awareness,
        Category::Decision,
        Category::Impact,
        Category::Objective,
        Category::DeathAnalysis,
        Category::Adaptability,
        Category::Progression,
        Category::Technical,
    ];

    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Category::General => ("Général", "General"),
            Category::Rating => ("Ratings", "Ratings"),
            Category::Aim => ("Visée", "Aim"),
            Category::Crosshair => ("Placement du viseur", "Crosshair placement"),
            Category::Recoil => ("Recul et spray", "Recoil and spray"),
            Category::Movement => ("Déplacement", "Movement"),
            Category::Duels => ("Duels", "Duels"),
            Category::Opening => ("Ouvertures", "Openings"),
            Category::Trading => ("Trades", "Trading"),
            Category::Clutch => ("Clutchs", "Clutches"),
            Category::Kills => ("Contexte des kills", "Kill context"),
            Category::Weapons => ("Armes", "Weapons"),
            Category::Positioning => ("Positionnement", "Positioning"),
            Category::Space => ("Création d'espace", "Space creation"),
            Category::Utility => ("Utilitaires", "Utility"),
            Category::Economy => ("Économie", "Economy"),
            Category::Teamplay => ("Jeu collectif", "Teamplay"),
            Category::Awareness => ("Vigilance", "Awareness"),
            Category::Decision => ("Décisions", "Decisions"),
            Category::Impact => ("Impact sur la victoire", "Win impact"),
            Category::Objective => ("Objectif", "Objective"),
            Category::DeathAnalysis => ("Analyse des morts", "Death analysis"),
            Category::Adaptability => ("Adaptabilité", "Adaptability"),
            Category::Progression => ("Progression", "Progression"),
            Category::Technical => ("Technique", "Technical"),
        }
    }
}

/// Scientific class: how much interpretation stands between the data and
/// the value. C, D and E are never presented as certain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// A — directly observed (kills, damage, money).
    Direct,
    /// B — deterministic function of observed data (ADR, angular error).
    Derived,
    /// C — needs documented interpretation rules (trade window, pre-aim threshold).
    Contextual,
    /// D — output of a calibrated probabilistic model.
    Probabilistic,
    /// E — estimate of an unobserved alternative.
    Counterfactual,
}

/// What can be claimed about a metric today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Computed and checked against hand-computed values (tests): exact by
    /// construction for the data it reads.
    Tested,
    /// Computed, but rests on thresholds or rules not yet validated on human
    /// matches: shown with an « experimental » label.
    Experimental,
    /// Infrastructure in place; needs a population of human matches (models,
    /// calibration, percentiles) before any value is shown.
    NeedsData,
    /// Declared only: not computed. `blocked_by` says why.
    Planned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Count,
    /// 0–1, shown as a percentage.
    Proportion,
    /// Unbounded ratio (K/D).
    Ratio,
    PerRound,
    Degrees,
    Milliseconds,
    Seconds,
    /// Game units per second.
    Speed,
    /// Game units.
    Distance,
    Credits,
    /// Dimensionless score (ratings).
    Score,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    HigherIsBetter,
    LowerIsBetter,
    /// No better direction (style, distribution).
    Neutral,
}

/// How components are combined over several matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Aggregation {
    /// Σn.
    Sum,
    /// Σn / Σd (never a mean of per-match ratios).
    Ratio,
    /// Median of the pooled samples.
    Median,
    /// Kaplan–Meier median of pooled censored durations: a sample `v < 0` is
    /// censored at `−v − 0.5` (the event had not happened when observation
    /// stopped).
    SurvivalMedian,
}

/// Interval shown with a value over several matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IntervalKind {
    None,
    /// Proportion: matches as clusters (≥ 2 matches), Wilson within one match.
    Proportion,
    /// Rate or mean: matches as clusters (≥ 2 matches).
    Rate,
    /// Median: order-statistic interval.
    Median,
}

/// Breakdowns a metric is computed by, inside a match. Match-level filters
/// (map, mode, period, result) are available for every metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dim {
    Weapon,
    /// Movement at the shot (air, moving, counter_strafe, stopped, static).
    Movement,
    /// Bullet rank bucket in the spray (1, 2–3, 4–6, 7–10, 11+).
    Bullet,
    HitGroup,
    /// Opponents in a clutch (1v1, 1v2…).
    ClutchSize,
    /// Buy of the round (eco, force, full).
    Buy,
    /// Grenade kind.
    Grenade,
    /// Kills in the round (2k…5k).
    RoundKills,
    /// Primary cause of a death (Death Cause Analysis).
    Cause,
}

/// Global rules a metric follows; documented once in `docs/metrics.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    /// Only events between a round going live and its end count (no warmup,
    /// no freeze time).
    LiveRoundsOnly,
    /// A team kill is never a kill, team damage never damage.
    NoTeamCredit,
    /// A hit on a teammate is a miss.
    TeammateHitIsMiss,
    /// Bot matches are development data, never ranked (flag `bots_only`).
    BotsAreTestData,
    /// Only sightings with the enemy in front (view error under 90°).
    SightingsInFront,
}

/// What a planned metric waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocker {
    /// Hitbox-level visibility (surface, occlusion by smokes and dynamics).
    VisibilityEngine,
    /// Per-tick aim trajectory segmentation (flicks, tracking).
    AimTrajectory,
    /// Recoil pattern decomposition from the versioned weapon configs.
    RecoilDecomposition,
    /// Navigation mesh and tactical zones of each map version.
    Navmesh,
    /// Duel segmentation state machine.
    DuelEngine,
    /// Calibrated duel model (xD).
    DuelModel,
    /// Calibrated round win model (xR).
    RoundModel,
    /// Information state of each player (belief over enemy positions).
    InformationState,
    /// Structured communications (pings) are not in the replay yet.
    CommsEvents,
    /// Client-side performance telemetry (FPS, frametime) is not recorded.
    ClientTelemetry,
    /// Annotated dataset (several raters) for supervised labels.
    AnnotatedData,
    /// A population of human matches (calibration, percentiles, shrinkage).
    HumanData,
    /// History of matches over time (computed by the website on stored components).
    History,
    /// Lineup training attempts logged on the website (Lineup Mastery):
    /// not in match replays, computed by the website.
    TrainingAttempts,
}

/// Additive components of a metric for one player in one match.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Comp {
    pub n: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d: Option<f64>,
    /// Per-dimension breakdown: dimension → key → [n, d] (d = 0 for sums).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub by: BTreeMap<Dim, BTreeMap<String, [f64; 2]>>,
}

impl Comp {
    fn sum(n: f64) -> Comp {
        Comp {
            n,
            ..Default::default()
        }
    }
    pub(crate) fn ratio(n: f64, d: f64) -> Comp {
        Comp {
            n,
            d: Some(d),
            ..Default::default()
        }
    }
    fn with(mut self, dim: Dim, parts: impl IntoIterator<Item = (String, [f64; 2])>) -> Comp {
        let m: BTreeMap<String, [f64; 2]> = parts.into_iter().collect();
        if !m.is_empty() {
            self.by.insert(dim, m);
        }
        self
    }
    /// The value in this single match (`None` without denominator).
    pub fn value(&self) -> Option<f64> {
        match self.d {
            None => Some(self.n),
            Some(d) if d > 0.0 => Some(self.n / d),
            Some(_) => None,
        }
    }
}

/// What an extractor reads: one player of one match.
pub struct Ctx<'a> {
    pub pid: Pid,
    pub stats: &'a PlayerStats,
    pub detail: &'a Detail,
    pub rating: Option<f64>,
    /// Match result for the player's squad; `None` if unfinished or drawn.
    pub won: Option<bool>,
    /// Output of the advanced engines (analysis v4), when they ran.
    pub adv: Option<&'a crate::adv::PlayerAdvanced>,
}

type CompFn = fn(&Ctx) -> Comp;
type SampleFn = fn(&Samples) -> &Vec<f32>;

#[derive(Clone, Copy)]
pub enum Source {
    None,
    Comp(CompFn),
    Samples(SampleFn),
    /// Read from [`crate::adv::PlayerAdvanced`] under the metric id.
    Adv,
    /// Sub-score set by the match-level pass of [`crate::scores`] (it needs
    /// every player's components).
    Score,
}

#[derive(Clone, Serialize)]
pub struct Text {
    pub fr: &'static str,
    pub en: &'static str,
}

#[derive(Clone, Serialize)]
pub struct Metric {
    pub id: &'static str,
    pub version: u32,
    pub category: Category,
    pub subcategory: &'static str,
    pub class: Class,
    pub status: Status,
    pub unit: Unit,
    pub direction: Direction,
    pub aggregation: Aggregation,
    pub interval: IntervalKind,
    pub name: Text,
    pub description: Text,
    /// Formula in the notation of `docs/metrics.md`.
    pub formula: &'static str,
    /// What the denominator (or the sample) counts: the unit of evidence.
    pub sample_unit: &'static str,
    /// Under this many observations the value is shown but never compared or ranked.
    pub min_sample: u32,
    pub dims: Vec<Dim>,
    pub rules: Vec<Rule>,
    /// Thresholds or windows the value depends on, as `name = value`.
    pub parameters: Vec<&'static str>,
    pub blocked_by: Vec<Blocker>,
    /// Privacy class: `performance` (may be shared on a public profile) or
    /// `private` (owner only).
    pub privacy: &'static str,
    /// Views the website can draw for this metric.
    pub views: Vec<&'static str>,
    /// Tests that check the value against a hand computation.
    pub tests: Vec<&'static str>,
    #[serde(skip)]
    pub source: Source,
}

impl Metric {
    fn new(
        id: &'static str,
        category: Category,
        sub: &'static str,
        class: Class,
        unit: Unit,
        direction: Direction,
    ) -> Metric {
        Metric {
            id,
            version: 1,
            category,
            subcategory: sub,
            class,
            status: Status::Planned,
            unit,
            direction,
            aggregation: Aggregation::Sum,
            interval: IntervalKind::None,
            name: Text { fr: "", en: "" },
            description: Text { fr: "", en: "" },
            formula: "",
            sample_unit: "",
            min_sample: 0,
            dims: Vec::new(),
            rules: vec![Rule::LiveRoundsOnly, Rule::BotsAreTestData],
            parameters: Vec::new(),
            blocked_by: Vec::new(),
            privacy: "performance",
            views: Vec::new(),
            tests: Vec::new(),
            source: Source::None,
        }
    }
    fn name(mut self, fr: &'static str, en: &'static str) -> Self {
        self.name = Text { fr, en };
        self
    }
    fn desc(mut self, fr: &'static str, en: &'static str) -> Self {
        self.description = Text { fr, en };
        self
    }
    fn formula(mut self, f: &'static str) -> Self {
        self.formula = f;
        self
    }
    fn sample(mut self, unit: &'static str, min: u32) -> Self {
        self.sample_unit = unit;
        self.min_sample = min;
        self
    }
    fn dims(mut self, d: &[Dim]) -> Self {
        self.dims = d.to_vec();
        self
    }
    fn rules(mut self, r: &[Rule]) -> Self {
        self.rules.extend_from_slice(r);
        self
    }
    fn params(mut self, p: &[&'static str]) -> Self {
        self.parameters = p.to_vec();
        self
    }
    fn tests(mut self, t: &[&'static str]) -> Self {
        self.tests = t.to_vec();
        self
    }
    fn experimental(mut self) -> Self {
        self.status = Status::Experimental;
        self
    }
    fn private(mut self) -> Self {
        self.privacy = "private";
        self
    }
    fn blocked(mut self, b: &[Blocker]) -> Self {
        self.blocked_by = b.to_vec();
        self
    }
    fn sum(mut self, f: CompFn) -> Self {
        self.aggregation = Aggregation::Sum;
        self.interval = IntervalKind::None;
        self.status = Status::Tested;
        self.source = Source::Comp(f);
        self
    }
    fn ratio(mut self, f: CompFn) -> Self {
        self.aggregation = Aggregation::Ratio;
        self.interval = if self.unit == Unit::Proportion {
            IntervalKind::Proportion
        } else {
            IntervalKind::Rate
        };
        self.status = Status::Tested;
        self.source = Source::Comp(f);
        self
    }
    fn median(mut self, f: SampleFn) -> Self {
        self.aggregation = Aggregation::Median;
        self.interval = IntervalKind::Median;
        self.status = Status::Tested;
        self.source = Source::Samples(f);
        self
    }

    /// Views compatible with the metric's aggregation and dimensions.
    fn finish(mut self) -> Self {
        let mut v = vec!["stat", "trend", "compare", "by_match_field"];
        match self.aggregation {
            Aggregation::Median | Aggregation::SurvivalMedian => v.extend(["histogram"]),
            Aggregation::Ratio | Aggregation::Sum => v.extend(["per_match_distribution"]),
        }
        if !self.dims.is_empty() {
            v.push("breakdown");
        }
        if self.aggregation == Aggregation::SurvivalMedian {
            v.push("survival_curve");
        }
        if self.status == Status::Planned || (self.status == Status::NeedsData && !self.computed())
        {
            v.clear();
        }
        self.views = v;
        if self.min_sample == 0 && self.aggregation != Aggregation::Sum {
            self.min_sample = 1;
        }
        self
    }

    pub fn computed(&self) -> bool {
        !matches!(self.source, Source::None)
    }
}

fn r(n: u32, d: u32) -> Comp {
    Comp::ratio(n as f64, d as f64)
}

use Category as C;
use Class::*;
use Direction::*;
use Unit::*;

const BUCKET_KEYS: [&str; 5] = ["1", "2-3", "4-6", "7-10", "11+"];

fn by_weapon(c: &Ctx, f: fn(&crate::detail::WeaponLine) -> [f64; 2]) -> Vec<(String, [f64; 2])> {
    c.detail
        .weapons
        .iter()
        .map(|w| (w.weapon.clone(), f(w)))
        .collect()
}

fn by_movement(c: &Ctx) -> Vec<(String, [f64; 2])> {
    let m = &c.detail.movement;
    [
        ("air", &m.air),
        ("moving", &m.moving),
        ("counter_strafe", &m.counter_strafe),
        ("stopped", &m.stopped),
        ("static", &m.still),
    ]
    .into_iter()
    .filter(|(_, x)| x.shots > 0)
    .map(|(k, x)| (k.to_string(), [x.hits as f64, x.shots as f64]))
    .collect()
}

fn by_bullet(c: &Ctx, from: usize) -> Vec<(String, [f64; 2])> {
    c.detail
        .spray
        .iter()
        .enumerate()
        .skip(from)
        .filter(|(_, b)| b.shots > 0)
        .map(|(i, b)| {
            (
                BUCKET_KEYS.get(i).copied().unwrap_or("?").to_string(),
                [b.hits as f64, b.shots as f64],
            )
        })
        .collect()
}

fn buys(c: &Ctx, f: fn(&crate::detail::BuyLine) -> [f64; 2]) -> Vec<(String, [f64; 2])> {
    let e = &c.detail.economy;
    [("eco", &e.eco), ("force", &e.force), ("full", &e.full)]
        .into_iter()
        .filter(|(_, l)| l.rounds > 0)
        .map(|(k, l)| (k.to_string(), f(l)))
        .collect()
}

fn rounds_won(c: &Ctx) -> u32 {
    let e = &c.detail.economy;
    e.eco.won + e.force.won + e.full.won
}

fn kill_share(m: Metric, f: CompFn) -> Metric {
    m.ratio(f)
        .sample("kills", 20)
        .rules(&[Rule::NoTeamCredit])
        .tests(&["detail::kill_context_entry_and_flash_assist"])
}

fn time_share(id: &'static str, fr: &'static str, en: &'static str, f: CompFn) -> Metric {
    Metric::new(id, C::Movement, "time", Derived, Proportion, Neutral)
        .name(fr, en)
        .desc(
            "Part du temps vivant en round live passée dans cet état, mesurée à chaque tick.",
            "Share of live time alive spent in this state, measured on every tick.",
        )
        .formula("seconds in state / seconds alive")
        .ratio(f)
        .sample("seconds alive", 60)
        .params(&["still_speed = 10 u/s"])
        .tests(&["golden::components_match_player_stats"])
}

fn planned(
    id: &'static str,
    cat: Category,
    sub: &'static str,
    class: Class,
    unit: Unit,
    dir: Direction,
    fr: &'static str,
    en: &'static str,
    b: &[Blocker],
) -> Metric {
    Metric::new(id, cat, sub, class, unit, dir)
        .name(fr, en)
        .blocked(b)
}

/// Every metric, in catalog order.
pub fn metrics() -> &'static [Metric] {
    static REG: OnceLock<Vec<Metric>> = OnceLock::new();
    REG.get_or_init(build)
}

pub fn find(id: &str) -> Option<&'static Metric> {
    metrics().iter().find(|m| m.id == id)
}

fn build() -> Vec<Metric> {
    use Blocker as B;
    let mut v: Vec<Metric> = vec![
        // ── General ────────────────────────────────────────────────────
        Metric::new("general.rounds", C::General, "volume", Direct, Count, Neutral)
            .name("Rounds joués", "Rounds played")
            .desc("Rounds live où le joueur était dans une équipe au passage en live.", "Live rounds the player was on a team for when the round went live.")
            .formula("Σ rounds")
            .sum(|c| Comp::sum(c.stats.rounds as f64))
            .tests(&["formulas::kast_adr_kd_and_opening"]),
        Metric::new("general.matches", C::General, "volume", Direct, Count, Neutral)
            .name("Matchs", "Matches")
            .desc("Matchs analysés pour ce joueur.", "Analysed matches of this player.")
            .formula("Σ 1")
            .sum(|_| Comp::sum(1.0)),
        Metric::new("general.win_rate", C::General, "results", Direct, Proportion, HigherIsBetter)
            .name("Taux de victoire", "Win rate")
            .desc("Matchs gagnés sur les matchs terminés avec un vainqueur (les nuls et les matchs inachevés sont exclus).", "Matches won out of finished matches with a winner (draws and unfinished matches are left out).")
            .formula("matches won / matches decided")
            .ratio(|c| match c.won {
                Some(w) => Comp::ratio(w as u32 as f64, 1.0),
                None => Comp::ratio(0.0, 0.0),
            })
            .sample("matches", 10),
        Metric::new("general.round_win_rate", C::General, "results", Direct, Proportion, HigherIsBetter)
            .name("Rounds gagnés", "Round win rate")
            .desc("Rounds gagnés par l'équipe du joueur sur les rounds joués.", "Rounds won by the player's side out of rounds played.")
            .formula("rounds won / rounds")
            .ratio(|c| r(rounds_won(c), c.stats.rounds).with(Dim::Buy, buys(c, |l| [l.won as f64, l.rounds as f64])))
            .dims(&[Dim::Buy])
            .sample("rounds", 50),
        Metric::new("general.kills", C::General, "frags", Direct, Count, HigherIsBetter)
            .name("Kills", "Kills")
            .desc("Éliminations d'adversaires (les team kills ne comptent pas).", "Enemy eliminations (team kills do not count).")
            .formula("Σ kills")
            .sum(|c| Comp::sum(c.stats.kills as f64).with(Dim::Weapon, by_weapon(c, |w| [w.kills as f64, 0.0])))
            .dims(&[Dim::Weapon])
            .rules(&[Rule::NoTeamCredit])
            .tests(&["formulas::team_kills_are_not_kills"]),
        Metric::new("general.deaths", C::General, "frags", Direct, Count, LowerIsBetter)
            .name("Morts", "Deaths")
            .desc("Morts, quelle qu'en soit la cause.", "Deaths, whatever the cause.")
            .formula("Σ deaths")
            .sum(|c| Comp::sum(c.stats.deaths as f64)),
        Metric::new("general.assists", C::General, "frags", Direct, Count, HigherIsBetter)
            .name("Assistances", "Assists")
            .desc("Assistances attribuées par la simulation.", "Assists credited by the simulation.")
            .formula("Σ assists")
            .sum(|c| Comp::sum(c.stats.assists as f64)),
        Metric::new("general.kd", C::General, "frags", Derived, Ratio, HigherIsBetter)
            .name("K/D", "K/D")
            .desc("Kills par mort. Sans mort, la valeur est indisponible plutôt qu'infinie.", "Kills per death. Without a death the value is unavailable, not infinite.")
            .formula("Σ kills / Σ deaths")
            .ratio(|c| r(c.stats.kills, c.stats.deaths))
            .sample("deaths", 20)
            .rules(&[Rule::NoTeamCredit])
            .tests(&["formulas::kast_adr_kd_and_opening", "formulas::empty_match_has_no_ratios"]),
        Metric::new("general.kda", C::General, "frags", Derived, Ratio, HigherIsBetter)
            .name("KDA", "KDA")
            .desc("Kills et assistances par mort.", "Kills and assists per death.")
            .formula("(Σ kills + Σ assists) / Σ deaths")
            .ratio(|c| r(c.stats.kills + c.stats.assists, c.stats.deaths))
            .sample("deaths", 20),
        Metric::new("general.kpr", C::General, "frags", Derived, PerRound, HigherIsBetter)
            .name("Kills par round", "Kills per round")
            .desc("Kills par round joué.", "Kills per round played.")
            .formula("Σ kills / Σ rounds")
            .ratio(|c| r(c.stats.kills, c.stats.rounds))
            .sample("rounds", 50),
        Metric::new("general.dpr", C::General, "frags", Derived, PerRound, LowerIsBetter)
            .name("Morts par round", "Deaths per round")
            .desc("Morts par round joué.", "Deaths per round played.")
            .formula("Σ deaths / Σ rounds")
            .ratio(|c| r(c.stats.deaths, c.stats.rounds))
            .sample("rounds", 50),
        Metric::new("general.apr", C::General, "frags", Derived, PerRound, HigherIsBetter)
            .name("Assistances par round", "Assists per round")
            .desc("Assistances par round joué.", "Assists per round played.")
            .formula("Σ assists / Σ rounds")
            .ratio(|c| r(c.stats.assists, c.stats.rounds))
            .sample("rounds", 50),
        Metric::new("general.damage", C::General, "damage", Direct, Count, HigherIsBetter)
            .name("Dégâts", "Damage")
            .desc("Points de vie retirés aux adversaires, plafonnés à la vie restante.", "Health removed from enemies, capped at the health they had.")
            .formula("Σ damage")
            .sum(|c| Comp::sum(c.stats.damage as f64).with(Dim::Weapon, by_weapon(c, |w| [w.damage as f64, 0.0])))
            .dims(&[Dim::Weapon])
            .rules(&[Rule::NoTeamCredit]),
        Metric::new("general.adr", C::General, "damage", Derived, PerRound, HigherIsBetter)
            .name("ADR", "ADR")
            .desc("Dégâts infligés aux adversaires par round joué.", "Damage dealt to enemies per round played.")
            .formula("Σ damage / Σ rounds")
            .ratio(|c| r(c.stats.damage, c.stats.rounds))
            .sample("rounds", 50)
            .rules(&[Rule::NoTeamCredit])
            .tests(&["formulas::kast_adr_kd_and_opening"]),
        Metric::new("general.damage_taken_per_round", C::General, "damage", Derived, PerRound, LowerIsBetter)
            .name("Dégâts subis par round", "Damage taken per round")
            .desc("Points de vie perdus par round, toutes sources.", "Health lost per round, all sources.")
            .formula("Σ damage taken / Σ rounds")
            .ratio(|c| r(c.stats.damage_taken, c.stats.rounds))
            .sample("rounds", 50),
        Metric::new("general.damage_diff_per_round", C::General, "damage", Derived, PerRound, HigherIsBetter)
            .name("Différentiel de dégâts", "Damage differential")
            .desc("Dégâts infligés moins dégâts subis, par round.", "Damage dealt minus damage taken, per round.")
            .formula("(Σ damage − Σ damage taken) / Σ rounds")
            .ratio(|c| Comp::ratio(c.stats.damage as f64 - c.stats.damage_taken as f64, c.stats.rounds as f64))
            .sample("rounds", 50),
        Metric::new("general.kast", C::General, "consistency", Contextual, Proportion, HigherIsBetter)
            .name("KAST", "KAST")
            .desc("Rounds avec un kill, une assistance, une survie ou une mort vengée (comptés une seule fois).", "Rounds with a kill, an assist, a survival or a traded death (counted once).")
            .formula("rounds with K ∨ A ∨ S ∨ T / Σ rounds")
            .ratio(|c| r(c.stats.counts.kast_rounds, c.stats.rounds))
            .sample("rounds", 50)
            .params(&["trade_window = 5 s"])
            .tests(&["formulas::kast_adr_kd_and_opening"]),
        Metric::new("adapt.after_loss_kast", C::Adaptability, "momentum", Contextual, Proportion, HigherIsBetter)
            .name("KAST après une défaite", "KAST after a loss")
            .desc("KAST dans les rounds qui suivent un round perdu par l'équipe : capacité à rebondir.", "KAST in rounds right after a round the team lost: ability to bounce back.")
            .formula("KAST rounds after a lost round / rounds after a lost round")
            .ratio(|c| r(c.stats.counts.after_loss_kast, c.stats.counts.after_loss_rounds))
            .sample("rounds", 20)
            .params(&["trade_window = 5 s"])
            .tests(&["formulas::kast_after_a_loss_a_win_and_a_losing_streak"])
            .experimental(),
        Metric::new("adapt.after_win_kast", C::Adaptability, "momentum", Contextual, Proportion, HigherIsBetter)
            .name("KAST après une victoire", "KAST after a win")
            .desc("KAST dans les rounds qui suivent un round gagné : référence pour lire le KAST après une défaite.", "KAST in rounds right after a round won: the reference for KAST after a loss.")
            .formula("KAST rounds after a won round / rounds after a won round")
            .ratio(|c| r(c.stats.counts.after_win_kast, c.stats.counts.after_win_rounds))
            .sample("rounds", 20)
            .params(&["trade_window = 5 s"])
            .tests(&["formulas::kast_after_a_loss_a_win_and_a_losing_streak"])
            .experimental(),
        Metric::new("adapt.after_streak_kast", C::Adaptability, "momentum", Contextual, Proportion, HigherIsBetter)
            .name("KAST après une série de défaites", "KAST after a losing streak")
            .desc("KAST dans les rounds qui suivent au moins deux rounds perdus d'affilée.", "KAST in rounds after at least two rounds lost in a row.")
            .formula("KAST rounds after ≥ 2 lost rounds / such rounds")
            .ratio(|c| r(c.stats.counts.after_streak_kast, c.stats.counts.after_streak_rounds))
            .sample("rounds", 20)
            .params(&["streak = 2 rounds", "trade_window = 5 s"])
            .tests(&["formulas::kast_after_a_loss_a_win_and_a_losing_streak"])
            .experimental(),
        Metric::new("general.survival", C::General, "consistency", Direct, Proportion, HigherIsBetter)
            .name("Survie", "Survival")
            .desc("Rounds terminés en vie.", "Rounds ended alive.")
            .formula("rounds survived / Σ rounds")
            .ratio(|c| r(c.stats.counts.rounds_survived, c.stats.rounds))
            .sample("rounds", 50),
        Metric::new("general.hs_kill_rate", C::General, "frags", Direct, Proportion, Neutral)
            .name("Kills à la tête", "Headshot kills")
            .desc("Part des kills dont le coup fatal touche la tête.", "Share of kills whose killing blow hit the head.")
            .formula("Σ headshot kills / Σ kills")
            .ratio(|c| r(c.stats.headshot_kills, c.stats.kills).with(Dim::Weapon, by_weapon(c, |w| [w.headshot_kills as f64, w.kills as f64])))
            .dims(&[Dim::Weapon])
            .sample("kills", 30),
        Metric::new("general.multikill_rate", C::General, "impact", Direct, Proportion, HigherIsBetter)
            .name("Rounds à multi-kills", "Multi-kill rounds")
            .desc("Rounds avec au moins deux kills, ventilés de 2k à 5k.", "Rounds with two kills or more, broken down from 2k to 5k.")
            .formula("rounds with ≥ 2 kills / Σ rounds")
            .ratio(|c| {
                let m = &c.stats.multi;
                Comp::ratio(m[2..].iter().sum::<u32>() as f64, c.stats.rounds as f64)
                    .with(Dim::RoundKills, (2..6).filter(|&k| m[k] > 0).map(|k| (format!("{k}k"), [m[k] as f64, c.stats.rounds as f64])))
            })
            .dims(&[Dim::RoundKills])
            .sample("rounds", 50),
        Metric::new("general.mvp_rate", C::General, "impact", Direct, Proportion, HigherIsBetter)
            .name("MVP par round", "MVP rate")
            .desc("Rounds où la simulation a désigné le joueur MVP.", "Rounds where the simulation named the player MVP.")
            .formula("Σ MVPs / Σ rounds")
            .ratio(|c| r(c.stats.mvps, c.stats.rounds))
            .sample("rounds", 50),
        Metric::new("general.team_kills", C::General, "discipline", Direct, Count, LowerIsBetter)
            .name("Team kills", "Team kills")
            .desc("Coéquipiers tués.", "Teammates killed.")
            .formula("Σ team kills")
            .sum(|c| Comp::sum(c.stats.team_kills as f64))
            .private(),
        Metric::new("general.team_damage_per_round", C::General, "discipline", Direct, PerRound, LowerIsBetter)
            .name("Dégâts alliés par round", "Team damage per round")
            .desc("Dégâts infligés aux coéquipiers par round.", "Damage dealt to teammates per round.")
            .formula("Σ team damage / Σ rounds")
            .ratio(|c| r(c.stats.team_damage, c.stats.rounds))
            .sample("rounds", 50)
            .private(),
        Metric::new("general.suicides", C::General, "discipline", Direct, Count, LowerIsBetter)
            .name("Suicides", "Suicides")
            .desc("Morts sans tueur (chute, propre grenade).", "Deaths without a killer (fall, own grenade).")
            .formula("Σ suicides")
            .sum(|c| Comp::sum(c.stats.suicides as f64)),
        // ── Rating ─────────────────────────────────────────────────────
        Metric::new("rating.s_rating", C::Rating, "global", Derived, Score, HigherIsBetter)
            .name("S-Rating 0.1", "S-Rating 0.1")
            .desc("Performance globale relative à un joueur de référence fixe (1,00). Non calibré : ne sert à classer personne.", "Overall performance relative to a fixed reference player (1.00). Uncalibrated: never used to rank anyone.")
            .formula("Σ(rating × rounds) / Σ rounds (see docs/s-rating.md)")
            .ratio(|c| match c.rating {
                Some(v) => Comp::ratio(v * c.stats.rounds as f64, c.stats.rounds as f64),
                None => Comp::ratio(0.0, 0.0),
            })
            .sample("rounds", 100)
            .experimental()
            .tests(&["formulas::rating_reference_player_is_one"]),
        // ── Aim ────────────────────────────────────────────────────────
        Metric::new("aim.shots", C::Aim, "volume", Direct, Count, Neutral)
            .name("Tirs", "Shots")
            .desc("Balles tirées en round live.", "Bullets fired in live rounds.")
            .formula("Σ shots")
            .sum(|c| Comp::sum(c.stats.shots as f64).with(Dim::Weapon, by_weapon(c, |w| [w.shots as f64, 0.0])))
            .dims(&[Dim::Weapon]),
        Metric::new("aim.accuracy", C::Aim, "precision", Derived, Proportion, HigherIsBetter)
            .name("Précision", "Accuracy")
            .desc("Balles qui touchent un adversaire. Une touche sur un coéquipier est un raté. Ventilée par arme, déplacement au tir et rang de balle.", "Bullets that hit an enemy. A teammate hit is a miss. Broken down by weapon, movement at the shot and bullet rank.")
            .formula("Σ enemy hits / Σ shots")
            .ratio(|c| {
                r(c.stats.hits, c.stats.shots)
                    .with(Dim::Weapon, by_weapon(c, |w| [w.hits as f64, w.shots as f64]))
                    .with(Dim::Movement, by_movement(c))
                    .with(Dim::Bullet, by_bullet(c, 0))
            })
            .dims(&[Dim::Weapon, Dim::Movement, Dim::Bullet])
            .sample("shots", 200)
            .rules(&[Rule::TeammateHitIsMiss])
            .tests(&["detail::movement_spray_and_weapons"]),
        Metric::new("aim.head_hit_rate", C::Aim, "precision", Derived, Proportion, HigherIsBetter)
            .name("Touches à la tête", "Head hit rate")
            .desc("Part des touches sur un adversaire qui atteignent la tête.", "Share of enemy hits that land on the head.")
            .formula("Σ head hits / Σ enemy hits")
            .ratio(|c| r(c.stats.counts.head_hits, c.stats.hits).with(Dim::Weapon, by_weapon(c, |w| [w.head_hits as f64, w.hits as f64])))
            .dims(&[Dim::Weapon])
            .sample("hits", 100),
        Metric::new("aim.hit_groups", C::Aim, "precision", Direct, Count, Neutral)
            .name("Zones touchées", "Hit groups")
            .desc("Touches sur un adversaire par zone du corps.", "Enemy hits by body group.")
            .formula("Σ enemy hits, by group")
            .sum(|c| Comp::sum(c.stats.hits as f64).with(Dim::HitGroup, c.detail.hit_groups.iter().map(|(k, v)| (k.clone(), [*v as f64, 0.0]))))
            .dims(&[Dim::HitGroup]),
        Metric::new("aim.first_bullet_accuracy", C::Aim, "precision", Derived, Proportion, HigherIsBetter)
            .name("Précision de la première balle", "First bullet accuracy")
            .desc("Premières balles d'un spray (indice de recul < 1) qui touchent un adversaire.", "First bullets of a spray (recoil index under 1) that hit an enemy.")
            .formula("first-bullet enemy hits / first bullets")
            .ratio(|c| r(c.stats.counts.first_hits, c.stats.counts.first_shots))
            .sample("first bullets", 100)
            .rules(&[Rule::TeammateHitIsMiss]),
        Metric::new("aim.damage_per_hit", C::Aim, "precision", Derived, Ratio, HigherIsBetter)
            .name("Dégâts par touche", "Damage per hit")
            .desc("Dégâts d'arme moyens par touche sur un adversaire (zone, distance et armure comprises).", "Mean weapon damage per enemy hit (group, distance and armor included).")
            .formula("Σ weapon damage / Σ enemy hits")
            .ratio(|c| {
                let dmg: u32 = c.detail.weapons.iter().map(|w| w.damage).sum();
                r(dmg, c.stats.hits).with(Dim::Weapon, by_weapon(c, |w| [w.damage as f64, w.hits as f64]))
            })
            .dims(&[Dim::Weapon])
            .sample("hits", 100),
        Metric::new("aim.time_to_shot", C::Aim, "acquisition", Contextual, Milliseconds, LowerIsBetter)
            .name("Délai avant le premier tir", "Time to first shot")
            .desc("Médiane du temps entre l'entrée d'un adversaire dans la ligne de vue (œil à œil) et le premier tir, sur les apparitions suivies d'un tir dans la fenêtre. Ce n'est pas un temps de réaction biologique.", "Median time from an enemy entering line of sight (eye to eye) to the first shot, over sightings followed by a shot within the window. Not a biological reaction time.")
            .formula("median(t_first_shot − t_sighting)")
            .median(|s| &s.reaction)
            .sample("sightings with a shot", 30)
            .rules(&[Rule::SightingsInFront])
            .params(&["sighting_gap = 0.5 s", "reaction_window = 1.5 s"])
            .experimental()
            .tests(&["detail::crosshair_placement"]),
        Metric::new("aim.shot_response_rate", C::Aim, "acquisition", Contextual, Proportion, Neutral)
            .name("Apparitions suivies d'un tir", "Sightings answered with a shot")
            .desc("Part des apparitions en face suivies d'un tir dans la fenêtre : la base du délai avant tir, pour ne pas le lire sur les seuls engagements réussis.", "Share of sightings in front followed by a shot within the window: the base of the time to shot, so that it is not read on successful engagements only.")
            .formula("sightings with a shot / sightings in front")
            .ratio(|c| Comp::ratio(c.detail.samples.reaction.len() as f64, c.detail.crosshair.in_front as f64))
            .sample("sightings", 30)
            .rules(&[Rule::SightingsInFront])
            .params(&["reaction_window = 1.5 s"])
            .experimental(),
        Metric::new("aim.time_to_damage", C::Aim, "acquisition", Contextual, Milliseconds, LowerIsBetter)
            .name("Délai avant les premiers dégâts", "Time to damage")
            .desc("Médiane du temps entre l'apparition d'un adversaire et les premiers dégâts infligés à cet adversaire, dans la fenêtre.", "Median time from an enemy's sighting to the first damage dealt to that enemy, within the window.")
            .formula("median(t_first_damage − t_sighting)")
            .median(|s| &s.damage)
            .sample("sightings with damage", 30)
            .rules(&[Rule::SightingsInFront])
            .params(&["sighting_gap = 0.5 s", "reaction_window = 1.5 s"])
            .experimental()
            .tests(&["detail::crosshair_placement"]),
        Metric::new("aim.damage_response_rate", C::Aim, "acquisition", Contextual, Proportion, HigherIsBetter)
            .name("Apparitions converties en dégâts", "Sightings converted to damage")
            .desc("Part des apparitions en face suivies de dégâts sur cet adversaire dans la fenêtre.", "Share of sightings in front followed by damage to that enemy within the window.")
            .formula("sightings with damage / sightings in front")
            .ratio(|c| Comp::ratio(c.detail.samples.damage.len() as f64, c.detail.crosshair.in_front as f64))
            .sample("sightings", 30)
            .rules(&[Rule::SightingsInFront])
            .experimental(),
        // ── Crosshair ──────────────────────────────────────────────────
        Metric::new("crosshair.sightings", C::Crosshair, "volume", Derived, Count, Neutral)
            .name("Apparitions d'adversaires", "Enemy sightings")
            .desc("Entrées d'un adversaire dans la ligne de vue après au moins 0,5 s hors de vue (géométrie et smokes de la simulation).", "An enemy entering line of sight after at least 0.5 s out of it (simulation geometry and smokes).")
            .formula("Σ sightings")
            .sum(|c| Comp::sum(c.detail.crosshair.sightings as f64))
            .params(&["sighting_gap = 0.5 s"]),
        Metric::new("crosshair.error", C::Crosshair, "preaim", Derived, Degrees, LowerIsBetter)
            .name("Erreur de placement", "Crosshair error")
            .desc("Médiane de l'angle entre la visée et l'œil de l'adversaire à son apparition, atan2(|u×v|, u·v).", "Median angle between the view and the enemy's eye when they appear, atan2(|u×v|, u·v).")
            .formula("median(angle(view, eye_enemy − eye_self))")
            .median(|s| &s.error)
            .sample("sightings", 30)
            .rules(&[Rule::SightingsInFront])
            .tests(&["inference::angle_is_exact_for_small_angles"]),
        Metric::new("crosshair.preaim_rate", C::Crosshair, "preaim", Contextual, Proportion, HigherIsBetter)
            .name("Pré-visée", "Pre-aim rate")
            .desc("Apparitions où la visée était déjà à 5° ou moins de l'œil de l'adversaire. Ne tient pas compte de l'angle que le joueur couvrait volontairement.", "Sightings where the view was already within 5° of the enemy's eye. Does not account for an angle the player chose to cover instead.")
            .formula("sightings with error ≤ 5° / sightings in front")
            .ratio(|c| r(c.detail.crosshair.preaimed, c.detail.crosshair.in_front))
            .sample("sightings", 30)
            .rules(&[Rule::SightingsInFront])
            .params(&["preaim = 5°"])
            .experimental()
            .tests(&["detail::crosshair_placement"]),
        Metric::new("crosshair.pitch_error", C::Crosshair, "height", Derived, Degrees, Neutral)
            .name("Erreur verticale", "Vertical error")
            .desc("Médiane de l'écart vertical signé : positif au-dessus de l'œil, négatif en dessous.", "Median signed vertical offset: positive above the eye, negative below.")
            .formula("median(pitch_view − pitch_target)")
            .median(|s| &s.pitch)
            .sample("sightings", 30)
            .rules(&[Rule::SightingsInFront]),
        Metric::new("crosshair.yaw_error", C::Crosshair, "height", Derived, Degrees, LowerIsBetter)
            .name("Erreur horizontale", "Horizontal error")
            .desc("Médiane de l'écart horizontal absolu (angle replié sur ±180°).", "Median absolute horizontal offset (angle wrapped to ±180°).")
            .formula("median(|wrap(yaw_target − yaw_view)|)")
            .median(|s| &s.yaw)
            .sample("sightings", 30)
            .rules(&[Rule::SightingsInFront]),
        Metric::new("crosshair.too_high_rate", C::Crosshair, "height", Contextual, Proportion, LowerIsBetter)
            .name("Viseur trop haut", "Crosshair too high")
            .desc("Apparitions avec la visée plus de 2° au-dessus de l'œil.", "Sightings with the view more than 2° above the eye.")
            .formula("sightings with pitch error > 2° / sightings in front")
            .ratio(|c| r(c.detail.crosshair.too_high, c.detail.crosshair.in_front))
            .sample("sightings", 30)
            .params(&["height_tolerance = 2°"])
            .experimental(),
        Metric::new("crosshair.too_low_rate", C::Crosshair, "height", Contextual, Proportion, LowerIsBetter)
            .name("Viseur trop bas", "Crosshair too low")
            .desc("Apparitions avec la visée plus de 2° sous l'œil.", "Sightings with the view more than 2° below the eye.")
            .formula("sightings with pitch error < −2° / sightings in front")
            .ratio(|c| r(c.detail.crosshair.too_low, c.detail.crosshair.in_front))
            .sample("sightings", 30)
            .params(&["height_tolerance = 2°"])
            .experimental(),
        // ── Duels (sighting-based) ─────────────────────────────────────
        Metric::new("duels.win_rate", C::Duels, "outcome", Contextual, Proportion, HigherIsBetter)
            .name("Duels gagnés", "Duel win rate")
            .desc("Apparitions en face décidées dans les 3 s : le joueur tue l'adversaire avant d'être tué par lui. Approximation du duel en attendant le moteur de duels.", "Sightings in front decided within 3 s: the player kills the enemy before being killed by them. Approximates a duel until the duel engine exists.")
            .formula("won / (won + lost)")
            .ratio(|c| r(c.detail.crosshair.duels_won, c.detail.crosshair.duels_won + c.detail.crosshair.duels_lost))
            .sample("decided duels", 30)
            .params(&["duel_window = 3 s"])
            .experimental(),
        Metric::new("duels.seen_first_conversion", C::Duels, "outcome", Contextual, Proportion, HigherIsBetter)
            .name("Avantage de vue converti", "Seen-first conversion")
            .desc("Duels gagnés quand le joueur a vu l'adversaire en premier.", "Duels won when the player saw the enemy first.")
            .formula("seen-first won / seen-first decided")
            .ratio(|c| r(c.detail.crosshair.seen_first_won, c.detail.crosshair.seen_first_won + c.detail.crosshair.seen_first_lost))
            .sample("decided duels", 20)
            .experimental(),
        // ── Openings ───────────────────────────────────────────────────
        Metric::new("opening.attempt_rate", C::Opening, "entry", Direct, Proportion, Neutral)
            .name("Ouvertures tentées", "Opening attempts")
            .desc("Rounds où le joueur est impliqué dans le premier kill du round (tueur ou victime).", "Rounds where the player is in the round's first kill (killer or victim).")
            .formula("(opening kills + opening deaths) / Σ rounds")
            .ratio(|c| r(c.detail.entry.attempts, c.stats.rounds))
            .sample("rounds", 50)
            .tests(&["formulas::kast_adr_kd_and_opening"]),
        Metric::new("opening.success_rate", C::Opening, "entry", Direct, Proportion, HigherIsBetter)
            .name("Ouvertures gagnées", "Opening success")
            .desc("Premiers duels du round gagnés.", "First duels of the round won.")
            .formula("opening kills / (opening kills + opening deaths)")
            .ratio(|c| r(c.detail.entry.won, c.detail.entry.attempts))
            .sample("openings", 20)
            .tests(&["formulas::kast_adr_kd_and_opening"]),
        Metric::new("opening.kills", C::Opening, "entry", Direct, Count, HigherIsBetter)
            .name("Kills d'ouverture", "Opening kills")
            .desc("Premiers kills du round.", "First kills of the round.")
            .formula("Σ opening kills")
            .sum(|c| Comp::sum(c.stats.opening_kills as f64)),
        Metric::new("opening.deaths", C::Opening, "entry", Direct, Count, LowerIsBetter)
            .name("Morts d'ouverture", "Opening deaths")
            .desc("Premières morts du round (hors team kill).", "First deaths of the round (team kills excluded).")
            .formula("Σ opening deaths")
            .sum(|c| Comp::sum(c.stats.opening_deaths as f64)),
        // ── Trading ────────────────────────────────────────────────────
        Metric::new("trading.trade_kills_per_round", C::Trading, "trades", Contextual, PerRound, HigherIsBetter)
            .name("Trades par round", "Trade kills per round")
            .desc("Kills qui vengent un coéquipier : la victime avait tué ce coéquipier dans les 5 s. Fenêtre fixe, en attendant la fenêtre dynamique (trajet, visibilité).", "Kills avenging a teammate: the victim had killed that teammate within 5 s. Fixed window until the dynamic one (path, visibility).")
            .formula("Σ trade kills / Σ rounds")
            .ratio(|c| r(c.stats.trade_kills, c.stats.rounds))
            .sample("rounds", 50)
            .params(&["trade_window = 5 s"])
            .tests(&["formulas::trade_within_window_only"]),
        Metric::new("trading.traded_death_rate", C::Trading, "trades", Contextual, Proportion, HigherIsBetter)
            .name("Morts vengées", "Traded deaths")
            .desc("Morts vengées par un coéquipier dans les 5 s.", "Deaths avenged by a teammate within 5 s.")
            .formula("Σ traded deaths / Σ deaths")
            .ratio(|c| r(c.stats.traded_deaths, c.stats.deaths))
            .sample("deaths", 30)
            .params(&["trade_window = 5 s"])
            .tests(&["formulas::trade_within_window_only"]),
        // ── Clutch ─────────────────────────────────────────────────────
        Metric::new("clutch.attempts", C::Clutch, "clutch", Direct, Count, Neutral)
            .name("Clutchs joués", "Clutch attempts")
            .desc("Rounds où le joueur s'est retrouvé seul en vie face à au moins un adversaire ; un épisode compte une fois, à son nombre d'adversaires initial.", "Rounds where the player was the last alive against at least one enemy; an episode counts once, at its initial number of opponents.")
            .formula("Σ clutch episodes")
            .sum(|c| {
                let cl = &c.stats.clutches;
                Comp::sum(cl.iter().map(|x| x.attempts).sum::<u32>() as f64)
                    .with(Dim::ClutchSize, cl.iter().map(|x| (format!("1v{}", x.opponents), [x.attempts as f64, 0.0])))
            })
            .dims(&[Dim::ClutchSize])
            .tests(&["formulas::clutch_detection"]),
        Metric::new("clutch.win_rate", C::Clutch, "clutch", Direct, Proportion, HigherIsBetter)
            .name("Clutchs gagnés", "Clutch win rate")
            .desc("Clutchs dont l'équipe du joueur gagne le round. Non ajusté à la difficulté (1v1 et 1v4 mélangés) : voir la ventilation.", "Clutches whose round the player's side wins. Not adjusted for difficulty (1v1 and 1v4 pooled): see the breakdown.")
            .formula("Σ clutches won / Σ clutch episodes")
            .ratio(|c| {
                let cl = &c.stats.clutches;
                Comp::ratio(cl.iter().map(|x| x.won).sum::<u32>() as f64, cl.iter().map(|x| x.attempts).sum::<u32>() as f64)
                    .with(Dim::ClutchSize, cl.iter().map(|x| (format!("1v{}", x.opponents), [x.won as f64, x.attempts as f64])))
            })
            .dims(&[Dim::ClutchSize])
            .sample("clutches", 20)
            .tests(&["formulas::clutch_detection"]),
        // ── Recoil ─────────────────────────────────────────────────────
        Metric::new("recoil.spray_accuracy", C::Recoil, "spray", Derived, Proportion, HigherIsBetter)
            .name("Précision en spray", "Spray accuracy")
            .desc("Précision des balles de rang 2 et plus d'un spray, ventilée par rang.", "Accuracy of bullets of rank 2 and beyond in a spray, broken down by rank.")
            .formula("enemy hits of rank ≥ 2 / shots of rank ≥ 2")
            .ratio(|c| {
                let (h, s) = c.detail.spray.iter().skip(1).fold((0, 0), |a, b| (a.0 + b.hits, a.1 + b.shots));
                r(h, s).with(Dim::Bullet, by_bullet(c, 1))
            })
            .dims(&[Dim::Bullet])
            .sample("shots", 200)
            .rules(&[Rule::TeammateHitIsMiss])
            .tests(&["detail::movement_spray_and_weapons"]),
        Metric::new("recoil.spray_share", C::Recoil, "spray", Derived, Proportion, Neutral)
            .name("Part des tirs en spray", "Spray share")
            .desc("Part des balles tirées au-delà de la première d'un spray.", "Share of bullets fired beyond the first of a spray.")
            .formula("shots of rank ≥ 2 / Σ shots")
            .ratio(|c| r(c.detail.spray.iter().skip(1).map(|b| b.shots).sum(), c.stats.shots))
            .sample("shots", 200),
        // ── Movement ───────────────────────────────────────────────────
        Metric::new("movement.counter_strafe_rate", C::Movement, "shooting", Contextual, Proportion, HigherIsBetter)
            .name("Contre-strafe", "Counter-strafe rate")
            .desc("Parmi les tirs après un arrêt (au-dessus de la vitesse précise dans les 0,3 s), part où une touche opposée à la vitesse a été tenue pendant l'arrêt.", "Among shots after a stop (above the accurate speed within 0.3 s), share where a key opposed to the velocity was held during the stop.")
            .formula("counter-strafed shots / (counter-strafed + stopped shots)")
            .ratio(|c| r(c.detail.movement.counter_strafe.shots, c.detail.movement.counter_strafe.shots + c.detail.movement.stopped.shots))
            .sample("shots after a stop", 50)
            .params(&["stop_window = 0.3 s", "accurate_speed = accurate_fraction × max_speed (weapon)"])
            .experimental()
            .tests(&["detail::movement_spray_and_weapons"]),
        Metric::new("movement.moving_shot_rate", C::Movement, "shooting", Derived, Proportion, LowerIsBetter)
            .name("Tirs en mouvement", "Moving shots")
            .desc("Balles tirées au-dessus de la vitesse précise de l'arme ou en l'air.", "Bullets fired above the weapon's accurate speed or in the air.")
            .formula("(moving + air shots) / Σ shots")
            .ratio(|c| r(c.detail.movement.moving.shots + c.detail.movement.air.shots, c.stats.shots))
            .sample("shots", 200)
            .tests(&["detail::movement_spray_and_weapons"]),
        Metric::new("movement.accurate_speed_rate", C::Movement, "shooting", Derived, Proportion, HigherIsBetter)
            .name("Tirs à vitesse précise", "Shots at accurate speed")
            .desc("Balles tirées à la vitesse précise de l'arme ou en dessous (seuil réel de la simulation).", "Bullets fired at or under the weapon's accurate speed (the simulation's own threshold).")
            .formula("shots at accurate speed / Σ shots")
            .ratio(|c| r(c.stats.counts.accurate_shots, c.stats.shots))
            .sample("shots", 200),
        Metric::new("movement.speed_at_shot", C::Movement, "shooting", Direct, Speed, LowerIsBetter)
            .name("Vitesse au tir", "Speed at shot")
            .desc("Vitesse horizontale moyenne au moment du tir.", "Mean horizontal speed when firing.")
            .formula("Σ speed at shot / Σ shots")
            .ratio(|c| Comp::ratio(c.stats.counts.speed_sum, c.stats.shots as f64))
            .sample("shots", 200),
        Metric::new("movement.stop_to_shot", C::Movement, "shooting", Derived, Milliseconds, Neutral)
            .name("Délai arrêt → tir", "Stop to shot")
            .desc("Temps moyen entre le dernier tick au-dessus de la vitesse précise et le tir, sur les tirs après un arrêt. Négatif impossible : un tir trop tôt est classé « en mouvement ».", "Mean time from the last tick above the accurate speed to the shot, over shots after a stop. Cannot be negative: a shot too early is classed « moving ».")
            .formula("Σ stop time / shots after a stop")
            .ratio(|c| Comp::ratio(c.detail.movement.stop_ms_sum, c.detail.movement.stops as f64))
            .sample("shots after a stop", 50)
            .params(&["stop_window = 0.3 s"]),
        Metric::new("movement.distance_per_round", C::Movement, "volume", Direct, Distance, Neutral)
            .name("Distance par round", "Distance per round")
            .desc("Distance parcourue sur le plan en round live.", "Distance travelled on the plan in live rounds.")
            .formula("Σ distance / Σ rounds")
            .ratio(|c| Comp::ratio(c.detail.time.distance, c.stats.rounds as f64))
            .sample("rounds", 50),
        time_share("movement.still_share", "Temps immobile", "Time still", |c| Comp::ratio(c.detail.time.still, c.detail.time.alive)),
        time_share("movement.walk_share", "Temps en marche", "Time walking", |c| Comp::ratio(c.detail.time.walk, c.detail.time.alive)),
        time_share("movement.run_share", "Temps en course", "Time running", |c| Comp::ratio(c.detail.time.run, c.detail.time.alive)),
        time_share("movement.crouch_share", "Temps accroupi", "Time crouched", |c| Comp::ratio(c.detail.time.crouch, c.detail.time.alive)),
        time_share("movement.air_share", "Temps en l'air", "Time airborne", |c| Comp::ratio(c.detail.time.air, c.detail.time.alive)),
        time_share("movement.blind_share", "Temps aveuglé", "Time blinded", |c| Comp::ratio(c.detail.time.blind, c.detail.time.alive)).params(&["blind_alpha = 0.5"]),
        time_share("movement.white_share", "Temps écran blanc", "Time fully white", |c| Comp::ratio(c.detail.time.white, c.detail.time.alive)).params(&["white_alpha = 0.95"]),
        // ── Kill context ───────────────────────────────────────────────
        kill_share(Metric::new("kills.through_smoke_share", C::Kills, "context", Derived, Proportion, Neutral).name("Kills à travers une smoke", "Kills through smoke").desc("Kills dont la ligne œil-victime traverse une smoke active.", "Kills whose eye-to-victim line crosses an active smoke.").formula("kills through smoke / Σ kills"), |c| r(c.detail.kills.through_smoke, c.stats.kills)),
        kill_share(Metric::new("kills.while_blind_share", C::Kills, "context", Derived, Proportion, Neutral).name("Kills en étant aveuglé", "Kills while blind").desc("Kills avec l'opacité de flash du tueur au-dessus de 0,5.", "Kills with the killer's flash opacity above 0.5.").formula("kills while blind / Σ kills").params(&["blind_alpha = 0.5"]), |c| r(c.detail.kills.while_blind, c.stats.kills)),
        kill_share(Metric::new("kills.blind_victim_share", C::Kills, "context", Derived, Proportion, Neutral).name("Kills sur victime aveuglée", "Kills on blind enemies").desc("Kills sur une victime aveuglée (opacité > 0,5).", "Kills on a blinded victim (opacity > 0.5).").formula("kills on blind victims / Σ kills").params(&["blind_alpha = 0.5"]), |c| r(c.detail.kills.blind_victim, c.stats.kills)),
        kill_share(Metric::new("kills.airborne_share", C::Kills, "context", Derived, Proportion, Neutral).name("Kills en l'air", "Airborne kills").desc("Kills avec le tueur en l'air.", "Kills with the killer in the air.").formula("airborne kills / Σ kills"), |c| r(c.detail.kills.airborne, c.stats.kills)),
        kill_share(Metric::new("kills.crouched_share", C::Kills, "context", Derived, Proportion, Neutral).name("Kills accroupi", "Crouched kills").desc("Kills avec le tueur accroupi.", "Kills with the killer crouched.").formula("crouched kills / Σ kills"), |c| r(c.detail.kills.crouched, c.stats.kills)),
        kill_share(Metric::new("kills.moving_share", C::Kills, "context", Derived, Proportion, Neutral).name("Kills en mouvement", "Moving kills").desc("Kills dont la balle fatale est tirée au-dessus de la vitesse précise ou en l'air.", "Kills whose killing bullet was fired above the accurate speed or in the air.").formula("moving kills / Σ kills"), |c| r(c.detail.kills.moving, c.stats.kills)),
        kill_share(Metric::new("kills.wallbang_share", C::Kills, "context", Derived, Proportion, Neutral).name("Kills à travers un mur", "Wallbang kills").desc("Kills dont la balle a traversé une surface.", "Kills whose bullet penetrated a surface.").formula("wallbang kills / Σ kills"), |c| r(c.detail.kills.wallbang, c.stats.kills)),
        kill_share(Metric::new("kills.close_share", C::Kills, "distance", Derived, Proportion, Neutral).name("Kills à courte distance", "Close-range kills").desc("Kills à moins de 500 u.", "Kills under 500 u.").formula("kills < 500 u / Σ kills").params(&["close < 500 u"]), |c| r(c.detail.kills.close, c.stats.kills)),
        kill_share(Metric::new("kills.mid_share", C::Kills, "distance", Derived, Proportion, Neutral).name("Kills à moyenne distance", "Mid-range kills").desc("Kills de 500 à 1 500 u.", "Kills from 500 to 1,500 u.").formula("kills in [500, 1500) u / Σ kills").params(&["close < 500 u", "long ≥ 1500 u"]), |c| r(c.detail.kills.mid, c.stats.kills)),
        kill_share(Metric::new("kills.long_share", C::Kills, "distance", Derived, Proportion, Neutral).name("Kills à longue distance", "Long-range kills").desc("Kills à 1 500 u ou plus.", "Kills at 1,500 u or more.").formula("kills ≥ 1500 u / Σ kills").params(&["long ≥ 1500 u"]), |c| r(c.detail.kills.long, c.stats.kills)),
        // ── Weapons ────────────────────────────────────────────────────
        Metric::new("weapons.kill_share", C::Weapons, "usage", Direct, Proportion, Neutral)
            .name("Répartition des kills par arme", "Kills by weapon")
            .desc("Part des kills faite avec chaque arme.", "Share of kills made with each weapon.")
            .formula("kills with weapon / Σ kills")
            .ratio(|c| {
                let k = c.stats.kills as f64;
                Comp::ratio(k, k).with(Dim::Weapon, by_weapon(c, move |w| [w.kills as f64, 0.0]).into_iter().map(|(w, x)| (w, [x[0], k])))
            })
            .dims(&[Dim::Weapon])
            .sample("kills", 20),
        Metric::new("weapons.shot_share", C::Weapons, "usage", Direct, Proportion, Neutral)
            .name("Répartition des tirs par arme", "Shots by weapon")
            .desc("Part des balles tirées avec chaque arme.", "Share of bullets fired with each weapon.")
            .formula("shots with weapon / Σ shots")
            .ratio(|c| {
                let n = c.stats.shots as f64;
                Comp::ratio(n, n).with(Dim::Weapon, by_weapon(c, |w| [w.shots as f64, 0.0]).into_iter().map(|(w, x)| (w, [x[0], n])))
            })
            .dims(&[Dim::Weapon])
            .sample("shots", 200),
        // ── Utility ────────────────────────────────────────────────────
        Metric::new("utility.thrown_per_round", C::Utility, "usage", Direct, PerRound, Neutral)
            .name("Grenades lancées par round", "Grenades thrown per round")
            .desc("Grenades lancées par round, ventilées par type.", "Grenades thrown per round, broken down by kind.")
            .formula("Σ grenades thrown / Σ rounds")
            .ratio(|c| {
                let t = &c.detail.utility.thrown;
                let rounds = c.stats.rounds as f64;
                Comp::ratio(t.values().sum::<u32>() as f64, rounds).with(Dim::Grenade, t.iter().map(|(k, v)| (k.clone(), [*v as f64, rounds])))
            })
            .dims(&[Dim::Grenade])
            .sample("rounds", 50),
        Metric::new("utility.damage_per_round", C::Utility, "damage", Direct, PerRound, HigherIsBetter)
            .name("Dégâts d'utilitaires par round", "Utility damage per round")
            .desc("Dégâts sans zone du corps (grenades, feu) infligés aux adversaires, par round.", "Damage without a hit group (grenades, fire) dealt to enemies, per round.")
            .formula("Σ utility damage / Σ rounds")
            .ratio(|c| r(c.detail.utility.damage, c.stats.rounds))
            .sample("rounds", 50)
            .rules(&[Rule::NoTeamCredit]),
        Metric::new("utility.enemies_flashed_per_round", C::Utility, "flash", Direct, PerRound, HigherIsBetter)
            .name("Adversaires aveuglés par round", "Enemies flashed per round")
            .desc("Adversaires aveuglés par les flashs du joueur, par round.", "Enemies blinded by the player's flashes, per round.")
            .formula("Σ enemies flashed / Σ rounds")
            .ratio(|c| r(c.stats.enemies_flashed, c.stats.rounds))
            .sample("rounds", 50),
        Metric::new("utility.blind_time_per_flash", C::Utility, "flash", Derived, Seconds, HigherIsBetter)
            .name("Aveuglement par flash", "Blind time per flash")
            .desc("Secondes d'aveuglement infligées aux adversaires par flash lancée (durée simulée de l'effet).", "Seconds of blindness dealt to enemies per flash thrown (simulated effect duration).")
            .formula("Σ enemy blind seconds / flashes thrown")
            .ratio(|c| Comp::ratio(c.stats.enemy_flash_seconds, c.detail.utility.thrown.get("flash").copied().unwrap_or(0) as f64))
            .sample("flashes", 20),
        Metric::new("utility.flash_assists", C::Utility, "flash", Contextual, Count, HigherIsBetter)
            .name("Assistances flash", "Flash assists")
            .desc("Kills d'un coéquipier sur un adversaire aveuglé par une flash du joueur.", "Teammate kills on an enemy blinded by the player's flash.")
            .formula("Σ flash assists")
            .sum(|c| Comp::sum(c.detail.utility.flash_assists as f64))
            .params(&["blind_alpha = 0.5 (victim's flash opacity at the kill)"])
            .tests(&["detail::kill_context_entry_and_flash_assist"]),
        Metric::new("utility.teammates_flashed_per_round", C::Utility, "flash", Direct, PerRound, LowerIsBetter)
            .name("Coéquipiers aveuglés par round", "Teammates flashed per round")
            .desc("Coéquipiers aveuglés par les flashs du joueur, par round.", "Teammates blinded by the player's flashes, per round.")
            .formula("Σ teammates flashed / Σ rounds")
            .ratio(|c| r(c.stats.teammates_flashed, c.stats.rounds))
            .sample("rounds", 50),
        Metric::new("utility.unused_value_per_death", C::Utility, "waste", Derived, Credits, LowerIsBetter)
            .name("Utilitaires perdus à la mort", "Unused utility at death")
            .desc("Valeur des grenades encore portées à la mort, par mort (seules les grenades achetées dans le round sont connues).", "Value of grenades still carried at death, per death (only grenades bought in that round are known).")
            .formula("Σ grenade value at death / Σ deaths")
            .ratio(|c| r(c.detail.utility.unused_at_death, c.stats.deaths))
            .sample("deaths", 30),
        // ── Economy ────────────────────────────────────────────────────
        Metric::new("economy.spent_per_round", C::Economy, "spending", Direct, Credits, Neutral)
            .name("Dépenses par round", "Spent per round")
            .desc("Argent dépensé pendant le freeze time, par round.", "Money spent during freeze time, per round.")
            .formula("Σ spent / Σ rounds")
            .ratio(|c| r(c.detail.economy.spent, c.stats.rounds))
            .sample("rounds", 50),
        Metric::new("economy.equipment_per_round", C::Economy, "spending", Direct, Credits, Neutral)
            .name("Équipement engagé par round", "Equipment per round")
            .desc("Valeur de l'équipement porté au passage en live, au prix catalogue.", "Value of the equipment carried when the round goes live, at catalog prices.")
            .formula("Σ equipment value / Σ rounds")
            .ratio(|c| r(c.detail.economy.equipment, c.stats.rounds))
            .sample("rounds", 50),
        Metric::new("economy.damage_per_1000", C::Economy, "efficiency", Derived, Ratio, HigherIsBetter)
            .name("Dégâts pour 1 000 crédits", "Damage per 1,000 credits")
            .desc("Dégâts infligés pour 1 000 crédits d'équipement engagé.", "Damage dealt per 1,000 credits of equipment engaged.")
            .formula("Σ damage / (Σ equipment value / 1000)")
            .ratio(|c| Comp::ratio(c.stats.damage as f64, c.detail.economy.equipment as f64 / 1000.0))
            .sample("rounds", 50),
        Metric::new("economy.value_ratio", C::Economy, "efficiency", Derived, Ratio, HigherIsBetter)
            .name("Valeur tuée / perdue", "Value killed / lost")
            .desc("Valeur d'équipement des adversaires tués rapportée à la valeur perdue à ses propres morts.", "Equipment value of enemies killed over the value lost at one's own deaths.")
            .formula("Σ value killed / Σ value lost")
            .ratio(|c| r(c.detail.economy.value_killed, c.detail.economy.value_lost))
            .sample("deaths", 30),
        Metric::new("economy.buy_share", C::Economy, "buys", Contextual, Proportion, Neutral)
            .name("Types d'achat", "Buy types")
            .desc("Rounds par type d'achat (éco, force, complet) selon la valeur portée au passage en live.", "Rounds by buy type (eco, force, full) from the value carried when the round goes live.")
            .formula("rounds of buy type / Σ rounds")
            .ratio(|c| {
                let total = c.stats.rounds as f64;
                Comp::ratio(total, total).with(Dim::Buy, buys(c, |l| [l.rounds as f64, 0.0]).into_iter().map(|(k, x)| (k, [x[0], total])))
            })
            .dims(&[Dim::Buy])
            .sample("rounds", 50)
            .params(&["eco < helmet + armor", "full ≥ rifle + helmet + armor"]),
        Metric::new("economy.kpr_by_buy", C::Economy, "buys", Derived, PerRound, HigherIsBetter)
            .name("Kills par round selon l'achat", "Kills per round by buy")
            .desc("Kills par round selon le type d'achat du joueur.", "Kills per round by the player's buy type.")
            .formula("Σ kills in buy type / rounds of buy type")
            .ratio(|c| {
                let e = &c.detail.economy;
                Comp::ratio((e.eco.kills + e.force.kills + e.full.kills) as f64, (e.eco.rounds + e.force.rounds + e.full.rounds) as f64)
                    .with(Dim::Buy, buys(c, |l| [l.kills as f64, l.rounds as f64]))
            })
            .dims(&[Dim::Buy])
            .sample("rounds", 50),
        Metric::new("economy.adr_by_buy", C::Economy, "buys", Derived, PerRound, HigherIsBetter)
            .name("ADR par type d'achat", "ADR by buy")
            .desc("Dégâts par round selon le type d'achat du joueur.", "Damage per round by the player's buy type.")
            .formula("Σ damage in buy type / rounds of buy type")
            .ratio(|c| {
                let e = &c.detail.economy;
                Comp::ratio((e.eco.damage + e.force.damage + e.full.damage) as f64, (e.eco.rounds + e.force.rounds + e.full.rounds) as f64)
                    .with(Dim::Buy, buys(c, |l| [l.damage as f64, l.rounds as f64]))
            })
            .dims(&[Dim::Buy])
            .sample("rounds", 50),
    ];
    // Planned: declared so that the catalog shows what is coming and why it
    // is not there yet; never displayed as a value.
    let p = &mut v;
    use Category as K;
    for m in [
        planned(
            "aim.time_to_kill",
            K::Aim,
            "acquisition",
            Derived,
            Milliseconds,
            LowerIsBetter,
            "Temps pour tuer",
            "Time to kill",
            &[B::VisibilityEngine],
        ),
        planned(
            "aim.acquisition_time",
            K::Aim,
            "acquisition",
            Contextual,
            Milliseconds,
            LowerIsBetter,
            "Temps d'acquisition",
            "Target acquisition time",
            &[B::AimTrajectory, B::VisibilityEngine],
        ),
        planned(
            "aim.target_switch_time",
            K::Aim,
            "acquisition",
            Contextual,
            Milliseconds,
            LowerIsBetter,
            "Changement de cible",
            "Target switching time",
            &[B::AimTrajectory, B::DuelEngine],
        ),
        planned(
            "aim.min_hitbox_error",
            K::Aim,
            "precision",
            Derived,
            Degrees,
            LowerIsBetter,
            "Erreur vers la hitbox visible",
            "Error to nearest visible hitbox",
            &[B::VisibilityEngine],
        ),
        planned(
            "aim.angular_size",
            K::Aim,
            "precision",
            Derived,
            Degrees,
            Neutral,
            "Taille angulaire de la cible",
            "Target angular size",
            &[B::VisibilityEngine],
        ),
        planned(
            "aim.flick_speed",
            K::Aim,
            "flick",
            Derived,
            Degrees,
            HigherIsBetter,
            "Vitesse de flick",
            "Flick speed",
            &[B::AimTrajectory],
        ),
        planned(
            "aim.flick_accuracy",
            K::Aim,
            "flick",
            Derived,
            Proportion,
            HigherIsBetter,
            "Précision des flicks",
            "Flick accuracy",
            &[B::AimTrajectory],
        ),
        planned(
            "aim.overshoot",
            K::Aim,
            "flick",
            Derived,
            Degrees,
            LowerIsBetter,
            "Dépassement",
            "Overshoot",
            &[B::AimTrajectory],
        ),
        planned(
            "aim.undershoot",
            K::Aim,
            "flick",
            Derived,
            Degrees,
            LowerIsBetter,
            "Sous-visée",
            "Undershoot",
            &[B::AimTrajectory],
        ),
        planned(
            "aim.correction_count",
            K::Aim,
            "flick",
            Derived,
            Count,
            LowerIsBetter,
            "Corrections",
            "Correction count",
            &[B::AimTrajectory],
        ),
        planned(
            "aim.path_efficiency",
            K::Aim,
            "flick",
            Derived,
            Proportion,
            HigherIsBetter,
            "Efficacité de trajectoire de visée",
            "Aim path efficiency",
            &[B::AimTrajectory],
        ),
        planned(
            "aim.tracking_rms_error",
            K::Aim,
            "tracking",
            Derived,
            Degrees,
            LowerIsBetter,
            "Erreur RMS de tracking",
            "Tracking RMS error",
            &[B::AimTrajectory, B::VisibilityEngine],
        ),
        planned(
            "aim.tracking_lag",
            K::Aim,
            "tracking",
            Derived,
            Milliseconds,
            LowerIsBetter,
            "Retard de tracking",
            "Tracking lag",
            &[B::AimTrajectory],
        ),
        planned(
            "aim.time_on_target",
            K::Aim,
            "tracking",
            Derived,
            Proportion,
            HigherIsBetter,
            "Temps sur la cible",
            "Time on target",
            &[B::AimTrajectory, B::VisibilityEngine],
        ),
        planned(
            "crosshair.angle_readiness",
            K::Crosshair,
            "preaim",
            Contextual,
            Proportion,
            HigherIsBetter,
            "Préparation des angles",
            "Angle readiness",
            &[B::Navmesh, B::InformationState],
        ),
        planned(
            "crosshair.relevant_angle_coverage",
            K::Crosshair,
            "preaim",
            Contextual,
            Proportion,
            HigherIsBetter,
            "Couverture des angles pertinents",
            "Relevant angle coverage",
            &[B::Navmesh, B::InformationState],
        ),
        planned(
            "crosshair.unnecessary_movement",
            K::Crosshair,
            "preaim",
            Contextual,
            Degrees,
            LowerIsBetter,
            "Mouvements de visée inutiles",
            "Unnecessary aim movement",
            &[B::AimTrajectory, B::InformationState],
        ),
        planned(
            "recoil.residual_error",
            K::Recoil,
            "compensation",
            Derived,
            Degrees,
            LowerIsBetter,
            "Erreur résiduelle de recul",
            "Recoil residual error",
            &[B::RecoilDecomposition],
        ),
        planned(
            "recoil.vertical_control",
            K::Recoil,
            "compensation",
            Derived,
            Degrees,
            LowerIsBetter,
            "Contrôle vertical",
            "Vertical control",
            &[B::RecoilDecomposition],
        ),
        planned(
            "recoil.horizontal_control",
            K::Recoil,
            "compensation",
            Derived,
            Degrees,
            LowerIsBetter,
            "Contrôle horizontal",
            "Horizontal control",
            &[B::RecoilDecomposition],
        ),
        planned(
            "recoil.overcompensation_rate",
            K::Recoil,
            "compensation",
            Derived,
            Proportion,
            LowerIsBetter,
            "Surcompensation",
            "Overcompensation rate",
            &[B::RecoilDecomposition],
        ),
        planned(
            "recoil.spray_transfer_time",
            K::Recoil,
            "spray",
            Derived,
            Milliseconds,
            LowerIsBetter,
            "Transfert de spray",
            "Spray transfer time",
            &[B::RecoilDecomposition, B::DuelEngine],
        ),
        planned(
            "recoil.unnecessary_bullets",
            K::Recoil,
            "discipline",
            Contextual,
            PerRound,
            LowerIsBetter,
            "Balles inutiles",
            "Unnecessary bullets",
            &[B::DuelEngine],
        ),
        planned(
            "movement.counter_strafe_timing",
            K::Movement,
            "shooting",
            Derived,
            Milliseconds,
            Neutral,
            "Timing du contre-strafe",
            "Counter-strafe timing error",
            &[B::AimTrajectory],
        ),
        planned(
            "movement.peek_exposure",
            K::Movement,
            "peek",
            Derived,
            Milliseconds,
            LowerIsBetter,
            "Exposition au peek",
            "Peek exposure time",
            &[B::VisibilityEngine],
        ),
        planned(
            "movement.path_efficiency",
            K::Movement,
            "routes",
            Contextual,
            Proportion,
            HigherIsBetter,
            "Efficacité des trajets",
            "Path efficiency",
            &[B::Navmesh],
        ),
        planned(
            "movement.predictability",
            K::Movement,
            "routes",
            Contextual,
            Proportion,
            LowerIsBetter,
            "Prévisibilité des déplacements",
            "Movement predictability",
            &[B::Navmesh, B::HumanData],
        ),
        planned(
            "duels.expected_wins",
            K::Duels,
            "model",
            Probabilistic,
            Count,
            Neutral,
            "Duels attendus (xD)",
            "Expected duel wins (xD)",
            &[B::DuelEngine, B::DuelModel],
        ),
        planned(
            "duels.wins_above_expected",
            K::Duels,
            "model",
            Probabilistic,
            Count,
            HigherIsBetter,
            "Duels au-dessus de l'attendu",
            "Duel wins above expected",
            &[B::DuelEngine, B::DuelModel],
        ),
        planned(
            "duels.favorable_conversion",
            K::Duels,
            "model",
            Probabilistic,
            Proportion,
            HigherIsBetter,
            "Conversion des duels favorables",
            "Favorable duel conversion",
            &[B::DuelModel],
        ),
        planned(
            "duels.unfavorable_conversion",
            K::Duels,
            "model",
            Probabilistic,
            Proportion,
            HigherIsBetter,
            "Conversion des duels défavorables",
            "Unfavorable duel conversion",
            &[B::DuelModel],
        ),
        planned(
            "duels.selection_quality",
            K::Duels,
            "model",
            Probabilistic,
            Score,
            HigherIsBetter,
            "Choix des duels",
            "Duel selection quality",
            &[B::DuelModel],
        ),
        planned(
            "trading.opportunities",
            K::Trading,
            "dynamic",
            Contextual,
            Count,
            Neutral,
            "Occasions de trade",
            "Trade opportunities",
            &[B::Navmesh, B::VisibilityEngine],
        ),
        planned(
            "trading.attempt_rate",
            K::Trading,
            "dynamic",
            Contextual,
            Proportion,
            HigherIsBetter,
            "Tentatives de trade",
            "Trade attempt rate",
            &[B::Navmesh, B::VisibilityEngine],
        ),
        planned(
            "trading.reaction_time",
            K::Trading,
            "dynamic",
            Contextual,
            Milliseconds,
            LowerIsBetter,
            "Réaction au trade",
            "Trade reaction time",
            &[B::Navmesh],
        ),
        planned(
            "trading.tradeable_death_rate",
            K::Trading,
            "dynamic",
            Contextual,
            Proportion,
            HigherIsBetter,
            "Morts tradables",
            "Tradeable death rate",
            &[B::Navmesh, B::VisibilityEngine],
        ),
        planned(
            "clutch.expected_winrate",
            K::Clutch,
            "model",
            Probabilistic,
            Proportion,
            Neutral,
            "Clutch attendu (xC)",
            "Expected clutch win rate (xC)",
            &[B::RoundModel],
        ),
        planned(
            "clutch.above_expected",
            K::Clutch,
            "model",
            Probabilistic,
            Count,
            HigherIsBetter,
            "Clutchs au-dessus de l'attendu",
            "Clutch above expected",
            &[B::RoundModel],
        ),
        planned(
            "positioning.exposure",
            K::Positioning,
            "exposure",
            Contextual,
            Score,
            LowerIsBetter,
            "Exposition",
            "Exposure score",
            &[B::Navmesh, B::VisibilityEngine],
        ),
        planned(
            "positioning.cover_availability",
            K::Positioning,
            "cover",
            Contextual,
            Proportion,
            HigherIsBetter,
            "Couverture disponible",
            "Cover availability",
            &[B::Navmesh],
        ),
        planned(
            "positioning.isolation_time",
            K::Positioning,
            "spacing",
            Contextual,
            Seconds,
            LowerIsBetter,
            "Temps isolé",
            "Isolation time",
            &[B::Navmesh],
        ),
        planned(
            "positioning.tradeability",
            K::Positioning,
            "spacing",
            Contextual,
            Proportion,
            HigherIsBetter,
            "Tradabilité",
            "Tradeability",
            &[B::Navmesh, B::VisibilityEngine],
        ),
        planned(
            "positioning.crossfire_quality",
            K::Positioning,
            "spacing",
            Contextual,
            Score,
            HigherIsBetter,
            "Qualité des crossfires",
            "Crossfire quality",
            &[B::Navmesh, B::VisibilityEngine],
        ),
        planned(
            "positioning.overextension",
            K::Positioning,
            "risk",
            Contextual,
            Proportion,
            LowerIsBetter,
            "Surextension",
            "Overextension",
            &[B::Navmesh, B::InformationState],
        ),
        planned(
            "teamplay.interference_score",
            K::Teamplay,
            "interference",
            Contextual,
            Score,
            LowerIsBetter,
            "Interférence entre alliés (TIS)",
            "Teammate Interference Score",
            &[B::Navmesh, B::VisibilityEngine],
        ),
        planned(
            "teamplay.synergy",
            K::Teamplay,
            "synergy",
            Probabilistic,
            Score,
            HigherIsBetter,
            "Synergie",
            "Team synergy",
            &[B::HumanData],
        ),
        planned(
            "teamplay.ping_accuracy",
            K::Teamplay,
            "comms",
            Contextual,
            Proportion,
            HigherIsBetter,
            "Précision des pings",
            "Ping accuracy",
            &[B::CommsEvents],
        ),
        planned(
            "space.created",
            K::Space,
            "control",
            Contextual,
            Score,
            HigherIsBetter,
            "Espace créé",
            "Space created",
            &[B::Navmesh, B::InformationState],
        ),
        planned(
            "space.secured",
            K::Space,
            "control",
            Contextual,
            Score,
            HigherIsBetter,
            "Espace sécurisé",
            "Space secured",
            &[B::Navmesh],
        ),
        planned(
            "space.territory_progression",
            K::Space,
            "control",
            Contextual,
            Score,
            HigherIsBetter,
            "Progression territoriale",
            "Territory progression",
            &[B::Navmesh],
        ),
        planned(
            "utility.smoke_coverage",
            K::Utility,
            "smoke",
            Contextual,
            Seconds,
            HigherIsBetter,
            "Lignes bloquées par smoke",
            "Smoke line blocking",
            &[B::VisibilityEngine, B::Navmesh],
        ),
        planned(
            "utility.flash_conversion",
            K::Utility,
            "flash",
            Contextual,
            Proportion,
            HigherIsBetter,
            "Conversion des flashs",
            "Flash conversion",
            &[B::DuelEngine],
        ),
        planned(
            "utility.lineup_training_success",
            K::Utility,
            "lineups",
            Direct,
            Proportion,
            HigherIsBetter,
            "Réussite des lineups à l'entraînement",
            "Lineup training success",
            &[B::TrainingAttempts],
        ),
        planned(
            "utility.lineups_mastered",
            K::Utility,
            "lineups",
            Derived,
            Count,
            HigherIsBetter,
            "Lineups maîtrisés",
            "Lineups mastered",
            &[B::TrainingAttempts],
        ),
        planned(
            "utility.overlap",
            K::Utility,
            "waste",
            Contextual,
            Proportion,
            LowerIsBetter,
            "Utilitaires redondants",
            "Utility overlap",
            &[B::VisibilityEngine],
        ),
        planned(
            "economy.purchase_decision_quality",
            K::Economy,
            "decisions",
            Counterfactual,
            Score,
            HigherIsBetter,
            "Qualité des achats",
            "Purchase decision quality",
            &[B::RoundModel, B::HumanData],
        ),
        planned(
            "economy.upset_rate",
            K::Economy,
            "outcome",
            Probabilistic,
            Proportion,
            HigherIsBetter,
            "Victoires à désavantage économique",
            "Economic upset rate",
            &[B::RoundModel],
        ),
        planned(
            "impact.wpa",
            K::Impact,
            "wpa",
            Probabilistic,
            Score,
            HigherIsBetter,
            "Probabilité de victoire ajoutée (WPA)",
            "Win Probability Added",
            &[B::RoundModel],
        ),
        planned(
            "impact.kill_value",
            K::Impact,
            "wpa",
            Probabilistic,
            Score,
            HigherIsBetter,
            "Valeur des kills",
            "Kill value",
            &[B::RoundModel],
        ),
        planned(
            "impact.death_cost",
            K::Impact,
            "wpa",
            Probabilistic,
            Score,
            LowerIsBetter,
            "Coût des morts",
            "Death cost",
            &[B::RoundModel],
        ),
        planned(
            "impact.high_leverage",
            K::Impact,
            "wpa",
            Probabilistic,
            Score,
            HigherIsBetter,
            "Impact dans les moments décisifs",
            "High-leverage impact",
            &[B::RoundModel],
        ),
        planned(
            "objective.plant_rate",
            K::Objective,
            "bomb",
            Direct,
            Proportion,
            Neutral,
            "Poses de bombe",
            "Plant rate",
            &[B::History],
        ),
        planned(
            "objective.defuse_rate",
            K::Objective,
            "bomb",
            Direct,
            Proportion,
            Neutral,
            "Désamorçages",
            "Defuse rate",
            &[B::History],
        ),
        planned(
            "awareness.unaddressed_threats",
            K::Awareness,
            "threats",
            Contextual,
            PerRound,
            LowerIsBetter,
            "Menaces visibles non traitées",
            "Unaddressed visible threats",
            &[B::VisibilityEngine, B::InformationState],
        ),
        planned(
            "awareness.audio_cue_response",
            K::Awareness,
            "audio",
            Contextual,
            Milliseconds,
            LowerIsBetter,
            "Réaction aux sons",
            "Audio cue response",
            &[B::InformationState],
        ),
        planned(
            "decision.rotation_timing",
            K::Decision,
            "rotation",
            Contextual,
            Seconds,
            Neutral,
            "Timing des rotations",
            "Rotation timing",
            &[B::Navmesh, B::InformationState],
        ),
        planned(
            "decision.regret",
            K::Decision,
            "counterfactual",
            Counterfactual,
            Score,
            LowerIsBetter,
            "Regret décisionnel",
            "Decision regret",
            &[B::RoundModel, B::InformationState, B::HumanData],
        ),
        planned(
            "death.primary_cause",
            K::DeathAnalysis,
            "causes",
            Contextual,
            Proportion,
            Neutral,
            "Causes de mort",
            "Death causes",
            &[B::DuelEngine, B::AnnotatedData],
        ),
        planned(
            "adapt.position_diversity",
            K::Adaptability,
            "diversity",
            Derived,
            Proportion,
            Neutral,
            "Diversité des positions",
            "Position diversity",
            &[B::Navmesh],
        ),
        planned(
            "adapt.predictability",
            K::Adaptability,
            "predictability",
            Probabilistic,
            Proportion,
            LowerIsBetter,
            "Prévisibilité tactique",
            "Tactical predictability",
            &[B::Navmesh, B::HumanData],
        ),
        planned(
            "progression.skill_growth",
            K::Progression,
            "trend",
            Derived,
            Score,
            HigherIsBetter,
            "Vitesse de progression",
            "Skill growth rate",
            &[B::History, B::HumanData],
        ),
        planned(
            "progression.training_transfer",
            K::Progression,
            "training",
            Derived,
            Score,
            HigherIsBetter,
            "Transfert de l'entraînement",
            "Training transfer",
            &[B::History, B::HumanData],
        ),
        planned(
            "technical.fps_p1_low",
            K::Technical,
            "client",
            Direct,
            Count,
            HigherIsBetter,
            "FPS 1 % low",
            "FPS 1% low",
            &[B::ClientTelemetry],
        ),
        planned(
            "technical.frametime_p99",
            K::Technical,
            "client",
            Direct,
            Milliseconds,
            LowerIsBetter,
            "Frametime P99",
            "Frametime P99",
            &[B::ClientTelemetry],
        ),
        planned(
            "technical.ping",
            K::Technical,
            "network",
            Direct,
            Milliseconds,
            LowerIsBetter,
            "Ping",
            "Ping",
            &[B::ClientTelemetry],
        ),
        planned(
            "technical.packet_loss",
            K::Technical,
            "network",
            Direct,
            Proportion,
            LowerIsBetter,
            "Perte de paquets",
            "Packet loss",
            &[B::ClientTelemetry],
        ),
        planned(
            "rating.s_aim",
            K::Rating,
            "components",
            Derived,
            Score,
            HigherIsBetter,
            "S-Aim",
            "S-Aim",
            &[B::HumanData],
        ),
        planned(
            "rating.s_position",
            K::Rating,
            "components",
            Contextual,
            Score,
            HigherIsBetter,
            "S-Position",
            "S-Position",
            &[B::Navmesh, B::HumanData],
        ),
        planned(
            "rating.s_impact",
            K::Rating,
            "components",
            Probabilistic,
            Score,
            HigherIsBetter,
            "S-Impact",
            "S-Impact",
            &[B::RoundModel],
        ),
    ] {
        p.push(m);
    }
    for m in adv_defs::defs() {
        match v.iter().position(|x| x.id == m.id) {
            Some(i) => v[i] = m,
            None => v.push(m),
        }
    }
    for m in &mut v {
        if m.description.fr.is_empty() {
            m.description = Text {
                fr: "Prévue : pas encore calculée (voir « bloquée par »).",
                en: "Planned: not computed yet (see « blocked by »).",
            };
        }
        if m.status == Status::Planned && m.computed() {
            m.status = Status::Tested;
        }
    }
    v.into_iter().map(Metric::finish).collect()
}

/// Components of every computed metric for one player of one match.
pub fn components(c: &Ctx) -> (BTreeMap<String, Comp>, BTreeMap<String, Vec<f32>>) {
    let mut comps = BTreeMap::new();
    let mut samples = BTreeMap::new();
    for m in metrics() {
        match m.source {
            Source::None => {}
            Source::Comp(f) => {
                comps.insert(m.id.to_string(), f(c));
            }
            Source::Samples(f) => {
                samples.insert(m.id.to_string(), f(&c.detail.samples).clone());
            }
            Source::Score => {}
            Source::Adv => {
                if let Some(a) = c.adv {
                    if let Some(x) = a.comps.get(m.id) {
                        comps.insert(m.id.to_string(), x.clone());
                    }
                    if let Some(x) = a.samples.get(m.id) {
                        samples.insert(m.id.to_string(), x.clone());
                    }
                }
            }
        }
    }
    (comps, samples)
}

#[derive(Serialize)]
struct CategoryOut {
    id: Category,
    name: Text,
}

#[derive(Serialize)]
pub struct Catalog {
    pub catalog_version: u32,
    pub analysis_version: u32,
    categories: Vec<CategoryOut>,
    pub metrics: Vec<Metric>,
}

pub fn catalog() -> Catalog {
    Catalog {
        catalog_version: CATALOG_VERSION,
        analysis_version: crate::model::ANALYSIS_VERSION,
        categories: Category::ALL
            .iter()
            .map(|c| {
                let (fr, en) = c.names();
                CategoryOut {
                    id: *c,
                    name: Text { fr, en },
                }
            })
            .collect(),
        metrics: metrics().to_vec(),
    }
}

fn label<T: Serialize>(x: &T) -> String {
    serde_json::to_value(x)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Counts by status, for reports.
pub fn status_counts() -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for m in metrics() {
        *out.entry(label(&m.status)).or_insert(0) += 1;
    }
    out
}

/// `docs/metrics.md`, generated from the registry (French, the docs' language).
pub fn markdown() -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let counts = status_counts();
    let n = |k: &str| counts.get(k).copied().unwrap_or(0);
    let _ = writeln!(s, "# Registre des métriques\n");
    let _ = writeln!(
        s,
        "Fichier généré par `tests/registry.rs` depuis `crates/ps-analytics/src/registry.rs` : ne pas modifier à la main (`UPDATE_DOCS=1 cargo test --release --test registry`).\n"
    );
    let _ = writeln!(
        s,
        "Catalogue v{CATALOG_VERSION}, analyse v{}. **{}** métriques déclarées : **{}** testées, **{}** expérimentales, **{}** en attente de données, **{}** prévues (non calculées).\n",
        crate::model::ANALYSIS_VERSION,
        metrics().len(),
        n("tested"),
        n("experimental"),
        n("needs_data"),
        n("planned")
    );
    s.push_str(
        "## Lire ce registre\n\n\
         - **Classe** : `direct` (A, observé), `derived` (B, calcul déterministe), `contextual` (C, règles d'interprétation documentées), `probabilistic` (D, modèle calibré), `counterfactual` (E, alternative non observée). Les classes C à E ne sont jamais présentées comme des certitudes.\n\
         - **État** : `tested` (calculée, vérifiée contre un calcul à la main), `experimental` (calculée, seuils non validés sur des matchs humains), `needs_data` (infrastructure prête, population humaine nécessaire), `planned` (déclarée, non calculée : jamais affichée comme une valeur, encore moins 0).\n\
         - **Agrégation** : `sum` (Σn), `ratio` (Σn / Σd sur les matchs, jamais une moyenne de ratios), `median` (médiane des observations mises en commun).\n\
         - **Intervalle** (site, sur plusieurs matchs) : `proportion` et `rate` → ratio groupé par match (linéarisation), Wilson à l'intérieur d'un seul match pour une proportion ; `median` → statistiques d'ordre. Voir [inference.md](inference.md).\n\
         - **Échantillon minimal** : sous ce nombre d'observations, la valeur est affichée mais n'est ni comparée ni classée.\n\n\
         ## Règles communes\n\n\
         | Règle | Sens |\n|---|---|\n\
         | `live_rounds_only` | Seuls les événements entre le passage en live et la fin du round comptent (ni warmup, ni freeze time) |\n\
         | `no_team_credit` | Un team kill n'est jamais un kill, des dégâts alliés jamais des dégâts |\n\
         | `teammate_hit_is_miss` | Une touche sur un coéquipier est un raté |\n\
         | `bots_are_test_data` | Les matchs de bots sont des données de développement, jamais classées |\n\
         | `sightings_in_front` | Seules les apparitions d'un adversaire devant le joueur (erreur < 90°) |\n\n",
    );
    for cat in Category::ALL {
        let ms: Vec<&Metric> = metrics().iter().filter(|m| m.category == cat).collect();
        if ms.is_empty() {
            continue;
        }
        let _ = writeln!(s, "## {}\n", cat.names().0);
        s.push_str("| Id | Nom | Classe | État | Unité | Agrégation | Formule | Échantillon (min) | Paramètres / bloquée par |\n|---|---|---|---|---|---|---|---|---|\n");
        for m in ms {
            let extra = if m.blocked_by.is_empty() {
                m.parameters.join(" ; ")
            } else {
                m.blocked_by
                    .iter()
                    .map(label)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let sample = if m.sample_unit.is_empty() {
                "—".to_string()
            } else {
                format!("{} ({})", m.sample_unit, m.min_sample)
            };
            let _ = writeln!(
                s,
                "| `{}` | {} | {} | {} | {} | {} | {} | {} | {} |",
                m.id,
                m.name.fr,
                label(&m.class),
                label(&m.status),
                label(&m.unit),
                if m.computed() {
                    label(&m.aggregation)
                } else {
                    "—".into()
                },
                if m.formula.is_empty() {
                    "—".into()
                } else {
                    format!("`{}`", m.formula.replace('|', "\\|"))
                },
                sample,
                if extra.is_empty() {
                    "—".into()
                } else {
                    extra
                },
            );
        }
        s.push('\n');
    }
    s
}

/// Engine that produces a metric's components (for the traceability matrix).
fn engine(m: &Metric) -> &'static str {
    match m.source {
        Source::None => "—",
        Source::Comp(_) | Source::Samples(_) => "stats.rs / detail.rs",
        Source::Score => "scores.rs",
        Source::Adv => match m.category {
            Category::Aim | Category::Crosshair | Category::Recoil => "aim.rs",
            Category::Duels => "duel.rs",
            Category::Impact | Category::Clutch => "winprob.rs",
            Category::Awareness => "info.rs + tactics.rs",
            Category::Rating => "rating.rs",
            Category::Trading => "info.rs + aim.rs",
            _ => "tactics.rs / adv.rs",
        },
    }
}

/// `docs/metric-matrix.md`: metric → data → source → precision → algorithm
/// → test, generated from the registry.
pub fn matrix_markdown() -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = writeln!(s, "# Matrice de traçabilité des métriques\n");
    let _ = writeln!(
        s,
        "Fichier généré depuis le registre (`UPDATE_DOCS=1 cargo test --release --test registry`). Données : toutes les métriques sont calculées sur la re-simulation déterministe du replay (état autoritaire du serveur). Précision : classe scientifique et état (voir [metrics.md](metrics.md)).\n"
    );
    s.push_str("| Métrique | Données (unité d'échantillon) | Source (moteur) | Précision | Algorithme | Tests |\n|---|---|---|---|---|---|\n");
    for m in metrics() {
        let algo = if m.formula.is_empty() {
            format!(
                "prévue, bloquée par {}",
                m.blocked_by
                    .iter()
                    .map(label)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        } else if m.parameters.is_empty() {
            format!("`{}`", m.formula.replace('|', "\\|"))
        } else {
            format!(
                "`{}` ; {}",
                m.formula.replace('|', "\\|"),
                m.parameters.join(" ; ").replace('|', "\\|")
            )
        };
        let _ = writeln!(
            s,
            "| `{}` | {} | {} | {} / {} | {} | {} |",
            m.id,
            if m.sample_unit.is_empty() {
                "—"
            } else {
                m.sample_unit
            },
            engine(m),
            label(&m.class),
            label(&m.status),
            algo,
            if m.tests.is_empty() {
                "—".to_string()
            } else {
                m.tests.join(", ")
            },
        );
    }
    s
}

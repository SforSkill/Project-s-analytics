//! Advanced analysis (analysis v4): runs the aim, duel, win-probability,
//! information and tactical engines on a match and turns their output into
//! the additive components of the registry metrics declared in
//! [`defs`] (per player), plus the match-level lists the match page draws
//! (duels, WPA timeline, death analyses, incidents, heatmaps).
//!
//! Components follow the registry rules: a ratio is `(n, d)` summed over
//! matches, a median pools samples, a survival median pools samples where a
//! censored observation is stored as `−(ms) − 0.5` (Kaplan–Meier on the site,
//! `docs/metrics.md`). A metric whose model is missing gets no component: it
//! is unavailable, never 0.

use crate::aim::{self, Engagement, ShotError, Spray, Timed};
use crate::duel::{self, Duel, PlayerDuels};
use crate::info::InfoIndex;
use crate::model::*;
use crate::models::{ModelSet, ModelStatus};
use crate::rating::{RatingV2, V2Inputs, rating_v2};
use crate::registry::{Comp, Dim};
use crate::state::{Timers, sample_at, side_index};
use crate::stats::live_rounds;
use crate::tactics::{
    self, Cause, DeathAnalysis, DeathPosition, Heatmap, Incident, IncidentKind, Space,
};
use crate::winprob::{self, ClutchX, PlayerWpa, Wpa};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a model-based value was computed with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelRef {
    pub id: String,
    pub version: String,
    pub status: ModelStatus,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerAdvanced {
    pub comps: BTreeMap<String, Comp>,
    pub samples: BTreeMap<String, Vec<f32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating_v2: Option<RatingV2>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdvancedMatch {
    pub players: Vec<PlayerAdvanced>,
    pub duels: Vec<Duel>,
    /// Duel matrix: one line per pair that met, `a < b`.
    pub duel_matrix: Vec<DuelPair>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wpa: Option<Wpa>,
    pub clutches: Vec<ClutchX>,
    pub deaths: Vec<DeathAnalysis>,
    pub incidents: Vec<Incident>,
    pub heatmaps: Vec<Heatmap>,
    /// Key moments of each round (`timeline.rs`).
    #[serde(default)]
    pub timeline: Vec<crate::timeline::Annotation>,
    pub models: Vec<ModelRef>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DuelPair {
    pub a: Pid,
    pub b: Pid,
    pub a_wins: u32,
    pub b_wins: u32,
    pub undecided: u32,
}

pub fn duel_matrix(duels: &[Duel]) -> Vec<DuelPair> {
    let mut m: BTreeMap<(Pid, Pid), DuelPair> = BTreeMap::new();
    for d in duels {
        let e = m.entry((d.a, d.b)).or_insert(DuelPair {
            a: d.a,
            b: d.b,
            ..Default::default()
        });
        match d.winner {
            Some(w) if w == d.a => e.a_wins += 1,
            Some(_) => e.b_wins += 1,
            None => e.undecided += 1,
        }
    }
    m.into_values().collect()
}

/// Two deaths (or kills) closer than this on the ground plane are "the same spot".
pub const REPEAT_RADIUS: f32 = 400.0;

fn dist_xz(a: &Pos, b: &Pos) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Encodes a censored duration for a survival-median sample.
pub fn km_sample(t: Timed, rate: f64) -> f32 {
    let ms = (t.ticks as f64 * 1000.0 / rate) as f32;
    if t.observed { ms } else { -ms - 0.5 }
}

struct Acc<'a> {
    p: &'a mut PlayerAdvanced,
}

impl Acc<'_> {
    fn sum(&mut self, id: &str, n: f64) {
        self.p.comps.insert(
            id.into(),
            Comp {
                n,
                ..Default::default()
            },
        );
    }
    fn ratio(&mut self, id: &str, n: f64, d: f64) {
        self.p.comps.insert(
            id.into(),
            Comp {
                n,
                d: Some(d),
                ..Default::default()
            },
        );
    }
    fn ratio_by(&mut self, id: &str, n: f64, d: f64, dim: Dim, by: BTreeMap<String, [f64; 2]>) {
        let mut c = Comp {
            n,
            d: Some(d),
            ..Default::default()
        };
        if !by.is_empty() {
            c.by.insert(dim, by);
        }
        self.p.comps.insert(id.into(), c);
    }
    fn samples(&mut self, id: &str, v: Vec<f32>) {
        self.p.samples.insert(id.into(), v);
    }
}

fn speed_at(log: &MatchLog, pid: Pid, tick: u32) -> Option<f32> {
    let tr = &log.track;
    let i = tr.samples.partition_point(|(t, _)| *t <= tick);
    if i < 2 {
        return None;
    }
    let (t1, r1) = &tr.samples[i - 1];
    let (t0, r0) = &tr.samples[i - 2];
    let (a, c) = (r0.get(pid as usize)?, r1.get(pid as usize)?);
    let dt = (t1 - t0) as f32 / log.tick_rate as f32;
    (dt > 0.0).then(|| ((c.pos[0] - a.pos[0]).powi(2) + (c.pos[2] - a.pos[2]).powi(2)).sqrt() / dt)
}

/// Runs every engine. `prices` maps a weapon id (`WeaponId.0`) to its price.
pub fn advanced(
    log: &MatchLog,
    timers: Timers,
    models: Option<&ModelSet>,
    prices: &dyn Fn(u8) -> f64,
) -> AdvancedMatch {
    let rate = log.tick_rate as f64;
    let duel_window = (DUEL_WINDOW_S * rate).round() as u32;
    let ms = |t: u32| (t as f64 * 1000.0 / rate) as f32;
    let n = log.players.len();
    let info = InfoIndex::new(log);
    let eng = aim::engagements(log);
    let extra = crate::extra::extras(log, &eng);
    let shot_err = aim::shot_errors(log);
    let sprays = aim::sprays(log);
    let switches = aim::target_switches(log);
    let duels = duel::duels(log, prices);
    let positions = tactics::death_positions(log, &info);
    let deaths = tactics::death_causes(log, &info, &eng, &shot_err, &positions, prices);
    let incidents = tactics::interference(log);
    let space = tactics::space(log);
    let heatmaps = tactics::heatmaps(log);
    let mut model_refs = Vec::new();
    let mut use_model = |id: &str| {
        let m = models.and_then(|s| s.get(id))?;
        model_refs.push(ModelRef {
            id: m.id.clone(),
            version: m.version.clone(),
            status: m.status,
        });
        Some(&m.model)
    };
    let duel_model = use_model("duel");
    let win_model = use_model("win");
    let pduels: Option<Vec<PlayerDuels>> = duel_model.map(|m| duel::player_duels(log, &duels, m));
    let wpa = win_model.map(|m| winprob::wpa(log, timers, m, false));
    let clutches = win_model
        .map(|m| winprob::expected_clutches(log, timers, m))
        .unwrap_or_default();

    let mut players: Vec<PlayerAdvanced> = vec![PlayerAdvanced::default(); n];
    for pid in 0..n as Pid {
        let mut a = Acc {
            p: &mut players[pid as usize],
        };
        let rounds: Vec<&RoundLog> = live_rounds(log)
            .filter(|r| {
                r.roster
                    .iter()
                    .any(|p| p.pid == pid && p.side != Side::Spectator)
            })
            .collect();
        let nr = rounds.len() as f64;
        let my_side = |r: &RoundLog| r.roster.iter().find(|p| p.pid == pid).map(|p| p.side);

        // ── Aim: engagements ───────────────────────────────────────────
        let e: Vec<&Engagement> = eng.iter().filter(|e| e.observer == pid).collect();
        let ne = e.len() as f64;
        a.sum("aim.engagements", ne);
        a.samples(
            "aim.time_to_kill",
            e.iter().map(|x| km_sample(x.kill, rate)).collect(),
        );
        a.samples(
            "aim.acquisition_time",
            e.iter().map(|x| km_sample(x.acquisition, rate)).collect(),
        );
        a.samples(
            "aim.target_switch_time",
            switches
                .iter()
                .filter(|(p, _)| *p == pid)
                .map(|(_, t)| km_sample(*t, rate))
                .collect(),
        );
        a.ratio(
            "aim.engagement_kill_rate",
            e.iter().filter(|x| x.kill.observed).count() as f64,
            ne,
        );
        a.ratio(
            "aim.engagement_hit_rate",
            e.iter().filter(|x| x.first_hit.observed).count() as f64,
            ne,
        );
        a.ratio(
            "aim.engagement_silent_rate",
            e.iter().filter(|x| !x.first_shot.observed).count() as f64,
            ne,
        );
        let shot_e: Vec<&&Engagement> = e.iter().filter(|x| x.first_shot.observed).collect();
        a.ratio(
            "aim.first_shot_hit_rate",
            shot_e
                .iter()
                .filter(|x| x.first_hit.observed && x.first_hit.ticks == x.first_shot.ticks)
                .count() as f64,
            shot_e.len() as f64,
        );
        let fl: Vec<&aim::Flick> = e.iter().flat_map(|x| x.flicks.iter()).collect();
        let nf = fl.len() as f64;
        a.samples("aim.flick_speed", fl.iter().map(|f| f.peak_speed).collect());
        a.ratio(
            "aim.flick_accuracy",
            fl.iter().filter(|f| f.on_target).count() as f64,
            nf,
        );
        a.ratio(
            "aim.flick_head_rate",
            fl.iter().filter(|f| f.on_head).count() as f64,
            nf,
        );
        a.ratio("aim.flick_rate", nf, ne);
        a.samples(
            "aim.flick_amplitude",
            fl.iter().map(|f| f.amplitude).collect(),
        );
        a.samples(
            "aim.flick_duration",
            fl.iter().map(|f| ms(f.ticks)).collect(),
        );
        a.samples(
            "aim.flick_end_error",
            fl.iter().map(|f| f.end_error).collect(),
        );
        let over: Vec<f32> = fl
            .iter()
            .filter(|f| f.overshoot > 0.5)
            .map(|f| f.overshoot)
            .collect();
        let under: Vec<f32> = fl
            .iter()
            .filter(|f| f.undershoot > 0.5)
            .map(|f| f.undershoot)
            .collect();
        a.ratio("aim.flick_overshoot_rate", over.len() as f64, nf);
        a.ratio("aim.flick_undershoot_rate", under.len() as f64, nf);
        a.samples("aim.overshoot", over);
        a.samples("aim.undershoot", under);
        let on_ticks: u32 = e.iter().map(|x| x.on_target_ticks).sum();
        let vis_ticks: u32 = e.iter().map(|x| x.visible_ticks).sum();
        a.ratio(
            "aim.correction_count",
            e.iter().map(|x| x.micro_adjustments).sum::<u32>() as f64,
            on_ticks as f64 / rate,
        );
        a.ratio("aim.time_on_target", on_ticks as f64, vis_ticks as f64);
        a.samples(
            "aim.path_efficiency",
            e.iter().filter_map(|x| x.path_efficiency).collect(),
        );
        let tr: Vec<&aim::TrackSeg> = e.iter().flat_map(|x| x.tracking.iter()).collect();
        a.samples(
            "aim.tracking_rms_error",
            tr.iter().map(|t| t.rms_error).collect(),
        );
        a.samples(
            "aim.tracking_lag",
            tr.iter().map(|t| ms(t.lag_ticks)).collect(),
        );
        let tr_ticks: u32 = tr.iter().map(|t| t.ticks).sum();
        a.sum("aim.tracking_time", tr_ticks as f64 / rate);
        a.ratio(
            "aim.tracking_on_target",
            tr.iter().map(|t| t.on_target as f64 * t.ticks as f64).sum(),
            tr_ticks as f64,
        );
        a.samples(
            "aim.tracked_target_speed",
            tr.iter().map(|t| t.target_speed).collect(),
        );
        let reacq: Vec<u32> = e
            .iter()
            .flat_map(|x| x.reacquisitions.iter().copied())
            .collect();
        a.ratio("aim.reacquisition_rate", reacq.len() as f64, ne);
        a.samples(
            "aim.reacquisition_time",
            reacq.iter().map(|t| ms(*t)).collect(),
        );
        // Head-level time: crosshair on the head hitbox, over visible ticks.
        let mut head = 0u32;
        let mut vis = 0u32;
        for x in log.exposures.iter().filter(|x| x.observer == pid) {
            for f in x.frames.iter().filter(|f| f.visible && f.observer_alive) {
                vis += 1;
                if f.on_target == Some(0) {
                    head += 1;
                }
            }
        }
        a.ratio("crosshair.head_level_time", head as f64, vis as f64);

        // ── Shot error decomposition and recoil ───────────────────────
        let se: Vec<&ShotError> = shot_err
            .iter()
            .filter(|x| log.shots[x.shot].shooter == pid)
            .collect();
        a.samples("aim.shot_aim_error", se.iter().map(|x| x.aim).collect());
        a.samples("aim.shot_total_error", se.iter().map(|x| x.total).collect());
        a.samples("aim.spread_offset", se.iter().map(|x| x.spread).collect());
        a.samples(
            "recoil.first_bullet_aim_error",
            se.iter()
                .filter(|x| log.shots[x.shot].recoil_index < 0.5)
                .map(|x| x.aim)
                .collect(),
        );
        let spray_b: Vec<&&ShotError> = se
            .iter()
            .filter(|x| log.shots[x.shot].recoil_index >= 0.5)
            .collect();
        a.samples(
            "recoil.residual_error",
            spray_b.iter().map(|x| x.no_spread).collect(),
        );
        a.samples(
            "recoil.uncompensated_error",
            spray_b.iter().filter_map(|x| x.uncompensated).collect(),
        );
        let comp: Vec<f32> = spray_b.iter().filter_map(|x| x.compensation).collect();
        let mut by_bullet: BTreeMap<String, [f64; 2]> = BTreeMap::new();
        for x in spray_b.iter().filter(|x| x.compensation.is_some()) {
            let i = log.shots[x.shot].recoil_index as usize + 1;
            let k = match i {
                1 => "1",
                2..=3 => "2-3",
                4..=6 => "4-6",
                7..=10 => "7-10",
                _ => "11+",
            };
            let e = by_bullet.entry(k.into()).or_insert([0.0; 2]);
            e[0] += x.compensation.unwrap() as f64;
            e[1] += 1.0;
        }
        a.ratio_by(
            "recoil.compensation",
            comp.iter().map(|c| *c as f64).sum(),
            comp.len() as f64,
            Dim::Bullet,
            by_bullet,
        );
        a.samples(
            "recoil.vertical_control",
            spray_b.iter().filter_map(|x| x.vertical_residual).collect(),
        );
        a.samples(
            "recoil.horizontal_control",
            spray_b
                .iter()
                .filter_map(|x| x.horizontal_residual)
                .collect(),
        );
        let oc: Vec<bool> = spray_b.iter().filter_map(|x| x.overcompensated).collect();
        a.ratio(
            "recoil.overcompensation_rate",
            oc.iter().filter(|x| **x).count() as f64,
            oc.len() as f64,
        );
        let sp: Vec<&Spray> = sprays.iter().filter(|s| s.shooter == pid).collect();
        let hit_sprays: Vec<&&Spray> = sp.iter().filter(|s| !s.victims.is_empty()).collect();
        let transfers: Vec<&&Spray> = hit_sprays
            .iter()
            .filter(|s| s.victims.len() >= 2)
            .copied()
            .collect();
        a.ratio(
            "recoil.spray_transfer_rate",
            transfers.len() as f64,
            hit_sprays.len() as f64,
        );
        a.samples(
            "recoil.spray_transfer_time",
            transfers
                .iter()
                .map(|s| ms(s.victims[1].1 - s.victims[0].1))
                .collect(),
        );
        let kills_in_sprays: u32 = sp.iter().map(|s| s.killed).sum();
        a.ratio(
            "recoil.unnecessary_bullets",
            sp.iter().map(|s| s.after_kill_misses).sum::<u32>() as f64,
            kills_in_sprays as f64,
        );
        a.samples(
            "recoil.spray_length",
            sp.iter().map(|s| s.bullets as f32).collect(),
        );
        let long: Vec<&&Spray> = sp.iter().filter(|s| s.bullets >= 3).collect();
        a.ratio(
            "recoil.spray_kill_rate",
            long.iter().filter(|s| s.killed > 0).count() as f64,
            long.len() as f64,
        );
        a.ratio(
            "recoil.burst_rate",
            sp.iter().filter(|s| (2..=4).contains(&s.bullets)).count() as f64,
            sp.len() as f64,
        );

        // ── Duels ──────────────────────────────────────────────────────
        let d: Vec<&Duel> = duels.iter().filter(|x| x.a == pid || x.b == pid).collect();
        let nd = d.len() as f64;
        let mine = |x: &Duel| -> Vec<f64> {
            if x.a == pid {
                x.features.clone()
            } else {
                duel::mirror(&x.features)
            }
        };
        let peeked = |x: &Duel| if x.a == pid { x.a_peeked } else { x.b_peeked };
        let held = |x: &Duel| if x.a == pid { x.b_peeked } else { x.a_peeked };
        let decided: Vec<&&Duel> = d.iter().filter(|x| x.winner.is_some()).collect();
        let won = |x: &Duel| x.winner == Some(pid);
        a.sum("duels.count", nd);
        a.ratio("duels.decided_rate", decided.len() as f64, nd);
        a.ratio(
            "duels.mutual_rate",
            d.iter().filter(|x| x.features[5] > 0.5).count() as f64,
            nd,
        );
        a.ratio(
            "duels.peek_rate",
            d.iter().filter(|x| peeked(x)).count() as f64,
            nd,
        );
        let pk: Vec<&&&Duel> = decided.iter().filter(|x| peeked(x)).collect();
        a.ratio(
            "duels.peek_win_rate",
            pk.iter().filter(|x| won(x)).count() as f64,
            pk.len() as f64,
        );
        let hd: Vec<&&&Duel> = decided.iter().filter(|x| held(x)).collect();
        a.ratio(
            "duels.hold_win_rate",
            hd.iter().filter(|x| won(x)).count() as f64,
            hd.len() as f64,
        );
        a.samples(
            "duels.distance",
            d.iter().map(|x| x.features[0].exp() as f32).collect(),
        );
        let under_w: Vec<&&&Duel> = decided.iter().filter(|x| mine(x)[3] <= -1.0).collect();
        a.ratio(
            "duels.underdog_weapon_win_rate",
            under_w.iter().filter(|x| won(x)).count() as f64,
            under_w.len() as f64,
        );
        let under_h: Vec<&&&Duel> = decided.iter().filter(|x| mine(x)[1] <= -0.3).collect();
        a.ratio(
            "duels.health_disadvantage_win_rate",
            under_h.iter().filter(|x| won(x)).count() as f64,
            under_h.len() as f64,
        );
        a.ratio(
            "duels.first_sight_rate",
            d.iter().filter(|x| mine(x)[4] > 0.0).count() as f64,
            nd,
        );
        a.samples(
            "duels.reaction_advantage",
            d.iter()
                .map(|x| mine(x)[4] as f32)
                .filter(|v| *v > 0.0)
                .collect(),
        );
        // First damage between the two inside the duel window, and its conversion.
        let first_dmg = |x: &Duel| -> Option<Pid> {
            let end = x.decided_tick.unwrap_or(x.start + duel_window);
            log.damages
                .iter()
                .filter(|dm| {
                    dm.round == x.round
                        && !dm.team_damage
                        && dm.tick >= x.start
                        && dm.tick <= end
                        && matches!((dm.attacker, dm.victim), (Some(p), v) if (p == x.a && v == x.b) || (p == x.b && v == x.a))
                })
                .min_by_key(|dm| dm.tick)
                .and_then(|dm| dm.attacker)
        };
        let first: Vec<&&Duel> = decided
            .iter()
            .filter(|x| first_dmg(x) == Some(pid))
            .copied()
            .collect();
        a.ratio(
            "duels.first_damage_conversion",
            first.iter().filter(|x| won(x)).count() as f64,
            first.len() as f64,
        );
        a.samples(
            "duels.decision_time",
            decided
                .iter()
                .filter_map(|x| Some(ms(x.decided_tick?.checked_sub(x.start)?)))
                .collect(),
        );
        if let (Some(pd), Some(m)) = (&pduels, duel_model) {
            let s = &pd[pid as usize];
            a.sum("duels.expected_wins", s.expected_wins);
            a.sum("duels.wins_above_expected", s.dae());
            a.ratio(
                "duels.favorable_conversion",
                s.favorable_won as f64,
                s.favorable as f64,
            );
            a.ratio(
                "duels.unfavorable_conversion",
                s.unfavorable_won as f64,
                s.unfavorable as f64,
            );
            a.ratio("duels.selection_quality", s.chosen_xd, s.chosen as f64);
            a.ratio(
                "duels.difficulty",
                s.decided as f64 - s.expected_wins,
                s.decided as f64,
            );
            a.ratio("duels.execution_quality", s.dae(), s.decided as f64);
            a.ratio(
                "duels.lost_advantage_rate",
                s.lost_advantage as f64,
                s.favorable as f64,
            );
            let _ = m;
        }

        // ── Impact (WPA) and clutches ──────────────────────────────────
        if let Some(w) = &wpa {
            let s: &PlayerWpa = &w.players[pid as usize];
            a.sum("impact.wpa", s.net());
            a.ratio("impact.wpa_per_round", s.net(), s.rounds as f64);
            a.sum("impact.kill_value", s.kill_value);
            a.sum("impact.kill_value_shared", s.kill_value_shared);
            a.sum("impact.death_cost", s.death_cost);
            a.sum("impact.assist_value", s.assist_value);
            a.sum("impact.objective_value", s.objective_value);
            a.sum("impact.utility_value", s.utility_value);
            a.sum("impact.high_leverage", s.high_leverage);
            a.sum("impact.positive_swing", s.positive_swing);
            a.sum("impact.negative_swing", s.negative_swing);
            a.ratio(
                "impact.low_impact_kill_rate",
                s.low_impact_kills as f64,
                s.kills as f64,
            );
            a.sum("impact.rounds_above_expected", s.rounds_above_expected);
            a.sum("impact.space_value", s.space_value);
            a.sum("impact.economic_value", s.economic_value);
            a.sum(
                "impact.team_enablement",
                s.assist_value + s.utility_value + s.space_value,
            );
            // Lobby mean of the net impact per round (the players of this match).
            let per_round: Vec<f64> = w
                .players
                .iter()
                .filter(|p| p.rounds > 0)
                .map(|p| p.net() / p.rounds as f64)
                .collect();
            let lobby = per_round.iter().sum::<f64>() / per_round.len().max(1) as f64;
            a.ratio(
                "impact.contribution_above_expected",
                s.net() - lobby * s.rounds as f64,
                s.rounds as f64,
            );
            let opening: f64 = w
                .events
                .iter()
                .filter(|ev| ev.kind == winprob::EventKind::Kill && ev.actor == Some(pid))
                .filter(|ev| {
                    log.kills
                        .iter()
                        .filter(|k| k.round == ev.round && !k.team_kill)
                        .min_by_key(|k| k.tick)
                        .is_some_and(|k| k.tick == ev.tick && k.killer == Some(pid))
                })
                .map(|ev| ev.delta)
                .sum();
            a.sum("impact.opening_value", opening);
            let c: Vec<&ClutchX> = clutches.iter().filter(|c| c.pid == pid).collect();
            let xc: f64 = c.iter().map(|c| c.xc).sum();
            a.ratio("clutch.expected_winrate", xc, c.len() as f64);
            a.sum(
                "clutch.above_expected",
                c.iter().filter(|c| c.won).count() as f64 - xc,
            );
        }

        // ── Positioning, deaths, awareness ─────────────────────────────
        let my_deaths: Vec<(&DeathPosition, &KillRec)> = positions
            .iter()
            .zip(&log.kills)
            .filter(|(p, k)| p.victim == pid && !k.team_kill && k.killer.is_some())
            .collect();
        let ndth = my_deaths.len() as f64;
        // Predictability: a death or a kill within REPEAT_RADIUS of an earlier
        // one of the same player on the same side (another round).
        let repeat = |spots: &[(u16, Side, Pos)]| -> f64 {
            spots
                .iter()
                .enumerate()
                .filter(|(i, (r, s, p))| {
                    spots[..*i]
                        .iter()
                        .any(|(r0, s0, p0)| r0 != r && s0 == s && dist_xz(p, p0) < REPEAT_RADIUS)
                })
                .count() as f64
        };
        let death_spots: Vec<(u16, Side, Pos)> = my_deaths
            .iter()
            .map(|(_, k)| (k.round, k.victim_side, k.victim_pos))
            .collect();
        a.ratio("adapt.position_repeat_rate", repeat(&death_spots), ndth);
        let kill_spots: Vec<(u16, Side, Pos)> = log
            .kills
            .iter()
            .filter(|k| k.killer == Some(pid) && !k.team_kill)
            .filter_map(|k| Some((k.round, k.killer_side?, k.killer_pos?)))
            .collect();
        a.ratio(
            "adapt.kill_position_repeat_rate",
            repeat(&kill_spots),
            kill_spots.len() as f64,
        );
        a.ratio(
            "positioning.isolated_death_rate",
            my_deaths.iter().filter(|(p, _)| p.isolated).count() as f64,
            ndth,
        );
        a.ratio(
            "trading.tradeable_death_rate",
            my_deaths.iter().filter(|(p, _)| p.tradable).count() as f64,
            ndth,
        );
        a.ratio(
            "positioning.crossfire_quality",
            my_deaths.iter().filter(|(p, _)| p.crossfire > 0).count() as f64,
            ndth,
        );
        a.ratio(
            "positioning.multi_exposure_death_rate",
            my_deaths
                .iter()
                .filter(|(p, _)| p.enemies_in_sight >= 2)
                .count() as f64,
            ndth,
        );
        a.samples(
            "positioning.teammate_distance_at_death",
            my_deaths
                .iter()
                .filter_map(|(p, _)| p.nearest_teammate)
                .collect(),
        );
        a.samples(
            "movement.speed_at_death",
            my_deaths
                .iter()
                .filter_map(|(_, k)| speed_at(log, pid, k.tick))
                .collect(),
        );
        let da: Vec<&DeathAnalysis> = deaths.iter().filter(|x| x.victim == pid).collect();
        let nda = da.len() as f64;
        for (cause, id) in [
            (Cause::Aim, "death.cause_aim"),
            (Cause::Recoil, "death.cause_recoil"),
            (Cause::Movement, "death.cause_movement"),
            (Cause::Placement, "death.cause_placement"),
            (Cause::Decision, "death.cause_decision"),
            (Cause::Awareness, "death.cause_awareness"),
            (Cause::Utility, "death.cause_utility"),
            (Cause::Support, "death.cause_support"),
            (Cause::Economy, "death.cause_economy"),
            (Cause::OpponentExecution, "death.cause_opponent_execution"),
            (Cause::Undetermined, "death.undetermined_rate"),
        ] {
            a.ratio(
                id,
                da.iter()
                    .filter(|x| x.factors.iter().any(|f| f.cause == cause))
                    .count() as f64,
                nda,
            );
        }
        let mut primary: BTreeMap<String, [f64; 2]> = BTreeMap::new();
        for x in &da {
            if let Some(f) = x
                .factors
                .iter()
                .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
            {
                let k = serde_json::to_value(f.cause)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default();
                primary.entry(k).or_insert([0.0, 0.0])[0] += 1.0;
            }
        }
        let determined = da
            .iter()
            .filter(|x| x.factors.iter().any(|f| f.cause != Cause::Undetermined))
            .count() as f64;
        a.ratio_by("death.primary_cause", determined, nda, Dim::Cause, primary);
        // Awareness: killer never in sight before the death.
        let unseen: Vec<&&DeathAnalysis> = da
            .iter()
            .filter(|x| x.factors.iter().any(|f| f.cause == Cause::Awareness))
            .collect();
        a.ratio(
            "awareness.unaddressed_threats",
            unseen
                .iter()
                .filter(|x| {
                    x.factors
                        .iter()
                        .any(|f| f.cause == Cause::Awareness && f.confidence >= 0.7)
                })
                .count() as f64,
            nda,
        );
        a.ratio(
            "awareness.blindside_death_rate",
            unseen
                .iter()
                .filter(|x| {
                    x.factors
                        .iter()
                        .any(|f| f.cause == Cause::Awareness && f.confidence < 0.7)
                })
                .count() as f64,
            nda,
        );

        // Time-based positioning from the track.
        let mut alive_s = 0.0;
        let mut isolated_s = 0.0;
        let mut exposed_s = 0.0;
        let mut multi_s = 0.0;
        let every = log.track.every.max(1) as f64 / rate;
        for r in &rounds {
            let (Some(live), Some(end)) = (r.live_tick, r.end_tick) else {
                continue;
            };
            let side = my_side(r);
            let mates: Vec<Pid> = r
                .roster
                .iter()
                .filter(|p| Some(p.side) == side && p.pid != pid)
                .map(|p| p.pid)
                .collect();
            for (t, row) in log
                .track
                .samples
                .iter()
                .filter(|(t, _)| *t >= live && *t <= end)
            {
                let Some(me) = row
                    .get(pid as usize)
                    .filter(|s| s.flags & flags::ALIVE != 0)
                else {
                    continue;
                };
                alive_s += every;
                let near = mates.iter().filter_map(|m| row.get(*m as usize)).any(|s| {
                    s.flags & flags::ALIVE != 0
                        && ((s.pos[0] - me.pos[0]).powi(2)
                            + (s.pos[1] - me.pos[1]).powi(2)
                            + (s.pos[2] - me.pos[2]).powi(2))
                        .sqrt()
                            <= tactics::SUPPORT_RANGE
                });
                if !mates.is_empty() && !near {
                    isolated_s += every;
                }
                let seen_by = log
                    .exposures
                    .iter()
                    .filter(|x| x.enemy == pid && x.start <= *t && x.end >= *t)
                    .filter(|x| {
                        let k = x.frames.partition_point(|f| f.tick < *t);
                        x.frames.get(k).is_some_and(|f| f.tick == *t && f.visible)
                    })
                    .count();
                if seen_by >= 1 {
                    exposed_s += every;
                }
                if seen_by >= 2 {
                    multi_s += every;
                }
            }
        }
        a.ratio("positioning.isolation_time", isolated_s, alive_s);
        a.ratio("positioning.exposure", exposed_s, alive_s);
        a.ratio("positioning.multi_exposure_time", multi_s, alive_s);
        let sp: &Space = &space[pid as usize];
        a.ratio("space.attention_time", sp.attention_s, nr);
        if let Some(l) = sp.lead_u {
            a.ratio("positioning.lead_distance", l, 1.0);
        } else {
            a.ratio("positioning.lead_distance", 0.0, 0.0);
        }

        // ── Trading opportunities ──────────────────────────────────────
        let mut opp = 0.0;
        let mut attempts = 0.0;
        let mut reaction: Vec<f32> = Vec::new();
        let win2 = (2.0 * rate) as u32;
        let win1 = rate as u32;
        for k in log.kills.iter().filter(|k| !k.team_kill && k.victim != pid) {
            let Some(killer) = k.killer else { continue };
            let Some(r) = log.rounds.iter().find(|r| r.number == k.round) else {
                continue;
            };
            let side = my_side(r);
            if side.is_none() || side != Some(k.victim_side) {
                continue;
            }
            let dead_before = log
                .kills
                .iter()
                .any(|x| x.round == k.round && x.victim == pid && x.tick <= k.tick);
            if dead_before {
                continue;
            }
            let saw = info.first_seen(pid, killer, k.tick.saturating_sub(win1), k.tick + win2);
            if saw.is_none() {
                continue;
            }
            opp += 1.0;
            let shot = log
                .shots
                .iter()
                .enumerate()
                .filter(|(_, s)| s.shooter == pid && s.tick >= k.tick && s.tick <= k.tick + win2)
                .find(|(i, _)| shot_err.iter().any(|x| x.shot == *i && x.target == killer));
            match shot {
                Some((_, s)) => {
                    attempts += 1.0;
                    reaction.push(ms(s.tick - k.tick));
                }
                None => reaction.push(-ms(win2) - 0.5),
            }
        }
        a.sum("trading.opportunities", opp);
        a.ratio("trading.attempt_rate", attempts, opp);
        a.samples("trading.reaction_time", reaction);

        // ── Teamplay (interference) ────────────────────────────────────
        let inc: Vec<&Incident> = incidents.iter().filter(|i| i.player == pid).collect();
        a.ratio(
            "teamplay.interference_score",
            inc.iter()
                .map(|i| i.severity as f64 * if i.consequence { 2.0 } else { 1.0 })
                .sum(),
            nr,
        );
        let kind = |k: IncidentKind| inc.iter().filter(move |i| i.kind == k);
        a.ratio(
            "teamplay.line_of_fire_rate",
            kind(IncidentKind::LineOfFire).count() as f64,
            nr,
        );
        a.ratio(
            "teamplay.body_block_time",
            kind(IncidentKind::BodyBlock).map(|i| i.seconds).sum(),
            nr,
        );
        a.ratio(
            "teamplay.redundant_angle_time",
            kind(IncidentKind::RedundantAngle).map(|i| i.seconds).sum(),
            nr,
        );
        a.ratio(
            "teamplay.bad_spacing_rate",
            kind(IncidentKind::BadSpacing).count() as f64,
            nr,
        );
        a.ratio(
            "teamplay.premature_exposure_rate",
            kind(IncidentKind::PrematureExposure).count() as f64,
            nr,
        );
        let tf: Vec<&&Incident> = kind(IncidentKind::TeamFlash).collect();
        a.ratio(
            "teamplay.team_flash_consequence_rate",
            tf.iter().filter(|i| i.consequence).count() as f64,
            tf.len() as f64,
        );
        // Spacing and premature exposure are defined by a death: they would
        // bias the consequence rate, which keeps the four friction kinds.
        let friction: Vec<&&Incident> = inc
            .iter()
            .filter(|i| {
                !matches!(
                    i.kind,
                    IncidentKind::BadSpacing | IncidentKind::PrematureExposure
                )
            })
            .collect();
        a.ratio(
            "teamplay.incident_consequence_rate",
            friction.iter().filter(|i| i.consequence).count() as f64,
            friction.len() as f64,
        );
        // Cover given: teammate deaths where the player had the killer in
        // sight in the second before.
        let mut mate_deaths = 0.0;
        let mut covered = 0.0;
        for (k, p) in log.kills.iter().zip(&positions) {
            let Some(killer) = k.killer.filter(|_| !k.team_kill) else {
                continue;
            };
            let Some(r) = log.rounds.iter().find(|r| r.number == k.round) else {
                continue;
            };
            if k.victim == pid || my_side(r) != Some(k.victim_side) {
                continue;
            }
            mate_deaths += 1.0;
            if info
                .last_seen(pid, killer, k.tick)
                .is_some_and(|t| k.tick - t <= win1)
            {
                covered += 1.0;
            }
            let _ = p;
        }
        a.ratio("teamplay.cover_rate", covered, mate_deaths);

        // ── Objective, economy, utility ────────────────────────────────
        let att: Vec<&&RoundLog> = rounds
            .iter()
            .filter(|r| my_side(r) == Some(Side::Attack))
            .collect();
        let def: Vec<&&RoundLog> = rounds
            .iter()
            .filter(|r| my_side(r) == Some(Side::Defense))
            .collect();
        let planted = |r: &RoundLog| {
            log.bomb
                .iter()
                .find(|x| x.round == r.number && x.kind == "planted")
        };
        a.ratio(
            "objective.plant_rate",
            log.bomb
                .iter()
                .filter(|x| x.kind == "planted" && x.player == Some(pid))
                .count() as f64,
            att.len() as f64,
        );
        let def_planted: Vec<&&&RoundLog> = def.iter().filter(|r| planted(r).is_some()).collect();
        a.ratio(
            "objective.defuse_rate",
            log.bomb
                .iter()
                .filter(|x| x.kind == "defused" && x.player == Some(pid))
                .count() as f64,
            def_planted.len() as f64,
        );
        a.samples(
            "objective.plant_time",
            log.bomb
                .iter()
                .filter(|x| x.kind == "planted" && x.player == Some(pid))
                .filter_map(|x| {
                    let r = log.rounds.iter().find(|r| r.number == x.round)?;
                    Some(((x.tick - r.live_tick?) as f64 / rate) as f32)
                })
                .collect(),
        );
        let att_planted: Vec<&&&RoundLog> = att.iter().filter(|r| planted(r).is_some()).collect();
        a.ratio(
            "objective.post_plant_win_rate",
            att_planted
                .iter()
                .filter(|r| r.winner == Some(Side::Attack))
                .count() as f64,
            att_planted.len() as f64,
        );
        a.ratio(
            "objective.retake_win_rate",
            def_planted
                .iter()
                .filter(|r| r.winner == Some(Side::Defense))
                .count() as f64,
            def_planted.len() as f64,
        );
        let mut carry = 0.0;
        let mut attempts_obj = 0.0;
        let mut interrupted = 0.0;
        let mut att_s = 0.0;
        for r in &att {
            let (Some(live), Some(end)) = (r.live_tick, r.end_tick) else {
                continue;
            };
            let mut prev = 0u8;
            for (t, row) in log
                .track
                .samples
                .iter()
                .filter(|(t, _)| *t >= live && *t <= end)
            {
                let Some(s) = row.get(pid as usize) else {
                    continue;
                };
                if s.flags & flags::ALIVE == 0 {
                    prev = 0;
                    continue;
                }
                att_s += every;
                if s.flags & flags::HAS_BOMB != 0 {
                    carry += every;
                }
                let acting = s.flags & (flags::PLANTING | flags::DEFUSING);
                if acting != 0 && prev == 0 {
                    attempts_obj += 1.0;
                }
                prev = acting;
                let _ = t;
            }
        }
        for r in &def {
            let (Some(live), Some(end)) = (r.live_tick, r.end_tick) else {
                continue;
            };
            let mut prev = 0u8;
            for (_, row) in log
                .track
                .samples
                .iter()
                .filter(|(t, _)| *t >= live && *t <= end)
            {
                let Some(s) = row
                    .get(pid as usize)
                    .filter(|s| s.flags & flags::ALIVE != 0)
                else {
                    prev = 0;
                    continue;
                };
                let acting = s.flags & flags::DEFUSING;
                if acting != 0 && prev == 0 {
                    attempts_obj += 1.0;
                }
                prev = acting;
            }
        }
        for k in log.kills.iter().filter(|k| k.victim == pid) {
            if let Some(s) =
                sample_at(&log.track, k.tick.saturating_sub(1)).and_then(|s| s.get(pid as usize))
                && s.flags & (flags::PLANTING | flags::DEFUSING) != 0
            {
                interrupted += 1.0;
            }
        }
        a.ratio("objective.bomb_carry_share", carry, att_s);
        a.ratio("objective.interrupted_rate", interrupted, attempts_obj);
        // Upsets: rounds the player's side won while carrying ≥ 1000 less equipment.
        let mut disadvantaged = 0.0;
        let mut upsets = 0.0;
        for r in &rounds {
            let Some(side) = my_side(r) else { continue };
            let eq = |s: Side| -> f64 {
                r.roster
                    .iter()
                    .filter(|p| p.side == s)
                    .map(|p| p.equipment_value as f64)
                    .sum()
            };
            let other = if side == Side::Attack {
                Side::Defense
            } else {
                Side::Attack
            };
            if eq(side) + 1000.0 <= eq(other) {
                disadvantaged += 1.0;
                if r.winner == Some(side) {
                    upsets += 1.0;
                }
            }
        }
        a.ratio("economy.upset_rate", upsets, disadvantaged);
        // Flash conversion: enemy flashes followed by a kill of the flashed
        // enemy by the thrower's team within 2 s.
        let fl: Vec<&FlashRec> = log
            .flashes
            .iter()
            .filter(|f| f.thrower == Some(pid) && f.enemy == Some(true))
            .collect();
        let conv = fl
            .iter()
            .filter(|f| {
                log.kills.iter().any(|k| {
                    k.victim == f.victim
                        && !k.team_kill
                        && k.tick >= f.tick
                        && k.tick - f.tick <= win2
                        && k.killer_side.is_some()
                        && k.killer_side != Some(k.victim_side)
                })
            })
            .count();
        a.ratio("utility.flash_conversion", conv as f64, fl.len() as f64);

        // ── S-Rating 0.2 ───────────────────────────────────────────────
        let v2 = v2_inputs(log, pid, &rounds);
        a.p.rating_v2 = rating_v2(&v2);
        match &a.p.rating_v2 {
            Some(r) => a.ratio(
                "rating.s_rating_v2",
                r.value * r.rounds as f64,
                r.rounds as f64,
            ),
            None => a.ratio("rating.s_rating_v2", 0.0, 0.0),
        }
    }
    let _ = side_index;
    for (p, x) in players.iter_mut().zip(extra) {
        p.comps.extend(x.comps);
        p.samples.extend(x.samples);
    }
    let timeline = crate::timeline::timeline(log, wpa.as_ref());
    AdvancedMatch {
        timeline,
        players,
        duel_matrix: duel_matrix(&duels),
        duels,
        wpa,
        clutches,
        deaths,
        incidents,
        heatmaps,
        models: model_refs,
    }
}

fn v2_inputs(log: &MatchLog, pid: Pid, rounds: &[&RoundLog]) -> V2Inputs {
    let mut i = V2Inputs {
        rounds: rounds.len() as u32,
        ..Default::default()
    };
    let rate = log.tick_rate as f64;
    let trade = (crate::stats::TRADE_WINDOW_S * rate) as u32;
    for r in rounds {
        let Some(side) = r.roster.iter().find(|p| p.pid == pid).map(|p| p.side) else {
            continue;
        };
        let rk: Vec<&KillRec> = log.kills.iter().filter(|k| k.round == r.number).collect();
        let mut first: Vec<&&KillRec> = rk
            .iter()
            .filter(|k| !k.team_kill && k.killer.is_some())
            .collect();
        first.sort_by_key(|k| k.tick);
        if let Some(f) = first.first() {
            if f.killer == Some(pid) {
                i.opening_kills += 1;
            }
            if f.victim == pid {
                i.opening_deaths += 1;
            }
        }
        let side_value = |s: Side| -> f64 {
            r.roster
                .iter()
                .filter(|p| p.side == s)
                .map(|p| p.equipment_value as f64)
                .sum()
        };
        let mut killed_by_me: Vec<Pid> = Vec::new();
        for k in rk.iter().filter(|k| k.killer == Some(pid) && !k.team_kill) {
            killed_by_me.push(k.victim);
            let farm = (k.victim_value as f64) < crate::rating::FARM_VALUE
                && side_value(side) >= 3.0 * crate::rating::FARM_VALUE;
            i.weighted_kills += if farm { 0.5 } else { 1.0 };
        }
        for d in log.damages.iter().filter(|d| {
            d.round == r.number && d.attacker == Some(pid) && !d.team_damage && d.victim != pid
        }) {
            if !killed_by_me.contains(&d.victim) {
                i.non_lethal_damage += d.amount as f64;
            }
        }
        let died = rk.iter().find(|k| k.victim == pid);
        let survived = died.is_none();
        if survived {
            i.rounds_survived += 1;
        }
        let assisted = rk.iter().any(|k| {
            !k.team_kill && (k.assister == Some(pid) || k.context.flash_assist == Some(pid))
        });
        let traded = died.is_some_and(|d| {
            d.killer.is_some_and(|killer| {
                rk.iter().any(|k| {
                    k.victim == killer
                        && k.tick >= d.tick
                        && k.tick - d.tick <= trade
                        && !k.team_kill
                })
            })
        });
        if killed_by_me.is_empty() && !survived && (assisted || traded) {
            i.support_rounds += 1;
        }
        for f in log
            .flashes
            .iter()
            .filter(|f| f.round == r.number && f.thrower == Some(pid) && f.enemy == Some(true))
        {
            i.enemy_flash_seconds += f.duration as f64;
        }
        for d in log.damages.iter().filter(|d| {
            d.round == r.number && d.attacker == Some(pid) && !d.team_damage && d.group.is_none()
        }) {
            i.utility_damage += d.amount as f64;
        }
    }
    i
}

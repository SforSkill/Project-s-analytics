//! Formulas on hand-built logs: every expected value is computed by hand in the
//! comments, from the definitions of `docs/statistics.md`.

use ps_analytics::model::*;
use ps_analytics::rating::{MIN_ROUNDS, rating};
use ps_analytics::stats::{clutches, player_stats, round_facts, trades};
use ps_analytics::webreplay;

const RATE: u32 = 128;

fn player(pid: Pid, squad: u8) -> PlayerInfo {
    PlayerInfo {
        pid,
        slot: pid as u8,
        name: format!("P{pid}"),
        bot: false,
        squad,
    }
}

fn round(n: u16, start: u32, winner: Side, attack: &[Pid], defense: &[Pid]) -> RoundLog {
    let mut roster = Vec::new();
    for &p in attack {
        roster.push(RoundPlayer {
            pid: p,
            side: Side::Attack,
            money_start: 800,
            spent: 500,
            equipment_value: 700,
            buy: BuyKind::Eco,
        });
    }
    for &p in defense {
        roster.push(RoundPlayer {
            pid: p,
            side: Side::Defense,
            money_start: 800,
            spent: 200,
            equipment_value: 400,
            buy: BuyKind::Eco,
        });
    }
    RoundLog {
        number: n,
        freeze_tick: start,
        live_tick: Some(start + 100),
        end_tick: Some(start + 100 + 115 * RATE),
        winner: Some(winner),
        winner_squad: Some(if winner == Side::Attack { 0 } else { 1 }),
        reason: None,
        mvp: None,
        squad0_side: Side::Attack,
        score_after: [0, 0],
        roster,
    }
}

fn kill(tick: u32, round: u16, killer: Option<Pid>, victim: Pid, ks: Side, vs: Side) -> KillRec {
    KillRec {
        tick,
        round,
        killer,
        victim,
        assister: None,
        weapon: Some("rifle".into()),
        headshot: false,
        penetrated: false,
        team_kill: killer.is_some() && ks == vs,
        killer_side: killer.map(|_| ks),
        victim_side: vs,
        killer_pos: None,
        victim_pos: [0.0; 3],
        distance: None,
        victim_value: 0,
        context: KillContext::default(),
    }
}

/// 2v2: attackers 0, 1 (squad 0); defenders 2, 3 (squad 1).
fn base() -> MatchLog {
    MatchLog {
        players: vec![player(0, 0), player(1, 0), player(2, 1), player(3, 1)],
        tick_rate: RATE,
        track: Track {
            every: 4,
            samples: Vec::new(),
        },
        ..Default::default()
    }
}

const A: Side = Side::Attack;
const D: Side = Side::Defense;

#[test]
fn trade_within_window_only() {
    let mut log = base();
    log.rounds.push(round(1, 0, A, &[0, 1], &[2, 3]));
    let t = 1000;
    // 2 kills 0; 1 kills 2 after 4.9 s: trade. 3 kills 1; 6 s later 0 is dead, nobody avenges.
    log.kills.push(kill(t, 1, Some(2), 0, D, A));
    log.kills
        .push(kill(t + (4.9 * RATE as f64) as u32, 1, Some(1), 2, A, D));
    log.kills.push(kill(t + 2000, 1, Some(3), 1, D, A));
    let f = &round_facts(&log)[0];
    assert_eq!(trades(f, RATE), vec![(1, 0)]);

    // Same with 5.1 s: no trade.
    log.kills[1].tick = t + (5.1 * RATE as f64) as u32;
    let f = &round_facts(&log)[0];
    assert!(trades(f, RATE).is_empty());
}

#[test]
fn kast_adr_kd_and_opening() {
    let mut log = base();
    // Round 1: 2 kills 0 (opening), 1 kills 2 (trade), 1 kills 3. Attack wins.
    log.rounds.push(round(1, 0, A, &[0, 1], &[2, 3]));
    log.kills.push(kill(1000, 1, Some(2), 0, D, A));
    log.kills.push(kill(1200, 1, Some(1), 2, A, D));
    log.kills.push(kill(1300, 1, Some(1), 3, A, D));
    // Round 2: nobody dies. Defense wins on time.
    log.rounds.push(round(2, 20000, D, &[0, 1], &[2, 3]));
    log.damages.push(DamageRec {
        tick: 1100,
        round: 1,
        attacker: Some(1),
        victim: 2,
        amount: 100,
        group: Some("chest".into()),
        team_damage: false,
    });
    log.damages.push(DamageRec {
        tick: 1300,
        round: 1,
        attacker: Some(1),
        victim: 3,
        amount: 60,
        group: Some("head".into()),
        team_damage: false,
    });
    let s = player_stats(&log);
    // P1: 2 kills, 0 deaths, 160 damage in 2 rounds.
    assert_eq!(s[1].kills, 2);
    assert_eq!(s[1].trade_kills, 1);
    assert_eq!(s[1].adr, Some(80.0));
    assert_eq!(
        s[1].kd, None,
        "K/D with zero deaths is undefined, not infinite"
    );
    assert_eq!(s[1].multi[2], 1);
    // P0: died in round 1 but was traded (KAST), survived round 2 → 100 %.
    assert_eq!(s[0].traded_deaths, 1);
    assert_eq!(s[0].kast, Some(1.0));
    assert_eq!(s[0].opening_deaths, 1);
    assert_eq!(s[0].kd, Some(0.0));
    // P2: opening kill, then died untraded in round 1 → KAST round 1 (kill), round 2 (survived).
    assert_eq!(s[2].opening_kills, 1);
    assert_eq!(s[2].kast, Some(1.0));
    // P3: died without K/A/T in round 1, survived round 2 → 50 %.
    assert_eq!(s[3].kast, Some(0.5));
    assert_eq!(s[3].survival, Some(0.5));
    // Money spent: 2 rounds × 500 for attackers.
    assert_eq!(s[0].money_spent, 1000);
}

#[test]
fn team_kills_are_not_kills() {
    let mut log = base();
    log.rounds.push(round(1, 0, D, &[0, 1], &[2, 3]));
    log.kills.push(kill(1000, 1, Some(0), 1, A, A));
    let s = player_stats(&log);
    assert_eq!(s[0].kills, 0);
    assert_eq!(s[0].team_kills, 1);
    assert_eq!(s[0].opening_kills, 0);
    assert_eq!(s[1].deaths, 1);
    assert_eq!(
        s[1].opening_deaths, 0,
        "a team kill does not open the round"
    );
}

#[test]
fn clutch_detection() {
    let mut log = base();
    log.players.push(player(4, 1));
    // 2v3: 2 and 3 kill 0 → 1 is alone against 3 defenders (1v3)... then wins.
    log.rounds.push(round(1, 0, A, &[0, 1], &[2, 3, 4]));
    log.kills.push(kill(1000, 1, Some(2), 0, D, A));
    log.kills.push(kill(1100, 1, Some(1), 2, A, D));
    log.kills.push(kill(1200, 1, Some(1), 3, A, D));
    log.kills.push(kill(1300, 1, Some(1), 4, A, D));
    let f = &round_facts(&log)[0];
    // After the kill on 0: attackers [1] vs defenders [2, 3, 4] → 1v3, won.
    // After the kill on 3: defenders [4] vs attackers [1] → 4 in a 1v1, lost.
    assert_eq!(clutches(f), vec![(1, 3, true), (4, 1, false)]);
    let s = player_stats(&log);
    assert_eq!(s[1].clutches[0].opponents, 3);
    assert_eq!(s[1].clutches[0].won, 1);
    assert_eq!(s[1].multi[3], 1);
}

#[test]
fn empty_match_has_no_ratios() {
    let log = base();
    let s = player_stats(&log);
    for p in &s {
        assert_eq!(p.rounds, 0);
        assert_eq!(p.adr, None);
        assert_eq!(p.kast, None);
        assert_eq!(p.accuracy, None);
        assert!(rating(p).is_none());
    }
}

#[test]
fn rating_reference_player_is_one() {
    let s = ps_analytics::stats::PlayerStats {
        rounds: 100,
        kpr: Some(0.68),
        survival: Some(0.32),
        adr: Some(75.0),
        kast: Some(0.70),
        ..Default::default()
    };
    let r = rating(&s).unwrap();
    assert!((r.value - 1.0).abs() < 1e-9, "{r:?}");
    let short = ps_analytics::stats::PlayerStats {
        rounds: MIN_ROUNDS - 1,
        ..s
    };
    assert!(rating(&short).is_none());
}

#[test]
fn rating_rewards_contribution_over_kills() {
    // Fewer kills, but more damage, KAST, openings and trades.
    let fragger = ps_analytics::stats::PlayerStats {
        rounds: 20,
        kpr: Some(0.9),
        survival: Some(0.2),
        adr: Some(70.0),
        kast: Some(0.55),
        opening_deaths: 4,
        ..Default::default()
    };
    let support = ps_analytics::stats::PlayerStats {
        rounds: 20,
        kpr: Some(0.7),
        survival: Some(0.4),
        adr: Some(85.0),
        kast: Some(0.85),
        opening_kills: 3,
        trade_kills: 4,
        ..Default::default()
    };
    assert!(rating(&support).unwrap().value > rating(&fragger).unwrap().value);
}

#[test]
fn web_track_roundtrip_and_precision() {
    let mut track = Track {
        every: 4,
        samples: Vec::new(),
    };
    for i in 0..10u32 {
        track.samples.push((
            i * 4,
            vec![PlayerSample {
                pos: [i as f32 * 10.3, 64.4, -1500.6],
                yaw: -179.9 + i as f32 * 30.0,
                pitch: -12.4,
                health: 100 - i as u8,
                armor: 50,
                weapon: 3,
                flags: flags::PRESENT | flags::ALIVE,
            }],
        ));
    }
    let (bytes, first, last, clamped) = webreplay::encode(&track, 1, 0, 1000);
    assert_eq!((first, last, clamped), (0, 36, 0));
    assert_eq!(bytes.len(), webreplay::HEADER + 10 * webreplay::STRIDE);
    let (every, _, rows) = webreplay::decode(&bytes).unwrap();
    assert_eq!(every, 4);
    for ((t0, a), (t1, b)) in track.samples.iter().zip(&rows) {
        assert_eq!(t0, t1);
        for k in 0..3 {
            assert!((a[0].pos[k] - b[0].pos[k]).abs() <= 0.5);
        }
        let dy = (a[0].yaw.rem_euclid(360.0) - b[0].yaw).abs();
        assert!(
            dy.min(360.0 - dy) <= 360.0 / 65536.0,
            "yaw {} vs {}",
            a[0].yaw,
            b[0].yaw
        );
        assert_eq!(a[0].health, b[0].health);
        assert_eq!(a[0].flags, b[0].flags);
    }
    assert!(webreplay::decode(&bytes[..bytes.len() - 1]).is_err());
    assert!(webreplay::decode(b"nope").is_err());
}

#[test]
fn out_of_range_positions_are_reported() {
    let track = Track {
        every: 1,
        samples: vec![(
            0,
            vec![PlayerSample {
                pos: [40000.0, 0.0, 0.0],
                ..Default::default()
            }],
        )],
    };
    let (_, _, _, clamped) = webreplay::encode(&track, 1, 0, 0);
    assert_eq!(clamped, 1);
}

// ------------------------------------------------------------- intelligence 0.1
// Closed-form cases only: no human match exists yet to calibrate against.

mod intelligence {
    use super::player;
    use ps_analytics::coach::{Coaching, Moment, Tip, TipKind};
    use ps_analytics::dna::{self, Dna, DnaAxis, DnaCounts};
    use ps_analytics::drills::{self, Exercise, Source};
    use ps_analytics::experiment::*;
    use ps_analytics::inference::{IntervalMethod, Reliability};
    use ps_analytics::model::MatchMeta;
    use ps_analytics::quality::{self, Lineage, Severity};
    use ps_analytics::role::{self, Role, RoleCounts};
    use ps_analytics::skills::{self, Criterion, CriterionStatus, Measure, Skill, Status};
    use ps_analytics::validate::{Check, Validation};
    use std::collections::BTreeMap;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    #[test]
    fn special_functions_match_closed_forms() {
        close(ln_gamma(5.0), 24f64.ln(), 1e-12);
        close(ln_gamma(0.5), std::f64::consts::PI.sqrt().ln(), 1e-12);
        close(ln_gamma(0.25).exp(), 3.625_609_908_221_908, 1e-11);
        // I_x(1, 1) = x, I_x(2, 1) = x², I_½(a, a) = ½.
        close(inc_beta(0.3, 1.0, 1.0), 0.3, 1e-14);
        close(inc_beta(0.3, 2.0, 1.0), 0.09, 1e-14);
        close(inc_beta(0.5, 7.5, 7.5), 0.5, 1e-13);
        // Student: df = 1 is Cauchy, p = 1 − (2/π)·atan t; df = 2: p = 1 − t/√(2 + t²).
        close(student_p(1.0, 1.0), 0.5, 1e-13);
        close(
            student_p(2.0, 1.0),
            1.0 - 2.0 / std::f64::consts::PI * 2f64.atan(),
            1e-13,
        );
        close(student_p(1.0, 2.0), 1.0 - 1.0 / 3f64.sqrt(), 1e-13);
        close(
            student_quantile(0.95, 1.0),
            (0.475 * std::f64::consts::PI).tan(),
            1e-9,
        );
        // df = 2: t = √(2 / (α(2 − α)) − 2) with α = 0.05.
        close(
            student_quantile(0.95, 2.0),
            (2.0f64 / (0.05 * 1.95) - 2.0).sqrt(),
            1e-9,
        );
    }

    #[test]
    fn welch_by_hand() {
        // A: mean 3, var 2.5; B: mean 6, var 10. se² = 2.5/5 + 10/5 = 2.5.
        // df = 2.5² / (0.5²/4 + 2²/4) = 6.25 / 1.0625.
        let w = welch(
            &[1.0, 2.0, 3.0, 4.0, 5.0],
            &[2.0, 4.0, 6.0, 8.0, 10.0],
            0.95,
        )
        .unwrap();
        close(w.diff, 3.0, 1e-12);
        close(w.se, 2.5f64.sqrt(), 1e-12);
        close(w.df, 6.25 / 1.0625, 1e-12);
        close(w.t, 3.0 / 2.5f64.sqrt(), 1e-12);
        close(w.p, student_p(w.t, w.df), 0.0);
        let q = student_quantile(0.95, w.df);
        close(w.interval.lo, 3.0 - q * w.se, 1e-12);
        assert_eq!(w.interval.method, IntervalMethod::StudentT);
        assert!(
            w.interval.lo < 0.0 && w.interval.hi > 0.0,
            "p > 0.05: 0 inside"
        );
        // Not enough data, or no variance at all: no test.
        assert!(welch(&[1.0], &[1.0, 2.0], 0.95).is_none());
        assert!(welch(&[1.0, 1.0], &[2.0, 2.0], 0.95).is_none());
    }

    #[test]
    fn resampling_is_seeded_and_exact_on_degenerate_cases() {
        let a = [1.0; 10];
        let b = [3.0; 10];
        let i = bootstrap_diff(&a, &b, 1000, 0.95, 7).unwrap();
        assert_eq!(
            (i.lo, i.hi, i.method),
            (2.0, 2.0, IntervalMethod::Bootstrap)
        );
        let x: Vec<f64> = (0..20).map(|i| (i * 7 % 11) as f64).collect();
        let y: Vec<f64> = (0..20).map(|i| (i * 5 % 13) as f64 + 1.0).collect();
        let once = bootstrap_diff(&x, &y, 2000, 0.9, 42).unwrap();
        assert_eq!(once, bootstrap_diff(&x, &y, 2000, 0.9, 42).unwrap());
        let observed = y.iter().sum::<f64>() / 20.0 - x.iter().sum::<f64>() / 20.0;
        assert!(once.lo <= observed && observed <= once.hi);
        // Same values in both arms: every relabelling is as extreme, p = 1.
        assert_eq!(permutation_test(&a, &a, 999, 1), Some(1.0));
        // Fully separated arms: only 2 of C(20, 10) relabellings as extreme.
        let p = permutation_test(&[0.0; 10], &[1.0; 10], 999, 1).unwrap();
        assert!(p <= 0.002, "{p}");
        assert!(bootstrap_diff(&[], &b, 1000, 0.95, 1).is_none());
        assert!(permutation_test(&a, &b, 10, 1).is_none());
        let arms = assign(5, 3);
        assert_eq!(arms.iter().filter(|a| **a == Arm::A).count(), 2);
        assert_eq!(arms, assign(5, 3));
    }

    #[test]
    fn beta_binomial_by_hand() {
        // A ~ Beta(1, 1), B ~ Beta(2, 1): P(B > A) = ∫ 2y·y dy = 2/3.
        let r = beta_binomial(0, 0, 1, 1, (1.0, 1.0)).unwrap();
        close(r.p_b_better, 2.0 / 3.0, 1e-12);
        close(r.mean_b, 2.0 / 3.0, 1e-15);
        // Same data: same posterior, P = ½.
        close(
            beta_binomial(37, 80, 37, 80, (1.0, 1.0))
                .unwrap()
                .p_b_better,
            0.5,
            1e-9,
        );
        // Symmetry: P(B > A) + P(A > B) = 1.
        let ab = beta_binomial(12, 40, 20, 41, (1.0, 1.0))
            .unwrap()
            .p_b_better;
        let ba = beta_binomial(20, 41, 12, 40, (1.0, 1.0))
            .unwrap()
            .p_b_better;
        close(ab + ba, 1.0, 1e-9);
        assert!(ab > 0.9);
        assert!(beta_binomial(1, 2, 1, 2, (0.5, 0.5)).is_none());
        assert!(beta_binomial(3, 2, 1, 2, (1.0, 1.0)).is_none());
    }

    #[test]
    fn abba_cancels_a_linear_drift() {
        // Subject 1: A 10, effect +2, drift +1 per block: 10, 13, 14, 13.
        // Subject 2: A 20, effect +2, drift −0.5: 20, 21.5, 21, 18.5.
        let r = abba(&[[10.0, 13.0, 14.0, 13.0], [20.0, 21.5, 21.0, 18.5]], 0.95).unwrap();
        close(r.effect, 2.0, 1e-12);
        close(r.drift, 0.25, 1e-12);
        assert_eq!((r.t, r.p, r.interval), (None, None, None), "no variance");
        // Effects 1 and 3: mean 2, sd √2, se 1, t = 2 with 1 df (Cauchy).
        let r = abba(&[[0.0, 1.0, 1.0, 0.0], [0.0, 3.0, 3.0, 0.0]], 0.95).unwrap();
        close(r.t.unwrap(), 2.0, 1e-12);
        close(
            r.p.unwrap(),
            1.0 - 2.0 / std::f64::consts::PI * 2f64.atan(),
            1e-12,
        );
        assert!(abba(&[], 0.95).is_none());
    }

    fn counts() -> DnaCounts {
        DnaCounts {
            rounds: 40,
            kills: 30,
            damage: 3200,
            rounds_survived: 10,
            opening_kills: 6,
            opening_deaths: 4,
            trade_kills: 5,
            first_shots: 100,
            first_hits: 40,
            hits: 200,
            head_hits: 50,
            shots: 0,
            accurate_shots: 0,
            enemies_flashed: 8,
        }
    }

    #[test]
    fn dna_axes_and_percentiles() {
        let c = counts();
        let v = c.values();
        assert_eq!(v[0], (Some(0.75), 40.0)); // 30 kills / 40 rounds
        assert_eq!(v[3], (Some(0.25), 40.0)); // 10 opening duels / 40 rounds
        assert_eq!(v[4], (Some(0.6), 10.0)); // 6 won / 10 duels
        assert_eq!(v[8], (None, 0.0), "no shot: no ratio");
        // No population: raw values only.
        let d = dna::dna(&c, &BTreeMap::new());
        assert!(d.axes.iter().all(|a| a.percentile.is_none()));
        // 30 players at 0.00..0.29 kills per round, 0.75 above all: percentile 1.
        let pop: Vec<f64> = (0..30).map(|i| i as f64 / 100.0).collect();
        let mut population = BTreeMap::new();
        population.insert("kills_per_round".to_string(), pop.clone());
        population.insert("head_hit_share".to_string(), pop[..29].to_vec());
        let d = dna::dna(&c, &population);
        assert_eq!(d.axes[0].percentile, Some(1.0));
        assert_eq!(d.axes[0].reliability, Reliability::Low); // 40 rounds: 20..80
        assert_eq!(d.axes[7].percentile, None, "29 players: under the minimum");
        let mut sum = c;
        sum.add(&c);
        assert_eq!(sum.values()[0], (Some(0.75), 80.0), "ratio of sums");
    }

    fn ranked(ps: &[f64]) -> Dna {
        Dna {
            version: dna::VERSION.into(),
            axes: ps
                .iter()
                .enumerate()
                .map(|(i, p)| DnaAxis {
                    id: dna::AXES[i].0.into(),
                    value: Some(*p),
                    sample: 1000.0,
                    reliability: Reliability::Good,
                    percentile: Some(*p),
                })
                .collect(),
        }
    }

    #[test]
    fn dna_similarity_and_traits() {
        let a = ranked(&[0.9, 0.2, 0.6, 0.1]);
        let mirror = ranked(&[0.1, 0.8, 0.4, 0.9]);
        close(dna::similarity(&a, &a).unwrap(), 1.0, 1e-12);
        close(dna::similarity(&a, &mirror).unwrap(), -1.0, 1e-12);
        assert!(
            dna::similarity(&a, &ranked(&[0.9, 0.2, 0.6])).is_none(),
            "3 axes"
        );
        let t = dna::traits(&a, 2);
        // 0.9 and 0.1 are both 0.4 from the median: tie broken by id.
        assert_eq!(t[0].0, "kills_per_round");
        assert_eq!(t[1].0, "opening_rate");
    }

    #[test]
    fn roles_are_shares_of_the_team() {
        let mut team = vec![
            RoleCounts {
                rounds: 20,
                opening_duels: 10,
                ..Default::default()
            };
            1
        ];
        for _ in 0..4 {
            team.push(RoleCounts {
                rounds: 20,
                opening_duels: 2,
                enemies_flashed: 1,
                ..Default::default()
            });
        }
        let r = role::infer(&team);
        // 10 of 18 duels: share 0.556, lift 2.78.
        close(r[0].scores[0].share.unwrap(), 10.0 / 18.0, 1e-12);
        close(r[0].scores[0].lift.unwrap(), 50.0 / 18.0, 1e-12);
        assert_eq!(r[0].primary, Some(Role::Entry));
        // Flashes: 4 in the team, under MIN_TEAM_EVENTS; nobody is a support.
        assert!(r.iter().all(|x| !x.roles.contains(&Role::Support)));
        assert_eq!(r[1].primary, None);
        assert_eq!(r[0].scores[3].share, None, "no clutch in the team");
        // Too few rounds: no role at all.
        team[0].rounds = 5;
        assert_eq!(role::infer(&team)[0].primary, None);
    }

    fn crit(metric: &str, min: f64, n: f64) -> Criterion {
        Criterion {
            metric: metric.into(),
            min: Some(min),
            max: None,
            min_sample: n,
        }
    }

    #[test]
    fn skill_tree_statuses() {
        let tree = vec![
            Skill {
                id: "aim".into(),
                requires: vec![],
                criteria: vec![crit("first_bullet_accuracy", 0.3, 50.0)],
            },
            Skill {
                id: "spray".into(),
                requires: vec!["aim".into()],
                criteria: vec![crit("spray_accuracy", 0.2, 100.0)],
            },
            Skill {
                id: "util".into(),
                requires: vec![],
                criteria: vec![crit("enemies_flashed_per_round", 0.5, 20.0)],
            },
        ];
        let mut m = BTreeMap::new();
        m.insert(
            "first_bullet_accuracy".to_string(),
            Measure {
                value: Some(0.4),
                sample: 100.0,
            },
        );
        m.insert(
            "spray_accuracy".to_string(),
            Measure {
                value: Some(0.5),
                sample: 10.0,
            },
        );
        m.insert(
            "enemies_flashed_per_round".to_string(),
            Measure {
                value: Some(0.2),
                sample: 40.0,
            },
        );
        let s = skills::evaluate(&tree, &m).unwrap();
        assert_eq!(s[0].status, Status::Mastered);
        assert_eq!(s[1].status, Status::NotEnoughData, "10 of 100 sprays");
        assert_eq!(s[1].criteria, vec![CriterionStatus::NotEnoughData]);
        assert_eq!(s[2].status, Status::Available);
        m.get_mut("first_bullet_accuracy").unwrap().value = Some(0.1);
        assert_eq!(
            skills::evaluate(&tree, &m).unwrap()[1].status,
            Status::Locked
        );
        let mut cyclic = tree.clone();
        cyclic[0].requires = vec!["spray".into()];
        assert!(skills::check(&cyclic).unwrap_err().contains("cycle"));
        let mut unknown = tree.clone();
        unknown[2].requires = vec!["nope".into()];
        assert!(skills::check(&unknown).unwrap_err().contains("nope"));
    }

    #[test]
    fn drills_follow_tips_then_weak_axes() {
        let tip = |code: &str, kind, params: &[(&str, f64)]| Tip {
            code: code.into(),
            kind,
            sample: 50,
            params: params.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
            examples: vec![Moment {
                round: 3,
                tick: 900,
            }],
        };
        let coach = Coaching {
            version: "0.1".into(),
            tips: vec![
                tip("opening_duels_won", TipKind::Strength, &[]),
                tip(
                    "spray_control",
                    TipKind::Improve,
                    &[("first_accuracy", 0.4)],
                ),
            ],
        };
        let mut d = ranked(&[0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.1, 0.2, 0.05, 0.5]);
        d.axes[7].reliability = Reliability::Low; // head_hit_share: not trusted enough
        let s = drills::session(Some(&coach), Some(&d));
        let ex: Vec<Exercise> = s.drills.iter().map(|x| x.exercise).collect();
        // Spray from the tip; then accurate_speed_share (0.05), first bullets (0.1).
        assert_eq!(
            ex,
            vec![
                Exercise::SprayControl,
                Exercise::CounterStrafe,
                Exercise::Flicks
            ]
        );
        close(s.drills[0].success.min.unwrap(), 0.4 - 0.15, 1e-12);
        assert_eq!(s.drills[0].moments.len(), 1);
        assert!(
            matches!(&s.drills[1].source, Source::Dna { axis, .. } if axis == "accurate_speed_share")
        );
        assert!(drills::session(None, None).drills.is_empty());
    }

    fn meta() -> MatchMeta {
        MatchMeta {
            match_id: "ab".repeat(16),
            analysis_version: 3,
            game_version: "0.0.0-test".into(),
            map: "ps_citadel".into(),
            profile: "competitive".into(),
            mode: "competitive".into(),
            tick_rate: 128,
            seed: 1,
            data_fingerprint: "00".repeat(8),
            started_unix: 0,
            ticks: 0,
            duration_s: 0.0,
            bots_only: false,
            truncated: false,
            score: [13, 7],
            winner_squad: Some(0),
            finished: true,
            source: None,
        }
    }

    #[test]
    fn data_quality_rules() {
        let ok = Validation {
            checks: vec![Check {
                name: "kills".into(),
                ok: true,
                detail: String::new(),
            }],
        };
        let mut bot = player(2, 1);
        bot.bot = true;
        let players = vec![player(0, 0), player(1, 1), bot];
        let q = quality::assess(&meta(), &ok, 20, &players);
        assert!(q.stats && q.population);
        assert_eq!(
            q.population_pids,
            vec![0, 1],
            "bots never enter a population"
        );
        assert_eq!(q.issues[0].severity, Severity::Info);
        let mut m = meta();
        m.truncated = true;
        let q = quality::assess(&m, &ok, 20, &players);
        assert!(q.stats && !q.population && q.population_pids.is_empty());
        let q = quality::assess(&meta(), &ok, 3, &players);
        assert!(q.issues.iter().any(|i| i.code == "short_match"));
        let bad = Validation {
            checks: vec![Check {
                name: "damage".into(),
                ok: false,
                detail: String::new(),
            }],
        };
        let q = quality::assess(&meta(), &bad, 20, &players);
        assert!(!q.stats && !q.population);
        assert_eq!(q.issues[0].detail, "damage");
    }

    #[test]
    fn lineage_finds_stale_analyses() {
        let current = Lineage {
            match_id: "m".into(),
            game_version: "g".into(),
            data_fingerprint: "f".into(),
            final_state_hash: "h".into(),
            analysis_version: 3,
            modules: quality::module_versions(),
        };
        assert_eq!(quality::stale(&current, &current), Ok(vec![]));
        let mut old = current.clone();
        old.analysis_version = 2;
        old.modules.insert("dna".into(), "0.0".into());
        old.modules.remove("role");
        let why = quality::stale(&old, &current).unwrap();
        assert_eq!(
            why,
            vec![
                "analysis_version 2 → 3",
                "dna 0.0 → 0.1",
                "role absent → 0.1"
            ]
        );
        let mut other = current.clone();
        other.match_id = "x".into();
        assert!(quality::stale(&other, &current).is_err());
    }
}

#[test]
fn kast_after_a_loss_a_win_and_a_losing_streak() {
    let mut log = base();
    // Defense (squad 1) wins rounds 1 and 2, attack wins round 3, then round 4.
    log.rounds.push(round(1, 0, D, &[0, 1], &[2, 3]));
    log.rounds.push(round(2, 20000, D, &[0, 1], &[2, 3]));
    log.rounds.push(round(3, 40000, A, &[0, 1], &[2, 3]));
    log.rounds.push(round(4, 60000, A, &[0, 1], &[2, 3]));
    // Player 0 dies without trade in rounds 2 and 4 (no KAST there).
    log.kills.push(kill(20500, 2, Some(2), 0, D, A));
    log.kills.push(kill(60500, 4, Some(2), 0, D, A));
    let s = player_stats(&log);
    let c = &s[0].counts;
    // Round 2 after a loss (KAST no), round 3 after 2 losses (KAST yes: survived),
    // round 4 after a win (KAST no).
    assert_eq!((c.after_loss_rounds, c.after_loss_kast), (2, 1));
    assert_eq!((c.after_streak_rounds, c.after_streak_kast), (1, 1));
    assert_eq!((c.after_win_rounds, c.after_win_kast), (1, 0));
    // Player 2 (winner of rounds 1-2): after wins in rounds 2 and 3, after a loss in 4.
    let c = &s[2].counts;
    assert_eq!((c.after_win_rounds, c.after_loss_rounds), (2, 1));
}

#[test]
fn extra_context_metrics() {
    use ps_analytics::extra::extras;
    let mut log = base();
    let live = 100;
    let s = |x: u32| live + x * RATE;
    // Round 1, attack (0, 1) wins. Round 2, defense wins, nobody dies.
    log.rounds.push(round(1, 0, A, &[0, 1], &[2, 3]));
    log.rounds.push(round(2, 20000, D, &[0, 1], &[2, 3]));
    // 0 kills 2 at 10 s, headshot, from 100 u higher; 2 carried 3000.
    let mut k1 = kill(s(10), 1, Some(0), 2, A, D);
    k1.headshot = true;
    k1.killer_pos = Some([0.0, 100.0, 0.0]);
    k1.victim_pos = [0.0, 0.0, 500.0];
    k1.victim_value = 3000;
    // 3 kills 0 at 12 s, through a wall, 0 blinded; 0 died at (0, 0, 300).
    let mut k2 = kill(s(12), 1, Some(3), 0, D, A);
    k2.penetrated = true;
    k2.context.victim_blind = true;
    k2.killer_pos = Some([0.0, 0.0, 0.0]);
    k2.victim_pos = [0.0, 0.0, 300.0];
    // 1 trades 0 at 13 s from (100, 0, 300): 100 u from where 0 died.
    let mut k3 = kill(s(13), 1, Some(1), 3, A, D);
    k3.killer_pos = Some([100.0, 0.0, 300.0]);
    log.kills.extend([k1, k2, k3]);
    // The killing bullet of 0 is a first bullet; 0 hit 2 once; 0 hit 3 before 1 killed him.
    log.shots.push(ShotRec {
        tick: s(10),
        round: 1,
        shooter: 0,
        weapon: "rifle".into(),
        origin: [0.0; 3],
        end: [0.0; 3],
        speed: 0.0,
        accurate_speed: true,
        on_ground: true,
        recoil_index: 0.0,
        spread_deg: 0.0,
        movement: ShotMove::Static,
        stop_ms: None,
        hit: None,
    });
    for (tick, victim) in [(s(10), 2), (s(11), 3)] {
        log.damages.push(DamageRec {
            tick,
            round: 1,
            attacker: Some(0),
            victim,
            amount: 50,
            group: Some("chest".into()),
            team_damage: false,
        });
    }
    // 0 throws a flash that blinds 2 (enemy) and 0.
    log.grenades.push(GrenadeRec {
        id: 1,
        kind: "flash".into(),
        thrower: Some(0),
        round: 1,
        throw_tick: s(2),
        detonate_tick: Some(s(3)),
        detonate_pos: None,
        effect_end_tick: None,
        radius: None,
        path: Vec::new(),
    });
    for (victim, enemy) in [(2, true), (0, false)] {
        log.flashes.push(FlashRec {
            tick: s(3),
            round: 1,
            victim,
            thrower: Some(0),
            duration: 2.0,
            enemy: Some(enemy),
        });
    }
    let x = extras(&log, &[]);
    let ratio = |p: usize, id: &str| {
        let c = &x[p].comps[id];
        (c.n, c.d.unwrap())
    };
    assert_eq!(ratio(0, "death.while_blind_share"), (1.0, 1.0));
    assert_eq!(ratio(0, "death.wallbanged_share"), (1.0, 1.0));
    assert_eq!(ratio(0, "death.headshot_share"), (0.0, 1.0));
    assert_eq!(ratio(2, "death.headshot_share"), (1.0, 1.0));
    assert_eq!(ratio(0, "kills.height_advantage_share"), (1.0, 1.0));
    assert_eq!(ratio(2, "death.height_disadvantage_share"), (1.0, 1.0));
    assert_eq!(x[0].samples["kills.time_in_round"], vec![10.0]);
    assert_eq!(x[0].samples["death.time_in_round"], vec![12.0]);
    assert_eq!(ratio(0, "kills.first_bullet_share"), (1.0, 1.0));
    assert_eq!(ratio(0, "kills.one_hit_share"), (1.0, 1.0));
    // 3000 destroyed over 2 rounds.
    assert_eq!(ratio(0, "economy.enemy_value_destroyed"), (3000.0, 2.0));
    // Round 2 lost, 0 alive at the end: a save.
    assert_eq!(ratio(0, "economy.save_rate"), (1.0, 1.0));
    // Round 1 opened by 0's kill and won.
    assert_eq!(ratio(0, "impact.opening_kill_conversion"), (1.0, 1.0));
    assert_eq!(ratio(0, "impact.round_win_with_kill"), (1.0, 1.0));
    assert_eq!(x[0].samples["opening.timing"], vec![10.0]);
    // 2 died first, the round was lost, 3 avenged him (killed 0 within 5 s).
    assert_eq!(ratio(2, "impact.opening_death_loss_rate"), (1.0, 1.0));
    assert_eq!(ratio(2, "opening.traded_rate"), (1.0, 1.0));
    assert_eq!(x[1].samples["trading.trader_distance"], vec![100.0]);
    // Alive 12 s of round 1 and the whole 115 s of round 2.
    let (a, l) = ratio(0, "general.alive_share");
    assert_eq!(
        (a, l),
        ((12 + 115) as f64 * RATE as f64, 230.0 * RATE as f64)
    );
    // Flash: 1 enemy, self-flash, not wasted.
    assert_eq!(ratio(0, "utility.enemies_per_flash"), (1.0, 1.0));
    assert_eq!(ratio(0, "utility.self_flash_rate"), (1.0, 1.0));
    assert_eq!(ratio(0, "utility.wasted_flash_rate"), (0.0, 1.0));
    // 1 killed 3, whom 0 had hit before.
    assert_eq!(ratio(0, "teamplay.damage_contribution_rate"), (1.0, 1.0));
}

#[test]
fn pressure_spacing_overlap_and_counter_strafe() {
    use ps_analytics::extra::extras;
    use ps_analytics::tactics::{IncidentKind, interference};
    let mut log = base();
    // Round 1 (live at 100): 2 kills 1 at 5 s, 0 is then alone against 2 and
    // 3 (pressure from 5 s) until 3 kills 0 at 20 s.
    let s = |x: u32| 100 + x * RATE;
    log.rounds.push(round(1, 0, D, &[0, 1], &[2, 3]));
    log.kills.push(kill(s(5), 1, Some(2), 1, D, A));
    log.kills.push(kill(s(20), 1, Some(3), 0, D, A));
    let shot = |t: u32, hit: bool, mv: ShotMove, stop: Option<f32>| ShotRec {
        tick: t,
        round: 1,
        shooter: 0,
        weapon: "rifle".into(),
        origin: [0.0; 3],
        end: [0.0; 3],
        speed: 0.0,
        accurate_speed: mv != ShotMove::Moving,
        on_ground: true,
        recoil_index: 0.0,
        spread_deg: 0.0,
        movement: mv,
        stop_ms: stop,
        hit: hit.then(|| ShotHitRec {
            victim: 2,
            group: "chest".into(),
            distance: 500.0,
            damage: 20,
            killed: false,
            teammate: false,
        }),
    };
    // Outside pressure: two hits at accurate speed. Under pressure: one hit
    // after a 40 ms counter-strafe, one miss while moving.
    log.shots.extend([
        shot(s(1), true, ShotMove::Static, None),
        shot(s(2), true, ShotMove::Static, None),
        shot(s(8), true, ShotMove::CounterStrafe, Some(40.0)),
        shot(s(9), false, ShotMove::Moving, None),
    ]);
    // Round 2 (live at 20100): 3 kills 0 at 1 s then 1 at 2 s, 100 u apart:
    // bad spacing. A flash of 1 bursts 0.5 s after 0's death, 500 u away:
    // premature exposure of 0.
    let t = |x: u32| 20100 + x * RATE;
    log.rounds.push(round(2, 20000, D, &[0, 1], &[2, 3]));
    let mut a = kill(t(1), 2, Some(3), 0, D, A);
    a.victim_pos = [0.0, 0.0, 0.0];
    let mut b = kill(t(2), 2, Some(3), 1, D, A);
    b.victim_pos = [100.0, 0.0, 0.0];
    log.kills.extend([a, b]);
    let nade = |id: u16, kind: &str, by: Pid, burst: u32, end: Option<u32>, pos: Pos| GrenadeRec {
        id,
        kind: kind.into(),
        thrower: Some(by),
        round: 2,
        throw_tick: t(0),
        detonate_tick: Some(burst),
        detonate_pos: Some(pos),
        effect_end_tick: end,
        radius: Some(144.0),
        path: Vec::new(),
    };
    log.grenades.extend([
        nade(1, "flash", 1, t(1) + RATE / 2, None, [0.0, 0.0, 500.0]),
        // 1's smoke first, then 0's smoke inside it: 0 overlaps, 1 does not.
        nade(
            2,
            "smoke",
            1,
            t(0) + 10,
            Some(t(0) + 18 * RATE),
            [0.0, 0.0, 0.0],
        ),
        nade(
            3,
            "smoke",
            0,
            t(0) + 20,
            Some(t(0) + 18 * RATE),
            [50.0, 0.0, 0.0],
        ),
    ]);
    let x = extras(&log, &[]);
    let ratio = |p: usize, id: &str| {
        let c = &x[p].comps[id];
        (c.n, c.d.unwrap())
    };
    // Σ (hit − 1.0) over 2 pressure shots = 1 − 2.
    assert_eq!(ratio(0, "clutch.pressure_aim_delta"), (-1.0, 2.0));
    assert_eq!(ratio(0, "clutch.pressure_movement_delta"), (-1.0, 2.0));
    // Deaths of 0: one under pressure (round 1), one outside (round 2), none
    // in sight of two enemies: Σ (0 − 0) over 1 pressure death.
    assert_eq!(ratio(0, "clutch.pressure_decision_delta"), (0.0, 1.0));
    assert_eq!(x[0].samples["movement.counter_strafe_timing"], vec![40.0]);
    assert_eq!(ratio(0, "utility.overlap"), (1.0, 1.0));
    assert_eq!(ratio(1, "utility.overlap"), (0.0, 1.0));
    let inc = interference(&log);
    let has = |k: IncidentKind, p: Pid, m: Pid| {
        inc.iter()
            .any(|i| i.kind == k && i.player == p && i.teammate == m)
    };
    assert!(has(IncidentKind::BadSpacing, 0, 1));
    assert!(has(IncidentKind::PrematureExposure, 0, 1));
    // Round 1: 1 and 0 died 15 s apart: no spacing incident.
    assert_eq!(
        inc.iter()
            .filter(|i| i.kind == IncidentKind::BadSpacing)
            .count(),
        1
    );
}

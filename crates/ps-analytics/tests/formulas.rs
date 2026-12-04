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

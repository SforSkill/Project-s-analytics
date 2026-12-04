//! Coach rules on hand-built logs: every expected value is computed by hand in
//! the comments, from the rules of `docs/coach.md`.

use ps_analytics::coach::{Coaching, Moment, TipKind, coaching};
use ps_analytics::model::*;
use ps_analytics::stats::player_stats;

const RATE: u32 = 128;
const A: Side = Side::Attack;
const D: Side = Side::Defense;

fn player(pid: Pid, squad: u8) -> PlayerInfo {
    PlayerInfo {
        pid,
        slot: pid as u8,
        name: format!("P{pid}"),
        bot: false,
        squad,
    }
}

/// Round `n` (1-based): freeze at `start(n)`, live 100 ticks later, 115 s long.
fn start(n: u16) -> u32 {
    n as u32 * 20_000
}
fn live(n: u16) -> u32 {
    start(n) + 100
}

fn round(n: u16) -> RoundLog {
    let roster = [(0, A), (1, A), (2, D), (3, D)]
        .into_iter()
        .map(|(pid, side)| RoundPlayer {
            pid,
            side,
            money_start: 800,
            spent: 0,
            equipment_value: 0,
            buy: BuyKind::Eco,
        })
        .collect();
    RoundLog {
        number: n,
        freeze_tick: start(n),
        live_tick: Some(live(n)),
        end_tick: Some(live(n) + 115 * RATE),
        winner: Some(A),
        winner_squad: Some(0),
        reason: None,
        mvp: None,
        squad0_side: A,
        score_after: [0, 0],
        roster,
    }
}

/// 2v2 (attackers 0, 1; defenders 2, 3) over `rounds` rounds, no event.
fn base(rounds: u16) -> MatchLog {
    MatchLog {
        players: vec![player(0, 0), player(1, 0), player(2, 1), player(3, 1)],
        rounds: (1..=rounds).map(round).collect(),
        tick_rate: RATE,
        track: Track {
            every: 4,
            samples: Vec::new(),
        },
        ..Default::default()
    }
}

/// A shot by player 0. `hit`: `None` = miss, `Some(teammate)`.
fn shot(
    tick: u32,
    round: u16,
    accurate_speed: bool,
    recoil_index: f32,
    hit: Option<bool>,
) -> ShotRec {
    ShotRec {
        tick,
        round,
        shooter: 0,
        weapon: "rifle".into(),
        origin: [0.0; 3],
        end: [0.0; 3],
        speed: if accurate_speed { 0.0 } else { 200.0 },
        accurate_speed,
        on_ground: true,
        recoil_index,
        spread_deg: 0.0,
        movement: ShotMove::Static,
        stop_ms: None,
        hit: hit.map(|teammate| ShotHitRec {
            victim: if teammate { 1 } else { 2 },
            group: "chest".into(),
            distance: 500.0,
            damage: 20,
            killed: false,
            teammate,
        }),
    }
}

/// `n` shots spread over rounds 1–5, the first `hits` of which hit an enemy.
fn shots(n: u32, hits: u32, accurate_speed: bool, recoil_index: f32, offset: u32) -> Vec<ShotRec> {
    (0..n)
        .map(|i| {
            let r = (i % 5) as u16 + 1;
            let hit = (i < hits).then_some(false);
            shot(live(r) + offset + i, r, accurate_speed, recoil_index, hit)
        })
        .collect()
}

fn kill(round: u16, dt: u32, killer: Pid, victim: Pid) -> KillRec {
    let side = |p: Pid| if p < 2 { A } else { D };
    KillRec {
        tick: live(round) + dt,
        round,
        killer: Some(killer),
        victim,
        assister: None,
        weapon: Some("rifle".into()),
        headshot: false,
        penetrated: false,
        team_kill: side(killer) == side(victim),
        killer_side: Some(side(killer)),
        victim_side: side(victim),
        killer_pos: None,
        victim_pos: [0.0; 3],
        distance: None,
        victim_value: 0,
        context: KillContext::default(),
    }
}

fn coach_of(log: &MatchLog, pid: usize) -> Option<Coaching> {
    coaching(log, &player_stats(log)).swap_remove(pid)
}

fn codes(c: &Coaching) -> Vec<&str> {
    c.tips.iter().map(|t| t.code.as_str()).collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn no_advice_under_five_rounds() {
    let log = base(4);
    assert_eq!(coach_of(&log, 0), None);
    let log = base(5);
    assert_eq!(coach_of(&log, 0).unwrap().tips, vec![]);
}

#[test]
fn shooting_while_moving() {
    // 20 shots at accurate speed, 10 hits; 20 above it, 2 enemy hits and 1
    // teammate hit (a miss). accurate_pct = 20 / 40 = 0.5 < 0.70.
    let mut log = base(5);
    log.shots = shots(20, 10, true, 0.0, 0);
    let mut moving = shots(20, 2, false, 0.0, 1000);
    moving[10].hit = shot(0, 1, false, 0.0, Some(true)).hit;
    log.shots.extend(moving);
    let c = coach_of(&log, 0).unwrap();
    assert_eq!(codes(&c), ["shooting_while_moving"]);
    let t = &c.tips[0];
    assert_eq!(t.kind, TipKind::Improve);
    assert_eq!(t.sample, 40);
    assert!(close(t.params["accurate_pct"], 0.5));
    assert!(close(t.params["moving_accuracy"], 2.0 / 20.0));
    assert!(close(t.params["still_accuracy"], 10.0 / 20.0));
    // Missed moving shots, one per round, earliest rounds first. Moving shot i
    // is in round i % 5 + 1; shots 0 and 1 hit, so round 1's first miss is i = 5,
    // round 2's is i = 6, round 3's is i = 2.
    assert_eq!(
        t.examples,
        vec![
            Moment {
                round: 1,
                tick: live(1) + 1005
            },
            Moment {
                round: 2,
                tick: live(2) + 1006
            },
            Moment {
                round: 3,
                tick: live(3) + 1002
            },
        ]
    );
}

#[test]
fn shooting_while_moving_thresholds() {
    // 28 / 40 = 0.70: not under the threshold.
    let mut log = base(5);
    log.shots = shots(28, 0, true, 0.0, 0);
    log.shots.extend(shots(12, 0, false, 0.0, 1000));
    assert_eq!(coach_of(&log, 0).unwrap().tips, vec![]);

    // 29 shots: too few, even all moving.
    log.shots = shots(29, 0, false, 0.0, 0);
    assert_eq!(coach_of(&log, 0).unwrap().tips, vec![]);

    // 40 moving shots during the freeze time: not counted.
    log.shots = shots(40, 0, false, 0.0, 0);
    for s in &mut log.shots {
        s.tick = start(s.round) + 1;
    }
    assert_eq!(coach_of(&log, 0).unwrap().tips, vec![]);
}

#[test]
fn spray_control() {
    // First bullets: 20 shots, 12 hits (0.60). Spray: 40 shots, 16 hits (0.40).
    // Drop 0.20 >= 0.15; spray share 40 / 60.
    let mut log = base(5);
    log.shots = shots(20, 12, true, 0.0, 0);
    log.shots.extend(shots(40, 16, true, 3.0, 1000));
    let c = coach_of(&log, 0).unwrap();
    assert_eq!(codes(&c), ["spray_control"]);
    let t = &c.tips[0];
    assert_eq!(t.sample, 60);
    assert!(close(t.params["first_accuracy"], 0.6));
    assert!(close(t.params["spray_accuracy"], 0.4));
    assert!(close(t.params["spray_share"], 40.0 / 60.0));

    // Spray at 22 / 40 = 0.55: drop 0.05, no tip.
    log.shots = shots(20, 12, true, 0.0, 0);
    log.shots.extend(shots(40, 22, true, 3.0, 1000));
    assert_eq!(coach_of(&log, 0).unwrap().tips, vec![]);
}

#[test]
fn opening_duels() {
    // Player 0 dies first in rounds 1, 2, 3 and kills first in round 4: lost 3,
    // won 1; 3 >= 3 and 3 >= 2 × 1.
    let mut log = base(5);
    log.kills = vec![
        kill(1, 50, 2, 0),
        kill(2, 50, 3, 0),
        kill(3, 50, 2, 0),
        kill(4, 50, 0, 2),
    ];
    let c = coach_of(&log, 0).unwrap();
    assert_eq!(codes(&c), ["opening_duels_lost"]);
    let t = &c.tips[0];
    assert_eq!((t.params["won"], t.params["lost"]), (1.0, 3.0));
    assert_eq!(t.examples.len(), 3);
    assert_eq!(
        t.examples[0],
        Moment {
            round: 1,
            tick: live(1) + 50
        }
    );
    // Player 2: won 2, lost 1, under the minimum of 3.
    assert_eq!(coach_of(&log, 2).unwrap().tips, vec![]);

    // A team kill opening a round leaves the round without an opening duel
    // (same rule as `stats`): in round 5, 1 kills teammate 0, then 2 kills 1.
    // Player 2 stays at won 2, lost 1.
    log.kills.push(kill(5, 10, 1, 0));
    log.kills.push(kill(5, 20, 2, 1));
    assert_eq!(coach_of(&log, 2).unwrap().tips, vec![]);
    // A fourth opening for player 2 in round 5 instead: won 3, lost 1.
    log.kills.truncate(4);
    log.kills.push(kill(5, 20, 2, 1));
    let p2 = coach_of(&log, 2).unwrap();
    assert_eq!(codes(&p2), ["opening_duels_won"]);
    assert_eq!(
        (p2.tips[0].params["won"], p2.tips[0].params["lost"]),
        (3.0, 1.0)
    );
    assert_eq!(p2.tips[0].kind, TipKind::Strength);
}

#[test]
fn team_flashes_and_damage() {
    let mut log = base(5);
    // Player 0 blinds teammate 1 three times and enemy 2 once; blinds themself once (ignored).
    for (r, victim, enemy) in [
        (1, 1, false),
        (2, 1, false),
        (3, 1, false),
        (4, 2, true),
        (5, 0, false),
    ] {
        log.flashes.push(FlashRec {
            tick: live(r) + 10,
            round: r,
            victim,
            thrower: Some(0),
            duration: 2.0,
            enemy: Some(enemy),
        });
    }
    // 60 + 50 = 110 team damage >= 100.
    for (r, amount) in [(1, 60), (2, 50)] {
        log.damages.push(DamageRec {
            tick: live(r) + 20,
            round: r,
            attacker: Some(0),
            victim: 1,
            amount,
            group: None,
            team_damage: true,
        });
    }
    let c = coach_of(&log, 0).unwrap();
    assert_eq!(codes(&c), ["team_flashes", "team_damage"]);
    let f = &c.tips[0];
    assert_eq!(
        (f.params["teammates"], f.params["enemies"], f.sample),
        (3.0, 1.0, 4)
    );
    assert_eq!(
        f.examples.iter().map(|m| m.round).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    let d = &c.tips[1];
    assert_eq!((d.params["damage"], d.params["team_kills"]), (110.0, 0.0));

    // 99 team damage and no team kill: no tip.
    log.damages[1].amount = 39;
    assert_eq!(codes(&coach_of(&log, 0).unwrap()), ["team_flashes"]);
}

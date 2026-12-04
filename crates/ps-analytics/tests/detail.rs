//! Detailed statistics on a hand-built log: every expected value is computed
//! by hand in the comments, from the rules of `docs/statistics.md`.

use ps_analytics::collect::{buy_kind, resolve_sightings};
use ps_analytics::detail::{Detail, bullet_rank, detail, median};
use ps_analytics::model::*;
use ps_analytics::stats::player_stats;
use std::collections::BTreeMap;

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

fn live(n: u16) -> u32 {
    n as u32 * 20_000 + 100
}

/// Round `n`: player 0 on a full buy (4 400), player 2 on an eco (850).
fn round(n: u16, winner: Side) -> RoundLog {
    let rp = |pid, side, value, buy| RoundPlayer {
        pid,
        side,
        money_start: 5_000,
        spent: 1_000,
        equipment_value: value,
        buy,
    };
    RoundLog {
        number: n,
        freeze_tick: live(n) - 100,
        live_tick: Some(live(n)),
        end_tick: Some(live(n) + 115 * RATE),
        winner: Some(winner),
        winner_squad: None,
        reason: None,
        mvp: None,
        squad0_side: A,
        score_after: [0, 0],
        roster: vec![
            rp(0, A, 4_400, BuyKind::Full),
            rp(1, A, 4_400, BuyKind::Full),
            rp(2, D, 850, BuyKind::Eco),
            rp(3, D, 850, BuyKind::Eco),
        ],
    }
}

fn shot(tick: u32, movement: ShotMove, recoil_index: f32, hit: Option<(&str, bool)>) -> ShotRec {
    ShotRec {
        tick,
        round: 1,
        shooter: 0,
        weapon: "rifle".into(),
        origin: [0.0; 3],
        end: [0.0; 3],
        speed: 0.0,
        accurate_speed: !matches!(movement, ShotMove::Moving | ShotMove::Air),
        on_ground: movement != ShotMove::Air,
        recoil_index,
        spread_deg: 0.0,
        movement,
        stop_ms: matches!(movement, ShotMove::CounterStrafe | ShotMove::Stopped).then_some(100.0),
        hit: hit.map(|(group, killed)| ShotHitRec {
            victim: 2,
            group: group.into(),
            distance: 400.0,
            damage: 30,
            killed,
            teammate: false,
        }),
    }
}

fn kill(tick: u32, killer: Pid, victim: Pid, context: KillContext) -> KillRec {
    let side = |p: Pid| if p < 2 { A } else { D };
    KillRec {
        tick,
        round: 1,
        killer: Some(killer),
        victim,
        assister: None,
        weapon: Some("rifle".into()),
        headshot: false,
        penetrated: false,
        team_kill: false,
        killer_side: Some(side(killer)),
        victim_side: side(victim),
        killer_pos: None,
        victim_pos: [0.0; 3],
        distance: Some(400.0),
        victim_value: if victim < 2 { 4_400 } else { 850 },
        context,
    }
}

fn sighting(tick: u32, error: f32, pitch_error: f32, mutual: bool) -> Sighting {
    Sighting {
        tick,
        round: 1,
        observer: 0,
        enemy: 2,
        error,
        yaw_error: 0.0,
        pitch_error,
        distance: 800.0,
        in_front: error < 90.0,
        mutual,
        shot_after: None,
        damage_after: None,
        outcome: SightOutcome::None,
    }
}

fn base() -> MatchLog {
    MatchLog {
        players: vec![player(0, 0), player(1, 0), player(2, 1), player(3, 1)],
        rounds: vec![round(1, A), round(2, D)],
        tick_rate: RATE,
        ..Default::default()
    }
}

fn run(log: &MatchLog) -> Vec<Detail> {
    let prices = BTreeMap::from([("flash".to_string(), 200), ("smoke".to_string(), 300)]);
    detail(log, &player_stats(log), &prices)
}

fn close(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-9)
}

#[test]
fn helpers() {
    assert_eq!(median(vec![]), None);
    assert_eq!(median(vec![3.0, 1.0, 2.0]), Some(2.0));
    assert_eq!(median(vec![4.0, 1.0, 2.0, 3.0]), Some(2.5));
    assert_eq!(bullet_rank(0.0), 1);
    assert_eq!(bullet_rank(0.99), 1);
    assert_eq!(bullet_rank(3.2), 4);
    // Limits of a catalog with a 1 000 helmet and a 2 700 rifle.
    assert_eq!(buy_kind(999, (1_000, 3_700)), BuyKind::Eco);
    assert_eq!(buy_kind(1_000, (1_000, 3_700)), BuyKind::Force);
    assert_eq!(buy_kind(3_700, (1_000, 3_700)), BuyKind::Full);
}

#[test]
fn movement_spray_and_weapons() {
    let mut log = base();
    let t = live(1);
    log.shots = vec![
        // 3 counter-strafed (2 hits), 1 stopped (miss), 2 moving, 1 in the air, 2 static.
        shot(t + 10, ShotMove::CounterStrafe, 0.0, Some(("head", false))),
        shot(t + 20, ShotMove::CounterStrafe, 1.0, Some(("chest", false))),
        shot(t + 30, ShotMove::CounterStrafe, 2.5, None),
        shot(t + 40, ShotMove::Stopped, 0.0, None),
        shot(t + 50, ShotMove::Moving, 4.0, Some(("legs", true))),
        shot(t + 60, ShotMove::Moving, 6.0, None),
        shot(t + 70, ShotMove::Air, 0.0, None),
        shot(t + 80, ShotMove::Static, 10.0, Some(("head", false))),
        // Outside the live phase: ignored.
        shot(t - 50, ShotMove::Static, 0.0, Some(("head", false))),
        shot(t + 90, ShotMove::Static, 0.0, None),
    ];
    log.kills = vec![kill(t + 50, 0, 2, KillContext::default())];
    let d = &run(&log)[0];
    let m = &d.movement;
    assert_eq!((m.counter_strafe.shots, m.counter_strafe.hits), (3, 2));
    assert_eq!(
        (m.stopped.shots, m.moving.shots, m.air.shots, m.still.shots),
        (1, 2, 1, 2)
    );
    // 3 / (3 + 1).
    assert!(close(m.counter_strafe_pct, 0.75));
    // (2 moving + 1 air) / 9 live shots.
    assert!(close(m.moving_pct, 3.0 / 9.0));
    assert!(close(m.mean_stop_ms, 100.0));
    // Ranks: 1,2,3,1,5,7,1,11,1 → buckets 1: 4 shots (1 hit), 2–3: 2 (1), 4–6: 1 (1), 7–10: 1 (0), 11+: 1 (1).
    let spray: Vec<(u32, u32, u32)> = d.spray.iter().map(|b| (b.from, b.shots, b.hits)).collect();
    assert_eq!(
        spray,
        vec![(1, 4, 1), (2, 2, 1), (4, 1, 1), (7, 1, 0), (11, 1, 1)]
    );
    assert_eq!(d.hit_groups.get("head"), Some(&2));
    assert_eq!(d.hit_groups.get("legs"), Some(&1));
    let w = &d.weapons[0];
    assert_eq!(
        (
            w.weapon.as_str(),
            w.kills,
            w.shots,
            w.hits,
            w.head_hits,
            w.damage
        ),
        ("rifle", 1, 9, 4, 2, 120)
    );
    // The killing shot was fired while moving.
    assert_eq!(d.kills.moving, 1);
}

#[test]
fn kill_context_entry_and_flash_assist() {
    let mut log = base();
    let t = live(1);
    let smoke = KillContext {
        through_smoke: true,
        killer_blind: true,
        ..Default::default()
    };
    let assisted = KillContext {
        victim_blind: true,
        flash_assist: Some(1),
        killer_airborne: true,
        ..Default::default()
    };
    let mut far = kill(t + 300, 0, 3, assisted);
    far.distance = Some(2_000.0);
    far.penetrated = true;
    log.kills = vec![
        // Opening duel of round 1, won by 0, through a smoke while blind.
        kill(t + 100, 0, 2, smoke),
        far,
        // Round 2: 2 opens on 0.
        KillRec {
            round: 2,
            ..kill(live(2) + 100, 2, 0, KillContext::default())
        },
    ];
    let d = run(&log);
    let k = &d[0].kills;
    assert_eq!(
        (
            k.through_smoke,
            k.while_blind,
            k.blind_victim,
            k.airborne,
            k.wallbang
        ),
        (1, 1, 1, 1, 1)
    );
    assert_eq!((k.close, k.mid, k.long), (1, 0, 1));
    assert_eq!(d[1].kills.flash_assists, 1);
    assert_eq!(d[1].utility.flash_assists, 1);
    // 0 took both opening duels in 2 rounds, won one.
    let e = &d[0].entry;
    assert_eq!((e.attempts, e.won), (2, 1));
    assert!(close(e.attempt_pct, 1.0));
    assert!(close(e.success_pct, 0.5));
    // Economy of 0: killed 850 + 850, lost 4 400 once.
    let ec = &d[0].economy;
    assert_eq!((ec.value_killed, ec.value_lost), (1_700, 4_400));
    assert!(close(ec.value_ratio, 1_700.0 / 4_400.0));
    // Two full buys: round 1 won (2 kills), round 2 lost.
    assert_eq!((ec.full.rounds, ec.full.won, ec.full.kills), (2, 1, 2));
    assert_eq!((ec.spent, ec.equipment), (2_000, 8_800));
}

#[test]
fn crosshair_placement() {
    let mut log = base();
    let t = live(1);
    log.sightings = vec![
        sighting(t + 10, 2.0, 1.0, false),
        sighting(t + 1_000, 8.0, 5.0, true),
        sighting(t + 2_000, 20.0, -6.0, true),
        // Behind: counted as a sighting, not in the placement figures.
        sighting(t + 3_000, 150.0, 0.0, false),
    ];
    // First shot of 0 64 ticks (500 ms) after the first sighting; damage on 2
    // at 96 ticks (750 ms); 0 kills 2 at 128 ticks.
    log.shots = vec![shot(t + 74, ShotMove::Static, 0.0, None)];
    log.damages = vec![DamageRec {
        tick: t + 106,
        round: 1,
        attacker: Some(0),
        victim: 2,
        amount: 100,
        group: Some("head".into()),
        team_damage: false,
    }];
    log.kills = vec![kill(t + 138, 0, 2, KillContext::default())];
    resolve_sightings(&mut log);
    assert_eq!(log.sightings[0].shot_after, Some(64));
    assert_eq!(log.sightings[0].damage_after, Some(96));
    assert_eq!(log.sightings[0].outcome, SightOutcome::Kill);
    assert_eq!(log.sightings[1].outcome, SightOutcome::None);
    let c = &run(&log)[0].crosshair;
    assert_eq!((c.sightings, c.in_front), (4, 3));
    // Pre-aimed (≤ 5°): 1 of 3. Errors 2, 8, 20 → median 8; pitch 1, 5, −6 → 1.
    assert!(close(c.preaim_pct, 1.0 / 3.0));
    assert!(close(c.median_error, 8.0));
    assert!(close(c.median_pitch_error, 1.0));
    // Above 2°: 5 → 1 of 3; below −2°: −6 → 1 of 3.
    assert!(close(c.too_high_pct, 1.0 / 3.0));
    assert!(close(c.too_low_pct, 1.0 / 3.0));
    assert!(close(c.median_reaction_ms, 500.0));
    assert!(close(c.median_damage_ms, 750.0));
    assert_eq!((c.duels_won, c.seen_first_won), (1, 1));
}

#[test]
fn utility_left_at_death() {
    let mut log = base();
    let t = live(1);
    let buy = |item: &str, price| BuyRec {
        tick: t - 50,
        round: 1,
        player: 2,
        item: item.into(),
        price,
    };
    log.buys = vec![buy("flash", 200), buy("flash", 200), buy("smoke", 300)];
    log.grenades = vec![GrenadeRec {
        id: 1,
        kind: "flash".into(),
        thrower: Some(2),
        round: 1,
        throw_tick: t + 10,
        detonate_tick: Some(t + 100),
        detonate_pos: None,
        effect_end_tick: None,
        radius: None,
        path: Vec::new(),
    }];
    log.kills = vec![kill(t + 200, 0, 2, KillContext::default())];
    let d = run(&log);
    // Bought 2 flashes and a smoke, threw one flash: 200 + 300 left.
    assert_eq!(d[2].utility.unused_at_death, 500);
    assert_eq!(d[2].utility.thrown.get("flash"), Some(&1));
}

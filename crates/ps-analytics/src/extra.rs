//! Rule-based metrics read directly from the match log (analysis v4): death
//! context from the victim's side, kill and death timing, conversions of
//! kills into rounds, saves, bomb handling, team spacing, utility usage.
//! No model and no threshold beyond the documented ones below; every value
//! is a registry component (`docs/statistics.md`, « Analyse v4 : contexte »).

use crate::aim::Engagement;
use crate::model::*;
use crate::registry::Comp;
use crate::stats::{in_live, live_rounds, round_facts, trades};
use std::collections::{BTreeMap, HashMap};

/// A kill from at least this much higher (u, vertical axis) has the height.
pub const HEIGHT_DELTA: f32 = 64.0;
/// Team spacing is sampled once per second.
pub const SPACING_EVERY_S: f64 = 1.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extra {
    pub comps: BTreeMap<String, Comp>,
    pub samples: BTreeMap<String, Vec<f32>>,
}

impl Extra {
    fn ratio(&mut self, id: &str, n: f64, d: f64) {
        self.comps.insert(id.into(), Comp::ratio(n, d));
    }
    fn samples(&mut self, id: &str, v: Vec<f32>) {
        self.samples.insert(id.into(), v);
    }
}

fn d_xz(a: &Pos, b: &Pos) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
fn d3(a: &Pos, b: &Pos) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Every player's extra components. `eng` are the aim engagements.
pub fn extras(log: &MatchLog, eng: &[Engagement]) -> Vec<Extra> {
    let n = log.players.len();
    let rate = log.tick_rate as f64;
    let secs = |t: u32| (t as f64 / rate) as f32;
    let rounds: Vec<&RoundLog> = live_rounds(log).collect();
    let by_number: HashMap<u16, &RoundLog> = rounds.iter().map(|r| (r.number, *r)).collect();
    let facts = round_facts(log);
    let live_of = |round: u16| by_number.get(&round).and_then(|r| r.live_tick);
    let squad = |p: Pid| log.players.get(p as usize).map(|i| i.squad);
    let kills: Vec<&KillRec> = log
        .kills
        .iter()
        .filter(|k| by_number.get(&k.round).is_some_and(|r| in_live(r, k.tick)))
        .collect();
    let enemy_kills: Vec<&KillRec> = kills
        .iter()
        .copied()
        .filter(|k| k.killer.is_some() && !k.team_kill)
        .collect();
    // First bullet of a kill: a shot of the killer at the tick of the kill.
    let mut shot_at: HashMap<(Pid, u32), f32> = HashMap::new();
    for s in &log.shots {
        let e = shot_at.entry((s.shooter, s.tick)).or_insert(f32::MAX);
        *e = e.min(s.recoil_index);
    }
    let planted: HashMap<u16, u32> = log
        .bomb
        .iter()
        .filter(|b| b.kind == "planted")
        .map(|b| (b.round, b.tick))
        .collect();

    // Pressure windows: a player alone on its side against at least one
    // enemy, from the kill that left it alone to its death or the round end
    // (one window per side and round, as `stats::clutches`).
    let mut pressure: Vec<(Pid, u16, u32, u32)> = Vec::new();
    for r in &rounds {
        let mut alive: [Vec<Pid>; 2] = [Vec::new(), Vec::new()];
        for rp in &r.roster {
            match rp.side {
                Side::Attack => alive[0].push(rp.pid),
                Side::Defense => alive[1].push(rp.pid),
                Side::Spectator => {}
            }
        }
        let mut rk: Vec<&&KillRec> = kills.iter().filter(|k| k.round == r.number).collect();
        rk.sort_by_key(|k| k.tick);
        let mut seen = [false; 2];
        for k in &rk {
            for a in &mut alive {
                a.retain(|p| *p != k.victim);
            }
            for i in 0..2 {
                if !seen[i] && alive[i].len() == 1 && !alive[1 - i].is_empty() {
                    seen[i] = true;
                    let p = alive[i][0];
                    let end = rk
                        .iter()
                        .find(|d| d.victim == p && d.tick >= k.tick)
                        .map(|d| d.tick)
                        .or(r.end_tick)
                        .unwrap_or(k.tick);
                    pressure.push((p, r.number, k.tick, end));
                }
            }
        }
    }

    let mut out = vec![Extra::default(); n];
    for pid in 0..n as Pid {
        let x = &mut out[pid as usize];
        let my_rounds: Vec<&RoundLog> = rounds
            .iter()
            .copied()
            .filter(|r| {
                r.roster
                    .iter()
                    .any(|p| p.pid == pid && p.side != Side::Spectator)
            })
            .collect();
        let nr = my_rounds.len() as f64;
        let my_kills: Vec<&&KillRec> = enemy_kills
            .iter()
            .filter(|k| k.killer == Some(pid))
            .collect();
        let my_deaths: Vec<&&KillRec> = enemy_kills.iter().filter(|k| k.victim == pid).collect();
        let nk = my_kills.len() as f64;
        let nd = my_deaths.len() as f64;
        let share = |f: &dyn Fn(&KillRec) -> bool, v: &[&&KillRec]| {
            v.iter().filter(|k| f(k)).count() as f64
        };

        // ── Deaths, from the victim's side ─────────────────────────────
        x.ratio(
            "death.while_blind_share",
            share(&|k| k.context.victim_blind, &my_deaths),
            nd,
        );
        x.ratio(
            "death.through_smoke_share",
            share(&|k| k.context.through_smoke, &my_deaths),
            nd,
        );
        x.ratio(
            "death.wallbanged_share",
            share(&|k| k.penetrated, &my_deaths),
            nd,
        );
        x.ratio(
            "death.headshot_share",
            share(&|k| k.headshot, &my_deaths),
            nd,
        );
        let with_pos = |v: &[&&KillRec]| v.iter().filter(|k| k.killer_pos.is_some()).count() as f64;
        x.ratio(
            "death.height_disadvantage_share",
            share(
                &|k| {
                    k.killer_pos
                        .is_some_and(|p| p[1] - k.victim_pos[1] > HEIGHT_DELTA)
                },
                &my_deaths,
            ),
            with_pos(&my_deaths),
        );
        x.samples(
            "death.time_in_round",
            my_deaths
                .iter()
                .filter_map(|k| Some(secs(k.tick.checked_sub(live_of(k.round)?)?)))
                .collect(),
        );
        x.samples(
            "death.distance",
            my_deaths
                .iter()
                .filter_map(|k| Some(d3(&k.killer_pos?, &k.victim_pos)))
                .collect(),
        );

        // ── Kills ──────────────────────────────────────────────────────
        x.samples(
            "kills.time_in_round",
            my_kills
                .iter()
                .filter_map(|k| Some(secs(k.tick.checked_sub(live_of(k.round)?)?)))
                .collect(),
        );
        let shot_kills: Vec<f32> = my_kills
            .iter()
            .filter_map(|k| shot_at.get(&(pid, k.tick)).copied())
            .collect();
        x.ratio(
            "kills.first_bullet_share",
            shot_kills.iter().filter(|r| **r < 0.5).count() as f64,
            shot_kills.len() as f64,
        );
        let hits: Vec<usize> = my_kills
            .iter()
            .map(|k| {
                log.damages
                    .iter()
                    .filter(|d| {
                        d.round == k.round
                            && d.attacker == Some(pid)
                            && d.victim == k.victim
                            && d.tick <= k.tick
                            && !d.team_damage
                    })
                    .count()
            })
            .filter(|h| *h > 0)
            .collect();
        x.ratio(
            "kills.one_hit_share",
            hits.iter().filter(|h| **h == 1).count() as f64,
            hits.len() as f64,
        );
        x.ratio(
            "kills.height_advantage_share",
            share(
                &|k| {
                    k.killer_pos
                        .is_some_and(|p| p[1] - k.victim_pos[1] > HEIGHT_DELTA)
                },
                &my_kills,
            ),
            with_pos(&my_kills),
        );
        x.ratio(
            "objective.post_plant_kill_share",
            share(
                &|k| planted.get(&k.round).is_some_and(|t| k.tick > *t),
                &my_kills,
            ),
            nk,
        );

        // ── Economy ────────────────────────────────────────────────────
        x.ratio(
            "economy.enemy_value_destroyed",
            my_kills.iter().map(|k| k.victim_value as f64).sum(),
            nr,
        );
        x.samples(
            "economy.value_at_death",
            my_deaths.iter().map(|k| k.victim_value as f32).collect(),
        );

        // ── Round conversions and saves ────────────────────────────────
        let (mut lost, mut saved) = (0.0, 0.0);
        let (mut with_kill, mut won_kill, mut with_multi, mut won_multi) = (0.0, 0.0, 0.0, 0.0);
        let (mut open_k, mut open_k_won, mut open_d, mut open_d_lost, mut open_d_traded) =
            (0.0, 0.0, 0.0, 0.0, 0.0);
        let mut opening_times = Vec::new();
        let mut alive_ticks = 0.0;
        let mut live_ticks = 0.0;
        let mut first_contact = Vec::new();
        let mut trader_dist = Vec::new();
        for r in &my_rounds {
            let Some(sq) = squad(pid) else { continue };
            let won = r.winner_squad.map(|w| w == sq);
            let f = facts.iter().find(|f| f.number == r.number);
            let rk: Vec<&KillRec> = f.map(|f| f.kills.iter().collect()).unwrap_or_default();
            let died = rk.iter().find(|k| k.victim == pid);
            let my_k = rk
                .iter()
                .filter(|k| k.killer == Some(pid) && !k.team_kill)
                .count();
            if won == Some(false) {
                lost += 1.0;
                if died.is_none() {
                    saved += 1.0;
                }
            }
            if my_k >= 1 {
                with_kill += 1.0;
                won_kill += (won == Some(true)) as u8 as f64;
            }
            if my_k >= 2 {
                with_multi += 1.0;
                won_multi += (won == Some(true)) as u8 as f64;
            }
            if let (Some(first), Some(live)) = (rk.iter().find(|k| !k.team_kill), r.live_tick) {
                if first.killer == Some(pid) {
                    open_k += 1.0;
                    open_k_won += (won == Some(true)) as u8 as f64;
                }
                if first.victim == pid && first.killer.is_some() {
                    open_d += 1.0;
                    open_d_lost += (won == Some(false)) as u8 as f64;
                    if let Some(f) = f {
                        let i = f.kills.iter().position(|k| std::ptr::eq(k, *first));
                        if trades(f, log.tick_rate)
                            .iter()
                            .any(|(_, avenged)| Some(*avenged) == i)
                        {
                            open_d_traded += 1.0;
                        }
                    }
                }
                if first.killer == Some(pid) || first.victim == pid {
                    opening_times.push(secs(first.tick.saturating_sub(live)));
                }
            }
            if let (Some(live), Some(end)) = (r.live_tick, r.end_tick) {
                live_ticks += (end - live) as f64;
                alive_ticks += (died.map(|k| k.tick).unwrap_or(end).clamp(live, end) - live) as f64;
                if let Some(t) = eng
                    .iter()
                    .filter(|e| e.observer == pid && e.round == r.number)
                    .map(|e| e.start)
                    .min()
                {
                    first_contact.push(secs(t.saturating_sub(live)));
                }
            }
            if let Some(f) = f {
                for (avenging, avenged) in trades(f, log.tick_rate) {
                    let (a, d) = (&f.kills[avenging], &f.kills[avenged]);
                    if a.killer == Some(pid)
                        && let Some(p) = a.killer_pos
                    {
                        trader_dist.push(d_xz(&p, &d.victim_pos));
                    }
                }
            }
        }
        x.ratio("economy.save_rate", saved, lost);
        x.ratio("impact.round_win_with_kill", won_kill, with_kill);
        x.ratio("impact.multikill_conversion", won_multi, with_multi);
        x.ratio("impact.opening_kill_conversion", open_k_won, open_k);
        x.ratio("impact.opening_death_loss_rate", open_d_lost, open_d);
        x.ratio("opening.traded_rate", open_d_traded, open_d);
        x.samples("opening.timing", opening_times);
        x.ratio("general.alive_share", alive_ticks, live_ticks);
        x.samples("general.first_contact_time", first_contact);
        x.samples("trading.trader_distance", trader_dist);

        // ── Team spacing, jumps, bomb carry (track samples) ────────────
        let every = (SPACING_EVERY_S * rate).round().max(1.0) as u32;
        let mut spacing = Vec::new();
        let mut jumps = 0.0;
        let mut carried: Vec<u16> = Vec::new();
        let mut last_ground: Option<bool> = None;
        let mut last_spacing = 0u32;
        for (tick, row) in &log.track.samples {
            let Some(r) = my_rounds.iter().find(|r| in_live(r, *tick)) else {
                last_ground = None;
                continue;
            };
            let Some(me) = row.get(pid as usize) else {
                continue;
            };
            let alive = me.flags & flags::PRESENT != 0 && me.flags & flags::ALIVE != 0;
            if !alive {
                last_ground = None;
                continue;
            }
            let ground = me.flags & flags::ON_GROUND != 0;
            if last_ground == Some(true) && !ground {
                jumps += 1.0;
            }
            last_ground = Some(ground);
            if me.flags & flags::HAS_BOMB != 0 && !carried.contains(&r.number) {
                carried.push(r.number);
            }
            if tick.saturating_sub(last_spacing) >= every {
                last_spacing = *tick;
                let side = r.roster.iter().find(|p| p.pid == pid).map(|p| p.side);
                let nearest = r
                    .roster
                    .iter()
                    .filter(|p| p.pid != pid && Some(p.side) == side)
                    .filter_map(|p| row.get(p.pid as usize))
                    .filter(|s| s.flags & flags::PRESENT != 0 && s.flags & flags::ALIVE != 0)
                    .map(|s| d_xz(&s.pos, &me.pos))
                    .fold(None, |m: Option<f32>, d| Some(m.map_or(d, |m| m.min(d))));
                if let Some(d) = nearest {
                    spacing.push(d);
                }
            }
        }
        x.ratio("movement.jumps_per_round", jumps, nr);
        x.samples("positioning.nearest_teammate_distance", spacing);
        let drops = log
            .bomb
            .iter()
            .filter(|b| b.kind == "dropped" && b.player == Some(pid))
            .filter(|b| carried.contains(&b.round))
            .count() as f64;
        x.ratio(
            "objective.bomb_drops_per_carry",
            drops,
            carried.len() as f64,
        );
        x.samples(
            "objective.plant_timing",
            log.bomb
                .iter()
                .filter(|b| b.kind == "planted" && b.player == Some(pid))
                .filter_map(|b| Some(secs(b.tick.checked_sub(live_of(b.round)?)?)))
                .collect(),
        );
        let mut defuse = Vec::new();
        for b in log
            .bomb
            .iter()
            .filter(|b| b.kind == "defused" && b.player == Some(pid))
        {
            if let Some(s) = log
                .bomb
                .iter()
                .filter(|s| {
                    s.kind == "defuse_started"
                        && s.player == Some(pid)
                        && s.round == b.round
                        && s.tick <= b.tick
                })
                .map(|s| s.tick)
                .max()
            {
                defuse.push(secs(b.tick - s));
            }
        }
        x.samples("objective.defuse_duration", defuse);

        // ── Utility ────────────────────────────────────────────────────
        let my_flashes: Vec<&GrenadeRec> = log
            .grenades
            .iter()
            .filter(|g| {
                g.kind == "flash" && g.thrower == Some(pid) && by_number.contains_key(&g.round)
            })
            .collect();
        let nf = my_flashes.len() as f64;
        let blinded = |g: &GrenadeRec, enemy: bool| {
            let t = g.detonate_tick.unwrap_or(g.throw_tick);
            log.flashes
                .iter()
                .filter(|f| {
                    f.thrower == Some(pid)
                        && f.round == g.round
                        && f.tick.abs_diff(t) <= 2
                        && if enemy {
                            f.enemy == Some(true)
                        } else {
                            f.victim == pid
                        }
                })
                .count()
        };
        x.ratio(
            "utility.enemies_per_flash",
            my_flashes.iter().map(|g| blinded(g, true) as f64).sum(),
            nf,
        );
        x.ratio(
            "utility.self_flash_rate",
            my_flashes.iter().filter(|g| blinded(g, false) > 0).count() as f64,
            nf,
        );
        x.ratio(
            "utility.wasted_flash_rate",
            my_flashes.iter().filter(|g| blinded(g, true) == 0).count() as f64,
            nf,
        );
        x.ratio(
            "utility.smoke_time_per_round",
            log.grenades
                .iter()
                .filter(|g| {
                    g.kind == "smoke" && g.thrower == Some(pid) && by_number.contains_key(&g.round)
                })
                .filter_map(
                    |g| Some(secs(g.effect_end_tick?.checked_sub(g.detonate_tick?)?) as f64),
                )
                .sum(),
            nr,
        );
        let mut first_throw: BTreeMap<u16, u32> = BTreeMap::new();
        for g in log.grenades.iter().filter(|g| g.thrower == Some(pid)) {
            if let Some(live) = live_of(g.round)
                && g.throw_tick >= live
            {
                let e = first_throw.entry(g.round).or_insert(u32::MAX);
                *e = (*e).min(g.throw_tick - live);
            }
        }
        x.samples(
            "utility.first_throw_time",
            first_throw.values().map(|t| secs(*t)).collect(),
        );

        // ── Pressure: the player's own play alone vs. the rest of the match ──
        let under = |round: u16, tick: u32| {
            pressure
                .iter()
                .any(|&(p, r, a, b)| p == pid && r == round && tick >= a && tick <= b)
        };
        let shots: Vec<&ShotRec> = log
            .shots
            .iter()
            .filter(|s| {
                s.shooter == pid && by_number.get(&s.round).is_some_and(|r| in_live(r, s.tick))
            })
            .collect();
        // Σ (x under pressure − own rate outside) over the pressure events:
        // a ratio of sums that aggregates across matches.
        let delta = |ev: &[(bool, bool)]| -> (f64, f64) {
            let (mut pn, mut pd, mut on, mut od) = (0.0, 0.0, 0.0, 0.0);
            for &(p, hit) in ev {
                let v = if hit { 1.0 } else { 0.0 };
                if p {
                    pn += v;
                    pd += 1.0;
                } else {
                    on += v;
                    od += 1.0;
                }
            }
            if od == 0.0 || pd == 0.0 {
                (0.0, 0.0)
            } else {
                (pn - pd * on / od, pd)
            }
        };
        let (n1, d1) = delta(
            &shots
                .iter()
                .map(|s| (under(s.round, s.tick), s.hit.is_some()))
                .collect::<Vec<_>>(),
        );
        x.ratio("clutch.pressure_aim_delta", n1, d1);
        let (n2, d2) = delta(
            &shots
                .iter()
                .map(|s| (under(s.round, s.tick), s.on_ground && s.accurate_speed))
                .collect::<Vec<_>>(),
        );
        x.ratio("clutch.pressure_movement_delta", n2, d2);
        // Decision: deaths in line of sight of at least two enemies.
        let multi = |k: &KillRec| {
            let mut seen: Vec<Pid> = log
                .exposures
                .iter()
                .filter(|e| {
                    e.enemy == pid && e.round == k.round && e.start <= k.tick && e.end >= k.tick
                })
                .map(|e| e.observer)
                .collect();
            seen.sort_unstable();
            seen.dedup();
            seen.len() >= 2
        };
        let (n3, d3_) = delta(
            &my_deaths
                .iter()
                .map(|k| (under(k.round, k.tick), multi(k)))
                .collect::<Vec<_>>(),
        );
        x.ratio("clutch.pressure_decision_delta", n3, d3_);

        // ── Counter-strafe timing: stop → shot on counter-strafed shots ──
        x.samples(
            "movement.counter_strafe_timing",
            shots
                .iter()
                .filter(|s| s.movement == ShotMove::CounterStrafe)
                .filter_map(|s| s.stop_ms)
                .collect(),
        );

        // ── Smoke overlap with a teammate's active smoke ──────────────
        let smokes: Vec<&GrenadeRec> = log
            .grenades
            .iter()
            .filter(|g| g.kind == "smoke" && by_number.contains_key(&g.round))
            .collect();
        let mine: Vec<&&GrenadeRec> = smokes.iter().filter(|g| g.thrower == Some(pid)).collect();
        x.ratio(
            "utility.overlap",
            mine.iter()
                .filter(|g| {
                    let (Some(t), Some(p)) = (g.detonate_tick, g.detonate_pos) else {
                        return false;
                    };
                    smokes.iter().any(|o| {
                        o.thrower != Some(pid)
                            && o.thrower.and_then(squad) == squad(pid)
                            && o.round == g.round
                            && o.detonate_tick.is_some_and(|a| a <= t)
                            && o.effect_end_tick.is_some_and(|b| b >= t)
                            && o.detonate_pos.is_some_and(|q| {
                                d3(&p, &q) < g.radius.unwrap_or(0.0).max(o.radius.unwrap_or(0.0))
                            })
                    })
                })
                .count() as f64,
            mine.iter().filter(|g| g.detonate_tick.is_some()).count() as f64,
        );

        // ── Teamplay: damage on enemies a teammate then killed ─────────
        let team_kills_of_enemies: Vec<&&KillRec> = enemy_kills
            .iter()
            .filter(|k| {
                k.killer != Some(pid)
                    && k.killer.and_then(squad) == squad(pid)
                    && my_rounds.iter().any(|r| r.number == k.round)
            })
            .collect();
        x.ratio(
            "teamplay.damage_contribution_rate",
            team_kills_of_enemies
                .iter()
                .filter(|k| {
                    log.damages.iter().any(|d| {
                        d.round == k.round
                            && d.attacker == Some(pid)
                            && d.victim == k.victim
                            && d.tick <= k.tick
                            && !d.team_damage
                    })
                })
                .count() as f64,
            team_kills_of_enemies.len() as f64,
        );
    }
    out
}

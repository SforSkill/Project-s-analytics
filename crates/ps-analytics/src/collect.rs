//! Turns the per-tick output of a re-simulated match (state, events, shot
//! reports) into a [`MatchLog`]. Runs offline, after the match: the game
//! server only records the inputs, so collecting costs nothing in the tick.

use crate::model::*;
use ps_rules::{Mode, Phase};
use ps_sim::GameEvent;
use ps_sim::player::{Controller, Player};
use ps_sim::sim::{BombState, ShotReport, Sim};
use ps_sim_core::{Buttons, PlayerId, Team, Vec3, ViewAngles};
use ps_weapons::{Catalog, GrenadeKind, HitGroup};
use std::collections::VecDeque;

const MAX_SLOTS: usize = ps_sim_core::MAX_PLAYERS;

/// Movement of one tick, kept for [`STOP_WINDOW_S`] to classify shots.
#[derive(Debug, Clone, Copy)]
struct MoveSample {
    tick: u32,
    speed: f32,
    /// Horizontal velocity.
    vel: Vec3,
    /// Horizontal direction asked by the movement keys (zero if none).
    wish: Vec3,
}

/// Line of sight of an observer on an enemy.
#[derive(Debug, Clone, Copy, Default)]
struct Sight {
    visible: bool,
    /// Last tick the enemy was visible.
    last: Option<u32>,
}

fn wish_dir(view: ViewAngles, b: Buttons) -> Vec3 {
    let axis = |pos: u32, neg: u32| b.has(pos) as i32 as f32 - b.has(neg) as i32 as f32;
    let f = axis(Buttons::FORWARD, Buttons::BACK);
    let r = axis(Buttons::RIGHT, Buttons::LEFT);
    (view.forward_flat() * f + view.right_flat() * r).normalize_or_zero()
}

fn horizontal(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// Aim of `o` on `e` at this tick (see [`AimFrame`]).
fn aim_frame(sim: &Sim, o: &Player, e: &Player, oe: Vec3, tick: u32, visible: bool) -> AimFrame {
    let hb = ps_hitreg::hitboxes(&sim.pose_of(e.id));
    let head = hb
        .capsules
        .iter()
        .find(|c| c.group == HitGroup::Head)
        .copied();
    let target = head
        .map(|c| (c.a + c.b) * 0.5)
        .unwrap_or_else(|| eye(e, sim));
    let dir = (target - oe).normalize_or_zero();
    let distance = oe.distance(target);
    let ang = ps_sim_core::math::forward_to_angles(dir);
    let fwd = o.view.forward();
    let error = crate::inference::angle_deg(fwd, dir).unwrap_or(180.0);
    let head_radius = head
        .map(|c| (c.radius / distance.max(1.0)).atan().to_degrees())
        .unwrap_or(0.0);
    let on_target =
        ps_hitreg::ray_vs_hitboxes(&hb, oe, fwd, distance * 2.0 + 100.0).map(|h| h.group as u8);
    AimFrame {
        tick,
        visible,
        view_yaw: o.view.yaw,
        view_pitch: o.view.pitch,
        target_yaw: ang.yaw,
        target_pitch: ang.pitch,
        error,
        head_radius,
        on_target,
        distance,
        observer_speed: horizontal(o.mv.velocity).length(),
        enemy_speed: horizontal(e.mv.velocity).length(),
        observer_alive: o.alive,
        enemy_alive: e.alive,
    }
}

fn eye(p: &Player, sim: &Sim) -> Vec3 {
    p.mv.origin + Vec3::Y * p.mv.eye_height(&sim.data.movement)
}

pub fn hit_group_name(g: HitGroup) -> &'static str {
    match g {
        HitGroup::Head => "head",
        HitGroup::Chest => "chest",
        HitGroup::Stomach => "stomach",
        HitGroup::Arms => "arms",
        HitGroup::Legs => "legs",
    }
}

pub fn grenade_name(k: GrenadeKind) -> &'static str {
    match k {
        GrenadeKind::Flash => "flash",
        GrenadeKind::Smoke => "smoke",
        GrenadeKind::Molotov => "molotov",
        GrenadeKind::He => "he",
    }
}

pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Training => "training",
        Mode::Deathmatch => "deathmatch",
        Mode::Duel => "duel",
        Mode::Competitive => "competitive",
    }
}

fn pos(v: glam::Vec3) -> Pos {
    v.to_array()
}

fn path_point(tick: u32, v: glam::Vec3) -> [i32; 4] {
    [
        tick as i32,
        v.x.round() as i32,
        v.y.round() as i32,
        v.z.round() as i32,
    ]
}

/// Value of what a player carries, at catalog prices.
pub fn equipment_value(p: &Player, cat: &Catalog) -> u32 {
    let mut v = 0;
    for (id, _) in p.inv.primary.iter().chain(p.inv.secondary.iter()) {
        v += cat.get(*id).price;
    }
    for g in &p.inv.grenades {
        v += cat.get(*g).price;
    }
    if p.armor > 0 {
        v += if p.helmet {
            cat.equipment.kevlar_helmet_price
        } else {
            cat.equipment.kevlar_price
        };
    }
    if p.defuse_kit {
        v += cat.equipment.defuse_kit_price;
    }
    v
}

/// (`force` from, `full` from): helmet and armor; rifle plus helmet and armor.
pub fn buy_limits(cat: &Catalog) -> (u32, u32) {
    let helmet = cat.equipment.kevlar_helmet_price;
    let rifle = cat
        .weapons
        .iter()
        .find(|w| w.id == "rifle")
        .map(|w| w.price)
        .unwrap_or(0);
    (helmet, rifle + helmet)
}

pub fn buy_kind(value: u32, (force, full): (u32, u32)) -> BuyKind {
    if value >= full {
        BuyKind::Full
    } else if value >= force {
        BuyKind::Force
    } else {
        BuyKind::Eco
    }
}

pub struct Collector {
    log: MatchLog,
    slot_pid: [Option<Pid>; MAX_SLOTS],
    started: bool,
    round: u16,
    every: u32,
    /// Grenade id → index in `log.grenades` (ids are reused after a while).
    live_grenades: Vec<(u16, usize)>,
    smokes: Vec<(u16, usize)>,
    fires: Vec<(u16, usize)>,
    /// Last flash detonated, to attribute `Flashed` events of the same tick.
    last_flash: Option<(u32, usize)>,
    /// Recent movement of every slot.
    moves: Vec<VecDeque<MoveSample>>,
    /// Line of sight, `[observer slot][enemy slot]`.
    sight: Vec<[Sight; MAX_SLOTS]>,
    /// Position of every slot at the previous live tick (distance travelled).
    last_pos: [Option<Vec3>; MAX_SLOTS],
    /// Equipment values separating `eco`, `force` and `full` buys.
    buy_limits: (u32, u32),
    /// Armor of every slot at the end of the previous tick (helmet price).
    prev_armor: [u8; MAX_SLOTS],
    /// Open exposure of each `[observer slot][enemy slot]` (index in
    /// `log.exposures`) and the last tick it was visible.
    open: Vec<[Option<(usize, u32)>; MAX_SLOTS]>,
}

impl Collector {
    /// `every`: track sampling interval in ticks (1 = every tick).
    pub fn new(sim: &Sim, every: u32) -> Self {
        let weapons = sim
            .data
            .catalog
            .weapons
            .iter()
            .map(|w| w.id.clone())
            .collect();
        Collector {
            log: MatchLog {
                weapons,
                tick_rate: sim.rate.0,
                track: Track {
                    every: every.max(1),
                    samples: Vec::new(),
                },
                ..Default::default()
            },
            slot_pid: [None; MAX_SLOTS],
            started: false,
            round: 0,
            every: every.max(1),
            live_grenades: Vec::new(),
            smokes: Vec::new(),
            fires: Vec::new(),
            last_flash: None,
            moves: (0..MAX_SLOTS).map(|_| VecDeque::new()).collect(),
            sight: vec![[Sight::default(); MAX_SLOTS]; MAX_SLOTS],
            last_pos: [None; MAX_SLOTS],
            buy_limits: buy_limits(&sim.data.catalog),
            prev_armor: [0; MAX_SLOTS],
            open: vec![[None; MAX_SLOTS]; MAX_SLOTS],
        }
    }

    fn pid(&self, id: PlayerId) -> Option<Pid> {
        self.slot_pid.get(id.0 as usize).copied().flatten()
    }

    fn side_of(sim: &Sim, id: PlayerId) -> Side {
        sim.player(id)
            .map(|p| p.team.into())
            .unwrap_or(Side::Spectator)
    }

    fn sync_players(&mut self, sim: &Sim) {
        for (slot, p) in sim.players.iter().enumerate() {
            match p {
                Some(p) if p.controller != Controller::Dummy => {
                    let known = self.slot_pid[slot]
                        .map(|pid| self.log.players[pid as usize].name == p.name)
                        .unwrap_or(false);
                    if !known {
                        let pid = self.log.players.len() as Pid;
                        self.log.players.push(PlayerInfo {
                            pid,
                            slot: slot as u8,
                            name: p.name.clone(),
                            bot: p.controller == Controller::Bot,
                            squad: p.squad,
                        });
                        self.log.sim_stats.push(None);
                        self.slot_pid[slot] = Some(pid);
                    }
                    let pid = self.slot_pid[slot].unwrap() as usize;
                    self.log.players[pid].squad = p.squad;
                    let s = &p.stats;
                    self.log.sim_stats[pid] = Some(SimCounters {
                        kills: s.kills,
                        deaths: s.deaths,
                        assists: s.assists,
                        headshots: s.headshots,
                        damage: s.damage,
                        shots: s.shots,
                        hits: s.hits,
                        mvps: s.mvps,
                    });
                }
                _ => self.slot_pid[slot] = None,
            }
        }
    }

    /// Feeds one simulation step. `events` and `shots` are what `Sim::drain`
    /// returned after that step.
    pub fn on_tick(&mut self, sim: &Sim, events: &[GameEvent], shots: &[ShotReport]) {
        self.sync_players(sim);
        if !self.started {
            // Warmup does not count: the simulation resets the statistics when
            // it ends (`MatchEvent::WarmupEnded`).
            if sim.rules.phase == Phase::Warmup {
                return;
            }
            self.started = true;
        }
        let tick = sim.tick;
        for e in events {
            self.event(sim, tick, e);
        }
        self.track_tick(sim, tick);
        for s in shots {
            self.shot(sim, s);
        }
        if tick.is_multiple_of(self.every) {
            self.sample(sim, tick);
        }
    }

    fn event(&mut self, sim: &Sim, tick: u32, e: &GameEvent) {
        let round = self.round;
        match e {
            GameEvent::RoundPhase { phase, round: n } => match phase {
                Phase::Freeze => {
                    self.round = *n;
                    let squad0_side = sim.rules.side_of(ps_rules::Squad(0)).into();
                    self.log.rounds.push(RoundLog {
                        number: *n,
                        freeze_tick: tick,
                        live_tick: None,
                        end_tick: None,
                        winner: None,
                        winner_squad: None,
                        reason: None,
                        mvp: None,
                        squad0_side,
                        score_after: sim.rules.scores,
                        roster: Vec::new(),
                    });
                }
                Phase::Live => {
                    if self.log.rounds.last().map(|r| r.number) != Some(*n) {
                        // No freeze time in this profile: open the round here.
                        self.round = *n;
                        self.log.rounds.push(RoundLog {
                            number: *n,
                            freeze_tick: tick,
                            live_tick: None,
                            end_tick: None,
                            winner: None,
                            winner_squad: None,
                            reason: None,
                            mvp: None,
                            squad0_side: sim.rules.side_of(ps_rules::Squad(0)).into(),
                            score_after: sim.rules.scores,
                            roster: Vec::new(),
                        });
                    }
                    let cat = &sim.data.catalog;
                    let mut roster = Vec::new();
                    for p in sim.iter_players() {
                        let Some(pid) = self.pid(p.id) else { continue };
                        if !matches!(p.team, Team::Attack | Team::Defense) || !p.alive {
                            continue;
                        }
                        // Money before the purchases of the round: no reward is
                        // paid between the opening of the round and its live phase.
                        let spent: u32 = self
                            .log
                            .buys
                            .iter()
                            .filter(|b| b.player == pid && b.round == *n)
                            .map(|b| b.price)
                            .sum();
                        let value = equipment_value(p, cat);
                        roster.push(RoundPlayer {
                            pid,
                            side: p.team.into(),
                            money_start: p.money + spent,
                            spent,
                            equipment_value: value,
                            buy: buy_kind(value, self.buy_limits),
                        });
                    }
                    let r = self.log.rounds.last_mut().unwrap();
                    r.live_tick = Some(tick);
                    r.roster = roster;
                }
                _ => {}
            },
            GameEvent::RoundEnded {
                winner,
                reason,
                mvp,
            } => {
                let mvp = mvp.and_then(|m| self.pid(m));
                let winner_squad = sim.rules.squad_of(*winner).map(|s| s.0);
                if let Some(r) = self.log.rounds.last_mut() {
                    r.end_tick = Some(tick);
                    r.winner = Some((*winner).into());
                    r.winner_squad = winner_squad;
                    r.reason = Some(format!("{reason:?}"));
                    r.mvp = mvp;
                    r.score_after = sim.rules.scores;
                }
            }
            GameEvent::Kill {
                killer,
                victim,
                weapon,
                headshot,
                penetrated,
                assister,
            } => {
                let Some(v) = self.pid(*victim) else { return };
                let vp = sim.player(*victim);
                let victim_pos = vp.map(|p| pos(p.mv.origin)).unwrap_or_default();
                let victim_side = Self::side_of(sim, *victim);
                let k = killer.filter(|k| k != victim);
                let kp = k.and_then(|k| sim.player(k));
                let killer_side = k.map(|k| Self::side_of(sim, k));
                let killer_pos = kp.map(|p| pos(p.mv.origin));
                let team_kill = killer_side == Some(victim_side)
                    && sim.mode() != Mode::Deathmatch
                    && victim_side != Side::Spectator;
                let distance = kp.zip(vp).map(|(a, b)| a.mv.origin.distance(b.mv.origin));
                let context = self.kill_context(sim, tick, kp, vp, killer_side);
                let victim_value = vp
                    .map(|p| equipment_value(p, &sim.data.catalog))
                    .unwrap_or(0);
                self.log.kills.push(KillRec {
                    tick,
                    round,
                    killer: k.and_then(|k| self.pid(k)),
                    victim: v,
                    assister: assister.and_then(|a| self.pid(a)),
                    weapon: weapon.map(|w| sim.data.catalog.get(w).id.clone()),
                    headshot: *headshot,
                    penetrated: *penetrated,
                    team_kill,
                    killer_side,
                    victim_side,
                    killer_pos,
                    victim_pos,
                    distance,
                    victim_value,
                    context,
                });
            }
            GameEvent::Damage {
                attacker,
                victim,
                amount,
                group,
                ..
            } => {
                let Some(v) = self.pid(*victim) else { return };
                let team_damage = attacker
                    .map(|a| {
                        a != *victim
                            && Self::side_of(sim, a) == Self::side_of(sim, *victim)
                            && sim.mode() != Mode::Deathmatch
                    })
                    .unwrap_or(false);
                self.log.damages.push(DamageRec {
                    tick,
                    round,
                    attacker: attacker.and_then(|a| self.pid(a)),
                    victim: v,
                    amount: *amount,
                    group: group.map(|g| hit_group_name(g).to_string()),
                    team_damage,
                });
            }
            GameEvent::GrenadeThrown { id, kind, thrower } => {
                let idx = self.log.grenades.len();
                self.log.grenades.push(GrenadeRec {
                    id: *id,
                    kind: grenade_name(*kind).into(),
                    thrower: self.pid(*thrower),
                    round,
                    throw_tick: tick,
                    detonate_tick: None,
                    detonate_pos: None,
                    effect_end_tick: None,
                    radius: None,
                    path: Vec::new(),
                });
                self.live_grenades.retain(|(g, _)| g != id);
                self.live_grenades.push((*id, idx));
            }
            GameEvent::GrenadeDetonated { id, kind, pos: p } => {
                if let Some(i) = self.live_grenades.iter().position(|(g, _)| g == id) {
                    let (_, idx) = self.live_grenades.swap_remove(i);
                    let g = &mut self.log.grenades[idx];
                    g.detonate_tick = Some(tick);
                    g.detonate_pos = Some(pos(*p));
                    g.path.push(path_point(tick, *p));
                    match kind {
                        GrenadeKind::Flash => self.last_flash = Some((tick, idx)),
                        GrenadeKind::Smoke => self.smokes.push((*id, idx)),
                        GrenadeKind::Molotov => self.fires.push((*id, idx)),
                        GrenadeKind::He => {}
                    }
                }
            }
            GameEvent::SmokeSpawned { id } => {
                if let Some(s) = sim.smokes.iter().find(|s| s.id == *id)
                    && let Some(&(_, idx)) = self.smokes.last()
                {
                    let end = (s.end * sim.rate.0 as f64).round() as u32;
                    let g = &mut self.log.grenades[idx];
                    g.effect_end_tick = Some(end);
                    g.radius = Some(s.dims.x.max(s.dims.z) as f32 * s.voxel / 2.0);
                }
            }
            GameEvent::FireStarted { id } => {
                if let Some(f) = sim.fires.iter().find(|f| f.id == *id)
                    && let Some(&(_, idx)) = self.fires.last()
                {
                    let end = (f.end * sim.rate.0 as f64).round() as u32;
                    self.log.grenades[idx].effect_end_tick = Some(end);
                }
            }
            GameEvent::Flashed {
                player, duration, ..
            } => {
                let Some(v) = self.pid(*player) else { return };
                let thrower = self
                    .last_flash
                    .filter(|(t, _)| *t == tick)
                    .and_then(|(_, idx)| self.log.grenades[idx].thrower);
                let enemy = thrower.map(|t| {
                    let ts = self.log.players[t as usize].slot;
                    Self::side_of(sim, PlayerId(ts)) != Self::side_of(sim, *player)
                });
                self.log.flashes.push(FlashRec {
                    tick,
                    round,
                    victim: v,
                    thrower,
                    duration: *duration,
                    enemy,
                });
            }
            GameEvent::BombPlanted {
                planter,
                pos: p,
                site,
            } => self.bomb(tick, "planted", Some(*planter), Some(*p), Some(*site)),
            GameEvent::BombDefused { defuser } => {
                self.bomb(tick, "defused", Some(*defuser), None, None)
            }
            GameEvent::BombExploded { pos: p } => self.bomb(tick, "exploded", None, Some(*p), None),
            GameEvent::BombDropped { pos: p } => self.bomb(tick, "dropped", None, Some(*p), None),
            GameEvent::BombPickedUp { player } => {
                self.bomb(tick, "picked_up", Some(*player), None, None)
            }
            GameEvent::PlantStarted { player } => {
                self.bomb(tick, "plant_started", Some(*player), None, None)
            }
            GameEvent::DefuseStarted { player, .. } => {
                self.bomb(tick, "defuse_started", Some(*player), None, None)
            }
            GameEvent::Bought { player, item } => {
                if let Some(p) = self.pid(*player) {
                    let eq = &sim.data.catalog.equipment;
                    let price = match item.as_str() {
                        "kevlar" => eq.kevlar_price,
                        "kevlar_helmet" => {
                            let had_armor = self.prev_armor[player.0 as usize] >= 100
                                || self.log.buys.iter().any(|b| {
                                    b.player == p
                                        && b.round == sim.rules.round.max(round)
                                        && b.item == "kevlar"
                                });
                            if had_armor {
                                eq.helmet_upgrade_price
                            } else {
                                eq.kevlar_helmet_price
                            }
                        }
                        "defuse_kit" => eq.defuse_kit_price,
                        name => sim
                            .data
                            .catalog
                            .by_name(name)
                            .map(|w| sim.data.catalog.get(w).price)
                            .unwrap_or(0),
                    };
                    // The rules' round, not the collector's: bots buy on the tick
                    // the round opens, before its `RoundPhase` event is read.
                    let round = sim.rules.round.max(round);
                    self.log.buys.push(BuyRec {
                        tick,
                        round,
                        player: p,
                        item: item.clone(),
                        price,
                    });
                }
            }
            _ => {}
        }
    }

    fn bomb(
        &mut self,
        tick: u32,
        kind: &str,
        player: Option<PlayerId>,
        p: Option<glam::Vec3>,
        site: Option<u8>,
    ) {
        self.log.bomb.push(BombRec {
            tick,
            round: self.round,
            kind: kind.into(),
            player: player.and_then(|x| self.pid(x)),
            pos: p.map(pos),
            site,
        });
    }

    fn shot(&mut self, sim: &Sim, s: &ShotReport) {
        let Some(shooter) = self.pid(s.shooter) else {
            return;
        };
        let def = sim.data.catalog.get(s.weapon);
        let limit = def.accurate_fraction * def.max_speed + 1e-3;
        let accurate_speed = s.speed <= limit;
        let (movement, stop_ms) = self.shot_movement(sim, s, limit);
        let shooter_side = Self::side_of(sim, s.shooter);
        let dm = sim.mode() == Mode::Deathmatch;
        let hit = s.hit.as_ref().and_then(|h| {
            Some(ShotHitRec {
                teammate: !dm && Self::side_of(sim, h.victim) == shooter_side,
                victim: self.pid(h.victim)?,
                group: hit_group_name(h.group).into(),
                distance: h.distance,
                damage: h.health_damage,
                killed: h.killed,
            })
        });
        self.log.shots.push(ShotRec {
            tick: s.tick,
            round: self.round,
            shooter,
            weapon: def.id.clone(),
            origin: pos(s.origin),
            end: pos(s.end),
            speed: s.speed,
            accurate_speed,
            on_ground: s.on_ground,
            recoil_index: s.recoil_index,
            spread_deg: s.spread_deg,
            movement,
            stop_ms,
            hit,
        });
        self.log.shot_aim.push(ShotAim {
            view_pitch: s.view.pitch,
            view_yaw: s.view.yaw,
            recoil_pitch: s.recoil.0,
            recoil_yaw: s.recoil.1,
            spread_pitch: s.spread.0,
            spread_yaw: s.spread.1,
        });
    }

    fn shot_movement(&self, sim: &Sim, s: &ShotReport, limit: f32) -> (ShotMove, Option<f32>) {
        if !s.on_ground {
            return (ShotMove::Air, None);
        }
        if s.speed > limit {
            return (ShotMove::Moving, None);
        }
        let window = (STOP_WINDOW_S * sim.rate.0 as f64).round() as u32;
        let hist = &self.moves[s.shooter.0 as usize];
        let recent = hist
            .iter()
            .filter(|m| m.tick < s.tick && s.tick - m.tick <= window);
        let Some(last_fast) = recent
            .clone()
            .filter(|m| m.speed > limit)
            .map(|m| m.tick)
            .max()
        else {
            return (ShotMove::Static, None);
        };
        let ms = (s.tick - last_fast) as f32 * 1000.0 / sim.rate.0 as f32;
        // A key held against the velocity while slowing down: a counter-strafe.
        let opposed = recent
            .filter(|m| m.tick + 1 >= last_fast)
            .any(|m| m.speed > STILL_SPEED && m.wish.dot(m.vel) < 0.0);
        let kind = if opposed {
            ShotMove::CounterStrafe
        } else {
            ShotMove::Stopped
        };
        (kind, Some(ms))
    }

    fn kill_context(
        &self,
        sim: &Sim,
        tick: u32,
        killer: Option<&Player>,
        victim: Option<&Player>,
        killer_side: Option<Side>,
    ) -> KillContext {
        let now = sim.now();
        let mut c = KillContext::default();
        if let Some(v) = victim {
            c.victim_blind = v.flash_alpha(now) > BLIND_ALPHA;
        }
        if let Some(k) = killer {
            c.killer_blind = k.flash_alpha(now) > BLIND_ALPHA;
            c.killer_airborne = !k.mv.on_ground;
            c.killer_crouched = k.mv.ducked;
            c.killer_speed = horizontal(k.mv.velocity).length();
            if let Some(v) = victim {
                let target = v.mv.origin + Vec3::Y * (v.mv.eye_height(&sim.data.movement) * 0.6);
                c.through_smoke = ps_sim::smoke::smoke_blocks(
                    &sim.smokes,
                    eye(k, sim),
                    target,
                    now,
                    &sim.cfg.smoke,
                );
            }
        }
        if c.victim_blind
            && let (Some(v), Some(k)) = (victim.and_then(|v| self.pid(v.id)), killer)
        {
            let killer_pid = self.pid(k.id);
            c.flash_assist = self
                .log
                .flashes
                .iter()
                .rev()
                .filter(|f| f.victim == v)
                .find(|f| f.tick as f64 + f.duration as f64 * sim.rate.0 as f64 >= tick as f64)
                .and_then(|f| f.thrower)
                .filter(|t| Some(*t) != killer_pid)
                .filter(|t| {
                    let ts = self.log.players[*t as usize].slot;
                    sim.mode() != Mode::Deathmatch
                        && Some(Self::side_of(sim, PlayerId(ts))) == killer_side
                });
        }
        c
    }

    /// Per-tick measures: movement history (every tick), and during live
    /// rounds the time by state and the enemies coming into sight.
    fn track_tick(&mut self, sim: &Sim, tick: u32) {
        let window = (STOP_WINDOW_S * sim.rate.0 as f64).round() as u32 + 2;
        for p in sim.iter_players() {
            let slot = p.id.0 as usize;
            let vel = horizontal(p.mv.velocity);
            let h = &mut self.moves[slot];
            h.push_back(MoveSample {
                tick,
                speed: vel.length(),
                vel,
                wish: wish_dir(p.view, p.last_cmd.buttons_end()),
            });
            self.prev_armor[slot] = p.armor;
            while h.front().is_some_and(|m| tick - m.tick > window) {
                h.pop_front();
            }
        }
        if sim.rules.phase != Phase::Live {
            self.last_pos = [None; MAX_SLOTS];
            return;
        }
        let dt = 1.0 / sim.rate.0 as f64;
        let now = sim.now();
        let playing = |p: &&Player| p.alive && matches!(p.team, Team::Attack | Team::Defense);
        while self.log.time.len() < self.log.players.len() {
            self.log.time.push(PlayerTime::default());
        }
        for p in sim.iter_players().filter(playing) {
            let Some(pid) = self.pid(p.id) else { continue };
            let t = &mut self.log.time[pid as usize];
            let speed = horizontal(p.mv.velocity).length();
            t.alive += dt;
            if !p.mv.on_ground {
                t.air += dt;
            } else if p.mv.ducked {
                t.crouch += dt;
            } else if speed < STILL_SPEED {
                t.still += dt;
            } else if p.last_cmd.buttons_end().has(Buttons::WALK) {
                t.walk += dt;
            } else {
                t.run += dt;
            }
            let a = p.flash_alpha(now);
            if a > BLIND_ALPHA {
                t.blind += dt;
            }
            if a > WHITE_ALPHA {
                t.white += dt;
            }
            let slot = p.id.0 as usize;
            if let Some(prev) = self.last_pos[slot] {
                t.distance += horizontal(p.mv.origin - prev).length() as f64;
            }
            self.last_pos[slot] = Some(p.mv.origin);
        }
        // Sightings: every alive observer against every alive enemy.
        let gap = (SIGHTING_GAP_S * sim.rate.0 as f64).round() as u32;
        let dm = sim.mode() == Mode::Deathmatch;
        let alive: Vec<&Player> = sim.iter_players().filter(playing).collect();
        let mut fresh = Vec::new();
        let mut frames: Vec<(PlayerId, PlayerId, bool, Vec3)> = Vec::new();
        for o in &alive {
            let oe = eye(o, sim);
            for e in &alive {
                if o.id == e.id || (!dm && o.team == e.team) {
                    continue;
                }
                let ee = eye(e, sim);
                let s = &mut self.sight[o.id.0 as usize][e.id.0 as usize];
                let vis = sim.visible(oe, ee);
                if vis && !s.visible && s.last.is_none_or(|l| tick - l > gap) {
                    fresh.push((o.id, e.id, oe, ee, o.view));
                }
                s.visible = vis;
                if vis {
                    s.last = Some(tick);
                }
                frames.push((o.id, e.id, vis, oe));
            }
        }
        self.exposure_frames(sim, tick, gap, &frames);
        for (o, e, oe, ee, view) in fresh {
            let (Some(op), Some(ep)) = (self.pid(o), self.pid(e)) else {
                continue;
            };
            let dir = (ee - oe).normalize_or_zero();
            let target = ps_sim_core::math::forward_to_angles(dir);
            // atan2 form: exact near 0°, where acos(u·v) loses precision.
            let error = crate::inference::angle_deg(view.forward(), dir).unwrap_or(180.0);
            // The enemy already had the observer in sight, in this exposure.
            let back = self.sight[e.0 as usize][o.0 as usize];
            self.log.sightings.push(Sighting {
                tick,
                round: self.round,
                observer: op,
                enemy: ep,
                error,
                yaw_error: ps_sim_core::math::wrap_degrees(target.yaw - view.yaw),
                pitch_error: view.pitch - target.pitch,
                distance: oe.distance(ee),
                in_front: error < 90.0,
                mutual: back.visible,
                shot_after: None,
                damage_after: None,
                outcome: SightOutcome::None,
            });
        }
        for p in sim.iter_players().filter(|p| !p.alive) {
            // A dead player's sight is reset: a respawn starts a new exposure.
            self.sight[p.id.0 as usize] = [Sight::default(); MAX_SLOTS];
        }
    }

    /// Exposures: one frame per tick for every visible observer/enemy pair,
    /// gaps under `gap` ticks bridged (frames marked not visible); closed
    /// when the gap is longer or a player dies.
    fn exposure_frames(
        &mut self,
        sim: &Sim,
        tick: u32,
        gap: u32,
        pairs: &[(PlayerId, PlayerId, bool, Vec3)],
    ) {
        let mut touched = [[false; MAX_SLOTS]; MAX_SLOTS];
        for &(o, e, vis, oe) in pairs {
            let (os, es) = (o.0 as usize, e.0 as usize);
            touched[os][es] = true;
            let open = self.open[os][es];
            let continuing = open.is_some_and(|(_, last)| tick - last <= gap);
            if !vis && !continuing {
                continue;
            }
            let (Some(op), Some(ep)) = (self.pid(o), self.pid(e)) else {
                continue;
            };
            let idx = match open {
                Some((i, _)) if continuing => i,
                _ => {
                    self.log.exposures.push(Exposure {
                        observer: op,
                        enemy: ep,
                        round: self.round,
                        start: tick,
                        end: tick,
                        frames: Vec::new(),
                        capped: false,
                    });
                    self.log.exposures.len() - 1
                }
            };
            let last = if vis {
                tick
            } else {
                open.map(|(_, l)| l).unwrap_or(tick)
            };
            self.open[os][es] = Some((idx, last));
            let (Some(op_), Some(ep_)) = (sim.player(o), sim.player(e)) else {
                continue;
            };
            let frame = aim_frame(sim, op_, ep_, oe, tick, vis);
            let x = &mut self.log.exposures[idx];
            if vis {
                x.end = tick;
            }
            if x.frames.len() < EXPOSURE_FRAMES {
                x.frames.push(frame);
            } else {
                x.capped = true;
            }
        }
        // Pairs not evaluated this tick (a player died or left): closed.
        for os in 0..MAX_SLOTS {
            for es in 0..MAX_SLOTS {
                if !touched[os][es] {
                    self.open[os][es] = None;
                } else if let Some((_, last)) = self.open[os][es]
                    && tick - last > gap
                {
                    self.open[os][es] = None;
                }
            }
        }
        // Frames after the last visible tick of a closed exposure are kept
        // only up to its end.
    }

    fn sample(&mut self, sim: &Sim, tick: u32) {
        let now = sim.now();
        let carrier = match sim.bomb {
            BombState::Carried(p) => Some(p),
            _ => None,
        };
        let mut row = vec![PlayerSample::default(); self.log.players.len()];
        for p in sim.iter_players() {
            let Some(pid) = self.pid(p.id) else { continue };
            let mut f = flags::PRESENT;
            if p.alive {
                f |= flags::ALIVE;
            }
            if p.mv.ducked {
                f |= flags::DUCKED;
            }
            if p.mv.on_ground {
                f |= flags::ON_GROUND;
            }
            if p.flash_alpha(now) > 0.5 {
                f |= flags::FLASHED;
            }
            if carrier == Some(p.id) {
                f |= flags::HAS_BOMB;
            }
            if p.planting_since.is_some() {
                f |= flags::PLANTING;
            }
            if p.defusing_since.is_some() {
                f |= flags::DEFUSING;
            }
            row[pid as usize] = PlayerSample {
                pos: pos(p.mv.origin),
                yaw: p.view.yaw,
                pitch: p.view.pitch,
                health: p.health.clamp(0, 255) as u8,
                armor: p.armor,
                weapon: p.active_weapon().map(|w| w.0).unwrap_or(u8::MAX),
                flags: f,
            };
        }
        self.log.track.samples.push((tick, row));
        for g in &sim.grenades {
            if let Some(&(_, idx)) = self.live_grenades.iter().find(|(id, _)| *id == g.id) {
                self.log.grenades[idx].path.push(path_point(tick, g.pos));
            }
        }
    }

    pub fn finish(mut self, sim: &Sim) -> MatchLog {
        self.sync_players(sim);
        // Older samples have fewer columns (players who joined later).
        let n = self.log.players.len();
        for (_, row) in &mut self.log.track.samples {
            row.resize(n, PlayerSample::default());
        }
        self.log.time.resize(n, PlayerTime::default());
        // Money spent in a round: the purchases recorded in it. Bots buy on the
        // tick the round opens, before its starting money can be read.
        for r in &mut self.log.rounds {
            for rp in &mut r.roster {
                rp.spent = self
                    .log
                    .buys
                    .iter()
                    .filter(|b| b.round == r.number && b.player == rp.pid)
                    .map(|b| b.price)
                    .sum();
            }
        }
        resolve_sightings(&mut self.log);
        // Bridged frames after the last visible tick belong to no exposure.
        for x in &mut self.log.exposures {
            let end = x.end;
            x.frames.retain(|f| f.tick <= end);
        }
        self.log
    }
}

/// Fills what follows each sighting: first shot, first damage, outcome.
pub fn resolve_sightings(log: &mut MatchLog) {
    let rate = log.tick_rate as f64;
    let react = (REACTION_WINDOW_S * rate).round() as u32;
    let duel = (DUEL_WINDOW_S * rate).round() as u32;
    let MatchLog {
        sightings,
        shots,
        damages,
        kills,
        ..
    } = log;
    for s in sightings.iter_mut() {
        let from = shots.partition_point(|x| x.tick < s.tick);
        s.shot_after = shots[from..]
            .iter()
            .take_while(|x| x.tick - s.tick <= react)
            .find(|x| x.shooter == s.observer)
            .map(|x| x.tick - s.tick);
        let from = damages.partition_point(|x| x.tick < s.tick);
        s.damage_after = damages[from..]
            .iter()
            .take_while(|x| x.tick - s.tick <= react)
            .find(|x| x.attacker == Some(s.observer) && x.victim == s.enemy)
            .map(|x| x.tick - s.tick);
        let from = kills.partition_point(|x| x.tick < s.tick);
        s.outcome = kills[from..]
            .iter()
            .take_while(|x| x.tick - s.tick <= duel)
            .find_map(|k| {
                if k.victim == s.enemy && k.killer == Some(s.observer) {
                    Some(SightOutcome::Kill)
                } else if k.victim == s.observer && k.killer == Some(s.enemy) {
                    Some(SightOutcome::Death)
                } else if k.victim == s.observer || k.victim == s.enemy {
                    Some(SightOutcome::None)
                } else {
                    None
                }
            })
            .unwrap_or(SightOutcome::None);
    }
}

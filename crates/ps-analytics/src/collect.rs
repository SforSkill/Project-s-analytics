//! Turns the per-tick output of a re-simulated match (state, events, shot
//! reports) into a [`MatchLog`]. Runs offline, after the match: the game
//! server only records the inputs, so collecting costs nothing in the tick.

use crate::model::*;
use ps_rules::{Mode, Phase};
use ps_sim::GameEvent;
use ps_sim::player::{Controller, Player};
use ps_sim::sim::{BombState, ShotReport, Sim};
use ps_sim_core::{PlayerId, Team};
use ps_weapons::{Catalog, GrenadeKind, HitGroup};

const MAX_SLOTS: usize = ps_sim_core::MAX_PLAYERS;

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
    pending_money: Vec<(Pid, u32)>,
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
            pending_money: Vec::new(),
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
                    self.pending_money = sim
                        .iter_players()
                        .filter_map(|p| Some((self.pid(p.id)?, p.money)))
                        .collect();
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
                        let start = self
                            .pending_money
                            .iter()
                            .find(|(q, _)| *q == pid)
                            .map(|(_, m)| *m)
                            .unwrap_or(p.money);
                        roster.push(RoundPlayer {
                            pid,
                            side: p.team.into(),
                            money_start: start,
                            spent: start.saturating_sub(p.money),
                            equipment_value: equipment_value(p, cat),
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
                    self.log.buys.push(BuyRec {
                        tick,
                        round,
                        player: p,
                        item: item.clone(),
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
        let accurate_speed = s.speed <= def.accurate_fraction * def.max_speed + 1e-3;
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
            hit,
        });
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
        self.log
    }
}

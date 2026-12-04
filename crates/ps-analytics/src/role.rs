//! Role Intelligence: which role a player actually plays in their team,
//! inferred from what they did, not declared.
//!
//! Version `0.1`. A role is a share of the team's events of one kind (opening
//! duels for the entry, enemies flashed for the support, trade kills for the
//! trader, clutch situations for the closer), compared with an even share
//! `1 / team size`. The comparison stays inside the team, so it needs no
//! population; the thresholds below are reasoned, **not calibrated** on human
//! matches (`docs/statistics.md`, « Rôles »). Counts are additive: sum them
//! over several matches of the same squad before inferring.

use crate::stats::PlayerStats;
use serde::{Deserialize, Serialize};

pub const VERSION: &str = "0.1";

/// No role under this many rounds played.
pub const MIN_ROUNDS: u32 = 10;
/// The player must have at least this many events of the role.
pub const MIN_PLAYER_EVENTS: u32 = 3;
/// The team must have at least this many events of the kind.
pub const MIN_TEAM_EVENTS: u32 = 8;
/// Share of the team's events, as a multiple of an even share, to hold a role.
pub const LIFT: f64 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Entry,
    Support,
    Trader,
    Closer,
}

pub const ROLES: [Role; 4] = [Role::Entry, Role::Support, Role::Trader, Role::Closer];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleCounts {
    pub rounds: u32,
    pub opening_duels: u32,
    pub enemies_flashed: u32,
    pub trade_kills: u32,
    pub clutch_attempts: u32,
}

impl RoleCounts {
    pub fn from_stats(s: &PlayerStats) -> RoleCounts {
        RoleCounts {
            rounds: s.rounds,
            opening_duels: s.opening_kills + s.opening_deaths,
            enemies_flashed: s.enemies_flashed,
            trade_kills: s.trade_kills,
            clutch_attempts: s.clutches.iter().map(|c| c.attempts).sum(),
        }
    }

    pub fn add(&mut self, o: &RoleCounts) {
        self.rounds += o.rounds;
        self.opening_duels += o.opening_duels;
        self.enemies_flashed += o.enemies_flashed;
        self.trade_kills += o.trade_kills;
        self.clutch_attempts += o.clutch_attempts;
    }

    pub fn events(&self, r: Role) -> u32 {
        match r {
            Role::Entry => self.opening_duels,
            Role::Support => self.enemies_flashed,
            Role::Trader => self.trade_kills,
            Role::Closer => self.clutch_attempts,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RoleScore {
    pub role: Role,
    pub events: u32,
    /// Share of the team's events; `None` when the team has none.
    pub share: Option<f64>,
    /// `share × team size` (1 = even share); `None` with `share`.
    pub lift: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Roles {
    pub version: String,
    pub scores: Vec<RoleScore>,
    /// Roles held (all thresholds met), strongest lift first.
    pub roles: Vec<Role>,
    pub primary: Option<Role>,
}

/// Roles of every member of one team (same order as `team`).
pub fn infer(team: &[RoleCounts]) -> Vec<Roles> {
    let size = team.len() as f64;
    let totals: Vec<u32> = ROLES
        .iter()
        .map(|&r| team.iter().map(|c| c.events(r)).sum())
        .collect();
    team.iter()
        .map(|c| {
            let scores: Vec<RoleScore> = ROLES
                .iter()
                .zip(&totals)
                .map(|(&role, &total)| {
                    let events = c.events(role);
                    let share = (total > 0).then(|| events as f64 / total as f64);
                    RoleScore {
                        role,
                        events,
                        share,
                        lift: share.map(|s| s * size),
                    }
                })
                .collect();
            let mut held: Vec<(Role, f64)> = scores
                .iter()
                .zip(&totals)
                .filter(|(s, total)| {
                    c.rounds >= MIN_ROUNDS
                        && s.events >= MIN_PLAYER_EVENTS
                        && **total >= MIN_TEAM_EVENTS
                        && s.lift.is_some_and(|l| l >= LIFT)
                })
                .map(|(s, _)| (s.role, s.lift.unwrap_or(0.0)))
                .collect();
            held.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            Roles {
                version: VERSION.into(),
                scores,
                primary: held.first().map(|h| h.0),
                roles: held.into_iter().map(|h| h.0).collect(),
            }
        })
        .collect()
}

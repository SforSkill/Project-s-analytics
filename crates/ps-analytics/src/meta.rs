//! Meta Analytics (O-001 … O-016): community statistics over analysed
//! matches, computed here once and published as `meta.json` (the site only
//! displays it).
//!
//! Rules:
//! - matches are split into **pools** that are never mixed: `official`
//!   (listed server, verified humans), `casual` (other human matches) and
//!   `test` (test sources, bot matches, `record-bots` recordings);
//! - every rate carries its sample (`n` events, `matches`) and a 95 %
//!   interval with matches as clusters (rounds and kills of one match are not
//!   independent); under [`MIN_MATCHES`] matches a line is `insufficient`;
//! - only documents of the current analysis version are read (older ones
//!   are reprocessed first);
//! - statistics by rank (O-007) and by season (O-012) need the Core ranking
//!   and are not produced.

use crate::analyze::MatchDocument;
use crate::inference::cluster_ratio;
use crate::model::{ANALYSIS_VERSION, BuyKind, Side};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const META_FORMAT: u32 = 1;
pub const BUY_KEYS: [&str; 6] = [
    "eco_vs_force",
    "eco_vs_full",
    "force_vs_eco",
    "force_vs_full",
    "full_vs_eco",
    "full_vs_force",
];
pub const MIN_MATCHES: usize = 10;
const Z: f64 = 1.959_963_984_540_054;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rate {
    pub value: Option<f64>,
    pub num: f64,
    pub den: f64,
    pub matches: usize,
    pub interval: Option<(f64, f64)>,
    pub reliable: bool,
}

/// Rate from per-match `(n, d)` clusters.
pub fn rate(clusters: &[(f64, f64)], proportion: bool) -> Rate {
    let used: Vec<(f64, f64)> = clusters.iter().copied().filter(|c| c.1 > 0.0).collect();
    let num: f64 = used.iter().map(|c| c.0).sum();
    let den: f64 = used.iter().map(|c| c.1).sum();
    let ci = cluster_ratio(&used, Z, proportion.then_some((0.0, 1.0)));
    Rate {
        value: (den > 0.0).then(|| num / den),
        num,
        den,
        matches: used.len(),
        interval: ci.map(|(_, i)| (i.lo, i.hi)),
        reliable: used.len() >= MIN_MATCHES,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MapLine {
    pub map: String,
    pub matches: usize,
    pub rounds: u32,
    pub mean_duration_s: f64,
    pub attack_round_win: Option<Rate>,
    pub plant_rate: Option<Rate>,
    pub post_plant_win: Option<Rate>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WeaponLine {
    pub weapon: String,
    pub price: Option<u32>,
    pub kills: u32,
    /// Purchases of the weapon (buy events); 0 for a weapon that is never bought.
    #[serde(default)]
    pub purchases: u32,
    /// Kills with the weapon per purchase of it (bought weapons only).
    #[serde(default)]
    pub kills_per_purchase: Option<Rate>,
    pub kill_share: Option<Rate>,
    pub headshot_kill_rate: Option<Rate>,
    pub accuracy: Option<Rate>,
    pub damage_per_shot: Option<Rate>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pool {
    pub matches: usize,
    pub rounds: u32,
    pub kills: u32,
    pub players: usize,
    pub human_players: usize,
    pub maps: Vec<MapLine>,
    pub weapons: Vec<WeaponLine>,
    /// Round win rate of a side's buy against the other side's buy
    /// (`full_vs_eco`…), from the first side's view. Rounds where both sides
    /// buy the same are left out (one side always wins: the rate is 50 %).
    pub buys: BTreeMap<String, Option<Rate>>,
    /// Attack round win rate by equipment difference (attack − defense), in
    /// 2000-credit bins: the balancing curve of the economy.
    pub equipment_curve: Vec<(i32, Option<Rate>)>,
    pub attack_round_win: Option<Rate>,
    /// Matches by month (`YYYY-MM`).
    pub months: BTreeMap<String, usize>,
    /// Matches by game version (patch comparison).
    pub versions: BTreeMap<String, usize>,
    /// Death cells per map (`[x, z, deaths]`, 128 u cells): community heatmap.
    pub death_cells: BTreeMap<String, Vec<[i32; 3]>>,
    /// By primary role of the match (`role.rs`): players counted in the pool
    /// (humans, or everyone in the test pool).
    #[serde(default)]
    pub roles: BTreeMap<String, RoleLine>,
    /// Patch comparison: attack round win and weapon kill shares by version.
    #[serde(default)]
    pub by_version: BTreeMap<String, VersionLine>,
    /// Balance signals for developers: a side-sided map is one whose
    /// interval excludes 50 % with enough matches.
    #[serde(default)]
    pub balance: Vec<BalanceFlag>,
    /// Statistical explorer: every ratio or median metric of the registry
    /// over the pool, overall and by map.
    #[serde(default)]
    pub metrics: BTreeMap<String, MetricLine>,
    /// Leaderboard (official pool only): verified accounts, S-Rating 0.2
    /// over at least [`LEADER_MIN_ROUNDS`] rounds. Account ids only: the site
    /// shows a name only for a public profile.
    #[serde(default)]
    pub leaderboard: Vec<LeaderLine>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RoleLine {
    pub player_matches: usize,
    pub kills_per_round: Option<Rate>,
    pub damage_per_round: Option<Rate>,
    pub survival: Option<Rate>,
    pub kast: Option<Rate>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VersionLine {
    pub matches: usize,
    pub attack_round_win: Option<Rate>,
    pub weapon_kill_share: BTreeMap<String, Rate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BalanceFlag {
    pub subject: String,
    pub metric: String,
    pub value: Option<f64>,
    pub interval: Option<(f64, f64)>,
    pub matches: usize,
    /// `attack_sided`, `defense_sided`, `balanced` or `insufficient`.
    pub signal: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MetricLine {
    /// `ratio` (cluster interval by match) or `median` (pooled, no interval).
    pub kind: String,
    pub overall: Option<Rate>,
    pub by_map: BTreeMap<String, Rate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeaderLine {
    pub account_id: String,
    pub matches: usize,
    pub rounds: f64,
    pub rating: Rate,
}

pub const LEADER_MIN_ROUNDS: f64 = 200.0;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub format: u32,
    pub analysis_version: u32,
    pub generated_unix: u64,
    pub skipped_old_versions: usize,
    pub pools: BTreeMap<String, Pool>,
    /// What cannot be produced, and why.
    pub unavailable: Vec<(String, String)>,
}

pub fn pool_of(doc: &MatchDocument) -> &'static str {
    let s = doc.meta.source.as_ref();
    if doc.meta.bots_only || doc.meta.game_version.starts_with("bots/") || s.is_some_and(|s| s.test)
    {
        "test"
    } else if s.is_some_and(|s| s.official) {
        "official"
    } else {
        "casual"
    }
}

#[derive(Default)]
struct Acc {
    docs: Vec<usize>,
}

pub fn meta(docs: &[MatchDocument], prices: &BTreeMap<String, u32>, now: u64) -> Meta {
    let mut out = Meta {
        format: META_FORMAT,
        analysis_version: ANALYSIS_VERSION,
        generated_unix: now,
        unavailable: vec![
            ("by_rank".into(), "needs the Core ranking (Elo/MMR)".into()),
            ("by_season".into(), "needs Core seasons".into()),
            (
                "strategies".into(),
                "needs map zones (navmesh) to label executes".into(),
            ),
        ],
        ..Default::default()
    };
    let mut pools: BTreeMap<&str, Acc> = BTreeMap::new();
    for (i, d) in docs.iter().enumerate() {
        if d.meta.analysis_version != ANALYSIS_VERSION {
            out.skipped_old_versions += 1;
            continue;
        }
        pools.entry(pool_of(d)).or_default().docs.push(i);
    }
    for (name, acc) in pools {
        let ds: Vec<&MatchDocument> = acc.docs.iter().map(|i| &docs[*i]).collect();
        let mut p = pool(&ds, prices);
        extend(&mut p, &ds, name);
        out.pools.insert(name.into(), p);
    }
    out
}

fn pool(ds: &[&MatchDocument], prices: &BTreeMap<String, u32>) -> Pool {
    let mut p = Pool {
        matches: ds.len(),
        ..Default::default()
    };
    let mut names = std::collections::BTreeSet::new();
    let mut humans = std::collections::BTreeSet::new();
    let mut attack: Vec<(f64, f64)> = Vec::new();
    let mut buys: BTreeMap<&str, Vec<(f64, f64)>> = BTreeMap::new();
    let mut curve: BTreeMap<i32, Vec<(f64, f64)>> = BTreeMap::new();
    let mut by_map: BTreeMap<&str, Vec<&MatchDocument>> = BTreeMap::new();
    // weapon → per match (kills, hs kills, shots, hits, damage)
    let mut weapons: BTreeMap<String, Vec<[f64; 5]>> = BTreeMap::new();
    let mut total_kills: Vec<f64> = Vec::new();
    for d in ds {
        by_map.entry(d.meta.map.as_str()).or_default().push(d);
        *p.versions.entry(d.meta.game_version.clone()).or_insert(0) += 1;
        let month = if d.meta.started_unix > 0 {
            let days = d.meta.started_unix / 86_400;
            // Civil date from days since 1970-01-01 (Howard Hinnant).
            let z = days as i64 + 719_468;
            let era = z.div_euclid(146_097);
            let doe = z - era * 146_097;
            let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            let y = yoe + era * 400 + i64::from(m <= 2);
            format!("{y:04}-{m:02}")
        } else {
            "unknown".into()
        };
        *p.months.entry(month).or_insert(0) += 1;
        for pl in &d.players {
            names.insert((d.meta.match_id.clone(), pl.info.pid));
            if !pl.info.bot {
                humans.insert(
                    pl.identity
                        .as_ref()
                        .and_then(|i| i.account_id.clone())
                        .unwrap_or_else(|| pl.info.name.clone()),
                );
            }
        }
        let mut a = (0.0, 0.0);
        let mut b: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
        let mut c: BTreeMap<i32, (f64, f64)> = BTreeMap::new();
        for r in d
            .rounds
            .iter()
            .filter(|r| r.live_tick.is_some() && r.winner.is_some())
        {
            p.rounds += 1;
            let won_attack = r.winner == Some(Side::Attack);
            a.1 += 1.0;
            if won_attack {
                a.0 += 1.0;
            }
            let mut eq = [0.0f64; 2];
            let mut kinds = [""; 2];
            for side in [Side::Attack, Side::Defense] {
                let rs: Vec<_> = r.roster.iter().filter(|x| x.side == side).collect();
                if rs.is_empty() {
                    continue;
                }
                let i = if side == Side::Attack { 0 } else { 1 };
                eq[i] = rs.iter().map(|x| x.equipment_value as f64).sum();
                // The side's buy: the most common buy of its players.
                let mut count = [0; 3];
                for x in &rs {
                    count[match x.buy {
                        BuyKind::Eco => 0,
                        BuyKind::Force => 1,
                        BuyKind::Full => 2,
                    }] += 1;
                }
                kinds[i] =
                    ["eco", "force", "full"][(0..3).max_by_key(|j| (count[*j], *j)).unwrap()];
            }
            if !kinds[0].is_empty() && !kinds[1].is_empty() && kinds[0] != kinds[1] {
                for (i, side) in [(0, Side::Attack), (1, Side::Defense)] {
                    let key = BUY_KEYS
                        .iter()
                        .find(|k| **k == format!("{}_vs_{}", kinds[i], kinds[1 - i]))
                        .copied()
                        .unwrap_or("other");
                    let e = b.entry(key).or_insert((0.0, 0.0));
                    e.1 += 1.0;
                    if r.winner == Some(side) {
                        e.0 += 1.0;
                    }
                }
            }
            let bin = (((eq[0] - eq[1]) / 2000.0).round() as i32).clamp(-10, 10) * 2000;
            let e = c.entry(bin).or_insert((0.0, 0.0));
            e.1 += 1.0;
            if won_attack {
                e.0 += 1.0;
            }
        }
        attack.push(a);
        for (k, v) in b {
            buys.entry(k).or_default().push(v);
        }
        for (k, v) in c {
            curve.entry(k).or_default().push(v);
        }
        let kills = d
            .kills
            .iter()
            .filter(|k| !k.team_kill && k.killer.is_some())
            .count();
        p.kills += kills as u32;
        total_kills.push(kills as f64);
        let mut wm: BTreeMap<String, [f64; 5]> = BTreeMap::new();
        for pl in &d.players {
            for w in &pl.detail.weapons {
                let e = wm.entry(w.weapon.clone()).or_insert([0.0; 5]);
                e[0] += w.kills as f64;
                e[1] += w.headshot_kills as f64;
                e[2] += w.shots as f64;
                e[3] += w.hits as f64;
                e[4] += w.damage as f64;
            }
        }
        for (w, v) in wm {
            weapons.entry(w).or_default().push(v);
        }
        if let Some(adv) = &d.advanced {
            let cells = p.death_cells.entry(d.meta.map.clone()).or_default();
            let mut m: BTreeMap<[i32; 2], i32> =
                cells.iter().map(|c| ([c[0], c[1]], c[2])).collect();
            for h in &adv.heatmaps {
                for c in &h.deaths {
                    *m.entry([c[0], c[1]]).or_insert(0) += c[2];
                }
            }
            *cells = m.into_iter().map(|(k, v)| [k[0], k[1], v]).collect();
        }
    }
    p.players = names.len();
    p.human_players = humans.len();
    p.attack_round_win = Some(rate(&attack, true));
    p.buys = buys
        .into_iter()
        .map(|(k, v)| (k.to_string(), Some(rate(&v, true))))
        .collect();
    p.equipment_curve = curve
        .into_iter()
        .map(|(k, v)| (k, Some(rate(&v, true))))
        .collect();
    for (map, md) in by_map {
        let mut att = Vec::new();
        let mut plant = Vec::new();
        let mut post = Vec::new();
        let mut rounds = 0;
        for d in &md {
            let mut a = (0.0, 0.0);
            let mut pl = (0.0, 0.0);
            let mut pp = (0.0, 0.0);
            for r in d
                .rounds
                .iter()
                .filter(|r| r.live_tick.is_some() && r.winner.is_some())
            {
                rounds += 1;
                a.1 += 1.0;
                if r.winner == Some(Side::Attack) {
                    a.0 += 1.0;
                }
                let planted = d
                    .bomb
                    .iter()
                    .any(|b| b.round == r.number && b.kind == "planted");
                pl.1 += 1.0;
                if planted {
                    pl.0 += 1.0;
                    pp.1 += 1.0;
                    if r.winner == Some(Side::Attack) {
                        pp.0 += 1.0;
                    }
                }
            }
            att.push(a);
            plant.push(pl);
            post.push(pp);
        }
        p.maps.push(MapLine {
            map: map.into(),
            matches: md.len(),
            rounds,
            mean_duration_s: md.iter().map(|d| d.meta.duration_s).sum::<f64>() / md.len() as f64,
            attack_round_win: Some(rate(&att, true)),
            plant_rate: Some(rate(&plant, true)),
            post_plant_win: Some(rate(&post, true)),
        });
    }
    for (w, v) in weapons {
        // Kill share: this weapon's kills over all kills, match by match.
        let share: Vec<(f64, f64)> = ds
            .iter()
            .zip(&total_kills)
            .map(|(d, t)| {
                let k: f64 = d
                    .players
                    .iter()
                    .flat_map(|p| p.detail.weapons.iter())
                    .filter(|x| x.weapon == w)
                    .map(|x| x.kills as f64)
                    .sum();
                (k, *t)
            })
            .collect();
        let bought: Vec<(f64, f64)> = ds
            .iter()
            .map(|d| {
                let k: f64 = d
                    .players
                    .iter()
                    .flat_map(|p| p.detail.weapons.iter())
                    .filter(|x| x.weapon == w)
                    .map(|x| x.kills as f64)
                    .sum();
                (k, d.buys.iter().filter(|b| b.item == w).count() as f64)
            })
            .collect();
        let purchases = bought.iter().map(|b| b.1).sum::<f64>() as u32;
        p.weapons.push(WeaponLine {
            purchases,
            kills_per_purchase: (purchases > 0).then(|| rate(&bought, false)),
            price: prices.get(&w).copied(),
            kills: v.iter().map(|x| x[0]).sum::<f64>() as u32,
            kill_share: Some(rate(&share, true)),
            headshot_kill_rate: Some(rate(
                &v.iter().map(|x| (x[1], x[0])).collect::<Vec<_>>(),
                true,
            )),
            accuracy: Some(rate(
                &v.iter().map(|x| (x[3], x[2])).collect::<Vec<_>>(),
                true,
            )),
            damage_per_shot: Some(rate(
                &v.iter().map(|x| (x[4], x[2])).collect::<Vec<_>>(),
                false,
            )),
            weapon: w,
        });
    }
    p.weapons
        .sort_by(|a, b| b.kills.cmp(&a.kills).then(a.weapon.cmp(&b.weapon)));
    p
}

/// Whether a player counts in a pool: humans only, except in the test pool.
fn counted(pl: &crate::analyze::PlayerEntry, pool: &str) -> bool {
    pool == "test" || !pl.info.bot
}

/// Roles, versions, balance, explorer and leaderboard of a pool.
fn extend(p: &mut Pool, ds: &[&MatchDocument], pool: &str) {
    use crate::registry::{Aggregation, metrics};
    // ── Roles ──────────────────────────────────────────────────────────
    let mut roles: BTreeMap<String, (usize, [Vec<(f64, f64)>; 4])> = BTreeMap::new();
    for d in ds {
        let mut per: BTreeMap<String, [(f64, f64); 4]> = BTreeMap::new();
        for pl in d.players.iter().filter(|pl| counted(pl, pool)) {
            let Some(role) = pl.role.as_ref().and_then(|r| r.primary) else {
                continue;
            };
            let key = serde_json::to_value(role)
                .ok()
                .and_then(|v| v.as_str().map(String::from))
                .unwrap_or_default();
            let s = &pl.stats;
            let r = s.rounds as f64;
            let e = per.entry(key.clone()).or_insert([(0.0, 0.0); 4]);
            e[0].0 += s.kills as f64;
            e[1].0 += s.damage as f64;
            e[2].0 += s.counts.rounds_survived as f64;
            e[3].0 += s.counts.kast_rounds as f64;
            for x in e.iter_mut() {
                x.1 += r;
            }
            roles.entry(key).or_default().0 += 1;
        }
        for (k, v) in per {
            let e = &mut roles.entry(k).or_default().1;
            for i in 0..4 {
                e[i].push(v[i]);
            }
        }
    }
    p.roles = roles
        .into_iter()
        .map(|(k, (n, v))| {
            (
                k,
                RoleLine {
                    player_matches: n,
                    kills_per_round: Some(rate(&v[0], false)),
                    damage_per_round: Some(rate(&v[1], false)),
                    survival: Some(rate(&v[2], true)),
                    kast: Some(rate(&v[3], true)),
                },
            )
        })
        .collect();

    // ── Versions ───────────────────────────────────────────────────────
    let mut by_version: BTreeMap<String, Vec<&MatchDocument>> = BTreeMap::new();
    for d in ds {
        by_version
            .entry(d.meta.game_version.clone())
            .or_default()
            .push(d);
    }
    for (v, vd) in by_version {
        let attack: Vec<(f64, f64)> = vd
            .iter()
            .map(|d| {
                let rs: Vec<_> = d
                    .rounds
                    .iter()
                    .filter(|r| r.live_tick.is_some() && r.winner.is_some())
                    .collect();
                (
                    rs.iter().filter(|r| r.winner == Some(Side::Attack)).count() as f64,
                    rs.len() as f64,
                )
            })
            .collect();
        let mut kills: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
        for d in &vd {
            let total = d
                .kills
                .iter()
                .filter(|k| !k.team_kill && k.killer.is_some())
                .count() as f64;
            let mut per: BTreeMap<String, f64> = BTreeMap::new();
            for w in d.players.iter().flat_map(|p| p.detail.weapons.iter()) {
                *per.entry(w.weapon.clone()).or_insert(0.0) += w.kills as f64;
            }
            for (w, k) in per {
                kills.entry(w).or_default().push((k, total));
            }
        }
        p.by_version.insert(
            v,
            VersionLine {
                matches: vd.len(),
                attack_round_win: Some(rate(&attack, true)),
                weapon_kill_share: kills
                    .into_iter()
                    .map(|(w, c)| (w, rate(&c, true)))
                    .collect(),
            },
        );
    }

    // ── Balance signals ────────────────────────────────────────────────
    for m in &p.maps {
        if let Some(r) = &m.attack_round_win {
            let signal = match (r.reliable, r.interval) {
                (false, _) | (_, None) => "insufficient",
                (true, Some((lo, _))) if lo > 0.5 => "attack_sided",
                (true, Some((_, hi))) if hi < 0.5 => "defense_sided",
                _ => "balanced",
            };
            p.balance.push(BalanceFlag {
                subject: format!("map:{}", m.map),
                metric: "attack_round_win".into(),
                value: r.value,
                interval: r.interval,
                matches: r.matches,
                signal: signal.into(),
            });
        }
    }

    // ── Explorer: every ratio / median metric, overall and by map ─────
    let reg = metrics();
    for m in reg.iter().filter(|m| m.computed()) {
        let kind = match m.aggregation {
            Aggregation::Ratio => "ratio",
            Aggregation::Median => "median",
            _ => continue,
        };
        let mut overall: Vec<(f64, f64)> = Vec::new();
        let mut maps: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
        let mut pooled: Vec<f64> = Vec::new();
        let mut pooled_map: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        for d in ds {
            let mut c = (0.0, 0.0);
            for pl in d.players.iter().filter(|pl| counted(pl, pool)) {
                if kind == "ratio" {
                    if let Some(x) = pl.metrics.get(m.id)
                        && let Some(den) = x.d
                    {
                        c.0 += x.n;
                        c.1 += den;
                    }
                } else if let Some(v) = pl.samples.get(m.id) {
                    pooled.extend(v.iter().map(|x| *x as f64));
                    pooled_map
                        .entry(d.meta.map.clone())
                        .or_default()
                        .extend(v.iter().map(|x| *x as f64));
                }
            }
            if c.1 > 0.0 {
                overall.push(c);
                maps.entry(d.meta.map.clone()).or_default().push(c);
            }
        }
        let line = if kind == "ratio" {
            if overall.is_empty() {
                continue;
            }
            let prop = m.unit == crate::registry::Unit::Proportion;
            MetricLine {
                kind: kind.into(),
                overall: Some(rate(&overall, prop)),
                by_map: maps.into_iter().map(|(k, v)| (k, rate(&v, prop))).collect(),
            }
        } else {
            if pooled.is_empty() {
                continue;
            }
            let med = |v: &mut Vec<f64>| -> Rate {
                v.sort_by(|a, b| a.total_cmp(b));
                let n = v.len();
                let value = if n % 2 == 1 {
                    v[n / 2]
                } else {
                    (v[n / 2 - 1] + v[n / 2]) / 2.0
                };
                Rate {
                    value: Some(value),
                    num: value,
                    den: n as f64,
                    matches: 0,
                    interval: None,
                    reliable: n >= 30,
                }
            };
            MetricLine {
                kind: kind.into(),
                overall: Some(med(&mut pooled)),
                by_map: pooled_map
                    .into_iter()
                    .map(|(k, mut v)| (k, med(&mut v)))
                    .collect(),
            }
        };
        p.metrics.insert(m.id.to_string(), line);
    }

    // ── Leaderboard (official pool, verified accounts) ─────────────────
    if pool == "official" {
        let mut acc: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
        for d in ds {
            for pl in &d.players {
                let Some(id) = pl
                    .identity
                    .as_ref()
                    .filter(|i| i.trust == crate::identity::Trust::Verified)
                    .and_then(|i| i.account_id.clone())
                else {
                    continue;
                };
                if let Some(c) = pl.metrics.get("rating.s_rating_v2")
                    && let Some(den) = c.d
                {
                    acc.entry(id).or_default().push((c.n, den));
                }
            }
        }
        let mut lines: Vec<LeaderLine> = acc
            .into_iter()
            .filter_map(|(id, v)| {
                let rounds: f64 = v.iter().map(|x| x.1).sum();
                (rounds >= LEADER_MIN_ROUNDS).then(|| LeaderLine {
                    account_id: id,
                    matches: v.len(),
                    rounds,
                    rating: rate(&v, false),
                })
            })
            .collect();
        lines.sort_by(|a, b| {
            b.rating
                .value
                .partial_cmp(&a.rating.value)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.account_id.cmp(&b.account_id))
        });
        p.leaderboard = lines;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_need_matches_and_keep_their_sample() {
        let r = rate(&[(3.0, 10.0), (5.0, 10.0), (0.0, 0.0)], true);
        assert_eq!(r.value, Some(0.4));
        assert_eq!((r.num, r.den, r.matches), (8.0, 20.0, 2));
        assert!(r.interval.is_some() && !r.reliable);
        let one = rate(&[(3.0, 10.0)], true);
        assert!(one.interval.is_none());
        let none = rate(&[], true);
        assert_eq!(none.value, None);
    }
}

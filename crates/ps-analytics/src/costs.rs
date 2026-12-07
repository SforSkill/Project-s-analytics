//! Cost of each statistic family on an analysed match (`ps-analyze costs`).
//! Every family is re-run on the same log and timed on its own, so the
//! numbers can be compared between families and between versions. Wall
//! time: indicative, never part of `match.json` (not deterministic).

use crate::analyze::Analysis;
use crate::models::ModelSet;
use serde::Serialize;
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
pub struct Cost {
    pub family: &'static str,
    /// Median wall time over the repetitions, milliseconds.
    pub ms: f64,
}

/// Times each family `reps` times (median). `prices[w]` is the price of
/// weapon index `w` (duels, death analysis).
pub fn measure(a: &Analysis, prices: &[f64], models: Option<&ModelSet>, reps: usize) -> Vec<Cost> {
    let log = &a.log;
    let price = |w: u8| prices.get(w as usize).copied().unwrap_or(0.0);
    let reps = reps.max(1);
    let time = |f: &mut dyn FnMut()| -> f64 {
        let mut v: Vec<f64> = (0..reps)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let stats = crate::stats::player_stats(log);
    let info = crate::info::InfoIndex::new(log);
    let eng = crate::aim::engagements(log);
    let shot_err = crate::aim::shot_errors(log);
    let positions = crate::tactics::death_positions(log, &info);
    let duels = crate::duel::duels(log, &price);
    let win = models.and_then(|m| m.get("win")).map(|m| &m.model);
    let duel_m = models.and_then(|m| m.get("duel")).map(|m| &m.model);
    let wpa = win.map(|m| crate::winprob::wpa(log, a.timers, m, false));
    let mut out = vec![
        Cost {
            family: "stats (general, KAST, clutch, trades)",
            ms: time(&mut || drop(crate::stats::player_stats(log))),
        },
        Cost {
            family: "coach",
            ms: time(&mut || drop(crate::coach::coaching(log, &stats))),
        },
        Cost {
            family: "information state (index)",
            ms: time(&mut || drop(crate::info::InfoIndex::new(log))),
        },
        Cost {
            family: "aim: engagements",
            ms: time(&mut || drop(crate::aim::engagements(log))),
        },
        Cost {
            family: "aim: shot error decomposition",
            ms: time(&mut || drop(crate::aim::shot_errors(log))),
        },
        Cost {
            family: "aim: sprays and target switches",
            ms: time(&mut || {
                drop(crate::aim::sprays(log));
                drop(crate::aim::target_switches(log));
            }),
        },
        Cost {
            family: "context (extra)",
            ms: time(&mut || drop(crate::extra::extras(log, &eng))),
        },
        Cost {
            family: "duels (detection)",
            ms: time(&mut || drop(crate::duel::duels(log, &price))),
        },
        Cost {
            family: "death cause analysis",
            ms: time(&mut || {
                let p = crate::tactics::death_positions(log, &info);
                drop(crate::tactics::death_causes(
                    log, &info, &eng, &shot_err, &p, &price,
                ));
            }),
        },
        Cost {
            family: "teammate interference (TIS)",
            ms: time(&mut || drop(crate::tactics::interference(log))),
        },
        Cost {
            family: "space",
            ms: time(&mut || drop(crate::tactics::space(log))),
        },
        Cost {
            family: "heatmaps",
            ms: time(&mut || drop(crate::tactics::heatmaps(log))),
        },
        Cost {
            family: "timeline",
            ms: time(&mut || drop(crate::timeline::timeline(log, wpa.as_ref()))),
        },
    ];
    if let Some(m) = win {
        out.push(Cost {
            family: "win probability (WPA, Shapley)",
            ms: time(&mut || drop(crate::winprob::wpa(log, a.timers, m, false))),
        });
        out.push(Cost {
            family: "expected clutch (xC)",
            ms: time(&mut || drop(crate::winprob::expected_clutches(log, a.timers, m))),
        });
    }
    if let Some(m) = duel_m {
        out.push(Cost {
            family: "expected duel (xD)",
            ms: time(&mut || drop(crate::duel::player_duels(log, &duels, m))),
        });
    }
    out.push(Cost {
        family: "advanced (all engines + registry)",
        ms: time(&mut || drop(crate::adv::advanced(log, a.timers, models, &price))),
    });
    let _ = positions;
    out
}

//! Per-match output of the phase-3 engines (`intelligence.json`): roles of
//! every player in every scope with their evidence, and the training
//! scenarios generated from the deaths of human players.

use crate::Analysis;
use crate::roles::{self, Evidence, RoleProfile, Site};
use crate::scenario_gen::{self, Skipped};
use ps_sim::GameData;
use ps_sim_net::scenario::Scenario;
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Intelligence {
    pub version: u32,
    pub roles_version: String,
    pub roles: Vec<RoleProfile>,
    pub evidence: Vec<Evidence>,
    pub scenarios_version: String,
    pub scenarios: Vec<Scenario>,
    pub skipped: Vec<Skipped>,
}

/// Bomb sites of a map, for the positional roles.
pub fn sites(data: &GameData, map: &str) -> Vec<Site> {
    data.maps
        .get(map)
        .map(|d| {
            d.bomb_sites
                .iter()
                .map(|z| Site {
                    min: z.min.to_array(),
                    max: z.max.to_array(),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn of(data: &GameData, a: &Analysis, replay_digest: Option<&str>) -> Intelligence {
    let log = &a.log;
    let meta = &a.document.meta;
    let evidence = roles::evidence(log, &sites(data, &meta.map));
    let roles = roles::profiles(&roles::counts(log, &evidence));
    let mut scenarios = Vec::new();
    let mut skipped = Vec::new();
    if let Some(adv) = &a.document.advanced {
        for p in log.players.iter().filter(|p| !p.bot) {
            let g = scenario_gen::generate(
                data,
                log,
                &adv.deaths,
                &meta.map,
                &meta.match_id,
                replay_digest,
                Some(p.pid),
                0.5,
            );
            scenarios.extend(g.scenarios);
            skipped.extend(g.skipped);
        }
    }
    Intelligence {
        version: VERSION,
        roles_version: roles::VERSION.into(),
        roles,
        evidence,
        scenarios_version: scenario_gen::VERSION.into(),
        scenarios,
        skipped,
    }
}

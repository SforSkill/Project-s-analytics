//! Counterfactual retries (`whatif`) on a match recorded inline: ten bots on
//! `de_foundry`, written once as bots and once as humans (the commands the
//! bots produced, as `ps-analyze record-bots --as-humans` does). Only the
//! human recording can be retried. Development data only.

use ps_analytics::whatif::{self, PATH_EVERY, WhatIf, hold};
use ps_analytics::{Options, analyze};
use ps_sim::level::Level;
use ps_sim::sim::Sim;
use ps_sim::{GameData, SimConfig};
use ps_sim_core::cmd::{Buttons, UserCmd};
use ps_sim_net::record::{Recorder, ReplayHeader, SimInput, apply};
use std::sync::Arc;

fn data() -> Arc<GameData> {
    let dir = ps_sim_core::config::find_data_dir();
    Arc::new(GameData::load(&dir).unwrap_or_else(|e| {
        panic!(
            "game data ({}): {e}; set PS_CONTENT_DIR to Project-s-content at .content-version",
            dir.display()
        )
    }))
}

/// (bots replay, humans replay) of `seconds` of play.
fn record(d: &Arc<GameData>, seconds: u32) -> (Vec<u8>, Vec<u8>) {
    let map = "de_foundry";
    let level = Arc::new(Level::build(d.maps[map].clone(), &d.materials, &d.movement).unwrap());
    let mut rules = d.rules_profile("competitive").unwrap();
    rules.warmup_time = 0.0;
    let header = ReplayHeader {
        game_version: "test".into(),
        map: map.into(),
        profile: "competitive".into(),
        rules: rules.clone(),
        sim: SimConfig::default(),
        seed: 7,
        data_fingerprint: d.fingerprint(),
        started_unix: 0,
    };
    let mut sim = Sim::new(d.clone(), level, rules, SimConfig::default(), 7).unwrap();
    let (mut bots_bytes, mut humans_bytes) = (Vec::new(), Vec::new());
    {
        let mut bots = Recorder::new(&mut bots_bytes, &header).unwrap();
        let mut humans = Recorder::new(&mut humans_bytes, &header).unwrap();
        for i in 0..10u8 {
            let join = |bot| SimInput::Join {
                slot: i,
                name: format!("P{i}"),
                bot,
                team: None,
            };
            apply(&mut sim, &join(true)).unwrap();
            bots.input(sim.tick, join(true));
            humans.input(sim.tick, join(false));
        }
        apply(&mut sim, &SimInput::ForceStart).unwrap();
        bots.input(sim.tick, SimInput::ForceStart);
        humans.input(sim.tick, SimInput::ForceStart);
        let mut none: Vec<Option<UserCmd>> = (0..ps_sim_core::MAX_PLAYERS).map(|_| None).collect();
        let mut cmds = none.clone();
        while sim.tick < seconds * sim.rate.0 {
            bots.step(sim.tick, &none).unwrap();
            sim.step(&mut none);
            sim.drain();
            let t = sim.tick - 1;
            for (i, c) in cmds.iter_mut().enumerate() {
                *c = sim
                    .players
                    .get(i)
                    .and_then(|p| p.as_ref())
                    .filter(|p| p.last_cmd_tick == t)
                    .map(|p| p.last_cmd.clone());
            }
            humans.step(t, &cmds).unwrap();
        }
        bots.finish(sim.tick).unwrap();
        humans.finish(sim.tick).unwrap();
    }
    (bots_bytes, humans_bytes)
}

fn retries(d: &Arc<GameData>, replay: &[u8]) -> (ps_analytics::Analysis, WhatIf) {
    let a = analyze(d.clone(), replay, Options::default()).unwrap();
    let w = whatif::retries(d.clone(), replay, &a.log.players, &a.document.kills).unwrap();
    (a, w)
}

#[test]
fn hold_releases_movement_only() {
    let mut c = UserCmd {
        buttons_start: Buttons(Buttons::FORWARD | Buttons::ATTACK | Buttons::DUCK),
        ..Default::default()
    };
    hold(&mut c);
    assert_eq!(c.buttons_start.0, Buttons::ATTACK | Buttons::DUCK);
}

#[test]
fn human_deaths_are_retried_deterministically() {
    let d = data();
    let (bots, humans) = record(&d, 60);

    // Bots re-decide in a branch: nothing to retry.
    let (a, w) = retries(&d, &bots);
    assert!(!a.document.kills.is_empty(), "no death in 60 s");
    assert!(w.retries.is_empty());
    assert_eq!(w.skipped_bots as usize, a.document.kills.len());

    let (a, w) = retries(&d, &humans);
    assert!(!w.retries.is_empty(), "no retry");
    assert_eq!(
        w.retries.len() + w.skipped_bots as usize + w.skipped_limit as usize,
        a.document.kills.len()
    );
    for r in &w.retries {
        let k = &a.document.kills[r.kill];
        assert_eq!((r.victim, r.death_tick), (k.victim, k.tick));
        assert!(r.from <= r.death_tick && r.death_tick <= r.until);
        if let Some(t) = r.diverged_at {
            assert!(
                t > r.from && t <= r.until,
                "{t} outside {}..{}",
                r.from,
                r.until
            );
        }
        // The recorded window holds the retried death.
        assert!(
            r.recorded_kills
                .iter()
                .any(|x| x.victim == r.victim && x.tick == r.death_tick),
            "death {} not in its window",
            r.kill
        );
        // No divergence: the branch is the recording, the victim dies again.
        if r.diverged_at.is_none() {
            assert!(!r.survived);
            assert_eq!(r.recorded_kills, r.alternative_kills);
        }
        let samples = (r.until - r.from).div_ceil(PATH_EVERY) as usize;
        for p in &r.paths {
            assert_eq!(p.recorded.len(), samples);
            assert_eq!(p.alternative.len(), samples);
        }
    }
    // At least one retry changes the match.
    assert!(w.retries.iter().any(|r| r.diverged_at.is_some()));
    // Same replay, same retries.
    let (_, again) = retries(&d, &humans);
    assert_eq!(w, again);
}

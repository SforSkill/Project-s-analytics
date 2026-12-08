//! Offline analysis of Project S matches.
//!
//! The game server records the inputs of a match (`.psrp`, see
//! `ps_sim_net::record`); the simulation is deterministic, so re-simulating
//! those inputs reproduces every authoritative event and state. This crate does
//! that re-simulation after the match, outside the server, and derives:
//! - a [`model::MatchLog`] (rounds, kills, damage, shots, grenades, bomb, track);
//! - player statistics ([`stats`]) and the S-Rating ([`rating`]);
//! - the Metric Registry ([`registry`]): one definition per statistic, and the
//!   additive components the website aggregates; intervals and robust
//!   statistics in [`inference`];
//! - deterministic advice ([`coach`]);
//! - highlights ([`highlights`]);
//! - the web replay track ([`webreplay`]);
//! - consistency checks against the simulation's own counters ([`validate`]);
//! - intelligence, version 0.1, waiting for human matches to calibrate:
//!   experiments A/B, ABBA, bootstrap, permutation and Bayesian
//!   ([`experiment`]), Player DNA ([`dna`]), roles ([`role`]), skill tree
//!   ([`skills`]), generated training ([`drills`]), data quality and lineage
//!   ([`quality`]);
//! - counterfactual retries of human deaths on the replay branching of the
//!   simulation ([`whatif`]).
//!
//! The library does no file or network I/O: the `ps-analyze` CLI does.

pub mod adv;
pub mod aim;
pub mod analyze;
pub mod cluster;
pub mod coach;
pub mod collect;
pub mod costs;
pub mod detail;
pub mod dna;
pub mod drills;
pub mod duel;
pub mod experiment;
pub mod extra;
pub mod features;
pub mod highlights;
pub mod identity;
pub mod inference;
pub mod info;
pub mod intelligence;
pub mod lab;
pub mod learn;
pub mod meta;
pub mod model;
pub mod models;
pub mod progress;
pub mod quality;
pub mod rating;
pub mod registry;
pub mod role;
pub mod roles;
pub mod scenario_gen;
pub mod scores;
pub mod skills;
pub mod skilltree;
pub mod state;
pub mod stats;
pub mod tactics;
pub mod timeline;
pub mod training;
pub mod validate;
pub mod webreplay;
pub mod whatif;
pub mod winprob;

pub use analyze::{Analysis, AnalyzeError, MatchDocument, Options, analyze, match_id};

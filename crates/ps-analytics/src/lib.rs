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
//! - consistency checks against the simulation's own counters ([`validate`]).
//!
//! The library does no file or network I/O: the `ps-analyze` CLI does.

pub mod analyze;
pub mod coach;
pub mod collect;
pub mod detail;
pub mod highlights;
pub mod inference;
pub mod model;
pub mod rating;
pub mod registry;
pub mod stats;
pub mod validate;
pub mod webreplay;

pub use analyze::{Analysis, AnalyzeError, MatchDocument, Options, analyze, match_id};

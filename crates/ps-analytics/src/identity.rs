//! Verified identities of the players of a replay.
//!
//! The game server writes `<replay>.identity.json` beside each replay (see
//! Project-s-server `docs/verified-identity.md`): joins, leaves, and the
//! accounts it verified from Core tickets, keyed by tick and slot. This
//! module maps those events onto the players of the analysis
//! ([`PlayerInfo`]: a slot plus a name, a new pid when another name takes the
//! slot).
//!
//! Rules:
//! - a player is `verified` only through a `verified` event for the slot it
//!   occupied at that tick; a name never proves anything;
//! - if two different accounts were verified for the same player (same slot,
//!   same name, two sessions), the player is `conflict` and not linked;
//! - bots are `bot`; everybody else is `unverified`.

use crate::model::PlayerInfo;
use serde::{Deserialize, Serialize};

/// Format of `.identity.json` understood here.
pub const IDENTITY_FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IdentityEvent {
    Join {
        tick: u32,
        slot: u8,
        name: String,
        bot: bool,
    },
    Leave {
        tick: u32,
        slot: u8,
    },
    Verified {
        tick: u32,
        slot: u8,
        account_id: String,
        #[serde(default)]
        session_id: Option<String>,
        #[serde(default)]
        key_id: Option<String>,
        #[serde(default)]
        ranked: bool,
    },
    Rejected {
        tick: u32,
        slot: u8,
        reason: String,
    },
}

impl IdentityEvent {
    pub fn tick(&self) -> u32 {
        match self {
            IdentityEvent::Join { tick, .. }
            | IdentityEvent::Leave { tick, .. }
            | IdentityEvent::Verified { tick, .. }
            | IdentityEvent::Rejected { tick, .. } => *tick,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IdentityDoc {
    pub format: u32,
    pub replay: String,
    pub server_id: Option<String>,
    pub server_version: String,
    pub game_protocol: u32,
    pub data_fingerprint: String,
    pub started_unix: u64,
    pub closed_unix: Option<u64>,
    pub end_tick: Option<u32>,
    pub events: Vec<IdentityEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    Verified,
    Unverified,
    Bot,
    /// Two different accounts were verified for the same player.
    Conflict,
}

/// Identity of one player of `match.json` (`players[].identity`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerIdentity {
    pub trust: Trust,
    /// Ecosystem account (`ps_core_protocol::ids::AccountId`), only when verified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    /// Tick of the verification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_tick: Option<u32>,
    /// Tickets refused for this player (reason), kept for the audit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rejected: Vec<String>,
}

fn valid_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit() && !c.is_ascii_uppercase(),
        })
}

/// Identities of `players` (same order). Without a document every human is
/// `unverified`.
pub fn resolve(players: &[PlayerInfo], doc: Option<&IdentityDoc>) -> Vec<PlayerIdentity> {
    let mut out: Vec<PlayerIdentity> = players
        .iter()
        .map(|p| PlayerIdentity {
            trust: if p.bot { Trust::Bot } else { Trust::Unverified },
            account_id: None,
            verified_tick: None,
            rejected: Vec::new(),
        })
        .collect();
    let Some(doc) = doc else { return out };
    if doc.format != IDENTITY_FORMAT {
        return out;
    }
    let mut events: Vec<&IdentityEvent> = doc.events.iter().collect();
    // Stable: events of the same tick keep the server's order.
    events.sort_by_key(|e| e.tick());
    // Occupant of each slot: the name of its last join, until a leave.
    let mut occupant: [Option<(String, bool)>; 256] = std::array::from_fn(|_| None);
    let pid_of = |slot: u8, name: &str| {
        players
            .iter()
            .position(|p| p.slot == slot && p.name == name)
    };
    for e in events {
        match e {
            IdentityEvent::Join {
                slot, name, bot, ..
            } => occupant[*slot as usize] = Some((name.clone(), *bot)),
            IdentityEvent::Leave { slot, .. } => occupant[*slot as usize] = None,
            IdentityEvent::Verified {
                slot,
                account_id,
                tick,
                ..
            } => {
                let Some((name, bot)) = occupant[*slot as usize].clone() else {
                    continue;
                };
                let Some(i) = pid_of(*slot, &name) else {
                    continue;
                };
                if bot || players[i].bot || !valid_uuid(account_id) {
                    continue;
                }
                let id = &mut out[i];
                match (&id.account_id, id.trust) {
                    (_, Trust::Conflict) => {}
                    (Some(prev), _) if prev != account_id => {
                        id.trust = Trust::Conflict;
                        id.account_id = None;
                        id.verified_tick = None;
                    }
                    (Some(_), _) => {}
                    (None, _) => {
                        id.trust = Trust::Verified;
                        id.account_id = Some(account_id.clone());
                        id.verified_tick = Some(*tick);
                    }
                }
            }
            IdentityEvent::Rejected { slot, reason, .. } => {
                if let Some((name, _)) = &occupant[*slot as usize]
                    && let Some(i) = pid_of(*slot, name)
                {
                    out[i].rejected.push(reason.clone());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "00000000-0000-0000-0000-0000000000aa";
    const B: &str = "00000000-0000-0000-0000-0000000000bb";

    fn p(pid: u16, slot: u8, name: &str, bot: bool) -> PlayerInfo {
        PlayerInfo {
            pid,
            slot,
            name: name.into(),
            bot,
            squad: 0,
        }
    }

    fn join(tick: u32, slot: u8, name: &str) -> IdentityEvent {
        IdentityEvent::Join {
            tick,
            slot,
            name: name.into(),
            bot: false,
        }
    }

    fn ver(tick: u32, slot: u8, acc: &str) -> IdentityEvent {
        IdentityEvent::Verified {
            tick,
            slot,
            account_id: acc.into(),
            session_id: None,
            key_id: None,
            ranked: false,
        }
    }

    fn doc(events: Vec<IdentityEvent>) -> IdentityDoc {
        IdentityDoc {
            format: 1,
            replay: "r.psrp".into(),
            server_id: None,
            server_version: "0.3.0".into(),
            game_protocol: 2,
            data_fingerprint: "00".into(),
            started_unix: 0,
            closed_unix: Some(1),
            end_tick: Some(100),
            events,
        }
    }

    #[test]
    fn slot_reuse_never_moves_an_identity() {
        // Slot 0: Alice (verified), leaves; Bob takes slot 0 without ticket.
        let players = [
            p(0, 0, "Alice", false),
            p(1, 0, "Bob", false),
            p(2, 1, "BOT", true),
        ];
        let d = doc(vec![
            join(0, 0, "Alice"),
            ver(2, 0, A),
            IdentityEvent::Leave { tick: 50, slot: 0 },
            join(51, 0, "Bob"),
        ]);
        let ids = resolve(&players, Some(&d));
        assert_eq!(ids[0].trust, Trust::Verified);
        assert_eq!(ids[0].account_id.as_deref(), Some(A));
        assert_eq!(ids[1].trust, Trust::Unverified);
        assert_eq!(ids[2].trust, Trust::Bot);
    }

    #[test]
    fn names_never_prove_anything_and_conflicts_unlink() {
        let players = [p(0, 0, "Alice", false)];
        // No document: unverified, whatever the name.
        assert_eq!(resolve(&players, None)[0].trust, Trust::Unverified);
        // Two accounts for the same player: conflict, no account.
        let d = doc(vec![join(0, 0, "Alice"), ver(1, 0, A), ver(9, 0, B)]);
        let id = &resolve(&players, Some(&d))[0];
        assert_eq!((id.trust, id.account_id.as_ref()), (Trust::Conflict, None));
        // The same account again (map change, reconnection): still verified.
        let d = doc(vec![join(0, 0, "Alice"), ver(1, 0, A), ver(9, 0, A)]);
        assert_eq!(resolve(&players, Some(&d))[0].trust, Trust::Verified);
        // A verification for an empty slot, a bad id or an unknown format: ignored.
        let d = doc(vec![ver(1, 0, A), join(2, 0, "Alice"), ver(3, 0, "nope")]);
        assert_eq!(resolve(&players, Some(&d))[0].trust, Trust::Unverified);
        let mut d = doc(vec![join(0, 0, "Alice"), ver(1, 0, A)]);
        d.format = 99;
        assert_eq!(resolve(&players, Some(&d))[0].trust, Trust::Unverified);
    }

    #[test]
    fn rejections_are_kept_for_audit() {
        let players = [p(0, 0, "Alice", false)];
        let d = doc(vec![
            join(0, 0, "Alice"),
            IdentityEvent::Rejected {
                tick: 1,
                slot: 0,
                reason: "signature invalide".into(),
            },
        ]);
        let id = &resolve(&players, Some(&d))[0];
        assert_eq!(id.trust, Trust::Unverified);
        assert_eq!(id.rejected, vec!["signature invalide".to_string()]);
    }

    #[test]
    fn server_document_parses() {
        let json = r#"{"format":1,"replay":"1_ps_duel_lab_duel.psrp","server_id":"00000000-0000-0000-0000-00000000004d","server_version":"0.3.0","game_protocol":2,"data_fingerprint":"d891b0beac3f9864","started_unix":1,"closed_unix":2,"end_tick":10,"events":[{"kind":"join","tick":0,"slot":0,"name":"x","bot":false},{"kind":"verified","tick":0,"slot":0,"account_id":"00000000-0000-0000-0000-000000000acc","session_id":"00000000-0000-0000-0000-000000000002","ticket_id":"00000000-0000-0000-0000-000000000001","key_id":"k1","ranked":false}]}"#;
        let d: IdentityDoc = serde_json::from_str(json).unwrap();
        let ids = resolve(&[p(0, 0, "x", false)], Some(&d));
        assert_eq!(ids[0].trust, Trust::Verified);
    }
}

/// Where a match comes from (`meta.source`), set by the ingestion. Only
/// `official` matches count in rankings and official statistics; `test`
/// marks controlled or simulated data, never mixed with official data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchSource {
    /// Server instance (from the identity document), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_version: Option<String>,
    /// Listed official server, not a test, at least one human player.
    pub official: bool,
    pub test: bool,
    /// An identity document was found beside the replay.
    pub identity_document: bool,
    pub verified_players: u32,
    /// SHA-256 of the whole replay file (hex).
    pub replay_sha256: String,
    pub ingested_unix: u64,
    /// Name and version of the pipeline that produced this document.
    pub pipeline: String,
    /// Ed25519 signature of the replay: `verified`, `invalid`, `absent`, or
    /// `no_key` (no public key configured for the server).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub signature: String,
}

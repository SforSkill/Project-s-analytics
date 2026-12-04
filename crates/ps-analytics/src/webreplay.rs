//! Web replay track (`PSWR`): one chunk per round, so a viewer starts on the
//! round it needs without downloading the whole match. Format in
//! `docs/web-replay-format.md`.
//!
//! ```text
//! header (24 B): "PSWR" | u16 version | u16 every | u16 tick_rate | u16 players
//!                | u32 first_tick | u32 samples | u32 reserved
//! samples × players × 14 B: i16 x | i16 y | i16 z | u16 yaw | i8 pitch
//!                | u8 health | u8 armor | u8 weapon | u8 flags | u8 reserved
//! ```
//! Little-endian. Positions in game units rounded to the unit (error ≤ 0.5 u,
//! 1.3 cm); yaw in 1/65536 turn; pitch in degrees.

use crate::model::*;

pub const MAGIC: [u8; 4] = *b"PSWR";
pub const VERSION: u16 = 1;
pub const HEADER: usize = 24;
pub const STRIDE: usize = 14;
/// Above this displacement between two samples a player was moved (spawn of a
/// new round), not walking: viewers snap instead of interpolating. Movement
/// tops out well under 32 u per 4-tick sample (250 u/s on the ground).
pub const TELEPORT_UNITS: f32 = 64.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub round: u16,
    pub first_tick: u32,
    pub last_tick: u32,
    pub bytes: Vec<u8>,
    /// Coordinates that did not fit in i16 and were clamped (should be 0).
    pub clamped: u32,
}

fn q(v: f32, clamped: &mut u32) -> i16 {
    let r = v.round();
    if r < i16::MIN as f32 || r > i16::MAX as f32 {
        *clamped += 1;
    }
    r.clamp(i16::MIN as f32, i16::MAX as f32) as i16
}

pub fn quantize_yaw(yaw: f32) -> u16 {
    let t = (yaw.rem_euclid(360.0) / 360.0 * 65536.0).round() as u32;
    (t % 65536) as u16
}

pub fn encode(track: &Track, players: usize, from: u32, to: u32) -> (Vec<u8>, u32, u32, u32) {
    let rows: Vec<&(u32, Vec<PlayerSample>)> = track
        .samples
        .iter()
        .filter(|(t, _)| *t >= from && *t <= to)
        .collect();
    let first = rows.first().map(|r| r.0).unwrap_or(from);
    let last = rows.last().map(|r| r.0).unwrap_or(from);
    let mut b = Vec::with_capacity(HEADER + rows.len() * players * STRIDE);
    b.extend_from_slice(&MAGIC);
    b.extend_from_slice(&VERSION.to_le_bytes());
    b.extend_from_slice(&(track.every as u16).to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes()); // tick rate, patched by caller
    b.extend_from_slice(&(players as u16).to_le_bytes());
    b.extend_from_slice(&first.to_le_bytes());
    b.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    let mut clamped = 0;
    for (_, row) in rows {
        for i in 0..players {
            let s = row.get(i).copied().unwrap_or_default();
            for c in s.pos {
                b.extend_from_slice(&q(c, &mut clamped).to_le_bytes());
            }
            b.extend_from_slice(&quantize_yaw(s.yaw).to_le_bytes());
            b.push(s.pitch.round().clamp(-90.0, 90.0) as i8 as u8);
            b.extend_from_slice(&[s.health, s.armor, s.weapon, s.flags, 0]);
        }
    }
    (b, first, last, clamped)
}

/// One chunk per round, from the freeze time to the next round's freeze time
/// (or the end of the match).
pub fn chunks(log: &MatchLog) -> Vec<Chunk> {
    let players = log.players.len();
    let end = log.track.samples.last().map(|s| s.0).unwrap_or(0);
    let mut out = Vec::new();
    for (i, r) in log.rounds.iter().enumerate() {
        let to = log
            .rounds
            .get(i + 1)
            .map(|n| n.freeze_tick.saturating_sub(1))
            .unwrap_or(end);
        let (mut bytes, first, last, clamped) = encode(&log.track, players, r.freeze_tick, to);
        bytes[8..10].copy_from_slice(&(log.tick_rate as u16).to_le_bytes());
        out.push(Chunk {
            round: r.number,
            first_tick: first,
            last_tick: last,
            bytes,
            clamped,
        });
    }
    out
}

/// Decodes a chunk (used by the tests and by tools; the web viewer has its
/// own decoder in TypeScript).
pub fn decode(b: &[u8]) -> Result<(u32, u16, Vec<(u32, Vec<PlayerSample>)>), String> {
    if b.len() < HEADER || b[0..4] != MAGIC {
        return Err("not a PSWR chunk".into());
    }
    let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    if u16_at(4) != VERSION {
        return Err(format!("unsupported PSWR version {}", u16_at(4)));
    }
    let every = u16_at(6) as u32;
    let players = u16_at(10) as usize;
    let first = u32_at(12);
    let n = u32_at(16) as usize;
    if b.len() != HEADER + n * players * STRIDE {
        return Err("PSWR size mismatch".into());
    }
    let mut rows = Vec::with_capacity(n);
    for s in 0..n {
        let mut row = Vec::with_capacity(players);
        for p in 0..players {
            let o = HEADER + (s * players + p) * STRIDE;
            let i16_at = |o: usize| i16::from_le_bytes([b[o], b[o + 1]]) as f32;
            row.push(PlayerSample {
                pos: [i16_at(o), i16_at(o + 2), i16_at(o + 4)],
                yaw: u16_at(o + 6) as f32 / 65536.0 * 360.0,
                pitch: b[o + 8] as i8 as f32,
                health: b[o + 9],
                armor: b[o + 10],
                weapon: b[o + 11],
                flags: b[o + 12],
            });
        }
        rows.push((first + s as u32 * every, row));
    }
    Ok((every, u16_at(8), rows))
}

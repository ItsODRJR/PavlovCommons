//! Datagram framing preserves packet boundaries without TCP retransmission.
use bytes::Bytes;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
const HEADER: usize = 25;
const CHUNK: usize = 1000;
const MAX_PACKET: usize = 65507;
pub fn frames(channel: u8, peer: u64, message: u32, payload: &[u8]) -> Vec<Bytes> {
    if channel > 1 || payload.len() > MAX_PACKET {
        return Vec::new();
    }
    let count = payload.len().div_ceil(CHUNK).max(1);
    (0..count)
        .map(|part| {
            let mut b = Vec::with_capacity(HEADER + CHUNK);
            b.extend_from_slice(b"PCR1");
            b.push(channel);
            b.extend_from_slice(&peer.to_be_bytes());
            b.extend_from_slice(&message.to_be_bytes());
            b.extend_from_slice(&(part as u16).to_be_bytes());
            b.extend_from_slice(&(count as u16).to_be_bytes());
            b.extend_from_slice(&(payload.len() as u32).to_be_bytes());
            b.extend_from_slice(
                &payload
                    [(part * CHUNK).min(payload.len())..((part + 1) * CHUNK).min(payload.len())],
            );
            Bytes::from(b)
        })
        .collect()
}
struct Pending {
    created: Instant,
    data: Vec<u8>,
    parts: u128,
    count: usize,
}
#[derive(Default)]
pub struct Assembler {
    pending: HashMap<(u8, u64, u32), Pending>,
}
impl Assembler {
    pub fn push(&mut self, b: &[u8]) -> Option<(u8, u64, Vec<u8>)> {
        self.pending
            .retain(|_, p| p.created.elapsed() < Duration::from_secs(2));
        if b.len() < HEADER || &b[..4] != b"PCR1" || b[4] > 1 {
            return None;
        }
        let channel = b[4];
        let peer = u64::from_be_bytes(b[5..13].try_into().ok()?);
        let message = u32::from_be_bytes(b[13..17].try_into().ok()?);
        let part = u16::from_be_bytes(b[17..19].try_into().ok()?) as usize;
        let count = u16::from_be_bytes(b[19..21].try_into().ok()?) as usize;
        let total = u32::from_be_bytes(b[21..25].try_into().ok()?) as usize;
        if total > MAX_PACKET || count != total.div_ceil(CHUNK).max(1) || part >= count {
            return None;
        }
        let offset = part * CHUNK;
        let length = CHUNK.min(total.saturating_sub(offset));
        if b.len() != HEADER + length {
            return None;
        }
        if count == 1 {
            return Some((channel, peer, b[HEADER..].to_vec()));
        }
        let key = (channel, peer, message);
        if !self.pending.contains_key(&key) {
            if self.pending.len() >= 64
                || self
                    .pending
                    .keys()
                    .filter(|(c, p, _)| *c == channel && *p == peer)
                    .count()
                    >= 4
            {
                return None;
            }
            self.pending.insert(
                key,
                Pending {
                    created: Instant::now(),
                    data: vec![0; total],
                    parts: 0,
                    count,
                },
            );
        }
        let entry = self.pending.get_mut(&key)?;
        if entry.data.len() != total || entry.count != count {
            return None;
        }
        entry.data[offset..offset + length].copy_from_slice(&b[HEADER..]);
        entry.parts |= 1u128 << part;
        if entry.parts == ((1u128 << count) - 1) {
            return Some((channel, peer, self.pending.remove(&key)?.data));
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries_reordering_and_malformed_frames() {
        for size in [0, 1, 999, 1000, 1001, 1400, 65507] {
            let data = vec![42; size];
            let mut a = Assembler::default();
            let mut result = None;
            for b in frames(1, 123, 99, &data).into_iter().rev() {
                if let Some(v) = a.push(&b) {
                    result = Some(v);
                }
            }
            assert_eq!(result, Some((1, 123, data)));
        }
        let mut a = Assembler::default();
        for n in 0..100 {
            assert!(a.push(&vec![255; n]).is_none());
        }
        assert!(frames(0, 1, 1, &vec![0; 65508]).is_empty());
        for id in 0..1000 {
            a.push(&frames(0, id, id as u32, &vec![1; 65507])[0]);
        }
        assert_eq!(a.pending.len(), 64);
    }
}

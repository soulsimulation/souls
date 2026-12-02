//! The packing inside a stream part (Engine v2 V1, #2710): a small LZ77 written out here, so the same code packs in
//! the world and unpacks in the WASM library, and `replica` gains no dependency. Fact 8 of the V lane's notes:
//! compression is inside the file, because a trained dictionary cannot travel over HTTP to every browser.
//!
//! Format: `varint(raw length)`, then sequences of `varint(literal count)`, the literals, and `varint(match length −
//! 3)` with `varint(offset)` after it; a match code of 0 ends the stream. Lengths and offsets are checked against what
//! is written, and the raw length against [`MOST`], before anything is reserved.

use crate::effects::Refusal;

/// The most bytes a packed part may unpack to.
pub const MOST: usize = 64 << 20;
const MIN_MATCH: usize = 4;
const WINDOW: usize = 1 << 16;
const TABLE_BITS: u32 = 14;

fn refuse<T>(detail: &str) -> Result<T, Refusal> {
    Err(Refusal {
        name: "stream-packing",
        detail: detail.into(),
    })
}

fn put(out: &mut Vec<u8>, mut n: usize) {
    while n >= 0x80 {
        out.push((n as u8) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn get(bytes: &[u8], at: &mut usize) -> Result<usize, Refusal> {
    let mut n: usize = 0;
    for shift in (0..usize::BITS).step_by(7) {
        let Some(&b) = bytes.get(*at) else {
            return refuse("a length runs past the end");
        };
        *at += 1;
        let part = usize::from(b & 0x7f);
        if (part << shift) >> shift != part {
            return refuse("a length is too large");
        }
        n |= part << shift;
        if b & 0x80 == 0 {
            return Ok(n);
        }
    }
    refuse("a length is too long")
}

fn key(b: &[u8]) -> usize {
    let v = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    (v.wrapping_mul(0x9E37_79B1) >> (32 - TABLE_BITS)) as usize
}

/// The bytes `put` writes for `n`.
fn put_len(n: usize) -> usize {
    let bits = (usize::BITS - n.leading_zeros()).max(1) as usize;
    bits.div_ceil(7)
}

/// Every earlier position with `raw[i..]`'s key, nearest first, as a hash chain over the window.
struct Chains {
    head: Vec<usize>,
    prev: Vec<usize>,
}

impl Chains {
    /// For an input of `len` bytes: positions are below `len`, so `prev` needs no more slots than that.
    fn new(len: usize) -> Chains {
        Chains {
            head: vec![usize::MAX; 1 << TABLE_BITS],
            prev: vec![usize::MAX; len.min(WINDOW)],
        }
    }

    /// Notes position `i` (which has at least [`MIN_MATCH`] bytes after it).
    fn insert(&mut self, raw: &[u8], i: usize) {
        let k = key(&raw[i..]);
        self.prev[i % WINDOW] = self.head[k];
        self.head[k] = i;
    }

    /// The best match for position `i` among at most [`DEPTH`] earlier positions with its key, inside the window:
    /// `(length, offset)`, the longest, the nearest of equal length, and only one that saves bytes over literals.
    fn best(&self, raw: &[u8], i: usize) -> Option<(usize, usize)> {
        let mut cand = self.head[key(&raw[i..])];
        let mut found: Option<(usize, usize)> = None;
        for _ in 0..DEPTH {
            if cand == usize::MAX || i - cand > WINDOW {
                break;
            }
            let best_len = found.map_or(MIN_MATCH - 1, |(l, _)| l);
            if i + best_len < raw.len() && raw[cand + best_len] == raw[i + best_len] {
                let mut len = 0;
                while i + len < raw.len() && raw[cand + len] == raw[i + len] {
                    len += 1;
                }
                // A match costs its length code, its offset and the next literal count; it must save something.
                if len > best_len && len > put_len(i - cand) + 1 {
                    found = Some((len, i - cand));
                }
            }
            let next = self.prev[cand % WINDOW];
            // A slot overwritten by a newer position (the chain left the window) ends the chain.
            if next != usize::MAX && next >= cand {
                break;
            }
            cand = next;
        }
        found
    }
}

/// How many earlier positions with the same key [`pack`] tries for each match.
const DEPTH: usize = 48;

/// Packs `raw`. The format is [`unpack`]'s and unchanged; the packer looks further for each match than it did
/// (a hash chain of every position, not only where a match starts, and a one-position lazy step), so the same bytes
/// pack smaller and a reader that unpacks the old packing unpacks this one.
pub fn pack(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() / 2 + 16);
    put(&mut out, raw.len());
    let mut chains = Chains::new(raw.len());
    let (mut i, mut lit) = (0, 0);
    while i + MIN_MATCH <= raw.len() {
        let here = chains.best(raw, i);
        chains.insert(raw, i);
        let Some((mut len, mut offset)) = here else {
            i += 1;
            continue;
        };
        // Lazy: a longer match one position on wins over this one.
        if i + 1 + MIN_MATCH <= raw.len()
            && let Some((l, o)) = chains.best(raw, i + 1)
            && l > len + 1
        {
            chains.insert(raw, i + 1);
            i += 1;
            (len, offset) = (l, o);
        }
        put(&mut out, i - lit);
        out.extend_from_slice(&raw[lit..i]);
        put(&mut out, len - 3);
        put(&mut out, offset);
        let end = i + len;
        // Every position inside the match is noted too, so a later match can start anywhere in it.
        for j in i + 1..end.min(raw.len() + 1 - MIN_MATCH) {
            chains.insert(raw, j);
        }
        i = end;
        lit = i;
    }
    put(&mut out, raw.len() - lit);
    out.extend_from_slice(&raw[lit..]);
    put(&mut out, 0);
    out
}

/// Unpacks what [`pack`] wrote, or refuses it by name.
pub fn unpack(packed: &[u8]) -> Result<Vec<u8>, Refusal> {
    let mut at = 0;
    let size = get(packed, &mut at)?;
    if size > MOST {
        return refuse("the unpacked size is over the most");
    }
    let mut out = Vec::with_capacity(size.min(packed.len().saturating_mul(16)));
    loop {
        let n = get(packed, &mut at)?;
        let end = at.checked_add(n).filter(|e| *e <= packed.len());
        let Some(end) = end.filter(|_| out.len() + n <= size) else {
            return refuse("literals run past the end");
        };
        out.extend_from_slice(&packed[at..end]);
        at = end;
        let code = get(packed, &mut at)?;
        if code == 0 {
            break;
        }
        let len = code + 3;
        let offset = get(packed, &mut at)?;
        if offset == 0 || offset > out.len() || out.len() + len > size {
            return refuse("a match points outside what is written");
        }
        let from = out.len() - offset;
        for j in 0..len {
            let b = out[from + j];
            out.push(b);
        }
    }
    if at != packed.len() || out.len() != size {
        return refuse("the packed bytes do not end where they say");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{pack, unpack};

    #[test]
    fn round_trips_and_refuses_damage() {
        let mut big = Vec::new();
        for i in 0..5000u32 {
            big.extend_from_slice(&(i % 37).to_le_bytes());
            big.extend_from_slice(b"aaaaaaaaab");
        }
        for raw in [&b""[..], b"a", b"abcd", b"abcabcabcabcabcabc", &big] {
            let p = pack(raw);
            assert_eq!(unpack(&p).expect("unpacks"), raw);
        }
        assert!(pack(&big).len() < big.len() / 4);
        let p = pack(&big);
        for cut in [0, 1, p.len() / 2, p.len() - 1] {
            assert!(unpack(&p[..cut]).is_err(), "a cut at {cut} is refused");
        }
        assert!(unpack(&[0xff, 0xff, 0xff, 0xff, 0x7f]).is_err());
    }

    /// The packer before the chains (2 Dec 2026), kept as the reference: one candidate per key, positions inside
    /// a match never noted.
    fn greedy(raw: &[u8]) -> Vec<u8> {
        use super::{MIN_MATCH, TABLE_BITS, WINDOW, key, put};
        let mut out = Vec::new();
        put(&mut out, raw.len());
        let mut table = vec![usize::MAX; 1 << TABLE_BITS];
        let (mut i, mut lit) = (0, 0);
        while i + MIN_MATCH <= raw.len() {
            let k = key(&raw[i..]);
            let cand = table[k];
            table[k] = i;
            if cand != usize::MAX
                && i - cand <= WINDOW
                && raw[cand..cand + MIN_MATCH] == raw[i..i + MIN_MATCH]
            {
                let mut len = MIN_MATCH;
                while i + len < raw.len() && raw[cand + len] == raw[i + len] {
                    len += 1;
                }
                put(&mut out, i - lit);
                out.extend_from_slice(&raw[lit..i]);
                put(&mut out, len - 3);
                put(&mut out, i - cand);
                i += len;
                lit = i;
            } else {
                i += 1;
            }
        }
        put(&mut out, raw.len() - lit);
        out.extend_from_slice(&raw[lit..]);
        put(&mut out, 0);
        out
    }

    /// Bytes shaped like a stream part's effects: records that repeat ids and keys with small changing numbers.
    fn records(n: u32, seed: u64) -> Vec<u8> {
        let mut s = seed;
        let mut next = move || {
            s = s
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (s >> 33) as u32
        };
        let mut raw = Vec::new();
        for i in 0..n {
            raw.extend_from_slice(&[0xa7, 0x01, 0x82, 0x50]);
            raw.extend_from_slice(&[0x61; 16]);
            raw.extend_from_slice(&(i % 97).to_be_bytes());
            raw.extend_from_slice(&[0x02, 0x1a]);
            raw.extend_from_slice(&next().to_be_bytes());
            raw.extend_from_slice(&[0x05, 0x83, 0x1a]);
            raw.extend_from_slice(&(next() % 4096).to_be_bytes());
            raw.extend_from_slice(b"souls:form-move");
        }
        raw
    }

    #[test]
    fn packs_smaller_than_the_old_packer_in_the_same_format() {
        let mut noise = Vec::new();
        let mut s = 7u64;
        for _ in 0..20_000 {
            s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            noise.push((s >> 56) as u8);
        }
        let long = records(30_000, 3);
        for raw in [
            records(1, 1),
            records(500, 2),
            long.clone(),
            noise,
            vec![0; 100_000],
        ] {
            let new = pack(&raw);
            assert_eq!(unpack(&new).expect("unpacks"), raw);
            assert_eq!(unpack(&greedy(&raw)).expect("old unpacks"), raw);
            let old = greedy(&raw).len();
            assert!(new.len() <= old + old / 50 + 8, "{} > {old}", new.len());
        }
        let (new, old) = (pack(&long).len(), greedy(&long).len());
        assert!(new < old, "smaller on records: {new} against {old}");
    }
}

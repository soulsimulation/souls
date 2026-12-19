//! A cells row (#8380): in a list of rows ([`super::Op::Rows`], [`crate::effects::Change::Rows`], the public
//! stream's field rows), a row that carries only the cells of a grid that changed, as the amount added to each.
//!
//! A land edit changes a few hundred of a terrain tile's 4,225 heights and none of its classes; written whole, each
//! changed tile was 21 KB in the edit's intent, 21 KB in its effect and twice more in the stream.
//!
//! **The row** is a map in a row's place, with exactly these keys (a row that is an array is a whole row, whatever
//! it holds):
//!
//! ```text
//! {0: "souls:cells", 1: k0, 2: k1, 3: at, 4: cols, 5: x, 6: y, 7: w, 8: h, 9: bytes, 10: was}
//! ```
//!
//! - `k0`, `k1`: the first two values of the row it changes. The row must be there.
//! - `at`: which value of that row, 2 or more and inside the row. That value is a byte string of `4 × cols × n`
//!   bytes for a whole `n` of at least 1: a grid `cols` wide and `n` high of little-endian signed 32-bit numbers.
//! - `x`, `y`, `w`, `h`: the box that holds every changed cell; `w ≥ 1`, `h ≥ 1`, `x + w ≤ cols`, `y + h ≤ n`.
//! - `bytes`: exactly `w × h` numbers, row by row, nothing left over. With `D(i, j)` the amount added to the cell
//!   at column `i` and row `j` of the box (0 outside it), each number is `D(i, j) − D(i−1, j) − D(i, j−1) +
//!   D(i−1, j−1)`, written zigzag (`(n << 1) ^ (n >> 31)`) as a varint of at most 5 bytes, low 7 bits first.
//! - `was`: the first 8 bytes of SHA-256 of the byte string before the change.
//!
//! **Applied only on the bytes it was made on:** when `was` does not match it is refused [`BASIS`], so an amount is
//! never added to a grid nobody checked it against, and never added twice. Any bound above, an unknown key, or a
//! sum that leaves 32 bits at any step is refused too ([`MALFORMED`], [`RANGE`]); nothing is written.
//!
//! **Written** ([`write`]) for a row that differs from the one before it in exactly one byte-string value of
//! unchanged length, a multiple of 4, when every amount fits and the cells row is smaller than the whole row; the
//! grid is as wide as the square root of its count of numbers when that is whole, else one row. Whether a world
//! writes cells rows at all is a switch ([`writing`]), off unless turned on: every reader must read them first.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::encode::{Name, Value, encode};
use crate::ids::sha256;

/// The text under key 0 that marks a cells row: a name, as every text in a part is (`text-not-a-name` otherwise).
pub const MARK: &str = "souls:cells";
/// The grid is not the bytes the cells row was made on.
pub const BASIS: &str = "rows-basis-differs";
/// A cells row whose keys, bounds or numbers are not as the module's notes say.
pub const MALFORMED: &str = "rows-cells-malformed";
/// An amount, or a cell with its amount added, does not fit 32 bits.
pub const RANGE: &str = "rows-cells-range";

/// The environment variable that turns the writing of cells rows on for a process, when it is [`WRITE_ON`].
pub const WRITE_ENV: &str = "SOULS_CELLS_ROWS";
/// The value of [`WRITE_ENV`] that turns writing on.
pub const WRITE_ON: &str = "write";

/// Whether this process writes cells rows: only when [`WRITE_ENV`] is [`WRITE_ON`], read once. Off otherwise, so a
/// world writes whole rows until it is started with the switch, once every page and client that reads its stream
/// reads cells rows. Reading never depends on it.
pub fn writing() -> bool {
    static WRITING: OnceLock<bool> = OnceLock::new();
    *WRITING.get_or_init(|| std::env::var(WRITE_ENV).is_ok_and(|v| v == WRITE_ON))
}

/// Whether `v`, in a row's place, is not a whole row but a map: a cells row, or refused as one.
pub fn in_place(v: &Value) -> bool {
    matches!(v, Value::Map(_))
}

struct Cells<'a> {
    key: [&'a Value; 2],
    at: usize,
    cols: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    bytes: &'a [u8],
    was: &'a [u8],
}

fn read(v: &Value) -> Result<Cells<'_>, &'static str> {
    let Value::Map(m) = v else {
        return Err(MALFORMED);
    };
    // Exactly keys 0 to 10.
    if m.len() != 11 || m.keys().any(|k| *k > 10) {
        return Err(MALFORMED);
    }
    if !matches!(&m[&0], Value::Text(t) if t.as_str() == MARK) {
        return Err(MALFORMED);
    }
    let n = |k: u64| match &m[&k] {
        Value::Uint(n) => usize::try_from(*n).map_err(|_| MALFORMED),
        _ => Err(MALFORMED),
    };
    let (Value::Bytes(bytes), Value::Bytes(was)) = (&m[&9], &m[&10]) else {
        return Err(MALFORMED);
    };
    let c = Cells {
        key: [&m[&1], &m[&2]],
        at: n(3)?,
        cols: n(4)?,
        x: n(5)?,
        y: n(6)?,
        w: n(7)?,
        h: n(8)?,
        bytes,
        was,
    };
    if c.at < 2 || c.cols == 0 || c.w == 0 || c.h == 0 || was.len() != 8 {
        return Err(MALFORMED);
    }
    Ok(c)
}

/// The first two values of the row a cells row changes, or [`MALFORMED`].
pub fn key(v: &Value) -> Result<[&Value; 2], &'static str> {
    read(v).map(|c| c.key)
}

/// One number of a cells row's bytes at `*at`: a varint of at most 5 bytes that fits 32 bits, zigzag.
fn number(bytes: &[u8], at: &mut usize) -> Result<i64, &'static str> {
    let mut z: u64 = 0;
    for i in 0..5 {
        let b = *bytes.get(*at).ok_or(MALFORMED)?;
        *at += 1;
        z |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            let z = u32::try_from(z).map_err(|_| MALFORMED)?;
            return Ok(i64::from((z >> 1) as i32 ^ -((z & 1) as i32)));
        }
    }
    Err(MALFORMED)
}

fn put(out: &mut Vec<u8>, n: i32) {
    let mut z = ((n << 1) ^ (n >> 31)) as u32;
    while z >= 0x80 {
        out.push((z as u8) | 0x80);
        z >>= 7;
    }
    out.push(z as u8);
}

fn cell(grid: &[u8], i: usize) -> i32 {
    i32::from_le_bytes([
        grid[4 * i],
        grid[4 * i + 1],
        grid[4 * i + 2],
        grid[4 * i + 3],
    ])
}

/// `row` with the cells row `cells` applied to it, or why not, by name; `row` is the whole row `cells` names.
pub fn apply(row: &[Value], cells: &Value) -> Result<Vec<Value>, &'static str> {
    let c = read(cells)?;
    let Some(Value::Bytes(grid)) = row.get(c.at) else {
        return Err(MALFORMED);
    };
    let count = grid.len() / 4;
    if grid.len() % 4 != 0 || count == 0 || count % c.cols != 0 {
        return Err(MALFORMED);
    }
    let n = count / c.cols;
    let inside =
        |from: usize, len: usize, most: usize| from.checked_add(len).is_some_and(|end| end <= most);
    if !inside(c.x, c.w, c.cols) || !inside(c.y, c.h, n) {
        return Err(MALFORMED);
    }
    if sha256(grid)[..8] != *c.was {
        return Err(BASIS);
    }
    let mut out = grid.clone();
    let mut at = 0;
    // The amounts of the row above, and of the cell to the left and above-left.
    let mut above = vec![0i64; c.w];
    for j in 0..c.h {
        let (mut left, mut up_left) = (0i64, 0i64);
        for (i, up_slot) in above.iter_mut().enumerate() {
            let up = *up_slot;
            let amount = number(c.bytes, &mut at)? + left + up - up_left;
            let amount = i32::try_from(amount).map_err(|_| RANGE)?;
            let k = (c.y + j) * c.cols + c.x + i;
            let to = cell(grid, k).checked_add(amount).ok_or(RANGE)?;
            out[4 * k..4 * k + 4].copy_from_slice(&to.to_le_bytes());
            up_left = up;
            *up_slot = i64::from(amount);
            left = i64::from(amount);
        }
    }
    if at != c.bytes.len() {
        return Err(MALFORMED);
    }
    let mut to = row.to_vec();
    to[c.at] = Value::Bytes(out);
    Ok(to)
}

/// The cells row that turns the whole row `was` into `now`, when there is one and it is smaller than `now` (the
/// module's notes say when); `None` otherwise, and the row is then written whole.
pub fn write(was: &[Value], now: &[Value]) -> Option<Value> {
    if was.len() != now.len() || was.len() < 3 || was[..2] != now[..2] {
        return None;
    }
    let mut differ = (2..was.len()).filter(|i| was[*i] != now[*i]);
    let (Some(at), None) = (differ.next(), differ.next()) else {
        return None;
    };
    let (Value::Bytes(a), Value::Bytes(b)) = (&was[at], &now[at]) else {
        return None;
    };
    let count = a.len() / 4;
    if a.len() != b.len() || a.len() % 4 != 0 || count == 0 {
        return None;
    }
    let root = count.isqrt();
    let cols = if root * root == count { root } else { count };
    let n = count / cols;
    // The amount added to each cell, and the box round those that are not 0.
    let mut amounts = Vec::with_capacity(count);
    let (mut x0, mut x1, mut y0, mut y1) = (cols, 0, n, 0);
    for k in 0..count {
        let d = i64::from(cell(b, k)) - i64::from(cell(a, k));
        i32::try_from(d).ok()?;
        if d != 0 {
            let (i, j) = (k % cols, k / cols);
            (x0, x1, y0, y1) = (x0.min(i), x1.max(i), y0.min(j), y1.max(j));
        }
        amounts.push(d);
    }
    if x0 > x1 {
        return None;
    }
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let d = |i: usize, j: usize| amounts[(y0 + j) * cols + x0 + i];
    let mut bytes = Vec::with_capacity(w * h + 16);
    for j in 0..h {
        for i in 0..w {
            let left = if i > 0 { d(i - 1, j) } else { 0 };
            let up = if j > 0 { d(i, j - 1) } else { 0 };
            let up_left = if i > 0 && j > 0 { d(i - 1, j - 1) } else { 0 };
            put(
                &mut bytes,
                i32::try_from(d(i, j) - left - up + up_left).ok()?,
            );
        }
    }
    let uint = |n: usize| Value::Uint(n as u64);
    let cells = Value::Map(BTreeMap::from([
        (0, Value::Text(Name::new(MARK)?)),
        (1, was[0].clone()),
        (2, was[1].clone()),
        (3, uint(at)),
        (4, uint(cols)),
        (5, uint(x0)),
        (6, uint(y0)),
        (7, uint(w)),
        (8, uint(h)),
        (9, Value::Bytes(bytes)),
        (10, Value::Bytes(sha256(a)[..8].to_vec())),
    ]));
    let whole = encode(&Value::Array(now.to_vec())).ok()?.len();
    (encode(&cells).ok()?.len() < whole).then_some(cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: usize = 65;

    fn grid(f: impl Fn(usize, usize) -> i32) -> Vec<u8> {
        let mut out = Vec::with_capacity(SIDE * SIDE * 4);
        for j in 0..SIDE {
            for i in 0..SIDE {
                out.extend_from_slice(&f(i, j).to_le_bytes());
            }
        }
        out
    }

    /// A tile's row: `[tx, tz, heights, classes]`.
    fn tile(heights: Vec<u8>) -> Vec<Value> {
        vec![
            Value::Uint(3),
            Value::Nint(1),
            Value::Bytes(heights),
            Value::Bytes(vec![7; 64 * 64]),
        ]
    }

    /// Rough ground: no two neighbours alike.
    fn rough(i: usize, j: usize) -> i32 {
        ((i * 7919 + j * 104_729) % 2_000) as i32 - 1_000
    }

    /// A hill of `h` mm, `r` cells in radius, round (`cx`, `cz`).
    fn hill(cx: i32, cz: i32, r: i32, h: i32) -> impl Fn(usize, usize) -> i32 {
        move |i, j| {
            let d2 = (i as i32 - cx).pow(2) + (j as i32 - cz).pow(2);
            if d2 >= r * r {
                0
            } else {
                h * (r * r - d2) / (r * r)
            }
        }
    }

    fn with(c: &Value, k: u64, v: Value) -> Value {
        let Value::Map(mut m) = c.clone() else {
            unreachable!()
        };
        m.insert(k, v);
        Value::Map(m)
    }

    #[test]
    fn a_hill_a_pond_and_noise_on_a_tile_give_back_the_exact_new_tile_and_the_undo_the_old() {
        let old = tile(grid(rough));
        let bump = hill(20, 30, 18, 6_000);
        let pond = hill(50, 10, 4, -1_200);
        let cases: [(&str, Vec<u8>, bool); 3] = [
            ("a hill", grid(|i, j| rough(i, j) + bump(i, j)), true),
            ("a pond", grid(|i, j| rough(i, j) + pond(i, j)), true),
            // Every cell changed by an unrelated amount: a cells row may not be smaller, and is then not written.
            (
                "noise",
                grid(|i, j| rough(i, j) + ((i * 7919 + j * 104_729) % 90_000) as i32 * 20_000),
                false,
            ),
        ];
        for (what, heights, small) in cases {
            let new = tile(heights);
            let whole = encode(&Value::Array(new.clone())).unwrap().len();
            match write(&old, &new) {
                Some(c) => {
                    let size = encode(&c).unwrap().len();
                    println!("{what}: a cells row of {size} bytes for a row of {whole}");
                    assert!(size < whole, "{what}: written only when smaller");
                    assert_eq!(apply(&old, &c).unwrap(), new, "{what}: the exact new tile");
                    // The undo's row: made the other way, on the new tile.
                    let back = write(&new, &old).expect("the undo's cells row");
                    assert_eq!(apply(&new, &back).unwrap(), old, "{what}: the old tile");
                }
                None => assert!(!small, "{what}: a cells row is written"),
            }
        }
        let c = write(&old, &tile(grid(|i, j| rough(i, j) + pond(i, j)))).unwrap();
        assert!(
            encode(&c).unwrap().len() < 400,
            "a pond of 4 cells in radius is a few hundred bytes"
        );
    }

    #[test]
    fn a_cells_row_is_not_written_where_it_does_not_fit() {
        let old = tile(grid(rough));
        // Nothing changed; classes changed too; another length; an amount past 32 bits.
        assert_eq!(write(&old, &old), None);
        let mut both = tile(grid(|i, j| rough(i, j) + 1));
        both[3] = Value::Bytes(vec![8; 64 * 64]);
        assert_eq!(write(&old, &both), None, "two values differ");
        assert_eq!(
            write(&old, &tile(vec![0; 16])),
            None,
            "the grid's size changed"
        );
        let low = tile(grid(|_, _| i32::MIN));
        let high = tile(grid(|_, _| i32::MAX));
        assert_eq!(write(&low, &high), None, "an amount that leaves 32 bits");
        // A grid whose count of numbers is no square is one row wide by its count.
        let (a, b) = (vec![0u8; 4 * 6], {
            let mut b = vec![0u8; 4 * 6];
            b[8] = 5;
            b
        });
        let row = |g: Vec<u8>| {
            vec![
                Value::Uint(0),
                Value::Uint(0),
                Value::Bytes(g),
                Value::Bytes(vec![1; 64]),
            ]
        };
        let c = write(&row(a.clone()), &row(b.clone())).expect("a cells row");
        let Value::Map(m) = &c else { unreachable!() };
        assert_eq!(
            (&m[&4], &m[&5], &m[&7], &m[&8]),
            (
                &Value::Uint(6),
                &Value::Uint(2),
                &Value::Uint(1),
                &Value::Uint(1)
            )
        );
        assert_eq!(apply(&row(a), &c).unwrap(), row(b));
    }

    #[test]
    fn a_cells_row_applied_twice_or_on_other_bytes_is_refused_by_name() {
        let old = tile(grid(rough));
        let bump = hill(20, 30, 10, 3_000);
        let new = tile(grid(|i, j| rough(i, j) + bump(i, j)));
        let c = write(&old, &new).unwrap();
        let once = apply(&old, &c).unwrap();
        assert_eq!(once, new);
        assert_eq!(
            apply(&once, &c),
            Err(BASIS),
            "an amount is never added twice"
        );
        let other = tile(grid(|i, j| rough(i, j) + 1));
        assert_eq!(
            apply(&other, &c),
            Err(BASIS),
            "nor on a grid it was not made on"
        );
    }

    #[test]
    fn each_malformed_cells_row_is_refused_by_name_and_nothing_is_written() {
        let old = tile(grid(rough));
        let bump = hill(20, 30, 10, 3_000);
        let good = write(&old, &tile(grid(|i, j| rough(i, j) + bump(i, j)))).unwrap();
        let Value::Map(m) = &good else { unreachable!() };
        let Value::Bytes(bytes) = &m[&9] else {
            unreachable!()
        };
        let uint = Value::Uint;
        let mut short = bytes.clone();
        short.pop();
        let mut long = bytes.clone();
        long.push(0);
        let mut unknown = m.clone();
        unknown.insert(11, uint(0));
        let mut missing = m.clone();
        missing.remove(&10);
        let cases: Vec<(&str, Value, &str)> = vec![
            ("an unknown key", Value::Map(unknown), MALFORMED),
            ("a key left out", Value::Map(missing), MALFORMED),
            (
                "another mark",
                with(&good, 0, Value::Text(Name::new("souls:cell").unwrap())),
                MALFORMED,
            ),
            ("the keys' values", with(&good, 3, uint(1)), MALFORMED),
            (
                "a value that is no grid",
                with(&good, 3, uint(0)),
                MALFORMED,
            ),
            (
                "a value outside the row",
                with(&good, 3, uint(9)),
                MALFORMED,
            ),
            (
                "classes are no grid of 4-byte numbers that wide",
                with(&good, 4, uint(7)),
                MALFORMED,
            ),
            ("no columns", with(&good, 4, uint(0)), MALFORMED),
            (
                "a box past the right edge",
                with(&good, 5, uint(SIDE as u64)),
                MALFORMED,
            ),
            (
                "a box past the bottom",
                with(&good, 6, uint(SIDE as u64)),
                MALFORMED,
            ),
            (
                "a box whose end overflows",
                with(&good, 5, uint(u64::MAX)),
                MALFORMED,
            ),
            ("an empty box", with(&good, 7, uint(0)), MALFORMED),
            (
                "too few numbers",
                with(&good, 9, Value::Bytes(short)),
                MALFORMED,
            ),
            (
                "bytes left over",
                with(&good, 9, Value::Bytes(long)),
                MALFORMED,
            ),
            (
                "a number of six bytes",
                with(&good, 9, Value::Bytes(vec![0x80; 6])),
                MALFORMED,
            ),
            (
                "a number past 32 bits",
                with(&good, 9, Value::Bytes(vec![0xff, 0xff, 0xff, 0xff, 0x1f])),
                MALFORMED,
            ),
            (
                "a short digest",
                with(&good, 10, Value::Bytes(vec![0; 7])),
                MALFORMED,
            ),
            (
                "an array in the map's place",
                Value::Array(vec![]),
                MALFORMED,
            ),
        ];
        for (what, c, name) in cases {
            assert_eq!(apply(&old, &c), Err(name), "{what}");
        }
        // A sum that leaves 32 bits: the amounts, then a cell with its amount.
        let flat = |v: i32| {
            vec![
                Value::Uint(0),
                Value::Uint(0),
                Value::Bytes(v.to_le_bytes().to_vec()),
                Value::Bytes(vec![1; 64]),
            ]
        };
        let c = write(&flat(0), &flat(1)).unwrap_or_else(|| {
            // One number is not smaller than its row: made by hand.
            let mut bytes = Vec::new();
            put(&mut bytes, 1);
            Value::Map(BTreeMap::from([
                (0, Value::Text(Name::new(MARK).unwrap())),
                (1, uint(0)),
                (2, uint(0)),
                (3, uint(2)),
                (4, uint(1)),
                (5, uint(0)),
                (6, uint(0)),
                (7, uint(1)),
                (8, uint(1)),
                (9, Value::Bytes(bytes)),
                (10, Value::Bytes(sha256(&0i32.to_le_bytes())[..8].to_vec())),
            ]))
        });
        assert_eq!(apply(&flat(0), &c).unwrap(), flat(1));
        let at_most = with(
            &c,
            10,
            Value::Bytes(sha256(&i32::MAX.to_le_bytes())[..8].to_vec()),
        );
        assert_eq!(
            apply(&flat(i32::MAX), &at_most),
            Err(RANGE),
            "a cell past 32 bits"
        );
        // Two numbers whose sum is past 32 bits: the second amount is the first plus its own number.
        let two = vec![
            Value::Uint(0),
            Value::Uint(0),
            Value::Bytes(vec![0; 8]),
            Value::Bytes(vec![1; 64]),
        ];
        let mut bytes = Vec::new();
        put(&mut bytes, i32::MAX);
        put(&mut bytes, i32::MAX);
        let sum = Value::Map(BTreeMap::from([
            (0, Value::Text(Name::new(MARK).unwrap())),
            (1, uint(0)),
            (2, uint(0)),
            (3, uint(2)),
            (4, uint(2)),
            (5, uint(0)),
            (6, uint(0)),
            (7, uint(2)),
            (8, uint(1)),
            (9, Value::Bytes(bytes)),
            (10, Value::Bytes(sha256(&[0; 8])[..8].to_vec())),
        ]));
        assert_eq!(apply(&two, &sum), Err(RANGE), "an amount past 32 bits");
    }

    /// A field of three tiles, keys (0, 0), (1, 0), (2, 0).
    fn field(f: impl Fn(u64, usize, usize) -> i32) -> Value {
        Value::Array(
            (0..3u64)
                .map(|k| {
                    Value::Array(vec![
                        Value::Uint(k),
                        Value::Uint(0),
                        Value::Bytes(grid(|i, j| f(k, i, j))),
                        Value::Bytes(vec![7; 64 * 64]),
                    ])
                })
                .collect(),
        )
    }

    #[test]
    fn lists_of_rows_read_cells_rows_and_write_them_only_when_asked() {
        use crate::edit::{ROWS_SHAPE, changed_rows_as, rows_merged, rows_replaced};
        let bump = hill(64, 30, 20, 4_000);
        let now = field(|_, i, j| rough(i, j));
        // A hill across the line between tiles 0 and 1; tile 2 untouched.
        let to = field(|k, i, j| {
            rough(i, j)
                + match k {
                    0 => bump(i, j),
                    1 => bump(i + 64, j),
                    _ => 0,
                }
        });
        let whole = changed_rows_as(&now, &to, false).unwrap();
        assert!(
            whole.len() == 2 && whole.iter().all(|r| matches!(r, Value::Array(_))),
            "not asked: whole rows, as before"
        );
        let cells = changed_rows_as(&now, &to, true).unwrap();
        assert!(
            cells.len() == 2 && cells.iter().all(in_place),
            "asked: cells rows"
        );
        let size = |rows: &[Value]| encode(&Value::Array(rows.to_vec())).unwrap().len();
        println!(
            "two tiles of a hill: whole rows {} bytes, cells rows {} bytes",
            size(&whole),
            size(&cells)
        );
        assert!(size(&cells) * 10 < size(&whole));
        for rows in [&whole, &cells] {
            assert_eq!(rows_replaced(Some(&now), rows).as_ref(), Ok(&to));
            assert_eq!(rows_merged(Some(&now), rows).as_ref(), Ok(&to));
        }
        // Applied twice: whole rows leave the same field; cells rows are refused, never added again.
        assert_eq!(rows_replaced(Some(&to), &whole).as_ref(), Ok(&to));
        assert_eq!(rows_replaced(Some(&to), &cells), Err(BASIS));
        assert_eq!(rows_merged(Some(&to), &cells), Err(BASIS));
        // A cells row names a row that is there; it is never added.
        let two = Value::Array(match &now {
            Value::Array(rows) => rows[1..].to_vec(),
            _ => unreachable!(),
        });
        assert_eq!(rows_replaced(Some(&two), &cells), Err(ROWS_SHAPE));
        assert_eq!(rows_merged(Some(&two), &cells), Err(ROWS_SHAPE));
        // A key once in a list that holds a cells row, whichever comes first.
        let Value::Array(rows) = &to else {
            unreachable!()
        };
        for twice in [
            vec![cells[0].clone(), cells[0].clone()],
            vec![cells[0].clone(), rows[0].clone()],
            vec![rows[0].clone(), cells[0].clone()],
        ] {
            assert_eq!(rows_merged(Some(&now), &twice), Err(MALFORMED));
            assert_eq!(rows_replaced(Some(&now), &twice), Err(MALFORMED));
        }
        // Whole rows alone may still name a key twice; the last stands, as before.
        assert_eq!(
            rows_merged(Some(&now), &[rows[0].clone(), rows[0].clone()]),
            rows_merged(Some(&now), &[rows[0].clone()])
        );
        // The second cells row is applied to the field as the first left it: one bad row refuses the whole list.
        let bad = with(&cells[1], 10, Value::Bytes(vec![0; 8]));
        assert_eq!(
            rows_replaced(Some(&now), &[cells[0].clone(), bad]),
            Err(BASIS)
        );
    }

    #[test]
    fn an_array_shaped_like_a_cells_row_is_a_whole_row() {
        use crate::edit::{ROWS_SHAPE, rows_merged, rows_replaced};
        let now = field(|_, i, j| rough(i, j));
        let to = field(|k, i, j| rough(i, j) + i32::from(k == 0) * 50);
        let cells = crate::edit::changed_rows_as(&now, &to, true).unwrap();
        let Value::Map(m) = &cells[0] else {
            unreachable!()
        };
        // The same values in an array: a whole row whose first two values are "cells" and the first key.
        let shaped = Value::Array(m.values().cloned().collect());
        let Value::Array(rows) = &now else {
            unreachable!()
        };
        let mut added = rows.clone();
        added.push(shaped.clone());
        assert_eq!(
            rows_merged(Some(&now), std::slice::from_ref(&shaped)),
            Ok(Value::Array(added.clone())),
            "merged in as a row, the grid untouched"
        );
        assert_eq!(
            rows_replaced(Some(&now), std::slice::from_ref(&shaped)),
            Err(ROWS_SHAPE)
        );
        // In a field that holds it, it is replaced whole like any row.
        let held = Value::Array(added);
        assert_eq!(
            rows_replaced(Some(&held), std::slice::from_ref(&shaped)).as_ref(),
            Ok(&held)
        );
    }
}

//! Whose clients are away (#5378, T8 of #5269): the gateway tells the world when a Soul's client connects and when
//! its last one goes ([`PRESENCE`]), and tells it every Soul connected each time it connects to the world. The world
//! keeps, for each Soul, since when its client has been away ([`Away::since`]): a general fact of the world, read today
//! by group activities (a member away [`GONE_AFTER`] is taken out of its activities, `crate::engine::Engine::gone`).
//!
//! - **An ordinary logged input.** Each word the clock thread takes is recorded as `sim::recorder::Input::Presence`
//!   with the tick that took it, and [`Away::apply`] is the only way it changes the state, so a run fed back from its
//!   inputs gives the same result.
//! - **Unknown until told.** A world starts knowing nobody's presence, as after a restart: nothing is gone until the
//!   gateway's first whole word, which comes as it connects. A world no gateway tells (a test's, a tool's) never takes
//!   anyone out.
//! - **A gateway that goes** is taken as a whole word with nobody here: its Souls' clients cannot reach the world. Only
//!   the connection that sent the newest whole word speaks for the gateway; a word or an end on an older one (a
//!   gateway being replaced) is passed over.
//! - **Asked once.** A Soul away [`GONE_AFTER`] is given to the engine once. One that is the only holder of a part is
//!   asked again by the engine when its crew changes; one refused for a passing reason (its part on its way up) is
//!   asked again after [`AGAIN`].
//! - **Awake while one is due.** A world with a Soul due here does not go to sleep (at most [`GONE_AFTER`]): this
//!   state is not kept over a sleep or a restart, after which the gateway's next whole word starts the count again.

use std::collections::{BTreeMap, BTreeSet};

use replica::encode::{Value, decode, encode};
use replica::ids::{Id, Scope};
use replica::time::{MICROS_PER_SECOND, Micros};
use sim::recorder::Input;

pub use replica::activity::GONE_AFTER;

/// The key of the gateway's presence frame to the world: `{33: {1: [[grant, 1 here | 0 away], ...], 2: 1 whole | 0}}`,
/// the grant `soul-<scope hex>-<counter>` as the tokens file writes it (as `crate::answers::STATES`' rows).
pub const PRESENCE: u64 = 33;

/// How long after a Soul the engine could not free for a passing reason is asked again.
pub const AGAIN: Micros = 10 * MICROS_PER_SECOND;

/// A presence frame's rows (Soul, here) and whether it is whole; `None` when `bytes` is not one. A grant that is not a
/// Soul's is passed over.
pub fn read_frame(bytes: &[u8]) -> Option<(Vec<(Id, bool)>, bool)> {
    // A map of one entry under key 33: no other frame on the gateway's connection (an intent, an ask) is.
    if !bytes.starts_with(&[0xa1, 0x18, PRESENCE as u8]) {
        return None;
    }
    let Value::Map(m) = decode(bytes).ok()?.value else {
        return None;
    };
    let Some(Value::Map(p)) = m.get(&PRESENCE) else {
        return None;
    };
    let rows = match p.get(&1) {
        Some(Value::Array(rows)) => rows
            .iter()
            .filter_map(|r| match r {
                Value::Array(r) => match r.as_slice() {
                    [Value::Bytes(g), Value::Uint(h)] => Some((soul_of(g)?, *h == 1)),
                    _ => None,
                },
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    Some((rows, matches!(p.get(&2), Some(Value::Uint(1)))))
}

/// A presence frame ([`PRESENCE`]) of `rows` (grant text, here).
pub fn frame(rows: &[(String, bool)], whole: bool) -> Vec<u8> {
    let rows = rows
        .iter()
        .map(|(g, here)| {
            Value::Array(vec![
                Value::Bytes(g.as_bytes().to_vec()),
                Value::Uint(u64::from(*here)),
            ])
        })
        .collect();
    let p = BTreeMap::from([(1, Value::Array(rows)), (2, Value::Uint(u64::from(whole)))]);
    encode(&Value::Map(BTreeMap::from([(PRESENCE, Value::Map(p))]))).unwrap_or_default()
}

/// The Soul a grant's text names, `soul-<scope hex>-<counter>`.
fn soul_of(grant: &[u8]) -> Option<Id> {
    let text = std::str::from_utf8(grant).ok()?;
    let mut parts = text.split('-');
    let (kind, scope, counter) = (parts.next()?, parts.next()?, parts.next()?);
    if kind != "soul" || parts.next().is_some() || scope.len() != 32 {
        return None;
    }
    let mut s = [0u8; 16];
    for (i, b) in s.iter_mut().enumerate() {
        *b = u8::from_str_radix(scope.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Id::new(Scope(s), counter.parse().ok()?)
}

/// The world's word of whose clients are away.
#[derive(Debug)]
pub struct Away {
    /// How long a Soul is away before it is gone: [`GONE_AFTER`]; a test world shortens it.
    after: Micros,
    /// Whether a gateway has told the world every Soul connected since it started.
    known: bool,
    /// The gateway connection that sent the newest whole word.
    from: Option<u64>,
    /// The Souls whose clients are connected.
    here: BTreeSet<Id>,
    /// Since when each Soul known away has been away, µs of world time.
    since: BTreeMap<Id, Micros>,
    /// When each away Soul is next given to the engine, and the Soul.
    due: BTreeSet<(Micros, Id)>,
}

impl Default for Away {
    fn default() -> Away {
        Away::after(GONE_AFTER)
    }
}

impl Away {
    /// Nobody's presence known yet; a Soul away `after` is gone.
    pub fn after(after: Micros) -> Away {
        Away {
            after,
            known: false,
            from: None,
            here: BTreeSet::new(),
            since: BTreeMap::new(),
            due: BTreeSet::new(),
        }
    }

    /// A presence frame on gateway connection `conn`: the input to record and apply at the next tick, or `None` when
    /// it is a change from a connection that no longer speaks for the gateway.
    pub fn told(&mut self, conn: u64, rows: Vec<(Id, bool)>, whole: bool) -> Option<Input> {
        if whole {
            self.from = Some(conn);
        } else if self.from != Some(conn) {
            return None;
        }
        let (here, away): (Vec<_>, Vec<_>) = rows.into_iter().partition(|(_, h)| *h);
        Some(Input::Presence {
            here: here.into_iter().map(|r| r.0).collect(),
            away: away.into_iter().map(|r| r.0).collect(),
            whole,
        })
    }

    /// Gateway connection `conn` ended: when it spoke for the gateway, a whole word with nobody here.
    pub fn ended(&mut self, conn: u64) -> Option<Input> {
        if self.from != Some(conn) {
            return None;
        }
        self.from = None;
        Some(Input::Presence {
            here: Vec::new(),
            away: Vec::new(),
            whole: true,
        })
    }

    /// A gateway's whole word as it is recorded: its `away` names each Soul it makes away, every one of `embodied` (the
    /// world's Souls) and every Soul here before that it does not name here, so the recorded word is applied, replayed
    /// and restored alike without the world's Souls. Any other word is as it was.
    pub fn resolve(&self, input: Input, embodied: impl IntoIterator<Item = Id>) -> Input {
        let Input::Presence {
            here,
            away,
            whole: true,
        } = input
        else {
            return input;
        };
        let listed: BTreeSet<Id> = here.iter().copied().collect();
        let away: BTreeSet<Id> = away
            .into_iter()
            .chain(embodied)
            .chain(self.here.iter().copied())
            .filter(|s| !listed.contains(s))
            .collect();
        Input::Presence {
            here,
            away: away.into_iter().collect(),
            whole: true,
        }
    }

    /// Takes a recorded presence word ([`Away::resolve`]) at `now`. Any other input is passed over.
    pub fn apply(&mut self, input: &Input, now: Micros) {
        let Input::Presence { here, away, whole } = input else {
            return;
        };
        if *whole {
            self.known = true;
            let now_here: BTreeSet<Id> = here.iter().copied().collect();
            self.since.retain(|s, _| !now_here.contains(s));
            for s in away {
                self.left(*s, now);
            }
            self.here = now_here;
        } else {
            for s in here {
                self.since.remove(s);
                self.here.insert(*s);
            }
            for s in away {
                self.here.remove(s);
                self.left(*s, now);
            }
        }
        self.due.retain(|(_, s)| self.since.contains_key(s));
    }

    fn left(&mut self, soul: Id, now: Micros) {
        if let std::collections::btree_map::Entry::Vacant(e) = self.since.entry(soul) {
            e.insert(now);
            self.due.insert((now + self.after, soul));
        }
    }

    /// Since when `soul`'s client has been away, if the world knows it is.
    pub fn since(&self, soul: Id) -> Option<Micros> {
        self.since.get(&soul).copied()
    }

    /// The Souls away [`GONE_AFTER`] or more by `now` not yet given to the engine (or due again), with since when;
    /// each is taken off the due list. Nothing before the first whole word.
    pub fn gone(&mut self, now: Micros) -> Vec<(Id, Micros)> {
        if !self.known {
            return Vec::new();
        }
        let mut out = Vec::new();
        while let Some(&(at, soul)) = self.due.first() {
            if at > now {
                break;
            }
            self.due.pop_first();
            if let Some(&since) = self.since.get(&soul) {
                out.push((soul, since));
            }
        }
        out
    }

    /// `soul`, still away, could not be freed: asked again [`AGAIN`] after `now`.
    pub fn again(&mut self, soul: Id, now: Micros) {
        if self.since.contains_key(&soul) {
            self.due.insert((now + AGAIN, soul));
        }
    }

    /// What a checkpoint carries of it: `{1: 1 known | 0, 2: [Soul here, ...], 3: [[Soul, since µs], ...]}`. Which
    /// gateway connection speaks is not carried (a new start has none yet).
    pub fn to_value(&self) -> Value {
        let ids = |s: &mut dyn Iterator<Item = Id>| Value::Array(s.map(|i| i.to_value()).collect());
        let since = self
            .since
            .iter()
            .map(|(s, t)| {
                Value::Array(vec![
                    s.to_value(),
                    Value::Uint(u64::try_from(*t).unwrap_or(0)),
                ])
            })
            .collect();
        Value::Map(BTreeMap::from([
            (1, Value::Uint(u64::from(self.known))),
            (2, ids(&mut self.here.iter().copied())),
            (3, Value::Array(since)),
        ]))
    }

    /// Takes back what [`Away::to_value`] carried, each Soul away due again from its since; `None` when it does not
    /// read.
    pub fn carried(&mut self, v: &Value) -> Option<()> {
        let Value::Map(m) = v else { return None };
        let list = |k| match m.get(&k) {
            Some(Value::Array(a)) => Some(a.as_slice()),
            None => Some(&[][..]),
            _ => None,
        };
        let mut here = BTreeSet::new();
        for v in list(2)? {
            here.insert(replica::effects::read_id(v).ok()?);
        }
        let mut since = BTreeMap::new();
        for r in list(3)? {
            let Value::Array(r) = r else { return None };
            let [s, Value::Uint(t)] = r.as_slice() else {
                return None;
            };
            since.insert(
                replica::effects::read_id(s).ok()?,
                Micros::try_from(*t).ok()?,
            );
        }
        self.known = matches!(m.get(&1), Some(Value::Uint(1)));
        self.here = here;
        self.due = since.iter().map(|(s, t)| (t + self.after, *s)).collect();
        self.since = since;
        Some(())
    }

    /// The next time a Soul is due, for a clock that sleeps between ticks (O2).
    pub fn next_due(&self) -> Option<Micros> {
        self.known.then(|| self.due.first().map(|d| d.0)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u64) -> Id {
        Id::new(Scope([7; 16]), n).expect("an id")
    }

    fn grant(s: Id) -> String {
        format!(
            "soul-{}-{}",
            replica::encode::to_hex(&s.scope().0),
            s.counter()
        )
    }

    #[test]
    fn a_frame_reads_back_its_souls_and_a_creator_is_passed_over() {
        let (a, b) = (id(1), id(2));
        let f = frame(
            &[
                (grant(a), true),
                (grant(b), false),
                ("creator-00-1".into(), true),
            ],
            true,
        );
        assert_eq!(read_frame(&f), Some((vec![(a, true), (b, false)], true)));
        assert_eq!(read_frame(&encode(&Value::Uint(3)).unwrap()), None);
    }

    #[test]
    fn t8_a_soul_away_is_gone_after_two_minutes_once_and_back_is_never_gone() {
        let (a, b, c) = (id(1), id(2), id(3));
        let mut w = Away::default();
        // Before any whole word, nothing is gone, whatever is said.
        let i = w.told(1, vec![(a, false)], false);
        assert_eq!(i, None, "a change from a connection that never spoke whole");
        let i = w.told(1, vec![(a, true)], true).expect("a whole word");
        let i = w.resolve(i, [a, b, c]);
        w.apply(&i, 0);
        assert_eq!((w.since(a), w.since(b)), (None, Some(0)));
        assert!(w.gone(GONE_AFTER - 1).is_empty());
        assert_eq!(w.gone(GONE_AFTER), vec![(b, 0), (c, 0)]);
        assert!(w.gone(GONE_AFTER).is_empty(), "given once");
        // c could not be freed: asked again.
        w.again(c, GONE_AFTER);
        assert_eq!(w.gone(GONE_AFTER + AGAIN), vec![(c, 0)]);
        // a goes at 10 s and comes back before its two minutes: never gone.
        let i = w.told(1, vec![(a, false)], false).expect("a change");
        let i = w.resolve(i, [a, b, c]);
        w.apply(&i, 10_000_000);
        let i = w.told(1, vec![(a, true)], false).expect("a change");
        let i = w.resolve(i, [a, b, c]);
        w.apply(&i, 20_000_000);
        assert!(w.gone(10_000_000 + GONE_AFTER).is_empty());
        // The connection ends: everyone away from then.
        let i = w.ended(1).expect("the gateway's");
        let i = w.resolve(i, [a, b, c]);
        w.apply(&i, 30_000_000);
        assert_eq!(w.since(a), Some(30_000_000));
        assert_eq!(w.gone(30_000_000 + GONE_AFTER), vec![(a, 30_000_000)]);
        // A replaced gateway's end is passed over.
        let i = w.told(2, vec![(a, true)], true).expect("the new gateway");
        let i = w.resolve(i, [a, b, c]);
        w.apply(&i, 40_000_000);
        assert_eq!(w.ended(1), None);
        assert_eq!(w.since(a), None);
        // What a checkpoint carries reads back whole: the same Souls here, away since the same times.
        let mut back = Away::default();
        back.carried(&w.to_value()).expect("it reads");
        assert_eq!(back.to_value(), w.to_value());
        assert_eq!((back.since(a), back.since(b)), (None, Some(0)));
    }
}

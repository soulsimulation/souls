//! The creator's own edits the world still keeps for undo, as it tells them to the creator (#8862). The public event
//! index says nothing of what is in a closed container (`crate::history::events`), so a creator's list read from it has
//! a gap; the edits kept for undo are asked of the world itself, on the creator's signed-in connection
//! ([`super::wire::KEPT`]), and the answer goes to that asker alone: no log row, no view, no history object.
//!
//! - **An edit** is `{1: first, 2: at, 3: state, 4: turned, 5: [thing, ...], 6: more, 7: build, 8: step,
//!   9: by, 10: turned by}`: `first` the
//!   sequence of the first entry of its last write (the edit's, or its newest undo's or redo's), `at` when it was made,
//!   `state` 0 as made, 1 undone, 2 redone, `turned` when it was last undone or redone (left out when never), at most
//!   [`THINGS_MOST`] things and how many `more` there were (left out when none), and its build's name and step's as
//!   bytes when it was a build's step. 9 is the creator who made it and 10 the one who last undid or redid it (a world
//!   handed over keeps the edits of the creator before); left out when no creator did.
//! - **A thing** is `{1: did, 2: node, 3: kind, 4: parent, 5: parent's kind, 6: 1}`: `did` 1 placed, 2 moved,
//!   3 changed, 4 removed; its plain kind, so it has a name when it is gone; what it is in (or was in, when removed),
//!   left out for the world itself; and 6 only when that is, or is in, a closed container.

use crate::effects::read_id;
use crate::encode::{Name, Value};
use crate::ids::Id;
use crate::time::Micros;
use std::collections::BTreeMap;

/// The most things an edit is told with; the rest are counted.
pub const THINGS_MOST: usize = 8;
/// The most edits one answer holds; the older ones are counted, and asked for by the oldest one's `first`.
pub const EDITS_MOST: usize = 64;

/// What an edit did to a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Did {
    Placed = 1,
    Moved = 2,
    Changed = 3,
    Removed = 4,
}

/// Whether an edit stands as made, undone, or redone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Made = 0,
    Undone = 1,
    Redone = 2,
}

/// A thing an edit touched (the module's notes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    pub did: Did,
    pub node: Id,
    pub kind: Name,
    pub parent: Option<(Id, Name)>,
    pub closed: bool,
}

/// An edit the world keeps for undo (the module's notes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub first: u64,
    pub at: Micros,
    pub state: State,
    pub turned: Option<Micros>,
    pub by: Option<Id>,
    pub turned_by: Option<Id>,
    pub things: Vec<Thing>,
    pub more: u64,
    pub step: Option<(String, String)>,
}

/// World time is never below 0 where an edit is made.
fn time(at: Micros) -> Value {
    Value::Uint(u64::try_from(at).unwrap_or(0))
}

fn read_time(v: &Value) -> Option<Micros> {
    match v {
        Value::Uint(n) => Micros::try_from(*n).ok(),
        _ => None,
    }
}

impl Thing {
    pub fn to_value(&self) -> Value {
        let mut m = BTreeMap::from([
            (1, Value::Uint(self.did as u64)),
            (2, self.node.to_value()),
            (3, Value::Text(self.kind.clone())),
        ]);
        if let Some((id, kind)) = &self.parent {
            m.insert(4, id.to_value());
            m.insert(5, Value::Text(kind.clone()));
        }
        if self.closed {
            m.insert(6, Value::Uint(1));
        }
        Value::Map(m)
    }

    fn read(v: &Value) -> Option<Thing> {
        let Value::Map(m) = v else { return None };
        let text = |k: u64| match m.get(&k) {
            Some(Value::Text(n)) => Some(n.clone()),
            _ => None,
        };
        Some(Thing {
            did: match m.get(&1)? {
                Value::Uint(1) => Did::Placed,
                Value::Uint(2) => Did::Moved,
                Value::Uint(3) => Did::Changed,
                Value::Uint(4) => Did::Removed,
                _ => return None,
            },
            node: read_id(m.get(&2)?).ok()?,
            kind: text(3)?,
            parent: m
                .get(&4)
                .and_then(|p| read_id(p).ok())
                .and_then(|p| Some((p, text(5)?))),
            closed: m.contains_key(&6),
        })
    }
}

impl Edit {
    pub fn to_value(&self) -> Value {
        let mut m = BTreeMap::from([
            (1, Value::Uint(self.first)),
            (2, time(self.at)),
            (3, Value::Uint(self.state as u64)),
            (
                5,
                Value::Array(self.things.iter().map(Thing::to_value).collect()),
            ),
        ]);
        if let Some(at) = self.turned {
            m.insert(4, time(at));
        }
        if self.more > 0 {
            m.insert(6, Value::Uint(self.more));
        }
        if let Some((build, step)) = &self.step {
            m.insert(7, Value::Bytes(build.clone().into_bytes()));
            m.insert(8, Value::Bytes(step.clone().into_bytes()));
        }
        for (k, by) in [(9, self.by), (10, self.turned_by)] {
            if let Some(id) = by {
                m.insert(k, id.to_value());
            }
        }
        Value::Map(m)
    }

    /// Reads an edit as [`Edit::to_value`] writes it; `None` for anything else.
    pub fn read(v: &Value) -> Option<Edit> {
        let Value::Map(m) = v else { return None };
        let words = |k: u64| match m.get(&k) {
            Some(Value::Bytes(b)) => String::from_utf8(b.clone()).ok(),
            _ => None,
        };
        let Value::Array(things) = m.get(&5)? else {
            return None;
        };
        Some(Edit {
            first: match m.get(&1)? {
                Value::Uint(n) => *n,
                _ => return None,
            },
            at: read_time(m.get(&2)?)?,
            state: match m.get(&3)? {
                Value::Uint(0) => State::Made,
                Value::Uint(1) => State::Undone,
                Value::Uint(2) => State::Redone,
                _ => return None,
            },
            turned: m.get(&4).and_then(read_time),
            by: m.get(&9).and_then(|v| read_id(v).ok()),
            turned_by: m.get(&10).and_then(|v| read_id(v).ok()),
            things: things.iter().map(Thing::read).collect::<Option<_>>()?,
            more: match m.get(&6) {
                Some(Value::Uint(n)) => *n,
                _ => 0,
            },
            step: words(7).zip(words(8)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::Scope;

    #[test]
    fn an_edit_reads_back_as_it_was_written() {
        let id = |n| Id::new(Scope([7; 16]), n).unwrap();
        let name = |s: &str| Name::new(s).unwrap();
        let mut e = Edit {
            first: 12,
            at: 5_000,
            state: State::Redone,
            turned: Some(9_000),
            by: Some(id(8)),
            turned_by: Some(id(9)),
            things: vec![
                Thing {
                    did: Did::Placed,
                    node: id(4),
                    kind: name("a:thing"),
                    parent: Some((id(3), name("a:box"))),
                    closed: true,
                },
                Thing {
                    did: Did::Changed,
                    node: id(1),
                    kind: name("a:world"),
                    parent: None,
                    closed: false,
                },
            ],
            more: 3,
            step: Some(("house".to_owned(), "walls".to_owned())),
        };
        assert_eq!(Edit::read(&e.to_value()), Some(e.clone()));
        e.state = State::Made;
        (e.turned, e.turned_by, e.more, e.step) = (None, None, 0, None);
        assert_eq!(Edit::read(&e.to_value()), Some(e));
        assert_eq!(Edit::read(&Value::Uint(1)), None);
    }
}

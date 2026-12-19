//! An edit as T10 carries it (Engine v2 G1b, #3362; `v2/docs/intents.md` rule 15): an intent whose verb is
//! [`VERB`], the batch in its parameters as `{1: [operation, ...]}`, planned against the version in its basis. The
//! gateway and the owner's client read it with every other intent (`intent_decode`); the world turns it into an
//! [`Edit`] ([`edit_of`]), checks it (`edit::check`) and commits it (`sim::edit`).
//!
//! - **place** `{1: 1, 2: name, 3: kind's plain name, 4: kind's hash, 5: parent, 6: spot, 7: audience, 8: fields}`,
//!   7 left out for everyone (else the audience's id) and 8 when empty;
//! - **move** `{1: 2, 2: node, 3: spot}`; **set** `{1: 3, 2: node, 3: field, 4: value}`; **remove** `{1: 4, 2: node}`.
//! - **doorway** `{1: 5, 2: name, 3: door, 4: from, 5: to, 6: [x,z], 7: yaw, 8: width, 9: height, 10: wall,
//!   11: closed, 12: open}`: paired passage metadata, the leaf's backlink and its owned wall solid-row patch,
//!   millimetres/millidegrees in the owning building's frame.
//!
//! An undo or a redo (G4) is the same verb with `{5: 1}` (undo) or `{5: 2}` (redo) and nothing else (not 2: an edit
//! that carries `{2: ...}` and no batch stays refused, `edit-not-a-batch`); a batch may carry
//! its build's name and its step's (`{3: build, 4: step}`, both UTF-8 bytes, 1 to [`STEP_NAME_MOST`] each: words are
//! bytes, T8) so the world keeps it as that build's step.
//!
//! What the world still keeps for undo (#8862) is asked with `{8: first}` and nothing else: the newest edits with 0, or
//! those before the one so numbered. It is a question, never a change: answered to the asker alone
//! (`intents::Answer::Kept`, [`super::kept`]).
//!
//! A node is an id (`[scope, counter]`) or, for one placed earlier in the batch, its temporary name (an integer). A
//! spot is `{1: position, 2: orientation, 3: support, 4: slot}` as T4's pose writes them, 4 left out when none.

use super::{Edit, OPS_MOST, Op, Ref, Spot};
use crate::effects::{Actor, read_id};
use crate::encode::{Name, Value, from_hex, to_hex};
use crate::ids::{Id, Scope};
use crate::intents::Intent;
use crate::pose::{Frame, Pose};
use crate::world_model::{Audience, End};
use std::collections::BTreeMap;

/// The verb of an edit intent.
pub const VERB: &str = "souls:edit";
/// The parameter that holds the batch.
pub const OPS: u64 = 1;
/// The parameter that asks for an undo ([`UNDO_ONE`]) or a redo ([`REDO_ONE`]) instead of a batch.
pub const UNDO: u64 = 5;
pub const UNDO_ONE: u64 = 1;
pub const REDO_ONE: u64 = 2;
/// A batch's build and step names (G4's builds with steps).
pub const BUILD: u64 = 3;
pub const STEP: u64 = 4;
/// The longest build or step name, in bytes.
pub const STEP_NAME_MOST: usize = 64;

/// The parameter that names the build claim a batch is sent under (#3701), left out when none.
pub const CLAIM: u64 = 6;
/// The parameter that asks for a batch to be checked only (#8271): `{7: 1}`. The world plans and judges it with every
/// rule a commit runs and answers it as the commit would, with nothing written: a receipt with no entries and no
/// names, or the refusal by name. A batch only, never an undo or a redo, and one with no words.
pub const CHECK: u64 = 7;

/// The parameter that asks which edits the world still keeps for undo (#8862): 0 for the newest, else those before the
/// edit of that `first` ([`super::kept::Edit`]). Nothing goes with it, and nothing is written for it.
pub const KEPT: u64 = 8;

/// What an edit intent asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// A batch, with its build's name and its step's when it is a build's step.
    Batch(Vec<Op>, Option<(String, String)>),
    Undo,
    Redo,
    /// The edits kept for undo, before this one's `first` (0: the newest).
    Kept(u64),
}

type R<T> = Result<T, String>;

fn map(pairs: Vec<(u64, Value)>) -> Value {
    Value::Map(pairs.into_iter().collect())
}

/// A frame for reading and writing a spot through T4's pose codec; its node is never written.
fn frame(slot: Option<u64>) -> Frame {
    Frame {
        node: Id::new(Scope([0; 16]), 0).unwrap_or_else(|| unreachable!("counter 0 is an id")),
        slot,
    }
}

fn spot(s: &Spot) -> Value {
    let Value::Map(mut p) = Pose {
        frame: frame(s.slot),
        position: s.position,
        orientation: s.orientation,
        support: s.support,
    }
    .to_value() else {
        unreachable!("a pose is a map")
    };
    let mut m: Vec<(u64, Value)> = [2, 3, 4]
        .into_iter()
        .zip(1..)
        .filter_map(|(from, to)| p.remove(&from).map(|v| (to, v)))
        .collect();
    m.extend(s.slot.map(|n| (4, Value::Uint(n))));
    map(m)
}

fn read_spot(v: &Value) -> R<Spot> {
    let Value::Map(m) = v else {
        return Err("a spot is a map".into());
    };
    if m.keys().any(|k| !(1..=4).contains(k)) {
        return Err("a spot is {1: position, 2: orientation, 3: support, 4: slot}".into());
    }
    let slot = match m.get(&4) {
        None => None,
        Some(Value::Uint(n)) => Some(*n),
        Some(_) => return Err("a spot's slot".into()),
    };
    let mut p = BTreeMap::from([(1, Value::Uint(0))]);
    for (from, to) in [(1, 2), (2, 3), (3, 4)] {
        p.insert(to, m.get(&from).ok_or("a spot's field is missing")?.clone());
    }
    let mut frame_value = vec![frame(slot).node.to_value()];
    frame_value.extend(slot.map(Value::Uint));
    p.insert(1, Value::Array(frame_value));
    let pose = Pose::from_value(&Value::Map(p)).map_err(|e| format!("a spot: {e}"))?;
    Ok(Spot {
        slot,
        position: pose.position,
        orientation: pose.orientation,
        support: pose.support,
    })
}

fn node(r: Ref) -> Value {
    match r {
        Ref::Node(id) => id.to_value(),
        Ref::New(n) => Value::Uint(n),
    }
}

fn read_node(v: Option<&Value>) -> R<Ref> {
    match v {
        Some(Value::Uint(n)) => Ok(Ref::New(*n)),
        Some(a @ Value::Array(_)) => read_id(a).map(Ref::Node).map_err(|r| r.to_string()),
        _ => Err("a node is an id or a name placed in the batch".into()),
    }
}

fn uint(v: Option<&Value>, what: &str) -> R<u64> {
    match v {
        Some(Value::Uint(n)) => Ok(*n),
        _ => Err(format!("{what} is an integer")),
    }
}

fn op(o: &Op) -> Value {
    match o {
        Op::Place {
            name,
            kind,
            parent,
            at,
            audience,
            fields,
        } => {
            let (plain, hash) = match kind.as_str().split_once('@').map(|(p, h)| (p, from_hex(h))) {
                Some((p, Ok(h))) => (p, Some(h)),
                _ => (kind.as_str(), None),
            };
            let plain = Name::new(plain).unwrap_or_else(|| kind.clone());
            let mut m = vec![
                (1, Value::Uint(1)),
                (2, Value::Uint(*name)),
                (3, Value::Text(plain)),
            ];
            m.extend(hash.map(|h| (4, Value::Bytes(h))));
            m.push((5, node(*parent)));
            m.push((6, spot(at)));
            if let Audience::Of(a) = audience {
                m.push((7, a.to_value()));
            }
            if !fields.is_empty() {
                m.push((8, Value::Map(fields.clone())));
            }
            map(m)
        }
        Op::Move { node: n, at } => map(vec![(1, Value::Uint(2)), (2, node(*n)), (3, spot(at))]),
        Op::Set { node: n, field, to } => map(vec![
            (1, Value::Uint(3)),
            (2, node(*n)),
            (3, Value::Uint(*field)),
            (4, to.clone()),
        ]),
        Op::Remove { node: n } => map(vec![(1, Value::Uint(4)), (2, node(*n))]),
        Op::Doorway {
            name,
            door,
            from,
            to,
            at,
            yaw,
            width,
            height,
            wall,
            closed,
            open,
        } => map(vec![
            (1, Value::Uint(5)),
            (2, Value::Uint(*name)),
            (3, node(*door)),
            (4, node(*from)),
            (5, node(*to)),
            (6, Value::Array(at.iter().map(|n| int(*n)).collect())),
            (7, int(*yaw)),
            (8, int(*width)),
            (9, int(*height)),
            (10, node(*wall)),
            (11, Value::Array(closed.clone())),
            (12, Value::Array(open.clone())),
        ]),
        Op::Link {
            name,
            ty,
            ends,
            owner,
            field,
            row,
            door,
            bare,
        } => {
            let mut m = vec![
                (1, Value::Uint(6)),
                (2, Value::Uint(*name)),
                (3, Value::Text(ty.clone())),
                (4, Value::Array(vec![node(ends[0]), node(ends[1])])),
                (5, Value::Uint(u64::from(*owner == End::Second))),
                (6, Value::Uint(*field)),
                (7, Value::Array(row.clone())),
            ];
            m.extend(door.map(|d| (8, node(d))));
            // A bare link (a creator's joint) only: key 9, so every other link's bytes stay as they were.
            if *bare {
                m.push((9, Value::Uint(1)));
            }
            map(m)
        }
        Op::Rows {
            node: n,
            field,
            rows,
        } => map(vec![
            (1, Value::Uint(7)),
            (2, node(*n)),
            (3, Value::Uint(*field)),
            (4, Value::Array(rows.clone())),
        ]),
    }
}

fn read_op(v: &Value) -> R<Op> {
    let Value::Map(m) = v else {
        return Err("an operation is a map".into());
    };
    let only = |keys: &[u64], what: &str| {
        if m.keys().all(|k| keys.contains(k)) {
            Ok(())
        } else {
            Err(format!("{what}'s fields are {keys:?}"))
        }
    };
    match uint(m.get(&1), "an operation's kind")? {
        1 => {
            only(&[1, 2, 3, 4, 5, 6, 7, 8], "a place")?;
            let Some(Value::Text(plain)) = m.get(&3) else {
                return Err("a place's kind".into());
            };
            let kind = match m.get(&4) {
                None => plain.clone(),
                Some(Value::Bytes(h)) => Name::new(&format!("{}@{}", plain.as_str(), to_hex(h)))
                    .ok_or("a place's kind is not a name")?,
                Some(_) => return Err("a place's kind hash is bytes".into()),
            };
            Ok(Op::Place {
                name: uint(m.get(&2), "a place's name")?,
                kind,
                parent: read_node(m.get(&5))?,
                at: read_spot(m.get(&6).ok_or("a place's spot")?)?,
                audience: match m.get(&7) {
                    None => Audience::Everyone,
                    Some(a) => Audience::Of(read_id(a).map_err(|r| r.to_string())?),
                },
                fields: match m.get(&8) {
                    None => BTreeMap::new(),
                    Some(Value::Map(f)) if !f.is_empty() => f.clone(),
                    Some(_) => return Err("a place's fields are a map, left out when empty".into()),
                },
            })
        }
        2 => {
            only(&[1, 2, 3], "a move")?;
            Ok(Op::Move {
                node: read_node(m.get(&2))?,
                at: read_spot(m.get(&3).ok_or("a move's spot")?)?,
            })
        }
        3 => {
            only(&[1, 2, 3, 4], "a set")?;
            Ok(Op::Set {
                node: read_node(m.get(&2))?,
                field: uint(m.get(&3), "a set's field")?,
                to: m.get(&4).ok_or("a set's value")?.clone(),
            })
        }
        4 => {
            only(&[1, 2], "a remove")?;
            Ok(Op::Remove {
                node: read_node(m.get(&2))?,
            })
        }
        5 => {
            only(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], "a doorway")?;
            let Some(Value::Array(at)) = m.get(&6) else {
                return Err("a doorway's at is [x, z] mm".into());
            };
            if at.len() != 2 {
                return Err("a doorway's at is [x, z] mm".into());
            }
            Ok(Op::Doorway {
                name: uint(m.get(&2), "a doorway's name")?,
                door: read_node(m.get(&3))?,
                from: read_node(m.get(&4))?,
                to: read_node(m.get(&5))?,
                at: [read_int(Some(&at[0]))?, read_int(Some(&at[1]))?],
                yaw: read_int(m.get(&7))?,
                width: read_int(m.get(&8))?,
                height: read_int(m.get(&9))?,
                wall: read_node(m.get(&10))?,
                closed: match m.get(&11) {
                    Some(Value::Array(rows)) => rows.clone(),
                    _ => return Err("a doorway's closed solid rows".into()),
                },
                open: match m.get(&12) {
                    Some(Value::Array(rows)) => rows.clone(),
                    _ => return Err("a doorway's open solid rows".into()),
                },
            })
        }
        6 => {
            only(&[1, 2, 3, 4, 5, 6, 7, 8, 9], "a link")?;
            let Some(Value::Text(ty)) = m.get(&3) else {
                return Err("a link's type is a name".into());
            };
            let Some(Value::Array(ends)) = m.get(&4) else {
                return Err("a link's ends are [node, node]".into());
            };
            if ends.len() != 2 {
                return Err("a link's ends are [node, node]".into());
            }
            let Some(Value::Array(row)) = m.get(&7) else {
                return Err("a link's row is an array".into());
            };
            Ok(Op::Link {
                name: uint(m.get(&2), "a link's name")?,
                ty: ty.clone(),
                ends: [read_node(Some(&ends[0]))?, read_node(Some(&ends[1]))?],
                owner: match uint(m.get(&5), "a link's owner")? {
                    0 => End::First,
                    1 => End::Second,
                    _ => return Err("a link's owner is 0 or 1".into()),
                },
                field: uint(m.get(&6), "a link's field")?,
                row: row.clone(),
                door: m.get(&8).map(|d| read_node(Some(d))).transpose()?,
                bare: match m.get(&9) {
                    None => false,
                    Some(Value::Uint(1)) => true,
                    Some(_) => return Err("a link's bare mark is 1 or absent".into()),
                },
            })
        }
        7 => {
            only(&[1, 2, 3, 4], "rows")?;
            let Some(Value::Array(rows)) = m.get(&4) else {
                return Err("rows are an array".into());
            };
            Ok(Op::Rows {
                node: read_node(m.get(&2))?,
                field: uint(m.get(&3), "the rows' field")?,
                rows: rows.clone(),
            })
        }
        n => Err(format!(
            "operation kind {n}: 1 place, 2 move, 3 set, 4 remove, 5 doorway, 6 link, 7 rows"
        )),
    }
}

fn int(n: i64) -> Value {
    u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
}

fn read_int(v: Option<&Value>) -> R<i64> {
    match v {
        Some(Value::Uint(n)) => {
            i64::try_from(*n).map_err(|_| "a doorway number exceeds i64".into())
        }
        Some(Value::Nint(n)) => i64::try_from(*n)
            .map(|n| -1 - n)
            .map_err(|_| "a doorway number exceeds i64".into()),
        _ => Err("a doorway number is an integer".into()),
    }
}

/// The batch as an edit intent's parameters: `{1: [operation, ...]}`.
pub fn parameters(ops: &[Op]) -> BTreeMap<u64, Value> {
    BTreeMap::from([(OPS, Value::Array(ops.iter().map(op).collect()))])
}

/// The parameters of what `asked` asks for, as [`asked`] reads them.
pub fn parameters_of(asked: &Asked) -> BTreeMap<u64, Value> {
    match asked {
        Asked::Undo => BTreeMap::from([(UNDO, Value::Uint(UNDO_ONE))]),
        Asked::Redo => BTreeMap::from([(UNDO, Value::Uint(REDO_ONE))]),
        Asked::Kept(before) => BTreeMap::from([(KEPT, Value::Uint(*before))]),
        Asked::Batch(ops, step) => {
            let mut p = parameters(ops);
            if let Some((b, s)) = step {
                p.insert(BUILD, Value::Bytes(b.clone().into_bytes()));
                p.insert(STEP, Value::Bytes(s.clone().into_bytes()));
            }
            p
        }
    }
}

/// The batch and the claim it is sent under: `{1: [operation, ...], 6: claim id}` (3 to 5 are builds and undo).
pub fn parameters_under(ops: &[Op], claim: Option<&Name>) -> BTreeMap<u64, Value> {
    with_claim(parameters(ops), claim)
}

/// `parameters` with the claim they are sent under, when there is one.
pub fn with_claim(
    mut parameters: BTreeMap<u64, Value>,
    claim: Option<&Name>,
) -> BTreeMap<u64, Value> {
    if let Some(c) = claim {
        parameters.insert(CLAIM, Value::Text(c.clone()));
    }
    parameters
}

/// `parameters` marked check only ([`CHECK`]) when `check` is.
pub fn with_check(mut parameters: BTreeMap<u64, Value>, check: bool) -> BTreeMap<u64, Value> {
    if check {
        parameters.insert(CHECK, Value::Uint(1));
    }
    parameters
}

/// Whether an edit's parameters ask for a check only ([`CHECK`]); `Err` when parameter 7 is anything but 1.
pub fn check_only(parameters: &BTreeMap<u64, Value>) -> R<bool> {
    match parameters.get(&CHECK) {
        None => Ok(false),
        Some(Value::Uint(1)) => Ok(true),
        Some(_) => Err("an edit's check is {7: 1}".into()),
    }
}

/// The page of kept edits the parameters ask for, when they ask that ([`KEPT`]).
pub fn kept_asked(parameters: &BTreeMap<u64, Value>) -> Option<u64> {
    match asked(parameters) {
        Ok(Asked::Kept(before)) => Some(before),
        _ => None,
    }
}

/// The claim an edit's parameters name, if any; `Err` when parameter 6 is not a name.
pub fn claim(parameters: &BTreeMap<u64, Value>) -> R<Option<Name>> {
    match parameters.get(&CLAIM) {
        None => Ok(None),
        Some(Value::Text(n))
            if n.as_str().len() <= 64
                && crate::effects::not_a_name(&Value::Text(n.clone())).is_none() =>
        {
            Ok(Some(n.clone()))
        }
        Some(_) => Err("an edit's claim is a name".into()),
    }
}

/// Reads an edit intent's parameters: one to [`OPS_MOST`] operations, each in its one byte form. The detail of a
/// refusal says what was wrong.
pub fn read(parameters: &BTreeMap<u64, Value>) -> R<Vec<Op>> {
    match asked(parameters)? {
        Asked::Batch(ops, _) => Ok(ops),
        _ => Err("an undo, a redo or a question carries no batch".into()),
    }
}

fn step_name(b: &[u8]) -> Option<String> {
    (!b.is_empty() && b.len() <= STEP_NAME_MOST)
        .then(|| String::from_utf8(b.to_vec()).ok())
        .flatten()
}

/// Reads what an edit intent's parameters ask for: `{5: 1}` an undo, `{5: 2}` a redo, `{8: first}` the kept edits, else a batch
/// (`{1: [...]}`, with `{3: build, 4: step}` both or neither).
pub fn asked(parameters: &BTreeMap<u64, Value>) -> R<Asked> {
    if let Some(v) = parameters.get(&KEPT) {
        return match (v, parameters.len()) {
            (Value::Uint(before), 1) => Ok(Asked::Kept(*before)),
            _ => Err("the kept edits are asked with {8: first}, alone".into()),
        };
    }
    // Parameter 6, the claim (#3701), may go with any of them; parameter 7, a check only (#8271), with a batch.
    let check = check_only(parameters)?;
    let extra = usize::from(claim(parameters)?.is_some());
    if let Some(u) = parameters.get(&UNDO) {
        if check {
            return Err("a check only is a batch's, never an undo's or a redo's".into());
        }
        return match (u, parameters.len() - extra) {
            (Value::Uint(UNDO_ONE), 1) => Ok(Asked::Undo),
            (Value::Uint(REDO_ONE), 1) => Ok(Asked::Redo),
            _ => Err("an undo is {5: 1} and a redo {5: 2}, alone but for a claim".into()),
        };
    }
    let step = match (parameters.get(&BUILD), parameters.get(&STEP)) {
        (None, None) => None,
        (Some(Value::Bytes(b)), Some(Value::Bytes(s))) => match (step_name(b), step_name(s)) {
            (Some(b), Some(s)) => Some((b, s)),
            _ => {
                return Err(format!(
                    "a build or step name is 1 to {STEP_NAME_MOST} bytes of UTF-8"
                ));
            }
        },
        _ => return Err("a build's step is {3: build, 4: step}, both bytes".into()),
    };
    let named = if step.is_some() { 3 } else { 1 };
    let extra = extra + usize::from(check);
    let (Some(Value::Array(a)), true) = (parameters.get(&OPS), parameters.len() == named + extra)
    else {
        return Err("an edit's parameters are {1: [operation, ...], 6: claim?, 7: check?}".into());
    };
    if a.is_empty() || a.len() > OPS_MOST {
        return Err(format!("1 to {OPS_MOST} operations, not {}", a.len()));
    }
    let ops = a.iter().map(read_op).collect::<R<Vec<_>>>()?;
    if parameters_equal(&ops, a) {
        Ok(Asked::Batch(ops, step))
    } else {
        Err("an operation is not in its one byte form".into())
    }
}

fn parameters_equal(ops: &[Op], a: &[Value]) -> bool {
    ops.len() == a.len() && ops.iter().zip(a).all(|(o, v)| op(o) == *v)
}

/// The edit an intent carries, given the id the world minted for it: its actor, the sequence of its basis as the
/// version it was planned against, and its operations. None if the intent is not an edit, or its basis or batch
/// cannot be read (the decoder refuses both first).
pub fn edit_of(intent: &Intent, id: Id) -> Option<Edit> {
    if intent.verb.as_str() != VERB || intent.actor == Actor::World {
        return None;
    }
    let Value::Array(basis) = &intent.basis else {
        return None;
    };
    let Some(Value::Uint(planned)) = basis.get(3) else {
        return None;
    };
    Some(Edit {
        intent: id,
        actor: intent.actor,
        planned: *planned,
        ops: read(&intent.parameters).ok()?,
        claim: claim(&intent.parameters).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #8862: the question for the kept edits goes alone, and reads as nothing else.
    #[test]
    fn the_kept_edits_are_asked_alone() {
        for before in [0, 41] {
            let p = parameters_of(&Asked::Kept(before));
            assert_eq!(asked(&p), Ok(Asked::Kept(before)));
            assert_eq!(kept_asked(&p), Some(before));
            assert!(read(&p).is_err(), "it is no batch");
            assert!(asked(&with_check(p.clone(), true)).is_err());
            let mut undo = p;
            undo.insert(UNDO, Value::Uint(UNDO_ONE));
            assert!(asked(&undo).is_err(), "nor an undo");
        }
        assert_eq!(kept_asked(&parameters_of(&Asked::Undo)), None);
    }

    /// #8271: a batch marked check only reads as the batch it marks, with or without a claim; parameter 7 is `{7: 1}`
    /// only, and never goes with an undo or a redo.
    #[test]
    fn a_check_only_batch_reads_as_its_batch_and_never_as_an_undo() {
        let ops = vec![Op::Remove { node: Ref::New(1) }];
        let plain = parameters(&ops);
        let checked = with_check(plain.clone(), true);
        assert_eq!(check_only(&plain), Ok(false));
        assert_eq!(check_only(&checked), Ok(true));
        assert_eq!(asked(&checked), Ok(Asked::Batch(ops.clone(), None)));
        let claimed = with_check(parameters_under(&ops, Name::new("c:house").as_ref()), true);
        assert_eq!(asked(&claimed), Ok(Asked::Batch(ops.clone(), None)));
        let mut two = plain.clone();
        two.insert(CHECK, Value::Uint(2));
        assert!(asked(&two).is_err(), "a check is {{7: 1}}");
        let undo = with_check(parameters_of(&Asked::Undo), true);
        assert!(asked(&undo).is_err(), "an undo is never checked only");
        assert_eq!(with_check(plain.clone(), false), plain);
    }
}

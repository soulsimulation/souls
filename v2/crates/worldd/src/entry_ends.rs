//! An activity tied to a timed thing ends when its time does (#7911). A kind's entry may say that one of its state
//! fields is the world time at which what goes on at its place ends: `"ends": "<link>"` on that field, where the link
//! names its place (a calendar entry's `end`, its place by its `place` link). A thing of such a kind with no such
//! link held is at the place it stands in (its parent). Nothing else ties an activity to it: the link is place and
//! time. What goes on at a place is a thing's roles there: each body (or Soul) that holds a role's link on a thing in
//! that place, its roles named in the thing's entry (`roles`, each a link of the entry's own).
//!
//! When the world's time reaches such a field's value, the world ends what is held at its place, as each member's own
//! leave would: it tells each holder at its own node (the forms' [`sim::forms::OVER`], why [`ENDED`], with the timed
//! thing in field 5), then starts the role's own exit form for it (the form its role's holder may send that unlinks
//! the role from the actor: a seated member rises where its seat lets it out) as the body's own Soul, under an intent
//! minted from the timed thing and the role link ([`scope_of`]), through the forms' one start. A member in the
//! middle of another act of its own leaves it at that act's next safe point, as a Soul's own next act would. A start
//! the forms refuse is asked again no sooner than [`AGAIN`]. Nothing invents a holder and nothing moves a body but its
//! own exit form.
//!
//! Once nobody holds a role there any more, or [`GRACE`] after the world first ended it (a member whose exit is
//! refused keeps its place and was told), the world writes the end it acted on to the timed thing ([`F_ENDED`],
//! event [`ENDED`]), so a later role taken there is not ended again for the same time, and a restart reads the same.
//! A restart before that ends it again from the tree: the links, the entries and the fields. What the clock keeps
//! beside it ([`Kept`]) is a cache that a restart only loses.
//!
//! No kind, role or form is named here: every name comes from an entry.

use std::collections::{BTreeMap, BTreeSet};

use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Event, Rest};
use replica::encode::{Name, Value as Cbor, encode};
use replica::ids::{Id, Scope, sha256};
use replica::rules::json::Value as Json;
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::{Audience, plain};

pub use replica::schedule::F_ENDED;

/// Why a member was told its activity ended, and the event the timed thing's own end is written with.
pub const ENDED: &str = "souls:entry-ended";

/// How long a refused exit waits before the world asks again.
pub const AGAIN: Micros = 2_000_000;

/// How long after the world first ended a place its end is written though a member still holds a role there.
pub const GRACE: Micros = 60_000_000;

/// How long an exit's minted intent is good for: its own steps end it, never its expiry.
pub const LASTS: Micros = 10 * 60_000_000;

/// A body's link to its Soul: a role held by the Soul (its entry's link `from: soul`) is found through it.
const BODY_OF: &str = "souls:body-of";

/// A kind whose entry times its place: the field that holds the end, and the link type that names the place.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Timed {
    field: u64,
    place: String,
}

/// A role's exit on things of one kind.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Exit {
    kind: String,
    form: String,
}

/// What the world's entries say about timed places and the exits of roles.
#[derive(Clone, Debug, Default)]
pub struct Ends {
    /// By the timed kind's plain name.
    timed: BTreeMap<String, Timed>,
    /// By the role link's full type (`<namespace>:<role>`).
    exits: BTreeMap<String, Vec<Exit>>,
}

/// One holder of a role at a timed place whose time is up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    pub body: Id,
    /// The body's Soul: its exit's actor.
    pub soul: Id,
    pub thing: Id,
    pub link: Id,
    /// The link's type: the role.
    pub role: Name,
    /// The role's exit form on the thing.
    pub form: String,
}

/// A timed thing whose time is up and whose place the world has not ended at that time yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub timed: Id,
    pub end: Micros,
    pub place: Id,
    pub holders: Vec<Holder>,
}

impl Ends {
    /// Reads every timed field and every role's exit from the world's entries (`{<kind>: <entry>}`), once.
    pub fn read(entries: &Json) -> Ends {
        let mut out = Ends::default();
        for (kind, entry) in entries.obj().unwrap_or(&[]) {
            out.read_one(kind, entry);
        }
        out
    }

    fn read_one(&mut self, kind: &str, entry: &Json) {
        let ns = kind.split_once(':').map_or("world", |(n, _)| n);
        for (_, f) in entry.get("state").and_then(Json::obj).unwrap_or(&[]) {
            let (Some(link), Some(Json::Int(n))) = (f.get("ends").and_then(Json::str), f.get("n"))
            else {
                continue;
            };
            let Ok(field) = u64::try_from(*n) else {
                continue;
            };
            self.timed.insert(
                plain(kind).to_owned(),
                Timed {
                    field,
                    place: format!("{ns}:{link}"),
                },
            );
        }
        let forms = entry.get("forms").and_then(Json::obj).unwrap_or(&[]);
        for (role, _) in entry.get("roles").and_then(Json::obj).unwrap_or(&[]) {
            if entry.get("links").and_then(|l| l.get(role)).is_none() {
                continue;
            }
            // The role's exit: the form its holder may send that unlinks the role from the actor.
            let exit = forms.iter().find(|(_, f)| {
                f.get("who").and_then(|w| w.get("link")).and_then(Json::str) == Some(role.as_str())
                    && f.get("effects").and_then(Json::arr).is_some_and(|es| {
                        es.iter().any(|e| {
                            e.get("change").and_then(Json::str) == Some("unlink")
                                && e.get("link").and_then(Json::str) == Some(role.as_str())
                                && e.get("from").and_then(Json::str) == Some("actor")
                        })
                    })
            });
            let Some((form, _)) = exit else { continue };
            let have = self.exits.entry(format!("{ns}:{role}")).or_default();
            have.retain(|e| e.kind != plain(kind));
            have.push(Exit {
                kind: plain(kind).to_owned(),
                form: form.clone(),
            });
        }
    }

    /// Takes `more`'s too (a kind a creator defined after the start), each in place of what the same kind said.
    pub fn extend(&mut self, more: &Json) {
        for (kind, entry) in more.obj().unwrap_or(&[]) {
            self.timed.remove(plain(kind));
            self.read_one(kind, entry);
        }
    }

    /// Whether no entry times its place: the clock then does nothing here.
    pub fn is_empty(&self) -> bool {
        self.timed.is_empty()
    }

    /// Each timed thing on `tree` whose end is at or before `now` and not yet written as ended at that end, with the
    /// holders of roles at its place among `bodies`. In tree order, then body order, then link order, so every run
    /// agrees.
    pub fn due(&self, tree: &Tree, bodies: impl Iterator<Item = Id>, now: Micros) -> Vec<Due> {
        let mut out = Vec::new();
        if self.is_empty() {
            return out;
        }
        let mut stack = vec![tree.root()];
        while let Some(h) = stack.pop() {
            let Some(n) = tree.node(h) else { continue };
            if let Some(kids) = tree.children(h) {
                stack.extend(kids.iter().rev().copied());
            }
            let Some(t) = self.timed.get(plain(n.kind().as_str())) else {
                continue;
            };
            let Some(end) = n.fields().get(&t.field).and_then(int) else {
                continue;
            };
            if end <= 0 || end > now || n.fields().get(&F_ENDED).and_then(int) == Some(end) {
                continue;
            }
            let place = tree
                .links_at(n.id())
                .iter()
                .find(|e| tree.ty(e).as_str() == t.place)
                .map(|e| e.other)
                .or_else(|| n.parent());
            let Some(place) = place else { continue };
            out.push(Due {
                timed: n.id(),
                end,
                place,
                holders: Vec::new(),
            });
        }
        if out.is_empty() {
            return out;
        }
        let bodies: BTreeSet<Id> = bodies.collect();
        for body in bodies {
            let soul = soul_of(tree, body);
            let ends = if soul == body {
                vec![body]
            } else {
                vec![body, soul]
            };
            for end in ends {
                for e in tree.links_at(end) {
                    let ty = tree.ty(e);
                    let Some(exits) = self.exits.get(ty.as_str()) else {
                        continue;
                    };
                    let Some(thing) = tree.handle(e.other).and_then(|h| tree.node(h)) else {
                        continue;
                    };
                    let kind = plain(thing.kind().as_str());
                    let Some(exit) = exits.iter().find(|x| x.kind == kind) else {
                        continue;
                    };
                    for d in out.iter_mut().filter(|d| within(tree, e.other, d.place)) {
                        d.holders.push(Holder {
                            body,
                            soul,
                            thing: e.other,
                            link: e.link,
                            role: ty.clone(),
                            form: exit.form.clone(),
                        });
                    }
                }
            }
        }
        out
    }
}

/// A stored whole number.
fn int(v: &Cbor) -> Option<i64> {
    match v {
        Cbor::Uint(n) => i64::try_from(*n).ok(),
        Cbor::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    }
}

/// Whether `node` is `place` or stands in it, at any depth.
fn within(tree: &Tree, node: Id, place: Id) -> bool {
    let mut at = Some(node);
    let mut steps = 0;
    while let Some(id) = at
        && steps < 64
    {
        if id == place {
            return true;
        }
        at = tree
            .handle(id)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.parent());
        steps += 1;
    }
    false
}

/// A body's Soul by its `souls:body-of` link; a body with none is its own (a world without joins).
fn soul_of(tree: &Tree, body: Id) -> Id {
    tree.links_at(body)
        .iter()
        .find(|e| tree.ty(e).as_str() == BODY_OF)
        .map_or(body, |e| e.other)
}

/// The scope every exit intent the world mints for `timed`'s end mints for `link` is in: both ids, hashed under their
/// own label. An entry caused by an intent of this scope was caused by that end.
pub fn scope_of(timed: Id, link: Id) -> Scope {
    let bytes = encode(&Cbor::Array(vec![timed.to_value(), link.to_value()])).unwrap_or_default();
    let mut input = b"souls/worldd/entry-end/".to_vec();
    input.extend(bytes);
    let mut s = [0u8; 16];
    s.copy_from_slice(&sha256(&input)[..16]);
    Scope(s)
}

/// The intent the world starts `link`'s exit under at tick `tick` for `timed`'s end.
pub fn intent_id(timed: Id, link: Id, tick: u64) -> Option<Id> {
    Id::new(scope_of(timed, link), tick)
}

/// The entry that tells `h` at its own node that its activity at `h.thing` ended with `d`'s time (the forms' own
/// [`sim::forms::OVER`]: `{1: the thing, 2: why, 4: the role, 5: the timed thing}`).
pub fn told(tree: &Tree, d: &Due, h: &Holder, now: Micros) -> Option<Effect> {
    let audience = tree.handle(h.body).and_then(|t| tree.node(t))?.audience();
    let fields = BTreeMap::from([
        (1, h.thing.to_value()),
        (2, Cbor::Text(name(ENDED))),
        (4, Cbor::Array(vec![Cbor::Text(h.role.clone())])),
        (5, d.timed.to_value()),
    ]);
    Some(world_entry(
        h.body,
        audience,
        now,
        Vec::new(),
        sim::forms::OVER,
        fields,
    ))
}

/// The entry that writes `d`'s end as acted on at its timed thing ([`F_ENDED`], event [`ENDED`]: `{1: the timed thing,
/// 2: its place}`).
pub fn ended(tree: &Tree, d: &Due, now: Micros) -> Option<Effect> {
    let audience = tree.handle(d.timed).and_then(|t| tree.node(t))?.audience();
    let set = Change::Set {
        node: d.timed,
        field: F_ENDED,
        to: Cbor::Uint(u64::try_from(d.end).ok()?),
        by: None,
    };
    let fields = BTreeMap::from([(1, d.timed.to_value()), (2, d.place.to_value())]);
    Some(world_entry(
        d.timed,
        audience,
        now,
        vec![set],
        ENDED,
        fields,
    ))
}

fn world_entry(
    node: Id,
    audience: Audience,
    now: Micros,
    changes: Vec<Change>,
    event: &str,
    fields: BTreeMap<u64, Cbor>,
) -> Effect {
    let marks: Vec<u64> = (0..changes.len() as u64).collect();
    Effect {
        envelope: Envelope {
            sequence: 0,
            at: now,
            cause: Cause::World,
            actor: Actor::World,
            audience,
            node,
        },
        body: Body::Changes(
            changes
                .into_iter()
                .map(|change| ChangeRec {
                    change,
                    rest: Rest::new(),
                })
                .collect(),
        ),
        events: Some(vec![Event {
            name: name(event),
            fields,
            changes: marks,
            rest: Rest::new(),
        }]),
        rest: Rest::new(),
    }
}

fn name(s: &str) -> Name {
    Name::new(s).expect("a name")
}

/// What the clock keeps about the ends it acted on, in memory only: a restart loses it and acts again from the tree.
#[derive(Default)]
pub struct Kept {
    /// When the world first ended each timed thing's place, by the timed thing and its end.
    pub first: BTreeMap<(Id, Micros), Micros>,
    /// The holders told, by the timed thing and the role link.
    pub told: BTreeSet<(Id, Id)>,
    /// The exit started on each body: its intent and when.
    pub started: BTreeMap<Id, (Id, Micros)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use replica::rules::json::parse;

    const TIMED: &str = r#"{"kind": "x:notice", "state": {"end": {"n": 29, "type": "duration", "default": 0,
        "ends": "place"}}, "links": {"place": {"n": 1, "from": "thing", "most": 1}}}"#;
    const ROLES: &str = r#"{"kind": "x:table", "links": {"guest": {"n": 1, "from": "body", "most": 4}},
        "roles": {"guest": {"need": "optional"}},
        "forms": {"sit_in": {"who": "anyone", "effects": [{"change": "link", "link": "guest", "from": "actor"}]},
                  "get_up": {"who": {"link": "guest"}, "effects": [{"change": "unlink", "link": "guest", "from": "actor"}]}}}"#;

    #[test]
    fn a_timed_field_and_a_roles_exit_are_read_from_entries() {
        let entries = Json::Obj(vec![
            ("x:notice".into(), parse(TIMED).unwrap()),
            ("x:table".into(), parse(ROLES).unwrap()),
        ]);
        let e = Ends::read(&entries);
        assert_eq!(
            e.timed.get("x:notice"),
            Some(&Timed {
                field: 29,
                place: "x:place".into()
            })
        );
        assert_eq!(
            e.exits.get("x:guest").map(Vec::as_slice),
            Some(
                &[Exit {
                    kind: "x:table".into(),
                    form: "get_up".into()
                }][..]
            )
        );
        // A role with no exit of its own is left out; an entry with no timed field times nothing.
        let none = Ends::read(&Json::Obj(vec![(
            "x:table".into(),
            parse(&ROLES.replace("\"unlink\"", "\"set\"")).unwrap(),
        )]));
        assert!(none.exits.is_empty() && none.is_empty());
    }

    #[test]
    fn an_exit_intent_is_scoped_to_its_end_and_link() {
        let s = Scope([1; 16]);
        let (a, b) = (Id::new(s, 1).unwrap(), Id::new(s, 2).unwrap());
        assert_ne!(scope_of(a, b), scope_of(b, a));
        assert_eq!(intent_id(a, b, 7).unwrap().scope(), scope_of(a, b));
    }
}

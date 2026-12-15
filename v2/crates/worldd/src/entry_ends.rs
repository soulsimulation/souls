//! An activity tied to a timed thing ends when its time does (#7911). A kind's entry may say that one of its state
//! fields is the world time at which what goes on at its place ends: `"ends": "<link>"` on that field, where the link
//! names the place: the thing it is tied to (a calendar entry's `end`, its thing by its `place` link: a party's
//! table). A timed thing that holds no such link ties nothing, wherever it stands. What goes on at that thing is its
//! roles: each body (or Soul) that holds a role's link (`roles`, each a link of its entry's own) on the thing or on a
//! thing in it.
//!
//! When the world's time reaches such a field's value, the world ends what is held there, as each member's own leave
//! would: it tells each holder at its own node (the forms' [`sim::forms::OVER`], why [`ENDED`], with the timed thing
//! in field 5), then starts the role's own exit form for it (the form its role's holder may send that unlinks the role
//! from the actor: a seated member rises where its seat lets it out) as the body's own Soul, under an intent minted
//! from the timed thing and the role link ([`scope_of`]), through the forms' one start. A member in the middle of
//! another act of its own leaves it at that act's next safe point, as a Soul's own next act would. Nothing invents a
//! holder and nothing moves a body but its own exit form.
//!
//! A start the forms refuse is told at the body's node by name ([`NOT_RELEASED`]: `{1: the thing, 2: the refusal's
//! name, 3: its words, 4: [role], 5: the timed thing}`), and asked again no sooner than [`AGAIN`]: told once for each
//! name, when it is refused so a second time running (one refused once and then let through is told nothing, #8306).
//! Once nobody holds a role there, or [`GRACE`] after the world first acted (a member whose exit was refused, or ran
//! without letting go, keeps its place), the world writes the end it acted on to the timed thing
//! ([`F_ENDED`], event [`ENDED`]), telling each member still holding a role there ([`NOT_RELEASED`], its last
//! refusal or [`STILL_HELD`]); a role taken there later is not ended again for the same time.
//!
//! The timed things are indexed ([`Index`]): once from the tree when the clock starts, then from the changes of each
//! tick's parts (a timed thing made, removed, or its end or [`F_ENDED`] set), so the clock reads only the ends due,
//! never the world. At that first reading, an end more than [`GRACE`] past is written as ended without acting
//! ([`PASSED`]): a world that starts with this rule ends nothing that was over before it. A restart within [`GRACE`]
//! of an end acts on it again from the tree: the links, the entries and the fields. What the clock keeps beside them
//! ([`Kept`]) is a cache a restart only loses.
//!
//! No kind, role or form is named here: every name comes from an entry.

use std::collections::{BTreeMap, BTreeSet};

use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Event, Rest};
use replica::encode::{Name, Value as Cbor, encode};
use replica::ids::{Id, Scope, sha256};
use replica::rules::json::Value as Json;
use replica::time::Micros;
use replica::tree::{NodeRef, Tree};
use replica::world_model::{Audience, plain};

pub use replica::schedule::F_ENDED;

/// Why a member was told its activity ended, and the event the timed thing's own end is written with.
pub const ENDED: &str = "souls:entry-ended";
/// The world's word, at a member's node, that it was not let out by its exit: field 2 says why.
pub use replica::activity::NOT_RELEASED;
/// Why, at the end's write: the member still holds its role, its exit having run without letting it go.
pub const STILL_HELD: &str = "souls:still-held";
/// Field 3 of an end written without acting: it was over before the world first read it.
pub const PASSED: &str = "souls:passed-before-start";

/// How long a refused exit waits before the world asks again.
pub const AGAIN: Micros = 2_000_000;

/// How long after the world first acted on an end it is written though a member still holds a role there; and how far
/// past an end must be, when the clock first reads it, to be written without acting.
pub const GRACE: Micros = 60_000_000;

/// How long an exit's minted intent is good for: its own steps end it, never its expiry.
pub const LASTS: Micros = 10 * 60_000_000;

/// A body's link to its Soul: a role held by the Soul (its entry's link `from: soul`) is found through it.
const BODY_OF: &str = "souls:body-of";

/// A kind whose entry ties a thing's roles to its time: the field that holds the end, and the link type that names
/// the thing.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Timed {
    field: u64,
    place: String,
    /// What the link's entry says its other end is (`from`: `thing`): a target of another sort ties nothing.
    from: Option<String>,
}

/// A role's exit on things of one kind.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Exit {
    kind: String,
    form: String,
}

/// What the world's entries say about timed things and the exits of roles.
#[derive(Clone, Debug, Default)]
pub struct Ends {
    /// By the timed kind's plain name.
    timed: BTreeMap<String, Timed>,
    /// By the role link's full type (`<namespace>:<role>`).
    exits: BTreeMap<String, Vec<Exit>>,
    /// Each kind's owner (`thing`, `place`, `family`), by its plain name: what a tied link's target is.
    owners: BTreeMap<String, String>,
}

/// One holder of a role at a place whose time is up.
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

/// The timed things and the end each waits on: an end not yet written as acted on ([`F_ENDED`]). Built once from
/// the tree ([`Ends::index`]) and kept by each tick's changes ([`Ends::note`]).
#[derive(Clone, Debug, Default)]
pub struct Index {
    /// Every timed thing and its pending end, if it has one.
    ends: BTreeMap<Id, Option<Micros>>,
    /// The pending ends, by time.
    due: BTreeSet<(Micros, Id)>,
}

impl Index {
    fn set(&mut self, id: Id, end: Option<Micros>) {
        if let Some(Some(was)) = self.ends.get(&id) {
            self.due.remove(&(*was, id));
        }
        if let Some(e) = end {
            self.due.insert((e, id));
        }
        self.ends.insert(id, end);
    }

    fn forget(&mut self, id: Id) {
        if let Some(Some(was)) = self.ends.remove(&id) {
            self.due.remove(&(was, id));
        }
    }

    /// The pending ends at or before `at`, by time.
    pub fn due(&self, at: Micros) -> Vec<(Id, Micros)> {
        self.due
            .iter()
            .take_while(|(e, _)| *e <= at)
            .map(|(e, id)| (*id, *e))
            .collect()
    }

    /// Takes `id`'s end off the due list until a change to it is read again: it ties nothing (no thing named), or its
    /// end was written this tick.
    pub fn done(&mut self, id: Id) {
        if let Some(e) = self.ends.get_mut(&id)
            && let Some(was) = e.take()
        {
            self.due.remove(&(was, id));
        }
    }

    /// How many timed things are indexed.
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }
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
        if let Some(owner) = entry.get("owner").and_then(Json::str) {
            self.owners.insert(plain(kind).to_owned(), owner.to_owned());
        }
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
                    from: entry
                        .get("links")
                        .and_then(|l| l.get(link))
                        .and_then(|l| l.get("from"))
                        .and_then(Json::str)
                        .map(str::to_owned),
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

    /// Whether no entry times a thing: the clock then does nothing here.
    pub fn is_empty(&self) -> bool {
        self.timed.is_empty()
    }

    /// `n`'s pending end: its kind is timed, its end is set and is not the end written as acted on.
    fn pending(&self, n: &NodeRef<'_>) -> Option<Option<Micros>> {
        let t = self.timed.get(plain(n.kind().as_str()))?;
        let end = n.fields().get(&t.field).and_then(int).filter(|e| *e > 0);
        Some(end.filter(|e| n.fields().get(&F_ENDED).and_then(int) != Some(*e)))
    }

    /// The timed things on `tree`: one walk, when the clock first reads them.
    pub fn index(&self, tree: &Tree) -> Index {
        let mut out = Index::default();
        if self.is_empty() {
            return out;
        }
        let mut stack = vec![tree.root()];
        while let Some(h) = stack.pop() {
            let Some(n) = tree.node(h) else { continue };
            if let Some(kids) = tree.children(h) {
                stack.extend(kids.iter().copied());
            }
            if let Some(end) = self.pending(&n) {
                out.set(n.id(), end);
            }
        }
        out
    }

    /// `index` kept by `effects`, applied to `tree`: a timed thing made or set (its end, its [`F_ENDED`]) is read
    /// again, one removed is forgotten. A thing removed with a parent is forgotten when its end comes due.
    pub fn note<'a>(
        &self,
        index: &mut Index,
        tree: &Tree,
        effects: impl Iterator<Item = &'a Effect>,
    ) {
        if self.is_empty() {
            return;
        }
        let mut again = BTreeSet::new();
        for e in effects {
            let Body::Changes(cs) = &e.body else { continue };
            for c in cs {
                match &c.change {
                    Change::Create { node, kind, .. }
                        if self.timed.contains_key(plain(kind.as_str())) =>
                    {
                        again.insert(*node);
                    }
                    Change::Set { node, .. } | Change::Rows { node, .. }
                        if index.ends.contains_key(node) =>
                    {
                        again.insert(*node);
                    }
                    Change::Remove { node } => {
                        index.forget(*node);
                        again.remove(node);
                    }
                    _ => {}
                }
            }
        }
        for id in again {
            match tree.handle(id).and_then(|h| tree.node(h)) {
                Some(n) => match self.pending(&n) {
                    Some(end) => index.set(id, end),
                    None => index.forget(id),
                },
                None => index.forget(id),
            }
        }
    }

    /// The thing `timed` ties to: the one its declared link names; none without one, or when that link's target is
    /// not of the sort the link's entry declares (`from: thing`: a room, a ground or a body ties nothing).
    pub fn place(&self, tree: &Tree, timed: Id) -> Option<Id> {
        let n = tree.handle(timed).and_then(|h| tree.node(h))?;
        let t = self.timed.get(plain(n.kind().as_str()))?;
        let other = tree
            .links_at(timed)
            .iter()
            .find(|e| tree.ty(e).as_str() == t.place)
            .map(|e| e.other)?;
        let Some(from) = &t.from else {
            return Some(other);
        };
        let kind = tree
            .handle(other)
            .and_then(|h| tree.node(h))?
            .kind()
            .clone();
        (self.owners.get(plain(kind.as_str())) == Some(from)).then_some(other)
    }

    /// Each holder of a role on `place` or on a thing in it, in tree order, then link order.
    pub fn holders(&self, tree: &Tree, place: Id) -> Vec<Holder> {
        let mut out = Vec::new();
        let Some(h) = tree.handle(place) else {
            return out;
        };
        let mut stack = vec![h];
        while let Some(h) = stack.pop() {
            let Some(n) = tree.node(h) else { continue };
            if let Some(kids) = tree.children(h) {
                stack.extend(kids.iter().rev().copied());
            }
            let kind = plain(n.kind().as_str());
            for e in tree.links_at(n.id()) {
                let ty = tree.ty(e);
                let Some(exit) = self
                    .exits
                    .get(ty.as_str())
                    .and_then(|x| x.iter().find(|x| x.kind == kind))
                else {
                    continue;
                };
                // The role's other end: a body, or a Soul whose body holds it.
                let (body, soul) = match body_of(tree, e.other) {
                    Some(b) => (b, e.other),
                    None => (e.other, soul_of(tree, e.other)),
                };
                out.push(Holder {
                    body,
                    soul,
                    thing: n.id(),
                    link: e.link,
                    role: ty.clone(),
                    form: exit.form.clone(),
                });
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

/// A body's Soul by its `souls:body-of` link; a body with none is its own (a world without joins).
fn soul_of(tree: &Tree, body: Id) -> Id {
    tree.links_at(body)
        .iter()
        .find(|e| tree.ty(e).as_str() == BODY_OF)
        .map_or(body, |e| e.other)
}

/// The body of `soul`, when `soul` is a Soul with one (not a node of the tree).
fn body_of(tree: &Tree, soul: Id) -> Option<Id> {
    if tree.handle(soul).is_some() {
        return None;
    }
    tree.links_at(soul)
        .iter()
        .find(|e| tree.ty(e).as_str() == BODY_OF)
        .map(|e| e.other)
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

/// The entry that tells `h` at its own node that its activity at `h.thing` ended with `timed`'s time (the forms' own
/// [`sim::forms::OVER`]: `{1: the thing, 2: why, 4: [role], 5: the timed thing}`).
pub fn told(tree: &Tree, timed: Id, h: &Holder, now: Micros) -> Option<Effect> {
    let audience = tree.handle(h.body).and_then(|t| tree.node(t))?.audience();
    let fields = BTreeMap::from([
        (1, h.thing.to_value()),
        (2, Cbor::Text(name(ENDED))),
        (4, Cbor::Array(vec![Cbor::Text(h.role.clone())])),
        (5, timed.to_value()),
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

/// The entry that tells `h` at its own node that the world did not let it out of its role at `timed`'s end, and why
/// ([`NOT_RELEASED`]: `{1: the thing, 2: why, 3: its words, 4: [role], 5: the timed thing}`).
pub fn not_released(
    tree: &Tree,
    timed: Id,
    h: &Holder,
    why: &str,
    words: &str,
    now: Micros,
) -> Option<Effect> {
    let audience = tree.handle(h.body).and_then(|t| tree.node(t))?.audience();
    let why = if why.contains(':') {
        why.to_owned()
    } else {
        format!("souls:{why}")
    };
    let fields = BTreeMap::from([
        (1, h.thing.to_value()),
        (
            2,
            Cbor::Text(Name::new(&why).unwrap_or_else(|| name(STILL_HELD))),
        ),
        (3, Cbor::Bytes(words.as_bytes().to_vec())),
        (4, Cbor::Array(vec![Cbor::Text(h.role.clone())])),
        (5, timed.to_value()),
    ]);
    Some(world_entry(
        h.body,
        audience,
        now,
        Vec::new(),
        NOT_RELEASED,
        fields,
    ))
}

/// The entry that writes `end` as acted on at `timed` ([`F_ENDED`], event [`ENDED`]: `{1: the timed thing, 2: the
/// thing it ties to, 3:` [`PASSED`] `when written without acting}`).
pub fn ended(
    tree: &Tree,
    timed: Id,
    end: Micros,
    place: Option<Id>,
    passed: bool,
    now: Micros,
) -> Option<Effect> {
    let audience = tree.handle(timed).and_then(|t| tree.node(t))?.audience();
    let set = Change::Set {
        node: timed,
        field: F_ENDED,
        to: Cbor::Uint(u64::try_from(end).ok()?),
        by: None,
    };
    let mut fields = BTreeMap::from([(1, timed.to_value())]);
    if let Some(p) = place {
        fields.insert(2, p.to_value());
    }
    if passed {
        fields.insert(3, Cbor::Text(name(PASSED)));
    }
    Some(world_entry(timed, audience, now, vec![set], ENDED, fields))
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

/// What the clock keeps about the ends it acts on, in memory only: a restart loses it and acts again from the tree.
#[derive(Default)]
pub struct Kept {
    /// The timed things, read from the tree at the clock's first tick and kept by each tick's changes.
    pub index: Option<Index>,
    /// When the world first acted on each timed thing's end, by the timed thing and its end.
    pub first: BTreeMap<(Id, Micros), Micros>,
    /// The holders told, by the timed thing and the role link.
    pub told: BTreeSet<(Id, Id)>,
    /// The exit started for each holder, by the timed thing and the role link: its intent and when.
    pub started: BTreeMap<(Id, Id), (Id, Micros)>,
    /// The last refusal of each holder's exit, by the timed thing and the role link: its name and words, and whether
    /// the holder was told of it.
    pub refused: BTreeMap<(Id, Id), (String, String, bool)>,
}

impl Kept {
    /// Kinds were defined or redefined (`more`, read into `ends`): a kind may now time things, or no longer, so the
    /// timed things are read again from the tree at the next tick. What the clock keeps of ends it acts on stays.
    pub fn redefined(&mut self, ends: &mut Ends, more: &Json) {
        ends.extend(more);
        self.index = None;
    }

    /// Keeps a refused start of the exit `key`: its name and words. Whether its holder is told now: at the second
    /// refusal of that name running, once (#8306: the first is asked again [`AGAIN`] later, and may go through).
    pub fn refuse(&mut self, key: (Id, Id), why: &str, words: &str) -> bool {
        let was = self.refused.get(&key).filter(|was| was.0 == why);
        let (again, told) = (was.is_some(), was.is_some_and(|was| was.2));
        self.refused
            .insert(key, (why.to_owned(), words.to_owned(), again));
        again && !told
    }

    /// Forgets all kept of `timed` but the holders in `held`: all of it once `held` is empty.
    pub fn keep(&mut self, timed: Id, held: &BTreeSet<Id>) {
        let keep = |(t, l): &(Id, Id)| *t != timed || held.contains(l);
        self.told.retain(keep);
        self.started.retain(|k, _| keep(k));
        self.refused.retain(|k, _| keep(k));
    }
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
                place: "x:place".into(),
                from: Some("thing".into())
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

    #[test]
    fn a_kind_redefined_to_time_its_things_is_read_again_from_the_tree() {
        let untimed = TIMED.replace(r#""ends": "place""#, r#""unit": "us""#);
        let mut ends = Ends::read(&Json::Obj(vec![(
            "x:notice".into(),
            parse(&untimed).unwrap(),
        )]));
        assert!(ends.is_empty(), "an end with no `ends` times nothing");
        let mut kept = Kept {
            index: Some(Index::default()),
            ..Kept::default()
        };
        kept.told.insert((
            Id::new(Scope([3; 16]), 1).unwrap(),
            Id::new(Scope([3; 16]), 2).unwrap(),
        ));
        kept.redefined(
            &mut ends,
            &Json::Obj(vec![("x:notice".into(), parse(TIMED).unwrap())]),
        );
        assert!(!ends.is_empty(), "the revision times its notices");
        assert!(
            kept.index.is_none(),
            "the timed things are read again at the next tick"
        );
        assert_eq!(kept.told.len(), 1, "what was told stays told");
        // And back: a revision that no longer times them takes the kind out.
        kept.index = Some(Index::default());
        kept.redefined(
            &mut ends,
            &Json::Obj(vec![("x:notice".into(), parse(&untimed).unwrap())]),
        );
        assert!(ends.is_empty() && kept.index.is_none());
    }

    #[test]
    fn the_index_gives_the_ends_due_by_time_and_forgets_one_done() {
        let s = Scope([2; 16]);
        let (a, b, c) = (
            Id::new(s, 1).unwrap(),
            Id::new(s, 2).unwrap(),
            Id::new(s, 3).unwrap(),
        );
        let mut i = Index::default();
        i.set(a, Some(30));
        i.set(b, Some(10));
        i.set(c, None);
        assert_eq!(i.due(20), vec![(b, 10)]);
        assert_eq!(i.due(30), vec![(b, 10), (a, 30)]);
        // A new end replaces the old; one done leaves the due list until it is read again.
        i.set(b, Some(40));
        assert_eq!(i.due(30), vec![(a, 30)]);
        i.done(a);
        assert!(i.due(100).iter().all(|(id, _)| *id != a));
        assert_eq!(i.len(), 3);
        i.forget(b);
        assert!(i.due(100).is_empty());
    }
}

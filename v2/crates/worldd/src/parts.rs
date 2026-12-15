//! A role's part (#6482): while a body holds a role's link on a thing, the role's entry says a `part`
//! (`{"act", "while", "on_beat"}`, `docs/soul-actions/entry-format.md`), and the part's `while` holds on the thing
//! (or is absent), the world keeps the part's act running for that body. This module is the derivation: the parts the
//! world's entries declare ([`Parts::read`], once at start) and, each tick, the parts due on the tree ([`Parts::due`]):
//! pure, tree and entries in, a list out. Nothing about a part is stored in the world: after a restart the parts due
//! are derived again from the links, the entries and the fields.
//!
//! The clock's [`crate::answers`] starts each due act through the forms' own start, as the body's own Soul, under an
//! intent minted from the role link's id and the tick ([`intent_id`]): its scope names the link ([`scope_of`]), its
//! counter the tick, so a second start in one tick cannot double it and every entry the act writes names the link as
//! its cause. What the clock keeps beside it ([`Kept`]) is a cache: the intent it started on each body, how its run
//! ended, and when a start was last refused, which a restart only loses.
//!
//! A part is the body's own form, or (#8301, `"on": "this"`) a form of the thing the role is held on, done at the
//! member's own place: its `hands_at` argument is given the point that place's hands work at (the slot's `hands_at`, a diner's bowl),
//! so what the form's move touches is the member's own.
//!
//! No kind, role or act is named here: every name comes from an entry.

use std::collections::{BTreeMap, BTreeSet};

use replica::encode::{Value as Cbor, encode};
use replica::ids::{Id, Scope, sha256};
use replica::rules::json::Value as Json;
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::plain;

/// A body's link to its Soul: a role held by the Soul (its entry's link `from: soul`) is found through it.
const BODY_OF: &str = "souls:body-of";

/// How long a refused start waits before the world asks again (#6482: no sooner than two seconds).
pub const AGAIN: Micros = 2_000_000;

/// How long a part's minted intent is good for: its act's own steps end it, never its expiry.
pub const LASTS: Micros = 24 * 3_600_000_000;

/// The value a part's `while` reads, and the value it holds for: by the field's type, as R2 reads a stored field.
#[derive(Clone, Debug, PartialEq, Eq)]
struct While {
    /// The field's number on the thing.
    n: u64,
    /// The field's type in the entry (`bool`, `int`, `enum`, ...).
    ty: String,
    /// The field's default, when the thing holds none.
    default: Option<Json>,
    is: Json,
}

/// Where a member of the role is while it holds its place.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Place {
    /// In one of the thing's own slots (`in: "this"`): a child of the thing.
    This,
    /// Near the thing (`in: "here"`): in the same place, within this many µm of its origin when the role says so.
    Here(Option<i64>),
    /// The role names no place.
    Any,
}

/// One role's part, on things of one kind.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Role {
    /// The plain kind of the thing the role is held on.
    kind: String,
    /// The body's own form the member does.
    act: String,
    on_beat: bool,
    cond: Option<While>,
    place: Place,
    /// #8301: the act is a form of the thing, not of the body.
    on_this: bool,
    /// #8301: the act's argument given the point its member's place works at, and that point by the place's slot number.
    reach: Option<(String, BTreeMap<u64, String>)>,
}

/// The parts the world's entries declare, by the role link's full type (`<namespace>:<role>`).
#[derive(Clone, Debug, Default)]
pub struct Parts {
    by_link: BTreeMap<String, Vec<Role>>,
    /// Whether some role with a part is held by a Soul rather than its body (its link is `from: soul`).
    souls: bool,
}

/// A part due on a body this tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub body: Id,
    /// The body's Soul: the act's actor.
    pub soul: Id,
    /// The thing the role is held on.
    pub thing: Id,
    /// The role's link: the act's cause.
    pub link: Id,
    /// The form to run: the body's own, or the thing's ([`Due::on`]).
    pub act: String,
    pub on_beat: bool,
    /// Whether the body stands in the role's place.
    pub placed: bool,
    /// The node whose form [`Due::act`] is: the body, or (#8301) the thing.
    pub on: Id,
    /// #8301: the act's argument and the point the member's place works at, given to it as a part's name.
    pub reach: Option<(String, String)>,
}

impl Parts {
    /// Reads every role's `part` from the world's entries (`{<kind>: <entry>}`), once. A part with no `act`, or whose
    /// `while` names no field of its entry, is left out (the format's check refuses both).
    pub fn read(entries: &Json) -> Parts {
        let mut out = Parts::default();
        for (kind, entry) in entries.obj().unwrap_or(&[]) {
            let Some(roles) = entry.get("roles").and_then(Json::obj) else {
                continue;
            };
            let ns = kind.split_once(':').map_or("world", |(n, _)| n);
            for (role, v) in roles {
                let Some(part) = v.get("part") else { continue };
                let Some(act) = part.get("act").and_then(Json::str) else {
                    continue;
                };
                let cond = match part.get("while") {
                    None => None,
                    Some(w) => {
                        let field = w.get("field").and_then(Json::str);
                        let def = field.and_then(|f| entry.get("state")?.get(f));
                        let n = def.and_then(|d| match d.get("n") {
                            Some(Json::Int(n)) => u64::try_from(*n).ok(),
                            _ => None,
                        });
                        let (Some(def), Some(n), Some(is)) = (def, n, w.get("is")) else {
                            continue;
                        };
                        Some(While {
                            n,
                            ty: def.get("type").and_then(Json::str).unwrap_or("").to_owned(),
                            default: def.get("default").cloned(),
                            is: is.clone(),
                        })
                    }
                };
                let places = v.get("places");
                let place = match places.and_then(|p| p.get("in")).and_then(Json::str) {
                    Some("this") => Place::This,
                    Some("here") => Place::Here(match places.and_then(|p| p.get("within_mm")) {
                        Some(Json::Int(mm)) => i64::try_from(*mm).ok().map(|mm| mm * 1000),
                        _ => None,
                    }),
                    _ => Place::Any,
                };
                // #8301: the act is a form of the thing; `hands_at` names its argument given each place's point.
                let on_this = part.get("on").and_then(Json::str) == Some("this");
                let reach = part.get("hands_at").and_then(Json::str).map(|arg| {
                    let by_slot = entry
                        .get("slots")
                        .and_then(Json::obj)
                        .unwrap_or(&[])
                        .iter()
                        .enumerate()
                        .filter_map(|(k, (_, s))| {
                            Some((
                                k as u64 + 1,
                                s.get("hands_at").and_then(Json::str)?.to_owned(),
                            ))
                        })
                        .collect();
                    (arg.to_owned(), by_slot)
                });
                let from = entry
                    .get("links")
                    .and_then(|l| l.get(role))
                    .and_then(|l| l.get("from"))
                    .and_then(Json::str);
                out.souls |= from == Some("soul");
                out.by_link
                    .entry(format!("{ns}:{role}"))
                    .or_default()
                    .push(Role {
                        kind: plain(kind).to_owned(),
                        act: act.to_owned(),
                        on_beat: part.get("on_beat") == Some(&Json::Bool(true)),
                        cond,
                        place,
                        on_this,
                        reach,
                    });
            }
        }
        out
    }

    /// Takes the parts of `more` too (#7309: an activity a creator defined after the start): each in place of the
    /// part its link had on things of the same kind, so a kind's newer revision is the one its things run.
    pub fn extend(&mut self, more: Parts) {
        for (link, roles) in more.by_link {
            let have = self.by_link.entry(link).or_default();
            for r in roles {
                have.retain(|h| h.kind != r.kind);
                have.push(r);
            }
        }
        self.souls |= more.souls;
    }

    /// Whether no entry declares a part: the clock then does nothing for parts.
    pub fn is_empty(&self) -> bool {
        self.by_link.is_empty()
    }

    /// The parts due on `bodies` on `tree`: each role link a body (or its Soul) holds on a thing whose kind's role
    /// says a part, whose `while` holds on the thing now. In body order, then link order, so a tick's starts are the
    /// same on every run.
    pub fn due(&self, tree: &Tree, bodies: impl Iterator<Item = Id>) -> Vec<Due> {
        let mut out = Vec::new();
        if self.is_empty() {
            return out;
        }
        let bodies: BTreeSet<Id> = bodies.collect();
        for body in bodies {
            // The body's own links, then, when a role is held by a Soul, its Soul's.
            let soul = self
                .souls
                .then(|| soul_of(tree, body))
                .filter(|s| *s != body);
            for end in std::iter::once(body).chain(soul) {
                for e in tree.links_at(end) {
                    let Some(roles) = self.by_link.get(tree.ty(e).as_str()) else {
                        continue;
                    };
                    let Some(thing) = tree.handle(e.other).and_then(|h| tree.node(h)) else {
                        continue;
                    };
                    let kind = plain(thing.kind().as_str());
                    let Some(role) = roles.iter().find(|r| r.kind == kind) else {
                        continue;
                    };
                    if !role.cond.as_ref().is_none_or(|c| c.holds(thing.fields())) {
                        continue;
                    }
                    // #8301: the point the member's own place works at, when it sits in a slot of the thing. A part
                    // that gives one and finds none (a member not in its place) is not placed, so it waits.
                    let in_slot = tree
                        .handle(body)
                        .and_then(|h| tree.node(h))
                        .filter(|n| n.parent() == Some(e.other))
                        .and_then(|n| n.slot());
                    let reach = role.reach.as_ref().map(|(arg, by_slot)| {
                        (arg.clone(), in_slot.and_then(|s| by_slot.get(&s)).cloned())
                    });
                    let reached = reach.as_ref().is_none_or(|(_, p)| p.is_some());
                    out.push(Due {
                        body,
                        soul: soul.unwrap_or_else(|| soul_of(tree, body)),
                        thing: e.other,
                        link: e.link,
                        act: role.act.clone(),
                        on_beat: role.on_beat,
                        placed: reached && placed(tree, body, e.other, &role.place),
                        on: if role.on_this { e.other } else { body },
                        reach: reach.and_then(|(arg, p)| Some((arg, p?))),
                    });
                }
            }
        }
        out
    }
}

impl While {
    /// Whether the thing's field (or the entry's default, when it holds none) is the value: a bool or an int by its
    /// number, an enum by its value's name.
    fn holds(&self, fields: &BTreeMap<u64, Cbor>) -> bool {
        let now = match fields.get(&self.n) {
            Some(v) => read(&self.ty, v),
            None => self.default.clone(),
        };
        now.as_ref() == Some(&self.is)
    }
}

/// A stored field as an entry writes its value.
fn read(ty: &str, v: &Cbor) -> Option<Json> {
    let int = match v {
        Cbor::Uint(n) => Some(i128::from(*n)),
        Cbor::Nint(n) => Some(-1 - i128::from(*n)),
        _ => None,
    };
    match (ty, v) {
        ("bool", _) => int.map(|n| Json::Bool(n != 0)),
        (_, Cbor::Text(name)) => {
            let s = name.as_str();
            Some(Json::Str(
                s.split_once(':').map_or(s, |(_, b)| b).to_owned(),
            ))
        }
        _ => int.map(Json::Int),
    }
}

/// #7943: whether `body` stands near `thing` in its place, within `within` µm ([`placed`]'s `here`): the one
/// definition of a near role's place, read by a role's part and by a member who left its seat (`acts`' ties).
pub(crate) fn placed_near(tree: &Tree, body: Id, thing: Id, within: i64) -> bool {
    placed(tree, body, thing, &Place::Here(Some(within)))
}

/// Whether `body` stands in the role's place on `thing`: in one of its slots, or near it in its place (the place the
/// thing stands in, or the one what it stands on stands in).
fn placed(tree: &Tree, body: Id, thing: Id, place: &Place) -> bool {
    let node = |id: Id| tree.handle(id).and_then(|h| tree.node(h));
    match place {
        Place::Any => true,
        Place::This => node(body).and_then(|n| n.parent()) == Some(thing),
        Place::Here(within) => {
            // A node and what it stands in, up to the zone's root, each with its parent.
            let up = |from: Id| {
                let mut out = Vec::new();
                let mut at = Some(from);
                while let Some(n) = at.and_then(node)
                    && out.len() < 64
                {
                    at = n.parent();
                    out.push((n.id(), at));
                }
                out
            };
            // The body (or the thing it sits in) and the thing (or the thing it stands on, #7241: a thing on a table)
            // walked up to their one place: the nearest pair under the same parent.
            let things = up(thing);
            let Some((n, t)) = up(body).into_iter().find_map(|(n, parent)| {
                let (t, _) = things
                    .iter()
                    .find(|(_, p)| parent.is_some() && *p == parent)?;
                Some((node(n)?, node(*t)?))
            }) else {
                return false;
            };
            let (Some(a), Some(b)) = (n.place(), t.place()) else {
                return within.is_none();
            };
            within.is_none_or(|w| {
                let (dx, dz) = (
                    i128::from(a.position.x - b.position.x),
                    i128::from(a.position.z - b.position.z),
                );
                dx * dx + dz * dz <= i128::from(w) * i128::from(w)
            })
        }
    }
}

/// A body's Soul by its `souls:body-of` link; a body with none is its own (a world without joins).
fn soul_of(tree: &Tree, body: Id) -> Id {
    tree.links_at(body)
        .iter()
        .find(|e| tree.ty(e).as_str() == BODY_OF)
        .map_or(body, |e| e.other)
}

/// The scope every intent a role link's part mints is in: the link's id, hashed under its own label. An entry caused
/// by an intent of this scope was caused by that link's part.
pub fn scope_of(link: Id) -> Scope {
    let bytes = encode(&link.to_value()).unwrap_or_default();
    let mut input = b"souls/worldd/part/".to_vec();
    input.extend(bytes);
    let mut s = [0u8; 16];
    s.copy_from_slice(&sha256(&input)[..16]);
    Scope(s)
}

/// The intent a role link's part starts its act under at tick `tick`: [`scope_of`] the link, counter the tick.
pub fn intent_id(link: Id, tick: u64) -> Option<Id> {
    Id::new(scope_of(link), tick)
}

/// What the clock keeps about the parts it started, in memory only: a restart loses it and derives the parts again.
#[derive(Default)]
pub struct Kept {
    /// The act each body's part was started under: its intent, its role link and when it started.
    pub started: BTreeMap<Id, (Id, Id, Micros)>,
    /// When a part's start was last refused on each body.
    pub refused: BTreeMap<Id, Micros>,
    /// How each started act's run ended, by its intent, until the clock reads it: done or not, and when.
    pub ended: BTreeMap<Id, (bool, Micros)>,
}

impl Kept {
    /// A run of the forms ended at `at` (`done`, or not): kept when it is a part's act, for [`waits`].
    pub fn ended(&mut self, intent: Id, done: bool, at: Micros) {
        if self.started.values().any(|(i, _, _)| *i == intent) {
            self.ended.insert(intent, (done, at));
        }
    }
}

/// Whether a part's act that started at `started` and ended at `ended` waits [`AGAIN`] before the part starts it
/// again, as a refused start does: one that ended within [`AGAIN`] of its start without finishing (its move refused as
/// it began, its entries refused, cut short), or that ended within the tick `tick` it started in, done or not (an act
/// with no steps, which would otherwise run every tick). A short act that finishes (a nod, a cheer) starts again at
/// once.
pub fn waits(started: Micros, ended: Micros, done: bool, tick: Micros) -> bool {
    let lasted = ended.saturating_sub(started);
    lasted < AGAIN && (!done || lasted <= tick)
}

#[cfg(test)]
mod tests {
    use super::*;
    use replica::effects::{
        Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, schema_hash,
    };
    use replica::encode::Name;
    use replica::pose::{Frame, Pose, Quat, Support, Vec3};
    use replica::rules::json::parse;
    use replica::world_model::{Audience, End};

    const ENTRIES: &str = r#"{
      "test:stage": {
        "state": {"on": {"n": 28, "type": "bool", "default": false}},
        "links": {"lead": {"n": 1, "from": "body"}, "member": {"n": 2, "from": "body"}},
        "roles": {
          "lead": {"need": "required", "places": {"in": "this", "slots": ["front"]}},
          "member": {"need": "optional", "part": {"act": "sway", "while": {"field": "on", "is": true}, "on_beat": true},
                     "places": {"in": "this", "slots": ["floor"]}},
          "now": {"stage": "on"}
        }
      },
      "test:ring": {
        "links": {"watcher": {"n": 1, "from": "body"}},
        "roles": {"watcher": {"need": "optional", "part": {"act": "nod"}, "places": {"in": "here", "within_mm": 2000}}}
      }
    }"#;

    fn id(n: u64) -> Id {
        Id::new(Scope([7; 16]), n).unwrap()
    }

    fn parts() -> Parts {
        Parts::read(&parse(ENTRIES).unwrap())
    }

    /// #6482: a part's act waits 2 s before it runs again only when it ended at once, or short of its end.
    #[test]
    fn an_act_ended_at_once_or_cut_short_waits_and_a_finished_one_does_not() {
        let tick = 50_000;
        assert!(
            waits(1_000_000, 1_000_000, true, tick),
            "done as it started"
        );
        assert!(
            waits(1_000_000, 1_050_000, true, tick),
            "done within its tick"
        );
        assert!(waits(1_000_000, 1_500_000, false, tick), "cut short");
        assert!(
            !waits(1_000_000, 1_500_000, true, tick),
            "a half-second act done"
        );
        assert!(
            !waits(1_000_000, 3_000_000, false, tick),
            "cut after a while"
        );
    }

    /// #7309: a creator's later definition of a kind takes its parts in place of the ones its kind had; another
    /// kind's under the same link are kept.
    #[test]
    fn a_later_definitions_parts_replace_its_kinds() {
        let mut p = parts();
        let later = r#"{"test:ring": {
          "links": {"watcher": {"n": 1, "from": "body"}},
          "roles": {"watcher": {"need": "optional", "part": {"act": "wave"}, "places": {"in": "here"}}}
        }}"#;
        p.extend(Parts::read(&parse(later).unwrap()));
        let acts: Vec<(&str, &str)> = p.by_link["test:watcher"]
            .iter()
            .map(|r| (r.kind.as_str(), r.act.as_str()))
            .collect();
        assert_eq!(acts, [("test:ring", "wave")]);
        assert_eq!(
            p.by_link["test:member"][0].act, "sway",
            "another link's part is kept"
        );
    }

    #[test]
    fn parts_are_read_by_their_role_links_type() {
        let p = parts();
        assert_eq!(
            p.by_link.keys().collect::<Vec<_>>(),
            ["test:member", "test:watcher"],
            "a role with no part and the now line are not parts"
        );
        let m = &p.by_link["test:member"][0];
        assert_eq!(
            (m.kind.as_str(), m.act.as_str(), m.on_beat),
            ("test:stage", "sway", true)
        );
        assert_eq!(m.place, Place::This);
        let w = &p.by_link["test:watcher"][0];
        assert_eq!((w.cond.clone(), w.on_beat), (None, false));
        assert_eq!(w.place, Place::Here(Some(2_000_000)));
    }

    #[test]
    fn a_while_reads_the_field_or_its_default() {
        let p = parts();
        let c = p.by_link["test:member"][0].cond.clone().unwrap();
        assert!(!c.holds(&BTreeMap::new()), "the default, false");
        assert!(c.holds(&BTreeMap::from([(28, Cbor::Uint(1))])));
        assert!(!c.holds(&BTreeMap::from([(28, Cbor::Uint(0))])));
        let named = While {
            n: 3,
            ty: "enum".into(),
            default: Some(Json::s("idle")),
            is: Json::s("going"),
        };
        assert!(!named.holds(&BTreeMap::new()));
        let going = Cbor::Text(Name::new("test:going").unwrap());
        assert!(named.holds(&BTreeMap::from([(3, going)])));
    }

    /// A tree with a stage (its field 28 as given), two bodies in it, one linked `member` and one `lead` on it, and a
    /// third body outside it, also linked `member`.
    fn tree(on: bool) -> Tree {
        let n = |s: &str| Name::new(s).unwrap();
        let full = |plain: &str, k: u8| format!("{plain}@1220{:0>64}", format!("{k:x}"));
        let (ground_k, stage_k, body_k) = (
            full("test:ground", 1),
            full("test:stage", 2),
            full("test:body", 3),
        );
        let root = id(0);
        let hash = replica::ids::Hash::of(replica::ids::Purpose::Fixture, b"souls/6482/1");
        let header = Header::read(
            &encode(&Cbor::Map(BTreeMap::from([
                (1, Cbor::Bytes(hash.to_bytes())),
                (2, Cbor::Bytes(schema_hash().to_bytes())),
                (3, Cbor::Bytes(root.scope().0.to_vec())),
                (4, root.to_value()),
                (5, Cbor::Uint(0)),
                (
                    6,
                    Cbor::Array(
                        [&ground_k, &stage_k, &body_k]
                            .iter()
                            .map(|k| Cbor::Text(n(k)))
                            .collect(),
                    ),
                ),
                (7, Cbor::Array(Vec::new())),
            ])))
            .unwrap(),
        )
        .unwrap();
        let pose = |node: Id, x: i64| Pose {
            frame: Frame { node, slot: None },
            position: Vec3::new(x, 0, 0),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: node,
                height: 0,
            },
        };
        let create = |node: Id, kind: &str, parent: Id, x: i64, fields: BTreeMap<u64, Cbor>| {
            Change::Create {
                node,
                kind: n(kind),
                pose: pose(parent, x),
                audience: Audience::Everyone,
                fields,
            }
        };
        let link = |l: Id, ty: &str, body: Id| Change::Link {
            link: l,
            ty: n(ty),
            ends: [body, id(1)],
            owner: End::Second,
            audience: Audience::Everyone,
        };
        let fields = BTreeMap::from([(28, Cbor::Uint(u64::from(on)))]);
        let changes = vec![
            create(id(1), &stage_k, root, 0, fields),
            create(id(2), &body_k, id(1), 0, BTreeMap::new()),
            create(id(3), &body_k, id(1), 0, BTreeMap::new()),
            create(id(4), &body_k, root, 5_000_000, BTreeMap::new()),
            link(id(10), "test:member", id(2)),
            link(id(11), "test:member", id(4)),
            link(id(12), "test:lead", id(3)),
        ];
        let e = Effect {
            envelope: Envelope {
                sequence: 0,
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: root,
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
            events: None,
            rest: Rest::new(),
        };
        let part = Part::read(
            &encode(&Cbor::Map(BTreeMap::from([
                (1, Cbor::Bytes(header.hash().to_bytes())),
                (2, Cbor::Array(vec![e.to_value()])),
            ])))
            .unwrap(),
        )
        .unwrap();
        let mut t = Tree::start(root, n(&ground_k));
        t.apply(&header, &part).unwrap();
        t
    }

    #[test]
    fn a_part_is_due_while_its_field_holds_for_each_holder_of_its_role() {
        let p = parts();
        let off = tree(false);
        assert!(p.due(&off, [id(2), id(3), id(4)].into_iter()).is_empty());
        let on = tree(true);
        let due = p.due(&on, [id(4), id(3), id(2)].into_iter());
        let seen: Vec<_> = due.iter().map(|d| (d.body, d.link, d.placed)).collect();
        assert_eq!(
            seen,
            [(id(2), id(10), true), (id(4), id(11), false)],
            "in body order; the lead's role has no part; a holder outside the thing is not in its place"
        );
        assert!(
            due.iter()
                .all(|d| d.act == "sway" && d.thing == id(1) && d.soul == d.body)
        );
    }

    /// #7914 review: a holder of a role near the thing (`in: here`) beyond the role's `within_mm` is not in its place,
    /// so its part is not run; one within it is. A join from beyond walks there first, but a member may walk off after.
    #[test]
    fn a_holder_beyond_its_roles_within_is_not_in_its_place() {
        let t = tree(true);
        // The third body stands 5 m from the stage, both on the ground.
        assert!(!placed(&t, id(4), id(1), &Place::Here(Some(2_000_000))));
        assert!(placed(&t, id(4), id(1), &Place::Here(Some(6_000_000))));
        assert!(placed(&t, id(4), id(1), &Place::Here(None)));
    }

    #[test]
    fn a_parts_intent_names_its_link_and_tick() {
        let (a, b) = (intent_id(id(10), 5).unwrap(), intent_id(id(10), 6).unwrap());
        assert_ne!(a, b, "one a tick");
        assert_eq!(a.scope(), scope_of(id(10)));
        assert_eq!(a.counter(), 5);
        assert_ne!(
            scope_of(id(10)),
            scope_of(id(11)),
            "each link its own scope"
        );
    }
}

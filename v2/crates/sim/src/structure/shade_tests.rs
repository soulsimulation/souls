//! A timber shade (the carpentry kinds, `content/kinds/carpentry/`): two bents stand in a marked site, a rail on each
//! side joins their tops, and a shade cloth rests on both rails. The rule reads the cloth as a part that rests on
//! bearing parts (it declares its joining link to the rail, which itself bears), so its build order and refusals come
//! from the kinds alone: a rail needs both bents standing, the cloth needs both rails, and nothing under the cloth
//! leaves while it is on. The rack kinds read as before. `cargo test -p sim shade -- --nocapture` prints each step.

use std::collections::BTreeMap;
use std::path::Path;

use replica::activity::{F_STATE, MEMBER};
use replica::apply::Replica;
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, schema_hash,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Minter, Purpose, Scope};
use replica::kinds::Kinds;
use replica::kinds::entry::entry_to_kind;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::world_model::{Audience, End};

use super::Structure;
use crate::commit::write_guarded;

const PLACE: &str =
    "souls:place@12200000000000000000000000000000000000000000000000000000000000000001";
const HOLD: &str = "test:hold@12200000000000000000000000000000000000000000000000000000000000000003";
/// A body, and a floor a part holds (racks T9), for the deck's checks.
pub(super) const WALKER: &str =
    "test:walker@12200000000000000000000000000000000000000000000000000000000000000002";
pub(super) const FLOOR: &str =
    "eden:floor@12200000000000000000000000000000000000000000000000000000000000000004";
const JOINT: &str = "mars:joint";

pub(super) fn n(s: &str) -> Name {
    Name::new(s).expect("a name")
}

fn without_roles(json: &str) -> String {
    let mut e = replica::rules::json::parse(json).expect("an entry");
    if let replica::rules::json::Value::Obj(o) = &mut e {
        // The structure reads what an entry stands on, not what it lets a body do there: an entry's forms (a
        // ladder's climb) are read elsewhere.
        o.retain(|(k, _)| k != "roles" && k != "forms");
    }
    e.to_json()
}

/// The construction and carpentry entries, loaded as a world with both would load them.
pub(super) struct Shade {
    pub(super) structure: Structure,
    pub(super) full: BTreeMap<&'static str, String>,
    pub(super) slots: BTreeMap<String, u64>,
    site: &'static str,
}

fn shade() -> Shade {
    shade_with(&[], "mars:shade_site")
}

/// The same with `extra` entries (a plain kind name and its entry's JSON) loaded beside them, and `site` the kind
/// whose slots the steps name.
pub(super) fn shade_with(extra: &[(&'static str, &str)], site: &'static str) -> Shade {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let mut files: Vec<(String, String)> = Vec::new();
    let mut texts: Vec<(String, String)> = Vec::new();
    for family in ["construction", "carpentry"] {
        for e in std::fs::read_dir(root.join(family)).expect("the kinds") {
            let p = e.expect("an entry").path();
            if p.extension().is_none_or(|x| x != "json") {
                continue;
            }
            let json = std::fs::read_to_string(&p).expect("read");
            let name = format!("{family}/{}", p.file_name().unwrap().to_string_lossy());
            texts.push((name.clone(), json.clone()));
            files.push((
                name,
                entry_to_kind(&without_roles(&json)).expect("an entry"),
            ));
        }
    }
    for (name, json) in extra {
        texts.push((format!("test/{name}"), (*json).to_owned()));
        files.push((
            format!("test/{name}"),
            entry_to_kind(&without_roles(json)).expect("an entry"),
        ));
    }
    files.sort();
    let sources: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let mut kinds = Kinds::default();
    kinds.load(&sources);
    assert!(kinds.refused().is_empty(), "{:?}", kinds.refused());
    let full_of = |plain: &str| {
        kinds
            .admits()
            .into_keys()
            .find(|k| k.starts_with(&format!("{plain}@")))
            .unwrap_or_else(|| panic!("{plain} loaded"))
    };
    let full: BTreeMap<&'static str, String> = [
        "mars:shade_site",
        "mars:timber_bent",
        "mars:timber_rail",
        "mars:shade_cloth",
        "mars:rack_upright",
        "mars:rack_beam",
        // E201: the two-bay plan's kinds.
        "mars:deck_row_2",
        "mars:rack_upright_12ft",
        "mars:deck_beam",
        "mars:two_by_four",
        "mars:plywood_sheet",
        "mars:stair_flight",
    ]
    .into_iter()
    .chain(extra.iter().map(|(name, _)| *name))
    .map(|k| (k, full_of(k)))
    .collect();
    let slots = kinds
        .get(&full[site])
        .unwrap()
        .slots
        .iter()
        .map(|(k, s)| (s.name.as_ref().unwrap().as_str().to_owned(), *k))
        .collect();
    Shade {
        structure: Structure::from_entries(&super::entries_of(&texts)),
        full,
        slots,
        site,
    }
}

fn header(zone: Id, s: &Shade) -> Vec<u8> {
    let mut kinds: Vec<Value> = [PLACE, HOLD, WALKER, FLOOR]
        .into_iter()
        .map(|k| Value::Text(n(k)))
        .collect();
    kinds.extend(s.full.values().map(|k| Value::Text(n(k))));
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/shade-structure/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(zone.scope().0.to_vec())),
        (4, zone.to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(kinds)),
        (7, Value::Array(Vec::new())),
    ]));
    encode(&v).expect("bytes")
}

pub(super) fn pose(parent: Id, slot: Option<u64>) -> Pose {
    Pose {
        frame: Frame { node: parent, slot },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: match slot {
            Some(_) => Support::Slot,
            None => Support::Surface {
                surface: parent,
                height: 0,
            },
        },
    }
}

fn effect(sequence: u64, node: Id, changes: Vec<Change>) -> Effect {
    Effect {
        envelope: Envelope {
            sequence,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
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
        events: None,
        rest: Rest::new(),
    }
}

fn part(header: &Header, effects: &[Effect]) -> Part {
    let v = Value::Map(BTreeMap::from([
        (1, Value::Bytes(header.hash().to_bytes())),
        (
            2,
            Value::Array(effects.iter().map(Effect::to_value).collect()),
        ),
    ]));
    Part::read(&encode(&v).expect("bytes")).expect("a part")
}

/// A world with the site in it, and the ids its steps use.
pub(super) struct World {
    pub(super) s: Shade,
    live: Replica,
    mint: Minter,
    site: Id,
    pub(super) bents: [Id; 2],
    pub(super) rails: [Id; 2],
    pub(super) cloth: Id,
    /// Each part's joints, (link, other end), as committed.
    joints: BTreeMap<Id, Vec<(Id, Id)>>,
    /// Each bent's hold: its activity and its members' links.
    holds: [Option<(Id, Vec<Id>)>; 2],
}

impl World {
    fn new() -> World {
        World::of(shade())
    }

    /// A world with `s`'s site in it.
    pub(super) fn of(s: Shade) -> World {
        let mut mint = Minter::new(Scope([0x5a; 16]));
        let mut id = || mint.mint().expect("an id");
        let root = id();
        let bytes = header(root, &s);
        let h = Header::read(&bytes).expect("a header");
        let mut live = Replica::start(&bytes).expect("a replica");
        let site = id();
        let (bents, rails, cloth) = ([id(), id()], [id(), id()], id());
        live.apply(&part(
            &h,
            &[effect(
                0,
                root,
                vec![Change::Create {
                    node: site,
                    kind: n(&s.full[s.site]),
                    pose: pose(root, None),
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                }],
            )],
        ))
        .expect("the site");
        World {
            s,
            live,
            mint,
            site,
            bents,
            rails,
            cloth,
            joints: BTreeMap::new(),
            holds: [None, None],
        }
    }

    pub(super) fn id(&mut self) -> Id {
        self.mint.mint().expect("an id")
    }

    /// #5374: what each empty place of the site waits on ([`Structure::waits`]), by place name, a part judged with
    /// the joins its plan lists (E201).
    pub(super) fn waits(&self) -> BTreeMap<String, Vec<String>> {
        let tree = self.live.tree();
        let name = |k: u64| {
            self.s
                .slots
                .iter()
                .find(|(_, v)| **v == k)
                .map_or_else(|| k.to_string(), |(s, _)| s.clone())
        };
        self.s
            .structure
            .waits(tree, self.site)
            .expect("an assembly")
            .into_iter()
            .map(|(k, v)| (name(k), v.into_iter().map(name).collect()))
            .collect()
    }

    /// A place's name by its number.
    fn place_name(&self, k: u64) -> String {
        self.s
            .slots
            .iter()
            .find(|(_, v)| **v == k)
            .map_or_else(|| k.to_string(), |(s, _)| s.clone())
    }

    /// #5453: what keeps each filled place of the site filled ([`Structure::keeps`]), by place name, each list sorted by
    /// name.
    pub(super) fn keeps(&self) -> BTreeMap<String, Vec<String>> {
        self.s
            .structure
            .keeps(self.live.tree(), self.site)
            .expect("an assembly")
            .into_iter()
            .map(|(k, v)| {
                let mut names: Vec<String> = v.into_iter().map(|p| self.place_name(p)).collect();
                names.sort();
                (self.place_name(k), names)
            })
            .collect()
    }

    /// The part in each filled place of the site, by place name.
    fn filled(&self) -> BTreeMap<String, Id> {
        let tree = self.live.tree();
        let h = tree.handle(self.site).expect("the site");
        tree.children(h)
            .unwrap_or(&[])
            .iter()
            .filter_map(|c| tree.node(*c))
            .filter_map(|n| Some((self.place_name(n.slot()?), n.id())))
            .collect()
    }

    /// Whether `part` taken out of the site would be taken by the rule, as [`Structure::check`] judges it on the tree
    /// as it is, nothing written: its joints undone, what it holds (its holds) removed, and it removed, in one change,
    /// each read from the tree.
    fn judge_take_out(&mut self, part: Id) -> Result<(), (String, String)> {
        let tree = self.live.tree();
        let h = tree.handle(part).expect("the part");
        let mut changes: Vec<Change> = tree
            .links_of(h)
            .unwrap_or(&[])
            .iter()
            .filter(|e| self.s.structure.joint(tree.ty(e).as_str()))
            .map(|e| Change::Unlink { link: e.link })
            .collect();
        changes.extend(
            tree.children(h)
                .unwrap_or(&[])
                .iter()
                .filter_map(|c| tree.node(*c))
                .map(|n| Change::Remove { node: n.id() }),
        );
        changes.push(Change::Remove { node: part });
        self.judge(changes)
    }

    /// #5453 (task 1, (a)): at this stage, a take-out of the part in every filled place is taken by the rule exactly
    /// when [`World::keeps`] lists nothing for its place; a refused one is refused `support.none` or `support.holders`
    /// naming first a part in a place it lists. Every filled place is stated, and no empty one. Returns the keeps.
    pub(super) fn keeps_agree(&mut self, stage: &str) -> BTreeMap<String, Vec<String>> {
        let keeps = self.keeps();
        let filled = self.filled();
        println!("{stage}: keeps {keeps:?}");
        assert_eq!(
            keeps.keys().collect::<Vec<_>>(),
            filled.keys().collect::<Vec<_>>(),
            "{stage}: every filled place stated, and only those"
        );
        for (place, part) in &filled {
            let kept = &keeps[place];
            let named = |p: &String| {
                let id = filled[p];
                let tree = self.live.tree();
                let kind = tree.node(tree.handle(id).expect("live")).expect("a node");
                format!(
                    "{} {}",
                    replica::world_model::plain(kind.kind().as_str()),
                    replica::world_model::show(id)
                )
            };
            let names: Vec<String> = kept.iter().map(named).collect();
            match (self.judge_take_out(*part), kept.is_empty()) {
                (Ok(()), true) => {}
                (Err((name, detail)), false) => {
                    println!("{stage}: {place} out: refused {name}: {detail}");
                    assert!(
                        ["support.none", "support.holders"].contains(&name.as_str()),
                        "{stage}, {place}: {name}: {detail}"
                    );
                    assert!(
                        names.iter().any(|n| detail.starts_with(n.as_str())),
                        "{stage}, {place}: {detail} names first one of {kept:?}"
                    );
                }
                (verdict, _) => panic!("{stage}, {place}: keeps {kept:?}, the rule {verdict:?}"),
            }
        }
        keeps
    }

    /// Commits `changes` through the rule (`write_guarded`); a refusal changes nothing.
    pub(super) fn write(&mut self, node: Id, changes: Vec<Change>) -> Result<(), (String, String)> {
        self.write_all(vec![(node, changes)])
    }

    /// Commits each node's changes, written by that node, as one part through the rule.
    fn write_all(&mut self, by: Vec<(Id, Vec<Change>)>) -> Result<(), (String, String)> {
        let before = (self.live.version(), self.live.tree().to_state());
        let seq = self.live.version();
        let es: Vec<Effect> = by
            .into_iter()
            .zip(seq..)
            .map(|((node, changes), k)| effect(k, node, changes))
            .collect();
        match write_guarded(&mut self.live, &es, &self.s.structure) {
            Ok(_) => Ok(()),
            Err(r) => {
                assert_eq!(
                    (self.live.version(), self.live.tree().to_state()),
                    before,
                    "a refusal changes nothing"
                );
                Err((r.name.to_owned(), r.detail))
            }
        }
    }

    /// `part` of `kind` put in the site's `slot`, joined to `to`.
    pub(super) fn put(
        &mut self,
        part: Id,
        kind: &str,
        slot: &str,
        to: &[Id],
    ) -> Result<(), (String, String)> {
        let mut changes = vec![Change::Create {
            node: part,
            kind: n(&self.s.full[kind]),
            pose: pose(self.site, Some(self.s.slots[slot])),
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }];
        let mut js = Vec::new();
        for other in to {
            let link = self.id();
            changes.push(Change::Link {
                link,
                ty: n(JOINT),
                ends: [part, *other],
                owner: End::First,
                audience: Audience::Everyone,
            });
            js.push((link, *other));
        }
        self.write(self.site, changes)?;
        self.joints.insert(part, js);
        Ok(())
    }

    /// Two parts put in the site's slots in one change, joined to each other.
    pub(super) fn put_both(
        &mut self,
        x: (Id, &str, &str),
        y: (Id, &str, &str),
    ) -> Result<(), (String, String)> {
        let mut changes = Vec::new();
        for (part, kind, slot) in [x, y] {
            changes.push(Change::Create {
                node: part,
                kind: n(&self.s.full[kind]),
                pose: pose(self.site, Some(self.s.slots[slot])),
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            });
        }
        let link = self.id();
        changes.push(Change::Link {
            link,
            ty: n(JOINT),
            ends: [x.0, y.0],
            owner: End::First,
            audience: Audience::Everyone,
        });
        self.write(self.site, changes)
    }

    /// A bent raised into `slot` and held by `crew` (a started hold under it, its members linked).
    pub(super) fn raise(
        &mut self,
        k: usize,
        slot: &str,
        crew: usize,
    ) -> Result<(), (String, String)> {
        let bent = self.bents[k];
        let mut changes = vec![Change::Create {
            node: bent,
            kind: n(&self.s.full["mars:timber_bent"]),
            pose: pose(self.site, Some(self.s.slots[slot])),
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }];
        let act = self.id();
        changes.extend(self.hold_changes(bent, act, crew));
        self.write(self.site, changes)?;
        Ok(())
    }

    fn hold_changes(&mut self, bent: Id, act: Id, crew: usize) -> Vec<Change> {
        let mut changes = vec![Change::Create {
            node: act,
            kind: n(HOLD),
            pose: pose(bent, None),
            audience: Audience::Everyone,
            fields: BTreeMap::from([(F_STATE, Value::Uint(2))]),
        }];
        let mut links = Vec::new();
        for _ in 0..crew {
            let (body, link) = (self.id(), self.id());
            changes.push(Change::Link {
                link,
                ty: n(MEMBER),
                ends: [body, act],
                owner: End::Second,
                audience: Audience::Everyone,
            });
            links.push(link);
        }
        let k = usize::from(self.bents[1] == bent);
        self.holds[k] = Some((act, links));
        changes
    }

    /// A part of standing kind `kind` raised into the site's `slot` and held by `crew` (E201: any standing kind): the
    /// hold's activity, for [`World::let_go`].
    pub(super) fn stand(
        &mut self,
        part: Id,
        kind: &str,
        slot: &str,
        crew: usize,
    ) -> Result<Id, (String, String)> {
        let act = self.id();
        let mut changes = vec![Change::Create {
            node: part,
            kind: n(&self.s.full[kind]),
            pose: pose(self.site, Some(self.s.slots[slot])),
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }];
        changes.push(Change::Create {
            node: act,
            kind: n(HOLD),
            pose: pose(part, None),
            audience: Audience::Everyone,
            fields: BTreeMap::from([(F_STATE, Value::Uint(2))]),
        });
        for _ in 0..crew {
            let (body, link) = (self.id(), self.id());
            changes.push(Change::Link {
                link,
                ty: n(MEMBER),
                ends: [body, act],
                owner: End::Second,
                audience: Audience::Everyone,
            });
        }
        self.write(self.site, changes)?;
        Ok(act)
    }

    /// Every holder of hold `act` lets go: it ends.
    pub(super) fn let_go(&mut self, act: Id) -> Result<(), (String, String)> {
        self.write(act, vec![Change::Remove { node: act }])
    }

    /// The site's filled places whose standing parts are braced now ([`Structure::braced`]), by place name.
    pub(super) fn braced(&self) -> Vec<String> {
        let name = |k: u64| {
            self.s
                .slots
                .iter()
                .find(|(_, v)| **v == k)
                .map_or_else(|| k.to_string(), |(s, _)| s.clone())
        };
        self.s
            .structure
            .braced(self.live.tree(), self.site)
            .expect("an assembly")
            .into_iter()
            .map(name)
            .collect()
    }

    /// Whether `changes` (written by the site) would be taken by the rule, as [`Structure::check`] judges them on the
    /// tree as it is; nothing is written.
    pub(super) fn judge(&mut self, changes: Vec<Change>) -> Result<(), (String, String)> {
        let e = effect(self.live.version(), self.site, changes);
        self.s
            .structure
            .check(self.live.tree(), &[e])
            .map_err(|r| (r.name.to_owned(), r.detail))
    }

    /// #8774: what a move of `thing` away is refused with, each of `standing` (a body, the node it stands on) as given.
    pub(super) fn stood_on(&self, thing: Id, standing: &[(Id, Id)]) -> Option<(String, String)> {
        let e = effect(
            self.live.version(),
            thing,
            vec![Change::Remove { node: thing }],
        );
        crate::slots::thing_stood_on(self.live.tree(), &[e], standing.iter().copied())
            .map(|r| (r.name.to_owned(), r.detail))
    }

    /// The site's node.
    pub(super) fn site(&self) -> Id {
        self.site
    }

    /// A hold taken up again on a standing bent.
    fn hold(&mut self, k: usize) -> Result<(), (String, String)> {
        let (bent, act) = (self.bents[k], self.id());
        let changes = self.hold_changes(bent, act, 1);
        self.write(bent, changes)
    }

    /// Every holder of bent `k` lets go: its hold ends.
    pub(super) fn release(&mut self, k: usize) -> Result<(), (String, String)> {
        let (act, _) = self.holds[k].clone().expect("held");
        self.write(act, vec![Change::Remove { node: act }])?;
        self.holds[k] = None;
        Ok(())
    }

    /// `part` taken out of the site: its joints undone (each by the part that owns it, the cloth's to a rail
    /// included) and the part removed, in one change.
    pub(super) fn take_out(&mut self, part: Id) -> Result<(), (String, String)> {
        self.take_out_and(part, Vec::new())
    }

    /// As [`World::take_out`], with `first` written before the part goes, each node's changes by that node (what the
    /// part holds removed with it).
    pub(super) fn take_out_and(
        &mut self,
        part: Id,
        first: Vec<(Id, Vec<Change>)>,
    ) -> Result<(), (String, String)> {
        let mut changes: Vec<Change> = Vec::new();
        for (owner, js) in &self.joints {
            for (link, other) in js {
                if *owner == part || *other == part {
                    changes.push(Change::Unlink { link: *link });
                }
            }
        }
        // A bent goes with its holders' hold, written by the hold: they carry it out.
        let mut by = first;
        for (k, bent) in self.bents.iter().enumerate() {
            if *bent == part
                && let Some((act, _)) = &self.holds[k]
            {
                by.push((*act, vec![Change::Remove { node: *act }]));
            }
        }
        changes.push(Change::Remove { node: part });
        by.push((part, changes));
        self.write_all(by)?;
        for k in 0..2 {
            if self.bents[k] == part {
                self.holds[k] = None;
            }
        }
        self.joints.remove(&part);
        for js in self.joints.values_mut() {
            js.retain(|(_, other)| *other != part);
        }
        Ok(())
    }
}

pub(super) fn refused(r: Result<(), (String, String)>, name: &str, says: &str, step: &str) {
    match r {
        Err((got, detail)) => {
            println!("{step}: refused {got}: {detail}");
            assert_eq!(got, name, "{step}: {detail}");
            assert!(detail.contains(says), "{step}: {detail} names {says}");
        }
        Ok(()) => panic!("{step}: accepted, want {name}"),
    }
}

pub(super) fn accepted(r: Result<(), (String, String)>, step: &str) {
    println!("{step}: accepted");
    if let Err((name, detail)) = r {
        panic!("{step}: refused {name}: {detail}");
    }
}

#[test]
fn shade_kinds_read_as_a_bay_two_standing_two_bearing_and_one_resting_the_rack_as_before() {
    let s = shade();
    let (bays, standing, bearing) = s.structure.kinds();
    println!("bays {bays:?}\nstanding {standing:?}\nbearing or resting {bearing:?}");
    assert!(s.structure.is_assembly("mars:shade_site"));
    assert!(s.structure.is_assembly("mars:rack_bay"));
    assert!(s.structure.stands("mars:timber_bent"));
    assert!(s.structure.bears("mars:timber_rail"));
    assert!(
        !s.structure.stands("mars:timber_rail"),
        "the cloth rests on a rail; the rail still bears"
    );
    assert!(s.structure.rests("mars:shade_cloth"));
    assert!(s.structure.is_crew("mars:carry_activity"));
    // the rack's reading is unchanged
    assert!(s.structure.stands("mars:rack_upright"));
    assert!(s.structure.bears("mars:rack_beam"));
    assert!(!s.structure.rests("mars:rack_beam"));
    // connectors: a rail mates a bent, the cloth a rail, the cloth never a bent
    assert!(
        s.structure
            .mates("mars:timber_rail", "mars:timber_bent")
            .is_ok()
    );
    assert!(
        s.structure
            .mates("mars:shade_cloth", "mars:timber_rail")
            .is_ok()
    );
    assert!(
        s.structure
            .mates("mars:shade_cloth", "mars:timber_bent")
            .is_err()
    );
    assert!(
        s.structure
            .mates("mars:timber_rail", "mars:rack_upright")
            .is_err()
    );
}

#[test]
fn shade_builds_in_order_and_refuses_each_step_out_of_it_then_comes_down_in_reverse() {
    let mut w = World::new();
    let [a, b] = w.bents;
    let [rl, rr] = w.rails;
    let cloth = w.cloth;
    // Build.
    refused(
        w.put(rl, "mars:timber_rail", "rail_l", &[]),
        "support.none",
        "would hang by nothing",
        "1. a rail before any bent stands",
    );
    accepted(w.raise(0, "bent_a", 1), "2. bent a raised, one holding it");
    refused(
        w.put(rl, "mars:timber_rail", "rail_l", &[a]),
        "support.none",
        "it needs 2 joined to parts that stand",
        "3. a rail with one bent standing",
    );
    accepted(w.raise(1, "bent_b", 1), "4. bent b raised, one holding it");
    refused(
        w.put(cloth, "mars:shade_cloth", "cloth", &[]),
        "support.none",
        "would rest on nothing",
        "5. the cloth before any rail",
    );
    refused(
        w.release(0),
        "support.none",
        "held by nobody",
        "6. bent a let go before the rails brace it",
    );
    accepted(
        w.put(rl, "mars:timber_rail", "rail_l", &[a, b]),
        "7. the left rail across both bents",
    );
    refused(
        w.put(cloth, "mars:shade_cloth", "cloth", &[rl]),
        "support.none",
        "it needs 2 joined to parts that are held up",
        "8. the cloth on one rail",
    );
    accepted(
        w.put(rr, "mars:timber_rail", "rail_r", &[a, b]),
        "9. the right rail across both bents",
    );
    accepted(w.release(0), "10. bent a let go: braced by both rails");
    accepted(w.release(1), "11. bent b let go: the frame stands unheld");
    accepted(
        w.put(cloth, "mars:shade_cloth", "cloth", &[rl, rr]),
        "12. the cloth on both rails",
    );
    // Take-down.
    refused(
        w.take_out(rl),
        "support.none",
        "would rest on",
        "13. a rail out from under the cloth",
    );
    accepted(w.take_out(cloth), "14. the cloth off first");
    refused(
        w.take_out(rl),
        "support.none",
        "held by nobody",
        "15. a rail out while nobody holds the bents",
    );
    accepted(w.hold(0), "16. a holder on bent a");
    accepted(w.hold(1), "17. a holder on bent b");
    accepted(w.take_out(rl), "18. the left rail out");
    accepted(w.take_out(rr), "19. the right rail out");
    accepted(w.take_out(a), "20. bent a carried out by its holder's crew");
    accepted(w.take_out(b), "21. bent b carried out");
}

/// #5453 (task 1): the timber shade, not a rack. What keeps each filled place agrees with a real take-out at three
/// stages, and says the shade's rule: the cloth is kept by nothing and leaves first; each rail is kept by the cloth and
/// by the bents it braces (and so by all that stands on them); a bent is kept by its rails while nobody holds it.
#[test]
fn shade_keeps_agree_with_a_real_take_out_at_three_stages() {
    let mut w = World::new();
    let [a, b] = w.bents;
    let [rl, rr] = w.rails;
    let cloth = w.cloth;
    let list = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    accepted(w.raise(0, "bent_a", 1), "bent a raised, one holding it");
    accepted(w.raise(1, "bent_b", 1), "bent b raised, one holding it");
    accepted(w.put(rl, "mars:timber_rail", "rail_l", &[a, b]), "rail l");
    let keeps = w.keeps_agree("bents held, the left rail");
    assert_eq!(keeps["rail_l"], list(&[]), "held bents: the rail may go");
    assert_eq!(keeps["bent_a"], list(&["rail_l"]), "the rail hangs on it");
    accepted(w.put(rr, "mars:timber_rail", "rail_r", &[a, b]), "rail r");
    accepted(w.release(0), "bent a let go");
    accepted(w.release(1), "bent b let go");
    let keeps = w.keeps_agree("both rails, the bents let go");
    // A rail out leaves both bents unbraced, and the other rail on two bents that stand no more.
    assert_eq!(keeps["rail_l"], list(&["bent_a", "bent_b", "rail_r"]));
    assert_eq!(keeps["bent_a"], list(&["bent_b", "rail_l", "rail_r"]));
    accepted(
        w.put(cloth, "mars:shade_cloth", "cloth", &[rl, rr]),
        "the cloth",
    );
    let keeps = w.keeps_agree("the cloth on");
    assert_eq!(keeps["cloth"], list(&[]), "the cloth leaves first");
    assert_eq!(
        keeps["rail_l"],
        list(&["bent_a", "bent_b", "cloth", "rail_r"])
    );
    assert_eq!(
        keeps["rail_r"],
        list(&["bent_a", "bent_b", "cloth", "rail_l"])
    );
    assert_eq!(
        keeps["bent_b"],
        list(&["bent_a", "cloth", "rail_l", "rail_r"])
    );
}

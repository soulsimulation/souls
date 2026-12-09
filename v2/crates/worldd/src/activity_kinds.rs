//! The activity kinds a world's kinds declare (C30, #3556), worked out from their entries: the entries a world starts
//! with, and the activities a creator defines in it (#7307, #7309), by the same reading.

use replica::activity::{ActivityKind, Role, RoleLink};
use replica::bodies::{Class, Want};
use replica::encode::{Name, to_hex};
use replica::ids::sha256;
use replica::moves::Move;
use replica::pose::Vec3;
use replica::rules::json::Value as Json;
use replica::world_model::plain;
use std::collections::BTreeMap;

/// The activity kinds a world's entries declare (C30, #3556): one for each entry whose `roles` (SA-G1a) name two or
/// more roles (B5 refuses a kind of one), `<entry kind>_activity`, pinned by the hash of its entry's roles. A role
/// is `<namespace>:<role>`, standing at its entry's first slot (`souls:here` when it has none) and claiming one hand,
/// so a member walks, sits and talks while it plays; an offer lapses after the kind's `lasts_s`, else a minute (three
/// for a kind whose members stand in a shape, #6481), and a leave takes at most 0.4 s, as a conversation's. A role's `move` (0.134 T1) names a content move, `souls:<move>`, its member aims at the other
/// member when the activity starts. The `now` line (SA-G1b) and `lasts_s` are not roles.
pub fn activity_kinds(entries: &[(String, Json)]) -> Result<Vec<ActivityKind>, String> {
    let mut by_kind = BTreeMap::new();
    for (kind, entry) in entries {
        let Some(roles) = entry.get("roles").and_then(Json::obj) else {
            continue;
        };
        let roles: Vec<_> = roles
            .iter()
            .filter(|(n, v)| n != "now" && v.obj().is_some())
            .collect();
        if roles.len() < 2 {
            continue;
        }
        let ns = kind.split_once(':').map_or("world", |(n, _)| n);
        let mut out = Vec::new();
        // 0.134 T3: a role's link's `most` is how many take it (a dance's offer, to several); `on_beat` puts its move
        // on the world's beat.
        let (mut most, mut beat, mut follows) = (0, false, None);
        for (role, v) in &roles {
            most += match entry
                .get("links")
                .and_then(|l| l.get(role))
                .and_then(|l| l.get("most"))
            {
                Some(Json::Int(n)) => usize::try_from(*n).map_err(|_| "a role's most")?,
                _ => 1,
            };
            beat |= v.get("on_beat") == Some(&Json::Bool(true));
            // 0.135 G2: the role that follows the other's member.
            if v.get("follows") == Some(&Json::Bool(true)) {
                follows = Some(Name::new(&format!("{ns}:{role}")).ok_or("a role's name")?);
            }
            // A role in the activity's own slots (`this`) is placed in its first; one near it (`here`) is not.
            let slot = v
                .get("places")
                .filter(|p| p.get("in").and_then(Json::str) == Some("this"))
                .and_then(|p| p.get("slots"))
                .and_then(Json::arr)
                .and_then(|s| s.first())
                .and_then(Json::str);
            let place = slot.map_or("souls:here".to_owned(), |s| format!("{ns}:{s}"));
            let mv = match v.get("move") {
                None => None,
                Some(m) => {
                    let m = m.str().ok_or("a role's move is a name")?;
                    Some(Name::new(&format!("souls:{m}")).ok_or("a role's move")?)
                }
            };
            // 0.135 G3: where its members stand, from its slots in the activity's own frame (a slot's stand point,
            // else the slot itself), mm to µm, in the order its places list them; and, for a role near the activity
            // (`here`), how near its middle a member is walked to its stand (`within_mm`).
            let mm = |v: Option<&Json>| match v {
                Some(Json::Int(n)) => i64::try_from(*n).ok().map(|n| n * 1000),
                _ => None,
            };
            let within = v.get("places").and_then(|p| mm(p.get("within_mm")));
            let stands = match v.get("places") {
                Some(p) => p
                    .get("slots")
                    .and_then(Json::arr)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(Json::str)
                    .filter_map(|slot| {
                        let s = entry.get("slots")?.get(slot)?;
                        let at = s
                            .get("stand")
                            .and_then(Json::str)
                            .and_then(|n| entry.get("points")?.get(n))
                            .unwrap_or(s);
                        let a = at.get("at_mm")?.arr()?;
                        let yaw = match at.get("yaw_mdeg") {
                            Some(Json::Int(n)) => i64::try_from(*n).ok()?,
                            _ => 0,
                        };
                        Some((Vec3::new(mm(a.first())?, mm(a.get(1))?, mm(a.get(2))?), yaw))
                    })
                    .collect(),
                None => Vec::new(),
            };
            // #6481: a shape sized by the count of its members (`places.shape`, `apart_mm`, `facing`), in place of
            // slots; its facing is its shape's own when the entry gives none.
            let shape = match v.get("places").and_then(|p| p.get("shape")) {
                None => None,
                Some(sh) => {
                    use replica::arrange::{Arrange, Facing, Shape};
                    const FACING: &str = "a role's facing is front, centre or partner (pairs)";
                    let p = v.get("places").ok_or("a role's places")?;
                    let shape = match sh.str() {
                        Some("ring") => Shape::Ring,
                        Some("rows") => Shape::Rows,
                        Some("line") => Shape::Line,
                        Some("pairs") => Shape::Pairs,
                        _ => return Err("a role's shape is ring, rows, line or pairs".into()),
                    };
                    let facing = match p.get("facing").and_then(Json::str) {
                        None if shape == Shape::Ring => Facing::Centre,
                        None if shape == Shape::Pairs => Facing::Partner,
                        None | Some("front") => Facing::Front,
                        Some("centre") => Facing::Centre,
                        Some("partner") if shape == Shape::Pairs => Facing::Partner,
                        _ => return Err(FACING.into()),
                    };
                    Some(Arrange {
                        shape,
                        apart: mm(p.get("apart_mm")),
                        row: mm(p.get("row_mm")),
                        facing,
                    })
                }
            };
            // B10 (#4239): a role is one of the entry's links (SA-G1a); a member holds it on the entry's own thing
            // while it is a member of an activity offered or proposed there.
            let link = match entry
                .get("links")
                .and_then(|l| l.get(role))
                .and_then(|l| l.get("from"))
                .and_then(Json::str)
            {
                Some(from @ ("body" | "soul")) => Some(RoleLink {
                    ty: Name::new(&replica::audience::link_type(kind, role))
                        .ok_or("a role's link")?,
                    soul: from == "soul",
                    on: kind.clone(),
                    most: match entry
                        .get("links")
                        .and_then(|l| l.get(role))
                        .and_then(|l| l.get("most"))
                    {
                        Some(Json::Int(n)) => u64::try_from(*n).ok(),
                        _ => None,
                    },
                }),
                _ => None,
            };
            // #6373: how many it needs to start (`least`; else none when `optional`, one otherwise) and whether its
            // members are turned to face the others (`turns: false` when hands hold a load).
            let least = match v.get("least") {
                Some(Json::Int(n)) => usize::try_from(*n).map_err(|_| "a role's least")?,
                Some(_) => return Err("a role's least is a whole number".into()),
                None => usize::from(v.get("need").and_then(Json::str) != Some("optional")),
            };
            let turns = v.get("turns") != Some(&Json::Bool(false));
            out.push(Role {
                name: Name::new(&format!("{ns}:{role}")).ok_or("a role's name")?,
                place: Name::new(&place).ok_or("a role's place")?,
                claims: vec![Want::One(Class::Manipulator)],
                mv,
                stands,
                shape,
                within,
                link,
                least,
                turns,
            });
        }
        // 0.135 G3: the stands its roles resolve to (from the entry's slots and points) are part of what is pinned; a
        // kind whose roles name none keeps the pin of its roles alone.
        let stands = if out.iter().any(|r| !r.stands.is_empty()) {
            let role = |r: &Role| {
                r.stands
                    .iter()
                    .map(|(p, yaw)| format!("{},{},{},{yaw}", p.x, p.y, p.z))
                    .collect::<Vec<_>>()
                    .join(";")
            };
            format!(
                "/stands/{}",
                out.iter().map(role).collect::<Vec<_>>().join("|")
            )
        } else {
            String::new()
        };
        // #6481: so is each role's shape; a kind with none keeps its pin.
        let shapes = if out.iter().any(|r| r.shape.is_some()) {
            let role = |r: &Role| r.shape.map_or(String::new(), |a| format!("{a:?}"));
            format!(
                "/shapes/{}",
                out.iter().map(role).collect::<Vec<_>>().join("|")
            )
        } else {
            String::new()
        };
        let pin = to_hex(&sha256(
            format!(
                "souls/activity/{kind}/{}{stands}{shapes}",
                Json::Obj(roles.into_iter().cloned().collect()).to_json()
            )
            .as_bytes(),
        ));
        let name = Name::new(&format!("{kind}_activity@1220{pin}")).ok_or("an activity's name")?;
        // #6481: how long a proposal lasts, as the kind says (`roles.lasts_s`, a member of its activity section as
        // `now` is); else three minutes for a kind with a shape (an agent's turn often takes longer than a minute),
        // one for the rest.
        const LASTS: &str = "a kind's lasts_s is a whole number of seconds above zero";
        let lasts_s: i64 = match entry.get("roles").and_then(|r| r.get("lasts_s")) {
            Some(Json::Int(n)) => i64::try_from(*n).ok().filter(|n| *n > 0).ok_or(LASTS)?,
            Some(_) => return Err(LASTS.into()),
            None if out.iter().any(|r| r.shape.is_some()) => 180,
            None => 60,
        };
        by_kind.insert(
            kind.clone(),
            ActivityKind {
                name,
                revision: 1,
                roles: out,
                proposal_lasts: lasts_s.saturating_mul(1_000_000),
                leave_within: 400_000,
                most,
                beat,
                follows,
            },
        );
    }
    Ok(by_kind.into_values().collect())
}

/// The slots of activity `name`'s entry that admit a thing, numbered as the entry numbers its slots (1, 2, ... in its
/// order): a carry's load rides its first (0.135 C4, `sim::activity::carry::SLOT`).
pub fn thing_slots(
    entries: &[(String, Json)],
    name: &str,
) -> BTreeMap<u64, std::collections::BTreeSet<String>> {
    let entry = entries
        .iter()
        .find(|(k, _)| format!("{k}_activity") == plain(name));
    let slots = entry.and_then(|(_, e)| e.get("slots")).and_then(Json::obj);
    (1..)
        .zip(slots.unwrap_or(&[]))
        .filter(|(_, (_, s))| s.get("admits").and_then(Json::str) == Some("thing"))
        .map(|(n, _)| (n, ["thing".to_owned()].into()))
        .collect()
}

/// The creator's definitions in `tree` (#3697) as entries, each under its plain name, as a start's entries are: one
/// for each kind, its newest revision (the last its world made, in id order). The older revisions keep their bytes and
/// their things; the activity, its served card and its role parts are the newest one's. A kind a start defined (its
/// record left empty, its entry the world's own) is not one.
pub fn definitions(tree: &replica::tree::Tree) -> Vec<(String, Json)> {
    let mut out: Vec<(String, Json)> = Vec::new();
    for (_, full, bytes) in replica::kinds::defined::nodes(tree) {
        let Some(d) = replica::kinds::defined::stored(&full, &bytes) else {
            continue;
        };
        out.retain(|(k, _)| k != plain(&full));
        out.push((plain(&full).to_owned(), d.entry.clone()));
    }
    out
}

/// #7320: every revision of the creator's definitions in `tree`, oldest first (in id order), each under its plain name:
/// each revision's activity is known (one started under an older revision runs on, and after a restart), though only
/// the newest is served ([`definitions`]).
pub fn revisions(tree: &replica::tree::Tree) -> Vec<(String, Json)> {
    replica::kinds::defined::nodes(tree)
        .into_iter()
        .filter_map(|(_, full, bytes)| {
            let d = replica::kinds::defined::stored(&full, &bytes)?;
            Some((plain(&full).to_owned(), d.entry.clone()))
        })
        .collect()
}

/// The activity kinds of `definitions` (#7309): each read alone, as a start reads its entries, so each revision keeps
/// the activity its own roles make; one named twice is taken once. A definition whose roles do not read is left out,
/// and named: the check at its commit refuses such roles, so only a world older than that check holds one.
pub fn of_definitions(definitions: &[(String, Json)]) -> Vec<ActivityKind> {
    let mut out: Vec<ActivityKind> = Vec::new();
    for d in definitions {
        match activity_kinds(std::slice::from_ref(d)) {
            Ok(kinds) => {
                for k in kinds {
                    if !out.iter().any(|o| o.name == k.name) {
                        out.push(k);
                    }
                }
            }
            Err(why) => eprintln!("worldd: the activity of {} is not made: {why}", d.0),
        }
    }
    out
}

/// What the world's rules say of `activities` (C30): each is a kind of owner `activity`, holding in its first slots
/// what its entry's thing slots hold (a carry's load); the ground takes it as a child, and so does its entry's own
/// thing, so one offered or proposed at the thing is that thing's (B10). A thing whose kind a creator defined in
/// `tree` takes it as its boot kinds do: its rules are written here with the child added.
pub fn admit(
    kinds: &mut BTreeMap<String, replica::world_model::Kind>,
    tree: Option<&replica::tree::Tree>,
    entries: &[(String, Json)],
    activities: &[ActivityKind],
    ground: &str,
) {
    for a in activities {
        kinds
            .entry(a.name.as_str().to_owned())
            .or_insert_with(|| replica::world_model::Kind {
                owner: "activity".into(),
                children: Default::default(),
                slots: thing_slots(entries, a.name.as_str()),
                hands: None,
                fields: Default::default(),
            });
        let on: Vec<&str> = a
            .roles
            .iter()
            .filter_map(|r| Some(r.link.as_ref()?.on.as_str()))
            .collect();
        if let Some(tree) = tree {
            for (_, full, _) in replica::kinds::defined::nodes(tree) {
                if on.contains(&plain(&full))
                    && !kinds.contains_key(&full)
                    && let Some(k) = replica::kinds::defined::kind_named(tree, &full)
                {
                    kinds.insert(full, k);
                }
            }
        }
        for (name, kind) in kinds.iter_mut() {
            if plain(name) == ground || on.contains(&plain(name)) {
                kind.children.insert(plain(a.name.as_str()).to_owned());
            }
        }
    }
}

/// The activities a start serves from its entries, as an agent decides from them (`souls-activities/1`): for each,
/// its entry's `kind`, the `name` it is served by (the engine's pin, the header's after [`adopt`]), its `word` (its
/// plain name with dashes), its `card` (the entry's card text), its `roles` and how many each takes, the role the
/// offerer plays (the first one member plays) and how many it asks; `near_m`, how close (m) two members stand for its
/// moves to reach, the shortest reach among its roles' moves (none: no distance is checked); and `at`, the kind of
/// thing it is played at when its entry plays it through forms (`crate::engine::at_its_thing`), else none: anywhere.
pub fn served_activities(
    entries: &[(String, Json)],
    kinds: &[ActivityKind],
    moves: &[Move],
) -> Json {
    let by_kind: BTreeMap<&str, &Json> = entries.iter().map(|(k, e)| (k.as_str(), e)).collect();
    let entries_obj = Json::Obj(entries.to_vec());
    let mut out = Vec::new();
    for a in kinds {
        let Some(kind) = plain(a.name.as_str()).strip_suffix("_activity") else {
            continue;
        };
        let Some(entry) = by_kind.get(kind) else {
            continue;
        };
        let most = |r: &str| match entry
            .get("links")
            .and_then(|l| l.get(r))
            .and_then(|l| l.get("most"))
        {
            Some(Json::Int(n)) => *n,
            _ => 1,
        };
        let roles: Vec<(String, i128)> = a
            .roles
            .iter()
            .map(|r| {
                let n = r.name.as_str();
                (n.to_owned(), most(n.split_once(':').map_or(n, |(_, r)| r)))
            })
            .collect();
        let card = entry
            .get("card")
            .and_then(|c| c.get("text"))
            .and_then(Json::str)
            .and_then(|t| entry.get("text")?.get(t)?.str())
            .or_else(|| entry.get("text")?.get("card")?.str())
            .unwrap_or("");
        // A dance's moves are each at its own body (on the beat): the engine checks no distance at its accept.
        let reach = a
            .roles
            .iter()
            .filter(|_| !a.beat)
            .filter_map(|r| r.mv.as_ref())
            .filter_map(|mv| moves.iter().find(|m| m.name == *mv))
            .map(|m| m.reach)
            .min();
        // Offered (`activity:offer`) only as the engine takes an offer (#6373): its first role takes one place, and
        // the offerer takes it; any other is proposed at its thing, and has no offerer.
        let offerer = a.offerer().map(|r| r.name.as_str().to_owned());
        let asks: i128 = roles
            .iter()
            .filter(|(n, _)| Some(n) != offerer.as_ref())
            .map(|(_, m)| m)
            .sum();
        let mut o = vec![
            ("kind".to_owned(), Json::s(kind)),
            ("name".to_owned(), Json::s(a.name.as_str())),
            (
                "word".to_owned(),
                Json::s(&kind.rsplit(':').next().unwrap_or(kind).replace('_', "-")),
            ),
            ("card".to_owned(), Json::s(card)),
            (
                "roles".to_owned(),
                Json::Arr(
                    roles
                        .iter()
                        .map(|(n, m)| Json::object([("role", Json::s(n)), ("most", Json::Int(*m))]))
                        .collect(),
                ),
            ),
            ("asks".to_owned(), Json::Int(asks)),
        ];
        if let Some(r) = offerer {
            o.push(("offerer".to_owned(), Json::Str(r)));
        }
        if let Some(r) = reach {
            // µm to m, to the centimetre.
            o.push((
                "near_m".to_owned(),
                Json::Num(format!("{}.{:02}", r / 1_000_000, (r % 1_000_000) / 10_000)),
            ));
        }
        if let Some(at) = crate::engine::at_its_thing(&entries_obj, &a.name) {
            o.push(("at".to_owned(), Json::s(at)));
        }
        out.push(Json::Obj(o));
    }
    Json::object([
        ("format", Json::s("souls-activities/1")),
        ("activities", Json::Arr(out)),
    ])
}

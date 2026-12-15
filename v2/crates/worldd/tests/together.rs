//! 0.134 T1 (#3891), touch by offer and accept on a served world: three scripted Souls on the world's end of the
//! gateway's socket, on N2's test world, Souls 1 and 2 standing 0.6 m apart. The handshake is an activity kind whose
//! two roles each name content's `handshake` move (B2's, `content/moves/handshake.json`).
//!
//! - An accepted handshake writes both members' moves for viewers (`souls:form-move`), each aimed at the other, with
//!   their contact times within 50 ms of each other; when the moves are done the handshake ends, both leaving it.
//! - A declined offer, and one left to lapse, move nobody. An accept from 2.6 m away is refused `together.too-far`
//!   and leaves the offer open.
//! - 0.134 item 5: after one Soul walks up to another, content's handshake, hug, high-five and holding hands are each
//!   accepted (the reach read from the places the two will take, 0.135 G3), the two walk there and the moves play;
//!   from 5 m apart each is refused `together.too-far` and nobody moves.
//!
//! - 0.134 T2: holding hands (content's `hold_hand`, its last phase held) lasts while both stay. One leaving releases
//!   both holds, each written again ended `released`; a walk sent by either leaves the activity the same way.
//!
//! A third Soul's aim at a member (`target-outside-activity`) has no verb of its own at the gateway; it is
//! `sim`'s `activity::tests::together`. `cargo test -p worldd --test together -- --nocapture`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

use import_eden::Import;
use replica::activity::{ActivityKind, Role, RoleLink};
use replica::apply::Replica;
use replica::bodies::{Class, Family, Resource, Want};
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, fixture_bytes,
    read_id, schema_hash,
};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Hash, Id, Purpose, Scope, Version};
use replica::intents::{Intent, Target};
use replica::kinds::sizes::{Build, Size};
use replica::moves::Place;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::{Value as Json, parse};
use replica::time::Micros;
use replica::tree::Rules as TreeRules;
use replica::world_model::{Audience, Kind};
use sim::links::Doors;
use sim::log::{Mem, recover};
use sim::slots::PlaceAt;
use sim::walk::town::Town;
use worldd::answers::{self, BODIES, Config};
use worldd::bodies::{Bodies, read_row};
use worldd::checkers::Rules;

const LINEAGE: Scope = Scope([0x71; 16]);
const PLACE: &str = "souls:place";
const WALKER: &str = "test:walker";
/// A handshake offered for a minute, and one that lapses in half a second.
const HANDSHAKE: &str = "test:handshake";
const BRIEF: &str = "test:brief_handshake";
/// Holding hands (0.134 T2): each role names content's `hold_hand`, whose last phase holds until released.
const HOLD: &str = "test:hold_hands";
/// Following (0.135 G2): no move; the giver's role follows.
/// Holding hands whose two roles stand shoulder to shoulder, 0.25 m either side, facing one way (0.135 G3).
fn hold_at() -> ActivityKind {
    let mut k = touch(HOLD_AT, 60_000_000, "souls:hold_hand");
    k.roles[0].stands = vec![(Vec3::new(-250_000, 0, 0), 0)];
    k.roles[1].stands = vec![(Vec3::new(250_000, 0, 0), 0)];
    k
}

/// Content's own touch `file` (`content/kinds/together/<file>.json`) as a test kind whose roles name move `mv`: the
/// giver stands where the entry's slot `one` stands a member, the taker at `other` (each slot's stand point, mm to
/// µm, with its facing), as `serve::activity_kinds` reads them (0.134 item 5).
/// #7534: content's open-ground activity `content/kinds/<file>.json` as `worldd::activity_kinds` reads it, named `plain`:
/// its roles, their moves, its members' shape and its link's `most`, all from the entry.
fn content_shaped(plain: &str, file: &str) -> ActivityKind {
    let path = format!(
        "{}/../../../content/kinds/{file}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let entry = parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let kind = entry.get("kind").and_then(Json::str).unwrap().to_owned();
    let mut k = worldd::activity_kinds::activity_kinds(&[(kind, entry)])
        .unwrap()
        .remove(0);
    k.name = name(&full(plain));
    k
}

/// The role activity `plain`'s starter offers it as: its first ([`GIVER`] for the kinds built here).
fn offerer(plain: &str) -> String {
    let k = match plain {
        C_JUMPS => content_shaped(C_JUMPS, "calisthenics/group_jumps"),
        C_DANCE => content_shaped(C_DANCE, "together/dance_together"),
        _ => return GIVER.to_owned(),
    };
    k.roles[0].name.as_str().to_owned()
}

fn content_touch(plain: &str, file: &str, mv: &str) -> ActivityKind {
    let path = format!(
        "{}/../../../content/kinds/together/{file}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let entry = parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let int = |v: Option<&Json>| match v {
        Some(Json::Int(n)) => i64::try_from(*n).unwrap(),
        _ => 0,
    };
    let mut k = touch(plain, 60_000_000, mv);
    for (role, slot) in k.roles.iter_mut().zip(["one", "other"]) {
        let stand = entry
            .get("slots")
            .and_then(|s| s.get(slot))
            .and_then(|s| s.get("stand"))
            .and_then(Json::str)
            .unwrap();
        let p = entry.get("points").and_then(|ps| ps.get(stand)).unwrap();
        let a = p.get("at_mm").and_then(Json::arr).unwrap();
        let mm = |i: usize| int(a.get(i)) * 1000;
        role.stands = vec![(Vec3::new(mm(0), mm(1), mm(2)), int(p.get("yaw_mdeg")))];
    }
    k
}

/// A dance whose members stand in a ring of 1 m, facing its middle (0.135 G3): the first role's one place, then the
/// other role's seven.
fn dance_at() -> ActivityKind {
    let ring = |k: i64| {
        // At 45° steps from +z toward +x: whole-mm points, as the entry states them.
        let (s, c) = [
            (0, 1000),
            (707, 707),
            (1000, 0),
            (707, -707),
            (0, -1000),
            (-707, -707),
            (-1000, 0),
            (-707, 707),
        ][k as usize];
        (
            Vec3::new(s * 1000, 0, c * 1000),
            (k * 45_000 + 180_000) % 360_000,
        )
    };
    let mut k = others(ActivityKind {
        most: 8,
        beat: true,
        ..touch(DANCE_AT, 60_000_000, "souls:dance")
    });
    k.roles[0].stands = vec![ring(0)];
    k.roles[1].stands = (1..8).map(ring).collect();
    k
}

/// [`dance`] whose roles say how near its middle members stand: 1 m.
fn dance_near() -> ActivityKind {
    let mut k = others(ActivityKind {
        most: 8,
        beat: true,
        ..touch(DANCE_NEAR, 60_000_000, "souls:dance")
    });
    for r in &mut k.roles {
        r.within = Some(1_000_000);
    }
    k
}

fn follow() -> ActivityKind {
    let mut k = touch(FOLLOW, 60_000_000, "souls:none");
    for r in &mut k.roles {
        r.mv = None;
    }
    k.follows = Some(name(GIVER));
    k
}

/// A standing group (#423): up to eight members, no moves, nowhere to stand.
fn group() -> ActivityKind {
    let mut k = others(ActivityKind {
        most: 8,
        ..touch(GROUP, 60_000_000, "souls:none")
    });
    for r in &mut k.roles {
        r.mv = None;
    }
    k
}

/// [`group`] whose members stand on [`dance_at`]'s ring, walked there only from within 0.5 m of its middle.
fn group_at() -> ActivityKind {
    let ring = dance_at();
    let mut k = ActivityKind {
        name: name(&full(GROUP_AT)),
        ..group()
    };
    for (r, from) in k.roles.iter_mut().zip(ring.roles) {
        r.stands = from.stands;
        r.within = Some(500_000);
    }
    k
}

/// [`dance`] (its move on the beat, as the story ring's and the jumping jacks' are) whose second role stands in a ring
/// sized by its count (#6481), facing its middle, the first on it too: up to 30, as `oral_story_circle.json`'s link says.
fn ring() -> ActivityKind {
    let mut k = ActivityKind {
        name: name(&full(RING)),
        proposal_lasts: 180_000_000,
        most: 30,
        ..dance()
    };
    if let Some(link) = &mut k.roles[1].link {
        link.most = Some(29);
    }
    k.roles[1].shape = Some(replica::arrange::Arrange {
        shape: replica::arrange::Shape::Ring,
        apart: Some(900_000),
        row: None,
        facing: replica::arrange::Facing::Centre,
    });
    k
}

/// #6491: content's partner dance (`together/partner_dance.json`) as `serve::activity_kinds` reads it: a lead and up
/// to eleven others standing in pairs 0.8 m apart, facing partners 0.6 m away, each holding its partner's hand on the beat.
fn pairs() -> ActivityKind {
    let mut k = others(ActivityKind {
        most: 12,
        beat: true,
        proposal_lasts: 180_000_000,
        ..touch(PAIRS, 60_000_000, "souls:hold_hand")
    });
    k.roles[1].shape = Some(replica::arrange::Arrange {
        shape: replica::arrange::Shape::Pairs,
        apart: Some(800_000),
        row: Some(600_000),
        facing: replica::arrange::Facing::Partner,
    });
    k
}

/// #6481 A2: [`dance`] (its move on the beat, as the jumping jacks' is) whose second role stands in rows 1.5 m apart,
/// facing the slot's way, as `group_jumping_jacks.json` says (`shape: rows, apart_mm: 1500`), up to its link's 30.
fn rows() -> ActivityKind {
    let mut k = ActivityKind {
        name: name(&full(ROWS)),
        proposal_lasts: 180_000_000,
        most: 30,
        ..dance()
    };
    if let Some(link) = &mut k.roles[1].link {
        link.most = Some(29);
    }
    k.roles[1].shape = Some(replica::arrange::Arrange {
        shape: replica::arrange::Shape::Rows,
        apart: Some(1_500_000),
        row: None,
        facing: replica::arrange::Facing::Front,
    });
    k
}

/// A conversation: two members and no moves, as content's.
fn talk() -> ActivityKind {
    let mut k = touch(TALK, 60_000_000, "souls:none");
    for r in &mut k.roles {
        r.mv = None;
    }
    k
}

/// Dancing together (0.134 T3).
const DANCE: &str = "test:dance";
/// A hug and a high-five, as the handshake: each ends with its moves.
const HUG: &str = "test:hug";
const HIGH_FIVE: &str = "test:high_five";
/// Following (0.135 G2): the asker (the giver's role) follows the other.
const FOLLOW: &str = "test:follow";
/// Holding hands and a dance whose roles say where members stand (0.135 G3).
const HOLD_AT: &str = "test:hold_at";
const DANCE_AT: &str = "test:dance_at";
/// A dance whose members stand within 1 m of its middle, as content's (`within_mm`): one who accepts from farther than
/// 2 m of the asker is refused (trial of 25 Nov).
const DANCE_NEAR: &str = "test:dance_near";
/// A conversation, by the name the activities hold apart (E26): a Soul in one does one other activity at once.
const TALK: &str = "souls:conversation";
/// A standing group of up to eight with no moves (#423): one whose roles say nowhere to stand, and one whose members
/// stand on [`dance_at`]'s 1 m ring, walked there only from within 0.5 m of its middle.
const GROUP: &str = "test:group";
const GROUP_AT: &str = "test:group_at";
/// A group whose second role stands in a ring sized by its count, 0.9 m apart, the first role on it too (#6481).
const RING: &str = "test:ring";
/// #6491: a partner dance, its members in pairs.
const PAIRS: &str = "test:partner_dance";
/// #6481 A2: content's group jumping jacks (`calisthenics/group_jumping_jacks.json`): its participants in rows 1.5 m
/// apart, its move on the beat.
const ROWS: &str = "test:rows";
/// #7534: content's group jumps (`calisthenics/group_jumps.json`, rows 1.6 m apart) and dancing together
/// (`together/dance_together.json`, a ring 1 m apart facing its middle), as `worldd::activity_kinds` reads them.
const C_JUMPS: &str = "test:c_group_jumps";
const C_DANCE: &str = "test:c_dance_together";
/// The most Souls a test world holds (#6481 A2: twenty in rows); [`serve`]'s world has the first four.
const MOST_SOULS: u64 = 20;
/// Content's handshake, hug, high-five and holding hands, standing where their entries place them (0.134 item 5).
const CLOSE_WAVE: &str = "test:close_wave";
const W_HANDSHAKE: &str = "test:w_handshake";
const W_HUG: &str = "test:w_hug";
const W_HIGH_FIVE: &str = "test:w_high_five";
const W_HOLD: &str = "test:w_hold_hands";
const GIVER: &str = "test:giver";
/// The greetings of #4454, #4459 and #4477, read from their entries (`tests/greetings/`): a one-off aimed move each.
const BOW: &str = "test:bow_to_each_other";
const NOD: &str = "test:nod_to_each_other";
const WAVE: &str = "test:wave_to_each_other";
const INTRO: &str = "test:speaker_introduction";
const TAKER: &str = "test:taker";

fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}

fn pinned(plain: &str, n: u8) -> String {
    format!("{plain}@1220{}{n:02x}", "00".repeat(31))
}

/// The kinds in pinned order: (plain name, full name).
fn kinds() -> Vec<(&'static str, String)> {
    vec![
        (PLACE, pinned(PLACE, 1)),
        (WALKER, pinned(WALKER, 2)),
        (HANDSHAKE, pinned(HANDSHAKE, 3)),
        (BRIEF, pinned(BRIEF, 4)),
        (HOLD, pinned(HOLD, 5)),
        (DANCE, pinned(DANCE, 6)),
        (HUG, pinned(HUG, 7)),
        (HIGH_FIVE, pinned(HIGH_FIVE, 8)),
        (FOLLOW, pinned(FOLLOW, 9)),
        (HOLD_AT, pinned(HOLD_AT, 10)),
        (DANCE_AT, pinned(DANCE_AT, 11)),
        (W_HANDSHAKE, pinned(W_HANDSHAKE, 12)),
        (W_HUG, pinned(W_HUG, 13)),
        (W_HIGH_FIVE, pinned(W_HIGH_FIVE, 14)),
        (W_HOLD, pinned(W_HOLD, 15)),
        (BOW, pinned(BOW, 16)),
        (NOD, pinned(NOD, 17)),
        (WAVE, pinned(WAVE, 18)),
        (INTRO, pinned(INTRO, 19)),
        (DANCE_NEAR, pinned(DANCE_NEAR, 20)),
        (TALK, pinned(TALK, 21)),
        (GROUP, pinned(GROUP, 22)),
        (GROUP_AT, pinned(GROUP_AT, 23)),
        (RING, pinned(RING, 24)),
        (PAIRS, pinned(PAIRS, 25)),
        (ROWS, pinned(ROWS, 26)),
        (C_JUMPS, pinned(C_JUMPS, 27)),
        (C_DANCE, pinned(C_DANCE, 28)),
        (CLOSE_WAVE, pinned(CLOSE_WAVE, 29)),
    ]
}

fn full(plain: &str) -> String {
    kinds().into_iter().find(|(p, _)| *p == plain).unwrap().1
}

/// A handshake's kind, as `serve::activity_kinds` reads an entry whose roles name the move: each role claims a hand
/// and names `souls:handshake`; its proposal lasts `lasts`.
fn handshake(plain: &str, lasts: Micros) -> ActivityKind {
    touch(plain, lasts, "souls:handshake")
}

/// A touch's kind whose two roles each claim a hand and name move `mv`.
fn touch(plain: &str, lasts: Micros, mv: &str) -> ActivityKind {
    let role = |r: &str| Role {
        name: name(r),
        place: name("souls:here"),
        claims: vec![Want::One(Class::Manipulator)],
        mv: Some(name(mv)),
        stands: Vec::new(),
        shape: None,
        within: None,
        link: None,
        least: 1,
        turns: true,
    };
    ActivityKind {
        name: name(&full(plain)),
        revision: 1,
        roles: vec![role(GIVER), role(TAKER)],
        proposal_lasts: lasts,
        leave_within: 400_000,
        most: 2,
        beat: false,
        follows: None,
    }
}

/// The kind `serve::activity_kinds` reads from a greeting's entry `text`, named `plain`: each role claims a hand and
/// names its `move`, standing at its slot's stand point, walked there from within its `within_mm`.
fn greeting(plain: &str, text: &str) -> ActivityKind {
    let e = replica::rules::json::parse(text).unwrap();
    let mm = |v: Option<&Json>| match v {
        Some(Json::Int(n)) => i64::try_from(*n).unwrap() * 1000,
        other => panic!("a length: {other:?}"),
    };
    let roles = e
        .get("roles")
        .and_then(Json::obj)
        .unwrap()
        .iter()
        .map(|(role, v)| {
            let places = v.get("places").unwrap();
            let slot = places.get("slots").and_then(Json::arr).unwrap()[0]
                .str()
                .unwrap();
            let stand = e.get("slots").unwrap().get(slot).unwrap();
            let at = e
                .get("points")
                .unwrap()
                .get(stand.get("stand").and_then(Json::str).unwrap())
                .unwrap();
            let a = at.get("at_mm").and_then(Json::arr).unwrap();
            let yaw = match at.get("yaw_mdeg") {
                Some(Json::Int(n)) => i64::try_from(*n).unwrap(),
                _ => 0,
            };
            Role {
                name: name(&format!("eden:{role}")),
                place: name("souls:here"),
                claims: vec![Want::One(Class::Manipulator)],
                mv: Some(name(&format!(
                    "souls:{}",
                    v.get("move").and_then(Json::str).unwrap()
                ))),
                stands: vec![(Vec3::new(mm(a.first()), mm(a.get(1)), mm(a.get(2))), yaw)],
                shape: None,
                within: Some(mm(places.get("within_mm"))),
                link: None,
                least: 1,
                turns: true,
            }
        })
        .collect();
    ActivityKind {
        name: name(&full(plain)),
        revision: 1,
        roles,
        proposal_lasts: 60_000_000,
        leave_within: 400_000,
        most: 2,
        beat: false,
        follows: None,
    }
}

fn greetings() -> Vec<ActivityKind> {
    vec![
        greeting(BOW, include_str!("greetings/bow_to_each_other.json")),
        greeting(NOD, include_str!("greetings/nod_to_each_other.json")),
        greeting(WAVE, include_str!("greetings/wave_to_each_other.json")),
        greeting(INTRO, include_str!("greetings/speaker_introduction.json")),
    ]
}

/// Dancing together (0.134 T3): content's `dance` on the world's beat, up to eight members.
fn dance() -> ActivityKind {
    others(ActivityKind {
        most: 8,
        beat: true,
        ..touch(DANCE, 60_000_000, "souls:dance")
    })
}

/// `k` with its second role taking every place its first leaves of its `most` (#6373: a role's places are its link's
/// `most`, as an entry's link says; on a kind of thing none of these activities is under, so no link is written).
fn others(mut k: ActivityKind) -> ActivityKind {
    k.roles[1].link = Some(RoleLink {
        ty: k.roles[1].name.clone(),
        soul: false,
        on: "test:nothing".into(),
        most: Some(k.most as u64 - 1),
    });
    k
}

fn humanoid() -> Family {
    let r = |n: &str, class, slot| Resource {
        name: name(n),
        class,
        slot,
    };
    Family {
        name: name("souls:humanoid"),
        resources: vec![
            r("souls:leg-left", Class::Locomotion, None),
            r("souls:leg-right", Class::Locomotion, None),
            r("souls:hand-left", Class::Manipulator, Some(1)),
            r("souls:hand-right", Class::Manipulator, Some(2)),
            r("souls:voice", Class::Voice, None),
            r("souls:eyes", Class::Gaze, None),
        ],
    }
}

/// N2's test world as a town and its ground (the replica's zone is rooted at that ground).
fn town() -> (Town, Id) {
    let w = testworld::generate(1, 0).expect("the test world");
    let Import {
        tree, rules, nodes, ..
    } = import_eden::load(&w.text).expect("the test world loads");
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/t1-town/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(nodes["world"].scope().0.to_vec())),
        (4, nodes["world"].to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(Vec::new())),
        (7, Value::Array(Vec::new())),
    ]));
    let header = Header::read(&encode(&v).unwrap()).unwrap();
    let next = tree.to_state().next;
    let ground = nodes["ground"];
    let town = Town::new(tree, ground, Doors::new(header, rules, next)).expect("the town");
    (town, ground)
}

fn ground() -> Id {
    town().1
}

/// The three Souls' bodies (each Soul's id is its body's here).
fn soul(n: u64) -> Id {
    Id::new(Scope([0x7f; 16]), n).unwrap()
}

/// Where the bodies stand on the test world's open ground, west of the square, µm: Souls 1 and 2 0.6 m apart, as a
/// handshake's roles place them, and Soul 3 2 m on; Soul 4 a dancer 1.5 m north of them.
fn at(n: u64) -> Vec3 {
    // #6481 A2: Souls 5 to 20 two lines of eight, 0.8 m apart, south of the first four.
    if n >= 5 {
        let k = i64::try_from(n - 5).unwrap();
        return Vec3::new(
            -40_000_000 - (k % 8) * 800_000,
            0,
            31_600_000 + (k / 8) * 800_000,
        );
    }
    let x = match n {
        1 => -40_000_000,
        2 => -40_600_000,
        4 => -41_600_000,
        _ => -42_600_000,
    };
    Vec3::new(x, 0, if n == 4 { 28_500_000 } else { 30_000_000 })
}

fn header(zone: Id) -> Header {
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/t1-together/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(zone.scope().0.to_vec())),
        (4, zone.to_value()),
        (5, Value::Uint(0)),
        (
            6,
            Value::Array(
                kinds()
                    .into_iter()
                    .map(|(_, f)| Value::Text(name(&f)))
                    .collect(),
            ),
        ),
        (7, Value::Array(Vec::new())),
    ]));
    Header::read(&encode(&v).unwrap()).unwrap()
}

/// The world's rules (T2): the ground takes bodies and handshakes.
fn tree_rules() -> TreeRules {
    let k = |owner: &str, children: &[&str]| Kind {
        owner: owner.into(),
        children: children.iter().map(|c| (*c).to_owned()).collect(),
        slots: BTreeMap::new(),
        hands: None,
        fields: Default::default(),
    };
    TreeRules {
        kinds: BTreeMap::from([
            (
                full(PLACE),
                k(
                    "place",
                    &[
                        "body",
                        HANDSHAKE,
                        BRIEF,
                        HOLD,
                        DANCE,
                        HUG,
                        HIGH_FIVE,
                        FOLLOW,
                        HOLD_AT,
                        DANCE_AT,
                        W_HANDSHAKE,
                        CLOSE_WAVE,
                        W_HUG,
                        W_HIGH_FIVE,
                        W_HOLD,
                        BOW,
                        NOD,
                        WAVE,
                        INTRO,
                        DANCE_NEAR,
                        TALK,
                        GROUP,
                        GROUP_AT,
                        RING,
                        PAIRS,
                        ROWS,
                        C_JUMPS,
                        C_DANCE,
                    ],
                ),
            ),
            (full(WALKER), k("family", &[])),
            (full(HANDSHAKE), k("activity", &[])),
            (full(BRIEF), k("activity", &[])),
            (full(HOLD), k("activity", &[])),
            (full(DANCE), k("activity", &[])),
            (full(HUG), k("activity", &[])),
            (full(HIGH_FIVE), k("activity", &[])),
            (full(FOLLOW), k("activity", &[])),
            (full(HOLD_AT), k("activity", &[])),
            (full(DANCE_AT), k("activity", &[])),
            (full(W_HANDSHAKE), k("activity", &[])),
            (full(CLOSE_WAVE), k("activity", &[])),
            (full(W_HUG), k("activity", &[])),
            (full(W_HIGH_FIVE), k("activity", &[])),
            (full(W_HOLD), k("activity", &[])),
            (full(BOW), k("activity", &[])),
            (full(NOD), k("activity", &[])),
            (full(WAVE), k("activity", &[])),
            (full(INTRO), k("activity", &[])),
            (full(DANCE_NEAR), k("activity", &[])),
            (full(TALK), k("activity", &[])),
            (full(GROUP), k("activity", &[])),
            (full(GROUP_AT), k("activity", &[])),
            (full(RING), k("activity", &[])),
            (full(PAIRS), k("activity", &[])),
            (full(ROWS), k("activity", &[])),
            (full(C_JUMPS), k("activity", &[])),
            (full(C_DANCE), k("activity", &[])),
        ]),
        souls: (1..=MOST_SOULS).map(soul).collect(),
        audiences: BTreeMap::new(),
    }
}

/// The world as built: Souls 1 to `souls`, walkers on the ground.
fn world_of(souls: u64) -> Replica {
    let g = ground();
    let h = header(g);
    let mut r = Replica::start(h.stored()).expect("a replica");
    let effects: Vec<Value> = (1..=souls)
        .map(|n| {
            Effect {
                envelope: Envelope {
                    sequence: n - 1,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: g,
                },
                body: Body::Changes(vec![ChangeRec {
                    change: Change::Create {
                        node: soul(n),
                        kind: name(&full(WALKER)),
                        pose: Pose {
                            frame: Frame {
                                node: g,
                                slot: None,
                            },
                            position: at(n),
                            orientation: Quat::IDENTITY,
                            support: Support::Surface {
                                surface: g,
                                height: 0,
                            },
                        },
                        audience: Audience::Everyone,
                        fields: BTreeMap::new(),
                    },
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            }
            .to_value()
        })
        .collect();
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(h.hash().to_bytes())),
        (2, Value::Array(effects)),
    ])))
    .unwrap();
    r.apply(&Part::read(&part).unwrap())
        .expect("the world as built");
    r
}

/// The test world's building's ground floor (0.135 G3).
fn floor() -> Id {
    let w = testworld::generate(1, 0).expect("the test world");
    import_eden::load(&w.text)
        .expect("the test world loads")
        .nodes["building/floor-0"]
}

/// Where Souls 1 and 2 stand indoors (0.135 G3): 0.6 m apart in a room of the building's ground floor, in its axes.
fn indoors(n: u64) -> Vec3 {
    Vec3::new(if n == 1 { 200_000 } else { 800_000 }, 0, -3_000_000)
}

/// The bodies; `indoor`, Souls 1 and 2 on the building's ground floor ([`indoors`]). Each is where the log last had
/// it standing (`placed`, a restart), else at its start point.
fn bodies_on(
    indoor: bool,
    placed: &worldd::bodies::Placed,
) -> Result<Bodies, replica::effects::Refusal> {
    bodies_of(indoor, placed, 4)
}

/// [`bodies_on`] with Souls 1 to `souls` (#6481 A2).
fn bodies_of(
    indoor: bool,
    placed: &worldd::bodies::Placed,
    souls: u64,
) -> Result<Bodies, replica::effects::Refusal> {
    bodies_built(
        indoor,
        placed,
        souls,
        Build::STANDARD,
        prepared(Size::Standard),
    )
}

// Prepare the class and its planner before the clock starts.
fn prepared(size: Size) -> (Town, Town, Id) {
    let (mut town, ground) = town();
    town.prepare_classes([size]).unwrap();
    let planner = town.copy().unwrap();
    (town, planner, ground)
}

fn bodies_built(
    indoor: bool,
    placed: &worldd::bodies::Placed,
    souls: u64,
    build: Build,
    (town, planner, ground): (Town, Town, Id),
) -> Result<Bodies, replica::effects::Refusal> {
    let on = |n: u64| {
        let node = if indoor && n <= 2 { floor() } else { ground };
        let mut p = if indoor && n <= 2 { indoors(n) } else { at(n) };
        if build.size != Size::Standard && n == 1 {
            p.x += 2_000_000; // Leave the walking pair in the open.
        }
        let frame = Frame { node, slot: None };
        town.surfaces_for(build.size).unwrap()[&node].place_built(
            soul(n),
            frame,
            p,
            Quat::IDENTITY,
            build,
        )
    };
    let starts = (1..=souls).map(on).collect::<Result<Vec<_>, _>>()?;
    let mut b = Bodies::with_planner(town, planner, 50_000)?;
    for p in starts {
        b.add_body_at_built(humanoid(), p, placed, build)?;
    }
    // 0.135 R1: a chair north-west of the Souls, out of every other test's way, facing +z.
    let place = Place::from_value(&decode(&fixture_bytes(CHAIR)?).unwrap().value)?;
    b.add_place(PlaceAt {
        thing: chair(),
        place,
        point: Vec3::new(-44_000_000, 450_000, 34_000_000),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    })?;
    Ok(b)
}

/// The chair's fixture (0.135 R1: a sit lets go of a hold).
const CHAIR: &str = include_str!("../../replica/fixtures/seats/chair.diag");

fn chair() -> Id {
    Id::new(Scope([0x7e; 16]), 1).unwrap()
}

/// A scripted Soul on the world's socket: its stream, its id and its last sequence.
struct Client(UnixStream, Id, u64);

impl Client {
    /// One intent and its one answer: a receipt's entries, or a refusal's reason.
    fn act(
        &mut self,
        verb: &str,
        target: Option<Id>,
        p: &[(u64, Value)],
    ) -> Result<Vec<u64>, String> {
        self.2 += 1;
        let i = Intent {
            actor: Actor::Soul(self.1),
            verb: name(verb),
            target: target.map(Target::Node),
            parameters: p.iter().cloned().collect(),
            sequence: self.2,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: answers::now() + 60_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let bytes = encode(&i.to_value()).unwrap();
        self.0
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        self.0.write_all(&bytes).unwrap();
        // A walk is answered `started` first (3), then by its receipt.
        let a = loop {
            let mut len = [0u8; 4];
            self.0.read_exact(&mut len).expect("an answer");
            let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
            self.0.read_exact(&mut frame).unwrap();
            let Value::Map(mut m) = decode(&frame).unwrap().value else {
                panic!("a frame")
            };
            let Some(Value::Map(a)) = m.remove(&2) else {
                panic!("an answer")
            };
            if a.get(&3) != Some(&Value::Uint(3)) {
                break a;
            }
        };
        match (a.get(&3), a.get(&5)) {
            (Some(Value::Uint(1)), Some(Value::Array(e))) => Ok(e
                .iter()
                .map(|v| match v {
                    Value::Uint(n) => *n,
                    _ => panic!("an entry"),
                })
                .collect()),
            (Some(Value::Uint(2)), _) => match a.get(&4) {
                Some(Value::Text(t)) => Err(t.as_str().to_owned()),
                other => panic!("a refusal: {other:?}"),
            },
            other => panic!("an answer: {other:?}"),
        }
    }

    /// An offer of `kind` to Soul `to`, in the giver's role, under the ground.
    fn offer(&mut self, kind: &str, to: u64) -> Result<Vec<u64>, String> {
        self.act(
            "activity:offer",
            Some(ground()),
            &[
                (1, Value::Text(name(&full(kind)))),
                (2, Value::Text(name(GIVER))),
                (3, Value::Array(vec![soul(to).to_value()])),
            ],
        )
    }
}

/// A world serving on a socket, and its log.
struct Run {
    world: answers::World,
    store: Mem,
    path: std::path::PathBuf,
}

fn serve(tag: &str) -> Run {
    serve_on(tag, Mem::with(Vec::new()))
}

/// [`serve`] from `store`'s log, if it has one: a restart.
fn serve_on(tag: &str, store: Mem) -> Run {
    serve_with(tag, store, false)
}

/// [`serve`] with Souls 1 and 2 indoors ([`indoors`]).
fn serve_indoors(tag: &str) -> Run {
    serve_with(tag, Mem::with(Vec::new()), true)
}

fn serve_with(tag: &str, store: Mem, indoor: bool) -> Run {
    serve_gone(tag, store, indoor, worldd::away::GONE_AFTER)
}

/// [`serve_with`] where a Soul's client away `gone_after` leaves its activities (#5378).
fn serve_gone(tag: &str, store: Mem, indoor: bool, gone_after: Micros) -> Run {
    serve_souls(tag, store, indoor, gone_after, 4)
}

/// [`serve_gone`] with Souls 1 to `souls` on the ground (#6481 A2).
fn serve_souls(tag: &str, store: Mem, indoor: bool, gone_after: Micros, souls: u64) -> Run {
    serve_built(tag, store, indoor, gone_after, souls, Build::STANDARD)
}

fn serve_built(
    tag: &str,
    store: Mem,
    indoor: bool,
    gone_after: Micros,
    souls: u64,
    build: Build,
) -> Run {
    let (mut cfg, rules) = config(indoor, gone_after);
    let towns = prepared(build.size);
    cfg.bodies = Some(Box::new(move |placed: &worldd::bodies::Placed| {
        bodies_built(indoor, placed, souls, build, towns)
    }));
    let world =
        answers::start(world_of(souls), rules, store.clone(), cfg).expect("the world starts");
    let path = std::env::temp_dir().join(format!("t1-{tag}-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let door = world.door();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let door = door.clone();
            std::thread::spawn(move || answers::serve(door, stream));
        }
    });
    Run { world, store, path }
}

/// The test world's configuration and rules: its bodies (indoors or not), its activity kinds, and how long a Soul's
/// client is away before it is gone.
fn config(indoor: bool, gone_after: Micros) -> (Config, Rules) {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.gone_after = gone_after;
    cfg.bodies = Some(Box::new(move |placed: &worldd::bodies::Placed| {
        bodies_on(indoor, placed)
    }));
    cfg.engine = Some((
        tree_rules(),
        [
            handshake(HANDSHAKE, 60_000_000),
            handshake(BRIEF, 500_000),
            touch(HOLD, 60_000_000, "souls:hold_hand"),
            dance(),
            touch(HUG, 60_000_000, "souls:hug"),
            touch(HIGH_FIVE, 60_000_000, "souls:high_five"),
            follow(),
            hold_at(),
            dance_at(),
            dance_near(),
            talk(),
            group(),
            group_at(),
            ring(),
            pairs(),
            rows(),
            content_shaped(C_JUMPS, "calisthenics/group_jumps"),
            content_shaped(C_DANCE, "together/dance_together"),
            content_touch(CLOSE_WAVE, "handshake", "souls:wave"),
            content_touch(W_HANDSHAKE, "handshake", "souls:handshake"),
            content_touch(W_HUG, "hug", "souls:hug"),
            content_touch(W_HIGH_FIVE, "high_five", "souls:high_five"),
            content_touch(W_HOLD, "hold_hands", "souls:hold_hand"),
        ]
        .into_iter()
        .chain(greetings())
        .collect(),
    ));
    let rules = Rules {
        kinds: Json::Obj(Vec::new()).into(),
        moves: Json::Obj(Vec::new()),
    };
    (cfg, rules)
}

impl Run {
    fn client(&self, n: u64) -> Client {
        let s = UnixStream::connect(&self.path).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        Client(s, soul(n), 0)
    }

    /// Every logged entry, in order.
    fn entries(&self) -> Vec<Effect> {
        let log = self.store.0.lock().unwrap().bytes.clone();
        recover(&log)
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .flat_map(|r| Part::read(&r).unwrap().effects)
            .collect()
    }

    /// The activity node the entries numbered `seq` created.
    fn created(&self, seq: &[u64]) -> Id {
        for e in self.entries() {
            if !seq.contains(&e.envelope.sequence) {
                continue;
            }
            if let Body::Changes(cs) = &e.body {
                for c in cs {
                    if let Change::Create { node, kind, .. } = &c.change
                        && [
                            HANDSHAKE,
                            BRIEF,
                            HOLD,
                            DANCE,
                            HUG,
                            HIGH_FIVE,
                            FOLLOW,
                            HOLD_AT,
                            DANCE_AT,
                            W_HANDSHAKE,
                            CLOSE_WAVE,
                            W_HUG,
                            W_HIGH_FIVE,
                            W_HOLD,
                            BOW,
                            NOD,
                            WAVE,
                            INTRO,
                            DANCE_NEAR,
                            TALK,
                            GROUP,
                            GROUP_AT,
                            RING,
                            PAIRS,
                            ROWS,
                            C_JUMPS,
                            C_DANCE,
                        ]
                        .iter()
                        .any(|k| kind.as_str() == full(k))
                    {
                        return *node;
                    }
                }
            }
        }
        panic!("no handshake created in {seq:?}")
    }

    /// Each move written for viewers (`souls:form-move`): its body, the move, its target and its contact time.
    fn touches(&self) -> Vec<(Id, String, Id, Micros)> {
        let text = |v: Option<&Value>| match v {
            Some(Value::Bytes(b)) => String::from_utf8(b.clone()).unwrap(),
            other => panic!("a name as bytes: {other:?}"),
        };
        self.entries()
            .into_iter()
            .flat_map(|e| e.events.into_iter().flatten())
            .filter(|ev| ev.name.as_str() == "souls:form-move")
            .map(|ev| {
                let Value::Map(r) = &ev.fields[&3] else {
                    panic!("a move record")
                };
                let Some(Value::Array(ends)) = r.get(&8) else {
                    panic!("its phase ends")
                };
                let Value::Uint(contact) = ends[0] else {
                    panic!("a contact time")
                };
                (
                    read_id(&ev.fields[&2]).unwrap(),
                    text(r.get(&2)),
                    read_id(&r[&5]).unwrap(),
                    contact as Micros,
                )
            })
            .collect()
    }

    /// Each move written for viewers that has ended, by body: how it ended (`released`).
    fn ended(&self) -> Vec<(Id, String)> {
        self.entries()
            .into_iter()
            .flat_map(|e| e.events.into_iter().flatten())
            .filter(|ev| ev.name.as_str() == "souls:form-move")
            .filter_map(|ev| {
                let Value::Map(r) = &ev.fields[&3] else {
                    panic!("a move record")
                };
                let Some(Value::Map(e)) = r.get(&9) else {
                    return None;
                };
                let Some(Value::Bytes(how)) = e.get(&2) else {
                    panic!("how it ended")
                };
                Some((
                    read_id(&ev.fields[&2]).unwrap(),
                    String::from_utf8(how.clone()).unwrap(),
                ))
            })
            .collect()
    }

    /// Each dance move written for viewers in `activity`, in order: its body and the start in its record.
    fn starts(&self, activity: Id) -> Vec<(Id, Micros)> {
        self.entries()
            .into_iter()
            .flat_map(|e| e.events.into_iter().flatten())
            .filter(|ev| {
                ev.name.as_str() == "souls:form-move"
                    && read_id(&ev.fields[&1]).ok() == Some(activity)
            })
            .map(|ev| {
                let Value::Map(r) = &ev.fields[&3] else {
                    panic!("a move record")
                };
                let Some(Value::Uint(start)) = r.get(&7) else {
                    panic!("a start after the world began")
                };
                (read_id(&ev.fields[&2]).unwrap(), *start as Micros)
            })
            .collect()
    }

    /// The world time of the effect numbered `seq`.
    fn at_seq(&self, seq: u64) -> Micros {
        self.entries()
            .into_iter()
            .find(|e| e.envelope.sequence == seq)
            .map(|e| e.envelope.at)
            .expect("that entry")
    }

    /// How many `souls:activity-left` events the log holds.
    fn lefts(&self) -> usize {
        self.entries()
            .into_iter()
            .flat_map(|e| e.events.into_iter().flatten())
            .filter(|ev| ev.name.as_str() == "souls:activity-left")
            .count()
    }

    fn stop(self) {
        self.world.stop();
        let _ = std::fs::remove_file(&self.path);
    }
}

#[test]
fn t1_an_accepted_handshake_writes_both_moves_touching_together() {
    let run = serve("accept");
    let (mut a, mut b) = (run.client(1), run.client(2));
    let offer = run.created(&a.offer(HANDSHAKE, 2).expect("offered"));
    assert!(run.touches().is_empty(), "an offer alone moves nobody");
    let accepted = b
        .act("activity:accept", Some(offer), &[])
        .expect("accepted");
    let touches = run.touches();
    println!("t1: accept {accepted:?}; {} moves written", touches.len());
    let aimed: BTreeSet<(Id, Id)> = touches.iter().map(|t| (t.0, t.2)).collect();
    assert_eq!(
        aimed,
        BTreeSet::from([(soul(1), soul(2)), (soul(2), soul(1))]),
        "each member's move is aimed at the other"
    );
    assert!(touches.iter().all(|t| t.1 == "souls:handshake"));
    let (c1, c2) = (touches[0].3, touches[1].3);
    assert!(
        (c1 - c2).abs() <= 50_000,
        "contacts within 50 ms: {c1} and {c2} µs"
    );
    // The moves take 2.3 s; then the handshake ends by itself, both leaving it.
    std::thread::sleep(Duration::from_millis(2_600));
    assert_eq!(run.lefts(), 2, "both left when the moves ended");
    println!("t1: contacts at {c1} and {c2} µs; both left");
    run.stop();
}

#[test]
fn t1_a_declined_or_lapsed_handshake_moves_nobody() {
    let run = serve("decline");
    let (mut a, mut b) = (run.client(1), run.client(2));
    let declined = run.created(&a.offer(HANDSHAKE, 2).expect("offered"));
    b.act("activity:decline", Some(declined), &[])
        .expect("declined");
    let lapsing = run.created(&a.offer(BRIEF, 2).expect("offered"));
    std::thread::sleep(Duration::from_millis(1_000));
    let late = b.act("activity:accept", Some(lapsing), &[]);
    assert!(late.is_err(), "a lapsed offer is not accepted: {late:?}");
    // Soul 3 stands 2.6 m off: nothing walks it to its place, so its accept is refused by name and the offer stays.
    let mut c = run.client(3);
    let far = run.created(&a.offer(HANDSHAKE, 3).expect("offered"));
    let refused = c.act("activity:accept", Some(far), &[]);
    assert!(
        refused
            .as_ref()
            .is_err_and(|r| r.contains("together.too-far")),
        "too far to touch: {refused:?}"
    );
    c.act("activity:decline", Some(far), &[])
        .expect("the offer stayed open");
    assert!(run.touches().is_empty(), "nobody moved");
    println!(
        "t1: declined; lapsed (a late accept refused {late:?}); too far ({refused:?}): no move written"
    );
    run.stop();
}

/// Content's four touches: the move each names, its reach and how far apart its members stand once placed, µm.
const WALKED: [(&str, &str, i64, i64); 4] = [
    (W_HANDSHAKE, "souls:handshake", 700_000, 550_000),
    (W_HUG, "souls:hug", 700_000, 550_000),
    (W_HIGH_FIVE, "souls:high_five", 700_000, 550_000),
    (W_HOLD, "souls:hold_hand", 700_000, 580_000),
];

fn apart(p: Vec3, q: Vec3) -> i64 {
    ((i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt()) as i64
}

/// Waits up to about 10 s (100 waits of 0.1 s) for `done` to hold of `run`.
fn until(run: &Run, done: impl Fn(&Run) -> bool) -> bool {
    for _ in 0..100 {
        if done(run) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    done(run)
}

impl Run {
    /// The world time of each `souls:activity-left` event, in order.
    fn left_at(&self) -> Vec<Micros> {
        self.entries()
            .into_iter()
            .filter(|e| {
                e.events
                    .iter()
                    .flatten()
                    .any(|ev| ev.name.as_str() == "souls:activity-left")
            })
            .map(|e| e.envelope.at)
            .collect()
    }
}

/// 0.134 item 5: a touch after a walk-up. Soul 3, 2 m from Soul 2, walks up to it (a walk to a body ends beside it,
/// at speaking distance); then each of content's handshake, hug, high-five and holding hands, offered by Soul 3 and
/// accepted by Soul 2, starts: the two walk to their places (0.6 m apart, 0.5 m holding hands), within the move's
/// reach, and their moves play past contact to the end (a touch ends by itself after its last phase, never at
/// contact, where a move out of reach is cancelled; the hold holds until a leave releases it). Each on a fresh
/// world, so each starts from the walk-up.
#[test]
fn t1_each_touch_after_a_walk_up_is_accepted_and_plays() {
    // #8383: both Medium partners must close inside ordinary passing clearance to touch.
    let cases = WALKED
        .into_iter()
        .map(|case| (Size::Standard, case))
        .chain([(Size::Medium, WALKED[0])]);
    for (i, (size, (kind, mv, reach, placed))) in cases.enumerate() {
        let run = serve_built(
            &format!("walk-up-{i}"),
            Mem::with(Vec::new()),
            false,
            worldd::away::GONE_AFTER,
            4,
            Build {
                size,
                ..Build::STANDARD
            },
        );
        let (mut a, mut b) = (run.client(3), run.client(2));
        a.act("eden:walk", Some(soul(2)), &[])
            .expect("Soul 3 walks up to Soul 2");
        let from = apart(run.last(3).0, run.last(2).0);
        assert!(
            (1_000_000..1_500_000).contains(&from),
            "walked up to speaking distance: {from} µm"
        );
        let offer = run.created(&a.offer(kind, 2).expect("offered"));
        b.act("activity:accept", Some(offer), &[])
            .unwrap_or_else(|r| panic!("{kind} accepted from {from} µm apart: {r}"));
        assert!(
            until(&run, |r| r.touches().len() == 2),
            "{kind}: both moves begin once both are placed"
        );
        let at = apart(run.last(3).0, run.last(2).0);
        assert!(
            (at - placed).abs() <= 100_000 && at <= reach,
            "{kind}: placed {placed} µm apart and within its {reach} µm reach: stood {at} µm"
        );
        let touches = run.touches();
        assert!(touches.iter().all(|t| t.1 == mv));
        let aimed: BTreeSet<(Id, Id)> = touches.iter().map(|t| (t.0, t.2)).collect();
        assert_eq!(
            aimed,
            BTreeSet::from([(soul(3), soul(2)), (soul(2), soul(3))])
        );
        let contact = touches.iter().map(|t| t.3).max().unwrap();
        let how = if mv == "souls:hold_hand" {
            std::thread::sleep(Duration::from_millis(1_500));
            assert_eq!(run.lefts(), 0, "the hold holds");
            b.act("activity:leave", Some(offer), &[]).expect("left");
            assert!(until(&run, |r| r.ended().len() == 2), "the hold released");
            let ended = run.ended();
            assert!(ended.iter().all(|(_, h)| h == "released"), "{ended:?}");
            "held, then released by a leave"
        } else {
            assert!(until(&run, |r| r.lefts() == 2), "{kind} ended by itself");
            let left = run.left_at();
            assert!(
                left.iter().all(|t| *t >= contact + 300_000),
                "{kind}: ended after its last phase, not at contact {contact}: {left:?}"
            );
            "played past contact and ended by themselves"
        };
        println!("item 5: {kind} accepted {from} µm apart; placed {at} µm apart; both moves {how}");
        run.stop();
    }
}

/// #8383: the same 550 mm stands as a handshake, but waving touches nothing.
#[test]
fn an_aimed_move_keeps_both_medium_bodies_clear() {
    let run = serve_built(
        "aimed",
        Mem::with(Vec::new()),
        false,
        worldd::away::GONE_AFTER,
        4,
        Build {
            size: Size::Medium,
            ..Build::STANDARD
        },
    );
    let (mut a, mut b) = (run.client(3), run.client(2));
    a.act("eden:walk", Some(soul(2)), &[]).expect("walk up");
    let offer = run.created(&a.offer(CLOSE_WAVE, 2).expect("offered"));
    b.act("activity:accept", Some(offer), &[])
        .expect("accepted");
    let room = Size::Medium.apart_mm(Size::Medium) * 1000;
    let distance = |r: &Run| apart(r.last(3).0, r.last(2).0);
    assert!(until(&run, |r| distance(r) < 1_100_000), "approached");
    // Watch both approach walks past the point where unguarded steps would reach the stands.
    std::thread::sleep(Duration::from_secs(1));
    let mut pair = [at(2), at(3)];
    for (body, p) in run.rows() {
        if body == soul(2) {
            pair[0] = p;
        } else if body == soul(3) {
            pair[1] = p;
        }
        let d = apart(pair[0], pair[1]);
        assert!(d >= room, "a wave grants no contact: {d} µm apart");
    }
    run.stop();
}

/// 0.134 item 5: two Souls 5 m apart are still too far for each touch. Soul 3 walks to a point 5 m from Soul 2; each
/// accept is refused `together.too-far`, the offer stays open (declined after), and nobody moves.
#[test]
fn t1_a_touch_from_5_m_apart_is_refused_and_moves_nobody() {
    let run = serve("walk-up-far");
    let (mut a, mut b) = (run.client(3), run.client(2));
    let two = at(2);
    a.act(
        "eden:walk",
        Some(ground()),
        &[(1, walk_to(two.x - 5_000_000, two.z))],
    )
    .expect("Soul 3 walks to 5 m from Soul 2");
    let (p3, p2) = (run.last(3).0, run.last(2).0);
    let from = apart(p3, p2);
    assert!((from - 5_000_000).abs() <= 200_000, "5 m apart: {from} µm");
    for (kind, _, _, _) in WALKED {
        let offer = run.created(&a.offer(kind, 2).expect("offered"));
        let refused = b.act("activity:accept", Some(offer), &[]);
        assert!(
            refused
                .as_ref()
                .is_err_and(|r| r.contains("together.too-far")),
            "{kind} from {from} µm: {refused:?}"
        );
        b.act("activity:decline", Some(offer), &[])
            .expect("the offer stayed open");
        println!(
            "item 5: {kind} from {from} µm refused: {}",
            refused.unwrap_err()
        );
    }
    std::thread::sleep(Duration::from_millis(500));
    assert!(run.touches().is_empty(), "no move written");
    assert_eq!((run.last(3).0, run.last(2).0), (p3, p2), "nobody moved");
    run.stop();
}

/// 0.134 T2: two Souls hold hands, standing, for as long as both stay. One leaving frees both hands; so does a walk
/// sent by the one who does not lead (0.135 R1: the first to walk leads, and the other walks beside it), which leaves
/// the activity as `activity:leave` does.
#[test]
fn t2_holding_hands_lasts_until_either_leaves_or_walks() {
    let run = serve("hold");
    let (mut a, mut b) = (run.client(1), run.client(2));
    let both = BTreeSet::from([(soul(1), soul(2)), (soul(2), soul(1))]);
    let released = |run: &Run| -> BTreeSet<Id> {
        run.ended()
            .into_iter()
            .filter(|(_, how)| how == "released")
            .map(|(b, _)| b)
            .collect()
    };

    // Held, then Soul 2 leaves: both hands come free at once.
    let held = run.created(&a.offer(HOLD, 2).expect("offered"));
    b.act("activity:accept", Some(held), &[]).expect("accepted");
    let aimed: BTreeSet<(Id, Id)> = run.touches().iter().map(|t| (t.0, t.2)).collect();
    assert_eq!(aimed, both, "each member holds the other's hand");
    assert!(run.touches().iter().all(|t| t.1 == "souls:hold_hand"));
    // Well past the reach (0.6 s): still held, nothing ended.
    std::thread::sleep(Duration::from_millis(1_500));
    assert!(run.ended().is_empty(), "held while both stay");
    b.act("activity:leave", Some(held), &[])
        .expect("Soul 2 leaves");
    assert_eq!(
        released(&run),
        BTreeSet::from([soul(1), soul(2)]),
        "a leave frees both hands"
    );
    assert_eq!(run.lefts(), 2, "the hold is over: Soul 1 left it too");
    let after_leave = run.ended().len();

    // Held again, then Soul 1 walks 2 m: it leads (0.135 R1), so Soul 2 walks beside it, still holding. Then Soul 2
    // walks off on its own: its walk leaves the activity, and both hands come free.
    let again = run.created(&a.offer(HOLD, 2).expect("offered again"));
    b.act("activity:accept", Some(again), &[])
        .expect("accepted again");
    std::thread::sleep(Duration::from_millis(1_000));
    let lefts = run.lefts();
    a.act(
        "eden:walk",
        Some(ground()),
        &[(1, walk_to(-40_000_000, 32_000_000))],
    )
    .expect("Soul 1 walks, leading");
    assert_eq!(
        run.ended().len(),
        after_leave,
        "the leader's walk lets nobody go"
    );
    assert_eq!(run.lefts(), lefts, "the hold goes on");
    b.act(
        "eden:walk",
        Some(ground()),
        &[(1, walk_to(-43_000_000, 32_000_000))],
    )
    .expect("Soul 2 walks off");
    let walked: Vec<(Id, String)> = run.ended().split_off(after_leave);
    assert_eq!(
        walked.iter().map(|(b, _)| *b).collect::<BTreeSet<_>>(),
        BTreeSet::from([soul(1), soul(2)]),
        "a walk frees both hands: {walked:?}"
    );
    assert!(walked.iter().all(|(_, how)| how == "released"));
    assert_eq!(
        run.lefts(),
        lefts + 2,
        "the walk left the activity as a leave does, and the hold is over for both"
    );
    println!(
        "t2: held 1.5 s; a leave freed both hands; held again, the leader walked holding, the other's walk freed both ({} released)",
        walked.len()
    );
    run.stop();
}

/// 0.134 T3: four scripted Souls dance together. Soul 1 offers the dance to Souls 2, 3 and 4 at once, and their
/// accepts arrive up to 500 ms apart. In each of 20 runs, every member's first dance move starts on the same beat of
/// the world's clock (120 a minute from 0: a whole multiple of 500 ms), at most 2 s after the first accept. In the
/// first run the dance goes on: each member's next move starts on the next whole beat after the first ends. Every
/// leave is accepted.
#[test]
fn t3_four_souls_dance_on_one_beat_in_20_runs() {
    let run = serve("dance");
    let mut c: Vec<Client> = (1..=4).map(|n| run.client(n)).collect();
    let beat = replica::time::Tempo::per_minute(0, 0, 120).unwrap();
    let line = replica::time::Timeline::start(
        replica::time::Mapping::new(0, 0, 1, 1).unwrap(),
        replica::time::TickRate::new(0, 0, 20).unwrap(),
        beat,
    )
    .unwrap();
    let on_beat = |t: Micros| line.beat_of(t).and_then(|k| line.beat_time(k)) == Ok(t);
    let mut spreads = Vec::new();
    for r in 0..20u64 {
        let asked = Value::Array((2..=4).map(|n| soul(n).to_value()).collect());
        let offered = c[0]
            .act(
                "activity:offer",
                Some(ground()),
                &[
                    (1, Value::Text(name(&full(DANCE)))),
                    (2, Value::Text(name(GIVER))),
                    (3, asked),
                ],
            )
            .expect("offered to three");
        let dance = run.created(&offered);
        // Three accepts, each 0 to 249 ms after the one before: at most 500 ms from first to last.
        let gaps = [0, (r * 37) % 250, (r * 91 + 40) % 250];
        let mut first = None;
        for (k, gap) in gaps.iter().enumerate() {
            std::thread::sleep(Duration::from_millis(*gap));
            let e = c[k + 1]
                .act("activity:accept", Some(dance), &[])
                .unwrap_or_else(|x| panic!("run {r}: Soul {} accepts: {x}", k + 2));
            first.get_or_insert(run.at_seq(e[0]));
        }
        let first = first.unwrap();
        let starts = run.starts(dance);
        let members: BTreeSet<Id> = starts.iter().map(|s| s.0).collect();
        assert_eq!(
            members,
            (1..=4).map(soul).collect(),
            "run {r}: all four dance"
        );
        let s0 = starts[0].1;
        assert!(
            starts.iter().all(|s| s.1 == s0),
            "run {r}: one beat for all: {starts:?}"
        );
        assert!(on_beat(s0), "run {r}: {s0} µs is a whole beat");
        assert!(
            s0 > first && s0 - first <= 2_000_000,
            "run {r}: the beat is {} µs after the first accept",
            s0 - first
        );
        spreads.push(gaps.iter().sum::<u64>());
        if r == 0 {
            // Beat after beat: the dance (0.8 s) ends, and each member's next begins on the next whole beat.
            let wait = s0 - answers::now() + 1_300_000;
            std::thread::sleep(Duration::from_micros(u64::try_from(wait).unwrap_or(0)));
            let again: Vec<(Id, Micros)> = run.starts(dance).split_off(4);
            assert_eq!(
                again.iter().map(|s| s.0).collect::<BTreeSet<_>>(),
                members,
                "each member dances again: {again:?}"
            );
            assert!(
                again.iter().all(|s| s.1 == s0 + 1_000_000),
                "the next whole beat after the first dance: {again:?}"
            );
        }
        for (k, cl) in c.iter_mut().enumerate() {
            cl.act("activity:leave", Some(dance), &[])
                .unwrap_or_else(|x| panic!("run {r}: Soul {} leaves: {x}", k + 1));
        }
        // Let the leaves end the moves in progress (at most the kind's 400 ms).
        std::thread::sleep(Duration::from_millis(600));
    }
    println!(
        "t3: 20 runs, four Souls on one beat each; accepts spread over {spreads:?} ms; leaves accepted"
    );
    run.stop();
}

/// Lane B's find on 0.134 T1: a touch kept running after its moves ended, holding both arms, so a later point or
/// wave was refused and a later touch between the same two never started. Each touch now ends with its moves: both
/// members leave it by themselves (`souls:activity-left`), and the same touch again between the same two plays both
/// moves.
#[test]
fn t1_each_touch_ends_with_its_moves_and_the_next_one_plays() {
    let run = serve("again");
    let (mut a, mut b) = (run.client(1), run.client(2));
    for kind in [HANDSHAKE, HUG, HIGH_FIVE] {
        for round in 1..=2 {
            let moved = run.touches().len();
            let lefts = run.lefts();
            let touch = run.created(&a.offer(kind, 2).expect("offered"));
            b.act("activity:accept", Some(touch), &[])
                .unwrap_or_else(|r| panic!("{kind} {round}: accepted: {r}"));
            assert_eq!(
                run.touches().len(),
                moved + 2,
                "{kind} {round}: both moves written"
            );
            // The longest (a hug) takes 2.8 s; then the touch ends by itself.
            std::thread::sleep(Duration::from_millis(3_300));
            assert_eq!(
                run.lefts(),
                lefts + 2,
                "{kind} {round}: both left when the moves ended"
            );
        }
    }
    println!(
        "t1: a handshake, a hug and a high-five each ended with its moves, and each played again"
    );
    run.stop();
}

/// Lane B's find on 0.134 T2: a body that had held hands once got no held move again, because the one who stayed
/// was still in the old hold. Now when one leaves, the hold is over for both. Two holds in a row between the same
/// two, then one Soul with a second partner: each hold writes both `souls:hold_hand` moves, releases both, and both
/// leave it.
#[test]
fn t2_holds_again_and_with_another_partner() {
    let run = serve("hold-again");
    let (mut a, mut b, mut c) = (run.client(1), run.client(2), run.client(3));
    let holds = |run: &Run| -> usize {
        run.touches()
            .iter()
            .filter(|t| t.1 == "souls:hold_hand")
            .count()
    };
    let released = |run: &Run| -> usize {
        run.ended()
            .iter()
            .filter(|(_, how)| how == "released")
            .count()
    };
    let hold = |asker: &mut Client, other: &mut Client, to: u64, round: &str| {
        let (h, r, l) = (holds(&run), released(&run), run.lefts());
        let held = run.created(&asker.offer(HOLD, to).expect("offered"));
        other
            .act("activity:accept", Some(held), &[])
            .unwrap_or_else(|e| panic!("{round}: accepted: {e}"));
        assert_eq!(holds(&run), h + 2, "{round}: both hold");
        std::thread::sleep(Duration::from_millis(800));
        other
            .act("activity:leave", Some(held), &[])
            .unwrap_or_else(|e| panic!("{round}: left: {e}"));
        assert_eq!(released(&run), r + 2, "{round}: both released");
        assert_eq!(run.lefts(), l + 2, "{round}: the hold is over, both left");
    };
    hold(&mut a, &mut b, 2, "first");
    hold(&mut a, &mut b, 2, "again, the same two");
    // Soul 3 comes to stand 0.6 m east of Soul 1 and holds its hand: clear of both bodies' radii (560 mm), as a body at
    // rest keeps its room from a walker's place (#5617).
    let to = Value::Array(vec![
        Value::Nint(39_399_999),
        Value::Uint(0),
        Value::Uint(30_000_000),
    ]);
    c.act("eden:walk", Some(ground()), &[(1, to)])
        .expect("Soul 3 comes over");
    hold(&mut a, &mut c, 3, "with another partner");
    println!("t2: three holds, each with both moves and both released");
    run.stop();
}

impl Run {
    /// Each body row the log holds, in order: the body and where it stood.
    fn rows(&self) -> Vec<(Id, Vec3)> {
        let log = self.store.0.lock().unwrap().bytes.clone();
        recover(&log)
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .flat_map(|r| match Part::read(&r).unwrap().rest.get(&BODIES) {
                Some(Value::Array(rows)) => rows.clone(),
                _ => Vec::new(),
            })
            .filter_map(|v| read_row(&v).map(|(b, p, _)| (b, p.position)))
            .collect()
    }
}

fn walk_to(x: i64, z: i64) -> Value {
    let int =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    Value::Array(vec![int(x), int(0), int(z)])
}

/// The follower's track since row `from`: the furthest it was from its place (1 m from the leader, toward the
/// follower) and the most it moved in one tick.
fn track(run: &Run, from: usize) -> (i64, i64, Vec3, Vec3) {
    let len = |a: Vec3, b: Vec3| {
        ((((a.x - b.x) as i128).pow(2) + ((a.z - b.z) as i128).pow(2)).isqrt()) as i64
    };
    let rows = run.rows();
    let (mut l, mut f) = (at(1), at(2));
    for (body, p) in rows.iter().take(from) {
        if *body == soul(1) {
            l = *p;
        } else if *body == soul(2) {
            f = *p;
        }
    }
    let (mut worst, mut step) = (0_i64, 0_i64);
    for (body, p) in rows.into_iter().skip(from) {
        if body == soul(1) {
            l = p;
        } else if body == soul(2) {
            step = step.max(len(p, f));
            f = p;
        } else {
            continue;
        }
        let d = len(f, l).max(1);
        let place = Vec3::new(
            l.x + (i128::from(f.x - l.x) * 1_000_000 / i128::from(d)) as i64,
            0,
            l.z + (i128::from(f.z - l.z) * 1_000_000 / i128::from(d)) as i64,
        );
        worst = worst.max(len(f, place));
    }
    (worst, step, l, f)
}

/// 0.135 G2: Soul 2 offers to follow Soul 1, and Soul 1 accepts; Soul 2's own `souls:follow` order then walks it
/// along Soul 1's trail. Soul 1 walks 30 m with two turns (10 m east, 8 m south, 12 m east): at every tick either
/// moved, Soul 2 is within 2.5 m of its place 1 m behind and never moves more than 0.2 m in a tick (walked, never
/// placed). Soul 2 walking on its own ends the follow for both. Followed again, Soul 1 turns back through Soul 2
/// (8 m east, then 12 m west), and Soul 2 keeps the same bounds; Soul 2's own order (a held stance) ends that follow
/// for both too.
#[test]
fn g2_a_soul_follows_another_over_a_walk_with_two_turns() {
    let run = serve("follow");
    let (mut a, mut b) = (run.client(1), run.client(2));
    let len = |a: Vec3, b: Vec3| {
        ((((a.x - b.x) as i128).pow(2) + ((a.z - b.z) as i128).pow(2)).isqrt()) as i64
    };
    let follow = run.created(&b.offer(FOLLOW, 1).expect("Soul 2 offers to follow"));
    a.act("activity:accept", Some(follow), &[])
        .expect("Soul 1 accepts");
    let from = run.rows().len();
    for (x, z) in [
        (-30_000_000, 30_000_000),
        (-30_000_000, 22_000_000),
        (-18_000_000, 22_000_000),
    ] {
        a.act("eden:walk", Some(ground()), &[(1, walk_to(x, z))])
            .unwrap_or_else(|e| panic!("Soul 1 walks to ({x}, {z}): {e}"));
    }
    std::thread::sleep(Duration::from_millis(2_000));
    let (worst, step, leader, follower) = track(&run, from);
    println!(
        "g2: two turns: the follower within {} mm of its place; at most {} mm a tick",
        worst / 1000,
        step / 1000
    );
    assert!(worst <= 2_500_000, "within 2.5 m of its place: {worst} µm");
    assert!(
        step <= 200_000,
        "walked, never placed: {step} µm in one tick"
    );
    assert!(
        len(follower, leader) < 3_000_000,
        "the follower ended behind: {follower:?} {leader:?}"
    );
    // Soul 2 walks on its own: the follow ends for both.
    let lefts = run.lefts();
    b.act(
        "eden:walk",
        Some(ground()),
        &[(1, walk_to(-19_000_000, 24_000_000))],
    )
    .expect("Soul 2 walks on its own");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(run.lefts(), lefts + 2, "the follow is over for both");

    // Followed again; Soul 1 turns back through Soul 2.
    let again = run.created(&b.offer(FOLLOW, 1).expect("offered again"));
    a.act("activity:accept", Some(again), &[])
        .expect("accepted again");
    let from = run.rows().len();
    for (x, z) in [(-10_000_000, 22_000_000), (-22_000_000, 22_000_000)] {
        a.act("eden:walk", Some(ground()), &[(1, walk_to(x, z))])
            .unwrap_or_else(|e| panic!("Soul 1 walks to ({x}, {z}): {e}"));
    }
    std::thread::sleep(Duration::from_millis(2_000));
    let (worst, step, _, _) = track(&run, from);
    println!(
        "g2: turned back through: the follower within {} mm of its place; at most {} mm a tick",
        worst / 1000,
        step / 1000
    );
    assert!(worst <= 2_500_000, "within 2.5 m of its place: {worst} µm");
    assert!(
        step <= 200_000,
        "walked, never placed: {step} µm in one tick"
    );
    // Soul 2's own order (a held stance) ends the follow for both.
    let lefts = run.lefts();
    b.act("souls:hold", None, &[(1, Value::Uint(1))])
        .expect("Soul 2 holds its stance");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        run.lefts(),
        lefts + 2,
        "its own order ends the follow for both"
    );
    run.stop();
}

/// 0.135 G2 after G1: the follower walks at the leader's gait. Soul 1 jogs 12 m east, then runs 16 m east (`gait:jog`,
/// `gait:run`, parameter 2); Soul 2 keeps within 2.5 m of its place 1 m behind (at walking pace's closing cap,
/// 2.4 m/s, it fell more than 6 m behind on the run), and never moves more than the run's 0.2 m in a tick, plus 5 %.
#[test]
fn g2_a_follower_keeps_the_leaders_gait() {
    let run = serve("follow-gait");
    let (mut a, mut b) = (run.client(1), run.client(2));
    let follow = run.created(&b.offer(FOLLOW, 1).expect("Soul 2 offers to follow"));
    a.act("activity:accept", Some(follow), &[])
        .expect("Soul 1 accepts");
    let from = run.rows().len();
    for (x, gait) in [(-28_000_000, "gait:jog"), (-12_000_000, "gait:run")] {
        a.act(
            "eden:walk",
            Some(ground()),
            &[(1, walk_to(x, 30_000_000)), (2, Value::Text(name(gait)))],
        )
        .unwrap_or_else(|e| panic!("Soul 1 goes to x {x} at {gait}: {e}"));
    }
    std::thread::sleep(Duration::from_millis(2_000));
    let (worst, step, leader, follower) = track(&run, from);
    println!(
        "g2 gait: the follower within {} mm of its place; at most {} mm a tick; ended {} mm from the leader",
        worst / 1000,
        step / 1000,
        (follower.x - leader.x).abs() / 1000
    );
    assert!(worst <= 2_500_000, "within 2.5 m of its place: {worst} µm");
    assert!(step <= 210_000, "at most a run's tick: {step} µm");
    run.stop();
}

/// 0.135 G2, review R1 and R2: a follow survives a restart. The follower's order is taken up from the log as it is;
/// an intent arriving after the restart never takes the order's id (the world made the order on the intents'
/// counter); and the leader's leave then ends the follow for both and cancels the order, in the same tick.
#[test]
fn g2_a_follow_across_a_restart() {
    let run = serve("follow-restart");
    let (mut a, mut b) = (run.client(1), run.client(2));
    let follow = run.created(&b.offer(FOLLOW, 1).expect("Soul 2 offers to follow"));
    a.act("activity:accept", Some(follow), &[])
        .expect("Soul 1 accepts");
    std::thread::sleep(Duration::from_millis(300));
    let order = |run: &Run, name: &str| -> Vec<Id> {
        let log = run.store.0.lock().unwrap().bytes.clone();
        recover(&log)
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .flat_map(|r| Part::read(&r).unwrap().effects)
            .flat_map(|e| e.events.into_iter().flatten())
            .filter(|ev| ev.name.as_str() == name)
            .filter_map(|ev| read_id(&ev.fields[&1]).ok())
            .collect()
    };
    let orders = order(&run, "souls:order");
    assert_eq!(orders.len(), 1, "the follower's own follow order");
    let Run { world, store, path } = run;
    world.stop();
    let _ = std::fs::remove_file(&path);
    let run = serve_on("follow-restart-2", store);
    let mut a = run.client(1);
    a.2 = 100;
    // An intent after the restart: its effects name its own id, never the order's.
    let walked = a
        .act(
            "eden:walk",
            Some(ground()),
            &[(1, walk_to(-36_000_000, 30_000_000))],
        )
        .expect("Soul 1 walks after the restart");
    let log = run.store.0.lock().unwrap().bytes.clone();
    let causes: BTreeSet<Id> = recover(&log)
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .flat_map(|r| Part::read(&r).unwrap().effects)
        .filter(|e| walked.contains(&e.envelope.sequence))
        .filter_map(|e| match e.envelope.cause {
            Cause::Intent(i) => Some(i),
            _ => None,
        })
        .collect();
    assert!(
        !causes.is_empty() && !causes.contains(&orders[0]),
        "a fresh id: {causes:?}"
    );
    // The order was taken up as it is: no second order, and the leader's leave ends both and cancels it.
    let lefts = run.lefts();
    a.act("activity:leave", Some(follow), &[])
        .expect("Soul 1 leaves");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(run.lefts(), lefts + 2, "the follow is over for both");
    assert_eq!(order(&run, "souls:order"), orders, "no second order");
    assert_eq!(
        order(&run, "souls:order-ended"),
        orders,
        "the order ended with the follow"
    );
    run.stop();
}

impl Run {
    /// Each body row the log holds, in order, with its whole pose.
    fn poses(&self) -> Vec<(Id, Pose)> {
        let log = self.store.0.lock().unwrap().bytes.clone();
        recover(&log)
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .flat_map(|r| match Part::read(&r).unwrap().rest.get(&BODIES) {
                Some(Value::Array(rows)) => rows.clone(),
                _ => Vec::new(),
            })
            .filter_map(|v| read_row(&v).map(|(b, p, _)| (b, p)))
            .collect()
    }

    /// Each body's last pose in the log (its start if it never moved).
    fn last(&self, n: u64) -> (Vec3, Quat) {
        self.poses()
            .into_iter()
            .filter(|(b, _)| *b == soul(n))
            .map(|(_, p)| (p.position, p.orientation))
            .next_back()
            .unwrap_or((at(n), Quat::IDENTITY))
    }
}

/// Where a facing looks on the plan: +x turned by it (a body's ahead, as the page draws it), µm per metre.
fn ahead(q: Quat) -> (i64, i64) {
    let v = q.rotate(Vec3::new(1_000_000, 0, 0)).unwrap();
    (v.x, v.z)
}

/// 0.135 G3: members take their places when a group activity starts. Holding hands: the two end shoulder to
/// shoulder, 0.5 m apart, facing the same way, across the line between them; the hold's moves begin after. A dance
/// of four: each walks (never more than 0.2 m a tick) to its place on a 1 m ring round where its first two members
/// stood when it started, faces its middle, and all four start dancing on the same beat.
#[test]
fn g3_members_take_their_places_then_their_moves_begin() {
    let run = serve("places");
    let mut c: Vec<Client> = (1..=4).map(|n| run.client(n)).collect();
    let len = |x: i64, z: i64| ((i128::from(x).pow(2) + i128::from(z).pow(2)).isqrt()) as i64;

    // Holding hands.
    let hold = run.created(&c[0].offer(HOLD_AT, 2).expect("offered"));
    c[1].act("activity:accept", Some(hold), &[])
        .expect("accepted");
    std::thread::sleep(Duration::from_millis(1_500));
    let ((p1, q1), (p2, q2)) = (run.last(1), run.last(2));
    let apart = len(p1.x - p2.x, p1.z - p2.z);
    let (f1, f2) = (ahead(q1), ahead(q2));
    println!("g3: hold hands {apart} µm apart, facing {f1:?} and {f2:?}");
    assert!(
        (apart - 500_000).abs() <= 100_000,
        "shoulder to shoulder: {apart} µm"
    );
    assert!(
        (f1.0 - f2.0).abs() < 20_000 && (f1.1 - f2.1).abs() < 20_000,
        "one way: {f1:?} {f2:?}"
    );
    let across = (i128::from(f1.0) * i128::from(p2.x - p1.x)
        + i128::from(f1.1) * i128::from(p2.z - p1.z))
    .abs();
    assert!(
        across < i128::from(apart) * 100_000,
        "facing across the line between them"
    );
    let holds: Vec<_> = run
        .touches()
        .into_iter()
        .filter(|t| t.1 == "souls:hold_hand")
        .collect();
    assert_eq!(
        holds.len(),
        2,
        "the hold's moves begin once both are placed"
    );
    c[1].act("activity:leave", Some(hold), &[]).expect("left");

    // A dance of four.
    let from = run.poses().len();
    let start: Vec<Vec3> = (1..=4).map(|n| run.last(n).0).collect();
    // The ring's middle is fixed when the dance starts: at the first accept, between its first two members.
    let middle = Vec3::new(
        (start[0].x + start[1].x) / 2,
        0,
        (start[0].z + start[1].z) / 2,
    );
    let asked = Value::Array((2..=4).map(|n| soul(n).to_value()).collect());
    let offered = c[0]
        .act(
            "activity:offer",
            Some(ground()),
            &[
                (1, Value::Text(name(&full(DANCE_AT)))),
                (2, Value::Text(name(GIVER))),
                (3, asked),
            ],
        )
        .expect("offered to three");
    let dance = run.created(&offered);
    for cl in c.iter_mut().skip(1) {
        cl.act("activity:accept", Some(dance), &[])
            .expect("accepted");
    }
    std::thread::sleep(Duration::from_millis(5_000));
    let mut step = 0;
    let mut last: BTreeMap<Id, Vec3> = (1..=4).map(|n| (soul(n), start[n as usize - 1])).collect();
    for (b, p) in run.poses().into_iter().skip(from) {
        if let Some(l) = last.get_mut(&b) {
            step = step.max(len(p.position.x - l.x, p.position.z - l.z));
            *l = p.position;
        }
    }
    assert!(step <= 200_000, "walked, never placed: {step} µm in a tick");
    for n in 1..=4 {
        let (p, q) = run.last(n);
        let r = len(p.x - middle.x, p.z - middle.z);
        let f = ahead(q);
        let inward = i128::from(f.0) * i128::from(middle.x - p.x)
            + i128::from(f.1) * i128::from(middle.z - p.z);
        println!("g3: dancer {n} {r} µm from the middle, facing {f:?}");
        assert!(
            (r - 1_000_000).abs() <= 50_000,
            "dancer {n} on the ring: {r} µm"
        );
        assert!(
            inward > i128::from(r) * 900_000,
            "dancer {n} faces the middle: {f:?}"
        );
    }
    let starts = run.starts(dance);
    let first: BTreeSet<Micros> = starts.iter().take(4).map(|s| s.1).collect();
    assert_eq!(
        starts
            .iter()
            .take(4)
            .map(|s| s.0)
            .collect::<BTreeSet<_>>()
            .len(),
        4,
        "all four dance"
    );
    assert_eq!(first.len(), 1, "on one beat: {starts:?}");
    run.stop();
}

impl Run {
    /// Soul `n`'s body's last pose in the log, whole (0.135 G3); none if it never changed.
    fn last_pose(&self, n: u64) -> Option<Pose> {
        self.poses()
            .into_iter()
            .filter(|(b, _)| *b == soul(n))
            .map(|(_, p)| p)
            .next_back()
    }
}

/// 0.135 G3, indoors: two Souls in a room of the building's ground floor start a dance; each walks to its place on
/// the 1 m ring round where they stood, on that floor and in its axes, not to the same numbers on the open ground.
#[test]
fn g3_indoors_members_take_their_places_on_their_floor() {
    let run = serve_indoors("places-indoors");
    let mut c: Vec<Client> = (1..=2).map(|n| run.client(n)).collect();
    let dance = run.created(&c[0].offer(DANCE_AT, 2).expect("offered"));
    c[1].act("activity:accept", Some(dance), &[])
        .expect("accepted");
    std::thread::sleep(Duration::from_millis(3_000));
    let len = |x: i64, z: i64| ((i128::from(x).pow(2) + i128::from(z).pow(2)).isqrt()) as i64;
    let middle = Vec3::new(500_000, 0, -3_000_000);
    for n in 1..=2 {
        let p = run.last_pose(n).expect("it moved");
        let r = len(p.position.x - middle.x, p.position.z - middle.z);
        println!(
            "g3 indoors: dancer {n} at {:?} on {:?}, {r} µm from the middle",
            p.position, p.frame.node
        );
        assert_eq!(p.frame.node, floor(), "dancer {n} stays on its floor");
        assert!(
            (r - 1_000_000).abs() <= 50_000,
            "dancer {n} on the ring round where they stood: {r} µm"
        );
    }
    run.stop();
}

/// 0.135 G3: a Soul that leaves while it walks to its place stops: the world's walk to a place ends with the
/// membership it was for.
#[test]
fn g3_a_leave_while_taking_places_ends_the_walk() {
    let run = serve("places-leave");
    let mut c: Vec<Client> = (1..=2).map(|n| run.client(n)).collect();
    let dance = run.created(&c[0].offer(DANCE_AT, 2).expect("offered"));
    c[1].act("activity:accept", Some(dance), &[])
        .expect("accepted");
    let mut waited = 0;
    while run.last(2).0 == at(2) {
        assert!(waited < 3_000, "Soul 2 walks to its place");
        std::thread::sleep(Duration::from_millis(20));
        waited += 20;
    }
    c[1].act("activity:leave", Some(dance), &[]).expect("left");
    std::thread::sleep(Duration::from_millis(300));
    let stopped = run.last(2).0;
    std::thread::sleep(Duration::from_millis(1_500));
    let later = run.last(2).0;
    println!("g3: left on its way at {stopped:?}; 1.5 s on, at {later:?}");
    assert_eq!(stopped, later, "the walk to its place ended with the leave");
    run.stop();
}

impl Run {
    /// The node each event named `name` in the log is about (its field 1), in order.
    fn named(&self, name: &str) -> Vec<Id> {
        self.entries()
            .into_iter()
            .flat_map(|e| e.events.into_iter().flatten())
            .filter(|ev| ev.name.as_str() == name)
            .filter_map(|ev| read_id(&ev.fields[&1]).ok())
            .collect()
    }
}

/// Where Soul 2 stands from Soul 1 on the last body rows, µm: along the way Soul 1 last walked (from where it stood
/// half a metre back along its own track, since its route need not run straight) and across it.
fn beside(run: &Run) -> (i64, i64) {
    let (l, f) = (run.last(1).0, run.last(2).0);
    let len = |a: Vec3, b: Vec3| {
        ((((a.x - b.x) as i128).pow(2) + ((a.z - b.z) as i128).pow(2)).isqrt()) as i64
    };
    let back = run
        .rows()
        .into_iter()
        .filter(|(b, p)| *b == soul(1) && len(*p, l) >= 500_000)
        .map(|(_, p)| p)
        .next_back()
        .expect("Soul 1 walked");
    let heading = (l.x - back.x, l.z - back.z);
    let (dx, dz) = (f.x - l.x, f.z - l.z);
    let n = ((i128::from(heading.0).pow(2) + i128::from(heading.1).pow(2)).isqrt()).max(1);
    let along =
        (i128::from(dx) * i128::from(heading.0) + i128::from(dz) * i128::from(heading.1)) / n;
    let across =
        (i128::from(dx) * i128::from(heading.1) - i128::from(dz) * i128::from(heading.0)) / n;
    (along as i64, across as i64)
}

/// 0.135 R1, walking hand in hand: Souls 1 and 2 hold hands (taking their places shoulder to shoulder, G3), then
/// Soul 1 walks 6 m one way and 6 m square to it. Soul 1 leads: its walk lets nobody go, and Soul 2 walks beside it
/// by its own order, at every tick either moved within 1.2 m of Soul 1 and never more than 0.2 m in a tick (walked,
/// never placed); when Soul 1 stops after each leg, Soul 2 stands 0.5 m to its side (within 0.15 m), no more than
/// 0.2 m ahead or behind of the way Soul 1 last walked (its route bends round what is in its way), both still holding hands. Then Soul 2's own walk lets go for both. Held again, Soul 1 leads
/// and then leaves: both hands come free, Soul 2's order ends, and Soul 1's next walk leaves Soul 2 where it stood.
#[test]
fn r1_two_souls_walk_hand_in_hand_until_either_lets_go() {
    let run = serve("hand-in-hand");
    let (mut a, mut b) = (run.client(1), run.client(2));
    let len = |a: Vec3, b: Vec3| {
        ((((a.x - b.x) as i128).pow(2) + ((a.z - b.z) as i128).pow(2)).isqrt()) as i64
    };
    let hold = run.created(&a.offer(HOLD_AT, 2).expect("Soul 1 offers to hold hands"));
    b.act("activity:accept", Some(hold), &[])
        .expect("Soul 2 accepts");
    std::thread::sleep(Duration::from_millis(1_500));
    assert_eq!(run.touches().len(), 2, "both hold a hand");
    let lefts = run.lefts();
    let start = run.last(1).0;
    let from = run.rows().len();
    // One leg along where Soul 2 stands from Soul 1 turned square (the way they face, or its back), then one square
    // to it.
    let f = run.last(2).0;
    let (sx, sz) = (f.x - start.x, f.z - start.z);
    let s = ((i128::from(sx).pow(2) + i128::from(sz).pow(2)).isqrt()).max(1);
    let six = |c: i64| (i128::from(c) * 6_000_000 / s) as i64;
    let legs = [(six(-sz), six(sx)), (-six(sx), -six(sz))];
    let mut at = start;
    let mut placed = Vec::new();
    for (dx, dz) in legs {
        at = Vec3::new(at.x + dx, 0, at.z + dz);
        a.act("eden:walk", Some(ground()), &[(1, walk_to(at.x, at.z))])
            .unwrap_or_else(|e| panic!("Soul 1 walks to {at:?}: {e}"));
        std::thread::sleep(Duration::from_millis(1_500));
        placed.push(beside(&run));
    }
    let (mut l, mut f, mut far, mut step) = (start, f, 0_i64, 0_i64);
    for (body, p) in run.rows().into_iter().skip(from) {
        if body == soul(1) {
            l = p;
        } else if body == soul(2) {
            step = step.max(len(p, f));
            f = p;
        } else {
            continue;
        }
        far = far.max(len(f, l));
    }
    println!(
        "r1: walking hand in hand, at most {} mm apart and {} mm a tick; stopped after each leg, Soul 2 stood (along, across) {:?} mm",
        far / 1000,
        step / 1000,
        placed
            .iter()
            .map(|p| (p.0 / 1000, p.1 / 1000))
            .collect::<Vec<_>>()
    );
    assert!(
        len(run.last(1).0, start) >= 8_000_000,
        "Soul 1 walked both legs"
    );
    assert!(far <= 1_200_000, "beside, never trailing far: {far} µm");
    assert!(
        step <= 200_000,
        "walked, never placed: {step} µm in one tick"
    );
    for (along, across) in &placed {
        assert!(
            along.abs() <= 200_000,
            "beside, not ahead or behind: {along} µm"
        );
        assert!(
            (across.abs() - 500_000).abs() <= 150_000,
            "0.5 m to the side: {across} µm"
        );
    }
    assert!(
        placed[0].1.signum() == placed[1].1.signum(),
        "on the same side of Soul 1 through the turn: {placed:?}"
    );
    assert!(run.ended().is_empty(), "both still hold hands");
    assert_eq!(run.lefts(), lefts, "nobody left");

    // Soul 2 steps off on its own, 0.3 m: it lets go, for both.
    let here = run.last(2).0;
    b.act(
        "eden:walk",
        Some(ground()),
        &[(1, walk_to(here.x + 300_000, here.z))],
    )
    .expect("Soul 2 walks off");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(run.ended().len(), 2, "both hands come free");
    assert_eq!(run.lefts(), lefts + 2, "the hold is over for both");

    // Back beside Soul 1 (a walk of a Soul in no hold), held again; Soul 1 leads, then leaves.
    b.act("eden:walk", Some(ground()), &[(1, walk_to(here.x, here.z))])
        .expect("Soul 2 steps back");
    let again = run.created(&a.offer(HOLD_AT, 2).expect("offered again"));
    b.act("activity:accept", Some(again), &[])
        .expect("accepted again");
    std::thread::sleep(Duration::from_millis(1_500));
    let ended = run.named("souls:order-ended").len();
    let p = run.last(1).0;
    a.act(
        "eden:walk",
        Some(ground()),
        &[(1, walk_to(p.x, p.z - 3_000_000))],
    )
    .expect("Soul 1 leads");
    let orders = run.named("souls:order").len();
    let lefts = run.lefts();
    a.act("activity:leave", Some(again), &[])
        .expect("Soul 1 lets go");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(run.lefts(), lefts + 2, "the hold is over for both");
    assert_eq!(
        run.named("souls:order-ended").len(),
        ended + 1,
        "Soul 2's order beside Soul 1 ended with it"
    );
    let stood = run.last(2).0;
    a.act(
        "eden:walk",
        Some(ground()),
        &[(1, walk_to(p.x + 3_000_000, p.z - 3_000_000))],
    )
    .expect("Soul 1 walks alone");
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        len(run.last(2).0, stood) <= 10_000,
        "Soul 2 stays where it stood: {:?} then {:?}",
        stood,
        run.last(2).0
    );
    assert_eq!(
        run.named("souls:order").len(),
        orders,
        "no order after the hold"
    );
    println!(
        "r1: Soul 2's walk let go for both; held again, Soul 1's leave let go and ended Soul 2's order"
    );
    run.stop();
}

/// 0.135 R1: a hold walking hand in hand does not outlast a restart. After the leader's walk (an act is answered once
/// its walk is done), with Soul 2's order beside it open, the world stops; after it starts again from its log, the
/// hold ends for both at once (its hands came apart: moves are not stored), Soul 2's order beside Soul 1, which the
/// log brought back, is cancelled, and the same two can hold hands again: neither is left stuck.
#[test]
fn r1_a_restart_ends_a_hold_hand_in_hand_for_both() {
    let run = serve("hand-restart");
    let (mut a, mut b) = (run.client(1), run.client(2));
    let hold = run.created(&a.offer(HOLD, 2).expect("offered"));
    b.act("activity:accept", Some(hold), &[]).expect("accepted");
    std::thread::sleep(Duration::from_millis(1_000));
    a.act(
        "eden:walk",
        Some(ground()),
        &[(1, walk_to(-40_000_000, 32_000_000))],
    )
    .expect("Soul 1 leads");
    std::thread::sleep(Duration::from_millis(300));
    let orders = run.named("souls:order");
    assert_eq!(orders.len(), 1, "Soul 2's own order beside Soul 1");
    let lefts = run.lefts();
    let Run { world, store, path } = run;
    world.stop();
    let _ = std::fs::remove_file(&path);
    let run = serve_on("hand-restart-2", store);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        run.lefts(),
        lefts + 2,
        "the hold ended for both at the restart"
    );
    assert_eq!(
        run.named("souls:order-ended"),
        orders,
        "the order beside Soul 1 was cancelled"
    );
    let touches = run.touches().len();
    let (mut a, mut b) = (run.client(1), run.client(2));
    a.2 = 100;
    b.2 = 100;
    let again = run.created(&a.offer(HOLD, 2).expect("offered after the restart"));
    b.act("activity:accept", Some(again), &[])
        .expect("accepted after the restart");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        run.touches().len(),
        touches + 2,
        "the next hold plays both moves: neither was stuck"
    );
    println!("r1: a restart ended the hold for both and cancelled the order; the next hold played");
    run.stop();
}

/// 0.135 R1: a sit (or a lie, the same path) by either Soul lets go of a hold, for both. Souls 1 and 2 hold hands and
/// Soul 1 walks to the chair, leading, Soul 2 beside it; Soul 1's sit then frees both hands and both leave the hold.
/// Soul 1 rises, Soul 2 comes back beside it, and they hold hands standing (nobody leads); Soul 1 sits again, and that
/// lets go for both too.
#[test]
fn r1_a_sit_by_either_lets_go_of_a_hold() {
    let run = serve("hand-sit");
    let (mut a, mut b) = (run.client(1), run.client(2));
    let hold = run.created(&a.offer(HOLD, 2).expect("offered"));
    b.act("activity:accept", Some(hold), &[]).expect("accepted");
    std::thread::sleep(Duration::from_millis(1_000));
    let lefts = run.lefts();
    a.act("eden:walk", Some(chair()), &[])
        .expect("Soul 1 leads to the chair");
    assert_eq!(run.lefts(), lefts, "walking hand in hand");
    a.act("eden:sit", Some(chair()), &[]).expect("Soul 1 sits");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(run.lefts(), lefts + 2, "the leader's sit let go, for both");
    assert_eq!(run.ended().len(), 2, "both hands came free");

    a.act("eden:rise", None, &[]).expect("Soul 1 rises");
    let p = run.last(1).0;
    b.act(
        "eden:walk",
        Some(ground()),
        &[(1, walk_to(p.x - 500_000, p.z))],
    )
    .expect("Soul 2 comes back beside");
    let again = run.created(&a.offer(HOLD, 2).expect("offered again"));
    b.act("activity:accept", Some(again), &[])
        .expect("accepted again");
    std::thread::sleep(Duration::from_millis(1_000));
    let lefts = run.lefts();
    a.act("eden:sit", Some(chair()), &[])
        .expect("Soul 1 sits, standing hand in hand");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        run.lefts(),
        lefts + 2,
        "a sit in a standing hold let go, for both"
    );
    assert_eq!(run.ended().len(), 4, "both hands came free again");
    println!("r1: a sit by the leader, and a sit in a standing hold, each let go for both");
    run.stop();
}

impl Run {
    /// The moves written for viewers in `activity`: the body, the move, its target and its planned last end.
    fn played(&self, activity: Id) -> Vec<(Id, String, Id, Micros)> {
        self.entries()
            .into_iter()
            .flat_map(|e| e.events.into_iter().flatten())
            .filter(|ev| {
                ev.name.as_str() == "souls:form-move"
                    && read_id(&ev.fields[&1]).ok() == Some(activity)
            })
            .map(|ev| {
                let Value::Map(r) = &ev.fields[&3] else {
                    panic!("a move record")
                };
                let Some(Value::Array(ends)) = r.get(&8) else {
                    panic!("its phase ends")
                };
                let Some(Value::Uint(last)) = ends.last() else {
                    panic!("an end")
                };
                let Some(Value::Bytes(mv)) = r.get(&2) else {
                    panic!("a move's name")
                };
                (
                    read_id(&ev.fields[&2]).unwrap(),
                    String::from_utf8(mv.clone()).unwrap(),
                    read_id(&r[&5]).unwrap(),
                    *last as Micros,
                )
            })
            .collect()
    }

    /// When each member left `activity`.
    fn left_from(&self, activity: Id) -> Vec<Micros> {
        self.entries()
            .into_iter()
            .filter(|e| e.envelope.node == activity)
            .filter(|e| {
                e.events
                    .iter()
                    .flatten()
                    .any(|ev| ev.name.as_str() == "souls:activity-left")
            })
            .map(|e| e.envelope.at)
            .collect()
    }
}

/// Verifying #4456 and #4482: a greeting whose roles each name one aimed move (a bow, a nod, a host's point) was
/// accepted and ended within 2 s with neither move drawn on the old page, while a returned wave (#4459) was. The engine
/// is not where it is lost: each greeting, read from its own entry, plays each member's move once, aimed at the other
/// member, with no `on_beat`, and then ends, both members leaving it after their moves' last phase. A gaze-claiming
/// move (bow, nod, point) starts as a wave does: nothing else holds a body's gaze when an activity starts.
#[test]
fn greetings_play_each_members_aimed_move_once_then_end() {
    let run = serve("greet");
    let (mut a, mut b) = (run.client(1), run.client(2));
    for (kind, role, first, second) in [
        (WAVE, "eden:one", "souls:wave", "souls:wave"),
        (BOW, "eden:one", "souls:bow", "souls:bow"),
        (NOD, "eden:one", "souls:nod", "souls:nod"),
        (INTRO, "eden:host", "souls:point", "souls:bow"),
    ] {
        let lefts = run.lefts();
        let offered = a
            .act(
                "activity:offer",
                Some(ground()),
                &[
                    (1, Value::Text(name(&full(kind)))),
                    (2, Value::Text(name(role))),
                    (3, Value::Array(vec![soul(2).to_value()])),
                ],
            )
            .unwrap_or_else(|r| panic!("{kind}: offered: {r}"));
        let greeting = run.created(&offered);
        b.act("activity:accept", Some(greeting), &[])
            .unwrap_or_else(|r| panic!("{kind}: accepted: {r}"));
        // Both walk about a metre to their places, then make their moves (at most 1.5 s), then it ends.
        std::thread::sleep(Duration::from_millis(4_500));
        let played = run.played(greeting);
        let left = run.left_from(greeting);
        println!("{kind}: played {played:?}; left at {left:?}");
        let mut by: Vec<(Id, &str, Id)> = played.iter().map(|p| (p.0, p.1.as_str(), p.2)).collect();
        by.sort();
        assert_eq!(
            by,
            vec![(soul(1), first, soul(2)), (soul(2), second, soul(1))],
            "{kind}: each member's move, once, aimed at the other"
        );
        assert_eq!(run.lefts(), lefts + 2, "{kind}: both left by themselves");
        let last = played.iter().map(|p| p.3).max().unwrap();
        assert!(
            left.iter().all(|t| *t >= last),
            "{kind}: it ends after the moves' last phase ({last} µs): {left:?}"
        );
    }
    run.stop();
}

/// Trial of 25 Nov: a dance accepted by a Soul 80 m off, playing the piano, counted it as dancing where it stood. An
/// accept from farther than twice its role's `within` of the asker (2.6 m here, the role 1 m from the middle) is refused
/// `together.too-far` and nothing starts; one from 0.6 m is accepted and both dance.
#[test]
fn trial_a_far_member_is_refused_a_dance_until_it_walks_over() {
    let run = serve("dance-far");
    let mut c: Vec<Client> = (1..=3).map(|n| run.client(n)).collect();
    let far = run.created(&c[0].offer(DANCE_NEAR, 3).expect("offered"));
    let r = c[2]
        .act("activity:accept", Some(far), &[])
        .expect_err("2.6 m off");
    println!("trial: from 2.6 m: {r}");
    assert!(r.contains("together.too-far"), "{r}");
    assert!(run.starts(far).is_empty(), "nobody dances");
    c[0].act("activity:leave", Some(far), &[])
        .expect("withdrawn");
    let near = run.created(&c[0].offer(DANCE_NEAR, 2).expect("offered"));
    c[1].act("activity:accept", Some(near), &[])
        .expect("from 0.6 m");
    std::thread::sleep(Duration::from_millis(2_500));
    let members: BTreeSet<Id> = run.starts(near).iter().map(|s| s.0).collect();
    assert_eq!(
        members,
        [soul(1), soul(2)].into_iter().collect(),
        "both dance"
    );
    run.stop();
}

/// #5372: anyone near joins an open activity at `any`, or naming no place at all; one farther than twice its role's
/// `within` of the opener (2.6 m here, the role 1 m) is refused `together.too-far` and joins nothing.
#[test]
fn t2_a_join_at_any_is_taken_from_near_and_refused_from_far() {
    let run = serve("join-any");
    let mut c: Vec<Client> = (1..=3).map(|n| run.client(n)).collect();
    let kind = [(1, Value::Text(name(&full(DANCE_NEAR))))];
    let open = run.created(
        &c[0]
            .act("activity:propose", Some(ground()), &kind)
            .expect("proposed"),
    );
    c[0].act(
        "activity:join",
        Some(open),
        &[(1, Value::Text(name("souls:any")))],
    )
    .expect("the opener joins");
    let r = c[2]
        .act("activity:join", Some(open), &[])
        .expect_err("2.6 m off");
    println!("t2: from 2.6 m: {r}");
    assert!(r.contains("together.too-far"), "{r}");
    c[1].act("activity:join", Some(open), &[])
        .expect("from 0.6 m, naming no place");
    run.stop();
}

/// #5378: a gateway's connection to the world that tells it whose clients are connected (its presence frame, as
/// `gatewayd::world_link::presence_frame` writes it): Souls by number, here or not, and whether the word is whole.
fn tell(s: &mut UnixStream, rows: &[(u64, bool)], whole: bool) {
    let grant = |n: u64| {
        let s = soul(n);
        let scope = replica::encode::to_hex(&s.scope().0);
        format!("soul-{scope}-{}", s.counter())
    };
    let rows: Vec<(String, bool)> = rows.iter().map(|(n, h)| (grant(*n), *h)).collect();
    let f = worldd::away::frame(&rows, whole);
    s.write_all(&u32::try_from(f.len()).unwrap().to_be_bytes())
        .unwrap();
    s.write_all(&f).unwrap();
}

/// The `souls:member-gone` events logged: (activity, Soul, away since, when written).
fn gones(run: &Run) -> Vec<(Id, Id, Micros, Micros)> {
    run.entries()
        .into_iter()
        .flat_map(|e| {
            let at = e.envelope.at;
            e.events
                .into_iter()
                .flatten()
                .filter(|ev| ev.name.as_str() == replica::activity::MEMBER_GONE)
                .map(move |ev| {
                    let since = match ev.fields[&4] {
                        Value::Uint(t) => t as Micros,
                        _ => panic!("since"),
                    };
                    (
                        read_id(&ev.fields[&1]).unwrap(),
                        read_id(&ev.fields[&3]).unwrap(),
                        since,
                        at,
                    )
                })
        })
        .collect()
}

/// #5378 T8.1: a member whose Soul's client is away (here a test's 1.5 s, two minutes in a world) is taken out of its
/// activity, a membership change only: the rest are told (`souls:member-gone`, to the members), and its place is free
/// again for a later arrival. A Soul whose client comes back first stays in.
#[test]
fn t8_1_a_member_away_too_long_is_taken_out_and_its_place_is_free() {
    let run = serve_gone("gone-member", Mem::with(Vec::new()), false, 1_500_000);
    let mut c: Vec<Client> = (1..=3).map(|n| run.client(n)).collect();
    let mut gw = UnixStream::connect(&run.path).unwrap();
    tell(&mut gw, &[(1, true), (2, true), (3, true)], true);
    // A conversation, two places (#6373: a group's second role takes its seven, so it would not be full of two).
    let kind = [(1, Value::Text(name(&full(TALK))))];
    let open = run.created(
        &c[0]
            .act("activity:propose", Some(ground()), &kind)
            .expect("proposed"),
    );
    for k in [0, 1] {
        c[k].act("activity:join", Some(open), &[]).expect("joined");
    }
    let place = |run: &Run| {
        let (p, _) = run.last(2);
        p
    };
    let stood = place(&run);
    // Soul 1's client goes and comes back within the time: it stays in.
    tell(&mut gw, &[(1, false)], false);
    std::thread::sleep(Duration::from_millis(500));
    tell(&mut gw, &[(1, true)], false);
    // Soul 2's client goes.
    tell(&mut gw, &[(2, false)], false);
    assert!(until(&run, |r| !gones(r).is_empty()), "Soul 2 never gone");
    std::thread::sleep(Duration::from_millis(2_000));
    let g = gones(&run);
    println!("t8.1: gone {g:?}");
    assert_eq!(g.len(), 1, "Soul 2 alone, once: {g:?}");
    let (activity, who, since, at) = g[0];
    assert_eq!((activity, who), (open, soul(2)));
    assert!(
        at - since >= 1_500_000,
        "after its time away: {}",
        at - since
    );
    assert_eq!(place(&run), stood, "Soul 2 was not moved");
    // Its place is free: Soul 3 takes it, and Soul 2, back, finds the group full.
    c[2].act("activity:join", Some(open), &[])
        .expect("Soul 3 joins in Soul 2's place");
    tell(&mut gw, &[(2, true)], false);
    let r = c[1]
        .act("activity:join", Some(open), &[])
        .expect_err("full again");
    assert!(r.contains("activity-full"), "{r}");
    run.stop();
}

/// #5378: Soul `n`'s intent `verb` (its `sequence`) on `target`, as its client sends it, never expiring.
fn intent_bytes(n: u64, sequence: u64, verb: &str, target: Id, p: &[(u64, Value)]) -> Vec<u8> {
    let i = Intent {
        actor: Actor::Soul(soul(n)),
        verb: name(verb),
        target: Some(Target::Node(target)),
        parameters: p.iter().cloned().collect(),
        sequence,
        basis: Version {
            lineage: LINEAGE,
            zone: Id::new(LINEAGE, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: i64::MAX,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

/// A lockstep world of the test's kinds on `store` (a restart when it holds a log), a Soul gone after 1 s away.
fn lockstep(store: Mem) -> answers::World {
    lockstep_of(store, 4, 1_000_000)
}

/// [`lockstep`] with Souls 1 to `souls` on the ground, a Soul gone after `gone_after` away (#6481 A2).
fn lockstep_of(store: Mem, souls: u64, gone_after: Micros) -> answers::World {
    let (mut cfg, rules) = config(false, gone_after);
    cfg.bodies = Some(Box::new(move |placed: &worldd::bodies::Placed| {
        bodies_of(false, placed, souls)
    }));
    cfg.lockstep = true;
    cfg.measures = false;
    answers::start(world_of(souls), rules, store, cfg).expect("the world starts")
}

/// Runs a lockstep world to the end of tick `tick`.
fn run_to(w: &answers::World, tick: i64) {
    let (done, ran) = std::sync::mpsc::channel();
    w.events.send(answers::Event::RunTo { tick, done }).unwrap();
    ran.recv_timeout(Duration::from_secs(60)).unwrap();
}

/// The effect records of `store`'s log, and its presence words with their ticks.
fn logged(store: &Mem) -> (Vec<Vec<u8>>, Vec<(u64, sim::recorder::Input)>) {
    let records = recover(&store.0.lock().unwrap().bytes).unwrap().records;
    let words = sim::recorder::inputs(&records)
        .unwrap()
        .into_iter()
        .flat_map(|(tick, inputs)| {
            inputs
                .into_iter()
                .filter(|i| matches!(i, sim::recorder::Input::Presence { .. }))
                .map(move |i| (tick, i))
        })
        .collect();
    (records, words)
}

/// The events named `name` in `records`.
fn named(records: &[Vec<u8>], name: &str) -> usize {
    records
        .iter()
        .filter(|r| !sim::recorder::is_input(r))
        .flat_map(|r| Part::read(r).unwrap().effects)
        .flat_map(|e| e.events.into_iter().flatten())
        .filter(|ev| ev.name.as_str() == name)
        .count()
}

/// #5378: the presence words are the log's inputs like any other. In a lockstep world Souls 1 and 2 join a group; the
/// gateway's whole word has both here, then its connection ends; a second later both are gone and the group ends.
/// - **Replay:** a fresh world fed the run's intents at their ticks and its recorded presence words at theirs
///   (`Event::InputAt`) writes the same effects, byte for byte (`recorder::effect_hash`).
/// - **Restore:** the same run stopped at tick 10, just after the gateway went and before anyone is gone, and started
///   again from its log, reads the presence words from the log and frees both on the same ticks.
#[test]
fn t8_a_log_with_presence_words_replays_and_restores_to_the_same_effects() {
    let kind = [(1, Value::Text(name(&full(GROUP))))];
    let propose = (2, intent_bytes(1, 1, "activity:propose", ground(), &kind));
    let arrive = |w: &answers::World, (tick, bytes): &(i64, Vec<u8>)| {
        let (reply, rx) = std::sync::mpsc::channel();
        w.events
            .send(answers::Event::ArrivalAt {
                tick: *tick,
                bytes: bytes.clone(),
                reply,
            })
            .unwrap();
        rx
    };
    let effects = |records: &[Vec<u8>]| -> Vec<Effect> {
        records
            .iter()
            .filter(|r| !sim::recorder::is_input(r))
            .flat_map(|r| Part::read(r).unwrap().effects)
            .collect()
    };
    // The script: propose at tick 2, the whole word, both join at tick 5, the gateway goes after tick 8; stopped and
    // started again after tick 10 when `restart`; run to tick 60.
    let run = |restart: bool| {
        let store = Mem::with(Vec::new());
        let mut w = lockstep(store.clone());
        let mut replies = vec![arrive(&w, &propose)];
        w.events
            .send(answers::Event::Presence(
                1,
                vec![(soul(1), true), (soul(2), true)],
                true,
            ))
            .unwrap();
        run_to(&w, 4);
        let group = effects(&logged(&store).0)
            .iter()
            .find_map(|e| match &e.body {
                Body::Changes(cs) => cs.iter().find_map(|c| match &c.change {
                    Change::Create { node, kind, .. } if kind.as_str() == full(GROUP) => {
                        Some(*node)
                    }
                    _ => None,
                }),
                _ => None,
            })
            .expect("the group proposed");
        let joins = vec![
            (5, intent_bytes(1, 2, "activity:join", group, &[])),
            (5, intent_bytes(2, 1, "activity:join", group, &[])),
        ];
        replies.extend(joins.iter().map(|j| arrive(&w, j)));
        run_to(&w, 8);
        w.events.send(answers::Event::PresenceEnded(1)).unwrap();
        run_to(&w, 10);
        assert_eq!(named(&logged(&store).0, replica::activity::MEMBER_GONE), 0);
        if restart {
            w.stop();
            w = lockstep(store.clone());
        }
        run_to(&w, 60);
        w.stop();
        drop(replies);
        let (records, words) = logged(&store);
        (records, words, joins)
    };
    let gone_at = |records: &[Vec<u8>]| -> Vec<Micros> {
        effects(records)
            .iter()
            .filter(|e| {
                e.events
                    .iter()
                    .flatten()
                    .any(|ev| ev.name.as_str() == replica::activity::MEMBER_GONE)
            })
            .map(|e| e.envelope.at)
            .collect()
    };
    let (records, words, joins) = run(false);
    assert_eq!(
        named(&records, replica::activity::MEMBER_GONE),
        2,
        "both gone"
    );
    assert_eq!(named(&records, "souls:activity-left"), 2);
    assert_eq!(
        words.len(),
        2,
        "the whole word and the gateway's end: {words:?}"
    );
    let ticks: Vec<u64> = words.iter().map(|w| w.0).collect();
    println!(
        "t8 replay: presence words at ticks {ticks:?}; gone at {:?}",
        gone_at(&records)
    );

    // Replay: the intents and the presence words, each at its tick.
    let again = Mem::with(Vec::new());
    let r = lockstep(again.clone());
    let replies: Vec<_> = std::iter::once(&propose)
        .chain(&joins)
        .map(|a| arrive(&r, a))
        .collect();
    for (tick, input) in &words {
        r.events
            .send(answers::Event::InputAt {
                tick: i64::try_from(*tick).unwrap(),
                input: input.clone(),
            })
            .unwrap();
    }
    run_to(&r, 60);
    r.stop();
    drop(replies);
    let (replayed, _) = logged(&again);
    assert_eq!(
        sim::recorder::effect_hash(&records),
        sim::recorder::effect_hash(&replayed),
        "the replay writes the same effects"
    );

    // Restore: stopped after tick 10 and started again from its log.
    let (restored, _, _) = run(true);
    assert_eq!(
        gone_at(&restored),
        gone_at(&records),
        "the restarted world frees both from the logged presence words, on the same ticks"
    );
}

/// #5378 T8.3: when the gateway's connection ends nobody's client is connected; after the time away every member is
/// taken out, and an activity with no members left ends: nothing outlives it with nobody connected.
#[test]
fn t8_3_an_activity_with_nobody_connected_ends() {
    let run = serve_gone("gone-all", Mem::with(Vec::new()), false, 1_000_000);
    let mut c: Vec<Client> = (1..=2).map(|n| run.client(n)).collect();
    let mut gw = UnixStream::connect(&run.path).unwrap();
    tell(&mut gw, &[(1, true), (2, true)], true);
    let kind = [(1, Value::Text(name(&full(GROUP))))];
    let open = run.created(
        &c[0]
            .act("activity:propose", Some(ground()), &kind)
            .expect("proposed"),
    );
    for k in [0, 1] {
        c[k].act("activity:join", Some(open), &[]).expect("joined");
    }
    drop(gw);
    let removed = |run: &Run| {
        run.entries().iter().any(|e| match &e.body {
            Body::Changes(cs) => cs
                .iter()
                .any(|c| matches!(c.change, Change::Remove { node } if node == open)),
            _ => false,
        })
    };
    assert!(until(&run, removed), "the activity never ended");
    let who: BTreeSet<Id> = gones(&run).iter().map(|g| g.1).collect();
    println!("t8.3: gone {who:?}; the activity's node removed");
    assert_eq!(who, BTreeSet::from([soul(1), soul(2)]));
    run.stop();
}

/// Trial of 25 Nov: partners in a paired activity faced different ways. Two who begin an activity of two whose roles
/// say nowhere to stand (a conversation, a handshake here) turn to face each other: Soul 1 faces Soul 2, 0.6 m west
/// of it, and Soul 2 faces Soul 1.
#[test]
fn trial_partners_of_two_face_each_other_as_it_begins() {
    let run = serve("face-each-other");
    let mut c: Vec<Client> = (1..=2).map(|n| run.client(n)).collect();
    let shake = run.created(&c[0].offer(HANDSHAKE, 2).expect("offered"));
    c[1].act("activity:accept", Some(shake), &[])
        .expect("accepted");
    std::thread::sleep(Duration::from_millis(1_000));
    let ((p1, q1), (p2, q2)) = (run.last(1), run.last(2));
    let cos = |q: Quat, from: Vec3, to: Vec3| {
        let (f, d) = (ahead(q), (to.x - from.x, to.z - from.z));
        let len = ((i128::from(d.0).pow(2) + i128::from(d.1).pow(2)).isqrt()) as f64;
        (i128::from(f.0) * i128::from(d.0) + i128::from(f.1) * i128::from(d.1)) as f64 / (len * 1e6)
    };
    let (c1, c2) = (cos(q1, p1, p2), cos(q2, p2, p1));
    println!("trial: Soul 1 faces Soul 2 at cos {c1:.3}, Soul 2 faces Soul 1 at cos {c2:.3}");
    assert!(c1 > 0.95 && c2 > 0.95, "face to face: {c1:.3} {c2:.3}");
    run.stop();
}

/// Review of #4925: turning two who begin to talk to face each other takes nothing from their legs. Soul 2 follows
/// Soul 1, then the two begin a conversation: nobody leaves the follow, and Soul 2 still follows Soul 1 over a 10 m
/// walk (within 2.5 m of its place behind, walked, never placed).
#[test]
fn trial_a_follower_who_begins_to_talk_goes_on_following() {
    let run = serve("follow-talk");
    let (mut a, mut b) = (run.client(1), run.client(2));
    let follow = run.created(&b.offer(FOLLOW, 1).expect("Soul 2 offers to follow"));
    a.act("activity:accept", Some(follow), &[])
        .expect("Soul 1 accepts");
    std::thread::sleep(Duration::from_millis(300));
    let started = |run: &Run| {
        run.entries()
            .into_iter()
            .flat_map(|e| e.events.into_iter().flatten())
            .filter(|ev| ev.name.as_str() == "souls:activity-started")
            .count()
    };
    let (lefts, begun) = (run.lefts(), started(&run));
    let talk = run.created(&b.offer(TALK, 1).expect("Soul 2 offers to talk"));
    a.act("activity:accept", Some(talk), &[])
        .expect("Soul 1 talks while followed");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(started(&run), begun + 1, "the conversation started");
    assert_eq!(run.lefts(), lefts, "nobody left the follow");
    let from = run.rows().len();
    a.act(
        "eden:walk",
        Some(ground()),
        &[(1, walk_to(-30_000_000, 30_000_000))],
    )
    .expect("Soul 1 walks");
    std::thread::sleep(Duration::from_millis(2_000));
    let (worst, step, leader, follower) = track(&run, from);
    println!(
        "trial: talking, the follower within {} mm of its place; at most {} mm a tick",
        worst / 1000,
        step / 1000
    );
    assert!(worst <= 2_500_000, "within 2.5 m of its place: {worst} µm");
    assert!(
        step <= 200_000,
        "walked, never placed: {step} µm in one tick"
    );
    let apart = (((follower.x - leader.x) as i128).pow(2)
        + ((follower.z - leader.z) as i128).pow(2))
    .isqrt();
    assert!(
        apart < 3_000_000,
        "the follower ended behind: {follower:?} {leader:?}"
    );
    run.stop();
}

/// How far `q`, the facing of a body at `from`, turns from `to`, degrees (0 facing it).
fn off(q: Quat, from: Vec3, to: Vec3) -> f64 {
    let (f, d) = (ahead(q), (to.x - from.x, to.z - from.z));
    let len = ((i128::from(d.0).pow(2) + i128::from(d.1).pow(2)).isqrt()) as f64;
    let cos = (i128::from(f.0) * i128::from(d.0) + i128::from(f.1) * i128::from(d.1)) as f64
        / (len * 1e6);
    cos.clamp(-1.0, 1.0).acos().to_degrees()
}

/// Offers `kind` from Soul 1 to Souls 2, 3 and 4 at once, a group's offer.
fn offer_to_three(c: &mut Client, kind: &str) -> Vec<u64> {
    let asked = Value::Array((2..=4).map(|n| soul(n).to_value()).collect());
    c.act(
        "activity:offer",
        Some(ground()),
        &[
            (1, Value::Text(name(&full(kind)))),
            (2, Value::Text(name(GIVER))),
            (3, asked),
        ],
    )
    .expect("offered to three")
}

/// #423: a standing group faces its middle. Soul 1 offers a group with nowhere to stand to Souls 2, 3 and 4, who
/// accept one after another: as it begins the first two face each other, and as each later one joins, every member
/// turns to the new middle, each within 5 degrees of it (Souls 1 to 3 stand in a row, Soul 4 1.5 m north of it).
#[test]
fn a_standing_group_faces_its_middle_as_it_begins_and_as_each_joins() {
    let run = serve("group-middle");
    let mut c: Vec<Client> = (1..=4).map(|n| run.client(n)).collect();
    let group = run.created(&offer_to_three(&mut c[0], GROUP));
    for (k, member) in c.iter_mut().enumerate().skip(1) {
        member
            .act("activity:accept", Some(group), &[])
            .expect("accepted");
        std::thread::sleep(Duration::from_millis(500));
        let poses: Vec<(Vec3, Quat)> = (1..=k as u64 + 1).map(|n| run.last(n)).collect();
        let n = poses.len() as i64;
        let middle = Vec3::new(
            poses.iter().map(|p| p.0.x).sum::<i64>() / n,
            0,
            poses.iter().map(|p| p.0.z).sum::<i64>() / n,
        );
        let offs: Vec<f64> = poses.iter().map(|(p, q)| off(*q, *p, middle)).collect();
        println!("#423: a group of {n}, each off its middle by {offs:.1?} degrees");
        assert!(
            offs.iter().all(|d| *d <= 5.0),
            "a group of {n} faces its middle: {offs:.1?}"
        );
    }
    run.stop();
}

/// #423: a member of a group with places that is left where it stands faces the group's middle. The group's members
/// stand on a 1 m ring, walked there from within 0.5 m of its middle: Souls 1 and 2, 0.3 m either side of it as the
/// group begins, walk to their places; Souls 3 and 4, who join from 2.3 m and 2.0 m off, stay where they stand and
/// each turns to the middle, within 5 degrees of it. Soul 3 already faces it (+x, the facing it starts with), so Soul 4,
/// 49 degrees off it before the change, is the one that shows the turn (review).
#[test]
fn a_member_left_where_it_stands_faces_its_groups_middle() {
    let run = serve("group-left");
    let mut c: Vec<Client> = (1..=4).map(|n| run.client(n)).collect();
    let group = run.created(&offer_to_three(&mut c[0], GROUP_AT));
    let middle = Vec3::new((at(1).x + at(2).x) / 2, 0, at(1).z);
    for member in c.iter_mut().skip(1) {
        member
            .act("activity:accept", Some(group), &[])
            .expect("accepted");
        std::thread::sleep(Duration::from_millis(300));
    }
    std::thread::sleep(Duration::from_millis(500));
    for n in [3, 4] {
        let (p, q) = run.last(n);
        let d = off(q, p, middle);
        println!("#423: Soul {n}, left where it stands, is off the middle by {d:.1} degrees");
        assert_eq!(
            (p.x, p.z),
            (at(n).x, at(n).z),
            "Soul {n} stays where it stands"
        );
        assert!(d <= 5.0, "Soul {n} faces the middle: {d:.1} degrees off");
    }
    run.stop();
}

/// #6481 A1 and A3 on a served world: a ring of three (a lead and two) stands round one middle facing it; a fourth
/// joins after it started and all four take their places again on the ring for four; the world restarts and each keeps
/// where it stands, the ring still on; then one leaves and the three left close up on the ring for three, its frame and
/// order derived again where they stand. Each place is walked to (never more than 0.2 m a tick).
#[test]
fn i6481_a_ring_takes_its_places_again_on_each_join_and_leave_across_a_restart() {
    let run = serve("ring");
    let mut c: Vec<Client> = (1..=4).map(|n| run.client(n)).collect();
    let asked = Value::Array((2..=4).map(|n| soul(n).to_value()).collect());
    let offered = c[0]
        .act(
            "activity:offer",
            Some(ground()),
            &[
                (1, Value::Text(name(&full(RING)))),
                (2, Value::Text(name(GIVER))),
                (3, asked),
            ],
        )
        .expect("offered to three");
    let ring = run.created(&offered);
    for cl in c.iter_mut().skip(1).take(2) {
        cl.act("activity:accept", Some(ring), &[])
            .expect("accepted");
    }
    // Whether `who` stand on a ring `radius` µm round `middle` (their middle, once known), each facing it, no two nearer
    // than a body's clearance: their middle if so, else what is not yet so. `say` prints where each stands.
    let on_ring = |run: &Run,
                   who: &[u64],
                   radius: i64,
                   middle: Option<Vec3>,
                   say: bool|
     -> Result<Vec3, String> {
        let ps: Vec<(Vec3, Quat)> = who.iter().map(|n| run.last(*n)).collect();
        let k = ps.len() as i64;
        let m = middle.unwrap_or_else(|| {
            let s = ps.iter().fold((0, 0), |s, (p, _)| (s.0 + p.x, s.1 + p.z));
            Vec3::new(s.0 / k, 0, s.1 / k)
        });
        for (n, (p, q)) in who.iter().zip(&ps) {
            let r = apart(*p, m);
            let f = ahead(*q);
            let inward =
                i128::from(f.0) * i128::from(m.x - p.x) + i128::from(f.1) * i128::from(m.z - p.z);
            if say {
                println!(
                    "i6481: {} of {k}: Soul {n} {r} µm from the middle, facing {f:?}",
                    who.len()
                );
            }
            if (r - radius).abs() > 60_000 {
                return Err(format!("Soul {n} on the ring of {radius}: {r} µm"));
            }
            if inward <= i128::from(r) * 900_000 {
                return Err(format!("Soul {n} faces the middle: {f:?}"));
            }
        }
        for (i, (a, _)) in ps.iter().enumerate() {
            for (b, _) in &ps[i + 1..] {
                if apart(*a, *b) < 500_000 {
                    return Err(format!("two {} µm apart", apart(*a, *b)));
                }
            }
        }
        Ok(m)
    };
    // The ring once each has walked to its place and turned to the middle (#6481): waited for as `until` waits, never a
    // fixed time, which a loaded machine outruns (a fourth still walking in at 4 s, 57 mm short and facing its way).
    let check = |run: &Run, who: &[u64], radius: i64, middle: Option<Vec3>| -> Vec3 {
        until(run, |r| on_ring(r, who, radius, middle, false).is_ok());
        on_ring(run, who, radius, middle, true).unwrap_or_else(|e| panic!("{e}"))
    };
    let middle = check(&run, &[1, 2, 3], 600_000, None);
    // A fourth joins: all four take their places again.
    c[3].act("activity:accept", Some(ring), &[])
        .expect("the fourth");
    let from = run.poses().len();
    check(&run, &[1, 2, 3, 4], 600_000, Some(middle));
    let walked = |run: &Run, from: usize| {
        let mut last: BTreeMap<Id, Vec3> = BTreeMap::new();
        let mut step = 0;
        for (b, p) in run.poses().into_iter().skip(from) {
            if let Some(l) = last.insert(b, p.position) {
                step = step.max(apart(p.position, l));
            }
        }
        assert!(step <= 200_000, "walked, never placed: {step} µm in a tick");
    };
    walked(&run, from);
    // The restart: each is set down where it stood, and the activity moves nobody.
    let before: Vec<Vec3> = (1..=4).map(|n| run.last(n).0).collect();
    let lefts = run.lefts();
    let store = run.store.clone();
    drop(c);
    run.stop();
    let run = serve_on("ring-2", store);
    let mut c: Vec<Client> = (1..=4).map(|n| run.client(n)).collect();
    // Each client's intents go on from past the ones the log already holds (as the other restart tests do).
    for cl in &mut c {
        cl.2 = 100;
    }
    std::thread::sleep(Duration::from_millis(1_500));
    assert_eq!(run.lefts(), lefts, "the ring is still on after the restart");
    for n in 1..=4u64 {
        let d = apart(run.last(n).0, before[n as usize - 1]);
        assert!(
            d <= 20_000,
            "Soul {n} kept its place over the restart: {d} µm off"
        );
    }
    // One leaves: the three left close up on the ring for three, its frame and order derived again where they stand.
    let from = run.poses().len();
    c[1].act("activity:leave", Some(ring), &[]).expect("left");
    assert!(until(&run, |r| r.lefts() == lefts + 1), "Soul 2 left");
    check(&run, &[1, 3, 4], 600_000, None);
    walked(&run, from);
    run.stop();
}

/// #6481: a ring whose members stand clustered where they accepted. Four Souls stand on the corners of a 0.7 m square,
/// then make a ring of four (0.6 m round their middle): every ring place lies within a body's clearance (560 mm) of a
/// co-member still at rest on its corner, and each still walks to its place, the ring formed.
#[test]
fn i6481_a_ring_forms_from_members_clustered_where_they_accepted() {
    let run = serve("ring-cluster");
    let mut c: Vec<Client> = (1..=4).map(|n| run.client(n)).collect();
    let corners = [
        (-41_350_000, 29_650_000),
        (-40_650_000, 29_650_000),
        (-40_650_000, 30_350_000),
        (-41_350_000, 30_350_000),
    ];
    for (cl, (x, z)) in c.iter_mut().zip(corners) {
        cl.act("eden:walk", Some(ground()), &[(1, walk_to(x, z))])
            .expect("walked to its corner");
    }
    std::thread::sleep(Duration::from_millis(6_000));
    let stood: Vec<Vec3> = (1..=4).map(|n| run.last(n).0).collect();
    println!("i6481 cluster: stood {stood:?}");
    let asked = Value::Array((2..=4).map(|n| soul(n).to_value()).collect());
    let offered = c[0]
        .act(
            "activity:offer",
            Some(ground()),
            &[
                (1, Value::Text(name(&full(RING)))),
                (2, Value::Text(name(GIVER))),
                (3, asked),
            ],
        )
        .expect("offered to three");
    let ring = run.created(&offered);
    for cl in c.iter_mut().skip(1) {
        cl.act("activity:accept", Some(ring), &[])
            .expect("accepted");
    }
    std::thread::sleep(Duration::from_millis(6_000));
    let ps: Vec<Vec3> = (1..=4).map(|n| run.last(n).0).collect();
    let m = Vec3::new(
        ps.iter().map(|p| p.x).sum::<i64>() / 4,
        0,
        ps.iter().map(|p| p.z).sum::<i64>() / 4,
    );
    let moved: Vec<i64> = ps.iter().zip(&stood).map(|(p, s)| apart(*p, *s)).collect();
    let radii: Vec<i64> = ps.iter().map(|p| apart(*p, m)).collect();
    println!("i6481 cluster: moved {moved:?} µm; from the middle {radii:?} µm");
    for (n, r) in radii.iter().enumerate() {
        assert!(
            (r - 600_000).abs() <= 60_000,
            "Soul {} on the ring of 600 mm: {r} µm (moved {moved:?})",
            n + 1
        );
    }
    run.stop();
}

/// #6481 A1: twelve Souls make a story ring, four leave and it closes. Soul 1 offers the ring (the story circle's: 0.9 m
/// apart, facing its middle, up to 30) to eleven, who accept one a second, none refused `activity-full`. All twelve
/// stand on one ring of 1.72 m (`replica::arrange`: 0.9 m times twelve round) facing its middle; then Souls 2, 5, 8 and
/// 11 leave, one a second, and the eight who stay close up on the ring for eight (1.15 m), facing its middle. Each
/// place is walked to (never more than 0.2 m a tick). A lockstep world, the intents at set ticks (#7470).
#[test]
fn i6481_a1_twelve_stand_on_one_ring_and_it_closes_when_four_leave() {
    const N: u64 = 12;
    const SECOND: i64 = 20;
    let store = Mem::with(Vec::new());
    let w = lockstep_of(store.clone(), N, worldd::away::GONE_AFTER);
    let run = Run {
        world: w,
        store,
        path: std::path::PathBuf::new(),
    };
    let w = &run.world;
    let arrive = |tick: i64, bytes: Vec<u8>| {
        let (reply, rx) = std::sync::mpsc::channel();
        w.events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
        rx
    };
    // The answer: a receipt, or the refusal's name.
    let answer = |rx: &std::sync::mpsc::Receiver<Vec<u8>>, what: &str| -> Result<(), String> {
        let f = rx
            .try_recv()
            .unwrap_or_else(|_| panic!("{what}: no answer"));
        let Value::Map(m) = decode(&f).unwrap().value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = m.get(&2) else {
            panic!("an answer")
        };
        match (a.get(&3), a.get(&4)) {
            (Some(Value::Uint(1)), _) => Ok(()),
            (_, Some(Value::Text(t))) => Err(t.as_str().to_owned()),
            other => panic!("{what}: {other:?}"),
        }
    };
    let asked = Value::Array((2..=N).map(|n| soul(n).to_value()).collect());
    let offer = [
        (1, Value::Text(name(&full(RING)))),
        (2, Value::Text(name(GIVER))),
        (3, asked),
    ];
    let offered = arrive(2, intent_bytes(1, 1, "activity:offer", ground(), &offer));
    run_to(w, 4);
    answer(&offered, "offered to eleven").expect("offered");
    let ring = run
        .entries()
        .iter()
        .find_map(|e| match &e.body {
            Body::Changes(cs) => cs.iter().find_map(|c| match &c.change {
                Change::Create { node, kind, .. } if kind.as_str() == full(RING) => Some(*node),
                _ => None,
            }),
            _ => None,
        })
        .expect("the ring offered");
    // Eleven accept, one a second.
    let mut tick = 5;
    for n in 2..=N {
        let rx = arrive(tick, intent_bytes(n, 1, "activity:accept", ring, &[]));
        run_to(w, tick + 1);
        assert_eq!(answer(&rx, "accepted"), Ok(()), "Soul {n} joins the ring");
        tick += SECOND;
    }
    // 20 s for every place to be walked to.
    tick += 20 * SECOND;
    run_to(w, tick);
    // A ring of `who`, `radius` µm round their middle, each facing it, no two nearer than a body's clearance.
    let check = |who: &[u64], radius: i64| {
        let ps: Vec<(Vec3, Quat)> = who.iter().map(|n| run.last(*n)).collect();
        let k = ps.len() as i64;
        let s = ps.iter().fold((0, 0), |s, (p, _)| (s.0 + p.x, s.1 + p.z));
        let m = Vec3::new(s.0 / k, 0, s.1 / k);
        for (n, (p, q)) in who.iter().zip(&ps) {
            let (r, f) = (apart(*p, m), ahead(*q));
            let inward =
                i128::from(f.0) * i128::from(m.x - p.x) + i128::from(f.1) * i128::from(m.z - p.z);
            println!(
                "i6481 a1: {k} on the ring: Soul {n} {r} µm from the middle, off it by {:.1} degrees",
                off(*q, *p, m)
            );
            assert!(
                (r - radius).abs() <= 60_000,
                "Soul {n} on the ring of {radius} µm for {k}: {r} µm"
            );
            assert!(
                inward > i128::from(r) * 900_000,
                "Soul {n} faces the middle: {f:?}"
            );
        }
        for (i, (a, _)) in ps.iter().enumerate() {
            for (b, _) in &ps[i + 1..] {
                assert!(apart(*a, *b) >= 500_000, "two {} µm apart", apart(*a, *b));
            }
        }
    };
    let all: Vec<u64> = (1..=N).collect();
    check(&all, 900_000 * 12 * 1000 / 6283);
    // Four leave, one a second; the eight who stay close up.
    let leavers = [2, 5, 8, 11];
    let from = run.poses().len();
    // Each at a tick the world has not run yet.
    tick += 1;
    let mut left = Vec::new();
    for n in leavers {
        left.push((
            n,
            arrive(tick, intent_bytes(n, 2, "activity:leave", ring, &[])),
        ));
        tick += SECOND;
        run_to(w, tick - 1);
    }
    tick += 20 * SECOND;
    run_to(w, tick);
    for (n, rx) in &left {
        assert_eq!(answer(rx, "left"), Ok(()), "Soul {n} leaves");
    }
    let stay: Vec<u64> = all
        .iter()
        .copied()
        .filter(|n| !leavers.contains(n))
        .collect();
    check(&stay, 900_000 * 8 * 1000 / 6283);
    let mut last: BTreeMap<Id, Vec3> = BTreeMap::new();
    let mut step = 0;
    for (b, p) in run.poses().into_iter().skip(from) {
        if let Some(l) = last.insert(b, p.position) {
            step = step.max(apart(p.position, l));
        }
    }
    assert!(step <= 200_000, "walked, never placed: {step} µm in a tick");
    run.stop();
}

/// #6491 A1 and A2 on a served world: Soul 1 offers the partner dance to Souls 2, 3 and 4, who accept. They stand as
/// two pairs (1 and 2, 3 and 4, in joining order), partners 0.6 m apart facing each other, and each pair on one beat holds
/// its partner's hand (its held move aimed at its partner). Soul 4 leaves: Soul 3's hand is let go at once, Souls 1
/// and 2 hold on, and Soul 3 stays a member where it stands. Soul 4 walks off and joins again: it walks to the free
/// place facing Soul 3 and the two hold hands.
#[test]
fn i6491_two_facing_pairs_hold_hands_and_one_left_waits_for_the_next_to_join() {
    let run = serve("pairs");
    let mut c: Vec<Client> = (1..=4).map(|n| run.client(n)).collect();
    let dance = run.created(&offer_to_three(&mut c[0], PAIRS));
    for cl in c.iter_mut().skip(1) {
        cl.act("activity:accept", Some(dance), &[])
            .expect("accepted");
    }
    std::thread::sleep(Duration::from_millis(6_000));
    let facing = |run: &Run, a: u64, b: u64| {
        let ((pa, qa), (pb, qb)) = (run.last(a), run.last(b));
        let d = apart(pa, pb);
        let (oa, ob) = (off(qa, pa, pb), off(qb, pb, pa));
        println!(
            "i6491: Souls {a} and {b} {d} µm apart, off each other by {oa:.1} and {ob:.1} degrees"
        );
        assert!(
            (d - 600_000).abs() <= 100_000,
            "Souls {a} and {b}: {d} µm apart"
        );
        assert!(
            oa <= 10.0 && ob <= 10.0,
            "Souls {a} and {b} face each other: {oa:.1}, {ob:.1}"
        );
    };
    facing(&run, 1, 2);
    facing(&run, 3, 4);
    let holds = |run: &Run| -> BTreeSet<(Id, Id)> {
        run.touches()
            .iter()
            .filter(|t| t.1 == "souls:hold_hand")
            .map(|t| (t.0, t.2))
            .collect()
    };
    let pairs = BTreeSet::from([
        (soul(1), soul(2)),
        (soul(2), soul(1)),
        (soul(3), soul(4)),
        (soul(4), soul(3)),
    ]);
    assert_eq!(holds(&run), pairs, "each holds its partner's hand");
    // On the world's beat: each pair's holds start together, on a whole beat (a pair whose partner is still walking
    // to its place starts on the next beat after it arrives, as any later joiner does, 0.135 G3).
    let line = replica::time::Timeline::start(
        replica::time::Mapping::new(0, 0, 1, 1).unwrap(),
        replica::time::TickRate::new(0, 0, 20).unwrap(),
        replica::time::Tempo::per_minute(0, 0, 120).unwrap(),
    )
    .unwrap();
    let on_beat = |t: Micros| line.beat_of(t).and_then(|k| line.beat_time(k)) == Ok(t);
    let together = |starts: &[(Id, Micros)], a: u64, b: u64| {
        let at = |n: u64| starts.iter().find(|s| s.0 == soul(n)).map(|s| s.1);
        assert!(
            at(a).is_some() && at(a) == at(b),
            "Souls {a} and {b} on one beat: {starts:?}"
        );
        assert!(on_beat(at(a).unwrap_or(1)), "a whole beat: {starts:?}");
    };
    let starts = run.starts(dance);
    assert_eq!(starts.len(), 4, "one hold each: {starts:?}");
    together(&starts, 1, 2);
    together(&starts, 3, 4);
    assert!(run.ended().is_empty(), "held while all stay");

    // Soul 4 leaves: only Soul 3's hand is let go with its own, at once; Soul 3 stays, where it stands.
    let (stood3, stood4) = (run.last(3).0, run.last(4).0);
    c[3].act("activity:leave", Some(dance), &[])
        .expect("Soul 4 leaves");
    std::thread::sleep(Duration::from_millis(1_000));
    let freed: BTreeSet<Id> = run
        .ended()
        .into_iter()
        .filter(|(_, how)| how == "released")
        .map(|(b, _)| b)
        .collect();
    assert_eq!(
        freed,
        BTreeSet::from([soul(3), soul(4)]),
        "the pair's hands only"
    );
    assert_eq!(run.lefts(), 1, "Soul 3 stays a member");
    assert_eq!(run.last(3).0, stood3, "Soul 3 waits where it stands");

    // Soul 4 walks 1.5 m off and joins again: it takes the free place facing Soul 3, and the two hold hands.
    c[3].act(
        "eden:walk",
        Some(ground()),
        &[(1, walk_to(stood4.x + 1_500_000, stood4.z))],
    )
    .expect("Soul 4 walks off");
    std::thread::sleep(Duration::from_millis(3_000));
    let touched = run.touches().len();
    let started = run.starts(dance).len();
    c[3].act(
        "activity:join",
        Some(dance),
        &[(1, Value::Text(name("souls:any")))],
    )
    .expect("Soul 4 joins again");
    std::thread::sleep(Duration::from_millis(6_000));
    assert!(
        apart(run.last(4).0, stood4) <= 100_000,
        "Soul 4 at the free place: {:?}",
        run.last(4).0
    );
    facing(&run, 3, 4);
    let again: BTreeSet<(Id, Id)> = run.touches()[touched..]
        .iter()
        .map(|t| (t.0, t.2))
        .collect();
    assert_eq!(
        again,
        BTreeSet::from([(soul(3), soul(4)), (soul(4), soul(3))]),
        "the new pair holds hands"
    );
    together(&run.starts(dance)[started..], 3, 4);
    run.stop();
}

/// #6481 A2: twenty Souls do jumping jacks in rows on one beat. One offers content's group jumping jacks (rows 1.5 m
/// apart, its move on the beat) to the other nineteen, who all accept; each walks to its place in the rows (never more
/// than 0.2 m a tick), no two nearer than the rows' 1.5 m, and every member's first move starts on the same beat.
/// Prints each member's place and first start tick. A lockstep world, the intents at set ticks: what it shows is the
/// world's, never a loaded machine's timing (#7470).
#[test]
fn i6481_a2_twenty_do_jumping_jacks_in_rows_on_one_beat() {
    twenty_in_rows(ROWS, 1_500_000, |_| 5);
}

/// [`i6481_a2_twenty_do_jumping_jacks_in_rows_on_one_beat`] with the accepts spread over the ticks, as a loaded machine
/// or nineteen agents spread them (#7475): the rows end the same, 1.5 m apart, every member on one beat. One accept
/// every two ticks left members 1.41 m apart before each walk to a place ended on it.
#[test]
fn i7475_staggered_accepts_end_in_the_same_rows() {
    twenty_in_rows(ROWS, 1_500_000, |n| 5 + 2 * (n as i64 - 2));
}

/// #7534: content's group jumps, read from its entry, takes twenty, past the eight its list of stands held: the rows end
/// 1.6 m apart, every member on one beat.
#[test]
fn i7534_twenty_do_content_group_jumps_in_rows() {
    twenty_in_rows(C_JUMPS, 1_600_000, |_| 5);
}

/// #7534: content's dancing together, read from its entry, takes twenty, past the eight its list of stands held: a ring
/// of twenty whose neighbours stand 1 m apart round its middle, every member on one beat.
#[test]
fn i7534_twenty_dance_together_in_a_ring() {
    twenty_in_rows(C_DANCE, 1_000_000, |_| 5);
}

/// Twenty Souls in activity `plain`, its members' places `spacing` µm from their nearest neighbour, Soul `n`'s accept at
/// tick `accept_at(n)` (#6481 A2, #7475, #7534).
fn twenty_in_rows(plain: &str, spacing: i64, accept_at: impl Fn(u64) -> i64) {
    const N: u64 = MOST_SOULS;
    const TICK: Micros = 50_000;
    let store = Mem::with(Vec::new());
    let w = lockstep_of(store.clone(), N, worldd::away::GONE_AFTER);
    let run = Run {
        world: w,
        store,
        path: std::path::PathBuf::new(),
    };
    let w = &run.world;
    let arrive = |tick: i64, bytes: Vec<u8>| {
        let (reply, rx) = std::sync::mpsc::channel();
        w.events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
        rx
    };
    // The answer's kind: 1 a receipt, 2 a refusal.
    let receipt = |rx: &std::sync::mpsc::Receiver<Vec<u8>>, what: &str| {
        let f = rx
            .try_recv()
            .unwrap_or_else(|_| panic!("{what}: no answer"));
        let Value::Map(m) = decode(&f).unwrap().value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = m.get(&2) else {
            panic!("an answer")
        };
        assert_eq!(a.get(&3), Some(&Value::Uint(1)), "{what}: {a:?}");
    };
    let start: BTreeMap<Id, Vec3> = (1..=N).map(|n| (soul(n), at(n))).collect();
    let asked = Value::Array((2..=N).map(|n| soul(n).to_value()).collect());
    let offer = [
        (1, Value::Text(name(&full(plain)))),
        (2, Value::Text(name(&offerer(plain)))),
        (3, asked),
    ];
    let offered = arrive(2, intent_bytes(1, 1, "activity:offer", ground(), &offer));
    run_to(w, 4);
    receipt(&offered, "offered to nineteen");
    let rows = run
        .entries()
        .iter()
        .find_map(|e| match &e.body {
            Body::Changes(cs) => cs.iter().find_map(|c| match &c.change {
                Change::Create { node, kind, .. } if kind.as_str() == full(plain) => Some(*node),
                _ => None,
            }),
            _ => None,
        })
        .expect("the rows offered");
    let accepts: Vec<_> = (2..=N)
        .map(|n| {
            let bytes = intent_bytes(n, 1, "activity:accept", rows, &[]);
            arrive(accept_at(n), bytes)
        })
        .collect();
    let accepted = (2..=N).map(&accept_at).max().unwrap() + 1;
    run_to(w, accepted);
    for a in &accepts {
        receipt(a, "accepted");
    }
    // Until every member has made a move, or 40 s of world time; then 2 s more.
    let mut tick = accepted;
    while tick < accepted + 800 {
        let moved: BTreeSet<Id> = run.starts(rows).into_iter().map(|s| s.0).collect();
        if moved.len() == N as usize {
            break;
        }
        tick += 10;
        run_to(w, tick);
    }
    run_to(w, tick + 40);
    let mut step = 0;
    let mut last = start.clone();
    for (b, p) in run.poses() {
        if let Some(l) = last.get_mut(&b) {
            step = step.max(apart(p.position, *l));
            *l = p.position;
        }
    }
    let starts = run.starts(rows);
    let mut first: BTreeMap<Id, Micros> = BTreeMap::new();
    for (b, t) in &starts {
        first.entry(*b).or_insert(*t);
    }
    let placed: Vec<(u64, Vec3)> = (1..=N).map(|n| (n, run.last(n).0)).collect();
    let nearest = |n: u64, p: Vec3| {
        placed
            .iter()
            .filter(|(m, _)| *m != n)
            .map(|(_, q)| apart(p, *q))
            .min()
            .unwrap()
    };
    println!("a2: | Soul | place x, z (m) | nearest other (m) | first jump start (tick) |");
    for (n, p) in &placed {
        println!(
            "a2: | {n} | {:.2}, {:.2} | {:.2} | {} |",
            p.x as f64 / 1e6,
            p.z as f64 / 1e6,
            nearest(*n, *p) as f64 / 1e6,
            first
                .get(&soul(*n))
                .map_or("none".to_owned(), |t| (t / TICK).to_string())
        );
    }
    let ticks: BTreeSet<Micros> = first.values().map(|t| t / TICK).collect();
    let spread = ticks.last().zip(ticks.first()).map(|(a, b)| a - b);
    let gaps: Vec<i64> = placed.iter().map(|(n, p)| nearest(*n, *p)).collect();
    let (near, far) = (gaps.iter().min().unwrap(), gaps.iter().max().unwrap());
    println!(
        "a2: {} of {N} jumped; first starts at ticks {ticks:?} (spread {spread:?} ticks); nearest neighbour {near} to {far} µm; largest step {step} µm",
        first.len()
    );
    assert!(step <= 200_000, "walked, never placed: {step} µm in a tick");
    assert_eq!(first.len(), N as usize, "all twenty jump: {first:?}");
    assert_eq!(spread, Some(0), "on one beat: ticks {ticks:?}");
    assert!(
        *near >= spacing - 50_000 && *far <= spacing + 50_000,
        "{spacing} µm apart: nearest neighbour {near} to {far} µm"
    );
    run.stop();
}

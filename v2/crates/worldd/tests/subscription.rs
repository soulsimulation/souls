//! Subscriptions (Engine v2 R4, #2698): a client holds more than one scope, and a change of room adds the new before
//! dropping the old (A5); events addressed to it all arrive under a small budget, which no second passes (A2, A3);
//! a budget below the least is refused; the interest set enters and leaves at two distances. A1 to A4 at scale are
//! measured by `v2/tools/bench/subscription`. A turn into an activity reaches its members alone, live and in a replay
//! (E26a, #3504).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use replica::activity::RoleLink;
use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope as IdScope};
use replica::pose::{Frame, HandOff, Owner, Pose, Quat, Support, Vec3};
use replica::speech::{Said, heard};
use replica::views::Level;
use replica::world_model::{Audience, End, show};
use worldd::views::interest::{ENTER, LEAVE};
use worldd::views::subscription::{Hub, Kind, Request, Scope};

/// A pinned body kind, as a log names it.
const BODY: &str =
    "souls:body@1220ee1ad75a34f067112ef6d2a095fe5bd3e121a75611a1a95ba85198efcb131cb2";

fn id(n: u64) -> Id {
    Id::new(IdScope([7; 16]), n).expect("an id")
}

fn pose(room: Id, x: i64) -> Pose {
    Pose {
        frame: Frame {
            node: room,
            slot: None,
        },
        position: Vec3::new(x, 0, 0),
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: room,
            height: 0,
        },
    }
}

struct W {
    seq: u64,
    at: i64,
}

impl W {
    fn entry(&mut self, node: Id, change: Change) -> Effect {
        self.seq += 1;
        Effect {
            envelope: Envelope {
                sequence: self.seq,
                at: self.at,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node,
            },
            body: Body::Changes(vec![ChangeRec {
                change,
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        }
    }

    fn body(&mut self, b: Id, room: Id, x: i64) -> Effect {
        let c = Change::Create {
            node: b,
            kind: Name::new(BODY).expect("a name"),
            pose: pose(room, x),
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        self.entry(room, c)
    }

    fn walk(&mut self, b: Id, room: Id, x: i64) -> Effect {
        let h = HandOff {
            node: b,
            at: self.at,
            from: Owner::Mover,
            to: Owner::Mover,
            pose: pose(room, x),
            linear: Vec3::new(1_000_000, 0, 0),
            angular: Vec3::ZERO,
        };
        self.entry(b, Change::Motion(h))
    }

    /// One tick: its entries as a part, and the clock moves on 50 ms.
    fn part(&mut self, effects: Vec<Effect>) -> Part {
        let v = Value::Map(
            [
                (
                    1,
                    Value::Bytes(Hash::of(Purpose::Fixture, b"r4").to_bytes()),
                ),
                (
                    2,
                    Value::Array(effects.iter().map(Effect::to_value).collect()),
                ),
            ]
            .into(),
        );
        self.at += 50_000;
        Part::read(&encode(&v).expect("bytes")).expect("a part")
    }
}

fn w() -> W {
    W { seq: 0, at: 0 }
}

#[test]
fn a5_two_scopes_and_the_new_room_before_the_old_is_dropped() {
    let (a, b, c, me) = (id(1), id(2), id(3), id(10));
    let mut w = w();
    let mut hub = Hub::new();
    let e = vec![w.body(me, a, 0)];
    let p = w.part(e);
    hub.tick(&p).expect("a tick");
    let s = hub
        .subscribe(Request {
            scopes: vec![Scope::Follow(me), Scope::Node(c)],
            level: Level::Full,
            budget: 8_000,
        })
        .expect("subscribed");
    assert_eq!(hub.held(s), Some(&[a, c][..]), "two scopes at once");
    let e = vec![w.walk(me, a, 1_000_000)];
    let p = w.part(e);
    hub.tick(&p).expect("a tick");
    hub.drain(s);
    // The body goes into room b.
    let e = vec![w.walk(me, b, 0)];
    let p = w.part(e);
    hub.tick(&p).expect("a tick");
    assert_eq!(hub.held(s), Some(&[c, b][..]), "c kept, b added, a dropped");
    let kinds: Vec<Kind> = hub.drain(s).iter().map(|o| o.kind).collect();
    let added = kinds.iter().position(|k| *k == Kind::Added).expect("added");
    let dropped = kinds
        .iter()
        .position(|k| *k == Kind::Dropped)
        .expect("dropped");
    assert!(added < dropped, "added before dropped: {kinds:?}");
    assert!(
        kinds[added..dropped].contains(&Kind::Cells),
        "the new room's counts come before the old is dropped: {kinds:?}"
    );
    println!("A5: held {{follow, fixed}} = 2 scopes; on a room change the stream reads {kinds:?}");
}

#[test]
fn a3_addressed_events_all_arrive_and_no_second_passes_the_budget() {
    let (hall, me) = (id(1), id(10));
    let mut w = w();
    let mut hub = Hub::new();
    let mut make = vec![w.body(me, hall, 0)];
    for i in 0..60 {
        make.push(w.body(id(100 + i), hall, (i as i64 % 6) * 500_000));
    }
    let p = w.part(make);
    hub.tick(&p).expect("a tick");
    let budget = 600;
    let s = hub
        .subscribe(Request {
            scopes: vec![Scope::Follow(me)],
            level: Level::Full,
            budget,
        })
        .expect("subscribed");
    let mut got = 0;
    let mut sent = 0;
    let mut lowered = false;
    for t in 0..200u64 {
        let moves = (0..60)
            .map(|i| {
                w.walk(
                    id(100 + i),
                    hall,
                    (i as i64 % 6) * 500_000 + t as i64 * 1_000,
                )
            })
            .collect();
        let p = w.part(moves);
        if t < 160 && t % 4 == 0 {
            hub.address(s, format!("receipt {t}").as_bytes())
                .expect("addressed");
            sent += 1;
        }
        hub.tick(&p).expect("a tick");
        for o in hub.drain(s) {
            got += u64::from(o.kind == Kind::Addressed);
            if o.kind == Kind::Grant {
                let v = replica::encode::decode(&o.bytes).expect("an item");
                lowered |= format!("{v:?}").contains("souls:over-budget");
            }
        }
    }
    let st = hub.stats(s).expect("stats").clone();
    println!(
        "A3: budget {budget} B/s, most in a second {} B, addressed {sent} sent, {got} received, level {:?}, gaps {}",
        st.most,
        hub.granted(s).expect("a grant").level,
        st.gaps
    );
    assert_eq!(got, sent, "every addressed event arrives");
    assert!(st.most <= budget, "no second passes the budget");
    assert!(lowered, "the level drop is named in the stream");
    assert_ne!(hub.granted(s).expect("a grant").level, Level::Full);
}

#[test]
fn a_budget_below_the_least_is_refused() {
    let mut hub = Hub::new();
    let e = hub
        .subscribe(Request {
            scopes: vec![Scope::Node(id(1)), Scope::Node(id(2))],
            level: Level::Full,
            budget: 61,
        })
        .expect_err("refused");
    assert_eq!(e.name, "budget-below-minimum");
}

#[test]
fn a_body_enters_the_set_at_one_distance_and_leaves_at_a_larger() {
    let (hall, me, you) = (id(1), id(10), id(11));
    let mut w = w();
    let mut hub = Hub::new();
    let between = (ENTER + LEAVE) / 2;
    let e = vec![w.body(me, hall, 0), w.body(you, hall, between)];
    let p = w.part(e);
    hub.tick(&p).expect("a tick");
    let s = hub
        .subscribe(Request {
            scopes: vec![Scope::Follow(me)],
            level: Level::Full,
            budget: 8_000,
        })
        .expect("subscribed");
    let mut step = |x: i64| {
        let e = vec![w.walk(you, hall, x)];
        let p = w.part(e);
        hub.tick(&p).expect("a tick");
        hub.interest(s).expect("a set").contains(&you)
    };
    assert!(!step(between), "between the two distances, not yet in");
    assert!(step(ENTER - 1), "closer than ENTER: in");
    assert!(step(between), "between: stays");
    assert!(!step(LEAVE), "at LEAVE: out");
}

/// R4b (#3151) A1: the counts by cell come whole once, on join, and as changes after; a client applying them holds
/// the hub's table every world second, and a cell that empties is sent as 0.
#[test]
fn r4b_counts_by_cell_come_whole_on_join_then_as_changes_that_rebuild_the_table() {
    use replica::encode::decode;
    use worldd::views::subscription::GRID;
    let (hall, me) = (id(1), id(10));
    let mut w = w();
    let mut hub = Hub::new();
    let mut make = vec![w.body(me, hall, 0)];
    for i in 0..20 {
        make.push(w.body(id(100 + i), hall, i as i64 * 3_000_000));
    }
    let p = w.part(make);
    hub.tick(&p).expect("a tick");
    let s = hub
        .subscribe(Request {
            scopes: vec![Scope::Follow(me)],
            level: Level::Full,
            budget: 8_000,
        })
        .expect("subscribed");
    let num = |v: &Value| match v {
        Value::Uint(n) => *n as i64,
        Value::Nint(n) => -1 - *n as i64,
        _ => panic!("an integer"),
    };
    let mut table: BTreeMap<(i64, i64), u32> = BTreeMap::new();
    let (mut whole, mut changes, mut emptied) = (0, 0, 0);
    for t in 1..=100i64 {
        // Everyone but me walks 0.5 m a tick, so cells fill and empty.
        let moves = (0..20)
            .map(|i| w.walk(id(100 + i), hall, i as i64 * 3_000_000 + t * 500_000))
            .collect();
        let p = w.part(moves);
        hub.tick(&p).expect("a tick");
        let mut got = false;
        for o in hub.drain(s) {
            if !matches!(o.kind, Kind::Cells | Kind::Changes) {
                continue;
            }
            got = true;
            let Value::Map(m) = decode(&o.bytes).expect("an item").value else {
                panic!("a map")
            };
            if o.kind == Kind::Cells {
                whole += 1;
                table.clear();
            } else {
                changes += 1;
            }
            let Value::Array(rows) = &m[&4] else {
                panic!("rows")
            };
            for r in rows {
                let Value::Array(r) = r else { panic!("a row") };
                let c = (num(&r[0]), num(&r[1]));
                match num(&r[2]) as u32 {
                    0 => {
                        emptied += 1;
                        table.remove(&c)
                    }
                    n => table.insert(c, n),
                };
            }
        }
        if got {
            let want = hub.places().cells(GRID).remove(&hall).expect("the hall").1;
            assert_eq!(table, want, "the client's table at tick {t}");
        }
    }
    println!(
        "R4b A1: {whole} whole table, {changes} changes, {emptied} cells emptied; the table rebuilt equals the hub's every second"
    );
    assert!(emptied > 0, "a cell that empties is sent as 0");
    assert_eq!(whole, 1, "whole only on join");
    assert!(changes >= 4, "changes every second after: {changes}");
}

/// E26a (#3504, A1 and A2): a turn into an activity is sent to its members' subscriptions, each with the entry of the
/// activity's audience and its words, while each is a member, and stops when one leaves; a Soul beside the speaker
/// that is not a member and a public viewer following a member never get it, live or when the log is read again.
#[test]
fn e26a_a_turn_into_an_activity_reaches_its_members_alone_live_and_in_a_replay() {
    let (hall, m1, m2, outsider, act) = (id(1), id(10), id(11), id(12), id(50));
    let store = Arc::new(worldd::words::in_memory(IdScope([9; 16])).expect("a store"));
    let line = |w: &str| {
        store
            .write(w.as_bytes(), Audience::Of(act), m1)
            .expect("kept")
    };
    let (first, second) = (line("shall we go"), line("after the rain"));
    let member = |w: &mut W, link: Id, body: Id| {
        let c = Change::Link {
            link,
            ty: Name::new("souls:member").expect("a name"),
            ends: [body, act],
            owner: End::Second,
            audience: Audience::Everyone,
        };
        w.entry(act, c)
    };
    // A turn by m1 as the world writes it: its hearers the members' bodies at write, in the activity's audience.
    let turn = |w: &mut W, words: Id, hearers: BTreeSet<Id>| {
        let said = Said {
            words,
            reach_mm: 5_000,
            audience: Audience::Of(act),
            hearers,
            length: 1_000_000,
        };
        let mut e = w.entry(m1, Change::Unlink { link: id(999) });
        e.envelope.audience = Audience::Of(act);
        e.body = Body::Changes(Vec::new());
        e.events = Some(vec![said.event()]);
        e
    };
    let mut w = w();
    let bodies = vec![
        w.body(m1, hall, 0),
        w.body(m2, hall, 30_000_000),
        w.body(outsider, hall, 500_000),
    ];
    let mut parts = vec![w.part(bodies)];
    let links = vec![member(&mut w, id(60), m1), member(&mut w, id(61), m2)];
    parts.push(w.part(links));
    let both = BTreeSet::from([m1, m2]);
    let t = turn(&mut w, first, both.clone());
    parts.push(w.part(vec![t]));
    let gone = w.entry(act, Change::Unlink { link: id(61) });
    parts.push(w.part(vec![gone]));
    // Written as if m2 were still a hearer: the hub's own check keeps it from a Soul that left.
    let t = turn(&mut w, second, both);
    parts.push(w.part(vec![t]));

    // Each subscriber: its name, its audiences and the body it follows. The viewer follows m1, as the public.
    let subscribers = [
        ("m1", vec![m1], m1),
        ("m2", vec![m2], m2),
        ("outsider", vec![outsider], outsider),
        ("public viewer", vec![], m1),
    ];
    // The log read live (subscribed once the bodies are made), then read again by a new hub from its first part.
    let mut seen = BTreeMap::new();
    for replay in [false, true] {
        let mut hub = Hub::with_words(store.clone());
        if !replay {
            hub.tick(&parts[0]).expect("a tick");
        }
        let subs: Vec<usize> = subscribers
            .iter()
            .map(|(_, a, b)| {
                let r = Request {
                    scopes: vec![Scope::Follow(*b)],
                    level: Level::Full,
                    budget: 64_000,
                };
                hub.subscribe_as(r, a.iter().copied().collect())
                    .expect("subscribed")
            })
            .collect();
        for p in &parts[usize::from(!replay)..] {
            hub.tick(p).expect("a tick");
        }
        for ((who, _, _), s) in subscribers.iter().zip(subs) {
            let got: Vec<(Audience, Option<String>)> = hub
                .drain(s)
                .iter()
                .filter_map(|o| heard(&o.bytes).expect("an item"))
                .map(|h| {
                    let w = h.words.map(|w| String::from_utf8(w).expect("utf-8"));
                    (h.said.audience, w)
                })
                .collect();
            seen.insert((replay, *who), got);
        }
    }
    for ((replay, who), got) in &seen {
        println!(
            "E26a A2 ({}): {who} heard {:?} of the turns into {}",
            if *replay { "replay" } else { "live" },
            got.iter().map(|(_, w)| w.clone()).collect::<Vec<_>>(),
            show(act)
        );
    }
    let private = |w: &str| (Audience::Of(act), Some(w.to_string()));
    for replay in [false, true] {
        assert_eq!(
            seen[&(replay, "m1")],
            vec![private("shall we go"), private("after the rain")],
            "a member hears every turn, in the activity's audience, with its words"
        );
        assert_eq!(
            seen[&(replay, "m2")],
            vec![private("shall we go")],
            "m2 hears while a member and not after it leaves"
        );
        assert!(seen[&(replay, "outsider")].is_empty(), "not a member");
        assert!(seen[&(replay, "public viewer")].is_empty(), "the public");
    }
}

/// C26 (#3689, A1): a shout is heard farther than a say by the same rule. The world writes both with no hearers
/// (`worldd::words`) and the hub works them out from the reach: a Soul 3 m away hears both, one 8 m away the shout
/// alone, one 20 m away neither; each heard line carries its words and the public audience.
#[test]
fn c26_a_shout_is_heard_farther_than_a_say_by_the_same_rule() {
    let (hall, speaker, near, mid, far) = (id(1), id(10), id(11), id(12), id(13));
    let store = Arc::new(worldd::words::in_memory(IdScope([9; 16])).expect("a store"));
    let line = |w: &str| {
        store
            .write(w.as_bytes(), Audience::Everyone, speaker)
            .expect("kept")
    };
    let (talk, shout) = (line("anyone for bread"), line("the bridge is out"));
    let utter = |w: &mut W, words: Id, reach_mm: u64| {
        let said = Said {
            words,
            reach_mm,
            audience: Audience::Everyone,
            hearers: BTreeSet::new(),
            length: 1_000_000,
        };
        let mut e = w.entry(speaker, Change::Unlink { link: id(999) });
        e.body = Body::Changes(Vec::new());
        e.events = Some(vec![said.event()]);
        e
    };
    const { assert!(worldd::words::SHOUT_REACH_MM > worldd::words::SAY_REACH_MM) };
    assert_eq!(
        worldd::words::SHOUT_REACH_MM as i64,
        replica::speech::Radii::default().loud / 1_000,
        "a shout carries as far as a raised voice"
    );
    let mut w = w();
    let bodies = vec![
        w.body(speaker, hall, 0),
        w.body(near, hall, 3_000_000),
        w.body(mid, hall, 8_000_000),
        w.body(far, hall, 20_000_000),
    ];
    let first = w.part(bodies);
    let a = utter(&mut w, talk, worldd::words::SAY_REACH_MM);
    let b = utter(&mut w, shout, worldd::words::SHOUT_REACH_MM);
    let spoken = w.part(vec![a, b]);
    let mut hub = Hub::with_words(store.clone());
    hub.tick(&first).expect("a tick");
    let follow = |hub: &mut Hub, b: Id| {
        let r = Request {
            scopes: vec![Scope::Follow(b)],
            level: Level::Full,
            budget: 64_000,
        };
        hub.subscribe(r).expect("subscribed")
    };
    let subs: Vec<(Id, usize)> = [near, mid, far]
        .into_iter()
        .map(|b| (b, follow(&mut hub, b)))
        .collect();
    hub.tick(&spoken).expect("a tick");
    let mut got = BTreeMap::new();
    for (b, s) in subs {
        let lines: Vec<(Audience, u64, Option<String>)> = hub
            .drain(s)
            .iter()
            .filter_map(|o| heard(&o.bytes).expect("an item"))
            .map(|h| {
                let w = h.words.map(|w| String::from_utf8(w).expect("utf-8"));
                (h.said.audience, h.said.reach_mm, w)
            })
            .collect();
        println!("C26 A1: {} heard {lines:?}", show(b));
        got.insert(b, lines);
    }
    let said = |reach, w: &str| (Audience::Everyone, reach, Some(w.to_string()));
    let (say_mm, shout_mm) = (worldd::words::SAY_REACH_MM, worldd::words::SHOUT_REACH_MM);
    assert_eq!(
        got[&near],
        vec![
            said(say_mm, "anyone for bread"),
            said(shout_mm, "the bridge is out")
        ]
    );
    assert_eq!(got[&mid], vec![said(shout_mm, "the bridge is out")]);
    assert!(got[&far].is_empty(), "beyond a shout's reach");
}

#[test]
/// #3915: an entry that puts a thing into a closed container is sent to its actor alone; a Soul standing by is not
/// sent it, and so is never handed the thing's id or its new place.
fn a_hide_into_a_closed_container_reaches_its_actor_alone() {
    use replica::effects::TransferRec;
    use replica::rules::json::parse;
    use worldd::closed::Closed;
    const STUMP: &str =
        "test:stump@1220ee1ad75a34f067112ef6d2a095fe5bd3e121a75611a1a95ba85198efcb131cb3";
    const APPLE: &str =
        "test:apple@1220ee1ad75a34f067112ef6d2a095fe5bd3e121a75611a1a95ba85198efcb131cb4";
    let entry = parse(
        r#"{"kind": "test:stump", "closed": {"audience": {"rule": "creator"}, "fields": []}}"#,
    )
    .unwrap();
    let (room, stump, apple, hider, seeker, hider_soul, seeker_soul) =
        (id(1), id(2), id(3), id(10), id(11), id(20), id(21));
    let mut w = w();
    let mut hub = Hub::new();
    hub.closed(&Closed::of(&[("test:stump".to_owned(), entry)]));
    let thing = |w: &mut W, n: Id, kind: &str| {
        w.entry(
            room,
            Change::Create {
                node: n,
                kind: Name::new(kind).unwrap(),
                pose: pose(room, 0),
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
        )
    };
    let e = vec![
        w.body(hider, room, 0),
        w.body(seeker, room, 500_000),
        thing(&mut w, stump, STUMP),
        thing(&mut w, apple, APPLE),
    ];
    let p = w.part(e);
    hub.tick(&p).unwrap();
    let sub = |hub: &mut Hub, body: Id, soul: Id| {
        hub.subscribe_as(
            Request {
                scopes: vec![Scope::Follow(body)],
                level: Level::Full,
                budget: 64_000,
            },
            BTreeSet::from([soul]),
        )
        .unwrap()
    };
    let (sa, sb) = (
        sub(&mut hub, hider, hider_soul),
        sub(&mut hub, seeker, seeker_soul),
    );
    let e = vec![w.walk(hider, room, 100_000), w.walk(seeker, room, 400_000)];
    let p = w.part(e);
    hub.tick(&p).unwrap();
    assert!(
        hub.interest(sb).unwrap().contains(&hider),
        "the seeker stands by the hider"
    );
    hub.drain(sa);
    hub.drain(sb);
    // The hide: the hider's entry moves the apple into the stump.
    let mut hide = w.entry(hider, Change::Remove { node: id(99) });
    hide.envelope.actor = Actor::Soul(hider_soul);
    hide.body = Body::Transfer(TransferRec::Leave {
        transfer: id(50),
        node: apple,
        lineage: IdScope([7; 16]),
        zone: room,
        pose: pose(stump, 0),
    });
    let p = w.part(vec![hide]);
    hub.tick(&p).unwrap();
    let entries = |hub: &mut Hub, s| {
        hub.drain(s)
            .into_iter()
            .filter(|o| o.kind == Kind::Entry)
            .count()
    };
    assert_eq!(entries(&mut hub, sa), 1, "the hider is sent its own entry");
    assert_eq!(entries(&mut hub, sb), 0, "the Soul standing by is not");
}

#[test]
/// #7375: the world's hand-off of a Soul's body into a closed thing's place (a Soul hiding inside it) is sent to that
/// body's own Soul, whose copy keeps its body, and never to a Soul standing by.
fn a_body_handed_into_a_closed_place_reaches_its_own_soul_alone() {
    use replica::effects::TransferRec;
    use replica::rules::json::parse;
    use worldd::closed::Closed;
    const PLACE: &str =
        "test:box@1220ee1ad75a34f067112ef6d2a095fe5bd3e121a75611a1a95ba85198efcb131cb3";
    let entry =
        parse(r#"{"kind": "test:box", "closed": {"audience": {"rule": "creator"}, "fields": []}}"#)
            .unwrap();
    let (room, place, hider, seeker, hider_soul, seeker_soul) =
        (id(1), id(2), id(10), id(11), id(20), id(21));
    let mut w = w();
    let mut hub = Hub::new();
    hub.closed(&Closed::of(&[("test:box".to_owned(), entry)]));
    let own = |w: &mut W, link: Id, body: Id, soul: Id| {
        w.entry(
            body,
            Change::Link {
                link,
                ty: Name::new("souls:body-of").unwrap(),
                ends: [body, soul],
                owner: End::First,
                audience: Audience::Everyone,
            },
        )
    };
    let e = vec![
        w.body(hider, room, 0),
        w.body(seeker, room, 500_000),
        w.entry(
            room,
            Change::Create {
                node: place,
                kind: Name::new(PLACE).unwrap(),
                pose: pose(room, 0),
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
        ),
        own(&mut w, id(30), hider, hider_soul),
        own(&mut w, id(31), seeker, seeker_soul),
    ];
    hub.tick(&w.part(e)).unwrap();
    let sub = |hub: &mut Hub, body: Id, soul: Id| {
        hub.subscribe_as(
            Request {
                scopes: vec![Scope::Follow(body)],
                level: Level::Full,
                budget: 64_000,
            },
            BTreeSet::from([soul]),
        )
        .unwrap()
    };
    let (sa, sb) = (
        sub(&mut hub, hider, hider_soul),
        sub(&mut hub, seeker, seeker_soul),
    );
    let e = vec![w.walk(hider, room, 100_000), w.walk(seeker, room, 400_000)];
    hub.tick(&w.part(e)).unwrap();
    assert!(
        hub.interest(sb).unwrap().contains(&hider),
        "the seeker stands by the hider"
    );
    hub.drain(sa);
    hub.drain(sb);
    // The world's entry: the hider's body handed into the place's slot.
    let mut hide = w.entry(hider, Change::Remove { node: id(99) });
    hide.body = Body::Transfer(TransferRec::Leave {
        transfer: id(50),
        node: hider,
        lineage: IdScope([7; 16]),
        zone: room,
        pose: seated(place, 2),
    });
    hub.tick(&w.part(vec![hide])).unwrap();
    let entries = |hub: &mut Hub, s| {
        hub.drain(s)
            .into_iter()
            .filter(|o| o.kind == Kind::Entry)
            .count()
    };
    assert_eq!(entries(&mut hub, sa), 1, "the hider's own Soul is sent it");
    assert_eq!(entries(&mut hub, sb), 0, "the Soul standing by is not");
}

#[test]
/// #7471: what a hidden body holds is kept to the same readers as the body. A Soul holding a cup is handed into a
/// closed place: an entry that touches the cup reaches its actor (a third Soul, beside it) and the hidden body's own
/// Soul, never a Soul standing by. Once the body comes out, the cup with it, such an entry reaches everyone near again.
fn a_thing_a_hidden_body_holds_is_kept_to_the_bodys_readers() {
    use replica::effects::TransferRec;
    use replica::rules::json::parse;
    use worldd::closed::Closed;
    const PLACE: &str =
        "test:box@1220ee1ad75a34f067112ef6d2a095fe5bd3e121a75611a1a95ba85198efcb131cb3";
    const CUP: &str =
        "test:cup@1220ee1ad75a34f067112ef6d2a095fe5bd3e121a75611a1a95ba85198efcb131cb4";
    let entry =
        parse(r#"{"kind": "test:box", "closed": {"audience": {"rule": "creator"}, "fields": []}}"#)
            .unwrap();
    let (room, place, cup, hider, seeker, toucher, hider_soul, seeker_soul, toucher_soul) = (
        id(1),
        id(2),
        id(3),
        id(10),
        id(11),
        id(12),
        id(20),
        id(21),
        id(22),
    );
    let mut w = w();
    let mut hub = Hub::new();
    hub.closed(&Closed::of(&[("test:box".to_owned(), entry)]));
    let own = |w: &mut W, link: Id, body: Id, soul: Id| {
        w.entry(
            body,
            Change::Link {
                link,
                ty: Name::new("souls:body-of").unwrap(),
                ends: [body, soul],
                owner: End::First,
                audience: Audience::Everyone,
            },
        )
    };
    let e = vec![
        w.body(hider, room, 0),
        w.body(seeker, room, 500_000),
        w.body(toucher, room, 250_000),
        w.entry(
            room,
            Change::Create {
                node: place,
                kind: Name::new(PLACE).unwrap(),
                pose: pose(room, 0),
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
        ),
        // the cup in the hider's hand: the body's child
        w.entry(
            hider,
            Change::Create {
                node: cup,
                kind: Name::new(CUP).unwrap(),
                pose: pose(hider, 0),
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
        ),
        own(&mut w, id(30), hider, hider_soul),
        own(&mut w, id(31), seeker, seeker_soul),
        own(&mut w, id(32), toucher, toucher_soul),
    ];
    hub.tick(&w.part(e)).unwrap();
    let sub = |hub: &mut Hub, body: Id, soul: Id| {
        hub.subscribe_as(
            Request {
                scopes: vec![Scope::Follow(body)],
                level: Level::Full,
                budget: 64_000,
            },
            BTreeSet::from([soul]),
        )
        .unwrap()
    };
    let (sa, sb, sc) = (
        sub(&mut hub, hider, hider_soul),
        sub(&mut hub, seeker, seeker_soul),
        sub(&mut hub, toucher, toucher_soul),
    );
    let e = vec![w.walk(hider, room, 100_000), w.walk(seeker, room, 400_000)];
    hub.tick(&w.part(e)).unwrap();
    let entries = |hub: &mut Hub, s| {
        hub.drain(s)
            .into_iter()
            .filter(|o| o.kind == Kind::Entry)
            .count()
    };
    // A third Soul's entry that touches its own body and the cup (it tags the cup it reaches).
    let about_cup = |w: &mut W, hub: &mut Hub| {
        let set = |node: Id, field: u64| ChangeRec {
            change: Change::Set {
                node,
                field,
                to: Value::Uint(1),
                by: None,
            },
            rest: Rest::new(),
        };
        let mut e = w.entry(toucher, Change::Remove { node: id(99) });
        e.envelope.actor = Actor::Soul(toucher_soul);
        e.body = Body::Changes(vec![set(toucher, 41), set(cup, 40)]);
        hub.tick(&w.part(vec![e])).unwrap();
    };
    let drain = |hub: &mut Hub| {
        for s in [sa, sb, sc] {
            hub.drain(s);
        }
    };
    drain(&mut hub);
    about_cup(&mut w, &mut hub);
    assert_eq!(
        entries(&mut hub, sa),
        1,
        "in the open, the hider hears of its cup"
    );
    assert_eq!(entries(&mut hub, sb), 1, "and so does the Soul standing by");
    assert_eq!(entries(&mut hub, sc), 1, "and its actor");
    // The world hands the hider's body, cup in hand, into the place's slot.
    let mut hide = w.entry(hider, Change::Remove { node: id(99) });
    hide.body = Body::Transfer(TransferRec::Leave {
        transfer: id(50),
        node: hider,
        lineage: IdScope([7; 16]),
        zone: room,
        pose: seated(place, 2),
    });
    hub.tick(&w.part(vec![hide])).unwrap();
    drain(&mut hub);
    about_cup(&mut w, &mut hub);
    assert_eq!(entries(&mut hub, sc), 1, "hidden, its actor is sent it");
    assert_eq!(entries(&mut hub, sa), 1, "and the hidden body's own Soul");
    assert_eq!(entries(&mut hub, sb), 0, "the Soul standing by is not");
    // The world's entry about the hidden body and its cup goes to the body's own Soul, and to no one else.
    let set = |node: Id, field: u64| ChangeRec {
        change: Change::Set {
            node,
            field,
            to: Value::Uint(2),
            by: None,
        },
        rest: Rest::new(),
    };
    let mut held = w.entry(hider, Change::Remove { node: id(99) });
    held.body = Body::Changes(vec![set(hider, 41), set(cup, 40)]);
    hub.tick(&w.part(vec![held])).unwrap();
    assert_eq!(
        entries(&mut hub, sa),
        1,
        "the hidden body's own Soul hears of it"
    );
    assert_eq!(entries(&mut hub, sb), 0, "the Soul standing by does not");
    assert_eq!(entries(&mut hub, sc), 0, "nor the Soul beside it");
    // Out again, the cup with it: seen as usual.
    let mut out = w.entry(hider, Change::Remove { node: id(99) });
    out.body = Body::Transfer(TransferRec::Leave {
        transfer: id(51),
        node: hider,
        lineage: IdScope([7; 16]),
        zone: room,
        pose: pose(room, 100_000),
    });
    hub.tick(&w.part(vec![out])).unwrap();
    drain(&mut hub);
    about_cup(&mut w, &mut hub);
    assert_eq!(
        entries(&mut hub, sa),
        1,
        "out again, the hider hears of its cup"
    );
    assert_eq!(entries(&mut hub, sb), 1, "and so does the Soul standing by");
}

/// 0.134 I3: a move's end, as the world writes it (on the zone, no changes, its event's field 1 the body that moved), is
/// that body's entry: a Soul following its own body near it is sent it at `sampled`, so it hears another Soul arrive.
#[test]
fn i3_another_bodys_move_end_reaches_a_soul_near_it() {
    let (hall, zone, me, other) = (id(1), id(2), id(10), id(11));
    let mut w = w();
    let mut hub = Hub::new();
    let e = vec![w.body(me, hall, 0), w.body(other, hall, 2_000_000)];
    hub.tick(&w.part(e)).expect("a tick");
    let s = hub
        .subscribe(Request {
            scopes: vec![Scope::Follow(me)],
            level: Level::Sampled,
            budget: 8_000,
        })
        .expect("subscribed");
    let e = vec![w.walk(other, hall, 1_000_000)];
    hub.tick(&w.part(e)).expect("a tick");
    hub.drain(s);
    assert!(
        hub.interest(s).expect("a set").contains(&other),
        "the other body is near"
    );
    // The clock moves by entries: a still body's sample each tick (a part with none is no tick to the hub).
    for _ in 0..25 {
        let e = vec![w.walk(me, hall, 0)];
        hub.tick(&w.part(e)).expect("a tick");
    }
    let mut ended = w.entry(zone, Change::Unlink { link: id(999) });
    ended.body = Body::Changes(Vec::new());
    ended.events = Some(vec![replica::effects::Event {
        name: Name::new("souls:move-ended").expect("a name"),
        fields: BTreeMap::from([(1, other.to_value()), (2, Value::Bytes(b"done".to_vec()))]),
        changes: Vec::new(),
        rest: Rest::new(),
    }]);
    let mut got = Vec::new();
    hub.tick(&w.part(vec![ended])).expect("a tick");
    for _ in 0..25 {
        let e = vec![w.walk(me, hall, 0)];
        hub.tick(&w.part(e)).expect("a tick");
        got.extend(hub.drain(s));
    }
    let named = b"souls:move-ended";
    let sent = got
        .iter()
        .any(|o| o.kind == Kind::Entry && o.bytes.windows(named.len()).any(|x| x == named));
    println!("I3: another body's move end sent to the Soul near it: {sent}");
    assert!(
        sent,
        "the move's end reaches the Soul following its own body near it"
    );
}

/// A pose standing on `room` at (x, z), µm, turned `yaw_mdeg`.
fn stand(room: Id, x: i64, z: i64, yaw_mdeg: i64) -> Pose {
    Pose {
        position: Vec3::new(x, 0, z),
        orientation: Quat::from_yaw_mdeg(yaw_mdeg).expect("a turn"),
        ..pose(room, 0)
    }
}

/// A pose resting in slot `slot` of thing `on`, at its point.
fn seated(on: Id, slot: u64) -> Pose {
    Pose {
        frame: Frame {
            node: on,
            slot: Some(slot),
        },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: Support::Slot,
    }
}

impl W {
    fn create(&mut self, node: Id, kind: &str, pose: Pose) -> Effect {
        let c = Change::Create {
            node,
            // A thing's kind pinned as a log names it; the body's hash serves, the tier reads only the name.
            kind: Name::new(&if kind.contains('@') {
                kind.to_string()
            } else {
                format!("{kind}@{}", &BODY[BODY.find('@').expect("pinned") + 1..])
            })
            .expect("a name"),
            pose,
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        self.entry(node, c)
    }

    /// Body `speaker` says `words` with a say's reach, hearers left to the hub (as `worldd::words` writes it).
    fn say(&mut self, speaker: Id, words: Id) -> Effect {
        let said = Said {
            words,
            reach_mm: worldd::words::SAY_REACH_MM,
            audience: Audience::Everyone,
            hearers: BTreeSet::new(),
            length: 1_000_000,
        };
        let mut e = self.entry(speaker, Change::Unlink { link: id(999) });
        e.body = Body::Changes(Vec::new());
        e.events = Some(vec![said.event()]);
        e
    }
}

/// What each of `subs` is sent as heard, words in order.
fn heard_by(hub: &mut Hub, subs: &[(Id, usize)]) -> BTreeMap<Id, Vec<String>> {
    subs.iter()
        .map(|&(b, s)| {
            let lines: Vec<String> = hub
                .drain(s)
                .iter()
                .filter_map(|o| heard(&o.bytes).expect("an item"))
                .map(|h| String::from_utf8(h.words.expect("words")).expect("utf-8"))
                .collect();
            println!("#5788: {} heard {lines:?}", show(b));
            (b, lines)
        })
        .collect()
}

fn follow_all(hub: &mut Hub, bodies: &[Id]) -> Vec<(Id, usize)> {
    bodies
        .iter()
        .map(|&b| {
            let r = Request {
                scopes: vec![Scope::Follow(b)],
                level: Level::Full,
                budget: 64_000,
            };
            (b, hub.subscribe(r).expect("subscribed"))
        })
        .collect()
}

/// #5788: the stage 3 hall. The speaker rests in the lectern's slot and four listeners in the benches' slots, each on
/// its own thing's node, none on the hall's; a passer-by stands on the hall floor, and a thing stands on the lectern.
/// The speaker says two lines: each listener, 4.18 m away over the floor, is sent both in order; the passer-by 6 m
/// away neither.
#[test]
fn h3_seated_listeners_hear_both_lines_from_the_lectern() {
    let (hall, lectern, left, right) = (id(1), id(2), id(3), id(4));
    let (speaker, passer) = (id(10), id(19));
    let listeners = [id(11), id(12), id(13), id(14)];
    let store = Arc::new(worldd::words::in_memory(IdScope([9; 16])).expect("a store"));
    let line = |w: &str| {
        store
            .write(w.as_bytes(), Audience::Everyone, speaker)
            .expect("kept")
    };
    let (one, two) = (line("welcome to the hall"), line("today: racks"));
    let mut w = w();
    let mut built = vec![
        w.create(lectern, "hall:lectern", stand(hall, 0, 4_000_000, 180_000)),
        w.create(left, "hall:bench", stand(hall, -1_400_000, 60_000, 0)),
        w.create(right, "hall:bench", stand(hall, 1_400_000, 60_000, 0)),
        // Something stands on the lectern, as in the real hall: the lectern is a surface too, never the floor.
        w.create(id(5), "hall:notes", stand(lectern, 0, 300_000, 0)),
        w.create(speaker, BODY, seated(lectern, 0)),
        w.create(passer, BODY, stand(hall, 6_000_000, 4_000_000, 0)),
    ];
    for (i, &b) in listeners.iter().enumerate() {
        let bench = if i < 2 { left } else { right };
        built.push(w.create(b, BODY, seated(bench, i as u64 % 2)));
    }
    let first = w.part(built);
    let (a, b) = (w.say(speaker, one), w.say(speaker, two));
    let spoken = w.part(vec![a, b]);
    let mut hub = Hub::with_words(store.clone());
    hub.tick(&first).expect("a tick");
    let mut who = listeners.to_vec();
    who.push(passer);
    let subs = follow_all(&mut hub, &who);
    hub.tick(&spoken).expect("a tick");
    let got = heard_by(&mut hub, &subs);
    for b in listeners {
        assert_eq!(
            got[&b],
            vec!["welcome to the hall", "today: racks"],
            "{} on a bench 4.18 m away hears both lines in order",
            show(b)
        );
    }
    assert!(
        got[&passer].is_empty(),
        "a passer-by 6 m away hears nothing"
    );
}

/// A node placed in `frame` at (x, y, z) µm with no support of its own: a floor in its building, a room in its floor (as
/// Eden's import builds a hall: `placed.rs` `spot`), a ride's deck on its ride.
fn inside(frame: Id, x: i64, y: i64, z: i64) -> Pose {
    Pose {
        frame: Frame {
            node: frame,
            slot: None,
        },
        position: Vec3::new(x, y, z),
        orientation: Quat::IDENTITY,
        support: Support::None,
    }
}

/// The world's surface kinds, as a log names them: the open ground and a floor (`sim::ground::scene`).
const GROUND: &str = "eden:ground";
const FLOOR: &str = "eden:floor";

/// Words kept in `store` as said by `by`.
fn kept(store: &sim::text::Store, words: &str, by: Id) -> Id {
    store
        .write(words.as_bytes(), Audience::Everyone, by)
        .expect("kept")
}

/// #6851: a building on the open ground holds a floor, the floor a room, a frame with no support of its own, offset in
/// the floor; a bench stands on the room, and a body rests in its slot. A body standing on the floor 1 m from it,
/// holding a thing in its hand, and the seated body hear each other: the seated one is carried up through its bench
/// and the room to the floor, the first of the world's surface nodes above it, not left on the room's node, where no
/// standing body is. A body on the open ground at the same point, outside the walls, hears neither.
#[test]
fn a_standing_holder_and_a_body_seated_in_a_room_hear_each_other() {
    let (ground, house, floor, room, bench, held) = (id(1), id(5), id(6), id(2), id(3), id(4));
    let (seated_body, holder, outside) = (id(10), id(11), id(12));
    let store = Arc::new(worldd::words::in_memory(IdScope([9; 16])).expect("a store"));
    let (from_holder, from_seat) = (
        kept(&store, "two bars, then the chorus", holder),
        kept(&store, "ready", seated_body),
    );
    let mut w = w();
    let built = vec![
        w.create(ground, GROUND, inside(id(99), 0, 0, 0)),
        w.create(house, "town:house", stand(ground, 0, 0, 0)),
        w.create(floor, FLOOR, inside(house, 0, 0, 0)),
        w.create(room, "hall:room", inside(floor, 3_000_000, 0, 900_000)),
        w.create(bench, "hall:bench", stand(room, 0, 0, 0)),
        w.create(seated_body, BODY, seated(bench, 0)),
        // 1 m from the bench over the floor: the room's offset plus the bench's place, and a step.
        w.create(holder, BODY, stand(floor, 4_000_000, 900_000, 0)),
        w.create(held, "hall:guitar", seated(holder, 1)),
        w.create(outside, BODY, stand(ground, 4_000_000, 900_000, 0)),
    ];
    let first = w.part(built);
    let (a, b) = (w.say(holder, from_holder), w.say(seated_body, from_seat));
    let spoken = w.part(vec![a, b]);
    let mut hub = Hub::with_words(store.clone());
    hub.tick(&first).expect("a tick");
    let subs = follow_all(&mut hub, &[seated_body, holder, outside]);
    hub.tick(&spoken).expect("a tick");
    let got = heard_by(&mut hub, &subs);
    assert!(
        got[&seated_body]
            .iter()
            .any(|l| l == "two bars, then the chorus"),
        "the seated body hears the standing holder 1 m away: {got:?}"
    );
    assert!(
        got[&holder].iter().any(|l| l == "ready"),
        "the standing holder hears the seated body 1 m away: {got:?}"
    );
    assert!(
        got[&outside].is_empty(),
        "a body outside the walls hears neither: {got:?}"
    );
}

/// #6851: a body standing on the open ground speaks, and nobody stands on any floor. Within a say's reach of it, over
/// the ground's coordinates: a body seated in a room on the upper floor of the building beside it, one seated in a
/// room of the next building, and one seated on a ride's enclosed deck. Each is measured on its own floor, the first
/// surface node above its seat, never carried on up to the ground its building or ride stands on: none hears. A body
/// on a bench that stands on the ground itself, as near, hears.
#[test]
fn bodies_seated_behind_walls_and_floors_do_not_hear_the_ground() {
    let ground = id(1);
    let (house, lower, upper, upstairs, seat_up) = (id(2), id(3), id(4), id(5), id(6));
    let (next, next_floor, next_room, seat_next) = (id(7), id(8), id(9), id(20));
    let (ride, deck, seat_ride, park_bench) = (id(21), id(22), id(23), id(24));
    let (speaker, up, beside, rider, in_park) = (id(10), id(11), id(12), id(13), id(14));
    let store = Arc::new(worldd::words::in_memory(IdScope([9; 16])).expect("a store"));
    let words = kept(&store, "anyone in there?", speaker);
    let mut w = w();
    let built = vec![
        w.create(ground, GROUND, inside(id(99), 0, 0, 0)),
        // The building beside the speaker: a lower and an upper floor, a room upstairs, a bench in it.
        w.create(house, "town:house", stand(ground, 0, 0, 0)),
        w.create(lower, FLOOR, inside(house, 0, 0, 0)),
        w.create(upper, FLOOR, inside(house, 0, 3_000_000, 0)),
        w.create(upstairs, "hall:room", inside(upper, 1_000_000, 0, 0)),
        w.create(seat_up, "hall:bench", stand(upstairs, 0, 0, 0)),
        w.create(up, BODY, seated(seat_up, 0)),
        // The next building: one floor, a room, a bench in it.
        w.create(next, "town:house", stand(ground, -3_000_000, 0, 0)),
        w.create(next_floor, FLOOR, inside(next, 0, 0, 0)),
        w.create(next_room, "hall:room", inside(next_floor, 0, 0, 0)),
        w.create(seat_next, "hall:bench", stand(next_room, 0, 0, 0)),
        w.create(beside, BODY, seated(seat_next, 0)),
        // A ride on the ground with an enclosed deck, a seat on the deck.
        w.create(ride, "fair:ride", stand(ground, -1_000_000, 0, 3_000_000)),
        w.create(deck, FLOOR, inside(ride, 0, 0, 0)),
        w.create(seat_ride, "fair:seat", stand(deck, 0, 0, 0)),
        w.create(rider, BODY, seated(seat_ride, 0)),
        // A bench on the open ground, 2 m away.
        w.create(
            park_bench,
            "hall:bench",
            stand(ground, -1_000_000, 0, -2_000_000),
        ),
        w.create(in_park, BODY, seated(park_bench, 0)),
        // The speaker on the ground outside the walls, within a say's reach of every seat above.
        w.create(speaker, BODY, stand(ground, -1_000_000, 0, 0)),
    ];
    let first = w.part(built);
    let said = w.say(speaker, words);
    let spoken = w.part(vec![said]);
    let mut hub = Hub::with_words(store.clone());
    hub.tick(&first).expect("a tick");
    let subs = follow_all(&mut hub, &[up, beside, rider, in_park]);
    hub.tick(&spoken).expect("a tick");
    let got = heard_by(&mut hub, &subs);
    for (b, what) in [
        (up, "seated on the upper floor"),
        (beside, "seated in the next building's room"),
        (rider, "seated on the ride's enclosed deck"),
    ] {
        assert!(got[&b].is_empty(), "a body {what} hears nothing: {got:?}");
    }
    assert_eq!(
        got[&in_park],
        vec!["anyone in there?"],
        "a body on a bench on the ground 2 m away hears"
    );
}

/// #6851: a tier started after the Souls sat down reads the world's floors from the tree it is seeded with, not from
/// what it has seen. Two bodies sit in a room upstairs and nobody stands on that floor; a body speaks on the ground
/// outside. The seated two hear each other and not the ground; a body that then comes up and stands beside them is
/// heard.
#[test]
fn a_tier_started_after_the_souls_sat_down_hears_by_the_worlds_floors() {
    let (ground, house, upper, room, bench) = (id(1), id(2), id(3), id(4), id(5));
    let (one, two, outside, comer) = (id(10), id(11), id(12), id(13));
    let store = Arc::new(worldd::words::in_memory(IdScope([9; 16])).expect("a store"));
    let mut w = w();
    let built = vec![
        w.create(house, "town:house", stand(ground, 0, 0, 0)),
        w.create(upper, FLOOR, inside(house, 0, 3_000_000, 0)),
        w.create(room, "hall:room", inside(upper, 1_000_000, 0, 0)),
        w.create(bench, "hall:bench", stand(room, 0, 0, 0)),
        w.create(one, BODY, seated(bench, 0)),
        w.create(two, BODY, seated(bench, 1)),
        w.create(outside, BODY, stand(ground, -1_000_000, 0, 0)),
    ];
    let tree = tree_of(ground, &built);
    let mut hub = Hub::with_words(store.clone());
    hub.seed(&tree);
    let subs = follow_all(&mut hub, &[one, two, outside]);
    let (a, b) = (
        w.say(outside, kept(&store, "hello up there", outside)),
        w.say(two, kept(&store, "budge up", two)),
    );
    hub.tick(&w.part(vec![a, b])).expect("a tick");
    let got = heard_by(&mut hub, &subs);
    assert_eq!(
        got[&one],
        vec!["budge up"],
        "the seated two hear each other, not the ground: {got:?}"
    );
    assert_eq!(
        got[&outside],
        vec!["hello up there"],
        "the ground hears only itself: {got:?}"
    );
    let came = w.create(comer, BODY, stand(upper, 2_000_000, 0, 0));
    let c = w.say(comer, kept(&store, "room for one more?", comer));
    hub.tick(&w.part(vec![came, c])).expect("a tick");
    let got = heard_by(&mut hub, &subs);
    assert_eq!(
        got[&one],
        vec!["room for one more?"],
        "a body standing beside them is heard: {got:?}"
    );
    assert!(got[&outside].is_empty(), "and not outside: {got:?}");
}

/// The world as a tier finds it when it starts: `effects` applied to a tree rooted at the open ground `ground`.
fn tree_of(ground: Id, effects: &[Effect]) -> replica::tree::Tree {
    let full = |k: &str| {
        Name::new(&format!(
            "{k}@{}",
            &BODY[BODY.find('@').expect("pinned") + 1..]
        ))
        .expect("a name")
    };
    let mut kinds: Vec<String> = effects
        .iter()
        .flat_map(|e| match &e.body {
            Body::Changes(cs) => cs
                .iter()
                .filter_map(|c| match &c.change {
                    Change::Create { kind, .. } => Some(kind.as_str().to_string()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        })
        .collect();
    kinds.push(full(GROUND).as_str().to_string());
    kinds.sort();
    kinds.dedup();
    let header = replica::effects::Header::read(
        &encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"6851").to_bytes()),
            ),
            (2, Value::Bytes(replica::effects::schema_hash().to_bytes())),
            (3, Value::Bytes(ground.scope().0.to_vec())),
            (4, ground.to_value()),
            (5, Value::Uint(0)),
            (
                6,
                Value::Array(
                    kinds
                        .iter()
                        .map(|k| Value::Text(Name::new(k).expect("a name")))
                        .collect(),
                ),
            ),
            (7, Value::Array(vec![])),
        ])))
        .expect("bytes"),
    )
    .expect("a header");
    let mut tree = replica::tree::Tree::start(ground, full(GROUND));
    let renumbered: Vec<Value> = effects
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mut e = e.clone();
            e.envelope.sequence = i as u64;
            // A creation is written at the node it is made in.
            if let Body::Changes(cs) = &e.body
                && let Some(Change::Create { pose, .. }) = cs.first().map(|c| &c.change)
            {
                e.envelope.node = pose.frame.node;
            }
            e.to_value()
        })
        .collect();
    let part = Part::read(
        &encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(renumbered)),
        ])))
        .expect("bytes"),
    )
    .expect("a part");
    tree.apply(&header, &part).expect("applied");
    tree
}

/// #5788: a body seated on a ride that moves hears by where the ride is now: 10 m away it hears nothing, once the ride
/// has come to 3 m it hears, and once it has gone to 7 m it hears nothing again.
#[test]
fn a_rider_hears_by_where_the_ride_is_now() {
    let (hall, ride, speaker, rider) = (id(1), id(2), id(10), id(11));
    let store = Arc::new(worldd::words::in_memory(IdScope([9; 16])).expect("a store"));
    let line = |w: &str| {
        store
            .write(w.as_bytes(), Audience::Everyone, speaker)
            .expect("kept")
    };
    let mut w = w();
    let built = vec![
        w.create(ride, "fair:ride", stand(hall, 10_000_000, 0, 90_000)),
        w.body(speaker, hall, 0),
        w.create(rider, BODY, seated(ride, 0)),
    ];
    let first = w.part(built);
    let mut hub = Hub::with_words(store.clone());
    hub.tick(&first).expect("a tick");
    let subs = follow_all(&mut hub, &[rider]);
    let heard_at = |hub: &mut Hub, w: &mut W, x: i64, words: &str| {
        let moved = w.walk(ride, hall, x);
        let said = w.say(speaker, line(words));
        hub.tick(&w.part(vec![moved, said])).expect("a tick");
        heard_by(hub, &subs).remove(&rider).expect("the rider")
    };
    assert!(heard_at(&mut hub, &mut w, 10_000_000, "far").is_empty());
    assert_eq!(heard_at(&mut hub, &mut w, 3_000_000, "near"), vec!["near"]);
    assert!(heard_at(&mut hub, &mut w, 7_000_000, "gone").is_empty());
}

// --- #5880: speech by activity, not distance ------------------------------------------------------------------

/// The speech worlds' closed container (#3915).
const BOX: &str = "test:box";

/// One step of a #5880 world: a body made on the hall floor (x in µm) or resting on a thing no one can see, a
/// membership made or let go, or a line said.
enum Step {
    Stand(Id, i64),
    Floorless(Id),
    Join(Id, Id, Id),
    Leave(Id, Id),
    /// link, body, thing, role: a role link of an activity kind on its thing, as a lecture's forms write it (B10).
    Role(Id, Id, Id, &'static str),
    /// A thing of a kind made on the hall floor.
    Thing(Id, &'static str),
    /// A closed container ([`BOX`]) made on the hall floor (x in µm).
    Closed(Id, i64),
    /// A node of a kind made in a thing, a body among them (#8719).
    Inside(Id, &'static str, Id),
    /// speaker, words, reach in mm, the activity it is said into (recorded hearers) or none for the public.
    Say(Id, &'static str, u64, Option<(Id, Vec<Id>)>),
    /// A public say at the say's reach whose hearers the world recorded near it at write (the sim's `said_by`).
    SayNear(Id, &'static str, Vec<Id>),
    /// #8719: speaker, words, the body it is said to: a public say at the say's reach naming its addressee, as the
    /// world writes `say --to` (no hearers recorded).
    SayTo(Id, &'static str, Id),
}

/// What each body's subscriber heard, in order: the words and, on the speaker's own copy, how many others heard it.
type HeardLines = BTreeMap<Id, Vec<(String, Option<u64>)>>;

/// Runs `steps` one tick each on a hall, subscribers following every body made, read live (subscribed once the first
/// tick is in) and again by a new hub from the first part (a replay); both must hear the same (#5880 A8).
fn speech(steps: Vec<Step>) -> HeardLines {
    speech_with(steps, None, usize::MAX).0
}

/// What each body's subscriber heard, as [`HeardLines`], and on the speaker's own copy whether the Soul its line was
/// said to heard it (#8719).
type HeardTo = BTreeMap<Id, Vec<(String, Option<u64>, Option<bool>)>>;

/// [`speech`], each line with whether its addressee heard it.
fn speech_to(steps: Vec<Step>) -> HeardTo {
    speech_full(steps, None, usize::MAX).0
}

/// [`speech`], with subscribers for `listen` alone when given, and the time the live hub spent ticking the parts
/// from step `timed_from` on (#5880 cost).
fn speech_with(
    steps: Vec<Step>,
    listen: Option<&[Id]>,
    timed_from: usize,
) -> (HeardLines, std::time::Duration) {
    let (full, spent) = speech_full(steps, listen, timed_from);
    let lines = full
        .into_iter()
        .map(|(b, l)| (b, l.into_iter().map(|(w, n, _)| (w, n)).collect()))
        .collect();
    (lines, spent)
}

/// [`speech_with`], each line with whether its addressee heard it.
// The test's own stopwatch, to state the measured cost; the hub never reads it.
#[allow(clippy::disallowed_methods)]
fn speech_full(
    steps: Vec<Step>,
    listen: Option<&[Id]>,
    timed_from: usize,
) -> (HeardTo, std::time::Duration) {
    let hall = id(1);
    let store = Arc::new(worldd::words::in_memory(IdScope([9; 16])).expect("a store"));
    let mut w = w();
    let mut bodies = Vec::new();
    let mut parts = Vec::new();
    for s in steps {
        let e = match s {
            Step::Stand(b, x) => {
                bodies.push(b);
                w.body(b, hall, x)
            }
            Step::Floorless(b) => {
                bodies.push(b);
                w.create(b, "souls:body", seated(id(777), 1))
            }
            Step::Join(link, body, act) => w.entry(
                act,
                Change::Link {
                    link,
                    ty: Name::new("souls:member").expect("a name"),
                    ends: [body, act],
                    owner: End::Second,
                    audience: Audience::Everyone,
                },
            ),
            Step::Leave(link, act) => w.entry(act, Change::Unlink { link }),
            Step::Thing(t, kind) => w.create(t, kind, pose(hall, 0)),
            Step::Closed(t, x) => w.create(t, BOX, pose(hall, x)),
            Step::Inside(n, kind, on) => {
                if kind == "souls:body" {
                    bodies.push(n);
                }
                w.create(n, kind, seated(on, 1))
            }
            Step::Role(link, body, thing, role) => w.entry(
                thing,
                Change::Link {
                    link,
                    ty: Name::new(role).expect("a name"),
                    ends: [body, thing],
                    owner: End::Second,
                    audience: Audience::Everyone,
                },
            ),
            Step::Say(..) | Step::SayNear(..) | Step::SayTo(..) => {
                let to = match s {
                    Step::SayTo(_, _, to) => Some(to),
                    _ => None,
                };
                let (by, words, reach_mm, audience, hearers) = match s {
                    Step::Say(by, words, reach_mm, Some((a, h))) => {
                        (by, words, reach_mm, Audience::Of(a), h)
                    }
                    Step::Say(by, words, reach_mm, None) => {
                        (by, words, reach_mm, Audience::Everyone, Vec::new())
                    }
                    Step::SayNear(by, words, near) => (by, words, SAY, Audience::Everyone, near),
                    Step::SayTo(by, words, _) => (by, words, SAY, Audience::Everyone, Vec::new()),
                    _ => unreachable!("a say"),
                };
                let said = Said {
                    words: store.write(words.as_bytes(), audience, by).expect("kept"),
                    reach_mm,
                    audience,
                    hearers: hearers.into_iter().collect(),
                    length: 1_000_000,
                };
                let mut e = w.entry(by, Change::Unlink { link: id(999) });
                e.envelope.audience = audience;
                e.body = Body::Changes(Vec::new());
                let mut ev = said.event();
                if let Some(to) = to {
                    replica::speech::address(&mut ev, to);
                }
                e.events = Some(vec![ev]);
                e
            }
        };
        parts.push(w.part(vec![e]));
    }
    let mut runs = Vec::new();
    let mut spent = std::time::Duration::ZERO;
    let rule = r#"{"kind": "test:box", "closed": {"audience": {"rule": "creator"}, "fields": []}}"#;
    let rule = replica::rules::json::parse(rule).expect("a rule");
    let closed = worldd::closed::Closed::of(&[(BOX.to_owned(), rule)]);
    let roles: Vec<RoleLink> = [
        (LECTERN, "eden:hall_lecture"),
        (AUDIENCE, "eden:hall_lecture"),
        (LECTERN, "eden:screen_lecture"),
        (AUDIENCE, "eden:screen_lecture"),
        (HOST, "eden:party"),
        (GUEST, "eden:party"),
    ]
    .map(|(r, on)| RoleLink {
        ty: Name::new(r).expect("a name"),
        soul: false,
        on: on.into(),
        most: None,
    })
    .into();
    for replay in [false, true] {
        let mut hub = Hub::with_words(store.clone());
        hub.roles(&roles);
        hub.closed(&closed);
        if !replay {
            hub.tick(&parts[0]).expect("a tick");
        }
        let subs: Vec<(Id, usize)> = bodies
            .iter()
            .filter(|b| listen.is_none_or(|l| l.contains(b)))
            .map(|&b| {
                let r = Request {
                    scopes: vec![Scope::Follow(b)],
                    level: Level::Full,
                    budget: 64_000,
                };
                (
                    b,
                    hub.subscribe_as(r, BTreeSet::from([b]))
                        .expect("subscribed"),
                )
            })
            .collect();
        for (i, p) in parts.iter().enumerate().skip(usize::from(!replay)) {
            let t = (!replay && i >= timed_from).then(std::time::Instant::now);
            hub.tick(p).expect("a tick");
            if let Some(t) = t {
                spent += t.elapsed();
            }
        }
        let got: HeardTo = subs
            .iter()
            .map(|&(b, s)| {
                let lines = hub
                    .drain(s)
                    .iter()
                    .filter_map(|o| heard(&o.bytes).expect("an item"))
                    .map(|h| {
                        (
                            String::from_utf8(h.words.expect("words")).expect("utf-8"),
                            h.heard_by,
                            h.heard_to,
                        )
                    })
                    .collect();
                (b, lines)
            })
            .collect();
        runs.push(got);
    }
    for (b, lines) in runs[0].iter().take(12) {
        println!("#5880: {} heard {lines:?}", show(*b));
    }
    assert_eq!(runs[0], runs[1], "a replay hears the same (A8)");
    (runs.remove(0), spent)
}

const SAY: u64 = worldd::words::SAY_REACH_MM;
/// A lecture's role links on its thing (`content/kinds/hall/lecture.json`), as the world's activity kinds give them.
const LECTERN: &str = "eden:speaker";
const AUDIENCE: &str = "eden:listener";
/// A party's role links on its thing (`content/kinds/celebration/party.json`).
const HOST: &str = "eden:host";
const GUEST: &str = "eden:guest";
const M: i64 = 1_000_000;

fn words(lines: &[(String, Option<u64>)]) -> Vec<&str> {
    lines.iter().map(|(w, _)| w.as_str()).collect()
}

/// #5880 A1: in a lecture the back row at 11 m hears the speaker, and an outsider 2 m away does not. The speaker's own
/// copy counts the two who heard.
#[test]
fn i5880_a_lectures_back_row_hears_and_an_outsider_beside_it_does_not() {
    let (speaker, front, back, outsider, lecture) = (id(10), id(11), id(12), id(13), id(50));
    let got = speech(vec![
        Step::Stand(speaker, 0),
        Step::Stand(front, 3 * M),
        Step::Stand(back, 11 * M),
        Step::Stand(outsider, -2 * M),
        Step::Join(id(60), speaker, lecture),
        Step::Join(id(61), front, lecture),
        Step::Join(id(62), back, lecture),
        Step::Say(speaker, "the sun is their compass", SAY, None),
    ]);
    assert_eq!(words(&got[&front]), ["the sun is their compass"]);
    assert_eq!(
        words(&got[&back]),
        ["the sun is their compass"],
        "11 m away, a member"
    );
    assert!(
        got[&outsider].is_empty(),
        "2 m away, not a member: no overhearing"
    );
    assert_eq!(
        got[&speaker],
        vec![("the sun is their compass".to_string(), Some(2))],
        "its own copy counts its hearers"
    );
    assert_eq!(got[&front][0].1, None, "a hearer's copy carries no count");
}

/// #5880 A2: one in no activity hails: its say at 4 m reaches a member as before.
#[test]
fn i5880_a_non_members_hail_reaches_members_within_a_says_reach() {
    let (stranger, member, other, talk) = (id(10), id(11), id(12), id(50));
    let got = speech(vec![
        Step::Stand(stranger, 0),
        Step::Stand(member, 4 * M),
        Step::Stand(other, 20 * M),
        Step::Join(id(60), member, talk),
        Step::Join(id(61), other, talk),
        Step::Say(stranger, "excuse me", SAY, None),
    ]);
    assert_eq!(words(&got[&member]), ["excuse me"]);
    assert!(got[&other].is_empty(), "beyond a say's reach");
    assert_eq!(got[&stranger], vec![("excuse me".to_string(), Some(1))]);
}

/// #5880 A3: a member's shout reaches an outsider 10 m away; a member's whisper still reaches its listener alone.
#[test]
fn i5880_a_members_shout_and_whisper_keep_their_own_rules() {
    let (a, b, outsider, talk) = (id(10), id(11), id(12), id(50));
    let got = speech(vec![
        Step::Stand(a, 0),
        Step::Stand(b, 500_000),
        Step::Stand(outsider, 10 * M),
        Step::Join(id(60), a, talk),
        Step::Join(id(61), b, talk),
        Step::Say(a, "the bridge is out", worldd::words::SHOUT_REACH_MM, None),
        Step::Say(
            a,
            "just us",
            worldd::words::WHISPER_REACH_MM,
            Some((b, vec![b])),
        ),
    ]);
    assert_eq!(
        words(&got[&outsider]),
        ["the bridge is out"],
        "a shout carries by its reach"
    );
    assert_eq!(words(&got[&b]), ["the bridge is out", "just us"]);
}

/// #5880 A1 on the live path: the world records who was near at write (the sim's `said_by`, 5 m); a member's say is
/// still heard by its lecture's back row at 11 m and not by the outsider it recorded beside it, while a hail by one in
/// no activity reaches exactly those recorded.
#[test]
fn i5880_a_say_with_recorded_hearers_goes_by_the_circle() {
    let (speaker, back, outsider, stranger, lecture) = (id(10), id(12), id(13), id(14), id(50));
    let got = speech(vec![
        Step::Stand(speaker, 0),
        Step::Stand(back, 11 * M),
        Step::Stand(outsider, -2 * M),
        Step::Stand(stranger, -4 * M),
        Step::Join(id(60), speaker, lecture),
        Step::Join(id(62), back, lecture),
        Step::SayNear(
            speaker,
            "can the back row hear me",
            vec![speaker, outsider, stranger],
        ),
        Step::SayNear(stranger, "hello there", vec![stranger, outsider]),
    ]);
    assert_eq!(words(&got[&back]), ["can the back row hear me"]);
    assert_eq!(
        words(&got[&outsider]),
        ["hello there"],
        "a member's say passes it by"
    );
    assert_eq!(
        got[&speaker],
        [("can the back row hear me".to_string(), Some(1))]
    );
    assert_eq!(got[&stranger], [("hello there".to_string(), Some(1))]);
}

/// #5880 A1 as a hall lecture holds it: no member links, only its forms' role links on the lecture (B10). The back row
/// at 11 m hears the speaker, the outsider 2 m away does not, and a listener who leaves (its link let go) stops hearing.
#[test]
fn i5880_a_lectures_role_links_are_its_circle() {
    let (speaker, back, outsider, lecture) = (id(10), id(12), id(13), id(50));
    let got = speech(vec![
        Step::Thing(lecture, "eden:hall_lecture"),
        Step::Stand(speaker, 0),
        Step::Stand(back, 11 * M),
        Step::Stand(outsider, -2 * M),
        Step::Role(id(60), speaker, lecture, LECTERN),
        Step::Role(id(62), back, lecture, AUDIENCE),
        Step::SayNear(speaker, "can the back row hear me", vec![speaker, outsider]),
        Step::Leave(id(62), lecture),
        Step::Say(speaker, "and now", SAY, None),
    ]);
    assert_eq!(words(&got[&back]), ["can the back row hear me"]);
    assert_eq!(
        words(&got[&outsider]),
        ["and now"],
        "heard only once no circle holds the speaker"
    );
    assert_eq!(
        got[&speaker][0],
        ("can the back row hear me".to_string(), Some(1))
    );
}

/// #5880: a link of a role's type on a thing of a kind that does not declare that role is no role. Two bodies linked
/// `eden:listener` to a radio are in no circle: the say goes to those recorded near it, as a hail.
#[test]
fn i5880_a_same_named_link_on_another_kinds_thing_is_no_circle() {
    let (speaker, back, outsider, radio) = (id(10), id(12), id(13), id(51));
    let got = speech(vec![
        Step::Thing(radio, "eden:radio"),
        Step::Stand(speaker, 0),
        Step::Stand(back, 11 * M),
        Step::Stand(outsider, -2 * M),
        Step::Role(id(60), speaker, radio, AUDIENCE),
        Step::Role(id(62), back, radio, AUDIENCE),
        Step::SayNear(speaker, "is this on", vec![speaker, outsider]),
    ]);
    assert!(
        got[&back].is_empty(),
        "no circle: 11 m is out of a hail's reach"
    );
    assert_eq!(words(&got[&outsider]), ["is this on"]);
}

/// #5880 A4: an asker alone in its pending offer is in no circle with another member: its say at 3 m is heard.
#[test]
fn i5880_a_pending_askers_say_reaches_someone_near() {
    let (asker, near, offer) = (id(10), id(11), id(50));
    let got = speech(vec![
        Step::Stand(asker, 0),
        Step::Stand(near, 3 * M),
        Step::Join(id(60), asker, offer),
        Step::Say(asker, "shall we dance", SAY, None),
    ]);
    assert_eq!(words(&got[&near]), ["shall we dance"]);
}

/// #7992, as a screen lecture holds it: its listener seated 9 m from the lectern hears the speaker there (the circle,
/// #5880). Once the speaker steps down (its role link let go) it is in no circle, and its say is heard by distance
/// alone, the say's reach of 5 m: by a listener 4 m away and not by the one 9 m away. Before #7992 was read this
/// looked like a role cutting off hearing; it is #5880's rule.
#[test]
fn i7992_a_lecture_is_heard_from_its_lectern_and_by_distance_once_its_speaker_steps_down() {
    let (speaker, near, far, lecture) = (id(10), id(11), id(12), id(50));
    let got = speech(vec![
        Step::Thing(lecture, "eden:screen_lecture"),
        Step::Stand(speaker, 0),
        Step::Stand(near, 4 * M),
        Step::Stand(far, 9 * M),
        Step::Role(id(60), speaker, lecture, LECTERN),
        Step::Role(id(61), near, lecture, AUDIENCE),
        Step::Role(id(62), far, lecture, AUDIENCE),
        Step::SayNear(speaker, "welcome, everyone", vec![speaker, near]),
        Step::Leave(id(60), lecture),
        Step::SayNear(speaker, "thank you for coming", vec![speaker, near]),
    ]);
    assert_eq!(
        words(&got[&far]),
        ["welcome, everyone"],
        "9 m away: the lectern reaches it, the speaker beside it no longer does"
    );
    assert_eq!(
        words(&got[&near]),
        ["welcome, everyone", "thank you for coming"],
        "4 m away: heard at the lectern and by distance after"
    );
}

/// #7992 at a party table: a guest who leaves its role and stays 2 m from the host does not overhear the host's say to
/// the guest still at the table (no overhearing, #5880), and its own say is heard by distance: by the host 2 m away,
/// not by the guest 6 m away.
#[test]
fn i7992_one_who_leaves_its_role_does_not_overhear_and_is_heard_by_distance() {
    let (host, guest, left, party) = (id(10), id(11), id(12), id(50));
    let got = speech(vec![
        Step::Thing(party, "eden:party"),
        Step::Stand(host, 0),
        Step::Stand(guest, 4 * M),
        Step::Stand(left, -2 * M),
        Step::Role(id(60), host, party, HOST),
        Step::Role(id(61), guest, party, GUEST),
        Step::Role(id(62), left, party, GUEST),
        Step::Leave(id(62), party),
        Step::SayNear(host, "more cake", vec![host, guest, left]),
        Step::SayNear(left, "I'll be off", vec![left, host]),
    ]);
    assert_eq!(words(&got[&guest]), ["more cake"]);
    assert_eq!(
        words(&got[&left]),
        ["I'll be off"],
        "2 m away, no longer a member: no overhearing"
    );
    assert_eq!(
        words(&got[&host]),
        ["more cake", "I'll be off"],
        "its say is heard by distance"
    );
}

/// #5880 A5: a speaker in two activities is heard by the members of both, and by no one else.
#[test]
fn i5880_a_speaker_in_two_circles_is_heard_by_both() {
    let (s, p, q, outsider) = (id(10), id(11), id(12), id(13));
    let (one, two) = (id(50), id(51));
    let got = speech(vec![
        Step::Stand(s, 0),
        Step::Stand(p, 20 * M),
        Step::Stand(q, -25 * M),
        Step::Stand(outsider, M),
        Step::Join(id(60), s, one),
        Step::Join(id(61), p, one),
        Step::Join(id(62), s, two),
        Step::Join(id(63), q, two),
        Step::Say(s, "both of you", SAY, None),
    ]);
    assert_eq!(words(&got[&p]), ["both of you"]);
    assert_eq!(words(&got[&q]), ["both of you"]);
    assert!(got[&outsider].is_empty());
}

/// #5880 A6: a turn into an activity (its hearers recorded at write) is heard by a member at 30 m and not by one at
/// 30.001 m: the circle's reach, inclusive.
#[test]
fn i5880_a_turn_into_an_activity_is_heard_at_30_m_and_not_beyond() {
    let (s, at, past, act) = (id(10), id(11), id(12), id(50));
    let got = speech(vec![
        Step::Stand(s, 0),
        Step::Stand(at, 30 * M),
        Step::Stand(past, 30 * M + 1_000),
        Step::Join(id(60), s, act),
        Step::Join(id(61), at, act),
        Step::Join(id(62), past, act),
        Step::Say(s, "after the rain", SAY, Some((act, vec![s, at, past]))),
    ]);
    assert_eq!(words(&got[&at]), ["after the rain"]);
    assert!(got[&past].is_empty(), "1 mm past the circle's reach");
    assert_eq!(got[&s][0].1, Some(1));
}

/// #5880 A7: a member who leaves between two lines hears the first and not the second (it is then in no circle with
/// the speaker, and 8 m is beyond a say's reach).
#[test]
fn i5880_a_member_who_leaves_stops_hearing() {
    let (s, m, other, act) = (id(10), id(11), id(12), id(50));
    let got = speech(vec![
        Step::Stand(s, 0),
        Step::Stand(m, 8 * M),
        Step::Stand(other, 2 * M),
        Step::Join(id(60), s, act),
        Step::Join(id(61), m, act),
        Step::Join(id(62), other, act),
        Step::Say(s, "first", SAY, None),
        Step::Leave(id(61), act),
        Step::Say(s, "second", SAY, None),
    ]);
    assert_eq!(words(&got[&m]), ["first"]);
    assert_eq!(words(&got[&other]), ["first", "second"]);
}

/// #5880: a turn into an activity reaches those it recorded who are still members: one who left since neither hears it
/// nor is counted on the speaker's copy.
#[test]
fn i5880_a_turn_skips_a_recorded_hearer_who_has_left() {
    let (s, m, gone, act) = (id(10), id(11), id(12), id(50));
    let got = speech(vec![
        Step::Stand(s, 0),
        Step::Stand(m, 8 * M),
        Step::Stand(gone, 2 * M),
        Step::Join(id(60), s, act),
        Step::Join(id(61), m, act),
        Step::Join(id(62), gone, act),
        Step::Leave(id(62), act),
        Step::Say(s, "to the circle", SAY, Some((act, vec![s, m, gone]))),
    ]);
    assert_eq!(words(&got[&m]), ["to the circle"]);
    assert!(got[&gone].is_empty(), "left before the turn");
    assert_eq!(got[&s], [("to the circle".to_string(), Some(1))]);
}

/// #5880 A8: a replay hears exactly what was heard live, joins and leaves included (every case above also checks it in
/// `speech`); here a mixed log of hails, circles, a leave and a turn.
#[test]
fn i5880_a_replay_hears_the_same() {
    let (s, m, near, act) = (id(10), id(11), id(12), id(50));
    let got = speech(vec![
        Step::Stand(s, 0),
        Step::Stand(m, 9 * M),
        Step::Stand(near, 2 * M),
        Step::Say(s, "hello", SAY, None),
        Step::Join(id(60), s, act),
        Step::Join(id(61), m, act),
        Step::Say(s, "welcome", SAY, None),
        Step::Say(s, "a turn", SAY, Some((act, vec![s, m]))),
        Step::Leave(id(61), act),
        Step::Say(s, "bye", SAY, None),
    ]);
    assert_eq!(words(&got[&near]), ["hello", "bye"]);
    assert_eq!(words(&got[&m]), ["welcome", "a turn"]);
}

/// #5880 A9: a speaker on no floor (resting on a thing the tier has not seen, as a carried body) still gets its own
/// copy; no member can be measured from it, so it counts none.
#[test]
fn i5880_a_floorless_speaker_still_gets_its_own_copy() {
    let (s, m, act) = (id(10), id(11), id(50));
    let got = speech(vec![
        Step::Floorless(s),
        Step::Stand(m, M),
        Step::Join(id(60), s, act),
        Step::Join(id(61), m, act),
        Step::Say(s, "is anyone there", SAY, None),
    ]);
    assert_eq!(got[&s], vec![("is anyone there".to_string(), Some(0))]);
    assert!(got[&m].is_empty());
}

/// #5880 cost: a public say by one of 500 members reads the speaker's circles and each co-member's place from the
/// index (expected: one lookup and 500 distance checks a line, no crowd query). Times the live hub's ticks of the lines
/// alone, two subscribers, and prints the time a line; asserts only who heard.
/// #8719, the owner's decision of 18 Dec: no overhearing stays, with one addition. In a conversation (member links), a
/// member's line said aloud to a named Soul outside it, 1.6 m away, reaches that Soul; the outsider 2 m away beside it
/// hears nothing. Said to one out of the say's reach (8 m), or to one who is gone, it reaches no outsider, and the
/// speaker's own copy says the Soul it named did not hear. A private turn reaches no outsider, named or not.
#[test]
fn i8719_a_members_line_to_a_named_soul_in_reach_reaches_it_and_no_other_outsider() {
    let (a, b, named, beside, far, gone, talk) =
        (id(10), id(11), id(12), id(13), id(14), id(99), id(50));
    let got = speech_to(vec![
        Step::Stand(a, 0),
        Step::Stand(b, 2 * M),
        Step::Stand(named, -1_600_000),
        Step::Stand(beside, -2 * M),
        Step::Stand(far, 8 * M),
        Step::Join(id(60), a, talk),
        Step::Join(id(61), b, talk),
        Step::SayTo(a, "thank you, we will be quick", named),
        Step::SayTo(a, "and you, over there", far),
        Step::SayTo(a, "are you still here", gone),
        Step::Say(a, "just us", SAY, Some((talk, vec![a, b]))),
    ]);
    let words = |b: Id| -> Vec<&str> { got[&b].iter().map(|(w, ..)| w.as_str()).collect() };
    assert_eq!(
        words(named),
        ["thank you, we will be quick"],
        "the Soul it was said to, in reach, not a member"
    );
    assert!(
        words(beside).is_empty(),
        "the outsider beside it overhears nothing"
    );
    assert!(words(far).is_empty(), "8 m away: out of the say's reach");
    assert_eq!(
        words(b),
        [
            "thank you, we will be quick",
            "and you, over there",
            "are you still here",
            "just us"
        ],
        "the member hears every line"
    );
    assert_eq!(
        got[&a],
        [
            (
                "thank you, we will be quick".to_string(),
                Some(2),
                Some(true)
            ),
            ("and you, over there".to_string(), Some(1), Some(false)),
            ("are you still here".to_string(), Some(1), Some(false)),
            ("just us".to_string(), Some(1), None),
        ],
        "the speaker's own copy says whether the Soul it named heard"
    );
    assert_eq!(got[&named][0].2, None, "a hearer's copy says nothing of it");
}

/// #8719: only a body hears. A line said to a thing in reach, to one in a closed container in reach or out of it, and
/// to what is not there all read the same on the speaker's own copy, so it never tells of a thing that is hidden.
#[test]
fn i8719_a_line_said_to_a_thing_is_not_heard_and_tells_nothing_of_a_hidden_one() {
    let (a, b, talk) = (id(10), id(11), id(50));
    let (bench, near, far) = (id(70), id(71), id(72));
    let (cup, coat) = (id(73), id(74));
    let got = speech_to(vec![
        Step::Stand(a, 0),
        Step::Stand(b, 2 * M),
        Step::Thing(bench, "test:bench"),
        Step::Closed(near, 3 * M),
        Step::Closed(far, 8 * M),
        Step::Inside(cup, "test:cup", near),
        Step::Inside(coat, "test:coat", far),
        Step::Join(id(60), a, talk),
        Step::Join(id(61), b, talk),
        Step::SayTo(a, "to a bench", bench),
        Step::SayTo(a, "to a cup in a box near by", cup),
        Step::SayTo(a, "to a coat in a box far off", coat),
        Step::SayTo(a, "to nothing", id(99)),
    ]);
    let told: Vec<_> = got[&a].iter().map(|(_, n, heard)| (*n, *heard)).collect();
    assert_eq!(told, [(Some(1), Some(false)); 4], "{:?}", got[&a]);
}

/// #8719: a Soul hiding in a closed thing still hears a line said to it in reach, and the speaker, who does not see it,
/// is told nothing: neither that it heard nor that it did not, and the count of hearers is the plain line's.
#[test]
fn i8719_a_hiding_soul_hears_its_line_and_the_speaker_is_told_nothing() {
    let (a, b, hider, away, talk) = (id(10), id(11), id(12), id(13), id(50));
    let boxes = |steps: Vec<Step>| {
        let mut all = vec![
            Step::Stand(a, 0),
            Step::Stand(b, 2 * M),
            Step::Closed(id(71), 3 * M),
            Step::Closed(id(72), 8 * M),
            Step::Inside(hider, "souls:body", id(71)),
            Step::Inside(away, "souls:body", id(72)),
        ];
        all.extend(steps);
        all.extend([
            Step::Say(a, "where is everyone", SAY, None),
            Step::SayTo(a, "are you in there", hider),
            Step::SayTo(a, "or in that one", away),
        ]);
        speech_to(all)
    };
    let told = |got: &HeardTo| -> Vec<(Option<u64>, Option<bool>)> {
        got[&a].iter().map(|(_, n, heard)| (*n, *heard)).collect()
    };
    let got = boxes(vec![
        Step::Join(id(60), a, talk),
        Step::Join(id(61), b, talk),
    ]);
    let words: Vec<&str> = got[&hider].iter().map(|(w, ..)| w.as_str()).collect();
    assert_eq!(words, ["are you in there"], "in reach, and named");
    assert!(got[&away].is_empty(), "out of reach");
    assert_eq!(told(&got), [(Some(1), None); 3], "in a conversation");
    let got = boxes(Vec::new());
    let plain = got[&a][0].1;
    assert_eq!(told(&got), [(plain, None); 3], "in none");
}

/// #8719 on an activity that is not a conversation: a hall lecture, whose circle is its kind's role links (B10). The
/// speaker at the lectern answers a passer-by 1.6 m away by name: the passer-by hears it, the back row at 11 m hears
/// it, and the outsider 2 m away does not. A plain say is unchanged: the passer-by does not hear it.
#[test]
fn i8719_a_lecturers_line_to_a_named_passer_by_reaches_it_and_no_other_outsider() {
    let (speaker, back, named, beside, lecture) = (id(10), id(12), id(13), id(14), id(50));
    let got = speech_to(vec![
        Step::Thing(lecture, "eden:hall_lecture"),
        Step::Stand(speaker, 0),
        Step::Stand(back, 11 * M),
        Step::Stand(named, -1_600_000),
        Step::Stand(beside, 2 * M),
        Step::Role(id(60), speaker, lecture, LECTERN),
        Step::Role(id(62), back, lecture, AUDIENCE),
        Step::SayTo(speaker, "yes, the hall closes early", named),
        Step::Say(speaker, "where were we", SAY, None),
    ]);
    let words = |b: Id| -> Vec<&str> { got[&b].iter().map(|(w, ..)| w.as_str()).collect() };
    assert_eq!(words(named), ["yes, the hall closes early"]);
    assert!(
        words(beside).is_empty(),
        "2 m away, not a member, not named"
    );
    assert_eq!(words(back), ["yes, the hall closes early", "where were we"]);
    assert_eq!(
        got[&speaker][0],
        (
            "yes, the hall closes early".to_string(),
            Some(2),
            Some(true)
        )
    );
}

#[test]
fn i5880_cost_of_a_say_in_a_circle_of_500() {
    let n = 500u64;
    let act = id(50);
    let mut steps: Vec<Step> = (0..n)
        .map(|i| Step::Stand(id(1000 + i), (i as i64 % 25) * M))
        .collect();
    steps.extend((0..n).map(|i| Step::Join(id(5000 + i), id(1000 + i), act)));
    let (lines, from) = (50, steps.len());
    steps.extend((0..lines).map(|_| Step::Say(id(1000), "a line", SAY, None)));
    let (speaker, last) = (id(1000), id(1000 + n - 1));
    let (got, spent) = speech_with(steps, Some(&[speaker, last]), from);
    println!(
        "#5880 cost: {lines} lines to {n} members, {:?} a line (live hub, debug build)",
        spent / lines
    );
    assert_eq!(got[&last].len(), lines as usize);
    assert_eq!(got[&speaker][0].1, Some(n - 1));
}

/// #7239, #7278: an entry that changes two bodies is each one's, a stop and a sample alike. A Soul near only the
/// second gets it, and a Soul near both gets it once.
#[test]
fn an_entry_of_two_bodies_reaches_a_soul_near_either_once() {
    let (hall, me, near, far) = (id(1), id(10), id(11), id(12));
    let mut w = w();
    let mut hub = Hub::new();
    let e = vec![
        w.body(me, hall, 0),
        w.body(near, hall, 1_000_000),
        w.body(far, hall, 4 * LEAVE),
    ];
    hub.tick(&w.part(e)).expect("a tick");
    let sub = |hub: &mut Hub, level| {
        hub.subscribe(Request {
            scopes: vec![Scope::Follow(me)],
            level,
            budget: 8_000,
        })
        .expect("subscribed")
    };
    let (full, sampled) = (sub(&mut hub, Level::Full), sub(&mut hub, Level::Sampled));
    let e = vec![w.walk(me, hall, 0)];
    hub.tick(&w.part(e)).expect("a tick");
    hub.drain(full);
    hub.drain(sampled);
    assert!(hub.interest(full).expect("a set").contains(&near));
    assert!(!hub.interest(full).expect("a set").contains(&far));
    // One entry stops both: the far body first, then the near one (a group's stop names its members in any order).
    let stop = |b: Id, x: i64| ChangeRec {
        change: Change::Reparent {
            node: b,
            from: Frame {
                node: hall,
                slot: None,
            },
            pose: pose(hall, x),
        },
        rest: Rest::new(),
    };
    let mut both = w.entry(hall, Change::Unlink { link: id(999) });
    both.body = Body::Changes(vec![
        stop(far, 4 * LEAVE),
        stop(near, 1_000_000),
        stop(me, 0),
    ]);
    hub.tick(&w.part(vec![both])).expect("a tick");
    for s in [full, sampled] {
        let got: Vec<_> = hub
            .drain(s)
            .into_iter()
            .filter(|o| o.kind == Kind::Entry)
            .collect();
        assert_eq!(
            got.len(),
            1,
            "the stop arrives once, though it changes two bodies in the set"
        );
    }
    // #7278: a plain motion sample of both, in a world second of its own (so `sampled` keeps it too), arrives once.
    w.at = (w.at / 1_000_000 + 1) * 1_000_000;
    let sample = |b: Id, x: i64, at| ChangeRec {
        change: Change::Motion(HandOff {
            node: b,
            at,
            from: Owner::Mover,
            to: Owner::Mover,
            pose: pose(hall, x),
            linear: Vec3::new(1_000_000, 0, 0),
            angular: Vec3::ZERO,
        }),
        rest: Rest::new(),
    };
    let mut moving = w.entry(hall, Change::Unlink { link: id(999) });
    moving.body = Body::Changes(vec![
        sample(far, 4 * LEAVE, w.at),
        sample(near, 1_000_000, w.at),
    ]);
    hub.tick(&w.part(vec![moving])).expect("a tick");
    for s in [full, sampled] {
        let got: Vec<_> = hub
            .drain(s)
            .into_iter()
            .filter(|o| o.kind == Kind::Entry)
            .collect();
        assert_eq!(
            got.len(),
            1,
            "the sample arrives once, though the body it reaches is the second it names"
        );
    }
    // #7278 review: a Soul gets its entries in log order, whichever body an entry names first. A walk of the higher id,
    // then one entry stopping both: the walk comes first, or the client refuses it as out of order.
    let (lo, hi) = (me, near);
    for names in [[hi, lo], [lo, hi]] {
        w.at = (w.at / 1_000_000 + 1) * 1_000_000;
        let walk = w.walk(hi, hall, 1_000_000);
        let mut stop_both = w.entry(hall, Change::Unlink { link: id(999) });
        stop_both.body = Body::Changes(
            names
                .iter()
                .map(|b| stop(*b, if *b == hi { 1_000_000 } else { 0 }))
                .collect(),
        );
        let want = [walk.envelope.sequence, stop_both.envelope.sequence];
        hub.tick(&w.part(vec![walk, stop_both])).expect("a tick");
        for s in [full, sampled] {
            let got: Vec<u64> = hub
                .drain(s)
                .into_iter()
                .filter(|o| o.kind == Kind::Entry)
                .map(|o| sequence_of(&o.bytes))
                .collect();
            assert_eq!(
                got,
                want,
                "in log order, naming {}, then {}",
                show(names[0]),
                show(names[1])
            );
        }
    }
}

/// An entry item's sequence: `{1: 1, 2: entry}`, the entry's field 1.
fn sequence_of(bytes: &[u8]) -> u64 {
    let Value::Map(item) = replica::encode::decode(bytes).expect("an item").value else {
        panic!("an item is a map")
    };
    let Some(Value::Map(e)) = item.get(&2) else {
        panic!("an entry item holds its entry")
    };
    match e.get(&1) {
        Some(Value::Uint(n)) => *n,
        other => panic!("a sequence, not {other:?}"),
    }
}

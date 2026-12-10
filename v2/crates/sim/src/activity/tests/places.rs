//! #5372 (T2 of #5269): open activities joined at a place or `any`, by later arrivals. A role has as many places as its
//! link's `most` (counted among the activity's own members, so on the open ground too), the kind's `most` caps them
//! all; a join names a role by its name, or `souls:any`, the first free place in the kind's order; a
//! taken role is refused `role-taken` listing the free places, a full activity `activity-full`. An activity is open
//! while it has a free place: proposed and not past its expiry (today's lifetime), or started, when a later joiner
//! takes its role's claims at once. A lapsed proposal is gone and is proposed again. `cargo test -p sim places`.

use replica::activity::RoleLink;
use replica::encode::Name;
use replica::ids::Id;
use replica::pose::Vec3;
use replica::time::Micros;

use super::{PAIR, World, n, world};

/// The pair's proposal lasts a minute.
const LASTS: Micros = 60_000_000;

/// The pair as a group of three: one `first`, two `second` (its link's `most`, on a kind of thing none of these
/// activities is under, so nothing is bound and no link is written).
fn group(w: &mut World) {
    let k = w.acts.kinds.get_mut(&n(PAIR)).expect("the pair");
    k.most = 3;
    k.roles[1].link = Some(RoleLink {
        ty: n("test:second"),
        soul: false,
        on: "test:book".into(),
        most: Some(2),
    });
}

impl World {
    fn propose(&mut self, who: usize, at: Micros) -> Id {
        let ask = self.ask(who, at);
        self.acts
            .propose(&mut self.tree, &mut self.mint, ask, &n(PAIR), self.root)
            .expect("proposed")
    }

    /// Body `who` joins `act` at `place`: the role it took, or the refusal's name and detail.
    fn join_at(
        &mut self,
        who: usize,
        act: Id,
        place: &str,
        at: Micros,
    ) -> Result<Name, (String, String)> {
        let ask = self.ask(who, at);
        let body = self.bodies[who];
        self.acts
            .join(
                &mut self.tree,
                &mut self.mint,
                &mut self.c,
                ask,
                body,
                act,
                &n(place),
                1,
            )
            .map_err(|r| (r.name.to_owned(), r.detail))?;
        Ok(self
            .acts
            .members(act)
            .and_then(|ms| ms.iter().find(|m| m.body == body))
            .map(|m| m.role.clone())
            .expect("a member"))
    }
}

#[test]
fn t2_1_t2_2_join_by_place_name_or_any_and_a_taken_role_lists_the_free_places() {
    let mut w = world(5, 0x51);
    group(&mut w);
    let act = w.propose(0, 1_000);
    // By the role's name.
    assert_eq!(w.join_at(0, act, "test:first", 2_000), Ok(n("test:first")));
    // A taken role: who holds it, and the free places.
    let (name, detail) = w.join_at(1, act, "test:first", 2_100).expect_err("taken");
    assert_eq!(name, "role-taken");
    assert!(detail.ends_with("free: test:second (2)"), "{detail}");
    assert_eq!(
        w.join_at(1, act, "test:nobody", 2_200)
            .expect_err("no such role")
            .0,
        "role-unknown"
    );
    // `any`: the first free place in the kind's order; a role of two places takes two.
    assert_eq!(w.join_at(1, act, "souls:any", 2_300), Ok(n("test:second")));
    assert_eq!(
        w.join_at(2, act, "test:second", 2_400),
        Ok(n("test:second"))
    );
    // The kind's `most` caps them all.
    for place in ["souls:any", "test:second", "test:first"] {
        let (name, detail) = w.join_at(3, act, place, 2_500).expect_err("full");
        assert_eq!(name, "activity-full", "{place}: {detail}");
    }
    let members: Vec<Id> = w
        .acts
        .members(act)
        .expect("live")
        .iter()
        .map(|m| m.body)
        .collect();
    assert_eq!(
        members,
        w.bodies[..3].to_vec(),
        "three members, nobody twice"
    );
    println!(
        "t2: first, then any and second at second's two places; a fourth refused activity-full"
    );
}

#[test]
fn t2_3_a_later_arrival_joins_an_open_activity_after_it_started_and_takes_its_claims() {
    let mut w = world(4, 0x52);
    group(&mut w);
    let act = w.propose(0, 1_000);
    w.join_at(0, act, "souls:any", 1_000).expect("the opener");
    w.join_at(1, act, "souls:any", 1_000).expect("a second");
    let ask = w.ask(0, 2_000);
    w.acts
        .start(&mut w.tree, &mut w.c, ask, act)
        .expect("started");
    // Two minutes on, past the proposal's minute: a started activity has no expiry, and a place is free.
    let (b2, late) = (w.bodies[2], 2 * LASTS);
    assert!(w.free(b2));
    assert_eq!(w.join_at(2, act, "souls:any", late), Ok(n("test:second")));
    assert!(
        !w.free(b2),
        "the later arrival's role claims are taken at once"
    );
    assert_eq!(w.acts.holder(b2), Some(act));
    // Now full: refused, and nothing is claimed on the refused body.
    let b3 = w.bodies[3];
    assert_eq!(
        w.join_at(3, act, "souls:any", late).expect_err("full").0,
        "activity-full"
    );
    assert!(w.free(b3) && w.acts.holder(b3).is_none());
    println!("t2: a third joins at {late} µs, after the start, and is held by it");
}

#[test]
fn t2_3_a_later_arrival_held_elsewhere_is_refused_and_claims_nothing() {
    let mut w = world(4, 0x53);
    group(&mut w);
    let busy = w.pair(2, 3, 0);
    let act = w.propose(0, 1_000);
    w.join_at(0, act, "souls:any", 1_000).expect("the opener");
    w.join_at(1, act, "souls:any", 1_000).expect("a second");
    let ask = w.ask(0, 2_000);
    w.acts
        .start(&mut w.tree, &mut w.c, ask, act)
        .expect("started");
    let (name, detail) = w
        .join_at(2, act, "souls:any", 3_000)
        .expect_err("held by its pair");
    assert_eq!(name, "body-in-activity", "{detail}");
    assert_eq!(
        w.acts.holder(w.bodies[2]),
        Some(busy),
        "still its pair's, and nothing more"
    );
    assert_eq!(w.acts.members(act).expect("live").len(), 2);
}

#[test]
fn t2_4_a_lapsed_proposal_is_gone_and_its_opener_opens_it_again() {
    let mut w = world(2, 0x54);
    let act = w.propose(0, 1_000);
    w.join_at(0, act, "souls:any", 1_000).expect("the opener");
    // Today's lifetime: a proposal not started lapses at its kind's `proposal_lasts`.
    assert_eq!(w.acts.next_expiry(), Some(1_000 + LASTS));
    assert_eq!(
        w.join_at(1, act, "souls:any", 1_000 + LASTS)
            .expect_err("lapsed")
            .0,
        "activity-expired"
    );
    let ended = w.acts.expire(&mut w.tree, 1_000 + LASTS);
    assert_eq!(ended, vec![act]);
    assert_eq!(
        w.join_at(1, act, "souls:any", 1_000 + LASTS)
            .expect_err("gone")
            .0,
        "activity-missing"
    );
    // Opened again by its opener: a new proposal, joined as before.
    let again = w.propose(0, 2 * LASTS);
    w.join_at(0, again, "souls:any", 2 * LASTS)
        .expect("the opener");
    assert_eq!(
        w.join_at(1, again, "souls:any", 2 * LASTS),
        Ok(n("test:second"))
    );
}

#[test]
fn t8_2_a_restart_keeps_open_activities_and_their_members() {
    // A proposal joined at a place and at `souls:any`, and a started one: both read back from the tree with the same
    // members in the same places; a later arrival still joins each after the restart, and the started one holds it.
    let mut w = world(6, 0x58);
    group(&mut w);
    let open = w.propose(0, 1_000);
    w.join_at(0, open, "test:first", 1_000).expect("the opener");
    w.join_at(1, open, "souls:any", 1_100).expect("a second");
    let started = w.propose(2, 1_200);
    w.join_at(2, started, "souls:any", 1_200)
        .expect("the opener");
    w.join_at(3, started, "souls:any", 1_300).expect("a second");
    let ask = w.ask(2, 2_000);
    w.acts
        .start(&mut w.tree, &mut w.c, ask, started)
        .expect("started");
    let places = |w: &World, act: Id| -> Vec<(Id, Name)> {
        w.acts
            .members(act)
            .expect("live")
            .iter()
            .map(|m| (m.body, m.role.clone()))
            .collect()
    };
    let before = (places(&w, open), places(&w, started));
    w.restart();
    assert_eq!((places(&w, open), places(&w, started)), before);
    assert!(!w.acts.started(open) && w.acts.started(started));
    for b in [w.bodies[2], w.bodies[3]] {
        assert_eq!(w.acts.holder(b), Some(started), "its claims taken again");
    }
    // Still open after the restart: a later arrival joins each, within the proposal's lifetime.
    let late = LASTS / 2;
    assert_eq!(w.join_at(4, open, "souls:any", late), Ok(n("test:second")));
    assert_eq!(
        w.join_at(5, started, "souls:any", late),
        Ok(n("test:second"))
    );
    assert_eq!(w.acts.holder(w.bodies[5]), Some(started));
    println!(
        "t8.2: two activities and four members kept over a restart; two later arrivals joined after it"
    );
}

/// #6373 A3: a role's `least` (its entry's `need`: none for an optional role) is what a start reads. The group with its
/// second role optional starts with the first alone; with `least: 2` the start waits until two hold the second.
#[test]
fn a3_a_start_needs_each_roles_least_and_an_optional_role_none() {
    let start = |w: &mut World, act: Id, at: Micros| {
        let ask = w.ask(0, at);
        w.acts
            .start(&mut w.tree, &mut w.c, ask, act)
            .map_err(|r| (r.name.to_owned(), r.detail))
    };
    let mut w = world(4, 0x63);
    group(&mut w);
    w.acts.kinds.get_mut(&n(PAIR)).expect("the pair").roles[1].least = 0;
    let act = w.propose(0, 1_000);
    w.join_at(0, act, "test:first", 1_000).expect("the opener");
    start(&mut w, act, 1_500).expect("its optional role left empty");
    assert!(w.acts.started(act));

    let mut w = world(4, 0x64);
    group(&mut w);
    w.acts.kinds.get_mut(&n(PAIR)).expect("the pair").roles[1].least = 2;
    let act = w.propose(0, 1_000);
    w.join_at(0, act, "test:first", 1_000).expect("the opener");
    w.join_at(1, act, "test:second", 1_100).expect("one second");
    let (name, detail) = start(&mut w, act, 1_200).expect_err("one of two");
    assert_eq!(
        (name.as_str(), detail.as_str()),
        ("roles-unfilled", "test:second")
    );
    w.join_at(2, act, "test:second", 1_300)
        .expect("two seconds");
    start(&mut w, act, 1_400).expect("two hold the second");
    assert!(w.acts.started(act));
    println!("a3: optional left empty starts; least 2 waits for the second holder");
}

/// #6373: a join at `souls:any` takes the role with a free place and the fewest members, then the kind's order: on a kind
/// of one role of four places, one of many and one of one (a panel's counts), the joins go first, second, third, then
/// first and second in turn; and the third's one place is never taken twice.
#[test]
fn any_takes_the_free_role_with_the_fewest_members() {
    let mut w = world(8, 0x65);
    {
        let k = w.acts.kinds.get_mut(&n(PAIR)).expect("the pair");
        let mut third = k.roles[1].clone();
        third.name = n("test:third");
        k.roles.push(third);
        for (r, most) in k.roles.iter_mut().zip([4, 120, 1]) {
            r.link = Some(RoleLink {
                ty: r.name.clone(),
                soul: false,
                on: "test:book".into(),
                most: Some(most),
            });
        }
        k.most = 125;
    }
    let act = w.propose(0, 1_000);
    let took: Vec<String> = (0..7)
        .map(|who| {
            w.join_at(who, act, "souls:any", 1_000 + who as Micros)
                .expect("joined")
                .as_str()
                .to_owned()
        })
        .collect();
    assert_eq!(
        took,
        [
            "test:first",
            "test:second",
            "test:third",
            "test:first",
            "test:second",
            "test:first",
            "test:second"
        ]
    );
}

// --- #6481: open-ground groups stand in a shape sized by who joined ------------------------------------------------

/// The pair with its second role standing in `shape` and taking `most`, the first a lead (no place of its own) that
/// stands in the shape too; the kind takes one more than `most`.
fn shaped(w: &mut World, shape: replica::arrange::Shape, apart: i64, most: u64) {
    let k = w.acts.kinds.get_mut(&n(PAIR)).expect("the pair");
    k.most = usize::try_from(most).unwrap() + 1;
    k.roles[1].shape = Some(replica::arrange::Arrange {
        shape,
        apart: Some(apart),
        row: None,
        facing: match shape {
            replica::arrange::Shape::Ring => replica::arrange::Facing::Centre,
            _ => replica::arrange::Facing::Front,
        },
    });
    k.roles[1].link = Some(RoleLink {
        ty: n("test:second"),
        soul: false,
        on: "test:book".into(),
        most: Some(most),
    });
}

/// Where each body stands, as `take` leaves them: a place taken is walked to (as worldd's `take_places` does).
type At = std::collections::BTreeMap<Id, Vec3>;

fn standing(w: &World) -> At {
    w.bodies
        .iter()
        .map(|b| (*b, w.c.body(*b).expect("a body").pose.position))
        .collect()
}

/// The places still to take, each taken at once: the bodies given one, by body.
fn take(w: &mut World, at: &mut At) -> Vec<Id> {
    let root = w.root;
    let todo = w.acts.pending_places(
        |b| at.get(&b).map(|p| (root, *p)),
        |_| replica::kinds::sizes::Size::Standard,
        |_, _| Vec::new(),
        |_, _, _| true,
    );
    for t in &todo {
        assert_eq!(t.3, root);
        at.insert(t.1, t.4);
        w.acts.placed(t.0, t.1);
    }
    todo.iter().map(|t| t.1).collect()
}

fn apart(a: Vec3, b: Vec3) -> i64 {
    let (dx, dz) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
    i64::try_from((dx * dx + dz * dz).isqrt()).unwrap()
}

/// A body's clearance across, µm: two standard radii.
const CLEAR: i64 = 2 * 280_000;

/// The members of `act` stand on one ring of the radius its count gives, `max(apart * n / 2π, 600 mm)`, round one
/// middle (`middle`, once known), no two nearer than a body's clearance.
fn on_ring(w: &World, act: Id, at: &At, middle: &mut Option<Vec3>) {
    let members: Vec<Vec3> = w
        .acts
        .members(act)
        .expect("live")
        .iter()
        .map(|m| at[&m.body])
        .collect();
    let count = members.len() as i64;
    let mid = middle.get_or_insert_with(|| {
        let s = members.iter().fold((0, 0), |s, p| (s.0 + p.x, s.1 + p.z));
        Vec3::new(s.0 / count, 0, s.1 / count)
    });
    let want = (900_000 * count * 1000 / 6283).max(600_000);
    for p in &members {
        let d = apart(*p, *mid);
        assert!(
            (d - want).abs() <= 5_000,
            "{count} on a ring of {want} µm: one {d} µm out"
        );
    }
    for (i, a) in members.iter().enumerate() {
        for b in &members[i + 1..] {
            assert!(
                apart(*a, *b) >= CLEAR,
                "{count}: two {} µm apart",
                apart(*a, *b)
            );
        }
    }
}

/// A1, issue step 5: a story ring grows from 3 to 12, one join at a time after it started, and shrinks to 5: after each
/// join and leave every member takes its place again on one ring round the same middle, sized by the count, the lead
/// on it too. The kind's eight is gone: the ninth to twelfth join.
#[test]
fn i6481_a_ring_grows_from_three_to_twelve_and_closes_to_five() {
    let mut w = world(12, 0x61);
    shaped(&mut w, replica::arrange::Shape::Ring, 900_000, 30);
    let mut at = standing(&w);
    let act = w.propose(0, 1_000);
    w.join_at(0, act, "test:first", 1_000).expect("the lead");
    for who in [1, 2] {
        w.join_at(who, act, "souls:any", 1_000).expect("a listener");
    }
    let ask = w.ask(0, 2_000);
    w.acts
        .start(&mut w.tree, &mut w.c, ask, act)
        .expect("started");
    assert_eq!(take(&mut w, &mut at).len(), 3);
    let mut middle = None;
    on_ring(&w, act, &at, &mut middle);
    for who in 3..12 {
        assert_eq!(
            w.join_at(who, act, "souls:any", 3_000),
            Ok(n("test:second")),
            "join {who}"
        );
        let moved = take(&mut w, &mut at);
        assert_eq!(moved.len(), who + 1, "every member takes its place again");
        on_ring(&w, act, &at, &mut middle);
    }
    for who in [2, 4, 5, 7, 8, 10, 11] {
        w.leave(who, act, 4_000);
        let moved = take(&mut w, &mut at);
        let left = w.acts.members(act).expect("live").len();
        assert_eq!(moved.len(), left, "the ring closes up");
        on_ring(&w, act, &at, &mut middle);
    }
    assert_eq!(w.acts.members(act).expect("live").len(), 5);
    println!("i6481: a ring of 3 grew to 12 and closed to 5 round one middle");
}

/// A2's places, issue step 5: twenty join rows before the start and take five across and four deep, all facing one
/// way, none nearer another than the rows' 1.5 m.
#[test]
fn i6481_twenty_stand_in_rows() {
    let mut w = world(20, 0x62);
    shaped(&mut w, replica::arrange::Shape::Rows, 1_500_000, 30);
    let mut at = standing(&w);
    let act = w.propose(0, 1_000);
    w.join_at(0, act, "test:first", 1_000).expect("the starter");
    for who in 1..20 {
        w.join_at(who, act, "souls:any", 1_000).expect("a member");
    }
    let ask = w.ask(0, 2_000);
    w.acts
        .start(&mut w.tree, &mut w.c, ask, act)
        .expect("started");
    let root = w.root;
    let todo = w.acts.pending_places(
        |b| at.get(&b).map(|p| (root, *p)),
        |_| replica::kinds::sizes::Size::Standard,
        |_, _| Vec::new(),
        |_, _, _| true,
    );
    assert_eq!(todo.len(), 20);
    assert!(todo.iter().all(|t| t.5 == todo[0].5), "all face one way");
    for t in &todo {
        at.insert(t.1, t.4);
    }
    let all: Vec<Vec3> = todo.iter().map(|t| t.4).collect();
    for (i, a) in all.iter().enumerate() {
        let nearest = all
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, b)| apart(*a, *b))
            .min()
            .unwrap();
        assert!(
            (nearest - 1_500_000).abs() <= 5_000,
            "a place's nearest is {nearest} µm off"
        );
    }
    println!("i6481: twenty in rows, 1.5 m apart, facing one way");
}

/// The read of #6917: each shaped entry filled to its most, a lead and thirty, with the entry's own `within` (a ring
/// 0.9 m apart from within 3 m, rows 1.5 m apart from within 5 m). Full, the ring is 4.4 m round its middle and the
/// rows' corners 5.3 m out, past `within`; a member is still walked from within `within` beyond the shape's reach, so
/// after each of ten leaves every member left takes its place again and the shape closes up.
#[test]
fn i6481_a_ring_and_rows_full_to_their_most_close_up_after_leaves() {
    use replica::arrange::Shape;
    for (shape, step, within) in [
        (Shape::Ring, 900_000, 3_000_000),
        (Shape::Rows, 1_500_000, 5_000_000),
    ] {
        let mut w = world(31, 0x66);
        shaped(&mut w, shape, step, 30);
        for r in &mut w.acts.kinds.get_mut(&n(PAIR)).expect("the pair").roles {
            r.within = Some(within);
        }
        // All 31 stand close together, 0.6 m apart.
        let mut at: At = w
            .bodies
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let (x, z) = ((i % 6) as i64, (i / 6) as i64);
                (
                    *b,
                    Vec3::new(x * 600_000 - 1_500_000, 0, z * 600_000 - 1_500_000),
                )
            })
            .collect();
        let act = w.propose(0, 1_000);
        w.join_at(0, act, "test:first", 1_000).expect("the lead");
        for who in 1..31 {
            w.join_at(who, act, "souls:any", 1_000).expect("a member");
        }
        let ask = w.ask(0, 2_000);
        w.acts
            .start(&mut w.tree, &mut w.c, ask, act)
            .expect("started");
        assert_eq!(take(&mut w, &mut at).len(), 31, "{shape:?}: all 31 placed");
        let mut middle = None;
        let shaped_up = |w: &World, at: &At, middle: &mut Option<Vec3>| match shape {
            Shape::Ring => on_ring(w, act, at, middle),
            _ => {
                let all: Vec<Vec3> = w
                    .acts
                    .members(act)
                    .expect("live")
                    .iter()
                    .map(|m| at[&m.body])
                    .collect();
                for (i, a) in all.iter().enumerate() {
                    let nearest = all
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| *j != i)
                        .map(|(_, b)| apart(*a, *b))
                        .min()
                        .unwrap();
                    assert!(
                        (nearest - step).abs() <= 5_000,
                        "{} in rows: a place's nearest is {nearest} µm off",
                        all.len()
                    );
                }
            }
        };
        shaped_up(&w, &at, &mut middle);
        for who in [1, 3, 5, 7, 9, 11, 13, 15, 17, 19] {
            w.leave(who, act, 4_000);
            let moved = take(&mut w, &mut at);
            let left = w.acts.members(act).expect("live").len();
            assert_eq!(
                moved.len(),
                left,
                "{shape:?}: every member left takes its place again"
            );
            shaped_up(&w, &at, &mut middle);
        }
        println!("i6481: {shape:?} full to 31 closed up to 21");
    }
}

/// Issue step 5: a place that cannot be taken is skipped and its member keeps where it stands (today's rule: one
/// farther from the middle than its role's `within`); the rest take theirs. On the beat, while one member's move still
/// plays nobody walks; once it ends they all take their places together.
#[test]
fn i6481_a_place_not_taken_is_skipped_and_a_move_finishes_first() {
    let mut w = world(5, 0x63);
    shaped(&mut w, replica::arrange::Shape::Ring, 900_000, 30);
    for r in &mut w.acts.kinds.get_mut(&n(PAIR)).expect("the pair").roles {
        r.within = Some(3_000_000);
    }
    let mut at = standing(&w);
    // Body 4 stands 40 m off.
    at.insert(w.bodies[4], Vec3::new(40_000_000, 0, 0));
    let act = w.propose(0, 1_000);
    w.join_at(0, act, "test:first", 1_000).expect("the lead");
    for who in 1..5 {
        w.join_at(who, act, "souls:any", 1_000).expect("a listener");
    }
    let ask = w.ask(0, 2_000);
    w.acts
        .start(&mut w.tree, &mut w.c, ask, act)
        .expect("started");
    let root = w.root;
    let first = w.acts.pending_places(
        |b| {
            // The frame from where the four near stand: body 4 is not yet far.
            let p = if b == w.bodies[4] {
                Vec3::new(4_000_000, 0, 0)
            } else {
                at[&b]
            };
            Some((root, p))
        },
        |_| replica::kinds::sizes::Size::Standard,
        |_, _| Vec::new(),
        |_, _, _| true,
    );
    assert_eq!(first.len(), 5);
    for t in &first {
        w.acts.placed(t.0, t.1);
        if t.1 != w.bodies[4] {
            at.insert(t.1, t.4);
        }
    }
    // One leaves: the rest take their places again; body 4, 40 m off, is skipped and keeps where it stands.
    w.leave(1, act, 3_000);
    let moved = take(&mut w, &mut at);
    assert_eq!(moved.len(), 3, "{moved:?}");
    assert!(!moved.contains(&w.bodies[4]));
    assert_eq!(at[&w.bodies[4]], Vec3::new(40_000_000, 0, 0));
    // On the beat: body 2's move still plays when body 3 leaves, so all wait; once its move is over they walk together.
    w.acts.kinds.get_mut(&n(PAIR)).expect("the pair").beat = true;
    w.acts
        .live
        .get_mut(&act)
        .expect("live")
        .moves
        .insert(w.bodies[2], 7);
    w.leave(3, act, 4_000);
    let moved = take(&mut w, &mut at);
    assert!(moved.is_empty(), "{moved:?}");
    w.acts
        .live
        .get_mut(&act)
        .expect("live")
        .moves
        .remove(&w.bodies[2]);
    let moved = take(&mut w, &mut at);
    assert!(
        moved.contains(&w.bodies[0]) && moved.contains(&w.bodies[2]),
        "{moved:?}"
    );
    println!("i6481: one far off kept; the rest walked together");
}

/// A3, as the engine holds it: a ring of six, placed, is restarted. Nobody is walked by the restart (each keeps where
/// it stands), and the next re-placing (`mark_places`, as a join or a leave sends) derives the frame and each member's
/// index again from where they stand and the order the node keeps: each is given the place it already stands on.
#[test]
fn i6481_after_a_restart_the_ring_is_derived_again_where_it_stands() {
    let mut w = world(6, 0x64);
    shaped(&mut w, replica::arrange::Shape::Ring, 900_000, 30);
    let mut at = standing(&w);
    let act = w.propose(0, 1_000);
    w.join_at(0, act, "test:first", 1_000).expect("the lead");
    for who in 1..6 {
        w.join_at(who, act, "souls:any", 1_000).expect("a listener");
    }
    let ask = w.ask(0, 2_000);
    w.acts
        .start(&mut w.tree, &mut w.c, ask, act)
        .expect("started");
    assert_eq!(take(&mut w, &mut at).len(), 6);
    let before = at.clone();
    let kinds = vec![w.acts.kinds[&n(PAIR)].clone()];
    let bodies = w.bodies.clone();
    assert!(super::restart(&mut w, &bodies, kinds).is_empty());
    assert!(w.acts.started(act));
    assert!(take(&mut w, &mut at).is_empty(), "a restart walks nobody");
    w.acts.mark_places(act, None);
    let root = w.root;
    let again = w.acts.pending_places(
        |b| at.get(&b).map(|p| (root, *p)),
        |_| replica::kinds::sizes::Size::Standard,
        |_, _| Vec::new(),
        |_, _, _| true,
    );
    assert_eq!(again.len(), 6);
    for t in &again {
        let d = apart(t.4, before[&t.1]);
        assert!(
            d <= 5_000,
            "{:?} is given a place {d} µm from where it stood",
            t.1
        );
    }
    println!("i6481: after a restart each of six is given the place it stands on");
}

/// A member still on its way to its place when another joins (#6481): its walk ends at the old place, and it is then
/// given the new one, never left where the shape no longer has a place.
#[test]
fn i6481_one_on_its_way_when_the_ring_changes_takes_the_new_place() {
    let mut w = world(4, 0x65);
    shaped(&mut w, replica::arrange::Shape::Ring, 900_000, 30);
    let mut at = standing(&w);
    let act = w.propose(0, 1_000);
    w.join_at(0, act, "test:first", 1_000).expect("the lead");
    for who in [1, 2] {
        w.join_at(who, act, "souls:any", 1_000).expect("a listener");
    }
    let ask = w.ask(0, 2_000);
    w.acts
        .start(&mut w.tree, &mut w.c, ask, act)
        .expect("started");
    let root = w.root;
    // Each is sent toward its place in a ring of three (a walk on its way: not yet placed).
    let old = w.acts.pending_places(
        |b| at.get(&b).map(|p| (root, *p)),
        |_| replica::kinds::sizes::Size::Standard,
        |_, _| Vec::new(),
        |_, _, _| true,
    );
    assert_eq!(old.len(), 3);
    // A fourth joins while they walk; then their walks end at the old places.
    w.join_at(3, act, "souls:any", 3_000).expect("the fourth");
    for t in &old {
        at.insert(t.1, t.4);
        w.acts.placed(t.0, t.1);
    }
    let new = take(&mut w, &mut at);
    assert_eq!(new.len(), 4, "each is given its place in the ring of four");
    assert!(take(&mut w, &mut at).is_empty(), "and then has taken it");
    let mut middle = None;
    on_ring(&w, act, &at, &mut middle);
}

/// #7111: a ring of seven closes to six after its last member leaves; the leaver stays at rest on its place, which lies
/// within a body's room of one of the six places round the old middle. The ring is laid clear of it: every place keeps
/// its room from the leaver (560 mm for two standard bodies), the members at rest (all of them, in `still` too) keep
/// none from their own ring, and the six still stand on one ring, its middle moved off the leaver. With nobody at rest
/// that is not a member, the ring closes round the old middle; and so it does where the ground holds no shifted ring
/// (here, nothing beyond the six's ring round the old middle): a shift never leaves fewer places that can be stood on.
#[test]
fn i7111_a_ring_that_closes_up_is_laid_clear_of_a_leaver_at_rest() {
    use replica::kinds::sizes::Size;
    for (clear, walled) in [(true, false), (false, false), (true, true)] {
        let mut w = world(7, 0x71);
        shaped(&mut w, replica::arrange::Shape::Ring, 900_000, 30);
        let mut at = standing(&w);
        let act = w.propose(0, 1_000);
        w.join_at(0, act, "test:first", 1_000).expect("the lead");
        for who in 1..7 {
            w.join_at(who, act, "souls:any", 1_000).expect("a listener");
        }
        let ask = w.ask(0, 2_000);
        w.acts
            .start(&mut w.tree, &mut w.c, ask, act)
            .expect("started");
        assert_eq!(take(&mut w, &mut at).len(), 7);
        let mut middle = None;
        on_ring(&w, act, &at, &mut middle);
        let old = middle.expect("the middle");
        let leaver = w.bodies[6];
        w.leave(6, act, 4_000);
        let root = w.root;
        let still: Vec<(Id, Vec3, Size)> = if clear {
            at.iter().map(|(b, p)| (*b, *p, Size::Standard)).collect()
        } else {
            Vec::new()
        };
        let todo = w.acts.pending_places(
            |b| at.get(&b).map(|p| (root, *p)),
            |_| Size::Standard,
            |_, _| still.clone(),
            |_, _, p| !walled || apart(p, old) <= 870_000,
        );
        assert_eq!(todo.len(), 6, "every member left takes its place again");
        let nearest = todo.iter().map(|t| apart(t.4, at[&leaver])).min().unwrap();
        for t in &todo {
            at.insert(t.1, t.4);
            w.acts.placed(t.0, t.1);
        }
        let mut moved = None;
        let members: Vec<Vec3> = todo.iter().map(|t| t.4).collect();
        let mid = {
            let s = members.iter().fold((0, 0), |s, p| (s.0 + p.x, s.1 + p.z));
            Vec3::new(s.0 / 6, 0, s.1 / 6)
        };
        on_ring(&w, act, &at, &mut moved);
        println!(
            "i7111 (clear {clear}, walled {walled}): the leaver {nearest} µm from the nearest place; the middle moved {} µm",
            apart(mid, old)
        );
        if clear && !walled {
            assert!(nearest >= CLEAR, "a place {nearest} µm from the leaver");
            assert!(apart(mid, old) > 5_000, "the ring's middle moved off");
        } else {
            assert!(nearest < CLEAR, "the leaver stood on a place: {nearest} µm");
            assert!(apart(mid, old) <= 5_000, "the ring closed round its middle");
        }
    }
}

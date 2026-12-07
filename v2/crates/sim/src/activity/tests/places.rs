//! #5372 (T2 of #5269): open activities joined at a place or `any`, by later arrivals. A role has as many places as its
//! link's `most` (counted among the activity's own members, so on the open ground too), the kind's `most` caps them
//! all; a join names a role by its name, or `souls:any`, the first free place in the kind's order; a
//! taken role is refused `role-taken` listing the free places, a full activity `activity-full`. An activity is open
//! while it has a free place: proposed and not past its expiry (today's lifetime), or started, when a later joiner
//! takes its role's claims at once. A lapsed proposal is gone and is proposed again. `cargo test -p sim places`.

use replica::activity::RoleLink;
use replica::encode::Name;
use replica::ids::Id;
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

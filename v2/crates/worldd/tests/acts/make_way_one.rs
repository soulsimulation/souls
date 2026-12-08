//! #6188: one make-way. A form's stalled walk (a sit's, a use's, a take's approach) has the still bodies on its line
//! stepped aside by `Bodies::make_way`, which `crate::acts` calls once when that walk stalls. It is now the ladder's own
//! make-way (`sim::unstick::Ladder::make_way_for`): its steps are guarded each tick, and it keeps clear of the places
//! granted to walkers still on their way. Both tests drive the bodies directly, so the make-way is asked at a chosen
//! tick: the first walker, ringed in, stalls behind a still body in the ring's only gap, east.

use super::*;
use replica::kinds::sizes::Size;
use sim::unstick::{APART, Unstick};
use worldd::bodies::{Ask, Asked};

/// The still body in the ring's gap.
fn still() -> Id {
    id(80)
}

/// Where the still body stands: in the ring's gap, 0.6 m east of the first walker.
fn gap() -> Vec3 {
    Vec3::new(at1().x + 600_000, 0, at1().z)
}

/// Where the first walker is sent: 5 m east, through the gap.
fn out() -> Vec3 {
    Vec3::new(at1().x + 5_000_000, 0, at1().z)
}

/// The first walker ringed 0.6 m round by bodies staying by their own orders (ids 81 to 87), every way but east;
/// east, the still body stands in the gap, with no order of its own. The second body stands at `third`.
fn ringed_south(third: Vec3) -> Bodies {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let place = |who: Id, at: Vec3| {
        town.surfaces[&ground]
            .place(who, frame, at, Quat::IDENTITY)
            .expect("on the ground")
    };
    let mut placed = vec![
        (w1(), place(w1(), at1())),
        (w2(), place(w2(), third)),
        (still(), place(still(), gap())),
    ];
    let ring = [
        (424_264, 424_264),
        (0, 600_000),
        (-424_264, 424_264),
        (-600_000, 0),
        (-424_264, -424_264),
        (0, -600_000),
        (424_264, -424_264),
    ];
    let mut staying = Vec::new();
    for (k, (dx, dz)) in ring.into_iter().enumerate() {
        let who = id(81 + k as u64);
        placed.push((who, place(who, Vec3::new(at1().x + dx, 0, at1().z + dz))));
        staying.push(who);
    }
    let mut b = Bodies::new(town, 50_000).expect("the bodies");
    for (_, p) in placed {
        b.add_body(humanoid(), p).expect("a body");
    }
    b.runner.staying.extend(staying);
    b
}

/// Sends `who` walking to `to` under intent `intent`.
fn send(b: &mut Bodies, who: Id, intent: Id, to: Vec3) {
    let started = b.start(vec![(
        intent,
        Asked {
            body: who,
            actor: Actor::Soul(who),
            ask: Ask::Walk {
                node: ground(),
                point: Some(to),
                gait: None,
            },
            fallbacks: Vec::new(),
        },
    )]);
    assert!(started.iter().all(|(_, r)| r.is_ok()), "{started:?}");
}

/// One tick of the bodies: the intents whose moves ended, and the world's own entries written.
fn tick(b: &mut Bodies, ended: &mut Vec<Ended>, entries: &mut Vec<Effect>) {
    let now = b.runner.now + b.runner.tick;
    ended.extend(b.step(now));
    entries.extend(std::mem::take(&mut b.wind_log));
    // A sit's reach is answered off the clock: it starts once answered.
    let started = b.start(Vec::new());
    assert!(started.iter().all(|(_, r)| r.is_ok()), "{started:?}");
}

fn place(b: &Bodies, who: Id) -> Vec3 {
    b.runner.controller.body(who).expect("a body").pose.position
}

fn gap_of(p: Vec3, q: Vec3) -> i64 {
    (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt() as i64
}

/// An intent whose move ended, and how.
type Ended = (Id, Result<(), String>);

/// The first walker's walk, sent, stalled behind the still body; the second body sent walking to `sent` with it, if
/// anywhere.
fn stalled(third: Vec3, sent: Option<Vec3>) -> (Bodies, Vec<Ended>, Vec<Effect>) {
    stalled_as(third, sent, false)
}

/// A seat `thing` whose body stands at `at` (no glide: it sits where it stands).
fn seat(b: &mut Bodies, thing: Id, at: Vec3) {
    b.add_place(sim::slots::PlaceAt {
        thing,
        place: replica::moves::Place {
            slot: 1,
            height: 450_000,
            stand: [0, 0],
        },
        point: Vec3::new(at.x, 450_000, at.z),
        facing: Quat::IDENTITY,
        floor: ground(),
        more: Vec::new(),
        turns: Vec::new(),
    })
    .expect("a seat");
}

/// Asks `who` to sit on `thing` under intent `intent`.
fn sit(b: &mut Bodies, who: Id, intent: Id, thing: Id) {
    let started = b.start(vec![(
        intent,
        Asked {
            body: who,
            actor: Actor::Soul(who),
            ask: Ask::Sit { thing },
            fallbacks: Vec::new(),
        },
    )]);
    assert!(started.iter().all(|(_, r)| r.is_ok()), "{started:?}");
}

/// [`stalled`], the first walker's walk a form's (`form`: a sit's walk to a seat at its goal, one the ladder does not
/// keep) or a walk the ladder keeps.
fn stalled_as(third: Vec3, sent: Option<Vec3>, form: bool) -> (Bodies, Vec<Ended>, Vec<Effect>) {
    let mut b = ringed_south(third);
    let (mut ended, mut entries) = (Vec::new(), Vec::new());
    if form {
        seat(&mut b, id(6190), out());
        sit(&mut b, w1(), id(6188), id(6190));
    } else {
        send(&mut b, w1(), id(6188), out());
    }
    if let Some(to) = sent {
        send(&mut b, w2(), id(6189), to);
    }
    // Held behind the still body, its line aimed at its goal through the gap: where a form's stall watch finds it
    // making no progress (it rocks there, its line at times aimed back behind it to make room).
    let mut was = place(&b, w1());
    loop {
        tick(&mut b, &mut ended, &mut entries);
        let p = place(&b, w1());
        let aimed = b
            .town
            .next_corner_toward(w1())
            .is_some_and(|(_, c, _)| c == [out().x, out().z]);
        if aimed && gap_of(p, was) < 2_000 && gap_of(p, at1()) > 200_000 {
            break;
        }
        if std::env::var_os("PROBE").is_some() && b.runner.now % 250_000 == 0 {
            println!("PROBE stall {} at {:?} corner {:?} leg {:?} running {}", b.runner.now, p, b.town.next_corner_toward(w1()), b.unstuck.ladder.leg(w1()).map(|l| l.0), b.runner.running(w1()));
        }
        was = p;
        assert!(
            b.runner.now < 4_000_000,
            "the walk stalls behind the still body"
        );
    }
    assert!(ended.is_empty(), "the walk is held, not ended: {ended:?}");
    (b, ended, entries)
}

/// A1 (#6188, #6241): while the still body steps aside for the first walker's form walk, the second body walks into its
/// way, head on. The step is guarded as the ladder's are: it is cut short, on legal ground, and the world's entry for
/// it names where the body really stopped. No two bodies come within two bodies' room ([`APART`]) of each other, and
/// the first walker's walk ends, done or by name. On main the form's make-way was a copy nothing guarded: the still
/// body walked on into the second body.
#[test]
fn a1_6188_a_step_aside_for_a_form_walk_is_cut_when_a_body_walks_into_its_way() {
    a1(false);
}

/// A1 with the first walker's walk a form's own (a sit's walk to its seat), one the ladder does not keep: the make-way
/// takes its order and speed from the walk itself.
#[test]
fn a1_6188_form_the_same_for_a_walk_the_ladder_does_not_keep() {
    a1(true);
}

fn a1(form: bool) {
    let stalled = |third: Vec3, sent: Option<Vec3>| {
        let (b, ended, entries) = stalled_as(third, sent, form);
        assert_eq!(
            b.unstuck.ladder.leg(w1()).is_none(),
            form,
            "the first walk is the ladder's unless it is a form's"
        );
        (b, ended, entries)
    };
    // Where the step aside goes with nobody in its way: the same ring, the second body far off.
    let far = Vec3::new(at1().x - 10_000_000, 0, at1().z - 3_000_000);
    let (mut b, _, _) = stalled(far, None);
    let [(s, from, to)] = b.make_way(w1())[..] else {
        panic!("one body stepped aside")
    };
    assert_eq!((s, from), (still(), gap()), "the still body steps aside");
    // The second body stands 0.6 m on past where that step ends, still: the step aside is planned round it. As the
    // step begins, it is sent to where the step ends, and is there first.
    let (dx, dz) = (to.x - from.x, to.z - from.z);
    let d = gap_of(from, to).max(1);
    let third = Vec3::new(to.x + dx * 600_000 / d, 0, to.z + dz * 600_000 / d);
    let (mut b, mut ended, mut entries) = stalled(third, None);
    let [(s, from, to)] = b.make_way(w1())[..] else {
        panic!("one body stepped aside, the second body standing by")
    };
    assert_eq!((s, from), (still(), gap()), "the still body steps aside");
    send(&mut b, w2(), id(6189), to);
    println!(
        "A1 #6188: the still body steps aside from {from:?} to {to:?}; the second body walks there from {third:?}"
    );
    let ids: Vec<Id> = [w1(), w2(), still()]
        .into_iter()
        .chain((81..88).map(id))
        .collect();
    let mut closest = (i64::MAX, w1(), w1(), 0);
    let mut walked = 0;
    // `MAKE_WAY_TRACE=1`: every body's place each tick, relative to the first walker's start, for a drawing of it.
    let trace = std::env::var_os("MAKE_WAY_TRACE").is_some();
    for _ in 0..600 {
        tick(&mut b, &mut ended, &mut entries);
        if trace {
            let row: Vec<String> = ids
                .iter()
                .map(|&n| {
                    let p = place(&b, n);
                    format!("{},{}", p.x - at1().x, p.z - at1().z)
                })
                .collect();
            println!("TRACE {} {}", b.runner.now, row.join(" "));
        }
        for (i, &p) in ids.iter().enumerate() {
            for &q in &ids[i + 1..] {
                let g = gap_of(place(&b, p), place(&b, q));
                if g < closest.0 && (p == still() || q == still() || p == w2() || q == w2()) {
                    closest = (g, p, q, b.runner.now);
                }
            }
        }
        if ended.iter().any(|(i, _)| *i == id(6188)) && walked == 0 {
            walked = b.runner.now;
        }
    }
    let stood = place(&b, still());
    let cut: Vec<Vec3> = entries
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|v| {
            v.name.as_str() == "souls:step-aside" && v.fields.get(&3) == Some(&still().to_value())
        })
        .filter_map(|v| v.fields.get(&5).cloned())
        .map(|v| {
            let Value::Array(a) = v else {
                panic!("a point")
            };
            let n = |v: &Value| match v {
                Value::Uint(n) => *n as i64,
                Value::Nint(n) => -(*n as i64) - 1,
                _ => panic!("a number"),
            };
            Vec3::new(n(&a[0]), n(&a[1]), n(&a[2]))
        })
        .collect();
    println!(
        "A1 #6188: the still body stands at {stood:?} ({} um short of {to:?}); entries naming it {cut:?}; closest \
         {closest:?}; the first walk ended {:?} at {walked} us",
        gap_of(stood, to),
        ended
    );
    assert!(gap_of(stood, to) > 0, "the step aside was cut short");
    assert!(
        b.town.legal(ground(), stood),
        "cut on legal ground: {stood:?}"
    );
    assert!(
        cut.first().is_some_and(|&c| gap_of(c, stood) == 0),
        "the world's entry names where it stopped: {cut:?}, it stands at {stood:?}"
    );
    assert!(
        closest.0 >= APART,
        "no two bodies within two bodies' room: {closest:?}"
    );
    assert!(
        ended.iter().any(|(i, _)| *i == id(6188)),
        "the first walker's walk ends, done or by name: {ended:?}"
    );
}

/// A2 (#6188): a body stepped aside for a form's walk never lands on a place granted to a walker still on its way. The
/// second body is sent from 10 m off to the very point the still body's step aside goes to with nobody granted it;
/// while it is on its way, the make-way steps the still body aside elsewhere, both bodies' radii from that place. On
/// main the form's make-way read the bodies where they stood, not the places granted, and put it on that place.
#[test]
fn a2_6188_a_step_aside_for_a_form_walk_never_lands_on_a_granted_place() {
    let far = Vec3::new(at1().x - 10_000_000, 0, at1().z - 3_000_000);
    let (mut b, _, _) = stalled(far, None);
    let [(_, _, to)] = b.make_way(w1())[..] else {
        panic!("one body stepped aside")
    };
    let (mut b, _, _) = stalled(far, Some(to));
    assert!(
        b.runner.granted.contains_key(&w2()),
        "the second body's place is granted"
    );
    let granted = b.runner.granted[&w2()];
    let aside = b.make_way(w1());
    println!(
        "A2 #6188: alone the still body steps to {to:?}; the second body is granted {granted:?}, 10 m off at \
         {:?}; stepped aside {aside:?}",
        place(&b, w2())
    );
    let apart = Size::Standard.apart_mm(Size::Standard) * 1000;
    assert!(
        gap_of(place(&b, w2()), granted) > 5_000_000,
        "the second body is still on its way"
    );
    assert!(
        !aside.is_empty(),
        "the still body is stepped aside elsewhere"
    );
    for (s, _, end) in &aside {
        assert!(
            gap_of(*end, granted) >= apart,
            "{s:?} steps aside to {end:?}, {} um from the place granted at {granted:?}",
            gap_of(*end, granted)
        );
    }
}

/// #6188 review: a body sitting down (its sit begun, its seat held, not yet on it: no glide, it sits where it stands)
/// is never stepped aside for a form's walk: carried off and then seated at contact would be a jump. The host keeps it
/// in place ([`sim::host::Runner::in_place`]) whether or not a skill is moving it that tick.
#[test]
fn b1_6188_a_sitter_mid_sit_is_never_stepped_aside_for_a_form_walk() {
    let far = Vec3::new(at1().x - 10_000_000, 0, at1().z - 3_000_000);
    let (mut b, mut ended, mut entries) = stalled(far, None);
    seat(&mut b, id(6191), gap());
    sit(&mut b, still(), id(6192), id(6191));
    let mut asked = 0;
    for _ in 0..200 {
        let body = *b.runner.controller.body(still()).expect("the sitter");
        if body.pose.support == Support::Slot {
            break;
        }
        if std::env::var_os("PROBE").is_some() {
            println!("PROBE sit {} at {:?} support {:?} held {:?} running {} ended {:?}", b.runner.now, body.pose.position, body.pose.support, b.slots.held_by(still()), b.runner.running(still()), ended);
        }
        if b.slots.held_by(still()).is_some() {
            let aside = b.make_way(w1());
            assert!(
                aside.iter().all(|(s, _, _)| *s != still()),
                "the sitter is stepped aside mid-sit at {}: {aside:?}",
                b.runner.now
            );
            asked += 1;
        }
        tick(&mut b, &mut ended, &mut entries);
    }
    println!("B1 #6188: the make-way asked {asked} times while the sitter held its seat");
    assert!(asked > 0, "the make-way was asked while the sitter sat down");
    assert!(
        gap_of(place(&b, still()), gap()) < 1_000,
        "the sitter never left where it sits: {:?}",
        place(&b, still())
    );
}

/// #6188 review: a form's make-way is asked after the tick's guard ran, so each step it starts is guarded before its
/// first tick, as every later one is. The second body stays by its own order at each of several points ahead of the still body
/// along the way it steps when nobody is there; after the make-way and one tick, no two bodies are within two bodies'
/// room ([`APART`]), and a step whose first tick would close on the second body is cut before it.
#[test]
fn c1_6188_a_step_asides_first_tick_is_guarded() {
    let far = Vec3::new(at1().x - 10_000_000, 0, at1().z - 3_000_000);
    let (mut b, _, _) = stalled(far, None);
    let [(_, from, to)] = b.make_way(w1())[..] else {
        panic!("one body stepped aside")
    };
    let (dx, dz) = (to.x - from.x, to.z - from.z);
    let d = gap_of(from, to).max(1);
    let mut cut_at_once = 0;
    for ahead in [340_000, 380_000, 420_000, 480_000, 560_000] {
        let third = Vec3::new(from.x + dx * ahead / d, 0, from.z + dz * ahead / d);
        let (mut b, mut ended, mut entries) = stalled(third, None);
        // It stays by its own order: the make-way plans round it and never moves it.
        b.runner.staying.insert(w2());
        let aside = b.make_way(w1());
        if aside.iter().any(|(s, _, _)| *s == still())
            && b.runner.controller.track_line(still()).is_some_and(|l| {
                l.len() == 1 && gap_of(l[0], place(&b, still())) == 0
            })
        {
            cut_at_once += 1;
        }
        tick(&mut b, &mut ended, &mut entries);
        let g = gap_of(place(&b, still()), place(&b, w2()));
        println!("C1 #6188: the second body {ahead} um ahead; stepped {aside:?}; after a tick {g} um apart");
        assert!(g >= APART, "{ahead} um ahead: {g} um apart after the first tick");
    }
    println!("C1 #6188: {cut_at_once} step(s) cut before their first tick");
}

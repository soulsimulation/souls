//! #7122: a walker on its way to a link taken in turns takes part in giving way (#6775) until it joins that link's
//! queue. On N2's test world one walker comes out of the 0.9 m door into the 0.9 m corridor upstairs while another
//! walks down the corridor to that door, on its way to the stair: they meet head-on where neither can go round, the
//! second already marked waiting for the door (within `MARK` of it, not yet in its queue). Before #7122 a mark kept
//! both out of the rule (one waiting gave way to nobody, and nobody gave way to one waiting), and the two stood until
//! the world's ladder ended one walk by name. Now the higher id gives way, whichever of the two it is, and the door
//! keeps its own turns: it lets in the one coming out first, then the one going in.

mod common;

use common::{arrived, id, stand, walk};
use replica::effects::read_id;
use replica::host::{F_GIVES_WAY, F_GRANTED};
use replica::ids::Id;
use replica::pose::Vec3;
use replica::time::Micros;
use sim::host::Runner;
use sim::unstick::Ladder;
use sim::walk::town::Town;

const SPEED: i64 = 1_400_000;
const TICK: Micros = 50_000;
/// How long the scene may run, µs: well under the ladder's end of a stuck walk (15 s).
const LIMIT: Micros = 14_000_000;

/// The 0.9 m door from the landing to the corridor.
fn narrow_door(t: &Town) -> Id {
    t.buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .find(|l| {
            l.width == 900_000
                && l.door.is_some()
                && l.ends
                    .iter()
                    .flatten()
                    .all(|e| e.floor == l.ends[0].unwrap().floor)
        })
        .expect("the narrow door upstairs")
        .id
}

/// What one run of the scene shows.
struct Seen {
    /// When each walker arrived, µs.
    out: Option<Micros>,
    into: Option<Micros>,
    /// Each body that named another on itself as given way to, with that other, in order (repeats folded).
    gave: Vec<(Id, Id)>,
    /// The bodies the door let in, in order (repeats folded).
    door: Vec<Id>,
    /// The ladder's rungs taken, by name.
    rungs: Vec<&'static str>,
}

/// The walker coming out of the door is `out`, the one going in (on to the stair and down) is `into`.
fn run(out: u64, into: u64) -> Seen {
    let (mut t, n) = common::town(b"souls/give-way-at-link-test/1");
    let (f0, f1) = (n["building/floor-0"], n["building/floor-1"]);
    let door = narrow_door(&t);
    let mut c = Runner::new(TICK);
    let mut l = Ladder::new();
    let (a, b) = (id(out), id(into));
    // From the landing at the stair's top, through the door, to the corridor's far half.
    let from = stand(&t, a, f1, Vec3::new(-3_000_000, 0, 0));
    let (to_a, goal_a) = (f1, Vec3::new(2_500_000, 0, 0));
    let legs = walk(&mut c, &mut t, from, SPEED, to_a, goal_a).expect("the walk out");
    assert_eq!(legs.iter().filter_map(|g| g.link).next(), Some(door));
    l.add(a, id(10_000 + out), SPEED, to_a, goal_a, legs);
    // From the corridor's far end, through the door, down the stair to the stair hall.
    let from = stand(&t, b, f1, Vec3::new(3_400_000, 0, 0));
    let (to_b, goal_b) = (f0, Vec3::new(-5_500_000, 0, -2_000_000));
    let legs = walk(&mut c, &mut t, from, SPEED, to_b, goal_b).expect("the walk in");
    assert_eq!(legs.iter().filter_map(|g| g.link).next(), Some(door));
    assert!(
        legs.iter().filter_map(|g| g.link).count() >= 2,
        "through the door, then the stair"
    );
    l.add(b, id(10_000 + into), SPEED, to_b, goal_b, legs);
    let (mut gave, mut granted) = (Vec::new(), Vec::new());
    while c.now < LIMIT && !l.done(&c) {
        l.step(&mut c, &mut t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        for w in [a, b] {
            let to = c
                .fields
                .get(&w)
                .and_then(|f| f.get(&F_GIVES_WAY))
                .and_then(|v| read_id(v).ok());
            if let Some(to) = to
                && gave.last() != Some(&(w, to))
            {
                gave.push((w, to));
            }
        }
        let let_in = t
            .read_link(door)
            .and_then(|s| s.fields.get(&F_GRANTED).and_then(|v| read_id(v).ok()));
        if let Some(w) = let_in
            && granted.last() != Some(&w)
        {
            granted.push(w);
        }
    }
    Seen {
        out: arrived(&c, a),
        into: arrived(&c, b),
        gave,
        door: granted,
        rungs: l.log.iter().map(|r| r.rung.name()).collect(),
    }
}

fn show(s: &Seen) -> String {
    let ms = |t: Option<Micros>| t.map_or("-".to_owned(), |t| format!("{} ms", t / 1000));
    format!(
        "out arrived {}, in arrived {}; gave way {:?}; the door let in {:?}; rungs {:?}",
        ms(s.out),
        ms(s.into),
        s.gave
            .iter()
            .map(|(w, to)| (w.counter(), to.counter()))
            .collect::<Vec<_>>(),
        s.door.iter().map(|w| w.counter()).collect::<Vec<_>>(),
        s.rungs
    )
}

/// Head-on in the corridor by the door: the higher id gives way, whether it is the one on its way to wait its turn
/// or the one coming out; both arrive with no rung of the ladder, and the door's turns are as they were.
#[test]
fn c7122_head_on_by_a_link_taken_in_turns_the_higher_id_gives_way() {
    for (out, into) in [(1, 2), (2, 1)] {
        let s = run(out, into);
        println!("out {out}, in {into}: {}", show(&s));
        let (high, low) = (id(out.max(into)), id(out.min(into)));
        assert!(
            s.out.is_some() && s.into.is_some(),
            "out {out}, in {into}: both arrive: {}",
            show(&s)
        );
        assert_eq!(
            s.gave,
            vec![(high, low)],
            "out {out}, in {into}: the higher id gives way to the lower, once: {}",
            show(&s)
        );
        assert!(
            s.rungs.is_empty(),
            "out {out}, in {into}: no rung of the ladder: {}",
            show(&s)
        );
        assert_eq!(
            s.door,
            vec![id(out), id(into)],
            "out {out}, in {into}: the door lets in the one coming out, then the one going in: {}",
            show(&s)
        );
    }
}

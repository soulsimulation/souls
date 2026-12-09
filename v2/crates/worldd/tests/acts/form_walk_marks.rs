//! #7273: a form's walk and a body's own walk read and publish the same marks. Before, a form's walk saw a narrow
//! place as free (the forms' geometry did not read a link's turns) and its marks (waiting for a link, giving way) never
//! reached the world, so it did not keep its turn at a narrow place: it walked onto the stair while a Soul let on from
//! the other end was still on it. Here the second Soul walks up the test building's 1.0 m stair, taken in turns, and
//! the first walks down it to the circle outside, once on its own walk and once on the circle's `play` form (a
//! `walk_to` its place). The two take their turns on the stair in the same order both ways, one at a time.
use super::*;

/// The test world's stair: its foot on floor 0 and its top on floor 1, in the building's frame, and the two floors.
struct Stair {
    f0: Id,
    f1: Id,
    foot: Vec3,
    top: Vec3,
}

fn stair() -> Stair {
    let (t, nodes) = town_named();
    let l = t
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .find(|l| l.kind == sim::links::Kind::Stairs)
        .expect("the stair");
    let (a, b) = (l.line[0], l.line[l.line.len() - 1]);
    let (foot, top) = if a.y <= b.y { (a, b) } else { (b, a) };
    Stair {
        f0: nodes["building/floor-0"],
        f1: nodes["building/floor-1"],
        foot,
        top,
    }
}

/// The places a body may stand on `floor` in the stair hall, on a 0.8 m lattice clear of the stair's line, nearest
/// `to` first (the hall's inner faces are x -7.9 to -2.1 m and z -5.9 to 5.9 m, the stair along z = 0).
fn spots(t: &Town, floor: Id, to: Vec3) -> Vec<Vec3> {
    let mut out = Vec::new();
    for i in 0..7i64 {
        for j in 0..14i64 {
            let (x, z) = (-7_500_000 + i * 800_000, -5_400_000 + j * 800_000);
            if z.abs() < 1_800_000 {
                continue;
            }
            let frame = Frame {
                node: floor,
                slot: None,
            };
            if let Ok(b) =
                t.surfaces[&floor].place(id(0), frame, Vec3::new(x, 0, z), Quat::IDENTITY)
            {
                out.push(b.pose.position);
            }
        }
    }
    out.sort_by_key(|p| flat(*p, to));
    out
}

fn flat(p: Vec3, q: Vec3) -> i64 {
    (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt() as i64
}

/// Where the two start and where the second goes: the second by the stair's foot, the first upstairs 2.5 m or more
/// from its top (it reaches the stair after the second), the second's goal upstairs as far again from the first.
fn places() -> (Vec3, Vec3, Vec3) {
    let s = stair();
    let (t, _) = town();
    let below = spots(&t, s.f0, s.foot)[0];
    let above = spots(&t, s.f1, s.top);
    let first = *above
        .iter()
        .find(|p| flat(**p, s.top) >= 2_500_000)
        .expect("a place upstairs");
    let goal = *above
        .iter()
        .find(|p| flat(**p, first) >= 2_500_000 && flat(**p, s.top) >= 1_500_000)
        .expect("a goal upstairs");
    (first, below, goal)
}

fn on_the_stair() -> Result<Bodies, replica::effects::Refusal> {
    let s = stair();
    let (first, below, _) = places();
    let (town, ground) = town();
    bodies_on(town, ground, [(s.f1, first), (s.f0, below)])
}

/// One run: the second Soul walks up to its goal; the first walks down to the circle, by its own walk or by the
/// circle's `play` form. Each Soul's ticks on the stair (carried: its support is the track), and each final answer.
fn run(form: bool) -> (BTreeMap<Id, Vec<usize>>, Answered, Answered) {
    let s = stair();
    let (_, _, goal) = places();
    let run = lockstep_with(on_the_stair);
    let (up, down) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    let arrive = |who, verb: &str, target, parameters, reply| {
        let bytes = intent_bytes(who, 1, verb, target, parameters);
        run.world
            .events
            .send(answers::Event::ArrivalAt {
                tick: 1,
                bytes,
                reply,
            })
            .unwrap();
    };
    arrive(w2(), "test:walk", Some(s.f1), point(goal), up.0);
    if form {
        let place = p(&[(
            1,
            Value::Array(vec![Value::Array(vec![
                Value::Bytes(b"place".to_vec()),
                Value::Bytes(b"circle".to_vec()),
            ])]),
        )]);
        arrive(w1(), "test:play", Some(circle()), place, down.0);
    } else {
        let by = Vec3::new(circle_at().x, 0, circle_at().z - 600_000);
        arrive(w1(), "test:walk", Some(ground()), point(by), down.0);
    }
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick: 2400, done })
        .unwrap();
    ran.recv().unwrap();
    let final_of = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        let ends: Vec<_> = rx
            .try_iter()
            .filter(|f| answers::progress_of(f).is_none())
            .collect();
        assert_eq!(ends.len(), 1, "one final answer");
        answer_in(&ends[0])
    };
    let (walked_up, walked_down) = (final_of(&up.1), final_of(&down.1));
    let log = run.store.0.lock().unwrap().bytes.clone();
    let mut carried: BTreeMap<Id, Vec<usize>> = BTreeMap::new();
    for (k, rec) in recover(&log).unwrap().records.iter().enumerate() {
        if sim::recorder::is_input(rec) {
            continue;
        }
        let p = Part::read(rec).unwrap();
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if std::env::var("DEBUG7273").is_ok() {
                    println!("row {k} {body:?} {:?} {:?} {:?}", pose.frame.node, pose.position, pose.support);
                }
                if matches!(pose.support, Support::Track) {
                    carried.entry(body).or_default().push(k);
                }
            }
        }
    }
    run.stop();
    (carried, walked_up, walked_down)
}

/// A Soul's first time carried (the stair: the first's door out of the building comes after it), as its first and
/// last record.
fn first_carry(ks: &[usize]) -> Option<(usize, usize)> {
    let start = *ks.first()?;
    let mut end = start;
    for &k in &ks[1..] {
        if k > end + 3 {
            break;
        }
        end = k;
    }
    Some((start, end))
}

#[test]
fn i7273_a_form_walk_takes_its_turn_on_a_narrow_stair_as_a_plain_walk_does() {
    let mut orders = Vec::new();
    for form in [false, true] {
        let (carried, up, down) = run(form);
        let (a, b) = (
            carried.get(&w1()).and_then(|k| first_carry(k)),
            carried.get(&w2()).and_then(|k| first_carry(k)),
        );
        println!(
            "#7273 form {form}: the first (down) {down:?} on the stair {a:?}; the second (up) {up:?} on the stair {b:?}"
        );
        up.1.expect("the second Soul walked up");
        down.1.expect("the first Soul walked down");
        let (a, b) = (a.expect("the first took the stair"), b.expect("the second took the stair"));
        // One at a time on the 1.0 m stair, from its two ends.
        assert!(
            a.0 > b.1 || b.0 > a.1,
            "form {form}: the two were on the stair at once: {a:?} and {b:?}"
        );
        orders.push(if b.0 < a.0 { "up first" } else { "down first" });
    }
    assert_eq!(
        orders[0], orders[1],
        "a form's walk takes its turn on the stair as a plain walk does"
    );
}

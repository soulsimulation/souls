//! #5644: the landing #5657 saw (7292086941). On the first beam's ordinary carry, the world stopped a crew
//! `souls:carry-blocked` and set the beam down 253.6 mm from Soul 3's middle, while Soul 3 held upright_a. Can those near
//! it get out by themselves? Test only, never merged: it changes no product code, and nothing here is a fix. The plan,
//! every point, limit and rule are on the issue, posted before any world. #5644's setup, readers and known answers
//! (`seated_loop.rs`) are used as they are. K2 is like the kept run's state, but isn't it.
use super::*;

/// Where Souls 0 to 5 were at rest after that set-down, in both of #5657's worlds (the same to the micrometre), µm.
const AT: [(i64, i64); 6] = [
    (57_464_863, -22_088_708),
    (57_049_000, -25_538_433),
    (58_959_500, -25_448_000),
    (57_040_500, -25_448_000),
    (58_959_500, -22_552_000),
    (57_040_500, -22_552_000),
];
/// Where its beam's middle was, and its turn (µm, millidegrees).
const BEAM_AT: ((i64, i64), i64) = ((57_224_231, -23_833_185), 5_802);

/// Each Soul's one point: 2 m straight from where it was in [`AT`]. By arithmetic on that landing, no straight way there
/// comes nearer to anyone, the beam or a frame's post than where it starts.
const OUT_3: (i64, i64) = (55_040_000, -25_448_000);
const OUT_1: (i64, i64) = (57_049_000, -27_538_000);
const OUT_0: (i64, i64) = (57_465_000, -20_089_000);
const OUT_5: (i64, i64) = (55_040_000, -22_552_000);

/// What makes a landing another one than #5657's, by limits set before any run: a carrier or the beam's middle more than
/// [`TICK_OFF`] from where it was, a holder more than [`HOLDER_OFF`], a turn more than [`TURN_OFF`] from its, a beam
/// within 280 mm of anyone but Soul 3 alone (`under`), or a follower (Soul 1) that doesn't overlap Soul 3.
fn other_blocked(at: &[Vec3], (middle, turn): (Vec3, i64), under: &[usize]) -> Vec<String> {
    let mut out = Vec::new();
    for (k, (x, z)) in AT.into_iter().enumerate() {
        let off = plan(at[k], v3(x, 0, z));
        let most = if k < 2 { TICK_OFF } else { HOLDER_OFF };
        if off > most {
            out.push(format!("Soul {k} is {off} µm from its place"));
        }
    }
    let ((x, z), was) = BEAM_AT;
    let off = plan(middle, v3(x, 0, z));
    if off > TICK_OFF {
        out.push(format!("the beam is {off} µm from its place"));
    }
    if (turn - was).abs() > TURN_OFF {
        out.push(format!("the beam is turned {turn} millidegrees, not {was}"));
    }
    if under != [3] {
        out.push(format!(
            "the beam landed within 280 mm of Souls {under:?}, not 3 alone"
        ));
    }
    let near = plan(at[1], at[3]);
    if near >= TOUCH {
        out.push(format!("the follower is {near} µm from Soul 3, not under it"));
    }
    out
}

/// KNOWN ANSWERS for [`other_blocked`] and for the distances it rests on, no world: none for #5657's own landing, whose
/// logged distances from the beam are read back to the micrometre; and for each change alone, that one.
#[test]
fn blocked_0_landing() {
    let at: Vec<Vec3> = AT.into_iter().map(|(x, z)| v3(x, 0, z)).collect();
    let ((x, z), turn) = BEAM_AT;
    let beam = v3(x, 0, z);
    let logged = Quat::new(1_072_365_796, 0, 54_342_472, 0).unwrap();
    assert_eq!(turned(logged), turn, "its logged turn");
    for (k, want) in [(0, 390_176), (1, 342_727), (3, 253_616), (5, 286_806)] {
        let off = off_boxes((beam, logged), BEAM_BOX, at[k]).unwrap();
        assert!((off - want).abs() <= 2, "Soul {k}: {off}, not {want}");
    }
    let none: Vec<String> = Vec::new();
    assert_eq!(other_blocked(&at, (beam, turn), &[3]), none);
    let one = |got: Vec<String>, has: &str| {
        assert!(got.len() == 1 && got[0].contains(has), "{has}: {got:?}");
    };
    for (k, by, has) in [
        (0, TICK_OFF + 1, "Soul 0 is"),
        (2, HOLDER_OFF + 1, "Soul 2 is"),
        (5, HOLDER_OFF + 1, "Soul 5 is"),
    ] {
        let mut moved = at.clone();
        moved[k].z += by;
        one(other_blocked(&moved, (beam, turn), &[3]), has);
    }
    let mut far = at.clone();
    far[1] = v3(at[3].x, 0, at[3].z - TOUCH);
    let got = other_blocked(&far, (beam, turn), &[3]);
    assert!(
        got.len() == 2 && got[0].contains("Soul 1 is") && got[1].contains("not under it"),
        "{got:?}"
    );
    let off = v3(x + TICK_OFF + 1, 0, z);
    one(other_blocked(&at, (off, turn), &[3]), "the beam is ");
    let more = turn + TURN_OFF + 1;
    one(other_blocked(&at, (beam, more), &[3]), "is turned");
    for under in [&[][..], &[5], &[3, 5]] {
        one(other_blocked(&at, (beam, turn), under), "landed within");
    }
}

/// #5644's K2 setup (`Loop::make`) as far as its first beam's ordinary carry to `beam_high_l`, which must be stopped
/// `souls:carry-blocked` by the world on its first walk. Nothing is sent after that. At rest, the landing must be
/// #5657's by [`other_blocked`], and everyone must hold what they did there; else it isn't reached. A world that moved
/// anyone since it began is a stop.
fn landing(tag: &str, what: &str, any: bool) -> Result<Loop, Failed> {
    let mut y = Yard::new(tag, 6, what)?;
    let ops: Vec<Op> = (1..)
        .zip(PILE)
        .map(|(name, at)| y.on_ground(name, "mars:rack_beam", at))
        .collect();
    let beams = y.batch(&ops)?;
    let beam = beams[&(K2.first.0 as u64 + 1)];
    let crews = [y.seat(0, 2)?, y.seat(1, 4)?];
    let Yard {
        w,
        run,
        mut hands,
        slots,
        bay,
        frames,
        ..
    } = y;
    to_beam(&w, &mut hands, PILE[K2.first.0], K2.first.1)?;
    let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
    let crew = crew_of(&w, &mut hands[..2], &bodies[..2]);
    let mut l = Loop {
        w,
        run,
        hands,
        bodies,
        part: beam,
        crew,
        bay,
        beam,
        frames,
        holders: vec![(2, crews[0]), (3, crews[0]), (4, crews[1]), (5, crews[1])],
        slots,
        rows: K2.rows,
        what: what.to_owned(),
        mark: 0,
        watch: true,
        overlaps: Vec::new(),
        named: false,
        under: Vec::new(),
        held: BTreeSet::new(),
        base: Vec::new(),
    };
    l.record("SETUP: before the first beam's take")?;
    l.take("the first beam")?;
    let req = l.request("beam_high_l", None);
    let (n, got) = l.carry(&req)?;
    say!("{what}: the first beam's carry: walk {n}: {got:?}");
    let blocked = (n, got.kind, got.reason.as_str()) == (1, 2, "souls:carry-blocked");
    if !blocked && !any {
        return Err(Failed::NotReached(format!(
            "its first walk wasn't stopped souls:carry-blocked: walk {n}: {got:?}"
        )));
    }
    l.base = l.structure();
    let held = l.landed("after the blocked carry's set-down")?;
    let (one, two) = (l.rest()?, l.rest()?);
    l.base = l.structure();
    let pose = (l.load(&two))
        .map_err(|e| Failed::Stop(format!("the landing: {e}")))?
        .1;
    let under: Vec<usize> = l.under.iter().map(|u| u.0).collect();
    let mut not = other_blocked(&two, (pose.0, turned(pose.1)), &under);
    let (copy, _) = served_copy(&l.w);
    let t = copy.tree();
    let state = crews_in(t, &l.bodies);
    for k in 0..2 {
        let (crew, frame) = (l.holders[2 * k].1, l.frames[k]);
        let slot = l.slots[SEATED[k].1];
        let who = &l.bodies[2 * k + 2..2 * k + 4];
        let ok = (state.iter())
            .any(|c| crew_holds(c, (crew, frame), (frame, l.bay, slot), "souls:held", who));
        if !ok {
            not.push(format!("{} isn't held by its two Souls", SEATED[k].1));
        }
    }
    let carriers = [0, 1].map(|k| linked(&l.w, l.bodies[k], l.crew));
    if carriers.iter().any(|c| *c != ["souls:member"]) {
        not.push(format!("the carriers' links with their crew: {carriers:?}"));
    }
    let seated = (t.handle(l.bay).and_then(|h| t.children(h))).map_or(0, <[_]>::len);
    if held || one != two || seated != 2 {
        not.push(format!(
            "held {held}, same places {}, {seated} parts in the bay",
            one == two
        ));
    }
    say!(
        "{what}: LANDING: #5657's by the limits: {}; what differs {not:?}; within 280 mm of the beam (Soul, µm) {:?}; overlaps with a holder {:?}; every crew {state:?}",
        not.is_empty(),
        l.under,
        l.overlaps
    );
    // #5644 on v0.152.0, set before any run: world 2 (`any`) tries the leave whatever the first carry's end and landing.
    say!("{what}: CASE: carry blocked {blocked}; landing as the original {}; beam from Soul 3's middle {:?} µm", not.is_empty(), off_boxes(pose, BEAM_BOX, two[3]));
    if !not.is_empty() && !any {
        return Err(Failed::NotReached(format!("not #5657's landing: {not:?}")));
    }
    l.kept_up(&l.base, "at the landing")?;
    l.mark = all_parts(&l.w.dir).len();
    Ok(l)
}

/// Soul `k`'s own walk to `to`, and, if that's refused, the first walk its refusal names, sent once. Both need nobody
/// else. Whether it's out, and everything that was answered. Support, holders' hands and where everything is are said
/// after each walk, and a seated part that lost its support or moved is a stop ([`Loop::kept_up`]).
fn own(
    l: &mut Loop,
    k: usize,
    to: (i64, i64),
    when: &str,
    said: &mut Vec<String>,
) -> Result<bool, Failed> {
    let to = v3(to.0, 0, to.1);
    let from = l.rest()?[k];
    let far = plan(from, to).max(1);
    let way = ((to.x - from.x) * M / far, (to.z - from.z) * M / far);
    let (out, got) = l.walk(k, to, when)?;
    l.kept_up(&l.base, &format!("after Soul {k}'s walk, {when}"))?;
    said.push(format!(
        "Soul {k}'s walk, {when}: {} {:?} {:?}, {out:?}",
        got.kind, got.reason, got.detail
    ));
    if out == LiveOut::Yes {
        return Ok(true);
    }
    if got.kind == 1 {
        return Ok(false);
    }
    let Some((next, p)) = nexts_of(&got, to, way).into_iter().next() else {
        said.push("its refusal names no walk".to_owned());
        return Ok(false);
    };
    let (out, got) = l.walk(k, p, &format!("{when}, its next: {next}"))?;
    l.kept_up(&l.base, &format!("after Soul {k}'s next, {when}"))?;
    said.push(format!(
        "its next ({next}): {} {:?} {:?}, {out:?}",
        got.kind, got.reason, got.detail
    ));
    Ok(out == LiveOut::Yes)
}

/// Someone who isn't out in every way set for them: the whole job stops.
fn not_out(k: usize, said: &[String]) -> Failed {
    Failed::Stop(format!(
        "REPORT FIRST: Soul {k} is NOT OUT IN THE WAYS SET FOR IT: {said:?}"
    ))
}

/// What is tried in world `n`, only as posted.
fn tries(l: &mut Loop, n: usize) -> Result<String, Failed> {
    let mut said: Vec<String> = Vec::new();
    match n {
        1 => {
            if !own(l, 3, OUT_3, "first in this world", &mut said)? {
                return Err(not_out(3, &said));
            }
        }
        2 => {
            let crew = (l.holders.iter().find(|h| h.0 == 3)).expect("Soul 3").1;
            let got = l.hands[3].act("activity:leave", crew, BTreeMap::new());
            say!("{}: Soul 3's own leave, first: {got:?}", l.what);
            l.landed("after Soul 3's own leave")?;
            l.kept_up(&l.base, "after Soul 3's own leave")?;
            said.push(format!(
                "Soul 3's own leave: {} {:?} {:?}",
                got.kind, got.reason, got.detail
            ));
            match (got.kind, got.reason.starts_with("support.")) {
                (1, _) => {
                    if !own(l, 3, OUT_3, "after its own leave", &mut said)? {
                        return Err(not_out(3, &said));
                    }
                }
                (_, true) => {
                    return Ok(format!(
                        "REPORT FIRST: THIS WAY DOESN'T WORK ALONE: its leave was refused because it holds the frame up; nothing else was sent: {said:?}"
                    ));
                }
                _ => return Err(not_out(3, &said)),
            }
        }
        3 => {
            for (k, to, when) in [
                (1, OUT_1, "first in this world"),
                (0, OUT_0, "after Soul 1's (not independent of it)"),
            ] {
                if !own(l, k, to, when, &mut said)? {
                    return Err(not_out(k, &said));
                }
            }
        }
        _ => {
            if !own(l, 5, OUT_5, "first in this world", &mut said)? {
                return Err(not_out(5, &said));
            }
        }
    }
    Ok(format!("OUT, ONE WORLD: {said:?}"))
}

/// The four worlds, in order, each made once. A landing that isn't reached, or a move by the world of someone who held
/// no part, ends only that world, and is never out. A leave refused because it holds a frame up ends only its world too,
/// and is said first. Anything else that isn't out, any move of a holder, and any seated part that moved or lost its
/// support, by its counts, stops the job.
#[test]
#[ignore = "the four posted worlds: its known answers must have passed"]
fn blocked_1_worlds() {
    let mut results: Vec<String> = Vec::new();
    for n in 1..=4 {
        let what = format!("WORLD {n}, K2");
        let result = match landing(&format!("bo{n}"), &what, n == 2) {
            Ok(mut l) => match tries(&mut l, n) {
                Ok(said) => format!("{what}: {said}"),
                Err(Failed::World(why)) => {
                    format!("{what}: REPORT FIRST: ENDED, NOT SHOWN OUT ALONE: {why}")
                }
                Err(why) => panic!("STOP: {what}: {why:?}; before it {results:?}"),
            },
            Err(Failed::NotReached(why)) => format!("{what}: NOT REACHED: {why}"),
            Err(why) => panic!("STOP: {what}: at the landing: {why:?}; before it {results:?}"),
        };
        say!("RESULT: {result}");
        results.push(result);
    }
    say!("ALL: {results:?}");
}

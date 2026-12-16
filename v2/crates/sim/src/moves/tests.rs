//! B2's checks (#2681): every move in the fixtures runs from data, phase by phase on timers; a move beyond reach is
//! refused by name with the distance; a later claim cancels a move. No move is named here: each check runs over every
//! fixture file.

use std::path::Path;

use replica::bodies::{Class, Family, SkillShape, Want};
use replica::effects::fixture_bytes;
use replica::encode::{Name, Value, decode};
use replica::ids::{Id, Minter, Scope};
use replica::moves::{Effector, Move};
use replica::pose::{Frame, Quat, Vec3, fixture};

use super::{Fired, Moves, NO_PLACE_TO_STAND, NoStand, Reach, Side, library, load};
use crate::controller::Controller;
use crate::ground::Piece;
use crate::mover::Surface;
use crate::timers::DueList;

const FAMILIES: &str = include_str!("../../../replica/fixtures/bodies/families.diag");

fn moves() -> Vec<Move> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../replica/fixtures/moves");
    load(&dir).expect("the fixture moves")
}

/// The fixtures' two-handed, two-legged family.
fn family() -> Family {
    let v = decode(&fixture_bytes(FAMILIES).expect("bytes"))
        .expect("decodes")
        .value;
    let Value::Array(fs) = v else {
        panic!("a list")
    };
    fs.iter()
        .map(|f| Family::from_value(f).expect("a family"))
        .find(|f| f.resources.iter().any(|r| r.class == Class::Manipulator))
        .expect("a family with hands")
}

/// A geometry whose every distance is the same.
struct Fixed(i64);

impl Reach for Fixed {
    fn distance(&self, _: Id, _: &Effector, _: Option<&Name>, _: Id, _: &Name) -> Option<i64> {
        Some(self.0)
    }
}

struct World {
    c: Controller,
    due: DueList,
    mint: Minter,
    moves: Moves,
    body: Id,
    target: Id,
}

fn world() -> World {
    let ground_id = fixture(1);
    let corners = vec![
        [-5_000, 0, -5_000],
        [5_000, 0, -5_000],
        [5_000, 0, 5_000],
        [-5_000, 0, 5_000],
    ];
    let ground = Surface::new(
        ground_id,
        vec![Piece {
            outline: vec![corners.clone()],
            vertices: corners,
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            ground: crate::gaits::Ground::Dry,
        }],
    );
    let mut mint = Minter::new(Scope([0xb2; 16]));
    let body = mint.mint().expect("id");
    let target = mint.mint().expect("id");
    let frame = Frame {
        node: ground_id,
        slot: None,
    };
    let placed = ground
        .place(body, frame, Vec3::ZERO, Quat::IDENTITY)
        .expect("placed");
    let mut c = Controller::new();
    c.add(family(), placed).expect("added");
    World {
        c,
        due: DueList::new(),
        mint,
        moves: Moves::new(),
        body,
        target,
    }
}

#[test]
fn every_move_runs_from_data_phase_by_phase() {
    let all = moves();
    assert_eq!(all.len(), 5, "five moves in the fixtures");
    all.iter().for_each(runs_phase_by_phase);
}

/// Every `content/moves` entry loads at world start (F13, #3383) and runs from data, phase by phase.
#[test]
fn every_content_move_loads_and_runs() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/moves");
    let (lib, refused) = library(&dir).expect("content/moves");
    assert_eq!(refused, Vec::<String>::new());
    let files = std::fs::read_dir(&dir).expect("a folder").count();
    assert_eq!(lib.len(), files, "one move a file");
    // A move that holds runs to its held phase and stays: `a_held_phase_lasts_until_the_move_is_released`.
    lib.current()
        .iter()
        .filter(|m| !m.phases.iter().any(|p| p.held))
        .for_each(runs_phase_by_phase);
}

fn runs_phase_by_phase(mv: &Move) {
    let mut w = world();
    let geo = Fixed(mv.reach);
    let n = w
        .moves
        .start(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &geo,
            w.body,
            mv,
            w.target,
            0,
        )
        .expect("started");
    let record = w.moves.record(n).expect("in progress").clone();
    assert!(!record.limbs.is_empty());
    let input = w.c.input(w.body).expect("a body");
    for limb in &record.limbs {
        assert_eq!(
            input.moves.get(limb),
            Some(&mv.name),
            "set on what it holds"
        );
    }
    // One timer at a time: the end of the phase in progress.
    let mut seen = Vec::new();
    while let Some(t) = w.due.fire(Micros::MAX) {
        assert_eq!(w.due.len(), 0);
        match w.moves.fire(&mut w.c, &mut w.due, &mut w.mint, &geo, &t) {
            Some(Fired::Phase { phase, .. }) => seen.push((t.due, phase)),
            Some(Fired::Done(r)) => {
                assert_eq!(r.ended.as_ref().map(|e| e.how.as_str()), Some("done"));
                assert_eq!(r.ended.as_ref().map(|e| e.at), r.ends.last().copied());
                seen.push((t.due, mv.phases.len()));
            }
            other => panic!("{}: {other:?}", mv.name.as_str()),
        }
    }
    let want: Vec<_> = record.ends.iter().copied().zip(1..).collect();
    assert_eq!(
        seen,
        want,
        "{}: each phase ends on its own timer",
        mv.name.as_str()
    );
    assert!(w.moves.is_empty());
    assert!(
        w.c.claims(w.body).expect("a body").running().is_empty(),
        "released"
    );
    assert!(
        w.c.input(w.body).expect("a body").moves.is_empty(),
        "back to neutral"
    );
}

type Micros = replica::time::Micros;

#[test]
fn a_move_beyond_reach_is_refused_with_the_distance() {
    for mv in moves() {
        let mut w = world();
        let far = mv.reach + 1;
        let r = w
            .moves
            .start(
                &mut w.c,
                &mut w.due,
                &mut w.mint,
                &Fixed(far),
                w.body,
                &mv,
                w.target,
                0,
            )
            .expect_err("refused");
        assert_eq!(r.name, "out-of-reach");
        // In whole mm, rounded up, so one µm over still reads over (#5019 follow-up).
        let (mm, reach) = (far.div_euclid(1000) + 1, mv.reach / 1000);
        assert!(
            r.detail.contains(&format!("{mm} mm"))
                && r.detail.ends_with(&format!("reach {reach} mm")),
            "{r}"
        );
        assert!(r.detail.starts_with(mv.name.as_str()), "{r}");
        println!("{r}");
        assert!(
            w.c.claims(w.body).expect("a body").running().is_empty(),
            "no claim made"
        );
        assert!(w.due.is_empty() && w.moves.is_empty());
    }
}

#[test]
fn a_later_claim_cancels_a_move_at_its_next_boundary() {
    for mv in moves() {
        let mut w = world();
        let geo = Fixed(0);
        w.moves
            .start(
                &mut w.c,
                &mut w.due,
                &mut w.mint,
                &geo,
                w.body,
                &mv,
                w.target,
                0,
            )
            .expect("started");
        let class = match mv.claims[0] {
            Want::All(c) | Want::One(c) => c,
            Want::Named(_) => continue,
        };
        assert!(mv.cancelled_by.contains(&class));
        let other = SkillShape {
            name: Name::new("test:other").expect("a name"),
            claims: vec![Want::All(class)],
            blocks: vec![],
            cancelled_by: vec![],
        };
        w.c.claim(w.body, &other).expect("the later claim wins");
        let t = w.due.fire(Micros::MAX).expect("a timer");
        let Some(Fired::Cancelled(r)) = w.moves.fire(&mut w.c, &mut w.due, &mut w.mint, &geo, &t)
        else {
            panic!("cancelled")
        };
        let ended = r.ended.expect("ended");
        assert_eq!((ended.at, ended.how.as_str()), (t.due, "claim-taken"));
        assert!(w.due.is_empty() && w.moves.is_empty());
    }
}

/// 0.134 (for lane T's holding hands): a move whose last phase holds has no end of its own. Its timers run to the
/// held phase and stop; it holds, claiming its hand, until it is released, and then it ends `released`.
#[test]
fn a_held_phase_lasts_until_the_move_is_released() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/moves");
    let (lib, _) = library(&dir).expect("content/moves");
    let mv = lib
        .current()
        .into_iter()
        .find(|m| m.name.as_str() == "souls:hold_hand")
        .expect("hold_hand in content/moves");
    assert!(
        mv.phases.last().is_some_and(|p| p.held),
        "its last phase holds"
    );
    let mut w = world();
    let geo = Fixed(mv.reach);
    let n = w
        .moves
        .start(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &geo,
            w.body,
            &mv,
            w.target,
            0,
        )
        .expect("started");
    assert_eq!(
        w.moves.record(n).expect("live").ends.last(),
        Some(&Micros::MAX),
        "no end"
    );
    while let Some(t) = w.due.fire(Micros::MAX) {
        let fired = w.moves.fire(&mut w.c, &mut w.due, &mut w.mint, &geo, &t);
        assert!(matches!(fired, Some(Fired::Phase { .. })), "{fired:?}");
    }
    assert!(w.due.is_empty(), "no timer while it holds");
    assert!(w.moves.holding(n));
    assert!(
        !w.c.claims(w.body).expect("a body").running().is_empty(),
        "the hand is held"
    );
    let r = w
        .moves
        .release(&mut w.c, &mut w.due, n, 60_000_000)
        .expect("released");
    let ended = r.ended.expect("ended");
    assert_eq!((ended.at, ended.how.as_str()), (60_000_000, "released"));
    assert!(w.moves.is_empty());
    assert!(
        w.c.claims(w.body).expect("a body").running().is_empty(),
        "the hand is free"
    );
}

/// 0.134: only a move's last phase may hold.
#[test]
fn only_the_last_phase_may_hold() {
    let mut mv = moves().remove(0);
    mv.phases[0].held = true;
    let r = Move::from_value(&mv.to_value()).expect_err("refused");
    assert_eq!(r.name, "move-held-not-last");
}

/// 0.134 B1: the content move named `name` (`content/moves`).
fn content_move(name: &str) -> Move {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/moves");
    let (lib, _) = library(&dir).expect("content/moves");
    lib.current()
        .into_iter()
        .find(|m| m.name.as_str() == format!("souls:{name}"))
        .unwrap_or_else(|| panic!("{name} in content/moves"))
}

/// Starts `mv` at a target `d` µm away and fires it to its end; the receipt's how.
fn run_at(mv: &Move, d: i64) -> Result<String, replica::effects::Refusal> {
    let mut w = world();
    let geo = Fixed(d);
    w.moves.start(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &geo,
        w.body,
        mv,
        w.target,
        0,
    )?;
    let mut how = String::new();
    while let Some(t) = w.due.fire(Micros::MAX) {
        if let Some(Fired::Done(r) | Fired::Cancelled(r)) =
            w.moves.fire(&mut w.c, &mut w.due, &mut w.mint, &geo, &t)
        {
            how = r
                .ended
                .map(|e| e.how.as_str().to_owned())
                .unwrap_or_default();
        }
    }
    Ok(how)
}

/// 0.134 B1: point, wave, nod, bow and look aim rather than touch: their reach is sight, 20 m.
#[test]
fn the_gestures_aim_with_a_reach_of_sight() {
    for name in ["point", "wave", "nod", "bow", "look"] {
        let mv = content_move(name);
        assert_eq!(mv.effector, Effector::Aim, "{name} aims");
        assert_eq!(mv.reach, replica::moves::AIM_MOST, "{name}: 20 m");
    }
}

/// 0.134 B1: a Soul points at a lamp 10 m away, and the move completes.
#[test]
fn a_point_at_a_lamp_10_m_away_completes() {
    assert_eq!(
        run_at(&content_move("point"), 10_000_000).as_deref(),
        Ok("done")
    );
}

/// 0.134 B1: a Soul points at (and waves to) another Soul 15 m away, and each completes.
#[test]
fn a_point_at_a_soul_15_m_away_completes() {
    for name in ["point", "wave"] {
        assert_eq!(
            run_at(&content_move(name), 15_000_000).as_deref(),
            Ok("done"),
            "{name}"
        );
    }
    // Past sight it is still refused by name.
    let r = run_at(&content_move("point"), replica::moves::AIM_MOST + 1).expect_err("refused");
    assert_eq!(r.name, "out-of-reach");
}

/// 0.134 B1: a move that touches still reaches at most an arm: a touch at 0.8 m is refused.
#[test]
fn a_contact_move_is_still_refused_at_0_8_m() {
    let touch = content_move("touch");
    assert_ne!(touch.effector, Effector::Aim);
    assert!(touch.reach <= replica::moves::REACH_MOST);
    let r = run_at(&touch, 800_000).expect_err("refused");
    assert_eq!(r.name, "out-of-reach");
    assert_eq!(
        run_at(&touch, 500_000).as_deref(),
        Ok("done"),
        "within an arm it completes"
    );
}

/// #5063's geometry: every distance `d`, the thing argument named (`aimed`, none in a closed container) and seen or
/// not (behind a wall).
struct Afar {
    d: i64,
    aimed: Option<Id>,
    seen: bool,
}

impl Reach for Afar {
    fn distance(&self, _: Id, _: &Effector, _: Option<&Name>, _: Id, _: &Name) -> Option<i64> {
        Some(self.d)
    }
    fn aimed(&self, _: Id, _: &Name) -> Option<Id> {
        self.aimed
    }
    fn seen(&self, _: Id, thing: Id) -> bool {
        self.seen && Some(thing) == self.aimed
    }
}

/// Starts content move `name` at its thing argument through `geo`, then fires it to its end: its words from afar
/// and how it ended, or its refusal.
fn aimed_at(name: &str, geo: &Afar) -> Result<(Option<String>, String), replica::effects::Refusal> {
    let mut mv = content_move(name);
    mv.contact = Name::new(crate::reach::AT_ARG).unwrap();
    let mut w = world();
    let n = w.moves.start(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        geo,
        w.body,
        &mv,
        w.target,
        0,
    )?;
    let afar = w.moves.afar(n).map(str::to_owned);
    let mut how = String::new();
    while let Some(t) = w.due.fire(Micros::MAX) {
        if let Some(Fired::Done(r) | Fired::Cancelled(r)) =
            w.moves.fire(&mut w.c, &mut w.due, &mut w.mint, geo, &t)
        {
            how = r
                .ended
                .map(|e| e.how.as_str().to_owned())
                .unwrap_or_default();
        }
    }
    Ok((afar, how))
}

/// #5063: a look or a point at a thing seen 30 m away, beyond its 20 m reach, is made from afar and done, its words
/// saying so; one behind a wall, one in a closed container and one past sight are refused `out-of-reach`, each saying
/// why (the hidden one without its distance or its name).
#[test]
fn a_look_or_point_at_a_seen_thing_beyond_reach_is_made_from_afar() {
    let thing = Id::new(Scope([0xb2; 16]), 99).unwrap();
    let shown = replica::world_model::show(thing);
    for name in ["look", "point"] {
        let seen = Afar {
            d: 30_000_000,
            aimed: Some(thing),
            seen: true,
        };
        let (afar, how) = aimed_at(name, &seen).expect("accepted");
        println!("{name} at 30 m, seen: {afar:?}, {how}");
        assert_eq!(how, "done", "{name}");
        assert_eq!(
            afar.as_deref(),
            Some(format!("souls:{name}: from afar, 30000 mm to {shown}, reach 20000 mm").as_str())
        );
        let wall = Afar {
            seen: false,
            ..seen
        };
        let r = aimed_at(name, &wall).expect_err("behind a wall");
        println!("{name} at 30 m, behind a wall: {r}");
        assert_eq!(r.name, "out-of-reach");
        assert!(
            r.detail.ends_with(&format!(
                "30000 mm to {shown}, reach 20000 mm, not in sight"
            )),
            "{r}"
        );
        let closed = Afar {
            aimed: None,
            ..seen
        };
        let r = aimed_at(name, &closed).expect_err("in a closed container");
        println!("{name} at 30 m, in a closed container: {r}");
        assert_eq!(r.name, "out-of-reach");
        assert_eq!(
            r.detail,
            format!("souls:{name}: beyond its reach of 20000 mm")
        );
        let past = Afar {
            d: super::SIGHT + 1,
            ..seen
        };
        let r = aimed_at(name, &past).expect_err("past sight");
        println!("{name} past sight: {r}");
        assert!(r.detail.ends_with(", sight 60000 mm"), "{r}");
        // Within its reach, nothing changes: no words from afar.
        let near = Afar {
            d: 10_000_000,
            ..wall
        };
        assert_eq!(
            aimed_at(name, &near).expect("in reach"),
            (None, "done".to_owned())
        );
    }
    // A move that touches is never made from afar.
    let touch = Afar {
        d: 800_000,
        aimed: Some(thing),
        seen: true,
    };
    assert_eq!(
        aimed_at("touch", &touch).expect_err("an arm").name,
        "out-of-reach"
    );
}

/// P4e R3's geometry: every distance within reach, and the side of the body each target lies on.
struct Sided(Option<Side>);

impl Reach for Sided {
    fn distance(&self, _: Id, _: &Effector, _: Option<&Name>, _: Id, _: &Name) -> Option<i64> {
        Some(0)
    }
    fn side(&self, _: Id, _: Id, _: &Name) -> Option<Side> {
        self.0
    }
}

/// The hands content move `name`'s record takes when its target lies on `side`, with `held` held by another skill.
fn hands_of(name: &str, side: Option<Side>, held: Option<&str>) -> Vec<String> {
    let mv = content_move(name);
    let mut w = world();
    if let Some(h) = held {
        let other = SkillShape {
            name: Name::new("test:hold").unwrap(),
            claims: vec![Want::Named(Name::new(h).unwrap())],
            blocks: vec![],
            // a hand another move holds, which a point's own claim on the hands takes over as it starts
            cancelled_by: vec![Class::Manipulator],
        };
        w.c.claim(w.body, &other).expect("another skill holds it");
    }
    let n = w
        .moves
        .start(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &Sided(side),
            w.body,
            &mv,
            w.target,
            0,
        )
        .expect("started");
    w.moves
        .record(n)
        .expect("in progress")
        .limbs
        .iter()
        .map(|l| l.as_str().to_owned())
        .filter(|l| l.starts_with("souls:hand"))
        .collect()
}

/// P4e R3: an aimed move takes the free hand on its target's side, the other when that one is held, and the first
/// free when the side is not known (straight ahead); a move that is not aimed is never changed.
#[test]
fn an_aimed_move_takes_the_free_hand_on_its_targets_side() {
    let (left, right) = ("souls:hand-left", "souls:hand-right");
    assert_eq!(hands_of("point", Some(Side::Right), None), [right]);
    assert_eq!(hands_of("point", Some(Side::Left), None), [left]);
    assert_eq!(
        hands_of("point", Some(Side::Right), Some(right)),
        [left],
        "the right hand held: the left"
    );
    assert_eq!(hands_of("point", None, None), [left], "today's hand");
    assert_eq!(
        hands_of("touch", Some(Side::Right), None),
        hands_of("touch", None, None),
        "not aimed: unchanged"
    );
    assert_eq!(hands_of("touch", Some(Side::Right), None), [left]);
}

/// #5608's geometry: a target on `side`, every hand within reach but `far` (out of reach from it), and the tip of a
/// tool held in `tool`.
struct Filled {
    side: Option<Side>,
    tool: Option<&'static str>,
    far: Option<&'static str>,
}

impl Reach for Filled {
    fn distance(&self, _: Id, _: &Effector, limb: Option<&Name>, _: Id, _: &Name) -> Option<i64> {
        let far = limb.is_some_and(|l| Some(l.as_str()) == self.far);
        Some(if far { super::SIGHT + 1 } else { 0 })
    }
    fn tip(&self, _: Id, limb: &Name) -> Option<Name> {
        (Some(limb.as_str()) == self.tool).then(|| Name::new("test:tip").unwrap())
    }
    fn side(&self, _: Id, _: Id, _: &Name) -> Option<Side> {
        self.side
    }
}

/// The hand content move `name` takes today ([`Moves::start`]) and with the hands `empty` holding nothing
/// ([`Moves::start_with_empty`]), with `carry` held by an activity's skill that a hand's claim does not take.
fn today_and_empty(
    name: &str,
    geo: &Filled,
    carry: Option<&str>,
    empty: &[&str],
) -> (String, String) {
    let mv = match name.strip_prefix("fixture:") {
        Some(n) => moves()
            .into_iter()
            .find(|m| m.name.as_str() == format!("souls:{n}"))
            .expect("a fixture move"),
        None => {
            // Its contact as worldd reads it (`worldd::moves`): a handshake's `hand_right` is `souls:hand-right`.
            let mut mv = content_move(name);
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/moves");
            let text =
                std::fs::read_to_string(dir.join(format!("{name}.json"))).expect("the entry");
            let entry = replica::rules::json::parse(&text).expect("json");
            if let Some(p) = entry
                .get("contact")
                .and_then(replica::rules::json::Value::str)
            {
                mv.contact = Name::new(&format!("souls:{}", p.replace('_', "-"))).unwrap();
            }
            mv
        }
    };
    let empty: Vec<Name> = empty.iter().map(|h| Name::new(h).unwrap()).collect();
    let mut taken = Vec::new();
    for e in [&[][..], &empty[..]] {
        let mut w = world();
        if let Some(h) = carry {
            let carry = SkillShape {
                name: Name::new("test:carry").unwrap(),
                claims: vec![Want::Named(Name::new(h).unwrap())],
                blocks: vec![],
                cancelled_by: vec![],
            };
            w.c.claim(w.body, &carry).expect("the carry holds it");
        }
        let n = match w.moves.start_with_empty(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            geo,
            w.body,
            &mv,
            w.target,
            0,
            e,
        ) {
            Ok(n) => n,
            Err(r) => {
                taken.push(r.name.to_owned());
                continue;
            }
        };
        let hands: Vec<String> = w
            .moves
            .record(n)
            .expect("in progress")
            .limbs
            .iter()
            .map(|l| l.as_str().to_owned())
            .filter(|l| l.starts_with("souls:hand"))
            .collect();
        assert_eq!(hands.len(), 1, "{name}: one hand");
        taken.push(hands[0].replace("souls:hand-", ""));
    }
    (taken[0].clone(), taken[1].clone())
}

/// #7243: a move made with what the hand holds (`uses_held`: a toast) takes the hand that holds a thing, whichever it
/// is, and never an empty one in its place; with both hands empty or both full, the first free, as before. Each row:
/// the move, the hands holding nothing, the hand with none known empty and the hand given them.
#[test]
fn a_move_made_with_what_the_hand_holds_takes_the_holding_hand() {
    const L: &str = "souls:hand-left";
    const R: &str = "souls:hand-right";
    assert!(
        content_move("raise_glass").uses_held,
        "the toast is made with what the hand holds"
    );
    let rows: &[(&str, &[&str], &str, &str)] = &[
        // A thing in the right hand: the right, not the empty left.
        ("raise_glass", &[L], "left", "right"),
        // A thing in the left hand: the left, not the empty right.
        ("raise_glass", &[R], "left", "left"),
        // Empty hands: the first free.
        ("raise_glass", &[L, R], "left", "left"),
        // Both hands full: the first free.
        ("raise_glass", &[], "left", "left"),
        // A move that does not say so is given the empty hand, as before (#5608).
        ("cheer", &[R], "left", "right"),
    ];
    for &(name, empty, today, now) in rows {
        let geo = Filled {
            side: None,
            tool: None,
            far: None,
        };
        let got = today_and_empty(name, &geo, None, empty);
        assert_eq!(
            got,
            (today.to_owned(), now.to_owned()),
            "{name} empty {empty:?}"
        );
    }
}

/// #5608: a one-hand move that reaches with its hand or aims it takes an empty hand when the hand it gets today holds
/// something; with none empty and free, or when it uses what its hand holds (a held point, a tool's tip), or when the
/// empty hand cannot reach, the hand it gets today. Each row: the move, the target's side, the hand a tool is in, the
/// hand out of reach, the hand a carry holds, the hands holding nothing (as B4's `free_hands` gives them: a two-handed
/// thing in one hand leaves none), today's hand and the hand now.
#[test]
fn a_one_hand_move_takes_an_empty_hand_when_there_is_one() {
    const L: &str = "souls:hand-left";
    const R: &str = "souls:hand-right";
    type Row = (
        &'static str,
        Option<Side>,
        Option<&'static str>,
        Option<&'static str>,
        Option<&'static str>,
        &'static [&'static str],
        &'static str,
        &'static str,
    );
    let rows: &[Row] = &[
        // Both hands empty: unchanged.
        ("wave", None, None, None, None, &[L, R], "left", "left"),
        (
            "point",
            Some(Side::Right),
            None,
            None,
            None,
            &[L, R],
            "right",
            "right",
        ),
        ("press", None, None, None, None, &[L, R], "left", "left"),
        // A thing in the left hand: the right.
        ("wave", None, None, None, None, &[R], "left", "right"),
        ("point", None, None, None, None, &[R], "left", "right"),
        (
            "point",
            Some(Side::Left),
            None,
            None,
            None,
            &[R],
            "left",
            "right",
        ),
        (
            "point",
            Some(Side::Right),
            None,
            None,
            None,
            &[R],
            "right",
            "right",
        ),
        ("press", None, None, None, None, &[R], "left", "right"),
        ("touch", None, None, None, None, &[R], "left", "right"),
        ("dance", None, None, None, None, &[R], "left", "right"),
        ("tell_story", None, None, None, None, &[R], "left", "right"),
        // A thing in the right hand: the left, as today, and an aim to the right takes the left.
        ("wave", None, None, None, None, &[L], "left", "left"),
        ("press", None, None, None, None, &[L], "left", "left"),
        (
            "wave",
            Some(Side::Right),
            None,
            None,
            None,
            &[L],
            "right",
            "left",
        ),
        (
            "point",
            Some(Side::Right),
            None,
            None,
            None,
            &[L],
            "right",
            "left",
        ),
        // Both hands full, or a two-handed thing: unchanged.
        ("wave", None, None, None, None, &[], "left", "left"),
        (
            "point",
            Some(Side::Right),
            None,
            None,
            None,
            &[],
            "right",
            "right",
        ),
        ("press", None, None, None, None, &[], "left", "left"),
        // A held point or a held tool's tip uses what the hand holds: unchanged. (A content move at a held point,
        // `consume`, is `hand` here; the form that starts it at a thing the body holds gives no empty hands.)
        ("fixture:pour", None, None, None, None, &[R], "left", "left"),
        ("press", None, Some(L), None, None, &[R], "left", "left"),
        // The empty hand cannot reach: today's hand, accepted as today.
        ("press", None, None, Some(R), None, &[R], "left", "left"),
        // A carry holds the empty hand (its load is not in the hand): it keeps it, and the move is refused as today.
        (
            "wave",
            None,
            None,
            None,
            Some(R),
            &[R],
            "resource-blocked",
            "resource-blocked",
        ),
        (
            "press",
            None,
            None,
            None,
            Some(L),
            &[L],
            "resource-blocked",
            "resource-blocked",
        ),
    ];
    for &(name, side, tool, far, carry, empty, today, now) in rows {
        let geo = Filled { side, tool, far };
        let got = today_and_empty(name, &geo, carry, empty);
        assert_eq!(
            got,
            (today.to_owned(), now.to_owned()),
            "{name} side {side:?} tool {tool:?} far {far:?} carry {carry:?} empty {empty:?}"
        );
    }
}

/// #5608 follow-up: a one-hand move that is not aimed takes the hand its content names as its contact (a handshake
/// and a high five reach the other's `hand_right`) when it is empty, else the other empty hand; a move whose content
/// names no hand (a hug's `chest`, a press's surface) takes the first free, as before. Each row: the move, the hands
/// holding nothing, the hand with none known empty ([`Moves::start`], the first free as before #5608) and the hand
/// given them.
#[test]
fn an_unaimed_move_takes_the_hand_its_content_declares() {
    const L: &str = "souls:hand-left";
    const R: &str = "souls:hand-right";
    let rows: &[(&str, &[&str], &str, &str)] = &[
        // Both hands free: the declared right.
        ("handshake", &[L, R], "left", "right"),
        ("high_five", &[L, R], "left", "right"),
        // A thing in the right hand: the empty left.
        ("handshake", &[L], "left", "left"),
        ("high_five", &[L], "left", "left"),
        // A thing in the left hand: the declared right.
        ("handshake", &[R], "left", "right"),
        // Both hands full: the first free, as before.
        ("handshake", &[], "left", "left"),
        // No hand declared: unchanged.
        ("hug", &[L, R], "left", "left"),
        ("hug", &[R], "left", "right"),
        ("press", &[L, R], "left", "left"),
    ];
    for &(name, empty, today, now) in rows {
        let geo = Filled {
            side: None,
            tool: None,
            far: None,
        };
        let got = today_and_empty(name, &geo, None, empty);
        assert_eq!(
            got,
            (today.to_owned(), now.to_owned()),
            "{name} empty {empty:?}"
        );
    }
}

/// #8187's geometry: the body stands at `at` on the plan and the point it moves at is at `point` (both µm); a place
/// to stand within reach of the point is the one `stand` names, or none.
struct Standing {
    at: std::cell::Cell<[i64; 2]>,
    point: [i64; 2],
    stand: Option<[i64; 2]>,
    /// How many times a place was asked for.
    asked: std::cell::Cell<u32>,
}

impl Reach for Standing {
    fn distance(&self, _: Id, _: &Effector, _: Option<&Name>, _: Id, _: &Name) -> Option<i64> {
        let [a, p] = [self.at.get(), self.point];
        Some(((a[0] - p[0]).pow(2) + (a[1] - p[1]).pow(2)).isqrt())
    }

    fn stand_within(&self, _: Id, _: Id, _: &Name, _: i64) -> Option<[i64; 2]> {
        self.asked.set(self.asked.get() + 1);
        self.stand
    }
}

/// #8187 (Eden's every-act sweep, 13 Dec): after a walk to a thing that ends far from the point its act's move is
/// made at (a garden bed's soil 188 m off, a narrowboat's hatch 0.94 m off), the move is refused `out-of-reach` naming
/// a place to stand within reach, on the open ground's plan; from that place the same move is done. With no place
/// known, the words are as before.
#[test]
fn i8187_a_move_out_of_reach_names_a_place_to_stand_and_is_done_from_there() {
    let press = content_move("press");
    let geo = Standing {
        at: std::cell::Cell::new([0, 0]),
        point: [3_000_000, -940_000],
        stand: Some([2_600_000, -700_000]),
        asked: std::cell::Cell::new(0),
    };
    let start = |w: &mut World, geo: &Standing| {
        w.moves.start(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            geo,
            w.body,
            &press,
            w.target,
            0,
        )
    };
    let mut w = world();
    let r = start(&mut w, &geo).expect_err("out of reach");
    assert_eq!(r.name, "out-of-reach");
    assert!(
        r.detail.ends_with("; next: stand at (2600, -700) mm"),
        "{}",
        r.detail
    );
    assert_eq!(geo.asked.get(), 1, "a place asked for once");
    // From the place it names, the move is done.
    let [x, z] = geo.stand.expect("a place");
    geo.at.set([x, z]);
    let n = start(&mut w, &geo).expect("within reach from the place named");
    let mut how = None;
    while let Some(t) = w.due.fire(Micros::MAX) {
        if let Some(Fired::Done(r) | Fired::Cancelled(r)) =
            w.moves.fire(&mut w.c, &mut w.due, &mut w.mint, &geo, &t)
        {
            how = r.ended.map(|e| e.how.as_str().to_owned());
        }
    }
    assert!(w.moves.record(n).is_none());
    assert_eq!(how.as_deref(), Some("done"));
    // No place known: no place named.
    let none = Standing {
        at: std::cell::Cell::new([0, 0]),
        point: [3_000_000, 0],
        stand: None,
        asked: std::cell::Cell::new(0),
    };
    let r = start(&mut world(), &none).expect_err("out of reach");
    assert!(!r.detail.contains("next:"), "{}", r.detail);
    // An aimed move past its reach (a look 25 m off) names no place, and none is asked for: a place to stand is a
    // hand's or a foot's, and its search is not run for a gesture.
    let look = content_move("look");
    let far = Standing {
        at: std::cell::Cell::new([0, 0]),
        point: [25_000_000, 0],
        stand: Some([5_000_000, 0]),
        asked: std::cell::Cell::new(0),
    };
    let mut w = world();
    let r = w
        .moves
        .start(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &far,
            w.body,
            &look,
            w.target,
            0,
        )
        .expect_err("past sight");
    println!("#8187 a look 25 m off: {}: {}", r.name, r.detail);
    assert_eq!(r.name, "out-of-reach");
    assert!(!r.detail.contains("next:"), "{}", r.detail);
    assert_eq!(far.asked.get(), 0, "no place asked for");
}

/// #8187's geometry with no place to stand and a reason why ([`Reach::no_stand`]).
struct NoPlace(Standing, Option<NoStand>);

impl Reach for NoPlace {
    fn distance(&self, b: Id, e: &Effector, l: Option<&Name>, t: Id, p: &Name) -> Option<i64> {
        self.0.distance(b, e, l, t, p)
    }

    fn stand_within(&self, b: Id, t: Id, p: &Name, r: i64) -> Option<[i64; 2]> {
        self.0.stand_within(b, t, p, r)
    }

    fn no_stand(&self, _: Id, _: Id, _: &Name, _: i64) -> Option<NoStand> {
        self.1
    }
}

/// #8530 (Eden's second every-act sweep, 15 Dec): a move out of reach that names no place to stand says why. No place
/// a body may stand within reach of the point (a narrowboat's hatch over the water) is refused `no-place-to-stand`,
/// the name the world's start gives a walk point no body reaches; a body in a slot is told to rise first; a nearest
/// place not joined on foot to the body is said to be so. Not known: the words are as before.
#[test]
fn i8530_a_move_out_of_reach_with_no_place_to_stand_says_why() {
    let press = content_move("press");
    let refusal = |why: Option<NoStand>| {
        let geo = NoPlace(
            Standing {
                at: std::cell::Cell::new([0, 0]),
                point: [3_000_000, 0],
                stand: None,
                asked: std::cell::Cell::new(0),
            },
            why,
        );
        let mut w = world();
        w.moves
            .start(
                &mut w.c,
                &mut w.due,
                &mut w.mint,
                &geo,
                w.body,
                &press,
                w.target,
                0,
            )
            .expect_err("out of reach")
    };
    let r = refusal(Some(NoStand::NoPlace));
    assert_eq!(r.name, NO_PLACE_TO_STAND);
    assert!(
        r.detail
            .ends_with("; no place a body may stand is within reach of it"),
        "{}",
        r.detail
    );
    let r = refusal(Some(NoStand::InSlot));
    assert_eq!(r.name, "out-of-reach");
    assert!(
        r.detail.ends_with("; next: rise, then ask again"),
        "{}",
        r.detail
    );
    let r = refusal(Some(NoStand::NotJoined));
    assert_eq!(r.name, "out-of-reach");
    assert!(
        r.detail.ends_with(
            "; the nearest place within reach of it is not joined on foot to where it stands"
        ),
        "{}",
        r.detail
    );
    let r = refusal(None);
    assert_eq!(r.name, "out-of-reach");
    assert!(r.detail.ends_with("reach 600 mm"), "{}", r.detail);
}

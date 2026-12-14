//! 0.135 E14b: a slot of another thing through the gateway. A served hall world: the hall's lecture
//! (`content/kinds/hall/lecture.json`) and Eden's gathering lecture (`content/kinds/gathering/lecture.json`) stand
//! between two benches (`content/kinds/seating/bench.json`) set the same distance from them, each bench's two seats
//! registered as the world's places. A Soul attends the hall's lecture on a bench seat it names as `[bench id, slot
//! number]` and gets a receipt. Its cancel before the sit's contact is answered `act.stopped` and it ends free,
//! standing, its seat free; after the contact it is answered `act.stopped-still-seated`, seated and listening until
//! it leaves; a listener who rises instead stays in the audience while it stands near (#7943: the listener's places
//! are `here`, within 12 m), and leaves it once it walks off beyond that. The gathering lecture's `attend` selects its seat
//! from the free slots `in` its `parent`, never a private one: a Soul nearer one bench is given that bench's nearest
//! free seat; one standing as near both is refused `arg-ambiguous`, by name. A private bench, another Soul's body and
//! an undeclared slot are refused by name.
use super::*;

const HALL_LECTURE: &str = "eden:hall_lecture";
const LECTURE: &str = "eden:lecture";
const BENCH: &str = "eden:bench";
const TENT: &str = "eden:tent";
const BED: &str = "eden:bed";
const CARD_GAME: &str = "eden:card_game";
const POOL: &str = "eden:pool_table";
const PETANQUE: &str = "eden:petanque_piste";
const DANCE_FLOOR: &str = "eden:dance_floor";
const PIANO: &str = "eden:piano";
const AUDIENCE: &str = "eden:hall_audience_floor";
const QUEUE: &str = "test:queue";
/// #6485: the form-rules cases' story circle, a turn passed round its members (no seats, no steps).
const CIRCLE_OF_TURNS: &str = "test:story_circle";
/// #7911: a notice whose `end` ends what is held where it stands (`entry_end.rs`).
const NOTICE: &str = "test:timed_notice";
/// #7911: a post held by a keeper, whose letting go is refused while it is shut (`entry_end.rs`).
const HELD_POST: &str = "test:held_post";
/// Every kind of the hall world's furniture.
const KINDS: [&str; 15] = [
    HALL_LECTURE,
    LECTURE,
    BENCH,
    TENT,
    BED,
    CARD_GAME,
    POOL,
    PETANQUE,
    DANCE_FLOOR,
    PIANO,
    AUDIENCE,
    QUEUE,
    CIRCLE_OF_TURNS,
    NOTICE,
    HELD_POST,
];

/// #6774: the hall's audience floor (40 standing places in rows of eight facing its stage) 12 m west and 6 m south of
/// the first walker, and a line of five (a queue, its head toward +z) 6 m west and 8 m north of it: each walker comes
/// to them from behind, nearest their back places.
fn audience_floor() -> Id {
    id(52)
}
fn audience_floor_at() -> Vec3 {
    Vec3::new(at1().x - 12_000_000, 0, at1().z - 6_000_000)
}
fn queue() -> Id {
    id(53)
}
fn queue_at() -> Vec3 {
    Vec3::new(at1().x - 6_000_000, 0, at1().z + 8_000_000)
}

/// A line of five, a body's step apart from its head, taken by `join_the_line`: an arrangement that is not the hall's.
const QUEUE_ENTRY: &str = r#"{
  "format": "souls-entry/1",
  "kind": "test:queue",
  "owner": "thing",
  "links": { "waiting": { "n": 1, "from": "body", "most": 5, "audience": { "rule": "everyone" } } },
  "points": { "head": { "role": "stand", "at_mm": [0, 0, 2000], "yaw_mdeg": 0 } },
  "slots": {
    "in_line": {
      "admits": "body",
      "most": 5,
      "at_mm": [0, 0, 2000],
      "arrange": { "shape": "line", "apart_mm": 800 },
      "stand": "head"
    }
  },
  "geometry": { "bounds_mm": [1200, 200, 4800] },
  "roles": { "waiting": { "need": "optional", "places": { "in": "this", "slots": ["in_line"] } } },
  "forms": {
    "join_the_line": {
      "who": "anyone",
      "starts": "act",
      "needs": [{ "need": "unlinked", "link": "waiting", "end": "actor" }, { "need": "slot_free", "slot": "in_line" }],
      "steps": [{ "step": "walk_to", "point": "in_line" }],
      "effects": [
        { "change": "link", "link": "waiting", "from": "actor", "event": "joined_the_line" },
        { "change": "reparent", "what": "actor", "into": "in_line", "event": "stood_in_line" }
      ]
    }
  }
}"#;

/// Eden's dance floor 10 m south of the first walker, away from the benches, the tables and the lectures: its
/// `join_the_dance` hands a Soul into one of the `on_the_floor` places (slot 2) and links it `dancer`.
fn dance_floor() -> Id {
    id(50)
}
fn dance_floor_at() -> Vec3 {
    Vec3::new(at1().x, 0, at1().z - 10_000_000)
}

/// #6608: Eden's piano 5 m east and 5 m south of the first walker, away from the rest: its `play` sits a Soul on its
/// own `bench` (slot 1, 475 mm up, 650 mm behind it, stood 450 mm further back), links it `player` and sets `music`.
fn piano() -> Id {
    id(51)
}
fn piano_at() -> Vec3 {
    Vec3::new(at1().x + 5_000_000, 0, at1().z - 5_000_000)
}
/// The piano's `music` field (its entry's state).
const MUSIC: u64 = 28;

/// #6485: a story circle 4 m north of the first walker, away from the rest: its members take turns telling.
fn circle_of_turns() -> Id {
    id(56)
}
fn circle_of_turns_at() -> Vec3 {
    Vec3::new(at1().x, 0, at1().z + 4_000_000)
}

/// #5774 review: a pool table 4 m south of the second walker, its `side` nearest it, and a pétanque piste whose
/// circle (one slot of six places) is 4.5 m north-west of the first walker.
fn pool() -> Id {
    id(48)
}
fn pool_at() -> Vec3 {
    Vec3::new(at2().x, 0, at2().z - 4_000_000)
}
fn piste() -> Id {
    id(49)
}
fn circle_at() -> Vec3 {
    Vec3::new(at1().x - 4_000_000, 0, at1().z + 4_500_000)
}
fn piste_at() -> Vec3 {
    Vec3::new(circle_at().x, 0, circle_at().z + 5_400_000)
}
/// A standing slot's place as the entries have them (the hall lecture's `lectern`, the card game's `at_the_deck`):
/// slot 1, on the floor, stood on its own point (each slot's `stand` point is where the slot is).
const STANDING: &str = "{1: 1, 2: 0, 3: [0, 0]}";

/// #5774: a card game 3 m east of the first walker, away from the lectures and the benches: its `take_the_deck` form
/// hands a Soul into its standing slot and links it `dealer`.
fn card_game() -> Id {
    id(47)
}
fn card_game_at() -> Vec3 {
    Vec3::new(at1().x + 3_000_000, 0, at1().z)
}
/// The standing slots' points, each its own stand point: the lectern 520 mm and the deck 1600 mm south of their things.
fn lectern_at() -> Vec3 {
    Vec3::new(lectures_at().x, 0, lectures_at().z - 520_000)
}
fn deck_at() -> Vec3 {
    Vec3::new(card_game_at().x, 0, card_game_at().z - 1_600_000)
}
/// The gathering lecture's `running` field (its entry's state).
const RUNNING: u64 = 28;
/// The tent's `open` field.
const OPEN: u64 = 28;

/// #5759: an open tent 3 m west of the second walker, further from the lectures than any bench: its `sleep` form lays
/// a Soul in the tent's own slot and links it `sleeper`.
fn tent() -> Id {
    id(46)
}
fn tent_at() -> Vec3 {
    Vec3::new(at2().x - 3_000_000, 0, at2().z)
}
/// #7193: a double bed 4 m west of the tent, its two sides (slots 1 and 2, `left` and `right`) each lain in from its
/// own side.
fn bed() -> Id {
    id(57)
}
fn bed_at() -> Vec3 {
    Vec3::new(tent_at().x - 4_000_000, 0, tent_at().z)
}
/// The bed's `covers` field (its entry's state).
const COVERS: u64 = 28;

fn hall_lecture() -> Id {
    id(40)
}
fn lecture() -> Id {
    id(41)
}
/// The bench west of the lectures and the one east, mirrored about them.
fn west_bench() -> Id {
    id(42)
}
fn east_bench() -> Id {
    id(43)
}
/// A bench private to the second walker's Soul, 6 m south of the first walker: further from the lectures than
/// either other bench, so never the one they pick.
fn private_bench() -> Id {
    id(44)
}
fn private_at() -> Vec3 {
    south(6_000_000)
}
/// A bench private to a third Soul, 1 m behind the lectures: nearer them than any other, so the gathering lecture's
/// pick passes over it only because it is private.
fn near_private_bench() -> Id {
    id(45)
}
fn near_private_at() -> Vec3 {
    Vec3::new(lectures_at().x, 0, lectures_at().z + 1_000_000)
}
/// Both lectures 5 m north of the first walker, each bench 1.5 m west or east of them and 2 m nearer the walkers.
fn lectures_at() -> Vec3 {
    Vec3::new(at1().x, 0, at1().z + 5_000_000)
}
fn bench_at(east: bool) -> Vec3 {
    let dx = if east { 1_500_000 } else { -1_500_000 };
    Vec3::new(at1().x + dx, 0, at1().z + 3_000_000)
}

fn pinned(kind: &str) -> String {
    let n = match kind {
        HALL_LECTURE => 0x40,
        LECTURE => 0x41,
        TENT => 0x43,
        CARD_GAME => 0x44,
        POOL => 0x45,
        PETANQUE => 0x46,
        DANCE_FLOOR => 0x47,
        PIANO => 0x48,
        AUDIENCE => 0x49,
        QUEUE => 0x4a,
        CIRCLE_OF_TURNS => 0x4b,
        BED => 0x4c,
        NOTICE => 0x4d,
        HELD_POST => 0x4e,
        _ => 0x42,
    };
    full(kind, n)
}

fn entry(kind: &str) -> Json {
    if kind == CIRCLE_OF_TURNS {
        // The form-rules cases' story circle, read as data from this checkout (as the who-may tests read the cases).
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("packages/form-rules/cases/kinds/test/story_circle.json");
        return parse(&std::fs::read_to_string(&path).expect("the cases' story circle")).unwrap();
    }
    parse(match kind {
        HALL_LECTURE => include_str!("../../../../../content/kinds/hall/lecture.json"),
        LECTURE => include_str!("../../../../../content/kinds/gathering/lecture.json"),
        TENT => include_str!("../../../../../content/kinds/containers/tent.json"),
        BED => include_str!("../../../../../content/kinds/rest/bed.json"),
        CARD_GAME => include_str!("../../../../../content/kinds/games/card_game.json"),
        POOL => include_str!("../../../../../content/kinds/play/pool_table.json"),
        // #6490: a thing of one standing slot of six bodies, the piste's entry before it had two sides (its live entry
        // has one-body places now); this test is about a slot of several bodies across a restart, not about pétanque.
        PETANQUE => include_str!("one_slot_of_six.json"),
        DANCE_FLOOR => include_str!("../../../../../content/kinds/together/dance_floor.json"),
        PIANO => include_str!("../../../../../content/kinds/rest/piano.json"),
        AUDIENCE => include_str!("../../../../../content/kinds/hall/audience_floor.json"),
        QUEUE => QUEUE_ENTRY,
        NOTICE => entry_end::NOTICE_ENTRY,
        HELD_POST => entry_end::HELD_POST_ENTRY,
        _ => include_str!("../../../../../content/kinds/seating/bench.json"),
    })
    .unwrap()
}

/// Where `section`'s `name` (a slot or a point) of `kind`'s entry lies off its thing (`at_mm`, as µm, the thing
/// unturned), and the entry's record of it.
fn at_of(kind: &str, section: &str, name: &str) -> (Vec3, Json) {
    at_of_as(kind, false, section, name)
}

/// The entry `kind` is loaded by: with `hall`, Eden's dance hall's (`content/kinds/together/dance_hall.json`) for the
/// dance floor, the same forms and roles at a hall's size (#7973).
fn entry_as(kind: &str, hall: bool) -> Json {
    if hall && kind == DANCE_FLOOR {
        return parse(include_str!(
            "../../../../../content/kinds/together/dance_hall.json"
        ))
        .unwrap();
    }
    entry(kind)
}

/// [`at_of`] in the entry [`entry_as`] gives.
fn at_of_as(kind: &str, hall: bool, section: &str, name: &str) -> (Vec3, Json) {
    let it = entry_as(kind, hall)
        .get(section)
        .and_then(|s| s.get(name))
        .cloned()
        .unwrap();
    let mm: Vec<i64> = it
        .get("at_mm")
        .and_then(Json::arr)
        .unwrap()
        .iter()
        .map(|n| match n {
            Json::Int(n) => *n as i64 * 1000,
            _ => panic!("{kind} {name}: a whole number of mm"),
        })
        .collect();
    (Vec3::new(mm[0], mm[1], mm[2]), it)
}

/// Slot `slot` of `kind`'s entry as a served world registers it: where it lies off its thing (µm) and its stand point
/// off the slot (`[x, z]`, mm), both read from the entry.
fn slot_of(kind: &str, slot: &str) -> (Vec3, String) {
    let (at, it) = at_of(kind, "slots", slot);
    let (to, _) = at_of(kind, "points", it.get("stand").and_then(Json::str).unwrap());
    (
        at,
        format!("[{}, {}]", (to.x - at.x) / 1000, (to.z - at.z) / 1000),
    )
}

/// #7973: a notice (a solid sign 0.6 m square and 1.5 m tall, as a god's event posted with no point stands at its
/// room's origin) standing on the dance floor's first place, where a dancer is handed in: every way off its place
/// crosses it.
fn floor_notice() -> Id {
    id(77)
}

/// The furniture: (node, kind, where, fields); with `notice`, [`floor_notice`] too, solid when `Some(true)` (a world
/// started again with it solid reads the same log: the same things, so the same sequence).
fn furniture_with(notice: Option<bool>) -> Vec<(Id, &'static str, Vec3, BTreeMap<u64, Value>)> {
    let mut all = furniture();
    if let Some(solid) = notice {
        let int = |n: i64| {
            u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
        };
        let row = Value::Array([0, 0, 300, 300, 0, 0, 1_500].map(int).to_vec());
        let fields = if solid {
            BTreeMap::from([(sim::ground::scene::F_SOLIDS, Value::Array(vec![row]))])
        } else {
            BTreeMap::new()
        };
        all.push((floor_notice(), NOTICE, dance_floor_at(), fields));
    }
    all
}

/// The furniture: (node, kind, where, fields).
fn furniture() -> Vec<(Id, &'static str, Vec3, BTreeMap<u64, Value>)> {
    vec![
        (hall_lecture(), HALL_LECTURE, lectures_at(), BTreeMap::new()),
        (
            lecture(),
            LECTURE,
            lectures_at(),
            BTreeMap::from([(RUNNING, Value::Uint(1))]),
        ),
        (west_bench(), BENCH, bench_at(false), BTreeMap::new()),
        (east_bench(), BENCH, bench_at(true), BTreeMap::new()),
        (
            private_bench(),
            BENCH,
            private_at(),
            BTreeMap::from([
                (replica::who_may::F_OWNER, w2().to_value()),
                (replica::who_may::F_ACCESS, Value::Uint(2)),
            ]),
        ),
        (
            near_private_bench(),
            BENCH,
            near_private_at(),
            BTreeMap::from([
                (replica::who_may::F_OWNER, id(99).to_value()),
                (replica::who_may::F_ACCESS, Value::Uint(2)),
            ]),
        ),
        (
            tent(),
            TENT,
            tent_at(),
            BTreeMap::from([(OPEN, Value::Uint(1))]),
        ),
        (card_game(), CARD_GAME, card_game_at(), BTreeMap::new()),
        (bed(), BED, bed_at(), BTreeMap::new()),
        (pool(), POOL, pool_at(), BTreeMap::new()),
        (piste(), PETANQUE, piste_at(), BTreeMap::new()),
        (
            dance_floor(),
            DANCE_FLOOR,
            dance_floor_at(),
            BTreeMap::new(),
        ),
        (piano(), PIANO, piano_at(), BTreeMap::new()),
        (
            audience_floor(),
            AUDIENCE,
            audience_floor_at(),
            BTreeMap::new(),
        ),
        (queue(), QUEUE, queue_at(), BTreeMap::new()),
        (
            circle_of_turns(),
            CIRCLE_OF_TURNS,
            circle_of_turns_at(),
            BTreeMap::new(),
        ),
        (
            entry_end::notice(),
            NOTICE,
            entry_end::notice_at(),
            BTreeMap::new(),
        ),
        (
            entry_end::held_post(),
            HELD_POST,
            entry_end::held_post_at(),
            BTreeMap::new(),
        ),
        (
            entry_end::post_notice(),
            NOTICE,
            entry_end::post_notice_at(),
            BTreeMap::new(),
        ),
        (
            entry_end::ground_notice(),
            NOTICE,
            entry_end::ground_notice_at(),
            BTreeMap::new(),
        ),
    ]
}

/// The header with the furniture's kinds pinned too.
fn hall_header(old: &Replica) -> Header {
    let mut hv = match decode(old.header().stored()).unwrap().value {
        Value::Map(m) => m,
        _ => unreachable!(),
    };
    let Some(Value::Array(kinds)) = hv.get_mut(&6) else {
        unreachable!()
    };
    for kind in KINDS {
        kinds.push(Value::Text(name(&pinned(kind))));
    }
    Header::read(&encode(&Value::Map(hv)).unwrap()).unwrap()
}

/// The furniture's creates, numbered from `next`, as one part under `header`.
fn furniture_part(header: &Header, next: u64, zone: Id, notice: Option<bool>) -> Part {
    // #8306: the floor notice is tied to the dance floor by its `place` link; with no end set, it ends nothing.
    let extra = notice.map(|_| (id(78), "test:place", [floor_notice(), dance_floor()]));
    made_part_with(header, next, zone, furniture_with(notice), true, extra)
}

/// The creates of `things` (node, kind, where, fields), numbered from `next`, and the entry-end links when `links`, as
/// one part under `header`.
fn made_part(
    header: &Header,
    next: u64,
    zone: Id,
    things: Vec<(Id, &'static str, Vec3, BTreeMap<u64, Value>)>,
    links: bool,
) -> Part {
    made_part_with(header, next, zone, things, links, None)
}

/// [`made_part`], with `extra` one more link after the entry-end links.
fn made_part_with(
    header: &Header,
    next: u64,
    zone: Id,
    things: Vec<(Id, &'static str, Vec3, BTreeMap<u64, Value>)>,
    links: bool,
    extra: Option<(Id, &'static str, [Id; 2])>,
) -> Part {
    let made = things.len() as u64;
    let links = (if links {
        entry_end::links()
    } else {
        Vec::new()
    })
    .into_iter()
    .chain(extra)
    .enumerate()
    .map(|(k, (link, ty, ends))| {
        Effect {
            envelope: Envelope {
                sequence: next + made + k as u64,
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: ends[0],
            },
            body: Body::Changes(vec![ChangeRec {
                change: Change::Link {
                    link,
                    ty: name(ty),
                    ends,
                    owner: replica::world_model::End::First,
                    audience: Audience::Everyone,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        }
        .to_value()
    });
    let effects = things
        .into_iter()
        .enumerate()
        .map(|(k, (node, kind, position, fields))| {
            Effect {
                envelope: Envelope {
                    sequence: next + k as u64,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: zone,
                },
                body: Body::Changes(vec![ChangeRec {
                    change: Change::Create {
                        node,
                        kind: name(&pinned(kind)),
                        pose: Pose {
                            frame: Frame {
                                node: zone,
                                slot: None,
                            },
                            position,
                            orientation: Quat::IDENTITY,
                            support: Support::Surface {
                                surface: zone,
                                height: 0,
                            },
                        },
                        audience: Audience::Everyone,
                        fields,
                    },
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            }
            .to_value()
        })
        .chain(links)
        .collect::<Vec<_>>();
    Part::read(
        &encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(effects)),
        ])))
        .unwrap(),
    )
    .unwrap()
}

/// The two walkers on the town with the furniture in it, and each bench's seats as places: `left` (slot 1) and
/// `right` (slot 2) 465 mm up and 400 mm either side of its middle, each stood at 554 mm in front of it.
fn hall_bodies(
    standing: bool,
    notice: Option<bool>,
    hall: bool,
) -> Result<Bodies, replica::effects::Refusal> {
    let (mut base, ground) = town();
    let header = hall_header(&world());
    let part = furniture_part(&header, base.tree.next(), ground, notice);
    base.tree.apply(&header, &part)?;
    base.doors.header = header;
    base.doors.next = base.tree.next();
    let mut town =
        Town::new(base.tree, ground, base.doors).expect("the town with the hall's furniture");
    // #6774: the arranged places as a served world registers them from their entries (`worldd::places::register`).
    let (arranged, ..) = worldd::places::register(
        &mut town,
        &[
            (AUDIENCE.to_owned(), entry(AUDIENCE)),
            (QUEUE.to_owned(), entry(QUEUE)),
        ],
    );
    let planner = town.copy().expect("an independent planner town");
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let p1 = town.surfaces[&ground].place(w1(), frame, at1(), Quat::IDENTITY)?;
    let p2 = town.surfaces[&ground].place(w2(), frame, at2(), Quat::IDENTITY)?;
    let mut b = Bodies::with_planner(town, planner, 50_000)?;
    b.add_body(humanoid(), p1)?;
    b.add_body(humanoid(), p2)?;
    for (bench, at) in [
        (west_bench(), bench_at(false)),
        (east_bench(), bench_at(true)),
        (private_bench(), private_at()),
        (near_private_bench(), near_private_at()),
    ] {
        for (slot, dx) in [(1, -400_000), (2, 400_000)] {
            let place = replica::moves::Place::from_value(
                &decode(&replica::effects::fixture_bytes(&format!(
                    "{{1: {slot}, 2: 465, 3: [0, 554]}}"
                ))?)
                .unwrap()
                .value,
            )?;
            b.add_place(sim::slots::PlaceAt {
                thing: bench,
                place,
                point: Vec3::new(at.x + dx, 465_000, at.z + 20_000),
                facing: Quat::IDENTITY,
                floor: ground,
                more: Vec::new(),
                turns: Vec::new(),
            })?;
        }
    }
    // The tent's `sleep` slot (slot 1), a place as a bench seat's.
    let place = replica::moves::Place::from_value(
        &decode(&replica::effects::fixture_bytes(
            "{1: 1, 2: 465, 3: [0, 554]}",
        )?)
        .unwrap()
        .value,
    )?;
    let at = tent_at();
    b.add_place(sim::slots::PlaceAt {
        thing: tent(),
        place,
        point: Vec3::new(at.x, 465_000, at.z - 300_000),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    })?;
    // #7193: the bed's two sides, each a place to lie, its stand point 675 mm out to its own side.
    let at = bed_at();
    for (slot, dx) in [(1, -360_000), (2, 360_000)] {
        let stand = if dx < 0 { -675 } else { 675 };
        let place = replica::moves::Place::from_value(
            &decode(&replica::effects::fixture_bytes(&format!(
                "{{1: {slot}, 2: 500, 3: [{stand}, 0]}}"
            ))?)
            .unwrap()
            .value,
        )?;
        b.add_place(sim::slots::PlaceAt {
            thing: bed(),
            place,
            point: Vec3::new(at.x + dx, 500_000, at.z - 100_000),
            facing: Quat::IDENTITY,
            floor: ground,
            more: Vec::new(),
            turns: Vec::new(),
        })?;
    }
    // #6608: the piano's `bench`, slot 1, a seat as a bench's.
    let place = replica::moves::Place::from_value(
        &decode(&replica::effects::fixture_bytes(
            "{1: 1, 2: 475, 3: [0, 450]}",
        )?)
        .unwrap()
        .value,
    )?;
    let at = piano_at();
    b.add_place(sim::slots::PlaceAt {
        thing: piano(),
        place,
        point: Vec3::new(at.x, 475_000, at.z + 650_000),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    })?;
    // #5774: the standing slots, only where a test takes them (the gathering lecture's pick of the nearest free seat
    // in its parent is left as the other tests have it): the hall lecture's `lectern` 520 mm and the card game's
    // `at_the_deck` 1600 mm on the walkers' side of their things, as the entries place them.
    if standing {
        for (thing, point) in [(hall_lecture(), lectern_at()), (card_game(), deck_at())] {
            let place = replica::moves::Place::from_value(
                &decode(&replica::effects::fixture_bytes(STANDING)?)
                    .unwrap()
                    .value,
            )?;
            b.add_place(sim::slots::PlaceAt {
                thing,
                place,
                point,
                facing: Quat::IDENTITY,
                floor: ground,
                more: Vec::new(),
                turns: Vec::new(),
            })?;
        }
        // The pool table's `break_end` (slot 1) and `side` (slot 2), where the entry puts them, each stood off its
        // slot as the entry has it, and the piste's `circle`, six places a body's clearance apart along its width.
        let (p, c) = (pool_at(), circle_at());
        let at = |d: Vec3| Vec3::new(p.x + d.x, p.y + d.y, p.z + d.z);
        let ((end, end_stand), (side, side_stand)) =
            (slot_of(POOL, "break_end"), slot_of(POOL, "side"));
        let circle = [
            Vec3::new(700_000, 0, 0),
            Vec3::new(-700_000, 0, 0),
            Vec3::new(1_400_000, 0, 0),
            Vec3::new(-1_400_000, 0, 0),
            Vec3::new(0, 0, 700_000),
        ];
        for (thing, slot, stand, point, more) in [
            (pool(), 1, end_stand, at(end), Vec::new()),
            (pool(), 2, side_stand, at(side), Vec::new()),
            (piste(), 1, "[0, 400]".to_owned(), c, circle.to_vec()),
            // The dance floor's `on_the_floor` (its second slot), stood on its own point, and four more places 900 mm
            // apart round it.
            (
                dance_floor(),
                2,
                "[0, 0]".to_owned(),
                dance_floor_at(),
                vec![
                    Vec3::new(900_000, 0, 0),
                    Vec3::new(-900_000, 0, 0),
                    Vec3::new(0, 0, 900_000),
                    Vec3::new(0, 0, -900_000),
                ],
            ),
            // #6929: its `at_the_deck` (its first slot), the DJ's, stood on its own point.
            (
                dance_floor(),
                1,
                "[0, 0]".to_owned(),
                {
                    let (d, _) = at_of_as(DANCE_FLOOR, hall, "slots", "at_the_deck");
                    let f = dance_floor_at();
                    Vec3::new(f.x + d.x, f.y + d.y, f.z + d.z)
                },
                Vec::new(),
            ),
        ] {
            let place = replica::moves::Place::from_value(
                &decode(&replica::effects::fixture_bytes(&format!(
                    "{{1: {slot}, 2: 0, 3: {stand}}}"
                ))?)
                .unwrap()
                .value,
            )?;
            b.add_place(sim::slots::PlaceAt {
                turns: Vec::new(),
                thing,
                place,
                point,
                facing: Quat::IDENTITY,
                floor: ground,
                more,
            })?;
        }
    }
    if standing {
        for p in arranged {
            b.add_place(p)?;
        }
    }
    Ok(b)
}

/// The hall world started, served on a socket unless `lockstep` (then driven by [`answers::Event`]s).
fn hall(tag: &str, lockstep: bool) -> (answers::World, Mem, Replica, std::path::PathBuf) {
    hall_on(tag, lockstep, Mem::default())
}

/// [`hall`] on the log `store` holds: a world started again after a stop reads it back.
fn hall_on(
    tag: &str,
    lockstep: bool,
    store: Mem,
) -> (answers::World, Mem, Replica, std::path::PathBuf) {
    hall_gone(tag, lockstep, store, worldd::away::GONE_AFTER, None)
}

/// [`hall_on`] where a Soul's client away `gone_after` is gone (#5378's away rule), taking checkpoints into
/// `checkpoints` when given (K5, every 4 KiB of log).
fn hall_gone(
    tag: &str,
    lockstep: bool,
    store: Mem,
    gone_after: replica::time::Micros,
    checkpoints: Option<std::path::PathBuf>,
) -> (answers::World, Mem, Replica, std::path::PathBuf) {
    hall_world(tag, lockstep, store, gone_after, checkpoints, false)
}

/// [`hall_gone`], with the standing slots' places when `standing` (#5774, [`hall_bodies`]).
fn hall_world(
    tag: &str,
    lockstep: bool,
    store: Mem,
    gone_after: replica::time::Micros,
    checkpoints: Option<std::path::PathBuf>,
    standing: bool,
) -> (answers::World, Mem, Replica, std::path::PathBuf) {
    hall_world_with(
        tag,
        lockstep,
        store,
        gone_after,
        checkpoints,
        standing,
        None,
        false,
    )
}

/// [`hall_world`], with `notice` the dance floor's [`floor_notice`] standing too, solid when `Some(true)`, and with
/// `hall` the dance floor loaded by the dance hall's entry ([`entry_as`], #7973).
#[allow(clippy::too_many_arguments)]
fn hall_world_with(
    tag: &str,
    lockstep: bool,
    store: Mem,
    gone_after: replica::time::Micros,
    checkpoints: Option<std::path::PathBuf>,
    standing: bool,
    notice: Option<bool>,
    hall: bool,
) -> (answers::World, Mem, Replica, std::path::PathBuf) {
    let old = world();
    let header = hall_header(&old);
    let mut initial = Replica::restored(header.clone(), old.tree().frozen(), old.version());
    initial
        .apply(&furniture_part(
            &header,
            initial.version(),
            ground(),
            notice,
        ))
        .unwrap();
    let mut rules = tree_rules();
    for kind in KINDS {
        let slots = if kind == BENCH
            || kind == POOL
            || kind == DANCE_FLOOR
            || kind == AUDIENCE
            || kind == BED
        {
            BTreeMap::from([
                (1, BTreeSet::from(["body".to_owned()])),
                (2, BTreeSet::from(["body".to_owned()])),
            ])
        } else {
            BTreeMap::from([(1, BTreeSet::from(["body".to_owned()]))])
        };
        rules.kinds.insert(
            pinned(kind),
            Kind {
                owner: "thing".into(),
                children: BTreeSet::new(),
                slots,
                hands: None,
                fields: Default::default(),
            },
        );
    }
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = lockstep;
    cfg.gone_after = gone_after;
    cfg.checkpoints = checkpoints.map(|d| (d, 4_096));
    cfg.bodies = Some(Box::new(move |_| hall_bodies(standing, notice, hall)));
    cfg.engine = Some((rules, Vec::new()));
    let mut kinds = entries();
    let Json::Obj(loaded) = &mut kinds else {
        unreachable!()
    };
    for kind in KINDS {
        loaded.push((kind.into(), entry_as(kind, hall)));
    }
    let world = answers::start(
        initial.frozen(),
        Rules {
            kinds: kinds.into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .expect("the hall world starts");
    let path = std::env::temp_dir().join(format!("e14b-{tag}-{}.sock", std::process::id()));
    (world, store, initial, path)
}

fn replay(initial: &Replica, store: &Mem) -> Replica {
    let mut r = initial.frozen();
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if !sim::recorder::is_input(&rec) {
            let p = Part::read(&rec).unwrap();
            if !p.effects.is_empty() {
                r.apply(&p).expect("the log replays");
            }
        }
    }
    r
}

/// A seat of another thing on the wire: `[id, slot number]`.
fn seat(on: Id, slot: u64) -> BTreeMap<u64, Value> {
    let pair = Value::Array(vec![
        Value::Bytes(b"seat".to_vec()),
        Value::Array(vec![on.to_value(), Value::Uint(slot)]),
    ]);
    BTreeMap::from([(1, Value::Array(vec![pair]))])
}

/// The listeners linked to a lecture.
fn listeners(r: &Replica, of: Id) -> usize {
    r.tree()
        .links_at(of)
        .iter()
        .filter(|e| r.tree().ty(e).as_str().ends_with("listener"))
        .count()
}

/// The sleepers linked to the tent.
fn sleepers(r: &Replica) -> usize {
    r.tree()
        .links_at(tent())
        .iter()
        .filter(|e| r.tree().ty(e).as_str().ends_with("sleeper"))
        .count()
}

/// Lockstep `world` run to `tick`: its report.
fn ran(world: &answers::World, tick: i64) -> answers::Ran {
    let (done, ran) = std::sync::mpsc::channel();
    world
        .events
        .send(answers::Event::RunTo { tick, done })
        .unwrap();
    ran.recv().unwrap()
}

#[test]
fn e14b_a_soul_attends_the_halls_lecture_on_a_bench_seat_through_the_gateway() {
    let (world, store, initial, path) = hall("served", false);
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let door = world.door();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let door = door.clone();
            std::thread::spawn(move || answers::serve(door, stream));
        }
    });
    let client = |soul| {
        let s = UnixStream::connect(&path).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        Client(s, soul, 0, Vec::new(), Vec::new())
    };
    let (mut a, mut b) = (client(w1()), client(w2()));

    // The bench nearest the lecture is private to someone else, so never chosen: of the other two, standing as near
    // one as the other, and the lecture as far from both, the world cannot choose.
    let ambiguous = a.act("eden:attend", Some(lecture()), BTreeMap::new());
    println!("E14b gathering attend, seat left out, on the axis: {ambiguous:?}");
    assert_eq!(ambiguous, Err("arg-ambiguous".to_owned()));

    // Nearer the west bench: its nearest free seat, `left` (not the nearer private bench's).
    let picked = b.act("eden:attend", Some(lecture()), BTreeMap::new());
    println!("E14b gathering attend, seat left out, west of the axis: {picked:?}");
    assert!(picked.is_ok(), "attended: {picked:?}");
    let r = replay(&initial, &store);
    println!("E14b w2 in {:?}", parent(&r, w2()));
    assert_eq!(parent(&r, w2()), (Some(west_bench()), Some(1)));
    assert_eq!(listeners(&r, lecture()), 1);

    // The hall's lecture, its seat named: the east bench's `left`, slot 1. A seat another holds is refused by name.
    let taken = a.act("eden:attend", Some(hall_lecture()), seat(west_bench(), 1));
    println!("E14b hall attend on a held seat: {taken:?}");
    assert_eq!(taken, Err("place-taken".to_owned()));
    // E14's review: another thing's slot is refused through the gateway when that thing is private to another Soul,
    // is another Soul's body, or has no such slot; nothing is taken.
    for (on, slot, why) in [
        (private_bench(), 1, "object.private"),
        (w2(), 1, "slot-of-a-body"),
        (west_bench(), 3, "slot-unknown"),
    ] {
        let got = a.act("eden:attend", Some(hall_lecture()), seat(on, slot));
        println!(
            "E14b hall attend on slot {slot} of {}: {got:?}",
            replica::world_model::show(on)
        );
        assert_eq!(got, Err(why.to_owned()));
    }
    let r = replay(&initial, &store);
    assert_eq!(parent(&r, w1()), (Some(ground()), None), "nothing taken");
    assert_eq!(
        parent(&r, w2()),
        (Some(west_bench()), Some(1)),
        "w2 where it sat"
    );
    let attended = a.act("eden:attend", Some(hall_lecture()), seat(east_bench(), 1));
    println!("E14b hall attend on the east bench's left: {attended:?}");
    assert!(attended.is_ok(), "a receipt: {attended:?}");
    let r = replay(&initial, &store);
    assert_eq!(parent(&r, w1()), (Some(east_bench()), Some(1)));
    assert_eq!(listeners(&r, hall_lecture()), 1);

    // Its leave gives the seat back.
    let left = a.act("eden:leave", Some(hall_lecture()), BTreeMap::new());
    println!("E14b hall leave: {left:?}");
    assert!(left.is_ok(), "left: {left:?}");
    let r = replay(&initial, &store);
    assert_eq!(parent(&r, w1()).0, Some(ground()), "standing again");
    assert_eq!(listeners(&r, hall_lecture()), 0);
    world.stop();
    let _ = std::fs::remove_file(&path);
}

/// Soul `soul`'s `souls:cancel` (#3705) of its own act `replaces`: how its agent stops what it is doing.
fn cancel_bytes(soul: Id, sequence: u64, replaces: u64) -> Vec<u8> {
    let i = Intent {
        actor: Actor::Soul(soul),
        verb: name("souls:cancel"),
        target: None,
        parameters: BTreeMap::new(),
        sequence,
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
        replaces: Some(replaces),
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

/// A lockstep run of the hall world: w1's attend on the east bench's `left` arrives at tick 1, then each of `then`
/// (its tick and its intent's bytes). Returns the attend's final answer, each other intent's, the first tick w1 was
/// in the seat, who is seated at the end, and the replayed world.
type Lock = (
    Result<Vec<u64>, String>,
    Vec<Option<Result<Vec<u64>, String>>>,
    Option<i64>,
    Vec<(Id, Id)>,
    Replica,
);

fn attend_in_lockstep(then: &[(i64, Vec<u8>)]) -> Lock {
    let (world, store, initial, _) = hall("lockstep", true);
    let attend = std::sync::mpsc::channel();
    world
        .events
        .send(answers::Event::ArrivalAt {
            tick: 1,
            bytes: intent_bytes(
                w1(),
                1,
                "eden:attend",
                Some(hall_lecture()),
                seat(east_bench(), 1),
            ),
            reply: attend.0,
        })
        .unwrap();
    let mut replies = Vec::new();
    for (tick, bytes) in then {
        let (tx, rx) = std::sync::mpsc::channel();
        world
            .events
            .send(answers::Event::ArrivalAt {
                tick: *tick,
                bytes: bytes.clone(),
                reply: tx,
            })
            .unwrap();
        replies.push(rx);
    }
    let mut first_seated = None;
    let mut seated = Vec::new();
    let last = then.iter().map(|(t, _)| *t).max().unwrap_or(0) + 400;
    for tick in 1..=last.max(600) {
        let (done, ran) = std::sync::mpsc::channel();
        world
            .events
            .send(answers::Event::RunTo { tick, done })
            .unwrap();
        let ran = ran.recv().unwrap();
        if first_seated.is_none() && ran.seated.iter().any(|(b, _)| *b == w1()) {
            first_seated = Some(tick);
        }
        seated = ran.seated;
    }
    let final_of = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        rx.try_iter()
            .filter(|f| answers::progress_of(f).is_none())
            .map(|f| answer_in(&f).1)
            .next()
    };
    let out = (
        final_of(&attend.1).expect("the attend's answer"),
        replies.iter().map(final_of).collect(),
        first_seated,
        seated,
        replay(&initial, &store),
    );
    world.stop();
    out
}

#[test]
fn e14b_a_soul_that_leaves_mid_sit_is_free() {
    let (done, _, seated_at, seated, r) = attend_in_lockstep(&[]);
    println!(
        "E14b lockstep attend: {done:?}, in the seat from tick {seated_at:?}, seated {seated:?}"
    );
    assert!(done.is_ok(), "a receipt: {done:?}");
    let seated_at = seated_at.expect("the body was handed into the seat");
    assert_eq!(seated, vec![(w1(), east_bench())]);
    assert_eq!(listeners(&r, hall_lecture()), 1);
    let rise = || intent_bytes(w1(), 3, "eden:rise", None, BTreeMap::new());
    let leave = || intent_bytes(w1(), 3, "eden:leave", Some(hall_lecture()), BTreeMap::new());
    let walk = |n| {
        intent_bytes(
            w1(),
            n,
            "eden:walk",
            Some(ground()),
            point(south(14_000_000)),
        )
    };
    let free = |r: &Replica, seated: &[(Id, Id)], what: &str| {
        assert!(seated.is_empty(), "{what}: no one holds a seat");
        assert_eq!(
            parent(r, w1()),
            (Some(ground()), None),
            "{what}: standing, free"
        );
        assert_eq!(
            listeners(r, hall_lecture()),
            0,
            "{what}: not in the audience"
        );
    };
    let show = |what: &str,
                attend: &Result<Vec<u64>, String>,
                then: &[Option<Result<Vec<u64>, String>>],
                r: &Replica| {
        println!(
            "E14b {what}: attend {attend:?}, then {then:?}, listeners {}, w1 in {:?} at {:?}",
            listeners(r, hall_lecture()),
            parent(r, w1()),
            super::at(r, w1())
        );
    };

    // The Soul's cancel in the sit before its contact: the attend ends, the body is taken out onto the seat's stand
    // point, nothing of it landed.
    let (attend, then, _, seated, r) =
        attend_in_lockstep(&[(seated_at - 2, cancel_bytes(w1(), 2, 1))]);
    show("cancel before the contact", &attend, &then, &r);
    assert_eq!(attend, Err("act.stopped".to_owned()));
    assert!(matches!(then[0], Some(Ok(_))), "the cancel's receipt");
    free(&r, &seated, "cancel before the contact");

    // Just after the contact the seat and the audience have landed: the answer says the Soul is still seated (it is,
    // and listening), and the lecture's `leave` then frees it.
    let (attend, then, _, seated, r) =
        attend_in_lockstep(&[(seated_at + 1, cancel_bytes(w1(), 2, 1))]);
    show("cancel after the contact", &attend, &then, &r);
    assert_eq!(attend, Err(worldd::acts::STILL_SEATED.to_owned()));
    assert_eq!(seated, vec![(w1(), east_bench())], "still seated");
    assert_eq!(listeners(&r, hall_lecture()), 1, "still listening");
    let (_, then, _, seated, r) = attend_in_lockstep(&[
        (seated_at + 1, cancel_bytes(w1(), 2, 1)),
        (seated_at + 100, leave()),
    ]);
    assert!(
        matches!(then[1], Some(Ok(_))),
        "the leave's receipt: {then:?}"
    );
    free(&r, &seated, "cancel after the contact, then leave");

    // #7943: a listener who rises instead of leaving the lecture stands by its seat, still in its audience: its role's
    // places are near the lecture (`here`, within 12 m), not the seat. One who rises and walks off beyond that is no
    // longer in its audience, and the lecture's leave then has nothing to undo.
    let (attend, then, _, seated, r) = attend_in_lockstep(&[(seated_at + 100, rise())]);
    show("rise", &attend, &then, &r);
    assert!(
        attend.is_ok() && matches!(then[0], Some(Ok(_))),
        "attended, then risen"
    );
    assert!(seated.is_empty(), "risen: no seat held");
    assert_eq!(
        listeners(&r, hall_lecture()),
        1,
        "risen near the lecture: still in its audience"
    );
    let (_, then, _, seated, r) =
        attend_in_lockstep(&[(seated_at + 100, rise()), (seated_at + 200, walk(4))]);
    show("rise and walk off", &attend, &then, &r);
    assert!(matches!(then[1], Some(Ok(_))), "walked off: {then:?}");
    assert!(seated.is_empty());
    assert_eq!(
        listeners(&r, hall_lecture()),
        0,
        "walked off: not in the audience"
    );
}

/// A final answer, the tick a run stands at, and the bodies seated.
type Ran = (Option<Result<Vec<u64>, String>>, i64, Vec<(Id, Id)>);

/// Lockstep `world` run to `tick`, with `bytes` arriving at `at` first when given: its final answer, and the bodies
/// seated at the end.
fn run_to(world: &answers::World, tick: i64, arrive: Option<(i64, Vec<u8>)>) -> Ran {
    let (tx, rx) = std::sync::mpsc::channel();
    if let Some((at, bytes)) = arrive {
        world
            .events
            .send(answers::Event::ArrivalAt {
                tick: at,
                bytes,
                reply: tx,
            })
            .unwrap();
    }
    let (done, ran) = std::sync::mpsc::channel();
    world
        .events
        .send(answers::Event::RunTo { tick, done })
        .unwrap();
    let ran = ran.recv().unwrap();
    let answer = rx
        .try_iter()
        .filter(|f| answers::progress_of(f).is_none())
        .map(|f| answer_in(&f).1)
        .next();
    (answer, ran.tick, ran.seated)
}

/// A listener seated on the hall's bench when the world restarts, then rising and walking off, leaves the lecture's
/// audience: the world reads the seat's links back from the restarted world, so the audience is empty afterwards.
/// #7943: risen and still near the lecture (its listener's 12 m), it is still in the audience until it walks off.
#[test]
fn e14b_a_listener_who_rises_after_a_restart_leaves_the_audience() {
    let (world, store, initial, _) = hall("restart", true);
    let attend = intent_bytes(
        w1(),
        1,
        "eden:attend",
        Some(hall_lecture()),
        seat(east_bench(), 1),
    );
    let (done, last, seated) = run_to(&world, 300, Some((1, attend)));
    println!("E14b before the restart: attend {done:?}, tick {last}, seated {seated:?}");
    assert!(matches!(done, Some(Ok(_))), "attended: {done:?}");
    assert_eq!(seated, vec![(w1(), east_bench())]);
    world.stop();

    let (world, store, _, _) = hall_on("restart", true, store);
    let (_, now, seated) = run_to(&world, 0, None);
    println!("E14b after the restart: tick {now}, seated {seated:?}");
    assert_eq!(
        seated,
        vec![(w1(), east_bench())],
        "seated again after the restart"
    );
    assert_eq!(listeners(&replay(&initial, &store), hall_lecture()), 1);
    let rise = intent_bytes(w1(), 2, "eden:rise", None, BTreeMap::new());
    let (risen, _, seated) = run_to(&world, now + 300, Some((now + 5, rise)));
    let r = replay(&initial, &store);
    println!(
        "E14b rise after the restart: {risen:?}, seated {seated:?}, listeners {}",
        listeners(&r, hall_lecture())
    );
    assert!(matches!(risen, Some(Ok(_))), "risen: {risen:?}");
    assert!(seated.is_empty());
    assert_eq!(parent(&r, w1()).0, Some(ground()), "standing");
    assert_eq!(
        listeners(&r, hall_lecture()),
        1,
        "risen by its bench: still in the audience"
    );
    let walk = intent_bytes(
        w1(),
        3,
        "eden:walk",
        Some(ground()),
        point(south(14_000_000)),
    );
    let (walked, _, _) = run_to(&world, now + 2_000, Some((now + 310, walk)));
    let r = replay(&initial, &store);
    println!(
        "E14b walk off after the restart: {walked:?}, listeners {}",
        listeners(&r, hall_lecture())
    );
    assert!(matches!(walked, Some(Ok(_))), "walked off: {walked:?}");
    assert_eq!(
        listeners(&r, hall_lecture()),
        0,
        "no listener left in the lecture's audience"
    );
    world.stop();
}

/// #5759: a listener seated on the hall's bench through the lecture's `attend` form whose Soul's client goes away
/// (#5378's away rule, here 1 s) stands up beside its seat by the world's rise, the wind-down's own (no teleport: B3's
/// rise to the seat's stand point), so the form's listener link ends with the seat (E14b) and the seat is free for the
/// next Soul. A client that comes back within the time keeps its seat and its link. Started again from its log, or from
/// its newest checkpoint, the world reads the same.
#[test]
fn a5759_a_listener_away_too_long_stands_up_and_frees_its_seat() {
    const GONE: replica::time::Micros = 1_000_000;
    const TICKS: i64 = 20; // GONE at 50 ms a tick
    // This run's own checkpoint folder (K5), new.
    let dir = std::env::temp_dir().join(format!("a5759-ckpt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (world, store, initial, _) =
        hall_gone("away", true, Mem::default(), GONE, Some(dir.clone()));
    let tell = |world: &answers::World, rows: Vec<(Id, bool)>, whole: bool| {
        world
            .events
            .send(answers::Event::Presence(1, rows, whole))
            .unwrap();
    };
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let attend = intent_bytes(
        w1(),
        1,
        "eden:attend",
        Some(hall_lecture()),
        seat(east_bench(), 1),
    );
    let (done, t, seated) = run_to(&world, 300, Some((1, attend)));
    println!("#5759 attend {done:?} by tick {t}, seated {seated:?}");
    assert!(matches!(done, Some(Ok(_))), "attended: {done:?}");
    assert_eq!(seated, vec![(w1(), east_bench())]);
    // The seat, `left` of the east bench, on the ground ([`hall_bodies`]).
    let bench = bench_at(true);
    let seat_at = Vec3::new(bench.x - 400_000, 0, bench.z + 20_000);

    // Away half the time, then back: still seated and listening long after.
    tell(&world, vec![(w1(), false)], false);
    run_to(&world, 300 + TICKS / 2, None);
    tell(&world, vec![(w1(), true)], false);
    let (_, t, seated) = run_to(&world, 300 + 4 * TICKS, None);
    let r = replay(&initial, &store);
    println!(
        "#5759 back within the time: tick {t}, seated {seated:?}, listeners {}",
        listeners(&r, hall_lecture())
    );
    assert_eq!(
        seated,
        vec![(w1(), east_bench())],
        "came back: kept its seat"
    );
    assert_eq!(listeners(&r, hall_lecture()), 1, "came back: kept its link");

    // Away for good: seated until the time is up, then stood up beside the seat by the world.
    let away = 300 + 4 * TICKS;
    tell(&world, vec![(w1(), false)], false);
    let (_, _, seated) = run_to(&world, away + TICKS - 2, None);
    assert_eq!(seated, vec![(w1(), east_bench())], "seated within the time");
    let (_, t, seated) = run_to(&world, away + TICKS + 200, None);
    let r = replay(&initial, &store);
    let stood = at(&r, w1());
    let (dx, dz) = (stood.x - seat_at.x, stood.z - seat_at.z);
    let off = ((dx * dx + dz * dz) as f64).sqrt() as i64;
    println!(
        "#5759 away: tick {t}, seated {seated:?}, w1 in {:?} at {stood:?}, {off} µm from its seat at {seat_at:?}, \
         listeners {}",
        parent(&r, w1()),
        listeners(&r, hall_lecture())
    );
    assert!(seated.is_empty(), "the seat is free");
    assert_eq!(
        parent(&r, w1()),
        (Some(ground()), None),
        "standing on the ground"
    );
    assert!(stood.y.abs() <= 10_000, "on the ground: y {}", stood.y);
    assert!(off <= 1_000_000, "beside its seat: {off} µm");
    assert_eq!(listeners(&r, hall_lecture()), 0, "its listener link ended");

    // The next Soul takes the seat.
    let next = intent_bytes(
        w2(),
        1,
        "eden:attend",
        Some(hall_lecture()),
        seat(east_bench(), 1),
    );
    let (done, t, seated) = run_to(&world, t + 400, Some((t + 1, next)));
    println!("#5759 the next Soul's attend {done:?} by tick {t}, seated {seated:?}");
    assert!(
        matches!(done, Some(Ok(_))),
        "the next Soul attended: {done:?}"
    );
    assert_eq!(seated, vec![(w2(), east_bench())]);
    // Nothing is left in hand by the stand-up: the world may sleep (review of #5767: no move of the wind-down's kept).
    let still = ran(&world, t + 20).still;
    println!("#5759 still after the stand-up and the next Soul's sit: {still}");
    assert!(still, "the world reads still");
    world.stop();
    let ckpts = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("ckpt-"))
        .count();
    assert!(ckpts > 0, "a checkpoint was taken");

    // Started again from its log alone, then from its newest checkpoint: the same seats, links and places.
    for (how, from) in [("log", None), ("checkpoint", Some(dir.clone()))] {
        let (world, store, _, _) =
            hall_gone("away", true, store.clone(), worldd::away::GONE_AFTER, from);
        let (_, now, again) = run_to(&world, 0, None);
        let r = replay(&initial, &store);
        println!(
            "#5759 after a restart from its {how}: tick {now}, seated {again:?}, w1 in {:?} at {:?}, listeners {}",
            parent(&r, w1()),
            at(&r, w1()),
            listeners(&r, hall_lecture())
        );
        assert_eq!(again, seated, "{how}: the same seats");
        assert_eq!(parent(&r, w1()), (Some(ground()), None), "{how}");
        assert_eq!(at(&r, w1()), stood, "{how}: w1 where it stood");
        assert_eq!(
            listeners(&r, hall_lecture()),
            1,
            "{how}: w2 alone listening"
        );
        world.stop();
    }
}

/// #5759 (review of #5767): a Soul asleep in its tent, laid in the tent's own slot by the tent's `sleep` form, is not
/// stood up when its client is away past the delay: its seat is its form's own thing's, not another thing's. Nor after
/// the world starts again from its log and the Soul is away past the delay once more.
#[test]
fn a5759_a_tent_sleeper_away_too_long_stays_asleep() {
    const GONE: replica::time::Micros = 1_000_000;
    const TICKS: i64 = 20; // GONE at 50 ms a tick
    let (world, store, initial, _) = hall_gone("tent", true, Mem::default(), GONE, None);
    let tell = |world: &answers::World, rows: Vec<(Id, bool)>, whole: bool| {
        world
            .events
            .send(answers::Event::Presence(1, rows, whole))
            .unwrap();
    };
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let sleep = intent_bytes(w2(), 1, "eden:sleep", Some(tent()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, 300, Some((1, sleep)));
    let r = replay(&initial, &store);
    println!(
        "#5759 tent sleep {done:?} by tick {t}, seated {seated:?}, sleepers {}",
        sleepers(&r)
    );
    assert!(matches!(done, Some(Ok(_))), "asleep: {done:?}");
    assert_eq!(seated, vec![(w2(), tent())]);
    assert_eq!(sleepers(&r), 1);

    tell(&world, vec![(w2(), false)], false);
    let (_, t, seated) = run_to(&world, 300 + TICKS + 200, None);
    let r = replay(&initial, &store);
    println!(
        "#5759 tent sleeper away: tick {t}, seated {seated:?}, sleepers {}",
        sleepers(&r)
    );
    assert_eq!(seated, vec![(w2(), tent())], "still asleep in the tent");
    assert_eq!(sleepers(&r), 1, "still the tent's sleeper");
    world.stop();

    // Started again from its log, the Soul away past the delay again: still asleep.
    let (world, store, _, _) = hall_gone("tent", true, store, GONE, None);
    let (_, now, seated) = run_to(&world, 0, None);
    assert_eq!(seated, vec![(w2(), tent())], "asleep after the restart");
    tell(&world, vec![(w1(), true)], true);
    tell(&world, vec![(w2(), false)], false);
    let (_, t, seated) = run_to(&world, now + TICKS + 200, None);
    let r = replay(&initial, &store);
    println!(
        "#5759 tent sleeper away after a restart: tick {t}, seated {seated:?}, sleepers {}",
        sleepers(&r)
    );
    assert_eq!(
        seated,
        vec![(w2(), tent())],
        "still asleep after the restart"
    );
    assert_eq!(sleepers(&r), 1);
    world.stop();
}

/// #7193: a Soul lying in its tent goes to sleep there. Its `sleep` (a form that lays the actor in a slot of the thing
/// and links it as a sleeper) is given the slot it already lies in, and is done where it is: no rise, no second
/// sleeper link. It was refused `already_linked` for its own link, the sit made again after a rise.
#[test]
fn i7193_a_soul_lying_in_a_tent_sleeps_where_it_lies() {
    let (world, store, initial, _) =
        hall_gone("lie-sleep", true, Mem::default(), 600_000_000, None);
    let lie = intent_bytes(w2(), 1, "eden:lie", Some(tent()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, 300, Some((1, lie)));
    println!("#7193 tent lie {done:?} by tick {t}, seated {seated:?}");
    assert!(matches!(done, Some(Ok(_))), "lying: {done:?}");
    assert_eq!(seated, vec![(w2(), tent())]);
    let sleep = intent_bytes(w2(), 2, "eden:sleep", Some(tent()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, t + 300, Some((t + 1, sleep)));
    let r = replay(&initial, &store);
    println!(
        "#7193 tent sleep from lying {done:?} by tick {t}, seated {seated:?}, sleepers {}",
        sleepers(&r)
    );
    assert!(matches!(done, Some(Ok(_))), "asleep where it lay: {done:?}");
    assert_eq!(seated, vec![(w2(), tent())], "still in the tent");
    assert_eq!(sleepers(&r), 1, "one sleeper link, not two");
    world.stop();
}

/// #7193: two Souls lie in the double bed, one on each side; each then goes to sleep or gets under the covers where it
/// lies: done, still in its own side, the covers pulled up, two sleeper links (one each, never a second). Before, the
/// sleep was refused `already_linked` for the Soul's own link, its sit made again on the other side after a rise.
/// A Soul's sit-ups style form that rises and sits again is not this: the rules keep refusing its taken seat (cases).
#[test]
fn i7193_two_souls_lying_in_a_bed_sleep_where_they_lie() {
    let (world, store, initial, _) =
        hall_gone("bed-sleep", true, Mem::default(), 600_000_000, None);
    let lie2 = intent_bytes(w2(), 1, "eden:lie", Some(bed()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, 400, Some((1, lie2)));
    println!("#7193 w2 lies {done:?} by tick {t}, seated {seated:?}");
    assert!(matches!(done, Some(Ok(_))), "w2 lying: {done:?}");
    let lie1 = intent_bytes(w1(), 1, "eden:lie", Some(bed()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, t + 600, Some((t + 1, lie1)));
    println!("#7193 w1 lies {done:?} by tick {t}, seated {seated:?}");
    assert!(
        matches!(done, Some(Ok(_))),
        "w1 lying on the other side: {done:?}"
    );
    let sides = |r: &Replica| [parent(r, w1()), parent(r, w2())];
    let before = sides(&replay(&initial, &store));
    println!("#7193 the sides: {before:?}, seated {seated:?}");
    assert_eq!(seated.len(), 2, "both lying");
    assert!(
        before.iter().all(|(p, _)| *p == Some(bed())) && before[0].1 != before[1].1,
        "one on each side: {before:?}"
    );
    let sleep = intent_bytes(w1(), 2, "eden:sleep", Some(bed()), BTreeMap::new());
    let (slept, t, _) = run_to(&world, t + 300, Some((t + 1, sleep)));
    let covers = intent_bytes(
        w2(),
        2,
        "eden:get_under_covers",
        Some(bed()),
        BTreeMap::new(),
    );
    let (under, t, _) = run_to(&world, t + 300, Some((t + 1, covers)));
    let r = replay(&initial, &store);
    let n = r.tree().node(r.tree().handle(bed()).unwrap()).unwrap();
    println!(
        "#7193 w1 sleeps {slept:?}, w2 under the covers {under:?} by tick {t}, sides {:?}, sleepers {}, covers {:?}",
        sides(&r),
        linked(&r, bed(), "sleeper"),
        n.fields().get(&COVERS)
    );
    assert!(
        matches!(slept, Some(Ok(_))),
        "asleep where it lay: {slept:?}"
    );
    assert!(
        matches!(under, Some(Ok(_))),
        "under the covers where it lay: {under:?}"
    );
    assert_eq!(sides(&r), before, "each still on its own side");
    assert_eq!(linked(&r, bed(), "sleeper"), 2, "one sleeper link each");
    assert_eq!(
        n.fields().get(&COVERS),
        Some(&Value::Text(name("eden:pulled_up"))),
        "the covers pulled up"
    );
    // Asked to sleep while its get-up is still rising: the sleep waits for the rise and lies down again with its
    // sleeper link (#7193 review: it once kept the link-less effects worked out mid-rise).
    let (up, _) = std::sync::mpsc::channel();
    world
        .events
        .send(answers::Event::ArrivalAt {
            tick: t + 1,
            bytes: intent_bytes(w1(), 3, "eden:get_up", Some(bed()), BTreeMap::new()),
            reply: up,
        })
        .unwrap();
    let sleep = intent_bytes(w1(), 4, "eden:sleep", Some(bed()), BTreeMap::new());
    let (again, t, seated) = run_to(&world, t + 600, Some((t + 3, sleep)));
    let r = replay(&initial, &store);
    println!(
        "#7193 w1 sleeps again asked mid-rise {again:?} by tick {t}, seated {seated:?}, w1 in {:?}, sleepers {}",
        parent(&r, w1()),
        linked(&r, bed(), "sleeper")
    );
    assert!(matches!(again, Some(Ok(_))), "asleep again: {again:?}");
    assert_eq!(parent(&r, w1()).0, Some(bed()), "back in the bed");
    assert_eq!(
        linked(&r, bed(), "sleeper"),
        2,
        "its sleeper link made again"
    );
    world.stop();
}

/// The links of type `ty` (its plain name) at `of`.
fn linked(r: &Replica, of: Id, ty: &str) -> usize {
    r.tree()
        .links_at(of)
        .iter()
        .filter(|e| r.tree().ty(e).as_str().ends_with(ty))
        .count()
}

/// The log replayed part by part: the world time of the first part after which `body`, once in `thing`, is out of it,
/// and of the first after which its `ty` link to `thing`, once made, is gone.
fn left_when(
    initial: &Replica,
    store: &Mem,
    body: Id,
    thing: Id,
    ty: &str,
) -> (Option<replica::time::Micros>, Option<replica::time::Micros>) {
    let mut r = initial.frozen();
    let (mut was_in, mut was_linked) = (false, false);
    let (mut off, mut unlinked) = (None, None);
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        if p.effects.is_empty() {
            continue;
        }
        r.apply(&p).expect("the log replays");
        let at = p.effects.iter().map(|e| e.envelope.at).max();
        let is_in = parent(&r, body).0 == Some(thing);
        let is_linked = r
            .tree()
            .links_at(body)
            .iter()
            .any(|l| l.other == thing && r.tree().ty(l).as_str().ends_with(ty));
        if off.is_none() && was_in && !is_in {
            off = at;
        }
        if unlinked.is_none() && was_linked && !is_linked {
            unlinked = at;
        }
        was_in |= is_in;
        was_linked |= is_linked;
    }
    (off, unlinked)
}

/// A presence report (#5378) to lockstep `world`: each Soul's client here or away; `whole` when it names them all.
fn tell(world: &answers::World, rows: Vec<(Id, bool)>, whole: bool) {
    world
        .events
        .send(answers::Event::Presence(1, rows, whole))
        .unwrap();
}

/// How far apart `a` and `b` are on the level, µm.
fn level(a: Vec3, b: Vec3) -> i64 {
    let (dx, dz) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
    (dx * dx + dz * dz).isqrt() as i64
}

/// #5774: a speaker at the hall lecture's lectern, handed into its standing slot by `take_the_lectern`, whose Soul's
/// client goes away (#5378's away rule, here 1 s) steps off the lectern by the world's rise, as #5759's listener stands
/// up (the slot's own step down, #5669: no teleport), then walks back a metre by the world's walk, off the lectern's
/// point where the next speaker stands; its `speaker` link ends with the hold (E14b) and another Soul takes the
/// lectern. A client back within the time keeps it. A listener present on a bench meanwhile keeps its seat
/// and its link. Started again from its log, or from its newest checkpoint, the world reads the same.
#[test]
fn a5774_a_speaker_away_too_long_steps_down_and_frees_the_lectern() {
    const GONE: replica::time::Micros = 1_000_000;
    const TICKS: i64 = 20; // GONE at 50 ms a tick
    // This run's own checkpoint folder (K5), new.
    let dir = std::env::temp_dir().join(format!("a5774-ckpt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (world, store, initial, _) = hall_world(
        "speaker",
        true,
        Mem::default(),
        GONE,
        Some(dir.clone()),
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    // The second Soul listens from the east bench, here throughout.
    let attend = intent_bytes(
        w2(),
        1,
        "eden:attend",
        Some(hall_lecture()),
        seat(east_bench(), 1),
    );
    let (done, _, seated) = run_to(&world, 300, Some((1, attend)));
    assert!(matches!(done, Some(Ok(_))), "listening: {done:?}");
    assert_eq!(seated, vec![(w2(), east_bench())]);
    let take = intent_bytes(
        w1(),
        1,
        "eden:take_the_lectern",
        Some(hall_lecture()),
        BTreeMap::new(),
    );
    let (done, t, seated) = run_to(&world, 700, Some((301, take)));
    let r = replay(&initial, &store);
    println!(
        "#5774 take the lectern {done:?} by tick {t}, seated {seated:?}, speakers {}",
        linked(&r, hall_lecture(), "speaker")
    );
    assert!(matches!(done, Some(Ok(_))), "at the lectern: {done:?}");
    assert!(seated.contains(&(w1(), hall_lecture())), "{seated:?}");
    assert_eq!(linked(&r, hall_lecture(), "speaker"), 1);
    // The lectern's stand point ([`hall_bodies`]).
    let stand_at = lectern_at();

    // Away half the time, then back: still at the lectern long after.
    tell(&world, vec![(w1(), false)], false);
    run_to(&world, 700 + TICKS / 2, None);
    tell(&world, vec![(w1(), true)], false);
    let (_, t, seated) = run_to(&world, 700 + 4 * TICKS, None);
    let r = replay(&initial, &store);
    println!(
        "#5774 back within the time: tick {t}, seated {seated:?}, speakers {}",
        linked(&r, hall_lecture(), "speaker")
    );
    assert!(
        seated.contains(&(w1(), hall_lecture())),
        "came back: kept the lectern"
    );
    assert_eq!(
        linked(&r, hall_lecture(), "speaker"),
        1,
        "came back: kept its link"
    );

    // Away for good: at the lectern until the time is up, then stepped down by the world.
    let away = 700 + 4 * TICKS;
    tell(&world, vec![(w1(), false)], false);
    let (_, _, seated) = run_to(&world, away + TICKS - 2, None);
    assert!(
        seated.contains(&(w1(), hall_lecture())),
        "at the lectern within the time"
    );
    let (_, t, seated) = run_to(&world, away + TICKS + 200, None);
    let r = replay(&initial, &store);
    let stood = at(&r, w1());
    let off = level(stood, stand_at);
    println!(
        "#5774 away: tick {t}, seated {seated:?}, w1 in {:?} at {stood:?}, {off} µm from the stand point \
         {stand_at:?}, speakers {}, listeners {}",
        parent(&r, w1()),
        linked(&r, hall_lecture(), "speaker"),
        listeners(&r, hall_lecture())
    );
    assert_eq!(
        seated,
        vec![(w2(), east_bench())],
        "the lectern is free; the listener's seat is not changed"
    );
    assert_eq!(
        parent(&r, w1()),
        (Some(ground()), None),
        "standing on the ground"
    );
    assert!(stood.y.abs() <= 10_000, "on the ground: y {}", stood.y);
    assert!(
        (500_000..=1_500_000).contains(&off),
        "walked back about a metre from the lectern: {off} µm"
    );
    assert_eq!(
        linked(&r, hall_lecture(), "speaker"),
        0,
        "its speaker link ended"
    );
    assert_eq!(
        listeners(&r, hall_lecture()),
        1,
        "the listener still listens"
    );

    // Another Soul takes the lectern: the listener leaves the audience, then takes it.
    let leave = intent_bytes(w2(), 2, "eden:leave", Some(hall_lecture()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, t + 300, Some((t + 1, leave)));
    assert!(matches!(done, Some(Ok(_))), "left the audience: {done:?}");
    assert!(seated.is_empty(), "{seated:?}");
    let next = intent_bytes(
        w2(),
        3,
        "eden:take_the_lectern",
        Some(hall_lecture()),
        BTreeMap::new(),
    );
    let (done, t, seated) = run_to(&world, t + 400, Some((t + 1, next)));
    let r = replay(&initial, &store);
    println!("#5774 the next Soul takes the lectern {done:?} by tick {t}, seated {seated:?}");
    assert!(
        matches!(done, Some(Ok(_))),
        "the next Soul took the lectern: {done:?}"
    );
    assert_eq!(seated, vec![(w2(), hall_lecture())]);
    assert_eq!(linked(&r, hall_lecture(), "speaker"), 1);
    // Nothing is left in hand by the step down: the world may sleep.
    let still = ran(&world, t + 20).still;
    println!("#5774 still after the step down and the next speaker: {still}");
    assert!(still, "the world reads still");
    world.stop();
    let ckpts = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("ckpt-"))
        .count();
    assert!(ckpts > 0, "a checkpoint was taken");

    // Started again from its log alone, then from its newest checkpoint: the same holds, links and places.
    for (how, from) in [("log", None), ("checkpoint", Some(dir.clone()))] {
        let (world, store, _, _) = hall_world(
            "speaker",
            true,
            store.clone(),
            worldd::away::GONE_AFTER,
            from,
            true,
        );
        let (_, now, again) = run_to(&world, 0, None);
        let r = replay(&initial, &store);
        println!(
            "#5774 after a restart from its {how}: tick {now}, seated {again:?}, w1 in {:?} at {:?}, speakers {}",
            parent(&r, w1()),
            at(&r, w1()),
            linked(&r, hall_lecture(), "speaker")
        );
        assert_eq!(again, seated, "{how}: the same holds");
        assert_eq!(parent(&r, w1()), (Some(ground()), None), "{how}");
        assert_eq!(at(&r, w1()), stood, "{how}: w1 where it stood");
        assert_eq!(
            linked(&r, hall_lecture(), "speaker"),
            1,
            "{how}: w2 alone speaking"
        );
        world.stop();
    }
}

/// #5774: a dealer at the card game's deck, handed into its standing slot by `take_the_deck`, still there when the
/// world starts again from its log, steps away from the deck when its Soul's client is away past the delay: the hold is
/// read back from the world as it stands, its `dealer` link ends with it, and another Soul takes the deck.
#[test]
fn a5774_a_dealer_held_across_a_restart_and_away_too_long_frees_the_deck() {
    const GONE: replica::time::Micros = 1_000_000;
    const TICKS: i64 = 20; // GONE at 50 ms a tick
    let (world, store, initial, _) = hall_world("deck", true, Mem::default(), GONE, None, true);
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let take = intent_bytes(
        w1(),
        1,
        "eden:take_the_deck",
        Some(card_game()),
        BTreeMap::new(),
    );
    let (done, t, seated) = run_to(&world, 400, Some((1, take)));
    let r = replay(&initial, &store);
    println!(
        "#5774 take the deck {done:?} by tick {t}, seated {seated:?}, dealers {}",
        linked(&r, card_game(), "dealer")
    );
    assert!(matches!(done, Some(Ok(_))), "at the deck: {done:?}");
    assert_eq!(seated, vec![(w1(), card_game())]);
    assert_eq!(linked(&r, card_game(), "dealer"), 1);
    world.stop();

    // Started again from its log, the dealer still at the deck, then away past the delay.
    let (world, store, _, _) = hall_world("deck", true, store, GONE, None, true);
    let (_, now, seated) = run_to(&world, 0, None);
    assert_eq!(
        seated,
        vec![(w1(), card_game())],
        "at the deck after the restart"
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    tell(&world, vec![(w1(), false)], false);
    let (_, _, seated) = run_to(&world, now + TICKS - 2, None);
    assert_eq!(
        seated,
        vec![(w1(), card_game())],
        "at the deck within the time"
    );
    let (_, t, seated) = run_to(&world, now + TICKS + 200, None);
    let r = replay(&initial, &store);
    let stand_at = deck_at();
    let stood = at(&r, w1());
    let off = level(stood, stand_at);
    println!(
        "#5774 dealer away after a restart: tick {t}, seated {seated:?}, w1 in {:?} at {stood:?}, {off} µm from the \
         stand point {stand_at:?}, dealers {}",
        parent(&r, w1()),
        linked(&r, card_game(), "dealer")
    );
    assert!(seated.is_empty(), "the deck is free: {seated:?}");
    assert_eq!(
        parent(&r, w1()),
        (Some(ground()), None),
        "standing on the ground"
    );
    assert!(stood.y.abs() <= 10_000, "on the ground: y {}", stood.y);
    assert!(
        (500_000..=1_500_000).contains(&off),
        "walked back about a metre from the deck: {off} µm"
    );
    assert_eq!(
        linked(&r, card_game(), "dealer"),
        0,
        "its dealer link ended"
    );

    let next = intent_bytes(
        w2(),
        1,
        "eden:take_the_deck",
        Some(card_game()),
        BTreeMap::new(),
    );
    let (done, t, seated) = run_to(&world, t + 500, Some((t + 1, next)));
    let r = replay(&initial, &store);
    println!("#5774 the next Soul takes the deck {done:?} by tick {t}, seated {seated:?}");
    assert!(
        matches!(done, Some(Ok(_))),
        "the next Soul took the deck: {done:?}"
    );
    assert_eq!(seated, vec![(w2(), card_game())]);
    assert_eq!(linked(&r, card_game(), "dealer"), 1);
    let still = ran(&world, t + 20).still;
    assert!(still, "the world reads still");
    world.stop();
}

/// A pool player held in the table's `side` by `play`, present throughout, steps off it by its own rise, an act that
/// is not the table's: its `player` link ends with its place, in the same tick, so the table's `leave` (which needs
/// the link) has nothing to take down and is refused. It plays again, one player once more (never two links for one
/// body), and leaves by the table's own `leave`. (#5774 had a rise keep the link; a form of the table's own, such as
/// its `rack`, still keeps it: `Acts::untie`.)
#[test]
fn a5774_a_present_pool_player_off_its_place_by_its_own_rise_leaves_the_game() {
    let (world, store, initial, _) = hall_world(
        "pool",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let play = intent_bytes(w2(), 1, "eden:play", Some(pool()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, 400, Some((1, play)));
    let r = replay(&initial, &store);
    println!(
        "#5774 pool play {done:?} by tick {t}, seated {seated:?}, players {}",
        linked(&r, pool(), "player")
    );
    assert!(matches!(done, Some(Ok(_))), "playing: {done:?}");
    assert_eq!(seated, vec![(w2(), pool())]);
    assert_eq!(linked(&r, pool(), "player"), 1);

    let rise = intent_bytes(w2(), 2, "eden:rise", None, BTreeMap::new());
    let (done, t, seated) = run_to(&world, t + 300, Some((t + 1, rise)));
    let r = replay(&initial, &store);
    println!(
        "#5774 pool rise {done:?} by tick {t}, seated {seated:?}, players {}, w2 in {:?} at {:?}",
        linked(&r, pool(), "player"),
        parent(&r, w2()),
        at(&r, w2())
    );
    assert!(matches!(done, Some(Ok(_))), "risen: {done:?}");
    assert!(seated.is_empty(), "off its place: {seated:?}");
    assert_eq!(parent(&r, w2()), (Some(ground()), None), "standing");
    assert_eq!(
        linked(&r, pool(), "player"),
        0,
        "no longer the table's player"
    );
    let (off, unlinked) = left_when(&initial, &store, w2(), pool(), "player");
    println!("pool rise: off its place at {off:?}, its link ended at {unlinked:?}");
    assert!(off.is_some() && off == unlinked, "in the same tick");

    let leave = intent_bytes(w2(), 3, "eden:leave", Some(pool()), BTreeMap::new());
    let (done, t, _) = run_to(&world, t + 300, Some((t + 1, leave)));
    println!("pool leave after the rise: {done:?} by tick {t}");
    assert!(matches!(done, Some(Err(_))), "nothing to leave: {done:?}");

    let play = intent_bytes(w2(), 4, "eden:play", Some(pool()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, t + 400, Some((t + 1, play)));
    let r = replay(&initial, &store);
    println!(
        "pool play again {done:?} by tick {t}, seated {seated:?}, players {}",
        linked(&r, pool(), "player")
    );
    assert!(matches!(done, Some(Ok(_))), "playing again: {done:?}");
    assert_eq!(seated, vec![(w2(), pool())]);
    assert_eq!(linked(&r, pool(), "player"), 1, "one player, one link");

    let leave = intent_bytes(w2(), 5, "eden:leave", Some(pool()), BTreeMap::new());
    let (done, t, _) = run_to(&world, t + 300, Some((t + 1, leave)));
    let r = replay(&initial, &store);
    println!(
        "pool leave {done:?} by tick {t}, players {}",
        linked(&r, pool(), "player")
    );
    assert!(
        matches!(done, Some(Ok(_))),
        "left as the table's player: {done:?}"
    );
    assert_eq!(linked(&r, pool(), "player"), 0, "left the game by its form");
    let still = ran(&world, t + 20).still;
    assert!(still, "the world reads still");
    world.stop();
}

/// #5774 review: two pétanque players in the piste's one `circle` slot (it holds six), still held and linked when the
/// world starts again from its log; the second's client goes away past the delay and it alone steps off, its link
/// ending, while the first keeps its place and its link.
#[test]
fn a5774_two_players_in_one_circle_across_a_restart_the_away_one_steps_off() {
    const GONE: replica::time::Micros = 1_000_000;
    const TICKS: i64 = 20; // GONE at 50 ms a tick
    let (world, store, initial, _) = hall_world("circle", true, Mem::default(), GONE, None, true);
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let play = |w| intent_bytes(w, 1, "eden:play", Some(piste()), BTreeMap::new());
    let (done, t, _) = run_to(&world, 500, Some((1, play(w1()))));
    assert!(matches!(done, Some(Ok(_))), "the first plays: {done:?}");
    let (done, t, seated) = run_to(&world, t + 600, Some((t + 1, play(w2()))));
    let r = replay(&initial, &store);
    println!(
        "#5774 circle: second play {done:?} by tick {t}, seated {seated:?}, players {}",
        linked(&r, piste(), "player")
    );
    assert!(matches!(done, Some(Ok(_))), "the second plays: {done:?}");
    assert_eq!(seated, vec![(w1(), piste()), (w2(), piste())]);
    assert_eq!(linked(&r, piste(), "player"), 2);
    world.stop();

    let (world, store, _, _) = hall_world("circle", true, store, GONE, None, true);
    let (_, now, seated) = run_to(&world, 0, None);
    let r = replay(&initial, &store);
    println!(
        "#5774 circle after a restart: tick {now}, seated {seated:?}, players {}",
        linked(&r, piste(), "player")
    );
    assert_eq!(seated, vec![(w1(), piste()), (w2(), piste())], "both held");
    assert_eq!(linked(&r, piste(), "player"), 2, "both linked");
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    tell(&world, vec![(w2(), false)], false);
    let (_, t, seated) = run_to(&world, now + TICKS + 200, None);
    let r = replay(&initial, &store);
    println!(
        "#5774 circle, the second away: tick {t}, seated {seated:?}, w2 in {:?} at {:?}, players {}",
        parent(&r, w2()),
        at(&r, w2()),
        linked(&r, piste(), "player")
    );
    assert_eq!(
        seated,
        vec![(w1(), piste())],
        "the first still holds its place"
    );
    assert_eq!(parent(&r, w2()), (Some(ground()), None), "w2 standing");
    assert_eq!(
        linked(&r, piste(), "player"),
        1,
        "w2's link ended, w1's not"
    );
    let still = ran(&world, t + 20).still;
    assert!(still, "the world reads still");
    world.stop();
}

/// #5774 review: a pool player away past the delay whose Soul acts again while the world is still carrying it off its
/// place keeps control: the world never walks it on after (its act in the carry is refused `resource-held`, as any act
/// is while the world carries a body off a standing slot, #5669), and its next walk is answered and ends where it asked.
#[test]
fn a5774_a_player_back_during_its_step_off_keeps_control() {
    const GONE: replica::time::Micros = 1_000_000;
    const TICKS: i64 = 20; // GONE at 50 ms a tick
    let (world, store, initial, _) = hall_world("back", true, Mem::default(), GONE, None, true);
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let play = intent_bytes(w2(), 1, "eden:play", Some(pool()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, 400, Some((1, play)));
    assert!(matches!(done, Some(Ok(_))), "playing: {done:?}");
    assert_eq!(seated, vec![(w2(), pool())]);
    tell(&world, vec![(w2(), false)], false);
    // Tick by tick to the first tick it is off its place: the world is still carrying it to the stand point.
    let mut off = t + TICKS - 2;
    loop {
        let (_, _, seated) = run_to(&world, off, None);
        if seated.is_empty() {
            break;
        }
        assert!(off < t + TICKS + 100, "never stepped off");
        off += 1;
    }
    tell(&world, vec![(w2(), true)], false);
    let target = at2();
    let walk = |n| intent_bytes(w2(), n, "eden:walk", Some(ground()), point(target));
    let (done, t, _) = run_to(&world, off + 300, Some((off + 1, walk(2))));
    let r = replay(&initial, &store);
    // The side's stand point, where the entry puts it.
    let (by_side, _) = at_of(POOL, "points", "by_side");
    let stand_at = Vec3::new(pool_at().x + by_side.x, 0, pool_at().z + by_side.z);
    let stood = at(&r, w2());
    println!(
        "#5774 back during the step off (off at tick {off}): walk {done:?}; by tick {t} w2 at {stood:?}, {} µm from \
         the stand point, players {}",
        level(stood, stand_at),
        linked(&r, pool(), "player")
    );
    assert_eq!(parent(&r, w2()), (Some(ground()), None), "standing");
    assert!(
        level(stood, stand_at) <= 100_000,
        "not walked on by the world: {} µm from the stand point",
        level(stood, stand_at)
    );
    assert!(ran(&world, t + 1).still, "nothing left in hand");
    let (done, t, _) = run_to(&world, t + 300, Some((t + 2, walk(3))));
    let r = replay(&initial, &store);
    let ended = at(&r, w2());
    println!(
        "#5774 its next walk {done:?} by tick {t}, w2 at {ended:?}, {} µm from its target",
        level(ended, target)
    );
    assert!(matches!(done, Some(Ok(_))), "its own walk: {done:?}");
    assert!(
        level(ended, target) <= 300_000,
        "where it asked, never walked back: {} µm",
        level(ended, target)
    );
    let still = ran(&world, t + 20).still;
    assert!(still, "the world reads still");
    world.stop();
}

/// The dance floor's dancers: its `dancer` links.
fn dancers(r: &Replica) -> usize {
    linked(r, dance_floor(), "dancer")
}

/// `soul`'s `join_the_dance` (intent `n`) sent at the tick after `t` and run to `t + 900`: its answer, the tick reached
/// and the bodies seated then.
fn join_the_dance(world: &answers::World, soul: Id, n: u64, t: i64) -> Ran {
    let join = intent_bytes(
        soul,
        n,
        "eden:join_the_dance",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    run_to(world, t + 900, Some((t + 1, join)))
}

/// The first walker dances on Eden's dance floor, steps off its place by its own rise and walks away, and joins
/// again; the second joins too. Leaving its place ends its `dancer` link in that tick, so the floor counts only the
/// bodies on it, and it joins again as a new dancer, not refused `already_linked`. The world's state digest at the end.
fn walk_off_and_join_again(tag: &str) -> [u8; 32] {
    let (world, store, initial, _) = hall_world(
        tag,
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let (done, t, seated) = join_the_dance(&world, w1(), 1, 0);
    let r = replay(&initial, &store);
    println!(
        "{tag}: join {done:?} by tick {t}, seated {seated:?}, dancers {}",
        dancers(&r)
    );
    assert!(matches!(done, Some(Ok(_))), "dancing: {done:?}");
    assert_eq!(seated, vec![(w1(), dance_floor())]);
    assert_eq!(dancers(&r), 1);

    // A held body steps off its place before it walks (a walk from it is refused `resource-held`): its own rise.
    let rise = intent_bytes(w1(), 2, "eden:rise", None, BTreeMap::new());
    let (done, t, seated) = run_to(&world, t + 300, Some((t + 1, rise)));
    let r = replay(&initial, &store);
    let (off, unlinked) = left_when(&initial, &store, w1(), dance_floor(), "dancer");
    println!(
        "{tag}: step off {done:?} by tick {t}, seated {seated:?}, dancers {}, off the floor at {off:?}, its link \
         ended at {unlinked:?}",
        dancers(&r)
    );
    assert!(matches!(done, Some(Ok(_))), "stepped off: {done:?}");
    assert!(seated.is_empty(), "off its place: {seated:?}");
    assert_eq!(dancers(&r), 0, "no longer a dancer");
    assert!(off.is_some() && off == unlinked, "in the same tick");
    let walk = intent_bytes(w1(), 3, "eden:walk", Some(ground()), point(at1()));
    let (done, t, _) = run_to(&world, t + 400, Some((t + 1, walk)));
    let r = replay(&initial, &store);
    println!(
        "{tag}: walk away {done:?} by tick {t}, dancers {}",
        dancers(&r)
    );
    assert!(matches!(done, Some(Ok(_))), "walked away: {done:?}");
    assert_eq!(dancers(&r), 0, "still no dancer");

    let (done, t, seated) = join_the_dance(&world, w1(), 4, t);
    let r = replay(&initial, &store);
    println!(
        "{tag}: join again {done:?} by tick {t}, seated {seated:?}, dancers {}",
        dancers(&r)
    );
    assert!(matches!(done, Some(Ok(_))), "dancing again: {done:?}");
    assert_eq!(seated, vec![(w1(), dance_floor())]);
    assert_eq!(dancers(&r), 1, "one dancer, one link");

    let (done, t, seated) = join_the_dance(&world, w2(), 1, t);
    let r = replay(&initial, &store);
    println!(
        "{tag}: the second joins {done:?} by tick {t}, seated {seated:?}, dancers {}",
        dancers(&r)
    );
    assert!(matches!(done, Some(Ok(_))), "the second dances: {done:?}");
    assert_eq!(seated, vec![(w1(), dance_floor()), (w2(), dance_floor())]);
    assert_eq!(dancers(&r), 2, "the floor counts the bodies on it");
    let end = ran(&world, t + 20);
    assert!(end.still, "the world reads still");
    world.stop();
    end.state
}

/// A dancer who steps off the dance floor and walks away is no longer one of its dancers, from the tick it leaves its
/// place; it joins again, and the floor counts the bodies on it. The same steps in a second world give the same state
/// digest.
#[test]
fn dance_a_dancer_who_walks_off_the_floor_leaves_the_dance_and_joins_again() {
    let first = walk_off_and_join_again("dance-walk-1");
    let second = walk_off_and_join_again("dance-walk-2");
    println!("dance walk off: digests {first:02x?} {second:02x?}");
    assert_eq!(first, second, "the same steps, the same world");
}

/// Every `souls:activity-ended` the log holds, in order: (the node it is told at, its cause, field 1, field 2, field 3).
type Told = (Id, Cause, Option<Value>, Option<Value>, Option<Value>);

fn told_over(store: &Mem) -> Vec<Told> {
    let mut out = Vec::new();
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() == sim::forms::OVER {
                    let f = |k| ev.fields.get(&k).cloned();
                    out.push((e.envelope.node, e.envelope.cause, f(1), f(2), f(3)));
                }
            }
        }
    }
    out
}

/// #6929: a dance says it is over. The DJ plays the deck and a dancer joins; the DJ's `stop_the_music`, the form
/// its entry says `ends` the dance, tells each member at its own body that it is over (`souls:activity-ended`: the
/// floor, why by the entry's words, `eden:the_music_stopped`, and the one command each sends next, `souls:leave`),
/// caused by the DJ's intent. Each then leaves by its role's own leave, and ends free: no role link left on the floor,
/// neither body in it, and the dancer walks away. Before the end nobody is told anything.
#[test]
fn dance_the_music_stopping_tells_every_member_it_is_over_and_each_leaves_free() {
    let (world, store, initial, _) = hall_world(
        "dance-over",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let play = intent_bytes(
        w1(),
        1,
        "eden:play_the_deck",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, 900, Some((1, play)));
    assert!(matches!(done, Some(Ok(_))), "the DJ plays: {done:?}");
    let (done, t, seated) = join_the_dance(&world, w2(), 1, t);
    let r = replay(&initial, &store);
    println!(
        "dance over: DJ playing, dancer joined {done:?} by tick {t}, seated {seated:?}, dancers {}, DJs {}",
        dancers(&r),
        linked(&r, dance_floor(), "dj")
    );
    assert!(matches!(done, Some(Ok(_))), "dancing: {done:?}");
    assert_eq!((dancers(&r), linked(&r, dance_floor(), "dj")), (1, 1));
    assert!(told_over(&store).is_empty(), "nothing is over yet");

    let stop = intent_bytes(
        w1(),
        2,
        "eden:stop_the_music",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, t + 300, Some((t + 1, stop)));
    assert!(matches!(done, Some(Ok(_))), "the music stops: {done:?}");
    let told = told_over(&store);
    println!("dance over: told {told:?}");
    let at: Vec<Id> = told.iter().map(|t| t.0).collect();
    assert_eq!(
        at,
        vec![w1(), w2()],
        "each member is told at its own body, the DJ and the dancer"
    );
    for (_, cause, thing, why, next) in &told {
        assert!(
            matches!(cause, Cause::Intent(_)),
            "caused by the DJ's stop: {cause:?}"
        );
        assert_eq!(thing.as_ref(), Some(&dance_floor().to_value()), "the floor");
        assert_eq!(
            why.as_ref(),
            Some(&Value::Text(name("eden:the_music_stopped")))
        );
        assert_eq!(next.as_ref(), Some(&Value::Text(name("souls:leave"))));
    }
    assert_eq!(told[0].1, told[1].1, "one cause");

    // Each leaves by its role's own leave: the DJ's, the dancer's.
    let leave = intent_bytes(
        w1(),
        3,
        "eden:stop_playing",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, t + 300, Some((t + 1, leave)));
    assert!(matches!(done, Some(Ok(_))), "the DJ leaves: {done:?}");
    let leave = intent_bytes(
        w2(),
        2,
        "eden:leave_the_dance",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, seated) = run_to(&world, t + 300, Some((t + 1, leave)));
    assert!(matches!(done, Some(Ok(_))), "the dancer leaves: {done:?}");
    let r = replay(&initial, &store);
    println!(
        "dance over: both left by tick {t}, seated {seated:?}, dancers {}, DJs {}, parents {:?} {:?}",
        dancers(&r),
        linked(&r, dance_floor(), "dj"),
        parent(&r, w1()),
        parent(&r, w2())
    );
    assert!(
        seated.is_empty(),
        "nobody on the floor's places: {seated:?}"
    );
    assert_eq!(
        (dancers(&r), linked(&r, dance_floor(), "dj")),
        (0, 0),
        "no role link left"
    );
    for w in [w1(), w2()] {
        assert_ne!(
            parent(&r, w).0,
            Some(dance_floor()),
            "{w:?} is off the floor"
        );
    }
    let walk = intent_bytes(w2(), 3, "eden:walk", Some(ground()), point(at2()));
    let (done, t, _) = run_to(&world, t + 600, Some((t + 1, walk)));
    assert!(
        matches!(done, Some(Ok(_))),
        "the dancer walks away, free: {done:?}"
    );
    assert_eq!(told_over(&store).len(), 2, "told once");
    let still = ran(&world, t + 20).still;
    assert!(still, "the world reads still");
    world.stop();
}

/// #6929 review: the DJ playing, then (`dancer_first`) a dancer still on its way to its place or dancing its turn, its
/// `dancer` link not yet written, when the DJ stops the music; or (not `dancer_first`) a dancer who joins after the
/// stop, while the DJ, told, still holds the deck. Either way the dancer is told once, and leaves free.
fn dancer_mid_join_or_late(tag: &str, dancer_first: bool) {
    let (world, store, initial, _) = hall_world(
        tag,
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let play = intent_bytes(
        w1(),
        1,
        "eden:play_the_deck",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, mut t, _) = run_to(&world, 900, Some((1, play)));
    assert!(matches!(done, Some(Ok(_))), "{tag}: the DJ plays: {done:?}");
    let join = intent_bytes(
        w2(),
        1,
        "eden:join_the_dance",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let stop = intent_bytes(
        w1(),
        2,
        "eden:stop_the_music",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    if dancer_first {
        // 2 s into its join (50 ms a tick): walking to its place, nowhere near the end of its turn.
        let (_, at, _) = run_to(&world, t + 40, Some((t + 1, join)));
        assert_eq!(
            dancers(&replay(&initial, &store)),
            0,
            "{tag}: not yet a dancer"
        );
        let (done, at, _) = run_to(&world, at + 300, Some((at + 1, stop)));
        assert!(
            matches!(done, Some(Ok(_))),
            "{tag}: the music stops: {done:?}"
        );
        let told = told_over(&store);
        println!("{tag}: told at the stop {told:?}");
        assert_eq!(
            told.iter().map(|x| x.0).collect::<Vec<_>>(),
            vec![w1(), w2()],
            "the DJ, then the dancer still joining"
        );
        t = at;
        // Its join runs on to its end and writes its link: it is not told a second time.
        while dancers(&replay(&initial, &store)) == 0 {
            assert!(t < 4000, "{tag}: the join never ended");
            t = run_to(&world, t + 100, None).1;
        }
    } else {
        let (done, at, _) = run_to(&world, t + 300, Some((t + 1, stop)));
        assert!(
            matches!(done, Some(Ok(_))),
            "{tag}: the music stops: {done:?}"
        );
        assert_eq!(
            told_over(&store).len(),
            1,
            "{tag}: only the DJ holds a role"
        );
        let (done, at, _) = run_to(&world, at + 900, Some((at + 1, join)));
        assert!(
            matches!(done, Some(Ok(_))),
            "{tag}: a dancer joins after the stop: {done:?}"
        );
        t = at;
    }
    let told = told_over(&store);
    println!("{tag}: told {told:?}");
    assert_eq!(
        told.iter().filter(|x| x.0 == w2()).count(),
        1,
        "{tag}: the dancer is told once"
    );
    assert_eq!(
        told.iter().filter(|x| x.0 == w1()).count(),
        1,
        "{tag}: the DJ is told once"
    );
    let dancer = told.iter().find(|x| x.0 == w2()).unwrap();
    assert_eq!(
        dancer.3.as_ref(),
        Some(&Value::Text(name("eden:the_music_stopped")))
    );
    assert_eq!(dancer.4.as_ref(), Some(&Value::Text(name("souls:leave"))));
    assert_eq!(
        dancers(&replay(&initial, &store)),
        1,
        "{tag}: it holds its link"
    );
    let leave = intent_bytes(
        w2(),
        2,
        "eden:leave_the_dance",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, t + 300, Some((t + 1, leave)));
    assert!(
        matches!(done, Some(Ok(_))),
        "{tag}: the dancer leaves: {done:?}"
    );
    let leave = intent_bytes(
        w1(),
        3,
        "eden:stop_playing",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, seated) = run_to(&world, t + 300, Some((t + 1, leave)));
    assert!(
        matches!(done, Some(Ok(_))),
        "{tag}: the DJ leaves: {done:?}"
    );
    let r = replay(&initial, &store);
    assert!(
        seated.is_empty(),
        "{tag}: nobody on the floor's places: {seated:?}"
    );
    assert_eq!(
        (dancers(&r), linked(&r, dance_floor(), "dj")),
        (0, 0),
        "{tag}: no role link left"
    );
    let still = ran(&world, t + 20).still;
    assert!(still, "{tag}: the world reads still");
    world.stop();
}

#[test]
fn dance_a_dancer_still_joining_when_the_music_stops_is_told_once() {
    dancer_mid_join_or_late("dance-over-mid", true);
}

#[test]
fn dance_a_dancer_joining_after_the_music_stopped_is_told_as_it_joins() {
    dancer_mid_join_or_late("dance-over-late", false);
}

/// A dancer who leaves the floor by another act, here the pool table's `play` (a form of another thing), is no
/// longer one of the floor's dancers, from the tick it leaves its place; it is the table's player.
#[test]
fn dance_a_dancer_who_goes_to_play_pool_leaves_the_dance() {
    let (world, store, initial, _) = hall_world(
        "dance-pool",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let (done, t, seated) = join_the_dance(&world, w1(), 1, 0);
    assert!(matches!(done, Some(Ok(_))), "dancing: {done:?}");
    assert_eq!(seated, vec![(w1(), dance_floor())]);
    let play = intent_bytes(w1(), 2, "eden:play", Some(pool()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, t + 600, Some((t + 1, play)));
    let r = replay(&initial, &store);
    let (off, unlinked) = left_when(&initial, &store, w1(), dance_floor(), "dancer");
    println!(
        "dance then pool: play {done:?} by tick {t}, seated {seated:?}, dancers {}, players {}, off the floor at \
         {off:?}, its link ended at {unlinked:?}",
        dancers(&r),
        linked(&r, pool(), "player")
    );
    assert!(matches!(done, Some(Ok(_))), "playing: {done:?}");
    assert_eq!(seated, vec![(w1(), pool())]);
    assert_eq!(dancers(&r), 0, "no longer a dancer");
    assert_eq!(linked(&r, pool(), "player"), 1);
    assert!(off.is_some() && off == unlinked, "in the same tick");
    let still = ran(&world, t + 20).still;
    assert!(still, "the world reads still");
    world.stop();
}

/// The piano's `music` as `r` has it: its value's name, or `silent` (the entry's default) when never set.
fn music(r: &Replica) -> String {
    let n = r.tree().node(r.tree().handle(piano()).unwrap()).unwrap();
    match n.fields().get(&MUSIC) {
        Some(Value::Text(v)) => v.as_str().to_owned(),
        None => "eden:silent".to_owned(),
        Some(v) => format!("{v:?}"),
    }
}

/// #6608: a played thing falls silent when its player leaves it by another act than its own `stop`. A Soul plays the
/// piano (seated on its bench, linked `player`, `music` calm), then rises by the body's own rise: off the bench, its
/// link and the music end in the tick it leaves, so the second Soul's `play` (which needs `music` silent and no
/// player) is accepted and the piano plays again under it.
#[test]
fn i6608_a_played_thing_falls_silent_when_its_player_rises_and_the_next_soul_plays_it() {
    let (world, store, initial, _) = hall_world(
        "piano",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        false,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let play = intent_bytes(w1(), 1, "eden:play", Some(piano()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, 600, Some((1, play)));
    let r = replay(&initial, &store);
    println!(
        "#6608 play {done:?} by tick {t}, seated {seated:?}, players {}, music {}",
        linked(&r, piano(), "player"),
        music(&r)
    );
    assert!(matches!(done, Some(Ok(_))), "playing: {done:?}");
    assert_eq!(seated, vec![(w1(), piano())]);
    assert_eq!(linked(&r, piano(), "player"), 1);
    assert_eq!(music(&r), "eden:calm");

    let rise = intent_bytes(w1(), 2, "eden:rise", None, BTreeMap::new());
    let (done, t, seated) = run_to(&world, t + 300, Some((t + 1, rise)));
    let r = replay(&initial, &store);
    println!(
        "#6608 rise {done:?} by tick {t}, seated {seated:?}, players {}, music {}",
        linked(&r, piano(), "player"),
        music(&r)
    );
    assert!(matches!(done, Some(Ok(_))), "risen: {done:?}");
    assert!(seated.is_empty(), "off the bench: {seated:?}");
    assert_eq!(linked(&r, piano(), "player"), 0, "no longer its player");
    assert_eq!(music(&r), "eden:silent", "fallen silent");
    let (off, unlinked) = left_when(&initial, &store, w1(), piano(), "player");
    let mut silent = None;
    let mut s = initial.frozen();
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        if p.effects.is_empty() {
            continue;
        }
        let was = music(&s);
        s.apply(&p).expect("the log replays");
        if silent.is_none() && was == "eden:calm" && music(&s) == "eden:silent" {
            silent = p.effects.iter().map(|e| e.envelope.at).max();
        }
    }
    println!("#6608 off the bench at {off:?}, unlinked at {unlinked:?}, silent at {silent:?}");
    assert!(
        off.is_some() && off == unlinked && unlinked == silent,
        "in the same tick"
    );

    // The first Soul walks back to where it began, off the bench's stand point, so the next one's way to it is clear.
    let walk = intent_bytes(w1(), 3, "eden:walk", Some(ground()), point(at1()));
    let (done, t, _) = run_to(&world, t + 600, Some((t + 1, walk)));
    println!("#6608 the first Soul walks away: {done:?} by tick {t}");
    assert!(matches!(done, Some(Ok(_))), "walked away: {done:?}");

    let play = intent_bytes(w2(), 1, "eden:play", Some(piano()), BTreeMap::new());
    let (done, t, seated) = run_to(&world, t + 600, Some((t + 1, play)));
    let r = replay(&initial, &store);
    println!(
        "#6608 the next Soul's play {done:?} by tick {t}, seated {seated:?}, players {}, music {}",
        linked(&r, piano(), "player"),
        music(&r)
    );
    assert!(matches!(done, Some(Ok(_))), "the next Soul plays: {done:?}");
    assert_eq!(seated, vec![(w2(), piano())]);
    assert_eq!(linked(&r, piano(), "player"), 1, "one player, one link");
    assert_eq!(music(&r), "eden:calm");
    world.stop();
}

/// Where `body` is held: its thing, slot, and its pose in the slot's frame.
fn held_at(r: &Replica, body: Id) -> (Option<Id>, Option<u64>, Option<replica::tree::Place>) {
    let t = r.tree();
    let n = t.node(t.handle(body).expect("the body")).expect("the body");
    (n.parent(), n.slot(), n.place())
}

/// #6774: two Souls come from behind to the hall's audience floor (rows of eight facing its stage) and to a line of
/// five (a queue: an arrangement that is not the hall's), each by its entry's own form, nearest their back places.
/// Each takes the places in the arrangement's fill order (a walker is sent to the lowest free place): the first the
/// slot's point (the front row's middle, the line's head), the second the next (beside it in the front row, behind the
/// head in the line), as the entries' places list them; each held turned to its place's facing, so every listener
/// faces the stage within 5 degrees and the line its front. The same steps in a second world give the same digest.
fn arranged_places(tag: &str) -> [u8; 32] {
    let (world, store, initial, _) = hall_world(
        tag,
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let slots_of = |thing: Id, kind: &str| {
        import_eden::body_slots_of(
            thing,
            &pinned(kind),
            &BTreeMap::new(),
            &[(kind.to_owned(), entry(kind))],
        )
    };
    let audience = slots_of(audience_floor(), AUDIENCE)
        .into_iter()
        .find(|s| !s.more.is_empty())
        .expect("the audience's slot");
    let line = slots_of(queue(), QUEUE).remove(0);
    let mut t = 0;
    let mut n = 0;
    for (thing, form, slot) in [
        (audience_floor(), "eden:join_the_audience", &audience),
        (queue(), "test:join_the_line", &line),
    ] {
        n += 1;
        for soul in [w1(), w2()] {
            let join = intent_bytes(soul, n, form, Some(thing), BTreeMap::new());
            let (done, at, seated) = run_to(&world, t + 900, Some((t + 1, join)));
            println!("{tag}: {form} by {soul:?}: {done:?} by tick {at}, seated {seated:?}");
            assert!(matches!(done, Some(Ok(_))), "{form}: {done:?}");
            t = at;
        }
        let r = replay(&initial, &store);
        for (k, soul) in [w1(), w2()].into_iter().enumerate() {
            let (on, in_slot, place) = held_at(&r, soul);
            let place = place.expect("a place");
            assert_eq!(
                (on, in_slot),
                (Some(thing), Some(slot.slot)),
                "{form}: held in its slot"
            );
            let want = if k == 0 { Vec3::ZERO } else { slot.more[0] };
            assert_eq!(place.position, want, "{form}: place {k}, in the fill order");
            let turn = match slot.turns[k] {
                0 => Quat::IDENTITY,
                t => Quat::from_yaw_mdeg(t).expect("a turn"),
            };
            assert_eq!(place.orientation, turn, "{form}: turned its place's way");
        }
        // Each body's own turn, after its slot's front (the entry's `yaw_mdeg`; the thing is unturned), is the way it
        // faces in the world: every listener toward the stage, the line the slot's front.
        let (_, entry_slot) = at_of(
            if thing == audience_floor() {
                AUDIENCE
            } else {
                QUEUE
            },
            "slots",
            if thing == audience_floor() {
                "in_the_audience"
            } else {
                "in_line"
            },
        );
        let yaw = match entry_slot.get("yaw_mdeg") {
            Some(Json::Int(m)) => *m as i64,
            _ => 0,
        };
        for (k, soul) in [w1(), w2()].into_iter().enumerate() {
            let place = held_at(&r, soul).2.expect("a place");
            let way = place
                .orientation
                .rotate(Vec3::new(0, 0, 1_000_000))
                .and_then(|v| Quat::from_yaw_mdeg(yaw)?.rotate(v))
                .expect("a way");
            let (wx, wz) = (way.x as f64, way.z as f64);
            if thing == audience_floor() {
                let at = Vec3::new(
                    slot.at.x + place.position.x,
                    0,
                    slot.at.z + place.position.z,
                );
                let (stage, _) = at_of(AUDIENCE, "points", "stage");
                let (dx, dz) = ((stage.x - at.x) as f64, (stage.z - at.z) as f64);
                let cos = (wx * dx + wz * dz) / (wx.hypot(wz) * dx.hypot(dz));
                assert!(
                    cos > 5f64.to_radians().cos(),
                    "listener {k} faces the stage: cos {cos}"
                );
            } else {
                assert!(
                    wz > 0.999 * wx.hypot(wz),
                    "in line {k}, facing the line's front (+z): {way:?}"
                );
            }
        }
    }
    let end = ran(&world, t + 20);
    world.stop();
    end.state
}

#[test]
fn arranged_bodies_take_their_places_in_order_turned_their_way() {
    let first = arranged_places("arranged-1");
    let second = arranged_places("arranged-2");
    assert_eq!(first, second, "the same steps, the same world");
}

/// The `souls:member-gone` events in the log at `thing`, each with its changes' count and field 5 (the round over).
fn members_gone(store: &Mem, thing: Id) -> Vec<(usize, Option<Value>)> {
    let mut out = Vec::new();
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() == "souls:member-gone"
                    && ev.fields.get(&1) == Some(&thing.to_value())
                {
                    out.push((ev.changes.len(), ev.fields.get(&5).cloned()));
                }
            }
        }
    }
    out
}

/// #6485: a member whose agent goes away while it holds the turn holds up no round. Two Souls join a story circle and
/// the first begins; its client goes away (#5378's away rule, here 1 s) and the world takes it out as the circle's own
/// `leave` would: the turn passes to the other member, told `souls:member-gone` (the turn moved, the round goes on),
/// and the round goes on with the one left. Then the last member goes away holding the turn: the turn is taken down
/// and `souls:member-gone` says the round is over. Its body is never moved. Read again from its log, the world is the
/// same.
#[test]
fn i6485_an_away_turn_holder_passes_the_turn_on_and_the_last_ends_the_round() {
    const GONE: replica::time::Micros = 1_000_000;
    const TICKS: i64 = 20; // GONE at 50 ms a tick
    let (world, store, initial, _) = hall_gone("turns", true, Mem::default(), GONE, None);
    let tell = |rows: Vec<(Id, bool)>, whole: bool| {
        world
            .events
            .send(answers::Event::Presence(1, rows, whole))
            .unwrap();
    };
    tell(vec![(w1(), true), (w2(), true)], true);
    let circle = circle_of_turns();
    let act = |soul: Id, seq: u64, form: &str, t: i64| {
        let bytes = intent_bytes(soul, seq, form, Some(circle), BTreeMap::new());
        // #7914: a join from beyond the circle's reach (the second Soul, 4.8 m off) walks to it first.
        let (done, t, _) = run_to(&world, t + 200, Some((t + 1, bytes)));
        assert!(matches!(done, Some(Ok(_))), "{form}: {done:?}");
        t
    };
    let t = act(w1(), 1, "test:join", 0);
    let t = act(w2(), 1, "test:join", t);
    let t = act(w1(), 2, "test:begin", t);
    let holder = |r: &Replica| -> Vec<Id> {
        r.tree()
            .links_at(circle)
            .iter()
            .filter(|e| r.tree().ty(e).as_str().ends_with(":teller"))
            .map(|e| e.other)
            .collect()
    };
    let r = replay(&initial, &store);
    assert_eq!(holder(&r), vec![w1()], "the first tells");
    assert_eq!(linked(&r, circle, ":member"), 2);
    let w1_at = at(&r, w1());

    // The holder's agent goes away mid-turn: after the time, the turn is the other member's.
    tell(vec![(w1(), false)], false);
    let (_, t, _) = run_to(&world, t + TICKS - 2, None);
    assert_eq!(
        holder(&replay(&initial, &store)),
        vec![w1()],
        "held within the time"
    );
    let (_, t, _) = run_to(&world, t + TICKS + 20, None);
    let r = replay(&initial, &store);
    println!(
        "#6485 away holder: tick {t}, teller {:?}, members {}",
        holder(&r),
        linked(&r, circle, ":member")
    );
    assert_eq!(holder(&r), vec![w2()], "the turn passed on");
    assert_eq!(linked(&r, circle, ":member"), 1, "the away member is out");
    assert_eq!(at(&r, w1()), w1_at, "its body is not moved");
    assert_eq!(
        members_gone(&store, circle),
        vec![(2, Some(Value::Uint(0)))],
        "told once, on the pass: its turn taken down and the next linked; the round goes on"
    );

    // The round goes on with the one left: its pass gives the turn back to itself.
    let t = act(w2(), 2, "test:pass", t);
    assert_eq!(holder(&replay(&initial, &store)), vec![w2()]);

    // The last member goes away holding the turn: taken down, and the round is over.
    tell(vec![(w2(), false)], false);
    let (_, t, _) = run_to(&world, t + 2 * TICKS + 20, None);
    let r = replay(&initial, &store);
    println!(
        "#6485 last away: tick {t}, teller {:?}, members {}",
        holder(&r),
        linked(&r, circle, ":member")
    );
    assert_eq!(holder(&r), Vec::<Id>::new(), "nobody holds the turn");
    assert_eq!(linked(&r, circle, ":member"), 0);
    let gone = members_gone(&store, circle);
    assert_eq!(gone.len(), 2, "told once more: {gone:?}");
    assert_eq!(gone[1], (1, Some(Value::Uint(1))), "the round is over");
    world.stop();
}

/// #6482: a role's part, kept running by the world on the dance floor.
#[path = "role_part.rs"]
mod role_part;

#[path = "entry_end.rs"]
mod entry_end;

/// #7943: a near role's member off its seat.
#[path = "near_member.rs"]
mod near_member;

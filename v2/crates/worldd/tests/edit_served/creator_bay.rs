//! A creator places a built deck bay (racks, lane C): a place into a bay's slot makes the joints a Soul's `part:put`
//! into that slot makes (`worldd::edit_joins`): every joint its plan lists between that place and a filled one,
//! whichever of the two lists it (E209), so one batch that places the camp's deck kinds is accepted and joined the same
//! whatever its order, and one that places beams with no frame is refused `support.none`, naming the beam's operation,
//! its kind and its slot. On the two-bay row (`mars:deck_row_2`, E209) one batch places the plan and the whole
//! building, and the world writes the row's facts (`F_WAITS`, `F_BRACED`) right after each creator's edit.
use super::deck::{body_on, refused_as};
use super::*;
use std::collections::BTreeSet;

/// N2's test world with an empty deck bay of the camp's kinds (`content/kinds/construction/deck_bay.json`) at its
/// site when `seeded` (else the site is empty), the construction kinds its entries. Returns the facts and the bay's
/// slot numbers, by name.
pub(super) fn plan_world(d: &Path, seeded: bool) -> (String, BTreeMap<String, u64>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    for f in std::fs::read_dir(root.join("construction")).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_some_and(|x| x == "json") {
            std::fs::copy(&p, entries.join(p.file_name().unwrap())).unwrap();
        }
    }
    std::fs::copy(
        root.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    let text = std::fs::read_to_string(root.join("construction/deck_bay.json")).unwrap();
    let kind = replica::kinds::entry::entry_to_kind(&text).unwrap();
    let mut kinds = replica::kinds::Kinds::default();
    kinds.load(&[("deck_bay", kind.as_str())]);
    let def = kinds
        .admits()
        .into_keys()
        .find_map(|k| {
            kinds
                .get(&k)
                .filter(|d| d.name.as_str().starts_with("mars:deck_bay@"))
        })
        .expect("the deck bay's kind");
    let slots: Vec<(u64, String, [i64; 3])> = def
        .slots
        .iter()
        .map(|(n, s)| {
            (
                *n,
                s.name.as_ref().unwrap().as_str().to_owned(),
                s.at_mm.unwrap_or([0, 0, 0]),
            )
        })
        .collect();
    let numbers = slots.iter().map(|s| (s.1.clone(), s.0)).collect();
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    let ints = |v: &[i64]| json::Value::Arr(v.iter().map(|&x| num(x)).collect());
    let refs = [
        ("testworld-deck-bay@1", "mars:deck_bay"),
        ("testworld-frame-12ft@1", "mars:rack_upright_12ft"),
        ("testworld-deck-beam@1", "mars:deck_beam"),
        ("testworld-two-by-four@1", "mars:two_by_four"),
        ("testworld-plywood-sheet@1", "mars:plywood_sheet"),
        ("testworld-stair-flight@1", "mars:stair_flight"),
    ];
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => {
                for (r, name) in refs {
                    a.push(json::Value::Obj(vec![
                        ("ref".into(), json::Value::s(r)),
                        (
                            "hash".into(),
                            json::Value::s(&replica::encode::to_hex(&replica::ids::sha256(
                                format!("souls/testworld/{r}").as_bytes(),
                            ))),
                        ),
                        ("name".into(), json::Value::s(name)),
                        ("form".into(), json::Value::s("point")),
                    ]));
                }
            }
            ("things", json::Value::Arr(a)) if seeded => {
                let rows = slots
                    .iter()
                    .map(|(n, _, at)| {
                        json::Value::Obj(vec![
                            ("n".into(), num(*n as i64)),
                            ("at".into(), ints(at)),
                            ("yaw".into(), num(0)),
                            ("capacity".into(), num(1)),
                        ])
                    })
                    .collect();
                a.push(json::Value::Obj(vec![
                    ("id".into(), json::Value::s("deck-bay")),
                    ("def".into(), json::Value::s(refs[0].0)),
                    ("ref".into(), json::Value::s(refs[0].0)),
                    ("parent".into(), json::Value::Null),
                    ("pose".into(), ints(&[x, 0, z, 0])),
                    ("scale_ppm".into(), num(1_000_000)),
                    ("name".into(), json::Value::s("deck-bay")),
                    ("slots".into(), json::Value::Arr(rows)),
                ]));
            }
            _ => {}
        }
    }
    (f.to_json(), numbers)
}

/// The deck bay's parts in the order a crew builds it: `(kind, slot)`.
pub(super) const BUILT: [(&str, &str); 14] = [
    ("mars:rack_upright_12ft", "upright_a"),
    ("mars:rack_upright_12ft", "upright_b"),
    ("mars:deck_beam", "beam_low_l"),
    ("mars:deck_beam", "beam_low_r"),
    ("mars:deck_beam", "beam_high_l"),
    ("mars:deck_beam", "beam_high_r"),
    ("mars:two_by_four", "j1"),
    ("mars:two_by_four", "j2"),
    ("mars:two_by_four", "j3"),
    ("mars:two_by_four", "j4"),
    ("mars:two_by_four", "j5"),
    ("mars:plywood_sheet", "s1"),
    ("mars:plywood_sheet", "s2"),
    ("mars:stair_flight", "stair"),
];

/// A served world with an empty deck bay, its creator signed in through a gateway: the world, the server, the
/// creator's connection and actor, the bay, its slots and the served kinds' full names by plain name.
struct Site {
    w: Seeded,
    _s: Served,
    socket: PathBuf,
    maker: Ws,
    actor: Actor,
    bay: Id,
    slots: BTreeMap<String, u64>,
    kinds: BTreeMap<String, Name>,
}

impl Site {
    async fn serve(tag: &str) -> Site {
        Site::serve_souls(tag, 1).await
    }

    async fn serve_souls(tag: &str, souls: u64) -> Site {
        Site::serve_plan(tag, souls, true).await
    }

    /// [`Site::serve_souls`], its deck bay seeded only when `seeded`; else `bay` is the root (no bay), for a batch
    /// that places its own plan.
    async fn serve_plan(tag: &str, souls: u64, seeded: bool) -> Site {
        let d = scratch(tag);
        let (facts, slots) = plan_world(&d, seeded);
        let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
        let w = seed_entries(
            &d,
            &facts,
            souls,
            ((x - 4_000) / 1000, (z - 5_000) / 1000),
            Some(&d.join("entries")),
        );
        let (c, actor) = creator(0xc5);
        static_creator(&w, c);
        let socket = d.join("s");
        let s = serve_with(&w, &socket, None);
        s.line("listening ", 120);
        let (url, tokens) = gateway(&socket, &[actor]).await;
        let maker = sign_in(&url, &tokens[0]).await;
        let bay = match seeded {
            true => import_eden::load(&facts).unwrap().nodes["deck-bay"],
            false => w.root,
        };
        let (_, rules) = served_copy(&w);
        let kinds = rules
            .kinds
            .keys()
            .filter(|k| k.starts_with("mars:"))
            .map(|k| {
                let plain = replica::world_model::plain(k).to_owned();
                (plain, Name::new(k).unwrap())
            })
            .collect();
        Site {
            w,
            _s: s,
            socket,
            maker,
            actor,
            bay,
            slots,
            kinds,
        }
    }

    /// A place of `kind` into the bay's `slot`, named `name` in the batch.
    fn place(&self, name: u64, kind: &str, slot: &str) -> Op {
        Op::Place {
            name,
            kind: self.kinds[kind].clone(),
            parent: Ref::Node(self.bay),
            at: Spot {
                slot: Some(self.slots[slot]),
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }
    }

    /// [`Site::edit`] as the next of `sequence`, planned on the served copy as it is now (its version the edit's
    /// basis: an edit that reads a part placed since an older basis is `edit.stale`), asked again (for at most 10 s)
    /// while the world answers `edit.stale`: the world writes an assembly's facts right after each edit.
    async fn edit_next(&mut self, sequence: &mut u64, ops: Vec<Op>) -> Got {
        for _ in 0..20 {
            *sequence += 1;
            let planned = served_copy(&self.w).0.version();
            let bytes = edit_batch_intent(&self.w, self.actor, *sequence, planned, ops.clone());
            let (got, _) = send(&mut self.maker, bytes).await;
            println!("the batch: {got:?}");
            if got.reason != "edit.stale" {
                return got;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        panic!("the edit stayed stale")
    }

    /// The creator's undo or redo (`asked`), the next of `sequence`, planned on the served copy as it is; accepted.
    async fn ask(&mut self, sequence: &mut u64, what: &str, asked: Asked) {
        *sequence += 1;
        let planned = served_copy(&self.w).0.version();
        let bytes = asked_intent(&self.w, self.actor, *sequence, planned, &asked);
        let (got, _) = send(&mut self.maker, bytes).await;
        println!("{what}: {got:?}");
        assert_eq!(got.kind, 1, "{what}: {got:?}");
    }

    async fn edit(&mut self, sequence: u64, ops: Vec<Op>) -> Got {
        let bytes = edit_batch_intent(&self.w, self.actor, sequence, 0, ops);
        let (got, _) = send(&mut self.maker, bytes).await;
        println!("the batch: {got:?}");
        got
    }
}

/// Lane C: the creator places the whole deck bay in one batch, in the order a crew builds it, and it is accepted. Each
/// part is joined as a Soul's put joins it, as the plan lists (E209): a beam to both frames, a joist to the two 1.8 m
/// beams it lies on, a sheet to the three joists its place names, the stair to the one beam it hooks; the frames stand
/// braced at both levels.
#[tokio::test(flavor = "multi_thread")]
async fn a_creators_batch_places_the_whole_deck_bay_joined_as_a_crew_builds_it() {
    let mut site = Site::serve("creator-bay").await;
    let ops: Vec<Op> = BUILT
        .iter()
        .enumerate()
        .map(|(k, (kind, slot))| site.place(k as u64 + 1, kind, slot))
        .collect();
    let got = site.edit(1, ops).await;
    assert_eq!(got.kind, 1, "the built bay is accepted: {got:?}");
    let part = |k: usize| got.names[&(k as u64 + 1)];
    let (copy, _) = served_copy(&site.w);
    let t = copy.tree();
    for (k, (kind, slot)) in BUILT.iter().enumerate() {
        let id = part(k);
        let n = t.node(t.handle(id).unwrap()).unwrap();
        assert_eq!(n.parent(), Some(site.bay), "{slot} in the bay");
        assert_eq!(n.slot(), Some(site.slots[*slot]), "{kind} in {slot}");
    }
    let joined = |k: usize| -> BTreeSet<Id> {
        let id = part(k);
        t.links_at(id)
            .iter()
            .filter(|e| t.ty(e).as_str().contains("joint"))
            .filter_map(|e| t.link(e.link))
            .filter(|(_, ends, ..)| ends[0] == id)
            .map(|(_, ends, ..)| ends[1])
            .collect()
    };
    let frames = BTreeSet::from([part(0), part(1)]);
    for (k, built) in BUILT.iter().enumerate().take(6).skip(2) {
        assert_eq!(joined(k), frames, "{} joins both frames", built.1);
    }
    let high = BTreeSet::from([part(4), part(5)]);
    for (k, built) in BUILT.iter().enumerate().take(11).skip(6) {
        assert_eq!(joined(k), high, "{} rests on the two 1.8 m beams", built.1);
    }
    // E209: a sheet the three joists its place names (j1 to j3, j3 to j5), not all five.
    for (k, joists) in [(11, [6, 7, 8]), (12, [8, 9, 10])] {
        assert_eq!(
            joined(k),
            joists.map(part).into(),
            "{} rests on the joists its place names",
            BUILT[k].1
        );
    }
    // E209: the stair the one beam it hooks (beam_high_l), not all four.
    assert_eq!(
        joined(13),
        BTreeSet::from([part(4)]),
        "the stair joins the beam it hooks"
    );
    assert!(
        joined(0).is_empty() && joined(1).is_empty(),
        "a frame joins nothing itself"
    );
}

/// E209: a batch that places the beams before the frames is joined the same: each frame, placed after them, joins the
/// beams its place is listed with, so every beam joins both frames, each pair once, and the batch is accepted.
#[tokio::test(flavor = "multi_thread")]
async fn a_creators_batch_with_the_beams_before_the_frames_is_joined_the_same() {
    let mut site = Site::serve("creator-bay-order").await;
    let order = [2, 3, 4, 5, 0, 1];
    let ops: Vec<Op> = order
        .iter()
        .enumerate()
        .map(|(k, b)| site.place(k as u64 + 1, BUILT[*b].0, BUILT[*b].1))
        .collect();
    let got = site.edit(1, ops).await;
    assert_eq!(got.kind, 1, "beams then frames, accepted: {got:?}");
    let (copy, _) = served_copy(&site.w);
    let t = copy.tree();
    let id = |k: usize| got.names[&(k as u64 + 1)];
    let (beams, frames) = ((0..4).map(id).collect::<Vec<_>>(), [id(4), id(5)]);
    let pairs: Vec<(Id, Id)> = frames
        .iter()
        .flat_map(|f| {
            t.links_at(*f)
                .iter()
                .filter(|e| t.ty(e).as_str() == "mars:joint")
                .filter_map(|e| t.link(e.link))
                .map(|(_, ends, ..)| (ends[0], ends[1]))
                .collect::<Vec<_>>()
        })
        .collect();
    println!("the frames' joints: {pairs:?}");
    for f in frames {
        let on: BTreeSet<Id> = pairs
            .iter()
            .filter(|(a, _)| *a == f)
            .map(|(_, b)| *b)
            .collect();
        assert_eq!(
            on,
            beams.iter().copied().collect(),
            "a frame joins the four beams"
        );
    }
    assert_eq!(pairs.len(), 8, "each beam and frame joined once");
}

/// Lane C: a batch that places beams with no frame leaves them joined to nothing, and is refused `support.none`,
/// naming the first beam's operation, its kind and its slot. Nothing is placed.
#[tokio::test(flavor = "multi_thread")]
async fn a_creators_batch_of_beams_with_no_frame_is_refused_naming_the_beam() {
    let mut site = Site::serve("creator-bay-beams").await;
    let ops: Vec<Op> = (2..6)
        .enumerate()
        .map(|(k, b)| site.place(k as u64 + 1, BUILT[b].0, BUILT[b].1))
        .collect();
    let got = site.edit(1, ops).await;
    refused_as(&got, "support.none", "beams with no frame");
    assert!(
        got.detail.contains("operation 0 (mars:deck_beam in slot"),
        "names the first beam's operation, kind and slot: {got:?}"
    );
    assert!(got.detail.contains("would hang by nothing"), "{got:?}");
    let (copy, _) = served_copy(&site.w);
    let t = copy.tree();
    assert!(
        t.children(t.handle(site.bay).unwrap())
            .unwrap_or(&[])
            .is_empty(),
        "nothing placed"
    );
}

/// A joint the batch names itself (`place --joins`, a batch place's "joins"): a bare link from the placed part.
fn joint(name: u64, from: u64, to: Ref) -> Op {
    Op::Link {
        name,
        ty: Name::new("mars:joint").unwrap(),
        ends: [Ref::New(from), to],
        owner: replica::world_model::End::First,
        field: 0,
        row: Vec::new(),
        door: None,
        bare: true,
    }
}

/// Lane C: joints a batch names are its own, never filtered, as `part:put --joins`: a joist named onto the two 0.5 m
/// beams rests on them, not on the 1.8 m beams its level would give. A named joint whose kinds' connectors do not
/// mate is refused `connectors-do-not-mate`, and a bare link that writes a field is refused `edit.link`.
#[tokio::test(flavor = "multi_thread")]
async fn a_creators_named_joins_are_kept_unfiltered_and_checked_as_a_puts() {
    let mut site = Site::serve("creator-bay-named").await;
    let mut ops: Vec<Op> = BUILT[..7]
        .iter()
        .enumerate()
        .map(|(k, (kind, slot))| site.place(k as u64 + 1, kind, slot))
        .collect();
    // The joist (name 7) named onto the low beams (names 3 and 4).
    ops.push(joint(20, 7, Ref::New(3)));
    ops.push(joint(21, 7, Ref::New(4)));
    let got = site.edit(1, ops.clone()).await;
    assert_eq!(got.kind, 1, "named joins accepted: {got:?}");
    let (copy, _) = served_copy(&site.w);
    let t = copy.tree();
    let joist = got.names[&7];
    let on: BTreeSet<Id> = t
        .links_at(joist)
        .iter()
        .filter_map(|e| t.link(e.link))
        .filter(|(ty, ends, ..)| ty.as_str() == "mars:joint" && ends[0] == joist)
        .map(|(_, ends, ..)| ends[1])
        .collect();
    assert_eq!(
        on,
        BTreeSet::from([got.names[&3], got.names[&4]]),
        "on the low beams, unfiltered"
    );
    drop(copy);

    // A beam named onto another beam: their connectors do not mate.
    let mut site = Site::serve("creator-bay-mate").await;
    let mut ops: Vec<Op> = BUILT[..4]
        .iter()
        .enumerate()
        .map(|(k, (kind, slot))| site.place(k as u64 + 1, kind, slot))
        .collect();
    ops.push(joint(20, 4, Ref::New(3)));
    let got = site.edit(1, ops.clone()).await;
    refused_as(&got, "connectors-do-not-mate", "a beam named onto a beam");

    // A bare link writes no field.
    ops.pop();
    let mut bad = joint(20, 4, Ref::New(1));
    if let Op::Link { field, .. } = &mut bad {
        *field = 9;
    }
    ops.push(bad);
    let got = site.edit(2, ops).await;
    refused_as(&got, "edit.link", "a bare link with a field");
}

/// The floors a placed part holds (the import's, or a creator's place's ways): `(floor, its level, ground only while
/// joined)`.
fn floors_of(w: &Seeded, part: Id) -> Vec<(Id, i64, bool)> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    t.children(t.handle(part).unwrap())
        .unwrap_or(&[])
        .iter()
        .filter_map(|h| t.node(*h))
        .filter(|n| replica::world_model::plain(n.kind().as_str()) == sim::ground::scene::FLOOR)
        .map(|n| {
            let level = match n.fields().get(&import_eden::F_LEVEL) {
                Some(Value::Uint(l)) => *l as i64,
                _ => -1,
            };
            (
                n.id(),
                level,
                n.fields().contains_key(&import_eden::F_WHILE_JOINED),
            )
        })
        .collect()
}

/// Lane C: a creator-placed bay is walked as a seeded one is. Its parts bring the floors and the stair and ladder
/// rows their kinds declare (as the import gives a seeded thing), so after the creator places the whole deck bay in
/// one batch, a Soul walks from the open ground up the stair onto the first sheet's top, and another climbs frame 2's
/// outer ladder onto the second's.
#[tokio::test(flavor = "multi_thread")]
async fn a_soul_walks_up_a_creator_placed_bays_stair_and_another_climbs_its_frame() {
    let mut site = Site::serve_souls("creator-bay-walk", 2).await;
    let ops: Vec<Op> = BUILT
        .iter()
        .enumerate()
        .map(|(k, (kind, slot))| site.place(k as u64 + 1, kind, slot))
        .collect();
    let got = site.edit(1, ops).await;
    assert_eq!(got.kind, 1, "the built bay is accepted: {got:?}");
    let part = |k: usize| got.names[&(k as u64 + 1)];
    let (sheet, _flight) = (part(11), part(13));
    let deck = floors_of(&site.w, sheet);
    let deck = deck
        .iter()
        .find(|f| f.1 == 1)
        .expect("the sheet's top, a floor")
        .0;
    let g = site.w.ground;
    let mut hands: Vec<Hand> = site
        .w
        .souls
        .iter()
        .map(|s| Hand::new(&site.socket, &site.w, *s))
        .collect();
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let at = |dx: i64, dz: i64| v3((x + dx) * 1000, 0, (z + dz) * 1000);

    // Soul 1 to the flight's foot (west of the bay, its top at the sheets' west edge), then up onto the first sheet's
    // top, past the stair's top.
    hands[0].walk_to(g, at(-4_500, -717));
    let e = socket_end(&mut hands[0].s);
    assert_eq!(e.kind, 1, "Soul 1 to the flight's foot: {e:?}");
    let to = BTreeMap::from([(1, Value::Array(vec![int(400_000), int(19_000), int(0)]))]);
    hands[0].send("eden:walk", deck, to);
    let e = socket_end(&mut hands[0].s);
    println!("Soul 1 up the stair onto the deck: {e:?}");
    assert_eq!(e.kind, 1, "up the stair onto the deck: {e:?}");
    let (on, p) = body_on(&site.w, body_of(&site.w, site.w.souls[0]));
    assert_eq!((on, p.y), (deck, 19_000), "on the sheet's top");

    // Soul 2 climbs frame 2's outer ladder (frame 2 stands at the bay's +z end) onto the second sheet's deck, 0.3 m in
    // from its south edge, clear of Soul 1 (N14: a frame has no standing place of its own; its ladder's top lands on
    // the deck).
    let deck2 = floors_of(&site.w, part(12))
        .iter()
        .find(|f| f.1 == 1)
        .expect("the second sheet's top, a floor")
        .0;
    hands[1].walk_to(g, at(0, 3_900));
    let e = socket_end(&mut hands[1].s);
    assert_eq!(e.kind, 1, "Soul 2 outside frame 2: {e:?}");
    let climber = body_of(&site.w, site.w.souls[1]);
    let before = rows_of(&site.w, climber).len();
    let to = BTreeMap::from([(1, Value::Array(vec![int(0), int(19_000), int(288_000)]))]);
    hands[1].send("eden:walk", deck2, to);
    let e = socket_end(&mut hands[1].s);
    println!("Soul 2 climbs frame 2 onto the deck: {e:?}");
    assert_eq!(e.kind, 1, "the climb ends on the deck: {e:?}");
    let (on, p) = body_on(&site.w, body_of(&site.w, site.w.souls[1]));
    assert_eq!((on, p.y), (deck2, 19_000), "on the second sheet's top");
    // Its way was frame 2's ladder, not the stair: on the way up it is on the rung line, 0.37 m out from the frame's
    // rung plane (z +1448 in the bay), between its posts.
    let (copy, _) = served_copy(&site.w);
    let t = copy.tree();
    let gh = t.handle(g).unwrap();
    let rising: Vec<Vec3> = rows_of(&site.w, climber)[before..]
        .iter()
        .map(|(node, p)| {
            sim::ground::scene::xform_to(t, t.handle(*node).unwrap(), gh)
                .unwrap()
                .point(*p)
                .unwrap()
        })
        .filter(|w| w.y > 0 && w.y < 1_800_000)
        .collect();
    assert!(rising.len() > 10, "rows on the rungs: {}", rising.len());
    for w in &rising {
        let (dx, dz) = (w.x - x * 1000, w.z - (z + 1_448 + 38 + 330) * 1000);
        assert!(
            dz.abs() <= 30_000 && dx.abs() <= 534_000,
            "on frame 2's rung line: {w:?}"
        );
    }
}

/// Lane C: nothing is placed onto a Soul. A stair flight placed on the open ground with a Soul standing in its tread
/// lane (between its stringers, where the flight's own walk boxes leave the way open) is refused `edit.would-bury`,
/// naming the Soul, and nothing is placed.
#[tokio::test(flavor = "multi_thread")]
async fn a_flight_placed_where_a_soul_stands_in_its_tread_lane_is_refused() {
    let mut site = Site::serve_souls("creator-bay-bury", 1).await;
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let g = site.w.ground;
    let mut hand = Hand::new(&site.socket, &site.w, site.w.souls[0]);
    // 4 m west of the bay, the Soul where the flight's lane will be.
    let at = v3((x - 4_000) * 1000, 0, (z - 717) * 1000);
    hand.walk_to(g, at);
    let e = socket_end(&mut hand.s);
    assert_eq!(e.kind, 1, "the Soul to the place: {e:?}");
    let body = body_of(&site.w, site.w.souls[0]);
    let (_, feet) = body_on(&site.w, body);
    let ops = vec![Op::Place {
        name: 1,
        kind: site.kinds["mars:stair_flight"].clone(),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: v3(feet.x + 300_000, 0, feet.z),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }];
    let got = site.edit(1, ops).await;
    refused_as(
        &got,
        "edit.would-bury",
        "a flight placed on a standing Soul",
    );
    let body = body_of(&site.w, site.w.souls[0]);
    assert!(
        got.detail.contains(&replica::world_model::show(body)),
        "names the Soul: {got:?}"
    );
    let (copy, _) = served_copy(&site.w);
    let t = copy.tree();
    assert!(
        t.children(t.handle(site.bay).unwrap())
            .unwrap_or(&[])
            .is_empty(),
        "nothing placed"
    );
}

/// #6136: a thing that borrows a kind (field 27) is judged by that kind's bounds however it comes to borrow it, and
/// a borrowed kind over an explicitly empty field 12 (a labelled part: no walk box) buries no one. With a Soul
/// standing where a stair flight's tread lane would be, and two boxes of a kind with no bounds (one there, one 5 m
/// away): a set of the near box's field 27 to the flight is refused `edit.would-bury`, naming the Soul, and leaves no
/// field 27; the same set on the far box is accepted; a box placed there borrowing the flight is refused, and with an
/// empty field 12 accepted.
#[tokio::test(flavor = "multi_thread")]
async fn a_borrowed_kind_is_judged_as_placed_and_an_empty_field_12_buries_no_one() {
    let mut site = Site::serve_souls("creator-bay-borrow", 1).await;
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let g = site.w.ground;
    let mut hand = Hand::new(&site.socket, &site.w, site.w.souls[0]);
    let at = v3((x - 4_000) * 1000, 0, (z - 717) * 1000);
    hand.walk_to(g, at);
    let e = socket_end(&mut hand.s);
    assert_eq!(e.kind, 1, "the Soul to the place: {e:?}");
    let body = body_of(&site.w, site.w.souls[0]);
    let (_, feet) = body_on(&site.w, body);
    let (_, rules) = served_copy(&site.w);
    let boxed = Name::new(
        rules
            .kinds
            .keys()
            .find(|k| replica::world_model::plain(k) == "testworld:box")
            .expect("the box kind"),
    )
    .unwrap();
    let flight = || Value::Text(Name::new("mars:stair_flight").unwrap());
    let a_box = |name: u64, position: Vec3, fields: BTreeMap<u64, Value>| Op::Place {
        name,
        kind: boxed.clone(),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields,
    };
    let (here, away) = (
        v3(feet.x + 300_000, 0, feet.z),
        v3(feet.x - 5_000_000, 0, feet.z),
    );
    let mut sequence = 0;
    let got = site
        .edit_next(
            &mut sequence,
            vec![
                a_box(1, here, BTreeMap::new()),
                a_box(2, away, BTreeMap::new()),
            ],
        )
        .await;
    assert_eq!(got.kind, 1, "two boxes of no bounds: {got:?}");
    let (near, far) = (got.names[&1], got.names[&2]);
    let set = |node: Id| Op::Set {
        node: Ref::Node(node),
        field: 27,
        to: flight(),
    };
    let got = site.edit_next(&mut sequence, vec![set(near)]).await;
    refused_as(
        &got,
        "edit.would-bury",
        "the near box set to borrow the flight",
    );
    assert!(
        got.detail.contains(&replica::world_model::show(body)),
        "names the Soul: {got:?}"
    );
    let field_27 = |w: &Seeded, node: Id| {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        t.node(t.handle(node).unwrap())
            .unwrap()
            .fields()
            .get(&27)
            .cloned()
    };
    assert_eq!(
        field_27(&site.w, near),
        None,
        "the refused set wrote nothing"
    );
    let got = site.edit_next(&mut sequence, vec![set(far)]).await;
    assert_eq!(got.kind, 1, "the far box set to borrow the flight: {got:?}");
    assert_eq!(
        field_27(&site.w, far),
        Some(flight()),
        "the far box borrows the flight"
    );
    let got = site
        .edit_next(
            &mut sequence,
            vec![a_box(1, here, BTreeMap::from([(27, flight())]))],
        )
        .await;
    refused_as(
        &got,
        "edit.would-bury",
        "a box placed on the Soul borrowing the flight",
    );
    let got = site
        .edit_next(
            &mut sequence,
            vec![a_box(
                1,
                here,
                BTreeMap::from([(27, flight()), (12, Value::Array(Vec::new()))]),
            )],
        )
        .await;
    assert_eq!(
        got.kind, 1,
        "a part on the Soul borrowing the flight, its field 12 empty: {got:?}"
    );
    // A thing's own kind's bounds are judged whatever it borrows: a drawn flight, its field 12 empty, borrowing
    // itself or a kind with no entry, is refused on the Soul.
    for lent in [flight(), Value::Text(Name::new("testworld:box").unwrap())] {
        let flown = Op::Place {
            name: 1,
            kind: site.kinds["mars:stair_flight"].clone(),
            parent: Ref::Node(g),
            at: Spot {
                slot: None,
                position: here,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: g,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::from([(27, lent), (12, Value::Array(Vec::new()))]),
        };
        let got = site.edit_next(&mut sequence, vec![flown]).await;
        refused_as(
            &got,
            "edit.would-bury",
            "a flight on the Soul, its field 12 empty, borrowing a kind",
        );
    }
    // A field 12 emptied later in the batch does not count: the place borrowing the flight with no field 12 of its
    // own brings the flight's floors and stair, so it is judged by the flight's bounds and refused.
    let hall = Name::new(
        rules
            .kinds
            .keys()
            .find(|k| replica::world_model::plain(k) == "testworld:hall")
            .expect("the hall kind"),
    )
    .unwrap();
    let got = site
        .edit_next(
            &mut sequence,
            vec![
                Op::Place {
                    name: 1,
                    kind: hall,
                    parent: Ref::Node(g),
                    at: Spot {
                        slot: None,
                        position: here,
                        orientation: Quat::IDENTITY,
                        support: Support::Surface {
                            surface: g,
                            height: 0,
                        },
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::from([(27, flight())]),
                },
                Op::Set {
                    node: Ref::New(1),
                    field: 12,
                    to: Value::Array(Vec::new()),
                },
            ],
        )
        .await;
    refused_as(
        &got,
        "edit.would-bury",
        "a hall on the Soul borrowing the flight, its field 12 emptied later in the batch",
    );
}

/// The two-bay row's plan (`content/kinds/construction/deck_row_2.json`, E301): each place's number, the kind it
/// admits and the places its `joins` name, by place name, in place number order (frames, beams, joists, sheets, the
/// stair: the order a crew builds it).
struct RowPlan {
    places: Vec<(String, u64, String, Vec<String>)>,
}

impl RowPlan {
    fn read() -> RowPlan {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
        let text = std::fs::read_to_string(root.join("deck_row_2.json")).unwrap();
        let kind = replica::kinds::entry::entry_to_kind(&text).unwrap();
        let mut kinds = replica::kinds::Kinds::default();
        kinds.load(&[("deck_row_2", kind.as_str())]);
        let def = kinds
            .admits()
            .into_keys()
            .find_map(|k| {
                kinds
                    .get(&k)
                    .filter(|d| d.name.as_str().starts_with("mars:deck_row_2@"))
            })
            .expect("the row's kind");
        let entry = json::parse(&text).unwrap();
        let slots = entry.get("slots").unwrap();
        let mut places: Vec<(String, u64, String, Vec<String>)> = def
            .slots
            .iter()
            .map(|(n, s)| {
                let name = s.name.as_ref().unwrap().as_str().to_owned();
                let e = slots.get(&name).unwrap();
                let kind = e.get("kinds").unwrap().arr().unwrap()[0]
                    .str()
                    .unwrap()
                    .to_owned();
                let joins = e
                    .get("joins")
                    .and_then(json::Value::arr)
                    .unwrap_or(&[])
                    .iter()
                    .map(|j| j.get("to").unwrap().str().unwrap().to_owned())
                    .collect();
                (name, *n, kind, joins)
            })
            .collect();
        places.sort_by_key(|p| p.1);
        RowPlan { places }
    }

    fn number(&self, place: &str) -> u64 {
        self.places.iter().find(|p| p.0 == place).unwrap().1
    }

    fn kind(&self, place: &str) -> &str {
        &self.places.iter().find(|p| p.0 == place).unwrap().2
    }

    /// Every pair of places the plan lists a join between, each pair once, by number (lower first).
    fn pairs(&self) -> BTreeSet<(u64, u64)> {
        self.places
            .iter()
            .flat_map(|(_, n, _, joins)| {
                joins.iter().map(|j| {
                    let m = self.number(j);
                    (*n.min(&m), *n.max(&m))
                })
            })
            .collect()
    }
}

/// A place of `kind` into `parent`'s place `slot`, named `name` in the batch.
fn into(site: &Site, name: u64, kind: &str, parent: Ref, slot: u64) -> Op {
    Op::Place {
        name,
        kind: site.kinds[kind].clone(),
        parent,
        at: Spot {
            slot: Some(slot),
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

/// The two-bay row itself, named `name`, on the open ground at the build site.
fn the_row(site: &Site, name: u64) -> Op {
    let g = site.w.ground;
    Op::Place {
        name,
        kind: site.kinds["mars:deck_row_2"].clone(),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: v3(testworld::SITE_X * 1000, 0, testworld::YARD_Z * 1000),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

/// Assembly `row`'s facts as the served world holds them (E209): what each empty place waits on
/// ([`sim::structure::F_WAITS`]) and its braced places ([`sim::structure::F_BRACED`]), once the world has written them
/// for the places filled now (`filled`: its waits name every other place, and only those). Waits at most 20 s.
fn facts_for(
    w: &Seeded,
    row: Id,
    filled: &BTreeSet<u64>,
    all: &BTreeSet<u64>,
) -> (BTreeMap<u64, Vec<u64>>, BTreeSet<u64>) {
    let nums = |v: &Value| match v {
        Value::Array(a) => a
            .iter()
            .map(|x| match x {
                Value::Uint(n) => *n,
                _ => panic!("a place number: {x:?}"),
            })
            .collect::<Vec<u64>>(),
        _ => panic!("a list: {v:?}"),
    };
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        let fields = t.node(t.handle(row).unwrap()).unwrap().fields().clone();
        drop(copy);
        let waits = match fields.get(&sim::structure::F_WAITS) {
            Some(Value::Map(m)) => Some(
                m.iter()
                    .map(|(k, v)| (*k, nums(v)))
                    .collect::<BTreeMap<_, _>>(),
            ),
            _ => None,
        };
        let braced = fields
            .get(&sim::structure::F_BRACED)
            .map(|v| nums(v).into_iter().collect::<BTreeSet<_>>());
        if let (Some(waits), Some(braced)) = (waits, braced) {
            let empty: BTreeSet<u64> = all.difference(filled).copied().collect();
            if waits.keys().copied().collect::<BTreeSet<_>>() == empty {
                return (waits, braced);
            }
        }
        assert!(
            Instant::now() < end,
            "the row's facts for {} filled places are not written: {fields:?}",
            filled.len()
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// E209.4: the twin of `a_creators_batch_places_the_whole_deck_bay_joined_as_a_crew_builds_it` on the two-bay row
/// (`mars:deck_row_2`). One batch places the row and the whole building in it, in the order a crew builds it, and it
/// is accepted: every joint is one the plan lists, and every pair it lists is joined, once; the middle frame is joined
/// from both sides, to bay 1's four beams and bay 2's. Right after, the world writes the row's facts: nothing waits,
/// and its three frames are braced.
#[tokio::test(flavor = "multi_thread")]
async fn a_creators_batch_places_the_whole_two_bay_row_joined_as_its_plan_lists() {
    let mut site = Site::serve_plan("creator-row", 1, false).await;
    let plan = RowPlan::read();
    let mut ops = vec![the_row(&site, 1)];
    for (k, (_, n, kind, _)) in plan.places.iter().enumerate() {
        ops.push(into(&site, k as u64 + 2, kind, Ref::New(1), *n));
    }
    let got = site.edit(1, ops).await;
    assert_eq!(got.kind, 1, "the whole row is accepted: {got:?}");
    let row = got.names[&1];
    let part = |place: &str| {
        let k = plan.places.iter().position(|p| p.0 == place).unwrap();
        got.names[&(k as u64 + 2)]
    };
    let (copy, _) = served_copy(&site.w);
    let t = copy.tree();
    let number: BTreeMap<Id, u64> = plan
        .places
        .iter()
        .map(|(name, n, ..)| (part(name), *n))
        .collect();
    for (name, n, ..) in &plan.places {
        let node = t.node(t.handle(part(name)).unwrap()).unwrap();
        assert_eq!(
            (node.parent(), node.slot()),
            (Some(row), Some(*n)),
            "{name} in the row"
        );
    }
    // Every joint between the row's parts, as a pair of place numbers.
    let mut joints = Vec::new();
    for id in number.keys() {
        for e in t.links_at(*id) {
            let Some((ty, ends, ..)) = t.link(e.link) else {
                continue;
            };
            if ty.as_str() == "mars:joint" && ends[0] == *id {
                let (a, b) = (number[&ends[0]], number[&ends[1]]);
                joints.push((a.min(b), a.max(b)));
            }
        }
    }
    let made: BTreeSet<(u64, u64)> = joints.iter().copied().collect();
    println!(
        "{} joints, {} pairs the plan lists",
        joints.len(),
        plan.pairs().len()
    );
    assert_eq!(joints.len(), made.len(), "each pair joined once");
    assert_eq!(made, plan.pairs(), "every joint as the plan lists it");
    let middle = plan.number("frame_2");
    let beams: BTreeSet<&str> = made
        .iter()
        .filter_map(|(a, b)| match (*a == middle, *b == middle) {
            (true, _) => Some(*b),
            (_, true) => Some(*a),
            _ => None,
        })
        .map(|n| plan.places.iter().find(|p| p.1 == n).unwrap().0.as_str())
        .collect();
    assert_eq!(
        beams,
        BTreeSet::from([
            "beam_1_low_l",
            "beam_1_low_r",
            "beam_1_high_l",
            "beam_1_high_r",
            "beam_2_low_l",
            "beam_2_low_r",
            "beam_2_high_l",
            "beam_2_high_r",
        ]),
        "the middle frame joined from both sides"
    );
    drop(copy);
    let all: BTreeSet<u64> = plan.places.iter().map(|p| p.1).collect();
    let (waits, braced) = facts_for(&site.w, row, &all, &all);
    assert!(waits.is_empty(), "nothing waits: {waits:?}");
    let frames: BTreeSet<u64> = ["frame_1", "frame_2", "frame_3"]
        .map(|f| plan.number(f))
        .into();
    assert_eq!(braced, frames, "the three frames braced");
}

/// E209.3, E209.4: a creator places the empty two-bay row, then bay 1's frames and beams, then bay 2's; right after
/// each edit the world writes the row's facts (`F_WAITS`, `F_BRACED`), and at each of the three stages what each empty
/// place waits on agrees with a real put there: a creator's place of the place's kind alone, joined as a put joins it,
/// is taken exactly when the place waits on nothing, and is otherwise refused `support.none`, the places it waits on
/// empty places among its own joins. A standing place waits on nothing (its crew holds it: a crew's put, not a
/// creator's place alone). The braced places are the frames with beams on both sides of their posts. After a restart
/// the facts are as they were, and the start writes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn the_rows_facts_are_written_after_each_creators_edit_and_agree_with_real_puts() {
    let mut site = Site::serve_plan("creator-row-facts", 1, false).await;
    let plan = RowPlan::read();
    let all: BTreeSet<u64> = plan.places.iter().map(|p| p.1).collect();
    let frames = ["frame_1", "frame_2", "frame_3"];
    let mut sequence = 0;
    let got = site.edit_next(&mut sequence, vec![the_row(&site, 1)]).await;
    assert_eq!(got.kind, 1, "the empty row placed: {got:?}");
    let row = got.names[&1];
    let mut filled: BTreeSet<u64> = BTreeSet::new();
    let bay = |b: u64| -> Vec<String> {
        let mut out = Vec::new();
        for f in [b, b + 1] {
            out.push(format!("frame_{f}"));
        }
        for side in ["low_l", "low_r", "high_l", "high_r"] {
            out.push(format!("beam_{b}_{side}"));
        }
        out
    };
    let stages: [(&str, Vec<String>, &[&str]); 3] = [
        ("the empty row", vec![], &[]),
        ("bay 1's frames and beams", bay(1), &frames[..2]),
        (
            "bay 2's frames and beams too",
            bay(2).into_iter().filter(|p| p != "frame_2").collect(),
            &frames,
        ),
    ];
    for (stage, places, want_braced) in stages {
        if !places.is_empty() {
            let ops: Vec<Op> = places
                .iter()
                .enumerate()
                .map(|(k, p)| {
                    into(
                        &site,
                        k as u64 + 1,
                        plan.kind(p),
                        Ref::Node(row),
                        plan.number(p),
                    )
                })
                .collect();
            let got = site.edit_next(&mut sequence, ops).await;
            assert_eq!(got.kind, 1, "{stage}: placed: {got:?}");
            filled.extend(places.iter().map(|p| plan.number(p)));
        }
        let (waits, braced) = facts_for(&site.w, row, &filled, &all);
        println!("{stage}: waits {waits:?}, braced {braced:?}");
        assert_eq!(
            braced,
            want_braced.iter().map(|f| plan.number(f)).collect(),
            "{stage}: the braced frames"
        );
        // The refused first (nothing changes), then those taken, each in its own batch.
        let mut order: Vec<&(String, u64, String, Vec<String>)> = plan
            .places
            .iter()
            .filter(|p| !filled.contains(&p.1))
            .collect();
        order.sort_by_key(|p| waits[&p.1].is_empty());
        for (name, n, kind, own) in order {
            let wait = &waits[n];
            if frames.contains(&name.as_str()) {
                assert!(
                    wait.is_empty(),
                    "{stage}: a standing place waits on nothing"
                );
                continue;
            }
            let got = site
                .edit_next(
                    &mut sequence,
                    vec![into(&site, 1, kind, Ref::Node(row), *n)],
                )
                .await;
            if wait.is_empty() {
                assert_eq!(
                    got.kind, 1,
                    "{stage}: {name} waits on nothing, taken: {got:?}"
                );
                filled.insert(*n);
                // Written right after the edit, before the next is made.
                facts_for(&site.w, row, &filled, &all);
            } else {
                refused_as(
                    &got,
                    "support.none",
                    &format!("{stage}: {name} waits on {wait:?}"),
                );
                let own: Vec<u64> = own.iter().map(|o| plan.number(o)).collect();
                assert!(
                    wait.iter().all(|w| !filled.contains(w) && own.contains(w)),
                    "{stage}, {name}: waits on empty places it joins: {wait:?}"
                );
            }
        }
    }
    // A restart: the facts are as they were, and the start writes nothing.
    let held = facts_for(&site.w, row, &filled, &all);
    let before = logged(&site.w).len();
    let Site { w, _s, socket, .. } = site;
    drop(_s);
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(
        facts_for(&w, row, &filled, &all),
        held,
        "the facts after a restart"
    );
    assert_eq!(logged(&w).len(), before, "the start writes nothing");
}

/// E209 review: the world's facts after a creator's edit never make that edit's undo a conflict, and an undo or a redo
/// has the facts written again. The creator places the empty row, then fills it in one batch; undoes the fill (the
/// row's facts go back to the empty row's), redoes it (back to the full row's), undoes it again and undoes the row's
/// place (the row is gone).
#[tokio::test(flavor = "multi_thread")]
async fn a_creators_row_and_its_fill_are_undone_and_redone_with_their_facts() {
    let mut site = Site::serve_plan("creator-row-undo", 1, false).await;
    let plan = RowPlan::read();
    let all: BTreeSet<u64> = plan.places.iter().map(|p| p.1).collect();
    let frames: BTreeSet<u64> = ["frame_1", "frame_2", "frame_3"]
        .map(|f| plan.number(f))
        .into();
    let mut sequence = 0;
    let got = site.edit_next(&mut sequence, vec![the_row(&site, 1)]).await;
    assert_eq!(got.kind, 1, "the empty row placed: {got:?}");
    let row = got.names[&1];
    let empty = facts_for(&site.w, row, &BTreeSet::new(), &all);
    let ops: Vec<Op> = plan
        .places
        .iter()
        .enumerate()
        .map(|(k, (_, n, kind, _))| into(&site, k as u64 + 1, kind, Ref::Node(row), *n))
        .collect();
    let got = site.edit_next(&mut sequence, ops).await;
    assert_eq!(got.kind, 1, "the row filled: {got:?}");
    let full = facts_for(&site.w, row, &all, &all);
    assert_eq!(full.1, frames, "the full row's frames braced");
    site.ask(&mut sequence, "the fill undone", Asked::Undo)
        .await;
    assert_eq!(
        facts_for(&site.w, row, &BTreeSet::new(), &all),
        empty,
        "the empty row's facts again"
    );
    site.ask(&mut sequence, "the fill redone", Asked::Redo)
        .await;
    assert_eq!(
        facts_for(&site.w, row, &all, &all),
        full,
        "the full row's facts again"
    );
    site.ask(&mut sequence, "the fill undone again", Asked::Undo)
        .await;
    facts_for(&site.w, row, &BTreeSet::new(), &all);
    site.ask(&mut sequence, "the row's place undone", Asked::Undo)
        .await;
    let (copy, _) = served_copy(&site.w);
    assert!(copy.tree().handle(row).is_none(), "the row is gone");
}

/// Every row of body `body` in the log, in order: the node it was on and its place there.
fn rows_of(w: &Seeded, body: Id) -> Vec<(Id, Vec3)> {
    let mut out = Vec::new();
    for r in sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
    {
        if sim::recorder::is_input(&r) {
            continue;
        }
        let p = replica::effects::Part::read(&r).unwrap();
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == body {
                    out.push((pose.frame.node, pose.position));
                }
            }
        }
    }
    out
}

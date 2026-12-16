//! The timber shade by intents (PR #5014's review): a served world refuses a crew's take of a part by the crew's size
//! before anyone moves, and puts the shade cloth onto both rails by default.
use super::*;

/// N2's test world with a timber shade's parts at its build site (`content/kinds/carpentry/`): the site marked at the
/// site's centre, its two bents standing loose on their slots' places, its two rails lying 0.5 m outside theirs and its
/// cloth lying under its own, so each crew takes a part and puts it from where it stands, no load carried. With
/// `posts`, each bent has the walk boxes of its two posts (its entry's `solids_mm`, as the Mars camp's bents have
/// them); else the parts have none. The folder of entries: the construction kinds (the carry), the carpentry kinds
/// and the body. Returns the facts and the site's slot numbers, by name.
pub(super) fn shade_world(d: &Path, posts: bool) -> (String, BTreeMap<String, u64>) {
    shade_world_with(d, posts, 0)
}

/// [`shade_world`] with the cloth lying `cloth_dx` mm east of its slot's place.
fn shade_world_with(d: &Path, posts: bool, cloth_dx: i64) -> (String, BTreeMap<String, u64>) {
    shade_world_with_rails(d, posts, cloth_dx, 1_350)
}

fn shade_world_with_rails(
    d: &Path,
    posts: bool,
    cloth_dx: i64,
    rail_dx: i64,
) -> (String, BTreeMap<String, u64>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    for family in ["construction", "carpentry"] {
        for f in std::fs::read_dir(root.join(family)).unwrap() {
            let p = f.unwrap().path();
            if p.extension().is_some_and(|x| x == "json") {
                std::fs::copy(&p, entries.join(p.file_name().unwrap())).unwrap();
            }
        }
    }
    std::fs::copy(
        root.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    // The site's slots as its entry numbers them.
    let text = std::fs::read_to_string(root.join("carpentry/shade_site.json")).unwrap();
    let kind = replica::kinds::entry::entry_to_kind(&text).unwrap();
    let mut kinds = replica::kinds::Kinds::default();
    kinds.load(&[("shade_site", kind.as_str())]);
    let def = kinds
        .admits()
        .into_keys()
        .find_map(|k| {
            kinds
                .get(&k)
                .filter(|d| d.name.as_str().starts_with("mars:shade_site@"))
        })
        .expect("the site's kind");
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
        ("testworld-shade-site@1", "mars:shade_site"),
        ("testworld-timber-bent@1", "mars:timber_bent"),
        ("testworld-timber-rail@1", "mars:timber_rail"),
        ("testworld-shade-cloth@1", "mars:shade_cloth"),
    ];
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let things = [
        ("shade-site", 0, [x, 0, z, 0]),
        ("timber-bent-1", 1, [x, 0, z - 1_500, 0]),
        ("timber-bent-2", 1, [x, 0, z + 1_500, 0]),
        ("timber-rail-1", 2, [x - rail_dx, 0, z, 0]),
        ("timber-rail-2", 2, [x + rail_dx, 0, z, 0]),
        ("shade-cloth", 3, [x + cloth_dx, 0, z, 0]),
    ];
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
            ("things", json::Value::Arr(a)) => {
                for (id, r, pose) in things {
                    let mut t = vec![
                        ("id".into(), json::Value::s(id)),
                        ("def".into(), json::Value::s(refs[r].0)),
                        ("ref".into(), json::Value::s(refs[r].0)),
                        ("parent".into(), json::Value::Null),
                        ("pose".into(), ints(&pose)),
                        ("scale_ppm".into(), num(1_000_000)),
                        ("name".into(), json::Value::s(id)),
                    ];
                    if r == 1 && posts {
                        // Each post 100 mm square and 1.8 m high, 850 mm either side of the bent's middle.
                        let post = |cx: i64| ints(&[cx, 0, 50, 50, 0, 0, 1_800, 5, 0]);
                        let boxes = json::Value::Arr(vec![post(-850), post(850)]);
                        t.push(("solids".into(), boxes));
                    }
                    if r == 0 {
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
                        t.push(("slots".into(), json::Value::Arr(rows)));
                    }
                    a.push(json::Value::Obj(t));
                }
            }
            _ => {}
        }
    }
    (f.to_json(), numbers)
}

/// PR #5014's review: the crew-size check on a take, and the cloth's default joins, in a served world by Souls'
/// intents, each on its own connection.
///
/// - Five Souls take a rail, which four grip: refused `carry-crew-too-large` before anyone moves.
/// - Two take each bent where it stands and put it in its slot, one staying to hold it; two take each rail and put it
///   across both bents; the holders let go once both rails brace the bents.
/// - Three take the shade cloth, which four carry: refused `carry-crew-too-small`, the cloth where it lay. The fourth
///   joins, the four take it and put it in the site's `cloth` slot naming no joins: it rests on both rails (its two
///   joints, one to each rail), the site's bearing parts, not on its standing bents.
#[test]
fn shade_a_take_by_too_many_or_too_few_is_refused_and_the_cloth_rests_on_both_rails() {
    let d = scratch("shade");
    let (facts, slots) = shade_world_with_rails(&d, false, 0, 2_000);
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let w = seed_entries(
        &d,
        &facts,
        5,
        ((x - 4_000) / 1000, (z - 5_000) / 1000),
        Some(&d.join("entries")),
    );
    let socket = d.join("s");
    let s = serve_clocked(&w, &socket);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let site = im.nodes["shade-site"];
    let bents = [im.nodes["timber-bent-1"], im.nodes["timber-bent-2"]];
    let rails = [im.nodes["timber-rail-1"], im.nodes["timber-rail-2"]];
    let cloth = im.nodes["shade-cloth"];
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    // A place `dx`, `dz` mm from the site's centre.
    let at = |dx: i64, dz: i64| v3((x + dx) * 1000, 0, (z + dz) * 1000);
    // Each Soul named walks to its place, all at once; every walk ends there.
    let walk = |hands: &mut [Hand], to: &[(usize, Vec3)], what: &str| {
        for (k, p) in to {
            hands[*k].walk_to(g, *p);
        }
        for (k, _) in to {
            let got = socket_end(&mut hands[*k].s);
            assert_eq!(got.kind, 1, "{what}: Soul {}: {got:?}", k + 1);
        }
    };
    // A carry crew Soul `a` offers on the open ground to `others`, the first `accept` of whom accept.
    let crew = |hands: &mut [Hand], a: usize, others: &[usize], accept: usize| {
        let bodies = others
            .iter()
            .map(|o| body_of(&w, w.souls[*o]).to_value())
            .collect();
        let got = hands[a].act(
            "activity:offer",
            g,
            BTreeMap::from([
                (1, pinned_activity(&w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(bodies)),
            ]),
        );
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let made = created_by(&w, &got.entries, "mars:carry_activity@");
        for o in &others[..accept] {
            let got = hands[*o].act("activity:accept", made, BTreeMap::new());
            assert_eq!(got.kind, 1, "Soul {} accepts: {got:?}", o + 1);
        }
        made
    };
    let leave = |hands: &mut [Hand], k: usize, c: Id| {
        let got = hands[k].act("activity:leave", c, BTreeMap::new());
        assert_eq!(got.kind, 1, "Soul {} leaves: {got:?}", k + 1);
    };
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let into = |slot: &str| BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slots[slot]))]);
    let ok = |got: Got, what: &str| {
        println!("{what}: {got:?}");
        assert_eq!(got.kind, 1, "{what}");
    };
    let refused = |got: &Got, name: &str, what: &str| {
        println!("{what}: {got:?}");
        assert_eq!((got.kind, got.reason.as_str()), (2, name), "{what}");
    };

    // Five around rail 1, which four grip: too many. Refused before anyone moves.
    walk(
        &mut hands,
        &[
            (0, at(-2_000, -2_000)),
            (1, at(-2_700, -500)),
            (2, at(-2_700, 500)),
            (3, at(-2_000, 2_000)),
            (4, at(-2_700, -1_600)),
        ],
        "five around rail 1",
    );
    let five = crew(&mut hands, 0, &[3, 1, 2, 4], 4);
    let got = hands[0].act("part:take", five, part(rails[0]));
    refused(&got, "carry-crew-too-large", "five take rail 1");
    assert_eq!(
        where_is(&w, rails[0]).0,
        Some(g),
        "rail 1 lies where it lay"
    );
    for k in 0..5 {
        leave(&mut hands, k, five);
    }
    walk(
        &mut hands,
        &[(4, at(-3_200, -3_000))],
        "Soul 5 clears the lifting area",
    );

    // Souls 1 and 2 stand on opposite sides of the bent. The west holders stand toward the site's middle,
    // within reach and clear of the rail carriers at its ends. Soul 1 lets go and Soul 2 holds the seated bent.
    walk(
        &mut hands,
        &[(0, at(1_350, -1_500)), (1, at(-1_080, -1_050))],
        "Souls 1 and 2 beside bent 1's edges",
    );
    let hold_a = crew(&mut hands, 0, &[1], 1);
    ok(
        hands[0].act("part:take", hold_a, part(bents[0])),
        "Souls 1 and 2 take bent 1",
    );
    ok(
        hands[0].act("part:put", hold_a, into("bent_a")),
        "bent 1 in bent_a",
    );
    leave(&mut hands, 0, hold_a);
    // Bent 2: Souls 1 and 3; Soul 3 holds it.
    walk(
        &mut hands,
        &[(0, at(1_350, 1_500)), (2, at(-1_080, 1_050))],
        "Souls 1 and 3 beside bent 2's edges",
    );
    let hold_b = crew(&mut hands, 0, &[2], 1);
    ok(
        hands[0].act("part:take", hold_b, part(bents[1])),
        "Souls 1 and 3 take bent 2",
    );
    ok(
        hands[0].act("part:put", hold_b, into("bent_b")),
        "bent 2 in bent_b",
    );
    leave(&mut hands, 0, hold_b);
    assert_eq!(
        [where_is(&w, bents[0]).0, where_is(&w, bents[1]).0],
        [Some(site); 2]
    );

    // Souls 1 and 4 take each rail from its ends, clear of the standing holders. The loose rails start 1.15 m
    // outside their seats, so the Put feeds each rail at seat height above any holder it passes.
    let mut rail = None;
    for (k, (dx, slot)) in [(-2_000, "rail_l"), (2_000, "rail_r")]
        .into_iter()
        .enumerate()
    {
        // Start 100 mm outboard of the loose rail so the end carriers
        // can pass both holders while keeping their grips in reach.
        let stand = dx + i64::signum(dx) * 100;
        walk(
            &mut hands,
            &[(0, at(stand, -2_000)), (3, at(stand, 2_000))],
            "Souls 1 and 4 to a rail's ends",
        );
        let c = *rail.get_or_insert_with(|| crew(&mut hands, 0, &[3], 1));
        ok(
            hands[0].act("part:take", c, part(rails[k])),
            "Souls 1 and 4 take a rail",
        );
        // Let the take-up finish and begin Set In from the held pose.
        pass(&w, Duration::from_secs(2));
        ok(hands[0].act("part:put", c, into(slot)), slot);
        let (parent, place, _) = where_is(&w, rails[k]);
        assert_eq!((parent, place), (Some(site), Some(slots[slot])));
        assert_eq!(joints_at(&w, rails[k]), 2, "{slot} joins both bents");
    }
    // Both rails brace both bents: the holders let go and the frame stands unheld.
    leave(&mut hands, 1, hold_a);
    leave(&mut hands, 2, hold_b);
    let rail = rail.unwrap();
    leave(&mut hands, 0, rail);
    leave(&mut hands, 3, rail);
    assert_eq!((crews_on(&w, bents[0]).0, crews_on(&w, bents[1]).0), (0, 0));

    // The cloth: Souls 1 and 2 at its ends, 3 and 4 each beside its own grip (in join order from the back, Soul 2's
    // end), 0.35 m off its edge. Three are too few: refused before anyone moves.
    walk(
        &mut hands,
        &[
            (0, at(0, -1_450)),
            (1, at(0, 1_450)),
            (2, at(-1_300, 700)),
            (3, at(1_300, 250)),
        ],
        "four at the cloth",
    );
    let four = crew(&mut hands, 0, &[1, 2, 3], 2);
    let got = hands[0].act("part:take", four, part(cloth));
    refused(&got, "carry-crew-too-small", "three take the cloth");
    assert_eq!(
        where_is(&w, cloth).0,
        Some(g),
        "the cloth lies where it lay"
    );
    ok(
        hands[3].act("activity:accept", four, BTreeMap::new()),
        "Soul 4 joins",
    );
    ok(
        hands[0].act("part:take", four, part(cloth)),
        "four take the cloth",
    );
    ok(
        hands[0].act("part:put", four, into("cloth")),
        "the cloth onto the rails, no joins named",
    );
    let (parent, slot, _) = where_is(&w, cloth);
    assert_eq!(
        (parent, slot),
        (Some(site), Some(slots["cloth"])),
        "the cloth in its slot"
    );
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let mut rests_on: Vec<Id> = t
        .links_at(cloth)
        .iter()
        .filter(|e| t.ty(e).as_str().contains("joint"))
        .filter_map(|e| t.link(e.link))
        .flat_map(|(_, ends, _, _)| ends)
        .filter(|e| *e != cloth)
        .collect();
    rests_on.sort();
    let mut both = rails.to_vec();
    both.sort();
    println!("the cloth rests on {rests_on:?}; the rails are {both:?}");
    assert_eq!(rests_on, both, "the cloth's joints: one to each rail");
    for k in 0..4 {
        leave(&mut hands, k, four);
    }
}

/// Each Soul named walks to its place, all at once; every walk ends there.
fn walk_all(hands: &mut [Hand], g: Id, to: &[(usize, Vec3)], what: &str) {
    for (k, p) in to {
        hands[*k].walk_to(g, *p);
    }
    for (k, _) in to {
        let got = socket_end(&mut hands[*k].s);
        assert_eq!(got.kind, 1, "{what}: Soul {}: {got:?}", k + 1);
    }
}

/// A carry crew Soul `a` offers on the open ground to `others`, who each accept.
fn crew_of_all(w: &Seeded, hands: &mut [Hand], a: usize, others: &[usize]) -> Id {
    let bodies = others
        .iter()
        .map(|o| body_of(w, w.souls[*o]).to_value())
        .collect();
    let got = hands[a].act(
        "activity:offer",
        w.ground,
        BTreeMap::from([
            (1, pinned_activity(w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(bodies)),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let made = created_by(w, &got.entries, "mars:carry_activity@");
    for o in others {
        let got = hands[*o].act("activity:accept", made, BTreeMap::new());
        assert_eq!(got.kind, 1, "Soul {} accepts: {got:?}", o + 1);
    }
    made
}

fn done(got: Got, what: &str) {
    println!("{what}: {got:?}");
    assert_eq!(got.kind, 1, "{what}");
}

/// Every load the world set down off its crew, and why (`souls:carry-set-down`: blocked, apart, a partner left).
fn set_downs(w: &Seeded) -> Vec<String> {
    logged(w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == "souls:carry-set-down")
        .map(|ev| match ev.fields.get(&3) {
            Some(Value::Text(t)) => t.as_str().to_owned(),
            _ => String::new(),
        })
        .collect()
}

/// PR #5033's run 2 (six build the shade, two crews taking the two bents at once): the second crew's carry was stopped
/// `souls:carry-blocked` by its own bent's posts where the bent had stood. The carries' fixed geometry is kept from
/// step to step while the walkers' ground is unchanged, and a take changes no walker's map: read while the first
/// crew carried and the second bent still stood, it kept that bent there. In a served world whose bents have their
/// posts' walk boxes, by the Souls' own intents:
///
/// - Crew A (Souls 1 and 2) takes bent 1 where it stands and carries it 3 m south: its carry reads the ground's fixed
///   geometry, bent 2 standing.
/// - Crew B (Souls 3 and 4) stands 500 mm south of bent 2, beside its edges, so the bent it takes is held clear of where its
///   own posts stood (on the plan it is 1.8 m by 0.1 m, its posts 100 mm square on its line), and takes it.
/// - Both crews walk at once: A 1 m further south, B 1.2 m north, its bent across where it stood. Both bents ride their
///   crews at the end, and the world set nothing down.
#[test]
fn shade_two_crews_carry_the_two_bents_at_once_neither_meets_where_its_bent_stood() {
    let d = scratch("shade2bents");
    let (facts, _) = shade_world(&d, true);
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let w = seed_entries(
        &d,
        &facts,
        4,
        ((x - 4_000) / 1000, (z - 5_000) / 1000),
        Some(&d.join("entries")),
    );
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let bents = [im.nodes["timber-bent-1"], im.nodes["timber-bent-2"]];
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let at = |dx: i64, dz: i64| v3((x + dx) * 1000, 0, (z + dz) * 1000);
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);

    walk_all(
        &mut hands,
        g,
        &[(0, at(1_350, -1_500)), (1, at(-1_350, -1_500))],
        "crew A beside bent 1's edges",
    );
    let a = crew_of_all(&w, &mut hands, 0, &[1]);
    done(
        hands[0].act("part:take", a, part(bents[0])),
        "crew A takes bent 1",
    );
    walk_all(
        &mut hands,
        g,
        &[(0, at(1_350, -4_500)), (1, at(-1_350, -4_500))],
        "crew A carries bent 1 3 m south",
    );

    walk_all(
        &mut hands,
        g,
        &[(2, at(1_350, 2_000)), (3, at(-1_350, 2_000))],
        "crew B 500 mm south of bent 2, beside its edges",
    );
    let (p, q) = (
        body_at(&w, body_of(&w, w.souls[2])),
        body_at(&w, body_of(&w, w.souls[3])),
    );
    let middle = (p.z + q.z) / 2;
    println!(
        "crew B's middle {} mm south of bent 2",
        (middle - (z + 1_500) * 1000) / 1000
    );
    // The bent held there clears its posts' old boxes (z + 1450 to 1550 mm) by more than 100 mm.
    assert!(
        middle - 50_000 > (z + 1_550 + 100) * 1000,
        "crew B stands clear of bent 2's posts: {p:?} {q:?}"
    );
    let b = crew_of_all(&w, &mut hands, 2, &[3]);
    done(
        hands[2].act("part:take", b, part(bents[1])),
        "crew B takes bent 2",
    );
    walk_all(
        &mut hands,
        g,
        &[
            (0, at(1_350, -5_500)),
            (1, at(-1_350, -5_500)),
            (2, at(1_350, 800)),
            (3, at(-1_350, 800)),
        ],
        "both crews carry at once, bent 2 across where it stood",
    );
    let set_down = set_downs(&w);
    println!("set down: {set_down:?}");
    assert_eq!(
        [where_is(&w, bents[0]).0, where_is(&w, bents[1]).0],
        [Some(a), Some(b)],
        "both bents ride their crews; set down: {set_down:?}"
    );
    assert!(set_down.is_empty(), "nothing set down: {set_down:?}");
    // Bent 2 rides its crew's node, at its carriers' middle (the part has no place of its own there).
    let at_b = where_is(&w, b).2;
    println!("crew B holds bent 2 at {at_b:?}");
    assert!(
        at_b.z < (z + 1_000) * 1000,
        "bent 2 carried past where it stood: {at_b:?}"
    );
}

/// The same cache, one crew (the review's case): a crew's id outlives its carry. A crew of two takes bent 1, carries
/// it 3 m south and sets it down there (`carry:set-down`, which changes no walker's map either), then takes bent 2,
/// held 500 mm south of where it stood as above, and carries it 1.2 m north across where it stood: bent 2 rides the crew,
/// its carry never stopped by its own posts where it stood.
#[test]
fn shade_one_crew_sets_one_bent_down_then_carries_the_other_across_where_it_stood() {
    let d = scratch("shade1crew");
    let (facts, _) = shade_world(&d, true);
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let w = seed_entries(
        &d,
        &facts,
        2,
        ((x - 4_000) / 1000, (z - 5_000) / 1000),
        Some(&d.join("entries")),
    );
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let bents = [im.nodes["timber-bent-1"], im.nodes["timber-bent-2"]];
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let at = |dx: i64, dz: i64| v3((x + dx) * 1000, 0, (z + dz) * 1000);
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);

    walk_all(
        &mut hands,
        g,
        &[(0, at(1_350, -1_500)), (1, at(-1_350, -1_500))],
        "the crew beside bent 1's edges",
    );
    let c = crew_of_all(&w, &mut hands, 0, &[1]);
    done(
        hands[0].act("part:take", c, part(bents[0])),
        "the crew takes bent 1",
    );
    walk_all(
        &mut hands,
        g,
        &[(0, at(1_350, -4_500)), (1, at(-1_350, -4_500))],
        "bent 1 carried 3 m south",
    );
    done(
        hands[0].act("carry:set-down", c, BTreeMap::new()),
        "bent 1 set down",
    );
    assert_eq!(where_is(&w, bents[0]).0, Some(g), "bent 1 on the ground");

    walk_all(
        &mut hands,
        g,
        &[(0, at(1_350, 2_000)), (1, at(-1_350, 2_000))],
        "the crew 500 mm south of bent 2, beside its edges",
    );
    let (p, q) = (
        body_at(&w, body_of(&w, w.souls[0])),
        body_at(&w, body_of(&w, w.souls[1])),
    );
    assert!(
        (p.z + q.z) / 2 - 50_000 > (z + 1_550 + 100) * 1000,
        "the crew stands clear of bent 2's posts: {p:?} {q:?}"
    );
    done(
        hands[0].act("part:take", c, part(bents[1])),
        "the same crew takes bent 2",
    );
    walk_all(
        &mut hands,
        g,
        &[(0, at(1_350, 800)), (1, at(-1_350, 800))],
        "bent 2 carried across where it stood",
    );
    let set_down = set_downs(&w);
    println!("set down: {set_down:?}");
    assert_eq!(
        where_is(&w, bents[1]).0,
        Some(c),
        "bent 2 rides the crew; set down: {set_down:?}"
    );
    assert!(
        !set_down.iter().any(|why| why == "souls:carry-blocked"),
        "no carry blocked: {set_down:?}"
    );
    let held = where_is(&w, c).2;
    println!("the crew holds bent 2 at {held:?}");
    assert!(
        held.z < (z + 1_000) * 1000,
        "bent 2 carried past where it stood: {held:?}"
    );
}

/// PR #5033's run 1 (the take-down by four): a rail's carriers stood at its ends on its own line, which is its bents'
/// posts' line, so the rail they unseated came down at their middle against a post, and its carry out was stopped
/// `souls:carry-blocked`. A part is unseated to its carriers' middle; carriers who stand 0.9 m outside the posts'
/// line (`carry grip <rail> back|front --from 2.2 --out 0.9`, as the build sets a rail in from there) have it come
/// down clear of the posts, and carry it away. In a served world whose bents have their posts' walk boxes, by the
/// Souls' own intents:
///
/// - The frame built: two take each bent and put it in its slot, one staying to hold it; two take each rail and put
///   it across both bents.
/// - The rail crew stands 0.9 m outside rail 1's posts, 2.2 m beyond its middle each way, and unseats it: it is at
///   their middle, more than 0.8 m from the posts' line. They carry it 1.1 m on west and lay it there: it lies there,
///   and the world set nothing down.
#[test]
fn shade_a_rail_unseated_from_outside_its_posts_comes_down_clear_and_is_carried_away() {
    let d = scratch("shaderailout");
    let (facts, slots) = shade_world(&d, true);
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let w = seed_entries(
        &d,
        &facts,
        4,
        ((x - 4_000) / 1000, (z - 5_000) / 1000),
        Some(&d.join("entries")),
    );
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let site = im.nodes["shade-site"];
    let bents = [im.nodes["timber-bent-1"], im.nodes["timber-bent-2"]];
    let rails = [im.nodes["timber-rail-1"], im.nodes["timber-rail-2"]];
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let at = |dx: i64, dz: i64| v3((x + dx) * 1000, 0, (z + dz) * 1000);
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let into = |slot: &str| BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slots[slot]))]);

    // The bents, each held by one of its crew: Soul 2 holds bent 1, Soul 3 bent 2.
    for (k, (faces, holder, slot)) in [
        ([at(1_350, -1_500), at(-1_350, -1_500)], 1, "bent_a"),
        ([at(1_350, 1_500), at(-1_350, 1_500)], 2, "bent_b"),
    ]
    .into_iter()
    .enumerate()
    {
        walk_all(
            &mut hands,
            g,
            &[(0, faces[0]), (holder, faces[1])],
            "beside a bent's edges",
        );
        let hold = crew_of_all(&w, &mut hands, 0, &[holder]);
        done(
            hands[0].act("part:take", hold, part(bents[k])),
            "a bent taken",
        );
        done(hands[0].act("part:put", hold, into(slot)), slot);
        done(
            hands[0].act("activity:leave", hold, BTreeMap::new()),
            "Soul 1 lets go",
        );
    }
    // The rails, by Souls 1 and 4 at each rail's ends, across both bents.
    let mut rail = None;
    for (k, (dx, slot)) in [(-1_350, "rail_l"), (1_350, "rail_r")]
        .into_iter()
        .enumerate()
    {
        walk_all(
            &mut hands,
            g,
            &[(0, at(dx, -1_750)), (3, at(dx, 1_750))],
            "Souls 1 and 4 to a rail's ends",
        );
        let c = *rail.get_or_insert_with(|| crew_of_all(&w, &mut hands, 0, &[3]));
        done(hands[0].act("part:take", c, part(rails[k])), "a rail taken");
        done(hands[0].act("part:put", c, into(slot)), slot);
    }
    let rail = rail.unwrap();

    // Rail 1 (rail_l, on the posts' line 850 mm west of the site's middle) out: its crew 0.9 m outside that line.
    walk_all(
        &mut hands,
        g,
        &[(0, at(-1_750, -1_920)), (3, at(-1_750, 1_920))],
        "the rail crew 0.9 m outside rail 1's posts",
    );
    done(
        hands[0].act("part:unseat", rail, part(rails[0])),
        "rail 1 unseated",
    );
    // The rail rides its crew's node, which stands at its carriers' middle (the part has no place of its own there).
    assert_eq!(
        where_is(&w, rails[0]).0,
        Some(rail),
        "rail 1 rides its crew"
    );
    // #5067: the take is a track from the rail's slot to its carriers' hands (an unseat's way out goes at a set-in's
    // pace, 0.4 m/s: some three seconds here), not a jump.
    let t0 = std::time::Instant::now();
    let held = loop {
        let held = where_is(&w, rail).2;
        if ((x - 850) * 1000 - held.x) > 800_000 || t0.elapsed() > Duration::from_secs(10) {
            break held;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    println!("rail 1 unseated, held at {held:?}");
    assert!(
        ((x - 850) * 1000 - held.x) > 800_000,
        "rail 1 came down clear of its posts' line: {held:?}"
    );
    walk_all(
        &mut hands,
        g,
        &[(0, at(-2_850, -1_920)), (3, at(-2_850, 1_920))],
        "rail 1 carried 1.1 m on west",
    );
    let set_down = set_downs(&w);
    assert_eq!(
        where_is(&w, rails[0]).0,
        Some(rail),
        "rail 1 still rides its crew; set down: {set_down:?}"
    );
    done(
        hands[0].act(
            "part:put",
            rail,
            BTreeMap::from([
                (1, g.to_value()),
                (
                    3,
                    Value::Array(vec![int((x - 2_850) * 1000), int(0), int(z * 1000)]),
                ),
            ]),
        ),
        "rail 1 laid down",
    );
    let (parent, _, lies) = where_is(&w, rails[0]);
    println!("rail 1 lies at {lies:?}");
    assert_eq!(parent, Some(g), "rail 1 on the open ground");
    assert!(
        (lies.x - (x - 2_850) * 1000).abs() < 300_000 && (lies.z - z * 1000).abs() < 300_000,
        "where it was laid: {lies:?}"
    );
    let set_down = set_downs(&w);
    assert!(set_down.is_empty(), "nothing set down: {set_down:?}");
}

/// #7181: a rail's crew stands at the rail's own end places, the ones the world publishes (`carry grip <rail>
/// back|front` with no `--from`, and a take's "next: stand at"), and sets it in across both bents from 0.9 m outside
/// its posts' line, as an agent does. Those places are a body's room beyond the bents' posts and no more, so a crew walk
/// that ends a little short (PR 7177's run: 40 mm; a crew walk ends within 0.3 m of its goal) left each end's place
/// beside the rail, where the set-in ends, inside a post's room: the put was refused `part.grip-out-of-reach ... is not
/// ground it can walk`, and only a driver's own rule (stand 2.0 m out) got it in. Now the put walks each end to the
/// nearest place beyond, on its line from its hold and within reach, and the rail is seated, joined to both bents.
#[test]
fn shade_a_rail_set_in_by_its_crew_at_its_own_end_places_is_seated_beside_the_posts() {
    rail_in_then_out("shaderailin", false);
}

/// #7310: the same rail taken down from crooked ends, a third Soul standing 0.5 m west of where the back end would be
/// squared to, inside a body's room of it (0.56 m) and nearer than the back stands now: that walk is judged as a put's
/// step of its own carrier is, and refused, so the back stays where it stands; the front is squared, and the unseat is
/// still taken.
#[test]
fn shade_a_rail_unseated_with_a_body_where_an_end_would_square_keeps_that_end_and_is_taken() {
    rail_in_then_out("shaderailblock", true);
}

/// The rail set in by its crew at its own end places, then taken down from crooked ends (`block`: with a body by where
/// the back end would be squared to).
fn rail_in_then_out(name: &str, block: bool) {
    let d = scratch(name);
    let (facts, slots) = shade_world(&d, true);
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let w = seed_entries(
        &d,
        &facts,
        if block { 5 } else { 4 },
        ((x - 4_000) / 1000, (z - 5_000) / 1000),
        Some(&d.join("entries")),
    );
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let site = im.nodes["shade-site"];
    let bents = [im.nodes["timber-bent-1"], im.nodes["timber-bent-2"]];
    let rails = [im.nodes["timber-rail-1"], im.nodes["timber-rail-2"]];
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let at = |dx: i64, dz: i64| v3((x + dx) * 1000, 0, (z + dz) * 1000);
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let into = |slot: &str| BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slots[slot]))]);
    for (k, (faces, holder, slot)) in [
        ([at(1_350, -1_500), at(-1_350, -1_500)], 1, "bent_a"),
        ([at(1_350, 1_500), at(-1_350, 1_500)], 2, "bent_b"),
    ]
    .into_iter()
    .enumerate()
    {
        walk_all(
            &mut hands,
            g,
            // Hold the east posts, clear of the west rail and its carriers on both trips.
            &[(0, faces[1]), (holder, faces[0])],
            "beside a bent's edges",
        );
        let hold = crew_of_all(&w, &mut hands, 0, &[holder]);
        done(
            hands[0].act("part:take", hold, part(bents[k])),
            "a bent taken",
        );
        done(hands[0].act("part:put", hold, into(slot)), slot);
        done(
            hands[0].act("activity:leave", hold, BTreeMap::new()),
            "Soul 1 lets go",
        );
    }
    // The rail's own end places, from its middle along it, mm: what the world publishes for it.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/carpentry");
    let entry =
        json::parse(&std::fs::read_to_string(root.join("timber_rail.json")).unwrap()).unwrap();
    let [back, front] = sim::activity::carry::Load::of(&entry).unwrap().places();
    let (back, front) = (back / 1000, front / 1000);
    println!("the rail's end places: {back} mm and {front} mm from its middle");
    // Rail 1 lies 0.5 m west of rail_l (its posts' line, 850 mm west of the site's middle). Souls 1 and 4 at its own
    // end places take it, and carry it 0.4 m on west, 0.9 m outside the posts' line, each 40 mm short of its place.
    walk_all(
        &mut hands,
        g,
        &[(0, at(-1_350, back)), (3, at(-1_350, front))],
        "Souls 1 and 4 at rail 1's own end places",
    );
    let c = crew_of_all(&w, &mut hands, 0, &[3]);
    done(hands[0].act("part:take", c, part(rails[0])), "rail 1 taken");
    walk_all(
        &mut hands,
        g,
        &[(0, at(-1_750, back + 40)), (3, at(-1_750, front - 40))],
        "rail 1 carried 0.9 m outside its posts' line",
    );
    done(
        hands[0].act("part:put", c, into("rail_l")),
        "rail 1 set in from 0.9 m out",
    );
    assert_eq!(where_is(&w, rails[0]).0, Some(site), "rail 1 in the site");
    assert_eq!(joints_at(&w, rails[0]), 2, "rail_l joins both bents");
    // #7310: and taken down from its own end places, on its posts' line (no stand-in distance outside it), carried
    // out west: nothing set down on the way. Each end stands 120 mm off the rail's line and beyond its place, clear of
    // the posts' room, as a walk to its place can leave it (the back east of the line, the front west): the crew would
    // hold the rail along their crooked line (on the template's yard such a rail going out was pushed into its post and
    // its carry stopped). The unseat squares both ends onto the rail's line first.
    done(
        hands[0].act("activity:leave", c, BTreeMap::new()),
        "Soul 1 lets go",
    );
    done(
        hands[3].act("activity:leave", c, BTreeMap::new()),
        "Soul 4 lets go",
    );
    walk_all(
        &mut hands,
        g,
        &[(0, at(-730, back - 100)), (3, at(-970, front + 100))],
        "Souls 1 and 4 beyond the seated rail's end places, 120 mm off its line",
    );
    let line = (x - 850) * 1000;
    for k in [0, 3] {
        let p = body_at(&w, body_of(&w, w.souls[k]));
        println!("rail crew {k} stands at {p:?}");
        assert!(
            (p.x - line).abs() > 80_000,
            "end {k} stands off the rail's line: {p:?}"
        );
    }
    let stood = body_at(&w, body_of(&w, w.souls[0]));
    if block {
        walk_all(
            &mut hands,
            g,
            // A separate walker blocks the new place. Both holders stay at their posts.
            &[(4, v3(line - 500_000, 0, stood.z))],
            "Soul 5 by where the back end would be squared to",
        );
        let other = body_at(&w, body_of(&w, w.souls[4]));
        let room = 2 * sim::ground::HUMAN_RADIUS;
        assert!(
            apart_mm(other, stood) >= room,
            "clear of the carrier at rest"
        );
        assert!(
            apart_mm(other, v3(line, stood.y, stood.z)) < room,
            "the squared place is obstructed"
        );
    }
    let c = crew_of_all(&w, &mut hands, 0, &[3]);
    done(
        hands[0].act("part:unseat", c, part(rails[0])),
        "rail 1 unseated",
    );
    std::thread::sleep(Duration::from_secs(4));
    for k in [0, 3] {
        let p = body_at(&w, body_of(&w, w.souls[k]));
        println!("rail crew {k} unseated at {p:?}");
        if block && k == 0 {
            assert_eq!(
                p, stood,
                "the back stays where it stands: its walk is refused"
            );
            continue;
        }
        assert!(
            (p.x - line).abs() < 20_000,
            "end {k} squared onto the rail's line as it is unseated: {p:?}"
        );
    }
    assert_eq!(where_is(&w, rails[0]).0, Some(c), "rail 1 rides its crew");
    if block {
        return;
    }
    walk_all(
        &mut hands,
        g,
        &[(0, at(-2_850, back)), (3, at(-2_850, front))],
        "rail 1 carried out west",
    );
    assert_eq!(
        where_is(&w, rails[0]).0,
        Some(c),
        "rail 1 still rides its crew; set down: {:?}",
        set_downs(&w)
    );
    assert!(
        set_downs(&w).is_empty(),
        "nothing set down: {:?}",
        set_downs(&w)
    );
}

/// #5528, the same rule on an assembly that is not a rack: a creator places a second shade site 8 m east of the first
/// (the walkers' ground keeps the seeded bents' posts where they stand, so nobody can stand in the first site's bent
/// places). A crew of two takes bent 1 (its posts' boxes on), its front walks it out of the bent's line, 8 m east and in
/// to 0.45 m east of the new site's bent_a, and the back steps onto the bent's line, so as the bent goes in the back
/// would stand inside the west post's clearance. The put is not refused `site.occupied` for the crew's own back: the
/// back is walked to its place as the bent is set in, and the bent is seated.
#[test]
fn shade_a_bents_own_back_where_it_goes_is_walked_to_its_place_and_it_is_seated() {
    let d = scratch("shade5528");
    let (facts, slots) = shade_world(&d, true);
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let w = seed_entries(
        &d,
        &facts,
        2,
        ((x - 4_000) / 1000, (z - 5_000) / 1000),
        Some(&d.join("entries")),
    );
    let (creator_id, creator_actor) = creator(0xa9);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let im = import_eden::load(&facts).unwrap();
    let bent = im.nodes["timber-bent-1"];
    let g = w.ground;
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut sequence, mut planned) = (0, 0);
    let kind = rules
        .kinds
        .keys()
        .find(|k| k.starts_with("mars:shade_site@"))
        .unwrap()
        .clone();
    let got = loop {
        sequence += 1;
        let op = Op::Place {
            name: 1,
            kind: Name::new(&kind).unwrap(),
            parent: Ref::Node(g),
            at: Spot {
                slot: None,
                position: Vec3::new((x + 8_000) * 1000, 0, z * 1000),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: g,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        let bytes = edit_intent(&w, creator_actor, sequence, planned, op);
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            break got;
        }
    };
    assert_eq!(got.kind, 1, "the second site: {got:?}");
    let site = got.names[&1];
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let at = |dx: i64, dz: i64| v3((x + dx) * 1000, 0, (z + dz) * 1000);
    walk_all(
        &mut hands,
        g,
        &[(0, at(1_350, -1_500)), (1, at(-1_350, -1_500))],
        "the crew beside bent 1's edges",
    );
    let c = crew_of_all(&w, &mut hands, 0, &[1]);
    done(
        hands[0].act("part:take", c, BTreeMap::from([(1, bent.to_value())])),
        "the crew takes bent 1",
    );
    for (front, what) in [
        (at(1_350, -2_500), "a metre out of the bent's line"),
        (at(9_800, -2_500), "8 m east"),
        (
            at(9_800, -1_500),
            "in, 0.45 m east of the new site's bent_a",
        ),
    ] {
        hands[0].send(
            "eden:walk",
            g,
            heading_walk(front, v3(front.x - 2_700_000, 0, front.z)),
        );
        done(socket_end(&mut hands[0].s), what);
    }
    still(&w, w.souls[1]);
    // The back steps onto the bent's line itself, the crew keeping its span.
    hands[1].walk_to(g, at(7_100, -1_500));
    done(socket_end(&mut hands[1].s), "the back onto the bent's line");
    still(&w, w.souls[1]);
    let back = body_of(&w, w.souls[1]);
    let b = body_at(&w, back);
    // From the west post's box where the new site's bent_a has it (100 mm square, 850 mm west of its middle), µm.
    let post = at(8_000 - 850, -1_500);
    let (dx, dz) = (
        ((b.x - post.x).abs() - 50_000).max(0),
        ((b.z - post.z).abs() - 50_000).max(0),
    );
    let off = ((dx as f64).hypot(dz as f64)) as i64;
    println!("the back at {b:?}, {off} µm from the west post's box");
    assert!(
        off < 340_000,
        "the back would stand at the west post: {b:?}"
    );
    done(
        hands[0].act(
            "part:put",
            c,
            BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slots["bent_a"]))]),
        ),
        "bent 1 in the new site's bent_a",
    );
    assert_eq!(where_is(&w, bent).0, Some(site), "bent 1 in the new site");
    // Seated, the back stays to hold it (a bent's hold crew is one), clear of the west post.
    still(&w, w.souls[1]);
    let b = body_at(&w, back);
    println!("the back after: {b:?}");
    assert!(
        apart_mm(b, post) * 1000 >= 340_000,
        "the back stands clear of the west post: {b:?}"
    );
}

/// #7181, the cloth: a crew of four stands at the cloth's own places (its end places, the ones the world publishes, and
/// its sides beside its grips), takes it 5 m east of the site with the frame built, and walks it in from the east as an
/// agent does (`carry to <crew> x,z`: the leader's walk names the crew and goes to the goal with its own offset), to
/// beside the site and then 0.6 m east of the cloth's slot, square between the bents; then puts it. The cloth's end
/// places (1.74 m from its middle) are inside the bents' posts' room (a body's room beyond their outer faces is 1.89 m),
/// so walked in at them the leader went round its post's room, the crew came in 0.25 m off the slot's axis, and the
/// cloth (0.05 m to spare at each end between the posts) met a post, `souls:carry-blocked`. Now each end whose place
/// where the walk ends is in a post's room stands beyond it on its own line from its hold, within reach, all the way
/// in: the crew comes in square, and the cloth is put on both rails.
#[test]
fn shade_the_cloth_walked_in_by_its_crew_at_its_own_places_is_seated_on_both_rails() {
    cloth_walked_in(
        "shadeclothin",
        &[(3_500, "beside the site"), (600, "0.6 m east of the slot")],
    );
}

/// #7315: the same crew walks the cloth in from 0.9 m east of its slot and then from 0.6 m. The step beyond held only
/// for a walk that started close enough: from 0.9 m the ends were judged from where they then stood, already beyond
/// their places, so the next walk in took them back to their places, inside the posts' room, and ended
/// `souls:carry-blocked`. Every end's place is now measured from the carry's own span, one rule for the walk's goal and
/// its keepers, so each walk in whose end lands an end's place in a post's room goes beyond, wherever it starts.
#[test]
fn shade_the_cloth_walked_in_from_nine_tenths_of_a_metre_then_six_is_seated() {
    cloth_walked_in(
        "shadecloth7315",
        &[
            (3_500, "beside the site"),
            (900, "0.9 m east of the slot"),
            (600, "0.6 m east of the slot"),
        ],
    );
}

/// #7315: one walk takes the cloth's ends out beyond their places (in to 0.6 m east of its slot, its ends' places in the
/// posts' room), and the next walks it in (to 0.3 m): the back end, already beyond, is never brought back into a
/// post's room, nor pressed against its edge.
#[test]
fn shade_the_cloth_walked_out_beyond_then_in_keeps_its_ends_out_of_the_posts() {
    cloth_walked_in(
        "shadecloth7315b",
        &[
            (3_500, "beside the site"),
            (600, "0.6 m east of the slot"),
            (300, "0.3 m east of the slot"),
        ],
    );
}

/// #7576: the crew walks the cloth in beside the posts (to 0.6 m east of its slot, its ends stepping beyond their places
/// in the posts' room), then back out to 2 m, then in again. Walking out, its ends start beyond and the walk needs no
/// step beyond at its end: they keep beyond while their straight way back to their places crosses a post's room, so
/// neither is pulled against a post and the walk is done (on main it ended `souls:carry-blocked`).
#[test]
fn shade_the_cloth_walked_in_beside_the_posts_then_out_keeps_its_ends_clear() {
    cloth_walked_in(
        "shadecloth7576",
        &[
            (3_500, "beside the site"),
            (600, "0.6 m east of the slot"),
            (2_000, "back out to 2 m east of the slot"),
            (600, "in again to 0.6 m"),
        ],
    );
}

/// The cloth's crew of four at its own places, the frame built, walked in by its leader to each `(east of the slot,
/// mm, what)` of `walks` in turn and then put: every walk done, neither end in a post's room at a walk's end, and the
/// cloth seated in its slot with nothing set down. Served on the test clock: on the wall clock the ticks between the
/// crew's intents (two walks sent at once, the accepts, the leader's walk) followed the machine's load, so a busy full
/// run walked a different carry than a quiet one and now and then ended against a post.
fn cloth_walked_in(name: &str, walks: &[(i64, &str)]) {
    let d = scratch(name);
    let (facts, slots) = shade_world_with(&d, true, 5_000);
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let w = seed_entries(
        &d,
        &facts,
        4,
        ((x - 4_000) / 1000, (z - 5_000) / 1000),
        Some(&d.join("entries")),
    );
    let socket = d.join("s");
    let s = serve_clocked(&w, &socket);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let site = im.nodes["shade-site"];
    let bents = [im.nodes["timber-bent-1"], im.nodes["timber-bent-2"]];
    let rails = [im.nodes["timber-rail-1"], im.nodes["timber-rail-2"]];
    let cloth = im.nodes["shade-cloth"];
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let at = |dx: i64, dz: i64| v3((x + dx) * 1000, 0, (z + dz) * 1000);
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let into = |slot: &str| BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slots[slot]))]);
    let mut starts = Vec::new();
    let mut holds = Vec::new();
    for (k, (faces, holder, slot)) in [
        ([at(1_350, -1_500), at(-1_350, -1_500)], 1, "bent_a"),
        ([at(1_350, 1_500), at(-1_350, 1_500)], 2, "bent_b"),
    ]
    .into_iter()
    .enumerate()
    {
        walk_all(
            &mut hands,
            g,
            &[(0, faces[0]), (holder, faces[1])],
            "beside a bent's edges",
        );
        let hold = crew_of_all(&w, &mut hands, 0, &[holder]);
        done(
            hands[0].act("part:take", hold, part(bents[k])),
            "a bent taken",
        );
        done(hands[0].act("part:put", hold, into(slot)), slot);
        starts.push(logged_all(&w).len());
        done(
            hands[0].act("activity:leave", hold, BTreeMap::new()),
            "Soul 1 lets go",
        );
        holds.push((holder, hold));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/carpentry");
    let load = |file: &str| {
        let entry = json::parse(&std::fs::read_to_string(root.join(file)).unwrap()).unwrap();
        sim::activity::carry::Load::of(&entry)
            .unwrap()
            .places()
            .map(|p| p / 1000)
    };
    // Each rail at its own end places, carried 0.9 m outside its posts' line and set in (as #7181's rail test).
    let [back, front] = load("timber_rail.json");
    for (k, (side, slot)) in [(-1, "rail_l"), (1, "rail_r")].into_iter().enumerate() {
        walk_all(
            &mut hands,
            g,
            &[(0, at(side * 1_350, back)), (3, at(side * 1_350, front))],
            "Souls 1 and 4 at a rail's own end places",
        );
        let c = crew_of_all(&w, &mut hands, 0, &[3]);
        done(hands[0].act("part:take", c, part(rails[k])), "a rail taken");
        walk_all(
            &mut hands,
            g,
            &[
                (0, at(side * 1_750, back + 40)),
                (3, at(side * 1_750, front - 40)),
            ],
            "a rail carried 0.9 m outside its posts' line",
        );
        if k == 0 {
            // No walk was requested of either holder. Both must still
            // be holding, in reach and clear of the incoming crew.
            let rows = logged_all(&w);
            let (copy, _) = served_copy(&w);
            let tree = copy.tree();
            for (idx, &(who, activity)) in holds.iter().enumerate() {
                let begin = starts[idx];
                let body = body_of(&w, w.souls[who]);
                let held = worldd::engine::holds_on(tree, activity).unwrap();
                assert_eq!(held.phase, sim::activity::carry::grips::HELD);
                assert_eq!(held.load, bents[idx]);
                let frame = sim::ground::scene::xform_to(
                    tree,
                    tree.handle(held.load).unwrap(),
                    tree.handle(g).unwrap(),
                )
                .unwrap();
                let hand = held.holds.iter().find(|h| h.body == body).unwrap();
                let start = last_row_in(&rows[..begin], body).unwrap().0;
                let mut end = start;
                for row in &rows[begin..] {
                    if let Some((feet, _)) = last_row_in(std::slice::from_ref(row), body) {
                        end = feet;
                        for at in hand.hands {
                            let p = frame.point(at).unwrap();
                            assert!(
                                (p.x - feet.x).pow(2) + (p.z - feet.z).pow(2)
                                    <= sim::activity::carry::GRIP_REACH.pow(2)
                            );
                        }
                    }
                }
                assert_ne!(start, end, "the holder stepped clear");
                let line = at(side * 850, if idx == 0 { back } else { front });
                assert!((line.x - end.x).pow(2) + (line.z - end.z).pow(2) >= 560_000_i64.pow(2));
            }
        }
        done(hands[0].act("part:put", c, into(slot)), slot);
        for k in [0, 3] {
            done(
                hands[k].act("activity:leave", c, BTreeMap::new()),
                "a rail's carrier lets go",
            );
        }
    }
    for (holder, hold) in holds {
        done(
            hands[holder].act("activity:leave", hold, BTreeMap::new()),
            "a bent's holder lets go",
        );
    }
    // The cloth's own places: its ends' along it, its sides 1.3 m beside two grips.
    let [back, front] = load("shade_cloth.json");
    println!("the cloth's end places: {back} mm and {front} mm from its middle");
    walk_all(
        &mut hands,
        g,
        &[
            (0, at(5_000, back)),
            (1, at(5_000, front)),
            (2, at(5_000 - 1_300, 700)),
            (3, at(5_000 + 1_300, 250)),
        ],
        "four at the cloth's own places",
    );
    let c = crew_of_all(&w, &mut hands, 0, &[1, 2, 3]);
    done(hands[0].act("part:take", c, part(cloth)), "the cloth taken");
    // The leader's walks, as `carry to <crew> x,z` sends them: to the goal with its own offset, naming the crew.
    let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
    // The bents' posts (100 mm square, 850 mm either side of the site's middle, on each bent's line), and how far a
    // body's centre stays off each: a body's room, and 5 mm more, so an end held against a room's edge counts too.
    let posts = [
        at(-850, -1_500),
        at(850, -1_500),
        at(-850, 1_500),
        at(850, 1_500),
    ];
    let room = sim::ground::HUMAN_RADIUS * 1000 + 5_000;
    let in_room = |p: Vec3| {
        posts.iter().any(|q| {
            let (dx, dz) = (
                ((p.x - q.x).abs() - 50_000).max(0),
                ((p.z - q.z).abs() - 50_000).max(0),
            );
            (dx as f64).hypot(dz as f64) < room as f64
        })
    };
    for &(dx, what) in walks {
        let goal = at(dx, back);
        hands[0].send(
            "eden:walk",
            g,
            BTreeMap::from([
                (1, Value::Array(vec![int(goal.x), int(0), int(goal.z)])),
                (4, c.to_value()),
            ]),
        );
        let got = socket_end(&mut hands[0].s);
        for (k, b) in bodies.iter().enumerate() {
            println!("{what}: Soul {} at {:?}", k + 1, body_at(&w, *b));
        }
        println!(
            "the cloth's crew walks in, {what}: {got:?}, set down {:?}",
            set_downs(&w)
        );
        done(got, what);
        for k in [0, 1] {
            still(&w, w.souls[k]);
            let p = body_at(&w, bodies[k]);
            assert!(
                !in_room(p),
                "{what}: Soul {}, an end, in or against a post's room at {p:?}",
                k + 1
            );
        }
    }
    done(
        hands[0].act("part:put", c, into("cloth")),
        "the cloth onto the rails",
    );
    let (parent, slot, _) = where_is(&w, cloth);
    assert_eq!(
        (parent, slot),
        (Some(site), Some(slots["cloth"])),
        "the cloth in its slot"
    );
    assert!(
        set_downs(&w).is_empty(),
        "nothing set down: {:?}",
        set_downs(&w)
    );
}

/// #7310: the cloth seated between the bents is taken down by four at its own published places, with no stand-in
/// distance: its ends' places are inside the posts' room, and the world stands them beyond, so it comes out square.
#[test]
fn shade_the_cloth_unseated_by_its_crew_at_its_own_end_places_comes_off_clear() {
    let d = scratch("shadeclothout");
    let (facts, slots) = shade_world_with(&d, true, 5_000);
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let w = seed_entries(
        &d,
        &facts,
        4,
        ((x - 4_000) / 1000, (z - 5_000) / 1000),
        Some(&d.join("entries")),
    );
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let site = im.nodes["shade-site"];
    let bents = [im.nodes["timber-bent-1"], im.nodes["timber-bent-2"]];
    let rails = [im.nodes["timber-rail-1"], im.nodes["timber-rail-2"]];
    let cloth = im.nodes["shade-cloth"];
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let at = |dx: i64, dz: i64| v3((x + dx) * 1000, 0, (z + dz) * 1000);
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let into = |slot: &str| BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slots[slot]))]);
    let mut holds = Vec::new();
    for (k, (faces, holder, slot)) in [
        ([at(1_350, -1_500), at(-1_350, -1_500)], 1, "bent_a"),
        ([at(1_350, 1_500), at(-1_350, 1_500)], 2, "bent_b"),
    ]
    .into_iter()
    .enumerate()
    {
        walk_all(
            &mut hands,
            g,
            &[(0, faces[0]), (holder, faces[1])],
            "beside a bent's edges",
        );
        let hold = crew_of_all(&w, &mut hands, 0, &[holder]);
        done(
            hands[0].act("part:take", hold, part(bents[k])),
            "a bent taken",
        );
        done(hands[0].act("part:put", hold, into(slot)), slot);
        done(
            hands[0].act("activity:leave", hold, BTreeMap::new()),
            "Soul 1 lets go",
        );
        holds.push((holder, hold));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/carpentry");
    let load = |file: &str| {
        let entry = json::parse(&std::fs::read_to_string(root.join(file)).unwrap()).unwrap();
        sim::activity::carry::Load::of(&entry)
            .unwrap()
            .places()
            .map(|p| p / 1000)
    };
    // Each rail at its own end places, carried 0.9 m outside its posts' line and set in (as #7181's rail test).
    let [back, front] = load("timber_rail.json");
    for (k, (side, slot)) in [(-1, "rail_l"), (1, "rail_r")].into_iter().enumerate() {
        walk_all(
            &mut hands,
            g,
            &[(0, at(side * 1_350, back)), (3, at(side * 1_350, front))],
            "Souls 1 and 4 at a rail's own end places",
        );
        let c = crew_of_all(&w, &mut hands, 0, &[3]);
        done(hands[0].act("part:take", c, part(rails[k])), "a rail taken");
        walk_all(
            &mut hands,
            g,
            &[
                (0, at(side * 1_750, back + 40)),
                (3, at(side * 1_750, front - 40)),
            ],
            "a rail carried 0.9 m outside its posts' line",
        );
        done(hands[0].act("part:put", c, into(slot)), slot);
        for k in [0, 3] {
            done(
                hands[k].act("activity:leave", c, BTreeMap::new()),
                "a rail's carrier lets go",
            );
        }
    }
    for (holder, hold) in holds {
        done(
            hands[holder].act("activity:leave", hold, BTreeMap::new()),
            "a bent's holder lets go",
        );
    }
    // The cloth's own places: its ends' along it, its sides 1.3 m beside two grips.
    let [back, front] = load("shade_cloth.json");
    println!("the cloth's end places: {back} mm and {front} mm from its middle");
    walk_all(
        &mut hands,
        g,
        &[
            (0, at(5_000, back)),
            (1, at(5_000, front)),
            (2, at(5_000 - 1_300, 700)),
            (3, at(5_000 + 1_300, 250)),
        ],
        "four at the cloth's own places",
    );
    let c = crew_of_all(&w, &mut hands, 0, &[1, 2, 3]);
    done(hands[0].act("part:take", c, part(cloth)), "the cloth taken");
    // The leader's walks, as `carry to <crew> x,z` sends them: to the goal with its own offset, naming the crew.
    let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
    for (dx, what) in [(3_500, "beside the site"), (600, "0.6 m east of the slot")] {
        let goal = at(dx, back);
        hands[0].send(
            "eden:walk",
            g,
            BTreeMap::from([
                (1, Value::Array(vec![int(goal.x), int(0), int(goal.z)])),
                (4, c.to_value()),
            ]),
        );
        let got = socket_end(&mut hands[0].s);
        for (k, b) in bodies.iter().enumerate() {
            println!("{what}: Soul {} at {:?}", k + 1, body_at(&w, *b));
        }
        println!("the cloth's crew walks in, {what}: {:?}", set_downs(&w));
        done(got, what);
    }
    done(
        hands[0].act("part:put", c, into("cloth")),
        "the cloth onto the rails",
    );
    let (parent, slot, _) = where_is(&w, cloth);
    assert_eq!(
        (parent, slot),
        (Some(site), Some(slots["cloth"])),
        "the cloth in its slot"
    );
    for h in hands.iter_mut().take(4) {
        done(
            h.act("activity:leave", c, BTreeMap::new()),
            "the cloth's carrier lets go",
        );
    }
    // #7310: the take-down from the cloth's own published places, no stand-in distance: its ends at its end places
    // (inside the bents' posts' room, where no body stands), its sides beside two grips.
    walk_all(
        &mut hands,
        g,
        &[
            (0, at(0, back)),
            (1, at(0, front)),
            (2, at(-1_300, 700)),
            (3, at(1_300, 250)),
        ],
        "four at the seated cloth's own places",
    );
    for (k, b) in bodies.iter().enumerate() {
        println!(
            "at its place to unseat: Soul {} at {:?}",
            k + 1,
            body_at(&w, *b)
        );
    }
    let c = crew_of_all(&w, &mut hands, 0, &[1, 2, 3]);
    done(
        hands[0].act("part:unseat", c, part(cloth)),
        "the cloth unseated",
    );
    // The take's track (some three seconds at a set-in's pace) walks each end out past the posts' room, on its line from
    // its hold: the crew stands square, each end farther out than its place.
    std::thread::sleep(Duration::from_secs(4));
    let held = where_is(&w, c).2;
    let lead = body_at(&w, bodies[0]);
    for (k, b) in bodies.iter().enumerate() {
        println!(
            "unseated: Soul {} at {:?}, the cloth held at {held:?}",
            k + 1,
            body_at(&w, *b)
        );
    }
    for (k, place) in [(0, back), (1, front)] {
        let p = body_at(&w, bodies[k]);
        assert!(
            (p.x - held.x).abs() < 50_000 && (p.z - held.z).abs() > place.abs() * 1000,
            "end {k} stepped out on its line from its hold: {p:?}"
        );
    }
    // As `carry to` does: the leader walks so the cloth's middle reaches the point, keeping its own offset from it.
    for (dx, what) in [(3_500, "out beside the site"), (5_000, "to where it lay")] {
        let goal = v3(
            (x + dx) * 1000 + lead.x - held.x,
            0,
            z * 1000 + lead.z - held.z,
        );
        hands[0].send(
            "eden:walk",
            g,
            BTreeMap::from([
                (1, Value::Array(vec![int(goal.x), int(0), int(goal.z)])),
                (4, c.to_value()),
            ]),
        );
        let got = socket_end(&mut hands[0].s);
        for (k, b) in bodies.iter().enumerate() {
            println!("{what}: Soul {} at {:?}", k + 1, body_at(&w, *b));
        }
        done(got, what);
    }
    assert!(
        set_downs(&w).is_empty(),
        "nothing set down: {:?}",
        set_downs(&w)
    );
}

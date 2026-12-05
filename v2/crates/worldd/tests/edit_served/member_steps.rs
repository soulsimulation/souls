//! Join-once build fixtures for #5734. Setup is a creator's one batch; after joining, no Soul sends a build command.
use super::*;
use replica::effects::Cause;

fn obj(v: &mut json::Value) -> &mut Vec<(String, json::Value)> {
    match v {
        json::Value::Obj(o) => o,
        _ => panic!("an object"),
    }
}
fn set(v: &mut json::Value, key: &str, value: json::Value) {
    let o = obj(v);
    if let Some((_, old)) = o.iter_mut().find(|(k, _)| k == key) {
        *old = value;
    } else {
        o.push((key.into(), value));
    }
}
fn number(v: i64) -> json::Value {
    json::Value::Int(i128::from(v))
}
fn array(v: &[i64]) -> json::Value {
    json::Value::Arr(v.iter().copied().map(number).collect())
}

/// The entry opt-in is hashed state, like crew sizes. Test copies opt in before the shipped entry changes.
pub(super) fn work(e: &mut json::Value, mode: &str) {
    let field = json::parse(&format!(r#"{{"n":61,"type":"enum","values":["none","assembly","moves"],"default":"{mode}","audience":{{"rule":"everyone"}}}}"#)).unwrap();
    if e.get("state").is_none() {
        set(e, "state", json::Value::Obj(Vec::new()));
    }
    let state = &mut obj(e).iter_mut().find(|(k, _)| k == "state").unwrap().1;
    set(state, "member_steps", field);
}

#[derive(Clone)]
pub(super) struct Place {
    pub number: u64,
    pub name: String,
    pub kind: String,
    pub at: [i64; 3],
}
pub(super) struct Case {
    pub w: Seeded,
    pub server: Served,
    pub hands: Vec<Hand>,
    pub site: Id,
    pub places: Vec<Place>,
    pub parts: BTreeMap<String, Id>,
    pub joins: BTreeMap<Id, Id>,
    holders: Vec<Hand>,
    exact: bool,
    /// A fake setup actor, recorded separately from the measured join-only participants.
    setup: Hand,
}

impl Case {
    /// One empty place, or every place empty. The supports are real parts with the plan's real joints.
    pub fn build(tag: &str, plan: &str, only: Option<&str>, souls: u64) -> Self {
        Self::build_plan(tag, plan, only, souls, None, None, None)
    }

    /// Preserve an explicit plan and the checkout's part entries byte for byte.
    pub fn exact_plan(tag: &str, bytes: &str, souls: u64) -> Self {
        Self::build_plan(
            tag,
            "member-single-v1",
            None,
            souls,
            Some(bytes),
            None,
            None,
        )
    }

    /// A separate authored setup, through the same creator placement and resting conversion.
    pub fn exact_plan_with_preparation(
        tag: &str,
        bytes: &str,
        preparation: &str,
        souls: u64,
    ) -> Self {
        Self::build_plan(
            tag,
            "member-single-v1",
            None,
            souls,
            Some(bytes),
            Some(preparation),
            None,
        )
    }

    /// One loose target in an otherwise authored, genuinely joined static assembly.
    pub fn exact_plan_one_with_preparation(
        tag: &str,
        bytes: &str,
        preparation: &str,
        target: &str,
        souls: u64,
    ) -> Self {
        Self::build_plan(
            tag,
            "member-single-v1",
            Some(target),
            souls,
            Some(bytes),
            Some(preparation),
            None,
        )
    }

    /// Several loose stocks, with every other authored part and its actual joints seeded.
    pub fn exact_plan_loose_with_preparation(
        tag: &str,
        bytes: &str,
        preparation: &str,
        loose: &[&str],
        souls: u64,
    ) -> Self {
        Self::build_plan(
            tag,
            "member-single-v1",
            None,
            souls,
            Some(bytes),
            Some(preparation),
            Some(loose),
        )
    }

    fn build_plan(
        tag: &str,
        plan: &str,
        only: Option<&str>,
        souls: u64,
        exact: Option<&str>,
        preparation: Option<&str>,
        loose: Option<&[&str]>,
    ) -> Self {
        let d = scratch(tag);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
        let entries = d.join("entries");
        std::fs::create_dir_all(&entries).unwrap();
        for family in ["construction", "carpentry"] {
            for file in std::fs::read_dir(root.join(family)).unwrap() {
                let p = file.unwrap().path();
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
        let plan_file = entries.join(format!("{plan}.json"));
        let plan_bytes = exact
            .map(str::to_owned)
            .unwrap_or_else(|| std::fs::read_to_string(&plan_file).unwrap());
        let mut entry = json::parse(&plan_bytes).unwrap();
        if exact.is_none() {
            // This fixture exercises the approved one-holder revision before the shipped entry is revised.
            let frame_file = entries.join("rack_upright_12ft.json");
            let mut frame = json::parse(&std::fs::read_to_string(&frame_file).unwrap()).unwrap();
            let state = &mut obj(&mut frame)
                .iter_mut()
                .find(|(k, _)| k == "state")
                .unwrap()
                .1;
            let hold = &mut obj(state)
                .iter_mut()
                .find(|(k, _)| k == "hold_crew")
                .unwrap()
                .1;
            set(hold, "default", number(1));
            std::fs::write(frame_file, frame.to_json()).unwrap();
            let mut carry =
                json::parse(&std::fs::read_to_string(entries.join("carry.json")).unwrap()).unwrap();
            work(&mut carry, "assembly");
            std::fs::write(entries.join("carry.json"), carry.to_json()).unwrap();
            set(
                &mut entry,
                "children",
                json::parse(r#"{"work":{"kind":"mars:carry_activity","most":1}}"#).unwrap(),
            );
            if let Some(target) = only {
                let slots = &mut obj(&mut entry)
                    .iter_mut()
                    .find(|(k, _)| k == "slots")
                    .unwrap()
                    .1;
                obj(slots).retain(|(n, _)| match target {
                    "upright_a" => n == target,
                    "beam_low_l" => n == target || n.starts_with("upright"),
                    "j1" => n != "s1" && n != "s2" && n != "stair",
                    "s1" => n != "s2" && n != "stair",
                    _ => true,
                });
            }
            std::fs::write(&plan_file, entry.to_json()).unwrap();
        } else {
            std::fs::write(&plan_file, &plan_bytes).unwrap();
            assert_eq!(std::fs::read_to_string(&plan_file).unwrap(), plan_bytes);
        }
        let slots = entry.get("slots").unwrap().obj().unwrap();
        let places: Vec<Place> = slots
            .iter()
            .enumerate()
            .map(|(k, (name, s))| Place {
                number: k as u64 + 1,
                name: name.clone(),
                kind: s.get("kinds").unwrap().arr().unwrap()[0]
                    .str()
                    .unwrap()
                    .into(),
                at: s
                    .get("at_mm")
                    .unwrap()
                    .arr()
                    .unwrap()
                    .iter()
                    .map(|v| match v {
                        json::Value::Int(n) => *n as i64,
                        _ => panic!("a coordinate"),
                    })
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap(),
            })
            .collect();
        let plan_kind = entry.get("kind").unwrap().str().unwrap();
        let mut facts = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
        let kinds = &mut obj(&mut facts)
            .iter_mut()
            .find(|(k, _)| k == "kinds")
            .unwrap()
            .1;
        let json::Value::Arr(kinds) = kinds else {
            panic!("kinds")
        };
        kinds.push(json::Value::Obj(vec![
            ("ref".into(), json::Value::s("member-plan@1")),
            (
                "hash".into(),
                json::Value::s(&replica::encode::to_hex(&replica::ids::sha256(
                    b"member-plan",
                ))),
            ),
            ("name".into(), json::Value::s(plan_kind)),
            ("form".into(), json::Value::s("point")),
        ]));
        let things = &mut obj(&mut facts)
            .iter_mut()
            .find(|(k, _)| k == "things")
            .unwrap()
            .1;
        let json::Value::Arr(things) = things else {
            panic!("things")
        };
        things.push(json::Value::Obj(vec![
            ("id".into(), json::Value::s("member-plan")),
            ("def".into(), json::Value::s("member-plan@1")),
            ("ref".into(), json::Value::s("member-plan@1")),
            ("parent".into(), json::Value::Null),
            (
                "pose".into(),
                array(&[testworld::SITE_X, 0, testworld::YARD_Z, 0]),
            ),
            ("scale_ppm".into(), number(1_000_000)),
            ("name".into(), json::Value::s("member-plan")),
            (
                "slots".into(),
                json::Value::Arr(
                    places
                        .iter()
                        .map(|p| {
                            json::Value::Obj(vec![
                                ("n".into(), number(p.number as i64)),
                                ("at".into(), array(&p.at)),
                                ("yaw".into(), number(0)),
                                ("capacity".into(), number(1)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]));
        let facts = facts.to_json();
        let texts: Vec<(String, String)> = std::fs::read_dir(&entries)
            .unwrap()
            .map(|f| {
                let p = f.unwrap().path();
                (
                    p.file_name().unwrap().to_string_lossy().into_owned(),
                    std::fs::read_to_string(p).unwrap(),
                )
            })
            .collect();
        let site = import_eden::load_with(&facts, &texts).unwrap().nodes["member-plan"];
        // Existing partial beam setup needs three distinct support actors: two stay, one helps and leaves.
        let support_souls = if only == Some("beam_low_l") { 3 } else { 0 };
        let w = seed_entries(
            &d,
            &facts,
            souls + support_souls + 1,
            (
                (testworld::SITE_X - 4_000) / 1000,
                (testworld::YARD_Z - 5_000) / 1000,
            ),
            Some(&entries),
        );
        let (creator, actor) = creator(0xe4);
        static_creator(&w, creator);
        let socket = d.join("s");
        let server = serve_with(&w, &socket, None);
        server.line("listening ", 120);
        let setup_soul = *w.souls.last().expect("separate setup actor");
        let mut setup = Hand::new(&socket, &w, setup_soul);
        // Before loose parts exist, walk the setup actor clear of every frame's lay corridor.
        let setup_at = v3(
            (testworld::SITE_X - 4_000 + (souls + support_souls) as i64 * 2_000) * 1000,
            0,
            (testworld::YARD_Z - 7_000) * 1000,
        );
        let moved = setup.act(
            "eden:walk",
            w.ground,
            BTreeMap::from([(
                1,
                Value::Array(vec![int(setup_at.x), int(0), int(setup_at.z)]),
            )]),
        );
        walked(
            &w,
            setup_soul,
            &moved,
            setup_at,
            "setup actor clear of the worksite",
        );
        settled(
            &w,
            setup_soul,
            setup_at,
            "setup actor clear of the worksite",
        );
        let (_, rules) = served_copy(&w);
        let pinned = |plain: &str| {
            Name::new(
                rules
                    .kinds
                    .keys()
                    .find(|k| replica::world_model::plain(k) == plain)
                    .unwrap(),
            )
            .unwrap()
        };
        let mut ops = Vec::new();
        let seated = |name: &str| {
            loose.map_or_else(
                || only.is_some_and(|target| target != "beam_low_l" && target != name),
                |targets| !targets.contains(&name),
            )
        };
        if let Some(targets) = loose {
            assert!(exact.is_some() && !targets.is_empty());
            assert!(
                targets
                    .iter()
                    .all(|name| places.iter().any(|p| p.name == *name))
            );
        }
        for p in &places {
            let (parent, position, orientation, slot, support) = if seated(&p.name) {
                (
                    site,
                    Vec3::ZERO,
                    Quat::IDENTITY,
                    Some(p.number),
                    Support::Slot,
                )
            } else if exact.is_some() {
                let (position, orientation) = preparation.map_or_else(
                    || super::member_bay::canonical_preparation(&p.name, &p.kind),
                    |bytes| super::member_bay::preparation_at(bytes, &p.name, &p.kind),
                );
                (
                    w.ground,
                    position,
                    orientation,
                    None,
                    Support::Surface {
                        surface: w.ground,
                        height: 0,
                    },
                )
            } else {
                let raise = p.kind == "mars:rack_upright_12ft";
                let dir = if only == Some("beam_low_l") && p.name == "upright_b" {
                    1
                } else {
                    -1
                };
                let position = if raise {
                    v3(
                        testworld::SITE_X * 1000,
                        38_000,
                        (testworld::YARD_Z + p.at[2] + dir * 60) * 1000,
                    )
                } else if p.name == "stair" {
                    // The proven scripted fixture stages the flight on the outside of its
                    // west-side slot, clear of the completed deck and its supporting beams.
                    v3(
                        (testworld::SITE_X + p.at[0] - 800) * 1000,
                        0,
                        (testworld::YARD_Z + p.at[2] - 2_400) * 1000,
                    )
                } else {
                    v3(
                        (testworld::SITE_X + 4_700) * 1000,
                        0,
                        (testworld::YARD_Z + p.at[2]) * 1000,
                    )
                };
                let orientation = if raise {
                    Quat::new(759_250_125, dir * 759_250_125, 0, 0).unwrap()
                } else {
                    Quat::IDENTITY
                };
                (
                    w.ground,
                    position,
                    orientation,
                    None,
                    Support::Surface {
                        surface: w.ground,
                        height: 0,
                    },
                )
            };
            ops.push(Op::Place {
                name: p.number,
                kind: pinned(&p.kind),
                parent: Ref::Node(parent),
                at: Spot {
                    slot,
                    position,
                    orientation,
                    support,
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            });
        }
        // Pre-seated supports need the same real joints as ordinary part:put.
        // Create only the plan's authored edges whose two parts are in this setup.
        let mut joint_name = places.len() as u64 + 1;
        for p in places.iter().filter(|p| seated(&p.name)) {
            let slot = &slots.iter().find(|(name, _)| *name == p.name).unwrap().1;
            for join in slot.get("joins").and_then(json::Value::arr).unwrap_or(&[]) {
                let name = join.get("to").and_then(json::Value::str).unwrap();
                let Some(other) = places
                    .iter()
                    .find(|other| other.name == name && seated(name))
                else {
                    continue;
                };
                ops.push(Op::Link {
                    name: joint_name,
                    ty: Name::new("mars:joint").unwrap(),
                    ends: [Ref::New(p.number), Ref::New(other.number)],
                    owner: replica::world_model::End::First,
                    field: 0,
                    row: Vec::new(),
                    door: None,
                    bare: true,
                });
                joint_name += 1;
            }
        }
        let mut maker = connect_socket(&socket);
        maker
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let mut basis = 0;
        let mut made = None;
        for seq in 1..=20 {
            let bytes = edit_batch_intent(&w, actor, seq, basis, ops.clone());
            maker
                .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            maker.write_all(&bytes).unwrap();
            let got = socket_answer(&mut maker);
            basis = got.version;
            if got.reason == "edit.stale" {
                continue;
            }
            assert_eq!(got.kind, 1, "fixture supports and loose parts: {got:?}");
            made = Some(got.names);
            break;
        }
        let made = made.expect("fixture edit");
        let parts = places
            .iter()
            .map(|p| (p.name.clone(), made[&p.number]))
            .collect();
        let hands = w
            .souls
            .iter()
            .take((souls + support_souls) as usize)
            .map(|s| Hand::new(&socket, &w, *s))
            .collect();
        let mut case = Case {
            w,
            server,
            hands,
            site,
            places,
            parts,
            joins: BTreeMap::new(),
            holders: Vec::new(),
            exact: exact.is_some(),
            setup,
        };
        if only == Some("beam_low_l") {
            case.standing_supports();
        }
        case
    }

    /// The beam starts with two frames held by real Souls, through the same raise commands tested on main.
    fn standing_supports(&mut self) {
        let g = self.w.ground;
        for (name, a, b) in [("upright_a", 0, 1), ("upright_b", 1, 2)] {
            let p = self.places.iter().find(|p| p.name == name).unwrap().clone();
            let dir = if name == "upright_b" { 1 } else { -1 };
            let z = (testworld::YARD_Z + p.at[2] + dir * 60) * 1000;
            let x = testworld::SITE_X * 1000;
            // The reversed lay swaps lifter/footer sides, as in the proven two-bay raise fixture.
            let side = -dir;
            for extra in [800_000, 0] {
                let beside = 609_500 + sim::activity::carry::raise::SIDE + extra;
                for (k, at) in [
                    (a, v3(x + side * beside, 0, z + dir * 3_658_000)),
                    (b, v3(x - side * beside, 0, z)),
                ] {
                    self.hands[k].walk_to(g, at);
                }
                for k in [a, b] {
                    let got = socket_end(&mut self.hands[k].s);
                    assert_eq!(got.kind, 1, "holder approaches: {got:?}");
                }
            }
            let other = body_of(&self.w, self.hands[b].soul);
            let got = self.hands[a].act(
                "activity:offer",
                g,
                BTreeMap::from([
                    (1, pinned_activity(&self.w, "mars:carry_activity")),
                    (2, Value::Text(Name::new("mars:front").unwrap())),
                    (3, Value::Array(vec![other.to_value()])),
                ]),
            );
            assert_eq!(got.kind, 1, "holder crew offered: {got:?}");
            let crew = created_by(&self.w, &got.entries, "mars:carry_activity@");
            let got = self.hands[b].act("activity:accept", crew, BTreeMap::new());
            assert_eq!(got.kind, 1, "holder accepts: {got:?}");
            let got = self.hands[a].act(
                "part:raise",
                crew,
                BTreeMap::from([
                    (1, self.parts[name].to_value()),
                    (4, self.site.to_value()),
                    (5, Value::Uint(p.number)),
                ]),
            );
            assert_eq!(got.kind, 1, "support raised: {got:?}");
            let until = Instant::now() + Duration::from_secs(60);
            loop {
                let held = logged(&self.w)
                    .iter()
                    .flat_map(|p| &p.effects)
                    .flat_map(|e| e.events.iter().flatten())
                    .filter(|e| {
                        e.name.as_str() == sim::activity::carry::grips::GRIPS
                            && e.fields.get(&1) == Some(&crew.to_value())
                    })
                    .filter_map(|e| {
                        sim::activity::carry::grips::Holds::read(&Value::Map(e.fields.clone()))
                    })
                    .next_back()
                    .is_some_and(|h| h.phase == sim::activity::carry::grips::HELD);
                if held {
                    break;
                }
                assert!(Instant::now() < until, "support never held");
                std::thread::sleep(Duration::from_millis(100));
            }
            let got = self.hands[b].act("activity:leave", crew, BTreeMap::new());
            assert_eq!(got.kind, 1, "one holder stays: {got:?}");
        }
        self.holders.push(self.hands.remove(0));
        self.holders.push(self.hands.remove(0));
        self.holders.push(self.hands.remove(0)); // the setup footer who already left
    }

    /// Move the existing nonjoining setup Soul through its ordinary authenticated Walk.
    pub fn setup_walk(&mut self, at: Vec3) -> Vec3 {
        let body = body_of(&self.w, self.setup.soul);
        let boundary = served_copy(&self.w).0.tree().next();
        let moved = self.setup.act(
            "eden:walk",
            self.w.ground,
            BTreeMap::from([(1, Value::Array(vec![int(at.x), int(at.y), int(at.z)]))]),
        );
        walked(
            &self.w,
            self.setup.soul,
            &moved,
            at,
            "nonjoining outsider ordinary Walk",
        );
        // A successful ordinary Walk receipt permits its arrival tolerance; it is not a stopped-body witness.
        let until = Instant::now() + Duration::from_secs(90);
        loop {
            let parts = logged(&self.w);
            let stop = parts
                .iter()
                .flat_map(|p| &p.effects)
                .filter(|e| e.envelope.sequence >= boundary)
                .filter_map(|e| match &e.body {
                    replica::effects::Body::Changes(changes) => Some(changes),
                    _ => None,
                })
                .flatten()
                .filter_map(|c| match &c.change {
                    replica::effects::Change::Motion(m) if m.node == body => Some(m),
                    _ => None,
                })
                .next_back();
            if let Some(stop) = stop
                && stop.linear == Vec3::ZERO
                && matches!(stop.pose.support, replica::pose::Support::Surface { surface, height: 0 } if surface == self.w.ground)
            {
                let mut latest = None;
                for part in &parts {
                    if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                        for (id, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                            if id == body {
                                latest = Some(pose);
                            }
                        }
                    }
                }
                if latest == Some(stop.pose) {
                    return stop.pose.position;
                }
            }
            assert!(
                Instant::now() < until,
                "outsider Walk never published a supported zero-linear stop matching its latest native body pose"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Restart the actual served process and reconnect its existing people without repeating joins.
    pub fn restart(&mut self) -> u64 {
        assert!(self.holders.is_empty());
        let people: Vec<_> = self.hands.iter().map(|h| (h.soul, h.sequence)).collect();
        let setup = (self.setup.soul, self.setup.sequence);
        self.hands.clear();
        self.server.child.kill().unwrap();
        self.server.child.wait().unwrap();
        let boundary = served_copy(&self.w).0.tree().next();
        let socket = self.w.dir.parent().unwrap().join("s");
        self.server = serve_with(&self.w, &socket, None);
        self.server.line("listening ", 120);
        self.hands = people
            .into_iter()
            .map(|(soul, sequence)| {
                let mut h = Hand::new(&socket, &self.w, soul);
                h.sequence = sequence;
                h
            })
            .collect();
        self.setup = Hand::new(&socket, &self.w, setup.0);
        self.setup.sequence = setup.1;
        boundary
    }

    pub fn setup_soul(&self) -> Id {
        self.setup.soul
    }

    pub fn setup_souls(&self) -> Vec<Id> {
        std::iter::once(self.setup_soul())
            .chain(self.holders.iter().map(|h| h.soul))
            .collect()
    }

    pub fn join(&mut self) {
        self.join_from(0);
    }

    /// Explicit authored participant setup: one ordinary Walk precedes each original join.
    pub fn join_after_setup_walks(&mut self) {
        self.join_from(1);
    }

    fn join_from(&mut self, prior_commands: u64) {
        assert!(
            self.hands
                .iter()
                .all(|hand| !self.setup_souls().contains(&hand.soul))
        );
        let got = self.setup.act(
            "activity:propose",
            self.site,
            BTreeMap::from([(1, pinned_activity(&self.w, "mars:carry_activity"))]),
        );
        assert_eq!(got.kind, 1, "propose: {got:?}");
        let activity = created_by(&self.w, &got.entries, "mars:carry_activity@");
        for hand in &mut self.hands {
            assert_eq!(
                hand.sequence, prior_commands,
                "participant command history matches the explicit setup contract"
            );
            let got = hand.act("activity:join", activity, BTreeMap::new());
            assert_eq!(
                hand.sequence,
                prior_commands + 1,
                "the participant sends exactly one join after its explicit setup"
            );
            assert_eq!(got.kind, 1, "join: {got:?}");
            let join = logged(&self.w)
                .iter()
                .flat_map(|p| &p.effects)
                .find_map(|e| {
                    if got.entries.contains(&e.envelope.sequence)
                        && let Cause::Intent(i) = e.envelope.cause
                    {
                        return Some(i);
                    }
                    None
                })
                .expect("join cause");
            self.joins.insert(body_of(&self.w, hand.soul), join);
        }
    }

    pub fn filled(&self, seconds: u64) {
        self.filled_places(&[], seconds);
    }

    /// A physical prefix check: keep the complete plan and staging, observe only these required places.
    pub fn filled_places(&self, names: &[&str], seconds: u64) {
        let required: Vec<_> = self
            .places
            .iter()
            .filter(|p| names.is_empty() || names.contains(&p.name.as_str()))
            .collect();
        let stock: BTreeMap<_, _> = self
            .places
            .iter()
            .map(|p| (self.parts[&p.name], p.kind.clone()))
            .collect();
        let kinds: Vec<_> = required.iter().map(|p| p.kind.clone()).collect();
        let until = Instant::now() + Duration::from_secs(seconds);
        loop {
            let (copy, _) = served_copy(&self.w);
            let tree = copy.tree();
            let occupied: Vec<_> = required
                .iter()
                .map(|p| {
                    let id = worldd::assembly::in_slot(tree, self.site, p.number)?;
                    let node = tree.node(tree.handle(id)?)?;
                    Some((
                        id,
                        replica::world_model::plain(node.kind().as_str()).to_owned(),
                    ))
                })
                .collect();
            let filled = if self.exact {
                super::member_bay::v1_stock::filled(&kinds, &stock, &occupied)
            } else {
                required
                    .iter()
                    .zip(&occupied)
                    .filter(|(p, actual)| {
                        actual
                            .as_ref()
                            .is_some_and(|(id, _)| *id == self.parts[&p.name])
                    })
                    .count()
            };
            if filled == required.len() {
                return;
            }
            let missing: Vec<_> = required
                .iter()
                .zip(&occupied)
                .filter(|(p, actual)| {
                    actual
                        .as_ref()
                        .is_none_or(|(id, kind)| kind != &p.kind || !stock.contains_key(id))
                })
                .map(|(p, _)| p.name.as_str())
                .collect();
            if Instant::now() >= until {
                let why: Vec<String> = self
                    .server
                    .lines
                    .try_iter()
                    .filter(|l| l.starts_with("worldd:"))
                    .collect();
                let waits: Vec<_> = logged(&self.w)
                    .into_iter()
                    .flat_map(|part| part.effects)
                    .flat_map(|effect| effect.events.into_iter().flatten())
                    .filter(|event| event.name.as_str() == "souls:member-waiting")
                    .collect();
                panic!(
                    "joined members filled {}/{}; missing={missing:?}; waits={waits:?}; {why:?}",
                    filled,
                    required.len()
                );
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    pub fn replay(&self) {
        let seal = || {
            let (mut r, _) = served_copy(&self.w);
            r.seal().unwrap().nodes
        };
        assert_eq!(seal(), seal(), "the same bytes on both replays");
    }
}

pub(super) fn one(tag: &str, place: &str) {
    let mut c = Case::build(tag, "deck_bay", Some(place), 2);
    c.join();
    c.filled(60);
}

/// Every native Part, including ticks whose only published change is a body pose.
fn restart_parts(w: &Seeded) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|record| !sim::recorder::is_input(record))
        .map(|record| replica::effects::Part::read(&record).unwrap())
        .collect()
}

/// Read the served journal, including its native body snapshots, before the completion
/// assertion can hide the safety and return evidence from a stalled set-in.
fn observe_restarted_beam(c: &Case, beam: Id, holders: &[(Id, Id, Id); 2], boundary: usize) {
    use sim::activity::carry::grips::{self, Holds};
    use worldd::assembly::{Carrier, out_of_reach};

    let entry = json::parse(include_str!(
        "../../../../../content/kinds/construction/deck_beam.json"
    ))
    .unwrap();
    let load = sim::activity::carry::Load::of(&entry)
        .unwrap()
        .held_at(Vec3::ZERO, Quat::IDENTITY)
        .unwrap();
    let until = Instant::now() + Duration::from_secs(25);
    loop {
        let (end, _) = served_copy(&c.w);
        let mut replay = replica::apply::Replica::start(end.header().stored()).unwrap();
        let mut bodies = BTreeMap::new();
        let mut body_ticks = BTreeMap::new();
        let mut holds = BTreeMap::<Id, Holds>::new();
        let mut previous_load = None;
        let mut previous_feet = BTreeMap::new();
        let (mut fit, mut reversed, mut returned) = (false, false, false);
        let (mut fit_track, mut fitted) = (None, false);
        let mut authorized_step = false;
        let mut named_wait = None;
        let mut beam_crew = None;
        let mut frame_samples = 0;
        let mut beam_samples = 0;
        for (record, part) in restart_parts(&c.w).into_iter().enumerate() {
            replay.apply(&part).unwrap();
            let tick = part.rest.get(&answers::TICK);
            let sequence = replay.tree().next().checked_sub(1);
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    bodies.insert(body, pose);
                    body_ticks.insert(body, tick.cloned());
                }
            }
            let reach_context = |body: Id,
                                 feet: &replica::pose::Pose,
                                 hands: [Vec3; 2],
                                 material: Id,
                                 pose: (Vec3, Quat)| {
                let contacts = hands.map(|local| {
                    let offset = pose.1.rotate(local).unwrap();
                    let world = Vec3::new(
                        pose.0.x + offset.x,
                        pose.0.y + offset.y,
                        pose.0.z + offset.z,
                    );
                    let dx = i128::from(world.x - feet.position.x);
                    let dz = i128::from(world.z - feet.position.z);
                    (
                        local,
                        world,
                        (dx * dx + dz * dz).isqrt(),
                        world.y - feet.position.y,
                    )
                });
                format!(
                    "record={record} seq={sequence:?} tick={tick:?} effect_at_us={:?} body={body:?} body_tick={:?} feet={feet:?} material={material:?} material_pose={pose:?} contacts(local,world,horizontal_um,up_um)={contacts:?}",
                    part.effects.last().map(|effect| effect.envelope.at),
                    body_ticks.get(&body),
                )
            };
            for effect in &part.effects {
                if record >= boundary
                    && effect
                        .events
                        .iter()
                        .flatten()
                        .any(|e| e.name.as_str() == "souls:member-step")
                {
                    assert!(
                        matches!(effect.envelope.cause, Cause::Intent(join) if c.joins.values().any(|original| *original == join)),
                        "member step lost its original join"
                    );
                    authorized_step = true;
                }
                for event in effect.events.iter().flatten() {
                    if record >= boundary
                        && event.name.as_str() == "souls:carry-track"
                        && event.fields.get(&2) == Some(&beam.to_value())
                    {
                        let crew =
                            replica::effects::read_id(event.fields.get(&1).unwrap()).unwrap();
                        let (Some(Value::Uint(since)), Some(Value::Uint(until))) =
                            (event.fields.get(&4), event.fields.get(&5))
                        else {
                            panic!("native fit track lacks times")
                        };
                        let phase = match event.fields.get(&3) {
                            Some(Value::Text(phase)) => phase.as_str(),
                            _ => panic!("native fit track lacks phase"),
                        };
                        if phase == "souls:fit" {
                            fit = true;
                            fit_track = Some((crew, *since, *until));
                        } else if phase == "souls:fitted"
                            && fit_track == Some((crew, *since, *until))
                        {
                            fitted = true;
                        }
                    }
                    if record >= boundary
                        && event.name.as_str() == "souls:member-waiting"
                        && fit
                        && let Some(Value::Bytes(code)) = event.fields.get(&2)
                    {
                        named_wait = Some(String::from_utf8_lossy(code).into_owned());
                    }
                    if event.name.as_str() != grips::GRIPS {
                        continue;
                    }
                    let crew = replica::effects::read_id(event.fields.get(&1).unwrap()).unwrap();
                    let h = Holds::read(&Value::Map(event.fields.clone())).unwrap();
                    if h.load == beam {
                        if !h.holds.is_empty() && h.phase != grips::RELEASED {
                            beam_crew = Some(crew);
                        }
                        if record >= boundary && h.phase == grips::RETURN {
                            assert!(fit, "return without admitted set-in");
                            reversed = true;
                        }
                        if record >= boundary && reversed && h.phase == grips::CARRY {
                            returned = true;
                        }
                    }
                    holds.insert(crew, h);
                }
            }
            // The original journal contains a legitimate two-holder raise. Reconstruct its
            // state, then enforce the retained one-holder facts only after this restart cut.
            if record < boundary {
                continue;
            }
            let tree = replay.tree();
            assert!(
                holders
                    .iter()
                    .all(|(frame, _, _)| tree.handle(*frame).is_some()),
                "original frame disappears after restart"
            );
            for (frame, _, _) in holders {
                let node = tree.node(tree.handle(*frame).unwrap()).unwrap();
                assert_eq!(
                    node.parent(),
                    Some(c.site),
                    "original frame leaves plan after restart"
                );
                let original_slot = c
                    .places
                    .iter()
                    .find(|p| c.parts[&p.name] == *frame)
                    .unwrap()
                    .number;
                assert_eq!(
                    node.slot(),
                    Some(original_slot),
                    "original frame leaves its place"
                );
            }
            if !holders.iter().all(|(frame, crew, body)| {
                holds.get(crew).is_some_and(|h| {
                    h.load == *frame
                        && h.phase == grips::HELD
                        && h.holds.iter().any(|hold| hold.body == *body)
                })
            }) {
                assert!(
                    beam_crew.is_none(),
                    "beam starts before both actual frame holders"
                );
                continue;
            }
            let solids: Vec<_> = holders
                .iter()
                .flat_map(|(frame, _, _)| {
                    sim::ground::scene::solids_under(
                        tree,
                        tree.handle(*frame).unwrap(),
                        tree.handle(c.w.ground).unwrap(),
                    )
                    .unwrap()
                })
                .collect();
            let fixed = sim::activity::carry::Fixed::with_heights(
                solids.iter().map(|s| s.ring).collect(),
                solids.iter().map(|s| [s.y0, s.y1]).collect(),
            );
            for (frame, crew, body) in holders {
                let node = tree.node(tree.handle(*frame).unwrap()).unwrap();
                assert_eq!(node.place().unwrap().support, Support::Slot);
                let activity = tree
                    .node(tree.handle(*crew).expect("original frame crew remains"))
                    .unwrap();
                assert_eq!(activity.parent(), Some(*frame));
                assert_eq!(
                    activity.fields().get(&replica::activity::F_STATE),
                    Some(&Value::Uint(2)),
                    "frame crew remains started"
                );
                assert!(
                    tree.links_at(*crew)
                        .iter()
                        .any(|link| tree.ty(link).as_str() == replica::activity::MEMBER
                            && link.other == *body),
                    "original holder remains a member"
                );
                let h = holds.get(crew).expect("original frame grip event");
                assert_eq!(h.load, *frame);
                assert_eq!(h.phase, grips::HELD);
                assert_eq!(h.holds.len(), 1);
                assert_eq!(h.holds[0].body, *body);
                let feet = bodies.get(body).expect("actual holder body");
                assert!(
                    matches!(feet.support, Support::Surface { surface, height: 0 } if surface == c.w.ground)
                );
                let pose = sim::ground::scene::xform_to(
                    tree,
                    tree.handle(*frame).unwrap(),
                    tree.handle(c.w.ground).unwrap(),
                )
                .unwrap();
                out_of_reach(
                    &[Carrier {
                        body: *body,
                        feet: feet.position,
                        reach: 2_060_000,
                        grip: h.holds[0].middle(),
                        hands: Some(h.holds[0].hands),
                    }],
                    (pose.pos, pose.rot),
                )
                .unwrap_or_else(|error| {
                    panic!(
                        "first unsafe frame contact: {error}; {}",
                        reach_context(*body, feet, h.holds[0].hands, *frame, (pose.pos, pose.rot))
                    )
                });
                frame_samples += 1;
            }
            if reversed {
                let node = tree
                    .node(tree.handle(beam).expect("original beam retained"))
                    .unwrap();
                if node.parent() == Some(c.w.ground)
                    && matches!(node.place().unwrap().support, Support::Surface { surface, height: 0 } if surface == c.w.ground)
                {
                    assert!(fit && frame_samples > 0 && beam_samples > 0);
                    let pose = sim::ground::scene::xform_to(
                        tree,
                        tree.handle(beam).unwrap(),
                        tree.handle(c.w.ground).unwrap(),
                    )
                    .unwrap();
                    sim::activity::carry::node_way(
                        &fixed,
                        &load,
                        0,
                        previous_load.expect("last native held beam pose"),
                        (pose.pos, pose.rot),
                    )
                    .unwrap();
                    let (_, band) =
                        sim::activity::carry::outline_at(&load, (pose.pos, pose.rot), 0).unwrap();
                    assert!(band[0] >= 0, "lowered beam geometry is below ground");
                    assert!(
                        authorized_step,
                        "lowered beam had no originally joined member step"
                    );
                    for body in previous_feet.keys() {
                        let feet = bodies.get(body).expect("native returned carrier body");
                        assert!(
                            matches!(feet.support, Support::Surface { surface, height: 0 } if surface == c.w.ground)
                        );
                        assert!(
                            c.joins.contains_key(body),
                            "returned carrier has no original join"
                        );
                    }
                    eprintln!(
                        "restart beam: {frame_samples} frame and {beam_samples} working samples; admitted set-in, named return, safe original load lowered; waiting code={named_wait:?}"
                    );
                    return;
                }
            }
            let Some(crew) = beam_crew else {
                continue;
            };
            let Some(h) = holds
                .get(&crew)
                .filter(|h| h.load == beam && !h.holds.is_empty() && h.phase != grips::RELEASED)
            else {
                continue;
            };
            let node = tree
                .node(tree.handle(beam).expect("original beam retained"))
                .unwrap();
            if node.parent() != Some(crew) {
                continue;
            }
            assert_eq!(node.slot(), Some(sim::activity::carry::SLOT));
            assert_eq!(node.place().unwrap().support, Support::Slot);
            let pose = if tree
                .node(tree.handle(crew).unwrap())
                .unwrap()
                .fields()
                .contains_key(&replica::activity::F_RIDES)
            {
                super::member_beam::carried_pose(tree, beam, c.w.ground).unwrap()
            } else {
                sim::ground::scene::xform_to(
                    tree,
                    tree.handle(beam).unwrap(),
                    tree.handle(c.w.ground).unwrap(),
                )
                .unwrap()
            };
            if let Some(before) = previous_load.replace((pose.pos, pose.rot)) {
                sim::activity::carry::node_way(&fixed, &load, 0, before, (pose.pos, pose.rot))
                    .unwrap();
            }
            for hold in &h.holds {
                assert!(
                    c.joins.contains_key(&hold.body),
                    "working carrier lost original join"
                );
                assert!(
                    tree.links_at(crew)
                        .iter()
                        .any(|link| tree.ty(link).as_str() == replica::activity::MEMBER
                            && link.other == hold.body),
                    "working hold lacks membership"
                );
                let feet = bodies.get(&hold.body).expect("actual working body");
                assert!(
                    matches!(feet.support, Support::Surface { surface, height: 0 } if surface == c.w.ground)
                );
                out_of_reach(
                    &[Carrier {
                        body: hold.body,
                        feet: feet.position,
                        reach: 2_060_000,
                        grip: hold.middle(),
                        hands: Some(hold.hands),
                    }],
                    (pose.pos, pose.rot),
                )
                .unwrap_or_else(|error| {
                    panic!(
                        "first unsafe working contact: {error}; {}",
                        reach_context(hold.body, feet, hold.hands, beam, (pose.pos, pose.rot))
                    )
                });
                if let Some(before) = previous_feet.insert(hold.body, feet.position) {
                    assert!(
                        worldd::assembly::walk_clear(&fixed, before, feet.position),
                        "working body crosses standing frame"
                    );
                }
                for (frame, _, _) in holders {
                    let frame_node = tree.node(tree.handle(*frame).unwrap()).unwrap();
                    assert!(
                        !sim::ground::scene::cut_at(
                            tree,
                            c.w.ground,
                            *frame,
                            replica::pose::Frame {
                                node: c.site,
                                slot: frame_node.slot()
                            },
                            frame_node.place().unwrap().position,
                            frame_node.place().unwrap().orientation,
                            sim::ground::HUMAN_RADIUS,
                            feet.position,
                        )
                        .unwrap(),
                        "working body enters standing frame"
                    );
                }
            }
            beam_samples += 1;
            if returned && h.phase == grips::CARRY {
                assert!(fit && reversed && frame_samples > 0);
                eprintln!(
                    "restart beam: {frame_samples} frame and {beam_samples} working samples; admitted set-in, named return, safe original load; waiting code={named_wait:?}"
                );
                return;
            }
        }
        let seated = worldd::assembly::in_slot(
            end.tree(),
            c.site,
            c.places
                .iter()
                .find(|p| p.name == "beam_low_l")
                .unwrap()
                .number,
        ) == Some(beam);
        if seated && fitted {
            assert!(fit, "beam never entered an admitted set-in");
            assert!(
                frame_samples > 0 && beam_samples > 0,
                "seating lacks native frame or held beam samples"
            );
            eprintln!(
                "restart beam: {frame_samples} frame and {beam_samples} working samples; fit={fit} fitted={fitted} reversed={reversed} returned={returned}"
            );
            return;
        }
        if Instant::now() >= until {
            assert!(frame_samples > 0, "no post-restart supported frame samples");
            assert!(beam_samples > 0, "no post-restart held beam samples");
            panic!(
                "no admitted fit and completed safe return or seating; fit={fit} fitted={fitted} seated={seated} reversed={reversed}"
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A6's loose-part reduction: accepted creator mistakes change current facts during an approach.
/// This does not yet cover a wrongly seated, supported assembly part.
#[test]
fn one_beam_follows_accepted_creator_relocation_without_another_join() {
    let mut c = Case::build("ms-a6-beam", "deck_bay", Some("beam_low_l"), 2);
    c.join();
    let load = c.parts["beam_low_l"];
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let approaching = logged(&c.w)
            .iter()
            .flat_map(|p| &p.effects)
            .flat_map(|e| e.events.iter().flatten())
            .any(|e| {
                e.name.as_str() == "souls:member-step"
                    && c.joins
                        .keys()
                        .any(|body| e.fields.get(&2) == Some(&body.to_value()))
                    && e.fields.get(&3) == Some(&Value::Text(Name::new("souls:walk").unwrap()))
            });
        if approaching {
            break;
        }
        assert!(Instant::now() < until, "members never began their approach");
        std::thread::sleep(Duration::from_millis(20));
    }
    let original_joins = c.joins.clone();
    let (_, actor) = creator(0xe4);
    let socket = c.w.dir.parent().unwrap().join("s");
    let mut maker = connect_socket(&socket);
    maker
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let mut basis = 0;
    let mut sequence = 21;
    for (x, z) in [(70_200_000, -22_000_000), (71_700_000, -22_000_000)] {
        let (copy, _) = served_copy(&c.w);
        assert_eq!(
            copy.tree()
                .node(copy.tree().handle(load).unwrap())
                .unwrap()
                .parent(),
            Some(c.w.ground),
            "creator edits must still concern a loose part"
        );
        let position = v3(x, 0, z);
        let orientation = Quat::from_yaw_mdeg(90_000).unwrap();
        let mut accepted = false;
        for _ in 0..20 {
            let bytes = edit_batch_intent(
                &c.w,
                actor,
                sequence,
                basis,
                vec![Op::Move {
                    node: Ref::Node(load),
                    at: Spot {
                        slot: None,
                        position,
                        orientation,
                        support: Support::Surface {
                            surface: c.w.ground,
                            height: 0,
                        },
                    },
                }],
            );
            sequence += 1;
            maker
                .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            maker.write_all(&bytes).unwrap();
            let got = socket_answer(&mut maker);
            basis = got.version;
            if got.reason == "edit.stale" {
                continue;
            }
            assert_eq!(
                got.kind, 1,
                "creator relocation must actually commit: {got:?}"
            );
            accepted = true;
            break;
        }
        assert!(accepted, "creator relocation exhausted stale retries");
        let (copy, _) = served_copy(&c.w);
        let node = copy.tree().node(copy.tree().handle(load).unwrap()).unwrap();
        assert_eq!(
            node.place().unwrap().position,
            position,
            "canonical moved position"
        );
        assert_eq!(
            node.place().unwrap().orientation,
            orientation,
            "canonical mistaken orientation"
        );
    }
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.filled(60);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    assert_eq!(c.joins, original_joins);
    c.replay();
}

/// A4's bounded recovery seam: restart one actual working child after lift, without replaying joins.
#[test]
fn one_beam_resumes_after_restart_without_another_join() {
    use sim::activity::carry::grips::{CARRY, GRIPS, Holds};
    let mut c = Case::build("ms-a4-beam", "deck_bay", Some("beam_low_l"), 2);
    c.join();
    let load = c.parts["beam_low_l"];
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let (copy, _) = served_copy(&c.w);
        let tree = copy.tree();
        let carried = tree
            .handle(load)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.parent())
            .filter(|parent| *parent != c.site)
            .is_some_and(|crew| {
                logged(&c.w)
                    .iter()
                    .flat_map(|p| &p.effects)
                    .flat_map(|e| e.events.iter().flatten())
                    .any(|ev| {
                        ev.name.as_str() == GRIPS
                            && ev.fields.get(&1) == Some(&crew.to_value())
                            && Holds::read(&Value::Map(ev.fields.clone()))
                                .is_some_and(|h| h.load == load && h.phase == CARRY)
                    })
            });
        if carried {
            assert_eq!(
                worldd::assembly::in_slot(
                    tree,
                    c.site,
                    c.places
                        .iter()
                        .find(|p| p.name == "beam_low_l")
                        .unwrap()
                        .number,
                ),
                None
            );
            break;
        }
        assert!(
            Instant::now() < until,
            "the beam never reached an actual child carry"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    let original_joins = c.joins.clone();
    let mut frame_holds = BTreeMap::new();
    for event in logged(&c.w)
        .iter()
        .flat_map(|p| &p.effects)
        .flat_map(|e| e.events.iter().flatten())
    {
        if event.name.as_str() == GRIPS {
            let crew = replica::effects::read_id(event.fields.get(&1).unwrap()).unwrap();
            let h = Holds::read(&Value::Map(event.fields.clone())).unwrap();
            for frame in [c.parts["upright_a"], c.parts["upright_b"]] {
                if h.load == frame
                    && h.phase == sim::activity::carry::grips::HELD
                    && !h.holds.is_empty()
                {
                    frame_holds.insert(frame, crew);
                }
            }
        }
    }
    let holders = ["upright_a", "upright_b"].map(|name| {
        let frame = c.parts[name];
        let crew = frame_holds[&frame];
        let body = body_of(
            &c.w,
            c.holders[if name == "upright_a" { 0 } else { 1 }].soul,
        );
        (frame, crew, body)
    });
    let participants: Vec<_> = c.hands.iter().map(|h| (h.soul, h.sequence)).collect();
    let socket = c.w.dir.parent().unwrap().join("s");
    c.hands.clear();
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    let journal_boundary = restart_parts(&c.w).len();
    c.server = serve_with(&c.w, &socket, None);
    c.server.line("listening ", 120);
    for (soul, sequence) in participants {
        let mut hand = Hand::new(&socket, &c.w, soul);
        hand.sequence = sequence;
        c.hands.push(hand);
    }
    assert_eq!(c.joins, original_joins, "restart changed original joins");
    observe_restarted_beam(&c, load, &holders, journal_boundary);
    c.replay();
    c.filled(60);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    assert_eq!(c.joins, original_joins);
    c.replay();
}

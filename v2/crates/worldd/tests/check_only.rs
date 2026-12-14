//! #8271: a creator's edit marked check only (`edit::wire::CHECK`) is planned by the world's own edit checker with
//! every rule an edit meets and answered as its commit would answer it, with nothing written. Through the gateway on
//! a served world with a Soul: five batches the world refuses (a thing through a thing, a thing under a table's top,
//! a beam that would bury the Soul, a kind the world does not have, a place off the ground) are refused alike,
//! checked and then sent, each check leaving the tree and the log as they were; a batch the world takes is a receipt
//! with no entries and no names, and then commits.
#![allow(clippy::disallowed_methods)]
include!("creator_restart/support.rs");
include!("creator_geometry/actor.rs");
include!("creator_geometry/fixture.rs");
const M: i64 = 1_000_000;

struct Case {
    w: Seeded,
    socket: PathBuf,
    _process: Served,
    hand: Hand,
    actor: Actor,
    ws: Ws,
    support: Id,
    beam: Name,
    load: Name,
    sequence: u64,
}

impl Case {
    async fn new(tag: &str) -> Self {
        let d = scratch(tag);
        let mut f = json::parse(&facts(&d, false)).unwrap();
        let json::Value::Obj(top) = &mut f else {
            panic!("facts")
        };
        let things = top.iter_mut().find(|(k, _)| k == "things").unwrap();
        let json::Value::Arr(things) = &mut things.1 else {
            panic!("things")
        };
        things.retain(|t| t.get("id").and_then(json::Value::str) != Some("low"));
        let text = f.to_json();
        let support = import_eden::load(&text).unwrap().nodes["supports"];
        let w = seed_entries(&d, &text, 1, (-40, 35), Some(&d.join("entries")));
        let (id, actor) = creator(0xc8);
        static_creator(&w, id);
        let socket = d.join("s");
        let process = serve_with(&w, &socket, None);
        process.line("listening ", 120);
        let meta =
            json::parse(&std::fs::read_to_string(w.dir.join("world.json")).unwrap()).unwrap();
        let scope =
            replica::encode::from_hex(meta.get("souls_scope").and_then(json::Value::str).unwrap())
                .unwrap()
                .try_into()
                .unwrap();
        let soul = Id::new(Scope(scope), 1).unwrap();
        let hand = Hand::new(&socket, &w, soul);
        let (copy, _) = served_copy(&w);
        let kind = |plain: &str| {
            copy.header()
                .kinds
                .iter()
                .find(|k| k.as_str().starts_with(plain))
                .unwrap()
                .clone()
        };
        let (beam, load) = (kind("mars:rack_beam@"), kind("test:crate@"));
        let (url, tokens) = gateway(&socket, &[actor]).await;
        let ws = sign_in(&url, &tokens[0]).await;
        Self {
            w,
            socket,
            _process: process,
            hand,
            actor,
            ws,
            support,
            beam,
            load,
            sequence: 0,
        }
    }

    fn walk(&mut self, at: Vec3) {
        self.hand.walk_to(self.w.ground, at);
        let got = socket_end(&mut self.hand.s);
        assert_eq!(got.kind, 1, "walk: {got:?}");
    }

    /// A crate placed on the ground at `(x, z)` m, with `fields`.
    fn crate_at(&self, x: i64, z: i64, fields: BTreeMap<u64, Value>) -> Op {
        Op::Place {
            name: 1,
            kind: self.load.clone(),
            parent: Ref::Node(self.w.ground),
            at: Spot {
                slot: None,
                position: v3(x * M, 0, z * M),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: self.w.ground,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields,
        }
    }

    fn beam_op(&self) -> Op {
        Op::Place {
            name: 1,
            kind: self.beam.clone(),
            parent: Ref::Node(self.support),
            at: Spot {
                slot: Some(1),
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }
    }

    /// `ops` sent once, as an edit or (with `check`) checked only, planned against the served version.
    async fn send(&mut self, ops: Vec<Op>, check: bool) -> Got {
        let (copy, _) = served_copy(&self.w);
        self.sequence += 1;
        let bytes = edit_batch_intent(&self.w, self.actor, self.sequence, copy.version(), ops);
        let mut i = Intent::read(&bytes).unwrap();
        i.parameters = replica::edit::wire::with_check(i.parameters, check);
        send(&mut self.ws, encode(&i.to_value()).unwrap()).await.0
    }

    /// `ops` checked, then sent: both refused by `reason`, with the same detail, the check leaving the tree as it
    /// was.
    async fn refused_alike(&mut self, ops: Vec<Op>, reason: &str, what: &str) {
        let (before, _) = served_copy(&self.w);
        let log = logged(&self.w);
        let checked = self.send(ops.clone(), true).await;
        let (after, _) = served_copy(&self.w);
        assert_eq!(
            before.version(),
            after.version(),
            "{what}: the check wrote nothing"
        );
        assert_eq!(before.tree().to_state(), after.tree().to_state(), "{what}");
        assert_eq!(log, logged(&self.w), "{what}: the check logged nothing");
        let sent = self.send(ops, false).await;
        refused_as(&sent, reason, what);
        refused_as(&checked, reason, what);
        // A thing the batch places is named by a reserved id, and the check and the edit each reserve their own.
        assert_eq!(
            minted(&checked.detail),
            minted(&sent.detail),
            "{what}: the same refusal"
        );
        println!("{what}: {} {}", sent.reason, sent.detail);
    }
}

/// The log's records but its bodies' rows (a standing Soul's are written as the clock runs) and the gateway's word of
/// who is connected (written once, as this test's connection reaches the world): parts' effects and answers, and every
/// other input record, in order.
fn logged(w: &Seeded) -> Vec<Vec<u8>> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter_map(|r| {
            if sim::recorder::is_input(&r) {
                let (_, inputs) = sim::recorder::read(&r).unwrap();
                let presence =
                    |i: &sim::recorder::Input| matches!(i, sim::recorder::Input::Presence { .. });
                return (!inputs.iter().all(presence)).then_some(r);
            }
            let mut p = replica::effects::Part::read(&r).unwrap();
            p.rest.remove(&answers::BODIES);
            // The clock writes the answers of every part, none or some.
            if p.rest.get(&answers::ANSWERED) == Some(&Value::Array(Vec::new())) {
                p.rest.remove(&answers::ANSWERED);
            }
            (!p.effects.is_empty()
                || p.rest
                    .keys()
                    .any(|k| *k != answers::TICK && *k != answers::STATE))
            .then(|| encode(&p.to_value()).unwrap())
        })
        .collect()
}

/// `detail` with each id (`<scope>:<counter>`) written `<id>`.
fn minted(detail: &str) -> String {
    detail
        .split(' ')
        .map(|w| {
            let id = w.split_once(':').is_some_and(|(a, b)| {
                !a.is_empty()
                    && a.bytes().all(|c| c.is_ascii_digit())
                    && b.bytes().all(|c| c.is_ascii_digit())
            });
            if id { "<id>" } else { w }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every part the world logged, inputs aside (`body_at` reads them).
fn all_parts(w: &Seeded) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(&r).unwrap())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_check_only_edit_is_refused_as_the_edit_is_and_writes_nothing() {
    use sim::ground::scene::F_SOLIDS;
    let mut c = Case::new("chk-only").await;
    // A thing through a thing: a crate where the crate stands.
    let through = c.crate_at(-36, 38, BTreeMap::new());
    c.refused_alike(
        vec![through],
        "edit.overlaps-thing",
        "a crate through the crate",
    )
    .await;
    // Off the ground.
    let off = c.crate_at(5_000, 5_000, BTreeMap::new());
    c.refused_alike(vec![off], "edit.off-ground", "a crate off the ground")
        .await;
    // A structure fault: a beam in a slot its support has not.
    let mut slotless = c.beam_op();
    if let Op::Place { at, .. } = &mut slotless {
        at.slot = Some(99);
    }
    c.refused_alike(
        vec![slotless],
        "edit.child-not-admitted",
        "a beam in no slot",
    )
    .await;
    // A kind the world does not have.
    let mut unknown = c.crate_at(-44, 46, BTreeMap::new());
    if let Op::Place { kind, .. } = &mut unknown {
        *kind = Name::new("test:nothing@0000000000000000").unwrap();
    }
    c.refused_alike(
        vec![unknown],
        "edit.kind-unknown",
        "a kind the world has not",
    )
    .await;
    // A batch the world takes: checked, a receipt with no entries and nothing written; then sent, committed.
    let (before, _) = served_copy(&c.w);
    let log = logged(&c.w);
    let legs = [[-1000, -1300], [1000, -1300], [-1000, 1300], [1000, 1300]]
        .map(|[x, z]| Value::Array([x, z, 25, 25, 0, 0, 750].map(int).to_vec()));
    let table = c.crate_at(
        -44,
        40,
        BTreeMap::from([(F_SOLIDS, Value::Array(legs.to_vec()))]),
    );
    let checked = c.send(vec![table.clone()], true).await;
    assert_eq!(checked.kind, 1, "the table, checked: {checked:?}");
    assert!(checked.entries.is_empty(), "a check writes no entry");
    assert!(checked.names.is_empty(), "a check names no id");
    let (after, _) = served_copy(&c.w);
    assert_eq!(before.version(), after.version(), "the check wrote nothing");
    assert_eq!(before.tree().to_state(), after.tree().to_state());
    assert_eq!(log, logged(&c.w), "the check logged nothing");
    let placed = c.send(vec![table], false).await;
    assert_eq!(placed.kind, 1, "the table, sent: {placed:?}");
    assert!(!placed.entries.is_empty(), "the edit writes its entries");
    // A Soul's check, from one with no body here yet: refused before the world gives it one.
    let (before, log) = (served_copy(&c.w).0, logged(&c.w));
    let mut unborn = Hand::new(&c.socket, &c.w, Id::new(c.hand.soul.scope(), 2).unwrap());
    let ops = replica::edit::wire::parameters(&[c.crate_at(-44, 46, BTreeMap::new())]);
    unborn.send_to(
        replica::edit::wire::VERB,
        None,
        replica::edit::wire::with_check(ops, true),
    );
    let got = socket_end(&mut unborn.s);
    refused_as(&got, "edit.not-the-creator", "a Soul's check");
    let (after, _) = served_copy(&c.w);
    assert_eq!(before.tree().to_state(), after.tree().to_state());
    assert_eq!(log, logged(&c.w), "a Soul's check logs nothing");
    // A check that carries words is refused by name: the text store would keep them.
    let words = Value::Map(BTreeMap::from([(23, Value::Bytes(b"hello".to_vec()))]));
    let said = c.crate_at(-44, 46, BTreeMap::from([(200, words)]));
    let got = c.send(vec![said], true).await;
    refused_as(&got, "edit.check-has-words", "a check with words");
    assert_eq!(log, logged(&c.w), "a check with words logs nothing");
    // Through a table's top: a box 1 m tall between its legs, clear of each (one wholly under the top, as the 0.6 m
    // crate, is taken).
    let post = Value::Array(vec![Value::Array(
        [0, 0, 300, 300, 0, 0, 1000].map(int).to_vec(),
    )]);
    let under = c.crate_at(-44, 40, BTreeMap::from([(F_SOLIDS, post)]));
    c.refused_alike(
        vec![under],
        "edit.overlaps-thing",
        "a box through the table's top",
    )
    .await;
    // Build safety on a Soul: a beam laid on the supports over the Soul.
    c.walk(v3(-36 * M, 0, 30 * M));
    let beam = c.beam_op();
    let body = body_of(&c.w, c.hand.soul);
    let at = body_at(&c.w, body);
    c.refused_alike(vec![beam], "edit.would-bury", "a beam over the Soul")
        .await;
    assert_eq!(body_at(&c.w, body), at, "the Soul stands where it stood");
}

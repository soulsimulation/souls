//! W3's list and create on an in-memory store, with a starter that counts its forks.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use replica::encode::Name;
use replica::ids::{Id, Scope};

use super::*;
use crate::directory::store::{Memory, Object};

/// A store that counts its reads.
#[derive(Clone, Copy)]
struct Counted<'a> {
    inner: &'a Memory,
    gets: &'a AtomicUsize,
}

impl Store for Counted<'_> {
    fn get(&self, key: &str) -> R<Option<Object>> {
        self.gets.fetch_add(1, Ordering::SeqCst);
        self.inner.get(key)
    }
    fn put(&self, key: &str, bytes: &[u8], when: When) -> R<String> {
        self.inner.put(key, bytes, when)
    }
    fn delete(&self, key: &str) -> R<()> {
        self.inner.delete(key)
    }
}

fn person(n: u8) -> Id {
    Id::new(Scope([n; 16]), 0).expect("an id")
}

fn worlds<'a>(
    store: &'a Memory,
    gets: &'a AtomicUsize,
    forks: Arc<AtomicUsize>,
) -> Worlds<Counted<'a>> {
    let mut templates = BTreeMap::new();
    templates.insert(
        "eden-2026".to_owned(),
        Template {
            dir: "eden-2026".into(),
            lineage: [0xe0; 16],
            zone: Id::new(Scope([0xe0; 16]), 1).expect("an id"),
        },
    );
    Worlds::new(
        Directory::new(
            Counted { inner: store, gets },
            Name::new("m1").expect("a name"),
        ),
        templates,
        Box::new(move |_| {
            forks.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }),
    )
}

fn ask(key: &str, name: &str, label: &str) -> Ask {
    Ask {
        key: key.into(),
        name: name.into(),
        template: "eden-2026".into(),
        label: label.into(),
        time_zone: None,
    }
}

const DAY: u64 = 24 * 3600;

#[test]
fn a2_the_list_is_one_fresh_authoritative_read() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = worlds(&store, &gets, forks);
    w.create(&ask("k1", "first", "Ann"), person(1), 0, 10 * DAY)
        .expect("made");
    // Each list reads the same one object, so a root operator's archive/restore cannot leave a stale list.
    let (gets2, forks2) = (AtomicUsize::new(0), Arc::new(AtomicUsize::new(0)));
    let cold = worlds(&store, &gets2, forks2);
    let first = cold.list().expect("a list");
    assert_eq!(
        gets2.load(Ordering::SeqCst),
        1,
        "one read of the store, cold"
    );
    for _ in 0..10 {
        assert_eq!(cold.list().expect("a list"), first);
    }
    assert_eq!(
        gets2.load(Ordering::SeqCst),
        11,
        "one authoritative read per list"
    );
    let rows = first["worlds"].as_array().expect("rows");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], "first");
    assert_eq!(rows[0]["label"], "Ann");
    assert_eq!(rows[0]["template"], "eden-2026");
    assert_eq!(
        rows[0]["awake"], false,
        "this machine has not seen its record: no world was asked"
    );
    // Its cached claim supplies awake without waking the world; the list itself is still one fresh read.
    let before = gets.load(Ordering::SeqCst);
    assert_eq!(w.list().expect("a list")["worlds"][0]["awake"], true);
    assert_eq!(gets.load(Ordering::SeqCst), before + 1);
}

#[test]
fn a4_two_clicks_make_one_world() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = Arc::new(worlds(&store, &gets, forks.clone()));
    let answers: Vec<_> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..2)
            .map(|_| s.spawn(|| w.create(&ask("click-1", "twice", "Ann"), person(1), 0, 10 * DAY)))
            .collect();
        hs.into_iter().map(|h| h.join().expect("joined")).collect()
    });
    assert_eq!(forks.load(Ordering::SeqCst), 1, "one fork");
    assert_eq!(
        answers[0], answers[1],
        "the second click gets the first's world"
    );
    assert!(answers[0].is_ok());
    assert_eq!(
        w.list().expect("a list")["worlds"]
            .as_array()
            .expect("rows")
            .len(),
        1
    );
    // A second key for the same name is G9's refusal, and makes nothing.
    let e = w
        .create(&ask("click-2", "twice", "Ann"), person(1), 0, 10 * DAY)
        .expect_err("taken");
    assert_eq!(e.name, "name-taken");
    assert_eq!(forks.load(Ordering::SeqCst), 1);
}

/// Registers `n` imported worlds (`imp-<i>`) founded by `creator`, made at `made`, as the operator's
/// `register-world` does.
fn import(store: &Memory, creator: Id, n: u8, made: u64) {
    for i in 1..=n {
        let name = format!("imp-{i}");
        register::register(
            store,
            &register::Imported {
                name: &name,
                label: "Bo",
                lineage: [0x40 + i; 16],
                zone: Id::new(Scope([0x40 + i; 16]), 1).expect("an id"),
                creator,
                now: made,
            },
        )
        .expect("registered");
    }
}

#[test]
fn a5_imported_worlds_count_toward_no_limit() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let made = 1_000_000u64;
    // Six imported worlds, the last a minute ago, founded by a first-day account: more than every limit.
    import(&store, person(2), 6, made + 60);
    let w = worlds(&store, &gets, forks);
    assert_eq!(
        w.list().expect("a list")["worlds"].as_array().map(Vec::len),
        Some(6)
    );
    w.create(&ask("a", "new-1", "Bo"), person(2), made, made + 120)
        .expect("imported worlds count toward no limit");
    // Worlds made through New world still count: the hour, then the first day, then five.
    let e = w
        .create(&ask("b", "new-2", "Bo"), person(2), made, made + 180)
        .expect_err("an hour");
    assert_eq!(e.name, "world-limit-hourly");
    w.create(&ask("c", "new-2", "Bo"), person(2), made, made + 3800)
        .expect("after the hour");
    let e = w
        .create(&ask("d", "new-3", "Bo"), person(2), made, made + 8000)
        .expect_err("the first day");
    assert_eq!(e.name, "world-limit-new-account");
    for i in 3..=5 {
        w.create(
            &ask(&format!("o{i}"), &format!("new-{i}"), "Bo"),
            person(2),
            made,
            made + DAY + i,
        )
        .expect("an older account");
    }
    let e = w
        .create(&ask("o6", "new-6", "Bo"), person(2), made, made + 2 * DAY)
        .expect_err("five made");
    assert_eq!(e.name, "world-limit");
}

#[test]
fn archived_worlds_free_allowance_without_losing_their_rows_or_names() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = worlds(&store, &gets, forks.clone());
    for i in 0..5 {
        let name = format!("old-{i}");
        w.create(&ask(&name, &name, "Ann"), person(1), 0, 10 * DAY)
            .unwrap();
        let phase = archive::begin(&store, &name, Some(person(1)), &name, false).unwrap();
        archive::finish(&store, &phase).unwrap();
    }
    assert!(
        w.mine(person(1)).unwrap()["worlds"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let (_, before) = read_rows(&store).unwrap();
    // A fresh directory uses retained archive state, not a process-local allowance.
    let cold = worlds(&store, &gets, forks.clone());
    cold.create(&ask("new", "new", "Ann"), person(1), 0, 11 * DAY)
        .expect("five completed archives occupy no allowance");
    let (_, after) = read_rows(&store).unwrap();
    assert_eq!(after.len(), 6);
    for row in before {
        assert!(after.contains(&row), "the full archived row is retained");
    }
    assert_eq!(
        cold.create(&ask("old-again", "old-0", "Ann"), person(1), 0, 11 * DAY)
            .unwrap_err()
            .name,
        "name-taken",
        "archiving does not free the reserved address"
    );
    cold.create(&ask("other", "other", "Bo"), person(2), 0, 11 * DAY)
        .expect("one owner's retained worlds do not charge another");
    assert_eq!(forks.load(Ordering::SeqCst), 7);
}

#[test]
fn archived_world_allowance_keeps_unfinished_operations_charged() {
    for (phase, pending) in [
        (None, false),
        (Some("active"), false),
        (Some("archiving"), false),
        (Some("restoring"), false),
        (Some("unknown"), false),
        (Some(""), false),
        (None, true),
        (Some("archived"), true),
    ] {
        let (store, gets, forks) = (
            Memory::default(),
            AtomicUsize::new(0),
            Arc::new(AtomicUsize::new(0)),
        );
        let w = worlds(&store, &gets, forks.clone());
        for i in 0..5 {
            let name = format!("held-{i}");
            w.create(&ask(&name, &name, "Ann"), person(1), 0, 10 * DAY)
                .unwrap();
        }
        let (etag, rows) = read_rows(&store).unwrap();
        write_rows(&store, etag, rows, |rows| {
            if let Some(state) = phase {
                rows[0][archive::FIELD] = json!({"state": state});
            }
            if pending {
                rows[0]["ready"] = json!(false);
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(
            w.create(&ask("sixth", "sixth", "Ann"), person(1), 0, 10 * DAY)
                .unwrap_err()
                .name,
            "world-limit",
            "phase {phase:?}, pending {pending} must retain its slot"
        );
        assert_eq!(forks.load(Ordering::SeqCst), 5);
    }
}

#[test]
fn archived_world_allowance_is_taken_once_by_concurrent_creates() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = worlds(&store, &gets, forks.clone());
    for i in 0..5 {
        let name = format!("held-{i}");
        w.create(&ask(&name, &name, "Ann"), person(1), 0, 10 * DAY)
            .unwrap();
    }
    let phase = archive::begin(&store, "held-0", Some(person(1)), "held-0", false).unwrap();
    archive::finish(&store, &phase).unwrap();
    let answers = std::thread::scope(|s| {
        let a = s.spawn(|| w.create(&ask("a", "new-a", "Ann"), person(1), 0, 10 * DAY));
        let b = s.spawn(|| w.create(&ask("b", "new-b", "Ann"), person(1), 0, 10 * DAY));
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert_eq!(answers.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        answers.iter().find_map(|r| r.as_ref().err()).unwrap().name,
        "world-limit"
    );
    assert_eq!(forks.load(Ordering::SeqCst), 6);
}

#[test]
fn archived_worlds_still_count_toward_first_day_creation_limits() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = worlds(&store, &gets, forks);
    let made = 1_000_000;
    w.create(&ask("first", "first", "Ann"), person(1), made, made + 60)
        .unwrap();
    let phase = archive::begin(&store, "first", Some(person(1)), "first", false).unwrap();
    archive::finish(&store, &phase).unwrap();
    assert_eq!(
        w.create(&ask("early", "early", "Ann"), person(1), made, made + 120)
            .unwrap_err()
            .name,
        "world-limit-hourly"
    );
    w.create(
        &ask("second", "second", "Ann"),
        person(1),
        made,
        made + 3700,
    )
    .unwrap();
    let phase = archive::begin(&store, "second", Some(person(1)), "second", false).unwrap();
    archive::finish(&store, &phase).unwrap();
    assert_eq!(
        w.create(&ask("third", "third", "Ann"), person(1), made, made + 8000)
            .unwrap_err()
            .name,
        "world-limit-new-account"
    );
}

#[test]
fn a5_a_site_owner_has_no_limits_and_a_newcomer_keeps_them() {
    assert_eq!(
        site_owners(" acct_site, ,acct_other ,"),
        ["acct_other".to_owned(), "acct_site".to_owned()].into()
    );
    assert!(site_owners("").is_empty());
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let made = 1_000_000u64;
    import(&store, person(2), 6, made);
    let mut w = worlds(&store, &gets, forks);
    w.site_owners = site_owners("acct_site");
    // A site owner in their account's first minutes: seven worlds, a minute apart, past all three limits.
    for i in 1..=7u64 {
        w.create_for(
            &ask(&format!("s{i}"), &format!("site-{i}"), "Bo"),
            person(2),
            "acct_site",
            made,
            made + 60 * i,
        )
        .expect("a site owner has no limits");
    }
    // A newcomer, with site owners configured: all three limits, exactly as before.
    let nb = |k: &str, name: &str, at: u64| {
        w.create_for(&ask(k, name, "Cy"), person(3), "acct_new", made, made + at)
    };
    nb("a", "cy-1", 60).expect("first");
    assert_eq!(
        nb("b", "cy-2", 120).expect_err("an hour").name,
        "world-limit-hourly"
    );
    nb("c", "cy-2", 3700).expect("after the hour");
    assert_eq!(
        nb("d", "cy-3", 8000).expect_err("the first day").name,
        "world-limit-new-account"
    );
    for i in 3..=5 {
        nb(&format!("o{i}"), &format!("cy-{i}"), DAY + i).expect("an older account");
    }
    assert_eq!(
        nb("o6", "cy-6", 2 * DAY).expect_err("five").name,
        "world-limit"
    );
}

#[test]
fn a5_a_limit_names_itself_and_when_to_retry() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = worlds(&store, &gets, forks);
    let made = 1_000_000u64;
    // A new account: one an hour, two in its first day.
    w.create(&ask("a", "new-1", "Bo"), person(2), made, made + 60)
        .expect("first");
    let e = w
        .create(&ask("b", "new-2", "Bo"), person(2), made, made + 120)
        .expect_err("an hour");
    assert_eq!(e.name, "world-limit-hourly");
    let d: Json = serde_json::from_str(&e.detail).expect("json");
    assert_eq!(d["limit"], "one world an hour in an account's first day");
    assert_eq!(d["retry_after"], 3600 - 60);
    w.create(&ask("c", "new-2", "Bo"), person(2), made, made + 3700)
        .expect("after the hour");
    let e = w
        .create(&ask("d", "new-3", "Bo"), person(2), made, made + 8000)
        .expect_err("the first day");
    assert_eq!(e.name, "world-limit-new-account");
    let d: Json = serde_json::from_str(&e.detail).expect("json");
    assert_eq!(d["limit"], "2 worlds in an account's first day");
    assert_eq!(d["retry_after"], DAY - 8000);
    // An older account: five, then refused with no time to wait.
    for i in 3..=5 {
        w.create(
            &ask(&format!("o{i}"), &format!("new-{i}"), "Bo"),
            person(2),
            made,
            made + DAY + i,
        )
        .expect("an older account");
    }
    let e = w
        .create(&ask("o6", "new-6", "Bo"), person(2), made, made + 2 * DAY)
        .expect_err("five");
    assert_eq!(e.name, "world-limit");
    let d: Json = serde_json::from_str(&e.detail).expect("json");
    assert_eq!(d["limit"], "5 worlds an account");
    assert_eq!(d["retry_after"], Json::Null);
    // Another person may not take Bo's label.
    let e = w
        .create(&ask("x", "other", "Bo"), person(3), 0, 10 * DAY)
        .expect_err("label");
    assert_eq!(e.name, "label-taken");
}

#[test]
fn w9_settings_by_the_creator_alone_and_off_the_list_wakes_no_world() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = worlds(&store, &gets, forks.clone());
    w.create(&ask("k1", "mine", "Ann"), person(1), 0, 10 * DAY)
        .expect("made");
    let keys = store.keys();
    // Only its creator.
    let e = w
        .settings("mine", person(2), Some(true), None, None)
        .expect_err("not hers");
    assert_eq!(e.name, "not-the-creator");
    assert_eq!(
        w.settings("nowhere", person(1), Some(true), None, None)
            .expect_err("missing")
            .name,
        "world-missing"
    );
    // Closed to visitors: the row says so on the list.
    let row = w
        .settings("mine", person(1), None, Some(true), None)
        .expect("closed");
    assert_eq!(row["closed"], true);
    assert_eq!(w.list().expect("a list")["worlds"][0]["closed"], true);
    // Off the list (A4): gone from it here and on a cold machine; nothing but the list's object is written, and no
    // world is started.
    w.settings("mine", person(1), Some(true), None, None)
        .expect("off the list");
    assert_eq!(w.list().expect("a list")["worlds"], json!([]));
    let (gets2, forks2) = (AtomicUsize::new(0), Arc::new(AtomicUsize::new(0)));
    assert_eq!(
        worlds(&store, &gets2, forks2).list().expect("a list")["worlds"],
        json!([])
    );
    assert_eq!(store.keys(), keys, "only the list's object changed");
    assert_eq!(forks.load(Ordering::SeqCst), 1, "the create's fork alone");
    // Still on its creator's own list, marked unlisted, and on nobody else's (#3698).
    let own = w.list_for(Some(person(1))).expect("her list");
    assert_eq!(own["worlds"][0]["name"], "mine");
    assert_eq!(own["worlds"][0]["unlisted"], true);
    assert_eq!(
        w.list_for(Some(person(2))).expect("his list")["worlds"],
        json!([])
    );
    // Read back by its creator, and back on the list.
    assert_eq!(
        w.settings("mine", person(1), None, None, None)
            .expect("read")["unlisted"],
        true
    );
    w.settings("mine", person(1), Some(false), None, None)
        .expect("listed");
    assert_eq!(w.list().expect("a list")["worlds"][0]["name"], "mine");
}

#[test]
fn g10_a4_the_creators_list_picture_passes_g6_and_shows_on_a_cold_machine() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = worlds(&store, &gets, forks);
    w.create(&ask("k1", "mine", "Ann"), person(1), 0, 10 * DAY)
        .expect("made");
    assert_eq!(
        w.list().expect("a list")["worlds"][0]["picture"],
        Json::Null
    );
    // G6's check: over the side is refused by its code, and a glTF is not a picture.
    let wide = crate::pairing::tests::png(PICTURE_SIDE as u32 + 1, None);
    assert!(list_picture(&wide).is_err());
    assert!(list_picture(b"glTF").is_err());
    let url = list_picture(&crate::pairing::tests::png(
        16,
        Some("Comment\0secret place"),
    ))
    .expect("a picture");
    assert!(url.starts_with("data:image/png;base64,"));
    // Only the creator sets it; then a cold machine's list shows it, from the list's one object.
    let e = w
        .settings("mine", person(2), None, None, Some(&url))
        .expect_err("not hers");
    assert_eq!(e.name, "not-the-creator");
    w.settings("mine", person(1), None, None, Some(&url))
        .expect("set");
    let (gets2, forks2) = (AtomicUsize::new(0), Arc::new(AtomicUsize::new(0)));
    let cold = worlds(&store, &gets2, forks2).list().expect("a list");
    assert_eq!(cold["worlds"][0]["picture"], json!(url));
    // A switch set later keeps it.
    w.settings("mine", person(1), None, Some(true), None)
        .expect("closed");
    assert_eq!(
        w.list().expect("a list")["worlds"][0]["picture"],
        json!(url)
    );
}

#[test]
fn w3b_pending_retry_survives_directory_restart_and_keeps_owned_identity() {
    let (store, gets, calls) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let mut first = worlds(&store, &gets, calls.clone());
    let started = calls.clone();
    first.starter = Box::new(move |_| {
        started.fetch_add(1, Ordering::SeqCst);
        refuse("world-starting", "pending")
    });
    let click = ask("durable-click", "durable", "Owner");
    assert_eq!(
        first
            .create(&click, person(1), 0, 10 * DAY)
            .unwrap_err()
            .name,
        "world-starting"
    );
    let pending = first.list().unwrap()["worlds"][0].clone();
    assert_eq!(pending["ready"], false);
    drop(first);
    let resumed = worlds(&store, &gets, calls.clone());
    let answer = resumed.create(&click, person(1), 0, 10 * DAY + 1).unwrap();
    assert_eq!(answer["world"]["lineage"], pending["lineage"]);
    assert_eq!(answer["world"]["creator"], pending["creator"]);
    assert_eq!(answer["world"]["ready"], true);
    assert_eq!(
        resumed.create(&click, person(1), 0, 10 * DAY + 2).unwrap(),
        answer
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "one pending handoff and one recovery, no repeated ready fork"
    );
    let mut changed = click.clone();
    changed.name = "other".into();
    assert_eq!(
        resumed
            .create(&changed, person(1), 0, 10 * DAY + 3)
            .unwrap_err()
            .name,
        "create-key-reused"
    );
    assert_eq!(
        resumed
            .create(&click, person(2), 0, 10 * DAY + 3)
            .unwrap_err()
            .name,
        "label-taken"
    );
    let expected: [u8; 16] = from_hex(pending["lineage"].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(
        store
            .get(&NameRecord::key("durable"))
            .unwrap()
            .map(|o| NameRecord::read(&o.bytes).unwrap().lineage),
        Some(expected)
    );
}

/// A placement that places only while `place` is set, counting the starts it is asked for (probes apart); a probe
/// answers `probe` (`None`: placed).
fn placing<'a>(
    store: &'a Memory,
    gets: &'a AtomicUsize,
    starts: Arc<AtomicUsize>,
    place: Arc<std::sync::atomic::AtomicBool>,
    probe: Option<&'static str>,
) -> Worlds<Counted<'a>> {
    let mut w = worlds(store, gets, Arc::new(AtomicUsize::new(0)));
    w.starter = Box::new(move |s: &Start| {
        if s.probe {
            return match probe {
                None => Ok(()),
                Some(name) => refuse(name, "probe"),
            };
        }
        starts.fetch_add(1, Ordering::SeqCst);
        if place.load(Ordering::SeqCst) {
            Ok(())
        } else {
            refuse("world-starting", "pending")
        }
    });
    w
}

#[test]
fn rule10_an_unplaced_create_ends_named_and_frees_its_name() {
    let (store, gets, starts) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let place = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let w = placing(
        &store,
        &gets,
        starts.clone(),
        place.clone(),
        Some("world-starting"),
    );
    let t = 10 * DAY;
    let click = ask("lab-click", "my-mars-lab", "Mars Lab");
    assert_eq!(
        w.create(&click, person(1), 0, t).unwrap_err().name,
        "world-starting"
    );
    // Within the limit, the same click asks the placement again (reprocessed), and keeps the name.
    assert_eq!(
        w.create(&click, person(1), 0, t + PLACE_WITHIN - 1)
            .unwrap_err()
            .name,
        "world-starting"
    );
    assert_eq!(starts.load(Ordering::SeqCst), 2);
    assert!(
        store
            .get(&NameRecord::key("my-mars-lab"))
            .unwrap()
            .is_some()
    );
    // Past it: a named refusal, the row off the list, the name record gone, and no placement asked for.
    let ended = w
        .create(&click, person(1), 0, t + PLACE_WITHIN)
        .unwrap_err();
    assert_eq!(ended.name, "create-failed");
    assert!(ended.detail.contains("my-mars-lab"), "{}", ended.detail);
    assert_eq!(w.list().unwrap()["worlds"], json!([]));
    assert!(
        store
            .get(&NameRecord::key("my-mars-lab"))
            .unwrap()
            .is_none()
    );
    assert_eq!(starts.load(Ordering::SeqCst), 2);
    // The same click stays ended; the owner's new click takes the name and is placed.
    assert_eq!(
        w.create(&click, person(1), 0, t + PLACE_WITHIN + 1)
            .unwrap_err()
            .name,
        "create-failed"
    );
    place.store(true, Ordering::SeqCst);
    let again = w
        .create(
            &ask("lab-click-2", "my-mars-lab", "Mars Lab"),
            person(1),
            0,
            t + PLACE_WITHIN + 2,
        )
        .expect("the name is free");
    assert_eq!(again["world"]["ready"], true);
    // The first click, retried later, still cannot touch the new world.
    assert_eq!(
        w.create(&click, person(1), 0, t + PLACE_WITHIN + 3)
            .unwrap_err()
            .name,
        "create-failed"
    );
    assert_eq!(
        w.list().unwrap()["worlds"][0]["lineage"],
        again["world"]["lineage"]
    );
    assert!(
        store
            .get(&NameRecord::key("my-mars-lab"))
            .unwrap()
            .is_some()
    );
}

#[test]
fn rule10_a_stale_create_with_no_click_left_ends_at_the_start_or_at_anyones_create() {
    let (store, gets, starts) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let place = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let t = 10 * DAY;
    {
        let w = placing(
            &store,
            &gets,
            starts.clone(),
            place.clone(),
            Some("world-starting"),
        );
        w.create(
            &ask("lost-click", "my-mars-lab", "Mars Lab"),
            person(1),
            0,
            t,
        )
        .unwrap_err();
        w.create(
            &ask("lost-click-2", "other-lab", "Other"),
            person(1),
            0,
            t + 1,
        )
        .unwrap_err();
    }
    // A directory started within the limit keeps them; one started past it ends both.
    let w = placing(
        &store,
        &gets,
        starts.clone(),
        place.clone(),
        Some("world-starting"),
    );
    assert_eq!(w.end_stale_creates(t + PLACE_WITHIN - 1).unwrap(), 0);
    assert_eq!(w.end_stale_creates(t + PLACE_WITHIN + 1).unwrap(), 2);
    assert_eq!(w.list().unwrap()["worlds"], json!([]));
    assert!(
        store
            .get(&NameRecord::key("my-mars-lab"))
            .unwrap()
            .is_none()
    );
    assert!(store.get(&NameRecord::key("other-lab")).unwrap().is_none());
    // Someone else's create also ends a stale one, here before its own name check.
    place.store(false, Ordering::SeqCst);
    w.create(
        &ask("c3", "third", "Third"),
        person(1),
        0,
        t + 2 * PLACE_WITHIN,
    )
    .unwrap_err();
    place.store(true, Ordering::SeqCst);
    let taken = w
        .create(
            &ask("c4", "third", "Taken"),
            person(2),
            0,
            t + 3 * PLACE_WITHIN,
        )
        .expect("the stale reservation of another account ended first");
    assert_eq!(taken["world"]["creator"], principal_text(person(2)));
}

#[test]
fn rule10_a_placed_or_unknown_placement_keeps_the_create() {
    let (store, gets, starts) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let place = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let t = 10 * DAY;
    placing(&store, &gets, starts.clone(), place.clone(), None)
        .create(&ask("k", "placed", "Placed"), person(1), 0, t)
        .unwrap_err();
    // Not known (status unreadable, or a placement still running): kept as it is.
    let unknown = placing(
        &store,
        &gets,
        starts.clone(),
        place.clone(),
        Some("start-failed"),
    );
    assert_eq!(unknown.end_stale_creates(t + PLACE_WITHIN).unwrap(), 0);
    assert_eq!(unknown.list().unwrap()["worlds"][0]["ready"], false);
    // Placed after all (the page never asked again): its row is ready and its name stays.
    let placed = placing(&store, &gets, starts.clone(), place.clone(), None);
    assert_eq!(placed.end_stale_creates(t + PLACE_WITHIN).unwrap(), 0);
    assert_eq!(placed.list().unwrap()["worlds"][0]["ready"], true);
    assert!(store.get(&NameRecord::key("placed")).unwrap().is_some());
}

#[test]
fn rule10_a_ready_list_row_keeps_its_name_whatever_its_intent_says() {
    // The list row was marked ready, but the intent's last write was lost: the intent still says unready.
    let (store, gets, starts) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let place = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let t = 10 * DAY;
    let click = ask("k", "live", "Live");
    placing(&store, &gets, starts.clone(), place.clone(), None)
        .create(&click, person(1), 0, t)
        .expect("placed");
    let key = store
        .keys()
        .into_iter()
        .find(|k| k.starts_with("world-create/"))
        .unwrap();
    let prior = store.get(&key).unwrap().unwrap();
    let mut intent: Json = serde_json::from_slice(&prior.bytes).unwrap();
    intent["row"]["ready"] = json!(false);
    store
        .put(
            &key,
            &serde_json::to_vec(&intent).unwrap(),
            When::Is(&prior.etag),
        )
        .unwrap();
    // The probe says not placed (its status lost or unreadable as `world-starting`): the name of the ready world stays.
    let w = placing(
        &store,
        &gets,
        starts.clone(),
        place.clone(),
        Some("world-starting"),
    );
    assert_eq!(w.end_stale_creates(t + 2 * PLACE_WITHIN).unwrap(), 0);
    let again = w
        .create(&click, person(1), 0, t + 2 * PLACE_WITHIN)
        .expect("the same world");
    assert_eq!(again["world"]["ready"], true);
    assert!(store.get(&NameRecord::key("live")).unwrap().is_some());
    assert_eq!(w.list().unwrap()["worlds"][0]["ready"], true);
}

#[test]
fn rule10_a_placement_that_starts_while_a_create_ends_keeps_it() {
    // The first probe finds no status; by the second (after the row went) the placement has written one.
    let (store, gets) = (Memory::default(), AtomicUsize::new(0));
    let t = 10 * DAY;
    let mut w = worlds(&store, &gets, Arc::new(AtomicUsize::new(0)));
    let probes = Arc::new(AtomicUsize::new(0));
    let seen = probes.clone();
    w.starter = Box::new(move |s: &Start| {
        if !s.probe {
            return refuse("world-starting", "pending");
        }
        match seen.fetch_add(1, Ordering::SeqCst) {
            0 => refuse("world-starting", "no status yet"),
            _ => refuse("start-failed", "a placement may be running"),
        }
    });
    w.create(&ask("k", "racing", "Racing"), person(1), 0, t)
        .unwrap_err();
    assert_eq!(w.end_stale_creates(t + PLACE_WITHIN).unwrap(), 0);
    assert_eq!(probes.load(Ordering::SeqCst), 2);
    let rows = w.list().unwrap()["worlds"].clone();
    assert_eq!(rows.as_array().unwrap().len(), 1, "the row is back");
    assert_eq!(rows[0]["name"], "racing");
    assert!(store.get(&NameRecord::key("racing")).unwrap().is_some());
}

#[test]
fn rule10_a_name_record_left_without_its_row_is_ended_whole_by_its_click() {
    // A stop between the row's removal and the name record's: the click lists the row again, then it ends whole.
    let (store, gets, starts) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let place = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let t = 10 * DAY;
    let click = ask("k", "half", "Half");
    let w = placing(
        &store,
        &gets,
        starts.clone(),
        place.clone(),
        Some("world-starting"),
    );
    w.create(&click, person(1), 0, t).unwrap_err();
    let list = store.get(KEY).unwrap().unwrap();
    store
        .put(KEY, br#"{"worlds":[]}"#, When::Is(&list.etag))
        .unwrap();
    assert_eq!(
        w.create(&click, person(1), 0, t + PLACE_WITHIN)
            .unwrap_err()
            .name,
        "world-starting",
        "the name record is still there: the row is listed again"
    );
    assert_eq!(w.list().unwrap()["worlds"][0]["name"], "half");
    assert_eq!(w.end_stale_creates(t + PLACE_WITHIN).unwrap(), 1);
    assert!(store.get(&NameRecord::key("half")).unwrap().is_none());
    assert_eq!(
        w.create(&click, person(1), 0, t + PLACE_WITHIN + 1)
            .unwrap_err()
            .name,
        "create-failed"
    );
}

#[test]
fn w16_handoff_hash_only_named_expiry_pending_restart_and_round_trip() {
    let store = Memory::default();
    let gets = AtomicUsize::new(0);
    let w = worlds(&store, &gets, Arc::new(AtomicUsize::new(0)));
    w.create(&ask("w16", "garden", "First"), person(1), 0, 10 * DAY)
        .unwrap();
    let original = store
        .get(&NameRecord::key("garden"))
        .unwrap()
        .unwrap()
        .bytes;
    let id = w.ownership("garden").unwrap();
    assert_eq!(
        w.offer_handoff("garden", person(3), None, 10 * DAY)
            .unwrap_err()
            .name,
        "not-the-creator"
    );
    let expired = w
        .offer_handoff("garden", person(1), None, 10 * DAY)
        .unwrap();
    assert_eq!(
        w.begin_handoff(
            "garden",
            expired["code"].as_str().unwrap(),
            "acct_next",
            person(2),
            17 * DAY
        )
        .unwrap_err()
        .name,
        "handoff-expired"
    );
    w.cancel_handoff("garden", person(1)).unwrap();
    assert_eq!(
        w.begin_handoff(
            "garden",
            expired["code"].as_str().unwrap(),
            "acct_next",
            person(2),
            10 * DAY
        )
        .unwrap_err()
        .name,
        "handoff-unknown"
    );
    let offer = w
        .offer_handoff("garden", person(1), Some("acct_next"), 10 * DAY)
        .unwrap();
    let code = offer["code"].as_str().unwrap();
    let stored = store.get(KEY).unwrap().unwrap().bytes;
    assert!(!String::from_utf8(stored).unwrap().contains(code));
    let public = w.list().unwrap().to_string();
    for secret in [code, "acct_next", "_handoff", "_creator_generation"] {
        assert!(!public.contains(secret));
    }
    assert_eq!(
        w.begin_handoff("garden", code, "acct_other", person(3), 10 * DAY)
            .unwrap_err()
            .name,
        "handoff-not-for-you"
    );
    let pending = w
        .begin_handoff("garden", code, "acct_next", person(2), 10 * DAY)
        .unwrap();
    assert_eq!(creator_of(&store, &id.lineage, id.zone).unwrap(), None);
    assert!(w.created_by(person(1)).unwrap().is_empty());
    assert!(w.created_by(person(2)).unwrap().is_empty());
    assert_eq!(
        w.settings("garden", person(1), None, None, None)
            .unwrap_err()
            .name,
        "not-the-creator"
    );
    let cold_gets = AtomicUsize::new(0);
    let cold = worlds(&store, &cold_gets, Arc::new(AtomicUsize::new(0)));
    assert_eq!(
        cold.begin_handoff("garden", code, "acct_next", person(2), 30 * DAY)
            .unwrap(),
        pending
    );
    assert_eq!(
        cold.begin_handoff("garden", code, "acct_other", person(3), 30 * DAY)
            .unwrap_err()
            .name,
        "handoff-pending"
    );
    cold.finish_handoff(&pending).unwrap();
    assert_eq!(
        creator_of(&store, &id.lineage, id.zone).unwrap(),
        Some(person(2))
    );
    assert_eq!(cold.ownership("garden").unwrap().generation, 1);
    assert!(
        cold.settings("garden", person(2), Some(true), None, None)
            .is_ok()
    );
    assert_eq!(
        cold.begin_handoff("garden", code, "acct_next", person(2), 30 * DAY)
            .unwrap_err()
            .name,
        "handoff-used"
    );
    let back = cold
        .offer_handoff("garden", person(2), None, 30 * DAY)
        .unwrap();
    assert_eq!(
        cold.begin_handoff(
            "garden",
            back["code"].as_str().unwrap(),
            "acct_next",
            person(2),
            30 * DAY
        )
        .unwrap_err()
        .name,
        "handoff-already-owner"
    );
    let back = cold
        .begin_handoff(
            "garden",
            back["code"].as_str().unwrap(),
            "acct_first",
            person(1),
            30 * DAY,
        )
        .unwrap();
    cold.finish_handoff(&back).unwrap();
    assert_eq!(cold.ownership("garden").unwrap().generation, 2);
    assert_eq!(
        store
            .get(&NameRecord::key("garden"))
            .unwrap()
            .unwrap()
            .bytes,
        original
    );
    let mut rows: Json = serde_json::from_slice(&store.get(KEY).unwrap().unwrap().bytes).unwrap();
    rows["worlds"][0]["lineage"] = json!("ff".repeat(16));
    let etag = store.get(KEY).unwrap().unwrap().etag;
    store
        .put(KEY, &serde_json::to_vec(&rows).unwrap(), When::Is(&etag))
        .unwrap();
    assert_eq!(
        cold.ownership("garden").unwrap_err().name,
        "handoff-authority-mismatch"
    );
}

#[test]
fn w17_current_creator_confirmation_archive_restore_and_reservations_survive_reload() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = worlds(&store, &gets, forks.clone());
    let request = ask("archive", "garden", "Garden");
    let row = w.create(&request, person(1), 0, 10 * DAY).unwrap()["world"].clone();
    let immutable = store
        .get(&NameRecord::key("garden"))
        .unwrap()
        .unwrap()
        .bytes;
    let offer = w.offer_handoff("garden", person(1), None, 10).unwrap();
    assert_eq!(
        archive::begin(&store, "garden", Some(person(1)), "garden", false)
            .unwrap_err()
            .name,
        "archive-handoff-pending"
    );
    let pending = w
        .begin_handoff(
            "garden",
            offer["code"].as_str().unwrap(),
            "recipient",
            person(2),
            11,
        )
        .unwrap();
    w.finish_handoff(&pending).unwrap();
    assert_eq!(
        archive::begin(&store, "garden", Some(person(1)), "garden", false)
            .unwrap_err()
            .name,
        "not-the-creator"
    );
    assert_eq!(
        archive::begin(&store, "garden", Some(person(2)), "Garden", false)
            .unwrap_err()
            .name,
        "archive-confirmation"
    );
    let phase = archive::begin(&store, "garden", Some(person(2)), "garden", false).unwrap();
    // #7677: the row alone, before any host's archive sets a fence, already blocks the world's start (the launch
    // guard, and so a release's move, read it)
    assert!(matches!(
        archive::instance_blocked(&store, &phase.lineage, phase.zone),
        Ok(true)
    ));
    assert_eq!(phase.creator, person(2));
    assert_eq!(phase.creator_generation, 1);
    assert_eq!(
        archive::begin(&store, "garden", Some(person(2)), "garden", false).unwrap(),
        phase
    );
    assert!(w.list().unwrap()["worlds"].as_array().unwrap().is_empty());
    assert_eq!(
        w.offer_handoff("garden", person(2), None, 12)
            .unwrap_err()
            .name,
        "world-archived"
    );
    assert_eq!(
        w.create(&request, person(1), 0, 11 * DAY).unwrap_err().name,
        "world-archived"
    );
    assert_eq!(forks.load(Ordering::SeqCst), 1);
    let cold = worlds(&store, &gets, forks);
    let archived = archive::finish(&store, &phase).unwrap();
    assert_eq!(archived.state, "archived");
    assert!(
        cold.list().unwrap()["worlds"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let restore = archive::begin(&store, "garden", None, "", true).unwrap();
    assert_eq!(
        archive::begin(&store, "garden", None, "", true).unwrap(),
        restore
    );
    assert_eq!(
        archive::finish(&store, &phase).unwrap_err().name,
        "archive-stale"
    );
    assert_eq!(archive::finish(&store, &restore).unwrap().state, "active");
    assert_eq!(
        archive::retry_restore(&store, "garden", &phase.request)
            .unwrap_err()
            .name,
        "archive-stale"
    );
    let contained = archive::retry_restore(&store, "garden", &restore.request).unwrap();
    assert_eq!(contained.request, restore.request);
    assert_eq!(contained.generation, restore.generation);
    assert!(
        cold.list().unwrap()["worlds"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(archive::finish(&store, &contained).unwrap().state, "active");
    let returned = cold.list().unwrap()["worlds"][0].clone();
    assert_eq!(returned["lineage"], row["lineage"]);
    assert_eq!(returned["zone"], row["zone"]);
    assert_eq!(returned["creator"], principal_text(person(2)));
    assert!(returned.get(archive::FIELD).is_none());
    assert_eq!(
        store
            .get(&NameRecord::key("garden"))
            .unwrap()
            .unwrap()
            .bytes,
        immutable
    );
    assert_eq!(cold.ownership("garden").unwrap().creator, Some(person(2)));
    let back = cold.offer_handoff("garden", person(2), None, 20).unwrap();
    let pending = cold
        .begin_handoff(
            "garden",
            back["code"].as_str().unwrap(),
            "return-owner",
            person(1),
            21,
        )
        .unwrap();
    cold.finish_handoff(&pending).unwrap();
    let next = archive::begin(&store, "garden", Some(person(1)), "garden", false).unwrap();
    assert_eq!(next.generation, phase.generation);
    assert_eq!(next.creator_generation, 2);
    assert_eq!(next.creator, person(1));
    assert_ne!(next.request, phase.request);
}

#[test]
fn archive_enqueue_names_the_host_agents_last_refusal() {
    // #7507: the host agent answers a request whose last run was refused with that step's name; the directory gives
    // it to the asker, and a bare acceptance is still pending.
    let host = |answer: Json| {
        let call: crate::host::Call = Arc::new(move |_, _, _, _| Ok(answer.clone()));
        crate::host::Hosts::new("here", vec![("here".into(), true)], call)
    };
    let request = "a".repeat(64);
    let accepted = host(json!({"request": request, "accepted": true}));
    assert_eq!(
        archive::enqueue(Some(&accepted), None, &request).unwrap(),
        None
    );
    let stopped =
        host(json!({"request": request, "accepted": true, "last_refused": "archive-stop-pending"}));
    assert_eq!(
        archive::enqueue(Some(&stopped), None, &request)
            .unwrap()
            .as_deref(),
        Some("archive-stop-pending")
    );
    let odd =
        host(json!({"request": request, "accepted": true, "last_refused": "/a path: and words"}));
    assert_eq!(
        archive::enqueue(Some(&odd), None, &request)
            .unwrap()
            .as_deref(),
        Some("archive-refused")
    );
    assert_eq!(
        archive::enqueue(None, None, &request).unwrap_err().name,
        "archive-unavailable"
    );
}

#[test]
fn w17_archive_revalidates_creator_inside_the_conditional_write() {
    use std::sync::atomic::AtomicBool;
    struct Raced<'a> {
        memory: &'a Memory,
        armed: AtomicBool,
    }
    impl Store for Raced<'_> {
        fn get(&self, key: &str) -> R<Option<Object>> {
            self.memory.get(key)
        }
        fn put(&self, key: &str, bytes: &[u8], when: When) -> R<String> {
            if key == KEY && self.armed.swap(false, Ordering::SeqCst) {
                let current = self.memory.get(KEY)?.unwrap();
                let mut value: Json = serde_json::from_slice(&current.bytes).unwrap();
                value["worlds"][0]["creator"] = json!(principal_text(person(2)));
                value["worlds"][0]["_creator_generation"] = json!(1);
                self.memory.put(
                    KEY,
                    &serde_json::to_vec(&value).unwrap(),
                    When::Is(&current.etag),
                )?;
            }
            self.memory.put(key, bytes, when)
        }
    }
    let (memory, gets) = (Memory::default(), AtomicUsize::new(0));
    let w = worlds(&memory, &gets, Arc::new(AtomicUsize::new(0)));
    w.create(&ask("race", "garden", "Garden"), person(1), 0, 10 * DAY)
        .unwrap();
    let raced = Raced {
        memory: &memory,
        armed: AtomicBool::new(true),
    };
    assert_eq!(
        archive::begin(&raced, "garden", Some(person(1)), "garden", false)
            .unwrap_err()
            .name,
        "not-the-creator"
    );
    let row = read_rows(&memory).unwrap().1.remove(0);
    assert!(row.get(archive::FIELD).is_none());
    assert_eq!(row["creator"], principal_text(person(2)));
}

/// #3702: the creator alone sets the welcome; it is on the row (and so the list), checked, and cleared by empty words.
#[test]
fn n_g8_the_creator_sets_the_welcome_visitors_are_shown() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = worlds(&store, &gets, forks);
    w.create(&ask("k1", "mine", "Ann"), person(1), 0, 10 * DAY)
        .expect("made");
    assert_eq!(
        w.set_welcome("mine", person(2), "hi")
            .expect_err("not hers")
            .name,
        "not-the-creator"
    );
    assert_eq!(w.welcome_of("mine").expect("read"), None);
    let row = w
        .set_welcome(
            "mine",
            person(1),
            "  Welcome to the garden.\nTea at four.  ",
        )
        .expect("set");
    assert_eq!(row["welcome"], "Welcome to the garden.\nTea at four.");
    assert_eq!(
        w.list().expect("a list")["worlds"][0]["welcome"],
        "Welcome to the garden.\nTea at four."
    );
    assert_eq!(
        w.welcome_of("mine").expect("read").as_deref(),
        Some("Welcome to the garden.\nTea at four.")
    );
    let long = "a".repeat(WELCOME_MOST + 1);
    assert_eq!(
        w.set_welcome("mine", person(1), &long)
            .expect_err("long")
            .name,
        "welcome-too-long"
    );
    assert_eq!(
        w.set_welcome("mine", person(1), "bell\u{7}")
            .expect_err("control")
            .name,
        "welcome-not-text"
    );
    assert!(w.is_creator("mine", person(1)).expect("read"));
    assert!(!w.is_creator("mine", person(2)).expect("read"));
    w.set_welcome("mine", person(1), "").expect("cleared");
    assert_eq!(w.welcome_of("mine").expect("read"), None);
}

/// Rule 9 (26 Nov): each row's `souls` is what its world's `health.json` on this machine says, read again once
/// [`SOULS_EVERY`] seconds have passed; a world with no file here, or no folder set, lists `souls: null`. #6808 A2:
/// `activities` comes from the same file under the same rule: a fresh file's count on the row; a stale file, a missing
/// one or one that does not say, `activities: null`.
#[test]
fn the_souls_in_each_world_come_from_its_health_file() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let mut w = worlds(&store, &gets, forks);
    w.create(&ask("k1", "busy", "Ann"), person(1), 0, 10 * DAY)
        .expect("made");
    w.create(&ask("k2", "never-started", "Bo"), person(2), 0, 10 * DAY)
        .expect("made");
    let row = |w: &Worlds<Counted<'_>>, name: &str| {
        w.list().expect("a list")["worlds"]
            .as_array()
            .expect("rows")
            .iter()
            .find(|r| r["name"] == name)
            .cloned()
            .expect("listed")
    };
    assert_eq!(row(&w, "busy")["souls"], Json::Null, "no folder set: none");
    assert_eq!(row(&w, "busy")["activities"], Json::Null);
    let root = std::env::temp_dir().join(format!("directoryd-souls-{}", std::process::id()));
    let busy = row(&w, "busy");
    let folder = folder_of(&busy).expect("a folder name");
    // worldd's instance name, as the folder is named: `<32 hex>-<32 hex>-<counter>`, the row's lineage and zone
    let parts: Vec<&str> = folder.split('-').collect();
    let hex = |p: &str| p.len() == 32 && p.bytes().all(|b| b.is_ascii_hexdigit());
    assert!(
        parts.len() == 3
            && hex(parts[0])
            && hex(parts[1])
            && !parts[2].is_empty()
            && parts[2].bytes().all(|b| b.is_ascii_digit()),
        "{folder}"
    );
    assert_eq!(parts[0], busy["lineage"].as_str().expect("a lineage"));
    assert_eq!(
        format!("{}:{}", parts[1], parts[2]),
        busy["zone"].as_str().expect("a zone")
    );
    std::fs::create_dir_all(root.join("worlds").join(&folder)).expect("a world folder");
    let health_at = |n: u64, at_s: u64| {
        std::fs::write(
            root.join("worlds").join(&folder).join("health.json"),
            format!(
                "{{\"at_unix_ms\":{},\"written\":3,\"activities\":{},\"souls\":{n}}}\n",
                at_s * 1000,
                n / 2
            ),
        )
        .expect("written")
    };
    let health = |n: u64| health_at(n, crate::accounts::serve::now());
    health(4);
    w.hosts = Some(crate::host::stand_in::here(&root));
    assert_eq!(row(&w, "busy")["souls"], 4);
    assert_eq!(row(&w, "busy")["activities"], 2, "a fresh file's count");
    assert_eq!(
        row(&w, "never-started")["souls"],
        Json::Null,
        "no file: none"
    );
    assert_eq!(row(&w, "never-started")["activities"], Json::Null);
    // Read again only once SOULS_EVERY has passed.
    health(5);
    let t = crate::accounts::serve::now() + 1;
    let counts = |now| w.counts_of(&[(folder.clone(), None)], now)[&folder];
    let at = |now| counts(now).souls;
    assert_eq!(
        at(t),
        Some(4),
        "within {SOULS_EVERY} s: the count read before"
    );
    assert_eq!(at(t + SOULS_EVERY), Some(5));
    // A clock gone back reads again rather than hold the old count.
    health(6);
    assert_eq!(at(t - 2), Some(6));
    // A file not written for more than SOULS_FRESH seconds is a world not running here: none.
    health_at(7, t - SOULS_FRESH - 5);
    assert_eq!(at(t + 2 * SOULS_EVERY), None, "a stale file gives no count");
    assert_eq!(
        counts(t + 3 * SOULS_EVERY).activities,
        None,
        "nor activities"
    );
    // A fresh file that does not say (a worldd whose stream has not counted yet): no activities, its Souls still.
    std::fs::write(
        root.join("worlds").join(&folder).join("health.json"),
        format!(
            "{{\"at_unix_ms\":{},\"souls\":1}}\n",
            (t + 4 * SOULS_EVERY) * 1000
        ),
    )
    .expect("written");
    let c = counts(t + 4 * SOULS_EVERY);
    assert_eq!((c.souls, c.activities), (Some(1), None));
    let _ = std::fs::remove_dir_all(root);
}

/// One HTTP request to a served directory: its status and JSON answer.
fn call(addr: &str, method: &str, path: &str, bearer: Option<&str>, body: &Json) -> (u16, Json) {
    use std::io::{Read, Write};
    let body = if method == "GET" {
        String::new()
    } else {
        body.to_string()
    };
    let auth = bearer.map_or(String::new(), |b| format!("authorization: Bearer {b}\r\n"));
    let mut s = std::net::TcpStream::connect(addr).expect("connects");
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nhost: {addr}\r\n{auth}content-length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    (
        out[9..12].parse().unwrap(),
        serde_json::from_str(out.split("\r\n\r\n").nth(1).unwrap()).unwrap_or_default(),
    )
}

/// 26 Nov (my-mars-lab-2): a world made by New world (the directory's create, as the launcher asks it) is unlisted
/// and listed again by its creator over HTTP (`POST /v1/worlds/settings`, the request the launcher's owner route
/// passes on), and by nobody else. Unlisted, the list asked with no sign-in leaves it out (what the launcher's list
/// follows), and its creator's own list keeps it, marked.
#[test]
fn a_created_world_is_unlisted_and_listed_by_its_creator_over_http() {
    use crate::accounts::serve::{App, run};
    let store: &'static (dyn Store + Send + Sync) = Box::leak(Box::new(Memory::default()));
    let mut templates = BTreeMap::new();
    templates.insert(
        "mars-camp".to_owned(),
        Template {
            dir: "mars-camp".into(),
            lineage: [0xe0; 16],
            zone: Id::new(Scope([0xe0; 16]), 1).expect("an id"),
        },
    );
    let app = Arc::new(App {
        store: crate::accounts::store::Store::open(std::path::Path::new(":memory:")).unwrap(),
        verifier: None,
        test_sign_in: true,
        view_key: None,
        origin: None,
        mailbox_key: None,
        pairing: None,
        log: Mutex::new(Box::new(std::io::sink())),
        worlds: Some(Worlds::new(
            Directory::new(store, Name::new("m1").expect("a name")),
            templates,
            Box::new(|_| Ok(())),
        )),
    });
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || run(listener, app));

    let ask = json!({"key": "click-1", "name": "my-mars-lab-2", "template": "mars-camp", "label": "My Mars Lab"});
    let (status, made) = call(&addr, "POST", "/v1/worlds", Some("test:Ada"), &ask);
    assert_eq!(status, 200, "{made}");
    let public = || {
        let (status, list) = call(&addr, "GET", "/v1/worlds", None, &Json::Null);
        assert_eq!(status, 200, "{list}");
        list["worlds"]
            .as_array()
            .expect("rows")
            .iter()
            .filter_map(|r| r["name"].as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let set = |who: Option<&str>, world: &str, unlisted: bool| {
        call(
            &addr,
            "POST",
            "/v1/worlds/settings",
            who,
            &json!({"world": world, "unlisted": unlisted}),
        )
    };
    assert_eq!(public(), ["my-mars-lab-2"]);
    // Nobody signed in, someone else, or a world that is not there: refused, and it stays listed.
    assert_eq!(
        set(None, "my-mars-lab-2", true),
        (401, json!({"refused": "token-missing"}))
    );
    assert_eq!(
        set(Some("test:Bea"), "my-mars-lab-2", true),
        (403, json!({"refused": "not-the-creator"}))
    );
    assert_eq!(
        set(Some("test:Ada"), "nowhere", true),
        (404, json!({"refused": "world-missing"}))
    );
    assert_eq!(public(), ["my-mars-lab-2"]);
    // Its creator: off the public list, still on her own, marked.
    let (status, row) = set(Some("test:Ada"), "my-mars-lab-2", true);
    assert_eq!(status, 200, "{row}");
    assert_eq!(row["world"]["name"], "my-mars-lab-2");
    assert_eq!(row["world"]["unlisted"], true);
    assert!(public().is_empty(), "off the public list");
    let (_, own) = call(&addr, "GET", "/v1/worlds", Some("test:Ada"), &Json::Null);
    assert_eq!(own["worlds"][0]["name"], "my-mars-lab-2");
    assert_eq!(own["worlds"][0]["unlisted"], true);
    // And back on it.
    assert_eq!(set(Some("test:Ada"), "my-mars-lab-2", false).0, 200);
    assert_eq!(public(), ["my-mars-lab-2"]);
}

/// #8240 (release-look): the operator unlists and lists a created world by its directory row, with nobody's sign-in
/// (`POST /v1/worlds/operator/settings`, what the launcher's `set-unlisted` asks), only on the directory's own machine:
/// through a proxy it is refused and the row is as it was. Unlisted, the public list leaves it out and its creator's
/// own list keeps it, marked, as when its creator unlists it.
#[test]
fn i8240_the_operator_unlists_a_created_world_on_the_directorys_machine_alone() {
    use crate::accounts::serve::{App, run};
    use std::io::{Read, Write};
    let store: &'static (dyn Store + Send + Sync) = Box::leak(Box::new(Memory::default()));
    let mut templates = BTreeMap::new();
    templates.insert(
        "mars-camp".to_owned(),
        Template {
            dir: "mars-camp".into(),
            lineage: [0xe0; 16],
            zone: Id::new(Scope([0xe0; 16]), 1).expect("an id"),
        },
    );
    let app = Arc::new(App {
        store: crate::accounts::store::Store::open(std::path::Path::new(":memory:")).unwrap(),
        verifier: None,
        test_sign_in: true,
        view_key: None,
        origin: None,
        mailbox_key: None,
        pairing: None,
        log: Mutex::new(Box::new(std::io::sink())),
        worlds: Some(Worlds::new(
            Directory::new(store, Name::new("m1").expect("a name")),
            templates,
            Box::new(|_| Ok(())),
        )),
    });
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || run(listener, app));

    let ask = json!({"key": "click-1", "name": "release-look", "template": "mars-camp", "label": "Release look"});
    assert_eq!(
        call(&addr, "POST", "/v1/worlds", Some("test:Ada"), &ask).0,
        200
    );
    let public = || {
        let (_, list) = call(&addr, "GET", "/v1/worlds", None, &Json::Null);
        list["worlds"]
            .as_array()
            .expect("rows")
            .iter()
            .filter_map(|r| r["name"].as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let op = |body: Json| call(&addr, "POST", "/v1/worlds/operator/settings", None, &body);
    assert_eq!(public(), ["release-look"]);

    // Through a proxy: refused, and it stays listed.
    let body = json!({"world": "release-look", "unlisted": true}).to_string();
    let mut s = std::net::TcpStream::connect(&addr).expect("connects");
    write!(
        s,
        "POST /v1/worlds/operator/settings HTTP/1.1\r\nhost: {addr}\r\nx-forwarded-for: 192.0.2.9\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    assert!(out.starts_with("HTTP/1.1 403"), "{out}");
    assert!(out.contains("operator.direct-only"), "{out}");
    assert_eq!(public(), ["release-look"]);
    // No such world, or no switch: refused.
    assert_eq!(
        op(json!({"world": "nowhere", "unlisted": true})),
        (404, json!({"refused": "world-missing"}))
    );
    assert_eq!(
        op(json!({"world": "release-look"})),
        (400, json!({"refused": "unlisted"}))
    );
    // On the directory's machine: off the public list, still on its creator's own, marked.
    let (status, row) = op(json!({"world": "release-look", "unlisted": true}));
    assert_eq!(status, 200, "{row}");
    assert_eq!(row["world"]["name"], "release-look");
    assert_eq!(row["world"]["unlisted"], true);
    assert!(public().is_empty(), "off the public list");
    let (_, own) = call(&addr, "GET", "/v1/worlds", Some("test:Ada"), &Json::Null);
    assert_eq!(own["worlds"][0]["name"], "release-look");
    assert_eq!(own["worlds"][0]["unlisted"], true);
    // And back on it.
    assert_eq!(
        op(json!({"world": "release-look", "unlisted": false})).0,
        200
    );
    assert_eq!(public(), ["release-look"]);
}

const GIB: u64 = 1 << 30;

/// A slice's folder (#5491) under the temporary folder, holding the four files the guard reads; `None` leaves a file
/// out.
fn slice(
    tag: &str,
    anon: Option<u64>,
    cap: &str,
    tasks: u64,
    tasks_max: &str,
) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("directoryd-fit-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let stat = match anon {
        Some(a) => format!("file 9000000000\nanon {a}\nkernel 1000\n"),
        None => "file 9000000000\nkernel 1000\n".into(),
    };
    std::fs::write(dir.join("memory.stat"), stat).unwrap();
    std::fs::write(dir.join("memory.max"), format!("{cap}\n")).unwrap();
    std::fs::write(dir.join("pids.current"), format!("{tasks}\n")).unwrap();
    std::fs::write(dir.join("pids.max"), format!("{tasks_max}\n")).unwrap();
    dir
}

/// `n` worlds of 1.9 GiB `anon` each.
fn worlds_of(n: u64) -> Option<u64> {
    Some(n * 19 * GIB / 10)
}

fn machine_full(e: &Refusal) {
    assert_eq!(e.name, "world-limit-machine", "{}", e.detail);
    let d: Json = serde_json::from_str(&e.detail).expect("json");
    assert_eq!(
        d,
        json!({"limit": "Every machine is full. Try again later.", "retry_after": null})
    );
}

/// #5491 A1, A3 and A5: a cap of 18 GiB holds six worlds of 1.9 GiB and one more, not seven; 4,000 of 4,096 tasks
/// hold one more world, 4,060 do not; a site owner is held to the same table.
#[test]
fn fit_a_new_world_is_refused_when_the_machine_cannot_hold_it() {
    let cap = (18 * GIB).to_string();
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let mut w = worlds(&store, &gets, forks.clone());
    w.site_owners = site_owners("acct_site");
    let t = 10 * DAY;
    // A1: six worlds, a create is made; seven, it is refused.
    w.slice = Some(slice("a1-six", worlds_of(6), &cap, 100, "4096"));
    w.create(&ask("six", "six", "Ann"), person(1), 0, t)
        .expect("six worlds hold one more");
    w.slice = Some(slice("a1-seven", worlds_of(7), &cap, 100, "4096"));
    machine_full(
        &w.create(&ask("seven", "seven", "Bo"), person(2), 0, t)
            .expect_err("seven worlds are full"),
    );
    // A5: a site owner, past every account limit's reach, is refused by the same table.
    machine_full(
        &w.create_for(&ask("site", "site", "Cy"), person(3), "acct_site", 0, t)
            .expect_err("a full machine spares nobody"),
    );
    // A3: tasks.
    w.slice = Some(slice("a3-full", Some(0), &cap, 4060, "4096"));
    machine_full(
        &w.create(&ask("tasks", "tasks", "Di"), person(4), 0, t)
            .expect_err("4,060 of 4,096 tasks"),
    );
    w.slice = Some(slice("a3-room", Some(0), &cap, 4000, "4096"));
    w.create(&ask("tasks2", "tasks", "Di"), person(4), 0, t)
        .expect("4,000 of 4,096 tasks hold one more");
    assert_eq!(
        forks.load(Ordering::SeqCst),
        2,
        "a refused create starts nothing"
    );
    let names: Vec<_> = w.list().unwrap()["worlds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].clone())
        .collect();
    assert_eq!(
        names,
        [json!("six"), json!("tasks")],
        "a refused create leaves no row"
    );
    for tag in ["a1-six", "a1-seven", "a3-full", "a3-room"] {
        let _ = std::fs::remove_dir_all(slice(tag, None, "max", 0, "max"));
    }
}

/// #5491 A2: a create still being placed counts, whoever asked it; its own click, asked again, is not checked again.
#[test]
fn fit_a_create_in_flight_counts() {
    let (store, gets, starts) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let place = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut w = placing(&store, &gets, starts.clone(), place, Some("world-starting"));
    let dir = slice("a2", worlds_of(6), &(18 * GIB).to_string(), 100, "4096");
    w.slice = Some(dir.clone());
    let t = 10 * DAY;
    let first = ask("pending", "pending", "Ann");
    assert_eq!(
        w.create(&first, person(1), 0, t).unwrap_err().name,
        "world-starting",
        "six worlds and none pending: made, still being placed"
    );
    machine_full(
        &w.create(&ask("next", "next", "Bo"), person(2), 0, t + 1)
            .expect_err("six worlds and one pending"),
    );
    assert_eq!(
        w.create(&first, person(1), 0, t + 2).unwrap_err().name,
        "world-starting",
        "the create in flight does not refuse itself"
    );
    assert_eq!(starts.load(Ordering::SeqCst), 2);
    let _ = std::fs::remove_dir_all(dir);
}

/// #5491 A4: the guard never blocks on its own failure.
#[test]
fn fit_an_unreadable_machine_is_not_checked() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let mut w = worlds(&store, &gets, forks.clone());
    let t = 10 * DAY;
    let gone = std::env::temp_dir().join(format!("directoryd-fit-gone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&gone);
    w.slice = Some(gone);
    w.create(&ask("a", "missing", "Ann"), person(1), 0, t)
        .expect("no folder: not checked");
    let no_anon = slice("a4-anon", None, "1", 4096, "4096");
    w.slice = Some(no_anon.clone());
    assert_eq!(fit::read(&no_anon), None);
    w.create(&ask("b", "no-anon", "Bo"), person(2), 0, t)
        .expect("memory.stat without anon: not checked");
    std::fs::remove_file(no_anon.join("memory.stat")).unwrap();
    std::fs::create_dir(no_anon.join("memory.stat")).unwrap();
    w.create(&ask("c", "unreadable", "Cy"), person(3), 0, t)
        .expect("memory.stat unreadable: not checked");
    let no_cap = slice("a4-max", worlds_of(100), "max", 10, "max");
    assert_eq!(
        fit::read(&no_cap),
        Some(fit::Machine {
            anon: 190 * GIB,
            cap: None,
            tasks: 10,
            tasks_max: None
        })
    );
    w.slice = Some(no_cap.clone());
    w.create(&ask("d", "no-cap", "Di"), person(4), 0, t)
        .expect("a cap of max: not checked");
    assert_eq!(forks.load(Ordering::SeqCst), 4);
    for d in [no_anon, no_cap] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// #5491 A1 over HTTP: the refusal is a 429 that carries its one line.
#[test]
fn fit_a_full_machine_answers_429_with_its_line() {
    use crate::accounts::serve::{App, run};
    let store: &'static (dyn Store + Send + Sync) = Box::leak(Box::new(Memory::default()));
    let mut templates = BTreeMap::new();
    templates.insert(
        "mars-camp".to_owned(),
        Template {
            dir: "mars-camp".into(),
            lineage: [0xe0; 16],
            zone: Id::new(Scope([0xe0; 16]), 1).expect("an id"),
        },
    );
    let dir = slice("http", worlds_of(7), &(18 * GIB).to_string(), 100, "4096");
    let mut worlds = Worlds::new(
        Directory::new(store, Name::new("m1").expect("a name")),
        templates,
        Box::new(|_| Ok(())),
    );
    worlds.slice = Some(dir.clone());
    let app = Arc::new(App {
        store: crate::accounts::store::Store::open(std::path::Path::new(":memory:")).unwrap(),
        verifier: None,
        test_sign_in: true,
        view_key: None,
        origin: None,
        mailbox_key: None,
        pairing: None,
        log: Mutex::new(Box::new(std::io::sink())),
        worlds: Some(worlds),
    });
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || run(listener, app));
    let ask =
        json!({"key": "click-1", "name": "seventh", "template": "mars-camp", "label": "Seventh"});
    assert_eq!(
        call(&addr, "POST", "/v1/worlds", Some("test:Ada"), &ask),
        (
            429,
            json!({"refused": "world-limit-machine", "limit": "Every machine is full. Try again later.", "retry_after": null})
        )
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// #5491: the rule's arithmetic at its edges, and the start's line.
#[test]
fn fit_the_sum_at_its_edges() {
    let f = fit::Fit::default();
    // 2 GiB reserve + 1.25 GiB for the new world: exactly at the cap is room, a byte under is not.
    let at = |anon: u64, cap: u64| fit::Machine {
        anon,
        cap: Some(cap),
        tasks: 0,
        tasks_max: None,
    };
    let need = GIB / 4 * 5 + 2 * GIB;
    assert!(f.check(&at(0, need), 0).is_ok());
    assert!(f.check(&at(0, need - 1), 0).is_err());
    assert!(
        f.check(&at(u64::MAX, u64::MAX - 1), usize::MAX).is_err(),
        "saturates"
    );
    assert_eq!(
        fit::describe(Some(&at(5, 7))),
        "fit: anon 5 of 7 bytes, 0 of max tasks"
    );
    assert_eq!(
        fit::describe(None),
        "fit: not readable, creates are not checked"
    );
}

/// #6591 A3: worlds on two machines, the second's host agent stopped. A new world goes to the first machine marked
/// accepting, written in its row; the list answers within 3 s and shows the first machine's worlds with their Souls,
/// and none for the stopped machine's.
#[test]
#[allow(clippy::disallowed_methods)] // The list is held to a wall-time bound.
fn t6591_a3_with_one_machines_agent_stopped_the_list_answers_within_3_s_with_the_others_souls() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let mut w = worlds(&store, &gets, forks);
    w.create(&ask("k1", "here", "Ann"), person(1), 0, 10 * DAY)
        .expect("made");
    let root = std::env::temp_dir().join(format!("directoryd-machines-{}", std::process::id()));
    let (m1, m2) = (root.join("m1"), root.join("m2"));
    let (hosts, stand_in) = crate::host::stand_in::hosts(&[("m1", &m1, false), ("m2", &m2, true)]);
    w.hosts = Some(hosts);
    for (key, name) in [("k2", "there"), ("k3", "there-too")] {
        w.create(&ask(key, name, "Bo"), person(2), 0, 10 * DAY)
            .expect("made");
    }
    let rows = || {
        w.list().expect("a list")["worlds"]
            .as_array()
            .expect("rows")
            .clone()
    };
    let row = |rows: &[Json], name: &str| {
        rows.iter()
            .find(|r| r["name"] == name)
            .cloned()
            .expect("listed")
    };
    let now = rows();
    assert_eq!(
        row(&now, "here").get("machine"),
        None,
        "a world made before names no machine: this one"
    );
    assert_eq!(
        row(&now, "there")["machine"],
        "m2",
        "the first machine marked accepting"
    );
    let health = |machine: &std::path::Path, name: &str, souls: u64| {
        let folder = machine
            .join("worlds")
            .join(folder_of(&row(&now, name)).unwrap());
        std::fs::create_dir_all(&folder).unwrap();
        let at = crate::accounts::serve::now() * 1000;
        std::fs::write(
            folder.join("health.json"),
            format!("{{\"at_unix_ms\":{at},\"souls\":{souls},\"activities\":0}}"),
        )
        .unwrap();
    };
    health(&m1, "here", 3);
    health(&m2, "there", 5);
    health(&m2, "there-too", 7);
    stand_in.stopped.lock().unwrap().insert("m2".into());
    // The counts the first list asked are kept for SOULS_EVERY: forgotten, so this list asks again.
    *w.counts_read.lock().unwrap() = (0, BTreeMap::new());
    let started = std::time::Instant::now();
    let listed = rows();
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_secs(3), "{took:?}");
    assert_eq!(
        row(&listed, "here")["souls"],
        3,
        "the answering machine's world, with its Souls"
    );
    assert_eq!(
        row(&listed, "there")["souls"],
        Json::Null,
        "the stopped machine's: none"
    );
    assert_eq!(row(&listed, "there-too")["souls"], Json::Null);
    let _ = std::fs::remove_dir_all(root);
}

/// #6540 A1 and A2: machines fill in the list's order. The first machine (this one) holds worlds while it has room;
/// full, the next world goes to the second, whose host agent is asked to place it and then says it placed it there;
/// with both full, or the second's agent not answering, a create is refused `world-limit-machine`, every machine full.
/// A machine not accepting new worlds is passed over though it has room.
#[test]
#[allow(clippy::disallowed_methods)] // Waits, in wall time, for the probe that brings a machine back.
fn t6540_a_full_machine_means_the_next_and_every_machine_full_is_refused() {
    let cap = 18 * GIB;
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let mut w = worlds(&store, &gets, forks);
    let root = std::env::temp_dir().join(format!("directoryd-next-{}", std::process::id()));
    let (m0, m1, m2) = (root.join("m0"), root.join("m1"), root.join("m2"));
    let (hosts, stand_in) =
        crate::host::stand_in::hosts(&[("m1", &m1, true), ("m0", &m0, false), ("m2", &m2, true)]);
    w.starter = placement::starter(hosts.clone(), None, || 10 * DAY);
    w.hosts = Some(hosts);
    let numbers = |worlds: u64| json!({"anon": worlds * 19 * GIB / 10, "cap": cap, "tasks": 100, "tasks_max": 4096});
    stand_in
        .slices
        .lock()
        .unwrap()
        .insert("m0".into(), numbers(0));
    stand_in
        .slices
        .lock()
        .unwrap()
        .insert("m2".into(), numbers(6));
    let t = 10 * DAY;
    let row = |w: &Worlds<Counted<'_>>, name: &str| {
        w.list().unwrap()["worlds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .cloned()
            .expect("listed")
    };
    // This machine has room: the world is placed here, and its row names no machine.
    w.slice = Some(slice(
        "next-room",
        worlds_of(6),
        &cap.to_string(),
        100,
        "4096",
    ));
    let here = ask("k1", "here", "Ann");
    assert_eq!(
        w.create(&here, person(1), 0, t).unwrap_err().name,
        "world-starting"
    );
    assert_eq!(row(&w, "here").get("machine"), None);
    // A1: this machine full, the next world goes to m2 (m0 does not accept), whose agent is asked to place it.
    w.slice = Some(slice(
        "next-full",
        worlds_of(7),
        &cap.to_string(),
        100,
        "4096",
    ));
    let there = ask("k2", "there", "Bo");
    assert_eq!(
        w.create(&there, person(2), 0, t).unwrap_err().name,
        "world-starting"
    );
    let made = row(&w, "there");
    assert_eq!(made["machine"], "m2", "the next machine with room");
    let requests = stand_in.requests.lock().unwrap().clone();
    assert_eq!(
        requests.last().map(|(m, _)| m.as_str()),
        Some("m2"),
        "{requests:?}"
    );
    // Once m2's agent says it placed the world, the same create answers it ready, on m2.
    let lineage = made["lineage"].as_str().unwrap().to_owned();
    let request = requests.last().unwrap().1.clone();
    let instance = folder_of(&made).unwrap();
    let founder = made["creator"].as_str().unwrap().to_owned();
    stand_in.place("m2", "there", &lineage, &request, &instance, &founder);
    let ready = w.create(&there, person(2), 0, t).expect("placed on m2");
    // Reached at the one address: this machine's agent wrote the world's route here, naming m2, its gateway's port and
    // the paths m2's own route names.
    let route = stand_in
        .routes
        .lock()
        .unwrap()
        .get(&("m1".to_owned(), "there".to_owned()))
        .cloned();
    assert_eq!(
        route,
        Some(json!({"name": "there", "machine": "m2", "port": 7500,
            "stream": format!("/s/w/{instance}/views/v1/"), "history": format!("/s/w/{instance}/history/")}))
    );
    assert_eq!(
        (
            ready["world"]["ready"].clone(),
            ready["world"]["machine"].clone()
        ),
        (json!(true), json!("m2"))
    );
    // m2 holds one more beside its six worlds; that create, still being placed, counts there next.
    assert_eq!(
        w.create(&ask("k3", "three", "Cy"), person(3), 0, t)
            .unwrap_err()
            .name,
        "world-starting"
    );
    assert_eq!(row(&w, "three")["machine"], "m2");
    // A2: both full: refused, every machine full, and no row is left.
    machine_full(
        &w.create(&ask("k4", "four", "Di"), person(4), 0, t)
            .expect_err("every machine full"),
    );
    assert!(
        w.list().unwrap()["worlds"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["name"] != "four")
    );
    // m2 with room again but its agent not answering: passed over, so every machine is full.
    stand_in
        .slices
        .lock()
        .unwrap()
        .insert("m2".into(), numbers(0));
    stand_in.stopped.lock().unwrap().insert("m2".into());
    machine_full(
        &w.create(&ask("k5", "five", "Ed"), person(5), 0, t)
            .expect_err("m2 does not answer"),
    );
    stand_in.stopped.lock().unwrap().clear();
    // Its first answer to the probe brings it back.
    let hosts = w.hosts.clone().unwrap();
    for _ in 0..100 {
        // A call while it is marked down starts the probe; its answer brings the machine back.
        let _ = hosts.call(Some("m2"), "facts", &json!({}));
        if !hosts.down(Some("m2")) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(!hosts.down(Some("m2")), "m2 answers again");
    // m2's agent cannot read its numbers (`null`): not checked, as on this machine, so it takes the world.
    stand_in.slices.lock().unwrap().remove("m2");
    assert_eq!(
        w.create(&ask("k6", "six", "Fa"), person(6), 0, t)
            .unwrap_err()
            .name,
        "world-starting"
    );
    assert_eq!(row(&w, "six")["machine"], "m2");
    for tag in ["next-room", "next-full"] {
        let _ = std::fs::remove_dir_all(slice(tag, None, "max", 0, "max"));
    }
    let _ = std::fs::remove_dir_all(root);
}

/// #7591: a request that reads a world's record (its creator's own list, with its unlisted world) holds no lock while it
/// reads: a second request for the list is answered while the first's record read is still waiting on the store.
#[test]
fn i7591_a_list_is_answered_while_another_request_waits_on_a_record_read() {
    use std::sync::atomic::AtomicBool;
    use std::sync::{Condvar, Mutex as Lock, mpsc};
    use std::time::Duration;
    /// A store whose record reads, once armed, wait until the gate opens; the list's own object is read at once.
    #[derive(Clone, Copy)]
    struct Gated<'a> {
        inner: &'a Memory,
        armed: &'a AtomicBool,
        waiting: &'a AtomicBool,
        gate: &'a (Lock<bool>, Condvar),
    }
    impl Store for Gated<'_> {
        fn get(&self, key: &str) -> R<Option<Object>> {
            if key != KEY && self.armed.load(Ordering::SeqCst) {
                self.waiting.store(true, Ordering::SeqCst);
                let (open, opened) = self.gate;
                let held = open.lock().unwrap();
                let _held = opened
                    .wait_timeout_while(held, Duration::from_secs(20), |o| !*o)
                    .unwrap();
            }
            self.inner.get(key)
        }
        fn put(&self, key: &str, bytes: &[u8], when: When) -> R<String> {
            self.inner.put(key, bytes, when)
        }
        fn delete(&self, key: &str) -> R<()> {
            self.inner.delete(key)
        }
    }
    let (memory, gets) = (Memory::default(), AtomicUsize::new(0));
    let made = worlds(&memory, &gets, Arc::new(AtomicUsize::new(0)));
    made.create(&ask("lock", "mine", "Mine"), person(1), 0, 10 * DAY)
        .expect("made");
    made.settings("mine", person(1), Some(true), None, None)
        .expect("off the list");
    let (armed, waiting, gate) = (
        AtomicBool::new(true),
        AtomicBool::new(false),
        (Lock::new(false), Condvar::new()),
    );
    let w = Worlds::new(
        Directory::new(
            Gated {
                inner: &memory,
                armed: &armed,
                waiting: &waiting,
                gate: &gate,
            },
            Name::new("m2").expect("a name"),
        ),
        BTreeMap::new(),
        Box::new(|_| Ok(())),
    );
    std::thread::scope(|s| {
        let first = s.spawn(|| w.list_for(Some(person(1))));
        let mut spins = 0;
        while !waiting.load(Ordering::SeqCst) {
            spins += 1;
            assert!(spins < 2_000, "the first request reads its world's record");
            std::thread::yield_now();
            std::thread::sleep(Duration::from_millis(1));
        }
        let (done, answered) = mpsc::channel();
        let w = &w;
        s.spawn(move || {
            let _ = done.send(w.list_for(None).map(|l| l["worlds"].clone()));
        });
        let second = answered.recv_timeout(Duration::from_secs(3));
        // Open the gate whatever the second did, so the first ends.
        armed.store(false, Ordering::SeqCst);
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        assert_eq!(
            second.map(|l| l.expect("the list")).ok(),
            Some(json!([])),
            "the list is answered while the other request waits on its record read"
        );
        let own = first.join().unwrap().expect("her list");
        assert_eq!(own["worlds"][0]["name"], "mine");
    });
}

/// #7105: a create's request carries what its machine places it from (the stored create, the name's record and the
/// list row's four fields), so no machine reads the directory's store, and when rule 10 may end it, so the starter
/// bounds the records' time when it sends them.
#[test]
fn t7105_a_create_sends_its_records_with_the_request_and_when_rule_10_may_end_it() {
    let (store, gets) = (Memory::default(), AtomicUsize::new(0));
    let mut w = worlds(&store, &gets, Arc::new(AtomicUsize::new(0)));
    type Sent = (Option<Json>, Option<u64>);
    let sent: Arc<std::sync::Mutex<Vec<Sent>>> = Arc::default();
    let seen = sent.clone();
    w.starter = Box::new(move |s: &Start| {
        assert!(!s.probe);
        seen.lock().unwrap().push((s.records.cloned(), s.place_by));
        refuse("world-starting", "pending")
    });
    let t = 10 * DAY;
    let click = ask("lab-click", "my-mars-lab", "Mars Lab");
    for at in [t, t + PLACE_WITHIN - 1] {
        assert_eq!(
            w.create(&click, person(1), 0, at).unwrap_err().name,
            "world-starting"
        );
    }
    let sent = sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 2);
    let records = sent[0].0.clone().expect("records with the first click");
    let intent: Json = serde_json::from_slice(
        &store
            .get(&format!(
                "world-create/{}",
                records["intent"]["request"].as_str().unwrap()
            ))
            .unwrap()
            .expect("the stored create")
            .bytes,
    )
    .unwrap();
    assert_eq!(records["intent"], intent, "the create as stored");
    assert_eq!(
        records["name"],
        to_hex(
            &store
                .get(&NameRecord::key("my-mars-lab"))
                .unwrap()
                .unwrap()
                .bytes
        ),
        "the name's record as stored"
    );
    let row = &intent["row"];
    assert_eq!(
        records["row"],
        json!({"name": "my-mars-lab", "lineage": row["lineage"], "zone": row["zone"], "creator": row["creator"]})
    );
    assert_eq!(
        sent[0].1,
        Some(t + PLACE_WITHIN),
        "rule 10's end, from made"
    );
    assert_eq!(
        sent[1],
        (Some(records), Some(t + PLACE_WITHIN)),
        "the same click asked again"
    );
}

/// #8068: a creator's worlds' name records are read once and kept; a name taken again by another world (another
/// lineage) is read again, so the kept record never answers for a world it is not.
#[test]
fn i8068_a_kept_name_record_answers_only_for_its_own_lineage() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    import(&store, person(1), 3, 1_000);
    let w = worlds(&store, &gets, forks);
    let mine = w.created_by(person(1)).unwrap();
    assert_eq!(mine.len(), 3);
    gets.store(0, Ordering::SeqCst);
    assert_eq!(w.created_by(person(1)).unwrap(), mine);
    assert_eq!(gets.load(Ordering::SeqCst), 1, "the list alone");
    // `imp-1` ends and its name is taken by another creator's world, of another lineage.
    let o = store.get(KEY).unwrap().unwrap();
    let mut v: Json = serde_json::from_slice(&o.bytes).unwrap();
    v["worlds"]
        .as_array_mut()
        .unwrap()
        .retain(|r| r["name"] != "imp-1");
    store
        .put(KEY, v.to_string().as_bytes(), When::Is(&o.etag))
        .unwrap();
    store.delete(&NameRecord::key("imp-1")).unwrap();
    register::register(
        &store,
        &register::Imported {
            name: "imp-1",
            label: "Cy",
            lineage: [0x77; 16],
            zone: Id::new(Scope([0x77; 16]), 1).expect("an id"),
            creator: person(2),
            now: 2_000,
        },
    )
    .expect("registered");
    gets.store(0, Ordering::SeqCst);
    assert_eq!(w.created_by(person(1)).unwrap().len(), 2);
    assert_eq!(gets.load(Ordering::SeqCst), 1, "the list alone");
    assert_eq!(
        w.created_by(person(2)).unwrap(),
        vec![to_hex(&[0x77; 16])],
        "the new world's own record, read again"
    );
    assert_eq!(
        gets.load(Ordering::SeqCst),
        3,
        "the list, and the new record"
    );
}

/// #8253: the site's launcher gives a world the time zone its registry holds by the operator's direct route
/// (`POST /v1/worlds/operator/time-zone`), and the world reads it from its row at its start (`time_zone_of`, as
/// `creator_of`). Through the proxy (a forwarded request) it is refused `operator.direct-only` and nothing changes; a
/// name that is not a zone name is refused; null clears it. Mars College 2027's case: America/Los_Angeles.
#[test]
fn n8253_a_worlds_time_zone_reaches_its_row_by_the_operators_direct_route_alone() {
    use crate::accounts::serve::{App, run};
    use std::io::{Read, Write};
    let store: &'static Memory = Box::leak(Box::new(Memory::default()));
    import(store, person(1), 1, 1);
    let (lineage, zone) = ([0x41; 16], Id::new(Scope([0x41; 16]), 1).expect("an id"));
    let app = Arc::new(App {
        store: crate::accounts::store::Store::open(std::path::Path::new(":memory:")).unwrap(),
        verifier: None,
        test_sign_in: true,
        view_key: None,
        origin: None,
        mailbox_key: None,
        pairing: None,
        log: Mutex::new(Box::new(std::io::sink())),
        worlds: Some(Worlds::new(
            Directory::new(
                store as &(dyn Store + Send + Sync),
                Name::new("m1").expect("a name"),
            ),
            BTreeMap::new(),
            Box::new(|_| Ok(())),
        )),
    });
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || run(listener, app));
    let set = |body: Json, forwarded: bool| -> (u16, Json) {
        let body = body.to_string();
        let via = if forwarded {
            "x-forwarded-for: 203.0.113.9\r\n"
        } else {
            ""
        };
        let mut s = std::net::TcpStream::connect(&addr).expect("connects");
        write!(
            s,
            "POST /v1/worlds/operator/time-zone HTTP/1.1\r\nhost: {addr}\r\n{via}content-length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        (
            out[9..12].parse().unwrap(),
            serde_json::from_str(out.split("\r\n\r\n").nth(1).unwrap()).unwrap_or_default(),
        )
    };
    let read = || time_zone_of(store, &lineage, zone).expect("read");
    assert_eq!(read(), None, "no zone until the launcher gives one");
    let la = json!({"world": "imp-1", "time_zone": "America/Los_Angeles"});
    assert_eq!(
        set(la.clone(), true),
        (403, json!({"refused": "operator.direct-only"}))
    );
    assert_eq!(read(), None, "refused through the proxy: unchanged");
    assert_eq!(
        set(
            json!({"world": "imp-1", "time_zone": "../etc/passwd"}),
            false
        ),
        (400, json!({"refused": "time-zone-invalid"}))
    );
    assert_eq!(
        set(
            json!({"world": "nowhere", "time_zone": "America/Los_Angeles"}),
            false
        ),
        (404, json!({"refused": "world-missing"}))
    );
    let (status, row) = set(la.clone(), false);
    assert_eq!(status, 200, "{row}");
    assert_eq!(row["world"]["time_zone"], "America/Los_Angeles");
    assert_eq!(read().as_deref(), Some("America/Los_Angeles"));
    assert_eq!(
        set(la, false).0,
        200,
        "the same zone again: answered, not written"
    );
    let fill = set(
        json!({"world": "imp-1", "time_zone": "Europe/Lisbon", "fill": true}),
        false,
    );
    assert_eq!(fill.0, 200);
    assert_eq!(
        read().as_deref(),
        Some("America/Los_Angeles"),
        "a fill keeps a zone the row names"
    );
    let (_, list) = call(&addr, "GET", "/v1/worlds", None, &Json::Null);
    assert_eq!(
        list["worlds"][0]["time_zone"], "America/Los_Angeles",
        "the list shows it"
    );
    assert_eq!(
        set(json!({"world": "imp-1", "time_zone": null}), false).0,
        200
    );
    assert_eq!(read(), None, "null clears it");
    let fill = set(
        json!({"world": "imp-1", "time_zone": "Europe/Lisbon", "fill": true}),
        false,
    );
    assert_eq!(fill.0, 200);
    assert_eq!(
        read().as_deref(),
        Some("Europe/Lisbon"),
        "a fill gives a row that names none its zone"
    );
    // Its creator sets it in its settings; nobody else does.
    let settings = |who: &str, tz: &str| {
        call(
            &addr,
            "POST",
            "/v1/worlds/settings",
            Some(who),
            &json!({"world": "imp-1", "time_zone": tz}),
        )
    };
    assert_eq!(
        settings("test:Bea", "Asia/Tokyo"),
        (403, json!({"refused": "not-the-creator"}))
    );
    // A bad zone is refused before anything is written: the switch beside it is not set either.
    let (status, _) = call(
        &addr,
        "POST",
        "/v1/worlds/settings",
        Some("test:Bea"),
        &json!({"world": "imp-1", "unlisted": true, "time_zone": "bad zone"}),
    );
    assert_eq!(status, 400);
    let (_, rows) = read_rows(store).expect("rows");
    assert_eq!(rows[0].get("unlisted"), None, "nothing written");
    assert_eq!(read().as_deref(), Some("Europe/Lisbon"));
}

/// #8253: a world's creator sets its time zone (the settings' `time_zone`), checked in the same write; nobody else.
#[test]
fn n8253_the_creator_sets_the_worlds_time_zone_and_nobody_else() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = worlds(&store, &gets, forks);
    import(&store, person(1), 1, 1);
    let (lineage, zone) = ([0x41; 16], Id::new(Scope([0x41; 16]), 1).expect("an id"));
    let e = w
        .creator_time_zone("imp-1", person(2), Some("Europe/Lisbon"))
        .expect_err("not hers");
    assert_eq!(e.name, "not-the-creator");
    let row = w
        .creator_time_zone("imp-1", person(1), Some("Europe/Lisbon"))
        .expect("hers");
    assert_eq!(row["time_zone"], "Europe/Lisbon");
    assert_eq!(
        time_zone_of(&store, &lineage, zone)
            .expect("read")
            .as_deref(),
        Some("Europe/Lisbon")
    );
    for bad in ["", "/etc", "a/../b", "Europe/Lis bon", &"x".repeat(65)] {
        assert_eq!(
            w.creator_time_zone("imp-1", person(1), Some(bad))
                .expect_err(bad)
                .name,
            "time-zone-invalid"
        );
    }
}

/// #8253: a New world's zone rides in its create, so its row names it from the start and the world starts on it the
/// first time; a name that is not a zone name is refused and makes nothing.
#[test]
fn n8253_a_new_worlds_zone_is_on_its_row_from_its_create() {
    let (store, gets, forks) = (
        Memory::default(),
        AtomicUsize::new(0),
        Arc::new(AtomicUsize::new(0)),
    );
    let w = worlds(&store, &gets, forks.clone());
    let bad = Ask {
        time_zone: Some("../zoneinfo".into()),
        ..ask("k0", "lisbon-lab", "Lisbon Lab")
    };
    assert_eq!(
        w.create(&bad, person(1), 0, 10 * DAY)
            .expect_err("bad")
            .name,
        "time-zone-invalid"
    );
    assert_eq!(forks.load(Ordering::SeqCst), 0, "nothing made");
    let good = Ask {
        time_zone: Some("Europe/Lisbon".into()),
        ..ask("k1", "lisbon-lab", "Lisbon Lab")
    };
    w.create(&good, person(1), 0, 10 * DAY).expect("made");
    let (_, rows) = read_rows(&store).expect("rows");
    let row = rows
        .iter()
        .find(|r| r["name"] == "lisbon-lab")
        .expect("its row");
    assert_eq!(row[TIME_ZONE], "Europe/Lisbon");
    let (lineage, zone) = (
        from_hex(row["lineage"].as_str().unwrap()).unwrap(),
        crate::accounts::principal_from_text(row["zone"].as_str().unwrap()).unwrap(),
    );
    let lineage: [u8; 16] = lineage.try_into().unwrap();
    assert_eq!(
        time_zone_of(&store, &lineage, zone)
            .expect("read")
            .as_deref(),
        Some("Europe/Lisbon")
    );
}

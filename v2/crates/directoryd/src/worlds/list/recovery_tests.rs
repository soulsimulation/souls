//! Interrupted creation uses the same authenticated list, without another create request.
use super::*;
use crate::accounts::serve::{App, Request};
use crate::accounts::start::TEST_ISSUER;
use crate::directory::store::{Memory, Object};
use crate::host::stand_in::StandIn;
use replica::ids::Scope;
use std::sync::Arc;

struct Fixture {
    root: PathBuf,
    memory: &'static Memory,
    app: App,
    host: Arc<StandIn>,
    account: crate::accounts::store::Account,
    race: Arc<Mutex<Option<Json>>>,
}

struct Raced {
    memory: &'static Memory,
    change: Arc<Mutex<Option<Json>>>,
}
impl Store for Raced {
    fn get(&self, key: &str) -> R<Option<Object>> {
        self.memory.get(key)
    }
    fn put(&self, key: &str, bytes: &[u8], when: When) -> R<String> {
        if key == KEY
            && let Some(change) = self.change.lock().unwrap().take()
        {
            let current = self.memory.get(KEY)?.unwrap();
            let mut value: Json = serde_json::from_slice(&current.bytes).unwrap();
            value["worlds"][0]
                .as_object_mut()
                .unwrap()
                .extend(change.as_object().unwrap().clone());
            self.memory.put(
                KEY,
                &serde_json::to_vec(&value).unwrap(),
                When::Is(&current.etag),
            )?;
        }
        self.memory.put(key, bytes, when)
    }
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "souls-create-recovery-{}",
            to_hex(&crate::accounts::random::<8>())
        ));
        std::fs::create_dir_all(&root).unwrap();
        let (hosts, host) = crate::host::stand_in::hosts(&[("m1", &root, true)]);
        let memory: &'static Memory = Box::leak(Box::new(Memory::default()));
        let race = Arc::new(Mutex::new(None));
        let store: &'static (dyn Store + Send + Sync) = Box::leak(Box::new(Raced {
            memory,
            change: race.clone(),
        }));
        let accounts = crate::accounts::store::Store::open(&root.join("accounts.sqlite")).unwrap();
        let account = accounts.sign_in(TEST_ISSUER, "maker", 0).unwrap();
        let templates = BTreeMap::from([(
            "fixture".into(),
            Template {
                dir: "fixture".into(),
                lineage: [8; 16],
                zone: Id::new(Scope([8; 16]), 1).unwrap(),
            },
        )]);
        let mut worlds = Worlds::new(
            Directory::new(store, Name::new("m1").unwrap()),
            templates,
            placement::starter(hosts.clone(), Some(root.join("placed.json")), || 1000),
        );
        worlds.recovery = Some(recovery::Placement::new(
            hosts.clone(),
            Some(root.join("placed.json")),
        ));
        worlds.hosts = Some(hosts);
        let app = App {
            store: accounts,
            verifier: None,
            test_sign_in: true,
            view_key: None,
            origin: None,
            mailbox_key: None,
            pairing: None,
            log: Mutex::new(Box::new(std::io::sink())),
            worlds: Some(worlds),
        };
        let ask = Ask {
            key: "one-click".into(),
            name: "garden".into(),
            template: "fixture".into(),
            label: "Garden".into(),
            time_zone: None,
        };
        assert_eq!(
            app.worlds
                .as_ref()
                .unwrap()
                .create_for(&ask, account.principal, &account.account, 0, 864000)
                .unwrap_err()
                .name,
            "world-starting"
        );
        Self {
            root,
            memory,
            app,
            host,
            account,
            race,
        }
    }

    fn row(&self) -> Json {
        read_rows(self.memory).unwrap().1.remove(0)
    }

    fn change(&self, change: Json) {
        let (etag, rows) = read_rows(self.memory).unwrap();
        write_rows(self.memory, etag, rows, |rows| {
            rows[0]
                .as_object_mut()
                .unwrap()
                .extend(change.as_object().unwrap().clone());
            Ok(())
        })
        .unwrap();
    }

    fn no_publication(&self) {
        assert!(!self.root.join("placed.json").exists());
        assert!(self.host.routes.lock().unwrap().is_empty());
        assert!(
            self.app
                .store
                .grants(&self.account.account)
                .unwrap()
                .is_empty()
        );
        assert_eq!(self.host.requests.lock().unwrap().len(), 1);
    }

    fn grant_failure(&mut self, fail: bool) {
        // The account store deliberately holds an exclusive SQLite lock. Install the fixture while it is closed,
        // then reopen normally; no production test hook or sharing-mode change is needed.
        let old = std::mem::replace(
            &mut self.app.store,
            crate::accounts::store::Store::open(std::path::Path::new(":memory:")).unwrap(),
        );
        drop(old);
        let path = self.root.join("accounts.sqlite");
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(if fail {
            "CREATE TRIGGER refuse_grant BEFORE INSERT ON account_grants_v1 BEGIN SELECT RAISE(FAIL, 'fixture'); END;"
        } else { "DROP TRIGGER refuse_grant;" }).unwrap();
        drop(db);
        self.app.store = crate::accounts::store::Store::open(&path).unwrap();
    }

    fn place(&self) {
        let row = self.row();
        let request = self.host.requests.lock().unwrap()[0].1.clone();
        self.host.place(
            "m1",
            "garden",
            row["lineage"].as_str().unwrap(),
            &request,
            &folder_of(&row).unwrap(),
            &principal_text(self.account.principal),
        );
    }

    fn mine(&self, person: Option<&str>) -> (u16, Json, String) {
        http::mine(
            &Request {
                method: "POST".into(),
                path: "/v1/worlds/mine".into(),
                bearer: person.map(|p| format!("test:{p}")),
                soul: None,
                creator: None,
                body: vec![],
            },
            &self.app,
        )
    }
}

#[test]
fn i7864_unknown_placement_and_other_accounts_do_not_change_the_create() {
    let f = Fixture::new();
    let before = f.row();
    assert_eq!(f.mine(None).0, 401);
    assert_eq!(f.mine(Some("visitor")).1["worlds"], json!([]));
    assert_eq!(f.mine(Some("maker")).1["worlds"][0]["ready"], false);
    assert_eq!(f.row(), before);
    f.no_publication();
    f.place();
    assert_eq!(f.mine(Some("visitor")).1["worlds"], json!([]));
    assert_eq!(f.row(), before);
    f.no_publication();
}

#[test]
fn i7864_placement_identity_must_match_the_original_instance_and_founder() {
    for wrong in ["instance", "founder", "machine", "name-record"] {
        let f = Fixture::new();
        f.place();
        match wrong {
            "instance" => {
                f.host
                    .placed
                    .lock()
                    .unwrap()
                    .get_mut(&("m1".into(), "garden".into()))
                    .unwrap()
                    .2 = "another-instance".into()
            }
            "founder" => {
                f.host
                    .placed
                    .lock()
                    .unwrap()
                    .get_mut(&("m1".into(), "garden".into()))
                    .unwrap()
                    .3 = principal_text(Id::new(Scope([2; 16]), 0).unwrap())
            }
            "machine" => f.change(json!({"machine":"unlisted"})),
            _ => f.change(json!({"zone":principal_text(Id::new(Scope([2;16]), 1).unwrap())})),
        }
        let before = f.row();
        let _ = f.mine(Some("maker"));
        assert_eq!(f.row(), before, "{wrong}");
        f.no_publication();
    }
}

#[test]
fn i7864_recovery_cas_rechecks_transfer_archive_machine_and_identity() {
    for change in [
        json!({"creator": principal_text(Id::new(Scope([2;16]), 0).unwrap()), "_creator_generation":1}),
        json!({"_archive":{"state":"archiving"}}),
        json!({"machine":"m2"}),
        json!({"lineage":"22".repeat(16)}),
        json!({"_handoff_pending":{}}),
    ] {
        let f = Fixture::new();
        f.place();
        *f.race.lock().unwrap() = Some(change.clone());
        let _ = f.mine(Some("maker"));
        assert_eq!(f.row()["ready"], false, "{change}");
        for (key, value) in change.as_object().unwrap() {
            assert_eq!(f.row()[key], *value);
        }
        f.no_publication();
    }
}

#[test]
fn i7864_recovery_preserves_concurrent_settings_and_does_not_duplicate_a_create() {
    let f = Fixture::new();
    f.place();
    *f.race.lock().unwrap() = Some(json!({"label":"Renamed","unlisted":true,"welcome":"Hello"}));
    std::thread::scope(|s| {
        let a = s.spawn(|| f.mine(Some("maker")));
        let b = s.spawn(|| f.mine(Some("maker")));
        assert_eq!(a.join().unwrap().0, 200);
        assert_eq!(b.join().unwrap().0, 200);
    });
    assert_eq!(f.row()["label"], "Renamed");
    assert_eq!(f.row()["unlisted"], true);
    assert_eq!(f.row()["welcome"], "Hello");
    assert_eq!(f.row()["ready"], true);
    assert_eq!(f.host.requests.lock().unwrap().len(), 1);
    assert_eq!(f.app.store.grants(&f.account.account).unwrap().len(), 1);
}

#[test]
fn i7864_a_failed_grant_write_is_retried_after_the_row_is_ready() {
    let mut f = Fixture::new();
    f.place();
    f.grant_failure(true);
    assert_eq!(f.mine(Some("maker")).0, 503);
    assert_eq!(f.row()["ready"], true);
    assert!(f.app.store.grants(&f.account.account).unwrap().is_empty());
    f.grant_failure(false);
    assert_eq!(f.mine(Some("maker")).0, 200);
    assert_eq!(f.app.store.grants(&f.account.account).unwrap().len(), 1);
    assert_eq!(f.host.requests.lock().unwrap().len(), 1);
}

#[test]
fn i7864_ready_world_recovery_uses_the_founder_for_placement_and_current_owner_for_grants() {
    let f = Fixture::new();
    f.place();
    let next = f.app.store.sign_in(TEST_ISSUER, "next", 0).unwrap();
    f.change(
        json!({"ready":true,"creator":principal_text(next.principal),"_creator_generation":1}),
    );
    assert_eq!(f.mine(Some("maker")).1["worlds"], json!([]));
    f.no_publication();
    assert_eq!(f.mine(Some("next")).0, 200);
    assert_eq!(
        f.app.store.grants(&next.account).unwrap(),
        vec![(
            crate::accounts::view::grant_text("creator", next.principal),
            None
        )]
    );
    let placed: Json =
        serde_json::from_slice(&std::fs::read(f.root.join("placed.json")).unwrap()).unwrap();
    assert_eq!(
        placed["worlds"]["garden"]["creator"],
        principal_text(f.account.principal)
    );
    assert!(f.app.store.grants(&f.account.account).unwrap().is_empty());
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}

#[test]
fn i7864_interrupted_create_recovers_on_the_owned_list_without_another_create() {
    let f = Fixture::new();
    assert_eq!(f.row()["ready"], false);
    assert!(f.app.store.grants(&f.account.account).unwrap().is_empty());
    f.place();
    for _ in 0..2 {
        let (status, body, _) = f.mine(Some("maker"));
        assert_eq!(status, 200);
        assert_eq!(body["worlds"][0]["ready"], true);
        assert_eq!(f.row()["ready"], true);
        assert_eq!(
            f.app.store.grants(&f.account.account).unwrap(),
            vec![(
                crate::accounts::view::grant_text("creator", f.account.principal),
                None
            )]
        );
    }
    assert_eq!(
        f.host.requests.lock().unwrap().len(),
        1,
        "no new placement request"
    );
    assert_eq!(read_rows(f.memory).unwrap().1.len(), 1, "one world");
    let phase = archive::begin(
        f.memory,
        "garden",
        Some(f.account.principal),
        "garden",
        false,
    )
    .unwrap();
    assert_eq!(
        phase.state, "archiving",
        "ordinary confirmed archive is now admitted"
    );
}

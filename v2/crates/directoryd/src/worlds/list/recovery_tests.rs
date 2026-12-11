//! Interrupted creation uses the same authenticated list, without another create request.
use super::*;
use crate::accounts::serve::{App, Request};
use crate::accounts::start::TEST_ISSUER;
use crate::directory::store::Memory;
use crate::host::stand_in::StandIn;
use replica::ids::Scope;
use std::sync::Arc;

struct Fixture {
    root: PathBuf,
    memory: &'static Memory,
    app: App,
    host: Arc<StandIn>,
    account: crate::accounts::store::Account,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "souls-create-recovery-{}", to_hex(&crate::accounts::random::<8>())
        ));
        std::fs::create_dir_all(&root).unwrap();
        let (hosts, host) = crate::host::stand_in::hosts(&[("m1", &root, true)]);
        let memory: &'static Memory = Box::leak(Box::new(Memory::default()));
        let store: &'static (dyn Store + Send + Sync) = memory;
        let accounts = crate::accounts::store::Store::open(std::path::Path::new(":memory:")).unwrap();
        let account = accounts.sign_in(TEST_ISSUER, "maker", 0).unwrap();
        let templates = BTreeMap::from([("fixture".into(), Template {
            dir: "fixture".into(), lineage: [8;16], zone: Id::new(Scope([8;16]), 1).unwrap(),
        })]);
        let mut worlds = Worlds::new(
            Directory::new(store, Name::new("m1").unwrap()), templates,
            placement::starter(hosts.clone(), Some(root.join("placed.json")), || 1000),
        );
        worlds.hosts = Some(hosts);
        let app = App {
            store: accounts, verifier: None, test_sign_in: true, view_key: None,
            origin: None, mailbox_key: None, pairing: None,
            log: Mutex::new(Box::new(std::io::sink())), worlds: Some(worlds),
        };
        let ask = Ask { key: "one-click".into(), name: "garden".into(), template: "fixture".into(), label: "Garden".into() };
        assert_eq!(app.worlds.as_ref().unwrap().create_for(&ask, account.principal, &account.account, 0, 864000).unwrap_err().name, "world-starting");
        Self { root, memory, app, host, account }
    }

    fn row(&self) -> Json { read_rows(self.memory).unwrap().1.remove(0) }

    fn place(&self) {
        let row = self.row();
        let request = self.host.requests.lock().unwrap()[0].1.clone();
        self.host.place("m1", "garden", row["lineage"].as_str().unwrap(), &request,
            &folder_of(&row).unwrap(), &principal_text(self.account.principal));
    }

    fn mine(&self, person: Option<&str>) -> (u16, Json, String) {
        http::mine(&Request { method: "POST".into(), path: "/v1/worlds/mine".into(),
            bearer: person.map(|p| format!("test:{p}")), soul: None, creator: None, body: vec![] }, &self.app)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { std::fs::remove_dir_all(&self.root).unwrap(); }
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
        assert_eq!(f.app.store.grants(&f.account.account).unwrap(), vec![(
            crate::accounts::view::grant_text("creator", f.account.principal), None
        )]);
    }
    assert_eq!(f.host.requests.lock().unwrap().len(), 1, "no new placement request");
    assert_eq!(read_rows(f.memory).unwrap().1.len(), 1, "one world");
    let phase = archive::begin(f.memory, "garden", Some(f.account.principal), "garden", false).unwrap();
    assert_eq!(phase.state, "archiving", "ordinary confirmed archive is now admitted");
}

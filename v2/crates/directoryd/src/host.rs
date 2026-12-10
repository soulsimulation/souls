//! The directory's one way to a world machine (#6591, worlds on more than one machine): its host agent
//! (`v2/tools/ops/host-agent/host.mjs`, #6538), `POST /v1/<verb>` with that machine's host key, over loopback for this
//! machine and over the machine's listed address for another. Every machine, this one too, is reached only this way:
//! the directory holds no world's folder and no placement folder.
//!
//! - **Machines.** The machines list (`SOULS_MACHINES`, default `/etc/souls/machines.json`, `souls/machines/1`, root's
//!   alone, naming this machine as `SOULS_MACHINE`), read once at start; with no list, this machine alone. A world whose
//!   record names no machine is on this machine.
//! - **Keys**, read once at start, root's files: this machine's `/etc/souls/host.key` (`DIRECTORYD_HOST_KEY`), another
//!   machine's `/etc/souls/hosts/<name>.key` (`DIRECTORYD_HOST_KEYS`). A listed machine with no key refuses the start.
//! - **Limits** ([`limit`]): 2 s for `presence`, `souls` and `status`, 10 s for `tokens`, the placement's own 300 s for
//!   `request`. No answer, a refusal or a timeout is a failed call, named.
//! - **A machine that does not answer never blocks the others.** A call that gets no answer marks its machine down:
//!   each later call to it fails at once (`host-unreachable`) while one probe (`status` of no world, outside every
//!   lock) asks it again, and its first answer brings it back. Calls to other machines are never held by it.
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// The host agent's port (host.mjs's `PORT`), `DIRECTORYD_HOST_PORT` for a stand-in.
pub const PORT: u16 = 7340;
/// A call that got no answer (the machine down, a timeout, a transport error).
pub const UNREACHABLE: &str = "host-unreachable";
/// At most how many seconds a host agent may place a create from the records its `request` carried (#7105): the
/// create, the name's record and the list's row. Each request names its own bound (`for_s`), counted on the agent's
/// own clock from the call: this, or less so that the placement's re-read after its status still comes at least this
/// long before rule 10 could end the create. No machine reads the directory's store; a placement whose records are
/// older refuses `placement-records-stale` and the next click sends new ones.
pub const RECORDS_FOR: u64 = 60;

/// How long a call may take, by verb.
pub fn limit(verb: &str) -> Duration {
    match verb {
        "tokens" => Duration::from_secs(10),
        "request" => Duration::from_secs(300),
        _ => Duration::from_secs(2),
    }
}

/// One call: (machine, verb, body, limit) → the agent's answer, or the failure's name: [`UNREACHABLE`] when no
/// answer came, else the agent's own refusal (`host-tokens-failed`, `host-world-unknown`, ...).
pub type Call = Arc<dyn Fn(&str, &str, &Json, Duration) -> Result<Json, String> + Send + Sync>;

/// Every machine the directory may call, and how.
#[derive(Clone)]
pub struct Hosts {
    /// This machine's name (`SOULS_MACHINE`; `here` with no list).
    pub here: String,
    /// The listed machines, in the list's order, and whether each accepts new worlds.
    pub machines: Vec<(String, bool)>,
    call: Call,
    /// The machines marked down (whether a probe asks each), and a signal when a probe brings one back.
    down: Arc<(Mutex<BTreeMap<String, bool>>, Condvar)>,
}

impl Hosts {
    pub fn new(here: &str, machines: Vec<(String, bool)>, call: Call) -> Hosts {
        Hosts {
            here: here.to_owned(),
            machines,
            call,
            down: Arc::default(),
        }
    }

    /// The machine a world record names, or this one when it names none.
    pub fn machine<'a>(&'a self, named: Option<&'a str>) -> &'a str {
        named.unwrap_or(&self.here)
    }

    /// `verb` of `machine`'s host agent (`None`: this machine), within the verb's [`limit`].
    pub fn call(&self, machine: Option<&str>, verb: &str, body: &Json) -> Result<Json, String> {
        self.call_within(machine, verb, body, limit(verb))
    }

    /// [`Hosts::call`] within `within` at most: a call cut shorter than its verb's limit that runs out leaves the
    /// machine as it was (only nearly a full limit unanswered marks it down: a pass's first call).
    pub fn call_within(
        &self,
        machine: Option<&str>,
        verb: &str,
        body: &Json,
        within: Duration,
    ) -> Result<Json, String> {
        let within = within.min(limit(verb));
        let machine = self.machine(machine).to_owned();
        if !self.machines.iter().any(|(name, _)| *name == machine) {
            return Err("host-machine-unlisted".into());
        }
        {
            let mut down = self.down.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(probing) = down.get_mut(&machine) {
                if !*probing {
                    *probing = true;
                    self.probe(&machine);
                }
                return Err(UNREACHABLE.into());
            }
        }
        let answer = (self.call)(&machine, verb, body, within);
        if within >= limit(verb) * 9 / 10 && answer.as_ref().is_err_and(|e| e == UNREACHABLE) {
            eprintln!(
                "directoryd: degraded: machine {machine}: its host agent did not answer {verb}"
            );
            self.down
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .entry(machine)
                .or_insert(false);
        }
        answer
    }

    /// Asks a machine marked down again, on its own thread, until it answers; then it is up.
    fn probe(&self, machine: &str) {
        let (call, down, machine) = (self.call.clone(), self.down.clone(), machine.to_owned());
        std::thread::spawn(move || {
            let nothing = json!({"name": "probe", "lineage": "0".repeat(32)});
            loop {
                // Any answer, a refusal too, is the agent answering: only no answer keeps the machine down.
                if call(&machine, "status", &nothing, limit("status"))
                    .map_or_else(|e| e != UNREACHABLE, |_| true)
                {
                    down.0
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&machine);
                    down.1.notify_all();
                    eprintln!("directoryd: machine {machine}: its host agent answers again");
                    return;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
    }

    /// Whether `machine` is marked down now (it did not answer, and has not answered since).
    pub fn down(&self, machine: Option<&str>) -> bool {
        self.down
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(self.machine(machine))
    }

    /// Waits until a probe brings `machine` back (#7736): on the probe's own signal, not a guess at its timing. `guard`
    /// only ends a wait for a probe that never does; whether it is up is the answer.
    #[cfg(test)]
    fn wait_up(&self, machine: &str, guard: Duration) -> bool {
        let (down, back) = &*self.down;
        let held = down.lock().unwrap_or_else(|e| e.into_inner());
        let (held, _) = back
            .wait_timeout_while(held, guard, |d| d.contains_key(machine))
            .unwrap_or_else(|e| e.into_inner());
        !held.contains_key(machine)
    }

    /// The machines and keys the environment names, each reached over plain HTTP; `Err` with why the directory may
    /// not start (a list that is wrong, a listed machine with no key).
    pub fn from_env() -> Result<Hosts, String> {
        let var =
            |k: &str, d: &str| std::env::var_os(k).map_or_else(|| PathBuf::from(d), PathBuf::from);
        let list = machines(
            &var("SOULS_MACHINES", "/etc/souls/machines.json"),
            std::env::var("SOULS_MACHINE").ok().as_deref(),
            std::env::var("SOULS_MACHINES_OWNER")
                .ok()
                .and_then(|o| o.parse().ok())
                .unwrap_or(0),
        )?;
        let port = std::env::var("DIRECTORYD_HOST_PORT")
            .ok()
            .map(|p| {
                p.parse::<u16>()
                    .map_err(|_| "DIRECTORYD_HOST_PORT is not a port".to_owned())
            })
            .transpose()?
            .unwrap_or(PORT);
        let (here, listed) = match list {
            Some((here, listed)) => (here, listed),
            None => (
                "here".to_owned(),
                vec![("here".to_owned(), "127.0.0.1".to_owned(), true)],
            ),
        };
        let mut reach = BTreeMap::new();
        let keys = var("DIRECTORYD_HOST_KEYS", "/etc/souls/hosts");
        for (name, address, _) in &listed {
            let (file, address) = if *name == here {
                (
                    var("DIRECTORYD_HOST_KEY", "/etc/souls/host.key"),
                    "127.0.0.1".to_owned(),
                )
            } else {
                (keys.join(format!("{name}.key")), address.clone())
            };
            let key = std::fs::read_to_string(&file)
                .ok()
                .map(|k| k.trim().to_owned())
                .filter(|k| k.len() == 64 && k.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or_else(|| format!("host-key-missing: machine {name} has no host key"))?;
            reach.insert(name.clone(), (format!("http://{address}:{port}"), key));
        }
        let machines = listed.into_iter().map(|(n, _, a)| (n, a)).collect();
        Ok(Hosts::new(&here, machines, http(reach)))
    }
}

/// The hosts the environment names ([`Hosts::from_env`]), read once for the whole program: the pairing and the list
/// share one, and so one machine's down mark.
pub fn configured() -> Result<&'static Hosts, String> {
    static HOSTS: std::sync::OnceLock<Result<Hosts, String>> = std::sync::OnceLock::new();
    HOSTS
        .get_or_init(Hosts::from_env)
        .as_ref()
        .map_err(Clone::clone)
}

/// The machines list: `(here, [(name, address, accepts)])` in the list's order, `None` with no list. Read as the
/// launcher's `readMachines` reads it (`souls/machines/1`, owned by `owner` (root, or `SOULS_MACHINES_OWNER` for a
/// stand-in) and writable by no one else, naming `here`).
pub type Listed = (String, Vec<(String, String, bool)>);
pub fn machines(file: &Path, here: Option<&str>, owner: u32) -> Result<Option<Listed>, String> {
    use std::os::unix::fs::MetadataExt;
    let refuse = |why: &str| Err(format!("machines-unconfigured: {why}"));
    let meta = match std::fs::metadata(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return refuse("unreadable"),
        Ok(m) => m,
    };
    if !meta.is_file() || meta.uid() != owner || meta.mode() & 0o022 != 0 {
        return refuse("not a file root's alone");
    }
    let Ok(value) = serde_json::from_slice::<Json>(&std::fs::read(file).unwrap_or_default()) else {
        return refuse("not JSON");
    };
    let Some(listed) = value
        .get("machines")
        .and_then(Json::as_object)
        .filter(|_| value["schema"] == "souls/machines/1")
    else {
        return refuse("not a souls/machines/1 list");
    };
    // serde_json keeps a map's keys sorted, not the file's order: the list's order is read from the text.
    let mut out = Vec::new();
    for (name, m) in listed {
        let (Some(address), Some(accepts)) = (
            m.get("address").and_then(Json::as_str),
            m.get("accepts").and_then(Json::as_bool),
        ) else {
            return refuse(&format!("machine {name}'s entry is wrong"));
        };
        if !(1..=32).contains(&name.len())
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || address.parse::<std::net::Ipv4Addr>().is_err()
        {
            return refuse(&format!("machine {name}'s entry is wrong"));
        }
        out.push((name.clone(), address.to_owned(), accepts));
    }
    let text = String::from_utf8_lossy(&std::fs::read(file).unwrap_or_default()).into_owned();
    out.sort_by_key(|(name, _, _)| text.find(&format!("\"{name}\"")).unwrap_or(usize::MAX));
    match here {
        Some(h) if out.iter().any(|(n, _, _)| n == h) => Ok(Some((h.to_owned(), out))),
        _ => refuse("this machine (SOULS_MACHINE) is not in the list"),
    }
}

/// The calls over plain HTTP: `reach` is each machine's base address and key.
fn http(reach: BTreeMap<String, (String, String)>) -> Call {
    // A machine that does not take the connection fails within 2 s whatever the verb: a request's 300 s are for the
    // placement, not for a machine that is off.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(2)))
        .build()
        .into();
    Arc::new(move |machine, verb, body, within| {
        let (base, key) = reach.get(machine).ok_or("host-machine-unlisted")?;
        let answer = agent
            .post(&format!("{base}/v1/{verb}"))
            .config()
            .timeout_global(Some(within))
            .build()
            .header("authorization", &format!("Bearer {key}"))
            .header("content-type", "application/json")
            .send(body.to_string().as_bytes());
        let mut answer = answer.map_err(|_| UNREACHABLE.to_owned())?;
        let ok = answer.status().is_success();
        let text = answer
            .body_mut()
            .with_config()
            .limit(64 << 10)
            .read_to_string()
            .map_err(|_| UNREACHABLE.to_owned())?;
        let value: Json = serde_json::from_str(&text).map_err(|_| "host-failed".to_owned())?;
        match (ok, value.get("refused").and_then(Json::as_str)) {
            (true, None) => Ok(value),
            (_, Some(name)) => Err(name.to_owned()),
            (false, None) => Err("host-failed".to_owned()),
        }
    })
}

/// A host agent standing in for each machine in tests (a function table, no socket): its verbs over a folder of world
/// folders per machine, as host.mjs does them, a machine that can be stopped, and a gateway's presence per grant.
#[cfg(test)]
pub mod stand_in {
    use super::*;
    use std::collections::BTreeSet;

    /// One placement: (lineage, request, instance, creator).
    pub type Placed = (String, String, String, String);

    #[derive(Default)]
    pub struct StandIn {
        /// Each machine's folder of world folders (`<root>/worlds/<instance>/`).
        pub roots: BTreeMap<String, PathBuf>,
        /// Machines whose agent does not answer.
        pub stopped: Mutex<BTreeSet<String>>,
        /// Machines whose agent is slow to take `tokens`: it answers once the machine leaves this set.
        pub held: Mutex<BTreeSet<String>>,
        /// Machines whose agent refuses `tokens` (`host-tokens-failed`).
        pub failing: Mutex<BTreeSet<String>>,
        /// What every gateway says of a grant (`connected`, `disconnected`, ...); empty: `unavailable`.
        pub presence: Mutex<String>,
        /// Called with each presence call (a test checks no lock is held then).
        pub on_presence: Mutex<Option<Box<dyn Fn() + Send>>>,
        /// Each machine's placements: name → (lineage, request, instance, creator).
        pub placed: Mutex<BTreeMap<(String, String), Placed>>,
        /// The requests each machine was sent.
        pub requests: Mutex<Vec<(String, String)>>,
        /// Each machine's slice numbers, as its `facts` gives them (#6540); none: `null`, not readable.
        pub slices: Mutex<BTreeMap<String, Json>>,
        /// The routes each machine's agent wrote (`route`, #6540): (machine, world name) → the call's body.
        pub routes: Mutex<BTreeMap<(String, String), Json>>,
        /// The records each request carried (its body's `create`), in the same order.
        pub records: Mutex<Vec<Json>>,
        /// Each request's whole body, in the same order.
        pub bodies: Mutex<Vec<Json>>,
    }

    impl StandIn {
        fn answer(
            &self,
            machine: &str,
            verb: &str,
            body: &Json,
            within: Duration,
        ) -> Result<Json, String> {
            // A stopped agent: the call waits out its limit, as an unanswered one does.
            if self.stopped.lock().unwrap().contains(machine) {
                std::thread::sleep(within);
                return Err(UNREACHABLE.into());
            }
            let root = self.roots.get(machine).ok_or("host-machine-unlisted")?;
            let folder = || {
                let world = body["world"].as_str().ok_or("host-world-invalid")?;
                let folder = root.join("worlds").join(world);
                if folder.is_dir() {
                    Ok(folder)
                } else {
                    Err("host-world-unknown".to_owned())
                }
            };
            match verb {
                "tokens" => {
                    let folder = folder()?;
                    while self.held.lock().unwrap().contains(machine) {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    if self.failing.lock().unwrap().contains(machine) {
                        return Err("host-tokens-failed".into());
                    }
                    let mut written = Vec::new();
                    for (name, temporary) in [
                        ("tokens", "tokens.tmp"),
                        ("tokens.souls", "tokens.souls-tmp"),
                    ] {
                        let key = if name == "tokens" { "tokens" } else { "souls" };
                        if let Some(text) = body[key].as_str() {
                            crate::durable::replace(
                                &folder.join(name),
                                &folder.join(temporary),
                                text.as_bytes(),
                            )
                            .map_err(|_| "host-tokens-failed")?;
                            written.push(name);
                        }
                    }
                    Ok(json!({"world": body["world"], "written": written}))
                }
                "presence" => {
                    folder()?;
                    if let Some(hook) = &*self.on_presence.lock().unwrap() {
                        hook();
                    }
                    let said = self.presence.lock().unwrap().clone();
                    let said = if said.is_empty() {
                        "unavailable".to_owned()
                    } else {
                        said
                    };
                    Ok(json!({"world": body["world"], "presence": said}))
                }
                "souls" => {
                    // As host.mjs: what the world's health.json counts, and its age.
                    let health = std::fs::read(folder()?.join("health.json"))
                        .ok()
                        .and_then(|b| serde_json::from_slice::<Json>(&b).ok())
                        .unwrap_or_default();
                    let at = health["at_unix_ms"].as_u64();
                    let now = crate::accounts::serve::now() * 1000;
                    Ok(
                        json!({"world": body["world"], "souls": health["souls"], "activities": health["activities"],
                        "at_unix_ms": at, "age_ms": at.map(|a| now.saturating_sub(a))}),
                    )
                }
                "request" => {
                    let request = body["request"].as_str().ok_or("host-request-invalid")?;
                    self.requests
                        .lock()
                        .unwrap()
                        .push((machine.to_owned(), request.to_owned()));
                    self.records.lock().unwrap().push(body["create"].clone());
                    self.bodies.lock().unwrap().push(body.clone());
                    Ok(json!({"request": request, "accepted": true}))
                }
                "status" => {
                    let key = (
                        machine.to_owned(),
                        body["name"].as_str().unwrap_or_default().to_owned(),
                    );
                    Ok(match self.placed.lock().unwrap().get(&key) {
                        Some((lineage, request, instance, creator))
                            if body["lineage"] == *lineage =>
                        {
                            json!({"state": "placed", "request": request, "instance": instance, "creator": creator,
                                "port": 7500, "route": {"stream": format!("/s/w/{instance}/views/v1/"),
                                "history": format!("/s/w/{instance}/history/")}})
                        }
                        _ => json!({"state": "none"}),
                    })
                }
                "route" => {
                    let name = body["name"].as_str().ok_or("host-body-invalid")?.to_owned();
                    self.routes
                        .lock()
                        .unwrap()
                        .insert((machine.to_owned(), name), body.clone());
                    Ok(json!({"name": body["name"], "machine": body["machine"], "written": true}))
                }
                "facts" => Ok(json!({"facts": "machine-facts/1 stand-in",
                    "slice": self.slices.lock().unwrap().get(machine).cloned().unwrap_or(Json::Null)})),
                _ => Err("host-verb-unknown".into()),
            }
        }

        /// Places `name` on `machine` as its placement would: its world folder made, its status ready.
        pub fn place(
            &self,
            machine: &str,
            name: &str,
            lineage: &str,
            request: &str,
            instance: &str,
            creator: &str,
        ) {
            std::fs::create_dir_all(self.roots[machine].join("worlds").join(instance)).unwrap();
            self.placed.lock().unwrap().insert(
                (machine.to_owned(), name.to_owned()),
                (
                    lineage.to_owned(),
                    request.to_owned(),
                    instance.to_owned(),
                    creator.to_owned(),
                ),
            );
        }
    }

    /// Hosts whose machines are `machines` (name, folder of world folders, accepts), this one the first.
    pub fn hosts(machines: &[(&str, &Path, bool)]) -> (Hosts, Arc<StandIn>) {
        let stand_in = Arc::new(StandIn {
            roots: machines
                .iter()
                .map(|(n, r, _)| ((*n).to_owned(), r.to_path_buf()))
                .collect(),
            ..StandIn::default()
        });
        let answer = stand_in.clone();
        let call: Call =
            Arc::new(move |machine, verb, body, within| answer.answer(machine, verb, body, within));
        let listed = machines
            .iter()
            .map(|(n, _, a)| ((*n).to_owned(), *a))
            .collect();
        (Hosts::new(machines[0].0, listed, call), stand_in)
    }

    /// One machine, `here`, whose world folders are under `root`.
    pub fn here(root: &Path) -> Hosts {
        hosts(&[("here", root, true)]).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_that_does_not_answer_fails_at_once_until_it_answers_again() {
        let root = std::env::temp_dir().join(format!(
            "souls-host-{}-{}",
            std::process::id(),
            crate::accounts::serve::now()
        ));
        let (hosts, stand_in) = stand_in::hosts(&[("m1", &root, false), ("m2", &root, true)]);
        stand_in.stopped.lock().unwrap().insert("m2".into());
        let body = json!({"name": "lab", "lineage": "0".repeat(32)});
        assert_eq!(
            hosts.call(Some("m2"), "status", &body),
            Err(UNREACHABLE.into())
        );
        assert!(hosts.down(Some("m2")) && !hosts.down(None));
        assert_eq!(
            hosts.call(Some("m2"), "status", &body),
            Err(UNREACHABLE.into())
        );
        assert!(
            hosts.call(None, "status", &body).is_ok(),
            "the other machine is served"
        );
        stand_in.stopped.lock().unwrap().clear();
        // #7736: the probe may have asked before the restart (its ask then waits out the limit, and it asks again a
        // moment later) or after it; either way the test waits for the probe to bring the machine back.
        assert!(
            hosts.wait_up("m2", Duration::from_secs(60)),
            "the probe brings the machine back"
        );
        assert!(hosts.call(Some("m2"), "status", &body).is_ok());
        assert_eq!(
            hosts.call(Some("m3"), "status", &body),
            Err("host-machine-unlisted".into())
        );
    }

    #[test]
    fn the_machines_list_is_read_in_its_own_order_and_must_name_this_machine() {
        let dir = std::env::temp_dir().join(format!(
            "souls-machines-{}-{}",
            std::process::id(),
            crate::accounts::serve::now()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("machines.json");
        std::fs::write(
            &file,
            r#"{"schema":"souls/machines/1","machines":{
            "zeta":{"address":"10.0.0.1","memory_bytes":1,"accepts":false},
            "alpha":{"address":"10.0.0.2","memory_bytes":1,"accepts":true}}}"#,
        )
        .unwrap();
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        // As the install lays it, whatever this machine's umask (a group-writable list is refused).
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let uid = std::fs::metadata(&file).unwrap().uid();
        let read = |here| machines(&file, here, uid);
        let (here, listed) = read(Some("zeta")).unwrap().unwrap();
        assert_eq!(here, "zeta");
        assert_eq!(
            listed.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(),
            ["zeta", "alpha"]
        );
        assert!(read(Some("other")).is_err());
        assert_eq!(machines(&dir.join("none.json"), None, uid), Ok(None));
        assert!(
            machines(&file, Some("zeta"), uid + 1).is_err(),
            "another's list is refused"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

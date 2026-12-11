//! #7781 A1 and A2: the machine's stores back from the bucket alone (`ops stores-restore`). A stand-in machine runs
//! `directoryd` with its accounts, pairing and gateway tokens and the world list (an imported world registered in it)
//! and ships them, sealed, to a folder standing in for the bucket; a person signs in. The machine is then lost (killed,
//! its folder deleted). `stores-restore` writes the stores into an empty folder from the bucket and the recovery
//! passphrase alone, and `directoryd` started on them signs the same person in as the same account and lists the same
//! world. The bucket's files are byte for byte as before the restore, and a second restore into the now non-empty
//! folder is refused, changing nothing. No host, bucket or service is touched.
//!
//! `directoryd` is built into the same target folder as this test's `ops` (`cargo build -p directoryd`).
// A real process on the real clock: the wait for the copies is real time.
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use directoryd::backup::{Key, unpack};
use directoryd::directory::folder::Folder;
use directoryd::directory::store::Store;
use directoryd::worlds::list::register::{Imported, instance, principal, register};

const PASSPHRASE: &str = "a recovery passphrase for the test";

/// `ops` and `directoryd`, from one target folder.
fn programs() -> (PathBuf, PathBuf) {
    let ops = PathBuf::from(env!("CARGO_BIN_EXE_ops"));
    let bin = ops.parent().expect("a folder").to_path_buf();
    let profile = bin.file_name().and_then(|n| n.to_str()).unwrap_or("debug");
    let mut c = Command::new(option_env!("CARGO").unwrap_or("cargo"));
    c.args([
        "build",
        "-p",
        "directoryd",
        "--bin",
        "directoryd",
        "--locked",
        "--quiet",
        "--target-dir",
    ])
    .arg(bin.parent().expect("the target folder"))
    .current_dir(env!("CARGO_MANIFEST_DIR"));
    if profile == "release" {
        c.arg("--release");
    }
    assert!(
        c.status().expect("cargo runs").success(),
        "cargo build -p directoryd"
    );
    (ops, bin.join("directoryd"))
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("a scratch folder");
    d
}

/// Every file under `root`, by its path, with its bytes.
fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.insert(p.clone(), std::fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, &mut out);
    out
}

/// `directoryd` on loopback with the test sign-in, on the machine's stores under `root` (as a host's unit names
/// them), the world list in `root/worlds/directory`; `env` set for it. Its address.
fn directoryd(program: &Path, root: &Path, env: &[(&str, &str)]) -> (Child, String) {
    let d = root.join("directory");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::create_dir_all(root.join("templates")).unwrap();
    // The list reaches this machine's host agent by its key (#6591): a stand-in key, beside the machine's folder.
    let host_key = root.with_extension("host.key");
    std::fs::write(&host_key, "0".repeat(64)).unwrap();
    let mut c = Command::new(program);
    c.args([
        "--listen",
        "127.0.0.1:0",
        "--public-url",
        "http://127.0.0.1:8080",
        "--test-sign-in",
    ])
    .arg("--store")
    .arg(d.join("accounts.sqlite"))
    .arg("--pairing")
    .arg(d.join("pairing.sqlite"))
    .arg("--gateway-tokens")
    .arg(d.join("gateway-tokens"))
    .env("DIRECTORYD_WORLD_STORE", root.join("worlds/directory"))
    .env("DIRECTORYD_TEMPLATES", root.join("templates"))
    .env("DIRECTORYD_HOST_KEY", &host_key)
    .env_remove("SOULS_BACKUP_URL")
    .env_remove("SOULS_BACKUP_KEY_FILE")
    .env_remove("DIRECTORY_STORE_URL")
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    for (k, v) in env {
        c.env(k, v);
    }
    let mut child = c.spawn().expect("directoryd starts");
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let Some(addr) = line.trim().strip_prefix("listening on ").map(str::to_owned) else {
        panic!("directoryd did not start: {}", stop(child));
    };
    (child, addr)
}

fn stop(mut child: Child) -> String {
    let _ = child.kill();
    let _ = child.wait();
    let mut log = String::new();
    let _ = child.stderr.take().unwrap().read_to_string(&mut log);
    log
}

/// One HTTP request; the answer's status and body.
fn http(addr: &str, method: &str, path: &str, body: &str) -> (String, String) {
    let mut s = TcpStream::connect(addr).expect("connects");
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nhost: {addr}\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap_or((&out, ""));
    (head.get(9..12).unwrap_or("").to_owned(), body.to_owned())
}

/// The account the test sign-in gives `name`.
fn sign_in(addr: &str, name: &str) -> String {
    let (status, body) = http(
        addr,
        "POST",
        "/v1/account/test-sign-in",
        &format!(r#"{{"name":"{name}"}}"#),
    );
    assert_eq!(status, "200", "{body}");
    let at = body.find("\"account\":\"").expect("an account") + 11;
    body[at..].split('"').next().unwrap().to_owned()
}

fn stores_restore(ops: &Path, root: &Path, bucket: &Path, key_file: &Path) -> Output {
    Command::new(ops)
        .arg("stores-restore")
        .arg(root)
        .arg("--store")
        .arg(format!("folder:{}", bucket.display()))
        .env("SOULS_BACKUP_KEY_FILE", key_file)
        .env_remove("SOULS_BACKUP_URL")
        .output()
        .expect("ops runs")
}

#[test]
fn i7781_the_machines_stores_come_back_from_the_bucket_alone_and_directoryd_starts_on_them() {
    let (ops, program) = programs();
    let d = scratch("i7781");
    let (a, b, bucket, key_file) = (
        d.join("a"),
        d.join("b"),
        d.join("bucket"),
        d.join("recovery.key"),
    );
    std::fs::write(&key_file, format!("{PASSPHRASE}\n")).unwrap();

    // The stand-in machine: an imported world in its list, then directoryd shipping its stores each second.
    let (lineage, zone) = instance(&format!("{}-{}-0", "1".repeat(32), "e".repeat(32))).unwrap();
    register(
        &Folder::new(a.join("worlds/directory")),
        &Imported {
            name: "eden",
            label: "Eden",
            lineage,
            zone,
            creator: principal(&format!("{}:1", "2".repeat(32))).unwrap(),
            now: 1,
        },
    )
    .expect("registered");
    let url = format!("folder:{}", bucket.display());
    let key_text = key_file.display().to_string();
    let (child, addr) = directoryd(
        &program,
        &a,
        &[
            ("SOULS_BACKUP_URL", &url),
            ("SOULS_BACKUP_KEY_FILE", &key_text),
            ("SOULS_BACKUP_SHIP_S", "1"),
        ],
    );
    let account = sign_in(&addr, "Ada");
    let (status, listed) = http(&addr, "GET", "/v1/worlds", "");
    assert_eq!(status, "200", "{listed}");
    assert!(
        listed.contains("\"eden\""),
        "the machine lists its world: {listed}"
    );
    // The copies taken after Ada's sign-in: the account store's newest copy names her, and the others are there.
    let shipped = Folder::new(bucket.clone());
    let key = Key::from_passphrase(PASSPHRASE.as_bytes()).unwrap();
    let probe = d.join("probe.sqlite");
    let end = Instant::now() + Duration::from_secs(30);
    let ready = loop {
        let accounts = shipped.get("store/accounts").unwrap().is_some_and(|o| {
            let files = unpack(&key.open("store/accounts", &o.bytes).unwrap()).unwrap();
            std::fs::write(&probe, &files[0].1).unwrap();
            directoryd::accounts::store::Store::open(&probe)
                .and_then(|s| s.sign_in(directoryd::accounts::start::TEST_ISSUER, "Ada", 0))
                .is_ok_and(|x| x.account == account)
        });
        let others = ["store/pairing", "store/world-directory"]
            .iter()
            .all(|k| shipped.get(k).unwrap().is_some());
        if accounts && others {
            break true;
        }
        if Instant::now() > end {
            break false;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let log = stop(child);
    assert!(ready, "the stand-in shipped its stores: {log}");

    // The machine is lost.
    std::fs::remove_dir_all(&a).unwrap();
    let before = files(&bucket);

    // A2: a folder that is not empty is refused, and nothing in it changes.
    std::fs::create_dir_all(&b).unwrap();
    std::fs::write(b.join("kept"), "a machine's file").unwrap();
    let refused = stores_restore(&ops, &b, &bucket, &key_file);
    assert!(!refused.status.success());
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(said.contains("restore-folder-not-empty"), "{said}");
    assert_eq!(files(&b).len(), 1, "the folder is as it was");
    std::fs::remove_dir_all(&b).unwrap();

    // A1: restored into a folder that does not exist yet.
    let out = stores_restore(&ops, &b, &bucket, &key_file);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    println!("{said}{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{said}");
    // The world list's copy is keyed `store/world-directory`, as directoryd ships it, never as a world's.
    for s in ["accounts", "pairing", "gateway-tokens", "world-directory"] {
        assert!(
            said.contains(&format!("stores-restore: {s} (store/{s}): ")),
            "{s}: {said}"
        );
    }
    // A store the stand-in never shipped is said and skipped.
    assert!(
        said.contains(
            "stores-restore: placement-backup (store/placement-backup): no copy in the bucket"
        ),
        "{said}"
    );
    assert_eq!(
        files(&bucket),
        before,
        "the bucket is byte for byte as it was: the restore wrote nothing to it"
    );

    // directoryd on the restored stores, with no bucket: the same account, the same world list.
    let (child, addr) = directoryd(&program, &b, &[]);
    let again = sign_in(&addr, "Ada");
    let (status, relisted) = http(&addr, "GET", "/v1/worlds", "");
    let log = stop(child);
    assert_eq!(again, account, "Ada signs in as the same account: {log}");
    assert_eq!(status, "200", "{relisted}");
    assert!(
        relisted.contains("\"eden\""),
        "the restored list names the world: {relisted}"
    );
    // The restore leaves its folder as directoryd would: no stray file a restore would leave behind.
    assert!(
        !files(&b)
            .keys()
            .any(|p| p.extension().is_some_and(|x| x == "restoring")),
        "{:?}",
        files(&b).keys()
    );
    let _ = std::fs::remove_dir_all(&d);
}

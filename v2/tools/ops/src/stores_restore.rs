//! `ops stores-restore <root> [--store <bucket>]` (#7781): the machine's own stores, the ones not in a world's log and
//! not a world's own (the directory's accounts, pairing and gateway tokens, the world list and its records, the
//! placement backup, the operator's usage and health history: every line of `v2/tools/ops/stores.json` with no
//! `<world>` in its path), back from the bucket alone into an empty data folder. Runbook:
//! `v2/docs/runbook/restore-stores.md` ("Restoring").
//!
//! ```text
//! ops stores-restore <root> [--store <bucket>]
//! ```
//!
//! - `<root>` is the machine's data folder (`/var/lib/souls` on a host): each store is written to its list path under
//!   it (`directory/accounts.sqlite`, `worlds/directory/`, ...). It must not exist or be empty: a restore never writes
//!   over a machine's stores. A refusal after it began takes away what it wrote.
//! - The bucket is `--store`, else `$SOULS_BACKUP_URL` (`folder:<path>` or the offsite bucket's URL, its keys from
//!   `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`). Every call is a read: the store is wrapped so a write or a
//!   delete is refused (`restore-read-only`), and a read-only key is enough.
//! - The copies are sealed under the recovery passphrase: the file `$SOULS_BACKUP_KEY_FILE` names (its first line),
//!   given to the restoring machine, never taken from the lost one's disk. A store with no copy in the bucket is said
//!   and skipped.
//!
//! A world's own stores (its words, tokens, uploads, facts, world.json, generation) come back with its folder, by `ops world-restore`.
//! Prints one line per store, then `stores-restore: <n> stores, <bytes> bytes, in <ms> ms`. It starts nothing:
//! `directoryd` is then started on the restored files (`--store <root>/directory/accounts.sqlite --pairing
//! <root>/directory/pairing.sqlite --gateway-tokens <root>/directory/gateway-tokens`, `DIRECTORYD_WORLD_STORE=
//! <root>/worlds/directory`).

use std::path::{Path, PathBuf};

use archive::{R, refuse};
use backup::{Bucket, Entry, Key, URL_ENV, checked_in, object_key, resolve};

use crate::world_restore::ReadOnly;

const USAGE: &str = "ops stores-restore <root> [--store <bucket>]";

/// `ops stores-restore ...`. A refusal after the folder is begun takes away what it wrote (it was empty or absent).
pub fn run(args: &[String]) -> R<()> {
    let Some(root) = args
        .first()
        .filter(|a| !a.starts_with("--"))
        .map(PathBuf::from)
    else {
        return refuse("usage", USAGE);
    };
    let existed = match std::fs::read_dir(&root).map(|mut d| d.next().is_none()) {
        Ok(false) => {
            return refuse(
                "restore-folder-not-empty",
                format!(
                    "{}: a restore never writes over a machine's stores",
                    root.display()
                ),
            );
        }
        Ok(true) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return refuse("io", format!("{}: {e}", root.display())),
    };
    let out = restore(args, &root);
    if out.is_err() {
        if existed {
            for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
                let p = e.path();
                let _ = std::fs::remove_dir_all(&p).or_else(|_| std::fs::remove_file(&p));
            }
        } else {
            let _ = std::fs::remove_dir_all(&root);
        }
    }
    out
}

#[allow(clippy::disallowed_methods)] // Operations: how long a restore took is wall time.
fn restore(args: &[String], root: &Path) -> R<()> {
    let t0 = std::time::Instant::now();
    let spec = args
        .iter()
        .position(|a| a == "--store")
        .and_then(|k| args.get(k + 1))
        .cloned()
        .or_else(|| std::env::var(URL_ENV).ok().filter(|v| !v.trim().is_empty()));
    let Some(spec) = spec else {
        return refuse(
            "usage",
            format!("{USAGE}: no bucket (--store or ${URL_ENV})"),
        );
    };
    let bucket = ReadOnly(Bucket::from_spec(&spec)?.for_world());
    let key = Key::from_env().transpose()?;
    // The machine's lines: `resolve` with no worlds leaves out every `<world>` line and O3's. Each at its path under
    // the root, absolute, as the programs that ship them name them: their copies are keyed `store/<name>` (a relative
    // `worlds/directory/` would read as a world's, `store/worlds/directory/...`, where the world list never is).
    std::fs::create_dir_all(root).or_else(|e| refuse("io", format!("{}: {e}", root.display())))?;
    let root =
        &std::path::absolute(root).or_else(|e| refuse("io", format!("{}: {e}", root.display())))?;
    let stores: Vec<Entry> = resolve(&checked_in()?, &[])
        .into_iter()
        .map(|e| Entry {
            path: root.join(&e.path).to_string_lossy().into_owned(),
            ..e
        })
        .collect();
    let restored = backup::restore(&bucket, key.as_ref(), &stores, root, "")?;
    let mut bytes = 0;
    for e in &stores {
        match restored.iter().find(|r| r.name == e.name) {
            Some(r) => {
                bytes += r.bytes;
                println!(
                    "stores-restore: {} ({}): {} files, {} bytes, to {}",
                    e.name,
                    object_key(e),
                    r.files,
                    r.bytes,
                    r.path.strip_prefix(root).unwrap_or(&r.path).display()
                );
            }
            None => println!(
                "stores-restore: {} ({}): no copy in the bucket",
                e.name,
                object_key(e)
            ),
        }
    }
    println!(
        "stores-restore: {} stores, {bytes} bytes, in {} ms",
        restored.len(),
        t0.elapsed().as_millis()
    );
    Ok(())
}

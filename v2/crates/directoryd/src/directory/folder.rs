//! An object store in a folder, for one machine with no object store (a test machine, a laptop): each object a file
//! at its key, its ETag the SHA-256 of its bytes. A conditional write holds an exclusive lock on its key's lock file
//! ([`LOCKS`]) from its read to its rename, so its condition holds across processes too (O9, #2828: two processes
//! on one machine stand in for two machines, and the directory's claim is decided here); a fleet uses the real store
//! ([`super::s3::S3`]). As in an object store, writes of different keys never wait for each other (#8031): one lock for
//! the whole folder made a world's archiver wait out its shipper's and its stream backup's slow durable writes. Moved
//! here from `supervisor` (O20b, #3523), so the directory's own program can ship its stores to a folder too;
//! `supervisor::folder` names it still.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use super::store::{Object, R, Store, When, refuse};
use replica::encode::to_hex;
use replica::ids::sha256;

/// The folder's lock files, beside its keys: a key's conditional write holds the one its key's SHA-256 names
/// ([`lock_name`]). The first three hex digits of it, so at most 4,096 files however many keys the folder holds; two
/// keys share one only by chance, one in 4,096.
pub const LOCKS: &str = ".locks";

/// The lock file of `key`'s conditional writes, under the folder ([`LOCKS`]).
pub fn lock_name(key: &str) -> String {
    format!("{LOCKS}/{}", &to_hex(&sha256(key.as_bytes()))[..3])
}

pub struct Folder {
    root: PathBuf,
    reachable: AtomicBool,
}

impl Folder {
    /// The folder at `root`, made if it is not there.
    pub fn new(root: PathBuf) -> Folder {
        let _ = std::fs::create_dir_all(&root);
        Folder {
            root,
            reachable: AtomicBool::new(true),
        }
    }

    /// Takes the folder out of reach (and back), as a store out of reach is: every call is then refused.
    pub fn set_reachable(&self, reachable: bool) {
        self.reachable.store(reachable, Ordering::SeqCst);
    }

    /// Every key under `prefix`, in order (the bucket's names).
    pub fn keys(&self, prefix: &str) -> Vec<String> {
        fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for e in entries.flatten() {
                let path = e.path();
                if dir == root && e.file_name() == LOCKS {
                    continue;
                }
                if path.is_dir() {
                    walk(root, &path, out);
                } else if let Ok(rel) = path.strip_prefix(root) {
                    let key = rel.to_string_lossy().into_owned();
                    if !key.starts_with('.') && !key.ends_with(".new") {
                        out.push(key);
                    }
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.root, &self.root, &mut out);
        out.retain(|k| k.starts_with(prefix));
        out.sort();
        out
    }

    fn reach(&self) -> R<()> {
        if self.reachable.load(Ordering::SeqCst) && self.root.is_dir() {
            Ok(())
        } else {
            refuse("store-unreachable", format!("{}", self.root.display()))
        }
    }
}

impl Store for Folder {
    fn get(&self, key: &str) -> R<Option<Object>> {
        self.reach()?;
        match std::fs::read(self.root.join(key)) {
            Ok(bytes) => Ok(Some(Object {
                etag: to_hex(&sha256(&bytes)),
                bytes,
            })),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => refuse("store-error", format!("{key}: {e}")),
        }
    }

    fn put(&self, key: &str, bytes: &[u8], when: When) -> R<String> {
        self.reach()?;
        // Held until this function returns: no other process writes this key between our read and our rename.
        let name = lock_name(key);
        let lock = std::fs::create_dir_all(self.root.join(LOCKS))
            .and_then(|()| {
                std::fs::OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(self.root.join(&name))
            })
            .and_then(|f| f.lock().map(|()| f));
        let _lock = match lock {
            Ok(f) => f,
            Err(e) => return refuse("store-error", format!("{name}: {e}")),
        };
        let now = self.get(key)?.map(|o| o.etag);
        match (when, now.as_deref()) {
            (When::Absent, None) => {}
            (When::Is(e), Some(n)) if e == n => {}
            _ => {
                return refuse(
                    "precondition-failed",
                    format!("{key}: asked {when:?}, the folder holds {now:?}"),
                );
            }
        }
        let path = self.root.join(key);
        // `.new` after the whole name: keys that differ only past a dot (`a/b`, `a/b.x`) never share one.
        let tmp = {
            let mut name = path.clone().into_os_string();
            name.push(".new");
            PathBuf::from(name)
        };
        let wrote = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| crate::durable::replace(&path, &tmp, bytes));
        match wrote {
            Ok(()) => Ok(to_hex(&sha256(bytes))),
            Err(e) => refuse("store-error", format!("{key}: {e}")),
        }
    }

    fn list(&self, prefix: &str) -> R<Vec<String>> {
        self.reach()?;
        Ok(self.keys(prefix))
    }

    fn delete(&self, key: &str) -> R<()> {
        self.reach()?;
        match std::fs::remove_file(self.root.join(key)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => refuse("store-error", format!("{key}: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #8031: a key's conditional write waits for a write of its own key only, never for another key's, as in an
    /// object store: a slow durable write of one key held the whole folder's lock and stalled every other writer.
    #[test]
    fn a_write_waits_for_its_own_keys_lock_only() {
        let dir =
            std::env::temp_dir().join(format!("directoryd-folder-locks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = std::sync::Arc::new(Folder::new(dir.clone()));
        let (held, other) = ("held", "other");
        assert_ne!(
            lock_name(held),
            lock_name(other),
            "the two keys' locks differ"
        );
        // Another process's write of `held`, mid-way: its lock is taken.
        std::fs::create_dir_all(dir.join(LOCKS)).unwrap();
        let lock = std::fs::File::create(dir.join(lock_name(held))).unwrap();
        lock.lock().unwrap();
        store
            .put(other, b"one", When::Absent)
            .expect("another key is written meanwhile");
        let (tx, rx) = std::sync::mpsc::channel();
        let writer = {
            let store = std::sync::Arc::clone(&store);
            std::thread::spawn(move || tx.send(store.put(held, b"two", When::Absent)).unwrap())
        };
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(300))
                .is_err(),
            "the held key's write waits"
        );
        lock.unlock().unwrap();
        rx.recv()
            .unwrap()
            .expect("and is written once the lock is free");
        writer.join().unwrap();
        assert_eq!(
            store.keys(""),
            ["held", "other"],
            "the lock files are not keys"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

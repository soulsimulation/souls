//! A world's uploads (G6, #2747): the store by hash, each upload's record, the upload call and the gate a place
//! passes.
//!
//! - **By reference (T8, `v2/docs/audience.md` rule 6):** an upload is kept apart under a minted reference, and a thing
//!   names it as `{21: id}`. The record says which bytes, by their `souls/upload/1` hash. The store keeps records,
//!   never bytes (#6583): [`Store::upload`] hands the checked bytes back once, and its caller keeps them once per
//!   hash (the gateway in the world's uploads folder). Removing deletes the bytes and lists the reference for
//!   redaction (W9's button).
//! - **A record's state** is allowed, held, hidden or removed. Only an allowed upload is served or placed.
//! - **Hide and show (#3698):** the world's creator hides an allowed upload: it stops being served and placed, and its
//!   bytes and reference are kept, so showing it again makes it allowed as before. Only an allowed upload is hidden
//!   and only a hidden one shown (`upload.not-allowed`, `upload.not-hidden`); a held upload waits for its release.
//! - **Per world:** at most [`WorldLimits::default`]'s 2,000 uploads and 500 MB (`upload.world-count`,
//!   `upload.world-bytes`), counted once per hash: a file already kept adds nothing. What the world held before this
//!   store started is counted in with [`Store::counting`], so a limit holds across a restart.
//! - **The upload call** is the creator's, as G1's gate checks an edit (`upload.not-the-creator`): one call takes the
//!   file and answers with the reference or the refusal. Check (in a child), hold point, store.
//! - **The place gate:** [`placeable`] runs beside G1's check on every edit. A placed or set value that is a
//!   reference to an upload must name an allowed one (`upload.not-placeable`). It names no kind.

use crate::check::{Checked, Format, Refused};
use crate::child::Checker;
use crate::hold::{CLASSIFY_WITHIN, Classifier, NoClassifier, Verdict, judge};
use replica::audience::reference;
use replica::edit::{Edit, Op};
use replica::effects::Actor;
use replica::ids::{Hash, Id, Minter};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// Where an upload stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Allowed,
    /// Kept, neither served nor placeable until released; the hold point's reason.
    Held(String),
    /// Hidden by the world's creator: kept, neither served nor placeable until shown again.
    Hidden,
    Removed,
}

/// One upload: the bytes it names by hash, what they are, and where it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub hash: Hash,
    pub format: Format,
    pub bytes: u64,
    pub state: State,
}

/// A world's limits on its uploads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldLimits {
    pub count: u64,
    pub bytes: u64,
}

impl Default for WorldLimits {
    /// 2,000 files and 500 MB: one world's uploads cannot take the disk every world's log shares (about 160 models of
    /// the largest size allowed).
    fn default() -> WorldLimits {
        WorldLimits {
            count: 2_000,
            bytes: 500_000_000,
        }
    }
}

/// What the upload call answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    /// The reference a thing names, `{21: id}`.
    pub reference: Id,
    pub hash: Hash,
    pub state: State,
}

/// A world's uploads and how they are taken.
pub struct Store {
    pub creator: Id,
    pub checker: Checker,
    pub classifier: Arc<dyn Classifier>,
    pub classify_within: Duration,
    pub limits: WorldLimits,
    minter: Minter,
    /// Every file the world holds, by its hash as the uploads folder names it (`1220` and 64 hex digits), with its
    /// size: what the limits count, once per hash.
    counted: BTreeMap<String, u64>,
    /// The sum of `counted`'s sizes.
    counted_bytes: u64,
    records: BTreeMap<Id, Record>,
}

fn refuse<T>(
    code: &'static str,
    measured: Option<u64>,
    limit: Option<u64>,
    detail: String,
) -> Result<T, Refused> {
    Err(Refused {
        code,
        measured,
        limit,
        detail,
    })
}

impl Store {
    /// An empty store for `creator`'s world, minting references with `minter`, with no classifier plugged in.
    pub fn new(creator: Id, minter: Minter, checker: Checker) -> Store {
        Store {
            creator,
            checker,
            classifier: Arc::new(NoClassifier),
            classify_within: CLASSIFY_WITHIN,
            limits: WorldLimits::default(),
            minter,
            counted: BTreeMap::new(),
            counted_bytes: 0,
            records: BTreeMap::new(),
        }
    }

    /// Counts a file the world already holds, `bytes` long, named by `hash` (`1220` and 64 hex digits): it counts
    /// against the limits and a later upload of the same hash adds nothing. A hash counted already adds nothing.
    pub fn counting(&mut self, hash: String, bytes: u64) {
        if let std::collections::btree_map::Entry::Vacant(e) = self.counted.entry(hash) {
            e.insert(bytes);
            self.counted_bytes += bytes;
        }
    }

    /// What the limits count now: files, and their bytes.
    pub fn used(&self) -> WorldLimits {
        WorldLimits {
            count: self.counted.len() as u64,
            bytes: self.counted_bytes,
        }
    }

    /// The upload call: `actor` sends `file`; the answer is the reference and the checked bytes, handed over once for
    /// the caller to keep, or the refusal (see the module's notes). A refused or rejected file counts nothing.
    pub fn upload(&mut self, actor: Actor, file: &[u8]) -> Result<(Receipt, Vec<u8>), Refused> {
        if actor != Actor::Creator(self.creator) {
            return refuse(
                "upload.not-the-creator",
                None,
                None,
                "only the world's creator uploads to it".into(),
            );
        }
        let checked = self.checker.check(file).result?;
        let key = checked.hash.to_string();
        let len = checked.bytes.len() as u64;
        // A file the world holds already counts once.
        let new = !self.counted.contains_key(&key);
        let count = self.counted.len() as u64 + 1;
        if new && count > self.limits.count {
            return refuse(
                "upload.world-count",
                Some(count),
                Some(self.limits.count),
                format!("{count} uploads, over {}", self.limits.count),
            );
        }
        let bytes = self.counted_bytes + len;
        if new && bytes > self.limits.bytes {
            return refuse(
                "upload.world-bytes",
                Some(bytes),
                Some(self.limits.bytes),
                format!("{bytes} bytes of uploads, over {}", self.limits.bytes),
            );
        }
        let checked = Arc::new(checked);
        let state = match judge(
            self.classifier.clone(),
            checked.clone(),
            self.classify_within,
        ) {
            Verdict::Allow => State::Allowed,
            Verdict::Hold(why) => State::Held(why),
            Verdict::Reject(why) => return refuse("upload.rejected", None, None, why),
        };
        let reference = self
            .minter
            .mint()
            .or_else(|e| refuse("upload.ids-exhausted", None, None, e.to_string()))?;
        let Checked { hash, format, .. } = *checked;
        self.counting(key, len);
        self.records.insert(
            reference,
            Record {
                hash,
                format,
                bytes: len,
                state: state.clone(),
            },
        );
        // The classifier's thread may still hold the check (past its time, or not yet ended); then the bytes are
        // copied once, and the copy goes when the caller lets it go.
        let bytes = Arc::try_unwrap(checked).map_or_else(|c| c.bytes.clone(), |c| c.bytes);
        Ok((
            Receipt {
                reference,
                hash,
                state,
            },
            bytes,
        ))
    }

    /// The creator hides an allowed upload (see the module's notes); answers its record.
    pub fn hide(&mut self, actor: Actor, reference: Id) -> Result<&Record, Refused> {
        self.switch(
            actor,
            reference,
            State::Allowed,
            State::Hidden,
            "upload.not-allowed",
        )
    }

    /// The creator shows a hidden upload again; answers its record.
    pub fn show(&mut self, actor: Actor, reference: Id) -> Result<&Record, Refused> {
        self.switch(
            actor,
            reference,
            State::Hidden,
            State::Allowed,
            "upload.not-hidden",
        )
    }

    fn switch(
        &mut self,
        actor: Actor,
        reference: Id,
        from: State,
        to: State,
        code: &'static str,
    ) -> Result<&Record, Refused> {
        if actor != Actor::Creator(self.creator) {
            return refuse(
                "upload.not-the-creator",
                None,
                None,
                "only the world's creator hides or shows its uploads".into(),
            );
        }
        let Some(r) = self.records.get_mut(&reference) else {
            return refuse(
                "upload.missing",
                None,
                None,
                format!("no upload {reference:?}"),
            );
        };
        if r.state != from {
            return refuse(
                code,
                None,
                None,
                format!("upload {reference:?} is {:?}", r.state),
            );
        }
        r.state = to;
        Ok(r)
    }

    pub fn record(&self, reference: Id) -> Option<&Record> {
        self.records.get(&reference)
    }
}

/// The place gate (see the module's notes): every placed or set value in `edit` that is a reference to an upload in
/// `store` must name an allowed one. Runs beside `replica::edit::check`; a refusal names the operation.
pub fn placeable(edit: &Edit, store: &Store) -> Result<(), replica::edit::Refused> {
    for (i, op) in edit.ops.iter().enumerate() {
        let values: Vec<_> = match op {
            Op::Place { fields, .. } => fields.values().collect(),
            Op::Set { to, .. } => vec![to],
            _ => continue,
        };
        for v in values {
            let Some(id) = reference(v) else { continue };
            match store.record(id).map(|r| &r.state) {
                None | Some(State::Allowed) => {}
                Some(state) => {
                    return Err(replica::edit::Refused {
                        op: Some(i),
                        name: "upload.not-placeable",
                        detail: format!("upload {id:?} is {state:?}"),
                    });
                }
            }
        }
    }
    Ok(())
}

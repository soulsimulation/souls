//! A running world's library entries brought up to a release's (`worldd entries plan|stage`).
//!
//! `worldd seed` copies the entries it is given into the world's folder (`<world>/entries/`, one `<kind>.json` each,
//! after C13's stand-point repair) and every start reads them from there ([`crate::serve`]'s module notes). Nothing
//! after the seed wrote them again, so a release's content fix never reached a world that was not reseeded. This is
//! that step, for the release's move (`v2/tools/ops/release/release.sh`):
//!
//! `worldd entries plan|stage --dir <world folder> --kinds <the release's content/kinds>`
//!
//! - An entry of the world whose kind the release has, repaired as the seed repairs it against the world's own facts,
//!   is changed when its text differs. One the release lacks is the world's own and is kept. One only the release has
//!   is added (#4954), as `<namespace>.<name>.json` as a seed writes it: the release's library is every world's, so a
//!   new Soul Action reaches a running world with the release, no reseed. The world's header is fixed for its life, so
//!   its next start defines the added kinds in its history, as a creator's kinds are (`serve::added_kinds`, the
//!   engine's first tick), and its log before them replays unchanged. The library's names are the shared names (its
//!   namespace, `eden:` today, is in every pin, role and link of every world, so it is not renamed; a Soul is offered
//!   an action by its plain name): a world's own entry of the same name in its own namespace overrides one, which is
//!   then not added.
//! - A fork (a world made from a template, `worldd fork`) is brought up for added kinds only (#6802): its `boot` and
//!   its header are written once, at the fork, and pin the entries it was made with, so an entry it has is never
//!   changed, whatever the release holds (listed as kept), and one of a kind its header already pins by some revision
//!   (from its facts) is not added. One only the release has is added as for a seeded world; its start takes an entry
//!   `boot` does not name as an added kind (`serve`'s fork check) and defines it in its history (`serve::added_kinds`).
//!   The rehearsal below holds for it too, and any pin of its header the build would leave with no definition refuses
//!   it (`entries.kind-unpaired`): a fork serves only under every pin its header holds.
//! - A change is held, by name, where the world's state may no longer fit it: a state field gone
//!   (`entries.state-removed`), given another number or type (`entries.state-retyped`), an enum value gone
//!   (`entries.state-value-removed`), an int's range narrowed (`entries.state-narrowed`), a slot gone, renumbered or
//!   admitting less (`entries.slot-removed`, `entries.slot-renumbered`, `entries.slot-narrowed`), a role gone
//!   (`entries.role-removed`) or another owner (`entries.owner-changed`). The world keeps its own entry of that kind,
//!   so what holds it keeps its rules, and the release's other changes and added kinds are staged (#7412: one held
//!   change kept fourteen new library kinds out of production Eden on 0.159).
//! - A world is refused where, built from its facts with the staged entries under its own header (as a start builds
//!   it, [`crate::serve`]'s `adopt`), it would not build (`entries.build-refused`) or would leave a revision it pins of
//!   a changed or added kind with no definition (`entries.kind-unpaired`). A world that keeps no header (seeded before
//!   K16) is refused `entries.header-missing`: its start would rebuild the header and refuse the log.
//! - The code hatches' modules the release's changed and added entries name (`"hatch": {"module": "prov-1220<hex>"}`,
//!   #3713) go with them (#7616): one the world's `hatches/` lacks is taken from the release's `.wasm` files by its hash, as
//!   a seed ships them, and `stage` installs it there (`hatch <module>` in the log), so a world that takes a new entry
//!   with a hatch can run it at its next start instead of refusing every act `hatch-module-missing`. A module named
//!   that the release ships no file of that hash for, or whose file does not load, is refused by name
//!   (`entries.hatch-unshipped`, `entries.hatch-refused`) and nothing is installed or staged.
//! - One refusal and nothing of that world is staged. `plan` changes nothing. `stage` writes the world's whole
//!   entries with the changes as `<world>/entries.next` (built beside it, then renamed in; owned as `entries/` is),
//!   and never touches `entries/` itself: the release's `deploy` rehearses the new build on `entries.next` and swaps it
//!   in between the pin and the restart (`supervisor::deploy::swap_entries`), so the build that reads the new entries
//!   is the one that was checked with them. With nothing to change it removes a stale `entries.next`. Every line
//!   printed is the log: `entries: <world>: change <kind> <old>..<new>`, with the entry's SHA-256 (first 12 hex)
//!   before and after, `entries: <world>: add <kind> <new>`, `kept: entries.<name>: <world>: <kind>: <why>` (a held
//!   change, one line per reason), or `refused: entries.<name>: <world>: <why>`.
//!
//! Exits 0 when the world has changes (staged), held ones only, or nothing to change, 3 when refused, 1 on an error.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use replica::encode::to_hex;
use replica::ids::sha256;
use replica::rules::json::{self, Value as Json};
use replica::world_model::plain;

use supervisor::deploy::ENTRIES_NEXT;

use crate::serve;

type R<T> = Result<T, String>;

/// One entry the release changes: its file in the world's folder, the world's entry and the release's.
pub(crate) struct Change {
    pub kind: String,
    pub path: PathBuf,
    pub old: Json,
    pub new: Json,
}

/// What `plan` found for one world.
#[derive(Default)]
pub(crate) struct Plan {
    pub changes: Vec<Change>,
    pub unchanged: usize,
    /// The world's own entries, which the release has no entry of.
    pub own: Vec<String>,
    /// The release's entries of kinds the world has none of, each with the release's entry: added.
    pub added: Vec<(String, Json)>,
    /// The release's entries a world's own entry of the same name (in its own namespace) overrides: not added.
    pub overridden: Vec<String>,
    /// The world's own entries a release change of would not fit its state, each `entries.<name>: <kind>: <why>`:
    /// kept as they are, the rest staged (#7412).
    pub held: Vec<String>,
    /// `entries.<name>: <kind>: <why>` each: nothing of the world is staged.
    pub refused: Vec<String>,
    /// A fork's entries the release has another revision of (#6802): its `boot` pins them, so they are kept as they are.
    pub pinned: Vec<String>,
    /// The release's entries of kinds a fork's header pins already, by some revision (from its facts): not added.
    pub in_header: Vec<String>,
    /// Why nothing was looked at: no entries.
    pub kept: Option<&'static str>,
    /// The hatch modules the staged entries name that the world's `hatches/` lacks, each with the release's file of
    /// its hash: installed by `stage` (#7616).
    pub hatches: Vec<(String, PathBuf)>,
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

fn arg<'a>(args: &'a [String], name: &str) -> Option<&'a String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|k| args.get(k + 1))
}

/// An entry's revision as the log names it: the first 12 hex of its text's SHA-256.
fn rev(v: &Json) -> String {
    to_hex(&sha256(v.to_json().as_bytes()))[..12].to_owned()
}

/// The world's `souls-entry/1` files, by kind, each with its path (as [`serve::entries`] reads them).
fn world_entries(dir: &Path, out: &mut BTreeMap<String, (PathBuf, Json)>) -> R<()> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(io(dir))?
        .filter_map(|e| Some(e.ok()?.path()))
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            world_entries(&p, out)?;
        } else if p.extension().is_some_and(|x| x == "json") {
            let text = std::fs::read_to_string(&p).map_err(io(&p))?;
            let Ok(v) = json::parse(&text) else { continue };
            if v.get("format").and_then(Json::str) != Some("souls-entry/1") {
                continue;
            }
            if let Some(kind) = v.get("kind").and_then(Json::str) {
                out.insert(kind.to_owned(), (p.clone(), v.clone()));
            }
        }
    }
    Ok(())
}

fn obj<'a>(v: &'a Json, key: &str) -> &'a [(String, Json)] {
    v.get(key).and_then(Json::obj).unwrap_or(&[])
}

fn int(v: &Json, key: &str) -> Option<i128> {
    match v.get(key) {
        Some(Json::Int(n)) => Some(*n),
        _ => None,
    }
}

/// Why the world's state may no longer fit `new` where it fitted `old`, each `entries.<name>: <kind>: <why>`.
pub(crate) fn unfit(kind: &str, old: &Json, new: &Json) -> Vec<String> {
    let mut out = Vec::new();
    let (oo, no) = (
        old.get("owner").and_then(Json::str),
        new.get("owner").and_then(Json::str),
    );
    if oo != no {
        out.push(format!(
            "entries.owner-changed: {kind}: owner {} is now {}",
            oo.unwrap_or("none"),
            no.unwrap_or("none")
        ));
    }
    let new_state = obj(new, "state");
    for (field, was) in obj(old, "state") {
        let Some((_, now)) = new_state.iter().find(|(f, _)| f == field) else {
            out.push(format!(
                "entries.state-removed: {kind}: state field {field} is gone, and things may hold it"
            ));
            continue;
        };
        let ty = |v: &Json| v.get("type").and_then(Json::str).map(str::to_owned);
        if int(was, "n") != int(now, "n") || ty(was) != ty(now) {
            out.push(format!(
                "entries.state-retyped: {kind}: state field {field} was n {} {}, now n {} {}",
                int(was, "n").map_or("none".into(), |n| n.to_string()),
                ty(was).unwrap_or_default(),
                int(now, "n").map_or("none".into(), |n| n.to_string()),
                ty(now).unwrap_or_default()
            ));
            continue;
        }
        let values = |v: &Json| -> Vec<String> {
            v.get("values")
                .and_then(Json::arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(|x| x.str().map(str::to_owned))
                .collect()
        };
        let kept = values(now);
        for v in values(was).iter().filter(|v| !kept.contains(v)) {
            out.push(format!(
                "entries.state-value-removed: {kind}: state field {field} no longer has value {v}"
            ));
        }
        let narrowed = |key: &str, lower: bool| match (int(was, key), int(now, key)) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(a), Some(b)) => (lower && b > a) || (!lower && b < a),
        };
        if narrowed("min", true) || narrowed("max", false) {
            out.push(format!(
                "entries.state-narrowed: {kind}: state field {field}'s range narrowed, and things may hold a value \
                 outside it"
            ));
        }
    }
    // Slots are numbered in the entry's order (1, 2, ...): one gone or moved renumbers what a body or a thing holds.
    let new_slots = obj(new, "slots");
    for (k, (slot, was)) in obj(old, "slots").iter().enumerate() {
        match new_slots.iter().position(|(s, _)| s == slot) {
            None => out.push(format!(
                "entries.slot-removed: {kind}: slot {slot} is gone, and a body or thing may hold it"
            )),
            Some(at) if at != k => out.push(format!(
                "entries.slot-renumbered: {kind}: slot {slot} was number {}, now {}",
                k + 1,
                at + 1
            )),
            Some(at) => {
                if let Some(why) = slot_narrowed(was, &new_slots[at].1) {
                    out.push(format!(
                        "entries.slot-narrowed: {kind}: slot {slot} {why}, and a body or thing may hold it"
                    ));
                }
            }
        }
    }
    // An activity's members each hold a role: one gone leaves them holding nothing.
    let new_roles = obj(new, "roles");
    for (role, _) in obj(old, "roles") {
        if !new_roles.iter().any(|(r, _)| r == role) {
            out.push(format!(
                "entries.role-removed: {kind}: role {role} is gone, and an open activity's member may hold it"
            ));
        }
    }
    out
}

/// How slot `now` admits less than `was` did, if it does: what it admits, which kinds, how many, how large, or how
/// its places are arranged (#6479: a body held in one would be at a place the slot no longer has).
fn slot_narrowed(was: &Json, now: &Json) -> Option<String> {
    let text = |v: &Json, key: &str| v.get(key).map(Json::to_json);
    if text(was, "arrange") != text(now, "arrange") {
        return Some(format!(
            "arranged {}, now {}",
            text(was, "arrange").unwrap_or_else(|| "as a grid".into()),
            text(now, "arrange").unwrap_or_else(|| "as a grid".into())
        ));
    }
    if text(was, "admits") != text(now, "admits") {
        return Some(format!(
            "admits {}, now {}",
            text(was, "admits").unwrap_or_default(),
            text(now, "admits").unwrap_or_default()
        ));
    }
    let list = |v: &Json, key: &str| -> Option<Vec<String>> {
        Some(v.get(key)?.arr()?.iter().map(Json::to_json).collect())
    };
    match (list(was, "kinds"), list(now, "kinds")) {
        (None, Some(_)) => return Some("now admits only some kinds".into()),
        (Some(a), Some(b)) if a.iter().any(|k| !b.contains(k)) => {
            return Some("admits fewer kinds".into());
        }
        _ => {}
    }
    match (int(was, "most"), int(now, "most")) {
        (None, Some(_)) => return Some("now holds a most".into()),
        (Some(a), Some(b)) if b < a => return Some(format!("holds at most {b}, was {a}")),
        _ => {}
    }
    let size = |v: &Json| -> Option<Vec<i128>> {
        v.get("fits_mm")?
            .arr()?
            .iter()
            .map(|x| match x {
                Json::Int(n) => Some(*n),
                _ => None,
            })
            .collect()
    };
    match (size(was), size(now)) {
        (None, Some(_)) => Some("now fits only a size".into()),
        (Some(a), Some(b)) if a.len() != b.len() || a.iter().zip(&b).any(|(x, y)| y < x) => {
            Some("fits a smaller size".into())
        }
        _ => None,
    }
}

/// What `apply` would change in the world at `dir`, from the release's entries under `kinds`.
pub(crate) fn plan(dir: &Path, kinds: &Path) -> R<Plan> {
    let mut p = Plan::default();
    let meta_path = dir.join("world.json");
    let meta = json::parse(&std::fs::read_to_string(&meta_path).map_err(io(&meta_path))?)?;
    let fork = meta.get("fork") == Some(&Json::Bool(true));
    let mut world = BTreeMap::new();
    if dir.join("entries").is_dir() {
        world_entries(&dir.join("entries"), &mut world)?;
    }
    if world.is_empty() {
        p.kept = Some("no entries");
        return Ok(p);
    }
    let facts =
        std::fs::read_to_string(dir.join("facts.json")).map_err(io(&dir.join("facts.json")))?;
    // The release's entries as the seed would have written them for this world: C13's stand-point repair on its facts.
    let mut release = Vec::new();
    serve::entries(kinds, &mut release)?;
    if release.is_empty() {
        return Err(format!(
            "no souls-entry/1 entries under {}",
            kinds.display()
        ));
    }
    let _ = import_eden::clear_stand_points(&import_eden::load(&facts)?, &mut release);
    let release: BTreeMap<String, Json> = release.into_iter().collect();
    for (kind, (path, old)) in &world {
        match release.get(kind) {
            None => p.own.push(kind.clone()),
            Some(new) if new.to_json() == old.to_json() => p.unchanged += 1,
            // A fork's `boot` pins the entries it was made with: never changed, whatever the release holds (#6802).
            Some(_) if fork => p.pinned.push(kind.clone()),
            Some(new) => {
                let why = unfit(kind, old, new);
                if !why.is_empty() {
                    p.held.extend(why);
                    continue;
                }
                p.changes.push(Change {
                    kind: kind.clone(),
                    path: path.clone(),
                    old: old.clone(),
                    new: new.clone(),
                });
            }
        }
    }
    let header =
        match std::fs::read(dir.join("header")) {
            Ok(bytes) => Some(replica::effects::Header::read(&bytes).map_err(|e| {
                format!("{}: {}: {}", dir.join("header").display(), e.name, e.detail)
            })?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(io(&dir.join("header"))(e)),
        };
    // A fork's start takes an extra entry only of a kind its header pins by no revision, nor its activity
    // (`serve`'s fork check): one its facts already make is not added.
    let pinned = |kind: &str| {
        header.as_ref().is_some_and(|h| {
            h.kinds.iter().any(|k| {
                let p = plain(k.as_str());
                p == kind || p.strip_suffix("_activity") == Some(kind)
            })
        })
    };
    // A name without its namespace: a world's own entry of one overrides the library's.
    let bare = |k: &str| k.split_once(':').map_or(k, |(_, n)| n).to_owned();
    let own: Vec<String> = p.own.iter().map(|k| bare(k)).collect();
    for (kind, entry) in release.iter().filter(|(k, _)| !world.contains_key(*k)) {
        if own.contains(&bare(kind)) {
            p.overridden.push(kind.clone());
        } else if fork && pinned(kind) {
            p.in_header.push(kind.clone());
        } else {
            p.added.push((kind.clone(), entry.clone()));
        }
    }
    // The hatch modules the release's changed and added entries name (a world's own entries keep what they had).
    let mut named = BTreeSet::new();
    for entry in p
        .changes
        .iter()
        .map(|c| &c.new)
        .chain(p.added.iter().map(|(_, e)| e))
    {
        named_modules(entry, &mut named);
    }
    let (install, refused) = hatch_modules(&named, &dir.join("hatches"), kinds)?;
    p.hatches = install;
    p.refused.extend(refused);
    if (p.changes.is_empty() && p.added.is_empty()) || !p.refused.is_empty() {
        return Ok(p);
    }
    // The engine's own word: the world built from its facts with the new entries, as its next start builds it, under
    // the header it keeps.
    let Some(header) = header else {
        p.refused.push(
            "entries.header-missing: the world: it keeps no header (seeded before K16), so a start with other \
             entries would rebuild its header and refuse its log"
                .into(),
        );
        return Ok(p);
    };
    let mut candidate: Vec<(String, Json)> = Vec::new();
    serve::entries(&dir.join("entries"), &mut candidate)?;
    for (kind, entry) in candidate.iter_mut() {
        if let Some(c) = p.changes.iter().find(|c| &c.kind == kind) {
            *entry = c.new.clone();
        }
    }
    candidate.extend(p.added.iter().cloned());
    let mut built = match serve::build_with(None, &facts, &candidate) {
        Ok(b) => b,
        Err(e) => {
            p.refused.push(format!(
                "entries.build-refused: the world: with the new entries it would not start: {e}"
            ));
            return Ok(p);
        }
    };
    let unknown = serve::adopt(&mut built, header, &serve::owners(dir));
    for pin in unknown {
        let name = plain(&pin);
        // A fork serves only under every pin its header holds (`serve`'s fork check): any left with no definition
        // would stop its start, so the added entries are not staged.
        if fork {
            p.refused.push(format!(
                "entries.kind-unpaired: {name}: the fork's {pin} would have no definition"
            ));
            continue;
        }
        if let Some(kind) = p
            .changes
            .iter()
            .map(|c| &c.kind)
            .chain(p.added.iter().map(|(k, _)| k))
            .find(|k| name == k.as_str() || name == format!("{k}_activity"))
        {
            p.refused.push(format!(
                "entries.kind-unpaired: {kind}: the world's {pin} would have no definition"
            ));
        }
    }
    Ok(p)
}

/// Hatch modules to install: each module's name and the release's file of its hash.
type Install = Vec<(String, PathBuf)>;

/// Every hatch module `v` names (`"hatch": {"module": ...}` at any depth: a form's hatch).
pub(crate) fn named_modules(v: &Json, out: &mut BTreeSet<String>) {
    match v {
        Json::Obj(fields) => {
            for (k, x) in fields {
                if k == "hatch"
                    && let Some(m) = x.get("module").and_then(Json::str)
                {
                    out.insert(m.to_owned());
                }
                named_modules(x, out);
            }
        }
        Json::Arr(xs) => xs.iter().for_each(|x| named_modules(x, out)),
        _ => {}
    }
}

/// Of the modules `named` (`prov-1220<64 hex>`), those the world's hatches folder `have` lacks, each with the file under
/// `kinds` whose SHA-256 it names (every `.wasm` there, as `worldd seed --entries` ships them), checked as a start
/// loads it; and the refusals, by the module's name, of one the release ships no file of that hash for or whose file
/// does not load. Nothing is written.
pub(crate) fn hatch_modules(
    named: &BTreeSet<String>,
    have: &Path,
    kinds: &Path,
) -> R<(Install, Vec<String>)> {
    let mut files = Vec::new();
    serve::wasm_files(kinds, &mut files)?;
    let mut shipped = BTreeMap::new();
    for f in files {
        let bytes = std::fs::read(&f).map_err(io(&f))?;
        shipped.insert(to_hex(&sha256(&bytes)), (f, bytes));
    }
    let (mut install, mut refused) = (Vec::new(), Vec::new());
    for m in named {
        let hex = m
            .strip_prefix("prov-1220")
            .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        let Some(hex) = hex else {
            refused.push(format!(
                "entries.hatch-unshipped: {m}: not a module's name (prov-1220 and its SHA-256)"
            ));
            continue;
        };
        if have.join(format!("1220{hex}.wasm")).is_file() {
            continue;
        }
        let Some((file, bytes)) = shipped.get(hex) else {
            refused.push(format!(
                "entries.hatch-unshipped: {m}: the release ships no module of that hash, so the entry naming it \
                 would refuse every act it runs"
            ));
            continue;
        };
        let mut name = vec![replica::ids::SHA2_256, 32];
        name.extend(sha256(bytes));
        if let Err(r) = replica::hatch::Loaded::load(bytes, &name) {
            refused.push(format!(
                "entries.hatch-refused: {m}: {}: {}: {}",
                file.display(),
                r.name,
                r.detail
            ));
            continue;
        }
        install.push((m.clone(), file.clone()));
    }
    Ok((install, refused))
}

/// Installs `p`'s hatch modules in `<dir>/hatches/`, each as `1220<hex>.wasm` (written beside, then renamed in), owned as
/// the world's entries are. A module is named by its hash, so one installed early changes nothing the world runs before
/// its entries name it.
fn install_hatches(dir: &Path, p: &Plan) -> R<()> {
    if p.hatches.is_empty() {
        return Ok(());
    }
    let meta = std::fs::metadata(dir.join("entries")).map_err(io(&dir.join("entries")))?;
    let at = dir.join("hatches");
    if !at.is_dir() {
        std::fs::create_dir_all(&at).map_err(io(&at))?;
        let _ = std::os::unix::fs::chown(&at, Some(meta.uid()), Some(meta.gid()));
    }
    for (m, file) in &p.hatches {
        let bytes = std::fs::read(file).map_err(io(file))?;
        let hex = m.trim_start_matches("prov-1220");
        if to_hex(&sha256(&bytes)) != hex {
            return Err(format!(
                "{}: changed since the plan: not {m}",
                file.display()
            ));
        }
        let (to, building) = (
            at.join(format!("1220{hex}.wasm")),
            at.join(format!(".1220{hex}.wasm.new")),
        );
        std::fs::write(&building, &bytes).map_err(io(&building))?;
        let _ = std::os::unix::fs::chown(&building, Some(meta.uid()), Some(meta.gid()));
        std::fs::File::open(&building)
            .and_then(|f| f.sync_all())
            .map_err(io(&building))?;
        std::fs::rename(&building, &to).map_err(io(&to))?;
    }
    Ok(())
}

/// An added entry's file in the world's entries, as a seed names it: `<namespace>.<name>.json`.
fn added_file(kind: &str) -> String {
    format!("{}.json", kind.replace(':', "."))
}

/// Copies the folder `from` to `to`, each folder and file with its mode and owned by `uid`:`gid` (as root, the
/// release, the world's account keeps its files; as that account, they already are its).
fn copy_owned(from: &Path, to: &Path, uid: u32, gid: u32) -> R<()> {
    std::fs::create_dir_all(to).map_err(io(to))?;
    let mode = std::fs::metadata(from).map_err(io(from))?.permissions();
    std::fs::set_permissions(to, mode).map_err(io(to))?;
    let _ = std::os::unix::fs::chown(to, Some(uid), Some(gid));
    for e in std::fs::read_dir(from).map_err(io(from))? {
        let e = e.map_err(io(from))?;
        let (p, t) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_owned(&p, &t, uid, gid)?;
        } else {
            std::fs::copy(&p, &t).map_err(io(&t))?;
            let _ = std::os::unix::fs::chown(&t, Some(uid), Some(gid));
        }
    }
    Ok(())
}

/// The world's whole entries with `p`'s changes, as `<dir>/entries.next`: built beside it, then renamed in.
fn stage(dir: &Path, p: &Plan) -> R<PathBuf> {
    let (live, next) = (dir.join("entries"), dir.join(ENTRIES_NEXT));
    let building = dir.join(format!(".{ENTRIES_NEXT}.new"));
    let meta = std::fs::metadata(&live).map_err(io(&live))?;
    let _ = std::fs::remove_dir_all(&building);
    copy_owned(&live, &building, meta.uid(), meta.gid())?;
    for c in &p.changes {
        let at = building.join(c.path.strip_prefix(&live).map_err(|e| e.to_string())?);
        // Over the copy: its mode and owner stay the world's file's.
        std::fs::write(&at, c.new.to_json()).map_err(io(&at))?;
        std::fs::File::open(&at)
            .and_then(|f| f.sync_all())
            .map_err(io(&at))?;
    }
    for (kind, entry) in &p.added {
        let at = building.join(added_file(kind));
        std::fs::write(&at, entry.to_json()).map_err(io(&at))?;
        let _ = std::os::unix::fs::chown(&at, Some(meta.uid()), Some(meta.gid()));
        std::fs::File::open(&at)
            .and_then(|f| f.sync_all())
            .map_err(io(&at))?;
    }
    let _ = std::fs::remove_dir_all(&next);
    std::fs::rename(&building, &next).map_err(io(&next))?;
    Ok(next)
}

/// `worldd entries plan|stage --dir <world> --kinds <dir>`.
pub fn run(args: &[String]) -> i32 {
    let usage = "usage: worldd entries plan|stage --dir <world folder> --kinds <content/kinds>";
    let (Some(act), Some(dir), Some(kinds)) = (
        args.get(2).map(String::as_str),
        arg(args, "--dir"),
        arg(args, "--kinds"),
    ) else {
        eprintln!("{usage}");
        return 2;
    };
    if act != "plan" && act != "stage" {
        eprintln!("{usage}");
        return 2;
    }
    let dir = Path::new(dir);
    let world = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("world")
        .to_owned();
    // A stage replaces what an earlier one left: only this release's entries go with this release's deploy.
    if act == "stage" {
        let _ = std::fs::remove_dir_all(dir.join(ENTRIES_NEXT));
    }
    let p = match plan(dir, Path::new(kinds)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("worldd entries: {world}: {e}");
            return 1;
        }
    };
    if let Some(why) = p.kept {
        println!("entries: {world}: kept: {why}");
        return 0;
    }
    for c in &p.changes {
        println!(
            "entries: {world}: change {} {}..{} ({})",
            c.kind,
            rev(&c.old),
            rev(&c.new),
            c.path.file_name().and_then(|n| n.to_str()).unwrap_or("")
        );
    }
    if !p.own.is_empty() {
        println!(
            "entries: {world}: the world's own, not in the release, kept: {}",
            p.own.join(" ")
        );
    }
    for (kind, entry) in &p.added {
        println!(
            "entries: {world}: add {kind} {} ({})",
            rev(entry),
            added_file(kind)
        );
    }
    for (m, file) in &p.hatches {
        println!(
            "entries: {world}: hatch {m} ({})",
            file.file_name().and_then(|n| n.to_str()).unwrap_or("")
        );
    }
    if !p.overridden.is_empty() {
        println!(
            "entries: {world}: the world's own entry of the same name overrides, not added: {}",
            p.overridden.join(" ")
        );
    }
    if !p.pinned.is_empty() {
        println!(
            "entries: {world}: a fork's boot pins them, kept as they are: {}",
            p.pinned.join(" ")
        );
    }
    if !p.in_header.is_empty() {
        println!(
            "entries: {world}: the fork's header pins them already, not added: {}",
            p.in_header.join(" ")
        );
    }
    for h in &p.held {
        let (name, why) = h.split_once(": ").unwrap_or((h, ""));
        println!("kept: {name}: {world}: {why}");
    }
    let held: std::collections::BTreeSet<&str> =
        p.held.iter().filter_map(|h| h.split(": ").nth(1)).collect();
    if !held.is_empty() {
        println!(
            "entries: {world}: {} kept as they are: the release's change of each would not fit the world's state",
            held.len()
        );
    }
    if !p.refused.is_empty() {
        for r in &p.refused {
            let (name, why) = r.split_once(": ").unwrap_or((r, ""));
            println!("refused: {name}: {world}: {why}");
        }
        println!(
            "entries: {world}: refused, nothing changed ({} would change, {} would be added, {} unchanged)",
            p.changes.len(),
            p.added.len(),
            p.unchanged
        );
        return 3;
    }
    if act == "stage" && !p.hatches.is_empty() {
        if let Err(e) = install_hatches(dir, &p) {
            eprintln!("worldd entries: {world}: hatch modules not installed: {e}");
            return 1;
        }
        println!(
            "entries: {world}: {} hatch modules installed in hatches",
            p.hatches.len()
        );
    }
    if act == "plan" || (p.changes.is_empty() && p.added.is_empty()) {
        println!(
            "entries: {world}: {} would change, {} would be added, {} unchanged ({})",
            p.changes.len(),
            p.added.len(),
            p.unchanged,
            if act == "plan" {
                "plan: nothing changed"
            } else {
                "nothing to stage"
            }
        );
        return 0;
    }
    match stage(dir, &p) {
        Ok(next) => {
            println!(
                "entries: {world}: {} changed and {} added staged, {} unchanged, in {} (the deploy swaps them in at \
                 its restart)",
                p.changes.len(),
                p.added.len(),
                p.unchanged,
                next.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(ENTRIES_NEXT)
            );
            0
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(dir.join(ENTRIES_NEXT));
            eprintln!("worldd entries: {world}: not staged: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chess table's entry and its move check as the release ships them (#7333).
    fn chess() -> (Json, Vec<u8>) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/games");
        let entry =
            json::parse(&std::fs::read_to_string(root.join("chess_table.json")).unwrap()).unwrap();
        (entry, std::fs::read(root.join("chess_move.wasm")).unwrap())
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("entries-hatch-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("kinds")).unwrap();
        std::fs::create_dir_all(d.join("world/entries")).unwrap();
        d
    }

    /// #7616: the module an entry names is taken from the release by its hash and installed in the world's hatches
    /// under that hash; one the world has already is not taken again.
    #[test]
    fn i7616_the_module_a_new_entry_names_is_installed_by_its_hash() {
        let (entry, module) = chess();
        let mut named = BTreeSet::new();
        named_modules(&entry, &mut named);
        let hex = to_hex(&sha256(&module));
        assert_eq!(
            named,
            BTreeSet::from([format!("prov-1220{hex}")]),
            "the entry names its module once"
        );
        let d = scratch("ok");
        std::fs::write(d.join("kinds/chess_move.wasm"), &module).unwrap();
        let (install, refused) =
            hatch_modules(&named, &d.join("world/hatches"), &d.join("kinds")).unwrap();
        assert_eq!(refused, Vec::<String>::new());
        assert_eq!(install.len(), 1);
        let p = Plan {
            hatches: install,
            ..Plan::default()
        };
        install_hatches(&d.join("world"), &p).unwrap();
        let at = d.join(format!("world/hatches/1220{hex}.wasm"));
        assert_eq!(
            std::fs::read(&at).unwrap(),
            module,
            "installed under its hash"
        );
        let (again, _) = hatch_modules(&named, &d.join("world/hatches"), &d.join("kinds")).unwrap();
        assert!(
            again.is_empty(),
            "a module the world has is not taken again"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// #7616: a release whose module does not hash to the name its entry gives is refused by that name, and nothing is
    /// installed.
    #[test]
    fn i7616_a_module_of_another_hash_is_refused_by_name_and_not_installed() {
        let (entry, mut module) = chess();
        let mut named = BTreeSet::new();
        named_modules(&entry, &mut named);
        let last = module.len() - 1;
        module[last] ^= 0xff;
        let d = scratch("wrong");
        std::fs::write(d.join("kinds/chess_move.wasm"), &module).unwrap();
        let (install, refused) =
            hatch_modules(&named, &d.join("world/hatches"), &d.join("kinds")).unwrap();
        assert!(install.is_empty(), "nothing to install: {install:?}");
        let name = named.iter().next().unwrap();
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(
            refused[0].starts_with(&format!("entries.hatch-unshipped: {name}: ")),
            "{}",
            refused[0]
        );
        assert!(
            !d.join("world/hatches").exists(),
            "no hatches folder written"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// #6479: a slot arranged otherwise, or arranged where it was a grid, moves its places under whoever holds them.
    #[test]
    fn a_slot_arranged_otherwise_is_narrowed() {
        let slot = |arrange: &str| {
            json::parse(&format!(
                r#"{{"admits": "body", "most": 40, "at_mm": [0, 0, 0]{arrange}}}"#
            ))
            .unwrap()
        };
        let (grid, rows, line) = (
            slot(""),
            slot(r#", "arrange": {"shape": "rows"}"#),
            slot(r#", "arrange": {"shape": "line"}"#),
        );
        assert_eq!(slot_narrowed(&rows, &rows), None);
        assert_eq!(
            slot_narrowed(&grid, &rows).as_deref(),
            Some(r#"arranged as a grid, now {"shape":"rows"}"#)
        );
        assert!(slot_narrowed(&rows, &line).is_some());
    }

    /// #6802: a fork whose release brings one new kind with no roles and one new group Soul Action takes both. A group
    /// one is a child of the open ground's kind, and that changes no pin the fork's header holds: the rehearsal under
    /// the fork's header leaves none of them with no definition, and nothing is refused.
    #[test]
    fn a_fork_takes_a_new_kind_and_a_new_group_soul_action() {
        let d = std::env::temp_dir().join(format!("fork-groups-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
        let (old, release) = (d.join("old"), d.join("release"));
        for f in [&old, &release] {
            std::fs::create_dir_all(f).unwrap();
            std::fs::copy(content.join("body/humanoid.json"), f.join("humanoid.json")).unwrap();
        }
        std::fs::copy(content.join("places/part.json"), release.join("part.json")).unwrap();
        let wave = content.join("greetings/wave_together.json");
        std::fs::copy(&wave, release.join("wave_together.json")).unwrap();
        let group = json::parse(&std::fs::read_to_string(&wave).unwrap()).unwrap();
        assert!(
            group
                .get("roles")
                .and_then(Json::obj)
                .is_some_and(|r| r.len() >= 2),
            "a group Soul Action"
        );
        let facts = d.join("facts.json");
        std::fs::write(&facts, testworld::generate(1, 0).unwrap().text).unwrap();
        let world = d.join("w");
        let args = [
            "worldd",
            "seed",
            "--facts",
            facts.to_str().unwrap(),
            "--entries",
            old.to_str().unwrap(),
            "--souls",
            "0",
            "--at",
            "0,0",
            "--dir",
            world.to_str().unwrap(),
        ]
        .map(str::to_owned);
        assert_eq!(serve::seed(&args), 0, "seeded");
        // As `worldd fork` leaves a world: marked a fork, and keeping no owners of its header's kinds.
        let meta = std::fs::read_to_string(world.join("world.json")).unwrap();
        let (fields, _) = meta.rsplit_once('}').unwrap();
        std::fs::write(
            world.join("world.json"),
            format!("{fields}, \"fork\": true}}"),
        )
        .unwrap();
        let _ = std::fs::remove_file(world.join("header.kinds"));
        let p = plan(&world, &release).unwrap();
        let added: Vec<&str> = p.added.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            added,
            ["eden:part", group.get("kind").and_then(Json::str).unwrap()],
            "both added"
        );
        assert!(
            p.refused.is_empty() && p.changes.is_empty(),
            "{:?}",
            p.refused
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}

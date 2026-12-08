//! Entries written from a short file (#6760): every `content/kinds` entry with a `from` key
//! (`tools/entry/activity.mjs`) is read by the kind reader as the loaders read an entry (its forms and roles left
//! out, `Structure::from_entries` and worldd's amounts), and loads with no refusal. `from` is in no section: the
//! kind is the same without it.

use replica::kinds::Kinds;
use replica::kinds::entry::entry_to_kind;
use replica::rules::json::{Value, parse};
use std::path::{Path, PathBuf};

fn entries(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            entries(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            out.push(p);
        }
    }
}

/// The entry less `drop`, as JSON text.
fn without(e: &Value, drop: &[&str]) -> String {
    Value::Obj(
        e.obj()
            .unwrap_or(&[])
            .iter()
            .filter(|(k, _)| !drop.contains(&k.as_str()))
            .cloned()
            .collect(),
    )
    .to_json()
}

#[test]
fn every_written_entry_is_read_and_from_is_in_no_section() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let mut files = Vec::new();
    entries(&root, &mut files);
    files.sort();
    let mut written = 0;
    for f in &files {
        // A file that does not parse is the entry check's to refuse (`tools/entry/check.mjs`), not this test's.
        let Ok(e) = parse(&std::fs::read_to_string(f).unwrap()) else {
            continue;
        };
        if e.get("from").is_none() {
            continue;
        }
        written += 1;
        let name = f.strip_prefix(&root).unwrap().display().to_string();
        let text = entry_to_kind(&without(&e, &["forms", "roles"]))
            .unwrap_or_else(|why| panic!("{name}: {why}"));
        let bare = entry_to_kind(&without(&e, &["forms", "roles", "from"])).unwrap();
        assert_eq!(text, bare, "{name}: `from` named in a section");
        let mut kinds = Kinds::default();
        kinds.load(&[(name.as_str(), text.as_str())]);
        assert!(kinds.refused().is_empty(), "{name}: {:?}", kinds.refused());
        println!("{name}: read, {} bytes of kind", text.len());
    }
    assert!(
        written > 0,
        "no entry under content/kinds is written from a short file"
    );
}

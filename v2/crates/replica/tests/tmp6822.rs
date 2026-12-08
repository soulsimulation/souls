//! Temporary (#6822 debug, to be removed before review): why an entry's amounts do not load as worldd's `loaded`
//! loads them.

use replica::rules::json::{Value, parse};

#[test]
fn tmp6822_entries_load_alone() {
    let root = format!("{}/../../../content/kinds/storage", env!("CARGO_MANIFEST_DIR"));
    for f in ["wardrobe", "dresser", "bookcase"] {
        let text = std::fs::read_to_string(format!("{root}/{f}.json")).unwrap();
        let mut e = parse(&text).unwrap();
        if let Value::Obj(o) = &mut e {
            o.retain(|(k, _)| k != "forms" && k != "roles" && k != "stock" && k != "closed");
        }
        match replica::kinds::entry::entry_to_kind(&e.to_json()) {
            Err(why) => println!("TMP6822 {f}: entry_to_kind {why}"),
            Ok(kind) => {
                let mut k = replica::kinds::Kinds::default();
                let named = k.load(&[("entry", kind.as_str())]);
                println!("TMP6822 {f}: loaded {named:?}, refused {:?}", k.refused());
            }
        }
    }
}

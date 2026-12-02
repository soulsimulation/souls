//! Read-only physical checks of an exact public projection.
use super::*;
use replica::effects::Header;

fn load_entries(entries: &J) -> Result<Kinds, String> {
    let mut sources = Vec::new();
    for (label, entry) in entries.obj().ok_or("entries are not an object")? {
        let mut entry = entry.clone();
        if let J::Obj(fields) = &mut entry {
            fields.retain(|(k, _)| k != "forms" && k != "roles");
            if let Some((_, J::Obj(state))) = fields.iter_mut().find(|(k, _)| k == "state") {
                state.retain(|(_, f)| f.get("type").and_then(J::str) != Some("timed"));
            }
        }
        if let Ok(source) = entry_to_kind(&entry.to_json()) { sources.push((label.clone(), source)); }
    }
    let mut kinds = Kinds::default();
    kinds.load(&sources.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>());
    Ok(kinds)
}

fn inspect(_header: &Header, _projection: &Value, _entries: &J, _catalogue: Option<&str>, _entry: (Id, Vec3)) -> J {
    obj(vec![("proved", J::Bool(false)), ("faults", J::Arr(vec![])),
        ("unproved", text("public physical observer not implemented"))])
}

#[cfg(test)]
#[path = "observe_tests.rs"]
mod tests;

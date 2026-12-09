use replica::kinds::{Kinds, entry::entry_to_kind};

const PAIR: &str = "[[-100,0,0],[100,0,0]]";

fn entry(role: &str, pair: Option<&str>) -> String {
    let extra = pair.map_or(String::new(), |p| format!(",\"hand_offsets_mm\":{p}"));
    format!(
        r#"{{"format":"souls-entry/1","kind":"x:load","owner":"thing","points":{{"hold":{{"role":"{role}","at_mm":[0,319,0]{extra}}}}}}}"#
    )
}

fn numbered(role: &str, pair: Option<&str>) -> String {
    let extra = pair.map_or(String::new(), |p| format!(", 7: {p}"));
    format!(
        "{{1: \"x:load\", 2: \"thing\", 5: {{1: {{1: \"hold\", 2: [0, 319, 0], 3: \"{role}\"{extra}}}}}}}"
    )
}

fn loaded_name(source: &str) -> String {
    let mut kinds = Kinds::default();
    let names = kinds.load(&[("fixture", source)]);
    assert!(kinds.refused().is_empty(), "{:?}", kinds.refused());
    assert_eq!(names.len(), 1);
    names[0].as_str().to_owned()
}

#[test]
fn omitted_hand_pair_keeps_the_exact_original_numbered_bytes_and_hash() {
    let original = numbered("grip", None);
    let converted = entry_to_kind(&entry("grip", None)).unwrap();
    assert_eq!(converted.as_bytes(), original.as_bytes());
    assert_eq!(loaded_name(&converted), loaded_name(&original));
}

#[test]
fn authored_hand_pair_is_point_key_seven_and_changes_kind_identity() {
    let omitted = entry_to_kind(&entry("grip", None)).unwrap();
    let paired = entry_to_kind(&entry("grip", Some(PAIR))).unwrap();
    let expected = numbered("grip", Some("[[-100, 0, 0], [100, 0, 0]]"));
    assert_eq!(paired, expected);
    let mut kinds = Kinds::default();
    let names = kinds.load(&[("fixture", &paired)]);
    let point = kinds.get(names[0].as_str()).unwrap().point("hold").unwrap();
    assert_eq!(point.hand_offsets_mm, Some([[-100, 0, 0], [100, 0, 0]]));
    assert_ne!(loaded_name(&paired), loaded_name(&omitted));
    let another = entry_to_kind(&entry("grip", Some("[[-90,0,0],[90,0,0]]"))).unwrap();
    assert_ne!(loaded_name(&paired), loaded_name(&another));
}

#[test]
fn entry_reader_refuses_malformed_or_non_grip_hand_pairs() {
    for pair in [
        "null",
        "[]",
        "[[1,0,0]]",
        "[[1,0],[0,0,0]]",
        "[[1,0,0],[-1,0,0],[0,0,0]]",
        "[[1,0,0],[0,0,0]]",
        "[[\"1\",0,0],[-1,0,0]]",
        "[[true,0,0],[-1,0,0]]",
        "[[9223372036854776,0,0],[-9223372036854776,0,0]]",
    ] {
        assert!(
            entry_to_kind(&entry("grip", Some(pair))).is_err(),
            "accepted {pair}"
        );
    }
    for role in ["contact", "stand", "outlet"] {
        assert!(
            entry_to_kind(&entry(role, Some(PAIR))).is_err(),
            "accepted {role}"
        );
    }
}

#[test]
fn numbered_reader_refuses_malformed_or_non_grip_hand_pairs() {
    for pair in [
        "0",
        "[]",
        "[[1,0,0]]",
        "[[1,0],[0,0,0]]",
        "[[1,0,0],[-1,0,0],[0,0,0]]",
        "[[1,0,0],[0,0,0]]",
        "[[\"1\",0,0],[-1,0,0]]",
        "[[9223372036854776,0,0],[-9223372036854776,0,0]]",
    ] {
        let mut kinds = Kinds::default();
        assert!(
            kinds
                .load(&[("fixture", &numbered("grip", Some(pair)))])
                .is_empty(),
            "accepted {pair}"
        );
        assert_eq!(kinds.refused().len(), 1);
        assert_eq!(kinds.refused()[0].name, "kind-point");
    }
    for role in ["contact", "stand", "outlet"] {
        let mut kinds = Kinds::default();
        assert!(
            kinds
                .load(&[("fixture", &numbered(role, Some(PAIR)))])
                .is_empty(),
            "accepted {role}"
        );
        assert_eq!(kinds.refused().len(), 1);
    }
}

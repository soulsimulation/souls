//! V1 completion counts matching original stock, independent of interchangeable-part assignments.
use std::collections::BTreeMap;

pub(super) fn filled<K: Ord + Copy>(
    required: &[String],
    stock: &BTreeMap<K, String>,
    occupied: &[Option<(K, String)>],
) -> usize {
    required
        .iter()
        .zip(occupied)
        .enumerate()
        .filter(|(i, (kind, actual))| {
            actual.as_ref().is_some_and(|(id, actual_kind)| {
                stock.keys().nth(*i) == Some(id)
                    && actual_kind == *kind
                    && stock.get(id) == Some(actual_kind)
            })
        })
        .count()
}

#[test]
fn completion_accepts_legal_same_kind_stock_swaps() {
    let required = vec!["frame".into(), "frame".into(), "beam".into()];
    let stock = BTreeMap::from([
        (10, "frame".into()),
        (11, "frame".into()),
        (12, "beam".into()),
    ]);
    let occupied = vec![
        Some((11, "frame".into())),
        Some((10, "frame".into())),
        Some((12, "beam".into())),
    ];
    assert_eq!(filled(&required, &stock, &occupied), required.len());
}

#[test]
fn completion_rejects_duplicate_missing_wrong_kind_and_foreign_stock() {
    let required = vec!["frame".into(), "frame".into(), "beam".into()];
    let stock = BTreeMap::from([
        (10, "frame".into()),
        (11, "frame".into()),
        (12, "beam".into()),
    ]);
    for occupied in [
        vec![
            Some((10, "frame".into())),
            Some((10, "frame".into())),
            Some((12, "beam".into())),
        ],
        vec![Some((10, "frame".into())), None, Some((12, "beam".into()))],
        vec![
            Some((10, "frame".into())),
            Some((11, "beam".into())),
            Some((12, "beam".into())),
        ],
        vec![
            Some((10, "frame".into())),
            Some((99, "frame".into())),
            Some((12, "beam".into())),
        ],
    ] {
        assert!(filled(&required, &stock, &occupied) < required.len());
    }
}

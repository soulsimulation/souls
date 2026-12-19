//! Temporary (#8754): every door of the test world, both sides, two things, four turns.
#[path = "stand_side.rs"]
#[allow(dead_code)]
mod stand_side;
use replica::rules::json::{self, Value as Json};
use stand_side::*;

#[test]
fn sweep() {
    let facts = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let mut cases = Vec::new();
    for b in ["hall", "building"] {
        let things = facts.get("things").and_then(Json::arr).unwrap();
        let t = things
            .iter()
            .find(|t| t.get("id").and_then(Json::str) == Some(b))
            .unwrap();
        let (bx, bz) = if b == "hall" {
            (0, testworld::HALL_Z)
        } else {
            (i64::MAX, 0)
        };
        for o in t.get("openings").and_then(Json::arr).unwrap() {
            let at = ints(o.get("at"));
            let along_x =
                ints(Some(&Json::Arr(vec![o.get("yaw").unwrap().clone()])))[0] % 180_000 == 0;
            for side in ["from", "to"] {
                let r: &'static str = Box::leak(
                    o.get(side)
                        .and_then(Json::str)
                        .unwrap()
                        .to_owned()
                        .into_boxed_str(),
                );
                let other = o
                    .get(if side == "from" { "to" } else { "from" })
                    .and_then(Json::str)
                    .unwrap();
                let name = if r == "outside" { other } else { r };
                let (_, ring) = room(&facts, (b, name));
                let way = if along_x { [0, 1] } else { [1, 0] };
                let mut n = if inside(&ring, [at[0] + way[0] * 300, at[1] + way[1] * 300]) {
                    way
                } else {
                    [-way[0], -way[1]]
                };
                if r == "outside" {
                    if bx == i64::MAX {
                        continue;
                    }
                    n = [-n[0], -n[1]];
                }
                for d in [100, 1_100, 1_500] {
                    for off in [-1_411, 0, 900] {
                        for yaw in [0, 79_100, 135_000, 200_000] {
                            let p = [at[0] + n[0] * d + n[1] * off, at[1] + n[1] * d - n[0] * off];
                            let site = if r == "outside" {
                                Site {
                                    room: None,
                                    at: [p[0] + bx, p[1] + bz],
                                    yaw,
                                }
                            } else {
                                if d > 100 && !inside(&ring, p) {
                                    continue;
                                }
                                Site {
                                    room: Some((b, r)),
                                    at: p,
                                    yaw,
                                }
                            };
                            if d == 100 && off != 0 {
                                continue;
                            }
                            for kind in ["card_table", "bench"] {
                                cases.push((
                                    format!(
                                        "{b} {:?} {side} d {d} off {off}",
                                        o.get("id").and_then(Json::str)
                                    ),
                                    kind,
                                    site,
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    let run: Vec<_> = cases.iter().map(|(_, k, s)| (*k, *s)).collect();
    let (mut bad, mut places) = (0, 0);
    for ((name, k, s), (wrong, ps)) in cases.iter().zip(all(&run)) {
        places += ps.len();
        if !wrong.is_empty() {
            bad += 1;
            println!("BAD {name} {k} {s:?}");
            for w in wrong {
                println!("   {}", w.split("place ").nth(1).unwrap_or(&w));
            }
        }
    }
    println!(
        "SWEEP {} cases, {places} places, {bad} cases bad",
        cases.len()
    );
}

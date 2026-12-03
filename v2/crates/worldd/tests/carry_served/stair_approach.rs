//! The stair's ordinary approach, stopped before any activity offer (#5735).

use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stair_carriers_are_together_before_offer() {
    let d = scratch("stair-approach");
    let facts = height_world(&d, true);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (0, -18), &socket, 4);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let ground = im.nodes["ground"];
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &ids).await;
    let mut souls = Vec::new();
    for (s, t) in ids.iter().zip(&tokens) {
        souls.push(Soul::connect(&url, *s, lineage, t).await);
    }
    for (j, s) in souls.iter_mut().enumerate() {
        s.act(
            "eden:walk",
            ground,
            point(Vec3::new((2 * j as i64) * M, 0, -18 * M)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let load = Load::of(&construction("stair_flight.json")).unwrap();
    let [back, front] = load.places();
    let mid = stair_at();
    let places = [
        Vec3::new(mid.x + front, 0, mid.z),
        Vec3::new(mid.x + back, 0, mid.z),
    ];
    walk_in_order(&mut souls, &dir, ground, &bodies[..2], &places).await;
}

/// The front passes first; otherwise the idle back carrier can be stepped aside to let it through.
pub(super) async fn walk_in_order(
    souls: &mut [Soul],
    dir: &Path,
    ground: Id,
    bodies: &[Id],
    places: &[Vec3],
) {
    for (s, p) in souls.iter_mut().zip(places) {
        s.act("eden:walk", ground, point(*p))
            .await
            .expect("walks to its place");
    }
    together(dir, bodies, places, 60).await;
}

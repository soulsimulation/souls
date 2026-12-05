use super::*;
use sim::ground::{
    self, Turn, exits,
    scene::{Scene, Solid, Surface},
};

pub fn ring(x0: i64, z0: i64, x1: i64, z1: i64) -> [[i64; 2]; 4] {
    [[x0, z0], [x1, z0], [x1, z1], [x0, z1]]
}
pub fn cut(solids: Vec<Solid>) -> Result<ground::Patch, String> {
    let extent = solids
        .iter()
        .flat_map(|s| s.ring.iter())
        .flat_map(|p| p.iter())
        .map(|n| n.abs())
        .max()
        .unwrap_or(0);
    let square = ground::SQUARE * 1000;
    let edge = (extent / square + 1) * square;
    ground::cut_floor(
        &Scene {
            open: true,
            surfaces: vec![Surface {
                y: 0,
                ring: ring(-edge, -edge, edge, edge).to_vec(),
            }],
            solids,
            ..Scene::default()
        },
        replica::kinds::sizes::Size::Standard.radius_mm(),
        Turn::NONE,
    )
}
pub fn enclosed(solids: &[Solid], body: Id) -> Result<bool, String> {
    let patch = cut(solids.to_vec())?;
    // Every connected ground piece has one witness in its first triangle.
    // Thus even an enclosure with no preselected grid point is checked.
    let witnesses: Vec<_> = patch
        .pieces
        .iter()
        .filter_map(|p| {
            let t = p.triangles.first()?;
            let mut c = [0i64; 3];
            for index in t {
                let v = p.vertices[*index as usize];
                for k in 0..3 {
                    c[k] += i64::from(v[k]) * 1000 / 3;
                }
            }
            Some((body, Vec3::new(c[0], c[1], c[2])))
        })
        .collect();
    let vertices: Vec<_> = patch
        .pieces
        .iter()
        .flat_map(|p| p.vertices.iter())
        .collect();
    let min_x = vertices.iter().map(|v| v[0]).min().unwrap_or(0);
    let max_x = vertices.iter().map(|v| v[0]).max().unwrap_or(0);
    let min_z = vertices.iter().map(|v| v[2]).min().unwrap_or(0);
    let max_z = vertices.iter().map(|v| v[2]).max().unwrap_or(0);
    let ends: Vec<_> = vertices
        .into_iter()
        .filter(|v| v[0] == min_x || v[0] == max_x || v[2] == min_z || v[2] == max_z)
        .map(|v| Vec3::new(i64::from(v[0]) * 1000, 0, i64::from(v[2]) * 1000))
        .collect();
    Ok(!exits::check(&patch, false, &ends, &witnesses).is_empty())
}
pub fn escape(input: &J) -> J {
    let mut mint = Minter::new(Scope([0x32; 16]));
    let body = mint.mint().unwrap();
    let mut solids = Vec::new();
    for wall in arr(input.get("walls").unwrap()) {
        let b = arr(wall.get("box").unwrap());
        let a = |i| int(b.get(i)) * 1000;
        solids.push(Solid {
            ring: ring(a(0), a(2), a(3), a(5)),
            y0: a(1),
            y1: a(4),
            loose: false,
        });
        if enclosed(&solids, body).unwrap() {
            return failure(
                wall.get("name").and_then(J::str).unwrap(),
                "no-way-out",
                "a ground component has no usable exit",
            );
        }
    }
    obj(vec![("ok", J::Bool(true))])
}

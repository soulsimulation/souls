//! The surface mover (Engine v2 N6, #2654): the one owner of a walking body's motion (T4 rule 7, `v2/docs/pose.md`).
//! It moves a body by a wanted velocity across the walkable pieces of its node (N3's patch, `crate::ground`), in that
//! node's frame, and never off them. N11, N12 and N13 reuse it.
//!
//! - **Input.** T4's `ControllerInput`: a velocity in three dimensions in the body's frame, and a mode; only walking
//!   on a surface is built. The height part of the velocity is not used: the height comes from the surface.
//! - **A step.** The wanted move for one tick (velocity times the tick, rounded once per number) is walked across the
//!   piece's triangles by orientation tests on whole micrometres: a straight walk from triangle to triangle through
//!   the edges the line crosses. An edge with no triangle across it is the piece's edge: where it lies on a 16 m square's line and another
//!   piece of the same node holds the point just past it with the line going into it (the open ground's next square;
//!   at a corner of four squares, the one ahead, not one beside), the walk goes on there;
//!   otherwise the rest of the move slides along the edge. At most [`PASSES`] slides a step, so a tight corner cannot loop.
//! - **Rounding.** A point is put on the micrometre grid toward where the walk last stood, then checked: one that
//!   rounding put outside its triangle falls back to the last point that was inside one. A slid point is moved
//!   inwards by a micrometre at a time until it is on the piece's side of the edge.
//! - **What is stored.** The pose (its frame is the body's parent, its support the surface with height 0, its height
//!   the surface's at that point) and the velocity it moved at, relative to the frame. A step that changes neither
//!   writes nothing; one that does gives T6's motion sample (`HandOff`, from mover to mover). A body standing on a
//!   moving deck is carried by the deck's own motion and writes nothing.
//! - **Crossing.** Into another node's frame (a doorway's other side, a deck to a dock): T4's hand-off keeps the
//!   body's motion in the root frame, and T1's leave and arrive carry it under one transfer id, inside one zone.
//!   Within one node (one square of the open ground to the next) nothing crosses: the node and frame are the same.
//!
//! - **Along the surface** (N11a, #2735). A speed is along the surface: where the walked line climbs or falls, the move
//!   is walked again from the start, its length on the plan times the line's cosine, so the distance covered on a
//!   slope is the speed's. Across a top's edge (a step onto ground cover) the rise is the edge's whatever the length,
//!   so a move still longer than the reach (by more than 0.1 %) is walked a third time, across what the tick's reach
//!   leaves after the rise (#6817). An edge that rises or falls the reach or more is climbed at the edge, at the same
//!   speed, over as many ticks as it takes: the body rises at its foot or sinks just past it, in the air over the
//!   lower ground until it stands on the top or the ground again (#6960). The height part of the velocity stored is
//!   the climb.
//!
//! Not here: other people (N7), the gaits' table (`crate::gaits`), the controller's resources (B1), facing (B1's
//! separate input), drawing.

use crate::ground::{Piece, SQUARE, Terrain};
use replica::effects::{Refusal, TransferRec};
use replica::ids::{Id, Scope};
use replica::pose::{
    ControllerInput, Frame, HandOff, Mode, Owner, Pose, Quat, Scene, Support, Vec3,
};
use replica::time::Micros;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Slides a step may take before it stops where it stands.
pub const PASSES: u32 = 4;
/// Triangles a step may walk through.
const WALK: u32 = 4_096;
const NONE: u32 = u32::MAX;
/// Across this edge, no triangle of the piece, but the edge lies on a 16 m square's line: the next square's piece.
const SEAM: u32 = u32::MAX - 1;

type R<T> = Result<T, Refusal>;

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

/// `n / d`, halves away from zero (T4 rule 3).
fn div_round(n: i128, d: i128) -> i128 {
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    if n >= 0 {
        (n + d / 2) / d
    } else {
        -((-n + d / 2) / d)
    }
}

/// Which side of `a`–`b` the point `p` lies: positive to the left.
fn orient(a: [i128; 2], b: [i128; 2], p: [i128; 2]) -> i128 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// A triangle: its corners counter-clockwise (µm, x and z), their vertex indices, and what lies across each edge.
type Tri = ([[i128; 2]; 3], [u32; 3], [u32; 3]);

/// An off-clock prepared triangle: no search or geometry construction is needed to certify a current point.
#[derive(Clone, Debug)]
pub struct RebindTriangle {
    node: Id,
    vertices: [[i128; 2]; 3],
    heights: [i128; 3],
    terrain: Option<Arc<Terrain>>,
    piece: u32,
    tri: u32,
}

fn triangle_height(
    v: &[[i128; 2]; 3],
    y: [i128; 3],
    terrain: Option<&Terrain>,
    p: [i128; 2],
) -> i64 {
    if let Some(h) = terrain.and_then(|ground| ground.height_at(p[0] as i64, p[1] as i64)) {
        return h;
    }
    let a = orient(v[0], v[1], v[2]);
    if a == 0 {
        return y[0] as i64;
    }
    let w = [
        orient(v[1], v[2], p),
        orient(v[2], v[0], p),
        orient(v[0], v[1], p),
    ];
    div_round(w[0] * y[0] + w[1] * y[1] + w[2] * y[2], a) as i64
}

impl RebindTriangle {
    /// Certifies only the current point against this exact prepared triangle and authoritative terrain.
    pub fn permits(&self, body: &Body) -> bool {
        let Support::Surface { surface, height } = body.pose.support else {
            return false;
        };
        if surface != self.node
            || body.pose.frame.node != self.node
            || body.pose.frame.slot.is_some()
        {
            return false;
        }
        let p = [
            i128::from(body.pose.position.x),
            i128::from(body.pose.position.z),
        ];
        (0..3).all(|k| orient(self.vertices[k], self.vertices[(k + 1) % 3], p) >= 0)
            && triangle_height(&self.vertices, self.heights, self.terrain.as_deref(), p)
                .checked_add(height)
                == Some(body.pose.position.y)
    }
    /// Whether the body's current point (x, z) lies in this triangle, its height not judged (B12b: a body that
    /// walked on is told apart from one whose support changed).
    pub fn contains(&self, body: &Body) -> bool {
        let p = [
            i128::from(body.pose.position.x),
            i128::from(body.pose.position.z),
        ];
        (0..3).all(|k| orient(self.vertices[k], self.vertices[(k + 1) % 3], p) >= 0)
    }
    /// Returns the unchanged current body with only the certified target indices substituted.
    pub fn rebind(&self, body: &Body) -> Option<Body> {
        self.permits(body).then_some(Body {
            piece: self.piece,
            tri: self.tri,
            ..*body
        })
    }
}

/// The walkable pieces of one node, in its frame, ready to walk on. Cheap to clone: the cut is shared (M15, #5514), so
/// the clock's, the planner's and the build check's towns hold one copy of each node's ground; a town that cuts a node
/// again ([`Surface::replace`]) copies that node's list of pieces and cells first, never a piece (M21, #5558), and
/// never writes through a shared one.
#[derive(Clone)]
pub struct Surface {
    pub node: Id,
    cut: Arc<Cut>,
}

/// A surface's pieces as cut, with what the mover finds in them. Each piece and each cell's list is shared on its own,
/// so a copy of the cut is a list of handles: a cut again writes only the pieces and cells it changes.
#[derive(Clone)]
struct Cut {
    pieces: Vec<Arc<PieceCut>>,
    /// The pieces whose bounds meet each 16 m cell.
    cells: BTreeMap<(i64, i64), Arc<Vec<u32>>>,
    /// The terrain under the open ground (N11a, #2735).
    terrain: Option<Arc<Terrain>>,
}

/// One piece of a surface as cut.
pub struct PieceCut {
    piece: Piece,
    /// Per triangle: its vertices counter-clockwise (µm, x and z), and the triangle across each edge `k` (vertex `k` to
    /// `k + 1`), or `NONE`.
    tris: Vec<Tri>,
    /// With the surface's terrain, per triangle, whether the triangle lies on it (each corner at the terrain's height
    /// there): such a triangle's heights are the terrain's own. Empty without a terrain.
    on: Vec<bool>,
}

impl Cut {
    /// Whether triangle `t` of piece `q` lies on the terrain, with the terrain.
    fn terrain_at(&self, q: u32, t: u32) -> Option<&Arc<Terrain>> {
        let on = self.pieces.get(q as usize)?.on.get(t as usize).copied();
        self.terrain.as_ref().filter(|_| on.unwrap_or(false))
    }
}

/// A surface's pieces, in order: what [`Surface::pieces`] gives.
#[derive(Clone, Copy)]
pub struct Pieces<'a>(&'a [Arc<PieceCut>]);

impl<'a> Pieces<'a> {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> PiecesIter<'a> {
        self.0.iter().map(piece_in as fn(&Arc<PieceCut>) -> &Piece)
    }
}

fn piece_in(c: &Arc<PieceCut>) -> &Piece {
    &c.piece
}

pub type PiecesIter<'a> =
    std::iter::Map<std::slice::Iter<'a, Arc<PieceCut>>, fn(&Arc<PieceCut>) -> &Piece>;

impl<'a> IntoIterator for Pieces<'a> {
    type Item = &'a Piece;
    type IntoIter = PiecesIter<'a>;
    fn into_iter(self) -> PiecesIter<'a> {
        self.iter()
    }
}

impl std::ops::Index<usize> for Pieces<'_> {
    type Output = Piece;
    fn index(&self, q: usize) -> &Piece {
        &self.0[q].piece
    }
}

impl std::fmt::Debug for Pieces<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

/// A body the mover owns: its pose and velocity (in its frame), and the piece and triangle it stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body {
    pub id: Id,
    pub pose: Pose,
    pub linear: Vec3,
    pub piece: u32,
    pub tri: u32,
}

fn cell(v: i128) -> i64 {
    (v as i64).div_euclid(SQUARE * 1000)
}

/// Piece `q`'s triangles, counter-clockwise, with the triangle across each edge, the piece put in `cells`.
fn tris_of(pc: &Piece, q: u32, cells: &mut BTreeMap<(i64, i64), Arc<Vec<u32>>>) -> Vec<Tri> {
    let um = |k: u32| {
        let v = pc.vertices[k as usize];
        [i128::from(v[0]) * 1000, i128::from(v[2]) * 1000]
    };
    let mut list = Vec::with_capacity(pc.triangles.len());
    let mut edges: BTreeMap<(u32, u32), (u32, usize)> = BTreeMap::new();
    for (t, tri) in pc.triangles.iter().enumerate() {
        let mut idx = *tri;
        if orient(um(idx[0]), um(idx[1]), um(idx[2])) < 0 {
            idx.swap(1, 2);
        }
        for k in 0..3 {
            edges.insert((idx[k], idx[(k + 1) % 3]), (t as u32, k));
        }
        list.push(([um(idx[0]), um(idx[1]), um(idx[2])], idx, [NONE; 3]));
    }
    for tr in list.iter_mut() {
        let idx = tr.1;
        for k in 0..3 {
            if let Some(&(o, _)) = edges.get(&(idx[(k + 1) % 3], idx[k])) {
                tr.2[k] = o;
            } else {
                let (a, b) = (tr.0[k], tr.0[(k + 1) % 3]);
                let on = |u: i128, v: i128| u == v && u % (i128::from(SQUARE) * 1000) == 0;
                if on(a[0], b[0]) || on(a[1], b[1]) {
                    tr.2[k] = SEAM;
                }
            }
        }
    }
    let (mut lo, mut hi) = ([i128::MAX; 2], [i128::MIN; 2]);
    for (v, ..) in &list {
        for p in v {
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
    }
    if !list.is_empty() {
        for i in cell(lo[0])..=cell(hi[0]) {
            for j in cell(lo[1])..=cell(hi[1]) {
                Arc::make_mut(cells.entry((i, j)).or_default()).push(q);
            }
        }
    }
    list
}

impl Surface {
    /// The pieces of node `node` (one floor's patch, or every square of the open ground), in its frame.
    pub fn new(node: Id, pieces: Vec<Piece>) -> Surface {
        let mut cells = BTreeMap::new();
        let pieces = (pieces.into_iter().enumerate())
            .map(|(q, piece)| {
                let tris = tris_of(&piece, q as u32, &mut cells);
                Arc::new(PieceCut {
                    piece,
                    tris,
                    on: Vec::new(),
                })
            })
            .collect();
        Surface {
            node,
            cut: Arc::new(Cut {
                pieces,
                cells,
                terrain: None,
            }),
        }
    }

    /// Placement by the same mover, retaining the admitted support offset above its surface.
    pub fn place_built(
        &self,
        id: Id,
        frame: Frame,
        at: Vec3,
        orientation: Quat,
        build: replica::kinds::sizes::Build,
    ) -> R<Body> {
        let mut body = self.place(id, frame, at, orientation)?;
        body.pose.position.y = body
            .pose
            .position
            .y
            .checked_add(build.hover_mm.checked_mul(1000).ok_or_else(|| Refusal {
                name: "out-of-range",
                detail: "support height".into(),
            })?)
            .ok_or_else(|| Refusal {
                name: "out-of-range",
                detail: "support height".into(),
            })?;
        body.pose.support = build.support(self.node);
        Ok(body)
    }

    /// Replaces the pieces `drop` with `add` (G3b, #3449: the open ground's squares cut again after a change): the
    /// dropped pieces are left empty, so no body stands on them and every other piece keeps its number; the new ones
    /// follow the last, each with whether each of its triangles lies on the terrain (`on`, when the surface has one).
    /// Returns the first new piece's number.
    pub fn replace(&mut self, drop: &[u32], add: Vec<Piece>, on: Vec<Vec<bool>>) -> u32 {
        let c = Arc::make_mut(&mut self.cut);
        for &q in drop {
            let Some(pc) = c.pieces.get_mut(q as usize) else {
                continue;
            };
            // A piece of its own, empty, so one another surface shares is not copied only to be emptied.
            *pc = Arc::new(PieceCut {
                piece: Piece {
                    outline: Vec::new(),
                    vertices: Vec::new(),
                    triangles: Vec::new(),
                    ground: pc.piece.ground,
                },
                tris: Vec::new(),
                on: Vec::new(),
            });
        }
        if !drop.is_empty() {
            for list in c.cells.values_mut() {
                if list.iter().any(|q| drop.contains(q)) {
                    Arc::make_mut(list).retain(|q| !drop.contains(q));
                }
            }
        }
        let first = c.pieces.len() as u32;
        let mut on = on.into_iter();
        for (k, piece) in add.into_iter().enumerate() {
            let tris = tris_of(&piece, first + k as u32, &mut c.cells);
            let on = match c.terrain {
                Some(_) => on
                    .next()
                    .unwrap_or_else(|| vec![false; piece.triangles.len()]),
                None => Vec::new(),
            };
            c.pieces.push(Arc::new(PieceCut { piece, tris, on }));
        }
        first
    }

    /// The same surface on terrain `t` (the open ground's, `crate::ground::OpenGround::terrain`): inside a triangle
    /// that `on` marks (per piece, per triangle: `crate::ground::OpenGround::on_terrain`), the height is the
    /// terrain's, read at the point, the covers' tops included (a pier over water stands at its top, #5984); elsewhere
    /// (open water at its level, a floor) it is the triangle's.
    pub fn on_terrain(self, t: Terrain, on: Vec<Vec<bool>>) -> Surface {
        self.on_terrain_shared(Arc::new(t), on)
    }

    /// Uses the authoritative immutable terrain without cloning its tile storage.
    pub fn on_terrain_shared(mut self, t: Arc<Terrain>, on: Vec<Vec<bool>>) -> Surface {
        let c = Arc::make_mut(&mut self.cut);
        c.terrain = Some(t);
        let mut on = on.into_iter();
        for pc in &mut c.pieces {
            let flags = on.next().unwrap_or_default();
            match Arc::get_mut(pc) {
                Some(pc) => pc.on = flags,
                None => {
                    *pc = Arc::new(PieceCut {
                        piece: pc.piece.clone(),
                        tris: pc.tris.clone(),
                        on: flags,
                    })
                }
            }
        }
        self
    }

    pub fn pieces(&self) -> Pieces<'_> {
        Pieces(&self.cut.pieces)
    }

    /// Whether `other` holds this very cut, not a copy (M15's tests).
    #[cfg(test)]
    pub(crate) fn same_cut(&self, other: &Surface) -> bool {
        Arc::ptr_eq(&self.cut, &other.cut)
    }

    /// Whether `p` (µm, x and z) lies in triangle `t` of piece `q`, its edges included.
    pub fn inside(&self, q: u32, t: u32, p: [i64; 2]) -> bool {
        let Some((v, ..)) = self
            .cut
            .pieces
            .get(q as usize)
            .and_then(|l| l.tris.get(t as usize))
        else {
            return false;
        };
        let p = [i128::from(p[0]), i128::from(p[1])];
        (0..3).all(|k| orient(v[k], v[(k + 1) % 3], p) >= 0)
    }

    /// Whether `p` (µm, x and z) lies in a triangle of more than no area, its edges included, found through the
    /// cells: when it does, `crate::ground::exits::piece_of` finds a piece holding it too (the same triangles, the same
    /// test), without reading every triangle of the surface.
    pub fn holds(&self, p: [i64; 2]) -> bool {
        let p = [i128::from(p[0]), i128::from(p[1])];
        let Some(qs) = self.cut.cells.get(&(cell(p[0]), cell(p[1]))) else {
            return false;
        };
        qs.iter().any(|&q| {
            self.cut.pieces[q as usize].tris.iter().any(|(v, ..)| {
                orient(v[0], v[1], v[2]) != 0
                    && (0..3).all(|k| orient(v[k], v[(k + 1) % 3], p) >= 0)
            })
        })
    }

    /// The piece and triangle holding `p`, other than piece `not`.
    fn locate(&self, p: [i128; 2], not: u32) -> Option<(u32, u32)> {
        let qs = self.cut.cells.get(&(cell(p[0]), cell(p[1])))?;
        qs.iter().filter(|&&q| q != not).find_map(|&q| {
            self.cut.pieces[q as usize]
                .tris
                .iter()
                .position(|(v, ..)| (0..3).all(|k| orient(v[k], v[(k + 1) % 3], p) >= 0))
                .map(|t| (q, t as u32))
        })
    }

    /// The piece and triangle, other than piece `not`, that a walk from `p` toward `to` enters: it holds `p`, and on
    /// every edge `p` lies on, `to` is on its side. At a corner several squares hold `p`; only this one is ahead.
    fn enter(&self, p: [i128; 2], to: [i128; 2], not: u32) -> Option<(u32, u32)> {
        let qs = self.cut.cells.get(&(cell(p[0]), cell(p[1])))?;
        qs.iter().filter(|&&q| q != not).find_map(|&q| {
            self.cut.pieces[q as usize]
                .tris
                .iter()
                .position(|(v, ..)| {
                    (0..3).all(|k| {
                        let (a, b) = (v[k], v[(k + 1) % 3]);
                        let o = orient(a, b, p);
                        o > 0 || (o == 0 && orient(a, b, to) >= 0)
                    })
                })
                .map(|t| (q, t as u32))
        })
    }

    /// The surface's height at `p` in triangle `t` of piece `q`, µm.
    fn height(&self, q: u32, t: u32, p: [i128; 2]) -> i64 {
        let (v, idx, _) = &self.cut.pieces[q as usize].tris[t as usize];
        let heights = std::array::from_fn(|k| {
            i128::from(self.cut.pieces[q as usize].piece.vertices[idx[k] as usize][1]) * 1000
        });
        let terrain = self.cut.terrain_at(q, t).map(Arc::as_ref);
        triangle_height(v, heights, terrain, p)
    }

    /// Captures a fixed triangle off-clock, retaining only its authoritative terrain handle.
    pub fn rebind_triangle(&self, q: u32, t: u32, piece_offset: u32) -> R<RebindTriangle> {
        crate::commit::off_clock();
        let Some((v, idx, _)) = self
            .cut
            .pieces
            .get(q as usize)
            .and_then(|l| l.tris.get(t as usize))
        else {
            return refuse("edit.body-stale", "prepared triangle missing");
        };
        if orient(v[0], v[1], v[2]) <= 0 {
            return refuse("edit.body-stale", "prepared triangle orientation");
        }
        let piece = q.checked_add(piece_offset).ok_or_else(|| Refusal {
            name: "out-of-range",
            detail: "piece index".into(),
        })?;
        Ok(RebindTriangle {
            piece,
            tri: t,
            node: self.node,
            vertices: *v,
            heights: std::array::from_fn(|k| {
                i128::from(self.cut.pieces[q as usize].piece.vertices[idx[k] as usize][1]) * 1000
            }),
            terrain: self.cut.terrain_at(q, t).cloned(),
        })
    }

    /// A body standing at `at` (its frame's position, µm) on this surface, at rest: `off-surface` when no piece
    /// holds it.
    pub fn place(&self, id: Id, frame: Frame, at: Vec3, orientation: Quat) -> R<Body> {
        let p = [i128::from(at.x), i128::from(at.z)];
        let Some((q, t)) = self.locate(p, NONE) else {
            return refuse("off-surface", format!("({}, {}) µm", at.x, at.z));
        };
        Ok(Body {
            id,
            pose: Pose {
                frame,
                position: Vec3::new(at.x, self.height(q, t, p), at.z),
                orientation,
                support: Support::Surface {
                    surface: self.node,
                    height: 0,
                },
            },
            linear: Vec3::ZERO,
            piece: q,
            tri: t,
        })
    }

    /// Certifies continuous support for this exact level chord, without changing the body.
    /// The caller must use the surface selected for the body's admitted build. The frame,
    /// support offset and both endpoint heights remain exact; edges never slide here.
    pub fn check_level_chord(&self, body: &Body, end: Vec3) -> R<()> {
        let Support::Surface { surface, height } = body.pose.support else {
            return refuse("level-chord.unsupported", "body has no surface support");
        };
        if surface != self.node
            || body.pose.frame.node != self.node
            || body.pose.frame.slot.is_some()
        {
            return refuse(
                "level-chord.unsupported",
                "frame or support does not name this surface",
            );
        }
        let start = body.pose.position;
        let from = [i128::from(start.x), i128::from(start.z)];
        let to = [i128::from(end.x), i128::from(end.z)];
        let Some(y) = start.y.checked_sub(height) else {
            return refuse(
                "level-chord.unsupported",
                "support height is not representable",
            );
        };
        if end.y != start.y
            || !self.inside(body.piece, body.tri, [start.x, start.z])
            || self.height(body.piece, body.tri, from) != y
        {
            return refuse(
                "level-chord.unsupported",
                "start or endpoint changed support height",
            );
        }
        if !self.holds([end.x, end.z]) {
            return refuse("level-chord.unsupported", "endpoint is outside the surface");
        }
        let mut crossed = Vec::new();
        let check = |q: u32, t: u32| {
            let (v, idx, _) = &self.cut.pieces[q as usize].tris[t as usize];
            if orient(v[0], v[1], v[2]) <= 0 {
                return false;
            }
            crossed.push(*v);
            if let Some(terrain) = self.cut.terrain_at(q, t) {
                return terrain.check_level_chord(from, to, v, y);
            }
            // A plane's height along a line is affine: equality at both ends proves
            // every point in each traversed triangle, without rounding the plane.
            [from, to].iter().all(|&p| {
                let mut sum = Some(0i128);
                for k in 0..3 {
                    let weight = orient(v[(k + 1) % 3], v[(k + 2) % 3], p);
                    let delta =
                        i128::from(self.cut.pieces[q as usize].piece.vertices[idx[k] as usize][1])
                            * 1000
                            - i128::from(y);
                    sum =
                        sum.and_then(|s| weight.checked_mul(delta).and_then(|w| s.checked_add(w)));
                }
                sum == Some(0)
            })
        };
        match self.walk_checked(body.piece, body.tri, from, to, check, false) {
            Some((q, t, p))
                if p == to
                    && self.height(q, t, p) == y
                    && crate::ground::scene::chord_covered(from, to, &crossed) =>
            {
                Ok(())
            }
            _ => refuse(
                "level-chord.unsupported",
                "chord lacks continuous level support",
            ),
        }
    }

    /// Walks from `p` (in triangle `t` of piece `q`) toward `target`: where it ends, in which piece and triangle.
    fn walk(&self, q: u32, t: u32, from: [i128; 2], to: [i128; 2]) -> (u32, u32, [i128; 2]) {
        self.walk_checked(q, t, from, to, |_, _| true, true)
            .expect("ordinary traversal does not refuse")
    }

    fn walk_checked(
        &self,
        mut q: u32,
        mut t: u32,
        from: [i128; 2],
        to: [i128; 2],
        mut check: impl FnMut(u32, u32) -> bool,
        slide: bool,
    ) -> Option<(u32, u32, [i128; 2])> {
        let (mut p, mut target) = (from, to);
        let mut legal = (q, t, p);
        let mut entry: Option<usize> = None;
        let mut passes = 0;
        let mut steps = 0;
        loop {
            steps += 1;
            if steps > WALK {
                return Some(legal);
            }
            if !check(q, t) {
                return None;
            }
            let (v, _, adj) = &self.cut.pieces[q as usize].tris[t as usize];
            let out: Vec<usize> = (0..3)
                .filter(|&k| orient(v[k], v[(k + 1) % 3], target) < 0)
                .collect();
            if out.is_empty() {
                return Some((q, t, target));
            }
            // The edge the line leaves by: the only one the target is past, or, of the two that meet at the corner
            // opposite the edge it came in by, the one on that corner's side of the line.
            let k = match (entry, out.as_slice()) {
                (_, [k]) => *k,
                _ => {
                    let apex = match entry {
                        Some(e) => (e + 2) % 3,
                        None => {
                            let (a, b) = (out[0], out[1]);
                            if (a + 1) % 3 == b { b } else { a }
                        }
                    };
                    let s = orient(p, target, v[apex]);
                    // The edge ending at the apex when the apex is left of the line (or on it), else the one from it.
                    let k = if s >= 0 { (apex + 2) % 3 } else { apex };
                    if out.contains(&k) { k } else { out[0] }
                }
            };
            let (a, b) = (v[k], v[(k + 1) % 3]);
            if adj[k] < SEAM {
                let n = adj[k];
                entry = (0..3).find(|&e| self.cut.pieces[q as usize].tris[n as usize].2[e] == t);
                t = n;
                continue;
            }
            // The piece's edge: where the line meets it, rounded toward where the walk stands, and just past it.
            let (op, ot) = (orient(a, b, p).max(0), orient(a, b, target));
            let den = op - ot;
            let at = |round_out: bool| -> [i128; 2] {
                let mut c = [0i128; 2];
                for i in 0..2 {
                    let n = (target[i] - p[i]) * op;
                    let f = if round_out {
                        // Away from p: up in magnitude.
                        (n.abs() + den - 1) / den * n.signum()
                    } else {
                        n / den
                    };
                    c[i] = p[i] + f;
                }
                c
            };
            let c = at(false);
            if !(0..3).all(|e| orient(v[e], v[(e + 1) % 3], c) >= 0) {
                return Some(legal);
            }
            legal = (q, t, c);
            let past = at(true);
            if let Some((nq, nt)) = (adj[k] == SEAM)
                .then(|| self.enter(past, target, q))
                .flatten()
            {
                (q, t, p) = (nq, nt, past);
                legal = (q, t, p);
                entry = None;
                continue;
            }
            if !slide {
                return None;
            }
            passes += 1;
            if passes > PASSES {
                return Some(legal);
            }
            // Slide: the rest of the move along the edge, kept on the piece's side of it.
            let (e, rest) = (
                [b[0] - a[0], b[1] - a[1]],
                [target[0] - c[0], target[1] - c[1]],
            );
            let ee = e[0] * e[0] + e[1] * e[1];
            let dot = rest[0] * e[0] + rest[1] * e[1];
            let mut s = [c[0] + dot * e[0] / ee, c[1] + dot * e[1] / ee];
            let inward = [-e[1].signum(), e[0].signum()];
            let mut nudge = 0;
            while orient(a, b, s) < 0 && nudge < 4 {
                s = [s[0] + inward[0], s[1] + inward[1]];
                nudge += 1;
            }
            if s == c || orient(a, b, s) < 0 {
                return Some(legal);
            }
            p = c;
            target = s;
            entry = None;
        }
    }

    /// A tick's move across a top's edge that rises or falls the tick's reach or more (#6960: Eden's footpaths, 150 mm
    /// up, a 70 mm reach at 1.4 m/s and 50 ms): the body is carried from the foot of the edge to its top at walking
    /// speed, never through the top. Going up, it walks to the foot (the last point of the move on its own side of
    /// the edge, found by halving the move) and rises there with what the reach leaves; going down, it walks just past
    /// the edge and sinks there. Between the two heights it stands over the lower ground, in the air by what is left
    /// of the climb (its position above the surface's height plus its support's), and the next tick goes on from
    /// that height: up, the rest of the rise, then onto the top once it is within the reach (the third walk); down,
    /// the rest of the fall. A body that stops mid-climb (no move asked) stands on the ground again at once.
    /// Returns where the tick ends: piece, triangle, point and height.
    fn edge(
        &self,
        body: &Body,
        p: [i128; 2],
        want: [i128; 2],
        reach: i128,
        offset: i128,
    ) -> (u32, u32, [i128; 2], i128) {
        const PARTS: i128 = 1 << 10;
        let y0 = i128::from(body.pose.position.y);
        let at = |s: i128| {
            let to = [
                p[0] + div_round(want[0] * s, PARTS),
                p[1] + div_round(want[1] * s, PARTS),
            ];
            let (q, t, e) = self.walk(body.piece, body.tri, p, to);
            (q, t, e, i128::from(self.height(q, t, e)) + offset)
        };
        let end = at(PARTS).3;
        let (up, half) = (end > y0, y0 + (end - y0) / 2);
        // On the body's own side of the edge: up, at most half way up from the body; down, above half way down.
        let near = |h: i128| if up { h <= half } else { h > half };
        let foot = if !near(at(0).3) {
            0
        } else {
            let (mut lo, mut hi) = (0, PARTS);
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                if near(at(mid).3) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            if up { lo } else { hi }
        };
        let (q, t, f, under) = at(foot);
        let (ax, az) = (f[0] - p[0], f[1] - p[1]);
        let left = (reach * reach - ax * ax - az * az).max(0).isqrt();
        let y = if up { (y0 + left).min(end) } else { y0 - left };
        (q, t, f, y.max(under))
    }

    /// One tick of walking: `body` moves by `input` for `dt` µs, ending at world time `at`. Returns T6's motion
    /// sample when its pose or velocity changed, and nothing when neither did.
    pub fn step(
        &self,
        body: &mut Body,
        input: ControllerInput,
        dt: Micros,
        at: Micros,
    ) -> R<Option<HandOff>> {
        let Mode::Surface = input.mode;
        if dt <= 0 {
            return refuse("tick-not-positive", format!("{dt} µs"));
        }
        if !matches!(body.pose.support, Support::Surface { surface, .. } if surface == self.node) {
            return refuse(
                "support-not-this-surface",
                "the body stands on another surface",
            );
        }
        let (dt, m) = (i128::from(dt), 1_000_000i128);
        let p = [
            i128::from(body.pose.position.x),
            i128::from(body.pose.position.z),
        ];
        let want = [
            div_round(i128::from(input.velocity.x) * dt, m),
            div_round(i128::from(input.velocity.z) * dt, m),
        ];
        let (mut q, mut t, mut e) = if want == [0, 0] {
            (body.piece, body.tri, p)
        } else {
            self.walk(body.piece, body.tri, p, [p[0] + want[0], p[1] + want[1]])
        };
        let offset = match body.pose.support {
            Support::Surface { height, .. } => i128::from(height),
            Support::Slot | Support::Volume { .. } | Support::Track | Support::None => 0,
        };
        let mut y = i128::from(self.height(q, t, e)) + offset;
        // Speed is along the surface (N11a, #2735): on a slope the move is walked again, shortened by the cosine of
        // the line just walked (its length on the plan over its length on the surface), once.
        let dy = y - i128::from(body.pose.position.y);
        if dy != 0 && want != [0, 0] {
            let (hx, hz) = (e[0] - p[0], e[1] - p[1]);
            let h2 = hx * hx + hz * hz;
            let (h, l) = (h2.isqrt(), (h2 + dy * dy).isqrt());
            if h > 0 {
                let w = [div_round(want[0] * h, l), div_round(want[1] * h, l)];
                (q, t, e) = self.walk(body.piece, body.tri, p, [p[0] + w[0], p[1] + w[1]]);
                y = i128::from(self.height(q, t, e)) + offset;
                // At a top's edge (a step onto ground cover, not a slope) the walk again still climbs the whole rise,
                // so the move on the surface would be longer than the speed allows (#6817: 73 mm a tick onto a path
                // 40 mm up): it is walked a third time, across what the tick's reach leaves after the rise. On an even
                // slope the second walk is within the reach and this never runs; where a slope eases within the tick
                // (a crest) it may, and keeps that tick within the speed too. A rise or fall of the reach or more is
                // climbed at the edge (#6960, [`Surface::edge`]).
                let reach = (want[0] * want[0] + want[1] * want[1]).isqrt();
                let rise = y - i128::from(body.pose.position.y);
                let (hx, hz) = (e[0] - p[0], e[1] - p[1]);
                let len = (hx * hx + hz * hz + rise * rise).isqrt();
                if len * 1000 > reach * 1001 && rise.abs() < reach {
                    let across = (reach * reach - rise * rise).isqrt();
                    let w = [
                        div_round(want[0] * across, reach),
                        div_round(want[1] * across, reach),
                    ];
                    (q, t, e) = self.walk(body.piece, body.tri, p, [p[0] + w[0], p[1] + w[1]]);
                    y = i128::from(self.height(q, t, e)) + offset;
                } else if len * 1000 > reach * 1001 {
                    (q, t, e, y) = self.edge(body, p, want, reach, offset);
                }
            }
        }
        let fit = |v: i128| i64::try_from(v).map_err(|_| ());
        let (Ok(x), Ok(z)) = (fit(e[0]), fit(e[1])) else {
            return refuse("out-of-range", "a position past 64 bits");
        };
        let position = Vec3::new(x, y as i64, z);
        let old = body.pose.position;
        let v = |d: i128| fit(div_round(d * m, dt)).unwrap_or(0);
        let linear = Vec3::new(v(e[0] - p[0]), v(y - i128::from(old.y)), v(e[1] - p[1]));
        let changed = position != old || linear != body.linear;
        body.pose.position = position;
        body.linear = linear;
        body.piece = q;
        body.tri = t;
        Ok(changed.then_some(HandOff {
            node: body.id,
            at,
            from: Owner::Mover,
            to: Owner::Mover,
            pose: body.pose,
            linear,
            angular: Vec3::ZERO,
        }))
    }
}

/// The body crosses into `frame` onto `to` (another node's surface) at world time `at`: T4's hand-off keeps its
/// motion in the root frame, and T1's leave and arrive, inside zone `zone` of the world `lineage`, carry it under the
/// one id `transfer`. The scene holds the body as it stands; it is changed only when the crossing is made.
/// `off-surface` when the body would not stand on `to`.
#[allow(clippy::too_many_arguments)]
pub fn cross(
    scene: &mut Scene,
    body: &Body,
    to: &Surface,
    frame: Frame,
    at: Micros,
    transfer: Id,
    lineage: Scope,
    zone: Id,
) -> R<(Body, [TransferRec; 2])> {
    let pose_refusal = |e: replica::pose::PoseRefusal| Refusal {
        name: e.name(),
        detail: "the crossing".into(),
    };
    let mut next = scene.clone();
    let support = Support::Surface {
        surface: to.node,
        height: 0,
    };
    let (h, _) = next
        .hand_off(body.id, at, frame, support, Owner::Mover, Vec3::ZERO)
        .map_err(pose_refusal)?;
    let mut b = to.place(body.id, frame, h.pose.position, h.pose.orientation)?;
    b.linear = h.linear;
    *scene = next;
    let pose = b.pose;
    Ok((
        b,
        [
            TransferRec::Leave {
                transfer,
                node: body.id,
                lineage,
                zone,
                pose,
            },
            TransferRec::Arrive {
                transfer,
                carried: Vec::new(),
            },
        ],
    ))
}

/// Already-prepared support surfaces selected by the body's admitted build.
pub trait Floors {
    fn for_build(
        &self,
        build: replica::kinds::sizes::Build,
    ) -> Option<&std::collections::BTreeMap<Id, Surface>>;

    /// Whether `at` (µm, `node`'s frame) lies over water or wading ground on `node` (E11d: what a body climbing out of
    /// a seat may pass over). None known here: never.
    fn wet(&self, _node: Id, _at: Vec3) -> bool {
        false
    }

    /// Whether `at` (µm, `node`'s frame) is dry ground sealed off, for a body of `build`, from the main ground: the part
    /// of the ground that holds the world's entry, where Souls are born (`crate::walk::town::Town::set_entry`), on the
    /// map for the body's size. A pocket no walk from there reaches: a restart never places a body there, nor does a
    /// climb out land one there. No entry known, or no dry ground at `at`: never.
    fn sealed(&self, _node: Id, _at: Vec3, _build: replica::kinds::sizes::Build) -> bool {
        false
    }
}
impl Floors for std::collections::BTreeMap<Id, Surface> {
    fn for_build(
        &self,
        build: replica::kinds::sizes::Build,
    ) -> Option<&std::collections::BTreeMap<Id, Surface>> {
        (build.size == replica::kinds::sizes::Size::Standard).then_some(self)
    }
}

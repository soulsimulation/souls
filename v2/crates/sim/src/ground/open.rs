//! The open ground read again only where a change was (Engine v2 G3b, #3449). Cutting the whole of Eden's open ground
//! takes seconds; a set-down or an edit on it changes a few squares.
//!
//! - **By child.** [`Index`] keeps the open ground's scene as the parts its children give (`Scene::of_child`: a named
//!   place's water or outline, or everything standing in one child's subtree), each with its bounds, and the ground's
//!   own doorways. [`Scene::of`] is the same parts in the children's order, so a scene put together from some of them
//!   lists its boxes in the order the whole one does, and each square is cut from the same boxes in the same order.
//! - **What a change cuts again** ([`Index::recut`]): the children holding the nodes a part changes, read again from
//!   the tree it leaves, and the squares that meet their old or new bounds, grown by [`affect`] and by the reach of
//!   any doorway near them (a box beside a doorway sets how deep it is). Each changed child's squares are found from
//!   its own bounds (#5216): changes whose squares meet are cut together as one box of squares, and changes far apart
//!   leave the squares between them as they are. Each box of squares is cut from a scene of the parts that meet it,
//!   grown by [`SELECT`] and twice the widest doorway, on the terrain under it alone.
//! - **What it gives back**: each square's dry pieces, its doorways' meets and its wet pieces. A thing standing on a
//!   shore takes its ground from the water as from the dry ground, so a square's water is cut again with it (#5602),
//!   each piece with its water's index in the whole scene; the shores and wet portals between the new pieces and
//!   their neighbours are found again by the route map (`crate::routes::Map::replace_squares`). A doorway whose meets
//!   changed has its building read again on the new meets (`crate::walk::town`).
//! - **When it cannot** (refused with why: the whole open ground is built again): the ground node itself, a water, a
//!   named place's outline or ground cover is changed (the water and the squares' extent are cut from them), or a
//!   changed square lies outside the squares cut so far.

use super::Turn;
use super::scene::{Doorway, Scene, TREAD_DEPTH, Terrain, Xz};
use super::{Meet, OpenGround, Piece, SQUARE, Wet, prepare};
use replica::ids::Id;
use replica::tree::{Handle, Tree};
use replica::world_model::show;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// How far past a changed child's bounds its squares are cut again, µm, at least: more than a standard body's radius
/// with its margin, which a box is grown by. A larger body's cut reaches further ([`affect`]).
pub const AFFECT: i64 = 1_000_000;
/// What [`AFFECT`] keeps past a standard body's clearance (280 mm radius, its margin and 1 mm), µm: kept past every
/// class's.
const AFFECT_SLACK: i64 =
    AFFECT - (replica::kinds::sizes::Size::Standard.radius_mm() + super::MARGIN + 1) * 1000;

/// How far past a changed child's bounds its squares are cut again for a body of `radius` mm (S13b): [`AFFECT`], or
/// the body's clearance (the radius, its margin and 1 mm, which a box is grown by) with the same slack when that
/// reaches further, as a giant's does.
pub fn affect(radius: i64) -> i64 {
    AFFECT.max((radius + super::MARGIN + 1) * 1000 + AFFECT_SLACK)
}
/// How far past the squares cut again their scene reaches, besides twice the widest doorway, µm: a doorway's depth is
/// set by the boxes either side of it, and its passage reaches past the wall.
pub const SELECT: i64 = 4_000_000;
/// How far past its middle a doorway's cut can reach, besides half its width, µm: the wall's depth, the passage past
/// it and a body's radius.
const DOOR_REACH: i64 = 3_000_000;

/// One child's part of the open ground's scene, and its bounds (x and z, µm), none when it holds no geometry.
#[derive(Clone)]
struct Part {
    scene: Arc<Scene>,
    bb: Option<[i64; 4]>,
}

/// The open ground's scene by child (see the module's notes). Cheap to clone.
#[derive(Clone)]
pub struct Index {
    ground: Id,
    parts: Arc<BTreeMap<Id, Part>>,
    gates: Arc<Vec<Doorway>>,
    terrain: Option<Arc<Terrain>>,
    /// Half the widest doorway, µm.
    widest: i64,
    /// The children that hold waters, in the ground's order, each with how many (#8366): a water's wet pieces carry
    /// its index in the whole scene's waters, so a change may cut only its own squares when every other water keeps
    /// its index.
    waters: Arc<Vec<(Id, usize)>>,
}

/// A square cut again: where it is, its dry pieces, its doorways' meets, per piece and triangle whether it lies on
/// the terrain, and its wet pieces, each with its water's index in the whole open ground's scene (#5602).
pub type Square = ((i32, i32), Vec<Piece>, Vec<Meet>, Vec<Vec<bool>>, Wet);

/// The squares a change cuts again: each with its dry pieces, the doorways' meets on them, per piece and triangle
/// whether it lies on the terrain, and its wet pieces; and the index as the change leaves it.
pub struct Recut {
    pub(crate) headroom: super::Headroom,
    pub squares: Vec<Square>,
    pub index: Index,
    /// Whether the open ground's own doorways (its gates, placed by the buildings whose rooms they lead into) changed:
    /// a building with a doorway onto the ground placed, moved or removed (S13).
    pub gates_moved: bool,
    /// The children near the change whose own part of the scene reads otherwise for it (a deck whose tread came or
    /// went with what stands before it, #5906): their floors are read again too (#8213).
    pub near: Vec<Id>,
    /// Where the open ground's terrain changed (#8366): a box round each tile's changed samples. Empty when it did not.
    pub terrain_at: Vec<[i64; 4]>,
}

impl Index {
    /// The tops a body walks on ([`Terrain::with_tops`]): every child's ground cover (#5906) and the tops of its low
    /// boxes wide enough to stand on (#5916, [`crate::ground::scene::box_tops`]).
    pub fn tops(&self) -> Vec<crate::ground::scene::Surface> {
        self.parts
            .values()
            .flat_map(|p| p.scene.covers.iter().chain(&p.scene.tops).cloned())
            .collect()
    }

    /// Each child's part of the open ground's scene, in no set order (#6290: the box what stands on it covers).
    pub fn scenes(&self) -> impl Iterator<Item = &Scene> {
        self.parts.values().map(|p| &*p.scene)
    }

    /// The child of the ground whose part of the scene holds the doorway `link` (a step off one of its floors, a
    /// doorway it places), if one does (#8213).
    pub fn holder(&self, link: Id) -> Option<Id> {
        self.parts
            .iter()
            .find(|(_, p)| p.scene.doorways.iter().any(|d| d.link == link))
            .map(|(k, _)| *k)
    }

    /// The open ground's own doorways (its gates), as the index holds them: for tests.
    #[cfg(test)]
    pub fn gates(&self) -> &[Doorway] {
        &self.gates
    }

    /// Each child's part of the scene, by child, as text: for tests, which hold an index cut alone against a whole one.
    #[cfg(test)]
    pub fn parts(&self) -> BTreeMap<Id, String> {
        let text = |p: &Part| format!("{:?} {:?}", p.bb, p.scene);
        self.parts.iter().map(|(k, p)| (*k, text(p))).collect()
    }

    /// Whether `other` is this very index (the same shared handles), for [`crate::walk::town::Basis::same`].
    pub fn same(&self, other: &Index) -> bool {
        self.ground == other.ground
            && Arc::ptr_eq(&self.parts, &other.parts)
            && Arc::ptr_eq(&self.gates, &other.gates)
            && self.widest == other.widest
    }
}

fn grow(b: [i64; 4], d: i64) -> [i64; 4] {
    [b[0] - d, b[1] - d, b[2] + d, b[3] + d]
}

fn meets(a: &[i64; 4], b: &[i64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

fn join(a: Option<[i64; 4]>, b: [i64; 4]) -> [i64; 4] {
    match a {
        None => b,
        Some(a) => [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ],
    }
}

fn ring_bb(bb: &mut Option<[i64; 4]>, ring: &[Xz]) {
    for p in ring {
        *bb = Some(join(*bb, [p[0], p[1], p[0], p[1]]));
    }
}

/// A doorway's reach on the open ground: its middle, grown by half its width and [`DOOR_REACH`].
fn door_bb(d: &Doorway) -> [i64; 4] {
    grow(
        [d.at[0], d.at[1], d.at[0], d.at[1]],
        d.width / 2 + DOOR_REACH,
    )
}

fn bounds(s: &Scene) -> Option<[i64; 4]> {
    let mut bb = None;
    for b in &s.solids {
        ring_bb(&mut bb, &b.ring);
    }
    for f in s.footprints.iter().chain(&s.covers) {
        ring_bb(&mut bb, &f.ring);
    }
    for d in &s.doorways {
        bb = Some(join(bb, door_bb(d)));
    }
    for w in &s.waters {
        ring_bb(&mut bb, &w.ring);
        ring_bb(&mut bb, &w.line);
        bb = bb.map(|b| grow(b, w.width / 2));
    }
    for a in &s.areas {
        ring_bb(&mut bb, a);
    }
    bb
}

/// The ground's children (the ground at `gh` in `tree`) whose parts of the scene in `parts` hold waters, in the
/// ground's order, each with how many: the order the whole scene lists its waters in.
fn water_order(tree: &Tree, gh: Handle, parts: &BTreeMap<Id, Part>) -> Vec<(Id, usize)> {
    tree.children(gh)
        .unwrap_or(&[])
        .iter()
        .filter_map(|&c| tree.node(c).map(|n| n.id()))
        .filter_map(|id| Some((id, parts.get(&id)?.scene.waters.len())))
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// How far past the open ground's extent a thing may stand on a ground with no terrain, µm (#3958): 100 m.
pub const REACH: i64 = 100_000_000;

/// Why the nodes `changed` leave something off the open ground `ground` (#3958), read from the tree `after` they were
/// changed into from `before`: a child of the ground whose geometry reaches past the ground's extent. The extent is
/// the box the terrain's tiles cover, or, with no terrain, the box of the ground's children's origins grown by
/// [`REACH`], each joined with the changed children's old bounds (a thing already there may stay). The open ground is
/// cut in squares over its whole extent, so a thing far off it would have the walkers' maps cut squares without end.
pub fn off_ground(
    before: &Tree,
    after: &Tree,
    ground: Id,
    changed: &[Id],
) -> Result<Option<String>, String> {
    let (Some(gb), Some(ga)) = (before.handle(ground), after.handle(ground)) else {
        return Ok(None);
    };
    let index = Index {
        ground,
        parts: Arc::default(),
        gates: Arc::default(),
        terrain: None,
        widest: 0,
        waters: Arc::default(),
    };
    // A terrain edit may grow the ground (`expand`, `land extend`): things may reach as far as it reaches after.
    let terrain = match (
        Terrain::extent(before, ground)?,
        Terrain::extent(after, ground)?,
    ) {
        (Some(a), Some(b)) => Some(join(Some(a), b)),
        (a, b) => a.or(b),
    };
    let mut extent = match terrain {
        Some(t) => Some(t),
        None => {
            let mut bb = None;
            for &c in before.children(gb).unwrap_or(&[]) {
                if let Some(p) = before.node(c).and_then(|n| n.place()) {
                    let (x, z) = (p.position.x, p.position.z);
                    bb = Some(join(bb, [x, z, x, z]));
                }
            }
            bb.map(|b| grow(b, REACH))
        }
    };
    for k in index.children(before, changed) {
        if let Some(h) = before.handle(k)
            && let Some(b) = reach(before, gb, h)?
        {
            extent = Some(join(extent, b));
        }
    }
    let Some(extent) = extent else {
        return Ok(None);
    };
    for k in index.children(after, changed) {
        let Some(h) = after.handle(k) else { continue };
        let Some(b) = reach(after, ga, h)? else {
            continue;
        };
        if b[0] < extent[0] || b[1] < extent[1] || b[2] > extent[2] || b[3] > extent[3] {
            return Ok(Some(format!(
                "{} reaches x {} to {} mm, z {} to {} mm, past the open ground's x {} to {} mm, z {} to {} mm",
                show(k),
                b[0] / 1000,
                b[2] / 1000,
                b[1] / 1000,
                b[3] / 1000,
                extent[0] / 1000,
                extent[2] / 1000,
                extent[1] / 1000,
                extent[3] / 1000
            )));
        }
    }
    Ok(None)
}

/// Where the ground's child at `h` reaches on the ground's plan (ground at `gh`), µm: the box of its geometry, or, with
/// none (a thing no walker meets, a loose beam), its origin.
fn reach(tree: &Tree, gh: Handle, h: Handle) -> Result<Option<[i64; 4]>, String> {
    if let Some(b) = bounds(&Scene::of_child(tree, gh, h, None)?) {
        return Ok(Some(b));
    }
    Ok(super::scene::xform_to(tree, h, gh)
        .ok()
        .map(|x| [x.pos.x, x.pos.z, x.pos.x, x.pos.z]))
}

/// The square (i, j) as a box, µm.
fn square_bb((i, j): (i32, i32)) -> [i64; 4] {
    let s = SQUARE * 1000;
    let (x, z) = (i64::from(i) * s, i64::from(j) * s);
    [x, z, x + s, z + s]
}

impl Index {
    /// The open ground `ground` of `tree`, by child, on `terrain`: the ground's terrain as the town read it, shared, not
    /// read again (M15, #5514).
    pub fn of(tree: &Tree, ground: Id, terrain: Option<Arc<Terrain>>) -> Result<Index, String> {
        let gh = tree.handle(ground).ok_or("no such ground")?;
        let mut parts = BTreeMap::new();
        for &c in tree.children(gh).ok_or("the ground")? {
            let id = tree.node(c).ok_or("a node that is gone")?.id();
            let scene = Scene::of_child(tree, gh, c, terrain.as_deref())?;
            let bb = bounds(&scene);
            parts.insert(
                id,
                Part {
                    scene: Arc::new(scene),
                    bb,
                },
            );
        }
        let gates = Scene::ground_doorways(tree, gh)?;
        let waters = Arc::new(water_order(tree, gh, &parts));
        let widest = parts
            .values()
            .flat_map(|p| &p.scene.doorways)
            .chain(&gates)
            .map(|d| d.width / 2)
            .max()
            .unwrap_or(0);
        Ok(Index {
            ground,
            parts: Arc::new(parts),
            gates: Arc::new(gates),
            terrain,
            widest,
            waters,
        })
    }

    /// The child of the ground that holds `node` in `tree` (itself when it is one); `None` for the ground itself or a
    /// node not on it.
    fn child_of(&self, tree: &Tree, node: Id) -> Option<Id> {
        let mut up = node;
        loop {
            let p = tree.node(tree.handle(up)?)?.parent()?;
            if p == self.ground {
                return Some(up);
            }
            up = p;
        }
    }

    /// The open ground it indexes.
    pub fn ground(&self) -> Id {
        self.ground
    }

    /// The terrain its parts were read on, shared (no tops).
    pub fn terrain(&self) -> Option<Arc<Terrain>> {
        self.terrain.clone()
    }

    /// The children of the ground holding the nodes `ids` in `tree`.
    pub fn children(&self, tree: &Tree, ids: &[Id]) -> BTreeSet<Id> {
        ids.iter().filter_map(|&n| self.child_of(tree, n)).collect()
    }

    /// The squares the nodes `changed` change, cut again from the tree `after` (`before`: the children of the ground
    /// that held them in the tree they were changed on, [`Index::children`]), for a body of `radius` mm; `cut`: the squares cut so far, with their meets. `None` when the whole open
    /// ground must be built again, with why (see the module's notes). `terrain`: the change sets the ground's tiles
    /// too ([`crate::ground::terrain_only`]), cut again where they differ (#8366).
    pub fn recut(
        &self,
        before: &BTreeSet<Id>,
        after: &Tree,
        changed: &[Id],
        radius: i64,
        terrain: bool,
        cut: &dyn Fn((i32, i32)) -> Option<Vec<Meet>>,
    ) -> Result<Recut, &'static str> {
        let gh = after.handle(self.ground).ok_or("no ground")?;
        let mut kids = before.clone();
        for &n in changed {
            if n == self.ground {
                return Err("the ground itself");
            }
            kids.extend(self.child_of(after, n));
        }
        let mut parts = (*self.parts).clone();
        // Each changed child's bounds, before and after, and each changed gate's: each is cut again about itself
        // (#5216), never all that lies between two changes far apart.
        let mut changed_bbs: Vec<[i64; 4]> = Vec::new();
        // #8366: new tiles are cut again where their samples differ, the rest of the terrain shared as it was. A tile
        // that came or went, or another tile size, moves the squares' extent: the whole ground is built.
        let (now, terrain_at) = match (terrain, &self.terrain) {
            (false, t) => (t.clone(), Vec::new()),
            (true, Some(old)) => {
                let new = Terrain::of(after, self.ground)
                    .map_err(|_| "the terrain")?
                    .ok_or("the terrain came or went")?;
                let (t, at) = old.changed(&new).ok_or("terrain tiles that came or went")?;
                (Some(Arc::new(t)), at)
            }
            (true, None) => return Err("the terrain came or went"),
        };
        changed_bbs.extend(terrain_at.iter().copied());
        for &k in &kids {
            let old = parts.remove(&k);
            let new = match after.handle(k) {
                Some(h) if after.node(h).and_then(|n| n.parent()) == Some(self.ground) => {
                    let scene = Scene::of_child(after, gh, h, now.as_deref())
                        .map_err(|_| "a child that cannot be read")?;
                    let bb = bounds(&scene);
                    Some(Part {
                        scene: Arc::new(scene),
                        bb,
                    })
                }
                _ => None,
            };
            for p in old.iter().chain(&new) {
                // A place's outline only widens the squares cut (`OpenGround::squares`), which the town's edge check
                // reads ([`crate::walk::town`]'s `inner`); a water is cut with its squares when every other water
                // keeps its index (below). Ground cover lifts the tops the whole ground is walked on (#5906).
                if !p.scene.covers.is_empty() {
                    return Err("a water, a place's outline or ground cover");
                }
                changed_bbs.extend(p.bb);
            }
            if let Some(p) = new {
                parts.insert(k, p);
            }
        }
        // A floor's treads keep clear of the things about it (#5906, `scene::near_of`): the children near a change,
        // within two treads' depth, are read again, and cut again with it where they read otherwise (one that holds
        // water, a place's outline or ground cover and reads otherwise is built whole, as a change to it is).
        // So are the children over terrain that changed (#8366): what is ground cover, a tread or a box's top is read
        // on the terrain under it.
        let reach = 2 * TREAD_DEPTH;
        let near: Vec<Id> = parts
            .iter()
            .filter(|(k, p)| {
                !kids.contains(k)
                    && p.bb
                        .is_some_and(|b| changed_bbs.iter().any(|c| meets(&grow(b, reach), c)))
            })
            .map(|(k, _)| *k)
            .collect();
        let mut reread = Vec::new();
        for k in near {
            let h = after.handle(k).ok_or("a child that cannot be read")?;
            let scene = Scene::of_child(after, gh, h, now.as_deref())
                .map_err(|_| "a child that cannot be read")?;
            let old = &parts[&k];
            if format!("{scene:?}") == format!("{:?}", old.scene) {
                continue;
            }
            for x in [&scene, &*old.scene] {
                if !x.waters.is_empty() || !x.areas.is_empty() || !x.covers.is_empty() {
                    return Err("a water, a place's outline or ground cover");
                }
            }
            reread.push(k);
            let bb = bounds(&scene);
            changed_bbs.extend(old.bb);
            changed_bbs.extend(bb);
            parts.insert(
                k,
                Part {
                    scene: Arc::new(scene),
                    bb,
                },
            );
        }
        // The ground's doorways are placed by the buildings they lead into (`Scene::ground_doorways`): read again, and
        // where one changed, the squares about it before and after are cut again with the change (S13).
        let gates = Scene::ground_doorways(after, gh).map_err(|_| "the ground's doorways")?;
        let gates_moved = gates != *self.gates;
        let gates = if gates_moved {
            for d in self.gates.iter().filter(|d| !gates.contains(d)) {
                changed_bbs.push(door_bb(d));
            }
            for d in gates.iter().filter(|d| !self.gates.contains(d)) {
                changed_bbs.push(door_bb(d));
            }
            Arc::new(gates)
        } else {
            self.gates.clone()
        };
        let widest = parts
            .values()
            .flat_map(|p| &p.scene.doorways)
            .chain(gates.iter())
            .map(|d| d.width / 2)
            .max()
            .unwrap_or(0);
        // A water's wet pieces carry its index in the whole scene's waters (#5602), in the ground's order: a change
        // is cut alone when every other water keeps its index, its own waters after all of theirs before and after
        // (a pond placed, or taken away again, as the ground's last water). Else the whole ground is built.
        let waters = water_order(after, gh, &parts);
        let kept = |order: &[(Id, usize)]| {
            let n = order
                .iter()
                .take_while(|(k, _)| !kids.contains(k) && !reread.contains(k))
                .count();
            order[n..]
                .iter()
                .all(|(k, _)| kids.contains(k) || reread.contains(k))
                .then(|| order[..n].to_vec())
        };
        match (kept(&self.waters), kept(&waters)) {
            (Some(a), Some(b)) if a == b => {}
            _ => return Err("a water that numbers the others again"),
        }
        let index = Index {
            ground: self.ground,
            parts: Arc::new(parts),
            gates,
            terrain: now,
            widest,
            waters: Arc::new(waters),
        };
        if changed_bbs.is_empty() {
            return Ok(Recut {
                squares: Vec::new(),
                headroom: Default::default(),
                index,
                gates_moved,
                near: reread,
                terrain_at,
            });
        }
        // Each change, grown, and every doorway near it (a box beside one sets its depth), as the squares it meets
        // (least i, least j, most i, most j). Changes whose squares meet are cut together, as one box of squares;
        // changes apart are cut apart, so the squares between them are left as they are (#5216).
        let doors = index.doorways(gh, after);
        let sq = SQUARE * 1000;
        let mut groups: Vec<[i64; 4]> = Vec::new();
        for bb in changed_bbs {
            let mut affect = grow(bb, affect(radius));
            for d in &doors {
                let b = door_bb(d);
                if meets(&b, &affect) {
                    affect = join(Some(affect), b);
                }
            }
            let mut group = affect.map(|v| v.div_euclid(sq));
            while let Some(k) = groups.iter().position(|g| meets(g, &group)) {
                group = join(Some(group), groups.swap_remove(k));
            }
            groups.push(group);
        }
        let mut out = Vec::new();
        let mut headroom = super::Headroom::default();
        for g in groups {
            let mut squares = Vec::new();
            let mut window: Option<[i64; 4]> = None;
            for j in g[1]..=g[3] {
                for i in g[0]..=g[2] {
                    let s = (i as i32, j as i32);
                    cut(s).ok_or("a square not cut before")?;
                    window = Some(join(window, square_bb(s)));
                    squares.push(s);
                }
            }
            let window = grow(window.ok_or("no square")?, SELECT + 2 * self.widest);
            let mut scene = Scene {
                open: true,
                terrain: Terrain::within(after, self.ground, window).map_err(|_| "the terrain")?,
                ..Scene::default()
            };
            // Each water of this scene's index in the whole scene's waters, which lists every child's in order.
            let (mut all_waters, mut water_at) = (0u32, Vec::new());
            for &c in after.children(gh).ok_or("no ground")? {
                let Some(id) = after.node(c).map(|n| n.id()) else {
                    continue;
                };
                let Some(p) = index.parts.get(&id) else {
                    continue;
                };
                let n = p.scene.waters.len() as u32;
                if p.bb.is_some_and(|b| meets(&b, &window)) {
                    water_at.extend(all_waters..all_waters + n);
                    scene.add((*p.scene).clone());
                }
                all_waters += n;
            }
            scene.doorways.extend(
                index
                    .gates
                    .iter()
                    .filter(|d| meets(&door_bb(d), &window))
                    .cloned(),
            );
            let terrain = scene.terrain.clone();
            let mut open = OpenGround(
                prepare(&scene, radius, Turn::NONE).map_err(|_| "the scene")?,
                None,
            );
            open.1 = terrain;
            for (i, j) in squares {
                let p = open.cut_square(i, j);
                headroom.update((i, j), open.headroom());
                let on = open.on_terrain(&p.pieces);
                // Its wet pieces too (#5602): what stands on a shore takes its ground from the water as from the dry.
                let wet = open
                    .cut_water(i, j)
                    .into_iter()
                    .map(|(w, pc)| (water_at.get(w as usize).copied().unwrap_or(w), pc))
                    .collect();
                out.push(((i, j), p.pieces, p.meets, on, wet));
            }
        }
        // In one order whatever the groups': by square, z then x, as one box of squares is listed.
        out.sort_by_key(|(s, ..)| (s.1, s.0));
        Ok(Recut {
            squares: out,
            headroom,
            index,
            gates_moved,
            near: reread,
            terrain_at,
        })
    }

    /// Every doorway of the open ground's scene, in its order.
    fn doorways(&self, gh: replica::tree::Handle, tree: &Tree) -> Vec<Doorway> {
        let mut out = Vec::new();
        for &c in tree.children(gh).unwrap_or(&[]) {
            if let Some(p) = tree.node(c).and_then(|n| self.parts.get(&n.id())) {
                out.extend(p.scene.doorways.iter().cloned());
            }
        }
        out.extend(self.gates.iter().cloned());
        out
    }
}

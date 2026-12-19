//! The world's side of walking over the engine as it stands: N5's map for routes and lines, N6's surfaces, N4's links
//! and door writer for crossings, all read from K2's tree. It answers the walk skill's questions ([`View`]) and gives
//! the controller its tracks ([`Links`]); it never moves a body.
//!
//! - **Legs.** The route (N5, a body with hands) from where the body stands to the goal; each link it crosses is a
//!   leg's end, at the link's near end on the node the body stands on (N4, read with the open ground: a doorway
//!   between a building and the open ground has one end on each).
//! - **The next corner** (#3167: a fixed cost a tick). Each walker keeps a line of corners toward its leg's end: the
//!   leg's end when a straight walk on the body's surface reaches it (N6's walk, on a copy of the body), else the
//!   first line of the route from where it stands (on the open ground, on to the next portal the route crosses), each
//!   corner between its ends aimed at [`ROUND`] out from its turn (#3473). It moves on as each corner is reached
//!   ([`AT_CORNER`]), and a new line is searched for ([`View::search`], counted in [`Spent`]) only for a new leg's
//!   end or node, when the walker is pushed more than [`OFF_LINE`] off it, at the end
//!   of a line that stops short of the leg's end, or when a straight walk to the next corner, checked once in
//!   [`CHECK`] calls, is refused. The stretch past the first piece's edge is the one stretch no search worked out:
//!   a walker refused on it, and offered it again by the next search, goes by the next piece's own line instead
//!   (#5650, [`Past`]), so it never walks into the same thing twice.
//! - **A crossing.** At the near end: a shut door is asked to open and the opening written at the end of that tick
//!   (N4's writer, the world as the cause and the walker as the Soul), and the body stands. Then the controller
//!   carries it along the
//!   link's line at its speed, never a longer step than speed times the tick, and stands on the far floor's surface
//!   at the line's end. The line is followed in the frame of the node the body stands on: a body coming in from the
//!   open ground follows it placed on the ground by the building's frame, and stands at the far end on the floor; a
//!   body going out follows it in the building's frame and stands at the far end on the open ground.
//! - **Changed ground** (G3, #2760). [`Town::rebuild`] runs off the clock thread on a copy of the tree: it applies a
//!   part as it will commit, finds the nodes whose ground it changes (`crate::ground::touched`) and bumps their
//!   versions. When the open ground is untouched it reads again only the buildings whose floors the part touches, on
//!   the open ground as last cut ([`Basis`], #3276). When the open ground alone is touched it cuts again only the
//!   squares the change meets (G3b, #3449, `crate::ground::open`), which the install puts on the route map and the
//!   ground's surface in place of the old ones (`Map::replace_squares`, `Surface::replace`). When it touches the open
//!   ground and buildings (a creator's building placed, moved or removed, S13), it cuts those squares again and reads
//!   again only those buildings on them; a removed one leaves the map. Each body class a world prepares is rebuilt
//!   the same way on its own basis (S13b, `Rebuilt::classes`): its own squares cut again (its body's radius reaches
//!   further), its buildings read again, each built whole only when it must be. Otherwise (a water, ground
//!   cover, a square by water, a doorway's meets changed: [`Rebuilt::why`]) it builds the ground, the links and the
//!   route map whole from the tree as the part leaves it. It reads what the part changes in the tree it is given
//!   before applying the part to it, so it makes no second copy of the tree, and it panics on the clock thread in a
//!   debug build (`crate::commit::off_clock`). [`Town::install`] runs on the tick the part commits: it commits the part
//!   through the zone's one write and, in the same call, swaps the ground in or replaces the buildings read again on
//!   the route map ([`Map::replace`]), so no tick sees new geometry over old ground. Each plan records the ground it
//!   crossed, each node with its version ([`Town::planned_on`]); the install lists the walks planned on the changed
//!   ground ([`Town::stale`]), and the ladder plans them again (`crate::unstick`).
//! - **Turns** (N8). A link under 1.2 m wide is taken in turns (`crate::links::turns`): at the start of each tick
//!   the marks of the last are read into each such link's facts (who waits at which end and how far from it, who is
//!   inside and how far along, whether each end has room to step out into), and its owning node writes who may
//!   enter. Who is inside is every body the controller carries across the link, from the end it went in by and the
//!   point it began at (recorded when the world gives its track). Without turns ([`Town::turns`] `None`) every link
//!   is free, as N7 walked them.
//! - **Standing spots** (N9, `crate::spots`). The marks of the last tick that ask a spot are read into the tables of
//!   their targets' nodes. A place is never in a doorway or on a stair: none within `spots::CLEAR` of a link's end on
//!   the target's node, or within half the link's width and half that of its line (placed on the open ground by its
//!   building's frame).

use super::water::Water;
use super::{Leg, Mark, World, node_of};
use crate::controller::{Controller, LANDING_ROOM, Track};
use crate::ground::open::Index;
use crate::ground::scene::{FLOOR, xform_to};
use crate::ground::{
    HUMAN_RADIUS, Meet, OpenGround, Piece, Terrain, Versions, changed, exits, grounds,
};
use crate::host::Links;
use crate::links::turns::{Facts, ROOM, Turns, narrow};
use crate::links::{
    Building, Doors, END_ON_EDGE, End, F_OPEN, Kind, Open, SquareMeet, back, ground_doors,
    steps_from,
};
use crate::mover::{Body, Surface};
use crate::routes::{CLIMB, HANDS, Hop, Map, Mask, Route, Scratch, Spot, nearest_dry, on_pieces};
use crate::spots::{Ask, CLEAR, ClassGround, Granted, Ground, Spots, Target, flat, to_segment};
use replica::effects::{Actor, Cause, Header, Part, Refusal};
use replica::encode::{Name, Value, encode};
use replica::host::{F_GRANTED, F_TURNS, Seen};
use replica::ids::Id;
use replica::kinds::sizes::Size;
use replica::pose::{ControllerInput, Frame, Mode, Quat, Support, Vec3};
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::{plain, show};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

fn refusal(name: &'static str, detail: impl Into<String>) -> Refusal {
    Refusal {
        name,
        detail: detail.into(),
    }
}

/// How far a leg's end may lie off the ground and still be aimed at, mm: a link's end on its piece's edge.
const AT_EDGE: i64 = 20;
/// How near its end a straight walk [`Town::walks_straight`] checks must come, µm: the mover's rounding.
pub const STRAIGHT_WITHIN: i64 = 10_000;
/// How far a crossing's landing may be moved onto the far surface, µm: less than a body's radius (#3168).
const LAND: i64 = HUMAN_RADIUS * 1000;
/// How far from a link's near end a crossing may be asked, µm (the walk asks within 50 mm of it, #3168).
const REACH: i64 = 1_000_000;

/// The squared distance across the ground (x and z), µm².
fn flat2(a: Vec3, b: Vec3) -> i128 {
    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
    d(a.x, b.x) + d(a.z, b.z)
}

/// The walker's existing half-gap rule, applied to a follower's input. Projecting only the excess toward a
/// stranger preserves sideways movement. Each stranger keeps its own half on the same tick snapshot.
fn follower_bound(p: Vec3, want: Vec3, tick: Micros, near: &[(Vec3, i64)], rounding: i128) -> Vec3 {
    let bounds: Vec<_> = near
        .iter()
        .filter_map(|(q, room)| {
            let room = i128::from(*room);
            let u = [i128::from(q.x - p.x), i128::from(q.z - p.z)];
            let gap = (u[0] * u[0] + u[1] * u[1]).isqrt();
            (gap > 0).then(|| {
                (
                    u,
                    gap,
                    ((gap - room).max(0) / 2 - rounding).max(0) * 1_000_000
                        / i128::from(tick.max(1)),
                )
            })
        })
        .collect();
    let mut v = [i128::from(want.x), i128::from(want.z)];
    let excess = |v: [i128; 2], (u, gap, most): &([i128; 2], i128, i128)| {
        v[0] * u[0] + v[1] * u[1] - most * gap
    };
    for _ in 0..3 {
        for b in &bounds {
            let e = excess(v, b);
            if e > 0 {
                let square = b.1 * b.1;
                v[0] -= (e * b.0[0]).div_euclid(square) + b.0[0].signum();
                v[1] -= (e * b.0[1]).div_euclid(square) + b.0[1].signum();
            }
        }
    }
    if bounds.iter().any(|b| excess(v, b) > 0) {
        return Vec3::ZERO;
    }
    Vec3::new(v[0] as i64, 0, v[1] as i64)
}

const FOLLOW_ROOM: i64 = 2 * skills::route::ROOM + skills::route::SLACK;

#[cfg(test)]
pub(crate) fn follower_candidates(p: Vec3, want: Vec3, tick: Micros, near: &[Vec3]) -> Vec<Vec3> {
    let near: Vec<_> = near.iter().map(|q| (*q, FOLLOW_ROOM)).collect();
    follower_steps(p, want, tick, &near)
}

/// A direct guarded step first, or a guarded side step when the direct step would stop at a stranger. Both
/// sides are tried against the mover by the caller; no route, goal, stopping rule or body pose is changed.
fn follower_steps(p: Vec3, want: Vec3, tick: Micros, near: &[(Vec3, i64)]) -> Vec<Vec3> {
    // The mover rounds each horizontal displacement to whole micrometres. Reserve two micrometres in
    // proposed inputs, then check the actual probe against the original half-gap below; rounding must not
    // discard every otherwise legal side step at the clearance boundary.
    let direct = follower_bound(p, want, tick, near, 2);
    let length = |v: Vec3| i128::from(v.x) * i128::from(v.x) + i128::from(v.z) * i128::from(v.z);
    let mut candidates = Vec::new();
    if length(direct) * 4 < length(want) {
        for side in [1, -1] {
            let around = Vec3::new(
                want.x / 2 - side * want.z / 2,
                0,
                want.z / 2 + side * want.x / 2,
            );
            candidates.push(follower_bound(p, around, tick, near, 2));
        }
    }
    candidates.push(direct);
    candidates
}

/// A crossing the controller carries: the end it went in by, and where the body stood when it began.
struct Crossing {
    from: u8,
    start: Vec3,
}

/// What finding the next corner cost (#3167): the calls, the searches and the straight-walk checks, counted always;
/// their time in ns only when the town is given a [`Town::meter`] (a bench's; the engine reads no clock).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spent {
    /// `corner` calls, and their time.
    pub corners: u64,
    pub corner_ns: u64,
    /// Straight-walk checks (`clear`), and their time.
    pub clears: u64,
    pub clear_ns: u64,
    /// Route searches (`Map::route`), and their time.
    pub searches: u64,
    pub search_ns: u64,
    /// Lines searched for ([`View::search`]: a straight-walk check to `to`, then a route search unless it passed), by
    /// why: a new `to` or node (a new leg, order or target), pushed off the line, at the end of a line that stops
    /// short of `to` (where the route leaves the piece it began on), and a straight walk to the next corner refused.
    pub lines_new: u64,
    pub lines_off: u64,
    pub lines_end: u64,
    pub lines_blocked: u64,
    /// Lines that took the next piece's own line past an edge, their walker refused on the straight stretch there
    /// before (#5650, [`Past`]).
    pub lines_by_route: u64,
}

impl Spent {
    /// Adds what `o` counted: a thread's costs joined to the town's (N17b). Times are summed across threads.
    pub fn add(&mut self, o: &Spent) {
        self.corners += o.corners;
        self.corner_ns += o.corner_ns;
        self.clears += o.clears;
        self.clear_ns += o.clear_ns;
        self.searches += o.searches;
        self.search_ns += o.search_ns;
        self.lines_new += o.lines_new;
        self.lines_off += o.lines_off;
        self.lines_end += o.lines_end;
        self.lines_blocked += o.lines_blocked;
        self.lines_by_route += o.lines_by_route;
    }
}

/// The engine as the walk skill reads it.
pub struct Town {
    pub tree: Tree,
    /// Geometry only: ownership, turns, spots, lines and the tree remain singular.
    classes: BTreeMap<Size, Geometry>,
    /// Non-default classes of the current controller snapshot (also sent to the planner).
    pub body_classes: BTreeMap<Id, Size>,
    pub ground: Id,
    /// The world's entry, where Souls are born, on dry ground ([`Town::set_entry`]): the main ground is the part of it
    /// that holds this point, and ground no walk from there reaches is sealed off ([`crate::mover::Floors::sealed`]).
    /// `None`: no ground is sealed.
    entry: Option<(Id, Vec3)>,
    pub map: Map,
    /// Each node's surface for the mover: the open ground (every square), and every floor that cuts.
    pub surfaces: BTreeMap<Id, Surface>,
    pub buildings: Vec<Building>,
    pub doors: Doors,
    /// The turn states of the narrow links, written by their owners; `None` walks every link free.
    pub turns: Option<Turns>,
    /// The standing spots' tables, by owning node (N9).
    pub spots: Spots,
    /// A monotonic ns reader for timing [`Spent`], given by a bench; `None` (the engine's own) times nothing.
    pub meter: Option<fn() -> u64>,
    /// What the next corners cost so far.
    pub spent: Cell<Spent>,
    /// Each walker's line of corners (#3167), kept from the search that found it.
    lines: Vec<(Id, Line)>,
    /// One route search scratch per thread asking (N17b, #3255): the first is [`Town::view`]'s.
    scratches: Vec<ClassScratch>,
    crossings: BTreeMap<Id, Crossing>,
    /// Where each link is in `buildings` (building, link), the first that holds it: read every tick by each walker
    /// with a link ahead, so not searched for (#3213).
    link_at: BTreeMap<Id, (usize, usize)>,
    /// [`in_passage_indexed`]'s index of `buildings` (S7), made with them.
    passages: Passages,
    /// Each node's ground version (G3).
    pub versions: Versions,
    /// What a building read again off the clock thread needs of the open ground ([`Town::basis`]).
    basis: Basis,
    /// Each square's pieces of the open ground's surface, by number (G3b).
    square_pieces: BTreeMap<(i32, i32), Vec<u32>>,
    /// The ground each body's last plan crossed, in order: each node with its version then (G3).
    planned: BTreeMap<Id, Vec<(Id, u64)>>,
    /// The open ground's squares each body's last plan crossed, in order (G3b): a change that cuts squares again
    /// leaves the walks that cross none of them as they are, and ranks the others by how soon they reach one.
    planned_squares: BTreeMap<Id, Vec<(i32, i32)>>,
    /// The walks planned on ground the last installs changed, not yet planned again: each body with how soon its
    /// route reaches the change (its index in the ground the plan crossed; 0 for the node it stood on).
    pub stale: BTreeMap<Id, usize>,
    /// The ground the installs cut again since it was last asked for ([`Town::take_recut`], #8794).
    recut: Recut,
    /// Who may wade or swim, who stands in the water, and the open ground's wet surfaces (#3225).
    pub water: Water,
}

/// What a rebuild off the clock thread reads besides the tree (#3276): the open ground as cut (each square's pieces,
/// its meets and its doors) and each building read, with its links. Cheap to clone: it is shared, not copied.
type TerrainFlags = BTreeMap<(i32, i32), Vec<Vec<bool>>>;

#[derive(Clone)]
pub struct Basis {
    size: Size,
    classes: BTreeMap<Size, Basis>,
    layout: Arc<SurfaceLayout>,
    floors: Arc<BTreeMap<Id, Arc<Surface>>>,
    flags: Arc<TerrainFlags>,
    open: Arc<OpenCut>,
    /// The open ground's scene by child, to cut again only the squares a change touches (G3b, #3449).
    index: Index,
    known: Arc<BTreeMap<Id, BTreeSet<Id>>>,
    /// Where each building reaches on the open ground ([`reach`]).
    reach: Arc<BTreeMap<Id, [i64; 4]>>,
    /// Where each building's links stand on the open ground ([`ground_ends`]): the tops there place their ends.
    ends: Arc<BTreeMap<Id, [i64; 4]>>,
    /// The buildings that share a step with another's floor (#3227): never read again alone.
    joined: Arc<BTreeSet<Id>>,
    /// Whether the buildings were read with the room check (#8412, [`Building::read_checked`]): a building read
    /// again is read the same way.
    room: bool,
}

#[derive(Clone, Default)]
struct SurfaceLayout {
    count: u32,
    squares: BTreeMap<(i32, i32), Vec<u32>>,
}
#[derive(Clone)]
struct OpenCut {
    headroom: Arc<crate::ground::Headroom>,
    squares: BTreeMap<(i32, i32), Arc<Vec<Piece>>>,
    meets: Vec<SquareMeet>,
    doors: BTreeMap<Id, Id>,
    /// The terrain, as the cut and the index read it: no tops.
    terrain: Option<Arc<Terrain>>,
    /// The same terrain with the tops of the ground cover over it (#5906): the height a body on the open ground stands
    /// at reads them ([`Terrain::with_tops`]), and so does a link's end there, where a crossing stands it (#6817).
    tops: Option<Arc<Terrain>>,
}

impl Basis {
    /// Whether `other` is this very basis (the same shared handles, #3743), not merely an equal one: a rebuild on
    /// either gives the same ground with the same piece numbers.
    pub fn same(&self, other: &Basis) -> bool {
        self.size == other.size
            && Arc::ptr_eq(&self.layout, &other.layout)
            && Arc::ptr_eq(&self.floors, &other.floors)
            && Arc::ptr_eq(&self.flags, &other.flags)
            && Arc::ptr_eq(&self.open, &other.open)
            && self.index.same(&other.index)
            && Arc::ptr_eq(&self.known, &other.known)
            && Arc::ptr_eq(&self.reach, &other.reach)
            && Arc::ptr_eq(&self.ends, &other.ends)
            && Arc::ptr_eq(&self.joined, &other.joined)
            && self.classes.len() == other.classes.len()
            && self
                .classes
                .iter()
                .zip(&other.classes)
                .all(|((a, x), (b, y))| a == b && x.same(y))
    }

    /// Reconstructs only the requested immutable surface off-clock, preserving its actual live piece numbers.
    pub fn surface(&self, size: Size, node: Id, ground: Id) -> Result<Surface, Refusal> {
        crate::commit::off_clock();
        let basis = if size == Size::Standard {
            self
        } else {
            self.classes
                .get(&size)
                .ok_or_else(|| refusal("body-class-unprepared", "missing prepared class"))?
        };
        if node != ground {
            return basis
                .floors
                .get(&node)
                .map(|s| s.as_ref().clone())
                .ok_or_else(|| refusal("no-surface", "missing prepared floor"));
        }
        let empty = Piece {
            outline: Vec::new(),
            vertices: Vec::new(),
            triangles: Vec::new(),
            ground: crate::gaits::Ground::Dry,
        };
        let mut pieces = vec![empty; basis.layout.count as usize];
        let mut flags = vec![Vec::new(); pieces.len()];
        for (sq, indices) in &basis.layout.squares {
            let source = basis
                .open
                .squares
                .get(sq)
                .ok_or_else(|| refusal("body-class-unprepared", "missing square"))?;
            if source.len() != indices.len() {
                return Err(refusal("body-class-unprepared", "square layout mismatch"));
            }
            for (k, &index) in indices.iter().enumerate() {
                pieces[index as usize] = source[k].clone();
                flags[index as usize] = basis
                    .flags
                    .get(sq)
                    .and_then(|v| v.get(k))
                    .cloned()
                    .unwrap_or_default();
            }
        }
        let mut surface = Surface::new(ground, pieces);
        if let Some(t) = &basis.open.tops {
            surface = surface.on_terrain_shared(Arc::clone(t), flags);
        }
        surface.set_headroom(&basis.open.headroom);
        Ok(surface)
    }
    /// The height a body on the open ground stands at, its covers' tops included: none on flat ground.
    pub(crate) fn tops(&self) -> Option<Arc<Terrain>> {
        self.open.tops.clone()
    }

    /// The open ground's square `sq` as last cut: its dry pieces.
    pub fn square(&self, sq: (i32, i32)) -> Option<&[Piece]> {
        self.open.squares.get(&sq).map(|p| p.as_slice())
    }
}

/// How far past its floors and steps a building's reach is taken, µm: more than a step carried across an edge onto
/// another thing's floor (#3227, `crate::links::floor_joins`).
const JOIN_REACH: i64 = 1_000_000;

/// The box (x and z on the open ground, µm: least x, least z, most x, most z) holding building `b`'s floors and its
/// loose steps, grown by [`JOIN_REACH`]: two buildings whose boxes are apart share no step from one's floor onto the
/// other's (#3227), so only those whose boxes meet are read again to look for one.
fn reach(b: &Building) -> Option<[i64; 4]> {
    let floors = b.floors.values().flat_map(|(_, p)| &p.pieces);
    let corners = floors.flat_map(|pc| &pc.vertices).map(|v| {
        let m = |c: i32| i64::from(c) * 1000;
        Vec3::new(m(v[0]), m(v[1]), m(v[2]))
    });
    let steps = b.loose.iter().flat_map(|s| {
        [s.end.a, s.end.b]
            .into_iter()
            .chain(s.stair.as_ref().map(|t| t.top))
    });
    let mut out: Option<[i64; 4]> = None;
    for p in corners.chain(steps) {
        let w = b.place.point(p).ok()?;
        let r = out.get_or_insert([w.x, w.z, w.x, w.z]);
        *r = [r[0].min(w.x), r[1].min(w.z), r[2].max(w.x), r[3].max(w.z)];
    }
    out.map(|r| {
        [
            r[0] - JOIN_REACH,
            r[1] - JOIN_REACH,
            r[2] + JOIN_REACH,
            r[3] + JOIN_REACH,
        ]
    })
}

/// The building whose floor's outline step is `link` (its id is derived from the floor and the edge,
/// `crate::ground::scene::step_id`), under the child of the open ground whose part of the scene holds it as a doorway
/// (#8213). A step whose far side met no open ground (another thing stood there) is no link its building is known
/// with; when its meets change, that building is read again.
fn step_holder(after: &Tree, index: &Index, link: Id) -> Option<Id> {
    let mut stack = vec![after.handle(index.holder(link)?)?];
    while let Some(h) = stack.pop() {
        let n = after.node(h)?;
        if plain(n.kind().as_str()) == FLOOR
            && crate::ground::scene::step_id(n.id(), link.counter()) == link
        {
            return n.parent();
        }
        stack.extend(after.children(h).unwrap_or(&[]).iter().copied());
    }
    None
}

/// Whether `thing` is a building in `tree`, as a whole build lists them (`Map::build_cut`): there, with a floor among
/// its children. A thing whose last floor was removed (#5216: a deck whose one floor went) is one no longer.
fn is_building(tree: &Tree, thing: Id) -> bool {
    let floor = |&c| {
        tree.node(c)
            .is_some_and(|n| plain(n.kind().as_str()) == FLOOR)
    };
    tree.handle(thing)
        .and_then(|h| tree.children(h))
        .is_some_and(|kids| kids.iter().any(floor))
}

/// The open ground's scene after a change, read from the tree at most once for every class ([`Town::recut`], #6290);
/// none when it cannot be read. The classes are built on a thread each (#7076): the first to need it reads it.
type EdgeScene = std::sync::OnceLock<Option<crate::ground::Scene>>;

/// Whether building `b` holds nothing a body of its class stands on or steps from: no piece of any floor and no loose
/// step (a body too wide for every floor of it). It has no [`reach`], and shares a step with no other building
/// (`crate::links::floor_joins` joins a loose step to a floor's piece).
fn bare(b: &Building) -> bool {
    b.loose.is_empty()
        && b.floors
            .values()
            .all(|(_, p)| p.pieces.iter().all(|pc| pc.vertices.is_empty()))
}

/// Buildings read again together ([`Town::read_again`]), each with its floors' surfaces, and the class's `joined` as
/// they leave it.
type Group = (Vec<(Building, BTreeMap<Id, Surface>)>, BTreeSet<Id>);

/// The most buildings an edit reads again together for a class (#7076: a building and those it shares a step with,
/// [`Town::read_again`]); a group larger than this builds the class's whole ground.
const GROUP: usize = 64;

/// The buildings on the open ground `gh` of `tree` in the order a whole build reads them (`Map::build_cut`): depth
/// first, a thing carried and what it holds left out, each thing with a floor among its children.
fn tree_order(tree: &Tree, gh: replica::tree::Handle) -> BTreeMap<Id, usize> {
    let mut out = BTreeMap::new();
    let mut stack = vec![gh];
    while let Some(h) = stack.pop() {
        if crate::ground::scene::carried(tree, h) {
            continue;
        }
        let Some(kids) = tree.children(h) else {
            continue;
        };
        if kids.iter().any(|&c| {
            tree.node(c)
                .is_some_and(|n| plain(n.kind().as_str()) == FLOOR)
        }) && let Some(n) = tree.node(h)
        {
            let k = out.len();
            out.insert(n.id(), k);
        }
        stack.extend(kids.iter().rev().copied());
    }
    out
}

/// The buildings of `bs` that hold an end of the step `l` that `bs[i]` owns (`crate::links::floor_joins`): `bs[i]`
/// and the one whose floor it steps onto, as a whole build lists them `joined`.
fn step_owners(bs: &[&Building], i: usize, l: &crate::links::Link) -> Vec<Id> {
    let mut out = vec![bs[i].thing];
    for e in l.ends.iter().flatten() {
        if let Some(b) = bs.iter().find(|b| b.floors.contains_key(&e.floor)) {
            out.push(b.thing);
        }
    }
    out
}

/// The links building `b` holds as read, before a step from its floor onto another's is joined to it (#3227): what a
/// whole build lists it `known` with.
fn own_links(b: &Building) -> BTreeSet<Id> {
    let stepped = |l: &crate::links::Link| {
        l.kind == Kind::Step && b.loose.iter().any(|s| s.link == l.id && s.stair.is_none())
    };
    b.links
        .iter()
        .filter(|l| !stepped(l))
        .map(|l| l.id)
        .collect()
}

/// A box (x and z, µm) that the squares a whole build cuts from the open ground's scene, its children's `parts`, always
/// cover, whatever the body's radius (`OpenGround::squares`): every box's footprint, each water's outline, the ground
/// cover and the places' outlines, ungrown, 1 mm in from their edges for rounding onto the millimetre grid.
fn inner<'s>(parts: impl Iterator<Item = &'s crate::ground::Scene>) -> Option<[i64; 4]> {
    let mut points: Vec<[i64; 2]> = Vec::new();
    for s in parts {
        points.extend(s.solids.iter().flat_map(|b| b.ring));
        let waters = s.waters.iter().filter(|w| w.ring.len() >= 3);
        points.extend(waters.flat_map(|w| w.ring.iter().copied()));
        points.extend(s.covers.iter().flat_map(|c| c.ring.iter().copied()));
        points.extend(s.areas.iter().flatten().copied());
    }
    let b = points.into_iter().fold(None, |b: Option<[i64; 4]>, p| {
        Some(b.map_or([p[0], p[1], p[0], p[1]], |b| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        }))
    })?;
    Some([b[0] + 1000, b[1] + 1000, b[2] - 1000, b[3] - 1000])
}

/// How far past a link's points on the open ground what places its end there may look, µm (#6815): a stair's foot is
/// carried along its flight to the first ground it meets and 100 mm past it ([`crate::links::APRON_MAX`]), an end is
/// stood on the nearest dry ground ([`END_ON_EDGE`]), and the map rounds by 60 mm. A body's radius is added per class.
const ENDS_REACH: i64 = (crate::links::APRON_MAX + 100 + END_ON_EDGE + 60) * 1000;

/// The box, in the open ground's frame (µm), of the links of `b` with an end on the open ground `ground`, their ends
/// and lines, grown by [`ENDS_REACH`] and `radius` (mm): where a change of the tops can move one of those ends. None
/// when no link of it has an end there.
fn ground_ends(b: &Building, ground: Id, radius: i64) -> Option<[i64; 4]> {
    let mut out: Option<[i64; 4]> = None;
    let mut add = |p: Vec3| {
        let r = out.get_or_insert([p.x, p.z, p.x, p.z]);
        *r = [r[0].min(p.x), r[1].min(p.z), r[2].max(p.x), r[3].max(p.z)];
    };
    for l in &b.links {
        let on: Vec<&End> = l
            .ends
            .iter()
            .flatten()
            .filter(|e| e.floor == ground)
            .collect();
        if on.is_empty() {
            continue;
        }
        // An end on the open ground is in its frame; the line is in the building's.
        for e in on {
            add(e.a);
            add(e.b);
        }
        for p in &l.line {
            if let Ok(w) = b.place.point(*p) {
                add(w);
            }
        }
    }
    let grow = ENDS_REACH + radius * 1000;
    out.map(|r| [r[0] - grow, r[1] - grow, r[2] + grow, r[3] + grow])
}

/// Whether boxes `a` and `b` meet.
fn overlap(a: [i64; 4], b: [i64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// The ground as a part will leave it, built off the clock thread ([`Town::rebuild`]) and installed on the tick the
/// part commits ([`Town::install`]).
pub struct Rebuilt {
    /// The nodes whose ground the part changes.
    pub touched: BTreeSet<Id>,
    pub versions: Versions,
    pub fresh: Fresh,
    /// Each prepared class's ground as the standard class's is built (S13b): what it built, and why it was built
    /// whole when it was; its basis is in `after`'s classes.
    classes: BTreeMap<Size, (Fresh, Option<&'static str>)>,
    after: Basis,
    before_layout: Arc<SurfaceLayout>,
    /// Checked canonical pre-state needed by a part whose activity is new to the map tree: the nodes it names that the
    /// map may lack, with their ancestors, as the world holds them (copied, not judged again: #7607).
    prerequisites: Arc<Vec<replica::effects::Effect>>,
    /// The part's sets that set a thing's words, `(node, field)`, as [`Town::prerequisites`] judged them in the world's
    /// tree (#7581, #7607): one on a node the map neither holds nor is given is left out of its commit.
    words: Arc<BTreeSet<(Id, u64)>>,
    /// Why the whole ground was built for a change on the open ground, when it was (G3b).
    pub why: Option<&'static str>,
}

impl Rebuilt {
    /// Two independently mutable installations of one checked rebuild. Immutable basis handles stay shared;
    /// all mutable geometry and route storage is copied here, before either installation reaches the clock.
    pub fn into_pair(self) -> (Self, Self) {
        let other = self.copy();
        (self, other)
    }

    /// One more independently mutable installation of this rebuild (#3743: the edit checker's town takes the third),
    /// copied as [`Rebuilt::into_pair`] copies: immutable basis handles shared, mutable geometry copied.
    pub fn copy(&self) -> Self {
        crate::commit::off_clock();
        Self {
            touched: self.touched.clone(),
            versions: self.versions.clone(),
            fresh: self.fresh.clone(),
            classes: self.classes.clone(),
            after: self.after.clone(),
            before_layout: Arc::clone(&self.before_layout),
            prerequisites: Arc::clone(&self.prerequisites),
            words: Arc::clone(&self.words),
            why: self.why,
        }
    }

    pub fn affects(&self, basis: &crate::controller::BuildBasis, ground: Id) -> bool {
        if !matches!(basis.moved.pose.support, Support::Surface { .. }) {
            return false;
        }
        if basis.build.size != Size::Standard {
            return true;
        }
        let node = basis.moved.pose.frame.node;
        match &self.fresh {
            Fresh::Whole(_) => true,
            Fresh::Buildings(bs) => bs.iter().any(|(b, _)| b.floors.contains_key(&node)),
            Fresh::Squares(squares, _, bs) => {
                bs.iter().any(|(b, _)| b.floors.contains_key(&node))
                    || node == ground
                        && squares.iter().any(|(sq, ..)| {
                            self.before_layout
                                .squares
                                .get(sq)
                                .is_some_and(|v| v.contains(&basis.moved.piece))
                        })
            }
        }
    }
    pub fn prepare_rebinds(
        &self,
        bases: &[crate::controller::BuildBasis],
        ground: Id,
    ) -> Result<Vec<crate::controller::PreparedRebind>, Refusal> {
        let (surfaces, rebinds) = self.prepare_rebind_surfaces(bases, ground)?;
        drop(surfaces);
        Ok(rebinds)
    }

    /// Builds, once, each (class, node) surface the affected bodies stand on, and places them on it (B12b). The
    /// surfaces are kept so a body that walked on can be placed again without building anything.
    pub fn prepare_rebind_surfaces(
        &self,
        bases: &[crate::controller::BuildBasis],
        ground: Id,
    ) -> Result<(RebindSurfaces, Vec<crate::controller::PreparedRebind>), Refusal> {
        crate::commit::off_clock();
        let mut surfaces = BTreeMap::new();
        let affected: Vec<_> = bases
            .iter()
            .filter(|b| self.affects(b, ground))
            .cloned()
            .collect();
        for before in &affected {
            let key = (before.build.size, before.moved.pose.frame.node);
            if let std::collections::btree_map::Entry::Vacant(entry) = surfaces.entry(key) {
                let prepared = if key == (Size::Standard, ground) {
                    if let Fresh::Squares(sq, basis, _) = &self.fresh {
                        let mut surface = Surface::new(
                            ground,
                            sq.iter()
                                .flat_map(|(_, pcs, ..)| pcs.iter().cloned())
                                .collect(),
                        );
                        if let Some(t) = &basis.open.tops {
                            surface = surface.on_terrain_shared(
                                Arc::clone(t),
                                sq.iter()
                                    .flat_map(|(_, _, on, _)| on.iter().cloned())
                                    .collect(),
                            );
                        }
                        surface.set_headroom(&basis.open.headroom);
                        (surface, self.before_layout.count)
                    } else {
                        (self.after.surface(key.0, key.1, ground)?, 0)
                    }
                } else {
                    (self.after.surface(key.0, key.1, ground)?, 0)
                };
                entry.insert(prepared);
            }
        }
        let surfaces = RebindSurfaces(surfaces);
        let rebinds = surfaces.place(&affected)?;
        Ok((surfaces, rebinds))
    }

    /// Whether the whole ground was built again (the open ground was touched, or a building could not be read
    /// again alone), not only the touched buildings.
    pub fn whole(&self) -> bool {
        matches!(self.fresh, Fresh::Whole(..))
    }

    /// The prepared classes whose ground was built whole again (S13b), each with why when the open ground was
    /// touched: none when each was cut again as the standard class's was.
    pub fn whole_classes(&self) -> Vec<(Size, Option<&'static str>)> {
        self.classes
            .iter()
            .filter(|(_, (f, _))| matches!(f, Fresh::Whole(..)))
            .map(|(&size, (_, why))| (size, *why))
            .collect()
    }

    /// [`Basis::tops`] after the change.
    pub(crate) fn tops(&self) -> Option<Arc<Terrain>> {
        self.after.tops()
    }

    /// What this rebuild built for the prepared class `size` (S13b), none for a class it did not prepare (#6285).
    pub(crate) fn class(&self, size: Size) -> Option<&Fresh> {
        self.classes.get(&size).map(|(f, _)| f)
    }

    /// The open ground's squares cut again alone (G3b), none when the whole was built.
    pub fn cut_squares(&self) -> Vec<(i32, i32)> {
        match &self.fresh {
            Fresh::Squares(sq, ..) => sq.iter().map(|(k, ..)| *k).collect(),
            _ => Vec::new(),
        }
    }

    /// How many of the open ground's squares were cut again alone (G3b): 0 when none, or when the whole was built.
    pub fn squares(&self) -> usize {
        match &self.fresh {
            Fresh::Squares(sq, ..) => sq.len(),
            _ => 0,
        }
    }

    /// How many buildings were read again alone: 0 when the whole was built.
    pub fn buildings(&self) -> usize {
        match &self.fresh {
            Fresh::Squares(_, _, bs) | Fresh::Buildings(bs) => bs.len(),
            Fresh::Whole(_) => 0,
        }
    }
}

/// The (class, node) surfaces an edit's affected bodies were placed on off the clock (B12b): kept, unchanged, so
/// the same bodies can be placed again where they now stand with no rebuild, map or search beyond the placing.
#[derive(Default)]
pub struct RebindSurfaces(pub(crate) BTreeMap<(Size, Id), (Surface, u32)>);

impl RebindSurfaces {
    /// Places exactly these bodies on the kept surfaces: their current point, unchanged; refused when a body's
    /// class or node has no kept surface, or the placing would change its support.
    pub fn place(
        &self,
        bases: &[crate::controller::BuildBasis],
    ) -> Result<Vec<crate::controller::PreparedRebind>, Refusal> {
        crate::commit::off_clock();
        let mut out = Vec::with_capacity(bases.len());
        for before in bases {
            let key = (before.build.size, before.moved.pose.frame.node);
            let Some((surface, offset)) = self.0.get(&key) else {
                return Err(refusal("edit.body-stale", "prepared body changed"));
            };
            // #8572, #8584: a body the world moves to land on this node (a step off a seat, a step down from a place it
            // stood in, a climb out) is placed where it lands, never at its point under way, which starts inside the
            // clearance round the thing it leaves: there the edit was refused `off-surface` until it landed. It is
            // placed there afresh when it lands.
            let pose = match before.lands_dry() {
                Some((node, to)) if node == key.1 => replica::pose::Pose {
                    position: to,
                    ..before.moved.pose
                },
                _ => before.moved.pose,
            };
            let mut moved = surface.place_built(
                before.moved.id,
                pose.frame,
                pose.position,
                pose.orientation,
                before.build,
            )?;
            moved.linear = before.moved.linear;
            let triangle = surface.rebind_triangle(moved.piece, moved.tri, *offset)?;
            if moved.pose != pose {
                return Err(refusal(
                    "edit.body-support-changed",
                    "prepared support differs",
                ));
            }
            out.push(crate::controller::PreparedRebind {
                before: before.clone(),
                triangle,
            });
        }
        Ok(out)
    }
}

/// The ground a town's installs cut again (#8794): where what a body may stand on can differ from before, at the place a
/// thing left and the one it came to alike.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recut {
    /// The floors read again.
    pub floors: BTreeSet<Id>,
    /// The open ground's squares ([`crate::ground::SQUARE`]) cut again.
    pub squares: BTreeSet<(i32, i32)>,
    /// Whether the open ground was built whole instead.
    pub whole: bool,
}

impl Recut {
    pub fn is_empty(&self) -> bool {
        self.floors.is_empty() && self.squares.is_empty() && !self.whole
    }
}

/// A square of the open ground cut again: where it is, its dry pieces, per piece and triangle whether it lies on the
/// terrain, and its wet pieces (#5602).
pub type Square = ((i32, i32), Vec<Piece>, Vec<Vec<bool>>, crate::ground::Wet);

/// The ground a rebuild built: the whole, or what it cut again (read by G2's guard, G2b #3488).
#[derive(Clone)]
pub enum Fresh {
    Whole(Box<Assembled>),
    /// The open ground's squares cut again (G3b, #3449): each with its dry pieces and, per piece and triangle,
    /// whether it lies on the terrain; and the basis as they leave it.
    Squares(Vec<Square>, Basis, Vec<(Building, BTreeMap<Id, Surface>)>),
    /// Each touched building read again, with its floors' surfaces.
    Buildings(Vec<(Building, BTreeMap<Id, Surface>)>),
}

/// The route map, each node's surface, the buildings, the basis for a rebuild, and each square's pieces of the open
/// ground's surface.
pub type Assembled = (
    Map,
    BTreeMap<Id, Surface>,
    Vec<Building>,
    Basis,
    BTreeMap<(i32, i32), Vec<u32>>,
);

/// One class's geometry, without a second tree, controller, reservations or turn state; with each square's pieces of
/// its open ground's surface, so an edit cuts its squares again as it does the standard class's (S13b).
#[derive(Clone)]
struct Geometry {
    map: Map,
    surfaces: BTreeMap<Id, Surface>,
    buildings: Vec<Building>,
    basis: Basis,
    link_at: BTreeMap<Id, (usize, usize)>,
    passages: Passages,
    square_pieces: BTreeMap<(i32, i32), Vec<u32>>,
}
type GeometryRead<'a> = (
    &'a Map,
    &'a BTreeMap<Id, Surface>,
    &'a [Building],
    &'a BTreeMap<Id, (usize, usize)>,
);
impl Geometry {
    fn from((map, surfaces, buildings, basis, square_pieces): Assembled, ground: Id) -> Self {
        let link_at = link_index(&buildings);
        let passages = passages_of(&buildings, ground);
        Self {
            map,
            surfaces,
            buildings,
            basis,
            link_at,
            passages,
            square_pieces,
        }
    }
}

/// One class's geometry as an install writes it: a prepared class's own, or the standard class's (the town's fields).
struct Installing<'a> {
    map: &'a mut Map,
    surfaces: &'a mut BTreeMap<Id, Surface>,
    buildings: &'a mut Vec<Building>,
    basis: &'a mut Basis,
    link_at: &'a mut BTreeMap<Id, (usize, usize)>,
    passages: &'a mut Passages,
    square_pieces: &'a mut BTreeMap<(i32, i32), Vec<u32>>,
}

impl Installing<'_> {
    fn of(g: &mut Geometry) -> Installing<'_> {
        Installing {
            map: &mut g.map,
            surfaces: &mut g.surfaces,
            buildings: &mut g.buildings,
            basis: &mut g.basis,
            link_at: &mut g.link_at,
            passages: &mut g.passages,
            square_pieces: &mut g.square_pieces,
        }
    }

    /// The lookup-only preflight of [`Installing::put`] on one class's map: the squares it replaces are on it, with
    /// their links.
    fn check(
        map: &Map,
        link_at: &BTreeMap<Id, (usize, usize)>,
        buildings: &[Building],
        ground: Id,
        fresh: &Fresh,
    ) -> Result<(), Refusal> {
        if let Fresh::Squares(sq, ..) = fresh {
            let keys: Vec<(i32, i32)> = sq.iter().map(|(k, ..)| *k).collect();
            let link_of = |id: Id| find_link(link_at, buildings, id).cloned();
            map.check_squares(ground, &keys, &link_of)
                .map_err(|e| refusal("ground-changed", e))?;
        }
        Ok(())
    }

    /// The ground `fresh` built put in place: the whole swapped in, or its squares cut again replaced on the route map
    /// and the open ground's surface and each building read again replaced; `after` its basis, `tree` the tree as the
    /// part left it.
    fn put(self, tree: &Tree, ground: Id, fresh: Fresh, after: Basis, versions: &Versions) {
        match fresh {
            Fresh::Whole(g) => {
                let (map, surfaces, buildings, _, square_pieces) = *g;
                *self.map = map;
                *self.surfaces = surfaces;
                *self.buildings = buildings;
                *self.square_pieces = square_pieces;
            }
            Fresh::Squares(squares, _, bs) => {
                let cut = squares
                    .iter()
                    .map(|(sq, pieces, _, wet)| (*sq, pieces.clone(), wet.clone()))
                    .collect();
                let (link_at, buildings) = (&*self.link_at, &*self.buildings);
                let link_of = |id: Id| find_link(link_at, buildings, id).cloned();
                self.map
                    .replace_squares(ground, versions.of(ground), cut, &link_of)
                    .expect("the same map and links passed check_install before the paired write");
                let (mut drop, mut add, mut on) = (Vec::new(), Vec::new(), Vec::new());
                for (sq, pieces, flags, _) in &squares {
                    drop.extend(self.square_pieces.get(sq).into_iter().flatten().copied());
                    add.extend(pieces.iter().cloned());
                    on.extend(flags.iter().cloned());
                }
                if let Some(s) = self.surfaces.get_mut(&ground) {
                    // The tops it stands on, new where the terrain or the covers changed (#8366).
                    if let Some(t) = &after.open.tops {
                        s.retop(Arc::clone(t));
                    }
                    s.set_headroom(&after.open.headroom);
                    let mut next = s.replace(&drop, add, on);
                    for (sq, pieces, ..) in &squares {
                        let n = pieces.len() as u32;
                        self.square_pieces.insert(*sq, (next..next + n).collect());
                        next += n;
                    }
                }
                put_buildings(
                    self.map,
                    self.surfaces,
                    self.buildings,
                    (tree, ground),
                    bs,
                    versions,
                );
            }
            Fresh::Buildings(bs) => put_buildings(
                self.map,
                self.surfaces,
                self.buildings,
                (tree, ground),
                bs,
                versions,
            ),
        }
        *self.basis = after;
        *self.link_at = link_index(self.buildings);
        *self.passages = passages_of(self.buildings, ground);
    }
}

/// Each building read again replaced on the route map, its floors' surfaces with it; `tree` as the part left it, and
/// its open ground (whose gates are a building of its own, never one that left).
fn put_buildings(
    map: &mut Map,
    surfaces: &mut BTreeMap<Id, Surface>,
    buildings: &mut Vec<Building>,
    (tree, ground): (&Tree, Id),
    bs: Vec<(Building, BTreeMap<Id, Surface>)>,
    versions: &Versions,
) {
    // The basis's `known` and `reach` for them are the rebuild's (`Rebuilt::after`), installed with it. They are put
    // on the map together: a step from one's floor may end on another's (#7076).
    map.replace_all(bs.iter().map(|(b, _)| b), &|n| versions.of(n));
    for (b, floors) in bs {
        surfaces.extend(floors);
        let at = buildings.iter().position(|o| o.thing == b.thing);
        // A building removed (S13), or left with no floor (#5216): it leaves the list, with its floors' surfaces.
        if b.thing != ground && !is_building(tree, b.thing) {
            if let Some(i) = at {
                for f in buildings.remove(i).floors.keys() {
                    surfaces.remove(f);
                }
            }
            continue;
        }
        match at {
            Some(i) => {
                let old = std::mem::replace(&mut buildings[i], b);
                for f in old.floors.keys() {
                    if !buildings[i].floors.contains_key(f) {
                        surfaces.remove(f);
                    }
                }
            }
            None => buildings.push(b),
        }
    }
}

/// Scratch caches never cross class/map identity.
#[derive(Default)]
pub struct ClassScratch {
    standard: Scratch,
    other: BTreeMap<Size, Scratch>,
}

/// Where each link is in `buildings`: the first building, and its first link, with that id.
fn link_index(buildings: &[Building]) -> BTreeMap<Id, (usize, usize)> {
    let mut at = BTreeMap::new();
    for (i, b) in buildings.iter().enumerate() {
        for (j, l) in b.links.iter().enumerate() {
            at.entry(l.id).or_insert((i, j));
        }
    }
    at
}

/// Link `id` in `buildings`, by the index [`link_index`] made of them.
fn find_link<'b>(
    link_at: &BTreeMap<Id, (usize, usize)>,
    buildings: &'b [Building],
    id: Id,
) -> Option<&'b crate::links::Link> {
    let &(i, j) = link_at.get(&id)?;
    buildings.get(i)?.links.get(j).filter(|l| l.id == id)
}

impl Town {
    /// Everything on the open ground `ground`; openings are written by `doors`.
    pub fn new(tree: Tree, ground: Id, doors: Doors) -> Result<Town, String> {
        Town::new_on(tree, ground, doors, 1)
    }

    /// As [`Town::new`], assembled on at most `threads` threads ([`crate::ground::START_THREADS`] at a world's
    /// start): the same town.
    pub fn new_on(tree: Tree, ground: Id, doors: Doors, threads: usize) -> Result<Town, String> {
        Town::new_read(tree, ground, doors, threads, crate::links::WHOLE_BODY)
    }

    /// As [`Town::new`], each building read with the room check (`room`, #8412: [`Building::read_checked`]) or by
    /// its crossings' ends alone, whatever [`crate::links::WHOLE_BODY`] says; its buildings read again after a
    /// change, and its other sizes of body, are read the same way. For what must hold with the check on while
    /// worlds are read without it.
    pub fn new_reading(tree: Tree, ground: Id, doors: Doors, room: bool) -> Result<Town, String> {
        Town::new_read(tree, ground, doors, 1, room)
    }

    fn new_read(
        tree: Tree,
        ground: Id,
        doors: Doors,
        threads: usize,
        room: bool,
    ) -> Result<Town, String> {
        let versions = Versions::default();
        let (map, surfaces, buildings, basis, square_pieces) =
            Town::assemble_for(&tree, ground, &versions, Size::Standard, threads, room)?;
        let link_at = link_index(&buildings);
        let passages = passages_of(&buildings, ground);
        Ok(Town {
            tree,
            classes: BTreeMap::new(),
            body_classes: BTreeMap::new(),
            ground,
            entry: None,
            map,
            surfaces,
            buildings,
            link_at,
            passages,
            doors,
            turns: Some(Turns::new()),
            spots: Spots::new(),
            meter: None,
            spent: Cell::new(Spent::default()),
            lines: Vec::new(),
            scratches: vec![ClassScratch::default()],
            crossings: BTreeMap::new(),
            versions,
            basis,
            square_pieces,
            planned: BTreeMap::new(),
            planned_squares: BTreeMap::new(),
            stale: BTreeMap::new(),
            recut: Recut::default(),
            water: Water::default(),
        })
    }

    /// The tree and the ground as N9's spot tables read it, for a reader that is not a walker (E4's set-down, #2772).
    pub fn with_ground<T>(&mut self, f: impl FnOnce(&Tree, &mut dyn Ground) -> T) -> T {
        let Town {
            map,
            tree,
            buildings,
            ground,
            surfaces,
            passages,
            ..
        } = self;
        let tree: &Tree = tree;
        let mut g = Grounds {
            tree,
            map: MapRef::Own(map),
            surfaces,
            buildings,
            ground: *ground,
            passages,
            door: None,
            mouths: true,
        };
        f(tree, &mut g)
    }

    /// What [`Town::rebuild`] reads besides the tree, as the ground stands now.
    pub fn basis(&self) -> Basis {
        let mut basis = self.basis.clone();
        basis.classes = self
            .classes
            .iter()
            .map(|(&size, g)| (size, g.basis.clone()))
            .collect();
        basis
    }

    /// Each prepared class's route map and buildings, as the edit guard keeps them (#6285, `crate::edit::safety`).
    pub(crate) fn class_maps(&self) -> impl Iterator<Item = (Size, &Map, &[Building])> {
        self.classes
            .iter()
            .map(|(&size, g)| (size, &g.map, g.buildings.as_slice()))
    }

    /// Off-clock startup preparation, only for classes admitted by the configured catalogue.
    pub fn prepare_classes(&mut self, sizes: impl IntoIterator<Item = Size>) -> Result<(), String> {
        for size in sizes {
            if size != Size::Standard && !self.classes.contains_key(&size) {
                crate::commit::off_clock();
                let room = self.basis.room;
                let g = Self::assemble_for(&self.tree, self.ground, &self.versions, size, 1, room)?;
                self.classes.insert(size, Geometry::from(g, self.ground));
            }
        }
        Ok(())
    }

    /// Gives `body` the abilities `has` (`crate::routes`' masks, #3225): its routes, lines and crossings are a body's
    /// with them. The open ground's wet surfaces are cut the first time a body may wade or swim.
    pub fn allow(&mut self, body: Id, has: Mask) {
        self.water.abilities.insert(body, has);
        if has & (crate::routes::WADE | crate::routes::SWIM) != 0 && !self.water.built {
            self.water
                .cut(&self.map, self.ground, self.basis.open.terrain.as_ref());
        }
    }

    /// The surfaces a body of class `size` steps on while it stands on `ground` (#3225): its class's on dry ground,
    /// the open ground's wet surfaces otherwise (the standard class only).
    pub fn surfaces_on(
        &self,
        size: Size,
        ground: crate::gaits::Ground,
    ) -> Option<&BTreeMap<Id, Surface>> {
        match ground {
            crate::gaits::Ground::Dry => self.surfaces_for(size),
            g if size == Size::Standard => self.water.surfaces(g),
            _ => None,
        }
    }

    pub fn surfaces_for(&self, size: Size) -> Option<&BTreeMap<Id, Surface>> {
        if size == Size::Standard {
            Some(&self.surfaces)
        } else {
            self.classes.get(&size).map(|g| &g.surfaces)
        }
    }

    pub fn size_of(&self, body: Id) -> Size {
        self.body_classes
            .get(&body)
            .copied()
            .unwrap_or(Size::Standard)
    }

    /// Whether `body` could walk from where it stands to `to` (µm, its node's frame), #5628: both points on dry ground
    /// of one part of the map for its size, the walkable area a walk's route is searched in ([`Map::may_reach`]), so
    /// a walk joins them. Ground a fence or a wall shuts off from where it stands is another part: false. Not a
    /// straight line: a body in a doorway may be stepped to a spot past the door's jamb, which a walk reaches round
    /// it. The world's step aside moves a still body only where this holds. Off the map (no dry ground within the
    /// edge's rounding at either point): false.
    pub fn may_walk_to(&self, body: &Body, to: Vec3) -> bool {
        let node = node_of(body);
        let Ok((map, ..)) = self.geometry(self.size_of(body.id)) else {
            return false;
        };
        let (Some(a), Some(b)) = (
            map.spot_near(node, body.pose.position, AT_EDGE),
            map.spot_near(node, to, AT_EDGE),
        ) else {
            return false;
        };
        map.may_reach(a.piece, b.piece)
    }

    /// Keep active followers the same distance from strangers as walkers. Memberships come from the live
    /// activity tree, not this map snapshot; a shared activity exempts only that pair. This changes controller
    /// inputs, never poses. The mover probes the proposed input before it is handed to the real controller.
    pub fn guard_followers(
        &mut self,
        controller: &Controller,
        followers: &BTreeSet<Id>,
        memberships: &BTreeMap<Id, BTreeSet<Id>>,
        controls: &mut [(Id, crate::controller::Driver, ControllerInput)],
        tick: Micros,
    ) -> Vec<(Id, Refusal)> {
        self.guard_followers_by(controller, followers, controls, tick, &|id, other| {
            Self::follow_room(memberships, id, other)
        })
    }

    pub(crate) fn follow_room(
        memberships: &BTreeMap<Id, BTreeSet<Id>>,
        id: Id,
        other: Id,
    ) -> Option<i64> {
        let members = memberships
            .get(&id)
            .zip(memberships.get(&other))
            .is_some_and(|(a, b)| !a.is_disjoint(b));
        (!members).then_some(FOLLOW_ROOM)
    }

    pub(crate) fn guard_followers_by(
        &mut self,
        controller: &Controller,
        followers: &BTreeSet<Id>,
        controls: &mut [(Id, crate::controller::Driver, ControllerInput)],
        tick: Micros,
        room: &dyn Fn(Id, Id) -> Option<i64>,
    ) -> Vec<(Id, Refusal)> {
        let mut refused = Vec::new();
        for (id, _, input) in controls {
            if !followers.contains(id) || input.velocity == Vec3::ZERO {
                continue;
            }
            match self.follower_input(controller, *id, input.velocity, room, tick) {
                Ok(v) => input.velocity = v,
                Err(r) => {
                    input.velocity = Vec3::ZERO;
                    refused.push((*id, r));
                }
            }
        }
        refused
    }

    fn follower_input(
        &mut self,
        controller: &Controller,
        id: Id,
        want: Vec3,
        room: &dyn Fn(Id, Id) -> Option<i64>,
        tick: Micros,
    ) -> Result<Vec3, Refusal> {
        use crate::ground::scene;
        let bad = |s: String| refusal("follow.body-check", s);
        let body = controller
            .body(id)
            .ok_or_else(|| bad("no follower body".into()))?;
        let frame = self
            .tree
            .handle(body.pose.frame.node)
            .ok_or_else(|| bad("no follower frame".into()))?;
        let to_root = xform_to(&self.tree, frame, self.tree.root()).map_err(&bad)?;
        let [w, x, y, z] = to_root.rot.parts();
        let inverse = if w == 0 {
            to_root.rot
        } else {
            Quat::new(w, -x, -y, -z).map_err(|e| bad(format!("{e:?}")))?
        };
        let mut near = Vec::new();
        for other in controller.ids().filter(|other| *other != id) {
            let Some(gap) = room(id, other) else {
                continue;
            };
            let b = controller
                .body(other)
                .ok_or_else(|| bad("no nearby body".into()))?;
            let from = self
                .tree
                .handle(b.pose.frame.node)
                .ok_or_else(|| bad("no nearby frame".into()))?;
            let slot = match b.pose.frame.slot {
                Some(slot) => scene::slot_point(&self.tree, from, slot)
                    .ok_or_else(|| bad("no nearby slot".into()))?,
                None => Vec3::ZERO,
            };
            let position = b
                .pose
                .position
                .plus(slot)
                .map_err(|e| bad(format!("{e:?}")))?;
            let root = xform_to(&self.tree, from, self.tree.root())
                .and_then(|x| x.point(position))
                .map_err(&bad)?;
            let relative = Vec3::new(
                root.x - to_root.pos.x,
                root.y - to_root.pos.y,
                root.z - to_root.pos.z,
            );
            let p = inverse
                .rotate(relative)
                .map_err(|e| bad(format!("{e:?}")))?;
            if (p.y - body.pose.position.y).abs() < skills::route::LEVEL {
                near.push((p, gap));
            }
        }
        let p = body.pose.position;
        let view = self.view_for(id)?;
        let surface = view
            .surface_of(body)
            .ok_or_else(|| bad("no follower surface".into()))?;
        for v in follower_steps(p, want, tick, &near) {
            let moved = Controller::probe(surface, body, walk([v.x, v.z]), tick, 0)?;
            let actual = Vec3::new(
                (moved.pose.position.x - p.x) * 1_000_000 / tick.max(1),
                0,
                (moved.pose.position.z - p.z) * 1_000_000 / tick.max(1),
            );
            if (v == Vec3::ZERO || actual != Vec3::ZERO)
                && follower_bound(p, actual, tick, &near, 0) == actual
            {
                return Ok(v);
            }
        }
        Ok(Vec3::ZERO)
    }

    /// Whether `body` walks from where it stands to `to` in a straight line on its own surface for its size (#5711):
    /// the controller's dry run of that walk ends within [`STRAIGHT_WITHIN`] of `to`, so no wall, fence or edge of
    /// its ground lies on the way. Dry ground only; false with no surface.
    pub fn walks_straight(&self, body: &Body, to: Vec3) -> bool {
        let Some(s) = self
            .surfaces_for(self.size_of(body.id))
            .and_then(|s| s.get(&node_of(body)))
        else {
            return false;
        };
        let p = body.pose.position;
        // In one second, at the velocity that is the whole way: the controller's dry run, moving nothing.
        Controller::probe(s, body, walk([to.x - p.x, to.z - p.z]), 1_000_000, 0).is_ok_and(|b| {
            dist2_xz([b.pose.position.x, b.pose.position.z], [to.x, to.z]) <= sq(STRAIGHT_WITHIN)
        })
    }

    /// A successful class change invalidates that body's line; refused changes never call this.
    pub fn set_class(&mut self, body: Id, size: Size) {
        if size == Size::Standard {
            self.body_classes.remove(&body);
        } else {
            self.body_classes.insert(body, size);
        }
        self.lines.retain(|(id, _)| *id != body);
        self.planned.remove(&body);
        self.planned_squares.remove(&body);
    }

    fn keep_scratches(&mut self) {
        for s in &mut self.scratches {
            self.map.keep(&mut s.standard);
            for (size, scratch) in &mut s.other {
                if let Some(g) = self.classes.get_mut(size) {
                    g.map.keep(scratch);
                }
            }
        }
    }

    /// The ground `body`'s last plan crossed, each node with its version then.
    pub fn planned_on(&self, body: Id) -> &[(Id, u64)] {
        self.planned.get(&body).map_or(&[], Vec::as_slice)
    }

    /// The corner `body`'s line aims at next: the node it was searched on and x and z there, µm (read only).
    pub fn next_corner(&self, body: Id) -> Option<(Id, [i64; 2])> {
        self.next_corner_toward(body).map(|(node, c, _)| (node, c))
    }

    /// [`Town::next_corner`] with the leg's end the line goes toward, x and z µm in the same node's frame: what C21's
    /// stall watch measures a walk's progress against (a route with crossings has a leg's end short of its goal).
    /// `None` for the leg's end of a line forgotten on a planner's thread (`Lines::forget`: aimed at no point), whose
    /// kept corner is still given.
    pub fn next_corner_toward(&self, body: Id) -> Option<(Id, [i64; 2], Option<[i64; 2]>)> {
        let i = self.lines.binary_search_by_key(&body, |e| e.0).ok()?;
        let l = &self.lines[i].1;
        let to = (l.to.x != i64::MIN).then_some([l.to.x, l.to.z]);
        Some((l.node, *l.points.get(l.next)?, to))
    }

    /// Off the clock thread: the ground as `part` leaves the tree `base` (a copy of this town's, as it stands when
    /// the part is checked; `header` is the zone's), with the versions of the nodes it touches bumped from `versions`.
    /// When the open ground is not touched, only the buildings whose floors are touched are read again, on the open
    /// ground in `basis` (#3276); otherwise, or when one of them cannot be read alone, the whole ground is built.
    pub fn rebuild(
        mut base: Tree,
        header: &Header,
        ground: Id,
        versions: &Versions,
        basis: &Basis,
        part: &Part,
    ) -> Result<Rebuilt, String> {
        Town::rebuild_on(&mut base, header, ground, versions, basis, part)
    }

    /// [`Town::rebuild`] on a copy the caller keeps: `base` is left as the part leaves it (G3b, #3449). Dropping a
    /// whole copy of Eden's tree costs tens of milliseconds, so a caller that reuses its copies (K8's spares) or drops
    /// them elsewhere does not pay it here.
    pub fn rebuild_on(
        base: &mut Tree,
        header: &Header,
        ground: Id,
        versions: &Versions,
        basis: &Basis,
        part: &Part,
    ) -> Result<Rebuilt, String> {
        crate::commit::off_clock();
        // What the part changes is read in the tree before it is applied to it in place: no second copy (G3b).
        let prerequisites = Arc::new(Self::prerequisites(base, part));
        let words = Arc::new(Self::word_sets(base, part));
        let ids = changed(base, part);
        // The open ground's squares are cut again alone unless the part changes the ground's own node: a link that
        // only ends on it (a building's front door) changes its doorways, which the cut reads again with the squares
        // about them (`Index::recut`'s gates), not the ground itself (#8150).
        // #8366: nor when it changes only the ground's terrain (its tiles): the squares are cut again where the tiles
        // differ, on the new tiles.
        let terrain = crate::ground::terrain_only(part, ground);
        let cut_ids: Vec<Id> =
            if crate::ground::changed_itself(base, part).contains(&ground) && !terrain {
                ids.clone()
            } else {
                ids.iter().copied().filter(|&n| n != ground).collect()
            };
        // A part that holds a floor, a stair or a ladder of its own, or a frame whose standing place a joint makes or
        // unmakes (racks T9, T6), changes what is ground where it is: the ground is built again from the tree, as a
        // start builds it, never left as it was. A part is in a thing (a bay, a crew) before or after the change; a
        // building on the open ground before and after is read again where it is, as before (G3b).
        let in_thing = |t: &Tree, id: &Id| {
            t.handle(*id)
                .and_then(|h| t.node(h))
                .and_then(|n| n.parent())
                .is_some_and(|p| p != ground)
        };
        // Read before the change and after it: a part made straight into a bay holds its floor only after.
        let holds_ways = |t: &Tree, id: &Id| {
            t.handle(*id)
                .and_then(|h| t.children(h))
                .unwrap_or(&[])
                .iter()
                .any(|&c| {
                    t.node(c).is_some_and(|n| {
                        replica::world_model::plain(n.kind().as_str())
                            == crate::ground::scene::FLOOR
                    })
                })
        };
        let part_ways = |t: &Tree| ids.iter().any(|id| holds_ways(t, id) && in_thing(t, id));
        let mut ways = part_ways(base);
        let mut touched = BTreeSet::new();
        grounds(base, &ids, &mut touched);
        let kids = basis.index.children(base, &ids);
        let parent = |t: &Tree, n: Id| t.handle(n).and_then(|h| t.node(h)).and_then(|n| n.parent());
        let parents: BTreeMap<Id, Id> = touched
            .iter()
            .filter_map(|&f| Some((f, parent(base, f)?)))
            .collect();
        base.apply(header, part)
            .map_err(|e| format!("{}: {}", e.name, e.detail))?;
        grounds(base, &ids, &mut touched);
        ways = ways || part_ways(base);
        let mut versions = versions.clone();
        versions.bump(&touched);
        let (versions, base): (Versions, &Tree) = (versions, base);
        // The open ground's scene as the part leaves it, read at most once for every class, and only when a class's cut
        // reaches the open ground's edge (#6290, [`Town::recut`]).
        let edge_scene = EdgeScene::new();
        // One class's ground on its own basis: the standard class's, and each prepared class's with the same cut of
        // its own squares and the same read of its buildings (S13b), each built whole only when it must be.
        let class = |basis: &Basis| -> Result<(Fresh, Basis, Option<&'static str>), String> {
            let (mut why, mut joined) = (None, None);
            let fresh = if ways {
                why = Some("a part that holds a floor, a stair or a ladder moved");
                Fresh::Whole(Box::new(Town::assemble_for(
                    base, ground, &versions, basis.size, 1, basis.room,
                )?))
            } else if touched.contains(&ground) {
                // The buildings whose floors the part touches besides the open ground (a creator's new building, S13):
                // read again with the squares cut again, not the whole ground built.
                let things: Option<BTreeSet<Id>> = touched
                    .iter()
                    .filter(|&&f| f != ground)
                    .map(|&f| parent(base, f).or_else(|| parents.get(&f).copied()))
                    .collect();
                let r = match things {
                    Some(things) => {
                        Town::recut(&kids, base, &cut_ids, terrain, basis, &things, &edge_scene)
                    }
                    None => Err("a floor of no building"),
                };
                match r {
                    Ok(f) => f,
                    Err(w) => {
                        why = Some(w);
                        Fresh::Whole(Box::new(Town::assemble_for(
                            base, ground, &versions, basis.size, 1, basis.room,
                        )?))
                    }
                }
            } else {
                match Town::reread(&parents, base, ground, &touched, basis) {
                    Some((bs, j)) => {
                        joined = Some(j);
                        Fresh::Buildings(bs)
                    }
                    None => Fresh::Whole(Box::new(Town::assemble_for(
                        base, ground, &versions, basis.size, 1, basis.room,
                    )?)),
                }
            };
            let mut after = match &fresh {
                Fresh::Whole(g) => g.3.clone(),
                Fresh::Squares(_, next, _) => next.clone(),
                Fresh::Buildings(_) => basis.clone(),
            };
            if let Some(j) = joined {
                after.joined = Arc::new(j);
            }
            if !matches!(&fresh, Fresh::Whole(_)) {
                let mut layout = (*basis.layout).clone();
                let mut flags = (*basis.flags).clone();
                let mut floors = (*basis.floors).clone();
                let buildings = match &fresh {
                    Fresh::Squares(squares, _, bs) => {
                        for (sq, pcs, on, _) in squares {
                            layout.squares.insert(
                                *sq,
                                (layout.count..layout.count + pcs.len() as u32).collect(),
                            );
                            layout.count += pcs.len() as u32;
                            flags.insert(*sq, on.clone());
                        }
                        bs
                    }
                    Fresh::Buildings(bs) => bs,
                    Fresh::Whole(_) => unreachable!(),
                };
                // Each building read again is known with its links and reach as it is read now, as a whole build knows
                // it (the open ground's gates are neither): the next edit reads it on what it is.
                let mut known = (*basis.known).clone();
                let mut reaches = (*basis.reach).clone();
                let mut ends = (*basis.ends).clone();
                for (building, surfaces) in buildings {
                    // Removed floors are absent from the canonical tree; stale immutable sources cannot be selected.
                    floors.retain(|id, _| base.handle(*id).is_some());
                    for (id, surface) in surfaces {
                        floors.insert(*id, Arc::new(surface.clone()));
                    }
                    if building.thing != ground && !is_building(base, building.thing) {
                        known.remove(&building.thing);
                        reaches.remove(&building.thing);
                        ends.remove(&building.thing);
                    } else if building.thing != ground {
                        known.insert(building.thing, own_links(building));
                        match reach(building) {
                            Some(r) => reaches.insert(building.thing, r),
                            None => reaches.remove(&building.thing),
                        };
                        match ground_ends(building, ground, basis.size.radius_mm()) {
                            Some(r) => ends.insert(building.thing, r),
                            None => ends.remove(&building.thing),
                        };
                    }
                }
                after.layout = Arc::new(layout);
                after.flags = Arc::new(flags);
                after.floors = Arc::new(floors);
                after.known = Arc::new(known);
                after.reach = Arc::new(reaches);
                after.ends = Arc::new(ends);
            }
            Ok((fresh, after, why))
        };
        // Each prepared class on a thread of its own beside the standard class's (#7076): a class reads the tree and its
        // own basis and writes nothing shared, so what each builds is what building them in turn gave, and they are
        // taken in the classes' order. An edit that builds the whole ground for several classes waits for the slowest
        // of them, not for their sum. A class the system gives no thread is built here, in its turn. Nothing kept per
        // thread carries into a class's thread: this one was checked off the clock above, and a class reads none.
        let (first, rest) = std::thread::scope(|s| {
            let class = &class;
            let rest: Vec<_> = basis
                .classes
                .iter()
                .map(|(&size, b)| {
                    let on = std::thread::Builder::new().spawn_scoped(s, move || class(b));
                    (size, b, on)
                })
                .collect();
            let first = class(basis);
            let rest: Vec<_> = rest
                .into_iter()
                .map(|(size, b, on)| {
                    let built = match on {
                        Ok(h) => h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
                        Err(_) => class(b),
                    };
                    (size, built)
                })
                .collect();
            (first, rest)
        });
        let (fresh, mut after, why) = first?;
        let mut classes = BTreeMap::new();
        for (size, built) in rest {
            let (f, a, w) = built?;
            after.classes.insert(size, a);
            classes.insert(size, (f, w));
        }
        Ok(Rebuilt {
            prerequisites,
            words,
            after,
            before_layout: Arc::clone(&basis.layout),
            classes,
            touched,
            versions,
            fresh,
            why,
        })
    }

    /// The open ground's squares `part` changes, cut again alone from `after` (G3b, #3449, `crate::ground::open`),
    /// with the basis as they leave it, and the buildings `things` (those whose floors the part touches, S13) read
    /// again on them; refused with why when the whole ground must be built (a change the index cannot cut alone, one
    /// that moves the open ground's edge, or a building that cannot be read alone).
    fn recut(
        before: &BTreeSet<Id>,
        after: &Tree,
        ids: &[Id],
        terrain: bool,
        basis: &Basis,
        things: &BTreeSet<Id>,
        edge_scene: &EdgeScene,
    ) -> Result<Fresh, &'static str> {
        let open = &basis.open;
        let cut = |sq: (i32, i32)| {
            if !open.squares.contains_key(&sq) {
                return None;
            }
            Some(
                open.meets
                    .iter()
                    .filter(|(s, _)| *s == sq)
                    .map(|(_, m)| m.clone())
                    .collect(),
            )
        };
        let r = basis
            .index
            .recut(before, after, ids, basis.size.radius_mm(), terrain, &cut)?;
        // The open ground is cut over the box of what stands on it (`OpenGround::squares`), so a change on a square at
        // that box's edge may move the edge in: a whole build would no longer cut the squares past it, and a body
        // standing there would have no ground (#6290). A change that moves it out already builds whole (a square not
        // cut before). On each edge the cut reaches, the edge holds when what stands on the open ground after the
        // change still reaches its square without being grown ([`inner`], from the index's parts, which reads no tree);
        // else the squares a whole build cuts are read from the scene, read once for every class and prepared, not
        // cut. A change that moves the edge builds the whole ground.
        let edge = open
            .squares
            .keys()
            .fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |e, &(i, j)| {
                [e[0].min(i), e[1].min(j), e[2].max(i), e[3].max(j)]
            });
        let mut reached = [false; 4];
        for ((i, j), ..) in &r.squares {
            for (k, v) in [*i, *j, *i, *j].into_iter().enumerate() {
                reached[k] |= v == edge[k];
            }
        }
        if reached.contains(&true) {
            let inner = inner(r.index.scenes());
            let sq = crate::ground::SQUARE * 1000;
            let holds = |k: usize| {
                inner.is_some_and(|b| {
                    let at = b[k].div_euclid(sq);
                    if k < 2 {
                        at <= i64::from(edge[k])
                    } else {
                        at >= i64::from(edge[k])
                    }
                })
            };
            if !(0..4).all(|k| !reached[k] || holds(k)) {
                let scene = edge_scene
                    .get_or_init(|| crate::ground::Scene::of(after, basis.index.ground()).ok())
                    .as_ref()
                    .ok_or("the open ground's edge")?;
                let now = OpenGround::prepare(scene, basis.size.radius_mm())
                    .map_err(|_| "the open ground's edge")?
                    .squares();
                let span = now
                    .first()
                    .zip(now.last())
                    .map(|(a, b)| [a.0, a.1, b.0, b.1]);
                if span != Some(edge) {
                    return Err("a change that moves the open ground's edge");
                }
            }
        }
        let mut cut_open = (**open).clone();
        // The tops of the ground cover a body walks on (#5906): a change that brings, moves or takes cover gives the
        // open ground new ones; otherwise the terrain stays the one shared. Where they differ is kept (#6815).
        let mut tops_at = Vec::new();
        // #8366: new tiles give the open ground a new terrain, its tops over it, and every body or link's end standing
        // where they differ stands at another height: as tops that moved.
        if !r.terrain_at.is_empty() {
            let raw = r.index.terrain().ok_or("the terrain")?;
            cut_open.tops = Some(Arc::new(raw.with_tops(&r.index.tops())));
            cut_open.terrain = Some(raw);
            tops_at.extend(r.terrain_at.iter().copied());
        } else if let (Some(raw), Some(t)) = (&cut_open.terrain, &cut_open.tops) {
            let now = raw.with_tops(&r.index.tops());
            if !now.same_tops(t) {
                tops_at = t.tops_moved(&now);
                cut_open.tops = Some(Arc::new(now));
            }
        }
        let tops_moved = !tops_at.is_empty();
        // The ground's doors (S13): a building placed or removed may bring or take one.
        cut_open.doors =
            ground_doors(after, basis.index.ground()).map_err(|_| "the ground's doors")?;
        let gates_moved = r.gates_moved || cut_open.doors != open.doors;
        let mut squares = Vec::new();
        // The links whose meets on a square cut again changed, and every link that meets a square whose pieces changed:
        // a meet joins the ground only where its middle lies on a piece, so the same meet may gain the ground or lose
        // it (#8213). Their buildings are read again on the new meets and pieces.
        let mut moved = BTreeSet::new();
        // A link whose door on the open ground came, went or is another: the building that holds it names its door.
        for l in open.doors.keys().chain(cut_open.doors.keys()) {
            if open.doors.get(l) != cut_open.doors.get(l) {
                moved.insert(*l);
            }
        }
        // The squares whose pieces the change changed, as boxes (µm).
        let mut reshaped = Vec::new();
        for (sq, pieces, meets, on, wet) in r.squares {
            Arc::make_mut(&mut cut_open.headroom).update(sq, &r.headroom);
            let same = open.squares.get(&sq).is_some_and(|old| **old == pieces);
            if !same {
                let s = crate::ground::SQUARE * 1000;
                let (x, z) = (i64::from(sq.0) * s, i64::from(sq.1) * s);
                reshaped.push([x, z, x + s, z + s]);
            }
            let old: Vec<Meet> = cut(sq).unwrap_or_default();
            let links = old.iter().chain(&meets).map(|m| m.link);
            for l in links.collect::<BTreeSet<_>>() {
                let of = |v: &[Meet]| {
                    v.iter()
                        .filter(|m| m.link == l)
                        .cloned()
                        .collect::<Vec<_>>()
                };
                if !same || of(&old) != of(&meets) {
                    moved.insert(l);
                }
            }
            if old != meets {
                cut_open.meets.retain(|(s, _)| *s != sq);
                cut_open.meets.extend(meets.into_iter().map(|m| (sq, m)));
            }
            cut_open.squares.insert(sq, Arc::new(pieces.clone()));
            squares.push((sq, pieces, on, wet));
        }
        // In the order a whole cut lists them: by square, z then x, and in each square as cut.
        cut_open.meets.sort_by_key(|(s, _)| (s.1, s.0));
        let basis = Basis {
            open: Arc::new(cut_open),
            index: r.index,
            ..basis.clone()
        };
        let ground = basis.index.ground();
        let mut things = things.clone();
        // A building near the change whose treads read otherwise for it: its floors are read again (#8213).
        things.extend(r.near.iter().filter(|&&k| is_building(after, k)));
        let mut unowned = BTreeSet::new();
        for l in moved {
            match basis
                .known
                .iter()
                .find(|(t, ls)| **t != ground && ls.contains(&l))
            {
                Some((t, _)) => {
                    things.insert(*t);
                }
                // A floor's outline step that met no open ground before (another thing stood there) is known to no
                // building: its building is read again on the new meets, as a whole build reads it (#8213).
                None => match step_holder(after, &basis.index, l) {
                    Some(t) => {
                        things.insert(t);
                    }
                    None => {
                        unowned.insert(l);
                    }
                },
            }
        }
        let cut: BTreeSet<(i32, i32)> = squares.iter().map(|(sq, ..)| *sq).collect();
        // New tops move where a link's end on the open ground stands (#6817): each building that reaches where the tops
        // differ, or has a link's end there, is read again on them, as a whole build reads it. Not every building
        // that reaches a square cut again is: that read a joined one and built the whole ground (#6815).
        for (t, r) in basis.reach.iter().chain(basis.ends.iter()) {
            if tops_at.iter().any(|b| overlap(*r, *b)) {
                things.insert(*t);
            }
        }
        // A link's end on the open ground stands on the nearest dry ground there (`Open::near`), read from the pieces
        // of the squares about it: where those pieces changed, though the link's meets did not, each building with a
        // link's end there is read again on them, as a whole build reads it (#8213: a cabin removed beside another's
        // step moved where that step lands by millimetres).
        for (t, r) in basis.ends.iter() {
            if reshaped.iter().any(|b| overlap(*r, *b)) {
                things.insert(*t);
            }
        }
        let mut basis = basis;
        let mut buildings = if things.is_empty() {
            Vec::new()
        } else {
            let (bs, joined) = Town::read_again(after, ground, &things, &basis, Some(&cut))
                .ok_or("a building that cannot be read alone")?;
            basis.joined = Arc::new(joined);
            bs
        };
        // A link whose meets changed, or the pieces of a square it meets (#8213: a gate, as a step, has an end only
        // where its meet's middle lies on them), that no building holds, before the change or as read now, is the open
        // ground's own: a gate. The gates are read again, as a whole build reads them (without the links the buildings
        // hold now), when one is; when a building read again holds other links than before (a link may pass between it
        // and the gates); and when the ground's doorways or doors changed (S13).
        let held = |l: &Id| {
            buildings
                .iter()
                .any(|(b, _)| b.links.iter().any(|k| k.id == *l))
        };
        let none = BTreeSet::new();
        let changed_links = buildings
            .iter()
            .any(|(b, _)| own_links(b) != *basis.known.get(&b.thing).unwrap_or(&none));
        // New tops move the gates' ends on the open ground too (#6817): they are read again on them.
        if gates_moved || changed_links || tops_moved || unowned.iter().any(|l| !held(l)) {
            let mut known = (*basis.known).clone();
            for (b, _) in &buildings {
                known.insert(b.thing, own_links(b));
            }
            buildings.push(
                Town::gates(after, ground, &basis, &known).ok_or("the gates cannot be read")?,
            );
        }
        Ok(Fresh::Squares(squares, basis, buildings))
    }

    /// Each building whose floors are in `touched`, read again from `after` on the open ground of `basis`, with its
    /// floors' surfaces, those it shares a step with read again with it ([`Town::read_again`]), and the open ground's
    /// gates read again when a link joins or leaves one (#7076: a thing set by a doorway may take its way from the
    /// building, and the doorway is then the open ground's own); with the class's `joined` as they leave it. `None`
    /// when the whole ground must be built: the open ground is touched, a building is new, gone or cannot be read, or
    /// its group is too large.
    fn reread(
        before: &BTreeMap<Id, Id>,
        after: &Tree,
        ground: Id,
        touched: &BTreeSet<Id>,
        basis: &Basis,
    ) -> Option<Group> {
        if touched.contains(&ground) {
            return None;
        }
        let parent = |t: &Tree, n: Id| t.handle(n).and_then(|h| t.node(h)).and_then(|n| n.parent());
        let mut things = BTreeSet::new();
        for &f in touched {
            things.insert(parent(after, f).or_else(|| before.get(&f).copied())?);
        }
        let (mut bs, joined) = Town::read_again(after, ground, &things, basis, None)?;
        let none = BTreeSet::new();
        if bs
            .iter()
            .any(|(b, _)| own_links(b) != *basis.known.get(&b.thing).unwrap_or(&none))
        {
            let mut known = (*basis.known).clone();
            for (b, _) in &bs {
                known.insert(b.thing, own_links(b));
            }
            bs.push(Town::gates(after, ground, basis, &known)?);
        }
        Some((bs, joined))
    }

    /// The open ground's own links (its gates) read again from `after` on the open ground of `basis` (G3b): the
    /// links no building of `known` holds.
    fn gates(
        after: &Tree,
        ground: Id,
        basis: &Basis,
        known: &BTreeMap<Id, BTreeSet<Id>>,
    ) -> Option<(Building, BTreeMap<Id, Surface>)> {
        let open = &basis.open;
        let on =
            |sq: (i32, i32), p: [i64; 2]| open.squares.get(&sq).is_some_and(|ps| on_pieces(ps, p));
        let square = |sq: (i32, i32)| open.squares.get(&sq).map(|ps| &ps[..]);
        let near = |p: [i64; 2]| nearest_dry(&square, p, END_ON_EDGE);
        let o = Open {
            ground,
            place: crate::ground::scene::Xform::IDENTITY,
            meets: &open.meets,
            on: &on,
            near: &near,
            doors: &open.doors,
            terrain: open.tops.as_deref(),
        };
        let all: BTreeSet<Id> = known
            .iter()
            .filter(|(t, _)| **t != ground)
            .flat_map(|(_, ls)| ls.iter().copied())
            .collect();
        Some((Building::of_ground(after, o, &all).ok()?, BTreeMap::new()))
    }

    /// Each building of `things` read again from `after` on the open ground of `basis`, with its floors' surfaces, and
    /// the buildings that share a step with one of them (#3227) read again with them; with the class's `joined` as
    /// they leave it. `None` as [`Town::reread`] says. With `cut`, the open ground's squares cut again with it (S13): a
    /// building may be new; more than one new building is built whole (neither's reach is known to the other).
    ///
    /// A step from one building's floor onto another's (`crate::links::floor_joins`) is the first's link with an end on
    /// the second's floor, so neither can be put on the map without the other (#7076). The group is every building of
    /// `things` and, in turn, each building within the reach of one of the group that shares a step with it after the
    /// change or may have before it (both were `joined`); they are read again and put on together
    /// ([`Map::replace_all`]), their steps found among them and every building within their reach, in the order a
    /// whole build reads them. A group larger than [`GROUP`] is built whole.
    fn read_again(
        after: &Tree,
        ground: Id,
        things: &BTreeSet<Id>,
        basis: &Basis,
        cut: Option<&BTreeSet<(i32, i32)>>,
    ) -> Option<Group> {
        let gh = after.handle(ground)?;
        let open = &basis.open;
        let on =
            |sq: (i32, i32), p: [i64; 2]| open.squares.get(&sq).is_some_and(|ps| on_pieces(ps, p));
        let square = |sq: (i32, i32)| open.squares.get(&sq).map(|ps| &ps[..]);
        let near = |p: [i64; 2]| nearest_dry(&square, p, END_ON_EDGE);
        let read = |thing: Id| {
            let o = Open {
                ground,
                place: xform_to(after, after.handle(thing)?, gh).ok()?,
                meets: &open.meets,
                on: &on,
                near: &near,
                doors: &open.doors,
                terrain: open.tops.as_deref(),
            };
            Building::read_checked(after, thing, Some(o), basis.size.radius_mm(), basis.room).ok()
        };
        // Each building of the group as read now, none for one gone.
        let mut group: BTreeMap<Id, Option<Building>> = BTreeMap::new();
        let mut new_ones = 0;
        for &thing in things {
            let old = match (basis.known.get(&thing), cut) {
                (Some(old), _) => old,
                (None, Some(_)) => {
                    new_ones += 1;
                    if new_ones > 1 {
                        return None;
                    }
                    group.insert(thing, Some(read(thing)?));
                    continue;
                }
                (None, None) => return None,
            };
            // A building removed with the squares it stood on cut again (S13): a building of nothing, whose floors
            // and links leave the map, when its links met the open ground on those squares only. So is a thing left
            // with no floor (#5216: a deck whose one floor was removed): a whole build lists it no longer.
            if cut.is_some() && thing != ground && !is_building(after, thing) {
                let elsewhere = |l: &Id| {
                    open.meets
                        .iter()
                        .any(|(sq, m)| m.link == *l && !cut.is_some_and(|c| c.contains(sq)))
                };
                if old.iter().any(elsewhere) {
                    return None;
                }
                group.insert(thing, None);
                continue;
            }
            group.insert(thing, Some(read(thing)?));
        }
        // A building with no reach whose floors hold something for this class to stand on is built whole; one with
        // nothing for this class to stand on shares no step (#7076): a whole build gives it no reach either.
        if group
            .values()
            .flatten()
            .any(|b| reach(b).is_none() && !bare(b))
        {
            return None;
        }
        // A step carried across an edge reaches further than `JOIN_REACH` for a wide body, and lands within
        // `MEET_ON` of the far floor: the boxes are grown by the rest, so a building whose floor such a step may land
        // on is within reach.
        let carried = 2 * (basis.size.radius_mm() + crate::ground::MARGIN + 1) * 1000
            + 2 * (crate::links::MEET_ON + 1) * 1000;
        let grow = (carried - 2 * JOIN_REACH).max(0);
        let boxes = |m: Id, b: Option<&Building>| -> Vec<[i64; 4]> {
            basis
                .reach
                .get(&m)
                .copied()
                .into_iter()
                .chain(b.and_then(reach))
                .map(|r| [r[0] - grow, r[1] - grow, r[2] + grow, r[3] + grow])
                .collect()
        };
        // The buildings within reach of each one of the group, read, and the order a whole build reads buildings in.
        let mut others: BTreeMap<Id, Building> = BTreeMap::new();
        let mut close_of: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
        let order = tree_order(after, gh);
        let in_order = |ids: &mut Vec<Id>| ids.sort_by_key(|id| order.get(id).copied());
        let mut queue: Vec<Id> = group.keys().copied().collect();
        while let Some(m) = queue.pop() {
            let mine = boxes(m, group.get(&m).and_then(Option::as_ref));
            let close: Vec<Id> = basis
                .reach
                .iter()
                .filter(|(o, r)| **o != m && mine.iter().any(|b| overlap(*b, **r)))
                .map(|(o, _)| *o)
                .collect();
            for &o in &close {
                if !group.contains_key(&o) && !others.contains_key(&o) {
                    others.insert(o, read(o)?);
                }
            }
            // Before the change: one that shared a step with a building within its reach that shared one too.
            let mut with: BTreeSet<Id> = BTreeSet::new();
            if basis.joined.contains(&m) {
                with.extend(close.iter().filter(|o| basis.joined.contains(o)));
            }
            // After it: a step from it onto one within its reach, or from one within its reach not yet of the group
            // onto it.
            if group.get(&m).is_some_and(Option::is_some) {
                let mut ids: Vec<Id> = std::iter::once(m)
                    .chain(close.iter().filter(|o| !group.contains_key(o)).copied())
                    .collect();
                in_order(&mut ids);
                let bs: Vec<&Building> = ids
                    .iter()
                    .filter_map(|id| group.get(id).and_then(Option::as_ref).or(others.get(id)))
                    .collect();
                for (i, b) in bs.iter().enumerate() {
                    if b.thing != m && b.loose.is_empty() {
                        continue;
                    }
                    for l in steps_from(&bs, i) {
                        let ends = step_owners(&bs, i, &l);
                        if ends.contains(&m) {
                            with.extend(ends);
                        }
                    }
                }
            }
            close_of.insert(m, close);
            for o in with {
                if group.contains_key(&o) {
                    continue;
                }
                let b = match others.remove(&o) {
                    Some(b) => b,
                    None => read(o)?,
                };
                group.insert(o, Some(b));
                if group.len() > GROUP {
                    return None;
                }
                queue.push(o);
            }
        }
        // Each one's steps, found among it, the buildings within its reach and those of the group whose reach meets
        // its own as they are now, in a whole build's order.
        let reaches: BTreeMap<Id, Vec<[i64; 4]>> = group
            .iter()
            .map(|(&id, b)| (id, boxes(id, b.as_ref())))
            .collect();
        let mut joins: Vec<(Id, crate::links::Link)> = Vec::new();
        let mut joined: BTreeSet<Id> = basis
            .joined
            .iter()
            .filter(|t| !group.contains_key(t))
            .copied()
            .collect();
        for (&m, b) in &group {
            if b.is_none() {
                continue;
            }
            let meets = |o: &Id| {
                reaches[&m]
                    .iter()
                    .any(|a| reaches[o].iter().any(|r| overlap(*a, *r)))
            };
            let mut ids: Vec<Id> = std::iter::once(m)
                .chain(
                    close_of[&m]
                        .iter()
                        .filter(|o| !group.contains_key(o))
                        .copied(),
                )
                .chain(
                    group
                        .iter()
                        .filter(|(o, b)| **o != m && b.is_some() && meets(o))
                        .map(|(o, _)| *o),
                )
                .collect();
            in_order(&mut ids);
            let bs: Vec<&Building> = ids
                .iter()
                .filter_map(|id| group.get(id).and_then(Option::as_ref).or(others.get(id)))
                .collect();
            let i = ids.iter().position(|id| *id == m)?;
            for l in steps_from(&bs, i) {
                joined.extend(step_owners(&bs, i, &l));
                joins.push((m, l));
            }
        }
        let mut out = Vec::new();
        for (thing, b) in group {
            let Some(mut b) = b else {
                let gone = Building {
                    thing,
                    links: Vec::new(),
                    floors: BTreeMap::new(),
                    place: crate::ground::scene::Xform::IDENTITY,
                    loose: Vec::new(),
                };
                out.push((gone, BTreeMap::new()));
                continue;
            };
            for (_, l) in joins.iter().filter(|(o, _)| *o == thing) {
                b.join(l.clone());
            }
            let surfaces = b
                .floors
                .iter()
                .map(|(&f, (_, patch))| (f, Surface::new(f, patch.pieces.clone())))
                .collect();
            out.push((b, surfaces));
        }
        Some((out, joined))
    }

    /// The `souls:kind` node at the root of `tree` that defines `kind`, if one does.
    fn definition_of(tree: &Tree, kind: &Name) -> Option<Id> {
        use replica::kinds::defined;
        tree.children(tree.root())?
            .iter()
            .filter_map(|h| tree.node(*h))
            .find(|n| {
                defined::is_definition(n.kind().as_str())
                    && defined::named(n.fields()) == Some(kind.as_str())
            })
            .map(|n| n.id())
    }

    /// Whether setting `field` on `node` of `tree` sets a thing's words ([`replica::fields::sets_words`]).
    fn words(tree: &Tree, node: Id, field: u64) -> bool {
        tree.handle(node)
            .and_then(|h| tree.node(h))
            .is_some_and(|n| replica::fields::sets_words(n.fields(), field))
    }

    /// The sets of `part` that set a thing's words in `tree` ([`Town::words`]), `(node, field)`: the one predicate both
    /// [`Town::prerequisites`] and [`Town::install_then`] leave words out by (#7607).
    fn word_sets(tree: &Tree, part: &Part) -> BTreeSet<(Id, u64)> {
        part.effects
            .iter()
            .filter_map(|e| match &e.body {
                replica::effects::Body::Changes(cs) => Some(cs),
                _ => None,
            })
            .flatten()
            .filter_map(|c| match &c.change {
                replica::effects::Change::Set { node, field, .. }
                    if Self::words(tree, *node, *field) =>
                {
                    Some((*node, *field))
                }
                _ => None,
            })
            .collect()
    }

    /// Retain only the part's referenced nodes and their ancestry, before applying it to canonical facts.
    /// Installation projects absent nodes in the same transaction as the part. Existing nodes are never repaired:
    /// their frames must accept the retained transfers/motions, and independent door writes remain untouched.
    fn prerequisites(tree: &Tree, part: &Part) -> Vec<replica::effects::Effect> {
        use replica::effects::{Body, Change, ChangeRec, Effect, Envelope, Rest, TransferRec};
        use replica::pose::{HandOff, Pose};
        let mut refs = BTreeSet::new();
        for effect in &part.effects {
            // #7581: a thing's words move, support and seat nothing: an effect that only sets them needs no projection.
            if let Body::Changes(cs) = &effect.body
                && cs.iter().all(|c| {
                    matches!(&c.change, Change::Set { node, field, .. } if Self::words(tree, *node, *field))
                })
            {
                continue;
            }
            refs.insert(effect.envelope.node);
            match &effect.body {
                Body::Changes(cs) => {
                    for c in cs {
                        match &c.change {
                            Change::Create { pose, kind, .. } => {
                                refs.insert(pose.frame.node);
                                // A kind the world defines in its history: its definition, which a town built before
                                // a start wrote it lacks (the kinds a release added, #6802).
                                if let Some(d) = Self::definition_of(tree, kind) {
                                    refs.insert(d);
                                }
                            }
                            Change::Set { node, field, .. } if Self::words(tree, *node, *field) => {
                            }
                            Change::Remove { node }
                            | Change::Set { node, .. }
                            | Change::Rows { node, .. } => {
                                refs.insert(*node);
                            }
                            Change::Reparent { node, from, pose } => {
                                refs.extend([*node, from.node, pose.frame.node]);
                            }
                            Change::Motion(m) => {
                                refs.extend([m.node, m.pose.frame.node]);
                            }
                            Change::Link { ends, .. } => {
                                refs.extend(ends);
                            }
                            Change::Unlink { link } => {
                                if let Some((_, ends, ..)) = tree.link(*link) {
                                    refs.extend(ends);
                                }
                            }
                        }
                    }
                }
                Body::Transfer(TransferRec::Leave { node, pose, .. }) => {
                    refs.extend([*node, pose.frame.node]);
                }
                _ => {}
            }
        }
        let mut nodes = BTreeMap::new();
        for id in refs {
            let mut at = tree.handle(id);
            while let Some(node) = at.and_then(|h| tree.node(h)) {
                let Some(parent) = node.parent() else {
                    break;
                };
                if nodes.contains_key(&node.id()) {
                    break;
                }
                let Some(place) = node.place() else {
                    break;
                };
                let pose = Pose {
                    frame: Frame {
                        node: parent,
                        slot: node.slot(),
                    },
                    position: place.position,
                    orientation: place.orientation,
                    support: place.support,
                };
                let mut cs = vec![ChangeRec {
                    change: Change::Create {
                        node: node.id(),
                        kind: node.kind().clone(),
                        pose,
                        audience: node.audience(),
                        fields: node.fields().clone(),
                    },
                    rest: Rest::new(),
                }];
                if let Some(m) = node.moved() {
                    cs.push(ChangeRec {
                        change: Change::Motion(HandOff {
                            node: node.id(),
                            at: m.at,
                            from: m.owner,
                            to: m.owner,
                            pose,
                            linear: m.linear,
                            angular: m.angular,
                        }),
                        rest: Rest::new(),
                    });
                }
                nodes.insert(
                    node.id(),
                    (
                        node.depth(),
                        Effect {
                            envelope: Envelope {
                                sequence: 0,
                                at: 0,
                                cause: Cause::World,
                                actor: Actor::World,
                                audience: node.audience(),
                                node: parent,
                            },
                            body: Body::Changes(cs),
                            events: None,
                            rest: Rest::new(),
                        },
                    ),
                );
                at = tree.handle(parent);
            }
        }
        let mut nodes: Vec<_> = nodes.into_values().collect();
        nodes.sort_by_key(|(depth, _)| *depth);
        nodes.into_iter().map(|(_, effect)| effect).collect()
    }

    /// Keep an active landing on the prepared dry cut, including a point
    /// on a square edge. The controller owns the endpoint until it lands.
    pub fn check_landings(&self, r: &Rebuilt, c: &Controller) -> Result<(), Refusal> {
        let square = |v: i64| v.div_euclid(crate::ground::SQUARE * 1000) as i32;
        let cells = |v: i64| square(v.saturating_sub(1))..=square(v);
        for (size, p, height) in c.dry_landings(self.ground) {
            let b = r.after.classes.get(&size).unwrap_or(&r.after);
            let xz = [p.x, p.z];
            let held = b.size == size
                && cells(p.x).any(|x| {
                    cells(p.z).any(|z| {
                        b.square((x, z))
                            .is_some_and(|s| exits::piece_of(s, p).is_some())
                    })
                });
            let cut = &b.open;
            if !held || !cut.headroom.permits(cut.tops.as_deref(), height, xz, xz) {
                return Err(refusal("edit.body-support-changed", "landing blocked"));
            }
        }
        Ok(())
    }

    /// Lookup-only preflight before the caller commits the same prepared map and part.
    pub fn check_install(&self, r: &Rebuilt) -> Result<(), Refusal> {
        if !r.classes.keys().eq(self.classes.keys()) {
            return Err(refusal(
                "body-class-unprepared",
                "class geometry changed since preparation",
            ));
        }
        Installing::check(
            &self.map,
            &self.link_at,
            &self.buildings,
            self.ground,
            &r.fresh,
        )?;
        for (size, (fresh, _)) in &r.classes {
            let g = &self.classes[size];
            Installing::check(&g.map, &g.link_at, &g.buildings, self.ground, fresh)?;
        }
        Ok(())
    }

    /// On the tick `part` commits: commits it through the zone's one write, its effects numbered from the zone's next
    /// sequence (doors may have opened since it was checked), and installs the ground `r` built for it, in the same
    /// call: the whole ground swapped in, or each building read again replaced on the map. The walks planned on the
    /// changed ground are listed in [`Town::stale`], and the lines of corners on it are dropped. A refused part
    /// installs nothing.
    pub fn install(&mut self, r: Rebuilt, part: &Part) -> Result<(), Refusal> {
        self.install_then(r, part, || Ok(()))
    }

    /// The ground the installs cut again since the last call (#8794).
    pub fn take_recut(&mut self) -> Recut {
        std::mem::take(&mut self.recut)
    }

    /// Whether an install cut ground again since [`Town::take_recut`] was last called.
    pub fn was_recut(&self) -> bool {
        !self.recut.is_empty()
    }

    /// All map and tree input checks precede the paired live write. Its refusal rolls the town tree back;
    /// its success leaves only installation of already checked geometry, with no fallible input check.
    pub fn install_then<T>(
        &mut self,
        r: Rebuilt,
        part: &Part,
        commit: impl FnOnce() -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        // What the threads' route searches found joins the map before it changes (N17b): no scratch outlives its map.
        self.keep_scratches();
        self.check_install(&r)?;
        let mut p = part.clone();
        let mut effects: Vec<_> = r
            .prerequisites
            .iter()
            .filter(|e| {
                let replica::effects::Body::Changes(cs) = &e.body else {
                    unreachable!()
                };
                let replica::effects::Change::Create { node, .. } = &cs[0].change else {
                    unreachable!()
                };
                self.tree.handle(*node).is_none()
            })
            .cloned()
            .collect();
        // #7581: a word set on a node the town neither holds nor is given is not the town's: it is left out, so it
        // never projects the node or judges where it sits.
        let given: BTreeSet<Id> = effects
            .iter()
            .chain(&p.effects)
            .flat_map(|e| match &e.body {
                replica::effects::Body::Changes(cs) => cs.as_slice(),
                _ => &[],
            })
            .filter_map(|c| match &c.change {
                replica::effects::Change::Create { node, .. } => Some(*node),
                _ => None,
            })
            .collect();
        let has = |n: &Id| self.tree.handle(*n).is_some() || given.contains(n);
        // #7607: by the predicate the prerequisites were judged by (a thing's words, never an activity's members), and
        // only an effect this leaves with no change goes: one that had none keeps its place.
        let mut emptied = Vec::with_capacity(p.effects.len());
        for e in &mut p.effects {
            let mut gone = false;
            if let replica::effects::Body::Changes(cs) = &mut e.body {
                let had = cs.len();
                cs.retain(|c| match &c.change {
                    replica::effects::Change::Set { node, field, .. } => {
                        has(node) || !r.words.contains(&(*node, *field))
                    }
                    _ => true,
                });
                gone = had > 0 && cs.is_empty();
            }
            emptied.push(gone);
        }
        let mut gone = emptied.into_iter();
        p.effects.retain(|_| !gone.next().unwrap_or(false));
        let copied = effects.len();
        effects.append(&mut p.effects);
        p.effects = effects;
        for (k, e) in p.effects.iter_mut().enumerate() {
            e.envelope.sequence = self.doors.next + k as u64;
        }
        let bytes = encode(&p.to_value()).map_err(|e| refusal("encoding", e.to_string()))?;
        // #7607: the nodes copied in are the world's, as it admitted them: applied, not judged again; the part's own
        // effects are committed with the map's rules.
        let committed = self.tree.commit_copied_then(
            &self.doors.header,
            &Part::read(&bytes)?,
            copied,
            &self.doors.rules,
            commit,
        )?;
        self.doors.next += p.effects.len() as u64;
        let Rebuilt {
            mut touched,
            versions,
            fresh,
            classes,
            after,
            ..
        } = r;
        for scratch in &mut self.scratches {
            scratch.other.clear();
        }
        self.spots.invalidate_geometry();
        // A change that cuts squares again changes the open ground there only (and the buildings read again): the
        // squares any class cut again (S13b: a larger body's cut reaches further); all of it when a class was built whole.
        // The floors of every building read again are changed ground, those read again only with one that shares a step
        // with them as well (#7076): they are put on the map again.
        for f in std::iter::once(&fresh).chain(classes.values().map(|(f, _)| f)) {
            if let Fresh::Buildings(bs) | Fresh::Squares(_, _, bs) = f {
                touched.extend(bs.iter().flat_map(|(b, _)| b.floors.keys().copied()));
            }
        }
        let cut: Option<BTreeSet<(i32, i32)>> = match &fresh {
            Fresh::Squares(sq, _, _) => {
                let mut cut: BTreeSet<_> = sq.iter().map(|(k, ..)| *k).collect();
                let mut whole = false;
                for (f, _) in classes.values() {
                    match f {
                        Fresh::Squares(sq, ..) => cut.extend(sq.iter().map(|(k, ..)| *k)),
                        Fresh::Whole(_) => whole = true,
                        Fresh::Buildings(_) => {}
                    }
                }
                (!whole).then_some(cut)
            }
            _ => None,
        };
        let ground = self.ground;
        let floors = touched.iter().copied().filter(|n| *n != ground);
        self.recut.floors.extend(floors);
        match &cut {
            Some(cut) => self.recut.squares.extend(cut),
            None => self.recut.whole |= touched.contains(&ground),
        }
        for (size, (f, _)) in classes {
            let (Some(g), Some(b)) = (self.classes.get_mut(&size), after.classes.get(&size)) else {
                unreachable!("check_install matched the prepared classes");
            };
            Installing::of(g).put(&self.tree, ground, f, b.clone(), &versions);
        }
        Installing {
            map: &mut self.map,
            surfaces: &mut self.surfaces,
            buildings: &mut self.buildings,
            basis: &mut self.basis,
            link_at: &mut self.link_at,
            passages: &mut self.passages,
            square_pieces: &mut self.square_pieces,
        }
        .put(&self.tree, ground, fresh, after, &versions);
        self.versions = versions;
        // The wet surfaces follow the map's wet pieces (#3225).
        if self.water.built {
            self.water
                .cut(&self.map, ground, self.basis.open.terrain.as_ref());
        }
        // How far along its squares a walk first reaches a square cut again (0: where it starts), if it does.
        let reaches = |who: &Id| match &cut {
            None => Some(0),
            Some(cut) => self
                .planned_squares
                .get(who)
                .and_then(|s| s.iter().position(|q| cut.contains(q))),
        };
        let changed = |n: &Id| touched.contains(n) && (*n != ground || cut.is_none());
        let mut stale = Vec::new();
        for (&who, planned) in &self.planned {
            let mut rank = None;
            for (k, (n, _)) in planned.iter().enumerate() {
                if changed(n) {
                    rank = Some(k);
                    break;
                }
                if *n == ground
                    && touched.contains(n)
                    && let Some(r) = reaches(&who)
                {
                    rank = Some(k + r);
                    break;
                }
            }
            if let Some(rank) = rank {
                stale.push((who, rank));
            }
        }
        for (who, rank) in stale {
            let r = self.stale.entry(who).or_insert(rank);
            *r = (*r).min(rank);
        }
        // A line of corners on the open ground is dropped when it runs within a metre of a square cut again.
        let sq = crate::ground::SQUARE * 1000;
        let near: Vec<[i64; 4]> = cut
            .iter()
            .flatten()
            .map(|&(i, j)| {
                let (x, z) = (i64::from(i) * sq, i64::from(j) * sq);
                [
                    x - 1_000_000,
                    z - 1_000_000,
                    x + sq + 1_000_000,
                    z + sq + 1_000_000,
                ]
            })
            .collect();
        let crosses = |l: &Line| {
            l.points.windows(2).any(|w| {
                let b = [
                    w[0][0].min(w[1][0]),
                    w[0][1].min(w[1][1]),
                    w[0][0].max(w[1][0]),
                    w[0][1].max(w[1][1]),
                ];
                near.iter().any(|n| overlap(*n, b))
            })
        };
        self.lines.retain(|(_, l)| {
            !(changed(&l.node) || (l.node == ground && touched.contains(&ground) && crosses(l)))
        });
        Ok(committed)
    }

    /// The route map, each node's surface, the buildings and the basis for a rebuild, read from `tree` at `versions`.
    fn assemble_for(
        tree: &Tree,
        ground: Id,
        versions: &Versions,
        size: Size,
        threads: usize,
        room: bool,
    ) -> Result<Assembled, String> {
        // One cut of the open ground and one read of its buildings, shared with the map (S5, 0.133): the squares cut
        // on at most `threads` threads, and the buildings the map read, in the same order as reading them again gave.
        let open = OpenGround::of(tree, ground, size.radius_mm())?;
        // The terrain, read once: the surface, the basis and the index share it (M15, #5514).
        let terrain = open.terrain().cloned().map(Arc::new);
        // The index of the open ground's children reads the terrain alone; the tops a body walks on come from the
        // ground cover it finds, as a local edit's do ([`Town::recut`]). It reads nothing the cut makes, so a start
        // reads it beside the cut (#7618: a quarter second of every start). A thread of its own does not see
        // `scene::without_under_boxes`' flag, which is per thread; nor did the cut's threads before it. Its only
        // callers are checks that cut one floor or the open ground on the calling thread, never a town on threads.
        let (cuts, index) = if threads > 1 {
            std::thread::scope(|s| {
                let index = s.spawn(|| Index::of(tree, ground, terrain.clone()));
                let cuts = open.cut_all(threads);
                (
                    cuts,
                    index
                        .join()
                        .unwrap_or_else(|e| std::panic::resume_unwind(e)),
                )
            })
        } else {
            (
                open.cut_all(threads),
                Index::of(tree, ground, terrain.clone()),
            )
        };
        let index = index?;
        let tops = terrain
            .as_ref()
            .map(|t| Arc::new(t.with_tops(&index.tops())));
        // The map and the open ground's own surface, from the same cut: on two threads when it may fan out.
        let headroom = Arc::new(open.headroom().clone());
        let ground_of = || {
            let (mut pieces, mut meets, mut squares) = (Vec::new(), Vec::new(), BTreeMap::new());
            let mut square_pieces = BTreeMap::new();
            let mut square_flags = BTreeMap::new();
            for ((i, j), p) in &cuts {
                let (i, j) = (*i, *j);
                let first = pieces.len() as u32;
                square_flags.insert((i, j), open.on_terrain(&p.pieces));
                square_pieces.insert((i, j), (first..first + p.pieces.len() as u32).collect());
                squares.insert((i, j), Arc::new(p.pieces.clone()));
                pieces.extend(p.pieces.iter().cloned());
                meets.extend(p.meets.iter().cloned().map(|m| ((i, j), m)));
            }
            let on = open.on_terrain(&pieces);
            let mut surface = Surface::new(ground, pieces);
            if let Some(t) = &tops {
                surface = surface.on_terrain_shared(Arc::clone(t), on);
            }
            surface.set_headroom(&headroom);
            (surface, meets, squares, square_pieces, square_flags)
        };
        let map_of = || {
            Map::build_cut(
                tree,
                ground,
                size,
                &|n| versions.of(n),
                &open,
                tops.as_deref(),
                &cuts,
                threads,
                room,
            )
        };
        let (built, ground_part) = if threads > 1 {
            std::thread::scope(|s| {
                let part = s.spawn(ground_of);
                let built = map_of();
                (
                    built,
                    part.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
                )
            })
        } else {
            (map_of(), ground_of())
        };
        let (map, mut read, joins) = built?;
        let (surface, meets, squares, square_pieces, square_flags) = ground_part;
        let mut surfaces = BTreeMap::new();
        let gdoors = ground_doors(tree, ground)?;
        surfaces.insert(ground, surface);
        // The map's reads end with the open ground's gates (its `of_ground`).
        let gates = read.pop().ok_or("the map read no open ground")?;
        let mut buildings = read;
        for b in &buildings {
            for (&floor, (_, patch)) in &b.floors {
                surfaces.insert(floor, Surface::new(floor, patch.pieces.clone()));
            }
        }
        // The open ground's own links: gates in walls and fences (the map read them with the same doorways).
        let known: BTreeMap<Id, BTreeSet<Id>> = buildings
            .iter()
            .map(|b| (b.thing, b.links.iter().map(|l| l.id).collect()))
            .collect();
        buildings.push(gates);
        let mut joined = BTreeSet::new();
        // The map's joins: its reads, gates last, are this list (S5).
        for (i, l) in joins {
            joined.insert(buildings[i].thing);
            let far = l.ends.iter().flatten().map(|e| e.floor);
            joined.extend(far.filter_map(|f| {
                let owner = buildings.iter().find(|b| b.floors.contains_key(&f))?;
                Some(owner.thing)
            }));
            buildings[i].join(l);
        }
        let reach = buildings
            .iter()
            .filter(|b| b.thing != ground)
            .filter_map(|b| Some((b.thing, reach(b)?)))
            .collect();
        let ends = buildings
            .iter()
            .filter(|b| b.thing != ground)
            .filter_map(|b| Some((b.thing, ground_ends(b, ground, size.radius_mm())?)))
            .collect();
        let basis = Basis {
            layout: Arc::new(SurfaceLayout {
                count: surfaces[&ground].pieces().len() as u32,
                squares: square_pieces.clone(),
            }),
            flags: Arc::new(square_flags),
            floors: Arc::new(
                surfaces
                    .iter()
                    .filter(|(id, _)| **id != ground)
                    .map(|(&id, s)| (id, Arc::new(s.clone())))
                    .collect(),
            ),
            size,
            room,
            classes: BTreeMap::new(),
            index,
            open: Arc::new(OpenCut {
                headroom,
                squares,
                meets,
                doors: gdoors,
                terrain,
                tops,
            }),
            known: Arc::new(known),
            reach: Arc::new(reach),
            ends: Arc::new(ends),
            joined: Arc::new(joined),
        };
        Ok((map, surfaces, buildings, basis, square_pieces))
    }

    /// The ground-level floor (level 0) of a building on the open ground that holds the entry point `at` (µm, the
    /// open ground's frame) for today's walking body and has an open way to the open ground (an unblocked link with an
    /// end on each), with the point in that floor's frame: where births go when the open ground round an entry holds
    /// no place (verdelis-eden's dome garden covers its entry at (0, 0), and the open ground is cut out under it). A
    /// floor above the ground and a sealed one are never taken. `None` when no such floor holds it.
    pub fn entry_floor(&self, at: Vec3) -> Option<(Id, Vec3)> {
        let holds = |node: Id, p: Vec3| {
            self.surfaces.get(&node).is_some_and(|s| {
                s.place(node, Frame { node, slot: None }, p, Quat::IDENTITY)
                    .is_ok()
            })
        };
        let ground = self.ground;
        self.buildings.iter().find_map(|b| {
            let p = crate::links::back(&b.place, at).ok()?;
            b.floors.iter().find_map(|(&node, &(level, _))| {
                let out = b.links.iter().any(|l| {
                    l.blocked.is_none()
                        && matches!(&l.ends, [Some(x), Some(y)]
                            if (x.floor == node && y.floor == ground) || (y.floor == node && x.floor == ground))
                });
                (level == 0 && out && holds(node, p)).then_some((node, p))
            })
        })
    }

    /// Sets the world's entry, where Souls are born (`at`, µm, the open ground's frame): the main ground is the part
    /// that holds it, and dry ground no walk from there reaches is sealed off ([`crate::mover::Floors::sealed`]), for
    /// each body size on its own map. Taken on dry ground: the open ground at `at`, else the floor that holds it
    /// ([`Town::entry_floor`], where births go then), else the open ground's nearest dry point to it. With none, no
    /// entry is known and no ground is sealed. Never chosen by size: a small island's dry ground in a large sea is the
    /// main ground when the entry is on it.
    pub fn set_entry(&mut self, at: Vec3) {
        let ground = self.ground;
        let dry = |node: Id, p: Vec3| self.map.spot_near(node, p, AT_EDGE).is_some();
        self.entry = if dry(ground, at) {
            Some((ground, at))
        } else if let Some((node, p)) = self.entry_floor(at).filter(|&(n, p)| dry(n, p)) {
            Some((node, p))
        } else {
            self.surfaces.get(&ground).and_then(|s| {
                crate::ground::exits::nearest_where(s.pieces(), at, &|p| dry(ground, p))
                    .map(|(_, p)| (ground, p))
            })
        };
    }

    /// Whether `at` (µm, `node`'s frame) is dry ground no walk from `from` reaches, for a body of `size`: [`Floors::sealed`]
    /// with `from` for the world's entry. The edit checker's copy of the town has no entry of its own: a creator's
    /// arrival place is judged there from the served town's ([`Town::entry`], #5006).
    ///
    /// [`Floors::sealed`]: crate::mover::Floors::sealed
    pub fn cut_off(&self, from: (Id, Vec3), node: Id, at: Vec3, size: Size) -> bool {
        self.geometry(size)
            .is_ok_and(|(m, ..)| sealed_on(m, Some(from), node, at))
    }

    /// The doorway or stair whose passage `p` (µm, `node`'s frame) lies in, as the spot tables keep walkers out of it
    /// ([`passage_named`], a walker's clearance): the thing it belongs to and the link's kind (#5254).
    pub fn passage_at(&self, node: Id, p: Vec3) -> Option<(Id, Kind)> {
        passage_named(&self.buildings, &self.passages, self.ground, node, p, None)
    }

    /// The world's entry as [`Town::set_entry`] took it, on dry ground: where the main ground is judged from. `None`:
    /// none known, and no ground is sealed.
    pub fn entry(&self) -> Option<(Id, Vec3)> {
        self.entry
    }

    /// The main ground as a start prints it: how many of the standard map's dry pieces are in the entry's part (the
    /// main ground), and how many in all. `None` when no entry is known.
    pub fn main_ground(&self) -> Option<(usize, usize)> {
        let (node, at) = self.entry?;
        let main = self.map.spot_near(node, at, AT_EDGE)?;
        let parts = self.map.parts(crate::routes::HANDS);
        let dry: Vec<u32> = (0..parts.len() as u32)
            .filter(|&q| self.map.piece(q).ground == crate::gaits::Ground::Dry)
            .collect();
        let main_part = parts[main.piece as usize];
        let held = dry
            .iter()
            .filter(|&&q| parts[q as usize] == main_part)
            .count();
        Some((held, dry.len()))
    }

    /// How far body `b`'s feet lie below what it stands on (#5916, [`BODY_SUNK`]), µm, when that is more than
    /// [`crate::ground::scene::SUNK`]: a body standing on the open ground below its height there, the terrain or the
    /// top of the ground cover or low box it stands in, however high over the terrain that top is there
    /// ([`crate::ground::scene::Terrain::top_over`]: on a slope, a top's downhill side). `None` for a
    /// body that stands on no surface of the open ground (on a floor, in a seat, afloat) or where there is no terrain.
    /// A body inside a higher box stands on no ground at all, which the never-stuck ladder walks it out of.
    pub fn sunk(&self, b: &Body) -> Option<i64> {
        if b.pose.frame.node != self.ground || !matches!(b.pose.support, Support::Surface { .. }) {
            return None;
        }
        let t = self.basis.open.tops.as_ref()?;
        let (x, z) = (b.pose.position.x, b.pose.position.z);
        // Against the highest top there however high it stands over the terrain (`height_at` reads it too since #5984).
        let h = t.height_at(x, z)?.max(t.top_over(x, z).unwrap_or(i64::MIN));
        let below = h - b.pose.position.y;
        (below > crate::ground::scene::SUNK).then_some(below)
    }

    /// `body` found again on its node's ground as it is now (its piece and triangle), where it stands, its velocity
    /// kept; refused when it stands on none (`off-ground`).
    pub fn relocate(&self, body: &Body) -> Result<Body, Refusal> {
        let node = node_of(body);
        // On the ground it stands on (#3225): a body in the water is found again on the water's surface.
        let mut b = self
            .surfaces_on(self.size_of(body.id), self.water.ground(body.id))
            .ok_or_else(|| refusal("body-class-unprepared", "no prepared geometry"))?
            .get(&node)
            .ok_or_else(|| refusal("no-surface", show(node)))?
            .place_built(
                body.id,
                body.pose.frame,
                body.pose.position,
                body.pose.orientation,
                replica::kinds::sizes::Build {
                    size: self.size_of(body.id),
                    hover_mm: match body.pose.support {
                        Support::Surface { height, .. } => height / 1000,
                        Support::Slot | Support::Volume { .. } | Support::Track | Support::None => {
                            0
                        }
                    },
                    height_mm: body.height_mm,
                    ..replica::kinds::sizes::Build::STANDARD
                },
            )?;
        b.linear = body.linear;
        Ok(b)
    }

    fn geometry(&self, size: Size) -> Result<GeometryRead<'_>, Refusal> {
        if size == Size::Standard {
            Ok((&self.map, &self.surfaces, &self.buildings, &self.link_at))
        } else {
            self.classes
                .get(&size)
                .map(|g| (&g.map, &g.surfaces, g.buildings.as_slice(), &g.link_at))
                .ok_or_else(|| refusal("body-class-unprepared", "no prepared geometry"))
        }
    }

    /// A copy of this town for a planner (K18b, #3175): built again from a frozen copy of the tree, with its own map
    /// and spot tables, and a door writer of its own (the planner never opens a door).
    pub fn copy(&self) -> Result<Town, String> {
        let d = &self.doors;
        let mut copy = Town::new(
            self.tree.frozen(),
            self.ground,
            Doors::new(d.header.clone(), d.rules.clone(), d.next),
        )?;
        copy.prepare_classes(self.classes.keys().copied())?;
        copy.body_classes.clone_from(&self.body_classes);
        copy.entry = self.entry;
        Ok(copy)
    }

    /// A copy of this town by memory copy, as it stands (#3743): the edit checker's own town, seeded at boot from the
    /// town the boot already built instead of assembled again. Its ground, classes and versions are this town's;
    /// its tree is a frozen copy and its door writer its own. No walker, line, plan or spot table is copied.
    pub fn duplicate(&self) -> Town {
        let d = &self.doors;
        Town {
            tree: self.tree.frozen(),
            classes: self.classes.clone(),
            body_classes: self.body_classes.clone(),
            ground: self.ground,
            entry: self.entry,
            map: self.map.clone(),
            surfaces: self.surfaces.clone(),
            buildings: self.buildings.clone(),
            link_at: self.link_at.clone(),
            passages: self.passages.clone(),
            doors: Doors::new(d.header.clone(), d.rules.clone(), d.next),
            turns: Some(Turns::new()),
            spots: Spots::new(),
            meter: None,
            spent: Cell::new(Spent::default()),
            lines: Vec::new(),
            scratches: vec![ClassScratch::default()],
            crossings: BTreeMap::new(),
            versions: self.versions.clone(),
            basis: self.basis.clone(),
            square_pieces: self.square_pieces.clone(),
            planned: BTreeMap::new(),
            planned_squares: BTreeMap::new(),
            stale: BTreeMap::new(),
            recut: Recut::default(),
            water: Water::default(),
        }
    }

    /// A town on `tree` and its planner's copy (K18b, #3175), with the ground assembled once (#3672): the planner
    /// gets a clone of the assembled ground instead of a second assembly. Equal to [`Town::new`] then
    /// [`Town::copy`]: assembly reads only the tree, the ground and fresh versions, all the same for both.
    pub fn with_planner(tree: Tree, ground: Id, doors: Doors) -> Result<(Town, Town), String> {
        Town::with_planner_on(tree, ground, doors, 1)
    }

    /// As [`Town::with_planner`], assembled on at most `threads` threads (a world's start-up:
    /// [`crate::ground::START_THREADS`]).
    pub fn with_planner_on(
        tree: Tree,
        ground: Id,
        doors: Doors,
        threads: usize,
    ) -> Result<(Town, Town), String> {
        let frozen = tree.frozen();
        let planner_doors = Doors::new(doors.header.clone(), doors.rules.clone(), doors.next);
        let town = Town::new_on(tree, ground, doors, threads)?;
        let (map, surfaces, buildings, basis, square_pieces) = (
            town.map.clone(),
            town.surfaces.clone(),
            town.buildings.clone(),
            town.basis.clone(),
            town.square_pieces.clone(),
        );
        let link_at = town.link_at.clone();
        let passages = town.passages.clone();
        let planner = Town {
            tree: frozen,
            classes: BTreeMap::new(),
            body_classes: BTreeMap::new(),
            ground,
            entry: None,
            map,
            surfaces,
            buildings,
            link_at,
            passages,
            doors: planner_doors,
            turns: Some(Turns::new()),
            spots: Spots::new(),
            meter: None,
            spent: Cell::new(Spent::default()),
            lines: Vec::new(),
            scratches: vec![ClassScratch::default()],
            crossings: BTreeMap::new(),
            versions: Versions::default(),
            basis,
            square_pieces,
            planned: BTreeMap::new(),
            planned_squares: BTreeMap::new(),
            stale: BTreeMap::new(),
            recut: Recut::default(),
            water: Water::default(),
        };
        Ok((town, planner))
    }

    /// As [`Town::with_planner_on`], with each body class in `sizes` prepared too ([`Town::prepare_classes`]) for a
    /// world's start (S12, 0.133): every class's ground is cut once, beside the standard one and each on at most
    /// `threads` threads, and the planner gets a copy, as it gets the standard class's. The same towns as preparing each
    /// alone, one class at a time on one thread.
    pub fn with_planner_classes_on(
        tree: Tree,
        ground: Id,
        doors: Doors,
        threads: usize,
        sizes: impl IntoIterator<Item = Size>,
    ) -> Result<(Town, Town), String> {
        let wanted: std::collections::BTreeSet<Size> =
            sizes.into_iter().filter(|&s| s != Size::Standard).collect();
        // The calling thread is checked, as [`Town::prepare_classes`] checks it: never on the clock.
        if !wanted.is_empty() {
            crate::commit::off_clock();
        }
        let (copy, versions) = (tree.frozen(), Versions::default());
        let room = crate::links::WHOLE_BODY;
        let (towns, classes) = std::thread::scope(|s| {
            let jobs: Vec<_> = wanted
                .iter()
                .map(|&size| {
                    let (copy, versions) = (&copy, &versions);
                    let job = s.spawn(move || {
                        crate::commit::off_clock();
                        Self::assemble_for(copy, ground, versions, size, threads, room)
                    });
                    (size, job)
                })
                .collect();
            let towns = Town::with_planner_on(tree, ground, doors, threads);
            let classes: Vec<_> = jobs
                .into_iter()
                .map(|(size, job)| {
                    let g = job.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
                    (size, g)
                })
                .collect();
            (towns, classes)
        });
        let (mut town, mut planner) = towns?;
        for (size, g) in classes {
            let g = Geometry::from(g?, ground);
            planner.classes.insert(size, g.clone());
            town.classes.insert(size, g);
        }
        Ok((town, planner))
    }

    /// The line from where `body` stands toward `to` on its node ([`View::search`], the planning call): the planner's
    /// (K18b, #3175), not the clock's.
    pub fn line(&mut self, body: &Body, to: Vec3) -> Result<Line, Refusal> {
        self.view_for(body.id)?.search(body, to)
    }

    /// The frame on the open ground of the building that holds the floor `node`.
    fn frame_of(&self, node: Id) -> Option<crate::ground::scene::Xform> {
        self.buildings
            .iter()
            .find(|b| b.floors.contains_key(&node))
            .map(|b| b.place)
    }

    /// What a walker's near query needs to see across nodes (#6719): the tree and which nodes are walked surfaces.
    pub fn across(&self) -> crate::host::Across<'_> {
        crate::host::Across {
            tree: &self.tree,
            surfaces: &self.surfaces,
        }
    }

    /// The town as the host's questions read it in a tick: the map shared, a route search's scratch behind a cell
    /// (what it finds is cached), the rest shared.
    pub fn view(&mut self) -> View<'_> {
        self.view_for_size(Size::Standard)
            .expect("standard geometry is always prepared")
    }
    pub fn view_for(&mut self, body: Id) -> Result<View<'_>, Refusal> {
        self.view_for_size(self.size_of(body))
    }
    pub fn view_for_size(&mut self, size: Size) -> Result<View<'_>, Refusal> {
        let split = self.split(1);
        split.shared.view_for(
            size,
            &mut split.scratches[0],
            Lines::All(split.lines),
            split.spent,
        )
    }

    /// The town split for `workers` threads asking its questions side by side (N17b, #3255): the parts every thread
    /// reads, one route search scratch each, and the walkers' lines and the costs, which the caller hands out. What
    /// the scratches found since the last split joins the map's caches first.
    pub fn split(&mut self, workers: usize) -> Split<'_> {
        self.keep_scratches();
        let workers = workers.max(1);
        if self.scratches.len() < workers {
            self.scratches.resize_with(workers, ClassScratch::default);
        }
        Split {
            shared: Shared {
                tree: &self.tree,
                classes: &self.classes,
                map: &self.map,
                surfaces: &self.surfaces,
                buildings: &self.buildings,
                link_at: &self.link_at,
                passages: &self.passages,
                turns: self.turns.as_ref(),
                meter: self.meter,
                ground: self.ground,
                entry: self.entry,
                water: &self.water,
            },
            scratches: &mut self.scratches[..workers],
            lines: &mut self.lines,
            spent: &self.spent,
        }
    }
}

/// The town split for threads ([`Town::split`]).
pub struct Split<'a> {
    pub shared: Shared<'a>,
    pub scratches: &'a mut [ClassScratch],
    /// Each walker's line of corners, by walker: a thread's view needs those of the walkers it steps.
    pub lines: &'a mut Vec<(Id, Line)>,
    pub spent: &'a Cell<Spent>,
}

/// The parts of the town every thread reads in a tick, never writes.
#[derive(Clone, Copy)]
pub struct Shared<'a> {
    pub tree: &'a Tree,
    classes: &'a BTreeMap<Size, Geometry>,
    map: &'a Map,
    surfaces: &'a BTreeMap<Id, Surface>,
    buildings: &'a [Building],
    link_at: &'a BTreeMap<Id, (usize, usize)>,
    passages: &'a Passages,
    turns: Option<&'a Turns>,
    meter: Option<fn() -> u64>,
    ground: Id,
    entry: Option<(Id, Vec3)>,
    water: &'a Water,
}

impl crate::mover::Floors for Shared<'_> {
    fn for_build(&self, build: replica::kinds::sizes::Build) -> Option<&BTreeMap<Id, Surface>> {
        if build.size == Size::Standard {
            Some(self.surfaces)
        } else {
            self.classes.get(&build.size).map(|g| &g.surfaces)
        }
    }

    fn wet(&self, node: Id, at: Vec3) -> bool {
        wet_on(self.map, node, at)
    }

    fn sealed(&self, node: Id, at: Vec3, build: replica::kinds::sizes::Build) -> bool {
        let map = if build.size == Size::Standard {
            Some(self.map)
        } else {
            self.classes.get(&build.size).map(|g| &g.map)
        };
        map.is_some_and(|m| sealed_on(m, self.entry, node, at))
    }
}
impl crate::mover::Floors for Town {
    fn for_build(&self, build: replica::kinds::sizes::Build) -> Option<&BTreeMap<Id, Surface>> {
        self.surfaces_for(build.size)
    }

    fn wet(&self, node: Id, at: Vec3) -> bool {
        wet_on(&self.map, node, at)
    }

    fn sealed(&self, node: Id, at: Vec3, build: replica::kinds::sizes::Build) -> bool {
        self.geometry(build.size)
            .is_ok_and(|(m, ..)| sealed_on(m, self.entry, node, at))
    }
}

/// Whether `at` on `node` lies on dry ground of `map` (one body size's) that no walk from the world's `entry` reaches
/// ([`Map::may_reach`]): ground sealed off from the main ground. False with no entry, with no dry ground at the entry
/// or at `at` on this map: never sealed when unknown.
fn sealed_on(map: &Map, entry: Option<(Id, Vec3)>, node: Id, at: Vec3) -> bool {
    let Some(main) = entry.and_then(|(n, p)| map.spot_near(n, p, AT_EDGE)) else {
        return false;
    };
    map.spot_near(node, at, AT_EDGE)
        .is_some_and(|s| !map.may_reach(main.piece, s.piece))
}

/// Whether `at` on `node` lies on a wet piece of the map: water or wading ground (E11d).
fn wet_on(map: &Map, node: Id, at: Vec3) -> bool {
    map.spot_for(node, at, crate::routes::WADE | crate::routes::SWIM)
        .is_some_and(|s| map.piece(s.piece).ground != crate::gaits::Ground::Dry)
}

impl<'a> Shared<'a> {
    /// A link taken in turns as the walk reads it ([`Town::read_link`]): a form's walk reads it so too (#7273).
    pub fn read_link(&self, link: Id) -> Option<Seen> {
        link_seen(self.turns, self.link_at, self.buildings, self.tree, link)
    }

    /// The town as one thread's questions read it: its own scratch, the lines of the walkers it steps, and the costs
    /// it counts.
    pub fn view<'b>(
        &self,
        scratch: &'b mut ClassScratch,
        lines: Lines<'b>,
        spent: &'b Cell<Spent>,
    ) -> View<'b>
    where
        'a: 'b,
    {
        self.view_for(Size::Standard, scratch, lines, spent)
            .expect("standard geometry")
    }
    pub fn view_for<'b>(
        &self,
        size: Size,
        scratch: &'b mut ClassScratch,
        lines: Lines<'b>,
        spent: &'b Cell<Spent>,
    ) -> Result<View<'b>, Refusal>
    where
        'a: 'b,
    {
        let (map, surfaces, buildings, link_at, passages, scratch) = if size == Size::Standard {
            (
                self.map,
                self.surfaces,
                self.buildings,
                self.link_at,
                self.passages,
                &mut scratch.standard,
            )
        } else {
            let g = self
                .classes
                .get(&size)
                .ok_or_else(|| refusal("body-class-unprepared", "no prepared geometry"))?;
            (
                &g.map,
                &g.surfaces,
                g.buildings.as_slice(),
                &g.link_at,
                &g.passages,
                scratch.other.entry(size).or_default(),
            )
        };
        Ok(View {
            tree: self.tree,
            map,
            scratch: RefCell::new(scratch),
            surfaces,
            buildings,
            link_at,
            passages,
            turns: self.turns,
            meter: self.meter,
            spent,
            lines: RefCell::new(lines),
            ground: self.ground,
            entry: self.entry,
            water: (size == Size::Standard).then_some(self.water),
        })
    }
}

/// Walkers' lines of corners as one view holds them, in walker order (N17b): all of them, or a thread's run of them
/// and the lines it found for walkers that had none (joined to the rest after the tick's skills).
pub enum Lines<'a> {
    All(&'a mut Vec<(Id, Line)>),
    Part(&'a mut [(Id, Line)], &'a mut Vec<(Id, Line)>),
}

impl Lines<'_> {
    fn get_mut(&mut self, id: Id) -> Option<&mut Line> {
        match self {
            Lines::All(v) => match v.binary_search_by_key(&id, |e| e.0) {
                Ok(i) => Some(&mut v[i].1),
                Err(_) => None,
            },
            Lines::Part(kept, new) => match kept.binary_search_by_key(&id, |e| e.0) {
                Ok(i) => Some(&mut kept[i].1),
                Err(_) => new.iter_mut().find(|e| e.0 == id).map(|e| &mut e.1),
            },
        }
    }

    fn insert(&mut self, id: Id, l: Line) {
        match self {
            Lines::All(v) => match v.binary_search_by_key(&id, |e| e.0) {
                Ok(i) => v[i].1 = l,
                Err(i) => v.insert(i, (id, l)),
            },
            Lines::Part(kept, new) => match kept.binary_search_by_key(&id, |e| e.0) {
                Ok(i) => kept[i].1 = l,
                Err(_) => match new.iter_mut().find(|e| e.0 == id) {
                    Some(e) => e.1 = l,
                    None => new.push((id, l)),
                },
            },
        }
    }

    /// Forgets `id`'s line (K18b): its next corner is asked for as a new line's. A thread's run cannot take an entry
    /// out of its kept part, so that line is left aimed at no point a walk asks for, which reads as none. So is a
    /// line whose walker was refused a stretch past an edge (#5650): the line found next reads what was refused.
    fn forget(&mut self, id: Id) {
        let nowhere = Vec3::new(i64::MIN, i64::MIN, i64::MIN);
        match self {
            Lines::All(v) => {
                if let Ok(i) = v.binary_search_by_key(&id, |e| e.0) {
                    if v[i].1.refused.is_some() {
                        // Kept for what it was refused alone: no corner of it is given ([`Town::next_corner`]).
                        v[i].1.to = nowhere;
                        v[i].1.points.clear();
                    } else {
                        v.remove(i);
                    }
                }
            }
            Lines::Part(kept, new) => {
                if let Ok(i) = kept.binary_search_by_key(&id, |e| e.0) {
                    kept[i].1.to = nowhere;
                }
                new.retain(|e| e.0 != id);
            }
        }
    }
}

/// The town as the walk skill's questions read it ([`Town::view`], [`Shared::view`]).
pub struct View<'a> {
    pub tree: &'a Tree,
    map: &'a Map,
    scratch: RefCell<&'a mut Scratch>,
    surfaces: &'a BTreeMap<Id, Surface>,
    buildings: &'a [Building],
    link_at: &'a BTreeMap<Id, (usize, usize)>,
    passages: &'a Passages,
    turns: Option<&'a Turns>,
    meter: Option<fn() -> u64>,
    spent: &'a Cell<Spent>,
    lines: RefCell<Lines<'a>>,
    ground: Id,
    entry: Option<(Id, Vec3)>,
    /// Who may wade or swim and who stands in the water (#3225); none for a class that never leaves dry ground.
    water: Option<&'a Water>,
}

/// A corner is reached within this, µm.
pub const AT_CORNER: i64 = 100_000;
/// A line's corner is aimed at this far out from its turn, µm (#3473): twice [`AT_CORNER`], so the walker, turning
/// within [`AT_CORNER`] of it for the next corner, is on the outer side of the edge it went round.
pub const ROUND: i64 = 2 * AT_CORNER;
/// A walker pushed further than this off the stretch of its line it walks is searched for again, µm.
pub const OFF_LINE: i64 = 1_000_000;
/// A straight walk to the next corner is checked once in this many of a walker's corner calls (a second at 20 ticks
/// a second); each walker's first check is staggered by its id.
pub const CHECK: u32 = 20;

/// A walker's line of corners toward `to` on `node` (#3167): where the body stood when it was searched for, then
/// the corners, x and z µm. It ends at `to` (`whole`), or where the route leaves the piece the search began on.
#[derive(Clone, Debug)]
pub struct Line {
    node: Id,
    to: Vec3,
    points: Vec<[i64; 2]>,
    /// The corner aimed at: an index into `points`, from 1.
    next: usize,
    whole: bool,
    /// Corner calls until the next straight-walk check.
    check: u32,
    /// Its straight stretch past the edge of the piece it was searched on, where it has one with another way.
    past: Option<Past>,
    /// A straight stretch past an edge its walker was refused ([`Past::stretch`]): a line that offers it again goes
    /// by the next piece's own line ([`Line::reroute`]).
    refused: Option<[[i64; 2]; 2]>,
}

/// A line's straight stretch past the edge of the piece it was searched on (#5650): from the edge to the next portal
/// the route crosses, or the goal. The route search works out no way across the next piece, so nothing says a body
/// can walk this stretch; a walker refused on it and searched for again from the first piece would be given it
/// again, and go to and fro between the edge and what stands in the way until its order ends.
#[derive(Clone, Debug)]
struct Past {
    /// The stretch's far end: an index into the line's points.
    at: usize,
    /// The stretch as the route gave it: the edge's point, then where the route aims at the next portal (#6145) or the
    /// goal, x and z mm.
    stretch: [[i64; 2]; 2],
    /// The line with the stretch replaced by the next piece's own line between its ends, its corners moved out as
    /// [`View::round`] moves them.
    by_route: Vec<[i64; 2]>,
}

/// The planner's side of a tick's corners (K18b, #3175): what it found for the last tick's asks, by walker (the leg's
/// end asked, and the line or the search's refusal), and the walkers that ask it for one in this tick (the body as it
/// stood, and the leg's end).
pub struct Plans<'a> {
    pub found: &'a Found,
    pub asked: &'a RefCell<Vec<(Body, Vec3)>>,
}

/// The planner's lines by walker: the leg's end asked, and the line or the search's refusal.
pub type Found = BTreeMap<Id, (Vec3, Result<Line, Refusal>)>;

impl Line {
    /// A line for `body` toward `to` through `points` (the first where it stands), aiming at the second. Its first
    /// check is a whole period away, plus a share of one by id, so checks spread over ticks.
    fn new(body: &Body, to: Vec3, points: Vec<[i64; 2]>, whole: bool) -> Line {
        Line {
            node: node_of(body),
            to,
            points,
            next: 1,
            whole,
            check: CHECK + (body.id.counter() % u64::from(CHECK)) as u32,
            past: None,
            refused: None,
        }
    }

    /// Takes the next piece's own line in place of its straight stretch past the edge, when that stretch is the one
    /// its walker was `refused` (#5650), and remembers the refusal, so a later line that offers the stretch is
    /// carried round it too. Whether it did.
    fn reroute(&mut self, refused: [[i64; 2]; 2]) -> bool {
        let Some(past) = self.past.take_if(|past| past.stretch == refused) else {
            return false;
        };
        self.points = past.by_route;
        self.refused = Some(refused);
        true
    }

    /// Moves on past the corners `p` has reached or gone past. Why the line no longer serves, if it does not: `p` is
    /// more than [`OFF_LINE`] off the stretch it walks ([`Why::Off`]), or it has reached the end of a line that stops
    /// short of `to` ([`Why::End`]).
    fn follow(&mut self, p: [i64; 2]) -> Option<Why> {
        loop {
            let (a, c) = (self.points[self.next - 1], self.points[self.next]);
            let past = (p[0] - c[0]) as i128 * (c[0] - a[0]) as i128
                + (p[1] - c[1]) as i128 * (c[1] - a[1]) as i128
                > 0;
            if dist2_xz(p, c) > sq(AT_CORNER) && !past {
                return (dist2_xz(p, nearest_on(p, a, c)) > sq(OFF_LINE)).then_some(Why::Off);
            }
            if self.next + 1 == self.points.len() {
                // The last corner: `to` is aimed at until the walk arrives; a piece's end is searched on from.
                return (!self.whole).then_some(Why::End);
            }
            self.next += 1;
        }
    }
}

/// Why a walker's line is searched for again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Why {
    New,
    Off,
    End,
    Blocked,
}

/// A unit length for directions (x and z), in millionths.
const UNIT: i128 = 1_000_000;

/// The way out from the turn at `c` on the line `a`-`c`-`n` (x and z, [`UNIT`] long): away from the inside of the
/// turn, where the edge it goes round lies. `None` where the line goes on straight or doubles back.
fn outward(a: [i64; 2], c: [i64; 2], n: [i64; 2]) -> Option<[i128; 2]> {
    let unit = |v: [i128; 2]| {
        let l = (v[0] * v[0] + v[1] * v[1]).isqrt();
        (l > 0).then(|| [v[0] * UNIT / l, v[1] * UNIT / l])
    };
    let i = unit([i128::from(c[0] - a[0]), i128::from(c[1] - a[1])])?;
    let o = unit([i128::from(n[0] - c[0]), i128::from(n[1] - c[1])])?;
    let v = [i[0] - o[0], i[1] - o[1]];
    // Under a thousandth of a radian of turn, or a full turn back: no side to move out to.
    let (l2, tiny) = (v[0] * v[0] + v[1] * v[1], (UNIT / 1_000).pow(2));
    if l2 < tiny || l2 > 4 * UNIT * UNIT - tiny {
        return None;
    }
    unit(v)
}

fn sq(v: i64) -> i128 {
    i128::from(v) * i128::from(v)
}

fn dist2_xz(a: [i64; 2], b: [i64; 2]) -> i128 {
    sq(a[0] - b[0]) + sq(a[1] - b[1])
}

/// The point of the segment `a`-`c` nearest `p` (x and z).
fn nearest_on(p: [i64; 2], a: [i64; 2], c: [i64; 2]) -> [i64; 2] {
    let e = [i128::from(c[0] - a[0]), i128::from(c[1] - a[1])];
    let l2 = e[0] * e[0] + e[1] * e[1];
    if l2 == 0 {
        return a;
    }
    let t = (i128::from(p[0] - a[0]) * e[0] + i128::from(p[1] - a[1]) * e[1]).clamp(0, l2);
    [a[0] + (e[0] * t / l2) as i64, a[1] + (e[1] * t / l2) as i64]
}

fn walk(v: [i64; 2]) -> ControllerInput {
    ControllerInput {
        velocity: Vec3::new(v[0], 0, v[1]),
        mode: Mode::Surface,
    }
}

fn dist2(a: Vec3, b: Vec3) -> i128 {
    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
    d(a.x, b.x) + d(a.y, b.y) + d(a.z, b.z)
}

/// [`in_passage_but`]'s index of a town's buildings (S7, 0.133): each building's box on the open ground
/// ([`ground_boxes`]), and for each node the links with an end on it (building, link), in the buildings' and links'
/// order. A link with no end on a node is in no passage there, so testing only these gives the same answer as testing
/// every link; it is made with the buildings and kept with them, not made again for each question.
#[derive(Clone, Default)]
pub struct Passages {
    boxes: Vec<Option<[i64; 4]>>,
    on: BTreeMap<Id, Vec<(u32, u32)>>,
}

/// [`Passages`] of `buildings` on the open ground `ground`.
pub fn passages_of(buildings: &[Building], ground: Id) -> Passages {
    let mut on: BTreeMap<Id, Vec<(u32, u32)>> = BTreeMap::new();
    for (bi, b) in buildings.iter().enumerate() {
        for (li, l) in b.links.iter().enumerate() {
            let mut nodes: Vec<Id> = l.ends.iter().flatten().map(|e| e.floor).collect();
            nodes.dedup();
            nodes.sort();
            nodes.dedup();
            for n in nodes {
                on.entry(n).or_default().push((bi as u32, li as u32));
            }
        }
    }
    Passages {
        boxes: ground_boxes(buildings, ground),
        on,
    }
}

/// Each building's reach on the open ground for [`in_passage`] (C8, #3396): the box (x min, z min, x max, z max, µm)
/// round every link end and placed line point it tests there, each widened by the most it is tested within; `None`
/// when no link has an end on the ground. A point outside the box is in none of its passages, so skipping the building
/// gives the same answer without placing its lines (a spot table on Eden tested 651 doors at each of its places).
pub fn ground_boxes(buildings: &[Building], ground: Id) -> Vec<Option<[i64; 4]>> {
    let grow = |bx: Option<[i64; 4]>, p: Vec3, m: i64| {
        let r = [p.x - m, p.z - m, p.x + m, p.z + m];
        Some(bx.map_or(r, |o| {
            [
                o[0].min(r[0]),
                o[1].min(r[1]),
                o[2].max(r[2]),
                o[3].max(r[3]),
            ]
        }))
    };
    let boxes = buildings.iter().map(|b| {
        let mut bx = None;
        for l in &b.links {
            let ends: Vec<_> = l
                .ends
                .iter()
                .flatten()
                .filter(|e| e.floor == ground)
                .collect();
            if ends.is_empty() {
                continue;
            }
            let m = CLEAR.max(l.width / 2 + CLEAR / 2);
            let line = l.line.iter().map(|s| b.place.point(*s).unwrap_or(*s));
            for p in ends.iter().flat_map(|e| [e.a, e.b]).chain(line) {
                bx = grow(bx, p, m);
            }
        }
        bx
    });
    boxes.collect()
}

/// Whether `p` (µm, the frame of `node`) lies in a doorway or on a stair: within [`CLEAR`] of the end on `node` of a
/// link, or within half the link's width and half [`CLEAR`] of its line. On the open ground a building outside its
/// box in `boxes` ([`ground_boxes`]) is skipped; with no boxes, every building is tested.
///
/// Two limits (#4072): on a building's own floor, a flight's line counts only where it lies from a step below `p`'s
/// height to a body's height above it ([`level_part`]), so a landing over a stair's foot is no stair (the open
/// ground's plan has no heights, so there the whole line counts). And a step's or a doorway's width lies along its
/// edge, which its ends hold: a step's line counts only within half [`CLEAR`], so a porch front 9 m wide is no doorway
/// 4.85 m deep through the wall behind it; a doorway's, between its ends, within half its widest end and half
/// [`CLEAR`], and past them within half [`CLEAR`], so a market pavilion's open side 11.6 m wide is no doorway 6 m deep
/// into the pavilion (#5003's Eden audit). A flight's width lies across its line, so a flight's line counts to its
/// sides.
pub fn in_passage(
    buildings: &[Building],
    boxes: &[Option<[i64; 4]>],
    ground: Id,
    node: Id,
    p: Vec3,
) -> bool {
    in_passage_but(buildings, boxes, ground, node, p, None)
}

/// [`in_passage`], with the doorway of thing `door`'s own link not counted (#3688): a body acting on a door may stand
/// in that door's own doorway, as no place out of it may be within an arm of the door's panel.
pub fn in_passage_but(
    buildings: &[Building],
    boxes: &[Option<[i64; 4]>],
    ground: Id,
    node: Id,
    p: Vec3,
    door: Option<Id>,
) -> bool {
    buildings.iter().enumerate().any(|(i, b)| {
        if node == ground
            && let Some(bx) = boxes.get(i)
            && bx.is_none_or(|r| p.x < r[0] || p.z < r[1] || p.x > r[2] || p.z > r[3])
        {
            return false;
        }
        b.links
            .iter()
            .any(|l| link_passage(b, l, ground, node, p, door, false, CLEARS) != Lies::Clear)
    })
}

/// [`in_passage_but`] through a town's [`Passages`] (S7): only the links with an end on `node`, the same answer.
pub fn in_passage_indexed(
    buildings: &[Building],
    passages: &Passages,
    ground: Id,
    node: Id,
    p: Vec3,
    door: Option<Id>,
) -> bool {
    passage_indexed(buildings, passages, ground, node, p, door, false) != Lies::Clear
}

/// Whether `p` (µm, `node`'s frame), in a passage ([`in_passage_but`]), lies only at a doorway's mouth: within
/// [`CLEAR`] of a doorway's end on `node`, on the room's side of that end (not between its ends), off every link's
/// line and off every end but a doorway's (#5003's Eden audit). A cottage kitchen whose table, chairs and counter leave floor
/// only by its doorway has every place there; a body walking to act at a thing for a moment may stand there when it
/// reaches no place clear of every passage ([`crate::spots::within`]). The spot tables never give one.
pub fn in_mouth_indexed(
    buildings: &[Building],
    passages: &Passages,
    ground: Id,
    node: Id,
    p: Vec3,
    door: Option<Id>,
) -> bool {
    passage_indexed(buildings, passages, ground, node, p, door, true) == Lies::Mouth
}

/// How `p` lies in the passages of the links with an end on `node` ([`in_passage_indexed`]): the most of any link's
/// ([`link_passage`]); with `mouths` false, a mouth is not told from the rest.
fn passage_indexed(
    buildings: &[Building],
    passages: &Passages,
    ground: Id,
    node: Id,
    p: Vec3,
    door: Option<Id>,
    mouths: bool,
) -> Lies {
    let mut most = Lies::Clear;
    for &(bi, li) in passages.on.get(&node).map_or(&[][..], |v| &v[..]) {
        let i = bi as usize;
        if node == ground
            && let Some(bx) = passages.boxes.get(i)
            && bx.is_none_or(|r| p.x < r[0] || p.z < r[1] || p.x > r[2] || p.z > r[3])
        {
            continue;
        }
        let b = &buildings[i];
        most = most.max(link_passage(
            b,
            &b.links[li as usize],
            ground,
            node,
            p,
            door,
            mouths,
            CLEARS,
        ));
        if most == Lies::In {
            break;
        }
    }
    most
}

/// The passage's clearances [`in_passage_but`] tests (µm): [`CLEAR`] round a link's end on a floor, and half
/// [`CLEAR`] past its width along its line.
const CLEARS: (i64, i64) = (CLEAR, CLEAR / 2);

/// The first link of `buildings` with an end on `node` whose passage `p` lies in, read with a walker's clearance
/// ([`CLEARS`]: [`CLEAR`] round its ends, half [`CLEAR`] past its width along its line, #5254; A3): the thing it
/// belongs to and the link's kind. It is the passage [`in_passage_indexed`] finds.
pub fn passage_named(
    buildings: &[Building],
    passages: &Passages,
    ground: Id,
    node: Id,
    p: Vec3,
    door: Option<Id>,
) -> Option<(Id, Kind)> {
    for &(bi, li) in passages.on.get(&node).map_or(&[][..], |v| &v[..]) {
        let i = bi as usize;
        if node == ground
            && let Some(bx) = passages.boxes.get(i)
            && bx.is_none_or(|r| p.x < r[0] || p.z < r[1] || p.x > r[2] || p.z > r[3])
        {
            continue;
        }
        let b = &buildings[i];
        let l = &b.links[li as usize];
        if link_passage(b, l, ground, node, p, door, false, CLEARS) != Lies::Clear {
            return Some((b.thing, l.kind));
        }
    }
    None
}

/// How a point lies in one link's passage ([`link_passage`]): clear of it, only at its mouth (a doorway's, on the
/// room's side of its end, [`in_mouth_indexed`]), or in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Lies {
    Clear,
    Mouth,
    In,
}

/// How `p` lies in link `l`'s doorway or on its flight ([`in_passage_but`]'s test of one link of `b`). With `mouths`
/// false, a point at a doorway's mouth is told [`Lies::In`] without reading its line. `(end, band)` is how far round
/// its ends and past its width along its line it reaches, µm: [`CLEARS`] for a walker's passage (#5254).
#[allow(clippy::too_many_arguments)]
fn link_passage(
    b: &Building,
    l: &crate::links::Link,
    ground: Id,
    node: Id,
    p: Vec3,
    door: Option<Id>,
    mouths: bool,
    (end, band): (i64, i64),
) -> Lies {
    if door.is_some() && l.door == door {
        return Lies::Clear;
    }
    // A step between two surfaces of one floor (a humped deck's quads, a few centimetres apart) is ground a body walks
    // and stands on, no doorway or stair (#1960).
    if l.kind == Kind::Step && l.nodes[0] == l.nodes[1] {
        return Lies::Clear;
    }
    // So is a step between two things' floors, neither the open ground (racks T9): the seam where two deck sheets meet,
    // a boat beside a pier.
    if l.kind == Kind::Step && !l.nodes.contains(&ground) {
        return Lies::Clear;
    }
    // And a ladder's top on a floor its own thing holds (racks T6: a frame's standing place) is where one stands.
    if l.kind == Kind::Ladder && node != ground && b.floors.contains_key(&node) {
        return Lies::Clear;
    }
    let doorway = l.kind == Kind::Doorway;
    let ends = l.ends.iter().flatten().filter(|e| e.floor == node);
    let (mut on, mut at_end) = (false, false);
    for e in ends {
        on = true;
        if to_segment(p, e.a, e.b) < end {
            if !(mouths && doorway) {
                return Lies::In;
            }
            at_end = true;
        }
    }
    // The line is in the building's frame: read on the open ground or on the building's own floors (not on another
    // thing's floor a step or a flight lands on).
    let read = on && (node == ground || b.floors.contains_key(&node));
    let framed = |s: Vec3| {
        if node == ground {
            b.place.point(s).unwrap_or(s)
        } else {
            s
        }
    };
    let flight = matches!(l.kind, Kind::Stairs | Kind::Ramp | Kind::Ladder);
    // Whether `p` lies between a doorway's ends: along its line from its first point to its last, past neither.
    let between = doorway
        && read
        && match (l.line.first(), l.line.last()) {
            (Some(&a), Some(&c)) => {
                let (a, c) = (framed(a), framed(c));
                let (ex, ez) = (i128::from(c.x - a.x), i128::from(c.z - a.z));
                let t = i128::from(p.x - a.x) * ex + i128::from(p.z - a.z) * ez;
                t > 0 && t < ex * ex + ez * ez
            }
            _ => false,
        };
    // Between a doorway's ends its band is as wide as they are (the passage where it meets each floor), and half CLEAR;
    // past them only half CLEAR, so an opening's width is no disc round its ends.
    let reach = match l.kind {
        Kind::Step => band,
        Kind::Doorway if between => {
            let held = l.ends.iter().flatten().map(|e| flat(e.a, e.b) / 2).max();
            held.unwrap_or(0) + band
        }
        Kind::Doorway => band,
        _ => l.width / 2 + band,
    };
    let on_line = read
        && l.line.windows(2).any(|s| {
            let (a, c) = (framed(s[0]), framed(s[1]));
            if flight && node != ground {
                level_part(a, c, p.y).is_some_and(|(a, c)| to_segment(p, a, c) < reach)
            } else {
                to_segment(p, a, c) < reach
            }
        });
    if on_line {
        return Lies::In;
    }
    if !at_end {
        return Lies::Clear;
    }
    // At a doorway's end, off its band: its mouth unless it lies between its ends, in the doorway itself.
    if between { Lies::In } else { Lies::Mouth }
}

/// The part of a flight's line segment `a`–`c` (µm) a body standing at height `y` meets ([`in_passage_but`]): from a
/// step ([`crate::ground::STEP`]) below `y`, its foot, to the body's height ([`crate::ground::BODY_HIGH`]) above; `None`
/// when no part does. A flight lower than a step under `y` runs beneath that floor.
pub fn level_part(a: Vec3, c: Vec3, y: i64) -> Option<(Vec3, Vec3)> {
    let (under, over) = (crate::ground::STEP * 1000, crate::ground::BODY_HIGH * 1000);
    let (a, c) = if a.y <= c.y { (a, c) } else { (c, a) };
    let rise = i128::from(c.y - a.y);
    if rise == 0 {
        return (a.y >= y - under && a.y <= y + over).then_some((a, c));
    }
    // Along the segment from `a` (0) to `c` (`rise`), as heights above `a`.
    let lo = i128::from(y - under - a.y).max(0);
    let hi = i128::from(y + over - a.y).min(rise);
    if lo > hi {
        return None;
    }
    let at = |t: i128| {
        let f = |u: i64, v: i64| u + (i128::from(v - u) * t / rise) as i64;
        Vec3::new(f(a.x, c.x), f(a.y, c.y), f(a.z, c.z))
    };
    Some((at(lo), at(hi)))
}

/// The town as the spot tables read it (N9): N5's map for walkable ground and routes, N6's surfaces for a straight
/// walk, N4's links for doorways and stairs.
struct Grounds<'a> {
    tree: &'a Tree,
    map: MapRef<'a>,
    surfaces: &'a BTreeMap<Id, Surface>,
    buildings: &'a [Building],
    ground: Id,
    /// The buildings' [`Passages`], kept with them.
    passages: &'a Passages,
    /// A door whose own doorway is not a passage here ([`in_passage_but`]).
    door: Option<Id>,
    /// Whether a place at a doorway's mouth may be told ([`Ground::mouth`]); off, a form's walk tries only places clear
    /// of every passage (the planner's first passes, [`View::stand_near_shape`]).
    mouths: bool,
}

/// N5's map as the spot tables search it: the town's own (its searches keep their caches), or a view's shared map
/// searched with the view's own scratch (N17b, #3255; C15's [`View::stand_near`]).
enum MapRef<'a> {
    Own(&'a mut Map),
    Shared(&'a Map, &'a mut Scratch),
}

impl MapRef<'_> {
    fn get(&self) -> &Map {
        match self {
            MapRef::Own(m) => m,
            MapRef::Shared(m, _) => m,
        }
    }

    fn route(&mut self, tree: &Tree, from: Spot, to: Spot, has: Mask) -> Result<Route, Refusal> {
        match self {
            MapRef::Own(m) => m.route(tree, from, to, has),
            MapRef::Shared(m, sc) => m.route_in(sc, tree, from, to, has),
        }
    }

    fn walked(&mut self, r: &Route, from: Spot, to: Spot) -> u64 {
        match self {
            MapRef::Own(m) => m.walked(r, from, to),
            MapRef::Shared(m, sc) => m.walked_in(sc, r, from, to),
        }
    }
}

struct ClassGrounds<'a>(BTreeMap<Size, Grounds<'a>>);
impl ClassGround for ClassGrounds<'_> {
    fn stand(&self, size: Size, node: Id, p: Vec3) -> Option<(Vec3, Vec3)> {
        self.0.get(&size)?.stand(node, p)
    }
    fn passage(&self, size: Size, node: Id, p: Vec3) -> bool {
        self.0.get(&size).is_none_or(|g| g.passage(node, p))
    }
    fn in_passage_itself(&self, size: Size, node: Id, p: Vec3) -> bool {
        self.0
            .get(&size)
            .is_none_or(|g| g.passage_within(node, p, size))
    }
    fn walk(&mut self, size: Size, an: Id, a: Vec3, bn: Id, b: Vec3) -> Option<i64> {
        self.0.get_mut(&size)?.walk(an, a, bn, b)
    }
    fn may_reach(&self, size: Size, an: Id, a: Vec3, bn: Id, b: Vec3) -> bool {
        self.0.get(&size).is_none_or(|g| g.may_reach(an, a, bn, b))
    }
    fn overflow_at(&self, size: Size, node: Id, p: Vec3) -> Vec<(Id, Vec3)> {
        self.0
            .get(&size)
            .map(|g| g.overflow_at(node, p))
            .unwrap_or_default()
    }
    fn start(&self, size: Size, node: Id, p: Vec3) -> Option<(Vec3, Vec3)> {
        self.0.get(&size)?.start(node, p)
    }
}

impl Grounds<'_> {
    /// Whether a body of class `size` standing at `p` (µm, `node`'s frame) would be in a doorway or on a stair: within
    /// [`CLEAR`] of a link's end or of its width along its line, as a walker is kept (A3: no standing place narrows a
    /// doorway or a stair for others; #5254).
    fn passage_within(&self, node: Id, p: Vec3, _size: Size) -> bool {
        passage_named(
            self.buildings,
            self.passages,
            self.ground,
            node,
            p,
            self.door,
        )
        .is_some()
    }
}

impl Ground for Grounds<'_> {
    fn stand(&self, node: Id, p: Vec3) -> Option<(Vec3, Vec3)> {
        let s = self.map.get().spot(node, p)?;
        let w = self.map.get().world(s.piece, s.at);
        let um = |v: [i64; 3]| Vec3::new(v[0] * 1000, v[1] * 1000, v[2] * 1000);
        Some((um(s.at), um(w)))
    }

    /// Where it stands, else the nearest point of the ground within [`AT_EDGE`] of it: the walk's own start
    /// (`plan_on`, `View::search`), so a spot ask leaves from where the walk will (0.137 trial: a body pressed on a
    /// stump's edge, its centre a hair off the ground, was refused every target though its walk left from there).
    fn start(&self, node: Id, p: Vec3) -> Option<(Vec3, Vec3)> {
        self.stand(node, p).or_else(|| {
            let m = self.map.get();
            let s = m.spot_near(node, p, AT_EDGE)?;
            let w = m.world(s.piece, s.at);
            let um = |v: [i64; 3]| Vec3::new(v[0] * 1000, v[1] * 1000, v[2] * 1000);
            Some((um(s.at), um(w)))
        })
    }

    fn passage(&self, node: Id, p: Vec3) -> bool {
        in_passage_indexed(
            self.buildings,
            self.passages,
            self.ground,
            node,
            p,
            self.door,
        )
    }

    fn in_passage_itself(&self, node: Id, p: Vec3) -> bool {
        self.passage_within(node, p, Size::Standard)
    }

    fn mouth(&self, node: Id, p: Vec3) -> bool {
        self.mouths
            && in_mouth_indexed(
                self.buildings,
                self.passages,
                self.ground,
                node,
                p,
                self.door,
            )
    }

    fn walk(&mut self, an: Id, a: Vec3, bn: Id, b: Vec3) -> Option<i64> {
        // A straight walk on the surface (N6's walk, as the next corner is found), else N5's route.
        if an == bn
            && let Some(s) = self.surfaces.get(&an)
            && let Ok(mut body) = s.place(
                an,
                Frame {
                    node: an,
                    slot: None,
                },
                a,
                Quat::IDENTITY,
            )
            && s.step(&mut body, walk([b.x - a.x, b.z - a.z]), 1_000_000, 0)
                .is_ok()
            && [body.pose.position.x, body.pose.position.z] == [b.x, b.z]
        {
            return Some(flat(a, b));
        }
        let from = self.map.get().spot_near(an, a, AT_EDGE)?;
        let to = self.map.get().spot_near(bn, b, AT_EDGE)?;
        // Pieces no portal or link joins: no route, decided without a search (a failed search walks the whole part
        // it starts in, twice; #4072).
        if !self.map.get().may_reach(from.piece, to.piece) {
            return None;
        }
        // A place up a ladder is a place (racks T6: a frame's standing place): the walk there is the body's, which
        // still needs the climb.
        let r = self.map.route(self.tree, from, to, HANDS | CLIMB).ok()?;
        // As a body could walk it, not by the coarse search's middles of the squares' edges (#5012's short walk).
        Some(self.map.walked(&r, from, to) as i64 * 1000)
    }

    fn may_reach(&self, an: Id, a: Vec3, bn: Id, b: Vec3) -> bool {
        let m = self.map.get();
        match (m.spot_near(an, a, AT_EDGE), m.spot_near(bn, b, AT_EDGE)) {
            (Some(from), Some(to)) => m.may_reach(from.piece, to.piece),
            _ => true,
        }
    }

    /// A crowded target overflows onto the open ground round its point, never into a room: on the open ground as it
    /// is, and from a floor (a bandstand's, a room's) its point taken into the ground's frame by its node's own pieces
    /// (A2-5). The routes carry no rule for who may enter a room, so a floor's own ground is not used.
    fn overflow_at(&self, node: Id, p: Vec3) -> Vec<(Id, Vec3)> {
        if node == self.ground {
            return vec![(node, p)];
        }
        let m = self.map.get();
        let Some(s) = m.spot_near(node, p, OVERFLOW_FIND) else {
            return Vec::new();
        };
        let w = m.world(s.piece, [p.x / 1000, p.y / 1000, p.z / 1000]);
        vec![(
            self.ground,
            Vec3::new(w[0] * 1000, w[1] * 1000, w[2] * 1000),
        )]
    }
}

/// How far from a thing's target its own walkable ground may lie, mm, for its overflow onto the open ground (A2-5).
const OVERFLOW_FIND: i64 = 20_000;

impl World for Town {
    fn spots(&mut self, marks: &[Mark], at: Micros) -> Result<(), Refusal> {
        let asks = marks
            .iter()
            .filter_map(|m| {
                m.spot.map(|(target, order)| {
                    (
                        Ask {
                            who: m.who,
                            order,
                            node: m.node,
                            from: m.at,
                            target,
                            carried: m.carried || m.crossing.is_some(),
                        },
                        self.size_of(m.who),
                    )
                })
            })
            .collect::<Vec<_>>();
        if asks
            .iter()
            .any(|(_, size)| self.surfaces_for(*size).is_none())
        {
            return Err(refusal("body-class-unprepared", "standing spot geometry"));
        }
        // The bodies at rest that ask for no place (#5617): no place near one is granted. A body on its way somewhere
        // (a walk to a thing, walked out by the world) is not at rest, nor is a crew's member, which the world moves with
        // its load or keeps at its grip (#5605). Their ground is read only when an ask is answered.
        let others = marks
            .iter()
            .filter(|m| {
                m.rests && !m.crew && m.spot.is_none() && !m.carried && m.crossing.is_none()
            })
            .map(|m| (m.who, m.node, m.at, self.size_of(m.who)))
            .filter(|(_, _, _, size)| self.surfaces_for(*size).is_some())
            .collect::<Vec<_>>();
        // A crew's member at rest holding a claim, where it stands (#6940): the world never steps it aside, so it keeps
        // the walk's room from the places of walkers in no crew. One carried or crossing stands nowhere yet.
        let holding = marks
            .iter()
            .filter(|m| m.holds && !m.carried && m.crossing.is_none())
            .map(|m| (m.who, m.node, m.at, self.size_of(m.who)))
            .filter(|(_, _, _, size)| self.surfaces_for(*size).is_some())
            .collect::<Vec<_>>();
        let Town {
            spots,
            map,
            tree,
            buildings,
            ground,
            surfaces,
            classes,
            passages,
            ..
        } = self;
        let mut gs = BTreeMap::new();
        gs.insert(
            Size::Standard,
            Grounds {
                tree,
                map: MapRef::Own(map),
                surfaces,
                buildings,
                ground: *ground,
                passages,
                door: None,
                mouths: false,
            },
        );
        for (&size, g) in classes {
            gs.insert(
                size,
                Grounds {
                    tree,
                    map: MapRef::Own(&mut g.map),
                    surfaces: &g.surfaces,
                    buildings: &g.buildings,
                    ground: *ground,
                    passages: &g.passages,
                    door: None,
                    mouths: false,
                },
            );
        }
        spots.crews = marks.iter().filter(|m| m.crew).map(|m| m.who).collect();
        spots.holding = holding;
        spots.places_of = marks
            .iter()
            .filter_map(|m| Some((m.who, m.place_of?)))
            .collect();
        spots.place_partners = marks
            .iter()
            .filter_map(|m| Some((m.who, m.place_partner?)))
            .collect();
        spots.write_sized(&mut ClassGrounds(gs), &asks, &others, at)
    }

    fn spot(&self, who: Id, target: &Target) -> Option<Result<Granted, &'static str>> {
        self.spots.granted(who, target)
    }

    fn revoked(&mut self) -> Vec<Id> {
        self.spots.revoked()
    }

    fn turns(&mut self, marks: &[Mark], at: Micros) -> Result<(), Refusal> {
        let Town {
            turns,
            buildings,
            crossings,
            link_at,
            ..
        } = self;
        // A crossing ends when the controller no longer carries the body.
        let carried: BTreeSet<Id> = marks
            .iter()
            .filter(|m| m.crossing.is_some())
            .map(|m| m.who)
            .collect();
        crossings.retain(|who, _| carried.contains(who));
        let Some(turns) = turns.as_mut() else {
            return Ok(());
        };
        // The links waited for, crossed, or with a state already.
        let mut ids: BTreeSet<Id> = marks
            .iter()
            .flat_map(|m| [m.waiting.map(|w| w.0), m.crossing])
            .flatten()
            .collect();
        ids.extend(turns.owners.values().flat_map(|m| m.keys().copied()));
        let mut refused = None;
        for id in ids {
            let Some(l) = find_link(link_at, buildings, id) else {
                continue;
            };
            // A wide link is taken in turns while anyone waits for it or is inside it (A2-4; #6719: its line is one
            // track whatever its width, so a walker coming to its other end waits its turn outside the mouth, not on
            // the spot the one inside lands on, nor walks onto the line toward it).
            if !narrow(l) {
                let busy = marks
                    .iter()
                    .any(|m| m.waiting.map(|w| w.0) == Some(id) || m.crossing == Some(id));
                if !busy {
                    if turns.wide_in_turns.remove(&id) {
                        turns.forget(l);
                    }
                    continue;
                }
                turns.wide_in_turns.insert(id);
            }
            let mut f = Facts::default();
            for m in marks {
                if let Some((w, gap)) = m.waiting
                    && w == id
                    && let Some(k) = (0..2)
                        .filter(|&k| l.ends[k].is_some_and(|e| e.floor == m.node))
                        .min_by_key(|&k| l.ends[k].map_or(i128::MAX, |e| dist2(m.at, e.middle())))
                {
                    f.waiting[k].push((gap, m.who));
                }
                if m.crossing == Some(id)
                    && let Some(c) = crossings.get(&m.who)
                {
                    f.inside
                        .push((c.from, dist2(c.start, m.at).isqrt() as i64, m.who));
                }
            }
            // A body staying by its own order counts only where a crossing could not land beside it (#6263): within
            // LANDING_ROOM of the end's middle, the link too narrow for another spot: the narrower of its two ends'
            // half spans, as the spots a landing may take instead are kept (`end_room`). Else none is let in that the
            // landing then holds.
            let landing = i128::from(LANDING_ROOM) * i128::from(LANDING_ROOM);
            let narrow_end = l
                .ends
                .iter()
                .map(|e| e.as_ref().map_or(0, |e| flat2(e.a, e.b).isqrt() as i64 / 2))
                .min()
                .is_some_and(|h| h < LANDING_ROOM);
            for (k, e) in l.ends.iter().enumerate() {
                f.room[k] = e.is_some_and(|e| {
                    !marks.iter().any(|m| {
                        let d = dist2(m.at, e.middle());
                        m.node == e.floor
                            && m.crossing.is_none()
                            && m.waiting.map(|w| w.0) != Some(id)
                            && if m.staying {
                                narrow_end && d < landing
                            } else {
                                d < i128::from(ROOM) * i128::from(ROOM)
                            }
                    })
                });
            }
            // One link's refusal does not stop the others' writes; the first is returned once all are written.
            if let Err(r) = turns.write(l.owner, l, &f, at) {
                refused.get_or_insert(r);
            }
        }
        refused.map_or(Ok(()), Err)
    }

    fn plan(&mut self, body: &Body, node: Id, goal: Vec3) -> Result<Vec<Leg>, Refusal> {
        self.plan_with_metrics(body, node, goal)
            .map(|(legs, _)| legs)
    }
}

/// Metrics of the actual N5 route, kept beside its legs for a gateway act's deadline (C29). Neither straight
/// distance nor the legs alone include the route's obstacle corners and crossing frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteMetrics {
    pub length_mm: u64,
    pub links: usize,
    /// Its length as a body walks it ([`crate::routes::Map::walked`]: each crossing where the straight way on meets
    /// it, never more than `length_mm`), mm: what a walk's expected time is measured by (#6621).
    pub walked_mm: u64,
}

impl Town {
    /// The existing route search, with its metrics retained. Called by the planner, never by the clock.
    pub fn plan_with_metrics(
        &mut self,
        body: &Body,
        node: Id,
        goal: Vec3,
    ) -> Result<(Vec<Leg>, RouteMetrics), Refusal> {
        let size = self.size_of(body.id);
        if node == self.ground
            && node_of(body) == node
            && let Some(surface) = self.surfaces_for(size).and_then(|s| s.get(&node))
        {
            surface.check_headroom(body, goal)?;
        }
        let (has, wet) = if size == Size::Standard {
            (self.water.has(body.id), self.water.here(&self.map, body))
        } else {
            (super::water::WALKER, None)
        };
        let (map, link_at, buildings) = if size == Size::Standard {
            (&mut self.map, &self.link_at, self.buildings.as_slice())
        } else {
            let g = self
                .classes
                .get_mut(&size)
                .ok_or_else(|| refusal("body-class-unprepared", "no prepared geometry"))?;
            (&mut g.map, &g.link_at, g.buildings.as_slice())
        };
        let (legs, ground, squares, metrics) = plan_on(
            &mut MapRef::Own(map),
            &self.tree,
            link_at,
            buildings,
            self.ground,
            (has, wet),
            body,
            node,
            goal,
        )?;
        self.planned.insert(body.id, ground);
        self.planned_squares.insert(body.id, squares);
        Ok((legs, metrics))
    }
}

/// A walk's name when no route reaches a top too high to step up onto (#5906).
pub const TOP_TOO_HIGH: &str = "walk.top-too-high";

/// The world's name for a body whose feet lie below what it stands on (#5916, [`Town::sunk`]): an invariant broken,
/// counted per world in its health (`sunk`), never repaired by moving the body.
pub const BODY_SUNK: &str = "walk.body-sunk";

/// A route refused `no-route` to spot `to` (on the map `map` of the open ground `open`) is refused
/// [`TOP_TOO_HIGH`] instead when `to` lies on a floor no link leads onto from anywhere else whose top there is more
/// than two steps ([`crate::ground::STEP`]) above the open ground under it: a stair, a ramp or a ladder reaches such a
/// top, never a step up (N3 gives a tread only up to two steps).
fn too_high(map: &Map, tree: &Tree, open: Id, to: Spot, e: Refusal) -> Refusal {
    if e.name != "no-route" {
        return e;
    }
    let node = map.patch_of(to.piece).node;
    if node == open || map.ways_off(node) {
        return e;
    }
    let w = map.world(to.piece, to.at);
    let (x, y, z) = (w[0] * 1000, w[1] * 1000, w[2] * 1000);
    let r = 2_000_000;
    let t = crate::ground::scene::Terrain::within(tree, open, [x - r, z - r, x + r, z + r])
        .ok()
        .flatten();
    let over = y - crate::ground::scene::Terrain::ground(t.as_ref(), x, z, y);
    let most = 2 * crate::ground::STEP * 1000;
    if over <= most {
        return e;
    }
    refusal(
        TOP_TOO_HIGH,
        format!(
            "the top of {} is {} mm over the ground there, more than a step up ({} mm), and no stair, ramp or \
             ladder leads onto it; next: walk to the ground beside it",
            show(node),
            over / 1000,
            most / 1000
        ),
    )
}

/// The ground a route crosses, each node with its version then (G3).
type Crossed = Vec<(Id, u64)>;
/// The open ground's squares a route crosses, in order (N17b).
type Squares = Vec<(i32, i32)>;

/// The legs from where `body` stands to `goal` (µm, `node`'s frame) over `map`, the ground the route crosses with its
/// versions, and the open ground's squares it crosses (N17b): [`Town::plan`]'s, shared with [`View::plan`].
#[allow(clippy::too_many_arguments)]
fn plan_on(
    map: &mut MapRef,
    tree: &Tree,
    link_at: &BTreeMap<Id, (usize, usize)>,
    buildings: &[Building],
    open: Id,
    (has, wet): (Mask, Option<Spot>),
    body: &Body,
    node: Id,
    goal: Vec3,
) -> Result<(Vec<Leg>, Crossed, Squares, RouteMetrics), Refusal> {
    let here = node_of(body);
    // A body in the water starts from its own wet piece (#3225).
    let from = wet
        .or_else(|| map.get().spot_near(here, body.pose.position, AT_EDGE))
        .ok_or_else(|| refusal("off-ground", show(here)))?;
    let to = map
        .get()
        .spot_for(node, goal, has)
        .ok_or_else(|| refusal("destination-gone", show(node)))?;
    let route = map
        .route(tree, from, to, has)
        .map_err(|e| too_high(map.get(), tree, open, to, e))?;
    let mut ground: Vec<(Id, u64)> = Vec::new();
    let mut squares: Vec<(i32, i32)> = Vec::new();
    for p in route.patches() {
        if ground.last().map(|l| l.0) != Some(p.node) {
            ground.push((p.node, p.version));
        }
        if p.node == open
            && let Some(sq) = p.square
            && squares.last() != Some(&sq)
        {
            squares.push(sq);
        }
    }
    let (mut legs, mut on, mut at) = (Vec::new(), here, body.pose.position);
    for h in &route.hops {
        let Hop::Link { id, kind } = h else { continue };
        // A shore (#3225): its near end is the middle of the edge the two grounds share, on the open ground.
        if matches!(kind, Kind::Wade | Kind::Swim)
            && let Some((_, _, a, b)) = map.get().shore(*id)
        {
            at = Vec3::new((a[0] + b[0]) * 500, 0, (a[1] + b[1]) * 500);
            on = open;
            legs.push(Leg {
                to: at,
                link: Some(*id),
            });
            continue;
        }
        let l = find_link(link_at, buildings, *id)
            .ok_or_else(|| refusal("link-not-walked", show(*id)))?;
        let near = (0..2)
            .filter(|&k| l.ends[k].is_some_and(|e| e.floor == on))
            .min_by_key(|&k| l.ends[k].map_or(i128::MAX, |e| dist2(at, e.middle())))
            .ok_or_else(|| refusal("link-not-walked", show(*id)))?;
        let (a, b) = (l.ends[near], l.ends[1 - near]);
        let (Some(a), Some(b)) = (a, b) else {
            return Err(refusal("link-not-walked", show(*id)));
        };
        legs.push(Leg {
            to: a.middle(),
            link: Some(*id),
        });
        (on, at) = (b.floor, b.middle());
    }
    legs.push(Leg {
        to: goal,
        link: None,
    });
    let walked_mm = map.walked(&route, from, to);
    let metrics = RouteMetrics {
        walked_mm,
        length_mm: route.length,
        links: route
            .hops
            .iter()
            .filter(|h| matches!(h, Hop::Link { .. }))
            .count(),
    };
    Ok((legs, ground, squares, metrics))
}

impl<'a> View<'a> {
    /// What a walker's near query needs to see across nodes (#6719): the tree and which nodes are walked surfaces.
    pub fn across(&self) -> crate::host::Across<'_> {
        crate::host::Across {
            tree: self.tree,
            surfaces: self.surfaces,
        }
    }

    /// `body`'s abilities, and its own wet piece when it stands in the water (#3225).
    fn wet(&self, body: &Body) -> (Mask, Option<Spot>) {
        self.water.map_or((super::water::WALKER, None), |w| {
            (w.has(body.id), w.here(self.map, body))
        })
    }

    /// The ground `body` stands on (#3225).
    fn ground_of(&self, body: &Body) -> crate::gaits::Ground {
        self.water
            .map_or(crate::gaits::Ground::Dry, |w| w.ground(body.id))
    }

    /// The surface `body` steps on: its node's, or on wading ground or water the open ground's wet one (#3225).
    pub(crate) fn surface_of(&self, body: &Body) -> Option<&'a Surface> {
        let node = node_of(body);
        match (self.ground_of(body), self.water) {
            (crate::gaits::Ground::Dry, _) | (_, None) => self.surfaces.get(&node),
            (g, Some(w)) => w.surfaces(g)?.get(&node),
        }
    }

    fn now(&self) -> u64 {
        self.meter.map_or(0, |m| m())
    }

    fn spend(&self, f: impl FnOnce(&mut Spent)) {
        let mut s = self.spent.get();
        f(&mut s);
        self.spent.set(s);
    }

    /// Whether a straight walk on the body's surface from where it stands reaches `to` (x and z, µm), or comes within
    /// `within` of it. Counted.
    fn clear(&self, body: &Body, to: [i64; 2], within: i64) -> Result<bool, Refusal> {
        let t0 = self.now();
        let r = self.straight(body, to, within);
        let t1 = self.now();
        self.spend(|s| {
            s.clears += 1;
            s.clear_ns += t1.saturating_sub(t0);
        });
        r
    }

    /// Check continuous level support for a possible leg around a stationary obstacle.
    pub(crate) fn clear_level_from(&self, body: &Body, from: [i64; 2], to: [i64; 2]) -> bool {
        let Some(surface) = self.surface_of(body) else {
            return false;
        };
        let y = body.pose.position.y;
        let start = Vec3::new(from[0], y, from[1]);
        let end = Vec3::new(to[0], y, to[1]);
        surface.land(body, start).is_ok_and(|placed| {
            placed.pose.position == start && surface.check_level_chord(&placed, end).is_ok()
        })
    }

    fn straight(&self, body: &Body, to: [i64; 2], within: i64) -> Result<bool, Refusal> {
        let node = node_of(body);
        let s = self
            .surface_of(body)
            .ok_or_else(|| refusal("no-surface", show(node)))?;
        let p = body.pose.position;
        // In one second, at the velocity that is the whole way: the controller's dry run, moving nothing.
        let b = Controller::probe(s, body, walk([to[0] - p.x, to[1] - p.z]), 1_000_000, 0)?;
        Ok(dist2_xz([b.pose.position.x, b.pose.position.z], to) <= sq(within))
    }

    /// Where `body` aims next on its way to `to` (on the node it stands on), x and z µm: `to` when a straight walk
    /// reaches it, else the next corner of the line there.
    pub fn corner(&self, body: &Body, to: Vec3) -> Result<[i64; 2], Refusal> {
        self.corner_in(body, to, None)
    }

    /// [`View::corner`] with a planner (K18b, #3175): no route search on this thread. A line is taken from `plans`
    /// (the planner's answers to the last tick's asks) where the walker would search for one; when there is none,
    /// a straight walk to `to` is checked (the controller's dry run, no search) and, if it is refused, the line is
    /// asked of the planner and the body stands this tick (its own point is the answer).
    pub fn corner_planned(
        &self,
        body: &Body,
        to: Vec3,
        plans: &Plans<'_>,
    ) -> Result<[i64; 2], Refusal> {
        self.corner_in(body, to, Some(plans))
    }

    fn corner_in(
        &self,
        body: &Body,
        to: Vec3,
        plans: Option<&Plans<'_>>,
    ) -> Result<[i64; 2], Refusal> {
        let t0 = self.now();
        let r = self.next_corner(body, to, plans);
        let t1 = self.now();
        self.spend(|s| {
            s.corners += 1;
            s.corner_ns += t1.saturating_sub(t0);
        });
        r
    }

    /// The next corner from the walker's kept line: it moves on as each corner is reached, and is searched for again
    /// ([`View::search`]) only for a new `to` or node (a new leg, a new order, a moved target), when the walker is
    /// pushed off it, at the end of a line that stops short of `to`, or when a straight walk to the next corner,
    /// checked once in [`CHECK`] calls, is refused.
    fn next_corner(
        &self,
        body: &Body,
        to: Vec3,
        plans: Option<&Plans<'_>>,
    ) -> Result<[i64; 2], Refusal> {
        let node = node_of(body);
        let p = [body.pose.position.x, body.pose.position.z];
        let mut lines = self.lines.borrow_mut();
        let why = match lines.get_mut(body.id) {
            Some(l) if l.node == node && l.to == to => match l.follow(p) {
                Some(why) => why,
                None => {
                    let c = l.points[l.next];
                    l.check -= 1;
                    if l.check > 0 {
                        return Ok(c);
                    }
                    l.check = CHECK;
                    // A corner lies on the ground's edge: coming within reach of it is reaching it.
                    if self.clear(body, c, AT_CORNER)? {
                        return Ok(c);
                    }
                    // Refused on the straight stretch past an edge: remembered for the line found next (#5650).
                    let stretch = l.past.as_ref().filter(|past| past.at == l.next);
                    if let Some(stretch) = stretch.map(|past| past.stretch) {
                        l.refused = Some(stretch);
                    }
                    Why::Blocked
                }
            },
            _ => Why::New,
        };
        self.spend(|s| match why {
            Why::New => s.lines_new += 1,
            Why::Off => s.lines_off += 1,
            Why::End => s.lines_end += 1,
            Why::Blocked => s.lines_blocked += 1,
        });
        let mut l = match plans {
            None => self.search(body, to)?,
            Some(plans) => match plans.found.get(&body.id).filter(|(t, _)| *t == to) {
                Some((_, Ok(l))) if l.node == node => l.clone(),
                // The planner's search was refused: the walk hears it by name, as from its own search.
                Some((_, Err(e))) => {
                    lines.forget(body.id);
                    return Err(e.clone());
                }
                _ => {
                    lines.forget(body.id);
                    if !self.clear(body, [to.x, to.z], 0)? {
                        plans.asked.borrow_mut().push((*body, to));
                        return Ok(p);
                    }
                    Line::new(body, to, vec![p, [to.x, to.z]], true)
                }
            },
        };
        // The straight stretch past an edge that this walker was refused is not walked again (#5650): where the new
        // line offers it, the walker goes by the next piece's own line. The line it replaces holds what was refused.
        let refused = lines.get_mut(body.id).and_then(|old| old.refused);
        if let Some(refused) = refused
            && l.reroute(refused)
        {
            self.spend(|s| s.lines_by_route += 1);
        }
        let c = l.points[l.next];
        lines.insert(body.id, l);
        Ok(c)
    }

    /// The floors the links of thing `thing` land on, its own and other things' (a flight's top on the roof it leads
    /// to, `crate::links::floor_joins`), the open ground left out: each link that can be crossed, its ends' floors.
    pub fn floors_reached(&self, thing: Id) -> Vec<Id> {
        let mut out: Vec<Id> = Vec::new();
        let ends = self
            .buildings
            .iter()
            .filter(|b| b.thing == thing)
            .flat_map(|b| &b.links)
            .filter(|l| l.blocked.is_none())
            .flat_map(|l| l.ends.iter().flatten());
        for e in ends {
            if e.floor != self.ground && !out.contains(&e.floor) {
                out.push(e.floor);
            }
        }
        out
    }

    /// The open ground this view walks on: the node whose plan a walk to a point is given on.
    pub fn ground(&self) -> Id {
        self.ground
    }

    /// Whether `at` (µm, `node`'s frame) is dry ground sealed off from the main ground for this view's body size: a
    /// pocket no walk from the world's entry reaches ([`crate::mover::Floors::sealed`]). Off the ground, or with no
    /// entry known ([`Town::set_entry`]), false.
    pub fn sealed(&self, node: Id, at: Vec3) -> bool {
        sealed_on(self.map, self.entry, node, at)
    }

    /// Whether this view's body size has dry ground at `at` (µm, `node`'s frame) on its walk map: the spot a walk's
    /// route ends at ([`Map::spot_for`], no water abilities), so a walk there is not refused `destination-gone` for
    /// want of one (#7671). One lookup, no route search.
    pub fn on_map(&self, node: Id, at: Vec3) -> bool {
        self.map.spot_for(node, at, 0).is_some()
    }

    /// Where a body may stand within `reach` of `at` (µm, `node`'s frame) to act there, for `from` (C15, #3447):
    /// [`crate::spots::within`] over this town's ground.
    pub fn stand_near(&self, node: Id, at: Vec3, reach: i64, from: Option<&Body>) -> Option<Vec3> {
        self.stand_near_door(node, at, reach, from, None)
    }

    /// Where a body stands at `at` (µm, `node`'s frame), when it may stand there and a walk from `from` (a node and a
    /// point in its frame, where the walker stands) may reach it: both found on the map and its parts joined
    /// (`Map::may_reach`, one lookup, no route search). What a walk to a place's edge steps back toward the walker by,
    /// to the first point it can get to (worldd's `Bodies::goal`).
    pub fn stand_reached(&self, node: Id, at: Vec3, from: (Id, Vec3)) -> Option<Vec3> {
        let to = self.map.spot(node, at)?;
        let start = self.map.spot_near(from.0, from.1, AT_EDGE)?;
        let p = Vec3::new(to.at[0] * 1000, to.at[1] * 1000, to.at[2] * 1000);
        let passage = in_passage_indexed(self.buildings, self.passages, self.ground, node, p, None);
        (!passage && self.map.may_reach(start.piece, to.piece)).then_some(p)
    }

    /// Whether `p` (µm, `node`'s frame) lies in the passage of a doorway or stair with an end on `node` and another on
    /// floor `floor` ([`in_passage_indexed`]'s passages): a place that link joins to `floor` (#8563: a door's point on
    /// the ground in its doorway, from the building's floor). One test per link on `node`.
    pub fn in_passage_joined(&self, node: Id, p: Vec3, floor: Id) -> bool {
        let links = self.passages.on.get(&node).map_or(&[][..], |v| &v[..]);
        links.iter().any(|&(bi, li)| {
            let b = &self.buildings[bi as usize];
            let l = &b.links[li as usize];
            l.ends.iter().flatten().any(|e| e.floor == floor)
                && link_passage(b, l, self.ground, node, p, None, false, CLEARS) != Lies::Clear
        })
    }

    /// [`View::stand_reached`] for a body that acts at thing `door`'s own doorway (#8563): a place in that doorway, or
    /// at any doorway's mouth, counts, as [`View::walk_end`]'s mouth search lets a walk end there
    /// ([`in_mouth_indexed`]). One lookup, no route search.
    pub fn stand_reached_at_door(
        &self,
        node: Id,
        at: Vec3,
        from: (Id, Vec3),
        door: Option<Id>,
    ) -> Option<Vec3> {
        let to = self.map.spot(node, at)?;
        let start = self.map.spot_near(from.0, from.1, AT_EDGE)?;
        let p = Vec3::new(to.at[0] * 1000, to.at[1] * 1000, to.at[2] * 1000);
        let (b, s, g) = (self.buildings, self.passages, self.ground);
        let clear =
            !in_passage_indexed(b, s, g, node, p, door) || in_mouth_indexed(b, s, g, node, p, door);
        (clear && self.map.may_reach(start.piece, to.piece)).then_some(p)
    }

    /// Where `body` would stand at point `p` of the open ground (µm, the ground's frame; its height is not read): of
    /// the ground a body may stand on at that point on the plan, the open ground's own (at its terrain's height) and
    /// each floor's (a deck's top, a frame's standing place, a room), the one whose height is nearest the body's own
    /// level, of those its walk may reach first. The node and the point in its frame, or `None` when no ground a body
    /// may stand on lies there (a walk to a point, FOR-FABLE 14).
    pub fn level_under(&self, body: &Body, p: Vec3) -> Option<(Id, Vec3)> {
        self.level_keyed(body, p).map(|(_, _, node, at)| (node, at))
    }

    /// [`View::level_under`] with the key it chose by: whether the walk may not reach it, and its height's gap from
    /// the body's own level (µm).
    fn level_keyed(&self, body: &Body, p: Vec3) -> Option<(bool, i64, Id, Vec3)> {
        let ground = self.tree.handle(self.ground)?;
        let height = |node: Id, at: Vec3| -> Option<i64> {
            let x = xform_to(self.tree, self.tree.handle(node)?, ground).ok()?;
            Some(x.point(at).ok()?.y)
        };
        let own = height(node_of(body), body.pose.position)?;
        let (has, _) = self.wet(body);
        // Where its walk leaves from: a level the map joins to it by no portal or link is not one it walks to.
        let start = self
            .map
            .spot_near(node_of(body), body.pose.position, AT_EDGE);
        let joined = |s: &Spot| start.is_none_or(|a| self.map.may_reach(a.piece, s.piece));
        // The nearest level its walk may reach, else (none joined to it: a pocket of ground walled in) the nearest of
        // all, which the walk then goes as near to as it can, as before.
        let mut best: Option<(bool, i64, Id, Vec3)> = None;
        let mut keep = |node: Id, s: Spot, y: i64| {
            let gap = (y - own).abs();
            let at = Vec3::new(s.at[0] * 1000, s.at[1] * 1000, s.at[2] * 1000);
            let far = !joined(&s);
            if best.is_none_or(|(f, g, ..)| (far, gap) < (f, g)) {
                best = Some((far, gap, node, at));
            }
        };
        if let Some(s) = self.map.spot_for(self.ground, Vec3::new(p.x, 0, p.z), has) {
            // The open ground's pieces are a plan at 0; a body there stands on its terrain (#3227).
            let at = Vec3::new(s.at[0] * 1000, 0, s.at[2] * 1000);
            let frame = Frame {
                node: self.ground,
                slot: None,
            };
            let y = self
                .surfaces
                .get(&self.ground)
                .and_then(|g| g.place(body.id, frame, at, body.pose.orientation).ok())
                .map_or(0, |b| b.pose.position.y);
            keep(self.ground, s, y);
        }
        for &node in self.surfaces.keys() {
            if node == self.ground || !self.map.is_floor(node) {
                continue;
            }
            let Some(local) = self.plan_in(node, p) else {
                continue;
            };
            if let Some(s) = self.map.spot(node, local) {
                keep(node, s, self.map.world(s.piece, s.at)[1] * 1000);
            }
        }
        best
    }

    /// Point `p` of the open ground's plan (µm, the ground's frame; its height is not read) in the frame of floor
    /// `node`, at y 0: the inverse of the floor's move to the ground's frame.
    fn plan_in(&self, node: Id, p: Vec3) -> Option<Vec3> {
        let ground = self.tree.handle(self.ground)?;
        let x = xform_to(self.tree, self.tree.handle(node)?, ground).ok()?;
        let [w, qx, qy, qz] = x.rot.parts();
        Quat::new(w, -qx, -qy, -qz)
            .or_else(|_| Quat::new(-w, qx, qy, qz))
            .ok()?
            .rotate(Vec3::new(p.x, 0, p.z).minus(x.pos).ok()?)
            .ok()
    }

    /// Where a walk to point `p` of the open ground goes when no ground a body may stand on lies at `p` itself
    /// ([`View::level_under`] gives none) but some lies within `out` of it, on rings [`crate::spots::REACH_PITCH`]
    /// apart laid as [`View::standable_near`] lays them: of every point on the first ring with any, the one
    /// [`View::level_under`]'s own key puts first (a level the walk may reach, then the one nearest the body's own
    /// level), the first in the ring's order on a tie. That level, and `p` in its frame, so the spot tables grant the
    /// nearest place to `p` on it. On a raised floor (the Mars kitchen's, 530 mm over the cut-out open ground, #5596)
    /// that is the floor, not the open ground beside the building; from the open ground just outside a raised floor
    /// it is the open ground, `p` itself, as before. `None` with no ground within `out`.
    pub fn level_near(&self, body: &Body, p: Vec3, out: i64) -> Option<(Id, Vec3)> {
        let pitch = crate::spots::REACH_PITCH;
        let ring = (1..=out / pitch).find_map(|k| {
            let n = (6_283 * k / 1_000).max(6);
            (0..n)
                .filter_map(|j| {
                    let off = Quat::from_yaw_mdeg(j * 360_000 / n)
                        .and_then(|q| q.rotate(Vec3::new(0, 0, k * pitch)))
                        .ok()?;
                    self.level_keyed(body, Vec3::new(p.x + off.x, 0, p.z + off.z))
                })
                .min_by_key(|(far, gap, ..)| (*far, *gap))
        });
        match ring? {
            (_, _, node, at) if node != self.ground => {
                let local = self.plan_in(node, p)?;
                Some((node, Vec3::new(local.x, at.y, local.z)))
            }
            _ => Some((self.ground, p)),
        }
    }

    /// The nearest point of the open ground's plan (µm, the ground's frame) round `p` where `body` would stand
    /// ([`View::level_under`]), on rings `pitch` apart out to `out`, `⌊2πk⌋` points on ring `k` (at least six), as the
    /// spot tables lay theirs (`crate::spots`): the first ring with one, its first point. Map lookups only, no route
    /// search. `None` with none.
    pub fn standable_near(&self, body: &Body, p: Vec3, pitch: i64, out: i64) -> Option<Vec3> {
        for k in 1..=out / pitch.max(1) {
            let n = (6_283 * k / 1_000).max(6);
            for j in 0..n {
                let off = Quat::from_yaw_mdeg(j * 360_000 / n)
                    .and_then(|q| q.rotate(Vec3::new(0, 0, k * pitch)))
                    .ok()?;
                let q = Vec3::new(p.x + off.x, 0, p.z + off.z);
                if self.level_under(body, q).is_some() {
                    return Some(q);
                }
            }
        }
        None
    }

    /// Why a walk from `from` was refused every place by `to` (`spot-none-free`; each a node and a point in its frame),
    /// and what to do next (#5582): no ground under the walker, no way on foot to any place on the spot tables' rings
    /// round `to`, else no place there is free to it, and which of the two keeps it off (a holder, a way shut) is not
    /// known here. Map lookups only, no route search.
    pub fn why_none_free(&self, from: (Id, Vec3), (node, to): (Id, Vec3)) -> &'static str {
        if self.map.spot_near(from.0, from.1, AT_EDGE).is_none() {
            return "no ground to walk on is under this body; next: act life:leave, then act life:join, to start again \
                    where Souls arrive";
        }
        let reached = |k: i64| {
            let n = (6_283 * k / 1_000).max(1);
            (0..n).any(|j| {
                Quat::from_yaw_mdeg(j * 360_000 / n)
                    .and_then(|q| q.rotate(Vec3::new(0, 0, k * crate::spots::PITCH)))
                    .and_then(|off| to.plus(off))
                    .is_ok_and(|q| self.stand_reached(node, q, from).is_some())
            })
        };
        if (0..=crate::spots::RINGS).any(reached) {
            "no place there is free to this body: each is held, or no way to it was found; next: look, then walk to \
             something else it lists"
        } else {
            "no place to stand within 7 m of it can be reached on foot from where this body stands; next: look, then \
             walk to something else it lists"
        }
    }

    /// [`View::stand_near`] for a move at thing `door`: when it is a doorway's door, a place in that doorway counts
    /// (#3688), so a knock from a room whose floor stops short of the door reaches its panel.
    pub fn stand_near_door(
        &self,
        node: Id,
        at: Vec3,
        reach: i64,
        from: Option<&Body>,
        door: Option<Id>,
    ) -> Option<Vec3> {
        self.stand_near_shape(node, at, None, reach, from, door, true)
    }

    /// [`View::stand_near_door`] for a thing whose footprint is `ring` (#4072: its corners in `node`'s frame, `at`
    /// its middle, and whether the walk ends on it): within `reach` of its outline, or on it
    /// ([`crate::spots::within_footprint`]); with no ring, of `at`. With `mouths` false, only places clear of every
    /// passage, never one at a doorway's mouth ([`crate::spots::Ground::mouth`]).
    #[allow(clippy::too_many_arguments)]
    pub fn stand_near_shape(
        &self,
        node: Id,
        at: Vec3,
        ring: Option<(&[Vec3], bool)>,
        reach: i64,
        from: Option<&Body>,
        door: Option<Id>,
        mouths: bool,
    ) -> Option<Vec3> {
        let from = from.map(|b| (node_of(b), b.pose.position));
        let mut scratch = self.scratch.borrow_mut();
        let (tree, surfaces, buildings, ground) =
            (self.tree, self.surfaces, self.buildings, self.ground);
        let mut g = Grounds {
            tree,
            map: MapRef::Shared(self.map, &mut scratch),
            surfaces,
            buildings,
            ground,
            passages: self.passages,
            door,
            mouths,
        };
        match ring {
            Some((ring, on)) => {
                crate::spots::within_footprint(&mut g, Target::new(node, at), ring, on, reach, from)
            }
            None => crate::spots::within(&mut g, Target::new(node, at), reach, from),
        }
    }

    /// This view's walk map's stamp near `at` (µm, `node`'s frame), within `within` (µm) of it ([`Map::stamp`],
    /// #7688): unchanged by an edit that cut nothing there again.
    pub fn map_stamp(&self, node: Id, at: Vec3, within: i64) -> u64 {
        self.map.stamp(
            node,
            [at.x.div_euclid(1000), at.z.div_euclid(1000)],
            within / 1000,
        )
    }

    /// Where a form's walk to `at` (µm, `node`'s frame) ends for the step after it, within `reach` of the point: the
    /// planner's one rule for it (#7671; [`crate::planner`]'s form walk and worldd's published place classes both ask
    /// it), as the floor it is on and the point in that floor's frame. The point is carried onto the floor a body
    /// stands on; a `ring` (a footprint) and an `aim` are given on that floor itself. Then the places within reach,
    /// clear of passages at the aim or at the point before one at a doorway's mouth ([`View::stand_near_shape`]).
    /// With a walker `from`, failing those, the point itself when the walker stands on that floor (its route search
    /// then answers). With none (any walker): a place at a doorway's mouth ([`crate::spots::within_any`]), else the
    /// point itself when this class's walk map holds it ([`View::on_map`]), so an `Err` holds for every walker of
    /// the class, and an `Ok` is not a route (none is searched). `Err`: why there is no end, in a no-way's words.
    #[allow(clippy::too_many_arguments)]
    pub fn walk_end(
        &self,
        node: Id,
        at: Vec3,
        reach: i64,
        ring: Option<(&[Vec3], bool)>,
        door: Option<Id>,
        aim: Option<Vec3>,
        from: Option<&Body>,
    ) -> Result<(Id, Vec3), String> {
        let mm = |p: Vec3| {
            let mm = |um: i64| (um + 500 * um.signum()) / 1000;
            format!("[{}, {}, {}] mm", mm(p.x), mm(p.y), mm(p.z))
        };
        let Some((floor, at, _)) = self.on_floor(node, at) else {
            return Err(format!(
                "{} in {} is on no floor a body walks",
                mm(at),
                show(node)
            ));
        };
        let ring = ring.filter(|_| floor == node);
        let aim = aim.filter(|_| floor == node);
        let near = |p: Vec3, mouths: bool| {
            self.stand_near_shape(floor, p, ring, reach, from, door, mouths)
        };
        // Every place clear of a passage, at the aim or at the point, before one at a doorway's mouth.
        let to = match aim {
            Some(aim) => near(aim, false)
                .or_else(|| near(at, false))
                .or_else(|| near(aim, true))
                .or_else(|| near(at, true)),
            None => near(at, true),
        };
        let to = match from {
            Some(body) => to.or_else(|| (floor == node_of(body)).then_some(at)),
            None => to
                .or_else(|| {
                    ring.is_none()
                        .then(|| self.stand_near_any(floor, at, reach, door))
                        .flatten()
                })
                .or_else(|| self.on_map(floor, at).then_some(at)),
        };
        to.map(|to| (floor, to)).ok_or_else(|| {
            format!(
                "no place to stand within {} mm of {} in {}",
                reach / 1000,
                mm(at),
                show(floor)
            )
        })
    }

    /// [`crate::spots::within_any`] over this town's ground: a place within `reach` of `at` (µm, `node`'s frame) for
    /// any walker of this view's class, a doorway's mouth included.
    fn stand_near_any(&self, node: Id, at: Vec3, reach: i64, door: Option<Id>) -> Option<Vec3> {
        let mut scratch = self.scratch.borrow_mut();
        let mut g = Grounds {
            tree: self.tree,
            map: MapRef::Shared(self.map, &mut scratch),
            surfaces: self.surfaces,
            buildings: self.buildings,
            ground: self.ground,
            passages: self.passages,
            door,
            mouths: true,
        };
        crate::spots::within_any(&mut g, Target::new(node, at), reach)
    }

    /// A thing's footprint `corners` (its own frame, [`crate::spots::footprint`]) and its middle, the thing placed at
    /// `at` turned by `turn` in node `parent`'s frame (its place in the world's tree: a loose thing need not be in this
    /// view's), carried onto the floor a body stands on ([`View::on_floor`]): the floor, the corners and the middle in
    /// its frame. `None` when they do not all land on one floor.
    pub fn footprint_on_floor(
        &self,
        parent: Id,
        at: Vec3,
        turn: Quat,
        corners: &[Vec3; 4],
    ) -> Option<(Id, [Vec3; 4], Vec3)> {
        let placed = |c: Vec3| at.plus(turn.rotate(c).ok()?).ok();
        let (floor, middle, _) = self.on_floor(parent, at)?;
        let mut ring = [Vec3::ZERO; 4];
        for (r, c) in ring.iter_mut().zip(corners) {
            let (f, p, _) = self.on_floor(parent, placed(*c)?)?;
            if f != floor {
                return None;
            }
            *r = p;
        }
        Some((floor, ring, middle))
    }

    /// The legs a form's walk takes from where `body` stands to `goal` (µm, `node`'s frame), across the links on the
    /// way (C17, #3453): [`Town::plan`]'s route, the ground it crosses not recorded (a form's walk is not planned again
    /// by the ladder).
    pub fn plan(&self, body: &Body, node: Id, goal: Vec3) -> Result<Vec<Leg>, Refusal> {
        if node == self.ground
            && node_of(body) == node
            && let Some(surface) = self.surface_of(body)
        {
            surface.check_headroom(body, goal)?;
        }
        let mut scratch = self.scratch.borrow_mut();
        plan_on(
            &mut MapRef::Shared(self.map, &mut scratch),
            self.tree,
            self.link_at,
            self.buildings,
            self.ground,
            self.wet(body),
            body,
            node,
            goal,
        )
        .map(|(legs, _, _, _)| legs)
    }

    /// Each node's surface a body stands on.
    pub fn surfaces(&self) -> &'a BTreeMap<Id, Surface> {
        self.surfaces
    }

    /// Point `at` of node `node`'s frame (µm) carried up the tree to the first node a body stands on (the open ground,
    /// or a building's floor), with the turn from `node`'s axes to that node's (C17, #3453). `None` when no node above
    /// holds a surface.
    pub fn on_floor(&self, node: Id, at: Vec3) -> Option<(Id, Vec3, Quat)> {
        let (mut on, mut at, mut turn) = (node, at, Quat::IDENTITY);
        for _ in 0..64 {
            if self.surfaces.contains_key(&on) {
                return Some((on, at, turn));
            }
            let n = self.tree.node(self.tree.handle(on)?)?;
            let (place, parent) = (n.place()?, n.parent()?);
            at = place
                .position
                .plus(place.orientation.rotate(at).ok()?)
                .ok()?;
            turn = place.orientation.then(turn).ok()?;
            on = parent;
        }
        None
    }

    /// The planning call (#3167): the line from where `body` stands toward `to` on its node, `[here, to]` when a
    /// straight walk reaches `to`, else the first line of N5's route there. Counted. It reads the body's place, the
    /// surfaces, the map and the tree and writes only the map's caches, so the world's tick (K18, #3160) may run it
    /// off the clock thread and hand the line back.
    pub fn search(&self, body: &Body, to: Vec3) -> Result<Line, Refusal> {
        let node = node_of(body);
        let p = [body.pose.position.x, body.pose.position.z];
        let line = |points: Vec<[i64; 2]>, whole: bool| Line::new(body, to, points, whole);
        if self.clear(body, [to.x, to.z], 0)? {
            return Ok(line(vec![p, [to.x, to.z]], true));
        }
        let map = self.map;
        let (has, wet) = self.wet(body);
        let g = self.ground_of(body);
        let (Some(from), Some(goal)) = (
            wet.or_else(|| map.spot_near(node, body.pose.position, AT_EDGE)),
            // A link's near end lies on its piece's edge, within the grid's rounding; in the water, on its own
            // ground's edge (#3225).
            match (g, self.water) {
                (crate::gaits::Ground::Dry, _) | (_, None) => map.spot_near(node, to, AT_EDGE),
                (g, Some(w)) => w.near(map, g, to),
            },
        ) else {
            return Err(refusal("off-ground", show(node)));
        };
        let t0 = self.now();
        // The body's own place (µm) tells which side of a pinch a start rounded or pushed onto it is on (#5595).
        // The leg is walked on this node alone: a link is crossed only at a leg's end, so a line through a doorway
        // beside the way leads a walker to where it cannot go on (#8275: through a pavilion open on all its sides,
        // a little shorter than the ground round it that the walk was planned over). Where no such way is left (the
        // ground changed, or it was sent where its walk was not planned), the line there is as a whole route gives it.
        let mut scratch = self.scratch.borrow_mut();
        let side = Some(p);
        let r = map
            .route_on_node(&mut scratch, self.tree, from, side, goal, has)
            .or_else(|_| map.route_from(&mut scratch, self.tree, from, side, goal, has));
        drop(scratch);
        let t1 = self.now();
        self.spend(|s| {
            s.searches += 1;
            s.search_ns += t1.saturating_sub(t0);
        });
        let r = r?;
        let start = [from.at[0], from.at[2]];
        let end = [goal.at[0], goal.at[2]];
        // The line's points that are not where the body stands (the funnel may repeat a point), mm.
        let mut corners: Vec<[i64; 2]> = r.first_line.iter().skip(1).copied().collect();
        corners.dedup();
        corners.retain(|&c| c != start);
        if corners.is_empty() {
            // Standing where the line ends, on the edge of its piece: aim at the goal, and check again next call (as
            // each tick searched before #3167).
            let mut l = line(vec![p, [to.x, to.z]], false);
            l.check = 1;
            return Ok(l);
        }
        let mut whole = corners.last() == Some(&end);
        let mut points = vec![p];
        points.extend(corners.iter().map(|c| [c[0] * 1000, c[1] * 1000]));
        // On the open ground the first line ends on its square's edge: the line goes on to the next portal the route
        // crosses (where the route aims at it, the ground's frame), or the goal, so the walker is searched for again
        // inside the next square, not on the edge between the two.
        let mut past = None;
        if !whole && node == self.ground {
            let edge = corners[corners.len() - 1];
            let on = match r.waypoints.get(1) {
                Some(w) => [w[0], w[2]],
                None => {
                    whole = true;
                    end
                }
            };
            // That stretch is straight, whatever stands on the next piece: the piece's own line is kept beside it,
            // for a walker refused on it (#5650). Its time is the search's.
            let t0 = self.now();
            let by_route = self.by_route(body, &r, &points, edge, on);
            let t1 = self.now();
            self.spend(|s| s.search_ns += t1.saturating_sub(t0));
            past = by_route.map(|by_route| Past {
                at: points.len(),
                stretch: [edge, on],
                by_route,
            });
            points.push([on[0] * 1000, on[1] * 1000]);
        }
        self.round(body, &mut points);
        let mut l = line(points, whole);
        l.past = past;
        Ok(l)
    }

    /// `line` (where the body stands, then its first piece's corners, the last the point `edge` on the piece's edge,
    /// µm) carried on to `on` by the next piece's own line (#5650), its corners moved out ([`View::round`]): `edge`
    /// and `on` (x and z mm) are the ends of the stretch route `r` crosses that piece by. `None` where the route goes
    /// on across a link, not a piece, or the piece's own line is that straight stretch.
    fn by_route(
        &self,
        body: &Body,
        r: &Route,
        line: &[[i64; 2]],
        edge: [i64; 2],
        on: [i64; 2],
    ) -> Option<Vec<[i64; 2]>> {
        let node = node_of(body);
        let &(_, next) = r.crossed.get(1)?;
        // A link crossed there is no piece of this node's: only a patch the route crosses is.
        r.hops
            .iter()
            .any(|h| matches!(h, Hop::Patch { at, piece } if *piece == next && at.node == node))
            .then_some(())?;
        // Both ends on one piece, and no abilities, so no shore to cross: the line inside it, no search of portals.
        let spot = |[x, z]: [i64; 2]| Spot {
            piece: next,
            at: [x, 0, z],
        };
        let mut scratch = self.scratch.borrow_mut();
        let inside = self
            .map
            .route_in(&mut scratch, self.tree, spot(edge), spot(on), 0)
            .ok()?;
        drop(scratch);
        // Its own ends may have been moved onto the piece by the grid's rounding: the stretch's ends are kept.
        let n = inside.first_line.len();
        let between = inside.first_line.get(1..n.saturating_sub(1))?;
        if between.is_empty() {
            return None;
        }
        let mut points = line.to_vec();
        points.extend(
            between
                .iter()
                .chain([&on])
                .map(|c| [c[0] * 1000, c[1] * 1000]),
        );
        points.dedup();
        self.round(body, &mut points);
        Some(points)
    }

    /// Each corner between a line's first and last point, moved [`ROUND`] out from its turn (or [`AT_CORNER`], where
    /// that is off the surface), so a walker that reaches it and turns for the next is clear of the edge it went round
    /// (#3473). Otherwise a square corner (N11a's steep cells, cut whole) stops a walker: it comes within
    /// [`AT_CORNER`] of the corner, turns for the next, walks into the face beside it, and slides ever less along it.
    fn round(&self, body: &Body, points: &mut [[i64; 2]]) {
        let node = node_of(body);
        let Some(s) = self.surface_of(body) else {
            return;
        };
        let line = points.to_vec();
        for k in 1..line.len().saturating_sub(1) {
            let Some(u) = outward(line[k - 1], line[k], line[k + 1]) else {
                continue;
            };
            let c = line[k];
            for r in [ROUND, AT_CORNER] {
                let o = [
                    c[0] + (u[0] * i128::from(r) / UNIT) as i64,
                    c[1] + (u[1] * i128::from(r) / UNIT) as i64,
                ];
                let frame = Frame { node, slot: None };
                if s.place(node, frame, Vec3::new(o[0], 0, o[1]), Quat::IDENTITY)
                    .is_ok()
                {
                    points[k] = o;
                    break;
                }
            }
        }
    }

    /// A link taken in turns as the walk reads it ([`Town::read_link`]).
    pub fn read_link(&self, link: Id) -> Option<Seen> {
        link_seen(self.turns, self.link_at, self.buildings, self.tree, link)
    }
}

impl Town {
    /// The legs of a walk shaped by `way` (E10, #2781): the routes from where `body` stands through each of the way's
    /// points (`crate::routes::way`) and on to `goal` when one is named, joined into one walk. A point is a leg with
    /// no link that is not the last, which the walk passes without stopping. Each point is one route search, counted
    /// in the points returned.
    pub fn plan_way(
        &mut self,
        body: &Body,
        way: &replica::walk::Way,
        goal: Option<Vec3>,
    ) -> Result<(Vec<Leg>, crate::routes::way::Points), Refusal> {
        let from = body.pose.position;
        let pts = crate::routes::way::points(
            &self.tree,
            self.geometry(self.size_of(body.id))?.0,
            self.ground,
            from,
            goal,
            way,
        )?;
        let mut stops = pts.on.clone();
        stops.extend(goal.map(|g| (self.ground, g)));
        if stops.is_empty() {
            return Err(refusal("way-empty", "a walk with no point and no goal"));
        }
        let (mut legs, mut at, mut ground) = (Vec::new(), *body, Vec::new());
        let mut squares = Vec::new();
        for (node, p) in stops {
            legs.extend(self.plan(&at, node, p)?);
            // The ground the whole walk crosses (G3): each route's, in order.
            ground.extend(self.planned.remove(&body.id).unwrap_or_default());
            squares.extend(self.planned_squares.remove(&body.id).unwrap_or_default());
            at = self
                .surfaces_for(self.size_of(body.id))
                .ok_or_else(|| refusal("body-class-unprepared", "no prepared surfaces"))?
                .get(&node)
                .ok_or_else(|| refusal("no-surface", show(node)))?
                .place(body.id, Frame { node, slot: None }, p, Quat::IDENTITY)?;
            at.height_mm = body.height_mm;
            if let Support::Surface { height, .. } = body.pose.support {
                at.pose.support = Support::Surface {
                    surface: node,
                    height,
                };
                at.pose.position.y = at
                    .pose
                    .position
                    .y
                    .checked_add(height)
                    .ok_or_else(|| refusal("out-of-range", "support height"))?;
            }
        }
        self.planned.insert(body.id, ground);
        self.planned_squares.insert(body.id, squares);
        Ok((legs, pts))
    }

    /// The track across `link` for `body` from where it stands, at `speed`, and the end it goes in by. A shut door
    /// in the link is asked open and the opening written at once (`cause`, the body as the acting Soul), and there is
    /// no track yet: the body stands this tick and asks again the next (T1).
    fn track_of(
        &mut self,
        body: &Body,
        link: Id,
        cause: Cause,
        speed: i64,
        at: Micros,
    ) -> Result<(u8, Option<Track>), Refusal> {
        let size = self.size_of(body.id);
        let (map, surfaces, buildings, link_at) = self.geometry(size)?;
        let l = find_link(link_at, buildings, link)
            .ok_or_else(|| refusal("link-missing", show(link)))?;
        if let Some(why) = l.blocked {
            return Err(refusal(why, show(link)));
        }
        let here = node_of(body);
        let p = body.pose.position;
        let near = (0..2)
            .filter(|&k| l.ends[k].is_some_and(|e| e.floor == here))
            .min_by_key(|&k| l.ends[k].map_or(i128::MAX, |e| dist2(p, e.middle())))
            .ok_or_else(|| refusal("link-not-here", show(link)))?;
        let far = l.ends[1 - near];
        let to = far.map_or(here, |e| e.floor);
        let mut line = l.line.clone();
        if near == 1 {
            line.reverse();
        }
        let door = l.door;
        // The line is in the building's frame; on the open ground it is followed placed there. Between frames it
        // ends where the body stands on the far side: the far end's middle, on its piece (it may lie on the
        // piece's edge, within the grid's rounding). Every landing is one the far surface's mover holds
        // ([`Town::landing`]), or the crossing is refused before the body moves.
        let mut arrive = None;
        if here == self.ground || to == self.ground {
            let b = buildings
                .iter()
                .find(|b| b.link(link).is_some())
                .ok_or_else(|| refusal("link-missing", show(link)))?;
            let place = b.place;
            // A body on a thing's own floor (a roof terrace on a hotel), not one of the building's, follows the line in
            // that floor's frame, as a step between two things' floors does below: in the building's frame it was
            // metres off its near end, and every walk down to the ground was refused `link-not-here`.
            let own = (here != self.ground && !b.floors.contains_key(&here))
                .then(|| self.frame_of(here))
                .flatten();
            let out = |e: String| refusal("out-of-range", e);
            if let Some(e) = far {
                // Where the map stands it, else the end's middle; then on the mover's surface (#3168). On the open
                // ground the line's own end, which the link stands on that ground (#6817).
                let aim = match (to == self.ground, line.last()) {
                    (true, Some(p)) => place.point(*p).map_err(out)?,
                    _ => e.middle(),
                };
                let stand = map.spot_near(to, aim, AT_EDGE).map_or(aim, |s| {
                    Vec3::new(s.at[0] * 1000, s.at[1] * 1000, s.at[2] * 1000)
                });
                let mut stand = self
                    .landing(body, to, stand)
                    .ok_or_else(|| refusal("link-end-off-ground", show(link)))?;
                // The open ground's pieces are a plan at 0; a body there stands on its terrain (#3227).
                if to == self.ground {
                    let at = Frame {
                        node: to,
                        slot: None,
                    };
                    stand = surfaces
                        .get(&to)
                        .ok_or_else(|| refusal("no-surface", show(to)))?
                        .place(body.id, at, stand, body.pose.orientation)?
                        .pose
                        .position;
                }
                // The far end in the building's frame: the ground's point taken back into it, a thing's own floor's
                // (the roof terrace, the walk up) through that floor's frame; a building's floor is in it already.
                let last = match (to == self.ground, b.floors.contains_key(&to)) {
                    (true, _) => back(&place, stand).map_err(out)?,
                    (false, false) => match self.frame_of(to) {
                        Some(pt) => pt.point(stand).and_then(|w| back(&place, w)).map_err(out)?,
                        None => stand,
                    },
                    (false, true) => stand,
                };
                // Onto the open ground, followed to the link's own end, then onto where the ground stands the body
                // (#6817): the body keeps to the line the link publishes, and a landing off its end by the grid's
                // rounding is the crossing's last short move. Onto a floor, the line ends where the body stands.
                if to != self.ground {
                    if let Some(p) = line.last_mut() {
                        *p = last;
                    }
                } else if line.last().is_some_and(|p| *p != last) {
                    line.push(last);
                }
                arrive = Some(stand);
            }
            if here == self.ground {
                for p in &mut line {
                    *p = place.point(*p).map_err(out)?;
                }
            } else if let Some(ph) = &own {
                for p in &mut line {
                    *p = place.point(*p).and_then(|w| back(ph, w)).map_err(out)?;
                }
            }
        } else if let Some(b) = buildings.iter().find(|b| b.link(link).is_some())
            && let (Some(ph), Some(pt)) = (self.frame_of(here), self.frame_of(to))
            && (!b.floors.contains_key(&here) || !b.floors.contains_key(&to))
        {
            // A step from one thing's floor onto another's (#3227): the line is followed in the frame of the floor
            // the body stands on, and ends where it stands on the far floor, as on the open ground above.
            let out = |e: String| refusal("out-of-range", e);
            let to_here = |p: Vec3, from: &crate::ground::scene::Xform| {
                from.point(p).and_then(|w| back(&ph, w))
            };
            if !b.floors.contains_key(&here) {
                for p in &mut line {
                    *p = to_here(*p, &b.place).map_err(out)?;
                }
            }
            if let Some(e) = far {
                let stand = map
                    .spot_near(to, e.middle(), AT_EDGE)
                    .map_or(e.middle(), |s| {
                        Vec3::new(s.at[0] * 1000, s.at[1] * 1000, s.at[2] * 1000)
                    });
                let stand = self
                    .landing(body, to, stand)
                    .ok_or_else(|| refusal("link-end-off-ground", show(link)))?;
                if let Some(p) = line.last_mut() {
                    *p = to_here(stand, &pt).map_err(out)?;
                }
                arrive = Some(stand);
            }
        } else if let Some(last) = line.last_mut() {
            *last = self
                .landing(body, to, *last)
                .ok_or_else(|| refusal("link-end-off-ground", show(link)))?;
        }
        // The same admitted support offset follows the original mover-owned crossing line.
        let height = match body.pose.support {
            Support::Surface { height, .. } => height,
            Support::Slot | Support::Volume { .. } | Support::Track | Support::None => 0,
        };
        for point in &mut line {
            point.y = point
                .y
                .checked_add(height)
                .ok_or_else(|| refusal("out-of-range", "support height"))?;
        }
        // The carry starts at the near end: a body asking from further off would be carried there in a straight
        // line, through whatever stands between (#3168).
        if line
            .first()
            .is_some_and(|s| flat2(*s, p) > i128::from(REACH) * i128::from(REACH))
        {
            return Err(refusal(
                "link-not-here",
                format!("{} from {} µm", show(link), flat2(line[0], p).isqrt()),
            ));
        }
        if let Some(door) = door {
            let shut = self
                .tree
                .node(
                    self.tree
                        .handle(door)
                        .ok_or_else(|| refusal("node-missing", show(door)))?,
                )
                .and_then(|n| n.fields().get(&F_OPEN).cloned())
                != Some(Value::Uint(1));
            if shut {
                self.doors.ask(door, link, cause, Actor::Soul(body.id));
                self.doors.flush(&mut self.tree, at)?;
                return Ok((near as u8, None));
            }
        }
        let hold = self.read_link(link).is_none();
        Ok((
            near as u8,
            Some(Track {
                link: Some(link),
                line,
                speed,
                to,
                arrive,
                hold,
            }),
        ))
    }

    /// A link taken in turns as the walk skill reads it (T9b A3): [`F_TURNS`], and [`F_GRANTED`] the walker its
    /// owner lets in now. Any other link, or none, reads as free (`None`).
    pub fn read_link(&self, link: Id) -> Option<Seen> {
        link_seen(
            self.turns.as_ref(),
            &self.link_at,
            &self.buildings,
            &self.tree,
            link,
        )
    }

    /// Where a crossing stands a body on `node` for the point `at` (µm, its frame): `at` when the mover's surface
    /// holds it, else the surface's nearest legal point within [`LAND`] (N5's map and N6's mover cut the ground
    /// apart, so a link's end on a map piece's edge can lie just off the mover's), else none (#3168).
    fn landing(&self, body: &Body, node: Id, at: Vec3) -> Option<Vec3> {
        let size = self.size_of(body.id);
        let s = self.surfaces_for(size)?.get(&node)?;
        if s.land(body, at).is_ok() {
            return Some(at);
        }
        let (_, q) = exits::nearest(s.pieces(), at)?;
        (flat2(q, at) <= i128::from(LAND.min(size.radius_mm() * 1000)).pow(2)
            && s.land(body, q).is_ok())
        .then_some(q)
    }
}

fn link_seen(
    turns: Option<&Turns>,
    link_at: &BTreeMap<Id, (usize, usize)>,
    buildings: &[Building],
    tree: &Tree,
    link: Id,
) -> Option<Seen> {
    let l = find_link(link_at, buildings, link)?;
    if !narrow(l) && !turns.is_some_and(|t| t.wide_in_turns.contains(&link)) {
        return None;
    }
    let mut fields = BTreeMap::from([(F_TURNS, Value::Uint(1))]);
    if let Some(who) = turns?.state(l).and_then(|s| s.granted) {
        fields.insert(F_GRANTED, who.to_value());
    }
    Some(Seen {
        id: link,
        kind: tree.link(link)?.0.clone(),
        parent: None,
        position: Vec3::ZERO,
        fields,
    })
}

impl Links for Town {
    fn track(
        &mut self,
        body: &Body,
        link: Id,
        speed: i64,
        at: Micros,
    ) -> Result<Option<Track>, Refusal> {
        self.water.lands.remove(&body.id);
        if let Some(t) = self.shore_track(body, link, speed) {
            return t.map(Some);
        }
        // The world opens a shut door for the walker: its own rule, the walker as the acting Soul.
        let (from, track) = self.track_of(body, link, Cause::World, speed, at)?;
        if track.is_some() {
            let start = body.pose.position;
            self.crossings.insert(body.id, Crossing { from, start });
        }
        Ok(track)
    }

    fn in_turns(&self, link: Id) -> bool {
        self.read_link(link).is_some()
    }

    fn end_room(&self, body: Id, link: Id) -> Option<i64> {
        let l = find_link(&self.link_at, &self.buildings, link)?;
        let half = |e: &crate::links::End| flat2(e.a, e.b).isqrt() as i64 / 2;
        (self.size_of(body) == Size::Standard).then_some(())?;
        l.ends.iter().map(|e| e.as_ref().map_or(0, half)).min()
    }

    fn end_on(&self, link: Id, node: Id) -> Option<(Vec3, Vec3)> {
        let l = find_link(&self.link_at, &self.buildings, link)?;
        l.ends
            .iter()
            .flatten()
            .find(|e| e.floor == node)
            .map(|e| (e.a, e.b))
    }

    /// The open ground is the world's frame; a floor's is its building's (`frame_of`), as a crossing's line is followed
    /// (`Town::track`).
    fn line_point(&self, here: Id, to: Id, at: Vec3) -> Option<Vec3> {
        let world = if to == self.ground {
            at
        } else {
            self.frame_of(to)?.point(at).ok()?
        };
        if here == self.ground {
            Some(world)
        } else {
            crate::links::back(&self.frame_of(here)?, world).ok()
        }
    }

    fn stands(&self, body: &Body, node: Id, at: Vec3) -> bool {
        let q = self.landing(body, node, at);
        q.is_some_and(|q| (q.x, q.z) == (at.x, at.z))
    }

    fn lands_on(&mut self, body: Id) -> Option<crate::gaits::Ground> {
        self.water.lands.remove(&body)
    }
}

impl Town {
    /// The track across shore `link` for `body` (#3225, [`super::water`]): from where it stands at the near end, the
    /// middle of the edge the two grounds share, to the nearest point of the far piece, at the slower of `speed` and
    /// the wetter ground's gait; then it stands on the far ground's surface, which [`Links::lands_on`] names. Refused
    /// by name into water the body may not use, and from further than [`REACH`] off the near end. `None` for any
    /// other link.
    fn shore_track(&mut self, body: &Body, link: Id, speed: i64) -> Option<Result<Track, Refusal>> {
        // A link of a building (a doorway, a stair, a step) is no shore: no search of the map's links for it.
        if self.size_of(body.id) != Size::Standard || self.link_at.contains_key(&link) {
            return None;
        }
        let shore = match self.water.shore(&self.map, body.id, link)? {
            Ok(s) => s,
            Err(r) => return Some(Err(r)),
        };
        let p = body.pose.position;
        if flat2(shore.middle, p) > i128::from(REACH) * i128::from(REACH) {
            return Some(Err(refusal(
                "link-not-here",
                format!("{} from {} µm", show(link), flat2(shore.middle, p).isqrt()),
            )));
        }
        let ground = self.ground;
        let dry = self.surfaces.get(&ground)?;
        let Some(land) = self.water.landing(&self.map, dry, &shore) else {
            return Some(Err(refusal("link-end-off-ground", show(link))));
        };
        let on = match shore.ground {
            crate::gaits::Ground::Dry => Some(dry),
            g => self.water.surfaces(g).and_then(|s| s.get(&ground)),
        };
        let stand = match on.map(|s| s.land(body, land)) {
            Some(Ok(b)) => b.pose.position,
            Some(Err(r)) => return Some(Err(r)),
            None => return Some(Err(refusal("no-surface", show(ground)))),
        };
        // A carry shorter than a tick's walk would end in the tick it starts, unseen by the walk, which would ask to
        // cross again and be carried back: a landing that near is refused, and the walk ends by name where it stands.
        if flat2(stand, p) < i128::from(super::water::IN / 2).pow(2) {
            return Some(Err(refusal("link-end-off-ground", show(link))));
        }
        if shore.ground != crate::gaits::Ground::Dry {
            self.water.lands.insert(body.id, shore.ground);
        }
        Some(Ok(Track {
            link: Some(link),
            line: vec![stand],
            speed: speed.min(shore.gait),
            to: ground,
            arrive: Some(stand),
            hold: true,
        }))
    }
}

#[cfg(test)]
mod prepared_transport_tests {
    use super::*;
    use crate::ground::Patch;
    use crate::ground::scene::Xform;
    use crate::links::{Kind, Link};
    use replica::ids::Scope;

    #[test]
    fn class_preparation_noops_and_standard_copy_do_not_run_a_clock_checker() {
        let make_town = || {
            let facts = testworld::generate(1, 0).unwrap();
            let imported = import_eden::load(&facts.text).unwrap();
            let root = imported.nodes["world"];
            let ground = imported.nodes["ground"];
            let header = import_eden::header(root, &imported.rules).unwrap();
            let next = imported.tree.to_state().next;
            Town::new(
                imported.tree,
                ground,
                Doors::new(header, imported.rules, next),
            )
            .unwrap()
        };
        let mut standard = make_town();
        std::thread::spawn(move || {
            crate::commit::mark_clock_thread();
            standard.prepare_classes([]).unwrap();
            standard.prepare_classes([Size::Standard]).unwrap();
            let copy = standard.copy().unwrap();
            assert_eq!(copy.ground, standard.ground);
            assert_eq!(
                copy.surfaces.keys().collect::<Vec<_>>(),
                standard.surfaces.keys().collect::<Vec<_>>()
            );
            assert!(copy.classes.is_empty());
        })
        .join()
        .unwrap();

        let mut prepared = make_town();
        prepared.prepare_classes([Size::Large]).unwrap();
        std::thread::spawn(move || {
            let identity = |town: &Town| {
                let geometry = &town.classes[&Size::Large];
                (
                    Arc::as_ptr(&geometry.basis.layout),
                    Arc::as_ptr(&geometry.basis.open),
                    geometry
                        .surfaces
                        .iter()
                        .map(|(&id, surface)| (id, surface as *const Surface))
                        .collect::<Vec<_>>(),
                )
            };
            let before = identity(&prepared);
            crate::commit::mark_clock_thread();
            prepared
                .prepare_classes([Size::Standard, Size::Large, Size::Large])
                .unwrap();
            assert_eq!(identity(&prepared), before);
            assert_eq!(prepared.classes.len(), 1);
            #[cfg(debug_assertions)]
            {
                let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    prepared.prepare_classes([Size::Giant])
                }))
                .expect_err("a genuinely missing class remains guarded on the clock");
                let message = panic
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| panic.downcast_ref::<String>().map(String::as_str));
                assert_eq!(
                    message,
                    Some("a rule check or route search ran on the clock thread")
                );
                assert!(prepared.surfaces_for(Size::Giant).is_none());
                assert_eq!(identity(&prepared), before);
            }
        })
        .join()
        .unwrap();
    }

    #[test]
    fn prepared_installations_keep_geometry_and_versions_independent() {
        let id = |n| Id::new(Scope([93; 16]), n).unwrap();
        let floor = id(1);
        let piece = Piece {
            outline: vec![vec![[0, 0, 0], [1000, 0, 0], [0, 0, 1000]]],
            vertices: vec![[0, 0, 0], [1000, 0, 0], [0, 0, 1000]],
            triangles: vec![[0, 1, 2]],
            ground: crate::gaits::Ground::Dry,
        };
        let building = Building {
            thing: id(2),
            links: vec![Link {
                id: id(3),
                kind: Kind::Step,
                nodes: [floor, id(4)],
                owner: id(2),
                width: 1_000_000,
                ends: [None, None],
                line: vec![Vec3::ZERO, Vec3::new(100_000, 0, 100_000)],
                door: None,
                blocked: None,
            }],
            floors: BTreeMap::from([(
                floor,
                (
                    0,
                    Patch {
                        radius: HUMAN_RADIUS,
                        pieces: vec![piece.clone()],
                        meets: Vec::new(),
                    },
                ),
            )]),
            place: Xform::IDENTITY,
            loose: Vec::new(),
        };
        let facts = testworld::generate(1, 0).unwrap();
        let imported = import_eden::load(&facts.text).unwrap();
        let root = imported.nodes["world"];
        let ground = imported.nodes["ground"];
        let header = import_eden::header(root, &imported.rules).unwrap();
        let next = imported.tree.to_state().next;
        let town = Town::new(
            imported.tree,
            ground,
            Doors::new(header, imported.rules, next),
        )
        .unwrap();
        let prepared = Rebuilt {
            after: town.basis(),
            before_layout: Arc::clone(&town.basis.layout),
            prerequisites: Arc::new(Vec::new()),
            words: Arc::new(BTreeSet::new()),
            classes: BTreeMap::new(),
            touched: BTreeSet::from([floor]),
            versions: Versions::default(),
            fresh: Fresh::Buildings(vec![(
                building,
                BTreeMap::from([(floor, Surface::new(floor, vec![piece]))]),
            )]),
            why: None,
        };
        let (mut live, mut worker) = prepared.into_pair();
        live.versions.bump([&floor]);
        live.touched.clear();
        assert_eq!(worker.versions.of(floor), 0);
        assert!(worker.touched.contains(&floor));
        let Fresh::Buildings(live) = &mut live.fresh else {
            panic!("building install")
        };
        let Fresh::Buildings(worker) = &mut worker.fresh else {
            panic!("building install")
        };
        live[0].0.links[0].line.clear();
        live[0]
            .1
            .get_mut(&floor)
            .unwrap()
            .replace(&[0], Vec::new(), Vec::new());
        let frame = Frame {
            node: floor,
            slot: None,
        };
        let at = Vec3::new(100_000, 0, 100_000);
        assert!(
            live[0].1[&floor]
                .place(id(5), frame, at, Quat::IDENTITY)
                .is_err()
        );
        assert!(
            worker[0].1[&floor]
                .place(id(5), frame, at, Quat::IDENTITY)
                .is_ok()
        );
        assert_eq!(worker[0].0.links[0].line.len(), 2);
        worker[0].0.floors.clear();
        assert_eq!(
            live[0].0.floors[&floor].1.pieces[0].triangles,
            vec![[0, 1, 2]]
        );
    }
}

#[cfg(test)]
mod passage_tests {
    use super::*;
    use crate::ground::Patch;
    use crate::ground::scene::Xform;
    use crate::links::{End, Link};
    use replica::ids::Scope;

    fn id(n: u64) -> Id {
        Id::new(Scope([94; 16]), n).unwrap()
    }

    fn v(x: i64, y: i64, z: i64) -> Vec3 {
        Vec3::new(x, y, z)
    }

    fn link(
        n: u64,
        kind: Kind,
        nodes: [Id; 2],
        width: i64,
        ends: [End; 2],
        line: Vec<Vec3>,
    ) -> Link {
        Link {
            id: id(n),
            kind,
            nodes,
            owner: nodes[0],
            width,
            ends: [Some(ends[0]), Some(ends[1])],
            line,
            door: None,
            blocked: None,
        }
    }

    fn building(floors: &[(Id, i64)], links: Vec<Link>) -> Building {
        let patch = || Patch {
            radius: HUMAN_RADIUS,
            pieces: Vec::new(),
            meets: Vec::new(),
        };
        Building {
            thing: id(1),
            links,
            floors: floors.iter().map(|&(f, y)| (f, (y, patch()))).collect(),
            place: Xform::IDENTITY,
            loose: Vec::new(),
        }
    }

    fn end(floor: Id, x0: i64, x1: i64, y: i64, z: i64) -> End {
        End {
            floor,
            a: v(x0, y, z),
            b: v(x1, y, z),
        }
    }

    /// #4072 (the cottage e_989779ca's landing lamp): a flight 1 m wide rising 2.8 m along +z from a floor to a
    /// landing whose floor also reaches back over its foot. On the landing, 0.34 m in plan from the line where the
    /// flight is 0.1 to 0.6 m up, is no stair (it was: 0.34 m against 0.85 m); the flight's top on the landing, its
    /// foot on the floor below and the floor under it within a body's height still are.
    #[test]
    fn a_landing_over_a_stairs_foot_is_no_stair() {
        let (ground, f0, f1) = (id(2), id(3), id(4));
        let stair = link(
            5,
            Kind::Stairs,
            [f0, f1],
            1_000_000,
            [
                end(f0, -200_000, 200_000, 0, 0),
                end(f1, -200_000, 200_000, 2_800_000, 4_000_000),
            ],
            vec![v(0, 0, 0), v(0, 2_800_000, 4_000_000)],
        );
        let b = [building(&[(f0, 0), (f1, 2_800)], vec![stair])];
        let at = |node, p| in_passage(&b, &[], ground, node, p);
        assert!(
            !at(f1, v(340_000, 2_800_000, 500_000)),
            "the landing over the foot"
        );
        assert!(
            at(f1, v(340_000, 2_800_000, 3_900_000)),
            "the flight's top on the landing"
        );
        assert!(
            at(f1, v(0, 2_800_000, 4_500_000)),
            "within CLEAR of its top end"
        );
        assert!(
            at(f0, v(340_000, 0, 500_000)),
            "the flight's foot on the floor"
        );
        assert!(at(f0, v(0, 0, -600_000)), "within CLEAR of its foot end");
        // Under the flight: where it is 1.4 m up, a body standing there meets a body on it, so it is still a stair;
        // where it is 2.5 m up, over a standing body's height and more than half its width and half CLEAR in plan from
        // where it is 1.8 m up, it is not (whether a body may stand there is the floor's patch's to say, cut round the
        // flight's solids).
        assert!(
            at(f0, v(0, 0, 2_000_000)),
            "the floor under the flight's middle"
        );
        assert!(
            !at(f0, v(0, 0, 3_600_000)),
            "the floor under the flight's top"
        );
    }

    /// #4072 (the old-town arcade shops' bookshelves): a porch front 9 m wide steps down from the floor to the ground
    /// along z = 0, the shop's floor behind it at z < 0. A place 3 m inside the shop is no doorway (it was: within
    /// 4.85 m of the step's short line); the step's own band on the floor and on the ground still is, and a doorway's
    /// band keeps its width.
    #[test]
    fn a_wide_steps_doorway_is_its_own_edge() {
        let (ground, f0, f1) = (id(2), id(3), id(4));
        let step = link(
            5,
            Kind::Step,
            [f0, ground],
            9_000_000,
            [
                end(f0, -4_300_000, 4_300_000, 0, -300_000),
                end(ground, -4_300_000, 4_300_000, 0, 400_000),
            ],
            vec![v(0, 0, -300_000), v(0, 0, 400_000)],
        );
        let door = link(
            6,
            Kind::Doorway,
            [f0, f1],
            1_000_000,
            [
                end(f0, -200_000, 200_000, 0, -10_300_000),
                end(f1, -200_000, 200_000, 0, -9_700_000),
            ],
            vec![v(0, 0, -10_300_000), v(0, 0, -9_700_000)],
        );
        let b = [building(&[(f0, 0), (f1, 0)], vec![step, door])];
        let at = |node, p| in_passage(&b, &[], ground, node, p);
        assert!(
            !at(f0, v(-2_000_000, 0, -3_000_000)),
            "the shop behind the porch"
        );
        assert!(
            !at(f0, v(0, 0, -1_200_000)),
            "behind the step's line, past its band"
        );
        assert!(
            at(f0, v(-2_000_000, 0, -800_000)),
            "the step's band on the floor"
        );
        assert!(
            at(f0, v(4_400_000, 0, -300_000)),
            "the step's band at its end"
        );
        assert!(
            at(ground, v(3_000_000, 0, 900_000)),
            "the step's band on the ground"
        );
        // A doorway's band: 0.8 m across its line keeps half its width and half CLEAR (0.85 m); 0.9 m is past it.
        assert!(
            at(f0, v(800_000, 0, -10_000_000)),
            "beside the doorway's line"
        );
        assert!(
            !at(f0, v(900_000, 0, -10_000_000)),
            "past the doorway's band"
        );
    }
}

#[cfg(test)]
#[path = "town_local_tests.rs"]
mod local_tests;

#[cfg(test)]
mod start_classes_tests {
    use super::*;

    /// One class's geometry as plain values: every piece, the layout, the terrain flags, the open squares, the
    /// buildings' order, what each building knows and reaches, the joined ones, and where each link is.
    fn shape(g: &Geometry) -> [String; 7] {
        let b = &g.basis;
        [
            format!(
                "{:?}",
                g.surfaces
                    .iter()
                    .map(|(id, s)| (*id, format!("{:?}", s.pieces())))
                    .collect::<Vec<_>>()
            ),
            format!("{} {:?}", b.layout.count, b.layout.squares),
            format!("{:?}", b.flags),
            format!(
                "{:?}",
                b.open
                    .squares
                    .iter()
                    .map(|(k, p)| (*k, format!("{p:?}")))
                    .collect::<Vec<_>>()
            ),
            format!(
                "{:?}",
                g.buildings.iter().map(|b| b.thing).collect::<Vec<_>>()
            ),
            format!("{:?} {:?} {:?}", b.known, b.reach, b.joined),
            format!("{:?}", g.link_at),
        ]
    }

    /// #7650: the digest of Eden's walk map as a start builds it (on the start's threads): its pieces, layout, flags,
    /// open squares, buildings, joins and links, and each building's links (the steps between floors among them). Two
    /// builds that print the same digest built the same walk map. Needs the exported Eden facts;
    /// `cargo test -p sim --release --lib eden_walk_map_digest -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the exported Eden facts file"]
    fn eden_walk_map_digest() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../.local/import-eden/eden-2026.facts.json"
        );
        let text = std::fs::read_to_string(path).expect("the Eden facts");
        let imported = import_eden::load(&text).unwrap();
        let ground = imported.nodes["ground"];
        let header = import_eden::header(imported.nodes["world"], &imported.rules).unwrap();
        let next = imported.tree.to_state().next;
        let doors = Doors::new(header, imported.rules, next);
        let (town, _) =
            Town::with_planner_on(imported.tree, ground, doors, crate::ground::START_THREADS)
                .unwrap();
        let geometry = Geometry {
            map: town.map.clone(),
            surfaces: town.surfaces.clone(),
            buildings: town.buildings.clone(),
            basis: town.basis.clone(),
            link_at: town.link_at.clone(),
            passages: town.passages.clone(),
            square_pieces: town.square_pieces.clone(),
        };
        let mut all = shape(&geometry).join("\n");
        all.push_str(&format!(
            "{:?}",
            town.buildings.iter().map(|b| &b.links).collect::<Vec<_>>()
        ));
        let d = replica::ids::sha256(all.as_bytes());
        let hex: String = d.iter().map(|b| format!("{b:02x}")).collect();
        println!("walk map digest {hex} ({} bytes)", all.len());
    }

    /// [`shape`] of `size`'s geometry in `town`: a prepared class's, or the standard class's (the town's own fields).
    fn shape_of(town: &Town, size: Size) -> [String; 7] {
        if size != Size::Standard {
            return shape(&town.classes[&size]);
        }
        shape(&Geometry {
            map: town.map.clone(),
            surfaces: town.surfaces.clone(),
            buildings: town.buildings.clone(),
            basis: town.basis.clone(),
            link_at: town.link_at.clone(),
            passages: town.passages.clone(),
            square_pieces: town.square_pieces.clone(),
        })
    }

    /// S12: a world's start cuts each class once on its threads, beside the standard cut, and copies it to the
    /// planner; both towns hold the geometry the old path gave (one thread, then [`Town::prepare_classes`] on each).
    #[test]
    fn classes_cut_with_the_towns_equal_the_old_path() {
        const NAMES: [&str; 7] = [
            "pieces",
            "layout",
            "flags",
            "open squares",
            "buildings",
            "known reach joined",
            "link_at",
        ];
        let classes = [Size::Standard, Size::Large, Size::Giant];
        for seed in [1, 7] {
            let towns = |new: bool| {
                let facts = testworld::generate(seed, 0).unwrap();
                let imported = import_eden::load(&facts.text).unwrap();
                let root = imported.nodes["world"];
                let ground = imported.nodes["ground"];
                let header = import_eden::header(root, &imported.rules).unwrap();
                let next = imported.tree.to_state().next;
                let doors = Doors::new(header, imported.rules, next);
                if new {
                    Town::with_planner_classes_on(
                        imported.tree,
                        ground,
                        doors,
                        crate::ground::START_THREADS,
                        classes,
                    )
                    .unwrap()
                } else {
                    let (mut town, mut planner) =
                        Town::with_planner_on(imported.tree, ground, doors, 1).unwrap();
                    town.prepare_classes(classes).unwrap();
                    planner.prepare_classes(classes).unwrap();
                    (town, planner)
                }
            };
            let (old, new) = (towns(false), towns(true));
            for (which, a, b) in [("town", &old.0, &new.0), ("planner", &old.1, &new.1)] {
                assert_eq!(
                    a.classes.keys().collect::<Vec<_>>(),
                    b.classes.keys().collect::<Vec<_>>(),
                    "seed {seed} {which}: the classes"
                );
                for size in classes {
                    let (x, y) = (shape_of(a, size), shape_of(b, size));
                    assert!(x[4] != "[]", "seed {seed} has buildings");
                    for (k, (x, y)) in x.iter().zip(&y).enumerate() {
                        assert!(
                            x == y,
                            "seed {seed} {which} {size:?}: the {} differ",
                            NAMES[k]
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod shared_ground_tests {
    use super::*;
    use crate::ground::scene::F_SOLIDS;
    use replica::effects::{Body as EffectBody, Change, ChangeRec, Effect, Envelope, Rest};
    use replica::ids::Scope;
    use replica::world_model::Audience;

    fn id(n: u64) -> Id {
        Id::new(Scope([95; 16]), n).unwrap()
    }

    /// The nodes whose surface `a` and `b` hold as one cut, not two copies.
    fn shared(a: &Town, b: &Town) -> BTreeSet<Id> {
        let one = |(n, s): (&Id, &Surface)| b.surfaces.get(n).is_some_and(|o| s.same_cut(o));
        a.surfaces
            .iter()
            .filter(|e| one(*e))
            .map(|(n, _)| *n)
            .collect()
    }

    /// M15 (#5514): the clock's, the planner's and the build check's towns hold one copy of the ground (each node's
    /// surface, the route map's pieces, the terrain). An edit that cuts a building's floors again, installed in all
    /// three as a world installs it, gives them its floors as cut again; the pieces it writes are copied for the town
    /// that writes them, and nothing else stops being shared.
    #[test]
    fn the_three_towns_hold_one_ground_and_an_edit_copies_only_what_it_cuts() {
        let facts = testworld::generate(1, 200).unwrap();
        let imported = import_eden::load(&facts.text).unwrap();
        let root = imported.nodes["world"];
        let ground = imported.nodes["ground"];
        let header = import_eden::header(root, &imported.rules).unwrap();
        let next = imported.tree.to_state().next;
        let doors = Doors::new(header, imported.rules, next);
        let (mut town, mut planner) =
            Town::with_planner_on(imported.tree, ground, doors, 1).unwrap();
        let mut check = town.duplicate();
        let all: BTreeSet<Id> = town.surfaces.keys().copied().collect();
        assert!(all.len() > 1, "the test world has floors");
        for other in [&planner, &check] {
            assert_eq!(shared(&town, other), all, "every node's surface is one cut");
            assert_eq!(
                town.map.pieces_not_shared_with(&other.map),
                Vec::<Id>::new(),
                "the map's pieces are one copy"
            );
            let (t, o) = (&town.basis.open.terrain, &other.basis.open.terrain);
            assert_eq!(
                t.as_ref().map(Arc::as_ptr),
                o.as_ref().map(Arc::as_ptr),
                "one terrain"
            );
        }

        // A creator's edit: a thing with solids on a building's floor grows into a wall across it.
        let tree = &town.tree;
        let solid_on = |f: Id| {
            let mut stack: Vec<_> = tree.handle(f).into_iter().collect();
            while let Some(h) = stack.pop() {
                for &c in tree.children(h).unwrap_or(&[]) {
                    let n = tree.node(c)?;
                    if n.fields().contains_key(&F_SOLIDS) {
                        return Some(n.id());
                    }
                    stack.push(c);
                }
            }
            None
        };
        let node = town
            .buildings
            .iter()
            .filter(|b| b.thing != ground)
            .find_map(|b| b.floors.keys().find_map(|&f| solid_on(f)))
            .expect("a thing with solids on a floor");
        let wall = [0u64, 0, 4_000, 500, 0, 0, 1_500, 5, 0];
        let e = Effect {
            envelope: Envelope {
                sequence: town.doors.next,
                at: 0,
                cause: Cause::Intent(id(9_000)),
                actor: Actor::Creator(id(9_001)),
                audience: Audience::Everyone,
                node,
            },
            body: EffectBody::Changes(vec![ChangeRec {
                change: Change::Set {
                    node,
                    field: F_SOLIDS,
                    to: Value::Array(vec![Value::Array(
                        wall.iter().map(|&v| Value::Uint(v)).collect(),
                    )]),
                    by: None,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        };
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(town.doors.header.hash().to_bytes())),
            (2, Value::Array(vec![e.to_value()])),
        ])))
        .unwrap();
        let part = Part::read(&bytes).unwrap();
        let (base, header, versions, basis) = (
            town.tree.frozen(),
            town.doors.header.clone(),
            town.versions.clone(),
            town.basis(),
        );
        let r = Town::rebuild(base, &header, ground, &versions, &basis, &part).unwrap();
        assert!(!r.whole(), "only the building is cut again");
        let cut: BTreeSet<Id> = match &r.fresh {
            Fresh::Buildings(bs) => bs.iter().flat_map(|(_, f)| f.keys().copied()).collect(),
            _ => panic!("a building read again"),
        };
        let before: BTreeMap<Id, Surface> = town.surfaces.clone();
        let (live, worker) = r.into_pair();
        let third = live.copy();
        for (t, r) in [
            (&mut town, live),
            (&mut planner, worker),
            (&mut check, third),
        ] {
            t.install(r, &part)
                .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
        }
        let all: BTreeSet<Id> = town.surfaces.keys().copied().collect();
        for other in [&planner, &check] {
            assert_eq!(
                shared(&town, other),
                all,
                "after the edit, still one cut of each node"
            );
        }
        for (n, s) in &town.surfaces {
            let kept = before.get(n).is_some_and(|b| b.same_cut(s));
            assert_eq!(
                !kept,
                cut.contains(n),
                "{}: only the floors cut again are new",
                show(*n)
            );
        }
        // The map's pieces each town holds apart: the re-cut floors' own (each map puts them on itself). A doorway the
        // edit wrote onto the open ground changes only that piece's portals, which are the map's own (M21, #5558),
        // never the shape it shares. Nothing on any other node.
        let apart = town.map.pieces_not_shared_with(&planner.map);
        assert_eq!(apart, town.map.pieces_not_shared_with(&check.map));
        let pieces = town.map.counts().0;
        let on_ground = apart.iter().filter(|&&n| n == ground).count();
        assert!(
            apart.iter().all(|n| *n == ground || cut.contains(n)),
            "only the re-cut floors' and the open ground's pieces are copied"
        );
        assert!(
            on_ground * 20 < pieces,
            "{on_ground} of the map's {pieces} pieces copied on the open ground"
        );
        println!(
            "M15: {} of {pieces} pieces held apart after the edit ({on_ground} on the open ground)",
            apart.len()
        );
    }

    /// M21 (#5558): routes found in the clock's town fill its caches (route lengths across a piece, a piece's
    /// triangles' neighbours) and copy no piece the other towns share.
    #[test]
    fn routes_found_in_one_town_copy_no_shared_piece() {
        let facts = testworld::generate(1, 200).unwrap();
        let imported = import_eden::load(&facts.text).unwrap();
        let root = imported.nodes["world"];
        let ground = imported.nodes["ground"];
        let header = import_eden::header(root, &imported.rules).unwrap();
        let next = imported.tree.to_state().next;
        let doors = Doors::new(header, imported.rules, next);
        let (mut town, planner) = Town::with_planner_on(imported.tree, ground, doors, 1).unwrap();
        let check = town.duplicate();
        // A point inside each piece of the open ground: its first triangle's middle (µm).
        let (pieces, ..) = town.map.counts();
        let spots: Vec<Spot> = (0..pieces as u32)
            .filter(|&q| town.map.patch_of(q).node == ground)
            .filter_map(|q| {
                let pc = town.map.piece(q);
                let t = pc.triangles.first()?;
                let v = |k: usize| pc.vertices[t[k] as usize];
                let mid = |a: usize| (0..3).map(|k| i64::from(v(k)[a])).sum::<i64>() * 1000 / 3;
                town.map.spot(ground, Vec3::new(mid(0), mid(1), mid(2)))
            })
            .collect();
        assert!(spots.len() > 20, "the open ground has pieces");
        let mut found = 0;
        for k in 0..40 {
            let (a, b) = (
                spots[k * 7 % spots.len()],
                spots[(k * 13 + 5) % spots.len()],
            );
            found += usize::from(town.map.route(&town.tree, a, b, crate::routes::ALL).is_ok());
        }
        assert!(found > 20, "{found} of 40 routes found");
        for other in [&planner, &check] {
            assert_eq!(
                town.map.pieces_not_shared_with(&other.map),
                Vec::<Id>::new(),
                "the routes copied no shared piece"
            );
        }
    }
}

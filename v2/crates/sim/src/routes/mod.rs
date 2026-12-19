//! Routes with ability masks (Engine v2 N5, #2653): how a body gets from here to there, as a chain of patches
//! (N3's walkable ground, `crate::ground`) and links (N4's doors, stairs and ladders, `crate::links`).
//!
//! - **The map.** Every piece of every patch a world holds for today's walking body: each floor of each building, in
//!   the building's frame, and each 16 m square of the open ground, in the ground's frame. A piece's portals are where
//!   a body leaves it: a link's end on it, or the stretch of a square's edge it shares with a piece of the next
//!   square (one portal for the whole stretch). A link joins the portals at its two ends, as N4 reads them
//!   ([`Building::read_on`], with the open ground): each end is a portal of the piece it lies on, and an end on the
//!   open ground one of each square it crosses. A doorway to the open ground is such a link, one end on the
//!   building's floor and the other on the ground's squares.
//! - **Coarse.** A search (A*, the heuristic the straight distance in the ground's frame) over portals: within a
//!   piece, from each portal to each other; across a link, from one end to the other, never straight back across
//!   the link just crossed. The distance between two portals of one piece is its line inside the piece (below),
//!   computed on first use and cached with the piece; the start's leg to a portal of its piece, and a portal's leg to
//!   the goal on the goal's piece, are lines inside the piece too (#6717), never straight through what stands on it.
//! - **Fine.** Inside one piece, done as a walker enters it, the shortest line on the piece (#5595): straight where
//!   the two ends walk straight to each other (a walk across the triangles the segment passes, exact integer side
//!   tests). Else a search over its triangles by the distance between their middles and string pulling (the funnel)
//!   through that chain, which is the shortest line on a piece with no hole, where there is one chain. On a piece with
//!   a hole, the shorter of that and an A* over the piece's turning corners (where its edge turns by more than a half
//!   turn, kept with the piece), each leg a straight walk; equal costs go by the corners' coordinates, and both
//!   searches run from the lower end, so a walk and its reverse are one line. A point where a hole touches the
//!   piece's edge has no width and nothing walks through it: it is a corner for each fan of triangles round it, and
//!   a walk that reaches a vertex goes on only within the fan it came in by. A body started on such a point (rounded
//!   or pushed onto it) leaves into the fan on its own side, given by its place in µm ([`Map::route_from`]); with no
//!   side, into any. A route carries the first piece's line;
//!   the rest is cut as the body goes. The line treats the body as a point, which is right here: the patch is the
//!   ground already shrunk by the body's radius.
//! - **Ability masks.** A link needs bits ([`HANDS`], [`CLIMB`], [`WADE`], [`SWIM`]) and a body has bits; a body
//!   uses a link only when it has every bit the link needs. A ladder needs hands and climb. A shut door needs hands
//!   besides, read from the door's field when the route is asked for (N4: open or shut is the door's, never the
//!   link's).
//! - **Water** (N11c, #3218). The open ground's water patches (N11b's wading ground and water, `OpenGround::cut_water`)
//!   are pieces of the map too, mapped after everything dry so a dry body's pieces, portals and links keep their
//!   numbers. Where two pieces of different grounds share a stretch of edge, a shore link joins them, its two ends that
//!   stretch: dry ground to wading ground a [`Kind::Wade`] (needs [`WADE`]), wading ground or dry ground to water a
//!   [`Kind::Swim`] (needs [`SWIM`]); wet pieces of one ground share plain portals. Crossing a shore costs the height
//!   between its ends. A body never comes to a shore whose move it lacks, so its search is the one it had before the
//!   water was mapped, and a route into water it may not use is refused by name (`link-needs-wade`,
//!   `link-needs-swim`); but any body may cross a shore out of the water, so none is stranded in it. [`Map::spot`]
//!   finds dry ground only; [`Map::spot_for`] the ground a body may stand on ([`may_stand`]). A start and goal on one
//!   piece are the line inside it, unless a body that may wade or swim has a shorter way out across a shore and back.
//! - **Versions.** A route carries the node, square and version of each patch it crosses, so a later reader can tell
//!   a route cut on a patch since rebuilt (G3, #2760). The tree keeps no per-node version yet, so the map is given
//!   one per node, as N3's cache is.
//! - **Replacing a building** (#3276). After an edit inside a building, [`Map::replace`] takes off the pieces of its
//!   floors and the portals of its links (on the open ground's pieces too) and puts on the building as read again;
//!   nothing else is cut or read. Piece and portal numbers are never reused, so a map replaced in place numbers its
//!   pieces differently from one built whole, and its routes are otherwise the same.
//! - **Ties** (#5602). The same ground answers the same however it got there: after edits, after a restart and built
//!   whole. No tie is broken by a piece's or a link's number, which a square cut again or a building read again
//!   changes. A spot ([`Map::spot_for`]): the nearest in height, then the drier ground (a body on a shore's line is
//!   ashore), then the square first in `squares_at`' order. A spot near ([`Map::spot_near`]): the nearest, then that
//!   square order. A link's end on the open ground meets its nearest dry piece, its own square's before the one beside.
//!   A refusal's link: the nearest the goal, then the least id. Two pieces of one square and one ground keep their
//!   order however the square was cut, so only that tie falls to the number.
//! - **No route.** A named refusal, `no-route`, naming the link that failed and why: the first link this body
//!   cannot use on the route a body with every ability would take, or, when there is none either, of the links the
//!   search came to and could not use, the one whose far end is nearest the goal.
//!
//! - **Sizes** (B12, #2743). A map is built for one size class (`replica::kinds::sizes::Size`), its ground cut for
//!   that class's radius, and every route it gives carries the class. A link narrower than the class's body with its
//!   clearance (twice the radius plus [`MARGIN`]) is `link-too-narrow` whatever else stops it, and a body refused
//!   there is told the link, its door and both widths. A floater routes as a walker of its class.
//!
//! Not here: re-routing on edits (G3), other walkers as cost, who may pass (F6), a gait's speed as cost (a route is
//! the shortest, not the quickest), walking a shore link (the walk's,
//! `crate::walk::town`, #3225, reading [`Map::shore`]). Ground
//! cover (Eden's footpaths, lawns, shores and piers) needs nothing here: N3 cuts it as open ground.

// The repeat rule (K12, v2/clippy.toml): the distance and patch maps are lookups on the search's hot path, never
// iterated, so their order reaches no route.
#![allow(clippy::disallowed_types)]

pub mod way;

use crate::gaits::Ground;
use crate::ground::scene::Xform;
use crate::ground::scene::{FLOOR, xform_to};
use crate::ground::sizes::too_narrow;
use crate::ground::{MARGIN, OpenGround, Piece, SQUARE, Wet};
use crate::links::{
    Building, END_ON_EDGE, End, F_OPEN, Kind, Link, Open, floor_joins_on, ground_doors, shore_id,
};
use replica::effects::Refusal;
use replica::encode::Value;
use replica::ids::Id;
use replica::kinds::sizes::Size;
use replica::pose::Vec3;
use replica::tree::Tree;
use replica::world_model::{plain, show};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};
use std::sync::{Arc, OnceLock};

/// What a body has, and what a link needs: one bit each.
pub type Mask = u8;
pub const HANDS: Mask = 1;
pub const CLIMB: Mask = 2;
pub const WADE: Mask = 4;
pub const SWIM: Mask = 8;
/// Every ability.
pub const ALL: Mask = HANDS | CLIMB | WADE | SWIM;

/// Each bit's refusal when a body lacks it, in the order they are checked.
const LACKS: [(Mask, &str); 4] = [
    (HANDS, "link-needs-hands"),
    (CLIMB, "link-needs-climb"),
    (WADE, "link-needs-wade"),
    (SWIM, "link-needs-swim"),
];

/// What a link's move needs of a body (a shut door needs hands besides).
pub fn needs(kind: Kind) -> Mask {
    match kind {
        Kind::Ladder => HANDS | CLIMB,
        Kind::Doorway | Kind::Stairs | Kind::Ramp | Kind::Step | Kind::Boarding => 0,
        Kind::Wade => WADE,
        Kind::Swim => SWIM,
    }
}

/// Whether a body with abilities `has` may stand on `ground`: dry ground always, wading ground with wading, water with
/// swimming.
pub fn may_stand(ground: Ground, has: Mask) -> bool {
    match ground {
        Ground::Dry => true,
        Ground::Wading => has & WADE != 0,
        Ground::Water => has & SWIM != 0,
    }
}

/// How far two edges may lie apart and still be one shore, mm (the grid's rounding).
const SHORE_OFF: i64 = 2;
/// The shortest stretch of edge two pieces share that is a portal or a shore, mm.
const SHORE_MIN: i64 = 10;

/// A shore link as [`Map::shore`] reads it: its kind, its two pieces (the drier first) and its edge's ends, mm.
pub type ShoreOf = (Kind, [u32; 2], [i64; 2], [i64; 2]);
/// A patch by its node and, on the open ground, its square.
type PatchKey = (Id, Option<(i32, i32)>);
/// A stretch of a square's edge a piece lies along: from, to (mm), the square, the piece.
type Stretch = (i64, i64, (i32, i32), u32);
/// A link a search came to and could not use: the link, why, and how near its far end is to the goal (mm).
type Failed = (u32, &'static str, i64);

/// Where a portal is, for breaking ties (#5963): its middle in the ground's frame, then its two ends on the plan, mm.
type Key = ([i64; 3], [i64; 2], [i64; 2]);

/// How far a doorway's end may lie off a piece and still be its portal, mm: the grid's rounding, and a modelled floor
/// that stops short of its wall's inner face (the Mars campus's Mimos: its end lies 50 mm off the floor).
const MEET_OFF: i64 = 60;

/// How far a route's aim at a square's edge keeps from the ends of the stretch two pieces share there, mm (#6145): a
/// walker's line [`View::round`](crate::walk::town::View) moves its corners out that far, so a walker aiming beside
/// a pond's or a wall's corner still passes it.
const AIM_OFF: i64 = 200;

/// How far a route's aim keeps from a portal's end where something stands, where the measured line passes that end
/// (#6183), mm: aimed [`AIM_OFF`] from such an end, one of #6037's walks in Eden turned back and forth beside it and
/// did not arrive. Aimed at the portal's middle instead (#6172), those 1,000 walks ran 54 m further in all.
const STAND_OFF: i64 = 1_000;

const NONE: u32 = u32::MAX;
/// In a search's `via`: reached across a link (its index below this bit), not across a piece.
const LINK: u32 = 1 << 31;

/// A patch as a route carries it: its node, the open ground's square when it is one, and the version it was cut at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchAt {
    pub node: Id,
    pub square: Option<(i32, i32)>,
    pub version: u64,
}

/// A piece on one map: where it is, with the version its node had when it was cut (the map's own, written in place),
/// its portals and the route lengths found across it (the map's own: shared with the maps cloned from this one until
/// one writes them, M21, #5558), and its shape, shared by the maps cloned from this one and never written (M15, #5514).
#[derive(Clone)]
struct PieceRec {
    at: PatchAt,
    portals: Arc<Vec<u32>>,
    /// Portal to portal, the line's length inside this piece, mm: filled on first use.
    dist: Option<Arc<HashMap<(u32, u32), u32>>>,
    body: Arc<PieceBody>,
}

impl std::ops::Deref for PieceRec {
    type Target = PieceBody;
    fn deref(&self) -> &PieceBody {
        &self.body
    }
}

struct PieceBody {
    frame: u32,
    piece: Piece,
    /// The water a wet piece of the open ground is of (its index in the scene's waters).
    water: Option<u32>,
    /// Per triangle (counter-clockwise), the triangle across each edge `k` (vertex `k` to `k + 1`), or `NONE`: built
    /// on first use from the triangles alone, so the first map that builds it gives it to every map that shares it.
    adj: OnceLock<Vec<[u32; 3]>>,
    /// Per triangle, its box (x min, z min, x max, z max, mm, the piece's frame): [`Map::locate`] and [`Map::gap`] skip
    /// a triangle whose box `p` is not in or near (S7, [`bounds_of`]).
    bounds: Vec<[i64; 4]>,
    /// Its turning corners and which of them see each other (#5595, [`Map::corner_line`]): built on first use from the
    /// triangles alone, as `adj` is, so the first map that builds them gives them to every map that shares them.
    corners: OnceLock<Corners>,
}

/// A piece's turning corners (#5595), in the order of their coordinates, and for each the corners it sees: those a
/// straight walk joins it to on the piece, the walk touching both corners on their outer side (a shortest line bends
/// round a corner, never into it), each with its length, µm.
#[derive(Default)]
struct Corners {
    list: Vec<Corner>,
    seen: Vec<Vec<(u32, i64)>>,
}

impl PieceRec {
    fn new(at: PatchAt, body: PieceBody) -> PieceRec {
        PieceRec {
            at,
            portals: Arc::default(),
            dist: None,
            body: Arc::new(body),
        }
    }
}

/// A corner where a piece's edge turns by more than a half turn (#5595): the corner of a pond, a bench or a wall cut
/// out of it, where a shortest line inside the piece may bend. Its point (mm, the piece's frame), its fan of the
/// triangles that have a corner there ([`fan_at`]: one of several where two parts of the edge touch at the point), and
/// the edge's points before and after it in that fan (none where the fan's edge is not one stretch in and one out).
#[derive(Clone)]
struct Corner {
    at: [i64; 2],
    tris: Vec<u32>,
    turn: Option<([i64; 2], [i64; 2])>,
}

impl Corner {
    /// Whether a straight line from `p` may bend round this corner: the edge on both sides of it lies on one side of
    /// the line through `p` and it (or on the line). Where it does not, any line through the corner from `p` is cut
    /// short by going straight on, so no shortest line bends there.
    fn rounds(&self, p: [i64; 2]) -> bool {
        self.turn.is_none_or(|(a, b)| {
            i128::from(cross(p, self.at, a).signum()) * i128::from(cross(p, self.at, b).signum())
                >= 0
        })
    }
}

/// Where a straight walk starts (#5595, [`Map::sees`]): in a triangle that holds the point, or at a corner of the
/// triangles listed.
#[derive(Clone, Copy)]
enum Start<'c> {
    In(u32),
    At(&'c [u32]),
}

/// The line inside a piece, as given, with what was weighed for it (#5595, [`Map::line_probe`]).
#[doc(hidden)]
#[derive(Clone, Debug, Default)]
pub struct LineProbe {
    /// The line given (mm, the piece's frame).
    pub line: Vec<[i64; 2]>,
    /// The corner search's line: none on a piece with no hole, or where the ends walk straight to each other.
    pub corner: Option<Vec<[i64; 2]>>,
    /// The line through today's chain of triangles: none where the ends walk straight to each other.
    pub chain: Option<Vec<[i64; 2]>>,
    /// Straight walks tested.
    pub walks: u32,
    /// Triangles and corners taken from the two searches' queues.
    pub pops: u32,
    /// The piece's turning corners.
    pub corners: usize,
}

/// Where a body leaves a piece: a segment (mm, x and z in the piece's frame) on one piece, or on two (a square's
/// edge, both in the ground's frame), or a link's end.
#[derive(Clone)]
struct Portal {
    pieces: [u32; 2],
    a: [i64; 2],
    b: [i64; 2],
    /// Its middle in the ground's frame, mm.
    world: [i64; 3],
    link: u32,
    side: u8,
}

impl Portal {
    fn mid(&self) -> [i64; 2] {
        [(self.a[0] + self.b[0]) / 2, (self.a[1] + self.b[1]) / 2]
    }
}

#[derive(Clone)]
struct LinkRec {
    id: Id,
    kind: Kind,
    door: Option<Id>,
    blocked: Option<&'static str>,
    /// The doorway's or the flight's width, µm (0 when not known).
    width: i64,
    /// The portals at each end.
    ends: [Vec<u32>; 2],
    /// Crossing it, mm.
    cost: u32,
    /// Replaced with its building ([`Map::replace`]): no portals, never read.
    gone: bool,
}

/// What of the map a building put there: its floors, its links, and its ends that lie on no piece.
#[derive(Clone, Default)]
struct Owned {
    floors: Vec<Id>,
    links: Vec<u32>,
    elsewhere: usize,
}

/// A link of the map as a reader sees it.
#[derive(Clone, Copy, Debug)]
pub struct LinkInfo {
    pub id: Id,
    pub kind: Kind,
    /// A door stands in it.
    pub door: bool,
    /// Why it cannot be crossed, if it cannot.
    pub blocked: Option<&'static str>,
    /// How many portals each end has.
    pub ends: [usize; 2],
    /// The piece each end's first portal lies on.
    pub pieces: [Option<u32>; 2],
}

/// Where a body stands: a piece of the map and a point on it (mm, the piece's frame).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub piece: u32,
    pub at: [i64; 3],
}

/// One step of a route: across a piece of a patch, or across a link by its move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hop {
    Patch { at: PatchAt, piece: u32 },
    Link { id: Id, kind: Kind },
}

/// A route: the chain of patches and links, the first piece's line, and what the search cost.
#[derive(Clone, Debug)]
pub struct Route {
    /// The size class it was cut for.
    pub size: Size,
    pub hops: Vec<Hop>,
    /// The first piece's line, from the start to where the body leaves it (or the goal), mm in its frame.
    pub first_line: Vec<[i64; 2]>,
    /// The portals crossed, each where the walker aims at it (where the measured line crosses it, or its middle, #6145)
    /// in the ground's frame, mm, from start to goal.
    pub waypoints: Vec<[i64; 3]>,
    /// Its length by the coarse search, mm.
    pub length: u64,
    /// The portals the search crossed, in order, each with the piece (or `LINK` and the link) it was reached across;
    /// none for a line inside one piece. What [`Map::walked`] measures by.
    pub crossed: Vec<(u32, u32)>,
    /// Portals taken from the search's queue.
    pub searched: u32,
}

impl Route {
    /// Each patch the route crosses, with its version, in order.
    pub fn patches(&self) -> Vec<PatchAt> {
        self.hops
            .iter()
            .filter_map(|h| match h {
                Hop::Patch { at, .. } => Some(*at),
                Hop::Link { .. } => None,
            })
            .collect()
    }
}

/// The map of a world's walkable ground and links for one size class.
#[derive(Clone)]
pub struct Map {
    /// The size class its ground is cut for.
    pub size: Size,
    frames: Vec<Xform>,
    /// Each piece, its body shared by the maps cloned from this one (M15, #5514): the clock's, the planner's and the
    /// build check's towns hold one copy of the ground, and no map writes it. Its version, portals and route lengths
    /// are the map's own; the last two are written only through [`Arc::make_mut`] (M21, #5558).
    pieces: Vec<PieceRec>,
    portals: Vec<Portal>,
    links: Vec<LinkRec>,
    by_patch: HashMap<PatchKey, Vec<u32>>,
    /// Each building read, by its thing: what it put on the map.
    owned: HashMap<Id, Owned>,
    /// Buildings whose links could not be read, with why.
    pub unread: Vec<(Id, String)>,
    /// Doorway ends (or, on the open ground, an end's part in one square) that lie on no piece (left out).
    pub meets_elsewhere: usize,
    /// The map's own scratch, for its `&mut self` searches ([`Map::route`]).
    scratch: Scratch,
    /// Each piece's part for a body with hands ([`Map::parts`]), found on first need and dropped when the map changes
    /// ([`Map::replace`], [`Map::replace_squares`]): [`Map::may_reach`] (#4072).
    hands_parts: std::sync::OnceLock<Vec<u32>>,
    /// Where each held body's rise asked of ends on this map (#8000, `crate::edit::safety`), found on first need. Shared by
    /// the maps cloned from this one, and a map that changes takes a new one, as it drops `hands_parts`.
    pub(crate) rises: Arc<crate::edit::safety::Rises>,
}

/// One dry triangle of a node, µm: its corners (x and z, counter-clockwise), its box (least x and z, most x and z), its
/// piece's height and its piece.
struct DryTri {
    corners: [[i64; 2]; 3],
    bounds: [i64; 4],
    y: i64,
    piece: u32,
}

impl DryTri {
    /// Whether `p` lies on the inner side of every side by `least` or more: 0 takes its edges in.
    fn holds(&self, p: [i64; 2], least: i128) -> bool {
        let (v, b, w) = (&self.corners, &self.bounds, p.map(i128::from));
        b[0] <= p[0]
            && b[1] <= p[1]
            && p[0] <= b[2]
            && p[1] <= b[3]
            && (0..3).all(|k| {
                let (a, b) = (v[k].map(i128::from), v[(k + 1) % 3].map(i128::from));
                (b[0] - a[0]) * (w[1] - a[1]) - (b[1] - a[1]) * (w[0] - a[0]) >= least
            })
    }
}

/// The dry triangles of a node near a place ([`Map::ground_in`]).
pub(crate) struct GroundIn {
    tris: Vec<DryTri>,
    /// The box it was read for: no point outside it is asked.
    around: [i64; 4],
    /// The triangle the last point asked of lay inside: the next one is mostly beside it.
    last: std::cell::Cell<usize>,
    /// How many points were asked, and, past [`GroundIn::FEW`], the triangles by the cell of the box they reach.
    asked: std::cell::Cell<u32>,
    cells: std::cell::OnceCell<Vec<Vec<usize>>>,
    /// Whether there is water or wading ground in the squares (or floor) it was read from.
    pub(crate) water: bool,
}

impl GroundIn {
    /// The cells along each side of the box.
    const CELLS: i64 = 16;
    /// The points asked before the cells are made: a rise that steps off at once asks fewer.
    const FEW: u32 = 100;

    /// The piece that holds `p` (µm, x and z), its edges included, and its height: by the mover's rule, as
    /// [`Map::spot_exact`] finds it. None outside the box it was read for.
    pub(crate) fn at(&self, p: [i64; 2]) -> Option<(u32, i64)> {
        let [x0, z0, x1, z1] = self.around;
        if p[0] < x0 || p[1] < z0 || p[0] > x1 || p[1] > z1 {
            return None;
        }
        // A point inside a triangle lies in no other; one on an edge is the first's that has it.
        let of = |k: usize| self.tris.get(k).map(|t| (t.piece, t.y));
        if (self.tris.get(self.last.get())).is_some_and(|t| t.holds(p, 1)) {
            return of(self.last.get());
        }
        self.asked.set(self.asked.get().saturating_add(1));
        let holds = |k: &usize| self.tris.get(*k).is_some_and(|t| t.holds(p, 0));
        let k = if self.asked.get() <= Self::FEW {
            (0..self.tris.len()).find(holds)?
        } else {
            let cells = self.cells.get_or_init(|| self.by_cell());
            let [i, j] = self.cell(p);
            cells
                .get((i * Self::CELLS + j) as usize)?
                .iter()
                .copied()
                .find(holds)?
        };
        self.last.set(k);
        of(k)
    }

    /// The cell of the box holding `p`, or nearest it.
    fn cell(&self, p: [i64; 2]) -> [i64; 2] {
        let [x0, z0, x1, z1] = self.around;
        let of = |v: i64, a: i64, b: i64| {
            let wide = (b - a) / Self::CELLS + 1;
            ((v - a).div_euclid(wide)).clamp(0, Self::CELLS - 1)
        };
        [of(p[0], x0, x1), of(p[1], z0, z1)]
    }

    /// The triangles whose box reaches each cell, in their order.
    fn by_cell(&self) -> Vec<Vec<usize>> {
        let mut out = vec![Vec::new(); (Self::CELLS * Self::CELLS) as usize];
        for (k, t) in self.tris.iter().enumerate() {
            let b = t.bounds;
            let (lo, hi) = (self.cell([b[0], b[1]]), self.cell([b[2], b[3]]));
            for i in lo[0]..=hi[0] {
                for j in lo[1]..=hi[1] {
                    if let Some(c) = out.get_mut((i * Self::CELLS + j) as usize) {
                        c.push(k);
                    }
                }
            }
        }
        out
    }
}

/// What a search writes as it goes (N17b, #3255): its working state, and the lines it measured that the map had not
/// cached yet. One per thread, so searches on several threads share one map read-only ([`Map::route_in`]); what a
/// scratch found joins the map's caches by [`Map::keep`]. A cached value is the same however it was found (a piece's
/// triangles' neighbours; the line between two portals, measured from the lower-numbered one), so which thread found
/// it first changes no route.
#[derive(Clone, Default)]
pub struct Scratch {
    /// Per portal: (search stamp, cost so far, previous portal, how it was reached).
    seen: Vec<(u32, u32, u32, u32)>,
    /// Per portal: the stamp of the search that last took it from the queue.
    closed: Vec<u32>,
    stamp: u32,
    /// Pieces whose triangles' neighbours this scratch found, not yet kept by the map.
    adj: HashMap<u32, Vec<[u32; 3]>>,
    /// Lines between portals of a piece this scratch measured, not yet kept: (piece, lower portal, higher portal).
    dist: HashMap<(u32, u32, u32), u32>,
    /// Straight walks tested and search steps taken by lines inside pieces, counted for [`Map::line_probe`].
    walks: u32,
    pops: u32,
}

impl Scratch {
    /// Sized for a map of `portals` portals (and the goal).
    fn fit(&mut self, portals: usize) {
        if self.seen.len() != portals + 1 {
            self.seen = vec![(0, 0, NONE, NONE); portals + 1];
            self.closed = vec![0; portals + 1];
            self.stamp = 0;
        }
    }
}

fn sq(v: i64) -> i64 {
    v * v
}

fn len2(a: [i64; 2], b: [i64; 2]) -> i64 {
    (sq(b[0] - a[0]) + sq(b[1] - a[1])).isqrt()
}

fn len3(a: [i64; 3], b: [i64; 3]) -> i64 {
    (sq(b[0] - a[0]) + sq(b[1] - a[1]) + sq(b[2] - a[2])).isqrt()
}

fn mm(um: i64) -> i64 {
    (um + 500 * um.signum()) / 1000
}

/// The open ground's squares that hold the point `p` (mm), its own first. A point on a square's edge line belongs to
/// the square beyond it, but the square before it reaches that line too (its pieces include their edges): so on the
/// line, the square before it, and at a corner the other two round it, follow (#5594). Elsewhere only its own.
fn squares_at(p: [i64; 2]) -> impl Iterator<Item = (i32, i32)> {
    squares_by(p, SQUARE)
}

/// [`squares_at`] for a point in units of which a square's side is `side`: `SQUARE * 1000` for a point in µm.
fn squares_by(p: [i64; 2], side: i64) -> impl Iterator<Item = (i32, i32)> {
    let sq = (p[0].div_euclid(side) as i32, p[1].div_euclid(side) as i32);
    let (on_x, on_z) = (p[0].rem_euclid(side) == 0, p[1].rem_euclid(side) == 0);
    [
        (0, 0, true),
        (-1, 0, on_x),
        (0, -1, on_z),
        (-1, -1, on_x && on_z),
    ]
    .into_iter()
    .filter(|&(.., on)| on)
    .map(move |(di, dj, _)| (sq.0 + di, sq.1 + dj))
}

fn cross(o: [i64; 2], a: [i64; 2], b: [i64; 2]) -> i64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Where a walk from `s` to `t` (mm) crosses the portal `a`–`b`: where the straight line between them meets it, else
/// the portal's end that makes the way through it shorter.
fn crossing(a: [i64; 2], b: [i64; 2], s: [i64; 2], t: [i64; 2]) -> [i64; 2] {
    if let Some(c) = meets(a, b, s, t) {
        return c;
    }
    if len2(s, a) + len2(a, t) <= len2(s, b) + len2(b, t) {
        a
    } else {
        b
    }
}

/// Where the straight line from `s` to `t` (mm) meets the portal `a`–`b`, if it does.
fn meets(a: [i64; 2], b: [i64; 2], s: [i64; 2], t: [i64; 2]) -> Option<[i64; 2]> {
    let (ca, cb) = (i128::from(cross(s, t, a)), i128::from(cross(s, t, b)));
    let (ds, dt) = (i128::from(cross(a, b, s)), i128::from(cross(a, b, t)));
    // `a` and `b` on either side of the line s–t (or on it), and `s` and `t` on either side of the portal's.
    (ca != cb && ca * cb <= 0 && ds * dt <= 0).then(|| {
        let k = |u: i64, v: i64| u + (i128::from(v - u) * ca / (ca - cb)) as i64;
        [k(a[0], b[0]), k(a[1], b[1])]
    })
}

/// Where a straight walk from `p` past the corner `v` (mm) meets the portal `a`–`b`, moved along it away from `c`
/// (where the walk crossed it round the corner) far enough to pass the corner [`AIM_OFF`] clear, and kept that far
/// from the portal's ends (#6183); none where that walk misses the portal.
fn past_corner(
    a: [i64; 2],
    b: [i64; 2],
    p: [i64; 2],
    v: [i64; 2],
    c: [i64; 2],
) -> Option<[i64; 2]> {
    let pv = len2(p, v);
    if pv == 0 {
        return None;
    }
    // Far enough past the corner to reach any portal of the piece (a square is 16 m across).
    let far = |i: usize| p[i] + (v[i] - p[i]) * (4 * SQUARE / pv + 1);
    let x = meets(a, b, p, [far(0), far(1)])?;
    let l = len2(a, b);
    if l == 0 {
        return None;
    }
    let u = [b[0] - a[0], b[1] - a[1]];
    let away = (x[0] - c[0]) * u[0] + (x[1] - c[1]) * u[1];
    let d = AIM_OFF * len2(p, x) / pv * away.signum();
    Some(off_ends(
        a,
        b,
        [x[0] + u[0] * d / l, x[1] + u[1] * d / l],
        AIM_OFF,
    ))
}

/// The point `c` on the portal `a`–`b` (mm) moved along it to at least `off` from each end; the portal's middle
/// where it is shorter than twice that.
fn off_ends(a: [i64; 2], b: [i64; 2], c: [i64; 2], off: i64) -> [i64; 2] {
    let l = len2(a, b);
    if l <= 2 * off {
        return [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
    }
    let u = [i128::from(b[0] - a[0]), i128::from(b[1] - a[1])];
    let along = (i128::from(c[0] - a[0]) * u[0] + i128::from(c[1] - a[1]) * u[1]) / i128::from(l);
    let s = along.clamp(i128::from(off), i128::from(l - off));
    [
        a[0] + (u[0] * s / i128::from(l)) as i64,
        a[1] + (u[1] * s / i128::from(l)) as i64,
    ]
}

/// The part of the segment `a`–`b` inside the box `[x0, z0, x1, z1]` (mm), if any: Liang–Barsky, its bounds kept
/// as exact fractions.
pub(crate) fn clip(a: [i64; 2], b: [i64; 2], w: [i64; 4]) -> Option<([i64; 2], [i64; 2])> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut lo, mut hi) = ((0i128, 1i128), (1i128, 1i128));
    for (p, q) in [
        (-d[0], a[0] - w[0]),
        (d[0], w[2] - a[0]),
        (-d[1], a[1] - w[1]),
        (d[1], w[3] - a[1]),
    ] {
        // Along the segment, p·t ≤ q.
        let (p, q) = (i128::from(p), i128::from(q));
        if p == 0 {
            if q < 0 {
                return None;
            }
        } else if p < 0 {
            if (-q) * lo.1 > lo.0 * (-p) {
                lo = (-q, -p);
            }
        } else if q * hi.1 < hi.0 * p {
            hi = (q, p);
        }
    }
    if lo.0 * hi.1 > hi.0 * lo.1 {
        return None;
    }
    let at = |t: (i128, i128)| {
        [
            a[0] + (i128::from(d[0]) * t.0 / t.1) as i64,
            a[1] + (i128::from(d[1]) * t.0 / t.1) as i64,
        ]
    };
    Some((at(lo), at(hi)))
}

/// A piece's outline edges, x and z, mm.
fn edges(pc: &Piece) -> Vec<([i64; 2], [i64; 2])> {
    pc.outline
        .iter()
        .flat_map(|r| {
            (0..r.len()).map(move |k| {
                let (a, b) = (r[k], r[(k + 1) % r.len()]);
                (
                    [i64::from(a[0]), i64::from(a[2])],
                    [i64::from(b[0]), i64::from(b[2])],
                )
            })
        })
        .collect()
}

fn wetness(g: Ground) -> u8 {
    match g {
        Ground::Dry => 0,
        Ground::Wading => 1,
        Ground::Water => 2,
    }
}

/// A shore link's number (`crate::links::shore_id`) from its move and the stretch of edge it crosses (G3b, #3449):
/// the same wherever the map is built from, whole or a square at a time. 52 bits of a hash; a stretch is shared by
/// two pieces only, so no two shores of one ground have the same.
fn shore_n(kind: Kind, s0: [i64; 2], s1: [i64; 2]) -> u64 {
    let mut input = b"souls:shore-at\0".to_vec();
    input.push(u8::from(kind == Kind::Swim));
    for v in [s0[0], s0[1], s1[0], s1[1]] {
        input.extend_from_slice(&v.to_be_bytes());
    }
    let h = replica::ids::sha256(&input);
    u64::from_be_bytes([0, 0, h[0], h[1], h[2], h[3], h[4], h[5]]) & ((1 << 52) - 1)
}

/// Why link `l` with the portals `ends` cannot be crossed by a body of `radius` mm, if it cannot: walked through
/// narrower than the body with its clearance, whatever else stops it (a ladder is climbed facing it, so its width is
/// not the body's), then the link's own reason, then an end on no ground.
fn blocked_by(l: &Link, ends: &[Vec<u32>; 2], radius: i64) -> Option<&'static str> {
    let narrow = l.kind != Kind::Ladder && too_narrow(l.width, radius);
    narrow
        .then_some("link-too-narrow")
        .or(l.blocked)
        .or(if ends.iter().any(Vec::is_empty) {
            Some("link-end-off-ground")
        } else {
            None
        })
}

/// Each stretch of piece `id`'s outline along an edge of its square `sq` (mm), by line: (true for x = c, c).
fn stretches(pc: &Piece, sq: (i32, i32), id: u32, lines: &mut BTreeMap<(bool, i64), Vec<Stretch>>) {
    let (x0, z0) = (i64::from(sq.0) * SQUARE, i64::from(sq.1) * SQUARE);
    let (x1, z1) = (x0 + SQUARE, z0 + SQUARE);
    for ring in &pc.outline {
        for e in 0..ring.len() {
            let (a, b) = (ring[e], ring[(e + 1) % ring.len()]);
            let (ax, az, bx, bz) = (
                i64::from(a[0]),
                i64::from(a[2]),
                i64::from(b[0]),
                i64::from(b[2]),
            );
            if ax == bx && az != bz && (ax == x0 || ax == x1) {
                lines
                    .entry((true, ax))
                    .or_default()
                    .push((az.min(bz), az.max(bz), sq, id));
            } else if az == bz && ax != bx && (az == z0 || az == z1) {
                lines
                    .entry((false, az))
                    .or_default()
                    .push((ax.min(bx), ax.max(bx), sq, id));
            }
        }
    }
}

/// What [`Map::build_cut`] gives: the map, the buildings it read (the open ground's gates last), before their floors
/// were joined, and those joins.
pub type Cut = (Map, Vec<Building>, Vec<(usize, Link)>);

impl Map {
    /// The map of everything on the open ground `ground`: its squares, and every building on it with its floors and
    /// links. `version` gives each node's version (a floor's, or the open ground's for all its squares). For today's
    /// walking body, the standard size class.
    pub fn build(tree: &Tree, ground: Id, version: &dyn Fn(Id) -> u64) -> Result<Map, String> {
        Map::build_for(tree, ground, Size::Standard, version)
    }

    /// As [`Map::build`], for a body of the size class `size`.
    pub fn build_for(
        tree: &Tree,
        ground: Id,
        size: Size,
        version: &dyn Fn(Id) -> u64,
    ) -> Result<Map, String> {
        Ok(Map::build_with_tops(tree, ground, size, version)?.0)
    }

    /// [`Map::build_for`], with the height a body on the open ground stands at (its terrain with its covers' tops).
    pub(crate) fn build_with_tops(
        tree: &Tree,
        ground: Id,
        size: Size,
        version: &dyn Fn(Id) -> u64,
    ) -> Result<(Map, Option<crate::ground::scene::Terrain>), String> {
        let scene = crate::ground::Scene::of(tree, ground)?;
        let tops = (scene.terrain.as_ref())
            .map(|t| t.with_tops(&[&scene.covers[..], &scene.tops[..]].concat()));
        let mut open = OpenGround::prepare(&scene, size.radius_mm())?;
        if let Some(t) = scene.terrain {
            open = open.on(t);
        }
        let cuts = open.cut_all(1);
        let room = crate::links::WHOLE_BODY;
        let map = Map::build_cut(
            tree,
            ground,
            size,
            version,
            &open,
            tops.as_ref(),
            &cuts,
            1,
            room,
        )?
        .0;
        Ok((map, tops))
    }

    /// As [`Map::build_for`], on the open ground `open_ground` already cut into `cuts` (in its squares' order), and
    /// with the buildings it read, before their floors were joined, the open ground's gates last, and the joins found
    /// between their floors ([`crate::links::floor_joins`]) (S5: the town assembles from the same cut, reads and joins). `tops` is its
    /// terrain with the tops of its ground cover and low boxes ([`crate::ground::scene::Terrain::with_tops`]), the
    /// height a body stands at there: a link's end on the open ground stands on it (#6817). `room`: each building is
    /// read with the room check ([`Building::read_checked`], #8412) or by its crossings' ends alone.
    #[allow(clippy::too_many_arguments)]
    pub fn build_cut(
        tree: &Tree,
        ground: Id,
        size: Size,
        version: &dyn Fn(Id) -> u64,
        open_ground: &OpenGround,
        tops: Option<&crate::ground::scene::Terrain>,
        cuts: &[((i32, i32), crate::ground::Patch)],
        threads: usize,
        room: bool,
    ) -> Result<Cut, String> {
        let radius = size.radius_mm();
        let gh = tree.handle(ground).ok_or("no such ground")?;
        let mut m = Map {
            size,
            frames: vec![Xform::IDENTITY],
            pieces: Vec::new(),
            portals: Vec::new(),
            links: Vec::new(),
            by_patch: HashMap::new(),
            owned: HashMap::new(),
            unread: Vec::new(),
            meets_elsewhere: 0,
            scratch: Scratch::default(),
            hands_parts: std::sync::OnceLock::new(),
            rises: Arc::default(),
        };
        let mut ground_meets = Vec::new();
        // The open ground, square by square, and each piece's stretches along its square's edges.
        let gv = version(ground);
        // Edge stretches by line: (true for x = c, c) → (lo, hi, square, piece).
        let mut lines: BTreeMap<(bool, i64), Vec<Stretch>> = BTreeMap::new();
        for ((i, j), p) in cuts {
            let (i, j) = (*i, *j);
            let p = p.clone();
            let at = PatchAt {
                node: ground,
                square: Some((i, j)),
                version: gv,
            };
            let first = m.pieces.len() as u32;
            for (k, pc) in p.pieces.iter().enumerate() {
                stretches(pc, (i, j), first + k as u32, &mut lines);
            }
            ground_meets.extend(p.meets.into_iter().map(|mt| ((i, j), mt)));
            m.add_patch(at, 0, p.pieces);
        }
        // Shared stretches of neighbouring squares' pieces.
        for ((vertical, c), list) in &lines {
            for (u, s) in list.iter().enumerate() {
                for t in &list[u + 1..] {
                    if s.2 == t.2 {
                        continue;
                    }
                    let (lo, hi) = (s.0.max(t.0), s.1.min(t.1));
                    if hi <= lo {
                        continue;
                    }
                    let pt = |v: i64| if *vertical { [*c, v] } else { [v, *c] };
                    m.add_portal([s.3, t.3], pt(lo), pt(hi), NONE, 0);
                }
            }
        }
        // Each building: its floors, in its frame, and its stairs and ladders.
        // A thing carried (in a body's hands, on a crew's carry) is nowhere on the ground: it has no place to read a
        // floor at, so neither it nor what it holds is a building while it is carried (racks T9).
        let mut things = Vec::new();
        let mut stack = vec![gh];
        while let Some(h) = stack.pop() {
            if crate::ground::scene::carried(tree, h) {
                continue;
            }
            let kids = tree.children(h).ok_or("a node that is gone")?;
            if kids.iter().any(|&c| {
                tree.node(c)
                    .is_some_and(|n| plain(n.kind().as_str()) == FLOOR)
            }) {
                things.push(h);
            }
            stack.extend(kids.iter().rev().copied());
        }
        let gdoors = ground_doors(tree, ground)?;
        // The squares' pieces as cut, where a link's end on the open ground is stood ([`nearest_dry`]).
        let by_square: HashMap<(i32, i32), &[Piece]> =
            cuts.iter().map(|(sq, p)| (*sq, &p.pieces[..])).collect();
        let square = |sq: (i32, i32)| by_square.get(&sq).copied();
        let mut known = BTreeSet::new();
        let mut buildings = Vec::new();
        // Each building read on its own, on at most `threads` threads (S5; one but at a world's start): a read sees only the tree and
        // the open ground's squares, which no floor changes, so reading them all first and putting their floors on in
        // order gives what reading and putting on one by one gave.
        let mut placed = Vec::with_capacity(things.len());
        for h in things {
            let id = tree.node(h).ok_or("a node that is gone")?.id();
            placed.push((id, xform_to(tree, h, gh)?));
        }
        let reads = {
            let m = &m;
            let read = |&(id, place): &(Id, Xform)| {
                let on = |sq: (i32, i32), p: [i64; 2]| m.on_square(ground, sq, p);
                let near = |p: [i64; 2]| nearest_dry(&square, p, END_ON_EDGE);
                let open = Open {
                    ground,
                    place,
                    meets: &ground_meets,
                    on: &on,
                    near: &near,
                    doors: &gdoors,
                    terrain: tops,
                };
                Building::read_checked(tree, id, Some(open), radius, room)
            };
            // Thread `t` reads every `threads`th building from the `t`th, so neighbouring big buildings (a street of
            // them) spread over the threads, not all on one (#7618); the reads are put back in the buildings' order.
            let threads = crate::ground::fan_out(threads, placed.len());
            let placed = &placed;
            let mut reads: Vec<_> = std::thread::scope(|s| {
                let parts: Vec<_> = (0..threads)
                    .map(|t| {
                        s.spawn(move || {
                            (t..placed.len())
                                .step_by(threads)
                                .map(|k| (k, read(&placed[k])))
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                parts
                    .into_iter()
                    .flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                    .collect()
            });
            reads.sort_by_key(|(k, _)| *k);
            reads.into_iter().map(|(_, b)| b)
        };
        for ((id, place), b) in placed.into_iter().zip(reads) {
            let b = match b {
                Ok(b) => b,
                Err(e) => {
                    m.unread.push((id, e));
                    continue;
                }
            };
            known.extend(b.links.iter().map(|l| l.id));
            let base = m.add_floors(&b, place, version);
            buildings.push((b, base));
        }
        // The open ground's own links (gates in walls and fences), then every link's ends as portals.
        let on = |sq: (i32, i32), p: [i64; 2]| m.on_square(ground, sq, p);
        let near = |p: [i64; 2]| nearest_dry(&square, p, END_ON_EDGE);
        let open = Open {
            ground,
            place: Xform::IDENTITY,
            meets: &ground_meets,
            on: &on,
            near: &near,
            doors: &gdoors,
            terrain: tops,
        };
        let gates = Building::of_ground(tree, open, &known)?;
        buildings.push((gates, HashMap::new()));
        // What was read, before the joins: the town's own list (S5), which it joins itself.
        let read: Vec<Building> = buildings.iter().map(|(b, _)| b.clone()).collect();
        // Steps from one thing's floor onto another's (#3227), and every floor's first piece and piece count.
        let joins = floor_joins_on(
            &buildings.iter().map(|(b, _)| b).collect::<Vec<_>>(),
            threads,
        );
        for (i, l) in joins.iter().cloned() {
            buildings[i].0.join(l);
        }
        let all: HashMap<Id, (u32, u32)> = buildings
            .iter()
            .flat_map(|(_, base)| base.clone())
            .collect();
        for (b, _) in &buildings {
            m.add_links(b, &all);
        }
        m.add_water(open_ground, ground, gv, threads);
        // The open ground's gates are kept as a building of the ground's own, replaced when a square cut again
        // changes their meets (G3b, #3449).
        m.scratch.fit(m.portals.len());
        Ok((m, read, joins))
    }

    /// Replaces building `b`'s floors and links with those it was read with again after an edit (G3, #3276): the
    /// pieces of its old floors and the portals of its old links leave the map (the open ground's pieces keep only
    /// their other portals), and its floors and links as read now are put on, `version` giving each floor's version.
    /// Nothing else is read or cut again. A building first read here is put on the same way.
    pub fn replace(&mut self, b: &Building, version: &dyn Fn(Id) -> u64) {
        self.replace_all([b], version);
    }

    /// [`Map::replace`] for a group of buildings read again together (#7076): every one's old floors and links leave
    /// the map first, then every one's floors are put on, then every one's links, so a step from one's floor onto
    /// another's (#3227, `crate::links::floor_joins`) finds its far end on the other's floor as put on now, as a whole
    /// build finds it. A step onto the floor of a building outside the group must not be on the map: the group holds
    /// every building that shares a step with one of it.
    pub fn replace_all<'b>(
        &mut self,
        bs: impl IntoIterator<Item = &'b Building>,
        version: &dyn Fn(Id) -> u64,
    ) {
        self.hands_parts = std::sync::OnceLock::new();
        self.rises = Arc::default();
        let bs: Vec<&Building> = bs.into_iter().collect();
        for b in &bs {
            self.take_off(b.thing);
        }
        let mut base = HashMap::new();
        for b in &bs {
            base.extend(self.add_floors(b, b.place, version));
        }
        for b in &bs {
            self.add_links(b, &base);
        }
        self.scratch.fit(self.portals.len());
    }

    /// Takes what building `thing` put on the map off it: the pieces of its floors and the portals of its links (the
    /// open ground's pieces keep only their other portals).
    fn take_off(&mut self, thing: Id) {
        if let Some(old) = self.owned.remove(&thing) {
            for f in &old.floors {
                for q in self.by_patch.remove(&(*f, None)).unwrap_or_default() {
                    for p in self.empty_piece(q) {
                        self.drop_portal(p);
                    }
                }
            }
            for l in old.links {
                let rec = &mut self.links[l as usize];
                rec.gone = true;
                rec.blocked = Some("link-gone");
                let ends = std::mem::take(&mut rec.ends);
                for p in ends.into_iter().flatten() {
                    self.drop_portal(p);
                }
            }
            self.meets_elsewhere -= old.elsewhere;
        }
        self.unread.retain(|(id, _)| *id != thing);
    }

    /// The dry pieces of the open ground's square `sq`.
    fn dry_of(&self, ground: Id, sq: (i32, i32)) -> Vec<u32> {
        self.by_patch
            .get(&(ground, Some(sq)))
            .map(|v| {
                v.iter()
                    .copied()
                    .filter(|&q| self.pieces[q as usize].water.is_none())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether [`Map::replace_squares`] can replace the squares `squares`: refused when a link with an end on a dry
    /// piece of one is not given by `link_of` (a shore is the map's own). Else each such link's end (its index and
    /// side), with the link.
    pub fn check_squares(
        &self,
        ground: Id,
        squares: &[(i32, i32)],
        link_of: &dyn Fn(Id) -> Option<Link>,
    ) -> Result<BTreeMap<(u32, u8), Link>, String> {
        let mut again: BTreeMap<(u32, u8), Link> = BTreeMap::new();
        for &sq in squares {
            for q in self.dry_of(ground, sq) {
                for &p in self.pieces[q as usize].portals.iter() {
                    let por = &self.portals[p as usize];
                    if por.link == NONE {
                        continue;
                    }
                    let rec = &self.links[por.link as usize];
                    let shore = matches!(rec.kind, Kind::Wade | Kind::Swim);
                    if shore || rec.gone || again.contains_key(&(por.link, por.side)) {
                        continue;
                    }
                    let l = link_of(rec.id).ok_or("a link with an end on a square cut again")?;
                    again.insert((por.link, por.side), l);
                }
            }
        }
        Ok(again)
    }

    /// Replaces the pieces of the open ground's squares `squares` with those they were cut again with after a change
    /// (G3b, #3449), each square's dry pieces and its wet ones (#5602: a thing placed on a shore takes its ground from
    /// the water as from the dry ground): the old pieces and their portals leave the map, the new ones are put on and
    /// joined to their neighbours' pieces along the squares' edges, every link with an end on an old piece has that
    /// end's portals found again on the new ones (`link_of` gives the link as its building was read), and the old
    /// pieces' shores and wet portals are replaced by the new pieces' (numbered by where they are, as a whole build
    /// numbers them). In each square the dry pieces come first, then the wet, each in their cut's order, as a whole
    /// build lists them. Every square of the ground takes `version`. Refused, changing nothing, when a link with an
    /// end on an old piece is not given.
    pub fn replace_squares(
        &mut self,
        ground: Id,
        version: u64,
        squares: Vec<((i32, i32), Vec<Piece>, Wet)>,
        link_of: &dyn Fn(Id) -> Option<Link>,
    ) -> Result<(), String> {
        self.hands_parts = std::sync::OnceLock::new();
        self.rises = Arc::default();
        let set: BTreeSet<(i32, i32)> = squares.iter().map(|(sq, ..)| *sq).collect();
        let keys: Vec<(i32, i32)> = set.iter().copied().collect();
        let again = self.check_squares(ground, &keys, link_of)?;
        let dry_of = |m: &Map, sq: (i32, i32)| m.dry_of(ground, sq);
        let mut lines: BTreeMap<(bool, i64), Vec<Stretch>> = BTreeMap::new();
        let mut fresh = Vec::new();
        for (sq, pieces, wet) in squares {
            let old = self
                .by_patch
                .get(&(ground, Some(sq)))
                .cloned()
                .unwrap_or_default();
            for &q in &old {
                for p in self.empty_piece(q) {
                    let li = self.portals[p as usize].link;
                    if li != NONE && matches!(self.links[li as usize].kind, Kind::Wade | Kind::Swim)
                    {
                        let rec = &mut self.links[li as usize];
                        rec.gone = true;
                        rec.blocked = Some("link-gone");
                        for e in std::mem::take(&mut rec.ends).into_iter().flatten() {
                            self.drop_portal(e);
                        }
                    }
                    self.drop_portal(p);
                }
            }
            if let Some(v) = self.by_patch.get_mut(&(ground, Some(sq))) {
                v.retain(|q| !old.contains(q));
            }
            let first = self.pieces.len() as u32;
            for (k, pc) in pieces.iter().enumerate() {
                stretches(pc, sq, first + k as u32, &mut lines);
                fresh.push((sq, first + k as u32));
            }
            let at = PatchAt {
                node: ground,
                square: Some(sq),
                version,
            };
            self.add_patch(at, 0, pieces);
            let first = self.pieces.len() as u32;
            fresh.extend((first..first + wet.len() as u32).map(|q| (sq, q)));
            self.add_wet(at, wet);
        }
        // The pieces of the squares beside them, kept.
        for &(i, j) in &set {
            for n in [(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)] {
                if set.contains(&n) {
                    continue;
                }
                for q in dry_of(self, n) {
                    stretches(&self.pieces[q as usize].piece, n, q, &mut lines);
                }
            }
        }
        for ((vertical, c), list) in &lines {
            for (u, s) in list.iter().enumerate() {
                for t in &list[u + 1..] {
                    if s.2 == t.2 || !(set.contains(&s.2) || set.contains(&t.2)) {
                        continue;
                    }
                    let (lo, hi) = (s.0.max(t.0), s.1.min(t.1));
                    if hi <= lo {
                        continue;
                    }
                    let pt = |v: i64| if *vertical { [*c, v] } else { [v, *c] };
                    self.add_portal([s.3, t.3], pt(lo), pt(hi), NONE, 0);
                }
            }
        }
        // The new pieces' shores and wet portals: across the edges each shares with a piece of its square or the four
        // beside, where one of the two is wet, each pair once, joined as a whole build joins them (`Map::join_wet`).
        let new: BTreeSet<u32> = fresh.iter().map(|&(_, q)| q).collect();
        for &(sq, x) in &fresh {
            for (di, dj) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                let near = self
                    .by_patch
                    .get(&(ground, Some((sq.0 + di, sq.1 + dj))))
                    .cloned()
                    .unwrap_or_default();
                for y in near {
                    if y == x || (new.contains(&y) && y < x) {
                        continue;
                    }
                    let wet = |q: u32| self.pieces[q as usize].water.is_some();
                    let (q, r) = match (wet(x), wet(y)) {
                        (false, false) => continue,
                        (true, false) => (x, y),
                        (false, true) => (y, x),
                        (true, true) if self.wet_rank(x) < self.wet_rank(y) => (x, y),
                        (true, true) => (y, x),
                    };
                    self.join_wet(ground, q, r);
                }
            }
        }
        let radius = self.size.radius_mm();
        let none = HashMap::new();
        for ((li, side), l) in again {
            let k = usize::from(side);
            let Some(e) = l.ends[k].as_ref() else {
                continue;
            };
            for p in std::mem::take(&mut self.links[li as usize].ends[k]) {
                self.drop_portal(p);
            }
            let ends = self.end_portals(li, &l, e, side, &none);
            let rec = &mut self.links[li as usize];
            rec.ends[k] = ends;
            rec.blocked = blocked_by(&l, &rec.ends, radius);
        }
        for rec in &mut self.pieces {
            if rec.at.node == ground && rec.at.square.is_some() {
                rec.at.version = version;
            }
        }
        self.scratch.fit(self.portals.len());
        Ok(())
    }

    /// Empties piece `q` (it leaves the map; its number is never used again) and gives the portals it had. The piece
    /// gets a record of its own, so one another map shares is not copied only to be emptied (M15, #5514).
    fn empty_piece(&mut self, q: u32) -> Vec<u32> {
        let old = &mut self.pieces[q as usize];
        let body = PieceBody {
            frame: old.frame,
            piece: Piece {
                outline: Vec::new(),
                vertices: Vec::new(),
                triangles: Vec::new(),
                ground: Ground::Dry,
            },
            water: old.water,
            adj: OnceLock::new(),
            bounds: Vec::new(),
            corners: OnceLock::new(),
        };
        old.body = Arc::new(body);
        old.dist = None;
        let portals = std::mem::take(&mut old.portals);
        Arc::try_unwrap(portals).unwrap_or_else(|o| o.as_ref().clone())
    }

    /// Takes portal `p` off the pieces it lies on; its index is never used again.
    fn drop_portal(&mut self, p: u32) {
        let pieces = std::mem::replace(&mut self.portals[p as usize].pieces, [NONE, NONE]);
        self.portals[p as usize].link = NONE;
        for q in pieces {
            if q != NONE && self.pieces[q as usize].portals.contains(&p) {
                Arc::make_mut(&mut self.pieces[q as usize].portals).retain(|&r| r != p);
            }
        }
    }

    /// Puts building `b`'s floors on the map in its frame `place`: each floor's first piece and piece count.
    fn add_floors(
        &mut self,
        b: &Building,
        place: Xform,
        version: &dyn Fn(Id) -> u64,
    ) -> HashMap<Id, (u32, u32)> {
        self.frames.push(place);
        let frame = (self.frames.len() - 1) as u32;
        let mut base: HashMap<Id, (u32, u32)> = HashMap::new();
        for (&floor, (_, patch)) in &b.floors {
            base.insert(floor, (self.pieces.len() as u32, patch.pieces.len() as u32));
            let at = PatchAt {
                node: floor,
                square: None,
                version: version(floor),
            };
            self.add_patch(at, frame, patch.pieces.clone());
        }
        let owned = self.owned.entry(b.thing).or_default();
        owned.floors = b.floors.keys().copied().collect();
        base
    }

    /// Puts building `b`'s links on the map, their ends as portals (`base`: each floor's first piece and piece count,
    /// of every building a link of `b` may reach).
    fn add_links(&mut self, b: &Building, base: &HashMap<Id, (u32, u32)>) {
        let (first, elsewhere) = (self.links.len() as u32, self.meets_elsewhere);
        let radius = self.size.radius_mm();
        for l in &b.links {
            let li = self.links.len() as u32;
            let mut ends = [Vec::new(), Vec::new()];
            // A blocked link's ends are portals too, so a search that comes to it can name it.
            for (k, e) in l.ends.iter().enumerate() {
                if let Some(e) = e {
                    ends[k] = self.end_portals(li, l, e, k as u8, base);
                }
            }
            let run: i64 = l
                .line
                .windows(2)
                .map(|w| len3([w[0].x, w[0].y, w[0].z], [w[1].x, w[1].y, w[1].z]))
                .sum::<i64>()
                / 1000;
            let blocked = blocked_by(l, &ends, radius);
            self.links.push(LinkRec {
                id: l.id,
                kind: l.kind,
                door: l.door,
                blocked,
                width: l.width,
                ends,
                cost: run as u32,
                gone: false,
            });
        }
        let owned = self.owned.entry(b.thing).or_default();
        owned.links = (first..self.links.len() as u32).collect();
        owned.elsewhere = self.meets_elsewhere - elsewhere;
    }

    fn add_patch(&mut self, at: PatchAt, frame: u32, pieces: Vec<Piece>) {
        let list = self.by_patch.entry((at.node, at.square)).or_default();
        for pc in pieces {
            list.push(self.pieces.len() as u32);
            self.pieces.push(PieceRec::new(
                at,
                PieceBody {
                    frame,
                    bounds: bounds_of(&pc),
                    piece: pc,
                    water: None,
                    adj: OnceLock::new(),
                    corners: OnceLock::new(),
                },
            ));
        }
    }

    /// The open ground's water patches (N11c, #3218), mapped after every dry piece, portal and link so that a dry
    /// body's keep their numbers: wet pieces of one ground that touch (across a square's edge, or where two waters
    /// meet) share a portal, and pieces of two grounds a shore link whose two ends are the stretch of edge they share.
    /// Dry ground and wading ground are joined by a [`Kind::Wade`]; wading ground, or dry ground, and swimming water
    /// by a [`Kind::Swim`]. End 0 is on the drier piece.
    fn add_water(&mut self, open: &OpenGround, ground: Id, version: u64, threads: usize) {
        let first_wet = self.pieces.len() as u32;
        // Cut on at most `threads` threads, put on in the squares' order (S5).
        for ((i, j), wet) in open.cut_all_water(threads) {
            let at = PatchAt {
                node: ground,
                square: Some((i, j)),
                version,
            };
            self.add_wet(at, wet);
        }
        for q in first_wet..self.pieces.len() as u32 {
            let Some((i, j)) = self.pieces[q as usize].at.square else {
                continue;
            };
            let near: Vec<u32> = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .filter_map(|(di, dj)| self.by_patch.get(&(ground, Some((i + di, j + dj)))))
                .flatten()
                .copied()
                // Each wet pair once; a dry piece from its wet side.
                .filter(|&r| r < first_wet || r > q)
                .collect();
            for r in near {
                self.join_wet(ground, q, r);
            }
        }
    }

    /// Puts a square's wet pieces (each with its water's index) on the map, after what its square holds.
    fn add_wet(&mut self, at: PatchAt, wet: Wet) {
        let list = self.by_patch.entry((at.node, at.square)).or_default();
        for (w, pc) in wet {
            list.push(self.pieces.len() as u32);
            self.pieces.push(PieceRec::new(
                at,
                PieceBody {
                    frame: 0,
                    bounds: bounds_of(&pc),
                    piece: pc,
                    water: Some(w),
                    adj: OnceLock::new(),
                    corners: OnceLock::new(),
                },
            ));
        }
    }

    /// Where a wet piece of the open ground comes in a whole build's order (#5602): by square, z then x, then as its
    /// square lists it. A square cut again keeps its pieces' order, so this is the same however the map was built.
    pub(crate) fn wet_rank(&self, q: u32) -> (i32, i32, usize) {
        let at = self.pieces[q as usize].at;
        let sq = at.square.unwrap_or_default();
        let k = self
            .by_patch
            .get(&(at.node, at.square))
            .and_then(|l| l.iter().position(|&r| r == q))
            .unwrap_or(usize::MAX);
        (sq.1, sq.0, k)
    }

    /// Joins the wet piece `q` to the piece `r` (dry, or wet and after `q` in [`Map::wet_rank`]'s order) across each
    /// stretch of edge they share, measured along `q`'s edges: a plain portal between pieces of one ground, else a
    /// shore link, its end 0 on the drier piece.
    fn join_wet(&mut self, ground: Id, q: u32, r: u32) {
        let mine = edges(&self.pieces[q as usize].piece);
        let theirs = edges(&self.pieces[r as usize].piece);
        let (gq, gr) = (
            self.pieces[q as usize].piece.ground,
            self.pieces[r as usize].piece.ground,
        );
        for &(a, b) in &mine {
            for &(c, d) in &theirs {
                let Some((s0, s1)) = shared(a, b, c, d) else {
                    continue;
                };
                if gq == gr {
                    self.add_portal([q, r], s0, s1, NONE, 0);
                    continue;
                }
                let (lo, hi) = if wetness(gq) < wetness(gr) {
                    (q, r)
                } else {
                    (r, q)
                };
                let kind = if wetness(gq).max(wetness(gr)) == 1 {
                    Kind::Wade
                } else {
                    Kind::Swim
                };
                let li = self.links.len() as u32;
                let p0 = self.add_portal([lo, NONE], s0, s1, li, 0);
                let p1 = self.add_portal([hi, NONE], s0, s1, li, 1);
                let dy = self.portals[p0 as usize].world[1] - self.portals[p1 as usize].world[1];
                self.links.push(LinkRec {
                    id: shore_id(ground, shore_n(kind, s0, s1)),
                    kind,
                    door: None,
                    blocked: None,
                    ends: [vec![p0], vec![p1]],
                    cost: dy.unsigned_abs() as u32,
                    // A shore is as wide as its stretch of edge: never too narrow (B12).
                    width: 0,
                    gone: false,
                });
            }
        }
    }

    /// The water a piece of the open ground is of, if it is wet (its index in the scene's waters).
    pub fn water_of(&self, piece: u32) -> Option<u32> {
        self.pieces[piece as usize].water
    }

    /// Whether a body with `has` may not take portal `r` onward: the drier end of a shore whose move it lacks. A body
    /// may always come out of the water, so it is never stranded in it; a body that may not go in never comes to the
    /// shore, so a dry body's search is as it was before the water was mapped.
    fn shore_shut(&self, r: u32, has: Mask) -> bool {
        let p = &self.portals[r as usize];
        p.link != NONE
            && p.side == 0
            && matches!(self.links[p.link as usize].kind, Kind::Wade | Kind::Swim)
            && needs(self.links[p.link as usize].kind) & !has != 0
    }

    /// Whether crossing link `l` from its end `side` comes out of the water: a shore crossed from its wetter end.
    fn ashore(&self, l: u32, side: u8) -> bool {
        side == 1 && matches!(self.links[l as usize].kind, Kind::Wade | Kind::Swim)
    }

    /// The portals of link `l`'s end `e` (its side `k`): on the floor's piece it lies on (a stair's or a ladder's end,
    /// carried onto the patch, inside one; a doorway's on its edge), or, on the open ground, on the piece of each
    /// square its part inside that square lies on.
    fn end_portals(
        &mut self,
        li: u32,
        l: &Link,
        e: &End,
        k: u8,
        base: &HashMap<Id, (u32, u32)>,
    ) -> Vec<u32> {
        let (a, b2, mid) = ([mm(e.a.x), mm(e.a.z)], [mm(e.b.x), mm(e.b.z)], e.middle());
        let y = mm(mid.y);
        let at_y = |m: &Map, q: u32| {
            m.pieces[q as usize]
                .piece
                .vertices
                .first()
                .is_some_and(|v| i64::from(v[1]) == y)
        };
        // The piece among `qs` the segment's middle lies on, within the grid's rounding: the nearest, then the first
        // in its square's order (a square's own before the one beside, below).
        // The open ground is one level, its plan at 0, and an end on it stands on its terrain (#3227): any height. An
        // end meets its dry ground only, as a whole build meets it before the water is mapped (#5602): never a wet
        // piece a square cut again or a building read again finds there.
        let on = |m: &Map, qs: &mut dyn Iterator<Item = u32>, mid: [i64; 2]| {
            qs.filter(|&q| {
                if m.pieces[q as usize].at.square.is_some() {
                    m.dry(q)
                } else {
                    at_y(m, q)
                }
            })
            .map(|q| (m.off_piece(q, mid), q))
            .min()
            .filter(|&(d, _)| d <= MEET_OFF)
            .map(|(_, q)| q)
        };
        let mut out = Vec::new();
        if let Some(&(first, n)) = base.get(&e.floor) {
            let q = if matches!(l.kind, Kind::Doorway | Kind::Step) {
                on(self, &mut (first..first + n), [mm(mid.x), mm(mid.z)])
            } else {
                (first..first + n).find(|&q| self.locate(q, [mm(mid.x), mm(mid.z)], y).is_some())
            };
            match q {
                Some(q) => out.push(self.add_portal([q, NONE], a, b2, li, k)),
                None if matches!(l.kind, Kind::Doorway | Kind::Step) => self.meets_elsewhere += 1,
                None => {}
            }
            return out;
        }
        // On the open ground: the end's part inside each square it crosses.
        let sq_of = |v: i64| v.div_euclid(SQUARE) as i32;
        for i in sq_of(a[0].min(b2[0]))..=sq_of(a[0].max(b2[0])) {
            for j in sq_of(a[1].min(b2[1]))..=sq_of(a[1].max(b2[1])) {
                let (x, z) = (i64::from(i) * SQUARE, i64::from(j) * SQUARE);
                let Some((pa, pb)) = clip(a, b2, [x, z, x + SQUARE, z + SQUARE]) else {
                    continue;
                };
                let own = self.by_patch.get(&(e.floor, Some((i, j))));
                let m2 = [(pa[0] + pb[0]) / 2, (pa[1] + pb[1]) / 2];
                // A part on the square's near line belongs to the square before it too, which reaches the line: met
                // there when this square has no ground at it, or is not cut (#5603, as `squares_at`).
                // A part that only touches the line (one point) lies in the square before already: no second portal.
                // A whole end that is one point (a link narrower than the clearance) is visited in this square only.
                let line = pa != pb || a == b2;
                let (on_x, on_z) = (
                    line && pa[0] == x && pb[0] == x,
                    line && pa[1] == z && pb[1] == z,
                );
                if own.is_none() && !on_x && !on_z {
                    continue;
                }
                let q = own
                    .and_then(|qs| on(self, &mut qs.iter().copied(), m2))
                    .or_else(|| {
                        [(-1, 0, on_x), (0, -1, on_z), (-1, -1, on_x && on_z)]
                            .into_iter()
                            .filter(|&(.., on)| on)
                            .find_map(|(di, dj, _)| {
                                let qs = self.by_patch.get(&(e.floor, Some((i + di, j + dj))))?;
                                on(self, &mut qs.iter().copied(), m2)
                            })
                    });
                let cut = own.is_some();
                match q {
                    Some(q) => out.push(self.add_portal([q, NONE], pa, pb, li, k)),
                    // A square not cut holds nothing to meet, as before.
                    None if !cut => {}
                    None => self.meets_elsewhere += 1,
                }
            }
        }
        out
    }

    /// The point `p` (mm, x and z in piece `q`'s frame) at the piece's height, in the ground's frame, mm.
    fn world_at(&self, q: u32, p: [i64; 2]) -> [i64; 3] {
        let pc = &self.pieces[q as usize];
        let y = pc.piece.vertices.first().map_or(0, |v| i64::from(v[1]));
        let w = self.frames[pc.frame as usize]
            .point(Vec3::new(p[0] * 1000, y * 1000, p[1] * 1000))
            .unwrap_or(Vec3::ZERO);
        [mm(w.x), mm(w.y), mm(w.z)]
    }

    fn add_portal(
        &mut self,
        pieces: [u32; 2],
        a: [i64; 2],
        b: [i64; 2],
        link: u32,
        side: u8,
    ) -> u32 {
        let world = self.world_at(pieces[0], [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]);
        let id = self.portals.len() as u32;
        self.portals.push(Portal {
            pieces,
            a,
            b,
            world,
            link,
            side,
        });
        for q in pieces {
            if q != NONE {
                Arc::make_mut(&mut self.pieces[q as usize].portals).push(id);
            }
        }
        id
    }

    /// Whether the point `p` (mm, the ground's frame) lies on a piece of the open ground's square `sq`, within the
    /// grid's rounding: where a doorway's segment there is a portal.
    pub fn on_square(&self, ground: Id, sq: (i32, i32), p: [i64; 2]) -> bool {
        self.by_patch.get(&(ground, Some(sq))).is_some_and(|qs| {
            qs.iter()
                .any(|&q| self.dry(q) && self.off_piece(q, p) <= MEET_OFF)
        })
    }

    /// How many pieces, portals and links the map holds.
    pub fn counts(&self) -> (usize, usize, usize) {
        (self.pieces.len(), self.portals.len(), self.links.len())
    }

    /// The node of each of its pieces this map does not hold as one copy with `other` (M15's tests).
    #[cfg(test)]
    pub(crate) fn pieces_not_shared_with(&self, other: &Map) -> Vec<Id> {
        let one = |q: usize, a: &PieceRec| {
            other
                .pieces
                .get(q)
                .is_some_and(|b| Arc::ptr_eq(&a.body, &b.body))
        };
        let apart = self.pieces.iter().enumerate().filter(|(q, a)| !one(*q, a));
        apart.map(|(_, a)| a.at.node).collect()
    }

    /// The patch a piece belongs to.
    pub fn patch_of(&self, piece: u32) -> PatchAt {
        self.pieces[piece as usize].at
    }

    /// Each piece's part of the map for a body with `has`: pieces joined by a shared portal or by a link the body may
    /// use (a door counted as needing hands, as it may be shut), each part named by its smallest piece.
    pub fn parts(&self, has: Mask) -> Vec<u32> {
        let mut up: Vec<u32> = (0..self.pieces.len() as u32).collect();
        fn top(up: &mut [u32], mut k: u32) -> u32 {
            while up[k as usize] != k {
                up[k as usize] = up[up[k as usize] as usize];
                k = up[k as usize];
            }
            k
        }
        let mut join = |a: u32, b: u32| {
            let (a, b) = (top(&mut up, a), top(&mut up, b));
            up[a.max(b) as usize] = a.min(b);
        };
        for p in &self.portals {
            if p.pieces[1] != NONE {
                join(p.pieces[0], p.pieces[1]);
            }
        }
        for l in &self.links {
            let door = if l.door.is_some() { HANDS } else { 0 };
            if l.blocked.is_none() && (needs(l.kind) | door) & !has == 0 {
                for &a in &l.ends[0] {
                    for &b in &l.ends[1] {
                        join(
                            self.portals[a as usize].pieces[0],
                            self.portals[b as usize].pieces[0],
                        );
                    }
                }
            }
        }
        (0..self.pieces.len() as u32)
            .map(|k| top(&mut up, k))
            .collect()
    }

    /// Whether a body with hands that climbs may walk from piece `a` to piece `b`: false only when no portal or link it
    /// may use joins them, so no route search can find a way (#4072). A place up a ladder (racks T6: a frame's
    /// standing place) is reached; a body that cannot climb is refused by its own walk, by name. One lookup once the
    /// map's parts are found (once after each change); a failed route search instead searches the whole part the walk
    /// starts in, twice.
    pub fn may_reach(&self, a: u32, b: u32) -> bool {
        let parts = self.hands_parts.get_or_init(|| self.parts(HANDS | CLIMB));
        parts.get(a as usize) == parts.get(b as usize)
    }

    /// Each link: its id, kind, whether a door stands in it, why it cannot be crossed if it cannot, and how many
    /// portals each end has.
    pub fn links(&self) -> Vec<LinkInfo> {
        self.links
            .iter()
            .filter(|l| !l.gone)
            .map(|l| LinkInfo {
                id: l.id,
                kind: l.kind,
                door: l.door.is_some(),
                blocked: l.blocked,
                ends: [l.ends[0].len(), l.ends[1].len()],
                pieces: [0, 1].map(|k| {
                    l.ends[k]
                        .first()
                        .map(|&p| self.portals[p as usize].pieces[0])
                }),
            })
            .collect()
    }

    /// The pieces the ends of each link lie on, both ends together, in [`Map::links`]' order (gone links left out).
    pub fn link_pieces(&self) -> Vec<Vec<u32>> {
        let pieces = |l: &LinkRec| {
            l.ends
                .iter()
                .flatten()
                .map(|&p| self.portals[p as usize].pieces[0])
                .collect()
        };
        self.links.iter().filter(|l| !l.gone).map(pieces).collect()
    }

    /// Shore link `id` (a [`Kind::Wade`] or [`Kind::Swim`]): its kind, its two pieces (the drier first) and the stretch
    /// of edge they share, both its ends (mm, the ground's frame). For the walk to cross it (#3225).
    pub fn shore(&self, id: Id) -> Option<ShoreOf> {
        let l = self
            .links
            .iter()
            .find(|l| l.id == id && !l.gone && matches!(l.kind, Kind::Wade | Kind::Swim))?;
        let [p, r] = [&l.ends[0], &l.ends[1]].map(|e| &self.portals[e[0] as usize]);
        Some((l.kind, [p.pieces[0], r.pieces[0]], p.a, p.b))
    }

    /// Whether the map holds a floor's patch for `node`.
    pub fn is_floor(&self, node: Id) -> bool {
        self.by_patch.contains_key(&(node, None))
    }

    /// Whether a link leads off `node`'s patch onto another node's (a stair, a ramp, a ladder, a step, a doorway): a
    /// floor with none is reached from nowhere else (#5906).
    pub fn ways_off(&self, node: Id) -> bool {
        let on = |e: &[u32]| -> Vec<Id> {
            e.iter()
                .map(|&p| {
                    self.pieces[self.portals[p as usize].pieces[0] as usize]
                        .at
                        .node
                })
                .collect()
        };
        self.links.iter().filter(|l| !l.gone).any(|l| {
            let (a, b) = (on(&l.ends[0]), on(&l.ends[1]));
            (a.contains(&node) && b.iter().any(|&n| n != node))
                || (b.contains(&node) && a.iter().any(|&n| n != node))
        })
    }

    /// A piece of the map.
    pub fn piece(&self, q: u32) -> &Piece {
        &self.pieces[q as usize].piece
    }

    /// A point of a piece (mm, its frame) in the ground's frame.
    pub fn world(&self, piece: u32, p: [i64; 3]) -> [i64; 3] {
        let w = self.frames[self.pieces[piece as usize].frame as usize]
            .point(Vec3::new(p[0] * 1000, p[1] * 1000, p[2] * 1000))
            .unwrap_or(Vec3::ZERO);
        [mm(w.x), mm(w.y), mm(w.z)]
    }

    /// The piece's triangles' middles (mm, its frame, with height): places a body may stand.
    pub fn standing(&self, piece: u32) -> Vec<[i64; 3]> {
        let pc = &self.pieces[piece as usize].piece;
        pc.triangles
            .iter()
            .map(|t| {
                let v = |k: usize| pc.vertices[t[k] as usize];
                let s = |c: usize| (0..3).map(|k| i64::from(v(k)[c])).sum::<i64>() / 3;
                [s(0), s(1), s(2)]
            })
            .collect()
    }

    fn dry(&self, q: u32) -> bool {
        self.pieces[q as usize].piece.ground == Ground::Dry
    }

    /// The spot at `at` (µm, the node's frame) on the patch of `node` (a floor, or the open ground's dry ground).
    pub fn spot(&self, node: Id, at: Vec3) -> Option<Spot> {
        self.spot_for(node, at, 0)
    }

    /// The newest version of the pieces of `node` near `p` (mm, `node`'s frame), within `within` (mm) of it on the open
    /// ground's squares, or the floor's own (#7688). A god's edit cuts again only the squares and floors it changes,
    /// each at its node's new version, so ground whose stamp is unchanged after an edit is the same ground. 0 off the
    /// map.
    pub fn stamp(&self, node: Id, p: [i64; 2], within: i64) -> u64 {
        let newest = |key: &PatchKey| {
            self.by_patch
                .get(key)
                .into_iter()
                .flatten()
                .map(|&q| self.pieces[q as usize].at.version)
                .max()
                .unwrap_or(0)
        };
        let floor = newest(&(node, None));
        let (lo, hi) = (
            [p[0] - within, p[1] - within].map(|v| v.div_euclid(SQUARE) as i32),
            [p[0] + within, p[1] + within].map(|v| v.div_euclid(SQUARE) as i32),
        );
        let mut most = floor;
        for i in lo[0]..=hi[0] {
            for j in lo[1]..=hi[1] {
                most = most.max(newest(&(node, Some((i, j)))));
            }
        }
        most
    }

    /// As [`Map::spot`], on ground a body with `has` may stand on: wading ground with wading, water with swimming.
    /// Of the pieces that hold the point, the nearest `at.y` in height, then the drier (a body on a shore's line is
    /// ashore), then the square first in [`squares_at`]' order (#5602): never the piece's number, which a square cut
    /// again changes.
    pub fn spot_for(&self, node: Id, at: Vec3, has: Mask) -> Option<Spot> {
        let p = [mm(at.x), mm(at.z)];
        let best = match self.by_patch.get(&(node, None)) {
            Some(list) => self.spot_in(list, 0, p, at.y, has),
            // The open ground: the point's own square and, on a square's edge line, the squares that share it (#5594).
            None => squares_at(p)
                .enumerate()
                .filter_map(|(k, sq)| {
                    self.spot_in(self.by_patch.get(&(node, Some(sq)))?, k, p, at.y, has)
                })
                .min(),
        };
        best.map(|((.., q), y)| Spot {
            piece: q,
            at: [p[0], y, p[1]],
        })
    }

    /// The best piece of `list` (the `rank`th square of [`squares_at`], or a floor's) holding `p` (mm) that a body with
    /// `has` may stand on, by [`Map::spot_for`]'s order, with its height: (height off `at_y` (µm), wetness, `rank`, the
    /// piece). Two pieces of one square and one ground keep their order however the square was cut, so the number
    /// breaks only that tie.
    fn spot_in(
        &self,
        list: &[u32],
        rank: usize,
        p: [i64; 2],
        at_y: i64,
        has: Mask,
    ) -> Option<((i64, u8, usize, u32), i64)> {
        list.iter()
            .filter(|&&q| may_stand(self.pieces[q as usize].piece.ground, has))
            .filter_map(|&q| {
                let pc = &self.pieces[q as usize].piece;
                let y = pc.vertices.first().map(|v| i64::from(v[1]))?;
                self.locate(q, p, y)?;
                Some((((y - mm(at_y)).abs(), wetness(pc.ground), rank, q), y))
            })
            .min()
    }

    /// As [`Map::spot`], or, for a point within `tol` mm of a piece of the patch at its height (a link's end on the
    /// piece's edge), the piece's nearest point.
    pub fn spot_near(&self, node: Id, at: Vec3, tol: i64) -> Option<Spot> {
        if let Some(s) = self.spot(node, at) {
            return Some(s);
        }
        let p = [mm(at.x), mm(at.z)];
        // A floor's patch, or the open ground's squares that hold the point: its own, and on a square's edge line the
        // squares that share it (#5594).
        let mut lists: [Option<&Vec<u32>>; 4] = [None; 4];
        let open = match self.by_patch.get(&(node, None)) {
            Some(l) => {
                lists[0] = Some(l);
                false
            }
            None => {
                for (k, sq) in squares_at(p).enumerate() {
                    lists[k] = self.by_patch.get(&(node, Some(sq)));
                }
                true
            }
        };
        let y = mm(at.y);
        // The open ground is one level, its plan at 0; a body on it stands at the terrain's height (N11a, #2735).
        // The nearest piece, then the square first in `squares_at`' order (#5602), never the square cut last.
        lists
            .into_iter()
            .enumerate()
            .flat_map(|(k, l)| l.into_iter().flatten().map(move |q| (k, q)))
            .filter(|&(_, &q)| self.dry(q))
            .filter(|&(_, &q)| {
                open || self.pieces[q as usize]
                    .piece
                    .vertices
                    .first()
                    .is_some_and(|v| i64::from(v[1]) == y)
            })
            .map(|(k, &q)| {
                let (t, d2, mut near) = self.gap(q, p);
                // Rounded onto the grid, the nearest point of a slanted edge may lie just off the piece: it is taken
                // a millimetre at a time towards its triangle's middle until it stands on it.
                for _ in 0..3 {
                    if d2 == i64::MAX || self.locate(q, near, y).is_some() {
                        break;
                    }
                    let [a, b, c] = self.tri(q, t);
                    let m = [(a[0] + b[0] + c[0]) / 3, (a[1] + b[1] + c[1]) / 3];
                    near = [
                        near[0] + (m[0] - near[0]).signum(),
                        near[1] + (m[1] - near[1]).signum(),
                    ];
                }
                (d2, k, q, near)
            })
            .min()
            .filter(|&(d2, ..)| d2 <= sq(tol))
            .map(|(_, _, q, near)| Spot {
                piece: q,
                at: [near[0], y, near[1]],
            })
    }

    /// As [`Map::spot`], by the mover's rule (#6708): the dry piece of the patch of `node` holding `at` (µm, the node's
    /// frame) itself, not `at` rounded to the millimetre, its corners × 1000 and its edges included, on the floor's
    /// patch or the open ground's squares that hold the exact point (a square left out skipped), at any height: whether
    /// `crate::mover::Surface::place` holds a body there. Of several, the nearest `at.y` in height, then the square
    /// first in [`squares_at`]' order, then the piece's number (the mover may take another of them). The spot is `at`
    /// rounded to the millimetre, at the piece's height: for which piece, not a point to route from.
    pub fn spot_exact(&self, node: Id, at: Vec3) -> Option<Spot> {
        let u = [at.x, at.z];
        let pu = [i128::from(u[0]), i128::from(u[1])];
        let lists: Vec<(usize, &Vec<u32>)> = match self.by_patch.get(&(node, None)) {
            Some(l) => vec![(0, l)],
            None => squares_by(u, SQUARE * 1000)
                .enumerate()
                .filter_map(|(k, sq)| Some((k, self.by_patch.get(&(node, Some(sq)))?)))
                .collect(),
        };
        let holds = |q: u32| {
            let rec = &self.pieces[q as usize];
            (0..rec.piece.triangles.len() as u32).any(|t| {
                if let Some(bx) = rec.bounds.get(t as usize)
                    && (u[0] < bx[0] * 1000
                        || u[1] < bx[1] * 1000
                        || u[0] > bx[2] * 1000
                        || u[1] > bx[3] * 1000)
                {
                    return false;
                }
                let c = self
                    .tri(q, t)
                    .map(|v| [i128::from(v[0]) * 1000, i128::from(v[1]) * 1000]);
                (0..3).all(|k| {
                    let (a, b) = (c[k], c[(k + 1) % 3]);
                    (b[0] - a[0]) * (pu[1] - a[1]) - (b[1] - a[1]) * (pu[0] - a[0]) >= 0
                })
            })
        };
        let y = mm(at.y);
        lists
            .into_iter()
            .flat_map(|(k, l)| l.iter().map(move |&q| (k, q)))
            .filter(|&(_, q)| self.dry(q) && holds(q))
            .filter_map(|(k, q)| {
                let h = self.pieces[q as usize]
                    .piece
                    .vertices
                    .first()
                    .map(|v| i64::from(v[1]))?;
                Some(((h - y).abs(), k, q, h))
            })
            .min()
            .map(|(.., q, h)| Spot {
                piece: q,
                at: [mm(at.x), h, mm(at.z)],
            })
    }

    /// The dry ground of `node` whose triangles meet the box `b` (least x and z, most x and z, µm, the node's frame), for
    /// many questions about one neighbourhood (#8000: a rise asks up to thousands of points round its place).
    pub(crate) fn ground_in(&self, node: Id, b: [i64; 4]) -> GroundIn {
        let lists: Vec<&Vec<u32>> = match self.by_patch.get(&(node, None)) {
            Some(l) => vec![l],
            None => {
                let sq = |v: i64| v.div_euclid(SQUARE * 1000) as i32;
                // A point on a square's line is held by the squares on both its sides.
                (sq(b[0] - 1)..=sq(b[2]))
                    .flat_map(|i| (sq(b[1] - 1)..=sq(b[3])).map(move |j| (i, j)))
                    .filter_map(|k| self.by_patch.get(&(node, Some(k))))
                    .collect()
            }
        };
        let water = lists.iter().any(|l| l.iter().any(|&q| !self.dry(q)));
        let mut out = Vec::new();
        for &q in lists.into_iter().flatten().filter(|&&q| self.dry(q)) {
            let rec = &self.pieces[q as usize];
            let Some(y) = rec.piece.vertices.first().map(|v| i64::from(v[1]) * 1000) else {
                continue;
            };
            for t in 0..rec.piece.triangles.len() as u32 {
                let v = self.tri(q, t).map(|p| [p[0] * 1000, p[1] * 1000]);
                let (xs, zs) = (v.map(|p| p[0]), v.map(|p| p[1]));
                let least = |v: [i64; 3]| v.into_iter().fold(i64::MAX, i64::min);
                let most = |v: [i64; 3]| v.into_iter().fold(i64::MIN, i64::max);
                let bb = [least(xs), least(zs), most(xs), most(zs)];
                if bb[0] <= b[2] && bb[1] <= b[3] && bb[2] >= b[0] && bb[3] >= b[1] {
                    out.push(DryTri {
                        corners: v,
                        bounds: bb,
                        y,
                        piece: q,
                    });
                }
            }
        }
        GroundIn {
            tris: out,
            around: b,
            last: std::cell::Cell::new(0),
            asked: std::cell::Cell::new(0),
            cells: std::cell::OnceCell::new(),
            water,
        }
    }

    fn vert(&self, q: u32, k: u32) -> [i64; 2] {
        vert(&self.pieces[q as usize].piece, k)
    }

    /// The triangle of piece `q` holding `p` (edges included), counter-clockwise.
    fn locate(&self, q: u32, p: [i64; 2], y: i64) -> Option<u32> {
        let rec = &self.pieces[q as usize];
        let pc = &rec.piece;
        if pc.vertices.first().is_none_or(|v| i64::from(v[1]) != y) {
            return None;
        }
        (0..pc.triangles.len() as u32).find(|&t| {
            // A triangle holds only points in its box (its edges included): the others are not tried (S7).
            if let Some(bx) = rec.bounds.get(t as usize)
                && (p[0] < bx[0] || p[1] < bx[1] || p[0] > bx[2] || p[1] > bx[3])
            {
                return false;
            }
            let [a, b, c] = self.tri(q, t);
            cross(a, b, p) >= 0 && cross(b, c, p) >= 0 && cross(c, a, p) >= 0
        })
    }

    /// How far the point `p` (mm, the piece's frame) lies off piece `q`, mm (0 on it).
    pub fn off_piece(&self, q: u32, p: [i64; 2]) -> i64 {
        self.gap(q, p).1.isqrt()
    }

    /// The triangle of piece `q` nearest `p`, the squared distance to it (0 inside), and its point nearest `p` (`p`
    /// itself inside).
    fn gap(&self, q: u32, p: [i64; 2]) -> (u32, i64, [i64; 2]) {
        let rec = &self.pieces[q as usize];
        gap_in(&rec.piece, &rec.bounds, p)
    }

    /// Triangle `t` of piece `q`, its corners counter-clockwise.
    fn tri(&self, q: u32, t: u32) -> [[i64; 2]; 3] {
        tri(&self.pieces[q as usize].piece, t)
    }

    fn tri_idx(&self, q: u32, t: u32) -> [u32; 3] {
        tri_idx(&self.pieces[q as usize].piece, t)
    }

    /// Piece `q`'s triangles' neighbours, built on first use: from the map's cache, else `s`'s.
    fn adjacency<'m>(&'m self, s: &'m mut Scratch, q: u32) -> &'m [[u32; 3]] {
        if let Some(a) = self.pieces[q as usize].adj.get() {
            return a;
        }
        s.adj.entry(q).or_insert_with(|| {
            let n = self.pieces[q as usize].piece.triangles.len() as u32;
            let mut edges: HashMap<(u32, u32), (u32, usize)> =
                HashMap::with_capacity(n as usize * 3);
            let mut adj = vec![[NONE; 3]; n as usize];
            for t in 0..n {
                let v = self.tri_idx(q, t);
                for k in 0..3 {
                    let (a, b) = (v[k], v[(k + 1) % 3]);
                    if let Some((u, e)) = edges.remove(&(b, a)) {
                        adj[t as usize][k] = u;
                        adj[u as usize][e] = t;
                    } else {
                        edges.insert((a, b), (t, k));
                    }
                }
            }
            adj
        })
    }

    /// The line inside piece `q` from `s` to `t` (mm, its frame): straight where the two walk straight to each other
    /// on the piece; else, on a piece with no hole, a search over its triangles and string pulling; on a piece with a
    /// hole, the shorter of that and the corner search's line (#5595). An end off the piece (a doorway's meet may lie a
    /// few millimetres off it) is first moved to its nearest point.
    pub fn line(&mut self, q: u32, s: [i64; 2], t: [i64; 2]) -> Vec<[i64; 2]> {
        self.line_from(q, s, None, t)
    }

    /// As [`Map::line`], for a body at `side` (µm, the piece's frame): a start on a point where two parts of the
    /// piece's edge touch leaves only into the fan of triangles on the body's side of it (#5595). With no `side`, it
    /// may leave into any fan round it.
    pub fn line_from(
        &mut self,
        q: u32,
        s: [i64; 2],
        side: Option<[i64; 2]>,
        t: [i64; 2],
    ) -> Vec<[i64; 2]> {
        let mut scratch = std::mem::take(&mut self.scratch);
        let line = self.line_full(&mut scratch, q, s, side, t).line;
        self.keep(&mut scratch);
        self.scratch = scratch;
        line
    }

    /// For tests (#5595): [`Map::line`], with what was weighed for it and what it cost.
    #[doc(hidden)]
    pub fn line_probe(&mut self, q: u32, s: [i64; 2], t: [i64; 2]) -> LineProbe {
        let mut scratch = std::mem::take(&mut self.scratch);
        (scratch.walks, scratch.pops) = (0, 0);
        let mut probe = self.line_full(&mut scratch, q, s, None, t);
        (probe.walks, probe.pops) = (scratch.walks, scratch.pops);
        probe.corners = (self.pieces[q as usize].corners.get()).map_or(0, |c| c.list.len());
        self.keep(&mut scratch);
        self.scratch = scratch;
        probe
    }

    /// For tests (#5595): the line before #5595, the pulled line through the chain of triangles alone, to measure
    /// [`Map::line`] against.
    #[doc(hidden)]
    pub fn line_by_chain(&mut self, q: u32, s: [i64; 2], t: [i64; 2]) -> Vec<[i64; 2]> {
        let mut scratch = std::mem::take(&mut self.scratch);
        let ((ts, _, s), (tt, _, t)) = (self.gap(q, s), self.gap(q, t));
        let line = if ts == tt {
            vec![s, t]
        } else {
            self.chain_line(&mut scratch, q, (ts, s), (tt, t))
        };
        self.keep(&mut scratch);
        self.scratch = scratch;
        line
    }

    /// For tests (#5595): gives piece `q` the shape `piece` (its frame and ground kept), as a piece of a record of its
    /// own, to ask lines on a shape no world gives exactly.
    #[doc(hidden)]
    pub fn reshape_for_test(&mut self, q: u32, piece: Piece) {
        let old = &mut self.pieces[q as usize];
        old.body = Arc::new(PieceBody {
            frame: old.frame,
            bounds: bounds_of(&piece),
            piece,
            water: old.water,
            adj: OnceLock::new(),
            corners: OnceLock::new(),
        });
        old.dist = None;
        self.scratch.adj.remove(&q);
    }

    /// [`Map::line`] on a shared map, with `scratch`'s caches.
    fn line_in(&self, scratch: &mut Scratch, q: u32, s: [i64; 2], t: [i64; 2]) -> Vec<[i64; 2]> {
        self.line_full(scratch, q, s, None, t).line
    }

    /// [`Map::line_in`] for a body at `side` ([`Map::line_from`]), with what was weighed for it.
    fn line_full(
        &self,
        scratch: &mut Scratch,
        q: u32,
        s: [i64; 2],
        side: Option<[i64; 2]>,
        t: [i64; 2],
    ) -> LineProbe {
        let ((ts, _, s), (tt, _, t)) = (self.gap(q, s), self.gap(q, t));
        // A start on a vertex, with the body's side: the fan it leaves into, and a triangle of it to start in.
        let side = side.and_then(|h| {
            self.adjacency(scratch, q);
            let rec = &self.pieces[q as usize];
            side_at(&rec.piece, &rec.bounds, self.adj_of(scratch, q), s, h)
        });
        let ts = side.as_ref().map_or(ts, |(k, _)| *k);
        let side = side.map(|(_, fan)| fan);
        if ts == tt {
            return LineProbe {
                line: vec![s, t],
                ..LineProbe::default()
            };
        }
        self.adjacency(scratch, q);
        // The same both ways: the walk and the corner search go from the lower end (by its coordinates), the line is
        // turned round after.
        let back = t < s;
        let (lo, hi) = if back {
            ((tt, t), (ts, s))
        } else {
            ((ts, s), (tt, t))
        };
        // The start's fan, at whichever end it is.
        let (sa, sb) = if back {
            (None, side.as_deref())
        } else {
            (side.as_deref(), None)
        };
        scratch.walks += 1;
        if self.sees(
            self.adj_of(scratch, q),
            q,
            sa.map_or(Start::In(lo.0), Start::At),
            lo.1,
            hi.1,
            sb,
        ) {
            return LineProbe {
                line: vec![s, t],
                ..LineProbe::default()
            };
        }
        let turned = |mut l: Vec<[i64; 2]>| {
            if back {
                l.reverse();
            }
            // A corner the line passes twice (string pulling's), or an end standing on a corner, is one point.
            l.dedup();
            l
        };
        let chain = turned(self.chain_line(scratch, q, lo, hi));
        // From a start on a vertex with the body's side, the pulled line may leave into another fan round it (the
        // chain's sides all meet at the start, so pulling never sees the pinch): its first leg is walked from the side.
        let fits = side.as_deref().is_none_or(|f| {
            chain
                .get(1)
                .is_none_or(|&n| self.sees(self.adj_of(scratch, q), q, Start::At(f), s, n, None))
        });
        // A piece with no hole has one chain of triangles between two of them: its pulled line is the shortest.
        let corner = (self.pieces[q as usize].piece.outline.len() > 1 || !fits)
            .then(|| self.corner_line(scratch, q, lo, hi, (sa, sb)))
            .flatten()
            .map(turned);
        let line = match &corner {
            Some(c) if !fits || um_len(c) <= um_len(&chain) => c.clone(),
            _ => chain.clone(),
        };
        LineProbe {
            line,
            corner,
            chain: Some(chain),
            ..LineProbe::default()
        }
    }

    /// Piece `q`'s triangles' neighbours, once [`Map::adjacency`] has built them.
    fn adj_of<'m>(&'m self, s: &'m Scratch, q: u32) -> &'m [[u32; 3]] {
        match self.pieces[q as usize].adj.get() {
            Some(a) => a,
            None => &s.adj[&q],
        }
    }

    /// Whether the straight walk from `a` to `b` (mm) stays on piece `q`, its edges included (#5595): across the
    /// triangles it passes, from `from`, by exact integer side tests, no point made on the way. Where it meets a
    /// triangle's corner it goes on into whichever triangle of that corner's fan it enters: the triangles round it
    /// joined by their sides to the one it came in by, never across a point where two parts of the piece's edge
    /// touch, which nothing can walk through. A walk from `Start::In` that starts on a vertex may leave into any fan
    /// round it: a body standing on a pinch stands in all of them. It fails where it would cross an edge of the piece,
    /// or leave a corner into no triangle of its fan. With `to`, `b` is a corner, reached only from within that fan; an
    /// end `b` on a pinch with no `to` is reached from any fan.
    fn sees(
        &self,
        adj: &[[u32; 3]],
        q: u32,
        from: Start,
        a: [i64; 2],
        b: [i64; 2],
        to: Option<&[u32]>,
    ) -> bool {
        let rec = &self.pieces[q as usize];
        let ends = |k: u32| to.is_none_or(|f| f.contains(&k));
        let n = rec.piece.triangles.len();
        let d = [b[0] - a[0], b[1] - a[1]];
        let side = |c: [i64; 2]| cross(a, b, c).signum();
        let holds =
            |c: &[[i64; 2]; 3], p: [i64; 2]| (0..3).all(|k| cross(c[k], c[(k + 1) % 3], p) >= 0);
        // Where the walk leaves triangle `c`, past its point `here`: across edge `k` (from the walk's right to its
        // left, as the edges run), else at a corner of `c` on the walk's line, ahead of `here`.
        let leaves = |c: &[[i64; 2]; 3], here: [i64; 2]| -> Option<Result<usize, [i64; 2]>> {
            if let Some(k) = (0..3).find(|&k| side(c[k]) < 0 && side(c[(k + 1) % 3]) > 0) {
                return Some(Ok(k));
            }
            c.iter()
                .find(|&&v| side(v) == 0 && (v[0] - here[0]) * d[0] + (v[1] - here[1]) * d[1] > 0)
                .map(|&v| Err(v))
        };
        let (mut here, mut tri, mut fan) = match from {
            Start::In(t) => {
                let c = self.tri(q, t);
                if !holds(&c, a) {
                    return false;
                }
                if c.contains(&a) {
                    // Standing on a vertex: a body there stands in every fan round it, a pinch's too, so the walk
                    // may leave into any of them.
                    (a, None, round_at(&rec.piece, &rec.bounds, a))
                } else {
                    (a, Some(t), Vec::new())
                }
            }
            Start::At(f) => (a, None, f.to_vec()),
        };
        for _ in 0..4 * n + 8 {
            let Some(t) = tri else {
                // At the corner `here`: on into the triangle of its fan that the walk enters.
                let mut next = None;
                for &k in &fan {
                    let c = self.tri(q, k);
                    if holds(&c, b) {
                        return ends(k);
                    }
                    if let Some(e) = leaves(&c, here) {
                        next = Some((k, e));
                        break;
                    }
                }
                match next {
                    None => return false,
                    Some((k, Ok(e))) => match adj[k as usize][e] {
                        NONE => return false,
                        w => tri = Some(w),
                    },
                    Some((k, Err(v))) => (here, fan) = (v, fan_at(&rec.piece, adj, k, v)),
                }
                continue;
            };
            let c = self.tri(q, t);
            if holds(&c, b) {
                return ends(t);
            }
            match leaves(&c, here) {
                Some(Ok(e)) => match adj[t as usize][e] {
                    NONE => return false,
                    w => tri = Some(w),
                },
                Some(Err(v)) => (here, tri, fan) = (v, None, fan_at(&rec.piece, adj, t, v)),
                // Standing on a corner of `c` and walking out of it: on from that corner, within its fan.
                None if c.contains(&here) => (tri, fan) = (None, fan_at(&rec.piece, adj, t, here)),
                None => return false,
            }
        }
        false
    }

    /// Piece `q`'s turning corners and which see each other, built on first use ([`Corners`]): each pair the edge
    /// lets a shortest line bend round at both ends ([`Corner::rounds`]) is walked once, from the lower-numbered.
    fn corners(&self, adj: &[[u32; 3]], q: u32) -> &Corners {
        let rec = &self.pieces[q as usize];
        rec.corners.get_or_init(|| {
            let list = corners_of(&rec.piece, adj);
            let mut seen = vec![Vec::new(); list.len()];
            for i in 0..list.len() {
                for j in i + 1..list.len() {
                    let (c, d) = (&list[i], &list[j]);
                    if c.rounds(d.at)
                        && d.rounds(c.at)
                        && self.sees(adj, q, Start::At(&c.tris), c.at, d.at, Some(&d.tris))
                    {
                        let l = um(c.at, d.at) as i64;
                        seen[i].push((j as u32, l));
                        seen[j].push((i as u32, l));
                    }
                }
            }
            Corners { list, seen }
        })
    }

    /// For tests (#5595): piece `q`'s turning corners and which see each other, built now if not yet: how many
    /// corners, and how many pairs see each other.
    #[doc(hidden)]
    pub fn corner_counts(&mut self, q: u32) -> (usize, usize) {
        let mut scratch = std::mem::take(&mut self.scratch);
        self.adjacency(&mut scratch, q);
        let c = self.corners(self.adj_of(&scratch, q), q);
        let counts = (c.list.len(), c.seen.iter().map(Vec::len).sum::<usize>() / 2);
        self.keep(&mut scratch);
        self.scratch = scratch;
        counts
    }

    /// The shortest line inside piece `q` from `a` to `b` (mm, each with the triangle that holds it), bending only at
    /// the piece's turning corners (#5595): A* over the two ends and the corners, a leg's cost its length in µm and the
    /// guess to the end the straight distance. Corner to corner, the legs are the piece's kept ones ([`Map::corners`]);
    /// from `a` and to `b`, a leg to a corner a line may bend round is walked ([`Map::sees`]) only when it would bring
    /// that corner, or `b`, nearer. Equal costs go to the corner first in the corners' order, by their coordinates.
    /// An end on a vertex with a fan in `fans` (the body's side, [`Map::line_from`]) is left or reached within that
    /// fan only. None when it finds no line.
    fn corner_line(
        &self,
        scratch: &mut Scratch,
        q: u32,
        a: (u32, [i64; 2]),
        b: (u32, [i64; 2]),
        fans: (Option<&[u32]>, Option<&[u32]>),
    ) -> Option<Vec<[i64; 2]>> {
        let adj = self.adj_of(scratch, q);
        let Corners { list, seen } = self.corners(adj, q);
        let at = |i: usize| match i {
            0 => a.1,
            1 => b.1,
            _ => list[i - 2].at,
        };
        let n = list.len() + 2;
        let (mut g, mut prev, mut done) = (vec![i128::MAX; n], vec![0; n], vec![false; n]);
        let (mut walks, mut pops) = (0, 0);
        let mut heap = BinaryHeap::new();
        g[0] = 0;
        heap.push(Reverse((um(a.1, b.1), 0usize)));
        while let Some(Reverse((_, u))) = heap.pop() {
            if done[u] {
                continue;
            }
            done[u] = true;
            pops += 1;
            if u == 1 {
                break;
            }
            // The legs on from `u` worth trying: (where to, the cost there, whether it must be walked first). The
            // straight walk from end to end was tested before the search.
            let legs: Vec<(usize, i128, bool)> = if u == 0 {
                (list.iter().enumerate())
                    .filter(|(_, c)| c.rounds(a.1))
                    .map(|(k, c)| (k + 2, um(a.1, c.at), true))
                    .collect()
            } else {
                let c = &list[u - 2];
                let on = seen[u - 2]
                    .iter()
                    .map(|&(k, l)| (k as usize + 2, g[u] + i128::from(l), false));
                let end = c.rounds(b.1).then(|| (1, g[u] + um(c.at, b.1), true));
                on.chain(end).collect()
            };
            for (w, cost, walk) in legs {
                if done[w] || cost >= g[w] {
                    continue;
                }
                if walk {
                    walks += 1;
                    let from = if u == 0 {
                        fans.0.map_or(Start::In(a.0), Start::At)
                    } else {
                        Start::At(&list[u - 2].tris)
                    };
                    let to = if w > 1 {
                        Some(&list[w - 2].tris[..])
                    } else {
                        fans.1
                    };
                    if !self.sees(adj, q, from, at(u), at(w), to) {
                        continue;
                    }
                }
                (g[w], prev[w]) = (cost, u);
                heap.push(Reverse((cost + um(at(w), b.1), w)));
            }
        }
        scratch.walks += walks;
        scratch.pops += pops;
        if !done[1] {
            return None;
        }
        let mut line = vec![b.1];
        let mut k = 1;
        while k != 0 {
            k = prev[k];
            line.push(at(k));
        }
        line.reverse();
        Some(line)
    }

    /// Today's line inside piece `q` from `s` in triangle `ts` to `t` in `tt`: a search over the triangles by the
    /// distance between their middles, then string pulling through that one chain.
    fn chain_line(
        &self,
        scratch: &mut Scratch,
        q: u32,
        (ts, s): (u32, [i64; 2]),
        (tt, t): (u32, [i64; 2]),
    ) -> Vec<[i64; 2]> {
        let mut pops = 0;
        let adj = self.adjacency(scratch, q);
        let n = self.pieces[q as usize].piece.triangles.len();
        let mid = |m: &Map, k: u32| {
            let [a, b, c] = m.tri(q, k);
            [(a[0] + b[0] + c[0]) / 3, (a[1] + b[1] + c[1]) / 3]
        };
        let mut g = vec![i64::MAX; n];
        let mut prev = vec![NONE; n];
        let mut heap = BinaryHeap::new();
        g[ts as usize] = 0;
        heap.push(Reverse((len2(mid(self, ts), t), ts)));
        while let Some(Reverse((_, u))) = heap.pop() {
            pops += 1;
            if u == tt {
                break;
            }
            let mu = mid(self, u);
            for &w in &adj[u as usize] {
                if w == NONE {
                    continue;
                }
                let mw = mid(self, w);
                let c = g[u as usize] + len2(mu, mw);
                if c < g[w as usize] {
                    g[w as usize] = c;
                    prev[w as usize] = u;
                    heap.push(Reverse((c + len2(mw, t), w)));
                }
            }
        }
        if prev[tt as usize] == NONE {
            scratch.pops += pops;
            return vec![s, t];
        }
        let mut chain = vec![tt];
        while *chain.last().expect("one") != ts {
            chain.push(prev[*chain.last().expect("one") as usize]);
        }
        chain.reverse();
        // The channel: each shared edge, its left and right as seen going through it.
        let mut portals = vec![(s, s)];
        for w in chain.windows(2) {
            let v = self.tri_idx(q, w[0]);
            let k = (0..3)
                .find(|&k| adj[w[0] as usize][k] == w[1])
                .expect("neighbours");
            let (r, l) = (self.vert(q, v[k]), self.vert(q, v[(k + 1) % 3]));
            portals.push((l, r));
        }
        portals.push((t, t));
        // A start on a shared edge is in the triangle past it too: the channel starts past the last such edge. String
        // pulling from a point on its first edge, between that edge's ends, took the edge's far end for a corner it
        // had crossed, and went out to it and back (#5595).
        let on = |(l, r): ([i64; 2], [i64; 2])| {
            cross(l, r, s) == 0
                && (l[0] - s[0]) * (r[0] - s[0]) + (l[1] - s[1]) * (r[1] - s[1]) <= 0
        };
        if let Some(k) = (1..portals.len() - 1).rev().find(|&k| on(portals[k])) {
            portals.drain(1..=k);
        }
        scratch.pops += pops;
        funnel(&portals)
    }

    /// The cached length of the line inside piece `q` between portals `p` and `r`, mm: measured from the
    /// lower-numbered portal, so the same whichever way it is first asked (a line may differ a little by its
    /// direction).
    fn between(&self, s: &mut Scratch, q: u32, p: u32, r: u32) -> u32 {
        let key = (p.min(r), p.max(r));
        if let Some(&d) = (self.pieces[q as usize].dist.as_ref()).and_then(|m| m.get(&key)) {
            return d;
        }
        if let Some(&d) = s.dist.get(&(q, key.0, key.1)) {
            return d;
        }
        let (a, b) = (
            self.portals[key.0 as usize].mid(),
            self.portals[key.1 as usize].mid(),
        );
        let line = self.line_in(s, q, a, b);
        let d = line.windows(2).map(|w| len2(w[0], w[1])).sum::<i64>() as u32;
        s.dist.insert((q, key.0, key.1), d);
        d
    }

    /// The length of the line inside piece `q` from `a` to `b` (mm), uncached.
    fn run(&self, s: &mut Scratch, q: u32, a: [i64; 2], b: [i64; 2]) -> u32 {
        let line = self.line_in(s, q, a, b);
        line.windows(2).map(|w| len2(w[0], w[1])).sum::<i64>() as u32
    }

    /// What `scratch` found joins the map's caches; its working state stays with it.
    pub fn keep(&mut self, scratch: &mut Scratch) {
        for (q, adj) in scratch.adj.drain() {
            // Built from the piece's triangles alone: the same whichever map builds it first.
            let _ = self.pieces[q as usize].body.adj.set(adj);
        }
        for ((q, p, r), d) in scratch.dist.drain() {
            let dist = self.pieces[q as usize].dist.get_or_insert_default();
            Arc::make_mut(dist).insert((p, r), d);
        }
    }

    /// For a link too narrow for this map's class: its door, if one stands in it, and both widths.
    fn widths(&self, l: u32, why: &str) -> String {
        let link = &self.links[l as usize];
        if why != "link-too-narrow" || link.width == 0 {
            return String::new();
        }
        let r = self.size.radius_mm();
        let door = link
            .door
            .map_or(String::new(), |d| format!(" (door {})", show(d)));
        format!(
            ": the {}{door} is {} mm wide; a {} body is {} mm wide, {} mm with its clearance",
            format!("{:?}", link.kind).to_lowercase(),
            link.width / 1000,
            self.size.name(),
            2 * r,
            2 * (r + MARGIN)
        )
    }

    /// Why a body with `has` cannot cross link `l` now, if it cannot.
    fn refuse(&self, tree: &Tree, l: u32, has: Mask) -> Option<&'static str> {
        let link = &self.links[l as usize];
        if let Some(b) = link.blocked {
            return Some(b);
        }
        let need = needs(link.kind);
        if let Some((_, why)) = LACKS
            .iter()
            .find(|(bit, _)| need & bit != 0 && has & bit == 0)
        {
            return Some(*why);
        }
        if let Some(d) = link.door
            && has & HANDS == 0
        {
            let shut = tree
                .handle(d)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.fields().get(&F_OPEN).cloned())
                != Some(Value::Uint(1));
            if shut {
                return Some("door-needs-hands");
            }
        }
        None
    }

    /// A* over portals from `from` to `to` for a body with `has`: whether the goal was reached (the way back is left in
    /// `seen`), how many portals were taken from the queue, and the links it came to and could not use, each with
    /// why and how near its far end is to the goal. The start's leg to each portal of its piece, and each portal's leg
    /// to the goal on the goal's piece, is the line inside that piece, as between two portals (#6717): a straight
    /// leg cuts through what stands on the piece, so the way to a portal behind a building beside the walker looked
    /// as short as the way through the portal at its side, and walkers walked to one edge and back round to another.
    /// `cross` says whether it may cross links: without, it goes over the patches of one node alone.
    fn search(
        &self,
        sc: &mut Scratch,
        tree: &Tree,
        from: Spot,
        to: Spot,
        has: Mask,
        cross: bool,
    ) -> (bool, u32, Vec<Failed>) {
        sc.stamp = sc.stamp.wrapping_add(1);
        let stamp = sc.stamp;
        let goal = self.portals.len() as u32;
        let goal_w = self.world(to.piece, to.at);
        let goal_xz = [to.at[0], to.at[2]];
        let start_xz = [from.at[0], from.at[2]];
        // From a piece back to it (a shore left and come back to): the direct line inside it is weighed by
        // [`Map::route`], not here, so the goal is reached from the start's piece only after leaving it.
        let same = from.piece == to.piece;
        // Ties between ways of one cost are broken by where things are, never by their numbers (#5963): a local
        // rebuild numbers the portals of the squares it cuts again otherwise than a whole build, and both must choose
        // one way. The queue takes the nearer to the goal first, then the least `key`; a portal reached at one cost
        // from two is reached from the one of least `key`, whichever came first.
        let key = |p: u32| -> Key {
            if p == NONE {
                ([i64::MIN; 3], [i64::MIN; 2], [i64::MIN; 2])
            } else if p == goal {
                (goal_w, goal_xz, goal_xz)
            } else {
                let q = &self.portals[p as usize];
                (q.world, q.a, q.b)
            }
        };
        let mut heap: BinaryHeap<Reverse<(u32, u32, Key, u32)>> = BinaryHeap::new();
        let relax = |seen: &mut Vec<(u32, u32, u32, u32)>,
                     closed: &[u32],
                     heap: &mut BinaryHeap<Reverse<(u32, u32, Key, u32)>>,
                     node: u32,
                     g: u32,
                     h: u32,
                     prev: u32,
                     via: u32| {
            let s = &mut seen[node as usize];
            if s.0 != stamp
                || (closed[node as usize] != stamp
                    && (g < s.1 || (g == s.1 && key(prev) < key(s.2))))
            {
                *s = (stamp, g, prev, via);
                heap.push(Reverse((g.saturating_add(h), h, key(node), node)));
            }
        };
        let h_of = |m: &Map, p: u32| (len3(m.portals[p as usize].world, goal_w)) as u32;
        for k in 0..self.pieces[from.piece as usize].portals.len() {
            let p = self.pieces[from.piece as usize].portals[k];
            if self.shore_shut(p, has) {
                continue;
            }
            let mid = self.portals[p as usize].mid();
            let g = self.run(sc, from.piece, start_xz, mid);
            let h = h_of(self, p);
            relax(
                &mut sc.seen,
                &sc.closed,
                &mut heap,
                p,
                g,
                h,
                NONE,
                from.piece,
            );
        }
        let mut searched = 0u32;
        let mut failed: Vec<Failed> = Vec::new();
        let mut found = false;
        while let Some(Reverse((f, _, _, u))) = heap.pop() {
            let (_, g, ..) = sc.seen[u as usize];
            if u == goal {
                found = true;
                break;
            }
            if f > g.saturating_add(h_of(self, u)) || sc.closed[u as usize] == stamp {
                continue;
            }
            searched += 1;
            sc.closed[u as usize] = stamp;
            let pieces = self.portals[u as usize].pieces;
            for q in pieces {
                if q == NONE {
                    continue;
                }
                // From the start's own piece back to it, only after leaving it: its line inside the piece is the
                // direct route, which [`Map::route`] weighs against this search.
                if q == to.piece && !(same && sc.seen[u as usize].3 == q) {
                    let mid = self.portals[u as usize].mid();
                    let d = self.run(sc, q, mid, goal_xz);
                    relax(&mut sc.seen, &sc.closed, &mut heap, goal, g + d, 0, u, q);
                }
                for k in 0..self.pieces[q as usize].portals.len() {
                    let r = self.pieces[q as usize].portals[k];
                    if r == u || self.shore_shut(r, has) {
                        continue;
                    }
                    let d = self.between(sc, q, u, r);
                    let h = h_of(self, r);
                    relax(
                        &mut sc.seen,
                        &sc.closed,
                        &mut heap,
                        r,
                        g.saturating_add(d),
                        h,
                        u,
                        q,
                    );
                }
            }
            let (l, side) = (self.portals[u as usize].link, self.portals[u as usize].side);
            // Never straight back across the link just crossed: that lands on another portal of the end the body
            // went in by, a doorway used as a bridge between two squares' pieces of the open ground, which no walk
            // follows (#3187). Ground there is reached across the pieces.
            if cross && l != NONE && sc.seen[u as usize].3 != LINK | l {
                if let Some(why) = self.refuse(tree, l, has).filter(|_| !self.ashore(l, side)) {
                    let far = self.links[l as usize].ends[1 - side as usize]
                        .iter()
                        .map(|&r| len3(self.portals[r as usize].world, goal_w))
                        .min()
                        .unwrap_or_else(|| len3(self.portals[u as usize].world, goal_w));
                    failed.push((l, why, far));
                    continue;
                }
                let cost = self.links[l as usize].cost;
                for k in 0..self.links[l as usize].ends[1 - side as usize].len() {
                    let r = self.links[l as usize].ends[1 - side as usize][k];
                    let h = h_of(self, r);
                    relax(
                        &mut sc.seen,
                        &sc.closed,
                        &mut heap,
                        r,
                        g.saturating_add(cost),
                        h,
                        u,
                        LINK | l,
                    );
                }
            }
        }
        (found, searched, failed)
    }

    /// The portals from the start to the goal of the last search, each with how it was reached.
    fn chain(&self, sc: &Scratch) -> Vec<(u32, u32)> {
        let mut chain = Vec::new();
        let mut at = self.portals.len() as u32;
        while at != NONE {
            let (_, _, prev, via) = sc.seen[at as usize];
            chain.push((at, via));
            at = prev;
        }
        chain.reverse();
        chain
    }

    /// The route for a body with abilities `has` from `from` to `to`, door states read from `tree`. A search never
    /// runs on the clock thread ([`crate::commit::off_clock`], K18b #3175): the world's planner runs it.
    pub fn route(
        &mut self,
        tree: &Tree,
        from: Spot,
        to: Spot,
        has: Mask,
    ) -> Result<Route, Refusal> {
        let mut scratch = std::mem::take(&mut self.scratch);
        let r = self.route_in(&mut scratch, tree, from, to, has);
        self.keep(&mut scratch);
        self.scratch = scratch;
        r
    }

    /// [`Map::route`] on a map shared by several threads, each with its own `sc` (N17b, #3255): the same route.
    pub fn route_in(
        &self,
        sc: &mut Scratch,
        tree: &Tree,
        from: Spot,
        to: Spot,
        has: Mask,
    ) -> Result<Route, Refusal> {
        self.route_from(sc, tree, from, None, to, has)
    }

    /// [`Map::route_in`] for a body at `side` (µm, the start piece's frame): its first line leaves a start on a
    /// point where two parts of the piece's edge touch into the body's side only ([`Map::line_from`], #5595).
    pub fn route_from(
        &self,
        sc: &mut Scratch,
        tree: &Tree,
        from: Spot,
        side: Option<[i64; 2]>,
        to: Spot,
        has: Mask,
    ) -> Result<Route, Refusal> {
        self.route_by(sc, tree, from, side, to, has, true)
    }

    /// [`Map::route_from`] that crosses no link: the way over the ground of the node the body stands on, round a
    /// building and never through it. What a leg of a planned walk is (#8275): the walk crosses a link only as a leg's
    /// end, so a leg's line that led through a doorway led its walker to a place it could not go on from.
    /// `no-route` where the two ends are joined by links alone, or not at all.
    pub fn route_on_node(
        &self,
        sc: &mut Scratch,
        tree: &Tree,
        from: Spot,
        side: Option<[i64; 2]>,
        to: Spot,
        has: Mask,
    ) -> Result<Route, Refusal> {
        self.route_by(sc, tree, from, side, to, has, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn route_by(
        &self,
        sc: &mut Scratch,
        tree: &Tree,
        from: Spot,
        side: Option<[i64; 2]>,
        to: Spot,
        has: Mask,
        cross: bool,
    ) -> Result<Route, Refusal> {
        crate::commit::off_clock();
        sc.fit(self.portals.len());
        let goal_xz = [to.at[0], to.at[2]];
        let start_xz = [from.at[0], from.at[2]];
        let direct = (from.piece == to.piece).then(|| {
            let first_line = (self.line_full(sc, from.piece, start_xz, side, goal_xz)).line;
            let length = first_line.windows(2).map(|w| len2(w[0], w[1])).sum::<i64>() as u64;
            Route {
                size: self.size,
                hops: vec![Hop::Patch {
                    at: self.pieces[from.piece as usize].at,
                    piece: from.piece,
                }],
                length,
                crossed: Vec::new(),
                first_line,
                waypoints: Vec::new(),
                searched: 0,
            }
        });
        // On one piece, the line inside it, unless a shore this body may cross leaves it: across a pond may be shorter
        // than round it.
        let shore = cross
            && has & (WADE | SWIM) != 0
            && self.pieces[from.piece as usize].portals.iter().any(|&p| {
                let l = self.portals[p as usize].link;
                l != NONE && matches!(self.links[l as usize].kind, Kind::Wade | Kind::Swim)
            });
        let direct = match direct {
            Some(d) if !shore => return Ok(d),
            d => d,
        };
        let (found, searched, failed) = self.search(sc, tree, from, to, has, cross);
        if let Some(d) = direct
            && (!found || u64::from(sc.seen[self.portals.len()].1) >= d.length)
        {
            return Ok(d);
        }
        if !found && !cross {
            return Err(Refusal {
                name: "no-route",
                detail: "no way over this ground without crossing a link".to_owned(),
            });
        }
        if !found {
            // The link that failed: the first this body cannot use on the route a body with every ability takes;
            // when there is none, of the links it came to, the one whose far end is nearest the goal, then the least
            // id (#5602: a link's number depends on how the map was built).
            let (relaxed, ..) = self.search(sc, tree, from, to, ALL, true);
            let first = if relaxed {
                self.chain(sc).iter().find_map(|&(_, via)| {
                    (via != NONE && via & LINK != 0)
                        .then_some(via & !LINK)
                        .and_then(|l| self.refuse(tree, l, has).map(|w| (l, w)))
                })
            } else {
                None
            };
            let pick = first.or_else(|| {
                failed
                    .iter()
                    .min_by_key(|f| (f.2, self.links[f.0 as usize].id))
                    .map(|f| (f.0, f.1))
            });
            let detail = match pick {
                Some((l, why)) => format!(
                    "link {}: {why}{}",
                    show(self.links[l as usize].id),
                    self.widths(l, why)
                ),
                None => "no link leads on from here".to_owned(),
            };
            return Err(Refusal {
                name: "no-route",
                detail,
            });
        }
        let goal = self.portals.len() as u32;
        let chain = self.chain(sc);
        let mut hops = vec![Hop::Patch {
            at: self.pieces[from.piece as usize].at,
            piece: from.piece,
        }];
        // The first portal was reached across the start's piece, already the first hop.
        for &(_, via) in &chain[1..] {
            hops.push(if via & LINK != 0 {
                let l = &self.links[(via & !LINK) as usize];
                Hop::Link {
                    id: l.id,
                    kind: l.kind,
                }
            } else {
                Hop::Patch {
                    at: self.pieces[via as usize].at,
                    piece: via,
                }
            });
        }
        hops.dedup();
        let length = u64::from(sc.seen[goal as usize].1);
        let aims = self.aims(sc, &chain, start_xz, goal_xz, length);
        let waypoints = aims.iter().map(|&(q, at)| self.world_at(q, at)).collect();
        let target = aims.first().map_or(goal_xz, |&(_, at)| at);
        let first_line = (self.line_full(sc, from.piece, start_xz, side, target)).line;
        Ok(Route {
            size: self.size,
            hops,
            first_line,
            waypoints,
            length,
            crossed: chain,
            searched,
        })
    }

    /// Where a walker aims at each portal of `chain` but the goal, from `start` to `end` (mm): a piece of the portal
    /// and the point on it, in that piece's frame. On a chain that crosses no link, the line [`Map::walked_in`]
    /// measures: each crossing where the straight way on from the last one to the goal meets the portal, kept
    /// [`AIM_OFF`] from its ends (#6145: a square's edge is up to 16 m long, and a walker aimed at its middle walked
    /// up to 8 m aside and back), as long as that way is the shorter, as `walked_in` takes the shorter: on a route of
    /// one or two crossings exactly as `walked_in` weighs it, on a longer one over its first two pieces. Where the
    /// walker's straight stretch from its first aim to its second would leave the piece, the second aim moves along its
    /// portal to where that stretch stays on the piece (#6183). Otherwise, across a link (the goal lies on another
    /// frame), and where no such second aim is found, each portal's middle.
    fn aims(
        &self,
        sc: &mut Scratch,
        chain: &[(u32, u32)],
        start: [i64; 2],
        end: [i64; 2],
        length: u64,
    ) -> Vec<(u32, [i64; 2])> {
        let goal = self.portals.len() as u32;
        let middles = || {
            (chain.iter().filter(|(p, _)| *p != goal))
                .map(|&(p, _)| {
                    (
                        self.portals[p as usize].pieces[0],
                        self.portals[p as usize].mid(),
                    )
                })
                .collect()
        };
        let plain = chain.iter().all(|&(p, via)| {
            via & LINK == 0 && (p == goal || self.portals[p as usize].link == NONE)
        });
        if !plain {
            return middles();
        }
        let mut at = start;
        let mut aims: Vec<(u32, [i64; 2])> = (chain.iter().filter(|(p, _)| *p != goal))
            .map(|&(p, _)| {
                let por = &self.portals[p as usize];
                // Where the straight way on misses the portal, the measured line crosses at its nearer end. An end
                // on a squares' corner is open ground going on into the next square; any other end is where
                // something stands, which a walker aimed close beside may not get round: the aim keeps further off.
                let corner =
                    |p: [i64; 2]| p[0].rem_euclid(SQUARE) == 0 && p[1].rem_euclid(SQUARE) == 0;
                let c = crossing(por.a, por.b, at, end);
                let off = if meets(por.a, por.b, at, end).is_some() || corner(c) {
                    AIM_OFF
                } else {
                    STAND_OFF
                };
                at = off_ends(por.a, por.b, c, off);
                (por.pieces[0], at)
            })
            .collect();
        if aims.is_empty() {
            return aims;
        }
        // Which way is shorter, weighed over the first `AHEAD` pieces (a walker is given only the first two aims, and
        // searched for again at each edge), then straight on to the goal; to the goal itself when it lies within
        // them. Through the middles the search's own cost to the last of them (`length` to the goal).
        // The walker goes on from its first aim straight to the second (or the goal), whatever stands on that piece
        // (#5650): where a straight walk to the second aim leaves the piece (its own line bends), the stretch would run
        // into what the line bends round, so the second aim moves (#6183): to where a straight walk past the line's
        // first corner meets its portal, else to its middle. Where neither stays on the piece, the middles are kept.
        // The goal is not moved: a walker refused on the way to it follows the piece's own line (#5650).
        const AHEAD: usize = 2;
        let bent = |l: &[[i64; 2]]| l.windows(2).filter(|w| w[0] != w[1]).count() > 1;
        let k = aims.len().min(AHEAD);
        let (mut by_aims, mut at, mut bends) = (0u64, start, false);
        for (j, &(_, via)) in chain.iter().enumerate().take(k + 1) {
            let mut to = match aims.get(j) {
                Some(&(_, to)) if j < k => to,
                _ if j == aims.len() => end,
                _ => break,
            };
            let mut line = self.line_in(sc, via, at, to);
            if j == 1 && j < k && bent(&line) {
                let por = &self.portals[chain[1].0 as usize];
                let v = line[1..].iter().copied().find(|&v| v != at).unwrap_or(to);
                bends = true;
                for c in [past_corner(por.a, por.b, at, v, to), Some(por.mid())]
                    .into_iter()
                    .flatten()
                {
                    let l = self.line_in(sc, via, at, c);
                    if !bent(&l) {
                        (to, line, bends) = (c, l, false);
                        aims[1].1 = c;
                        break;
                    }
                }
            }
            by_aims += line.windows(2).map(|w| len2(w[0], w[1])).sum::<i64>() as u64;
            at = to;
        }
        let by_middles = if k == aims.len() {
            length
        } else {
            by_aims += len2(at, end) as u64;
            let p = chain[k - 1].0;
            u64::from(sc.seen[p as usize].1) + len2(self.portals[p as usize].mid(), end) as u64
        };
        if !bends && by_aims < by_middles {
            aims
        } else {
            middles()
        }
    }

    /// [`Map::walked_in`] with the map's own scratch.
    pub fn walked(&mut self, r: &Route, from: Spot, to: Spot) -> u64 {
        let mut scratch = std::mem::take(&mut self.scratch);
        let w = self.walked_in(&mut scratch, r, from, to);
        self.keep(&mut scratch);
        self.scratch = scratch;
        w
    }

    /// The length of route `r` from `from` to `to` as a body could walk it, mm, never more than its coarse `length`.
    /// The coarse search measures each crossing of a square's edge at the middle of the whole stretch the two squares
    /// share (up to 16 m long), so a goal just past an edge can measure several metres longer than its walk: here the
    /// crossing is where the straight way on from the last one to the goal meets that portal (or the portal's end
    /// nearer that way), each piece's own line between. N9's spot tables weigh a place by it (PR #5012's short walk: a
    /// grip 2.8 m past an edge cost 7.9 m more than its walk, so a place 3.5 m short of it on the walker's own square
    /// was granted instead). A route across a link (a doorway, a stair, a shore) keeps its coarse length: its ends lie
    /// on other frames.
    pub fn walked_in(&self, sc: &mut Scratch, r: &Route, from: Spot, to: Spot) -> u64 {
        if r.crossed.is_empty() {
            return r.length;
        }
        self.through(
            sc,
            [from.at[0], from.at[2]],
            [to.at[0], to.at[2]],
            &r.crossed,
        )
        .min(r.length)
    }

    /// [`Map::walked_in`]'s length along `chain` from `start` to `end`; `u64::MAX` across a link.
    fn through(
        &self,
        sc: &mut Scratch,
        start: [i64; 2],
        end: [i64; 2],
        chain: &[(u32, u32)],
    ) -> u64 {
        let goal = self.portals.len() as u32;
        let (mut at, mut total) = (start, 0u64);
        for &(p, via) in chain {
            if via & LINK != 0 {
                return u64::MAX;
            }
            if p == goal {
                return total + u64::from(self.run(sc, via, at, end));
            }
            let por = &self.portals[p as usize];
            if por.link != NONE {
                return u64::MAX;
            }
            let c = crossing(por.a, por.b, at, end);
            total += u64::from(self.run(sc, via, at, c));
            at = c;
        }
        u64::MAX
    }
}

/// The stretch of edge `a`–`b` that edge `c`–`d` lies along, within [`SHORE_OFF`], if it is at least [`SHORE_MIN`]
/// long (mm).
fn shared(a: [i64; 2], b: [i64; 2], c: [i64; 2], d: [i64; 2]) -> Option<([i64; 2], [i64; 2])> {
    let u = [b[0] - a[0], b[1] - a[1]];
    let l2 = u[0] * u[0] + u[1] * u[1];
    let l = l2.isqrt();
    if l == 0 || cross(a, b, c).abs() > SHORE_OFF * l || cross(a, b, d).abs() > SHORE_OFF * l {
        return None;
    }
    let t = |p: [i64; 2]| (p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1];
    let (tc, td) = (t(c), t(d));
    let (lo, hi) = (tc.min(td).max(0), tc.max(td).min(l2));
    if (hi - lo) < SHORE_MIN * l {
        return None;
    }
    let at = |t: i64| {
        [
            a[0] + (i128::from(u[0]) * i128::from(t) / i128::from(l2)) as i64,
            a[1] + (i128::from(u[1]) * i128::from(t) / i128::from(l2)) as i64,
        ]
    };
    Some((at(lo), at(hi)))
}

fn vert(pc: &Piece, k: u32) -> [i64; 2] {
    let v = pc.vertices[k as usize];
    [i64::from(v[0]), i64::from(v[2])]
}

/// Triangle `t` of `pc`, its corners' indices counter-clockwise.
fn tri_idx(pc: &Piece, t: u32) -> [u32; 3] {
    let [i, j, k] = pc.triangles[t as usize];
    if cross(vert(pc, i), vert(pc, j), vert(pc, k)) < 0 {
        [i, k, j]
    } else {
        [i, j, k]
    }
}

fn tri(pc: &Piece, t: u32) -> [[i64; 2]; 3] {
    let [i, j, k] = tri_idx(pc, t);
    [vert(pc, i), vert(pc, j), vert(pc, k)]
}

/// The triangle of `pc` nearest `p`, the squared distance to it (0 inside), and its point nearest `p` (`p` itself
/// inside).
fn gap(pc: &Piece, p: [i64; 2]) -> (u32, i64, [i64; 2]) {
    let seg = |a: [i64; 2], b: [i64; 2]| {
        let (ex, ez) = (b[0] - a[0], b[1] - a[1]);
        let l2 = (ex * ex + ez * ez).max(1);
        let t = ((p[0] - a[0]) * ex + (p[1] - a[1]) * ez).clamp(0, l2);
        let at = [a[0] + ex * t / l2, a[1] + ez * t / l2];
        (sq(at[0] - p[0]) + sq(at[1] - p[1]), at)
    };
    (0..pc.triangles.len() as u32)
        .map(|t| {
            let [a, b, c] = tri(pc, t);
            if cross(a, b, p) >= 0 && cross(b, c, p) >= 0 && cross(c, a, p) >= 0 {
                (0, t, p)
            } else {
                let (d, at) = seg(a, b).min(seg(b, c)).min(seg(c, a));
                (d, t, at)
            }
        })
        .min()
        .map_or((0, i64::MAX, p), |(d, t, at)| (t, d, at))
}

/// Each triangle's box of `pc` (x min, z min, x max, z max, mm): what [`Map::locate`] and [`gap_in`] skip by.
fn bounds_of(pc: &Piece) -> Vec<[i64; 4]> {
    (0..pc.triangles.len() as u32)
        .map(|t| {
            let [a, b, c] = tri(pc, t);
            [
                a[0].min(b[0]).min(c[0]),
                a[1].min(b[1]).min(c[1]),
                a[0].max(b[0]).max(c[0]),
                a[1].max(b[1]).max(c[1]),
            ]
        })
        .collect()
}

/// [`gap`], skipping each triangle whose box `bounds` lies farther from `p` than the nearest triangle found so far
/// (S7): the same answer. Its nearest point is rounded down to whole mm, less than a mm on each axis, so a triangle is
/// skipped only when its box is more than 2 mm on each axis beyond that: no triangle that could be the nearest, or tie
/// with it, is skipped. With no boxes (or not one a triangle), every triangle is tried.
fn gap_in(pc: &Piece, bounds: &[[i64; 4]], p: [i64; 2]) -> (u32, i64, [i64; 2]) {
    if bounds.len() != pc.triangles.len() {
        return gap(pc, p);
    }
    let seg = |a: [i64; 2], b: [i64; 2]| {
        let (ex, ez) = (b[0] - a[0], b[1] - a[1]);
        let l2 = (ex * ex + ez * ez).max(1);
        let t = ((p[0] - a[0]) * ex + (p[1] - a[1]) * ez).clamp(0, l2);
        let at = [a[0] + ex * t / l2, a[1] + ez * t / l2];
        (sq(at[0] - p[0]) + sq(at[1] - p[1]), at)
    };
    let mut best: Option<(i64, u32, [i64; 2])> = None;
    for (t, bx) in (0..pc.triangles.len() as u32).zip(bounds) {
        if let Some((d, _, _)) = best {
            let dx = (bx[0] - p[0])
                .max(p[0] - bx[2])
                .max(0)
                .saturating_sub(2)
                .max(0);
            let dz = (bx[1] - p[1])
                .max(p[1] - bx[3])
                .max(0)
                .saturating_sub(2)
                .max(0);
            if sq(dx) + sq(dz) > d {
                continue;
            }
        }
        let [a, b, c] = tri(pc, t);
        let one = if cross(a, b, p) >= 0 && cross(b, c, p) >= 0 && cross(c, a, p) >= 0 {
            (0, t, p)
        } else {
            let (d, at) = seg(a, b).min(seg(b, c)).min(seg(c, a));
            (d, t, at)
        };
        best = Some(best.map_or(one, |b| b.min(one)));
    }
    best.map_or((0, i64::MAX, p), |(d, t, at)| (t, d, at))
}

/// The point of the open ground's dry ground nearest `p` (mm, the ground's frame) within `tol` mm, its pieces by square
/// from `square`, as [`Map::spot_near`] finds it there: `p` itself on a piece; else the nearest point of the nearest
/// piece (in [`squares_at`]'s order), taken a millimetre at a time towards its triangle's middle until it lies on it.
/// Where a link's end on the open ground stands (#6817), for a reader with the map or without it.
pub fn nearest_dry<'a>(
    square: &dyn Fn((i32, i32)) -> Option<&'a [Piece]>,
    p: [i64; 2],
    tol: i64,
) -> Option<[i64; 2]> {
    let on = |pc: &Piece, t: u32, q: [i64; 2]| {
        let [a, b, c] = tri(pc, t);
        cross(a, b, q) >= 0 && cross(b, c, q) >= 0 && cross(c, a, q) >= 0
    };
    let (d2, _, pc, t, mut near) = squares_at(p)
        .enumerate()
        .filter_map(|(k, sq)| Some((k, square(sq)?)))
        .flat_map(|(k, ps)| ps.iter().enumerate().map(move |(i, pc)| (k, i, pc)))
        .filter(|(.., pc)| pc.ground == Ground::Dry)
        .map(|(k, i, pc)| {
            let (t, d2, near) = gap(pc, p);
            (d2, (k, i), pc, t, near)
        })
        .min_by_key(|&(d2, ki, .., near)| (d2, ki, near))?;
    if d2 > sq(tol) {
        return None;
    }
    for _ in 0..3 {
        if d2 == 0 || on(pc, t, near) {
            break;
        }
        let [a, b, c] = tri(pc, t);
        let m = [(a[0] + b[0] + c[0]) / 3, (a[1] + b[1] + c[1]) / 3];
        near = [
            near[0] + (m[0] - near[0]).signum(),
            near[1] + (m[1] - near[1]).signum(),
        ];
    }
    Some(near)
}

/// Whether `p` (mm, the ground's frame) lies on one of `pieces` (a square's), within the grid's rounding: as
/// [`Map::on_square`], for a reader without the map (a building read again off the clock thread, G3).
pub fn on_pieces(pieces: &[Piece], p: [i64; 2]) -> bool {
    pieces.iter().any(|pc| gap(pc, p).1.isqrt() <= MEET_OFF)
}

/// A piece's turning corners (#5595), in the order of their coordinates: where its edge (each triangle's side with
/// no triangle across it, the piece on its left) turns right, so that the piece's angle there is more than a half
/// turn. Where two parts of the edge touch at one point (a hole meeting the piece's edge, or another hole, at a
/// vertex), the point is one corner for each fan of triangles round it ([`fan_at`]), each with its own edge: a line
/// may bend round it within one fan, never pass from one fan to the other through the point. Each with the triangles
/// of its fan.
fn corners_of(pc: &Piece, adj: &[[u32; 3]]) -> Vec<Corner> {
    // Each point of the edge, with the triangles that have a corner there.
    let mut at: BTreeMap<[i64; 2], Vec<u32>> = BTreeMap::new();
    for t in 0..pc.triangles.len() as u32 {
        let c = tri(pc, t);
        for k in 0..3 {
            if adj[t as usize][k] == NONE {
                at.entry(c[k]).or_default();
                at.entry(c[(k + 1) % 3]).or_default();
            }
        }
    }
    for t in 0..pc.triangles.len() as u32 {
        for v in tri(pc, t) {
            if let Some(l) = at.get_mut(&v) {
                l.push(t);
            }
        }
    }
    let mut corners = Vec::new();
    for (v, mut left) in at {
        while let Some(&t) = left.first() {
            let fan = fan_at(pc, adj, t, v);
            left.retain(|k| !fan.contains(k));
            // The fan's edge: where the stretch into `v` comes from, and where the one out of it goes.
            let (mut ins, mut outs) = (Vec::new(), Vec::new());
            for &k in &fan {
                let c = tri(pc, k);
                let Some(i) = c.iter().position(|&x| x == v) else {
                    continue;
                };
                if adj[k as usize][i] == NONE {
                    outs.push(c[(i + 1) % 3]);
                }
                if adj[k as usize][(i + 2) % 3] == NONE {
                    ins.push(c[(i + 2) % 3]);
                }
            }
            let turn = match (ins.as_slice(), outs.as_slice()) {
                ([p], [r]) if cross(*p, v, *r) >= 0 => continue,
                ([p], [r]) => Some((*p, *r)),
                ([], []) => continue,
                _ => None,
            };
            corners.push(Corner {
                at: v,
                tris: fan,
                turn,
            });
        }
    }
    corners
}

/// Every triangle of `pc` with a corner at `v`, in order of their numbers, every fan round it together (#5595):
/// `bounds` skips a triangle whose box does not hold `v`.
fn round_at(pc: &Piece, bounds: &[[i64; 4]], v: [i64; 2]) -> Vec<u32> {
    (0..pc.triangles.len() as u32)
        .filter(|&k| {
            bounds
                .get(k as usize)
                .is_none_or(|bx| v[0] >= bx[0] && v[1] >= bx[1] && v[0] <= bx[2] && v[1] <= bx[3])
        })
        .filter(|&k| tri(pc, k).contains(&v))
        .collect()
}

/// The fan of triangles of `pc` round its point `v` that holds triangle `t` (#5595): those joined to `t` by their
/// sides through `v`, in order of their numbers. Round a point inside the piece or on one stretch of its edge, every
/// triangle with a corner there; where two parts of the edge touch at `v`, only those on `t`'s side.
fn fan_at(pc: &Piece, adj: &[[u32; 3]], t: u32, v: [i64; 2]) -> Vec<u32> {
    let mut fan = vec![t];
    let mut k = 0;
    while k < fan.len() {
        let u = fan[k];
        k += 1;
        let Some(i) = tri(pc, u).iter().position(|&x| x == v) else {
            continue;
        };
        for w in [adj[u as usize][i], adj[u as usize][(i + 2) % 3]] {
            if w != NONE && !fan.contains(&w) {
                fan.push(w);
            }
        }
    }
    fan.sort_unstable();
    fan
}

/// The side of the vertex `v` (mm) of `pc` a body at `at` (µm, the same frame) is on (#5595): a triangle round `v`
/// and its fan. Where two parts of the edge touch at `v`, a body rounded or pushed onto it still stands on one side.
/// The triangle whose corner at `v` holds `at`, else the one whose side through `v` passes nearest it; equal ones go
/// to the lowest number. None where `v` is no vertex, or `at` is `v` itself.
fn side_at(
    pc: &Piece,
    bounds: &[[i64; 4]],
    adj: &[[u32; 3]],
    v: [i64; 2],
    at: [i64; 2],
) -> Option<(u32, Vec<u32>)> {
    let d = [
        i128::from(at[0]) - i128::from(v[0]) * 1000,
        i128::from(at[1]) - i128::from(v[1]) * 1000,
    ];
    if d == [0, 0] {
        return None;
    }
    let cr = |u: [i128; 2]| u[0] * d[1] - u[1] * d[0];
    // The squared distance (µm²) from `at` to the ray from `v` along `u` (mm), as a fraction.
    let ray = |u: [i128; 2]| {
        if u[0] * d[0] + u[1] * d[1] > 0 {
            (cr(u).saturating_mul(cr(u)), u[0] * u[0] + u[1] * u[1])
        } else {
            (d[0] * d[0] + d[1] * d[1], 1)
        }
    };
    let less = |a: (i128, i128), b: (i128, i128)| a.0.saturating_mul(b.1) < b.0.saturating_mul(a.1);
    let mut best: Option<(u32, (i128, i128))> = None;
    for k in round_at(pc, bounds, v) {
        let c = tri(pc, k);
        let i = c.iter().position(|&x| x == v)?;
        let u = |x: [i64; 2]| [i128::from(x[0] - v[0]), i128::from(x[1] - v[1])];
        let (p, r) = (u(c[(i + 1) % 3]), u(c[(i + 2) % 3]));
        let gap = if cr(p) >= 0 && cr(r) <= 0 {
            (0, 1)
        } else {
            let (x, y) = (ray(p), ray(r));
            if less(y, x) { y } else { x }
        };
        if best.is_none_or(|(_, g)| less(gap, g)) {
            best = Some((k, gap));
        }
    }
    best.map(|(k, _)| (k, fan_at(pc, adj, k, v)))
}

/// The length from `a` to `b` (mm), in µm (#5595): to choose between two lines more finely than by their whole
/// millimetres.
fn um(a: [i64; 2], b: [i64; 2]) -> i128 {
    let (x, z) = (i128::from(b[0] - a[0]), i128::from(b[1] - a[1]));
    ((x * x + z * z) * 1_000_000).isqrt()
}

fn um_len(line: &[[i64; 2]]) -> i128 {
    line.windows(2).map(|w| um(w[0], w[1])).sum()
}

/// String pulling through a channel of (left, right) portals, the first and last each a point.
fn funnel(portals: &[([i64; 2], [i64; 2])]) -> Vec<[i64; 2]> {
    let (mut apex, mut left, mut right) = (portals[0].0, portals[0].0, portals[0].1);
    let (mut li, mut ri) = (0usize, 0usize);
    let mut out = vec![apex];
    let mut i = 1;
    while i < portals.len() {
        let (l, r) = portals[i];
        // The right side closes in when the new right is left of (or on) the right ray.
        if cross(apex, right, r) >= 0 {
            if apex == right || cross(apex, left, r) < 0 {
                right = r;
                ri = i;
            } else {
                // It crossed the left: the left is a corner.
                apex = left;
                out.push(apex);
                (right, ri) = (apex, li);
                i = li + 1;
                continue;
            }
        }
        if cross(apex, left, l) <= 0 {
            if apex == left || cross(apex, right, l) > 0 {
                left = l;
                li = i;
            } else {
                apex = right;
                out.push(apex);
                (left, li) = (apex, ri);
                i = ri + 1;
                continue;
            }
        }
        i += 1;
    }
    let end = portals[portals.len() - 1].0;
    if out.last() != Some(&end) {
        out.push(end);
    }
    out
}

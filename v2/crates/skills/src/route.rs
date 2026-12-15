//! N7's walk as a skill (Engine v2 N7 #2655, moved behind the host by T9b #3120): it walks a body along its route's
//! legs, keeping apart from the bodies near it, waiting its turn at a narrow link and crossing each link by asking the
//! world to carry it. It touches the world through `Host` alone, so it runs on any family with locomotion.
//!
//! - **A tick.** Aim at the next corner toward the leg's end (`Ask::Toward`), add a push away from every body within
//!   [`RANGE`] ahead of it, or beside or behind it within two spaces (`Ask::Near`: ids, positions and velocities as of
//!   the last tick; a body a [`LEVEL`] above or below, or one [`STANDING`], is left out), leaning right when one comes
//!   head-on, and hand the velocity on (`Host::control`). The push is resolved on the walker's own axes: forward, never
//!   below a tenth of free speed, and sideways; the sum never exceeds free speed.
//! - **Its own space** (#4215). Under the push, a hard guard: over a tick a walker closes on each body near it by at
//!   most half the gap beyond two radii ([`ROOM`] each), and not at all when already inside; the other keeps its own
//!   half, so no step ends inside another body's space. A step the guard holds is a wait, never a jump. Under the
//!   ladder's shoulder turn the still bodies the world names keep one radius and [`SLACK`], not two (E16), so one
//!   standing in the only way never walls a walker in; it squeezes past, one radius off.
//! - **A way round** (A2-2). Held [`DETOUR_AFTER`] ticks by a body standing ahead (seen at rest [`STANDING`] ticks),
//!   it walks first to a point beside that body, or sideways past the end of a row of them, that a straight walk
//!   reaches clear of every body. Boxed in between rows (#7456), it goes in two legs through an opening in the row
//!   ahead (two bodies at least two spaces apart) or past its end: sideways to before it, then through, each leg
//!   straight and clear. Hemmed in, it steps back (half as far when a whole step would end too near a body) and looks
//!   again from there. A standing body never pushes it and never makes it yield. Held a step short of a link's near
//!   end (within [`NEAR_LINK`]), it asks to cross from there; it never stops as near as a crowd allows within
//!   [`MOUTH`] of where it landed from a link.
//! - **Crossing.** At a link's near end it asks the world to carry it (`Host::cross`); a shut door is opened for it by
//!   the world. While carried its body shows [`F_CROSSING`]; once that is gone, the next leg starts.
//! - **Turns at a narrow place** (N8, T9b A3). The link reads [`F_TURNS`] when it is taken in turns, and
//!   [`F_GRANTED`] names the body its owner lets in. Without leave the walker marks itself waiting, [`F_WAITING`] on
//!   its own body (`[link, distance µm]`), within [`MARK`] of the near end, and stands within [`QUEUE`] of it or
//!   behind a body waiting for the same link within [`BEHIND`] and nearer. Those waiting push only each other. A
//!   standing waiter steps aside, square to the line between them, for a walker let into a narrow place near it (for
//!   its own link, one farther from the end) and for a walker not waiting that touches it, so a queue never stands in
//!   a mouth or walls a walker in. With neither, it steps back from a body at rest not waiting that is nearer than the
//!   two keep apart at rest (the world's distance for their sizes, `Host::apart`, #7359). A walker without leave inside [`KEEP`] of the near end steps back out of it. A wide
//!   link whose mouth is crowded ([`CROWD`] within [`CROWD_AT`]) is marked waiting for too, and taken in turns while
//!   anyone waits for it or is inside it (0.133 A2-4, #6719).
//! - **As near as the crowd allows.** Held near its goal (within [`CROWDED`]) by a body at rest nearer it, the walk is
//!   done short of it and says so: [`F_SHORT`] on its body, which the world names in the walk's `done` (A2-4). A walk
//!   to its own granted spot (N9) ends short only when a body at rest stands on that spot (within two radii of it), or
//!   once held so [`CROWD_TICKS`] ticks in all: a way round and the world's ladder have had their turn first. So
//!   does a form's walk before a step that needs its place within reach, held farther off than it may end short at
//!   once ([`Route::short_within`], #7497): the step judges its own reach from there.
//! - **Along an edge.** The mover slides the part of a step past the ground's edge along it. A step that left the body
//!   where it was is tried next tick turned by 45 and then 70 degrees, either way (N7 tried them in the same tick on a
//!   copy; through the host the skill sees each result a tick later, T1). For [`SLID`] ticks after the mover slid it,
//!   the part of its step along that edge keeps within the guard's bounds too (#4215, A2-2).
//! - **Giving way** (#6775). Held by a body standing ahead that came head-on (toward this one, since it was first
//!   seen near), with no way round it (a passage narrower than two bodies' room) and no third body in reach, and
//!   the other not waiting its turn at the link this walker's leg ends at (a walker on its way to a link taken in
//!   turns takes part until it joins the queue, #7122), the higher id gives way:
//!   it stands and names the other on its own body
//!   ([`F_GIVES_WAY`]). The one named passes it one radius and slack off, as it passes a still body the world named.
//!   It walks on once that one is past, or has stood [`GIVE`] ticks without taking the way (a body with no walk),
//!   or after [`GIVE_MOST`] ticks in all; it does not give way to that body again while it stays near.
//! - **N10's ladder** (T9c #3127) reaches the walk by fields the world sets on its body: [`F_SHOULDER`] (no body
//!   pushes it, and it may squeeze past the still bodies it names), [`F_ROUTE`] (a new route, walked from its first
//!   leg) and [`F_HELD`] (the world walks it out to legal ground: it stands and clears its mark). Ending the walk by
//!   name is the world's: the run is ended. A route taken, the walk leaves its count alone in [`F_ROUTE`]
//!   (`[count, []]`), so a read of the body copies no legs.
//! - **Sent to a point** (N9, [`Route::sent`]). The world's spot tables grant the walker a standing spot near the
//!   point and the world gives the route there as [`F_ROUTE`]; until then it stands. It arrives within [`AT_SPOT`] of
//!   its spot, no body pushes it within [`CALM`] of it, and those standing on their own spots ([`F_SETTLED`]) do not
//!   push it: it passes between them. When taking a place in a shape ([`ON_SPOT`]), the guard and detours
//!   keep the distance for both sizes ([`Host::apart`]) on the approach, even before either body stops (#8383).
//!
//! Integers only: µm, µm a second, µs.

use replica::bodies::{Class, SkillShape, Want};
use replica::effects::{Change, read_id};
use replica::encode::{Name, Value};
use replica::host::{
    Answer, Ask, F_CROSSING, F_GIVES_WAY, F_GRANTED, F_HELD, F_ROUTE, F_SETTLED, F_SHORT,
    F_SHOULDER, F_TURNS, F_WAITING, Host, Near, Progress, Skill,
};
use replica::ids::Id;
use replica::kinds::sizes::Size;
use replica::pose::{ControllerInput, Mode, Vec3};
use replica::time::Micros;

/// How far a body pushes, µm: from [`GAIN`] times the walker's free speed at no distance to nothing at this one.
pub const RANGE: i64 = 1_200_000;
/// A body's push at no distance, in free speeds.
pub const GAIN: i64 = 2;
/// The lean to the right when a body comes head-on, as a share of its push: `LEAN / 4`.
pub const LEAN: i64 = 2;
/// A leg's end is reached within this, µm: a link's near end.
pub const AT_LINK: i64 = 50_000;
/// A walk's goal is reached within this, µm.
pub const AT_GOAL: i64 = 300_000;
/// A walker without leave marks itself waiting for a narrow link within this of its near end, µm.
pub const MARK: i64 = 3_000_000;
/// A walker without leave stands within this of a narrow link's near end, µm.
pub const QUEUE: i64 = 1_200_000;
/// A walker held this near a link's near end, µm, asks to cross from where it stands (the carry's straight start is
/// this short).
pub const NEAR_LINK: i64 = 200_000;
/// A walker this near where it landed from a link, µm, is in the doorway's mouth: it does not stop there.
pub const MOUTH: i64 = 1_200_000;
/// A wide link's mouth is crowded with this many bodies within [`CROWD_AT`] of its near end (A2-4).
pub const CROWD: usize = 3;
/// How near a wide link's near end the bodies crowding its mouth stand, µm.
pub const CROWD_AT: i64 = 1_500_000;
/// A walker without leave keeps this far from a narrow link's near end, µm: its mouth is for the walker let in.
pub const KEEP: i64 = 400_000;
/// A walker without leave stands behind a waiting body for the same link this near and nearer the end, µm.
pub const BEHIND: i64 = 700_000;
/// A granted standing spot is reached within this, µm (N9).
pub const AT_SPOT: i64 = 50_000;
/// A walk that takes its place in a shape reaches its granted spot within this, µm (#7475, [`Route::spot_within`]):
/// its last step, never longer than what is left, lands on the spot unless something holds it, so where a member
/// stands does not hang on where its steps happened to fall. Within [`AT_SPOT`], two members whose places keep 1.5 m
/// ended up to 10 cm nearer, by the length of each one's walk.
pub const ON_SPOT: i64 = 10_000;
/// Within this of its granted standing spot, µm, no body pushes a walker (N9).
pub const CALM: i64 = 1_000_000;
/// Personal radius, µm. Also the fallback for an approach beside a load or a seated body (#8383).
pub const ROOM: i64 = 150_000;
/// Kept on top of two radii, µm: for the mover's rounding and for the part of a step it slides along a ground edge,
/// which the guard does not see (#4215).
pub const SLACK: i64 = 15_000;
/// A walker whose step the guard cut to under a quarter for this many ticks in a row yields (#4215).
pub const HOLD: u32 = 10;
/// A walker held this near its goal, µm, by a body at rest nearer the goal has arrived: the crowd there is as
/// near as it gets (#4215).
pub const CROWDED: i64 = 3_000_000;

/// How far from its goal a walk is held at most when a body at rest stands on that goal, µm: the guard keeps it two
/// rooms and slack off that body, and a room more for the tick it is held in. A walk may always end short this near
/// ([`Route::short_within`] is never less), or one whose goal is taken could never end (#7261).
pub const BESIDE: i64 = 3 * ROOM + SLACK;
/// How far apart the points a walk looks at for room to stand are, µm, out to [`RANGE`] (#7557): the nearest point
/// outside every room at rest, sixteen ways round, one ring at a time.
pub const OUT_STEP: i64 = 25_000;
/// How many times a walk walks out of rooms at rest near one goal (#7557): a crowd that keeps closing round it ends it
/// short ([`F_SHORT`]) rather than walk it out and back in for good.
pub const WALKS_OUT: u32 = 4;
/// How many times in a row a walk on its last leg steps back from the same body at rest, getting no nearer its goal,
/// before it ends as near as the crowd allows, out of every room at rest (#7557): a step back and a way round from
/// there that only bring it back to the same place.
pub const BACKS: u32 = 2;
/// How long a walk on its last leg but farther out than where it may end keeps stepping back from the same body at
/// rest before [`BACKS`] ends it, µs (#7557): past N10's ladder's end (15 s), so its make-way and shoulder turn have
/// their turns first, and a walk the ladder keeps ends by its name (`goal-unreachable`), not quietly short.
pub const BACKS_FAR: Micros = 16_000_000;
/// A walk to its own granted spot (N9) held near it this many ticks in all, its spot not taken, ends as near as the
/// crowd allows: past a way round's ticks, [`DETOUR_AFTER`] and [`DETOUR_TICKS`] (0.133 A2-4).
pub const CROWD_TICKS: u32 = DETOUR_AFTER + DETOUR_TICKS;
/// A body this much above or below a walker, µm, stands on another level: it neither pushes nor holds it (#4215).
pub const LEVEL: i64 = 1_000_000;
/// A walker held this many ticks in a row by a body at rest ahead looks for a way round it (A2-2).
pub const DETOUR_AFTER: u32 = 6;
/// A body seen at rest this many ticks in a row is standing, not held for a moment.
pub const STANDING: u32 = 10;
/// The most ticks a walker keeps to a way round before it aims at its leg's end again.
pub const DETOUR_TICKS: u32 = 60;
/// A way round's point is reached within this, µm.
pub const AT_DETOUR: i64 = 100_000;
/// How far beyond two radii a way round passes a body at rest, µm.
pub const PASS: i64 = 100_000;
/// A walker the mover slid along a ground edge is taken to walk along it this many ticks.
pub const SLID: u32 = 10;
/// A walker giving way stands until the one it named has stood this many ticks in a row without passing (#6775).
pub const GIVE: u32 = 20;
/// The most ticks in all a walker gives way to one body, however that one moves meanwhile (#6775): nobody is frozen.
pub const GIVE_MOST: u32 = 100;
/// A yielding walker stands this many ticks while the lower id holding it is near.
pub const BACK: u32 = 10;

/// The turns a stalled step is tried at, in order: none, then 45 degrees either way, then 70 either way (cosine and
/// sine in thousandths).
const TURNS: [(i64, i64); 5] = [(1000, 0), (707, 707), (707, -707), (342, 940), (342, -940)];

/// One leg of a walk: walk to `to` (µm, the frame of the node the body stands on), then cross `link`, or arrive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leg {
    pub to: Vec3,
    pub link: Option<Id>,
}

/// Where a crossing stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Crossing {
    /// Asked for; not carried yet (the request is staged, or a door is being opened).
    Asked,
    /// Seen carried.
    Carried,
}

/// N7's walk along `legs` (planned by the world for the intent), at free speed `speed`, ticks of `tick`.
pub struct Route {
    pub legs: Vec<Leg>,
    pub speed: i64,
    pub tick: Micros,
    /// The leg walked now.
    pub leg: usize,
    /// The count of the last route the world gave it ([`F_ROUTE`]); 0 for the legs it started with.
    route: u64,
    /// Sent to a point (N9): its route, once given, ends at its own standing spot.
    spot: bool,
    crossing: Option<Crossing>,
    /// Its ask to cross was made with no turns on the link (a wide link, free then), #7664.
    asked_free: bool,
    /// The mark last set on the body.
    waiting: Option<(Id, i64)>,
    /// Last tick's position, guarded step and turn tried, for a step the mover cut at an edge.
    last: Option<(Vec3, [i64; 2], usize)>,
    /// Its personal radius, µm (#4215).
    pub room: i64,
    /// Ticks into the window its progress is judged over, and where the window began.
    held: u32,
    window: Option<Vec3>,
    /// Yielding: the body it stands for and the ticks left.
    yielding: Option<(Id, u32)>,
    /// Standing aside while waiting: where it stood last tick and the side it steps to.
    aside: Option<(Vec3, i64)>,
    /// Keeping apart while waiting (#7359): last tick's step, which the next never reverses.
    apart_step: Option<[i64; 2]>,
    /// Ticks in a row a body at rest ahead has held it.
    blocked: u32,
    /// A way round a body at rest ahead (A2-2): the point it walks to first, the leg it was found on, ticks left.
    detour: Option<(Vec3, usize, u32)>,
    /// A way out through an opening in a row ahead (#7456): the point past the opening, walked to once the detour's
    /// point before it is reached.
    exit: Option<Vec3>,
    /// The bodies near and how many ticks in a row each has been seen at rest.
    resting: Vec<(Id, u32)>,
    /// A body it stepped back from, to find a way round once back.
    retry: Option<Near>,
    /// Giving way (#6775): the body it stands for, the ticks in a row that one has stood since, and the ticks in all.
    giving: Option<(Id, u32, u32)>,
    /// The body its mark names now ([`F_GIVES_WAY`]).
    names: Option<Id>,
    /// The bodies it gave way to that did not pass: not given way to again while they stay near.
    vain: Vec<Id>,
    /// Each body near, where it was first seen since it came near.
    seen: Vec<(Id, Vec3)>,
    /// The line of the ground edge it slid along lately, and the ticks it is still taken to be there.
    slide: Option<([i64; 2], u32)>,
    /// The guard cut its last step to under half.
    short: bool,
    /// Bodies at rest that held it inside their room at rest (#7557): each keeps that whole room against this walker
    /// until it moves, so the walk, once out, waits and ends outside it, never walking back in.
    kept_off: Vec<Id>,
    /// Ticks, since it last stood outside every room at rest, it would have come to rest inside one (#7557).
    cramped: u32,
    /// Its way round is a walk out of a room at rest (#7557): walked until it is out, however near its point.
    out: bool,
    /// The goal it last walked out of a room at rest near, and how many times (#7557): at most [`WALKS_OUT`] each, a
    /// new route to the same goal counted with the old, so it never walks out and back in for good.
    walked_out: Option<(Vec3, u32)>,
    /// On its last leg: the body at rest it last stepped back from, how near its goal it was then, µm, and how many
    /// times in a row it stepped back from that body getting no nearer, since when and when last (#7557).
    backs: Option<(Id, i64, u32, Micros, Micros)>,
    /// Its walk out of the rooms at rest ends the walk where it gets out (#7557): a crowd at rest it keeps stepping
    /// back from.
    end_out: bool,
    /// Where it last landed from a link.
    landed: Option<Vec3>,
    /// Ticks in all, on this route, a walk to its own spot was held near it by the crowd (A2-4).
    crowd: u32,
    /// Ticks in all, on this route, a walk that may end short only near its goal was kept farther off by the crowd
    /// (#7497), counted apart from [`Route::crowd`] so the guard's [`HOLD`] near the goal keeps its own count.
    kept: u32,
    /// How near its last leg's end the walk is done, µm: [`AT_GOAL`], or [`AT_SPOT`] for a form's walk right before a
    /// move, which ends on the stand point its move is reached from, not up to [`AT_GOAL`] short of it on the side
    /// it came from (0.135 E20). Held by the guard within [`AT_GOAL`] of its goal for [`HOLD`] ticks (a body standing
    /// by the stand point), it ends short there ([`F_SHORT`]). A walk to a granted spot ends within [`AT_SPOT`]
    /// whatever this says.
    pub arrive: i64,
    /// How near its granted spot a walk to one is done, µm: [`AT_SPOT`], or [`ON_SPOT`] for a walk taking its place in
    /// a shape (#7475). Held short of it by the guard, it ends short as any walk does ([`F_SHORT`]).
    pub spot_within: i64,
    /// How far from its last leg's end the crowd may end the walk short, µm ([`F_SHORT`], A2-4): [`CROWDED`], or
    /// [`AT_GOAL`] for a form's walk before a step that needs its place within reach (a sit, a move, a hand's
    /// contact, #7261): ended short farther off at once, that step would be refused out of reach. Held farther off
    /// (within [`CROWDED`]), it ends short only once held so [`CROWD_TICKS`] ticks in all, a way round having had its
    /// turn (#7497): the step then judges its reach from there and is done or refused by name. Never less than
    /// [`BESIDE`]: a body at rest on the goal holds the walk that far off, and the step after it judges its own reach
    /// from there.
    pub short_within: i64,
}

impl Route {
    pub fn new(legs: Vec<Leg>, speed: i64, tick: Micros) -> Route {
        Route {
            legs,
            speed,
            tick,
            leg: 0,
            route: 0,
            spot: false,
            crossing: None,
            asked_free: false,
            waiting: None,
            last: None,
            room: ROOM,
            held: 0,
            window: None,
            yielding: None,
            aside: None,
            apart_step: None,
            blocked: 0,
            detour: None,
            exit: None,
            resting: Vec::new(),
            retry: None,
            giving: None,
            names: None,
            vain: Vec::new(),
            seen: Vec::new(),
            slide: None,
            short: false,
            kept_off: Vec::new(),
            cramped: 0,
            out: false,
            walked_out: None,
            backs: None,
            end_out: false,
            landed: None,
            crowd: 0,
            kept: 0,
            arrive: AT_GOAL,
            spot_within: AT_SPOT,
            short_within: CROWDED,
        }
    }

    /// A walk sent to a point (N9): it stands until the world gives it the route to its granted spot.
    pub fn sent(speed: i64, tick: Micros) -> Route {
        Route {
            spot: true,
            ..Route::new(Vec::new(), speed, tick)
        }
    }
}

fn name(t: &str) -> Name {
    Name::new(t).unwrap_or_else(|| unreachable!("a fixed name"))
}

/// Whether a body is being carried across `link` toward its end `end` (#7664), still on its way there: it shows the
/// link's id ([`F_CROSSING`], the world's fact on a carried body), its velocity points at `end`, and it is more than
/// two rooms from it. A link's line is one track, so one about to cross toward it, or standing in its mouth, would
/// meet it: it keeps out of the mouth until that one has landed.
fn coming(host: &dyn Host, link: Id, end: Vec3) -> bool {
    let Some(Answer::Near(near)) = host.ask(&Ask::Near { radius: RANGE }) else {
        return false;
    };
    near.iter().any(|n| {
        host.field(n.id, F_CROSSING).and_then(|v| read_id(&v).ok()) == Some(link)
            && i128::from(n.velocity.x) * i128::from(end.x - n.position.x)
                + i128::from(n.velocity.z) * i128::from(end.z - n.position.z)
                > 0
            && len([end.x - n.position.x, end.z - n.position.z]) > 2 * ROOM
    })
}

fn len(v: [i64; 2]) -> i64 {
    let (x, z) = (i128::from(v[0]), i128::from(v[1]));
    i64::try_from((x * x + z * z).isqrt()).unwrap_or(i64::MAX)
}

fn int(n: i64) -> Value {
    match u64::try_from(n) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(n.unsigned_abs() - 1),
    }
}

fn read_int(v: &Value) -> Option<i64> {
    match v {
        Value::Uint(u) => i64::try_from(*u).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    }
}

/// A route the world gave the body ([`F_ROUTE`]) after route `taken`: its count and legs.
fn route_of(route: Option<Value>, taken: u64) -> Option<(u64, Vec<Leg>)> {
    let Value::Array(a) = route? else {
        return None;
    };
    let [Value::Uint(n), Value::Array(legs)] = a.as_slice() else {
        return None;
    };
    if *n <= taken {
        return None;
    }
    let mut out = Vec::new();
    for l in legs {
        let Value::Array(l) = l else { return None };
        let (to, link) = l.split_at_checked(3)?;
        let [x, y, z] = to else { return None };
        let link = match link {
            [] => None,
            [k] => Some(read_id(k).ok()?),
            _ => return None,
        };
        out.push(Leg {
            to: Vec3::new(read_int(x)?, read_int(y)?, read_int(z)?),
            link,
        });
    }
    Some((*n, out))
}

/// A body's waiting mark, `[link, distance]`, or none.
fn mark_of(host: &dyn Host, body: Id) -> Option<(Id, i64)> {
    let Value::Array(a) = host.field(body, F_WAITING)? else {
        return None;
    };
    let [l, g] = a.as_slice() else { return None };
    Some((read_id(l).ok()?, read_int(g)?))
}

/// The velocity a walker at `p` wants toward `aim`: free speed (less when the aim is nearer than a tick), pushed by
/// the bodies `near` (each with its distance), resolved on its own axes.
fn wanted(
    me: Id,
    p: [i64; 2],
    aim: [i64; 2],
    speed: i64,
    dt: Micros,
    near: &[(Near, i64)],
    lane: i64,
) -> [i64; 2] {
    let d = [i128::from(aim[0] - p[0]), i128::from(aim[1] - p[1])];
    let l = (d[0] * d[0] + d[1] * d[1]).isqrt();
    if l == 0 {
        return [0, 0];
    }
    let speed = i128::from(speed);
    let s = speed.min(l * 1_000_000 / i128::from(dt.max(1)));
    let r = [-d[1], d[0]];
    let (mut f, mut g) = (s, 0i128);
    for (n, dist) in near {
        let o = [
            i128::from(p[0] - n.position.x),
            i128::from(p[1] - n.position.z),
        ];
        let push = speed * i128::from(GAIN) * i128::from(RANGE - dist) / i128::from(RANGE);
        if *dist == 0 {
            // At one point: apart by id, the lower id to its right.
            g += if me < n.id { push } else { -push };
            continue;
        }
        let dist = i128::from(*dist);
        f += push * (o[0] * d[0] + o[1] * d[1]) / (dist * l);
        g += push * (o[0] * r[0] + o[1] * r[1]) / (dist * l);
        let ahead = o[0] * d[0] + o[1] * d[1] < 0;
        let toward = i128::from(n.velocity.x) * d[0] + i128::from(n.velocity.z) * d[1] < 0;
        if ahead && toward {
            g += push * i128::from(LEAN) / 4;
        } else if ahead && (o[0] * r[0] + o[1] * r[1]).abs() < i128::from(lane) * l {
            // A body ahead in its lane, not coming at it (standing, or going its way): it steps aside, on the side
            // it is already on, the lower id to its right when exactly behind (#4215).
            let side = o[0] * r[0] + o[1] * r[1];
            let right = side > 0 || (side == 0 && me < n.id);
            let lean = push * i128::from(LEAN) / 4;
            g += if right { lean } else { -lean };
        }
    }
    let floor = (speed / 10).min(s);
    let side = (s * s - floor * floor).isqrt();
    let g = g.clamp(-side, side);
    let f = f.clamp(floor, (s * s - g * g).isqrt().max(floor));
    let fit = |v: i128| i64::try_from(v).unwrap_or(0);
    [
        fit((f * d[0] + g * r[0]) / l),
        fit((f * d[1] + g * r[1]) / l),
    ]
}

/// `v` turned by `(cos, sin)` (thousandths) and shortened by the cosine.
fn turned(v: [i64; 2], (c, s): (i64, i64)) -> [i64; 2] {
    let r = [(v[0] * c - v[1] * s) / 1000, (v[0] * s + v[1] * c) / 1000];
    [r[0] * c / 1000, r[1] * c / 1000]
}

/// The velocity `v` of a walker at `p`, cut so that over a tick of `dt` it closes on each body `near` (as of the last
/// tick) by at most half the gap beyond `room` (two radii and slack), and not at all when inside it (#4215). The
/// other body keeps its own half from the same snapshot, so no pair ends a tick nearer than `room` that was not; one
/// already inside never gets nearer. Each cut takes only the excess toward that body (a slide, its side step kept);
/// a velocity still over a bound after three passes is a wait.
fn guard(
    p: [i64; 2],
    v: [i64; 2],
    dt: Micros,
    near: &[Near],
    room: i64,
    slide: Option<[i64; 2]>,
) -> [i64; 2] {
    guard_by(p, v, dt, near, |_| room, slide)
}

/// [`guard`] with each body's own `room`: under the shoulder turn a body the world named keeps one radius and slack,
/// not two (E16).
fn guard_by(
    p: [i64; 2],
    v: [i64; 2],
    dt: Micros,
    near: &[Near],
    room: impl Fn(&Near) -> i64,
    slide: Option<[i64; 2]>,
) -> [i64; 2] {
    let dt = i128::from(dt.max(1));
    let bounds: Vec<([i128; 2], i128, i128)> = near
        .iter()
        .filter_map(|n| {
            let u = [
                i128::from(n.position.x - p[0]),
                i128::from(n.position.z - p[1]),
            ];
            let gap = (u[0] * u[0] + u[1] * u[1]).isqrt();
            let room = i128::from(room(n));
            // At one point there is no way toward it: any step is apart.
            (gap > 0).then(|| (u, gap, (gap - room).max(0) / 2 * 1_000_000 / dt))
        })
        .collect();
    let mut v = [i128::from(v[0]), i128::from(v[1])];
    let over = |v: [i128; 2], (u, gap, most): &([i128; 2], i128, i128)| {
        v[0] * u[0] + v[1] * u[1] - most * gap
    };
    for _ in 0..3 {
        let mut cut = false;
        for b in &bounds {
            let e = over(v, b);
            if e > 0 {
                // Less e / gap² of u, rounded up: the speed toward it falls to its bound.
                let g2 = b.1 * b.1;
                v = [
                    v[0] - (e * b.0[0]).div_euclid(g2) - b.0[0].signum(),
                    v[1] - (e * b.0[1]).div_euclid(g2) - b.0[1].signum(),
                ];
                cut = true;
            }
        }
        if !cut {
            break;
        }
    }
    if bounds.iter().any(|b| over(v, b) > 0) {
        return [0, 0];
    }
    // Along an edge the mover slides the part of a step past it along the edge (its line `slide`): that part keeps
    // within each bound too, so any mix of the two does (#4215, A2-2). The step keeps `keep` millionths of itself.
    if let Some(t) = slide.map(|t| [i128::from(t[0]), i128::from(t[1])]) {
        let tl = (t[0] * t[0] + t[1] * t[1]).isqrt().max(1);
        let along = (v[0] * t[0] + v[1] * t[1]) / tl;
        let mut keep = 1_000_000i128;
        for (u, gap, most) in &bounds {
            // Its speed toward the body, times the gap, and the most it may be.
            let toward = along * ((t[0] * u[0] + t[1] * u[1]) / tl);
            let may = most * gap;
            if toward > may {
                keep = keep.min(may * 1_000_000 / toward);
            }
        }
        v = [v[0] * keep / 1_000_000, v[1] * keep / 1_000_000];
    }
    let fit = |v: i128| i64::try_from(v).unwrap_or(0);
    [fit(v[0]), fit(v[1])]
}

/// Whether a straight walk from where the body stands reaches `s`: the world's `Ask::Toward` answers `s` itself.
fn reaches(host: &mut dyn Host, s: Vec3) -> bool {
    let body = host.body();
    matches!(host.ask(&Ask::Toward { from: body, to: s }), Some(Answer::Point(q)) if q.x == s.x && q.z == s.z)
}

fn walking(v: [i64; 2]) -> ControllerInput {
    ControllerInput {
        velocity: Vec3::new(v[0], 0, v[1]),
        mode: Mode::Surface,
    }
}

fn walk(host: &mut dyn Host, v: [i64; 2]) {
    host.control(walking(v));
}

/// A first step against an edge can slide before the walk knows its direction (#8383).
/// Check the actual displacement against each half-gap. Try the measured slide once,
/// then wait if the surface still diverts the step into another body.
fn surface_step(
    host: &dyn Host,
    p: Vec3,
    step: [i64; 2],
    tick: Micros,
    near: &[Near],
    room: impl Fn(&Near) -> i64 + Copy,
) -> [i64; 2] {
    let actual = |v| {
        let q = host.step_position(walking(v), tick)?;
        Some([q.x - p.x, q.z - p.z])
    };
    let safe = |moved| {
        // A displacement in µm is the velocity for a whole second. The surface
        // already applied its rounding, so the check needs no extra slack.
        guard_by(
            [p.x, p.z],
            moved,
            1_000_000,
            near,
            |n| room(n) - SLACK,
            None,
        ) == moved
    };
    let Some(moved) = actual(step) else {
        return [0, 0];
    };
    if safe(moved) {
        return step;
    }
    let along = guard_by([p.x, p.z], step, tick, near, room, Some(moved));
    if along != step && actual(along).is_some_and(safe) {
        along
    } else {
        [0, 0]
    }
}

impl Route {
    /// Sets the body's waiting mark when it changes (an entry of its own node).
    fn mark(&mut self, host: &mut dyn Host, body: Id, m: Option<(Id, i64)>) {
        if m == self.waiting {
            return;
        }
        let to = match m {
            Some((l, g)) => Value::Array(vec![l.to_value(), int(g)]),
            None => Value::Array(Vec::new()),
        };
        let set = vec![Change::Set {
            node: body,
            field: F_WAITING,
            to,
            by: None,
        }];
        if host.emit(set, None).is_ok() {
            self.waiting = m;
        }
    }

    /// Sets the body it gives way to on its own body when that changes ([`F_GIVES_WAY`]; empty for none).
    fn name_way(&mut self, host: &mut dyn Host, body: Id, to: Option<Id>) {
        if to == self.names {
            return;
        }
        let set = vec![Change::Set {
            node: body,
            field: F_GIVES_WAY,
            to: to.map_or(Value::Array(Vec::new()), |id| id.to_value()),
            by: None,
        }];
        if host.emit(set, None).is_ok() {
            self.names = to;
        }
    }
}

impl Skill for Route {
    fn shape(&self) -> SkillShape {
        SkillShape {
            name: name("souls:walk"),
            claims: vec![Want::All(Class::Locomotion)],
            blocks: Vec::new(),
            cancelled_by: vec![Class::Locomotion],
        }
    }

    /// The walk never draws and never sets a timer: the world may step it beside others (N17b, #3255).
    fn beside(&mut self) -> Option<&mut (dyn Skill + Send)> {
        Some(self)
    }

    fn step(&mut self, host: &mut dyn Host) -> Progress {
        let body = host.body();
        // Its own body field by field, not a whole read: a read copies every field each tick.
        let Some(p) = host.position(body) else {
            return Progress::Failed(name("souls:body-gone"));
        };
        // A new route from the world (N10's reroute): walked from its first leg. While the world carries the body across
        // a link (#7549) it keeps its crossing: a route that crosses that link is taken from there, landing on its next
        // leg; any other waits until the body lands. Asked its way mid-carry, it is off any surface and refused.
        // The link is the one its body shows it carried across; a leg crosses it the same way when it walks to the same
        // end first (a leg carries no direction: one across it the other way walks to its other end).
        let carried = self
            .crossing
            .and_then(|_| host.field(body, F_CROSSING))
            .and_then(|v| read_id(&v).ok())
            .map(|link| (link, self.legs.get(self.leg).map(|l| l.to)));
        let new =
            route_of(host.field(body, F_ROUTE), self.route).and_then(|(n, legs)| match carried {
                None => Some((n, legs, 0, None)),
                Some((link, from)) => legs
                    .iter()
                    .position(|l| {
                        l.link == Some(link)
                            && from.is_some_and(|f| len([l.to.x - f.x, l.to.z - f.z]) <= AT_GOAL)
                    })
                    .map(|k| (n, legs, k, self.crossing)),
            });
        if let Some((n, legs, leg, crossing)) = new {
            (self.route, self.legs, self.leg) = (n, legs, leg);
            (self.crossing, self.last, self.crowd, self.kept) = (crossing, None, 0, 0);
            // Taken: the legs are the walk's own now. The field keeps the count alone, so a read of this body (each
            // walker near it reads it every tick) does not copy the legs (#3213).
            let taken = Value::Array(vec![Value::Uint(n), Value::Array(Vec::new())]);
            let _ = host.emit(
                vec![Change::Set {
                    node: body,
                    field: F_ROUTE,
                    to: taken,
                    by: None,
                }],
                None,
            );
        }
        // Held while the world walks it out: it stands, unmarked.
        if host.field(body, F_HELD).is_some() {
            self.mark(host, body, None);
            return Progress::Going;
        }
        // The shoulder turn (N10's rung): the still bodies the world named as it began, to squeeze past (E16).
        let past: Option<Vec<Id>> = host.field(body, F_SHOULDER).map(|v| match v {
            Value::Array(a) => a.iter().filter_map(|i| read_id(i).ok()).collect(),
            _ => Vec::new(),
        });
        let shoulder = past.is_some();
        let Some(leg) = self.legs.get(self.leg).copied() else {
            // Sent to a point: it stands until its route is given.
            if self.spot && self.route == 0 {
                walk(host, [0, 0]);
                return Progress::Going;
            }
            return Progress::Done;
        };
        // A crossing: carried until the world stands it on the far side.
        if let Some(c) = self.crossing {
            let carried = host.field(body, F_CROSSING).is_some();
            match (c, carried) {
                (_, true) => {
                    self.crossing = Some(Crossing::Carried);
                    return Progress::Going;
                }
                (Crossing::Carried, false) => {
                    self.crossing = None;
                    self.last = None;
                    self.leg += 1;
                    self.landed = Some(p);
                    return Progress::Going;
                }
                (Crossing::Asked, false) => {
                    // Asked with no turns on the link and not carried, and the link now taken in turns without its
                    // leave (#7664: another was let in from the far end in the tick it asked, the world holding this
                    // one back): it drops its ask and waits its turn as one short of the end does, out of the mouth.
                    // An ask made under the link's turns keeps asking (its grant is the link's to take back).
                    // One carried across the link toward it holds it back too, under a grant or not (#7664: the world
                    // begins no crossing toward one coming): it waits out of the mouth until that one lands.
                    let toward = leg.link.is_some_and(|l| coming(&*host, l, leg.to));
                    let held = toward
                        || self.asked_free
                            && leg.link.and_then(|l| host.read(l)).is_some_and(|s| {
                                s.fields.contains_key(&F_TURNS)
                                    && s.fields.get(&F_GRANTED).and_then(|v| read_id(v).ok())
                                        != Some(body)
                            });
                    if held {
                        self.crossing = None;
                    } else {
                        if let Some(link) = leg.link {
                            host.cross(link, self.speed);
                        }
                        return Progress::Going;
                    }
                }
            }
        }
        // A point on the way (a leg with no link that is not the last, E10 #2781) is passed without stopping.
        let mut leg = leg;
        while leg.link.is_none()
            && self.leg + 1 < self.legs.len()
            && len([leg.to.x - p.x, leg.to.z - p.z]) <= AT_GOAL
        {
            self.leg += 1;
            leg = self.legs[self.leg];
        }
        let gap = len([leg.to.x - p.x, leg.to.z - p.z]);
        // Leave to enter: the link's owner names who it lets in (A3).
        let (narrow, granted) = match leg.link.and_then(|l| host.read(l)) {
            Some(s) if s.fields.contains_key(&F_TURNS) => (
                true,
                s.fields.get(&F_GRANTED).and_then(|v| read_id(v).ok()) == Some(body),
            ),
            _ => (false, false),
        };
        // A walker near its link's end that one is carried across toward waits out of the mouth, granted or not
        // (#7664): it would stand where that one lands.
        let wait = narrow && !granted
            || leg
                .link
                .is_some_and(|l| gap < KEEP && coming(&*host, l, leg.to));
        // #8383: taking a place in a shape (ON_SPOT) needs both bodies' room throughout the
        // approach. Link turns and free walks in a crowd keep their own passing policy.
        // The guard must see even the widest pair before either can spend its half of the gap.
        // Only widen the normal neighbourhood for a pair that can actually close that far.
        let stride = self.speed * self.tick / 1_000_000;
        let approach = self.spot && self.spot_within < AT_SPOT && leg.link.is_none();
        let radius = if approach {
            RANGE.max(Size::Giant.apart_mm(Size::Giant) * 1000 + SLACK + 2 * stride)
        } else {
            RANGE
        };
        let room = 2 * self.room + SLACK;
        let mut spaces = std::collections::BTreeMap::new();
        let dist = |n: &Near| len([p.x - n.position.x, p.z - n.position.z]);
        let near: Vec<Near> = match host.ask(&Ask::Near { radius }) {
            Some(Answer::Near(n)) => n
                .into_iter()
                .filter(|n| (n.position.y - p.y).abs() < LEVEL)
                .filter(|n| {
                    if !approach {
                        return true;
                    }
                    let space = host.apart(n.id).map_or(room, |a| room.max(a + SLACK));
                    if dist(n) > RANGE.max(space + 2 * stride) {
                        return false;
                    }
                    if space > room {
                        spaces.insert(n.id, space);
                    }
                    true
                })
                .collect(),
            _ => Vec::new(),
        };
        let space = |n: &Near| spaces.get(&n.id).copied().unwrap_or(room);
        // A wide link whose mouth is crowded is taken in turns too (A2-4): the walker marks itself waiting for it, and
        // from the next tick its owner keeps its turns.
        let crowded = leg.link.is_some()
            && !narrow
            && gap <= MARK
            && near
                .iter()
                .filter(|n| len([n.position.x - leg.to.x, n.position.z - leg.to.z]) <= CROWD_AT)
                .count()
                >= CROWD;
        let mark = match leg.link {
            Some(l) if (narrow || crowded) && gap <= MARK => Some((l, gap)),
            _ => None,
        };
        // #7557: each body at rest near that keeps a room at rest from this one (`Route::room_at_rest`), and that
        // room, µm. A body that held it inside its room and has moved since is no longer kept off. The rule binds where
        // the walk may end (its last leg, within where the crowd may end it short): on the way, passing keeps the
        // guard's rooms alone.
        let rooms: Vec<(Id, Vec3, i64)> = near
            .iter()
            .filter_map(|n| self.room_at_rest(&*host, n).map(|a| (n.id, n.position, a)))
            .collect();
        self.kept_off
            .retain(|id| rooms.iter().any(|(i, ..)| i == id));
        // Never where a doorway's mouth is (one standing there would shut it, A2-2): there it passes as before.
        let ending = leg.link.is_none()
            && self.leg + 1 == self.legs.len()
            && gap <= CROWDED.max(self.short_within)
            && self
                .landed
                .is_none_or(|l| len([p.x - l.x, p.z - l.z]) >= MOUTH);
        if !ending {
            self.kept_off.clear();
        }
        let in_room = rooms
            .iter()
            .any(|(_, q, a)| len([p.x - q.x, p.z - q.z]) < *a);
        let inside = ending && in_room;
        let rest_of = |id: Id| rooms.iter().find(|(i, ..)| *i == id).map(|(.., a)| *a);
        let at_goal = leg.link.is_none()
            && self.leg + 1 == self.legs.len()
            && gap
                <= if self.spot {
                    self.spot_within
                } else {
                    self.arrive
                };
        if wait {
            self.mark(host, body, mark);
            let behind = near
                .iter()
                .filter(|n| dist(n) < BEHIND)
                .any(|n| mark_of(host, n.id).is_some_and(|(l, g)| Some(l) == leg.link && g < gap));
            // In its queue it gives way to nobody: the turns are the link's. One that was giving way when it joined
            // the queue stops, and its mark goes (#7122).
            if (gap <= QUEUE || (gap <= MARK && behind)) && self.giving.take().is_some() {
                self.name_way(host, body, None);
            }
            // Out of the mouth: away from the end; standing on it (a gap of 0, the closest case, #7664: it reached
            // the end in the tick another was let in from the far one), back the way it came, else away from the
            // nearest body, so the one let in never lands on it.
            let out = if gap > 0 {
                Some(([p.x - leg.to.x, p.z - leg.to.z], gap))
            } else {
                self.last
                    .map(|(_, s, _)| ([-s[0], -s[1]], len(s)))
                    .filter(|(_, l)| *l > 0)
                    .or_else(|| {
                        near.iter()
                            .map(|n| ([p.x - n.position.x, p.z - n.position.z], dist(n), n.id))
                            .filter(|(_, d, _)| *d > 0)
                            .min_by_key(|(_, d, id)| (*d, *id))
                            .map(|(o, d, _)| (o, d))
                    })
            };
            if gap < KEEP
                && let Some((o, norm)) = out
            {
                // In the mouth without leave (a grant it lost, or a push): it steps back out of it, so the walker
                // let in next reaches the end (N8's keep-clear, A2-2).
                let half = self.speed / 2;
                let want = [o[0] * half / norm, o[1] * half / norm];
                let step = guard(
                    [p.x, p.z],
                    want,
                    self.tick,
                    &near,
                    2 * self.room + SLACK,
                    None,
                );
                walk(host, step);
                return Progress::Going;
            }
            if gap <= QUEUE || (gap <= MARK && behind) {
                // A walker let into its own narrow place close by: it stands aside, square to the line between
                // them, so it never stands in the mouth that walker goes to (#4215, N8).
                let reach = 2 * (2 * self.room + SLACK);
                // For its own link, only one farther from the end than itself: one nearer it is not held by it.
                // A walker not waiting that it touches (within two spaces and two steps): it stands aside from that
                // one too, so a queue never walls a walker in (#4215).
                let touch = 2 * self.room + SLACK + 2 * self.speed * self.tick / 1_000_000;
                let by =
                    near.iter()
                        .filter(|n| dist(n) <= reach)
                        .find(|n| match mark_of(host, n.id) {
                            Some((l, g)) => {
                                (Some(l) != leg.link || g > gap)
                                    && host.read(l).and_then(|s| {
                                        s.fields.get(&F_GRANTED).and_then(|v| read_id(v).ok())
                                    }) == Some(n.id)
                            }
                            None => dist(n) <= touch,
                        });
                // A body at rest that waits for nothing, nearer than the two bodies keep apart at rest (the world's
                // distance for their sizes, [`Host::apart`], #7359): with no one to stand aside for, the waiter steps
                // back or aside from the nearest such body toward that distance, so a queue never stands against one not
                // in it. With no answer from the world it stands, as before.
                let still = by.is_none().then(|| {
                    near.iter()
                        .filter(|n| {
                            n.velocity.x == 0 && n.velocity.z == 0 && mark_of(host, n.id).is_none()
                        })
                        .filter(|n| host.apart(n.id).is_some_and(|a| dist(n) < a))
                        .min_by_key(|n| (dist(n), n.id))
                });
                if let Some(n) = still.flatten() {
                    self.aside = None;
                    let o = [p.x - n.position.x, p.z - n.position.z];
                    let o = if o == [0, 0] {
                        if body < n.id { [1, 0] } else { [-1, 0] }
                    } else {
                        o
                    };
                    let l = len(o).max(1);
                    let half = self.speed / 2;
                    // Straight back, else square to it either way: a step that keeps the waiter out of the mouth
                    // (KEEP) and in the queue (QUEUE, or where it is when already past it), brings it nearer to no
                    // body it is already nearer than their distance apart, and does not reverse last tick's step;
                    // else it stands.
                    let side = if body < n.id { 1 } else { -1 };
                    let ways = [
                        [o[0], o[1]],
                        [-o[1] * side, o[0] * side],
                        [o[1] * side, -o[0] * side],
                    ];
                    let most = QUEUE.max(gap);
                    let step = ways
                        .iter()
                        .map(|w| {
                            guard(
                                [p.x, p.z],
                                [w[0] * half / l, w[1] * half / l],
                                self.tick,
                                &near,
                                2 * self.room + SLACK,
                                None,
                            )
                        })
                        .find(|s| {
                            let q = [
                                p.x + s[0] * self.tick / 1_000_000,
                                p.z + s[1] * self.tick / 1_000_000,
                            ];
                            let g = len([leg.to.x - q[0], leg.to.z - q[1]]);
                            // Never nearer to a body it already stands too near to.
                            let closes = near.iter().any(|m| {
                                let (was, will) = (
                                    len([m.position.x - p.x, m.position.z - p.z]),
                                    len([m.position.x - q[0], m.position.z - q[1]]),
                                );
                                will < was && host.apart(m.id).is_some_and(|a| will < a)
                            });
                            // Never back the way it stepped last tick: it stands rather than rock.
                            let back = self
                                .apart_step
                                .is_some_and(|w| w[0] * s[0] + w[1] * s[1] < 0);
                            *s != [0, 0] && g >= KEEP && g <= most && !closes && !back
                        })
                        .unwrap_or([0, 0]);
                    self.apart_step = (step != [0, 0]).then_some(step);
                    walk(host, step);
                    return Progress::Going;
                }
                self.apart_step = None;
                let Some(n) = by else {
                    self.aside = None;
                    walk(host, [0, 0]);
                    return Progress::Going;
                };
                let o = [p.x - n.position.x, p.z - n.position.z];
                let o = if o == [0, 0] {
                    if body < n.id { [1, 0] } else { [-1, 0] }
                } else {
                    o
                };
                // The side kept while it moves; turned over when the last step left it where it was (an edge).
                let side = match self.aside {
                    Some((q, s)) if q == p => -s,
                    Some((_, s)) => s,
                    None => {
                        if body < n.id {
                            1
                        } else {
                            -1
                        }
                    }
                };
                let l = len(o).max(1);
                let half = self.speed / 2;
                let want = [-o[1] * side * half / l, o[0] * side * half / l];
                let step = guard(
                    [p.x, p.z],
                    want,
                    self.tick,
                    &near,
                    2 * self.room + SLACK,
                    None,
                );
                self.aside = Some((p, side));
                walk(host, step);
                return Progress::Going;
            }
        }
        // A shortened last stride can leave the feet just inside the arrival
        // tolerance, changing the spacing and heading of a subsequent lift.
        // Spend at most one more guarded step on the straight approach (#8383).
        let finish = approach
            && !inside
            && gap > 0
            && gap <= self.spot_within
            && self.detour.is_none()
            && self
                .last
                .is_some_and(|(q, _, _)| len([leg.to.x - q.x, leg.to.z - q.z]) > self.spot_within);
        match leg.link {
            // Held a step short of the end by a body standing by the mouth: it asks from there (A2-2).
            Some(link) if (gap <= AT_LINK || (gap <= NEAR_LINK && self.short)) && !wait => {
                self.mark(host, body, None);
                walk(host, [0, 0]);
                host.cross(link, self.speed);
                self.crossing = Some(Crossing::Asked);
                self.asked_free = !narrow;
                return Progress::Going;
            }
            // A walk to its spot asked nearer than AT_SPOT (#7475) is done there too once its last step took it no
            // nearer (an edge, the mover): as near as it gets.
            // #7557: never done inside a room at rest: it walks out of it first.
            None if !inside
                && !finish
                && (gap
                    <= if self.spot {
                        self.spot_within
                    } else {
                        self.arrive
                    }
                    || (self.spot
                        && gap <= AT_SPOT
                        && self.last.is_some_and(|(q, _, _)| {
                            len([leg.to.x - q.x, leg.to.z - q.z]) <= gap
                        }))) =>
            {
                walk(host, [0, 0]);
                return Progress::Done;
            }
            _ => {}
        }
        if !wait {
            self.mark(host, body, mark);
        }
        // A straight approach to a precise place can lead into a gap between
        // bodies too narrow to enter. Try a clear bend before getting wedged.
        // The second leg is only a visibility check. The normal mover still
        // checks the surface and the current neighbours on every step.
        if approach
            && self.detour.is_none()
            && self.giving.is_none()
            && self.retry.is_none()
            && self.exit.is_none()
            && !self.out
            && !inside
            && !finish
            && gap <= CROWDED
            && gap > AT_SPOT
            && !spaces.is_empty()
            && near
                .iter()
                .all(|n| n.velocity.x == 0 && n.velocity.z == 0 && dist(n) > space(n) + 2 * stride)
            && near.iter().any(|n| {
                let side = |a: Vec3, b: Vec3, c: Vec3| {
                    ((b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x)).signum()
                };
                let a = n.position;
                // Only anticipate a gap at the destination. Farther ahead
                // the ordinary detour has to respond to the changing crowd.
                len([a.x - leg.to.x, a.z - leg.to.z]) <= RANGE
                    && !clear_by(p, leg.to, std::slice::from_ref(n), space)
                    && near.iter().any(|m| {
                        let b = m.position;
                        side(p, leg.to, a) * side(p, leg.to, b) < 0
                            && side(a, b, p) * side(a, b, leg.to) < 0
                            && len([a.x - b.x, a.z - b.z]) < space(n) + space(m)
                    })
            })
            && near
                .iter()
                .all(|n| len([leg.to.x - n.position.x, leg.to.z - n.position.z]) >= space(n))
            && reaches(host, leg.to)
        {
            let (dx, dz) = (leg.to.x - p.x, leg.to.z - p.z);
            let pass = near.iter().map(space).max().unwrap_or(room) + PASS;
            'bend: for width in 2..=6 {
                for side in [-1, 1] {
                    let offset = side * width * pass / 2;
                    let s = Vec3::new(
                        p.x + dx / 2 - offset * dz / gap,
                        p.y,
                        p.z + dz / 2 + offset * dx / gap,
                    );
                    // The mover may round the corner within AT_DETOUR.
                    let run = len([s.x - p.x, s.z - p.z]).max(1);
                    let turn = Vec3::new(
                        s.x - AT_DETOUR * (s.x - p.x) / run,
                        p.y,
                        s.z - AT_DETOUR * (s.z - p.z) / run,
                    );
                    if clear_by(turn, leg.to, &near, space)
                        && clear_by(p, s, &near, space)
                        && clear_by(s, leg.to, &near, space)
                        && reaches(host, s)
                    {
                        self.detour = Some((s, self.leg, DETOUR_TICKS));
                        break 'bend;
                    }
                }
            }
        }
        // On a way round a body at rest (A2-2): its point, checked straight when it was found, until reached. A way out
        // through an opening (#7456) walks on to its second point once the first is reached.
        let detour = match self.detour {
            Some((s, l, left))
                if l == self.leg
                    && left > 0
                    && (len([s.x - p.x, s.z - p.z]) > AT_DETOUR || (self.out && inside)) =>
            {
                self.detour = Some((s, l, left - 1));
                Some(s)
            }
            Some((s, l, _))
                if l == self.leg
                    && len([s.x - p.x, s.z - p.z]) <= AT_DETOUR
                    && self.exit.is_some() =>
            {
                // The second leg is asked of the world from here, as the first was: it is kept only if a straight
                // walk reaches it.
                let e = self.exit.take().filter(|e| reaches(host, *e));
                self.detour = e.map(|e| (e, l, DETOUR_TICKS));
                e
            }
            // #7557: a walk out of a room at rest that ran out of ticks still inside it: as near as the crowd
            // allows, where it stands (F_SHORT, A2-4).
            // #7557: a walk out that ends the walk: done once out of every room at rest, at its point, or out of ticks.
            Some((s, l, left))
                if self.end_out
                    && (l != self.leg
                        || left == 0
                        || !in_room
                        || len([s.x - p.x, s.z - p.z]) <= AT_DETOUR) =>
            {
                (self.detour, self.exit, self.out, self.end_out) = (None, None, false, false);
                let _ = host.emit(
                    vec![Change::Set {
                        node: body,
                        field: F_SHORT,
                        to: Value::Uint(1),
                        by: None,
                    }],
                    None,
                );
                walk(host, [0, 0]);
                return Progress::Done;
            }
            Some(_) if self.out && inside => {
                (self.detour, self.exit, self.out) = (None, None, false);
                let _ = host.emit(
                    vec![Change::Set {
                        node: body,
                        field: F_SHORT,
                        to: Value::Uint(1),
                        by: None,
                    }],
                    None,
                );
                walk(host, [0, 0]);
                return Progress::Done;
            }
            _ => {
                (self.detour, self.exit, self.out) = (None, None, false);
                None
            }
        };
        let aim = match detour {
            Some(s) => s,
            None if finish => leg.to,
            None => {
                let Some(Answer::Point(aim)) = host.ask(&Ask::Toward {
                    from: body,
                    to: leg.to,
                }) else {
                    return Progress::Failed(name("souls:no-way"));
                };
                aim
            }
        };
        // Those waiting at a narrow place make way: they push only others waiting. The shoulder turn, or the last
        // stretch to its own standing spot (N9): no body pushes it. Those standing on their own spots stand apart
        // already: a walker to its spot passes between them.
        let calm = self.spot && leg.link.is_none() && gap <= CALM;
        let mut pushers: Vec<(Near, i64)> = Vec::new();
        if !shoulder && !calm {
            for n in &near {
                let settled = self.spot && host.field(n.id, F_SETTLED).is_some();
                // A body ahead pushes; one beside or behind only when within two spaces: from farther it would
                // press the walker into an edge (#4215).
                let ahead =
                    (n.position.x - p.x) * (aim.x - p.x) + (n.position.z - p.z) * (aim.z - p.z) > 0;
                // A body standing does not push: the guard keeps its space and a way round passes it (A2-2).
                let standing = self
                    .resting
                    .iter()
                    .any(|(i, k)| *i == n.id && *k >= STANDING);
                if dist(n) <= RANGE
                    && (ahead || (!wait && dist(n) <= 2 * (2 * self.room + SLACK)))
                    && (wait || mark_of(host, n.id).is_none())
                    && !settled
                    && !standing
                {
                    pushers.push((*n, dist(n)));
                }
            }
        }
        let v = wanted(
            body,
            [p.x, p.z],
            [aim.x, aim.z],
            self.speed,
            self.tick,
            &pushers,
            2 * self.room + SLACK,
        );
        // A step the mover cut to nothing last tick is tried turned this tick. The step kept is the guarded one: a
        // wait for another body's space is no edge, and is not turned (#4215).
        let turn = match self.last {
            Some((q, w, t)) if q == p && w != [0, 0] && v != [0, 0] => (t + 1) % TURNS.len(),
            _ => 0,
        };
        // The hard rule under the push: no step into another body's space (#4215).
        let mut want = turned(v, TURNS[turn]);
        // Yielding: held by a lower id, it stands a while, so the lowest id of a knot goes first.
        if let Some((from, left)) = self.yielding {
            if left > 0 && near.iter().any(|n| n.id == from) {
                want = [0, 0];
                self.yielding = Some((from, left - 1));
            } else {
                self.yielding = None;
            }
        }
        // Giving way (#6775): it stands, named on its body, while the one it gives way to is ahead and has not stood
        // GIVE ticks in a row, for GIVE_MOST ticks at most; that one past (or gone), it walks on. One that stood so
        // long took no way (a body with no walk), and one still ahead after GIVE_MOST is not passing: either is left
        // to the way round and the world's ladder as before, and not given way to again while it stays near.
        if let Some((to, stood, all)) = self.giving {
            let ahead = near.iter().find(|n| {
                n.id == to
                    && (n.position.x - p.x) * (aim.x - p.x) + (n.position.z - p.z) * (aim.z - p.z)
                        > 0
            });
            self.giving = match ahead {
                Some(n) if stood < GIVE && all < GIVE_MOST => {
                    want = [0, 0];
                    let still = n.velocity.x == 0 && n.velocity.z == 0;
                    Some((to, if still { stood + 1 } else { 0 }, all + 1))
                }
                Some(_) => {
                    self.vain.push(to);
                    None
                }
                None => None,
            };
        }
        self.vain.retain(|id| near.iter().any(|n| n.id == *id));
        let was = std::mem::take(&mut self.seen);
        self.seen = near
            .iter()
            .map(|n| {
                let first = was.iter().find(|(i, _)| *i == n.id);
                (n.id, first.map_or(n.position, |(_, at)| *at))
            })
            .collect();
        self.name_way(host, body, self.giving.map(|(to, ..)| to));
        // The bodies at rest that give way to this one: each keeps one radius and slack while it passes.
        let given: Vec<Id> = near
            .iter()
            .filter(|n| {
                n.velocity.x == 0
                    && n.velocity.z == 0
                    && dist(n) <= 2 * space(n)
                    && host.field(n.id, F_GIVES_WAY).and_then(|v| read_id(&v).ok()) == Some(body)
            })
            .map(|n| n.id)
            .collect();
        // The edge it slid along lately: its move last tick when the mover turned it from the step asked.
        self.slide = match self.last {
            Some((q, w, _)) if w != [0, 0] => {
                let moved = [p.x - q.x, p.z - q.z];
                let asked = [w[0] * self.tick / 1_000_000, w[1] * self.tick / 1_000_000];
                if moved != [0, 0] && len([moved[0] - asked[0], moved[1] - asked[1]]) > 1_000 {
                    Some((moved, SLID))
                } else {
                    self.slide.and_then(|(t, k)| (k > 1).then_some((t, k - 1)))
                }
            }
            _ => self.slide.and_then(|(t, k)| (k > 1).then_some((t, k - 1))),
        };
        // The shoulder turn (N10's rung, E16): a body the world named as it began keeps one radius and slack, not two,
        // so one standing still in the only way (a doorway, the one gap, by its own order to stay) never walls it in:
        // it squeezes past, one radius off (the guard picks no gap). One on the move again, one within CROWDED of the
        // walk's last goal (no walk ends inside a Soul standing on its goal), every other body and every carried load
        // keep their whole space.
        let goal = (leg.link.is_none() && self.leg + 1 == self.legs.len()).then_some(leg.to);
        let squeezed = |n: &Near| {
            given.contains(&n.id)
                || (past.as_ref().is_some_and(|ids| ids.contains(&n.id))
                    && n.velocity.x == 0
                    && n.velocity.z == 0
                    && goal.is_none_or(|g| len([n.position.x - g.x, n.position.z - g.z]) > CROWDED))
        };
        let squeeze = self.room + SLACK;
        let clearance = |n: &Near| {
            if squeezed(n) {
                squeeze
            } else if self.kept_off.contains(&n.id) {
                // #7557: one that held it inside its room at rest keeps that room until it moves.
                rest_of(n.id).map_or(room, |a| room.max(a + SLACK))
            } else {
                space(n)
            }
        };
        let mut step = guard_by(
            [p.x, p.z],
            want,
            self.tick,
            &near,
            clearance,
            self.slide.map(|(t, _)| t),
        );
        if !spaces.is_empty()
            && step != [0, 0]
            && near.iter().any(|n| dist(n) <= clearance(n) + 2 * stride)
        {
            step = surface_step(host, p, step, self.tick, &near, clearance);
        }
        // Held: the guard cut its step to under half (read at the leg's end next tick, A2-2).
        self.short = len(step) * 2 < len(want);
        // Judged over a window of HOLD ticks: a walker that got under a quarter of its free way, while a lower id
        // is near it ahead, yields to that one (one behind does not hold it, and one standing does not go first).
        self.held += 1;
        let start = *self.window.get_or_insert(p);
        if self.held >= HOLD {
            let moved = len([p.x - start.x, p.z - start.z]);
            let could = self.speed * self.tick * i64::from(HOLD) / 1_000_000;
            if self.yielding.is_none() && moved * 4 < could {
                let reach = 2 * room;
                let by = near
                    .iter()
                    .filter(|n| {
                        n.id < body
                            && dist(n) <= reach
                            && !self
                                .resting
                                .iter()
                                .any(|(i, k)| *i == n.id && *k >= STANDING)
                            && (n.position.x - p.x) * (aim.x - p.x)
                                + (n.position.z - p.z) * (aim.z - p.z)
                                > 0
                    })
                    .min_by_key(|n| (dist(n), n.id));
                if let Some(n) = by {
                    self.yielding = Some((n.id, BACK));
                }
            }
            (self.held, self.window) = (0, None);
        }
        // Held near its goal by a body at rest nearer it: as near as the crowd allows, it has arrived, short of the goal
        // ([`F_SHORT`] on its body).
        let last = leg.link.is_none() && self.leg + 1 == self.legs.len();
        // Never as near as the crowd allows in a doorway's mouth: one standing there would shut it (A2-2).
        let in_mouth = self
            .landed
            .is_some_and(|l| len([p.x - l.x, p.z - l.z]) < MOUTH);
        // #7497: a walk that may end short only near its goal (a form's walk before a step that needs its place within
        // reach) and is kept farther off, within CROWDED, by bodies at rest nearer the goal (within RANGE of it, a way
        // round going along them or not) ends short where it is next held once so kept CROWD_TICKS ticks in all: a way
        // round has had its turn, and the step after it judges its own reach from there (done, or refused by name),
        // never a run held for a minute.
        let far = gap > self.short_within.max(BESIDE);
        if far
            && last
            && !in_mouth
            && gap <= CROWDED
            && near.iter().any(|n| {
                n.velocity.x == 0
                    && n.velocity.z == 0
                    && dist(n) <= RANGE
                    && len([leg.to.x - n.position.x, leg.to.z - n.position.z]) < gap
            })
        {
            self.kept += 1;
        }
        // #7557: where it would come to rest (done at its goal, or ended short), inside a room at rest.
        let mut to_rest = at_goal && inside;
        if last && !in_mouth && gap <= CROWDED.max(self.short_within) && len(step) * 4 < len(want) {
            let stride = self.speed * self.tick / 1_000_000;
            let to_goal = |q: Vec3| len([leg.to.x - q.x, leg.to.z - q.z]);
            // #7557: one it is kept off holds it from its room at rest, wherever it stands from the goal.
            let kept = |n: &Near| self.kept_off.contains(&n.id);
            let reach = |n: &Near| match rest_of(n.id).filter(|_| kept(n)) {
                Some(a) => room.max(a + SLACK) + stride,
                None => space(n) + stride,
            };
            // A body beyond the goal can occupy it too. Once held at the edge of its
            // space, return the unavailable grant rather than detouring around it.
            let occupies = |n: &Near| {
                approach
                    && to_goal(n.position) < space(n) - SLACK
                    && self
                        .resting
                        .iter()
                        .any(|(i, k)| *i == n.id && *k >= STANDING)
            };
            // A walk to its own granted spot is not held by others on theirs: it passes between them (N9).
            let held = near.iter().any(|n| {
                n.velocity.x == 0
                    && n.velocity.z == 0
                    && dist(n) <= reach(n)
                    && (to_goal(n.position) < gap || kept(n) || occupies(n))
                    && mark_of(host, n.id).is_none()
                    && !(self.spot && host.field(n.id, F_SETTLED).is_some())
            });
            // A walk to its own granted spot ends short only when the spot is taken (a body at rest on it), or once
            // held near it CROWD_TICKS ticks in all: a way round, and the world's make-way, come first (A2-4).
            let taken = || {
                near.iter().any(|n| {
                    n.velocity.x == 0
                        && n.velocity.z == 0
                        && (to_goal(n.position) < 2 * self.room || occupies(n))
                })
            };
            let mut counted = false;
            let held =
                held && (!self.spot || taken() || {
                    self.crowd += 1;
                    counted = true;
                    self.crowd >= CROWD_TICKS
                }) && (!far || self.kept >= CROWD_TICKS);
            // A walk asked to end nearer than AT_GOAL (a form's walk before a move, 0.135 E20), or nearer its spot than
            // AT_SPOT (one taking its place in a shape, #7475), that the guard holds within that of its goal for HOLD
            // ticks in all is as near as it gets: a body standing just past or beside the stand point is not nearer
            // the goal, so the rule above never ends it.
            let nearer = if self.spot {
                self.spot_within < AT_SPOT && gap <= AT_SPOT
            } else {
                self.arrive < AT_GOAL && gap <= AT_GOAL
            };
            let held = held
                || (nearer && {
                    if !counted {
                        self.crowd += 1;
                    }
                    self.crowd >= HOLD
                });
            if held && inside {
                to_rest = true;
            } else if held {
                // It says so on its body: the world names it in the walk's `done` (A2-4).
                let _ = host.emit(
                    vec![Change::Set {
                        node: body,
                        field: F_SHORT,
                        to: Value::Uint(1),
                        by: None,
                    }],
                    None,
                );
                walk(host, [0, 0]);
                return Progress::Done;
            }
        }
        // #7557: it never comes to rest inside the room at rest of a body at rest near it. Each body whose room it is
        // in is kept off from now until it moves (the guard keeps that whole room from it), and it walks out (a way
        // round's leg, guarded as every step) to the nearest point outside every such room that a straight walk
        // reaches as the guard lets it: it ends there. At most WALKS_OUT times near a goal: back inside after them, with
        // no such point to walk to, or held on its way out CROWD_TICKS ticks since it was last outside, it ends where it stands as near
        // as the crowd allows ([`F_SHORT`], A2-4), as a walk with no room does.
        if !inside {
            self.cramped = 0;
        }
        if to_rest && !wait {
            for (i, q, a) in &rooms {
                if len([p.x - q.x, p.z - q.z]) < *a && !self.kept_off.contains(i) {
                    self.kept_off.push(*i);
                }
            }
            let k = self
                .walked_out
                .filter(|(g, _)| *g == leg.to)
                .map_or(0, |(_, k)| k);
            let out = if self.out || k >= WALKS_OUT {
                None
            } else {
                self.room_to_stand(host, p, &near, &rooms)
            };
            match out {
                Some(s) => {
                    (self.detour, self.exit, self.out) =
                        (Some((s, self.leg, DETOUR_TICKS)), None, true);
                    self.walked_out = Some((leg.to, k + 1));
                }
                None => {
                    self.cramped += 1;
                    if !self.out || self.cramped >= CROWD_TICKS {
                        let _ = host.emit(
                            vec![Change::Set {
                                node: body,
                                field: F_SHORT,
                                to: Value::Uint(1),
                                by: None,
                            }],
                            None,
                        );
                        walk(host, [0, 0]);
                        return Progress::Done;
                    }
                }
            }
        }
        // Each body near: ticks in a row seen at rest (one standing, not one held for a moment).
        let was = std::mem::take(&mut self.resting);
        self.resting = near
            .iter()
            .filter(|n| n.velocity.x == 0 && n.velocity.z == 0)
            .map(|n| {
                let k = was.iter().find(|(i, _)| *i == n.id).map_or(0, |(_, k)| *k);
                (n.id, k.saturating_add(1))
            })
            .collect();
        // Back from a step back: a way round the body it stepped back from, from here (never back again).
        if self.detour.is_none()
            && let Some(b) = self.retry.take()
            && let Some((s, false, exit)) = self.way_round(host, (p, aim), b, &near, wait, space)
        {
            self.detour = Some((s, self.leg, DETOUR_TICKS));
            self.exit = exit;
        }
        // Held by a body standing ahead: after DETOUR_AFTER ticks, a way round it (A2-2). Not while it gives way: it
        // stands for the one it named, and a step back would end the giving uncounted (#6775).
        if self.detour.is_none() && self.giving.is_none() {
            let standing = |id: Id| self.resting.iter().any(|(i, k)| *i == id && *k >= STANDING);
            // A body waiting its turn at the very link this walk's leg ends at: the queue this walker joins.
            let link = leg.link;
            let queued =
                |host: &dyn Host, id: Id| mark_of(host, id).is_some_and(|(l, _)| link == Some(l));
            let blocker = near
                .iter()
                .filter(|n| {
                    standing(n.id)
                        && dist(n)
                            <= match rest_of(n.id).filter(|_| self.kept_off.contains(&n.id)) {
                                // #7557: one it is kept off holds it from its room at rest.
                                Some(a) => room.max(a + SLACK) + 2 * self.speed * self.tick / 1_000_000,
                                None => space(n) + 2 * stride,
                            }
                        // One waiting its turn at the link this one waits for is the queue: it stands behind it.
                        // One marked for another link is not its queue (#7122).
                        && !(wait && queued(&*host, n.id))
                        && (n.position.x - p.x) * (aim.x - p.x)
                            + (n.position.z - p.z) * (aim.z - p.z)
                            > 0
                })
                .min_by_key(|n| (dist(n), n.id));
            // Held: it gains less than a quarter of its free speed toward its aim this tick.
            let d = [aim.x - p.x, aim.z - p.z];
            let gains = (i128::from(step[0]) * i128::from(d[0])
                + i128::from(step[1]) * i128::from(d[1]))
                / i128::from(len(d).max(1));
            match blocker {
                Some(b) if gains * 4 < i128::from(self.speed) => {
                    self.blocked += 1;
                    if self.blocked >= DETOUR_AFTER {
                        self.blocked = 0;
                        let way = self.way_round(host, (p, aim), *b, &near, wait, space);
                        // No way round it from here, it came head-on (it has come toward this one since it
                        // was first seen near: one that never moved, or stands ahead going the same way, is not
                        // coming through), and the two are alone (no third body in reach: a crowd is the
                        // ladder's): the higher id gives way, the lower steps back if it can (#6775). Two that
                        // both stepped back would meet again where they stood.
                        let head_on = self.seen.iter().any(|(i, at)| {
                            *i == b.id
                                && i128::from(b.position.x - at.x) * i128::from(p.x - b.position.x)
                                    + i128::from(b.position.z - at.z)
                                        * i128::from(p.z - b.position.z)
                                    > 0
                        });
                        let gives = !matches!(way, Some((_, false, _)))
                            && b.id < body
                            && head_on
                            && near.iter().all(|n| n.id == b.id || dist(n) > 2 * space(n))
                            // One waiting its turn at this walk's link is the queue ahead, not one coming
                            // through. A walker on its way to wait its turn (its leg ends at a link taken in
                            // turns) takes part as any walker does until it is in the queue, where it stands
                            // ahead of this (#7122): the turns stay the link's.
                            && !queued(&*host, b.id)
                            && self.giving.is_none()
                            && !self.vain.contains(&b.id);
                        if gives {
                            self.giving = Some((b.id, 0, 0));
                        } else if let Some((s, back, exit)) = way {
                            // #7557: stepping back again from the same body at rest on its last leg, no nearer its
                            // goal: the crowd at rest is as near as it gets. It ends here, or walks out of the rooms
                            // at rest first and ends there: at once where the walk may end (within where the crowd may
                            // end it short, never in a doorway's mouth: `ending`), farther out only once it has
                            // stepped back so for [`BACKS_FAR`], past the ladder's end.
                            // Only a body that keeps a room at rest: never a load carried across the way.
                            let last_leg = leg.link.is_none()
                                && self.leg + 1 == self.legs.len()
                                && rest_of(b.id).is_some();
                            if back && last_leg {
                                // In a row: from the same body, no nearer, and each within two ways round of the
                                // last (a step back and the walk back up to it); else counted afresh.
                                let now = host.now();
                                let within = i64::from(2 * DETOUR_TICKS) * self.tick;
                                self.backs = match self.backs {
                                    Some((i, g, k, since, last))
                                        if i == b.id
                                            && gap + AT_DETOUR >= g
                                            && now.saturating_sub(last) <= within =>
                                    {
                                        Some((i, g, k + 1, since, now))
                                    }
                                    _ => Some((b.id, gap, 1, now, now)),
                                };
                            } else {
                                // A way round that is no step back: it is not stepping back in a row.
                                self.backs = None;
                            }
                            let held = |since: Micros| {
                                ending || host.now().saturating_sub(since) >= BACKS_FAR
                            };
                            if back
                                && last_leg
                                && self
                                    .backs
                                    .is_some_and(|(_, _, k, since, _)| k > BACKS && held(since))
                            {
                                let out = if in_room {
                                    self.room_to_stand(host, p, &near, &rooms)
                                } else {
                                    None
                                };
                                match out {
                                    Some(o) => {
                                        (self.detour, self.exit, self.out, self.end_out) =
                                            (Some((o, self.leg, DETOUR_TICKS)), None, true, true);
                                        self.last = Some((p, step, turn));
                                        walk(host, step);
                                        return Progress::Going;
                                    }
                                    None => {
                                        let _ = host.emit(
                                            vec![Change::Set {
                                                node: body,
                                                field: F_SHORT,
                                                to: Value::Uint(1),
                                                by: None,
                                            }],
                                            None,
                                        );
                                        walk(host, [0, 0]);
                                        return Progress::Done;
                                    }
                                }
                            }
                            self.detour = Some((s, self.leg, DETOUR_TICKS));
                            self.exit = exit;
                            self.yielding = None;
                            // Stepped back: from there it looks for a way round the same body at once.
                            self.retry = back.then_some(*b);
                        }
                    }
                }
                _ => self.blocked = 0,
            }
        }
        self.last = Some((p, step, turn));
        walk(host, step);
        Progress::Going
    }
}

impl Route {
    /// A point beside `b` (a body at rest between the walker at `p` and its aim), clear of every body near and that a
    /// straight walk from `p` reaches (`Ask::Toward` answers it itself): first on the side away from `b`, then the
    /// other, each one, two and three passes out (A2-2). Else sideways along a row, past its end; else, boxed in, in two
    /// legs through an opening in the row ahead; else a step back. The second value says it is a step back, the third is
    /// a way out's second point (#7456).
    fn way_round(
        &self,
        host: &mut dyn Host,
        (p, aim): (Vec3, Vec3),
        blocker: Near,
        near: &[Near],
        wait: bool,
        spacing: impl Fn(&Near) -> i64 + Copy,
    ) -> Option<(Vec3, bool, Option<Vec3>)> {
        let body = host.body();
        let d = [aim.x - p.x, aim.z - p.z];
        let l = len(d);
        if l == 0 {
            return None;
        }
        let b = blocker.position;
        let space = spacing(&blocker);
        let clear_to = |from, to| clear_by(from, to, near, spacing);
        let pass = space + PASS;
        // The side `b` is on, across the way (right of the walk's line positive).
        let r = [-d[1], d[0]];
        let on = (b.x - p.x) * r[0] + (b.z - p.z) * r[1];
        let first = if on > 0 || (on == 0 && body.counter().is_multiple_of(2)) {
            -1
        } else {
            1
        };
        for side in [first, -first] {
            for k in 1..=3 {
                let s = Vec3::new(
                    b.x + side * r[0] * k * pass / l + d[0] * pass / 2 / l,
                    p.y,
                    b.z + side * r[1] * k * pass / l + d[1] * pass / 2 / l,
                );
                // A walker on its way to wait its turn keeps closing on its link: a way round never takes it back.
                if !clear_to(p, s) || (wait && len([aim.x - s.x, aim.z - s.z]) >= l) {
                    continue;
                }
                match host.ask(&Ask::Toward { from: body, to: s }) {
                    Some(Answer::Point(q)) if q.x == s.x && q.z == s.z => {
                        return Some((s, false, None));
                    }
                    _ => break,
                }
            }
        }
        // Against a row of bodies: sideways along it, a little back, to past its end on that side, from where the
        // way on is clear of it.
        for side in [first, -first] {
            let mut lat = 0;
            for n in near {
                let o = [n.position.x - p.x, n.position.z - p.z];
                let f = (o[0] * d[0] + o[1] * d[1]) / l;
                let across = side * (o[0] * r[0] + o[1] * r[1]) / l;
                let standing = self
                    .resting
                    .iter()
                    .any(|(i, k)| *i == n.id && *k >= STANDING);
                if standing && f > -pass && f < 2 * pass && across > -pass {
                    lat = lat.max(across);
                }
            }
            let out = lat + pass;
            let s = Vec3::new(
                p.x + side * r[0] * out / l - d[0] * pass / 2 / l,
                p.y,
                p.z + side * r[1] * out / l - d[1] * pass / 2 / l,
            );
            if !wait
                && clear_to(p, s)
                && matches!(host.ask(&Ask::Toward { from: body, to: s }), Some(Answer::Point(q)) if q.x == s.x && q.z == s.z)
            {
                return Some((s, false, None));
            }
        }
        if wait {
            return None;
        }
        // Boxed in between rows (#7456): an opening in the row ahead (two bodies standing ahead at least two spaces
        // apart, centre to centre), or past the row's end, on the side away from `b` first; reached in two legs, each
        // straight and clear of every body: sideways to a space before the opening, then through it.
        for side in [first, -first] {
            let mut ahead: Vec<(i64, Vec3)> = near
                .iter()
                .filter(|n| {
                    self.resting
                        .iter()
                        .any(|(i, k)| *i == n.id && *k >= STANDING)
                })
                .filter_map(|n| {
                    let o = [n.position.x - p.x, n.position.z - p.z];
                    let f = (o[0] * d[0] + o[1] * d[1]) / l;
                    let across = side * (o[0] * r[0] + o[1] * r[1]) / l;
                    (f > 0 && f < 2 * pass && across > -pass).then_some((across, n.position))
                })
                .collect();
            ahead.sort_by_key(|(a, q)| (*a, q.x, q.z));
            let mut through: Vec<Vec3> = ahead
                .windows(2)
                .filter(|w| {
                    w[0].0 + w[1].0 >= 0
                        && len([w[1].1.x - w[0].1.x, w[1].1.z - w[0].1.z]) >= 2 * space
                })
                .map(|w| Vec3::new((w[0].1.x + w[1].1.x) / 2, p.y, (w[0].1.z + w[1].1.z) / 2))
                .collect();
            if let Some((_, q)) = ahead.last() {
                through.push(Vec3::new(
                    q.x + side * r[0] * pass / l,
                    p.y,
                    q.z + side * r[1] * pass / l,
                ));
            }
            for g in through {
                let before = Vec3::new(g.x - d[0] * space / l, p.y, g.z - d[1] * space / l);
                let past = Vec3::new(g.x + d[0] * space / l, p.y, g.z + d[1] * space / l);
                if clear_to(p, before) && clear_to(before, past) && reaches(host, before) {
                    return Some((before, false, Some(past)));
                }
            }
        }
        // Hemmed in, no way round from here: a step back the way it came, to look again from there; half as far when
        // a whole step back would end too near a body (#7456).
        for k in [1, 2] {
            let back = Vec3::new(p.x - d[0] * pass / k / l, p.y, p.z - d[1] * pass / k / l);
            if clear_to(p, back) && reaches(host, back) {
                return Some((back, true, None));
            }
        }
        None
    }

    /// The room at rest `n` keeps from this walker, µm (#7557): the two bodies' distance apart at rest, as the world
    /// measures it (`Host::apart`, both classes' radii). Only for a body standing (seen at rest [`STANDING`] ticks in a
    /// row: one held still for a moment in a crowd that moves is not at rest) that is not waiting its turn at a link (a
    /// queue keeps its own spacing, #7359) and, on a walk to its own spot, not standing on its own (N9: spots are
    /// granted apart); `None` when the world does not say.
    fn room_at_rest(&self, host: &dyn Host, n: &Near) -> Option<i64> {
        let still = n.velocity.x == 0 && n.velocity.z == 0;
        let own_spot = self.spot && host.field(n.id, F_SETTLED).is_some();
        if !still || own_spot || mark_of(host, n.id).is_some() {
            return None;
        }
        host.apart(n.id)
    }

    /// The nearest point to `p` outside every room at rest in `rooms` (each body's position and room, with [`SLACK`]),
    /// not in a doorway's mouth,
    /// that a straight walk from `p` reaches as the guard lets it, and the world answers itself (`Ask::Toward`):
    /// on the way it comes no nearer a body with a room at rest than that room, nor any other than two radii, or than
    /// the body is now when that is less (`clear_by`). Sixteen ways round, [`OUT_STEP`] apart, out to [`RANGE`]
    /// (#7557).
    fn room_to_stand(
        &self,
        host: &mut dyn Host,
        p: Vec3,
        near: &[Near],
        rooms: &[(Id, Vec3, i64)],
    ) -> Option<Vec3> {
        // Sixteen ways round, thousandths: a sixteenth of a turn apart.
        const WAYS: [(i64, i64); 16] = [
            (1000, 0),
            (924, 383),
            (707, 707),
            (383, 924),
            (0, 1000),
            (-383, 924),
            (-707, 707),
            (-924, 383),
            (-1000, 0),
            (-924, -383),
            (-707, -707),
            (-383, -924),
            (0, -1000),
            (383, -924),
            (707, -707),
            (924, -383),
        ];
        // Outside every room, and where the walk may end: never in a doorway's mouth (A2-2), where it would walk
        // back in.
        let outside = |s: Vec3| {
            rooms
                .iter()
                .all(|(_, q, a)| len([s.x - q.x, s.z - q.z]) >= a + SLACK)
                && self
                    .landed
                    .is_none_or(|l| len([s.x - l.x, s.z - l.z]) >= MOUTH)
        };
        for k in 1..=RANGE / OUT_STEP {
            let r = k * OUT_STEP;
            for (x, z) in WAYS {
                let s = Vec3::new(p.x + x * r / 1000, p.y, p.z + z * r / 1000);
                let room = |n: &Near| {
                    rooms
                        .iter()
                        .find(|(i, ..)| *i == n.id)
                        .map_or(2 * self.room + SLACK, |(.., a)| a + SLACK)
                };
                if outside(s) && clear_by(p, s, near, room) && reaches(host, s) {
                    return Some(s);
                }
            }
        }
        None
    }
}

/// Whether a straight walk from `p` to `s` keeps out of each near body's `room`: no point of it comes nearer a body
/// than that, or than the body is now when that is less.
fn clear_by(p: Vec3, s: Vec3, near: &[Near], room: impl Fn(&Near) -> i64) -> bool {
    let d = [i128::from(s.x - p.x), i128::from(s.z - p.z)];
    let l2 = d[0] * d[0] + d[1] * d[1];
    near.iter().all(|n| {
        let room = i128::from(room(n));
        let o = [
            i128::from(n.position.x - p.x),
            i128::from(n.position.z - p.z),
        ];
        let now2 = o[0] * o[0] + o[1] * o[1];
        let along = if l2 == 0 {
            0
        } else {
            ((o[0] * d[0] + o[1] * d[1]) * 1_000_000 / l2).clamp(0, 1_000_000)
        };
        let c = [d[0] * along / 1_000_000, d[1] * along / 1_000_000];
        let at2 = (o[0] - c[0]).pow(2) + (o[1] - c[1]).pow(2);
        at2 >= (room * room).min(now2)
    })
}

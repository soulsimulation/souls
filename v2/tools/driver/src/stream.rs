//! The public stream as a viewer reads it (stage 2a, #4154): act wait measured to what a viewer can see, not to the
//! gateway's answer.
//!
//! With `--stream <http://host:port/path/>` (the stream's folder as the viewers' origin serves it, V2) one task reads
//! the stream the way the page's worker does (`v2/web/src/source/worker.ts`): the pointer every [`POLL`] (the page's
//! 250 ms), then every part the pointer names that it has not had, in number order, over plain HTTP. Each part is read
//! as a page reads it (`StreamPart::read`, then T6's `Part::read`), and the first time an effect caused by an intent
//! (`Cause::Intent(id)`, T6 rule 6) is seen, its arrival is kept by the intent's id. A receipt or acceptance names the
//! same id (field 4, `v2/docs/intents.md` rule 8), so the driver joins the two: an act's wait is from its send to the
//! arrival of the first part that shows something it caused. The parts already written when the run starts are not
//! read (the page joining late reads a baseline instead; nothing in them is the run's).
//!
//! It also keeps the stream's own lag: each part's arrival against the wall time its world-time end fell at (the
//! pointer's anchor), the part of every act wait that is the stream's cut and settle, not the load.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use replica::effects::{Body, Cause, Part, read_id};
use replica::encode::{Value, decode, to_hex};
use replica::ids::Id;
use replica::stream::{Pointer, StreamPart};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The page's pointer poll (`worker.ts`, `setInterval(poll, 250)`).
pub const POLL: Duration = Duration::from_millis(250);

/// One motion sample of a node (S11): Unix ms of its part's arrival, its pose's frame, x and z µm, and whether it moved.
pub type Sample = (u64, Id, [i64; 2], bool);

/// What the reader saw: each intent's first visible effect (Unix ms of the part's arrival), the stream's lag per part
/// (ms), the parts read and the reads that failed.
#[derive(Default)]
pub struct Seen {
    pub first: HashMap<Id, u64>,
    pub lag_ms: Vec<i64>,
    /// At each pointer read: how far behind the wall the newest part's world-time end was (the writer's lag alone).
    pub writer_lag_ms: Vec<i64>,
    pub parts: u64,
    pub failed: u64,
    /// S11: each node's motion samples (T4's hand-offs) as the stream showed them: Unix ms of the part's arrival, the
    /// frame its pose is in, x and z µm in that frame, and whether it was moving (a speed).
    pub motion: HashMap<Id, Vec<Sample>>,
    /// S11: the `body-of` links the stream showed, each its two ends: a Soul born during the run (C3: at its first
    /// act) and its body.
    pub body_of: Vec<[Id; 2]>,
    /// #7479: each body's moves as the stream showed them (a run's `souls:form-move` record): Unix ms of its start and
    /// of its end (the record's ending, else its last phase's; `u64::MAX` for a phase held until released), cut
    /// short by the run's `souls:form-ended`.
    pub moves: HashMap<Id, Vec<(u64, u64)>>,
}

/// An HTTP/1.1 GET (one connection a request, as `--remote` is plain): the status and the body.
async fn get(base: &str, path: &str) -> Result<(u16, Vec<u8>), String> {
    let rest = base
        .strip_prefix("http://")
        .ok_or("--stream: give http://")?;
    let (host, dir) = rest.split_once('/').unwrap_or((rest, ""));
    let mut s = tokio::net::TcpStream::connect(host)
        .await
        .map_err(|e| e.to_string())?;
    let req = format!(
        "GET /{dir}{path} HTTP/1.1\r\nHost: {host}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    s.write_all(req.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.map_err(|e| e.to_string())?;
    let at = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("no HTTP answer")?;
    let head = String::from_utf8_lossy(&buf[..at]).to_ascii_lowercase();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let mut body = buf[at + 4..].to_vec();
    if head.contains("transfer-encoding: chunked") {
        let (mut out, mut i) = (Vec::new(), 0);
        while let Some(end) = body[i..].windows(2).position(|w| w == b"\r\n") {
            let n = usize::from_str_radix(
                String::from_utf8_lossy(&body[i..i + end])
                    .split(';')
                    .next()
                    .unwrap_or("0")
                    .trim(),
                16,
            )
            .unwrap_or(0);
            if n == 0 {
                break;
            }
            let from = i + end + 2;
            out.extend_from_slice(&body[from..(from + n).min(body.len())]);
            i = from + n + 2;
            if i >= body.len() {
                break;
            }
        }
        body = out;
    }
    Ok((status, body))
}

/// The pointer's newest part, the folder its parts are in (`g/<generation>/` for a public stream with a baseline,
/// else the stream's own), and its anchor.
fn pointer(bytes: &[u8]) -> Option<(Option<u64>, String, Pointer)> {
    let p = Pointer::read(bytes).ok()?;
    let generation = match decode(bytes).ok()?.value {
        Value::Map(m) => match m.get(&8) {
            Some(Value::Bytes(h)) => format!("g/{}/", to_hex(h)),
            _ => String::new(),
        },
        _ => String::new(),
    };
    Some((p.newest, generation, p))
}

/// #7479: a run's move as it starts, and a run's end (`v2/web/src/source/worker.ts` reads the same two).
const MOVED: &str = "souls:form-move";
const RUN_ENDED: &str = "souls:form-ended";
/// A phase end at or past this is a held phase's (`Micros::MAX`, B2's record): it lasts until released.
const HELD: i64 = i64::MAX / 2;

/// A `souls:form-move` event's body and its move's span in world µs: `{2: body, 3: record}`, the record `{7: start,
/// 8: [phase end, ...], 9: {1: ended at}}` (`replica::moves::MoveRecord::to_value`).
pub fn move_span(fields: &std::collections::BTreeMap<u64, Value>) -> Option<(Id, i64, i64)> {
    let body = read_id(fields.get(&2)?).ok()?;
    let Value::Map(r) = fields.get(&3)? else {
        return None;
    };
    let int = |v: &Value| match v {
        Value::Uint(u) => i64::try_from(*u).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    };
    let start = int(r.get(&7)?)?;
    let ended = match r.get(&9) {
        Some(Value::Map(m)) => m.get(&1).and_then(int),
        _ => None,
    };
    let last = match r.get(&8)? {
        Value::Array(a) => a.last().and_then(int),
        _ => None,
    };
    Some((body, start, ended.or(last)?))
}

/// Whether an effect shows something on the page: changes, a transfer, or events (a say's `souls:said`).
fn visible(e: &replica::effects::Effect) -> bool {
    match &e.body {
        Body::Changes(c) => !c.is_empty() || e.events.as_ref().is_some_and(|v| !v.is_empty()),
        Body::Transfer(_) => true,
        _ => e.events.as_ref().is_some_and(|v| !v.is_empty()),
    }
}

/// Reads the stream at `base` until `stop`, then hands back what it saw.
// A tool, not the engine: arrival times are wall-clock time (K7, v2/clippy.toml).
#[allow(clippy::disallowed_methods)]
pub async fn read(base: String, stop: Arc<AtomicBool>) -> Seen {
    let now_ms = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64)
    };
    let mut seen = Seen::default();
    let mut last: Option<(String, u64)> = None;
    let mut tick = tokio::time::interval(POLL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while !stop.load(Ordering::Relaxed) {
        tick.tick().await;
        let Ok((200, b)) = get(&base, "pointer").await else {
            seen.failed += 1;
            continue;
        };
        let Some((Some(newest), dir, p)) = pointer(&b) else {
            continue;
        };
        // The writer's own lag, apart from this reader's: how far behind the wall the newest part's end was when the
        // pointer was read.
        if let Some(to) = p.newest_to {
            let end_wall = p.anchor_wall_ms as i64 + (to - p.anchor_world) / 1000;
            seen.writer_lag_ms.push(now_ms() as i64 - end_wall);
        }
        let from = match &last {
            // The parts written before the run are not the run's.
            None => {
                last = Some((dir, newest));
                continue;
            }
            Some((d, n)) if *d == dir => n + 1,
            // A new generation: its parts are numbered afresh.
            Some(_) => 0,
        };
        for n in from..=newest {
            let Ok((200, bytes)) = get(&base, &format!("{dir}{n}")).await else {
                seen.failed += 1;
                continue;
            };
            let at = now_ms();
            let Ok(sp) = StreamPart::read(&bytes) else {
                seen.failed += 1;
                continue;
            };
            seen.parts += 1;
            let end_wall = p.anchor_wall_ms as i64 + (sp.to - p.anchor_world) / 1000;
            seen.lag_ms.push(at as i64 - end_wall);
            let Ok(part) = Part::read(&sp.part) else {
                seen.failed += 1;
                continue;
            };
            for e in &part.effects {
                if let (Cause::Intent(id), true) = (e.envelope.cause, visible(e)) {
                    seen.first.entry(id).or_insert(at);
                }
                // #7479: a move's span in wall ms, by the pointer's anchor (as the part's end above)
                let wall = |us: i64| {
                    (p.anchor_wall_ms as i64 + (us - p.anchor_world) / 1000).max(0) as u64
                };
                for ev in e.events.iter().flatten() {
                    match ev.name.as_str() {
                        MOVED => {
                            if let Some((body, start, end)) = move_span(&ev.fields) {
                                let end = if end >= HELD { u64::MAX } else { wall(end) };
                                seen.moves.entry(body).or_default().push((wall(start), end));
                            }
                        }
                        RUN_ENDED => {
                            let ended = wall(e.envelope.at);
                            if let Some(spans) = ev
                                .fields
                                .get(&2)
                                .and_then(|b| read_id(b).ok())
                                .and_then(|b| seen.moves.get_mut(&b))
                            {
                                for s in spans.iter_mut().filter(|s| s.0 <= ended && s.1 > ended) {
                                    s.1 = ended;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if let Body::Changes(changes) = &e.body {
                    for c in changes {
                        if let replica::effects::Change::Link { ty, ends, .. } = &c.change
                            && ty.as_str().ends_with("body-of")
                        {
                            seen.body_of.push(*ends);
                        }
                        if let replica::effects::Change::Motion(h) = &c.change {
                            let p = h.pose.position;
                            let moving = h.linear != replica::pose::Vec3::ZERO;
                            seen.motion.entry(h.node).or_default().push((
                                at,
                                h.pose.frame.node,
                                [p.x, p.z],
                                moving,
                            ));
                        }
                    }
                }
            }
        }
        last = Some((dir, newest));
    }
    seen
}

//! #5580, step 0 of the redesign (the issue's "Redesign approved, with conditions"): the rule that every holder has one
//! home, worked out here only, run against the engine's own checks, beside the words the engine's own refusals say.
//! Nothing in the engine calls it. Ignored: a measurement, on a release build, `cargo test --release -p worldd --test
//! crew_homes_sweep -- --ignored --nocapture`. With `HOMES_OUT=<file>` it writes the first refusals to compare with a
//! model; `RULE=<name>` names the words' rule in what it prints (the engine's it is built with).
//!
//! Two ways to ask. **Engine:** in the engine's order, a take its crew's size, then `Assembly::take_check` on a real
//! tree; a lift `Load::check_lift`, `Load::check_sides`, then the held check (`Crew::carriers`, `out_of_reach`).
//! **Reach only:** the same functions, but a take of a load the engine takes only by a lift (`part.not-a-part`), of a
//! crew too small or too large, or too far from the middle goes to the held check alone, and a lift's crew counts as
//! the number its load asks for. Every `take_check` that gets to the reach is asserted to say what the held check says.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Refusal, Rest,
    schema_hash,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Minter, Purpose, Scope};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json;
use replica::tree::{Rules, Tree};
use replica::world_model::{Audience, plain, show};
use sim::activity::Activities;
use sim::activity::carry::grips::{self, Grip};
use sim::activity::carry::{
    Carry, END_CLEAR, GRIP_REACH, Load, REACH, SIDE_REACH, pair_sides, yaw_toward,
};
use sim::structure::Structure;
use worldd::assembly::{Assembly, Carrier, Crew, Stood, out_of_reach};

type Xz = [i64; 2];
type R<T> = Result<T, Refusal>;

const ARRIVES: i64 = skills::route::AT_SPOT;
const STANDING: i64 = 2_060_000;
const GROUND: &str = "eden:ground";
const CREW: &str = "mars:carry_activity";

fn full(kind: &str) -> Name {
    let hash = replica::encode::to_hex(&replica::ids::sha256(kind.as_bytes()));
    Name::new(&format!("{kind}@1220{hash}")).expect("a name")
}

fn entries() -> Vec<(PathBuf, json::Value)> {
    fn files(d: &Path, out: &mut Vec<PathBuf>) {
        for f in std::fs::read_dir(d).expect("the library") {
            let p = f.expect("a file").path();
            if p.is_dir() {
                files(&p, out);
            } else if p.extension().is_some_and(|x| x == "json") {
                out.push(p);
            }
        }
    }
    let mut all = Vec::new();
    files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds"),
        &mut all,
    );
    all.sort();
    all.into_iter()
        .filter_map(|p| {
            let e = json::parse(&std::fs::read_to_string(&p).ok()?).ok()?;
            Some((p, e))
        })
        .collect()
}

/// Which check refused, in the engine's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Check {
    Size,
    NotAPart,
    TooFar,
    LiftEnds,
    LiftSides,
    Held,
    Above,
    Other,
}

/// A refusal: which check, the holder it measured (0 the back, 1 the front, 2.. the sides), and its words.
#[derive(Clone, Debug)]
struct No {
    check: Check,
    measured: Option<usize>,
    mm: Option<i128>,
    name: String,
    detail: String,
}

impl No {
    fn grip(&self) -> bool {
        matches!(self.check, Check::LiftEnds | Check::LiftSides | Check::Held)
    }
}

fn body(n: usize) -> Id {
    // The front 1, the back 2, the sides 3.., as their words have them.
    let id = [2, 1].get(n).copied().unwrap_or(n as u64 + 1);
    Id::new(Scope([1; 16]), id).expect("an id")
}

/// The holder a refusal's words start with.
fn subject(detail: &str, crew: usize) -> Option<usize> {
    if detail.starts_with("the back ") {
        Some(0)
    } else if detail.starts_with("the front ") {
        Some(1)
    } else {
        (2..crew).find(|n| {
            let who = format!("the side carrier {} ", show(body(*n)));
            detail.starts_with(&who)
        })
    }
}

fn xz(v: Vec3) -> Xz {
    [v.x, v.z]
}

fn square(p: Xz, q: Xz) -> i128 {
    i128::from(p[0] - q[0]).pow(2) + i128::from(p[1] - q[1]).pow(2)
}

fn dot(a: Xz, b: Xz) -> i128 {
    i128::from(a[0]) * i128::from(b[0]) + i128::from(a[1]) * i128::from(b[1])
}

fn far(p: Xz, q: Xz) -> bool {
    square(p, q) > i128::from(ARRIVES).pow(2)
}

/// A load on a real tree, turned `rot` with its middle over `middle`, its crew's node and the engine's assemblies.
struct Case {
    file: String,
    load: Load,
    grips: Vec<Grip>,
    tree: Tree,
    acts: Activities,
    asm: Assembly,
    ground: Id,
    crew: Id,
    part: Id,
    rot: Quat,
    middle: Xz,
    axis: Option<Xz>,
}

impl Case {
    fn new(
        p: &Path,
        e: &json::Value,
        library: &json::Value,
        yaw: i64,
        middle: Xz,
        stands: bool,
    ) -> Option<Case> {
        let load = Load::of(e).ok()?;
        let kind = full(plain(e.get("kind")?.str()?));
        let grips = grips::grips_of(e).expect("grips");
        let turn = Quat::from_yaw_mdeg(yaw).expect("a yaw");
        let rot = if stands {
            turn
        } else {
            turn.then(load.turn).expect("turned")
        };
        let m = rot.rotate(load.middle).expect("its middle");
        let half = if stands { m.y } else { load.rest };
        let at = Vec3::new(middle[0] - m.x, half - m.y, middle[1] - m.z);
        let mut mint = Minter::new(Scope([0x58; 16]));
        let mut id = || mint.mint().expect("an id");
        let (ground, crew, part) = (id(), id(), id());
        let names = [full(GROUND), full(CREW), kind.clone()];
        let hv = Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"souls/5580/1").to_bytes()),
            ),
            (2, Value::Bytes(schema_hash().to_bytes())),
            (3, Value::Bytes(ground.scope().0.to_vec())),
            (4, ground.to_value()),
            (5, Value::Uint(0)),
            (
                6,
                Value::Array(names.iter().cloned().map(Value::Text).collect()),
            ),
            (7, Value::Array(Vec::new())),
        ]));
        let header = Header::read(&encode(&hv).expect("bytes")).expect("a header");
        let create = |node, kind: &Name, position, orientation| ChangeRec {
            change: Change::Create {
                node,
                kind: kind.clone(),
                pose: Pose {
                    frame: Frame {
                        node: ground,
                        slot: None,
                    },
                    position,
                    orientation,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
            rest: Rest::new(),
        };
        let effect = Effect {
            envelope: Envelope {
                sequence: 1,
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: ground,
            },
            body: Body::Changes(vec![
                create(crew, &names[1], Vec3::ZERO, Quat::IDENTITY),
                create(part, &kind, at, rot),
            ]),
            events: None,
            rest: Rest::new(),
        };
        let mut tree = Tree::start(ground, names[0].clone());
        let mut effect = effect;
        effect.envelope.sequence = tree.next();
        let v = Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(vec![effect.to_value()])),
        ]));
        let written = Part::read(&encode(&v).expect("bytes")).expect("a part");
        tree.apply(&header, &written).expect("the load placed");
        let rules = Rules {
            kinds: BTreeMap::new(),
            souls: Default::default(),
            audiences: BTreeMap::new(),
        };
        let acts = Activities::new(header.clone(), rules.clone(), tree.next(), Vec::new());
        let asm = Assembly::new(header, rules, Structure::from_entries(library));
        let axis = load.lies_along(rot).expect("an axis");
        assert_eq!(axis.is_none(), stands, "{}", p.display());
        Some(Case {
            file: p.file_stem().unwrap_or_default().display().to_string(),
            load,
            grips,
            tree,
            acts,
            asm,
            ground,
            crew,
            part,
            rot,
            middle,
            axis,
        })
    }

    /// A start's place, along and across the load (a standing one: along and across its own x).
    fn at(&self, p: Xz) -> Xz {
        let a = self
            .axis
            .unwrap_or_else(|| xz(self.rot.rotate(Vec3::new(1_000_000, 0, 0)).expect("x")));
        Load::stand_at(self.middle, a, p)
    }

    fn stood(at: &[Xz]) -> Vec<Stood> {
        at.iter()
            .enumerate()
            .map(|(n, p)| Stood {
                body: body(n),
                feet: Vec3::new(p[0], 0, p[1]),
                reach: STANDING,
            })
            .collect()
    }

    /// The load as a lift has it: turned round when the front stands nearer its − end.
    fn lifted(&self, at: &[Xz]) -> (Load, Option<Xz>) {
        match self.axis {
            Some(v) if dot(v, [at[1][0] - at[0][0], at[1][1] - at[0][1]]) < 0 => {
                (self.load.reversed().expect("round"), Some([-v[0], -v[1]]))
            }
            v => (self.load, v),
        }
    }

    /// The load as the crew holds it and its node, for a take (as `take_check` has it) or a lift (as the engine does).
    fn held(&self, take: bool, load: &Load, at: &[Xz]) -> R<((Vec3, Quat), (Vec3, Quat))> {
        let v = |p: Xz| Vec3::new(p[0], 0, p[1]);
        if !take {
            return Ok((
                load.held()?,
                Carry::pose_at(v(at[1]), v(at[0]), load.carried)?,
            ));
        }
        let turn = yaw_toward([at[1][0] - at[0][0], at[1][1] - at[0][1]])?;
        let [w, x, y, z] = turn.parts();
        // A half turn is written with its other sign, as the engine's `conj` has it.
        let back = Quat::new(w, -x, -y, -z)
            .or_else(|_| Quat::new(-w, x, y, z))
            .expect("conj");
        let inside = back.then(self.rot).expect("inside");
        let m = inside.rotate(load.middle).expect("its middle");
        let slot = match self.axis {
            Some(_) => Vec3::new(-m.x, 0, -m.z),
            None => Vec3::ZERO,
        };
        let up = load.held_at(slot, inside)?.carried;
        let node = Vec3::new((at[0][0] + at[1][0]) / 2, up, (at[0][1] + at[1][1]) / 2);
        Ok(((slot, inside), (node, turn)))
    }

    fn held_check(&self, take: bool, load: &Load, at: &[Xz]) -> R<Result<(), No>> {
        let (held, node) = self.held(take, load, at)?;
        let stood = Case::stood(at);
        let crew = Crew {
            grips: &self.grips,
            load,
            front: stood[1],
            back: stood[0],
            sides: &stood[2..],
        };
        let carriers = crew.carriers(held)?;
        let Err(r) = out_of_reach(&carriers, node) else {
            return Ok(Ok(()));
        };
        let off = |c: &Carrier| {
            let g = node.1.rotate(c.grip).expect("a grip");
            square(xz(c.feet), [node.0.x + g.x, node.0.z + g.z]).isqrt()
        };
        let c = carriers
            .iter()
            .find(|c| out_of_reach(&[**c], node).is_err())
            .expect("one out of reach");
        let on_plan = carriers.iter().any(|c| off(c) > i128::from(GRIP_REACH));
        Ok(Err(No {
            check: if on_plan { Check::Held } else { Check::Above },
            measured: (0..at.len()).find(|n| body(*n) == c.body),
            mm: Some(off(c) / 1000),
            name: r.name.to_owned(),
            detail: r.detail,
        }))
    }

    /// What the engine's checks say, in its order (`strict`), or of its reach only.
    fn ask(&self, take: bool, strict: bool, at: &[Xz]) -> Result<(), No> {
        let no = |check, r: Refusal| No {
            check,
            measured: subject(&r.detail, at.len()),
            mm: None,
            name: r.name.to_owned(),
            detail: r.detail,
        };
        let odd = |r| no(Check::Other, r);
        let n = at.len();
        if take {
            let size = if (n as u64) < self.load.crew {
                Some("carry-crew-too-small")
            } else if n > self.load.most() {
                Some("carry-crew-too-large")
            } else {
                None
            };
            let held = self.held_check(true, &self.load, at).map_err(odd)?;
            if strict && let Some(name) = size {
                return Err(No {
                    check: Check::Size,
                    measured: None,
                    mm: None,
                    name: name.to_owned(),
                    detail: String::new(),
                });
            }
            let got = self.take_check(at);
            match got {
                Ok(()) => assert!(held.is_ok(), "{}: {at:?} {held:?}", self.file),
                Err(r) if r.name == "part.grip-out-of-reach" => {
                    assert!(held.is_err(), "{}: {at:?} {r:?}", self.file);
                }
                Err(r) if strict => {
                    let check = match r.name {
                        "part.not-a-part" => Check::NotAPart,
                        "part.out-of-reach" => Check::TooFar,
                        _ => Check::Other,
                    };
                    return Err(no(check, r));
                }
                Err(_) => {}
            }
            return held;
        }
        let (load, axis) = self.lifted(at);
        let count = if strict { n } else { n.max(load.crew as usize) };
        let beside: Vec<(Id, Xz)> = (2..n).map(|k| (body(k), at[k])).collect();
        let first = |check, r: Refusal| match r.name.starts_with("carry-crew-") {
            true => no(Check::Size, r),
            false => no(check, r),
        };
        load.check_lift(count, at[1], at[0], self.middle, axis, &self.grips)
            .map_err(|r| first(Check::LiftEnds, r))?;
        let most = if strict { n } else { n.min(load.most()) };
        load.check_sides(most, at[1], at[0], self.middle, axis, &beside, &self.grips)
            .map_err(|r| first(Check::LiftSides, r))?;
        self.held_check(false, &load, at).map_err(odd)?
    }

    fn take_check(&self, at: &[Xz]) -> R<()> {
        let stood = Case::stood(at);
        let crew = Crew {
            grips: &self.grips,
            load: &self.load,
            front: stood[1],
            back: stood[0],
            sides: &stood[2..],
        };
        self.asm
            .take_check(
                &self.tree,
                &self.acts,
                self.crew,
                self.part,
                (stood[1].feet, stood[0].feet),
                self.ground,
                false,
                STANDING,
                Some(&crew),
            )
            .map(|_| ())
    }

    /// Who and where the words of the engine's own refusal name, when it is refused for its reach.
    fn words(&self, take: bool, at: &[Xz], no: &No) -> Option<(usize, Xz)> {
        let detail = if matches!(no.check, Check::LiftEnds | Check::LiftSides) {
            no.detail.clone()
        } else {
            let (load, axis) = match take {
                true => (self.load, self.axis),
                false => self.lifted(at),
            };
            let (held, node) = self.held(take, &load, at).ok()?;
            let stood = Case::stood(at);
            let crew = Crew {
                grips: &self.grips,
                load: &load,
                front: stood[1],
                back: stood[0],
                sides: &stood[2..],
            };
            let r = crew.reach(held, node, self.middle, axis, take);
            r.err()?.detail
        };
        let (_, rest) = detail.split_once("next: stand at (")?;
        let (x, z) = rest.split_once(") mm")?.0.split_once(", ")?;
        let to = [x, z].map(|v| v.parse::<i64>().expect("mm") * 1000);
        Some((subject(&detail, at.len())?, to))
    }

    /// The redesign's homes, written in whole millimetres. A load that stands: the place the engine's reach check
    /// gives each on main.
    fn homes(&self, take: bool, at: &[Xz]) -> Vec<Option<Xz>> {
        let written = |p: Xz| p.map(|v| v / 1000 * 1000);
        let line = [at[1][0] - at[0][0], at[1][1] - at[0][1]];
        let off = self.load.half_width + SIDE_REACH;
        let Some(a) = self.axis else {
            let Ok((held, _)) = self.held(take, &self.load, at) else {
                return vec![None; at.len()];
            };
            let e = self
                .load
                .held_at(held.0, held.1)
                .and_then(|l| l.held_half())
                .expect("held")
                .x
                + REACH;
            let stood = Case::stood(at);
            let v = |p: Xz| Vec3::new(p[0], 0, p[1]);
            let places: Vec<(Id, Xz)> = stood[2..]
                .iter()
                .map(|s| (s.body, Carry::place_of(v(at[1]), v(at[0]), s.feet)))
                .collect();
            let holds = grips::assign(&self.grips, &self.load, held, body(1), body(0), &places)
                .expect("holds");
            let mut out = [-e, e]
                .map(|p| Some(written(Load::stand_at(self.middle, line, [p, 0]))))
                .to_vec();
            for (n, p) in at.iter().enumerate().skip(2) {
                out.push(holds.iter().find(|h| h.body == body(n)).map(|h| {
                    let k = self.grips[1..].iter().position(|g| g.name == h.grip);
                    let along = self.load.inner_own().get(k.unwrap_or(0)).copied();
                    let d = [p[0] - self.middle[0], p[1] - self.middle[1]];
                    let plus = dot([-line[1], line[0]], d) > 0;
                    let to = [along.unwrap_or(0), if plus { off } else { -off }];
                    written(Load::stand_at(self.middle, line, to))
                }));
            }
            return out;
        };
        let [lo, hi] = self.load.places();
        let end = |p: i64| {
            let mm = (p.abs() + 999) / 1000 * 1000 * p.signum();
            Some(written(Load::stand_at(self.middle, a, [mm, 0])))
        };
        // The front at the + end unless it stands nearer the − end than the back does.
        let mut out = if dot(a, line) < 0 {
            vec![end(hi), end(lo)]
        } else {
            vec![end(lo), end(hi)]
        };
        let long = dot(a, a).isqrt().max(1);
        let d = |p: Xz| [p[0] - self.middle[0], p[1] - self.middle[1]];
        let along: Vec<i64> = at[2..]
            .iter()
            .map(|p| (dot(a, d(*p)) / long) as i64)
            .collect();
        let own: Vec<i64> = self.load.inner.iter().flatten().copied().collect();
        for (n, k) in pair_sides(&own, &along).into_iter().enumerate() {
            out.push(k.map(|k| {
                let plus = dot([-a[1], a[0]], d(at[2 + n])) > 0;
                let to = [own[k], if plus { off } else { -off }];
                written(Load::stand_at(self.middle, a, to))
            }));
        }
        out
    }

    fn named(&self, take: bool, at: &[Xz]) -> Option<(usize, Xz)> {
        let homes = self.homes(take, at);
        [1, 0]
            .into_iter()
            .chain(2..at.len())
            .find_map(|n| homes[n].filter(|h| far(at[n], *h)).map(|h| (n, h)))
    }

    /// Where the mover ends its walk to `to`: on it, 50,000 µm off it in eight directions, or straight out.
    fn ended(&self, walk: usize, to: Xz) -> Xz {
        const S: [Xz; 9] = [
            [0, 0],
            [50_000, 0],
            [-50_000, 0],
            [0, 50_000],
            [0, -50_000],
            [30_000, 40_000],
            [30_000, -40_000],
            [-30_000, 40_000],
            [-30_000, -40_000],
        ];
        let by = S.get(walk).copied().unwrap_or_else(|| {
            let d = [to[0] - self.middle[0], to[1] - self.middle[1]];
            // Its length rounded up, so the walk never ends farther off than 50,000 µm.
            let l = dot(d, d).isqrt() + 1;
            let by = d.map(|v| (i128::from(v) * i128::from(ARRIVES) / l) as i64);
            // On an axis it ends exactly 50,000 µm off.
            match d {
                [x, 0] => [x.signum() * ARRIVES, 0],
                [0, z] => [0, z.signum() * ARRIVES],
                _ => by,
            }
        });
        let at = [to[0] + by[0], to[1] + by[1]];
        assert!(!far(at, to), "{by:?}");
        at
    }

    /// The whole run from `start`: how it ends, and its walks.
    fn run(&self, take: bool, strict: bool, start: &[Xz], walk: usize, rule: Rule) -> End {
        let mut at = start.to_vec();
        let mut said: Vec<(usize, Xz)> = Vec::new();
        loop {
            let no = match self.ask(take, strict, &at) {
                Ok(()) => return End::new(how::ADMITTED, None, said, &at),
                Err(no) => no,
            };
            if !no.grip() {
                return End::new(how::OTHER, Some(no), said, &at);
            }
            let named = match rule {
                Rule::Homes => self.named(take, &at),
                Rule::Words => self.words(take, &at, &no),
            };
            let Some((who, to)) = named else {
                return End::new(how::NOBODY, Some(no), said, &at);
            };
            let here = !far(at[who], to);
            let twice = said.contains(&(who, to));
            said.push((who, to));
            if here || twice || said.len() > 12 {
                let how = if here {
                    how::HERE
                } else if twice {
                    how::TWICE
                } else {
                    how::ENDLESS
                };
                return End::new(how, Some(no), said, &at);
            }
            at[who] = self.ended(walk, to);
        }
    }

    /// The PR's side sweep's own test of a start, its words followed exactly (PR comment 7272146801).
    fn sweep_broke(&self, take: bool, start: &[Xz]) -> bool {
        let mut at = start.to_vec();
        let mut moved = vec![0; at.len()];
        let mut said = 0;
        loop {
            let no = match self.ask(take, !take, &at) {
                Ok(()) => break,
                Err(no) if no.check == Check::Size => return false,
                Err(no) => no,
            };
            let Some((who, to)) = self.words(take, &at, &no) else {
                return true;
            };
            said += 1;
            moved[who] += 1;
            if square(at[who], to).isqrt() <= 1_500 || said > 12 {
                return true;
            }
            at[who] = to;
        }
        moved[0] + moved[1] > 2 || moved[2..].iter().any(|n| *n > 1)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    Homes,
    Words,
}

mod how {
    pub const ADMITTED: &str = "admitted";
    pub const OTHER: &str = "not admitted: another refusal";
    pub const NOBODY: &str = "not admitted: nobody named";
    pub const HERE: &str = "REPEAT: named within 50 mm of where it stands";
    pub const TWICE: &str = "REPEAT: the same member and place named twice";
    pub const ENDLESS: &str = "CYCLE: over 12 walks";
}

struct End {
    how: &'static str,
    no: Option<No>,
    said: Vec<(usize, Xz)>,
    at: Vec<Xz>,
}

impl End {
    fn new(how: &'static str, no: Option<No>, said: Vec<(usize, Xz)>, at: &[Xz]) -> End {
        End {
            how,
            no,
            said,
            at: at.to_vec(),
        }
    }

    fn why(&self) -> String {
        match &self.no {
            Some(n) if self.how != how::ADMITTED => {
                let who = match n.measured {
                    Some(0) => "back",
                    Some(1) => "front",
                    Some(_) => "side",
                    None => "-",
                };
                format!("{}: {:?} {} {who}", self.how, n.check, n.name)
            }
            _ => self.how.to_owned(),
        }
    }
}

/// The design's starts, along and across the load: each end at 20 offsets, each side at 6; for two, 160 more with both
/// ends at or beyond one end.
fn starts(case: &Case, crew: usize) -> Vec<Vec<Xz>> {
    let ends: Vec<Xz> = [-300_000, 0, 50_000, 300_000]
        .into_iter()
        .flat_map(|x| [-450_000, 0, 280_000, 450_000, 1_000_000].map(|z| [x, z]))
        .collect();
    let beside: Vec<Xz> = [-400_000, 0, 400_000]
        .into_iter()
        .flat_map(|x| [0, 500_000].map(|z| [x, z]))
        .collect();
    let l = &case.load;
    let grips: Vec<i64> = l.inner.iter().flatten().copied().collect();
    let off = l.half_width + SIDE_REACH;
    let [back, front] = match case.axis {
        Some(_) => l.places(),
        None => [-(l.half.x + REACH), l.half.x + REACH],
    };
    let side = |n: usize, [x, z]: Xz| {
        let g = if case.axis.is_none() || grips.is_empty() {
            0
        } else {
            grips[n.min(grips.len() - 1)]
        };
        [g + x, if n == 0 { off + z } else { -off - z }]
    };
    let one = [[0, 0]];
    let (first, second) = (
        if crew > 2 { &beside[..] } else { &one[..] },
        if crew > 3 { &beside[..] } else { &one[..] },
    );
    let mut out = Vec::new();
    for b in &ends {
        for f in &ends {
            for s in first {
                for t in second {
                    let all = [
                        [back - b[0], b[1]],
                        [front + f[0], f[1]],
                        side(0, *s),
                        side(1, *t),
                    ];
                    out.push(all[..crew].to_vec());
                }
            }
        }
    }
    if crew == 2 {
        for dx in [-200_000, 40_000, 300_000, 900_000] {
            for dz in [0, 300_000] {
                for f in &ends {
                    let f = [front + f[0], f[1]];
                    out.push(vec![[f[0] + dx, f[1] + dz], f]);
                }
            }
        }
    }
    out.into_iter()
        .map(|s| s.into_iter().map(|p| case.at(p)).collect())
        .collect()
}

#[derive(Default)]
struct Stat {
    starts: u64,
    runs: u64,
    at_once: u64,
    most: usize,
    over: u64,
    most_at: String,
    ends: BTreeMap<(String, String), (u64, u64, String)>,
}

type Pair = (String, &'static str, String, bool, usize, String);

#[derive(Default)]
struct Report {
    stats: BTreeMap<(String, &'static str, &'static str, &'static str, usize), Stat>,
    /// Where one rule ends otherwise than the words': (place, way, load, take, crew, how) → runs and one.
    versus: BTreeMap<Pair, (u64, String)>,
    /// The least a named end's written home is beyond a low load's end, µm, and how it was before it was written.
    clear: BTreeMap<String, (i64, String)>,
    first: Vec<String>,
    broke: BTreeMap<(String, bool, usize), BTreeMap<String, u64>>,
    /// Each start's first answer, as one number, to compare two engines' admissions.
    hash: u64,
}

fn mm(at: &[Xz]) -> String {
    let mut s = String::new();
    for [x, z] in at {
        let _ = write!(
            s,
            "({}.{:03}, {}.{:03}) ",
            x / 1000,
            (x % 1000).abs(),
            z / 1000,
            (z % 1000).abs()
        );
    }
    s
}

fn measure(case: &Case, place: &str, compare: bool, out: &mut Report) {
    let sided = !case.load.inner_own().is_empty();
    for crew in 2..=if sided { 4 } else { 2 } {
        let all = starts(case, crew);
        for take in [true, false] {
            let command = if take { "take" } else { "lift" };
            let mut refused = Vec::new();
            for (n, start) in all.iter().enumerate() {
                for strict in [true, false] {
                    let way = if strict { "engine" } else { "reach only" };
                    let code = match case.ask(take, strict, start) {
                        Ok(()) => 1,
                        Err(no) => {
                            if !strict && no.grip() {
                                refused.push((n, no.clone()));
                            }
                            2 + no.check as u64 * 8 + no.measured.unwrap_or(7) as u64
                        }
                    };
                    out.hash = (out.hash ^ code).wrapping_mul(0x0100_0000_01b3);
                    let mut ended: Vec<[End; 2]> = Vec::new();
                    for walk in 0..10 {
                        ended.push(
                            [Rule::Homes, Rule::Words]
                                .map(|rule| case.run(take, strict, start, walk, rule)),
                        );
                    }
                    for (r, rule) in ["homes", "words"].into_iter().enumerate() {
                        let st = out
                            .stats
                            .entry((place.to_owned(), way, rule, command, crew))
                            .or_default();
                        st.starts += 1;
                        for (walk, e) in ended.iter().enumerate() {
                            let e = &e[r];
                            st.runs += 1;
                            let walks = e.said.len();
                            let one = || {
                                format!(
                                    "walk {walk} from {}named {:?}, ending {}{}",
                                    mm(start),
                                    e.said,
                                    mm(&e.at),
                                    e.no.as_ref().map_or("", |n| &n.detail)
                                )
                            };
                            if walk == 0 && walks == 0 && e.how == how::ADMITTED {
                                st.at_once += 1;
                            }
                            if walks > crew + 1 {
                                st.over += 1;
                            }
                            if walks > st.most {
                                st.most = walks;
                                st.most_at = format!("{}: {}", case.file, one());
                            }
                            if e.how != how::ADMITTED {
                                let key = (case.file.clone(), e.why());
                                let x = st.ends.entry(key).or_insert_with(|| (0, 0, one()));
                                x.0 += 1;
                                x.1 += u64::from(walk == 0);
                            }
                        }
                    }
                    for (walk, [h, w]) in ended.iter().enumerate() {
                        let rank = |e: &End| u8::from(e.how != how::ADMITTED);
                        let bad =
                            |e: &End| e.how.starts_with("REPEAT") || e.how.starts_with("CYCLE");
                        let how = if rank(h) > rank(w) {
                            format!("WORSE: words admitted, homes {}", h.how)
                        } else if rank(h) < rank(w) {
                            format!("better: homes admitted, words {}", w.how)
                        } else if bad(h) && !bad(w) {
                            format!("WORSE: homes {}, words {}", h.how, w.how)
                        } else if rank(h) == 0 && h.said.len() > w.said.len() {
                            "more walks than the words".to_owned()
                        } else {
                            continue;
                        };
                        let key = (place.to_owned(), way, case.file.clone(), take, crew, how);
                        out.versus
                            .entry(key)
                            .or_insert_with(|| {
                                let one = format!(
                                    "walk {walk} from {}homes {:?}, words {:?}",
                                    mm(start),
                                    h.said,
                                    w.said
                                );
                                (0, one)
                            })
                            .0 += 1;
                    }
                }
                // A low load's end places, as written and before.
                if let Some(a) = case.axis
                    && 2 * case.load.rest <= sim::ground::BODY_LOW * 1000
                {
                    let homes = case.homes(take, start);
                    for h in homes[..2].iter().flatten() {
                        let d = [h[0] - case.middle[0], h[1] - case.middle[1]];
                        let along = (dot(a, d).abs() / dot(a, a).isqrt()) as i64;
                        let clear = along - case.load.half_length;
                        let key = place.to_owned();
                        let least = out.clear.entry(key).or_insert((i64::MAX, String::new()));
                        if clear < least.0 {
                            *least = (clear, format!("{} at {h:?}", case.file));
                        }
                    }
                    for p in case.load.places() {
                        assert!(p.abs() - case.load.half_length >= END_CLEAR);
                    }
                }
                if compare && crew > 2 && case.sweep_broke(take, start) {
                    let got = out
                        .broke
                        .entry((case.file.clone(), take, crew))
                        .or_default();
                    *got.entry("starts".to_owned()).or_default() += 1;
                    for walk in 0..10 {
                        let e = case.run(take, !take, start, walk, Rule::Homes);
                        let mut how = e.why();
                        if e.said.len() > crew + 1 {
                            how += ", over crew + 1";
                        }
                        *got.entry(how).or_default() += 1;
                    }
                }
            }
            if compare {
                // 25 of the refused starts of each load, command and crew, by a fixed seed.
                let mut seed = 5580_u64 + out.first.len() as u64;
                for _ in 0..25.min(refused.len()) {
                    seed = seed
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                    let k = (seed >> 33) as usize % refused.len();
                    let (n, no) = refused.swap_remove(k);
                    let (who, to) = case
                        .named(take, &all[n])
                        .map_or((-1, None), |(w, t)| (w as i64, Some(t)));
                    let to = to.map_or("null".to_owned(), |t| format!("{t:?}"));
                    let dist = no.mm.map_or("null".to_owned(), |m| m.to_string());
                    out.first.push(format!(
                        "{{\"file\":\"{}\",\"take\":{take},\"at\":{:?},\"who\":{who},\"to\":{to},\"check\":\"{:?}\",\
                         \"measured\":{},\"mm\":{dist}}}",
                        case.file,
                        all[n],
                        no.check,
                        no.measured.map_or(-1, |m| m as i64),
                    ));
                }
            }
        }
    }
}

/// r14's positions: whom each refusal of the front's takes names, by the words and by the homes.
fn r14(case: &Case) {
    for (rule, name) in [(Rule::Words, "words"), (Rule::Homes, "homes")] {
        let mut at = vec![[-1_911_500, 0], [1_961_500, 30_000]];
        for ask in 1..=5 {
            match case.ask(true, true, &at) {
                Ok(()) => {
                    println!("R14 {name}: take {ask} admitted from {}", mm(&at));
                    break;
                }
                Err(no) => {
                    let named = match rule {
                        Rule::Homes => case.named(true, &at),
                        Rule::Words => case.words(true, &at, &no),
                    };
                    println!(
                        "R14 {name}: take {ask}, asked by the front, from {}measured {:?} at {:?} mm; named {named:?}",
                        mm(&at),
                        no.measured,
                        no.mm
                    );
                    let Some((who, to)) = named else { break };
                    at[who] = to;
                }
            }
        }
    }
}

#[test]
#[ignore = "a measurement (#5580, step 0): minutes on a release build"]
fn every_holder_has_one_home() {
    let words = std::env::var("RULE").unwrap_or_else(|_| "branch".into());
    let all = entries();
    let named = all
        .iter()
        .map(|(p, e)| (p.display().to_string(), e.clone()))
        .collect();
    let library = json::Value::Obj(named);
    let structure = Structure::from_entries(&library);
    assert!(structure.is_crew(CREW), "the crew's kind");
    let loads: Vec<_> = all.iter().filter(|(_, e)| Load::of(e).is_ok()).collect();
    assert_eq!(loads.len(), 16, "the library's loads");
    // Along x about the origin, as the design's starts are, then four more headings, two about another middle.
    let lying = [
        ("along x", 0, [0, 0]),
        ("90°", 90_000, [0, 0]),
        ("180°", 180_000, [0, 0]),
        ("37°", 37_000, [0, 0]),
        ("211°, off the origin", 211_000, [3_000_250, -7_000_750]),
        ("323°, off the origin", 323_000, [-12_345_678, 9_876_543]),
    ];
    let reports: Vec<(String, bool, Report)> = std::thread::scope(|s| {
        let spawned: Vec<_> = loads
            .iter()
            .map(|(p, e)| {
                let (structure, library) = (&structure, &library);
                s.spawn(move || {
                    let mut out = Vec::new();
                    for (name, yaw, middle) in lying {
                        let case = Case::new(p, e, library, yaw, middle, false).expect("a load");
                        if yaw == 0 && case.file == "rack_beam" {
                            r14(&case);
                        }
                        let mut r = Report::default();
                        measure(&case, name, yaw == 0, &mut r);
                        out.push((
                            case.file.clone(),
                            structure
                                .is_part(e.get("kind").and_then(json::Value::str).expect("a kind")),
                            r,
                        ));
                    }
                    if Load::of(e).is_ok_and(|l| l.long.y != 0) {
                        for (name, yaw) in [("stands", 0), ("stands, 37°", 37_000)] {
                            let case = Case::new(p, e, library, yaw, [0, 0], true).expect("a load");
                            let mut r = Report::default();
                            measure(&case, name, false, &mut r);
                            out.push((case.file.clone(), false, r));
                        }
                    }
                    out
                })
            })
            .collect();
        spawned
            .into_iter()
            .flat_map(|h| h.join().expect("a load's measure"))
            .collect()
    });
    let mut total = Report::default();
    let mut parts = BTreeMap::new();
    for (file, part, r) in reports {
        *parts.entry(file).or_insert(false) |= part;
        for (k, v) in r.stats {
            let t = total.stats.entry(k).or_default();
            t.starts += v.starts;
            t.runs += v.runs;
            t.at_once += v.at_once;
            t.over += v.over;
            if v.most > t.most {
                t.most = v.most;
                t.most_at = v.most_at;
            }
            t.ends.extend(v.ends);
        }
        total.versus.extend(r.versus);
        for (k, v) in r.clear {
            let t = total.clear.entry(k).or_insert((i64::MAX, String::new()));
            if v.0 < t.0 {
                *t = v;
            }
        }
        total.first.extend(r.first);
        total.broke.extend(r.broke);
        total.hash = (total.hash ^ r.hash).wrapping_mul(0x0100_0000_01b3);
    }
    println!("PARTS {parts:?}");
    println!("ADMISSION-HASH {:016x}", total.hash);
    for ((place, way, rule, command, crew), s) in &total.stats {
        let rule = if *rule == "words" { &words } else { *rule };
        println!(
            "STATS | {place} | {way} | {rule} | {command} | {crew} | starts {} | runs {} | at once {} | most {} | over \
             crew + 1 {} | {}",
            s.starts, s.runs, s.at_once, s.most, s.over, s.most_at
        );
        for ((file, how), (n, exact, one)) in &s.ends {
            println!(
                "END | {place} | {way} | {rule} | {command} | {crew} | {file} | {how} | {n} (exact {exact}) | {one}"
            );
        }
    }
    for ((place, way, file, take, crew, how), (n, one)) in &total.versus {
        println!(
            "VERSUS {words} | {place} | {way} | {file} | take {take} | {crew} | {how} | {n} | {one}"
        );
    }
    for (place, (least, one)) in &total.clear {
        println!("CLEAR | {place} | {least} µm | {one}");
    }
    for (k, v) in &total.broke {
        println!("BROKE {words} | {k:?} | {v:?}");
    }
    println!("FIRST {} refusals to compare", total.first.len());
    if let Ok(p) = std::env::var("HOMES_OUT") {
        std::fs::write(p, total.first.join("\n")).expect("written");
    }
}

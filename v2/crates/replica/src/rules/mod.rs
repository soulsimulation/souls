//! Form rules (Engine v2 R2, #2685): whether a form of a kind can be done now, decided from plain data by one
//! function, [`decide`], that the world, the agent's client and a page all run, natively or in WASM. A form is the
//! data description of an act: what it needs, its steps and its effects (`souls-entry/1`, the Soul Actions entry
//! format). The cases are the specification: the Soul Actions folder `packages/form-rules/cases` and this crate's
//! `cases/` (`souls-form-cases/1`), read by `tests/rules.rs`; adding a case changes no code.
//!
//! **The closed list of needs** ([`NEEDS`]), shared with Soul Actions SA-F2 (#2843):
//!
//! | need | meets when | unmet reason |
//! |---|---|---|
//! | `state` | a field (or a `field` argument) `is` / is `not` a value (or a `value` argument), or lies in `at_least`..`at_most` (a `timed` field at `state.now_us`); with `of`, a field of the thing an argument names; with `link`, of the place this thing is linked to | `field_differs`, `not_linked` |
//! | `slot_free` | a slot (of this thing, or `{node, slot}` of another) has fewer occupants than its `most`, or is the one the actor sits or lies in, held in the posture the form asks (the body's `posture`, else the slot's) | `slot_taken` |
//! | `within_reach` | a point is within the reach of the move the form's step makes there, as squares in `i128`; a thing the form walks to first is reached when it is in the actor's place | `out_of_reach` |
//! | `hand` | the actor has a free hand (`free: true`), every hand empty (`empty: true`) or a hand holding a kind (`holds`) | `no_free_hand`, `hand_not_empty`, `not_holding_kind` |
//! | `held_by_actor` | this thing (or the `thing` argument) is in one of the actor's hands | `not_held` |
//! | `not_in_hand` | this thing is in no one's hand | `in_hand` |
//! | `moves` | the `thing` argument's kind moves `by` carry (that many free hands) or push (one Soul) | `motion_unsaid`, `moves_by`, `needs_souls`, `no_free_hand` |
//! | `linked` / `unlinked` | this thing has some / no link of that type (with `end: "actor"`: the actor is / is not an end) | `not_linked`, `already_linked` |
//! | `most_per` | the actor is an end on fewer than the link's `most_per` things of this kind under one parent | `already_linked` |
//! | `room` | every amount the form's `transfer` effects move has room where it lands | `no_room` |
//! | `enough` | every amount the form's `transfer` effects ask is there to give | `not_enough` |
//! | `sum` | int `fields` of this kind add up within `at_least`..`at_most` (with `after_moves`, as the transfers leave them) | `field_differs` |
//! | `any` | at least one of `fields` is `not` the value | `field_differs` |
//!
//! A refused need that names its words (`says`, a key of the entry's text table) returns them with its refusal, but
//! never with `bad_input`. A `field` or `value` argument must be one of its `takes` choices (`not_a_choice`), and so
//! must a `slot` argument that lists them (`of`: a role's own places, #7036), which is chosen among them when left out.
//! Malformed data is `no` with reason `bad_input` and `detail.what`: the function never panics on any input.
//!
//! **A verdict** is `yes`; `no` with `reason`, the need's index, `detail` and one `fix` taken only from data (or
//! `null`); or `unknown`, with the need's index and the `node` and `field`, `link` or `slot` the asker cannot read.
//! A definite `no` from any need wins over `unknown`. Every verdict carries `read`, the `[address, value]` pairs it
//! read: `<node>/field/<n>`, `<node>/link/<n>`, `<node>/slot/<name>`, `<body>/hand/<name>`, `<body>/effector_mm`,
//! `move/<name>/reach_mm`.
//!
//! **Unknown** has exactly two causes, and only these: the field or link is outside the asker's audience
//! (`asker.sees`), or the node is one the asker's copy holds at an index level only (`"held": "index"` on the node,
//! E1): then the unknown carries `"held": "index"` too. Unknown never blocks a send (R8). A `within_reach` of another
//! thing's point (`of: {arg}`) reads that thing's pose as `field: "at_mm"`: unknown when the input gives none, as for
//! anyone, server included.
//!
//! Whole numbers only (`i128`), no float is ever worked with, and the only list an asker states (a body's hands) is
//! capped at [`MAX_HANDS`]; every other loop runs over lists the kind declares.

pub mod json;
mod select;

use json::Value;

/// The closed list of needs.
pub const NEEDS: [&str; 14] = [
    "state",
    "slot_free",
    "within_reach",
    "hand",
    "held_by_actor",
    "not_in_hand",
    "linked",
    "unlinked",
    "most_per",
    "room",
    "enough",
    "sum",
    "any",
    "moves",
];

/// The closed list of reasons a verdict of `no` names (`link_full` comes from working out effects, not a need).
pub const REASONS: [&str; 18] = [
    "field_differs",
    "slot_taken",
    "out_of_reach",
    "no_free_hand",
    "hand_not_empty",
    "not_holding_kind",
    "not_held",
    "in_hand",
    "not_linked",
    "already_linked",
    "no_room",
    "not_enough",
    "link_full",
    "moves_by",
    "motion_unsaid",
    "needs_souls",
    "none_selected",
    "bad_input",
];

/// The most hands a body may state.
pub const MAX_HANDS: usize = 8;

const SAFE: i128 = (1 << 53) - 1;
const I64_MIN: i128 = i64::MIN as i128;
const I64_MAX: i128 = i64::MAX as i128;
const MICROS: i128 = 1_000_000;

type Obj = Vec<(String, Value)>;

fn has<'a>(o: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    o.and_then(|o| o.get(k))
}

fn sorted(o: Option<&Value>) -> Vec<&str> {
    let mut keys: Vec<&str> = o
        .and_then(Value::obj)
        .map(|e| e.iter().map(|(k, _)| k.as_str()).collect())
        .unwrap_or_default();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// A whole number that JavaScript holds exactly (a safe integer).
fn whole(v: Option<&Value>) -> Option<i128> {
    match v {
        Some(Value::Int(n)) if (-SAFE..=SAFE).contains(n) => Some(*n),
        _ => None,
    }
}

/// Any whole number.
fn int(v: Option<&Value>) -> Option<i128> {
    match v {
        Some(Value::Int(n)) => Some(*n),
        _ => None,
    }
}

fn effects_of(form: &Value) -> &[Value] {
    form.get("effects").and_then(Value::arr).unwrap_or(&[])
}

/// The link a form's `who` names, when it names one (`{"link": "speaker"}`).
fn who_link(form: &Value) -> Option<&str> {
    form.get("who")
        .filter(|w| w.obj().is_some())
        .and_then(|w| w.get("link"))
        .and_then(Value::str)
}

/// Whether a later effect of `f` links again the link its effect `k` unlinks (a turn passed on, a floor taken over), so
/// the unlink leaves nothing free (#8183); `from`: only a link from that end (the actor put back on it).
fn relinks(f: &Value, k: usize, from: Option<&str>) -> bool {
    let effects = effects_of(f);
    let ty = effects
        .get(k)
        .and_then(|e| e.get("link"))
        .and_then(Value::str);
    effects.iter().skip(k + 1).any(|e| {
        e.get("change").and_then(Value::str) == Some("link")
            && e.get("link").and_then(Value::str) == ty
            && (from.is_none() || e.get("from").and_then(Value::str) == from)
    })
}

/// Whether `f` takes the actor off link `role`, the one the asked act's own `who` names (#8183).
fn loses_role(f: &Value, role: Option<&str>) -> bool {
    role.is_some()
        && effects_of(f).iter().enumerate().any(|(k, e)| {
            e.get("change").and_then(Value::str) == Some("unlink")
                && e.get("link").and_then(Value::str) == role
                && matches!(e.get("from").and_then(Value::str), Some("actor" | "all"))
                && !relinks(f, k, Some("actor"))
        })
}

/// Whether `f` does all that `asked` would do, whatever its events are called: after it that act is not needed (#8294).
fn does_all(f: &Value, asked: &Value) -> bool {
    let same = |a: &Value, b: &Value| {
        let (Some(x), Some(y)) = (a.obj(), b.obj()) else {
            return false;
        };
        x.iter()
            .chain(y)
            .all(|(k, _)| k == "event" || a.get(k) == b.get(k))
    };
    let all = effects_of(asked);
    !all.is_empty() && all.iter().all(|a| effects_of(f).iter().any(|b| same(a, b)))
}

/// JavaScript's `===` on JSON values: objects and arrays are never equal to one another.
fn strict_eq(a: &Value, b: &Value) -> bool {
    !matches!(a, Value::Arr(_) | Value::Obj(_)) && a == b
}

/// `===` where either side may be missing (`undefined`).
fn js_eq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => strict_eq(a, b),
        _ => false,
    }
}

/// A flag is stored as 0 or 1; an entry may still write `true` or `false`.
fn flag(def: Option<&Value>, v: Option<&Value>) -> Option<Value> {
    let is_bool = has(def, "type").and_then(Value::str) == Some("bool");
    match v {
        Some(Value::Bool(b)) if is_bool => Some(Value::Int(i128::from(*b))),
        other => other.cloned(),
    }
}

/// Up to how many of a thing's own changes [`changes_of`] follows.
const CHANGES_MOST: usize = 32;
/// How a `state` need compares its field.
const COMPARES: [&str; 4] = ["is", "not", "at_least", "at_most"];

/// When the world itself next changes `field` of node `this` (#8184), from the entry's data alone: its pending timers
/// of forms the world starts (`who: world`, `starts: timer`), the timers those set in turn, and the end of a ride's trip
/// under way (`trip_ends_us`), which sets each flag or whole number the ride's `start` form sets back to its default
/// (sim `courses::rides::trip_ends`). Every field of the thing is carried along, and each form's needs are read at its
/// due time (a `timed` field by its formula): one that fails then changes nothing and its timer is spent, as in the
/// world. A need on anything else (a link, another thing, a field not everyone sees), a step, or an effect other than a
/// set or a timer is not known, and nothing is said past it. Says what changes it (`form`, or `trip_end`), what it sets
/// the field `to` and in how many whole seconds from `now_us` (`in_s`, rounded up), and `met_in_s` when `meets` first
/// holds along the way. When it never does but would if every other field were as its forms want, `stops`: the first
/// form whose turn it was (its needs on this field held) that another field refuses, with that field, what it will be
/// then and what was wanted. `None` when there is none of these.
fn changes_of(
    entry: &Value,
    this: &Value,
    field: &str,
    value: Option<&Value>,
    meets: &dyn Fn(Option<&Value>) -> bool,
    now_us: Option<&Value>,
) -> Option<Value> {
    let now = int(now_us)?;
    let def = has(entry.get("state"), field)?;
    if def.get("type").and_then(Value::str) == Some("timed") {
        return None;
    }
    let mut pending: Vec<Due> = Vec::new();
    for t in this.get("timers").and_then(Value::arr).unwrap_or(&[]) {
        if let (Some(form), Some(at)) = (t.get("form").and_then(Value::str), int(t.get("due_us"))) {
            pending.push((at, Some(form.to_owned())));
        }
    }
    let ends: Vec<(&str, &Value)> = has(entry.get("ride"), "start")
        .and_then(Value::str)
        .and_then(|start| has(entry.get("forms"), start))
        .map_or(&[][..], effects_of)
        .iter()
        .filter(|e| e.get("change").and_then(Value::str) == Some("set"))
        .filter_map(|e| {
            let name = e.get("field")?.str()?;
            let to = has(entry.get("state"), name)?.get("default")?;
            (matches!(to, Value::Bool(_)) || whole(Some(to)).is_some()).then_some((name, to))
        })
        .collect();
    if !ends.is_empty()
        && let Some(at) = int(this.get("trip_ends_us"))
    {
        pending.push((at, None));
    }
    let c = Changing {
        entry,
        this,
        field,
        def,
        now,
        ends,
    };
    let held = Held::from([(field.to_owned(), value.cloned())]);
    let (first, met, stops) = c.follow(held.clone(), pending.clone(), meets, false);
    let mut out = first.unwrap_or_default();
    if let Some(met) = met {
        out.push(("met_in_s".into(), met));
    } else if let Some(stops) = stops
        && c.follow(held, pending, meets, true).1.is_some()
    {
        out.push(("stops".into(), Value::Obj(stops)));
    }
    (!out.is_empty()).then_some(Value::Obj(out))
}

/// A change to come: when, and the form whose timer it is (`None`: the end of a ride's trip).
type Due = (i128, Option<String>);
/// The fields changed along the way, by name; the rest are as the node holds them.
type Held = std::collections::BTreeMap<String, Option<Value>>;

/// What [`changes_of`] follows.
struct Changing<'a> {
    entry: &'a Value,
    this: &'a Value,
    field: &'a str,
    def: &'a Value,
    now: i128,
    /// What a trip's end sets back.
    ends: Vec<(&'a str, &'a Value)>,
}

impl Changing<'_> {
    fn stored(&self, held: &Held, name: &str) -> Option<Value> {
        match held.get(name) {
            Some(v) => v.clone(),
            None => has(self.this.get("fields"), name)
                .or_else(|| has(self.entry.get("state"), name)?.get("default"))
                .cloned(),
        }
    }

    fn in_s(&self, at: i128) -> Value {
        let left = at - self.now;
        Value::Int(if left <= 0 {
            0
        } else {
            (left + MICROS - 1) / MICROS
        })
    }

    /// Whether need `m` holds at `at`, with the field it reads and what that is then; `None`, not known, for a need
    /// that is not a plain one on a field of this thing everyone sees.
    fn holds<'m>(
        &self,
        held: &Held,
        m: &'m Value,
        at: i128,
    ) -> Option<(bool, &'m str, Option<Value>)> {
        if m.get("need").and_then(Value::str) != Some("state")
            || m.get("of").is_some()
            || m.get("link").is_some()
            || COMPARES
                .iter()
                .any(|k| matches!(m.get(k), Some(Value::Arr(_) | Value::Obj(_))))
        {
            return None;
        }
        let name = m.get("field")?.str()?;
        let d = has(self.entry.get("state"), name)?;
        let nobody = Value::Arr(Vec::new());
        if !sees_audience(Some(&nobody), audience_of(Some(self.entry), name, Some(d))) {
            return None;
        }
        let mut v = self.stored(held, name);
        if d.get("type").and_then(Value::str) == Some("timed") {
            v = Some(Value::Int(
                value_at(Some(d), v.as_ref(), Some(&Value::Int(at))).ok()?,
            ));
        }
        let eq = |k| {
            js_eq(
                flag(Some(d), v.as_ref()).as_ref(),
                flag(Some(d), m.get(k)).as_ref(),
            )
        };
        let bound = |k, ge: bool| match (int(v.as_ref()), int(m.get(k))) {
            (Some(x), Some(b)) => (ge && x >= b) || (!ge && x <= b),
            _ => false,
        };
        let ok = (m.get("is").is_none() || eq("is"))
            && (m.get("not").is_none() || !eq("not"))
            && (m.get("at_least").is_none() || bound("at_least", true))
            && (m.get("at_most").is_none() || bound("at_most", false));
        Some((ok, name, v))
    }

    /// What form `f` leaves the fields and the timers at `at`; `None` when an effect of it is not known.
    fn after(&self, held: &Held, queue: &[Due], f: &Value, at: i128) -> Option<(Held, Vec<Due>)> {
        let (mut fields, mut next) = (held.clone(), queue.to_vec());
        for e in effects_of(f) {
            let change = e.get("change").and_then(Value::str);
            if change == Some("timer") {
                let (form, after) = (e.get("form")?.str()?, whole(e.get("after_us"))?);
                let keep = matches!(e.get("keep_pending"), Some(Value::Bool(true)));
                if keep && next.iter().any(|q| q.1.as_deref() == Some(form)) {
                    continue;
                }
                next.retain(|q| q.1.as_deref() != Some(form));
                next.push((at + after, Some(form.to_owned())));
                continue;
            }
            if change != Some("set") {
                return None;
            }
            let name = e.get("field")?.str()?;
            let d = has(self.entry.get("state"), name)?;
            let v = self.stored(&fields, name);
            let to = if d.get("type").and_then(Value::str) == Some("timed") {
                let was = value_at(Some(d), v.as_ref(), Some(&Value::Int(at))).ok()?;
                let value = match e.get("to") {
                    None => was,
                    to => whole(to)?,
                };
                Value::object([
                    ("value", Value::Int(value)),
                    ("per_s", Value::Int(whole(e.get("rate"))?)),
                    ("set_us", Value::Int(at)),
                ])
            } else if let Some(by) = e.get("by") {
                let to = whole(v.as_ref())? + whole(Some(by))?;
                let min = match d.get("min") {
                    None | Some(Value::Null) => 0,
                    m => whole(m)?,
                };
                if to < min || whole(d.get("max")).is_some_and(|m| to > m) {
                    return None;
                }
                Value::Int(to)
            } else {
                match e.get("to")? {
                    Value::Null | Value::Arr(_) | Value::Obj(_) => return None,
                    to => to.clone(),
                }
            };
            fields.insert(name.to_owned(), Some(to));
        }
        Some((fields, next))
    }

    /// Follows the changes: the first one, when the need is met, and the form that stops it. With `kept`, as if every
    /// need on another field held.
    fn follow(
        &self,
        mut held: Held,
        mut queue: Vec<Due>,
        meets: &dyn Fn(Option<&Value>) -> bool,
        kept: bool,
    ) -> (Option<Obj>, Option<Value>, Option<Obj>) {
        let (mut first, mut stops): (Option<Obj>, Option<Obj>) = (None, None);
        for _ in 0..CHANGES_MOST {
            if queue.is_empty() {
                break;
            }
            // As the world fires them: by due time, those due at once in the order the thing holds them.
            queue.sort_by_key(|q| q.0);
            let (at, form) = queue.remove(0);
            let was = self.stored(&held, self.field);
            if let Some(name) = &form {
                let Some(f) = has(self.entry.get("forms"), name).filter(|f| {
                    f.get("who").and_then(Value::str) == Some("world")
                        && f.get("starts").and_then(Value::str) == Some("timer")
                }) else {
                    break;
                };
                let needs = f.get("needs").and_then(Value::arr).unwrap_or(&[]);
                let mut unsure = false;
                let mut failed = Vec::new();
                for m in needs {
                    match self.holds(&held, m, at) {
                        None => unsure = true,
                        Some((ok, on, found)) => {
                            if !ok && (!kept || on == self.field) {
                                failed.push((m, on, found));
                            }
                        }
                    }
                }
                if let Some((m, on, found)) = failed.first() {
                    let sets = effects_of(f).iter().any(|e| {
                        e.get("change").and_then(Value::str) == Some("set")
                            && e.get("field").and_then(Value::str) == Some(self.field)
                    });
                    if !unsure && sets && failed.iter().all(|x| x.1 != self.field) {
                        let wanted = COMPARES
                            .iter()
                            .filter_map(|k| Some(((*k).to_owned(), m.get(k)?.clone())))
                            .collect();
                        stops.get_or_insert_with(|| {
                            vec![
                                ("form".into(), Value::s(name)),
                                ("in_s".into(), self.in_s(at)),
                                ("field".into(), Value::s(on)),
                                ("found".into(), found.clone().unwrap_or(Value::Null)),
                                ("wanted".into(), Value::Obj(wanted)),
                            ]
                        });
                    }
                    continue;
                }
                let steps = f
                    .get("steps")
                    .and_then(Value::arr)
                    .is_some_and(|s| !s.is_empty());
                if unsure || steps {
                    break;
                }
                let Some(left) = self.after(&held, &queue, f, at) else {
                    break;
                };
                (held, queue) = left;
            } else {
                for (name, to) in &self.ends {
                    held.insert((*name).to_owned(), Some((*to).clone()));
                }
            }
            let to = self.stored(&held, self.field);
            let flat = |v: &Option<Value>| flag(Some(self.def), v.as_ref());
            if js_eq(flat(&to).as_ref(), flat(&was).as_ref()) {
                continue;
            }
            first.get_or_insert_with(|| {
                vec![
                    match &form {
                        None => ("trip_end".into(), Value::Bool(true)),
                        Some(name) => ("form".into(), Value::s(name)),
                    },
                    ("to".into(), to.clone().unwrap_or(Value::Null)),
                    ("in_s".into(), self.in_s(at)),
                ]
            });
            if meets(to.as_ref()) {
                return (first, Some(self.in_s(at)), None);
            }
        }
        (first, None, stops)
    }
}

/// How JavaScript writes a value into a template string, for addresses.
fn js_text(v: Option<&Value>) -> String {
    match v {
        None => "undefined".to_owned(),
        Some(Value::Str(s)) => s.clone(),
        Some(Value::Arr(_) | Value::Obj(_)) => "[object]".to_owned(),
        Some(v) => v.to_json(),
    }
}

fn resolve(r: Option<&Value>, args: Option<&Value>) -> Option<String> {
    match r {
        Some(Value::Str(s)) => Some(s.clone()),
        Some(o @ Value::Obj(_)) => {
            let name = o.get("arg")?;
            has(args, &js_text(Some(name)))
                .and_then(Value::str)
                .map(str::to_owned)
        }
        _ => None,
    }
}

/// Whether an asker whose `sees` is `sees` belongs to `audience`.
pub fn sees_audience(sees: Option<&Value>, audience: Option<&Value>) -> bool {
    if sees.and_then(Value::str) == Some("all") {
        return true;
    }
    let list: &[Value] = sees.and_then(Value::arr).unwrap_or(&[]);
    let holds = |s: &str| list.iter().any(|v| v.str() == Some(s));
    match audience {
        Some(Value::Str(s)) => holds(s),
        Some(a @ Value::Obj(_)) => match a.get("rule").and_then(Value::str) {
            Some("everyone") => true,
            Some("linked") => holds(&format!("linked:{}", js_text(a.get("link")))),
            Some(rule) => holds(rule),
            None => holds("undefined"),
        },
        _ => false,
    }
}

/// Who may see a state field: the container's audience when the kind is closed and names the field, else its own.
fn audience_of<'a>(
    entry: Option<&'a Value>,
    field: &str,
    def: Option<&'a Value>,
) -> Option<&'a Value> {
    let closed = has(entry, "closed");
    let named = has(closed, "fields")
        .and_then(Value::arr)
        .is_some_and(|f| f.iter().any(|v| v.str() == Some(field)));
    if named {
        has(closed, "audience")
    } else {
        has(def, "audience")
    }
}

/// Whether the asker's copy holds this node at an index level only (E1).
fn index_only(node: Option<&Value>) -> bool {
    has(node, "held").and_then(Value::str) == Some("index")
}

/// How a form stands as a fix by what it would undo of the refused act's needs ([`Rules::standing`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Standing {
    Clean,
    Last,
    Never,
}

enum Outcome {
    Ok,
    No(Value),
    Unknown(Value),
}

/// The value of a timed field (`{value, per_s, set_us}`) at `now_us`: the whole units accrued since it was set
/// (rate x elapsed / 1,000,000, truncated toward zero) added to its value, held within `min` and `max`. Shared with
/// SA-F5a; an error names what is wrong.
pub fn value_at(
    def: Option<&Value>,
    stored: Option<&Value>,
    now_us: Option<&Value>,
) -> Result<i128, &'static str> {
    let Some(s @ Value::Obj(_)) = stored else {
        return Err("not_timed");
    };
    let in_i64 = |v: Option<&Value>| -> Result<Option<i128>, &'static str> {
        match int(v) {
            None => Ok(None),
            Some(n) if (I64_MIN..=I64_MAX).contains(&n) => Ok(Some(n)),
            Some(_) => Err("beyond_i64"),
        }
    };
    let three = [s.get("value"), s.get("per_s"), s.get("set_us")].map(in_i64);
    let now = in_i64(now_us);
    let bound = |k| has(def, k).map(|b| in_i64(Some(b)));
    let (lo, hi) = (bound("min"), bound("max"));
    // The order of the checks is SA-F5a's: a missing number, then no time, then a bound that is not whole, then range.
    if three.iter().any(|t| matches!(t, Ok(None))) {
        return Err("not_whole_number");
    }
    if matches!(now, Ok(None)) {
        return Err("no_time");
    }
    if [lo, hi].iter().any(|b| matches!(b, Some(Ok(None)))) {
        return Err("not_whole_number");
    }
    let all = three.iter().chain([&now]).chain(lo.iter()).chain(hi.iter());
    if all.clone().any(Result::is_err) {
        return Err("beyond_i64");
    }
    let get = |t: &Result<Option<i128>, &str>| t.ok().flatten().unwrap_or(0);
    let (v0, rate, set, at) = (get(&three[0]), get(&three[1]), get(&three[2]), get(&now));
    let lo = lo.and_then(|b| b.ok().flatten());
    let hi = hi.and_then(|b| b.ok().flatten());
    if at < set {
        return Err("time_before_set");
    }
    if let (Some(l), Some(h)) = (lo, hi)
        && l > h
    {
        return Err("bounds_crossed");
    }
    let clamp = |v: i128| match (lo, hi) {
        (Some(l), _) if v < l => l,
        (_, Some(h)) if v > h => h,
        _ => v,
    };
    let v0 = clamp(v0);
    let value = match rate.checked_mul(at - set) {
        Some(p) => clamp(v0 + p / MICROS),
        // Beyond i128 only when both are near the ends of i64: far beyond i64 once divided, so a bound holds it.
        None if rate > 0 => hi.ok_or("beyond_i64")?,
        None => lo.ok_or("beyond_i64")?,
    };
    if (I64_MIN..=I64_MAX).contains(&value) {
        Ok(value)
    } else {
        Err("beyond_i64")
    }
}

/// A source unit, the finer unit of the same quantity it may land in, and how many of that make one of it (#7264): a
/// transfer of grams lands in a field of milligrams. One table for the rules and the engine (`sim::forms::amounts`).
pub const FINER: &[(&str, &str, i64)] = &[("g", "mg", 1000)];

/// How many of unit `into` make one of unit `from`: 1 for one unit (or none on both), a whole number into a finer
/// unit of the same quantity ([`FINER`]), else `None`.
pub fn unit_scale(from: Option<&str>, into: Option<&str>) -> Option<i64> {
    if from == into {
        return Some(1);
    }
    FINER
        .iter()
        .find(|(f, i, _)| Some(*f) == from && Some(*i) == into)
        .map(|(_, _, n)| *n)
}

/// What a `transfer` effect moves (SA-F2b): the field it leaves and the one it lands in, both ends, what each has,
/// the target's room, the amount moved and the amount asked. `moved`, `asked` and `room` are in the source's unit
/// (the room rounded down), `held` in the target's; the target gains `moved x scale` (#7264).
struct Measure<'a> {
    field: String,
    into_field: String,
    from: String,
    into: String,
    from_def: &'a Value,
    into_def: &'a Value,
    there: i128,
    held: i128,
    room: Option<i128>,
    moved: i128,
    asked: i128,
    scale: i128,
}

/// The source is an `int` field; the target an `int` field or a `timed` one (#7264), read at `now_us`.
fn measure<'a>(
    kinds: &'a Value,
    nodes: Option<&'a Value>,
    this: &str,
    args: Option<&Value>,
    e: &Value,
    now_us: Option<&Value>,
) -> Result<Measure<'a>, (&'static str, Obj)> {
    let end = |r: Option<&Value>| {
        if r.and_then(Value::str) == Some("this") {
            Some(this.to_owned())
        } else {
            resolve(r, args)
        }
    };
    let (from, into) = (end(e.get("from")), end(e.get("into")));
    let field = e.get("field").and_then(Value::str).unwrap_or("").to_owned();
    let into_field = e
        .get("into_field")
        .and_then(Value::str)
        .map_or_else(|| field.clone(), str::to_owned);
    // One node gives and takes only between two of its fields; two nodes move one field.
    let (Some(from), Some(into)) = (
        from.clone().filter(|s| !s.is_empty()),
        into.clone().filter(|s| !s.is_empty()),
    ) else {
        let show = |x: Option<String>| x.map_or(Value::Null, Value::Str);
        return Err((
            "malformed_transfer",
            vec![("from".into(), show(from)), ("into".into(), show(into))],
        ));
    };
    if (from == into) == (into_field == field) {
        return Err((
            "malformed_transfer",
            vec![
                ("from".into(), Value::Str(from)),
                ("into".into(), Value::Str(into)),
            ],
        ));
    }
    let mut defs = Vec::new();
    let mut values = Vec::new();
    for (id, name) in [(&from, &field), (&into, &into_field)] {
        let node = has(nodes, id);
        let entry = has(node, "kind")
            .and_then(Value::str)
            .and_then(|k| kinds.get(k));
        let def = has(has(entry, "state"), name);
        let detail = vec![
            ("node".into(), Value::Str(id.clone())),
            ("field".into(), Value::Str(name.clone())),
        ];
        // The target alone may be timed: its value at the act's time.
        let target = id == &into && name == &into_field;
        let ty = def.and_then(|d| d.get("type")).and_then(Value::str);
        let timed = target && ty == Some("timed");
        let Some(def) = def.filter(|_| ty == Some("int") || timed) else {
            return Err(("no_such_field", detail));
        };
        if node.is_none() {
            return Err(("no_such_field", detail));
        }
        let value = has(has(node, "fields"), name).or(def.get("default"));
        let value = if timed {
            match value_at(Some(def), value, now_us) {
                Ok(v) => Some(v),
                Err(what) => return Err((what, detail)),
            }
        } else {
            whole(value)
        };
        match value {
            Some(v) if v >= 0 => values.push(v),
            _ => return Err(("not_whole_number", detail)),
        }
        defs.push(def);
    }
    let (from_def, into_def) = (defs[0], defs[1]);
    let (there, held) = (values[0], values[1]);
    let (from_unit, into_unit) = (
        from_def.get("unit").and_then(Value::str),
        into_def.get("unit").and_then(Value::str),
    );
    let Some(scale) = unit_scale(from_unit, into_unit).map(i128::from) else {
        return Err(("units_differ", vec![("field".into(), Value::Str(field))]));
    };
    let mut room = None;
    if let Some(max) = into_def.get("max") {
        match whole(Some(max)) {
            Some(m) if m >= held => room = Some((m - held) / scale),
            _ => {
                return Err((
                    "over_capacity",
                    vec![
                        ("node".into(), Value::Str(into)),
                        ("field".into(), Value::Str(into_field)),
                    ],
                ));
            }
        }
    }
    let floor = match from_def.get("min") {
        None => Some(0),
        Some(m) => whole(Some(m)).filter(|f| *f >= 0),
    };
    let Some(floor) = floor else {
        return Err((
            "not_whole_number",
            vec![
                ("node".into(), Value::Str(from)),
                ("field".into(), Value::Str(field)),
            ],
        ));
    };
    let amount = e.get("amount");
    let want = if amount.and_then(Value::str) == Some("room") {
        match room {
            Some(r) => Some(r),
            None => {
                return Err((
                    "no_capacity",
                    vec![
                        ("node".into(), Value::Str(into)),
                        ("field".into(), Value::Str(into_field)),
                    ],
                ));
            }
        }
    } else if let Some(a @ Value::Obj(_)) = amount
        && a.get("arg").is_some()
    {
        whole(has(args, &js_text(a.get("arg"))))
    } else {
        whole(amount)
    };
    let Some(want) = want.filter(|w| *w >= 0) else {
        return Err((
            "not_whole_number",
            vec![("amount".into(), amount.cloned().unwrap_or(Value::Null))],
        ));
    };
    Ok(Measure {
        moved: want.min((there - floor).max(0)),
        asked: want,
        field,
        into_field,
        from,
        into,
        from_def,
        into_def,
        there,
        held,
        room,
        scale,
    })
}

/// A reference to a form argument (`{"arg": <name>}`): its name.
fn arg_ref(v: Option<&Value>) -> Option<&str> {
    match v {
        Some(o @ Value::Obj(_)) => o.get("arg").and_then(Value::str),
        _ => None,
    }
}

/// A value as written, or the value an argument holds.
fn value_of<'v>(v: Option<&'v Value>, args: Option<&'v Value>) -> Option<&'v Value> {
    match arg_ref(v) {
        Some(name) => has(args, name),
        None => v,
    }
}

/// An object key as JavaScript makes one from `x ?? ''`.
fn key_of(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        v => js_text(v),
    }
}

/// Two step references name the same point: equal texts, or the same argument.
fn same_ref(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(Value::Str(x)), b) => b.and_then(Value::str) == Some(x.as_str()),
        (Some(x @ Value::Obj(_)), Some(y @ Value::Obj(_))) => {
            x.get("arg").is_some() && js_eq(x.get("arg"), y.get("arg"))
        }
        _ => false,
    }
}

/// The entries of an object or the items of an array by index, sorted by key: how `Object.keys(..).sort()` reads.
fn keyed(v: Option<&Value>) -> Vec<(String, &Value)> {
    let mut out: Vec<(String, &Value)> = match v {
        Some(Value::Obj(e)) => e.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Some(Value::Arr(a)) => a
            .iter()
            .enumerate()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
        _ => Vec::new(),
    };
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Whether a list holds a value (`Array.prototype.includes` on JSON values).
fn includes(list: Option<&Value>, x: &Value) -> bool {
    list.and_then(Value::arr).is_some_and(|l| in_slice(l, x))
}

fn in_slice(list: &[Value], x: &Value) -> bool {
    list.iter().any(|v| strict_eq(v, x))
}

/// How a thing moves (entry section 18, `motion.how`), one list with SA-F2: carried in one or two hands, pushed by one
/// Soul or by two, or fixed. A body acts alone, so two Souls' push is refused.
const CARRIED: [(&str, i128); 2] = [("one_hand", 1), ("two_hands", 2)];
const PUSHED: [(&str, i128); 3] = [("pushed_by_one", 1), ("wheeled", 1), ("two_souls", 2)];

/// The most children of one parent a `most_per` need reads.
pub const MAX_SIBLINGS: usize = 1000;

fn table(t: &[(&str, i128)], how: &str) -> Option<i128> {
    t.iter().find(|(k, _)| *k == how).map(|(_, n)| *n)
}

/// The node a node stands loose in, through any slot or hand it is in; `None` if nowhere. Bounded by the nodes.
fn place_of(nodes: Option<&Value>, id: &str) -> Option<String> {
    let ids = keyed(nodes);
    let parent = |x: &str| -> Option<(String, bool)> {
        let x = Value::s(x);
        for (holder, n) in &ids {
            if includes(n.get("loose"), &x) {
                return Some((holder.clone(), true));
            }
            if keyed(n.get("slots"))
                .iter()
                .any(|(_, l)| includes(Some(l), &x))
            {
                return Some((holder.clone(), false));
            }
            if keyed(n.get("hands")).iter().any(|(_, h)| strict_eq(h, &x)) {
                return Some((holder.clone(), false));
            }
        }
        None
    };
    let mut at = parent(id);
    let mut hops = 0;
    while let Some((node, loose)) = at {
        if hops >= ids.len() {
            break;
        }
        if loose {
            return Some(node);
        }
        at = parent(&node);
        hops += 1;
    }
    None
}

/// Decides `input` (`{kinds, act, state, asker}`, the case shape with the kinds by name). Never panics.
pub fn decide(input: &Value) -> Value {
    let part = |k| input.get(k);
    decide_parts(part("kinds"), part("act"), part("state"), part("asker"))
}

/// The act with each argument it leaves out chosen as [`decide_parts`] chooses it, so a world can hand the form what the
/// rules decided on: a body slot from this thing's free ones, the one nearest the actor (`chosenSlots`, #3802), and a
/// thing by its selector (#3914). `None` when nothing is chosen, including when no body slot is free.
pub fn chosen_act(
    kinds: &Value,
    act: &Value,
    state: &Value,
    sees: Option<&Value>,
) -> Option<Value> {
    match select::chosen(kinds, act, state, sees) {
        select::Choice::Args(a) => Some(a),
        _ => None,
    }
}

/// [`decide`] with the input's four parts given apart, so many cases can share one set of kinds.
pub fn decide_parts(
    kinds: Option<&Value>,
    act: Option<&Value>,
    state: Option<&Value>,
    asker: Option<&Value>,
) -> Value {
    fn truthy(v: Option<&Value>) -> Option<&Value> {
        v.filter(|v| v.truthy())
    }
    let (Some(kinds), Some(act), Some(state), Some(asker)) =
        (truthy(kinds), truthy(act), truthy(state), truthy(asker))
    else {
        return Rules::bad_verdict(-1, "malformed", vec![], vec![]);
    };
    // A body slot or thing argument left out is chosen as worldd and today's form rules choose it (#3802, #3914).
    let owned;
    let mut none = None;
    let act = match select::chosen(kinds, act, state, asker.get("sees")) {
        select::Choice::Same => act,
        select::Choice::Args(a) => {
            owned = a;
            &owned
        }
        select::Choice::None(arg) => {
            none = Some(arg);
            act
        }
        // A closed container the asker may not see into: the unknown names the container and its `closed` section
        // only, as the TS rules do (#4360).
        select::Choice::Unknown(node) => {
            return Value::object([
                ("verdict", Value::s("unknown")),
                ("need", Value::Int(-1)),
                ("node", Value::s(&node)),
                ("field", Value::s("closed")),
                ("read", Value::Arr(Vec::new())),
            ]);
        }
        // A body slot left out with none free is refused by name before any need is read (worldd `Acts`, #3802).
        select::Choice::NoSlot(arg) => {
            let this = act.get("this").cloned().unwrap_or(Value::Null);
            return Value::object([
                ("verdict", Value::s("no")),
                ("reason", Value::s("slot_taken")),
                ("need", Value::Int(-1)),
                (
                    "detail",
                    Value::object([
                        ("node", this),
                        ("arg", Value::s(&arg)),
                        ("free", Value::Int(0)),
                    ]),
                ),
                ("fix", Value::Null),
                ("read", Value::Arr(Vec::new())),
            ]);
        }
    };
    let mut r = Rules {
        kinds,
        act,
        state,
        asker,
        read: Vec::new(),
    };
    let v = r.run();
    // Told only once every need holds, so a far act is never a way to learn what a hiding place holds; and in place of
    // a need's argument missing when that argument is the one its selector found none of, as the world refuses it
    // (`thing.none-selected`, #7638).
    let missing = |arg: &str| {
        let detail = v.get("detail");
        v.get("reason").and_then(Value::str) == Some("bad_input")
            && detail.and_then(|d| d.get("what")).and_then(Value::str) == Some("argument_missing")
            && detail.and_then(|d| d.get("arg")).and_then(Value::str) == Some(arg)
    };
    match none {
        Some(arg) if v.get("verdict").and_then(Value::str) == Some("yes") || missing(&arg) => {
            Value::object([
                ("verdict", Value::s("no")),
                ("reason", Value::s("none_selected")),
                ("need", Value::Int(-1)),
                (
                    "detail",
                    Value::object([
                        ("node", act.get("this").cloned().unwrap_or(Value::Null)),
                        ("arg", Value::s(&arg)),
                    ]),
                ),
                ("fix", Value::Null),
                (
                    "read",
                    v.get("read").cloned().unwrap_or(Value::Arr(Vec::new())),
                ),
            ])
        }
        _ => v,
    }
}

struct Rules<'a> {
    kinds: &'a Value,
    act: &'a Value,
    state: &'a Value,
    asker: &'a Value,
    read: Vec<Value>,
}

impl<'a> Rules<'a> {
    fn bad_verdict(need: i128, what: &str, extra: Obj, read: Vec<Value>) -> Value {
        let mut detail = vec![("what".to_owned(), Value::s(what))];
        detail.extend(extra);
        Value::object([
            ("verdict", Value::s("no")),
            ("reason", Value::s("bad_input")),
            ("need", Value::Int(need)),
            ("detail", Value::Obj(detail)),
            ("fix", Value::Null),
            ("read", Value::Arr(read)),
        ])
    }

    fn bad(&self, need: i128, what: &str, extra: Obj) -> Value {
        Self::bad_verdict(need, what, extra, self.read.clone())
    }

    fn no(&self, reason: &str, need: i128, detail: Obj, fix: Value) -> Value {
        Value::object([
            ("verdict", Value::s("no")),
            ("reason", Value::s(reason)),
            ("need", Value::Int(need)),
            ("detail", Value::Obj(detail)),
            ("fix", fix),
            ("read", Value::Arr(self.read.clone())),
        ])
    }

    /// An unknown naming the node and what of it (`field`, `link` or `slot`) the asker cannot read.
    fn unknown(&self, need: i128, node: &str, what: &str, name: &str, index: bool) -> Value {
        let mut v = vec![
            ("verdict".to_owned(), Value::s("unknown")),
            ("need".to_owned(), Value::Int(need)),
            ("node".to_owned(), Value::s(node)),
            (what.to_owned(), Value::s(name)),
        ];
        if index {
            v.push(("held".to_owned(), Value::s("index")));
        }
        v.push(("read".to_owned(), Value::Arr(self.read.clone())));
        Value::Obj(v)
    }

    fn push(&mut self, address: String, value: Value) {
        self.read.push(Value::Arr(vec![Value::Str(address), value]));
    }

    fn sees(&self, audience: Option<&Value>) -> bool {
        sees_audience(self.asker.get("sees"), audience)
    }

    fn nodes(&self) -> Option<&'a Value> {
        self.state
            .get("nodes")
            .filter(|v| !matches!(v, Value::Null))
    }

    fn args(&self) -> Option<&'a Value> {
        self.act.get("args").filter(|v| !matches!(v, Value::Null))
    }

    fn node(&self, id: Option<&Value>) -> Option<&'a Value> {
        has(self.nodes(), &js_text(id))
    }

    fn entry_of(&self, node: Option<&Value>) -> Option<&'a Value> {
        has(node, "kind")
            .filter(|k| k.truthy())
            .and_then(|k| self.kinds.get(&js_text(Some(k))))
    }

    fn this_id(&self) -> String {
        js_text(self.act.get("this"))
    }

    fn run(&mut self) -> Value {
        let this_id = self.act.get("this");
        let Some(this) = self.node(this_id) else {
            return self.bad(
                -1,
                "no_such_node",
                vec![("node".into(), this_id.cloned().unwrap_or(Value::Null))],
            );
        };
        let Some(entry) = self.entry_of(Some(this)) else {
            let kind = this.get("kind").cloned().unwrap_or(Value::Null);
            return self.bad(-1, "no_such_kind", vec![("kind".into(), kind)]);
        };
        let form_name = self.act.get("form");
        let Some(form) = has(entry.get("forms"), &js_text(form_name)) else {
            return self.bad(
                -1,
                "no_such_form",
                vec![("form".into(), form_name.cloned().unwrap_or(Value::Null))],
            );
        };
        let actor_id = self.state.get("actor");
        if self.node(actor_id).is_none() {
            return self.bad(
                -1,
                "no_such_node",
                vec![("node".into(), actor_id.cloned().unwrap_or(Value::Null))],
            );
        }
        // A field or value argument is one of the form's own choices, so a form never writes a field it does not name;
        // a slot argument that lists its choices (`of`: a role's own places, #7036) is one of them too.
        let args = self.args();
        for name in sorted(form.get("takes")) {
            let Some(t) = has(form.get("takes"), name) else {
                continue;
            };
            let ty = t.get("type").and_then(Value::str);
            let Some(given) = has(args, name) else {
                continue;
            };
            let listed = ty == Some("slot") && t.get("of").is_some();
            if !matches!(ty, Some("field" | "value")) && !listed {
                continue;
            }
            if !includes(t.get("of"), given) {
                return self.bad(
                    -1,
                    "not_a_choice",
                    vec![
                        ("arg".into(), Value::s(name)),
                        ("value".into(), given.clone()),
                    ],
                );
            }
        }
        let needs: &[Value] = form.get("needs").and_then(Value::arr).unwrap_or(&[]);
        let mut first_unknown = None;
        for (i, n) in needs.iter().enumerate() {
            let i = i128::try_from(i).unwrap_or(i128::MAX);
            let name = n
                .get("need")
                .and_then(Value::str)
                .filter(|s| !s.is_empty() && NEEDS.contains(s));
            let out = match name {
                None => {
                    let need = match n {
                        Value::Obj(_) => n.get("need").cloned().unwrap_or(Value::Null),
                        _ => Value::Null,
                    };
                    return self.bad(i, "unknown_need", vec![("need".into(), need)]);
                }
                Some("state") => self.state_need(n, i, this, entry, form),
                Some("slot_free") => self.slot_free(n, i),
                Some("within_reach") => self.within_reach(n, i, entry, form),
                Some("hand") => self.hand(n, i),
                Some("held_by_actor") => self.held_by_actor(n, i),
                Some("not_in_hand") => self.not_in_hand(i),
                Some("moves") => self.moves(n, i),
                Some("linked") => self.link(n, i, this, entry, true),
                Some("unlinked") => self.link(n, i, this, entry, false),
                Some("most_per") => self.most_per(n, i, this, entry),
                Some("room") => self.transfers(i, form, false),
                Some("enough") => self.transfers(i, form, true),
                Some("sum") => self.sum(n, i, this, entry, form),
                Some(_) => self.any(n, i, this, entry),
            };
            match out {
                Outcome::Ok => {}
                // A need that names its words returns them with its refusal, by key (SA-F6b); bad input is the
                // data's fault, not the need's.
                Outcome::No(mut v) => {
                    if let Some(says) = n.get("says").and_then(Value::str)
                        && v.get("reason").and_then(Value::str) != Some("bad_input")
                        && let Value::Obj(e) = &mut v
                    {
                        e.push(("says".into(), Value::s(says)));
                    }
                    return v;
                }
                Outcome::Unknown(v) => {
                    first_unknown.get_or_insert(v);
                }
            }
        }
        let read = Value::Arr(std::mem::take(&mut self.read));
        match first_unknown {
            // An unknown's read set is everything read: the needs after it were met too, or it would be a no.
            Some(mut v) => {
                if let Value::Obj(e) = &mut v
                    && let Some(r) = e.iter_mut().find(|(k, _)| k == "read")
                {
                    r.1 = read;
                }
                v
            }
            None => Value::object([("verdict", Value::s("yes")), ("read", read)]),
        }
    }

    /// Whether the actor is an end of this thing's link `ty`, itself or its one Soul; `None` when this thing's links
    /// are not stated (a copy that holds none), so nothing is guessed from an empty copy (#8183).
    fn is_end(&self, ty: Option<&str>) -> Option<bool> {
        let links = self.node(self.act.get("this"))?.get("links")?;
        links.obj()?;
        let actor = js_text(self.state.get("actor"));
        let soul = match self
            .node(self.state.get("actor"))
            .and_then(|a| a.get("links"))
            .and_then(|l| l.get("soul"))
            .and_then(Value::arr)
        {
            Some([only]) => Some(only),
            _ => None,
        };
        let ends = ty.and_then(|t| links.get(t)).and_then(Value::arr);
        Some(ends.is_some_and(|l| {
            l.iter()
                .any(|e| e.str() == Some(actor.as_str()) || soul.is_some_and(|s| strict_eq(e, s)))
        }))
    }

    /// A fix's own needs on this thing that the rules can check here hold now, or it would be refused in turn
    /// (#8183): a state need on one of its fields, a link need on its ends. Its other needs (a hand, a reach, a slot,
    /// another thing's field) are the fix's to meet.
    fn fix_ready(&self, entry: &Value, f: &Value) -> bool {
        let this = self.node(self.act.get("this"));
        let needs = f.get("needs").and_then(Value::arr).unwrap_or(&[]);
        needs
            .iter()
            .all(|m| match m.get("need").and_then(Value::str) {
                Some("state") if m.get("of").is_none() && m.get("link").is_none() => {
                    let Some(field) = m.get("field").and_then(Value::str) else {
                        return true;
                    };
                    let Some(d) = has(entry.get("state"), field) else {
                        return true;
                    };
                    if !self.sees(audience_of(Some(entry), field, Some(d))) {
                        return true;
                    }
                    let mut v = has(this.and_then(|t| t.get("fields")), field)
                        .or(d.get("default"))
                        .cloned();
                    if d.get("type").and_then(Value::str) == Some("timed") {
                        match value_at(Some(d), v.as_ref(), self.state.get("now_us")) {
                            Ok(t) => v = Some(Value::Int(t)),
                            Err(_) => return true,
                        }
                    }
                    let v = v.as_ref();
                    let eq = |b: Option<&Value>| {
                        js_eq(flag(Some(d), v).as_ref(), flag(Some(d), b).as_ref())
                    };
                    let bound = |k: &str, ge: bool| match (int(v), int(m.get(k))) {
                        (Some(x), Some(b)) => (ge && x >= b) || (!ge && x <= b),
                        _ => false,
                    };
                    (m.get("is").is_none() || arg_ref(m.get("is")).is_some() || eq(m.get("is")))
                        && (m.get("not").is_none()
                            || arg_ref(m.get("not")).is_some()
                            || !eq(m.get("not")))
                        && (m.get("at_least").is_none() || bound("at_least", true))
                        && (m.get("at_most").is_none() || bound("at_most", false))
                }
                Some(need @ ("linked" | "unlinked")) => {
                    let Some(ty) = m.get("link").and_then(Value::str) else {
                        return true;
                    };
                    let Some(def) = has(entry.get("links"), ty) else {
                        return true;
                    };
                    if !self.sees(def.get("audience")) {
                        return true;
                    }
                    let ends: &[Value] = this
                        .and_then(|t| t.get("links"))
                        .and_then(|l| l.get(ty))
                        .and_then(Value::arr)
                        .unwrap_or(&[]);
                    let on = if m.get("end").and_then(Value::str) == Some("actor") {
                        self.state
                            .get("actor")
                            .is_some_and(|a| ends.iter().any(|e| strict_eq(e, a)))
                    } else {
                        !ends.is_empty()
                    };
                    on == (need == "linked")
                }
                _ => true,
            })
    }

    /// The form the actor starts to do form `name` (#8183): the form itself when anyone or its holder may start it, or
    /// the actor is an end of the link its `who` names; when the actor is not, a form of this thing that anyone may
    /// start and that makes the actor an end of that link (join a side, then score), while the link has room. `None`:
    /// no way, and none when this thing's links are not stated or `anyone` asks for forms anyone may start alone.
    /// Joining only to leave again is no way to anything.
    fn start_by<'e>(
        &self,
        entry: &'e Value,
        name: &'e str,
        f: &Value,
        anyone: bool,
    ) -> Option<&'e str> {
        if matches!(f.get("who").and_then(Value::str), Some("anyone" | "holder")) {
            return Some(name);
        }
        if anyone {
            return None;
        }
        let ty = f
            .get("who")
            .filter(|w| w.obj().is_some())
            .and_then(|w| w.get("link"))
            .and_then(Value::str)?;
        self.is_end(Some(ty))?;
        let act = Value::object([
            ("this", self.act.get("this").cloned().unwrap_or(Value::Null)),
            ("form", Value::s(name)),
        ]);
        let may = crate::who_may::who_may_parts(
            Some(self.kinds),
            Some(&act),
            Some(self.state),
            Some(self.asker),
        );
        match may.get("verdict").and_then(Value::str) {
            Some("yes") => return Some(name),
            Some("no") if may.get("reason").and_then(Value::str) == Some("not_permitted") => {}
            _ => return None,
        }
        let link_change = |e: &Value, change: &str| {
            e.get("change").and_then(Value::str) == Some(change)
                && e.get("link").and_then(Value::str) == Some(ty)
        };
        fn effects(f: &Value) -> &[Value] {
            f.get("effects").and_then(Value::arr).unwrap_or(&[])
        }
        if effects(f).iter().any(|e| link_change(e, "unlink")) {
            return None;
        }
        let count = self
            .node(self.act.get("this"))
            .and_then(|t| t.get("links"))
            .and_then(|l| l.get(ty))
            .and_then(Value::arr)
            .map_or(0, |l| i128::try_from(l.len()).unwrap_or(i128::MAX));
        let most = whole(has(has(entry.get("links"), ty), "most"));
        if most.is_none_or(|m| count >= m) {
            return None;
        }
        let forms = entry.get("forms");
        let current = js_text(self.act.get("form"));
        sorted(forms).into_iter().find(|g| {
            let Some(j) = has(forms, g) else { return false };
            *g != current
                && j.get("who").and_then(Value::str) == Some("anyone")
                && j.get("starts").and_then(Value::str) == Some("act")
                && self.fix_ready(entry, j)
                && effects(j).iter().any(|e| {
                    link_change(e, "link") && e.get("from").and_then(Value::str) == Some("actor")
                })
        })
    }

    /// The types of this thing's links the entry says a Soul or body holds (`from`; never a thing's, a place's or a
    /// kind's), #8294.
    fn soul_links<'e>(&self, entry: &'e Value) -> Vec<&'e str> {
        let defs = entry.get("links");
        let mut types = sorted(defs);
        types.retain(|ty| {
            let from = has(defs, ty).and_then(|d| d.get("from"));
            matches!(from.and_then(Value::str), Some("soul" | "body"))
        });
        types
    }

    /// The ends of this thing's link `ty`; `None` when the copy does not state that type or the asker may not see it.
    /// The world states every type, an empty one as an empty list.
    fn ends_of(&self, entry: &Value, ty: &str) -> Option<&'a [Value]> {
        let links = self.node(self.act.get("this"))?.get("links");
        let ends = has(links, ty)?.arr()?;
        let def = has(entry.get("links"), ty)?;
        self.sees(def.get("audience")).then_some(ends)
    }

    /// Whether `end` is neither the actor nor its one Soul.
    fn is_other(&self, end: &Value) -> bool {
        let actor = self.state.get("actor");
        let soul = match self
            .node(actor)
            .and_then(|a| a.get("links"))
            .and_then(|l| l.get("soul"))
            .and_then(Value::arr)
        {
            Some([only]) => Some(only),
            _ => None,
        };
        !actor.is_some_and(|a| strict_eq(end, a)) && !soul.is_some_and(|s| strict_eq(end, s))
    }

    /// Whether another Soul is on this thing, as far as the asker can tell.
    fn company(&self, entry: &Value) -> bool {
        self.soul_links(entry).into_iter().any(|ty| {
            self.ends_of(entry, ty)
                .is_some_and(|l| l.iter().any(|e| self.is_other(e)))
        })
    }

    /// Whether no other Soul is on this thing, for certain: every type stated, and seen.
    fn alone(&self, entry: &Value) -> bool {
        self.soul_links(entry).into_iter().all(|ty| {
            self.ends_of(entry, ty)
                .is_some_and(|l| !l.iter().any(|e| self.is_other(e)))
        })
    }

    /// Whether the asked act needs somebody on this thing, and everyone it needs is there (both players of a game).
    fn together(&self, entry: &Value, asked: &Value) -> bool {
        let needs = asked.get("needs").and_then(Value::arr).unwrap_or(&[]);
        let mut wanted = needs
            .iter()
            .filter(|m| m.get("need").and_then(Value::str) == Some("linked"))
            .peekable();
        wanted.peek().is_some()
            && wanted.all(|m| {
                let ends = m
                    .get("link")
                    .and_then(Value::str)
                    .and_then(|ty| self.ends_of(entry, ty));
                ends.is_some_and(|l| {
                    if m.get("end").and_then(Value::str) == Some("actor") {
                        let actor = self.state.get("actor");
                        l.iter().any(|e| actor.is_some_and(|a| strict_eq(e, a)))
                    } else {
                        !l.is_empty()
                    }
                })
            })
    }

    /// Whether `f` would put another Soul off this thing (#8294): an unlink not the actor's own that leaves another with
    /// no link on it, or of a type whose ends are not known. Ending two Souls' game or clearing everyone's interest is
    /// never suggested; taking a mark from a Soul that keeps its place may be (the turn, as a round ends). The act itself
    /// stays allowed.
    fn takes_from_others(&self, entry: &Value, f: &Value) -> bool {
        let types = self.soul_links(entry);
        let ended = |ty: &str| {
            effects_of(f).iter().any(|e| {
                e.get("change").and_then(Value::str) == Some("unlink")
                    && e.get("from").and_then(Value::str) != Some("actor")
                    && e.get("link").and_then(Value::str) == Some(ty)
            })
        };
        let keeps = |end: &Value| {
            types.iter().any(|ty| {
                !ended(ty)
                    && self
                        .ends_of(entry, ty)
                        .is_some_and(|l| l.iter().any(|e| strict_eq(e, end)))
            })
        };
        types.iter().filter(|ty| ended(ty)).any(|ty| {
            self.ends_of(entry, ty)
                .is_none_or(|l| l.iter().any(|e| self.is_other(e) && !keeps(e)))
        })
    }

    /// Whether `f` would undo need `m` of this act (#8294): one on this thing's own fields or links that holds now and
    /// would not after `f`'s effects, taken in order (leave the seat `begin` needs taken). Only what the entry states is
    /// counted: a field set to a plain value, a link made or ended; never a `by`, a transfer or a timed field.
    fn undoes_need(&self, entry: &Value, f: &Value, m: &Value) -> bool {
        let this = self.node(self.act.get("this"));
        match m.get("need").and_then(Value::str) {
            Some("state") if m.get("of").is_none() && m.get("link").is_none() => {
                let args = self.args();
                let field = resolve(m.get("field"), args).unwrap_or_default();
                let Some(d) = has(entry.get("state"), &field) else {
                    return false;
                };
                if d.get("type").and_then(Value::str) == Some("timed")
                    || !self.sees(audience_of(Some(entry), &field, Some(d)))
                {
                    return false;
                }
                if ["is", "not"]
                    .iter()
                    .any(|k| arg_ref(m.get(k)).is_some_and(|a| has(args, a).is_none()))
                {
                    return false;
                }
                let Some(last) = effects_of(f).iter().rev().find(|e| {
                    e.get("change").and_then(Value::str) == Some("set")
                        && e.get("field").and_then(Value::str) == Some(&field)
                }) else {
                    return false;
                };
                let Some(to) = last.get("to") else {
                    return false;
                };
                if last.get("by").is_some() || matches!(to, Value::Arr(_) | Value::Obj(_)) {
                    return false;
                }
                let holds = |v: Option<&Value>| {
                    let eq = |k: &str| {
                        js_eq(
                            flag(Some(d), v).as_ref(),
                            flag(Some(d), value_of(m.get(k), args)).as_ref(),
                        )
                    };
                    let bound = |k: &str, ge: bool| match (int(v), int(m.get(k))) {
                        (Some(x), Some(b)) => (ge && x >= b) || (!ge && x <= b),
                        _ => false,
                    };
                    (m.get("is").is_none() || eq("is"))
                        && (m.get("not").is_none() || !eq("not"))
                        && (m.get("at_least").is_none() || bound("at_least", true))
                        && (m.get("at_most").is_none() || bound("at_most", false))
                };
                let now = has(this.and_then(|t| t.get("fields")), &field).or(d.get("default"));
                holds(now) && !holds(Some(to))
            }
            Some(need @ ("linked" | "unlinked")) => {
                let Some(ty) = m.get("link").and_then(Value::str) else {
                    return false;
                };
                let Some(def) = has(entry.get("links"), ty) else {
                    return false;
                };
                if !self.sees(def.get("audience")) {
                    return false;
                }
                let ends: &[Value] = this
                    .and_then(|t| t.get("links"))
                    .and_then(|l| l.get(ty))
                    .and_then(Value::arr)
                    .unwrap_or(&[]);
                let mine = m.get("end").and_then(Value::str) == Some("actor");
                let now = if mine {
                    usize::from(
                        self.state
                            .get("actor")
                            .is_some_and(|a| ends.iter().any(|e| strict_eq(e, a))),
                    )
                } else {
                    ends.len()
                };
                let mut left = now;
                for e in effects_of(f) {
                    if e.get("link").and_then(Value::str) != Some(ty) {
                        continue;
                    }
                    let from = e.get("from").and_then(Value::str);
                    if mine && !matches!(from, Some("actor" | "all")) {
                        continue;
                    }
                    match e.get("change").and_then(Value::str) {
                        Some("link") => left = if mine { 1 } else { left + 1 },
                        Some("unlink") if mine || from != Some("actor") => left = 0,
                        Some("unlink")
                            if self.is_end(Some(ty)) == Some(true) && e.get("to").is_none() =>
                        {
                            left = left.saturating_sub(1);
                        }
                        _ => {}
                    }
                }
                let want = need == "linked";
                (now > 0) == want && (left > 0) != want
            }
            _ => false,
        }
    }

    /// How `f` stands as a fix by what it would undo of the asked act's needs: clean (nothing); last, named when no other
    /// fix is left (a field, which may be on the way: deal the cards, then take the pile; or the actor's own place, when
    /// no other Soul is on the thing: clear a game whose other player has gone); never (a place on a thing another Soul
    /// is on, or anything once the act is already `done`, unless it still needs somebody who is not there). One that
    /// does all the act would ([`does_all`]: leave the treble, for stop) is last.
    fn standing(&self, entry: &Value, f: &Value, asked: Option<&Value>, done: bool) -> Standing {
        let Some(asked) = asked else {
            return Standing::Clean;
        };
        let needs = asked.get("needs").and_then(Value::arr).unwrap_or(&[]);
        fn need(m: &Value) -> Option<&str> {
            m.get("need").and_then(Value::str)
        }
        let undone: Vec<&Value> = needs
            .iter()
            .filter(|m| self.undoes_need(entry, f, m))
            .collect();
        if undone.is_empty() {
            return Standing::Clean;
        }
        if does_all(f, asked) {
            return Standing::Last;
        }
        let mut links = undone
            .iter()
            .filter(|m| need(m) != Some("state"))
            .peekable();
        if links.peek().is_none() {
            return if done {
                Standing::Never
            } else {
                Standing::Last
            };
        }
        let held = self.node(self.act.get("this")).and_then(|t| t.get("links"));
        // The act still needs a link that nobody holds (the other player's seat).
        let wants_more = || {
            needs.iter().any(|m| {
                need(m) == Some("linked")
                    && m.get("end").and_then(Value::str) != Some("actor")
                    && m.get("link").and_then(Value::str).is_some_and(|ty| {
                        held.and_then(|l| l.get(ty))
                            .and_then(Value::arr)
                            .is_none_or(<[Value]>::is_empty)
                    })
            })
        };
        if links.all(|m| need(m) == Some("linked")) && self.alone(entry) && (!done || wants_more())
        {
            Standing::Last
        } else {
            Standing::Never
        }
    }

    /// A fix taken only from data: a form of this kind with an effect that `meets`, whose own needs here hold
    /// ([`Self::fix_ready`]), named as the actor would start it ([`Self::start_by`]; with `anyone`, only forms anyone
    /// or its holder may start). A form that needs no argument (one the world does not choose by a `select`) comes
    /// first, then name order; a fix that needs arguments names them in `takes` (#5980).
    /// A form that takes the actor off the link this act's `who` names is no fix, unless this act does so too (stop the
    /// piano, then leave the duet): after it the act is refused to the actor for good. Nor is one that takes another Soul
    /// off the thing ([`Self::takes_from_others`]). A form that undoes another need of this act comes after every other
    /// fix, or is none ([`Self::standing`]). `meets` is given the form and the
    /// place of the effect in it.
    fn form_fix(
        &self,
        entry: &Value,
        meets: impl Fn(&Value, &Value, usize) -> bool,
        anyone: bool,
    ) -> Value {
        let forms = entry.get("forms");
        let current = js_text(self.act.get("form"));
        let asked = has(forms, &current);
        let role = asked.and_then(who_link);
        let keeps_role = role.is_none() || asked.is_some_and(|f| !loses_role(f, role));
        let mut first = Value::Null;
        let mut instead = Value::Null;
        for name in sorted(forms) {
            let Some(f) = has(forms, name) else { continue };
            if name == current
                || f.get("starts").and_then(Value::str) != Some("act")
                || !self.fix_ready(entry, f)
                || !f
                    .get("effects")
                    .and_then(Value::arr)
                    .unwrap_or(&[])
                    .iter()
                    .enumerate()
                    .any(|(k, e)| meets(e, f, k))
                || (keeps_role && loses_role(f, role))
                || self.takes_from_others(entry, f)
            {
                continue;
            }
            let stands = self.standing(entry, f, asked, anyone);
            if stands == Standing::Never {
                continue;
            }
            let Some(via) = self.start_by(entry, name, f, anyone) else {
                continue;
            };
            let g = has(forms, via);
            let takes = g.and_then(|g| g.get("takes")).filter(|t| t.obj().is_some());
            let needed: Vec<Value> = sorted(takes)
                .into_iter()
                .filter(|k| has(has(takes, k), "select").is_none())
                .map(Value::s)
                .collect();
            let clean = stands == Standing::Clean;
            if clean && needed.is_empty() {
                return Value::object([("form", Value::s(via))]);
            }
            let slot = if clean { &mut first } else { &mut instead };
            if *slot == Value::Null {
                *slot = if needed.is_empty() {
                    Value::object([("form", Value::s(via))])
                } else {
                    Value::object([("form", Value::s(via)), ("takes", Value::Arr(needed))])
                };
            }
        }
        if first == Value::Null { instead } else { first }
    }

    fn state_need(
        &mut self,
        n: &Value,
        i: i128,
        this: &Value,
        entry: &'a Value,
        form: &'a Value,
    ) -> Outcome {
        if n.get("link").is_some() {
            return self.place_state(n, i, this, entry);
        }
        if n.get("of").is_some() {
            return self.arg_state(n, i);
        }
        let args = self.args();
        // A field argument names one of the form's fields; a value argument the value compared with (a choice each).
        for k in ["field", "is", "not"] {
            if let Some(arg) = arg_ref(n.get(k))
                && has(args, arg).is_none()
            {
                return Outcome::No(self.bad(
                    i,
                    "argument_missing",
                    vec![("arg".into(), Value::s(arg))],
                ));
            }
        }
        let field = resolve(n.get("field"), args).unwrap_or_default();
        let field = field.as_str();
        let target_is = value_of(n.get("is"), args);
        let target_not = value_of(n.get("not"), args);
        let Some(def) = has(entry.get("state"), field) else {
            return Outcome::No(self.bad(
                i,
                "no_such_field",
                vec![("field".into(), Value::s(field))],
            ));
        };
        let this_id = self.this_id();
        if !self.sees(audience_of(Some(entry), field, Some(def))) {
            return Outcome::Unknown(self.unknown(i, &this_id, "field", field, false));
        }
        if index_only(Some(this)) {
            return Outcome::Unknown(self.unknown(i, &this_id, "field", field, true));
        }
        let mut value = has(this.get("fields"), field)
            .or(def.get("default"))
            .cloned();
        if def.get("type").and_then(Value::str) == Some("timed") {
            match value_at(Some(def), value.as_ref(), self.state.get("now_us")) {
                Ok(v) => value = Some(Value::Int(v)),
                Err(what) => {
                    return Outcome::No(self.bad(i, what, vec![("field".into(), Value::s(field))]));
                }
            }
        }
        let address = format!("{this_id}/field/{}", js_text(def.get("n")));
        self.push(address, value.clone().unwrap_or(Value::Null));
        let ranged = n.get("at_least").is_some() || n.get("at_most").is_some();
        if ranged && int(value.as_ref()).is_none() {
            return Outcome::No(self.bad(
                i,
                "not_whole_number",
                vec![("field".into(), Value::s(field))],
            ));
        }
        let eq = |a: Option<&Value>, b: Option<&Value>| {
            js_eq(flag(Some(def), a).as_ref(), flag(Some(def), b).as_ref())
        };
        let bound = |m: &Value, k, v: Option<&Value>, ge: bool| match (int(v), int(m.get(k))) {
            (Some(x), Some(b)) => {
                if ge {
                    x >= b
                } else {
                    x <= b
                }
            }
            _ => false,
        };
        // This need, compared with `is` and `not` as given (its arguments' values, or another choice).
        let meets_with = |v: Option<&Value>, is: Option<&Value>, not: Option<&Value>| {
            (n.get("is").is_none() || eq(v, is))
                && (n.get("not").is_none() || !eq(v, not))
                && (n.get("at_least").is_none() || bound(n, "at_least", v, true))
                && (n.get("at_most").is_none() || bound(n, "at_most", v, false))
        };
        let meets = |v: Option<&Value>| meets_with(v, target_is, target_not);
        if meets(value.as_ref()) {
            return Outcome::Ok;
        }
        let wanted: Obj = ["is", "not", "at_least", "at_most"]
            .into_iter()
            .filter(|k| n.get(k).is_some())
            .map(|k| {
                let v = match k {
                    "is" => target_is,
                    "not" => target_not,
                    _ => n.get(k),
                };
                (k.to_owned(), v.cloned().unwrap_or(Value::Null))
            })
            .collect();
        let detail = || {
            vec![
                ("field".into(), Value::s(field)),
                ("found".into(), value.clone().unwrap_or(Value::Null)),
                ("wanted".into(), Value::Obj(wanted.clone())),
            ]
        };
        // The closest fix is this same act with another choice of the value it compares with (brush the other way);
        // a field argument's other choices are other acts, not fixes (another shoot is not this one).
        let takes = form.get("takes");
        for k in ["is", "not"] {
            let Some(arg) = arg_ref(n.get(k)) else {
                continue;
            };
            let t = has(takes, arg);
            let choices: &[Value] = if has(t, "type").and_then(Value::str) == Some("value") {
                has(t, "of").and_then(Value::arr).unwrap_or(&[])
            } else {
                &[]
            };
            let current = has(args, arg);
            for c in choices {
                let (is, not) = if k == "is" {
                    (Some(c), target_not)
                } else {
                    (target_is, Some(c))
                };
                if current.is_some_and(|v| strict_eq(c, v)) || !meets_with(value.as_ref(), is, not)
                {
                    continue;
                }
                let mut new_args = args
                    .and_then(Value::obj)
                    .map(<[_]>::to_vec)
                    .unwrap_or_default();
                match new_args.iter_mut().find(|(name, _)| name == arg) {
                    Some(e) => e.1 = c.clone(),
                    None => new_args.push((arg.to_owned(), c.clone())),
                }
                let fix = Value::object([
                    ("form", self.act.get("form").cloned().unwrap_or(Value::Null)),
                    ("args", Value::Obj(new_args)),
                ]);
                return Outcome::No(self.no("field_differs", i, detail(), fix));
            }
        }
        // A transfer in fills toward the field's max and one out empties toward its min (SA #3021): it meets the need
        // if that end does. A set with `by` meets it if the value it adds up to does, within the field's bounds; failing
        // any such fix, by repeats toward the bound it falls short of (score to 13, #8183).
        let min = match def.get("min") {
            None | Some(Value::Null) => Some(0),
            m => int(m),
        };
        let max = whole(def.get("max"));
        let after = |by: Option<&Value>, repeat: bool| {
            let (b, v) = (whole(by)?, whole(value.as_ref())?);
            let goal = if b > 0 {
                if n.get("at_least").is_some() {
                    whole(n.get("at_least"))
                } else {
                    whole(target_is)
                }
            } else if n.get("at_most").is_some() {
                whole(n.get("at_most"))
            } else {
                whole(target_is)
            };
            match goal {
                Some(g) if repeat && b != 0 && (if b > 0 { g > v + b } else { g < v + b }) => {
                    // whole steps of `by` from the value to the goal, rounded up (the sign of each is the sign of `by`)
                    let steps = (g - v + b - b.signum()) / b;
                    Some(v + steps * b)
                }
                _ => Some(v + b),
            }
        };
        let set_meets = |repeat: bool| {
            move |e: &Value| {
                let change = e.get("change").and_then(Value::str);
                let this_field = e.get("field").and_then(Value::str) == Some(field);
                let is_this = |k| e.get(k).and_then(Value::str) == Some("this");
                let set = change == Some("set") && this_field;
                let by = e.get("by");
                let into_field = match e.get("into_field") {
                    None | Some(Value::Null) => e.get("field"),
                    f => f,
                };
                (set && by.is_none()
                    && !matches!(e.get("to"), Some(Value::Arr(_) | Value::Obj(_)))
                    && meets(e.get("to")))
                    || (set
                        && after(by, repeat).is_some_and(|a| {
                            min.is_some_and(|m| a >= m)
                                && max.is_none_or(|m| a <= m)
                                && meets(Some(&Value::Int(a)))
                        }))
                    || (change == Some("transfer")
                        && ((is_this("into")
                            && into_field.and_then(Value::str) == Some(field)
                            && max.is_some_and(|m| meets(Some(&Value::Int(m)))))
                            || (is_this("from")
                                && this_field
                                && meets(Some(&min.map_or(Value::Null, Value::Int))))))
            }
        };
        // An act that takes no argument and whose every effect already holds needs no act (#8183): its fix is only the
        // inverse act anyone may do (the old convention), and with none the refusal says `already`.
        let already = self.already(this, entry, form, field, set_meets(true));
        // What this act sets the field to, it already is, everyone the act needs is there and another Soul is on the
        // thing: they are in the middle of it (a game begun by the other player), so no act is named that ends it
        // (resign, leave); it is already so (#8294). Only an act that does nothing but set fields: one that would still
        // take somebody off is not done.
        let under_way = !already
            && form.get("starts").and_then(Value::str) == Some("act")
            && sorted(form.get("takes")).is_empty()
            && def.get("type").and_then(Value::str) != Some("timed")
            && effects_of(form)
                .iter()
                .all(|e| e.get("change").and_then(Value::str) == Some("set"))
            && effects_of(form).iter().any(|e| {
                e.get("field").and_then(Value::str) == Some(field)
                    && e.get("by").is_none()
                    && e.get("to").is_some_and(|to| {
                        !matches!(to, Value::Arr(_) | Value::Obj(_))
                            && js_eq(
                                flag(Some(def), value.as_ref()).as_ref(),
                                flag(Some(def), Some(to)).as_ref(),
                            )
                    })
            })
            && self.company(entry)
            && self.together(entry, form);
        let mut fix = Value::Null;
        if !under_way {
            fix = self.form_fix(entry, |e, _, _| set_meets(false)(e), already);
        }
        if fix == Value::Null && !under_way {
            fix = self.form_fix(entry, |e, _, _| set_meets(true)(e), already);
        }
        let mut detail = detail();
        let so = already || (under_way && !self.others_turn(entry, form, set_meets(true)));
        if fix == Value::Null && so {
            detail.push(("already".into(), Value::Bool(true)));
        }
        // When the world itself next changes the field, and when that meets the need (#8184): waiting is a way out.
        if let Some(changes) = changes_of(
            entry,
            this,
            field,
            value.as_ref(),
            &meets,
            self.state.get("now_us"),
        ) {
            detail.push(("changes".into(), changes));
        }
        Outcome::No(self.no("field_differs", i, detail, fix))
    }

    /// Whether an act of another role (another link's `who`) that could run now brings the asked act's need back
    /// (`meets`): the other side's move gives the turn, so the actor waits; the act is not done.
    fn others_turn(&self, entry: &Value, form: &Value, meets: impl Fn(&Value) -> bool) -> bool {
        let current = js_text(self.act.get("form"));
        let forms = entry.get("forms");
        who_link(form).is_some_and(|role| {
            sorted(forms).into_iter().any(|name| {
                name != current
                    && has(forms, name).is_some_and(|g| {
                        g.get("starts").and_then(Value::str) == Some("act")
                            && who_link(g).is_some_and(|by| by != role)
                            && self.fix_ready(entry, g)
                            && effects_of(g).iter().any(&meets)
                    })
            })
        })
    }

    /// An act that takes no argument and whose every effect already holds (unlock an unlocked door, mend a whole tent)
    /// needs no act, and a refusal with no fix says so, `already` (#8183), never from links not stated: a `set` of a
    /// field of this thing (one of them `field`) to the value it has, a link of the actor it is already an end of, an
    /// unlink of one it is not. One that takes arguments does something particular (a move from a square), never already
    /// done. Nor is a form the world starts, nor one whose need another role's act brings back (`meets`; the other
    /// side's move gives the turn) and that could run now (its own needs here hold): its effects hold only until then,
    /// so the actor waits, it is not done.
    fn already(
        &self,
        this: &Value,
        entry: &Value,
        form: &Value,
        field: &str,
        meets: impl Fn(&Value) -> bool,
    ) -> bool {
        if form.get("starts").and_then(Value::str) != Some("act")
            || !sorted(form.get("takes")).is_empty()
        {
            return false;
        }
        if self.others_turn(entry, form, meets) {
            return false;
        }
        let effects: &[Value] = form.get("effects").and_then(Value::arr).unwrap_or(&[]);
        let is_end = |ty: Option<&Value>| self.is_end(ty.and_then(Value::str));
        let from_actor = |e: &Value| e.get("from").and_then(Value::str) == Some("actor");
        let sets_field = effects.iter().any(|e| {
            e.get("change").and_then(Value::str) == Some("set")
                && e.get("field").and_then(Value::str) == Some(field)
        });
        sets_field
            && effects
                .iter()
                .all(|e| match e.get("change").and_then(Value::str) {
                    Some("link") if from_actor(e) => is_end(e.get("link")) == Some(true),
                    Some("unlink") if from_actor(e) => is_end(e.get("link")) == Some(false),
                    Some("set") => {
                        let Some(f) = e.get("field").and_then(Value::str) else {
                            return false;
                        };
                        let Some(d) = has(entry.get("state"), f) else {
                            return false;
                        };
                        if e.get("by").is_some()
                            || matches!(e.get("to"), Some(Value::Arr(_) | Value::Obj(_)))
                            || d.get("type").and_then(Value::str) == Some("timed")
                        {
                            return false;
                        }
                        let now = has(this.get("fields"), f).or(d.get("default"));
                        js_eq(
                            flag(Some(d), now).as_ref(),
                            flag(Some(d), e.get("to")).as_ref(),
                        )
                    }
                    _ => false,
                })
    }

    /// A field of the place this thing stands in, read through its link to the place, never from the tree: a parent
    /// means lifetime and frame only (T2). A refusal names no fix: nothing this kind does changes the place.
    fn place_state(&mut self, n: &Value, i: i128, this: &Value, entry: &Value) -> Outcome {
        let ty = key_of(n.get("link"));
        let Some(def) = has(entry.get("links"), &ty) else {
            return Outcome::No(self.bad(i, "no_such_link", vec![("link".into(), Value::Str(ty))]));
        };
        let this_id = self.this_id();
        if !self.sees(def.get("audience")) {
            return Outcome::Unknown(self.unknown(i, &this_id, "link", &ty, false));
        }
        if index_only(Some(this)) {
            return Outcome::Unknown(self.unknown(i, &this_id, "link", &ty, true));
        }
        let ends = has(this.get("links"), &ty).and_then(Value::arr);
        let count = ends.map_or(0, |l| i128::try_from(l.len()).unwrap_or(i128::MAX));
        self.push(
            format!("{this_id}/link/{}", js_text(def.get("n"))),
            Value::Int(count),
        );
        let Some(first) = ends.and_then(|l| l.first()) else {
            let detail = vec![
                ("link".into(), Value::Str(ty)),
                ("count".into(), Value::Int(count)),
            ];
            return Outcome::No(self.no("not_linked", i, detail, Value::Null));
        };
        self.other_field(n, i, &js_text(Some(first)))
    }

    /// A field of the thing a `thing` argument names, read through that thing's own kind.
    fn arg_state(&mut self, n: &Value, i: i128) -> Outcome {
        let Some(arg) = arg_ref(n.get("of")) else {
            return Outcome::No(self.bad(i, "malformed_need", vec![]));
        };
        let Some(id) = has(self.args(), arg) else {
            return Outcome::No(self.bad(
                i,
                "argument_missing",
                vec![("arg".into(), Value::s(arg))],
            ));
        };
        match id.str() {
            Some(id) if has(self.nodes(), id).is_some() => self.other_field(n, i, id),
            _ => {
                let shown = id.str().map_or(Value::Null, Value::s);
                Outcome::No(self.bad(i, "no_such_node", vec![("node".into(), shown)]))
            }
        }
    }

    /// The field `n.field` of another node, read through that node's kind by its number and only by its audience,
    /// and compared as a state need compares; a refusal names no fix (this kind's forms do not change it).
    fn other_field(&mut self, n: &Value, i: i128, id: &str) -> Outcome {
        let other = has(self.nodes(), id);
        let kind = self.entry_of(other);
        let field = n.get("field").and_then(Value::str).unwrap_or("");
        let (Some(other), Some(def)) = (other, has(has(kind, "state"), field)) else {
            let detail = vec![
                ("node".into(), Value::s(id)),
                ("field".into(), Value::s(field)),
            ];
            return Outcome::No(self.bad(i, "no_such_field", detail));
        };
        if !self.sees(def.get("audience")) {
            return Outcome::Unknown(self.unknown(i, id, "field", field, false));
        }
        if index_only(Some(other)) {
            return Outcome::Unknown(self.unknown(i, id, "field", field, true));
        }
        let mut value = has(other.get("fields"), field)
            .or(def.get("default"))
            .cloned();
        let at = || {
            vec![
                ("node".into(), Value::s(id)),
                ("field".into(), Value::s(field)),
            ]
        };
        if def.get("type").and_then(Value::str) == Some("timed") {
            match value_at(Some(def), value.as_ref(), self.state.get("now_us")) {
                Ok(v) => value = Some(Value::Int(v)),
                Err(what) => return Outcome::No(self.bad(i, what, at())),
            }
        }
        self.push(
            format!("{id}/field/{}", js_text(def.get("n"))),
            value.clone().unwrap_or(Value::Null),
        );
        let wanted: Obj = ["is", "not", "at_least", "at_most"]
            .into_iter()
            .filter_map(|k| n.get(k).map(|v| (k.to_owned(), v.clone())))
            .collect();
        let ranged = n.get("at_least").is_some() || n.get("at_most").is_some();
        if ranged && int(value.as_ref()).is_none() {
            return Outcome::No(self.bad(i, "not_whole_number", at()));
        }
        let v = value.as_ref();
        let eq = |k| {
            js_eq(
                flag(Some(def), n.get(k)).as_ref(),
                flag(Some(def), v).as_ref(),
            )
        };
        let bound = |k, ge: bool| match (int(v), int(n.get(k))) {
            (Some(x), Some(b)) => {
                if ge {
                    x >= b
                } else {
                    x <= b
                }
            }
            _ => false,
        };
        if (n.get("is").is_none() || eq("is"))
            && (n.get("not").is_none() || !eq("not"))
            && (n.get("at_least").is_none() || bound("at_least", true))
            && (n.get("at_most").is_none() || bound("at_most", false))
        {
            return Outcome::Ok;
        }
        let mut detail = at();
        detail.push(("found".into(), value.unwrap_or(Value::Null)));
        detail.push(("wanted".into(), Value::Obj(wanted)));
        Outcome::No(self.no("field_differs", i, detail, Value::Null))
    }

    fn slot_free(&mut self, n: &Value, i: i128) -> Outcome {
        let args = self.args();
        let mut slot_ref = n.get("slot").cloned();
        let mut arg_name = None;
        if let Some(r @ Value::Obj(_)) = &slot_ref
            && let Some(a) = r.get("arg")
        {
            let name = js_text(Some(a));
            let Some(v) = has(args, &name) else {
                return Outcome::No(self.bad(
                    i,
                    "argument_missing",
                    vec![("arg".into(), a.clone())],
                ));
            };
            slot_ref = Some(v.clone());
            arg_name = Some(name);
        }
        let this_id = self.this_id();
        let (at_node, at_slot) = match &slot_ref {
            Some(Value::Str(s)) => (this_id.clone(), s.clone()),
            Some(o @ Value::Obj(_)) => match (
                o.get("node").and_then(Value::str),
                o.get("slot").and_then(Value::str),
            ) {
                (Some(nd), Some(sl)) => (nd.to_owned(), sl.to_owned()),
                _ => return Outcome::No(self.bad(i, "malformed_slot", vec![])),
            },
            _ => return Outcome::No(self.bad(i, "malformed_slot", vec![])),
        };
        let holder = has(self.nodes(), &at_node);
        let kind = self.entry_of(holder);
        let def = has(has(kind, "slots"), &at_slot);
        let (Some(holder), Some(kind), Some(def)) = (holder, kind, def) else {
            let detail = vec![
                ("node".into(), Value::Str(at_node)),
                ("slot".into(), Value::Str(at_slot)),
            ];
            return Outcome::No(self.bad(i, "no_such_slot", detail));
        };
        if index_only(Some(holder)) {
            return Outcome::Unknown(self.unknown(i, &at_node, "slot", &at_slot, true));
        }
        let count = |name: &str| {
            has(holder.get("slots"), name)
                .and_then(Value::arr)
                .map_or(0, |l| i128::try_from(l.len()).unwrap_or(i128::MAX))
        };
        let most = |d: &Value| whole(d.get("most"));
        let taken = count(&at_slot);
        self.push(format!("{at_node}/slot/{at_slot}"), Value::Int(taken));
        if most(def).is_some_and(|m| taken < m) {
            return Outcome::Ok;
        }
        // The place the actor itself sits or lies in is not taken from it by a form that takes one posture and keeps
        // it, the posture it holds the place in (a sleep asked by a Soul lying in the bed, #7193; not a sit asked
        // lying, #7272): it is where it is.
        let me = self.state.get("actor").and_then(Value::str);
        let form = has(kind.get("forms"), &js_text(self.act.get("form")));
        if at_node == this_id
            && select::held_as_asked(form, def, self.node(self.state.get("actor")))
            && me.is_some_and(|me| {
                has(holder.get("slots"), &at_slot)
                    .and_then(Value::arr)
                    .is_some_and(|l| l.iter().any(|x| x.str() == Some(me)))
            })
        {
            return Outcome::Ok;
        }
        let mut fix = Value::Null;
        if let Some(arg_name) = arg_name {
            // Another of the argument's own choices only, when it lists them (#7036).
            let form = has(kind.get("forms"), &js_text(self.act.get("form")));
            let of = matches!(slot_ref, Some(Value::Str(_)))
                .then(|| has(has(form, "takes"), &arg_name))
                .flatten()
                .and_then(|t| t.get("of"));
            for other in sorted(kind.get("slots")) {
                let Some(d) = has(kind.get("slots"), other) else {
                    continue;
                };
                let full = most(d).is_some_and(|m| count(other) >= m);
                let unlisted = of.is_some_and(|of| !includes(Some(of), &Value::s(other)));
                if other == at_slot
                    || !js_eq(d.get("admits"), def.get("admits"))
                    || full
                    || unlisted
                {
                    continue;
                }
                self.push(format!("{at_node}/slot/{other}"), Value::Int(count(other)));
                let to = if matches!(slot_ref, Some(Value::Str(_))) {
                    Value::s(other)
                } else {
                    Value::object([("node", Value::s(&at_node)), ("slot", Value::s(other))])
                };
                let mut new_args = args
                    .and_then(Value::obj)
                    .map(<[_]>::to_vec)
                    .unwrap_or_default();
                match new_args.iter_mut().find(|(k, _)| *k == arg_name) {
                    Some(e) => e.1 = to,
                    None => new_args.push((arg_name.clone(), to)),
                }
                fix = Value::object([
                    ("form", self.act.get("form").cloned().unwrap_or(Value::Null)),
                    ("args", Value::Obj(new_args)),
                ]);
                break;
            }
        }
        let detail = vec![
            ("node".into(), Value::Str(at_node)),
            ("slot".into(), Value::Str(at_slot)),
        ];
        Outcome::No(self.no("slot_taken", i, detail, fix))
    }

    fn within_reach(&mut self, n: &Value, i: i128, entry: &Value, form: &Value) -> Outcome {
        let args = self.args();
        let Some(name) = resolve(n.get("point"), args) else {
            let arg = has(n.get("point"), "arg").cloned().unwrap_or(Value::Null);
            return Outcome::No(self.bad(i, "argument_missing", vec![("arg".into(), arg)]));
        };
        let steps: &[Value] = form.get("steps").and_then(Value::arr).unwrap_or(&[]);
        // Reach to another thing, in this order (decided 17 Nov): (1) walk-first: a form that walks to the thing
        // first reaches it by that walk, so the need is met when the thing is in the actor's place (the engine
        // walks); (2) else the measured pose: `of` names the thing by a form argument, its point is in its own frame,
        // placed by its `at_mm` in the input (SA #3012); (3) else unknown.
        let of = n.get("of");
        let thing_ref = of.or(n.get("point"));
        let thing_id = match of {
            Some(o @ Value::Obj(_)) => resolve(Some(o), args),
            Some(_) => None,
            None => Some(name.clone()),
        };
        let walks = steps.iter().any(|s| {
            s.get("step").and_then(Value::str) == Some("walk_to")
                && same_ref(s.get("point"), thing_ref)
        });
        let is_thing = thing_id.as_ref().is_some_and(|id| {
            has(self.nodes(), id).is_some()
                && (of.is_some()
                    || (has(entry.get("points"), &name).is_none()
                        && has(entry.get("slots"), &name).is_none()))
        });
        if let (true, Some(id)) = (is_thing, &thing_id) {
            if walks {
                let there = place_of(self.nodes(), id);
                let mine = place_of(self.nodes(), &js_text(self.state.get("actor")));
                self.push(
                    format!("{id}/place"),
                    there.clone().map_or(Value::Null, Value::Str),
                );
                if there.is_some() && there == mine {
                    return Outcome::Ok;
                }
                let fix = Value::object([("step", Value::s("walk_to")), ("thing", Value::s(id))]);
                let detail = vec![("thing".into(), Value::s(id))];
                return Outcome::No(self.no("out_of_reach", i, detail, fix));
            }
            if of.is_none() {
                return Outcome::Unknown(self.unknown(i, id, "field", "at_mm", false));
            }
        }
        // `of` names another thing by a form argument: its point is in its own frame, placed by its `at_mm` in the
        // input. Without `of`, the point is this thing's own.
        let mut owner = entry;
        let mut other: Option<(String, String, &Value)> = None;
        if let Some(of) = of {
            let Some(arg) = of.get("arg").and_then(Value::str) else {
                return Outcome::No(self.bad(i, "malformed_need", vec![]));
            };
            let Some(id) = has(args, arg).map(|v| v.str().map(str::to_owned)) else {
                return Outcome::No(self.bad(
                    i,
                    "argument_missing",
                    vec![("arg".into(), Value::s(arg))],
                ));
            };
            let node = id.as_deref().and_then(|id| has(self.nodes(), id));
            let (Some(id), Some(node), Some(kind)) = (id.clone(), node, self.entry_of(node)) else {
                let shown = id.map_or(Value::Null, Value::Str);
                return Outcome::No(self.bad(i, "no_such_node", vec![("node".into(), shown)]));
            };
            owner = kind;
            other = Some((id, arg.to_owned(), node));
        }
        // #8300: a point on a moving part is where the part has carried it, by the owner's fields as the input gives
        // them (a door's leaf, open): the same posing the world measures by (`kinds::parts::posed`).
        let owner_node = match &other {
            Some((_, _, node)) => Some(*node),
            None => self.node(self.act.get("this")),
        };
        let posed = owner_node.and_then(|node| {
            let fields = node.get("fields");
            crate::kinds::parts::posed(owner, &|f| crate::kinds::parts::words(fields?.get(f)?))
        });
        let owner = posed.as_ref().unwrap_or(owner);
        let place = match has(owner.get("points"), &name) {
            Some(point) => point.get("at_mm"),
            None => has(has(owner.get("slots"), &name), "at_mm"),
        };
        let xyz3 = |p: Option<&Value>| -> Option<Vec<i128>> {
            p.and_then(Value::arr)
                .filter(|p| p.len() == 3)
                .and_then(|p| p.iter().map(|v| whole(Some(v))).collect())
        };
        let Some(place) = xyz3(place) else {
            return Outcome::No(self.bad(
                i,
                "no_such_point",
                vec![("point".into(), Value::Str(name))],
            ));
        };
        // The other thing's pose: missing from the input, or held at an index level only, it is unknown, not no.
        let mut origin = None;
        if let Some((id, _, node)) = &other {
            let Some(at) = xyz3(node.get("at_mm")) else {
                return Outcome::Unknown(self.unknown(i, id, "field", "at_mm", false));
            };
            if index_only(Some(node)) {
                return Outcome::Unknown(self.unknown(i, id, "field", "at_mm", true));
            }
            origin = Some(at);
        }
        let step = steps.iter().find(|s| {
            s.get("step").and_then(Value::str) == Some("move")
                && match &other {
                    None => resolve(s.get("at"), args).as_deref() == Some(&name),
                    Some((_, arg, _)) => {
                        has(s.get("toward"), "arg").and_then(Value::str) == Some(arg.as_str())
                    }
                }
        });
        let Some(mv) = step.and_then(|s| s.get("move")).and_then(Value::str) else {
            return Outcome::No(self.bad(
                i,
                "no_move_at_point",
                vec![("point".into(), Value::Str(name))],
            ));
        };
        let reach = whole(has(has(self.state.get("moves"), mv), "reach_mm")).filter(|r| *r >= 0);
        let Some(reach) = reach else {
            return Outcome::No(self.bad(i, "no_move_reach", vec![("move".into(), Value::s(mv))]));
        };
        let actor_id = js_text(self.state.get("actor"));
        let from = self
            .node(self.state.get("actor"))
            .and_then(|a| a.get("effector_mm"));
        let (Some(from), Some(xyz)) = (from, xyz3(from)) else {
            return Outcome::No(self.bad(i, "no_effector", vec![]));
        };
        self.push(format!("{actor_id}/effector_mm"), from.clone());
        self.push(format!("move/{mv}/reach_mm"), Value::Int(reach));
        if let (Some((id, _, _)), Some(at)) = (&other, &origin) {
            let at = Value::Arr(at.iter().map(|v| Value::Int(*v)).collect());
            self.push(format!("{id}/at_mm"), at);
        }
        let at = origin.unwrap_or_else(|| vec![0, 0, 0]);
        // Each coordinate is within 2^53, so each difference within 2^55, its square within 2^110 and the sum within
        // i128.
        let distance_sq: i128 = (0..3)
            .map(|k| {
                let d = xyz[k] - place[k] - at[k];
                d * d
            })
            .sum();
        if distance_sq <= reach * reach {
            return Outcome::Ok;
        }
        let mut detail = vec![("point".to_owned(), Value::s(&name))];
        let fix = match &other {
            None => Value::object([("step", Value::s("walk_to")), ("point", Value::s(&name))]),
            Some((id, _, _)) => {
                detail.push(("of".into(), Value::s(id)));
                // Walk to the thing's point named `stand` if its kind declares one, else to the point itself.
                let stand = has(owner.get("points"), "stand").is_some();
                Value::object([
                    ("step", Value::s("walk_to")),
                    ("point", Value::s(if stand { "stand" } else { &name })),
                    ("thing", Value::s(id)),
                ])
            }
        };
        detail.push(("move".into(), Value::s(mv)));
        Outcome::No(self.no("out_of_reach", i, detail, fix))
    }

    /// The actor's hands, each read; `Err` names what is wrong. The one list an asker states, so it is capped.
    fn hands(&mut self) -> Result<Vec<(String, Value)>, &'static str> {
        let actor = self.node(self.state.get("actor"));
        let hands: Vec<(String, Value)> = match actor.and_then(|a| a.get("hands")) {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Obj(e)) => e.clone(),
            Some(Value::Arr(a)) if a.len() <= MAX_HANDS => a
                .iter()
                .enumerate()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
            Some(Value::Arr(_)) => return Err("too_many_hands"),
            Some(_) => return Err("too_many_hands"),
        };
        if hands.len() > MAX_HANDS {
            return Err("too_many_hands");
        }
        let mut hands = hands;
        hands.sort_by(|a, b| a.0.cmp(&b.0));
        let actor_id = js_text(self.state.get("actor"));
        for (name, v) in &hands {
            self.push(format!("{actor_id}/hand/{name}"), v.clone());
        }
        Ok(hands)
    }

    fn hand(&mut self, n: &Value, i: i128) -> Outcome {
        let hands = match self.hands() {
            Ok(h) => h,
            Err(what) => return Outcome::No(self.bad(i, what, vec![])),
        };
        if n.get("free") == Some(&Value::Bool(true)) {
            if hands.iter().any(|(_, v)| matches!(v, Value::Null)) {
                return Outcome::Ok;
            }
            let fix = if hands.is_empty() {
                Value::Null
            } else {
                Value::object([("step", Value::s("put"))])
            };
            return Outcome::No(self.no("no_free_hand", i, vec![], fix));
        }
        if n.get("empty") == Some(&Value::Bool(true)) {
            let holding = hands
                .iter()
                .filter(|(_, v)| !matches!(v, Value::Null))
                .count();
            if holding == 0 {
                return Outcome::Ok;
            }
            let holding = i128::try_from(holding).unwrap_or(i128::MAX);
            let detail = vec![("holding".into(), Value::Int(holding))];
            let fix = Value::object([("step", Value::s("put"))]);
            return Outcome::No(self.no("hand_not_empty", i, detail, fix));
        }
        if let Some(kind) = n.get("holds").and_then(Value::str) {
            let holding = hands.iter().any(|(_, v)| {
                v.str().is_some_and(|id| {
                    has(has(self.nodes(), id), "kind").and_then(Value::str) == Some(kind)
                })
            });
            if holding {
                return Outcome::Ok;
            }
            let fix = if hands.is_empty() {
                Value::Null
            } else {
                Value::object([("step", Value::s("take")), ("kind", Value::s(kind))])
            };
            return Outcome::No(self.no(
                "not_holding_kind",
                i,
                vec![("kind".into(), Value::s(kind))],
                fix,
            ));
        }
        Outcome::No(self.bad(i, "malformed_need", vec![]))
    }

    /// The `thing` argument a need is about; `Err` is the refusal for a missing one.
    fn thing_arg(&self, n: &Value, i: i128) -> Result<String, Value> {
        resolve(n.get("thing"), self.args()).ok_or_else(|| {
            let arg = has(n.get("thing"), "arg").cloned().unwrap_or(Value::Null);
            self.bad(i, "argument_missing", vec![("arg".into(), arg)])
        })
    }

    fn held_by_actor(&mut self, n: &Value, i: i128) -> Outcome {
        let named = n.get("thing").is_some();
        let thing = if named {
            match self.thing_arg(n, i) {
                Ok(t) => Value::Str(t),
                Err(v) => return Outcome::No(v),
            }
        } else {
            self.act.get("this").cloned().unwrap_or(Value::Null)
        };
        let hands = match self.hands() {
            Ok(h) => h,
            Err(what) => return Outcome::No(self.bad(i, what, vec![])),
        };
        if hands.iter().any(|(_, v)| strict_eq(v, &thing)) {
            return Outcome::Ok;
        }
        let detail = if named {
            vec![("thing".into(), thing.clone())]
        } else {
            vec![]
        };
        let fix = Value::object([("step", Value::s("take")), ("thing", thing)]);
        Outcome::No(self.no("not_held", i, detail, fix))
    }

    /// This thing is in nobody's hand: read from every node the state gives, so a thing in another Soul's hand is
    /// refused too; only the actor's own hold names a fix.
    fn not_in_hand(&mut self, i: i128) -> Outcome {
        let act: &'a Value = self.act;
        let Some(this) = act.get("this") else {
            return Outcome::Ok;
        };
        for (holder, node) in keyed(self.nodes()) {
            let Some(hand) = keyed(node.get("hands"))
                .into_iter()
                .find(|(_, v)| strict_eq(v, this))
                .map(|(k, _)| k)
            else {
                continue;
            };
            self.push(format!("{holder}/hand/{hand}"), this.clone());
            let mine = self.state.get("actor").and_then(Value::str) == Some(holder.as_str());
            let fix = if mine {
                Value::object([("step", Value::s("put"))])
            } else {
                Value::Null
            };
            let detail = vec![
                ("node".into(), Value::Str(holder)),
                ("hand".into(), Value::Str(hand)),
            ];
            return Outcome::No(self.no("in_hand", i, detail, fix));
        }
        Outcome::Ok
    }

    /// How the thing moves, from its kind's section 18: carried needs that many free hands, pushed needs one Soul.
    fn moves(&mut self, n: &Value, i: i128) -> Outcome {
        let thing = match self.thing_arg(n, i) {
            Ok(t) => t,
            Err(v) => return Outcome::No(v),
        };
        let node = has(self.nodes(), &thing);
        let Some(kind) = self.entry_of(node) else {
            return Outcome::No(self.bad(
                i,
                "no_such_kind",
                vec![("node".into(), Value::s(&thing))],
            ));
        };
        let by = n.get("by").and_then(Value::str);
        let Some(by @ ("carry" | "push")) = by else {
            return Outcome::No(self.bad(i, "malformed_need", vec![]));
        };
        let how = has(kind.get("motion"), "how");
        let kind_name = js_text(has(node, "kind"));
        self.push(
            format!("{kind_name}/motion"),
            how.cloned().unwrap_or(Value::Null),
        );
        let no = |r: &Self, reason: &str, extra: Obj, fix: Value| {
            let mut detail = vec![
                ("thing".into(), Value::s(&thing)),
                ("by".into(), Value::s(by)),
            ];
            detail.extend(extra);
            Outcome::No(r.no(reason, i, detail, fix))
        };
        let how = how.and_then(Value::str).filter(|h| {
            table(&CARRIED, h).is_some() || table(&PUSHED, h).is_some() || *h == "fixed"
        });
        let Some(how) = how else {
            return no(self, "motion_unsaid", vec![], Value::Null);
        };
        let need = table(if by == "carry" { &CARRIED } else { &PUSHED }, how);
        let Some(need) = need else {
            return no(
                self,
                "moves_by",
                vec![("how".into(), Value::s(how))],
                Value::Null,
            );
        };
        if by == "push" {
            if need > 1 {
                let extra = vec![
                    ("how".into(), Value::s(how)),
                    ("souls".into(), Value::Int(need)),
                ];
                return no(self, "needs_souls", extra, Value::Null);
            }
            return Outcome::Ok;
        }
        let hands = match self.hands() {
            Ok(h) => h,
            Err(what) => return Outcome::No(self.bad(i, what, vec![])),
        };
        let free = hands
            .iter()
            .filter(|(_, v)| matches!(v, Value::Null))
            .count();
        if i128::try_from(free).unwrap_or(i128::MAX) >= need {
            return Outcome::Ok;
        }
        let detail = vec![
            ("thing".into(), Value::s(&thing)),
            ("how".into(), Value::s(how)),
            ("hands".into(), Value::Int(need)),
        ];
        Outcome::No(self.no(
            "no_free_hand",
            i,
            detail,
            Value::object([("step", Value::s("put"))]),
        ))
    }

    fn link(&mut self, n: &Value, i: i128, this: &Value, entry: &Value, want: bool) -> Outcome {
        let ty = key_of(n.get("link"));
        let Some(def) = has(entry.get("links"), &ty) else {
            return Outcome::No(self.bad(i, "no_such_link", vec![("link".into(), Value::Str(ty))]));
        };
        let this_id = self.this_id();
        if !self.sees(def.get("audience")) {
            return Outcome::Unknown(self.unknown(i, &this_id, "link", &ty, false));
        }
        if index_only(Some(this)) {
            return Outcome::Unknown(self.unknown(i, &this_id, "link", &ty, true));
        }
        let list = has(this.get("links"), &ty);
        let count = list
            .and_then(Value::arr)
            .map_or(0, |l| i128::try_from(l.len()).unwrap_or(i128::MAX));
        self.push(
            format!("{this_id}/link/{}", js_text(def.get("n"))),
            Value::Int(count),
        );
        let change = if want { "link" } else { "unlink" };
        let meets = |e: &Value| {
            e.get("change").and_then(Value::str) == Some(change)
                && e.get("link").and_then(Value::str) == Some(ty.as_str())
        };
        let fix = if n.get("end").and_then(Value::str) == Some("actor") {
            // Whether the actor is one of the ends (only its author takes a note down; a Soul signs a line once).
            let actor = self.state.get("actor").cloned().unwrap_or(Value::Null);
            if includes(list, &actor) == want {
                return Outcome::Ok;
            }
            // Not on it: linking is a fix only while the link has room; another's place is not this actor's to free.
            if !want || whole(def.get("most")).is_some_and(|m| count < m) {
                self.form_fix(entry, |e, _, _| meets(e), false)
            } else {
                Value::Null
            }
        } else {
            if (count > 0) == want {
                return Outcome::Ok;
            }
            // An unlink that takes the actor off leaves `count - 1` ends: it meets a need for none only when the actor
            // is an end, that leaves none and the link moves to nobody else (`to`); an unlink from all leaves none; one
            // that a later effect links again leaves no fewer.
            let end = self.is_end(Some(ty.as_str())) == Some(true);
            self.form_fix(
                entry,
                |e, f, k| {
                    meets(e)
                        && (want
                            || !relinks(f, k, None)
                                && match e.get("from").and_then(Value::str) {
                                    Some("actor") => e.get("to").is_none() && end && count - 1 <= 0,
                                    _ => true,
                                })
                },
                false,
            )
        };
        let reason = if want { "not_linked" } else { "already_linked" };
        Outcome::No(self.no(
            reason,
            i,
            vec![
                ("link".into(), Value::Str(ty)),
                ("count".into(), Value::Int(count)),
            ],
            fix,
        ))
    }

    /// One end may be linked to at most `most_per` things of this kind under one parent (one signature per guestbook,
    /// one vote per poll), counted on this thing and its siblings: its parent's children of the same kind. A thing
    /// under no parent counts alone. A refusal lists the things that hold the actor (`on`).
    fn most_per(&mut self, n: &Value, i: i128, this: &Value, entry: &Value) -> Outcome {
        let ty = key_of(n.get("link"));
        let Some(def) = has(entry.get("links"), &ty) else {
            return Outcome::No(self.bad(i, "no_such_link", vec![("link".into(), Value::Str(ty))]));
        };
        let most_per = whole(def.get("most_per"));
        let Some(most_per) =
            most_per.filter(|_| def.get("per").and_then(Value::str) == Some("parent"))
        else {
            return Outcome::No(self.bad(i, "malformed_need", vec![]));
        };
        let this_id = self.this_id();
        if !self.sees(def.get("audience")) {
            return Outcome::Unknown(self.unknown(i, &this_id, "link", &ty, false));
        }
        if index_only(Some(this)) {
            return Outcome::Unknown(self.unknown(i, &this_id, "link", &ty, true));
        }
        let me = self.act.get("this").cloned().unwrap_or(Value::Null);
        let nodes = keyed(self.nodes());
        let parent = nodes
            .iter()
            .find(|(_, p)| includes(p.get("children"), &me))
            .map(|(_, p)| *p);
        let kind = this.get("kind");
        let mut siblings: Vec<String> = match parent {
            None => vec![this_id.clone()],
            Some(p) => p
                .get("children")
                .and_then(Value::arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(Value::str)
                .filter(|id| has(self.nodes(), id).is_some_and(|c| js_eq(c.get("kind"), kind)))
                .map(str::to_owned)
                .collect(),
        };
        if siblings.len() > MAX_SIBLINGS {
            return Outcome::No(self.bad(i, "too_many_children", vec![]));
        }
        siblings.sort();
        let actor = self.state.get("actor").cloned().unwrap_or(Value::Null);
        let mut on = Vec::new();
        for id in siblings {
            let ends = has(has(has(self.nodes(), &id), "links"), &ty);
            let count = ends
                .and_then(Value::arr)
                .map_or(0, |l| i128::try_from(l.len()).unwrap_or(i128::MAX));
            self.push(
                format!("{id}/link/{}", js_text(def.get("n"))),
                Value::Int(count),
            );
            if includes(ends, &actor) {
                on.push(Value::Str(id));
            }
        }
        if i128::try_from(on.len()).unwrap_or(i128::MAX) < most_per {
            return Outcome::Ok;
        }
        let fix = if in_slice(&on, &me) {
            self.form_fix(
                entry,
                |e, f, k| {
                    e.get("change").and_then(Value::str) == Some("unlink")
                        && e.get("link").and_then(Value::str) == Some(ty.as_str())
                        && !relinks(f, k, None)
                        && (e.get("from").and_then(Value::str) != Some("actor")
                            || (e.get("to").is_none()
                                && i128::try_from(on.len()).unwrap_or(i128::MAX) - 1 < most_per))
                },
                false,
            )
        } else {
            Value::Null
        };
        let detail = vec![
            ("link".into(), Value::s(&ty)),
            ("most_per".into(), Value::Int(most_per)),
            ("on".into(), Value::Arr(on)),
        ];
        Outcome::No(self.no("already_linked", i, detail, fix))
    }

    /// `room`: every amount the form moves has room where it lands (SA-F2b): a pour never overflows. `enough`: every
    /// amount the form asks is there to give, so a pour of three units from a pitcher holding two is refused.
    fn transfers(&mut self, i: i128, form: &Value, enough: bool) -> Outcome {
        let effects: Vec<&Value> = form
            .get("effects")
            .and_then(Value::arr)
            .unwrap_or(&[])
            .iter()
            .filter(|e| e.get("change").and_then(Value::str) == Some("transfer"))
            .collect();
        if effects.is_empty() {
            return Outcome::No(self.bad(i, "no_transfer", vec![]));
        }
        let this_id = self.this_id();
        for e in effects {
            let m = match measure(
                self.kinds,
                self.nodes(),
                &this_id,
                self.args(),
                e,
                self.state.get("now_us"),
            ) {
                Ok(m) => m,
                Err((what, detail)) => return Outcome::No(self.bad(i, what, detail)),
            };
            for (node, def) in [(&m.from, m.from_def), (&m.into, m.into_def)] {
                let n = has(self.nodes(), node);
                if !self.sees(audience_of(self.entry_of(n), &m.field, Some(def))) {
                    return Outcome::Unknown(self.unknown(i, node, "field", &m.field, false));
                }
                if index_only(n) {
                    return Outcome::Unknown(self.unknown(i, node, "field", &m.field, true));
                }
            }
            self.push(
                format!("{}/field/{}", m.from, js_text(m.from_def.get("n"))),
                Value::Int(m.there),
            );
            self.push(
                format!("{}/field/{}", m.into, js_text(m.into_def.get("n"))),
                Value::Int(m.held),
            );
            if !enough
                && let Some(room) = m.room
                && m.moved > room
            {
                let detail = vec![
                    ("node".into(), Value::Str(m.into.clone())),
                    ("field".into(), Value::Str(m.into_field.clone())),
                    ("room".into(), Value::Int(room)),
                    ("amount".into(), Value::Int(m.moved)),
                ];
                return Outcome::No(self.no("no_room", i, detail, Value::Null));
            }
            if enough && m.moved < m.asked {
                let detail = vec![
                    ("node".into(), Value::Str(m.from.clone())),
                    ("field".into(), Value::Str(m.field.clone())),
                    ("has".into(), Value::Int(m.moved)),
                    ("amount".into(), Value::Int(m.asked)),
                ];
                return Outcome::No(self.no("not_enough", i, detail, Value::Null));
            }
        }
        Outcome::Ok
    }

    /// The `fields` list of a `sum` or `any` need, when it names two or more.
    fn field_list(n: &Value) -> Option<&[Value]> {
        n.get("fields")
            .and_then(Value::arr)
            .filter(|f| f.len() >= 2)
    }

    /// The sum of int fields of this kind (a well whose portions are kept in two fields). With `after_moves`, each
    /// field as this form's transfers would leave it, measured as the `room` need measures them.
    fn sum(&mut self, n: &Value, i: i128, this: &Value, entry: &Value, form: &Value) -> Outcome {
        let Some(fields) = Self::field_list(n) else {
            return Outcome::No(self.bad(i, "malformed_need", vec![]));
        };
        let this_id = self.this_id();
        let mut total: i128 = 0;
        for f in fields {
            let field = js_text(Some(f));
            let def = has(entry.get("state"), &field)
                .filter(|d| d.get("type").and_then(Value::str) == Some("int"));
            let Some(def) = def else {
                return Outcome::No(self.bad(
                    i,
                    "no_such_field",
                    vec![("field".into(), f.clone())],
                ));
            };
            if !self.sees(def.get("audience")) {
                return Outcome::Unknown(self.unknown(i, &this_id, "field", &field, false));
            }
            if index_only(Some(this)) {
                return Outcome::Unknown(self.unknown(i, &this_id, "field", &field, true));
            }
            let value = has(this.get("fields"), &field).or(def.get("default"));
            let Some(v) = whole(value) else {
                return Outcome::No(self.bad(
                    i,
                    "not_whole_number",
                    vec![("field".into(), f.clone())],
                ));
            };
            self.push(
                format!("{this_id}/field/{}", js_text(def.get("n"))),
                Value::Int(v),
            );
            total += v;
        }
        let after_moves = n.get("after_moves") == Some(&Value::Bool(true));
        if after_moves {
            let effects = form.get("effects").and_then(Value::arr).unwrap_or(&[]);
            for e in effects
                .iter()
                .filter(|e| e.get("change").and_then(Value::str) == Some("transfer"))
            {
                let m = match measure(
                    self.kinds,
                    self.nodes(),
                    &this_id,
                    self.args(),
                    e,
                    self.state.get("now_us"),
                ) {
                    Ok(m) => m,
                    Err((what, detail)) => return Outcome::No(self.bad(i, what, detail)),
                };
                if m.from == this_id && in_slice(fields, &Value::s(&m.field)) {
                    total -= m.moved;
                }
                if m.into == this_id && in_slice(fields, &Value::s(&m.into_field)) {
                    total += m.moved * m.scale;
                }
            }
        }
        let wanted: Obj = ["at_least", "at_most"]
            .into_iter()
            .filter_map(|k| n.get(k).map(|v| (k.to_owned(), v.clone())))
            .collect();
        if wanted.is_empty() || wanted.iter().any(|(_, v)| whole(Some(v)).is_none()) {
            return Outcome::No(self.bad(i, "malformed_need", vec![]));
        }
        let ok = |k: &str, ge: bool| {
            whole(n.get(k)).is_none_or(|b| if ge { total >= b } else { total <= b })
        };
        if ok("at_least", true) && ok("at_most", false) {
            return Outcome::Ok;
        }
        let mut detail = vec![
            ("fields".into(), Value::Arr(fields.to_vec())),
            ("found".into(), Value::Int(total)),
            ("wanted".into(), Value::Obj(wanted)),
        ];
        if after_moves {
            detail.push(("after_moves".into(), Value::Bool(true)));
        }
        Outcome::No(self.no("field_differs", i, detail, Value::Null))
    }

    /// At least one of two or more fields of this kind is not a value (sand not yet smooth everywhere). A refusal lists
    /// every field's value; its fix is a form that sets one of them to another value, where the data offers one.
    fn any(&mut self, n: &Value, i: i128, this: &Value, entry: &Value) -> Outcome {
        let (Some(fields), Some(not)) = (Self::field_list(n), n.get("not")) else {
            return Outcome::No(self.bad(i, "malformed_need", vec![]));
        };
        let this_id = self.this_id();
        let mut found = Vec::new();
        let mut differs = false;
        for f in fields {
            let field = js_text(Some(f));
            let def = has(entry.get("state"), &field)
                .filter(|d| d.get("type").and_then(Value::str) != Some("timed"));
            let Some(def) = def else {
                return Outcome::No(self.bad(
                    i,
                    "no_such_field",
                    vec![("field".into(), f.clone())],
                ));
            };
            if !self.sees(def.get("audience")) {
                return Outcome::Unknown(self.unknown(i, &this_id, "field", &field, false));
            }
            if index_only(Some(this)) {
                return Outcome::Unknown(self.unknown(i, &this_id, "field", &field, true));
            }
            let value = has(this.get("fields"), &field).or(def.get("default"));
            self.push(
                format!("{this_id}/field/{}", js_text(def.get("n"))),
                value.cloned().unwrap_or(Value::Null),
            );
            found.push(value.cloned().unwrap_or(Value::Null));
            if !js_eq(
                flag(Some(def), value).as_ref(),
                flag(Some(def), Some(not)).as_ref(),
            ) {
                differs = true;
            }
        }
        if differs {
            return Outcome::Ok;
        }
        let state = entry.get("state");
        let fix = self.form_fix(
            entry,
            |e, _, _| {
                let Some(field) = e.get("field").and_then(Value::str) else {
                    return false;
                };
                let def = has(state, field);
                e.get("change").and_then(Value::str) == Some("set")
                    && in_slice(fields, &Value::s(field))
                    && e.get("by").is_none()
                    && !matches!(
                        e.get("to"),
                        Some(Value::Null | Value::Arr(_) | Value::Obj(_))
                    )
                    && !js_eq(
                        flag(def, e.get("to")).as_ref(),
                        flag(def, Some(not)).as_ref(),
                    )
            },
            false,
        );
        let detail = vec![
            ("fields".into(), Value::Arr(fields.to_vec())),
            ("found".into(), Value::Arr(found)),
            ("wanted".into(), Value::object([("not", not.clone())])),
        ];
        Outcome::No(self.no("field_differs", i, detail, fix))
    }
}

/// Runs every case of `doc` (`{"kinds": {...}, "cases": [{name, act, state, asker}, ...]}`) and answers one line a
/// case: its name, a tab and its verdict as JSON. The native test and the WASM build in Node both run it on the same
/// text, so equal output is equal verdicts. A doc that is not JSON answers one line naming why.
#[cfg_attr(
    all(target_arch = "wasm32", not(feature = "checker")),
    wasm_bindgen::prelude::wasm_bindgen
)]
pub fn rules_run(doc: &str) -> String {
    let doc = match json::parse(doc) {
        Ok(d) => d,
        Err(e) => return format!("not json: {e}\n"),
    };
    let kinds = doc.get("kinds");
    let mut out = String::new();
    for c in doc.get("cases").and_then(Value::arr).unwrap_or(&[]) {
        let verdict = decide_parts(kinds, c.get("act"), c.get("state"), c.get("asker"));
        out.push_str(&js_text(c.get("name")));
        out.push('\t');
        out.push_str(&verdict.to_json());
        out.push('\n');
    }
    out
}

/// Decides one input given as JSON text and answers the verdict as JSON text.
#[cfg_attr(
    all(target_arch = "wasm32", not(feature = "checker")),
    wasm_bindgen::prelude::wasm_bindgen
)]
pub fn rules_decide(input: &str) -> String {
    match json::parse(input) {
        Ok(v) => decide(&v).to_json(),
        Err(_) => decide(&Value::Null).to_json(),
    }
}

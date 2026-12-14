//! The opt-in that gives an activity's members their steps: test copies of an entry opt in before a shipped
//! entry does.
use super::*;

fn obj(v: &mut json::Value) -> &mut Vec<(String, json::Value)> {
    match v {
        json::Value::Obj(o) => o,
        _ => panic!("an object"),
    }
}
pub(super) fn set(v: &mut json::Value, key: &str, value: json::Value) {
    let o = obj(v);
    if let Some((_, old)) = o.iter_mut().find(|(k, _)| k == key) {
        *old = value;
    } else {
        o.push((key.into(), value));
    }
}

/// The entry opt-in is hashed state, like crew sizes. Test copies opt in before the shipped entry changes.
pub(super) fn work(e: &mut json::Value, mode: &str) {
    let field = json::parse(&format!(r#"{{"n":61,"type":"enum","values":["none","assembly","moves"],"default":"{mode}","audience":{{"rule":"everyone"}}}}"#)).unwrap();
    if e.get("state").is_none() {
        set(e, "state", json::Value::Obj(Vec::new()));
    }
    let state = &mut obj(e).iter_mut().find(|(k, _)| k == "state").unwrap().1;
    set(state, "member_steps", field);
}

/// Stop the test clock on the first admission tick, before a child can take the stock.
/// The parent marker, both joins and start commit together.
pub(super) fn at_child(w: &Seeded, parent: Id, seconds: u64) -> Id {
    use replica::effects::{Body, Change};
    use worldd::engine::steps::F_MEMBER_ACTIVITY;

    let from = world_tick(w);
    loop {
        if let Some(id) = logged(w).iter().flat_map(|p| &p.effects).find_map(|e| {
            let Body::Changes(cs) = &e.body else {
                return None;
            };
            cs.iter().find_map(|c| match &c.change {
                Change::Set {
                    node, field, to, ..
                } if *field == F_MEMBER_ACTIVITY && *to == parent.to_value() => Some(*node),
                _ => None,
            })
        }) {
            return id;
        }
        assert!(world_since(w, from) < Duration::from_secs(seconds));
        pass(w, Duration::from_micros(TICK_US as u64));
    }
}

pub(super) fn tracks(
    w: &Seeded,
    part: Id,
    by: (Actor, replica::effects::Cause),
) -> (Vec<String>, Id) {
    let mut phases = Vec::new();
    let mut last = None;
    for e in logged(w).iter().flat_map(|p| &p.effects) {
        for v in e.events.iter().flatten() {
            if v.name.as_str() != "souls:carry-track" || v.fields[&2] != part.to_value() {
                continue;
            }
            let Value::Text(n) = &v.fields[&3] else {
                panic!()
            };
            let word = n.as_str().strip_prefix("souls:").unwrap();
            if matches!(
                word,
                "lift" | "set-down" | "raise" | "raised" | "fit" | "fitted"
            ) {
                assert_eq!((e.envelope.actor, e.envelope.cause), by);
                let id = replica::effects::read_id(&v.fields[&1]).unwrap();
                if last.is_some() && word != "raise" {
                    assert_eq!(last, Some(id));
                }
                last = Some(id);
                phases.push(n.as_str().to_owned());
            }
        }
    }
    (phases, last.unwrap())
}

/// Only this sequence can explain a temporary shortage after the second support seats.
/// The two people who raised it still have both grips until one can actually leave.
#[derive(Clone, Default)]
pub(super) struct SupportRelease {
    first: Option<(Id, Id)>,
    child: Option<Id>,
    raising: Option<Id>,
    phase: Release,
}

#[derive(Clone, Default, PartialEq)]
enum Release {
    #[default]
    Idle,
    Raised(i64),
    Waiting,
    BothHeld,
    Left,
    OneHeld(i64),
    Cleared,
}

impl SupportRelease {
    pub(super) fn cleared(&self) -> bool {
        self.phase == Release::Cleared
    }

    /// True only for the specific parent wait. A caller accepting it must check cleared()
    /// as well. Observe each effect in order, including the first holder's grips.
    pub(super) fn observe(
        &mut self,
        e: &replica::effects::Effect,
        parent: Id,
        members: &[replica::activity::Member],
    ) -> Result<bool, &'static str> {
        use Release::*;
        use replica::effects::{Body, Cause, Change, read_id};
        use sim::activity::carry::grips;
        use worldd::engine::steps::F_MEMBER_ACTIVITY;
        // The first member holds the far frame. The second and third raise the near
        // frame. The fourth is free throughout and needs the third for the beam.
        let [first, second, spare, _] = members else {
            return Ok(false);
        };
        let env = e.envelope;
        let by = |m: &replica::activity::Member| {
            (env.actor, env.cause) == (Actor::Soul(m.soul), Cause::Intent(m.intent))
        };
        let active = !matches!(self.phase, Idle | Cleared);
        if let OneHeld(at) = self.phase
            && env.at > at + TICK_US
        {
            return Err("crew wait persisted after release");
        }
        if let Body::Changes(changes) = &e.body {
            for c in changes {
                if let Change::Set {
                    node,
                    field: F_MEMBER_ACTIVITY,
                    to,
                    ..
                } = &c.change
                    && *to == parent.to_value()
                {
                    if active {
                        return Err("new assignment before release and clear");
                    }
                    if by(second) {
                        self.raising = None;
                        self.child = Some(*node);
                    }
                }
            }
        }
        let mut temporary = false;
        for v in e.events.iter().flatten() {
            let fields = &v.fields;
            let active = !matches!(self.phase, Idle | Cleared);
            let child = Some(env.node) == self.child;
            match v.name.as_str() {
                grips::GRIPS => {
                    let h = grips::Holds::read(&Value::Map(fields.clone())).unwrap();
                    let bodies = h.holds.iter().map(|g| g.body).collect::<Vec<_>>();
                    let pair = bodies == [second.body, spare.body];
                    let support = (env.node, h.load);
                    if active {
                        // Between raised and the explicit clear, only the second crew's
                        // interpolation, hold and actual grip release are expected.
                        if !child
                            || fields[&1] != env.node.to_value()
                            || self.raising != Some(h.load)
                        {
                            return Err("support changed during release");
                        }
                        self.phase = match (&self.phase, h.phase.as_str()) {
                            (Raised(_) | Waiting, "souls:raise") if pair && by(second) => continue,
                            (Waiting, grips::HELD) if pair && by(second) => BothHeld,
                            (Left, grips::HELD) if bodies == [second.body] && by(spare) => {
                                OneHeld(env.at)
                            }
                            _ => return Err("unexpected holder transition"),
                        };
                    } else if self.phase == Idle {
                        if h.phase == grips::HELD && bodies == [first.body] {
                            if self.first.is_some_and(|p| p != support) {
                                return Err("first support replaced");
                            }
                            self.first = Some(support);
                        } else if self
                            .first
                            .is_some_and(|(a, l)| env.node == a || h.load == l)
                        {
                            self.first = None;
                        }
                        if child && h.phase == "souls:raise" {
                            if !pair
                                || !by(second)
                                || self.raising.is_some_and(|l| l != h.load)
                                || fields[&1] != env.node.to_value()
                                || self.first.is_none()
                            {
                                return Err("unexpected raising crew or load");
                            }
                            self.raising = Some(h.load);
                        }
                    }
                }
                "souls:carry-track" => {
                    let Value::Text(word) = &fields[&3] else {
                        return Err("bad track phase");
                    };
                    // A stalled finishing hold may still be followed by a HELD record.
                    if fields.contains_key(&6) || word.as_str() == "souls:raise-held" {
                        return Err("carry track refused");
                    }
                    if active {
                        return Err("unexpected track before release and clear");
                    }
                    if child && self.phase == Idle && word.as_str() == "souls:raised" {
                        if !by(second)
                            || fields[&1] != env.node.to_value()
                            || self.raising != Some(read_id(&fields[&2]).unwrap())
                            || self.first.is_none()
                        {
                            return Err("wrong completed raise");
                        }
                        self.phase = Raised(env.at);
                    }
                }
                "souls:activity-left" if child && active => {
                    if self.phase != BothHeld || !by(spare) {
                        return Err("wrong member released");
                    }
                    self.phase = Left;
                }
                "souls:member-waiting" if active => {
                    if env.node != parent
                        || fields[&1] != parent.to_value()
                        || (env.actor, env.cause) != (Actor::World, Cause::World)
                    {
                        return Err("wrong wait authority");
                    }
                    let Value::Bytes(reason) = &fields[&2] else {
                        return Err("bad wait reason");
                    };
                    if self.phase == Raised(env.at - TICK_US) && reason == b"member.crew-missing" {
                        self.phase = Waiting;
                        temporary = true;
                    } else {
                        if !reason.is_empty() || self.phase != OneHeld(env.at - TICK_US) {
                            return Err("expected immediate crew wait clear");
                        }
                        self.phase = Cleared;
                    }
                }
                "souls:activity-left"
                | "souls:activity-started"
                | "souls:activity-joined"
                | "souls:activity-proposed"
                | "souls:member-step"
                    if active =>
                {
                    return Err("member worked before release and clear");
                }
                _ => {}
            }
        }
        Ok(temporary)
    }
}

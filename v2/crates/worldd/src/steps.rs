//! Steps authorized by a current activity membership. The next step is read from the world and its entry;
//! a member's join remains the cause of each world-authored move until that member leaves.
use super::*;
use replica::effects::Change;

/// A current member's admitted destination, always bearing that member's original join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Walk {
    pub activity: Id,
    pub body: Id,
    pub soul: Id,
    pub join: Id,
    pub node: Id,
    pub point: Vec3,
    pub facing: replica::pose::Quat,
    pub crew: bool,
    pub heading: Option<[i64; 2]>,
}

impl Engine {
    /// Only a currently authorized construction approach opts into exact follower arrival.
    pub(crate) fn member_follow_arrival(
        &self,
        tree: &Tree,
        c: &Controller,
        town: &mut sim::walk::town::Town,
        crew: Id,
        leader: Id,
        walker: Id,
    ) -> bool {
        let Some(carry) = self
            .carries
            .get(&crew)
            .filter(|x| !x.lifting() && !x.lowering())
        else {
            return false;
        };
        let Some(parent) = parent_activity(tree, crew) else {
            return false;
        };
        let Some((_, kind, parents)) = self.activities.memberships().find(|(a, _, _)| *a == parent)
        else {
            return false;
        };
        if self.member_mode(kind) != Some("assembly") || pending_member_leave(tree, crew).is_some()
        {
            return false;
        }
        let Some(members) = self.activities.members(crew) else {
            return false;
        };
        if members.first().is_none_or(|m| m.body != leader)
            || !members.iter().any(|m| m.body == walker)
            || members.iter().any(|m| {
                !parents
                    .iter()
                    .any(|p| p.body == m.body && p.intent == m.intent)
            })
        {
            return false;
        }
        let Some(holds) = holds_on(tree, crew) else {
            return false;
        };
        if holds.phase != grips::CARRY
            || holds.load != carry.board
            || holds.holds.len() != members.len()
            || members
                .iter()
                .any(|m| !holds.holds.iter().any(|h| h.body == m.body))
            || goal_of(tree, crew).is_none()
        {
            return false;
        }
        let Some((p, q)) = self
            .asm
            .as_ref()
            .and_then(|a| a.approaches.get(&crew))
            .copied()
        else {
            return self.member_raise_follow_arrival(tree, c, town, crew, leader);
        };
        let Ok(off) = q.rotate(Vec3::new(carry.span / 2, 0, 0)) else {
            return false;
        };
        let Ok((ground, feet)) = stands(c, leader) else {
            return false;
        };
        let target = Vec3::new(p.x + off.x, p.y - carry.load.carried, p.z + off.z);
        // Ordinary Walk preserves the raw point in open-ground passage clearance.
        // That endpoint is not certified by level_under; retain ordinary Follow there.
        if town.passage_at(town.ground, target).is_some() {
            return false;
        }
        let Ok(view) = town.view_for(leader) else {
            return false;
        };
        // Resolve through the same native endpoint lookup as Bodies::ground_point.
        let Some((node, point)) = c
            .body(leader)
            .and_then(|body| view.level_under(body, target))
        else {
            return false;
        };
        ground == carry.ground
            && node == ground
            && feet == point
            && !c.carried(leader)
            && c.input(leader).is_some_and(|i| i.velocity == Vec3::ZERO)
            && c.body(leader).is_some_and(|b| b.linear == Vec3::ZERO)
    }

    /// A raise's approach uses ordinary Walk arrival for its leader, then the existing exact
    /// Follow for the other carrier. Otherwise a sub-centimetre follower residual can leave
    /// the load outside its lay while the leader is already inside the Walk arrival boundary.
    /// Called only after the parent, original joins and actual carry holds were checked above.
    fn member_raise_follow_arrival(
        &self,
        tree: &Tree,
        c: &Controller,
        town: &mut sim::walk::town::Town,
        crew: Id,
        leader: Id,
    ) -> bool {
        let Some(carry) = self.carries.get(&crew) else {
            return false;
        };
        let Some((plan, place)) = goal_of(tree, crew) else {
            return false;
        };
        let Some(node) = tree.handle(carry.board).and_then(|h| tree.node(h)) else {
            return false;
        };
        let Some(spec) = self.raise_specs.get(plain(node.kind().as_str())).copied() else {
            return false;
        };
        let Ok((ground, feet)) = stands(c, leader) else {
            return false;
        };
        let Ok(lay) = self.member_raise_lay(tree, ground, plan, place, node.kind().as_str(), spec)
        else {
            return false;
        };
        let Ok((center, facing)) = carry.load.lying(lay) else {
            return false;
        };
        let Ok(offset) = facing.rotate(Vec3::new(carry.span / 2, 0, 0)) else {
            return false;
        };
        let target = Vec3::new(center.x + offset.x, 0, center.z + offset.z);
        // Keep the existing ordinary Walk boundary. Its actual supported stopping point
        // anchors Follow's final station; no body is moved or given a synthetic endpoint here.
        ground == carry.ground
            && apart(feet, target) <= skills::route::AT_SPOT
            && town.passage_at(town.ground, feet).is_none()
            && !c.carried(leader)
            && c.input(leader).is_some_and(|i| i.velocity == Vec3::ZERO)
            && c.body(leader).is_some_and(|b| b.linear == Vec3::ZERO
                && matches!(b.pose.support, replica::pose::Support::Surface { surface, height: 0 } if surface == ground))
    }

    /// Read this tick's already written effects as well as the committed world, without a second world state.
    pub(crate) fn member_tree(&self, live: &Tree) -> R<Tree> {
        let mut tree = live.frozen();
        for original in &self.out {
            let mut e = original.clone();
            e.envelope.sequence = tree.next();
            let part = replica::effects::Part::of_effects(self.header.hash().to_bytes(), vec![e])?;
            tree.apply(&self.header, &part)?;
        }
        Ok(tree)
    }

    pub(crate) fn member_walk_said(&mut self, live: &Tree, w: &Walk, now: Micros) -> R<()> {
        let mut tree = self.member_tree(live)?;
        self.activities.next = tree.next();
        self.activities.member_step(
            &mut tree,
            Ask {
                soul: w.soul,
                intent: w.join,
                at: now,
            },
            w.activity,
            w.body,
            "souls:walk",
            w.node,
            Some(w.point),
        )?;
        self.collect(None);
        Ok(())
    }

    pub(crate) fn member_activities(&self) -> BTreeSet<Id> {
        self.activities
            .memberships()
            .filter(|(_, kind, _)| self.member_mode(kind) == Some("moves"))
            .map(|(id, _, _)| id)
            .collect()
    }

    pub(crate) fn member_places(&mut self, c: &Controller) -> Vec<Walk> {
        let owned = self.member_activities();
        self.activities
            .pending_places(|b| {
                c.body(b)
                    .map(|m| (sim::index::place_of(m).0, m.pose.position))
            })
            .into_iter()
            .filter(|p| owned.contains(&p.0))
            .filter_map(|(activity, body, soul, node, point, facing)| {
                let join = self
                    .activities
                    .members(activity)?
                    .iter()
                    .find(|m| m.body == body)?
                    .intent;
                Some(Walk {
                    activity,
                    body,
                    soul,
                    join,
                    node,
                    point,
                    facing,
                    crew: false,
                    heading: None,
                })
            })
            .collect()
    }

    /// The opt-in belongs to the hashed entry's state, never to an engine kind or role name.
    pub(crate) fn member_mode(&self, kind: &Name) -> Option<&str> {
        let name = plain(kind.as_str()).strip_suffix("_activity")?;
        self.entries
            .obj()?
            .iter()
            .find(|(k, _)| k == name)?
            .1
            .get("state")?
            .get("member_steps")?
            .get("default")?
            .str()
    }

    pub(super) fn start_member_moves(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        now: Micros,
        tree: &mut Option<Tree>,
    ) {
        let ready: Vec<_> = self
            .activities
            .memberships()
            .filter(|(id, kind, _)| {
                !self.activities.started(*id) && self.member_mode(kind) == Some("moves")
            })
            .filter_map(|(id, _, members)| members.first().map(|m| (id, m.soul, m.intent)))
            .collect();
        for (activity, soul, intent) in ready {
            let tr = tree.get_or_insert_with(|| live.frozen());
            self.activities.next = tr.next();
            // Existing admission decides whether the listed roles and their resources are ready.
            let _ = self.activities.start(
                tr,
                c,
                Ask {
                    soul,
                    intent,
                    at: now,
                },
                activity,
            );
        }
    }
}

/// An idle member may only use an existing carrier's actual feet, never a generated stand point.
fn idle_clearance_walk(
    activity: Id,
    member: &replica::activity::Member,
    ground: Id,
    at: Vec3,
    feet: &[Vec3],
    inside: &dyn Fn(Vec3) -> R<bool>,
    walkable: &dyn Fn(Vec3) -> bool,
) -> R<Option<Walk>> {
    if !inside(at)? {
        return Ok(None);
    }
    for point in feet {
        if !inside(*point)? && apart(at, *point) > skills::route::AT_SPOT && walkable(*point) {
            return Ok(Some(Walk {
                activity,
                body: member.body,
                soul: member.soul,
                join: member.intent,
                node: ground,
                point: *point,
                facing: sim::controller::facing_toward(at, *point)
                    .unwrap_or(replica::pose::Quat::IDENTITY),
                crew: false,
                heading: None,
            }));
        }
    }
    Err(refusal(
        "member.clearance-waiting",
        format!(
            "{} has no clear reachable carrier position",
            show(member.body)
        ),
    ))
}

/// The parent activity whose live memberships authorize an ordinary working crew. This is provenance, not progress.
pub const F_MEMBER_ACTIVITY: u64 = 158;
/// An explicit leave waiting for safe support: intent, Soul, body, original leave target (parent or child).
/// No motion phase is stored: recovery reads the real part and crew.
pub const F_MEMBER_LEAVE: u64 = 154;

/// Receipt context for an accepted safe leave, kept with its physical request across checkpoints.
pub const F_MEMBER_LEAVE_ANSWER: u64 = 155;

/// Version 1: [version, [[original four leave IDs, exact answer context], ...]], ordered by intent.
/// Separate from the standing holder's singular request; only physically necessary pending leaves are kept.
pub const F_PARKED_LEAVES: u64 = 157;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingLeaveAnswer {
    pub intent: Id,
    pub body: Id,
    pub key: Vec<u8>,
    pub request: replica::intents::Intent,
}

fn leave_answer_refusal() -> Refusal {
    refusal(
        "member.leave-answer-context",
        "pending leave lacks its matching accepted answer context",
    )
}

fn leave_answer_matches(answer: &PendingLeaveAnswer, ids: &[Value]) -> bool {
    let [intent, soul, body, target] = ids else {
        return false;
    };
    read_id(intent).ok() == Some(answer.intent)
        && read_id(body).ok() == Some(answer.body)
        && read_id(soul)
            .ok()
            .is_some_and(|soul| answer.request.actor == Actor::Soul(soul))
        && read_id(target).ok().is_some_and(|target| {
            answer.request.target == Some(replica::intents::Target::Node(target))
        })
        && answer.request.verb.as_str() == "activity:leave"
        && answer.request.body.is_none()
        && answer.request.parameters.is_empty()
        && !answer.key.is_empty()
}

impl PendingLeaveAnswer {
    fn value(&self) -> Value {
        Value::Array(vec![
            self.intent.to_value(),
            self.body.to_value(),
            Value::Bytes(self.key.clone()),
            self.request.to_value(),
        ])
    }

    fn read(value: &Value) -> R<Self> {
        let Value::Array(values) = value else {
            return Err(leave_answer_refusal());
        };
        let [intent, body, Value::Bytes(key), request] = values.as_slice() else {
            return Err(leave_answer_refusal());
        };
        let bytes = replica::encode::encode(request).map_err(|_| leave_answer_refusal())?;
        Ok(Self {
            intent: read_id(intent)?,
            body: read_id(body)?,
            key: key.clone(),
            request: replica::intents::Intent::read(&bytes)?,
        })
    }
}

fn leave_ids(act: &Act) -> Vec<Value> {
    vec![
        act.id.to_value(),
        act.soul.to_value(),
        act.body.to_value(),
        act.target.unwrap().to_value(),
    ]
}

fn leave_from_ids(ids: &[Value]) -> R<Act> {
    let [intent, soul, body, target] = ids else {
        return Err(leave_answer_refusal());
    };
    Ok(Act {
        id: read_id(intent)?,
        soul: read_id(soul)?,
        body: read_id(body)?,
        target: Some(read_id(target)?),
        verb: Verb::Leave,
        params: BTreeMap::new(),
    })
}

fn parked_value(records: &[(Act, Value)]) -> Value {
    Value::Array(vec![
        Value::Uint(1),
        Value::Array(
            records
                .iter()
                .map(|(act, answer)| {
                    Value::Array(vec![Value::Array(leave_ids(act)), answer.clone()])
                })
                .collect(),
        ),
    ])
}

fn read_parked_shape(value: &Value) -> R<Vec<(Act, Value)>> {
    let Value::Array(top) = value else {
        return Err(leave_answer_refusal());
    };
    let [Value::Uint(1), Value::Array(records)] = top.as_slice() else {
        return Err(leave_answer_refusal());
    };
    let mut out = Vec::new();
    let mut previous = None;
    for record in records {
        let Value::Array(pair) = record else {
            return Err(leave_answer_refusal());
        };
        let [Value::Array(ids), answer] = pair.as_slice() else {
            return Err(leave_answer_refusal());
        };
        let act = leave_from_ids(ids)?;
        if previous.is_some_and(|id| id >= act.id) {
            return Err(leave_answer_refusal());
        }
        previous = Some(act.id);
        out.push((act, answer.clone()));
    }
    Ok(out)
}

// Only the acceptance writer may fill transient empty contexts. Recovery must validate every stored authority.
fn read_parked(value: &Value) -> R<Vec<(Act, Value)>> {
    let records = read_parked_shape(value).map_err(|_| leave_answer_refusal())?;
    for (act, context) in &records {
        let answer = PendingLeaveAnswer::read(context).map_err(|_| leave_answer_refusal())?;
        if !leave_answer_matches(&answer, &leave_ids(act)) {
            return Err(leave_answer_refusal());
        }
    }
    Ok(records)
}

pub(super) fn parked_leaves(tree: &Tree, activity: Id) -> R<Vec<(Act, Value)>> {
    tree.handle(activity)
        .and_then(|h| tree.node(h))
        .and_then(|n| n.fields().get(&F_PARKED_LEAVES))
        .map_or_else(|| Ok(Vec::new()), read_parked)
}

/// Add receipt context to the same effect as acceptance. Validate the whole batch before modifying it.
pub fn append_member_leave_answers(
    effects: &mut [Effect],
    mut lookup: impl FnMut(Id) -> Option<PendingLeaveAnswer>,
) -> R<()> {
    let mut accepted = BTreeMap::new();
    let mut replacements = Vec::new();
    for (index, effect) in effects.iter().enumerate() {
        let replica::effects::Body::Changes(changes) = &effect.body else {
            continue;
        };
        for (change_index, change) in changes.iter().enumerate() {
            if let Change::Set {
                field: F_PARKED_LEAVES,
                to,
                ..
            } = &change.change
            {
                let mut records = read_parked_shape(to)?;
                for (act, context) in &mut records {
                    let answer = if *context == Value::Array(Vec::new()) {
                        lookup(act.id).ok_or_else(leave_answer_refusal)?
                    } else {
                        PendingLeaveAnswer::read(context)?
                    };
                    if !leave_answer_matches(&answer, &leave_ids(act)) {
                        return Err(leave_answer_refusal());
                    }
                    *context = answer.value();
                }
                replacements.push((index, change_index, parked_value(&records)));
            }
            let Change::Set {
                node,
                field: F_MEMBER_LEAVE,
                to: Value::Array(ids),
                ..
            } = &change.change
            else {
                continue;
            };
            if ids.is_empty() {
                accepted.remove(node);
                continue;
            }
            accepted.insert(*node, (index, ids));
        }
    }
    let mut additions = Vec::new();
    for (node, (index, ids)) in accepted {
        let intent = ids
            .first()
            .and_then(|v| read_id(v).ok())
            .ok_or_else(leave_answer_refusal)?;
        let answer = lookup(intent).ok_or_else(leave_answer_refusal)?;
        if !leave_answer_matches(&answer, ids) {
            return Err(leave_answer_refusal());
        }
        additions.push((index, node, answer.value()));
    }
    for (index, change_index, value) in replacements {
        let replica::effects::Body::Changes(changes) = &mut effects[index].body else {
            unreachable!()
        };
        let Change::Set { to, .. } = &mut changes[change_index].change else {
            unreachable!()
        };
        *to = value;
    }
    for (index, node, to) in additions {
        let replica::effects::Body::Changes(changes) = &mut effects[index].body else {
            unreachable!();
        };
        changes.push(replica::effects::ChangeRec {
            change: Change::Set {
                node,
                field: F_MEMBER_LEAVE_ANSWER,
                to,
                by: None,
            },
            rest: BTreeMap::new(),
        });
    }
    Ok(())
}

/// Read accepted contexts from the checkpoint tree; legacy requests without context are explicitly unrecoverable.
pub fn pending_member_leave_answers(tree: &Tree) -> R<Vec<PendingLeaveAnswer>> {
    let mut answers = Vec::new();
    let mut todo = vec![tree.root()];
    while let Some(handle) = todo.pop() {
        if let Some(children) = tree.children(handle) {
            todo.extend_from_slice(children);
        }
        let Some(node) = tree.node(handle) else {
            continue;
        };
        if let Some(value) = node.fields().get(&F_PARKED_LEAVES) {
            let read = || -> R<Vec<PendingLeaveAnswer>> {
                read_parked(value)?
                    .into_iter()
                    .map(|(act, value)| {
                        let answer = PendingLeaveAnswer::read(&value)?;
                        if !leave_answer_matches(&answer, &leave_ids(&act)) {
                            return Err(leave_answer_refusal());
                        }
                        Ok(answer)
                    })
                    .collect()
            };
            match read() {
                Ok(found) => answers.extend(found),
                Err(error) => eprintln!(
                    "worldd: member.leave-answer-context: {}: {}",
                    error.name, error.detail
                ),
            }
        }
        let Some(Value::Array(ids)) = node.fields().get(&F_MEMBER_LEAVE) else {
            continue;
        };
        if ids.is_empty() {
            continue;
        }
        let read = || -> R<PendingLeaveAnswer> {
            let answer = PendingLeaveAnswer::read(
                node.fields()
                    .get(&F_MEMBER_LEAVE_ANSWER)
                    .ok_or_else(leave_answer_refusal)?,
            )?;
            if !leave_answer_matches(&answer, ids) {
                return Err(leave_answer_refusal());
            }
            Ok(answer)
        };
        match read() {
            Ok(answer) => answers.push(answer),
            Err(error) => eprintln!(
                "worldd: member.leave-answer-context: {}: {}",
                error.name, error.detail
            ),
        }
    }
    Ok(answers)
}

pub(super) fn pending_member_leave(tree: &Tree, activity: Id) -> Option<Act> {
    let Value::Array(ids) = tree
        .node(tree.handle(activity)?)?
        .fields()
        .get(&F_MEMBER_LEAVE)?
    else {
        return None;
    };
    let [intent, soul, body, target] = ids.as_slice() else {
        return None;
    };
    Some(Act {
        id: read_id(intent).ok()?,
        soul: read_id(soul).ok()?,
        body: read_id(body).ok()?,
        target: Some(read_id(target).ok()?),
        verb: Verb::Leave,
        params: BTreeMap::new(),
    })
}

/// Only a committed, matching order and receipt may restore request authority. Transient acceptance is
/// intentionally not enough: the answers writer captures its context atomically before this reader can use it.
fn committed_member_leave(tree: &Tree, activity: Id) -> R<Option<Act>> {
    let Some(node) = tree.handle(activity).and_then(|h| tree.node(h)) else {
        return Ok(None);
    };
    let Some(value) = node.fields().get(&F_MEMBER_LEAVE) else {
        return Ok(None);
    };
    if *value == Value::Array(Vec::new()) {
        return Ok(None);
    }
    let Value::Array(ids) = value else {
        return Err(leave_answer_refusal());
    };
    let act = leave_from_ids(ids)?;
    let answer = PendingLeaveAnswer::read(
        node.fields()
            .get(&F_MEMBER_LEAVE_ANSWER)
            .ok_or_else(leave_answer_refusal)?,
    )?;
    if !leave_answer_matches(&answer, ids)
        || (act.target != Some(activity) && act.target != parent_activity(tree, activity))
    {
        return Err(leave_answer_refusal());
    }
    Ok(Some(act))
}

fn parent_activity(tree: &Tree, activity: Id) -> Option<Id> {
    read_id(
        tree.node(tree.handle(activity)?)?
            .fields()
            .get(&F_MEMBER_ACTIVITY)?,
    )
    .ok()
}

impl Engine {
    pub(super) fn keep_parked_leave(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        act: &Act,
        now: Micros,
    ) -> R<()> {
        if !self
            .activities
            .members(activity)
            .is_some_and(|m| m.iter().any(|m| m.body == act.body && m.soul == act.soul))
        {
            return Err(refusal("activity.not-a-member", show(activity)));
        }
        let mut records = parked_leaves(tree, activity)?;
        if let Some((old, _)) = records.iter().find(|(old, _)| old.id == act.id) {
            if leave_ids(old) != leave_ids(act) {
                return Err(leave_answer_refusal());
            }
        } else {
            records.push((act.clone(), Value::Array(Vec::new())));
            records.sort_by_key(|(act, _)| act.id);
            self.write_parked_leaves(tree, activity, &records, act, now)?;
        }
        if !self
            .held
            .get(&activity)
            .is_some_and(|acts| acts.iter().any(|a| a.id == act.id))
        {
            self.hold(activity, act);
        }
        Ok(())
    }

    fn write_parked_leaves(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        records: &[(Act, Value)],
        act: &Act,
        now: Micros,
    ) -> R<()> {
        let start = self.activities.stream.len();
        self.set_goal(
            tree,
            now,
            activity,
            vec![(F_PARKED_LEAVES, parked_value(records))],
        )?;
        for effect in &mut self.activities.stream[start..] {
            effect.envelope.actor = Actor::Soul(act.soul);
            effect.envelope.cause = Cause::Intent(act.id);
        }
        self.collect(None);
        Ok(())
    }

    pub(super) fn clear_parked_leave(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        act: &Act,
        now: Micros,
    ) -> R<()> {
        let mut records = parked_leaves(tree, activity)?;
        let count = records.len();
        records.retain(|(pending, _)| pending.id != act.id);
        if count != records.len() {
            self.write_parked_leaves(tree, activity, &records, act, now)?;
        }
        Ok(())
    }

    pub(super) fn resume_parked_leaves(&mut self, tree: &Tree, now: Micros) {
        let activities: Vec<_> = self.carry_refused.keys().copied().collect();
        for activity in activities {
            let result = (|| -> R<()> {
                let records = parked_leaves(tree, activity)?;
                let Some((act, _)) = records.into_iter().find(|(act, _)| {
                    self.activities
                        .members(activity)
                        .is_some_and(|m| m.iter().any(|m| m.body == act.body && m.soul == act.soul))
                }) else {
                    return Ok(());
                };
                let Some(mut carry) = self.carry_refused.remove(&activity) else {
                    return Ok(());
                };
                let Some(hoist) = carry.hoist.as_mut() else {
                    self.carry_refused.insert(activity, carry);
                    return Err(refusal(
                        "carry.landing-state",
                        "pending leave has no retained landing track",
                    ));
                };
                hoist.by = Some((act.id, act.soul));
                self.prepare_landing(tree, activity, carry, now)
            })();
            if let Err(error) = result {
                eprintln!(
                    "worldd: pending carry leave: {}: {}",
                    error.name, error.detail
                );
            }
        }
    }

    /// Keep the actual leave request, not a replacement join or a build-step cursor.
    pub(super) fn keep_member_leave(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        act: &Act,
        now: Micros,
    ) -> R<bool> {
        let parent = parent_activity(tree, activity);
        if !self.activities.members(activity).is_some_and(|members| {
            members
                .iter()
                .any(|m| m.body == act.body && m.soul == act.soul)
        }) || act.target.is_none()
            || (act.target != Some(activity) && act.target != parent)
        {
            return Ok(false);
        }
        let standing = tree
            .node(
                tree.handle(activity)
                    .ok_or_else(|| refusal("activity-missing", show(activity)))?,
            )
            .and_then(|crew| crew.parent())
            .and_then(|part| tree.handle(part))
            .and_then(|h| tree.node(h))
            .is_some_and(|part| {
                self.asm
                    .as_ref()
                    .is_some_and(|asm| asm.structure().stands(part.kind().as_str()))
            });
        if !standing {
            return Ok(false);
        }
        if let Some(parent) = parent {
            if !self.activities.members(parent).is_some_and(|members| {
                members
                    .iter()
                    .any(|m| m.body == act.body && m.soul == act.soul)
            }) {
                return Ok(false);
            }
        } else if tree
            .node(tree.handle(activity).expect("current crew"))
            .is_some_and(|node| node.fields().contains_key(&F_MEMBER_ACTIVITY))
        {
            return Ok(false);
        }
        let start = self.activities.stream.len();
        self.set_goal(
            tree,
            now,
            activity,
            vec![(
                F_MEMBER_LEAVE,
                Value::Array(vec![
                    act.id.to_value(),
                    act.soul.to_value(),
                    act.body.to_value(),
                    act.target.unwrap_or(activity).to_value(),
                ]),
            )],
        )?;
        for effect in &mut self.activities.stream[start..] {
            effect.envelope.actor = Actor::Soul(act.soul);
            effect.envelope.cause = Cause::Intent(act.id);
        }
        let original = act.clone();
        if !self
            .held
            .get(&activity)
            .is_some_and(|acts| acts.iter().any(|a| a.id == act.id))
        {
            self.hold(activity, &original);
        }
        self.collect(None);
        Ok(true)
    }

    /// A taken/failed preparation is not the terminal answer to an accepted safe-release request.
    pub fn member_leave_pending(&self, tree: &Tree, intent: Id) -> bool {
        self.activities.ids().into_iter().any(|activity| {
            pending_member_leave(tree, activity).is_some_and(|leave| leave.id == intent)
                || parked_leaves(tree, activity)
                    .is_ok_and(|records| records.iter().any(|(leave, _)| leave.id == intent))
        })
    }

    pub(super) fn restore_member_leaves(&mut self, tree: &Tree) {
        let requests: Vec<_> = self
            .activities
            .ids()
            .into_iter()
            .flat_map(|activity| {
                let mut acts: Vec<_> = match committed_member_leave(tree, activity) {
                    Ok(act) => act.into_iter().collect(),
                    Err(error) => {
                        eprintln!(
                            "worldd: pending standing leave: {}: {}",
                            error.name, error.detail
                        );
                        Vec::new()
                    }
                };
                match parked_leaves(tree, activity) {
                    Ok(records) => acts.extend(records.into_iter().map(|(act, _)| act)),
                    Err(error) => eprintln!(
                        "worldd: pending carry leave: {}: {}",
                        error.name, error.detail
                    ),
                }
                acts.into_iter().map(move |act| (activity, act))
            })
            .collect();
        for (activity, act) in requests {
            if self.activities.members(activity).is_some_and(|members| {
                members
                    .iter()
                    .any(|m| m.body == act.body && m.soul == act.soul)
            }) && !self
                .held
                .get(&activity)
                .is_some_and(|acts| acts.iter().any(|a| a.id == act.id))
            {
                self.hold(activity, &act);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn member_leave_step(
        &mut self,
        tree: &Tree,
        c: &mut Controller,
        slots: &mut Slots,
        town: &sim::walk::town::Town,
        now: Micros,
        crew: Id,
        hands: &[replica::activity::Member],
        members: &[replica::activity::Member],
    ) -> R<Vec<Walk>> {
        let leave = committed_member_leave(tree, crew)?
            .ok_or_else(|| refusal("member.leave-missing", show(crew)))?;
        if self.raising.contains_key(&crew)
            || self.taking.contains_key(&crew)
            || self.carries.contains_key(&crew)
            || self.asm.as_ref().is_some_and(|a| a.busy(crew))
        {
            return Ok(Vec::new());
        }
        let held = holds_on(tree, crew);
        if held
            .as_ref()
            .is_some_and(|h| h.phase == sim::activity::carry::grips::RELEASED)
        {
            // Remove the pending copy before the final leave can call unhold: one request, one completion.
            let held = self.held.remove(&crew);
            if let Err(error) = self.act(tree, c, slots, town, &leave, now) {
                if let Some(held) = held {
                    self.held.insert(crew, held);
                }
                return Err(error);
            }
            let mut current = self.member_tree(tree)?;
            if current.handle(crew).is_some() {
                let start = self.activities.stream.len();
                self.set_goal(
                    &mut current,
                    now,
                    crew,
                    vec![
                        (F_MEMBER_LEAVE, Value::Array(Vec::new())),
                        (F_MEMBER_LEAVE_ANSWER, Value::Array(Vec::new())),
                    ],
                )?;
                for effect in &mut self.activities.stream[start..] {
                    effect.envelope.actor = Actor::Soul(leave.soul);
                    effect.envelope.cause = Cause::Intent(leave.id);
                }
                self.collect(None);
            }
            if let Some(held) = held {
                self.rerun
                    .extend(held.into_iter().filter(|a| a.id != leave.id));
            }
            self.answered.push(leave.id);
            return Ok(Vec::new());
        }
        // Lowering may already have removed the child membership. Its validated original request
        // still completes the parent leave above; only new physical work needs a current crew member.
        if !hands
            .iter()
            .any(|m| m.body == leave.body && m.soul == leave.soul)
        {
            return Err(leave_answer_refusal());
        }
        let part = held
            .map(|h| h.load)
            .or_else(|| tree.node(tree.handle(crew)?)?.parent())
            .ok_or_else(|| refusal("raise-needs-a-part", show(crew)))?;
        let node = tree
            .node(
                tree.handle(part)
                    .ok_or_else(|| refusal("part-missing", show(part)))?,
            )
            .ok_or_else(|| refusal("part-missing", show(part)))?;
        let spec = self
            .raise_specs
            .get(plain(node.kind().as_str()))
            .copied()
            .ok_or_else(|| {
                refusal(
                    "raise.no-foot",
                    format!("{} names no foot to turn about", show(part)),
                )
            })?;
        let Some(helper) = hands.iter().find(|m| {
            m.body != leave.body
                && members
                    .iter()
                    .any(|p| p.body == m.body && p.soul == m.soul && p.intent == m.intent)
        }) else {
            let helper = members
                .iter()
                .find(|m| {
                    m.body != leave.body
                        && self.activities.holder(m.body).is_none()
                        && c.body(m.body).is_some()
                })
                .ok_or_else(|| {
                    refusal(
                        "raise.crew-too-small",
                        "safe lowering waits for a second current member",
                    )
                })?;
            let mut current = tree.frozen();
            self.activities.next = current.next();
            self.activities.join(
                &mut current,
                &mut self.mint,
                c,
                Ask {
                    soul: helper.soul,
                    intent: helper.intent,
                    at: now,
                },
                helper.body,
                crew,
                &Name::new(replica::activity::ANY).expect("literal name"),
                1,
            )?;
            self.collect(None);
            return Ok(Vec::new());
        };
        // The real holder remains at its contact. The helper approaches the other declared contact
        // under its own current join; the existing lower admission judges both endpoints and the whole way.
        let (ground, feet) = stands(c, leave.body)?;
        let gh = tree
            .handle(ground)
            .ok_or_else(|| refusal("part-nowhere", show(ground)))?;
        let x = sim::ground::scene::xform_to(tree, tree.handle(part).expect("part"), gh)
            .map_err(|e| refusal("member.pose", e))?;
        let geo = sim::activity::carry::raise::Raise::down(spec, x.pos, x.rot, None, feet)?;
        let point = geo.footer_at();
        let (other, at) = stands(c, helper.body)?;
        if other != ground {
            return Err(refusal(
                "raise.crew-apart",
                "holders stand on different grounds",
            ));
        }
        if apart(at, point) > skills::route::AT_SPOT {
            return Ok(vec![Walk {
                activity: crew,
                body: helper.body,
                soul: helper.soul,
                join: helper.intent,
                node: ground,
                point,
                facing: sim::controller::facing_toward(point, x.pos)
                    .unwrap_or(replica::pose::Quat::IDENTITY),
                crew: false,
                heading: None,
            }]);
        }
        let lower = Act {
            id: leave.id,
            soul: leave.soul,
            body: leave.body,
            verb: Verb::Lower,
            target: Some(crew),
            params: BTreeMap::from([(1, part.to_value())]),
        };
        self.act_on(tree, c, slots, town, (&lower, &lower), now)?;
        Ok(Vec::new())
    }

    fn step_entry(&self, kind: &str) -> Option<&Json> {
        self.entries
            .obj()?
            .iter()
            .find(|(k, _)| k == plain(kind))
            .map(|(_, e)| e)
    }

    fn step_number(&self, kind: &str, field: &str) -> Option<i64> {
        match self
            .step_entry(kind)?
            .get("state")?
            .get(field)?
            .get("default")?
        {
            Json::Int(n) => i64::try_from(*n).ok(),
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn step_act(
        &mut self,
        tree: &Tree,
        c: &mut Controller,
        slots: &mut Slots,
        town: &sim::walk::town::Town,
        now: Micros,
        member: &replica::activity::Member,
        crew: Id,
        verb: Verb,
        params: BTreeMap<u64, Value>,
    ) -> R<()> {
        self.act(
            tree,
            c,
            slots,
            town,
            &Act {
                id: member.intent,
                soul: member.soul,
                body: member.body,
                verb,
                target: Some(crew),
                params,
            },
            now,
        )
    }

    /// Recovery has a member cause only while that member still belongs to its original parent scope.
    pub(super) fn member_recovery_word(
        &self,
        tree: &Tree,
        activity: Id,
        body: Id,
        now: Micros,
    ) -> (Micros, Actor, Cause) {
        let pending = match committed_member_leave(tree, activity) {
            Ok(pending) => pending,
            Err(_) => return (now, Actor::World, Cause::World),
        };
        if let Some(leave) = pending
            && leave.body == body
            && self.activities.members(activity).is_some_and(|members| {
                members
                    .iter()
                    .any(|m| m.body == body && m.soul == leave.soul)
            })
        {
            return (now, Actor::Soul(leave.soul), Cause::Intent(leave.id));
        }
        let current = || {
            let parent = parent_activity(tree, activity)?;
            if !self.activities.started(parent) {
                return None;
            }
            let child = self
                .activities
                .members(activity)?
                .iter()
                .find(|m| m.body == body)?;
            self.activities
                .members(parent)?
                .iter()
                .find(|m| m.body == child.body && m.soul == child.soul && m.intent == child.intent)
        };
        current().map_or((now, Actor::World, Cause::World), |member| {
            (now, Actor::Soul(member.soul), Cause::Intent(member.intent))
        })
    }

    /// Only the same current construction join authorizes deferring a parent departure on its child.
    pub(super) fn member_parent_leave(&self, tree: &Tree, child: Id, act: &Act) -> bool {
        let Some(parent) = act.target.filter(|_| act.verb == Verb::Leave) else {
            return false;
        };
        if parent_activity(tree, child) != Some(parent) {
            return false;
        }
        let Some((_, kind, parents)) = self
            .activities
            .memberships()
            .find(|(id, _, _)| *id == parent)
        else {
            return false;
        };
        self.member_mode(kind) == Some("assembly")
            && self.activities.members(child).is_some_and(|members| {
                members.iter().any(|m| {
                    m.body == act.body
                        && m.soul == act.soul
                        && parents
                            .iter()
                            .any(|p| p.body == m.body && p.soul == m.soul && p.intent == m.intent)
                })
            })
    }

    /// Accepted departures scoped to this body and construction parent, including a different Leave's obligation.
    pub(super) fn parent_leave_obligations(&self, tree: &Tree, act: &Act) -> R<Vec<(Id, Act)>> {
        let Some(parent) = act.target.filter(|_| act.verb == Verb::Leave) else {
            return Ok(Vec::new());
        };
        if !self
            .activities
            .memberships()
            .any(|(id, kind, _)| id == parent && self.member_mode(kind) == Some("assembly"))
        {
            return Ok(Vec::new());
        }
        let mut pending = Vec::new();
        for child in self
            .activities
            .ids()
            .into_iter()
            .filter(|child| parent_activity(tree, *child) == Some(parent))
        {
            for (leave, _) in parked_leaves(tree, child)? {
                if leave.target == Some(parent) && leave.body == act.body && leave.soul == act.soul
                {
                    pending.push((child, leave));
                }
            }
        }
        Ok(pending)
    }

    /// Capture accepted obligations while both the current parent and its children are still present.
    pub(super) fn departing_parent_leaves(
        &self,
        tree: &Tree,
        soul: Id,
        body: Option<Id>,
    ) -> R<Vec<(Id, Act)>> {
        let mut pending = Vec::new();
        for (parent, kind, members) in self.activities.memberships() {
            if self.member_mode(kind) != Some("assembly") {
                continue;
            }
            for member in members
                .iter()
                .filter(|m| m.soul == soul && body.is_none_or(|body| m.body == body))
            {
                let query = Act {
                    id: member.intent,
                    soul,
                    body: member.body,
                    verb: Verb::Leave,
                    target: Some(parent),
                    params: BTreeMap::new(),
                };
                pending.extend(self.parent_leave_obligations(tree, &query)?);
            }
        }
        Ok(pending)
    }

    /// A child-only or refused departure leaves the original parent obligation open.
    pub(super) fn complete_departed_parent_leaves(
        &mut self,
        tree: &mut Tree,
        pending: Vec<(Id, Act)>,
        now: Micros,
    ) -> R<()> {
        for (child, leave) in pending {
            if leave.target.is_some_and(|parent| {
                self.activities.members(parent).is_some_and(|members| {
                    members
                        .iter()
                        .any(|m| m.body == leave.body && m.soul == leave.soul)
                })
            }) {
                continue;
            }
            self.retire_parent_leave(tree, child, &leave, now)?;
            if !self.answered.contains(&leave.id) {
                self.answered.push(leave.id);
            }
        }
        Ok(())
    }

    pub(super) fn retire_parent_leave(
        &mut self,
        tree: &mut Tree,
        child: Id,
        leave: &Act,
        now: Micros,
    ) -> R<()> {
        self.clear_parked_leave(tree, child, leave, now)?;
        for held in self.held.values_mut() {
            held.retain(|act| act.id != leave.id);
        }
        self.rerun.retain(|act| act.id != leave.id);
        Ok(())
    }

    /// Children left by the explicit parent leave, while the parent membership still authorizes cleanup.
    pub(super) fn member_children(&self, tree: &Tree, act: &Act) -> Vec<Id> {
        let Some(parent) = act.target.filter(|_| act.verb == Verb::Leave) else {
            return Vec::new();
        };
        if !self.activities.members(parent).is_some_and(|members| {
            members
                .iter()
                .any(|m| m.body == act.body && m.soul == act.soul)
        }) {
            return Vec::new();
        }
        self.activities
            .memberships()
            .filter(|(child, _, members)| {
                parent_activity(tree, *child) == Some(parent)
                    && members
                        .iter()
                        .any(|m| m.body == act.body && m.soul == act.soul)
            })
            .map(|(child, _, _)| child)
            .collect()
    }

    /// One rereading per tick: finish held crews, continue the one working crew, or choose the first support-ready
    /// place in the plan's numbering. No command sequence or next-place cursor is persisted.
    pub(crate) fn member_builds(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        slots: &mut Slots,
        town: &sim::walk::town::Town,
        now: Micros,
    ) -> Vec<Walk> {
        self.member_waits.retain(|activity, _| {
            live.handle(*activity).is_some() && self.activities.members(*activity).is_some()
        });
        let roots: Vec<_> = self
            .activities
            .memberships()
            .filter(|(_, kind, members)| {
                !members.is_empty() && self.member_mode(kind) == Some("assembly")
            })
            .filter_map(|(activity, kind, members)| {
                let node = live.node(live.handle(activity)?)?;
                let plan = node.parent()?;
                let pk = live.node(live.handle(plan)?)?.kind().clone();
                self.asm
                    .as_ref()?
                    .is_bay(pk.as_str())
                    .then(|| (activity, kind.clone(), plan, members.to_vec()))
            })
            .collect();
        let mut walks = Vec::new();
        // Direct standing crews have no build parent. Their accepted request, rather than a build mode or
        // invented parent, authorizes the same existing helper/lower path. Carried pending leaves use 157.
        let direct: Vec<_> = self
            .activities
            .memberships()
            .filter_map(|(activity, _, members)| {
                let node = live.node(live.handle(activity)?)?;
                (!node.fields().contains_key(&F_MEMBER_ACTIVITY)
                    && node
                        .fields()
                        .get(&F_MEMBER_LEAVE)
                        .is_some_and(|v| *v != Value::Array(Vec::new())))
                .then(|| (activity, members.to_vec()))
            })
            .collect();
        for (activity, members) in direct {
            let result =
                self.member_leave_step(live, c, slots, town, now, activity, &members, &members);
            match result {
                Ok(next) => {
                    self.member_waits.remove(&activity);
                    walks.extend(next);
                }
                Err(reason) => {
                    let key = (reason.name.to_owned(), reason.detail.clone());
                    if self.member_waits.get(&activity) != Some(&key)
                        && let Ok(mut tree) = self.member_tree(live)
                    {
                        self.activities.next = tree.next();
                        if self
                            .activities
                            .member_wait(&mut tree, activity, now, &reason)
                            .is_ok()
                        {
                            self.member_waits.insert(activity, key);
                            self.collect(None);
                        }
                    }
                }
            }
        }
        for (activity, kind, plan, members) in roots {
            if !self.activities.started(activity) {
                let Ok(mut tree) = self.member_tree(live) else {
                    continue;
                };
                self.activities.next = tree.next();
                let first = &members[0];
                if self
                    .activities
                    .start_members(
                        &mut tree,
                        c,
                        Ask {
                            soul: first.soul,
                            intent: first.intent,
                            at: now,
                        },
                        activity,
                    )
                    .is_err()
                {
                    continue;
                }
                self.collect(None);
            }
            let result =
                self.member_build(live, c, slots, town, now, activity, &kind, plan, &members);
            match result {
                Ok(w) => {
                    self.member_waits.remove(&activity);
                    walks.extend(w);
                }
                Err(r) => {
                    let reason = (r.name.to_owned(), r.detail.clone());
                    if self.member_waits.get(&activity) != Some(&reason)
                        && let Ok(mut tree) = self.member_tree(live)
                    {
                        self.activities.next = tree.next();
                        match self.activities.member_wait(&mut tree, activity, now, &r) {
                            Ok(()) => {
                                self.member_waits.insert(activity, reason);
                                self.collect(None);
                            }
                            Err(error) => {
                                eprintln!("worldd: member wait was not written: {error}")
                            }
                        }
                    }
                }
            }
        }
        walks
    }

    #[allow(clippy::too_many_arguments)]
    fn member_build(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        slots: &mut Slots,
        town: &sim::walk::town::Town,
        now: Micros,
        activity: Id,
        kind: &Name,
        plan: Id,
        members: &[replica::activity::Member],
    ) -> R<Vec<Walk>> {
        let mut tree = self.member_tree(live)?;
        let crews: Vec<_> = self
            .activities
            .memberships()
            .filter(|(id, _, _)| parent_activity(&tree, *id) == Some(activity))
            .map(|(id, _, m)| (id, m.to_vec()))
            .collect();
        // A committed parent departure takes precedence over the child's next goal or a new crew.
        // Queue it through the existing answer owner, never dispatch it both here and from an ended lift.
        for (crew, _) in &crews {
            for (leave, _) in parked_leaves(&tree, *crew)? {
                if !self.member_parent_leave(&tree, *crew, &leave) {
                    continue;
                }
                if self.taking.contains_key(crew)
                    || self.raising.contains_key(crew)
                    || self.finishing_holds.contains_key(crew)
                    || self.asm.as_ref().is_some_and(|a| a.busy(*crew))
                    || self
                        .carries
                        .get(crew)
                        .is_some_and(|c| c.lifting() || c.lowering())
                {
                    return Ok(Vec::new());
                }
                if let Some(held) = self.held.get_mut(crew) {
                    held.retain(|act| act.id != leave.id);
                }
                if !self.rerun.iter().any(|act| act.id == leave.id) {
                    self.rerun.push(leave);
                }
                return Ok(Vec::new());
            }
        }
        for (crew, hands) in &crews {
            if pending_member_leave(&tree, *crew).is_some() {
                return self.member_leave_step(&tree, c, slots, town, now, *crew, hands, members);
            }
            if hands.iter().any(|m| {
                !members
                    .iter()
                    .any(|p| p.body == m.body && p.intent == m.intent)
            }) {
                return Err(refusal(
                    "member.authorization-ended",
                    "a child member has left its parent activity",
                ));
            }
            if self.taking.contains_key(crew)
                || self.raising.contains_key(crew)
                || self.finishing_holds.contains_key(crew)
                || self.asm.as_ref().is_some_and(|a| a.busy(*crew))
            {
                return Ok(Vec::new());
            }
            if let Some(goal) = goal_of(&tree, *crew) {
                if let Some(walk) = self.member_landing_clearance(
                    &tree, c, town, activity, members, *crew, hands, goal,
                )? {
                    return Ok(vec![walk]);
                }
                return self.member_part(&tree, c, slots, town, now, *crew, hands, goal);
            }
            let keep = holds_on(&tree, *crew)
                .and_then(|h| {
                    let part = tree.node(tree.handle(h.load)?)?;
                    let slot = part.slot()?;
                    let stands = self.asm.as_ref()?.structure().stands(part.kind().as_str());
                    let braced = self
                        .asm
                        .as_ref()?
                        .structure()
                        .braced(&tree, plan)?
                        .contains(&slot);
                    Some(if stands && !braced {
                        self.step_number(part.kind().as_str(), "hold_crew")
                            .unwrap_or(2) as usize
                    } else {
                        0
                    })
                })
                .unwrap_or(0);
            if hands.len() > keep {
                self.step_act(
                    &tree,
                    c,
                    slots,
                    town,
                    now,
                    hands.last().expect("nonempty crew"),
                    *crew,
                    Verb::Leave,
                    BTreeMap::new(),
                )?;
                return Ok(Vec::new());
            }
        }
        let asm = self
            .asm
            .as_ref()
            .ok_or_else(|| refusal("seating-off", "no part rule"))?;
        let ready = asm.structure().waits(&tree, plan).unwrap_or_default();
        if ready.is_empty() {
            return Ok(Vec::new());
        }
        let ph = tree
            .handle(plan)
            .ok_or_else(|| refusal("part-nowhere", show(plan)))?;
        let plan_kind = tree.node(ph).expect("plan").kind().clone();
        let free: Vec<_> = members
            .iter()
            .filter(|m| self.activities.holder(m.body).is_none() && c.body(m.body).is_some())
            .cloned()
            .collect();
        let Some(first) = free.first() else {
            return Err(refusal("member.crew-missing", "no free members"));
        };
        let (ground, origin) = stands(c, first.body)?;
        let gh = tree
            .handle(ground)
            .ok_or_else(|| refusal("part-nowhere", show(ground)))?;
        let chosen = select_candidate(&ready, |place| {
            let allowed = self
                .rules
                .kinds
                .get(plan_kind.as_str())
                .and_then(|k| k.slots.get(&place))
                .ok_or_else(|| refusal("slot.unknown", place.to_string()))?;
            let mut loose: Vec<_> = tree
                .children(gh)
                .unwrap_or(&[])
                .iter()
                .filter_map(|h| {
                    let n = tree.node(*h)?;
                    if n.slot().is_some() || !allowed.contains(plain(n.kind().as_str())) {
                        return None;
                    }
                    let load = self.loads.get(plain(n.kind().as_str()))?;
                    Some((apart(n.place()?.position, origin), n.id(), *load))
                })
                .collect();
            loose.sort_by_key(|(distance, id, _)| (*distance, *id));
            let (_, part, load) = loose
                .first()
                .copied()
                .ok_or_else(|| refusal("member.part-missing", format!("place {place}")))?;
            if free.len() < load.crew as usize {
                return Err(refusal(
                    "member.crew-missing",
                    format!(
                        "place {place} needs {} free members; {} available",
                        load.crew,
                        free.len()
                    ),
                ));
            }
            asm.goal_admits(&tree, &self.rules, plan, place, Some(part))?;
            Ok((part, load))
        })?;
        let Some((place, (part, load))) = chosen else {
            return Ok(Vec::new());
        };
        let hands = &free[..load.crew as usize];
        let ask = |m: &replica::activity::Member| Ask {
            soul: m.soul,
            intent: m.intent,
            at: now,
        };
        self.activities.next = tree.next();
        let crew = self
            .activities
            .propose(&mut tree, &mut self.mint, ask(first), kind, ground)?;
        for m in hands {
            self.activities.join(
                &mut tree,
                &mut self.mint,
                c,
                ask(m),
                m.body,
                crew,
                &Name::new(replica::activity::ANY).expect("literal name"),
                1,
            )?;
        }
        self.activities.start(&mut tree, c, ask(first), crew)?;
        let start = self.activities.stream.len();
        self.set_goal(
            &mut tree,
            now,
            crew,
            vec![
                (F_MEMBER_ACTIVITY, activity.to_value()),
                (
                    sim::activity::carry::F_GOAL,
                    Value::Array(vec![plan.to_value(), Value::Uint(place)]),
                ),
                (
                    sim::activity::carry::F_LOAD,
                    Value::Array(vec![part.to_value()]),
                ),
            ],
        )?;
        for e in &mut self.activities.stream[start..] {
            e.envelope.cause = Cause::Intent(first.intent);
            e.envelope.actor = Actor::Soul(first.soul);
        }
        self.goals.insert(crew, false);
        self.collect(None);
        Ok(Vec::new())
    }

    /// Clear only an idle member of this parent, while the existing child holds still.
    #[allow(clippy::too_many_arguments)]
    fn member_landing_clearance(
        &self,
        tree: &Tree,
        c: &Controller,
        town: &sim::walk::town::Town,
        parent: Id,
        members: &[replica::activity::Member],
        crew: Id,
        hands: &[replica::activity::Member],
        (plan, place): (Id, u64),
    ) -> R<Option<Walk>> {
        let Some(carry) = self.carries.get(&crew) else {
            return Ok(None);
        };
        if carry.lifting()
            || carry.lowering()
            || hands
                .iter()
                .any(|m| c.carried(m.body) || c.body(m.body).is_none_or(|b| b.linear != Vec3::ZERO))
        {
            return Ok(None);
        }
        let Some(first) = hands.first() else {
            return Ok(None);
        };
        let (ground, _) = stands(c, first.body)?;
        let Some(part) = crate::assembly::in_slot(tree, crew, sim::activity::carry::SLOT) else {
            return Ok(None);
        };
        let node = tree
            .node(
                tree.handle(part)
                    .ok_or_else(|| refusal("part-nowhere", show(part)))?,
            )
            .expect("part");
        let ph = tree
            .handle(plan)
            .ok_or_else(|| refusal("part-nowhere", show(plan)))?;
        let gh = tree
            .handle(ground)
            .ok_or_else(|| refusal("part-nowhere", show(ground)))?;
        let target =
            sim::ground::scene::xform_to(tree, ph, gh).map_err(|e| refusal("member.pose", e))?;
        let asm = self
            .asm
            .as_ref()
            .ok_or_else(|| refusal("seating-off", "no assembly"))?;
        let from = carry
            .track
            .last()
            .ok_or_else(|| refusal("part.not-held", show(crew)))?;
        let held = node
            .place()
            .ok_or_else(|| refusal("part.not-held", show(part)))?;
        let turn = asm.seating_turn(
            node.kind().as_str(),
            tree.node(ph).expect("plan").kind().as_str(),
            Some(place),
            from.2
                .then(held.orientation)
                .map_err(|e| refusal("member.pose", format!("{e:?}")))?,
            target.rot,
        )?;
        let feet: Vec<_> = hands
            .iter()
            .filter_map(|m| stands(c, m.body).ok())
            .filter(|(g, _)| *g == ground)
            .map(|(_, p)| p)
            .collect();
        for member in members {
            if self.activities.holder(member.body).is_some()
                || hands.iter().any(|h| h.body == member.body)
            {
                continue;
            }
            let Some(body) = c.body(member.body) else {
                continue;
            };
            if body.pose.frame.node != ground || body.pose.frame.slot.is_some() {
                continue;
            }
            let Some(build) = c.build(member.body) else {
                continue;
            };
            let inside = |at| {
                sim::ground::scene::cut_at(
                    tree,
                    ground,
                    part,
                    replica::pose::Frame {
                        node: plan,
                        slot: Some(place),
                    },
                    Vec3::ZERO,
                    turn,
                    build.size.radius_mm(),
                    at,
                )
                .map_err(|e| refusal("member.clearance-unread", e))
            };
            if let Some(walk) = idle_clearance_walk(
                parent,
                member,
                ground,
                body.pose.position,
                &feet,
                &inside,
                &|point| town.may_walk_to(body, point),
            )? {
                return Ok(Some(walk));
            }
        }
        Ok(None)
    }

    fn member_raise_lay(
        &self,
        tree: &Tree,
        ground: Id,
        plan: Id,
        place: u64,
        kind: &str,
        spec: sim::activity::carry::raise::Spec,
    ) -> R<(Vec3, replica::pose::Quat)> {
        let (ph, gh) = tree
            .handle(plan)
            .zip(tree.handle(ground))
            .ok_or_else(|| refusal("part-nowhere", show(plan)))?;
        let plan_kind = tree.node(ph).expect("plan").kind().clone();
        let entry = self
            .step_entry(plan_kind.as_str())
            .and_then(|e| e.get("slots"))
            .and_then(Json::obj)
            .and_then(|s| {
                usize::try_from(place.checked_sub(1)?)
                    .ok()
                    .and_then(|n| s.get(n))
            })
            .map(|(_, s)| s)
            .ok_or_else(|| refusal("slot.unknown", place.to_string()))?;
        let approach = match entry.get("approach_mdeg") {
            None => 0,
            Some(Json::Int(n)) => i64::try_from(*n)
                .map_err(|_| refusal("raise.approach", "approach is out of range"))?,
            _ => return Err(refusal("raise.approach", "approach must be an integer")),
        };
        let asm = self
            .asm
            .as_ref()
            .ok_or_else(|| refusal("seating-off", "no assembly"))?;
        let local = crate::assembly::slot_turn(&asm.slot_turns, plan_kind.as_str(), place)?;
        let world =
            sim::ground::scene::xform_to(tree, ph, gh).map_err(|e| refusal("member.pose", e))?;
        let turn = world
            .rot
            .then(local)
            .map_err(|e| refusal("member.pose", format!("{e:?}")))?;
        let at = sim::ground::scene::slot_points(tree, ph, gh)
            .map_err(|e| refusal("member.pose", e))?
            .into_iter()
            .find(|(n, _)| *n == place)
            .map(|(_, p)| p)
            .ok_or_else(|| refusal("slot.unknown", place.to_string()))?;
        let lie = super::raise_approach(spec, turn, approach)?;
        let offset = self.step_number(kind, "member_raise_foot_mm").unwrap_or(0) * 1000;
        let off = lie
            .rotate(Vec3::new(0, offset, 0))
            .map_err(|e| refusal("member.pose", format!("{e:?}")))?;
        Ok((
            Vec3::new(at.x + off.x, at.y + spec.half_thick, at.z + off.z),
            lie,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn member_part(
        &mut self,
        tree: &Tree,
        c: &mut Controller,
        slots: &mut Slots,
        town: &sim::walk::town::Town,
        now: Micros,
        crew: Id,
        hands: &[replica::activity::Member],
        (plan, place): (Id, u64),
    ) -> R<Vec<Walk>> {
        let Some(first) = hands.first() else {
            return Ok(Vec::new());
        };
        let part = crate::assembly::in_slot(tree, crew, sim::activity::carry::SLOT)
            .or_else(|| named_load(tree, crew))
            .ok_or_else(|| refusal("member.part-missing", show(crew)))?;
        let node = tree
            .node(
                tree.handle(part)
                    .ok_or_else(|| refusal("part-missing", show(part)))?,
            )
            .expect("part");
        let kind = node.kind();
        let load = *self
            .loads
            .get(plain(kind.as_str()))
            .ok_or_else(|| refusal("lift-not-a-load", kind.as_str()))?;
        let (ground, _) = stands(c, first.body)?;
        let gh = tree
            .handle(ground)
            .ok_or_else(|| refusal("part-nowhere", show(ground)))?;
        if self
            .carries
            .get(&crew)
            .is_some_and(|c| c.lifting() || c.lowering())
        {
            return Ok(Vec::new());
        }
        if self.carries.contains_key(&crew) {
            if let Some(w) = self
                .member_walks
                .get(&first.body)
                .filter(|w| w.crew && w.activity == crew)
            {
                return Ok(vec![w.clone()]);
            }
            // Follow retains its guarded input until the actual working hands finish.
            // A native Put must not displace their last residual movement.
            if hands.iter().any(|m| {
                c.carried(m.body)
                    || c.body(m.body).is_some_and(|b| b.linear != Vec3::ZERO)
                    || c.input(m.body).is_some_and(|i| i.velocity != Vec3::ZERO)
            }) {
                return Ok(Vec::new());
            }
            if let Some(spec) = self.raise_specs.get(plain(kind.as_str())).copied() {
                let lay = self.member_raise_lay(tree, ground, plan, place, kind.as_str(), spec)?;
                let carry = &self.carries[&crew];
                let (center, facing) = carry.load.lying(lay)?;
                let off = facing
                    .rotate(Vec3::new(carry.span / 2, 0, 0))
                    .map_err(|e| refusal("member.pose", format!("{e:?}")))?;
                let point = Vec3::new(center.x + off.x, 0, center.z + off.z);
                let (_, front) = stands(c, first.body)?;
                let (_, back) = hands
                    .get(1)
                    .ok_or_else(|| refusal("crew.size", "two carriers"))
                    .and_then(|m| stands(c, m.body))?;
                let (actual_center, actual_yaw) = Carry::pose_at(front, back, 0)?;
                let actual = carry.load.resting(actual_center, actual_yaw)?;
                // A carry turn and the follower's last steps own their tracks until both bodies stop.
                if hands.iter().any(|m| {
                    c.carried(m.body) || c.body(m.body).is_some_and(|b| b.linear != Vec3::ZERO)
                }) {
                    return Ok(Vec::new());
                }
                let next = pre_raise_next(front, point, actual, lay)?;
                if next == PreRaiseStep::SetDown {
                    self.step_act(
                        tree,
                        c,
                        slots,
                        town,
                        now,
                        first,
                        crew,
                        Verb::SetDown,
                        BTreeMap::new(),
                    )?;
                    return Ok(Vec::new());
                }
                let axis = facing
                    .rotate(Vec3::new(1_000_000, 0, 0))
                    .map_err(|e| refusal("member.pose", format!("{e:?}")))?;
                if next == PreRaiseStep::Turn {
                    // A zero-length route cannot supply a heading. Use the ordinary swept carry turn;
                    // its actual new feet determine the following walk, without a synthetic body facing.
                    self.step_act(
                        tree,
                        c,
                        slots,
                        town,
                        now,
                        first,
                        crew,
                        Verb::Turn,
                        BTreeMap::from([(
                            3,
                            Value::Array(
                                [axis.x, 0, axis.z]
                                    .into_iter()
                                    .map(|n| {
                                        if n >= 0 {
                                            Value::Uint(n as u64)
                                        } else {
                                            Value::Nint(n.unsigned_abs() - 1)
                                        }
                                    })
                                    .collect(),
                            ),
                        )]),
                    )?;
                    return Ok(Vec::new());
                }
                return Ok(vec![Walk {
                    activity: crew,
                    body: first.body,
                    soul: first.soul,
                    join: first.intent,
                    node: ground,
                    point,
                    facing,
                    crew: true,
                    heading: Some([axis.x, axis.z]),
                }]);
            }
            let result = self.step_act(
                tree,
                c,
                slots,
                town,
                now,
                first,
                crew,
                Verb::Put,
                BTreeMap::from([(1, plan.to_value()), (2, Value::Uint(place))]),
            );
            if let Err(r) = result {
                let Some((p, q)) = self
                    .asm
                    .as_ref()
                    .and_then(|a| a.approaches.get(&crew))
                    .copied()
                else {
                    return Err(r);
                };
                let carry = &self.carries[&crew];
                let off = q
                    .rotate(Vec3::new(carry.span / 2, 0, 0))
                    .map_err(|e| refusal("member.pose", format!("{e:?}")))?;
                let axis = q
                    .rotate(Vec3::new(1_000_000, 0, 0))
                    .map_err(|e| refusal("member.pose", format!("{e:?}")))?;
                let (_, feet) = stands(c, first.body)?;
                let moving = hands.iter().any(|m| {
                    c.carried(m.body) || c.body(m.body).is_some_and(|b| b.linear != Vec3::ZERO)
                });
                return rejected_approach(
                    feet,
                    moving,
                    Walk {
                        activity: crew,
                        body: first.body,
                        soul: first.soul,
                        join: first.intent,
                        node: ground,
                        point: Vec3::new(p.x + off.x, 0, p.z + off.z),
                        facing: q,
                        crew: true,
                        heading: Some([axis.x, axis.z]),
                    },
                    r,
                );
            }
            return Ok(Vec::new());
        }
        // A prepared landing owns this exact part until its physical commit; its
        // dynamic carry slot is not yet a static ground transform.
        if self.carry_landings.get(&crew).is_some_and(|carry| {
            carry.board == part
                && node.parent() == Some(crew)
                && node.slot() == Some(sim::activity::carry::SLOT)
                && node
                    .place()
                    .is_some_and(|p| p.support == replica::pose::Support::Slot)
        }) {
            return Ok(Vec::new());
        }
        let x = sim::ground::scene::xform_to(tree, tree.handle(part).expect("part"), gh)
            .map_err(|e| refusal("member.pose", e))?;
        if let Some(spec) = self.raise_specs.get(plain(kind.as_str())).copied() {
            let slot = sim::ground::scene::slot_points(tree, tree.handle(plan).expect("plan"), gh)
                .map_err(|e| refusal("member.pose", e))?
                .into_iter()
                .find(|(n, _)| *n == place)
                .map(|(_, p)| p)
                .ok_or_else(|| refusal("slot.unknown", format!("place {place}")))?;
            if apart(x.pos, slot) <= 150_000 {
                let (_, lf) = stands(c, first.body)?;
                let geo = sim::activity::carry::raise::Raise::up(spec, x.pos, x.rot, lf)?;
                let points = [geo.lifter_at(spec.height), geo.footer_at()];
                let mut walks = Vec::new();
                for (m, at) in hands.iter().zip(points) {
                    let (_, feet) = stands(c, m.body)?;
                    if apart(feet, at) > skills::route::AT_SPOT {
                        walks.push(Walk {
                            activity: crew,
                            body: m.body,
                            soul: m.soul,
                            join: m.intent,
                            node: ground,
                            point: at,
                            facing: sim::controller::facing_toward(at, x.pos)
                                .unwrap_or(replica::pose::Quat::IDENTITY),
                            crew: false,
                            heading: None,
                        });
                    }
                }
                if walks.is_empty() {
                    self.step_act(
                        tree,
                        c,
                        slots,
                        town,
                        now,
                        first,
                        crew,
                        Verb::Raise,
                        BTreeMap::from([
                            (1, part.to_value()),
                            (4, plan.to_value()),
                            (5, Value::Uint(place)),
                        ]),
                    )?;
                }
                return Ok(walks);
            }
        }
        let middle = x
            .point(load.middle)
            .map_err(|e| refusal("member.pose", e))?;
        let span = self
            .step_number(kind.as_str(), "member_stand_mm")
            .map(|n| n * 1000);
        let pair: Vec<_> = hands.iter().map(|m| m.body).collect();
        let points = take_places(
            &load,
            self.grips
                .get(plain(kind.as_str()))
                .map_or(&[], Vec::as_slice),
            (x.pos, x.rot),
            span,
            member_across(self.step_entry(kind.as_str()))?,
            &pair,
        )?;
        let mut walks = Vec::new();
        for (m, at) in hands.iter().zip(points) {
            let (_, feet) = stands(c, m.body)?;
            pickup_delta(feet, at)?;
            pickup_delta(middle, at)?;
            if apart(feet, at) > skills::route::AT_SPOT {
                walks.push(Walk {
                    activity: crew,
                    body: m.body,
                    soul: m.soul,
                    join: m.intent,
                    node: ground,
                    point: at,
                    facing: sim::controller::facing_toward(at, middle)
                        .unwrap_or(replica::pose::Quat::IDENTITY),
                    crew: false,
                    heading: None,
                });
            }
        }
        if walks.is_empty() {
            self.step_act(
                tree,
                c,
                slots,
                town,
                now,
                first,
                crew,
                Verb::Take,
                BTreeMap::from([(1, part.to_value())]),
            )?;
        }
        Ok(walks)
    }
}

// A rejected placement must not disappear into an approach that the whole crew has finished.
fn rejected_approach(feet: Vec3, moving: bool, walk: Walk, reason: Refusal) -> R<Vec<Walk>> {
    if apart(feet, walk.point) <= skills::route::AT_SPOT && !moving {
        return Err(reason);
    }
    Ok(vec![walk])
}

/// Choose from freshly read support facts. A refusal belongs to one candidate, never to every later place.
fn select_candidate<T>(
    ready: &BTreeMap<u64, Vec<u64>>,
    mut consider: impl FnMut(u64) -> R<T>,
) -> R<Option<(u64, T)>> {
    let mut waiting = None;
    for (&place, supports) in ready {
        if !supports.is_empty() {
            continue;
        }
        match consider(place) {
            Ok(value) => return Ok(Some((place, value))),
            Err(reason) => {
                waiting.get_or_insert(reason);
            }
        }
    }
    if let Some(reason) = waiting {
        return Err(reason);
    }
    if let Some((place, supports)) = ready.first_key_value() {
        return Err(refusal(
            "member.support-missing",
            format!("place {place} waits for {supports:?}"),
        ));
    }
    Ok(None)
}

fn member_across(entry: Option<&Json>) -> R<i64> {
    let Some(field) = entry
        .and_then(|e| e.get("state"))
        .and_then(|s| s.get("member_across_mm"))
    else {
        return Ok(0);
    };
    let invalid = || {
        refusal(
            "member.stance-invalid",
            "member_across_mm must be an int in mm with a representable default",
        )
    };
    if field.get("type").and_then(Json::str) != Some("int")
        || field.get("unit").and_then(Json::str) != Some("mm")
    {
        return Err(invalid());
    }
    let Some(Json::Int(n)) = field.get("default") else {
        return Err(invalid());
    };
    i64::try_from(*n)
        .ok()
        .and_then(|n| n.checked_mul(1000))
        .ok_or_else(invalid)
}

fn pickup_delta(from: Vec3, station: Vec3) -> R<[i64; 2]> {
    let invalid = || {
        refusal(
            "member.stance-invalid",
            "member_across_mm gives an unrepresentable pickup delta",
        )
    };
    let dx = from.x.checked_sub(station.x).ok_or_else(invalid)?;
    let dz = from.z.checked_sub(station.z).ok_or_else(invalid)?;
    i128::from(dx)
        .pow(2)
        .checked_add(i128::from(dz).pow(2))
        .ok_or_else(invalid)?;
    Ok([dx, dz])
}

fn take_places(
    load: &Load,
    grips: &[grips::Grip],
    (origin, turn): (Vec3, replica::pose::Quat),
    span: Option<i64>,
    across: i64,
    bodies: &[Id],
) -> R<Vec<Vec3>> {
    if bodies.len() < 2 || bodies.len() > load.most() {
        return Err(refusal(
            "crew.size",
            "the load needs a declared grip for each carrier",
        ));
    }
    let Some(axis) = load.lies_along(turn)? else {
        // A part already standing uses the same declared holds and stances as the existing standing take.
        let sides: Vec<_> = bodies[2..]
            .iter()
            .copied()
            .zip(load.side_places())
            .collect();
        let holds = grips::assign(
            grips,
            load,
            (Vec3::ZERO, replica::pose::Quat::IDENTITY),
            bodies[0],
            bodies[1],
            &sides,
        )?;
        let end_holds = holds
            .get(..2)
            .ok_or_else(|| refusal("member.grip-missing", "the standing load has no end holds"))?;
        let ends = grips::standing(end_holds, load.half);
        let points: Vec<_> = bodies
            .iter()
            .enumerate()
            .map(|(index, body)| {
                let hold = holds
                    .iter()
                    .find(|hold| hold.body == *body)
                    .ok_or_else(|| refusal("member.grip-missing", show(*body)))?;
                let point = if index < 2 {
                    grips::stance(&ends[index]).0
                } else {
                    // Standing side carriers use their assigned hold's edge and the existing side reach.
                    let contact = hold.middle();
                    let side = sides[index - 2].1[1].signum();
                    Vec3::new(
                        contact.x,
                        0,
                        contact.z + side * sim::activity::carry::SIDE_REACH,
                    )
                };
                turn.rotate(point)
                    .and_then(|p| origin.plus(p))
                    .map_err(|e| refusal("member.pose", format!("{e:?}")))
            })
            .collect::<R<_>>()?;
        return Ok(points);
    };
    let middle = turn
        .rotate(load.middle)
        .and_then(|p| origin.plus(p))
        .map_err(|e| refusal("member.pose", format!("{e:?}")))?;
    let [back, front] = span.map_or_else(|| load.places(), |s| [-s, s]);
    [[front, across], [back, -across]]
        .into_iter()
        .chain(load.side_places().into_iter().take(bodies.len() - 2))
        .map(|place| {
            let a = Load::stand_at([0, 0], axis, [place[0], 0]);
            let b = Load::stand_at([0, 0], axis, [0, place[1]]);
            Vec3::new(a[0], 0, a[1])
                .plus(Vec3::new(b[0], 0, b[1]))
                .and_then(|p| Vec3::new(middle.x, 0, middle.z).plus(p))
                .map_err(|_| {
                    refusal(
                        "member.stance-invalid",
                        "member_across_mm gives an unrepresentable pickup station",
                    )
                })
        })
        .collect()
}

#[cfg(test)]
mod selection_tests {
    use super::*;

    #[test]
    fn precise_follow_finishes_integer_residuals_through_native_movement() {
        use replica::bodies::{Class, Family, Resource};
        use replica::pose::{Frame, Quat};
        use sim::{host::Runner, links::Doors, walk::town::Town};
        use skills::close::FollowArrival;
        for tick in [50_000, 125_000] {
            for delta in [[1, 0], [19, -1], [9_999, 1], [-19, 17]] {
                let imported = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
                let header = Header::read(&imported.log.0).unwrap();
                let ground = imported.nodes["ground"];
                let mut town = Town::new(
                    imported.tree.frozen(),
                    ground,
                    Doors::new(header, imported.rules, imported.tree.next()),
                )
                .unwrap();
                let id = |n| Id::new(replica::ids::Scope([0x64; 16]), n).unwrap();
                let (follower, leader) = (id(1), id(2));
                let mut runner = Runner::new(tick);
                for (who, x) in [(follower, -36_000_000), (leader, -34_600_000)] {
                    let body = town.surfaces[&ground]
                        .place(
                            who,
                            Frame {
                                node: ground,
                                slot: None,
                            },
                            Vec3::new(x, 0, 30_000_000),
                            Quat::IDENTITY,
                        )
                        .unwrap();
                    runner
                        .add_body(
                            Family {
                                name: Name::new("test:precise-follower").unwrap(),
                                resources: vec![Resource {
                                    name: Name::new("test:legs").unwrap(),
                                    class: Class::Locomotion,
                                    slot: None,
                                }],
                            },
                            body,
                        )
                        .unwrap();
                }
                let before = runner.controller.body(follower).unwrap().pose;
                let leader_before = runner.controller.body(leader).unwrap().pose;
                let goal = Vec3::new(
                    before.position.x + delta[0],
                    before.position.y,
                    before.position.z + delta[1],
                );
                let skill = skills::close::Follow::at(
                    leader,
                    [-1_400_000 + delta[0], delta[1]],
                    Some(20_000_000),
                )
                .with_arrival(FollowArrival::Exact { tick });
                runner.start(follower, Box::new(skill)).unwrap();
                let gap2 =
                    |p: Vec3| i128::from(goal.x - p.x).pow(2) + i128::from(goal.z - p.z).pow(2);
                let mut previous = gap2(before.position);
                for _ in 0..16 {
                    runner.tick(&mut town).unwrap();
                    let actual = runner.controller.body(follower).unwrap().pose;
                    let gap = gap2(actual.position);
                    assert!(
                        gap <= previous,
                        "a terminal input never overshoots the residual"
                    );
                    assert_eq!(actual.frame, before.frame);
                    assert_eq!(actual.support, before.support);
                    assert_eq!(runner.controller.body(leader).unwrap().pose, leader_before);
                    previous = gap;
                    if actual.position == goal {
                        break;
                    }
                }
                assert_eq!(
                    runner.controller.body(follower).unwrap().pose.position,
                    goal,
                    "finite native completion: dt={tick}, residual={delta:?}"
                );
                runner.tick(&mut town).unwrap();
                assert_eq!(
                    runner.controller.body(follower).unwrap().pose.position,
                    goal
                );
                assert_eq!(
                    runner.controller.input(follower).unwrap().velocity,
                    Vec3::ZERO
                );
            }
        }
    }

    // Direct manual-track experiments remain historical, unpassed evidence at
    // https://github.com/soulsimulation/souls/pull/6036 (source 32f17ab0).
    // They do not establish unsafe served admission; ordinary guarded Follow stays required.
    #[test]
    fn ordinary_follow_keeps_its_ten_millimetre_deadband() {
        use replica::bodies::{Class, Family, Resource};
        use replica::pose::{Frame, Quat};
        use sim::{host::Runner, links::Doors, walk::town::Town};
        for residual in [9_999, 10_000, 10_001] {
            let imported = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
            let header = Header::read(&imported.log.0).unwrap();
            let ground = imported.nodes["ground"];
            let mut town = Town::new(
                imported.tree.frozen(),
                ground,
                Doors::new(header, imported.rules, imported.tree.next()),
            )
            .unwrap();
            let body = |n| Id::new(replica::ids::Scope([0x62; 16]), n).unwrap();
            let (follower, leader) = (body(1), body(2));
            let mut runner = Runner::new(50_000);
            for (who, x) in [(follower, -36_000_000), (leader, -34_600_000)] {
                let stood = town.surfaces[&ground]
                    .place(
                        who,
                        Frame {
                            node: ground,
                            slot: None,
                        },
                        Vec3::new(x, 0, 30_000_000),
                        Quat::IDENTITY,
                    )
                    .unwrap();
                runner
                    .add_body(
                        Family {
                            name: Name::new("test:ordinary-follower").unwrap(),
                            resources: vec![Resource {
                                name: Name::new("test:legs").unwrap(),
                                class: Class::Locomotion,
                                slot: None,
                            }],
                        },
                        stood,
                    )
                    .unwrap();
            }
            let before = runner.controller.body(follower).unwrap().pose;
            let leader_before = runner.controller.body(leader).unwrap().pose;
            runner
                .start(
                    follower,
                    Box::new(skills::orders::follow(
                        leader,
                        (0, 0),
                        None,
                        Some([-1_400_000 + residual, 0]),
                        None,
                        20_000_000,
                    )),
                )
                .unwrap();
            runner.tick(&mut town).unwrap();
            let after = runner.controller.body(follower).unwrap().pose;
            if residual <= 10_000 {
                assert_eq!(after, before, "ordinary Follow retains its deadband");
                assert_eq!(
                    runner.controller.input(follower).unwrap().velocity,
                    Vec3::ZERO
                );
            } else {
                assert!(
                    after.position.x > before.position.x,
                    "outside the deadband it actually moves"
                );
                assert!(after.position.x <= before.position.x + residual);
                assert_eq!(after.frame, before.frame);
                assert_eq!(after.support, before.support);
            }
            assert_eq!(runner.controller.body(leader).unwrap().pose, leader_before);
            assert!(!runner.ended.contains_key(&follower));
        }
    }

    #[test]
    fn rejected_approach_keeps_the_original_reason_only_after_the_whole_crew_settles() {
        let id = |n| Id::new(replica::ids::Scope([0x61; 16]), n).unwrap();
        let walk = Walk {
            activity: id(1),
            body: id(2),
            soul: id(3),
            join: id(4),
            node: id(5),
            point: Vec3::new(68_633_000, 0, -23_393_000),
            facing: replica::pose::Quat::IDENTITY,
            crew: true,
            heading: Some([1_000_000, 0]),
        };
        // This control tests refusal propagation; the served sheet case supplies native admission.
        let reason = || {
            refusal(
                "part.out-of-reach",
                "the native Put refusal is retained verbatim",
            )
        };
        let refused = rejected_approach(walk.point, false, walk.clone(), reason()).unwrap_err();
        assert_eq!(
            (refused.name, refused.detail),
            (reason().name, reason().detail)
        );
        assert_eq!(
            rejected_approach(walk.point, true, walk.clone(), reason()).unwrap(),
            vec![walk.clone()],
            "a moving follower may finish even after the leader reaches the approach"
        );
        let away = Vec3::new(walk.point.x + skills::route::AT_SPOT + 1, 0, walk.point.z);
        assert_eq!(
            rejected_approach(away, false, walk.clone(), reason()).unwrap(),
            vec![walk],
            "a useful approach remains available"
        );
    }

    /// Static native admission: the original recorded sweep stays blocked, while the
    /// admitted aligned and exact-offered plans keep their checked sweeps and schedules.
    /// Neither branch executes its controller, material track, release or step aside here.
    #[test]
    fn adjacent_sheet_feed_distinguishes_recorded_and_exact_offered_poses() {
        let _ = adjacent_sheet_native_admission(replica::pose::Quat::IDENTITY, false);
    }

    #[test]
    fn adjacent_sheet_feed_is_invariant_under_equivalent_held_representations() {
        let identity =
            adjacent_sheet_native_admission(replica::pose::Quat::IDENTITY, true).unwrap();
        let held = replica::pose::Quat::new(1_073_741_821, 0, -84_331, 0).unwrap();
        let conjugate = adjacent_sheet_native_admission(held, true).unwrap();
        eprintln!(
            "same-world-segment native results: identity={identity:?}; conjugate={conjugate:?}"
        );
        assert!(identity.0, "both identity-offered native legs are admitted");
        assert!(
            identity.1,
            "identity representation retains the recorded small feed offer"
        );
        assert!(
            conjugate.0,
            "the same world legs must remain clear under an equivalent held representation"
        );
        assert!(
            conjugate.1,
            "the equivalent held representation admits a feed offer"
        );
        assert_eq!(
            identity.2, conjugate.2,
            "the physical terminal outline is unchanged"
        );
    }

    #[allow(clippy::type_complexity)]
    fn adjacent_sheet_native_admission(
        held_turn: replica::pose::Quat,
        representation_only: bool,
    ) -> Option<(bool, bool, ([[i64; 2]; 4], [i64; 2]))> {
        use crate::assembly::{Carrier, Feed, fed, fed_from, out_of_reach};
        use replica::activity::Role;
        use replica::bodies::{Class, Family, Resource, Want};
        use replica::effects::{Actor, Cause, Change, Part};
        use replica::pose::{Frame, Pose, Quat, Support};
        use replica::world_model::{Audience, Kind};
        use sim::links::Doors;
        use sim::walk::town::Town;
        const PLAN: &str =
            include_str!("../tests/edit_served/member_bay_single_high_first_v1.json");
        assert_eq!(
            replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
            "25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f"
        );
        let plan_entry = replica::rules::json::parse(PLAN).unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/construction");
        let mut entries = BTreeMap::new();
        for file in std::fs::read_dir(root).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_some_and(|x| x == "json") {
                let bytes = std::fs::read_to_string(path).unwrap();
                let e = replica::rules::json::parse(&bytes).unwrap();
                entries.insert(e.get("kind").unwrap().str().unwrap().to_owned(), e);
            }
        }
        entries.insert(
            plan_entry.get("kind").unwrap().str().unwrap().to_owned(),
            plan_entry.clone(),
        );
        let slots = plan_entry.get("slots").unwrap().obj().unwrap();
        let target = slots.last().unwrap();
        let sheet_kind = target.1.get("kinds").unwrap().arr().unwrap()[0]
            .str()
            .unwrap();
        let raw_load = Load::of(&entries[sheet_kind]).unwrap();
        let load = raw_load.held_at(Vec3::ZERO, held_turn).unwrap();
        assert_eq!(
            load.carried, 1_050_500,
            "native entry agrees with the recorded carried height"
        );
        let loads: BTreeMap<_, _> = entries
            .iter()
            .filter_map(|(kind, e)| Load::of(e).ok().map(|l| (kind.clone(), l)))
            .collect();
        let xyz = |value: &Json| {
            let a = value.arr().unwrap();
            let n = |k| match a[k] {
                Json::Int(v) => v as i64 * 1000,
                _ => panic!("coordinate"),
            };
            Vec3::new(n(0), n(1), n(2))
        };
        let site_at = Vec3::new(65_000_000, 0, -24_000_000);
        let target_at = xyz(target.1.get("at_mm").unwrap());
        let target_pose = (site_at.plus(target_at).unwrap(), Quat::IDENTITY);
        for exact in if representation_only {
            vec![true]
        } else {
            vec![false, true]
        } {
            let imported = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
            let mut tree = imported.tree;
            let mut rules = imported.rules;
            let ground = imported.nodes["ground"];
            let mut mint = Minter::new(Scope([0x63; 16]));
            let site = mint.mint().unwrap();
            let bodies = [mint.mint().unwrap(), mint.mint().unwrap()];
            let souls = [mint.mint().unwrap(), mint.mint().unwrap()];
            rules.souls.extend(souls);
            let pinned = |kind: &str| Name::new(&format!("{kind}@1220{:064x}", 1)).unwrap();
            let body_kind = pinned("test:sheet_body");
            let crew_kind = pinned("test:sheet_crew");
            let mut plan_kind = Kind {
                owner: "thing".into(),
                children: BTreeSet::new(),
                slots: BTreeMap::new(),
                hands: None,
                fields: Default::default(),
            };
            for (i, (_, slot)) in slots.iter().enumerate() {
                plan_kind.slots.insert(
                    i as u64 + 1,
                    BTreeSet::from([slot.get("kinds").unwrap().arr().unwrap()[0]
                        .str()
                        .unwrap()
                        .into()]),
                );
            }
            let plan_name = pinned(plan_entry.get("kind").unwrap().str().unwrap());
            rules.kinds.insert(plan_name.as_str().into(), plan_kind);
            for kind in loads.keys() {
                rules.kinds.insert(
                    pinned(kind).as_str().into(),
                    Kind {
                        owner: "thing".into(),
                        children: BTreeSet::new(),
                        slots: BTreeMap::new(),
                        hands: None,
                        fields: Default::default(),
                    },
                );
            }
            rules.kinds.insert(
                body_kind.as_str().into(),
                Kind {
                    owner: "family".into(),
                    children: BTreeSet::new(),
                    slots: BTreeMap::new(),
                    hands: None,
                    fields: Default::default(),
                },
            );
            rules.kinds.insert(
                crew_kind.as_str().into(),
                Kind {
                    owner: "activity".into(),
                    children: BTreeSet::new(),
                    slots: BTreeMap::from([(
                        sim::activity::carry::SLOT,
                        BTreeSet::from(["thing".into()]),
                    )]),
                    hands: None,
                    fields: Default::default(),
                },
            );
            let gkind = tree
                .node(tree.handle(ground).unwrap())
                .unwrap()
                .kind()
                .as_str()
                .to_owned();
            rules.kinds.get_mut(&gkind).unwrap().children.extend([
                "thing".into(),
                "body".into(),
                "test:sheet_crew".into(),
            ]);
            let header0 = Header::read(&imported.log.0).unwrap();
            let Value::Map(mut hf) = header0.to_value() else {
                panic!("header")
            };
            let Some(Value::Array(pins)) = hf.get_mut(&6) else {
                panic!("pins")
            };
            pins.extend(
                rules
                    .kinds
                    .keys()
                    .map(|k| Value::Text(Name::new(k).unwrap())),
            );
            pins.sort_by_key(|v| format!("{v:?}"));
            pins.dedup();
            let header = Header::read(&replica::encode::encode(&Value::Map(hf)).unwrap()).unwrap();
            let mut changes = vec![Change::Create {
                node: site,
                kind: plan_name,
                pose: Pose {
                    frame: Frame {
                        node: ground,
                        slot: None,
                    },
                    position: site_at,
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::from([(
                    sim::ground::scene::F_SLOTS,
                    Value::Array(
                        slots
                            .iter()
                            .enumerate()
                            .map(|(i, (_, sl))| {
                                let at = xyz(sl.get("at_mm").unwrap());
                                Value::Array(vec![
                                    Value::Uint(i as u64 + 1),
                                    replica::sky::int(at.x / 1000),
                                    replica::sky::int(at.y / 1000),
                                    replica::sky::int(at.z / 1000),
                                    Value::Uint(0),
                                    Value::Uint(1),
                                ])
                            })
                            .collect(),
                    ),
                )]),
            }];
            let mut stocks = BTreeMap::new();
            for (i, (name, slot)) in slots.iter().enumerate().take(slots.len() - 1) {
                let id = mint.mint().unwrap();
                stocks.insert(name.clone(), id);
                changes.push(Change::Create {
                    node: id,
                    kind: pinned(slot.get("kinds").unwrap().arr().unwrap()[0].str().unwrap()),
                    pose: Pose {
                        frame: Frame {
                            node: site,
                            slot: Some(i as u64 + 1),
                        },
                        position: Vec3::ZERO,
                        orientation: Quat::IDENTITY,
                        support: Support::Slot,
                    },
                    audience: Audience::Everyone,
                    fields: sim::ground::scene::solids_for_entry(
                        &entries[slot.get("kinds").unwrap().arr().unwrap()[0].str().unwrap()],
                    )
                    .expect("valid native part geometry")
                    .map(|solids| BTreeMap::from([(sim::ground::scene::F_SOLIDS, solids)]))
                    .unwrap_or_default(),
                });
            }
            for (name, slot) in slots.iter().take(slots.len() - 1) {
                for join in slot.get("joins").and_then(Json::arr).unwrap_or(&[]) {
                    let other = join.get("to").and_then(Json::str).unwrap();
                    if let Some(to) = stocks.get(other) {
                        changes.push(Change::Link {
                            link: mint.mint().unwrap(),
                            ty: Name::new("mars:joint").unwrap(),
                            ends: [stocks[name], *to],
                            owner: replica::world_model::End::First,
                            audience: Audience::Everyone,
                        });
                    }
                }
            }
            let mut made =
                crate::carrier::entry(&tree, ground, changes, 0, Cause::World, Actor::World)
                    .unwrap();
            let structure = sim::structure::Structure::from_entries(&Json::Obj(
                entries
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            ));
            structure
                .check(&tree, std::slice::from_ref(&made))
                .expect("the static supports and all authored joints are real");
            made.envelope.sequence = tree.next();
            tree.commit(
                &header,
                &Part::of_effects(header.hash().to_bytes(), vec![made]).unwrap(),
                &rules,
            )
            .unwrap();
            let fixed = bay_fixed(&tree, &loads, ground, site, site, 0).unwrap();
            let entries_value = Json::Obj(
                entries
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            );
            let structure = sim::structure::Structure::from_entries(&entries_value);
            let mut assembly =
                crate::assembly::Assembly::new(header.clone(), rules.clone(), structure);
            assembly.symmetric = crate::assembly::symmetric_kinds(&entries_value);
            assembly.slot_turns = crate::assembly::slot_turns(&entries_value);
            let [w, x, y, z] = held_turn.parts();
            let inverse = Quat::new(w, -x, -y, -z)
                .or_else(|_| Quat::new(-w, x, y, z))
                .unwrap();
            let current_material = inverse.then(held_turn).unwrap();
            assert_eq!(
                current_material,
                Quat::IDENTITY,
                "the represented material orientation is unchanged"
            );
            let turn = assembly
                .seating_turn(
                    sheet_kind,
                    plan_entry.get("kind").unwrap().str().unwrap(),
                    Some(slots.len() as u64),
                    current_material,
                    target_pose.1,
                )
                .unwrap();
            let end_q = target_pose.1.then(turn).unwrap().then(inverse).unwrap();
            // The actual recorded held position is zero in both representations.
            let off = end_q.rotate(Vec3::ZERO).unwrap();
            let to = (target_pose.0.minus(off).unwrap(), end_q);
            let legs = std::cell::RefCell::new(Vec::new());
            let clear = |_: &Tree, a, b| {
                let result = sim::activity::carry::node_way(&fixed, &load, 0, a, b);
                legs.borrow_mut()
                    .push((a, b, result.as_ref().err().map(|e| format!("{e:?}"))));
                result
            };
            let bears =
                |_: &Tree, at| sim::activity::carry::node_bears(&fixed, &load, 0, at).unwrap();
            let same_legs = representation_only.then(|| {
                let identity_load = raw_load.held_at(Vec3::ZERO, Quat::IDENTITY).unwrap();
                let identity_end = (target_pose.0, target_pose.1.then(turn).unwrap());
                let identity_clear = |_: &Tree, a, b| {
                    sim::activity::carry::node_way(&fixed, &identity_load, 0, a, b)
                };
                let identity_bears = |_: &Tree, at| {
                    sim::activity::carry::node_bears(&fixed, &identity_load, 0, at).unwrap()
                };
                let common = fed_from(&tree, identity_end, identity_load.carried, &Feed {
                    most: 2 * identity_load.half_length + crate::assembly::PUT_REACH,
                    half_length: identity_load.half_length,
                    place: identity_load.places()[1],
                    clear: &identity_clear,
                    bears: &identity_bears,
                    walk: &|_, _, _, _| panic!("fed_from must not ask for a carrier walk"),
                }).expect("the actual identity native offer supplies the shared world legs");
                let from = (common.0, to.1);
                let via = (Vec3::new(common.0.x, to.0.y, common.0.z), to.1);
                let lift = clear(&tree, from, via);
                let slide = clear(&tree, via, to);
                eprintln!("same identity-offered WORLD legs held={held_turn:?}: from={from:?}; via={via:?}; to={to:?}; first={lift:?}; second={slide:?}");
                (lift.is_ok(), slide.is_ok())
            });
            let offered = fed_from(
                &tree,
                to,
                load.carried,
                &Feed {
                    most: 2 * load.half_length + crate::assembly::PUT_REACH,
                    half_length: load.half_length,
                    place: load.places()[1],
                    clear: &clear,
                    bears: &bears,
                    walk: &|_, _, _, _| {
                        panic!("fed_from must not invent or ask for a carrier walk")
                    },
                },
            );
            if representation_only {
                let same_legs = same_legs.unwrap();
                let terminal = sim::activity::carry::outline_at(&load, to, 0).unwrap();
                eprintln!(
                    "held-local={held_turn:?}; end={to:?}; same-world-legs={same_legs:?}; terminal={terminal:?}; offered={offered:?}"
                );
                for (a, b, refused) in legs.borrow().iter() {
                    eprintln!("native attempted leg {a:?} -> {b:?}: {refused:?}");
                    if refused.is_some() {
                        for (index, (quad, height)) in
                            fixed.quads.iter().zip(&fixed.heights).enumerate()
                        {
                            let one = sim::activity::carry::Fixed::with_heights(
                                vec![*quad],
                                vec![*height],
                            );
                            if let Err(reason) =
                                sim::activity::carry::node_way(&one, &load, 0, *a, *b)
                            {
                                eprintln!(
                                    "blocking native quad {index}: {quad:?}, span={height:?}: {reason:?}"
                                );
                            }
                        }
                    }
                }
                return Some((same_legs.0 && same_legs.1, offered.is_some(), terminal));
            }
            let offered = offered.expect("native geometry offers an approach");
            // fed_from reads only native clear; the real feed below uses the complete native walk checks.
            let from = if exact {
                (offered.0, Quat::IDENTITY)
            } else {
                (
                    Vec3::new(67_371_718, 1_050_500, -23_397_181),
                    Quat::new(1_073_740_348, 0, -1_780_331, 0).unwrap(),
                )
            };
            let feet = if exact {
                [
                    Vec3::new(from.0.x + 1_264_000, 0, from.0.z),
                    Vec3::new(from.0.x - 1_264_000, 0, from.0.z),
                ]
            } else {
                [
                    Vec3::new(68_633_000, 0, -23_393_000),
                    Vec3::new(66_110_436, 0, -23_401_363),
                ]
            };
            let mut body_changes = Vec::new();
            for (body, at) in bodies.into_iter().zip(feet) {
                body_changes.push(Change::Create {
                    node: body,
                    kind: body_kind.clone(),
                    pose: Pose {
                        frame: Frame {
                            node: ground,
                            slot: None,
                        },
                        position: at,
                        orientation: Quat::IDENTITY,
                        support: Support::Surface {
                            surface: ground,
                            height: 0,
                        },
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                });
            }
            let mut made =
                crate::carrier::entry(&tree, ground, body_changes, 0, Cause::World, Actor::World)
                    .unwrap();
            made.envelope.sequence = tree.next();
            tree.commit(
                &header,
                &Part::of_effects(header.hash().to_bytes(), vec![made]).unwrap(),
                &rules,
            )
            .unwrap();
            let town = Town::new(
                tree.frozen(),
                ground,
                Doors::new(header.clone(), rules.clone(), tree.next()),
            )
            .unwrap();
            let mut controller = Controller::new();
            for (body, at) in bodies.into_iter().zip(feet) {
                controller
                    .add(
                        Family {
                            name: body_kind.clone(),
                            resources: vec![Resource {
                                name: Name::new("test:hands").unwrap(),
                                class: Class::Manipulator,
                                slot: None,
                            }],
                        },
                        town.surfaces[&ground]
                            .place(
                                body,
                                Frame {
                                    node: ground,
                                    slot: None,
                                },
                                at,
                                Quat::IDENTITY,
                            )
                            .unwrap(),
                    )
                    .unwrap();
            }
            let roles: Vec<_> = ["test:front", "test:back"]
                .into_iter()
                .map(|name| Role {
                    name: Name::new(name).unwrap(),
                    place: Name::new("souls:here").unwrap(),
                    claims: vec![Want::All(Class::Manipulator)],
                    mv: None,
                    stands: vec![],
                    within: None,
                    link: None,
                    least: 1,
                    turns: true,
                })
                .collect();
            let mut acts = Activities::new(
                header.clone(),
                rules.clone(),
                tree.next(),
                vec![ActivityKind {
                    name: crew_kind.clone(),
                    revision: 1,
                    roles: roles.clone(),
                    proposal_lasts: 60_000_000,
                    leave_within: 0,
                    most: 2,
                    beat: false,
                    follows: None,
                }],
            );
            let ask = Ask {
                soul: souls[0],
                intent: mint.mint().unwrap(),
                at: 1,
            };
            let crew = acts
                .propose(&mut tree, &mut mint, ask, &crew_kind, ground)
                .unwrap();
            for i in 0..2 {
                let join_intent = mint.mint().unwrap();
                acts.join(
                    &mut tree,
                    &mut mint,
                    &mut controller,
                    Ask {
                        soul: souls[i],
                        intent: join_intent,
                        at: 1,
                    },
                    bodies[i],
                    crew,
                    &roles[i].name,
                    1,
                )
                .unwrap();
            }
            acts.start(&mut tree, &mut controller, ask, crew).unwrap();
            let part = mint.mint().unwrap();
            let mut made = crate::carrier::entry(
                &tree,
                crew,
                vec![Change::Create {
                    node: part,
                    kind: pinned(sheet_kind),
                    pose: Pose {
                        frame: Frame {
                            node: crew,
                            slot: Some(sim::activity::carry::SLOT),
                        },
                        position: Vec3::ZERO,
                        orientation: Quat::IDENTITY,
                        support: Support::Slot,
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                }],
                1,
                Cause::World,
                Actor::World,
            )
            .unwrap();
            made.envelope.sequence = tree.next();
            tree.commit(
                &header,
                &Part::of_effects(header.hash().to_bytes(), vec![made]).unwrap(),
                &rules,
            )
            .unwrap();
            let mut carry = Carry::new(
                crew,
                part,
                ground,
                Audience::Everyone,
                header.clone(),
                rules.clone(),
            );
            carry.load = load;
            carry.span = apart(feet[0], feet[1]);
            carry.turn_to(&mut tree, 2, from.0, from.1).unwrap();
            let assigned = grips::assign(
                &grips::grips_of(&entries[sheet_kind]).unwrap(),
                &load,
                (Vec3::ZERO, Quat::IDENTITY),
                bodies[0],
                bodies[1],
                &[],
            )
            .unwrap();
            let carriers: Vec<_> = assigned
                .iter()
                .map(|hold| Carrier {
                    body: hold.body,
                    feet: feet[bodies.iter().position(|b| *b == hold.body).unwrap()],
                    reach: 2_060_000,
                    grip: hold.middle(),
                    hands: Some(hold.hands),
                })
                .collect();
            out_of_reach(&carriers, from).expect("every real member reaches its native sheet hold");
            let walk = |_: &Tree, body, a: Vec3, b: Vec3| {
                if !way_is_ground(&controller, &town, ground, body, a, b) {
                    return false;
                }
                // Match the engine's Feed walk exactly, including every seated part's footprint.
                let r = sim::ground::HUMAN_RADIUS * 1000;
                let n = (apart(a, b) / WALK_STEP).max(1);
                (0..=n).all(|k| {
                    let at = |u: i64, v: i64| {
                        u + (i128::from(v - u) * i128::from(k) / i128::from(n)) as i64
                    };
                    let (x, z) = (at(a.x, b.x), at(a.z, b.z));
                    fixed
                        .hit(&[
                            [x - r, z - r],
                            [x + r, z - r],
                            [x + r, z + r],
                            [x - r, z + r],
                        ])
                        .is_none()
                })
            };
            let feed = Feed {
                most: 2 * load.half_length + crate::assembly::PUT_REACH,
                half_length: load.half_length,
                place: load.places()[1],
                clear: &clear,
                bears: &bears,
                walk: &walk,
            };
            let result = fed(&tree, &carriers, from, to, &feed);
            eprintln!(
                "isolated native sheet admission exact={exact}; from={from:?}; offered={offered:?}; result={result:?}"
            );
            // The recorded straight-up/then-slide path still meets the adjacent sheet.
            // Admission now selects the approved alignment only after this load sweep fails.
            let original_via = (Vec3::new(from.0.x, to.0.y, from.0.z), from.1);
            let original_sweeps =
                clear(&tree, from, original_via).and_then(|()| clear(&tree, original_via, to));
            if !exact {
                let error = original_sweeps.expect_err("recorded original sweep stays blocked");
                assert_eq!(error.name, "part.way-blocked");
                assert!(error.detail.contains("64086"));
            }
            let admitted = result.expect("both recorded and exact-offered feeds are admitted");
            clear(&tree, from, admitted.via).expect("admitted first load sweep");
            clear(&tree, admitted.via, to).expect("admitted second load sweep");
            let tick = sim::activity::carry::HOIST_TICK;
            for k in 0..=admitted.rise / tick {
                let node =
                    sim::activity::carry::between(from, admitted.via, (0, admitted.rise), k * tick)
                        .unwrap();
                out_of_reach(&carriers, node)
                    .expect("both actual hand contacts reach every first-leg sample");
            }
            if !exact {
                assert_eq!(admitted.via.0.z, -23_393_000);
                assert_eq!(admitted.via.1, Quat::IDENTITY);
                assert_eq!(admitted.rise, 2_400_000);
                assert_eq!(admitted.walks.len(), 1);
                let [(released, release_at)] = admitted.lets.as_slice() else {
                    panic!("one scheduled release: {:?}", admitted.lets);
                };
                assert_eq!(*release_at, 2_650_000);
                let [(aside, aside_at)] = admitted.asides.as_slice() else {
                    panic!("one scheduled step aside: {:?}", admitted.asides);
                };
                assert_eq!((aside.body, *aside_at), (*released, *release_at));
                assert_eq!(apart(aside.from, aside.to), 600_000);
                // A successful aligned alternative never bypasses a blocked aligned sweep.
                // This is an explicit refusal injection, independent of the native-site sweeps above.
                let blocked = Feed {
                    clear: &|_: &Tree, _, _| {
                        Err(refusal("part.way-blocked", "both feed paths blocked"))
                    },
                    ..feed
                };
                let error = fed(&tree, &carriers, from, to, &blocked)
                    .expect_err("blocking both paths still refuses the complete feed");
                assert_eq!(error.name, "part.way-blocked");
                assert_eq!(error.detail, "both feed paths blocked");
            }
            assert_eq!(acts.members(crew).unwrap().len(), 2);
            assert_eq!(
                tree.node(tree.handle(part).unwrap()).unwrap().parent(),
                Some(crew)
            );
            assert_eq!(stocks.len(), 12);
            for (name, slot) in slots.iter().take(slots.len() - 1) {
                assert!(tree.handle(stocks[name]).is_some());
                for join in slot.get("joins").and_then(Json::arr).unwrap_or(&[]) {
                    let other = join.get("to").and_then(Json::str).unwrap();
                    if let Some(to) = stocks.get(other) {
                        assert!(tree.links_at(stocks[name]).iter().any(
                            |link| tree.ty(link).as_str() == "mars:joint" && link.other == *to
                        ));
                    }
                }
            }
        }
        None
    }

    // #5955: endpoint/reach reduction only. The served case must additionally prove the
    // admitted pickup and feed tracks, support, and the two real standing holders.
    fn pickup_station_clearance(points: &[Vec3], load: &Load, grips: &[grips::Grip]) {
        use crate::assembly::{Crew, Stood, out_of_reach};
        use replica::pose::Quat;
        let body = |n| Id::new(replica::ids::Scope([0x59; 16]), n).unwrap();
        let turn = sim::activity::carry::yaw_toward([
            points[0].x - points[1].x,
            points[0].z - points[1].z,
        ])
        .unwrap();
        let [w, x, y, z] = turn.parts();
        let inside = Quat::new(w, -x, -y, -z).unwrap();
        let middle = inside.rotate(load.middle).unwrap();
        let slot = Vec3::new(-middle.x, 0, -middle.z);
        let crew = Crew {
            load,
            grips,
            front: Stood {
                body: body(1),
                feet: points[0],
                reach: 2_060_000,
            },
            back: Stood {
                body: body(2),
                feet: points[1],
                reach: 2_060_000,
            },
            sides: &[],
        };
        let carriers = crew.carriers((slot, inside)).unwrap();
        let height = load.held_at(slot, inside).unwrap().carried;
        out_of_reach(&carriers, (Vec3::new(0, height, 0), turn)).unwrap();
        assert_eq!(
            points[0].x + points[1].x,
            0,
            "take preserves the load midpoint"
        );
        assert_eq!(
            points[0].z + points[1].z,
            0,
            "take preserves the load midpoint"
        );
        let ring = |x: i64, z: i64, hx: i64, hz: i64| {
            [
                [x - hx, z - hz],
                [x + hx, z - hz],
                [x + hx, z + hz],
                [x - hx, z + hz],
            ]
        };
        let beam = ring(0, 0, load.half.x, load.half.z);
        let frame = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/construction/rack_upright_12ft.json"
        ))
        .unwrap();
        let solids = frame
            .get("geometry")
            .unwrap()
            .get("solids_mm")
            .unwrap()
            .arr()
            .unwrap();
        for p in points {
            assert!(
                !sim::ground::cut_round(&beam, [p.x, p.z], sim::ground::HUMAN_RADIUS),
                "declared pickup station would be buried by the final beam: {p:?}"
            );
            // The V1 beam lies at x=-572 mm between frames at z=+/-1547 mm.
            for z in [-1_547_000, 1_547_000] {
                for solid in solids {
                    let a = solid.arr().unwrap();
                    let n = |k: usize| match a[k] {
                        Json::Int(n) => i64::try_from(n).unwrap() * 1000,
                        _ => panic!("solid number"),
                    };
                    let post = ring(n(0) + 572_000, z + n(1), n(2), n(3));
                    assert!(
                        !sim::ground::cut_round(&post, [p.x, p.z], sim::ground::HUMAN_RADIUS),
                        "pickup station meets a supporting post: {p:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn declared_beam_pickup_stations_clear_the_final_part_and_posts() {
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/construction/deck_beam.json"
        ));
        let entry = entry.unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let span = match entry
            .get("state")
            .unwrap()
            .get("member_stand_mm")
            .unwrap()
            .get("default")
            .unwrap()
        {
            Json::Int(n) => i64::try_from(*n).unwrap() * 1000,
            _ => panic!("declared station"),
        };
        let bodies = [1, 2].map(|n| Id::new(replica::ids::Scope([0x59; 16]), n).unwrap());
        let points = take_places(
            &load,
            &grips,
            (Vec3::ZERO, replica::pose::Quat::IDENTITY),
            Some(span),
            member_across(Some(&entry)).unwrap(),
            &bodies,
        )
        .unwrap();
        pickup_station_clearance(&points, &load, &grips);
    }

    #[test]
    fn opposite_side_pickup_station_geometry_control() {
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/construction/deck_beam.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let axis = load
            .lies_along(replica::pose::Quat::IDENTITY)
            .unwrap()
            .unwrap();
        let points = [[850_000, 450_000], [-850_000, -450_000]].map(|station| {
            let p = Load::stand_at([0, 0], axis, station);
            Vec3::new(p[0], 0, p[1])
        });
        pickup_station_clearance(&points, &load, &grips);
    }

    #[test]
    fn pickup_station_field_is_optional_signed_and_checked() {
        let entry = |field: &str| {
            replica::rules::json::parse(&format!(r#"{{"state":{{"member_across_mm":{field}}}}}"#))
                .unwrap()
        };
        assert_eq!(member_across(None).unwrap(), 0);
        assert_eq!(member_across(Some(&Json::Null)).unwrap(), 0);
        let wrong = replica::rules::json::parse(
            r#"{"state":{"member_across_m":{"type":"int","unit":"mm","default":450}}}"#,
        )
        .unwrap();
        assert_eq!(member_across(Some(&wrong)).unwrap(), 0);
        for n in [-450, 0, 450] {
            let field = format!(r#"{{"type":"int","unit":"mm","default":{n}}}"#);
            assert_eq!(member_across(Some(&entry(&field))).unwrap(), n * 1000);
        }
        for field in [
            "null",
            "{}",
            r#"{"type":"int","unit":"mm","default":"450"}"#,
            r#"{"type":"text","unit":"mm","default":450}"#,
            r#"{"type":"int","unit":"m","default":450}"#,
            r#"{"type":"int","unit":"mm","default":9223372036854775808}"#,
            r#"{"type":"int","unit":"mm","default":9223372036854775807}"#,
            r#"{"type":"int","unit":"mm","default":-9223372036854775808}"#,
        ] {
            let error = member_across(Some(&entry(field))).unwrap_err();
            assert_eq!(error.name, "member.stance-invalid");
            assert!(error.detail.contains("member_across_mm"));
        }
    }

    #[test]
    fn pickup_station_coordinate_overflow_is_a_named_refusal() {
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/construction/deck_beam.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let field = replica::rules::json::parse(r#"{"state":{"member_across_mm":{"type":"int","unit":"mm","default":9223372036854775}}}"#).unwrap();
        let across = member_across(Some(&field)).unwrap();
        let bodies = [1, 2].map(|n| Id::new(replica::ids::Scope([0x59; 16]), n).unwrap());
        let refused = take_places(
            &load,
            &grips,
            (
                Vec3::new(-1_000_000_000, 0, 0),
                replica::pose::Quat::IDENTITY,
            ),
            Some(850_000),
            across,
            &bodies,
        )
        .unwrap_err();
        assert_eq!(refused.name, "member.stance-invalid");
        assert!(refused.detail.contains("member_across_mm"));
    }

    #[test]
    fn pickup_station_vector_sum_overflow_is_a_named_refusal() {
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/construction/deck_beam.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let field = replica::rules::json::parse(r#"{"state":{"member_across_mm":{"type":"int","unit":"mm","default":-9223372036854775}}}"#).unwrap();
        let across = member_across(Some(&field)).unwrap();
        let bodies = [1, 2].map(|n| Id::new(replica::ids::Scope([0x59; 16]), n).unwrap());
        let refused = take_places(
            &load,
            &grips,
            (Vec3::ZERO, replica::pose::Quat::from_yaw_mdeg(57).unwrap()),
            Some(850_000),
            across,
            &bodies,
        )
        .unwrap_err();
        assert_eq!(refused.name, "member.stance-invalid");
        assert!(refused.detail.contains("member_across_mm"));
    }

    #[test]
    fn pickup_station_far_feet_delta_is_a_named_refusal() {
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/construction/deck_beam.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let field = replica::rules::json::parse(r#"{"state":{"member_across_mm":{"type":"int","unit":"mm","default":9223372036854775}}}"#).unwrap();
        let across = member_across(Some(&field)).unwrap();
        let bodies = [1, 2].map(|n| Id::new(replica::ids::Scope([0x59; 16]), n).unwrap());
        let points = take_places(
            &load,
            &grips,
            (Vec3::ZERO, replica::pose::Quat::IDENTITY),
            Some(850_000),
            across,
            &bodies,
        )
        .unwrap();
        assert_eq!(points[0].x, -9_223_372_036_854_775_000);
        let refused = pickup_delta(Vec3::new(1_000_000, 0, 0), points[0]).unwrap_err();
        assert_eq!(refused.name, "member.stance-invalid");
        assert!(refused.detail.contains("member_across_mm"));
        // The facing call needs the same guard for middle minus station, including either axis.
        for station in [Vec3::new(i64::MIN, 0, 0), Vec3::new(0, 0, i64::MIN)] {
            assert_eq!(
                pickup_delta(Vec3::ZERO, station).unwrap_err().name,
                "member.stance-invalid"
            );
        }
        assert_eq!(
            pickup_delta(Vec3::new(i64::MIN, 0, i64::MIN), Vec3::ZERO)
                .unwrap_err()
                .name,
            "member.stance-invalid"
        );
        assert_eq!(
            pickup_delta(Vec3::ZERO, Vec3::new(-450_000, 0, 850_000)).unwrap(),
            [450_000, -850_000]
        );
    }

    #[test]
    fn pickup_stations_rotate_signed_across_and_keep_extra_carriers() {
        use replica::pose::Quat;
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/carpentry/shade_cloth.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let bodies = [1, 2, 3, 4].map(|n| Id::new(replica::ids::Scope([0x59; 16]), n).unwrap());
        for yaw in [0, 90000, 180000, 270000] {
            let turn = Quat::from_yaw_mdeg(yaw).unwrap();
            let origin = Vec3::new(3_000_000, 0, -2_000_000);
            let zero =
                take_places(&load, &grips, (origin, turn), Some(850_000), 0, &bodies).unwrap();
            for across in [-450_000, 450_000] {
                let points = take_places(
                    &load,
                    &grips,
                    (origin, turn),
                    Some(850_000),
                    across,
                    &bodies,
                )
                .unwrap();
                assert_eq!(points[0].x + points[1].x, zero[0].x + zero[1].x);
                assert_eq!(points[0].z + points[1].z, zero[0].z + zero[1].z);
                assert_eq!(&points[2..], &zero[2..]);
                let axis = load.lies_along(turn).unwrap().unwrap();
                let middle = turn.rotate(load.middle).unwrap().plus(origin).unwrap();
                for (point, station) in points.iter().zip([[850_000, across], [-850_000, -across]])
                {
                    let p = Load::stand_at([middle.x, middle.z], axis, station);
                    assert_eq!(*point, Vec3::new(p[0], 0, p[1]));
                }
            }
        }
    }

    #[test]
    fn idle_parent_clearance_uses_only_admitted_feet_and_original_join() {
        let id = |n| Id::new(replica::ids::Scope([0x53; 16]), n).unwrap();
        let member = replica::activity::Member {
            role: Name::new("test:member").unwrap(),
            body: id(1),
            soul: id(2),
            link: id(3),
            intent: id(4),
        };
        let feet = [Vec3::new(0, 0, 10_000), Vec3::new(0, 0, 800_000)];
        let cut = |p: Vec3| Ok(p.z.abs() < 500_000);
        let walk = idle_clearance_walk(id(5), &member, id(6), Vec3::ZERO, &feet, &cut, &|_| true)
            .unwrap()
            .expect("the idle member must clear the future cut before Put");
        assert_eq!(
            (walk.activity, walk.body, walk.soul, walk.join),
            (id(5), id(1), id(2), id(4))
        );
        assert_eq!(walk.point, feet[1]);
        assert!(!walk.crew);
        assert!(
            idle_clearance_walk(id(5), &member, id(6), feet[1], &feet, &cut, &|_| true)
                .unwrap()
                .is_none(),
            "actual clear feet need no new move"
        );
        let near_but_inside = idle_clearance_walk(
            id(5),
            &member,
            id(6),
            Vec3::new(0, 0, 490_000),
            &[Vec3::new(0, 0, 510_000)],
            &cut,
            &|_| true,
        );
        assert_eq!(
            near_but_inside.unwrap_err().name,
            "member.clearance-waiting",
            "ordinary walk tolerance must not count an occupied actual point as clear"
        );
        let refused =
            idle_clearance_walk(id(5), &member, id(6), Vec3::ZERO, &feet, &cut, &|_| false);
        assert_eq!(refused.unwrap_err().name, "member.clearance-waiting");
    }

    #[test]
    fn cloth_take_places_include_every_required_side_carrier() {
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/carpentry/shade_cloth.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let bodies = [1, 2, 3, 4].map(|n| Id::new(replica::ids::Scope([1; 16]), n).unwrap());
        let points = take_places(
            &load,
            &grips,
            (Vec3::ZERO, replica::pose::Quat::IDENTITY),
            None,
            0,
            &bodies,
        )
        .unwrap();
        assert_eq!(
            points.len(),
            bodies.len(),
            "every required carrier must receive its existing approach station"
        );
        let axis = load
            .lies_along(replica::pose::Quat::IDENTITY)
            .unwrap()
            .unwrap();
        for (point, place) in points[2..].iter().zip(load.side_places()) {
            let expected = Load::stand_at([0, 0], axis, place);
            assert_eq!(*point, Vec3::new(expected[0], 0, expected[1]));
        }
    }

    #[test]
    fn a_shade_rail_approach_keeps_the_load_clear_of_the_bent_posts() {
        use crate::assembly::{Crew, Stood, admitted_from_with_way, walk_clear};
        use replica::pose::Quat;
        use sim::activity::carry::{Fixed, node_way};
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/carpentry/timber_rail.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let bodies = [1, 2].map(|n| Id::new(replica::ids::Scope([1; 16]), n).unwrap());
        let points = take_places(
            &load,
            &grips,
            (Vec3::new(4_700_000, 0, 0), Quat::IDENTITY),
            None,
            0,
            &bodies,
        )
        .unwrap();
        let crew = Crew {
            load: &load,
            grips: &grips,
            front: Stood {
                body: bodies[0],
                feet: points[0],
                reach: 2_060_000,
            },
            back: Stood {
                body: bodies[1],
                feet: points[1],
                reach: 2_060_000,
            },
            sides: &[],
        };
        let carriers = crew.carriers(load.held().unwrap()).unwrap();
        let yaw = Quat::from_yaw_mdeg(-90_000).unwrap();
        let from = (Vec3::new(4_700_000, load.carried, 0), yaw);
        let to = (Vec3::new(-850_000, 1_900_000 + load.middle.y, 0), yaw);
        // The first rail goes to the left side, past the actual right-hand bent posts.
        // Its retained front destination was x=117 mm relative to the site, still beyond those posts.
        let fixed = Fixed::with_heights(
            [-1_500_000, 1_500_000]
                .into_iter()
                .map(|z| {
                    [
                        [800_000, z - 50_000],
                        [900_000, z - 50_000],
                        [900_000, z + 50_000],
                        [800_000, z + 50_000],
                    ]
                })
                .collect(),
            vec![[0, 1_800_000]; 2],
        );
        let walkable = |_: Id, a: Vec3, b: Vec3| walk_clear(&fixed, a, b);
        let incoming = |at| node_way(&fixed, &load, 0, from, (at, yaw)).is_ok();
        assert_eq!(
            admitted_from_with_way(&carriers, bodies, from, to, &walkable, &incoming),
            None,
            "every left-rail set-in candidate crosses the opposite posts; use the existing feed fallback"
        );
        let right = (Vec3::new(850_000, to.0.y, 0), yaw);
        let at = admitted_from_with_way(&carriers, bodies, from, right, &walkable, &incoming)
            .expect("the near-side rail retains a clear existing approach");
        node_way(&fixed, &load, 0, from, (at, yaw)).unwrap();
    }

    #[test]
    fn beam_recovery_station_diagnostics_keep_the_old_refusal_and_candidate_clearance() {
        use crate::assembly::{Crew, Stood, admitted_clear_from, out_of_reach};
        use replica::pose::{Frame, Pose, Quat, Support};
        let conj = |q: Quat| {
            let [w, x, y, z] = q.parts();
            Quat::new(w, -x, -y, -z)
        };
        use sim::activity::carry::yaw_toward;
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/construction/deck_beam.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let id = |n| Id::new(replica::ids::Scope([0x68; 16]), n).unwrap();
        let bodies = [id(1), id(2)];
        let origin = Vec3::new(69_235_265, 0, -24_002_997);
        let previous_turn = Quat::new(743_926_663, 0, -774_270_382, 0).unwrap();
        let previous_inside = Quat::new(757_678_209, 0, 760_818_793, 0).unwrap();
        let part_turn = previous_turn.then(previous_inside).unwrap();
        let previous = take_places(
            &load,
            &grips,
            (origin, part_turn),
            Some(800_000),
            0,
            &bodies,
        )
        .unwrap();
        let actual = [
            Vec3::new(69_203_413, 0, -23_206_325),
            Vec3::new(69_267_117, 0, -24_799_669),
        ];
        let errors: Vec<_> = actual
            .iter()
            .zip(&previous)
            .map(|(a, p)| Vec3::new(a.x - p.x, 0, a.z - p.z))
            .collect();
        assert!(
            errors
                .iter()
                .all(|e| i128::from(e.x).pow(2) + i128::from(e.z).pow(2) <= 50_000_i128.pow(2))
        );
        let facts = testworld::generate(1, 0).unwrap();
        let imported = import_eden::load(&facts.text).unwrap();
        let mut tree = imported.tree;
        let header = Header::read(&imported.log.0).unwrap();
        let ground = imported.nodes["ground"];
        let part = id(3);
        let mut effect = crate::carrier::entry(
            &tree,
            ground,
            vec![Change::Create {
                node: part,
                kind: tree
                    .node(tree.handle(ground).unwrap())
                    .unwrap()
                    .kind()
                    .clone(),
                pose: Pose {
                    frame: Frame {
                        node: ground,
                        slot: None,
                    },
                    position: origin,
                    orientation: part_turn,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                },
                audience: replica::world_model::Audience::Everyone,
                fields: BTreeMap::from([(
                    sim::ground::scene::F_SOLIDS,
                    Value::Array(vec![Value::Array(
                        [0, 0, 25, 1371, 0, 0, 102].map(Value::Uint).to_vec(),
                    )]),
                )]),
            }],
            0,
            Cause::World,
            Actor::World,
        )
        .unwrap();
        effect.envelope.sequence = tree.next();
        tree.apply(
            &header,
            &replica::effects::Part::of_effects(header.hash().to_bytes(), vec![effect]).unwrap(),
        )
        .unwrap();
        let to = (
            Vec3::new(64_428_000, 500_000, -24_000_000),
            conj(previous_inside).unwrap(),
        );
        let clear = |at| {
            !sim::ground::scene::cut_at(
                &tree,
                ground,
                part,
                Frame {
                    node: ground,
                    slot: None,
                },
                to.0,
                Quat::IDENTITY,
                sim::ground::HUMAN_RADIUS,
                at,
            )
            .unwrap()
        };
        let admit = |span| {
            let points =
                take_places(&load, &grips, (origin, part_turn), Some(span), 0, &bodies).unwrap();
            let feet: Vec<_> = points
                .iter()
                .zip(&errors)
                .map(|(p, e)| p.plus(*e).unwrap())
                .collect();
            let turn = yaw_toward([feet[0].x - feet[1].x, feet[0].z - feet[1].z]).unwrap();
            let inside = conj(turn).unwrap().then(part_turn).unwrap();
            let middle = inside.rotate(load.middle).unwrap();
            let slot = Vec3::new(-middle.x, 0, -middle.z);
            let height = load.held_at(slot, inside).unwrap().carried;
            let crew = Crew {
                load: &load,
                grips: &grips,
                front: Stood {
                    body: bodies[0],
                    feet: feet[0],
                    reach: 2_060_000,
                },
                back: Stood {
                    body: bodies[1],
                    feet: feet[1],
                    reach: 2_060_000,
                },
                sides: &[],
            };
            let carriers = crew.carriers((slot, inside)).unwrap();
            let from = (
                Vec3::new(
                    (feet[0].x + feet[1].x) / 2,
                    height,
                    (feet[0].z + feet[1].z) / 2,
                ),
                turn,
            );
            out_of_reach(&carriers, from).unwrap();
            admitted_clear_from(
                &carriers,
                bodies,
                from,
                to,
                &|_, _, _| true,
                &clear,
                &|_| true,
            )
        };
        assert_eq!(
            admit(800_000),
            None,
            "preserve the exact refused old station geometry"
        );
        // The 900 mm experiment passes this geometry-only control, but its actual served
        // recovery hits a supporting post. It is not the adopted entry or an A4 acceptance proof.
        assert!(
            admit(900_000).is_some(),
            "the rejected entry candidate isolates final-cut geometry from the later blocked path"
        );
    }

    #[test]
    fn relocated_beam_set_in_walks_keep_their_actual_contacts() {
        use crate::assembly::{Crew, Stood, out_of_reach, ways_turning};
        use replica::pose::Quat;
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/construction/deck_beam.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let bodies = [1, 2].map(|n| Id::new(replica::ids::Scope([0x66; 16]), n).unwrap());
        // First admitted set-in after both accepted creator relocations in the one-beam fixture.
        let feet = [
            Vec3::new(66_129_000, 0, -23_705_000),
            Vec3::new(64_537_307, 0, -23_677_532),
        ];
        let held = (
            Vec3::ZERO,
            Quat::new(761_710_883, 0, 756_781_366, 0).unwrap(),
        );
        let crew = Crew {
            load: &load,
            grips: &grips,
            front: Stood {
                body: bodies[0],
                feet: feet[0],
                reach: 2_060_000,
            },
            back: Stood {
                body: bodies[1],
                feet: feet[1],
                reach: 2_060_000,
            },
            sides: &[],
        };
        let carriers = crew.carriers(held).unwrap();
        let from = (
            Vec3::new(65_333_153, 1_050_000, -23_691_266),
            Quat::new(1_073_701_915, 0, 9_257_608, 0).unwrap(),
        );
        let to = (
            Vec3::new(64_428_000, 500_000, -24_000_000),
            Quat::new(761_710_883, 0, -756_781_366, 0).unwrap(),
        );
        out_of_reach(&carriers, from).expect("actual starting contacts are in reach");
        let walks = match ways_turning(
            &carriers,
            bodies,
            from.0,
            to.0,
            (from.1, to.1),
            &|_, _, _| true,
        ) {
            Ok(walks) => walks,
            Err(reason) => {
                assert_eq!(reason.name, "part.grip-out-of-reach");
                return;
            }
        };
        let finished: Vec<_> = carriers
            .iter()
            .map(|c| crate::assembly::Carrier {
                feet: walks
                    .iter()
                    .find(|w| w.body == c.body)
                    .map_or(c.feet, |w| w.to),
                ..*c
            })
            .collect();
        out_of_reach(&finished, to)
            .expect("admitted set-in walks must reach their actual final contacts");
    }

    #[test]
    fn standing_four_carrier_load_uses_existing_admitted_side_holds() {
        use crate::assembly::{Crew, Stood, out_of_reach};
        use replica::pose::Quat;
        use sim::activity::carry::{SIDE_REACH, STAND_LIFT};
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/construction/rack_upright_6m.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        assert_eq!(load.crew, 4);
        let grips = grips::grips_of(&entry).unwrap();
        let bodies = [1, 2, 3, 4].map(|n| Id::new(replica::ids::Scope([1; 16]), n).unwrap());
        let sides = [(bodies[2], [0, 1]), (bodies[3], [0, -1])];
        let holds = grips::assign(
            &grips,
            &load,
            (Vec3::ZERO, Quat::IDENTITY),
            bodies[0],
            bodies[1],
            &sides,
        )
        .unwrap();
        let standing = grips::standing(&holds[..2], load.half);
        let mut feet: Vec<_> = standing.iter().map(|h| grips::stance(h).0).collect();
        for (h, side) in holds[2..].iter().zip([1, -1]) {
            let p = h.middle();
            feet.push(Vec3::new(p.x, 0, p.z + side * SIDE_REACH));
        }
        let stood: Vec<_> = bodies
            .iter()
            .zip(&feet)
            .map(|(body, feet)| Stood {
                body: *body,
                feet: *feet,
                reach: 2_060_000,
            })
            .collect();
        let crew = Crew {
            load: &load,
            grips: &grips,
            front: stood[0],
            back: stood[1],
            sides: &stood[2..],
        };
        out_of_reach(
            &crew.carriers((Vec3::ZERO, Quat::IDENTITY)).unwrap(),
            (Vec3::new(0, STAND_LIFT, 0), Quat::IDENTITY),
        )
        .expect("existing standing contact admission supports four carriers");
        let offered = take_places(
            &load,
            &grips,
            (Vec3::ZERO, Quat::IDENTITY),
            None,
            450_000,
            &bodies,
        )
        .expect("member runner must approach every supported standing holder");
        assert_eq!(offered, feet);
    }

    #[test]
    fn upright_bent_uses_existing_standing_take_contacts() {
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/carpentry/timber_bent.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let bodies = [1, 2].map(|n| Id::new(replica::ids::Scope([1; 16]), n).unwrap());
        let positions = take_places(
            &load,
            &grips,
            (Vec3::ZERO, replica::pose::Quat::IDENTITY),
            None,
            0,
            &bodies,
        )
        .expect("a standing bent can be taken without a raise");
        assert_eq!(
            positions,
            [Vec3::new(1_250_000, 0, 0), Vec3::new(-1_250_000, 0, 0)]
        );
        let crew = crate::assembly::Crew {
            load: &load,
            grips: &grips,
            front: crate::assembly::Stood {
                body: bodies[0],
                feet: positions[0],
                reach: 2_060_000,
            },
            back: crate::assembly::Stood {
                body: bodies[1],
                feet: positions[1],
                reach: 2_060_000,
            },
            sides: &[],
        };
        crate::assembly::out_of_reach(
            &crew
                .carriers((Vec3::ZERO, replica::pose::Quat::IDENTITY))
                .unwrap(),
            (
                Vec3::new(0, sim::activity::carry::STAND_LIFT, 0),
                replica::pose::Quat::IDENTITY,
            ),
        )
        .unwrap();
    }

    #[test]
    fn later_fillable_place_is_not_starved_and_retry_reads_changed_candidates() {
        let ready = BTreeMap::from([
            (1, vec![9]),
            (2, vec![]),
            (3, vec![]),
            (4, vec![]),
            (5, vec![]),
            (6, vec![]),
        ]);
        let mut visited = Vec::new();
        let chosen = select_candidate(&ready, |place| {
            visited.push(place);
            match place {
                2 => Err(refusal("member.part-missing", "no loose part")),
                3 => Err(refusal("member.crew-missing", "one more member")),
                4 => Err(refusal("edit.would-cut-off", "another body")),
                5 => Ok("loose part"),
                _ => panic!("a blocked or later candidate must not be evaluated"),
            }
        })
        .unwrap();
        assert_eq!(chosen, Some((5, "loose part")));
        assert_eq!(visited, vec![2, 3, 4, 5]);
        // A newly available part is chosen from the start; success retained no cursor at place 5.
        let retried = select_candidate(&ready, Ok).unwrap();
        assert_eq!(retried, Some((2, 2)));
    }

    #[test]
    fn all_refused_places_keep_the_first_actionable_reason_and_empty_is_complete() {
        let ready = BTreeMap::from([(1, vec![9]), (2, vec![]), (3, vec![])]);
        let reason = select_candidate::<()>(&ready, |place| {
            Err(refusal(
                if place == 2 {
                    "member.part-missing"
                } else {
                    "member.crew-missing"
                },
                place.to_string(),
            ))
        })
        .unwrap_err();
        assert_eq!(reason.name, "member.part-missing");
        assert_eq!(reason.detail, "2");
        assert_eq!(
            select_candidate::<()>(&BTreeMap::new(), |_| panic!("no work")).unwrap(),
            None
        );
    }
}

#[cfg(test)]
mod leave_tests {
    use super::*;
    use replica::activity::Role;
    use replica::bodies::{Class, Family, Resource, Want};
    use replica::effects::{Change, Part};
    use replica::pose::Mode;
    use replica::pose::{Frame, Pose, Quat, Support};
    use replica::world_model::{Audience, Kind};
    use sim::controller::Part as InputPart;
    use sim::links::Doors;
    use sim::walk::town::Town;

    #[test]
    fn stopped_pre_raise_finishes_its_follower_before_retrying_the_lay() {
        leave_child(LeaveCase::RaiseArrival);
    }

    #[test]
    fn stopped_pre_raise_frame_all_parent_leaves_lower_safely_and_walk() {
        leave_child(LeaveCase::RaiseArrivalAbort);
    }

    #[test]
    fn member_follow_arrival_accepts_the_native_fractional_endpoint() {
        leave_child(LeaveCase::FollowArrival([-453, 190], true));
    }

    #[test]
    fn member_follow_arrival_accepts_a_whole_millimetre_endpoint() {
        leave_child(LeaveCase::FollowArrival([0, 0], true));
    }

    #[test]
    fn member_follow_arrival_rejects_a_genuinely_short_leader() {
        leave_child(LeaveCase::FollowArrival([10_000, 0], false));
    }

    #[test]
    fn last_parent_member_leave_releases_its_walking_child_with_leave_provenance() {
        leave_child(LeaveCase::Walking);
    }

    #[test]
    fn parent_leave_releases_a_carrier_immediately_and_keeps_the_load_until_it_rests() {
        leave_child(LeaveCase::Carrying);
    }

    #[test]
    fn member_recovery_uses_current_join_and_revocation_returns_to_world_recovery() {
        leave_child(LeaveCase::Recovery);
    }

    #[test]
    fn last_standing_holder_leave_waits_durably_without_a_lowering_capability() {
        leave_child(LeaveCase::Waiting);
    }

    #[test]
    fn explicit_lower_keeps_its_cause_on_later_contact_samples() {
        leave_child(LeaveCase::LowerCause);
    }

    #[test]
    fn standing_holder_leave_is_immediate_when_another_real_holder_remains() {
        leave_child(LeaveCase::RemainingHolder);
    }

    #[test]
    fn direct_child_pending_leave_preserves_its_target_across_restart() {
        leave_child(LeaveCase::DirectChild);
    }

    #[test]
    fn pending_frame_leave_waits_for_helper_then_lowers_and_finishes_once() {
        leave_child(LeaveCase::LowerCompletion);
    }

    #[test]
    fn standing_leave_restore_requires_matching_committed_answer_context() {
        leave_child(LeaveCase::StandingContext);
    }

    #[test]
    fn refused_generic_landing_stays_supported_until_a_new_explicit_retry() {
        leave_child(LeaveCase::LandingRefused);
    }

    #[test]
    fn refused_generic_landing_does_not_resume_as_world_motion_after_restart() {
        leave_child(LeaveCase::LandingRestart);
    }

    #[test]
    fn malformed_inflight_leave_context_starts_no_recovery_motion() {
        leave_child(LeaveCase::LoweringBadContext);
    }

    #[test]
    fn final_carrier_leave_keeps_authority_during_lowering_restart() {
        leave_child(LeaveCase::LoweringRestart);
    }

    #[test]
    fn last_parked_carrier_waits_supported_and_finishes_once_after_restart() {
        leave_child(LeaveCase::LandingLeaves);
    }

    #[test]
    fn final_parked_parent_leave_keeps_its_original_target_across_restart() {
        leave_child(LeaveCase::LandingParentLeaves);
    }

    #[test]
    fn malformed_parked_receipt_context_cannot_authorize_recovery() {
        leave_child(LeaveCase::LandingBadContext);
    }

    #[test]
    fn mismatched_parked_receipt_context_cannot_authorize_recovery() {
        leave_child(LeaveCase::LandingMismatchedContext);
    }

    #[test]
    fn missing_parked_receipt_context_cannot_authorize_recovery() {
        leave_child(LeaveCase::LandingMissingContext);
    }

    #[test]
    fn first_parked_carrier_leaves_free_without_a_departed_active_hand() {
        leave_child(LeaveCase::ParkedDeparture);
    }

    #[test]
    fn first_carrier_leave_preserves_an_unregistered_landing_track() {
        leave_child(LeaveCase::TrackedDeparture);
    }

    #[test]
    fn parent_leave_is_retained_during_a_native_take_commit() {
        leave_child(LeaveCase::PendingTake(TakeBoundary::Accepted));
    }

    #[test]
    fn both_accepted_parent_leaves_are_durable_in_the_retirement_tick() {
        leave_child(LeaveCase::PendingTake(TakeBoundary::Durable));
    }

    #[test]
    fn ordinary_child_leave_keeps_its_native_take_busy_refusal() {
        leave_child(LeaveCase::PendingTake(TakeBoundary::Ordinary));
    }

    #[test]
    fn pending_parent_leave_drains_once_after_failed_take_commit() {
        leave_child(LeaveCase::PendingTake(TakeBoundary::Failed));
    }

    #[test]
    fn both_pending_parent_leaves_drain_after_failed_take_without_new_work() {
        leave_child(LeaveCase::PendingTake(TakeBoundary::BothFailed));
    }

    #[test]
    fn pending_parent_leave_reopens_its_original_receipt_before_take_commit() {
        leave_child(LeaveCase::PendingTake(TakeBoundary::Restart));
    }

    #[test]
    fn pending_parent_leave_cannot_consume_a_newer_parent_join() {
        leave_child(LeaveCase::PendingTake(TakeBoundary::NewerJoin));
    }

    #[test]
    fn successful_parent_departure_completes_older_leave_before_rejoining_both_scopes() {
        leave_child(LeaveCase::PendingTake(TakeBoundary::Rejoin));
    }

    #[test]
    fn gone_parent_departure_completes_pending_leave_before_rejoining() {
        leave_child(LeaveCase::PendingTake(TakeBoundary::Gone));
    }

    #[test]
    fn retiring_parent_departure_completes_pending_leave_before_rejoining() {
        leave_child(LeaveCase::PendingTake(TakeBoundary::Retiring));
    }

    #[test]
    fn original_parent_leaves_finish_after_successful_take_commit() {
        leave_child(LeaveCase::PendingTake(TakeBoundary::Successful));
    }

    #[test]
    fn original_parent_leave_finishes_after_successful_seated_commit() {
        leave_child(LeaveCase::SeatedDeparture);
    }

    #[test]
    fn first_carrier_leaves_before_generic_lift_commit() {
        leave_child(LeaveCase::PendingLiftDeparture);
    }

    #[test]
    fn joined_build_waits_for_its_actual_pending_landing_commit() {
        leave_child(LeaveCase::PendingLandingBuild);
    }

    #[test]
    fn first_carrier_leaves_while_final_landing_awaits_commit() {
        leave_child(LeaveCase::PendingLandingDeparture);
    }

    #[test]
    fn a_member_without_an_active_hold_cannot_replace_the_last_real_holder() {
        leave_child(LeaveCase::ParkedNonHolder);
    }

    #[test]
    fn seated_holder_leave_cancels_its_engine_stance_track() {
        leave_child(LeaveCase::Stance(StanceTrack::Owned));
    }

    #[test]
    fn seated_holder_leave_cancels_its_stance_after_same_controller_restore() {
        leave_child(LeaveCase::Stance(StanceTrack::Restored));
    }

    #[test]
    fn seated_holder_leave_preserves_an_unregistered_track() {
        leave_child(LeaveCase::Stance(StanceTrack::Unregistered));
    }

    #[test]
    fn seated_holder_leave_preserves_a_newer_different_track() {
        leave_child(LeaveCase::Stance(StanceTrack::NewerDifferent));
    }

    #[test]
    fn seated_holder_leave_preserves_a_newer_identical_track() {
        leave_child(LeaveCase::Stance(StanceTrack::NewerIdentical));
    }

    #[test]
    fn seated_holder_stance_survives_deferred_leave() {
        leave_child(LeaveCase::Stance(StanceTrack::Deferred));
    }

    #[test]
    fn seated_holder_cancel_refusal_preserves_membership_and_holds() {
        leave_child(LeaveCase::Stance(StanceTrack::InvalidGround));
    }

    #[derive(Clone, Copy)]
    enum StanceTrack {
        Owned,
        Restored,
        Deferred,
        InvalidGround,
        Unregistered,
        NewerDifferent,
        NewerIdentical,
    }

    #[test]
    fn finishing_raise_publishes_its_endpoint_before_held() {
        leave_child(LeaveCase::FinishContacts);
    }

    fn flush(e: &mut Engine, tree: &mut Tree) {
        for mut effect in std::mem::take(&mut e.out) {
            effect.envelope.sequence = tree.next();
            tree.apply(
                &e.header,
                &Part::of_effects(e.header.hash().to_bytes(), vec![effect]).unwrap(),
            )
            .unwrap();
        }
    }

    fn checked(e: &mut Engine, tree: &mut Tree, now: Micros, step: crate::assembly::Step) {
        let (ready, _) = e.assembled();
        assert_eq!(ready.len(), 1, "one prepared assembly operation");
        assert_eq!(ready[0].step, step);
        checked_ready(e, tree, now, &ready[0]);
    }

    fn checked_ready(e: &mut Engine, tree: &mut Tree, now: Micros, ready: &crate::assembly::Ready) {
        e.ready_current(ready).unwrap();
        let mut effects = ready.effects.clone();
        for (i, effect) in effects.iter_mut().enumerate() {
            effect.envelope.sequence = tree.next() + i as u64;
        }
        e.asm
            .as_ref()
            .unwrap()
            .structure()
            .check(tree, &effects)
            .unwrap();
        let part = Part::of_effects(e.header.hash().to_bytes(), effects).unwrap();
        tree.commit(&e.header, &part, &e.rules).unwrap();
        e.part_written(ready, true, now, tree);
        flush(e, tree);
    }

    // Engine-boundary proof: real controller/assembly callbacks, not a durable transport receipt.
    #[allow(clippy::too_many_arguments)]
    fn finish_original_parent_leaves(
        e: &mut Engine,
        tree: &mut Tree,
        c: &mut Controller,
        slots: &mut Slots,
        town: &Town,
        child: Id,
        load: Id,
        parent: Id,
        ground: Id,
        leaves: &[Act],
        partner: Option<(Id, Id)>,
        start: Micros,
    ) {
        let seated_before = partner.map(|_| {
            let node = tree.node(tree.handle(load).unwrap()).unwrap();
            assert_eq!(node.place().unwrap().support, Support::Slot);
            (node.parent(), node.slot())
        });
        let mut completed = BTreeMap::<Id, usize>::new();
        let mut held_samples = 0;
        for now in (start + 50_000..=start + 40_000_000).step_by(50_000) {
            assert!(c.step(&town.surfaces, 50_000, now).refused.is_empty());
            e.tick(tree, c, slots, town, now);
            e.asm
                .as_ref()
                .unwrap()
                .structure()
                .check(tree, &e.out)
                .unwrap();
            flush(e, tree);
            let _ = e.member_builds(tree, c, slots, town, now);
            flush(e, tree);
            let (ready, refused) = e.assembled();
            assert!(refused.is_empty());
            assert!(ready.len() <= 1, "one actual prepared callback at a time");
            if let Some(ready) = ready.first() {
                assert_eq!(ready.activity, child);
                assert!(
                    ready
                        .answer_intent()
                        .is_none_or(|id| leaves.iter().any(|leave| leave.id == id))
                );
                checked_ready(e, tree, now, ready);
            }
            for retry in e.reruns() {
                assert!(
                    leaves.iter().any(|a| leave_ids(a) == leave_ids(&retry)),
                    "only the original requests are retried"
                );
                e.act(tree, c, slots, town, &retry, now).unwrap();
                flush(e, tree);
                if !e.waits(retry.id) && !e.member_leave_pending(tree, retry.id) {
                    *completed.entry(retry.id).or_default() += 1;
                }
            }
            for id in e.answered() {
                assert!(leaves.iter().any(|a| a.id == id));
                *completed.entry(id).or_default() += 1;
            }
            let node = tree.node(tree.handle(load).unwrap()).unwrap();
            if node.parent() == Some(child) {
                assert_eq!(node.place().unwrap().support, Support::Slot);
                let holds = holds_on(tree, child).unwrap();
                assert!(!holds.holds.is_empty());
                let x = sim::ground::scene::xform_to(
                    tree,
                    tree.handle(load).unwrap(),
                    tree.handle(ground).unwrap(),
                )
                .unwrap();
                for hold in &holds.holds {
                    assert!(matches!(c.body(hold.body).unwrap().pose.support,
                        Support::Surface { surface, height: 0 } if surface == ground));
                }
                let carriers: Vec<_> = holds
                    .holds
                    .iter()
                    .map(|h| crate::assembly::Carrier {
                        body: h.body,
                        feet: c.body(h.body).unwrap().pose.position,
                        reach: slots.reach_of(h.body),
                        grip: h.at,
                        hands: Some(h.hands),
                    })
                    .collect();
                crate::assembly::out_of_reach(&carriers, (x.pos, x.rot)).unwrap();
                held_samples += 1;
            }
            if leaves.iter().all(|leave| {
                !e.activities.members(parent).is_some_and(|m| {
                    m.iter()
                        .any(|m| m.body == leave.body && m.soul == leave.soul)
                })
            }) {
                if partner.is_none() {
                    assert!(held_samples > 1, "real supported intervals precede release");
                }
                for leave in leaves {
                    assert_eq!(completed.get(&leave.id), Some(&1));
                    assert!(!e.member_leave_pending(tree, leave.id));
                    assert!(
                        !e.activities
                            .members(child)
                            .is_some_and(|ms| ms.iter().any(|m| m.body == leave.body))
                    );
                }
                assert!(pending_member_leave_answers(tree).unwrap().is_empty());
                assert_ne!(node.parent(), Some(child));
                if let Some((body, intent)) = partner {
                    assert!(
                        e.activities
                            .members(parent)
                            .unwrap()
                            .iter()
                            .any(|m| m.body == body && m.intent == intent)
                    );
                    assert!(
                        e.activities
                            .members(child)
                            .unwrap()
                            .iter()
                            .any(|m| m.body == body && m.intent == intent)
                    );
                    let holds = holds_on(tree, child).unwrap();
                    assert_ne!(holds.phase, sim::activity::carry::grips::RELEASED);
                    assert!(holds.holds.iter().any(|h| h.body == body));
                    assert_eq!(Some((node.parent(), node.slot())), seated_before);
                    assert_eq!(node.place().unwrap().support, Support::Slot);
                } else {
                    assert_eq!(node.parent(), Some(ground));
                    assert!(matches!(node.place().unwrap().support,
                        Support::Surface { surface, height: 0 } if surface == ground));
                    assert!(
                        holds_on(tree, child).is_none_or(|holds| holds.phase
                            == sim::activity::carry::grips::RELEASED
                            || holds.holds.is_empty())
                    );
                    assert!(e.activities.members(parent).is_none_or(|ms| ms.is_empty()));
                    assert!(
                        e.activities
                            .ids()
                            .into_iter()
                            .all(|id| id == parent || id == child)
                    );
                }
                e.tick(tree, c, slots, town, now + 50_000);
                flush(e, tree);
                let _ = e.member_builds(tree, c, slots, town, now + 50_000);
                assert!(
                    e.reruns()
                        .iter()
                        .all(|retry| leaves.iter().all(|leave| leave.id != retry.id))
                );
                assert!(
                    e.answered()
                        .iter()
                        .all(|id| leaves.iter().all(|leave| leave.id != *id))
                );
                return;
            }
        }
        panic!("original pending parent Leave must complete at the admitted checkpoint");
    }

    #[derive(Clone, Copy)]
    enum LeaveCase {
        Walking,
        Carrying,
        Recovery,
        Waiting,
        LowerCause,
        RemainingHolder,
        DirectChild,
        LowerCompletion,
        StandingContext,
        FinishContacts,
        Stance(StanceTrack),
        SeatedDeparture,
        LandingRefused,
        LandingRestart,
        LoweringRestart,
        LoweringBadContext,
        LandingLeaves,
        LandingParentLeaves,
        LandingBadContext,
        LandingMismatchedContext,
        LandingMissingContext,
        ParkedDeparture,
        TrackedDeparture,
        PendingLandingDeparture,
        PendingLandingBuild,
        FollowArrival([i64; 2], bool),
        RaiseArrival,
        RaiseArrivalAbort,
        PendingLiftDeparture,
        PendingTake(TakeBoundary),
        ParkedNonHolder,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum TakeBoundary {
        Accepted,
        Ordinary,
        Failed,
        BothFailed,
        Restart,
        NewerJoin,
        Rejoin,
        Durable,
        Gone,
        Retiring,
        Successful,
    }

    fn leave_child(case: LeaveCase) {
        let raise_arrival = matches!(case, LeaveCase::RaiseArrival | LeaveCase::RaiseArrivalAbort);
        let landing_build = matches!(
            case,
            LeaveCase::PendingLandingBuild
                | LeaveCase::FollowArrival(..)
                | LeaveCase::RaiseArrival
                | LeaveCase::RaiseArrivalAbort
        );
        let carrying = matches!(
            case,
            LeaveCase::Carrying
                | LeaveCase::LowerCause
                | LeaveCase::RemainingHolder
                | LeaveCase::LandingRefused
                | LeaveCase::LandingRestart
                | LeaveCase::LoweringBadContext
                | LeaveCase::LoweringRestart
                | LeaveCase::LandingLeaves
                | LeaveCase::LandingParentLeaves
                | LeaveCase::LandingBadContext
                | LeaveCase::LandingMismatchedContext
                | LeaveCase::LandingMissingContext
                | LeaveCase::ParkedDeparture
                | LeaveCase::TrackedDeparture
                | LeaveCase::PendingLiftDeparture
                | LeaveCase::PendingLandingDeparture
                | LeaveCase::PendingLandingBuild
                | LeaveCase::FollowArrival(..)
                | LeaveCase::RaiseArrival
                | LeaveCase::RaiseArrivalAbort
                | LeaveCase::ParkedNonHolder
        );
        let finishing = matches!(case, LeaveCase::FinishContacts);
        let completion = matches!(
            case,
            LeaveCase::LowerCompletion
                | LeaveCase::FinishContacts
                | LeaveCase::StandingContext
                | LeaveCase::Stance(_)
                | LeaveCase::SeatedDeparture
                | LeaveCase::PendingTake(_)
        );
        let check_recovery = matches!(case, LeaveCase::Recovery);
        let standing = matches!(
            case,
            LeaveCase::Waiting
                | LeaveCase::RemainingHolder
                | LeaveCase::DirectChild
                | LeaveCase::LowerCompletion
                | LeaveCase::StandingContext
                | LeaveCase::FinishContacts
                | LeaveCase::Stance(_)
                | LeaveCase::SeatedDeparture
                | LeaveCase::PendingTake(_)
        );
        let lower = matches!(case, LeaveCase::LowerCause);
        let direct = matches!(case, LeaveCase::DirectChild);
        let facts = testworld::generate(1, 0).unwrap();
        let imported = import_eden::load(&facts.text).unwrap();
        let mut tree = imported.tree;
        let mut rules = imported.rules;
        let header = Header::read(&imported.log.0).unwrap();
        let ground = imported.nodes["ground"];
        let n = |s: &str| Name::new(s).unwrap();
        let crew_kind = if completion {
            "mars:carry_activity"
        } else {
            "test:member_activity"
        };
        let kind_name = n(&format!(
            "{crew_kind}@12200000000000000000000000000000000000000000000000000000000000000003"
        ));
        let body_name = n(
            "test:member_body@12200000000000000000000000000000000000000000000000000000000000000002",
        );
        let load_name = n(if completion || raise_arrival {
            "mars:rack_upright_12ft@12200000000000000000000000000000000000000000000000000000000000000004"
        } else if standing {
            "mars:test_post@12200000000000000000000000000000000000000000000000000000000000000004"
        } else {
            "test:member_load@12200000000000000000000000000000000000000000000000000000000000000004"
        });
        let plan_name = n(
            "mars:test_stage@12200000000000000000000000000000000000000000000000000000000000000005",
        );
        let Value::Map(mut header_fields) = header.to_value() else {
            panic!("header map")
        };
        let Some(Value::Array(pins)) = header_fields.get_mut(&6) else {
            panic!("header kinds")
        };
        pins.extend([
            Value::Text(kind_name.clone()),
            Value::Text(body_name.clone()),
            Value::Text(load_name.clone()),
            Value::Text(plan_name.clone()),
        ]);
        let header =
            Header::read(&replica::encode::encode(&Value::Map(header_fields)).unwrap()).unwrap();
        let kind = |owner: &str| Kind {
            owner: owner.into(),
            children: BTreeSet::new(),
            slots: BTreeMap::new(),
            hands: None,
            fields: Default::default(),
        };
        rules
            .kinds
            .insert(kind_name.as_str().into(), kind("activity"));
        rules
            .kinds
            .insert(body_name.as_str().into(), kind("family"));
        rules.kinds.insert(load_name.as_str().into(), kind("thing"));
        rules
            .kinds
            .get_mut(kind_name.as_str())
            .unwrap()
            .slots
            .insert(sim::activity::carry::SLOT, BTreeSet::from(["thing".into()]));
        if standing || landing_build {
            let mut plan = kind("thing");
            plan.children.insert(crew_kind.into());
            plan.slots
                .insert(1, BTreeSet::from([plain(load_name.as_str()).to_owned()]));
            rules.kinds.insert(plan_name.as_str().into(), plan);
            rules
                .kinds
                .get_mut(load_name.as_str())
                .unwrap()
                .children
                .insert(crew_kind.into());
        }
        let ground_kind = tree
            .node(tree.handle(ground).unwrap())
            .unwrap()
            .kind()
            .as_str()
            .to_owned();
        rules
            .kinds
            .get_mut(&ground_kind)
            .unwrap()
            .children
            .insert(crew_kind.into());
        rules
            .kinds
            .get_mut(&ground_kind)
            .unwrap()
            .children
            .insert("body".into());
        let mut mint = Minter::new(Scope([0x57; 16]));
        let body = mint.mint().unwrap();
        let soul = mint.mint().unwrap();
        let partner = mint.mint().unwrap();
        let partner_soul = mint.mint().unwrap();
        let load = mint.mint().unwrap();
        let plan = mint.mint().unwrap();
        rules.souls.extend([soul, partner_soul]);
        // The retained stopped frame approach, translated onto this fixture's open ground.
        let at = if raise_arrival {
            Vec3::new(-39_998_256, 0, 29_359_085)
        } else {
            Vec3::new(-40_000_000, 0, 30_000_000)
        };
        let pose = Pose {
            frame: Frame {
                node: ground,
                slot: None,
            },
            position: at,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: ground,
                height: 0,
            },
        };
        let frame_entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/construction/rack_upright_12ft.json"
        ))
        .unwrap();
        let frame_spec = sim::activity::carry::raise::Spec::of(&frame_entry).unwrap();
        let side = frame_spec.half_width + sim::activity::carry::raise::SIDE;
        let part_at = if completion {
            Vec3::new(at.x - side, at.y, at.z)
        } else {
            at
        };
        let partner_at = if raise_arrival {
            Vec3::new(-40_004_588, 0, 33_073_243)
        } else {
            Vec3::new(
                at.x - if completion { 2 * side } else { 2_000_000 },
                at.y,
                at.z,
            )
        };
        let mut bodies = vec![(body, at)];
        if carrying || completion {
            bodies.push((partner, partner_at));
        }
        let mut put = crate::carrier::entry(
            &tree,
            ground,
            bodies
                .iter()
                .map(|(id, at)| Change::Create {
                    node: *id,
                    kind: body_name.clone(),
                    pose: Pose {
                        position: *at,
                        ..pose
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                })
                .collect(),
            0,
            Cause::World,
            Actor::World,
        )
        .unwrap();
        put.envelope.sequence = tree.next();
        let part = Part::of_effects(header.hash().to_bytes(), vec![put]).unwrap();
        tree.commit(&header, &part, &rules).unwrap();
        let mut town = Town::new(
            tree.frozen(),
            ground,
            Doors::new(header.clone(), rules.clone(), tree.next()),
        )
        .unwrap();
        let mut c = Controller::new();
        for (id, at) in &bodies {
            c.add(
                Family {
                    name: n("test:walker"),
                    resources: if raise_arrival {
                        vec![
                            Resource {
                                name: n("test:legs"),
                                class: Class::Locomotion,
                                slot: None,
                            },
                            Resource {
                                name: n("test:hands"),
                                class: Class::Manipulator,
                                slot: None,
                            },
                        ]
                    } else {
                        vec![Resource {
                            name: n("test:legs"),
                            class: Class::Locomotion,
                            slot: None,
                        }]
                    },
                },
                town.surfaces[&ground]
                    .place(*id, pose.frame, *at, Quat::IDENTITY)
                    .unwrap(),
            )
            .unwrap();
        }
        let role = n("test:worker");
        let partner_role = n("test:partner");
        let mut ak = ActivityKind {
            name: kind_name.clone(),
            revision: 1,
            roles: vec![Role {
                name: role.clone(),
                place: n("souls:here"),
                claims: vec![Want::All(if raise_arrival {
                    Class::Manipulator
                } else {
                    Class::Locomotion
                })],
                mv: None,
                stands: Vec::new(),
                within: None,
                link: None,
                least: 1,
                turns: true,
            }],
            proposal_lasts: 60_000_000,
            leave_within: 0,
            most: 1,
            beat: false,
            follows: None,
        };
        if carrying || completion {
            let mut other = ak.roles[0].clone();
            other.name = partner_role.clone();
            ak.roles.push(other);
            ak.most = 2;
        }
        let mut e = Engine::new(header.clone(), rules, vec![ak], Scope([0x58; 16]));
        if standing || landing_build {
            let mut create = crate::carrier::entry(
                &tree,
                ground,
                vec![
                    Change::Create {
                        node: plan,
                        kind: plan_name,
                        pose: Pose {
                            position: if raise_arrival {
                                Vec3::new(-39_000_000, 0, 34_052_000)
                            } else if completion {
                                Vec3::new(part_at.x + 1_000_000, part_at.y, part_at.z + 1_000_000)
                            } else {
                                part_at
                            },
                            ..pose
                        },
                        audience: Audience::Everyone,
                        fields: if completion || landing_build {
                            BTreeMap::from([(
                                sim::ground::scene::F_SLOTS,
                                Value::Array(vec![Value::Array(
                                    [1, -1000, 0, -1000].map(replica::sky::int).to_vec(),
                                )]),
                            )])
                        } else {
                            BTreeMap::new()
                        },
                    },
                    Change::Create {
                        node: load,
                        kind: load_name.clone(),
                        pose: if matches!(case, LeaveCase::PendingTake(_)) {
                            Pose {
                                position: part_at,
                                ..pose
                            }
                        } else {
                            Pose {
                                frame: Frame {
                                    node: plan,
                                    slot: Some(1),
                                },
                                position: Vec3::ZERO,
                                orientation: Quat::IDENTITY,
                                support: Support::Slot,
                            }
                        },
                        audience: Audience::Everyone,
                        fields: BTreeMap::new(),
                    },
                ]
                .into_iter()
                .filter(|change| {
                    !landing_build || matches!(change, Change::Create { node, .. } if *node == plan)
                })
                .collect(),
                0,
                Cause::World,
                Actor::World,
            )
            .unwrap();
            create.envelope.sequence = tree.next();
            tree.commit(
                &header,
                &Part::of_effects(header.hash().to_bytes(), vec![create]).unwrap(),
                &e.rules,
            )
            .unwrap();
        }
        e.activities.next = tree.next();
        let join = Ask {
            soul,
            intent: mint.mint().unwrap(),
            at: 1_000,
        };
        let parent = e
            .activities
            .propose(
                &mut tree,
                &mut mint,
                join,
                &kind_name,
                if standing || landing_build {
                    plan
                } else {
                    ground
                },
            )
            .unwrap();
        e.activities
            .join(&mut tree, &mut mint, &mut c, join, body, parent, &role, 1)
            .unwrap();
        let partner_join = Ask {
            soul: partner_soul,
            intent: mint.mint().unwrap(),
            at: 1_000,
        };
        if carrying || completion {
            e.activities
                .join(
                    &mut tree,
                    &mut mint,
                    &mut c,
                    partner_join,
                    partner,
                    parent,
                    &partner_role,
                    1,
                )
                .unwrap();
        }
        e.activities
            .start_members(&mut tree, &mut c, join, parent)
            .unwrap();
        let child = e
            .activities
            .propose(
                &mut tree,
                &mut mint,
                join,
                &kind_name,
                if standing && !matches!(case, LeaveCase::PendingTake(_)) {
                    load
                } else {
                    ground
                },
            )
            .unwrap();
        e.activities
            .join(&mut tree, &mut mint, &mut c, join, body, child, &role, 1)
            .unwrap();
        if carrying || completion {
            e.activities
                .join(
                    &mut tree,
                    &mut mint,
                    &mut c,
                    partner_join,
                    partner,
                    child,
                    &partner_role,
                    1,
                )
                .unwrap();
        }
        e.activities.start(&mut tree, &mut c, join, child).unwrap();
        if completion
            && !finishing
            && !matches!(
                case,
                LeaveCase::Stance(_) | LeaveCase::SeatedDeparture | LeaveCase::PendingTake(_)
            )
        {
            // Setup begins a valid two-person crew, then one actual holder leaves before the measured request.
            for activity in [child, parent] {
                e.activities
                    .leave(
                        &mut tree,
                        &mut c,
                        &mut e.moves,
                        &mut e.due,
                        &mut mint,
                        partner_join,
                        partner,
                        activity,
                    )
                    .unwrap();
            }
        }
        if !lower {
            let mut mark = crate::carrier::entry(
                &tree,
                child,
                {
                    let mut fields = vec![Change::Set {
                        node: child,
                        field: F_MEMBER_ACTIVITY,
                        to: parent.to_value(),
                        by: None,
                    }];
                    if completion {
                        fields.push(Change::Set {
                            node: child,
                            field: sim::ground::scene::F_SLOTS,
                            to: Value::Array(vec![Value::Array(
                                [1, 0, 0, 0].map(replica::sky::int).to_vec(),
                            )]),
                            by: None,
                        });
                    }
                    fields
                },
                1_000,
                Cause::Intent(join.intent),
                Actor::Soul(soul),
            )
            .unwrap();
            mark.envelope.sequence = tree.next();
            tree.commit(
                &header,
                &Part::of_effects(header.hash().to_bytes(), vec![mark]).unwrap(),
                &e.rules,
            )
            .unwrap();
        }
        if carrying && !standing {
            let mut carry = Carry::new(
                child,
                load,
                ground,
                Audience::Everyone,
                header.clone(),
                e.rules.clone(),
            );
            if matches!(
                case,
                LeaveCase::ParkedDeparture
                    | LeaveCase::TrackedDeparture
                    | LeaveCase::LoweringBadContext
                    | LeaveCase::LoweringRestart
                    | LeaveCase::LandingLeaves
                    | LeaveCase::LandingParentLeaves
                    | LeaveCase::LandingBadContext
                    | LeaveCase::LandingMismatchedContext
                    | LeaveCase::LandingMissingContext
                    | LeaveCase::PendingLiftDeparture
                    | LeaveCase::PendingLandingDeparture
                    | LeaveCase::PendingLandingBuild
                    | LeaveCase::FollowArrival(..)
                    | LeaveCase::RaiseArrival
                    | LeaveCase::RaiseArrivalAbort
                    | LeaveCase::ParkedNonHolder
            ) {
                // A complete ordinary beam entry supplies real paired contacts; no holder minimum is inferred.
                let entry = replica::rules::json::parse(
                    r#"{
                    "geometry":{"bounds_mm":[2000,100,100]},
                    "points":{
                        "grip_back":{"role":"grip","at_mm":[-1000,0,0]},
                        "grip_front":{"role":"grip","at_mm":[1000,0,0]}
                    }
                }"#,
                )
                .unwrap();
                let entry = if raise_arrival {
                    frame_entry.clone()
                } else {
                    entry
                };
                carry.load = Load::of(&entry).unwrap();
                e.loads
                    .insert(plain(load_name.as_str()).to_owned(), carry.load);
                e.grips.insert(
                    plain(load_name.as_str()).to_owned(),
                    sim::activity::carry::grips::grips_of(&entry).unwrap(),
                );
            }
            let pending_lift = matches!(case, LeaveCase::PendingLiftDeparture);
            let (position, orientation) = if raise_arrival {
                (
                    Vec3::new(-1_828_998, 0, 2_841),
                    Quat::new(537_287_723, -537_287_723, -536_453_777, -536_453_777).unwrap(),
                )
            } else if pending_lift {
                (
                    Vec3::new((at.x + partner_at.x) / 2, 50_000, at.z),
                    Quat::IDENTITY,
                )
            } else {
                carry.load.held().unwrap()
            };
            let mut create = crate::carrier::entry(
                &tree,
                if pending_lift { ground } else { child },
                vec![Change::Create {
                    node: load,
                    kind: load_name,
                    pose: Pose {
                        frame: Frame {
                            node: if pending_lift { ground } else { child },
                            slot: if pending_lift {
                                None
                            } else {
                                Some(sim::activity::carry::SLOT)
                            },
                        },
                        position,
                        orientation,
                        support: if pending_lift {
                            Support::Surface {
                                surface: ground,
                                height: 0,
                            }
                        } else {
                            Support::Slot
                        },
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                }],
                1_000,
                Cause::World,
                Actor::World,
            )
            .unwrap();
            create.envelope.sequence = tree.next();
            tree.commit(
                &header,
                &Part::of_effects(header.hash().to_bytes(), vec![create]).unwrap(),
                &e.rules,
            )
            .unwrap();
            if pending_lift {
                e.out.clear();
                e.activities.stream.clear();
                let before = tree.node(tree.handle(load).unwrap()).unwrap().place();
                let lift = Act {
                    id: mint.mint().unwrap(),
                    soul,
                    body,
                    verb: Verb::Lift,
                    target: Some(child),
                    params: BTreeMap::from([(1, load.to_value())]),
                };
                let mut slots = Slots::new();
                e.act(&tree, &mut c, &mut slots, &town, &lift, 2_000)
                    .unwrap();
                let (ready, _) = e.assembled();
                assert_eq!(ready.len(), 1);
                assert_eq!(ready[0].step, crate::assembly::Step::GenericLift);
                e.ready_current(&ready[0]).unwrap();
                assert_eq!(
                    tree.node(tree.handle(load).unwrap()).unwrap().place(),
                    before
                );
                let leave = Act {
                    id: mint.mint().unwrap(),
                    soul,
                    body,
                    verb: Verb::Leave,
                    target: Some(child),
                    params: BTreeMap::new(),
                };
                e.act(&tree, &mut c, &mut slots, &town, &leave, 3_000)
                    .unwrap();
                flush(&mut e, &mut tree);
                assert!(
                    !e.activities
                        .members(child)
                        .unwrap()
                        .iter()
                        .any(|member| member.body == body),
                    "a pending lift has not removed ground support; the first member is free immediately"
                );
                assert!(c.claims(body).unwrap().running().is_empty());
                assert_eq!(
                    tree.node(tree.handle(load).unwrap()).unwrap().place(),
                    before
                );
                assert!(!e.carry_commits.contains_key(&child));
                assert_eq!(
                    e.ready_current(&ready[0]).unwrap_err().name,
                    "carry.lift-cancelled"
                );
                assert!(!e.retry(ready[0].clone(), 4_000, &tree));
                e.part_written(&ready[0], false, 4_000, &tree);
                e.tick(&tree, &mut c, &mut slots, &town, 5_000);
                flush(&mut e, &mut tree);
                assert!(!e.carries.contains_key(&child));
                assert!(e.assembled().0.is_empty());
                assert_eq!(
                    tree.node(tree.handle(load).unwrap()).unwrap().place(),
                    before
                );
                assert!(
                    holds_on(&tree, child)
                        .is_none_or(|h| h.phase == sim::activity::carry::grips::RELEASED
                            || h.holds.iter().all(|hold| hold.body != body))
                );
                return;
            }
            let (point, turn) = Carry::pose_at(at, partner_at, carry.load.carried).unwrap();
            carry.turn_to(&mut tree, 1_000, point, turn).unwrap();
            carry.span = 2_000_000;
            if raise_arrival {
                carry.load = carry.load.held_at(position, orientation).unwrap();
                // Preserve the observed node's actual offset from its carriers, as a native Take does.
                let node = (
                    Vec3::new(-39_999_698, 1_050_000, 31_217_959),
                    Quat::new(759_899_167, 0, 758_600_528, 0).unwrap(),
                );
                let [w, x, y, z] = turn.parts();
                let inverse = Quat::new(w, -x, -y, -z).unwrap();
                carry.held = Some((
                    inverse
                        .rotate(Vec3::new(
                            node.0.x - point.x,
                            node.0.y - point.y,
                            node.0.z - point.z,
                        ))
                        .unwrap(),
                    inverse.then(node.1).unwrap(),
                ));
                carry.span = 3_705_246;
                carry.turn_to(&mut tree, 1_000, node.0, node.1).unwrap();
            }
            carry.log.parts.clear();
            e.carries.insert(child, carry);
            if matches!(
                case,
                LeaveCase::ParkedDeparture
                    | LeaveCase::TrackedDeparture
                    | LeaveCase::LoweringBadContext
                    | LeaveCase::LoweringRestart
                    | LeaveCase::LandingLeaves
                    | LeaveCase::LandingParentLeaves
                    | LeaveCase::LandingBadContext
                    | LeaveCase::LandingMismatchedContext
                    | LeaveCase::LandingMissingContext
                    | LeaveCase::PendingLiftDeparture
                    | LeaveCase::PendingLandingDeparture
                    | LeaveCase::PendingLandingBuild
                    | LeaveCase::FollowArrival(..)
                    | LeaveCase::RaiseArrival
                    | LeaveCase::RaiseArrivalAbort
                    | LeaveCase::ParkedNonHolder
            ) {
                e.grip(
                    &mut tree,
                    child,
                    load,
                    &[],
                    sim::activity::carry::grips::CARRY,
                    (1_000, Actor::Soul(soul), Cause::Intent(join.intent)),
                );
                let contacts = holds_on(&tree, child).expect("published ordinary contacts");
                assert_eq!(contacts.holds.len(), 2);
            }
        }
        if landing_build {
            let stage = include_str!("../../sim/src/structure/fixtures/test_stage.json").replacen(
                "mars:test_post",
                if raise_arrival {
                    "mars:rack_upright_12ft"
                } else {
                    "test:member_load"
                },
                1,
            );
            let entries = Arc::new(Json::Obj(vec![
                ("mars:test_stage".into(), replica::rules::json::parse(&stage).unwrap()),
                ("test:member_load".into(), replica::rules::json::parse(
                    r#"{"kind":"test:member_load","geometry":{"bounds_mm":[2000,100,100]},"points":{"grip_back":{"role":"grip","at_mm":[-1000,0,0]},"grip_front":{"role":"grip","at_mm":[1000,0,0]}}}"#).unwrap()),
                ("test:member".into(), replica::rules::json::parse(
                    r#"{"state":{"member_steps":{"default":"assembly"}}}"#).unwrap()),
                ("mars:test_post".into(), replica::rules::json::parse(include_str!("../../sim/src/structure/fixtures/test_post.json")).unwrap()),
                ("mars:test_rail".into(), replica::rules::json::parse(include_str!("../../sim/src/structure/fixtures/test_rail.json")).unwrap()),
            ]));
            let entries = if raise_arrival {
                let mut entries = entries.as_ref().obj().unwrap().to_vec();
                entries.push(("mars:rack_upright_12ft".into(), frame_entry.clone()));
                Arc::new(Json::Obj(entries))
            } else {
                entries
            };
            e = e.with_loads(&entries).with_structure(&entries);
            assert_eq!(e.member_mode(&kind_name), Some("assembly"));
            assert!(e.asm.as_ref().unwrap().is_bay("mars:test_stage"));
            e.set_goal(
                &mut tree,
                1_500,
                child,
                vec![
                    (
                        sim::activity::carry::F_GOAL,
                        Value::Array(vec![plan.to_value(), Value::Uint(1)]),
                    ),
                    (
                        sim::activity::carry::F_LOAD,
                        Value::Array(vec![load.to_value()]),
                    ),
                ],
            )
            .unwrap();
        }
        if raise_arrival {
            flush(&mut e, &mut tree);
            let lay = e
                .member_raise_lay(&tree, ground, plan, 1, "mars:rack_upright_12ft", frame_spec)
                .unwrap();
            let carry = &e.carries[&child];
            let (center, facing) = carry.load.lying(lay).unwrap();
            let off = facing.rotate(Vec3::new(carry.span / 2, 0, 0)).unwrap();
            let destination = Vec3::new(center.x + off.x, 0, center.z + off.z);
            let actual = Carry::pose_at(at, partner_at, 0).unwrap();
            let resting = carry.load.resting(actual.0, actual.1).unwrap();
            assert!(
                (48_000..50_000).contains(&apart(at, destination)),
                "retained leader gap"
            );
            assert!(
                (53_000..54_000).contains(&apart(resting.0, lay.0)),
                "retained load gap"
            );
            assert_eq!(
                pre_raise_next(at, destination, resting, lay).unwrap(),
                PreRaiseStep::Turn
            );
            assert!(!e.asm.as_ref().unwrap().approaches.contains_key(&child));
            assert!(
                e.activities
                    .members(parent)
                    .unwrap()
                    .iter()
                    .any(|m| m.body == body && m.intent == join.intent)
            );
            if matches!(case, LeaveCase::RaiseArrivalAbort) {
                // Direct fixture setup is already committed; do not replay its activity creates.
                e.activities.stream.clear();
                let held = tree
                    .node(tree.handle(load).unwrap())
                    .unwrap()
                    .place()
                    .unwrap();
                let actual_load = e.carries[&child].load;
                let crew_node = tree.node(tree.handle(child).unwrap()).unwrap();
                assert_eq!(crew_node.parent(), Some(ground));
                assert_eq!(crew_node.slot(), None);
                let place = crew_node.place().unwrap();
                let start = Pose {
                    frame: Frame {
                        node: crew_node.parent().unwrap(),
                        slot: crew_node.slot(),
                    },
                    position: place.position,
                    orientation: place.orientation,
                    support: place.support,
                };
                let fixed = Fixed::of(&tree, ground).unwrap();
                let mut latest = start;
                let mut samples = 0;
                let mut slots = Slots::new();
                let mut leaves = Vec::new();
                let mut completed = BTreeMap::<Id, usize>::new();
                let mut released = false;
                {
                    let mut audit = |effects: &[Effect]| {
                        for effect in effects {
                            if let replica::effects::Body::Changes(changes) = &effect.body {
                                for change in changes {
                                    let Change::Motion(m) = &change.change else {
                                        continue;
                                    };
                                    if m.node != child {
                                        continue;
                                    }
                                    assert_eq!(m.pose.frame, start.frame);
                                    assert_eq!(
                                        (m.pose.position.x, m.pose.position.z, m.pose.orientation),
                                        (start.position.x, start.position.z, start.orientation)
                                    );
                                    assert!(m.pose.position.y <= latest.position.y);
                                    sim::activity::carry::node_way(
                                        &fixed,
                                        &actual_load,
                                        0,
                                        (latest.position, latest.orientation),
                                        (m.pose.position, m.pose.orientation),
                                    )
                                    .unwrap();
                                    let (quad, a) = sim::activity::carry::outline_at(
                                        &actual_load,
                                        (latest.position, latest.orientation),
                                        0,
                                    )
                                    .unwrap();
                                    let (next, b) = sim::activity::carry::outline_at(
                                        &actual_load,
                                        (m.pose.position, m.pose.orientation),
                                        0,
                                    )
                                    .unwrap();
                                    assert_eq!(quad, next);
                                    assert!(
                                        fixed
                                            .hit_but(&quad, [a[0].min(b[0]), a[1].max(b[1])], &[])
                                            .is_none()
                                    );
                                    latest = m.pose;
                                    samples += 1;
                                }
                            }
                        }
                    };
                    for (index, (who, owner)) in [(body, soul), (partner, partner_soul)]
                        .into_iter()
                        .enumerate()
                    {
                        let leave = Act {
                            id: mint.mint().unwrap(),
                            soul: owner,
                            body: who,
                            verb: Verb::Leave,
                            target: Some(parent),
                            params: BTreeMap::new(),
                        };
                        e.act(
                            &tree,
                            &mut c,
                            &mut slots,
                            &town,
                            &leave,
                            2_000 + index as i64,
                        )
                        .unwrap();
                        let answer = PendingLeaveAnswer {
                            intent: leave.id,
                            body: who,
                            key: vec![1, 2, 3],
                            request: replica::intents::Intent {
                                actor: Actor::Soul(owner),
                                verb: n("activity:leave"),
                                target: Some(replica::intents::Target::Node(parent)),
                                parameters: BTreeMap::new(),
                                sequence: 42 + index as u64,
                                basis: Value::Array(vec![
                                    Value::Bytes(vec![1; 16]),
                                    ground.to_value(),
                                    Value::Uint(1),
                                    Value::Uint(0),
                                ]),
                                expiry: i64::MAX,
                                resources: Vec::new(),
                                fallbacks: Vec::new(),
                                replaces: None,
                                body: None,
                                reflex: false,
                            },
                        };
                        append_member_leave_answers(&mut e.out, |id| {
                            (id == leave.id).then(|| answer.clone())
                        })
                        .unwrap();
                        audit(&e.out);
                        flush(&mut e, &mut tree);
                        if !e.waits(leave.id) && !e.member_leave_pending(&tree, leave.id) {
                            *completed.entry(leave.id).or_default() += 1;
                        }
                        leaves.push(leave);
                    }
                    assert!(e.carries.get(&child).is_some_and(|carry| carry.lowering()));
                    for now in (52_000..=10_002_000).step_by(50_000) {
                        assert!(c.step(&town.surfaces, 50_000, now).refused.is_empty());
                        e.tick(&tree, &mut c, &mut slots, &town, now);
                        audit(&e.out);
                        flush(&mut e, &mut tree);
                        e.member_builds(&tree, &mut c, &mut slots, &town, now);
                        audit(&e.out);
                        flush(&mut e, &mut tree);
                        let (ready, refused) = e.assembled();
                        assert!(refused.is_empty());
                        for ready in ready {
                            assert_eq!(ready.activity, child);
                            audit(&ready.effects);
                            checked_ready(&mut e, &mut tree, now, &ready);
                        }
                        for retry in e.reruns() {
                            assert!(
                                leaves
                                    .iter()
                                    .any(|leave| leave_ids(leave) == leave_ids(&retry))
                            );
                            e.act(&tree, &mut c, &mut slots, &town, &retry, now)
                                .unwrap();
                            audit(&e.out);
                            flush(&mut e, &mut tree);
                            if !e.waits(retry.id) && !e.member_leave_pending(&tree, retry.id) {
                                *completed.entry(retry.id).or_default() += 1;
                            }
                        }
                        for id in e.answered() {
                            assert!(leaves.iter().any(|leave| leave.id == id));
                            *completed.entry(id).or_default() += 1;
                        }
                        for who in [body, partner] {
                            assert!(matches!(c.body(who).unwrap().pose.support,
                                Support::Surface { surface, height: 0 } if surface == ground));
                        }
                        let material = tree.node(tree.handle(load).unwrap()).unwrap();
                        if material.parent() == Some(child) {
                            assert_eq!(
                                material.place().unwrap(),
                                held,
                                "actual held transform remains authoritative"
                            );
                            assert_eq!(Fixed::of(&tree, ground).unwrap(), fixed);
                            assert_eq!(material.slot(), Some(sim::activity::carry::SLOT));
                            assert_eq!(held.support, Support::Slot);
                            // Carry's dynamic slot uses the published local material transform;
                            // static scene lookup cannot resolve that slot from a kind point.
                            let crew_pose = sim::ground::scene::xform_to(
                                &tree,
                                tree.handle(child).unwrap(),
                                tree.handle(ground).unwrap(),
                            )
                            .unwrap();
                            let x = sim::ground::scene::Xform {
                                pos: crew_pose.point(held.position).unwrap(),
                                rot: crew_pose.rot.then(held.orientation).unwrap(),
                            };
                            let holds = holds_on(&tree, child).unwrap();
                            assert!(!holds.holds.is_empty());
                            let carriers: Vec<_> = holds
                                .holds
                                .iter()
                                .map(|hold| crate::assembly::Carrier {
                                    body: hold.body,
                                    feet: c.body(hold.body).unwrap().pose.position,
                                    reach: slots.reach_of(hold.body),
                                    grip: hold.at,
                                    hands: Some(hold.hands),
                                })
                                .collect();
                            crate::assembly::out_of_reach(&carriers, (x.pos, x.rot)).unwrap();
                        } else {
                            assert_eq!(material.parent(), Some(ground));
                            assert!(matches!(material.place().unwrap().support,
                                Support::Surface { surface, height: 0 } if surface == ground));
                            released = true;
                            if leaves
                                .iter()
                                .all(|leave| !e.member_leave_pending(&tree, leave.id))
                            {
                                break;
                            }
                        }
                    }
                }
                assert!(
                    released && samples > 1,
                    "actual continuous native lowering precedes release"
                );
                let material = tree
                    .node(tree.handle(load).unwrap())
                    .unwrap()
                    .place()
                    .unwrap();
                let local = latest.orientation.rotate(held.position).unwrap();
                assert_eq!(material.position, latest.position.plus(local).unwrap());
                assert_eq!(
                    material.orientation,
                    latest.orientation.then(held.orientation).unwrap()
                );
                for leave in &leaves {
                    assert_eq!(completed.get(&leave.id), Some(&1));
                    assert!(e.activities.holder(leave.body).is_none());
                    assert!(c.claims(leave.body).unwrap().running().is_empty());
                }
                assert!(pending_member_leave_answers(&tree).unwrap().is_empty());
                e.tick(&tree, &mut c, &mut slots, &town, 11_000_000);
                flush(&mut e, &mut tree);
                assert!(e.answered().is_empty());
                assert!(e.reruns().is_empty());
                let mut town = Town::new(
                    tree.frozen(),
                    ground,
                    Doors::new(header.clone(), e.rules.clone(), tree.next()),
                )
                .unwrap();
                let mut runner = sim::host::Runner::new(50_000);
                runner.controller = c;
                let target = Vec3::new(at.x - 1_000_000, at.y, at.z);
                runner
                    .start(
                        body,
                        Box::new(skills::route::Route::new(
                            vec![skills::route::Leg {
                                to: target,
                                link: None,
                            }],
                            1_000_000,
                            50_000,
                        )),
                    )
                    .unwrap();
                for _ in 0..80 {
                    runner.tick(&mut town).unwrap();
                    assert!(runner.refused.is_empty());
                    if apart(runner.controller.body(body).unwrap().pose.position, target)
                        <= skills::route::AT_GOAL
                    {
                        break;
                    }
                }
                assert!(
                    apart(runner.controller.body(body).unwrap().pose.position, target)
                        <= skills::route::AT_GOAL
                );
                assert_eq!(
                    tree.node(tree.handle(load).unwrap())
                        .unwrap()
                        .place()
                        .unwrap(),
                    material
                );
                return;
            }
            assert!(
                e.member_follow_arrival(&tree, &c, &mut town, child, body, partner),
                "a stopped authorized pre-raise approach must finish its follower, not silently retry a completed Turn"
            );
            let delta = facing.rotate(Vec3::new(-carry.span, 0, 0)).unwrap();
            let target = Vec3::new(at.x + delta.x, at.y, at.z + delta.z);
            let mut runner = sim::host::Runner::new(50_000);
            runner.controller = c;
            runner
                .start(
                    partner,
                    Box::new(
                        skills::close::Follow::at(body, [delta.x, delta.z], Some(20_000_000))
                            .with_arrival(skills::close::FollowArrival::Exact { tick: 50_000 }),
                    ),
                )
                .unwrap();
            let fixed = Fixed::of(&tree, ground).unwrap();
            for i in 1..=20 {
                runner.tick(&mut town).unwrap();
                assert!(runner.refused.is_empty());
                let back = runner.controller.body(partner).unwrap().pose;
                assert_eq!(back.frame.node, ground);
                assert!(
                    matches!(back.support, Support::Surface { surface, height: 0 } if surface == ground)
                );
                assert_eq!(runner.controller.body(body).unwrap().pose.position, at);
                e.carries
                    .get_mut(&child)
                    .unwrap()
                    .step(&mut tree, i * 50_000, at, back.position, &fixed)
                    .unwrap();
                if back.position == target {
                    break;
                }
            }
            assert_eq!(
                runner.controller.body(partner).unwrap().pose.position,
                target,
                "existing native Exact Follow completes the real residual"
            );
            let carry = &e.carries[&child];
            let actual = Carry::pose_at(at, target, 0).unwrap();
            assert_eq!(
                pre_raise_next(
                    at,
                    destination,
                    carry.load.resting(actual.0, actual.1).unwrap(),
                    lay
                )
                .unwrap(),
                PreRaiseStep::SetDown
            );
            runner.tick(&mut town).unwrap();
            let hands = e.activities.members(child).unwrap().to_vec();
            let mut slots = Slots::new();
            e.member_part(
                &tree,
                &mut runner.controller,
                &mut slots,
                &town,
                2_000_000,
                child,
                &hands,
                (plan, 1),
            )
            .unwrap();
            assert!(
                e.carries[&child].lowering(),
                "actual SetDown admitted after the native follower movement"
            );
            assert!(e.out.iter().any(|effect| {
                effect.envelope.cause == Cause::Intent(join.intent)
                    && effect.events.as_ref().is_some_and(|events| {
                        events.iter().any(|event| {
                            event.name.as_str() == "souls:carry-track"
                                && event.fields.get(&3).and_then(|v| {
                                    if let Value::Text(t) = v {
                                        Some(t.as_str())
                                    } else {
                                        None
                                    }
                                }) == Some("souls:set-down")
                        })
                    })
            }));
            return;
        }
        if let LeaveCase::FollowArrival(delta, expected) = case {
            let front = Vec3::new(at.x + delta[0], at.y, at.z + delta[1]);
            let admitted = town
                .view_for(body)
                .unwrap()
                .level_under(c.body(body).unwrap(), front)
                .expect("the ordinary Walk endpoint has native ground");
            assert_eq!(admitted.0, ground);
            assert_eq!(admitted.1 == at, expected, "native endpoint control");
            if delta == [-453, 190] {
                assert_ne!(front, admitted.1, "fractional point resolves natively");
            }
            let carry = &e.carries[&child];
            e.asm.as_mut().unwrap().approaches.insert(
                child,
                (
                    Vec3::new(front.x - carry.span / 2, carry.load.carried, front.z),
                    Quat::IDENTITY,
                ),
            );
            assert_eq!(
                e.member_follow_arrival(&tree, &c, &mut town, child, body, partner),
                expected,
                "exact Follow is enabled only at the leader's native admitted endpoint"
            );
            return;
        }
        if matches!(
            case,
            LeaveCase::LandingRefused
                | LeaveCase::LandingRestart
                | LeaveCase::LoweringBadContext
                | LeaveCase::LoweringRestart
                | LeaveCase::LandingLeaves
                | LeaveCase::LandingParentLeaves
                | LeaveCase::LandingBadContext
                | LeaveCase::LandingMismatchedContext
                | LeaveCase::LandingMissingContext
                | LeaveCase::ParkedDeparture
                | LeaveCase::TrackedDeparture
                | LeaveCase::PendingLiftDeparture
                | LeaveCase::PendingLandingDeparture
                | LeaveCase::PendingLandingBuild
                | LeaveCase::ParkedNonHolder
        ) {
            // Fixture setup is already committed in tree; only subsequent live effects are flushed.
            e.out.clear();
            e.activities.stream.clear();
            let down = Act {
                id: mint.mint().unwrap(),
                soul,
                body,
                verb: Verb::SetDown,
                target: Some(child),
                params: BTreeMap::new(),
            };
            let mut slots = Slots::new();
            e.act(&tree, &mut c, &mut slots, &town, &down, 2_000)
                .unwrap();
            flush(&mut e, &mut tree);
            let end = if matches!(
                case,
                LeaveCase::LoweringRestart | LeaveCase::LoweringBadContext
            ) {
                3_000
            } else {
                e.carries[&child].hoist.unwrap().t1
            };
            if !matches!(
                case,
                LeaveCase::LoweringRestart | LeaveCase::LoweringBadContext
            ) {
                e.tick(&tree, &mut c, &mut slots, &town, end);
                let (mut ready, _) = e.assembled();
                assert_eq!(
                    ready.len(),
                    1,
                    "the final landing must await paired map admission"
                );
                let landing = ready.pop().unwrap();
                assert_eq!(landing.answer_intent(), Some(down.id));
                if landing_build {
                    assert_eq!(landing.step, crate::assembly::Step::GenericLanding);
                    assert_eq!(e.carry_landings[&child].board, load);
                    assert!(!e.carries.contains_key(&child));
                    let before = tree.node(tree.handle(load).unwrap()).unwrap().place();
                    let contacts = holds_on(&tree, child).unwrap();
                    assert_eq!(contacts.load, load);
                    assert_eq!(contacts.holds.len(), 2);
                    assert_eq!(
                        tree.node(tree.handle(load).unwrap()).unwrap().parent(),
                        Some(child)
                    );
                    assert_eq!(
                        tree.node(tree.handle(load).unwrap()).unwrap().slot(),
                        Some(sim::activity::carry::SLOT)
                    );
                    assert_eq!(goal_of(&tree, child), Some((plan, 1)));
                    for activity in [parent, child] {
                        let members = e.activities.members(activity).unwrap();
                        assert!(
                            members
                                .iter()
                                .any(|m| m.body == body && m.intent == join.intent)
                        );
                        assert!(
                            members
                                .iter()
                                .any(|m| m.body == partner && m.intent == partner_join.intent)
                        );
                    }
                    let queued: Vec<_> = e.out.iter().map(Effect::to_value).collect();
                    let streamed: Vec<_> =
                        e.activities.stream.iter().map(Effect::to_value).collect();
                    let walked = e.member_builds(&tree, &mut c, &mut slots, &town, end + 1);
                    assert!(
                        walked.is_empty(),
                        "pending landing cannot create pickup work"
                    );
                    assert!(
                        !e.member_waits.contains_key(&parent),
                        "a real pending landing is not a static pose refusal: {:?}",
                        e.member_waits.get(&parent)
                    );
                    assert!(e.assembled().0.is_empty(), "no duplicate landing or Take");
                    assert_eq!(
                        e.out.iter().map(Effect::to_value).collect::<Vec<_>>(),
                        queued
                    );
                    assert_eq!(
                        e.activities
                            .stream
                            .iter()
                            .map(Effect::to_value)
                            .collect::<Vec<_>>(),
                        streamed
                    );
                    assert_eq!(e.carry_landings[&child].board, load);
                    assert_eq!(
                        tree.node(tree.handle(load).unwrap()).unwrap().place(),
                        before
                    );
                    assert_eq!(holds_on(&tree, child).unwrap(), contacts);
                    checked_ready(&mut e, &mut tree, end + 2, &landing);
                    assert!(!e.carry_landings.contains_key(&child));
                    let landed = tree.node(tree.handle(load).unwrap()).unwrap();
                    assert_eq!(landed.parent(), Some(ground));
                    assert!(
                        matches!(landed.place().unwrap().support, Support::Surface { surface, height: 0 } if surface == ground)
                    );
                    e.tick(&tree, &mut c, &mut slots, &town, end + 50_000);
                    flush(&mut e, &mut tree);
                    let retry = e.member_builds(&tree, &mut c, &mut slots, &town, end + 50_001);
                    let (prepared, refused) = e.assembled();
                    assert!(refused.is_empty());
                    assert!(
                        !retry.is_empty()
                            || prepared.iter().any(|ready| ready.activity == child
                                && ready.step == crate::assembly::Step::Taken),
                        "the committed landing resumes an ordinary pickup Walk or native Take: {:?}",
                        e.member_waits.get(&parent)
                    );
                    assert!(retry.iter().all(|walk| {
                        walk.activity == child
                            && [(body, join.intent), (partner, partner_join.intent)]
                                .contains(&(walk.body, walk.join))
                    }));
                    assert!(
                        e.member_waits
                            .get(&parent)
                            .is_none_or(|(name, _)| name != "member.pose")
                    );
                    return;
                }
                if matches!(case, LeaveCase::PendingLandingDeparture) {
                    let before = tree.node(tree.handle(load).unwrap()).unwrap().place();
                    let leave = Act {
                        id: mint.mint().unwrap(),
                        soul,
                        body,
                        verb: Verb::Leave,
                        target: Some(child),
                        params: BTreeMap::new(),
                    };
                    e.act(&tree, &mut c, &mut slots, &town, &leave, end + 1)
                        .unwrap();
                    flush(&mut e, &mut tree);
                    assert!(
                        !e.activities
                            .members(child)
                            .unwrap()
                            .iter()
                            .any(|m| m.body == body),
                        "the first real holder is free while the other holds through map admission"
                    );
                    assert!(c.claims(body).unwrap().running().is_empty());
                    let contacts = holds_on(&tree, child).unwrap();
                    assert_eq!(contacts.holds.len(), 1);
                    assert_eq!(contacts.holds[0].body, partner);
                    assert_eq!(
                        tree.node(tree.handle(load).unwrap()).unwrap().place(),
                        before
                    );
                    let marker = e.landing_refusal(&landing, end + 2, &tree).unwrap();
                    e.out.extend(marker);
                    flush(&mut e, &mut tree);
                    e.part_written(&landing, false, end + 2, &tree);
                    e.tick(&tree, &mut c, &mut slots, &town, end + 100_000);
                    flush(&mut e, &mut tree);
                    let contacts = holds_on(&tree, child).unwrap();
                    assert_eq!(contacts.holds.len(), 1);
                    assert_eq!(contacts.holds[0].body, partner);
                    assert_eq!(
                        tree.node(tree.handle(load).unwrap()).unwrap().place(),
                        before
                    );
                    assert!(
                        e.assembled().0.is_empty(),
                        "refusal does not replay the old request"
                    );
                    return;
                }

                let wrong = crate::assembly::Ready {
                    by: Some((mint.mint().unwrap(), soul)),
                    ..landing.clone()
                };
                assert_eq!(
                    e.landing_refusal(&wrong, end, &tree).unwrap_err().name,
                    "carry.landing-state"
                );
                let marker = e.landing_refusal(&landing, end, &tree).unwrap();
                assert_eq!(marker.len(), 1);
                e.out.extend(marker);
                flush(&mut e, &mut tree);
                e.part_written(&landing, false, end, &tree);
            }
            let supported = tree.to_state();
            if matches!(
                case,
                LeaveCase::ParkedDeparture
                    | LeaveCase::TrackedDeparture
                    | LeaveCase::ParkedNonHolder
            ) {
                if matches!(case, LeaveCase::ParkedNonHolder) {
                    // A restored member record is not a physical hand. Keep the canonical single real hold.
                    e.drop_grip(
                        &mut tree,
                        child,
                        partner,
                        end,
                        (end, Actor::World, Cause::World),
                    );
                    e.collect(None);
                    flush(&mut e, &mut tree);
                    assert_eq!(holds_on(&tree, child).unwrap().holds.len(), 1);
                    assert_eq!(e.activities.members(child).unwrap().len(), 2);
                }
                let before = tree
                    .node(tree.handle(load).unwrap())
                    .unwrap()
                    .place()
                    .unwrap();
                if matches!(case, LeaveCase::TrackedDeparture) {
                    let from = c.body(body).unwrap().pose.position;
                    c.carry_on(
                        body,
                        super::super::walk_track(
                            ground,
                            &crate::assembly::Walk {
                                body,
                                from,
                                to: Vec3::new(from.x + 100_000, from.y, from.z),
                                speed: 200_000,
                            },
                        ),
                    )
                    .unwrap();
                    assert!(c.carried(body));
                }
                let before_leave = (c.body(body).unwrap().pose, c.lands_at(body));
                let leave = Act {
                    id: mint.mint().unwrap(),
                    soul,
                    body,
                    verb: Verb::Leave,
                    target: Some(child),
                    params: BTreeMap::new(),
                };
                e.act(&tree, &mut c, &mut slots, &town, &leave, end + 1)
                    .unwrap();
                flush(&mut e, &mut tree);
                if matches!(case, LeaveCase::ParkedNonHolder) {
                    assert!(
                        e.activities
                            .members(child)
                            .unwrap()
                            .iter()
                            .any(|m| m.body == body),
                        "a non-holding member does not replace the final physical holder"
                    );
                    assert_eq!(holds_on(&tree, child).unwrap().holds[0].body, body);
                    assert_eq!(
                        tree.node(tree.handle(load).unwrap()).unwrap().place(),
                        Some(before)
                    );
                    assert!(e.held[&child].iter().any(|a| a.id == leave.id));
                    return;
                }
                assert!(
                    !e.activities
                        .members(child)
                        .unwrap()
                        .iter()
                        .any(|m| m.body == body),
                    "the first carrier is free while a real other holder remains"
                );
                assert!(
                    c.claims(body).unwrap().running().is_empty(),
                    "departure releases locomotion immediately"
                );
                if matches!(case, LeaveCase::TrackedDeparture) {
                    assert!(
                        c.carried(body),
                        "leave preserves the unregistered track owned by another movement"
                    );
                    assert_eq!(
                        (c.body(body).unwrap().pose, c.lands_at(body)),
                        before_leave,
                        "leave preserves the foreign track destination and exact pose/support"
                    );
                }
                assert_eq!(e.activities.holder(partner), Some(child));
                let contacts = holds_on(&tree, child).expect("remaining real hold");
                assert_ne!(contacts.phase, sim::activity::carry::grips::RELEASED);
                assert!(
                    contacts.holds.iter().all(|h| h.body != body),
                    "a departed hand cannot remain an active contact"
                );
                assert_eq!(contacts.holds.len(), 1);
                assert_eq!(contacts.holds[0].body, partner);
                let part = tree.node(tree.handle(load).unwrap()).unwrap();
                assert_eq!(part.parent(), Some(child));
                assert_eq!(part.place(), Some(before));
                assert!(
                    e.carry_refused.contains_key(&child),
                    "refused lowering remains frozen at its supported pose"
                );
                return;
            }
            if matches!(
                case,
                LeaveCase::LoweringBadContext
                    | LeaveCase::LoweringRestart
                    | LeaveCase::LandingLeaves
                    | LeaveCase::LandingParentLeaves
                    | LeaveCase::LandingBadContext
                    | LeaveCase::LandingMismatchedContext
                    | LeaveCase::LandingMissingContext
            ) {
                let mut answers = Vec::new();
                for (index, (body, soul)) in [(body, soul), (partner, partner_soul)]
                    .into_iter()
                    .enumerate()
                {
                    let target = if index == 1 && matches!(case, LeaveCase::LandingParentLeaves) {
                        parent
                    } else {
                        child
                    };
                    let leave = Act {
                        id: mint.mint().unwrap(),
                        soul,
                        body,
                        verb: Verb::Leave,
                        target: Some(target),
                        params: BTreeMap::new(),
                    };
                    let answer = PendingLeaveAnswer {
                        intent: leave.id,
                        body,
                        key: vec![index as u8, 42],
                        request: replica::intents::Intent {
                            actor: Actor::Soul(soul),
                            verb: Name::new("activity:leave").unwrap(),
                            target: Some(replica::intents::Target::Node(target)),
                            parameters: BTreeMap::new(),
                            sequence: 42 + index as u64,
                            basis: Value::Array(vec![
                                Value::Bytes(vec![1; 16]),
                                ground.to_value(),
                                Value::Uint(1),
                                Value::Uint(0),
                            ]),
                            expiry: end + 10,
                            resources: Vec::new(),
                            fallbacks: Vec::new(),
                            replaces: None,
                            body: None,
                            reflex: false,
                        },
                    };
                    e.act(&tree, &mut c, &mut slots, &town, &leave, end + 1)
                        .unwrap();
                    if index == 0 {
                        assert!(
                            !e.activities
                                .members(child)
                                .unwrap()
                                .iter()
                                .any(|m| m.body == body)
                        );
                        assert!(c.claims(body).unwrap().running().is_empty());
                    } else {
                        answers.push(answer);
                    }
                    if index == 1 {
                        let before = e.out.clone();
                        assert_eq!(
                            append_member_leave_answers(&mut e.out, |_| None)
                                .unwrap_err()
                                .name,
                            "member.leave-answer-context"
                        );
                        assert_eq!(
                            e.out, before,
                            "missing context writes no partial acceptance"
                        );
                        let mut wrong = answers[0].clone();
                        wrong.body = body;
                        wrong.request.target = Some(replica::intents::Target::Node(ground));
                        assert!(
                            append_member_leave_answers(&mut e.out, |_| Some(wrong.clone()))
                                .is_err()
                        );
                        assert_eq!(
                            e.out, before,
                            "mismatched context writes no partial acceptance"
                        );
                    }
                    append_member_leave_answers(&mut e.out, |id| {
                        answers.iter().find(|a| a.intent == id).cloned()
                    })
                    .unwrap();
                    flush(&mut e, &mut tree);
                }
                assert_eq!(
                    pending_member_leave_answers(&tree).unwrap(),
                    answers,
                    "the final accepted request retains its exact original receipt context"
                );
                for answer in &answers {
                    assert!(
                        e.member_leave_pending(&tree, answer.intent),
                        "expired original deadlines remain guarded"
                    );
                }
                assert_eq!(
                    e.activities.members(child).unwrap().len(),
                    1,
                    "only the final real carrier keeps support while landing is refused"
                );
                let supported_part = tree.node(tree.handle(load).unwrap()).unwrap();
                assert_eq!(supported_part.parent(), Some(child));
                assert_eq!(supported_part.place().unwrap().support, Support::Slot);
                let supported_pose = supported_part.place();
                assert_eq!(holds_on(&tree, child).unwrap().holds.len(), 1);
                assert_eq!(holds_on(&tree, child).unwrap().holds[0].body, partner);

                for (b, _) in &bodies {
                    let drivers: Vec<_> = c.claims(*b).unwrap().running().keys().copied().collect();
                    for driver in drivers {
                        c.release(*b, driver).unwrap();
                    }
                }
                if matches!(
                    case,
                    LeaveCase::LoweringBadContext
                        | LeaveCase::LandingBadContext
                        | LeaveCase::LandingMismatchedContext
                        | LeaveCase::LandingMissingContext
                ) {
                    let mut records = parked_leaves(&tree, child).unwrap();
                    let mut wrong = answers[0].clone();
                    wrong.request.actor = if matches!(case, LeaveCase::LandingMismatchedContext) {
                        Actor::Soul(soul)
                    } else {
                        Actor::World
                    };
                    records[0].1 = if matches!(case, LeaveCase::LandingMissingContext) {
                        Value::Array(Vec::new())
                    } else {
                        wrong.value()
                    };
                    e.out.push(
                        crate::carrier::entry(
                            &tree,
                            child,
                            vec![Change::Set {
                                node: child,
                                field: F_PARKED_LEAVES,
                                to: parked_value(&records),
                                by: None,
                            }],
                            end + 2,
                            Cause::World,
                            Actor::World,
                        )
                        .unwrap(),
                    );
                    flush(&mut e, &mut tree);
                    assert_eq!(
                        parked_leaves(&tree, child).unwrap_err().name,
                        "member.leave-answer-context"
                    );
                    assert!(pending_member_leave_answers(&tree).unwrap().is_empty());
                }
                e.held.clear();
                e.carry_refused.clear();
                e.carries.clear();
                e.restore(&tree, &mut c, &mut slots).unwrap();
                assert_eq!(
                    tree.node(tree.handle(load).unwrap()).unwrap().place(),
                    supported_pose
                );

                if matches!(
                    case,
                    LeaveCase::LoweringBadContext
                        | LeaveCase::LandingBadContext
                        | LeaveCase::LandingMismatchedContext
                        | LeaveCase::LandingMissingContext
                ) {
                    assert!(
                        !e.held.contains_key(&child),
                        "invalid context restores no request authority"
                    );
                    let supported = tree.to_state();
                    e.tick(&tree, &mut c, &mut slots, &town, end + 1_000_000);
                    assert!(
                        e.assembled().0.is_empty(),
                        "invalid context cannot resume landing"
                    );
                    flush(&mut e, &mut tree);
                    assert_eq!(tree.to_state(), supported);
                    assert!(e.carry_invalid.contains(&child));
                    return;
                }
                assert_eq!(pending_member_leave_answers(&tree).unwrap(), answers);
                for answer in &answers {
                    assert!(e.member_leave_pending(&tree, answer.intent));
                    assert!(e.held[&child].iter().any(|act| act.id == answer.intent
                        && act.body == answer.body
                        && act.target.map(replica::intents::Target::Node)
                            == answer.request.target));
                }
                // Accepted leaves themselves resume the existing final transition after recovery;
                // the already-terminal set-down is never replayed and no third command is supplied.
                e.tick(&tree, &mut c, &mut slots, &town, end + 1_000_000);
                if matches!(
                    case,
                    LeaveCase::LoweringRestart | LeaveCase::LoweringBadContext
                ) {
                    assert_eq!(
                        e.carries[&child].hoist.unwrap().by,
                        Some((answers[0].intent, partner_soul)),
                        "restarted lowering retains accepted Leave authority"
                    );
                    let finish = e.carries[&child].hoist.unwrap().t1;
                    flush(&mut e, &mut tree);
                    e.tick(&tree, &mut c, &mut slots, &town, finish);
                }
                let (retry, _) = e.assembled();
                assert_eq!(retry.len(), 1);
                assert_eq!(retry[0].answer_intent(), Some(answers[0].intent));
                assert!(retry[0].effects.iter().all(|effect| {
                    effect.envelope.cause == Cause::Intent(answers[0].intent)
                        && effect.envelope.actor == answers[0].request.actor
                }));
                e.out.extend(retry[0].effects.clone());
                flush(&mut e, &mut tree);
                e.part_written(&retry[0], true, end + 1_000_000, &tree);
                let reruns = e.reruns();
                assert_eq!(reruns.len(), 1, "the final accepted leave resumes once");
                for act in reruns {
                    e.act(&tree, &mut c, &mut slots, &town, &act, end + 1_000_001)
                        .unwrap();
                    flush(&mut e, &mut tree);
                    assert!(!e.member_leave_pending(&tree, act.id));
                }
                assert!(pending_member_leave_answers(&tree).unwrap().is_empty());
                assert!(e.activities.members(child).is_none_or(|m| m.is_empty()));
                assert_eq!(
                    tree.node(tree.handle(load).unwrap()).unwrap().parent(),
                    Some(ground)
                );
                assert!(
                    e.reruns().is_empty(),
                    "completion does not duplicate either leave"
                );
                return;
            }
            if matches!(case, LeaveCase::LandingRestart) {
                for (b, _) in &bodies {
                    let drivers: Vec<_> = c.claims(*b).unwrap().running().keys().copied().collect();
                    for driver in drivers {
                        c.release(*b, driver).unwrap();
                    }
                }
                e.carry_refused.clear();
                e.carry_landings.clear();
                e.restore(&tree, &mut c, &mut slots).unwrap();
            }
            e.tick(&tree, &mut c, &mut slots, &town, end + 50_000);
            assert!(
                e.assembled().0.is_empty(),
                "a refused request cannot replay on the next tick"
            );
            flush(&mut e, &mut tree);
            assert!(
                tree.to_state() == supported,
                "no release or implicit lift after refusal"
            );
            assert_eq!(
                e.loaded_crew(body),
                Some(child),
                "the supported load still binds its real carrier"
            );
            let retry = Act {
                id: mint.mint().unwrap(),
                ..down
            };
            e.act(&tree, &mut c, &mut slots, &town, &retry, end + 100_000)
                .unwrap();
            let (ready, _) = e.assembled();
            assert_eq!(
                ready.len(),
                1,
                "a new explicit request may revalidate the landing"
            );
            assert_eq!(ready[0].answer_intent(), Some(retry.id));
            e.out.extend(ready[0].effects.clone());
            flush(&mut e, &mut tree);
            e.part_written(&ready[0], true, end + 100_000, &tree);
            assert_eq!(
                tree.node(tree.handle(load).unwrap()).unwrap().parent(),
                Some(ground)
            );
            assert_eq!(
                tree.node(tree.handle(child).unwrap())
                    .unwrap()
                    .fields()
                    .get(&super::super::F_REFUSED_LANDING),
                Some(&Value::Array(Vec::new()))
            );
            return;
        }
        if standing {
            let stage = include_str!("../../sim/src/structure/fixtures/test_stage.json");
            let stage = if completion {
                stage.replace("mars:test_post", "mars:rack_upright_12ft")
            } else {
                stage.to_owned()
            };
            let entries = Arc::new(Json::Obj(vec![
                (
                    "mars:test_stage".into(),
                    replica::rules::json::parse(&stage).unwrap(),
                ),
                (
                    if completion {
                        "mars:rack_upright_12ft"
                    } else {
                        "mars:test_post"
                    }
                    .into(),
                    if completion {
                        frame_entry
                    } else {
                        replica::rules::json::parse(include_str!(
                            "../../sim/src/structure/fixtures/test_post.json"
                        ))
                        .unwrap()
                    },
                ),
                (
                    "mars:test_rail".into(),
                    replica::rules::json::parse(include_str!(
                        "../../sim/src/structure/fixtures/test_rail.json"
                    ))
                    .unwrap(),
                ),
                (
                    "mars:deck_beam".into(),
                    replica::rules::json::parse(include_str!(
                        "../../../../content/kinds/construction/deck_beam.json"
                    ))
                    .unwrap(),
                ),
                (
                    if completion {
                        "mars:carry"
                    } else {
                        "test:member"
                    }
                    .into(),
                    replica::rules::json::parse(
                        r#"{"state":{"member_steps":{"default":"assembly"}}}"#,
                    )
                    .unwrap(),
                ),
            ]));
            e = e.with_loads(&entries).with_structure(&entries);
            assert!(
                e.asm
                    .as_ref()
                    .unwrap()
                    .structure()
                    .is_assembly("mars:test_stage")
            );
        }
        e.activities.stream.clear();
        if let Some(track_case) = match case {
            LeaveCase::Stance(track_case) => Some(track_case),
            LeaveCase::SeatedDeparture => Some(StanceTrack::Owned),
            LeaveCase::PendingTake(_) => Some(StanceTrack::Owned),
            _ => None,
        } {
            // No test-installed controller track: a real unseat and put must reach the
            // checked Seated callback before Engine::tick installs the stance walk.
            let mut slots = Slots::new();
            e.out.clear();
            let unseat = Act {
                id: mint.mint().unwrap(),
                soul,
                body,
                verb: if matches!(case, LeaveCase::PendingTake(_)) {
                    Verb::Take
                } else {
                    Verb::Unseat
                },
                target: Some(child),
                params: BTreeMap::from([(1, load.to_value())]),
            };
            e.act(&tree, &mut c, &mut slots, &town, &unseat, 2_000)
                .unwrap();
            if let LeaveCase::PendingTake(boundary) = case {
                assert!(
                    e.taking.contains_key(&child),
                    "native Take awaits its actual commit"
                );
                assert_eq!(
                    tree.node(tree.handle(load).unwrap()).unwrap().parent(),
                    Some(ground)
                );
                assert!(
                    matches!(tree.node(tree.handle(load).unwrap()).unwrap().place().unwrap().support,
                    Support::Surface { surface, height: 0 } if surface == ground)
                );
                let leave = Act {
                    id: mint.mint().unwrap(),
                    soul,
                    body,
                    verb: Verb::Leave,
                    target: Some(if boundary == TakeBoundary::Ordinary {
                        child
                    } else {
                        parent
                    }),
                    params: BTreeMap::new(),
                };
                let outcome = e.act(&tree, &mut c, &mut slots, &town, &leave, 2_001);
                if boundary == TakeBoundary::Ordinary {
                    assert_eq!(outcome.unwrap_err().name, "crew.setting-in");
                    assert!(!e.member_leave_pending(&e.member_tree(&tree).unwrap(), leave.id));
                    return;
                }
                assert!(
                    outcome.is_ok(),
                    "one parent Leave must remain pending through Take, not terminate: {outcome:?}"
                );
                let mut answer = PendingLeaveAnswer {
                    intent: leave.id,
                    body: leave.body,
                    key: vec![1, 2, 3],
                    request: replica::intents::Intent {
                        actor: Actor::Soul(leave.soul),
                        verb: n("activity:leave"),
                        target: Some(replica::intents::Target::Node(parent)),
                        parameters: BTreeMap::new(),
                        sequence: 42,
                        basis: Value::Array(vec![
                            Value::Bytes(vec![1; 16]),
                            ground.to_value(),
                            Value::Uint(1),
                            Value::Uint(0),
                        ]),
                        expiry: 1_000_000,
                        resources: Vec::new(),
                        fallbacks: Vec::new(),
                        replaces: None,
                        body: None,
                        reflex: false,
                    },
                };
                if boundary == TakeBoundary::Durable {
                    answer.request.expiry = i64::MAX;
                    let Value::Map(request) = answer.request.to_value() else {
                        panic!("request map")
                    };
                    answer.key = replica::encode::encode(&request[&1]).unwrap();
                }
                append_member_leave_answers(&mut e.out, |id| {
                    (id == leave.id).then(|| answer.clone())
                })
                .unwrap();
                flush(&mut e, &mut tree);
                let pending = e.member_tree(&tree).unwrap();
                let parked = parked_leaves(&pending, child).unwrap();
                assert_eq!(parked.len(), 1);
                assert_eq!(leave_ids(&parked[0].0), leave_ids(&leave));
                assert_eq!(parked[0].0.target, Some(parent));
                assert!(e.member_leave_pending(&pending, leave.id));
                for activity in [parent, child] {
                    assert!(
                        e.activities
                            .members(activity)
                            .unwrap()
                            .iter()
                            .any(|m| m.body == body && m.intent == join.intent)
                    );
                    assert!(
                        e.activities
                            .members(activity)
                            .unwrap()
                            .iter()
                            .any(|m| m.body == partner && m.intent == partner_join.intent)
                    );
                }
                if boundary == TakeBoundary::Accepted {
                    return;
                }
                let mut leaves = vec![leave.clone()];
                if matches!(
                    boundary,
                    TakeBoundary::BothFailed | TakeBoundary::Durable | TakeBoundary::Successful
                ) {
                    let other = Act {
                        id: mint.mint().unwrap(),
                        soul: if boundary == TakeBoundary::Durable {
                            soul
                        } else {
                            partner_soul
                        },
                        body: if boundary == TakeBoundary::Durable {
                            body
                        } else {
                            partner
                        },
                        ..leave.clone()
                    };
                    e.act(&tree, &mut c, &mut slots, &town, &other, 2_002)
                        .unwrap();
                    let mut other_answer = answer.clone();
                    other_answer.intent = other.id;
                    other_answer.body = other.body;
                    other_answer.request.actor = Actor::Soul(other.soul);
                    other_answer.request.sequence += 1;
                    append_member_leave_answers(&mut e.out, |id| {
                        (id == other.id).then(|| other_answer.clone())
                    })
                    .unwrap();
                    flush(&mut e, &mut tree);
                    leaves.push(other);
                }
                assert!(
                    e.member_builds(&tree, &mut c, &mut slots, &town, 2_003)
                        .is_empty()
                );
                assert!(
                    e.reruns().is_empty(),
                    "busy Take cannot prematurely dispatch pending departure"
                );
                if boundary == TakeBoundary::Successful {
                    checked(&mut e, &mut tree, 2_004, crate::assembly::Step::Taken);
                    let lift_end = e.carries[&child].hoist.as_ref().unwrap().t1;
                    // The real lift remains supported until its native duration ends.
                    assert!(lift_end > 2_004);
                    finish_original_parent_leaves(
                        &mut e, &mut tree, &mut c, &mut slots, &town, child, load, parent, ground,
                        &leaves, None, 2_004,
                    );
                    return;
                }
                if boundary == TakeBoundary::Restart {
                    for (id, _) in &bodies {
                        let drivers: Vec<_> =
                            c.claims(*id).unwrap().running().keys().copied().collect();
                        for driver in drivers {
                            c.release(*id, driver).unwrap();
                        }
                    }
                    let entries = Arc::clone(&e.entries);
                    let mut resumed = Engine::new(
                        header.clone(),
                        e.rules.clone(),
                        e.kinds.clone(),
                        Scope([0x59; 16]),
                    )
                    .with_loads(&entries)
                    .with_structure(&entries);
                    resumed.restore(&tree, &mut c, &mut slots).unwrap();
                    assert_eq!(
                        pending_member_leave_answers(&tree).unwrap(),
                        vec![answer.clone()]
                    );
                    assert!(resumed.member_leave_pending(&tree, leave.id));
                    e = resumed;
                } else {
                    let (ready, _) = e.assembled();
                    assert_eq!(ready.len(), 1);
                    assert_eq!(ready[0].step, crate::assembly::Step::Taken);
                    e.part_written(&ready[0], false, 2_004, &tree);
                    flush(&mut e, &mut tree);
                }
                if boundary == TakeBoundary::Durable {
                    use crate::answers::{self, Config, Event};
                    use sim::log::{Mem, recover};
                    use std::sync::mpsc::channel;
                    use std::time::Duration;
                    let pending = pending_member_leave_answers(&tree).unwrap();
                    assert_eq!(pending.len(), 2);
                    assert!(pending.iter().all(|p| p.body == body));
                    // Match canonical startup geometry before the lockstep publisher snapshots the seed.
                    let mut solids = e.resting_solids(&tree, 2_005).unwrap();
                    assert!(
                        !solids.is_empty(),
                        "the raw fixture still needs canonical resting geometry"
                    );
                    for (offset, effect) in solids.iter_mut().enumerate() {
                        effect.envelope.sequence = tree.next() + offset as u64;
                    }
                    let part = Part::of_effects(header.hash().to_bytes(), solids).unwrap();
                    tree.commit(&header, &part, &e.rules).unwrap();
                    assert!(e.resting_solids(&tree, 2_005).unwrap().is_empty());
                    assert_eq!(pending_member_leave_answers(&tree).unwrap(), pending);
                    let seed = replica::apply::Replica::restored(
                        header.clone(),
                        tree.frozen(),
                        tree.next(),
                    );
                    let make_config = || {
                        let mut cfg = Config::new(Scope([0x58; 16]), 1);
                        cfg.lockstep = true;
                        cfg.measures = false;
                        cfg.tick = Duration::from_micros(50_000);
                        cfg.engine = Some((e.rules.clone(), e.kinds.clone()));
                        let town_tree = tree.frozen();
                        let town_header = header.clone();
                        let town_rules = e.rules.clone();
                        let bodies = bodies.clone();
                        let tree_next = tree.next();
                        cfg.bodies = Some(Box::new(move |_| {
                            let town = Town::new(
                                town_tree,
                                ground,
                                Doors::new(town_header, town_rules, tree_next),
                            )
                            .expect("the committed fixture town is valid");
                            let placed = bodies
                                .into_iter()
                                .map(|(id, at)| {
                                    town.surfaces[&ground].place(id, pose.frame, at, Quat::IDENTITY)
                                })
                                .collect::<R<Vec<_>>>()?;
                            let mut b = crate::bodies::Bodies::new(town, 50_000)?;
                            for placed in placed {
                                b.add_body(
                                    Family {
                                        name: Name::new("test:walker").unwrap(),
                                        resources: vec![Resource {
                                            name: Name::new("test:legs").unwrap(),
                                            class: Class::Locomotion,
                                            slot: None,
                                        }],
                                    },
                                    placed,
                                )?;
                            }
                            Ok(b)
                        }));
                        cfg
                    };
                    let rules = || crate::checkers::Rules {
                        kinds: Arc::clone(&e.entries),
                        moves: replica::rules::json::Value::object([]),
                    };
                    let store = Mem::with(Vec::new());
                    let live = answers::start(seed.frozen(), rules(), store.clone(), make_config())
                        .unwrap();
                    let (done, ran) = channel();
                    live.events.send(Event::RunTo { tick: 0, done }).unwrap();
                    ran.recv_timeout(Duration::from_secs(30)).unwrap();
                    live.stop();
                    let records = recover(&store.0.lock().unwrap().bytes).unwrap().records;
                    let mut replayed = seed.frozen();
                    let mut terminals = BTreeMap::new();
                    let mut retirement = None;
                    for (record, bytes) in records.iter().enumerate() {
                        if sim::recorder::is_input(bytes) {
                            continue;
                        }
                        let part = Part::read(bytes).unwrap();
                        replayed.apply(&part).unwrap();
                        if pending_member_leave_answers(replayed.tree())
                            .unwrap()
                            .is_empty()
                        {
                            retirement.get_or_insert(record);
                        }
                        if let Some(Value::Array(rows)) = part.rest.get(&answers::ANSWERED) {
                            for row in rows {
                                let Value::Map(row) = row else {
                                    panic!("terminal row")
                                };
                                let id = replica::effects::read_id(&row[&3]).unwrap();
                                if leaves.iter().any(|leave| leave.id == id) {
                                    assert!(
                                        terminals.insert(id, (record, row[&4].clone())).is_none()
                                    );
                                }
                            }
                        }
                    }
                    assert!(
                        pending_member_leave_answers(replayed.tree())
                            .unwrap()
                            .is_empty()
                    );
                    let retirement_record =
                        retirement.expect("a native departure retires pending authority");
                    let retirement_part = Part::read(&records[retirement_record]).unwrap();
                    assert!(
                        retirement_part
                            .effects
                            .iter()
                            .flat_map(|e| e.events.iter().flatten())
                            .any(|event| event.name.as_str() == "souls:activity-left")
                    );
                    for activity in [parent, child] {
                        let node = replayed
                            .tree()
                            .node(replayed.tree().handle(activity).unwrap())
                            .unwrap();
                        let members = replica::activity::Node::from_fields(node.fields())
                            .unwrap()
                            .members;
                        let links = replayed.tree().links_at(activity);
                        assert!(!members.iter().any(|m| m.body == body
                            && m.soul == soul
                            && links.iter().any(|link| link.link == m.link)));
                        assert!(members.iter().any(|m| m.body == partner
                            && m.soul == partner_soul
                            && links.iter().any(|link| link.link == m.link)));
                    }
                    for leave in &leaves {
                        if let Some((_, Value::Bytes(frame))) = terminals.get(&leave.id) {
                            let Value::Map(frame) = replica::encode::decode(frame).unwrap().value
                            else {
                                panic!("saved frame map")
                            };
                            let Value::Map(answer) = &frame[&2] else {
                                panic!("saved answer map")
                            };
                            assert_eq!(
                                answer.get(&3),
                                Some(&Value::Uint(1)),
                                "the original Leave completed with a successful receipt"
                            );
                        }
                        assert_eq!(
                            terminals.get(&leave.id).map(|(record, _)| *record),
                            retirement,
                            "every original accepted Leave is terminal in the same durable retirement part"
                        );
                    }
                    let resumed = answers::start(seed, rules(), store, make_config()).unwrap();
                    let mut replies = Vec::new();
                    for p in &pending {
                        let (reply, rx) = channel();
                        resumed
                            .events
                            .send(Event::ArrivalAt {
                                tick: 1,
                                bytes: replica::encode::encode(&p.request.to_value()).unwrap(),
                                reply,
                            })
                            .unwrap();
                        replies.push((p.intent, rx));
                    }
                    let (done, ran) = channel();
                    resumed.events.send(Event::RunTo { tick: 1, done }).unwrap();
                    ran.recv_timeout(Duration::from_secs(30)).unwrap();
                    resumed.stop();
                    for (id, rx) in replies {
                        let Value::Bytes(expected) = &terminals[&id].1 else {
                            panic!("saved frame")
                        };
                        assert_eq!(
                            &rx.recv_timeout(Duration::from_secs(5)).unwrap(),
                            expected,
                            "restart replays the saved original terminal receipt"
                        );
                    }
                    return;
                }
                if matches!(boundary, TakeBoundary::Gone | TakeBoundary::Retiring) {
                    if boundary == TakeBoundary::Gone {
                        assert!(e.gone(&tree, &mut c, &[(soul, 0)], 2_005).is_empty());
                    } else {
                        let effects =
                            e.retiring(&tree, &mut c, body, mint.mint().unwrap(), soul, 2_005);
                        e.out.extend(effects);
                    }
                    flush(&mut e, &mut tree);
                    for activity in [parent, child] {
                        let members = e.activities.members(activity).unwrap();
                        assert!(!members.iter().any(|m| m.body == body && m.soul == soul));
                        assert!(
                            members
                                .iter()
                                .any(|m| m.body == partner && m.soul == partner_soul)
                        );
                    }
                }
                if matches!(
                    boundary,
                    TakeBoundary::Rejoin | TakeBoundary::Gone | TakeBoundary::Retiring
                ) {
                    let departure = Act {
                        id: mint.mint().unwrap(),
                        ..leave.clone()
                    };
                    if boundary == TakeBoundary::Rejoin {
                        e.act(&tree, &mut c, &mut slots, &town, &departure, 2_005)
                            .unwrap();
                        flush(&mut e, &mut tree);
                    }
                    assert_eq!(
                        e.answered(),
                        vec![leave.id],
                        "the original accepted obligation completes once with the real departure"
                    );
                    assert!(!e.member_leave_pending(&tree, leave.id));
                    assert!(pending_member_leave_answers(&tree).unwrap().is_empty());
                    assert!(!e.waits(leave.id));
                    let newer = Act {
                        id: mint.mint().unwrap(),
                        verb: Verb::Join,
                        params: BTreeMap::from([(1, Value::Text(role.clone()))]),
                        ..leave.clone()
                    };
                    e.act(&tree, &mut c, &mut slots, &town, &newer, 2_006)
                        .unwrap();
                    flush(&mut e, &mut tree);
                    // A child join derives the newly admitted parent's intent through the same native admission.
                    let ask = Ask {
                        intent: newer.id,
                        soul,
                        at: 2_007,
                    };
                    e.activities.next = tree.next();
                    e.activities
                        .join(&mut tree, &mut mint, &mut c, ask, body, child, &role, 1)
                        .unwrap();
                    e.activities.stream.clear();
                    e.unhold(child);
                    assert!(
                        e.reruns().is_empty(),
                        "no completed old obligation survives into the newer joins"
                    );
                    assert!(e.answered().is_empty());
                    for activity in [parent, child] {
                        assert!(
                            e.activities
                                .members(activity)
                                .unwrap()
                                .iter()
                                .any(|m| m.body == body && m.intent == newer.id)
                        );
                    }
                    return;
                }
                if boundary == TakeBoundary::NewerJoin {
                    e.activities.next = tree.next();
                    e.activities
                        .leave(
                            &mut tree,
                            &mut c,
                            &mut e.moves,
                            &mut e.due,
                            &mut mint,
                            Ask { at: 2_005, ..join },
                            body,
                            parent,
                        )
                        .unwrap();
                    let newer = Ask {
                        intent: mint.mint().unwrap(),
                        at: 2_006,
                        ..join
                    };
                    e.activities
                        .join(&mut tree, &mut mint, &mut c, newer, body, parent, &role, 1)
                        .unwrap();
                    e.activities.stream.clear();
                    assert!(!e.member_parent_leave(&tree, child, &leave));
                    e.member_builds(&tree, &mut c, &mut slots, &town, 2_007);
                    assert!(
                        e.reruns().is_empty(),
                        "old departure cannot consume the newer join"
                    );
                    e.unhold(child);
                    let queued = e.reruns();
                    assert_eq!(queued.len(), 1);
                    assert_eq!(queued[0].id, leave.id);
                    assert_eq!(
                        e.act(&tree, &mut c, &mut slots, &town, &queued[0], 2_008)
                            .unwrap_err()
                            .name,
                        "member.authorization-ended"
                    );
                    flush(&mut e, &mut tree);
                    assert!(!e.member_leave_pending(&tree, leave.id));
                    assert!(
                        e.activities
                            .members(parent)
                            .unwrap()
                            .iter()
                            .any(|m| m.body == body && m.intent == newer.intent)
                    );
                    return;
                }
                let mut completed = BTreeMap::<Id, usize>::new();
                for now in [2_010, 2_020, 2_030] {
                    let next = e.member_builds(&tree, &mut c, &mut slots, &town, now);
                    assert!(next.is_empty());
                    for retry in e.reruns() {
                        assert!(leaves.iter().any(|a| leave_ids(a) == leave_ids(&retry)));
                        *completed.entry(retry.id).or_default() += 1;
                        e.act(&tree, &mut c, &mut slots, &town, &retry, now)
                            .unwrap();
                        flush(&mut e, &mut tree);
                    }
                    assert_eq!(
                        tree.node(tree.handle(load).unwrap()).unwrap().parent(),
                        Some(ground)
                    );
                    assert!(
                        c.body(body).unwrap().linear == Vec3::ZERO
                            && c.body(partner).unwrap().linear == Vec3::ZERO
                    );
                }
                for departed in &leaves {
                    assert_eq!(completed.get(&departed.id), Some(&1));
                    for activity in [child, parent] {
                        assert!(
                            e.activities
                                .members(activity)
                                .is_none_or(|ms| ms.iter().all(|m| m.body != departed.body))
                        );
                    }
                    assert!(!e.member_leave_pending(&tree, departed.id));
                }
                assert!(pending_member_leave_answers(&tree).unwrap().is_empty());
                if boundary != TakeBoundary::BothFailed {
                    assert!(
                        e.activities
                            .members(parent)
                            .unwrap()
                            .iter()
                            .any(|m| m.body == partner && m.intent == partner_join.intent)
                    );
                } else {
                    assert!(e.activities.members(parent).is_none_or(|m| m.is_empty()));
                    assert!(
                        e.activities
                            .ids()
                            .into_iter()
                            .all(|id| id == parent || id == child),
                        "with all parent authority withdrawn no replacement child starts"
                    );
                }
                return;
            }
            checked(&mut e, &mut tree, 2_000, crate::assembly::Step::Taken);
            let lifted = e.carries[&child].hoist.as_ref().unwrap().t1;
            e.tick(&tree, &mut c, &mut slots, &town, lifted);
            flush(&mut e, &mut tree);
            assert!(!e.carries[&child].lifting());
            let put = Act {
                id: mint.mint().unwrap(),
                soul,
                body,
                verb: Verb::Put,
                target: Some(child),
                params: BTreeMap::from([(1, plan.to_value()), (2, Value::Uint(1))]),
            };
            e.act(&tree, &mut c, &mut slots, &town, &put, lifted + 1)
                .unwrap();
            flush(&mut e, &mut tree);
            let seated = e
                .asm
                .as_ref()
                .unwrap()
                .tracks(lifted + 1)
                .into_iter()
                .find(|t| t.activity == child)
                .unwrap()
                .until;
            e.tick(&tree, &mut c, &mut slots, &town, seated);
            flush(&mut e, &mut tree);
            if matches!(case, LeaveCase::SeatedDeparture) {
                assert!(e.asm.as_ref().unwrap().busy(child));
                let leave = Act {
                    id: mint.mint().unwrap(),
                    soul,
                    body,
                    verb: Verb::Leave,
                    target: Some(parent),
                    params: BTreeMap::new(),
                };
                let load_before = tree.node(tree.handle(load).unwrap()).unwrap().place();
                e.act(&tree, &mut c, &mut slots, &town, &leave, seated)
                    .unwrap();
                assert!(e.waits(leave.id));
                let held: Vec<_> = e
                    .held
                    .values()
                    .flatten()
                    .filter(|act| act.id == leave.id)
                    .collect();
                assert_eq!(held.len(), 1);
                assert_eq!(leave_ids(held[0]), leave_ids(&leave));
                assert_eq!(held[0].verb, Verb::Leave);
                assert_eq!(held[0].params, leave.params);
                let current = e.member_tree(&tree).unwrap();
                assert!(e.member_parent_leave(&current, child, &leave));
                for activity in [parent, child] {
                    let members = e.activities.members(activity).unwrap();
                    assert!(
                        members
                            .iter()
                            .any(|m| m.body == body && m.soul == soul && m.intent == join.intent)
                    );
                    assert!(members.iter().any(|m| m.body == partner
                        && m.soul == partner_soul
                        && m.intent == partner_join.intent));
                }
                assert_eq!(
                    current.node(current.handle(load).unwrap()).unwrap().place(),
                    load_before
                );
                let answer = PendingLeaveAnswer {
                    intent: leave.id,
                    body,
                    key: vec![1, 2, 3],
                    request: replica::intents::Intent {
                        actor: Actor::Soul(soul),
                        verb: n("activity:leave"),
                        target: Some(replica::intents::Target::Node(parent)),
                        parameters: BTreeMap::new(),
                        sequence: 42,
                        basis: Value::Array(vec![
                            Value::Bytes(vec![1; 16]),
                            ground.to_value(),
                            Value::Uint(1),
                            Value::Uint(0),
                        ]),
                        expiry: i64::MAX,
                        resources: Vec::new(),
                        fallbacks: Vec::new(),
                        replaces: None,
                        body: None,
                        reflex: false,
                    },
                };
                append_member_leave_answers(&mut e.out, |id| {
                    (id == leave.id).then(|| answer.clone())
                })
                .unwrap();
                flush(&mut e, &mut tree);
                assert_eq!(pending_member_leave_answers(&tree).unwrap(), vec![answer]);
                let parked = parked_leaves(&tree, child).unwrap();
                assert_eq!(parked.len(), 1);
                assert_eq!(leave_ids(&parked[0].0), leave_ids(&leave));
                assert!(e.member_leave_pending(&tree, leave.id));
                checked(&mut e, &mut tree, seated, crate::assembly::Step::Seated);
                let town = Town::new(
                    tree.frozen(),
                    ground,
                    Doors::new(header.clone(), e.rules.clone(), tree.next()),
                )
                .unwrap();
                finish_original_parent_leaves(
                    &mut e,
                    &mut tree,
                    &mut c,
                    &mut slots,
                    &town,
                    child,
                    load,
                    parent,
                    ground,
                    &[leave],
                    Some((partner, partner_join.intent)),
                    seated,
                );
                return;
            }
            checked(&mut e, &mut tree, seated, crate::assembly::Step::Seated);
            assert!(
                e.stances.contains(&child),
                "successful seating queues the real stance route"
            );
            assert_eq!(
                tree.node(tree.handle(load).unwrap()).unwrap().parent(),
                Some(plan)
            );
            assert_eq!(
                tree.node(tree.handle(child).unwrap()).unwrap().parent(),
                Some(load)
            );
            assert!(
                !c.carried(body),
                "no pre-existing body track supplies the positive case"
            );
            let mut town = Town::new(
                tree.frozen(),
                ground,
                Doors::new(header.clone(), e.rules.clone(), tree.next()),
            )
            .unwrap();
            e.tick(&tree, &mut c, &mut slots, &town, seated + 1);
            flush(&mut e, &mut tree);
            assert_eq!(e.stance_face.get(&body).map(|x| x.0), Some(child));
            assert!(
                c.carried(body),
                "the engine must install a nonempty stance walk"
            );
            let (_, destination, _) = e.stance_face[&body];
            let feet = c.body(body).unwrap().pose.position;
            assert!(
                way_is_ground(&c, &town, ground, body, feet, destination),
                "production stance uses its single-segment branch"
            );
            let original = sim::controller::Track {
                link: None,
                line: vec![destination],
                speed: crate::assembly::SET_IN_PACE,
                to: ground,
                arrive: None,
                hold: false,
            };
            assert_eq!(c.lands_at(body), Some((ground, destination)));
            let mut now = seated + 2;
            let replacement = match track_case {
                StanceTrack::Owned
                | StanceTrack::Restored
                | StanceTrack::Deferred
                | StanceTrack::InvalidGround => None,
                StanceTrack::Unregistered => {
                    // Let the real route finish normally; its facing record is retired
                    // by the production tick before another caller installs a track.
                    now += 10_000_000;
                    assert!(c.step(&town.surfaces, 10_000_000, now).refused.is_empty());
                    e.tick(&tree, &mut c, &mut slots, &town, now);
                    flush(&mut e, &mut tree);
                    assert!(!c.carried(body));
                    assert!(!e.stance_face.contains_key(&body));
                    let feet = c.body(body).unwrap().pose.position;
                    Some(sim::controller::Track {
                        line: vec![Vec3::new(feet.x + 200_000, feet.y, feet.z)],
                        ..original.clone()
                    })
                }
                StanceTrack::NewerDifferent => Some(sim::controller::Track {
                    line: vec![Vec3::new(feet.x + 200_000, feet.y, feet.z)],
                    ..original.clone()
                }),
                StanceTrack::NewerIdentical => Some(original.clone()),
            };
            if let Some(track) = &replacement {
                // This is deliberately a different caller/generation. Equality with
                // the former stance bytes must not confer activity ownership.
                c.carry_on(body, track.clone()).unwrap();
            }
            if matches!(track_case, StanceTrack::Restored) {
                for (b, _) in &bodies {
                    let drivers: Vec<_> = c.claims(*b).unwrap().running().keys().copied().collect();
                    for driver in drivers {
                        c.release(*b, driver).unwrap();
                    }
                }
                e.restore(&tree, &mut c, &mut slots).unwrap();
            }
            let body_before = c.body(body).unwrap().pose;
            let load_before = tree.node(tree.handle(load).unwrap()).unwrap().place();
            let leave = Act {
                id: mint.mint().unwrap(),
                soul,
                body,
                verb: Verb::Leave,
                target: Some(child),
                params: BTreeMap::new(),
            };
            if matches!(
                track_case,
                StanceTrack::Deferred | StanceTrack::InvalidGround
            ) {
                if matches!(track_case, StanceTrack::Deferred) {
                    e.carry_invalid.insert(child);
                    e.act(&tree, &mut c, &mut slots, &town, &leave, now)
                        .unwrap();
                    e.carry_invalid.remove(&child);
                    flush(&mut e, &mut tree);
                } else {
                    let surface = town.surfaces.remove(&ground).unwrap();
                    assert_eq!(
                        e.act(&tree, &mut c, &mut slots, &town, &leave, now)
                            .unwrap_err()
                            .name,
                        "no-surface"
                    );
                    town.surfaces.insert(ground, surface);
                }
                assert!(c.carried(body));
                assert_eq!(c.body(body).unwrap().pose, body_before);
                assert_eq!(e.activities.members(child).unwrap().len(), 2);
                assert_eq!(holds_on(&tree, child).unwrap().holds.len(), 2);
                if matches!(track_case, StanceTrack::Deferred) {
                    return;
                }
            }
            e.act(&tree, &mut c, &mut slots, &town, &leave, now + 1)
                .unwrap();
            flush(&mut e, &mut tree);
            assert!(
                !e.activities
                    .members(child)
                    .unwrap()
                    .iter()
                    .any(|m| m.body == body)
            );
            assert!(c.claims(body).unwrap().running().is_empty());
            assert_eq!(
                c.body(body).unwrap().pose,
                body_before,
                "leave preserves exact pose and support"
            );
            assert_eq!(
                tree.node(tree.handle(load).unwrap()).unwrap().place(),
                load_before
            );
            assert_eq!(e.activities.holder(partner), Some(child));
            let holds = holds_on(&tree, child).unwrap();
            assert_eq!(holds.phase, sim::activity::carry::grips::HELD);
            assert_eq!(holds.holds.len(), 1);
            assert_eq!(holds.holds[0].body, partner);
            let still_carried = c.carried(body);
            if let Some(track) = replacement {
                assert!(
                    still_carried,
                    "leave preserves the unrelated or newer track"
                );
                assert_eq!(
                    c.lands_at(body),
                    Some((ground, *track.line.last().unwrap()))
                );
                assert!(
                    c.step(&town.surfaces, 50_000, now + 50_001)
                        .refused
                        .is_empty()
                );
                assert_ne!(
                    c.body(body).unwrap().pose.position,
                    body_before.position,
                    "the preserved track continues moving on its next tick"
                );
            } else {
                let driver = c
                    .claim(
                        body,
                        &replica::bodies::SkillShape {
                            name: n("souls:walk"),
                            claims: vec![Want::All(Class::Locomotion)],
                            blocks: Vec::new(),
                            cancelled_by: Vec::new(),
                        },
                    )
                    .unwrap();
                c.set(
                    body,
                    driver,
                    InputPart::Velocity(Vec3::new(400_000, 0, 0), Mode::Surface),
                )
                .unwrap();
                assert!(
                    c.step(&town.surfaces, 50_000, now + 50_001)
                        .refused
                        .is_empty()
                );
                let next = c.body(body).unwrap().pose;
                eprintln!(
                    "owned stance after leave: carried={still_carried}, ordinary walk advanced={}",
                    next.position.x > body_before.position.x
                );
                assert!(
                    !still_carried,
                    "permitted leave cancels the exclusively engine-issued stance track"
                );
                assert!(
                    next.position.x > body_before.position.x,
                    "the departed holder moves under its new ordinary input on the first tick"
                );
                assert_eq!(next.frame, body_before.frame);
                assert_eq!(next.support, body_before.support);
            }
            return;
        }
        if finishing {
            super::raise::contact_tests::finishing_endpoint(
                &mut e, &mut tree, &c, child, load, body, partner,
            );
            return;
        }
        if lower {
            super::raise::contact_tests::explicit_lower(
                &mut e,
                &mut tree,
                &mut c,
                &town,
                child,
                load,
                ground,
                body,
                partner,
                soul,
                join.intent,
                mint.mint().unwrap(),
            );
            return;
        }
        if check_recovery {
            let child_fields = &tree.node(tree.handle(child).unwrap()).unwrap().fields();
            let parent_fields = &tree.node(tree.handle(parent).unwrap()).unwrap().fields();
            assert_eq!(
                child_fields.get(&158),
                Some(&parent.to_value()),
                "child provenance uses its reserved activity field"
            );
            assert_eq!(
                parent_fields.get(&159),
                Some(&Value::Uint(1)),
                "membership scope uses its reserved activity field"
            );
            assert!(
                !child_fields.contains_key(&152),
                "activity provenance must not look like held geometry"
            );
            assert!(
                !parent_fields.contains_key(&153),
                "activity scope must not look like a level end"
            );
            assert_eq!(
                e.member_recovery_word(&tree, child, body, 1_500),
                (1_500, Actor::Soul(soul), Cause::Intent(join.intent))
            );
            assert_eq!(
                e.member_recovery_word(&tree, parent, body, 1_500),
                (1_500, Actor::World, Cause::World),
                "ordinary recovery has no parent scope"
            );
        }
        let driver = *c.claims(body).unwrap().running().keys().next().unwrap();
        c.set(
            body,
            driver,
            InputPart::Velocity(Vec3::new(400_000, 0, 0), Mode::Surface),
        )
        .unwrap();
        assert_ne!(c.input(body).unwrap().velocity, Vec3::ZERO);
        e.member_waits
            .insert(parent, ("member.part-missing".into(), "waiting".into()));
        let original_target = if direct { child } else { parent };
        let leave = Act {
            id: mint.mint().unwrap(),
            soul,
            body,
            verb: Verb::Leave,
            target: Some(original_target),
            params: BTreeMap::new(),
        };
        e.act(&tree, &mut c, &mut Slots::new(), &town, &leave, 2_000)
            .unwrap();
        if standing && !carrying && !completion {
            // Model the real answers acceptance batch before exercising committed recovery.
            let answer = PendingLeaveAnswer {
                intent: leave.id,
                body,
                key: vec![1, 2, 3],
                request: replica::intents::Intent {
                    actor: Actor::Soul(soul),
                    verb: Name::new("activity:leave").unwrap(),
                    target: Some(replica::intents::Target::Node(original_target)),
                    parameters: BTreeMap::new(),
                    sequence: 42,
                    basis: Value::Array(vec![
                        Value::Bytes(vec![1; 16]),
                        ground.to_value(),
                        Value::Uint(1),
                        Value::Uint(0),
                    ]),
                    expiry: 1_000_000,
                    resources: Vec::new(),
                    fallbacks: Vec::new(),
                    replaces: None,
                    body: None,
                    reflex: false,
                },
            };
            append_member_leave_answers(&mut e.out, |_| Some(answer.clone())).unwrap();
        }
        if completion {
            assert_eq!(
                c.input(body).unwrap().velocity,
                Vec3::ZERO,
                "pending holder stops its stale walk"
            );
            let answer = PendingLeaveAnswer {
                intent: leave.id,
                body,
                key: vec![1, 2, 3],
                request: replica::intents::Intent {
                    actor: Actor::Soul(soul),
                    verb: Name::new("activity:leave").unwrap(),
                    target: Some(replica::intents::Target::Node(original_target)),
                    parameters: BTreeMap::new(),
                    sequence: 42,
                    basis: Value::Array(vec![
                        Value::Bytes(vec![1; 16]),
                        ground.to_value(),
                        Value::Uint(1),
                        Value::Uint(0),
                    ]),
                    expiry: 1_000_000,
                    resources: Vec::new(),
                    fallbacks: Vec::new(),
                    replaces: None,
                    body: None,
                    reflex: false,
                },
            };
            let before = e.out.clone();
            assert_eq!(
                append_member_leave_answers(&mut e.out, |_| None)
                    .unwrap_err()
                    .name,
                "member.leave-answer-context"
            );
            assert_eq!(
                e.out, before,
                "missing context cannot partially accept the leave"
            );
            let mut wrong = answer.clone();
            wrong.body = partner;
            assert!(append_member_leave_answers(&mut e.out, |_| Some(wrong.clone())).is_err());
            assert_eq!(e.out, before);
            let legacy = e.member_tree(&tree).unwrap();
            if matches!(case, LeaveCase::StandingContext) {
                e.held.clear();
                e.restore_member_leaves(&legacy);
                assert!(
                    !e.held.contains_key(&child),
                    "same-tick acceptance without captured context grants no restored authority"
                );
                for bad in [Value::Uint(99), {
                    let mut wrong = answer.clone();
                    wrong.body = partner;
                    wrong.value()
                }] {
                    let mut broken = legacy.frozen();
                    let mut effect = crate::carrier::entry(
                        &broken,
                        child,
                        vec![Change::Set {
                            node: child,
                            field: F_MEMBER_LEAVE_ANSWER,
                            to: bad,
                            by: None,
                        }],
                        2_001,
                        Cause::World,
                        Actor::World,
                    )
                    .unwrap();
                    effect.envelope.sequence = broken.next();
                    broken
                        .apply(
                            &header,
                            &Part::of_effects(header.hash().to_bytes(), vec![effect]).unwrap(),
                        )
                        .unwrap();
                    e.restore_member_leaves(&broken);
                    assert!(
                        !e.held.contains_key(&child),
                        "invalid persisted context cannot restore held authority"
                    );
                    assert_eq!(
                        e.member_recovery_word(&broken, child, body, 2_100),
                        (2_100, Actor::World, Cause::World)
                    );
                    e.member_builds(&broken, &mut c, &mut Slots::new(), &town, 2_100);
                    assert!(!e.raising.contains_key(&child));
                    assert!(e.asm.as_ref().unwrap().ready.is_empty());
                    assert_eq!(e.member_waits[&parent].0, "member.leave-answer-context");
                    e.out.clear();
                }
                // Restore a fully committed valid context; absence and malformed cases above granted nothing.
                let mut valid = legacy.frozen();
                let mut effect = crate::carrier::entry(
                    &valid,
                    child,
                    vec![Change::Set {
                        node: child,
                        field: F_MEMBER_LEAVE_ANSWER,
                        to: answer.value(),
                        by: None,
                    }],
                    2_001,
                    Cause::World,
                    Actor::World,
                )
                .unwrap();
                effect.envelope.sequence = valid.next();
                valid
                    .apply(
                        &header,
                        &Part::of_effects(header.hash().to_bytes(), vec![effect]).unwrap(),
                    )
                    .unwrap();
                e.restore_member_leaves(&valid);
                assert_eq!(e.held[&child][0].id, leave.id);
                assert_eq!(e.held[&child][0].target, Some(original_target));
                return;
            }
            assert!(
                pending_member_leave_answers(&legacy).unwrap().is_empty(),
                "legacy request is diagnosed without inventing receipt authority"
            );
            append_member_leave_answers(&mut e.out, |_| Some(answer.clone())).unwrap();
            flush(&mut e, &mut tree);
            assert_eq!(
                pending_member_leave_answers(&tree).unwrap(),
                vec![answer.clone()]
            );
            assert!(e.member_leave_pending(&tree, leave.id));
            e.member_builds(&tree, &mut c, &mut Slots::new(), &town, 2_050);
            flush(&mut e, &mut tree);
            assert_eq!(e.member_waits[&parent].0, "raise.crew-too-small");
            assert!(e.activities.holder(body).is_some());
            assert!(e.asm.as_ref().unwrap().ready.is_empty());
            assert!(!e.answered.contains(&leave.id));

            // Restart while waiting: the committed request, rather than an in-memory cursor, resumes the release.
            for (b, _) in &bodies {
                let drivers: Vec<_> = c.claims(*b).unwrap().running().keys().copied().collect();
                for driver in drivers {
                    c.release(*b, driver).unwrap();
                }
            }
            e.held.clear();
            e.restore(&tree, &mut c, &mut Slots::new()).unwrap();
            assert_eq!(pending_member_leave_answers(&tree).unwrap(), vec![answer]);
            assert_eq!(e.held[&child].len(), 1);
            assert_eq!(e.held[&child][0].id, leave.id);
            assert_eq!(e.held[&child][0].target, Some(parent));
            assert!(e.member_leave_pending(&tree, leave.id));
            e.member_builds(&tree, &mut c, &mut Slots::new(), &town, 2_100);
            flush(&mut e, &mut tree);
            assert_eq!(e.member_waits[&parent].0, "raise.crew-too-small");
            assert!(e.answered.is_empty());

            // A new current member joins the parent once; the runner must supply the working-crew join.
            let helper_join = Ask {
                soul: partner_soul,
                intent: mint.mint().unwrap(),
                at: 3_000,
            };
            e.activities.next = tree.next();
            e.activities
                .join(
                    &mut tree,
                    &mut mint,
                    &mut c,
                    helper_join,
                    partner,
                    parent,
                    &partner_role,
                    1,
                )
                .unwrap();
            e.activities.stream.clear();
            e.member_builds(&tree, &mut c, &mut Slots::new(), &town, 3_000);
            flush(&mut e, &mut tree);
            assert!(
                e.activities
                    .members(child)
                    .unwrap()
                    .iter()
                    .any(|m| m.body == partner && m.intent == helper_join.intent)
            );
            e.member_builds(&tree, &mut c, &mut Slots::new(), &town, 3_050);
            flush(&mut e, &mut tree);
            let (ready, refused) = e.assembled();
            assert!(refused.is_empty());
            assert_eq!(ready.len(), 1, "lower wait: {:?}", e.member_waits);
            let ready = &ready[0];
            assert_eq!(ready.step, crate::assembly::Step::Taken);
            assert_eq!(ready.answer_intent(), Some(leave.id));
            e.asm
                .as_ref()
                .unwrap()
                .structure()
                .check(&tree, &ready.effects)
                .unwrap();
            e.out.extend(ready.effects.clone());
            flush(&mut e, &mut tree);
            e.part_written(ready, true, 3_050, &tree);
            flush(&mut e, &mut tree);
            assert!(e.waits(leave.id));
            assert!(e.member_leave_pending(&tree, leave.id));
            assert!(!e.answered.contains(&leave.id));
            let mut samples = 0;
            for now in (53_050..=30_003_050).step_by(50_000) {
                c.step(&town.surfaces, 50_000, now);
                let mut sampled = tree.frozen();
                e.raise_tick(&mut sampled, &mut c, &town, now);
                e.collect(None);
                e.asm
                    .as_ref()
                    .unwrap()
                    .structure()
                    .check(&tree, &e.out)
                    .unwrap();
                assert!(
                    e.out
                        .iter()
                        .all(|effect| effect.envelope.cause == Cause::Intent(leave.id))
                );
                flush(&mut e, &mut tree);
                if e.raising.contains_key(&child) {
                    samples += 1;
                    let contacts = holds_on(&tree, child).unwrap();
                    assert_eq!(contacts.phase, super::raise::LOWER);
                    assert_eq!(contacts.holds.len(), 2);
                    assert!(contacts.holds.iter().all(|h| c.body(h.body).is_some()));
                    let pose = sim::ground::scene::xform_to(
                        &tree,
                        tree.handle(load).unwrap(),
                        tree.handle(ground).unwrap(),
                    )
                    .unwrap();
                    let carriers: Vec<_> = contacts
                        .holds
                        .iter()
                        .map(|h| crate::assembly::Carrier {
                            body: h.body,
                            feet: c.body(h.body).unwrap().pose.position,
                            reach: Slots::new().reach_of(h.body),
                            grip: h.at,
                            hands: Some(h.hands),
                        })
                        .collect();
                    crate::assembly::out_of_reach(&carriers, (pose.pos, pose.rot)).unwrap();
                    assert_eq!(
                        tree.node(tree.handle(load).unwrap()).unwrap().parent(),
                        Some(child)
                    );
                    assert!(e.activities.holder(body).is_some());
                    assert!(!e.answered.contains(&leave.id));
                } else {
                    break;
                }
            }
            assert!(
                samples > 20,
                "continuous lowering, not one final-pose batch"
            );
            assert!(!e.raising.contains_key(&child));
            assert_eq!(
                holds_on(&tree, child).unwrap().phase,
                sim::activity::carry::grips::RELEASED
            );
            let placed = tree.node(tree.handle(load).unwrap()).unwrap();
            assert_eq!(placed.parent(), Some(ground));
            assert_eq!(placed.slot(), None);
            e.member_builds(&tree, &mut c, &mut Slots::new(), &town, 30_053_050);
            flush(&mut e, &mut tree);
            assert!(e.activities.holder(body).is_none());
            assert!(c.claims(body).unwrap().running().is_empty());
            assert_eq!(
                e.answered
                    .iter()
                    .filter(|answer| **answer == leave.id)
                    .count(),
                1
            );
            assert!(!e.rerun.iter().any(|act| act.id == leave.id));
            assert!(!e.member_leave_pending(&tree, leave.id));
            assert!(pending_member_leave_answers(&tree).unwrap().is_empty());
            if let Some(node) = tree.handle(child).and_then(|h| tree.node(h)) {
                assert_eq!(
                    node.fields().get(&F_MEMBER_LEAVE_ANSWER),
                    Some(&Value::Array(Vec::new()))
                );
            }
            e.member_builds(&tree, &mut c, &mut Slots::new(), &town, 30_103_050);
            assert_eq!(
                e.answered
                    .iter()
                    .filter(|answer| **answer == leave.id)
                    .count(),
                1
            );
            return;
        }
        if standing && !carrying {
            assert_eq!(
                c.input(body).unwrap().velocity,
                Vec3::ZERO,
                "pending holder stops its stale walk"
            );
            // The last holder remains physically present until a continuous, admitted lowering completes.
            // An instantaneous Step::Laid batch is not a lowering interval.
            assert!(e.activities.holder(body).is_some());
            assert!(
                e.held
                    .get(&child)
                    .is_some_and(|acts| acts.iter().any(|a| a.id == leave.id))
            );
            assert!(e.asm.as_ref().unwrap().ready.is_empty());
            let current = e.member_tree(&tree).unwrap();
            assert_eq!(pending_member_leave(&current, child).unwrap().id, leave.id);
            assert_eq!(
                pending_member_leave(&current, child).unwrap().target,
                Some(original_target)
            );
            e.member_builds(&tree, &mut c, &mut Slots::new(), &town, 2_050);
            assert_eq!(e.member_waits.get(&parent).unwrap().0, "raise.no-foot");
            assert!(!e.raising.contains_key(&child));
            assert_eq!(c.body(body).unwrap().pose.position, at);
            e.asm
                .as_ref()
                .unwrap()
                .structure()
                .check(&tree, &e.out)
                .unwrap();
            // Restart from committed effects, discard transient held acts, and restore ordinary activity claims.
            let current = e.member_tree(&tree).unwrap();
            for (b, _) in &bodies {
                let drivers: Vec<_> = c.claims(*b).unwrap().running().keys().copied().collect();
                for driver in drivers {
                    c.release(*b, driver).unwrap();
                }
            }
            e.out.clear();
            e.held.clear();
            e.restore(&current, &mut c, &mut Slots::new()).unwrap();
            let pending = &e.held[&child];
            assert_eq!(pending.len(), 1);
            assert_eq!(
                (
                    pending[0].id,
                    pending[0].soul,
                    pending[0].body,
                    pending[0].target
                ),
                (leave.id, soul, body, Some(original_target))
            );
            assert!(e.activities.holder(body).is_some());
            assert_eq!(
                e.member_recovery_word(&current, child, body, 2_100),
                (2_100, Actor::Soul(soul), Cause::Intent(leave.id))
            );
            return;
        }
        assert!(
            e.activities.holder(body).is_none(),
            "last parent leave must release child locomotion"
        );
        assert!(c.claims(body).unwrap().running().is_empty());
        if standing {
            e.asm
                .as_ref()
                .unwrap()
                .structure()
                .check(&tree, &e.out)
                .unwrap();
        }
        assert_eq!(c.input(body).unwrap().velocity, Vec3::ZERO);
        assert_eq!(c.body(body).unwrap().pose.position, at);
        if check_recovery {
            assert_eq!(
                e.member_recovery_word(&tree, child, body, 2_000),
                (2_000, Actor::World, Cause::World),
                "a revoked join never authorizes recovery"
            );
        }
        let leave_effects = e.out.len();
        e.member_builds(&tree, &mut c, &mut Slots::new(), &town, 2_000);
        assert_eq!(e.member_waits.contains_key(&parent), carrying && !standing);
        if standing && carrying {
            assert_eq!(e.activities.members(child).unwrap().len(), 1);
            assert_eq!(e.activities.members(child).unwrap()[0].body, partner);
            assert!(e.activities.holder(partner).is_some());
            let current = e.member_tree(&tree).unwrap();
            let node = current.node(current.handle(load).unwrap()).unwrap();
            assert_eq!(node.parent(), Some(plan));
            assert_eq!(node.slot(), Some(1));
        }
        if carrying && !standing {
            let mut current = e.member_tree(&tree).unwrap();
            assert_eq!(
                current
                    .node(current.handle(load).unwrap())
                    .unwrap()
                    .parent(),
                Some(child)
            );
            let mut carry = e
                .carries
                .remove(&child)
                .expect("load stays on its lowering track");
            assert!(carry.lowering());
            carry
                .lower(&mut current, 20_000_000, || Ok(mint.mint().unwrap()))
                .unwrap();
            let load_node = current.node(current.handle(load).unwrap()).unwrap();
            assert_eq!(load_node.parent(), Some(ground));
            assert_eq!(load_node.slot(), None);
        }
        assert!(
            e.out[..leave_effects]
                .iter()
                .all(|effect| effect.envelope.cause == Cause::Intent(leave.id)
                    && effect.envelope.actor == Actor::Soul(soul))
        );
        if standing && carrying {
            assert!(
                e.out[leave_effects..]
                    .iter()
                    .all(
                        |effect| effect.envelope.cause == Cause::Intent(partner_join.intent)
                            && effect.envelope.actor == Actor::Soul(partner_soul)
                    )
            );
        }
    }
}

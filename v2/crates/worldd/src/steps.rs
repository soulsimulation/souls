//! Steps authorized by a current activity membership. The next step is read from the world and its entry;
//! a member's join remains the cause of each world-authored move until that member leaves.
use super::*;

impl Engine {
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

    /// The place walk `key` (activity, body) started, published as that member's step (`souls:member-step`) with
    /// its join as the cause: published only once the walk is under way.
    fn member_walk_said(
        &mut self,
        live: &Tree,
        (activity, body): (Id, Id),
        (soul, join): (Id, Id),
        (node, point): (Id, Vec3),
        now: Micros,
    ) -> R<()> {
        let mut tree = self.member_tree(live)?;
        self.activities.next = tree.next();
        self.activities.member_step(
            &mut tree,
            Ask {
                soul,
                intent: join,
                at: now,
            },
            activity,
            body,
            "souls:walk",
            node,
            Some(point),
        )?;
        self.collect(None);
        Ok(())
    }

    /// The activities whose entry gives their members their places and moves (`member_steps` is `moves`).
    pub(crate) fn member_activities(&self) -> BTreeSet<Id> {
        self.activities
            .memberships()
            .filter(|(_, kind, _)| self.member_mode(kind) == Some("moves"))
            .map(|(id, _, _)| id)
            .collect()
    }

    /// The joins of the members of [`Engine::member_activities`] among `places` ([`Engine::pending_places`]), by
    /// (activity, body): each such member walks to its place under its own join (`Bodies::take_places_by`), as every
    /// member walks to its place: the same arrival, the same bounded walks again, the same members left off theirs.
    pub(crate) fn member_joins(
        &self,
        places: &[(Id, Id, Id, Id, Vec3, replica::pose::Quat)],
    ) -> BTreeMap<(Id, Id), Id> {
        let owned = self.member_activities();
        if owned.is_empty() {
            return BTreeMap::new();
        }
        places
            .iter()
            .filter(|p| owned.contains(&p.0))
            .filter_map(|&(activity, body, ..)| {
                let m = self.activities.members(activity)?;
                Some(((activity, body), m.iter().find(|m| m.body == body)?.intent))
            })
            .collect()
    }

    /// Each place walk of such a member that `walked` names as just started, published as its step.
    pub(crate) fn member_steps_said(
        &mut self,
        live: &Tree,
        places: &[(Id, Id, Id, Id, Vec3, replica::pose::Quat)],
        walked: &[(Id, Id)],
        joins: &BTreeMap<(Id, Id), Id>,
        now: Micros,
    ) {
        for &(activity, body, soul, node, point, _) in places {
            let key = (activity, body);
            let Some(&join) = joins.get(&key).filter(|_| walked.contains(&key)) else {
                continue;
            };
            if let Err(r) = self.member_walk_said(live, key, (soul, join), (node, point), now) {
                eprintln!("worldd: a member's step was not written: {r}");
            }
        }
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

    /// An activity whose members are given their moves starts once its joins fill it: existing admission decides
    /// whether the listed roles and their resources are ready, as for a start a member asks.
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

use replica::activity::Member;
use replica::pose::Quat;

type Place = (Id, Id, Id, Id, Vec3, Quat);

/// Retain a refusal for as long as it applies. Once the place walker gives up, the same join cannot
/// launch another round of retries to that same place on the next tick.
#[derive(PartialEq, Eq)]
pub(super) enum BuildWait {
    Refused(Refusal),
    Off { join: Id, node: Id, at: Vec3 },
}

impl Engine {
    pub(crate) fn join_current(&self, a: Id, body: Id, id: Id) -> bool {
        self.activities
            .members(a)
            .is_some_and(|ms| ms.iter().any(|m| m.body == body && m.intent == id))
    }

    /// The plan is the actual parent. An activity of the same kind on open ground is an ordinary crew.
    fn build_parent(&self, tree: &Tree, activity: Id) -> Option<Id> {
        let plan = tree.node(tree.handle(activity)?)?.parent()?;
        let parent = tree.node(tree.handle(plan)?)?;
        self.asm
            .as_ref()?
            .structure()
            .is_assembly(parent.kind().as_str())
            .then_some(plan)
    }

    /// Start the parent under the opening member's join and append only the places that still need a walk.
    /// A regular start owns its roles and never becomes a membership scope.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn member_builds(
        &mut self,
        live: &Tree,
        b: &mut crate::bodies::Bodies,
        now: Micros,
        todo: &mut Vec<Place>,
        joins: &mut BTreeMap<(Id, Id), Id>,
        busy: impl Fn(Id, Id) -> bool,
        walking: &BTreeSet<(Id, Id)>,
    ) {
        let candidates: Vec<_> = self
            .activities
            .memberships()
            .filter(|(_, kind, m)| !m.is_empty() && self.member_mode(kind) == Some("assembly"))
            .map(|(a, k, m)| (a, k.clone(), m.to_vec()))
            .collect();
        self.build_waits
            .retain(|a, _| candidates.iter().any(|(id, _, _)| id == a));
        if candidates.is_empty() {
            return;
        }
        let Ok(mut tree) = self.member_tree(live) else {
            return;
        };
        let mut assigned = BTreeSet::new();
        for (activity, kind, members) in candidates {
            let Some(plan) = self.build_parent(&tree, activity) else {
                continue;
            };
            if !self.activities.started(activity) {
                let first = &members[0];
                self.activities.next = tree.next();
                let ask = Ask {
                    soul: first.soul,
                    intent: first.intent,
                    at: now,
                };
                if self
                    .activities
                    .start_members(&mut tree, &mut b.runner.controller, ask, activity)
                    .is_err()
                {
                    continue;
                }
                self.collect(None);
            }
            if tree
                .handle(activity)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.fields().get(&sim::activity::F_MEMBER_SCOPE))
                != Some(&Value::Uint(1))
            {
                continue;
            }

            let c = &b.runner.controller;
            let free: Vec<_> = members
                .iter()
                .filter(|m| {
                    self.activities.holder(m.body).is_none()
                        && !c.carried(m.body)
                        && c.body(m.body).is_some_and(|b| b.pose.frame.slot.is_none())
                        && !b.asking(m.body)
                        && b.moving(m.body).is_none_or(|id| id == m.intent)
                        && !assigned.contains(&m.body)
                        && !busy(activity, m.body)
                        && !todo.iter().any(|t| t.1 == m.body)
                })
                .collect();
            let places = match self.build_stations(&tree, c, plan, &kind, &free) {
                Ok(v) => v,
                Err(r) => {
                    self.build_wait(&mut tree, activity, Some(BuildWait::Refused(r)), now);
                    continue;
                }
            };
            // A member at its station is still working for this scope, even without a pending walk.
            assigned.extend(free.iter().take(places.len()).map(|m| m.body));
            if let Some(BuildWait::Off { join, node, at }) = self.build_waits.get(&activity)
                && free
                    .iter()
                    .zip(&places)
                    .any(|(m, (n, p, _))| m.intent == *join && n == node && p == at)
            {
                continue;
            }
            self.build_wait(&mut tree, activity, None, now);
            for (m, (node, point, facing)) in free.iter().zip(places) {
                let key = (activity, m.body);
                if !walking.contains(&key)
                    && c.body(m.body)
                        .is_some_and(|b| apart(b.pose.position, point) <= crate::bodies::ON_PLACE)
                {
                    continue;
                }
                todo.push((activity, m.body, m.soul, node, point, facing));
                joins.insert(key, m.intent);
            }
        }
    }

    /// The ordinary placement pass advances roles. A build only learns that a walk ended off its place.
    pub(crate) fn build_places_taken(
        &mut self,
        live: &Tree,
        places: &[Place],
        joins: &BTreeMap<(Id, Id), Id>,
        taken: &mut crate::bodies::Taken,
        now: Micros,
    ) {
        if places.is_empty() {
            return;
        }
        let owns = |&(a, b): &(Id, Id)| places.iter().find(|p| p.0 == a && p.1 == b);
        taken.placed.retain(|key| owns(key).is_none());
        taken.off.retain(|key| {
            let Some(&(_, _, _, node, at, _)) = owns(key) else {
                return true;
            };
            if let Ok(mut tree) = self.member_tree(live) {
                self.build_wait(
                    &mut tree,
                    key.0,
                    Some(BuildWait::Off {
                        join: joins[key],
                        node,
                        at,
                    }),
                    now,
                );
            }
            false
        });
    }

    fn build_wait(&mut self, tree: &mut Tree, activity: Id, next: Option<BuildWait>, now: Micros) {
        if self.build_waits.get(&activity) == next.as_ref() {
            return;
        }
        let reason = match &next {
            Some(BuildWait::Refused(r)) => r.clone(),
            Some(BuildWait::Off { .. }) => refusal(
                "member.place-unreachable",
                "a member could not reach the working place",
            ),
            None => refusal("", ""),
        };
        self.activities.next = tree.next();
        if self
            .activities
            .member_wait(tree, activity, now, &reason)
            .is_ok()
        {
            if let Some(wait) = next {
                self.build_waits.insert(activity, wait);
            } else {
                self.build_waits.remove(&activity);
            }
            self.collect(None);
        }
    }

    /// Pick stock for the first ready place that can be served. Within that place prefer the nearest
    /// loose admitted part on the members' ground. Re-read the plan and the stock on every pass.
    fn build_stations(
        &self,
        tree: &Tree,
        c: &Controller,
        plan: Id,
        kind: &Name,
        free: &[&Member],
    ) -> R<Vec<(Id, Vec3, Quat)>> {
        let missing = || refusal("member.crew-missing", "waiting for the required members");
        let roles = &self
            .kinds
            .iter()
            .find(|k| &k.name == kind)
            .ok_or_else(missing)?
            .roles;
        if roles
            .iter()
            .any(|r| free.iter().filter(|m| m.role == r.name).count() < r.least)
        {
            return Err(missing());
        }
        let (ground, origin) = stands(c, free.first().ok_or_else(missing)?.body)?;
        let Some(gh) = tree.handle(ground) else {
            return Err(missing());
        };
        let Some(parent) = tree.handle(plan).and_then(|h| tree.node(h)) else {
            return Err(missing());
        };
        if parent.parent() != Some(ground) {
            return Err(refusal(
                "member.ground",
                "members and plan need the same ground",
            ));
        }
        let asm = self
            .asm
            .as_ref()
            .ok_or_else(|| refusal("seating-off", "no part rule"))?;
        let ready = asm.structure().waits(tree, plan).unwrap_or_default();
        let mut waiting = None;
        for (&slot, needs) in &ready {
            if !needs.is_empty() {
                continue;
            }
            let allowed = self
                .rules
                .kinds
                .get(parent.kind().as_str())
                .and_then(|k| k.slots.get(&slot))
                .ok_or_else(|| refusal("slot.unknown", slot.to_string()))?;
            let stock = tree
                .children(gh)
                .unwrap_or(&[])
                .iter()
                .filter_map(|h| {
                    let n = tree.node(*h)?;
                    let k = plain(n.kind().as_str());
                    if n.slot().is_some() || !allowed.contains(k) {
                        return None;
                    }
                    let load = self.loads.get(k)?;
                    let pos = n.place()?.position;
                    let distance = (i128::from(origin.x) - i128::from(pos.x))
                        .unsigned_abs()
                        .pow(2)
                        .saturating_add(
                            (i128::from(origin.z) - i128::from(pos.z))
                                .unsigned_abs()
                                .pow(2),
                        );
                    Some((distance, n.id(), *h, load))
                })
                .min_by_key(|(d, id, _, _)| (*d, *id));
            let Some((_, part, h, load)) = stock else {
                waiting
                    .get_or_insert_with(|| refusal("member.part-missing", format!("place {slot}")));
                continue;
            };
            let Some(hands) = free.get(..load.crew as usize) else {
                waiting.get_or_insert_with(missing);
                continue;
            };
            asm.goal_admits(tree, &self.rules, plan, slot, Some(part))?;
            let n = tree
                .node(h)
                .ok_or_else(|| refusal("part-nowhere", show(part)))?;
            let pose = n
                .place()
                .ok_or_else(|| refusal("part-nowhere", show(part)))?;
            let k = plain(n.kind().as_str());
            let grips = self.grips.get(k).map_or(&[][..], Vec::as_slice);
            let bodies: Vec<_> = hands.iter().map(|m| m.body).collect();
            let center = pose
                .orientation
                .rotate(load.middle)
                .and_then(|v| pose.position.plus(v))
                .map_err(|_| invalid_station())?;
            let stations = stations(
                load,
                grips,
                pose.position,
                pose.orientation,
                &self.entries,
                n.kind(),
                &bodies,
            )?;
            return hands
                .iter()
                .zip(stations)
                .map(|(m, point)| {
                    let (floor, feet) = stands(c, m.body)?;
                    if floor != ground {
                        return Err(missing());
                    }
                    check_delta(feet, point)?;
                    check_delta(center, point)?;
                    let face =
                        sim::activity::carry::yaw_toward([center.x - point.x, center.z - point.z])?;
                    Ok((ground, point, face))
                })
                .collect();
        }
        match waiting {
            Some(r) => Err(r),
            None => match ready.first_key_value() {
                Some((slot, needs)) => Err(refusal(
                    "member.support-missing",
                    format!("place {slot} waits for {needs:?}"),
                )),
                None => Ok(Vec::new()),
            },
        }
    }
}

fn invalid_station() -> Refusal {
    refusal(
        "member.stance-invalid",
        "a working place or its displacement is not representable",
    )
}

fn check_delta(from: Vec3, to: Vec3) -> R<()> {
    // Map cells are signed 32-bit indices. Leave room for the entire spot search and mm rounding.
    let limit = i64::from(i32::MAX) * sim::ground::SQUARE * 1000
        - sim::spots::PITCH * sim::spots::RINGS
        - 500;
    if [to.x, to.z].iter().any(|v| v.unsigned_abs() > limit as u64) {
        return Err(invalid_station());
    }
    let x = from.x.checked_sub(to.x).ok_or_else(invalid_station)?;
    let z = from.z.checked_sub(to.z).ok_or_else(invalid_station)?;
    i128::from(x)
        .pow(2)
        .checked_add(i128::from(z).pow(2))
        .ok_or_else(invalid_station)?;
    Ok(())
}

fn station_distance(entry: Option<&Json>, field: &str) -> R<Option<i64>> {
    let Some(f) = entry
        .and_then(|e| e.get("state"))
        .and_then(|s| s.get(field))
    else {
        return Ok(None);
    };
    let bad = || {
        refusal(
            "member.stance-invalid",
            format!("{field} needs a representable integer default in mm"),
        )
    };
    if f.get("type").and_then(Json::str) != Some("int")
        || f.get("unit").and_then(Json::str) != Some("mm")
    {
        return Err(bad());
    }
    let Some(Json::Int(n)) = f.get("default") else {
        return Err(bad());
    };
    let d = i64::try_from(*n)
        .ok()
        .and_then(|n| n.checked_mul(1000))
        .ok_or_else(bad)?;
    if field == "member_stand_mm" && d <= 0 {
        return Err(refusal(
            "member.stance-invalid",
            "member_stand_mm must be positive",
        ));
    }
    Ok(Some(d))
}

/// End stations follow the lying load's own axis. Standing carriers approach the existing grips.
fn stations(
    load: &Load,
    grips: &[Grip],
    origin: Vec3,
    turn: Quat,
    entries: &Json,
    kind: &Name,
    bodies: &[Id],
) -> R<Vec<Vec3>> {
    if bodies.len() < 2 || bodies.len() > load.most() {
        return Err(refusal("crew.size", "the load needs a grip per carrier"));
    }
    let entry = entries.get(plain(kind.as_str()));
    let span = station_distance(entry, "member_stand_mm")?;
    let across = station_distance(entry, "member_across_mm")?.unwrap_or(0);
    let world = |p| {
        turn.rotate(p)
            .and_then(|v| origin.plus(v))
            .map_err(|_| invalid_station())
    };
    let sides: Vec<_> = bodies[2..]
        .iter()
        .copied()
        .zip(load.side_places())
        .collect();
    if let Some(axis) = load.lies_along(turn)? {
        let center = world(load.middle)?;
        let [back, front] = span.map_or_else(|| load.places(), |n| [-n, n]);
        return [[front, across], [back, -across]]
            .into_iter()
            .chain(sides.iter().map(|(_, p)| *p))
            .map(|[along, cross]| {
                let a = Load::stand_at([0, 0], axis, [along, 0]);
                let b = Load::stand_at([0, 0], axis, [0, cross]);
                Vec3::new(a[0], 0, a[1])
                    .plus(Vec3::new(b[0], 0, b[1]))
                    .and_then(|d| d.plus(Vec3::new(center.x, 0, center.z)))
                    .map_err(|_| invalid_station())
            })
            .collect();
    }
    let holds = grips::assign(
        grips,
        load,
        (Vec3::ZERO, Quat::IDENTITY),
        bodies[0],
        bodies[1],
        &sides,
    )?;
    let missing = || refusal("member.grip-missing", "the part has no hold for a carrier");
    let ends = grips::standing(holds.get(..2).ok_or_else(missing)?, load.half);
    bodies
        .iter()
        .enumerate()
        .map(|(i, body)| {
            if i < 2 {
                return world(grips::stance(&ends[i]).0);
            }
            let p = holds
                .iter()
                .find(|h| h.body == *body)
                .ok_or_else(missing)?
                .middle();
            let off = sides[i - 2].1[1].signum() * sim::activity::carry::SIDE_REACH;
            world(Vec3::new(p.x, 0, p.z + off))
        })
        .collect()
}

#[cfg(test)]
mod station_tests {
    use super::*;
    use replica::rules::json::parse;

    #[test]
    fn lying_end_stations_use_the_part_fields_from_the_served_catalogue() {
        let bytes = include_str!("../../../../content/kinds/construction/deck_beam.json");
        let entry = parse(bytes).unwrap();
        let k = entry.get("kind").and_then(Json::str).unwrap().to_owned();
        let text = replica::kinds::entry::entry_to_kind(bytes).unwrap();
        let mut kinds = replica::kinds::Kinds::default();
        let names = kinds.load(&[(&k, &text)]);
        let full = &names[0];
        let entries = Json::Obj(vec![(k.clone(), entry)]);
        let stated = Stated::read(&entries);
        let bodies = [1, 2].map(|n| Id::new(Scope([7; 16]), n).unwrap());
        let positions = |origin| {
            stations(
                &stated.loads[&k],
                &stated.grips[&k],
                origin,
                Quat::IDENTITY,
                &entries,
                full,
                &bodies,
            )
        };
        let points = positions(Vec3::ZERO).unwrap();
        assert_eq!(
            points,
            [
                Vec3::new(-450_000, 0, 850_000),
                Vec3::new(450_000, 0, -850_000)
            ]
        );
        assert_eq!(
            positions(Vec3::new(0, 0, i64::MAX)).unwrap_err().name,
            "member.stance-invalid"
        );
    }

    #[test]
    fn absent_defaults_and_invalid_stations_are_distinct() {
        for key in ["member_stand_mm", "member_across_mm"] {
            assert_eq!(station_distance(None, key), Ok(None));
            let distance = |field: &str| {
                let entry = Json::object([("state", Json::object([(key, parse(field).unwrap())]))]);
                station_distance(Some(&entry), key)
            };
            for bad in [
                r#"{"type":"int","unit":"mm"}"#,
                r#"{"type":"int","unit":"cm","default":5}"#,
                r#"{"type":"bool","unit":"mm","default":5}"#,
                r#"{"type":"int","unit":"mm","default":"5"}"#,
                r#"{"type":"int","unit":"mm","default":9223372036854776}"#,
            ] {
                let r = distance(bad).unwrap_err();
                assert_eq!(r.name, "member.stance-invalid");
                assert!(r.detail.contains(key));
            }
            let negative = distance(r#"{"type":"int","unit":"mm","default":-5}"#);
            if key == "member_stand_mm" {
                assert!(negative.is_err());
                assert!(distance(r#"{"type":"int","unit":"mm","default":0}"#).is_err());
            } else {
                assert_eq!(negative, Ok(Some(-5000)));
            }
        }
        assert!(check_delta(Vec3::new(i64::MIN, 0, i64::MIN), Vec3::ZERO).is_err());
        assert!(check_delta(Vec3::ZERO, Vec3::new(i64::MIN, 0, 0)).is_err());
    }

    #[test]
    fn station_grid_rejects_wrapping_cells_and_extreme_search_rings() {
        for mm in [34_359_738_368_000_i64, 9_223_372_036_854_775] {
            for sign in [1, -1] {
                let n = sign * 1000 * mm;
                for target in [Vec3::new(n, 0, 0), Vec3::new(0, 0, n)] {
                    assert_eq!(
                        check_delta(Vec3::new(sign * 1_000_000, 0, sign * 1_000_000), target)
                            .unwrap_err()
                            .name,
                        "member.stance-invalid"
                    );
                }
            }
        }
    }
}

/// The leaves kept waiting for a safe moment (the fifth order: a leave is always accepted, and while what its member
/// holds still needs it, it waits for the next safe checkpoint), on the activity's node: `[1, [[[intent, Soul, body,
/// activity], answer], ...]]`, ordered by intent, each answer the accepted request's identity ([`PendingLeaveAnswer`]).
/// The engine writes a new one with an empty answer; its commit fills it ([`append_member_leave_answers`]). So the
/// leave outlives a restart, and its request is answered once.
pub const F_PARKED_LEAVES: u64 = 157;

/// What answers an accepted leave across a restart: its intent, its body, its actor's key and its request.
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
        "a pending leave lacks its matching accepted answer context",
    )
}

/// Whether `answer` is the accepted request of the leave `ids` names: the same intent, body and activity, a leave, and
/// asked by the actor its act was made for (a Soul's own; a creator driving the body, whose act names the body as its
/// Soul).
fn leave_answer_matches(answer: &PendingLeaveAnswer, ids: &[Value]) -> bool {
    let [intent, soul, body, target] = ids else {
        return false;
    };
    let id = |v: &Value| read_id(v).ok();
    let actor = match answer.request.actor {
        Actor::Soul(s) => id(soul) == Some(s),
        _ => id(soul).is_some() && id(soul) == id(body),
    };
    id(intent) == Some(answer.intent)
        && id(body) == Some(answer.body)
        && actor
        && id(target)
            .is_some_and(|t| answer.request.target == Some(replica::intents::Target::Node(t)))
        && answer.request.verb.as_str() == "activity:leave"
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
        act.target.unwrap_or(act.body).to_value(),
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
    let rows = records
        .iter()
        .map(|(act, answer)| Value::Array(vec![Value::Array(leave_ids(act)), answer.clone()]))
        .collect();
    Value::Array(vec![Value::Uint(1), Value::Array(rows)])
}

/// The rows of [`F_PARKED_LEAVES`], their answers unchecked: only the commit fills an empty one.
fn read_parked_shape(value: &Value) -> R<Vec<(Act, Value)>> {
    let Value::Array(top) = value else {
        return Err(leave_answer_refusal());
    };
    let [Value::Uint(1), Value::Array(records)] = top.as_slice() else {
        return Err(leave_answer_refusal());
    };
    let mut out: Vec<(Act, Value)> = Vec::new();
    for record in records {
        let Value::Array(pair) = record else {
            return Err(leave_answer_refusal());
        };
        let [Value::Array(ids), answer] = pair.as_slice() else {
            return Err(leave_answer_refusal());
        };
        let act = leave_from_ids(ids)?;
        if out.last().is_some_and(|(last, _)| last.id >= act.id) {
            return Err(leave_answer_refusal());
        }
        out.push((act, answer.clone()));
    }
    Ok(out)
}

/// The rows of [`F_PARKED_LEAVES`], each answer checked against its leave: a restart trusts nothing else.
fn read_parked(value: &Value) -> R<Vec<(Act, PendingLeaveAnswer)>> {
    read_parked_shape(value)?
        .into_iter()
        .map(|(act, context)| {
            let answer = PendingLeaveAnswer::read(&context)?;
            if !leave_answer_matches(&answer, &leave_ids(&act)) {
                return Err(leave_answer_refusal());
            }
            Ok((act, answer))
        })
        .collect()
}

/// The leaves kept waiting on `activity`'s node, in intent order.
pub(super) fn parked_leaves(tree: &Tree, activity: Id) -> R<Vec<Act>> {
    let Some(value) = tree
        .handle(activity)
        .and_then(|h| tree.node(h))
        .and_then(|n| n.fields().get(&F_PARKED_LEAVES))
    else {
        return Ok(Vec::new());
    };
    Ok(read_parked(value)?
        .into_iter()
        .map(|(act, _)| act)
        .collect())
}

/// Fills each new leave's answer in `effects` from `lookup` (the open request of that intent), as part of the same
/// commit that keeps it: a whole batch is checked before any of it changes.
pub fn append_member_leave_answers(
    effects: &mut [Effect],
    mut lookup: impl FnMut(Id) -> Option<PendingLeaveAnswer>,
) -> R<()> {
    let mut filled = Vec::new();
    for (index, effect) in effects.iter().enumerate() {
        let replica::effects::Body::Changes(changes) = &effect.body else {
            continue;
        };
        for (at, change) in changes.iter().enumerate() {
            let replica::effects::Change::Set {
                field: F_PARKED_LEAVES,
                to,
                ..
            } = &change.change
            else {
                continue;
            };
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
            filled.push((index, at, parked_value(&records)));
        }
    }
    for (index, at, value) in filled {
        if let replica::effects::Body::Changes(changes) = &mut effects[index].body
            && let replica::effects::Change::Set { to, .. } = &mut changes[at].change
        {
            *to = value;
        }
    }
    Ok(())
}

/// The answers of every leave kept waiting in `tree` (a restart's), each checked against its leave. A row that does
/// not read is named and set aside: its activity keeps what it holds, and the world starts.
pub fn pending_member_leave_answers(tree: &Tree) -> Vec<PendingLeaveAnswer> {
    let mut answers = Vec::new();
    let mut todo = vec![tree.root()];
    while let Some(handle) = todo.pop() {
        if let Some(children) = tree.children(handle) {
            todo.extend_from_slice(children);
        }
        let Some(value) = tree
            .node(handle)
            .and_then(|n| n.fields().get(&F_PARKED_LEAVES))
        else {
            continue;
        };
        match read_parked(value) {
            Ok(found) => answers.extend(found.into_iter().map(|(_, answer)| answer)),
            Err(error) => eprintln!("worldd: {}: {}", error.name, error.detail),
        }
    }
    answers
}

impl Engine {
    /// Keeps member `a`'s leave of `activity` waiting for its safe moment: written on the activity's node under the
    /// leave's own cause (once), and held until what it waits for ends ([`Engine::hold`]). Only the row's own entries
    /// go out with it; refused, nothing of it is kept.
    pub(super) fn keep_parked_leave(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        a: &Act,
        now: Micros,
    ) -> R<()> {
        let mut records = match tree
            .handle(activity)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.fields().get(&F_PARKED_LEAVES))
        {
            Some(value) => read_parked_shape(value)?,
            None => Vec::new(),
        };
        // Written once: the rows already there keep their answers; the new row's is filled at its commit.
        if !records.iter().any(|(old, _)| old.id == a.id) {
            records.push((a.clone(), Value::Array(Vec::new())));
            records.sort_by_key(|(act, _)| act.id);
            let start = self.activities.stream.len();
            if let Err(r) = self.set_goal(
                tree,
                now,
                activity,
                vec![(F_PARKED_LEAVES, parked_value(&records))],
            ) {
                self.activities.stream.truncate(start);
                return Err(r);
            }
            let row: Vec<Effect> = self.activities.stream.drain(start..).collect();
            self.push(row, Some((a.id, a.soul)));
        }
        if !self
            .held
            .get(&activity)
            .is_some_and(|acts| acts.iter().any(|h| h.id == a.id))
        {
            self.hold(activity, a);
        }
        self.kept_leaves.insert(a.id);
        Ok(())
    }

    /// Member `a`'s leave of `activity` has gone through: its waiting row, if any, is cleared from the node. A row that
    /// cannot be cleared here is named and left: the leave's answer clears it ([`Engine::kept_leave_ended`]).
    pub(super) fn clear_parked_leave(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        a: &Act,
        now: Micros,
    ) {
        let start = self.activities.stream.len();
        let cleared = (|| -> R<()> {
            let Some(value) = tree
                .handle(activity)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.fields().get(&F_PARKED_LEAVES))
            else {
                return Ok(());
            };
            let mut records = read_parked_shape(value)?;
            let count = records.len();
            records.retain(|(act, _)| act.id != a.id);
            if records.len() != count {
                self.set_goal(
                    tree,
                    now,
                    activity,
                    vec![(F_PARKED_LEAVES, parked_value(&records))],
                )?;
            }
            Ok(())
        })();
        if let Err(r) = cleared {
            self.activities.stream.truncate(start);
            eprintln!(
                "worldd: a kept leave's row on {} was not cleared: {r}",
                show(activity)
            );
        }
    }

    /// Whether crew `activity`'s part is on its way (taken, set in, turning) or a step of it waits for its commit.
    pub(super) fn crew_busy(&self, activity: Id) -> bool {
        self.taking.contains_key(&activity)
            || (self.raising.contains_key(&activity) && !self.raise_parked(activity))
            || self
                .asm
                .as_ref()
                .is_some_and(|s| s.busy(activity) || s.ready.iter().any(|r| r.activity == activity))
    }

    /// The fifth order for a holder: member `a`'s leave of crew `activity`, whose part would stand held by too few
    /// (B18) or is turning, is accepted and kept ([`Engine::keep_parked_leave`]), the member holding on meanwhile
    /// (no holder is invented), and asked again each tick. Its safe step, if any, is taken under the leave: `step` on
    /// the crew's part, as its holder would ask it (an unseat: a lone holder lays the part down beside its place, a crew
    /// takes it out; a lower: a part stopped held standing turns down). Its commit is not the leave's answer: the
    /// leave goes through once the part rests, and is answered then. A step refused is said once by the world on the
    /// crew (`souls:member-waiting`) and tried again at the next ask, so a leave stalled by what is in the way goes
    /// through once it clears; its Soul may cancel it, and then it stays a member, holding.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn holder_leave_step(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        slots: &mut Slots,
        town: &sim::walk::town::Town,
        activity: Id,
        a: &Act,
        step: Option<Verb>,
        now: Micros,
    ) -> R<()> {
        let mut tree = live.frozen();
        self.keep_parked_leave(&mut tree, activity, a, now)?;
        self.leave_waits.insert(a.id, activity);
        let Some(verb) = step else {
            return Ok(());
        };
        // The part it holds: what its crew's grips name (a turning part), else the part its node is under.
        let part = holds_on(live, activity).map(|h| h.load).or_else(|| {
            live.handle(activity)
                .and_then(|h| live.node(h))
                .and_then(|n| n.parent())
        });
        let Some(part) = part else {
            let why = Refusal {
                name: "part.missing",
                detail: format!("no part found that {} holds", show(activity)),
            };
            self.say_leave_wait(&mut tree, activity, a.id, Some(&why), now);
            self.collect(None);
            return Ok(());
        };
        let act = Act {
            id: a.id,
            soul: a.soul,
            body: a.body,
            verb,
            target: Some(activity),
            params: BTreeMap::from([(1, part.to_value())]),
        };
        // Prepared, its step is not yet done: what was said stands until its commit ([`Engine::kept_step_done`]).
        if let Err(why) = self.act(live, c, slots, town, &act, now) {
            self.say_leave_wait(&mut tree, activity, a.id, Some(&why), now);
            self.collect(None);
        }
        Ok(())
    }

    /// Says on crew `activity` why kept leave `intent`'s step waits (`souls:member-waiting`), once per reason, into
    /// the activities' stream; `why` None, after a reason was said, says it waits no more (an empty reason).
    fn say_leave_wait(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        intent: Id,
        why: Option<&Refusal>,
        now: Micros,
    ) {
        let again = match why {
            Some(r) => self.leave_said.insert(intent, r.name) == Some(r.name),
            None => self.leave_said.remove(&intent).is_none(),
        };
        if again {
            return;
        }
        let none = Refusal {
            name: "",
            detail: String::new(),
        };
        self.activities.next = tree.next();
        if let Err(r) = self
            .activities
            .member_wait(tree, activity, now, why.unwrap_or(&none))
        {
            eprintln!("worldd: why a leave waits was not said: {r}");
        }
    }

    /// The commit of kept leave `intent`'s own safe step: written (`why` None) or refused for `why`, at its commit or
    /// its track's end. It is not the leave's answer: a refusal is said on its crew once, as a refused preparation is
    /// ([`Engine::holder_leave_step`]), and its step is tried again at the next ask; once written, a reason said is
    /// taken back. None when `intent` is no kept leave waiting (the caller answers it as usual); else the entries to
    /// write.
    pub fn kept_step_done(
        &mut self,
        live: &Tree,
        intent: Id,
        why: Option<&Refusal>,
        now: Micros,
    ) -> Option<Vec<Effect>> {
        // Kept on its crew still (its commit may already have let it run again).
        let activity = *self.leave_waits.get(&intent)?;
        if !parked_leaves(live, activity).is_ok_and(|ls| ls.iter().any(|l| l.id == intent)) {
            return None;
        }
        let start = self.activities.stream.len();
        let mut tree = live.frozen();
        self.say_leave_wait(&mut tree, activity, intent, why, now);
        Some(self.activities.stream.drain(start..).collect())
    }

    /// Whether leave `intent` was kept on an activity's node: however its request ends, its row goes with its answer.
    pub fn leave_kept(&self, intent: Id) -> bool {
        self.kept_leaves.contains(&intent)
    }

    /// Kept leave `intent`'s request has ended (answered, refused, cancelled, or its Soul withdrawn): it is held no
    /// more, and its row, where a node in `live` still has it, is cleared under its own cause. The entries to write in
    /// the same part as its answer.
    pub fn kept_leave_ended(&mut self, live: &Tree, intent: Id, now: Micros) -> Vec<Effect> {
        self.kept_leaves.remove(&intent);
        self.leave_said.remove(&intent);
        for acts in self.held.values_mut() {
            acts.retain(|a| a.id != intent);
        }
        self.held.retain(|_, acts| !acts.is_empty());
        self.rerun.retain(|a| a.id != intent);
        self.leave_waits.remove(&intent);
        let mut tree = live.frozen();
        let mut out = Vec::new();
        for activity in self.activities.ids() {
            // Read by shape only: a row whose answer does not read is cleared too.
            let row = tree
                .handle(activity)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.fields().get(&F_PARKED_LEAVES))
                .and_then(|v| read_parked_shape(v).ok());
            let Some(a) =
                row.and_then(|rows| rows.into_iter().map(|(a, _)| a).find(|l| l.id == intent))
            else {
                continue;
            };
            let start = self.activities.stream.len();
            self.clear_parked_leave(&mut tree, activity, &a, now);
            out.extend(self.activities.stream.drain(start..).map(|mut e| {
                e.envelope.cause = Cause::Intent(a.id);
                e.envelope.actor = Actor::Soul(a.soul);
                e
            }));
        }
        out
    }

    /// Whether leave `intent` is kept waiting on some activity: its request stays open past the act's deadline.
    pub fn member_leave_pending(&self, tree: &Tree, intent: Id) -> bool {
        self.held.iter().any(|(activity, acts)| {
            acts.iter().any(|a| a.id == intent && a.verb == Verb::Leave)
                && parked_leaves(tree, *activity).is_ok_and(|ls| ls.iter().any(|l| l.id == intent))
        })
    }

    /// After a restart, each leave kept waiting is held again and asked again each tick ([`Engine::reruns`]) against
    /// the world as it is now, once any load its crew still carried has been set down by the restart. Each row is
    /// known as kept, a member's or not, so its request's end clears it.
    pub(super) fn restore_member_leaves(&mut self, tree: &Tree) {
        for activity in self.activities.ids() {
            let leaves = match parked_leaves(tree, activity) {
                Ok(leaves) => leaves,
                Err(error) => {
                    eprintln!("worldd: {}: {}", error.name, error.detail);
                    continue;
                }
            };
            for a in leaves {
                self.kept_leaves.insert(a.id);
                let member = self
                    .activities
                    .members(activity)
                    .is_some_and(|m| m.iter().any(|m| m.body == a.body && m.soul == a.soul));
                if member {
                    self.hold(activity, &a);
                    self.leave_waits.insert(a.id, activity);
                }
            }
        }
    }
}

#[cfg(test)]
mod kept_leave_tests {
    use super::*;
    use replica::effects::{Body, Change, ChangeRec, Envelope, Rest};
    use replica::ids::{Scope, Version};
    use replica::intents::{Intent, Target};

    fn id(n: u64) -> Id {
        Id::new(Scope([7; 16]), n).unwrap()
    }

    fn leave_request(actor: Actor, body: Option<Id>, crew: Id) -> Intent {
        let scope = Scope([7; 16]);
        Intent {
            actor,
            verb: Name::new("activity:leave").unwrap(),
            target: Some(Target::Node(crew)),
            parameters: BTreeMap::new(),
            sequence: 4,
            basis: Version {
                lineage: scope,
                zone: Id::new(scope, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: 1_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body,
            reflex: false,
        }
    }

    /// A hold site's new row for `act` on `crew`, its answer empty, as the engine writes it.
    fn kept_row(act: &Act, crew: Id) -> Vec<Effect> {
        vec![Effect {
            envelope: Envelope {
                sequence: 1,
                at: 0,
                cause: Cause::Intent(act.id),
                actor: Actor::Soul(act.soul),
                audience: replica::world_model::Audience::Everyone,
                node: crew,
            },
            body: Body::Changes(vec![ChangeRec {
                change: Change::Set {
                    node: crew,
                    field: F_PARKED_LEAVES,
                    to: parked_value(&[(act.clone(), Value::Array(Vec::new()))]),
                    by: None,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        }]
    }

    fn filled(effects: &[Effect]) -> Value {
        let Body::Changes(cs) = &effects[0].body else {
            panic!("changes")
        };
        let Change::Set { to, .. } = &cs[0].change else {
            panic!("a set")
        };
        to.clone()
    }

    /// A creator driving a body asks its leave (`answers` makes its act's Soul the body). At a hold site its row's
    /// answer is filled at the commit and read back as a Soul's own is: the leave is kept, never refused for its
    /// answer. One whose answer names another body is still refused.
    #[test]
    fn a_creator_driven_bodys_kept_leave_is_answered_as_a_souls_is() {
        let (intent, body, crew, creator) = (id(1), id(2), id(3), id(9));
        let act = Act {
            id: intent,
            soul: body,
            body,
            verb: Verb::Leave,
            target: Some(crew),
            params: BTreeMap::new(),
        };
        let answer = PendingLeaveAnswer {
            intent,
            body,
            key: vec![1],
            request: leave_request(Actor::Creator(creator), Some(body), crew),
        };
        let mut effects = kept_row(&act, crew);
        append_member_leave_answers(&mut effects, |i| (i == intent).then(|| answer.clone()))
            .expect("a creator-driven leave is kept with its answer");
        let rows =
            read_parked(&filled(&effects)).expect("the row reads back as a restart reads it");
        assert_eq!(rows.len(), 1);
        assert_eq!(leave_ids(&rows[0].0), leave_ids(&act));
        assert_eq!(rows[0].1, answer);
        // A Soul's own leave, as before.
        let soul = id(5);
        let own = Act {
            soul,
            ..act.clone()
        };
        let mut effects = kept_row(&own, crew);
        let answer_own = PendingLeaveAnswer {
            request: leave_request(Actor::Soul(soul), None, crew),
            ..answer.clone()
        };
        append_member_leave_answers(&mut effects, |_| Some(answer_own.clone())).unwrap();
        // Another body's request never answers this leave.
        let mut effects = kept_row(&act, crew);
        let other = PendingLeaveAnswer {
            body: id(6),
            ..answer
        };
        assert!(append_member_leave_answers(&mut effects, |_| Some(other.clone())).is_err());
    }
}

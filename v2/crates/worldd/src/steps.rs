//! Steps authorized by a current activity membership. The next step is read from the world and its entry;
//! a member's join remains the cause of each world-authored move until that member leaves.
use super::*;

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
}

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

    /// The member's walk to `w`, published as its step (`souls:member-step`) with its join as the cause.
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

    /// The activities whose entry gives their members their places and moves (`member_steps` is `moves`).
    pub(crate) fn member_activities(&self) -> BTreeSet<Id> {
        self.activities
            .memberships()
            .filter(|(_, kind, _)| self.member_mode(kind) == Some("moves"))
            .map(|(id, _, _)| id)
            .collect()
    }

    /// Takes the places of [`Engine::member_activities`] out of `places` ([`Engine::pending_places`]), each a walk
    /// bearing its member's join. The places left are taken as before (`Bodies::take_places`).
    pub(crate) fn member_places(
        &self,
        places: &mut Vec<(Id, Id, Id, Id, Vec3, replica::pose::Quat)>,
    ) -> Vec<Walk> {
        let owned = self.member_activities();
        if owned.is_empty() {
            return Vec::new();
        }
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(places)
            .into_iter()
            .partition(|p| owned.contains(&p.0));
        *places = rest;
        mine.into_iter()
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

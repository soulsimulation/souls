//! A set-in, slide, step aside and reversal are the same operation as far as room is concerned.
//! The controller checks its actual proposed body motions together before keeping any of them.
use super::carry_room::{Sweep, apart, body_path};
use super::{R, refusal, walk_track};
use crate::assembly::{Setting, Walk};
use replica::ids::Id;
use replica::pose::{Quat, Vec3};
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::show;
use sim::activity::carry::Load;
use sim::controller::Controller;
use sim::mover::Body;

type Motion = (Vec3, Quat);
type Step<'a> = (&'a mut Setting, Motion, bool);

pub(super) fn sweep(
    tree: &Tree,
    key: Id,
    s: &Setting,
    load: &Load,
    samples: [Motion; 2],
) -> Option<Sweep> {
    let part = tree.node(tree.handle(s.part)?)?;
    if part.parent() != Some(key) {
        return None;
    }
    let slot = part.place()?;
    Sweep::new(load, (slot.position, slot.orientation), samples)
}

pub(super) struct Fit<'a> {
    tree: &'a Tree,
    c: &'a Controller,
    key: Id,
    load: &'a Load,
}

impl<'a> Fit<'a> {
    pub(super) fn new(tree: &'a Tree, c: &'a Controller, key: Id, load: &'a Load) -> Self {
        Self { tree, c, key, load }
    }

    // A long turn in preview can put the corner bound of a whole quarter
    // turn along an almost stationary axis. Split that arc before refusing.
    // Reserve each short arc against the worker's entire path, so this does
    // not assume a particular timing of their step relative to the turn.
    fn turn_clear(
        &self,
        s: &Setting,
        [from, to]: [Motion; 2],
        member: super::carry_room::Path,
    ) -> Option<bool> {
        if from.1 == to.1 {
            return Some(false);
        }
        let mut a = from;
        for k in 1..=16 {
            let b = sim::activity::carry::between(from, to, (0, 16), k).ok()?;
            let mut arc = sweep(self.tree, self.key, s, self.load, [a, b])?;
            arc.reserve(0)?;
            if !arc.clear(member) {
                return Some(false);
            }
            a = b;
        }
        Some(true)
    }

    fn room(
        &self,
        path: &dyn Fn(Id) -> Option<[Body; 2]>,
        s: &Setting,
        samples: [Motion; 2],
        back: bool,
    ) -> R<Sweep> {
        let Self { tree, c, key, load } = *self;
        let blocked = |id| {
            refusal(
                "part.way-blocked",
                format!("{} needs room to pass", show(id)),
            )
        };
        let body = |id| body_path(tree, s.ground, c, path, id);
        let sweep = sweep(tree, key, s, load, samples).ok_or_else(|| blocked(s.part))?;
        let ids = s.workers();
        let mut crew = Vec::new();
        for &id in &ids {
            if back && c.body(id).is_none() {
                continue;
            }
            let member = body(id).ok_or_else(|| blocked(id))?;
            if s.to_surface()
                && !sweep.clear(member)
                && self.turn_clear(s, samples, member) != Some(true)
            {
                return Err(blocked(id));
            }
            crew.push((id, member));
        }
        for id in c.ids().filter(|id| !ids.contains(id)) {
            let other = body(id).ok_or_else(|| blocked(id))?;
            for &(walker, p) in &crew {
                if !apart(p, other) {
                    return Err(blocked(walker));
                }
            }
            if !sweep.clear(other) {
                return Err(refusal(
                    "site.occupied",
                    format!("{} is in the way of {}", show(id), show(s.part)),
                ));
            }
        }
        Ok(sweep)
    }

    /// The actual body roots and the whole proposed path of the held material, including
    /// the rise of a feed and every short sideways step. Bodies outside the crew stand as observed.
    pub(super) fn preview(&self, s: &Setting) -> R<()> {
        let c = self.c;
        let path = |id| {
            let a = *c.body(id)?;
            let mut b = a;
            if let Some(w) = s.paths().find(|w| w.body == id) {
                b.pose.position = super::root_at(c, id, w.to).ok()?;
            }
            Some([a, b])
        };
        let mut from = s.start;
        for to in s.legs() {
            self.room(&path, s, [from, to], false)?;
            from = to;
        }
        Ok(())
    }

    /// An interruption holds from the last admitted sample. Keep the first refusal across any
    /// additional catch-up ticks so that no later timestamp can step over the obstruction.
    pub(super) fn advance(
        &self,
        path: &dyn Fn(Id) -> Option<[Body; 2]>,
        (s, node, back): Step<'_>,
        at: Micros,
        clear: bool,
    ) -> Option<Sweep> {
        if s.blocked.is_some() || at < s.checked.0 {
            return None;
        }
        let result = if !clear {
            Err(refusal("part.way-blocked", "the crew needs room to pass"))
        } else {
            self.room(path, s, [s.checked.1, node], back)
        };
        match result {
            Err(r) => {
                s.blocked = Some(r);
                None
            }
            Ok(sweep) => {
                s.checked = (at, node);
                Some(sweep)
            }
        }
    }
}

pub(super) fn stop_paths(
    c: &mut Controller,
    town: &sim::walk::town::Town,
    ground: Id,
    paths: Vec<Walk>,
) {
    for w in paths {
        let size = super::body_class(c, w.body);
        if let Ok(track) = walk_track(c, ground, &w)
            && let Some(on) = town.surfaces_for(size).and_then(|m| m.get(&ground))
            && let Err(r) = c.cancel_owned_track(w.body, &track, on)
        {
            eprintln!("worldd: could not stop {} on its ground: {r}", show(w.body));
        }
    }
}

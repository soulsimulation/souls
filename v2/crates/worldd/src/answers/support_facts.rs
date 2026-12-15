//! Assembly facts on ordinary activity commits. A change to a crew holding a seated part can
//! change dependencies even when the assembly's parts stay where they are.
use std::collections::{BTreeMap, BTreeSet};

use replica::activity::{F_STATE, MEMBER};
use replica::apply::Replica;
use replica::effects::{Body, Change, Effect};
use replica::ids::Id;
use replica::tree::Tree;
use sim::structure::{F_KEPT, Structure};

fn assembly_of_part(tree: &Tree, structure: &Structure, part: Id) -> Option<Id> {
    let part = tree.node(tree.handle(part)?)?;
    let plan = tree.node(tree.handle(part.parent()?)?)?;
    (structure.is_part(part.kind().as_str()) && structure.is_assembly(plan.kind().as_str()))
        .then_some(plan.id())
}

fn touched(tree: &Tree, structure: &Structure, effects: &[Effect]) -> BTreeSet<Id> {
    let mut affected = BTreeSet::new();
    for effect in effects {
        let Body::Changes(changes) = &effect.body else {
            continue;
        };
        // Structure::read counts started activities on the part, including kept
        // support. A new activity can start with its members in this very batch.
        let mut mark = |part| {
            if let Some(plan) = assembly_of_part(tree, structure, part) {
                affected.insert(plan);
            }
        };
        let parent = |id| tree.node(tree.handle(id)?)?.parent();
        for row in changes {
            match &row.change {
                Change::Create { fields, pose, .. } if fields.contains_key(&F_STATE) => {
                    mark(pose.frame.node);
                }
                Change::Reparent { from, pose, .. } => {
                    mark(from.node);
                    mark(pose.frame.node);
                }
                Change::Link { ty, ends, .. } if ty.as_str() == MEMBER => {
                    ends.iter().copied().filter_map(parent).for_each(&mut mark);
                }
                Change::Unlink { link } => {
                    if let Some((ty, ends, _, _)) = tree.link(*link)
                        && ty.as_str() == MEMBER
                    {
                        ends.into_iter().filter_map(parent).for_each(&mut mark);
                    }
                }
                Change::Remove { node }
                | Change::Set {
                    node,
                    field: F_STATE | F_KEPT,
                    ..
                } => {
                    if let Some(part) = parent(*node) {
                        mark(part);
                    }
                }
                _ => {}
            }
        }
    }
    affected
}

/// Project contiguous runs of each intent in log order, on one private tree. Only compute facts
/// for plans the run touched. A later spare holder can leave in the same tick without changing
/// those facts, in which case the preceding receipt still owns the update.
pub(super) fn refresh(
    live: &Replica,
    structure: &Structure,
    effects: &mut Vec<Effect>,
) -> super::R<()> {
    let mut after = None;
    let mut pending = BTreeMap::new();
    let mut updates = BTreeMap::new();
    // Compare the run's net delta with the preceding one. Defer this until the next
    // touch, or the end, so every final value comes from the complete projected batch.
    let mut observe = |tree: &Tree, plan, owner| {
        let changes = crate::assembly::waits_set(tree, structure, plan).unwrap_or_default();
        if changes.is_empty() {
            updates.remove(&plan);
        } else if updates.get(&plan).is_none_or(|(_, old)| *old != changes) {
            updates.insert(plan, (owner, changes));
        }
    };
    let mut end = 0;
    for run in effects.chunk_by(|a, b| {
        a.envelope.cause == b.envelope.cause && a.envelope.actor == b.envelope.actor
    }) {
        let affected = touched(after.as_ref().unwrap_or(live.tree()), structure, run);
        let start = if after.is_some() { end } else { 0 };
        end += run.len();
        if affected.is_empty() && after.is_none() {
            continue;
        }
        let tree = after.get_or_insert_with(|| live.tree().frozen());
        for plan in affected {
            if let Some(previous) = pending.insert(plan, run[0].envelope) {
                observe(tree, plan, previous);
            }
        }
        tree.apply(
            live.header(),
            &super::part_of(live.header(), &effects[start..end])?,
        )?;
    }
    let Some(after) = after else {
        return Ok(());
    };
    for (plan, owner) in pending {
        observe(&after, plan, owner);
    }

    // Coalesce any existing set for the same field. Visit the batch once, last set first.
    for effect in effects.iter_mut().rev() {
        let Body::Changes(rows) = &mut effect.body else {
            continue;
        };
        for row in rows.iter_mut().rev() {
            if let Change::Set { node, field, .. } = row.change
                && let Some((_, changes)) = updates.get_mut(&node)
                && let Some(i) = changes
                    .iter()
                    .position(|c| matches!(c, Change::Set { field: f, .. } if *f == field))
            {
                row.change = changes.remove(i);
            }
        }
    }

    // Publish only the net changes, in the same guarded commit as the original effects.
    let at = effects
        .last()
        .expect("a support change has an effect")
        .envelope
        .at;
    for (plan, (owner, changes)) in updates {
        if !changes.is_empty() {
            let mut effect =
                crate::carrier::entry(&after, plan, changes, at, owner.cause, owner.actor)?;
            effect.envelope.sequence = live.version() + effects.len() as u64;
            effects.push(effect);
        }
    }
    Ok(())
}

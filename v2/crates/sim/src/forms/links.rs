//! Link and unlink effects (Engine v2 F15, #3385): what a form's `link` and `unlink` write, worked out at the effect's
//! instant against the tree as of the tick's start and the entries the forms wrote since ([`View`]). No code here
//! names a kind.
//!
//! - **Link** writes one K5 link (contract T2 rule 7) of the kind's type from the actor's end (its Soul or its body)
//!   to the node, owned by the node (an entry writes its own node, T6), seen by everyone. With `next` (#6485) the
//!   link's end is the next holder of a role on the node after the actor, in joining order and wrapping: a turn of
//!   `most` 1, unlinked from the actor and linked to the next, goes round a table of any size.
//! - **Unlink** takes down the node's own links of that type: the one ending at the actor's end, or every one. A link
//!   the node does not own is not its to write and is left. With none to take down it changes nothing (a form such as
//!   closing a door unlinks whoever opened it, if anyone did): its one entry carries the effect's key alone. With `to`
//!   the actor's link passes on to a role's next holder ([`pass`]): a turn handed on as its holder leaves, the round
//!   over when it was the last. The world passes an away Soul's the same way (`worldd`'s away rule).
//!
//! Not here: a link seen by its owner or its members (its audience node is T8's); the binder refuses it.

use replica::effects::{Body, Change, ChangeRec, Refusal, Rest};
use replica::encode::Name;
use replica::ids::{Id, Minter};
use replica::world_model::{Audience, End, plain};

use super::amounts::{Cx, Limits, View, out_of_hands, still_holds};
use crate::slots::Entry;

type R<T> = Result<T, Refusal>;

fn owning(ends: [Id; 2], owner: End) -> Id {
    match owner {
        End::First => ends[0],
        End::Second => ends[1],
    }
}

/// The links of type `ty` that `node` owns, as the tree and the entries written since leave them: each as (link, its
/// other end, its audience), oldest first.
fn owned(view: &View, node: Id, ty: &Name) -> Vec<(Id, Id, Audience)> {
    let mut out: Vec<(Id, Id, Audience)> = view
        .tree
        .links_at(node)
        .iter()
        .filter(|e| view.tree.ty(e) == ty)
        .filter(|e| {
            view.tree
                .link(e.link)
                .is_some_and(|(_, ends, owner, _)| owning(ends, owner) == node)
        })
        .map(|e| (e.link, e.other, e.audience))
        .collect();
    for c in view.out.iter().flat_map(|e| e.changes()) {
        match &c.change {
            Change::Link {
                link,
                ty: t,
                ends,
                owner,
                audience,
            } if t == ty && owning(*ends, *owner) == node => {
                let other = if ends[0] == node { ends[1] } else { ends[0] };
                out.push((*link, other, *audience));
            }
            Change::Unlink { link } => out.retain(|(l, _, _)| l != link),
            // A removal takes every link ending in what it removes (T2 rule 3).
            Change::Remove { node: gone } => out.retain(|(_, o, _)| o != gone),
            _ => {}
        }
    }
    out
}

fn changes(c: Vec<Change>) -> Body {
    Body::Changes(
        c.into_iter()
            .map(|change| ChangeRec {
                change,
                rest: Rest::new(),
            })
            .collect(),
    )
}

/// The holder of role `role` (a link type the node owns) who joined next after `end`, wrapping to the first: joining
/// order is the order of the role's links on the node, their ids rising (#6485). A role of one gives `end` again; an
/// `end` that does not hold the role has no next (`not_linked`). A holder who left is not in the order.
/// Ids rise within one start of the world: a start (or a fork) mints from a new scope, so a link written after it
/// sorts by that scope among the earlier ones. The order stays fixed and holds each member once; only a member who
/// joined after a restart may not come last.
fn next_holder(view: &View, node: Id, role: &Name, end: Id) -> R<Id> {
    let mut holders = owned(view, node, role);
    holders.sort_by_key(|(link, _, _)| *link);
    let Some(at) = holders.iter().position(|(_, other, _)| *other == end) else {
        return Err(Refusal {
            name: "not_linked",
            detail: format!(
                "{} is not a {} of {}",
                replica::world_model::show(end),
                role.as_str(),
                replica::world_model::show(node)
            ),
        });
    };
    Ok(holders[(at + 1) % holders.len()].1)
}

/// A link of type `ty` from the actor's end (its Soul when `soul`, else its body) to the node, owned by the node and
/// seen by everyone; refused `link-full` when the node already owns `most` of that type (C24). With `next` (a role's
/// link type), from the role's next holder after the actor instead ([`next_holder`]): a turn passed round.
pub(super) fn link(
    cx: &Cx,
    m: &mut Minter,
    ty: &Name,
    soul: bool,
    most: Option<u64>,
    next: Option<&Name>,
) -> R<Vec<Entry>> {
    let actor = if soul { cx.soul } else { cx.body };
    let end = match next {
        Some(role) => next_holder(&cx.view, cx.node, role, actor)?,
        None => actor,
    };
    let held = owned(&cx.view, cx.node, ty);
    // The next holder already holds this link (a turn not taken down first): refused as the reference refuses it.
    if next.is_some() && held.iter().any(|(_, other, _)| *other == end) {
        return Err(Refusal {
            name: "already_linked",
            detail: format!(
                "{} is already a {} of {}",
                replica::world_model::show(end),
                ty.as_str(),
                replica::world_model::show(cx.node)
            ),
        });
    }
    // #7943: a link the actor already holds on the node (a member near the thing who stood up off its seat and sits
    // back down) is kept, never made a second time, as the tree and the entries written since leave it: one entry with
    // no change, as an unlink with nothing to take down, so the effect is logged with its event.
    if next.is_none() && held.iter().any(|(_, other, _)| *other == end) {
        return Ok(vec![(cx.node, Audience::Everyone, changes(Vec::new()))]);
    }
    let has = held.len() as u64;
    if most.is_some_and(|m| has >= m) {
        return Err(Refusal {
            name: "link-full",
            detail: format!(
                "{} has {has} of {}",
                replica::world_model::show(cx.node),
                ty.as_str()
            ),
        });
    }
    let link = m.mint().map_err(|e| Refusal {
        name: "id-counter-exhausted",
        detail: e.to_string(),
    })?;
    let audience = Audience::Everyone;
    Ok(vec![(
        cx.node,
        audience,
        changes(vec![Change::Link {
            link,
            ty: ty.clone(),
            ends: [end, cx.node],
            owner: End::Second,
            audience,
        }]),
    )])
}

/// Who holds one of `types` of the node's own links now (#6929): each link's other end, once, in the order of the
/// types and then of the links (oldest first), so every world tells them in one order.
pub(super) fn holders(view: &View, node: Id, types: &[Name]) -> Vec<Id> {
    let mut out: Vec<Id> = Vec::new();
    for ty in types {
        for (_, end, _) in owned(view, node, ty) {
            if !out.contains(&end) {
                out.push(end);
            }
        }
    }
    out
}

/// The node's own links of type `ty` taken down, each in an entry of its audience: the one ending at the actor's end
/// (its Soul when `soul`, else its body), or every one when `all`. With none, one entry of no change. With `to` (a
/// role's link type) the actor's link passes on ([`pass`]).
pub(super) fn unlink(
    cx: &Cx,
    m: &mut Minter,
    ty: &Name,
    soul: bool,
    all: bool,
    to: Option<&Name>,
) -> R<Vec<Entry>> {
    let end = if soul { cx.soul } else { cx.body };
    if let Some(role) = to {
        return pass(&cx.view, m, cx.node, ty, role, end).map(|(entries, _)| entries);
    }
    let gone: Vec<Entry> = owned(&cx.view, cx.node, ty)
        .into_iter()
        .filter(|(_, other, _)| all || *other == end)
        .map(|(link, _, audience)| (cx.node, audience, changes(vec![Change::Unlink { link }])))
        .collect();
    match gone.is_empty() {
        true => Ok(vec![(cx.node, Audience::Everyone, changes(Vec::new()))]),
        false => Ok(gone),
    }
}

/// What [`pass`] did with the link `end` held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passed {
    /// `end` held none: nothing changed.
    NoneHeld,
    /// It went to the role's next holder.
    On(Id),
    /// No other holder of the role is left: it was only taken down (the round is over).
    Ended,
}

/// #6485: the link of type `ty` that `end` holds at `node`, passed on to the holder of `role` (a link type the node
/// owns) who joined next after `end`, wrapping ([`next_holder`]): its own link taken down and one written to the next,
/// in one entry, so the link is never held twice nor left free between. With no other holder of the role (`end` the
/// last, or no longer one), or a next holder who already holds it, the link is only taken down: nobody is left to
/// take it, and the round it went round is over ([`Passed::Ended`]). With none held, one entry of no change. Never
/// refused for want of a holder: a leave that passes its turn on is always taken.
pub(crate) fn pass(
    view: &View,
    m: &mut Minter,
    node: Id,
    ty: &Name,
    role: &Name,
    end: Id,
) -> R<(Vec<Entry>, Passed)> {
    let held = owned(view, node, ty);
    let mine: Vec<Id> = held
        .iter()
        .filter(|(_, other, _)| *other == end)
        .map(|(link, _, _)| *link)
        .collect();
    if mine.is_empty() {
        return Ok((
            vec![(node, Audience::Everyone, changes(Vec::new()))],
            Passed::NoneHeld,
        ));
    }
    let mut out: Vec<Change> = mine
        .into_iter()
        .map(|link| Change::Unlink { link })
        .collect();
    let next = next_holder(view, node, role, end)
        .ok()
        .filter(|n| *n != end && !held.iter().any(|(_, other, _)| other == n));
    let passed = match next {
        Some(next) => {
            out.push(Change::Link {
                link: m.mint().map_err(|e| Refusal {
                    name: "id-counter-exhausted",
                    detail: e.to_string(),
                })?,
                ty: ty.clone(),
                ends: [next, node],
                owner: End::Second,
                audience: Audience::Everyone,
            });
            Passed::On(next)
        }
        None => Passed::Ended,
    };
    Ok((vec![(node, Audience::Everyone, changes(out))], passed))
}

/// How [`leave_links`] left a thing for a member who has gone.
#[derive(Debug)]
pub struct LeftLinks {
    /// A link it passed on found nobody left to take it, or could not be passed on: the round it went round is over.
    pub ended: bool,
    /// #7028: why a link it held could not be passed on (the next holder's link not written, say no id left to mint).
    /// That link is only taken down, so it never stays with the member who has gone.
    pub unpassed: Option<Refusal>,
}

/// #6485: a thing's own leave (its `effects`, bound) as the world writes it at `node` on `tree` for a member who has
/// gone: each unlink of the actor's own (its Soul's `soul`, its body's `body`), in order, a link it passes on going to
/// the role's next holder ([`pass`]), and (#8297) each thing of a kind the leave removes from the actor's hands that
/// its body holds, but one a form's run has in use (`in_use`), as the form's own removal leaves it, and (#8854) the amount
/// the leave gives back to the node out of those first (`amounts`: each kind's amount fields); one that still holds
/// some of it, as the node had no room, is kept. No other effect of
/// the leave is written: the world takes the member out and never moves its body nor acts for it.
///
/// The entries go on the end of `written`, the world's entries of this write so far, and each sees every one before
/// it: of two members who leave in one tick, the first may pass its turn to the second, who then passes it on again.
///
/// Never refused: a pass the world cannot write (#7028) takes the link down only, the round over, with why
/// ([`LeftLinks::unpassed`]), so a turn is never left with one who has gone. With `no_pass` (why the world passes
/// nothing on: its write of this leave was refused too often), the leave's links are only taken down, and nothing is
/// removed.
#[allow(clippy::too_many_arguments)]
pub fn leave_links(
    tree: &replica::tree::Tree,
    node: Id,
    soul: Id,
    body: Id,
    effects: &[skills::form_runner::Effect],
    amounts: &Limits,
    in_use: &[Id],
    written: &mut Vec<replica::effects::Effect>,
    m: &mut Minter,
    at: replica::time::Micros,
    no_pass: Option<Refusal>,
) -> LeftLinks {
    use replica::effects::{Actor, Cause, Effect, Envelope};
    use skills::form_runner::Effect as Bound;
    let mut ended = false;
    let mut unpassed = None;
    let taken_down = |view: &View, ty: &Name, end: Id| -> Vec<Entry> {
        owned(view, node, ty)
            .into_iter()
            .filter(|(_, other, _)| *other == end)
            .map(|(link, _, audience)| (node, audience, changes(vec![Change::Unlink { link }])))
            .collect()
    };
    for e in effects {
        let view = View {
            tree,
            out: written.as_slice(),
        };
        let entries: Vec<Entry> = match e {
            // Never refused in a leave: none held, or no room, moves what it can.
            Bound::TransferHeld {
                field,
                kind,
                amount,
                ..
            } if no_pass.is_none() => out_of_hands(
                &view,
                amounts,
                node,
                body,
                (kind, field),
                *amount,
                true,
                in_use,
            )
            .unwrap_or_default(),
            Bound::RemoveHeld { kind, moved } if no_pass.is_none() => view
                .held_by(body)
                .into_iter()
                .filter(|t| {
                    view.kind(*t)
                        .is_some_and(|k| plain(k.as_str()) == plain(kind.as_str()))
                })
                .filter(|t| !in_use.iter().any(|r| view.within(*r, *t)))
                .filter(|t| !still_holds(&view, amounts, *t, moved))
                .map(|thing| {
                    (
                        thing,
                        view.audience(thing),
                        changes(vec![Change::Remove { node: thing }]),
                    )
                })
                .collect(),
            Bound::Unlink {
                ty,
                soul: from_soul,
                all: false,
                to,
            } => {
                let end = if *from_soul { soul } else { body };
                match to {
                    Some(role) => match no_pass
                        .clone()
                        .map_or_else(|| pass(&view, m, node, ty, role, end), Err)
                    {
                        Ok((entries, passed)) => {
                            ended |= passed == Passed::Ended;
                            entries
                        }
                        Err(r) => {
                            let gone = taken_down(&view, ty, end);
                            ended |= !gone.is_empty();
                            unpassed.get_or_insert(r);
                            gone
                        }
                    },
                    None => taken_down(&view, ty, end),
                }
            }
            _ => continue,
        };
        written.extend(
            entries
                .into_iter()
                .filter(|(_, _, body)| !matches!(body, Body::Changes(c) if c.is_empty()))
                .map(|(node, audience, body)| Effect {
                    envelope: Envelope {
                        sequence: 0,
                        at,
                        cause: Cause::World,
                        actor: Actor::World,
                        audience,
                        node,
                    },
                    body,
                    events: None,
                    rest: Rest::new(),
                }),
        );
    }
    LeftLinks { ended, unpassed }
}

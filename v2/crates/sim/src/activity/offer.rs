//! Offers (Engine v2 E8, #2779): "do this with me" as B5's proposal with an audience and an expiry. Bodies touch only
//! inside an activity both joined; an offer is how the other one is asked.
//!
//! - **An offer is one effect, however many it asks.** It writes the activity's node, proposed, with the asker already
//!   in its role, and the event `souls:offer` listing the bodies asked (`replica::activity::OFFER`), resolved when it
//!   is written (T8): one Soul, several, or everyone in a room at that instant ([`present`]); one who comes in later
//!   was not asked. The view tier addresses it to each body asked (R4). The kind's first role takes one place
//!   ([`ActivityKind::offerer`], #6373); one whose first role takes several is only proposed. The offer expires after
//!   the kind's `proposal_lasts`.
//! - **An accept keeps a group's offer open** (the Mars Lab crew of six, 26 Nov): for a kind that takes more than two,
//!   while some body asked has not answered, each accept renews the offer's lapse to the kind's `proposal_lasts` from
//!   that accept, never past [`OPEN_MOST`] times it from the offer, so a crew whose agents each take a while still
//!   forms and an abandoned offer still lapses. The offer says both (fields 7 and 8); each join names the lapse it set
//!   (`souls:activity-joined` field 2), and a crew not started yet holds it as its node's expiry, with the wait of its
//!   first pair renewed to it. All of it is world time, fired on the world's ticks, never the wall clock.
//! - **Accepting is joining**, an ordinary intent of the Soul asked ([`Activities::accept`]). Each acceptor makes a
//!   pair with the asker, with its own expiry: the first one joins the offer's own node, each later one a new node.
//!   Pairs are held in order of arrival; the one at the front starts when both its bodies are free: at once, or when
//!   the pair before it is left.
//! - **A kind that takes more than two** (`most`, 0.134 T3: a dance offered to several): the first accept makes the
//!   pair as above, and each later one joins that same activity, taking its role's claims at once if it has started.
//!   Each accept takes the role [`ActivityKind::next_role`] gives: a free place, the fewest members, then the kind's
//!   order (#6373). An offer may be made in any role of a kind that is offered; the accepts fill the others.
//! - **Declining is an intent** ([`Activities::decline`]) and **a lapse is a timer** ([`Activities::lapse`]). Each
//!   reaches the asker as a named outcome, `souls:offer-declined` or `souls:offer-lapsed`. An offer that every body
//!   asked declined, or that nobody accepted in time, ends: its node goes. A pair that waited past its own expiry lapses
//!   the same way and goes, its lapse naming each who accepted it (a crew's later joiners too), so none is left in it.
//! - **Standing consent is not here.** A Soul that accepts some offers with no model turn does so by a reflex rule in
//!   its own client (R9, soul's `src/reflex/consent.mjs`), which sends the same accept. With that client stopped
//!   nothing answers, and the offer lapses. The engine holds no setting that fires when an offer arrives (TRUNK T10).
//!
//! - **A give** (0.133 R4, the smallest part of E24 #2793) is an offer that names a thing the asker holds: accepting
//!   it moves that thing from the asker's hand to a free hand of the one who accepts (T1's leave and arrive, one part),
//!   then ends the offer with [`GIVEN`]. A give makes no activity node: its offer is the `souls:offer` event alone
//!   (field 6 the thing), so nothing but the event and the thing's move reaches the world's stream. At the accept the world checks again: the asker still holds it
//!   (`give.not-held`), the two stand on the same floor within [`GIVE_REACH`], or the one who accepts sits in a thing
//!   on the floor the asker stands on within it (`give.too-far`, saying how far they are), and the one who accepts
//!   has a free hand, two for a two-handed thing (`give.no-free-hand`). A refused accept leaves the offer open: free a
//!   hand or come closer, and accept again. A decline or a lapse is any offer's.
//!
//! Not here: lasting groups, a gesture at someone who did not join (E11), swapping and lending (E24's rest), the
//! gateway's verbs for an accept and a decline (I7), charging an offer per body asked (I8), open offers across a
//! restart.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use replica::activity::{
    ActivityKind, F_EXPIRES, MEMBER, Member, Node, OFFER, OFFER_DECLINED, OFFER_LAPSED, State,
};
use replica::effects::{Actor, Cause, Change, Refusal};
use replica::encode::{Name, Value};
use replica::ids::{Id, Minter};
use replica::pose::Frame;
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::{Audience, End, show};

use super::{Activities, Ask, Bound, Live, R, create, minted, name, refuse};
use crate::controller::Controller;
use crate::slots::hands::{free_hands, hands, hands_on_load, occupies, on_load, transfer};
use crate::timers::{DueList, Timer};

/// The event of a give accepted: `{1: offer, 2: the thing, 3: the giver's body, 4: the taker's body}`.
pub const GIVEN: &str = "souls:given";
/// How far apart, µm, two bodies may stand on one floor for a give: an arm's length each.
pub const GIVE_REACH: i64 = 1_500_000;

/// How long an offer stays open at most, as a count of its kind's `proposal_lasts` from the offer: the bound on the
/// renewals its accepts make, so an offer no one finishes answering still lapses.
pub const OPEN_MOST: i64 = 5;

/// The due list's name for an offer's expiry.
const OFFER_TIMER: &str = "souls:offer-lapse";
/// The due list's name for an accepted pair's own expiry.
const PAIR_TIMER: &str = "souls:offer-pair-lapse";

fn at(m: Micros) -> Value {
    Value::Uint(u64::try_from(m).unwrap_or(0))
}

fn ids<'a>(xs: impl IntoIterator<Item = &'a Id>) -> Value {
    Value::Array(xs.into_iter().map(|x| x.to_value()).collect())
}

/// An offer still open to answers.
#[derive(Clone)]
pub(super) struct Open {
    kind: Name,
    /// The asker's body and Soul, and the intent that made the offer.
    asker: Id,
    asker_soul: Id,
    intent: Id,
    /// The asker's role and the one an acceptor takes.
    role: Name,
    other: Name,
    place: Id,
    audience: Audience,
    /// The offer's effect: the cause of its lapse.
    sequence: u64,
    asked: BTreeSet<Id>,
    answered: BTreeSet<Id>,
    /// When it was made, and when it lapses unless an accept renews it.
    made: Micros,
    expires: Micros,
    timer: Id,
    /// Whether the offer's own node has its pair.
    taken: bool,
    /// The thing a give hands over: held by the asker when offered.
    given: Option<Id>,
}

/// A pair accepted and not yet started.
pub(super) struct Pair {
    offer: Id,
    asker: Id,
    body: Id,
    soul: Id,
    intent: Id,
    expires: Micros,
    timer: Id,
    sequence: u64,
}

/// Every open offer and waiting pair of a zone.
#[derive(Default)]
pub(super) struct Offers {
    pub(super) open: BTreeMap<Id, Open>,
    /// Pairs accepted and not started, by their activity.
    pub(super) pairs: BTreeMap<Id, Pair>,
    /// Each asker's waiting pairs, in order of arrival.
    pub(super) queues: BTreeMap<Id, VecDeque<Id>>,
    /// What each timer is for: an offer or a pair, by its activity.
    pub(super) timers: BTreeMap<Id, Id>,
    /// Why each waiting pair's last start was refused, by its activity: said when a member asks it to act.
    pub(super) why: BTreeMap<Id, Refusal>,
    /// #7343: the offers that ended because their kind was withdrawn ([`Activities::end_withdrawn_offers`]): an
    /// answer to one is refused `kind-withdrawn`.
    pub(super) withdrawn: BTreeSet<Id>,
}

/// The bodies in `room` at this instant: its children that the controller drives. An offer to a room asks these.
pub fn present(tree: &Tree, c: &Controller, room: Id) -> BTreeSet<Id> {
    let Some(children) = tree.handle(room).and_then(|h| tree.children(h)) else {
        return BTreeSet::new();
    };
    children
        .iter()
        .filter_map(|h| tree.node(*h).map(|n| n.id()))
        .filter(|id| c.claims(*id).is_some())
        .collect()
}

impl Activities {
    /// `ask.soul` offers an activity of `kind` with `body` in `role`, under `place`, to the bodies `asked` (resolved by
    /// the caller as they are now: one, several, or [`present`] in a room). One effect: the node with the asker in its
    /// role, its membership link and `souls:offer`; its lapse is set for the kind's `proposal_lasts`.
    /// `activity-kind-unknown`, `offer-kind-proposed-only` (its first role takes several places), `role-unknown`,
    /// `offer-to-nobody`, `place-missing`.
    #[allow(clippy::too_many_arguments)]
    pub fn offer(
        &mut self,
        tree: &mut Tree,
        mint: &mut Minter,
        due: &mut DueList,
        ask: Ask,
        body: Id,
        kind: &Name,
        role: &Name,
        place: Id,
        mut asked: BTreeSet<Id>,
        given: Option<Id>,
    ) -> R<Id> {
        if let Some(thing) = given
            && holder(tree, thing) != Some(body)
        {
            return refuse(
                "give.not-held",
                format!("{} holds no {}", show(body), show(thing)),
            );
        }
        let Some(k) = self
            .kinds
            .get(kind)
            .filter(|_| !self.withdrawn.contains(kind))
        else {
            return refuse("activity-kind-unknown", kind.as_str());
        };
        if k.offerer().is_none() {
            let first = k.roles.first().map_or_else(
                || "none".to_owned(),
                |r| format!("{}, takes {} places", r.name.as_str(), k.places(r)),
            );
            return refuse(
                "offer-kind-proposed-only",
                format!(
                    "{}: its first role, {first}; propose it instead",
                    kind.as_str()
                ),
            );
        }
        if k.role(role).is_none() {
            return refuse("role-unknown", role.as_str());
        }
        // #6373: the first accept takes the role one more member would, with the asker in its own.
        let Some(other) = k
            .next_role(|r| usize::from(r == role))
            .map(|r| r.name.clone())
        else {
            return refuse("activity-full", kind.as_str());
        };
        asked.remove(&body);
        if asked.is_empty() {
            return refuse("offer-to-nobody", show(body));
        }
        // B10: only a body is asked (a node of a kind of the `family` owner, as a Soul's body is).
        if let Some(not) = asked.iter().find(|b| {
            tree.handle(**b)
                .and_then(|h| tree.node(h))
                .and_then(|n| self.rules.kinds.get(n.kind().as_str()))
                .is_none_or(|k| k.owner != "family")
        }) {
            return refuse("offer-asked-not-a-body", show(*not));
        }
        let audience = tree
            .handle(place)
            .and_then(|h| tree.node(h))
            .map(|n| n.audience())
            .ok_or_else(|| Refusal {
                name: "place-missing",
                detail: show(place),
            })?;
        let expires = ask.at.saturating_add(k.proposal_lasts);
        let latest = ask
            .at
            .saturating_add(k.proposal_lasts.saturating_mul(OPEN_MOST));
        let revision = k.revision;
        let (id, link, timer) = (minted(mint)?, minted(mint)?, minted(mint)?);
        let node = Node {
            revision,
            state: State::Proposed,
            expires,
            pairs: Vec::new(),
            members: vec![Member {
                role: role.clone(),
                body,
                soul: ask.soul,
                link,
                intent: ask.intent,
            }],
        };
        // A give makes no activity node: the offer is its event, and the accept moves the thing (see the notes).
        let changes = match given {
            Some(_) => Vec::new(),
            None => vec![
                create(&self.rules, id, kind, place, audience, &node),
                Change::Link {
                    link,
                    ty: name(MEMBER),
                    ends: [body, id],
                    owner: End::Second,
                    audience,
                },
            ],
        };
        let mut fields = BTreeMap::from([
            (1, id.to_value()),
            (2, Value::Text(kind.clone())),
            (3, ids(&asked)),
            (4, at(expires)),
            (5, body.to_value()),
        ]);
        if let Some(thing) = given {
            fields.insert(6, thing.to_value());
        } else if k.most > 2 && asked.len() > 1 {
            // A group's offer to several: how long each accept keeps it open, µs, and the latest it stays open.
            fields.insert(7, at(k.proposal_lasts));
            fields.insert(8, at(latest));
        }
        // B10: the asker's role link on the activity's thing, when it is offered at one.
        let bound: Vec<Bound> = match given {
            Some(_) => Vec::new(),
            None => self
                .role_link(tree, mint, kind, place, &node.members[0])?
                .into_iter()
                .collect(),
        };
        let sequence = self.next;
        let by = (ask.at, Actor::Soul(ask.soul), Cause::Intent(ask.intent));
        self.emit_with(tree, place, audience, by, OFFER, fields, changes, bound)?;
        if given.is_none() {
            let bound = self.binds(tree, kind, place);
            self.live.insert(
                id,
                Live {
                    kind: kind.clone(),
                    audience,
                    node,
                    drivers: BTreeMap::new(),
                    moves: BTreeMap::new(),
                    bound,
                    under: place,
                },
            );
        }
        due.set(Timer {
            node: body,
            id: timer,
            due: expires,
            name: name(OFFER_TIMER),
        })?;
        self.offers.timers.insert(timer, id);
        self.offers.open.insert(
            id,
            Open {
                kind: kind.clone(),
                asker: body,
                asker_soul: ask.soul,
                intent: ask.intent,
                role: role.clone(),
                other,
                place,
                audience,
                sequence,
                asked,
                answered: BTreeSet::new(),
                made: ask.at,
                expires,
                timer,
                taken: false,
                given,
            },
        );
        Ok(id)
    }

    /// The kind and the asking body of `offer` while it is open (0.134 T1: the engine checks a touch's reach before
    /// an accept starts it).
    pub fn offered(&self, offer: Id) -> Option<(&ActivityKind, Id)> {
        let o = self.offers.open.get(&offer)?;
        Some((self.kinds.get(&o.kind)?, o.asker))
    }

    /// The asker's role in `offer` and the one an acceptor takes, while it is open: a pair's members in order.
    pub fn offered_roles(&self, offer: Id) -> Option<[&Name; 2]> {
        let o = self.offers.open.get(&offer)?;
        Some([&o.role, &o.other])
    }

    fn answerable(&self, offer: Id, body: Id, now: Micros) -> R<Open> {
        if self.offers.withdrawn.contains(&offer) {
            return refuse(
                "kind-withdrawn",
                format!(
                    "{} ended: its kind was withdrawn (a creator undid its definition)",
                    show(offer)
                ),
            );
        }
        let Some(o) = self.offers.open.get(&offer) else {
            return refuse("offer-missing", show(offer));
        };
        // Withdrawn at a commit earlier in this tick, its offers not yet ended ([`Activities::end_withdrawn_offers`]).
        if self.withdrawn.contains(&o.kind) {
            return refuse(
                "kind-withdrawn",
                format!(
                    "{} ended: its kind was withdrawn (a creator undid its definition)",
                    show(offer)
                ),
            );
        }
        if !o.asked.contains(&body) {
            return refuse("not-asked", show(body));
        }
        if o.answered.contains(&body) {
            return refuse("offer-answered", show(body));
        }
        if now >= o.expires {
            return refuse("offer-expired", show(offer));
        }
        if o.given.is_none() && !o.taken && !self.live.contains_key(&offer) {
            return refuse("offer-withdrawn", show(offer));
        }
        Ok(o.clone())
    }

    /// `ask.soul`, asked with `body`, accepts `offer` in time: its pair with the asker, the offer's own node for the
    /// first to accept and a new one for each after, expiring after the kind's `proposal_lasts`. The pair waits its
    /// turn behind the asker's earlier pairs and starts when both bodies are free, perhaps now. Returns the pair's
    /// activity. `offer-missing`, `not-asked`, `offer-answered`, `offer-expired`, `offer-withdrawn`.
    #[allow(clippy::too_many_arguments)]
    pub fn accept(
        &mut self,
        tree: &mut Tree,
        mint: &mut Minter,
        c: &mut Controller,
        due: &mut DueList,
        ask: Ask,
        body: Id,
        offer: Id,
    ) -> R<Id> {
        let o = self.answerable(offer, body, ask.at)?;
        if let Some(thing) = o.given {
            return self.give(tree, mint, c, due, ask, body, offer, &o, thing);
        }
        let k = &self.kinds[&o.kind];
        if o.taken && k.most > 2 {
            return self.join_offer(tree, mint, c, due, ask, body, offer, &o);
        }
        let expires = ask.at.saturating_add(k.proposal_lasts);
        let revision = k.revision;
        let first = !o.taken;
        let link = minted(mint)?;
        let me = Member {
            role: o.other.clone(),
            body,
            soul: ask.soul,
            link,
            intent: ask.intent,
        };
        let joins = |pair: Id| Change::Link {
            link,
            ty: name(MEMBER),
            ends: [body, pair],
            owner: End::Second,
            audience: o.audience,
        };
        let (pair, node, changes) = if first {
            let mut node = self.live[&offer].node.clone();
            node.members.push(me);
            node.expires = expires;
            let mut changes = vec![joins(offer)];
            changes.extend(self.members_set(&o.kind, offer, &mut node));
            changes.push(Change::Set {
                node: offer,
                field: F_EXPIRES,
                to: at(expires),
                by: None,
            });
            (offer, node, changes)
        } else {
            let (pair, asker_link) = (minted(mint)?, minted(mint)?);
            let mut node = Node {
                revision,
                state: State::Proposed,
                expires,
                pairs: Vec::new(),
                members: vec![
                    Member {
                        role: o.role.clone(),
                        body: o.asker,
                        soul: o.asker_soul,
                        link: asker_link,
                        intent: o.intent,
                    },
                    me,
                ],
            };
            self.pair(&o.kind, &mut node);
            let changes = vec![
                create(&self.rules, pair, &o.kind, o.place, o.audience, &node),
                Change::Link {
                    link: asker_link,
                    ty: name(MEMBER),
                    ends: [o.asker, pair],
                    owner: End::Second,
                    audience: o.audience,
                },
                joins(pair),
            ];
            (pair, node, changes)
        };
        // B10: the role links of the pair's members on the activity's thing (the asker's is there already).
        let mut bound: Vec<Bound> = Vec::new();
        for m in &node.members {
            bound.extend(self.role_link(tree, mint, &o.kind, o.place, m)?);
        }
        let renewed = self.renewed(offer, &o, body, ask.at);
        let mut fields = BTreeMap::from([(1, offer.to_value())]);
        if let Some(to) = renewed {
            fields.insert(2, at(to));
        }
        let sequence = self.next;
        let by = (ask.at, Actor::Soul(ask.soul), Cause::Intent(ask.intent));
        self.emit_with(
            tree,
            if first { offer } else { o.place },
            o.audience,
            by,
            "souls:activity-joined",
            fields,
            changes,
            bound,
        )?;
        let bound = self.binds(tree, &o.kind, o.place);
        self.live
            .entry(pair)
            .and_modify(|l| l.node = node.clone())
            .or_insert_with(|| Live {
                kind: o.kind.clone(),
                audience: o.audience,
                node,
                drivers: BTreeMap::new(),
                moves: BTreeMap::new(),
                bound,
                under: o.place,
            });
        if let Some(open) = self.offers.open.get_mut(&offer) {
            open.answered.insert(body);
            open.taken = true;
        }
        if let Some(to) = renewed {
            self.renew(due, offer, to)?;
        }
        let timer = minted(mint)?;
        due.set(Timer {
            node: body,
            id: timer,
            due: expires,
            name: name(PAIR_TIMER),
        })?;
        self.offers.timers.insert(timer, pair);
        self.offers.pairs.insert(
            pair,
            Pair {
                offer,
                asker: o.asker,
                body,
                soul: ask.soul,
                intent: ask.intent,
                expires,
                timer,
                sequence,
            },
        );
        self.offers
            .queues
            .entry(o.asker)
            .or_default()
            .push_back(pair);
        self.advance(tree, c, due, body, ask.at);
        Ok(pair)
    }

    /// A later accept of an offer whose kind takes more than two (0.134 T3: a dance, offered to several): `body`
    /// joins the offer's own activity in the role [`ActivityKind::next_role`] gives, its role's claims taken now if it
    /// has started (else at its start, with every member's). Returns the activity. `activity-full`, `already-member`,
    /// `body-in-activity`, T9's refusals by name.
    #[allow(clippy::too_many_arguments)]
    fn join_offer(
        &mut self,
        tree: &mut Tree,
        mint: &mut Minter,
        c: &mut Controller,
        due: &mut DueList,
        ask: Ask,
        body: Id,
        offer: Id,
        o: &Open,
    ) -> R<Id> {
        let k = &self.kinds[&o.kind];
        let Some(l) = self.live.get(&offer) else {
            return refuse("offer-withdrawn", show(offer));
        };
        if l.node.members.len() >= k.most {
            return refuse(
                "activity-full",
                format!("{}: {} members", show(offer), k.most),
            );
        }
        if l.node.members.iter().any(|m| m.body == body) {
            return refuse("already-member", show(body));
        }
        let link = minted(mint)?;
        // #6373: each later accept takes the role one more member would.
        let held = |r: &Name| l.node.members.iter().filter(|m| m.role == *r).count();
        let Some(role) = k.next_role(held).map(|r| r.name.clone()) else {
            return refuse(
                "activity-full",
                format!("{}: {} members", show(offer), l.node.members.len()),
            );
        };
        let me = Member {
            role,
            body,
            soul: ask.soul,
            link,
            intent: ask.intent,
        };
        // B10: its role link on the activity's thing, refused (`role-taken`) before anything is claimed.
        let bound: Vec<Bound> = self
            .role_link(tree, mint, &o.kind, o.place, &me)?
            .into_iter()
            .collect();
        let mut node = l.node.clone();
        let driver = self.claim_joiner(c, offer, body, &me.role)?;
        node.members.push(me);
        let mut changes = vec![Change::Link {
            link,
            ty: name(MEMBER),
            ends: [body, offer],
            owner: End::Second,
            audience: o.audience,
        }];
        changes.extend(self.members_set(&o.kind, offer, &mut node));
        let mut fields = BTreeMap::from([(1, offer.to_value())]);
        // The crew is still forming: its node, not started yet, holds the offer's renewed lapse as its expiry.
        let renewed = self.renewed(offer, o, body, ask.at);
        if let Some(to) = renewed {
            if node.state == State::Proposed {
                node.expires = to;
                changes.push(Change::Set {
                    node: offer,
                    field: F_EXPIRES,
                    to: at(to),
                    by: None,
                });
            }
            fields.insert(2, at(to));
        }
        let by = (ask.at, Actor::Soul(ask.soul), Cause::Intent(ask.intent));
        if let Err(r) = self.emit_with(
            tree,
            offer,
            o.audience,
            by,
            "souls:activity-joined",
            fields,
            changes,
            bound,
        ) {
            if let Some(d) = driver {
                let _ = c.release(body, d);
            }
            return Err(r);
        }
        if let Some(l) = self.live.get_mut(&offer) {
            l.node = node;
        }
        // 0.135 G3: one who joins a started activity takes its place too; #423: its members face their new middle.
        self.seat_joiner(offer, body, driver);
        if let Some(open) = self.offers.open.get_mut(&offer) {
            open.answered.insert(body);
        }
        if let Some(to) = renewed {
            self.renew(due, offer, to)?;
            // Its first pair, still waiting for a body held elsewhere, waits as long as the crew forms.
            if let Some(p) = self.offers.pairs.get_mut(&offer)
                && to > p.expires
            {
                due.cancel((p.expires, p.timer));
                due.set(Timer {
                    node: p.body,
                    id: p.timer,
                    due: to,
                    name: name(PAIR_TIMER),
                })?;
                p.expires = to;
            }
        }
        // #6373: a role a later accept takes may be one the start needs (a game of three, each one): its pair, still
        // waiting, starts now if it can.
        if self
            .live
            .get(&offer)
            .is_some_and(|l| l.node.state == State::Proposed)
        {
            self.advance(tree, c, due, body, ask.at);
        }
        Ok(offer)
    }

    /// The lapse an accept by `body` at `now` renews `offer` (open as `o`) to, when its kind takes more than two, the
    /// accept leaves a place in its activity and some other body asked has still to answer: the kind's
    /// `proposal_lasts` from now, never past [`OPEN_MOST`] of them from the offer, never earlier than it was. None when
    /// `body` is the last to answer or fills the activity (nothing is left to wait for), or the kind is a pair's.
    fn renewed(&self, offer: Id, o: &Open, body: Id, now: Micros) -> Option<Micros> {
        let k = self.kinds.get(&o.kind)?;
        let lasts = k.proposal_lasts;
        // Only a group forms from several accepts; a pair kind's offer to several makes a pair of each.
        let room = self
            .live
            .get(&offer)
            .is_some_and(|l| l.node.members.len() + 1 < k.most);
        let waiting = k.most > 2
            && room
            && o.asked
                .iter()
                .any(|b| *b != body && !o.answered.contains(b));
        let latest = o.made.saturating_add(lasts.saturating_mul(OPEN_MOST));
        waiting.then(|| now.saturating_add(lasts).min(latest).max(o.expires))
    }

    /// Moves `offer`'s lapse to `to` when that is later: its timer cancelled and set again under its own id.
    fn renew(&mut self, due: &mut DueList, offer: Id, to: Micros) -> R<()> {
        let Some(o) = self.offers.open.get_mut(&offer) else {
            return Ok(());
        };
        if to <= o.expires {
            return Ok(());
        }
        due.cancel((o.expires, o.timer));
        due.set(Timer {
            node: o.asker,
            id: o.timer,
            due: to,
            name: name(OFFER_TIMER),
        })?;
        o.expires = to;
        Ok(())
    }

    /// A give's accept (see the module's notes): the thing from the asker's hand to a free hand of `body`, then the
    /// offer's node ended with [`GIVEN`]. Returns the offer. `give.not-held`, `give.too-far`, `give.no-free-hand`.
    #[allow(clippy::too_many_arguments)]
    fn give(
        &mut self,
        tree: &mut Tree,
        mint: &mut Minter,
        c: &Controller,
        due: &mut DueList,
        ask: Ask,
        body: Id,
        offer: Id,
        o: &Open,
        thing: Id,
    ) -> R<Id> {
        if holder(tree, thing) != Some(o.asker) {
            return refuse(
                "give.not-held",
                format!("{} no longer holds {}", show(o.asker), show(thing)),
            );
        }
        // The square of the distance between the two on the ground plane, µm²: on one floor, or the taker seated in a
        // slot of a thing on the floor the giver stands on (its place carried down by the poses between).
        let apart = match (standing(tree, o.asker), standing(tree, body)) {
            (Some((fa, pa)), Some((fb, pb))) if fa == fb => Some((pa, pb)),
            (Some((fa, pa)), Some((thing, _))) if seated(tree, body) && !seated(tree, o.asker) => {
                standing(tree, thing)
                    .filter(|(floor, _)| *floor == fa && !seated(tree, thing))
                    .and_then(|_| on_floor(tree, body, fa))
                    .map(|pb| (pa, pb))
            }
            _ => None,
        }
        .map(|(pa, pb)| {
            let (dx, dz) = (i128::from(pa.x - pb.x), i128::from(pa.z - pb.z));
            dx * dx + dz * dz
        });
        let reach = i128::from(GIVE_REACH) * i128::from(GIVE_REACH);
        if apart.is_none_or(|d| d > reach) {
            return refuse(
                "give.too-far",
                match apart {
                    Some(d) => format!(
                        "{} is {} m away; a give reaches {} m",
                        show(body),
                        metres(d),
                        metres(reach)
                    ),
                    None => format!(
                        "{} is not on the floor {} stands on; a give reaches {} m",
                        show(body),
                        show(o.asker),
                        metres(reach)
                    ),
                },
            );
        }
        let all = c
            .claims(body)
            .map(|b| hands(b.family()))
            .unwrap_or_default();
        // #8800: a hand on a crew's load is not free.
        let on = on_load(tree, body);
        let mut free = free_hands(tree, &self.rules, body, &all);
        free.truncate(free.len().saturating_sub(on.map_or(0, |o| o.hands)));
        let (kind, audience) = tree
            .handle(thing)
            .and_then(|h| tree.node(h))
            .map(|n| (n.kind().as_str().to_owned(), n.audience()))
            .ok_or_else(|| Refusal {
                name: "give.not-held",
                detail: format!("{} is gone", show(thing)),
            })?;
        let needs = usize::from(occupies(&self.rules, &kind).unwrap_or(1).max(1));
        let Some(hand) = free.first().filter(|_| free.len() >= needs) else {
            return refuse(
                "give.no-free-hand",
                on.map_or_else(
                    || format!("{} has no free hand", show(body)),
                    |o| hands_on_load(body, o).detail,
                ),
            );
        };
        let to = Frame {
            node: body,
            slot: Some(hand.slot),
        };
        let moved = transfer(&self.header, thing, audience, to, minted(mint)?);
        let fields = BTreeMap::from([
            (1, offer.to_value()),
            (2, thing.to_value()),
            (3, o.asker.to_value()),
            (4, body.to_value()),
        ]);
        let changes = self.withdraw(offer);
        let by = (ask.at, Actor::Soul(ask.soul), Cause::Intent(ask.intent));
        let node = if self.live.contains_key(&offer) {
            offer
        } else {
            o.place
        };
        // The thing first, as a hand's take is written (its own part: the public stream reads a transfer that way),
        // then the offer's end with the event, as a decline ends it. Every check is made before either is written.
        self.emit_part(tree, by, moved.to_vec())?;
        self.emit(tree, node, o.audience, by, GIVEN, fields, changes)?;
        self.live.remove(&offer);
        self.offers.open.remove(&offer);
        self.offers.timers.remove(&o.timer);
        due.cancel((o.expires, o.timer));
        Ok(offer)
    }

    /// `ask.soul`, asked with `body`, declines `offer`: `souls:offer-declined`, addressed to the asker. When every body
    /// asked has answered and none accepted, the offer ends in the same effect. Refused as [`Activities::accept`].
    pub fn decline(
        &mut self,
        tree: &mut Tree,
        due: &mut DueList,
        ask: Ask,
        body: Id,
        offer: Id,
    ) -> R<()> {
        let o = self.answerable(offer, body, ask.at)?;
        let ended = !o.taken && o.answered.len() + 1 == o.asked.len();
        let (changes, bound) = match ended {
            true => (self.withdraw(offer), self.role_unlinks(tree, offer)),
            false => (Vec::new(), Vec::new()),
        };
        let fields = BTreeMap::from([
            (1, offer.to_value()),
            (2, o.asker.to_value()),
            (3, ids([&body])),
        ]);
        let node = if self.live.contains_key(&offer) {
            offer
        } else {
            o.place
        };
        let by = (ask.at, Actor::Soul(ask.soul), Cause::Intent(ask.intent));
        self.emit_with(
            tree,
            node,
            o.audience,
            by,
            OFFER_DECLINED,
            fields,
            changes,
            bound,
        )?;
        if ended {
            self.live.remove(&offer);
            self.offers.open.remove(&offer);
            self.offers.timers.remove(&o.timer);
            due.cancel((o.expires, o.timer));
        } else if let Some(open) = self.offers.open.get_mut(&offer) {
            open.answered.insert(body);
        }
        Ok(())
    }

    /// The changes that end an offer's node while only its asker is in it.
    fn withdraw(&self, offer: Id) -> Vec<Change> {
        let Some(l) = self.live.get(&offer) else {
            return Vec::new();
        };
        let mut out: Vec<Change> = l
            .node
            .members
            .iter()
            .map(|m| Change::Unlink { link: m.link })
            .collect();
        out.push(Change::Remove { node: offer });
        out
    }

    /// Runs a timer the due list handed back: `None` when it is not an offer's or a waiting pair's. An offer's lapse
    /// writes `souls:offer-lapsed` naming the bodies that did not answer, addressed to the asker, and ends the offer's
    /// node if nobody accepted. A pair's lapse, when it has not started, ends its node the same way, and the asker's
    /// next pair may start.
    pub fn lapse(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        due: &mut DueList,
        t: &Timer,
    ) -> Option<R<()>> {
        let pair = match t.name.as_str() {
            OFFER_TIMER => false,
            PAIR_TIMER => true,
            _ => return None,
        };
        let target = self.offers.timers.remove(&t.id)?;
        Some(if pair {
            self.lapse_pair(tree, c, due, target, t.due)
        } else {
            self.lapse_offer(tree, target, t.due)
        })
    }

    /// #7343: whether an open offer of a withdrawn kind is still to be ended ([`Activities::end_withdrawn_offers`]).
    pub fn offers_withdrawing(&self) -> bool {
        self.offers
            .open
            .values()
            .any(|o| self.withdrawn.contains(&o.kind))
    }

    /// #7343: each open offer of a withdrawn kind ends now, not at its lapse: no answer to it is taken again (refused
    /// `kind-withdrawn`), so neither a give nor a later accept's new pair is made of a kind the world no longer knows.
    /// One with its own node still live is told by that node's end ([`Activities::end_withdrawn`]); any other is told
    /// here, at its place, by the world: `souls:activity-ended` why [`super::KIND_WITHDRAWN`].
    pub fn end_withdrawn_offers(&mut self, tree: &mut Tree, due: &mut DueList, at: Micros) {
        let ended: Vec<Id> = self
            .offers
            .open
            .iter()
            .filter(|(_, o)| self.withdrawn.contains(&o.kind))
            .map(|(id, _)| *id)
            .collect();
        for offer in ended {
            let Some(o) = self.offers.open.remove(&offer) else {
                continue;
            };
            self.offers.timers.remove(&o.timer);
            due.cancel((o.expires, o.timer));
            self.offers.withdrawn.insert(offer);
            if self.live.contains_key(&offer) {
                continue;
            }
            let fields = BTreeMap::from([
                (1, offer.to_value()),
                (2, Value::Text(name(super::KIND_WITHDRAWN))),
            ]);
            let by = (at, Actor::World, Cause::World);
            if let Err(r) = self.emit(
                tree,
                o.place,
                o.audience,
                by,
                super::ENDED,
                fields,
                Vec::new(),
            ) {
                eprintln!("a withdrawn offer's end was not told: {r}");
            }
        }
    }

    fn lapse_offer(&mut self, tree: &mut Tree, offer: Id, now: Micros) -> R<()> {
        let Some(o) = self.offers.open.remove(&offer) else {
            return Ok(());
        };
        let unanswered: Vec<&Id> = o.asked.difference(&o.answered).collect();
        let ended = !o.taken && self.live.contains_key(&offer);
        let (changes, bound) = match ended {
            true => (self.withdraw(offer), self.role_unlinks(tree, offer)),
            false => (Vec::new(), Vec::new()),
        };
        if unanswered.is_empty() && changes.is_empty() {
            return Ok(());
        }
        let fields = BTreeMap::from([
            (1, offer.to_value()),
            (2, o.asker.to_value()),
            (3, ids(unanswered)),
        ]);
        let node = if self.live.contains_key(&offer) {
            offer
        } else {
            o.place
        };
        let by = (now, Actor::World, Cause::Effect(o.sequence));
        self.emit_with(
            tree,
            node,
            o.audience,
            by,
            OFFER_LAPSED,
            fields,
            changes,
            bound,
        )?;
        if ended {
            self.live.remove(&offer);
        }
        Ok(())
    }

    fn lapse_pair(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        due: &mut DueList,
        pair: Id,
        now: Micros,
    ) -> R<()> {
        let Some(p) = self.offers.pairs.remove(&pair) else {
            return Ok(());
        };
        self.offers.why.remove(&pair);
        if let Some(q) = self.offers.queues.get_mut(&p.asker) {
            q.retain(|x| *x != pair);
        }
        let waiting = self
            .live
            .get(&pair)
            .is_some_and(|l| l.node.state == State::Proposed);
        if waiting {
            let l = &self.live[&pair];
            let audience = l.audience;
            // Each who accepted and waited is let go and told: the pair's acceptor, and a crew's later joiners.
            let waited: Vec<&Id> = l
                .node
                .members
                .iter()
                .map(|m| &m.body)
                .filter(|b| **b != p.asker)
                .collect();
            let fields = BTreeMap::from([
                (1, p.offer.to_value()),
                (2, p.asker.to_value()),
                (3, ids(waited)),
                (4, pair.to_value()),
            ]);
            let changes = self.withdraw(pair);
            let bound = self.role_unlinks(tree, pair);
            let by = (now, Actor::World, Cause::Effect(p.sequence));
            self.emit_with(
                tree,
                pair,
                audience,
                by,
                OFFER_LAPSED,
                fields,
                changes,
                bound,
            )?;
            self.live.remove(&pair);
        }
        self.advance(tree, c, due, p.asker, now);
        Ok(())
    }

    /// Starts the waiting pairs that `body` is in, in order of arrival, while their bodies are free: as a pair's own
    /// body or as any member joined to it (a crew's side, 0.135 C5). A pair whose start is refused waits on, its
    /// refusal kept to be said ([`Activities::unstarted_why`]), until its turn comes again or its own expiry. A pair
    /// no longer waiting (gone, or started another way) holds no one's queue up.
    pub(super) fn advance(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        due: &mut DueList,
        body: Id,
        now: Micros,
    ) {
        let mut askers: BTreeSet<Id> = self
            .offers
            .pairs
            .iter()
            .filter(|(pair, p)| {
                p.body == body
                    || self
                        .live
                        .get(pair)
                        .is_some_and(|l| l.node.members.iter().any(|m| m.body == body))
            })
            .map(|(_, p)| p.asker)
            .collect();
        askers.insert(body);
        for asker in askers {
            while let Some(pair) = self
                .offers
                .queues
                .get(&asker)
                .and_then(|q| q.front().copied())
            {
                let started = match self.offers.pairs.get(&pair) {
                    None => true,
                    Some(_) if self.started(pair) => true,
                    Some(p) => {
                        let ask = Ask {
                            soul: p.soul,
                            intent: p.intent,
                            at: now,
                        };
                        match self.start(tree, c, ask, pair) {
                            Ok(()) => true,
                            Err(r) => {
                                self.offers.why.insert(pair, r);
                                false
                            }
                        }
                    }
                };
                if !started {
                    break;
                }
                if let Some(q) = self.offers.queues.get_mut(&asker) {
                    q.pop_front();
                }
                self.offers.why.remove(&pair);
                if let Some(p) = self.offers.pairs.remove(&pair) {
                    self.offers.timers.remove(&p.timer);
                    due.cancel((p.expires, p.timer));
                }
            }
        }
    }
}

/// The body (or node) whose slot `thing` is in: what holds it.
fn holder(tree: &Tree, thing: Id) -> Option<Id> {
    tree.handle(thing)
        .and_then(|h| tree.node(h))
        .filter(|n| n.slot().is_some())
        .and_then(|n| n.parent())
}

/// Whether `body` (a body, or a thing) is in a slot of a thing (seated or lying, or held), not standing on a floor.
fn seated(tree: &Tree, body: Id) -> bool {
    tree.handle(body)
        .and_then(|h| tree.node(h))
        .is_some_and(|n| n.slot().is_some())
}

/// Where `body` is in the frame of `floor`, an ancestor of it: the poses between carried down, a slot's point included
/// (`ground::scene::xform_to`, as sight carries a seated body). `None` when `floor` is not above it. A give reads it
/// only for a seat standing right on the giver's floor, never one on a floor above or below it.
fn on_floor(tree: &Tree, body: Id, floor: Id) -> Option<replica::pose::Vec3> {
    let x = crate::ground::scene::xform_to(tree, tree.handle(body)?, tree.handle(floor)?).ok()?;
    x.point(replica::pose::Vec3::ZERO).ok()
}

/// A distance from its square in µm², in metres to one decimal (`1.9`), by whole numbers.
fn metres(square: i128) -> String {
    let dm = (u128::try_from(square).unwrap_or(0).isqrt() + 50_000) / 100_000;
    format!("{}.{}", dm / 10, dm % 10)
}

/// The floor (its parent) a body stands on, and where on it.
fn standing(tree: &Tree, body: Id) -> Option<(Id, replica::pose::Vec3)> {
    let n = tree.handle(body).and_then(|h| tree.node(h))?;
    Some((n.parent()?, n.place()?.position))
}

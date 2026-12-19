//! #8854: a played card is in one place. On the card table's served world (`table_leave.rs`: content's table and hand,
//! read as written) the pack, the pile and every hand add up to 52 cards after every part of the world's log, so no
//! step writes one end of a move without the other: over a round, a player who leaves in the middle by the table's own
//! leave or by rising, one who comes in late, a deal after the round, a hand played empty and drawn again, and a
//! restart. `cargo test -p worldd --test acts played_card -- --nocapture`.
use super::table_leave::{Game, held_by, holders, member};
use super::*;

/// How many cards `node` holds (the count's number, 28, is the same on the table and on a hand), `or` with none said.
fn count(r: &Replica, node: Id, field: u64, or: i64) -> i64 {
    let t = r.tree();
    match t
        .handle(node)
        .and_then(|h| t.node(h))
        .expect("the thing")
        .fields()
        .get(&field)
    {
        Some(Value::Uint(n)) => i64::try_from(*n).unwrap(),
        None => or,
        other => panic!("a count: {other:?}"),
    }
}

/// The cards in the pack, on the pile, and in each player's hand (none held: none).
fn cards(r: &Replica) -> (i64, i64, [i64; 3]) {
    let hand = |k| {
        held_by(r, member(k))
            .into_iter()
            .map(|h| count(r, h, 28, 0))
            .sum()
    };
    (
        count(r, wheel(), 28, 52),
        count(r, wheel(), 30, 0),
        [hand(0), hand(1), hand(2)],
    )
}

/// Every card is somewhere, once, after every part of the log read again from the start.
fn all_there(g: &Game, what: &str) {
    for (n, (pack, pile, hands)) in g.after_each_part(cards).into_iter().enumerate() {
        assert_eq!(
            pack + pile + hands.iter().sum::<i64>(),
            52,
            "{what}: after part {n}: pack {pack}, pile {pile}, hands {hands:?}"
        );
    }
}

/// A round with a player who leaves in the middle (by the table's own `leave`, then by rising), one who comes in late, the
/// pile taken and a new deal.
#[test]
fn i8854_pack_pile_and_hands_add_up_after_every_step_also_when_a_player_leaves_or_comes_late() {
    for how in ["leave", "rise"] {
        let mut g = Game::empty(false);
        g.ok(0, "test:sit_in", 200);
        g.ok(1, "test:sit_in", 200);
        assert_eq!(cards(&g.now()), (42, 0, [5, 5, 0]), "{how}: two dealt in");
        g.ok(0, "test:deal", 20);
        g.ok(0, "test:play_card", 60);
        assert_eq!(cards(&g.now()), (42, 1, [4, 5, 0]), "{how}: one played");
        // The third comes in late, after the first card.
        g.ok(2, "test:sit_in", 200);
        g.ok(1, "test:play_card", 60);
        assert_eq!(cards(&g.now()), (37, 2, [4, 4, 5]), "{how}: one late");
        // The second leaves in the middle: its four go back to the pack, its card stays on the pile.
        if how == "leave" {
            g.ok(1, "test:leave", 200);
        } else {
            g.rise(&[1]);
        }
        assert!(held_by(&g.now(), member(1)).is_empty(), "{how}: no hand");
        assert_eq!(cards(&g.now()), (41, 2, [4, 0, 5]), "{how}: one left");
        let turn = holders(&g.now(), ":turn")[0];
        g.ok(turn, "test:play_card", 60);
        g.ok(2 - turn, "test:play_card", 60);
        assert_eq!(cards(&g.now()), (41, 4, [3, 0, 4]), "{how}: the trick");
        g.ok(2 - turn, "test:take_the_pile", 20);
        g.ok(2, "test:deal", 20);
        assert_eq!(cards(&g.now()), (45, 0, [3, 0, 4]), "{how}: a new round");
        all_there(&g, how);
        g.world.stop();
    }
}

/// The world stops in the middle of a round and starts on its own log: every card is where it was, and the round goes on.
#[test]
fn i8854_a_restart_in_the_middle_of_a_round_loses_and_doubles_no_card() {
    let mut g = Game::new(false);
    g.ok(0, "test:deal", 20);
    g.ok(0, "test:play_card", 60);
    assert_eq!(cards(&g.now()), (37, 1, [4, 5, 5]));
    g = g.reopen();
    g.ok(1, "test:play_card", 60);
    assert_eq!(cards(&g.now()), (37, 2, [4, 4, 5]));
    g.rise(&[1]);
    assert_eq!(cards(&g.now()), (41, 2, [4, 0, 5]));
    g = g.reopen();
    assert_eq!(cards(&g.now()), (41, 2, [4, 0, 5]), "the leave, replayed");
    all_there(&g, "restart");
    g.world.stop();
}

/// A player alone plays its five cards (a round is four): its hand is empty, so a sixth is refused and nothing is
/// written; it draws a new hand of five, never while it still holds a card.
#[test]
fn i8854_an_empty_hand_plays_nothing_and_draws_five() {
    let mut g = Game::empty(false);
    g.ok(0, "test:sit_in", 200);
    g.ok(0, "test:deal", 20);
    let refused = |g: &mut Game, verb: &str| {
        let was = cards(&g.now());
        let a = g.all(vec![(0, verb, Some(wheel()), BTreeMap::new())], 60);
        assert!(a[0].is_err(), "{verb}: {a:?}");
        assert_eq!(cards(&g.now()), was, "{verb}: nothing moved");
    };
    for _ in 0..4 {
        g.ok(0, "test:play_card", 60);
    }
    refused(&mut g, "test:draw_a_hand");
    g.ok(0, "test:take_the_pile", 20);
    g.ok(0, "test:deal", 20);
    g.ok(0, "test:play_card", 60);
    assert_eq!(cards(&g.now()), (51, 1, [0, 0, 0]));
    refused(&mut g, "test:play_card");
    g.ok(0, "test:draw_a_hand", 20);
    assert_eq!(cards(&g.now()), (46, 1, [5, 0, 0]));
    g.ok(0, "test:play_card", 60);
    all_there(&g, "one player");
    g.world.stop();
}

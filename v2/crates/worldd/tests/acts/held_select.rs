//! #7638: a thing argument left out whose selector takes what the actor holds (`in: held`), with no kind or with a
//! list of kinds, is bound through the served act path: a Soul holding the vessel stows it without naming it, and one
//! holding nothing is refused `thing.none-selected`, never `arg-missing`.
//!
//! #8185: that refusal says what the selector looked for and where, and the next step: never the argument's name
//! alone.
use super::*;

fn stows(form: &str, tag: &str, said: &str) {
    let (run, mut a, _) = serve(tag);
    let empty = a.act(form, Some(rack()), BTreeMap::new());
    println!("#7638 {form} holding nothing: {empty:?} {:?}", a.detail());
    assert_eq!(
        empty,
        Err("thing.none-selected".to_owned()),
        "{form}: nothing held to stow"
    );
    assert_eq!(
        a.detail().as_deref(),
        Some(said),
        "{form}: what it looked for, where, and what next"
    );
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("a takes the vessel");
    let stowed = a.act(form, Some(rack()), BTreeMap::new());
    println!("#7638 {form}: {stowed:?} {:?}", a.detail());
    stowed.expect("the vessel it holds is stowed");
    assert_eq!(
        parent(&run.replay(), vessel()),
        (Some(rack()), Some(1)),
        "{form}: in the rack's slot"
    );
    run.stop();
}

#[test]
fn i7638_what_the_actor_holds_is_stowed_without_naming_it() {
    stows(
        "test:stow",
        "i7638a",
        "item: a thing in hand: none; next: take one first",
    );
}

#[test]
fn i7638_what_the_actor_holds_of_a_list_of_kinds_is_stowed_without_naming_it() {
    stows(
        "test:stow_listed",
        "i7638b",
        "item: a test:none or test:vessel in hand: none; next: take one first",
    );
}

/// #8185, the postbox's `post` with no letter in hand or near: refused naming the letter's kind and "in hand", with
/// the next step.
#[test]
fn i8185_a_post_with_no_letter_names_the_letter_kind_and_in_hand() {
    let (run, mut a, _) = serve("i8185");
    let posted = a.act("test:post", Some(rack()), BTreeMap::new());
    println!("#8185 post with no letter: {posted:?} {:?}", a.detail());
    assert_eq!(posted, Err("thing.none-selected".to_owned()));
    assert_eq!(
        a.detail().as_deref(),
        Some(
            "letter: a test:letter in hand or within 20 m: none; next: take one, or stand within 20 m of one"
        )
    );
    run.stop();
}

//! #7638: a thing argument left out whose selector takes what the actor holds (`in: held`), with no kind or with a
//! list of kinds, is bound through the served act path: a Soul holding the vessel stows it without naming it, and one
//! holding nothing is refused `thing.none-selected`, never `arg-missing`.
use super::*;

fn stows(form: &str, tag: &str) {
    let (run, mut a, _) = serve(tag);
    let empty = a.act(form, Some(rack()), BTreeMap::new());
    println!("#7638 {form} holding nothing: {empty:?} {:?}", a.detail());
    assert_eq!(
        empty,
        Err("thing.none-selected".to_owned()),
        "{form}: nothing held to stow"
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
    stows("test:stow", "i7638a");
}

#[test]
fn i7638_what_the_actor_holds_of_a_list_of_kinds_is_stowed_without_naming_it() {
    stows("test:stow_listed", "i7638b");
}

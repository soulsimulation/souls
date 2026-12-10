//! F1's checks on a fake host (#2766): every entry in `kinds/` binds its forms and runs them through to a named end;
//! a passed deadline ends a run by name; an old timer changes nothing; a malformed or unknown step is refused by name.
//! No kind is named here: each check runs over the folder's files.

use std::collections::BTreeMap;
use std::path::Path;

use replica::effects::{Change, Event, Refusal};
use replica::encode::Name;
use replica::host::{Answer, Ask, Host, Progress, Seen};
use replica::ids::Id;
use replica::pose::{ControllerInput, Vec3, fixture};
use replica::rules::json::{Value, parse};
use replica::time::Micros;

use skills::form_runner::{Limits, Next, Runner, Step, Woke, bind};

/// Every entry in `kinds/`, with its forms' names.
fn entries() -> Vec<(Value, Vec<String>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/form_runner/kinds");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("the kinds folder")
        .map(|e| e.expect("an entry").path())
        .collect();
    files.sort();
    files
        .iter()
        .map(|f| {
            let v = parse(&std::fs::read_to_string(f).expect("read")).expect("JSON");
            let forms = v
                .get("forms")
                .and_then(Value::obj)
                .expect("forms")
                .iter()
                .map(|(k, _)| k.clone())
                .collect();
            (v, forms)
        })
        .collect()
}

fn body() -> Id {
    fixture(1)
}
const NODE: u64 = 2;

fn node() -> Id {
    fixture(NODE)
}

/// A host that records the runner's timers; the node stands at `at`.
#[derive(Default)]
struct Fake {
    now: Micros,
    at: Vec3,
    next: u8,
    timers: BTreeMap<Id, (Micros, Name)>,
    /// The node is in the body's hand (C25): the body is its parent.
    held: bool,
    /// Where the body stands, when a check walks it.
    me: Option<Vec3>,
}

impl Host for Fake {
    fn now(&self) -> Micros {
        self.now
    }
    fn body(&self) -> Id {
        body()
    }
    fn read(&self, n: Id) -> Option<Seen> {
        if n == body() {
            return self.me.map(|position| Seen {
                id: body(),
                kind: Name::new("test:body").expect("a name"),
                parent: None,
                position,
                fields: BTreeMap::new(),
            });
        }
        (n == node()).then(|| Seen {
            id: node(),
            kind: Name::new("test:node").expect("a name"),
            parent: self.held.then(body),
            position: self.at,
            fields: BTreeMap::new(),
        })
    }
    fn ask(&self, _: &Ask) -> Option<Answer> {
        None
    }
    fn set_timer(&mut self, after: Micros, name: Name) -> Id {
        self.next += 1;
        let id = fixture(100 + u64::from(self.next));
        self.timers.insert(id, (self.now + after, name));
        id
    }
    fn clear_timer(&mut self, timer: Id) {
        self.timers.remove(&timer);
    }
    fn draw(&mut self) -> u64 {
        0
    }
    fn control(&mut self, _: ControllerInput) {}
    fn cross(&mut self, _: Id, _: i64) {}
    fn emit(&mut self, _: Vec<Change>, _: Option<Event>) -> Result<(), Refusal> {
        Ok(())
    }
}

impl Fake {
    /// The one timer the runner holds.
    fn only(&self) -> (Id, Micros, String) {
        let [(id, (due, name))] = self.timers.iter().collect::<Vec<_>>()[..] else {
            panic!("one timer: {:?}", self.timers)
        };
        (*id, *due, name.as_str().to_owned())
    }
}

fn ended(n: &Next) -> Option<&str> {
    match n {
        Next::End(how) => Some(how.as_str()),
        _ => None,
    }
}

#[test]
fn a1_every_form_in_the_folder_binds_and_runs_to_done() {
    let all = entries();
    assert!(all.len() >= 2, "two kinds at least");
    for (entry, forms) in &all {
        let kind = entry.get("kind").and_then(Value::str).expect("a kind");
        for form in forms {
            let steps = bind(entry, form).expect("binds");
            println!("{kind} {form}: {steps:?}");
            let mut h = Fake {
                at: Vec3::new(4_000_000, 0, -3_000_000),
                ..Fake::default()
            };
            let mut r = Runner::new(steps.clone(), node(), Limits::default());
            let mut next = r.wake(&mut h, Woke::Start);
            let mut trail = Vec::new();
            for step in &steps {
                match (step, &next) {
                    (Step::WalkTo { at, .. }, Next::Walk(_)) => {
                        let (_, due, n) = h.only();
                        assert_eq!((due, n.as_str()), (60_000_000, "souls:form-deadline"));
                        assert_ne!(*at, Vec3::ZERO, "the stand point from data");
                        trail.push("walk");
                        next = r.wake(&mut h, Woke::Walked(Progress::Done));
                    }
                    (
                        Step::Move { name, .. },
                        Next::Move {
                            name: asked,
                            node: at,
                            ..
                        },
                    ) => {
                        assert_eq!((name, *at), (asked, node()));
                        trail.push("move");
                        next = r.wake(&mut h, Woke::Moved(Name::new("done").expect("n")));
                    }
                    (Step::Wait(us), Next::Sleep) => {
                        let (id, due, n) = h.only();
                        assert_eq!((due, n.as_str()), (*us, "souls:form-wait"));
                        // An old timer of another run wakes nothing.
                        assert!(matches!(
                            r.wake(&mut h, Woke::Timer(fixture(99))),
                            Next::Sleep
                        ));
                        trail.push("wait");
                        h.now = due;
                        h.timers.remove(&id);
                        next = r.wake(&mut h, Woke::Timer(id));
                    }
                    _ => panic!("{step:?} asked for the wrong thing"),
                }
            }
            println!("  {trail:?} -> {:?}", ended(&next));
            assert_eq!(ended(&next), Some("done"));
            assert!(h.timers.is_empty(), "no timer left behind");
            assert!(
                matches!(r.wake(&mut h, Woke::Start), Next::Sleep),
                "ended stays ended"
            );
        }
    }
}

#[test]
fn a3_a_passed_deadline_ends_the_run_by_name_and_so_does_a_failed_move() {
    for (entry, forms) in &entries() {
        for form in forms {
            let steps = bind(entry, form).expect("binds");
            let mut h = Fake::default();
            let mut r = Runner::new(steps.clone(), node(), Limits::default());
            assert!(matches!(r.wake(&mut h, Woke::Start), Next::Walk(_)));
            let (deadline, _, _) = h.only();
            // A move's end while walking is not the walk's: nothing.
            let late = r.wake(&mut h, Woke::Moved(Name::new("done").expect("n")));
            assert!(matches!(late, Next::Sleep));
            let next = r.wake(&mut h, Woke::Timer(deadline));
            assert_eq!(ended(&next), Some("deadline-passed"));
            // The run's own timer firing again after the end changes nothing.
            assert!(matches!(r.wake(&mut h, Woke::Timer(deadline)), Next::Sleep));

            let mut h = Fake::default();
            let mut r = Runner::new(steps, node(), Limits::default());
            r.wake(&mut h, Woke::Start);
            r.wake(&mut h, Woke::Walked(Progress::Done));
            let next = r.wake(&mut h, Woke::Moved(Name::new("out-of-reach").expect("n")));
            assert_eq!(ended(&next), Some("out-of-reach"));
            assert!(h.timers.is_empty(), "the deadline cleared at the end");
        }
    }
}

#[test]
fn a_malformed_or_unknown_step_is_refused_by_name_and_so_is_an_unknown_point() {
    let (entry, forms) = entries().remove(0);
    let form = &forms[0];
    let with = |steps: &str| {
        let text = entry
            .to_json()
            .replacen("\"steps\":[", &format!("\"steps\":[{steps},"), 1);
        parse(&text).expect("JSON")
    };
    for (steps, want) in [
        ("{\"step\":\"settle\"}", "step-malformed"),
        ("{\"step\":\"sit\",\"slot\":\"x\"}", "slot-unknown"),
        ("{\"step\":\"fly\"}", "step-unknown"),
        (
            "{\"step\":\"walk_to\",\"point\":\"nowhere\"}",
            "point-unknown",
        ),
        ("{\"step\":\"wait\",\"us\":0}", "step-malformed"),
    ] {
        let r = bind(&with(steps), form).expect_err("refused");
        println!("{steps}: {} ({})", r.name, r.detail);
        assert_eq!(r.name, want);
    }
    assert_eq!(
        bind(&entry, "no-such-form").expect_err("refused").name,
        "form-unknown"
    );
}

/// C27 (#3509): a `walk_to` naming a placed area (entry format section 16) walks to that area's `at_mm`; an area
/// with no place (`part`) is still `point-unknown`.
#[test]
fn c27_a_walk_to_naming_a_placed_area_walks_to_its_at_mm() {
    let entry = parse(
        r#"{"areas":{"shade":{"at_mm":[0,0,2500],"radius_mm":3000,"allows":{"stand":"on"}},
            "lid":{"part":"lid","forbids":["sit"]}},
            "forms":{"rest":{"steps":[{"step":"walk_to","point":"shade"}]},
                     "lean":{"steps":[{"step":"walk_to","point":"lid"}]}}}"#,
    )
    .expect("JSON");
    match &bind(&entry, "rest").expect("binds")[..] {
        [
            Step::WalkTo {
                point,
                at,
                on: None,
                ..
            },
        ] => {
            assert_eq!(point.as_str(), "shade");
            assert_eq!(*at, Vec3::new(0, 0, 2_500_000));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        bind(&entry, "lean").expect_err("refused").name,
        "point-unknown"
    );
}

/// C17 (#3453): a `sit` step binds to its slot (by name or by argument), lying where the slot's posture is `lie` or
/// the step is a `lie`; the form's `reparent` of the actor into that slot is the sit's own hand-off, not an effect;
/// and the runner asks the world to take the seat, waking at its contact (the effect's instant) and ending done.
#[test]
fn c17_a_sit_step_binds_its_slot_and_posture_and_runs_through_the_seat() {
    let entry = parse(
        r#"{"format":"souls-entry/1","kind":"t:x","points":{"p":{"role":"stand","at_mm":[0,0,500]}},
        "slots":{"a":{"admits":"body","posture":"sit","at_mm":[0,450,0],"stand":"p"},
                 "b":{"admits":"body","posture":"lie","at_mm":[0,500,0],"stand":"p"}},
        "forms":{
          "s":{"takes":{"seat":{"type":"slot"}},
               "steps":[{"step":"walk_to","point":{"arg":"seat"}},{"step":"sit","slot":{"arg":"seat"}}],
               "effects":[{"change":"reparent","what":"actor","into":{"arg":"seat"}}]},
          "n":{"steps":[{"step":"sit","slot":"a"}]},
          "l":{"steps":[{"step":"lie","slot":"a"}]}}}"#,
    )
    .expect("JSON");
    let slots = |n: u64| BTreeMap::from([("seat".to_owned(), n)]);
    let bound =
        skills::form_runner::bind_in(&entry, "s", &BTreeMap::new(), &slots(2)).expect("binds");
    assert_eq!(
        bound[1],
        Step::Sit {
            slot: 2,
            lie: true,
            stand: false,
            on: None,
        }
    );
    assert_eq!(
        skills::form_runner::bind_in(&entry, "s", &BTreeMap::new(), &slots(1)).unwrap()[1],
        Step::Sit {
            slot: 1,
            lie: false,
            stand: false,
            on: None,
        }
    );
    assert_eq!(
        bind(&entry, "n").unwrap(),
        vec![Step::Sit {
            slot: 1,
            lie: false,
            stand: false,
            on: None,
        }]
    );
    assert_eq!(
        bind(&entry, "l").unwrap(),
        vec![Step::Sit {
            slot: 1,
            lie: true,
            stand: false,
            on: None,
        }]
    );
    let effects = skills::form_runner::bind_effects_in(&entry, "s", &BTreeMap::new(), &slots(1))
        .expect("binds");
    assert!(effects.is_empty(), "the reparent is the sit's: {effects:?}");
    // The run: the seat asked for, the effect at contact, done when the sit ends done.
    let mut h = Fake::default();
    let mut r = Runner::new(bind(&entry, "n").unwrap(), node(), Limits::default());
    assert!(matches!(
        r.wake(&mut h, Woke::Start),
        Next::Sit {
            slot: 1,
            lie: false,
            ..
        }
    ));
    r.wake(&mut h, Woke::Contact);
    assert!(r.take_effect(), "the effect's instant is the sit's contact");
    let end = r.wake(&mut h, Woke::Moved(Name::new("done").unwrap()));
    assert_eq!(ended(&end), Some("done"));
}

/// C25 (#3496): every step shape binds. A form with no steps binds to none and its run lands its effects at once,
/// ending done. A slot named as a walk's point is walked to at its stand point (or the slot itself, with none). `rise`,
/// `settle` (sit or lie) and `use_held` bind; a walk to a thing argument walks to that node, and one not given is
/// refused `arg-missing`. The form's `reparent` of the actor to `here` is a rise's own hand-off, not an effect.
#[test]
fn c25_every_step_shape_binds() {
    let entry = parse(
        r#"{"format":"souls-entry/1","kind":"t:x","points":{"p":{"role":"stand","at_mm":[0,0,500]}},
        "slots":{"a":{"admits":"body","posture":"sit","at_mm":[0,450,0],"stand":"p"},
                 "top":{"admits":"body","at_mm":[0,900,0]}},
        "state":{"n":{"n":1,"type":"int","default":0,"min":0,"max":9}},
        "forms":{
          "none":{"steps":[],"effects":[{"change":"set","field":"n","to":1}]},
          "seat":{"steps":[{"step":"walk_to","point":"a"},{"step":"sit","slot":"a"},{"step":"rise"}],
                  "effects":[{"change":"reparent","what":"actor","into":"here"},{"change":"set","field":"n","to":2}]},
          "up":{"steps":[{"step":"walk_to","point":"top"}]},
          "rest":{"steps":[{"step":"settle","posture":"sit"},{"step":"settle","posture":"lie"},{"step":"rise"}]},
          "use":{"steps":[{"step":"use_held"}]},
          "go":{"takes":{"room":{"type":"thing"}},"steps":[{"step":"walk_to","point":{"arg":"room"}}]}}}"#,
    )
    .expect("JSON");
    assert_eq!(bind(&entry, "none").expect("binds"), vec![]);
    let seat = bind(&entry, "seat").expect("binds");
    assert_eq!(
        seat[0],
        Step::WalkTo {
            point: Name::new("a").unwrap(),
            at: Vec3::new(0, 0, 500_000),
            on: None,
            approach: false,
            face: None,
        }
    );
    assert_eq!(seat[2], Step::Rise);
    let effects = skills::form_runner::bind_effects(&entry, "seat").expect("binds");
    assert_eq!(
        effects.len(),
        1,
        "the rise carries the reparent: {effects:?}"
    );
    assert_eq!(
        bind(&entry, "up").expect("binds"),
        vec![Step::WalkTo {
            point: Name::new("top").unwrap(),
            at: Vec3::new(0, 900_000, 0),
            on: None,
            approach: false,
            face: None,
        }]
    );
    assert_eq!(
        bind(&entry, "rest").expect("binds"),
        vec![
            Step::Settle { lie: false },
            Step::Settle { lie: true },
            Step::Rise
        ]
    );
    assert_eq!(bind(&entry, "use").expect("binds"), vec![Step::UseHeld]);
    assert_eq!(bind(&entry, "go").expect_err("refused").name, "arg-missing");
    let room = fixture(9);
    let things = BTreeMap::from([("room".to_owned(), room)]);
    assert_eq!(
        skills::form_runner::bind_in(&entry, "go", &things, &BTreeMap::new()).expect("binds"),
        vec![Step::WalkTo {
            point: Name::new("room").unwrap(),
            at: Vec3::ZERO,
            on: Some(room),
            approach: false,
            face: None,
        }]
    );
}

/// C25 (#3496) A1, A3: the runner over each new shape. No steps: done at once, the effect taken (one act, one
/// receipt). `rise` and `settle` ask the world and go on when it answers done. `use_held` is the hand step: the
/// effect's instant when the node is in the body's hand and it is the last step (else the last step's end, E7), else
/// the run ends `not-held`.
#[test]
fn c25_the_runner_runs_every_step_shape() {
    let mut h = Fake::default();
    let mut r = Runner::new(Vec::new(), node(), Limits::default());
    assert_eq!(ended(&r.wake(&mut h, Woke::Start)), Some("done"));
    assert!(r.take_effect(), "the effect lands at once");
    assert!(h.timers.is_empty());

    let done = || Woke::Moved(Name::new("done").unwrap());
    let steps = vec![Step::Settle { lie: true }, Step::Rise];
    let mut r = Runner::new(steps, node(), Limits::default());
    assert!(matches!(
        r.wake(&mut h, Woke::Start),
        Next::Settle { lie: true }
    ));
    assert!(matches!(r.wake(&mut h, done()), Next::Rise));
    assert_eq!(ended(&r.wake(&mut h, done())), Some("done"));
    assert!(r.take_effect(), "no hand step: the effect at the end");
    assert!(h.timers.is_empty(), "the step's deadline cleared");

    let mut r = Runner::new(vec![Step::Rise], node(), Limits::default());
    r.wake(&mut h, Woke::Start);
    let refused = r.wake(&mut h, Woke::Moved(Name::new("not-seated").unwrap()));
    assert_eq!(
        ended(&refused),
        Some("not-seated"),
        "a rise ends by its name"
    );

    let use_held = || vec![Step::UseHeld, Step::Wait(1_000_000)];
    let mut r = Runner::new(use_held(), node(), Limits::default());
    assert_eq!(ended(&r.wake(&mut h, Woke::Start)), Some("not-held"));
    assert!(!r.take_effect(), "no effect");
    h.held = true;
    let mut r = Runner::new(use_held(), node(), Limits::default());
    assert!(matches!(r.wake(&mut h, Woke::Start), Next::Sleep));
    assert!(!r.take_effect(), "a wait follows the use: not yet (E7)");
    let (id, ..) = h.only();
    assert_eq!(ended(&r.wake(&mut h, Woke::Timer(id))), Some("done"));
    assert!(r.take_effect(), "the effect's instant is the wait's end");
    let mut r = Runner::new(vec![Step::UseHeld], node(), Limits::default());
    assert_eq!(ended(&r.wake(&mut h, Woke::Start)), Some("done"));
    assert!(
        r.take_effect(),
        "the use as the last step is the effect's instant"
    );
}

/// C24 (#3495): every effect kind content uses binds: a link with its kind's most and an unlink of every end, a timer
/// by its form, a set with a rate on a timed field (with and without its value), a reparent no step carries of a
/// thing into the hand or a slot (by name or a slot argument) as a take or a put, and of the actor `here`; and each is
/// refused by name where it cannot be.
#[test]
fn c24_link_timer_timed_set_and_reparent_bind_or_are_refused_by_name() {
    use skills::form_runner::{Arg, Args, Effect, Of, bind_effects, bind_effects_args};
    let entry = parse(
        r#"{"format":"souls-entry/1","kind":"t:x",
        "state":{"level":{"n":1,"type":"timed","unit":"g","default":{"value":40,"per_s":-5,"set_us":0},"min":0,"max":100},
          "count":{"n":2,"type":"int","default":0,"min":0,"max":9}},
        "links":{"user":{"n":1,"from":"soul","most":2,"audience":{"rule":"everyone"}},
          "owner":{"n":2,"from":"soul","most":1,"audience":{"rule":"everyone"}}},
        "slots":{"rest":{"admits":"thing"},"seat":{"admits":"body","posture":"sit"}},
        "forms":{
          "a":{"steps":[{"step":"wait","us":1}],"effects":[
            {"change":"link","link":"user","from":"actor"},{"change":"unlink","link":"owner","from":"all"},
            {"change":"timer","form":"b","after_us":5},
            {"change":"set","field":"level","to":100,"rate":-5},{"change":"set","field":"level","rate":2},
            {"change":"reparent","what":"this","into":"actor_hand"},{"change":"reparent","what":"this","into":"rest"},
            {"change":"reparent","what":"this","into":{"arg":"place"}},
            {"change":"reparent","what":"actor","into":"here"}]},
          "b":{"steps":[{"step":"wait","us":1}]},
          "no_link":{"steps":[{"step":"wait","us":1}],"effects":[{"change":"link","link":"friend","from":"actor"}]},
          "no_form":{"steps":[{"step":"wait","us":1}],"effects":[{"change":"timer","form":"zz","after_us":5}]},
          "kept":{"steps":[{"step":"wait","us":1}],"effects":[{"change":"timer","form":"b","after_us":5,"keep_pending":true}]},
          "bad_keep":{"steps":[{"step":"wait","us":1}],"effects":[{"change":"timer","form":"b","after_us":5,"keep_pending":1}]},
          "over":{"steps":[{"step":"wait","us":1}],"effects":[{"change":"set","field":"level","to":101,"rate":0}]},
          "too_many":{"steps":[{"step":"wait","us":1}],"effects":[{"change":"set","field":"count","to":10}]},
          "down":{"steps":[{"step":"wait","us":1}],"effects":[{"change":"reparent","what":"this","into":"here"}]},
          "board":{"steps":[{"step":"wait","us":1}],"effects":[{"change":"reparent","what":"actor","into":"seat"}]}}}"#,
    )
    .expect("JSON");
    let name = |t: &str| Name::new(t).unwrap();
    let three = replica::timed::Timed {
        value: 40,
        per_s: -5,
        set_us: 0,
    };
    let bounds = replica::timed::Bounds {
        min: Some(0),
        max: Some(100),
    };
    let args: Args = BTreeMap::from([("place".to_owned(), Arg::Name("rest".into()))]);
    let put = Effect::Put {
        what: Of::This,
        slot: 1,
        on: None,
    };
    assert_eq!(
        bind_effects_args(&entry, "a", &args).expect("binds"),
        vec![
            Effect::Link {
                ty: name("t:user"),
                soul: true,
                most: Some(2),
                next: None
            },
            Effect::Unlink {
                ty: name("souls:owns"),
                soul: true,
                all: true,
                to: None
            },
            Effect::Timer {
                form: name("t:b"),
                after: 5,
                keep: false
            },
            Effect::Timed {
                field: 1,
                to: Some(100),
                per_s: -5,
                default: three,
                bounds
            },
            Effect::Timed {
                field: 1,
                to: None,
                per_s: 2,
                default: three,
                bounds
            },
            Effect::Take { what: Of::This },
            put.clone(),
            put,
            Effect::Here,
        ]
    );
    let refused = |form: &str| bind_effects(&entry, form).unwrap_err().name;
    assert_eq!(refused("a"), "arg-missing");
    assert_eq!(refused("no_link"), "link-unknown");
    assert_eq!(refused("no_form"), "form-unknown");
    assert_eq!(refused("bad_keep"), "effect-malformed");
    assert_eq!(
        bind_effects(&entry, "kept").expect("binds"),
        vec![Effect::Timer {
            form: name("t:b"),
            after: 5,
            keep: true
        }],
        "#6372: keep_pending keeps a pending timer"
    );
    assert_eq!(refused("over"), "out-of-range");
    assert_eq!(refused("too_many"), "out-of-range");
    assert_eq!(refused("down"), "no-slot-here");
    assert_eq!(refused("board"), "body-moves-by-step");
}

/// C33 (#3598) A1: a form's `reparent` of the actor into a standing slot (one that admits a body and names no posture),
/// by name or by a slot argument, binds to the seat hand-off on the body's feet after the form's own steps, and is not
/// written as an effect; a `reparent` of the actor `here` with no `rise` binds a rise first. Into a seat (a slot with
/// a posture) the effect is still refused `body-moves-by-step`, and a slot argument not given `arg-missing`.
#[test]
fn c33_a_standing_slot_binds_to_the_hand_off_and_a_seat_stays_refused() {
    use skills::form_runner::{bind_effects, bind_effects_in, bind_in};
    let entry = parse(
        r#"{"format":"souls-entry/1","kind":"t:x","points":{"door":{"role":"stand","at_mm":[0,0,900]}},
        "slots":{"inside":{"admits":"body","most":1,"at_mm":[0,120,0],"stand":"door"},
                 "side":{"admits":"body","most":1,"at_mm":[900,0,0],"stand":"door"},
                 "chair":{"admits":"body","posture":"sit","at_mm":[0,450,0],"stand":"door"}},
        "forms":{
          "step_in":{"steps":[{"step":"walk_to","point":"door"}],
                     "effects":[{"change":"reparent","what":"actor","into":"inside"}]},
          "play":{"takes":{"place":{"type":"slot"}},"steps":[{"step":"walk_to","point":{"arg":"place"}}],
                  "effects":[{"change":"set","field":"n","to":1},
                             {"change":"reparent","what":"actor","into":{"arg":"place"}}]},
          "step_out":{"steps":[{"step":"walk_to","point":"door"}],
                      "effects":[{"change":"reparent","what":"actor","into":"here"}]},
          "leave":{"steps":[],"effects":[{"change":"reparent","what":"actor","into":"here"}]},
          "perch":{"steps":[],"effects":[{"change":"reparent","what":"actor","into":"chair"}]}},
        "state":{"n":{"n":1,"type":"int","default":0,"min":0,"max":9}}}"#,
    )
    .expect("JSON");
    let stand = |slot| Step::Sit {
        slot,
        lie: false,
        stand: true,
        on: None,
    };
    // Into a standing slot the run rises first (0.135 E17): done at once for a body standing, the rise move for one in a
    // slot of the thing, so its own walk is never walked by legs a slot holds.
    let steps = bind(&entry, "step_in").expect("binds");
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0], Step::Rise);
    assert!(matches!(steps[1], Step::WalkTo { .. }));
    assert_eq!(steps[2], stand(1));
    assert!(
        bind_effects(&entry, "step_in").expect("binds").is_empty(),
        "the reparent is the hand-off's"
    );
    let side = BTreeMap::from([("place".to_owned(), 2u64)]);
    let steps = bind_in(&entry, "play", &BTreeMap::new(), &side).expect("binds");
    assert_eq!(steps.last(), Some(&stand(2)));
    let effects = bind_effects_in(&entry, "play", &BTreeMap::new(), &side).expect("binds");
    assert_eq!(effects.len(), 1, "only the set: {effects:?}");
    assert_eq!(
        bind_effects(&entry, "play").unwrap_err().name,
        "arg-missing"
    );
    let out = bind(&entry, "step_out").expect("binds");
    assert_eq!(out[0], Step::Rise);
    assert!(matches!(out[1], Step::WalkTo { .. }));
    assert_eq!(bind(&entry, "leave").expect("binds"), vec![Step::Rise]);
    // A seat is taken only by a sit or lie step.
    assert_eq!(bind(&entry, "perch").expect("binds"), vec![]);
    assert_eq!(
        bind_effects(&entry, "perch").unwrap_err().name,
        "body-moves-by-step"
    );
    // The run asks the world for the standing slot, the effect's instant at its contact.
    let mut h = Fake::default();
    let mut r = Runner::new(vec![stand(1)], node(), Limits::default());
    assert!(matches!(
        r.wake(&mut h, Woke::Start),
        Next::Sit {
            slot: 1,
            stand: true,
            ..
        }
    ));
    r.wake(&mut h, Woke::Contact);
    assert!(
        r.take_effect(),
        "the effect's instant is the hand-off's contact"
    );
    let end = r.wake(&mut h, Woke::Moved(Name::new("done").unwrap()));
    assert_eq!(ended(&end), Some("done"));
}

/// #5873: a form that walks to the standing slot it hands the actor into and then only makes moves where the body
/// stands (and pauses) binds the hand-off right after that walk: the body takes its place, then makes the moves there.
/// The effect's instant is the hand-off's contact, so a leave during the moves keeps it. A walk only, a move at a point,
/// or a walk to another point keeps the hand-off after the form's own steps, its instant as before.
#[test]
fn a_form_that_moves_at_its_own_standing_place_takes_it_first() {
    let entry = parse(
        r#"{"format":"souls-entry/1","kind":"t:x",
        "points":{"by_a":{"role":"stand","at_mm":[0,0,900]},"by_b":{"role":"stand","at_mm":[900,0,900]},
                  "knob":{"role":"grip","at_mm":[0,900,0]}},
        "slots":{"a":{"admits":"body","most":1,"at_mm":[0,0,900],"stand":"by_a"},
                 "b":{"admits":"body","most":1,"at_mm":[900,0,900],"stand":"by_b"}},
        "forms":{
          "turn":{"takes":{"spot":{"type":"slot"}},
                  "steps":[{"step":"walk_to","point":{"arg":"spot"}},{"step":"move","move":"hop","for_s":5},
                           {"step":"wait","us":100000},{"step":"move","move":"clap"}],
                  "effects":[{"change":"reparent","what":"actor","into":{"arg":"spot"}}]},
          "walk_in":{"takes":{"spot":{"type":"slot"}},"steps":[{"step":"walk_to","point":{"arg":"spot"}}],
                     "effects":[{"change":"reparent","what":"actor","into":{"arg":"spot"}}]},
          "knob_in":{"takes":{"spot":{"type":"slot"}},
                     "steps":[{"step":"walk_to","point":{"arg":"spot"}},{"step":"move","move":"press","at":"knob"}],
                     "effects":[{"change":"reparent","what":"actor","into":{"arg":"spot"}}]},
          "elsewhere":{"steps":[{"step":"walk_to","point":"by_b"},{"step":"move","move":"hop"}],
                       "effects":[{"change":"reparent","what":"actor","into":"a"}]}}}"#,
    )
    .expect("JSON");
    let a = BTreeMap::from([("spot".to_owned(), 1u64)]);
    let bind_a =
        |form| skills::form_runner::bind_in(&entry, form, &BTreeMap::new(), &a).expect("binds");
    let stand = Step::Sit {
        slot: 1,
        lie: false,
        stand: true,
        on: None,
    };
    let kinds = |steps: &[Step]| -> Vec<&'static str> {
        steps
            .iter()
            .map(|s| match s {
                Step::Rise => "rise",
                Step::WalkTo { .. } => "walk",
                Step::Sit { stand: true, .. } => "stand",
                Step::Move { at: None, .. } => "move",
                Step::Move { .. } => "move-at",
                Step::Wait(_) => "wait",
                _ => "other",
            })
            .collect()
    };
    let turn = bind_a("turn");
    assert_eq!(
        kinds(&turn),
        ["rise", "walk", "stand", "move", "wait", "move"]
    );
    assert_eq!(turn[2], stand);
    // as before: the hand-off after the form's own steps
    assert_eq!(kinds(&bind_a("walk_in")), ["rise", "walk", "stand"]);
    assert_eq!(
        kinds(&bind_a("knob_in")),
        ["rise", "walk", "move-at", "stand"]
    );
    assert_eq!(
        kinds(&bind(&entry, "elsewhere").expect("binds")),
        ["rise", "walk", "move", "stand"]
    );

    // The run: the hand-off's contact is the effect's instant, before the moves; a leave mid-move keeps it.
    let done = || Woke::Moved(Name::new("done").unwrap());
    let mut h = Fake::default();
    let mut r = Runner::new(turn[2..].to_vec(), node(), Limits::default());
    assert!(matches!(
        r.wake(&mut h, Woke::Start),
        Next::Sit {
            slot: 1,
            stand: true,
            ..
        }
    ));
    r.wake(&mut h, Woke::Contact);
    assert!(r.take_effect(), "the instant is the hand-off's contact");
    assert!(matches!(
        r.wake(&mut h, done()),
        Next::Move { at: None, .. }
    ));
    r.wake(&mut h, Woke::Contact);
    assert!(!r.take_effect(), "once only");
    r.wake(&mut h, Woke::Leave);
    let end = r.wake(&mut h, done());
    assert_eq!(ended(&end), Some("left"));
    assert!(!r.take_effect());
    // A move at a point keeps its own contact as the instant (as before): the hand-off after it is the last step.
    let knob = bind_a("knob_in");
    let mut r = Runner::new(knob[2..].to_vec(), node(), Limits::default());
    assert!(matches!(r.wake(&mut h, Woke::Start), Next::Move { .. }));
    r.wake(&mut h, Woke::Contact);
    assert!(!r.take_effect(), "not at the move");
}

/// C34 (#3599): a move at a point right after a walk to an area first walks, within that area, to the point (the
/// planner stops within the move's reach), as today's game approaches the hand's point before it acts: a greenhouse's
/// `open_vent` from across the room or outside reaches its vent pole. A move after a walk to a point is bound as before.
#[test]
fn c34_a_move_after_a_walk_to_an_area_approaches_its_point_first() {
    let entry = parse(
        r#"{"format":"souls-entry/1","kind":"t:x",
        "points":{"door":{"role":"stand","at_mm":[0,0,2400]},"pole":{"role":"grip","at_mm":[1500,1500,500]}},
        "areas":{"inside":{"at_mm":[0,100,0],"radius_mm":1800}},
        "forms":{
          "vent":{"steps":[{"step":"walk_to","point":"inside"},{"step":"move","move":"press","at":"pole"}],"effects":[]},
          "knock":{"steps":[{"step":"walk_to","point":"door"},{"step":"move","move":"press","at":"pole"}],"effects":[]}}}"#,
    )
    .expect("JSON");
    let steps = bind(&entry, "vent").expect("binds");
    assert_eq!(steps.len(), 3, "{steps:?}");
    assert!(matches!(&steps[0], Step::WalkTo { point, .. } if point.as_str() == "inside"));
    match &steps[1] {
        Step::WalkTo {
            point,
            at,
            on: None,
            ..
        } => {
            assert_eq!(point.as_str(), "inside", "planned on the area's floor");
            assert_eq!(
                *at,
                replica::pose::Vec3::new(1_500_000, 100_000, 500_000),
                "the pole across the floor"
            );
        }
        s => panic!("an approach walk, not {s:?}"),
    }
    assert!(matches!(&steps[2], Step::Move { .. }));
    assert_eq!(
        bind(&entry, "knock").expect("binds").len(),
        2,
        "after a walk to a point: as before"
    );
}

/// 0.135 E20: a form's walk right before a move ends on its stand point, not `AT_GOAL` short of it, so the move's
/// point is as far as the entry puts it; any other walk is done within `AT_GOAL`. A form that needs a thing argument
/// in the hand (a sink's wash of a held bowl) still walks to its own point first; one whose own thing is held does not.
#[test]
fn e20_a_walk_before_a_move_ends_on_its_point_and_a_held_argument_still_approaches() {
    let entry = parse(
        r#"{"format":"souls-entry/1","kind":"t:x",
        "points":{"front":{"role":"stand","at_mm":[0,0,900]},"tap":{"role":"contact","at_mm":[0,1000,0]}},
        "forms":{
          "press":{"steps":[{"step":"walk_to","point":"front"},{"step":"move","move":"press","at":"tap"}],"effects":[]},
          "stand":{"steps":[{"step":"walk_to","point":"front"},{"step":"wait","us":1000000}],"effects":[]},
          "wash":{"needs":[{"need":"held_by_actor","thing":{"arg":"thing"}}],
            "steps":[{"step":"move","move":"touch","at":"tap"}],"effects":[]},
          "sip":{"needs":[{"need":"held_by_actor"}],"steps":[{"step":"move","move":"touch","at":"tap"}],"effects":[]}}}"#,
    )
    .expect("JSON");
    // 200 mm short of the stand point, on the side the body came from.
    let short = Vec3::new(0, 0, 1_100_000);
    let first = |form: &str| {
        let mut h = Fake {
            me: Some(short),
            ..Fake::default()
        };
        let mut r = Runner::new(
            bind(&entry, form).expect("binds"),
            node(),
            Limits::default(),
        );
        match r.wake(&mut h, Woke::Start) {
            Next::Walk(mut walk) => walk.step(&mut h),
            _ => panic!("{form}: a walk first"),
        }
    };
    assert_eq!(
        first("stand"),
        Progress::Done,
        "any other walk: done within AT_GOAL"
    );
    assert_ne!(
        first("press"),
        Progress::Done,
        "before a move: on to the stand point"
    );
    let walks = |form: &str| {
        matches!(
            bind(&entry, form).expect("binds")[0],
            Step::WalkTo { approach: true, .. }
        )
    };
    assert!(walks("wash"), "a held argument: the walk to its own point");
    assert!(!walks("sip"), "its own thing held: no walk");
}

/// #6369: a stock's take lowers its count by one in the same batch as the make, the make first; a `create` into a
/// slot, of another kind, or by a form that is not the stock's take adds nothing; a second effect stays as it was.
#[test]
fn a_stocks_take_is_a_make_then_its_count_by_minus_one() {
    use skills::form_runner::{Effect, Place, bind_effects};
    let text = r#"{"format":"souls-entry/1","kind":"t:case",
        "state":{"pile":{"n":28,"type":"int","default":5,"min":0,"max":9},"neat":{"n":29,"type":"bool","default":true}},
        "slots":{"shelf":{"admits":"thing"}},
        "stock":{"things":{"kind":"t:thing","count":"pile","take":"take"}},
        "forms":{
          "take":{"steps":[{"step":"wait","us":1}],"effects":[
            {"change":"create","kind":"t:thing","into":"actor_hand"},{"change":"set","field":"neat","to":false}]},
          "shelve":{"steps":[{"step":"wait","us":1}],"effects":[{"change":"create","kind":"t:thing","into":"shelf"}]},
          "pick":{"steps":[{"step":"wait","us":1}],"effects":[{"change":"create","kind":"t:thing","into":"actor_hand"}]},
          "other":{"steps":[{"step":"wait","us":1}],"effects":[{"change":"create","kind":"t:else","into":"actor_hand"}]}}}"#;
    let entry = parse(text).expect("JSON");
    let take = bind_effects(&entry, "take").expect("binds");
    assert_eq!(take.len(), 3, "{take:?}");
    assert!(
        matches!(&take[0], Effect::Make { kind, into: Place::Hand, .. } if kind.as_str() == "t:thing"),
        "{take:?}"
    );
    assert_eq!(take[1], Effect::Add { field: 28, by: -1 });
    assert!(matches!(take[2], Effect::Set { field: 29, .. }), "{take:?}");
    for form in ["shelve", "pick", "other"] {
        let e = bind_effects(&entry, form).expect("binds");
        assert_eq!(e.len(), 1, "{form}: {e:?}");
        assert!(matches!(e[0], Effect::Make { .. }), "{form}: {e:?}");
    }
    // A served world pins the create's kind (`<kind>@<hash>`) before binding: the take still lowers the count.
    let pinned = parse(&text.replace(
        r#""kind":"t:thing","into":"actor_hand"},{"change":"set""#,
        r#""kind":"t:thing@00ff","into":"actor_hand"},{"change":"set""#,
    ))
    .expect("JSON");
    assert_ne!(pinned, entry, "the take's create is pinned");
    let take = bind_effects(&pinned, "take").expect("binds");
    assert_eq!(take[1], Effect::Add { field: 28, by: -1 }, "{take:?}");
}

/// #6520: a run that makes things where its body stands asks for their places when its steps are done, waits for them
/// under its own deadline, and lands its effect with them in hand; a refusal or a passed deadline ends it with no
/// effect.
mod places {
    use super::*;
    use replica::host::{Made, MakePlan};
    use std::cell::RefCell;

    struct Placing {
        fake: Fake,
        plan: MakePlan,
        asked: RefCell<Vec<(usize, Vec<Name>)>>,
    }

    impl Host for Placing {
        fn now(&self) -> Micros {
            self.fake.now()
        }
        fn body(&self) -> Id {
            self.fake.body()
        }
        fn read(&self, n: Id) -> Option<Seen> {
            self.fake.read(n)
        }
        fn ask(&self, q: &Ask) -> Option<Answer> {
            self.fake.ask(q)
        }
        fn plan_makes(&self, step: usize, kinds: &[Name]) -> MakePlan {
            self.asked.borrow_mut().push((step, kinds.to_vec()));
            self.plan.clone()
        }
        fn set_timer(&mut self, after: Micros, n: Name) -> Id {
            self.fake.set_timer(after, n)
        }
        fn clear_timer(&mut self, id: Id) {
            self.fake.clear_timer(id);
        }
        fn draw(&mut self) -> u64 {
            self.fake.draw()
        }
        fn control(&mut self, input: ControllerInput) {
            self.fake.control(input);
        }
        fn cross(&mut self, id: Id, speed: i64) {
            self.fake.cross(id, speed);
        }
        fn emit(&mut self, c: Vec<Change>, e: Option<Event>) -> Result<(), Refusal> {
            self.fake.emit(c, e)
        }
    }

    fn piece() -> Name {
        Name::new("test:piece").unwrap()
    }

    /// A run of one pause that makes two pieces here, its pause over: it now waits for their places.
    fn waiting() -> (Runner, Placing) {
        let mut host = Placing {
            fake: Fake::default(),
            plan: MakePlan::Pending,
            asked: RefCell::default(),
        };
        let mut runner = Runner::new(vec![Step::Wait(1_000)], node(), Limits::default());
        runner.makes(vec![piece(), piece()]);
        assert!(matches!(runner.wake(&mut host, Woke::Start), Next::Sleep));
        let (pause, _, _) = host.fake.only();
        // Fired: the world takes it off its list.
        host.fake.timers.remove(&pause);
        assert!(matches!(
            runner.wake(&mut host, Woke::Timer(pause)),
            Next::Planning
        ));
        assert!(!runner.take_effect(), "no effect before the places");
        assert_eq!(runner.placing(), Some(1), "waits past its last step");
        assert_eq!(
            host.asked.borrow().clone(),
            vec![(1, vec![piece(), piece()])],
            "asked once, for both, in order"
        );
        let (_, due, name) = host.fake.only();
        assert_eq!(name, "souls:form-deadline", "the wait has a deadline");
        assert_eq!(due, Limits::default().step_move);
        (runner, host)
    }

    /// A run whose last step is a hand step (a move, whose contact is otherwise the effect's instant) that makes pieces
    /// here: the contact lands nothing; after the move the run waits for the places, and lands them all at once.
    #[test]
    fn a_hand_steps_contact_lands_nothing_when_the_run_makes_here() {
        let mut host = Placing {
            fake: Fake::default(),
            plan: MakePlan::Pending,
            asked: RefCell::default(),
        };
        let slide = Step::Move {
            name: Name::new("slide").unwrap(),
            at: None,
            on: None,
            repeat: None,
        };
        for last in [slide, Step::Hand] {
            let hand = last == Step::Hand;
            let mut runner = Runner::new(vec![last], node(), Limits::default());
            runner.makes(vec![piece()]);
            let next = runner.wake(&mut host, Woke::Start);
            if !hand {
                assert!(matches!(next, Next::Move { .. }), "a move");
                runner.wake(&mut host, Woke::Contact);
                assert!(!runner.take_effect(), "no effect at the contact");
                let next = runner.wake(&mut host, Woke::Moved(Name::new("done").unwrap()));
                assert!(matches!(next, Next::Planning), "waits for its places");
            } else {
                assert!(
                    matches!(next, Next::Planning),
                    "a bare hand step waits for its places"
                );
            }
            assert!(!runner.take_effect(), "no effect before the places");
            assert_eq!(runner.placing(), Some(1));
            host.plan = MakePlan::Refused(Name::new("setdown.no-room").unwrap(), String::new());
            assert_eq!(
                ended(&runner.wake(&mut host, Woke::Planning)),
                Some("setdown.no-room")
            );
            assert!(!runner.take_effect(), "refused: no effect");
            host.plan = MakePlan::Pending;
            host.fake.timers.clear();
        }
    }

    #[test]
    fn the_places_in_hand_land_the_effect() {
        let (mut runner, mut host) = waiting();
        assert!(matches!(
            runner.wake(&mut host, Woke::Planning),
            Next::Planning
        ));
        assert_eq!(host.fake.next, 2, "waiting again sets no second deadline");
        let made = |n| Made {
            node: fixture(n),
            kind: piece(),
            parent: fixture(0),
            pose: replica::pose::Pose {
                frame: replica::pose::Frame {
                    node: fixture(0),
                    slot: None,
                },
                position: Vec3::ZERO,
                orientation: replica::pose::Quat::IDENTITY,
                support: replica::pose::Support::Surface {
                    surface: fixture(0),
                    height: 0,
                },
            },
            fields: BTreeMap::new(),
        };
        host.plan = MakePlan::Places(vec![made(50), made(51)]);
        assert_eq!(ended(&runner.wake(&mut host, Woke::Planning)), Some("done"));
        assert!(runner.take_effect(), "the effect lands");
        assert_eq!(runner.take_places(), vec![made(50), made(51)]);
        assert!(host.fake.timers.is_empty(), "the deadline is cleared");
    }

    #[test]
    fn a_refusal_ends_the_run_by_its_name_with_no_effect() {
        let (mut runner, mut host) = waiting();
        host.plan = MakePlan::Refused(Name::new("setdown.no-room").unwrap(), String::new());
        assert_eq!(
            ended(&runner.wake(&mut host, Woke::Planning)),
            Some("setdown.no-room")
        );
        assert!(!runner.take_effect(), "nothing lands");
    }

    #[test]
    fn a_wait_past_its_deadline_ends_the_run_with_no_effect() {
        let (mut runner, mut host) = waiting();
        let (deadline, _, _) = host.fake.only();
        assert_eq!(
            ended(&runner.wake(&mut host, Woke::Timer(deadline))),
            Some("deadline-passed")
        );
        assert!(!runner.take_effect(), "nothing lands");
        assert!(matches!(
            runner.wake(&mut host, Woke::Planning),
            Next::Sleep
        ));
    }

    #[test]
    fn a_leave_while_waiting_ends_the_run_left_with_no_effect() {
        let (mut runner, mut host) = waiting();
        assert_eq!(ended(&runner.wake(&mut host, Woke::Leave)), Some("left"));
        assert!(!runner.take_effect(), "nothing lands");
    }
}

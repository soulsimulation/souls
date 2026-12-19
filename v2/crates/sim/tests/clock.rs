//! The clock (Engine v2 K7, #2647) on a fake clock: world time never goes back (A2), and after an overrun the loop
//! ticks back to back until caught up, skipping no world time (A3), with its durations, overruns and lag exposed
//! (A5). `cargo test -p sim --test clock -- --nocapture`. The stall and restart (A1) is `v2/tools/stall-test`.

use replica::time::{Mapping, Micros, Tempo, TickRate, Timeline};
use sim::clock::{Fake, Heartbeat, Ticker};

/// The real anchor: a Unix time in µs, as the process would read once at start.
const R0: Micros = 1_763_400_000_000_000;
/// 20 ticks a second.
const TICK: Micros = 50_000;

fn timeline() -> (Timeline, Mapping) {
    let m = Mapping::new(0, R0, 1, 1).unwrap();
    let line = Timeline::start(
        m,
        TickRate::new(0, 0, 20).unwrap(),
        Tempo::per_minute(0, 0, 120).unwrap(),
    )
    .unwrap();
    (line, m)
}

/// SplitMix64: the seeded steps.
struct Seed(u64);

impl Seed {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// A2: 1,000 fake clock steps, a quarter of them backwards (up to 300 ms, six ticks' worth), the rest forwards
/// up to 200 ms. World time never decreases, ticks run in order with none skipped, and each runs at its own
/// start.
#[test]
fn a2_world_time_never_decreases_across_a_thousand_fake_steps() {
    let (line, m) = timeline();
    let mut seed = Seed(2647);
    let steps: Vec<Micros> = (0..1_000)
        .map(|_| {
            let r = seed.next();
            let size = (r >> 8) as i64 % 200_000;
            if r.is_multiple_of(4) {
                -(size * 3 / 2)
            } else {
                size
            }
        })
        .collect();
    let back = steps.iter().filter(|s| **s < 0).count();
    // Readings behind the latest already read: without the floor, world time would go back at each.
    let (mut at, mut top, mut behind) = (0i64, 0i64, 0);
    for s in &steps {
        at += s;
        behind += usize::from(at < top);
        top = top.max(at);
    }
    let mut clock = Fake::new(R0, steps);
    let mut t = Ticker::new(line, m, None, R0).unwrap();
    let beat = Heartbeat::new(R0);
    let (mut last_world, mut ran) = (t.world(), Vec::new());
    let mut reads = 0;
    while clock.next < clock.steps.len() {
        t.run_due(&mut clock, &beat, &mut |n, start| ran.push((n, start)))
            .unwrap();
        assert!(
            t.world() >= last_world,
            "world time went back: {} after {last_world}",
            t.world()
        );
        last_world = t.world();
        reads += 1;
    }
    for (k, &(n, start)) in ran.iter().enumerate() {
        assert_eq!(n, k as i64, "tick {k} ran as {n}");
        assert_eq!(start, n * TICK, "tick {n} at its own start");
    }
    println!(
        "A2: 1000 steps ({back} backwards, {behind} readings behind the latest), {reads} loop turns, {} ticks in order, world time {} us, never back; \
         clock ended at real {} us from the anchor",
        ran.len(),
        t.world(),
        clock.at - R0
    );
    assert!(back > 200 && behind > 200, "a quarter of the steps go back");
}

/// A3 and A5: a tick that overruns (300 ms, six ticks' worth). The loop then runs the owed ticks back to back, each
/// at its own start, until it has caught up; nothing is skipped and world time is where real time says. The stats
/// show the tick's duration, the overrun and the lag.
#[test]
fn a3_after_an_overrun_ticks_run_back_to_back_until_caught_up() {
    let (line, m) = timeline();
    // Readings: one as each turn starts (after the sleep) and one after each tick. Tick 0 costs 1 ms, tick 1 costs
    // 300 ms, and every tick after costs 1 ms.
    let mut steps = vec![0, 1_000, 0, 300_000];
    steps.extend(std::iter::repeat_n(1_000, 20));
    let mut clock = Fake::new(R0, steps);
    let mut t = Ticker::new(line, m, None, R0).unwrap();
    let beat = Heartbeat::new(R0);
    let mut ran: Vec<(i64, Micros)> = Vec::new();
    let mut turns = Vec::new();
    for k in 0..3 {
        if k > 0 {
            t.wait(&mut clock).unwrap();
        }
        let n = t
            .run_due(&mut clock, &beat, &mut |n, start| ran.push((n, start)))
            .unwrap();
        turns.push((n, t.stats));
    }
    for (k, &(n, start)) in ran.iter().enumerate() {
        assert_eq!(
            (n, start),
            (k as i64, k as i64 * TICK),
            "no tick skipped or moved"
        );
    }
    let s = t.stats;
    println!(
        "A3: turns {:?}",
        turns.iter().map(|x| x.0).collect::<Vec<_>>()
    );
    println!(
        "A3: {} ticks, last tick {} us, longest {} us, {} overrun(s), most owed {} us; world time {} us at real {} us",
        s.ticks,
        s.last_tick_us,
        s.max_tick_us,
        s.overruns,
        s.max_lag_us,
        t.world(),
        clock.at - R0
    );
    // Tick 1 ran 300 ms: ticks 2 to 7 were owed and ran in the same turn, back to back.
    assert_eq!(turns[1].0, 7, "tick 1 and the six it owed, in one turn");
    assert_eq!(s.max_tick_us, 300_000, "the overrun tick's duration");
    assert_eq!(s.overruns, 1, "one tick took longer than a tick");
    assert_eq!(
        s.max_lag_us, 250_000,
        "owed when tick 2 started: 350 ms less its start, 100 ms"
    );
    assert_eq!(
        beat.read().0,
        ran.last().unwrap().0,
        "the heartbeat names the last tick"
    );
    // Caught up: the next tick starts after world time now, and world time is the mapping's for real time now.
    assert!(t.world() < (t.next_tick()) * TICK);
    assert_eq!(t.world(), clock.at - R0);
}

/// #8614: the newest tick due is read without running a tick or carrying world time forward: the next tick's start
/// on time, the start of the tick the clock has reached when the loop is behind, and never before the world time
/// already reached.
#[test]
fn i8614_the_newest_tick_due_is_read_without_carrying_the_loop_forward() {
    let (line, m) = timeline();
    // Readings: on time; 325 ms on (six ticks and a half behind); then the clock read 100 ms back.
    let mut clock = Fake::new(R0, vec![0, 325_000, -100_000]);
    let mut t = Ticker::new(line, m, None, R0).unwrap();
    assert_eq!(t.newest_due(&mut clock).unwrap(), 0, "on time: tick 0's");
    assert_eq!(t.newest_due(&mut clock).unwrap(), 6 * TICK, "behind");
    assert_eq!((t.next_tick(), t.world()), (0, 0), "nothing ran or moved");
    // Tick 0 runs at its own start, and its readings carry world time to 325 ms.
    let beat = Heartbeat::new(R0);
    clock.at = R0 + 325_000;
    clock.next = 3;
    let mut ran = Vec::new();
    t.run_one_due(&mut clock, &beat, &mut |n, start| ran.push((n, start)))
        .unwrap();
    assert_eq!(ran, [(0, 0)]);
    // A reading behind the world time reached does not take the newest tick due back.
    clock.next = 2;
    assert_eq!(t.newest_due(&mut clock).unwrap(), 6 * TICK, "never back");
}

/// A restart: world time is the later of the mapping's for the real time read at start and the last tick logged, so
/// a wall clock read early (stepped back) never takes world time back; the next tick is the one after the last.
#[test]
fn a_restart_takes_the_later_of_the_wall_clock_and_the_last_logged() {
    let (line, m) = timeline();
    // The wall clock read 5 s after the anchor, the log's last tick 99 (world 4.95 s): the clock is later.
    let t = Ticker::new(line.clone(), m, Some(99), R0 + 5_000_000).unwrap();
    assert_eq!((t.next_tick(), t.world()), (100, 5_000_000));
    // The wall clock read 1 s after the anchor (it stepped back), the log's last tick 99: the log is later.
    let t = Ticker::new(line, m, Some(99), R0 + 1_000_000).unwrap();
    assert_eq!((t.next_tick(), t.world()), (100, 99 * TICK));
}

/// A service turn completes only one tick even while each tick creates more debt.
#[test]
fn one_due_tick_keeps_every_tick_start_and_accounting_while_still_behind() {
    let (line, m) = timeline();
    let mut clock = Fake::new(R0, vec![0, 100_000, 0, 100_000, 0, 100_000]);
    let mut t = Ticker::new(line, m, None, R0).unwrap();
    let beat = Heartbeat::new(R0);
    let mut ran = Vec::new();
    for next in 1..=3 {
        assert!(
            t.run_one_due(&mut clock, &beat, &mut |n, start| ran.push((n, start)))
                .unwrap()
        );
        assert_eq!(t.next_tick(), next);
    }
    assert_eq!(ran, vec![(0, 0), (1, TICK), (2, 2 * TICK)]);
    assert_eq!(
        clock.next, 6,
        "one entry and one post-tick reading per tick"
    );
    assert_eq!(
        t.stats,
        sim::clock::Stats {
            ticks: 3,
            last_tick_us: 100_000,
            max_tick_us: 100_000,
            overruns: 3,
            lag_us: 100_000,
            max_lag_us: 100_000,
        }
    );
    assert_eq!(beat.read(), (2, R0 + 300_000));
    assert_eq!(t.world(), 300_000);
    assert!(
        t.due().unwrap() < clock.at,
        "the remaining debt is preserved"
    );
}

/// A turn with nothing due reads once, clamps backwards time, and leaves tick accounting and heartbeat alone.
#[test]
fn one_due_tick_with_nothing_due_clamps_a_backwards_reading() {
    let (line, m) = timeline();
    let mut clock = Fake::new(R0, vec![0, 0, -100_000]);
    let mut t = Ticker::new(line, m, None, R0).unwrap();
    let beat = Heartbeat::new(R0);
    let mut ran = Vec::new();
    assert!(
        t.run_one_due(&mut clock, &beat, &mut |n, start| ran.push((n, start)))
            .unwrap()
    );
    let stats = t.stats;
    let heartbeat = beat.read();
    assert!(
        !t.run_one_due(&mut clock, &beat, &mut |n, start| ran.push((n, start)))
            .unwrap()
    );
    assert_eq!(clock.next, 3, "no post-tick reading when no tick ran");
    assert_eq!(ran, vec![(0, 0)]);
    assert_eq!(t.next_tick(), 1);
    assert_eq!(t.world(), 0);
    assert_eq!(t.stats, stats);
    assert_eq!(beat.read(), heartbeat);
}

/// #8792: a world that is still loading has not begun, whatever the time; the first tick is waited for from the loop's
/// beginning, not from the loading's. A loop with nothing to load has begun at once.
#[test]
fn i8792_a_loading_world_has_not_begun_and_its_first_tick_is_waited_for_from_its_loop() {
    assert!(Heartbeat::new(R0).begun());
    let beat = Heartbeat::loading(R0);
    assert!(!beat.begun());
    assert_eq!(beat.read(), (-1, R0));
    beat.begin(R0 + 1_300_000);
    assert!(beat.begun());
    assert_eq!(beat.read(), (-1, R0 + 1_300_000));
}

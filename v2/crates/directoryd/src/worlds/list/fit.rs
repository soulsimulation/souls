//! Whether the machine has room for one more world (#5491).
//!
//! Every placed world is a process that stays in memory, and every create passes [`super::Worlds::make`]. At the
//! moment of a new create the directory reads its own slice's live numbers ([`read`]) and asks [`Fit::check`]:
//!
//! - memory: `anon × 5/4 + (pending + 1) × new_bytes × 5/4 + reserve ≤ memory.max`;
//! - tasks: `pids.current + (pending + 1) × new_tasks ≤ pids.max`,
//!
//! where `pending` counts every account's creates still being placed (rows with `"ready": false`). `anon` is the
//! memory the kernel cannot give back; the total in use is not read, because it counts file cache the kernel frees.
//! A refusal is [`MACHINE_FULL`], which a creator reads as one line.
//!
//! With more than one machine (#6540), a new world goes to the first accepting machine, in the machines list's order,
//! that has room by this rule: this machine's numbers read here, another's from its host agent's `facts` (its slice's
//! four numbers, [`from_facts`]). Filling the first machines first keeps the last ones whole, to empty or remove. Only
//! when no accepting machine has room is the create refused [`MACHINE_FULL`].
//!
//! This is a guard against a crash, not the plan for more worlds (`docs/architecture/scaling.md` allows exactly
//! that): it refuses a create the machine would die of, and the scaling plan (more machines, worlds that sleep) is
//! how more worlds fit. It never blocks on its own failure: a file that is missing or unreadable, or a cap of `max`,
//! leaves that part unchecked, as on a laptop or in a test.

use std::path::Path;

use super::Over;

/// The refusal's name.
pub const MACHINE_FULL: &str = "world-limit-machine";
/// The refusal's one line, what the creator reads.
pub const MACHINE_FULL_LINE: &str = "Every machine is full. Try again later.";
/// The slice's folder (its cgroup), the folder the watcher's look reads; [`SLICE_ENV`] overrides it.
pub const SLICE_DEFAULT: &str = "/sys/fs/cgroup/souls.slice";
pub const SLICE_ENV: &str = "DIRECTORYD_SLICE";
/// Bytes a new world is counted at (the cost reading, #6526, corrects it).
pub const NEW_BYTES_ENV: &str = "DIRECTORYD_FIT_NEW_BYTES";
/// Bytes kept free under the slice's cap.
pub const RESERVE_BYTES_ENV: &str = "DIRECTORYD_FIT_RESERVE_BYTES";

const GIB: u64 = 1 << 30;

/// The slice's live numbers: `anon` from `memory.stat`, `memory.max`, `pids.current` and `pids.max` (`None`: `max`,
/// or not readable, so not checked).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Machine {
    pub anon: u64,
    pub cap: Option<u64>,
    pub tasks: u64,
    pub tasks_max: Option<u64>,
}

/// The slice's numbers, or `None` when `memory.stat` is not readable or has no `anon` line (nothing is checked).
pub fn read(slice: &Path) -> Option<Machine> {
    let file = |name: &str| std::fs::read_to_string(slice.join(name)).ok();
    let number = |name: &str| file(name)?.trim().parse::<u64>().ok();
    let anon = file("memory.stat")?.lines().find_map(|l| {
        let (key, value) = l.split_once(' ')?;
        (key == "anon").then(|| value.trim().parse::<u64>().ok())?
    })?;
    let tasks = number("pids.current");
    Some(Machine {
        anon,
        cap: number("memory.max"),
        tasks: tasks.unwrap_or(0),
        tasks_max: tasks.and(number("pids.max")),
    })
}

/// A machine's numbers as its host agent gives them (`facts`' `slice`, host.mjs `sliceNumbers`): `None` when the
/// agent could not read them (`null`), so nothing is checked, as for this machine's own.
pub fn from_facts(slice: &serde_json::Value) -> Option<Machine> {
    let n = |k: &str| slice.get(k).and_then(serde_json::Value::as_u64);
    Some(Machine {
        anon: n("anon")?,
        cap: n("cap"),
        tasks: n("tasks").unwrap_or(0),
        tasks_max: n("tasks_max"),
    })
}

/// What one more world is counted at, as settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit {
    /// Bytes a new world is counted at ([`NEW_BYTES_ENV`], default 1 GiB).
    pub new_bytes: u64,
    /// Bytes kept free under the cap ([`RESERVE_BYTES_ENV`], default 2 GiB).
    pub reserve_bytes: u64,
    /// Tasks a new world and its gateway are counted at (a world runs about 30 threads).
    pub new_tasks: u64,
}

impl Default for Fit {
    fn default() -> Fit {
        Fit {
            new_bytes: GIB,
            reserve_bytes: 2 * GIB,
            new_tasks: 45,
        }
    }
}

/// `x × 5/4`, in whole numbers, saturating.
fn margin(x: u64) -> u64 {
    (x / 4).saturating_mul(5)
}

impl Fit {
    /// The defaults with the environment's settings over them (an unset or unparseable one keeps its default).
    pub fn from_env() -> Fit {
        let var = |k: &str| std::env::var(k).ok()?.trim().parse::<u64>().ok();
        let d = Fit::default();
        Fit {
            new_bytes: var(NEW_BYTES_ENV).unwrap_or(d.new_bytes),
            reserve_bytes: var(RESERVE_BYTES_ENV).unwrap_or(d.reserve_bytes),
            ..d
        }
    }

    /// Whether `m` holds one more world beside `pending` creates still being placed.
    pub fn check(&self, m: &Machine, pending: usize) -> Result<(), Over> {
        let coming = (pending as u64).saturating_add(1);
        let memory = m.cap.is_some_and(|cap| {
            margin(m.anon)
                .saturating_add(margin(coming.saturating_mul(self.new_bytes)))
                .saturating_add(self.reserve_bytes)
                > cap
        });
        let tasks = m.tasks_max.is_some_and(|most| {
            m.tasks
                .saturating_add(coming.saturating_mul(self.new_tasks))
                > most
        });
        if memory || tasks {
            return Err(Over {
                name: MACHINE_FULL,
                limit: MACHINE_FULL_LINE.into(),
                retry_after: None,
            });
        }
        Ok(())
    }
}

/// The start's one line: the slice's numbers, or that creates are not checked.
pub fn describe(m: Option<&Machine>) -> String {
    let or_max = |v: Option<u64>| v.map_or("max".to_owned(), |v| v.to_string());
    match m {
        None => "fit: not readable, creates are not checked".into(),
        Some(m) => format!(
            "fit: anon {} of {} bytes, {} of {} tasks",
            m.anon,
            or_max(m.cap),
            m.tasks,
            or_max(m.tasks_max)
        ),
    }
}

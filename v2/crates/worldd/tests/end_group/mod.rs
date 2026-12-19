//! #8748: ends a process group a test started, by the system call. The `kill` program is not used for it: procps 4.0.4
//! (Ubuntu 24.04) reads only the first digit of a negative number given without `--` before it, so a group whose number
//! starts with 1 became "every process of this account". `.github/scripts/guards.mjs` refuses that form.
//! `gatewayd`'s native inbox tests use this file too.

use std::io;

use rustix::process::{Pid, Signal, kill_process_group};

/// SIGKILL to every process of the group `leader` leads (a child started with `process_group(0)`), and to no other.
/// A number of 1 or less is refused before anything is signalled: the system reads those as the caller's own group or
/// every process of the account.
pub fn end_group(leader: u32) -> io::Result<()> {
    let group = i32::try_from(leader)
        .ok()
        .filter(|n| *n > 1)
        .and_then(Pid::from_raw)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("not-a-process-group: {leader}"),
            )
        })?;
    Ok(kill_process_group(group, Signal::KILL)?)
}

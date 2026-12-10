//! #5631: a test's world ends with its test process. A test ends its world when it drops it, but a test process that is
//! itself killed drops nothing, and its worlds ran on for days. On Linux a world started by [`SpawnWorld::spawn_world`]
//! is sent SIGKILL when its test process ends, however that ends; it needs nothing of the world, whose own answer to
//! SIGTERM may be what a test is about. Elsewhere (macOS) it is a plain `spawn`: a killed test process leaves its worlds.
//!
//! Only the process started here is covered. A world a shell, another namespace or another program starts is that
//! program's: start the program with `spawn`.

use std::io;
use std::process::{Child, Command};

pub trait SpawnWorld {
    /// `spawn`, and the child ends with this process (Linux).
    /// Each call adds another `pre_exec` closure (Linux), so a `Command` is not used twice.
    fn spawn_world(&mut self) -> io::Result<Child>;
}

#[cfg(not(target_os = "linux"))]
impl SpawnWorld for Command {
    fn spawn_world(&mut self) -> io::Result<Child> {
        self.spawn()
    }
}

#[cfg(target_os = "linux")]
impl SpawnWorld for Command {
    fn spawn_world(&mut self) -> io::Result<Child> {
        use std::os::unix::process::CommandExt;
        let test = std::process::id();
        // SAFETY: prctl, getppid and _exit are async-signal-safe and touch only the child, between fork and exec.
        unsafe {
            self.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(io::Error::last_os_error());
                }
                // Its test process ended before the signal was set, so none comes: the child has another parent.
                if libc::getppid() as u32 != test {
                    libc::_exit(1);
                }
                Ok(())
            });
        }
        starter::spawn(self)
    }
}

/// The signal comes when the thread that started the child ends, not its process, and a test's thread ends with its
/// test: so one thread starts every child, and lives as long as the process.
#[cfg(target_os = "linux")]
mod starter {
    use std::io;
    use std::process::{Child, Command};
    use std::sync::OnceLock;
    use std::sync::mpsc::{Sender, channel};

    type Started = (Command, io::Result<Child>);

    static STARTER: OnceLock<Sender<(Command, Sender<Started>)>> = OnceLock::new();

    /// `command.spawn()` on the starter's thread.
    pub fn spawn(command: &mut Command) -> io::Result<Child> {
        let starter = STARTER.get_or_init(|| {
            let (asks, asked) = channel::<(Command, Sender<Started>)>();
            std::thread::Builder::new()
                .name("world-starter".into())
                .spawn(move || {
                    for (mut command, started) in asked {
                        let child = command.spawn();
                        let _ = started.send((command, child));
                    }
                })
                .expect("the starter's thread");
            asks
        });
        let (started, child) = channel();
        let own = std::mem::replace(command, Command::new(""));
        starter.send((own, started)).expect("the starter runs");
        let (own, child) = child.recv().expect("the starter answers");
        *command = own;
        child
    }
}

/// A folder for a test world's Unix sockets, `souls-<tag>` in the system's temporary folder (#7515): never under the
/// checkout or the build folder, whose paths run as long as the folder they sit in and can pass the socket-path limit
/// (104 bytes on macOS, 108 on Linux; `views-socket` then refuses the world's start). `tag` names one run, so it is
/// unique to the test process. A served world binds `s` here and its views `s.views` beside it.
#[allow(dead_code)]
pub fn socket_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("souls-{tag}"));
    std::fs::create_dir_all(&d).expect("a folder for the test's sockets");
    let views = d.join("s.views");
    assert!(
        views.as_os_str().len() < 104,
        "socket-path-too-long: {} passes the socket-path limit; set TMPDIR to a shorter folder",
        views.display()
    );
    d
}

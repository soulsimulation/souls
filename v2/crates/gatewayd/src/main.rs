//! `gatewayd`: agents' sockets, held apart from the world (Engine v2 I1, #2683; see the crate's `lib.rs`).
//!
//! `gatewayd --listen <addr:port> --world <local socket path> --tokens <file> --build <hex>` prints
//! `listening <addr:port>` once it accepts sockets. The tokens file holds `<grant> <sha-256 hex> [<account>]` lines,
//! never a token; it is read again whenever it changes (C3). View subscriptions go to the world's view tier at
//! `--views` (default: the world's socket path with `.views`). With `--receipts <dir>` (the world's `<worlds root>/worlds/<world>/receipts`), each answered intent
//! is a line in `<dir>/<UTC day>.jsonl` (see `receipts.rs`). With `--view-key <file>` (64 hex digits, the key the
//! directory signs view tokens with, V13b) a page signs in with a view token for a view socket. With `--mailbox
//! <directory addr:port> --mailbox-key <file>`, the owner's messages reach their Souls' sockets (R13, `mailbox.rs`).
//! With `--creator <32 hex>-<n> --directory <addr:port>`, a page signed in as that creator exchanges its session for a
//! short token (W5, `creator.rs`). With `--entries <dir>` (the world's `<world>/entries`) a signed-in client fetches
//! the world's kind entries at `GET /v2/entries` (#3760, `entries.rs`); a folder that is unreadable or holds no
//! entry stops it at start. Without the flag it says so on stderr and clients get no kinds. With `--uploads <dir>` a
//! creator uploads a model or a picture through the check and hold point, and allowed ones are served by hash
//! (#3697, `uploads.rs`; the checker is `assets-check` beside this program unless `--assets-check <path>`;
//! `--uploads-hold` holds every upload for review; `--uploads-most-files <n>` and `--uploads-most-bytes <n>` set the
//! world's quota, 200 files and 200 MB by default, counted from the folder at start, #6583, #6471). With `--wake <alarm daemon's socket> --world-name <world>` (O2,
//! #2731), an intent for the world while it sleeps is held and the alarm daemon asked to wake it.
//! With `--machines <list> --machine <name>` (#7348), it listens on that machine's listed private address too, at
//! `--listen`'s port, and answers there only a source the list names (`gatewayd::listed`); a public listed address
//! refuses start.
//!
//! On SIGTERM or SIGINT it stops accepting, closes every signed-in socket with 1012 and exits within [`DRAIN`]
//! (O16, #2809; `v2/docs/runbook/gateway-upgrade.md`).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gatewayd::receipts::Receipts;
use gatewayd::token::{Source, ViewKey};
use gatewayd::{Gateway, creator, mailbox, socket, stderr_log, world_link};
use replica::encode::from_hex;
use replica::ids::{Id, Scope};
use tokio::signal::unix::{SignalKind, signal};

/// How long a stopping gateway waits for its sockets' 1012 closes to go out before it exits anyway.
const DRAIN: Duration = Duration::from_secs(2);

/// SIGTERM (systemd's stop) or SIGINT.
async fn stop_asked() {
    let (Ok(mut term), Ok(mut int)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    ) else {
        return std::future::pending().await;
    };
    tokio::select! {
        _ = term.recv() => {}
        _ = int.recv() => {}
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|k| args.get(k + 1))
            .cloned()
    };
    let (Some(listen), Some(world), Some(tokens), Some(build)) = (
        arg("--listen"),
        arg("--world"),
        arg("--tokens"),
        arg("--build"),
    ) else {
        eprintln!(
            "usage: gatewayd --listen <addr:port> --world <local socket> --tokens <file> --build <hex> [--receipts <dir>] [--views <path>] [--view-key <file>] [--mailbox <addr:port> --mailbox-key <file>] [--creator <32 hex>-<n> --directory <addr:port>] [--entries <dir>] [--wake <socket> --world-name <world>] [--machines <list> --machine <name>]"
        );
        std::process::exit(2);
    };
    // #7348: with `--machines <list> --machine <name>`, this machine's listed private address too, at the port of
    // `--listen`, for the listed machines alone (gatewayd::listed); refused at start when that address is public, not
    // listed, or the `--listen` address itself.
    let private = match (arg("--machines"), arg("--machine")) {
        (None, None) => None,
        (Some(list), Some(name)) => {
            fn refuse(why: &str) -> ! {
                eprintln!("gatewayd: refusing to start: {why}");
                std::process::exit(2);
            }
            let Ok(at) = listen.parse::<std::net::SocketAddr>() else {
                refuse("--listen is not an address and port, which --machines needs");
            };
            let list = std::path::PathBuf::from(list);
            match machines::private_listen(&list, &name, at.port()) {
                Ok(p) if p.ip() == at.ip() => {
                    refuse("--machine's listed address is the --listen address")
                }
                Ok(p) => Some((p, list)),
                Err(why) => refuse(&why),
            }
        }
        _ => {
            eprintln!("gatewayd: refusing to start: --machines and --machine go together");
            std::process::exit(2);
        }
    };
    let tokens_file = tokens.clone();
    // The tokens file is read again when it changes, so a Soul paired while the gateway runs signs in at once (C3).
    let read = Source::open(std::path::Path::new(&tokens));
    let (Ok((source, tokens)), Ok(build)) = (read, from_hex(&build)) else {
        eprintln!("gatewayd: the tokens file or the build hash could not be read");
        std::process::exit(2);
    };
    let receipts = arg("--receipts").map_or_else(Receipts::off, |d| Receipts::to_dir(d.into()));
    let gw = Gateway::with_receipts(tokens, build, stderr_log(), receipts);
    let _ = gw.tokens_file.set(source);
    // The world's client floor (#6544): the pin's copy the front door reads, read again when it changes.
    match std::env::var_os("GATEWAYD_CLIENT_PIN").filter(|p| !p.is_empty()) {
        Some(pin) => {
            let floor = gatewayd::floor::Floor::open(pin.into());
            floor.current(&gw.log);
            let _ = gw.floor.set(floor);
        }
        None => {
            (gw.log)("no client floor (GATEWAYD_CLIENT_PIN unset): no client is refused as too old")
        }
    }
    let control_path = PathBuf::from(&tokens_file).with_file_name(gatewayd::control::NAME);
    let control_listener = match gatewayd::control::bind(&control_path).await {
        Ok(listener) => listener,
        Err(name) => {
            eprintln!("gatewayd: {name}");
            std::process::exit(1);
        }
    };
    tokio::spawn(gatewayd::control::run(
        gw.clone(),
        control_path,
        control_listener,
    ));
    if let Some(path) = arg("--view-key") {
        let key = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| ViewKey::read(&t));
        let Some(key) = key else {
            eprintln!("gatewayd: --view-key is a file of 64 hex digits");
            std::process::exit(2);
        };
        let _ = gw.view_key.set(key);
    }
    if let (Some(addr), Some(key)) = (arg("--mailbox"), arg("--mailbox-key")) {
        let Ok(key) = std::fs::read_to_string(&key) else {
            eprintln!("gatewayd: the mailbox key could not be read");
            std::process::exit(2);
        };
        let key = key.trim().to_owned();
        let _ = gw.mailbox.set(mailbox::Mailbox { addr, key });
        tokio::spawn(mailbox::run(gw.clone()));
    }
    if args.iter().any(|a| a == "--creator-authority-required")
        && (arg("--creator").is_none() || arg("--directory").is_none())
    {
        eprintln!("gatewayd: required creator authority needs --creator and --directory");
        std::process::exit(2);
    }
    if let (Some(c), Some(directory)) = (arg("--creator"), arg("--directory")) {
        let Some(creator) = c.split_once('-').and_then(|(scope, n)| {
            Id::new(
                Scope(from_hex(scope).ok()?.try_into().ok()?),
                n.parse().ok()?,
            )
        }) else {
            eprintln!("gatewayd: --creator is <32 hex>-<counter>");
            std::process::exit(2);
        };
        let _ = gw.exchange.set(creator::Exchange {
            creator,
            directory,
            authority_required: args.iter().any(|a| a == "--creator-authority-required"),
        });
    }
    match arg("--entries") {
        Some(dir) => match gatewayd::entries::Entries::open(std::path::Path::new(&dir)) {
            Ok(e) => {
                (gw.log)(&format!(
                    "entries: {} served at {}",
                    e.current().count,
                    gatewayd::entries::PATH
                ));
                let _ = gw.entries.set(e);
            }
            Err(why) => {
                eprintln!("gatewayd: --entries cannot be served: {why}");
                std::process::exit(2);
            }
        },
        None => eprintln!(
            "gatewayd: no --entries: paired clients get none of the world's kinds (#3760)"
        ),
    }
    if let Some(dir) = arg("--uploads") {
        let program = arg("--assets-check").map_or_else(
            || {
                std::env::current_exe()
                    .ok()
                    .and_then(|e| e.parent().map(|p| p.join("assets-check")))
                    .unwrap_or_default()
            },
            PathBuf::from,
        );
        let limits = gatewayd::uploads::limits(arg).unwrap_or_else(|why| {
            eprintln!("gatewayd: {why}");
            std::process::exit(2);
        });
        match gatewayd::uploads::Uploads::open(
            std::path::Path::new(&dir),
            program,
            args.iter().any(|a| a == "--uploads-hold"),
        ) {
            Ok(u) => {
                let u = u.with_limits(limits);
                let used = u.used();
                (gw.log)(&format!(
                    "uploads: {} files, {} bytes held, of {} and {}",
                    used.count, used.bytes, limits.count, limits.bytes
                ));
                (gw.log)(&format!("uploads: taken at {}", gatewayd::uploads::PATH));
                let _ = gw.uploads.set(u);
            }
            Err(why) => {
                eprintln!("gatewayd: --uploads cannot be taken: {why}");
                std::process::exit(2);
            }
        }
    }
    // Words kept for an away Soul: on for every placed world (place-world.sh, `release.sh inbox apply`, #6535).
    // Data stays private beside this world's gateway (0600 files in a 0700 folder) and never reaches a log.
    if let Some(path) = arg("--inbox-dir") {
        let token_path = PathBuf::from(&tokens_file);
        let profiles = token_path.with_file_name(format!(
            "{}.souls",
            token_path.file_name().unwrap_or_default().to_string_lossy()
        ));
        // #7147: the folder is this gateway's alone; while another holds it (a restart that overlaps), it waits,
        // before it listens, so no word said to an away Soul goes uncaptured or is discarded meanwhile.
        match gatewayd::inbox::Runtime::open_when_free(PathBuf::from(path), profiles, &*gw.log)
            .await
        {
            Ok(runtime) => {
                // The away bell (#5864) rings only endpoints an owner registers. `--bell-loopback` is for local
                // tests: plain http to this machine's loopback. `--bell-grace-ms` is how long a word waits first.
                let grace = arg("--bell-grace-ms")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(30_000);
                runtime.bell_options(
                    args.iter().any(|a| a == "--bell-loopback"),
                    std::time::Duration::from_millis(grace),
                );
                let _ = gw.inbox.set(runtime.clone());
                runtime.restore(&gw);
            }
            Err(e) => {
                eprintln!("gatewayd: inbox-store-unreadable ({})", e.kind());
                std::process::exit(2);
            }
        }
    }
    let views = arg("--views").map_or_else(
        || PathBuf::from(&world).with_extension("views"),
        PathBuf::from,
    );
    tokio::spawn(gatewayd::views::run(gw.clone(), views));
    if let (Some(socket), Some(name)) = (arg("--wake"), arg("--world-name")) {
        // Off the socket's task: one line to the local daemon, its answer read and dropped.
        let wake_socket = socket.clone();
        let say = move |line: String| {
            let socket = wake_socket.clone();
            std::thread::spawn(move || {
                use std::io::{Read, Write};
                match std::os::unix::net::UnixStream::connect(&socket) {
                    Ok(mut s) => {
                        let _ = s.write_all(format!("{line}\n").as_bytes());
                        let _ = s.read(&mut [0u8; 64]);
                    }
                    Err(e) => eprintln!("gatewayd: {line}: {e}"),
                }
            });
        };
        let (wake, wake_name) = (say, name.clone());
        gw.link
            .set_wake(Arc::new(move || wake(format!("wake {wake_name}"))));
        // #6531: whether any agent could see the world, so the daemon wakes it for its due changes only then; told
        // now (none yet), and each time that changes.
        let _ = gw
            .agents
            .set(gatewayd::agents::start(PathBuf::from(socket), name));
        gw.tell_agents();
    }
    tokio::spawn(world_link::run(gw.clone(), PathBuf::from(world)));
    // A grant with no socket past the resume window is let go; the hub's gauge is logged every 5 min.
    tokio::spawn(gatewayd::tidy(gw.clone()));
    // The tokens file is looked at every 2 s, so a pairing or a revoke (W9, #2827) holds within seconds. It is read
    // through the source, which reads it only when it changed and keeps the tokens minted in memory (a helper's,
    // #3727, and a browser's): replacing the store whole dropped them within 2 s.
    let reread = gw.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            if let Some(f) = reread.tokens_file.get() {
                f.refresh(&reread.tokens);
            }
        }
    });
    let listener = match tokio::net::TcpListener::bind(&listen).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("gatewayd: listen: {e}");
            std::process::exit(1);
        }
    };
    if let Ok(addr) = listener.local_addr() {
        println!("listening {addr}");
    }
    // The machines' listener, awaited in the same drain as the sockets: on another machine every request comes through it.
    let mut machines_served = None;
    if let Some((at, list)) = private {
        // #7520: an address not up yet at start is bound once it is; loopback serves meanwhile.
        let first = match listen::first(at) {
            Ok(first) => first,
            Err(e) => {
                eprintln!("gatewayd: listen for the machines on {at}: {e}");
                std::process::exit(1);
            }
        };
        machines_served = Some(gatewayd::listed::serve_when_up(
            first,
            list,
            machines::owner(),
            socket::router(gw.clone()),
            gw.closing.subscribe(),
            gw.log.clone(),
            std::net::TcpListener::bind,
        ));
    }
    // Stop accepting first, then close every signed-in socket with 1012; exit once they are closed, or after DRAIN.
    let stopping = {
        let gw = gw.clone();
        async move {
            stop_asked().await;
            (gw.log)("stopping: sockets close with 1012");
            gw.closing.send_replace(true);
        }
    };
    if let Err(e) = axum::serve(listener, socket::router(gw.clone()))
        .with_graceful_shutdown(stopping)
        .await
    {
        eprintln!("gatewayd: {e}");
        std::process::exit(1);
    }
    // #7045: within the same drain, the words handed to the kept-words writer are written before the process ends.
    let _ = tokio::time::timeout(DRAIN, async {
        if let Some(served) = machines_served {
            let _ = served.await;
        }
        while gw.closing.receiver_count() > 0
            || gw.inbox.get().is_some_and(|inbox| inbox.waiting() > 0)
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    (gw.log)("stopped");
}

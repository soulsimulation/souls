//! The gateway's listener for the machines (#7348): on a machine of a machines list of more than one, the gateway
//! listens on this machine's listed private address too (`--machines <list> --machine <name>`), where machine 1's
//! front and relay reach a world placed here (#6540's route). There it answers only a source the list names, read at
//! each connection as the directory's private listener does (#6539): any other gets 403 at once, nothing read from it,
//! and is closed. Loopback is unchanged.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};

/// The answer to a source the machines list does not name: written without reading anything, then closed.
pub const NOT_LISTED: &[u8] = b"HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain\r\nContent-Length: 21\r\nConnection: close\r\n\r\nnot-a-listed-machine\n";

/// A listener that hands on only the connections from a listed machine.
pub struct Listed {
    inner: TcpListener,
    machines: PathBuf,
    owner: u32,
}

impl Listed {
    /// `inner`, letting in only the machines `machines` lists (a list root owns, or `SOULS_MACHINES_OWNER`'s user).
    pub fn new(inner: TcpListener, machines: PathBuf) -> Listed {
        Listed::owned_by(inner, machines, machines::owner())
    }

    /// [`Listed::new`] with the list belonging to user `owner`.
    pub fn owned_by(inner: TcpListener, machines: PathBuf, owner: u32) -> Listed {
        Listed {
            inner,
            machines,
            owner,
        }
    }
}

impl axum::serve::Listener for Listed {
    type Io = TcpStream;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (TcpStream, SocketAddr) {
        loop {
            let (stream, peer) = match self.inner.accept().await {
                Ok(c) => c,
                // Out of descriptors, or a connection reset before it was taken: the next one, a moment later.
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    continue;
                }
            };
            if machines::listed_as(&self.machines, peer.ip(), self.owner) {
                return (stream, peer);
            }
            let _ = stream.try_write(NOT_LISTED);
        }
    }

    fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.inner.local_addr()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn get(at: SocketAddr) -> String {
        let mut s = TcpStream::connect(at).await.unwrap();
        let _ = s
            .write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            .await;
        let mut out = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut out)).await;
        String::from_utf8_lossy(&out).into_owned()
    }

    /// #7348 A2: on the machines' listener, an unlisted source gets 403 and the router never sees it; a listed one is
    /// served.
    #[tokio::test]
    async fn t7348_only_a_listed_source_reaches_the_gateway() {
        let dir = std::env::temp_dir().join(format!("gatewayd-listed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let me = std::fs::metadata(&dir).unwrap().uid();
        let list = |name: &str, address: &str| {
            let f = dir.join(name);
            std::fs::write(
                &f,
                format!(r#"{{"schema": "souls/machines/1", "machines": {{"m1": {{"address": "{address}"}}}}}}"#),
            )
            .unwrap();
            // The list must be its owner's alone, whatever the umask.
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
            f
        };
        let serve = |machines: PathBuf| async move {
            let inner = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let at = inner.local_addr().unwrap();
            let app =
                axum::Router::new().route("/", axum::routing::get(|| async { "the gateway" }));
            tokio::spawn(async move {
                let _ = axum::serve(Listed::owned_by(inner, machines, me), app).await;
            });
            at
        };
        let refused = serve(list("other.json", "10.0.0.9")).await;
        let answer = get(refused).await;
        assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
        assert!(
            answer.ends_with("not-a-listed-machine\n") && !answer.contains("the gateway"),
            "{answer}"
        );
        let let_in = serve(list("me.json", "127.0.0.1")).await;
        let answer = get(let_in).await;
        assert!(
            answer.starts_with("HTTP/1.1 200") && answer.ends_with("the gateway"),
            "{answer}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

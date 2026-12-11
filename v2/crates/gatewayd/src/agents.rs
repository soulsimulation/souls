//! Latest agent presence delivered in acknowledgment order to the alarm daemon (#6531).
//! Socket callbacks only replace a watch value; one task owns transport and retries failed delivery.
//! Positive presence is reconciled periodically across gateway lifetimes; zero is transition-only.

use std::{future::Future, io, path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    sync::watch,
};

const RETRY: Duration = Duration::from_millis(250);
// Well inside the daemon's ten-minute quiet interval. An old gateway's fully read zero may still
// reach the daemon after that gateway exits and its replacement has already acknowledged one.
const REASSERT: Duration = Duration::from_secs(60);

pub fn start(socket: PathBuf, name: String) -> crate::Agents {
    let (tx, rx) = watch::channel(None);
    tokio::spawn(run(rx, move |n| {
        let (socket, name) = (socket.clone(), name.clone());
        async move { tell(&socket, &name, n).await }
    }));
    Arc::new(move |n| {
        tx.send_replace(Some(n));
    })
}

async fn run<F, Fut>(mut latest: watch::Receiver<Option<usize>>, mut send: F)
where
    F: FnMut(usize) -> Fut,
    Fut: Future<Output = io::Result<()>>,
{
    let mut acknowledged = None;
    let mut reassert_at = tokio::time::Instant::now() + REASSERT;
    loop {
        let wanted = *latest.borrow_and_update();
        if wanted == acknowledged {
            tokio::select! {
                changed = latest.changed() => {
                    if changed.is_err() {
                        return;
                    }
                }
                _ = tokio::time::sleep_until(reassert_at), if wanted.is_some_and(|n| n > 0) => {
                    acknowledged = None;
                }
            }
            continue;
        }
        let Some(n) = wanted else { continue };
        match send(n).await {
            Ok(()) => {
                acknowledged = Some(n);
                reassert_at = tokio::time::Instant::now() + REASSERT;
            }
            Err(e) => {
                // Delivery may have reached the daemon before its connection failed. Even if the desired
                // value returns to the previously acknowledged one, it must now be delivered again.
                acknowledged = None;
                eprintln!("gatewayd: agents-not-acknowledged ({})", e.kind());
                if latest.has_changed().is_err() {
                    return;
                }
                tokio::time::sleep(RETRY).await;
            }
        }
    }
}

async fn tell(socket: &std::path::Path, name: &str, n: usize) -> io::Result<()> {
    let mut stream = UnixStream::connect(socket).await?;
    stream
        .write_all(format!("agents {name} {n}\n").as_bytes())
        .await?;
    // Do not abandon a submitted request on a response timeout: the daemon could still handle that old
    // count after a newer connection. It bounds line ingestion to 2s, then replies after handling. There
    // is no end-to-end ack deadline; a stalled daemon must resume or close before the next count is sent.
    let mut answer = [0; 3];
    stream.read_exact(&mut answer).await?;
    if answer != *b"ok\n" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "agents-refused"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{pin::Pin, sync::Mutex, task::Poll};
    use tokio::{io::AsyncBufReadExt, net::UnixListener, sync::oneshot};

    async fn poll_once<F: Future>(mut future: Pin<&mut F>) -> Poll<F::Output> {
        std::future::poll_fn(|cx| Poll::Ready(future.as_mut().poll(cx))).await
    }

    #[tokio::test]
    async fn a_reconnect_cannot_overtake_the_unacknowledged_zero() {
        let (tx, rx) = watch::channel(Some(0));
        let sent = Arc::new(Mutex::new(Vec::new()));
        let held = sent.clone();
        let worker = run(rx, move |n| {
            let (answer, wait) = oneshot::channel();
            held.lock().unwrap().push((n, answer));
            async move { wait.await.unwrap() }
        });
        tokio::pin!(worker);
        assert!(poll_once(worker.as_mut()).await.is_pending());
        tx.send_replace(Some(1));
        assert!(poll_once(worker.as_mut()).await.is_pending());
        assert_eq!(sent.lock().unwrap().len(), 1, "one transport in flight");
        let (n, answer) = sent.lock().unwrap().remove(0);
        assert_eq!(n, 0);
        answer.send(Ok(())).unwrap();
        assert!(poll_once(worker.as_mut()).await.is_pending());
        let (n, answer) = sent.lock().unwrap().remove(0);
        assert_eq!(n, 1, "latest state follows the old acknowledgment");
        // Several transitions while this request is pending collapse to the latest value.
        tx.send_replace(Some(0));
        tx.send_replace(Some(1));
        answer.send(Ok(())).unwrap();
        assert!(poll_once(worker.as_mut()).await.is_pending());
        assert!(sent.lock().unwrap().is_empty());
        drop(tx);
        worker.await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_replacement_reasserts_presence_after_an_old_gateways_zero_arrives_late() {
        let (old_tx, old_rx) = watch::channel(Some(0));
        let request = Arc::new(Mutex::new(None));
        let held = request.clone();
        let mut old_worker = Box::pin(run(old_rx, move |n| {
            let (answer, wait) = oneshot::channel();
            *held.lock().unwrap() = Some((n, answer));
            async move { wait.await.unwrap() }
        }));
        assert!(poll_once(old_worker.as_mut()).await.is_pending());
        // The daemon has read the line but not enqueued it. Losing the gateway does not cancel that line.
        drop(old_worker);
        drop(old_tx);

        let applied = Arc::new(Mutex::new(Vec::new()));
        let received = applied.clone();
        let (tx, rx) = watch::channel(Some(0));
        let mut replacement = Box::pin(run(rx, move |n| {
            received.lock().unwrap().push(n);
            std::future::ready(Ok(()))
        }));
        assert!(poll_once(replacement.as_mut()).await.is_pending());
        tx.send_replace(Some(1));
        assert!(poll_once(replacement.as_mut()).await.is_pending());
        assert_eq!(*applied.lock().unwrap(), [0, 1]);

        let (old_count, old_answer) = request.lock().unwrap().take().unwrap();
        applied.lock().unwrap().push(old_count);
        assert!(old_answer.send(Ok(())).is_err(), "old gateway is gone");
        assert_eq!(applied.lock().unwrap().last(), Some(&0));
        tokio::time::advance(REASSERT / 2).await;
        // Coalesced transitions must not postpone the periodic reassertion.
        tx.send_replace(Some(0));
        tx.send_replace(Some(1));
        assert!(poll_once(replacement.as_mut()).await.is_pending());
        tokio::time::advance(REASSERT / 2).await;
        assert!(poll_once(replacement.as_mut()).await.is_pending());
        assert_eq!(*applied.lock().unwrap(), [0, 1, 0, 1]);
        tokio::time::advance(REASSERT).await;
        assert!(poll_once(replacement.as_mut()).await.is_pending());
        assert_eq!(*applied.lock().unwrap(), [0, 1, 0, 1, 1]);

        // A normal detach sends zero once. Reconciliation must not continually reset the quiet interval.
        tx.send_replace(Some(0));
        assert!(poll_once(replacement.as_mut()).await.is_pending());
        tokio::time::advance(Duration::from_secs(20 * 60)).await;
        assert!(poll_once(replacement.as_mut()).await.is_pending());
        assert_eq!(*applied.lock().unwrap(), [0, 1, 0, 1, 1, 0]);
        drop(tx);
        replacement.await;
    }

    struct Socket(PathBuf);
    impl Socket {
        fn new() -> (Self, UnixListener) {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "agents-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            let listener = UnixListener::bind(&path).unwrap();
            (Self(path), listener)
        }
    }
    impl Drop for Socket {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    async fn receive(listener: &UnixListener) -> (String, tokio::io::BufReader<UnixStream>) {
        let (stream, _) = listener.accept().await.unwrap();
        let mut reader = tokio::io::BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).await.unwrap();
        (line, reader)
    }

    #[tokio::test]
    async fn failed_transport_retries_the_latest_state_without_another_transition() {
        let (socket, listener) = Socket::new();
        let (tx, rx) = watch::channel(Some(0));
        let path = socket.0.clone();
        let worker = tokio::spawn(run(rx, move |n| {
            let path = path.clone();
            async move { tell(&path, "test-world", n).await }
        }));
        tokio::time::timeout(Duration::from_secs(3), async {
            let (line, first) = receive(&listener).await;
            assert_eq!(line, "agents test-world 0\n");
            tx.send_replace(Some(1));
            drop(first); // EOF before acknowledgment: the old zero is not retried.
            let (line, mut second) = receive(&listener).await;
            assert_eq!(line, "agents test-world 1\n");
            second.get_mut().write_all(b"no\n").await.unwrap();
            drop(second); // Refusal also must not cache the attempted one as acknowledged.
            let (line, mut third) = receive(&listener).await;
            assert_eq!(line, "agents test-world 1\n");
            third.get_mut().write_all(b"ok\n").await.unwrap();
            tx.send_replace(Some(0));
            let (line, fourth) = receive(&listener).await;
            assert_eq!(line, "agents test-world 0\n");
            tx.send_replace(Some(1));
            drop(fourth); // Zero may have applied: the earlier acknowledgment of one is now obsolete.
            let (line, mut fifth) = receive(&listener).await;
            assert_eq!(line, "agents test-world 1\n");
            fifth.get_mut().write_all(b"ok\n").await.unwrap();
            drop(tx);
            worker.await.unwrap();
        })
        .await
        .unwrap();
    }
}

//! The world's client floor (#6544): the oldest Soul client it accepts, the pin's `minVersion` (#6398), read from the
//! pin's copy the front door reads (`GATEWAYD_CLIENT_PIN`). A client says its version on the socket's request,
//! `souls-client: soul/<x.y.z>`; one under the floor is refused by name in the gateway's first frame
//! ([`CLIENT_TOO_OLD`]) and closed. No header, or one that is not `soul/<x.y.z>`, is accepted: a page's view socket
//! sends none, and neither does a client from before #6544. This stops an honest old client; the world's own checks
//! on every intent are what protect it. No setting, no file or an unreadable one means no floor: nobody is refused.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use replica::rules::json;

use crate::Log;

/// The name a client under the floor is refused by, in field 3 of the gateway's first frame and in its close.
pub const CLIENT_TOO_OLD: &str = "client.too-old";
/// The close code that follows it: 1008, Policy Violation.
pub const TOO_OLD: u16 = 1008;
/// The longest pin file read; the pin is a few hundred bytes.
const PIN_MOST: u64 = 64 * 1024;

/// A version, compared as three numbers, never as text.
pub type Version = (u64, u64, u64);

/// `x.y.z` as three numbers; anything else is `None`.
pub fn version(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|p| {
        (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            .then(|| p.parse::<u64>().ok())
            .flatten()
    });
    let v = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(v)
}

/// The version a socket's `souls-client` header says, when it is `soul/<x.y.z>`.
pub fn said(header: Option<&str>) -> Option<Version> {
    version(header?.strip_prefix("soul/")?)
}

type Stamp = (Option<SystemTime>, u64, u64);

fn stamp(path: &Path) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok(), m.len(), m.ino()))
}

/// The pin file, read again when its time, length or inode changes, so a new floor needs no restart.
pub struct Floor {
    path: PathBuf,
    /// The file's stamp at the last read (`None` inside: there was no file), and the floor it gave.
    seen: Mutex<Option<(Option<Stamp>, Option<Version>)>>,
}

impl Floor {
    pub fn open(path: PathBuf) -> Floor {
        Floor {
            path,
            seen: Mutex::new(None),
        }
    }

    /// The floor now: read again only when the file changed, and said in the log each time it is read.
    pub fn current(&self, log: &Log) -> Option<Version> {
        let now = stamp(&self.path);
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, floor)) = *seen
            && at == now
        {
            return floor;
        }
        let floor = match self.read() {
            Ok(v) => {
                log(&format!("client floor {}.{}.{}", v.0, v.1, v.2));
                Some(v)
            }
            Err(why) => {
                log(&format!(
                    "no client floor ({why}): no client is refused as too old"
                ));
                None
            }
        };
        *seen = Some((now, floor));
        floor
    }

    fn read(&self) -> Result<Version, String> {
        use std::io::Read;
        let mut text = String::new();
        std::fs::File::open(&self.path)
            .and_then(|f| f.take(PIN_MOST).read_to_string(&mut text))
            .map_err(|e| format!("the pin file: {e}"))?;
        let pin = json::parse(&text).map_err(|e| format!("the pin file: {e}"))?;
        pin.get("minVersion")
            .and_then(json::Value::str)
            .and_then(version)
            .ok_or_else(|| "the pin has no minVersion \"x.y.z\"".to_owned())
    }

    /// Whether a socket whose `souls-client` header is `header` is under the floor. No header, or one not
    /// `soul/<x.y.z>`, never is.
    pub fn refuses(&self, header: Option<&str>, log: &Log) -> bool {
        said(header).is_some_and(|v| self.current(log).is_some_and(|floor| v < floor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_three_numbers() {
        assert_eq!(version("0.4.2"), Some((0, 4, 2)));
        assert_eq!(version("10.0.11"), Some((10, 0, 11)));
        for bad in [
            "",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1..2",
            "-1.2.3",
            "+1.2.3",
            "1.2.3-rc1",
            " 1.2.3",
        ] {
            assert_eq!(version(bad), None, "{bad:?}");
        }
        // As numbers, never as text: 0.10.0 is after 0.9.0.
        assert!(version("0.10.0") > version("0.9.0"));
    }

    #[test]
    fn only_soul_and_a_version_is_said() {
        assert_eq!(said(Some("soul/0.1.0")), Some((0, 1, 0)));
        for other in [
            None,
            Some("nonsense"),
            Some("soul/"),
            Some("souls-client/1.2.0"),
            Some("eden.mjs/0.9"),
        ] {
            assert_eq!(said(other), None, "{other:?}");
        }
    }
}

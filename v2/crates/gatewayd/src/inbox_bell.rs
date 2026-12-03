//! The away bell (#5864): one endpoint per Soul, registered by that Soul's own client, rung when a word is kept
//! while the Soul's own machine is away. Opt-in: nothing rings until the owner registers an endpoint.
//!
//! The notice carries no words, only the count waiting, signed with the owner's key (HMAC-SHA256 of the body). The
//! words stay in the kept inbox until a client of that Soul reads and acknowledges them. Attempts are bounded and
//! charged to the same budget as a wake (4 an hour, 24 a day); a failure is kept as a plain result the owner's client
//! reads when it next connects. The endpoint is the owner's own agent: the gateway never runs a Soul.
use replica::encode::{from_hex, to_hex};
use replica::ids::sha256;
use replica::rules::json::{self, Value as Json};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::IpAddr;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::time::Duration;

pub const HOUR: usize = 4;
pub const DAY: usize = 24;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const HOUR_MS: i64 = 60 * 60 * 1000;
const URL_BYTES: usize = 512;
const FILE_BYTES: u64 = 8 * 1024;
/// Attempts of one notice and the waits between them. A notice is charged once, however many attempts it takes.
pub const ATTEMPTS: usize = 3;
pub const BACKOFF: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(8)];
pub const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct Bell {
    pub url: String,
    key: [u8; 32],
    sent: Vec<i64>,
    /// The last plain result: `registered`, `ok`, `unreachable`, `refused <status>`, `wake-budget-exhausted`.
    pub state: String,
    pub at: i64,
}
impl Bell {
    fn json(&self, grant: &str) -> Json {
        Json::object([
            ("grant", Json::s(grant)),
            ("url", Json::s(&self.url)),
            ("key", Json::s(&to_hex(&self.key))),
            (
                "sent",
                Json::Arr(self.sent.iter().map(|t| Json::Int((*t).into())).collect()),
            ),
            ("state", Json::s(&self.state)),
            ("at", Json::Int(self.at.into())),
        ])
    }
    fn read(v: &Json) -> Option<(String, Self)> {
        let key: [u8; 32] = from_hex(v.get("key")?.str()?).ok()?.try_into().ok()?;
        let int = |j: &Json| match j {
            Json::Int(n) => i64::try_from(*n).ok(),
            _ => None,
        };
        let sent = v
            .get("sent")?
            .arr()?
            .iter()
            .map(int)
            .collect::<Option<Vec<_>>>()?;
        Some((
            v.get("grant")?.str()?.to_owned(),
            Self {
                url: v.get("url")?.str()?.to_owned(),
                key,
                sent,
                state: v.get("state")?.str()?.to_owned(),
                at: int(v.get("at")?)?,
            },
        ))
    }
    /// What the owner's client is told: never the key.
    pub fn view(&self, now: i64) -> Json {
        let (hour, day) = self.counts(now);
        Json::object([
            ("url", Json::s(&self.url)),
            ("state", Json::s(&self.state)),
            ("at", Json::Int(self.at.into())),
            (
                "sent",
                Json::object([
                    ("hour", Json::Int(hour as i128)),
                    ("day", Json::Int(day as i128)),
                ]),
            ),
        ])
    }
    fn counts(&self, now: i64) -> (usize, usize) {
        let day = self.sent.iter().filter(|t| now - **t < DAY_MS).count();
        let hour = self.sent.iter().filter(|t| now - **t < HOUR_MS).count();
        (hour, day)
    }
    /// Charges one notice to the budget, or says it is spent.
    pub fn charge(&mut self, now: i64) -> bool {
        self.sent.retain(|t| now - *t < DAY_MS);
        let (hour, day) = self.counts(now);
        if hour >= HOUR || day >= DAY {
            return false;
        }
        self.sent.push(now);
        true
    }
    pub fn sign(&self, body: &str) -> String {
        format!("sha256={}", to_hex(&hmac(&self.key, body.as_bytes())))
    }
}

pub struct Bells {
    dir: PathBuf,
    map: BTreeMap<String, Bell>,
    /// A refused registration, told once to the Soul that asked; never stored.
    refused: BTreeMap<String, &'static str>,
}
impl Bells {
    /// One file per Soul under `bells/` beside the kept inbox. An unreadable file rings nothing; it never stops the
    /// gateway or the inbox.
    pub fn open(dir: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        let mut map = BTreeMap::new();
        for f in fs::read_dir(&dir)? {
            let path = f?.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let mut raw = String::new();
            let Ok(file) = File::open(&path) else {
                continue;
            };
            if file.take(FILE_BYTES + 1).read_to_string(&mut raw).is_err()
                || raw.len() as u64 > FILE_BYTES
            {
                continue;
            }
            if let Some((grant, bell)) = json::parse(&raw).ok().as_ref().and_then(Bell::read)
                && path == file_of(&dir, &grant)
            {
                map.insert(grant, bell);
            }
        }
        Ok(Self {
            dir,
            map,
            refused: BTreeMap::new(),
        })
    }
    pub fn get(&self, grant: &str) -> Option<&Bell> {
        self.map.get(grant)
    }
    pub fn get_mut(&mut self, grant: &str) -> Option<&mut Bell> {
        self.map.get_mut(grant)
    }
    pub fn set(&mut self, grant: &str, url: String, key: [u8; 32], now: i64) -> io::Result<()> {
        // A new endpoint keeps the Soul's spent budget: re-registering never buys more notices.
        let sent = self
            .map
            .get(grant)
            .map(|b| b.sent.clone())
            .unwrap_or_default();
        let bell = Bell {
            url,
            key,
            sent,
            state: "registered".into(),
            at: now,
        };
        self.refused.remove(grant);
        self.save(grant, bell)
    }
    pub fn refuse(&mut self, grant: &str, why: &'static str) {
        self.refused.insert(grant.to_owned(), why);
    }
    pub fn save(&mut self, grant: &str, bell: Bell) -> io::Result<()> {
        let raw = bell.json(grant).to_json();
        let file = file_of(&self.dir, grant);
        let tmp = file.with_extension("pending");
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(raw.as_bytes())?;
        f.sync_all()?;
        fs::rename(tmp, file)?;
        self.map.insert(grant.to_owned(), bell);
        Ok(())
    }
    pub fn remove(&mut self, grant: &str) -> io::Result<()> {
        self.map.remove(grant);
        match fs::remove_file(file_of(&self.dir, grant)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
    /// The frame's `bell`: the registration and its last result, a refusal once, or null.
    pub fn view(&mut self, grant: &str, now: i64) -> Json {
        if let Some(b) = self.map.get(grant) {
            return b.view(now);
        }
        match self.refused.remove(grant) {
            Some(why) => Json::object([("refused", Json::s(why))]),
            None => Json::Null,
        }
    }
}
fn file_of(dir: &std::path::Path, grant: &str) -> PathBuf {
    dir.join(format!("{}.json", to_hex(&sha256(grant.as_bytes()))))
}

/// HMAC-SHA256 (RFC 2104) over the workspace's own SHA-256.
pub fn hmac(key: &[u8; 32], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    block[..32].copy_from_slice(key);
    let mut inner = block.map(|b| b ^ 0x36).to_vec();
    inner.extend_from_slice(message);
    let mut outer = block.map(|b| b ^ 0x5c).to_vec();
    outer.extend_from_slice(&sha256(&inner));
    sha256(&outer)
}

/// The endpoint the owner names: `https`, or plain `http` to this machine's loopback only when the gateway runs with
/// `--bell-loopback` (local tests). No credentials, no private or loopback address otherwise.
pub fn check_url(url: &str, loopback: bool) -> Result<(), &'static str> {
    if url.len() > URL_BYTES
        || !url.is_ascii()
        || url
            .chars()
            .any(|c| c.is_ascii_whitespace() || c.is_ascii_control())
    {
        return Err("bell-url-invalid");
    }
    let (https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("bell-url-not-https");
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("bell-url-invalid");
    }
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let host = host.to_ascii_lowercase();
    let local = host == "localhost"
        || host.ends_with(".localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified()
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        });
    let loopback_host = host == "127.0.0.1" || host == "localhost" || host == "::1";
    match (https, local) {
        (_, true) if loopback && loopback_host => Ok(()),
        (_, true) => Err("bell-url-private"),
        (true, false) => Ok(()),
        (false, false) => Err("bell-url-not-https"),
    }
}

/// One POST, on a blocking thread, bounded by [`TIMEOUT`]; no redirects. The plain result.
pub fn post(url: &str, body: &str, signature: &str) -> String {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    match agent
        .post(url)
        .header("content-type", "application/json")
        .header("x-souls-bell", signature)
        .send(body)
    {
        Ok(r) if r.status().is_success() => "ok".into(),
        Ok(r) => format!("refused {}", r.status().as_u16()),
        Err(_) => "unreachable".into(),
    }
}

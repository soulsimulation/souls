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
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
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
    /// A removed bell stays as a record with an empty URL, so its spent budget outlives off then on.
    map: BTreeMap<String, Bell>,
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
        Ok(Self { dir, map })
    }
    /// The Soul's registered bell; a removed one (its budget record only) is none.
    pub fn get(&self, grant: &str) -> Option<&Bell> {
        self.map.get(grant).filter(|b| !b.url.is_empty())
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
        self.save(grant, bell)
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
    /// The owner's `away bell off`: nothing rings, but the notices already sent still count against the budget.
    pub fn remove(&mut self, grant: &str, now: i64) -> io::Result<()> {
        let Some(old) = self.map.get(grant).cloned() else {
            return Ok(());
        };
        let mut sent = old.sent;
        sent.retain(|t| now - *t < DAY_MS);
        if sent.is_empty() {
            return self.forget(grant);
        }
        let record = Bell {
            url: String::new(),
            key: [0; 32],
            sent,
            state: "removed".into(),
            at: now,
        };
        self.save(grant, record)
    }
    /// The Soul is no longer this gateway's to hold words for (token revoked, Soul retired): drop everything.
    pub fn forget(&mut self, grant: &str) -> io::Result<()> {
        self.map.remove(grant);
        match fs::remove_file(file_of(&self.dir, grant)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
    /// The frame's `bell`: the registration and its last result, or null.
    pub fn view(&self, grant: &str, now: i64) -> Json {
        self.get(grant).map_or(Json::Null, |b| b.view(now))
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
    let host = host.strip_suffix('.').unwrap_or(&host);
    // A literal is checked here; a name (including 127.1 or 2130706433, which resolve to loopback) is checked again
    // on every attempt by the resolver, which refuses any address that is not public.
    let ip = host.parse::<IpAddr>().ok();
    let local = host == "localhost"
        || host.ends_with(".localhost")
        || ip.is_some_and(|ip| !public(ip));
    let loopback_host = host == "localhost" || ip.is_some_and(|ip| loopback_ip(ip));
    match (https, local) {
        (_, true) if loopback && loopback_host => Ok(()),
        (_, true) => Err("bell-url-private"),
        (true, false) => Ok(()),
        (false, false) => Err("bell-url-not-https"),
    }
}

fn mapped(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = v6.segments();
    // ::ffff:a.b.c.d (mapped), ::a.b.c.d (compatible) and 64:ff9b::a.b.c.d (NAT64) all reach an IPv4 address.
    let v4 = || Ipv4Addr::from(((s[6] as u32) << 16) | s[7] as u32);
    match s {
        [0, 0, 0, 0, 0, 0xffff, _, _] | [0x64, 0xff9b, 0, 0, 0, 0, _, _] => Some(v4()),
        [0, 0, 0, 0, 0, 0, _, _] if !(s[6] == 0 && s[7] <= 1) => Some(v4()),
        _ => None,
    }
}
fn loopback_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback() || mapped(v6).is_some_and(|v4| v4.is_loopback()),
    }
}
/// An address on the public internet: not loopback, private, shared (100.64/10), link-local, multicast, reserved,
/// documentation or unspecified, however it is written.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(a == 0
                || a == 10
                || a == 127
                || a >= 224
                || (a == 100 && (64..128).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..32).contains(&b))
                || (a == 192 && b == 168)
                || (a == 192 && b == 0 && (c == 0 || c == 2))
                || (a == 198 && (18..20).contains(&b))
                || (a == 198 && b == 51 && c == 100)
                || (a == 203 && b == 0 && c == 113))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = mapped(v6) {
                return public(IpAddr::V4(v4));
            }
            let s = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || (s[0] & 0xff00) == 0xff00
                || (s[0] == 0x2001 && s[1] == 0x0db8))
        }
    }
}

/// Resolves as ureq does, then refuses the whole answer if any address is not public (loopback alone is allowed
/// under `--bell-loopback`). Runs on every attempt, so a name cannot pass the check and then resolve elsewhere.
#[derive(Debug)]
struct PublicOnly {
    loopback: bool,
}
const PRIVATE_ADDRESS: &str = "bell-address-not-public";
impl ureq::unversioned::resolver::Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let addrs = ureq::unversioned::resolver::DefaultResolver::default()
            .resolve(uri, config, timeout)?;
        let allowed = |a: &std::net::SocketAddr| {
            public(a.ip()) || (self.loopback && loopback_ip(a.ip()))
        };
        if addrs.is_empty() || !addrs.iter().all(allowed) {
            return Err(ureq::Error::Io(io::Error::other(PRIVATE_ADDRESS)));
        }
        Ok(addrs)
    }
}

/// One POST, on a blocking thread, bounded by [`TIMEOUT`]; no redirects; only to public addresses. The plain result.
pub fn post(url: &str, body: &str, signature: &str, loopback: bool) -> String {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build();
    let agent = ureq::Agent::with_parts(
        config,
        ureq::unversioned::transport::DefaultConnector::default(),
        PublicOnly { loopback },
    );
    match agent
        .post(url)
        .header("content-type", "application/json")
        .header("x-souls-bell", signature)
        .send(body)
    {
        Ok(r) if r.status().is_success() => "ok".into(),
        Ok(r) => format!("refused {}", r.status().as_u16()),
        Err(e) if e.to_string().contains(PRIVATE_ADDRESS) => "address-not-public".into(),
        Err(_) => "unreachable".into(),
    }
}

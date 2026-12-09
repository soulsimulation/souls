//! What the program starts with, and what it refuses to start with (W1). The sign-in for local and test worlds signs
//! a named test person in with no provider; with it on, the program refuses a public address (`https://`, or a host
//! that is not loopback, for the page or for the listener) and refuses the real provider beside it, as today's server
//! does (`DEV_AUTH=1` with a public `PUBLIC_URL`, `apps/server/src/auth.ts`).

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

/// The issuer recorded for a test person: never a provider's, so a test account cannot be a real one.
pub const TEST_ISSUER: &str = "test:local";

/// The real provider: its issuer (an `https` origin) and the origins its tokens may be made for (`azp`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provider {
    pub issuer: String,
    pub parties: Vec<String>,
}

impl Provider {
    pub fn jwks_url(&self) -> String {
        format!("{}/.well-known/jwks.json", self.issuer)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub listen: SocketAddr,
    pub public_url: String,
    pub store: PathBuf,
    pub provider: Option<Provider>,
    pub test_sign_in: bool,
    /// The key shared with the gateways for view tokens (V13b), a file of 64 hex digits; no exchange without it.
    pub view_key: Option<PathBuf>,
    /// For local and test worlds: a test person and what they own, `(name, grant, body followed)`.
    pub test_own: Vec<(String, String, Option<String>)>,
    /// The file holding the key the gateway reads and closes the mailbox with (R13); without it those requests are off.
    pub mailbox_key: Option<PathBuf>,
    /// Pairing's store (W2), and the gateway's tokens file it writes; pairing is off without the store.
    pub pairing: Option<PathBuf>,
    pub gateway_tokens: Option<PathBuf>,
    /// #6539: with `--machines <list> --machine <name>`, the directory listens on that machine's listed private address
    /// too (the port of `--listen`), and answers there only a listed machine (`crate::machines`).
    pub private: Option<Private>,
}

/// Whether the directory may listen for the machines at `a` (#6539): a private network's address (RFC 1918), the
/// shared range a private network of machines uses (100.64/10), or loopback (a stand-in on one machine). Never a
/// public one: the machines list is the gate, and the network must not put the world in front of it.
pub fn private_network(a: &std::net::Ipv4Addr) -> bool {
    let [x, y, ..] = a.octets();
    a.is_private() || a.is_loopback() || (x == 100 && (64..128).contains(&y))
}

/// The directory's private listener: its address, from the machines list, and the list its sources are checked by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Private {
    pub listen: SocketAddr,
    pub machines: PathBuf,
}

pub const USAGE: &str = "directoryd --listen <addr:port> --public-url <origin> --store <absolute path> \
(--issuer <https origin> --parties <origin,origin> | --test-sign-in [--test-own <name>=<grant>[@<body>]]...) \
[--view-key <file>] [--pairing <path> [--gateway-tokens <path>]] [--mailbox-key <file>] [--machines <list> --machine <name>]";

/// Reads the arguments (without the program's name) and refuses what must not run. A refusal starts with
/// "refusing to start".
pub fn parse(args: &[String]) -> Result<Config, String> {
    let mut listen = None;
    let mut public_url = None;
    let mut store = None;
    let mut issuer = None;
    let mut parties = None;
    let mut test_sign_in = false;
    let mut view_key = None;
    let mut test_own = Vec::new();
    let mut mailbox_key = None;
    let (mut pairing, mut gateway_tokens) = (None, None);
    let (mut machines, mut machine) = (None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or(format!("refusing to start: {a} needs a value; {USAGE}"))
        };
        match a.as_str() {
            "--listen" => listen = Some(value()?),
            "--public-url" => public_url = Some(value()?),
            "--store" => store = Some(PathBuf::from(value()?)),
            "--issuer" => issuer = Some(value()?),
            "--parties" => parties = Some(value()?),
            "--test-sign-in" => test_sign_in = true,
            "--view-key" => view_key = Some(PathBuf::from(value()?)),
            "--test-own" => {
                let v = value()?;
                let own = v.split_once('=').and_then(|(name, rest)| {
                    let (grant, follow) = match rest.split_once('@') {
                        Some((g, f)) => (g, Some(f.to_string())),
                        None => (rest, None),
                    };
                    super::view::is_grant(grant)
                        .then(|| (name.to_string(), grant.to_string(), follow))
                });
                test_own.push(own.ok_or_else(|| {
                    format!("refusing to start: --test-own is <name>=<grant>[@<body>]; {USAGE}")
                })?);
            }
            "--mailbox-key" => mailbox_key = Some(PathBuf::from(value()?)),
            "--pairing" => pairing = Some(PathBuf::from(value()?)),
            "--gateway-tokens" => gateway_tokens = Some(PathBuf::from(value()?)),
            "--machines" => machines = Some(PathBuf::from(value()?)),
            "--machine" => machine = Some(value()?),
            _ => return Err(format!("refusing to start: unknown argument {a}; {USAGE}")),
        }
    }
    let refuse = |why: &str| Err(format!("refusing to start: {why}"));
    let (Some(listen), Some(public_url), Some(store)) = (listen, public_url, store) else {
        return refuse(&format!(
            "--listen, --public-url and --store are needed; {USAGE}"
        ));
    };
    let listen: SocketAddr = listen
        .parse()
        .map_err(|_| "refusing to start: --listen is an address and port".to_string())?;
    if !store.is_absolute() {
        return refuse("--store is an absolute path");
    }
    let page = origin(&public_url).ok_or_else(|| {
        "refusing to start: --public-url is an http or https origin with no path".to_string()
    })?;
    let provider = match (issuer, parties) {
        (None, None) => None,
        (Some(issuer), Some(parties)) => {
            if !issuer.starts_with("https://") || origin(&issuer).as_deref() != Some(&issuer) {
                return refuse("--issuer is an https origin with no path");
            }
            let parties: Vec<String> = parties.split(',').map(|p| p.trim().to_string()).collect();
            if parties
                .iter()
                .any(|p| origin(p).as_deref() != Some(p.as_str()))
            {
                return refuse("--parties holds bare origins only");
            }
            if !parties.contains(&page) {
                return refuse("--parties includes the origin of --public-url");
            }
            Some(Provider { issuer, parties })
        }
        _ => return refuse("--issuer and --parties go together"),
    };
    let private = match (machines, machine) {
        (None, None) => None,
        (Some(machines), Some(machine)) => {
            let listed = crate::machines::read(&machines)
                .map_err(|why| format!("refusing to start: {why}"))?;
            let Some(address) = listed.get(&machine) else {
                return refuse("--machine is not in the machines list");
            };
            let at = SocketAddr::new(IpAddr::V4(*address), listen.port());
            if !private_network(address) {
                return refuse(
                    "--machine's listed address is not a private one (10/8, 172.16/12, 192.168/16, 100.64/10)",
                );
            }
            if at.ip() == listen.ip() {
                return refuse("--machine's listed address is the --listen address");
            }
            Some(Private {
                listen: at,
                machines,
            })
        }
        _ => return refuse("--machines and --machine go together"),
    };
    if test_sign_in {
        if private
            .as_ref()
            .is_some_and(|p| !p.listen.ip().is_loopback())
        {
            return refuse("--test-sign-in listening on a machine address that is not loopback");
        }
        if provider.is_some() {
            return refuse("--test-sign-in with the real provider (--issuer)");
        }
        if public_url.starts_with("https://") {
            return refuse("--test-sign-in with a public https --public-url");
        }
        if !loopback_host(host(&page)) {
            return refuse("--test-sign-in with a --public-url that is not loopback");
        }
        if !listen.ip().is_loopback() {
            return refuse("--test-sign-in listening on an address that is not loopback");
        }
    } else if !test_own.is_empty() {
        return refuse("--test-own without --test-sign-in");
    } else if provider.is_none() {
        return refuse("no sign-in: give --issuer and --parties, or --test-sign-in on loopback");
    }
    Ok(Config {
        listen,
        public_url,
        store,
        provider,
        test_sign_in,
        view_key,
        test_own,
        mailbox_key,
        pairing,
        gateway_tokens,
        private,
    })
}

/// `scheme://host[:port]` of an http or https URL with no path, query or fragment beyond a single `/`.
fn origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    if rest.is_empty() || rest.contains(['/', '?', '#', '@']) {
        return None;
    }
    Some(format!("{scheme}://{rest}"))
}

fn host(origin: &str) -> &str {
    let rest = origin.split_once("://").map_or(origin, |(_, r)| r);
    if let Some(v6) = rest.strip_prefix('[') {
        return v6.split(']').next().unwrap_or("");
    }
    rest.rsplit_once(':').map_or(rest, |(h, _)| h)
}

fn loopback_host(host: &str) -> bool {
    host == "localhost"
        || host.ends_with(".localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #6539: the directory listens for the machines only on a private network's address.
    #[test]
    fn t6539_only_a_private_address_is_listened_on_for_the_machines() {
        for a in [
            "10.0.0.2",
            "172.16.0.1",
            "172.31.255.1",
            "192.168.1.2",
            "100.64.0.1",      // scrub-guard: allow (address-range fixture)
            "100.127.255.254", // scrub-guard: allow (address-range fixture)
            "127.0.0.2",
        ] {
            assert!(private_network(&a.parse().unwrap()), "{a}");
        }
        for a in [
            "8.8.8.8",
            "172.32.0.1",     // scrub-guard: allow (address-range fixture)
            "100.128.0.1",    // scrub-guard: allow (address-range fixture)
            "100.63.255.255", // scrub-guard: allow (address-range fixture)
            "192.169.0.1",    // scrub-guard: allow (address-range fixture)
            "0.0.0.0",
            "1.1.1.1",
        ] {
            assert!(!private_network(&a.parse().unwrap()), "{a}");
        }
    }
}

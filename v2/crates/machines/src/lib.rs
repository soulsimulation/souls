//! The machines list (#6537, `tools/world-launcher/world-machines.mjs`) as the directory (#6539) and each world's
//! gateway (#7348) read it: each world machine's private address. Each listens on its own machine's listed address as
//! well as on loopback, and there answers only a connection from a listed machine: a world machine's gateway reaching
//! the directory for the owner's messages and a creator's sign-in; machine 1's front and relay reaching a world's
//! gateway on another machine. The list is read at each connection there, so a machine added to it is answered
//! at once. As every reader of it does, it takes the list only when root owns it (or `SOULS_MACHINES_OWNER`'s user, for
//! a stand-in) and neither its group nor others can write it, since whoever writes it names the addresses let in.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// The user the list must belong to: root, or `SOULS_MACHINES_OWNER` (a stand-in's own user).
pub fn owner() -> u32 {
    std::env::var("SOULS_MACHINES_OWNER")
        .ok()
        .and_then(|o| o.parse().ok())
        .unwrap_or(0)
}

/// The listed machines' private addresses, by name; or why the list is not taken.
pub fn read(file: &Path) -> Result<BTreeMap<String, Ipv4Addr>, String> {
    read_as(file, owner())
}

fn read_as(file: &Path, owner: u32) -> Result<BTreeMap<String, Ipv4Addr>, String> {
    // Its owner and mode are read from the file opened, and its text from the same file: never two different files.
    let mut opened = std::fs::File::open(file)
        .map_err(|e| format!("the machines list {}: {e}", file.display()))?;
    let meta = opened
        .metadata()
        .map_err(|e| format!("the machines list: {e}"))?;
    if !meta.is_file() || meta.uid() != owner || meta.mode() & 0o022 != 0 {
        return Err("the machines list is not root's alone".into());
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut opened, &mut text)
        .map_err(|e| format!("the machines list: {e}"))?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "the machines list is not JSON".to_string())?;
    if v.get("schema").and_then(serde_json::Value::as_str) != Some("souls/machines/1") {
        return Err("not a souls/machines/1 list".into());
    }
    let mut out = BTreeMap::new();
    for (name, m) in v
        .get("machines")
        .and_then(serde_json::Value::as_object)
        .ok_or("a list with no machines")?
    {
        let address = m
            .get("address")
            .and_then(serde_json::Value::as_str)
            .and_then(|a| a.parse::<Ipv4Addr>().ok())
            .ok_or_else(|| format!("machine {name} has no IPv4 address"))?;
        out.insert(name.clone(), address);
    }
    Ok(out)
}

/// Whether a service may listen for the machines at `a` (#6539): a private network's address (RFC 1918), the shared
/// range a private network of machines uses (100.64/10), or loopback (a stand-in on one machine). Never a public one:
/// the machines list is the gate, and the network must not put the world in front of it.
pub fn private_network(a: &Ipv4Addr) -> bool {
    let [x, y, ..] = a.octets();
    a.is_private() || a.is_loopback() || (x == 100 && (64..128).contains(&y))
}

/// Whether a service may listen for the machines at `a` (#7348): a private network's address (RFC 1918 or 100.64/10);
/// loopback only for a stand-in on one machine (`stand_in`: a list that is not root's, `SOULS_MACHINES_OWNER`).
pub fn listenable(a: &Ipv4Addr, stand_in: bool) -> bool {
    private_network(a) && (stand_in || !a.is_loopback())
}

/// Where a service listens for the machines (#6539, #7348): machine `name`'s listed address in the list `file`, at
/// `port`; refused, by why, when the list is not taken, does not name it, or names a public address for it.
pub fn private_listen(file: &Path, name: &str, port: u16) -> Result<SocketAddr, String> {
    private_listen_as(file, name, port, owner())
}

fn private_listen_as(file: &Path, name: &str, port: u16, owner: u32) -> Result<SocketAddr, String> {
    let listed = read_as(file, owner)?;
    let address = listed
        .get(name)
        .ok_or("--machine is not in the machines list")?;
    if !listenable(address, owner != 0) {
        return Err(
            "--machine's listed address is not a private one (10/8, 172.16/12, 192.168/16, 100.64/10)".into(),
        );
    }
    Ok(SocketAddr::new(IpAddr::V4(*address), port))
}

/// Whether `peer` is a listed machine's address, by the list as it is now; never when the list is not taken.
pub fn listed(file: &Path, peer: IpAddr) -> bool {
    listed_as(file, peer, owner())
}

/// [`listed`], the list belonging to user `owner`.
pub fn listed_as(file: &Path, peer: IpAddr, owner: u32) -> bool {
    let peer = match peer {
        IpAddr::V4(a) => a,
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(a) => a,
            None => return false,
        },
    };
    read_as(file, owner).is_ok_and(|m| m.values().any(|a| *a == peer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn list(dir: &Path, name: &str, text: &str, mode: u32) -> std::path::PathBuf {
        let f = dir.join(name);
        std::fs::write(&f, text).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(mode)).unwrap();
        f
    }

    #[test]
    fn a_listed_address_is_let_in_and_any_other_is_not() {
        let dir = std::env::temp_dir().join(format!("machines-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let me = std::fs::metadata(&dir).unwrap().uid();
        let text = r#"{"schema": "souls/machines/1", "machines": {
            "m1": {"address": "10.0.0.1", "memory_bytes": 1, "accepts": false},
            "m2": {"address": "10.0.0.2", "memory_bytes": 1, "accepts": true}}}"#;
        let f = list(&dir, "machines.json", text, 0o644);
        let listed = |f: &Path, a: &str| listed_as(f, a.parse().unwrap(), me);
        assert_eq!(read_as(&f, me).unwrap()["m2"], Ipv4Addr::new(10, 0, 0, 2));
        assert!(listed(&f, "10.0.0.2"));
        assert!(
            listed(&f, "::ffff:10.0.0.1"),
            "an IPv4 peer on a dual-stack socket"
        );
        assert!(!listed(&f, "10.0.0.3"), "not listed");
        assert!(!listed(&f, "127.0.0.1"), "loopback is not a listed machine");
        assert!(
            !listed_as(&f, "10.0.0.2".parse().unwrap(), me + 1),
            "a list another user owns lets nobody in"
        );
        let open = list(&dir, "open.json", text, 0o666);
        assert_eq!(
            read_as(&open, me).unwrap_err(),
            "the machines list is not root's alone"
        );
        assert!(
            !listed(&open, "10.0.0.2"),
            "a list others can write lets nobody in"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #7348: loopback is a listed address only for a stand-in's list; a private network's address for any.
    #[test]
    fn loopback_is_listened_on_only_for_a_stand_in() {
        let (lo, net) = (Ipv4Addr::new(127, 0, 0, 2), Ipv4Addr::new(10, 0, 0, 1));
        assert!(!listenable(&lo, false), "a root-owned list naming loopback");
        assert!(listenable(&lo, true), "the stand-in's list");
        assert!(listenable(&net, false) && listenable(&net, true));
        assert!(!listenable(&Ipv4Addr::new(8, 8, 8, 8), true)); // scrub-guard: allow: address under test
    }

    /// #7348: a service listens for the machines only at its own machine's private listed address.
    #[test]
    fn only_a_listed_private_address_is_listened_on() {
        let dir = std::env::temp_dir().join(format!("machines-listen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let me = std::fs::metadata(&dir).unwrap().uid();
        let text = r#"{"schema": "souls/machines/1", "machines": {
            "m1": {"address": "10.0.0.1"}, "m2": {"address": "100.64.0.2"}, "m3": {"address": "8.8.8.8"}}}"#; // scrub-guard: allow: addresses under test
        let f = list(&dir, "machines.json", text, 0o644);
        assert_eq!(
            private_listen_as(&f, "m2", 7431, me).unwrap(),
            "100.64.0.2:7431".parse().unwrap() // scrub-guard: allow: address under test
        );
        assert!(private_listen_as(&f, "m1", 7431, me).is_ok());
        assert_eq!(
            private_listen_as(&f, "m3", 7431, me).unwrap_err(),
            "--machine's listed address is not a private one (10/8, 172.16/12, 192.168/16, 100.64/10)"
        );
        assert_eq!(
            private_listen_as(&f, "m9", 7431, me).unwrap_err(),
            "--machine is not in the machines list"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

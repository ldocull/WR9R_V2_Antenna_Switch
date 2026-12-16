//! Finding switches on the network.
//!
//! Tries, in order: the last address that worked (or the one typed), a UDP
//! discovery broadcast (firmware 2.1 and later), the switch's mDNS name, the
//! address a switch has in setup (access point) mode, and, only when none of
//! that finds a switch, every address on this PC's own /24 networks (older
//! firmware answers only on its web pages). Every switch that answers is
//! returned, so the user can pick one by name when there are several.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::device::Switch;
use crate::http::Http;
use crate::tcp::{self, Tcp};

/// Where a switch that could not join a network can be reached, after
/// joining its "WR9Ras..." access point.
pub const SETUP_AP_IP: &str = "192.168.4.1";
/// Password of the switch's setup access point (set in the firmware).
pub const SETUP_AP_PSK: &str = "12345678";

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub host: String,
    /// The switch's own name, when its firmware has one.
    pub name: Option<String>,
    /// Its button names, to tell switches apart when they have no name.
    pub buttons: Vec<String>,
    /// Firmware version, when known.
    pub firmware: Option<String>,
}

impl Found {
    pub fn label(&self) -> String {
        match &self.name {
            Some(n) => format!("{n} ({})", self.host),
            None if self.buttons.is_empty() => self.host.clone(),
            None => format!("{}  [{}]", self.host, self.buttons.join(", ")),
        }
    }

    /// True if `want` (a name or an address) means this switch.
    pub fn matches(&self, want: &str) -> bool {
        let w = want.trim();
        !w.is_empty() && (self.host.eq_ignore_ascii_case(w) || self.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(w)))
    }
}

/// Ask one host whether it is a switch: its control channel first, then its web pages.
pub fn probe(host: &str, timeout: Duration) -> Option<Found> {
    if let Ok(t) = Tcp::connect(host, timeout) {
        return Some(Found { host: host.to_string(), name: t.name().map(str::to_string), buttons: Vec::new(), firmware: None });
    }
    let mut h = Http::new(host, timeout);
    if !h.is_switch() {
        return None;
    }
    let st = h.poll(false).ok()?;
    Some(Found { host: host.to_string(), name: st.switch_name, buttons: st.names.to_vec(), firmware: None })
}

/// Parse a discovery answer: `wr9r::antsw::<ip>::<port>::<mac>::<fw>::<name>`.
pub fn parse_answer(line: &str) -> Option<Found> {
    let mut p = line.trim().splitn(7, "::");
    if p.next()? != "wr9r" || p.next()? != "antsw" {
        return None;
    }
    let ip: Ipv4Addr = p.next()?.parse().ok()?;
    let _port = p.next()?;
    let _mac = p.next()?;
    let fw = p.next()?.to_string();
    let name = p.next().unwrap_or("").to_string();
    Some(Found { host: ip.to_string(), name: (!name.is_empty()).then_some(name), buttons: Vec::new(), firmware: Some(fw) })
}

/// Broadcast a discovery probe and collect the answers for `wait`.
/// With `want`, only a switch of that name answers.
pub fn udp_find(want: &str, wait: Duration) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else { return out };
    let _ = sock.set_broadcast(true);
    let msg = if want.trim().is_empty() { "WR9R?".to_string() } else { format!("WR9R? {}", want.trim()) };
    let mut targets: Vec<Ipv4Addr> = vec![Ipv4Addr::BROADCAST, SETUP_AP_IP.parse().unwrap()];
    for ip in local_ipv4() {
        let [a, b, c, _] = ip.octets();
        targets.push(Ipv4Addr::new(a, b, c, 255));
    }
    for t in &targets {
        let _ = sock.send_to(msg.as_bytes(), (*t, tcp::PORT));
    }
    let until = std::time::Instant::now() + wait;
    let mut buf = [0u8; 512];
    loop {
        let left = until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            break;
        }
        let _ = sock.set_read_timeout(Some(left));
        match sock.recv_from(&mut buf) {
            Ok((n, _)) => {
                if let Some(f) = parse_answer(&String::from_utf8_lossy(&buf[..n])) {
                    if !out.iter().any(|g| g.host == f.host) {
                        out.push(f);
                    }
                }
            }
            Err(_) => break,
        }
    }
    out
}

/// The mDNS host name a switch called `name` uses: "Shack Switch" -> "shack-switch".
pub fn host_name(name: &str) -> String {
    name.trim().chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect()
}

/// This PC's IPv4 addresses on its default route and on the setup AP's network.
fn local_ipv4() -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    // "Connecting" a UDP socket sends nothing; it only picks the route.
    for probe in ["192.0.2.1:9", "192.168.4.1:9"] {
        if let Ok(s) = UdpSocket::bind("0.0.0.0:0") {
            if s.connect(probe).is_ok() {
                if let Ok(std::net::SocketAddr::V4(a)) = s.local_addr() {
                    let ip = *a.ip();
                    if !ip.is_unspecified() && !ip.is_loopback() && !out.contains(&ip) {
                        out.push(ip);
                    }
                }
            }
        }
    }
    out
}

/// Search the network. Stops early when a switch matching `want` (a name or
/// address, may be empty) answers; otherwise returns every switch found.
pub fn find(last: &str, want: &str, progress: impl Fn(String) + Send + Sync + 'static) -> Vec<Found> {
    let quick = Duration::from_millis(800);
    let mut found: Vec<Found> = Vec::new();

    let want_t = want.trim();
    let is_hit = |f: &Found, asked: &str| f.matches(want_t) || (!want_t.is_empty() && asked.eq_ignore_ascii_case(want_t));
    let mut tried: Vec<String> = Vec::new();
    let try_host = |h: &str, found: &mut Vec<Found>, tried: &mut Vec<String>| -> bool {
        progress(format!("trying {h}…"));
        // A name and an address can lead to the same switch: go by address.
        let Some(ip) = resolve(h) else { return false };
        if tried.contains(&ip) {
            return false;
        }
        tried.push(ip.clone());
        match probe(&ip, quick) {
            Some(f) => {
                let hit = is_hit(&f, h) || want_t.is_empty();
                found.push(f);
                hit
            }
            None => false,
        }
    };

    // 1. What the user typed, then the last switch used.
    for h in [want_t, last.trim()] {
        if !h.is_empty() && try_host(h, &mut found, &mut tried) {
            return found;
        }
    }

    // 2. Discovery broadcast: every switch with firmware 2.1 or later answers.
    for f in udp_find("", Duration::from_millis(1200)) {
        if !found.iter().any(|g| g.host == f.host) {
            tried.push(f.host.clone());
            found.push(f);
        }
    }
    if found.iter().any(|f| f.matches(want_t)) || (want_t.is_empty() && !found.is_empty()) {
        return found;
    }

    // 3. Its mDNS name, and the setup access point address.
    let mut names: Vec<String> = Vec::new();
    if !want_t.is_empty() && want_t.parse::<Ipv4Addr>().is_err() {
        names.push(format!("{}.local", host_name(want_t)));
    }
    names.push(SETUP_AP_IP.to_string());
    for h in &names {
        if try_host(h, &mut found, &mut tried) {
            return found;
        }
    }
    if !found.is_empty() {
        return found;
    }

    // 4. Older firmware: ask every address for the web page.
    let mut hosts: Vec<String> = Vec::new();
    for ip in local_ipv4() {
        let [a, b, c, me] = ip.octets();
        hosts.extend((1..=254u8).filter(|&d| d != me).map(|d| IpAddr::from([a, b, c, d]).to_string()));
    }
    hosts.retain(|h| !tried.contains(h));
    if hosts.is_empty() {
        progress("no network found on this PC".into());
        return found;
    }
    progress(format!("scanning {} addresses…", hosts.len()));

    let hosts = Arc::new(Mutex::new(hosts));
    let shared = Arc::new(Mutex::new(found));
    let want = want_t.to_string();
    let workers: Vec<_> = (0..48)
        .map(|_| {
            let (hosts, shared, want) = (hosts.clone(), shared.clone(), want.clone());
            std::thread::spawn(move || loop {
                let Some(h) = hosts.lock().unwrap().pop() else { break };
                if let Some(f) = probe(&h, Duration::from_millis(600)) {
                    let mut s = shared.lock().unwrap();
                    if !s.iter().any(|g| g.host == f.host) {
                        let hit = f.matches(&want);
                        s.push(f);
                        if hit {
                            hosts.lock().unwrap().clear();
                        }
                    }
                }
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    let mut r = shared.lock().unwrap().clone();
    r.sort_by(|a, b| a.host.cmp(&b.host));
    r
}

/// The IPv4 address of a host name or address.
fn resolve(host: &str) -> Option<String> {
    use std::net::ToSocketAddrs;
    let h = host.trim();
    if let Ok(ip) = h.parse::<Ipv4Addr>() {
        return Some(ip.to_string());
    }
    (h, 80).to_socket_addrs().ok()?.find(|a| a.is_ipv4()).map(|a| a.ip().to_string())
}

/// The switch to connect to: the one matching `want`, else the only one found.
pub fn choose<'a>(found: &'a [Found], want: &str) -> Option<&'a Found> {
    found.iter().find(|f| f.matches(want)).or(if found.len() == 1 { found.first() } else { None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer() {
        let f = parse_answer("wr9r::antsw::192.168.1.201::3628::24:6F:28:AA:BB:CC::2.1::Shack::Switch\n").unwrap();
        assert_eq!(f.host, "192.168.1.201");
        assert_eq!(f.name.as_deref(), Some("Shack::Switch"));
        assert_eq!(f.firmware.as_deref(), Some("2.1"));
        assert!(f.matches("shack::switch"));
        assert!(parse_answer("hello").is_none());
    }

    #[test]
    fn mdns_name() {
        assert_eq!(host_name("Shack Switch"), "shack-switch");
    }
}

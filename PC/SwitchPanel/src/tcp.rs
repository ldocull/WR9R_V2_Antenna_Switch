//! Talking to the switch over its TCP control channel (firmware 2.1 and
//! later; see Firmware/AntennaSwitchV2/PROTOCOL.md). Lines are
//! `group::kind::name::value`, the same form as the KAT500 remote server.

use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use crate::device::{self, Result, State, Switch, PORTS};

pub const PORT: u16 = 3628;

pub struct Tcp {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    /// State built from the lines the switch has sent.
    state: State,
    bands: [String; PORTS],
    /// Last `server::error::...` seen, taken by the command that caused it.
    error: Option<String>,
}

/// One line split into its four parts; the value keeps any "::" it holds.
pub fn split(line: &str) -> Option<(String, String, String, &str)> {
    let mut it = line.splitn(4, "::");
    let g = it.next()?.to_ascii_lowercase();
    let k = it.next()?.to_ascii_lowercase();
    let n = it.next().unwrap_or("").to_ascii_lowercase();
    Some((g, k, n, it.next().unwrap_or("")))
}

impl Tcp {
    /// Connect and read the greeting.
    pub fn connect(host: &str, timeout: Duration) -> Result<Tcp> {
        let addr: SocketAddr = (host.trim(), PORT)
            .to_socket_addrs()
            .map_err(|e| format!("cannot find {host}: {e}"))?
            .find(|a| a.is_ipv4())
            .ok_or_else(|| format!("cannot find {host}"))?;
        let s = TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("no control channel at {addr}: {e}"))?;
        let _ = s.set_nodelay(true);
        let writer = s.try_clone().map_err(|e| e.to_string())?;
        let mut t = Tcp { reader: BufReader::new(s), writer, state: State::default(), bands: Default::default(), error: None };
        // The greeting comes first; anything else means this isn't a switch.
        let hello = t.read_line(Instant::now() + timeout * 2)?.ok_or("the switch did not greet")?;
        match split(&hello) {
            Some((g, k, _, _)) if g == "server" && k == "hello" => t.apply(&hello),
            _ if hello.starts_with("server::error::busy") => return Err("the switch already has 4 clients connected".into()),
            _ => return Err(format!("not a WR9R switch (it said \"{hello}\")")),
        }
        Ok(t)
    }

    /// The switch's name from its greeting.
    pub fn name(&self) -> Option<&str> {
        self.state.switch_name.as_deref()
    }

    fn send(&mut self, line: &str) -> Result<()> {
        self.writer.write_all(format!("{line}\n").as_bytes()).map_err(|e| format!("lost the switch: {e}"))
    }

    /// Next line, or None if none came before `until`.
    fn read_line(&mut self, until: Instant) -> Result<Option<String>> {
        let mut buf = String::new();
        loop {
            let left = until.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            let _ = self.reader.get_ref().set_read_timeout(Some(left));
            match self.reader.read_line(&mut buf) {
                Ok(0) => return Err("the switch closed the connection".into()),
                Ok(_) if buf.ends_with('\n') => return Ok(Some(buf.trim_end_matches(['\r', '\n']).to_string())),
                Ok(_) => continue,
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    let now = Instant::now();
                    // Finish a line that has started, but not forever.
                    if now >= until && (buf.is_empty() || now >= until + Duration::from_secs(2)) {
                        return if buf.is_empty() { Ok(None) } else { Err("the switch stopped mid-line".into()) };
                    }
                }
                Err(e) => return Err(format!("lost the switch: {e}")),
            }
        }
    }

    /// Read and apply lines until one satisfies `done`, or time runs out.
    fn read_until(&mut self, wait: Duration, mut done: impl FnMut(&str) -> bool) -> Result<bool> {
        let until = Instant::now() + wait;
        while let Some(l) = self.read_line(until)? {
            self.apply(&l);
            if done(&l) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Update the state from one line from the switch.
    fn apply(&mut self, line: &str) {
        let Some((g, k, n, v)) = split(line) else { return };
        let v = v.to_string();
        match (g.as_str(), k.as_str(), n.as_str()) {
            ("server", "hello", _) => {
                // server::hello::<model>::<fw>::<name>
                let mut p = v.splitn(2, "::");
                self.state.firmware = p.next().map(str::to_string);
                self.state.switch_name = p.next().map(str::to_string);
            }
            ("switch", _, "antenna") => self.state.selected = v.trim().parse().unwrap_or(0),
            ("switch", _, "source") => self.state.source = Some(v),
            ("switch", _, "band") => self.state.radio_band = Some(v),
            ("config", "name", i) => {
                if let Some(slot) = i.parse::<usize>().ok().and_then(|i| self.state.names.get_mut(i.wrapping_sub(1))) {
                    *slot = v;
                }
            }
            ("config", "bands", i) => {
                if let Some(slot) = i.parse::<usize>().ok().and_then(|i| self.bands.get_mut(i.wrapping_sub(1))) {
                    *slot = v;
                }
            }
            ("config", "device", "name") => self.state.switch_name = Some(v),
            ("server", "error", _) => {
                let what = line.splitn(3, "::").nth(2).unwrap_or("").replace("::", ": ");
                self.error = Some(what);
            }
            _ => {}
        }
    }

    /// Send a configuration line and wait for the switch to echo it.
    fn set(&mut self, line: &str) -> Result<()> {
        self.error = None;
        self.send(line)?;
        let key = line.rsplit_once("::").map(|(k, _)| k.to_ascii_lowercase()).unwrap_or_default();
        let ok = self.read_until(Duration::from_secs(2), |l| {
            l.to_ascii_lowercase().starts_with(&key) || l.starts_with("server::error")
        })?;
        if let Some(e) = self.error.take() {
            return Err(format!("the switch refused it ({e})"));
        }
        if !ok {
            return Err("the switch did not confirm".into());
        }
        Ok(())
    }

    /// Ask for the whole configuration (names, band lists, name).
    fn read_config(&mut self) -> Result<()> {
        self.send("config::get")?;
        if !self.read_until(Duration::from_secs(2), |l| l.eq_ignore_ascii_case("config::end"))? {
            return Err("the switch did not send its settings".into());
        }
        Ok(())
    }

    /// Select the output for a band, as the radio would ("20m").
    pub fn select_band(&mut self, band: &str) -> Result<()> {
        self.error = None;
        self.send(&format!("switch::meter::Band::{band}"))?;
        self.read_until(Duration::from_millis(400), |l| l.starts_with("server::error"))?;
        match self.error.take() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

impl Switch for Tcp {
    fn kind(&self) -> &'static str {
        "TCP"
    }

    fn poll(&mut self, full: bool) -> Result<State> {
        if full {
            self.read_config()?;
        }
        // A ping both checks the link and collects any reports sent meanwhile.
        self.send("server::ping")?;
        if !self.read_until(Duration::from_millis(1500), |l| l.eq_ignore_ascii_case("server::pong"))? {
            return Err("no answer (timed out)".into());
        }
        let mut st = self.state.clone();
        st.bands = full.then(|| self.bands.clone());
        Ok(st)
    }

    fn select(&mut self, port: u8) -> Result<()> {
        if !(1..=PORTS as u8).contains(&port) {
            return Err("output must be 1 to 5".into());
        }
        self.error = None;
        self.send(&format!("switch::dropdown::Antenna::{port}"))?;
        self.read_until(Duration::from_millis(500), |l| {
            l.eq_ignore_ascii_case(&format!("switch::dropdown::Antenna::{port}")) || l.starts_with("server::error")
        })?;
        match self.error.take() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    fn set_names(&mut self, names: &[String; PORTS]) -> Result<()> {
        for (i, n) in names.iter().enumerate() {
            let n = device::check_name(n)?;
            if n != self.state.names[i] {
                self.set(&format!("config::name::{}::{n}", i + 1))?;
            }
        }
        Ok(())
    }

    fn set_bands(&mut self, bands: &[String; PORTS]) -> Result<()> {
        let lists = device::check_band_map(bands)?;
        // Clear moved bands first, so no band is ever on two outputs.
        let order: Vec<usize> = (0..PORTS).filter(|&i| lists[i].len() < self.bands[i].len()).chain((0..PORTS).filter(|&i| lists[i].len() >= self.bands[i].len())).collect();
        for i in order {
            if lists[i] != self.bands[i] {
                self.set(&format!("config::bands::{}::{}", i + 1, lists[i]))?;
            }
        }
        Ok(())
    }

    fn set_wifi(&mut self, ssid: &str, psk: &str) -> Result<()> {
        device::check_wifi(ssid, psk, false)?;
        self.set(&format!("config::wifi::SSID::{ssid}"))?;
        self.set(&format!("config::wifi::Password::{psk}"))?;
        self.set("config::wifi::Apply::1")
    }

    fn set_switch_name(&mut self, name: &str) -> Result<()> {
        let n = device::check_name(name)?;
        if n.is_empty() || n.len() > 31 {
            return Err("the switch name must be 1 to 31 characters".into());
        }
        self.set(&format!("config::device::Name::{n}"))
    }

    fn bands_apply_live(&self) -> bool {
        true
    }

    fn select_band(&mut self, band: &str) -> Result<()> {
        Tcp::select_band(self, band)
    }

    fn poll_interval(&self) -> Duration {
        Duration::from_millis(250)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_keeps_value() {
        let (g, k, n, v) = split("server::hello::WR9R Antenna Switch V2::2.1::My::Switch").unwrap();
        assert_eq!((g.as_str(), k.as_str(), n.as_str(), v), ("server", "hello", "wr9r antenna switch v2", "2.1::My::Switch"));
        let (_, _, n, v) = split("switch::meter::AntennaName::").unwrap();
        assert_eq!((n.as_str(), v), ("antennaname", ""));
    }
}

//! What the app knows about a switch, and the operations every way of
//! talking to it (today's web pages, the TCP control channel) provides.

pub type Result<T> = std::result::Result<T, String>;

/// Number of antenna outputs on the switch.
pub const PORTS: usize = 5;

/// Band numbers the firmware understands in a band list, in MHz as the
/// radio's band data reports them (1 = 160 m, 3 = 80 m, 5 = 60 m, ...).
pub const BANDS: [(u8, &str); 11] = [
    (1, "160m"),
    (3, "80m"),
    (5, "60m"),
    (7, "40m"),
    (10, "30m"),
    (14, "20m"),
    (18, "17m"),
    (21, "15m"),
    (24, "12m"),
    (28, "10m"),
    (50, "6m"),
];

/// 29 MHz is the top of 10 m: a frequency sent over TCP looks it up, the
/// radio's band data never sends it. The band map keeps it with 28.
pub const TEN_METER_TOP: u8 = 29;

/// Longest text the firmware keeps for a button name or band list.
pub const MAX_FIELD: usize = 60;
/// The firmware joins the five band lists in a 200 byte buffer.
pub const MAX_BAND_TOTAL: usize = 190;
/// The switch keeps 23 characters of network name.
pub const SSID_MAX: usize = 23;
/// Longest Wi-Fi password.
pub const PSK_MAX: usize = 63;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// Selected output 1-5, 0 when none is.
    pub selected: u8,
    /// Button names, one per output.
    pub names: [String; PORTS],
    /// Band list per output, like "14,21,28" (None: not read this time).
    pub bands: Option<[String; PORTS]>,
    /// The switch's own name, when its firmware has one.
    pub switch_name: Option<String>,
    /// What made the last change (panel, web, radio, ...), when reported.
    pub source: Option<String>,
    /// The band the radio reports, when reported.
    pub radio_band: Option<String>,
    /// Firmware version, when reported.
    pub firmware: Option<String>,
}

/// One way of talking to a switch.
pub trait Switch: Send {
    /// Short description for the UI, such as "web pages".
    fn kind(&self) -> &'static str;
    /// Read the switch. `full` also reads things that rarely change (band lists).
    fn poll(&mut self, full: bool) -> Result<State>;
    /// Select output 1-5.
    fn select(&mut self, port: u8) -> Result<()>;
    fn set_names(&mut self, names: &[String; PORTS]) -> Result<()>;
    fn set_bands(&mut self, bands: &[String; PORTS]) -> Result<()>;
    /// Join another Wi-Fi network; the switch drops this connection.
    fn set_wifi(&mut self, ssid: &str, psk: &str) -> Result<()>;
    fn set_switch_name(&mut self, _name: &str) -> Result<()> {
        Err("this switch's firmware has no name setting yet".into())
    }
    /// True when the switch applies a new band map without restarting.
    fn bands_apply_live(&self) -> bool {
        false
    }
    /// Select the output for a band ("20m"), as the radio's band data would.
    fn select_band(&mut self, _band: &str) -> Result<()> {
        Err("this switch's firmware can't be told the band over the network".into())
    }
    /// How often to poll.
    fn poll_interval(&self) -> std::time::Duration {
        std::time::Duration::from_millis(1000)
    }
}

/// Check a button name; returns it trimmed.
pub fn check_name(n: &str) -> Result<String> {
    let n = n.trim();
    if n.len() > MAX_FIELD {
        return Err(format!("\"{n}\" is longer than {MAX_FIELD} characters"));
    }
    if n.contains(['"', '<', '>', '&', ';']) {
        return Err(format!("\"{n}\": names can't contain \" < > & or ;"));
    }
    Ok(n.to_string())
}

/// Check and tidy a band list typed by the user: "14, 21,28" -> "14,21,28".
pub fn check_bands(s: &str) -> Result<String> {
    let mut out: Vec<u8> = Vec::new();
    for part in s.split([',', ' ', ';']).filter(|p| !p.trim().is_empty()) {
        let v: u8 = part.trim().parse().map_err(|_| format!("\"{}\" is not a band number", part.trim()))?;
        if !BANDS.iter().any(|(b, _)| *b == v) && v != TEN_METER_TOP {
            return Err(format!("{v} is not a band the radio reports (use {})", band_numbers()));
        }
        if !out.contains(&v) {
            out.push(v);
        }
    }
    if out.len() > 16 {
        return Err("at most 16 bands per output".into());
    }
    Ok(out.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(","))
}

/// Check all five band lists together: tidy each and make sure no band is
/// on two outputs (the switch would always pick the first).
pub fn check_band_map(lists: &[String; PORTS]) -> Result<[String; PORTS]> {
    let mut out: [String; PORTS] = Default::default();
    let mut seen: Vec<(u8, usize)> = Vec::new();
    for (i, l) in lists.iter().enumerate() {
        out[i] = check_bands(l).map_err(|e| format!("output {}: {e}", i + 1))?;
        for v in out[i].split(',').filter_map(|v| v.parse::<u8>().ok()) {
            if let Some((_, j)) = seen.iter().find(|(b, _)| *b == v) {
                return Err(format!("{} is on both output {} and output {}", band_label(v), j + 1, i + 1));
            }
            seen.push((v, i));
        }
    }
    let total: usize = out.iter().map(|l| l.len() + 1).sum();
    if total > MAX_BAND_TOTAL {
        return Err("the band lists are too long for the switch".into());
    }
    Ok(out)
}

pub fn band_label(v: u8) -> String {
    let v = if v == TEN_METER_TOP { 28 } else { v };
    BANDS.iter().find(|(b, _)| *b == v).map(|(_, l)| l.to_string()).unwrap_or_else(|| format!("{v} MHz"))
}

/// "14,21,28" -> "20m 15m 10m"
pub fn describe_bands(list: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for l in list.split(',').filter_map(|v| v.trim().parse::<u8>().ok()).map(band_label) {
        if !out.contains(&l) {
            out.push(l);
        }
    }
    out.join(" ")
}

fn band_numbers() -> String {
    BANDS.iter().map(|(b, _)| b.to_string()).collect::<Vec<_>>().join(", ")
}

/// Check Wi-Fi settings. `web`: sent through the /SSID page, which wants a
/// network name of 5 or more characters and a password (no open networks).
pub fn check_wifi(ssid: &str, psk: &str, web: bool) -> Result<()> {
    let min = if web { 5 } else { 1 };
    if ssid.len() < min || ssid.len() > SSID_MAX {
        return Err(format!("the switch needs a network name of {min} to {SSID_MAX} characters"));
    }
    if psk.len() > PSK_MAX || (psk.len() < 8 && (web || !psk.is_empty())) {
        let open = if web { "" } else { " (or none, for an open network)" };
        return Err(format!("the switch needs a password of 8 to {PSK_MAX} characters{open}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_tidy() {
        assert_eq!(check_bands(" 14, 21 ,28;").unwrap(), "14,21,28");
        assert_eq!(check_bands("").unwrap(), "");
        assert!(check_bands("13").is_err());
        assert!(check_bands("abc").is_err());
    }

    #[test]
    fn band_map_rejects_duplicates() {
        let m = ["10".into(), "14,21".into(), "3,7,21".into(), String::new(), "1".into()];
        assert!(check_band_map(&m).unwrap_err().contains("15m"));
    }

    #[test]
    fn names() {
        assert_eq!(check_name("  Beam ").unwrap(), "Beam");
        assert!(check_name("a\"b").is_err());
    }

    #[test]
    fn wifi() {
        assert!(check_wifi("Home", "password1", true).is_err());
        assert!(check_wifi("Home", "password1", false).is_ok());
        assert!(check_wifi("HomeNet", "short", false).is_err());
        assert!(check_wifi("HomeNet", "", true).is_err());
        assert!(check_wifi("HomeNet", "", false).is_ok());
        assert!(check_wifi("HomeNet", "password1", true).is_ok());
        assert!(check_wifi("A-network-name-too-long", "password1", false).is_ok());
        assert!(check_wifi("A-network-name-too-long!", "password1", false).is_err());
    }
}

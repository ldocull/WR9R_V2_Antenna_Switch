//! Talking to the switch through the web pages its firmware serves today
//! (Firmware/AntennaSwitchV2/src/AS_Wifi.cpp). Works with every V2 switch,
//! including ones without the TCP control channel.
//!
//! - `/`            buttons; the selected one has class "active_state"
//! - `/ONE`..`/FIVE` select an output
//! - `/NAMES`       form with the button names; `?ant1=..&ant5=` saves them
//! - `/FREQS`       form with the band lists; `?ant1=..&ant5=` saves them
//! - `/SSID?ssid=..&pswd=..` join another network

use std::time::Duration;

use crate::device::{self, Result, State, Switch, PORTS};

const PAGES: [&str; PORTS] = ["ONE", "TWO", "THREE", "FOUR", "FIVE"];
/// Text in the title of every page the switch serves.
pub const SIGNATURE: &str = "WR9R Antenna";

pub struct Http {
    agent: ureq::Agent,
    base: String,
    /// Names seen on the main page, so saving band lists can resend them.
    names: [String; PORTS],
}

impl Http {
    pub fn new(host: &str, timeout: Duration) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(timeout))
            .timeout_global(Some(timeout * 3))
            .http_status_as_error(false)
            .build()
            .into();
        let host = host.trim().trim_start_matches("http://").trim_end_matches('/');
        Http { agent, base: format!("http://{host}"), names: Default::default() }
    }

    fn get(&self, path: &str, query: &[(String, String)]) -> Result<String> {
        let mut req = self.agent.get(format!("{}{path}", self.base));
        for (k, v) in query {
            req = req.query(k, v);
        }
        let mut r = req.call().map_err(net_err)?;
        let text = r.body_mut().read_to_string().map_err(net_err)?;
        if !r.status().is_success() {
            return Err(format!("{path}: the switch answered {}", r.status()));
        }
        Ok(text)
    }

    /// True if this host serves the switch's main page.
    pub fn is_switch(&self) -> bool {
        self.get("/", &[]).is_ok_and(|t| t.contains(SIGNATURE) && !parse_buttons(&t).is_empty())
    }

    fn form_values(&self, path: &str) -> Result<[String; PORTS]> {
        let page = self.get(path, &[])?;
        let mut out: [String; PORTS] = Default::default();
        for (i, v) in out.iter_mut().enumerate() {
            *v = form_value(&page, &format!("ant{}", i + 1)).ok_or_else(|| format!("{path}: unexpected page"))?;
        }
        Ok(out)
    }

    fn save_form(&self, path: &str, values: &[String; PORTS]) -> Result<()> {
        let q: Vec<(String, String)> = values.iter().enumerate().map(|(i, v)| (format!("ant{}", i + 1), v.clone())).collect();
        self.get(path, &q).map(|_| ())
    }
}

impl Switch for Http {
    fn kind(&self) -> &'static str {
        "web pages"
    }

    fn poll(&mut self, full: bool) -> Result<State> {
        let page = self.get("/", &[])?;
        let buttons = parse_buttons(&page);
        if buttons.len() != PORTS {
            return Err("this doesn't look like the antenna switch's page".into());
        }
        let mut st = State::default();
        for (i, (active, name)) in buttons.into_iter().enumerate() {
            if active {
                st.selected = i as u8 + 1;
            }
            st.names[i] = name;
        }
        self.names = st.names.clone();
        if full {
            let mut b = self.form_values("/FREQS")?;
            for l in b.iter_mut() {
                *l = l.trim_end_matches(';').trim().to_string();
            }
            st.bands = Some(b);
        }
        Ok(st)
    }

    fn select(&mut self, port: u8) -> Result<()> {
        let page = PAGES.get((port as usize).wrapping_sub(1)).ok_or("output must be 1 to 5")?;
        self.get(&format!("/{page}"), &[]).map(|_| ())
    }

    fn set_names(&mut self, names: &[String; PORTS]) -> Result<()> {
        let mut clean: [String; PORTS] = Default::default();
        for (c, n) in clean.iter_mut().zip(names) {
            *c = device::check_name(n)?;
        }
        self.save_form("/NAMES", &clean)
    }

    fn set_bands(&mut self, bands: &[String; PORTS]) -> Result<()> {
        // The firmware joins the five lists and splits them again at ';', so
        // each list has to end with one (an empty list is just ";").
        let lists = device::check_band_map(bands)?.map(|l| format!("{l};"));
        self.save_form("/FREQS", &lists)
    }

    fn set_wifi(&mut self, ssid: &str, psk: &str) -> Result<()> {
        device::check_wifi(ssid, psk, true)?;
        let q = [("ssid".to_string(), ssid.to_string()), ("pswd".to_string(), psk.to_string())];
        // The switch answers first, then drops Wi-Fi to join the new network.
        match self.get("/SSID", &q) {
            Ok(_) => Ok(()),
            Err(e) if e.contains("timed out") || e.contains("network error") => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// The buttons on the main page, in order: (selected, name).
pub fn parse_buttons(page: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let mut rest = page;
    while let Some(i) = rest.find("<a class=\"") {
        rest = &rest[i + 10..];
        let Some(end) = rest.find('"') else { break };
        let class = &rest[..end];
        let Some(gt) = rest.find('>') else { break };
        let Some(close) = rest[gt..].find("</a>") else { break };
        let name = html_unescape(rest[gt + 1..gt + close].trim());
        if class.contains("_state") {
            out.push((class == "active_state", name));
        }
        rest = &rest[gt + close..];
    }
    out
}

/// The value of the form input with this id, trimmed.
pub fn form_value(page: &str, id: &str) -> Option<String> {
    let at = page.find(&format!("id=\"{id}\""))?;
    let rest = &page[at..];
    let v = rest.find("value=\"")? + 7;
    let end = rest[v..].find('"')?;
    Some(html_unescape(rest[v..v + end].trim()))
}

fn html_unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn net_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => "no answer (timed out)".into(),
        ureq::Error::Io(e) => format!("network error: {e}"),
        ureq::Error::ConnectionFailed | ureq::Error::HostNotFound => "cannot reach the switch".into(),
        e => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Built the way handleRoot() in AS_Wifi.cpp builds it.
    fn root(active: usize) -> String {
        let mut s = String::from("<!DOCTYPE html><html><head><title>WR9R Antenna Selector</title></head><body>");
        for (i, p) in PAGES.iter().enumerate() {
            let class = if i + 1 == active { "active_state" } else { "inactive_state" };
            s += &format!(
                "<div class=\"button_cont\" align=\"center\"><a class=\"{class}\" href=\"{p}\"target=\"_self\" rel=\"nofollow noopener\">Ant {}</a></div><br>",
                i + 1
            );
        }
        s + "</body></html>"
    }

    #[test]
    fn buttons() {
        let b = parse_buttons(&root(3));
        assert_eq!(b.len(), 5);
        assert!(b[2].0 && !b[0].0);
        assert_eq!(b[4].1, "Ant 5");
    }

    #[test]
    fn form() {
        // As FREQchange() writes it: a space after the opening quote.
        let page = "<label for=\"ant2\">ANT-2: </label><input type=\"text\" id=\"ant2\" value=\" 14,21,28;\" name=\"ant2\"><br>";
        assert_eq!(form_value(page, "ant2").unwrap(), "14,21,28;");
        assert!(form_value(page, "ant3").is_none());
    }
}

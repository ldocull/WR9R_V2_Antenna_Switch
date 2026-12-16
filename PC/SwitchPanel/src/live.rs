//! Shared live state, and the worker thread that owns the connection to the
//! switch: it polls the switch and runs the UI's requests one at a time.

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::device::{State, Switch, PORTS};
use crate::discover::Found;
use crate::http::Http;
use crate::tcp::Tcp;

/// Read the band lists every this many polls.
const FULL_EVERY: u64 = 15;

#[derive(Default)]
pub struct Live {
    /// Address being polled. Empty: not connected.
    pub host: String,
    /// The switch answered the last poll.
    pub connected: bool,
    pub error: Option<String>,
    pub state: Option<State>,
    /// Last band lists read from the switch.
    pub bands: Option<[String; PORTS]>,
    /// How the app talks to the switch ("web pages", "TCP").
    pub kind: &'static str,
    pub bands_apply_live: bool,
    /// Message while a search is running.
    pub searching: Option<String>,
    /// Switches the last search found.
    pub found: Vec<Found>,
    /// Bumped when the switch's settings were read again, so edit forms reload.
    pub settings_seq: u64,
    pub log: VecDeque<String>,
    started: Option<Instant>,
}

pub type LiveRef = Arc<Mutex<Live>>;

impl Live {
    pub fn new() -> LiveRef {
        Arc::new(Mutex::new(Live { started: Some(Instant::now()), ..Default::default() }))
    }

    pub fn log(&mut self, msg: impl Into<String>) {
        let t = self.started.map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0);
        self.log.push_back(format!("[{t:>7.1}s] {}", msg.into()));
        while self.log.len() > 500 {
            self.log.pop_front();
        }
    }
}

/// Something the UI asks of the switch.
#[derive(Debug, Clone)]
pub enum Job {
    Select(u8),
    /// Select the output for a band, as the radio would ("20m").
    Band(String),
    Names([String; PORTS]),
    Bands([String; PORTS]),
    Wifi { ssid: String, psk: String },
    SwitchName(String),
    /// Read everything again now.
    Refresh,
}

/// Start the worker; send it Jobs through the returned channel.
pub fn spawn_worker(live: LiveRef, ctx: egui::Context) -> Sender<Job> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || worker(live, ctx, rx));
    tx
}

/// The TCP control channel if the switch has one, else its web pages.
fn connect(host: &str) -> Box<dyn Switch> {
    match Tcp::connect(host, Duration::from_millis(1500)) {
        Ok(t) => Box::new(t),
        Err(_) => Box::new(Http::new(host, Duration::from_millis(1500))),
    }
}

fn worker(live: LiveRef, ctx: egui::Context, rx: Receiver<Job>) {
    let mut sw: Option<(String, Box<dyn Switch>)> = None;
    let mut n: u64 = 0;
    loop {
        let wait = sw.as_ref().map(|(_, s)| s.poll_interval()).unwrap_or(Duration::from_millis(500));
        let job = match rx.recv_timeout(wait) {
            Ok(j) => Some(j),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let host = live.lock().unwrap().host.clone();
        if host.is_empty() {
            sw = None;
            if let Some(j) = job {
                live.lock().unwrap().log(format!("{}: not connected to a switch", describe(&j)));
            }
            continue;
        }
        if sw.as_ref().is_none_or(|(h, _)| *h != host) || n == 0 {
            let s = connect(&host);
            {
                let mut l = live.lock().unwrap();
                l.kind = s.kind();
                l.bands_apply_live = s.bands_apply_live();
            }
            sw = Some((host.clone(), s));
            n = 0;
        }
        let s = &mut sw.as_mut().unwrap().1;

        let mut full = n.is_multiple_of(FULL_EVERY);
        if let Some(j) = job {
            let what = describe(&j);
            full |= matches!(j, Job::Bands(_) | Job::Names(_) | Job::Refresh);
            let r = match &j {
                Job::Select(p) => s.select(*p),
                Job::Band(b) => s.select_band(b),
                Job::Names(v) => s.set_names(v),
                Job::Bands(v) => s.set_bands(v),
                Job::Wifi { ssid, psk } => s.set_wifi(ssid, psk),
                Job::SwitchName(name) => s.set_switch_name(name),
                Job::Refresh => Ok(()),
            };
            let mut l = live.lock().unwrap();
            match r {
                Ok(()) if matches!(j, Job::Refresh) => {}
                Ok(()) => {
                    let mut msg = format!("{what}: done");
                    if matches!(j, Job::Bands(_)) && !l.bands_apply_live {
                        msg += ". The switch uses the new band map after it restarts (power it off and on).";
                    }
                    if matches!(j, Job::Wifi { .. }) {
                        msg += ". The switch is joining that network; connect this PC to it too and press Find.";
                    }
                    l.log(msg);
                }
                Err(e) => l.log(format!("{what} failed: {e}")),
            }
        }
        n += 1;

        let r = s.poll(full);
        let mut l = live.lock().unwrap();
        if l.host != host {
            continue; // changed while we were asking
        }
        match r {
            Ok(mut st) => {
                if !l.connected {
                    l.log(format!("connected to the switch at {host} ({})", s.kind()));
                }
                if l.state.as_ref().is_some_and(|o| o.selected != st.selected) && st.selected != 0 {
                    let name = st.names[st.selected as usize - 1].clone();
                    let why = st.source.as_deref().map(|s| format!(" (by {s})")).unwrap_or_default();
                    l.log(format!("output {} {name} selected{why}", st.selected));
                }
                if let Some(b) = st.bands.take() {
                    l.bands = Some(b);
                    l.settings_seq += 1;
                }
                if l.state.as_ref().is_none_or(|o| o.names != st.names) {
                    l.settings_seq += 1;
                }
                l.connected = true;
                l.error = None;
                l.state = Some(st);
            }
            Err(e) => {
                if l.connected {
                    l.log(format!("lost the switch: {e}"));
                }
                l.connected = false;
                l.error = Some(e);
                n = 0; // reconnect and read everything when it answers again
            }
        }
        drop(l);
        ctx.request_repaint();
    }
}

fn describe(j: &Job) -> String {
    match j {
        Job::Select(p) => format!("select output {p}"),
        Job::Band(b) => format!("select the output for {b}"),
        Job::Names(_) => "save button names".into(),
        Job::Bands(_) => "save band map".into(),
        Job::Wifi { ssid, .. } => format!("join network '{ssid}'"),
        Job::SwitchName(n) => format!("name the switch '{n}'"),
        Job::Refresh => "refresh".into(),
    }
}

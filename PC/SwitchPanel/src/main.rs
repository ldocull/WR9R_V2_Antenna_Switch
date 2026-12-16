//! WR9R Antenna Switch: Windows control panel for the WR9R V2 antenna switch.
//!
//! Finds the switch on the network (by name or address), selects antennas,
//! edits the button names and the band map the radio's band data uses, and
//! moves the switch to another Wi-Fi network.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod device;
mod discover;
mod http;
mod live;
mod settings;
mod tcp;
#[cfg(test)]
mod sim_tests;

use std::sync::mpsc::Sender;

use eframe::egui::{self, Color32, RichText};

use device::{BANDS, PORTS};
use live::{Job, Live, LiveRef};
use settings::Settings;

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Switch,
    Setup,
    Network,
    Log,
}

struct App {
    live: LiveRef,
    jobs: Sender<Job>,
    settings: Settings,
    tab: Tab,
    /// The switch to connect to: name or address, as typed.
    target: String,
    // Setup tab
    names: [String; PORTS],
    /// Output (0-based) each band in BANDS goes to; None: no output.
    assign: [Option<usize>; BANDS.len()],
    setup_dirty: bool,
    loaded_seq: u64,
    setup_error: Option<String>,
    // Network tab
    new_ssid: String,
    new_psk: String,
    new_name: String,
}

const GOOD: Color32 = Color32::from_rgb(90, 200, 120);
const WARN: Color32 = Color32::from_rgb(230, 180, 60);
const BAD: Color32 = Color32::from_rgb(230, 90, 80);
const ACTIVE: Color32 = Color32::from_rgb(7, 200, 3);

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        let settings = Settings::load();
        let live = Live::new();
        let jobs = live::spawn_worker(live.clone(), cc.egui_ctx.clone());
        let target = if settings.want.is_empty() { settings.host.clone() } else { settings.want.clone() };
        let mut app = App {
            live,
            jobs,
            target,
            settings,
            tab: Tab::Switch,
            names: Default::default(),
            assign: [None; BANDS.len()],
            setup_dirty: false,
            loaded_seq: 0,
            setup_error: None,
            new_ssid: String::new(),
            new_psk: String::new(),
            new_name: String::new(),
        };
        app.find(cc.egui_ctx.clone());
        app
    }

    fn send(&self, j: Job) {
        let _ = self.jobs.send(j);
    }

    /// Search for the switch in the background.
    fn find(&mut self, ctx: egui::Context) {
        let live = self.live.clone();
        let last = self.settings.host.clone();
        let want = self.target.trim().to_string();
        {
            let mut l = live.lock().unwrap();
            if l.searching.is_some() {
                return;
            }
            l.searching = Some("searching…".into());
        }
        std::thread::spawn(move || {
            let (l2, c2) = (live.clone(), ctx.clone());
            let found = discover::find(&last, &want, move |m| {
                l2.lock().unwrap().searching = Some(m);
                c2.request_repaint();
            });
            let mut l = live.lock().unwrap();
            l.searching = None;
            match discover::choose(&found, &want) {
                Some(f) => {
                    l.log(format!("found the switch at {}", f.label()));
                    l.host = f.host.clone();
                }
                None if found.is_empty() => l.log(
                    "no switch found. Is it powered and on the same network as this PC? \
                     If it is in setup mode, see the Network tab. You can also type its address and press Connect.",
                ),
                None => {
                    l.log(format!("found {} switches; pick one from the list", found.len()));
                    for f in &found {
                        l.log(format!("  {}", f.label()));
                    }
                }
            }
            l.found = found;
            ctx.request_repaint();
        });
    }

    fn connect(&mut self, host: &str) {
        let mut l = self.live.lock().unwrap();
        l.host = host.trim().to_string();
        l.connected = false;
        l.state = None;
        l.bands = None;
        l.error = None;
        drop(l);
        self.setup_dirty = false;
        self.loaded_seq = 0;
    }

    // ---------------------------------------------------------------- UI

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let (connected, host, searching, error, found, switch_name) = {
            let l = self.live.lock().unwrap();
            let name = l.state.as_ref().and_then(|s| s.switch_name.clone());
            (l.connected, l.host.clone(), l.searching.clone(), l.error.clone(), l.found.clone(), name)
        };
        ui.horizontal(|ui| {
            ui.label("Switch:");
            let edit = ui.add(egui::TextEdit::singleline(&mut self.target).desired_width(160.0).hint_text("name or IP address"));
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Connect").on_hover_text("Connect to this address").clicked() || enter {
                let t = self.target.trim().to_string();
                // A name is looked for on the network; an address is used as is.
                if t.parse::<std::net::Ipv4Addr>().is_ok() || t.contains('.') {
                    self.connect(&t);
                } else {
                    self.find(ui.ctx().clone());
                }
                self.settings.want = t;
                self.settings.save();
            }
            if ui.add_enabled(searching.is_none(), egui::Button::new("Find")).on_hover_text("Search the network").clicked() {
                self.find(ui.ctx().clone());
            }
            if found.len() > 1 {
                egui::ComboBox::from_id_salt("found").selected_text("Found…").show_ui(ui, |ui| {
                    for f in &found {
                        if ui.selectable_label(f.host == host, f.label()).clicked() {
                            self.connect(&f.host);
                        }
                    }
                });
            }
            ui.separator();
            if let Some(m) = &searching {
                ui.spinner();
                ui.label(m);
            } else if connected {
                let n = switch_name.map(|n| format!("{n} ")).unwrap_or_default();
                let kind = self.live.lock().unwrap().kind;
                ui.colored_label(GOOD, format!("● {n}{host}"));
                ui.label(RichText::new(format!("via {kind}")).weak());
            } else if host.is_empty() {
                ui.colored_label(WARN, "not connected");
            } else {
                ui.colored_label(BAD, format!("✖ {host}: {}", error.unwrap_or_else(|| "connecting…".into())));
            }
        });
        // Remember a host that answered.
        if connected && !host.is_empty() && self.settings.host != host {
            self.settings.host = host;
            self.settings.save();
        }
    }

    fn tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (t, name) in [(Tab::Switch, "Switch"), (Tab::Setup, "Names and bands"), (Tab::Network, "Network"), (Tab::Log, "Log")] {
                ui.selectable_value(&mut self.tab, t, name);
            }
        });
        ui.separator();
    }

    fn switch_tab(&mut self, ui: &mut egui::Ui) {
        let (connected, st, bands, kind) = {
            let l = self.live.lock().unwrap();
            (l.connected, l.state.clone(), l.bands.clone(), l.kind)
        };
        let Some(st) = st.filter(|_| connected) else {
            ui.label("Not connected to a switch. Press Find, or type its name or address.");
            return;
        };
        ui.add_space(8.0);
        for i in 0..PORTS {
            let on = st.selected as usize == i + 1;
            let name = if st.names[i].is_empty() { format!("Output {}", i + 1) } else { st.names[i].clone() };
            let text = RichText::new(name).size(20.0).strong().color(if on { Color32::BLACK } else { Color32::WHITE });
            let fill = if on { ACTIVE } else { Color32::from_rgb(70, 110, 140) };
            ui.horizontal(|ui| {
                let b = egui::Button::new(text).fill(fill).min_size(egui::vec2(260.0, 44.0)).corner_radius(22.0);
                if ui.add(b).clicked() && !on {
                    self.send(Job::Select(i as u8 + 1));
                }
                ui.label(RichText::new(format!("{}", i + 1)).weak());
                if let Some(b) = &bands {
                    ui.label(RichText::new(device::describe_bands(&b[i])).weak());
                }
            });
            ui.add_space(4.0);
        }
        ui.add_space(6.0);
        if kind == "TCP" {
            ui.horizontal_wrapped(|ui| {
                ui.label("Act as the radio, go to band:");
                for (_, b) in BANDS {
                    if ui.small_button(b).clicked() {
                        self.send(Job::Band(b.to_string()));
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            if let Some(s) = &st.source {
                ui.label(format!("Last change by: {s}"));
            }
            if let Some(b) = &st.radio_band {
                ui.label(format!("Radio band: {b}"));
            }
        });
        ui.label(RichText::new("Pressing a button here or on the switch overrides the radio until its band changes.").weak());
    }

    /// Load the setup form from the switch unless the user is editing it.
    fn load_setup(&mut self) {
        let l = self.live.lock().unwrap();
        if self.setup_dirty || l.settings_seq == self.loaded_seq {
            return;
        }
        let (Some(st), Some(bands)) = (&l.state, &l.bands) else { return };
        self.names = st.names.clone();
        self.assign = [None; BANDS.len()];
        for (out, list) in bands.iter().enumerate() {
            for v in list.split(',').filter_map(|v| v.trim().parse::<u8>().ok()) {
                let v = if v == device::TEN_METER_TOP { 28 } else { v };
                if let Some(k) = BANDS.iter().position(|(b, _)| *b == v) {
                    self.assign[k].get_or_insert(out);
                }
            }
        }
        self.loaded_seq = l.settings_seq;
        self.setup_error = None;
    }

    fn band_lists(&self) -> [String; PORTS] {
        let mut lists: [Vec<String>; PORTS] = Default::default();
        for (k, a) in self.assign.iter().enumerate() {
            if let Some(o) = a {
                lists[*o].push(BANDS[k].0.to_string());
                if BANDS[k].0 == 28 {
                    lists[*o].push(device::TEN_METER_TOP.to_string());
                }
            }
        }
        lists.map(|l| l.join(","))
    }

    fn setup_tab(&mut self, ui: &mut egui::Ui) {
        self.load_setup();
        let (connected, loaded, apply_live) = {
            let l = self.live.lock().unwrap();
            (l.connected, l.bands.is_some() && l.state.is_some(), l.bands_apply_live)
        };
        if !connected || !loaded {
            ui.label(if connected { "Reading the switch…" } else { "Not connected to a switch." });
            return;
        }

        ui.label(RichText::new("Button names").strong());
        egui::Grid::new("names").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
            for i in 0..PORTS {
                ui.label(format!("Output {}", i + 1));
                if ui.add(egui::TextEdit::singleline(&mut self.names[i]).desired_width(220.0).char_limit(device::MAX_FIELD)).changed() {
                    self.setup_dirty = true;
                }
                ui.end_row();
            }
        });

        ui.add_space(10.0);
        ui.label(RichText::new("Band map").strong());
        ui.label(RichText::new("When the radio changes band, the switch selects the output picked here.").weak());
        egui::ScrollArea::vertical().max_height(ui.available_height() - 60.0).show(ui, |ui| {
            egui::Grid::new("bands").num_columns(PORTS + 2).spacing([10.0, 3.0]).striped(true).show(ui, |ui| {
                ui.label("");
                for i in 0..PORTS {
                    let n = if self.names[i].trim().is_empty() { format!("{}", i + 1) } else { self.names[i].trim().to_string() };
                    ui.label(RichText::new(n).strong());
                }
                ui.label(RichText::new("none").weak());
                ui.end_row();
                for (k, (_, label)) in BANDS.iter().enumerate() {
                    ui.label(*label);
                    for o in 0..PORTS {
                        if ui.radio(self.assign[k] == Some(o), "").clicked() {
                            self.assign[k] = Some(o);
                            self.setup_dirty = true;
                        }
                    }
                    if ui.radio(self.assign[k].is_none(), "").clicked() {
                        self.assign[k] = None;
                        self.setup_dirty = true;
                    }
                    ui.end_row();
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(self.setup_dirty, egui::Button::new("Save to switch")).clicked() {
                let names = self.names.clone();
                let lists = self.band_lists();
                let checked: device::Result<Vec<String>> = names.iter().map(|n| device::check_name(n)).collect();
                match (checked, device::check_band_map(&lists)) {
                    (Err(e), _) | (_, Err(e)) => self.setup_error = Some(e),
                    (Ok(_), Ok(lists)) => {
                        self.send(Job::Names(names));
                        self.send(Job::Bands(lists));
                        self.setup_dirty = false;
                        self.loaded_seq = 0; // reload what the switch saved
                        self.setup_error = None;
                    }
                }
            }
            if ui.add_enabled(self.setup_dirty, egui::Button::new("Undo changes")).clicked() {
                self.setup_dirty = false;
                self.loaded_seq = 0;
                self.send(Job::Refresh);
            }
            if !apply_live {
                ui.label(RichText::new("A new band map takes effect after the switch restarts.").weak());
            }
        });
        if let Some(e) = &self.setup_error {
            ui.colored_label(BAD, e);
        }
    }

    fn network_tab(&mut self, ui: &mut egui::Ui) {
        let (connected, host, st, web) = {
            let l = self.live.lock().unwrap();
            (l.connected, l.host.clone(), l.state.clone(), l.kind == "web pages")
        };
        let in_setup = connected && host == discover::SETUP_AP_IP;

        ui.group(|ui| {
            ui.label(RichText::new("First-time setup").strong());
            ui.label(format!(
                "When the switch can't join a network it starts its own Wi-Fi network, named WR9R-Setup-XXXX \
                 (WR9Ras followed by a number on older firmware), password {}. To put it on your network:",
                discover::SETUP_AP_PSK
            ));
            ui.label("1. Power the switch and wait about 10 seconds.");
            ui.label("2. On this PC, join the WR9R-Setup-… Wi-Fi network.");
            ui.label("3. Press Find. The switch is at 192.168.4.1.");
            ui.label("4. Enter your network's name and password below and press Send.");
            ui.label("5. Put this PC back on your network and press Find again.");
            if in_setup {
                ui.colored_label(GOOD, "Connected to a switch in setup mode. Do step 4 now.");
            }
        });

        ui.add_space(8.0);
        ui.add_enabled_ui(connected, |ui| {
            ui.group(|ui| {
                ui.label(RichText::new("Join a Wi-Fi network").strong());
                egui::Grid::new("wifi").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    ui.label("Network name");
                    ui.add(egui::TextEdit::singleline(&mut self.new_ssid).char_limit(device::SSID_MAX));
                    ui.end_row();
                    ui.label("Password");
                    ui.add(egui::TextEdit::singleline(&mut self.new_psk).password(true).char_limit(device::PSK_MAX));
                    ui.end_row();
                });
                let check = device::check_wifi(self.new_ssid.trim(), &self.new_psk, web);
                ui.horizontal(|ui| {
                    if ui.add_enabled(check.is_ok(), egui::Button::new("Send")).clicked() {
                        let (ssid, psk) = (self.new_ssid.trim().to_string(), std::mem::take(&mut self.new_psk));
                        self.send(Job::Wifi { ssid, psk });
                    }
                    if let Err(e) = check {
                        if !self.new_ssid.is_empty() || !self.new_psk.is_empty() {
                            ui.label(RichText::new(e).weak());
                        }
                    }
                });
                ui.label(RichText::new("The switch restarts to join it. If it can't, it comes back in setup mode.").weak());
            });

            ui.add_space(8.0);
            ui.group(|ui| {
                ui.label(RichText::new("Switch name").strong());
                let has_name = st.as_ref().is_some_and(|s| s.switch_name.is_some());
                if has_name {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text(st.as_ref().and_then(|s| s.switch_name.clone()).unwrap_or_default()));
                        if ui.add_enabled(device::check_name(&self.new_name).is_ok_and(|n| !n.is_empty()), egui::Button::new("Rename")).clicked() {
                            self.send(Job::SwitchName(self.new_name.trim().to_string()));
                            self.new_name.clear();
                        }
                    });
                } else {
                    ui.label(RichText::new("This switch's firmware has no name yet; it is found by its address.").weak());
                }
            });
        });
    }

    fn log_tab(&mut self, ui: &mut egui::Ui) {
        let lines: Vec<String> = self.live.lock().unwrap().log.iter().cloned().collect();
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false; 2]).show(ui, |ui| {
            for l in lines {
                ui.label(RichText::new(l).monospace());
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            self.top_bar(ui);
            ui.add_space(2.0);
        });
        egui::CentralPanel::default_margins().show(ui, |ui| {
            self.tabs(ui);
            match self.tab {
                Tab::Switch => self.switch_tab(ui),
                Tab::Setup => self.setup_tab(ui),
                Tab::Network => self.network_tab(ui),
                Tab::Log => self.log_tab(ui),
            }
        });
    }
}

/// The largest image in app_icon.ico, for the window's title bar and taskbar.
/// Icon images are stored either as PNG or as a BMP-style bitmap; both are read.
fn window_icon() -> Option<egui::IconData> {
    let ico: &[u8] = include_bytes!("../app_icon.ico");
    let count = u16::from_le_bytes([*ico.get(4)?, *ico.get(5)?]) as usize;
    let mut best: Option<(u32, &[u8])> = None;
    for i in 0..count {
        let e = ico.get(6 + 16 * i..22 + 16 * i)?;
        let w = if e[0] == 0 { 256 } else { e[0] as u32 };
        let size = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let off = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        let data = ico.get(off..off + size)?;
        if best.is_none_or(|(bw, _)| w > bw) {
            best = Some((w, data));
        }
    }
    let data = best?.1;
    if data.starts_with(b"\x89PNG") {
        eframe::icon_data::from_png_bytes(data).ok()
    } else {
        bmp_icon(data)
    }
}

/// A 32-bit BMP-style icon image (BITMAPINFOHEADER, bottom-up BGRA rows, then a mask).
fn bmp_icon(d: &[u8]) -> Option<egui::IconData> {
    let rd = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let hdr = rd(0)? as usize;
    let w = rd(4)? as usize;
    let h = rd(8)? as usize / 2; // the height counts the mask too
    let bpp = u16::from_le_bytes([*d.get(14)?, *d.get(15)?]);
    if bpp != 32 || w == 0 || h == 0 {
        return None;
    }
    let px = d.get(hdr..hdr + w * h * 4)?;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in (0..h).rev() {
        for p in px[y * w * 4..(y + 1) * w * 4].chunks_exact(4) {
            rgba.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    Some(egui::IconData { rgba, width: w as u32, height: h as u32 })
}

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default();
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_title("WR9R Antenna Switch")
            .with_inner_size([660.0, 680.0])
            .with_min_inner_size([480.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native("WR9R Antenna Switch", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

#[cfg(test)]
mod icon_tests {
    #[test]
    fn app_icon_loads() {
        let i = super::window_icon().expect("app_icon.ico has a PNG or 32-bit image");
        assert_eq!(i.rgba.len(), (i.width * i.height * 4) as usize);
    }
}

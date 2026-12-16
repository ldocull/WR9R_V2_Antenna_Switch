//! Tests against a running switch (or a simulator of one) on 127.0.0.1.
//! They are skipped unless WR9R_SIM is set: `tcp` for a switch with the
//! control channel (firmware 2.1+), `web` for one with web pages only.
//! Run with `cargo test -- --test-threads=1`.

use std::time::Duration;

use crate::device::Switch;
use crate::{discover, http::Http, tcp::Tcp};

fn sim(kind: &str) -> bool {
    std::env::var("WR9R_SIM").is_ok_and(|v| v == kind)
}

const T: Duration = Duration::from_millis(1500);

#[test]
fn tcp_control() {
    if !sim("tcp") {
        return;
    }
    let mut t = Tcp::connect("127.0.0.1", T).unwrap();
    assert!(t.name().is_some());
    let st = t.poll(true).unwrap();
    let bands = st.bands.clone().unwrap();
    assert_eq!(bands[1], "14,21,28");

    t.select(3).unwrap();
    let st = t.poll(false).unwrap();
    assert_eq!(st.selected, 3);
    assert_eq!(st.source.as_deref(), Some("Tcp"));

    // Move 21 MHz from output 2 to output 3, rename output 4.
    let mut b = bands.clone();
    b[1] = "14,28".into();
    b[2] = format!("{},21", b[2]);
    t.set_bands(&b).unwrap();
    let mut names = st.names.clone();
    names[3] = "Loop".into();
    t.set_names(&names).unwrap();
    let st = t.poll(true).unwrap();
    assert_eq!(st.names[3], "Loop");
    assert!(st.bands.as_ref().unwrap()[2].ends_with(",21"));

    t.select_band("15m").unwrap();
    assert_eq!(t.poll(false).unwrap().selected, 3);
    t.select_band("20m").unwrap();
    assert_eq!(t.poll(false).unwrap().selected, 2);
    assert!(t.select_band("2200m").is_err());

    // Put things back.
    t.set_bands(&bands).unwrap();
    names[3] = "ANT-4".into();
    t.set_names(&names).unwrap();

    assert!(t.set_wifi("HomeNet", "short").is_err());
    t.set_wifi("HomeNet", "password1").unwrap();
}

#[test]
fn tcp_discovery() {
    if !sim("tcp") {
        return;
    }
    let found = discover::udp_find("", Duration::from_millis(800));
    assert!(found.iter().any(|f| f.name.as_deref() == Some("Shack Switch")), "{found:?}");
    let named = discover::udp_find("shack switch", Duration::from_millis(800));
    assert_eq!(named.len(), 1);
    assert!(discover::udp_find("Other", Duration::from_millis(500)).is_empty());

    let found = discover::find("", "Shack Switch", |_| {});
    let f = discover::choose(&found, "Shack Switch").unwrap();
    assert_eq!(f.host, "127.0.0.1");
}

#[test]
fn web_pages() {
    if !sim("web") {
        return;
    }
    let mut h = Http::new("127.0.0.1", T);
    assert!(h.is_switch());
    let st = h.poll(true).unwrap();
    let bands = st.bands.clone().unwrap();
    assert_eq!(bands[1], "14,21,28");

    h.select(4).unwrap();
    assert_eq!(h.poll(false).unwrap().selected, 4);

    let mut b = bands.clone();
    b[3] = "29".into();
    h.set_bands(&b).unwrap();
    assert_eq!(h.poll(true).unwrap().bands.unwrap()[3], "29");
    h.set_bands(&bands).unwrap();

    assert!(h.set_wifi("Home", "password1").is_err());
    h.set_wifi("HomeNet", "password1").unwrap();

    // Found by its web page when it doesn't answer discovery.
    let f = discover::probe("127.0.0.1", T).unwrap();
    assert_eq!(f.buttons.len(), 5);
    assert!(f.name.is_none());
}

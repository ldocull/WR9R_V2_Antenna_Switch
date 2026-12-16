# WR9R Antenna Switch (PC app)

A small Windows program for the WR9R V2 antenna switch. It finds the switch on the network by
name, switches antennas, edits the button names and the band map, and puts a new switch on your
Wi-Fi network. It is built the same way as the ATU-100 Panel (Rust, egui).

## What it does

- **Switch tab**: five big buttons, one per output, with the bands each one covers. The selected
  output is green. With firmware 2.1 or later it also shows what made the last change (front panel,
  web page, K3, Yaesu, TCP), the band the radio reported, and has "go to band" buttons that act like
  the radio, to try out the band map.
- **Names and bands tab**: the five button names, and a grid of bands (160 m to 6 m) against
  outputs: pick which output each band selects, then **Save to switch**. The app checks the map
  before sending it (no band on two outputs, lengths the switch can store).
- **Network tab**: first-time setup steps, joining another Wi-Fi network, and (firmware 2.1+)
  renaming the switch.
- **Log tab**: what happened.

## Finding the switch

Type the switch's name or address in the top bar, or leave it empty, and press **Find**. The app
tries, in order:

1. what you typed, then the last switch it used;
2. a discovery broadcast on UDP port 3628 (every switch with firmware 2.1 or later answers with
   its name);
3. the switch's mDNS name (`shack-switch.local` for a switch named "Shack Switch") and the setup
   access point address, 192.168.4.1;
4. only if nothing answered yet: every address on this PC's own networks, looking for the switch's
   web page (older firmware, which has no discovery).

If it finds several switches, pick one from the **Found…** list.

## Talking to the switch

The app uses the switch's TCP control channel (port 3628, `group::kind::name::value` lines, see
`Firmware/AntennaSwitchV2/PROTOCOL.md`) when the switch has one. Changes then show up at once, and
a new band map works without a restart.

With older firmware it falls back to the switch's web pages (`/`, `/ONE`…`/FIVE`, `/NAMES`,
`/FREQS`, `/SSID`), checking the state once a second. With those, a new band map is used only after
the switch restarts, and the switch has no name, so it is found by address.

## Build

Install Rust from https://rustup.rs, then in this folder:

```
cargo build --release
```

The program is `target\release\wr9r-switch.exe`, with `app_icon.ico` built in as its icon.
Settings are kept in `%APPDATA%\WR9R-Switch\settings.json` (`~/.config/WR9R-Switch` on Linux).

## Releases

GitHub builds the app for Windows and Linux (`.github/workflows/switch-panel-release.yml`)
whenever the app changes on main. To publish a release with both programs, push a tag
that starts with `panel-v`:

```
git tag panel-v1.0.0
git push origin panel-v1.0.0
```

The release then shows up on the repository's Releases page with `wr9r-switch-windows-x64.exe`
and `wr9r-switch-linux-x64`. On Linux, make the file executable (`chmod +x`) before running it.

## Tests

`cargo test` runs the unit tests. To test against a switch without hardware, start the simulator
(Python 3; it listens on 127.0.0.1 port 80 and TCP/UDP port 3628), then run the tests that talk to it:

```
python tools/sim_switch.py both      # switch with the TCP control channel (firmware 2.1+)
set WR9R_SIM=tcp
cargo test -- --test-threads=1

python tools/sim_switch.py web       # older firmware: web pages only
set WR9R_SIM=web
cargo test -- --test-threads=1
```

Those tests are skipped when `WR9R_SIM` is not set.

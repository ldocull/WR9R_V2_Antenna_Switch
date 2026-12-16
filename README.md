# WR9R V2 Antenna Switch

A five-output remote antenna switch controller for the ham shack. It selects one of five
antennas (through an external relay box) from its own front-panel buttons, from a web page,
from a PC app, or automatically from the band data of an Elecraft K3 or a Yaesu radio.
It runs on an ESP32 and joins your Wi-Fi network.

![WR9R V2 Antenna Switch](docs/images/wr9r-v2-switch.png)

**Operator's manual:** [Word](docs/WR9R_V2_Antenna_Switch_Operators_Manual.docx) ·
[PDF](docs/WR9R_V2_Antenna_Switch_Operators_Manual.pdf)

## Features

- **Five outputs** to a remote relay box. The selected output is switched to the supply
  voltage through a solid-state relay; the box's relays return to ground.
- **Five lighted front-panel buttons.** The ring of the selected output's button lights.
- **Automatic band following** from an Elecraft K3/K3S (HD-15 ACC port band data) or a Yaesu
  radio (8-pin mini-DIN TUNER/LINEAR port band data). A band map sets which output each band
  picks.
- **Wi-Fi control**: a built-in web page, a TCP control channel (port 3628) in the same
  `group::kind::name::value` form as the KAT500 remote server, UDP discovery and mDNS
  (`<switch-name>.local`).
- **PC app** for Windows and Linux: finds the switch by name, switches antennas, edits the
  button names and the band map, and puts a new switch on your network.
- **K3 power-on**: when the switch powers up it pulses the K3's POWER ON line to turn the radio on.
- Settings (names, band map, Wi-Fi, switch name) are kept in the switch through power cycles.

## Connections at a glance

![Rear panel](docs/images/wr9r-v2-rear-panel.png)

| Rear panel label | Connector | Use |
|---|---|---|
| To Relay Box | 6-position terminal block | Outputs 1–5 (terminals 1–5, terminal 1 at the left end seen from the rear) and ground (terminal 6). The selected output carries the supply voltage, up to about 200 mA |
| YAESU RIG | 8-pin mini-DIN | Yaesu TUNER/LINEAR port: band data and the radio's 13.8 V "radio on" sense |
| From K3/K3S | HD-15 male | Elecraft K3/K3S ACC port: band data and the K3's POWER ON line |
| To KPA/KAT | HD-15 female | The same ACC signals, wired pin for pin, passed through to a KPA500, KAT500 or other accessory |
| 12VDC In | DC barrel jack | 12–13.8 V DC, center positive. A series diode protects against reversed power |

| Front panel | Use |
|---|---|
| Five lighted pushbuttons | Select outputs 1–5, left to right. The selected output's ring lights |
| Left LED | Lit while a Yaesu radio is connected and switched on |
| Right LED (OVERRIDE) | Lit when the antenna was picked by hand (button, web page or PC app) rather than by the radio's band |

Pinouts are in the [operator's manual](docs/WR9R_V2_Antenna_Switch_Operators_Manual.pdf).

## Quick start

1. Wire the relay box to the terminal block and plug in 12–13.8 V DC.
2. The first time, the switch can't find a network, so after about 6 seconds it starts its
   own Wi-Fi network named `WR9R-Setup-XXXX` (password `12345678`).
3. Join that network from a PC, then use the PC app's **Network** tab (or the web page
   `http://192.168.4.1/SSID`) to give the switch your network name and password. It restarts
   and joins your network.
4. In the PC app, press **Find**. Set the button names and the band map on the
   **Names and bands** tab.
5. Connect the radio: the K3's ACC port to **From K3/K3S**, or the Yaesu TUNER/LINEAR port
   to **YAESU RIG**. Change bands and the switch follows.

## PC app

![PC app, Switch tab](docs/images/app-switch.png)

Download `wr9r-switch-windows-x64.exe` or `wr9r-switch-linux-x64` from the
[Releases page](https://github.com/ldocull/WR9R_V2_Antenna_Switch/releases). No installer
is needed. See [PC/SwitchPanel/README.md](PC/SwitchPanel/README.md) to build it yourself.

## Repository layout

| Folder | What's in it |
|---|---|
| [`Firmware/AntennaSwitchV2`](Firmware/AntennaSwitchV2) | ESP32 firmware (PlatformIO, Arduino framework). [PROTOCOL.md](Firmware/AntennaSwitchV2/PROTOCOL.md) documents the TCP control channel and discovery |
| [`PC/SwitchPanel`](PC/SwitchPanel) | PC app (Rust, egui), with a switch simulator for testing |
| [`Hardware/KiCad`](Hardware/KiCad) | Schematic, PCB layout, BOM and Gerbers |
| [`Hardware/CASE_FILES`](Hardware/CASE_FILES) | Enclosure CAD (FreeCAD, STEP, STL, 3MF) for 3D printing |
| [`docs`](docs) | Operator's manual and images |

## Building the firmware

Install [PlatformIO](https://platformio.org/) (the VS Code extension is easiest), open
`Firmware/AntennaSwitchV2`, set `upload_port` and `monitor_port` in `platformio.ini` to the
ESP32's serial port, then **Build** and **Upload**. The serial monitor runs at 115200 baud and
shows the switch's address, Wi-Fi status and every change.

## Network control

The switch listens on TCP port 3628 for lines such as:

```
switch::dropdown::Antenna::2        select output 2
switch::meter::Band::20m            select whatever output 20 m is mapped to
server::status                      report the full state
```

It reports every change to all connected clients. The full reference, including
configuration commands and discovery, is in
[PROTOCOL.md](Firmware/AntennaSwitchV2/PROTOCOL.md).

## License

This project (firmware, PC app, hardware design files, enclosure and documentation) is
released under the [MIT License](LICENSE). Copyright (c) 2020–2026 Larry D. O'Cull, WR9R.

Some files come from other people and keep their own licenses:

- `Firmware/AntennaSwitchV2/src/ESP32TimeHelper.cpp`, `WiFiClientSecureESP32.cpp`,
  `ssl_client32.cpp` and their headers: MIT (K. Suwatchai), with parts under LGPL-2.1
  (Hristo Gochkov, Evandro Copercini) and Apache-2.0 (ARM mbed TLS), as their headers say.
- KiCad part libraries in `Hardware/KiCad/WifiAntSwitch_V2/` (`691322110006/`,
  `DCJ200_10_A_K1_K/`, `ESP32_DEVKITC_32E/`, `ul_*`, and the vendor `.step`/`.stp` models):
  supplied by SnapMagic, Ultra Librarian and the part makers under their own terms. They are
  included only so the KiCad project opens; they are not covered by the MIT License.

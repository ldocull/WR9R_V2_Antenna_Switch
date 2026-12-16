const fs = require('fs');
const path = require('path');
const {
  Document, Packer, Paragraph, TextRun, ImageRun, Table, TableRow, TableCell,
  WidthType, ShadingType, AlignmentType, HeadingLevel, LevelFormat, PageBreak,
  Header, Footer, PageNumber, TabStopType, BorderStyle,
} = require('docx');

const IMG = process.argv[2];
const OUT = process.argv[3];
const TOC = JSON.parse((process.argv[4] && fs.existsSync(process.argv[4])) ? fs.readFileSync(process.argv[4], 'utf8') : '[]');
const FONT = 'Arial';
const W = 9360; // content width, DXA (Letter, 1in margins)

const img = (name, wIn) => {
  const data = fs.readFileSync(path.join(IMG, name));
  const w = data.readUInt32BE(16), h = data.readUInt32BE(20);
  const px = wIn * 96;
  return new Paragraph({ alignment: AlignmentType.CENTER, spacing: { before: 120, after: 60 },
    children: [new ImageRun({ type: 'png', data, transformation: { width: px, height: Math.round(px * h / w) },
      altText: { title: name, description: name, name } })] });
};
const caption = (t) => new Paragraph({ alignment: AlignmentType.CENTER, spacing: { after: 200 },
  children: [new TextRun({ text: t, italics: true, size: 18, color: '555555' })] });

// Inline markup: **bold**, `code`
const runs = (t) => t.split(/(\*\*[^*]+\*\*|`[^`]+`)/).filter(Boolean).map(s =>
  s.startsWith('**') ? new TextRun({ text: s.slice(2, -2), bold: true })
  : s.startsWith('`') ? new TextRun({ text: s.slice(1, -1), font: 'Consolas' })
  : new TextRun(s));
const p = (t, opts = {}) => new Paragraph({ children: runs(t), spacing: { after: 120 }, ...opts });
const h1 = (t) => new Paragraph({ heading: HeadingLevel.HEADING_1, children: [new TextRun(t)] });
const h2 = (t) => new Paragraph({ heading: HeadingLevel.HEADING_2, children: [new TextRun(t)] });
const bullet = (t) => new Paragraph({ numbering: { reference: 'bul', level: 0 }, children: runs(t), spacing: { after: 60 } });
let listNo = 0;
const steps = (items) => { const ref = 'num' + (listNo++ % 12);
  return items.map(t => new Paragraph({ numbering: { reference: ref, level: 0 }, children: runs(t), spacing: { after: 60 } })); };
const note = (label, t) => new Paragraph({ spacing: { before: 60, after: 160 },
  shading: { type: ShadingType.CLEAR, fill: label === 'CAUTION' ? 'FDECEA' : 'EAF2FB', color: 'auto' },
  border: { left: { style: BorderStyle.SINGLE, size: 18, color: label === 'CAUTION' ? 'C0392B' : '2E75B6', space: 6 } },
  indent: { left: 120, right: 120 },
  children: [new TextRun({ text: label + ': ', bold: true }), ...runs(t)] });
const code = (lines) => lines.map((l, i) => new Paragraph({ shading: { type: ShadingType.CLEAR, fill: 'F2F2F2', color: 'auto' },
  spacing: { after: i === lines.length - 1 ? 160 : 0 }, indent: { left: 240 },
  children: [new TextRun({ text: l || ' ', font: 'Consolas', size: 19 })] }));

const border = { style: BorderStyle.SINGLE, size: 4, color: 'BBBBBB' };
const borders = { top: border, bottom: border, left: border, right: border };
const table = (widths, rows) => new Table({
  width: { size: W, type: WidthType.DXA }, columnWidths: widths,
  rows: rows.map((r, ri) => new TableRow({ tableHeader: ri === 0, cantSplit: true,
    children: r.map((c, ci) => new TableCell({ borders, width: { size: widths[ci], type: WidthType.DXA },
      margins: { top: 60, bottom: 60, left: 100, right: 100 },
      shading: ri === 0 ? { type: ShadingType.CLEAR, fill: '1F3864', color: 'auto' } : undefined,
      children: [new Paragraph({ children: ri === 0 ? [new TextRun({ text: c, bold: true, color: 'FFFFFF' })] : runs(c) })] })) })) });
const gap = () => new Paragraph({ spacing: { after: 120 }, children: [] });
const pb = () => new Paragraph({ children: [new PageBreak()] });

const body = [];
const add = (...x) => x.flat().forEach(e => body.push(e));

// ---------------------------------------------------------------- title page
const title = [
  new Paragraph({ spacing: { before: 1200, after: 120 }, alignment: AlignmentType.CENTER,
    children: [new TextRun({ text: 'WR9R V2 Antenna Switch', bold: true, size: 56, font: FONT, color: '1F3864' })] }),
  new Paragraph({ alignment: AlignmentType.CENTER, spacing: { after: 480 },
    children: [new TextRun({ text: "Operator's Manual", size: 36, font: FONT, color: '444444' })] }),
  img('wr9r-v2-switch.png', 6.0),
  new Paragraph({ alignment: AlignmentType.CENTER, spacing: { before: 480, after: 60 },
    children: [new TextRun({ text: 'Five-output remote antenna switch controller with Wi-Fi, K3/K3S and Yaesu band following', size: 22 })] }),
  new Paragraph({ alignment: AlignmentType.CENTER, spacing: { after: 60 },
    children: [new TextRun({ text: 'Firmware 2.1  ·  PC app 1.0', size: 20, color: '555555' })] }),
  new Paragraph({ alignment: AlignmentType.CENTER,
    children: [new TextRun({ text: "Larry D. O'Cull, WR9R  ·  December 2026", size: 20, color: '555555' })] }),
];

// ---------------------------------------------------------------- contents
add(new Paragraph({ heading: HeadingLevel.HEADING_1, pageBreakBefore: true, children: [new TextRun('Contents')] }),
  ...TOC.map(([t, pg, lvl]) => new Paragraph({ spacing: { after: lvl ? 40 : 100, before: lvl ? 0 : 120 }, indent: { left: lvl ? 360 : 0 },
    tabStops: [{ type: TabStopType.RIGHT, position: 9360, leader: 'dot' }],
    children: [new TextRun({ text: t, bold: !lvl }), new TextRun({ text: '\t' + pg, bold: !lvl })] })), pb());

// ---------------------------------------------------------------- 1 intro
add(h1('1. Introduction'),
  p('The WR9R V2 Antenna Switch selects one of five antennas through an external relay box. You can pick the antenna in four ways:'),
  bullet('with the five lighted buttons on the front panel;'),
  bullet('automatically, from the band data of an Elecraft K3/K3S or a Yaesu radio, using a band map you set;'),
  bullet('from the switch\'s own web page, on any phone, tablet or PC on your network;'),
  bullet('from the WR9R Antenna Switch PC app (Windows or Linux), or any program that speaks its TCP control channel.'),
  p('Only one output is on at a time. Every change, wherever it comes from, is shown at once on the front panel, the web page and the PC app.'),
  h2('What is in the box'),
  bullet('The WR9R V2 Antenna Switch controller.'),
  p('You also need a 12–13.8 V DC supply, a relay box that switches your antenna feed lines, and, for band following, a cable to your radio (HD-15 for the K3/K3S, 8-pin mini-DIN for Yaesu).'),
  h2('Ratings'),
  table([3400, 5960], [
    ['Item', 'Rating'],
    ['Supply', '12–13.8 V DC, center-positive barrel jack. A series diode protects against reversed polarity'],
    ['Outputs', '5, one on at a time. The selected output is switched to the supply voltage (less about 1 V) through a solid-state relay, about 200 mA maximum per output'],
    ['Relay box return', 'Terminal 6 (ground)'],
    ['Wi-Fi', '2.4 GHz 802.11 b/g/n (ESP32). Transmit power is set low (7 dBm) to keep RF out of the shack, so place the switch within good range of the access point'],
    ['Network ports', 'HTTP 80 (web page), TCP 3628 (control), UDP 3628 (discovery), mDNS'],
    ['Radio inputs', 'Elecraft K3/K3S ACC band data (BAND0–3); Yaesu TUNER/LINEAR band data (BAND A–D)'],
  ]),
  note('CAUTION', 'Each output can supply about 200 mA. Use relays whose coil current is within that rating, and fit a flyback diode across each relay coil if the relay box does not already have one.'),
  pb());

// ---------------------------------------------------------------- 2 panels
add(h1('2. Front and rear panels'),
  h2('Front panel'),
  img('wr9r-v2-switch.png', 5.0), caption('Figure 1. The switch, shown with a clear cover. Front panel at the bottom, rear panel at the top.'),
  table([2600, 6760], [
    ['Control', 'What it does'],
    ['Buttons 1–5', 'Select output 1 to 5, numbered left to right. The ring of the selected output\'s button lights green. Press one button at a time'],
    ['Left LED', 'Lit while a Yaesu radio is connected to YAESU RIG and switched on (the switch senses the radio\'s 13.8 V on that port). It also lights briefly at power-up'],
    ['Right LED (OVERRIDE)', 'Lit when the antenna was picked by hand: a front button, the web page, or the PC app. Off when the antenna was picked from the radio\'s band'],
  ]),
  new Paragraph({ heading: HeadingLevel.HEADING_2, pageBreakBefore: true, children: [new TextRun('Rear panel')] }),
  img('wr9r-v2-rear-panel.png', 6.3), caption('Figure 2. Rear panel connections.'),
  table([1800, 2200, 5360], [
    ['Label', 'Connector', 'Use'],
    ['To Relay Box', '6-position terminal block', 'Terminals 1–5 are outputs 1–5; terminal 6 is ground. Seen from the rear, terminal 1 is at the left end'],
    ['YAESU RIG', '8-pin mini-DIN', 'To the Yaesu radio\'s TUNER/LINEAR port: band data and radio-on sense'],
    ['From K3/K3S', 'HD-15 male', 'To the K3/K3S ACC port: band data and the radio\'s POWER ON line'],
    ['To KPA/KAT', 'HD-15 female', 'The same ACC signals, wired pin for pin, for a KPA500, KAT500 or other accessory that also needs the ACC port'],
    ['12VDC In', 'DC barrel jack', '12–13.8 V DC, center positive'],
  ]),
  pb());

// ---------------------------------------------------------------- 3 install
add(h1('3. Installation'),
  h2('3.1 Relay box'),
  p('Wire the relay for antenna 1 between terminal 1 and terminal 6 (ground), antenna 2 between terminal 2 and terminal 6, and so on. When an output is selected, its terminal goes to the supply voltage and that relay pulls in; the other four terminals are off.'),
  p('Name the outputs after the antennas later (section 5), so the buttons on the web page and the PC app read "Beam", "Vertical" and so on.'),
  h2('3.2 Power'),
  p('Plug a 12–13.8 V DC supply into **12VDC In**. The relay coils are powered from this supply, so size it for the controller (about 250 mA) plus one relay coil.'),
  h2('3.3 Elecraft K3 or K3S'),
  ...steps([
    'Connect the K3\'s **ACC** connector to **From K3/K3S** with an HD-15 cable.',
    'If a KPA500, KAT500 or other unit also uses the K3\'s ACC port, connect it to **To KPA/KAT** instead of to the radio. All 15 pins pass straight through.',
    'Make sure the K3 is sending band data on its ACC port (BAND0–BAND3). This is set by the K3 menu entry **CONFIG:KIO3**; see the K3 owner\'s manual.',
  ]),
  p('**Automatic power-on.** When the switch is powered up it pulses the K3\'s POWER ON line (ACC pin 8) for about 3 seconds, which turns the K3 on. To power up the switch without turning the radio on, hold **button 5** while you apply power.'),
  h2('3.4 Yaesu radios'),
  ...steps([
    'Connect the radio\'s **TUNER/LINEAR** (band data) port to **YAESU RIG** with an 8-pin mini-DIN cable.',
    'Switch the radio on. The left front LED lights when the switch sees the radio\'s 13.8 V on that port; band data is only read while it is lit.',
  ]),
  note('NOTE', 'Yaesu radios send the same band code for 60 m and 40 m, so on a Yaesu radio both bands select the output mapped to 40 m (7 MHz).'),
  pb());

// ---------------------------------------------------------------- 4 network
add(h1('4. Putting the switch on your network'),
  p('At power-up the switch tries to join the Wi-Fi network it was given last. If it cannot join within about 6 seconds (or it has never been given one), it starts its own setup Wi-Fi network instead:'),
  table([3400, 5960], [
    ['Setup network', 'Value'],
    ['Network name', '`WR9R-Setup-XXXX`, where XXXX is fixed for each unit (from its hardware address)'],
    ['Password', '`12345678`'],
    ['Switch address', '`192.168.4.1`'],
  ]),
  gap(),
  h2('4.1 With the PC app (recommended)'),
  ...steps([
    'Power the switch and wait about 10 seconds.',
    'On the PC, join the `WR9R-Setup-…` Wi-Fi network.',
    'Start the PC app and press **Find**. It connects to the switch at 192.168.4.1.',
    'On the **Network** tab, enter your network\'s name and password under **Join a Wi-Fi network** and press **Send**. Optionally give the switch a name first under **Switch name** (for example "Shack Switch").',
    'The switch restarts and joins your network. Put the PC back on your own network and press **Find** again.',
  ]),
  img('app-network.png', 3.5), caption('Figure 3. PC app, Network tab.'),
  h2('4.2 With a web browser'),
  ...steps([
    'Join the `WR9R-Setup-…` network from a phone, tablet or PC.',
    'Browse to `http://192.168.4.1/SSID`.',
    'Enter the network name (SSID) and password and press **Submit**. The switch joins the network at once and saves it.',
  ]),
  note('NOTE', 'The web page needs a network name of 5 to 23 characters and a password of at least 8 characters. To join an open network (no password), use the PC app. Network names longer than 23 characters cannot be stored.'),
  h2('4.3 Finding the switch later'),
  p('Once on your network the switch can be found by:'),
  bullet('**its name**: the PC app finds it by name; the switch also answers to `<name>.local` (for example `shack-switch.local` for a switch named "Shack Switch"), and many home routers resolve the bare name too;'),
  bullet('**its address**: shown in the PC app, in your router\'s list of devices, and on the serial monitor at power-up.'),
  p('A new switch is named `WR9R-Switch-XXXX`, with the same XXXX as its setup network. If the switch later cannot reach its network (for example after a router change), it comes back in setup mode; repeat section 4.1.'),
  pb());

// ---------------------------------------------------------------- 5 names & bands
add(h1('5. Button names and the band map'),
  p('Two settings make the switch your own: a **name** for each output, and a **band map** that says which output each band selects when the radio changes band. Both are saved in the switch and kept when power is off.'),
  h2('5.1 With the PC app'),
  p('Open the **Names and bands** tab. Type the five names, then pick one output (or **none**) for each band from 160 m to 6 m, and press **Save to switch**. The app checks the map before sending it: a band can only go to one output. The new map works at once.'),
  img('app-names-bands.png', 3.4), caption('Figure 4. PC app, Names and bands tab.'),
  h2('5.2 With a web browser'),
  p('Browse to `http://<switch>/NAMES` to set the names, and to `http://<switch>/FREQS` to set the band lists. On the FREQS page each output gets a list of bands written as whole megahertz, separated by commas, for example `14,21,28,29` for 20, 15 and 10 m:'),
  table([1560, 1560, 1560, 1560, 1560, 1560], [
    ['Band', 'Enter', 'Band', 'Enter', 'Band', 'Enter'],
    ['160 m', '1', '30 m', '10', '12 m', '24'],
    ['80 m', '3', '20 m', '14', '10 m', '28,29'],
    ['60 m', '5', '17 m', '18', '6 m', '50'],
    ['40 m', '7', '15 m', '21', '', ''],
  ]),
  gap(),
  note('NOTE', 'Put each band in only one list. If a band is in two lists, the lower-numbered output wins. Leave a list empty if that antenna should never be picked by band. A band that is in no list turns all outputs off when the radio\'s band data selects it.'),
  pb());

// ---------------------------------------------------------------- 6 operating
add(h1('6. Operating'),
  h2('6.1 From the front panel'),
  p('Press a button to select that output. Its ring lights, the other outputs turn off, and the **OVERRIDE** LED lights to show the choice was made by hand.'),
  h2('6.2 Following the radio'),
  p('When the K3/K3S or Yaesu radio changes band, the switch selects the output that the band map gives for the new band and turns the **OVERRIDE** LED off. A manual choice (front button, web page or PC app) stays until the radio\'s band next changes; it is not undone while you stay on the same band.'),
  p('Shortly after power-up the switch reads the radio\'s current band and selects the matching output.'),
  h2('6.3 From the web page'),
  p('Browse to the switch\'s name or address (for example `http://shack-switch.local`). The page shows five buttons named after your antennas, with the selected one in green. Tap a button to select it. The page refreshes itself every 5 seconds, so it also shows changes made elsewhere.'),
  table([2800, 6560], [
    ['Page', 'Use'],
    ['`/`', 'The five antenna buttons'],
    ['`/NAMES`', 'Button names'],
    ['`/FREQS`', 'Band lists (band map)'],
    ['`/SSID`', 'Wi-Fi network name and password'],
  ]),
  gap(),
  h2('6.4 From the PC app'),
  p('Download the app from the Releases page of the project on GitHub (`github.com/ldocull/WR9R_V2_Antenna_Switch/releases`): `wr9r-switch-windows-x64.exe` for Windows or `wr9r-switch-linux-x64` for Linux. It needs no installer; on Linux make it executable first (`chmod +x`).'),
  p('**Finding the switch.** Type the switch\'s name or address in the **Switch** box and press **Connect**, or leave it empty and press **Find**. The app tries the last switch it used, asks the network which switches are there, then tries the switch\'s mDNS name and the setup address. If it finds more than one switch, pick one from the **Found…** list. The top bar shows the switch you are connected to, in green.'),
  p('**Switch tab.** One large button per output, with the bands each one covers. The selected output is green; click another to select it. Below the buttons:'),
  bullet('**Act as the radio, go to band** buttons select whatever output a band maps to, just as the radio would. Use them to try out the band map without a radio.'),
  bullet('**Last change by** shows what made the last change: Panel (front buttons), Web, K3, Yaesu or Tcp (the PC app or another program).'),
  bullet('**Radio band** shows the last band the radio reported.'),
  img('app-switch.png', 4.6), caption('Figure 5. PC app, Switch tab.'),
  p('**Names and bands tab**: see section 5. **Network tab**: see section 4. **Log tab**: a record of what the app has done, useful when something does not work.'),
  img('app-log.png', 4.6), caption('Figure 6. PC app, Log tab.'),
  p('The app keeps its settings in `%APPDATA%\\WR9R-Switch\\settings.json` on Windows and `~/.config/WR9R-Switch` on Linux.'),
  h2('6.5 From other programs'),
  p('Logging, contest and station-control programs can drive the switch over TCP port 3628. Each command or report is one line in the same `group::kind::name::value` form the Elecraft KAT500 remote server uses, so a program written for one fits the other. For example:'),
  ...code([
    'switch::dropdown::Antenna::2      select output 2',
    'switch::meter::Band::20m          select the output 20 m is mapped to',
    'switch::meter::Frequency::14074   the same, from a frequency in kHz',
    'server::status                    report the full state',
  ]),
  p('The switch reports every change to all connected programs (up to 4 at once). The full reference, with the configuration commands and network discovery, is `Firmware/AntennaSwitchV2/PROTOCOL.md` in the project repository.'),
  pb());

// ---------------------------------------------------------------- 7 troubleshooting
add(h1('7. Troubleshooting'),
  table([3200, 6160], [
    ['Problem', 'What to try'],
    ['The PC app does not find the switch', 'Check the PC and the switch are on the same network. Type the switch\'s address (from your router) and press Connect. If the switch is in setup mode, a `WR9R-Setup-…` Wi-Fi network is visible: see section 4'],
    ['A `WR9R-Setup-…` network appears after it worked before', 'The switch could not join its saved network within about 6 seconds (wrong password, router changed, or weak signal). Give it the network again (section 4). Move it closer to the access point if the signal is weak'],
    ['Band changes do not switch antennas', 'Check the band map (section 5) has the band in one list. K3: check the ACC cable goes to From K3/K3S and the K3 sends band data (CONFIG:KIO3). Yaesu: check the left LED is lit with the radio on'],
    ['All outputs go off on some bands', 'That band is in no list. Add it to an output\'s list'],
    ['The wrong antenna is chosen on a band', 'The band is in more than one list, so the lower-numbered output wins. Use the PC app\'s band map, which prevents this'],
    ['The K3 turns on whenever the switch powers up', 'This is the automatic power-on (section 3.3). Hold button 5 while powering up to skip it'],
    ['A relay does not pull in', 'Check its wiring between the output terminal and terminal 6, and that its coil draws no more than about 200 mA'],
    ['The web page will not accept the Wi-Fi details', 'The network name must be 5–23 characters and the password at least 8. Use the PC app for an open network'],
  ]),
  pb());

// ---------------------------------------------------------------- appendix
add(h1('Appendix A. Connector pinouts'),
  h2('To Relay Box (6-position terminal block)'),
  table([1800, 7560], [
    ['Terminal', 'Signal'],
    ['1', 'Output 1 (supply voltage when selected)'],
    ['2', 'Output 2'],
    ['3', 'Output 3'],
    ['4', 'Output 4'],
    ['5', 'Output 5'],
    ['6', 'Ground (relay coil return)'],
  ]),
  gap(),
  h2('YAESU RIG (8-pin mini-DIN)'),
  table([1800, 3000, 4560], [
    ['Pin', 'Signal', 'Used by the switch'],
    ['1', '+13.8 V from the radio', 'Yes: senses that the radio is on (left LED)'],
    ['2', 'TX GND', 'No'],
    ['3', 'Ground', 'Yes'],
    ['4', 'BAND A', 'Yes: band data bit 0'],
    ['5', 'BAND B', 'Yes: band data bit 1'],
    ['6', 'BAND C', 'Yes: band data bit 2'],
    ['7', 'BAND D', 'Yes: band data bit 3'],
    ['8', 'TX INH', 'No'],
  ]),
  gap(),
  new Paragraph({ heading: HeadingLevel.HEADING_2, pageBreakBefore: true, children: [new TextRun('From K3/K3S and To KPA/KAT (HD-15)')] }),
  p('Both connectors are wired pin for pin. The switch reads or drives only the pins marked below; all 15 pins pass through.'),
  table([1200, 3200, 4960], [
    ['Pin', 'K3 ACC signal', 'Used by the switch'],
    ['3', 'BAND1', 'Yes: band data bit 1'],
    ['5, 12', 'Ground', 'Yes'],
    ['7', 'K3 ON / TX INH', 'Sensed (not used by firmware 2.1)'],
    ['8', 'POWER ON', 'Yes: pulsed at power-up to turn the K3 on'],
    ['9', 'BAND2', 'Yes: band data bit 2'],
    ['13', 'BAND0', 'Yes: band data bit 0'],
    ['14', 'BAND3', 'Yes: band data bit 3'],
    ['1, 2, 4, 6, 10, 11, 15', 'FSK IN, AUXBUS, PTT IN, DIGOUT0, KEY OUT, DIGOUT1, EXT ALC', 'No, passed through only'],
  ]),
  pb(),
  h1('Appendix B. Band data codes'),
  p('The radio sends its band as a 4-bit code. The switch turns the code into a band, then looks the band up in the band map.'),
  table([2000, 3680, 3680], [
    ['Code', 'K3/K3S band', 'Yaesu band'],
    ['0', '60 m', 'none: all outputs off'],
    ['1', '160 m', '160 m'],
    ['2', '80 m', '80 m'],
    ['3', '40 m', '40 m and 60 m'],
    ['4', '30 m', '30 m'],
    ['5', '20 m', '20 m'],
    ['6', '17 m', '17 m'],
    ['7', '15 m', '15 m'],
    ['8', '12 m', '12 m'],
    ['9', '10 m', '10 m'],
    ['10', '6 m', '6 m'],
  ]),
  gap(),
  h1('Appendix C. Updating the firmware'),
  p('The firmware is in `Firmware/AntennaSwitchV2` in the project repository and builds with PlatformIO (the VS Code extension is easiest).'),
  ...steps([
    'Connect the ESP32 board inside the switch to the PC with a USB cable.',
    'Open `Firmware/AntennaSwitchV2` in PlatformIO and set `upload_port` and `monitor_port` in `platformio.ini` to the board\'s serial port (for example COM15).',
    'Press **Build**, then **Upload**.',
    'Open the serial monitor at 115200 baud to see the switch start, join the network and report its address.',
  ]),
  p('The names, band map, Wi-Fi settings and switch name are kept through a firmware update.'),
);

const numbering = { config: [
  { reference: 'bul', levels: [{ level: 0, format: LevelFormat.BULLET, text: '•', alignment: AlignmentType.LEFT,
      style: { paragraph: { indent: { left: 540, hanging: 270 } } } }] },
  ...Array.from({ length: 12 }, (_, i) => ({ reference: 'num' + i, levels: [{ level: 0, format: LevelFormat.DECIMAL, text: '%1.',
      alignment: AlignmentType.LEFT, style: { paragraph: { indent: { left: 540, hanging: 320 } } } }] })),
] };

const page = { size: { width: 12240, height: 15840 }, margin: { top: 1440, bottom: 1440, left: 1440, right: 1440 } };
const doc = new Document({
  creator: "WR9R", title: "WR9R V2 Antenna Switch Operator's Manual",
  features: { updateFields: true },
  styles: {
    default: { document: { run: { font: FONT, size: 21 } } },
    paragraphStyles: [
      { id: 'Heading1', name: 'Heading 1', basedOn: 'Normal', next: 'Normal', quickFormat: true,
        run: { font: FONT, size: 32, bold: true, color: '1F3864' }, paragraph: { spacing: { before: 240, after: 160 }, keepNext: true, outlineLevel: 0 } },
      { id: 'Heading2', name: 'Heading 2', basedOn: 'Normal', next: 'Normal', quickFormat: true,
        run: { font: FONT, size: 25, bold: true, color: '2E75B6' }, paragraph: { spacing: { before: 240, after: 100 }, keepNext: true, outlineLevel: 1 } },
    ],
  },
  numbering,
  sections: [
    { properties: { page }, children: title },
    { properties: { page },
      headers: { default: new Header({ children: [new Paragraph({ alignment: AlignmentType.RIGHT,
        children: [new TextRun({ text: "WR9R V2 Antenna Switch · Operator's Manual", size: 16, color: '777777' })] })] }) },
      footers: { default: new Footer({ children: [new Paragraph({ alignment: AlignmentType.CENTER,
        children: [new TextRun({ children: ['Page ', PageNumber.CURRENT], size: 16, color: '777777' })] })] }) },
      children: body },
  ],
});
Packer.toBuffer(doc).then(b => fs.writeFileSync(OUT, b));

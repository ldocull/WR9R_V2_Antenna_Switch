# WR9R Antenna Switch V2: network control protocol

Firmware 2.1 adds a TCP control channel and network discovery to the switch. The web pages work
as before. This document is the reference for PC programs (the WR9R switch app, K3_P3 Control)
that find and drive the switch.

| What | Where |
|---|---|
| Control channel | TCP port **3628** |
| Discovery | UDP port **3628** (broadcast or unicast probe) |
| mDNS | `<host>.local`, services `_wr9r-antsw._tcp` (port 3628) and `_http._tcp` (port 80) |
| Web pages | HTTP port 80: `/`, `/ONE` … `/FIVE`, `/NAMES`, `/FREQS`, `/SSID` (unchanged) |

## Line format

The channel uses the same form as the KAT500 remote server and WR9R's
[KAT500_Server](https://github.com/ldocull/KAT500_Server) (TCP 4628), so a client written for
one fits the other:

```
group::kind::name::value\n
```

- One command or report per line, ended by `\n` (a `\r` before it is ignored).
- Text is split on the first three `::`. The value is everything after the third `::`, so it may
  itself contain `::`. Values cannot contain a newline.
- Group, kind and name are matched without regard to case. `kind` (`dropdown`, `button`,
  `meter`) is ignored on commands to `switch::`, as on the KAT500 server, so
  `switch::button::Antenna::2` and `switch::dropdown::Antenna::2` are the same.
- Lines longer than 300 characters are cut off.
- Up to 4 clients may be connected at once. A fifth receives `server::error::busy` and is closed.
- There is no password, the same as the web pages. `server::login::<user>::<password>` is accepted
  and answered with `server::login::OK`, so KAT500 clients that log in first work unchanged.

## On connect

The switch sends a greeting, then the full state:

```
server::hello::WR9R Antenna Switch V2::2.1::<switch name>
switch::dropdown::Antenna::2
switch::meter::AntennaName::Beam
switch::meter::Source::Web
switch::meter::Band::20m             (only once a band is known)
switch::meter::Frequency::14074      (only once a TCP client has sent one)
server::link::Station                (or AccessPoint in setup mode)
```

## State reports (switch → client)

Sent to every client whenever a value changes (checked every 50 ms), and in full on
`server::status`.

| Line | Meaning |
|---|---|
| `switch::dropdown::Antenna::<0-5>` | Output now on. `0` means all outputs are off |
| `switch::meter::AntennaName::<text>` | Name of that output (empty when 0) |
| `switch::meter::Source::<who>` | What made the last change: `Panel` (front buttons), `Web`, `K3` (K3 band BCD), `Yaesu` (Yaesu band BCD), `Tcp`, or `None` |
| `switch::meter::Band::<band>` | Last band seen from the K3/Yaesu inputs or a TCP client: `160m 80m 60m 40m 30m 20m 17m 15m 12m 10m 6m`, or `<n>MHz` for any other value |
| `switch::meter::Frequency::<kHz>` | Last frequency a TCP client sent |
| `server::link::Station` / `server::link::AccessPoint` | Joined to the Wi-Fi network, or running its own setup access point |

## Commands (client → switch)

### Switching

| Command | Effect |
|---|---|
| `switch::dropdown::Antenna::<n>` | Select output `n`: `1`–`5` or `One`–`Five`. `0` or `None` turns all outputs off. Marked as a manual selection (front OVERRIDE LED on), like the web buttons |
| `switch::meter::Band::<band>` | Select the output whose band list holds this band (`40m`, `20m`, …). Marked as following the radio (OVERRIDE LED off), like the K3/Yaesu inputs |
| `switch::meter::Frequency::<kHz>` | The same, from a frequency in kHz (1000–60000). `7074` is 7 MHz, so it looks up `7` in the band lists |

If no output's band list holds the band, the switch stays where it is and answers
`server::error::Band::no output is set for <n> MHz`. (The K3/Yaesu wired inputs still turn all
outputs off in that case, as before.)

A switching command gets no reply of its own; the state report that follows confirms it.

### Server

| Command | Reply |
|---|---|
| `server::status` | The full state, as on connect |
| `server::info` | `server::info::Model::WR9R Antenna Switch V2`, `…::Firmware::2.1`, `…::Name::<switch name>`, `…::Host::<host name>`, `…::IP::<address>`, `…::MAC::<AA:BB:CC:DD:EE:FF>`, `…::Outputs::5` |
| `server::ping` | `server::pong` |
| `server::login::<user>::<password>` | `server::login::OK` (no password is checked) |
| `server::restart::1` | `server::restart::1` to every client, then the switch restarts |

### Configuration

The same settings as the `/NAMES`, `/FREQS` and `/SSID` pages, plus the switch name. Each change
is saved to EEPROM at once and echoed to **every** client, so several open apps stay in step.

| Command | Reply / effect |
|---|---|
| `config::get` | `config::name::<1-5>::<text>` ×5, `config::bands::<1-5>::<list>` ×5, `config::device::Name::<text>`, `config::wifi::SSID::<ssid>`, then `config::end`. The Wi-Fi password is never sent |
| `config::name::<1-5>::<text>` | Set a button name (up to 63 characters) |
| `config::bands::<1-5>::<list>` | Set the bands that select this output: whole MHz values separated by commas, e.g. `14,21,28`. Empty clears the list. Takes effect at once |
| `config::device::Name::<text>` | Set the switch name (up to 31 characters), used for discovery. The mDNS/DHCP host name follows it after the next restart |
| `config::wifi::SSID::<ssid>` | Stage the network name (1–23 characters: the EEPROM slot is 24 bytes, so longer names are refused here and on the `/SSID` page). Answer: the same line |
| `config::wifi::Password::<pw>` | Stage the password: empty for an open network, else 8–63 characters. Answer: `config::wifi::Password::OK` |
| `config::wifi::Apply::1` | Save the staged SSID and password, answer `config::wifi::Apply::OK` and `server::restart::1`, then restart and join that network |

Band list values are whole MHz, the same as the `/FREQS` page: `1` = 160m, `3` = 80m, `5` = 60m,
`7` = 40m, `10` = 30m, `14` = 20m, `18` = 17m, `21` = 15m, `24` = 12m, `28` (and `29`) = 10m,
`50` = 6m. The switch stores each list with the `;` that the `/FREQS` page uses, and leaves it
out when it reports the list.

### Errors

Anything the switch cannot act on is answered with `server::error::<what>`, for example
`server::error::unknown`, `server::error::Antenna`, `server::error::bands`,
`server::error::wifi::Password`.

## Discovery

### UDP probe

Send a datagram to UDP port 3628, to the broadcast address (`255.255.255.255` or the subnet's) or to
one address:

```
WR9R?               every switch answers
WR9R? <name>        only the switch with this name (or host name) answers, case ignored
```

Each switch answers the sender's address and port with one line:

```
wr9r::antsw::<ip>::<tcp port>::<mac>::<firmware>::<name>
```

e.g. `wr9r::antsw::192.168.1.201::3628::24:6F:28:AA:BB:CC::2.1::Shack Switch`. The name is last,
so it may hold any characters. Wait about a second for answers from every switch.

### mDNS

The switch registers `<host>.local`, where the host name is the switch name in lower case with
anything other than letters and digits turned into `-` (`Shack Switch` → `shack-switch.local`).
It also uses that host name for DHCP, so many home routers resolve the bare name too.

Services: `_wr9r-antsw._tcp` on port 3628, with TXT records `name`, `fw` and `model`; and
`_http._tcp` on port 80.

## First-time network setup

1. A new switch (or one that cannot join its saved network within about 6 seconds) starts its own
   access point named **`WR9R-Setup-XXXX`**, password **`12345678`**, where `XXXX` is the end of
   its MAC address. The name no longer changes on every start, as the old `WR9Ras###` name did.
2. Join that network from the PC. The switch is at **192.168.4.1**, and answers discovery and
   the control channel there as well.
3. Send `config::device::Name::…` (optional), then `config::wifi::SSID::…`,
   `config::wifi::Password::…` and `config::wifi::Apply::1`. The `/SSID` web page still works too.
4. The switch restarts and joins the network. Rejoin the PC to that network and find the switch
   with a `WR9R?` probe or by name.

The default switch name is `WR9R-Switch-XXXX`, with the same `XXXX` as the setup access point.

## Example session

```
→ (connect to 192.168.1.201:3628)
← server::hello::WR9R Antenna Switch V2::2.1::WR9R-Switch-BBCC
← switch::dropdown::Antenna::1
← switch::meter::AntennaName::Vertical
← switch::meter::Source::Panel
← server::link::Station
→ switch::meter::Band::20m
← switch::dropdown::Antenna::2
← switch::meter::AntennaName::Beam
← switch::meter::Source::Tcp
← switch::meter::Band::20m
→ config::bands::3::3,5,7,18,24,50
← config::bands::3::3,5,7,18,24,50
```

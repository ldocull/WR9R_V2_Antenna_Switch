/*
    WR9R Antenna Switch V2 -- TCP control channel and network discovery.

    The protocol is written up in Firmware/AntennaSwitchV2/PROTOCOL.md; keep the two in step.

    TCP 3628:  newline-terminated "group::kind::name::value" lines, the same form as the
               KAT500 remote server, so K3_P3 Control can reuse its KAT500 client code.
    UDP 3628:  a "WR9R?" probe (broadcast or unicast) is answered with one line naming
               the switch, its address and TCP port.
    mDNS:      <hostName>.local, services _http._tcp (80) and _wr9r-antsw._tcp (3628).

    Dec 2026
*/

#include "AS_Wifi.h"
#include "TcpControl.h"
#include <WiFiUdp.h>

#define MAX_CLIENTS   4
#define MAX_LINE      300
#define STATE_KEYS    6

char deviceName[DEVICE_NAME_LEN];
char hostName[DEVICE_NAME_LEN];
ChangeSource lastSource = SRC_NONE;
int lastBandMHz = -1;
long lastFreqKHz = -1;

static WiFiServer ctrlServer(CTRL_TCP_PORT);
static WiFiUDP discoveryUdp;
static WiFiClient clients[MAX_CLIENTS];
static String inBuf[MAX_CLIENTS];
static String sentState[STATE_KEYS];       // last value of each state line sent to clients
static String stagedSsid, stagedPass;      // config::wifi::SSID / Password, until Apply
static bool stagedSsidSet = false;
static unsigned long restartAt = 0;        // millis() at which to restart, 0 = none
static unsigned long lastStateCheck = 0;

// ---------------------------------------------------------------------------------------
// Names
// ---------------------------------------------------------------------------------------

static uint8_t macByte(int i)
{
  return (uint8_t)((ESP.getEfuseMac() >> (8 * i)) & 0xFF);
}

String macString()
{
  char s[20];
  sprintf(s, "%02X:%02X:%02X:%02X:%02X:%02X",
          macByte(0), macByte(1), macByte(2), macByte(3), macByte(4), macByte(5));
  return String(s);
}

void defaultDeviceName(char *out)
{
  sprintf(out, "WR9R-Switch-%02X%02X", macByte(4), macByte(5));
}

// Lower case letters, digits and '-' only (RFC 952), for mDNS and the DHCP host name.
void makeHostName(const char *name, char *out)
{
  int n = 0;
  bool dash = false;
  for (const char *p = name; *p && n < DEVICE_NAME_LEN - 1; p++)
  {
    char c = *p;
    if (isalnum((unsigned char)c))
    {
      out[n++] = tolower((unsigned char)c);
      dash = false;
    }
    else if (n > 0 && !dash)
    {
      out[n++] = '-';
      dash = true;
    }
  }
  while (n > 0 && out[n - 1] == '-') n--;
  out[n] = 0;
  if (n == 0)
    sprintf(out, "wr9r-switch-%02x%02x", macByte(4), macByte(5));
}

static const char *sourceName(ChangeSource s)
{
  switch (s)
  {
    case SRC_PANEL: return "Panel";
    case SRC_WEB:   return "Web";
    case SRC_K3:    return "K3";
    case SRC_YAESU: return "Yaesu";
    case SRC_TCP:   return "Tcp";
    default:        return "None";
  }
}

// ---------------------------------------------------------------------------------------
// Bands: the band map holds whole MHz values (1 = 160m, 3 = 80m, 5 = 60m ... 50 = 6m)
// ---------------------------------------------------------------------------------------

struct BandName { const char *name; int mhz; };
static const BandName bandNames[] = {
  {"160m", 1}, {"80m", 3}, {"60m", 5}, {"40m", 7}, {"30m", 10}, {"20m", 14},
  {"17m", 18}, {"15m", 21}, {"12m", 24}, {"10m", 28}, {"6m", 50},
};

static int bandMHz(const String &v)
{
  for (const BandName &b : bandNames)
    if (v.equalsIgnoreCase(b.name)) return b.mhz;
  return -1;
}

static String bandText(int mhz)
{
  if (mhz == 29) mhz = 28;                       // 10m runs 28-29.7 MHz
  if (mhz >= 50 && mhz <= 54) mhz = 50;
  for (const BandName &b : bandNames)
    if (b.mhz == mhz) return b.name;
  return String(mhz) + "MHz";
}

// ---------------------------------------------------------------------------------------
// Output to clients
// ---------------------------------------------------------------------------------------

static void sendLine(int i, const String &line)
{
  if (clients[i] && clients[i].connected())
  {
    clients[i].print(line);
    clients[i].print('\n');
  }
}

static void broadcastLine(const String &line)
{
  for (int i = 0; i < MAX_CLIENTS; i++) sendLine(i, line);
}

// The pushed state, one line per key. Order matters: index = key for change detection.
static void stateLines(String out[STATE_KEYS])
{
  int a = currentAntenna();
  out[0] = "switch::dropdown::Antenna::" + String(a);
  out[1] = "switch::meter::AntennaName::" + String(a >= 1 && a <= 5 ? antName[a - 1] : "");
  out[2] = "switch::meter::Source::" + String(sourceName(lastSource));
  out[3] = lastBandMHz >= 0 ? "switch::meter::Band::" + bandText(lastBandMHz) : "";
  out[4] = lastFreqKHz > 0 ? "switch::meter::Frequency::" + String(lastFreqKHz) : "";
  out[5] = "server::link::" + String(WiFi.getMode() == WIFI_AP ? "AccessPoint" : "Station");
}

static void sendState(int i)
{
  String s[STATE_KEYS];
  stateLines(s);
  for (int k = 0; k < STATE_KEYS; k++)
    if (s[k].length()) sendLine(i, s[k]);
}

static void sendInfo(int i)
{
  String ip = WiFi.getMode() == WIFI_AP ? WiFi.softAPIP().toString() : WiFi.localIP().toString();
  sendLine(i, "server::info::Model::WR9R Antenna Switch V2");
  sendLine(i, "server::info::Firmware::" FW_VERSION);
  sendLine(i, "server::info::Name::" + String(deviceName));
  sendLine(i, "server::info::Host::" + String(hostName));
  sendLine(i, "server::info::IP::" + ip);
  sendLine(i, "server::info::MAC::" + macString());
  sendLine(i, "server::info::Outputs::5");
}

static void sendConfig(int i)
{
  for (int n = 0; n < 5; n++)
    sendLine(i, "config::name::" + String(n + 1) + "::" + antName[n]);
  for (int n = 0; n < 5; n++)
  {
    String f = antFreq[n];
    f.trim();
    if (f.endsWith(";")) f.remove(f.length() - 1);
    sendLine(i, "config::bands::" + String(n + 1) + "::" + f);
  }
  sendLine(i, "config::device::Name::" + String(deviceName));
  sendLine(i, "config::wifi::SSID::" + String(ssid));
  sendLine(i, "config::end");
}

static void sendError(int i, const String &what)
{
  sendLine(i, "server::error::" + what);
}

// Push only the state lines that changed since the last push.
static void pushChanges()
{
  String s[STATE_KEYS];
  stateLines(s);
  for (int k = 0; k < STATE_KEYS; k++)
  {
    if (s[k] != sentState[k])
    {
      if (s[k].length()) broadcastLine(s[k]);
      sentState[k] = s[k];
    }
  }
}

// ---------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------

// "One".."Five" (KAT500 style), "1".."5", "0"/"None" = all outputs off. -1 if not valid.
static int antennaNumber(const String &v)
{
  static const char *words[] = {"None", "One", "Two", "Three", "Four", "Five"};
  for (int n = 0; n <= 5; n++)
    if (v.equalsIgnoreCase(words[n])) return n;
  if (v.length() == 1 && v[0] >= '0' && v[0] <= '5') return v[0] - '0';
  return -1;
}

// Follow a band: select the output whose band list holds this MHz value.
static void followBand(int i, int mhz)
{
  lastBandMHz = mhz;
  int out = find_band_for_frequency(mhz) + 1;    // 0 when no output has the band
  if (out == 0)
  {
    sendError(i, "Band::no output is set for " + String(mhz) + " MHz");
    return;
  }
  selectAntenna(out, SRC_TCP);
  digitalWrite(OVERRIDE, HIGH);                  // LED off: following the radio, as for BCD
}

// Split "a::b::c::rest" into at most 4 parts; the last part keeps any further "::".
static int splitLine(const String &line, String parts[4])
{
  int n = 0, start = 0;
  while (n < 3)
  {
    int p = line.indexOf("::", start);
    if (p < 0) break;
    parts[n++] = line.substring(start, p);
    start = p + 2;
  }
  parts[n++] = line.substring(start);
  return n;
}

static bool validText(const String &v, int maxLen)
{
  return v.length() <= (unsigned)maxLen && v.indexOf('\n') < 0 && v.indexOf('\r') < 0;
}

static void handleConfig(int i, String p[4], int n)
{
  String kind = p[1];
  if (kind.equalsIgnoreCase("get")) { sendConfig(i); return; }
  if (n < 4) { sendError(i, "syntax"); return; }

  String key = p[2], val = p[3];
  val.trim();

  if (kind.equalsIgnoreCase("name"))
  {
    int out = key.toInt();
    if (out < 1 || out > 5 || !validText(val, 63)) { sendError(i, "name"); return; }
    strcpy(antennaName[out - 1], val.c_str());
    antName[out - 1] = val;
    saveSettings();
    broadcastLine("config::name::" + String(out) + "::" + val);
    sentState[1] = "";                           // the active name may have changed
    return;
  }

  if (kind.equalsIgnoreCase("bands"))
  {
    int out = key.toInt();
    // digits, commas and spaces only; stored with the ';' the band map parser expects
    bool ok = out >= 1 && out <= 5 && val.length() <= 60;
    for (unsigned k = 0; ok && k < val.length(); k++)
      ok = isdigit((unsigned char)val[k]) || val[k] == ',' || val[k] == ' ';
    if (!ok) { sendError(i, "bands"); return; }
    val.replace(" ", "");
    String stored = val + ";";
    strcpy(antennaFreq[out - 1], stored.c_str());
    antFreq[out - 1] = stored;
    saveSettings();
    setupBandPlan();
    broadcastLine("config::bands::" + String(out) + "::" + val);
    return;
  }

  if (kind.equalsIgnoreCase("device") && key.equalsIgnoreCase("Name"))
  {
    if (val.length() == 0 || !validText(val, DEVICE_NAME_LEN - 1)) { sendError(i, "device"); return; }
    strcpy(deviceName, val.c_str());
    saveSettings();
    broadcastLine("config::device::Name::" + val);
    return;                                      // host name follows at the next restart
  }

  if (kind.equalsIgnoreCase("wifi"))
  {
    if (key.equalsIgnoreCase("SSID"))
    {
      // the EEPROM SSID slot (SSID_ADDRESS..PSWD_ADDRESS) holds 23 characters + 0
      if (val.length() == 0 || val.length() > SSID_MAX_CHARS) { sendError(i, "wifi::SSID"); return; }
      stagedSsid = val;
      stagedSsidSet = true;
      sendLine(i, "config::wifi::SSID::" + val);
      return;
    }
    if (key.equalsIgnoreCase("Password"))
    {
      // WPA2 needs 8-63 characters; empty means an open network
      if (val.length() > 63 || (val.length() > 0 && val.length() < 8))
      { sendError(i, "wifi::Password"); return; }
      stagedPass = val;
      sendLine(i, "config::wifi::Password::OK");
      return;
    }
    if (key.equalsIgnoreCase("Apply"))
    {
      if (!stagedSsidSet) { sendError(i, "wifi::Apply::no SSID set"); return; }
      strcpy(ssid, stagedSsid.c_str());
      strcpy(password, stagedPass.c_str());
      saveSettings();
      broadcastLine("config::wifi::Apply::OK");
      broadcastLine("server::restart::1");
      restartAt = millis() + 750;                // let the replies go out first
      return;
    }
  }

  sendError(i, "unknown");
}

static void handleLine(int i, String line)
{
  line.trim();
  if (line.length() == 0) return;

  String p[4];
  int n = splitLine(line, p);
  String group = p[0];

  if (group.equalsIgnoreCase("server"))
  {
    String kind = p[1];
    if (kind.equalsIgnoreCase("login")) { sendLine(i, "server::login::OK"); return; }   // no auth, as on the web pages
    if (kind.equalsIgnoreCase("status")) { sendState(i); return; }
    if (kind.equalsIgnoreCase("info")) { sendInfo(i); return; }
    if (kind.equalsIgnoreCase("ping")) { sendLine(i, "server::pong"); return; }
    if (kind.equalsIgnoreCase("restart") && n >= 3 && p[2] == "1")
    {
      broadcastLine("server::restart::1");
      restartAt = millis() + 750;
      return;
    }
    sendError(i, "unknown");
    return;
  }

  if (group.equalsIgnoreCase("switch") && n == 4)
  {
    String name = p[2], val = p[3];
    val.trim();
    if (name.equalsIgnoreCase("Antenna"))
    {
      int a = antennaNumber(val);
      if (a < 0) { sendError(i, "Antenna"); return; }
      selectAntenna(a, SRC_TCP);
      digitalWrite(OVERRIDE, LOW);               // LED on: manual selection, as for the web buttons
      return;
    }
    if (name.equalsIgnoreCase("Band"))
    {
      int mhz = bandMHz(val);
      if (mhz < 0) { sendError(i, "Band"); return; }
      lastFreqKHz = -1;
      followBand(i, mhz);
      return;
    }
    if (name.equalsIgnoreCase("Frequency") || name.equalsIgnoreCase("Freq"))
    {
      long khz = val.toInt();
      if (khz < 1000 || khz > 60000) { sendError(i, "Frequency"); return; }
      lastFreqKHz = khz;
      followBand(i, (int)(khz / 1000));
      return;
    }
    sendError(i, "unknown");
    return;
  }

  if (group.equalsIgnoreCase("config")) { handleConfig(i, p, n); return; }

  sendError(i, "unknown");
}

// ---------------------------------------------------------------------------------------
// Discovery: probe "WR9R?" (optionally "WR9R? <name>") -> one line back to the sender:
//   wr9r::antsw::<ip>::<tcp port>::<mac>::<firmware>::<name>
// ---------------------------------------------------------------------------------------

static void discoveryLoop()
{
  int len = discoveryUdp.parsePacket();
  if (len <= 0) return;

  char buf[80];
  int n = discoveryUdp.read(buf, sizeof(buf) - 1);
  if (n < 0) n = 0;
  buf[n] = 0;
  String probe(buf);
  probe.trim();
  if (!probe.startsWith("WR9R?")) return;

  String want = probe.substring(5);
  want.trim();
  if (want.length() && !want.equalsIgnoreCase(deviceName) && !want.equalsIgnoreCase(hostName))
    return;                                      // asked for a different switch

  String ip = WiFi.getMode() == WIFI_AP ? WiFi.softAPIP().toString() : WiFi.localIP().toString();
  String reply = "wr9r::antsw::" + ip + "::" + String(CTRL_TCP_PORT) + "::" + macString() +
                 "::" FW_VERSION "::" + String(deviceName) + "\n";
  discoveryUdp.beginPacket(discoveryUdp.remoteIP(), discoveryUdp.remotePort());
  discoveryUdp.print(reply);
  discoveryUdp.endPacket();
}

// ---------------------------------------------------------------------------------------

void controlBegin()
{
  ctrlServer.begin();
  ctrlServer.setNoDelay(true);
  discoveryUdp.begin(DISCOVERY_PORT);

  MDNS.addService("http", "tcp", 80);
  MDNS.addService("wr9r-antsw", "tcp", CTRL_TCP_PORT);
  MDNS.addServiceTxt("wr9r-antsw", "tcp", "name", (const char *)deviceName);
  MDNS.addServiceTxt("wr9r-antsw", "tcp", "fw", FW_VERSION);
  MDNS.addServiceTxt("wr9r-antsw", "tcp", "model", "WR9R Antenna Switch V2");

  DEBUG_PORT.printf("Control channel on TCP %d, discovery on UDP %d, name \"%s\", host %s.local\n",
                    CTRL_TCP_PORT, DISCOVERY_PORT, deviceName, hostName);
}

void controlLoop()
{
  // new clients
  if (ctrlServer.hasClient())
  {
    WiFiClient c = ctrlServer.available();
    int slot = -1;
    for (int i = 0; i < MAX_CLIENTS; i++)
      if (!clients[i] || !clients[i].connected()) { slot = i; break; }
    if (slot < 0)
    {
      c.print("server::error::busy\n");
      c.stop();
    }
    else
    {
      clients[slot].stop();
      clients[slot] = c;
      clients[slot].setNoDelay(true);
      inBuf[slot] = "";
      sendLine(slot, "server::hello::WR9R Antenna Switch V2::" FW_VERSION "::" + String(deviceName));
      sendState(slot);
    }
  }

  // input from clients
  for (int i = 0; i < MAX_CLIENTS; i++)
  {
    if (!clients[i]) continue;
    if (!clients[i].connected()) { clients[i].stop(); inBuf[i] = ""; continue; }
    while (clients[i].available())
    {
      char c = clients[i].read();
      if (c == '\n')
      {
        String line = inBuf[i];
        inBuf[i] = "";
        handleLine(i, line);
      }
      else if (inBuf[i].length() < MAX_LINE)
        inBuf[i] += c;
    }
  }

  discoveryLoop();

  if (millis() - lastStateCheck >= 50)
  {
    lastStateCheck = millis();
    pushChanges();
  }

  if (restartAt && (long)(millis() - restartAt) >= 0)
  {
    for (int i = 0; i < MAX_CLIENTS; i++) clients[i].stop();
    ESP.restart();
  }
}

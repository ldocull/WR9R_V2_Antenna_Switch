/*
    WR9R Antenna Switch V2 -- TCP control channel and network discovery.

    A line protocol in the same "group::kind::name::value" form as the KAT500
    remote server (and WR9R's KAT500_Server), on TCP port 3628, plus a UDP
    discovery responder on UDP port 3628. See Firmware/AntennaSwitchV2/PROTOCOL.md.

    Dec 2026
*/

#ifndef TCPCONTROL_H_
#define TCPCONTROL_H_

#include <Arduino.h>

#define FW_VERSION       "2.1"
#define CTRL_TCP_PORT    3628     // control channel (KAT500 Server uses 4628)
#define DISCOVERY_PORT   3628     // UDP discovery probe/answer
#define DEVICE_NAME_LEN  32       // including the terminating 0
#define SSID_MAX_CHARS     23       // EEPROM SSID slot is 24 bytes (see AS_Wifi.cpp)

// Who made the last antenna change (reported as switch::meter::Source::<name>)
enum ChangeSource { SRC_NONE = 0, SRC_PANEL, SRC_WEB, SRC_K3, SRC_YAESU, SRC_TCP };

extern char deviceName[DEVICE_NAME_LEN];   // user-settable switch name (EEPROM)
extern char hostName[DEVICE_NAME_LEN];     // DNS-safe form of deviceName (mDNS / DHCP)
extern ChangeSource lastSource;
extern int lastBandMHz;                    // last band seen (K3/Yaesu BCD or TCP), -1 = none
extern long lastFreqKHz;                   // last frequency from a TCP client, -1 = none

void defaultDeviceName(char *out);         // "WR9R-Switch-XXXX" (last MAC bytes)
void makeHostName(const char *name, char *out);
String macString();

void controlBegin();                       // start TCP server, UDP discovery, mDNS services
void controlLoop();                        // call from loop(): clients, discovery, state pushes

#endif

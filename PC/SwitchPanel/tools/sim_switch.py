#!/usr/bin/env python3
# Simulated WR9R V2 switch: web pages (as AS_Wifi.cpp builds them), TCP 3628
# control channel and UDP 3628 discovery (as PROTOCOL.md describes).
import socket, threading, socketserver, http.server, urllib.parse, sys
S = {"sel": 1, "names": ["Vertical","Beam","Dipole","ANT-4","Dummy"], "bands": ["10","14,21,28","3,5,7,18,24,50","","1"],
     "name": "Shack Switch", "source": "None", "band": None, "ssid": "HomeNet"}
clients = []; lock = threading.Lock()
PAGES = ["ONE","TWO","THREE","FOUR","FIVE"]
def mhz_to_band(m):
    return {1:"160m",3:"80m",5:"60m",7:"40m",10:"30m",14:"20m",18:"17m",21:"15m",24:"12m",28:"10m",29:"10m",50:"6m"}.get(m, f"{m}MHz")
def state_lines():
    l = [f"switch::dropdown::Antenna::{S['sel']}", f"switch::meter::AntennaName::{S['names'][S['sel']-1] if S['sel'] else ''}", f"switch::meter::Source::{S['source']}"]
    if S["band"]: l.append(f"switch::meter::Band::{S['band']}")
    l.append("server::link::Station"); return l
def broadcast(lines):
    with lock:
        for c in list(clients):
            try: c.sendall("".join(x+"\n" for x in lines).encode())
            except OSError: pass
def select(n, src):
    S["sel"], S["source"] = n, src; broadcast(state_lines())
class Tcp(socketserver.StreamRequestHandler):
    def handle(self):
        with lock: clients.append(self.request)
        self.wfile.write(("server::hello::WR9R Antenna Switch V2::2.1::"+S["name"]+"\n").encode())
        self.wfile.write("".join(x+"\n" for x in state_lines()).encode())
        try:
            for raw in self.rfile:
                line = raw.decode().rstrip("\r\n"); p = line.split("::", 3)
                g = p[0].lower(); k = p[1].lower() if len(p)>1 else ""; n = p[2].lower() if len(p)>2 else ""; v = p[3] if len(p)>3 else ""
                out = []
                if g=="server" and k=="ping": out=["server::pong"]
                elif g=="server" and k=="status": out=state_lines()
                elif g=="switch" and n=="antenna":
                    if v.isdigit() and 0<=int(v)<=5: select(int(v),"Tcp")
                    else: out=["server::error::Antenna"]
                elif g=="switch" and n=="band":
                    hit=[i for i,b in enumerate(S["bands"]) for m in b.split(",") if m and mhz_to_band(int(m))==v]
                    S["band"]=v
                    if hit: select(hit[0]+1,"Tcp")
                    else: out=[f"server::error::Band::no output is set for {v}"]
                elif g=="config" and k=="get":
                    out=[f"config::name::{i+1}::{x}" for i,x in enumerate(S["names"])]+[f"config::bands::{i+1}::{x}" for i,x in enumerate(S["bands"])]+[f"config::device::Name::{S['name']}", f"config::wifi::SSID::{S['ssid']}", "config::end"]
                elif g=="config" and k=="name": S["names"][int(n)-1]=v; broadcast([line])
                elif g=="config" and k=="bands": S["bands"][int(n)-1]=v; broadcast([line])
                elif g=="config" and k=="device": S["name"]=v; broadcast([f"config::device::Name::{v}"])
                elif g=="config" and k=="wifi" and n=="ssid":
                    out=[line] if 1<=len(v)<=23 else ["server::error::wifi::SSID"]
                elif g=="config" and k=="wifi" and n=="password": out=["config::wifi::Password::OK"]
                elif g=="config" and k=="wifi" and n=="apply": out=["config::wifi::Apply::OK","server::restart::1"]; print("WIFI APPLY", flush=True)
                else: out=["server::error::unknown"]
                if out: self.wfile.write("".join(x+"\n" for x in out).encode())
        finally:
            with lock: clients.remove(self.request)
class Web(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a): pass
    def do_GET(self):
        u = urllib.parse.urlparse(self.path); q = urllib.parse.parse_qs(u.query, keep_blank_values=True)
        path = u.path
        if path.strip("/") in PAGES: select(PAGES.index(path.strip("/"))+1,"Web"); path="/"
        if path=="/":
            body="<!DOCTYPE html><html><head><title>WR9R Antenna Selector</title></head><body>"
            for i,p in enumerate(PAGES):
                c="active_state" if S["sel"]==i+1 else "inactive_state"
                body+=f'<div class="button_cont" align="center"><a class="{c}" href="{p}"target="_self" rel="nofollow noopener">{S["names"][i]}</a></div><br>'
            body+="</body></html>"
        elif path in ("/NAMES","/FREQS"):
            key="names" if path=="/NAMES" else "bands"
            if "ant1" in q:
                for i in range(5): S[key][i]=q.get(f"ant{i+1}",[""])[0].strip()
            vals=S[key] if key=="names" else [b if b.endswith(";") else b+";" for b in S[key]]
            body="<html><head><title>WR9R Antenna</title></head><form>"+"".join(f'<label for="ant{i+1}">ANT-{i+1}: </label><input type="text" id="ant{i+1}" value=" {v}" name="ant{i+1}"><br><br>' for i,v in enumerate(vals))+"</form></html>"
        elif path=="/SSID":
            print("SSID", q, flush=True); body="<html></html>"
        else:
            self.send_response(404); self.end_headers(); return
        b=body.encode(); self.send_response(200); self.send_header("Content-Type","text/html"); self.send_header("Content-Length",str(len(b))); self.end_headers(); self.wfile.write(b)
def udp():
    s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1); s.bind(("0.0.0.0",3628))
    while True:
        d,a=s.recvfrom(512); t=d.decode().strip()
        if t=="WR9R?" or (t.startswith("WR9R? ") and t[6:].strip().lower()==S["name"].lower()):
            s.sendto(f"wr9r::antsw::127.0.0.1::3628::24:6F:28:AA:BB:CC::2.1::{S['name']}".encode(), a)
mode = sys.argv[1] if len(sys.argv)>1 else "both"
socketserver.ThreadingTCPServer.allow_reuse_address=True
threading.Thread(target=lambda: http.server.ThreadingHTTPServer(("127.0.0.1",80),Web).serve_forever(),daemon=True).start()
if mode=="both":
    threading.Thread(target=udp,daemon=True).start()
    threading.Thread(target=lambda: socketserver.ThreadingTCPServer(("127.0.0.1",3628),Tcp).serve_forever(),daemon=True).start()
print("sim up", mode, flush=True)
threading.Event().wait()

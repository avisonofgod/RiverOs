#!/usr/bin/env python3
"""Runner dnsmasq: lo (re)lanza en cada flanco de subida de carrier enp0s31f6
para tener sockets frescos durante la ventana BOOTP del RB."""
import subprocess, time, os, signal

IF = "enp0s31f6"
DM = "/root/rb750gr3/dnsmasq-2.91/src/dnsmasq"
CONF = "/root/rb750gr3/dnsmasq-rb.conf"
LOG = "/root/rb750gr3/dnsmasq-runner.log"

def log(m):
    line = time.strftime("%H:%M:%S ") + m
    print(line, flush=True)
    open(LOG, "a").write(line + "\n")

def carrier():
    try:
        return open(f"/sys/class/net/{IF}/carrier").read().strip() == "1"
    except Exception:
        return False

log("runner dnsmasq (restart en cada carrier-up) iniciado")
prev = carrier()
p = None
while True:
    c = carrier()
    if c and not prev:
        if p and p.poll() is None:
            p.send_signal(signal.SIGTERM)
            try:
                p.wait(timeout=2)
            except Exception:
                p.kill()
        p = subprocess.Popen([DM, "--no-daemon", f"--conf-file={CONF}"],
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        log(f"carrier UP -> dnsmasq pid {p.pid}")
    elif not c and p and p.poll() is not None:
        log("dnsmasq murio con link caido")
        p = None
    if p and p.poll() is not None:
        out = p.stdout.read().strip()[:200] if p.stdout else ""
        log(f"dnsmasq salio rc={p.returncode}: {out}")
        p = None
    prev = c
    time.sleep(0.1)

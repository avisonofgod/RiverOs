#!/usr/bin/env python3
"""Arma el netboot con el bin recien construido: copia el initramfs-kernel.bin
al tftp-root y apunta dhcp-boot a ese nombre (sin tocar enable-tftp)."""
import glob, os, shutil, subprocess, sys

BIN_DIR = "/root/ow-build/bin/targets/ramips/mt7621"
CONF = "/root/rb750gr3/dnsmasq-rb.conf"
TFTP = "/root/rb750gr3"

cands = sorted(glob.glob(f"{BIN_DIR}/*initramfs-kernel.bin"), key=os.path.getmtime)
if not cands:
    print("no hay initramfs-kernel.bin todavia en", BIN_DIR); sys.exit(1)
src = cands[-1]
name = "riveros-6.12.94-initramfs-kernel.bin"
dst = os.path.join(TFTP, name)
shutil.copy2(src, dst)
sha = subprocess.run(["sha256sum", dst], capture_output=True, text=True).stdout.split()[0]
size = os.path.getsize(dst)
lines = open(CONF).read().splitlines()
out = []
for l in lines:
    if l.startswith("dhcp-boot="):
        out.append(f"dhcp-boot={name}")
    else:
        out.append(l)
open(CONF, "w").write("\n".join(out) + "\n")
print(f"armado: {name} {size} B sha256 {sha}")
print("dhcp-boot ->", [l for l in out if l.startswith("dhcp-boot=")][0])
print("sysupgrade disponibles:")
for f in sorted(glob.glob(f"{BIN_DIR}/*sysupgrade*.bin")):
    print("  ", os.path.basename(f), os.path.getsize(f))

#!/usr/bin/env python3
"""TFTP minimo SIN negociacion de opciones (512 B, sin OACK).
Sirve cualquier archivo de ROOT; ignora blksize/tsize/timeout que pida el cliente.
Uso: python3 tftp_plain.py [root_dir] [--honor]
"""
import os, socket, struct, sys, threading, time

ROOT = sys.argv[1] if len(sys.argv) > 1 and not sys.argv[1].startswith("-") else "/root/rb750gr3"
HONOR = "--honor" in sys.argv
IFACE = "enp0s31f6"
LOG = "/root/rb750gr3/tftp_plain.log"

def log(m):
    line = time.strftime("%H:%M:%S ") + m
    print(line, flush=True)
    try:
        open(LOG, "a").write(line + "\n")
    except Exception:
        pass

def serve(path, addr, sock, req_opts):
    blksize = 512
    if HONOR and "blksize" in req_opts:
        try:
            b = int(req_opts["blksize"])
            if 8 <= b <= 65464:
                blksize = b
        except ValueError:
            pass
    try:
        with open(path, "rb") as f:
            data = f.read()
    except Exception as e:
        log(f"ERR open {path}: {e}")
        sock.sendto(struct.pack("!HH", 5, 1) + b"not found\x00", addr)
        return
    ts = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    ts.bind(("0.0.0.0", 0))
    ts.settimeout(2.0)
    if HONOR and req_opts:
        oack = struct.pack("!HH", 6, 0)
        if "blksize" in req_opts:
            oack += b"blksize\x00" + str(blksize).encode() + b"\x00"
        if "tsize" in req_opts:
            oack += b"tsize\x00" + str(len(data)).encode() + b"\x00"
        ts.sendto(oack, addr)
        try:
            p, _ = ts.recvfrom(1024)
        except socket.timeout:
            log(f"ERR no ACK de OACK {addr}")
            ts.close(); return
    blk = 1
    off = 0
    t0 = time.time()
    retries = 0
    while True:
        chunk = data[off:off + blksize]
        pkt = struct.pack("!HH", 3, blk & 0xFFFF) + chunk
        ts.sendto(pkt, addr)
        last = time.time()
        acked = False
        deadline = time.time() + 30.0
        while time.time() < deadline:
            try:
                p, _ = ts.recvfrom(2048)
            except socket.timeout:
                if time.time() - last > 0.3:
                    ts.sendto(pkt, addr)
                    last = time.time()
                    retries += 1
                    if retries > 400:
                        log(f"ERR sin ACK bloque {blk} ({off}/{len(data)})")
                        ts.close(); return
                continue
            if len(p) >= 4 and p[:2] == b"\x00\x04":
                num = struct.unpack("!H", p[2:4])[0]
                if num == (blk & 0xFFFF):
                    acked = True
                    break
                # ACK duplicado/atrasado: ignorar sin gastar intentos
                continue
            elif p[:2] == b"\x00\x05":
                log(f"ERR cliente ABORT en bloque {blk}")
                ts.close(); return
        if not acked:
            log(f"ERR timeout bloque {blk} ({off}/{len(data)})")
            ts.close(); return
        off += len(chunk)
        blk += 1
        if len(chunk) < blksize:
            break
    log(f"OK sent {os.path.basename(path)} {len(data)} B to {addr[0]} blksize={blksize} "
        f"bloques={blk-1} retries={retries} t={time.time()-t0:.1f}s")
    ts.close()

def main():
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    if "--binddev" in sys.argv:
        s.setsockopt(socket.SOL_SOCKET, socket.SO_BINDTODEVICE, IFACE.encode() + b"\x00")
    s.bind(("0.0.0.0", 69))
    log(f"tftp_plain up root={ROOT} honor={HONOR} iface={IFACE}")
    while True:
        pkt, addr = s.recvfrom(2048)
        if len(pkt) < 4 or pkt[:2] != b"\x00\x01":
            continue
        parts = pkt[2:].split(b"\x00")
        name = parts[0].decode("latin1")
        opts = {}
        rest = parts[2:]
        for i in range(0, len(rest) - 1, 2):
            k = rest[i].decode("latin1").lower()
            v = rest[i + 1].decode("latin1")
            if k:
                opts[k] = v
        path = os.path.join(ROOT, os.path.basename(name))
        log(f"RRQ {name} from {addr[0]}:{addr[1]} opts={opts}")
        threading.Thread(target=serve, args=(path, addr, s, opts), daemon=True).start()

if __name__ == "__main__":
    main()

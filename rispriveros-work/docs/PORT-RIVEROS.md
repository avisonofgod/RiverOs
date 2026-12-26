# Port rispriveros -> RiverOS (RB750Gr3) — relevo

Sesion 2026-12-26. Objetivo: que Risp (gestor ISP, Rust axum+tokio) corra
COMPLETO en el RB750Gr3 con RiverOS v33 (mipsel 24kc, kernel 6.12.94, musl).

## Reglas

- `avisonofgod/risp` = solo lectura. Nunca commit/push alli.
- `/root/riveros-build/rispriveros` = copia literal archivada en el repo
  (commit b538eac + PROVENANCE.md). NO editar en el repo.
- Respaldo: `/root/risp-backup/rispriveros-20261226/` (+ .tar.gz).
- **Trabajo: `rispriveros-work/` dentro de este repo (avisonofgod/riveros)** —
  antes `/root/rispriveros-work` (copia local con 3 commits propios; historia en
  `/root/risp-backup/rispriveros-work-historia.bundle`). Aqui si se edita.
- El repo de trabajo ES el checkout `/root/riveros-build` (rama master).
- Router: ssh `root@192.168.88.3` por **wan/ether1** (sin pulsar reset, sin
  etherboot, sin mover el cable). Clave `/root/.ssh/id_ed25519`.
  dropbear NO trae scp: subir con `ssh 'cat > /tmp/x' < archivo`.

## Hechos medidos (host + router)

- Host: Arch, cargo 1.100.1 del sistema (solo std x86_64). Se instalo rustup
  en `/root/.cargo` (stable 1.101 + nightly con rust-src) via rustup-init.
  `mipsel-unknown-linux-musl` es **tier 3 sin std prebuilt** -> hay que usar
  `cargo +nightly ... -Z build-std=std,panic_abort`.
- Linker: `/root/ow-build/staging_dir/toolchain-mipsel_24kc_gcc-14.3.0_musl/bin/mipsel-openwrt-linux-musl-gcc`
  (configurado en `.cargo/config.toml` del work copy).
- Risp: 28 handlers, 12 469 LOC en src; deps 100% Rust puro (axum 0.7, hyper 1,
  tokio full, serde, md-5, ipnet, base64, tower-http) -> no hace falta cc/C.
- Binario release con `lto=true, panic=abort, strip=true` (~4 MB en x86_64).
- Router RB750Gr3: 250 MB RAM, /overlay (jffs2) 11.4 MB libres, /tmp 122 MB,
  rootfs 12.8 MB con solo ~1.4 MB usados -> cabe en squashfs o en /overlay.
- Imagen RiverOS actual NO trae: nft, tc, wg, unbound, dnsmasq, pppoe-server,
  ip-full (solo busybox `ip`, `nc`, `ubus`, `jsonfilter`, `setsid`, `crontab`).

## Estado (medido 2026-12-26 00:14)

- F1 HECHO: binario mipsel musl compila y corre.
  `target/mipsel-unknown-linux-musl/release/Risp` = 4 133 460 B,
  ELF 32-bit LSB MIPS32 rel2, musl dinamico (`/lib/ld-musl-mipsel-sf.so.1`,
  el router lo trae). Build 51 s tras cachear std.
- F2 HECHO: corriendo en el RB750Gr3, LISTEN 0.0.0.0:80 y :8081,
  admin SPA 200 (813 B), portal :80 302. API OK: interfaces, routes, arp,
  bridges, ppp/server/status, ppp/secrets, wireguard/interfaces, dhcp-leases,
  hotspot/active.
- F4 HECHO (persistente en /overlay, sin tocar el repo):
  /usr/bin/Risp (4.1 MB) + /usr/share/risp/{static,templates} +
  /etc/init.d/risp (START=96, RISP_DIR=/usr/share/risp, setsid) +
  /etc/rc.d/S96risp. Reboot verificado: vuelve solo, :8081 200.
  /overlay usados 2400 KB de 11 712 KB.
- F3 EN CURSO (adaptacion): 500 por dependencias ausentes:
  * /api/ip-addresses -> 500 (lee /etc/network/interfaces de Alpine)
  * /api/ppp/active -> 500 (os error 2: falta ruta/runtime de ppp)
  * /api/pools -> 500 (/etc/dnsmasq.conf no existe)
  * /api/firewall/rules -> cae en la SPA (ruta no registrada en este build)
  Sin nft/tc/wg/unbound/dnsmasq/pppoe-server en la imagen: los handlers que
  los invocan solo loguean aviso (Risp arranca igual).

## Cambios de port ya aplicados (solo en /root/rispriveros-work)

1. `src/handlers/hotspot.rs` — MIPS32 no tiene atomicos de 64 bits:
   `RT_LAST_HIT`: AtomicU64 -> Mutex<u64>; `ACCT_INTERIM_COUNT`: AtomicU64 ->
   AtomicU32 (+ `INTERIM_LOG_EVERY: u32`).
2. `src/main.rs` — `PROJ_DIR = env!("CARGO_MANIFEST_DIR")` (ruta del host) ->
   `fn proj_dir()`: `$RISP_DIR` -> `/usr/share/risp` -> BUILD_DIR.
3. `.cargo/config.toml` — linker y flags musl mipsel (nuevo).

## Punto de reanudacion (siguiente tick)

1. `grep -n "^error" /tmp/risp-mips-build.log` (0 esperado) y
   `ls -l /root/rispriveros-work/target/mipsel-unknown-linux-musl/release/Risp`.
2. Atacar los 500 de F3 en este orden: ip-addresses, ppp/active, pools,
   firewall/rules (comprobar si la ruta existe en main.rs).
3. Tras cada cambio: rebuild (51 s) + subir con
   `ssh ... 'cat > /tmp/risp/Risp' < binario`, `killall Risp`, relanzar con
   RISP_DIR=/usr/share/risp y curl al endpoint.
4. Cuando el binario cambie: copiarlo a /usr/bin/Risp del router y
   `sync`.

## Verificacion (comandos reales)

- `hermes verify --json` (recipe "Rust project", host): build exit 0, `cargo test`
  3/3 OK (mwan), readiness 200 -> ok=true. OJO: sin `--port 8081` sondea
  :8000 y da falso negativo; el puerto ya quedo fijado en
  `.hermes/environment.json` (port 8081, start `cargo run`), asi que un
  `hermes verify --json` pelado ya pasa. Ese manifest es del host (debug); el
  binario que va al router es el mipsel musl del gate de abajo.
- Gate real del port:
  1) `PATH=/root/.cargo/bin:<toolchain>/bin:$PATH cargo +nightly build --release
     --target mipsel-unknown-linux-musl -Z build-std=std,panic_abort` -> rc 0,
     `file` = ELF 32-bit MIPS32 rel2.
  2) en el router: `netstat -ltnp | grep -E ':80 |:8081'` + curl :8081/ -> 200.

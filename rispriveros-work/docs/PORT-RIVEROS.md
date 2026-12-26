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
- F3 EN CURSO (adaptacion). CAUSA RAIZ REAL (medida 2026-12-26 10:xx, en el
  router con RiverOS v33): el port asume Alpine, y RiverOS no tiene:
  * NO hay `bash` -> 9 llamadas `Command::new("bash")` en handlers/ppp.rs
    (fetch_ppp_links, active_list, kill, scripts) devuelven os error 2 = 500.
    RiverOS solo trae /bin/sh (busybox).
  * NO hay `iproute2`: `ip` es busybox y NO acepta `-json`/`-j`/`-s`
    (solo `ip addr show` en texto; `-json` imprime usage y stdout vacio).
    Afecta /api/ip-addresses (ip -json addr show) y /api/ppp/active
    (ip -json addr show type ppp + ip -j -s link show type ppp).
  * NO hay /etc/dnsmasq.conf ni /etc/network/interfaces (RiverOS usa UCI
    /etc/config/{network,system,dropbear} y no trae dnsmasq) -> /api/pools
    500 y la persistencia de /api/ip-addresses escribe un fichero que el
    router no lee (best-effort, no rompe).
  * NO hay `rc-service` (10 usos): recargas de servicios fallan.
  * NO hay nft / tc / wg / unbound / pppoe-server: hotspot, adfiltro,
    firewall y wireguard solo loguean aviso (Risp arranca igual).
  * /api/firewall/rules -> 200 pero cae en la SPA (ruta no registrada).
  * /etc/ppp y /etc/Risp no existen; /var/run/lock si (var/run es symlink a
    /var/lock en /tmp -> efimero, se pierde al reiniciar).
  Halagador pero no bloqueante: hotspot nft avisa al arranque, dnsmasq sync
  "os error 2", Risp sigue sirviendo SPA + API.

## PAUSA (2026-12-26 10:4x)

- Pruebas DETENIDAS por decision de Abdias: el RB750Gr3 se restauro a
  RouterOS (netinstall). Se para el port hasta nuevo aviso.
- dnsmasq DHCP del host (192.168.88.2 -> RB) detenido; /tmp/MAC-Telnet
  compilado solo sirvio para macping (no hace falta).
- RouterOS restaurado = config default: dhcp-client en ether1 (tomo lease
  192.168.88.59, hostname hEX), LAN bridge 192.168.88.1 en ether2-5,
  firewall default dropea input fuera de LAN y mac-server solo LAN:
  por ether1 no entraba ssh/winbox/mac-telnet. Para volver a RiverOS:
  netboot (ruta minimal, core/docs/nand-flash.md seccion 7).

## Cambios de port ya aplicados (solo en rispriveros-work/ del repo)

1. `src/handlers/hotspot.rs` — MIPS32 no tiene atomicos de 64 bits:
   `RT_LAST_HIT`: AtomicU64 -> Mutex<u64>; `ACCT_INTERIM_COUNT`: AtomicU64 ->
   AtomicU32 (+ `INTERIM_LOG_EVERY: u32`).
2. `src/main.rs` — `PROJ_DIR = env!("CARGO_MANIFEST_DIR")` (ruta del host) ->
   `fn proj_dir()`: `$RISP_DIR` -> `/usr/share/risp` -> BUILD_DIR.
3. `.cargo/config.toml` — linker y flags musl mipsel (nuevo).

## Punto de reanudacion (para retomar en esta u otra maquina)

0. Preparar host (nada de esto esta versionado, es del host):
   - rustup con `nightly` (hace falta `rust-src` para -Z build-std)
   - toolchain musl mipsel (OpenWrt staging_dir, ver .cargo/config.toml) y
     ajustar `linker` a la ruta local
   - `cargo +nightly build --release --target mipsel-unknown-linux-musl
     -Z build-std=std,panic_abort` (1m50s en frio, 51s con cache)
   - binario ya construido versionado en `rispriveros-work/bin/Risp`
     (4 133 460 B, mismos bytes que target/.../release/Risp)
1. Router: volver a RiverOS con la ruta minimal (core/docs/nand-flash.md
   seccion 7): netboot con `riveros-6.12.94-initramfs-kernel.bin` (versionado
   en core/perfiles/v33/bin/) -> squashfs-sysupgrade -> dd -> reboot.
2. F3 en este orden:
   a. `Command::new("bash")` -> `sh` (9 sitios, handlers/ppp.rs)  [1 linea por
      sitio, riesgo bajo]
   b. `ip -json` / `ip -j -s` -> parsear `ip addr show` (texto busybox) o leer
      /sys/class/net/<if>/statistics/{rx,tx}_bytes para contadores
      (ip-addresses + ppp/active)
   c. pools: /etc/dnsmasq.conf ausente -> lista vacia si no existe (no 500) y
      persistencia en UCI o fichero propio; rc-service -> no-op si no existe
   d. firewall/rules: registrar ruta en main.rs (o devolver [] en RiverOS)
3. Deploy: `ssh root@<ip> 'cat > /tmp/risp/Risp' < binario`, `killall Risp`,
   relanzar `RISP_DIR=/usr/share/risp setsid /usr/bin/Risp`, curl al endpoint.
4. Copiar a /usr/bin/Risp del router + `sync` cuando el binario cambie.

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

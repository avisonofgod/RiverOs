# core/perfiles — Variantes de firmware RiverOs (RB750Gr3, kernel 6.12.94)

Cada variante es AUTOCONTENIDA: configs + bin de referencia + contrato del
arbol + comando de build. Comparten el mismo arbol OpenWrt (ver
`v33/ARBOL.md`) y `core/scripts/build-kernel.sh`.

## v33/ — PERFIL MINIMO FUNCIONAL (vigente, validado 2026-12-25)

Kernel 6.12.94 minimo (730 simbolos =y; sin IPv6, sin WLAN, sin netfilter,
sin ppp) + framework OpenWrt minimo (procd, netifd, uci, dropbear, busybox).
Sin firewall4/nftables/dnsmasq/odhcpd/ppp en el rootfs (squashfs 1.44 MB).

- `target.config` — paquetes del framework
- `kernel.config` — config del kernel. **DEBE tener** `CONFIG_SQUASHFS=y`,
  `CONFIG_JFFS2_FS=y` y `CONFIG_OVERLAY_FS=y` (arranque de NAND + overlay
  persistente + ssh); `make check` lo valida
- `ARBOL.md` — estado exacto del arbol OpenWrt para reproducir
- `bin/riveros-6.12.94-v33-initramfs-kernel.bin` — netboot/RAM (4 308 188 B)
- `bin/riveros-6.12.94-v33-squashfs-sysupgrade.bin` — NAND (4 522 612 B,
  47 bloques de kernel yaffs + 23 de squashfs = 70 de 64 KiB)
- `bin/SHA256`, `bin/BUILD.json` — hashes, layout y estado de validacion

Verificado en hardware (RB750Gr3, RouterBOOT 6.47.10 PLAIN v6):
- netboot RAM: DHCP 192.168.88.3 + ssh
- NAND: arranca de flash, `/dev/mtdblock9 on /overlay type jffs2`,
  ssh por wan 192.168.88.3 (ether1) y por lan 192.168.10.1 (ether2-5)

Build / regenerar / flashear: `core/docs/restauracion-nueva-maquina.md`.
Historial de hashes y causas de fallo: `core/docs/nand-flash.md` sec. 6/6b/6c.

Historial v33:
- `6c8492de` — bin historico "funcional" (4 200 220 B). NO esta en el repo
  ni en el host; se perdio. No intentar reproducirlo a ciegas.
- `0ad666f7` — 1er rebuild 2026-12-25: sin SQUASHFS -> solo RAM.
- `a3639153` — 2do rebuild: con SQUASHFS/JFFS2 -> arranca de NAND, LAN rota
  (bridge en sintaxis vieja), sin OVERLAY_FS -> sin ssh en NAND.
- `710960a9` / `6c46035d` — rebuild con OVERLAY_FS, bridge `config device`,
  guard de rename-ports corregido, authorized_keys, dropbear en background.
- `56c5dd8b` / `5b87ffbc` — **vigente**: lo mismo + quitado el init.d
  temporal `riveros-diag`. Validado flash + 2 boots (2026-12-25).

## risp/ — VARIANTE EXPERIMENTAL (v33 + dataplane Risp, en pausa)

Kernel v33 + dataplane =y builtin (nf_tables/conntrack/sch_htb/ppp/pppoe/
ifb/tun/wg) + paquetes userspace (nftables-nojson, ip-full, tc-full, ppp,
ppp-mod-pppoe, ppp-mod-radius, rp-pppoe-server).

ESTADO 2026-09-03: kernel dataplane VALIDADO en hardware (F2 sha 28200332,
red OK 1/1). Con paquetes userspace EXTRA en el initramfs: 4/4 netboots SIN
red (causa bajo investigacion).

- `kernel.config` — v33 + dataplane =y
- `target.config` — framework + paquetes risp (dnsmasq incluido)

Build:
`./core/scripts/build-kernel.sh [arbol] core/perfiles/risp/target.config core/perfiles/risp/kernel.config`

## Historial de bins (shas)

- 56c5dd8b / 5b87ffbc — v33 VIGENTE (initramfs / sysupgrade), validado NAND
- 710960a9 / 6c46035d — v33 anterior (con riveros-diag), validado NAND
- 6c8492de — v33 historico (perdido)
- 28200332 — risp F2: kernel dataplane =y, framework puro — RED OK (1/1)
- d08962f4 — risp: +libcurl/userspace (build 5) — sin probar (pkg incorrecto)
- 045195da — risp: nft/tc/pppd/dnsmasq userspace — SIN RED
- 3e3b4b6b — risp kernel LIMPIO (build 9, sin dnsmasq) — SIN RED
- b37786db — risp kernel config F2 (=m) + test — SIN RED
- dec657c2 — risp verif. SKIP_PKG (build 8) — no netbooteado

## Nota

Los configs auxiliares de trabajo (min/base/uci) viven en `core/configs/`;
lo obsoleto de sesiones viejas (E1/E2, kernel 5.10, rootfs propio sin
procd) esta archivado en `docs/archive/`.

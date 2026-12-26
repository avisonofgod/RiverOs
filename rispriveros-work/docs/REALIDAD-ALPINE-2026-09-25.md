# HOJA DE REALIDAD — Risp en producción (Alpine, verificado 2026-09-25 UTC)

> **SNAPSHOT FECHADO: es histórico, NO se actualiza.** Refleja el estado del 2026-09-25 (v2:
> 2026-09-26) y hoy hay valores distintos (ej.: `/etc/Risp/ip-bindings.json` = `[]` desde
> 2026-10-07, `adblock.json` en modo `opcional` con AdAway 6540, AdFiltro implementado;
> **2026-12-16: gestión por wg1 10.7.0.16/32 -> hub 161.97.67.63, wg0 deshabilitada, acceso
> también por WAN 192.168.3.105:8081; /ip/remote con puerto destino configurable**).
> Estado vigente: `Revision-risp.md` (§20) y los docs de área.

> **v2 (2026-09-26): ver la sección final "v2 — barrido profundo".** Corrige y
> supersede varios puntos de este snapshot del 2026-09-25: el cron quedó VACÍO y
> varios servicios, scripts y configuraciones de versiones anteriores fueron
> retirados (registro con nombres y fechas: `CHANGELOG.md` y `Revision-risp.md` §15–§18).

Fuente: comandos read-only ejecutados hoy sobre el host real (10.7.0.5).
Regla para quien use esta hoja: el REPO se actualiza para describir ESTO.
No se toca el sistema real. No inventar nada: si algo no está aquí, se marca
"no verificado".

## Sistema
- Alpine 3.23.5, kernel 6.18.38-0-lts, hostname `localhost`, 4 cores Intel N100.
- Carga observada: load average 3.5–4.6 (uptime 13 h).
- Runlevel `default` REAL: acpid, crond, dnsmasq, local, ntpd, sshd, unbound.
  (servicios de versiones anteriores retirados; `wg-quick` existe pero parado).
- Servicios arrancados: base (bootmisc, devfs, dmesg, fsck, hostname, hwclock, hwdrivers,
  loadkmap, local, localmount, mdev, modules, networking, root, seedrng, swap, sysctl,
  sysfs, syslog, acpid, crond, ntpd, sshd) + dnsmasq + unbound + `local`.

## Puertos en escucha (REAL)
- 22/tcp sshd · 53/tcp+udp unbound · 80/tcp Risp (portal hotspot) · 8081/tcp Risp (admin+API)
  · 51820/udp wireguard.
- NO existen: 5353 (dnsmasq `port=0` desde 2026-09-25), 9001, 8080 (nunca existió).

## Arranque
- /etc/local.d/Risp-red.start (2984 B, idéntico al repo) → interfaces + ip_forward + Risp +
  pppoe-server (guard `pgrep -f '[p]ppoe-server -I'`).
- Cron (estado el 2026-09-25): periodic de BusyBox + watchdog cada minuto. **v2: quedó VACÍO.**
- /etc/network/interfaces (REAL; el repo scripts/interfaces.alpine difiere SOLO en 2 líneas
  de comentario de cabecera):
  lo loopback · eth0 static 192.168.2.102/24 gw 192.168.2.1 · eth1 static 192.168.3.105/24
  (sin gateway) · eth2/eth3 `inet manual` · br0 static 192.168.10.1/24 (bridge_ports eth2 eth3,
  bridge_stp off, bridge_fd 0) · br0.881 static 192.168.20.1/24 (vlan-raw-device br0,
  vlan-id 881) · wg0 `inet manual` con `pre-up wg-quick up wg0` / `post-down wg-quick down wg0`.

## WireGuard
- wg0: 10.7.0.5/32, ListenPort 51820, MTU 1420.
- Peer hub: 95.111.238.114:51820, AllowedIPs 10.7.0.0/24, `PersistentKeepalive = 25`.
- Boot del túnel: stanza wg0 de /etc/network/interfaces (servicio `networking`).
  No existe /etc/init.d/wg-quick.wg0 y el servicio `wg-quick` está detenido.

## MWAN (nft real, tabla `inet mwan`)
- prerouting: `iif "wg0" ip daddr 10.7.0.0/24 accept`;
  `ct state new meta mark set numgen random mod 100 map { 0-49 : 0x1, 50-99 : 0x2 }`;
  `ct state new ct mark set meta mark`; `ct state established,related iif { eth0, eth1 } return`;
  `ct state established,related meta mark set ct mark`.
- postrouting: `oif "eth0" meta mark 0x1 masquerade`; `oif "eth1" meta mark 0x2 masquerade`.
- ip rules: 1401 → tabla wan1, 1402 → tabla wan2; wan1 `default via 192.168.2.1 dev eth0`,
  wan2 `default via 192.168.3.1 dev eth1`.
- Otras tablas nft: `inet hotspot` (set `hotspot_auth` timeout 1d, concat IP.MAC).

## Config real /etc/Risp (todos 0600, root)
- adblock.json 619 · bypass-ips.json 1275 · controladores.json 1014 · hotspot-cookies.json 10691
  · hotspot-server.json 360 · hotspot-sessions.json 3039 · ip-bindings.json 404 · mwan.json 663
  · ppp-radius.json 272 · radius-servers.json 211 · speedtest-history.json 421 · wg-peers-wg0.json 208
  · directorio adblock-data/.
- ppp-radius.json:
  {"enabled":true,"server_name":"radius-main","nas_identifier":"Risp","nas_ip":"192.168.20.1",
   "fallback_local":false,"accounting":false,"pool_start":"192.168.20.100",
   "pool_end":"192.168.20.200","dns1":"192.168.20.1","dns2":"8.8.8.8"}
- hotspot-server.json: iface br0 · gw 192.168.10.1 · html_dir /root/Risp/static/hotspot ·
  idle_timeout 600 · shared_users 1 · rate_limit "1M/2M 2M/3M" · radius 161.97.67.63:1812 ·
  coa_enabled true · coa_mode "poll" ·
  coa_poll_url "http://161.97.67.63/zpot-coa/sessions.php?secret=***" (ruta heredada `zpot-coa`,
  EN USO y funcionando).
- radius-servers.json: 1 entrada `radius-main`, type auth, ip 161.97.67.63, authPort 1812,
  acctPort 1813, timeout 6, retries 2, status up.
- mwan.json: mode "round-robin", distribution "50/50", probe {enabled true, interval_s 30,
  fail_n 2, ok_n 1, extra_target ""}, wg_iface "wg0", wan1/wan2 con table 10/20, mark 1/2,
  priority 0, weight 1, probe_target "".
- bypass-ips.json: 1 entrada (Omada principal, 161.97.67.63, dhcp_option "138",
  puertos_tcp "29810-29814,8043,8088,8843", puertos_udp "29810-29814,27001,123").
- controladores.json: formato ANTIGUO {nombre, ip, dhcp_options[], puertos[]} — ningún código
  actual lo lee (huérfano conocido, ver Revision-risp H5).
- ip-bindings.json: entradas reales (ej. EAP225-Outdoor-54-AF-97-D9-9B-3E → 192.168.10.10,
  "molino" → 192.168.10.174), campo `type: "bypassed"`.
  **(Histórico: al 2026-10-07 el operador borró TODAS las entradas → el fichero real es
  `[]`; ver `docs/config-examples/README.md` y `Revision-risp.md` §20.)**
- wg-peers-wg0.json 208 B (1 peer: el hub).

## DNS / DHCP (real)
- unbound: 0.0.0.0:53 tcp+udp, access-control 127/8, 192.168/16, 10/8; es el resolutor de clientes.
- dnsmasq: `port=0` (sin DNS, SOLO DHCP) desde 2026-09-25; antes port=5353 (inútil: sin upstreams).
  config real: port=0, dhcp-authoritative, interface=br0, bind-interfaces, no-resolv,
  dhcp-range=interface:br0,192.168.10.2,192.168.10.245,5h,
  dhcp-option=br0,option:dns-server,192.168.10.1 + líneas `# Risp-bypass`.
  Respaldo del cambio: /etc/dnsmasq.conf.bak-h14-20260925. Además /etc/dnsmasq.d/zz-Risp-pools.conf.
- /etc/resolv.conf: nameserver 1.1.1.1 / 8.8.8.8 (resolvconf).
- adblock REAL: /etc/unbound/unbound.conf.d/adblock.conf (3.8 MB, generado 2026-08-30 05:15,
  cabecera "# Generated by Risp AdBlock"), incluido desde /etc/unbound/unbound.conf L18.
  /etc/Risp/adblock.json: enabled true, mode "unbound", listas OISD (enabled false,
  rules 327846, last_update 2026-07-20T16:15:56Z) y StevenBlack;
  /etc/Risp/adblock-data/{OISD.txt,StevenBlack.txt}.
  IMPORTANTE: el código actual del repo NO contiene ninguna referencia a adblock
  (grep case-insensitive en src/ = 0 resultados) → el .conf sigue activo por unbound pero
  nada lo regenera desde 2026-08-30.

## RADIUS / PPPoE (real)
- /etc/radiusclient/radiusclient.conf: auth_order radius; authserver 161.97.67.63:1812;
  acctserver 161.97.67.63:1813; timeout 6; retries 2; `nas_identifier Risp`.
- /etc/ppp/pppoe-server-options: require-mschap-v2; lcp-echo-interval 5; lcp-echo-failure 3;
  ms-dns 192.168.20.1; ms-dns 8.8.8.8; plugin radius.so; plugin radattr.so.
- Master pppoe-server REAL (pid 3408):
  `/usr/sbin/pppoe-server -I br0.881 -N 101 -m 1412 -q /usr/sbin/pppd -L 192.168.20.1 -R 192.168.20.100`
  (N=101 = pool .100–.200 del config; aplicado por el restart nativo).
- 32 sesiones pppd / 32 interfaces ppp activas en el momento del chequeo.
- Servicio OpenRC `pppoe`: RETIRADO (fuera del runlevel; /etc/init.d/pppoe borrado).
  Arranque al boot = Risp-red.start. Reinicio = `ppp::pppoe_restart_native`
  (kill del master + `pppoe_start` con el pool del config).

## Runtime Risp
- Proceso único: `/root/Risp/target/release/Risp`, pid 430, binario 2026-09-25 14:19 (3 495 024 B).
- API: 81 rutas (69 con prefijo /api/), 21 handlers; admin :8081 y portal :80 responden 200.
- Log /tmp/Risp.log con prefijo `[YYYY-MM-DD HH:MM:SS]` (UTC).
- Rutas /api inexistentes devuelven 200 + HTML (fallback SPA), no 404.
- Endpoints sin UI pero necesarios: /api/ppp/qos/radius y /api/ppp/qos/cleanup (los llaman los
  hooks /etc/ppp/ip-up y /etc/ppp/ip-down).

## Scripts instalados (diff vs repo)
- IGUAL: /etc/local.d/Risp-red.start, /etc/ppp/ip-up, /etc/ppp/ip-down.
- /etc/network/interfaces vs scripts/interfaces.alpine: DIVERGE solo en comentarios de cabecera.
- /usr/local/bin: watchdog + `speedtest` (2.6 MB, 2026-08-10) + script de verificación
  (6.2 KB, 2026-08-04). **v2: solo `speedtest`.**

## Retirado / limpiado (para docs)
- 2026-09-22: restos de la versión anterior (fuente vieja 147 MB, fuente Go del antiguo daemon
  MWAN 32.6 MB, logs/pids), `.bak` de /etc/Risp (0644 con secretos) y daemon MWAN externo (:9001).
- 2026-09-25: servicio OpenRC pppoe y DNS de dnsmasq en 5353.
- Respaldos: **eliminados el 2026-09-25** (decisión del operador); lo recuperable vive en el
  historial git del repo.

## Repo (estado actual)
- HEAD 100c5f1 (main). Docs: 25 archivos (~200 KB) en docs/ + README.md, CHANGELOG.md,
  Revision-risp.md en la raíz.
- Working tree de Alpine: `Cargo.lock` modificado por el build (no se ha tocado).

---

## v2 — barrido profundo (2026-09-26)

Verificado en vivo (read-only) el 2026-09-26 ~00:5x UTC. Corrige/supersede el
snapshot del 2026-09-25 de arriba.

### QoS (verificado en vivo)
- `tc qdisc htb` sobre `ifb_pppN` (32 dispositivos ifb activos), clase raíz `1:1`
  100Mbit. Clase por cliente `1:<1000+último_octeto>` con **rate/ceil del VSA
  RADIUS** (ejemplo observado: `class htb 1:1049 rate 1Mbit ceil 2Mbit`). Filtros
  `u32` por IP (`flowid 1:1070` para 192.168.20.35). Lo aplican los hooks
  `/api/ppp/qos/radius` (ip-up) y `/api/ppp/qos/cleanup` (ip-down).

### Cron
- `/etc/crontabs/root`: SOLO 2 líneas de comentario → **0 tareas**. Los
  `/etc/periodic/{15min,hourly,daily,weekly,monthly}` están **VACÍOS**.
-  El watchdog externo que figuraba en este snapshot ya no existe (retirado 2026-09-25).
  **Sin recuperación automática.**

### Config / limpieza
- `/etc/Risp/` = **11 JSON `0600`** + `adblock-data/`: adblock, bypass-ips,
  hotspot-cookies, hotspot-server, hotspot-sessions, ip-bindings, mwan,
  ppp-radius, radius-servers, speedtest-history, wg-peers-wg0.
  (`controladores.json` **eliminado 2026-09-25** — ya no es "huérfano presente".)
- `bypass-ips.json` = **7 entradas**: Omada principal (161.97.67.63, option 138,
  tcp 29810-29814,8043,8088,8843; udp 29810-29814,27001,123), UniFi principal
  (161.97.67.63, option 43, tcp 8080,8443; udp 3478,10001), 4 Omada cloud
  (44.193.125.236, 18.213.142.156, 34.238.17.94, 54.243.197.97) y Wikipedia
  (208.80.154.224, tcp 80,443). Las de `option` generan 2 líneas `dhcp-option`
  (138 y 43) en `/etc/dnsmasq.conf` marcadas `# Risp-bypass`.
  (El snapshot decía "1 entrada": era incorrecto.)
- `ppp-radius.json`: enabled true, server_name radius-main, `nas_identifier`
  **Risp**, nas_ip 192.168.20.1, fallback_local false, accounting false,
  pool_start 192.168.20.100, pool_end 192.168.20.200, dns1 192.168.20.1,
  dns2 8.8.8.8.
- `mwan.json`: mode `round-robin`, distribution `50/50`, probe {enabled true,
  interval_s 30, fail_n 2, ok_n 1}, wg_iface `wg0`, wan1 table 10 / mark 1,
  wan2 table 20 / mark 2.
- `radius-servers.json`: array plano, 1 entrada `radius-main` (auth, 161.97.67.63
  :1812/1813, timeout 6, retries 2, status up).
- `hotspot-server.json`: iface br0, gw 192.168.10.1, html_dir
  /root/Risp/static/hotspot, idle_timeout 600, shared_users 1, rate_limit
  "1M/2M 2M/3M", radius 161.97.67.63:1812, coa_enabled true, coa_mode `poll`.
- **Cabeceras corregidas** a **"Generado por Risp"** el 2026-09-26 en
  `/etc/radiusclient/radiusclient.conf` y `/etc/ppp/pppoe-server-options`
  (radius_timeout 6, radius_retries 2, nas_identifier Risp).
- **`/etc/Risp-ppp-secrets.json` EN USO** (`ppp.rs`, `SECRETS_JSON_PATH`) — NO es huérfano.
- Ficheros de config de versiones anteriores: **eliminados 2026-09-26** (no tenían referencias
  en código; detalle en `Revision-risp.md` §18).
- `/usr/local/bin/`: solo `speedtest` (2 613 400 B).
- `/etc/local.d/`: README + `Risp-red.start` (md5 idéntico al repo).

### Arranque / red
- Runlevel `default`: acpid, crond, dnsmasq, local, ntpd, sshd, unbound. No hay
  servicio `pppoe` ni `mwan-agent`; `wg-quick` existe pero está **stopped** (wg0
  sube con la stanza `auto wg0` + `pre-up wg-quick up wg0` de
  `/etc/network/interfaces`).
- Puertos: `:80` y `:8081` (Risp), `:22` sshd, `:53` unbound (tcp+udp),
  `:51820/udp` wireguard, `:67/udp` dnsmasq (br0). Nada más: `:8080` nunca
  existió, `:5353` es dnsmasq `port=0` y `:9001` era de un daemon externo retirado.

### Referencia heredada
- **ÚNICA ruta heredada que queda en config viva**: la URL literal
  `/zpot-coa/sessions.php` del `coa_poll_url` — está **EN USO** (endpoint real
  del hub 161.97.67.63) y funciona: "identificador heredado EN USO, no renombrar
  sin migrar el endpoint". Todo lo demás de versiones anteriores ya fue eliminado
  o corregido el 2026-09-26 (registro en `CHANGELOG.md` / `Revision-risp.md` §18).

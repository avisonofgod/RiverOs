# Revisión técnica completa — Risp (NASRADIUS)

Documento vivo. Se amplía por pasadas; cada sección declara su estado y su fecha.
Última pasada: 2026-09-25 (v6) · alcance: cierres H1–H3/H5/H8/H9, limpieza de restos Zpot y
servicios innecesarios (9.0), H13 desplegado (restart nativo de PPPoE) y H14 cerrado, más la
**sincronización completa del repo con la realidad** (§12: 47 archivos de docs alineados).

---

## 1. Cabecera

| Campo | Valor |
|---|---|
| Documento | Revision-risp.md (raíz del repo) |
| Versión doc | v6 (sexta pasada: repo sincronizado con la realidad verificada) |
| Fecha de pasada | 2026-09-22 18:0x–18:3x UTC |
| Autor | Revisión asistida (Hermes, perfil risp) |
| Repo / commit | /root/Risp · HEAD d0185eb (rama main) |
| Host revisado | Alpine 3.23.5, kernel 6.18.38-0-lts, 10.7.0.5 (wg) / 192.168.2.102 (eth0) |
| Binario medido | /root/Risp/target/release/Risp, 3 474 544 B, build 2026-09-15 03:11 |
| Modo | SOLO LECTURA (no se modificó ningún componente del sistema) |

Ruta de acceso usada: WireGuard 10.7.0.5 (handshake activo con hub 95.111.238.114:51820).

> NOTA (2026-12-16): la gestión pasó a **wg1 10.7.0.16/32 -> hub 161.97.67.63:51820**;
> wg0 quedó DESHABILITADA (dummy 10.8.0.3/24). Ver §21.

---

## 2. Resumen ejecutivo

- El sistema está OPERATIVO y enroutando: 2 WAN con MWAN round-robin 50/50, 32 sesiones
  PPPoE activas, PPPoE-server arriba, WireGuard arriba, nftables aplicado.
- Los 41 endpoints GET probados en vivo responden 200 (0 fallos). Portal hotspot responde.
- 3 hallazgos accionables de severidad media/baja (H1, H2, H4) y 5 pendientes de verificación.
- Nada crítico: no se detectó corrupción de config, caída de servicio ni fuga de datos hacia
  el exterior. El único riesgo de exposición es local (archivos .bak 0644, H2).
- Pendiente estructural: documentar handlers largos (hotspot.rs 3 545 LOC, mwan.rs 1 235 LOC)
  y cerrar la matriz endpoint→UI (H8).

---

## 3. Índice de estado por componente

| Componente | Estado | Último check |
|---|---|---|
| Dashboard (SPA + 3 endpoints) | VERIFICADO | 2026-09-22 |
| Interfaces (+MWAN) | VERIFICADO | 2026-09-22 |
| IP (7 tabs) | VERIFICADO | 2026-09-22 |
| WireGuard | VERIFICADO | 2026-09-22 |
| PPP (5 tabs) | VERIFICADO | 2026-09-22 |
| Hotspot (6 tabs) | VERIFICADO | 2026-09-22 |
| RADIUS (servers) | VERIFICADO | 2026-09-22 |
| Firewall | VERIFICADO | 2026-09-22 |
| Bridge (3 tabs) | VERIFICADO | 2026-09-22 |
| System (11 tabs) | PARCIAL | 2026-09-22 |
| Portal hotspot (:80) | PARCIAL | 2026-09-22 |
| Handlers backend (21) | PARCIAL | 2026-09-22 |

Criterio: VERIFICADO = inventario + prueba en vivo; PARCIAL = inventario completo, falta
prueba funcional de alguna rama; PENDIENTE = aún sin revisar.

---

## 4. Componentes por dock

### 4.1 Dashboard — VERIFICADO
- Identificación: dock `dashboard`; página static/pages/dashboard.html (67 LOC); url `/`.
- Endpoints: /api/ppp/active (src/main.rs:323), /api/mwan/status (L342),
  /api/hotspot/active (L353); SPA raíz handle_root L223 / handle_risp L251.
- Verificado: los 3 GET = 200. mwan/status: mode round-robin, distribution 50/50,
  total_unique=74 flujos, wan1/wan2 status=up.
- Hallazgos: el dock muestra "Flujos" (total_unique) — coherente con conntrack.
- Pendiente: refresco automático (intervalos de lp()/live-data) sin medir en esta pasada.

### 4.2 Interfaces (incluye MWAN) — VERIFICADO
- Identificación: dock `interfaces`; static/pages/interfaces.html (568 LOC);
  tabs: list / mwan / vlans (keys confirmadas en el HTML).
- Endpoints: /api/interfaces, /api/vlans, /api/vlans/delete, /api/vlans/title,
  /api/mwan/status, /api/mwan/config, /api/system/speedtest (POST).
- Handler: src/handlers/interfaces.rs (746 LOC), src/handlers/mwan.rs (1 235 LOC).
- Verificado en vivo: /api/interfaces 200 (1605 B; incluye lo, eth0..eth3, br0, br0.881, wg0,
  ppp0-ppp29, ifb_ppp*), /api/vlans 200 (br0.881 ip 192.168.20.1, parent br0),
  /api/mwan/status 200 (wan1 eth0 192.168.2.102 gw .2.1 table 10 mark 1; wan2 eth1
  192.168.3.105 gw .3.1 table 20 mark 2; ip rules 1401/1402).
- Runtime: `nft list table inet mwan` → prerouting numgen random mod 100 map {0-49:0x1,
  50-99:0x2}, ct mark, masquerade por mark en postrouting. Conntrack 66 qdisc HTB totales.
- Hallazgo H5-b (bajo): nodos de MWAN dependen de marcas 1/2 fijas por interfaz — al
  reordenar WAN en config hay que revalidar marks/ip rules; verificar que la UI lo impida.
- Pendiente: prueba de failover real (bajar eth1 y medir) — NO ejecutada (mutación).

### 4.3 IP — VERIFICADO
- Identificación: dock `ip`; static/pages/ip.html (731 LOC);
  tabs: addresses / arp / dhcp / dns / pools / remote / routes.
- Endpoints: /api/ip-addresses, DELETE /api/ip-addresses/:ifname/:addr, /api/routes,
  /api/routes/delete, /api/arp, /api/dhcp-leases, /api/pools, /api/pools/update,
  /api/ip/remote (GET+POST, mismo path → handler ppp::remote_get / remote_set).
- Verificado en vivo: todos 200. /api/routes formato {"routes":[{raw:...}]};
  /api/arp 6722 B; /api/dhcp-leases 11 871 B (lease br0 5h); /api/pools 93 B;
  /api/ip/remote {"ip":"","port":8082}. (/api/dns se eliminó el 2026-09-29: la UI DNS se sustituyó por AdFiltro.)
- H8-a (ACLARADO 2026-09-22, no es defecto de datos): /api/ip/remote devuelve ip vacía por
  diseño — es el ACCESO REMOTO a un CPE: DNAT de un puerto del servidor hacia <ip>:80 del
  equipo del cliente (estado en /tmp/Risp-remote.txt, comment nft "Risp-remote"). IP vacía
  = sin acceso remoto configurado; la IP se especifica desde la UI.
  Detalle verificado en ppp.rs: REMOTE_IP_FILE L886, REMOTE_PORT L887 = 8082 (constante),
  regla DNAT con iifname {wg0, eth1} L936, cleanup por comment "Risp-remote" L939.
  PENDIENTE menor: 8082 sigue hardcodeado (regla NADA hardcodeado) → mover a /etc/Risp/*.json.
- Pendiente: POST /api/pools/update y DELETE /api/ip-addresses no probados (no mutar).

### 4.4 WireGuard — VERIFICADO
- Identificación: dock `wireguard`; static/pages/wireguard.html (214 LOC); tabs: ifaces / peers.
- Endpoints: /api/wireguard/interfaces, /api/wireguard/peers/:name, peers/add, peers/delete.
- Handler: src/handlers/wireguard.rs (487 LOC).
- Verificado: interfaces 200 (wg0, public_key …), peers/wg0 200 (allowed_ips 10.7.0.0/24,
  endpoint 95.111.238.114:51820). Runtime `wg show`: handshake 5 s, transfer
  218 KiB rx / 641 KiB tx → túnel sano.
- Config: /etc/Risp/wg-peers-wg0.json (208 B, 0600).
- Nota: rc-service wg-quick = stopped y aun así wg0 está UP → el túnel lo gestiona Risp
  (ver H4, doble gestión).
- Pendiente: peers/add y peers/delete no ejecutados (mutación).

### 4.5 PPP — VERIFICADO
- Identificación: dock `ppp`; static/pages/ppp.html (656 LOC);
  tabs: active / secrets / logs / radius / server.
- Endpoints: /api/ppp/active, /api/ppp/secrets, secrets/disconnect, secrets/delete,
  secrets/order, /api/ppp/logs, /api/ppp/logs/auth, /api/ppp/radius, radius/apply,
  radius/status, server/status, server/start, server/stop,
  + /api/ppp/qos/radius (POST) y /api/ppp/qos/cleanup (POST).
- Handlers: ppp.rs (1 042 LOC), ppp_radius.rs (251). (ppp_watchdog.rs retirado 2026-12-16.)
- Verificado en vivo: 32 sesiones activas (ppp0…ppp29 y huecos), planes 4M/5M y 1M/2M
  vía VSA (log [RADIUS-VSA] raw="1M/4M 2M/5M"), pppoe-server running (pid 3276),
  /api/ppp/secrets 4 861 B, logs y logs/auth 200.
- Runtime: `pppd` 25 procesos + pppoe-server, 24–32 ifaces ppp (1:1 con sesiones).
  QoS real: `tc class show dev ifb_ppp1` → class 1:1049 rate 1Mbit ceil 2Mbit (plan subida);
  Sent 94 MB, dropped 800, overlimits 5 382 (H10: normal en HTB, sin impacto medido).
- /etc/ppp/pppoe-server-options: require-mschap-v2, lcp-echo-interval 5 / failure 3,
  ms-dns 192.168.20.1 + 8.8.8.8, plugin radius.so + radattr.so.
- Watchdog nativo ppp_watchdog.rs: RETIRADO 2026-12-16 (D1, H30 cerrado).
- H1 (CERRADO 2026-09-22 — no es incidencia): 40H@MarcelinaC es un CLIENTE DADO DE BAJA
  (confirmado por el operador). El loop de "failed CHAP authentication" (18 eventos,
  uno cada ~33 s, con PADT) es el CPE del ex-cliente reintentando con credencial ya
  inválida: el router hace lo correcto (rechaza). Sin acción en el router.
  Opcional (hub): eliminar/deshabilitar el usuario en el panel para cortar el ruido y
  ahorrar reintentos; alternativa local: filtrar la MAC del CPE en el bridge.
- Hallazgo H6 (BAJO): /api/ppp/radius devuelve accounting:false, pero el log muestra
  [ACCT] acc-stop enviado a 161.97.67.63:1813 → revisar coherencia del flag.
- Pendiente: server/stop-start y secrets/order sin probar (mutación).

### 4.6 Hotspot — VERIFICADO
- Identificación: dock `hotspot`; static/pages/hotspot.html (660 LOC);
  tabs: active / server / bypass / ib / cookies / logs.
- Handler: src/handlers/hotspot.rs (3 545 LOC → el más grande del proyecto).
- Endpoints: /api/hotspot/{server,active,walled-garden,bypass,controladores,ip-bindings,
  logs,cookies} + delete de walled-garden, ip-bindings, cookies + POST
  /hotspot/portal/disconnect (admin).
- Verificado: todos 200. server: coa_enabled true, coa_mode "poll", gw 192.168.10.1,
  iface br0, idle_timeout 600, radius 161.97.67.63:1812, rate_limit "1M/2M 2M/3M",
  rt_idle_s 15, rt_sample_s 2, shared_users 1, wg_ip 10.7.0.5, html_dir /root/Risp/static/hotspot.
  cookies 11 595 B, active 2 209 B, logs 5 396 B ([COA-POLL] 10 sids, 10 ips).
- nft: set hotspot_auth timeout 1d con elementos concat IP.MAC (bypass 24 h).
  Cadena forward con drops explícitos: acceso a 10.7.0.0/24 y 192.168.20.0/24 desde br0,
  ppp*↔ppp* y ppp*→10.7.0.0/24/192.168.10.0/24 (aislamiento correcto).
- CoA polling: spawn_coa_polling() en hotspot.rs L3453; si coa_poll_url vacío → inactivo (L3461).
- H5 (CERRADO 2026-09-22 — el que está en funcionamiento es BYPASS):
  * Código: hotspot.rs L1740–1744 documenta la unificación (walled-garden.json +
    controladores.json → UNA lista bypass-ips.json, L1746) y L1950–1952 declara
    walled_garden_list() como wrapper COMPAT que devuelve load_bypass().
  * Por eso ambos endpoints devuelven lo mismo: no hay dos fuentes, el "walled garden"
    es un alias de compatibilidad sobre bypass. No estaba huérfano: es un wrapper vivo.
  * Verificado en runtime: nft forward con 9 reglas comment "Risp-bypass"
    (p.ej. 54.243.197.97 sin puertos; 208.80.154.224 tcp 80,443) + 2 marcas
    "# Risp-bypass" en /etc/dnsmasq.conf → todo se aplica desde bypass-ips.json.
  * HUÉRFANO REAL eliminado: walled-garden.json.legacy-20260911 (ningún código lo lee).
  * PENDIENTE: controladores.json (1014 B, formato viejo) tampoco lo lee ningún código
    (solo existe la API de compat /api/hotspot/controladores) → candidato a eliminar.
- H8-b (CERRADO 2026-09-22 — endpoints huérfanos ELIMINADOS):
  * Borrados de main.rs (rutas) y de hotspot.rs (handlers):
    `/api/hotspot/controladores` (GET+POST) y `/api/hotspot/walled-garden/delete`.
    Verificado antes de borrar: 0 referencias en static/pages, scripts/, hooks
    (/etc/ppp/ip-up, ip-down), /etc/local.d, crontabs y /etc/periodic de Alpine.
  * NO son huérfanos (se conservan): `/api/ppp/qos/radius` y `/api/ppp/qos/cleanup`
    los llaman los hooks de pppd `/etc/ppp/ip-up` (qos/radius) y `/etc/ppp/ip-down`
    (qos/cleanup) + scripts/ip-up y scripts/ip-down del repo + ppp_radius.rs:241.
    No aparecen en la UI a propósito: son la vía de aplicación de QoS por sesión.
  * Se conserva `/api/hotspot/walled-garden` (GET list + POST add) como wrapper de
    compatibilidad documentado en el propio código (hotspot.rs L1773+).
  * Efecto: rutas 83 → 81 (69 con prefijo /api/).
  * Verificación post-deploy (Alpine, PID 19178 nuevo): `/api/hotspot/controladores`,
    `/api/hotspot/walled-garden/delete` y `/api/noexiste123` devuelven 200 con HTML del
    SPA (fallback), es decir: la ruta ya NO existe y cae al catch-all → de ahí el H12.
    Los conservados siguen OK (bypass/walled-garden/ip-bindings/server 200 JSON) y
    `/api/ppp/qos/radius` + `/api/ppp/qos/cleanup` responden 405 en GET (existen como POST).
    Servicios: admin 200, portal 200, 32 ifaces = 32 sesiones PPP, dnsmasq started.
- H9 (CERRADO 2026-09-22 — código + runtime): zlog! ahora prefija cada línea con fecha-hora
  UTC "[YYYY-MM-DD HH:MM:SS] " (hotspot.rs macro L19–30, helper log_ts() + civil_from_days,
  sin dependencias nuevas; Alpine corre en UTC → coincide con `date`).
  Verificación en vivo (Alpine, tras rebuild+restart): líneas nuevas con prefijo
  "[2026-09-24 15:03:16] …"; el contador de líneas SIN prefijo quedó congelado
  (25 279 antes y después de 20 s de tráfico) → todo lo nuevo se escribe prefijado.
- Pendiente: medir /api/hotspot/active con conteo fiable (el conteo por grep de esta pasada
  dio 0 frente a 2 209 B de payload → medición no concluyente, repetir).
- Pendiente: flujo portal completo (login/auth/logout) no ejercitado (requiere credenciales).

### 4.7 RADIUS (servers) — VERIFICADO
- Identificación: dock `radius`; static/pages/radius-servers.html (112 LOC).
- Endpoints: /api/radius/servers (handler radius.rs, 175 LOC).
- Verificado: 200 → 1 servidor: name radius-main, ip 161.97.67.63, authPort 1812,
  acctPort 1813, timeout 6, retries 2, status up, secret enmascarado en esta pasada.
- Config: /etc/Risp/radius-servers.json (211 B, 0600).
- Nota conocida (memoria operativa): el hub responde autenticación pero NO
  Accounting-Response (1813); sí registra sesiones. No esperar respuesta de acct.
- Pendiente: comportamiento con 2 servidores (failover) sin probar.

### 4.8 Firewall — VERIFICADO
- Identificación: dock `firewall`; static/pages/firewall.html (323 LOC); tab: nftables.
- Endpoints: /api/firewall/{nat,filter,mangle,sets} + rule, rule/move-to, filter/delete.
- Handler: src/handlers/firewall.rs (479 LOC).
- Verificado: los 4 GET = 200. nat: chains hotspot/prerouting + hotspot/postrouting;
  filter: incluye hotspot/prerouting, postrouting, forward; mangle: mwan/prerouting,
  mwan/postrouting; sets: hotspot_auth con expires por elemento.
- Runtime: `nft list tables` → solo inet hotspot e inet mwan (nada fuera de Risp).
- Pendiente: create_nft_rule / move-to / delete no ejecutados (mutación).

### 4.9 Bridge — VERIFICADO
- Identificación: dock `bridge`; static/pages/bridge.html (454 LOC); tabs: bridges / ports / vlans.
- Endpoints: /api/bridges, /api/bridges/delete, /api/bridge/ports,
  /api/bridge/ports/configure, /api/bridge/ports/add.
- Handlers: bridges.rs (330 LOC) + vlans.rs (8 LOC, delega).
- Verificado: /api/bridges 200 (br0 con puertos eth2/eth3 state up y br0.881),
  /api/bridge/ports 200 (eth2/eth3/br0 con vlans[]), /api/vlans 200 (br0.881).
- Pendiente: port_add/configure/delete sin probar (mutación).

### 4.10 System — PARCIAL
- Identificación: dock `system`; static/pages/system.html (521 LOC);
  tabs: general / architecture / cpu / cpu-cores / kernel / time / timezone / users /
  files / logs / scheduler / scripts.
- Endpoints: /api/system, /api/system/{logs,scripts,scheduler,files,export,import,
  files/hotspot/download,files/hotspot/upload}, /api/command (POST), speedtest (POST).
- Handler: system.rs (648 LOC) + command.rs (725 LOC).
- Verificado: 200 en system (x86_64, Intel N100, 4 cores, disco 120.7 GB total /
  2.8 GB usados / 111.6 GB libres, lista de 12 JSON de /etc/Risp), logs (9 888 B),
  scripts (2: reboot-alpine.sh, Risp-watchdog.sh; verify-after-reboot.sh eliminado 2026-09-25,
  ver §13),
  scheduler (15min, hourly, daily, weekly, monthly, Risp-watchdog),
  files (12 entradas), export (27 027 B con todos los componentes en JSON).
- Pendiente: /api/command (ejecuta comandos arbitrarios → superficie sensible; revisar
  control de acceso), import/upload de archivos hotspot, y speedtest (no ejecutado).

---

## 5. Navegación SPA (transversal)

- Estructura: static/app.js (489 LOC, 21 KB) define PAGES = 10 docks con UN item cada uno
  (app.js L31–42); menú fusionado por página, con tabs vía renderSubnavTabs (L50) y
  funciones renderSubnav{Interface…} por página.
- Páginas: static/pages/*.html = 10 archivos, 4 306 LOC totales.
- Navegación: sw(key) para docks (L74), lp(url) para subpáginas (L169); cache de API
  apiFetch con TTL 3 s (L14–27).
- Tabs por dock (confirmadas en HTML): bridge 3, firewall 1, hotspot 6,
  interfaces 3, ip 7, ppp 5, system 12, wireguard 2, dashboard 1, radius 1.
- Pendiente: inventario de styles/ y components/ (contenido no revisado en esta pasada);
  y comportamiento móvil (media queries).

## 6. Integraciones externas (transversal)

- Hub RADIUS: 161.97.67.63 (auth 1812, acct 1813) — status up. Sin FreeRADIUS local
  (rc-service no existe; no hay proceso radiusd) → todo el AAA va al hub.
- CoA: modo poll a http://161.97.67.63/zpot-coa/sessions.php; verificado 200 al consultar.
  Errores [COA-POLL] error consultando… solo 2 y de arranque (líneas 28 y 51) → transitorio.
- WAN/ISP: eth0 gw 192.168.2.1, eth1 gw 192.168.3.1; default via 192.168.2.1 dev eth0
  metric 1 onlink (tabla main); MWAN round-robin.
- WireGuard: **hoy (2026-12-16) wg1 10.7.0.16/32 ↔ hub 161.97.67.63:51820** (PSK,
  AllowedIPs 10.7.0.0/24, keepalive 25, fwmark 0x1); wg0 deshabilitada. Ver §21.
- PPPoE: 32 sesiones, pool 192.168.20.x desde /etc/Risp/ppp-radius.json.

## 7. Seguridad (transversal)

- Puertos en escucha (Alpine): 8081 (admin SPA, 0.0.0.0), 80 (portal), 22 (ssh),
  53 (dnsmasq), 5353 (127.0.0.1 y 192.168.10.1), 9001 (ver H3).
- /etc/Risp/*.json activos: 0600 root (correcto).
- H2 (CERRADO 2026-09-22): los .bak-* (0644, world-readable, con radius_secret) fueron
  ELIMINADOS de /etc/Risp. Copia de seguridad previa en
  /root/etc-Risp-bak-20260922.tar.gz (2399 B, 0600) por si hiciera falta revertir.
  /etc/Risp queda con 12 .json, todos 0600. Causa raíz corregida en código:
  los backups se creaban con std::fs::copy, que hereda permisos del origen
  (ppp_radius.rs backup_file L84+ y system.rs import_config L562+) → ahora se fuerza
  0600 en el .bak recién creado (PermissionsExt::from_mode), así no reaparece el problema.
- H3 (CERRADO 2026-09-22 — mwan-agent RETIRADO):
  Identificación previa: el :9001 lo servía mwan-agent, demonio OpenRC
  (/etc/init.d/mwan-agent + /usr/local/bin/mwan-agent, 9.6 MB, build 2026-07-20),
  activo en el runlevel default, HTTP sin auth en 0.0.0.0:9001, con datos
  DESACTUALIZADOS (wan1 gateway 192.168.1.1 vs real 192.168.2.1; wan2 gateway vacío)
  y 0 referencias desde Risp (src/ y static/). El MWAN real es nativo:
  mwan.rs + nft inet mwan + ip rules 1401/1402, y Risp-red.start L24 re-aplica por su
  cuenta las rutas de las tablas wan1/wan2.
  Acción aplicada: `rc-service mwan-agent stop`; `rc-update del mwan-agent default`;
  binario y /etc/init.d/mwan-agent eliminados (respaldo
  /root/mwan-agent-retirado-20260922.tar.gz, 5.1 MB, 0600).
  Verificación posterior: :9001 CERRADO (0 listeners), ip rules 1401/1402 intactas,
  tablas wan1/wan2 con su default, /api/mwan/status OK, ping 8.8.8.8 del router OK,
  32 sesiones PPP activas intactas.
- Repo: secretos saneados en el commit del 2026-09-22 (revisión de repo, ya depurada del árbol).
- Pendiente: control de acceso de /api/command (ejecución de comandos) y de /api/system/export
  (volcado de toda la config).

## 8. Hallazgos consolidados

| ID | Sev. | Componente | Hallazgo | Acción |
|---|---|---|---|---|
| H1 | CERRADO | PPP | 40H@MarcelinaC en loop CHAP | Cliente dado de baja: rechazo correcto, sin acción local |
| H2 | CERRADO | Seguridad | .bak 0644 con secretos | Eliminados + causa raíz (0600 en código) |
| H4 | CERRADO | Arranque | pppoe "crashed" y wg-quick "stopped" con los servicios vivos vía Risp | Servicio pppoe OpenRC retirado; gestión 100% en Risp (ver 9.0.4/9.0.7) |
| H5 | CERRADO | Hotspot | Fuente única = bypass-ips.json; walled-garden es wrapper compat | legacy borrado; controladores.json pendiente |
| H3 | CERRADO | Seguridad | :9001 = mwan-agent (daemon viejo, datos stale, sin uso por Risp) | RETIRADO: stop + rc-update del + binario/init fuera |
| H6 | Baja | PPP/RADIUS | accounting:false en config pero se envían [ACCT] | Revisar flag |
| H8 | CERRADO | API/UI | /api/ip/remote = acceso remoto a CPE (DNAT 8082 → CPE:80); controladores + walled-garden/delete huérfanos | Endpoints borrados; qos/* NO huérfanos (hooks pppd); 8082 pendiente de mover a JSON |
| H9 | CERRADO | Logs | /tmp/Risp.log sin timestamps | Prefijo "[YYYY-MM-DD HH:MM:SS] UTC" implementado |
| H10 | Baja | QoS | drops 800 / overlimits 5 382 en ifb_ppp1 | Vigilar; normal en HTB |
| H11 | Info | MWAN | load average ~3.0 en 4 cores (N100) | Vigilar tendencia |
| H12 | Baja | API | Rutas /api inexistentes devuelven 200 + HTML (fallback SPA), no 404 | Añadir 404 JSON para prefijo /api en el fallback |
| H13 | CERRADO* | PPPoE/Arranque | init Zpot (pool de /etc/zpot inexistente) y restart podía dejar 2 masters | restart NATIVO + servicio OpenRC retirado. *Al retirarlo se perdió su `start_pre` (mknod /dev/ppp) → ver H18, ya corregido |
| H18 | CRÍTICO → CORREGIDO | PPPoE/Arranque | Tras el reinicio real de 20:45 faltaba `/dev/ppp` (lo creaba el init OpenRC retirado en H13) → pppd moría al instante → **0 sesiones PPPoE durante 39 min** | Arreglado por doble vía: `Risp-red.start` + `pppoe_start()` crean `/dev/ppp`; node creado a mano y PPPoE restablecido (29 sesiones). Ver §13.2 |
| H19 | Media | Operación | `Risp-watchdog.sh` estaba en `/usr/local/bin` con modo **644** → cron no podía ejecutarlo: **nunca corrió** (el "0 intervenciones" no era seguridad, era inejecución) | +x en repo (git) + instalado 755; prueba real: matar Risp → relanzado en 10 s con log `Risp CAIDO`/`relanzado OK` |
| H20 | RIESGO ACEPTADO | Operación | Sin watchdog externo (retirado 2026-09-25 por decisión del operador): si Risp muere o se cuelga NO se recupera solo → portal :80 y admin :8081 caídos hasta acción manual, y los clientes hotspot pierden la sesión en RAM (el PPP no se ve afectado) | Riesgo aceptado explícitamente. NO hay respaldo en Alpine (los `.tar.gz` se eliminaron en la limpieza del 2026-09-25): para restaurar, recuperar el script del historial git → `git show 6d19b41:scripts/Risp-watchdog.sh` a `/usr/local/bin` (755) + cron `* * * * *`. Contradice la regla previa "Alpine a km: recuperación SOLO automática, NUNCA desactivar" |
| H21 | CERRADO | Scheduler | Las 5 tareas (15min, hourly, daily, weekly, monthly) eran `run-parts /etc/periodic/<dir>` y esos directorios están VACÍOS → no ejecutaban nada | ELIMINADAS del crontab (2026-09-25). El panel muestra `[]`. **Principio**: cada entrada del scheduler se crea solo si un script la necesita |
| H22 | CERRADO | System→Users | La pestaña listaba TODO `/etc/passwd` (cuentas de sistema incluidas) sin dato de contraseña | CERRADO 2026-09-25 a pedido: muestra SOLO cuentas con **shell de login válido** (excluye `nologin|false|sync|shutdown|halt|poweroff|reboot`) y añade columna **Password** con el estado leído de `/etc/shadow` (`definida` \| `sin password` \| `bloqueada` \| `deshabilitada` \| `desconocida`), con color; NUNCA se expone el hash. Verificado en vivo: hoy la tabla muestra sólo `root` (password `definida`) |
| H23 | Cerrado | System→Logs | La pestaña mostraba `tail` de `/var/log/messages` filtrado por `pppd|pppoe|Risp|watchdog` → se solapaba con PPP→Logs (y el PPP/Hotspot ya tienen pestaña propia) | REORIENTADA (no eliminada): ahora es el syslog del sistema excluyendo el ruido de PPP/hotspot (kernel, dnsmasq, unbound, cron, sshd, Risp, errores), etiqueta "Logs sistema" |
| H24 | Cerrado | UI logs | Las 3 vistas de logs tenían estilos distintos (System 1 columna sin hora; PPP con columna "Time" fija en "—"; Hotspot sin cabecera de hora) | UNIFICADAS 2026-09-25 al mismo estilo de tabla `Hora | Mensaje`, con helper compartido `window.logSplit` (app.js) que separa el prefijo de hora de syslog (`Sep 25 23:06:43`) y de Risp.log (`[2026-09-25 21:23:02]`), resaltado de errores y botón Refresh en las tres |
| H14 | CERRADO | DNS | dnsmasq servía DNS en 5353 sin upstreams (inutil) mientras los clientes usan unbound:53 | `port=0` aplicado y verificado (0 sockets 5353, DHCP y DNS de clientes intactos) |
| H15 | Baja | Operación | `Risp-watchdog.sh` no deja log durable ni contador (solo `logger`→syslog, con rotación agresiva); 0 intervenciones registradas | Añadir `/var/log/Risp-watchdog.log` al actuar + heartbeat diario opcional (pendiente de aprobación, §13.1) |
| H25 | CERRADO (CRÍTICO) | Hotspot | La cookie `base64(user:mac)` se partía por `':'` cuando la MAC ya trae 5 dos-puntos → `mac="de"` con `split`, `mac="7b"` con `rsplit_once` → **el reauth por cookie NUNCA validaba** (bug latente desde 2026-08-04) | `hotspot::split_cookie_token()` (parte por los últimos 6 campos, soporta user con `:`/`@`) aplicado en `auto_reconnect_from_cookie`, `portal_root` y el guard CSRF de logout. Verificado en vivo con cliente simulado: `no-existe-server-side` y `radius-rechazo` con user/MAC correctos. Ver §19 |
| H26 | CERRADO | Hotspot | Sin traza de los accesos por cookie (el éxito aparecía de rebote, los rechazos no se registraban, y `mac-no-coincide` en `portal_root` no logueaba nada) | Logs canónicos `[HOTSPOT-COOKIE] reauth ok/fallo user=… mac=… ip=… motivo=…` + `COOKIE` en el filtro de Hotspot→Logs; tabla de diagnóstico en `docs/hotspot-connection-logic.md` |
| H27 | CERRADO | Hotspot/Cookies | Se acumulaba **una cookie por (usuario, MAC)**: con MAC aleatoria privada (Android/iOS: `2a:`, `4a:`, `42:`, `aa:`, `9e:`, `d6:`…) un cliente generaba 4-5 cookies y el panel mostraba "varias cookies con el mismo usuario" (76 cookies / 51 usuarios / 17 con más de una) | `save_cookie_entry()` poda las cookies del usuario al tope vigente (ver H28). Purga inicial aplicada: 76 → 52, 0 duplicados. **OJO**: la alternancia entre 2 equipos del mismo usuario NO la causa la cookie sino `shared_users` (ver §19.6) |
| H28 | CERRADO | Hotspot/Cookies | El tope de cookies por usuario estaba fijado en 1 en código, desconectado de `shared_users` | El tope **sigue a `shared_users`** (Hotspot→Server): 1→1 cookie, 2→2, 3→3, 0=sin tope. Al guardar la config se aplica `prune_cookies_to_limit()` (bajar el valor poda lo ya guardado; subirlo no borra nada). Verificado en vivo: con 2, 7PYW mantiene **2 sesiones y 2 cookies** y **0 expulsiones**; al volver a 1, `[COOKIE] Poda por shared_users=1: 53 -> 52`. Dejado en **1** por decisión del operador. Ver §19.7 |
| H29 | CERRADO | Observabilidad PPP | Las trazas de QoS de PPP (`[PPP-QOS]`, `[PPP-RADIUS-QOS]`, `[PPP-CLEANUP]`) se emitían con `eprintln!` → stderr, y Risp arranca con `> /dev/null 2>&1`, así que **se perdían**: no se podía auditar qué QoS se aplicó a cada cliente | Pasan a `zlog!` (stderr + `/tmp/Risp.log` con fecha) y la pestaña **PPP → Logs** (`/api/ppp/logs`) ahora incluye las líneas nativas `[PPP-…]` (últimas 40) junto a las de `pppd`/`pppoe-server`. Verificado re-aplicando el QoS de `CiroCampos@Hu@ppp0` (idempotente): `[PPP-RADIUS-QOS] … raw=1M/4M 2M/5M -> up=1M down=4M ceil_up=2M ceil_down=5M` y el tc sin cambios (up 1M/2M, down 4M/5M) |
| H30 | CERRADO 2026-12-16 | Operación PPP | El watchdog nativo de PPP zombies (`ppp_watchdog.rs`, task tokio cada 120 s) **nunca ha tenido que actuar**: 116 evaluaciones y **0 acciones** en 32 h de log (0 también en el syslog histórico) | Marcado para monitoreo con criterio objetivo: contadores tomados del propio log (`evaluaciones` / `acciones` / `última acción`), **resumen cada 12 h en `/tmp/Risp.log`**, endpoint `GET /api/ppp/watchdog` y línea en **PPP → Server**. **RETIRADO el 2026-12-16 (D1)**: 408 evaluaciones y 0 acciones en la ventana; fuera modulo `ppp_watchdog.rs`, route, bloque UI `wdStats` y la rama `count_cron_runs`; la limpieza de ifaces PPP queda en el hook `/etc/ppp/ip-down` (0 huerfanos, 30/30 pppd-iface). Aceptado: iface huerfana solo si pppd muere sin ip-down (0 casos desde 2026-08). Commit del retiro: ver bitacora v24 |
| H31 | OBSERVACIÓN | Hotspot/Cookies | 76 fallos de reauth por cookie vs 95 OK en 32 h: **69 son `no-existe-server-side`**, es decir el 2º equipo del mismo usuario cuya cookie se poda por `shared_users=1` (y 6 `mac-no-coincide`, 1 de la prueba). Son la consecuencia esperada del límite, no un fallo del reauth | Decisión ya tomada: dejar `shared_users=1`. Con `shared_users=2` esos 69 pasan a `reauth ok` (verificado en H28). Vigilar si crecen |
| H32 | CERRADO | Logs | El log se llenaba con el accounting: **39 452 líneas `[ACCT]`** (2 por paquete: "acc-x sent to …" + "sent N bytes") y sin tipo explícito, ≈14,5 líneas/min | CORREGIDO: **una sola línea por paquete** con tipo explícito y datos para correlacionar (`[ACCT] Interim user=TD5U ip=192.168.10.196 sid=Risp-TD5U-… -> 161.97.67.63:1813 (113B, time=13768s, rx=…, tx=…)`); **Start/Stop siempre**, **Interim 1 de cada 5** (`INTERIM_LOG_EVERY`), **errores siempre**; fuera la línea redundante. Medido tras el deploy: **6 líneas ACCT en 5 min (≈1/min, −93 %)** y el log total pasa de ≈71 a ≈14 líneas/min |
| H16 | IMPLEMENTADO (F1–F8) | AdFiltro | El filtro era **estático y global** (afectaba también a WG/LAN) | **Implementado y verificado en vivo (2026-09-29)** — doc maestro: **`docs/ADFILTRO.md`**. Módulo `handlers/adfiltro.rs` + API `/api/adfiltro/{status,blocked,config,mode,lists,domains,update}`. Filtro **solo hotspot+PPPoE** vía **unbound views**, WG/LAN **excluidos**. Aplicación **transaccional sin copias en disco** (H34): `unbound-checkconf` → swap → reload/restart → autotest, y si falla se **regenera** la config previa. Estados **opcional / forzado (+nft 53→gw y 853, solo br0/ppp\*) / off (DNS públicos)**. **D5**: PPPoE sin `8.8.8.8`. Lista base **AdAway** (6 540 zonas, RSS 52→19,7→15,5 MB). **F6**: métricas nativas de bloqueos (`log-local-actions`+`logfile`, colector cada 5 s, top-25, por segmento, truncado 32 MB) → **3 851 bloqueos reales (2 967 PPPoE / 884 hotspot / 0 "otros")**. **F7**: auto-actualización de listas cada **168 h** (task cada 30 min, próxima programada 2026-10-06 20:23 UTC). **Prueba completa opcional→forzado→off**: en cada estado, dominio de la lista BLOQUEADO en hotspot/PPPoE y RESUELVE en LAN/WG; en `off` el DNS entregado pasa a `9.9.9.9,1.1.1.1`. **F8 (2026-09-29)**: página **IP → AdFiltro** desplegada (estado, modo, DNS públicos, listas, dominios, bloqueos+auto-update) y **sustituye a IP → DNS** (H33). API completa: `/api/adfiltro/{status,blocked,config,mode,lists,domains,update}`. Bloqueos reales ya en 5 607 (1 252 hotspot / 4 355 PPPoE / **0 otros**) |
| H33 | CERRADO | UI/DNS | La subpágina **IP → DNS** (tabla de forwarders de `/etc/resolv.conf`, rutas `/api/dns`) quedó obsoleta: el DNS de los clientes se gestiona ahora desde AdFiltro | **ELIMINADA (2026-09-29)** al desplegar F8 (mismo commit): sección `sec-ip-dns`, JS `loadDNS`/`mostrarAddDNS`/`deleteDNS`, rutas `/api/dns` y handlers `dns::list`/`dns::add`. `src/handlers/dns.rs` se queda solo con `sync_dnsmasq_iface()`. Nuevo subnav de IP: Addresses · Routes · ARP · DHCP Leases · Pools · **AdFiltro** · Remote. Sin huecos: AdFiltro cubre modos, listas, dominios, DNS públicos y métricas |
| H34 | CERRADO | AdFiltro/Seguridad | El apply guardaba cada vez una **copia de seguridad en disco** (`/etc/Risp/adblock-data/rollback/`, 324 kB) y ofrecía "Restaurar copia anterior" | **ELIMINADA (2026-09-29)** tras revisarla con 4 pruebas: (T1) la copia cuesta ~0 ms y 324 kB → irrelevante; (T2) `unbound-checkconf` ya rechaza config inválida **antes** de tocar nada; (T3) el fallo típico en tiempo de ejecución (logfile inaccesible) no mata el daemon, solo lo reporta; (T4) el revert automático funcionaba pero **no garantiza recuperar el servicio** si la causa persiste. Conclusión: el estado es **regenerable** desde `adblock.json`, así que se quitan copia, revert-por-ficheros, endpoint `/restore` y botón. Ahora `aplicar_config()` guarda la config nueva, aplica y, si el autotest falla, **regenera la config previa completa** (zonas + unbound.conf + DNS entregado + nft) y devuelve el error. Además corrige un fallo real que apareció en T4: antes el fichero de config quedaba con el modo nuevo aunque el runtime hubiera revertido (desincronía config/estado); ahora config y estado siempre concuerdan. Verificado: apply normal OK (6 pasos, sin paso de copia), fallo provocado (bloqueo de DNS en loopback) → `regenerando la configuracion previa (modo=opcional)` y estado consistente; sin copias en disco, `/api/adfiltro/restore` ya no existe y el binario no contiene el paso |
| H17 | Baja | Scripts | `verify-after-reboot.sh` sin uso (nadie lo ejecuta) duplicaba checks | ELIMINADO 2026-09-25 del repo y de `/usr/local/bin` (respaldo 0600) |

## 9. Anexos

### 9.0 Despliegue y limpieza — reglas verificadas (binario nuevo, proceso nuevo, cero restos)

Regla madre: en Alpine debe haber SIEMPRE **1 binario vigente** (`target/release/Risp`
recompilado) y **1 proceso vivo de ese binario**; nunca un proceso con binario borrado
(" (deleted)"), nunca dos instancias, nunca binarios/scripts/configs de la etapa Zpot.

#### 9.0.1 Despliegue (build → proceso nuevo)
```bash
# 1) build REAL (si tarda 0.04s es cache: falta el touch)
touch src/main.rs src/handlers/<lo-que-cambiaste>.rs && cargo build --release   # >5s
# 2) binario mas reciente que el fuente
stat -c '%y %s' target/release/Risp
# 3) PID real (pgrep -x NO es fiable aqui) y binario que tiene en memoria
PID=$(ps w | grep "[R]isp" | awk '{print $1}'); readlink /proc/$PID/exe
# 4) matar el viejo y confirmar que libero el puerto
kill $PID; sleep 3; ss -ltn | grep -c 8081      # debe dar 0
# 5) arrancar el nuevo
setsid /root/Risp/target/release/Risp > /dev/null 2>&1 &   # NO `nohup ... &` por ssh suelto
sleep 4; NP=$(ps w | grep "[R]isp" | awk '{print $1}')
readlink /proc/$NP/exe                          # SIN ' (deleted)'
```
Nota: los scripts de Risp (hooks, init, watchdog) NO requieren rebuild: se copian y se
verifican con `diff` (ver 9.0.3).

#### 9.0.2 Checklist post-despliegue (todo debe cumplirse)
- [ ] `ps w | grep -c "[R]isp"` = 1 y `readlink /proc/<pid>/exe` sin " (deleted)".
- [ ] `/tmp/Risp.log`: líneas nuevas con prefijo `[YYYY-MM-DD HH:MM:SS]` y contador de
      líneas SIN prefijo congelado (`grep -vc '^\[20'`).
- [ ] `curl -o /dev/null -w '%{http_code}' localhost:8081/` = 200 y
      `localhost:80/hotspot/portal` = 200 (o 302 sin sesion).
- [ ] `ip -br link show type ppp | wc -l` == sesiones de `/api/ppp/active` (32 la última
      vez) y `pgrep -x pppd | wc -l` coherente.
- [ ] 1 master pppoe-server:
      `ps w | grep "[p]ppoe-server -I" | grep -v "pppd pty"` (NO usar `grep -v pppd` a
      secas: el master incluye `-q /usr/sbin/pppd` y el filtro lo borra → falso "0 masters").
- [ ] Sin panics: `tail -300 /tmp/Risp.log | grep -ciE 'panic|ERROR|FATAL'` = 0.
- [ ] Servicios base vivos: `dnsmasq`, `unbound`, `crond`, `sshd`, `local`.
- [ ] Ningún fichero nuevo con mtime viejo en `.bak`/`.legacy` (ver 9.0.3).

#### 9.0.3 Artefactos instalados vs repo (divergencias = restos)
Comprobar SIEMPRE con `diff` (el repo es la fuente de verdad):
```bash
cd /root/Risp/scripts
diff /etc/init.d/pppoe init.d-pppoe
diff /etc/local.d/Risp-red.start Risp-red.start
diff /etc/ppp/ip-up ip-up ; diff /etc/ppp/ip-down ip-down
diff /usr/local/bin/Risp-watchdog.sh Risp-watchdog.sh
```
Resultado 2026-09-22: divergían **/etc/init.d/pppoe** (versión Zpot que leía el pool de
`/etc/zpot/ppp-radius.json`, ruta inexistente → arrancaba con el pool por defecto) y
**/etc/local.d/Risp-red.start** (comentarios con nombres Zpot). Ambos instalados desde el
repo y re-verificados IGUAL. Efecto medido: el pool del init pasó de fallback
(.100–.199, COUNT=100) a leer el config real (.100–.200, COUNT=101).
Regla: si un script instalado diverge del repo, reinstalar (y archivar el viejo), no editarlo.
**Añadido 2026-09-25 (lección H19): `diff` NO compara permisos.** Comprobar también con
`stat -c '%a %n'` cada pareja instalado/repo: un script correcto con modo 644 en cron es
un script que NUNCA se ejecuta (fue el caso de Risp-watchdog.sh).

#### 9.0.4 Servicios: qué DEBE correr y qué no
Criterio: un demonio se mantiene solo si lo usa Risp, el sistema o un hook; si Risp ya
hace esa función de forma nativa, se retira (con respaldo y verificación).
| Servicio | Estado | Motivo |
|---|---|---|
| Risp (:8081, :80) | DEBE correr | plano de gestión + portal. Autostart por local.d; **watchdog RETIRADO 2026-09-25** → sin recuperación automática (§13/H20) |
| dnsmasq | DEBE correr | DHCP de br0 (rango 192.168.10.2–245, DNS option = 192.168.10.1) |
| unbound (:53) | DEBE correr | resolutor real de clientes (access-control 192.168/16 y 10/8) |
| crond / sshd / local / ntpd / acpid | DEBE correr | base del sistema (watchdog, acceso, hora) |
| pppoe (OpenRC) | RETIRADO 2026-09-25 | init + runlevel eliminados; el arranque lo hace /etc/local.d/Risp-red.start y el reinicio ppp::pppoe_restart_native (nativo) |
| dnsmasq DNS (5353) | RETIRADO 2026-09-25 | no-resolv y 0 upstreams = DNS inutil; clientes resuelven por unbound:53. Ahora `port=0` (solo DHCP) |
| mwan-agent | RETIRADO | daemon MWAN viejo, sin auth en 0.0.0.0:9001, datos desactualizados y 0 uso por Risp |
| wg-quick | no habilitado | el túnel lo gestiona Risp (wg0 arriba con el servicio detenido) |
| rsyncd, iperf3, conntrackd, s6/runit, nftables | no arrancados | disponibles pero innecesarios: no habilitar |

#### 9.0.5 Registro de limpieza 2026-09-22 (Alpine)
Archivos de respaldo: `/root/etc-Risp-bak-20260922.tar.gz`, `/root/mwan-agent-retirado-20260922.tar.gz`,
`/root/limpieza-20260922.tar.gz`, `/root/backup-Risp-20260830-045200/` (estado previo al renombrado).
- Retirado: daemon mwan-agent (binario + /etc/init.d/mwan-agent + runlevel) → :9001 cerrado.
- Reinstalados desde repo: /etc/init.d/pppoe, /etc/local.d/Risp-red.start.
- Eliminados: /root/zpot-rs_old_1784616676 (147 MB), /root/mwan-agent (32,6 MB de fuente Go),
  /root/zpot.log, /root/zpot.pid, /var/log/zpot.log, /var/log/zpot-reboot.log,
  /etc/init.d/pppoe.bak-20260808, /etc/init.d/pppoe.bak.poolfix,
  /etc/Risp/*.bak-* (12 archivos 0644 con secretos), /etc/Risp/walled-garden.json.legacy-20260911.
- Resultado: `ls /root | grep -i zpot` vacío, sin `.bak` en /etc/init.d, sin logs zpot.

#### 9.0.6 Pitfalls (todos verificados en producción)
- `pgrep -x <nombre>` no es fiable en este BusyBox (devolvió 0 con el proceso vivo):
  usar `ps w | grep "[p]atron"` + `readlink /proc/<pid>/exe`.
- Un binario reemplazado por `cargo` deja el proceso viejo vivo con " (deleted)": si el
  arranque nuevo no consigue el puerto, muere en silencio y parece reiniciado.
- Rutas `/api/...` inexistentes NO dan 404: caen al fallback SPA y devuelven 200 + HTML
  (H12) → para saber si una ruta existe, mirar el cuerpo (JSON vs HTML).
- `rc-service pppoe status` = crashed no significa avería: el master lo corre Risp.
- El master `pppoe-server` NO aparece si filtras `grep -v pppd`: su cmdline incluye
  `-q /usr/sbin/pppd` → filtrar con `-v "pppd pty"` (verificado: dio falso "0 masters").
- Estado verificado 2026-09-22 16:1x: master PID 3276 (`-I br0.881 -N 100 -R 192.168.20.100`),
  32 sesiones pppd/ifaces, 32 `pppoe` hijos, admin/portal 200, 0 panics.
  OJO pool: el master vivo sirve .100–.199 (arrancado el 23 con COUNT=100) mientras el config
  define .100–.200; el cambio de pool solo se aplica al reiniciar el servicio (botón del panel).

#### 9.0.7 Estado final de H13/H14 (2026-09-25)
- H13 IMPLEMENTADO Y DESPLEGADO: `ppp::pppoe_restart_native()` (para el master con el patrón
  exacto `[p]ppoe-server -I` y relanza con `pppoe_start`, pool de /etc/Risp/ppp-radius.json);
  `ppp_radius.rs` lo usa en el botón "aplicar RADIUS + reiniciar PPPoE". Servicio OpenRC pppoe
  RETIRADO en Alpine (init archivado en /root/pppoe-openrc-retirado-20260925.tar.gz 0600,
  `rc-update del pppoe default`, /etc/init.d/pppoe borrado) y `scripts/init.d-pppoe` fuera del
  repo. Runlevel default queda: acpid, crond, dnsmasq, local, ntpd, sshd, unbound.
  Verificado sin cortar servicio: `POST /api/ppp/server/start` es idempotente (mismo master
  PID, 1 solo master, 32 sesiones intactas) → la mitad "relanzar" del restart está probada.
  PENDIENTE (por diseño dropea las sesiones PPP): pulsar el restart real en ventana de
  mantenimiento y confirmar que el master vuelve con el pool del config y los CPE reconectan.
- H14 CERRADO: evidencia previa — 1 paquete unicast/20 s al 5353, `no-resolv` con 0 `server=`
  (DNS inutil) y clientes resolviendo por 192.168.10.1:53 (unbound). Aplicado `port=0`
  (respaldo /etc/dnsmasq.conf.bak-h14-20260925), `dnsmasq --test` OK, reinicio limpio.
  Después: 0 sockets en 5353, :53 sigue sirviendo, leases DHCP 80→80, portal/admin 200,
  32 sesiones PPP y wg0 intactos.

### 9.1 Conteo de API
- 81 entradas de ruta en src/main.rs (tras H8-b): 69 con prefijo /api/ (admin),
  10 del portal hotspot y 2 de la SPA (/Risp y /). No hay nesting salvo /static
  como nest_service.
- Métodos declarados (tras H8-b): 50 rutas con GET, 46 con POST, 4 con DELETE (una misma
  ruta puede declarar GET+POST, p.ej. /api/ip/remote; 1 ruta DELETE parametrizada
  /api/ip-addresses/:ifname/:addr).
- GET probados en vivo: 41 de 50 (los 41 → HTTP 200). Los 9 restantes requieren
  parámetro o mutan estado; NO ejecutados.
- POST/DELETE: documentados, NO ejecutados (revisión de solo lectura).

### 9.2 Mapa de menús (app.js L31–42)
dashboard / → dashboard · interfaces /interfaces · ip /ip · wireguard /wireguard ·
ppp /ppp · hotspot /hotspot · radius /radius/servers · firewall /firewall ·
bridge /bridge · system /system.

### 9.3 Comandos de verificación reutilizables (sin scripts residuales, van inline)
- Endpoints GET (por dock), en Alpine — un solo bloque:
  `for p in /api/interfaces /api/vlans /api/ppp/active ...; do`
  `curl -s -o /tmp/.rv -w "$p %{http_code} %{size_download}\n" localhost:8081$p; done`
- Peers WG por interfaz: `for i in $(wg show interfaces); do curl -s localhost:8081/api/wireguard/peers/$i; done`
- Portal: `curl -s -o /dev/null -w '%{http_code}\n' http://localhost:80/hotspot/portal`
- Runtime: `<cmd>`, `nft list tables`, `wg show`, `tc qdisc show`,
  `pgrep -f '[p]pppd' | wc -l`, `tail /var/log/messages`.
- Evitar bloques largos inline por SSH: pasar el script con
  `ssh root@10.7.0.5 'sh -s' < script.sh` (y borrarlo después).

### 9.4 Glosario
VSA = Vendor Specific Attribute (rate/ceil por plan) · CoA = Change of Authorization ·
ifb = interfaz virtual para shaping de subida · MWAN = multi-WAN (round-robin/failover) ·
NAS-Identifier = Risp · Pool = rango de IPs PPPoE entregadas por RADIUS.

## 10. Changelog del documento

| Fecha | Versión | Cambio |
|---|---|---|
| 2026-09-22 | v1 | Primera pasada: inventario código+menú+83 rutas, 41 GET en vivo, runtime, H1–H11 |
| 2026-09-22 | v2 | H2 cerrado (.bak eliminados + 0600 en código), H3 identificado (mwan-agent), H5 cerrado (bypass = fuente única; legacy borrado), H8 aclarado (acceso remoto a CPE, 8082 hardcodeado), H9 implementado (prefijo UTC en zlog!) |
| 2026-09-22 | v3 | H3 retirado (mwan-agent: stop, rc-update del, binario/init eliminados, :9001 cerrado, MWAN intacto), H1 cerrado (cliente dado de baja, sin acción), H8-b cerrado (borrados /api/hotspot/controladores y /api/hotspot/walled-garden/delete; confirmado que /api/ppp/qos/radius y qos/cleanup NO son huérfanos: hooks pppd ip-up/ip-down) |
| 2026-09-22 | v4 | Anexo 9.0 ampliado (regla binario/proceso nuevo, checklist post-despliegue, diff instalado-vs-repo, tabla de servicios, registro de limpieza, pitfalls, pendientes). Reinstalados /etc/init.d/pppoe y /etc/local.d/Risp-red.start desde el repo (H13: pool leído de /etc/zpot inexistente); init con pkill del master para no duplicar PPPoE. Eliminados 180 MB de restos Zpot (fuente vieja + mwan-agent Go), logs/pids zpot y .bak de init. Nuevos hallazgos H12/H13/H14 |
| 2026-09-25 | v5 | H13 desplegado: `pppoe_restart_native()` (kill exacto + relaunch con pool del config) y servicio OpenRC pppoe retirado en Alpine y repo (init archivado); verificado idempotencia de `pppoe_start` sin cortar las 32 sesiones. H14 cerrado: dnsmasq `port=0` con evidencia de 0 uso del 5353, DHCP 80 leases y resolución de clientes por unbound intactos. Riesgo WG revisado: wg0 conserva PersistentKeepalive=25 y stanza en /etc/network/interfaces → el apagón no dejó daño |
| 2026-09-25 | v6 | Repo sincronizado con la realidad (§12): snapshot `docs/REALIDAD-ALPINE-2026-09-25.md`, 47 archivos de docs alineados (puertos, arranque, PPPoE -N 101, MWAN numgen random + wan1/wan2 + rules 1401/1402, unbound/dnsmasq port=0, hub RADIUS sin FreeRADIUS local, CoA `zpot-coa` en uso, adblock legado) + `MEMENTO.md`, `scripts/interfaces.alpine` y `scripts/verify-after-reboot.sh`. Cero cambios en `src/` y `static/`; nada tocado en Alpine |
| 2026-09-25 | v7 | Auditoría de scripts (§13): `ip-up`/`ip-down` son imprescindibles (MAC `/var/run/ppp-mac-*` para el anti-zombie + única vía de QoS por sesión; `ip-down` borra la interfaz), `Risp-red.start` y `reboot-alpine.sh` necesarios, `Risp-watchdog.sh` necesario pero sin log durable (0 intervenciones registradas) y `verify-after-reboot.sh` eliminado del repo y de Alpine (no lo ejecutaba nadie). §14 adblock: medición real (80 873 zonas, RSS 53,5 MB, RAM proporcional a zonas) y pendiente UI `/system/adblock`. Verificación post-reinicio real (20:45): Risp 1 instancia, admin/portal 200, master pppoe `-N 101`, wg0 con keepalive, dnsmasq `port=0`, nft + ip rules OK |
| 2026-09-25 | v8 | **INCIDENTE H18 (crítico, 39 min sin PPPoE)**: el retiro del init OpenRC `pppoe` (H13) se llevó su `start_pre` (`mknod /dev/ppp c 108 0`); tras el reinicio real de 20:45 no existía `/dev/ppp`, pppd abortaba ("Couldn't open the /dev/ppp device") y las CPE no podían establecer sesión. Detectado al probar el watchdog (H19) y corregido: nodo creado + creación movida a `Risp-red.start` y a `pppoe_start()`; verificado con 29 sesiones PPP activas. **H19**: el watchdog llevaba **644** → cron no lo ejecutaba (nunca corrió); ahora +x/755 con log durable `/var/log/Risp-watchdog.log` (heartbeat horario + acciones) y prueba real de relanzado en 10 s |
| 2026-09-25 | v9 | **Watchdog externo RETIRADO** por decisión del operador ("el sistema no cae solo"): fuera el script de `/usr/local/bin` y su cron cada minuto; queda sólo el watchdog NATIVO de PPP (`ppp_watchdog.rs`). Registrado como H20 (riesgo aceptado: sin auto-recuperación de Risp; portal/admin caen hasta acción manual). Respaldo con script + crontab para restaurar en 1 comando. Docs operativas (README, STRUCTURE, architecture, PENDIENTES, Risp-ALPINE, backend, panel-pages-map) actualizadas |
| 2026-09-25 | v10 | Revisión de System según pedido: **Scheduler** (H21) = 5 tareas `run-parts` con directorios `/etc/periodic/*` VACÍOS → no ejecutan nada; **Users** (H22) = cuentas locales de Alpine (`/etc/passwd`: root + sistema), no clientes; **Logs** (H23) reorientado a syslog del sistema (antes se solapaba con PPP→Logs; no se elimina la pestaña, se complementa) con etiqueta "Logs sistema". Adblock: decisión cerrada = opción A (se descartan las alternativas) |
| 2026-09-25 | v11 | Scheduler VACIADO (H21 cerrado): quitadas las 5 líneas `run-parts /etc/periodic/*` (los directorios estaban vacíos) → crontab sin tareas y API `[]`; principio registrado "scheduler solo si un script lo necesita". **Logs unificados** (H24): System→Logs sistema, PPP→Logs y Hotspot→Logs usan la misma tabla `Hora | Mensaje` (helper `logSplit`, resaltado de errores, botón Refresh), verificado en el HTML servido con 53/50/80 líneas respectivamente |
| 2026-09-25 | v12 | System→Users (H22 cerrado): filtrado a cuentas con shell de login real y nueva columna **Password** (estado desde `/etc/shadow`, sin exponer el hash). Verificado: la tabla muestra sólo `root` con `definida` |
| 2026-09-25 | v13 | **Limpieza global de huérfanos y respaldos (fase 2)**: eliminados ~460 MB — `target/debug/` (450 MB, artefactos `zpot`), árbol Go del mwan-agent retirado (`cmd/`, `mwan-agent.go`, `go.mod`, `mwan-build/`, `var/log/mwan-agent.log`), `/etc/zpot.bak-20260830/`, `/root/hotspot` (copia vieja del portal), `.bak` de sistema (`Cargo.lock`, `dnsmasq.conf` ×4, `mwan.json`, `resolv.conf`, `fstab.old`, `ppp/pppoe-server-options`, `radiusclient/*`), `/etc/Risp/controladores.json` (huérfano de código), ziavi (`/root/ziavi-agent`, `ziavi-config.json`, `.ziavi/`) y TODOS los `.tar.gz` de respaldo. Verificado post: Risp 200/200, 30 sesiones PPP, `/dev/ppp`, master pppoe, wg, nft + ip rules, 115 leases, 0 panics, `/etc/Risp` con 11 JSON (sin controladores) y 0 restos `.bak`. Detalle en §15 |
| 2026-09-25 | v14 | **Depuración del repo (§16)**: eliminados 23 ficheros de documentación muerta (11 `docs/auditoria/*`, `AUDITORIA-COMPLETA`, `GUIA-AUDITORIA`, `PENDIENTES-REVISA`, `REVISION-REPO-2026-09-13`, `post-reboot-reviews`, `bugs-2026-08-03-hang`, `PORT-OPENWRT`, `developertools/` ×3, plan stale en `.hermes/plans/`); referencias cruzadas corregidas e índice de `docs/README.md` actualizado. Sistema re-revisado tras borrar `/root/backup-Risp-20260830-045200/` (§17) |
| 2026-09-26 | v15 | **Barrido PROFUNDO del sistema + limpieza de referencias muertas (§18)**: auditados cada archivo/config del sistema — QoS `tc htb` verificado en vivo sobre `ifb_pppN` (clase por cliente con rate/ceil del VSA), cabeceras obsoletas corregidas (`SOFTWAR`/`Zpot-RS` → `Generado por Risp` en radiusclient.conf, servers, pppoe-server-options, pap-secrets, unbound.conf), eliminados `/etc/zpot-vlans.json`, `/etc/zpot-ppp-profiles.json` y `/etc/zpot-ppp-secrets.json` (sin referencias en código), confirmado que `/etc/Risp-ppp-secrets.json` SÍ está en uso (`ppp.rs`), y repo/docs sincronizados con el estado real, sin referencias a elementos eliminados (única excepción: la URL funcional `/zpot-coa/` del `coa_poll_url`) |
| 2026-09-26 | v16 | El host de edición pasa a llamarse **PC local** (ya no hay VPS): README, MEMENTO, ARRANQUE, GUIA-SISTEMA, SPEEDTEST-WANS y comentarios de `wireguard.rs` actualizados; `95.111.238.114` se documenta SOLO como **hub WG** (endpoint del túnel, sin SSH). Además, **incidente de patrón de arranque**: un `nohup ... &` dentro de un comando ssh suelto dejó Risp caído ~3 min tras el rebuild; procedimiento corregido en todos los docs → lanzar con `setsid` o desde un script (`ssh 'sh -s' < f`). Verificado tras el arreglo: Risp 1 instancia (exe correcto), admin/portal 200, 31 PPP, 10 hotspot, 140 leases, wg OK, 0 panics |
| 2026-09-26 | v17 | **Proxy headless eliminado de la doc**: verificado que NO existe (nginx no instalado en la PC local, sin `/etc/nginx`, nada en :8082, `legacy/proxy.sh` ya no está en el repo). MEMENTO §17 registra la eliminación y aclara que los `8082` de la doc son el DNAT de `/api/ip/remote` (H8), no un proxy |
| 2026-09-26 | v18 | **H25 CRITICO (reauth por cookie) + H26 (logs de cookie)**: la cookie es `base64("user:mac")` con la MAC en notación `xx:xx:xx:xx:xx:xx`, así que partir por `':'` es ambiguo → `split(':')` daba `mac="de"` y `rsplit_once` daba `mac="7b"`; **el auto-reconexión por cookie nunca funcionó**. Nuevo `hotspot::split_cookie_token()` (parte por los últimos 6 campos) aplicado en `auto_reconnect_from_cookie`, `portal_root` y el guard CSRF de logout. Además: logs canónicos `[HOTSPOT-COOKIE] reauth ok/fallo user=… mac=… ip=… motivo=…` (`motivo` = `no-existe-server-side` \| `sin-password-server-side` \| `mac-no-coincide` \| `radius-rechazo`) y `COOKIE` añadido al filtro de Hotspot→Logs. Verificado en vivo con cliente simulado (ARP estática + IP local + entrada temporal) |
| 2026-10-06 | v19 | **Fix speedtest de WANs (commit 12d2666)**: el CLI Ookla 1.2.0 abortaba (`std::logic_error: basic_string::_M_construct null not valid`) porque el daemon arranca **sin `HOME`** → la API devolvía 500 con texto plano y el frontend mostraba `Unexpected token 's'`. Fix: `.env("HOME", …)` en el spawn + `r.text()`/`r.ok` en `interfaces.html`. Verificado en vivo por API (wan1 59/8, wan2 52/28 Mbps). Ver §20 |
| 2026-10-07 | v21 | **Correccion COMPLETA de la documentacion (81 hallazgos de 19 docs)** contra el codigo y el sistema real: conteos (88/86/75, 22 handlers, 787 lineas), cookie `base64(user:mac)`, AdFiltro implementado (modo `opcional`, AdAway 6540, UI en IP), `dns2 ""`, submenus reales, y **eliminada la credencial SSH del hub que estaba publicada en `docs/radius.md`**. Detalle: `CHANGELOG.md` 2026-10-07 |
| 2026-10-07 | v20 | **Paridad repo ↔ sistema verificada al 100 %** (hashes de tree idénticos PC/Alpine/GitHub, HEAD 12d2666, scripts instalados = repo byte a byte, binario > fuente) + **`ip-bindings.json` vaciado por el operador** (EAP225 fuera: `[]`, 0 reglas `Risp-ib`, API `[]`) y corrección de 3 desajustes de documentación. Ver §20 |

## 11. Cómo ampliar este documento (plantilla)

```
### <Componente> — <ESTADO>
- Identificación: dock, menú, tabs, página HTML, handler(s), archivo:línea.
- Propósito (1–2 líneas).
- Endpoints: método, path, params, forma de respuesta, estado.
- Config de origen: /etc/Risp/*.json (claves, sin valores sensibles).
- Verificado en vivo: comando exacto + resultado.
- Hallazgos y riesgos: severidad + acción.
- Pendiente / próximos checks: qué probar y cómo.
```

Reglas para futuras pasadas: no borrar hallazgos, marcarlos CERRADO con fecha; añadir fila
al §3 y al §10; si un componente pasa a VERIFICADO, indicar la evidencia nueva.

---

## 12. Sincronización repo ↔ realidad (2026-09-25)

Encargo: "revisa el repositorio completo y actualízalo según lo REAL de Risp; no edites Risp
con lo que diga el repo". Es decir: la realidad manda, el repo se ajusta.

- Fuente de verdad de esta pasada: `docs/REALIDAD-ALPINE-2026-09-25.md` (snapshot de los
  comandos read-only ejecutados sobre 10.7.0.5 el 2026-09-25). Nada se cambió en Alpine.
- Resultado: 47 archivos del repo actualizados (620 inserciones / 352 borrados). Ninguno de
  `src/` ni `static/` (el código no se toca para "hacerlo coincidir" con la doc).

### 12.1 Qué se corrigió (resumen)
- Puertos reales en todos los docs: :22, :53 (unbound), :80 (portal), :8081 (admin/API),
  :51820/udp (wg). Retirados de la doc como si existieran: :8080, :5353, :9001.
- Arranque real: runlevel `default` = acpid, crond, dnsmasq, local, ntpd, sshd, unbound;
  Risp por `/etc/local.d/Risp-red.start` + watchdog cada minuto; wg0 por la stanza de
  `/etc/network/interfaces` (no por OpenRC).
- PPPoE: master real `-I br0.881 -N 101 -R 192.168.20.100` (pool .100–.200 del config);
  servicio OpenRC pppoe retirado; reinicio = `ppp::pppoe_restart_native`; hooks
  QoS `/etc/ppp/ip-up|ip-down` documentados como la vía real (no la UI).
- MWAN: `numgen random mod 100 map {0-49:1, 50-99:2}` (no jhash), tablas `wan1`/`wan2`,
  `ip rule 1401/1402`, accept de `10.7.0.0/24` desde wg0, masquerade por marca.
- DNS/DHCP: unbound :53 como resolutor; dnsmasq `port=0` (solo DHCP br0 .10.2–.245, 5h).
- RADIUS: hub externo 161.97.67.63:1812/1813 (no hay FreeRADIUS local), `nas_identifier Risp`,
  accounting sin respuesta del hub, CoA en modo `poll` con la ruta heredada `zpot-coa` EN USO.
- Identificadores heredados que se conservan a propósito (funcionan):  `zpot-coa` en la URL de
  CoA, `/api/hotspot/walled-garden` como wrapper compat, `controladores.json` huérfano aún en
  /etc/Risp (documentado, pendiente de borrar).
- `adblock.json` + `/etc/unbound/unbound.conf.d/adblock.conf` (3.8 MB, 2026-08-30): activos por
  unbound pero SIN código que los regenere en el repo → documentado como legado, no como
  funcionalidad vigente.
- `docs/config-examples/*`: refrescados contra la config real (secretos enmascarados como `***`),
  incluido el arreglo de `radius-servers.json` (array plano, no `{"servers":[...]}`).
- `MEMENTO.md`: menús reales, red real (eth0/eth1 estáticas, br0, br0.881, wg0), nft real,
  MWAN real, arranque real, workflow con verificación de binario nuevo (`readlink /proc/pid/exe`).

### 12.2 Deliberadamente NO cambiado
- `src/` y `static/`: el código real es el de Alpine (HEAD desplegado); no se "corrige" para
  igualar la doc.
- Comentarios que citan `/etc/zpot` o `rc-service pppoe`: son referencias históricas del
  motivo de un fix (H13), no instrucciones vigentes.
- Informes históricos (`bugs-2026-08-03-hang.md`, `docs/auditoria/*`, `GUIA-AUDITORIA.md`,
  `PENDIENTES-REVISA.md`, `REVISION-REPO-2026-09-13.md`, `post-reboot-reviews.md`,
  `PORT-OPENWRT.md`, `developertools/`): **depurados del árbol el 2026-09-25** (§16) para no
  arrastrar documentación muerta; su contenido sigue en el historial git y las conclusiones
  vigentes están en este documento y en README/GUIA-SISTEMA.
- `Cargo.lock`: Alpine (cargo 1.91.1) lo reordena respecto al local (cargo 1.97.1); el
  contenido de dependencias es el mismo → no se sincroniza a mano.

### 12.3 Cómo mantener esto (evitar que se desactualice)
1. Antes de documentar: minar la realidad con comandos read-only y guardarla como snapshot
   (`docs/REALIDAD-ALPINE-<fecha>.md`), igual que en esta pasada.
2. `grep -rIn "/etc/zpot\|rc-service pppoe\|mwan-agent\|5353\|8080\|walled-garden.json"` →
   cualquier resultado debe ser histórico/contextual o corregirse.
3. Comparar scripts instalados vs repo (`diff /etc/init.d/*, /etc/local.d/*, /etc/ppp/ip-up|down,
   /usr/local/bin/Risp-watchdog.sh, /etc/network/interfaces`).
4. Añadir fila al §10 con la fecha y el commit de la pasada.

---

## 13. Auditoría de scripts (2026-09-25)

`/root/Risp/scripts/` es la fuente; las copias instaladas van a `/etc/local.d/`,
`/etc/ppp/`, `/usr/local/bin/`, `/etc/network/interfaces`. `/api/system/scripts` (panel)
lee de `/usr/local/bin` los `ppp-*.sh` y de `/root/Risp/scripts/*.sh`.

| Script | ¿Necesario? | Evidencia / motivo |
|---|---|---|
| `ip-up` | SÍ — imprescindible | Hook pppd. (1) escribe `$MAC` en `/var/run/ppp-mac-<iface>` y eso lo consume `ppp.rs` (correlación pppd↔iface, active_list y kill). (Antes tambien `ppp_watchdog.rs`, retirado 2026-12-16.) (2) es la ÚNICA vía de aplicación de QoS por sesión: llama a `POST /api/ppp/qos/radius` → `qos_radius_apply` → `apply_qos_ppp` (no hay watcher interno de radattr que lo aplique). |
| `ip-down` | SÍ — imprescindible | Hook pppd. Limpia QoS (`/api/ppp/qos/cleanup`) y borra la interfaz (`ip link delete dev pppN`) para evitar el zombie PPP unit↔net_device. |
| `Risp-red.start` | SÍ | Arranque al boot vía servicio `local`: sysctl ip_forward, rutas `wan1`/`wan2`, arranca Risp, arranca el master `pppoe-server` (guard + pool del config), sync dnsmasq, `chmod 600 /etc/Risp/*.json`. Verificado el 2026-09-25 tras reinicio real (10 min): Risp 1 instancia, admin/portal 200, master `-N 101 -R 192.168.20.100`, wg0 con keepalive, dnsmasq `port=0`, unbound, nft `hotspot`+`mwan`, ip rules 1401/1402. |
| `Risp-watchdog.sh` | RETIRADO 2026-09-25 | Función (relanzar si muere / hang HTTP / FDs >80%) existía y funcionaba tras corregir el modo 644 (H19, prueba real: relanzado en 10 s). El operador lo retiró por considerar que "el sistema no cae solo": script y cron eliminados; **sin respaldo en Alpine** (los `.tar.gz` se borraron en la limpieza) → recuperable del historial git (`6d19b41`). Ver H20 (riesgo aceptado). |
| `reboot-alpine.sh` | SÍ | Lo invoca el panel (`command.rs` caso especial): único reinicio "limpio" desde la UI; escribe `/var/log/Risp-reboot.log`. |
| `interfaces.alpine` | Referencia | Copia del `/etc/network/interfaces` real (difiere solo en comentarios de cabecera). |
| `verify-after-reboot.sh` | NO — ELIMINADO 2026-09-25 | Chequeo manual: nadie lo ejecutaba (0 referencias en crontabs, /etc/periodic, local.d, init.d) y ya estaba duplicado por Risp-watchdog + los checks de §9.0. Borrado del repo y de `/usr/local/bin` (sin respaldo desde la limpieza del 2026-09-25; recuperable de git). |

### 13.1 Risp-watchdog.sh — ¿ha funcionado realmente? ¿hay log?
- Antes (2026-09-25 mañana): log solo por `logger` → syslog con rotación agresiva, 0
  intervenciones registradas y `/tmp/Risp-http-fail` inexistente. Eso NO era prueba de
  "seguro sano": al probarlo se descubrió que el script estaba en **modo 644** en
  `/usr/local/bin` → **cron no podía ejecutarlo y nunca corrió** (H19).
- Arreglado: `chmod +x` en el repo (git) y 755 instalado, más **log durable**
  `/var/log/Risp-watchdog.log`: heartbeat horario (`OK pid=… fds=…/… http=ok ram=…`) y una
  línea por cada acción/incidencia.
- Prueba real (matar Risp a las 21:20:52): a las 21:21:00 el cron lo detectó y relanzó →
  servicio disponible a las 21:21:02 (**10 s de caída**). Evidencia en el log:
  `OK pid=8877 …` / `Risp CAIDO — relanzando` / `Risp relanzado OK pid=9465`.
  Impacto: 0 panics, PPP intacto, hotspot y wg sin cambios.

### 13.2 Incidente H18 — /dev/ppp (crítico, 39 min sin PPPoE)
- Qué pasó: el reinicio real de las 20:45 dejó `/dev/ppp` inexistente (mdev no lo crea).
  pppd abortaba en cada intento: *"Couldn't open the /dev/ppp device: No such file or
  directory"* → cada sesión se cerraba al instante (`Sent PADT`) → 0 sesiones PPPoE.
- Causa raíz: el nodo lo creaba el `start_pre()` del init OpenRC `pppoe`
  (`[ -c /dev/ppp ] || mknod /dev/ppp c 108 0`), y ese servicio se retiró en H13 (2026-09-25)
  sin portar ese paso al arranque nativo. La doc de H13 sólo verificó pool/argumentos.
- Ventana: 20:45 → 21:24 (≈39 min) sin PPPoE. Detectado al probar el watchdog (matar Risp).
- Corrección (doble vía, para que no dependa de un único sitio):
  1. `/etc/local.d/Risp-red.start` (repo) crea el nodo antes de arrancar el master.
  2. `ppp::pppoe_start()` (código) hace lo mismo, así el botón/API también lo repara.
- Verificado: `mknod` manual → 29 sesiones PPPoE en 45 s; tras rebuild+restart de Risp,
  29 sesiones activas, master `-N 101`, 0 panics, hotspot 9 activos, wg OK.
- **Lección**: al retirar un servicio, revisar TODO lo que hacía su init (`start_pre`,
  `stop_post`, hooks), no sólo los argumentos del demonio.

## 14. Adblock — estado real y decisión pendiente (2026-09-25)

Estado medido: `/etc/unbound/unbound.conf.d/adblock.conf` = 80 873 `local-zone` (3.83 MB),
incluido desde `/etc/unbound/unbound.conf:18`; unbound (pid 3332) RSS **53,5 MB**; filtra de
verdad (doubleclick.net no responde; google.com resuelve normal). Listas congeladas:
OISD 327 846 reglas (`enabled=false`) y StevenBlack 80 873 (`enabled=true`), `last_update`
2026-07-20; `.conf` generado 2026-08-30. `grep -i adblock src/` = 0 → nada lo regenera.

**RAM crece con las zonas**: unbound carga cada `local-zone` como zona propia en memoria; el
consumo escala con la cantidad de dominios de la lista (hoy ~53 MB de RSS para 80 873 zonas,
~0,65 KB por zona). Duplicar dominios ≈ duplicar esa parte de la memoria; quitar el include
libera esa RAM y acelera el arranque de unbound.

DECISIÓN TOMADA (2026-09-25, operador): **se implementa la opción A** — reactivar el generador
DENTRO de Risp (descarga de listas + escritura del `.conf` + reload de unbound) CON la UI
`/system/adblock` (listas, `enabled`, nº reglas, `last_update`, peso del `.conf`, RAM de
unbound, botones actualizar/activar-desactivar). Las alternativas "retirar el filtrado" y
"congelarlo" quedan DESCARTADAS y no se vuelven a proponer.

PENDIENTE: crear la UI `/system/adblock` (menú System → adblock) que muestre las listas
(`/etc/Risp/adblock.json`), su `enabled`, nº de reglas, `last_update`, el peso del `.conf` y la
RAM de unbound, con acciones "actualizar listas" y "activar/desactivar filtrado". Requiere
implementar la lógica de A (hoy inexistente en `src/`). Marcado como pendiente en §3/§10.

---

## 15. Limpieza global de huérfanos y respaldos (2026-09-25)

Barrido read-only de todo el FS (`find / -xdev` de `*.bak*`, `*.old`, `*~`, `*.tar.gz`,
`*.legacy*`, `*.disabled`) + verificación de cada candidato contra código, servicios, cron y
procesos. Alcance autorizado por el operador: todo lo listado + ziavi + los `.tar.gz`.

| Elemento eliminado | Tamaño | Prueba de que era huérfano |
|---|---|---|
| `/root/Risp/target/debug/` | 450,6 MB | Contenía `target/debug/zpot` (61 MB, 18-ago) y `deps/incremental/fingerprints` del crate con el nombre viejo; el build en uso es `target/release/Risp` (`readlink /proc/<pid>/exe`) y no existe `target/debug/Risp` |
| Árbol Go del mwan-agent (`/root/cmd`, `mwan-agent.go`, `go.mod`, `mwan-build/mwan-agent`) | 5,8 MB | Daemon retirado 2026-09-22; `go.mod` dice `module zpot-backend-alpine`; 0 referencias en `src/`, `scripts/`, `/etc` (la única mención en Risp-red.start es un comentario histórico) |
| `/var/log/mwan-agent.log` | 55 B | Última línea: "2026/07/20 mwan-agent iniciado en puerto 9001" |
| `/etc/zpot.bak-20260830/` | 11 ficheros | Backup del renombrado; `/etc/zpot` ya no existe |
| `/root/hotspot/` | 52 KB | Copia vieja del portal (con `md5.js`, `redirect.html`, `rlogin.html` que el repo no usa); el `html_dir` real es `/root/Risp/static/hotspot` y hay 0 referencias a `/root/hotspot` |
| `/var/log/pppoe-server.log` | 0 B | Vacío desde el 28-jul; sin escritor |
| Restos del watchdog retirado (`/tmp/Risp-watchdog-hb`, `/var/log/Risp-watchdog.log`) | 18 B | Script y cron retirados; 0 referencias en cron/local.d/periodic |
| `.bak` de sistema: `Cargo.lock.bak-20260911` (idéntico al actual), `dnsmasq.conf.bak-*` ×4, `mwan.json.bak-20260912`, `resolv.conf.bak`, `fstab.old` | ~60 KB | Copias previas a cambios ya validados; los ficheros actuales están en uso |
| `/etc/ppp/pppoe-server-options.bak-1788062591`, `/etc/radiusclient/{radiusclient.conf,servers}.bak-1788062591`, `dictionary.bak-20260802`, `radiusclient.conf.bak-20260808` | ~28 KB | Copias que escribe Risp al guardar config; los actuales tienen la misma fecha de escritura |
| `/etc/Risp/controladores.json` | 1 KB | Huérfano de código (0 referencias; documentado en H5/H8) |
| `crontab-root-antes-20260925{,b}.txt` | 8 KB | Respaldos puntuales de la sesión |
| ziavi: `/root/ziavi-agent`, `ziavi-config.json`, `/root/.ziavi` | 3,45 MB | Otro proyecto: 0 procesos, 0 referencias en init.d/local.d/crontabs (autorizado por el operador) |
| Todos los `.tar.gz` de respaldo (6: watchdog, etc-Risp, limpieza, mwan-agent, pppoe-openrc, verify-after-reboot) | 5,3 MB | Decisión del operador: no acumular respaldos en Alpine. **Recuperables desde git** (p.ej. `git show 6d19b41:scripts/Risp-watchdog.sh`) |

Resultado: ~460 MB liberados, disco `/` al 2% (2,0 GB usados de 112,4 GB).
`/root` queda con `.ash_history`, `.cache`, `.cargo`, `.config`, `.ssh`, `Risp/` y
`backup-Risp-20260830-045200/` (4,9 MB: respaldo deliberado del renombrado, con `manifest.sha256`
y `restore.sh` — conservado).
Post-check: Risp 1 instancia (`target/release/Risp`), admin/portal 200, 30 sesiones PPP,
`/dev/ppp` presente, 1 master pppoe, wg0 con handshake, nft `hotspot`+`mwan`, ip rules 1401/1402,
115 leases DHCP, 10 sesiones hotspot activas, 0 panics, `/etc/Risp` con 11 JSON y 0 restos `.bak`.

---

## 16. Depuración del repositorio (2026-09-25)

Criterio: el repo debe describir el sistema REAL y no arrastrar documentación muerta. Se
cruzaron todos los `.md` del árbol contra referencias reales (README/STRUCTURE/docs-índice) y
contra `Revision-risp.md` (documento vivo). Eliminados del árbol (recuperables por git):

| Eliminado | Motivo |
|---|---|
| `docs/auditoria/*` (11 `*-BUGS.md`) | Auditorías por componente de julio/agosto; su estado vigente vive en §4/§8 |
| `docs/AUDITORIA-COMPLETA.md` (38,9 KB) | Volcado de auditoría antigua, superado por §4/§8 |
| `docs/GUIA-AUDITORIA.md` | Procedimiento de aquella auditoría; sustituido por §12.3 (mantenimiento) |
| `docs/PENDIENTES-REVISA.md` | Lista de pendientes ya resueltos o registrados como H12–H24 |
| `docs/REVISION-REPO-2026-09-13.md` | Snapshot fechado de revisión del repo |
| `docs/post-reboot-reviews.md` | Revisiones post-reinicio fechadas |
| `docs/bugs-2026-08-03-hang.md` (30,6 KB) | Informe del incidente de FDs; conclusión vigente en README (`serve_http` keep_alive=false) y §14/H-logs |
| `docs/PORT-OPENWRT.md` | Plan de port a OpenWRT nunca ejecutado (0 referencias) |
| `developertools/` (3 ficheros) | Notas de desarrollo fechadas 2026-09-03, sin referencias vivas |
| `.hermes/plans/2026-09-15_…acct-ack-reconciliacion.md` | Plan puntual caducado (y `.hermes/` ya está en `.gitignore`) |

Referencias corregidas: índice de `docs/README.md` (ahora apunta a Revision-risp, MEMENTO y
REALIDAD-ALPINE), nota histórica de `MEMENTO.md`, referencia a `flujoWG` en `docs/network.md`.
`CHANGELOG.md` conserva las menciones históricas (no se reescribe el pasado).

## 17. Segunda revisión completa del sistema (2026-09-25, tras la limpieza)

Todas las comprobaciones en verde:
- Identidad: Alpine 3.23.5, kernel 6.18.38-0-lts, uptime 3h15, memoria 272 MB usados de 7,7 GB,
  disco 2,0 GB usados de 112,4 GB (2%).
- Runlevel `default`: acpid, crond, dnsmasq, local, ntpd, sshd, unbound. `pppoe` y `mwan-agent`
  YA NO EXISTEN como servicios; `wg-quick` disponible y parado (wg0 sube por
  `/etc/network/interfaces`).
- Puertos: :80 y :8081 Risp, :22 sshd, :53 unbound (tcp+udp), :51820/udp wireguard, :67/udp
  dnsmasq (DHCP br0). Nada más escuchando.
- Cron: SIN tareas (`/etc/crontabs/root` solo comentarios); los 5 directorios `/etc/periodic/*`
  vacíos. `/etc/local.d`: `Risp-red.start`; `/usr/local/bin`: solo `speedtest` (usado por la API).
- Red: WAN1 eth0 192.168.2.102, WAN2 eth1 192.168.3.105, br0 192.168.10.1 (eth2+eth3),
  br0.881 192.168.20.1, wg0 10.7.0.5/32 (handshake + keepalive 25 s), tablas `wan1`/`wan2` +
  ip rule 1401/1402, nft `inet hotspot` e `inet mwan`.
- PPPoE: master `-I br0.881 -N 101 -m 1412 -q /usr/sbin/pppd -L 192.168.20.1 -R 192.168.20.100`
  (1 solo), 30 ifaces = 30 pppd, `/dev/ppp` presente.
- Servicios de datos: unbound started (:53), dnsmasq started (`port=0`, 115 leases),
  Risp pid 26057 (`target/release/Risp`, 13 FDs, RSS 4,6 MB), admin/portal 200, 10 sesiones
  hotspot activas, 0 panics.
- `/etc/Risp`: 11 JSON 0600 + `adblock-data/` (sin `controladores.json`).
- Restos `.bak`/`.old`/`~`/`.tar.gz` en TODO el FS: **0**. `/root` solo contiene `Risp/`.
- Load average 7,2 con 56% de CPU idle: es carga "sys" de los procesos `pppoe` por sesión
  (~3% CPU cada uno con 30 sesiones) — no hay cuello de botella real (usr 5% / sys 24%).

---

## 18. Barrido profundo del sistema y limpieza de referencias (2026-09-26)

Encargo: revisar CADA archivo/configuración/lógica del sistema real y ajustar el repo a esa
realidad, borrando cualquier referencia a cosas eliminadas. Fuente: hoja v2 del barrido
(`docs/REALIDAD-ALPINE-2026-09-25.md` + sección v2). Nada se cambió en el sistema salvo los
arreglos de coherencia que se listan abajo.

### 18.1 Hallazgos nuevos del barrido
- **QoS verificado en vivo** (nunca antes comprobado a este nivel): `tc qdisc htb` sobre
  `ifb_pppN` con 32 dispositivos ifb activos, clase raíz 1:1 100 Mbit, **una clase por cliente
  `1:<1000+último_octeto>` con `rate`/`ceil` del VSA RADIUS** (ejemplo real:
  `1:1049 rate 1Mbit ceil 2Mbit`) y filtros `u32` por IP (`flowid 1:1070` → 192.168.20.35).
  Es decir: el rate/ceil que llega por RADIUS se aplica de verdad por sesión.
- `/etc` tenía **huérfanos del nombre anterior**: `zpot-vlans.json`, `zpot-ppp-profiles.json`,
  `zpot-ppp-secrets.json` (sin ninguna referencia en el código) → ELIMINADOS.
- Cabeceras obsoletas escritas por el binario antiguo: `# Generado por SOFTWAR …` en
  `/etc/radiusclient/radiusclient.conf`, `/etc/radiusclient/servers`,
  `/etc/ppp/pppoe-server-options` y `# Generated by Zpot-RS` en `/etc/ppp/pap-secrets` y
  `/etc/unbound/unbound.conf` → reescritas a **`Generado por Risp` / `Generated by Risp`**
  (el código actual ya escribe esas cabeceras; los archivos vivos eran restos).
- `/etc/Risp-ppp-secrets.json` **NO es huérfano**: es `SECRETS_JSON_PATH` de `ppp.rs` (secrets
  locales de PPP). Se conserva (su gemelo antiguo `/etc/zpot-ppp-secrets.json` sí se borró).
- `/etc/ppp/pap-secrets` es un fichero estándar de pppd (Risp escribe `chap-secrets`); se
  conserva con la cabecera corregida.
- Coincidencias de `grep zig/zpot` en `/etc/ssl/*.pem` y en las listas de adblock son dominios
  de terceros (p. ej. `zigzag.vn`, `bazzigrand.cyou`): falsos positivos, no tocar.

### 18.2 Referencias muertas que quedan (justificadas)
- ÚNICA: la ruta literal `/zpot-coa/sessions.php` en `coa_poll_url`
  (`/etc/Risp/hotspot-server.json`). **Está EN USO**: es el endpoint que sirve el hub
  161.97.67.63. Renombrarla exige migrar el endpoint del hub; prohibido hacerlo "por limpieza".

### 18.3 Estado del repo tras la sincronización
- **Añadido por H25/H26**: el flujo de cookie y su trazabilidad quedan documentados en
  `docs/hotspot.md` (formato de cookie, 3 validaciones, TTL de 7 días con refresco al día 6) y
  en `docs/hotspot-connection-logic.md` (líneas de log canónicas).
- Se actualizaron (esta pasada): `README.md`, `MEMENTO.md`, `STRUCTURE.md`, `docs/README.md`,
  `docs/architecture.md`, `docs/ARRANQUE-Risp.md`, `docs/Risp-ALPINE.md`, `docs/GUIA-SISTEMA.md`,
  `docs/pppoe.md`, `docs/radius.md`, `docs/coa.md`, `docs/hotspot.md`,
  `docs/hotspot-connection-logic.md`, `docs/network.md`, `docs/WIREGUARD-REVISION.md`,
  `docs/SPEEDTEST-WANS.md`, `docs/backend.md`, `docs/frontend.md`, `docs/panel-pages-map.md`,
  `docs/config-examples/*` (incluido el arreglo de `bypass-ips.json`: **7 entradas**, no 1),
  `docs/REALIDAD-ALPINE-2026-09-25.md` (§ v2) y los comentarios de `src/handlers/{ppp,ppp_radius}.rs`.
- Reglas para futuras pasadas: sin menciones a `Zpot`/`SOFTWAR`/`Zig`, `mwan-agent`,
  `mwanbalance`, `walled-garden.json`, `controladores.json`, `ppp-zombie-watchdog.sh`,
  `verify-after-reboot.sh`, `Risp-watchdog.sh` (retirado), `init.d-pppoe`/`rc-service pppoe`,
  `:8080`, `:5353`, `:9001`, "FreeRADIUS local" ni `/etc/zpot*`. La única excepción autorizada
  es la URL `/zpot-coa/` (funcional).

---

## 19. Hotspot: reautenticación por cookie (revisión + fix H25/H26, 2026-09-26)

Encargo: revisar la lógica de reautenticación por cookie (user+MAC) e implementar trazabilidad
para poder detectar si funciona y por qué falla. Resultado: **estaba roto de raíz y ahora está
corregido y verificado**.

### 19.1 Causa raíz (H25)
La cookie es `hs_session = base64("<username>:<mac>")` y la MAC va en notación
`xx:xx:xx:xx:xx:xx` (5 dos-puntos extra). Partir el contenido por `':'` es por tanto ambiguo:
- `split(':')` + `parts[0]/parts[1]` → `username` ok, **`mac="de"`**;
- `rsplit_once(':')` → **`username="MOLINO:de:85:2f:21:84"`, `mac="7b"`**.

Como `cookie_entry_exists(user, mac)` compara ambos campos y la MAC del ARP es la completa,
ninguna cookie validaba: `auto_reconnect_from_cookie` caía siempre a login y `portal_root`
rechazaba. Es decir, **desde el cambio de formato del 2026-08-04 el auto-reconexión por cookie
no funcionó nunca** (el síntoma era "pide login otra vez", indistinguible de una cookie
expirada; no había log de rechazo para notarlo).

### 19.2 Fix
`hotspot::split_cookie_token(token) -> Option<(String, String)>`: si hay ≥6 `':'`, corta por el
**sexto desde el final** (la MAC son exactamente 6 grupos de 2 dígitos = 17 chars) y valida
`mac.len() == 17`; si no, cae a `rsplit_once`. Aplicado en los 3 sitios que leen `hs_session`:
`auto_reconnect_from_cookie` (main.rs), `portal_root` y el guard CSRF de `portal_logout`.

### 19.3 Trazabilidad (H26)
Formato único, greppable y con el dato pedido (`user`, `mac`, `ip` y el motivo):
- `[HOTSPOT-COOKIE] cookie ok user=… mac=… ip=… via=ROOT|FALLBACK (redirect a portal)`
- `[HOTSPOT-COOKIE] reauth ok user=… mac=… ip=… up=… down=… (RADIUS re-auth)`
- `[HOTSPOT-COOKIE] (cookie|reauth) fallo user=… mac=… ip=… motivo=…` con
  `motivo` ∈ {`no-existe-server-side`, `sin-password-server-side`, `mac-no-coincide`,
  `radius-rechazo`}.
`COOKIE` se añadió al filtro de la pestaña Hotspot→Logs. Tabla de diagnóstico completa en
`docs/hotspot-connection-logic.md`.

### 19.4 Verificación en vivo (cliente simulado, sin tocar clientes reales)
`ip addr add 192.168.10.250/32 dev br0` + `ip neigh replace 192.168.10.250 lladdr
de:ad:be:ef:00:01` + cookie `FALSOUSER:de:ad:be:ef:00:01`:
1. sin entrada server-side → `reauth fallo … motivo=no-existe-server-side` (¡con user y MAC
   completos y correctos!, antes salía `mac="de"`);
2. con entrada temporal server-side y password inválida → `reauth fallo … motivo=radius-rechazo
   msg=Usuario no encontrado` (recorrió parseo + cookie + password + Access-Request real y NO
   creó sesión ni envió accounting).
Al terminar: IP y ARP estáticos borrados, entrada temporal eliminada del JSON
(`hotspot-cookies.json` de vuelta a 76) y `sesiones para .250 = 0`.

### 19.5 Pendiente de observación
El camino de ÉXITO (`reauth ok`) no se puede forzar sin un dispositivo real con cookie válida:
se confirmará en el log cuando un cliente reconecte. Con el fix, esa línea ya es fiable y sale
en la pestaña Hotspot→Logs.

### 19.6 Confirmado en producción + alternancia de 2 equipos (H27, 2026-09-26)
**El reauth por cookie funciona**: 20 `reauth ok` reales en ~45 min (p. ej. `user=7PYW
mac=4a:79:46:a4:31:31 ip=192.168.10.43`, `user=7PYW mac=42:ff:ba:21:85:3b ip=192.168.10.8`,
`user=J8NQ`, `user=EHMR`, `user=22RN`), todos con `up=512K down=1M` (VSA aplicado), y 0 fallos
salvo el de la prueba. Antes del fix había **cero**.

**¿Se alternan dos dispositivos del mismo usuario? SÍ.** Evidencia: 19 líneas
`[HOTSPOT-SHARED] 7PYW limite=1 con 1 sesiones — reemplazando la mas antigua (192.168.10.8 /
192.168.10.43)` alternando `.8 ↔ .43` cada pocos minutos. La causa es `shared_users = 1`
(`hotspot-server.json`): cada login nuevo cierra la sesión más antigua del mismo usuario.
`make_room_for_session()` cuenta sesiones por **username** (no por MAC), así que con dos equipos
(o un equipo con MAC rotativa) se expulsan mutuamente en bucle.

**La purga de cookies NO detiene la alternancia** y además la traslada al plano de las cookies:
con una sola cookie por usuario, cuando el 2.º equipo hace login la cookie del 1.º se borra y ese
equipo tendrá que volver a loguearse (aparecerá como `motivo=no-existe-server-side`).

Opciones para cerrar el ping-pong (decisión del operador):
- **A** `shared_users = 2` (o 3) en Hotspot→Server: los dos equipos coexisten. Cambio de config,
  sin tocar código.
- **B** mantener una cookie + sesión por **MAC** (no por usuario): requiere cambiar
  `make_room_for_session` para contar por `client_mac`, y guardar N=2 cookies por usuario.
- **C** dejarlo como está: una sesión por cuenta (los equipos se van alternando).

### 19.7 H28 — el número de cookies lo manda `shared_users` (implementado)
Decisión de diseño del operador: **una sola perilla**, la de la UI (Hotspot→Server →
`shared_users`), debe gobernar todo el comportamiento multi-equipo:

- `shared_users = 1` → 1 cookie y 1 sesión por usuario.
- `shared_users = 2` → hasta 2 cookies y 2 sesiones simultáneas por usuario.
- `shared_users = 3` (o N) → hasta N; el equipo N+1 **expulsa la sesión más antigua**
  (`make_room_for_session`) y **elimina su cookie** (la más antigua), así que ese equipo
  tendrá que volver a loguearse si quiere entrar.
- `shared_users = 0` → sin tope (ni de sesiones ni de cookies).

Implementación:
- `save_cookie_entry()` conserva las N cookies más recientes del usuario (N = `shared_users`).
- `prune_cookies_to_limit()` se ejecuta al guardar la config: **bajar** el valor poda
  inmediatamente lo ya guardado (log `[COOKIE] Poda por shared_users=N: A -> B cookies`);
  **subir** no borra nada.
- El log de cada guardado indica el tope en vigor:
  `[COOKIE] Guardada: X mac=Y expira en +604800s (tope shared_users=2; usuario 1 -> 2 cookies)`.

Verificación en vivo (03:2x, con los 2 equipos de 7PYW conectados y alternándose antes del cambio):
`shared_users=2` → 6 mediciones en 180 s: 7PYW con **2 sesiones**, **2 cookies** y **0 nuevas
`[HOTSPOT-SHARED]`** (antes: 19 en 45 min). `shared_users=1` → `[COOKIE] Poda por
shared_users=1: 53 -> 52 cookies`, 0 duplicados. Estado final dejado en **1** (orden del
operador), así que hoy el comportamiento es el mismo que antes de H28.

## 20. Paridad repo ↔ realidad y cambios del 2026-10-06/07

### 20.1 Fix del speedtest de WANs (2026-10-06, commit 12d2666)

- Síntoma: `POST /api/system/speedtest` devolvía **500 con texto plano**
  (`speedtest fallo: terminate … std::logic_error: basic_string::_M_construct null not valid`)
  y el panel mostraba `Unexpected token 's', "speedtest fallo: …" is not valid JSON`.
  Afectaba a **las dos WAN**, no solo a wan2.
- Causa raíz: el CLI oficial Ookla 1.2.0 **aborta si no existe `HOME`** en el entorno. El
  daemon arranca por `local.d`/`nohup` sin `HOME` (solo `PATH`), mientras que a mano desde
  el shell sí lo lleva → por eso "a mano medía y por API no".
  Reproducido: `env -u HOME speedtest …` = mismo abort; con `HOME=/root` funciona.
- Fix: `.env("HOME", env::var("HOME").unwrap_or("/root"))` en el `Command` del spawn
  (`src/handlers/system.rs`) + el error incluye stdout/exit si stderr viene vacío; y en
  `static/pages/interfaces.html` (`runSpeedtest`) se lee `r.text()` comprobando `r.ok`.
- Verificación en vivo (daemon arrancado **con `env -u HOME`**, el caso peor): HTTP 200 en
  wan1 (59,5/7,7 Mbps) y wan2 (52,3/27,9 Mbps).

### 20.2 Verificación de paridad (2026-10-07)

- HEAD PC = HEAD Alpine = `origin/main` = **12d2666** (`git ls-remote` = autoritativo);
  `rev-list --left-right --count` = `0 0`; único "modificado" en Alpine = `M Cargo.lock`
  (artefacto de build, esperado).
- Hashes de **tree/blob idénticos** en ambos lados: `src 56efed1d`, `static 4cfcee7b`,
  `templates b24a01da`, `docs 8d64010f`, `Cargo.toml 50d3d103`, `Cargo.lock 206a315e`,
  `CHANGELOG 14850637`, `scripts 1ecfa1b9`, `README a3c0d1e8`, `Revision-risp 94696851`.
- Scripts instalados = repo **byte a byte**: `/etc/local.d/Risp-red.start`, `/etc/ppp/ip-up`,
  `/etc/ppp/ip-down` (modos `100755` en git). `crontab` vacío, `/usr/local/bin` solo
  `speedtest`, sin servicio OpenRC `pppoe`.
- Binario `target/release/Risp` (20:35:45) **más nuevo** que `src/handlers/system.rs`
  (20:33:26) y el proceso vivo sin " (deleted)" → lo desplegado ES el HEAD.

### 20.3 `ip-bindings.json` vaciado por el operador (2026-10-07)

- El operador eliminó desde el panel las EAP225 que tenía en Hotspot → IP Bindings.
  Verificado en vivo: `/etc/Risp/ip-bindings.json` = `[]` (mtime 2026-10-07 01:40),
  **0 reglas nft con comment `Risp-ib`**, sin restos de esas IP/MAC en el ruleset y
  `/api/hotspot/ip-bindings` = `[]`. Hotspot intacto (admin 200 / portal 302).
- Los APs siguen cubiertos para su tráfico al controlador por el bypass por IP/puertos
  (`bypass-ips.json`, comment `Risp-bypass`), que es una lista independiente.
- El fichero real se llama `ip-bindings.json` (no `hotspot-ip-bindings.json`; ese nombre
  solo queda como nombre del HTML fusionado en la SPA).

### 20.4 Desajustes de documentación corregidos (solo docs, cero `src/`/`static/`)

> **2026-10-07 (tarde): barrido COMPLETO doc-por-doc** — 3 subagentes + verificacion propia
> contra el sistema real y el codigo: **19 de 21 documentos tenian desajustes (81 hallazgos:
> 19 ALTA / 40 MEDIA / 21 BAJA)**. Se corrigieron todos los verificables (conteos 88/86/75 y
> 22 handlers, cookie `base64(user:mac)`, AdFiltro implementado, `dns2 ""`, submenus reales,
> `spawn_interim_global()` en lugar de `spawn_interim_task()`, tamanos, ifb 30, mock :9000) y se
> **elimino la credencial SSH del hub publicada en `docs/radius.md`**. Lista completa:
> `CHANGELOG.md` entrada 2026-10-07. Los 3 puntos siguientes fueron la primera pasada.

1. `docs/config-examples/ip-bindings.json` mostraba 1 binding EAP225 → ahora es `[]` como
   la realidad, con el formato de una entrada movido a `docs/config-examples/README.md`.
2. `docs/ARRANQUE-Risp.md`: "3x EAP225-Outdoor" → **7x EAP225-Outdoor** (verificado en los
   leases: `.10 .51 .113 .119 .129 .186 .211`) + TL-WR840N (.240) + Archer_C9 (.69).
3. `docs/REALIDAD-ALPINE-2026-09-25.md`: anotado que sus entradas de `ip-bindings.json`
   son **históricas** (snapshot del 25-09) y hoy el fichero es `[]`.

### 20.5 Limpieza de residuos del sistema (2026-10-07, orden del operador)

Dos residuos de eras anteriores, verificados inertes ANTES de borrar (sin copia de respaldo:
la norma del operador es no acumular `.tar.gz`; el registro es este documento):

| Residuo | Evidencia de que era inerte | Accion |
|---|---|---|
| `/etc/runlevels/default/mwanbalance` (symlink colgante a `/etc/init.d/mwanbalance`, que NO existe) | `rc-status default` no lo listaba; 0 referencias a `mwanbalance` en `/etc/crontabs`, `/etc/local.d`, `/etc/periodic`, `/etc/init.d`, `/usr/local/bin`, `/etc/network` | **borrado** |
| `/etc/unbound/unbound.conf.d/adblock.conf` (3 825 214 B, 2026-08-30, 80 873 zonas) | `unbound.conf` solo incluye `adfiltro-zones.conf`; `grep -rn adblock.conf` en `/etc/unbound`, `local.d`, `/usr/local/bin`, `src/`, `scripts/` = 0 usos reales (en `adfiltro.rs:29` queda una const `LEGACY_CONF` SIN USAR) | **borrado** |

Verificacion posterior: `rc-update show default` limpio y **0 symlinks colgantes** en los 4
runlevels; `unbound-checkconf` sin errores; `rc-service unbound status` started; `nslookup
example.com 127.0.0.1` resuelve; `zonas_cargadas` sigue 6540; admin 200 / portal 302.

NO se toco el **MTU mixto de las PPP** (22 a 1492, 8 a 1480): no es un residuo ni lo fija el
codigo (`grep 1480 src/ scripts/` = 0) — es el **MRU que negocia cada CPE**, y el hijo pppd del
master lleva `mru 1492 mtu 1492`. No hay nada que limpiar.

### 20.5-bis Segunda pasada de limpieza (2026-10-07, mismo dia)

Warnings del compilador + barrido de `/etc`, `/tmp`, `/var` (build con `touch` para forzar
los warnings: `cargo build --release`).

| Residuo | Evidencia | Accion |
|---|---|---|
| `src/handlers/adfiltro.rs`: `use std::path::Path;`, `const LEGACY_CONF`, `fn cidr_de_gw()` | eran los **3 warnings** del build ("never used"); 0 referencias | **borrados** (commit `5348dde`) |
| `src/handlers/ppp_radius.rs`: `backup_file()` + sus 3 llamadas + import `PermissionsExt` | creaba **un `.bak-<epoch>` por cada apply** de PPP-RADIUS; el operador tiene norma de NO acumular respaldos y los 3 ficheros (`radiusclient.conf`, `servers`, `pppoe-server-options`) son **regenerables** desde `ppp-radius.json`/`radius-servers.json` (precedente H34) | **borrado** (mismo commit) |
| 27 ficheros `*.bak-<epoch>` en `/etc/ppp/` y `/etc/radiusclient/` (4 744 B, todos del 2026-09-29) | residuo del mecanismo anterior | **borrados** |
| `/tmp/_e.out` (826 B, JSON de adblock) | salida suelta de un diagnostico | **borrado** |

Verificacion del deploy: build **2m00s con 0 warnings** (antes 3); binario 12:56:43 > fuente
12:54:43; 1 sola instancia (`pid 23354`, exe sin " (deleted)"); admin 200 / portal 302; 30 PPP
+ 30 ifb; `nft list tables` = inet hotspot + inet mwan; 0 ERROR/PANIC en `/tmp/Risp.log`.

**Prueba funcional del apply** (era el punto delicado): snapshot md5 de los 3 ficheros NAS ->
`POST /api/ppp/radius/apply {"restart":false}` -> `{"ok":true,"applied":true,...}` con los 3
ficheros **byte-identicos** (md5 sin cambios) y **0 `.bak` creados**. Sesiones PPP intactas.

Residuos que SE CONSERVAN a proposito: `/var/log/adfiltro.log` (29,6 MB, dentro de su tope
`max_log_mb`), `/var/log/Risp-reboot.log` (lo escribe `reboot-alpine.sh`), `/var/run/ppp-mac-ppp*`
(anti-zombie de pppd), los init scripts `pppd`/`rp-pppoe`/`wg-quick` (existen pero NO en el
runlevel). `system.rs` conserva su `.bak-ts` en `POST /api/system/import` (restauracion explicita,
otro caso de uso; no ha generado residuos).

### 20.6 Cómo mantener esto

- Antes de dar por bueno un deploy: `PASS=rivera sh scripts/repo-parity-check.sh` — el
  script vive en la skill `alpine-repo-sync` (perfil Hermes), NO en este repo → dar la ruta
  completa de la skill, no `./scripts/`.
- Tras CUALQUIER cambio hecho desde la UI (bindings, bypass, MWAN, pools): anotarlo aquí o
  en `CHANGELOG.md` **con la fecha**, o el repo empezará a describir un sistema que ya no
  existe. Los snapshots fechados (`docs/REALIDAD-ALPINE-*`) NO se reescriben: se anotan.



---

## 21. ACTUALIZACION 2026-12-15/16 — WIREGUARD (wg1) + ACCESO REMOTO (/ip/remote)

### 21.1 Hallazgos nuevos
| H | Estado | Area | Hallazgo | Resolucion |
|---|---|---|---|---|
| H35 | CERRADO | WireGuard | El panel rechazaba `AllowedIPs 0.0.0.0/0` y `10.7.0.0/24`, no permitía editar/eliminar wg0, `wg/peers` no soportaba deshabilitar y el `.conf` escribía `DNS` (rompía wg-quick). Además `iifname { "wg0","eth1" }`/`iif wg0` quedaron obsoletos al deshabilitar wg0 | 2026-12-15/16: AllowedIPs solo rechaza `::/0`; Address acepta cualquier CIDR; sin DNS en el `.conf`; proteccion de wg0 retirada; `enabled` por interfaz y por peer con endpoints `/api/wireguard/{interfaces,peers}/{enable,disable}`; boot por stanza de `interfaces` (owner unico); `GET interfaces` lee `.conf` (enabled/dns/mtu); peers de todas las interfaces en una tabla; `iifname "wg*"` en MWAN |
| H36 | CERRADO | Acceso remoto | `/ip/remote` (DNAT 8082) no funcionaba: (a) regla con `iifname { "wg0","eth1" }`, (b) puerto destino fijo `:80`, (c) MWAN marcaba el trafico nuevo y las ip rules 1401/1402 lo enviaban a tabla wan1/wan2, (d) las reglas se perdian en cada arranque de Risp (`init_hotspot_nft` borra la tabla), (e) `mwan.json` `wg_iface = wg0` (error cada 30 s) | 2026-12-16: POST `/api/ip/remote` acepta `port` (default 80); 443 solo si port==80; `iifname { "wg*","eth1" }`; exencion MWAN `iifname { "wg*","eth1" } tcp dport { 443,8082 } return`; estado `/etc/Risp/remote.json` + `remote_reapply()` al arrancar; `mwan.json` `wg_iface = wg1`. Ver CHANGELOG 2026-12-16 y §21.3 |

### 21.2 Cambios de estado del sistema (2026-12-15/16)
- WireGuard: wg0 (10.7.0.5 -> 95.111.238.114) retirada y recreada como dummy
  10.8.0.3/24 DESHABILITADA; wg1 10.7.0.16/32 -> 161.97.67.63:51820 (PSK,
  AllowedIPs 10.7.0.0/24, keepalive 25, fwmark 0x1) HABILITADA.
- Acceso de gestión: `http://10.7.0.16:8081` (tunel wg1) o `http://192.168.3.105:8081`
  (WAN2) / `http://192.168.2.102:8081`.
- `/etc/Risp/mwan.json`: `wg_iface` wg0 -> wg1.
- Nuevo estado: `/etc/Risp/remote.json` {"ip":"192.168.10.194","port":80}.
- Docs actualizados: README, MEMENTO, docs/{network,backend,GUIA-SISTEMA,ARRANQUE-Risp,
  Risp-ALPINE,panel-pages-map,ADFILTRO,hotspot,pppoe,README,WIREGUARD-REVISION}, STRUCTURE.

### 21.3 Bitacora
| Fecha | Ver | Resumen |
|---|---|---|
| 2026-12-15 | v22 | Alta de wg1 desde el panel con el conf del operador (10.7.0.16/32 -> 161.97.67.63:51820), allow de AllowedIPs 0.0.0.0/0 y Address CIDR, sin DNS, proteccion de wg0 retirada, enable/disable de interfaz y de peer (API+UI), peers unificados en una tabla, `GET interfaces` lee el `.conf`, boot por stanza. Probado con la PC (`wg-quick up wg1`: ping 0%, 8081=200, ssh OK). Detalle: CHANGELOG 2026-12-15 |
| 2026-12-16 | v23 | `/ip/remote`: puerto destino configurable, `iifname { "wg*","eth1" }`, estado `/etc/Risp/remote.json`, re-aplicacion al arrancar, exencion en MWAN de los puertos 443/8082, `mwan.json` `wg_iface = wg1`. Probado: port 80 -> 302; port 90 -> solo 8082:90 sin 443; restart re-aplica; validaciones 400. Detalle: CHANGELOG 2026-12-16 |
| 2026-12-16 | v24 | **Retiro del watchdog PPP nativo (D1, H30 CERRADO)**: fuera `src/handlers/ppp_watchdog.rs`, route `/api/ppp/watchdog`, bloques boot/spawn de `main.rs`, UI `wdStats`/`cargarWdStats` (`ppp.html`) y `count_cron_runs` (`system.rs`). 408 evaluaciones y 0 acciones; la limpieza de ifaces PPP queda en `/etc/ppp/ip-down`. Verificado tras deploy: build 0 warnings, 30/30 pppd-iface, COA-POLL OK, `/ip/remote` re-aplicado, `/api/ppp/watchdog` = HTML (retirado), log sin lineas nuevas |

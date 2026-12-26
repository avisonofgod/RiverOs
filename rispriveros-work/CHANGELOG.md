# Changelog - Risp

## [2026-12-16] - Retiro del watchdog PPP nativo (D1, H30 CERRADO)

0 acciones reales en 408 evaluaciones (~3 meses) y ~860 lineas/dia de ruido.

- Borrado `src/handlers/ppp_watchdog.rs` (370 LOC) y `pub mod ppp_watchdog`
  (`src/handlers/mod.rs`).
- `src/main.rs`: fuera route `/api/ppp/watchdog`, bloque de `cleanup_at_boot()`
  con sus println y bloque `spawn()`; queda comentario que remite a `/etc/ppp/ip-down`.
- `static/pages/ppp.html`: fuera `div#wdStats`, `cargarWdStats()` y sus dos llamadas
  (`cargarPppServer`, `cargarTodoPPP`).
- `src/handlers/system.rs`: fuera `count_cron_runs()` (rama muerta del watchdog) y
  sus 3 usos (`runs: 0`).
- Docs: README (bullet watchdog PPP), STRUCTURE (arbol/recuento: 21 archivos, 774
  lineas/91 rutas), MEMENTO, docs/pppoe.md, docs/radius.md (pitfall MAC ahora
  historico; `ip-up` sigue escribiendo `ppp-mac` para `ppp.rs`), docs/backend.md,
  Revision-risp H30 -> CERRADO + bitacora v24.
- Cobertura: `/etc/ppp/ip-down` (`ip link delete dev pppN`) limpia al cerrar sesion;
  riesgo aceptado: iface huerfana solo si pppd muere sin ejecutar ip-down (0 casos
  registrados desde 2026-08).
- Verificado en Alpine (build 2m13s, 0 warnings, 1 instancia): 30 ifaces ppp / 30
  pppd intactos; COA-POLL OK; `/ip/remote` re-aplicado; `/api/ppp/watchdog` devuelve
  el fallback HTML (ruta retirada); ppp.html servido sin `wdStats`; `/tmp/Risp.log`
  sin lineas PPP-WATCHDOG tras el arranque; admin 200, portal 302, unbound started;
  acceso por tunel wg1 (8081=200, ssh OK) y por WAN sin cambios.

## [2026-12-16] - Acceso remoto (/ip/remote): puerto destino configurable, wg* en el DNAT, exencion en MWAN y re-aplicacion al arrancar

Sintoma: 10.7.0.16:8082 no abria el CPE 192.168.10.194 tras retirar wg0.

- `src/handlers/ppp.rs`
  * DNAT con puerto destino configurable: POST /api/ip/remote acepta `port`
    (default 80, valida 1-65535); regla `8082 -> <ip>:<port>`.
  * La regla 443 (`Risp-remote-https`) solo se crea si port == 80.
  * `iifname { "wg*", "eth1" }` (antes `{ "wg0", "eth1" }`; wg0 ya no existe).
  * Estado persistente `/etc/Risp/remote.json` {"ip","port"} (0600 atomico);
    lectura con fallback al `/tmp/Risp-remote.txt` legado (port 80).
  * `remote_reapply()`: re-aplica el DNAT al arrancar (antes se perdia en cada
    start/reboot porque init_hotspot_nft borra la tabla inet hotspot).
  * Errores reales de `nft` devueltos (antes `let _ =` silencioso).
- `src/main.rs`: llama a `ppp::remote_reapply()` tras `init_hotspot_nft()`.
- `src/handlers/mwan.rs` (hallazgo de la prueba): MWAN marcaba con numgen TODO
  trafico nuevo (mangle -150) y las ip rules 1401/1402 enviaban el DNAT
  8082/443 a tabla wan1/wan2 (se perdia). Nuevas reglas:
  `iifname { "wg*", "eth1" } tcp dport { 443, 8082 } return` antes del reparto,
  y `iifname "wg*" ip daddr 10.7.0.0/24 accept` (antes `iif wg0`).
- `static/pages/ip.html`: campo "Puerto del CPE (destino)" (default 80); estado
  y mensajes muestran `8082 -> ip:puerto` (y 443 solo si puerto 80).
- Dato en Alpine: `/etc/Risp/mwan.json` `wg_iface` wg0 -> wg1 (paraba el error
  cada 30 s "wg set fwmark fallo: No such device"; ahora ancla wg1 a la WAN activa).
- Pruebas: port 80 -> 8082=302 desde la PC; port 90 -> regla solo 8082:90 y sin
  443 (CPE no escucha 90 -> refused, esperado); restart re-aplica solo; validaciones
  400 (puerto 0/abc/70000, IP fuera de rango); salud 200/302, 31 pppd, COA OK.
- Detalle completo: `Revision-risp.md` §21 + este changelog (el plan de trabajo se elimino
al aplicarse; queda en el historial git).

## [2026-12-15] - WireGuard: alta de interfaz cliente 161.97.67.63, enable/disable (iface y peer), sin DNS, peers unificados en la UI

Operador: alta de wg1 desde la UI con el conf entregado (10.7.0.16/32 ->
161.97.67.63:51820 con PSK), wg0 retirada y recreada ficticia, y habilitar /
deshabilitar interfaz y peer desde la interfaz.

- `wireguard.rs`:
  * `peers_add` ya NO rechaza `AllowedIPs 0.0.0.0/0` ni `10.7.0.0/24`
    (sigue rechazando `::/0`). `create` acepta cualquier CIDR valido
    (p.ej. `10.8.0.3/24`); antes solo `/32`.
  * `write_conf` NO escribe `DNS` (el DNS lo gobierna unbound/dnsmasq; evita
    el fallo de wg-quick con resolvconf). El campo `dns` del JSON se ignora.
  * Retiradas las protecciones hardcodeadas de wg0 (delete / peers / editar).
  * Persistencia de boot por stanza en `/etc/network/interfaces`
    (`auto X` + `pre-up wg-quick up X`) con limpieza del symlink init.d /
    rc-update viejo -> owner unico.
  * Nuevos endpoints `POST /api/wireguard/interfaces/{enable,disable}`
    (wg-quick up/down; conserva .conf y json al deshabilitar).
  * Nuevos endpoints `POST /api/wireguard/peers/{enable,disable}`: el peer
    lleva `"enabled"` en `wg-peers-<n>.json`; deshabilitar lo quita del kernel
    y del .conf (no arranca al boot), habilitar lo re-aplica si la iface vive.
  * `GET /api/wireguard/interfaces` enumera `/etc/wireguard/*.conf` + kernel y
    devuelve `enabled`, `dns` y `mtu` reales del .conf.
  * `GET /api/wireguard/peers/<n>` devuelve `enabled` y lista tambien los
    peers persistidos que no estan en kernel (iface/peer deshabilitado).
  * `peers_add` / `peers_delete` persisten aunque la interfaz este deshabilitada.
- `static/pages/wireguard.html`:
  * Sin campo DNS en el alta de interfaz; badge enabled/disabled y boton
    Enable/Disable por interfaz.
  * Peers: eliminado el `<select>` de interfaz; tabla unica con columna
    Interface (wg0 y wg1 juntas), Enable/Disable y [x] por peer, y el modal de
    alta pide la Interface.
- Deploy verificado en Alpine (build 2m06s, 0 warnings, 1 instancia):
  * Prueba real: wg0 arriba con datos ficticios NO conecta (0 B recibidos);
    wg1 habilitada conecta (handshake ~5 s) y desde la PC `wg-quick up wg1`
    hay ping 0%, `http://10.7.0.16:8081` = 200 y ssh OK.
  * Deshabilitado el peer ficticio de wg0 y luego wg0: conf sin `[Peer]`,
    json con `"enabled": false`, sin stanza, `wg show interfaces` = wg1.
  * Salud: 28 pppd, COA-POLL OK, portal 302, unbound started, default eth0.
- Recopilacion y estado: `Revision-risp.md` §21 y este changelog. Los planes de trabajo se
  eliminaron al aplicarse (siguen en el historial git); el watchdog PPP se retiro el
  2026-12-16 (ver entrada de arriba y Revision-risp H30).
  Backups con claves en `/root/wg-backup-risp/` (600), fuera del repo.

## [2026-10-07] - Segunda limpieza: codigo muerto + `.bak` acumulativos del apply PPP-RADIUS

Segunda pasada pedida por el operador ("dale otra revisada por si quedo algo"). Fuente: los
**3 warnings del compilador** + barrido de `/etc`, `/tmp`, `/var` (build con `touch` para forzar
los warnings).

- **Codigo muerto en `adfiltro.rs`** (los 3 warnings "never used"): `use std::path::Path;`,
  `const LEGACY_CONF` (`/etc/unbound/unbound.conf.d/adblock.conf`, ya inexistente) y
  `fn cidr_de_gw()`. Borrados -> build **0 warnings**.
- **Backup acumulativo en `ppp_radius.rs`**: `backup_file()` creaba un `.bak-<epoch>` por apply
  (27 ficheros en `/etc/ppp/` y `/etc/radiusclient/`, 4 744 B, todos del 2026-09-29). Como los 3
  ficheros son **regenerables** desde `ppp-radius.json`/`radius-servers.json` y la norma del
  operador es NO acumular respaldos (precedente H34 en AdFiltro), se elimina la funcion, sus 3
  llamadas y el import `PermissionsExt` -> los 27 `.bak` borrados. `system.rs` conserva su
  `.bak-ts` en `/api/system/import` (restauracion explicita; no ha generado residuos).
- **Otros residuos**: `/tmp/_e.out` (826 B) borrado. Se CONSERVAN a proposito:
  `/var/log/adfiltro.log` (29,6 MB, dentro de su `max_log_mb`), `/var/log/Risp-reboot.log`,
  `/var/run/ppp-mac-ppp*` e init scripts `pppd`/`rp-pppoe`/`wg-quick` (no estan en el runlevel).
- **Deploy verificado**: build 2m00s **sin warnings** (antes 3); binario 12:56:43 > fuente
  12:54:43; 1 instancia (pid 23354, exe sin " (deleted)"); admin 200 / portal 302; 30 PPP + 30 ifb;
  `nft list tables` = inet hotspot + inet mwan; 0 ERROR/PANIC.
- **Prueba funcional del apply** (lo delicado): md5 de los 3 ficheros NAS -> `POST
  /api/ppp/radius/apply {"restart":false}` -> `{"ok":true,"applied":true}` con los 3 ficheros
  **byte-identicos** y **0 `.bak` creados**; sesiones PPP intactas. Detalle: `Revision-risp.md`
  §20.5-bis.

## [2026-10-07] - Limpieza de 2 residuos del sistema (symlink colgante + adblock.conf muerto)

Orden del operador ("limpia lo pendiente"). Ambos verificados INERTES antes de borrar (sin
copia de respaldo: la norma es no acumular `.tar.gz`; el registro es `Revision-risp.md` §20.5).

- **`/etc/runlevels/default/mwanbalance`** (symlink colgante -> `/etc/init.d/mwanbalance`, que
  no existe desde el retiro del mwan-agent): `rc-status default` no lo listaba y habia 0
  referencias a `mwanbalance` en `/etc/crontabs`, `/etc/local.d`, `/etc/periodic`, `/etc/init.d`,
  `/usr/local/bin` y `/etc/network`. **Borrado** -> el runlevel default queda
  `acpid crond dnsmasq local ntpd sshd unbound` y **0 symlinks colgantes** en los 4 runlevels.
- **`/etc/unbound/unbound.conf.d/adblock.conf`** (3 825 214 B, 2026-08-30, 80 873 zonas): el
  `unbound.conf` solo incluye `adfiltro-zones.conf`; `grep -rn adblock.conf` en `/etc/unbound`,
  `/etc/local.d`, `/usr/local/bin`, `src/` y `scripts/` = 0 usos reales. **Borrado** -> queda solo
  `adfiltro-zones.conf` (315 036 B). En `src/handlers/adfiltro.rs:29` queda una const
  `LEGACY_CONF` SIN USAR (residuo de codigo, no aplicado: requiere rebuild+restart).

Verificado despues: `unbound-checkconf` sin errores, `rc-service unbound status` started,
`nslookup example.com 127.0.0.1` resuelve, AdFiltro `zonas_cargadas` 6540 (sin cambios),
admin :8081=200 / portal :80=302. **NO se toco el MTU mixto de las PPP**: no es residuo ni lo fija
el codigo (`grep 1480 src/ scripts/` = 0), es el MRU que negocia cada CPE (el hijo pppd lleva
`mru 1492 mtu 1492`).

## [2026-10-07] - Correccion COMPLETA de la documentacion contra el sistema real (81 hallazgos)

Auditoria doc-por-doc del repo contra el sistema REAL (Alpine, solo lectura) + el codigo,
con 3 subagentes y verificacion propia. Resultado: 19 de 21 documentos con desajustes
(19 [ALTA], 40 [MEDIA], 21 [BAJA], 1 no verificado). Codigo/UI/endpoints/frontend/logica:
SIN desajustes (88 rutas .route(), 86 paths, 75 /api/, 53 GET todas 200 JSON, 22 handlers,
0 handlers huerfanos, 0 fetch() muertos, 10 docks + 33 subnav reales).

- **Patron 1 — conteos**: "81 rutas (69 /api/) / 21 handlers / 20 modulos / 764 lineas" era
  falso en 7 documentos -> real **88 .route() (86 paths, 75 /api/), 22 ficheros de handler
  (21 modulos + mod.rs), 787 lineas en main.rs**. Corregido en README, MEMENTO, STRUCTURE,
  docs/README, docs/backend, docs/frontend, docs/panel-pages-map, docs/ARRANQUE-Risp.
- **Patron 2 — cookie del hotspot**: los docs describian `hs_session = base64(user:pass:mac)`;
  el codigo (desde 2026-08-04) usa **base64(user:mac)** y el password NO viaja
  (`hotspot.rs:1175`). Corregido en docs/hotspot.md (x2), docs/hotspot-connection-logic.md (x2),
  docs/GUIA-SISTEMA.md.
- **Patron 3 — AdFiltro/AdBlock**: se declaraba "sin codigo que lo regenere / opcion A
  PENDIENTE / mode unbound / StevenBlack 80 873 activa / UI /system/adblock". Real:
  **implementado** (`adfiltro.rs`, 7 rutas `/api/adfiltro/*`), mode **`opcional`**, lista
  **AdAway 6540** activa, UI en **IP -> AdFiltro**; el `adblock.conf` de 3,8 MB sigue en disco
  pero unbound YA no lo incluye. Reescrito en docs/network.md, README, docs/GUIA-SISTEMA,
  docs/ADFILTRO (F8 "planificado" -> hecho).
- **Patron 4 — `dns2`**: 3 docs + los ejemplos de config decian `8.8.8.8`; el real es `""`
  (D5, para que los clientes no esquiven AdFiltro) -> corregido tambien en
  `pppoe-server-options` (ms-dns secundario eliminado en los ejemplos).
- **Patron 5 — submenus/accesos desfasados**: IP con "DNS" (real: Addresses, Routes, ARP,
  DHCP Leases, Pools, AdFiltro, Remote), Firewall 3 submenus (real 1: nftables), System 9
  (real 6) en README + MEMENTO + GUIA; docs/frontend decia "dock inferior + subnav superior"
  (es topnav arriba + subnav abajo).
- **Patron 6 — credenciales**: `docs/radius.md` publicaba una **credencial SSH real del hub**
  (en un repo de GitHub) -> eliminada y sustituida por "solo con autorizacion, no versionada";
  el secret RADIUS se marca como placeholder en los 6 sitios que lo daban como valor real.
- **Otros**: `redirect.html`/`rlogin.html` citados como existentes (no existen);
  `HsProfile`/`get_active_profile()`/`spawn_interim_task()` NO existen (-> `spawn_interim_global()`
  + `restore_and_spawn_interims()`) y la tabla de lineas de hotspot.rs estaba entera desplazada;
  "MWAN cada 10s" -> 30 s; `ServeDir` en `/static` (no `/Risp/`); idle 3600 -> 600 s;
  attr 28 (Idle-Timeout) "no se parsea" -> SI se parsea; MTU/ifb "32" -> 30; tamanos de config
  (hotspot-server 360->399 B, adblock 619->1086 B, ppp-radius 272->265 B); "3 EAP225" -> 7;
  mock python `:9000` inexistente; `STRUCTURE.md` daba export/import como PENDIENTE (ya existe
  como `/api/system/export|import`); `docs/README.md` no listaba 6 documentos y decia "H1-H24"
  (ya H1-H34).
- **NO se toco a proposito**: `docs/REALIDAD-ALPINE-2026-09-25.md` es un snapshot FECHADO ->
  solo se le anadio una cabecera de vigencia (no se reescriben los datos); las entradas
  historicas de `CHANGELOG.md` y de la tabla de `Revision-risp.md` se dejan como estan; y se
  **revirtio** una "correccion" erronea: el CHANGELOG confirma que eth2 SI tuvo
  `192.168.30.1/24` (se habia marcado como "nunca existio").
- Verificacion: `python3 -m json.tool` OK en los 6 ejemplos; 22 ficheros, 0 en `src/`/`static/`
  (solo docs + CHANGELOG); grep final de los tokens obsoletos = 0 restos fuera de lo historico.

## [2026-10-07] - Paridad repo ↔ sistema verificada + docs alineados con la realidad

- **Paridad verificada al 100 %** (solo lectura): HEAD PC = HEAD Alpine = `origin/main`
  = 12d2666; hashes de tree/blob idénticos en los dos lados (`src`, `static`, `templates`,
  `docs`, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `scripts`, `README.md`,
  `Revision-risp.md`); scripts instalados idénticos al repo byte a byte
  (`/etc/local.d/Risp-red.start`, `/etc/ppp/ip-up`, `/etc/ppp/ip-down`); binario más nuevo
  que el fuente y proceso sin " (deleted)". Único "modificado" en Alpine: `M Cargo.lock`
  (artefacto de build). Detalle en `Revision-risp.md` §20.2.
- **`/etc/Risp/ip-bindings.json` vaciado por el operador** (2026-10-07 01:40): quitó desde
  el panel las EAP225 que estaban en Hotspot → IP Bindings. Verificado en vivo: fichero
  `[]`, **0 reglas nft con comment `Risp-ib`**, sin restos de esas IP/MAC en el ruleset,
  `/api/hotspot/ip-bindings` = `[]` y hotspot intacto (admin 200 / portal 302). Los APs
  siguen cubiertos para el controlador por el bypass por IP/puertos (`bypass-ips.json`,
  comment `Risp-bypass`), lista independiente. Detalle en `Revision-risp.md` §20.3.
- **3 desajustes de documentación corregidos (solo docs; cero `src/`/`static/`)**:
  * `docs/config-examples/ip-bindings.json`: mostraba 1 binding EAP225 → ahora `[]` como la
    realidad; el formato de una entrada pasa a `docs/config-examples/README.md`.
  * `docs/ARRANQUE-Risp.md`: "3x EAP225-Outdoor" → **7x EAP225-Outdoor**
    (.10 .51 .113 .119 .129 .186 .211) + TL-WR840N (.240) + Archer_C9 (.69) con lease.
  * `docs/REALIDAD-ALPINE-2026-09-25.md`: anotado que sus entradas de `ip-bindings.json`
    son históricas (snapshot) y hoy el fichero es `[]`.
- Recordatorio operativo (`Revision-risp.md` §20.6): todo cambio hecho desde la UI
  (bindings, bypass, MWAN, pools) debe quedar anotado con fecha aquí o en el doc vivo, y
  antes de dar por bueno un deploy correr `scripts/repo-parity-check.sh`.

## [2026-10-06] - Fix speedtest de WANs (HOME del CLI Ookla) + error del frontend

- **Speedtest WAN — daemon sin HOME** (`src/handlers/system.rs`): el CLI oficial
  Ookla 1.2.0 aborta (`terminate ... std::logic_error: basic_string::_M_construct
  null not valid`) si `HOME` no esta en el entorno. El daemon arranca sin `HOME`
  (nohup/OpenRC) pero desde shell si lo tiene, por eso medía a mano y fallaba por
  API en **ambas** WAN (no solo wan2). Reproducido: `env -u HOME speedtest ...` =
  mismo abort; con `HOME=/root` funciona. Fix: `Command::new(SPEEDTEST_BIN)
  .env("HOME", env::var("HOME").unwrap_or("/root"))`. Ademas, si el CLI falla sin
  stderr, el error ahora incluye stdout/exit code (antes salia vacio).
- **Frontend** (`static/pages/interfaces.html`, `runSpeedtest`): el backend
  responde **texto plano** en los 500 y el JS hacia `r.json()` -> el usuario veia
  `Unexpected token 's', "speedtest fallo: ..." is not valid JSON`. Ahora se lee
  `r.text()` y se comprueba `r.ok` (el error real se muestra tal cual).
- Verificado en Alpine: `POST /api/system/speedtest {wan:wan1|wan2, n:1}` = 200
  con rondas (wan1 ~11/15 Mbps, wan2 ~94/38 Mbps).
- Diagnostico asociado (solo lectura): WAN2 eth1 estaba `down` en MWAN porque su
  gateway no respondia ARP (mwan.json `status:"down"` -> nft marcaba el 100% de
  los flujos nuevos a eth0); tras reconectar eth1 quedo `up` y el reparto
  0-49->mark1/eth0, 50-99->mark2/eth1 con conntrack ~48/52.

## [2026-09-25] - H13 (restart nativo de PPPoE) y H14 (dnsmasq sin DNS en 5353)

- **AdFiltro (IP) — filtrado DNS nativo, F1–F8** (2026-09-29):
  * **H34 (2026-09-29) — fuera la copia de seguridad del apply.** Revisado con 4 pruebas
    (coste de la copia, `unbound-checkconf` como pre-chequeo, fallo de ejecución con logfile
    inaccesible y revert automático con fallo provocado): el estado es **regenerable** desde
    `/etc/Risp/adblock.json` + `adblock-data/`, así que se eliminan la copia en disco
    (`/etc/Risp/adblock-data/rollback/`), el revert por ficheros, el endpoint
    `POST /api/adfiltro/restore` y el botón "Restaurar copia anterior" de la UI.
    `aplicar_config()` guarda la config nueva, aplica y, si el autotest falla, **regenera la
    config previa completa** (zonas + unbound.conf + DNS entregado + nft) y devuelve el error.
    De paso corrige un fallo real detectado en las pruebas: antes, tras un apply fallido el
    fichero de config quedaba con el modo nuevo mientras el runtime había revertido
    (desincronía config/estado); ahora siempre concuerdan.
  * **F8 (2026-09-29)**: página **IP → AdFiltro** en `static/pages/ip.html` (sección
    `sec-ip-adfiltro`, subnav `AdFiltro`) con 6 bloques + automatización: estado (modo, zonas,
    RAM de unbound, autotest, última/próxima actualización), selector de modo (Desactivado /
    Opcional / Forzado) con confirmación y traza de los pasos, DNS públicos, listas
    (alta, toggle, "Actualizar ahora" y por fila), dominios whitelist/blacklist, métricas de
    bloqueos (total, hotspot, PPPoE, "otros", top-25) y restauración de la copia anterior.
    Nuevo `POST /api/adfiltro/lists` (alta/edición/toggle de listas).
  * **H33 — IP → DNS ELIMINADA** en el mismo despliegue: sección `sec-ip-dns`, JS
    `loadDNS`/`mostrarAddDNS`/`deleteDNS` y rutas `/api/dns` (`dns::list`/`dns::add`).
    `src/handlers/dns.rs` conserva solo `sync_dnsmasq_iface()`. Subnav de IP:
    Addresses · Routes · ARP · DHCP Leases · Pools · **AdFiltro** · Remote.
    Motivo: la gestión DNS de los clientes vive ahora en AdFiltro (estados + listas + DNS
    públicos); no queda hueco funcional. Sin errores de build, `admin=200`, `/api/dns` ya no
    existe (la SPA devuelve HTML) y los 7 endpoints de AdFiltro responden 200.
  * `log-local-actions: yes` + `logfile: /var/log/adfiltro.log` en unbound (el `reload` NO
    reabre el logfile: con el log activo se hace `restart`, tras crear el fichero y ponerlo a
    nombre del usuario `unbound`; el gate transaccional valida con `unbound-checkconf` y
    revierte si el autotest falla).
  * Colector **nativo** (task cada 5 s, sin cron): lectura incremental del log, top-25 de
    dominios, totales por segmento (hotspot / PPPoE / otros) y truncado a `max_log_mb` (32 MB).
    Endpoint `GET /api/adfiltro/blocked`.
  * **Prueba completa opcional -> forzado -> off (restaurado a opcional)** con socket de origen
    explicito: dominio de la lista BLOQUEADO en hotspot y PPPoE, RESUELVE en LAN y WG,
    `google.com` OK desde los 4; en `off` vuelve a resolver desde los 4 y el DNS entregado pasa
    a `9.9.9.9,1.1.1.1`; en `forzado` 8 reglas nft con **0** que afecten a wg/eth.
  * Metricas reales: **866-895 bloqueos** (618 PPPoE / 248 hotspot / **0 "otros"** = WG y LAN
    nunca bloqueados), top `googleads.g.doubleclick.net` (140), `pangle.io` (95),
    `ms.applovin.com` (85).
  * Pendiente: F7 (auto-actualizacion 168 h), F8 (UI IP -> AdFiltro), F9 (doc dedicada).
  * Nuevo modulo `src/handlers/adfiltro.rs` + API
    `/api/adfiltro/{status,config,mode,domains,update,restore}` (registrado en main.rs/mod.rs).
  * El filtro son zonas locales de unbound dentro de un **`view` "clientes"** asignado por
    `access-control-view` SOLO a hotspot (192.168.10.0/24) y PPPoE (192.168.20.0/24).
    **WireGuard (10.7.0.0/24) y LAN quedan fuera**: si se perdiera el acceso remoto no habria
    forma de entrar (no hay acceso fisico). Verificado con socket de origen explicito.
  * Aplicacion **transaccional**: copia de seguridad -> escribir -> `unbound-checkconf` ->
    swap -> `rc-service unbound reload` -> autotest (zona `adfiltro-selftest.test`) ->
    **revert automatico** si el autotest falla. Nunca toca `interface`/`access-control`/wg0.
  * Estados: **opcional** (DNS entregado = gateway) · **forzado** (ademas nft: 53 redirigido al
    gateway y 853 bloqueado, SOLO br0/ppp*) · **off** (DNS publicos configurables, por defecto
    9.9.9.9 y 1.1.1.1, entregados por dnsmasq y `ms-dns`).
  * **D5**: PPPoE ya no recibe `ms-dns 8.8.8.8` (sin bypass del filtro).
  * Lista base **AdAway** (publicidad movil) -> 6 540 zonas; RSS de unbound 52 -> 19,7 MB.
    StevenBlack y OISD quedan como listas configurables (desactivadas).
  * Verificacion en vivo: dominio de la lista BLOQUEADO desde hotspot y PPPoE; RESUELVE desde
    LAN y desde WG; `google.com` resuelve desde los 4 origenes; dnsmasq `--test` OK; nft del
    modo forzado = 8 reglas, 0 que afecten a wg/eth.
  * Pendiente: F6 (listado nativo de dominios bloqueados), F7 (auto-actualizacion 168 h),
    F8 (UI IP -> AdFiltro), F9 (doc dedicada).
- **H32 — accounting: menos ruido y con tipo explicito** (2026-09-26):
  * Antes: 2 lineas por paquete (`[ACCT] acc-interim sent to ...` + `[ACCT] sent N bytes`) y sin
    etiqueta legible del tipo -> 39 452 lineas en el log (~14,5/min), el 48 % del total.
  * Ahora: UNA linea por paquete con tipo explicito y datos para correlacionar:
    `[ACCT] Interim user=TD5U ip=192.168.10.196 sid=Risp-TD5U-1790509964-4089481128 ->
     161.97.67.63:1813 (113B, time=13768s, rx=..., tx=...)`.
    Start y Stop se registran SIEMPRE; Interim 1 de cada `INTERIM_LOG_EVERY` (=5); cualquier
    error de envio, SIEMPRE (linea `FALLO`). Se elimino la linea redundante "sent N bytes".
  * Medido despues del deploy: 6 lineas ACCT en 5 min (~1/min, -93 %) y el log total baja de
    ~71 a ~14 lineas/min. Sin cambios funcionales en el envio al hub (1813, misma sesion/id).
- **H30 — watchdog de PPP marcado para monitoreo** (2026-09-26):
  * Datos: 116 evaluaciones y 0 acciones reales en 32 h -> hoy es red de seguridad, no
    mecanismo activo. Criterio objetivo: 0 acciones a los 30 dias (revision 2026-10-26) =
    candidato a eliminacion.
  * Implementado: `stats_snapshot()` calcula desde `/tmp/Risp.log` (ventana, evaluaciones, acciones,
    ultima accion, veredicto); resumen cada 12 h en el log (`[PPP-WATCHDOG] resumen 12h: ...`);
    `GET /api/ppp/watchdog`; linea de estado en la pestana PPP -> Server.
- **Revisión completa del flujo hotspot** (2026-09-26, ver Revision-risp H31/H32):
  * Portal :80, login, sesiones, cookie y CoA: todos los tramos con evidencia en el log.
  * 235 `acc-start` / 234 `acc-stop` / 13 453 `acc-interim`; set nft `hotspot_auth` con 1 entrada
    por sesion; CoA en modo poll sincronizado (hub: 10 sesiones = nuestras 10).
  * Observaciones: 76 fallos de reauth por cookie (69 = 2.o equipo del mismo usuario con
    `shared_users=1`) y logging de accounting = 48 % del log.
- **H29 — visibilidad del QoS de PPP** (2026-09-26):
  * `apply_qos_ppp`, `qos_radius_apply` y `qos_cleanup` escribian por `eprintln!` (stderr) y
    Risp corre con `> /dev/null 2>&1`: esas trazas se perdian -> imposible auditar el QoS por
    cliente. Ahora usan `zlog!` (stderr + `/tmp/Risp.log` con fecha UTC).
  * `GET /api/ppp/logs` (pestana PPP -> Logs) incluye ademas las lineas nativas `[PPP-...]`
    (ultimas 40) ademas de las de `pppd`/`pppoe-server`.
  * Verificado en vivo re-aplicando el QoS de un cliente real por la misma via que `ip-up`
    (mismos valores, idempotente): `[PPP-RADIUS-QOS] CiroCampos@Hu@ppp0 ip=192.168.20.35
    raw=1M/4M 2M/5M -> up=1M down=4M ceil_up=2M ceil_down=5M` y el tc sin cambios.
- **H28 — una sola perilla: `shared_users` manda sobre las cookies** (2026-09-26):
  * `save_cookie_entry()` ya no fija el tope en 1: conserva las `shared_users` cookies mas
    recientes por usuario (1->1, 2->2, 3->3; 0 = sin tope), mismo criterio que
    `make_room_for_session()` para las sesiones.
  * `prune_cookies_to_limit()` al guardar la config del hotspot: bajar el valor poda lo ya
    guardado (`[COOKIE] Poda por shared_users=1: 53 -> 52 cookies`); subirlo no borra nada.
  * Log por guardado con el tope en vigor: `[COOKIE] Guardada: X mac=Y ... (tope
    shared_users=N; usuario A -> B cookies)`.
  * VERIFICADO EN VIVO con los 2 equipos de 7PYW: con `shared_users=2` -> 2 sesiones y 2
    cookies simultaneas, 0 `[HOTSPOT-SHARED]` en 180 s (antes 19 en 45 min); al volver a 1 ->
    poda inmediata a 52 cookies y 0 duplicados. Dejado en 1 por orden del operador.
- **H27 — una sola cookie por usuario** (2026-09-26):
  * Causa: se guardaba una entrada por (usuario, MAC). Como los moviles usan MAC aleatoria
    privada (2a:, 4a:, 42:, aa:, 9e:, d6:...) un mismo cliente acumulaba 4-5 cookies y el panel
    mostraba "varias cookies con el mismo usuario" (76 cookies / 51 usuarios / 17 con >1).
  * `save_cookie_entry()` ahora elimina las anteriores del mismo usuario (la ultima MAC manda) y
    lo registra: `[COOKIE] Guardada: X mac=Y expira en +Zs (1 por usuario; reemplazadas N)`.
  * PURGA APLICADA en vivo: 76 -> 52 cookies (24 eliminadas), 0 duplicados; verificado que el
    reauth sigue OK (20 `reauth ok` reales, p. ej. 7PYW con sus 2 MACs).
  * AVISO: la alternancia entre dos equipos de la misma cuenta NO se debe a las cookies sino a
    `shared_users=1` (19 lineas `[HOTSPOT-SHARED] 7PYW ... reemplazando la mas antigua`). Con
    una cookie por usuario, el 2.o equipo obliga a re-loguear al 1.o. Opciones: A) subir
    `shared_users` a 2; B) cookie+sesion por MAC (contar por `client_mac`); C) dejarlo igual.
    Ver Revision-risp.md 19.6.
- **H25 CRITICO — el reauth por cookie NUNCA funciono** (2026-09-26):
  * La cookie es `base64("user:mac")` (MAC en notacion `xx:xx:xx:xx:xx:xx`). Partir por `':'`
    es ambiguo: con `split(':')` la MAC leida era `"de"` y con `rsplit_once(':')` era `"7b"`,
    asi que `cookie_entry_exists()` nunca encontraba la entrada server-side y el
    auto-reconexion caia SIEMPRE a login (bug latente desde el cambio de formato del 08-04).
  * FIX: `hotspot::split_cookie_token()` parte por los ULTIMOS 6 campos (soporta username con
    ':' o '@') y se aplica en `auto_reconnect_from_cookie` (main.rs), `portal_root` y el guard
    CSRF de `portal_logout`.
  * VERIFICADO EN VIVO con cliente simulado (IP local + ARP estatica en br0 + cookie de
    prueba): usuario inexistente -> `motivo=no-existe-server-side` con user/MAC CORRECTOS;
    entrada temporal con password invalida -> `motivo=radius-rechazo msg=Usuario no
    encontrado` (recorrio parseo + cookie + password + Access-Request real, sin crear sesion).
    Residuos de la prueba: 0. Ver Revision-risp.md §19.
- **H26 — trazabilidad de accesos por cookie** (2026-09-26):
  * Lineas canonicas: `[HOTSPOT-COOKIE] cookie ok ... via=ROOT|FALLBACK`,
    `[HOTSPOT-COOKIE] reauth ok user=... mac=... ip=... up=... down=...` y
    `[HOTSPOT-COOKIE] (cookie|reauth) fallo user=... mac=... ip=... motivo=...` con `motivo` =
    `no-existe-server-side` | `sin-password-server-side` | `mac-no-coincide` | `radius-rechazo`.
    El caso "MAC no coincide" en `portal_root` antes NO se registraba.
  * `COOKIE` anadido al filtro de Hotspot->Logs (antes el exito solo aparecia de rebote por la
    palabra RADIUS y los rechazos no se veian).
  * Documentado en `docs/hotspot.md` (flujo, TTL 7 dias con refresco al dia 6) y en
    `docs/hotspot-connection-logic.md` (tabla de lineas y como diagnosticar).
- BARRIDO PROFUNDO DEL SISTEMA + SINCRONIZACION (Revision-risp.md §18, 2026-09-26):
  * QoS VERIFICADO en vivo: `tc qdisc htb` en `ifb_pppN` (32 ifb), clase por cliente
    `1:<1000+octeto>` con rate/ceil del VSA RADIUS (ej. `1:1049 rate 1Mbit ceil 2Mbit`) y
    filtros `u32` por IP. El rate/ceil de RADIUS se aplica realmente por sesion.
  * Eliminados huerfanos de /etc: `zpot-vlans.json`, `zpot-ppp-profiles.json`,
    `zpot-ppp-secrets.json` (sin referencias en el codigo).
  * Cabeceras obsoletas corregidas a "Generado por Risp": `/etc/radiusclient/radiusclient.conf`,
    `/etc/radiusclient/servers`, `/etc/ppp/pppoe-server-options` (decian "SOFTWAR") y
    `/etc/ppp/pap-secrets`, `/etc/unbound/unbound.conf` (decian "Zpot-RS").
  * Confirmado que `/etc/Risp-ppp-secrets.json` esta EN USO (`ppp.rs` SECRETS_JSON_PATH).
  * Repo/docs sincronizados con el estado real: cabeceras, cron VACIO, pool -N 101 (.100-.200),
    bypass-ips.json con 7 entradas (el ejemplo tenia 1), MWAN numgen random + wan1/wan2 +
    ip rule 1401/1402, QoS tc real, adblock activo por unbound sin generador (opcion A
    pendiente con UI /system/adblock). Eliminadas las referencias a Zpot/SOFTWAR/Zig,
    mwan-agent, mwanbalance, walled-garden.json, controladores.json, ppp-zombie-watchdog.sh,
    verify-after-reboot.sh, Risp-watchdog.sh, init.d-pppoe/rc-service pppoe, :8080/:5353/:9001
    y "FreeRADIUS local". UNICA excepcion: la URL funcional `/zpot-coa/` del `coa_poll_url`
    (endpoint del hub EN USO; no renombrar sin migrarlo).
- LIMPIEZA FINAL + DEPURACION DEL REPO:
  * Eliminado `/root/backup-Risp-20260830-045200/` (4,9 MB) -> `/root` queda solo con `Risp/`.
  * Depurados 23 ficheros de documentacion muerta del repo (Revision-risp.md §16):
    `docs/auditoria/*` (11), `AUDITORIA-COMPLETA.md`, `GUIA-AUDITORIA.md`,
    `PENDIENTES-REVISA.md`, `REVISION-REPO-2026-09-13.md`, `post-reboot-reviews.md`,
    `bugs-2026-08-03-hang.md`, `PORT-OPENWRT.md`, `developertools/` (3) y un plan caducado en
    `.hermes/plans/`. Referencias cruzadas e indice de `docs/README.md` actualizados; el
    historial sigue en git.
  * Segunda revision completa del sistema (§17): runlevel, puertos (:80/:8081/:22/:53/:51820/udp
    y DHCP :67), cron VACIO, /etc/local.d + /usr/local/bin (solo speedtest), red completa
    (eth0/eth1 estaticas, br0, br0.881, wg0 keepalive), tablas wan1/wan2 + ip rule 1401/1402,
    nft hotspot+mwan, master pppoe `-N 101`, 30 ifaces = 30 pppd, /dev/ppp, unbound :53,
    dnsmasq port=0 (115 leases), Risp 200/200 (pid 26057, 13 FDs, RSS 4,6 MB), 10 sesiones
    hotspot, 0 panics, 11 JSON en /etc/Risp, 0 restos .bak/.old/.tar.gz en todo el FS.
    Load 7,2 con 56% idle = carga "sys" de los procesos pppoe por sesion, sin cuello real.
- LIMPIEZA GLOBAL DE HUERFANOS Y RESPALDOS (~460 MB liberados, Revision-risp.md §15):
  * `/root/Risp/target/debug/` (450 MB: artefactos del crate con el nombre viejo `zpot`;
    el build en uso es `target/release/Risp`).
  * Arbol Go del mwan-agent retirado: `/root/cmd`, `/root/mwan-agent.go`, `/root/go.mod`
    (`module zpot-backend-alpine`), `/root/mwan-build/`, `/var/log/mwan-agent.log`.
  * `/etc/zpot.bak-20260830/`, `/root/hotspot/` (copia vieja del portal; el real es
    `/root/Risp/static/hotspot`), `/var/log/pppoe-server.log` (0 B).
  * `.bak` de sistema: Cargo.lock, dnsmasq.conf (x4), mwan.json, resolv.conf, fstab.old,
    ppp/pppoe-server-options, radiusclient/{radiusclient.conf,servers,dictionary}.
  * `/etc/Risp/controladores.json` (huerfano de codigo) y los respaldos de crontab.
  * ziavi (`/root/ziavi-agent`, `ziavi-config.json`, `.ziavi/`) — otro proyecto, sin uso.
  * TODOS los `.tar.gz` de respaldo (watchdog, etc-Risp, limpieza, mwan-agent, pppoe-openrc,
    verify-after-reboot): recuperables desde git (p.ej. `git show 6d19b41:scripts/Risp-watchdog.sh`).
  Conservado: `/root/backup-Risp-20260830-045200/` (respaldo deliberado del renombrado, con
  manifest.sha256 y restore.sh). Verificado post: Risp 200/200, 30 PPP, /dev/ppp, master pppoe,
  wg0, nft hotspot+mwan, ip rules, 115 leases, 0 panics, 11 JSON en /etc/Risp, 0 restos .bak.
- SCHEDULER VACIADO (H21): eliminadas del crontab las 5 lineas `run-parts /etc/periodic/<dir>`
  (15min/hourly/daily/weekly/monthly): los directorios estan VACIOS y no ejecutaban nada.
  Crontab queda sin tareas y `/api/system/scheduler` devuelve `[]`. Principio adoptado: cada
  entrada del scheduler se crea SOLO si un script la necesita. crond sigue corriendo.
- LOGS UNIFICADOS (H24): las tres vistas usan la misma tabla `Hora | Mensaje` con el helper
  compartido `window.logSplit` (app.js) que separa el prefijo de hora del syslog
  (`Sep 25 23:06:43`) y de `/tmp/Risp.log` (`[2026-09-25 21:23:02]`), resaltado de errores
  (reject/failed/timeout/error) y boton Refresh en las tres:
  * System -> "Logs sistema" (syslog, sin ruido PPP/hotspot)
  * PPP -> Logs (pppd/pppoe-server; se elimina la columna "Time" que siempre ponia "—")
  * Hotspot -> Logs (login/accept/reject/accounting/CoA)
  Verificado sobre el HTML servido: cabecera `Hora` + Refresh en las 3 y 53/50/80 lineas.
- SYSTEM -> USERS (H22 cerrado): se listan SOLO las cuentas con shell de login valido
  (se excluyen `nologin`, `false`, y los applets de BusyBox `sync`, `shutdown`, `halt`,
  `poweroff`, `reboot`), y se agrega la columna **Password** con el estado tomado de
  `/etc/shadow`: `definida` | `sin password` | `bloqueada` | `deshabilitada` | `desconocida`
  (con color; NUNCA se devuelve el hash). Verificado en vivo: la tabla muestra solo `root`
  con password `definida`.
- REVISION DEL DOCK SYSTEM (pedido del operador):
  * Scheduler (H21): las 5 tareas (`15min`, `hourly`, `daily`, `weekly`, `monthly`) son
    `run-parts /etc/periodic/<dir>` y esos directorios estan VACIOS en Alpine => no ejecutan
    nada (runs=0). Sin rotacion de logs por periodic (syslog rota por tamano).
  * Users (H22): la pestana lista `/etc/passwd` = cuentas LOCALES de Alpine (root + cuentas de
    sistema, nobody nologin); no son usuarios de clientes.
  * Logs (H23): `/api/system/logs` hacia `grep -iE 'pppd|pppoe|Risp|watchdog'` sobre
    /var/log/messages => se solapaba con PPP -> Logs. REORIENTADO: ahora muestra el syslog del
    sistema excluyendo el ruido de PPP/hotspot (kernel, dnsmasq, unbound, cron, sshd, Risp,
    errores) y la pestana se llama "Logs sistema".
- ADBLOCK: decision cerrada por el operador = opcion A (reactivar el generador en Risp + UI
  `/system/adblock`). Las alternativas (retirar el filtrado / congelarlo) quedan descartadas.
- **WATCHDOG EXTERNO RETIRADO** (decision del operador: "el sistema no cae solo"): se elimino
  `/usr/local/bin/Risp-watchdog.sh` y su linea de cron (`* * * * *`). Queda solo el watchdog
  NATIVO de PPP (`ppp_watchdog.rs`). Consecuencia asumida (H20): si Risp muere o se cuelga no
  se recupera solo -> portal :80 y admin :8081 caidos hasta intervencion manual y los clientes
  hotspot pierden la sesion en RAM (el PPP sigue). Respaldo con script + crontab previo:
  `/root/Risp-watchdog-retirado-20260925.tar.gz` (restaurar = copiar a /usr/local/bin + cron).
  Nota: contradice la regla previa del proyecto "Alpine a km: recuperacion SOLO automatica,
  NUNCA desactivar"; queda registrado en Revision-risp.md H20.
- **INCIDENTE H18 (CRITICO) — 39 min sin PPPoE**: al retirar el servicio OpenRC `pppoe`
  (H13) se perdio su `start_pre()` (`mknod /dev/ppp c 108 0`). Tras el reinicio real de las
  20:45 no existia `/dev/ppp`, pppd abortaba en cada intento ("Couldn't open the /dev/ppp
  device: No such file or directory") y cada sesion se cerraba al instante (Sent PADT):
  0 sesiones PPPoE de 20:45 a 21:24. Detectado al probar el watchdog (matar Risp). Arreglado
  por doble via: (1) `scripts/Risp-red.start` crea el nodo antes de arrancar el master y
  (2) `ppp::pppoe_start()` lo crea tambien (el boton/API repara solo). Verificado: mknod
  manual -> 29 sesiones en 45 s; tras rebuild+restart, 29 sesiones activas, master `-N 101`,
  0 panics, hotspot 9 activos, wg OK. Leccion: al retirar un servicio hay que revisar TODO lo
  que hacia su init (start_pre/stop_post/hooks), no solo los argumentos del demonio.
- **H19 (watchdog nunca corrio)**: `/usr/local/bin/Risp-watchdog.sh` estaba en modo 644 =>
  cron no podia ejecutarlo; el "0 intervenciones" no era salud, era inejecucion. Corregido:
  `+x` en el repo (git) e instalado 755. Prueba real (matar Risp a las 21:20:52): detectado y
  relanzado a las 21:21:02 -> 10 s de caida; log `OK pid=8877` / `Risp CAIDO - relanzando` /
  `Risp relanzado OK pid=9465`. Leccion anadida: `diff` no compara permisos; usar
  `stat -c '%a %n'` en el chequeo instalado-vs-repo.
- Watchdog con LOG DURABLE `/var/log/Risp-watchdog.log`: heartbeat horario
  (`OK pid=... fds=.../... http=ok ram=...`) + una linea por accion/incidencia.
- H13 REDISENADO: el boton "aplicar config RADIUS + reiniciar PPPoE" ya no usa
  `rc-service pppoe restart` (init de la era Zpot, leia el pool de
  `/etc/zpot/ppp-radius.json` — inexistente — y podia dejar dos master pppoe-server).
  Nuevo `ppp::pppoe_restart_native()`: para el master con el patron exacto
  `[p]ppoe-server -I` (SIGTERM + SIGKILL si no cede) y lo relanza con `pppoe_start()`,
  que lee el pool de `/etc/Risp/ppp-radius.json`. `ppp_radius.rs` lo invoca y loguea.
- Servicio OpenRC `pppoe` RETIRADO: `rc-update del pppoe default`, init eliminado
  (respaldo `/root/pppoe-openrc-retirado-20260925.tar.gz`, 0600) y `scripts/init.d-pppoe`
  fuera del repo. El arranque al boot lo hace `/etc/local.d/Risp-red.start` (guard
  `pgrep -f '[p]ppoe-server -I'`). Documentado en `docs/pppoe.md`.
  Runlevel default: acpid, crond, dnsmasq, local, ntpd, sshd, unbound.
- Verificacion sin cortar servicio: `POST /api/ppp/server/start` idempotente (mismo master
  PID 3408, 1 master, 32 sesiones ppp intactas) => la mitad "relanzar" queda probada.
  PENDIENTE: pulsar el restart real en ventana de mantenimiento (dropea las sesiones PPP por
  diseno) y confirmar reconexion de los CPE con el pool del config.
- H14 CERRADO: dnsmasq servia DNS en 5353 sin ningun upstream (`no-resolv`, 0 `server=`) y
  con ~1 paquete unicast/20 s; los clientes resuelven por unbound en 192.168.10.1:53.
  Aplicado `port=0` (solo DHCP) con respaldo `/etc/dnsmasq.conf.bak-h14-20260925`,
  `dnsmasq --test` OK. Despues: 0 sockets en 5353, :53 sirviendo, leases DHCP 80 -> 80,
  portal/admin 200, 32 sesiones PPP y wg0 intactos.
- Riesgo WireGuard revisado (a pedido, tras el corte de energia): wg0 ya tiene
  `PersistentKeepalive = 25` y `/etc/network/interfaces` trae `auto wg0` +
  `pre-up wg-quick up wg0`; los cambios de H13/H14 no tocan wg0, nft de wg ni el peer del
  hub. No se requirio ningun cambio para que el tunel vuelva tras apagon.
- SINCRONIZACION REPO <-> REALIDAD (encargo: "actualiza repo con lo de risp, no al reves"):
  snapshot verificado en `docs/REALIDAD-ALPINE-2026-09-25.md` y 47 archivos de documentacion
  alineados con el sistema real — puertos (:22/:53/:80/:8081/:51820, sin :8080/:5353/:9001),
  runlevel default, arranque (local.d + watchdog 1 min, wg0 por stanza de interfaces),
  PPPoE (-N 101, pool .100-.200, reinicio nativo, servicio OpenRC retirado), MWAN (numgen
  random 50/50, tablas wan1/wan2, ip rule 1401/1402, masquerade por marca, accept 10.7.0.0/24
  desde wg0), DNS/DHCP (unbound :53, dnsmasq `port=0`), RADIUS (hub externo, nas_identifier
  Risp, accounting sin respuesta, CoA poll con ruta heredada `zpot-coa` EN USO), estado real de
  adblock (activo por unbound, sin generador en el codigo) y `config-examples/*` refrescados
  con secretos enmascarados. Se actualizaron tambien `MEMENTO.md` (menus, red, nft, MWAN,
  workflow con verificacion de binario nuevo), `scripts/interfaces.alpine` (cabecera) y
  `scripts/verify-after-reboot.sh` (fuera el check de mwan-agent retirado; ahora master
  pppoe-server + unbound + wg0 con keepalive). Sin cambios en `src/` ni `static/`; el sistema
  real no se toco (solo lectura). Detalle en Revision-risp.md §12.
- AUDITORIA DE SCRIPTS (Revision-risp.md §13): se confirma que los hooks `ip-up`/`ip-down` son
  IMPRESCINDIBLES (escriben `/var/run/ppp-mac-<iface>`, base del anti-zombie en ppp_watchdog.rs,
  y son la unica via de aplicacion de QoS por sesion via `/api/ppp/qos/radius|cleanup`);
  `Risp-red.start` (arranque), `Risp-watchdog.sh` (seguro) y `reboot-alpine.sh` (panel) se
  mantienen. `verify-after-reboot.sh` ELIMINADO: nadie lo ejecutaba (0 referencias en crontabs,
  periodic, local.d, init.d) y duplicaba checks; borrado del repo y de `/usr/local/bin`
  (respaldo `/root/verify-after-reboot-retirado-20260925.tar.gz`, 0600). `/api/system/scripts`
  pasa a listar 2 scripts (reboot-alpine.sh, Risp-watchdog.sh).
- Risp-watchdog.sh: sin log durable (solo `logger`->syslog con rotacion agresiva) y 0
  intervenciones registradas (`Risp caido`/`relanzado`/`ALERTA FDs` = 0; `/tmp/Risp-http-fail`
  inexistente). PENDIENTE propuesto: log propio al actuar + heartbeat diario para auditar.
- ADBLOCK (Revision-risp.md §14): estado real medido — 80 873 `local-zone` en
  `/etc/unbound/unbound.conf.d/adblock.conf` (3.83 MB), RSS de unbound 53,5 MB, filtrado activo
  (doubleclick.net sin respuesta, google.com normal), listas congeladas desde 2026-07-20.
  La RAM de unbound escala con las zonas (~0,65 KB por dominio). PENDIENTE: UI `/system/adblock`
  (listas, reglas, last_update, peso del .conf, RAM de unbound, botones actualizar/activar) y
  decidir entre reactivar el generador, retirar el filtrado o congelarlo declarado.

## [2026-09-22] - Revision completa v1/v2 y cierres H2/H5/H9

Contexto: revision de sistema completo (Revision-risp.md en la raiz del repo) por
componente, menu, submenu y endpoints. Documento vivo (v2) con estados, evidencias y
hallazgos H1-H11.

- NUEVO `Revision-risp.md`: inventario de 21 handlers, 83 entradas de ruta (71 /api/,
  10 portal, 2 SPA), 10 docks con sus tabs, verificacion en vivo de 41 endpoints GET
  (41 x 200), runtime (nft/wg/tc/ppp/services) y hallazgos con severidad.
- H9 (logs): `zlog!` ahora prefija cada linea con fecha-hora UTC
  `[YYYY-MM-DD HH:MM:SS] ` (macro en hotspot.rs + helper `log_ts()`/`civil_from_days`,
  sin dependencias nuevas; Alpine corre en UTC). Antes habia que correlacionar
  /tmp/Risp.log con /var/log/messages a mano.
- H2 (permisos): los backups `.bak-<ts>` se creaban con `std::fs::copy`, que hereda los
  permisos del origen, y quedaban 0644 (incluido hotspot-server.json.bak con el
  radius_secret). Ahora se fuerza 0600 al crear el backup en `ppp_radius.rs` (backup_file)
  y en `system.rs` (import_config). Los .bak antiguos se eliminaron de /etc/Risp
  (respaldo previo en /root/etc-Risp-bak-20260922.tar.gz, 0600).
- H5 (hotspot): confirmado que la fuente en uso es `bypass-ips.json` (unificacion
  2026-08-20); `/api/hotspot/walled-garden` y `/api/hotspot/controladores` son wrappers de
  compatibilidad. Verificado en runtime: 9 reglas nft `comment "Risp-bypass"` + 2 marcas
  en dnsmasq. Se elimino el huerfano `/etc/Risp/walled-garden.json.legacy-20260911`.
- H3 (identificado): el puerto 9001 lo sirve `mwan-agent` (OpenRC, /usr/local/bin/mwan-agent),
  daemon MWAN antiguo que Risp NO consulta y cuyas respuestas estan desactualizadas
  (gateway wan1 192.168.1.1). Pendiente de decision: retirarlo o bindearlo a 127.0.0.1.
- H8 (aclarado): `/api/ip/remote` es el acceso remoto a un CPE (DNAT 8082 -> CPE:80,
  iifname {wg0,eth1}, comment nft "Risp-remote"); IP vacia = sin acceso configurado.
  Pendiente menor: el 8082 esta hardcodeado en ppp.rs.
- H3 (RETIRADO): `mwan-agent` (daemon MWAN antiguo, HTTP sin auth en 0.0.0.0:9001 con datos
  desactualizados y sin uso por Risp) — `rc-service mwan-agent stop`, `rc-update del
  mwan-agent default`, binario e init eliminados (respaldo
  /root/mwan-agent-retirado-20260922.tar.gz, 0600). Verificado: :9001 cerrado, ip rules
  1401/1402 y tablas wan1/wan2 intactas, :8081 200, ping 8.8.8.8 OK, 32 sesiones PPP.
- H8-b (endpoints huerfanos ELIMINADOS): fuera `/api/hotspot/controladores` (GET+POST) y
  `/api/hotspot/walled-garden/delete` (rutas en main.rs + handlers en hotspot.rs); 0
  referencias en UI, scripts, hooks pppd, local.d, crontabs ni /etc/periodic.
  Se conservan `/api/ppp/qos/radius` y `/api/ppp/qos/cleanup` (los llaman los hooks de
  pppd /etc/ppp/ip-up y ip-down) y `/api/hotspot/walled-garden` (wrapper compat).
  Rutas: 83 -> 81.
- H1 (CERRADO, sin accion local): 40H@MarcelinaC es un cliente dado de baja; su CPE
  reintenta CHAP cada ~33 s y el router lo rechaza correctamente. Opcional en el hub:
  eliminar/deshabilitar el usuario.
- DESPLIEGUE/LIMPIEZA (H13): `/etc/init.d/pppoe` instalado era la version Zpot y leia el pool
  de `/etc/zpot/ppp-radius.json` (ruta inexistente tras el renombrado) -> el "aplicar RADIUS +
  reiniciar PPPoE" arrancaba con el pool por defecto y podia dejar dos master pppoe-server.
  Reinstalado el init del repo (lee `/etc/Risp/ppp-radius.json`, verificado: .100-.200,
  COUNT=101) y anadido `pkill -x pppoe-server` en `start_pre` para que el restart sea real y
  no duplique. Tambien reinstalado `/etc/local.d/Risp-red.start` (comentarios Zpot).
  Pendiente: probar el restart en ventana de mantenimiento (dropea sesiones por diseno).
- LIMPIEZA de restos (180 MB): eliminados `/root/zpot-rs_old_*` (147 MB), `/root/mwan-agent`
  (32,6 MB de fuente Go del daemon retirado), `/root/zpot.log`, `/root/zpot.pid`,
  `/var/log/zpot.log`, `/var/log/zpot-reboot.log` y los init `.bak` de pppoe.
  Respaldo: `/root/limpieza-20260922.tar.gz`. Servicios verificados como necesarios:
  dnsmasq (DHCP br0), unbound (:53), crond/sshd/local/ntpd/acpid. H14 pendiente: dnsmasq
  sirve DNS en 5353 (legacy) mientras el resolutor real es unbound:53.

## [2026-09-15] - Cambio de plan PPP: re-auth masivo para aplicar el plan nuevo

Contexto: el operador cambio los planes PPP en el panel del hub. El router NO puede
saber un plan nuevo de una sesion ya establecida: el plan (VSA Mikrotik-Rate-Limit) llega
solo en la respuesta de RADIUS al AUTENTICAR y queda en `/var/run/radattr.pppN`; para PPP
no hay CoA/Disconnect por cambio de plan desde el panel.

- Verificacion previa (read-only): 32/32 sesiones con `tc` == `radattr` (la aplicacion en el
  router era correcta: `1M/4M 3M/7M` -> down 4M/7M, up 1M/3M). El problema era de vigencia:
  28 sesiones seguian con `3M/7M` (autenticadas antes del cambio) y 4 con `2M/5M`.
- ACCION: re-auth masivo — `SIGTERM` al pppd de cada pppN (correlacion por MAC de
  `/var/run/ppp-mac-pppN`, SIN `pkill -f`), espaciado 2s para no hacer stampede; el CPE
  reconecta solo y renegocia con el hub. SIGTERM = Accounting-Stop limpio.
- RESULTADO (verificado): 32 sesiones reconectadas, **32/32 con plan `1M/4M 2M/5M`**
  (down `4Mbit/5Mbit`, up `1Mbit/2Mbit`), 0 sesiones con el plan viejo, 32/32 ifaces con
  clases `tc` aplicadas, API `/api/ppp/active` con plan+velocidad real (`rt=true`),
  0 panics, admin 200 / portal 302.
- PENDIENTE (mejora propuesta): listener Disconnect/CoA para pppN, para que un cambio de plan
  en el panel se aplique sin re-auth manual (el panel hace Disconnect -> el cliente
  re-autentica -> QoS nueva) o, si el hub no lo envia, al menos un boton masivo en la UI.

## [2026-09-13] - Documentacion: revision completa del repo + cambios documentados

- Informe nuevo: `docs/REVISION-REPO-2026-09-13.md` (alcance, hallazgos, correcciones).
- SEGURIDAD: el secret RADIUS real estaba en claro en 14 sitios de 11 archivos versionados
  (incluido este CHANGELOG y docs/config-examples/hotspot-server.json) -> saneado a
  `CAMBIAME`. PENDIENTE DEL OPERADOR: rotarlo, porque sigue en el historial de git.
- Docs actualizados con los cambios 2026-09-11/13 (MWAN Pasos 1-3, N WANs, fsync,
  presupuesto RADIUS, watchdog PPP, interim 1 lectura tc/iface, accounting async,
  velocidad real en hotspot y PPP): `network.md` (MWAN reescrito), `hotspot.md`,
  `pppoe.md`, `backend.md`, `frontend.md`, `GUIA-SISTEMA.md`, `panel-pages-map.md`,
  `SPEEDTEST-WANS.md`, `PENDIENTES-REVISA.md`, `STRUCTURE.md`, `README.md`, `MEMENTO.md`.
- Doc que contradecia al codigo y quedo corregido: MWAN con `jhash` (hoy numgen + ct mark),
  clases QoS `1:10`/`1:20` (hoy `1:<minor>` = `1000+octeto*2`), paginas `app-v4.js`/45
  paginas (hoy `static/app.js` + 10 paginas fusionadas), proxy `:8080` (hoy `:8081`),
  perfil Hermes `spot` (hoy `risp`), kill con `ps aux | grep` (hoy PID de `ss`).

## [2026-09-13] - Velocidad en TIEMPO REAL en Hotspot > Activos (por latido)

- Sampler propio (`spawn_rt_sampler`): cada `rt_sample_s` (config, default 2s)
  lee los contadores tc de br0 + ifb_br0 y cachea la velocidad INSTANTANEA por
  clase (bytes/s). SOLO ejecuta esos 2 procesos `tc` mientras la UI esta mirando
  la pestaña Activos: cada peticion a /api/hotspot/active sella un latido
  (`RT_LAST_HIT`) y si pasan `rt_idle_s` (default 15s) sin latido el sampler se
  queda dormido y descarta la muestra previa (no arrastra deltas).
- SIN switch manual: el refresco de la pestaña usa `rt_sample_s` cuando esta
  abierta; al cambiar de sub-pestaña o cerrar la SPA, `hsClearTimers()` corta el
  polling y el sampler se apaga solo. Coste cuando nadie mira: 0 procesos tc.
- `/api/hotspot/active` usa la cache de tiempo real si esta fresca (<= 3x
  rt_sample_s) y si no cae a la medicion del ciclo del interim (60s); `rate_age`
  refleja de donde viene el valor, asi la UI puede mostrar "—" si esta viejo.
- Config (Hotspot > Servidor): `rt_sample_s` (0 = desactivado) y `rt_idle_s`.
- Verificacion: build 0 warnings; con la pestaña sin consultar el API, rate_age
  = valor del interim (60s+); consultando cada 2s, rate_age <= 4s; al parar 25s
  vuelve a caer al valor del interim (el sampler se detuvo). Contraste de valores
  con tc independiente: 1.42 vs 1.58 / 1.26 vs 1.40 Mbps (mismo tramo).

## [2026-09-13] - UI: velocidad REAL por cliente en Hotspot > Activos

- Backend (hotspot.rs): `HotspotSession` guarda `rx_rate`/`tx_rate` (bytes/s) y
  `rate_ts`. El ciclo del interim (el que ya lee los contadores tc) calcula la
  velocidad REAL de cada sesion como delta de bytes / tiempo entre mediciones
  (~60s); si no hay trafico da 0 y si el contador retrocede (clase tc recreada)
  se pone 0 en vez de un pico falso. No anade ni un solo proceso `tc`.
- API /api/hotspot/active devuelve ademas `plan_down`/`plan_up` (rate del VSA),
  `rx_mbps`/`tx_mbps` (Mbps calculados de la medicion) y `rate_age` (segundos
  desde la ultima medicion).
- UI (static/pages/hotspot.html, seccion Activos): la tabla pasa de 5 a 7
  columnas -> User | IP | Uptime | Plan ↓/↑ | Real ↓/↑ Mbps | Status | Accion.
  La columna Real se pinta en verde si hay trafico y muestra "—" si la medicion
  tiene mas de 180s (interim caido o sesion sin datos). El auto-refresco de la
  tabla sigue siendo cada 10s; la velocidad se refresca cada ciclo del interim.
- Verificacion: contraste con `tc -s class show dev br0` (deltas reales por
  cliente) y con los [INTERIM] del log.

## [2026-09-13] - Paso 4: #5 watchdog PPP, #7 interim tc, #8 accounting async

- #5 ppp_watchdog.rs: UNA SOLA ventana de muestreo RX de 2s por ciclo
  (`rx_active` se llamaba por candidato — 1 vez por iface en step1 y 1 por grupo
  de duplicados en step2 — cada una con su propio sleep de 2s: con N candidatos
  el ciclo derivaba ~O(N)*2s). Ahora `run_once()` muestrea TODAS las ifaces una
  vez y step1/step2 consultan ese conjunto. Ademas `spawn()` usa calendario
  monotono con salto de ticks perdidos (antes: `run_once()` + sleep 120 DESPUES
  del trabajo, la deriva se acumulaba).
- #7 hotspot.rs interim global: `tc_sent_all_classes_blocking()` + `read_tc_map()`
  leen los contadores de TODAS las clases de una iface en UNA pasada de
  `tc -s class show dev <iface>`. Antes eran 2 procesos `tc` POR SESION y ciclo
  (2N por minuto; con 8 sesiones = 16 spawns/min) y ahora son 2 por ciclo
  (br0 + ifb_br0) sin importar cuantas sesiones haya.
- #8 send_accounting: envio con `tokio::net::UdpSocket` (async). Antes
  `std::net::UdpSocket` BLOQUEANTE inline en el runtime async: cada Start/Stop/
  Interim bloqueaba un worker de tokio durante bind+send. Los 5 llamadores
  (login cookie, login form, interim, disconnect admin, disconnect interno)
  pasan a `.await`.
- Verificacion: build release Alpine 0 warnings, `cargo test --release` 3/3,
  restart sin cortes (pppd/sesiones intactos), admin 200 / portal 302, log con
  `[INTERIM]`/`[ACCT]` fluyendo y `[PPP-WATCHDOG]` sin zombies.

## [2026-09-13] - Fixes #1 (fsync), #3 (N WANs) y #4 (reauth RADIUS)

- #1 atomic.rs write_json_0600: ademas de tmp+chmod 0600+rename ahora hace
  `sync_all()` del fichero temporal y del DIRECTORIO destino. Antes un corte de
  energia tras el rename podia dejar el JSON vacio/truncado (mwan.json, cookies,
  sessions...) sin aviso. El 0600 de mwan.json ya estaba aplicado desde el
  Paso 1 (verificado en vivo: -rw-------).
- #3 MWAN con N WANs (reportado: "la 3ª WAN no recibe trafico"):
  * `ensure_wan_route`: `ip route replace default via <gw> dev <iface> table <N>`
    para CADA WAN configurada, dentro de apply_nft_rules (boot, POST y
    reconcile). ANTES la ruta de la tabla solo la creaba el poll de
    /api/mwan/status o un cambio de IP por POST: una WAN nueva con la IP ya
    puesta en la iface quedaba con su tabla VACIA -> `ip rule fwmark 0x3 lookup
    wan3` no encontraba ruta y el flujo caia a la tabla main (salida por eth0
    con mark 0x3, sin masquerade que lo cubriera) = esa WAN no movia trafico.
  * `distribution_map()` extraida como funcion PURA (mark, peso) -> mapa del
    numgen, con 3 tests unitarios: 2 WAN 50/50, cobertura exacta 0..99 sin
    huecos ni rangos vacios con 2..6 WANs y pesos 1..5, y pesos asimetricos
    proporcionales. Con 3 WANs el reparto es 0-32 / 33-65 / 66-99 (ninguna a 0).
- #4 hotspot.rs radius_auth: recibe un PRESUPUESTO total (`budget`) y el
  reintento interno se reparte dentro de el (1er intento 3/5, 2º el resto).
  Antes eran 2 x 6s fijos y el llamador del reauth envolvia la funcion en un
  timeout de 6s: el 2º intento NUNCA se completaba (dead code) y solo generaba
  un timeout falso en el log. Constantes compartidas RADIUS_BUDGET_LOGIN (12s)
  y RADIUS_BUDGET_REAUTH (6s) para que wrapper e inner no puedan divergir.
- Verificacion: build release Alpine 0 warnings, `cargo test --release` (3/3
  tests), nft/ip rule/masquerade/tunel sin cambios, admin 200 / portal 302.

## [2026-09-11] - MWAN Paso 3: UI real (modo/prioridad/peso/sonda) + fin de hardcodes
Plan: /root/plan-mwan-failover.md (§5, §9.3).
- UI (static/pages/interfaces.html): la tarjeta "Modo" pasa de texto fijo a
  controles reales: selector Round-Robin / Failover, switch ON/OFF de la sonda,
  periodo, fallos=DOWN, exitos=UP y sonda extra global. La tabla agrega columnas
  Prioridad y Sonda (IP extra por WAN) y el POST ahora manda mode + probe +
  priority + probe_target + weight.
- Backend: `weight` YA se usa en el reparto (antes se parseaba y se descartaba):
  spans proporcionales al peso de cada WAN, con la ultima llevandose el resto
  para cubrir 100 exacto (2 WAN: 1/1 = 50/50; 3/1 = 75/25; N WANs soportado).
- Backend POST: acepta el bloque `probe` (switch y parametros) — ProbeCfg con
  serde default para que un POST parcial no pise el resto — y asegura la entrada
  de cada tabla WAN en /etc/iproute2/rt_tables (idempotente + deduplicado de las
  repetidas que habia).
- main.rs init_hotspot_nft: el masquerade del hotspot ya NO esta hardcodeado a
  eth0/eth1 — sale de /etc/Risp/mwan.json (fallback eth0/eth1 solo si no hay
  WANs configuradas) y las reglas llevan comment "Risp-wan-nat".
- mwan.rs sync_hotspot_wans: ahora RECONCILIA (agrega las que falten y BORRA las
  obsoletas de una WAN retirada/cambiada de iface), siempre limitado a las
  reglas con comment "Risp-wan-nat" (no toca reglas ajenas).
- Verificacion: build Alpine 0 warnings, JS validado con `node --check`,
  POST con mode/probe/weight probado en vivo, rt_tables sin duplicados.

## [2026-09-11] - MWAN Paso 2: modo failover real + purga selectiva de conntrack
Plan: /root/plan-mwan-failover.md (§4.3, §9.3).
- mwan.rs apply_nft_rules: soporta `mode` real:
  * `failover`: TODO el trafico nuevo va a la WAN activa (menor `priority`;
    0 = menor mark) con UNA regla de mark (sin numgen).
  * `round-robin` (default, comportamiento actual): numgen ponderado por el
    primer valor de `distribution`, repartido entre TODAS las WANs UP — antes
    la 3ª WAN en adelante recibia span 0 y quedaba sin trafico.
  * Orden determinista por mark (antes lo decidia el orden del HashMap: con
    pesos asimetricos el rango alto caia en una u otra WAN segun el arranque).
- mwan.rs PURGA SELECTIVA en la transicion UP->DOWN: `conntrack -D -m
  0x<mark>/0xffffffff` solo de la WAN caida, dentro del orden de transicion
  1) reparto 2) fwmark del tunel 3) purga 4) persistir. Los flujos clavados a
  la WAN muerta se liberan (RST rapido) y los clientes reconectan por la WAN
  viva en segundos; nada mas se toca (nunca flush global).
- mwan.rs guarda "ninguna WAN UP" (modo degradado): ya no se sale antes de
  crear masquerade/ip rules — se aplican las de TODAS las WANs configuradas
  (los clientes conservan NAT) y solo se omite la regla de mark; se loguea
  CRITICAL. El return por iif cubre todas las WANs configuradas.
- mwan.rs: `probe_target` por WAN ("" = usar el global `probe.extra_target`):
  permite drills por WAN (apuntar una sola WAN a una IP muda) y verificar
  salida real sin tocar el enlace. POST lo conserva si no se envia.
- Verificacion: build Alpine 0 warnings, servicio OK, nft+ip rules correctas.
- DRILL REAL DE FAILOVER ejecutado (2026-09-11, con dead-man de auto-undo):
  `wan2.probe_target` a IP muda (192.0.2.1; gateway OK, extra FALLA) -> a los 2
  ciclos (60s) `wan2 (eth1) up -> down (fallos=2)`, purga `conntrack -D -m
  0x2/0xffffffff` = 10.947 flujos liberados, regla de reparto pasa a
  `ct state new meta mark set 0x1` (100% del trafico nuevo por eth0) y eth1 rx =
  0 Mbps; tunel WG (fwmark 0x1) y SSH sin cortes, hub 0% perdida.
  Al quitar el target: `wan2 down -> up (exitos=1)` en 1 ciclo, numgen restaurado,
  mark=2 volvio a crecer y los 11.347 flujos de wan1 siguieron intactos
  (sticky: 1 sola purga en todo el drill). Servicio estable: admin 200 / portal
  302, 35 pppd, 0 panic.

## [2026-09-11] - MWAN Paso 1: sonda unica + maquina de estados + tunel WG anclado
Plan: /root/plan-mwan-failover.md (verificacion completa del repo, §9 y §10).
- mwan.rs: UNA sola sonda de salud `wan_health()` (gateway + target extra
  opcional) — reemplaza la logica duplicada check_wan_ping (main.rs) y
  detect_status (mwan.rs); la UI y el watchdog usan la misma verdad.
- mwan.rs `reconcile()`: maquina de estados con histeresis configurable
  (probe.fail_n/ok_n/interval_s/enabled en mwan.json, defaults 2/1/30/on:
  mismo comportamiento que tenia el watchdog). Re-aplica nft+ip rules SOLO
  si cambio el estado, persiste y re-ancla el tunel.
- main.rs watchdog MWAN: eliminado el bloque prev_carrier/fail_counts con el
  bug del primer ciclo (una WAN caida al arranque nunca salia del reparto:
  prev=-1 + target=0 salia con `continue` sin `changed`). Ahora es
  `mwan::reconcile()`.
- main.rs arranque: `seed_statuses()` mide el estado REAL de cada WAN ANTES
  de aplicar reglas (una WAN que nace caida no entra al 50/50 desde el
  minuto 0) y lo persiste.
- mwan.rs POST /api/mwan/config: conserva el status real de la WAN si su
  iface/ip/gw no cambian (antes TODO POST forzaba "up" y revivia una WAN
  caida; la UI manda array -> clear_existing -> todas volvian a "up").
- mwan.rs write_state: usa handlers::atomic::write_json_0600 (tmp + chmod
  600 + rename). Antes escribia a mano sin chmod (mwan.json quedaba 644,
  verificado en vivo) ni garantia ante corte. read_state loguea el JSON
  corrupto en vez de degradar a "sin WANs" en silencio.
- TUNEL WG (acceso remoto) anclado a la WAN activa: `wg set wg0 fwmark
  0x<mark>` al boot, en cada reconcile y en cada POST. Verificado en vivo
  (2026-09-11): con fwmark 0x2 el tunel pasa a salir por eth1 sin cortar las
  sesiones SSH; sin fwmark sale por main/eth0 y una caida de esa WAN dejaba
  el acceso remoto muerto hasta que volviera. Campo `wg_iface` en mwan.json.
- mwan.json: campos nuevos compatibles (serde default): wan.priority (0=auto
  por mark), probe{...}, wg_iface ("wg0"). export/import y la UI siguen
  funcionando con JSON viejos.
- Verificacion: build Alpine 0 warnings, admin 200 / portal 302, nft+ip rules
  intactas, tunel WG con handshake.

## [2026-09-11] - Fragilidades hotspot: log nft, validacion IB, aislamiento UDP, no-flush NAT
- hotspot.rs: helper nft_run() — las reglas de seguridad (bypass e
  ip-bindings) ya NO usan `let _ =`: si nft falla se loguea el stderr
  real en /tmp/Risp.log (antes fallo silencioso = fail-open sin rastro).
- hotspot.rs apply_bypass: las reglas UDP del bypass ahora llevan
  `ip daddr != 192.168.10.0/24` — mantienen NTP/discovery/STUN pero
  ya no abren cliente<->cliente (las Risp-bypass se insertan por
  encima del drop de aislamiento br0->br0).
- hotspot.rs apply_ib_rules: fallback de iface "br0" (antes "eth3",
  inconsistente: con iface vacio las reglas Risp-ib quedaban muertas);
  validacion de IP (parse Ipv4Addr) y MAC (6 pares hex) antes de
  inyectarlas a nft (antes una entrada malformada fallaba en silencio
  y el log decia "insertado" igual); el log de exito solo sale si nft
  devolvio exito.
- mwan.rs sync_hotspot_wans: idempotente (leer reglas actuales y
  agregar solo las que falten) — ANTES hacia flush de toda la cadena
  postrouting: con un estado MWAN sin WANs los clientes quedaban SIN
  masquerade (sin NAT). Si el estado viene vacio no toca nada.
- main.rs init_hotspot_nft: verifica que la tabla inet hotspot exista
  tras crearla y aborta con error claro (antes un fallo del add table
  dejaba todas las reglas siguientes fallando en silencio = hotspot
  fail-open).

## [2026-09-11] - FUGA hotspot: bypass por puertos ignoraba la IP (navegacion sin login)
INCIDENTE: 194 IPs del hotspot (192.168.10.x) navegando HTTPS sin
login (conntrack: 882 conexiones de una sola IP a Facebook:443,
[ASSURED]); 216 IPs con conexiones salientes vs 8 sesiones + 3
ip-bindings autorizados.
- CAUSA RAIZ: apply_bypass (hotspot.rs) generaba las reglas de
  puertos del bypass SIN ip daddr -> `iif br0 tcp dport { 80, 443 }
  accept` (entrada Wikipedia), `{8080,8443}` (UniFi), `{8043,8088,
  8843,29810-29814}` (Omada) quedaban abiertas a TODO el hotspot.
  443 no pasa por el redirect del portal -> HTTPS libre sin login.
  Tambien rompia el aislamiento cliente<->cliente en esos puertos
  (las reglas Risp-bypass se insertan por encima del drop br0->br0).
- FIX: los TCP del bypass ahora llevan `ip daddr <IP de la entrada>`.
  Los UDP se dejan SIN daddr a proposito: sostienen NTP (udp 123,
  los APs sincronizan hora antes de adoptar), discovery L2 broadcast
  (udp 27001/10001 -> 255.255.255.255: con daddr nunca matchearia) y
  STUN (3478 -> stun.ubnt.com). Acotarlos rompe la adopcion de APs.
- Efecto: no autenticados pierden 443/8080/8443/8043/8088/8843;
  APs y controladores siguen OK (gestion TCP a 161.97.67.63 = IP de
  su entrada); portal/DNS/DHCP/sesiones/ip-bindings intactos.
- LIMPIEZA: conntrack de las IPs no autorizadas (la regla
  established las dejaba navegando).

## [2026-09-06] - Code review P3: validacion tar, nft_script, etiqueta failover
- system.rs hotspot_upload: validacion de entradas ANTES de extraer
  (tar tzf) — solo se permite el arbol hotspot/; un tar con ../ o
  rutas absolutas ya no se extrae como root fuera de static/hotspot.
- mwan.rs nft_script: stdin cerrado (drop) ANTES de wait() — nft -f -
  lee hasta EOF; con stdin abierto wait() podia colgar el hilo del
  pool. stderr ahora se lee y loguea con zlog (errores de reglas ya
  no silenciosos). stdout a null.
- static/pages/interfaces.html: etiqueta honesta del modo MWAN —
  "Round-Robin por peso (numgen random)" + nota de que failover
  activo/pasivo PENDIENTE de implementar (el campo mode no cambia el
  reparto). UI antes decia "Sticky Failover / jhash" (incorrecto).

## [2026-09-06] - Code review P2 aplicado (radius, ppp pool, ppp_watchdog, mwan)
P2 del code review (informe: /root/code-review-2026-09-06.md). 7 fixes:
- radius.rs H12: POST update con secret "***" (reenviado por la UI al
  editar otro campo) conserva el secret existente — antes guardaba
  "***" literal y rompia la auth RADIUS silenciosamente.
- radius.rs H11: delete_server nunca deja la lista vacia (antes, con
  archivo en disco, guardaba [] y ni runtime ni reboot tenian
  fallback -> PPP sin RADIUS).
- ppp.rs H6: pool del pppoe-server — pool_last_octet() parsea el
  ultimo octeto de pool_start/pool_end (antes parse::<u32>() de la IP
  completa -> Err SIEMPRE -> -R 192.168.20.100 fijo; el rango de la
  UI jamas se usaba).
- ppp_watchdog.rs H9: criterio zombie tx <= TX_ZOMBIE (antes ==107
  exacto; zombie con TX>107 jamas se limpiaba).
- ppp_watchdog.rs H10: step2 rama activa conserva iface con pppd vivo
  (2do CPE misma cuenta en reposo), consistente con step1.
- mwan.rs H8: detect_status verifica con ping al GATEWAY de la WAN,
  no a 8.8.8.8 (con main=eth0 unica, ping -I <ip> 8.8.8.8 dependia
  de la main -> eth1 viva con link reportado down daba falsa DOWN).
- main.rs H7 + mwan.rs persist_wan_statuses: watchdog MWAN con
  umbral de 2 fallos consecutivos (60s) para declarar down (1 ping
  perdido ya no flap: down/up + re-apply nft por micro-ventana del
  ISP); estado corregido PERSISTIDO en store + mwan.json (antes solo
  en variable local -> UI/API contradecian y POST revivia la WAN).
- Verificado: build 0 warnings, restart limpio, admin/portal OK.

## [2026-09-06] - Code review P1 (hotspot): RADIUS dup, CoA vacio, TOCTOU, deriva
Code review estatica 2026-09-06 (3 revisiones paralelas; informe:
/root/code-review-2026-09-06.md). Aplicados fixes P1 en hotspot.rs:
- F1 (dup Access-Request): eliminado send_to pre-loop en radius_auth —
  el paquete se enviaba 2-3 veces por auth (mismo ID) = "duplicate
  packet" en FreeRADIUS. Ahora send->wait->retry solo tras timeout.
- F2 (CoA-POLL matanza masiva): array VACIO del endpoint con sesiones
  locales = ciclo cancelado (antes se interpretaba "0 activas" y
  expulsaba TODO >90s). acctsessionid acepta tambien numerico (JSON
  SQL lo emite como int; antes el sid no matcheaba y sesiones vivas
  morian como "no activa").
- F3 (TOCTOU misma IP): session_disconnect_internal re-chequea bajo
  lock que no exista sesion NUEVA (session_id distinto) para la misma
  IP antes de borrar nft/tc/conntrack — auto-login cookie concurrente
  ya no pierde su bypass/QoS recien aplicados.
- F4 (deriva interim): reauth con timeout 6s + skip si el ciclo lleva
  >45s (hub caido: antes 12s x sesion encolaban y el ciclo derivaba
  >60s); log [INTERIM] ciclo tardo Ns si >55s.
- NO aplicado H1 (esperar Accounting-Response): evidencia en vivo
  muestra 0 expulsiones por CoA-POLL (grep "YA NO activa" = 0) y el
  cambio arriesga deriva del interim; pendiente de diseno dedicado.
- Verificacion en vivo: formato set nft hotspot_auth = elem.val.concat
  (FIX-6 parsea correcto; comentario BUG-3 stale), ARP cleanup 0
  expulsiones (normal, sin FAILED), sesiones cortas JX64 = enlace del
  cliente (ningun mecanismo Risp logueado actuo: 0 idle/reauth/ARP/
  CoA en sus disconnects).

## [2026-09-03] - WG 100% nativo (Opcion A): sin wg_watchdog, sin repin main
- INCIDENTE: 10.7.0.5 flapping/reboots 15:5x-17:25Z por ISP de WAN1
  (eth0) caido con cable OK + escalada reboot del watchdog. Causa
  raiz: default main puesta por Risp en eth0 (repin cada 30s) cuya
  ruta al hub estaba muerta; WG/RADIUS blackhole.
- ELIMINADO modulo wg_watchdog (src/handlers/wg_watchdog.rs + mod +
  spawn + println + /etc/Risp/wg-watchdog.json): sin watchdog de
  tunel, sin reboot por software, sin restart roto (openrc doble).
- ELIMINADO repin de la tabla main en mwan-watchdog (main.rs):
  Risp ya NO escribe rutas en main; la default la define
  /etc/network/interfaces al boot (nativo).
- interfaces: gateway movido a eth0 (WAN1) = default main nativa;
  eth1 sin gateway en main (sigue WAN2 para clientes via tabla wan2).
- Eliminados symlinks openrc wg-quick.wg0/wg1 (wg0 vive en
  interfaces pre-up). Eliminado wg0.conf.bak.
- Recuperacion WG = nativa: PersistentKeepalive 25s -> auto-rekey
  cuando el path (ISP WAN1) vuelve. Gestion atada a ISP WAN1
  (decision operador; v3 health-flip rechazada).
- Plan completo y revisiones: /root/flujoWG.md (secciones 1-17).
- Verificado en Alpine: boot nativo main=eth0 sola, ip route get
  hub=eth0, wg0 handshake OK, 0 reboots, Risp sin WG-WATCHDOG.

## [2026-08-30] - Binario Risp (proceso Risp -> Risp)
- Cargo.toml/Cargo.lock: package name "Risp" -> "Risp" -> binario
  target/release/Risp; proceso/pidof ahora "Risp".
- scripts/Risp-red.start + Risp-watchdog.sh: refs al binario ->
  target/release/Risp (boot + watchdog siguen funcionando).
- Docs: binario Risp + repo avisonofgod/Risp.git.
- Nombres de script conservados (funcionales): Risp-red.start,
  Risp-watchdog.sh, rutas /root/Risp.

## [2026-08-30] - Marca RISP + repo Risp
- Renombre marca global: Risp -> Risp, RISP -> RISP
  (codigo, UI, docs: 33 archivos, 91 lineas).
- templates/base.html <title>: "RISP Gestor ISP".
- Repo GitHub: Risp.git -> Risp.git (remote local actualizado;
  la recreacion en GitHub la hace el operador).
- Filenames conservados (funcionales): ARRANQUE-Risp.md,
  Risp-ALPINE.md, rutas /root/Risp, binario Risp, scripts.
- CHANGELOG historico unificado a "Risp".

## [2026-08-28] - NAS-Identifier unificado a "Risp"
- hotspot.rs: NAS-Identifier (attr 32) hardcoded b"Risp" ->
  b"Risp" en auth (radius_auth) y accounting (2 sitios).
- ppp: /etc/Risp/ppp-radius.json nas_identifier "Risp" -> "Risp"
  (radiusclient.conf se regenera con /api/ppp/radius/apply).
- static/pages/ppp.html placeholder NAS-Identifier -> "Risp".
- Docs actualizados (README, ARRANQUE, radius.md, Risp-ALPINE,
  config-examples, PENDIENTES, AUDITORIA-COMPLETA, RADIUS-BUGS).
- AVISO: registrar "Risp" como NAS/client en FreeRADIUS 161.97.67.63
  si aplica restriccion por nas-identifier (no por IP/secret).

## [2026-08-24] - Mejoras robustez + WG watchdog (sin caida)
- NUEVO src/handlers/wg_watchdog.rs: watchdog del tunel de gestion wg0.
  Ping al peer (default 10.7.0.1) por wg0 cada 30s; si fallan 3 pings
  consecutivos -> rc-service wg-quick.wg0 restart (config existente, NO
  toca wg0.conf/rutas); si tras el restart siguen fallando 6 -> reboot
  (ultimo recurso; Risp-red.start levanta todo). Config JSON:
  /etc/Risp/wg-watchdog.json (enabled, ping_ip, interval_secs,
  fails_restart, fails_reboot) — recargada en caliente cada ciclo.
  Seguridad: solo actua sobre wg0; si wg0 no existe se desactiva.
- mwan.rs store(): expect() -> OnceLock get_or_init (con panic=abort un
  panic mataria todo el proceso; el fallback replica init_store()).
- hotspot.rs: helper build_resp() centraliza 11 unwrap dispersos de
  Response::builder().body() (fallback 500 en vez de abort).
- ELIMINADO endpoint muerto /api/firewall/rule/move + handler
  move_nft_rule (~60 lineas, duplicaba move_nft_rule_to; frontend usa
  move-to).
- R2: secret CoA eliminado de docs/coa.md (placeholder CAMBIAME; el real
  vive solo en /etc/Risp/hotspot-server.json coa_poll_url).
- Deploy verificado: build 1m42s, restart pid 960, boot log "WG watchdog:
  ping 10.7.0.1 cada 30s", ping manual por wg0 1/1 (179ms), 0 FALLIDOS,
  0 panics, wg0 up; APIs 200.

## [2026-08-24] - Scripts -> Rust nativo (sin cron externo salvo supervisor)
- NUEVO src/handlers/ppp_watchdog.rs: port completo del script
  ppp-zombie-watchdog.sh (ELIMINADO) — task tokio cada 2 min (PASO 1
  TX=107 + PASO 2 IPs duplicadas; mismas protecciones: RX activo 2s,
  pppd vivo por MAC /var/run/ppp-mac-*, interfaz joven <5min).
- cleanup_at_boot(): reemplaza el inline sh del main.rs (correlacion MAC).
- dns::sync_dnsmasq_iface(): port de Risp-sync-dnsmasq.sh (ELIMINADO) —
  lee iface de get_hs_config, reescribe lineas interface=/interface:X de
  dnsmasq.conf, reinicia dnsmasq si cambio. Se llama al boot y en
  POST /api/hotspot/server cuando cambia la iface.
- get_hs_config ahora pub(crate) (lo usa dns::sync_dnsmasq_iface).
- ELIMINADOS (repo + Alpine): scripts/ppp-zombie-watchdog.sh,
  scripts/Risp-sync-dnsmasq.sh, scripts/pppd-wrapper (42B, 0 refs),
  /usr/local/bin/mwan-agent.bak + mwan-agent.new (~13MB backups Go),
  /usr/local/bin/Risp (binario viejo 2.7MB), /etc/local.d/
  Risp-red.start.bak-20260808.
- CRONTAB Alpine: solo Risp-watchdog.sh (1min, supervisor) — el cron de
  ppp-zombie fue quitado (task interna). /usr/local/bin queda con:
  mwan-agent, speedtest, Risp-watchdog.sh, verify-after-reboot.sh.
- Risp-red.start: quitada la llamada a Risp-sync-dnsmasq.sh (lo hace Risp).
- Docs actualizados: pppoe.md, ARRANQUE-Risp.md, README.md,
  config-examples/README.md, STRUCTURE.md, radius.md, SYSTEM-BUGS.md.
- Deploy verificado: build 1m44s, restart pid 14696, boot log
  "PPP zombie watchdog: cada 2 min (nativo)", "dnsmasq sync: interfaz OK",
  "PPP zombies: ninguno"; 2 ciclos watchdog sin panics; APIs 200;
  dnsmasq br0:67; ACCT/COA-POLL fluyendo (5 sids).

## [2026-08-24] - Seguridad R1 + R6 (secret fuera del codigo, permisos 0600)
- R1: secret RADIUS eliminado del codigo (era hardcodeado en hotspot.rs x2,
  radius.rs x2 y radius-servers.html).
  - Fallbacks de radius.rs/hotspot.rs quedan SIN secret (String::new) +
    zlog AVISO si falta el archivo: la auth falla visible, nunca silenciosa.
  - /etc/Risp/radius-servers.json creado en Alpine (0600) con el secret;
    antes NO existia y el fallback hardcodeado estaba ACTIVO.
  - Frontend radius-servers.html: secret quitado del fallback mock y del
    value del modal Add; la API ya enmascaraba con "***" (ahora la fila
    muestra "••••" en vez de "***••••").
  - Verificado: grep 'CAMBIAME' src/ static/ = 0; strings binario = 0.
- R6: permisos 0600 en /etc/Risp/*.json (antes 644, legibles por todos).
  - Nuevo helper src/handlers/atomic.rs write_json_0600 (tmp + chmod +
    rename, atomico) usado en: hotspot (server/cookies/sessions/bypass/
    ip-bindings), radius (servers), ppp-radius, speedtest-history,
    wg-peers. /etc/wireguard/*.conf tambien 0600 (private key).
  - scripts/Risp-red.start: chmod 700 /etc/Risp + chmod 600 *.json al
    boot (cubre archivos pre-existentes).
  - Aplicado en Alpine: /etc/Risp 700, todos los *.json 600.
- R3: documentado como ACEPTADO (laboratorio seguro) en PENDIENTES-REVISA.md
  (admin 8081 sin login, solo firewall de red; sin fix).
- R4: plan documentado en PENDIENTES-REVISA.md (validacion estricta de
  private_key WG + stdin sin shell; NO ejecutado).
- Deploy verificado: build 1m44s (binario 04:35), restart pid 30326,
  /api/radius/servers -> secret "***", /api/hotspot/server -> "***",
  ACCT/INTERIM RADIUS fluyendo, sesiones hotspot intactas, browser
  radius-servers muestra "••••" sin leak.

## [2026-08-22] - Optimizacion release: LTO + strip + panic abort
- Cargo.toml: nuevo [profile.release] con lto=true, codegen-units=1,
  strip=true, panic="abort".
- Resultado: binario ~6MB -> ~4MB, algo menos de CPU en hot path
  (axum/tokio/RADIUS).
- Seguridad: verificado que el codigo NO usa catch_unwind (grep src/),
  panic="abort" no rompe nada. Watchdog relanza el proceso si muere.

## [2026-08-22] - Renombre marca completa en UI/codigo a Risp (pendiente #12)
- Barrido completo del repo (106 archivos versionados): marca visible
  RISP/Risp eliminada donde aparece como MARCA, conservando solo
  identificadores funcionales (rutas /root/Risp/, binario Risp,
  Risp-red.start, Risp, Risp.git, comments nft Risp-*).
- templates/base.html: <title>Risp Gestor ISP</title>.
- static/app.js: header + 5 logs de consola "[Risp] Error ...".
- static/components/{helpers,modal,table}.js y static/styles/
  {main,variables}.css: headers a Risp.
- static/pages/ppp.html: "Risp solo genera la config NAS".
- src/handlers/system.rs: version string "Risp 0.1.0" (API /api/system).
- src/main.rs: banner "Risp — dos puertos separados".
- src/handlers/ppp.rs + ppp_radius.rs: archivos generados
  "# Generated by Risp" (chap-secrets, radiusclient, options).
- MEMENTO.md y STRUCTURE.md: titulos "Risp (Risp)".
- scripts: headers de verify-after-reboot.sh, ppp-zombie-watchdog.sh,
  Risp-red.start a Risp.
- Docs UI: refs "Walled Garden" -> "Bypass IPs" en MEMENTO/STRUCTURE/
  frontend.md/Risp-ALPINE.md (mecanismo unificado 2026-08-20).
- NO tocado: NAS-Identifier Risp, Risp, Risp-config.json,
  99-Risp.conf, comments nft Risp-* — identificadores funcionales reales.
- Requiere rebuild backend (cambios en src/) + restart en Alpine.

## [2026-08-22] - Licencia AGPL-3.0 (reemplaza MIT)
- MOTIVO: proteger el codigo frente a clones/refactors cerrados.
  MIT no lo impedia; AGPL-3.0 obliga a liberar obra derivada
  incluso cuando se usa como servicio en red (caso ISP).
- LICENSE: nuevo archivo con texto canonico AGPL-3.0 (GNU.org).
- Cargo.toml: campo license = "AGPL-3.0".
- README.md: seccion Licencia actualizada (uso gratuito sin
  regalias + soporte comercial por instalacion/config remota).
- Modelo de negocio: open source + soporte comercial (Red Hat
  style). Risp no se vende; se vende el servicio.

## [2026-08-21] - Sync repo <-- sistema: scripts + config-examples + refs walled-garden
- TAREA: usuario pidio sincronizar el repo con el estado real de Alpine
  (el repo no tenia los cambios recientes). Direccion: sistema -> repo.
- scripts/init.d-pppoe: actualizado a la version real de Alpine:
  `-I eth3.881` -> `-I br0.881` (eth3.881 eliminada 2026-08-15; bridge
  eth2+eth3 con vlan 881 taggeada), comillas del grep pool_start/end,
  comentario de interfaz.
- scripts/interfaces.alpine: reescrito copia fiel de /etc/network/interfaces
  (eth0 192.168.2.102/24, eth1 192.168.3.105/24 gw 192.168.3.1, eth2/eth3
  manual, br0 192.168.10.1/24 bridge_ports eth2 eth3, br0.881
  192.168.20.1/24 vlan-id 881, wg0).
- scripts/Risp-red.start: eliminada linea residual `ip addr add
  192.168.10.1/24 dev eth3` y `-I eth3.881` -> `-I br0.881` (ya aplicado
  en Alpine; ahora repo == sistema funcionalmente).
- scripts/pppd-wrapper: NUEVO versionado (wrapper pppd 42B). mwan-agent y
  speedtest (Go binarios 9.6MB/2.6MB) NO se versionan, solo se documentan.
- docs/config-examples/mwan.json: reescrito a formato OBJETO real
  (wans dict + mode + distribution), no el array viejo.
- docs/config-examples/bypass-ips.json: NUEVO con 7 entradas reales
  (Omada 161.97.67.63, UniFi 161.97.67.63, Omada cloud 1-4, Wikipedia).
- docs/config-examples/ip-bindings.json: NUEVO con 2 bindings EAP225
  (192.168.10.120 y 192.168.10.10, type bypassed).
- docs/config-examples/README.md: reescrito — tabla de 8 archivos, nota
  de unificacion walled-garden+controladores->bypass-ips.json (96ea0a5),
  binarios no versionables.
- Docs: refs obsoletas a walled-garden.json/UI "Walled Garden" actualizadas
  a bypass-ips.json / "Bypass IPs" en README.md, docs/README.md,
  docs/hotspot.md, docs/GUIA-SISTEMA.md, docs/GUIA-AUDITORIA.md,
  docs/AUDITORIA-COMPLETA.md, docs/panel-pages-map.md. Refs historicas del
  CHANGELOG y de unificacion se conservan.

## [2026-08-21] - Fix eth3 IP residual duplicada con br0 (volvio tras reboot)
- BUG: eth3 aparecia con IP 192.168.10.1/24 directa, duplicada con br0
  (que tambien tiene 192.168.10.1/24). eth3 es port del bridge br0 desde
  2026-08-15 y NO debe tener IP propia — conflicto ARP/duplicado.
- CAUSA: /etc/local.d/Risp-red.start tenia un residuo de la era pre-bridge:
  `ip addr add 192.168.10.1/24 dev eth3` (comentado como "respaldo"). Al
  boot lo re-añadia. Ya se habia corregido el 2026-08-15 pero el script
  quedo con la linea.
- FIX: eliminada la linea de Risp-red.start + `ip addr del` en runtime.
  Tambien corregido el fallback pppoe del mismo script: `-I eth3.881` →
  `-I br0.881` (eth3.881 ya no existe; si el pppoe-server se reiniciara
  por el script, fallaria al no encontrar la interfaz).
- VERIFICADO en Alpine: eth3 sin IP, br0 con 192.168.10.1, eth2+eth3 en
  bridge, /api/ip-addresses ya no lista eth3, hotspot activo (cliente
  192.168.10.190 conectado), pppoe-server OK con br0.881.
- Nota red (2026-08-21): PC wg0 pierde IP/ruta al cambiar de red WiFi —
  restaurar con `systemctl restart wg-quick@wg0`.

## [2026-08-21] - Fix carga indefinida: fetch sin timeout -> fetchT
- BUG: tras el fix de botones (2026-08-20), MWAN/VLANs/bridge/system
  podian quedar "Cargando..." para SIEMPRE. Causa: todos los fetch de
  carga eran SIN timeout — si el backend tarda (load alto) o cae, la
  promesa nunca resuelve y el "Cargando..." del HTML inicial no se
  reemplaza nunca. Ademas el boton "Guardar y Aplicar" (MWAN) quedaba
  en "⏳ Guardando..." eterno si el POST no respondia.
- helpers.js: NUEVA fetchT(url, opts, ms) — fetch con timeout via
  AbortController (default 6s GET / 10s POST explicitos). Reemplaza
  fetch() en TODAS las funciones de carga.
- interfaces.html MWAN: loadConfig usa fetchT; si /api/mwan/config
  falla, marca loaded=true + guarda configError para que render()
  muestre el error EN ROJO (antes render() veia loaded=false y
  status={} y dejaba "Cargando..." infinito). Botones "+ Agregar WAN"
  y "Guardar y Aplicar" ya no quedan muertos. cargarVlans (5s) y
  mostrarAddVlan (5s) tambien con fetchT.
- bridge.html: cargarBridges / cargarBridgePorts / cargarBridgeVlans
  (Promise.all) con fetchT.
- system.html: cargarSystem / Users / Scripts / Scheduler / Logs /
  Files con fetchT.
- Verificado browser real (Alpine 192.168.3.105:8081): MWAN carga +
  "+ Agregar WAN" agrega fila, VLANs + modal OK, bridge VLANS OK,
  scheduler OK, fetchT presente en helpers.js (cache limpio), 0
  errores consola. Backend SIN cambios (frontend puro, sin rebuild).
- Nota red: Alpine responde en 192.168.3.105 (LAN) — la ruta wg
  10.7.0.6->10.7.0.5 no reenvia (ambos peers vivos contra el hub VPS
  pero sin ruta entre si); usar LAN para SSH/deploy.

## [2026-08-20] - Auditoria UI: botones de accion perdidos en fusion + fix eth3
- /interfaces MWAN: restaurado boton "+ Agregar WAN" (mwan.addWan) y
  "💾 Guardar y Aplicar" (id mwan-save-btn) — el JS los referenciaba
  pero el HTML no los tenia (perdidos en la fusion de tabs 2026-08-15).
- /interfaces VLANs: boton "+ Agregar VLAN" + modal (parent/vlan_id/
  nativa) -> POST /api/vlans (el backend ya tenia create_vlan).
- /bridge: botones "+ Nuevo Bridge", "+ Agregar Puerto", "+ Agregar
  VLAN" (funciones existian expuestas pero sin HTML que las llamara).
- bridge.html vlanAdd: payload CORREGIDO al esquema real del backend
  {vlan_id, parent, native} — antes mandaba {interface, vid, ip} viejos
  y el create_vlan fallaba/ignoraba.
- /system Scheduler: boton "+ Agregar Tarea" + botones toggle/delete
  por fila (funciones existian sin UI).
- RED: quitada IP residual 192.168.10.1/24 de eth3 (port del bridge
  br0) — quedaba duplicada con br0 desde la migracion eth3->br0
  (2026-08-15). /etc/network/interfaces ya estaba correcto (eth3
  manual); ahora /api/ip-addresses ya no lista eth3.
- Verificado browser real: MWAN 2 botones, VLAN modal OK, bridge 3
  botones, scheduler 7 filas con toggle/delete, JS node OK en los 3
  archivos. Backend SIN cambios.

## [2026-08-20] - Bypass IPs: unificacion walled-garden + controladores
- NUEVO /etc/Risp/bypass-ips.json — UNA lista para todo acceso sin
  autenticar: [{nombre, ip, dhcp_option:""|138|43, puertos_tcp,
  puertos_udp, comment}]. Eliminados walled-garden.json y
  controladores.json (fusionados en bypass-ips.json).
- apply_bypass(): reglas nft forward comment "Risp-bypass" (sin puertos
  = iif IFACE ip daddr IP accept total; con puertos = dport set por
  tcp/udp) + dhcp-option 138/43 en dnsmasq marcadas "# Risp-bypass"
  (limpia tambien legacy "# Risp-ctrl"), --test+reload.
- API nueva: GET/POST /api/hotspot/bypass (validacion IP/dhcp_option/
  puertos; max 1x138 y 1x43). Rutas viejas /api/hotspot/walled-garden
  y /api/hotspot/controladores = wrappers de compatibilidad sobre bypass.
- main.rs init_hotspot_nft: ELIMINADO set `controladores` + regla
  @controladores accept + apply_wg_rules/load_wg/save_wg — todo via
  apply_bypass(load_bypass()) al boot (junto a ip-bindings).
- UI: tab "Bypass IPs" en /hotspot reemplaza Walled Garden y
  Controladores — tabla Nombre/IP/Option/Puertos/Comment + modal
  simplificado (Nombre, IP, Option select unico, Puertos TCP/UDP,
  Comment) + boton Aplicar.
- Migracion: 6 controladores (Omada 138, UniFi 43, 4x cloud) +
  1 walled-garden (Wikipedia 80,443) fusionados en bypass-ips.json.
- Verificado Alpine REAL: build 1m05s, 9 reglas Risp-bypass, 0 residuos
  (Risp-wg/Risp-ctrl/@controladores), dnsmasq test OK, API bypass 7
  entradas, rutas viejas 200, UI 7 filas + modal OK.

## [2026-08-20] - Controladores UniFi/Omada CONFIGURABLE (nada hardcodeado)
- NUEVO /etc/Risp/controladores.json — gestion de controladores 100% desde
  config, eliminado el hardcode de main.rs init_hotspot_nft (antes: 5 IPs
  + puertos fijos 29810-14/8043/8088/8843/27001/3478/10001/123 en codigo).
  Formato: [{nombre, ip, dhcp_options:["138"|"43"], puertos:[{proto,puerto}]}]
- API nueva: GET/POST /api/hotspot/controladores. POST valida IP IPv4,
  dhcp_options (solo 138/43, max UNA entrada con 138 y UNA con 43 — son
  globales del pool DHCP), puertos (tcp|udp, digitos/comas/guiones).
- apply_controladores() genera y aplica TODO desde el JSON:
  * set nft @controladores: flush + repoblar con todas las IPs (sin
    timeout desde fix anterior)
  * reglas nft forward por puerto con comment "Risp-ctrl" (borra previas
    y recrea)
  * dhcp-option 138/43 en /etc/dnsmasq.conf marcadas "# Risp-ctrl"
    (option 43 = hex TLV calculado automatico desde la IP:
    161.97.67.63 -> 01:04:a1:61:43:3f) + dnsmasq --test + reload
- Se re-aplica al boot (init_hotspot_nft, junto a wg/ib) y al POST API.
- UI: tab "Controladores" en /hotspot (hotspot.html) — tabla nombre/IP/
  options/puertos + modal add (IP, checkboxes 138/43, puertos TCP/UDP)
  + boton "Aplicar config" + eliminar por fila.
- Migracion: valores actuales pasados a controladores.json (Omada
  principal=138, UniFi principal=43, 4x Omada cloud sin options).
- Verificado Alpine REAL: build 1m18s, API 6 entradas, set nft 5 IPs,
  reglas Risp-ctrl 4 (tcp 8080/8443, udp 3478/10001, tcp 8043/8088/
  8843/29810-14, udp 123/27001/29810-14), dnsmasq --test OK, UI 6 filas.

## [2026-08-20] - Fix APs UniFi: option 43 + set controladores sin timeout
- dnsmasq: agregado `dhcp-option=br0,43,01:04:a1:61:43:3f` (option 43
  UniFi = 161.97.67.63 en hex TLV `01:04:IP`). Omada usa option 138
  (IP directa, ya existia); UniFi NO usa 138 — usa option 43 y por eso
  las APs UniFi no aparecian en el controlador aunque Omada funcionaba.
  El formato hex es OBLIGATORIO (el AP espera sub-option 01 len 04 +
  IP hex; `dhcp-option=br0,43,161.97.67.63` envia 4 bytes crudos sin
  TLV y el AP no lo interpreta).
- nft: set `controladores` QUITADO el `timeout 1d` (main.rs init_hotspot
  _nft) — con timeout, los elements expiraban a las 24h si Risp no se
  reiniciaba y el set quedaba VACIO: la regla `ip daddr @controladores
  accept` dejaba de matchear y el inform UniFi (tcp 8080/8443) caia en
  el drop de no-autenticados. Ahora los elements persisten hasta
  reiniciar Risp. Omada funcionaba porque sus puertos (29810-14,
  8043/8088/8843, 27001) son reglas FIJAS en la chain, no dependen
  del set.
- Verificado Alpine REAL: build release 1m23s 0 errores, binario
  mas nuevo que fuente, dnsmasq --test OK + reload OK, nft list set
  controladores = 5 IPs sin timeout, API admin 200 / portal 302.
- PENDIENTE UI: gestion manual de controladores + DHCP options no
  existe en el frontend (ver informe: encaja en tab Walled Garden).

## [2026-08-18] - Auditoria y limpieza: legacy/ + templates obsoletos
- BORRADO legacy/ (8 archivos: Risp-init.sh, accel-ppp, start/setup-accel,
  pppoe-watchdog, proxy.sh, hotspot-profiles.json, README): historicos NO
  usados en produccion; verificado en Alpine que nada los referencia
  (boot real = /etc/local.d/Risp-red.start identico a scripts/, grep
  vacio en /etc/ppp /etc/local.d /usr/local/bin /etc/init.d crontabs)
- BORRADO templates/ppp-ip-up-down.sh y ppp-ip-down.sh: OBSOLETOS —
  ip-up-down apunta a /api/ppp/qos (ruta que ya NO existe; la real es
  /api/ppp/qos/radius con logica MAC en /etc/ppp/ip-up de Alpine);
  backend no los referencia (grep src/ = 0)
- Actualizados README.md y STRUCTURE.md (quitadas refs legacy/,
  templates ppp, app-v3/v4.js inexistentes; pages 37 -> 10)
- Auditoria endpoints: 69 rutas, 3 "sin ref frontend" verificadas VIVAS
  (qos/radius + qos/cleanup = /etc/ppp/ip-up e ip-down; ip-addresses/:if
  /:addr = DELETE dinamico ip.html:225/app.js:419) — NO se tocaron
- Build Alpine: 0 warnings, 0 errores; sin archivos basura en repo
- Limpieza local Alpine: Cargo.lock restaurado (lockfile v4 de cargo
  nuevo) y static/hotspot.bak-1786432005/ borrado (backup portal sin
  referencias)

## [2026-08-18] - UI dock: nombres negros uniformes + activo gris traslucido
- Quitada la clase fl-c del label del dock (app.js): antes cada nombre
  tenia un color distinto (fl-c0..fl-c10); ahora TODOS negros #0f172a
  como los del submenu
- Activo del dock: de morado #c084fc a gris traslucido
  rgba(100,116,139,.45) (slate-500) que deja ver el nombre negro
  correctamente; inactivo sigue blanco translucido
- Verificado browser real: 1 solo color en labels (rgb(15,23,42)),
  activo slate-500 traslucido. Commit 70d1eb0

## [2026-08-18] - UI dock: botones estilo submenu, letras negras
- Botones del menu principal (.di) ahora con el mismo lenguaje visual de
  los tabs del submenu: border-radius 6px (antes pill 999px), fondo
  blanco translucido rgba(255,255,255,.45), borde gris sutil
  rgba(100,116,139,.35)
- Letras negras #0f172a weight 700; activo morado #c084fc + texto negro
  (sin cambio de weight -> sin salto de tamano al click)
- Verificado browser real: inactivo radius 6px/bg blanco translucido,
  123px antes y despues del click. Commit 26d58d6

## [2026-08-18] - UI subnav: fondo plastico claro translucido
- Subnav con fondo rgba(232,236,241,.85) (mismo gris plateado del dock,
  un poco mas transparente) + borde superior gris sutil; antes era
  oscuro rgba(18,18,30,.88)
- Texto .sn y .sn-tab pasado a oscuro (#0f172a / rgba(15,23,42,.65))
  para legibilidad sobre fondo claro; activo blanco solido se mantiene
- info-bar (hora/online/PPPoE/dispositivos) de #94a3b8 -> #2d3748
  (estilo inline en app.js)
- Verificado browser real: subnav rgba(232,236,241,.85), info-bar
  rgb(45,55,72), tabs inactivos oscuros translucidos. Commits 632ae81
  + 7e64165

## [2026-08-18] - UI topnav: dock abajo + tabs encima
- Dock principal (topnav) movido a la parte INFERIOR (fixed bottom:0),
  con sombra hacia arriba; queda pegado al fondo de la pantalla
- Subnav de tabs justo ENCIMA del dock (bottom:var(--topnav-h)); orden
  visual: contenido / tabs / dock
- #main padding-bottom ajustado a subnav-h + topnav-h + margen
  (desktop 98px, movil 0.5rem extra)
- Verificado browser real (10.7.0.5:8081): dock 535-577 (vh 577),
  tabs 503-535. Commit 35a8e48

## [2026-08-18] - UI topnav: negritas fijas, centrado, sin linea inferior
- Texto del menu en negritas 800 SIEMPRE (inactivo y activo); al quitar
  el salto 700->800 el boton YA NO cambia de tamano al click (verificado
  en browser: 123x36 antes y despues del click)
- Menu centrado (justify-content:center); en movil (<768px) flex-start
  para que el scroll horizontal funcione sin cortar el primer item
- Eliminada la linea inferior del contenedor #topnav (border-bottom);
  queda solo la sombra sutil
- Verificado browser real (10.7.0.5:8081): margenes 116/116 px,
  border-bottom none, weight 800. Commits 819e5c4 + 0a59052

## [2026-08-18] - UI topnav: botones gris plateado
- Botones pill del topnav: fondo slate-300 gris plateado
  (rgba(203,213,225,.9)) + borde sutil gris (antes blanco translucido)
- Texto negro #0f172a bold 700 (se mantiene); hover slate-200 #e2e8f0
- Activo sin cambios: morado #c084fc + texto negro weight 800
- Verificado en browser real (10.7.0.5:8081): inactivo slate-300,
  activo morado. Commit a4659fb

## [2026-08-17] - UI topnav: menu como botones visibles
- Items del navbar superior ahora son BOTONES: fondo claro (blanco 92%)
  con texto NEGRO en negrita (700), opacity 1 (antes gris tenue 0.5)
- Hover: fondo blanco solido; activo: fondo morado #c084fc con texto
  negro y weight 800
- Visible bajo sol/brillo alto (misma regla de contraste que las tabs)

## [2026-08-17] - Limpieza warnings de build (39 -> 0)
- Eliminados imports sin usar (main.rs, hotspot.rs)
- Eliminadas funciones/structs/consts dead code: cache_get/set/invalidate
  + CACHE (firewall), hs_config, portal_root_inline, MwanConfigBody,
  PPPOE_SERVER_ARGS, consts ACCT_INTERIM/TERM_* sin uso
- Refactor base64 deprecated -> Engine (STANDARD.encode/decode) en
  hotspot.rs (3 sitios) + import Engine
- Variables sin usar con prefijo _ o eliminadas; mut innecesarios quitados
- Campos nunca leidos quitados (PortalQuery.username, VlanCreate.name/title)
- tokio::join! con let _ =
- Sin cambio de comportamiento; build 0 warnings (verificado en Alpine)

## [2026-08-17] - UI /ppp Secrets: fila de desconectados en rojo
- Tab Secrets: los usuarios DESCONECTADOS (sin sesion activa) se
  muestran con fila roja intensa (#dc2626) + texto blanco y badge
  invertido (blanco/rojo) — alto contraste, visible bajo sol/brillo.
- Conectados sin cambio (badge verde). Drag&drop intacto.

## [2026-08-16] - Guia de arranque para nuevas sesiones
- docs/ARRANQUE-Risp.md: punto de entrada que dice QUÉ leer al iniciar
  sesion (CHANGELOG, GUIA-SISTEMA, architecture, skills risp) + estado
  actual (br0/dnsmasq/Omada/RADIUS) + reglas de trabajo criticas.
- (AGENTS.md en raiz NO se pudo crear: archivo protegido por Hermes,
  aprobacion expiro; la guia vive en docs/.)

## [2026-08-16] - FIX: dnsmasq desincronizado con br0 + sync automatico (commits 98f10b9, 6d072b5)

### Bug (produccion)
- dnsmasq arranco al boot 08-15 21:04 con config vieja (interface=eth3);
  el conf se cambio a br0 a las 23:03 SIN reiniciar el servicio
- Socket UDP 67 quedaba en eth3; los clientes/AP estan en br0 -> sin DHCP
- leases se vaciaron a las 04:01; el AP EAP225-Outdoor perdio su lease,
  quedo en 192.168.0.254 (fabrica) haciendo discovery Omada broadcast sin
  exito -> controlador no lo detectaba; MAX/MARTIN sin portal

### Fix aplicado
1. rc-service dnsmasq restart -> socket en br0; AP renovo DHCP
   (192.168.10.51, hostname EAP225-Outdoor) y YA habla con el controlador
   161.97.67.63:29814 (trafico bidireccional verificado)
2. scripts/Risp-sync-dnsmasq.sh (NUEVO): lee iface de hotspot-server.json,
   reescribe /etc/dnsmasq.conf (lineas interface= y prefijos interface:X,)
   y reinicia dnsmasq solo si difiere. Idempotente.
3. scripts/Risp-red.start: invoca el sync al boot (automatico a la proxima)
4. src/handlers/hotspot.rs post_server: si cambia la iface del hotspot,
   llama al sync (spawn_blocking) -> aplicar interfaz en UI tambien
   sincroniza dnsmasq

### Verificado
- ss -ulnp | grep ':67 ' -> 0.0.0.0%br0:67
- lease AP EAP225-Outdoor 192.168.10.51, ping OK, ARP REACHABLE
- tcpdump: 192.168.10.51 <-> 161.97.67.63:29814 trafico activo
- 5 leases renovando
- commit 6d072b5: fix extraccion iface (sed directo; el grep -o de
  BusyBox con comillas internas devolvia la linea completa y corrompia
  dnsmasq.conf) + salvaguarda que aborta si iface es invalida
- POST /api/hotspot/server con iface igual: NO reinicia dnsmasq
- 3 APs EAP225-Outdoor + TL-WR840N + Archer_C9 + Redmi + HONOR con
  lease; APs .51/.186 informando al controlador (verificado 17:28)

## [2026-08-16] - Limpieza codigo muerto backend + frontend (-523 lineas)

### Backend (Rust) — endpoints huerfanos eliminados (commit 414cb47)
- /api/bridge/ports/remove (bridges::port_remove) — sin consumidores
- /api/dns/delete (dns::delete) — sin consumidores
- /api/firewall/conntrack (firewall::conntrack_status) — huerfano desde la
  eliminacion de la tab Conntrack; tambien struct NatRuleDelete
- /api/firewall/nat/delete (firewall::delete_nat_rule) — sin consumidores
- /api/vlans/configure (interfaces::configure_vlan + struct VlanConfigure) —
  sin consumidores
- /api/vlans/bridge-table — RUTA DUPLICADA de /api/bridge/ports (mismo
  handler bridge_vlans); se elimina la ruta, no la funcion
- CONSERVADOS: /api/ppp/qos/radius y /api/ppp/qos/cleanup — los llaman
  /etc/ppp/ip-up e ip-down en Alpine (verificado en servidor)
- Verificado antes de borrar: 0 referencias en repo + 0 scripts en Alpine

### Frontend (JS) — funciones/archivos huerfanos eliminados
- app.js: addAddress, apiClear, cerrarModal, mostrarModal, getActionBadge,
  getChainStyle, formatPkts, fmtBytes (duplicada de formatBytes)
- wireguard.html: cargarIfaces | firewall.html: moverRegla (UI usa drag&drop)
- interfaces.html: vlanAdd + vlanSave (sin boton que las llame; vlanEdit/Delete si)
- helpers.js: zClearCache (zFetch/zUI se mantienen — se usan)
- BORRADO static/components/format-helpers.js completo (24 helpers sin uso)
  + script tag en templates/base.html

### Fusionable revisado (sin afectar)
- /api/vlans/bridge-table era la unica fusion segura real (ruta duplicada)
- dragStart/dragOver/dragDrop/dragEnd duplicadas en firewall.html y ppp.html
  pero NO identicas (firma/logica distintas) -> NO fusionables sin riesgo
- apiFetch (app.js) y zFetch (helpers.js) son caches fetch paralelos —
  candidato futuro, requiere tocar varias paginas

### Verificado
- JS sintaxis OK (node new Function): 14 archivos, 0 errores
- 0 referencias a lo eliminado en static/ + templates/
- Backend: compilacion real en Alpine (flujo canónico)

## [2026-08-16] - Firewall: eliminar tabs Conntrack y Limits/Log

### UI (commit 8ba8765)
- /firewall pasa de 3 tabs a 1: queda solo `nftables`
- Eliminadas secciones `sec-fw-conntrack` y `sec-fw-limit` del HTML
- Eliminadas funciones `cargarConntrack()` y `cargarLimit()` (y su window export)
- `FW_TABS` solo con nftables; `tabFW()` y `cargarTodoFW()` limpios
- Backend SIN cambios (endpoints /api/firewall/conntrack y limit siguen vivos)
- JS sintaxis OK (node new Function)

## [2026-08-15] - Fusion WireGuard, Firewall, PPP, Hotspot y System en paginas con tabs

### UI (commits c4cf391, 2220e1e, 18eab54, 3bf3512, 42d8928)
- /wireguard: 2 tabs (Interfaces | Peers)
- /firewall:  3 tabs (nftables | Conntrack | Limits/Log) — dashboard nftables
  completo con drag&drop de reglas intacto
- /ppp:       5 tabs (Server | Secrets | Active | Logs | RADIUS Auth) —
  POLLING POR TAB: cada tab arranca su intervalo solo cuando esta activo
  (pppClearTimers al cambiar; Server/Secrets 5s, Active 10s)
- /hotspot:   6 tabs (Server | Cookies | Active | Logs | Walled Garden |
  IP Bindings) — Active poll 10s solo con tab activo
- /system:    6 tabs (General | Users | Scripts | Scheduler | Logs | Files)
  — export/import config + portal hotspot intactos
- app.js: docks WireGuard/PPP/Hotspot/Firewall/System -> 1 item cada uno
- Backend SIN cambios (mismas APIs). Logica copiada intacta.

### Verificado (browser real, 2026-08-15)
- WireGuard: wg0 up + peer 10.7.0.0/24 handshake OK
- Firewall: arbol hotspot/mwan + reglas forward + conntrack 4264 conexiones
- PPP: Server ON, Secrets JuanCa@Hu conectado, Active ppp0, Logs, RADIUS activo
- Hotspot: Server br0, Cookies MOLINO/REF6, Walled Garden wikipedia, IP Bindings
- System: hostname, users, scripts (watchdog), scheduler (15min/hourly), files
- Dashboard (WAN1/WAN2 UP, 24 PPP) y RADIUS sin regresion
- JS sintaxis OK (node new Function) en los 5 archivos + app.js

## [2026-08-15] - Fusion /ip/* (7 subpaginas) en /ip + helper renderSubnavTabs

### UI (commit f2ec99c)
- Nueva `static/pages/ip.html`: 7 tabs internos
  (Addresses | Routes | ARP | DHCP Leases | Pools | DNS | Remote) con TODA
  la logica de las paginas anteriores copiada intacta (sin cambios backend).
- app.js: nuevo helper generico `renderSubnavTabs(tabs, activeKey, switchFn)`
  que pinta [TAB1][TAB2]...[TABX] en la navbar inferior — mismo codigo para
  todas las paginas fusionadas (bridge/interfaces refactorizados para usarlo).
- app.js dock IP: 1 item (`/ip`, page=ip) en vez de 7.
- Botones de accion de cada seccion quedan DENTRO de su tab; tabs solo en
  navbar inferior.
- Backend SIN cambios (mismas APIs).

### Verificado (browser real, 2026-08-15)
- 7 tabs cargan sus datos reales: Addresses (IPs eth0/eth1/lo), Routes
  (default eth0/eth1 + wg0), ARP (3 entradas), DHCP (vacio), Pools
  (br0 .2-.245 5h), DNS (1.1.1.1/8.8.8.8), Remote (inactivo).
- Bridge e Interfaces siguen funcionando con el helper generico.
- JS sintaxis OK (node new Function) en ip/bridge/interfaces/app.js

## [2026-08-15] - Eliminada fila de tabs interna (v5)

### UI (commit 9241bd7)
- Quitada la fila de botones Bridges/Ports/VLANs (y List/MWAN/VLANs) que
  quedaba debajo del header de cada pagina fusionada — los tabs SOLO estan
  en la navbar inferior (subnav).
- tabBridge/tabInterfaces ya no referencian esos botones; el resaltado del
  tab activo lo hace renderSubnav* (.sn-tab-active).
- Verificado browser real: debajo del header va directo la seccion activa;
  subnav inferior = Bridges|Ports|VLANs y List|MWAN|VLANs; tabs internos 0.

## [2026-08-15] - Subnav tabs: sin etiqueta + inactivos translucidos (v4)

### UI (commit 918155d)
- Quitado el span decorativo 'Bridge'/'Interfaces' del final del subnav.
- Tabs inactivos: color rgba(255,255,255,0.55), fondo 7%, borde 28%,
  opacity 0.6 — translucidos pero legibles con sol directo.
- Tab activo: blanco solido #fff + texto oscuro + sombra — diferencia clara.
- Verificado browser real: activo rgb(255,255,255) op=1; inactivo
  rgba(255,255,255,0.55) op=0.6.

## [2026-08-15] - Subnav inferior = botones de NOMBRE de tab (v3)

### UI (commit 20be930)
- Corrige el concepto: la navbar inferior muestra los NOMBRES de tab
  (Bridges/Ports/VLANs y List/MWAN/VLANs), no botones de accion.
- renderSubnav*() pinta los tabs como .sn-tab; al hacer clic cambian el
  tab activo de la pagina fusionada (sin navegar, sin lp).
- Tab activo: fondo blanco + texto oscuro (#0f172a); inactivos: oscuros
  con borde (visible sobre navbar negra, se ven con el sol).
- Estilos .sn-tab/.sn-tab-active en static/styles/main.css (consistente
  con .sn existente).
- Verificado browser real (click en subnav cambia tab y carga su seccion):
  Bridge: Bridges(br0) -> Ports(br0→eth2/eth3) -> VLANs(br0.881)
  Interfaces: List(eth0/eth1) -> MWAN(WAN1/WAN2 up) -> VLANs(br0.881)

## [2026-08-15] - Botones de accion en navbar inferior (subnav) por tab

### UI (commit a268a91)
- bridge.html: tab Bridges -> boton "➕ Add Bridge" en subnav; tab Ports ->
  "➕ Add Port"; tab VLANs -> "➕ Add VLAN". El subnav (navbar negra) muestra
  el boton del tab activo, blanco con texto oscuro (visible con el sol).
- interfaces.html: tab MWAN -> "➕ WAN / ⟳ Refrescar / 💾 Guardar y Aplicar";
  tab VLANs -> "➕ Nueva VLAN"; tab List sin botones (solo etiqueta).
- Eliminados botones duplicados de secciones y headers de cards.
- app.js intacto; cada pagina renderiza #subnav-items via renderSubnav*().
- Verificado en browser real: subnav cambia el boton al cambiar de tab.

## [2026-08-15] - Fix: botones de accion solo en su tab (Bridge/Interfaces)

### UI (commit 32be6c2)
- bridge.html: Add Bridge SOLO en tab Bridges; Add Port SOLO en Ports;
  Add VLAN SOLO en VLANs. Header queda con titulo + Refrescar unicamente.
- interfaces.html: Nueva VLAN SOLO en tab VLANs; header titulo + Refrescar.
- MWAN ya tenia sus botones dentro del card (Refrescar/Guardar) — intacto.
- Verificado con offsetParent en browser real: con Bridges activo, solo
  el boton Add Bridge es visible; port/vlan ocultos (display:none del tab).

## [2026-08-15] - Fusion /interfaces/list + /routing/mwan + /interfaces/vlans en /interfaces

### UI (commit e62cb57)
- Nueva `static/pages/interfaces.html`: 3 tabs internos (List | MWAN | VLANs).
- Tab List: tabla live con poll 2s (reutiliza cargarInterfaces/renderIfs de app.js).
- Tab MWAN: tabla WANs editable (iface/ip/gw/weight/table/mark) + botones
  Refrescar/Guardar + Speedtest WAN (logica completa de routing-mwan.html).
- Tab VLANs: tabla + Nueva/Editar/Eliminar (logica completa de interfaces-vlans.html).
- app.js: dock Interfaces ahora 1 item (`/interfaces`, page=interfaces).
- Backend SIN cambios (mismas APIs).

### Verificado (browser real, 2026-08-15)
- Tab List: eth0/eth1 up con velocidades live (2.7/2.4 Mbps)
- Tab MWAN: WAN1 eth0 up, WAN2 eth1 up, tablas 10/20, marcas 1/2
- Tab VLANs: br0.881 (881, up) + br0 nativa
- JS sintaxis OK (node new Function)

## [2026-08-15] - Fusion /bridge/list + /bridge/ports + /bridge/vlans en /bridge

### UI (commit 71363fe)
- Nueva `static/pages/bridge.html`: 3 tabs internos (Bridges | Ports | VLANs)
  con toda la logica de las 3 paginas anteriores en UN archivo (~440 lineas).
- Botones en cabecera: Add Bridge, Add Port, Add VLAN, Refrescar.
- app.js: dock Bridge ahora 1 item (`/bridge`, page=bridge) en vez de 3.
- Backend SIN cambios (mismas APIs: /api/bridges, /api/bridge/ports, /api/vlans).

### Verificado (browser real, 2026-08-15)
- Tab Bridges: br0 con ports eth2 (🟢), eth3 (🟢)
- Tab Ports: Bridge|Puerto|VLANs — br0→eth2, br0→eth3
- Tab VLANs: br0.881 (parent br0, vid 881, IP 192.168.20.1)
- JS sintaxis OK (node new Function) en bridge.html y app.js

## [2026-08-15] - Hotspot migrado a bridge br0 (eth2+eth3) + VLAN 881 sobre bridge

### Contexto
- eth2 (192.168.30.1/24, sin cable) y eth3 (192.168.10.1/24, hotspot) ahora
  son ports de un bridge br0. El hotspot sirve en br0 (una sola subred
  192.168.10.0/24). La VLAN 881 taggeada (PPPoE) se movio de eth3.881 a
  br0.881: clientes PPPoE pueden llegar por eth2 O eth3 con tag 881.

### Cambios en Alpine (config)
- ELIMINADA vlan eth3.30 (interfaces.d/eth3.30) — tenia la MISMA IP
  192.168.30.1/24 que eth2 (conflicto latente; eth3.30 nunca subia).
- /etc/network/interfaces: eth2/eth3 como `inet manual` (ports del bridge);
  br0 static 192.168.10.1/24 con bridge_ports eth2 eth3; br0.881 static
  192.168.20.1/24 (vlan-raw-device br0, vlan-id 881). eth3.881 eliminada.
- /etc/dnsmasq.conf: interface=eth3 -> br0 (bind-interfaces), pool y
  dhcp-option apuntan a br0.
- /etc/Risp/hotspot-server.json: iface eth3 -> br0.
- /etc/init.d/pppoe + /etc/local.d/Risp-red.start: pppoe-server -I br0.881
  (antes eth3.881); respaldo de IP movido a dev br0.
- Bridge creado via API del frontend (POST /api/bridges {name:br0, ports:[eth2,eth3]}).

### Cambios en codigo Rust (commit 81fe515)
- ppp.rs: PPPOE_SERVER_ARGS y pppoe_start usan -I br0.881 (era eth3.881).
- hotspot.rs apply_ib_rules: usa cfg.iface en lugar de "eth3" hardcodeado
  (las reglas Risp-ib quedaban muertas al migrar la iface).
- hotspot.rs (defaults) y main.rs (init_hotspot_nft, arp_iface): fallback
  eth3 -> br0.
- ip_addresses.rs / interfaces.rs: filtro ifb_* generico (era ifb_eth3
  hardcodeado).

### Verificado
- Admin :8081 HTTP 200; portal :80 302 (redirect login).
- nft: 23 reglas con iif "br0" (redirect 80, hotspot_auth, drop no-auth).
- dnsmasq escucha en br0 con pool 192.168.10.2-245; API /api/pools OK.
- pppoe-server activo en br0.881; sesiones ppp0/ppp1 previas siguen vivas.
- Backups: /root/backup-Risp-20260815-225525 y /root/backup-Risp-bridge-20260815-230302.

### Nota
- Decidido NO llevar 192.168.30.1/24 al bridge: el hotspot disena para UNA
  subred (nft deriva hs_net del gw; dnsmasq pool unico). eth2 es port L2 puro.

## [2026-08-15] - Repositorio organizado: legacy/ + docs actualizados

- [OPS] Movidos a `legacy/` (con README explicativo) los archivos NO
  usados en produccion: Risp-init.sh (init OpenRC viejo; el boot real es
  /etc/local.d/Risp-red.start), accel-ppp.conf/start-accel.sh/setup-accel.sh
  (PPPoE accel-ppp no adoptado), pppoe-watchdog.sh (watchdog viejo, no
  instalado), proxy.sh (apuntaba a :8080 inexistente) y
  hotspot-profiles.json (perfiles eliminados del producto).
- [DOCS] README.md reescrito con la realidad: Risp, puertos
  :80 portal / :8081 admin (NO :8080), app.js canonico, 37 paginas SPA,
  18 handlers, 10 docks sin Profiles, reglas de entorno y flujo deploy.
- [DOCS] STRUCTURE.md, MEMENTO.md y docs/README.md: corregidos puertos
  obsoletos (:8080 -> :80/:8081), app-vN.js -> app.js, tabla real de
  /etc/Risp, refs a legacy/ actualizadas.

## [2026-08-15] - Fase2: cookies de reconexion ARREGLADAS (cause 2 conserva)

- [FIX] hotspot.rs session_disconnect_internal: la cookie server-side se
  borraba en TODA expulsion excepto idle (cause 4) — la reconexion por
  cookie era codigo muerto (0 usos en produccion, confirmado por logs).
  Ahora se CONSERVA en cause 1 (misma MAC/IP nueva), 2 (Lost-Carrier:
  ARP cleanup + CoA-POLL) y 4 (idle) → el cliente que se fue del WiFi
  vuelve y se reconecta SOLO via cookie (RADIUS re-auth) sin user/pass.
  Se BORRA solo en cause 5 (Access-Reject/saldo — RADIUS denego) y 6
  (Admin-Reset/cookie invalida — corte deliberado): ahi login manual.
- El flujo de reconexion (auto_reconnect_from_cookie + portal_root re-
  auth con stale_ips, make_room, QoS, acct-start y Max-Age=0 en fail)
  ya estaba completo; el unico bloqueo era el borrado agresivo.

## [2026-08-15] - Fase1 robustez: eliminados 24 unwraps de panic potencial

- [BACKEND] hotspot.rs: nuevo helper `now_secs()` (unwrap_or(0)) y
  reemplazados 19 `SystemTime::now().duration_since(UNIX_EPOCH).unwrap()
  .as_secs()` — un reloj hacia atras (NTP/ajuste) ya no puede panic.
- [BACKEND] hotspot.rs: store.as_mut().unwrap() -> if let Some;
  cfg.as_ref().unwrap() -> unwrap_or_else con defaults (get_hs_config
  ya garantizaba Some por construccion, ahora sin panic posible).
- [BACKEND] interfaces.rs: vlans.unwrap() x2 -> match + .len().
- [BACKEND] mwan.rs: result.as_object_mut().unwrap() y
  child.stdin.unwrap() -> if let.
- Quedan SOLO .body(...).unwrap() (builder axum infalible) y
  TcpListener::bind().unwrap() de arranque (fail-fast correcto).

## [2026-08-15] - Secrets PPP: eliminadas columnas Rx/Tx Mbps y su logica

- [UI] ppp-secrets.html: ELIMINADAS columnas "Rx ↓ Mbps" / "Tx ↑ Mbps",
  el boton "Velocidad OFF/ON", la logica de delta de bytes (prevBytes/
  prevTime/nowBytes), fmtMbps, toggleSpeedMode y el poll 2s. El poll
  queda fijo a 5s (restartPoll + setInterval). Se mantienen drag&drop,
  orden manual, desconectar, eliminar y el estado Conectado/Desconectado.
  El fetch de /api/ppp/active se conserva (para marcar conectados).

## [2026-08-14] - FIX caida total por FDs agotados (keep-alive indefinido)

- [FIX] CAIDA: el portal :80 acumulaba ~1004 conexiones ESTAB idle (1 FD
  c/u) y agotaba el ulimit soft 1024 → accept() EMFILE silencioso → backlog
  lleno → admin :8081 y portal inaccesibles (timeout), COA-POLL fallaba
  (no podia abrir socket saliente). hyper 1.x no expone idle-timeout.
- [BACKEND] src/main.rs: axum::serve (keep-alive indefinido) reemplazado
  por serve_http() con hyper http1::Builder keep_alive(false): cada request
  cierra su conexion → no se acumulan FDs por clientes ociosos. Preserva
  ConnectInfo<SocketAddr> en el hotspot (equivale a
  into_make_service_with_connect_info). Cargo.toml: hyper = { version =
  "1", features = ["server","http1"] } + hyper-util + tower feature util.
- [OPS] scripts/Risp-red.start: ulimit -n 65535 antes de lanzar Risp
  (defensa en profundidad; boot persistente via /etc/local.d/Risp-red.start).
- [OPS] scripts/Risp-watchdog.sh: ademas del relanzamiento por proceso
  muerto, ahora detecta HANG (proceso vivo sin respuesta HTTP): check
  curl localhost:8081, 2 fallos consecutivos = relanzar (pid real via ss).
  Alerta proactiva de FDs > 80% del limite (logger). ulimit -n 65535 en
  cualquier relanzamiento.

## [2026-08-08] - Dashboard UP/DOWN + MWAN fix + speedtest multiwan + Files/Export/Import

- [UI] Dashboard: eliminado el subtítulo de IPs/desglose — las cards
  WAN1/WAN2 quedan solo con UP/DOWN.
- [FIX] /routing/mwan: el botón ➕ "no funcionaba" — render() re-inicializaba
  this.wans desde el config en CADA render y el push de addWan() se perdía.
  Ahora inicializa SOLO la primera vez (_initialized) y Refrescar lo resetea
  para re-sincronizar desde el backend.
- [SPEEDTEST] Multiwan: el backend acepta CUALQUIER WAN del store MWAN
  (antes wan1/wan2 hardcode) y la UI genera un botón por WAN existente
  (dinámico desde /api/mwan/status).
- [FILES] NUEVO: GET /api/system/files (lista /etc/Risp/*.json),
  GET /api/system/export (JSON {components}), POST /api/system/import
  (restaura con backup .bak-ts, valida nombres), GET
  /api/system/files/hotspot/download (tar.gz del portal),
  POST /api/system/files/hotspot/upload (respalda + extrae, rollback).
  UI: system-files.html con Exportar/Importar + Descargar/Subir hotspot.

## [2026-08-08] - Dashboard IPs por WAN + speedtest en MWAN + walled-garden fix + auditoria

- [UI] Dashboard: ELIMINADA card "Clientes". WAN1/WAN2: "Flujos" →
  "IPs" (clientes unicos de conntrack por WAN) + desglose "PPP N ·
  Hotspot M" cuando la WAN esta activa (backend: count_all_client_ips
  clasifica por subred 192.168.20.x PPP / 192.168.10.x Hotspot).
- [UI] Speedtest WAN: movido de /system/general a /routing/mwan (bajo
  la tabla de WANs). Eliminado de General.
- [HOTSPOT] walled-garden FIX: si se añade SOLO domain (ip='—'), el
  backend lo resuelve a IP con getent hosts — antes se guardaba '—' y
  apply_wg_rules NO aplicaba ninguna regla nft (no funcionaba). Ahora
  valida IPv4, usa el iface del config (antes eth3 hardcodeado) y
  rechaza dominios no resolubles con mensaje claro.
- [AUDITORIA] 39 GETs probados en Alpine (todos 200, JSON valido).
  FIX: /api/mwan/config devolvia {"status":"ok"} (stub) — ahora expone
  mode/distribution/wans reales del store.

## [2026-08-08] - /ip/pools: editar pool (lease o rango) + columna ACCIONES

- [BACKEND] NUEVO POST /api/pools/update {start, end, interface, lease}:
  reemplaza la línea dhcp-range con start exacto (misma validación que
  create: IPv4, iface segura, lease sin espacios; atómico + reload +
  rollback). La IP inicial identifica el pool y NO se cambia.
- [UI] /ip/pools: columna "ACCIONES" con ✏️ Editar (modal precargado con
  IP final, interface y lease actuales) + 🗑 Eliminar.

## [2026-08-08] - Cookies log + DHCP leases (sort/buscador) + ppp-secrets fluido

- [HOTSPOT] zlog! ahora #[macro_export] (disponible en main.rs). Eventos de
  cookie a /tmp/Risp.log: "se conecto desde cookie (via MAC)", "COOKIE
  RECHAZADA (no existe server-side)", "COOKIE IGNORADA — MAC no coincide".
  Antes eran println! (stdout perdido con nohup > /dev/null) — la
  reconexión por cookie no se podía verificar.
- [DHCP] dhcp_leases.rs: hostname limpio — el clientid (01:xx) ya no se
  pega al hostname; "*" se muestra como "—". Antes "ZTE-Blade 01:xx" y
  "* 01:xx" rompían el buscador.
- [UI] /ip/dhcp-server: buscador por IP/MAC/Hostname + click en "IP"
  ordena menor→mayor (toggle ▲▼). /ip/pools: columna LEASE visible
  (el backend ya la exponía).
- [UI] /ppp/secrets: mismo mecanismo de velocidad que /interfaces/list
  (poll único + delta de bytes del kernel + fetch directo sin cache).
  Switch "⚡ Velocidad: OFF/ON (2s)": OFF (default) = poll base 5s y
  columnas velocidad "—" SIN calcular ni pedir velocidad extra.

## [2026-08-08] - Speedtest de WANs (CLI oficial Ookla + UI)

- [NUEVO] POST /api/system/speedtest {wan, n}: mide la capacidad REAL
  de cada WAN. Usa el CLI oficial de Ookla 1.2.0 musl
  (/usr/local/bin/speedtest, multi-stream) — el speedtest-cli python
  subestima (1 stream + latencia alta). Lee la IP del store MWAN, crea
  regla ip rule temporal pref 30000 (no toca el balanceo fwmark de
  clientes), corre N rondas con bind -i, BORRA la regla SIEMPRE.
  Media de rondas + historial /etc/Risp/speedtest-history.json
  (50 muestras/WAN, atómico). Lock: 1 prueba a la vez.
- [UI] System > General: bloque "Speedtest WAN" con botones WAN1/WAN2,
  rondas + media + media histórica.
- [DOC] docs/SPEEDTEST-WANS.md. Resultados iniciales: ambas WANs =
  Starlink, muy variables (WAN1 ~147/37, WAN2 ~82/19 Mbps media de 3).
- Aclarado: Ookla mide última milla (capacidad del upstream); el VPS
  (iperf3) mide path real (puede subestimar, nunca exagera). Para
  capacidad de cada WAN: Ookla. VPS NO tocado.

## [2026-08-08] - /api/ppp/active: ELIMINADO uptime (baja de 330ms a ~15ms)

- [PERF] ppp.rs: eliminado ppp_uptime() + format_uptime() del active_list.
  ANTES ejecutaba 3 comandos sync por interfaz (pgrep+awk+awk = 7
  procesos) → ~235 procesos por llamada con 33 PPP (330ms). AHORA solo
  `ip -j -s link show type ppp` → ~15ms. El operador solo necesita
  conectado/desconectado (los contadores del dashboard solo usan length).
- [UI] ppp-active.html y ppp-secrets.html: columna Uptime ELIMINADA
  (backend ya no la expone). ppp-secrets: índices de celdas ajustados.

## [2026-08-08] - /ppp/secrets: velocidad 1s con switch ON/OFF

- [UI] ppp-secrets.html: botón "⚡ Velocidad 1s: OFF/ON" (persistido en
  localStorage). OFF (default): poll normal 5s, sin peticiones extra.
  ON: poll de /api/ppp/active cada 1s SOLO en esta página (1 petición/s)
  que actualiza las celdas Rx/Tx sin re-renderizar la tabla. El render
  completo (secrets+estado) sigue a 5s. Los timers se pausan durante
  drag&drop.
- [FIX] cache apiFetch: el poll de 1s debe usar fetch DIRECTO — apiFetch
  cachea 3s ('ttl || 3000' anula ttl=0) y devolvía siempre el mismo dato
  → delta 0 → velocidad 0.00. Además el render de 5s reusa el último
  valor del poll (speedVal) en vez de recalcular (recalcular con el
  snapshot recién escrito daba 0.00 y pisaba las celdas).

## [2026-08-08] - /ppp/secrets: columnas Rx/Tx velocidad en tiempo real (Mbps)

- [UI] ppp-secrets.html: nuevas columnas "Rx ↓ Mbps" y "Tx ↑ Mbps" para
  sesiones conectadas. Velocidad calculada en el cliente con el delta de
  bytes del kernel (stats64 rx/tx que ya expone /api/ppp/active) entre
  polls de 5s: (bytes₂-bytes₁)*8/Δt. Primera muestra "—" hasta tener 2
  puntos. Verificado con JuanCa@Hu (id 1, activo).

## [2026-08-08] - Reauth hotspot espaciado + timeout RADIUS hotspot 6s

- [RADIUS] Fix "Ignoring duplicate packet" en FreeRADIUS: causa raíz = el
  reauth del hotspot (cada 300s, cycle%5==0) reauticaba TODAS las sesiones
  en el MISMO ciclo → ráfaga sincronizada → FreeRADIUS encolaba (SQL
  authorize) → el NAS reenviaba a los 3s → duplicados (RFC 5080).
- [1] hotspot.rs: reauth ESPACIADO por sesión — `(cycle + session_idx) % 5`.
  Cada sesión sigue reauticándose cada 300s pero en ciclos distintos
  (~N/5 por ciclo en vez de N). Server NO tocado.
- [2] hotspot.rs radius_auth: timeout 3s → 6s (igual que radius_timeout del
  PPP, ya en radiusclient.conf). Aplica al reauth, login y validación de
  cookies del portal.
- Aclarado: el timeout NO es atributo RADIUS configurable desde
  daloRADIUS/ticket — es config local del NAS (código/radiusclient.conf).
  Acct-Interim-Interval SÍ es atributo por-usuario (radreply) y queda
  documentado como opción para reducir interims del PPP.

## [2026-08-08] - Fix #11 interims PPP + dock System reorganizado

- [#11] radius_timeout 3 → 6s: mitiga "Interim accounting failed" del pppd
  (el server RADIUS tarda >3s en responder; el plugin no tiene flag para
  desactivar interims). Aplicado en radius.rs (fallback) + radiusclient.conf
  real (backup). Aplica a nuevas sesiones ppp.
- [UI] Dock System reorganizado: "General" (ex Identity) con Kernel/Arch/
  CPU/cores/Load/Mem/Disk/time/timezone + Users, Scripts, Scheduler, Logs,
  Files. ELIMINADOS del subnav: Resources, Clock, NTP. Páginas huérfanas
  system-resources/clock/ntp eliminadas del repo. Mapeo pageInits limpiado.

## [2026-08-08] - revisa.md: logs auth PPP/hotspot + system info + script huérfano

- [P2] NUEVO /api/ppp/logs/auth: eventos de AUTENTICACIÓN RADIUS/PPP
  (accept/reject/failed/timeout/MSCHAP/ip-up) desde /var/log/messages.
  Botón "🔐 Auth RADIUS" en ppp-logs.html (errores en rojo).
- [P2] NUEVO /api/hotspot/logs: eventos del portal/RADIUS del hotspot
  (login/BYPASS/ACCT/INTERIM/COA/REJECT) desde /tmp/Risp.log + página
  hotspot-logs.html + enlace "Logs" en el subnav del dock Hotspot.
- [P2] system/logs: ahora filtra ppp/pppoe/Risp/watchdog (100 líneas).
- [P2] system-identity.html: añade CPU Load (5m), Total/Used/Free Memory
  y Total/Used/Free Disk (el backend ya los exponía).
- [P2] ELIMINADO scripts/install-ppp-qos.py (huérfano confirmado — el
  QoS lo aplica Risp vía API desde 08-02).

## [2026-08-08] - Boot pool parametrizado + revisa.md documentado

- [FIX] Boot scripts (local.d/Risp-red.start + init.d/pppoe): pool PPPoE
  PARAMETRIZADO desde /etc/Risp/ppp-radius.json (antes -R .100 -N 100
  hardcodeado). Aplica al próximo boot/reinicio del pppoe-server (el
  proceso actual sigue intacto). Backup .bak-20260808 en Alpine.
  Copias de referencia en scripts/Risp-red.start + scripts/init.d-pppoe.
- [FIX] main.rs L740: comentario obsoleto corregido (el orden REAL es
  init_hotspot_nft → apply_nft_rules desde 9d7958b).
- [FIX] interfaces.rs list_interfaces: excluye ifb0/ifb1/ifb_pppN del
  listado (revisa.md #2) — son internas del QoS.
- [DOC] NUEVO docs/PENDIENTES-REVISA.md: estado de TODOS los puntos del
  archivo del operador (FreeRADIUS duplicate packet investigado, watchdog
  verificado NO huérfano, install-ppp-qos.py HUÉRFANO, sistema files/logs
  pendientes).

## [2026-08-08] - Pendientes CERRADOS: atómicos, backups, tokenizer, bridges, radius DELETE

- [P1] interfaces.rs: 3 escrituras de /etc/network/interfaces ahora
  ATÓMICAS (tmp+rename): create_vlan, delete_vlan, set_vlan_title.
  (completa el patrón dns/pools/ip_addresses/mwan/radius/ppp).
- [P1] ppp_radius.rs: BACKUP (.bak-<ts>) antes de sobrescribir
  radiusclient.conf, servers y pppoe-server-options (rollback manual).
- [P2] firewall.rs create_nft_rule: TOKENIZER que respeta comillas dobles
  (antes split_whitespace rompía "comment \"mi regla\"").
- [P2] bridges.rs: PERSISTENCIA en /etc/network/interfaces (auto/iface/
  bridge_ports) en create/delete — antes el bridge se perdía al reboot.
  Nombre validado. Atomic.
- [P2] radius.rs: NUEVO DELETE /api/radius/servers (por nombre) — antes
  no existía; protege el fallback "radius-main" (no deja la lista vacía).
- [P2] bridges.rs port_add/port_remove: PERSISTEN los ports en
  /etc/network/interfaces (bridge_ports) — antes solo runtime; ahora el
  puerto agregado/quitado sobrevive al reboot.
- [OK] Verificado que apply_qos_ppp ya exige ip+iface; mwan status ya
  usa detección real (detect_status, no el store).
- [ALTA] firewall: `nft list chain` SIN `-a` NO muestra "# handle N" —
  la protección de delete (unwrap_or(true)) negaba TODOS los borrados
  (ninguna regla se podía eliminar). Fix: `nft -a list chain` en los 4
  sitios (delete_nat_rule, delete_filter_rule, move_nft_rule,
  move_nft_rule_to) + comparación en la MISMA línea (no i-1). VERIFICADO:
  regla counter de prueba creada con comment (tokenizer) y borrada OK.

## [2026-08-08] - Auditoría ronda 3: firewall + routes UI + pendientes P2

- [ALTA] conntrack_status ROTO en Alpine: `conntrack -o json` NO existe
  (v1.4.8) → dashboard SIEMPRE 0. Fix: `conntrack -L` texto (estado =
  columna 4). /proc/net/nf_conntrack no existe en este kernel.
- [P1] delete_nat_rule: protegidas reglas CRÍTICAS (masquerade/redirect/
  drop 8081) — antes se podia borrar el masquerade del hotspot y los
  clientes perdian internet en silencio.
- [P1] move_nft_rule_to: verifica delete/add (antes `let _` → regla
  PERDIDA silenciosamente si el re-add fallaba).
- [P2] routes UI: la fila "default" mostraba botón 🗑 que SIEMPRE fallaba
  (backend la prohibe) → ahora badge "MWAN" sin botón. Hint de creación
  ya no sugiere 0.0.0.0/0 (prohibida). Escape escHtml en onclick.
- [P2] list_vlans: vlan_id NUMÉRICO (antes string) + campo "prefix".
- [P2] configure_bridge_port: pvid SIEMPRE untagged (antes pvid+tagged =
  error "Invalid argument") + verifica que el puerto sea miembro de un
  bridge (error claro si no).
- [P2] NUEVO POST /api/ppp/secrets (upsert por username) — antes NO
  existia API create/update. "***" conserva el password actual.
  VERIFICADO: crear, update, enmascarado y delete OK.
- [P2] list_vlans: ip/prefix REALES (antes siempre vacíos) — el parse de
  `ip -o -4 addr` usaba splitn(5,' ') y ip -o ALINEA con multi-espacios
  → campos vacíos. Fix split_whitespace + dev clean_name (sin @parent).

## [2026-08-08] - P2 auditoría ronda 2: routes UI rotos + secrets + firewall + watchdog

- [ALTA] routes.rs: crear/borrar rutas desde la UI SIEMPRE fallaba —
  la UI mandaba {destination, iface} y el backend leia {dst, ifname}.
  Ahora acepta ambos nombres; metric aplicado; list() devuelve shape
  limpio {"routes":[...],"rows":N} (antes array raro [routes,{rows}]).
  UI ip-routes.html alineada (usa POST /api/routes/delete, no DELETE
  /api/routes inexistente). VERIFICADO en vivo (crear+borrar ruta OK).
- [P2] ppp.rs secrets_list: passwords ENMASCARADOS ("***") — antes se
  exponian al SPA (ninguna pagina los usa).
- [P1] ppp.rs disconnect_user: verifica el RESULTADO del kill — antes
  `let _` ignoraba el fallo y respondia "disconnected" falso. Ahora
  responde 400 si no pudo matar. kill_cmd reescrito en raw string.
- [P2] firewall.rs create_nft_rule: valida table (hotspot/mwan/filter),
  chain alfanumerica, rule sin caracteres de control.
- [P1] main.rs watchdog MWAN: NUNCA `ip route del default` en bucle
  (borraba TODAS las default incl. la otra WAN; si el add fallaba el
  router quedaba sin salida). Ahora SOLO `ip route replace` (atomico).

## [2026-08-08] - P1 lote 5: locks RMW completos + doc NAS RADIUS

- [P1] Locks RMW en TODOS los módulos con read-modify-write:
  IPADDR_LOCK (ip_addresses sync_interfaces), INTERFACES_LOCK (3 bloques
  de /etc/network/interfaces: create_vlan, delete_vlan, set_vlan_title),
  POOLS_LOCK (add/delete dnsmasq.conf, drop antes del reload .await),
  MWAN_STATE_LOCK (fase 2 de post_mwan_config). Completa el patrón
  SECRETS_LOCK de PPP — se acabaron las carreras entre handlers y syncs.
- [DOC] NUEVO docs/Risp-ALPINE.md: arquitectura REAL del sistema
  (NAS RADIUS: hotspot + PPPoE autentican contra FreeRADIUS .63; no hay
  auth local), configs reales, flujos auth/acct/CoA/QoS, redes, nft,
  puertos, servicios, checklist de verificación.
- [DOC] config-examples nuevos: ppp-radius.json, radius-servers.json,
  radiusclient.conf (NOTA: /etc/radiusclient, no -ng), pppoe-server-options.
- [DOC] Hallazgos auditados: unbound :53 (resolver) + dnsmasq :5353 (DHCP),
  pppoe-server con pool provisional -R .100 hasta próximo restart,
  radius-servers.json vacío con fallback hardcodeado, accounting PPP off.

## [2026-08-08] - P1 lote 4: password local, atómicos, validaciones MWAN/PPP

- [ALTA] ppp.rs: NUNCA más usar el username como password en chap-secrets
  (auth local bypass). Secrets sin password (auto-registro MSCHAPv2) →
  secret ALEATORIO que no coincide → la auth local falla (su auth es RADIUS).
- [P1] Escrituras atómicas tmp+rename añadidas: secrets PPP
  (save_secrets_to_disk), mwan write_state, radius save_servers.
- [P1] ppp_radius.rs post_config: valida nas_ip/dns1/dns2/pool_start/pool_end
  como IPv4 (antes cualquier basura se guardaba).
- [P1] mwan apply_wan_ip_change: si el add tras el flush falla, ROLLBACK
  restaura las IPs viejas (antes la iface quedaba SIN IPv4 = WAN perdida).
- [P1] mwan post_mwan_config: valida iface/ip/gateway de cada WAN antes de
  tocar el sistema (antes inyección de líneas en /etc/network/interfaces).

## [2026-08-08] - P1/P2 lote 3: locks, MWAN weight, pool UI, ifb leak (globales)

Cambios GLOBALES (config única para TODOS los clientes hotspot+PPP).
CoA WG real: PENDIENTE (excluido por el usuario).

- [P1] LOCK secrets PPP (SECRETS_LOCK): serializa load-modify-save en
  secrets_delete, secrets_order y auto_register_from_connection (el sync
  60s ya no puede "resucitar" secretos borrados ni perder reorden).
- [P1] MWAN check_wan_ping: ping al GATEWAY de la WAN (antes 8.8.8.8 con
  -I dependía de la ruta MAIN → WAN viva declarada caída).
- [P1] MWAN weight: el distribution "70/30" AHORA se aplica (nft numgen
  random mod 100 con rangos) — antes jhash 50/50 fijo.
- [P1] pppoe_start: pool parametrizado desde ppp-radius.json (pool_start/
  pool_end de la UI) — antes -R hardcodeado 192.168.20.100 -N 100.
  load_config() hecho pub.
- [P2] qos_cleanup: elimina filtro UP en ifb_pppN + ip link del ifb
  (leak corregido — antes el ifb quedaba para siempre).
- VERIFICAR: nft mwan con numgen, pppoe sin reinicio (el pppoe-server ya
  corre; el cambio aplica al próximo start).

## [2026-08-07] - P1/P2 seguros (sin tocar WireGuard — acceso remoto)

- [P1] ip_addresses.rs: validación CIDR/iface en add/delete (antes aceptaba
  IPs en lo/eth0/ppp*/ifb → rompía MWAN); sync_interfaces con escritura
  atómica tmp+rename.
- [P1] routes.rs: dst validado (CIDR) y PROHIBIDO 0.0.0.0/0 y ::/0 (secuestro
  de tráfico); delete exige dst (antes OPCIONAL → borraba la default);
  gateway/ifname validados.
- [P1] ppp.rs remote_set: IP restringida a rangos locales (192.168.10.x
  hotspot / 192.168.20.x PPPoE) — antes cualquier IP = DNAT abierto.
- [P2] system.rs: bash→sh (Alpine sin bash); UTF-8 panic en src_preview
  (byte 80) corregido (chars().take(80)).
- [P2] dhcp_leases.rs: hostname con ESPACIOS ya no desplaza los campos
  (antes parts[3] truncado + id mal).
- [P2] scripts/ip-up del REPO sincronizado con el sistema real (guarda MAC
  + curl qos/radius con --max-time 5) — el repo estaba desactualizado.
- [P2] ppp_radius.rs write_ip_up: curl con --max-time 5 (el sed MAC ya era
  correcto en el código).
- WireGuard NO modificado (vía de acceso remoto).

## [2026-08-07] - P0/P1: fixes de seguridad e integridad (lote pendientes)

- [P0] dns.rs: ELIMINADA shell injection (sh -c echo/sed) → fs append con
  validación Ipv4Addr + escritura atómica tmp+rename + dedup. VERIFICAR.
- [P0] command.rs: whitelist de scripts CANONICALIZADA (evita traversal ../);
  fire-and-forget SOLO para nombre exacto reboot-alpine.sh (antes substring
  "reboot"); run_script con timeout 30s; cmd_wireguard_add con rollback si
  wg set falla (antes dejaba zombie).
- [P0] bridges.rs: delete SOLO permite bridges reales (ip -j link show type
  bridge) — antes podía borrar eth0/eth3/wg0 (caída total).
- [P0] interfaces.rs: delete_vlan por bloque EXACTO (antes substring borraba
  eth3.100 al borrar eth3.10); set_vlan_title sanitiza caracteres de control
  (antes \n inyectaba comandos en el boot).
- [P0] pools.rs: delete por start EXACTO (antes substring borraba de más) +
  error si no hay match; create valida IPs/iface/lease; escritura atómica +
  VERIFICA reload dnsmasq con rollback (antes "success" sin aplicar).
- [P0] firewall.rs: delete_filter_rule PROTEGE reglas críticas (8081,
  redirect, masquerade, drop, accept); move_nft_rule verifica delete y
  re-add (antes errores ignorados = regla perdida silenciosamente).
- [P1] radius.rs: GET enmascara secret ("***"); POST valida campos y
  actualiza por nombre (antes duplicaba); ppp_radius.rs get_config usa
  el JSON enmascarado.
- [P1] main.rs: ORDEN DE BOOT corregido — init_hotspot_nft AHORA PRIMERO,
  apply_nft_rules (MWAN) después (antes la tabla hotspot no existía →
  masquerade WAN fallaba en silencio tras reboot).

## [2026-08-07] - correcciones verificación final (wg-peers stale + permisos + ip-up)

- [ALTO] wg-peers-wg0.json STALE (peer MssW del server RADIUS) → CORREGIDO
  en Alpine: JSON reescrito con el peer REAL del VPS (IIZT, allowed
  10.7.0.0/24, endpoint 95.111.238.114:51820, keepalive 25, sin preshared).
  Ahora una regeneración de wg0.conf desde el JSON sería segura.
- [ALTO] wireguard.rs: peers_add y peers_delete ahora RECHAZAN interface=wg0
  (antes solo delete() estaba protegido) → el panel NO puede regenerar
  wg0.conf con peers del JSON. VERIFICAR con build.
- [MEDIA] Permisos 644 → 600 en Alpine: hotspot-server.json,
  hotspot-cookies.json, ppp-radius.json, wg-peers-wg0.json (secretos).
  wg0.conf ya era 600.
- [MEDIA] ip-up: curl de QoS con --max-time 5 (evita bloqueo de pppd si
  el backend cuelga). Aplicado en /etc/ppp/ip-up de Alpine.
- Verificación general: túnel WG OK (handshake fresco, transfer creciendo),
  Risp PID 14408, nft input correcto, SSH OK.

## [2026-08-07] - auditoría completa por componente (verificada contra Alpine REAL)

- REVISIÓN solo-lectura del sistema Alpine por componente (configs, procesos,
  permisos, nft, rutas) — NADA modificado en el sistema.
- CREADO docs/auditoria/ — 11 changelogs de bugs+fixes POR COMPONENTE
  (fechado, creciente, sin código): HOTSPOT (3 rondas), WIREGUARD (2 rondas),
  PPP, RADIUS, FIREWALL, BRIDGE, INTERFACES, IP, MWAN, SYSTEM, DASHBOARD.
- HALLAZGO NUEVO: wg-peers-wg0.json contiene peer STALE del server RADIUS
  (MssW) — riesgo de caída de gestión si el panel regenera wg0.conf.
- VERIFICADO en vivo: ip-up EXISTE y llama QoS por API (sin --max-time);
  ip-down EXISTE (limpia QoS + elimina interfaz); radius-servers.json VACÍO
  (módulo sin uso); permisos 644 en archivos con secretos; dnsmasq port 5353;
  33 sesiones ppp + 33 ifb_ppp; mwan.json wan1 eth0/wan2 eth1.
- AUDITORIA-COMPLETA.md: secciones actualizadas con verificaciones en vivo
  (PPP, RADIUS, WireGuard) + §9 índice de changelogs por componente.
- GUIA-AUDITORIA.md: inventario de docs con docs/auditoria/*-BUGS.md.
- Memoria: flujo de auditoría guardado (revisar → doc por componente →
  changelog fechado creciente → actualizar AUDITORIA-COMPLETA+GUIA → git).

## [2026-08-07] - docs: auditoría WG actualizada + escenarios por componente

- WIREGUARD-REVISION.md reescrito (2026-08-07): sin código, solo texto/puntos/
  palabras clave. Nuevo: incidentes key rotada (1zGW→Mojz→Qa1c) y NAT rotativo
  del cliente; fixes del panel; checklist de diagnóstico y verificación;
  escenarios A-J actualizados.
- AUDITORIA-COMPLETA.md: sección 4.5 WireGuard marcada ✅ CORREGIDO (9675799)
  con estado de cada hallazgo; §4.2-4.9 (PPP, RADIUS, MWAN, Firewall, Networking,
  System, Command) completadas con PALABRAS CLAVE + ESCENARIOS DE PRUEBA +
  PUNTOS A REVISAR por componente (sin código); §7 escenarios WG 26a/26b/26c
  (key rotada, NAT rotativo, panel); §8 P0 item 3 wireguard.rs → RESUELTO.
- GUIA-AUDITORIA.md: inventario WireGuard → ✅ CORREGIDO 08-07; mapa de docs
  WIREGUARD-REVISION.md actualizado.

## [2026-08-07] - fixes panel WireGuard + rotacion key wg0 Alpine

- RECUPERACION TUNEL: la private key de wg0 en Alpine habia sido rotada
  (pub 1zGW... → Mojz...) y el VPS seguia con el peer viejo → sin
  handshake 12h. FIX: peer del VPS actualizado a la pub nueva. Luego
  rotacion COMPLETA de la key de Alpine (nueva pub Qa1c...): cualquier
  equipo con la key vieja queda invalidado. wg0.conf VPS actualizado
  (backup .bak-rotacion).
- [P0] wireguard.rs create(): reemplazado `<(echo '{}')` (process
  substitution ROTO en busybox ash — creaba interfaces con private key
  FALLABA en Alpine) por `printf '%s' ... | wg set ... private-key
  /dev/stdin`.
- [P0] wireguard.rs peers_add(): mismo fix con preshared-key (stdin
  pipe via tokio), + validacion AllowedIPs: rechaza 0.0.0.0/0, ::/0,
  10.7.0.0/24, 10.7.0.0/16 (evita full-tunnel / captura de gestion,
  incidente wg1 2026-08-05).
- [P0] wireguard.rs delete(): protegido wg0 (rechaza eliminar la
  interfaz de gestion).
- [P0] wireguard.rs peers(): Path validado (solo alfanumerico, _, -)
  antes de usarlo en sh -c (RCE via Path).
- [P1] wireguard.rs list(): private_key ya NO se expone al frontend
  (String::new()); se sigue leyendo del disco para escribir el conf.
- [P1] wireguard.rs create(): Address validado — exige /32 (IPv4) o
  /128 (IPv6); rechaza /24 (la ruta captura la VPN de gestion).
- [P1] UI: defaults corregidos — wireguard-interfaces.html Address
  "10.0.0.1/24" → "10.7.0.15/32"; wireguard-peers.html AllowedIPs
  "10.7.0.0/24" → "10.7.0.15/32".

## [2026-08-05] - incidente wg1 (caida de red de gestion) — leccion documentada

- Usuario creo wg1 desde la UI con Address 10.7.0.12/24 + AllowedIPs
  0.0.0.0/0, ::/0 + peer del server RADIUS. Consecuencias:
  1) La /24 creo ruta 10.7.0.0/24 por wg1 capturando el trafico de la
     VPN de gestion → SSH/ping a 10.7.0.5 muertos (replies salian por
     wg1 hacia un peer sin ruta de retorno).
  2) /etc/wireguard/wg0.conf habia quedado con el peer del server
     (MssW, AllowedIPs 10.7.0.0/24) en lugar del peer del VPS → el
     tunel de gestion quedaba SIN AllowedIPs del VPS (handshake OK,
     datos descartados: allowed ips: (none)).
- Recuperacion (consola local): wg-quick down wg1 + ip link del wg1 +
  rc-update del wg-quick.wg1 + ip route flush 10.7.0.0/24 + default
  restore + wg set wg0 peer IIZT allowed-ips 10.7.0.1/32 + wg0.conf
  restaurado (peer VPS 10.7.0.1/32, chmod 600) + limpieza wg1.conf.
- Sistema verificado: Risp PID 5221 (80/8081), hotspot activo, 32
  sesiones PPP, accounting 1813 OK, wg0 solo peer VPS.
- LECCION: la UI de WireGuard debe VALIDAR (pendiente P0 de
  AUDITORIA-COMPLETA): rechazar AllowedIPs 0.0.0.0/0 y ::/0, exigir
  Address /32, y NUNCA tocar wg0.conf (la interfaz de gestion).

## [2026-08-04] - commit (AUDITORIA-COMPLETA.md: 17 modulos auditados)

- Nuevo `docs/AUDITORIA-COMPLETA.md`: auditoría completa del sistema Risp
  (hotspot fijado + 17 módulos restantes: networking, PPP/RADIUS,
  sistema/firewall/mwan/wireguard/command). Incluye inventario de
  componentes, mapa backend-frontend, configuración por componente,
  40 escenarios de prueba y pendientes priorizados P0/P1/P2.
- Hallazgos críticos NO aplicados (P0): API admin :8081 sin auth,
  shell injection en dns.rs, sh -c en wireguard.rs, whitelist traversal
  en command.rs, move firewall off-by-one, delete bridges/interfaces
  por substring. Pendientes listados en el documento.

## [2026-08-04] - commit (auditoria completa hotspot: 28 fixes)

### Auditoria 3 agentes (auth/sesion-qos/infra) — 28 hallazgos aplicados

ALTO:
- legacy/Risp-init.sh: regla autenticados `ip saddr @hotspot_auth` INVALIDA (set
  concatenado) — nft fallaba en silencio y la regla NUNCA aplicaba. Ahora
  `ip saddr . ether saddr @hotspot_auth`. + DROP FINAL eth3 (FAIL-CLOSED
  real si Risp no arranca). + masquerade eth0 (solo eth1 antes).
- Filtro UP huerfano en ifb_{iface}: disconnect y logout borraban el filtro
  src en `iface` pero apply_qos lo crea en `ifb_{iface}` — quedaba apuntando
  a una clase eliminada.
- apply_qos: HTB exige ceil >= rate — el ceil se clampaba a 100000 pero el
  rate NO; un plan >100M hacia fallar la clase, read_tc_bytes=0 y el interim
  expulsaba al cliente ACTIVO por idle. Clamp ambos.
- init_hotspot_nft parametrizado con cfg.iface/cfg.gw (antes todo hardcodeaba
  eth3/192.168.10.0/24 — cambiar la config rompia el firewall).
- Timeout RADIUS != reject: nuevo flag reachable — server caido muestra
  "Servidor RADIUS no disponible" y NO cuenta el intento en el anti-bruteforce
  (5 timeouts ya no bloquean a un cliente con clave correcta).

MEDIO:
- Octets Acct-Input/Output INVERTIDOS (RFC 2866): 42 ahora lleva tx (subida),
  43 rx (bajada) — antes los reportes de radacct salian cruzados.
- session_id con u32 (u16 colisionaba 1/65536 en el mismo segundo).
- find_password_for_username(user, mac): 2 cookies del mismo usuario con MACs
  distintas devolvian el password de la primera entrada.
- Cookie rsplit_once(':') — un username con ':' (RFC 2865) rompia el split.
- portal_logout verifica que la MAC de la cookie coincida con la ARP del peer
  (refuerzo CSRF: cookie de otro dispositivo no sirve).
- interim: saturating_sub (reloj atras no produce expulsiones masivas).
- interim: reauth RADIUS cada 5 ciclos (300s) en vez de cada 60s por sesion
  (el polling CoA ya detecta sesiones cerradas).
- interim: renovacion del bypass nft INDEPENDIENTE del trafico (sesion
  inactiva dentro del idle ya no pierde el elemento a las 24h).
- auto_reconnect: `ip neigh show dev <iface>` (antes TODA la tabla ARP — una
  MAC visible en eth0/eth1 disparaba redirect espurio) + to_lowercase.
- ARP cleanup con de-bounce: exige 2 observaciones FAILED/INCOMPLETE
  consecutivas (roaming/PSM/blip ya no expulsan).
- input chain :80 restringido a iface/lo/wg0 (antes WAN/ppp* veian el login
  del hotspot y podian brute-forcear RADIUS).
- find_session_ip: CoA con solo User-Name y 2+ sesiones del usuario -> NAK
  (antes mataba una arbitraria).
- portal_auth: username/password vacios rechazados sin roundtrip RADIUS y
  sin tocar el contador brute-force.
- FAILED_LOGINS poda >1024 IPs.

BAJO:
- User-Name >250 bytes rechazado antes de construir el paquete RADIUS.
- cookies_delete case-insensitive (UI minusculas borraba 0).
- tmp unico con pid en save_sessions/save_cookies (2 escrituras concurrentes
  ya no compiten por el mismo .tmp).
- escape alogin fallback: meta refresh normalizado (backslashes duplicados
  generaban HTML invalido) + escape_html del username.
- escHtml() escapa comillas simples en app.js (XSS en onclick del admin).
- parse_coa_attrs: comentario corregido (break es correcto — longitud invalida
  no permite saltar).
- Comentario burst tc corregido (era 1s, no 100ms).

## [2026-08-04] - commit (escenarios conexion + pendientes ronda 2)

### Revision de escenarios de conexion del cliente hotspot (IP x MAC x cookie)

- FIX (escenario C): handle_root y handle_hotspot_fallback verificaban
  "authed" SOLO por IP — una IP reasignada por DHCP a OTRO dispositivo
  heredaba la sesion (veia el status del usuario anterior, no navegaba
  y NO podia loguearse). Ahora has_active_session_for_peer() compara la
  MAC del peer con la de la sesion (misma regla que portal_root).
  get_mac_from_arp es pub para reutilizarlo desde main.rs.
- Escenarios verificados en codigo:
  A) 1a conexion (sin cookie): root -> no authed -> sin cookie -> login
     -> portal_auth (anti-bruteforce, ARP MAC, RADIUS 2 intentos) ->
     sesion + nft + tc + acct start + cookie set.
  B) Re-conexion con cookie (misma IP+MAC): auto_reconnect_from_cookie
     (cookie server-side + MAC en ARP) -> /hotspot/portal -> RADIUS
     re-auth con password server-side -> sesion nueva.
  C) IP misma, MAC diferente: YA NO hereda la sesion (fix arriba) ->
     login del nuevo dispositivo; la sesion de la IP es del que tiene
     la MAC correcta.
  D) IP diferente, MAC misma (DHCP renew, con cookie): auto-reconexion
     -> portal_root -> BUG-D cierra la sesion de la IP vieja (misma
     MAC) con accounting stop -> sesion nueva en la IP nueva.
  E) IP+MAC diferentes: sesion nueva normal.
  F) Re-login manual (misma IP+MAC, sin cookie): portal_auth hace
     Accounting-Stop de la sesion previa antes de crear la nueva.
  G) Cookie con MAC que no matchea ARP: no auto-reconecta -> login.
  H) Cookie expirada/borrada server-side: rechazada + set-cookie
     Max-Age=0 (limpia el browser).

### Pendientes de la auditoria aplicados (ronda 2)

- RADIUS AUTH CON REINTENTO: 1 paquete UDP perdido ya NO produce un
  reject falso — se reintenta 1 vez si hay timeout (un Access-Reject
  explicito se devuelve de inmediato).
- PERSISTENCIA ATOMICA: save_sessions_to_disk y save_cookies_to_disk
  escriben a .tmp + rename (un corte a mitad de fs::write dejaba el
  JSON corrupto y el boot no reconstruia sesiones).
- CoA LISTENER SIN BLOQUEO: el Disconnect-Request (nft/tc/acct — lento)
  se ejecuta en tokio::spawn y se responde ACK de inmediato (antes el
  recv loop se bloqueaba y los CoA en rafaga se perdian).
- LOGOUT LIMPIA LA COOKIE DEL BROWSER: portal_logout envia
  set-cookie hs_session=; Max-Age=0 (antes la cookie quedaba y el
  cliente se re-autenticaba solo al navegar).
- portal_status IGNORA ?username= del query: siempre muestra la sesion
  del PEER (/status?username=VICTIMA ya no muestra el estado ajeno).

## [2026-08-04] - commit (pending fixes: auth lockout, cookie segura, CSRF, secret, CoA auth)

### Pendientes de la auditoria hotspot (5 fixes)

- ANTI-BRUTE-FORCE del login: 5 intentos fallidos por IP en 60s ->
  bloqueo temporal ("Demasiados intentos"). NO es el rate-limit de
  ancho de banda (ese viene del VSA RADIUS Mikrotik-Rate-Limit o del
  fallback rate_limit del server — QoS); este limita los intentos de
  autenticacion por fuerza bruta via portal.
- COOKIE SEGURA: hs_session ya NO lleva el password (antes
  base64(user:pass:mac) viajaba en claro por HTTP — sniffer obtenia el
  password RADIUS). Ahora base64(user:mac); el password se busca
  server-side en hotspot-cookies.json al re-autenticar (portal_root,
  auto_reconnect_from_cookie).
- LOGOUT CSRF: portal_logout exige cookie hs_session valida del peer
  (un <img> cross-site no envia la cookie SameSite=Lax -> bloqueado).
- get_server ya NO expone radius_secret (devuelve "***"); post_server
  conserva el actual si llega "***" o vacio (la UI no rompe el secret).
- CoA listener autentica el paquete: Request Authenticator MD5
  (RFC 5176 §3.1) — antes bastaba el origen IP 10.7.0.0/16 (cualquier
  peer WG podia mandar Disconnect y expulsar a todos).

## [2026-08-04] - commit (hotspot audit fixes batch)

### Auditoria hotspot: fixes de conexion/desconexion (13 fixes)

- CRIT: DNAT remoto (ppp.rs) restringido a iifname { wg0, eth1 } —
  antes `iifname != "lo"` mandaba TODO el HTTPS forward de PPPoE/LAN
  al panel del AP y dejaba el 8082 abierto a hotspot no-auth.
- CRIT: ARP cleanup en task DEDICADO (main.rs) — la llamada estaba
  tras el loop infinito del watchdog MWAN (codigo muerto, nunca corria).
- CRIT: apply_qos sin rates -> clase contador 100Mbit (antes early-return
  -> read_tc_bytes=0 -> expulsaba por idle a clientes ACTIVOS).
- CRIT: polling CoA: respuesta NO-array = ciclo cancelado (antes
  expulsaba a TODOS) + periodo de gracia 90s para sesiones nuevas.
- ALTO: login sin MAC (ARP sin resolver) -> reintentos + rechazo claro
  (antes creaba sesion sin bypass = cliente atrapado en portal).
- ALTO: re-login misma IP -> Accounting-Stop de la sesion previa.
- ALTO: portal_root verifica MAC del peer (IP reasignada no hereda sesion).
- ALTO: disconnect NO-idle borra cookie server-side (admin reset efectivo).
- ALTO: interim refresca cookie server-side si sesion activa >6 dias.
- ALTO: IP bindings blocked -> insert (antes add tras auth accept = inerte).
- ALTO: established/related restringida a daddr != 192.168.10.0/24
  (port-isolation eth3->eth3 intacto + sin spoof-injection admin↔AP).
- MEDIO: session_id con sufijo aleatorio (colision 1s).
- ALTO: legacy/Risp-init.sh fail-closed (set con MAC, redirect :80, drop final).

## [2026-08-04] - commit (hotspot accounting 1813 fix)

### BUG CRITICO: accounting RADIUS iba al 1812 (auth) — clientes sin internet

- send_accounting usaba split_host_port(server, 1813) pero el config
  radius trae "161.97.67.63:1812" (puerto AUTH) -> Start/Stop/Interim
  salian al 1812, FreeRADIUS los descartaba y radacct NUNCA registraba
  la sesion.
- Consecuencia: el polling CoA veia "RADIUS activas: 0" y expulsaba a
  TODOS los clientes cada 30s (log: "MAX ... YA NO activa en RADIUS —
  cerrando") -> nadie tenia internet (store={}, set vacio, JSON vacio
  a las 15:20).
- FIX: accounting SIEMPRE al puerto 1813 (RFC 2866); del config solo
  se toma la IP. El AUTH sigue en el puerto del config (1812).

## [2026-08-04] - commit (wireguard create/delete + peer full)

### WireGuard: crear interfaces (wg1/wg2) + peers con preshared/keepalive

- POST /api/wireguard/interfaces NUEVO (antes 404): crea la interfaz
  en vivo (ip link add + wg set + ip addr multi (ipv4,ipv6) + mtu + up),
  wg genkey si private_key vacia, persiste /etc/wireguard/<name>.conf
  y crea restore al boot: /etc/init.d/wg-quick.<name> (symlink OpenRC)
  + rc-update add — se recupera igual que wg0 al reiniciar.
- DELETE /api/wireguard/interfaces: ip link del + rm conf + rm
  /etc/Risp/wg-peers-<name>.json + rc-update del + rm init.d.
- PEERS: + PresharedKey y PersistentKeepalive (form + handler).
  Persistencia por interfaz en /etc/Risp/wg-peers-<name>.json (todos
  los campos; wg dump no expone preshared/keepalive) -> se regenera el
  .conf con los bloques [Peer] para que wg-quick levante todo al boot.
- UI peers: selector de Interfaz (wg0/wg1/...) + campos Preshared Key
  y Keepalive.
- OJO colision IP: no crear wg1 con 10.7.0.5/24 (ya usada por wg0)
  — ip addr add falla "File exists".

## [2026-08-04] - commit (ip-remote disable + ppp admin block)

### Acceso Remoto: boton Desactivar + 8081 protegido para PPPoE

- /ip/remote: boton "⛔ Desactivar" — POST /api/ip/remote con ip vacio
  borra las reglas nft (8082 y 443, comment Risp-remote*) y el archivo
  /tmp/Risp-remote.txt. Cleanup extraido a cleanup_remote_rules().
- main.rs init_hotspot_nft: nueva regla prerouting
  `iifname ppp* tcp dport 8081 drop` — el admin SPA (8081) queda
  bloqueado para clientes PPPoE igual que para hotspot eth3
  (el input chain ya lo cubria; esto corta antes del DNAT/routing).
- Portal login NO se afecta: el portal usa redirect del 80 para
  clientes eth3 saliendo; el DNAT remoto usa 8082/443 dirigidos al
  servidor (443 estaba libre, no es del portal ni del admin).

## [2026-08-04] - commit (ip-remote)

### Acceso Remoto: /ppp/remote -> /ip/remote (Hotspot + PPPoE)

- Frontend: pagina movida de PPP a IP (subnav PPP sin "Remoto";
  subnav IP + "Remote" en /ip/remote). Renombrado
  static/pages/ppp-remote.html -> static/pages/ip-remote.html.
- Se ELIMINO la seccion "Clientes PPP activos" (fetch /api/ppp/active
  y botones "Usar") — la pagina ahora es generica: IP Hotspot o PPPoE.
- API renombrada: /api/ppp/remote -> /api/ip/remote (get/post);
  handlers siguen en ppp.rs (utilidad DNAT generica).
- BACKEND: el DNAT ya NO filtra por `iif eth1` — ahora aplica por
  cualquier interfaz (wg0 VPN, eth1 internet, eth3 hotspot):
  `iifname != "lo" tcp dport 8082 dnat ip to <ip>:80 comment Risp-remote`.
  Acceso: http://10.7.0.5:8082 (VPN) o http://IP_PUBLICA:8082 (WAN).
- FIX forward (main.rs init_hotspot_nft): el aislamiento
  `iif eth3 ip daddr { 10.7.0.0/24, ... } drop` mataba el SYN-ACK del AP
  hacia 10.7.0.1 (respuesta al DNAT remoto) — handshake nunca completaba.
  Nueva regla ANTES de los drops: `iif eth3 ct state established,related
  accept`. Paquetes NUEVOS siguen aislados; respuestas pasan.
- HTTPS: el panel del AP (Ubiquiti) responde 302 a https://<host>/ →
  remote_set ahora tambien DNAT 443 -> <ip>:443 (comment Risp-remote-https,
  cleanup cubierto por prefijo Risp-remote). Flujo completo:
  http://10.7.0.5:8082 -> 302 -> https://10.7.0.5/ -> 200 panel AP.
- VERIFICADO: AP 192.168.10.174 responde :80 (302) y :443 (200, title
  "Ubiquiti"); DNAT probado en vivo -> https://10.7.0.5/ carga el panel.

## [2026-08-04] - commit 5674f8a

### CoA configurable en UI + modo Polling HTTP + docs

- Frontend /hotspot/server: toggle "CoA / Desconexión remota"
  (Activado/Desactivado) + selector Modo CoA:
  - WireGuard (UDP 3799 — Disconnect entrante)
  - Polling HTTP (RADIUS API — sin UDP entrante)
  + URL Polling + IP WireGuard detectada mostrada
  (ej "Disconnect debe llegar a: 10.7.0.5:3799").
- Backend: get_server() incluye wg_ip (runtime, no se guarda);
  HotspotServer + coa_enabled/coa_mode/coa_poll_url (serde default);
  listener UDP condicional (solo modo udp); spawn_coa_polling() nuevo.
- MODO POLL (opcion C): cada 30s GET al endpoint RADIUS (sessions.php)
  que devuelve las sesiones activas (acctstoptime IS NULL, NAS 192.168.10.1).
  Las sesiones locales ausentes -> session_disconnect_internal(cause 2).
- ENDPOINT: /var/www/html/zpot-coa/sessions.php en 161.97.67.63
  (PHP + MySQL radius, secret por query param). Ver docs/coa.md.
- VERIFICADO en vivo: polling expulsó las 5 sesiones fantasma
  (RADIUS las cerró con Lost-Carrier masivo ~01:19-01:20);
  store=0, active=[], nft=0. API wg_ip=10.7.0.5.
- Docs: docs/coa.md (código PHP, instalación, configuración).

## [2026-08-04] - commit 7d644d2

### Hotspot ARP cleanup: expulsar sesion COMPLETA al irse del WiFi

- ANTES: al detectar ARP FAILED/INCOMPLETE solo borraba el elemento
  nft — la sesion quedaba en el store hasta que el interim la
  expulsara por idle (hasta 1h con idle alto tipo 7dCorridos=3600).
- AHORA: recoge las IPs FAILED/INCOMPLETE y llama
  session_disconnect_internal(cause 2 Lost-Carrier) — limpia store +
  nft + tc + manda accounting Stop. Expulsion en ~30s al irse del
  WiFi (en vez de 1h por idle).
- session_disconnect_internal ahora pub (usada por ARP cleanup).
- Validado: .245 FAILED sin sesion = no-op correcto; la funcion ya
  fue probada con el CoA/Disconnect de G4RP (limpió store+nft+tc).
- RELACION CoA: el ARP fix cubre "cliente se fue del WiFi". El CoA
  sigue cubriendo "cliente conectado pero RADIUS cierra la sesion"
  (admin/saldo). Ambos conviven; CoA ya desplegado en UDP 3799.

## [2026-08-04] - commit d76750a

### Hotspot: CoA/Disconnect-Request listener (RFC 5176) UDP 3799

- CASO G4RP: RADIUS cerro la sesion con Lost-Carrier (01:20) pero Risp
  NO se entero — el reauth usa Access-Request (auth), no el accounting.
  Risp seguia enviando interims a una sesion ya cerrada y el cliente
  navegaba SIN que RADIUS cuente saldo (~6h).
- Fix: spawn_coa_listener() — escucha Disconnect-Request (40) y
  CoA-Request (43) en UDP 3799.
  - Valida origen: IP del server RADIUS configurado o VPN 10.7.0.0/24
  - parse_coa_attrs: User-Name(1), Framed-IP(8), Calling-Station(31),
    Acct-Session-Id(44), Acct-Terminate-Cause(49)
  - find_session_ip: busca por sid > ip > mac > username
  - Disconnect: session_disconnect_internal (nft+tc+Stop+store),
    responde Disconnect-ACK(41)/NAK(42) con Response Authenticator MD5
    (RFC 5176 §3.2)
  - CoA: re-aplica QoS si trae VSA rate-limit, ACK(44)/NAK(45)
- PRUEBA REAL end-to-end: Disconnect-Request manual (python) desde
  wg 10.7.0.1 -> 10.7.0.5:3799 con user=G4RP ip=192.168.10.195.
  Respuesta Disconnect-ACK auth_valid=True "Session terminated".
  Verificado: store, set nft, clase tc y API active SIN G4RP.
- PENDIENTE infraestructura: el server RADIUS (161.97.67.63) no tiene
  peer wg para 10.7.0.5 (Alpine) — para que FreeRADIUS/daloradius
  mande Disconnect automatico hay que agregar el peer wg o NAT.

## [2026-08-04] - commit 186773e

### Hotspot flujo completo: fixes auditoria

- FIX-1 (puerto RADIUS): radius_auth y send_accounting ignoraban el
  puerto del config (SIEMPRE 1812/1813). Nuevo split_host_port() —
  respeta ip:puerto (default 1812 auth / 1813 acct).
- FIX-2 (NAS-IP): radius_auth tenia NAS-IP hardcoded 192.168.10.1
  mientras send_accounting leia cfg.gw — RADIUS veia 2 NAS-IP si gw
  cambiaba. Ahora ambos leen cfg.gw.
- FIX-3 (Gigawords): Acct-Input/Output-Octets 32-bit truncaban a 4GB.
  Ahora si rx/tx > 4GB se envian Acct-Input/Output-Gigawords (52/53)
  con la parte alta del contador (RFC 2869).
- FIX-4 (RADIUS spoofing): radius_auth aceptaba CUALQUIER datagrama
  como Access-Accept. Ahora verifica origen == servidor configurado
  (recv_from) + valida Response Authenticator MD5(Code+ID+Len+
  ReqAuth+attrs+secret). Verificado: Access-Reject legible en vivo.
- FIX-5 (ARP): get_mac_from_arp fallback hardcodeaba "eth3" — ahora
  usa cfg.iface.
- FIX-6 (rate_limit fallback): nuevo campo HotspotServer.rate_limit
  ("up/down ceil_up/ceil_down"). resolve_qos(): VSA de RADIUS si
  viene, sino fallback del config. Aplicado en portal_auth + cookie
  auto-login. UI /hotspot/server con campo "Rate Limit fallback".
  JSON /etc/Risp/hotspot-server.json regrabado con 1M/2M 2M/3M.
- Dead code: spawn_interim_task (~100 lineas) eliminado (reemplazada
  por spawn_interim_global).
- Dedup: handle_root y handle_hotspot_fallback compartian ~85 lineas
  de cookie/ARP/redirect — extraida auto_reconnect_from_cookie().
- Verificado: build 53.82s, auth RADIUS reject OK (authenticator
  validado), browser /hotspot/server 7 campos, 0 errores JS.

## [2026-08-04] - commit bc38153

### Hotspot portal login: auditoria -> fixes

- BUG-1 (visual, CONFIRMADO en vivo): login.html pintaba "🛜 Inicia
  sesión" en ROJO siempre. render_login reemplazaba $(if error) y
  $(endif) por separado dejando "alert" en class="info alert" sin
  error (CSS .alert fondo #ffe0e0). Fix: reemplazar el bloque
  completo $(if error)alert$(endif) primero ("" sin error, "alert"
  con error).
- BUG-2 (XSS): $(error) se inyectaba sin escapar (Reply-Message de
  RADIUS o ?error=). Fix: fn escape_html() en hotspot.rs + aplicar
  a $(error). Verificado: ?error=<script> -> &lt;script&gt;.
- BUG-3 (cookie): hs_session sin HttpOnly (base64 user:pass:MAC
  legible por JS). Fix: HttpOnly en Set-Cookie (login + 4 clears).
  Secure NO aplica (portal es HTTP).
- status.html y logout.html: css relativo "css/style.css" no
  resolvia desde /status. Fix: href absoluto
  /hotspot/portal/static/css/style.css.
- Archivos muertos eliminados: rlogin.html (template MikroTik no
  servido, $(link-redirect) sin handler) y md5.js (sin refs).
- Verificado en vivo: login sin error class="info ", con error
  class="info alert" escapado, POST auth invalido muestra
  "Usuario no encontrado" (Reply-Message RADIUS), status 302 a
  login sin sesion. Build 52.11s.

## [2026-08-04] - commit 3db3dcc

### Hotspot: fusionar profile en server — UN solo config

- HsProfile ELIMINADO. idle_timeout + shared_users ahora viven en
  HotspotServer (/etc/Risp/hotspot-server.json).
- Backend: get_active_profile(), get_profiles/post_profile/
  delete_profile, HS_PROFILES, HS_PROFILES_PATH eliminados.
  Los 4 usos (portal_auth + cookie auto-login) ahora leen
  cfg.idle_timeout / cfg.shared_users directo.
- Rutas /api/hotspot/profiles y /delete ELIMINADAS de main.rs.
- UI: /hotspot/server ahora tiene Idle Timeout + Shared Users
  (sin selector Profile). Pagina /hotspot/profiles BORRADA
  (hotspot-server-profiles.html) y subnav Hotspot sin item.
- HotspotServer final: iface, gw, html_dir, idle_timeout,
  shared_users, radius, radius_secret.
- JSON /etc/Risp/hotspot-server.json regrabado con los nuevos
  campos; hotspot-profiles.json eliminado (huérfano).
- Verificado: API 6 campos, browser form 6 labels, subnav sin
  Profiles, 0 errores JS, build 50.40s.

## [2026-08-04] - commit 13da916

### Hotspot: limpiar cosmeticos server+perfil; selector Profile

- HotspotServer ahora SOLO tiene lo que el backend lee:
  iface, gw (NAS-IP), html_dir, radius, radius_secret, profile.
  Eliminados (0 usos backend): name, pool, pool_range, dns_server,
  domain, login_by, use_radius.
- HsProfile ahora SOLO: name, idle_timeout, shared_users.
  Eliminados: rate_limit (parse_rate_limit_str era dead code, sin
  callers) y cookie_timeout (cookie siempre 604800 hardcoded).
- UI /hotspot/server: form reducido a Interface/Gateway/HTML dir/
  RADIUS server + NUEVO selector Profile (poblado desde
  /api/hotspot/profiles, selecciona cfg.profile).
  ANTES: el save() NO enviaba profile → post_server fallaba
  "missing field profile" (bug latente).
- UI /hotspot/profiles: sin Login By, sin Rate Limit, sin Cookie.
- El pool DHCP REAL sigue siendo /etc/dnsmasq.conf (Pools),
  pool/pool_range del server nunca se leyeron.
- JSON /etc/Risp/hotspot-server.json y hotspot-profiles.json
  regrabados via API (limpios).
- Verificado: API + browser (form con selector default, tabla 3
  cols, modal 3 campos); 0 errores JS; build 1m00s.

## [2026-08-04] - commit 1c9b306

### Hotspot: eliminar opcion Login By del perfil (ya es RADIUS)

- El hotspot SIEMPRE autentica via RADIUS (portal_auth llama radius_auth()
  incondicional, gate solo `rad_srv.is_empty()`). Local auth NO existe.
- El campo `login_by` de HsProfile era COSMETICO: el backend nunca lo
  leia; solo pintaba el checkbox en la UI (hotspot-server-profiles.html).
- Fix: se elimina `login_by` de HsProfile (src/handlers/hotspot.rs) y el
  bloque Login By del form + columna de la tabla en la UI.
- Datos: /etc/Risp/hotspot-profiles.json regrabado via API sin login_by
  (serde ya ignoraba el campo extra al deserializar).
- Quedan en el perfil SOLO: name, idle_timeout, shared_users, rate_limit,
  cookie_timeout.
- Verificado: API + tabla + modal sin Login By; 0 errores JS; build 1m04s.

## [2026-08-02] - commit 420a77d

### IP Bindings hotspot: whitelist IP+MAC (fix)

- apply_ib_rules() solo usaba `ip saddr` en la regla nft — la MAC se
  guardaba en el JSON y la pedía la UI pero se IGNORABA en nft.
- Fix: si la entrada tiene mac, la regla exige `ip saddr` + `ether saddr`
  (whitelist IP+MAC) — otra maquina que tome la misma IP por DHCP ya no
  hereda el bypass. Sin MAC → regla por IP sola (compat).
- Verificado: POST /api/hotspot/ip-bindings con
  {ip:192.168.10.120, mac:78:8c:b5:58:60:8e, type:bypassed} → nft
  `iif eth3 ip saddr 192.168.10.120 ether saddr 78:8c:b5:58:60:8e accept
  comment "Risp-ib" # handle 36`.
- dnsmasq: agregado `dhcp-option=eth3,138,161.97.67.63` (option 138
  CAPWAP — formato Omada segun FAQ TP-Link 1360) para que los EAPs
  Omada encuentren el controlador remoto; el option 43 UniFi se
  mantiene intacto (01:04:a1:61:43:3f).

## [2026-08-02] - commit f31d459

### /ppp/secrets auto-registro por sync syslog+kernel (sin ip-up)

- Nuevo task periódico (60s, primer tick inmediato): lee /var/log/messages
  ("user X logged in intf pppN ... remote <IP>") + kernel (ip -json addr
  type ppp) y llama auto_register_from_connection por sesión activa.
- Idempotente: no duplica ni sobreescribe IPs fijas (.2-.37 manuales).
- Refactor: parse_syslog_users() y fetch_ppp_links() extraídos y
  reutilizados por active_list (misma fuente, mismo comportamiento).
- spawn_ppp_sync_task() llamado desde main.rs al arranque.
- Verificado: borrados nato@Hu + Rosalba@Hu → re-agregados por el sync en
  ≤60s con su IP del kernel; 33/33 restaurado; WG-OK.

## [2026-08-02] - commits 4bd0c5e, d533801

### Uptime real de sesiones PPP en /api/ppp/active

- `uptime` calculado desde el starttime del proceso pppd
  (/proc/PID/stat campo 22, CLK_TCK=100) — sin depender del syslog.
- Correlación pppN→pppd por MAC (/var/run/ppp-mac-<iface> →
  `remotenumber <MAC>` en cmdline), porque la IP del cmdline del pppd
  es la provisional del pool (-R 192.168.20.100), no la final del RADIUS.
- Patrón pgrep con corchete en el último dígito (evita auto-match).
- UI PPP>Active ya tenía la columna Uptime (mostraba "-"); ahora el
  backend la llena. Verificado en vivo: 33/33 sesiones con uptime.

## [2026-08-02] - commits c918356, 1f4c290, 3388074, be5a495, ebc76b2, 1de1e97

### QoS — velocidades del RADIUS ahora se respetan (hotspot + PPP)

**Hotspot (12 clientes)**: bug de clasificación tc — `tc filter replace` sin
handle sobre hash u32 divisor 1 colapsaba a UN solo filtro (solo el último auth
quedaba limitado en bajada; los demás caían en clase default 100Mbit). Fix:
del+add con **prio único por cliente** (`100 + last_octet`) en apply_qos y en
los dels de logout/disconnect. Verificado: 3 filtros DOWN conviviendo (prios
152/340/341). Intentos descartados: replace (colapsa), tabla hash divisor 256
(el add crea su propia tabla divisor 1 e ignora la de control).

**PPP (33 clientes)**: el RADIUS externo SÍ emite Mikrotik-Rate-Limit
("1M/4M 2M/5M") pero radattr.so la OMITÍA porque el dictionary de radiusclient
en Alpine no tenía Mikrotik. Fix:
1. `/etc/radiusclient/dictionary`: `VENDOR Mikrotik 14988 Mikrotik` +
   `ATTRIBUTE Mikrotik-Rate-Limit 8 string Mikrotik` (formato radiusclient-ng,
   **5º campo = vendor**; NO BEGIN-VENDOR que colisiona con Framed-IP=8).
2. `qos_radius_apply` (ppp.rs): parsea por nombre `Mikrotik-Rate-Limit <valor>`
   (radattr escribe por nombre, no "26:hex") + fallback "26:".
Verificado end-to-end: 33/33 clientes reconectados con clase HTB rate=ceil_down
(5M) + filtro prio por IP.

Pendientes documentados en docs/pppoe.md: ppp-mac vacío ($6 ip-up), disconnect_user
pierde con rotación de /var/log/messages.

## [2026-08-02] - commits a440622, d03ba77, 7af2c5f

### Toggle Servidor PPPoE (frontend) + persistencia IPs + fixes

1. **PPP → Server** (nueva página `static/pages/ppp-server.html`): switch
   ON/OFF del pppoe-server con estado real (polling 5s). Endpoints:
   `/api/ppp/server/status|start|stop`. Solo el servicio (no VLANs ni IPs).
2. **Arranque al boot**: pegado a Risp en `/etc/local.d/Risp-red.start`
   (pppoe-server arranca ACTIVADO junto con Risp). Fix colateral: `pidof Risp`
   fallaba (comm truncado) → `pgrep -f '[t]arget/release/Risp'`.
3. **Persistencia de /ip/addresses**: add/delete de IP ahora sincroniza
   `/etc/network/interfaces` (bloques `iface X inet static`; runtime-only si no
   hay bloque). eth2 cambiado manualmente a 192.168.30.1/24 (runtime + file).
4. **Fix botón 🗑** (IP Addresses): el código legacy de app-v4.js llamaba
   `/api/ip-addresses/.../delete` (ruta inexistente → 404). Corregido a
   `/api/ip-addresses/:iface/:addr` (la página real ip-addresses.html ya usaba
   la ruta correcta).
5. **Lección BusyBox**: `pgrep -x pppoe-server` no matchea (argv[0] completo).
   Usar `pgrep/pkill -f '[p]ppoe-server -I'`.

## [2026-08-02] - examen exhaustivo hotspot (documentado, sin fixes)

Auditoría completa del sistema hotspot (autenticación, flujo, panel) y
actualización de docs/hotspot.md: correcciones (Idle-Timeout attr 28 NO se
parsea → idle siempre del perfil; "first sleep"; cookie no borrada en
disconnect; dnsmasq real = /etc/dnsmasq.conf; eth2=.30.1; accel-ppp y
pools.json eliminados) + nueva sección "Reconexión y hallazgos":
cookies server-side en memoria (auto-login roto tras reinicio Risp),
sesiones no reconstruidas al boot, walled-garden/ip-bindings no re-aplicados
al boot (regla nft desaparece), shared_users no validado, WG delete deja
reglas huérfanas. pendientes de fix (ver docs/hotspot.md).

## [2026-08-02] - commit 49e9fc6 — fixes reconexión hotspot

1. **Cookies a disco**: `/etc/Risp/hotspot-cookies.json` (save en cada
   mutación + load al boot). Auto-login sobrevive reinicios.
2. **Walled-garden/IP-bindings re-aplicados al boot** (init_hotspot_nft) +
   `cleanup_nft_by_comment` (reglas con comment Risp-wg/Risp-ib; borra
   huérfanas al delete). Verificado: regla Wikipedia presente tras reinicio.
3. **Idle-Timeout attr 28 parseado** (antes se ignoraba; siempre perfil local).
4. **shared_users validado** en portal_auth y re-auth por cookie
   ("Session limit reached").
Pendientes: reconstrucción de sesiones al boot (diseño), portal_status sin
username, get_mac_from_arp con neigh FAILED.

## [2026-08-02] - commits d9a7b89, 6cc1a4f — pendientes hotspot resueltos

1. **Sesiones a disco + reconstrucción al boot**: `/etc/Risp/hotspot-sessions.json`
   (save en cada mutación) + `restore_sessions_from_disk()`/`restore_and_spawn_interims()`
   → reconstruye sesiones, re-agrega bypass nft y respawnea interim tasks
   (mismo session_id → accounting continuo). FIX clave: init_hotspot_nft borra
   la tabla al boot → el restore NO valida contra el set (vacío), re-agrega
   todo. Verificado: 6 sesiones reconstruidas tras restart, active poblado,
   interim respawneado, WG intacto.
2. **portal_status por IP del peer** (ConnectInfo) — antes mostraba la 1ª
   sesión del store.
3. **get_mac_from_arp robusto**: fallback tabla ARP eth3 + reintento 400ms;
   guard en add_bypass_nft si MAC vacía.
Todos los hallazgos del examen de reconexión resueltos (ver docs/hotspot.md).

## [2026-08-02] - commit e0bbb92 + verificación reinicio PPP

1. **docs/panel-pages-map.md**: mapa completo panel → handler → archivo de
   configuración (46 subpáginas, 11 docks + portal :80).
2. **Verificación reinicio PPPoE** (toggle real): stop → 0 sesiones; start →
   reconexión automática 14/33 (~2 min) → 33/33 (~4-5 min) con QoS completo
   (clase HTB rate 5M + filtro por IP + radattr con VSA Mikrotik).

## [2026-08-02] - commit 424483e — QoS PPP rate/ceil transparente

VSA Mikrotik "1M/4M 2M/5M" antes se aplicaba rate==ceil (5M/2M). Ahora la
clase HTB usa rate (garantizado) y ceil (máximo) del VSA: DOWN 4M/5M, UP
1M/2M. apply_qos_ppp recibe los ceils; verificado en vivo (reconexión real).

## [2026-08-02] - commits 2911ba9, 199e236 — auto-registro PPP secrets

1. **/ppp/secrets auto-registro**: ip-up → qos_radius_apply agrega cliente
   nuevo (username de la conexión + IP del RADIUS + profile ClientesPPP,
   password vacío por MSCHAPv2) y regenera chap-secrets. Si existe, solo
   completa IP vacía. UI: columna Password eliminada (no disponible).
2. **/api/ppp/qos/cleanup** creado (ip-down lo llamaba → 404): limpia tc al
   desconectar.
Verificado: cliente ficticio agregado (34→33 al limpiar), chap-secrets OK.
Nota: commit 2911ba9 quedó roto (zlog! inexistente en ppp.rs) → corregido en
199e236 (eprintln!).

## [2026-08-01] - commits da47ae1

### Documentación
- **`docs/GUIA-SISTEMA.md` (nuevo)**: guía completa de entrada al sistema — paquetes
  necesarios (Alpine), configs `/etc/Risp/*.json`, estructura frontend/backend,
  topología de red, 10 docks del admin con sus páginas, y la lógica del hotspot por
  8 escenarios (primera conexión sin cookie, cookie re-auth, sesión activa, saldo
  agotado, idle timeout, logout, desconexión física, admin disconnect) indicando el
  archivo fuente de cada uno.
- **README.md**: corregido a datos reales — 2 puertos (:80 portal, :8081 admin),
  10 docks (no 11; Routing/MWAN vive en Interfaces), 45 páginas SPA + 16 handlers,
  app-v4.js, enlace a GUIA-SISTEMA.md.
- **STRUCTURE.md**: corregido — 10 docks reales, 45 páginas, app-v4.js como SPA
  activa, bloque `scripts/` reducido a lo que existe (ppp-zombie-watchdog.sh),
  docs/ con GUIA-SISTEMA.md.

## [2026-08-01] - commits 3171c4e, 49827a7

### Corregido
- **QoS rate/ceil: parse VSA corregido**. RADIUS entrega `rate_up/rate_down ceil_up/ceil_down`
  (ej `1M/4M 2M/5M`) → primer par = rate (garantía), segundo par = ceil (máximo),
  orden SUBIDA/BAJADA. Antes se interpretaba cruzado (`up_rate/up_ceil down_rate/down_ceil`)
  y un plan `1M/4M 2M/5M` se aplicaba como UP 1M→4M, DOWN 2M→5M en vez de
  UP 1M→2M, DOWN 4M→5M.
- **Fallback formato simple** sin `/` (`1M 2M` = UP/DOWN, ceil=rate) para no romper ese caso.
- **Documentacion actualizada** (docs/radius.md, docs/backend.md, docs/hotspot.md, MEMENTO.md)
  al formato real rate/ceil.
- Tokens extra del formato MikroTik completo (burst, priority, rx-min/tx-min) se ignoran.

### Verificado en vivo
- `512K/1M 1M/2M` → up=512K/ceil=1M, down=1M/ceil=2M ✓
- `1M/5M 2M/7M` (MAX) → up=1M/ceil=2M, down=5M/ceil=7M ✓
- Clases tc HTB: rate garantía, ceil máximo por usuario (eth3 bajada, ifb_eth3 subida).

## [2026-07-21] - commit 6ab2069

### Corregido
- **Warnings de compilacion eliminados (13→0)**: imports muertos (HashMap, Deserialize), structs no usados (PeerRequest,
  RemoveAddress, PoolRequest, RouteRequest), campos no usados (VlanCreate.title, Forwarder.port), funciones muertas (ip_addresses::remove,
  wireguard::add/delete), variables sin prefixar con `_`.
- **Build desde cero verificado**: `cargo clean && cargo build --release` en Alpine produce 0 errores, 0 warnings.
- **.gitignore actualizado**: excluye /target, node_modules/, frontend/, /src-tauri/target, *.log, *.new, .hermes/.
- **Estructura src/handlers/ completa**: 13 handlers registrados en mod.rs, ninguno huerfano.
- **53 pages HTML en disco = 53 pages en JS**: sincronizados, sin huerfanos ni faltantes.

### Añadido
- `STRUCTURE.md` -- arbol completo del proyecto con descripcion de cada archivo, 11 docks, lista de rutas API.
- `CHANGELOG.md` -- este archivo.

### Eliminado
- `.github/workflows/deploy.yml` (referenciaba backend-alpine/ inexistente).
- `src-tauri/` completo (UI nativa Tauri pospuesta).
- `backend-alpine/` completo (version Go obsoleta).
- `scripts/` completo.
- `.hermes/plans/` completo.
- Pages huerfanos: ip-adblock.html, ip-dhcp-client.html, ip-dhcp-server.html, ip-vlans.html.
- Archivos sueltos huerfanos: `dist/`, `_pages_backup/`, `app.js`, `app-v2.js`, `style.css`, `interfaces-vlans.js`.

### Notas
- `base.html` requiere **DOS** CSS en orden: `variables.css` primero, `main.css` segundo.
- `app-v3.js` carga pages via `fetch('/static/pages/' + name + '.html')` -- 53 pages servidos desde disco.
- Backend usa puerto 8080, no requiere sudo para rutas de solo lectura.

---

## [2026-07-19] - commit 3963684

### Corregido
- **CSS faltante**: se agregó `<link rel="stylesheet" href="/static/styles/variables.css">` en base.html.
- **Variables CSS**: ahora `--clr-bg`, `--font-family`, `--nav-bg` etc. se cargan correctamente.

### Añadido
- `ip-dhcp-leases.html` -- page faltante que JS esperaba.

### Eliminado
- Misma limpieza que 2026-07-21 (commit anterior).

---

## [2026-07-10] - Migracion Zig → Rust

### Cambio mayor
- Proyecto migrado de Zig a Rust (axum 0.7 + tokio).
- Repositorio Zig movido a `/root/__obsoleto_Risp_zig/`.
- Backend Go `mwan-agent` obsoleto, reemplazado por handler Rust en puerto 8080.

## [2026-08-02] - commits fd03947, 6498a29

### /ppp/secrets — ID unico por cliente + accion Eliminar

- Campo `id` en PppSecret; asignacion por el MENOR entero libre
  (next_free_id); al eliminar una fila el id queda hueco y el proximo
  cliente sin registro (sync/auto-registro) lo reutiliza.
- Migracion automatica: clientes sin id reciben 1..n en orden al cargar.
- Endpoint POST /api/ppp/secrets/delete (elimina del JSON + regenera
  chap-secrets). UI: columna ID (primera, ordenada 1..n) + boton Eliminar.
- Verificado: delete 2412@Renau@Huayal (id=3) -> hueco -> sync lo
  re-agrego con id=3 en <=60s; tabla 33 filas 1..33 ordenada.

## [2026-08-02] - commits 14df6a6, e20ad7b

### Fix rotacion syslog + drag-drop reordenar PPP>Secrets

- parse_syslog_users ahora lee /var/log/messages.0 (rotado) + messages y
  correlaciona por IP (remote <IP>) ademas de por intf. El sync vuelve a
  ver 33/33 sesiones aunque el syslog haya rotado (antes solo 8).
- Caso real: RamonHu eliminado del secrets (su linea habia rotado) no
  reaparecia; con el fix el sync lo re-registro con su id 23 (hueco).
- Drag-drop en PPP>Secrets (estilo nftables): handle por fila, endpoint
  POST /api/ppp/secrets/order persiste el orden (no toca ids). UI ordena
  por id hasta el primer arrastre (ordenManual=true despues).
- Verificado en browser: JuanCa@Hu arrastrado 0->2, persistido y restaurado.

## [2026-08-02] - commit 5be8c8c

### /hotspot/active live (polling 5s)

- La pagina cargaba UNA vez + boton Refresh manual; el uptime se congelaba.
- Ahora setInterval(cargarHotspotActive, 5000) igual que PPP>Secrets;
  la tabla ya no parpadea "Cargando..." (no se borra al recargar).
- Verificado en browser: recarga automatica cada 5s y uptime 3h59m -> 4h0m.

## [2026-08-02] - commit 0e6dac7

### Cache-Control no-cache en estaticos del admin

- Los archivos de /static se servian sin Cache-Control (solo Last-Modified);
  el browser cacheaba paginas/JS y tras un deploy seguia con la version vieja
  ("no se actualizan"). Ahora SetResponseHeaderLayer agrega
  cache-control: no-cache a TODO el admin -> el browser revalida siempre.
- cache-control: no-cache. Tras un deploy, Ctrl+Shift+R (o cerrar pestana) carga lo nuevo.

## [2026-08-02] - commits d284778, 9dc1268

### Script de reinicio en /system/scripts + fix ejecucion de scripts

- Nuevo scripts/reboot-alpine.sh (sh + sync + reboot REAL); aparece en
  /system/scripts (backend escanea scripts/ dinamicamente, sin rebuild).
- UI: confirmacion FUERTE (doble) para cualquier script con "reboot" en
  el nombre (advertencia: se caen todos los clientes; vuelve solo al boot).
- FIX: /api/command era solo routeros_parser (RouterOS) → "Comando
  invalido: sh ..." en texto plano rompia r.json() del frontend
  ("Unexpected token 'C'"). Ahora acepta "sh <path>" SOLO si el path
  esta en whitelist (scripts/ del proyecto o /usr/local/bin/ppp-*.sh)
  y devuelve JSON {ok, output, stderr, exit}; los de reinicio se lanzan
  SIN esperar (el sistema muere antes de responder).
- FIX: Cargo.lock estaba en version 4 (cargo moderno) y el cargo 1.75
  del VPS no lo parsea → bajado a version 3 (ambos compilan).
- Verificado: watchdog ejecutado via /api/command JSON; no-permitido
  403; /ip/address/print intacto.



## PORT RiverOS / RB750Gr3 (mipsel) — 2026-12-26 (rispriveros)

- Build cruzado: `cargo +nightly --target mipsel-unknown-linux-musl -Z build-std=std,panic_abort`
  (mipsel-unknown-linux-musl es tier 3, sin std prebuilt). Binario 4 133 460 B.
- `handlers/hotspot.rs`: AtomicU64 (no existe en MIPS32) -> Mutex<u64> y AtomicU32.
- `main.rs`: PROJ_DIR de compilacion -> `proj_dir()` runtime (`$RISP_DIR` / `/usr/share/risp`).
- Corre en el router: :80 y :8081, persistente en /overlay con init.d S96risp.
- Pendiente: adaptar handlers que dependen de Alpine/nft/tc/dnsmasq/ppp
  (ip-addresses, ppp/active, pools, firewall). Ver docs/PORT-RIVEROS.md.

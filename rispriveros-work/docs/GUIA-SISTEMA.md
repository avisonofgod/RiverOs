# Risp — Guía completa del sistema — (actualizado 2026-09-26)

> Documento de entrada: qué contiene, cómo está conectado, qué paquetes necesita,
> estructura del admin y lógica de funcionamiento del hotspot por escenarios.
> Para cada parte se indica el ARCHIVO que contiene el código (sin números de línea).

---

## 1. Qué contiene el sistema

Un solo binario Rust (axum + tokio) que corre **dos servidores HTTP en paralelo**
sobre Alpine Linux:

| Puerto | Función | URL |
|---|---|---|
| **:80** | Portal cautivo hotspot (login/status/logout) | `http://10.7.0.16/` |
| **:8081** | Admin SPA + API REST | `http://10.7.0.16:8081/Risp` |

- Código fuente: `/root/Risp/`
- Binario: `/root/Risp/target/release/Risp`
- Configs runtime: `/etc/Risp/*.json`
- Logs: `/tmp/Risp.log` (zlog! del hotspot); el proceso se lanza con `setsid` (nunca `nohup ... &` por ssh suelto)
- Repo: `git@github.com:avisonofgod/Risp.git` rama `main`

Entry point de ambos servidores: `src/main.rs`
Módulos handler registrados: `src/handlers/mod.rs`

---

## 2. Paquetes necesarios (Alpine)

Instalados vía `apk add`:

| Paquete | Uso |
|---|---|
| `iproute2` + `iproute2-tc` | comandos `ip` y `tc` (QoS HTB, rutas, reglas) |
| `nftables` | firewall hotspot, MWAN, aislamiento, bypass |
| `dnsmasq` | DHCP (rango real 192.168.10.2-245, `port=0` SIN DNS) |
| `unbound` | Resolutor DNS de clientes (`:53` tcp+udp) + `unbound.conf.d/adblock.conf` |
| `ppp` + `ppp-pppoe` + `ppp-radius` | PPPoE server (pppd) y auth RADIUS PPP |
| `wireguard-tools` | túneles WireGuard (wg1) |
| `conntrack-tools` | `conntrack -D` para corte instantáneo en logout |
| `bash` | scripts de soporte (ip-up/ip-down) |
| `python3` | scripts de diagnóstico (el mock de interfaces en `:9000` ya NO existe) |
| `tcpdump` | diagnóstico de tráfico |
| `iperf3` | pruebas de velocidad |

APs WiFi (UniFi/Omada) NO usan hostapd — los controladores externos manejan la radio;
el NAS solo sirve DHCP + portal.

---

## 3. Configuraciones

Todas en `/etc/Risp/` (JSON):

| Archivo | Contenido | Código que lo lee/escribe |
|---|---|---|
| `hotspot-server.json` (399 B) | iface br0, gw 192.168.10.1, html_dir, idle_timeout 600, shared_users 1, rate_limit `1M/2M 2M/3M`, radius 161.97.67.63:1812, `coa_enabled`/`coa_mode "poll"`/`coa_poll_url`, `rt_sample_s 2`/`rt_idle_s 15` | `src/handlers/hotspot.rs` |
| `hotspot-profiles.json` (ELIMINADO 2026-08; config real = hotspot-server.json + VSA RADIUS) | ~~perfil default: login_by http-pap,mac-cookie, idle_timeout 600, rate_limit~~ | ~~src/handlers/hotspot.rs~~ |
| `mwan.json` (663 B) | WANs (eth0 wan1 mark 1, eth1 wan2 mark 2) + `mode` round-robin + `distribution 50/50` + `probe` + `wg_iface wg1` | `src/handlers/mwan.rs` |
| `ppp-radius.json` (265 B) | `enabled true`, `nas_identifier` **Risp**, nas_ip 192.168.20.1, pool `.100-.200`, dns1 `.20.1` / dns2 `""` (D5: sin secundario) | `src/handlers/ppp_radius.rs` |
| `radius-servers.json` (211 B) | 1 entrada `radius-main` (type auth, 161.97.67.63, 1812/1813, timeout 6, retries 2, up) | `src/handlers/radius.rs` |
| `pools.json` — **NO EXISTE en /etc/Risp** | el pool real vive en `/etc/dnsmasq.conf` (lo edita `/api/pools`) | `src/handlers/pools.rs` |
| `bypass-ips.json` (1275 B) | 7 entradas de IPs/puertos accesibles sin autenticar (Omada, UniFi, Omada cloud, Wikipedia) | `src/handlers/hotspot.rs` |
| `adblock.json` (1086 B) — **AdFiltro IMPLEMENTADO** | `enabled true`, mode **`opcional`**, **AdAway activa (6 540 zonas)** (OISD/StevenBlack `enabled false`); Risp genera `/etc/unbound/unbound.conf.d/adfiltro-zones.conf` (view "clientes"). El viejo `adblock.conf` (80 873, 3,8 MB) ya NO se incluye. UI en **IP → AdFiltro** | `src/handlers/adfiltro.rs` |

Ejemplos en repo: `docs/config-examples/`

---

## 4. Frontend — estructura

| Parte | Archivo |
|---|---|
| Layout maestro (topnav + content + subnav) | `templates/base.html` |
| Router SPA + menús + init (PAGES, sw, lp) | `static/app.js` |
| Estilos (variables + componentes) | `static/styles/variables.css`, `static/styles/main.css` |
| Componentes (modal, tabla, helpers) | `static/components/` |
| 10 páginas admin fusionadas (sub-vistas por tabs) | `static/pages/*.html` |
| Portal cautivo (login, alogin, status, logout, redirect, rlogin) | `static/hotspot/` |
| JS del portal (login/status/polling) | `static/hotspot/js/main.js` |
| Versículos bíblicos del portal | `static/hotspot/js/versiculo-texto.js` |

La SPA carga cada página con `fetch('/static/pages/<page>.html')` y ejecuta sus
scripts inline; los inits de página están mapeados en `static/app.js` (objeto
`pageInits` dentro de `lp()`).

---

## 5. Backend — estructura de handlers

| Handler | Rutas API | Función |
|---|---|---|
| `src/handlers/interfaces.rs` | `/api/interfaces`, `/api/vlans/*`, `/api/bridge/ports/*` | listar interfaces, VLANs, bridge VLAN table |
| `src/handlers/ip_addresses.rs` | `/api/ip-addresses` | CRUD IPs en interfaces |
| `src/handlers/routes.rs` | `/api/routes` | CRUD rutas IPv4 |
| `src/handlers/arp.rs` | `/api/arp` | tabla ARP |
| `src/handlers/pools.rs` | `/api/pools` | pools DHCP (dnsmasq) |
| `src/handlers/dhcp_leases.rs` | `/api/dhcp-leases` | leases de dnsmasq |
| `src/handlers/dns.rs` | (sin rutas) | sync de la interfaz de dnsmasq; el DNS se gestiona en `adfiltro.rs` |
| `src/handlers/adfiltro.rs` | `/api/adfiltro/*` (7 rutas: status, blocked, config, mode, domains, lists, update) | AdFiltro: filtrado DNS nativo en unbound (IP → AdFiltro) |
| `src/handlers/bridges.rs` | `/api/bridges`, `/api/bridge/ports/*` | bridges + puertos |
| `src/handlers/wireguard.rs` | `/api/wireguard/*` | interfaces y peers WG |
| `src/handlers/ppp.rs` | `/api/ppp/*` | server on/off, secrets (lectura), active, logs, QoS PPP (perfiles ELIMINADOS 2026-08) |
| `src/handlers/mwan.rs` | `/api/mwan/*` | balanceo WANs (nft numgen + ip rules 1401/1402) |
| `src/handlers/firewall.rs` | `/api/firewall/*` | NAT, filter, mangle, sets, conntrack |
| `src/handlers/radius.rs` | `/api/radius/servers` | servidores RADIUS |
| `src/handlers/system.rs` | `/api/system` | info sistema, scripts, scheduler |
| `src/handlers/command.rs` | `/api/command` | comando raw (ip, nft, tc...) |
| `src/handlers/hotspot.rs` | `/api/hotspot/*` + portal cautivo | **el corazón del sistema** |

Registro de TODAS las rutas: `src/main.rs` (funciones `build_admin_app()` y
`build_hotspot_app()`).

---

## 6. Enlace / conexión (topología de red)

```
WiFi cliente ──► AP UniFi/Omada ──► br0 (bridge eth2+eth3, 192.168.10.1/24, hotspot)
                                      │
                                      ├─ dnsmasq (DHCP .10.2-.245, iface br0)
                                      ├─ nft hotspot: redirect 80 → portal, bloqueo no-auth (iif br0)
                                      ├─ tc HTB (br0 bajada + ifb_br0 subida)
                                      │
                                      ├─ MWAN: numgen/ct mark por flujo → wan1/wan2 (o 1 sola WAN en failover)
                                      │    eth0 (192.168.2.102) WAN1 mark 1
                                      │    eth1 (192.168.3.105) WAN2 mark 2
                                      │
                                      └─ RADIUS 161.97.67.63:1812/1813 (auth/accounting)
```

- La red mgmt es 10.7.0.0/24 (wg1), la red PPPoE es br0.881 (192.168.20.1/24,
  VLAN 881 sobre el bridge — clientes pueden llegar por eth2 o eth3).
- Reglas MWAN: `src/handlers/mwan.rs` — tabla `inet mwan`, ip rules `prio 1400+mark`,
  purga selectiva de conntrack por mark y `wg fwmark` anclado a la WAN activa (ver docs/network.md).
- Reglas hotspot: `src/main.rs` (función `init_hotspot_nft()`).
- Aislamiento: hotspot→hotspot drop, hotspot→mgmt/ppp drop, ppp→ppp drop.

---

## 7. Estructura del admin (SPA)

Topnav con 10 docks generados desde el objeto `PAGES` en `static/app.js`:

```
Dashboard | Interfaces | IP | WireGuard | PPP | Hotspot | RADIUS | Firewall | Bridge | System
```

Navegación: `sw(key)` abre un dock (pinta subnav), `lp(url)` carga la página
(`fetch` de `/static/pages/<page>.html`). Ambas en `static/app.js`.

### Menús y sus páginas

| Dock | Submenús | Página SPA |
|---|---|---|
| Dashboard | Dashboard | `dashboard.html` |
| Interfaces | List, MWAN, VLANs | `interfaces.html` (fusionada por tabs) |
| IP | Addresses, Routes, ARP, DHCP Leases, Pools, AdFiltro, Remote | `ip.html` (fusionada por tabs) |
| WireGuard | Interfaces, Peers | `wireguard.html` (fusionada por tabs) |
| PPP | Server, Secrets, Active, Logs, RADIUS Auth | `ppp.html` (fusionada por tabs) |
| Hotspot | Server, Cookies, Active, Logs, Bypass IPs, IP Bindings | `hotspot.html` (fusionada por tabs) |
| RADIUS | Servers | `radius-servers.html` |
| Firewall | nftables, Conntrack, Limits/Log | `firewall.html` (fusionada por tabs) |
| Bridge | List, Ports, VLANs | `bridge.html` (fusionada por tabs) |
| System | Identity, Resources, Clock, NTP, Users, Scripts, Scheduler, Logs, Files | `system.html` (fusionada por tabs) |

Cada página consulta su API: `apiFetch('/api/...')` con cache TTL 3s
(definida en `static/app.js`).

---

## 8. Lógica del hotspot por escenarios

Todo el flujo vive en `src/handlers/hotspot.rs`; el redirect HTTP y el arranque
de reglas nft están en `src/main.rs`.

### Escenario 1 — Primera conexión del cliente (sin cookie)

1. Cliente se asocia al AP, recibe DHCP de dnsmasq (192.168.10.x).
2. Intenta navegar → su HTTP 80 es **redirect** por nft al portal:
   reglas en `src/main.rs` (init_hotspot_nft), redirect en `src/main.rs`.
3. Cae en `/` → `handle_root()` en `src/main.rs`: no hay sesión ni cookie →
   redirect a `/hotspot/portal`.
4. `portal_root()` en `src/handlers/hotspot.rs`: no autenticado, sin cookie →
   sirve `static/hotspot/login.html` (con versículo + tabla de precios).
5. POST `/hotspot/portal/auth` → `portal_auth()` en `src/handlers/hotspot.rs`:
   - `radius_auth()` → Access-Request UDP a 161.97.67.63:1812.
   - Si Accept: crea `HotspotSession` en session_store, `apply_qos()`
     (clases tc HTB con rate/ceil del VSA), `add_bypass_nft()` (IP+MAC al set),
     `send_accounting(Start)`, `spawn_interim_global()` (re-auth + interim cada 60s).
   - Crea cookie `hs_session` (base64 de `usuario:mac` — el password NO viaja) + la guarda
     server-side (`save_cookie_entry()`).
   - Si Reject: sirve login con `Reply-Message`.
6. Sirve `static/hotspot/alogin.html` (autenticando...) → redirige a `/status`.

### Escenario 2 — Mismo cliente vuelve (con cookie, sesión activa o no)

1. GET `/` → `handle_root()` en `src/main.rs`:
   - Si IP está en session_store → sirve `portal_status_inline()` (status.html).
   - Si no, lee cookie `hs_session`, decodifica, **verifica MAC en ARP** y que la
     cookie exista server-side (`cookie_entry_exists()`).
   - Cookie válida → redirect a `/hotspot/portal`.
2. `portal_root()` en `src/handlers/hotspot.rs`: cookie válida →
   **RADIUS re-auth completo** (`radius_auth()`), recrea sesión, QoS, bypass nft,
   Accounting Start, interim task. Sirve alogin.
3. Cookie rechazada (eliminada del admin o expirada) → borra cookie del browser
   (`Max-Age=0`) y muestra login con "Sesión finalizada".

### Escenario 3 — Sesión activa navegando

- Tráfico del cliente pasa porque su IP.MAC está en el set `hotspot_auth`
  (regla `return` en prerouting y `accept` en forward: `src/main.rs`).
- Bajada limitada por clase tc en br0; subida por clase en `ifb_br0`
  (`apply_qos()` en `src/handlers/hotspot.rs`).
- El interim task (`spawn_interim_global()` en `src/handlers/hotspot.rs`) cada 60s:
  lee contadores tc (`read_tc_bytes()`), envía Accounting-Interim, verifica idle,
  re-autentica contra RADIUS para saldo vigente.

### Escenario 4 — Saldo agotado / Access-Reject en re-auth

- En `spawn_interim_global()` (`src/handlers/hotspot.rs`), la re-auth cada 60s
  devuelve `rejected=true` (Access-Reject code 3) → `session_disconnect_internal()`
  con terminate_cause=5 → se elimina sesión, nft element, clases tc, Accounting-Stop.
- Timeout de red NO desconecta (solo Access-Reject explícito).

### Escenario 5 — Idle timeout (sin tráfico)

- En `spawn_interim_global()`: si los bytes tc no cambian entre interims y
  `now - last_active >= idle_timeout` (RADIUS attr 28 → perfil → default 600) →
  `session_disconnect_internal()` con cause=4 (Idle-Timeout).

### Escenario 6 — Logout manual del cliente

- GET `/logout?username=X` → `portal_logout()` en `src/handlers/hotspot.rs`:
  borra sesión del store, elimina elemento nft, borra filtros/clases tc,
  `send_accounting(Stop)` con contadores finales, `conntrack -D` para corte
  instantáneo. Sirve `static/hotspot/logout.html`.

### Escenario 7 — Cliente se desconecta físicamente (WiFi se cae)

- Watchdog del hotspot dentro de `src/main.rs` (task tokio que corre cada 30s
  junto al watchdog MWAN): lista el set `hotspot_auth`, para cada IP verifica ARP;
  si `FAILED`/`INCOMPLETE` o sin ARP + ping fallido → elimina el elemento nft y
  termina la sesión (con `eprintln!` de log).

### Escenario 8 — Admin desconecta a un cliente

- POST `/hotspot/portal/disconnect` → `portal_disconnect()` en
  `src/handlers/hotspot.rs` → `session_disconnect_internal()` (mismo flujo que
  timeout: nft + tc + Accounting-Stop + conntrack).

### QoS rate/ceil (aplica a todos los escenarios)

- El VSA MikroTik (attr 26, OUI 14988, vendor-type 8) trae
  `rate_up/rate_down ceil_up/ceil_down` (ej `1M/4M 2M/5M`).
- Parse en `parse_radius_attrs()` de `src/handlers/hotspot.rs` → rate=tokens[0]
  (UP/DOWN), ceil=tokens[1] (UP/DOWN); formato simple sin `/` = UP/DOWN con ceil=rate.
- Aplicación: `apply_qos()` en `src/handlers/hotspot.rs` (tc HTB, QOS_LOCK global).
  En PPP el mismo VSA aplica `tc htb` sobre `ifb_pppN` (rate/ceil del RADIUS).

---

## 9. Ciclo de despliegue (flujo de trabajo)

```
PC local (edición) ──git push──▶ GitHub ──git pull──▶ Alpine (10.7.0.16)
                                                       ├─ touch src/handlers/xxx.rs
                                                       ├─ cargo build --release
                                                       ├─ stat binario > fuente
                                                       ├─ kill PID
                                                       └─ setsid ./target/release/Risp &
```

Reglas: NUNCA compilar en la PC local; NUNCA `pkill -f` (mata SSH); para cambios
de frontend basta git pull + cerrar pestaña + Ctrl+Shift+R (cache browser).

---

## Actualizacion 2026-09-13

### MWAN (Pasos 1-3)
`mwan.json` gana `mode` (`round-robin` reparte por flujo nuevo segun `weight` entre las WANs
UP | `failover` manda todo a la WAN activa = menor `priority`), `probe`
(`enabled`/`interval_s`/`fail_n`/`ok_n`/`extra_target`) y por WAN `priority`/`weight`/
`probe_target`. Al caer una WAN se hace PURGA SELECTIVA de conntrack de su mark
(`conntrack -D -m 0x<mark>/0xffffffff`), nunca flush global, y el tunel WireGuard se ancla
con `wg set wg1 fwmark 0x<mark activa>` para no perder el acceso remoto. La UI esta en
Interfaces > MWAN (modo, pesos, prioridad, sonda, sonda extra por WAN).
Detalle: `docs/network.md`.

### Velocidad real por cliente
`Hotspot > Activos` y `PPP > Activas` muestran `Plan ↓rate/ceil ↑rate/ceil` y
`Real ↓/↑ Mbps`. En hotspot el valor en vivo (⚡) lo produce un sampler que SOLO corre
mientras la pestaña esta abierta (`rt_sample_s`, default 2s, configurable en
Hotspot > Servidor, junto a `rt_idle_s`); sin pestaña abierta no hay procesos extra y el
valor cae al del ciclo del interim (60s). En PPP se calcula del delta de los contadores
`/sys` entre dos peticiones seguidas (sin procesos extra).

### Config nueva en `/etc/Risp/hotspot-server.json`
`rt_sample_s` (0 = desactivado) y `rt_idle_s` (segundos sin peticiones antes de parar).

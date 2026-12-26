# Estructura del proyecto Risp (Risp)

```
Risp/
├── Cargo.toml              # Dependencias Rust (axum 0.7, tokio, serde, tower-http)
├── Cargo.lock              # Lock de dependencias (autogenerado)
├── docs/                   # Documentación por módulo
│   ├── GUIA-SISTEMA.md     # ★ Guía completa de entrada
│   ├── README.md
│   ├── architecture.md
│   ├── backend.md
│   ├── frontend.md
│   ├── hotspot.md
│   ├── network.md
│   ├── pppoe.md
│   ├── radius.md
│   ├── coa.md, hotspot-connection-logic.md, panel-pages-map.md
│   ├── SPEEDTEST-WANS.md, WIREGUARD-REVISION.md
│   ├── ARRANQUE-Risp.md, Risp-ALPINE.md
│   ├── REALIDAD-ALPINE-2026-09-25.md
│   └── config-examples/    # JSONs de ejemplo (hotspot, mwan, radius)
│
├── README.md
├── CHANGELOG.md
├── MEMENTO.md              # Notas operativas
├── STRUCTURE.md            # Este archivo
├── .gitignore              # exclusiones: target/, node_modules/, *.log, .hermes/
│
├── src/
│   ├── main.rs             # Entry point: 2 servidores (:80, :8081), 88 rutas
│   ├── routeros_parser.rs  # Parser de salida RouterOS (texto plano) — sin uso activo
│   │
│   └── handlers/           # 22 archivos (21 módulos + mod.rs)
│       ├── mod.rs          # Re-export de todos los módulos handler
│       ├── arp.rs          # GET /api/arp — tabla ARP del sistema
│       ├── atomic.rs       # JSON 0600 atómico + fsync
│       ├── bridges.rs      # /api/bridges — bridges + puertos
│       ├── command.rs      # POST /api/command — comandos raw (ip, bridge, vlan, firewall, nft)
│       ├── adfiltro.rs     # /api/adfiltro/* — filtrado DNS nativo (unbound views)
│       ├── dhcp_leases.rs  # GET /api/dhcp-leases — leases de dnsmasq
│       ├── dns.rs          # sync de la interfaz de dnsmasq (el DNS se gestiona en adfiltro.rs)
│       ├── firewall.rs     # /api/firewall/* — NAT, filter, mangle, sets, conntrack
│       ├── hotspot.rs      # Hotspot completo: portal cautivo + admin + RADIUS auth/acct
│       ├── interfaces.rs   # GET /api/interfaces — listado de interfaces
│       ├── ip_addresses.rs # /api/ip-addresses — IPs en interfaces
│       ├── mwan.rs         # /api/mwan/* — balanceo WANs (nft numgen + ip rules)
│       ├── pools.rs        # /api/pools — dhcp-range en dnsmasq.conf
│       ├── ppp.rs          # /api/ppp/* — secrets, sesiones activas, QoS
│       ├── ppp_radius.rs   # /api/ppp/radius* — config RADIUS de PPP
│       ├── radius.rs       # /api/radius/servers — servidores RADIUS
│       ├── routes.rs       # /api/routes — rutas IPv4 del sistema
│       ├── system.rs       # /api/system/* — info, scripts, scheduler, logs, files
│       ├── vlans.rs        # /api/vlans — VLANs + bridge VLAN table
│       └── wireguard.rs    # /api/wireguard/* — interfaces y peers
│
├── templates/
│   └── base.html           # Layout maestro HTML: topnav, content, dock inferior
│
├── static/
│   ├── app.js              # SPA router (sw/lp), PAGES, cache API (JS canónico)
│   │
│   ├── styles/
│   │   ├── variables.css   # Variables CSS (colores, fuentes, espaciado)
│   │   └── main.css        # Estilos de componentes (tablas, modales, docks, forms)
│   │
│   ├── components/
│   │   ├── helpers.js      # Funciones auxiliares (esc(), formatBytes(), toast())
│   │   ├── modal.js        # Sistema de modales (zModal)
│   │   └── table.js        # Generacion de tablas dinamicas
│   │
│   ├── hotspot/            # Portal cautivo (carga desde :80)
│   │   ├── login.html, alogin.html, status.html, logout.html
│   │   ├── css/style.css   # Estilos del portal
│   │   └── js/
│   │       ├── main.js           # JS del portal (login, status, polling)
│   │       ├── versiculo-texto.js # Texto versiculos biblicos
│   │       └── versiculos.json   # Lista de versiculos
│   │
│   └── pages/              # 10 paginas SPA FUSIONADAS (sub-vistas por tabs)
│       ├── dashboard.html
│       ├── interfaces.html
│       ├── ip.html
│       ├── wireguard.html
│       ├── ppp.html
│       ├── hotspot.html
│       ├── radius-servers.html
│       ├── firewall.html
│       ├── bridge.html
│       └── system.html
│
└── scripts/
    ├── Risp-red.start          # Boot: interfaces + pppoe-server + Risp (ulimit 65535)
    ├── ip-up / ip-down         # QoS PPP (llaman al binario)
    ├── interfaces.alpine       # /etc/network/interfaces de referencia
    └── reboot-alpine.sh        # Reinicio del servidor

```

## 10 Docks (topnav — generados desde PAGES en app.js)

| # | Dock       | Submenus                                              |
|---|------------|-------------------------------------------------------|
| 1 | Dashboard  | Dashboard                                             |
| 2 | Interfaces | List, MWAN, VLANs                                     |
| 3 | IP         | Addresses, Routes, ARP, DHCP, Pools, DNS              |
| 4 | WireGuard  | Interfaces, Peers                                     |
| 5 | PPP        | Server, Secrets, Active, Logs, RADIUS Auth            |
| 6 | Hotspot    | Server, Cookies, Active, Logs, Bypass IPs, IP Bindings |
| 7 | RADIUS     | Servers                                               |
| 8 | Firewall   | nftables, Conntrack, Limits/Log                       |
| 9 | Bridge     | List, Ports, VLANs                                    |
| 10| System     | Identity, Resources, Clock, NTP, Users, Scripts, Scheduler, Logs, Files |

Total: **10 paginas SPA** + **1 layout** + **3 componentes JS** + **2 CSS** + **22 archivos en `src/handlers/`** + **4 paginas portal hotspot**

## Backend HTTP

### Admin API (puerto 8081)

Rutas reales registradas en `src/main.rs` (88 llamadas, 86 paths unicos, 75 con prefijo `/api/`):

```
/Risp                              → base.html (SPA shell)
/static/*path                      → archivos estaticos

# Interfaces / VLANs / bridges / rutas (interfaces.rs, vlans.rs, bridges.rs, routes.rs)
/api/interfaces
/api/ip-addresses  ·  /api/ip-addresses/:ifname/:addr
/api/vlans  ·  /api/vlans/delete  ·  /api/vlans/title
/api/bridges  ·  /api/bridges/delete
/api/bridge/ports  ·  /api/bridge/ports/add  ·  /api/bridge/ports/configure
/api/routes  ·  /api/routes/delete
/api/arp
/api/pools  ·  /api/pools/update
/api/dhcp-leases

/api/command

# PPP (ppp.rs, ppp_radius.rs)
/api/ppp/secrets  ·  /api/ppp/secrets/delete  ·  /api/ppp/secrets/disconnect  ·  /api/ppp/secrets/order
/api/ppp/active  ·  /api/ppp/logs  ·  /api/ppp/logs/auth
/api/ppp/server/start  ·  /api/ppp/server/status  ·  /api/ppp/server/stop
/api/ppp/qos/radius  ·  /api/ppp/qos/cleanup  ·  /api/ppp/watchdog
/api/ppp/radius  ·  /api/ppp/radius/apply  ·  /api/ppp/radius/status
/api/ip/remote

# WireGuard (wireguard.rs)
/api/wireguard/interfaces  ·  /api/wireguard/interfaces/enable  ·  /api/wireguard/interfaces/disable
/api/wireguard/peers/:name  ·  /api/wireguard/peers/add  ·  /api/wireguard/peers/delete
/api/wireguard/peers/enable  ·  /api/wireguard/peers/disable

# MWAN (mwan.rs)
/api/mwan/status  ·  /api/mwan/config

# Firewall (firewall.rs)
/api/firewall/nat  ·  /api/firewall/filter  ·  /api/firewall/filter/delete
/api/firewall/mangle  ·  /api/firewall/sets
/api/firewall/rule  ·  /api/firewall/rule/move-to

# RADIUS (radius.rs)
/api/radius/servers

# Hotspot (hotspot.rs)
/api/hotspot/server  ·  /api/hotspot/bypass
/api/hotspot/cookies  ·  /api/hotspot/cookies/delete
/api/hotspot/active  ·  /api/hotspot/logs  ·  /api/hotspot/walled-garden (alias legacy de bypass)
/api/hotspot/ip-bindings  ·  /api/hotspot/ip-bindings/delete

# AdFiltro (adfiltro.rs)
/api/adfiltro/status  ·  /api/adfiltro/blocked  ·  /api/adfiltro/config  ·  /api/adfiltro/mode
/api/adfiltro/domains  ·  /api/adfiltro/lists  ·  /api/adfiltro/update

# System (system.rs)
/api/system  ·  /api/system/scripts  ·  /api/system/scheduler  ·  /api/system/logs
/api/system/files  ·  /api/system/files/hotspot/upload  ·  /api/system/files/hotspot/download
/api/system/speedtest  ·  /api/system/export  ·  /api/system/import
```

### Hotspot Portal (puerto 80)

```
GET  /                                 → root handler (login o status segun auth)
GET  /status                           → portal_status (JSON estado sesion)
GET  /logout                           → portal_logout (cierre de sesion)
GET  /hotspot/portal                   → portal_root
GET  /hotspot/portal/login             → portal_login (HTML formulario)
POST /hotspot/portal/auth              → portal_auth (login POST)
GET  /hotspot/portal/status            → portal_status (JSON)
GET  /hotspot/portal/logout            → portal_logout
POST /hotspot/portal/disconnect        → portal_disconnect
GET  /hotspot/portal/static/*file      → portal_static (archivos del portal)
```

## Scripts de instalacion / despliegue

| Script | Proposito |
|--------|-----------|
| (watchdog PPP retirado 2026-12-16; la limpieza de ifaces PPP es del hook `/etc/ppp/ip-down`) |

> Nota: los scripts de instalación completa (setup-alpine.sh, install-ppp-qos.py,
> etc.) fueron eliminados del repo el 2026-07-21. La instalación de paquetes se
> documenta en `docs/GUIA-SISTEMA.md` sección 2.

---

## Export/Import de configuracion — IMPLEMENTADO (2026-09-25)

Las configuraciones manuales del admin frontend (hotspot server, perfiles, bypass IPs, IP bindings, servidores RADIUS, etc.) se almacenan en **memoria** en el backend Rust y en archivos runtime en `/etc/Risp/` en Alpine.

**HECHO** (nombres finales en `src/main.rs`, no `/api/config/*`):
- `GET /api/system/export` → JSON con todos los componentes de `/etc/Risp/`.
- `POST /api/system/import` → restaura componentes (con backup `.bak-ts` por fichero).
- `GET /api/system/files` · `GET/POST /api/system/files/hotspot/{download,upload}`.
- Los perfiles `hotspot-profiles.json` NO existen (eliminados 2026-08).

---

## Actualizacion 2026-09-13

* `src/main.rs` = 774 lineas, 91 rutas; `src/handlers/` = 21 archivos (20 modulos + `mod.rs`),
  incluyendo `atomic.rs` (JSON 0600 atomico + fsync), `mwan.rs`, `hotspot.rs`,
  `ppp.rs`, `system.rs`, `adfiltro.rs`. (El watchdog PPP se retiro el 2026-12-16.)
* `static/pages/` = 10 paginas fusionadas: bridge, dashboard, firewall, hotspot, interfaces,
  ip, ppp, radius-servers, system, wireguard.
* Componentes nuevos 2026-09-11/13: MWAN real (nft numgen + ct mark, purga selectiva
  de conntrack, `wg fwmark` anclado), tablas de velocidad real por cliente (hotspot + PPP).

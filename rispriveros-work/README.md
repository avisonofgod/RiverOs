<p align="center">
  <img src="https://img.shields.io/badge/Rust-1.80+-orange?logo=rust" alt="Rust">
  <img src="https://img.shields.io/badge/Axum-0.7-blueviolet?logo=rust" alt="Axum">
  <img src="https://img.shields.io/badge/SPA-HTML/CSS/JS-blue?logo=javascript" alt="SPA">
</p>

<h1 align="center">Risp — Gestor ISP</h1>
<p align="center"><em>Gestor ISP sobre Alpine Linux. Backend Rust (axum + tokio) + frontend SPA vanilla.</em></p>

---

## Que es

Risp es el NAS/gestor del ISP: portal cautivo hotspot, servidor PPPoE,
balanceo multi-WAN (MWAN), QoS (tc HTB), RADIUS (auth/acct/CoA),
firewall nftables y panel admin web.

Identificadores funcionales conservan el nombre real historico:
`/root/Risp/`, binario `Risp`, `/etc/local.d/Risp-red.start`,
repo `Risp.git`. NAS-Identifier: `Risp` (unificado 2026-08-28).

## Entorno (reglas absolutas)

| Maquina | Rol | IP |
|---|---|---|
| **Alpine 10.7.0.16** (wg1; LAN 192.168.2.102 / 192.168.3.105) | UNICO servidor: compila y ejecuta | wg1 10.7.0.16 |
| PC local (host del agente) | SOLO edicion de codigo + git push | — |

- NUNCA compilar ni ejecutar el backend en la PC local (solo editar + git push).
- Flujo backend: editar → git push → Alpine `git pull` → `touch src/handlers/<f>.rs`
  (forzar rebuild) → `cargo build --release` → `stat` (binario mas nuevo que
  fuente) → `kill <PID de ss>` → `ulimit -n 65535` → `setsid ... &` → curl verify.
  OJO: NO usar `nohup ... &` dentro de un comando ssh suelto: al cerrarse la sesion el hijo
  puede morir (incidente 2026-09-26). Lanzar con `setsid` o desde un script (`ssh 'sh -s' < f`).
- Flujo frontend: editar static/ o templates/ → git push → Alpine git pull →
  **cerrar pestana + Ctrl+Shift+R** (cache browser agresivo) → browser verify.

## Puertos (reales, verificados 2026-09-26)

- **:22** — sshd
- **:53** — unbound (tcp+udp): resolutor DNS de clientes
- **:67/udp** — dnsmasq DHCP en br0 (solo DHCP, `port=0`)
- **:80** — portal hotspot (login/status/logout) + redirect cautivo
- **:8081** — admin SPA + API REST
- **:51821/udp** — WireGuard wg1 (-> 161.97.67.63:51820); wg0 deshabilitada (dummy)

## Arranque real en Alpine (actualizado 2026-09-26)

- Runlevel `default`: `acpid crond dnsmasq local ntpd sshd unbound`.
  `wg-quick` existe pero está stopped: solo corren sshd, unbound, dnsmasq.
- `/etc/crontabs/root` NO tiene tareas (0) y `/etc/periodic/*` está vacío:
  no hay vigilancia por cron.
- Boot: `/etc/local.d/Risp-red.start` (interfaces + ip_forward + Risp +
  pppoe-server con guard `pgrep -f '[p]ppoe-server -I'`).
- PPP master: lo relanza `pppoe_restart_native`. No hay servicio OpenRC para PPP.
wg1 sube con su stanza de `/etc/network/interfaces` (`auto wg1` / `pre-up wg-quick up wg1`,
  servicio `networking`); 10.7.0.16/32 -> hub 161.97.67.63:51820, AllowedIPs 10.7.0.0/24,
  keepalive 25. wg0 deshabilitada (dummy 10.8.0.3/24, conf sin peer). Habilitar/deshabilitar
  interfaz y peer desde la UI/API (wg-quick up/down).

## Compilar y ejecutar (en Alpine)

```bash
cd /root/Risp
cargo build --release          # ~1.5 min
ulimit -n 65535                # FDs (fix caida 2026-08-14)
setsid ./target/release/Risp > /dev/null 2>&1 &
```

Admin: `http://10.7.0.16:8081/` · Portal: `http://10.7.0.16/`

## Arquitectura

```
Navegador ──fetch()──▶ Backend Rust (Axum/Tokio) ──ip/nft/tc/wg/dnsmasq──▶ Sistema
   │                    :80 portal · :8081 admin (serve_http, keep_alive=false)
   └──▶ /static/* (app.js, pages, styles, components)
   └──▶ /api/* (handlers Rust)
```

- `serve_http()` usa `hyper http1::Builder keep_alive(false)` — cada request
  cierra su conexion (evita acumular FDs; axum::serve keep-alive indefinido
  causo la caida total del 2026-08-14 con ~1004 conexiones idle).
- Watchdog PPP: **RETIRADO el 2026-12-16 (D1, ver Revision-risp.md H30)**: fuera
  `ppp_watchdog.rs`, su endpoint `/api/ppp/watchdog` y el bloque de la UI (0 acciones en
  ~3 meses). La limpieza de interfaces PPP huerfanas la hace el hook `/etc/ppp/ip-down`
  (`ip link delete dev pppN`) al cerrar la sesion.
  El watchdog EXTERNO (proceso muerto / hang HTTP / FDs >80%) fue RETIRADO el 2026-09-25
  → **hoy no hay recuperacion automatica si Risp muere** (restaurar: Revision-risp H20).

## 10 docks

| Dock | Submenus | Pagina SPA |
|---|---|---|
| Dashboard | Dashboard | dashboard.html |
| Interfaces | List, MWAN, VLANs | interfaces.html |
| IP | Addresses, Routes, ARP, DHCP Leases, Pools, AdFiltro, Remote | ip.html |
| WireGuard | Interfaces, Peers | wireguard.html |
| PPP | Server, Secrets, Active, Logs, RADIUS Auth | ppp.html |
| Hotspot | Server, Cookies, Active, Logs, Bypass IPs, IP Bindings | hotspot.html |
| RADIUS | Servers | radius-servers.html |
| Firewall | nftables | firewall.html |
| Bridge | List, Ports, VLANs | bridge.html |
| System | General, Users, Scripts, Scheduler, Logs sistema, Files | system.html |

10 paginas SPA FUSIONADAS (`static/pages/`, con sub-tabs) + 22 archivos en `src/handlers/` (21 modulos + mod.rs).
JS canonico: **`static/app.js`** (nunca app-vN.js).

## Estructura

```
src/main.rs              ← Entry point: 2 servidores (:80, :8081), loops internos
src/handlers/*.rs        ← 22 handlers (hotspot, ppp, mwan, adfiltro, firewall, etc.)
src/routeros_parser.rs   ← Parser de salida RouterOS (sin uso activo)
templates/base.html      ← Layout SPA
static/app.js            ← SPA router (sw, lp) + cache API
static/pages/*.html      ← 10 paginas (fusionadas con tabs)
static/hotspot/*         ← Portal cautivo (login, alogin, status, logout)
static/styles/ + components/
scripts/                 ← Risp-red.start (boot), ip-up/down, interfaces.alpine, reboot
docs/                    ← Documentacion por modulo + GUIA-SISTEMA.md
CHANGELOG.md             ← Historial de cambios
MEMENTO.md               ← Notas operativas del operador
STRUCTURE.md             ← Arbol completo del proyecto
```

## Config en runtime (`/etc/Risp/`)

`hotspot-server.json` (iface, gw, idle_timeout, shared_users, rate_limit,
RADIUS, CoA poll, `rt_sample_s`/`rt_idle_s` = velocidad en tiempo real) · `hotspot-sessions.json` + `hotspot-cookies.json`
(persistencia) · `ppp-radius.json` · `mwan.json` · `bypass-ips.json` ·
`ip-bindings.json` · `radius-servers.json` · `adblock.json` ·
`speedtest-history.json` · `remote.json` · `wg-peers-wg0.json` · `wg-peers-wg1.json`

Son 11 JSON 0600 más el directorio `adblock-data/`. `bypass-ips.json` tiene
7 entradas (Omada, UniFi, Omada cloud y Wikipedia).

Notas (actualizado 2026-10-07): AdFiltro está **IMPLEMENTADO** en Risp
(`src/handlers/adfiltro.rs`, 7 rutas `/api/adfiltro/*`). `adblock.json` está
activo con mode **`opcional`** y la lista **AdAway activa (6 540 zonas)**; Risp
genera `/etc/unbound/unbound.conf.d/adfiltro-zones.conf`, incluido desde
`unbound.conf` en la `view` "clientes" (hotspot + PPPoE). El viejo
`adblock.conf` (80 873 `local-zone`, 3,8 MB, 2026-08-30) sigue en disco pero ya
NO lo incluye unbound. UI en **IP → AdFiltro** (`/ip/adfiltro`), no en
`/system/adblock`.

## Referencia

- Entrada: **`docs/GUIA-SISTEMA.md`** · Arbol: `STRUCTURE.md` · Notas: `MEMENTO.md`
- Log runtime: `/tmp/Risp.log` (arranque con `setsid`)

Licencia: AGPL-3.0 — Hecho por avisonofgod. Uso gratuito, sin regalias;
soporte comercial (instalacion y configuracion remota) disponible.
Ver archivo LICENSE.

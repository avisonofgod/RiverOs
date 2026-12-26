# Mapa Panel → Código → Configuración (2026-08-02; revisado 2026-10-07)

> **2026-10-07**: la SPA tiene 10 páginas FUSIONADAS (`static/pages/*.html`). Los nombres
> `ip-*.html`, `interfaces-vlans.html`, `wireguard-*.html`, `ppp-*.html`, `hotspot-*.html`
> que aparecen más abajo son nomenclatura PRE-fusión (histórica: esos ficheros NO existen).

> Estado 2026-09-25: mapa historico (estructura de paginas de 2026-08-02); el
> codigo ya fusiono las paginas en 10 archivos con sub-tabs (`static/pages/*.html`).
> Se corrigen solo los puntos hoy enganosos.

Panel admin SPA en `:8081` (axum `build_admin_app` en `src/main.rs`).
Portal hotspot en `:80` (`build_hotspot_app`). Frontend: `static/`
(`static/app.js` + `static/pages/*.html` — 10 paginas FUSIONADAS con sub-tabs; el viejo app-v4.js no existe).

## DASHBOARD (📊)
| Subpágina | URL | Página | Handler | Config |
|---|---|---|---|---|
| Dashboard | `/` | dashboard.html | static/app.js (cargarDashboard) + system.rs, ppp.rs, hotspot.rs, interfaces.rs | lectura (sin archivo propio) |

## INTERFACES (🔌)
| Subpágina | URL | Página | Handler | Config |
|---|---|---|---|---|
| List | `/interfaces/list` | interfaces.html | interfaces.rs (list_interfaces) | `/etc/network/interfaces` + `/etc/Risp/mwan.json` (WANs) |
| MWAN | `/interfaces/mwan` | interfaces.html (tab) | mwan.rs | `/etc/Risp/mwan.json` + `/etc/iproute2/rt_tables` + `/etc/network/interfaces` |
| VLANs | `/interfaces/vlans` | interfaces.html (tab) | vlans.rs | kernel/nft (ip link add vlan) |

## IP (🌐)
| Subpágina | URL | Página | Handler | Config |
|---|---|---|---|---|
| Addresses | `/ip/addresses` | ip.html (secc. Addresses) | ip_addresses.rs (list/add/delete) | `/etc/network/interfaces` (persistencia add/delete) |
| Routes | `/ip/routes` | ip.html (secc. Routes) | routes.rs | kernel (ip route) + `/etc/iproute2/rt_tables` |
| ARP | `/ip/arp` | ip.html (secc. ARP) | arp.rs | tabla ARP kernel (lectura) |
| DHCP Leases | `/ip/dhcp-server` | ip.html (secc. DHCP Leases) | dhcp_leases.rs | `/var/lib/misc/dnsmasq.leases` (lectura) |
| Pools | `/ip/pools` | ip.html (secc. Pools) | pools.rs (list/create/delete) + command.rs | `/etc/dnsmasq.conf` + `/etc/dnsmasq.d/zz-Risp-pools.conf` (dhcp-range) |
| AdFiltro | `/ip/adfiltro` | ip.html (secc. AdFiltro) | adfiltro.rs | `/etc/Risp/adblock.json` |

## WIREGUARD (🔒)
| Subpágina | URL | Página | Handler | Config |
|---|---|---|---|---|
| Interfaces | `/wireguard/interfaces` | wireguard.html (tab) | wireguard.rs (list/create/delete/enable/disable) | `wg show` / `/etc/wireguard/*.conf` / `/etc/Risp/wg-peers-<n>.json` |
| Peers | `/wireguard/peers` | wireguard.html (tab) | wireguard.rs (peers/add/delete/enable/disable) | `wg show <n> dump` + `/etc/Risp/wg-peers-<n>.json` (enabled) |

## PPP (📡)
| Subpágina | URL | Página | Handler | Config |
|---|---|---|---|---|
| Server | `/ppp/server` | ppp.html (tab) | ppp.rs (pppoe_status/start/stop) | proceso pppoe-server (args fijos) |
| Secrets | `/ppp/secrets` | ppp.html (tab) | ppp.rs (secrets_list/disconnect) | `/etc/Risp-ppp-secrets.json` + `/etc/ppp/chap-secrets` |
| Active | `/ppp/active` | ppp.html (tab) | ppp.rs (active_list) | lectura: `ip addr type ppp`, `/var/run/radattr.pppN`, `/var/run/ppp-mac-pppN` |
| Logs | `/ppp/logs` | ppp.html (tab) | ppp.rs (logs_list) | `/var/log/messages` (syslog pppd) |
| Remote | `/ip/remote` | ip.html (secc. Remote) | ppp.rs (remote_get/set) | `/etc/Risp/remote.json` {ip,port} + `/tmp/Risp-remote.txt` (legado) + nft (DNAT 8082 -> ip:puerto; 443 solo si 80) |
| RADIUS Auth | `/ppp/radius` | ppp.html (tab) | ppp_radius.rs | `/etc/Risp/ppp-radius.json` + `/etc/radiusclient/radiusclient.conf` + `/etc/radiusclient/servers` + `/etc/radiusclient/dictionary` + `/etc/ppp/pppoe-server-options` + `/etc/ppp/ip-up` |

## HOTSPOT (🔥)
| Subpágina | URL | Página | Handler | Config |
|---|---|---|---|---|
| Server | `/hotspot/server` | hotspot-server.html | hotspot.rs (get/post_server) | `/etc/Risp/hotspot-server.json` |
| Profiles (ELIMINADO 2026-08) | ~~/hotspot/profiles~~ | ~~hotspot-server-profiles.html~~ | ~~hotspot.rs (get/post/delete_profile)~~ | `legacy/hotspot-profiles.json` |
| Cookies | `/hotspot/cookies` | hotspot-cookies.html | hotspot.rs (cookies_list/delete) | `/etc/Risp/hotspot-cookies.json` |
| Active | `/hotspot/active` | hotspot-active.html | hotspot.rs (active_sessions) | lectura: nft set hotspot_auth + SESSION_STORE (+ `/etc/Risp/hotspot-sessions.json`) |
| Bypass IPs | `/hotspot/bypass` | hotspot-bypass.html | hotspot.rs (bypass_*) | `/etc/Risp/bypass-ips.json` + nft (comment Risp-bypass) |
| IP Bindings | `/hotspot/ip-bindings` | hotspot-ip-bindings.html | hotspot.rs (ip_bindings_*) | `/etc/Risp/ip-bindings.json` + nft (comment Risp-ib) |

## RADIUS (🔐)
| Subpágina | URL | Página | Handler | Config |
|---|---|---|---|---|
| Servers | `/radius/servers` | radius-servers.html | radius.rs | `/etc/Risp/radius-servers.json` |

## FIREWALL (🛡️)
| Subpágina | URL | Página | Handler | Config |
|---|---|---|---|---|
| nftables | `/firewall/nftables` | firewall-nftables.html | firewall.rs | nft ruleset (kernel) |
| Conntrack | `/firewall/conntrack` | firewall-conntrack.html | firewall.rs (conntrack_status) | conntrack (kernel) |
| Limits/Log | `/firewall/limits` | firewall-limit.html | firewall.rs | nft (limit/log) |

## BRIDGE (🔗)
| Subpágina | URL | Página | Handler | Config |
|---|---|---|---|---|
| List | `/bridge/list` | bridge-list.html | bridges.rs | kernel (ip link type bridge) |
| Ports | `/bridge/ports` | bridge-ports.html | vlans.rs (bridge_vlans/configure_bridge_port) | kernel (ip link set master) |
| VLANs | `/bridge/vlans` | bridge-vlans.html | vlans.rs (bridge_vlans) | nft/ip link |

## SYSTEM (⚙️)
| Subpágina | URL | Página | Handler | Config |
|---|---|---|---|---|
| Identity | `/system/identity` | system-identity.html | system.rs | `/etc/hostname` |
| Resources | `/system/resources` | system-resources.html | system.rs | proc (lectura) |
| Clock | `/system/clock` | system-clock.html | system.rs | date/hwclock |
| NTP | `/system/ntp` | system-ntp.html | system.rs | ntpd (runlevel default) |
| Users | `/system/users` | system-users.html | system.rs | `/etc/passwd`, `/etc/shadow` |
| Scripts | `/system/scripts` | system-scripts.html | system.rs | `/etc/local.d/*` |
| Scheduler | `/system/scheduler` | system-scheduler.html | system.rs | `/etc/crontabs/root` |
| Logs | `/system/logs` | system-logs.html | system.rs | `/var/log/messages` |
| Files | `/system/files` | system-files.html | system.rs | filesystem |

## Portal Hotspot (:80 — build_hotspot_app)
| Ruta | Handler | Config |
|---|---|---|
| `/` | handle_root (portal_root_inline) | hotspot-server.json (html_dir) |
| `/hotspot/portal` | portal_root (login/alogin/cookie re-auth) | hotspot-server.json + hotspot-cookies.json |
| `/hotspot/portal/auth` | portal_auth (POST login) | hotspot-server.json (radius) |
| `/hotspot/portal/status` + `/status` | portal_status | hotspot-sessions.json (por IP peer) |
| `/hotspot/portal/logout` + `/logout` | portal_logout | hotspot-sessions.json |
| `/hotspot/portal/disconnect` | portal_disconnect (admin) | hotspot-sessions.json |
| `/hotspot/portal/static/*` | portal_static | html_dir (`/root/Risp/static/hotspot/`) |

## Archivos de configuración del sistema (no /etc/Risp)
| Archivo | Escrito por | Usado por |
|---|---|---|
| `/etc/network/interfaces` | ip_addresses.rs, interfaces.rs, mwan.rs | ifup al boot |
| `/etc/dnsmasq.conf` | pools.rs, command.rs | dnsmasq (SOLO DHCP; `port=0`) + `/etc/dnsmasq.d/zz-Risp-pools.conf` |
| `/etc/resolv.conf` | dns.rs | resolución |
| `/etc/radiusclient/radiusclient.conf`, `servers`, `dictionary` | ppp_radius.rs (conf), manual (dictionary Mikrotik) | pppd plugin radius.so |
| `/etc/ppp/pppoe-server-options`, `/etc/ppp/ip-up` | ppp_radius.rs (write_ip_up) | pppoe-server / pppd |
| `/etc/ppp/chap-secrets` | ppp.rs (secrets) | pppd auth |
| `/etc/crontabs/root` | system.rs | cron **VACÍO** (0 tareas; `/etc/periodic/*` vacios) |
| `/etc/local.d/Risp-red.start` | manual | boot: interfaces + pppoe-server + Risp |
| `/etc/Risp/*.json` | handlers respectivos | backend |

---

## Actualizacion 2026-09-13

* `Hotspot > Active` (`hotspot.rs::active_sessions`): columnas nuevas `Plan ↓rate/ceil`
  y `Real ↓/↑ Mbps` desde el nft set `hotspot_auth` + SESSION_STORE + los contadores tc
  (`RT_CACHE` de tiempo real / `rx_rate-tx_rate` del interim). Campos nuevos en la API:
  `plan_up/down(_ceil)`, `rx_mbps`, `tx_mbps`, `rate_age`, `rt`.
  Config nueva: `/etc/Risp/hotspot-server.json` -> `rt_sample_s`, `rt_idle_s`.
* `PPP > Active` (`ppp.rs::active_list`): columnas `Plan` (de `/var/run/radattr.pppN`) y
  `Real` (delta de `/sys/class/net/pppN/statistics/*`). Campos nuevos:
  `plan_up/down(_ceil)`, `rx_mbps`, `tx_mbps`, `rt`.
* `Interfaces > MWAN` (`interfaces.html`, handler `mwan.rs`): selector de modo
  (round-robin/failover), switch+parametros de sonda, columnas Peso/Prioridad/Sonda.

## Actualizacion 2026-09-25

* 88 rutas en `src/main.rs` (75 con prefijo `/api/`); rutas `/api/*`
  inexistentes devuelven 200 + HTML (fallback SPA), no 404.
* dnsmasq `port=0`: sin DNS, solo DHCP (br0 .10.2-.245, 5h). unbound `:53`
  es el resolutor. Pools: `/etc/dnsmasq.d/zz-Risp-pools.conf`.
* No existe `hotspot-profiles.json`; la fusion de paginas dejo 10 archivos.

## Actualizacion 2026-09-26 (barrido profundo v2)

* **QoS verificado en vivo** (no es el panel, es el backend PPP): `tc qdisc htb`
  sobre `ifb_pppN` (30 ifb = una por sesion PPP), clase por cliente = rate/ceil del VSA RADIUS.
  `PPP > Activas` (columna Plan ↓rate/ceil ↑rate/ceil) via `/var/run/radattr.pppN`.
* `HOTSPOT > Bypass IPs`: `bypass-ips.json` real = **7 entradas** (Omada principal
  opt 138, UniFi principal opt 43, 4 Omada cloud, Wikipedia) — antes el ejemplo
  tenia 1 sola (mal).
* `SYSTEM > Scheduler`: `/etc/crontabs/root` **VACÍO** (0 tareas).
* `PPP > Secrets`: la config real es `/etc/Risp-ppp-secrets.json` (**EN USO**,
  `ppp.rs`) + `/etc/ppp/chap-secrets`.
* `PPP > Active` sigue leyendo `/var/run/radattr.pppN` y `/var/run/ppp-mac-pppN`.
* RADIUS: hub remoto 161.97.67.63 (no hay FreeRADIUS local). `:8080` nunca existio
  (admin `:8081`, portal `:80`).

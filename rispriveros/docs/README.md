# Risp — Documentation

> Gestor ISP written in Rust (axum + tokio) for Alpine Linux.
> Estado verificado 2026-09-26: runlevel `default` (acpid crond dnsmasq local
> ntpd sshd unbound) y cron SIN tareas (0); 88 rutas (75 `/api/`); dnsmasq solo DHCP
> (`port=0`, `:67/udp`), unbound `:53`; portal `:80`, admin `:8081`, WG `51820/udp`.

## Contents

| Document | Description |
|---|---|
| [Architecture](architecture.md) | System overview, ports, processes, data flow |
| [Backend](backend.md) | Rust modules, handlers, RADIUS integration, config files |
| [Frontend](frontend.md) | SPA structure, dock navigation, pages, components |
| [Hotspot](hotspot.md) | Complete hotspot flow, session lifecycle, scenarios |
| [PPPoE](pppoe.md) | PPPoE server, RADIUS auth, pool, watchdog zombie, flujo conexión |
| [RADIUS](radius.md) | PPP contra el hub RADIUS, atributos, VSAs, anti-zombies, pitfalls |
| [Network](network.md) | nftables rules, MWAN, QoS tc HTB, interfaces |
| [Risp](Risp-ALPINE.md) | Arquitectura NAS RADIUS en Alpine (hub externo) |
| [GUIA-SISTEMA](GUIA-SISTEMA.md) | ★ Guía de entrada (paquetes, configs, lógica hotspot por escenarios) |
| [ADFILTRO](ADFILTRO.md) | ★ AdFiltro (IP → AdFiltro): filtrado DNS nativo, estados, API, lógica de aplicación y UI |
| [Revision-risp](../Revision-risp.md) | ★ Documento VIVO: estado verificado por componente, hallazgos H1–H34 y limpiezas (§15, §20) |
| [REALIDAD-ALPINE-2026-09-25](REALIDAD-ALPINE-2026-09-25.md) | Snapshot de la realidad del sistema (solo lectura) que se usó para sincronizar el repo |
| [ARRANQUE-Risp](ARRANQUE-Risp.md) | Arranque de sesión: estado actual + reglas (leer primero) |
| [panel-pages-map](panel-pages-map.md) | Mapa panel → página → handler → config |
| [hotspot-connection-logic](hotspot-connection-logic.md) | Flujo de conexión del hotspot (escenarios) |
| [coa](coa.md) | CoA / desconexión remota (UDP 3799 + poll) |
| [SPEEDTEST-WANS](SPEEDTEST-WANS.md) | Speedtest por WAN (API + CLI Ookla) |
| [WIREGUARD-REVISION](WIREGUARD-REVISION.md) | Revisión WireGuard + panel |
| [MEMENTO](../MEMENTO.md) | Resumen operativo (menús, red, nftables, MWAN, workflow) |
| Config examples | [hotspot-server.json](config-examples/hotspot-server.json), [mwan.json](config-examples/mwan.json), [ppp-radius.json](config-examples/ppp-radius.json) |

## Quick Reference

- **Admin UI**: `http://10.7.0.16:8081/`
- **Hotspot portal**: `http://10.7.0.16/` (:80)
- **RADIUS server**: `161.97.67.63:1812` (auth), `:1813` (acct)
- **Secret**: propio del sistema (en `/etc/Risp/*.json`, 0600) — **no** es `CAMBIAME`
- **Hotspot gateway**: `192.168.10.1` (br0 — bridge eth2+eth3)
- **PPPoE gateway**: `192.168.20.1` (br0.881 — VLAN 881 sobre bridge)
- **Management**: `10.7.0.0/24` (WireGuard wg1; wg0 deshabilitada)
- **DNS**: unbound `:53` · **En escucha**: `:22 :53 :67/udp :80 :8081 :51821/udp` (actualizado 2026-09-26)

## Architecture Overview

```
┌─────────────────────────────────────────────────────┐
│                  Alpine Linux (10.7.0.16)             │
│                                                     │
│  ┌──────────┐  ┌──────────┐  ┌──────────────────┐  │
│  │  Risp  │  │  pppoe-  │  │  nftables / tc   │  │
│  │  (Rust)   │  │  server  │  │  (kernel)        │  │
│  │  :80      │  │  br0.881│  │                  │  │
│  │  :8081    │  │          │  │  hotspot table    │  │
│  └────┬─────┘  └────┬─────┘  └──────────────────┘  │
│       │             │                               │
│       │   RADIUS    │                               │
│       └─────┬───────┘                               │
│             │                                       │
│   161.97.67.63:1812/1813                            │
└─────────────────────────────────────────────────────┘
```

## Runtime Config Files (`/etc/Risp/`)

| File | Purpose |
|---|---|
| `hotspot-server.json` | Hotspot interface, RADIUS credentials, idle/rate, CoA |
| `hotspot-sessions.json` | Sesiones activas (persistencia) |
| `hotspot-cookies.json` | Cookies server-side (auto-reconexion) |
| `ppp-radius.json` | PPPoE RADIUS (nas, pool) |
| `mwan.json` | Multi-WAN interfaces and routing tables |
| `bypass-ips.json` | 7 entradas: IPs/puertos sin autenticar (Omada, UniFi, Omada cloud, Wikipedia) |
| `ip-bindings.json` | Bypass IP+MAC fijos |
| `radius-servers.json` | Servidores RADIUS (1 entrada `radius-main`) |
| `adblock.json` | AdFiltro: filtrado DNS nativo (unbound **views**) solo para hotspot+PPPoE; listas (AdAway 6 540 activa), whitelist/blacklist, estados `opcional`/`forzado`/`off`, DNS públicos, auto-update 168 h. Detalle: [ADFILTRO](ADFILTRO.md) |
| `speedtest-history.json` | Historial de speedtests |
| `wg-peers-<n>.json` | Peers WireGuard por interfaz (incluye `enabled`) |
| `remote.json` | Acceso remoto `/ip/remote`: `{ip, port}` del DNAT 8082 |

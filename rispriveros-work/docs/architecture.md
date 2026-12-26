# Architecture

## Processes

| Process | PID file | Ports | Purpose |
|---|---|---|---|
| `Risp` | none | 80, 8081 | Main daemon: hotspot portal + admin SPA + API |
| `pppoe-server` | none | br0.881 (L2) | PPPoE discovery and session management (VLAN 881 sobre bridge br0) |
| `pppd` (xN) | none | pppN | One per active PPPoE client |

## Ports

| Port | Service | Protocol | Description |
|---|---|---|---|
| 22 | sshd | TCP | Administracion (OpenRC `sshd`) |
| 53 | unbound | TCP+UDP | Resolutor DNS de clientes (habilitado 2026-09-25) |
| 80 | Hotspot portal | HTTP | Login, status, redirect for captive portal |
| 8081 | Admin SPA + API | HTTP | Management UI and REST API |
| 51821 | WireGuard wg1 | UDP | Management VPN (10.7.0.0/24 -> hub 161.97.67.63:51820) |
| 1812 | RADIUS auth | UDP | Saliente hacia 161.97.67.63 (no escucha local) |
| 1813 | RADIUS acct | UDP | Saliente (start, interim, stop) |

> dnsmasq solo DHCP (`port=0`, `:67/udp` en br0); unbound es el único
> resolutor DNS (`:53`). (actualizado 2026-09-26)

## Runlevel / Services (Alpine, verificado 2026-09-26)

Runlevel `default`: `acpid crond dnsmasq local ntpd sshd unbound`.
Risp NO es servicio OpenRC: lo lanza `/etc/local.d/Risp-red.start` al boot.
El cron está vacío (0 tareas): el watchdog externo se retiró el 2026-09-25 por
decisión del operador → hoy no hay recuperación automática si Risp muere.
El PPP master lo relanza `pppoe_restart_native` (sin servicio OpenRC `pppoe` en el runlevel).
OJO: SI existen los init scripts `/etc/init.d/pppd` y `/etc/init.d/rp-pppoe` (y `wg-quick`),
pero NINGUNO esta en el runlevel default: el master PPPoE lo arranca Risp.

## Data Flow

```
User Browser                    Alpine                        RADIUS Server
    │                             │                              │
    │── HTTP GET (port 80) ──────►│                              │
    │                             │── Access-Request ───────────►│
    │                             │◄── Access-Accept/Reject ─────│
    │◄── login page / alogin ─────│                              │
    │                             │                              │
    │── HTTPS / HTTP ────────────►│                              │
    │                             │  nftables bypass check       │
    │                             │  (ip saddr . ether saddr)    │
    │◄── internet ────────────────│                              │
    │                             │                              │
    │                             │  Each 60s:                   │
    │                             │── Accounting-Request ───────►│
    │                             │── Access-Request (re-auth) ─►│
    │                             │◄── Access-Accept / Reject ───│
```

## Session Store

In-memory `HashMap<String, HotspotSession>` keyed por **IP del cliente**
(`hotspot-sessions.json` usa claves `"192.168.10.x"`); la MAC se guarda dentro de la
sesion y en la cookie `hs_session` = base64(user:mac):

```rust
HashMap {
    "192.168.10.100" => HotspotSession {
        username: "MAX",
        password: "xxx",       // stored in cookie entry
        client_ip: "192.168.10.100",
        client_mac: "aa:bb:cc:dd:ee:ff",
        session_id: "Risp-MAX-1234567890",
        start: 1785390000,
        speed_up: "1M",
        speed_down: "4M",
        rx_bytes: 512712,
        tx_bytes: 17150251,
        idle_timeout: 3600,
        last_active: 1785390060,
    },
    ...
}
```

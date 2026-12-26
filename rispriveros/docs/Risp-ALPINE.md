# Risp — NAS RADIUS Alpine (estado REAL del sistema)

> Documento de referencia 2026-08-08; actualizado 2026-09-26 con el estado
> verificado en producción (Alpine 10.7.0.16). **El sistema ES un NAS RADIUS**: Risp actúa como Network
> Access Server que autentica TODOS los accesos contra el hub RADIUS remoto
> (161.97.67.63, FreeRADIUS 3 + daloRADIUS). No hay autenticación ni RADIUS local.

## Arquitectura (visión general)

```
                    FreeRADIUS 3 + daloRADIUS (161.97.67.63)
                    auth :1812  acct :1813  |  CoA poll HTTP :80
                          ^            ^             ^
                          |            |             |
  +-----------------------|------------|-------------|-------------------+
  |  ALPINE 10.7.0.16 = NAS RADIUS (Risp)                            |
  |                                                                     |
  |  HOTSPOT WiFi (br0 .10.0/24)          PPPoE (br0.881 .20.0/24)      |
  |  Risp = cliente RADIUS                pppd + radius.so + radattr.so |
  |  portal captivo :80                   conf /etc/radiusclient/       |
  |  Auth: Access-Request -> :1812        Auth: pppd -> :1812           |
  |  Acct: Interim -> :1813               VSAs -> QoS tc (ip-up)        |
  |  CoA: poll sessions.php               IPs fijas por Framed-IP       |
  +---------------------------------------------------------------------+
  |  DNS local: unbound :53   DHCP: dnsmasq SOLO DHCP (port=0, br0)     |
  |  Gestión: wg1 10.7.0.16/32 (VPN) + API admin :8081 (WG/LAN)          |
  |  WANs: eth0 (.2.102) + eth1 (.3.105) con MWAN 50/50 (numgen)        |
  +---------------------------------------------------------------------+
```

## Componentes reales (verificados 2026-09-25)

| Componente | PID/puerto | Rol |
|---|---|---|
| Risp (Rust) | pid 430 (variable) / :80 :8081 | Portal hotspot, API admin, RADIUS client, CoA poll, MWAN |
| pppoe-server | pid 3408 (variable) / br0.881 | Terminador PPPoE, `-I br0.881 -N 101 -m 1412 -q /usr/sbin/pppd -L 192.168.20.1 -R 192.168.20.100` (pool .100-.200) |
| pppd (x32) | por sesión | MSCHAPv2 + plugin radius.so + radattr.so |
| unbound | :53 | Resolver DNS local (hotspot + LAN), runlevel `default` |
| dnsmasq | `port=0` | SOLO DHCP br0 (rango .10.2-.245, 5h), sin DNS |
| wg1 | kernel / 51821 | Túnel de gestión 10.7.0.16/32 -> 161.97.67.63:51820 (PSK, AllowedIPs 10.7.0.0/24, fwmark 0x1) |
| wg0 | — | DESHABILITADA (dummy 10.8.0.3/24, conf sin peer) |
| nft | kernel | tabla `hotspot` + tabla `mwan` |

## Configs REALES /etc/Risp (2026-09-26)

### hotspot-server.json
```json
{
  "iface": "br0",
  "gw": "192.168.10.1",
  "html_dir": "/root/Risp/static/hotspot",
  "idle_timeout": 600,
  "shared_users": 1,
  "rate_limit": "1M/2M 2M/3M",
  "radius": "161.97.67.63:1812",
  "radius_secret": "***",
  "coa_enabled": true,
  "coa_mode": "poll",
  "coa_poll_url": "http://161.97.67.63/zpot-coa/sessions.php?secret=***"
}
```
Notas: `radius_secret` y `coa_poll_url` se muestran enmascarados ("***") vía
GET /api/hotspot/config. El `rate_limit` es el fallback; las sesiones activas
usan la VSA del hub RADIUS (ej. 5M/7M). Config UNO — no hay profiles.
La ruta `zpot-coa` de `coa_poll_url` es un identificador heredado EN USO (no
renombrar). (actualizado 2026-09-25)

### ppp-radius.json
```json
{
  "enabled": true,
  "server_name": "radius-main",
  "nas_identifier": "Risp",
  "nas_ip": "192.168.20.1",
  "fallback_local": false,
  "accounting": false,
  "pool_start": "192.168.20.100",
  "pool_end": "192.168.20.200",
  "dns1": "192.168.20.1",
  "dns2": ""
}
```
Notas: `fallback_local=false` → pppd SOLO RADIUS (requerido: MSCHAPv2).
`accounting=false` → el NAS NO manda accounting PPP (el de hotspot sí va a
:1813). `nas_ip` = IP de la subred PPPoE (Atributo NAS-IP-Address).

### radius-servers.json
REAL (2026-09-25): 1 entrada `radius-main`, type auth, ip 161.97.67.63,
authPort 1812, acctPort 1813, timeout 6, retries 2, status up. (Antes, en
2026-08, estaba vacío y radius.rs caía al `get_default_auth_server()`
hardcodeado.)

### mwan.json
```json
{
  "mode": "round-robin",
  "distribution": "50/50",
  "wg_iface": "wg1",
  "probe": {"enabled": true, "interval_s": 30, "fail_n": 2, "ok_n": 1, "extra_target": ""},
  "wans": {
    "wan1": {"iface": "eth0", "ip": "192.168.2.102", "gateway": "192.168.2.1", "table": 10, "mark": 1, "priority": 0, "weight": 1, "probe_target": ""},
    "wan2": {"iface": "eth1", "ip": "192.168.3.105", "gateway": "192.168.3.1", "table": 20, "mark": 2, "priority": 0, "weight": 1, "probe_target": ""}
  }
}
```
REAL (2026-09-25): `status` NO esta en el JSON (la detección es por sonda
`probe`: interval_s 30, fail_n 2, ok_n 1). Reparto nft real:
`numgen random mod 100 map { 0-49 : 0x1, 50-99 : 0x2 }` (0x1 = wan1/eth0,
0x2 = wan2/eth1). ip rules 1401 → tabla wan1, 1402 → tabla wan2.

## Configs reales de RADIUS del NAS (pppd)

### /etc/radiusclient/radiusclient.conf (NOTA: NO es radiusclient-ng)
```
auth_order     radius
authserver     161.97.67.63:1812
acctserver     161.97.67.63:1813
servers        /etc/radiusclient/servers
dictionary     /etc/radiusclient/dictionary
nas_identifier Risp
radius_timeout 6
radius_retries 2
```
`auth_order radius` (sin local) confirma el modo NAS RADIUS puro.
El dictionary define la VSA Mikrotik (oui 14988, attr 8, string) usada para
Mikrotik-Rate-Limit → QoS.

### /etc/ppp/pppoe-server-options
```
require-mschap-v2
lcp-echo-interval 5
lcp-echo-failure 3
ms-dns 192.168.20.1
plugin radius.so
plugin radattr.so
```

### Flujo QoS (PPP)
1. pppd autentica contra el hub RADIUS; radattr.so escribe /var/run/radattr.pppN
2. ip-up (real) guarda MAC del peer y POST /api/ppp/qos/radius (curl --max-time 5)
3. Risp lee la VSA `Mikrotik-Rate-Limit` (formato `up/down ceil_up/ceil_down`,
   ej. `1M/4M 2M/5M`) y aplica tc: DOWN en pppN (clase 1:1048 rate 4M/ceil 5M),
   UP en ifb_pppN (1:1049 rate 1M/ceil 2M) + filtro u32 por IP
4. ip-down: POST /api/ppp/qos/cleanup + `ip link delete dev pppN` (anti-zombie)

## Flujo auth/acct

### Hotspot (Risp = cliente RADIUS)
- Cliente WiFi → DHCP (dnsmasq) → portal captivo (redirect :80) → login.html
- POST login → Access-Request a 161.97.67.63:1812 (secret compartido)
- Accept → inserta IP+MAC en set `hotspot_auth` (nft, timeout 1d) → navega
- Accounting interim a :1813 (radacct por IP origen)
- Desconexión: idle_timeout 600s controla; CoA en modo poll consulta
  sessions.php?secret=*** cada N segundos y expulsa sesiones que ya no están

### PPPoE (pppd + plugin radius.so)
- CPE → pppoe-server (br0.881) → pppd → MSCHAPv2 → Access-Request :1812
- Accept con Framed-IP-Address → ip-up reemplaza la IP del pool (.100-.200)
  por la fija del RADIUS y aplica QoS
- Accounting PPP: OFF (decidido — el portal hotspot sí acctea)

## Redes (REAL, /etc/network/interfaces 2026-09-25)
- eth0 192.168.2.102/24 (wan1, gw 192.168.2.1)
- eth1 192.168.3.105/24 (wan2, sin gateway en interfaces; gw .3.1 en tabla wan2)
- eth2/eth3 `inet manual` (sin IP; miembros del bridge)
- br0 192.168.10.1/24 (hotspot; bridge_ports eth2 eth3; dnsmasq DHCP .10.2-.245; unbound :53)
- br0.881 192.168.20.1/24 (PPPoE; VLAN 881 sobre br0)
- wg1 10.7.0.16/32 (gestion VPN, peer hub 161.97.67.63:51820, PSK, AllowedIPs 10.7.0.0/24,
  PersistentKeepalive 25); wg0 deshabilitada (dummy 10.8.0.3/24)
- ip rules: 1401 fwmark 0x1 → tabla wan1 (`default via 192.168.2.1 dev eth0`),
  1402 fwmark 0x2 → tabla wan2 (`default via 192.168.3.1 dev eth1`)

## nft — reglas clave

### tabla inet hotspot
- set `hotspot_auth` timeout 1d (concat IP.MAC = clave de sesion)
- prerouting: br0 dport 8081 drop; br0 no-auth → tcp 80 redirect (portal);
  br0 auth (IP+MAC en set) → return
- postrouting: oif eth1/eth0 masquerade (salida)
- forward: aislamiento br0↔br0 drop; br0→{10.7.0.0/24, .20.0/24} drop;
  ppp*↔ppp* drop; DNS 53, DHCP 67/68, controladores UniFi/TPlink/Omada
  (18.213.142.156, 34.238.17.94, 44.193.125.236, 54.243.197.97) + RADIUS
  161.97.67.63 en el bypass IPs; 29810-29814, 8043/8088/8843, 3478,
  10001, 27001, NTP 123 permitidos
- input: 8081 solo {10.7.0.0/24, 192.168.2.0/23}; 80 solo {lo, br0} + literal `wg0`
  (hardcodeado; por wg1 el portal :80 NO responde — pendiente F4, el admin usa :8081)

### tabla inet mwan (REAL, 2026-09-25)
- prerouting: `iifname "wg*" ip daddr 10.7.0.0/24 accept`; `iifname { "wg*", "eth1" }
  tcp dport { 443, 8082 } return` (DNAT remoto a equipo local);
  `ct state new meta mark set numgen random mod 100 map { 0-49 : 0x1, 50-99 : 0x2 }`;
  `ct state new ct mark set meta mark`;
  `ct state established,related iif { eth0, eth1 } return`;
  `ct state established,related meta mark set ct mark`
- postrouting: `oif "eth0" meta mark 0x1 masquerade`; `oif "eth1" meta mark 0x2 masquerade`

## Puertos (en escucha, REAL 2026-09-25)
- 22 sshd
- 53 unbound (DNS, tcp+udp)
- 80 portal hotspot (restringido por nft)
- 8081 API admin (restringido WG/LAN)
- 51820/udp WireGuard
- dnsmasq NO escucha DNS (`port=0`); solo DHCP :67 en br0
- 1812/1813 salientes hacia el hub RADIUS (UDP, del NAS)
- 8082 -> <IP>:<puerto> DNAT remoto (/ip/remote; puerto destino configurable, 443 solo si
  puerto 80; estado /etc/Risp/remote.json; iifname { wg*, eth1 }) — verificado 2026-12-16

## Runlevel / arranque (REAL 2026-09-26)

Runlevel `default`: `acpid crond dnsmasq local ntpd sshd unbound`.
NO hay servicio OpenRC `Risp`, `nftables` ni `wg-quick` (`wg-quick` existe
pero está stopped). El cron está vacío: sin recuperación automática.

```
/etc/local.d/Risp-red.start      # boot: interfaces + ip_forward + Risp + pppoe-server
# watchdog externo RETIRADO 2026-09-25 (sin recuperacion automatica — Revision-risp.md H20)
```
- PPP: el master lo relanza `ppp::pppoe_restart_native` (sin servicio OpenRC).
- wg1: sube por su stanza de `/etc/network/interfaces` (servicio `networking`),
  no por `wg-quick`.

## Verificación rápida (checklist NAS RADIUS)
1. `ss -tlnp | grep -E ":80 |:8081 "` → Risp activo
2. `nslookup google.com 127.0.0.1` → unbound OK
3. `cat /etc/radiusclient/radiusclient.conf` → auth_order radius, server .63:1812
4. `grep -c peer /proc/net/dev` o `ip -br addr | grep -c ppp` → sesiones PPPoE
5. `nft list table inet hotspot | grep -c hotspot_auth` → clientes auth
6. `nft list table inet mwan` → reglas MWAN presentes
7. `wg show wg1 | grep handshake` → túnel gestión fresco

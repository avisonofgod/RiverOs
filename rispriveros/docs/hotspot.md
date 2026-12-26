# Hotspot — (actualizado 2026-09-26)

## Complete Session Lifecycle

### 1. User connects to WiFi

```
User connects WiFi → DHCP → gets IP (192.168.10.x)
     ↓
nftables: iif br0 ip saddr . ether saddr @hotspot_auth
     ↓
NO match → HTTP 80 redirect to portal
     ↓
Browser shows login page
```

### 2. Authentication

```
User enters username/password → POST /api/hotspot/portal/auth
     ↓
radius_auth(RADIUS, secret, username, password)
     ↓
Access-Accept:
  Mikrotik-Rate-Limit="1M/4M 2M/5M"  (o "512K/1M 1M/2M" segun voucher)
  Reply-Message, Framed-IP, etc.
  NOTA: Idle-Timeout (attr 28) SI se parsea (`parse_radius_attrs`, case 28) y
  `portal_auth` lo usa; si RADIUS no lo manda, idle_timeout = 600 s del local.
     ↓
1. HotspotSession created (session_store, keyed by IP)
2. nft: add element { IP . MAC timeout 24h }
   → cleanup stale elements with same IP first
3. tc: QoS applied (HTB classes + filters)
4. Accounting-Start sent to RADIUS
5. spawn_interim_global() (interim + re-auth + idle, loop 60s)
6. Cookie saved (base64(username:mac) — sin password)
     ↓
User redirected to alogin.html → internet access
```

### 3. Active Session (60s loop)

```rust
loop {
    sleep(60s);  // primer interim a los 60s reales

    // 1. Read TC counters
    let rx = read_tc_bytes(iface, down_minor);
    let tx = read_tc_bytes(&format!("ifb_{}", iface), up_minor);

    // 2. Send Accounting-Request (Interim-Update)
    send_accounting(rad_srv, rad_sec, username, ip, 3, session_id, time, rx, tx, 0);

    // 3. Idle timeout check (if idle_timeout > 0)
    if now - last_active >= idle_timeout {
        session_disconnect_internal(terminate_cause=4);  // Idle-Timeout
        break;
    }

    // 4. Re-auth with RADIUS
    match find_password_for_username(&username) {
        Some(password) => {
            let reauth = radius_auth(&rad_srv, &rad_sec, &username, &password).await;
            if reauth.rejected {
                session_disconnect_internal(terminate_cause=5);  // Session-Timeout (saldo agotado)
                break;
            }
        }
        None => {
            session_disconnect_internal(terminate_cause=6);  // Cookie expirada
            break;
        }
    }
}
```

### 4. Disconnection

```rust
session_disconnect_internal(ip, rad_srv, rad_sec, iface, terminate_cause):
  1. nft: delete element { IP . MAC }        ← remove bypass
  2. tc: delete filters + classes             ← remove QoS
  3. send_accounting(Stop, terminate_cause)   ← final accounting
  4. conntrack -D -s IP                       ← flush connections
  5. session_store.remove(ip)                 ← remove from HashMap
  (la cookie server-side NO se borra en disconnect interno — 2026-08-02)
```

## Scenarios

### Scenario A: Normal user, active browsing

```
T=0:   Login → session created, nft bypass, QoS, acct start
T=60s: interim: acct + re-auth → Access-Accept (saldo OK)
T=120s: traffic detected → last_active updated
  ... (continues every 60s)
T=23h: cookie expires (7d window, not reached in 1 session)
T=saldo agota: re-auth → Access-Reject → [REAUTH] desconectando
```

### Scenario B: User leaves (idle timeout)

```
T=0:   Login
T=30m: User closes WiFi, last_active = T+30m
T=60m: no traffic → now - last_active = 30m
T=90m: no traffic → 60m idle
  ...
T=idle_timeout (600s=10min):
  [IDLE-TIMEOUT] desconectando (terminate_cause=4)
  Cookie preserved
```

### Scenario C: User returns after idle

```
T=0:   Idle timeout disconnected user (cookie alive)
T=2h:  User reconnects WiFi → new IP (or same)
       HTTP 80 → nft: no match → REDIRECT portal
       Browser has cookie hs_session
       Cookie re-auth → RADIUS Access-Accept
       New session created (same user, new IP)
       User navigates directly (no manual login)
```

### Scenario D: IP reassigned to different user

```
T=0:   User A (IP=100, MAC=AA) active
T=1h:  User A leaves, session alive
T=2h:  User B connects, DHCP gives IP=100 (MAC=BB)
       nft: ip saddr 100 . ether saddr BB → NO match → portal
       User B logs in (or cookie):
         1. nft cleanup: delete 100 . AA (stale)
         2. nft add: 100 . BB timeout 24h
         3. session_store: User B overwrites User A
T=4h:  User A returns, DHCP gives different IP → portal → cookie login
```

### Scenario E: RADIUS timeout (no false disconnect)

```
T=0:   User active
T=60s: re-auth → RADIUS timeout (3s, no response)
       radius_auth() returns rejected=false
       → NO disconnect, session continues
T=120s: re-auth → Access-Accept (RADIUS recovered)
```

### Scenario F: Cookie expires (7 days)

```
Day 1:  User logs in → cookie saved (expires in 7d)
Day 2-5: OK
Day 7:  Cookie expires → find_password_for_username() returns None
        [REAUTH] user no tiene cookie valida, expulsando
        Session terminated (terminate_cause=6)
```

## Bypass IPs — UniFi/Omada + acceso libre

UNA sola lista `/etc/Risp/bypass-ips.json` gestionada por API/UI (tab
"Bypass IPs" en /hotspot). Formato por entrada:
`{nombre, ip, dhcp_option:""|138|43, puertos_tcp, puertos_udp, comment}`

Las APs necesitan acceso a sus controladores **sin autenticar** para
poder enlazarse y actualizarse. Reglas generadas por `apply_bypass()`
con comment `Risp-bypass` en la forward chain ANTES del drop:

- **Sin puertos** -> `iif IFACE ip daddr IP accept` (cualquier puerto,
  ej: Omada cloud, Wikipedia si fuera todo)
- **Con puertos** -> `iif IFACE tcp/udp dport { SET } accept`
- **dhcp_option** -> linea en /etc/dnsmasq.conf marcada `# Risp-bypass`

### Puertos tipicos por controlador

| Puerto | Protocolo | Servicio |
|---|---|---|
| 29810-29814 | TCP/UDP | Omada Management/Discovery |
| 8088, 8043, 8843 | TCP | Omada Portal HTTP/HTTPS/Guest |
| 27001 | UDP | Omada Discovery broadcast |
| 3478 | UDP | UniFi STUN |
| 10001 | UDP | UniFi Discovery |
| 8080, 8443 | TCP | UniFi inform (controlador) |
| 123 | UDP | NTP (sincronizacion hora APs) |

CONFIG REAL 2026-09-26 (verificado): `/etc/Risp/bypass-ips.json` tiene **7 entradas**:
- Omada principal (161.97.67.63, `dhcp_option 138`, tcp `29810-29814,8043,8088,8843`,
  udp `29810-29814,27001,123`)
- UniFi principal (161.97.67.63, `dhcp_option 43`, tcp `8080,8443`, udp `3478,10001`)
- Omada cloud (44.193.125.236, 18.213.142.156, 34.238.17.94, 54.243.197.97)
- Wikipedia (208.80.154.224, tcp `80,443`)

Las entradas con `dhcp_option` generan 2 líneas `dhcp-option` (138 y 43) en
`/etc/dnsmasq.conf`, marcadas `# Risp-bypass`.

### DHCP Option 43/138 — Discovery Controladores (UniFi/Omada)

Las APs necesitan saber la IP del controlador via DHCP para saber a
donde conectarse. FIX 2026-08-15: iface migrado eth3 -> br0.

Toda la gestión es por la lista única (`/etc/Risp/bypass-ips.json`, tab
**Bypass IPs**), con reglas nft comment `Risp-bypass` y lineas en
/etc/dnsmasq.conf marcadas `# Risp-bypass`:

```text
dhcp-option=br0,138,161.97.67.63 # Risp-bypass   (Omada — IP directa)
dhcp-option=br0,43,01:04:a1:61:43:3f # Risp-bypass (UniFi — hex TLV)
```

El option 43 es hex TLV obligatorio: `01:04` = sub-option 1 len 4,
`a1:61:43:3f` = 161.97.67.63 (calculado automatico). NO acepta IP
directa (el AP UniFi no interpreta 4 bytes crudos).

REAL 2026-09-26 (verificado):
- El set real de la tabla `inet hotspot` es **solo `hotspot_auth`** (timeout 1d);
  no hay set aparte para controladores y el tab "Controladores" ya NO existe.
- La lista real `bypass-ips.json` tiene 7 entradas (Omada y UniFi principales en
  161.97.67.63 con `dhcp_option` 138 y 43 → 2 líneas en dnsmasq, `# Risp-bypass`).
- Rutas de API: `/api/hotspot/walled-garden` queda solo como wrapper de
  compatibilidad; los endpoints viejos de borrado/controladores se ELIMINARON
  (2026-09-22, huérfanos).

### Verificacion

```bash
# Ver reglas aplicadas
nft list chain inet hotspot forward | grep -E 'Risp-bypass|29810|27001|3478|10001|123'

# Ver APs Omada conectadas
cat /var/lib/misc/dnsmasq.leases | grep -iE 'eap|tp-link|omada'

# Ver trafico hacia controlador
timeout 10 tcpdump -i any -n 'host 161.97.67.63'
```

## nftables Rules

### Set

```nft
table inet hotspot {
    set hotspot_auth {
        type ipv4_addr . ether_addr
        flags timeout
        timeout 24h
    }
}
```

### Prerouting (NAT)

```nft
chain prerouting {
    type nat hook prerouting priority dstnat; policy accept;
    iif "br0" tcp dport 8081 drop
    iif "br0" ip saddr . ether saddr @hotspot_auth return
    iif "br0" tcp dport 80 redirect
}
```

### Forward (Filter)

```nft
chain forward {
    type filter hook forward priority filter; policy accept;
    iif "br0" udp dport { 67, 68 } accept              # DHCP
    iif "br0" udp dport 53 accept                      # DNS
    iif "br0" tcp dport 53 accept                      # DNS
    iif "br0" tcp dport 80 accept                      # Portal
    iif "br0" oif "br0" drop                           # Isolation
    iif "br0" ip daddr { 10.7.0.0/24, 192.168.20.0/24 } drop
    iif "br0" ip saddr . ether saddr @hotspot_auth accept
    iif "br0" drop                                     # No-auth drop
}
```

> FIX 2026-08-15: todas las reglas hotspot usan `iif "br0"` (antes eth3).
> El iface se toma de `/etc/Risp/hotspot-server.json` (`iface: "br0"`), no
> hardcodeado — cambiar el campo iface del server regenera el firewall.

### Postrouting (NAT)

```nft
chain postrouting {
    type nat hook postrouting priority srcnat; policy accept;
    oif "eth0" masquerade
    oif "eth1" masquerade
}
```

## QoS (tc HTB)

- Interfaz del hotspot (br0): qdisc `1:` con clase raíz `1:1` 100Mbit
- Una clase HTB por IP: `1:{1000 + octeto*2}` (down) y `1:{1000 + octeto*2 + 1}` (up)
- IFB `ifb_br0` para el shaping de subida
- Rate = garantía, Ceil = máximo (ambos de la VSA: `rate_up/rate_down ceil_up/ceil_down`)
- Filtros `u32` `match ip dst` (down) / `match ip src` (up), del+add por IP con
  `prio 100+octeto` (FIX 2026-08-02 — el replace colapsaba a 1 filtro; ver
  references/qos-radius-2026-08-02.md)

Nota: la hoja v2 verificó el HTB en vivo sobre `ifb_pppN` (PPPoE); el tc del hotspot
(br0/ifb_br0) no fue re-verificado el 2026-09-26.

## Configuración actual (2026-08-02) — referencia para import/export

### `/etc/Risp/hotspot-server.json` (REAL 2026-09-26, 0600 root)
```json
{
  "iface": "br0", "gw": "192.168.10.1",
  "html_dir": "/root/Risp/static/hotspot", "idle_timeout": 600,
  "shared_users": 1, "rate_limit": "1M/2M 2M/3M",
  "radius": "161.97.67.63:1812",
  "coa_enabled": true, "coa_mode": "poll",
  "coa_poll_url": "http://161.97.67.63/zpot-coa/sessions.php?secret=<real>"
}
```
NOTA: profiles ELIMINADOS del producto (2026-08-12); server.json es la unica
config (idle/shared/radius). `iface` = br0 desde 2026-08-15. El secret real vive
SOLO en este archivo (0600) — NO versionar. Ruta `/zpot-coa/`: identificador
heredado EN USO (no renombrar sin migrar el endpoint del hub).
`coa_mode` real = `poll` (el default del codigo es `udp`).

### `/etc/Risp/hotspot-profiles.json`
```json
[{ "name": "default", "login_by": "http-pap,mac-cookie",
   "idle_timeout": 600, "shared_users": 1,
   "rate_limit": "1M/2M 2M/3M", "cookie_timeout": "7d" }]
```
NOTA (2026-08-12): profiles ELIMINADO del producto — este archivo es
referencia histórica, ya no se lee.

### `bypass-ips.json` es la ÚNICA lista de bypass
Hoy TODO va por `/etc/Risp/bypass-ips.json` (sección Bypass IPs). `pools.json` fue
ELIMINADO (el pool real se guarda en /etc/dnsmasq.conf). Las reglas de
bypass/ip-bindings SÍ se re-aplican al boot (`init_hotspot_nft()` →
`apply_bypass`/`apply_wg_rules`/`apply_ib_rules`).

### nftables real — `nft list table inet hotspot` (2026-09-26)
- set `hotspot_auth` (ipv4_addr . ether_addr, timeout 1d) — clientes autenticados.
  Es el ÚNICO set de la tabla.
- prerouting: `iif br0 tcp dport 8081 drop`; `@hotspot_auth return`; `tcp dport 80 redirect`
- forward: DHCP 67/68, DNS 53, HTTP 80, reglas `Risp-bypass` (Omada 29810-29814,
  8043/8088/8843, 27001, 123), isolation `oif br0 drop`,
  drop 10.7.0.0/24+192.168.20.0/24, drop ppp*↔ppp*; no-auth drop
- postrouting: `oif eth0 masquerade`, `oif eth1 masquerade`

### dnsmasq (SOLO DHCP) — `/etc/dnsmasq.conf` (generado por Risp)
`port=0` (SIN DNS, SOLO DHCP) desde 2026-09-25;
el DNS de clientes lo sirve **unbound:53**. Resto real: `dhcp-authoritative`,
`interface=br0`, `bind-interfaces`, `no-resolv`,
`dhcp-range=interface:br0,192.168.10.2,192.168.10.245,5h`,
`dhcp-option=br0,option:dns-server,192.168.10.1` + las 2 líneas `# Risp-bypass`
(option 138 y 43). Respaldo del cambio: `/etc/dnsmasq.conf.bak-h14-20260925`;
además `/etc/dnsmasq.d/zz-Risp-pools.conf` (no verificado en la hoja v2). El pool
se configura en /ip/pools.

### Interfaces y servicios
eth0=192.168.2.102/24 (WAN1), eth1=192.168.3.105/24 (WAN2), br0=192.168.10.1/24
(hotspot, bridge eth2+eth3), br0.881=192.168.20.1/24 (PPPoE VLAN sobre bridge),
eth2/eth3=ports del bridge sin IP, wg1=10.7.0.16 (wg0 deshabilitada). eth3.30 ELIMINADA (2026-08-15,
conflicto IP 192.168.30.1 con eth2). eth3.881 reemplazada por br0.881.
Servicios: dnsmasq+unbound (started), pppoe-server (toggle en PPP→Server; arranca
con Risp via /etc/local.d/Risp-red.start — ver pppoe.md), Risp (:80 portal,
:8081 admin).
Paquetes: nftables, dnsmasq, unbound, radiusclient + radclient (dictionary
Mikrotik — ver pppoe.md; el NAS NO corre radiusd ni servidor RADIUS local),
iproute2, ppp+pppoe, bridge-utils. accel-ppp ELIMINADO 2026-08-02.

### Portal (frontend) — `static/hotspot/`
alogin.html, login.html, logout.html, status.html,
md5.js + css/ + js/. Admin: SPA app.js (Server, Cookies,
Active, Logs, Bypass IPs, IP Bindings).

### Hub RADIUS (161.97.67.63:1812/1813)
Secret y credenciales: en el sistema (no versionados; `CAMBIAME` es placeholder de la doc). El hotspot autentica por HTTP-PAP
(http-pap) contra este hub; los vouchers hotspot (2YJD, 88TD...) reciben
Mikrotik-Rate-Limit en Access-Accept. PPP y hotspot comparten hub. El hub responde
auth pero **NO responde Accounting-Response (:1813)**, aunque registra las sesiones
(ver radius.md). En el NAS no hay radiusd ni servidor RADIUS local.

## Reconexión y hallazgos (2026-08-02) — estado en memoria

### Flujo de reconexión
1. **Auto-login por cookie** (escenario C): el browser trae `hs_session`
   (base64 user:mac) → portal_root valida contra las cookies
   server-side → RADIUS re-auth → sesión nueva (mismo flujo que login).
2. **Sin cookie / cookie inválida** → login.html con error.
3. **Tras reinicio de Risp** (FIX 2026-08-02): sesiones + cookies ahora se
   PERSISTEN en /etc/Risp/hotspot-sessions.json y hotspot-cookies.json y se
   reconstruyen al boot (incluido el re-agregado del bypass nft y el respawn
   de interim tasks). `/api/hotspot/active` vuelve a mostrar los clientes sin
   que re-logineen y el accounting/interim continúa con el mismo session_id.
   Las sesiones fantasma las expulsa el interim en el 1er ciclo.

### Hallazgos — TODOS RESUELTOS (49e9fc6, d9a7b89, 6cc1a4f)
1. ✅ **Cookie server-side en memoria** → persisten en
   `/etc/Risp/hotspot-cookies.json` (save en cada mutación + `load_cookies_from_disk()`
   al boot). Auto-login por cookie sobrevive reinicios de Risp.
2. ✅ **Sesiones no reconstruidas al boot** → persisten en
   `/etc/Risp/hotspot-sessions.json`; `restore_sessions_from_disk()` + `restore_and_spawn_interims()`
   las reconstruyen al boot y **respawnan los interim tasks**. NOTA: como
   `init_hotspot_nft()` borra/recrea la tabla (set vacío), el restore NO valida
   contra el set — re-agrega el bypass nft para cada sesión (add_bypass_nft).
   Las clases/filtros tc persisten en el kernel. Sesiones fantasma (cliente que
   se fue sin logout) las expulsa el interim en el 1er ciclo. Verificado:
   tras restart, 6 sesiones reconstruidas + active poblado + interim respawneado.
3. ✅ **Bypass IPs e IP-bindings no se re-aplicaban al boot** → AHORA
   `init_hotspot_nft()` llama `apply_wg_rules(load_wg())` + `apply_ib_rules(load_ib())`
   al arrancar. Además `cleanup_nft_by_comment()` borra reglas previas
   (`comment "Risp-wg"` / `"Risp-ib"`) antes de re-insertar → elimina las
   reglas huérfanas al borrar entradas. Verificado: regla Wikipedia presente
   tras reinicio.
4. ✅ **Idle-Timeout (attr 28) no se parseaba** → AHORA `parse_radius_attrs`
   tiene case 28; si RADIUS envía Idle-Timeout se usa (sino perfil local 600s).
   Verificado: clientes con idle 3600 (1h) y HTXD con 180 (voucher distinto).
5. ✅ **shared_users no se validaba** → AHORA `shared_users_reached()` se
   evalúa en portal_auth (login form) y en el re-auth por cookie de portal_root;
   si se alcanza el límite del perfil se sirve login con "Session limit reached"
   (traducción ya existente en login.html).
6. ✅ **portal_status sin username** mostraba la primera sesión del store →
   AHORA recibe `ConnectInfo(peer)` y busca la sesión del cliente que consulta.
7. ✅ **El borrado de entradas de bypass dejaba reglas huérfanas** → resuelto con
   cleanup_nft_by_comment (mismo fix que #3).
8. ✅ **get_mac_from_arp con neigh FAILED/INCOMPLETE** → AHORA busca en toda
   la tabla ARP de eth3 y reintenta tras 400ms; `add_bypass_nft` tiene guard
   si la MAC queda vacía (no agrega elemento inválido).

---

## Velocidad REAL por cliente en la tabla Activos (2026-09-13)

La tabla `Hotspot > Activos` tiene 2 columnas nuevas:
`Plan ↓rate/ceil ↑rate/ceil` (VSA RADIUS del cliente) y `Real ↓x ↑y Mbps`.

Fuente: los contadores tc de las clases del cliente (los mismos del accounting):
`br0` clase `1:<minor>` = bajada hacia el cliente; `ifb_br0` `1:<minor>` = subida.
`minor = 1000 + ultimo_octeto*2` (down) / `+1` (up).

Dos modos de medicion:

* **Tiempo real (⚡)**: `spawn_rt_sampler` lee cada `rt_sample_s` (config, default 2s)
  los contadores de `br0` + `ifb_br0` (2 procesos `tc`) y cachea bytes/s por clase.
  SOLO muestrea mientras la sub-pestaña Activos esta abierta: cada peticion a
  `/api/hotspot/active` sella un latido (`RT_LAST_HIT`); si pasan `rt_idle_s`
  (default 15s) sin latido el sampler se duerme -> **0 procesos tc** cuando nadie mira.
* **Interim (sin ⚡)**: valor del ciclo de 60s del accounting (delta de bytes/tiempo).

`GET /api/hotspot/active` devuelve por sesion: `username`, `ip`, `mac`, `uptime`,
`plan_up`, `plan_down`, `plan_up_ceil`, `plan_down_ceil`, `rx_mbps`, `tx_mbps`
(strings con 2 decimales), `rate_age` (segundos desde la medicion) y `rt`
(true = tiempo real, false = interim).

Config (Hotspot > Servidor): `rt_sample_s` (0 = desactivado) y `rt_idle_s`.

OJO al leer los numeros: el REAL puede SUPERAR el rate del plan porque HTB permite
llegar hasta el `ceil` (plan 1M/2M con real 1.5 Mbps es correcto; plan 2M/5M con 4.4).

Verificado 2026-09-13 contra deltas de tc independientes (1.42 vs 1.58 y 1.26 vs 1.40
Mbps en el mismo tramo) y el flag `rt` con/sin latido de la UI.

---

## Reautenticación por cookie (H25/H26, 2026-09-26)

**Formato**: la cookie del cliente es `hs_session = base64("<username>:<mac>")`, con la MAC en
notación `xx:xx:xx:xx:xx:xx`. TTL = 604 800 s (7 días); el interim la **refresca
server-side** cuando la sesión lleva >6 días activa. El password NO viaja en la cookie (antes
sí): se guarda server-side en `/etc/Risp/hotspot-cookies.json` (0600) y se recupera al
reautenticar.

**PITFALL CRÍTICO (corregido)**: partir el contenido por `':'` es AMBIGUO porque la MAC ya trae
5 dos-puntos. `split(':')` tomaba `mac="de"` y `rsplit_once(':')` tomaba `mac="7b"` → ninguna
cookie validaba y **el auto-reconexión nunca funcionó** desde el cambio de formato del
2026-08-04. Se usa `hotspot::split_cookie_token()`, que parte por los ÚLTIMOS 6 campos (soporta
username con `:` o `@`). Aplicado en los 3 puntos que leen `hs_session`:
`auto_reconnect_from_cookie` (main.rs), `portal_root` y el guard CSRF de `portal_logout`.

**Flujo** (3 validaciones + re-auth RADIUS):
1. `handle_root` / `handle_hotspot_fallback` → `auto_reconnect_from_cookie`: MAC de la cookie ==
   MAC en `ip neigh show dev <iface>` y `cookie_entry_exists(user, mac)` → 302 a `/hotspot/portal`.
2. `portal_root`: repite las validaciones, busca el password server-side, cierra sesiones
   anteriores de la MISMA MAC con IP vieja (accounting stop), aplica `shared_users`, hace
   Access-Request RADIUS, crea la sesión, aplica QoS (rate/ceil del VSA), inserta el bypass nft
   y envía Accounting-Start con `session_id` nuevo.
3. `portal_logout`: exige cookie válida + MAC ARP del peer (guard CSRF).

**Logs** (ver `hotspot-connection-logic.md`): `[HOTSPOT-COOKIE] reauth ok …` /
`[HOTSPOT-COOKIE] reauth fallo … motivo=…`.

**Verificación en vivo (2026-09-26)**: cliente simulado con `ip addr add 192.168.10.250/32 dev
br0` + `ip neigh replace … lladdr de:ad:be:ef:00:01` + cookie `FALSOUSER:de:ad:be:ef:00:01`:
- usuario inexistente → `motivo=no-existe-server-side` (parse correcto del user y la MAC),
- entrada temporal con password inválida → `motivo=radius-rechazo msg=Usuario no encontrado`
  (recorrió parseo + cookie server-side + password + Access-Request real, sin crear sesión).
Al terminar se borraron IP/ARP/entrada temporales (0 residuos verificados).

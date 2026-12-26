# Backend

## Rust Modules

### `src/main.rs`

Entry point. Initializes:
- Axum router with all handlers
- nftables hotspot rules (`init_hotspot_nft()`)
- MWAN rules (`apply_nft_rules()`)
- MWAN watchdog (comprueba el carrier cada 30 s: `probe.interval_s`)
- Serves static files via `ServeDir` at `/static/` (`/Risp` es el shell de la SPA)

### Serve HTTP (src/main.rs `serve_http`)

Dos listeners (`tokio::net::TcpListener`): hotspot `:80` + admin `:8081`,
servidos con `hyper::server::conn::http1::Builder` **`keep_alive(false)`** —
cada request cierra su conexión (`Connection: close`).

**Por qué (2026-08-14, caida real)**: `axum::serve` usa hyper 1.x con
keep-alive INDEFINIDO (no expone idle-timeout). El portal :80 acumuló
~1004 conexiones ESTAB idle (1 FD c/u) y agotó el ulimit soft 1024 →
`accept()` EMFILE silencioso → backlog lleno → admin :8081 y portal
inaccesibles (timeout). Con `keep_alive(false)` no se acumulan FDs por
clientes ociosos (login/status del portal son requests cortos).

El hotspot preserva `ConnectInfo<SocketAddr>` (equivale a
`into_make_service_with_connect_info`): el closure de `service_fn`
inserta `ConnectInfo(addr)` en `req.extensions_mut()` antes de
`app.oneshot(req)` (necesita `tower::util::ServiceExt`, tower feature
`util`).

**Defensa en profundidad**: `ulimit -n 65535` antes de lanzar Risp en
`/etc/local.d/Risp-red.start` (scripts/Risp-red.start). Sin el ulimit, un
relanzamiento volvería a caer al acumularse conexiones. (El cron de
recuperación se retiró 2026-09-25: `/etc/crontabs/root` quedó **VACÍO**.)

**Signos de saturación de FDs**: `ss -tln` muestra Send-Q > backlog
(p.ej. `129/128`), curl da HTTP 000 timeout, `ls /proc/<pid>/fd | wc -l`
== límite soft, COA-POLL falla (no puede abrir socket HTTP saliente).

### Rutas API y fallback SPA

88 llamadas `.route()` (86 paths unicos, 75 con prefijo `/api/`), 22 ficheros de handler (21 modulos + mod.rs). Las rutas `/api/*`
inexistentes devuelven **200 + HTML** (fallback SPA), no 404 — al verificar
un endpoint hay que mirar el cuerpo, no solo el status. Endpoints sin UI pero
necesarios: `/api/ppp/qos/radius` y `/api/ppp/qos/cleanup` (los llaman
`/etc/ppp/ip-up` e `/etc/ppp/ip-down`). (actualizado 2026-09-25)

### `src/handlers/hotspot.rs`

Main hotspot logic (~3608 lines). Contains:

| Component | Description |
|---|---|
| `HotspotSession` struct | In-memory session data |
| `HotspotServer` struct | Server config (iface, RADIUS, pool) |
| `CookieEntry` struct | Server-side cookie for auto-login |
| `RadiusResult` struct | Parsed RADIUS response |
| Session store / Cookie store | `Mutex<Option<HashMap<...>>>` / `Mutex<Vec<CookieEntry>>` |
| `portal_root()` / `portal_login()` / `portal_auth()` | Portal: pagina, formulario, POST de auth |
| `portal_logout()` / `portal_disconnect()` | Logout del cliente / disconnect del admin |
| `active_sessions()` | GET /active |
| `spawn_interim_global()` + `restore_and_spawn_interims()` | Loop 60 s: acct + re-auth + idle (reemplazan al viejo `spawn_interim_task()`) |
| `session_disconnect_internal()` | Cleanup: nft, tc, acct stop, conntrack |
| `radius_auth()` / `parse_radius_attrs()` | Access-Request UDP crudo / parseo de atributos |
| `add_bypass_nft()` / `get_mac_from_arp()` | Alta IP+MAC en `hotspot_auth` / MAC desde ARP |

> **NO se listan numeros de linea**: `hotspot.rs` (~3608 lineas) cambia en cada commit y la
> tabla anterior quedaba toda desplazada. Localizar con
> `grep -n 'fn <nombre>' src/handlers/hotspot.rs`. **`HsProfile` y `get_active_profile()`
> NO existen** (los perfiles se eliminaron en 2026-08): el perfil efectivo son
> `hotspot-server.json` + el VSA RADIUS de cada sesion.

## RADIUS Integration

### Auth Flow

```rust
radius_auth(server, secret, username, password)
  -> RadiusResult {
       success: bool,
       rejected: bool,     // true = Access-Reject (code 3)
       speed_up: String,   // rate UP (tokens[0] primer valor)
       speed_down: String, // rate DOWN (tokens[0] segundo valor)
       up_ceil_str: String,   // ceil UP (tokens[1] primer valor)
       down_ceil_str: String, // ceil DOWN (tokens[1] segundo valor)
       idle_timeout: u32,  // attr 28
       reply_message: String,
     }
```

### Timeout vs Reject

| Scenario | `success` | `rejected` | NAS action |
|---|---|---|---|
| Access-Accept (code 2) | true | false | Continue session |
| Access-Reject (code 3) | false | true | Disconnect (terminate_cause=5) |
| Network timeout / error | false | false | No action (try again in 60s) |

## Configuration Files

### `/etc/Risp/hotspot-server.json`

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
Config REAL (2026-10-07, 399 B): `iface` = `br0` (no eth3) y sin
`pool`/`pool_range`/`domain`/`login_by` del ejemplo historico (esquema viejo).
`coa_poll_url` usa la ruta heredada `zpot-coa` — identificador heredado EN USO,
no renombrar sin migrar el endpoint del hub (161.97.67.63).

### `/etc/Risp/hotspot-profiles.json` — ELIMINADO (2026-08)

Los perfiles fueron eliminados del producto: la config real es
`hotspot-server.json` (idle_timeout, shared_users, rate_limit) + VSA
RADIUS por sesion. El archivo historico vive en `legacy/hotspot-profiles.json`.

```json
[
  {
    "name": "default",
    "login_by": "http-pap,mac-cookie",
    "idle_timeout": 600,
    "shared_users": 1,
    "rate_limit": "1M/2M 2M/3M",
    "cookie_timeout": "7d"
  }
]
```

### `/etc/Risp/mwan.json`

```json
{
  "mode": "round-robin",
  "distribution": "50/50",
  "wg_iface": "wg1",
  "probe": { "enabled": true, "interval_s": 30, "fail_n": 2, "ok_n": 1, "extra_target": "" },
  "wans": {
    "wan1": { "iface": "eth0", "ip": "192.168.2.102", "gateway": "192.168.2.1", "table": 10, "mark": 1, "priority": 0, "weight": 1, "probe_target": "" },
    "wan2": { "iface": "eth1", "ip": "192.168.3.105", "gateway": "192.168.3.1", "table": 20, "mark": 2, "priority": 0, "weight": 1, "probe_target": "" }
  }
}
```
REAL (2026-09-26): nft marca `0x1` (numgen 0-49) y `0x2` (50-99); ip rules
1401 → tabla wan1, 1402 → tabla wan2; wan1 `default via 192.168.2.1 dev eth0`
y wan2 `default via 192.168.3.1 dev eth1`; la tabla `inet mwan` acepta
`iifname "wg*" ip daddr 10.7.0.0/24` + `iifname { "wg*", "eth1" } tcp dport
{ 443, 8082 } return` (DNAT remoto). wg1 sube con la stanza `auto wg1` +
`pre-up wg-quick up wg1` de `/etc/network/interfaces` (no hay servicio OpenRC).
(actualizado 2026-09-26)

### POST `/api/mwan/config` — cambio de IP/gateway aplica en TODO

Desde v20260731-mwan (commit `1419f03`), al cambiar `ip`/`gateway` de una WAN
el backend ejecuta `apply_wan_ip_change()`:

1. `ip -4 addr flush dev <iface>` + `ip addr add <new>/24` — aplicar en vivo
2. `ip route replace default via <gw> dev <iface> table <N>` — ruta del mark
3. Reescribe `address`/`gateway` en `/etc/network/interfaces` — persistente
4. Actualiza mwan.json + reglas nft + ip rules

**PITFALL:** `ip addr del` de una primary borra la secondary del mismo prefijo —
usar siempre `flush -4` + `add`. **MutexGuard no es Send:** los awaits de
`apply_wan_ip_change()` corren FUERA del lock (`std::sync::Mutex`), o axum
rechaza el handler (`trait Handler` no implementado).

## Idle-Timeout Resolution

La resolucion real (2026-10-07) NO usa perfiles (`HsProfile`/`get_active_profile()` NO existen):

```text
1. portal_auth() parsea el Access-Accept con parse_radius_attrs() (attr 28 = Idle-Timeout).
2. Si el VSA/attr 28 llega con valor > 0 -> se usa ese valor.
3. Si no llega -> idle_timeout de hotspot-server.json (600 s).
```

---

## Actualizacion 2026-09-13 (Paso 4 + medicion en tiempo real)

* `ppp_watchdog.rs` (RETIRADO 2026-12-16): tenia una sola ventana de muestreo RX (2s)
  por ciclo y `spawn()` monotono; se elimino el modulo, la route y la UI (0 acciones).
* `hotspot.rs`: `tc_sent_all_classes_blocking()` + `read_tc_map()` -> el interim lee los
  contadores de TODAS las clases de una iface en UNA pasada de `tc -s class show`
  (antes 2 procesos `tc` POR sesion y ciclo = 2N/min); `send_accounting` es `async` con
  `tokio::net::UdpSocket` (antes std bloqueante inline en el runtime).
* `hotspot.rs`: `HotspotSession` guarda `rx_rate`/`tx_rate`/`rate_ts` (medicion del interim)
  y hay sampler de tiempo real por latido: `spawn_rt_sampler`, `RT_CACHE`, `RT_LAST_HIT`,
  `rt_rate()`, config `rt_sample_s`/`rt_idle_s`.
* `hotspot.rs`: `radius_auth(..., budget)` — el reintento se reparte DENTRO del presupuesto
  (`RADIUS_BUDGET_LOGIN` 12s / `RADIUS_BUDGET_REAUTH` 6s). Antes eran 2x6s fijos bajo un
  wrapper de 6s: el 2º intento NUNCA se completaba (dead code).
* `ppp.rs`: `plan_from_radattr()` (VSA del pppN) + snapshot `PPP_RATE_SNAP` -> velocidad real
  por sesion en `/api/ppp/active` sin procesos extra.
* `mwan.rs`: `distribution_map()` (funcion PURA con tests: reparto N WANs proporcional a
  `weight`, sin rangos vacios), `ensure_wan_route()`, `ensure_rt_table()`, `active_wan()`
  determinista por priority/mark.
* `atomic.rs`: `write_json_0600` con `sync_all()` del fichero temporal y del directorio
  (antes un corte de energia tras el rename podia dejar el JSON truncado).

---

## Actualizacion 2026-09-26 (barrido profundo v2)

- **QoS nativo verificado en vivo**: `tc qdisc htb` sobre `ifb_pppN` (30 dispositivos
  ifb activos), clase raiz `1:1` 100Mbit, clase por cliente `1:<1000+octeto*2>` (down) / `+1` (up)
  con **rate/ceil del VSA RADIUS** (ej. `class htb 1:1049 rate 1Mbit ceil 2Mbit`) y
  filtros `u32` por IP (`flowid 1:1070` para 192.168.20.35). Lo aplican
  `/api/ppp/qos/radius` (ip-up) y `/api/ppp/qos/cleanup` (ip-down).
- **Bypass IPs**: `bypass-ips.json` real = **7 entradas** (Omada principal opt 138,
  UniFi principal opt 43, 4 Omada cloud, Wikipedia); las de `option` generan 2 lineas
  `dhcp-option` (138/43) en `/etc/dnsmasq.conf` marcadas `# Risp-bypass`.
- **Cron VACIO**: `/etc/crontabs/root` solo 2 lineas de comentario → **0 tareas**; los
  `/etc/periodic/*` estan vacios. Sin recuperacion automatica del plano de gestion
  (ver Revision-risp.md H20).
- **`/etc/Risp-ppp-secrets.json` EN USO** (`ppp.rs`, `SECRETS_JSON_PATH`), NO huerfano.
- Configuraciones de versiones anteriores: retiradas y registradas en `CHANGELOG.md` /
  `Revision-risp.md` §15–§18 (no se listan aqui).
- **Unica ruta heredada que queda**: la URL `/zpot-coa/sessions.php` del `coa_poll_url`
  (funcional, EN USO; no renombrar sin migrar el endpoint del hub).
- `wg-quick` existe como servicio pero esta **stopped**; el tunel sube por la stanza
  `auto wg1` de `/etc/network/interfaces`.


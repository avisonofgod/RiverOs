# PPPoE — Risp (bridge br0 + VLAN 881) — (actualizado 2026-09-26)

## Visión general

- Servidor: `pppoe-server` (rp-pppoe) en Alpine 3.23.5 (NAS wg1 = 10.7.0.16)
- Interfaz: **br0.881** (VLAN 881 sobre bridge br0 = eth2+eth3) — FIX 2026-08-15
- Autenticación: **100% RADIUS** (hub 161.97.67.63:1812/1813), `fallback_local=false`
- IPs: **fijas vía Framed-IP-Address del RADIUS** (radreply; el rango histórico
  `.2-.37` NO está verificado hoy)
- Pool pppoe-server REAL: **.100-.200** — master con `-N 101` (ver PITFALL CRÍTICO)
- Detalle RADIUS (tablas, VSAs, cambios en servidor): ver `radius.md`

> ESTADO REAL 2026-09-26 (verificado): 30–31 sesiones pppd activas; UN master
> `/usr/sbin/pppoe-server -I br0.881 -N 101 -m 1412 -q /usr/sbin/pppd
> -L 192.168.20.1 -R 192.168.20.100`. Gestión 100% nativa desde la API
> (`ppp::pppoe_start` / `pppoe_stop` / `pppoe_restart_native`), sin servicio OpenRC.

## Server Configuration

### Arranque del pppoe-server (nativo, SIN OpenRC)

> Sin servicio OpenRC (un `restart` viejo podía dejar DOS masters PADI).
> UN solo camino de gestión:
> - arranque al boot: `/etc/local.d/Risp-red.start` (guard `pgrep -f '[p]ppoe-server -I'`);
> - arranque/parada/reinicio desde la API: `ppp::pppoe_start` / `pppoe_stop` /
>   `pppoe_restart_native` (pool desde `/etc/Risp/ppp-radius.json`);
> - el boton "aplicar RADIUS + reiniciar PPPoE" usa `pppoe_restart_native` (kill del
>   master con patron exacto + relanzado con el pool del config; dropea las sesiones
>   activas, los CPE reconectan solos).
> No hay recuperación automática por cron/scripts externos (0 tareas cron en el NAS).

Comando REAL (verificado 2026-09-26):

```bash
/usr/sbin/pppoe-server -I br0.881 -N 101 -m 1412 -q /usr/sbin/pppd -L 192.168.20.1 -R 192.168.20.100
```

`pppoe_start()` arma los args base `-I br0.881 -m 1412 -q /usr/sbin/pppd -L 192.168.20.1`
y agrega `-R <pool_start> -N <count>` desde `/etc/Risp/ppp-radius.json`
(count = ultimo_octeto(end) - ultimo_octeto(start) + 1; con .100-.200 → **101**).

| Option | Value (real) | Meaning |
|---|---|---|
| `-I` | br0.881 | Interface (VLAN 881 sobre bridge br0 — eth2+eth3) |
| `-N` | 101 | Max concurrent sessions (derivado del pool .100-.200) |
| `-m` | 1412 | MSS clamping |
| `-q` | /usr/sbin/pppd | pppd path |
| `-L` | 192.168.20.1 | Local (gateway) IP |
| `-R` | 192.168.20.100 | Inicio del pool REAL (.100-.200) |

> FIX 2026-08-15: `-I` migrado de eth3.881 a br0.881 — los clientes PPPoE
> pueden llegar taggeados con VLAN 881 por eth2 O eth3 (ambos ports del bridge).
> Afecta: /etc/local.d/Risp-red.start, src/handlers/ppp.rs
> (PPPOE_SERVER_ARGS + pppoe_start).

### pppd Options (`/etc/ppp/pppoe-server-options`, generado por backend)

```text
require-mschap-v2
lcp-echo-interval 5
lcp-echo-failure 3
ms-dns 192.168.20.1
plugin radius.so
plugin radattr.so
```

**CRITICAL**: Only `require-mschap-v2`. Do NOT add `require-chap` or `require-pap`.
Adding them causes pppd to negotiate `<auth chap MD5>` instead of `<auth chap MS-v2>`,
breaking MSCHAPv2 authentication for all clients.

Timers LCP (5s/3 = ~15s): cierre ordenado cuando el CPE deja de responder
(anti-zombie capa 1). Precaución: requiere CPE que responda al echo.

## PITFALL CRÍTICO — pool pppoe-server FUERA de las IPs fijas (2026-08-01)

**Síntoma:** `/ppp/active` con usuarios `-`, IPs corridas/duplicadas
(ej: `192.168.20.9` en DOS clientes), Framed-IP del RADIUS ignorada.

**Causa raíz:** con `-R 192.168.20.2` el pool (.2-.200) INCLUÍA las IPs
fijas (.2-.37). El pppoe-server asigna la IP del pool en el cmdline del pppd
(`192.168.20.1:192.168.20.X`); si el Access-Accept NO trae Framed-IP-Address
(sesiones pre-INSERT de radreply), el pppd usa ESA IP → corridas/duplicadas.

**Fix:** `-R 192.168.20.100` (pool .100-.200, fuera del rango fijo) +
`/etc/Risp/ppp-radius.json` pool_start .100. Al reconectar, el RADIUS da la
Framed-IP y el pppd la aplica (IPCP ConfNak con la fija). Verificado: 33/33
radattr con Framed-IP-Address, 0 duplicadas, 0 "-".

## Flujo de conexión (verificado en syslog)

```
PPPoE discovery (PADI/PADO/PADR)     -> pppoe-server: "Session N created for client MAC"
pppd arranca                          -> "Using interface pppN", plugin radius.so loaded
CHAP/MSCHAPv2 -> Access-Request       -> RADIUS 161.97.67.63:1812
Access-Accept (Framed-IP-Address)     -> "Peer X authenticated with CHAP"
ip-up (radattr.so escribió VSAs)      -> "user X logged in intf pppN remote IP"
   - escribe /var/run/ppp-mac-$1 (MAC peer)
   - POST /api/ppp/qos/radius (QoS por VSA)
IPCP -> remote IP = fija del RADIUS
Accounting Start + Interim 60s        -> 161.97.67.63:1813 radacct (NAS-IP publica
                                          cambia por MWAN; el hub no responde
                                          Accounting-Response pero registra la sesion)
```

## QoS por RADIUS (rate-limit → tc HTB por cliente) — FIX 2026-08-02

El Access-Accept del hub RADIUS trae `Mikrotik-Rate-Limit = "1M/4M 2M/5M"`
(rate_up/rate_down ceil_up/ceil_down). El pppd lo captura con radattr.so y
`/etc/ppp/ip-up` hace POST a `/api/ppp/qos/radius` → árbol HTB en pppN (DOWN) +
ifb_pppN (UP) con la clase del cliente.

ESTADO REAL 2026-09-26 (verificado en vivo): `tc qdisc htb` sobre `ifb_pppN`
(30 dispositivos ifb activos), raíz `1:1` rate 100Mbit, clase por cliente con
**rate/ceil del VSA RADIUS** (muestra: `class htb 1:1049 rate 1Mbit ceil 2Mbit`)
y filtros `u32` por IP (flowid `1:1070` para 192.168.20.35).

**Requisito CRÍTICO — dictionary de radiusclient** (`/etc/radiusclient/dictionary`):
sin la entrada Mikrotik, radattr.so OMITE la VSA y no hay QoS. Formato
radiusclient-ng (5º campo = vendor, como dictionary.microsoft):

```
VENDOR		Mikrotik	14988	Mikrotik
ATTRIBUTE	Mikrotik-Rate-Limit	8	string	Mikrotik
```

NO usar `BEGIN-VENDOR/END-VENDOR` (formato de daemon RADIUS, no de
radiusclient-ng): la librería lo ignora
y `ATTRIBUTE ... 8 string` colisiona con Framed-IP-Address (attr 8 estándar)
→ radattr escribe la IP como valor de la VSA (bug visto en vivo, c0a8141c).

radattr.so escribe las VSAs CONOCIDAS por nombre (ej. `Mikrotik-Rate-Limit 1M/4M 2M/5M`),
no como `26:<hex>`. qos_radius_apply (ppp.rs) parsea por nombre + fallback `26:`.

Clase HTB por cliente: minor DOWN `1000 + octeto*2`, UP `1000 + octeto*2 + 1`
(`class_minors()` en ppp.rs); filtros `u32 match ip dst` (DOWN) / `match ip src`
(UP) con `prio 100 + octeto`.
Verificado 2026-08-02: 33/33 clientes reconectados con rate/ceil del VSA. El RADIUS da el
MISMO plan a todos los PPP (1M/4M 2M/5M) aunque el username tenga prefijo (40H@...).

Pendientes resueltos (commits d8754b6/4730fe5/d5a7b6c):
- `ppp-mac-$1` llegaba VACÍO ($6 del ip-up) → el ip-up ahora lee la MAC del
  cmdline del pppd padre: `tr '\0' ' ' < /proc/$PPID/cmdline | sed
  's/.*remotenumber ([0-9a-f:]{17}).*/\1/'` (fallback $6).
- `disconnect_user` dependía del syslog rotado Y usaba `pkill -f '^pppd'`
  (mataba TODOS). Ahora correlaciona secrets→IP→pppN→ppp-mac→remotenumber→PID
  y mata SOLO ese pppd.
- OJO: /proc/PID/cmdline separa args con \0 — convertir con `tr '\0' ' '`
  antes de grep.

## Active Session Detection

API: `GET /api/ppp/active`

1. Lista interfaces via `ip -json addr show type ppp`
2. Peer IP + TX/RX de `/sys/class/net/pppN/statistics/`
3. Username: syslog "logged in" (prioridad) → fallback chap-secrets por IP
4. QoS: se aplica en ip-up vía VSA del radattr

## Watchdog de zombies (RETIRADO 2026-12-16, D1)
Se retiro `src/handlers/ppp_watchdog.rs` (task cada 2 min, PASO 1 TX=107 + PASO 2
IPs duplicadas), su endpoint `/api/ppp/watchdog` y el bloque de la UI: 0 acciones
reales en ~3 meses (408 evaluaciones) y ~860 lineas/dia de ruido en el log.
La limpieza de interfaces la hace `/etc/ppp/ip-down` (`ip link delete dev pppN`).
Riesgo aceptado: una iface ppp huerfana solo quedaria si pppd muere sin ejecutar
ip-down (0 casos registrados). Ver Revision-risp.md H30.

### Correlación pppd ↔ interfaz — POR MAC (FIX 2026-08-01 v3, commits a34d048/8feaecd)

**CRÍTICO:** el cmdline de pppd contiene la IP **PROVISIONAL** del pool
(`192.168.20.1:192.168.20.196`), NO la IP final del peer (.23). NUNCA
correlacionar por IP final en cmdline.

- `ip-up` escribe `/var/run/ppp-mac-$1` con la MAC del peer (`$6` calling number)
- `pppd_alive_for()` busca `remotenumber <MAC>` en `/proc/PID/cmdline`
  (la MAC es estable y única por CPE)
- **Sin archivo ppp-mac → NO matar** (conservador: un cliente vivo es peor
  de matar que un zombie temporal)

### Criterio zombie (doble protección)

1. TX = exactamente 107 (8 paquetes LCP = solo keepalive)
2. RX NO activo en muestreo de 2s (sesión REAL = el peer envía datos AHORA)
3. pppd NO vivo (por MAC) → solo entonces `ip link delete`

### Bugs críticos corregidos (historial)

| Fecha | Bug | Fix |
|---|---|---|
| 2026-07-31 | Mataba clientes recién conectados (tx=107 sin verificar pppd) | Protección pppd vivo + edad <5 min |
| 2026-08-01 v2 | Sesión real identificada por TX acumulado (GBs históricos engañaban) | RX ACTIVO (muestreo 2s) |
| 2026-08-01 v3 | Buscaba IP FINAL en cmdline (con pool .100-.200 NUNCA coincide) → mataba clientes VIVOS en loop cada ~8 min (FidencioRivera, MelitoH) | Correlación por MAC (remotenumber) + sin ppp-mac NO matar |

### Verificación post-fix

```
OK: ppp28 peer=192.168.20.23 user=39H@MelitoH tx=107 (pppd vivo — sesion activa, conservando)
```
Sesiones estables 33/33, 0 zombies, 0 "-", 0 duplicadas.

## Cleanup de arranque (main.rs)

Al arrancar el backend elimina interfaces ppp sin pppd. **Mismo criterio MAC**
(FIX 3e34b03): lee /var/run/ppp-mac-$ppp, busca `remotenumber <MAC>` en
cmdline de pppd; sin ppp-mac → conservar. Antes usaba IP final (bug) y mataba
TODAS las interfaces vivas al reiniciar el backend.

## Scripts y archivos relacionados

| Archivo | Propósito |
|---|---|
| `/etc/ppp/ip-up` | Generado por ppp_radius.rs (write_ip_up): log + ppp-mac + QoS |
| `/var/run/ppp-mac-pppN` | MAC del peer por interfaz (correlación pppd<->iface via ppp.rs) |
| `/var/run/radattr.pppN` | Atributos del Access-Accept (Framed-IP, VSAs) |
| `/etc/ppp/pppoe-server-options` | Opciones pppd (generado por backend) |
| `/etc/Risp/ppp-radius.json` | Config RADIUS PPP (enabled, nas_identifier Risp, pool .100-.200, dns) |
| `/etc/radiusclient/radiusclient.conf` | authserver/acctserver 161.97.67.63, timeout 6, retries 2, `nas_identifier Risp` (acctserver SIEMPRE, ver radius.md) |

NOTA: sin watchdog de zombies (retirado 2026-12-16). NO existe servicio OpenRC `pppoe` (retirado 2026-09-25). No hay
recuperación automática por cron/watchdog externo en el NAS (0 tareas cron).

## CHAP Protocol Details

| LCP auth type | pppd config | Works with |
|---|---|---|
| `<auth chap MS-v2>` | `require-mschap-v2` ONLY | All routers (MikroTik, OPNsense, Linux) |
| `<auth chap MD5>` | `require-chap` + `require-mschap-v2` | BROKEN — pppd uses MD5, clients send MSCHAPv2 |

## Servidor PPPoE — toggle ON/OFF (frontend) + arranque con Risp (2026-08-02)

El pppoe-server se controla desde el frontend (dock **PPP → Server**):

| Endpoint | Método | Función |
|---|---|---|
| `/api/ppp/server/status` | GET | estado: `{"running": bool, "pids": [...]}` |
| `/api/ppp/server/start` | POST | arranca si no corre (idempotente) |
| `/api/ppp/server/stop` | POST | mata pppoe-server (impide nuevas conexiones) |

- Comando: `/usr/sbin/pppoe-server -I br0.881 -N 101 -m 1412
  -q /usr/sbin/pppd -L 192.168.20.1 -R 192.168.20.100` (pool del config;
  si falta el pool, `pppoe_start` cae al default `-R 192.168.20.100 -N 100`).
- **Solo el servicio**: NO crea VLANs ni IPs (eso lo gestiona el sistema).
- **Arranque al boot**: pegado a Risp en `/etc/local.d/Risp-red.start`
  (pgrep guard + setsid; arranca ACTIVADO junto con Risp). Si se apaga desde
  el frontend, al reiniciar vuelve a arrancar (comportamiento deseado).
- **Lección BusyBox**: `pgrep -x pppoe-server` NO matchea — compara contra
  argv[0] completo (`/usr/sbin/pppoe-server`), no contra comm. Usar
  `pgrep/pkill -f '[p]ppoe-server -I'` (corchete evita auto-match del propio
  comando). Mismo caso: `pidof Risp` falla (comm truncado `./target/rel`) →
  `pgrep -f '[t]arget/release/Risp'`.

## Verificación de reinicio del servicio (2026-08-02)

Prueba real con el toggle (PPP → Server):
1. `POST /api/ppp/server/stop` → pppoe-server muere, sesiones caen,
   interfaces ppp limpiadas por `/etc/ppp/ip-down`.
2. `POST /api/ppp/server/start` → server arranca (setsid, args fijos).
3. Reconexión automática de CPEs: 14/33 a los ~2 min, 33/33 a los ~4-5 min.
4. QoS por cliente verificado en sesiones nuevas: clase HTB en pppN
   (rate=ceil_down 5M, flowid por IP final) + filtros en ifb_pppN +
   radattr.pppN con Mikrotik-Rate-Limit "1M/4M 2M/5M" + Framed-IP real.

NOTA: el arranque vía API devolvió una vez running:false sin proceso (fallo
transitorio no reproducido; el comando manual idéntico funcionó y la API lo
detectó). Si vuelve a pasar: verificar `/usr/sbin/pppoe-server` a mano.

## QoS PPP — rate y ceil separados (FIX 424483e, 2026-08-02)

El VSA Mikrotik "1M/4M 2M/5M" se aplicaba ANTES con rate==ceil (5M/2M —
el ceil se usaba como rate). Ahora la clase HTB respeta el VSA completo:

| Dirección | Garantizado (rate) | Máximo (ceil) |
|---|---|---|
| Bajada (pppN egress) | 4Mbit | 5Mbit |
| Subida (ifb_pppN egress) | 1Mbit | 2Mbit |

Verificado en vivo (reconexión real): ppp0 DOWN `rate 4Mbit ceil 5Mbit`,
ifb_ppp0 UP `rate 1Mbit ceil 2Mbit`. apply_qos_ppp ahora recibe los ceils;
qos_radius_apply pasa rate y ceil por separado (antes pasaba el ceil como
rate). El hotspot ya usaba rate+ceil correctamente (no se tocó).

## /ppp/secrets — auto-registro desde la conexión (FIX 2911ba9/199e236)

- ANTES: el JSON /etc/Risp-ppp-secrets.json se llenaba MANUALMENTE.
- AHORA: ip-up llama POST /api/ppp/qos/radius (username, ip=$5=IP del RADIUS,
  iface) y qos_radius_apply hace auto_register_from_connection():
  - Si el username NO existe → se agrega {username, password:"", interface:"*",
    ip: la IP que dio el RADIUS, profile:"ClientesPPP", enabled:true} y se
    regenera chap-secrets.
  - Si existe → solo completa la IP si está vacía/"*" (no sobreescribe IPs
    estáticas asignadas).
- Password: NO disponible en la conexión (MSCHAPv2 solo transmite hash; radattr
  no lo incluye) → campo vacío; la UI NO muestra columna Password.
- Estado Sesión (Conectado/Desconectado): dinámico en la UI (cruza con
  /api/ppp/active). Acción Desconectar: ya existía.
- FIX extra: /api/ppp/qos/cleanup creado (ip-down lo llamaba → 404 silencioso);
  ahora limpia clases/filtros tc al desconectar.

## Auto-registro de /ppp/secrets — sync syslog+kernel (2026-08-02, commit f31d459)
- **NO depende del ip-up**: task periódico en el backend (cada 60s, primer
  tick inmediato) que barre sesiones activas y auto-registra clientes.
- Fuentes: `/var/log/messages` (línea `user X logged in intf pppN ... remote
  <IP>`) + kernel (`ip -json addr show type ppp` para la IP final del RADIUS).
- Idempotente: no duplica, no sobreescribe IPs estáticas (.2-.37 manuales);
  si el cliente ya existe solo completa IP vacía/"*".
- Mismo parse que /api/ppp/active (parse_syslog_users + fetch_ppp_links,
  refactorizados para reutilizarse).
- Verificado en vivo: borrados nato@Hu y Rosalba@Hu del JSON → re-agregados
  por el sync en ≤60s ([PPP-AUTOREG] + [PPP-SYNC] en el log) con su IP del
  kernel (192.168.20.22 / .37); count 33 restaurado.
- El ip-up sigue existiendo para QoS (POST /api/ppp/qos/radius), pero el
  registro ya no depende de él: si el POST falla, el sync lo captura.

## Uptime de sesiones PPP (2026-08-02, commits 4bd0c5e, d533801)

- `/api/ppp/active` ahora devuelve `uptime` real por sesión (antes "-").
- Fuente: starttime del proceso pppd (campo 22 de `/proc/<pid>/stat`,
  CLK_TCK=100) → `uptime_sesion = uptime_total - starttime/100`.
- Correlación por MAC (lección previa): la IP en el cmdline del pppd es la
  **provisional del pool** (192.168.20.100+), NO la final → se usa
  `/var/run/ppp-mac-<iface>` → patrón `remotenumber <MAC>` en el cmdline
  (con corchete en el último dígito para evitar auto-match de pgrep).
- No depende del syslog (que rota). UI PPP>Active ya mostraba la columna
  Uptime; solo el backend la llenaba con "-".

## ID por cliente en /ppp/secrets (2026-08-02, commit fd03947)

- Campo `id` (u32) en PppSecret: identificador unico por usuario.
- Asignacion: menor entero positivo libre (`next_free_id`); al ELIMINAR una
  fila (endpoint POST /api/ppp/secrets/delete) el id queda HUECO y el
  proximo cliente nuevo sin registro (auto-registro / sync) lo reutiliza.
- Migracion: clientes existentes sin id reciben 1..n en orden al cargar
  (load_secrets_json -> assign_missing_ids -> persiste).
- UI PPP>Secrets: columna ID (primera) ordenada 1..n hacia abajo
  (sort por id en el frontend, porque los re-agregados quedan al final
  del JSON) + accion Eliminar (confirm + POST delete).
- Verificado en vivo: eliminado 2412@Renau@Huayal (id=3) por el endpoint →
  id 3 libre → el sync lo re-agrego en <=60s CON id=3; tabla 1..33 ordenada.

## Fix rotacion syslog + reordenar filas (2026-08-02, commit 14df6a6)

- FIX: parse_syslog_users lee TAMBIEN /var/log/messages.0 (rotado) — antes
  solo /var/log/messages; si el syslog rotaba, los clientes conectados desde
  antes de la rotacion no tenian linea y el sync no los veia (no re-registraba
  a los eliminados). Ahora: messages.0 -> messages (las nuevas sobreescriben).
- Correlacion por IP ademas de por intf: la linea trae "remote <IP>"; la IP es
  estable por sesion (el intf pppN se recicla entre reconexiones).
- Verificado: eliminado RamonHu (conectado desde 05:52, linea rotada a
  messages.0) -> con el fix el sync lo re-agrego en <=60s con su id 23
  (el hueco) y su IP .29; active lo muestra por nombre (antes "-").
- Drag and drop en PPP>Secrets (estilo /firewall/nftables): handle por fila,
  arrastrar para reordenar; POST /api/ppp/secrets/order {order:[usernames]}
  persiste el orden en el JSON (no toca ids). La UI muestra orden por id
  (1..n) hasta el primer arrastre (ordenManual), luego respeta el guardado.

---

## Plan y velocidad REAL en la tabla Activas (2026-09-13)

Columnas nuevas en `PPP > Activas`: `Plan ↓rate/ceil ↑rate/ceil` + `Real ↓/↑ Mbps`.

* **PLAN**: se lee `/var/run/radattr.pppN` (VSA `Mikrotik-Rate-Limit`, fallback al attr 26
  hex oui 14988 vt 8/53): `tokens[0]` = rate up/down, `tokens[1]` = ceil up/down.
* **VELOCIDAD REAL**: delta de los contadores que el handler YA leia
  (`ip -j -s link show type ppp` = rx/tx de cada pppN) entre DOS peticiones consecutivas
  al API. Sin procesos ni tasks extra. `↓` = hacia el cliente (tx del pppN),
  `↑` = desde el cliente (rx).
* Si la tabla estuvo cerrada mas de `PPP_RATE_MAX_GAP` (15s) NO se inventa una media
  larga: se refresca el snapshot y se devuelve sin medicion -> la UI muestra `—`
  hasta tener un delta valido (⚡).
* Cadencia de refresco de la pestaña: `rt_sample_s` (Hotspot > Servidor; default del
  código 2s, `rt_idle_s` 15s sin latido; 0 = desactivado).
* `GET /api/ppp/active` anade `plan_*`, `rx_mbps`, `tx_mbps` y `rt`.

Verificado 2026-09-13: 31 sesiones, API vs contadores del kernel con desvio <=2%
(ej. ppp19 7.06 vs 7.05 Mbps; ppp6 6.38 vs 6.38; plan 4M/7M 1M/3M leido de radattr).

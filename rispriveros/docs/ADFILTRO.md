# AdFiltro — filtrado DNS nativo (IP → AdFiltro)

> Documento **vivo** del apartado AdFiltro (F9). Última actualización: **2026-10-07**.
> Estado: **F1–F8 implementados y verificados en vivo** (F8 = UI en **IP → AdFiltro**,
> `static/pages/ip.html`, sección `sec-ip-adfiltro`).
> Ver también: `Revision-risp.md` (fila **H16**, doc de revisión del sistema) y
> `/root/plan-adfiltro.md` (plan de decisiones D1–D5, local al equipo de trabajo).

---

## 1. Qué es y alcance

AdFiltro es el **filtrado DNS** del sistema, gestionado desde Risp. No es un proxy ni un
cortafuegos de contenido: son **zonas locales de unbound** que devuelven respuesta vacía
(NODATA) para los dominios de las listas activas.

- **Alcance del filtro: SOLO hotspot y PPPoE.**
  - hotspot: subred del gateway del hotspot (por defecto `192.168.10.0/24`)
  - PPPoE: subred del `nas_ip` (por defecto `192.168.20.0/24`)
- **WireGuard (`10.7.0.0/24`) y LAN quedan EXCLUIDOS por diseño.** El operador no tiene acceso
  físico al router: si se filtrara (o bloqueara) el resolutor para WireGuard, se perdería el
  acceso remoto. Ninguna parte de AdFiltro toca `wg*`/`wg1`, `interface:` ni `access-control:` de unbound.
- **Implementación**: unbound **views** (`view "clientes"` + `access-control-view` por subred).
  Una sola instancia de unbound sirve a todos; el filtro solo se aplica a quien cae en el view.
- **No hay filtro externo ni DoH**: se filtra lo que pasa por el resolutor del router.

## 2. Arquitectura y ficheros

| Elemento | Ruta | Notas |
|---|---|---|
| Módulo backend | `src/handlers/adfiltro.rs` | config, generador, aplicación transaccional, nft, métricas, auto-update |
| Rutas | `src/main.rs` (`/api/adfiltro/*`), `src/handlers/mod.rs` | registro del módulo |
| Config | `/etc/Risp/adblock.json` | **0600**; listas, whitelist/blacklist, estados, DNS públicos, métricas |
| Listas descargadas | `/etc/Risp/adblock-data/<Lista>.txt` | texto crudo de la URL (hosts o dominios) |
| Zonas generadas | `/etc/unbound/unbound.conf.d/adfiltro-zones.conf` | una línea `local-zone: "<dom>" redirect` por dominio |
| unbound | `/etc/unbound/unbound.conf` | **gestionado por Risp** (marca `# >>> AdFiltro … >>> … # <<< AdFiltro <<<`) |
| Log de bloqueos | `/var/log/adfiltro.log` | `log-local-actions: yes`; propietario `unbound` |
| (no hay copias) | — | H34 (2026-09-29): **sin copias en disco**. Todo el estado es regenerable desde `adblock.json` + `adblock-data/` |
| DNS hotspot | `/etc/dnsmasq.conf` | línea `dhcp-option=<iface>,option:dns-server,<IPs>` |
| DNS PPPoE | `/etc/ppp/pppoe-server-options` + `/etc/Risp/ppp-radius.json` | `ms-dns` (dns1/dns2) |
| nft (modo forzado) | tabla `inet adfiltro` | 53→gateway y 853 en `br0`/`ppp*` |

## 3. Estados (una sola perilla: `mode`)

| `mode` | Filtro | DNS entregado a clientes | nft | Notas |
|---|---|---|---|---|
| `opcional` | sí (hotspot+PPPoE) | gateway: `192.168.10.1` (hotspot) y `192.168.20.1` (PPPoE) | sin reglas | quien cambia su DNS **se lo salta** |
| `forzado` | sí | gateway (igual que opcional) | 53→gateway + **853 bloqueado** en `br0` y `ppp*` | no se puede esquivar por DNS/DoT (DoH por 443 sigue siendo un hueco) |
| `off` | **no** (view retirado, 0 zonas) | **lista pública configurable** (`dns_off`, por defecto `9.9.9.9`,`1.1.1.1`) | sin reglas | los clientes dejan de usar el router como resolutor |

- El **DNS entregado no cambia salvo al alternar de/para `off`**: en `opcional`/`forzado` los
  clientes reciben siempre el gateway.
- **Transición**: el cambio de DNS lo aplica el cliente al **renovar el lease DHCP** (hotspot,
  lease de 5 h) o al **reconectar la sesión PPPoE**. Nunca se reinicia `pppoe-server` (tumbaría
  todas las sesiones); dnsmasq sí se reinicia (solo DHCP, sin impacto en SSH/acceso).
- PPPoE ya **no** entrega `8.8.8.8` como secundario (D5): así no hay bypass del filtro.

## 4. API

| Método y ruta | Cuerpo | Devuelve |
|---|---|---|
| `GET /api/adfiltro/status` | — | modo, zonas cargadas, RSS de unbound, autotest, listas, DNS entregado por segmento, alcance, `log_blocked`, `auto_update`, `update_interval_h`, `last_update_epoch`, `proxima_actualizacion_epoch`, whitelist/blacklist |
| `GET /api/adfiltro/blocked` | — | `total_bloqueos`, `hotspot`, `pppoe`, `otros`, `dominios_distintos`, `truncados`, `desde_epoch`, `log_bytes`, `log_max_mb`, `top` (25 mayores: dominio, hits, último epoch, cliente) |
| `GET /api/adfiltro/config` | — | configuración completa |
| `POST /api/adfiltro/mode` | `{mode, log_blocked?, enabled?, auto_update?, update_interval_h?, dns_off?}` | `{ok, mode, pasos[]}` (aplica) |
| `POST /api/adfiltro/domains` | `{list:"whitelist"\|"blacklist", action:"add"\|"remove", domain}` | `{ok, list, domain, action, pasos[]}` |
| `POST /api/adfiltro/update` | `{name?}` (sin `name` = todas las activas) | `{ok, listas[{name,ok,rules\|error}], pasos[]}` |
| `POST /api/adfiltro/lists` | `{name, url, enabled?}` (alta/edicion/toggle de listas) | `{ok, listas[], pasos[]}` |


## 5. Lógica de aplicación (transaccional, anti-pérdida de acceso)

`aplicar(cfg)` ejecuta, en este orden:

1. Escribe `adfiltro-zones.conf` (0 zonas si `off`).
2. Reconstruye `unbound.conf`:
   - elimina el bloque propio anterior (entre marcadores) y cualquier `include` de zonas;
   - garantiza `access-control-view: <subred hotspot> clientes` y `… ppsoe … clientes` (solo si el filtro está activo);
   - garantiza la **zona de autotest** `adfiltro-selftest.test` → `127.0.0.1`;
   - `logfile` + `log-local-actions` si `log_blocked`;
   - añade al final `view: name "clientes"` con `include: adfiltro-zones.conf`.
   Nunca toca las líneas `interface:`, `port:`, `access-control:` ni nada de WireGuard.
3. **`unbound-checkconf`** sobre el fichero nuevo; si falla → **aborta sin tocar nada**.
4. **Swap** atómico y recarga: `rc-service unbound reload` (o **`restart`** si el log de bloqueos
   está activo: `reload` no reabre el `logfile`; se crea el fichero y se pone a nombre de `unbound`).
5. **Autotest**: `nslookup adfiltro-selftest.test 127.0.0.1` → debe devolver `127.0.0.1`
   (hasta 6 intentos). Si falla → la aplicación devuelve error y `aplicar_config()` **regenera la
   configuración previa completa** (modo anterior: zonas, unbound.conf, DNS entregado y nft) desde
   `adblock.json`; no hay ficheros guardados: **el estado se reconstruye**.
6. **DNS entregado** según el estado (dnsmasq y `ms-dns`), con `dnsmasq --test` antes de reiniciar.
7. **nft** del modo forzado (idempotente: borra y recrea la tabla propia).

**Hooks de arranque de Risp**: `nft_boot()` (repone las reglas nft si el modo es `forzado`,
porque nft no persiste) y `spawn_colector()` + `spawn_auto_update()` (tasks nativos).

> Garantía: todo se ejecuta **en el propio router**, no depende de la sesión SSH. Un error de
> configuración se detecta con `unbound-checkconf` antes de aplicarlo y, si algo se rompiera
> después, el autotest revierte solo. El acceso por SSH va por IP: perder DNS no corta el acceso.

## 6. nft del modo forzado (solo br0 y ppp*)

```
table inet adfiltro {
  chain prerouting { type nat hook prerouting priority dstnat - 1 ;
    iif "br0" udp dport 53 redirect ;  iif "br0" tcp dport 53 redirect
    iifname "ppp*" udp dport 53 redirect ; iifname "ppp*" tcp dport 53 redirect }
  chain forward { type filter hook forward priority filter ;
    iif "br0" tcp dport 853 reject ;   iif "br0" udp dport 853 reject
    iifname "ppp*" tcp dport 853 reject ; iifname "ppp*" udp dport 853 reject }
}
```
- Las 4 reglas de redirección llevan **`counter`** (2026-09-29): `nft list table inet adfiltro`
  muestra los paquetes redirigidos, que es la prueba de que el tráfico real de clientes pasa por
  el gateway. Medición en vivo (modo `forzado`, ~3 min): **445 paquetes de hotspot (br0/udp53) y
  1 182 de PPPoE (ppp\*/udp53)**; tcp53 = 0 (lo normal, DNS por UDP).
- `redirect` (DNAT al propio router) → cualquier DNS del cliente acaba en el resolutor filtrado.
- `reject` en 853 → corta **DoT** (Android/iOS "DNS privado"). **DoH por 443 no es bloqueable**
  de forma fiable: hueco conocido y documentado.
- **Cero reglas** tocan `wg*`, `eth*` o la LAN. La tabla se borra al pasar a `opcional`/`off`.

## 7. Métricas nativas de bloqueos (F6)

- unbound escribe en `/var/log/adfiltro.log` una línea por acción de zona local:
  `[<epoch>] unbound[pid:0] info: <dominio>. redirect <ip-cliente>@<puerto> <consulta> <tipo> IN`
- Colector nativo en Risp (task cada 5 s, lectura incremental por offset): agrega
  **hits por dominio** (top 25), **totales por segmento** (hotspot / PPPoE / otros) y
  `dominios_distintos`. `otros` debe quedarse en **0**: es la prueba de que WG/LAN no se filtran.
- **Truncado propio**: al superar `max_log_mb` (por defecto 32 MB) el fichero se vacía (los
  contadores ya están en memoria) y se registra `[ADFILTRO] log de bloqueos truncado`.
- Coste: es un log de eventos de bloqueo; si el tráfico publicitario es alto, el fichero crece
  rápido → el truncado acota el disco. `log_blocked:false` desactiva el log y las métricas.

## 8. Auto-actualización de listas (F7)

- `auto_update` (bool) + `update_interval_h` (por defecto **168 h = 7 días**), editables.
- Task nativo que revisa **cada 30 min**; si `auto_update` está activo y han pasado
  `update_interval_h` horas desde `last_update_epoch`, descarga las listas activas y aplica
  (misma ruta transaccional que el botón "Actualizar ahora").
- Al **activar** `auto_update` por primera vez se fija `last_update_epoch = ahora` (gracia de un
  intervalo; el operador puede forzar con "Actualizar ahora").
- Log: `[ADFILTRO] auto-update: toca actualizar (N h desde la ultima, intervalo M h)` y
  `auto-update OK/FALLO` (el fallo se reintenta en 30 min).
- Descarga con **`curl -fsSL --max-time 120`** (HTTPS verificado; sin dependencias nuevas en cargo).

## 9. Garantías, límites y riesgos

- **Garantías**: WG/LAN nunca filtrados ni bloqueados; PPPoE sin secundario 8.8.8.8;
  aplicación validada y reversible; nada fuera de `/etc/unbound/unbound.conf.d/adfiltro-zones.conf`,
  el bloque marcado de `unbound.conf`, `dnsmasq.conf`, `pppoe-server-options` y la tabla nft `adfiltro`.
- **Límites conocidos**: DoH (443) y aplicaciones con DNS propio cifrado no se pueden filtrar;
  clientes con IP/DNS manual fuera de las subredes del view no se filtran; el cambio de DNS
  entregado se aplica al renovar lease/reconectar (no es instantáneo).
- **Riesgos**: un `curl` fallido deja la lista anterior (no se sobrescribe con 0 dominios);
  una lista gigantesca (OISD ~327 k) sube la RAM de unbound (~260 MB estimados) → el umbral de
  RAM y la selección de listas son la salvaguarda.

## 10. F8 — UI "AdFiltro" (IP → AdFiltro) — IMPLEMENTADA (2026-09-29)

Estado: **implementada** en `static/pages/ip.html` (sección `sec-ip-adfiltro`, subnav `AdFiltro`).
**Sustituye a la antigua subpágina IP → DNS**, que se eliminó en el mismo despliegue junto con
sus rutas `/api/dns` (list/add) y su JS (`loadDNS`, `mostrarAddDNS`, `deleteDNS`). Motivo: el DNS
de los clientes ya no se gestiona desde una tabla de forwarders, sino desde AdFiltro (estados +
listas + DNS públicos). El módulo `src/handlers/dns.rs` se conserva solo por
`sync_dnsmasq_iface()` (sincronización de la interfaz de dnsmasq con el hotspot).

La especificación funcional de la página es la de abajo (todo lo descrito está implementado):

Página nueva dentro del dock **IP** (ruta SPA `/ip/adfiltro`, sección en `static/pages/ip.html`,
JS en `static/app.js`). Estructura en 6 bloques, con refresco al entrar y tras cada acción:

1. **Estado** (cabecera)
   - Datos de `GET /api/adfiltro/status`: modo activo, zonas cargadas, RAM de unbound (MB),
     autotest (✔/✘), última actualización, alcance (`hotspot 192.168.10.0/24`, `PPPoE 192.168.20.0/24`,
     "WireGuard y LAN excluidos").
   - Línea de aviso fija: "El filtro aplica solo a hotspot y PPPoE. Para cambiarlo, los equipos
     deben renovar su IP (hotspot) o reconectar (PPPoE)."

2. **Modo de funcionamiento** — selector de 3 posiciones (radio):
   `Desactivado` · `Opcional` · `Forzado`
   - Texto de ayuda por opción: Desactivado (DNS públicos, sin filtro), Opcional (filtra a quien
     use el gateway), Forzado (además fuerza el 53 al gateway y corta DoT 853).
   - **Confirmación** antes de cambiar (la aplicación recarga unbound: corte de DNS de <1 s).
   - Acción: `POST /api/adfiltro/mode {"mode": "…"}` y muestra `pasos[]` en el registro.

3. **DNS públicos (solo con `Desactivado`)**
   - Lista editable de hasta 3 IPs (por defecto `9.9.9.9`, `1.1.1.1`).
   - `POST /api/adfiltro/mode {"dns_off":[…], "mode":"off"}`; validación de IPv4 en el cliente y en el backend.
   - Muestra lo que están recibiendo ahora: `dns_entregado.hotspot` / `dns_entregado.pppoe`.

4. **Listas de bloqueo**
   - Tabla: nombre · URL · reglas · activa (toggle) · última actualización.
   - Botones: "Actualizar ahora" (todas) y "Actualizar" por fila → `POST /api/adfiltro/update {"name"?}`.
   - Añadir/quitar lista (nombre + URL) → se guarda en la config (mismo endpoint de config/mode).
   - Nota de RAM estimada junto al total de reglas (~0,65 kB por zona).

5. **Dominios (whitelist / blacklist)**
   - Dos listas con caja de texto + botón Añadir y ✕ por entrada.
   - `POST /api/adfiltro/domains {list, action, domain}`; validación de dominio (con o sin `*.`).
   - Aviso: la whitelist gana siempre sobre cualquier lista.

6. **Bloqueos y registro**
   - Métricas de `GET /api/adfiltro/blocked`: total, hotspot, PPPoE, "otros" (debe ser 0),
     dominios distintos, tamaño del log y top-25 (dominio · hits · último cliente).
   - Interruptor "registrar bloqueos" (`log_blocked`) con aviso del coste de log.
   - Registro: últimas líneas `[ADFILTRO]` de `/tmp/Risp.log` (aplicado, update, auto-update, revert).
   - (H34: se quitó el botón "Restaurar copia anterior" y su endpoint: ya no hay copias que restaurar.)

- **Automatización**: bloque con `auto_update` (on/off) + `update_interval_h` (número, por defecto
  168) y "próxima actualización" calculada desde `proxima_actualizacion_epoch`.
- **Estados de UI**: spinner mientras aplica (las llamadas pueden tardar varios segundos por la
  recarga de unbound), errores del backend mostrados tal cual (`unbound-checkconf rechazó …`),
  y botones deshabilitados mientras hay una operación en curso.

## 11. Checklist de verificación (para cada despliegue de AdFiltro)

1. `cargo build --release` en Alpine (>5 s) y `stat` del binario más reciente que el fuente.
2. `curl -s localhost:8081/api/adfiltro/status` → modo, zonas, `unbound_selftest: true`.
3. Prueba DNS con **socket de origen explícito** (no vale `nslookup` desde el router, el kernel
   elige la IP de br0 y falsea el resultado):
   - `192.168.10.250` y `192.168.20.250` → dominio de prueba **bloqueado** (NODATA).
   - `192.168.2.250` (LAN) y `10.7.0.99` (WG) → **resuelve**.
   - control `google.com` → resuelve desde los 4.
4. `GET /api/adfiltro/blocked` → `otros = 0` y contadores creciendo con tráfico real.
5. En modo `forzado`: `nft list table inet adfiltro` = 8 reglas, 0 con `wg`/`eth`.
6. En modo `off`: view ausente, 0 zonas, `dnsmasq --test` OK y el DNS entregado = lista pública.
7. Tras cualquier cambio: `rc-service unbound status` (started), sesiones PPP y hotspot intactas,
   0 panics, y `GET /api/adfiltro/status` consistente.

## 12. Pendiente

- ~~**F8**: implementar la UI descrita en §10 (página IP → AdFiltro)~~ — **HECHO** (2026-09-29);
  verificado en vivo 2026-10-07 (sección `sec-ip-adfiltro` en `ip.html`, subnav `AdFiltro`).
- Opcional: mostrar/editar `max_log_mb` en la UI; botón "probar bloqueo" (consultar un dominio
  desde el propio panel vía API, útil cuando las métricas están apagadas).
- Decisión futura: si se quiere cubrir DoH, habría que ir a bloqueo por IP/SNI (fuera del alcance
  del filtrado DNS).

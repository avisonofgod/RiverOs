# Configuration Examples

Estos archivos son EJEMPLOS (solo-doc) de la config real del sistema en
`/etc/Risp/` y `/etc/` del host Alpine. **Actualizado 2026-10-07** contra el
estado verificado en producción (paridad repo ↔ sistema al 100 %: hashes de
tree idénticos en la PC local y en Alpine). Secretos enmascarados
(`***`).

> Los JSON no admiten comentarios: los de objeto llevan una clave `_comment`
> de cabecera (ignorada por la app). Los de array plano (`bypass-ips.json`,
> `ip-bindings.json`, `radius-servers.json`) no pueden llevarla; su fecha de
> actualización es la de este README.

| File | Description |
|---|---|
| [hotspot-server.json](hotspot-server.json) | Hotspot server (iface br0, RADIUS, CoA poll) |
| [mwan.json](mwan.json) | Multi-WAN (dict `wans` + mode + distribution + probe + wg_iface) |
| [ppp-radius.json](ppp-radius.json) | PPPoE RADIUS (pool, NAS, accounting) |
| [radius-servers.json](radius-servers.json) | Servidores RADIUS (array plano, 1 entrada) |
| [bypass-ips.json](bypass-ips.json) | Bypass IPs (lista unificada, **7 entradas**) |
| [ip-bindings.json](ip-bindings.json) | IP bindings (MAC → IP fija, bypass) — **VACÍO `[]` en producción desde 2026-10-07** (el operador quitó las EAP225; formato de una entrada en la sección final) |
| [pppoe-server-options](pppoe-server-options) | Opciones del pppoe-server |
| [radiusclient.conf](radiusclient.conf) | Config del cliente RADIUS (ppp) |

## Estado real (2026-09-26)

- `/etc/Risp/` = **11 JSON `0600`** root (R6, 2026-08-24), escritos de forma
  atómica (`atomic.rs::write_json_0600`): adblock, bypass-ips, hotspot-cookies,
  hotspot-server, hotspot-sessions, ip-bindings, mwan, ppp-radius,
  radius-servers, speedtest-history, wg-peers-wg0 (+ directorio `adblock-data/`).
- `bypass-ips.json` = **7 entradas**: Omada principal (161.97.67.63, option 138,
  tcp 29810-29814,8043,8088,8843; udp 29810-29814,27001,123), UniFi principal
  (161.97.67.63, option 43, tcp 8080,8443; udp 3478,10001), 4 Omada cloud
  (44.193.125.236, 18.213.142.156, 34.238.17.94, 54.243.197.97; sin puertos =
  bypass total a la IP) y Wikipedia (208.80.154.224, tcp 80,443). Las entradas
  con `option` generan 2 líneas `dhcp-option` (138 y 43) en `/etc/dnsmasq.conf`
  marcadas `# Risp-bypass`.
- `radius-servers.json` SÍ existe en el sistema real (`/etc/Risp/`, 0600) y es
  un **array plano** (`Vec<RadiusServer>`), NO `{"servers":[...]}`. 1 entrada
  `radius-main`, `type` auth, 161.97.67.63:1812/1813, timeout 6, retries 2,
  status up. El secret real vive solo ahí; la API lo devuelve enmascarado (`***`).
- `ppp-radius.json` real: `nas_identifier` = **Risp**, `accounting` false,
  pool 192.168.20.100–200, dns1 192.168.20.1, **dns2 `""`** (D5: sin secundario para que
  los clientes no esquiven AdFiltro).
- `mwan.json` real: `mode` round-robin, `distribution` 50/50, `probe.interval_s`
  30, `wg_iface` wg0; wan1 table 10 / mark 1, wan2 table 20 / mark 2.
- `hotspot-server.json` real: `coa_poll_url` apunta a la ruta heredada
  `…/zpot-coa/sessions.php` — identificador heredado **EN USO**, no renombrar
  sin migrar el endpoint del hub (161.97.67.63). Es la única referencia heredada
  que queda.
- `pppoe-server-options` / `radiusclient.conf` reales: cabecera **"Generado por
  Risp"** (2026-09-26), `radius_timeout 6`, `radius_retries 2`,
  `nas_identifier Risp`.
- `/etc/Risp-ppp-secrets.json` existe y está **EN USO** (`ppp.rs`,
  `SECRETS_JSON_PATH`): no es huérfano.

## Retirado (no existe en el sistema)

- Servicios, scripts y ficheros de configuración de versiones anteriores fueron retirados.
  El registro detallado (qué, cuándo y por qué) vive en `CHANGELOG.md` y en
  `Revision-risp.md` (§15–§18); no se repite aquí para no arrastrar nombres muertos.
- Estado actual relevante: cron **VACÍO** (0 tareas, sin recuperación automática del plano de
  gestión), MWAN 100 % nativo (nft `inet mwan`), bypass del portal en una sola lista
  (`bypass-ips.json`) y admin/portal solo en **:8081** / **:80**.
- `scripts/` versionados: Risp-red.start, ip-up/ip-down, interfaces.alpine, reboot-alpine.sh.

## ip-bindings.json — VACÍO desde 2026-10-07 (formato)

El operador eliminó desde el panel (Hotspot → IP Bindings) las EAP225 que
estaban en la lista de bypass. Estado real verificado en vivo 2026-10-07:
`/etc/Risp/ip-bindings.json` = `[]`, **0 reglas nft con comment `Risp-ib`**, sin
restos de esas IP/MAC en el ruleset y la API `/api/hotspot/ip-bindings` = `[]`.
Efecto: esos APs ya no tienen bypass IP+MAC; su tráfico al controlador sigue
cubierto por el bypass por IP/puertos (`bypass-ips.json` → comment
`Risp-bypass`), que es independiente de esta lista.

Formato de una entrada (para cuando haya que volver a añadir una):

```json
[
  {
    "comment": "AP-EAP225-Outdoor (controlador Omada)",
    "ip": "192.168.10.x",
    "mac": "aa:bb:cc:dd:ee:ff",
    "type": "bypassed"
  }
]
```


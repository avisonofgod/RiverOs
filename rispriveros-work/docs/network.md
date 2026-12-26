# Network — (actualizado 2026-09-26)

## Interfaces

| Interface | IP | Purpose | VLAN |
|---|---|---|---|
| eth0 | 192.168.2.102/24 | WAN1 | — |
| eth1 | 192.168.3.105/24 | WAN2 | — |
| eth2 | — | Bridge port (br0) — antes 192.168.30.1/24 | — |
| eth3 | — | Bridge port (br0) — antes 192.168.10.1/24 | — |
| br0 | 192.168.10.1/24 | Hotspot network (bridge eth2+eth3) | — |
| br0.881 | 192.168.20.1/24 | PPPoE VLAN (sobre bridge) | 881 |
| wg1 | 10.7.0.16/32 | WireGuard cliente -> 161.97.67.63:51820 (PSK) | — |
| wg0 | — | 10.8.0.3/24 | DESHABILITADA (dummy) | — |
| ppp0-pppN | 192.168.20.x/32 | PPPoE clients (per-interface) | — |
| ifb_br0 | — | IFB for upload shaping | — |

> FIX 2026-08-15: hotspot migrado de eth3 a bridge br0 (eth2+eth3 como ports).
> VLAN 881 (PPPoE) movida de eth3.881 a br0.881 — clientes PPPoE pueden llegar
> por eth2 O eth3 con tag 881. eth3.30 eliminada (conflicto IP con eth2).
> eth2/eth3 en `/etc/network/interfaces` como `inet manual` (ports del bridge).

## Multi-WAN (MWAN)

> NOTA 2026-09-03 (Opcion A, WG nativo): la default de la tabla MAIN
> (salida local: WG, RADIUS pppd, DNS) la define SOLO
> /etc/network/interfaces via `gateway` en eth0 (WAN1). Risp NO escribe
> rutas en la tabla main. El mwan (marcas/tablas wan1/wan2) aplica solo al
> trafico de CLIENTES.
> RECUPERACION: NO hay recuperación automática — 0 tareas cron, `/etc/periodic/*`
> vacíos y ningún watchdog/script externo. El reparto se aplica al arrancar Risp y
> en cada POST `/api/mwan/config`.

### Configuration (`/etc/Risp/mwan.json`)

```json
{
  "wans": {
    "wan1": { "iface": "eth0", "ip": "192.168.2.102", "gateway": "192.168.2.1", "mark": 1, "table": 10,
      "status": "up", "priority": 0, "weight": 1, "probe_target": "" },
    "wan2": { "iface": "eth1", "ip": "192.168.3.105", "gateway": "192.168.3.1", "mark": 2, "table": 20,
      "status": "up", "priority": 0, "weight": 1, "probe_target": "" }
  },
  "mode": "round-robin",
  "distribution": "50/50",
  "probe": { "enabled": true, "interval_s": 30, "fail_n": 2, "ok_n": 1, "extra_target": "" },
  "wg_iface": "wg1"
}
```

`mode`: `round-robin` (reparto por flujo nuevo segun `weight`, N WANs) |
`failover` (activo/pasivo: 100% a la WAN activa = menor `priority`, empate -> menor mark).
`probe`: sonda UNICA (`wan_health`) = ping al gateway + `probe_target` de la WAN (o el global);
histéresis `fail_n` fallos -> DOWN, `ok_n` exitos -> UP. `priority` solo ordena en failover.

### nftables Rules

```nft
table inet mwan {
    chain prerouting {
        type filter hook prerouting priority mangle; policy accept;
        iifname "wg*" ip daddr 10.7.0.0/24 accept
        iifname { "wg*", "eth1" } tcp dport { 443, 8082 } return   # DNAT remoto a equipo local
        # round-robin: por FLUJO NUEVO, proporcional a weight (2 WAN 1:1 = 0-49/50-99)
        ct state new meta mark set numgen random mod 100 map { 0-49 : 0x1, 50-99 : 0x2 }
        ct state new ct mark set meta mark
        # la respuesta que ENTRA por una WAN no se re-marca (evita routing loop)
        ct state established,related iif { "eth0", "eth1" } return
        ct state established,related meta mark set ct mark
    }

    chain postrouting {
        type nat hook postrouting priority srcnat; policy accept;
        oif eth0 meta mark 0x1 masquerade
        oif eth1 meta mark 0x2 masquerade
    }
}
```

NOTA 2026-09-13: el `jhash ip saddr` y el return por `ip daddr { redes }` son HISTORICOS
(eliminados). El return por `ip daddr` nunca matcheaba (mangle prerouting corre ANTES del
dstnat: la respuesta entra con dst = IP publica de la WAN) y provocaba ROUTING LOOP
(`site can't be reached`). La purga de conntrack al caer una WAN es SELECTIVA por mark.

REAL 2026-09-26 (verificado): `ip rule` = **1401 fwmark 0x1 → tabla `wan1`**,
**1402 fwmark 0x2 → tabla `wan2`**; `wan1` default via 192.168.2.1 dev eth0,
`wan2` default via 192.168.3.1 dev eth1.

### Distribution y failover (Pasos 1-3, 2026-09-11)

- `round-robin`: `numgen random mod 100 map { rangos }` sobre las WANs **UP**, rangos
  proporcionales a `weight` y la ULTIMA se lleva el resto (cubre 0..99 exacto) -> funciona
  con 2, 3 o N WANs (`distribution_map()` es funcion pura con tests).
- `failover`: UNA regla `ct state new meta mark set 0x<activa>` (activa = menor priority).
  Al caer la activa el trafico NUEVO pasa a la siguiente; al volver, retoma (preemption).
- Sticky por `ct mark`: el mark queda pegado al flujo (no cambia de WAN a mitad).
- Transicion UP->DOWN: `apply_nft_rules` -> `set_tunnel_fwmark` -> PURGA SELECTIVA
  `conntrack -D -m 0x<mark>/0xffffffff` (SOLO esa WAN) -> persistir. JAMAS flush global.
- `set_tunnel_fwmark`: `wg set wg1 fwmark 0x<mark de la WAN activa>` para que el TUNEL
  (acceso remoto) siga vivo si cae la WAN por la que salia; se re-aplica al boot/reconcile/POST.
- `apply_nft_rules` asegura para TODAS las WANs configuradas: entrada en
  `/etc/iproute2/rt_tables` (`ensure_rt_table`, deduplicado), ruta default de su tabla
  (`ensure_wan_route`), ip rule `prio 1400+mark` y masquerade (comment `Risp-wan-nat`).
  Sin `ensure_wan_route` una 3ª WAN quedaba con la tabla VACIA -> su trafico caia a main
  por eth0 sin masquerade = "la 3ª WAN no recibe trafico".
- Marks validos 1..110 (`flush_ip_rules` limpia prio 1400..1510); tablas por NOMBRE
  (`wan1`=10, `wan2`=20, ...) porque el speedtest las referencia.

### Cambio de IP de WAN desde el panel (v20260731-mwan)

Al cambiar la IP/gateway de una WAN en `/routing/mwan` (POST `/api/mwan/config`),
el backend aplica el cambio en TODAS las capas (commit `1419f03`):

```
POST /api/mwan/config  {wans:[{iface, ip, gateway, weight, table, mark}]}
  → Fase 1 (fuera del lock — MutexGuard no es Send):
      detect_iface_wan(iface) compara IP/gateway reales vs body
      si difieren → apply_wan_ip_change():
        1. ip -4 addr flush dev <iface>        ← BORRA TODAS las IPv4
        2. ip addr add <new>/<prefix> dev <iface>
        3. ip route replace default via <gw> dev <iface> table <N>  (tabla del mark)
        4. update_interfaces_conf(): reescribe address/gateway en /etc/network/interfaces
  → Fase 2 (lock corto): estado en memoria + apply_nft_rules() + write_state(mwan.json)
```

**PITFALL CRITICO — `ip addr del` de primary borra secondary del mismo prefijo:**
Con 2 IPs del mismo /24 (ej. .105 primary + .106 secondary), `ip addr del .105/24`
elimina TAMBIÉN la .106. Usar SIEMPRE `ip -4 addr flush dev <iface>` + `ip addr add`.

**Idempotente:** si la interfaz ya tiene SOLO la IP deseada, no toca nada.
**Recovery:** si la interfaz está sin IPv4, agrega la IP directo (prefix default /24).

### Archivos involucrados

| Archivo | Rol |
|---|---|
| `src/handlers/mwan.rs` | `apply_wan_ip_change()`, `update_interfaces_conf()`, POST refactorizado |
| `/etc/Risp/mwan.json` | Config MWAN (IP, gateway, mark, table) |
| `/etc/network/interfaces` | IP estática persistente (fuente de verdad al boot) |

## dnsmasq (DHCP only) + unbound (DNS)

REAL 2026-09-26: dnsmasq **`port=0`** (SIN DNS, solo DHCP). El DNS de los clientes
lo sirve **unbound** en `:53`
(tcp+udp; `access-control` 127/8, 192.168/16, 10/8 + `access-control-view "clientes"`
para 192.168.10.0/24 y 192.168.20.0/24, que incluye `adfiltro-zones.conf`).

```text
port=0
dhcp-authoritative
interface=br0
bind-interfaces
no-resolv
dhcp-range=interface:br0,192.168.10.2,192.168.10.245,5h
dhcp-option=br0,option:router,192.168.10.1
dhcp-option=br0,option:dns-server,192.168.10.1
dhcp-option=br0,138,161.97.67.63 # Risp-bypass   (Omada)
dhcp-option=br0,43,01:04:a1:61:43:3f # Risp-bypass (UniFi)
```

`/etc/resolv.conf` (resolvconf): nameserver 1.1.1.1 / 8.8.8.8 (no verificado en la
hoja v2). `/etc/dnsmasq.d/zz-Risp-pools.conf` figura en notas previas (no verificado
en la hoja v2; el código de Risp no escribe en /etc/dnsmasq.d/).

### DHCP Option 138 — RADIUS (hotspot)

El pool real de dnsmasq (gestionado por Risp via `/api/pools`) es:

```text
dhcp-range=interface:br0,192.168.10.2,192.168.10.245,5h
dhcp-option=br0,option:router,192.168.10.1
dhcp-option=br0,option:dns-server,192.168.10.1
dhcp-option=br0,138,161.97.67.63 # Risp-bypass   (Omada)
dhcp-option=br0,43,01:04:a1:61:43:3f # Risp-bypass (UniFi)
```

`option:router` y `option:dns-server` apuntan a la IP del bridge (192.168.10.1);
`138` informa al cliente el hub RADIUS (161.97.67.63) para WISPr. Las líneas 138/43
las regenera el backend desde `/etc/Risp/bypass-ips.json` (marcadas `# Risp-bypass`).

### DHCP Option 43/138 — Discovery Controladores (UniFi/Omada)

Dos mecanismos distintos (NO intercambiables):

- **Option 138 (Omada/TP-Link)**: IP directa — `dhcp-option=br0,138,161.97.67.63`.
  Formato CAPWAP segun FAQ TP-Link 1360. En la config real (verificado 2026-09-26).
- **Option 43 (UniFi)**: hex TLV OBLIGATORIO — `dhcp-option=br0,43,01:04:a1:61:43:3f`.
  `01:04` = sub-option 1 (IP controlador), len 4; `a1:61:43:3f` = 161.97.67.63
  en hex. NO se puede poner la IP directa: el AP espera el TLV y no
  interpreta 4 bytes crudos. Sin option 43, las APs UniFi no saben
  donde esta el controlador remoto (broadcast L2 no cruza al remoto).

```text
dhcp-option=br0,138,161.97.67.63 # Risp-bypass
dhcp-option=br0,43,01:04:a1:61:43:3f # Risp-bypass
```

Las APs reciben estas opciones al renovar su lease DHCP y conectan
automaticamente al controlador. REAL 2026-09-26: las DOS líneas están en
`/etc/dnsmasq.conf` (entradas Omada con `dhcp_option 138` y UniFi con `43` de
`bypass-ips.json`).

NOTA: `pools.rs` solo toca `dhcp-range`; las líneas `dhcp-option` marcadas
`# Risp-bypass` las reescribe `apply_bypass()` desde bypass-ips.json. El resto de
`/etc/dnsmasq.conf` se edita a mano.

### AdFiltro (unbound views) — IMPLEMENTADO en Risp (2026-10-07)

El filtrado DNS nativo ya tiene GENERADOR en el código: `src/handlers/adfiltro.rs`
(7 rutas `/api/adfiltro/*`) escribe `/etc/unbound/unbound.conf.d/adfiltro-zones.conf`
(incluido desde `unbound.conf` dentro de la `view` "clientes" = hotspot + PPPoE) y
las `dhcp-option`/`ms-dns` correspondientes. Detalle funcional: `docs/ADFILTRO.md`;
UI en **IP → AdFiltro**.

`/etc/Risp/adblock.json` (1086 B) REAL: `enabled true`, mode **`opcional`**
(estados: off / opcional / forzado), listas OISD (327 846, `enabled false`) y
StevenBlack (80 873, `enabled false`), **AdAway activa (6 540 zonas,
last_update 2026-10-06)**, whitelist/blacklist vacías, `dns_off` 9.9.9.9/1.1.1.1,
`auto_update true` cada 168 h, datos crudos en `/etc/Risp/adblock-data/`.
`zonas_cargadas` == `zonas_por_config` (6540) según `/api/adfiltro/status`.

El fichero viejo `/etc/unbound/unbound.conf.d/adblock.conf` (3,83 MB, 80 873
`local-zone`, 2026-08-30) **sigue en disco pero unbound NO lo incluye** (solo se
incluye `adfiltro-zones.conf`): es residuo inerte, no config activa.

## Known Issues

### igc eth0 "NO-CARRIER" — REVISADO 2026-09-03 (sospecha NO confirmada)
- Sintoma documentado antes: kernel reporta NO-CARRIER pero link
  funciona (workarounds por ping: 7a5fd10, 1d40f3b, ...).
- REVISION: la evidencia original era debil (posible desconexion
  REAL de cable en ese episodio). El incidente 2026-09-03 NO fue
  carrier: fue ISP de WAN1 caido con cable conectado (carrier=1).
- check_wan_ping (ping -I wan.ip al gateway) distingue ambos casos:
  carrier=0 + ping OK = driver falso; ping falla = caida real.
- sysctl net.ipv4.conf.eth0.ignore_routes_with_linkdown=1 se
  mantiene (con UN solo gateway en main no hay fallback que perder).
- PENDIENTE: verificacion fisica en sitio (cable/puerto switch eth0).

### MWAN init order bug (FIXED in fa9a048)

`sync_hotspot_wans()` was running BEFORE `init_hotspot_nft()`:
- Postrouting chain didn't exist yet → masquerade rules lost
- Hotspot clients couldn't NAT

Fix: Add masquerade rules unconditionally in `init_hotspot_nft()`.

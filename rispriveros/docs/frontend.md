# Frontend

## SPA Architecture

The admin interface is a single-page application at `http://10.7.0.16:8081/`.

### Entry Point

`templates/base.html` (layout: **topnav** en la parte SUPERIOR + **subnav** INFERIOR sticky) — carga `static/app.js`,
que contiene toda la logica de la SPA (navegacion `sw()` / `lp()`, cache API).
Las vistas son 10 paginas FUSIONADAS en `static/pages/*.html` (sub-paginas por tabs).
El viejo `app-v4.js` NO existe.

### Navigation

Two-level navigation:

1. **Dock** (bottom icons): 10 docks accessible via `sw(menu_id)`
2. **Subnav** (top tabs): Sub-pages within each dock via `lp(path)`

### Docks

| Dock | ID | Pages |
|---|---|---|
| Dashboard | `nav-dashboard` | Status overview, charts |
| Interfaces | `nav-interfaces` | List, MWAN, VLANs |
| IP | `nav-ip` | Addresses, Routes, ARP, DHCP, Pools, DNS |
| WireGuard | `nav-wireguard` | Interfaces, Peers |
| PPP | `nav-ppp` | Server, Secrets, Active, Logs, RADIUS Auth |
| Hotspot | `nav-hotspot` | Server, Cookies, Active, Logs, Bypass IPs, IP Bindings |
| RADIUS | `nav-radius` | Server status |
| Firewall | `nav-firewall` | nftables, Conntrack, Limits/Log |
| Bridge | `nav-bridge` | List, Ports, VLANs |
| System | `nav-system` | Identity, Resources, Clock, NTP, Users, Scripts, Scheduler, Logs, Files |

(MWAN no es un dock: vive DENTRO de Interfaces, `/interfaces/mwan`.)

### Navigation Functions

```javascript
sw('nav-hotspot')      // Switch to Hotspot dock (shows subnav)
lp('/hotspot/active')  // Load Active Sessions page
```

### Cache Busting

All JS/CSS includes `?t=TIMESTAMP` to force browser refresh. Meta tags in `index.html`:
```html
<meta http-equiv="Cache-Control" content="no-cache, no-store, must-revalidate">
<meta http-equiv="Pragma" content="no-cache">
```

### Hotspot Server Profiles Page — ELIMINADA (2026-08)

`static/pages/hotspot-server-profiles.html` ya no existe: los perfiles se
retiraron del producto. La config vive en `hotspot-server.json`
(idle_timeout, shared_users, rate_limit) + VSA RADIUS por sesion.
(actualizado 2026-09-25)

### Portal Templates (`static/hotspot/`)

| File | Purpose |
|---|---|
| `login.html` | Login page with verse box + username/password form |
| `alogin.html` | "Already authenticated" page |
| `status.html` | Session status with counters |
| `logout.html` | Logout confirmation |
| `js/versiculo-texto.js` | Verse display logic |
| `js/versiculos.json` | Verses database |

---

## Estado real 2026-09-13

* 10 docks: Dashboard, Interfaces (List/MWAN/VLANs), IP (Addresses/Routes/Pools/ARP/DHCP
  Leases/DNS), WireGuard (Interfaces/Peers), PPP (Server/Secrets/Active/Logs/RADIUS),
  Hotspot (Server/Cookies/Active/Logs/Bypass IPs/IP Bindings), RADIUS (Servers),
  Firewall (nftables/Conntrack/Limits), Bridge (List/Ports/VLANs), System (Identity/
  Resources/Clock/NTP/Users/Scripts/Scheduler/Logs/Files).
* 10 paginas fusionadas (`static/pages/`), 88 rutas en `src/main.rs` (75 con
  prefijo `/api/`); las rutas `/api/*` inexistentes devuelven 200 + HTML
  (fallback SPA), no 404. (actualizado 2026-09-25)
* Timers por pagina: cada sub-pestaña arma su `setInterval` y `*ClearTimers()` lo corta al
  cambiar de pestaña (base del "solo mientras la pestaña esta abierta" de las tablas
  en tiempo real).
* Tablas con medicion real 2026-09-13: `Hotspot > Activos` y `PPP > Activas`
  (columnas Plan ↓rate/ceil ↑rate/ceil y Real ↓/↑ Mbps; `⚡` = medicion en vivo).

---

## Estado real 2026-09-26 (barrido profundo v2)

* Sin cambios estructurales desde 2026-09-13: siguen **10 docks / 10 paginas
  fusionadas** en `static/pages/*.html` (sub-tabs via `lp()`), `static/app.js`
  como unica logica SPA. El viejo `app-v4.js` no existe.
* `static/pages/hotspot.html`: se limpiaron los textos/comentarios que aun
  citaban `walled-garden`/`controladores` (fusion vieja); ahora dicen "Bypass IPs
  (lista unificada)". El placeholder de la URL de polling conserva la ruta
  heredada `…/zpot-coa/sessions.php…` (EN USO, no renombrar sin migrar el hub).
* MWAN **no es un dock**: vive dentro de Interfaces (`/interfaces/mwan`).
* Admin SPA en `:8081`, portal hotspot en `:80` — `:8080` nunca existio.

# Lógica de Conexión Hotspot — Risp — (actualizado 2026-09-26)

> Documento de referencia (2026-08-04). Describe el flujo real del código
> (src/handlers/hotspot.rs) tras FIX-8, H1-H6.

## FLUJO BASE (aplica a todos los escenarios)

1. Cliente WiFi -> DHCP -> IP 192.168.10.x (dhcp-range real .2-.245, 5h)
2. Navega HTTP :80 -> nft prerouting br0 (FIX 2026-08-15: antes eth3):
   - IP.MAC en @hotspot_auth -> return (sigue sin portal)
   - si no -> redirect al portal (192.168.10.1)
3. Login OK (portal_auth) = 4 acciones:
   a. radius_auth: Access-Request UDP RADIUS:1812
      (timeout 3s async, username UPPERCASE)
   b. apply_qos: clases tc (down br0, up ifb_br0)
      rate/ceil del VSA (ej "1M/4M 2M/5M")
   c. add_bypass_nft: IP.MAC -> set hotspot_auth timeout 24h
   d. send_accounting Start -> RADIUS:1813
4. Cada 60s (interim global FIX-8):
   lee tc rx/tx -> send_accounting Interim -> idle check ->
   reauth RADIUS -> renovar set nft si falta <2h (H4)
5. Desconexion (session_disconnect_internal): accounting Stop
   (cause 1 user / 4 idle / 5 reauth-reject / 6 admin),
   borra nft element + tc classes, flush conntrack, del store

## ESCENARIO 1 — PRIMER CLIENTE SIN COOKIE

- Redirect -> portal_root: sin sesion, sin cookie -> login.html
- POST /hotspot/portal/auth:
  - RADIUS valida (Access-Accept trae QoS + idle_timeout)
  - H3: misma MAC con IP vieja? no -> skip
  - H6: shared_users alcanzado? si -> reemplaza la mas antigua
  - crea HotspotSession + save a disco
  - QoS tc + bypass nft + accounting Start
  - crea cookie hs_session = base64(user:mac)   [el password NO viaja]
    -> Set-Cookie browser + save_cookie_entry (7 dias)
  - sirve alogin.html -> navega libre

## ESCENARIO 2 — CON COOKIE

Caso A: ya tiene sesion activa -> alogin.html (sin RADIUS)
Caso B: cookie pero sin sesion (cerro browser / reinicio):
  - base64 -> user:mac_cookie
  - get_mac_from_arp(IP) == MAC_cookie? si difiere -> login
  - cookie_entry_exists (server-side)? si NO -> login
    "Cookie no valida" + limpia cookie browser
  - radius_auth re-auth completo:
    Reject -> login + limpia cookie
    Accept -> H3 -> H6 -> NUEVA sesion (QoS+bypass+Start)
  - alogin.html -> entra SOLO sin credenciales

## ESCENARIO 3 — SE CONECTA, SE VA, VUELVE (mismo dispositivo)

- "Se va" sin logout: sesion queda + set nft (24h);
  el interim la expulsa por idle (default 10 min)
  con accounting Stop cause 4. Cookie server-side SOBREVIVE.
- "Vuelve" en < 10 min: sesion activa -> alogin (sigue)
- "Vuelve" despues del idle: -> ESCENARIO 2B (reauth auto)
- "Vuelve" con IP nueva (DHCP renew): H3 cierra la vieja
  (misma MAC) con Stop cause 1 -> crea la nueva
- "Vuelve" tras LOGOUT explicito: H2 elimino la cookie ->
  login MANUAL (no hay auto-login)

## ESCENARIO 4 — DIFERENTE DISPOSITIVO (mismo usuario)

- B (MAC_B != MAC_A) hace login:
  - radius_auth OK
  - H3: MAC distinta -> no toca sesion de A
  - H6 shared_users:
    limite=1 -> cuenta 1 sesion (A) >= 1 -> CIERRA A (Stop)
      -> B TOMA SU LUGAR (el login nuevo GANA)
    limite=2 -> cierra solo si hay >= 2 (la mas antigua)
  - B crea su sesion + cookie propia (MAC_B)
- Interim con 2 dispositivos: reauth usa la cookie del user
  (mismo password) -> ambas sesiones viven si RADIUS acepta
- Logout de B (H2): elimina SOLO cookie MAC_B + sesion de B
  -> A sigue intacto (cookie MAC_A)

## NOTAS CLAVE

- Cookie = auto-login del MISMO dispositivo (MAC en la cookie)
- La MAC es el ancla de identidad del dispositivo
- H6 shared_users: el login nuevo GANA (reemplazo FIFO de la
  sesion mas antigua del mismo usuario; nunca rechaza).
  limite=0 = sin limite (multi-dispositivo total)
- Set nft expira a 24h; H4 lo renueva (delete+add) cuando
  falta <2h y hay trafico — 1 vez por sesion cada 22-24h
- Sesion fantasma (se fue sin logout): la expulsa idle (10 min)
  o reauth (cookie expirada/eliminada -> cause 6)
- RADIUS recibe: Start (login), Interim (60s), Stop (corte)
  con cause exacto (1/4/5/6) — facturacion y saldo en server
- Seguridad (H1/H2): logout y disconnect solo afectan la sesion
  del PEER; disconnect admin restringido a WG/LAN/localhost (403
  para clientes hotspot)
- El hub RADIUS (161.97.67.63) responde auth pero NO Accounting-Response (:1813):
  el Start/Interim/Stop se envian igual y el hub registra la sesion (ver radius.md)
- Datos REALES 2026-09-26: dhcp-range br0 = .10.2-.10.245 (5h); dnsmasq `port=0`
  (SOLO DHCP) y el DNS lo sirve unbound en :53; ~11 sesiones hotspot activas (2026-10-07)
## Logs de reautenticación por cookie (H26, 2026-09-26)

Formato canónico, una línea por evento, en `/tmp/Risp.log` (y por tanto en la pestaña
**Hotspot → Logs**, cuyo filtro incluye `COOKIE`):

| Línea | Cuándo | Lectura |
|---|---|---|
| `[HOTSPOT-COOKIE] cookie ok user=X mac=Y ip=Z via=ROOT\|FALLBACK (redirect a portal)` | cookie válida, se redirige al portal | el cliente viene con cookie; va a completar el reauth |
| `[HOTSPOT-COOKIE] reauth ok user=X mac=Y ip=Z up=… down=… (RADIUS re-auth)` | RADIUS aceptó y la sesión quedó creada | **acceso por cookie confirmado** |
| `[HOTSPOT-COOKIE] cookie fallo user=X mac=Y ip=Z motivo=no-existe-server-side via=…` | la cookie existe en el navegador pero no server-side (borrada por admin o expirada) | pedir login de nuevo |
| `[HOTSPOT-COOKIE] reauth fallo … motivo=no-existe-server-side` | idem, ya en `/hotspot/portal` | pedir login |
| `[HOTSPOT-COOKIE] reauth fallo … motivo=sin-password-server-side` | hay cookie pero no hay password guardado para ese user+MAC | revisar `/etc/Risp/hotspot-cookies.json` |
| `[HOTSPOT-COOKIE] reauth fallo … motivo=mac-no-coincide arp=X` | la MAC del ARP del peer no es la de la cookie (equipo distinto, `sin-arp` si no hay entrada) | no es el mismo dispositivo |
| `[HOTSPOT-COOKIE] reauth fallo … motivo=radius-rechazo msg=…` | RADIUS rechazó (usuario inexistente, sin saldo, credencial cambiada) | el `msg` trae el motivo del hub |

Diagnóstico rápido: `grep HOTSPOT-COOKIE /tmp/Risp.log | tail -20` (o la pestaña Hotspot → Logs).
OJO: la pestaña muestra las últimas 80 líneas del filtro, así que en horas de mucho tráfico los
eventos de cookie pueden quedar fuera de esa ventana; para auditoría usar el `grep` directo.
### Tope de cookies = `shared_users` (H28, 2026-09-26)
El número que se ponga en **Hotspot → Server → Shared users** gobierna a la vez las sesiones
simultáneas y las cookies por usuario:

| `shared_users` | Sesiones simultáneas | Cookies guardadas por usuario |
|---|---|---|
| 0 | sin tope | sin tope |
| 1 | 1 | 1 (la última MAC que se loguea) |
| 2 | 2 | 2 (los 2 equipos tienen su cookie → sin alternancia) |
| N | N | N; el equipo N+1 expulsa la sesión más antigua y pierde su cookie |

Al **guardar** la config: subir el valor no borra nada; **bajarlo poda** inmediatamente lo ya
guardado (`[COOKIE] Poda por shared_users=N: A -> B cookies`). Cada guardado de cookie deja el
tope en vigor en el log: `[COOKIE] Guardada: X mac=Y … (tope shared_users=N; usuario A -> B cookies)`.


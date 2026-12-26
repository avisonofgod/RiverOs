# REVISIÓN COMPLETA — WireGuard + Panel

Actualizado 2026-12-16 (sustituye al estado del 2026-09-26).
Estado: RED y PANEL re-hechos el 2026-12-15/16 (wg1 cliente, enable/disable).

---

## 1. ESTADO ACTUAL (verificado en vivo 2026-12-16)

- **wg1 (ACTIVA, gestión)**: `10.7.0.16/32`, ListenPort 51821, MTU 1420, SIN DNS.
  Peer hub: pubkey `MssWKvpkYrh4CZZDa4ScioPLyINtye+afY2FShwwfCQ=`,
  Endpoint **161.97.67.63:51820**, `PresharedKey` (en el json), `AllowedIPs 10.7.0.0/24`,
  `PersistentKeepalive 25`. fwmark `0x1` (lo ancla MWAN; `mwan.json` `wg_iface = wg1`).
  Pubkey local: `Vb08D1Q1BQYBbVWlW1gJEzeiVyZ9Drwuo+YNvTSx3GE=`.
  Navegador/PC cliente: `10.7.0.14/24` -> `http://10.7.0.16:8081`.
- **wg0 (DESHABILITADA)**: dummy `10.8.0.3/24`, ListenPort 51820, peer ficticio;
  `enabled=false` en `/etc/Risp/wg-peers-wg0.json`, `.conf` sin `[Peer]`.
  (La wg0 real 10.7.0.5 -> hub 95.111.238.114:51820 se retiró el 2026-12-15.)
- Acceso al panel: `http://10.7.0.16:8081` (túnel wg1) o por WAN
  `http://192.168.3.105:8081` / `http://192.168.2.102:8081` (si wg1 está caída).
- Persistencia: stanza por interfaz en `/etc/network/interfaces`
  (`auto wgN` + `pre-up wg-quick up wgN` / `post-down wg-quick down wgN`).
  `wg-quick` NO está en rc-update ni hay `/etc/init.d/wg-quick.*` (se limpia solo).
- Peers persistidos en `/etc/Risp/wg-peers-<n>.json` (0600, atómico) con
  `public_key`, `allowed_ips`, `endpoint`, `preshared_key`, `persistent_keepalive`, `enabled`.
- `GET /api/wireguard/interfaces` enumera `/etc/wireguard/*.conf` + kernel y devuelve
  `enabled`, `dns` y `mtu` reales del `.conf` (`status=down` si no está en kernel).

PALABRAS CLAVE: wg1 = gestión (10.7.0.16) · AllowedIPs 0.0.0.0/0 permitido ·
solo se rechaza `::/0` · `enabled` por interfaz y por peer · sin DNS en el .conf.

## 2. INCIDENTES Y LECCIONES (histórico, siguen vigentes)

### 2.1 Key rotada sin avisar (2026-08-07)
- Síntoma: handshake viejo (12h), transfer sin crecer, ping/SSH muertos.
- Causa: private key local cambió sin actualizar el peer del otro lado.
- Diagnóstico: comparar pubkey local (`wg show` / `/api/wireguard/interfaces`) con el peer.
- Lección: si no hay handshake y nadie tocó config, sospechar key rotada.

### 2.2 NAT del cliente con puertos rotativos (2026-08-07)
- Timeouts intermitentes con handshake fresco -> NAT que rota puerto origen.
- Fix: `PersistentKeepalive 25` en ambos lados. No quitarlo nunca.

### 2.3 Incidente wg1 (2026-08-05, histórico)
- `Address 10.7.0.12/24` creó ruta `10.7.0.0/24` por wg1 -> capturó la VPN de gestión.
- `AllowedIPs 0.0.0.0/0` = full tunnel -> rompió la salida.
- `wg0.conf` sobreescrito perdiendo el peer -> handshake OK pero datos descartados.
- Lección: cuidado con /24 en Address y con /0 (hoy /0 SÍ se permite, pero bajo
  decisión explícita: en wg1 se usa `10.7.0.0/24`; el full-tunnel solo tendría sentido
  en una interfaz cliente con ruta dedicada, no en la de gestión).

## 3. PANEL — CAPACIDADES ACTUALES (2026-12-16)

- `POST /api/wireguard/interfaces`: crea (nombre validado; Address CIDR válido de
  cualquier prefijo; privkey vacía = `wg genkey`; **no escribe DNS**); escribe
  `.conf` (0600) + `wg-peers-<n>.json` + stanza de boot.
- `DELETE /api/wireguard/interfaces`: elimina iface, `.conf`, json y stanza.
- `POST /api/wireguard/interfaces/enable|disable`: enable = `wg-quick up <n>`
  (crea iface, aplica direcciones y rutas del `.conf`); disable = `wg-quick down <n>`
  (conserva `.conf` y json; quita la stanza de boot). Sin protección especial de wg0.
- `GET /api/wireguard/peers/:name`: peers vivos (`wg dump`) + peers persistidos que
  no están en kernel; incluye `enabled`, `preshared_key`, `persistent_keepalive`.
- `POST /api/wireguard/peers/add`: alta/edición (misma pubkey se reemplaza). AllowedIPs
  obligatorio; solo se rechaza `::/0`. Persiste aunque la interfaz esté deshabilitada.
- `POST /api/wireguard/peers/delete`: quita del kernel (si vive) y del json.
- `POST /api/wireguard/peers/enable|disable`: marca `enabled`; disable lo saca del
  kernel y del `.conf`; enable lo re-aplica si la interfaz vive.
- UI (`static/pages/wireguard.html`): sin campo DNS; badge enabled/disabled y botón
  Enable/Disable por interfaz; **peers de todas las interfaces en una sola tabla**
  con columna Interface, Enable/Disable y [x] por peer; el modal de alta pide Interface.

## 4. PUNTOS A REVISAR

### 4.1 Interfaz de gestión (hoy wg1)
- Address /32, puerto propio (51821; 51820 lo tiene wg0), MTU 1420, sin DNS.
- Peer hub (`161.97.67.63:51820`) con PSK y keepalive 25 SIEMPRE presente.
- Verificar: `wg show wg1` handshake < 1 min; `ip route` 10.7.0.0/24 dev wg1;
  fwmark 0x1; `/api/wireguard/interfaces` con enabled=true.
- Tras deshabilitar wg1 se entra por WAN (192.168.3.105:8081 / 192.168.2.102:8081).

### 4.2 Interfaces nuevas (wg2...)
- Address /32 (o /24 si es red propia, p.ej. dummy); puerto distinto por interfaz.
- Persistencia = stanza en `/etc/network/interfaces` (un solo owner).

### 4.3 Peers
- AllowedIPs: `10.7.0.0/24` (red de gestión) o la subred que corresponda; `::/0` prohibido.
- PSK igual en ambos lados; keepalive 25 si hay NAT.
- Para acceso remoto a CPE (`/ip/remote`): el DNAT 8082 usa `iifname { "wg*", "eth1" }`
  y MWAN exime los puertos 443/8082 del reparto (ver `Revision-risp.md` §21 / CHANGELOG 2026-12-16).

### 4.4 Diagnóstico de túnel caído
1. Handshake viejo -> key rotada o peer mal (comparar pubkeys).
2. Handshake fresco pero TCP no fluye -> NAT rotativo (keepalive) o firewall.
3. Ver `wg show <n>`; `ip route | grep 10.7`; `ip rule`; `mwan.json` `wg_iface`.
4. Si intervenir puede cortar el acceso: recordar que queda la vía WAN.

### 4.5 Seguridad
- API admin sin auth (P0 transversal, pendiente global).
- `.conf` y `wg-peers-<n>.json` 0600; private key nunca se expone por API.
- `peers()` devuelve `preshared_key` al navegador (B9, pendiente).

## 5. ESCENARIOS

A. Túnel caído sin tocar nada -> key rotada o peer ausente: comparar pubs y revisar json.
B. Intermitencia con handshake fresco -> NAT rotativo: keepalive 25.
C. Alta desde panel -> `POST /api/wireguard/interfaces` + `peers/add`; verificar handshake.
D. Address /24 -> permitido hoy, pero solo para redes propias que no pisen 10.7.0.0/24.
E. AllowedIPs /0 -> permitido; usar con criterio (excluye la mgmt en la práctica por ruta).
F. Borrar cualquiera (incluida wg0) -> permitido desde panel (ya no hay protección).
G. Dos interfaces con la misma IP /32 -> la segunda falla al agregar.
H. Reinicio de Alpine -> cada interfaz habilitada sube por su stanza de `interfaces`.
I. Interfaz deshabilitada -> aparece en la UI como `disabled/down` con botón Enable;
   `wg show interfaces` no la lista; su `.conf`/json siguen.

## 6. VERIFICACIÓN TRAS CAMBIOS

- `wg show <iface>`: handshake reciente, endpoint, allowed-ips, keepalive, PSK.
- `ip route` 10.7.0.0/24 dev wg1; `ip route get 161.97.67.63` por eth0.
- `/api/wireguard/interfaces` con `enabled`/`dns`/`mtu` correctos.
- Panel por túnel (10.7.0.16:8081) y por WAN (192.168.3.105:8081) si wg1 se deshabilita.
- Tras reiniciar Risp: `wg show interfaces` mantiene las habilitadas; las reglas
  remotas se re-aplican (`[REMOTE] arranque: ...`).

## 7. ESTADO DEL COMPONENTE
- WireGuard PANEL: re-hecho 2026-12-15/16 (enable/disable iface+peer, sin DNS,
  AllowedIPs, stanza de boot, peers unificados). Commit: ver CHANGELOG 2026-12-15.
- WireGuard RED: wg1 operativa (10.7.0.16 -> 161.97.67.63), wg0 deshabilitada.
- Detalle de sesión: CHANGELOG 2026-12-15/16 y `Revision-risp.md` §21 (los planes de
trabajo se eliminaron al aplicarse; quedan en el historial git).

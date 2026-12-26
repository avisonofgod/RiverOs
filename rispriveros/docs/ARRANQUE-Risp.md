# ARRANQUE DE SESION — Risp

Gestor ISP en Rust (axum 0.7 + tokio). Portal hotspot :80, admin SPA :8081.
Identificadores funcionales: rutas /root/Risp/, binario Risp, repo Risp.git,
NAS-Identifier Risp.

## NUEVA SESION — leer en este orden
1. ESTE archivo (docs/ARRANQUE-Risp.md) — estado actual + reglas.
2. `CHANGELOG.md` (top) — ultimos cambios, commits y verificaciones.
3. `docs/GUIA-SISTEMA.md` — arquitectura, servicios, configs, despliegue.
4. `docs/architecture.md` + `docs/backend.md` + `docs/frontend.md`.
5. Skills Hermes del proyecto (si el agente los tiene):
   `skill_view(name='risp')` y `skill_view(name='risp-spa-frontend')`
   — contienen TODAS las lecciones/pitfalls historicas con refs.

## ESTADO ACTUAL (verificado 2026-09-26)
- Runlevel `default`: acpid crond dnsmasq local ntpd sshd unbound.
  Puertos: :22 sshd · :53 unbound · :67/udp dnsmasq (br0) · :80 portal ·
  :8081 admin/API · 51820/udp WireGuard. 88 rutas (75 /api); rutas /api
  inexistentes devuelven 200 + HTML (fallback SPA), no 404.
- Arranque: /etc/local.d/Risp-red.start. El cron NO tiene tareas (0): sin
  vigilancia automatica. PPP master REAL:
  `pppoe-server -I br0.881 -N 101 -m 1412 -q /usr/sbin/pppd -L 192.168.20.1 -R 192.168.20.100`
  (N=101 = pool .100-.200 de ppp-radius.json); reinicio =
  `ppp::pppoe_restart_native` (sin servicio OpenRC).
- DNS: unbound :53 (resolutor); dnsmasq `port=0` (SOLO DHCP, sin DNS).
  DHCP br0 .10.2-.245, 5h.
- WireGuard: wg1 10.7.0.16/32 :51821 MTU 1420 -> hub 161.97.67.63:51820 (PSK,
  AllowedIPs 10.7.0.0/24, keepalive 25); sube por la stanza wg1 de
  /etc/network/interfaces (servicio networking). wg0 deshabilitada (dummy 10.8.0.3/24).
- MWAN: marcas 1/2 (numgen random 50/50), ip rules 1401/1402 → tablas
  wan1/wan2; la tabla inet mwan acepta 10.7.0.0/24 desde iif wg* y exime 443/8082 desde wg*/eth1 (DNAT remoto).
- QoS PPP: `tc htb` sobre `ifb_pppN` con rate/ceil del VSA RADIUS.

### Detalle (2026-08-16, tras fixes dnsmasq/Omada)
- Hotspot en BRIDGE br0 (eth2+eth3, 192.168.10.1/24). PPPoE en br0.881
  (192.168.20.1/24). VLAN 881 = br0.881. eth3.881/eth3.30 ELIMINADAS.
- DHCP/dnsmasq: interface=br0, option 138 = 161.97.67.63 (Omada) +
  option 43 = 01:04:a1:61:43:3f (UniFi, hex TLV = 161.97.67.63, FIX
  2026-08-20). Si la
  interfaz del hotspot cambia, Risp la sincroniza NATIVAMENTE
  (`dns::sync_dnsmasq_iface`; al boot + POST /api/hotspot/server; el
  script Risp-sync-dnsmasq.sh fue eliminado 2026-08-24). Socket correcto:
  `ss -ulnp | grep ':67 '` -> 0.0.0.0%br0:67.
- Controladores Omada/UniFi 161.97.67.63 (TCP 29810-29814, 8043/8088/8843;
  UDP 27001, 3478, 10001, 123) van en el bypass pre-auth generado desde
  /etc/Risp/bypass-ips.json (7 entradas, comment nft `Risp-bypass`).
- APs: **7x EAP225-Outdoor** (verificado 2026-10-07: .10 .51 .113 .119 .129 .186 .211)
  + TL-WR840N (.240) + Archer_C9 (.69) con lease; conectados
  al controlador (inform :29814). Verificar con tcpdump host 161.97.67.63.
- RADIUS: 161.97.67.63:1812 (auth) / 1813 (acct). Secret propio del sistema
  (en /etc/Risp/*.json, 0600; NO es 'CAMBIAME'). NAS-Identifier 'Risp'.
  PPP: auth via RADIUS (plugin radius.so + require-mschap-v2); chap-secrets
  existe pero es el respaldo generado por Risp (fallback_local=false).
- CoA: mode poll (http://161.97.67.63/zpot-coa/sessions.php?secret=...).
  La ruta `/zpot-coa/` es un identificador heredado EN USO (no renombrar sin
  migrar el endpoint del hub).
- Endpoints API vivos (NO borrar): /api/ppp/qos/radius y /api/ppp/qos/cleanup
  (los llaman /etc/ppp/ip-up e ip-down EN ALPINE, fuera del repo).

## REGLAS DE TRABAJO (criticas)
- ALPINE 10.7.0.16 = UNICO servidor que compila y ejecuta el backend.
  PC LOCAL (host del agente) = solo edicion y git. NUNCA compilar/correr
  backend en el PC. ssh: `SSHPASS='rivera' sshpass -e ssh root@10.7.0.16`.
  (No existe alias 'Alpine' en ~/.ssh/config.)
- Verificacion CANONICA = remota (Alpine + browser real). NO usar
  `hermes verify` (regla del usuario; .hermes/environment.json protegido).
- Flujo frontend: editar static/ o templates/ -> git push -> Alpine git pull
  -> CERRAR pestana + Ctrl+Shift+R (cache agresivo). NO rebuild.
- Flujo backend: editar src/ -> push -> Alpine pull -> `touch src/...rs`
  (forzar rebuild) -> `cargo build --release` (>5s, no cache) ->
  `stat -c '%y' target/release/Risp` (binario mas nuevo que el fuente) ->
  kill PID (ss -tlnp, NUNCA pkill -f) -> setsid ... > /tmp/Risp.log 2>&1 &
  (NO `nohup ... &` por ssh suelto: el proceso muere al cerrarse la sesion)
  -> curl verify -> browser verify.
- smart-approval bloquea `python3 -c` en comandos ssh -> usar
  `python3 -m json.tool` o leer el JSON crudo. SSH largos: script en /tmp.
- BusyBox: NO grep -P / -oP; NO pkill -f (mata el shell ssh); PID con
  `ss -tlnp | grep 8081 | grep -o 'pid=[0-9]*' | head -1 | cut -d= -f2`.
- Tras cada cambio: docs/CHANGELOG + commit (hash real, amend ANTES del
  primer push; si ya pusiste, force-with-lease para reemplazar el propio).
- Warnings de build (39, unused imports/base64 deprecated) son PRE-EXISTENTES.
- Al borrar endpoints/funciones: grep en repo Y en Alpine (scripts sueltos).
- qos RADIUS: tokens[0]=rate tokens[1]=ceil. Cookie hs_session=base64(user:mac)
  (password server-side). Sesion pertenece a la MAC, no a la IP.

## Enlaces rapidos
- Admin SPA: http://10.7.0.16:8081/ | portal: http://10.7.0.16/
- Log runtime: /tmp/Risp.log. Configs: /etc/Risp/*.json, /etc/dnsmasq.conf.
- Repo GitHub: git@github.com:avisonofgod/Risp.git (rama main, key hermes-ispar).

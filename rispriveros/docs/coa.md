# CoA / Desconexión Remota — Risp — (actualizado 2026-10-07)

> Documento 2026-08-04. Mecanismo para que el server RADIUS cierre sesiones
> locales del hotspot (caso G4RP: RADIUS cerró con Lost-Carrier pero Risp
> seguía con la sesión activa y el cliente navegaba sin que se cuente).

> ESTADO REAL 2026-09-26 (verificado): `/etc/Risp/hotspot-server.json` tiene
> `coa_enabled: true`, `coa_mode: "poll"` y `coa_poll_url`
> `http://161.97.67.63/zpot-coa/sessions.php?secret=<real>` (endpoint real del hub
> 161.97.67.63). La ruta `/zpot-coa/` es un **identificador heredado EN USO, no
> renombrar sin migrar el endpoint**. El MODO 1 (WireGuard/UDP 3799) NO está
> verificado en uso.

## CÓMO FUNCIONA

Risp expulsa una sesión local por 4 vías: idle-timeout (interim), ARP
FAILED/INCOMPLETE, reauth Reject, y CoA/Desconexión remota. Este doc cubre
la 4ª: el server RADIUS avisa a Risp que una sesión se cerró.

## MODO 1 — WIREGUARD (UDP 3799, Disconnect-Request RFC 5176)

- Risp escucha en UDP 3799 (listener CoA/Disconnect).
- Acepta paquetes SOLO de: servidor RADIUS configurado (cfg.radius) o cualquier
  origen del tunel VPN `10.7.` (el codigo usa `is_vpn = src_ip.starts_with("10.7.")`
  = todo `10.7.0.0/16`, no solo el /24 — `hotspot.rs:3278`).
- El server manda Disconnect-Request (code 40) con User-Name / Framed-IP /
  Acct-Session-Id → Risp mata la sesión (store + nft + tc + Stop cause 6)
  y responde Disconnect-ACK (41) con Response Authenticator MD5.
- DESTINO: la IP WireGuard del NAS (se muestra en la UI /hotspot/server,
  p.ej. 10.7.0.16:3799).
- REQUISITO: el server RADIUS debe poder alcanzar esa IP (peer wg o NAT).

## MODO 2 — POLLING HTTP (opción C, sin UDP entrante)

- Risp consulta cada 30s un endpoint del server RADIUS que devuelve las
  sesiones ACTIVAS (acctstoptime IS NULL) del NAS.
- Las sesiones locales que YA NO están en esa lista fueron cerradas por
  RADIUS (Lost-Carrier/saldo/admin) → Risp las expulsa (cause 2).
- VENTAJA: NO necesita reachability entrante (Risp ya sale a internet
  hacia el server). Es la opción recomendada si no hay VPN.

### CÓDIGO DEL ENDPOINT (en el hub RADIUS 161.97.67.63 + MySQL)

Archivo: `/var/www/html/zpot-coa/sessions.php` (en el hub 161.97.67.63). La ruta
`/zpot-coa/` es un **identificador heredado EN USO, no renombrar sin migrar el
endpoint**.

```php
<?php
// Risp CoA polling endpoint — devuelve las sesiones ACTIVAS del NAS Risp
// (radacct con acctstoptime IS NULL). Risp consulta este endpoint cada 30s
// y expulsa sus sesiones locales que RADIUS ya cerro (Lost-Carrier, saldo...).

$SECRET = "CAMBIAME";   // pon aqui el secret real (vive en /etc/Risp/hotspot-server.json
                        // coa_poll_url; NO versionar. R2 2026-08-24: eliminado de docs).

if (!isset($_GET['secret']) || $_GET['secret'] !== $SECRET) {
    http_response_code(403);
    exit('forbidden');
}

$mysqli = @new mysqli("127.0.0.1", "radius", "CAMBIAME", "radius");
if ($mysqli->connect_error) {
    http_response_code(500);
    exit('db error');
}

// Solo sesiones del NAS de Risp (NAS-IP-Address = 192.168.10.1) activas
$r = $mysqli->query(
    "SELECT username, framedipaddress, acctsessionid
     FROM radacct
     WHERE acctstoptime IS NULL
       AND nasipaddress = '192.168.10.1'
     ORDER BY acctstarttime"
);

$out = array();
if ($r) {
    while ($row = $r->fetch_assoc()) {
        $out[] = array(
            "username"        => $row["username"],
            "framedipaddress" => $row["framedipaddress"],
            "acctsessionid"   => $row["acctsessionid"],
        );
    }
}
$mysqli->close();

header('Content-Type: application/json');
echo json_encode($out);
```

### INSTALACIÓN DEL ENDPOINT

```
ssh root@161.97.67.63
mkdir -p /var/www/html/zpot-coa
# subir sessions.php (scp) y luego:
chown www-data:www-data /var/www/html/zpot-coa/sessions.php
chmod 644 /var/www/html/zpot-coa/sessions.php
# prueba:
curl 'localhost/zpot-coa/sessions.php?secret=CAMBIAME'   # -> []
curl -o /dev/null -w '%{http_code}\n' localhost/zpot-coa/sessions.php  # -> 403
```

### CONFIGURACIÓN EN RISP (UI /hotspot/server)

- CoA / Desconexión remota: Activado
- Modo CoA: WireGuard (UDP 3799) o Polling HTTP
- URL Polling (modo poll): http://161.97.67.63/zpot-coa/sessions.php?secret=<real>
  (el secret real vive en /etc/Risp/hotspot-server.json; `CAMBIAME` es solo placeholder)
- En modo WireGuard la UI muestra la IP wg destino (ej 10.7.0.16:3799)

## NOTAS

- El listener UDP (modo WireGuard) y el polling (modo poll) son mutuamente
  excluyentes: solo corre el del modo seleccionado.
- cause usado: 2 (Lost-Carrier) en polling/ARP, 6 (Admin-Reset) en
  Disconnect-Request.
- Si el server RADIUS no tiene peer wg para el NAS, usar modo Polling.

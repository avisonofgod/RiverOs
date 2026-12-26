use axum::{Json, http::StatusCode};
use tokio::process::Command;
use serde::{Serialize, Deserialize};
use axum::extract::Path;

#[derive(Serialize)]
pub struct WgInterface {
    pub name: String,
    pub public_key: String,
    pub private_key: String,
    pub listen_port: u16,
    pub address: String,
    pub dns: String,
    pub mtu: u16,
    pub peers_count: usize,
    pub status: String,
    pub enabled: bool,
}

/// Lee el bloque [Interface] de /etc/wireguard/<name>.conf como mapa clave->valor
fn read_conf_fields(name: &str) -> std::collections::HashMap<String, String> {
    let mut m = std::collections::HashMap::new();
    if let Ok(txt) = std::fs::read_to_string(format!("/etc/wireguard/{}.conf", name)) {
        for line in txt.lines() {
            let t = line.trim();
            if t == "[Interface]" { continue; }
            if t.starts_with('[') { break; } // [Peer] u otra seccion
            if let Some((k, v)) = line.split_once('=') {
                m.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    m
}

/// GET /api/wireguard/interfaces — interfaces vivas (kernel) + configuradas
/// (/etc/wireguard/*.conf). Una interfaz "disabled" (no existe en kernel) se
/// lista igual, con enabled=false, leyendo los datos del .conf.
pub async fn list() -> Result<Json<Vec<WgInterface>>, (StatusCode, String)> {
    let output = Command::new("sh")
        .args(["-c", "wg show interfaces 2>/dev/null || true"])
        .output()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let live_raw = String::from_utf8_lossy(&output.stdout);
    let live: Vec<String> = live_raw.split_whitespace().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect();

    // Configuradas en disco
    let mut names: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/etc/wireguard") {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("conf") {
                if let Some(st) = p.file_stem().and_then(|s| s.to_str()) {
                    names.push(st.to_string());
                }
            }
        }
    }
    for n in &live {
        if !names.contains(n) { names.push(n.clone()); }
    }
    names.sort();

    let mut interfaces = Vec::new();
    for name in names {
        let is_live = live.contains(&name);
        let cf = read_conf_fields(&name);
        if is_live {
            let info = Command::new("sh")
                .args(["-c", &format!("wg show {} 2>/dev/null || true", name)])
                .output()
                .await
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                .unwrap_or_default();

            let mut public_key = String::new();
            let mut listen_port = 0u16;
            let mut peers = 0usize;
            for line in info.lines() {
                let t = line.trim();
                if t.starts_with("public key:") {
                    public_key = t.trim_start_matches("public key:").trim().to_string();
                } else if t.starts_with("listening port:") {
                    listen_port = t.trim_start_matches("listening port:").trim().parse().unwrap_or(0);
                } else if t.starts_with("peer:") {
                    peers += 1;
                }
            }
            let addr_out = Command::new("sh")
                .args(["-c", &format!("ip -o -4 addr show {} 2>/dev/null | awk '{{print $4}}' | cut -d/ -f1 | head -1", name)])
                .output()
                .await
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default();
            let status = Command::new("sh")
                .args(["-c", &format!("ip link show {} 2>/dev/null | grep -qE 'state UP|state UNKNOWN' && echo 'up' || echo 'down'", name)])
                .output()
                .await
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_else(|_| "unknown".into());

            let mtu = cf.get("MTU").and_then(|v| v.parse::<u16>().ok()).unwrap_or(1420);
            interfaces.push(WgInterface {
                name: name.clone(),
                public_key,
                // NUNCA exponer la private key al frontend (seguridad)
                private_key: String::new(),
                listen_port,
                address: addr_out,
                dns: cf.get("DNS").cloned().unwrap_or_default(),
                mtu,
                peers_count: peers,
                status,
                enabled: true,
            });
        } else {
            // Deshabilitada: sin interfaz en kernel; datos desde el .conf + json
            let mut pubkey = String::new();
            if let Some(pk) = cf.get("PrivateKey") {
                if let Ok(o) = Command::new("sh")
                    .args(["-c", &format!("printf '%s' '{}' | wg pubkey 2>/dev/null || true", pk)])
                    .output().await
                {
                    pubkey = String::from_utf8_lossy(&o.stdout).trim().to_string();
                }
            }
            let addr = cf.get("Address").cloned().unwrap_or_default();
            let addr_ip = addr.split(',').next().unwrap_or("").trim().split('/').next().unwrap_or("").to_string();
            interfaces.push(WgInterface {
                name: name.clone(),
                public_key: pubkey,
                private_key: String::new(),
                listen_port: cf.get("ListenPort").and_then(|v| v.parse::<u16>().ok()).unwrap_or(0),
                address: addr_ip,
                dns: cf.get("DNS").cloned().unwrap_or_default(),
                mtu: cf.get("MTU").and_then(|v| v.parse::<u16>().ok()).unwrap_or(1420),
                peers_count: load_peers_json(&name).len(),
                status: "down".to_string(),
                enabled: false,
            });
        }
    }

    Ok(Json(interfaces))
}

// ─── CREAR / ELIMINAR / HABILITAR INTERFAZ ────────────────────────
// Persistencia: /etc/wireguard/<name>.conf (wg-quick) + stanza en
// /etc/network/interfaces (auto <name> / pre-up wg-quick up <name>) — owner
// UNICO = stanza (se retiro la via vieja init.d/rc-update).
// Peers persistidos en /etc/Risp/wg-peers-<name>.json (todos los campos,
// incl. preshared/keepalive que wg dump no expone) -> se regenera el .conf.

#[derive(Deserialize)]
pub struct InterfaceCreate {
    pub name: String,
    pub address: String,
    pub listen_port: u16,
    pub private_key: String,
    // Aceptado por compatibilidad con el cliente viejo; NO se escribe en el
    // .conf (el DNS lo gobierna unbound/dnsmasq, no wg-quick).
    #[serde(default, rename = "dns")]
    pub _dns: String,
    pub mtu: u16,
}

#[derive(Deserialize)]
pub struct InterfaceDelete {
    pub name: String,
}

#[derive(Deserialize)]
pub struct IfaceToggle {
    pub name: String,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

fn peers_json_path(name: &str) -> String {
    format!("/etc/Risp/wg-peers-{}.json", name)
}

fn load_peers_json(name: &str) -> Vec<serde_json::Value> {
    std::fs::read_to_string(peers_json_path(name))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_peers_json(name: &str, peers: &[serde_json::Value]) {
    if let Ok(json) = serde_json::to_string_pretty(peers) {
        // R6 (2026-08-24): atomica + 0600 — peers incluyen preshared keys
        let _ = super::atomic::write_json_0600(&peers_json_path(name), &json);
    }
}

/// Regenera /etc/wireguard/<name>.conf con Interface + todos los peers
/// (de wg-peers-<name>.json). Lo usa wg-quick al boot.
/// SIN DNS: el DNS del sistema lo gobierna unbound/dnsmasq (no wg-quick).
fn write_conf(name: &str, address: &str, listen_port: u16, private_key: &str, mtu: u16) {
    let mut conf = String::from("[Interface]\n");
    if !address.is_empty() {
        conf.push_str(&format!("Address = {}\n", address));
    }
    if listen_port > 0 {
        conf.push_str(&format!("ListenPort = {}\n", listen_port));
    }
    if !private_key.is_empty() {
        conf.push_str(&format!("PrivateKey = {}\n", private_key));
    }
    if mtu > 0 {
        conf.push_str(&format!("MTU = {}\n", mtu));
    }
    for p in load_peers_json(name) {
        // Peers deshabilitados: quedan en el JSON pero NO en el .conf
        if p.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
            continue;
        }
        conf.push('\n');
        conf.push_str("[Peer]\n");
        if let Some(v) = p.get("public_key").and_then(|v| v.as_str()) {
            conf.push_str(&format!("PublicKey = {}\n", v));
        }
        if let Some(v) = p.get("preshared_key").and_then(|v| v.as_str()) {
            if !v.is_empty() {
                conf.push_str(&format!("PresharedKey = {}\n", v));
            }
        }
        if let Some(v) = p.get("endpoint").and_then(|v| v.as_str()) {
            if !v.is_empty() {
                conf.push_str(&format!("Endpoint = {}\n", v));
            }
        }
        if let Some(v) = p.get("allowed_ips").and_then(|v| v.as_str()) {
            if !v.is_empty() {
                conf.push_str(&format!("AllowedIPs = {}\n", v));
            }
        }
        if let Some(v) = p.get("persistent_keepalive").and_then(|v| v.as_u64()) {
            if v > 0 {
                conf.push_str(&format!("PersistentKeepalive = {}\n", v));
            }
        }
    }
    let _ = std::fs::write(format!("/etc/wireguard/{}.conf", name), &conf);
    // R6 (2026-08-24): el .conf contiene la private key — 0600
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(
        format!("/etc/wireguard/{}.conf", name),
        std::fs::Permissions::from_mode(0o600),
    );
}

/// Persistencia al boot: stanza en /etc/network/interfaces (owner unico).
/// Limpia la via vieja (symlink /etc/init.d/wg-quick.<n> + rc-update).
fn ensure_boot_restore(name: &str) {
    let _ = Command::new("sh")
        .args(["-c", &format!("rc-update del wg-quick.{} default 2>/dev/null || true; rm -f /etc/init.d/wg-quick.{}", name, name)])
        .output();
    let path = "/etc/network/interfaces";
    let txt = std::fs::read_to_string(path).unwrap_or_default();
    let iface_line = format!("iface {} inet manual", name);
    if txt.lines().any(|l| l.trim() == iface_line) {
        return;
    }
    let mut new = txt;
    if !new.is_empty() && !new.ends_with('\n') {
        new.push('\n');
    }
    new.push('\n');
    new.push_str(&format!(
        "auto {n}\niface {n} inet manual\n    pre-up wg-quick up {n}\n    post-down wg-quick down {n}\n",
        n = name
    ));
    let _ = std::fs::write(path, new);
}

fn remove_boot_restore(name: &str) {
    let _ = Command::new("sh")
        .args(["-c", &format!("rc-update del wg-quick.{} default 2>/dev/null || true; rm -f /etc/init.d/wg-quick.{}", name, name)])
        .output();
    let path = "/etc/network/interfaces";
    if let Ok(txt) = std::fs::read_to_string(path) {
        let mut out: Vec<&str> = Vec::new();
        let mut skip = false;
        let iface_line = format!("iface {} inet manual", name);
        for line in txt.lines() {
            let t = line.trim();
            if t == format!("auto {}", name) {
                skip = true;
                continue;
            }
            if t == iface_line {
                skip = true;
                continue;
            }
            if skip {
                if line.starts_with(' ') || line.starts_with('\t') {
                    continue;
                }
                skip = false;
            }
            out.push(line);
        }
        let mut new = out.join("\n");
        if !new.ends_with('\n') {
            new.push('\n');
        }
        let _ = std::fs::write(path, new);
    }
}

/// POST /api/wireguard/interfaces — crea la interfaz (wg1/wg2...).
/// Aplica en vivo (ip link + wg set + ip addr) y persiste el .conf +
/// restore al boot. Address puede traer "ip/mask, ip6/64" (separado por coma).
pub async fn create(Json(body): Json<InterfaceCreate>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let name = body.name.trim().to_string();
    if !valid_name(&name) {
        return Err((StatusCode::BAD_REQUEST, "nombre invalido (solo alfanumerico, _ y -)".into()));
    }
    let address = body.address.trim().to_string();
    if address.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "address required".into()));
    }
    // Validar Address: CIDR valido (ip/prefijo). Se acepta cualquier prefijo
    // (p.ej. /32 o /24) pero se exige IP y prefijo parseables.
    for addr in address.split(',') {
        let a = addr.trim();
        if a.is_empty() {
            continue;
        }
        let (ip, pref) = match a.split_once('/') {
            Some(x) => x,
            None => return Err((StatusCode::BAD_REQUEST, format!("Address '{}' debe ser CIDR (ej. 10.7.0.16/32)", a))),
        };
        let ok4 = ip.parse::<std::net::Ipv4Addr>().is_ok() && pref.parse::<u8>().map(|p| (1..=32).contains(&p)).unwrap_or(false);
        let ok6 = ip.parse::<std::net::Ipv6Addr>().is_ok() && pref.parse::<u128>().map(|p| (1..=128).contains(&p)).unwrap_or(false);
        if !(ok4 || ok6) {
            return Err((StatusCode::BAD_REQUEST, format!("Address '{}' invalida", a)));
        }
    }
    // OJO: no permitir IP duplicada con otra interfaz (ip addr add fallaria)
    let exists = Command::new("sh").args(["-c", &format!("ip link show {} 2>/dev/null | grep -q .", name)]).output().await
        .map(|o| o.status.success()).unwrap_or(false);
    if exists {
        return Err((StatusCode::BAD_REQUEST, format!("interfaz {} ya existe", name)));
    }

    // Private key: usar la dada o generar
    let private_key = if body.private_key.trim().is_empty() {
        let out = Command::new("sh").args(["-c", "wg genkey"]).output().await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    } else {
        body.private_key.trim().to_string()
    };

    // ip link add + wg set (private-key via stdin — <(echo) no existe en busybox ash)
    let mut cmds = vec![
        format!("ip link add dev {} type wireguard", name),
        format!("printf '%s' '{}' | wg set {} private-key /dev/stdin", private_key, name),
    ];
    if body.listen_port > 0 {
        cmds.push(format!("wg set {} listen-port {}", name, body.listen_port));
    }
    // Address puede ser "ip/24, ipv6/64"
    for addr in address.split(',') {
        let a = addr.trim();
        if !a.is_empty() {
            cmds.push(format!("ip addr add {} dev {}", a, name));
        }
    }
    if body.mtu > 0 {
        cmds.push(format!("ip link set mtu {} dev {}", body.mtu, name));
    }
    cmds.push(format!("ip link set {} up", name));

    for c in &cmds {
        let out = Command::new("sh").args(["-c", c]).output().await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).to_string();
            let _ = Command::new("sh").args(["-c", &format!("ip link del dev {} 2>/dev/null || true", name)]).output().await;
            return Err((StatusCode::BAD_REQUEST, format!("{} -> {}", c, err)));
        }
    }

    // Persistencia (sin DNS)
    save_peers_json(&name, &[]);
    write_conf(&name, &address, body.listen_port, &private_key, body.mtu);
    ensure_boot_restore(&name);

    let pub_out = Command::new("sh").args(["-c", &format!("echo '{}' | wg pubkey", private_key)]).output().await
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    Ok(Json(serde_json::json!({"ok": true, "name": name, "public_key": pub_out})))
}

/// DELETE /api/wireguard/interfaces — elimina la interfaz (ip link del +
/// conf + peers json + stanza de boot). No toca los peers del otro lado.
pub async fn delete(Json(body): Json<InterfaceDelete>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let name = body.name.trim().to_string();
    if !valid_name(&name) {
        return Err((StatusCode::BAD_REQUEST, "nombre invalido".into()));
    }
    let out = Command::new("sh").args(["-c", &format!("ip link del dev {} 2>&1 || true", name)]).output().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let _ = std::fs::remove_file(format!("/etc/wireguard/{}.conf", name));
    let _ = std::fs::remove_file(peers_json_path(&name));
    remove_boot_restore(&name);
    Ok(Json(serde_json::json!({"ok": true, "name": name, "detail": String::from_utf8_lossy(&out.stderr).trim()})))
}

/// POST /api/wireguard/interfaces/enable — habilita: wg-quick up <name>
/// (crea iface, aplica direcciones y rutas del .conf) + stanza de boot.
pub async fn enable(Json(body): Json<IfaceToggle>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let name = body.name.trim().to_string();
    if !valid_name(&name) {
        return Err((StatusCode::BAD_REQUEST, "nombre invalido".into()));
    }
    if !std::path::Path::new(&format!("/etc/wireguard/{}.conf", name)).exists() {
        return Err((StatusCode::BAD_REQUEST, format!("no existe /etc/wireguard/{}.conf", name)));
    }
    let exists = Command::new("sh").args(["-c", &format!("ip link show {} 2>/dev/null | grep -q .", name)]).output().await
        .map(|o| o.status.success()).unwrap_or(false);
    let cmd = if exists {
        format!("ip link set {} up", name)
    } else {
        format!("wg-quick up {} 2>&1", name)
    };
    let out = Command::new("sh").args(["-c", &cmd]).output().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if !out.status.success() {
        return Err((StatusCode::BAD_REQUEST, String::from_utf8_lossy(&out.stdout).trim().to_string()));
    }
    ensure_boot_restore(&name);
    Ok(Json(serde_json::json!({"ok": true, "name": name, "enabled": true})))
}

/// POST /api/wireguard/interfaces/disable — deshabilita: wg-quick down <name>
/// (borra la interfaz de kernel y sus rutas; conserva .conf y peers json)
/// + quita el autostart (stanza de boot).
pub async fn disable(Json(body): Json<IfaceToggle>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let name = body.name.trim().to_string();
    if !valid_name(&name) {
        return Err((StatusCode::BAD_REQUEST, "nombre invalido".into()));
    }
    let out = Command::new("sh").args(["-c", &format!("wg-quick down {} 2>&1", name)]).output().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stdout).trim().to_string();
        // si la interfaz ya no existe en kernel, no es error
        let exists = Command::new("sh").args(["-c", &format!("ip link show {} 2>/dev/null | grep -q .", name)]).output().await
            .map(|o| o.status.success()).unwrap_or(false);
        if exists {
            return Err((StatusCode::BAD_REQUEST, err));
        }
    }
    remove_boot_restore(&name);
    Ok(Json(serde_json::json!({"ok": true, "name": name, "enabled": false})))
}

pub async fn peers(Path(name): Path<String>) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, String)> {
    let name = name.trim().to_string();
    // Validar nombre antes de usarlo en sh -c (evitar RCE via Path)
    if !valid_name(&name) {
        return Err((StatusCode::BAD_REQUEST, "nombre invalido".into()));
    }
    let output = Command::new("sh")
        .args(["-c", &format!("wg show {} peers 2>/dev/null || true", name)])
        .output()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let peer_keys = String::from_utf8_lossy(&output.stdout);
    let peer_keys: Vec<&str> = peer_keys.split_whitespace().filter(|s| !s.is_empty()).collect();
    let mut peers_vec = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    for pk in peer_keys {
        let dump = Command::new("sh")
            .args(["-c", &format!("wg show {} dump 2>/dev/null || true", name)])
            .output()
            .await
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();

        for line in dump.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 8 && parts[0] == pk {
                let mut peer = serde_json::Map::new();
                peer.insert("public_key".to_string(), serde_json::Value::String(pk.to_string()));
                peer.insert("endpoint".to_string(), serde_json::Value::String(if parts[2].is_empty() { String::new() } else { parts[2].to_string() }));
                peer.insert("allowed_ips".to_string(), serde_json::Value::String(parts[3].to_string()));
                peer.insert("handshake".to_string(), serde_json::Value::String(parts[4].to_string()));
                peer.insert("rx".to_string(), serde_json::Value::String(format!("{} bytes", parts[5])));
                peer.insert("tx".to_string(), serde_json::Value::String(format!("{} bytes", parts[6])));
                peer.insert("enabled".to_string(), serde_json::Value::Bool(true));
                // preshared/keepalive desde el JSON persistido (dump no los da)
                if let Some(saved) = load_peers_json(&name).iter().find(|p| p.get("public_key").and_then(|v| v.as_str()) == Some(pk)) {
                    if let Some(v) = saved.get("preshared_key") { peer.insert("preshared_key".to_string(), v.clone()); }
                    if let Some(v) = saved.get("persistent_keepalive") { peer.insert("persistent_keepalive".to_string(), v.clone()); }
                }
                seen.push(pk.to_string());
                peers_vec.push(serde_json::Value::Object(peer));
                break;
            }
        }
    }

    // Peers persistidos que NO estan en kernel: interfaz deshabilitada o peer
    // deshabilitado (enabled=false). Se listan igual para poder habilitarlos.
    for saved in load_peers_json(&name) {
        let pk = saved.get("public_key").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if pk.is_empty() || seen.contains(&pk) { continue; }
        let mut peer = serde_json::Map::new();
        for k in ["public_key", "endpoint", "allowed_ips", "preshared_key", "persistent_keepalive"] {
            if let Some(v) = saved.get(k) { peer.insert(k.to_string(), v.clone()); }
        }
        let en = saved.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
        peer.insert("enabled".to_string(), serde_json::Value::Bool(en));
        peer.insert("handshake".to_string(), serde_json::Value::String("0".to_string()));
        peer.insert("rx".to_string(), serde_json::Value::String("0 bytes".to_string()));
        peer.insert("tx".to_string(), serde_json::Value::String("0 bytes".to_string()));
        peers_vec.push(serde_json::Value::Object(peer));
    }

    Ok(Json(peers_vec))
}

#[derive(Deserialize)]
pub struct PeerAdd {
    pub interface: String,
    pub public_key: String,
    pub allowed_ips: String,
    pub endpoint: Option<String>,
    pub preshared_key: Option<String>,
    pub persistent_keepalive: Option<u16>,
}

#[derive(Deserialize)]
pub struct PeerDelete {
    pub interface: String,
    pub public_key: String,
}

pub async fn peers_add(Json(body): Json<PeerAdd>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if !valid_name(body.interface.trim()) {
        return Err((StatusCode::BAD_REQUEST, "nombre de interfaz invalido".into()));
    }
    // Validar AllowedIPs: se permite full-tunnel 0.0.0.0/0 y el rango de
    // gestion 10.7.0.0/24 (2026-12-15: wg0 retirado -> 10.7.0.0/24 pasa a wg1);
    // solo se rechaza ::/0 (IPv6 default rompe resolucion IPv6 del router).
    let allowed = body.allowed_ips.trim();
    if allowed.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "allowed_ips required".into()));
    }
    for part in allowed.split(',') {
        let p = part.trim();
        if p == "::/0" {
            return Err((StatusCode::BAD_REQUEST,
                format!("AllowedIPs '{}' NO permitido (rompe rutas/gestion en boot)", p)));
        }
    }

    // Si la interfaz esta deshabilitada (no existe en kernel) no hay nada que
    // aplicar en caliente: solo se persiste en JSON + .conf (para al habilitar).
    let live = Command::new("sh").args(["-c", &format!("ip link show {} 2>/dev/null | grep -q .", body.interface)]).output().await
        .map(|o| o.status.success()).unwrap_or(false);

    if live {
    let mut cmd = format!(
        "wg set {} peer {} allowed-ips {}",
        body.interface, body.public_key, allowed
    );
    if let Some(ep) = &body.endpoint {
        if !ep.is_empty() {
            cmd.push_str(&format!(" endpoint {}", ep));
        }
    }
    let mut stdin_data = String::new();
    if let Some(psk) = &body.preshared_key {
        if !psk.is_empty() {
            cmd.push_str(" preshared-key /dev/stdin");
            stdin_data.push_str(psk);
        }
    }
    if let Some(k) = body.persistent_keepalive {
        if k > 0 {
            cmd.push_str(&format!(" persistent-keepalive {}", k));
        }
    }
    let mut sh = Command::new("sh");
    sh.arg("-c").arg(&cmd);
    if !stdin_data.is_empty() {
        sh.stdin(std::process::Stdio::piped());
    }
    let mut child = sh
        .spawn()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if !stdin_data.is_empty() {
        use tokio::io::AsyncWriteExt;
        if let Some(mut si) = child.stdin.take() {
            let _ = si.write_all(stdin_data.as_bytes()).await;
        }
    }
    let output = child
        .wait_with_output()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).to_string();
        return Err((StatusCode::BAD_REQUEST, err));
    }
    }

    // Persistir en el JSON + regenerar .conf (para wg-quick al boot)
    let mut peers = load_peers_json(&body.interface);
    peers.retain(|p| p.get("public_key").and_then(|v| v.as_str()) != Some(body.public_key.as_str()));
    peers.push(serde_json::json!({
        "public_key": body.public_key,
        "allowed_ips": body.allowed_ips,
        "endpoint": body.endpoint.unwrap_or_default(),
        "preshared_key": body.preshared_key.unwrap_or_default(),
        "persistent_keepalive": body.persistent_keepalive.unwrap_or(0),
        "enabled": true,
    }));
    save_peers_json(&body.interface, &peers);
    // Reconstruir el conf: Interface actual + peers del JSON
    let cf = read_conf_fields(&body.interface);
    if !cf.is_empty() {
        let addr = cf.get("Address").cloned().unwrap_or_default();
        let lp = cf.get("ListenPort").and_then(|v| v.parse().ok()).unwrap_or(0);
        let pk = cf.get("PrivateKey").cloned().unwrap_or_default();
        let mtu = cf.get("MTU").and_then(|v| v.parse().ok()).unwrap_or(0);
        write_conf(&body.interface, &addr, lp, &pk, mtu);
    }

    Ok(Json(serde_json::json!({"ok": true, "interface": body.interface, "public_key": body.public_key})))
}

pub async fn peers_delete(Json(body): Json<PeerDelete>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if !valid_name(body.interface.trim()) {
        return Err((StatusCode::BAD_REQUEST, "nombre de interfaz invalido".into()));
    }
    let output = Command::new("sh")
        .args(["-c", &format!("wg set {} peer {} remove 2>&1", body.interface, body.public_key)])
        .output()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // Si la interfaz esta deshabilitada (sin kernel) no hay peer que quitar en
    // caliente: solo se limpia el JSON.
    if !output.status.success() {
        let exists = Command::new("sh").args(["-c", &format!("ip link show {} 2>/dev/null | grep -q .", body.interface)]).output().await
            .map(|o| o.status.success()).unwrap_or(false);
        if exists {
            let err = String::from_utf8_lossy(&output.stderr).to_string();
            return Err((StatusCode::BAD_REQUEST, err));
        }
    }

    // Quitar del JSON + regenerar .conf
    let mut peers = load_peers_json(&body.interface);
    peers.retain(|p| p.get("public_key").and_then(|v| v.as_str()) != Some(body.public_key.as_str()));
    save_peers_json(&body.interface, &peers);
    let cf = read_conf_fields(&body.interface);
    if !cf.is_empty() {
        let addr = cf.get("Address").cloned().unwrap_or_default();
        let lp = cf.get("ListenPort").and_then(|v| v.parse().ok()).unwrap_or(0);
        let pk = cf.get("PrivateKey").cloned().unwrap_or_default();
        let mtu = cf.get("MTU").and_then(|v| v.parse().ok()).unwrap_or(0);
        write_conf(&body.interface, &addr, lp, &pk, mtu);
    }

    Ok(Json(serde_json::json!({"ok": true})))
}

// ─── HABILITAR / DESHABILITAR PEER ────────────────────────────────
#[derive(Deserialize)]
pub struct PeerToggle {
    pub interface: String,
    pub public_key: String,
}

fn rebuild_conf(name: &str) {
    let cf = read_conf_fields(name);
    if !cf.is_empty() {
        let addr = cf.get("Address").cloned().unwrap_or_default();
        let lp = cf.get("ListenPort").and_then(|v| v.parse().ok()).unwrap_or(0);
        let pk = cf.get("PrivateKey").cloned().unwrap_or_default();
        let mtu = cf.get("MTU").and_then(|v| v.parse().ok()).unwrap_or(0);
        write_conf(name, &addr, lp, &pk, mtu);
    }
}

/// Aplica un peer persistido al kernel (wg set ... con PSK por stdin).
async fn apply_peer_live(iface: &str, p: &serde_json::Value) -> Result<(), String> {
    let pk = p.get("public_key").and_then(|v| v.as_str()).unwrap_or("");
    if pk.is_empty() {
        return Err("peer sin public_key".into());
    }
    let allowed = p.get("allowed_ips").and_then(|v| v.as_str()).unwrap_or("");
    let mut cmd = format!("wg set {} peer {} allowed-ips {}", iface, pk, allowed);
    if let Some(ep) = p.get("endpoint").and_then(|v| v.as_str()) {
        if !ep.is_empty() {
            cmd.push_str(&format!(" endpoint {}", ep));
        }
    }
    let psk = p.get("preshared_key").and_then(|v| v.as_str()).unwrap_or("");
    if !psk.is_empty() {
        cmd.push_str(" preshared-key /dev/stdin");
    }
    if let Some(k) = p.get("persistent_keepalive").and_then(|v| v.as_u64()) {
        if k > 0 {
            cmd.push_str(&format!(" persistent-keepalive {}", k));
        }
    }
    let mut sh = Command::new("sh");
    sh.arg("-c").arg(&cmd);
    if !psk.is_empty() {
        sh.stdin(std::process::Stdio::piped());
    }
    let mut child = sh.spawn().map_err(|e| e.to_string())?;
    if !psk.is_empty() {
        use tokio::io::AsyncWriteExt;
        if let Some(mut si) = child.stdin.take() {
            let _ = si.write_all(psk.as_bytes()).await;
        }
    }
    let out = child.wait_with_output().await.map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("wg set fallo: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

/// POST /api/wireguard/peers/disable — quita el peer del kernel y lo marca
/// enabled=false en el JSON; el .conf se regenera sin el (no arranca al boot).
pub async fn peers_disable(Json(body): Json<PeerToggle>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if !valid_name(body.interface.trim()) {
        return Err((StatusCode::BAD_REQUEST, "nombre de interfaz invalido".into()));
    }
    let live = Command::new("sh")
        .args(["-c", &format!("ip link show {} 2>/dev/null | grep -q .", body.interface)])
        .output().await.map(|o| o.status.success()).unwrap_or(false);
    if live {
        let _ = Command::new("sh")
            .args(["-c", &format!("wg set {} peer {} remove 2>/dev/null || true", body.interface, body.public_key)])
            .output().await;
    }
    let mut peers = load_peers_json(&body.interface);
    let mut found = false;
    for p in peers.iter_mut() {
        if p.get("public_key").and_then(|v| v.as_str()) == Some(body.public_key.as_str()) {
            if let Some(o) = p.as_object_mut() {
                o.insert("enabled".to_string(), serde_json::Value::Bool(false));
            }
            found = true;
        }
    }
    if !found {
        return Err((StatusCode::BAD_REQUEST, "peer no encontrado".into()));
    }
    save_peers_json(&body.interface, &peers);
    rebuild_conf(&body.interface);
    Ok(Json(serde_json::json!({"ok": true, "interface": body.interface, "public_key": body.public_key, "enabled": false})))
}

/// POST /api/wireguard/peers/enable — marca enabled=true, regenera el .conf
/// y si la interfaz esta viva vuelve a aplicar el peer al kernel.
pub async fn peers_enable(Json(body): Json<PeerToggle>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if !valid_name(body.interface.trim()) {
        return Err((StatusCode::BAD_REQUEST, "nombre de interfaz invalido".into()));
    }
    let mut peers = load_peers_json(&body.interface);
    let mut found: Option<serde_json::Value> = None;
    for p in peers.iter_mut() {
        if p.get("public_key").and_then(|v| v.as_str()) == Some(body.public_key.as_str()) {
            if let Some(o) = p.as_object_mut() {
                o.insert("enabled".to_string(), serde_json::Value::Bool(true));
            }
            found = Some(p.clone());
        }
    }
    let peer = match found {
        Some(p) => p,
        None => return Err((StatusCode::BAD_REQUEST, "peer no encontrado".into())),
    };
    save_peers_json(&body.interface, &peers);
    rebuild_conf(&body.interface);
    let live = Command::new("sh")
        .args(["-c", &format!("ip link show {} 2>/dev/null | grep -q .", body.interface)])
        .output().await.map(|o| o.status.success()).unwrap_or(false);
    if live {
        if let Err(e) = apply_peer_live(&body.interface, &peer).await {
            return Err((StatusCode::BAD_REQUEST, e));
        }
    }
    Ok(Json(serde_json::json!({"ok": true, "interface": body.interface, "public_key": body.public_key, "enabled": true})))
}

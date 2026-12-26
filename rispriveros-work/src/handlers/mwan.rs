use std::collections::HashMap;
use std::sync::{Arc, OnceLock, Mutex};
use axum::{Json, http::StatusCode};
use serde::{Deserialize, Serialize};
use tokio::process::Command;

const CONFIG_PATH: &str = "/etc/Risp/mwan.json";

static MWAN_STORE: OnceLock<Arc<MwanStore>> = OnceLock::new();

pub fn init_store() -> Arc<MwanStore> {
    let store = Arc::new(MwanStore::default());
    let state = read_state();
    *store.state.lock().unwrap_or_else(|e| e.into_inner()) = state;
    let _ = MWAN_STORE.set(store.clone());
    store
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WanConfig {
    pub iface: String,
    pub ip: String,
    pub gateway: String,
    pub status: String,
    pub table: u32,
    pub mark: u32,
    // FIX 2026-09-11 (Paso 1 failover): prioridad de la WAN (1 = primaria, la que
    // se usa en modo failover y la que marca el tunel WG). 0/vacio = auto
    // (menor mark). Compatible con mwan.json existente (serde default).
    #[serde(default)]
    pub priority: u32,
    // FIX 2026-09-11 (Paso 2): target EXTRA de sonda por WAN ("" = usar el
    // global de probe). Permite drills por WAN (apuntar a una IP muda) y
    // verificar salida real sin tocar el enlace.
    #[serde(default)]
    pub probe_target: String,
    // FIX 2026-09-11 (Paso 3): peso REAL de la WAN en modo round-robin (antes
    // se parseaba y se descartaba). 0 = tratar como 1.
    #[serde(default = "default_weight")]
    pub weight: u32,
}

fn default_weight() -> u32 { 1 }

/// FIX 2026-09-11 (Paso 1 failover): parametros de la sonda de salud, en config
/// (antes eran constantes dispersas: umbral 2 en main.rs, ping -W 2 fijo).
/// `#[serde(default)]` a nivel struct: un POST parcial de la UI no pisa el resto.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ProbeCfg {
    /// ON/OFF de la sonda (switch de la UI en Paso 3)
    pub enabled: bool,
    /// periodo del watchdog en segundos
    pub interval_s: u64,
    /// fallos consecutivos para declarar la WAN DOWN (histeresis)
    pub fail_n: u32,
    /// exitos consecutivos para declararla UP
    pub ok_n: u32,
    /// IP extra a sondear con -I <wan.ip> ("" = solo el gateway de la WAN).
    /// Permite drills/verificacion de salida real sin tocar el enlace.
    pub extra_target: String,
}

impl Default for ProbeCfg {
    fn default() -> Self {
        Self { enabled: true, interval_s: 30, fail_n: 2, ok_n: 1, extra_target: String::new() }
    }
}

fn default_wg_iface() -> String { "wg0".to_string() }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MwanState {
    pub wans: HashMap<String, WanConfig>,
    pub mode: String,
    pub distribution: String,
    #[serde(default)]
    pub probe: ProbeCfg,
    /// Interfaz WireGuard "lifeline" (acceso remoto): su fwmark sigue a la WAN
    /// activa para que el tunel se mueva si esa WAN cae. "" = no tocar.
    #[serde(default = "default_wg_iface")]
    pub wg_iface: String,
}

impl Default for MwanState {
    fn default() -> Self {
        Self {
            wans: HashMap::new(),
            mode: "failover".into(),
            distribution: "50/50".into(),
            probe: ProbeCfg::default(),
            wg_iface: default_wg_iface(),
        }
    }
}

#[derive(Default)]
pub struct MwanStore {
    pub state: Mutex<MwanState>,
}

pub fn store() -> &'static Arc<MwanStore> {
    // 2026-08-24: get_or_init en vez de expect() — con panic=abort un
    // store() antes de init_store() mataria TODO el proceso (watchdog
    // tendria que relanzarlo). El fallback replica init_store().
    MWAN_STORE.get_or_init(|| {
        let store = Arc::new(MwanStore::default());
        let state = read_state();
        *store.state.lock().unwrap_or_else(|e| e.into_inner()) = state;
        store
    })
}

pub fn read_state() -> MwanState {
    match std::fs::read_to_string(CONFIG_PATH) {
        Ok(s) => match serde_json::from_str::<MwanState>(&s) {
            Ok(v) => v,
            // FIX 2026-09-11 (Paso 1): antes un JSON a medias degradaba a
            // "sin WANs" EN SILENCIO: el watchdog hacia continue y el hotspot
            // quedaba sin masquerade sin rastro. Ahora se loguea el error.
            Err(e) => {
                crate::zlog!("[MWAN] ERROR parseando {}: {} — estado vacio", CONFIG_PATH, e);
                MwanState::default()
            }
        },
        Err(_) => MwanState::default(), // sin fichero: primer arranque
    }
}

fn write_state(state: &MwanState) {
    // FIX 2026-09-11 (Paso 1): antes tmp+rename a mano SIN chmod 0600 ni fsync
    // (mwan.json quedaba 644 y sin garantia ante corte de energia). Ahora usa
    // el helper atomico comun (tmp + chmod 600 + rename).
    match serde_json::to_string_pretty(state) {
        Ok(json) => {
            if let Err(e) = crate::handlers::atomic::write_json_0600(CONFIG_PATH, &json) {
                crate::zlog!("[MWAN] ERROR escribiendo {}: {}", CONFIG_PATH, e);
            }
        }
        Err(e) => crate::zlog!("[MWAN] ERROR serializando estado: {}", e),
    }
}

/// FIX P2/H7 (2026-09-06): el watchdog MWAN persiste el estado corregido
/// (store en memoria + mwan.json) para que la UI (/api/mwan/status) y los
/// POSTs posteriores no contradigan a las reglas nft ya aplicadas. ANTES el
/// watchdog corregia el status solo en una variable local y un POST
/// /api/mwan/config revivia la WAN caida hasta el siguiente ciclo.
pub fn persist_wan_statuses(statuses: &HashMap<String, String>) {
    {
        let mut st = store().state.lock().unwrap_or_else(|e| e.into_inner());
        for (name, status) in statuses {
            if let Some(wan) = st.wans.get_mut(name) {
                wan.status = status.clone();
            }
        }
    }
    let snapshot = {
        let st = store().state.lock().unwrap_or_else(|e| e.into_inner());
        st.clone()
    };
    write_state(&snapshot);
}

// ===================== Paso 1 failover (2026-09-11) =====================
// Sonda unica de salud + maquina de estados con histeresis + reconciliacion.
// Reemplaza la logica duplicada (check_wan_ping en main.rs vs detect_status)
// y arregla: WAN caida al arranque que nunca se sacaba del reparto, POST que
// revivia WANs caidas, y write_state sin 0600. Sin cambio de comportamiento
// mientras las WANs esten arriba (mismo umbral 2 fallos / 1 exito por defecto).

/// Contadores de histeresis por WAN: (fallos consecutivos, exitos consecutivos).
static WAN_PROBE_COUNTS: Mutex<Option<HashMap<String, (u32, u32)>>> = Mutex::new(None);

fn counters_update(name: &str, up: bool, fail_n: u32, ok_n: u32) -> (u32, u32) {
    let mut guard = WAN_PROBE_COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    let e = map.entry(name.to_string()).or_insert((0, 0));
    if up { e.1 = e.1.saturating_add(1); e.0 = 0; } else { e.0 = e.0.saturating_add(1); e.1 = 0; }
    let (f, o) = *e;
    let _ = (fail_n, ok_n);
    (f, o)
}

fn ping_target(src_ip: &str, target: &str) -> bool {
    std::process::Command::new("ping")
        .args(["-c", "1", "-W", "2", "-I", src_ip, target])
        .output()
        .ok()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Sonda UNICA de salud de una WAN (bloqueante; llamar desde spawn_blocking).
/// Gateway de la WAN (misma subred -> ruta local, workaround carrier igc) y,
/// si `extra` no esta vacio, tambien esa IP (verificacion de salida real).
pub fn wan_health(wan: &WanConfig, extra: &str) -> bool {
    if wan.ip.is_empty() || wan.gateway.is_empty() {
        return false;
    }
    if !ping_target(&wan.ip, &wan.gateway) {
        return false;
    }
    // Target extra: el de la WAN si esta definido, si no el global de la config.
    let target = if !wan.probe_target.is_empty() { wan.probe_target.as_str() } else { extra };
    if !target.is_empty() && !ping_target(&wan.ip, target) {
        return false;
    }
    true
}

/// WAN activa para modo failover / fwmark del tunel: la de menor `priority`
/// (1 = primaria); 0 = auto por menor mark. Solo entre las que estan UP.
pub fn active_wan(state: &MwanState) -> Option<(String, WanConfig)> {
    state.wans.iter()
        .filter(|(_, w)| w.status == "up" && !w.iface.is_empty())
        .min_by_key(|(n, w)| (if w.priority > 0 { w.priority as u64 } else { 1000 + w.mark as u64 }, (*n).clone()))
        .map(|(n, w)| (n.clone(), w.clone()))
}

/// Ultimo fwmark aplicado al tunel (para no repetir la linea de log cada ciclo).
static LAST_WG_FWMARK: Mutex<Option<String>> = Mutex::new(None);

/// Ancla el tunel WireGuard (acceso remoto) a la WAN activa: si esa WAN cae,
/// el fwmark se mueve con ella y el tunel sigue vivo por la WAN sana.
/// Idempotente y barato (1 comando). No persistente: se re-aplica al boot.
pub fn set_tunnel_fwmark(state: &MwanState) {
    if state.wg_iface.is_empty() {
        return;
    }
    match active_wan(state) {
        Some((name, wan)) => {
            let mark = format!("0x{:x}", wan.mark);
            // El comando se re-ejecuta siempre (idempotente y barato: re-ancla el
            // tunel si wg se reinicio); el LOG solo sale si el mark cambio.
            match std::process::Command::new("wg")
                .args(["set", &state.wg_iface, "fwmark", &mark]).output()
            {
                Ok(o) if o.status.success() => {
                    let mut last = LAST_WG_FWMARK.lock().unwrap_or_else(|e| e.into_inner());
                    if last.as_deref() != Some(mark.as_str()) {
                        crate::zlog!("[MWAN] tunel {} -> fwmark {} (WAN activa: {} {})",
                            state.wg_iface, mark, name, wan.iface);
                        *last = Some(mark);
                    }
                }
                Ok(o) => crate::zlog!("[MWAN] wg set fwmark fallo: {}",
                    String::from_utf8_lossy(&o.stderr).trim()),
                Err(e) => crate::zlog!("[MWAN] wg no disponible: {}", e),
            }
        }
        // Ninguna WAN up: NO desanclar (dejar el tunel donde esta) y avisar.
        None => crate::zlog!("[MWAN] CRITICAL: ninguna WAN UP — tunel {} sin re-anclar (se conserva el ultimo fwmark)",
            state.wg_iface),
    }
}

pub fn probe_interval_s() -> u64 {
    let st = store().state.lock().unwrap_or_else(|e| e.into_inner());
    let iv = st.probe.interval_s;
    if iv == 0 { 30 } else { iv.max(5) }
}

/// Seeding de arranque: mide el estado REAL antes de aplicar nft (una WAN que
/// nace caida no entra al reparto desde el minuto 0) y lo persiste.
pub async fn seed_statuses() -> MwanState {
    let (snapshot, probe) = {
        let st = store().state.lock().unwrap_or_else(|e| e.into_inner());
        (st.clone(), st.probe.clone())
    };
    if snapshot.wans.is_empty() {
        return snapshot;
    }
    let mut updates: HashMap<String, String> = HashMap::new();
    for (name, wan) in &snapshot.wans {
        let wan_c = wan.clone();
        let extra_c = probe.extra_target.clone();
        let up = tokio::task::spawn_blocking(move || wan_health(&wan_c, &extra_c)).await.unwrap_or(false);
        // Primer sample: sin histeresis (el boot debe reflejar la realidad).
        let s = if up { "up" } else { "down" };
        if s != wan.status {
            crate::zlog!("[MWAN] boot: {} ({}) {} -> {} (sonda inicial)", name, wan.iface, wan.status, s);
            updates.insert(name.clone(), s.to_string());
            let _ = counters_update(name, up, probe.fail_n, probe.ok_n);
        }
    }
    if updates.is_empty() {
        return snapshot;
    }
    let updated = {
        let mut st = store().state.lock().unwrap_or_else(|e| e.into_inner());
        for (name, s) in &updates {
            if let Some(w) = st.wans.get_mut(name) { w.status = s.clone(); }
        }
        st.clone()
    };
    write_state(&updated);
    updated
}

/// Reconcilia el estado de las WANs: sonda + histeresis + aplicar nft/ip rules
/// + persistir + re-anclar el tunel WG. Devuelve true si hubo cambio de estado.
/// Lo llama el watchdog de main.rs (y el drill puede forzar con probe.extra_target).
pub async fn reconcile() -> bool {
    let (snapshot, probe) = {
        let st = store().state.lock().unwrap_or_else(|e| e.into_inner());
        (st.clone(), st.probe.clone())
    };
    if snapshot.wans.is_empty() {
        return false;
    }
    if !probe.enabled {
        set_tunnel_fwmark(&snapshot);
        return false;
    }
    let mut updates: HashMap<String, String> = HashMap::new();
    for (name, wan) in &snapshot.wans {
        let wan_c = wan.clone();
        let extra_c = probe.extra_target.clone();
        let up = tokio::task::spawn_blocking(move || wan_health(&wan_c, &extra_c)).await.unwrap_or(false);
        let (fails, oks) = counters_update(name, up, probe.fail_n, probe.ok_n);
        let new_status = if up {
            if oks >= probe.ok_n.max(1) { "up" } else { wan.status.as_str() }
        } else if fails >= probe.fail_n.max(1) {
            "down"
        } else {
            wan.status.as_str() // transitorio: mantener estado (1 ping perdido no flap)
        };
        if new_status != wan.status {
            crate::zlog!("[MWAN] {} ({}) {} -> {} (fallos={} exitos={})",
                name, wan.iface, wan.status, new_status, fails, oks);
            updates.insert(name.clone(), new_status.to_string());
        }
    }

    let changed = !updates.is_empty();
    let mut effective = snapshot.clone();
    if changed {
        for (name, s) in &updates {
            if let Some(w) = effective.wans.get_mut(name) { w.status = s.clone(); }
        }
        // Orden de la transicion (plan §10): 1) reparto nuevo, 2) lifeline
        // (fwmark del tunel) a la WAN viva, 3) purga selectiva del mark caido,
        // 4) persistir + log.
        apply_nft_rules(&effective).await;
        set_tunnel_fwmark(&effective);
        {
            let eff = effective.clone();
            let upd = updates.clone();
            let _ = tokio::task::spawn_blocking(move || purge_down_marks(&eff, &upd)).await;
        }
        persist_wan_statuses(&updates);
    } else {
        set_tunnel_fwmark(&effective);
    }
    changed
}

/// Purga SELECTIVA de conntrack: SOLO los flujos con el mark EXACTO de las WANs
/// que acaban de caer. El resto de conexiones (otra WAN, hotspot, PPPoE, WG) no
/// se toca. Efecto: el flujo clavado a la WAN muerta muere con un RST rapido y
/// el cliente reconecta por la WAN viva en segundos (antes: cuelgue de minutos).
/// Nunca usar flush global (`echo f > /proc/net/nf_conntrack`).
fn purge_down_marks(state: &MwanState, updates: &HashMap<String, String>) {
    for (name, status) in updates {
        if status != "down" { continue; }
        let Some(wan) = state.wans.get(name) else { continue };
        let spec = format!("0x{:x}/0xffffffff", wan.mark);
        match std::process::Command::new("conntrack").args(["-D", "-m", &spec]).output() {
            Ok(o) => {
                let n = String::from_utf8_lossy(&o.stdout).lines().count();
                crate::zlog!("[MWAN] purga conntrack mark {} ({} caida) — {} flujos liberados hacia la WAN viva",
                    spec, name, n);
            }
            Err(e) => crate::zlog!("[MWAN] conntrack -D -m {} fallo: {}", spec, e),
        }
    }
}

async fn detect_iface_wan(iface: &str) -> Option<(String, String)> {
    let out = Command::new("ip")
        .args(["-4", "addr", "show", "dev", iface])
        .output()
        .await
        .ok()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let ip_line = stdout.lines().find(|l| l.trim().starts_with("inet "))?;
    let ip = ip_line.trim().split_whitespace().nth(1)?.split('/').next()?.to_string();

    let rt = Command::new("ip")
        .args(["route", "show", "table", "all", "dev", iface])
        .output()
        .await
        .ok()?;
    let rt_out = String::from_utf8_lossy(&rt.stdout);
    let gateway = rt_out
        .lines()
        .find(|l| l.starts_with("default via"))
        .and_then(|l| l.split_whitespace().nth(2))
        .map(|s| s.to_string())
        .unwrap_or_default();

    Some((ip, gateway))
}

/// Detecta estado de una interfaz WAN. Recibe la IP del store en memoria
/// (evita std::fs::read_to_string sincrono que bloqueaba el worker tokio).
/// FIX P2/H8 (2026-09-06): el ping de verificación va al GATEWAY de la WAN,
/// no a 8.8.8.8 — con main=eth0 unica (diseno WG nativo), ping -I <ip>
/// 8.8.8.8 salia por la main (eth0) y una eth1 viva con link reportado
/// down daba falsa DOWN en la UI. El gateway esta en la misma subred ->
/// ruta local por la iface (misma logica que check_wan_ping en main.rs).
async fn detect_status(iface: &str, wan_ip: &str, wan_gw: &str) -> String {
    // Paso 1: una sola sonda (wan_health) = misma verdad que el watchdog.
    // Si el gateway no responde, se cae al chequeo de link (workaround igc).
    let wan = WanConfig {
        iface: iface.to_string(),
        ip: wan_ip.to_string(),
        gateway: wan_gw.to_string(),
        status: "up".into(),
        table: 0,
        mark: 0,
        priority: 0,
        probe_target: String::new(),
        weight: 1,
    };
    let extra = {
        let st = store().state.lock().unwrap_or_else(|e| e.into_inner());
        st.probe.extra_target.clone()
    };
    let up = tokio::task::spawn_blocking(move || wan_health(&wan, &extra)).await.unwrap_or(false);
    if up {
        return "up".into();
    }
    let out = Command::new("ip")
        .args(["link", "show", "dev", iface])
        .output()
        .await;
    match out {
        Ok(o) => {
            let s = String::from_utf8_lossy(&o.stdout);
            if s.contains("state UP") || s.contains("state UNKNOWN") {
                "up".into()
            } else {
                "down".into()
            }
        }
        Err(_) => "down".into(),
    }
}

pub async fn get_mwan_status() -> Json<serde_json::Value> {
    let state = store().state.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut result = serde_json::json!({
        "mode": state.mode,
        "distribution": state.distribution,
        "active_wan": "wan1",
        "nft_rules": [],
        "ip_rules": [],
        "tables": {},
        "handshake": format!("{}", std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()),
    });

    let mut tables = serde_json::Map::new();
    let mut ip_rules = Vec::new();

    // O1: leer conntrack UNA SOLA VEZ para todas las WANs
    let (client_counts, total_unique, client_types) = count_all_client_ips().await;

    for (name, wan) in &state.wans {
        let key = name.clone();
        let iface = wan.iface.clone();

        let status = detect_status(&iface, &wan.ip, &wan.gateway).await;
        let (ip, _gateway) = detect_iface_wan(&iface).await.unwrap_or((wan.ip.clone(), String::new()));
        let gw = wan.gateway.clone();

        if status == "up" {
            let has_route = Command::new("ip")
                .args(["route", "show", "table", &wan.table.to_string(), "default"])
                .output()
                .await
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.contains("default"))
                .unwrap_or(false);
            if !has_route && !gw.is_empty() {
                let _ = Command::new("ip")
                    .args(["route", "replace", "default", "via", &gw, "dev", &iface, "table", &wan.table.to_string()])
                    .output()
                    .await;
            }
        }

        // IPs de clientes balanceadas a este WAN (conntrack leido UNA vez arriba)
        let client_ips = client_counts.get(&wan.mark).copied().unwrap_or(0);
        // Desglose por tipo de sesion (ppp=192.168.20.x, hotspot=192.168.10.x)
        let (client_ppp, client_hotspot) = client_types.get(&wan.mark).copied().unwrap_or((0, 0));

        let wan_json = serde_json::json!({
            "iface": iface,
            "ip": ip,
            "gateway": gw,
            "status": status,
            "table": wan.table,
            "mark": wan.mark,
            "client_ips": client_ips,
            "client_ppp": client_ppp,
            "client_hotspot": client_hotspot,
        });
        if let Some(obj) = result.as_object_mut() {
            obj.insert(key, wan_json);
        }

        ip_rules.push(format!("{}: from all fwmark 0x{:x} lookup {}", 1400 + wan.mark, wan.mark, name));
        tables.insert(
            wan.table.to_string(),
            if gw.is_empty() { serde_json::Value::String("none".into()) } else { serde_json::Value::String(format!("default via {} dev {}", gw, iface)) },
        );

    }

    // FIX 2026-09-13 (#3): la WAN "activa" que reporta la API se decide por
    // priority/mark (igual que el failover real y el fwmark del tunel), no por
    // el orden en que itera el HashMap de WANs: con 2+ WANs el orden no es
    // determinista y el campo podia cambiar entre requests.
    let active = active_wan(&state).map(|(n, _)| n).unwrap_or_else(|| "none".to_string());

    if let Some(obj) = result.as_object_mut() {
        obj.insert("ip_rules".into(), serde_json::Value::Array(ip_rules.into_iter().map(serde_json::Value::String).collect()));
        obj.insert("tables".into(), serde_json::Value::Object(tables));
        obj.insert("active_wan".into(), serde_json::Value::String(active));
        obj.insert("total_unique".into(), serde_json::json!(total_unique));
    }

    Json(result)
}

/// Cuenta IPs de clientes (src únicas que no sean IPs WAN del router)
/// saliendo por el WAN con el mark indicado, vía conntrack.
/// Lee conntrack UNA SOLA VEZ y cuenta IPs unicas por mark.
/// Optimizacion O1: evita 2 lecturas de conntrack por request.
async fn count_all_client_ips() -> (std::collections::HashMap<u32, usize>, usize, std::collections::HashMap<u32, (usize, usize)>) {
    let out = Command::new("conntrack")
        .args(["-L"])
        .output()
        .await;
    let Ok(o) = out else { return (Default::default(), 0, Default::default()) };
    let text = String::from_utf8_lossy(&o.stdout);
    let mut sets: std::collections::HashMap<u32, std::collections::HashSet<String>> = Default::default();
    // Desglose por tipo de sesion por WAN: (ppp, hotspot) — clasificados por
    // subred (eth3.881 PPPoE = 192.168.20.x, hotspot eth3 = 192.168.10.x).
    let mut types: std::collections::HashMap<u32, (std::collections::HashSet<String>, std::collections::HashSet<String>)> = Default::default();
    let mut all_ips: std::collections::HashSet<String> = std::collections::HashSet::new();
    for line in text.lines() {
        let Some(mark_pos) = line.find("mark=") else { continue };
        let mark_rest = &line[mark_pos + 5..];
        let mark_str: String = mark_rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        let Ok(mark) = mark_str.parse::<u32>() else { continue };
        let Some(pos) = line.find("src=") else { continue };
        let rest = &line[pos + 4..];
        let ip: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        if ip.is_empty() || ip == "0.0.0.0"
            || ip.starts_with("192.168.2.") || ip.starts_with("192.168.3.")
            || ip.starts_with("127.") || ip.starts_with("169.254.") {
            continue;
        }
        sets.entry(mark).or_default().insert(ip.clone());
        all_ips.insert(ip.clone());
        // Desglose ppp/hotspot por subred
        let te = types.entry(mark).or_default();
        if ip.starts_with("192.168.20.") {
            te.0.insert(ip);
        } else if ip.starts_with("192.168.10.") {
            te.1.insert(ip);
        }
    }
    let per_mark: std::collections::HashMap<u32, usize> = sets.into_iter().map(|(k, v)| (k, v.len())).collect();
    let per_type: std::collections::HashMap<u32, (usize, usize)> = types.into_iter()
        .map(|(k, (p, h))| (k, (p.len(), h.len())))
        .collect();
    (per_mark, all_ips.len(), per_type)
}

#[derive(Debug, Deserialize)]
pub struct WanBody {
    pub iface: Option<String>,
    pub ip: Option<String>,
    pub gateway: Option<String>,
    pub table: Option<u32>,
    pub mark: Option<u32>,
    pub weight: Option<u32>,
    /// Paso 1 failover: prioridad de la WAN (1 = primaria). 0 = auto por mark.
    pub priority: Option<u32>,
    /// Paso 2: target extra de sonda por WAN ("" = usar el global de probe).
    pub probe_target: Option<String>,
}

/// Sincroniza hotspot/postrouting con las WANs configuradas
/// Se llama desde apply_nft_rules y desde main.rs al iniciar
pub fn sync_hotspot_wans(state: &MwanState) {
    // FIX 2026-09-11 (fragilidad): ANTES hacia flush de TODA la cadena y
    // recreaba solo las WANs del estado MWAN -> si el estado venia sin
    // WANs (mwan.json corrupto/vacio) los clientes quedaban SIN masquerade
    // (sin NAT/salida). Ahora reconcilia: AGREGA las que falten y BORRA las
    // obsoletas (iface que ya no es WAN) — solo las nuestras (comment).
    if state.wans.is_empty() {
        crate::zlog!("[MWAN] sync_hotspot_wans: estado sin WANs — postrouting intacto (sin flush)");
        return;
    }
    const TAG: &str = "Risp-wan-nat";
    let actuales = std::process::Command::new("nft")
        .args(["-a", "list", "chain", "inet", "hotspot", "postrouting"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    let wanted: Vec<String> = state.wans.values()
        .filter(|w| !w.iface.is_empty()).map(|w| w.iface.clone()).collect();

    // Borrar masquerade OBSOLETO de una WAN retirada/cambiada de iface.
    for line in actuales.lines() {
        if !line.contains(TAG) { continue; }
        let oif = line.split("oif \"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("").to_string();
        let handle = line.split("# handle").nth(1)
            .and_then(|s| s.trim().split_whitespace().next()).unwrap_or("").to_string();
        if oif.is_empty() || handle.is_empty() { continue; }
        if !wanted.contains(&oif) {
            crate::zlog!("[MWAN] sync_hotspot_wans: masquerade obsoleto de {} (handle {}) — borrando", oif, handle);
            let _ = std::process::Command::new("nft")
                .args(["delete", "rule", "inet", "hotspot", "postrouting", "handle", &handle])
                .output();
        }
    }

    for (_, wan) in &state.wans {
        if wan.iface.is_empty() { continue; }
        if !actuales.contains(&format!("oif \"{}\" masquerade", wan.iface)) {
            nft_script(&format!(
                "add rule inet hotspot postrouting oif \"{}\" masquerade comment \"{}\"", wan.iface, TAG
            ));
        }
    }
}

/// FIX 2026-09-11 (Paso 3): asegura la entrada `tabla nombre` en
/// /etc/iproute2/rt_tables (necesaria para `ip rule ... lookup <nombre>` y para
/// el speedtest) y DEDUPLICA las repetidas. Idempotente.
pub fn ensure_rt_table(name: &str, table: u32) {
    if name.is_empty() || table == 0 { return; }
    const RT: &str = "/etc/iproute2/rt_tables";
    let Ok(content) = std::fs::read_to_string(RT) else { return };
    let want = format!("{} {}", table, name);
    let mut out: Vec<String> = Vec::new();
    let mut seen = false;
    let mut changed = false;
    for line in content.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') { out.push(line.to_string()); continue; }
        let mut it = t.split_whitespace();
        let _id = it.next().unwrap_or("");
        let nm = it.next().unwrap_or("");
        if nm == name {
            if seen { changed = true; continue; }   // duplicado -> fuera
            seen = true;
            if t != want { changed = true; }
            out.push(want.clone());
            continue;
        }
        out.push(line.to_string());
    }
    if !seen { out.push(want.clone()); changed = true; }
    if changed {
        let body = out.join("\n") + "\n";
        match std::fs::write(RT, body) {
            Ok(_) => crate::zlog!("[MWAN] rt_tables: entrada '{}' asegurada (deduplicado)", want),
            Err(e) => crate::zlog!("[MWAN] rt_tables: error escribiendo: {}", e),
        }
    }
}

/// FIX 2026-09-13 (#3 N-WANs): asegura la ruta default de la TABLA de una WAN.
/// ANTES solo se creaba desde /api/mwan/status (poll de la UI, perezoso) o al
/// cambiar IP/gateway por POST: una 3ª WAN añadida con la IP ya puesta en la
/// iface (real_ip == ip -> apply_wan_ip_change se salta) quedaba con su tabla
/// VACIA -> `ip rule fwmark 0x3 lookup wan3` no encontraba ruta y el flujo caia
/// a la tabla main (salida por eth0 con mark 0x3, sin masquerade que lo cubra)
/// = la 3ª WAN no recibia trafico. Idempotente (`route replace`).
pub fn ensure_wan_route(wan: &WanConfig) {
    if wan.iface.is_empty() || wan.gateway.is_empty() || wan.table == 0 {
        return;
    }
    exec_cmd("ip", &["route", "replace", "default", "via", &wan.gateway,
        "dev", &wan.iface, "table", &wan.table.to_string()]);
}

/// Reparto ponderado del trafico nuevo (Paso 3): recibe (mark, peso) YA
/// ordenados por mark y devuelve el mapa del `numgen random mod 100`.
/// Pura y testeable. Cada WAN recibe un rango contiguo proporcional a su peso y
/// la ULTIMA se lleva el resto, de modo que el mapa cubre 0..99 exacto y
/// ninguna WAN queda con span 0 — es lo que hace funcionar el reparto con 3, 4
/// o N WANs (con la formula vieja la 3ª en adelante recibia 0 trafico).
fn distribution_map(wans: &[(u32, u32)]) -> String {
    let n = wans.len();
    let total: u32 = wans.iter().map(|(_, w)| (*w).max(1)).sum();
    let mut map = String::new();
    let mut lo = 0u32;
    for (i, (mark, weight)) in wans.iter().enumerate() {
        let w = (*weight).max(1);
        let span = if i + 1 == n { 100u32.saturating_sub(lo) } else { (100 * w) / total.max(1) };
        let mut hi = (lo + span).min(100);
        if hi <= lo { hi = (lo + 1).min(100); } // nunca rango vacio
        if i > 0 { map.push_str(", "); }
        map.push_str(&format!("{}-{} : 0x{:x}", lo, hi.saturating_sub(1), mark));
        lo = hi;
    }
    if lo < 100 {
        if !map.is_empty() { map.push_str(", "); }
        map.push_str(&format!("{}-99 : 0x{:x}", lo, wans.last().map(|(m, _)| *m).unwrap_or(1)));
    }
    map
}

#[cfg(test)]
mod tests {
    use super::distribution_map;

    /// "0-49 : 0x1, 50-99 : 0x2" -> [(lo, hi, mark)]
    fn parse(map: &str) -> Vec<(u32, u32, u32)> {
        map.split(", ").map(|r| {
            let (rng, mark) = r.split_once(" : 0x").expect("formato rango");
            let (lo, hi) = rng.split_once('-').expect("formato lo-hi");
            (lo.parse().unwrap(), hi.parse().unwrap(), u32::from_str_radix(mark, 16).unwrap())
        }).collect()
    }

    #[test]
    fn dos_wan_reparto_mitad_y_mitad() {
        assert_eq!(distribution_map(&[(1, 1), (2, 1)]), "0-49 : 0x1, 50-99 : 0x2");
    }

    /// El caso reportado: con 3+ WANs NINGUNA puede quedar sin trafico.
    #[test]
    fn n_wans_cubren_100_sin_rangos_vacios() {
        for n in 2..=6u32 {
            for w in 1..=5u32 {
                let wans: Vec<(u32, u32)> = (0..n).map(|i| (i + 1, w)).collect();
                let rs = parse(&distribution_map(&wans));
                assert_eq!(rs.len() as u32, n, "n={}: deben salir {} rangos", n, n);
                assert_eq!(rs[0].0, 0, "n={}: el primero arranca en 0", n);
                assert_eq!(rs[rs.len() - 1].1, 99, "n={} w={}: el ultimo cierra en 99", n, w);
                for i in 0..rs.len() {
                    assert!(rs[i].1 >= rs[i].0, "n={}: rango vacio/invertido {:?}", n, rs[i]);
                    if i > 0 { assert_eq!(rs[i].0, rs[i - 1].1 + 1, "n={}: hueco o desorden", n); }
                }
            }
        }
    }

    #[test]
    fn pesos_asimetricos_son_proporcionales() {
        let rs = parse(&distribution_map(&[(1, 3), (2, 1)]));
        let w1 = rs[0].1 - rs[0].0 + 1;
        let w2 = rs[1].1 - rs[1].0 + 1;
        assert!(w1 > w2 * 2, "3:1 deberia dar mas del doble: {} vs {}", w1, w2);
    }
}

/// FIX-5 (BUG-1e/1f): toda la secuencia nft + ip rules en spawn_blocking.
pub async fn apply_nft_rules(state: &MwanState) {
    let state_c = state.clone();
    tokio::task::spawn_blocking(move || {
    exec_cmd("nft", &["delete", "table", "inet", "mwan"]);
    exec_cmd("nft", &["add", "table", "inet", "mwan"]);

    // Sincronizar hotspot/postrouting con todas las WANs configuradas
    sync_hotspot_wans(&state_c);

    // WANs UP (candidatas al reparto) y TODAS las configuradas (masquerade y
    // return). Ordenadas por mark: sin esto el HashMap decide el reparto y con
    // pesos asimetricos el rango alto caia en una WAN u otra segun el arranque.
    let mut wans: Vec<(&String, &WanConfig)> = state_c.wans.iter()
        .filter(|(_, w)| w.status == "up" && !w.iface.is_empty()).collect();
    wans.sort_by_key(|(n, w)| (w.mark, (*n).clone()));
    let mut all: Vec<(&String, &WanConfig)> = state_c.wans.iter()
        .filter(|(_, w)| !w.iface.is_empty()).collect();
    all.sort_by_key(|(n, w)| (w.mark, (*n).clone()));

    // GUARDA Paso 2 (modo degradado): sin ninguna WAN UP NO se sale antes de
    // crear cadenas/masquerade — los clientes conservan NAT (reglas de todas
    // las WANs configuradas) y el trafico nuevo sin mark usa la tabla main.
    if wans.is_empty() {
        crate::zlog!("[MWAN] CRITICAL: ninguna WAN UP — sin regla de mark para trafico nuevo (degradado, masquerade conservado)");
    }

    nft_script("add chain inet mwan prerouting { type filter hook prerouting priority mangle; policy accept; }");
    nft_script("add chain inet mwan postrouting { type nat hook postrouting priority srcnat; policy accept; }");
    // Comodin wg* (antes "wg0" fijo): exime del reparto al trafico VPN -> red WG.
    nft_script("add rule inet mwan prerouting iifname \"wg*\" ip daddr 10.7.0.0/24 accept");
    // Acceso remoto (/ip/remote): el DNAT 8082/443 desde VPN o eth1 va a un
    // equipo LOCAL y NO debe marcarse para salir por WAN (si se marca, ip rule
    // 1401/1402 lo manda a tabla wan1/wan2 y se pierde). Los puertos del DNAT
    // llegan aqui ANTES del dstnat (mangle -150 < dstnat -100), por eso se
    // exime por puerto y no por daddr.
    nft_script("add rule inet mwan prerouting iifname { \"wg*\", \"eth1\" } tcp dport { 8082, 443 } return");

    // Reparto de trafico NUEVO segun modo (Paso 2):
    //  - failover: TODO a la WAN activa (menor priority; 0 = menor mark).
    //  - round-robin: numgen ponderado por el primer valor de distribution,
    //    repartido entre TODAS las WANs UP (antes: la 3ª en adelante recibia
    //    span 0 y quedaba sin trafico).
    let failover = state_c.mode == "failover";
    if failover {
        if let Some((name, wan)) = active_wan(&state_c) {
            nft_script(&format!("add rule inet mwan prerouting ct state new meta mark set 0x{:x}", wan.mark));
            nft_script("add rule inet mwan prerouting ct state new ct mark set meta mark");
            crate::zlog!("[MWAN] modo failover: trafico nuevo -> {} ({}) mark 0x{:x}", name, wan.iface, wan.mark);
        }
    } else if wans.len() >= 2 {
        // FIX 2026-09-11 (Paso 3) + 2026-09-13 (#3 N-WANs): reparto ponderado
        // por `weight` con N WANs (la 3ª en adelante ya no recibe span 0).
        let pairs: Vec<(u32, u32)> = wans.iter().map(|(_, w)| (w.mark, w.weight.max(1))).collect();
        let map = distribution_map(&pairs);
        nft_script(&format!(
            "add rule inet mwan prerouting ct state new meta mark set numgen random mod 100 map {{ {} }}", map
        ));
        nft_script("add rule inet mwan prerouting ct state new ct mark set meta mark");
    } else if wans.len() == 1 {
        let primary = &wans[0];
        nft_script(&format!("add rule inet mwan prerouting ct state new meta mark set 0x{:x}", primary.1.mark));
        nft_script("add rule inet mwan prerouting ct state new ct mark set meta mark");
    }

    // FIX (2026-07-31, VERIFICADO EN VIVO): return por iif de las WANs, NO por daddr.
    // El return viejo usaba `ip daddr { redes locales }` asumiendo que las respuestas de
    // internet llegan al hook mangle con dst = IP del cliente. FALSO: el mangle prerouting
    // (-150) corre ANTES del dstnat (-100); la respuesta entra por la WAN con dst = IP
    // publica de la WAN (ej. 192.168.3.105). El return viejo nunca matcheaba → la regla
    // 'established,related meta mark set ct mark' marcaba la respuesta → ip rule → tabla
    // wanN → re-enviada a la WAN (ROUTING LOOP: el cliente retransmite SYN, nunca recibe
    // respuesta → "site can't be reached" / "No internet connection").
    // FIX REAL: no restaurar fwmark en established que ENTRAN por las WANs (eth0/eth1) —
    // son respuestas para clientes internos (hotspot/PPPoE) que deben rutear por tabla
    // main → eth3/ppp0. Los ACKs de clientes (iif eth3/ppp*) SI se marcan → sticky WAN
    // se mantiene (cada conexion sale por la misma WAN del SYN).
    // Return por iif: TODAS las WANs configuradas (no solo las UP) — si una WAN
    // vuelve, sus respuestas no deben re-marcarse (evita el routing loop).
    let wan_ifaces: Vec<String> = all.iter().map(|(_, w)| format!("\"{}\"", w.iface)).collect();
    nft_script(&format!(
        "add rule inet mwan prerouting ct state established,related iif {{ {} }} return",
        wan_ifaces.join(", ")
    ));

    nft_script("add rule inet mwan prerouting ct state established,related meta mark set ct mark");

    // Masquerade de TODAS las WANs configuradas (no solo las UP): en modo
    // degradado (0 WAN up) los clientes conservan NAT y el trafico sin mark
    // sale por la tabla main. Antes, con 0 WAN up, la tabla quedaba SIN
    // masquerade y las conexiones con mark viejo perdian el NAT.
    for (_, wan) in &all {
        nft_script(&format!(
            "add rule inet mwan postrouting oif \"{}\" meta mark 0x{:x} masquerade", wan.iface, wan.mark
        ));
    }

    flush_ip_rules();

    // FIX 2026-09-13 (#3 N-WANs): ruta default de la tabla de CADA WAN
    // configurada, idempotente. Sin esto una WAN nueva (3ª en adelante) quedaba
    // con su tabla VACIA (la creaba solo el poll de la UI o un cambio de IP) y
    // su trafico caia a la tabla main: no salia por esa WAN = "la 3ª WAN no
    // recibe trafico". Se asegura para todas (UP o DOWN), igual que la ip rule.
    for (_, wan) in &all {
        ensure_wan_route(wan);
    }

    // ip rule de TODAS las configuradas: el trafico con mark viejo sigue
    // ruteando por su tabla aunque la WAN este DOWN (su route sigue ahi), y en
    // cuanto vuelva ya esta lista sin esperar un ciclo del watchdog.
    for (_, wan) in &all {
        let mark_hex = format!("0x{:x}", wan.mark);
        exec_cmd("ip", &["-4", "rule", "add", "fwmark", &mark_hex,
            "table", &wan.table.to_string(), "prio", &format!("{}", 1400 + wan.mark)]);
    }
    }).await.ok();
}

fn nft_script(script: &str) {
    let mut child = match std::process::Command::new("nft")
        .args(["-f", "-"])
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            crate::zlog!("[MWAN] nft spawn fallo: {}", e);
            return;
        }
    };
    use std::io::Write;
    if let Some(stdin) = child.stdin.as_mut() {
        let _ = stdin.write_all(script.as_bytes());
    }
    // FIX P3 (2026-09-06): cerrar stdin ANTES de wait() — nft -f - lee
    // hasta EOF; con stdin abierto wait() podia bloquear el hilo del pool
    // spawn_blocking (scripts grandes). Ademas se lee stderr: antes los
    // errores de reglas eran silenciosos (MWAN muerto sin pistas).
    drop(child.stdin.take());
    let status = child.wait();
    let mut err = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        use std::io::Read;
        let _ = stderr.read_to_string(&mut err);
    }
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => crate::zlog!("[MWAN] nft -f - exit {}: {}", s, err.trim()),
        Err(e) => crate::zlog!("[MWAN] nft wait error: {}", e),
    }
}

fn exec_cmd(cmd: &str, args: &[&str]) {
    let _ = std::process::Command::new(cmd)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
}

fn flush_ip_rules() {
    for i in 1400..=1510_i32 {
        let _ = std::process::Command::new("ip")
            .args(["-4", "rule", "del", "prio", &i.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output();
    }
}

/// Aplica cambio de IP/gateway de una WAN en vivo y persistente:
/// 1. `ip addr add <ip>/<prefix> dev <iface>` (si no existe) — aplicar en vivo
/// 2. Borra cualquier otra IPv4 de la interfaz (idempotente, nunca sin IP)
/// 3. `ip route replace default via <gw> dev <iface> table <N>` — gateway en vivo
/// 4. Actualizar /etc/network/interfaces (bloque `iface <iface> inet static`)
async fn apply_wan_ip_change(iface: &str, new_ip: &str, new_gw: &str, table: u32) -> Result<(), (StatusCode, String)> {
    // Listar TODAS las IPv4 actuales de la interfaz
    let out = Command::new("ip")
        .args(["-o", "-4", "addr", "show", "dev", iface])
        .output()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("ip addr show: {}", e)))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let current_ips: Vec<String> = stdout
        .lines()
        .filter_map(|l| {
            l.split_whitespace().find(|p| p.contains('/') && !p.starts_with('(')).map(|p| p.to_string())
        })
        .collect();

    if current_ips.is_empty() {
        // Interfaz sin IPv4: agregar la nueva IP directo (caso recovery/limpieza)
        let prefix = "24";
        let new_cidr = format!("{}/{}", new_ip, prefix);
        let add_out = Command::new("ip")
            .args(["addr", "add", &new_cidr, "dev", iface])
            .output()
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("ip addr add: {}", e)))?;
        if !add_out.status.success() {
            let err = String::from_utf8_lossy(&add_out.stderr);
            return Err((StatusCode::INTERNAL_SERVER_ERROR, format!("ip addr add fallo: {}", err.trim())));
        }
        if !new_gw.is_empty() && table > 0 {
            let _ = Command::new("ip")
                .args(["route", "replace", "default", "via", new_gw, "dev", iface, "table", &table.to_string()])
                .output()
                .await;
        }
        update_interfaces_conf(iface, new_ip, prefix, new_gw)?;
        return Ok(());
    }
    let prefix = current_ips[0].split('/').nth(1).unwrap_or("24").to_string();
    let new_cidr = format!("{}/{}", new_ip, prefix);

    // Idempotente: si ya solo existe la IP deseada, no tocar las IPs
    if !(current_ips.len() == 1 && current_ips[0] == new_cidr) {
        // PITFALL kernel: con 2 IPs del mismo prefijo, la 2da es "secondary" ligada a la
        // primary. `ip addr del` de la primary ELIMINA TAMBIÉN la secondary.
        // Solución: flush IPv4 + add (nunca deja IPs huerfanas del mismo prefijo).
        let _ = Command::new("ip")
            .args(["-4", "addr", "flush", "dev", iface])
            .output()
            .await;
        let add_out = Command::new("ip")
            .args(["addr", "add", &new_cidr, "dev", iface])
            .output()
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("ip addr add: {}", e)))?;
        if !add_out.status.success() {
            let err = String::from_utf8_lossy(&add_out.stderr);
            // P1: rollback — si el add falla, RESTAURAR las IPs que el flush
            // borro (antes la iface quedaba SIN IPv4 = perdida de esa WAN)
            for old in &current_ips {
                let _ = Command::new("ip")
                    .args(["addr", "add", old, "dev", iface])
                    .output().await;
            }
            return Err((StatusCode::INTERNAL_SERVER_ERROR, format!("ip addr add fallo (rollback aplicado): {}", err.trim())));
        }
    }

    if !new_gw.is_empty() && table > 0 {
        // Ruta en la tabla del mark (no en main, para no mover el tráfico WG/SSH)
        let _ = Command::new("ip")
            .args(["route", "replace", "default", "via", new_gw, "dev", iface, "table", &table.to_string()])
            .output()
            .await;
    }

    // Persistir en /etc/network/interfaces
    update_interfaces_conf(iface, new_ip, &prefix, new_gw)?;

    Ok(())
}

/// Reemplaza `address` y `gateway` dentro del bloque `iface <iface> inet static`
/// en /etc/network/interfaces.
fn update_interfaces_conf(iface: &str, new_ip: &str, prefix: &str, new_gw: &str) -> Result<(), (StatusCode, String)> {
    const NETWORK_CONF: &str = "/etc/network/interfaces";
    let content = std::fs::read_to_string(NETWORK_CONF)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Error leyendo {}: {}", NETWORK_CONF, e)))?;
    let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();

    let mut in_block = false;
    let mut found_iface = false;
    let mut changed = false;
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim_start().to_string();
        let parts: Vec<&str> = trimmed.split_whitespace().collect();

        // Entrar al bloque de esta interfaz (exacto, no eth10/eth1.5)
        if !in_block && parts.len() >= 2 && parts[0] == "iface" && parts[1] == iface && parts.get(2) == Some(&"inet") {
            in_block = true;
            found_iface = true;
            i += 1;
            continue;
        }

        if in_block {
            // Salir del bloque si empieza otro iface o auto
            if (parts.first() == Some(&"iface") && parts.get(1) != Some(&iface))
                || parts.first() == Some(&"auto")
            {
                in_block = false;
                continue;
            }
            if parts.first() == Some(&"address") {
                lines[i] = format!("    address {}/{}", new_ip, prefix);
                changed = true;
            } else if parts.first() == Some(&"gateway") && !new_gw.is_empty() {
                lines[i] = format!("    gateway {}", new_gw);
                changed = true;
            }
        }
        i += 1;
    }

    if !found_iface {
        return Err((StatusCode::BAD_REQUEST, format!("No se encontro bloque 'iface {} inet' en {}", iface, NETWORK_CONF)));
    }
    if changed {
        let new_content = lines.join("\n") + "\n";
        std::fs::write(NETWORK_CONF, new_content.as_bytes())
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Error escribiendo {}: {}", NETWORK_CONF, e)))?;
    }
    Ok(())
}

pub async fn post_mwan_config(
    body: axum::body::Bytes,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let payload: serde_json::Value = serde_json::from_slice(&body)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("JSON invalido: {}", e)))?;

    let mode = payload.get("mode").and_then(|v| v.as_str()).map(|s| s.to_string());
    let distribution = payload.get("distribution").and_then(|v| v.as_str()).map(|s| s.to_string());
    // Paso 3: la UI puede mandar el bloque probe completo o parcial (serde
    // default cubre los campos ausentes).
    let probe_val = payload.get("probe").cloned();
    let wans_val = payload.get("wans");

    // --- Fase 1: parsear body + aplicar cambios de IP en vivo (FUERA del lock) ---
    let mut wans_map: HashMap<String, WanBody> = HashMap::new();
    let mut clear_existing = false;

    if let Some(wans_val) = wans_val {
        match wans_val {
            serde_json::Value::Object(obj) => {
                for (name, val) in obj {
                    if let Ok(body) = serde_json::from_value::<WanBody>(val.clone()) {
                        wans_map.insert(name.clone(), body);
                    }
                }
            }
            serde_json::Value::Array(arr) => {
                clear_existing = true;
                for (i, val) in arr.iter().enumerate() {
                    if let Ok(body) = serde_json::from_value::<WanBody>(val.clone()) {
                        let name = format!("wan{}", i + 1);
                        wans_map.insert(name, body);
                    }
                }
            }
            _ => {}
        }
    }

    // Snapshot de wans actuales (para fallback de IP) sin mantener el lock
    let prev_wans: HashMap<String, WanConfig> = {
        let st = store().state.lock().unwrap_or_else(|e| e.into_inner());
        st.wans.clone()
    };

    // P1: validar entradas ANTES de tocar el sistema (antes iface con IP
    // basura = DoS; inyección de lineas en /etc/network/interfaces)
    for (name, wan_body) in &wans_map {
        if let Some(iface) = &wan_body.iface {
            if iface.is_empty() || !iface.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.') {
                return Err((StatusCode::BAD_REQUEST, format!("iface invalida en {}: {}", name, iface)));
            }
        }
        for (label, val) in [("ip", &wan_body.ip), ("gateway", &wan_body.gateway)] {
            if let Some(v) = val {
                if !v.is_empty() && v.parse::<std::net::Ipv4Addr>().is_err() {
                    return Err((StatusCode::BAD_REQUEST, format!("{} invalida en {}: {}", label, name, v)));
                }
            }
        }
    }

    // Aplicar cambios de IP/gateway en vivo + persistir interfaces (await, sin lock)
    for (name, wan_body) in &wans_map {
        let iface = wan_body.iface.clone().unwrap_or_default();
        let gateway = wan_body.gateway.clone().unwrap_or_default();
        let table = wan_body.table.unwrap_or(0);
        let ip = wan_body.ip.clone().unwrap_or_else(|| {
            prev_wans.get(name).map(|w| w.ip.clone()).unwrap_or_default()
        });

        if !iface.is_empty() && !ip.is_empty() {
            let (real_ip, real_gw) = detect_iface_wan(&iface).await.unwrap_or_default();
            if real_ip != ip || (!gateway.is_empty() && real_gw != gateway) {
                apply_wan_ip_change(&iface, &ip, &gateway, table).await?;
            }
        }
    }

    // --- Fase 2: actualizar estado en memoria (lock corto) ---
    // FIX-5: clonar y SOLTAR el lock antes del .await (MutexGuard std no
    // es Send -> cruzar await rompe el trait Handler de axum, BUG-11).
    let new_state = {
        // P1: lock RMW — serializa el read-modify del estado MWAN (dos POSTs
        // concurrentes perdían wans si ambos partian del mismo snapshot)
        static MWAN_STATE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _g = MWAN_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = store().state.lock().unwrap_or_else(|e| e.into_inner());

        if let Some(mode_str) = mode {
            state.mode = mode_str;
        }
        if let Some(dist_str) = distribution {
            state.distribution = dist_str;
        }
        // Paso 3: sonda de salud desde la UI (switch ON/OFF + parametros)
        if let Some(pv) = probe_val {
            match serde_json::from_value::<ProbeCfg>(pv) {
                Ok(pc) => state.probe = pc,
                Err(e) => crate::zlog!("[MWAN] probe invalido en POST: {}", e),
            }
        }

        if clear_existing {
            state.wans.clear();
        }
        for (name, wan_body) in wans_map {
            let iface = wan_body.iface.clone().unwrap_or_default();
            let gateway = wan_body.gateway.clone().unwrap_or_default();
            let table = wan_body.table.unwrap_or(0);
            let mark = wan_body.mark.unwrap_or(0);
            // Paso 3: el weight YA se usa en el reparto (antes se descartaba).
            let weight = wan_body.weight.unwrap_or(1).max(1);

            let ip = wan_body.ip.clone().unwrap_or_else(|| {
                state.wans.get(&name).map(|w| w.ip.clone()).unwrap_or_default()
            });

            // FIX 2026-09-11 (Paso 1/F3): conservar el status REAL de la WAN si
            // su config no cambio. Antes TODO POST forzaba "up" y revivia una
            // WAN caida hasta el siguiente ciclo del watchdog (el POST de la UI
            // manda el array -> clear_existing -> todas volvian a "up").
            // WAN nueva o con iface/ip/gw distintos: "up" (sonda corrige en <=30s).
            let status = match prev_wans.get(&name) {
                Some(p) if p.iface == iface && p.ip == ip && p.gateway == gateway => p.status.clone(),
                _ => "up".to_string(),
            };

            state.wans.insert(name.clone(), WanConfig {
                iface: iface.clone(),
                ip: ip.clone(),
                gateway: gateway.clone(),
                status,
                table,
                mark,
                priority: wan_body.priority.unwrap_or(0),
                // El POST de la UI no manda probe_target: conservar el previo.
                probe_target: wan_body.probe_target.clone()
                    .or_else(|| prev_wans.get(&name).map(|p| p.probe_target.clone()))
                    .unwrap_or_default(),
                weight,
            });
        }
        state.clone()
    };

    // Paso 3: asegurar la entrada de cada tabla WAN en /etc/iproute2/rt_tables
    // (idempotente y deduplicado) — necesario para `lookup <nombre>` y speedtest.
    for (name, wan) in &new_state.wans {
        if wan.table > 0 { ensure_rt_table(name, wan.table); }
    }

    apply_nft_rules(&new_state).await;
    // Paso 1: re-anclar el tunel WG a la WAN activa (idempotente).
    set_tunnel_fwmark(&new_state);
    write_state(&new_state);
    Ok(Json(serde_json::json!({"status": "ok", "message": "configuracion guardada"})))
}

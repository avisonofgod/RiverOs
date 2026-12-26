//! AdFiltro — filtrado DNS por zonas locales de unbound, gestionado desde Risp.
//!
//! Diseño (plan /root/plan-adfiltro.md v5):
//!   - El filtro aplica SOLO a hotspot (subred del gw del hotspot, ej. 192.168.10.0/24) y
//!     PPPoE (subred del nas_ip, ej. 192.168.20.0/24) mediante `view` de unbound +
//!     `access-control-view`. **WireGuard y LAN quedan FUERA del filtro** (nunca se toca su
//!     acceso ni su resolucion: si se perdiera el acceso remoto no hay acceso fisico).
//!   - Estados: "off" (clientes reciben DNS publicos configurables) |
//!     "opcional" (reciben el gateway: filtra solo a quien use ese DNS) |
//!     "forzado" (gateway + redireccion nft del 53 en br0/ppp* y bloqueo de DoT 853).
//!   - Aplicacion TRANSACCIONAL **sin copias en disco** (H34, 2026-09-29): escribir ->
//!     `unbound-checkconf` -> swap -> reload/restart -> autotest. Si el autotest falla, se
//!     **regenera** la configuracion previa desde `/etc/Risp/adblock.json` (el estado completo
//!     -config, zonas, DNS entregado y nft- es reconstruible, no hace falta guardar nada).
//!
//! Rutas API: /api/adfiltro/{status,blocked,config,mode,lists,domains,update}

use axum::{http::StatusCode, Json};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use crate::zlog;

const CFG_PATH: &str = "/etc/Risp/adblock.json";
const DATA_DIR: &str = "/etc/Risp/adblock-data";
const ZONES_CONF: &str = "/etc/unbound/unbound.conf.d/adfiltro-zones.conf";
const UNBOUND_CONF: &str = "/etc/unbound/unbound.conf";
const DNSMASQ_CONF: &str = "/etc/dnsmasq.conf";
const PPP_OPTS: &str = "/etc/ppp/pppoe-server-options";

const SELFTEST_NAME: &str = "adfiltro-selftest.test";
const LOG_PATH: &str = "/var/log/adfiltro.log";
const MARK_BEGIN: &str = "# >>> AdFiltro (gestionado por Risp — no editar a mano) >>>";
const MARK_END: &str = "# <<< AdFiltro <<<";

// ───────────────────────── configuracion ─────────────────────────

fn d_true() -> bool { true }
fn d_mode() -> String { "opcional".to_string() }
fn d_dns_off() -> Vec<String> { vec!["9.9.9.9".to_string(), "1.1.1.1".to_string()] }
fn d_maxlog() -> u64 { 32 }
fn d_interval() -> u64 { 168 }
fn d_hs_sn() -> String { "192.168.10.0/24".to_string() }
fn d_ppp_sn() -> String { "192.168.20.0/24".to_string() }

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct AdList {
    #[serde(default)] pub name: String,
    #[serde(default)] pub url: String,
    #[serde(default)] pub rules: u64,
    #[serde(default)] pub enabled: bool,
    #[serde(default)] pub last_update: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AdFiltroCfg {
    #[serde(default = "d_true")] pub enabled: bool,
    #[serde(default = "d_mode")] pub mode: String,            // off | opcional | forzado
    #[serde(default)] pub lists: Vec<AdList>,
    #[serde(default)] pub whitelist: Vec<String>,
    #[serde(default)] pub blacklist: Vec<String>,
    #[serde(default = "d_dns_off")] pub dns_off: Vec<String>,
    #[serde(default = "d_hs_sn")] pub hotspot_subnet: String,
    #[serde(default = "d_ppp_sn")] pub pppoe_subnet: String,
    #[serde(default)] pub log_blocked: bool,
    #[serde(default = "d_maxlog")] pub max_log_mb: u64,
    #[serde(default)] pub auto_update: bool,
    #[serde(default = "d_interval")] pub update_interval_h: u64,
    #[serde(default)] pub last_update: String,
    #[serde(default)] pub last_update_epoch: u64,
    #[serde(default)] pub stats: serde_json::Value,
}

fn default_lists() -> Vec<AdList> {
    vec![
        AdList { name: "AdAway".into(), url: "https://adaway.org/hosts.txt".into(),
                 rules: 0, enabled: true, last_update: String::new() },
        AdList { name: "StevenBlack".into(),
                 url: "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts".into(),
                 rules: 0, enabled: false, last_update: String::new() },
        AdList { name: "OISD".into(), url: "https://big.oisd.nl/domainswild".into(),
                 rules: 0, enabled: false, last_update: String::new() },
    ]
}

pub fn load_cfg() -> AdFiltroCfg {
    match fs::read_to_string(CFG_PATH).ok().and_then(|t| serde_json::from_str::<AdFiltroCfg>(&t).ok()) {
        Some(mut c) => {
            if c.lists.is_empty() { c.lists = default_lists(); }
            if c.mode.is_empty() { c.mode = "opcional".into(); }
            if c.mode != "off" && !c.enabled { c.mode = "off".to_string(); }
            c
        }
        None => AdFiltroCfg {
            enabled: true, mode: "opcional".into(), lists: default_lists(),
            whitelist: vec![], blacklist: vec![], dns_off: d_dns_off(),
            hotspot_subnet: d_hs_sn(), pppoe_subnet: d_ppp_sn(),
            log_blocked: false, max_log_mb: d_maxlog(),
            auto_update: false, update_interval_h: d_interval(),
            last_update: String::new(), last_update_epoch: 0, stats: serde_json::json!({}),
        },
    }
}

pub fn save_cfg(cfg: &AdFiltroCfg) -> Result<(), String> {
    let txt = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    let tmp = format!("{}.tmp-{}", CFG_PATH, std::process::id());
    fs::write(&tmp, txt).map_err(|e| e.to_string())?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    fs::rename(&tmp, CFG_PATH).map_err(|e| e.to_string())
}

fn now_str() -> String {
    let out = std::process::Command::new("date").args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output();
    match out { Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(), Err(_) => String::new() }
}

fn now_epoch() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ───────────────────────── subredes / DNS entregado ─────────────────────────

fn hotspot_gw() -> String {
    let gw = super::hotspot::get_hs_config().gw;
    if gw.is_empty() { "192.168.10.1".into() } else { gw }
}

fn ppp_gw() -> String {
    super::ppp_radius::load_config().nas_ip
}

/// DNS que deben recibir los clientes segun el estado (OFF -> publicos; si no -> gateway).
fn dns_entregado(cfg: &AdFiltroCfg) -> (String, String) {
    if cfg.mode == "off" {
        let lista: Vec<String> = cfg.dns_off.iter().filter(|d| d.parse::<std::net::Ipv4Addr>().is_ok()).cloned().collect();
        let l = if lista.is_empty() { d_dns_off() } else { lista };
        (l.join(","), l.first().cloned().unwrap_or_default())
    } else {
        (hotspot_gw(), ppp_gw())
    }
}

// ───────────────────────── listas -> zonas ─────────────────────────

fn list_path(name: &str) -> String { format!("{}/{}.txt", DATA_DIR, name) }

/// Extrae dominios de una lista (formato hosts o lista de dominios/wildcards).
fn parsear_lista(txt: &str) -> Vec<String> {
    let mut v = Vec::new();
    for raw in txt.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with('!') || l.starts_with('[') { continue; }
        let mut dom = l;
        if let Some(rest) = l.strip_prefix("0.0.0.0 ") { dom = rest.trim(); }
        else if let Some(rest) = l.strip_prefix("127.0.0.1 ") { dom = rest.trim(); }
        else if l.contains(char::is_whitespace) { continue; }   // no-hosts y con espacios -> fuera
        let dom = dom.trim_start_matches("*.").trim_start_matches('.').trim_end_matches('.');
        if dom.is_empty() || dom.len() > 253 || !dom.contains('.') { continue; }
        if dom.contains('/') || dom.contains(' ') { continue; }
        if !dom.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') { continue; }
        v.push(dom.to_ascii_lowercase());
    }
    v.sort(); v.dedup();
    v
}

/// Zonas finales = todas las listas activas + blacklist - whitelist (whitelist gana).
fn recolectar_zonas(cfg: &AdFiltroCfg) -> std::collections::BTreeSet<String> {
    let mut set: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for l in cfg.lists.iter().filter(|l| l.enabled) {
        if let Ok(txt) = fs::read_to_string(list_path(&l.name)) {
            for d in parsear_lista(&txt) { set.insert(d); }
        }
    }
    for d in &cfg.blacklist { set.insert(d.to_ascii_lowercase()); }
    for d in &cfg.whitelist { set.remove(&d.to_ascii_lowercase()); }
    set
}

fn render_zonas(cfg: &AdFiltroCfg) -> (String, u64) {
    if cfg.mode == "off" || !cfg.enabled {
        return (format!("# Generado por Risp (AdFiltro) — DESACTIVADO {}\n", now_str()), 0);
    }
    let zonas = recolectar_zonas(cfg);
    let mut out = format!("# Generado por Risp (AdFiltro) — {} zonas — {}\n", zonas.len(), now_str());
    out.reserve(zonas.len() * 40);
    for z in &zonas {
        out.push_str("    local-zone: \"");
        out.push_str(z);
        out.push_str("\" redirect\n");
    }
    (out, zonas.len() as u64)
}

// ───────────────────────── unbound.conf (surgery con marcadores) ─────────────────────────

fn build_unbound_conf(cfg: &AdFiltroCfg) -> Result<String, String> {
    let actual = fs::read_to_string(UNBOUND_CONF).map_err(|e| e.to_string())?;
    // 1. quitar el bloque AdFiltro previo (marcadores) y los include de listas de zonas
    let mut lineas: Vec<String> = Vec::new();
    let mut dentro = false;
    for l in actual.lines() {
        let t = l.trim();
        if t == MARK_BEGIN { dentro = true; continue; }
        if t == MARK_END { dentro = false; continue; }
        if dentro { continue; }
        if t.starts_with("include:") && (t.contains("adfiltro-zones.conf") || t.contains("adblock.conf")) { continue; }
        if t.starts_with("access-control-view:") { continue; }
        if t.starts_with("local-zone: \"adfiltro-selftest") || t.starts_with("local-data: \"adfiltro-selftest") { continue; }
        if t.starts_with("logfile:") || t.starts_with("log-local-actions:") { continue; }
        lineas.push(l.to_string());
    }
    // 2. insertar ajustes gestionados tras la ultima linea access-control:
    let mut gestionadas: Vec<String> = Vec::new();
    if cfg.enabled && cfg.mode != "off" {
        gestionadas.push(format!("    access-control-view: {} clientes", cfg.hotspot_subnet));
        gestionadas.push(format!("    access-control-view: {} clientes", cfg.pppoe_subnet));
    }
    gestionadas.push(format!("    local-zone: \"{}\" static", SELFTEST_NAME));
    gestionadas.push(format!("    local-data: \"{} A 127.0.0.1\"", SELFTEST_NAME));
    if cfg.log_blocked {
        gestionadas.push("    logfile: \"/var/log/adfiltro.log\"".to_string());
        gestionadas.push("    log-local-actions: yes".to_string());
    }
    let pos = lineas.iter().rposition(|l| l.trim_start().starts_with("access-control:"));
    match pos {
        Some(i) => { for (k, g) in gestionadas.into_iter().enumerate() { lineas.insert(i + 1 + k, g); } }
        None => return Err("unbound.conf sin lineas access-control: — no se toca".into()),
    }
    // 3. view al final (top-level, fuera del bloque server:) con include de zonas
    lineas.push(String::new());
    lineas.push(MARK_BEGIN.to_string());
    if cfg.enabled && cfg.mode != "off" {
        lineas.push("view:".to_string());
        lineas.push("    name: \"clientes\"".to_string());
        lineas.push(format!("    include: \"{}\"", ZONES_CONF));
    } else {
        lineas.push(format!("# AdFiltro desactivado ({}): sin view, sin zonas", now_str()));
    }
    lineas.push(MARK_END.to_string());
    Ok(lineas.join("\n") + "\n")
}

// ───────────────────────── helpers de aplicacion ─────────────────────────

fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new(cmd).args(args).output().map_err(|e| format!("{}: {}", cmd, e))?;
    let so = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let se = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() { return Err(format!("{} {:?} fallo: {} {}", cmd, args, so, se)); }
    Ok(if se.is_empty() { so } else { format!("{} {}", so, se) })
}


fn escribir_0600(path: &str, contenido: &str) -> Result<(), String> {
    let tmp = format!("{}.tmp-{}", path, std::process::id());
    fs::write(&tmp, contenido).map_err(|e| e.to_string())?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644)).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Autotest: unbound debe responder 127.0.0.1 para la zona de prueba.
fn selftest() -> bool {
    for _ in 0..6 {
        if let Ok(out) = std::process::Command::new("nslookup").args([SELFTEST_NAME, "127.0.0.1"]).output() {
            let txt = String::from_utf8_lossy(&out.stdout);
            if txt.contains("127.0.0.1") { return true; }
        }
        std::thread::sleep(std::time::Duration::from_millis(600));
    }
    false
}

/// H34 (2026-09-29): aplica una configuracion y, si falla, **regenera** la anterior.
/// No se guardan copias en disco: todo el estado (unbound.conf, zonas, DNS entregado y reglas
/// nft) se reconstruye desde `/etc/Risp/adblock.json` + `/etc/Risp/adblock-data`.
pub async fn aplicar_config(cfg_nueva: AdFiltroCfg) -> Result<Vec<String>, String> {
    let cfg_previo = load_cfg();
    save_cfg(&cfg_nueva)?;
    match aplicar(&cfg_nueva).await {
        Ok(pasos) => Ok(pasos),
        Err(e) => {
            zlog!("[ADFILTRO] fallo aplicando modo={}: {} — regenerando la configuracion previa (modo={})",
                  cfg_nueva.mode, e, cfg_previo.mode);
            let _ = save_cfg(&cfg_previo);
            match aplicar(&cfg_previo).await {
                Ok(p) => Err(format!("{} — revertido por regeneracion al modo {} ({} pasos)", e, cfg_previo.mode, p.len())),
                Err(e2) => Err(format!("{} — y la reversion tambien fallo: {}", e, e2)),
            }
        }
    }
}

/// DNS entregado a los clientes (dnsmasq hotspot + ms-dns PPPoE).
async fn aplicar_dns_entregado(cfg: &AdFiltroCfg) -> Result<Vec<String>, String> {
    let mut pasos = Vec::new();
    let (hs_dns, ppp_dns) = dns_entregado(cfg);
    // dnsmasq: dhcp-option=<iface>,option:dns-server,<ips>
    let iface = { let i = super::hotspot::get_hs_config().iface; if i.is_empty() { "br0".to_string() } else { i } };
    let conf = fs::read_to_string(DNSMASQ_CONF).map_err(|e| e.to_string())?;
    let pref = format!("dhcp-option={},option:dns-server,", iface);
    let mut hubo = false;
    let mut nuevas: Vec<String> = Vec::new();
    for l in conf.lines() {
        if l.starts_with(&pref) {
            // H32-style: no duplicar la linea — la primera se reescribe, las siguientes se omiten
            if !hubo {
                nuevas.push(format!("{}{}", pref, hs_dns));
                hubo = true;
            }
        } else {
            nuevas.push(l.to_string());
            if l.starts_with(&format!("dhcp-option={},option:router,", iface)) && !hubo {
                nuevas.push(format!("{}{}", pref, hs_dns));
                hubo = true;
            }
        }
    }
    if !hubo { nuevas.push(format!("{}{}", pref, hs_dns)); }
    let texto = nuevas.join("\n") + "\n";
    if texto != conf {
        escribir_0600(DNSMASQ_CONF, &texto)?;
        run("dnsmasq", &["--test"])?;
        run("rc-service", &["dnsmasq", "restart"])?;
        pasos.push(format!("dnsmasq: DNS hotspot -> {}", hs_dns));
    }
    // PPPoE: ms-dns via ppp-radius.json (write_pppoe_options lo regenera)
    let mut pr = super::ppp_radius::load_config();
    let ppp_lista: Vec<String> = if cfg.mode == "off" {
        cfg.dns_off.iter().filter(|d| d.parse::<std::net::Ipv4Addr>().is_ok()).cloned().collect()
    } else {
        vec![ppp_gw()]
    };
    let d1 = ppp_lista.first().cloned().unwrap_or(ppp_dns);
    let d2 = ppp_lista.get(1).cloned().unwrap_or_default();
    if pr.dns1 != d1 || pr.dns2 != d2 {
        pr.dns1 = d1.clone();
        pr.dns2 = d2.clone();
        let _ = super::ppp_radius::save_config_public(&pr);
        let _ = super::ppp_radius::apply_config(Json(serde_json::json!({"restart": false}))).await;
        pasos.push(format!("PPPoE: ms-dns -> {}{}", d1, if d2.is_empty() { String::new() } else { format!(" {}", d2) }));
    }
    Ok(pasos)
}

/// Aplicacion transaccional completa: zonas + unbound.conf + recarga + autotest + DNS entregado.
pub async fn aplicar(cfg: &AdFiltroCfg) -> Result<Vec<String>, String> {
    let mut pasos: Vec<String> = Vec::new();

    let (zonas_txt, n_zonas) = render_zonas(cfg);
    escribir_0600(ZONES_CONF, &zonas_txt)?;
    let nuevo_unbound = build_unbound_conf(cfg)?;
    let tmp_unbound = format!("{}.tmp-{}", UNBOUND_CONF, std::process::id());
    fs::write(&tmp_unbound, &nuevo_unbound).map_err(|e| e.to_string())?;
    if let Err(e) = run("unbound-checkconf", &[&tmp_unbound]) {
        let _ = fs::remove_file(&tmp_unbound);
        return Err(format!("unbound-checkconf rechazo la config nueva: {}", e));
    }
    pasos.push(format!("unbound-checkconf OK ({} zonas)", n_zonas));
    fs::rename(&tmp_unbound, UNBOUND_CONF).map_err(|e| e.to_string())?;
    // F6: `reload` NO reabre el logfile; con el log de bloqueos activo se reinicia unbound
    // (el fichero debe existir y ser escribible por el usuario unbound).
    if cfg.log_blocked {
        let _ = fs::OpenOptions::new().create(true).append(true).open(LOG_PATH);
        let _ = std::process::Command::new("chown").args(["unbound:unbound", LOG_PATH]).status();
        run("rc-service", &["unbound", "restart"])?;
        pasos.push("unbound reiniciado (log de bloqueos activo)".into());
    } else {
        run("rc-service", &["unbound", "reload"])?;
        pasos.push("unbound recargado".into());
    }
    if !selftest() {
        zlog!("[ADFILTRO] autotest fallo con modo={} (unbound no responde con la config nueva)", cfg.mode);
        return Err(format!("autotest fallo: unbound no responde con modo={}", cfg.mode));
    }
    pasos.push("autotest OK (unbound responde)".into());
    for p in aplicar_dns_entregado(cfg).await? { pasos.push(p); }
    match aplicar_nft(cfg) { Ok(p) => pasos.push(p), Err(e) => zlog!("[ADFILTRO] nft: {}", e) }
    zlog!("[ADFILTRO] aplicado: modo={} zonas={} pasos={}", cfg.mode, n_zonas, pasos.len());
    Ok(pasos)
}

// ───────────────────── nft (modo forzado) ─────────────────────
//
// SOLO br0 (hotspot) y ppp* (PPPoE). Nunca wg0/LAN: si se perdiera el acceso
// remoto no habria forma de entrar (no hay acceso fisico).

const NFT_TABLE: &str = "adfiltro";

fn iface_hs() -> String {
    let i = super::hotspot::get_hs_config().iface;
    if i.is_empty() { "br0".to_string() } else { i }
}

fn nft_script(script: &str) -> Result<String, String> {
    use std::io::Write;
    let mut ch = std::process::Command::new("nft")
        .args(["-f", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn().map_err(|e| e.to_string())?;
    if let Some(mut si) = ch.stdin.take() {
        si.write_all(script.as_bytes()).map_err(|e| e.to_string())?;
    }
    let out = ch.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("nft: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Idempotente: borra la tabla propia y la recrea solo si el modo es "forzado".
pub fn aplicar_nft(cfg: &AdFiltroCfg) -> Result<String, String> {
    let _ = nft_script(&format!("delete table inet {}\n", NFT_TABLE));   // si no existe, error ignorado
    if !(cfg.enabled && cfg.mode == "forzado") {
        return Ok("nft: sin reglas (modo no forzado)".to_string());
    }
    let hs = iface_hs();
    let script = format!(
"add table inet {t}\n\
add chain inet {t} prerouting {{ type nat hook prerouting priority -101 ; }}\n\
add rule inet {t} prerouting iif \"{hs}\" udp dport 53 counter redirect\n\
add rule inet {t} prerouting iif \"{hs}\" tcp dport 53 counter redirect\n\
add rule inet {t} prerouting iifname \"ppp*\" udp dport 53 counter redirect\n\
add rule inet {t} prerouting iifname \"ppp*\" tcp dport 53 counter redirect\n\
add chain inet {t} forward {{ type filter hook forward priority 0 ; }}\n\
add rule inet {t} forward iif \"{hs}\" tcp dport 853 reject\n\
add rule inet {t} forward iif \"{hs}\" udp dport 853 reject\n\
add rule inet {t} forward iifname \"ppp*\" tcp dport 853 reject\n\
add rule inet {t} forward iifname \"ppp*\" udp dport 853 reject\n",
        t = NFT_TABLE, hs = hs);
    nft_script(&script)?;
    Ok(format!("nft: 53->gateway y 853 bloqueado en {} y ppp*", hs))
}

/// Hook de arranque: si el estado guardado es "forzado", vuelve a poner las reglas
/// (nft no persiste entre reinicios). No toca nada mas.
pub fn nft_boot() {
    let cfg = load_cfg();
    match aplicar_nft(&cfg) {
        Ok(p) => zlog!("[ADFILTRO] arranque: {}", p),
        Err(e) => zlog!("[ADFILTRO] arranque nft: {}", e),
    }
}

// ───────── F6: colector nativo de dominios bloqueados (metricas del log de unbound) ─────────
//
// unbound con `log-local-actions: yes` + `logfile: /var/log/adfiltro.log` escribe una linea
// por accion de zona local, con este formato:
//   [1790712150] unbound[7681:0] info: doubleclick.net. redirect 192.168.10.1@42200 doubleclick.net. A IN
// El colector lee el fichero de forma incremental (offset), agrega por dominio y por segmento
// (hotspot / PPPoE / otros) y trunca el fichero al superar `max_log_mb`.

#[derive(Clone, serde::Serialize)]
pub struct Bloqueo {
    pub dominio: String,
    pub hits: u64,
    pub ultimo: String,
    pub cliente: String,
}

struct Colector {
    offset: u64,
    total: u64,
    hotspot: u64,
    pppoe: u64,
    otros: u64,
    truncados: u64,
    desde: u64,
    por_dominio: std::collections::HashMap<String, (u64, u64, String)>, // hits, epoch, cliente
}

static COLECTOR: std::sync::OnceLock<std::sync::Mutex<Colector>> = std::sync::OnceLock::new();

fn colector() -> &'static std::sync::Mutex<Colector> {
    COLECTOR.get_or_init(|| std::sync::Mutex::new(Colector {
        offset: 0, total: 0, hotspot: 0, pppoe: 0, otros: 0, truncados: 0,
        desde: 0, por_dominio: std::collections::HashMap::new(),
    }))
}

/// Lanza el colector (task nativo; sin cron ni scripts externos).
pub fn spawn_colector() {
    tokio::task::spawn_blocking(|| loop {
        recolectar_una_vez();
        std::thread::sleep(std::time::Duration::from_secs(5));
    });
}

fn recolectar_una_vez() {
    let cfg = load_cfg();
    if !cfg.log_blocked { return; }
    let txt = match fs::read_to_string(LOG_PATH) { Ok(t) => t, Err(_) => return };
    let size = txt.len() as u64;
    if size > cfg.max_log_mb.max(1) * 1024 * 1024 {
        let _ = fs::File::create(LOG_PATH);
        let _ = std::process::Command::new("chown").args(["unbound:unbound", LOG_PATH]).status();
        if let Ok(mut c) = colector().lock() { c.truncados += 1; c.offset = 0; }
        zlog!("[ADFILTRO] log de bloqueos truncado por tamano (> {} MB)", cfg.max_log_mb);
        return;
    }
    let mut c = match colector().lock() { Ok(g) => g, Err(e) => e.into_inner() };
    if size < c.offset { c.offset = 0; }                    // fichero rotado fuera
    if size == c.offset { return; }
    let bytes = txt.as_bytes();
    let trozo = String::from_utf8_lossy(&bytes[c.offset as usize..]).to_string();
    let mut nuevos: u64 = 0;
    for linea in trozo.lines() {
        if !linea.contains(" redirect ") { continue; }
        let t: Vec<&str> = linea.split_whitespace().collect();
        if t.len() < 8 || t[4] != "redirect" { continue; }
        let dom = t[3].trim_end_matches('.').to_ascii_lowercase();
        let cli = t[5].split('@').next().unwrap_or("").to_string();
        let epoch: u64 = t[0].trim_start_matches('[').split(']').next()
            .and_then(|s| s.parse().ok()).unwrap_or(0);
        if c.desde == 0 { c.desde = epoch; }
        c.total += 1;
        if cli.starts_with("192.168.10.") { c.hotspot += 1; }
        else if cli.starts_with("192.168.20.") { c.pppoe += 1; }
        else { c.otros += 1; }
        let e = c.por_dominio.entry(dom).or_insert((0, epoch, cli.clone()));
        e.0 += 1;
        if epoch >= e.1 { e.1 = epoch; e.2 = cli; }
        nuevos += linea.len() as u64 + 1;
    }
    // avanzar SOLO hasta la ultima linea completa (la ultima puede estar a medias)
    if nuevos > 0 { c.offset += nuevos; }
}

/// GET /api/adfiltro/blocked — top-25 de dominios bloqueados + totales por segmento.
pub async fn blocked() -> Json<serde_json::Value> {
    let cfg = load_cfg();
    recolectar_una_vez();
    let (total, hotspot, top, pppoe, otros, distintos, truncados, desde) = {
        let c = match colector().lock() { Ok(g) => g, Err(e) => e.into_inner() };
        let mut top: Vec<Bloqueo> = c.por_dominio.iter().map(|(d, (h, e, cli))| Bloqueo {
            dominio: d.clone(), hits: *h, ultimo: e.to_string(), cliente: cli.clone(),
        }).collect();
        top.sort_by(|a, b| b.hits.cmp(&a.hits));
        top.truncate(25);
        (c.total, c.hotspot, top, c.pppoe, c.otros, c.por_dominio.len() as u64, c.truncados, c.desde)
    };
    Json(serde_json::json!({
        "log_activo": cfg.log_blocked,
        "total_bloqueos": total,
        "hotspot": hotspot,
        "pppoe": pppoe,
        "otros": otros,
        "dominios_distintos": distintos,
        "truncados": truncados,
        "desde_epoch": desde,
        "log_bytes": fs::metadata(LOG_PATH).map(|m| m.len()).unwrap_or(0),
        "log_max_mb": cfg.max_log_mb,
        "top": top,
    }))
}

// ───────────────────────── endpoints ─────────────────────────

fn contar_zonas_fichero() -> u64 {
    fs::read_to_string(ZONES_CONF).map(|t| t.lines().filter(|l| l.trim_start().starts_with("local-zone:")).count() as u64).unwrap_or(0)
}

fn unbound_rss_kb() -> u64 {
    let out = std::process::Command::new("sh").args(["-c", "grep VmRSS /proc/$(ps w | grep '[u]nbound' | awk '{print $1}' | head -1)/status 2>/dev/null | awk '{print $2}'"]).output();
    out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok()).unwrap_or(0)
}

fn dns_dnsmasq_actual() -> String {
    let iface = { let i = super::hotspot::get_hs_config().iface; if i.is_empty() { "br0".to_string() } else { i } };
    let pref = format!("dhcp-option={},option:dns-server,", iface);
    fs::read_to_string(DNSMASQ_CONF).ok()
        .and_then(|t| t.lines().find(|l| l.starts_with(&pref)).map(|l| l[pref.len()..].trim().to_string()))
        .unwrap_or_default()
}

fn dns_ppp_actual() -> String {
    fs::read_to_string(PPP_OPTS).ok()
        .map(|t| t.lines().filter(|l| l.trim_start().starts_with("ms-dns")).map(|l| l.trim().to_string()).collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

pub async fn status() -> Json<serde_json::Value> {
    let cfg = load_cfg();
    let (hs_dns, _ppp) = dns_entregado(&cfg);
    Json(serde_json::json!({
        "enabled": cfg.enabled,
        "mode": cfg.mode,
        "estados": ["off", "opcional", "forzado"],
        "zonas_cargadas": contar_zonas_fichero(),
        "zonas_por_config": (if cfg.mode == "off" || !cfg.enabled { 0 } else { recolectar_zonas(&cfg).len() }),
        "unbound_rss_kb": unbound_rss_kb(),
        "unbound_selftest": selftest(),
        "listas": cfg.lists,
        "ultima_actualizacion": cfg.last_update,
        "dns_entregado": {
            "modo": if cfg.mode == "off" { "publicos" } else { "gateway (AdFiltro)" },
            "hotspot": dns_dnsmasq_actual(),
            "pppoe": dns_ppp_actual(),
            "config_hotspot": hs_dns,
            "config_pppoe": ppp_gw(),
            "publicos_config": cfg.dns_off,
        },
        "alcance": {
            "hotspot_subnet": cfg.hotspot_subnet,
            "pppoe_subnet": cfg.pppoe_subnet,
            "wireguard": "EXCLUIDO (10.7.0.0/24 nunca se filtra)",
            "lan": "EXCLUIDA",
        },
        "log_blocked": cfg.log_blocked,
        "auto_update": cfg.auto_update,
        "update_interval_h": cfg.update_interval_h,
        "last_update_epoch": cfg.last_update_epoch,
        "proxima_actualizacion_epoch": if cfg.auto_update && cfg.last_update_epoch > 0 {
            cfg.last_update_epoch + cfg.update_interval_h.max(1) * 3600
        } else { 0 },
        "whitelist": cfg.whitelist,
        "blacklist": cfg.blacklist,
    }))
}

pub async fn get_config() -> Json<serde_json::Value> {
    serde_json::to_value(load_cfg()).map(Json).unwrap_or_else(|_| Json(serde_json::json!({})))
}

/// POST /api/adfiltro/mode {mode, log_blocked?, dns_off?, auto_update?, update_interval_h?}
pub async fn post_mode(Json(body): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut cfg = load_cfg();
    if let Some(m) = body.get("mode").and_then(|v| v.as_str()) {
        if !["off", "opcional", "forzado"].contains(&m) {
            return Err((StatusCode::BAD_REQUEST, format!("modo invalido: {} (off|opcional|forzado)", m)));
        }
        cfg.mode = m.to_string();
    }
    if let Some(b) = body.get("log_blocked").and_then(|v| v.as_bool()) { cfg.log_blocked = b; }
    if let Some(b) = body.get("enabled").and_then(|v| v.as_bool()) { cfg.enabled = b; }
    if let Some(b) = body.get("auto_update").and_then(|v| v.as_bool()) {
        cfg.auto_update = b;
        // F7: al activar por primera vez se fija el punto de partida para que la primera
        // auto-actualizacion ocurra al cumplir el intervalo (no de inmediato).
        if b && cfg.last_update_epoch == 0 { cfg.last_update_epoch = now_epoch(); }
    }
    if let Some(n) = body.get("update_interval_h").and_then(|v| v.as_u64()) { cfg.update_interval_h = n.max(1); }
    if let Some(arr) = body.get("dns_off").and_then(|v| v.as_array()) {
        let l: Vec<String> = arr.iter().filter_map(|v| v.as_str()).map(|s| s.trim().to_string())
            .filter(|s| s.parse::<std::net::Ipv4Addr>().is_ok()).collect();
        if l.is_empty() { return Err((StatusCode::BAD_REQUEST, "dns_off sin IPs validas".into())); }
        cfg.dns_off = l;
    }
    let pasos = aplicar_config(cfg).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::json!({"ok": true, "pasos": pasos})))
}

/// Se reutiliza para whitelist/blacklist.
pub async fn post_domains(Json(body): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let lista = body.get("list").and_then(|v| v.as_str()).unwrap_or("whitelist").to_string();
    let accion = body.get("action").and_then(|v| v.as_str()).unwrap_or("add").to_string();
    let dom = body.get("domain").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase()
        .trim_start_matches("*.").to_string();
    if dom.is_empty() || !dom.contains('.') || !dom.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') {
        return Err((StatusCode::BAD_REQUEST, format!("dominio invalido: {}", dom)));
    }
    let mut cfg = load_cfg();
    let vec = if lista == "blacklist" { &mut cfg.blacklist } else { &mut cfg.whitelist };
    if accion == "remove" { vec.retain(|d| d != &dom); } else if !vec.contains(&dom) { vec.push(dom.clone()); }
    let pasos = aplicar_config(cfg).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::json!({"ok": true, "list": lista, "domain": dom, "action": accion, "pasos": pasos})))
}

/// POST /api/adfiltro/update {name?} — descarga (curl) + regenera + aplica.
pub async fn post_update(Json(body): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let solo = body.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
    let (resultados, pasos) = actualizar_listas(solo).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::json!({"ok": true, "listas": resultados, "pasos": pasos})))
}

/// Descarga (curl) las listas activas (o solo `solo`), regenera el .conf y aplica
/// de forma transaccional. Usado por el endpoint y por la auto-actualizacion (F7).
pub async fn actualizar_listas(solo: Option<String>) -> Result<(Vec<serde_json::Value>, Vec<String>), String> {
    let mut cfg = load_cfg();
    fs::create_dir_all(DATA_DIR).map_err(|e| e.to_string())?;
    let mut resultados = Vec::new();
    for l in cfg.lists.iter_mut() {
        let objetivo = solo.is_none() || solo.as_deref() == Some(l.name.as_str());
        let habilitada = l.enabled || solo.as_deref() == Some(l.name.as_str());
        if !objetivo || !habilitada || l.url.is_empty() { continue; }
        let tmp = format!("{}/{}.tmp", DATA_DIR, l.name);
        let r = run("curl", &["-fsSL", "--max-time", "120", "-o", &tmp, &l.url]);
        match r {
            Ok(_) => {
                let txt = fs::read_to_string(&tmp).unwrap_or_default();
                let n = parsear_lista(&txt).len() as u64;
                if n == 0 {
                    let _ = fs::remove_file(&tmp);
                    resultados.push(serde_json::json!({"name": l.name, "ok": false, "error": "0 dominios parseados"}));
                    continue;
                }
                let _ = fs::rename(&tmp, list_path(&l.name));
                l.rules = n;
                l.last_update = now_str();
                resultados.push(serde_json::json!({"name": l.name, "ok": true, "rules": n}));
            }
            Err(e) => { let _ = fs::remove_file(&tmp); resultados.push(serde_json::json!({"name": l.name, "ok": false, "error": e})); }
        }
    }
    if !resultados.is_empty() {
        cfg.last_update = now_str();
        cfg.last_update_epoch = now_epoch();
    }
    let pasos = aplicar_config(cfg).await?;
    zlog!("[ADFILTRO] update listas: {} listas, {} pasos", resultados.len(), pasos.len());
    Ok((resultados, pasos))
}

// ───── F7: auto-actualizacion nativa de listas (intervalo configurable, 168 h por defecto) ─────

fn toca_actualizar(cfg: &AdFiltroCfg) -> bool {
    if !cfg.auto_update { return false; }
    if cfg.last_update_epoch == 0 { return false; }        // primera vez: se fija al activar
    now_epoch().saturating_sub(cfg.last_update_epoch) >= cfg.update_interval_h.max(1) * 3600
}

/// Task nativo: revisa cada 30 min si toca actualizar (sin cron, sin scripts externos).
pub fn spawn_auto_update() {
    tokio::spawn(async {
        loop {
            let cfg = load_cfg();
            if toca_actualizar(&cfg) {
                let horas = (now_epoch() - cfg.last_update_epoch) / 3600;
                zlog!("[ADFILTRO] auto-update: toca actualizar ({} h desde la ultima, intervalo {} h)",
                      horas, cfg.update_interval_h);
                match actualizar_listas(None).await {
                    Ok((r, _)) => zlog!("[ADFILTRO] auto-update OK: {:?}", r),
                    Err(e) => zlog!("[ADFILTRO] auto-update FALLO: {} (se reintenta en 30 min)", e),
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(1800)).await;
        }
    });
}

/// POST /api/adfiltro/restore — repone la copia de rollback (unbound.conf + zonas + DNS).
/// POST /api/adfiltro/lists {name, url?, enabled?} — alta, edicion o toggle de una lista.
pub async fn post_lists(Json(body): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let nombre = body.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if nombre.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "nombre de lista requerido".into()));
    }
    let url = body.get("url").and_then(|v| v.as_str()).map(|s| s.trim().to_string());
    let enabled = body.get("enabled").and_then(|v| v.as_bool());
    let mut cfg = load_cfg();
    match cfg.lists.iter_mut().find(|l| l.name == nombre) {
        Some(l) => {
            if let Some(u) = url { if !u.is_empty() { l.url = u; } }
            if let Some(e) = enabled { l.enabled = e; }
        }
        None => {
            let u = url.unwrap_or_default();
            if u.is_empty() {
                return Err((StatusCode::BAD_REQUEST, "URL requerida para una lista nueva".into()));
            }
            cfg.lists.push(AdList { name: nombre.clone(), url: u, rules: 0,
                                    enabled: enabled.unwrap_or(true), last_update: String::new() });
        }
    }
    let pasos = aplicar_config(cfg).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::json!({"ok": true, "lista": nombre, "pasos": pasos})))
}


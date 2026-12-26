// 2026-09-29: la subpagina IP → DNS (y sus rutas /api/dns list/add) se ELIMINO: su
// funcion la cubre **AdFiltro** (src/handlers/adfiltro.rs, UI en IP → AdFiltro).
// Este modulo conserva solo la sincronizacion de la interfaz de dnsmasq.

const DNSMASQ_CONF: &str = "/etc/dnsmasq.conf";

/// Sincroniza la interfaz de dnsmasq con la del hotspot — port nativo del
/// script Risp-sync-dnsmasq.sh (ELIMINADO 2026-08-24).
/// Lee la iface de hotspot-server.json (get_hs_config) y reescribe SOLO las
/// lineas interface= / interface:X (dhcp-range, dhcp-option) de
/// /etc/dnsmasq.conf; si hubo cambio, reinicia dnsmasq. Idempotente.
/// Llamado: (1) al boot por main.rs, (2) por post_server cuando cambia iface.
pub fn sync_dnsmasq_iface() -> Result<(), String> {
    let iface = super::hotspot::get_hs_config().iface;
    let iface = if iface.is_empty() { "br0".to_string() } else { iface };
    if iface.is_empty() || !iface.chars().all(|c| c.is_alphanumeric() || c == '.' || c == '_' || c == '-') {
        return Err(format!("iface invalida: {}", iface));
    }
    let conf = std::fs::read_to_string(DNSMASQ_CONF).map_err(|e| e.to_string())?;
    let new_conf: Vec<String> = conf.lines().map(|l| {
        if l.starts_with("interface=") {
            format!("interface={}", iface)
        } else if let Some(rest) = l.strip_prefix("dhcp-range=interface:") {
            let after = rest.splitn(2, ',').nth(1).unwrap_or("");
            format!("dhcp-range=interface:{},{}", iface, after)
        } else if let Some(rest) = l.strip_prefix("dhcp-option=interface:") {
            let after = rest.splitn(2, ',').nth(1).unwrap_or("");
            format!("dhcp-option=interface:{},{}", iface, after)
        } else {
            l.to_string()
        }
    }).collect();
    let new_text = new_conf.join("\n") + "\n";
    if new_text != conf {
        crate::zlog!("[DNSMASQ] interfaz -> {}, reiniciando", iface);
        let tmp = format!("{}.Risp-tmp", DNSMASQ_CONF);
        std::fs::write(&tmp, &new_text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, DNSMASQ_CONF).map_err(|e| e.to_string())?;
        let st = std::process::Command::new("rc-service")
            .args(["dnsmasq", "restart"])
            .status()
            .map_err(|e| e.to_string())?;
        if !st.success() {
            return Err("rc-service dnsmasq restart fallo".into());
        }
    }
    Ok(())
}



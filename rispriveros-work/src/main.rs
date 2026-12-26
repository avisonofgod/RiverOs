use axum::extract::ConnectInfo;
use std::net::SocketAddr;
use std::path::PathBuf;
use axum::{
    response::{Html, IntoResponse, Response},
    routing::{get, delete, post},
    http::StatusCode,
    Router,
};
use tower_http::services::ServeDir;
use tower::util::ServiceExt;
use axum::Json;

mod handlers;
mod routeros_parser;

// PORT RiverOS: el directorio de static/ y templates/ ya NO puede ser la ruta
// de compilacion (env!("CARGO_MANIFEST_DIR") no existe en el router).
// Orden: $RISP_DIR -> /usr/share/risp (RiverOS) -> dir de compilacion (host).
const BUILD_DIR: &str = env!("CARGO_MANIFEST_DIR");

fn proj_dir() -> String {
    if let Ok(d) = std::env::var("RISP_DIR") {
        if !d.is_empty() { return d; }
    }
    if std::path::Path::new("/usr/share/risp/static").exists() {
        return "/usr/share/risp".to_string();
    }
    BUILD_DIR.to_string()
}

fn render_page(content: &str) -> String {
    let base = std::fs::read_to_string(
        format!("{}/templates/base.html", proj_dir()),
    )
    .unwrap_or_else(|_| "<html><body>base.html not found</body></html>".into());
    base.replace("__CONTENT_PLACEHOLDER__", content)
}

// NOTA Paso 1 (2026-09-11): check_wan_ping() vivia aqui y su gemela async en
// mwan.rs (detect_status) — dos implementaciones del mismo ping al gateway con
// timeouts distintos. Ahora hay UNA sola sonda: handlers::mwan::wan_health()
// (gateway de la WAN + target extra opcional), usada por el watchdog, por la
// UI y por el seeding de arranque.

/// Deteccion de clientes hotspot desconectados por ARP (cada 30s).
/// FIX-1 2026-08-03: ejecutado en spawn_blocking para NO bloquear los
/// workers del runtime (misma logica, mismo orden, solo cambia el hilo).
/// FIX-7 2026-08-04: antes solo borraba el elemento nft cuando el neigh
/// era FAILED/INCOMPLETE — la sesion quedaba en el store hasta que el
/// interim la expulsara por idle (hasta 1h). Ahora recoge las IPs y llama
/// session_disconnect_internal (store + nft + tc + accounting Stop cause 2
/// Lost-Carrier) — expulso rapido cuando el cliente se va del WiFi.
/// NOTA (BUG-3): el set hotspot_auth es concatenado (ipv4_addr.ether_addr)
/// y elem.as_str() devuelve None -> el loop NO limpia clientes. Pendiente
/// corregir parseo a {"val":{"concat":[...]}} en iteracion siguiente.
// FIX (2026-08-04): de-bounce ARP — una sola observacion FAILED/INCOMPLETE
// (roaming, PSM de moviles, blip de radio) NO debe expulsar; exigir 2 ciclos
// consecutivos (60s) antes de session_disconnect_internal.
static ARP_FAIL_COUNT: std::sync::Mutex<Option<std::collections::HashMap<String, u32>>> = std::sync::Mutex::new(None);

async fn hotspot_arp_cleanup() {
    // Recoger IPs cuyo ARP dice FAILED/INCOMPLETE (la MAC no responde)
    let raw_failed: Vec<(String, String)> = tokio::task::spawn_blocking(|| {
        let mut found = Vec::new();
        let hs_out = std::process::Command::new("nft")
            .args(["-j", "list", "set", "inet", "hotspot", "hotspot_auth"])
            .output().ok();
        if let Some(o) = hs_out {
            if let Ok(data) = serde_json::from_slice::<serde_json::Value>(&o.stdout) {
                if let Some(arr) = data.get("nftables").and_then(|a| a.as_array()) {
                    if let Some(meta) = arr.get(1) {
                        if let Some(set_obj) = meta.get("set") {
                            if let Some(elems) = set_obj.get("elem").and_then(|e| e.as_array()) {
                                for elem in elems {
                                    // FIX-6 (BUG-3): el set hotspot_auth es CONCATENADO
                                    // (ipv4_addr.ether_addr). Formato JSON:
                                    //   {"elem": {"val": {"concat": ["IP","MAC"]}, "expires": N}}
                                    //   o {"elem": ["IP","MAC"]}
                                    // ANTES: elem.as_str() devolvia None -> loop INERTE.
                                    let pair: Option<(String, String)> = elem.as_object()
                                        .and_then(|obj| obj.get("elem"))
                                        .and_then(|inner| {
                                            if let Some(arr) = inner.as_array() {
                                                Some((arr[0].as_str().unwrap_or("").to_string(), arr[1].as_str().unwrap_or("").to_string()))
                                            } else if let Some(o2) = inner.as_object() {
                                                o2.get("val")
                                                    .and_then(|v| v.get("concat"))
                                                    .and_then(|c| c.as_array())
                                                    .map(|arr| (arr[0].as_str().unwrap_or("").to_string(), arr[1].as_str().unwrap_or("").to_string()))
                                            } else {
                                                None
                                            }
                                        });
                                    if let Some((ip, mac)) = pair {
                                        if ip.is_empty() || mac.is_empty() { continue; }
                                        let arp = std::process::Command::new("ip")
                                            .args(["neigh", "show", &ip])
                                            .output().ok();
                                        if let Some(a) = arp {
                                            let txt = String::from_utf8_lossy(&a.stdout);
                                            // FIX-6: SOLO FAILED/INCOMPLETE (ARP dice que la MAC
                                            // no responde). El neigh VACIO NO se borra (puede ser
                                            // transicion; el interim task lo expulsa por idle).
                                            // Se elimino el ping -W2 (2s x cliente bloqueando).
                                            if txt.contains("FAILED") || txt.contains("INCOMPLETE") {
                                                found.push((ip, mac));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        found
    }).await.unwrap_or_default();

    // FIX-7: limpiar la sesion COMPLETA (store + nft + tc + Stop cause 2)
    // FIX (2026-08-04): de-bounce — exigir 2 observaciones consecutivas.
    let mut to_disconnect: Vec<(String, String)> = Vec::new();
    {
        let mut counts = ARP_FAIL_COUNT.lock().unwrap_or_else(|e| e.into_inner());
        let map = counts.get_or_insert_with(std::collections::HashMap::new);
        for (ip, mac) in &raw_failed {
            let c = map.entry(ip.clone()).or_insert(0);
            *c += 1;
            if *c >= 2 {
                to_disconnect.push((ip.clone(), mac.clone()));
                map.remove(ip);
            }
        }
        // Resetear IPs que ya no estan fallando este ciclo
        map.retain(|ip, _| raw_failed.iter().any(|(i, _)| i == ip));
    }
    if !to_disconnect.is_empty() {
        let cfg = handlers::hotspot::get_hs_config_pub();
        for (ip, mac) in &to_disconnect {
            eprintln!("  [HOTSPOT] Cliente {} ({}) desconectado (ARP FAILED/INCOMPLETE), limpiando sesion", ip, mac);
            handlers::hotspot::session_disconnect_internal(
                ip, &cfg.radius, &cfg.radius_secret, &cfg.iface, 2,
            ).await; // 2 = Lost-Carrier
        }
    }
}

/// Intenta auto-reconexion via MAC cookie (server-side). Retorna Some(response)
/// si la cookie es valida y hay que redirigir a /hotspot/portal (re-auth completo).
/// Compartida por handle_root y handle_hotspot_fallback (dedup 2026-08-04).
async fn auto_reconnect_from_cookie(headers: &axum::http::HeaderMap, client_ip: &str, tag: &str) -> Option<Response> {
    if let Some(cookie_str) = headers.get("cookie").and_then(|v| v.to_str().ok()) {
        for part in cookie_str.split(';') {
            let part = part.trim();
            if part.starts_with("hs_session=") {
                if let Ok(decoded) = base64::Engine::decode(
                    &base64::engine::general_purpose::STANDARD,
                    &part[11..])
                {
                    if let Ok(token) = String::from_utf8(decoded) {
                        // FIX H25 (2026-09-26): parseo correcto — la cookie es
                        // base64("user:mac") con MAC en notacion xx:xx:xx:xx:xx:xx, asi que
                        // split(':')/rsplit_once daban una MAC erronea ("de" o "7b") y el
                        // cliente NUNCA auto-reconectaba. split_cookie_token parte por los
                        // ultimos 6 campos.
                        if let Some((u_owned, m_owned)) = handlers::hotspot::split_cookie_token(&token) {
                            let username = u_owned.as_str();
                            let saved_mac = m_owned.as_str();
                            // Verificar que la MAC existe en ARP
                            // FIX-4 (BUG-12): ip neigh show en spawn_blocking — no bloquear workers.
    // FIX (2026-08-04): filtrar por dev cfg.iface — ANTES buscaba la MAC en
    // TODA la tabla ARP (eth0/eth1 WAN, bridges) y una MAC visible en otra
    // iface disparaba un redirect espurio al portal.
                            let hs_cfg_arp = handlers::hotspot::get_hs_config_pub();
                            let arp_iface = if hs_cfg_arp.iface.is_empty() { "br0".to_string() } else { hs_cfg_arp.iface.clone() };
                            let arp_text = tokio::task::spawn_blocking(move || {
                                std::process::Command::new("ip")
                                    .args(["neigh", "show", "dev", &arp_iface])
                                    .output()
                                    .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                                    .unwrap_or_default()
                            }).await.unwrap_or_default();
                            if !arp_text.is_empty() {
                                for line in arp_text.lines() {
                                    let line_parts: Vec<&str> = line.split_whitespace().collect();
                                    if line_parts.len() >= 5 {
                                        let mut mac = "";
                                        for i in 0..line_parts.len() {
                                            if line_parts[i] == "lladdr" && i + 1 < line_parts.len() { mac = line_parts[i + 1]; }
                                        }
                                        // FIX (2026-08-04): case-insensitive (igual que cookie_entry_exists)
                                        if mac.to_lowercase() == saved_mac.to_lowercase() {
                                            // MAC coincide! Verificar que la cookie existe server-side
                                            if handlers::hotspot::cookie_entry_exists(username, saved_mac) {
                                                // Cookie valida -> redirect a portal_root para sesion completa + interim task
                                                zlog!("[HOTSPOT-COOKIE] cookie ok user={} mac={} ip={} via={} (redirect a portal)",
                                                    username, mac, client_ip, tag);
                                                return Some((StatusCode::FOUND, [("location", "/hotspot/portal")], ()).into_response());
                                            } else {
                                                // Cookie eliminada del server (por admin o expirada) -> no auto-reconectar
                                                zlog!("[HOTSPOT-COOKIE] cookie fallo user={} mac={} ip={} motivo=no-existe-server-side via={} (pide login)",
                                                    username, saved_mac, client_ip, tag);
                                            }
                                        } else {
                                            // MAC del ARP no coincide con la de la cookie -> pide login
                                            zlog!("[HOTSPOT-COOKIE] cookie fallo user={} mac={} ip={} motivo=mac-no-coincide arp={} via={} (pide login)",
                                                username, saved_mac, client_ip, mac, tag);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                break;
            }
        }
    }
    None
}

/// FIX (2026-08-04): sesion activa SOLO si la MAC del peer coincide con la
/// de la sesion — una IP reasignada por DHCP a OTRO dispositivo no debe
/// heredar la sesion (antes handle_root/fallback miraban solo la IP y el
/// dispositivo B veia "autenticado" sin poder navegar ni loguearse).
async fn has_active_session_for_peer(client_ip: &str) -> bool {
    let (has_session, session_mac) = {
        let store = handlers::hotspot::session_store().lock().unwrap_or_else(|e| e.into_inner());
        match store.as_ref().and_then(|s| s.get(client_ip)) {
            None => (false, String::new()),
            Some(s) => (true, s.client_mac.clone()),
        }
    };
    if !has_session { return false; }
    if session_mac.is_empty() { return true; }
    let mac = handlers::hotspot::get_mac_from_arp(client_ip).await;
    !mac.is_empty() && mac.to_lowercase() == session_mac.to_lowercase()
}

/// Root / — Hotspot portal (login o redirect a status segun autenticacion)
async fn handle_root(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: axum::http::HeaderMap,
) -> Response {
    let client_ip = addr.ip().to_string();

    // Verificar sesión activa en session_store (misma fuente que portal_root).
    // ANTES usaba `nft get element { IP }` pero el set es ipv4_addr.ether_addr
    // (concatenado) → con IP sola daba "invalid data type" → authed siempre false
    // → loop infinito: handle_root → portal → alogin → handle_root ...
    // FIX (2026-08-04): ademas verificar la MAC del peer (escenario IP
    // reasignada a otro dispositivo — no hereda la sesion).
    let authed = has_active_session_for_peer(&client_ip).await;

    if authed {
        return handlers::hotspot::portal_status_inline(client_ip).into_response();
    }

    // Intentar auto-reconexion via MAC cookie (dedup: auto_reconnect_from_cookie)
    if let Some(resp) = auto_reconnect_from_cookie(&headers, &client_ip, "ROOT").await {
        return resp;
    }

    // No autenticado ni cookie valida -> redirect a portal (para que cookie se envie)
    (StatusCode::FOUND, [("location", "/hotspot/portal")], ()).into_response()
}

/// SPA admin en /Risp
async fn handle_risp() -> Html<String> {
    Html(render_page(""))
}

/// SPA admin catch-all para /Risp/* (solo puerto admin)
async fn handle_risp_spa() -> Response {
    Html(render_page("")).into_response()
}

/// Fallback para puerto hotspot — sirve login para cualquier ruta desconocida
/// (captura /generate_204, /hotspot-detect.html, etc.)
async fn handle_hotspot_fallback(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: axum::http::HeaderMap,
) -> Response {
    let ip = addr.ip().to_string();
    // FIX-4 (BUG-13): el set hotspot_auth es concatenado (ipv4_addr.ether_addr)
    // y `nft get element {IP}` con IP sola da "invalid data type" -> SIEMPRE
    // fallaba (authed=false). Usar session_store (misma fuente que handle_root).
    // FIX (2026-08-04): ademas verificar la MAC del peer (misma regla que
    // handle_root y portal_root — IP reasignada no hereda la sesion).
    let authed = has_active_session_for_peer(&ip).await;

    if authed {
        return handlers::hotspot::portal_status_inline(ip).into_response();
    }

    // Intentar auto-reconexion via MAC cookie (dedup: auto_reconnect_from_cookie)
    if let Some(resp) = auto_reconnect_from_cookie(&headers, &ip, "FALLBACK").await {
        return resp;
    }

    (StatusCode::FOUND, [("location", "/hotspot/portal")], ()).into_response()
}

async fn handle_mwan_get() -> Json<serde_json::Value> {
    // FIX (2026-08-08): antes devolvia {"status":"ok"} (stub) — el endpoint
    // debe exponer la config real (modo, distribucion, wans) del store.
    let st = handlers::mwan::store().state.lock().unwrap_or_else(|e| e.into_inner());
    Json(serde_json::json!({
        "status": "ok",
        "mode": st.mode,
        "distribution": st.distribution,
        "wans": st.wans,
    }))
}

fn build_admin_app(static_dir: PathBuf) -> Router {
    Router::new()
        // API — comandos reales del sistema
        .route("/api/interfaces", get(handlers::interfaces::list_interfaces))
        .route("/api/vlans", get(handlers::vlans::list).post(handlers::vlans::create))
        .route("/api/vlans/delete", post(handlers::vlans::delete))
        .route("/api/vlans/title", post(handlers::vlans::set_title))
        .route("/api/bridge/ports", get(handlers::vlans::bridge_vlans))
        .route("/api/bridge/ports/configure", post(handlers::vlans::configure_bridge_port))
        .route("/api/bridge/ports/add", post(handlers::bridges::port_add))
        .route("/api/ip-addresses", get(handlers::ip_addresses::list).post(handlers::ip_addresses::add))
        .route("/api/ip-addresses/:ifname/:addr", delete(handlers::ip_addresses::delete))
        .route("/api/routes", get(handlers::routes::list).post(handlers::routes::add))
        .route("/api/routes/delete", post(handlers::routes::delete))
        .route("/api/arp", get(handlers::arp::list))
        .route("/api/pools", get(handlers::pools::list).post(handlers::pools::create).delete(handlers::pools::delete))
        .route("/api/pools/update", post(handlers::pools::update))
        .route("/api/dhcp-leases", get(handlers::dhcp_leases::list))

        .route("/api/bridges", get(handlers::bridges::list).post(handlers::bridges::create))
        .route("/api/bridges/delete", post(handlers::bridges::delete))
        .route("/api/ppp/secrets", get(handlers::ppp::secrets_list).post(handlers::ppp::secrets_upsert))
        .route("/api/ppp/secrets/disconnect", post(handlers::ppp::secrets_disconnect))
        .route("/api/ppp/secrets/delete", post(handlers::ppp::secrets_delete))
        .route("/api/ppp/secrets/order", post(handlers::ppp::secrets_order))
        .route("/api/ppp/active", get(handlers::ppp::active_list))
        .route("/api/ppp/logs", get(handlers::ppp::logs_list))
        .route("/api/ppp/logs/auth", get(handlers::system::logs_auth))
        // Llamados por /etc/ppp/ip-up e ip-down (QoS RADIUS) — NO eliminar
        .route("/api/ppp/qos/radius", post(handlers::ppp::qos_radius_apply))
        .route("/api/ppp/qos/cleanup", post(handlers::ppp::qos_cleanup))
        .route("/api/ip/remote", get(handlers::ppp::remote_get))
        .route("/api/ip/remote", post(handlers::ppp::remote_set))
        .route("/api/ppp/server/status", get(handlers::ppp::pppoe_status))
        .route("/api/ppp/server/start", post(handlers::ppp::pppoe_start))
        .route("/api/ppp/server/stop", post(handlers::ppp::pppoe_stop))
        .route("/api/ppp/radius", get(handlers::ppp_radius::get_config).post(handlers::ppp_radius::post_config))
        .route("/api/ppp/radius/apply", post(handlers::ppp_radius::apply_config))
        .route("/api/ppp/radius/status", get(handlers::ppp_radius::get_status))
        .route("/api/wireguard/interfaces", get(handlers::wireguard::list).post(handlers::wireguard::create).delete(handlers::wireguard::delete))
        .route("/api/wireguard/peers/:name", get(handlers::wireguard::peers))
        .route("/api/wireguard/peers/add", post(handlers::wireguard::peers_add))
        .route("/api/wireguard/peers/delete", post(handlers::wireguard::peers_delete))
        .route("/api/wireguard/interfaces/enable", post(handlers::wireguard::enable))
        .route("/api/wireguard/interfaces/disable", post(handlers::wireguard::disable))
        .route("/api/wireguard/peers/enable", post(handlers::wireguard::peers_enable))
        .route("/api/wireguard/peers/disable", post(handlers::wireguard::peers_disable))
        .route("/api/command", post(handlers::command::run))
        .route("/api/mwan/status", get(handlers::mwan::get_mwan_status))
        .route("/api/mwan/config", get(handle_mwan_get).post(handlers::mwan::post_mwan_config))
        .route("/api/firewall/nat", get(handlers::firewall::list_nat_rules).post(handlers::firewall::create_nat_rule))
        .route("/api/firewall/filter", get(handlers::firewall::list_filter_rules))
        .route("/api/firewall/filter/delete", post(handlers::firewall::delete_filter_rule))
        .route("/api/firewall/rule", post(handlers::firewall::create_nft_rule))
        .route("/api/firewall/rule/move-to", post(handlers::firewall::move_nft_rule_to))
        .route("/api/firewall/mangle", get(handlers::firewall::list_mangle_rules))
        .route("/api/firewall/sets", get(handlers::firewall::list_nft_sets))
        .route("/api/radius/servers", get(handlers::radius::get_servers).post(handlers::radius::post_server).delete(handlers::radius::delete_server))
        .route("/api/hotspot/server", get(handlers::hotspot::get_server).post(handlers::hotspot::post_server))
        .route("/api/hotspot/active", get(handlers::hotspot::active_sessions))
        .route("/api/hotspot/walled-garden", get(handlers::hotspot::walled_garden_list).post(handlers::hotspot::walled_garden_add))

        .route("/api/hotspot/bypass", get(handlers::hotspot::bypass_list).post(handlers::hotspot::bypass_save))

        .route("/api/hotspot/ip-bindings", get(handlers::hotspot::ip_bindings_list).post(handlers::hotspot::ip_bindings_add))
        .route("/api/hotspot/ip-bindings/delete", post(handlers::hotspot::ip_bindings_delete))
        .route("/api/hotspot/logs", get(handlers::hotspot::hotspot_logs))
        // ─── AdFiltro (IP → AdFiltro): filtrado DNS por unbound views ───
        .route("/api/adfiltro/status", get(handlers::adfiltro::status))
        .route("/api/adfiltro/blocked", get(handlers::adfiltro::blocked))
        .route("/api/adfiltro/config", get(handlers::adfiltro::get_config))
        .route("/api/adfiltro/mode", post(handlers::adfiltro::post_mode))
        .route("/api/adfiltro/lists", post(handlers::adfiltro::post_lists))
        .route("/api/adfiltro/domains", post(handlers::adfiltro::post_domains))
        .route("/api/adfiltro/update", post(handlers::adfiltro::post_update))

        .route("/api/hotspot/cookies", get(handlers::hotspot::cookies_list))
        .route("/api/hotspot/cookies/delete", post(handlers::hotspot::cookies_delete))
        .route("/hotspot/portal/disconnect", post(handlers::hotspot::portal_disconnect_admin))
        .route("/api/system", get(handlers::system::info))
        .route("/api/system/logs", get(handlers::system::logs_list))
        .route("/api/system/scripts", get(handlers::system::scripts_list))
        .route("/api/system/scheduler", get(handlers::system::scheduler_list))
        .route("/api/system/speedtest", post(handlers::system::speedtest_run))
        .route("/api/system/files", get(handlers::system::files_list))
        .route("/api/system/export", get(handlers::system::export_config))
        .route("/api/system/import", post(handlers::system::import_config))
        .route("/api/system/files/hotspot/download", get(handlers::system::hotspot_download))
        .route("/api/system/files/hotspot/upload", post(handlers::system::hotspot_upload))
        // SPA admin
        .route("/Risp", get(handle_risp))
        // Estaticos con revalidacion SIEMPRE (no-cache): el browser no debe
        // congelar paginas/JS tras un deploy (problema recurrente).
        .nest_service("/static", ServeDir::new(&static_dir))
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
            axum::http::header::CACHE_CONTROL,
            axum::http::HeaderValue::from_static("no-cache"),
        ))
        .fallback(handle_risp_spa)
}

fn build_hotspot_app() -> Router {
    Router::new()
        .route("/", get(handle_root))
        .route("/hotspot/portal", get(handlers::hotspot::portal_root))
        .route("/hotspot/portal/login", get(handlers::hotspot::portal_login))
        .route("/hotspot/portal/auth", post(handlers::hotspot::portal_auth))
        .route("/hotspot/portal/status", get(handlers::hotspot::portal_status))
        .route("/hotspot/portal/logout", get(handlers::hotspot::portal_logout))
        .route("/hotspot/portal/disconnect", post(handlers::hotspot::portal_disconnect))
        .route("/hotspot/portal/static/*file", get(handlers::hotspot::portal_static))
        .route("/status", get(handlers::hotspot::portal_status))
        .route("/logout", get(handlers::hotspot::portal_logout))
        .fallback(handle_hotspot_fallback)
}

#[tokio::main]
async fn main() {
    let static_dir = PathBuf::from(proj_dir()).join("static");

    // Inicializar hotspot nftables PRIMERO (crea la tabla inet hotspot —
    // apply_nft_rules del MWAN depende de que exista para el masquerade WAN)
    if let Err(e) = init_hotspot_nft() {
        println!("  ⚠️ hotspot nft: {}", e);
    } else {
        println!("  ✅ hotspot nft: redirect 80 + masquerade eth1");
    }

    // Acceso remoto (/ip/remote): init_hotspot_nft borra y recrea la tabla
    // inet hotspot en cada arranque -> re-aplicar el DNAT guardado.
    handlers::ppp::remote_reapply();

    // Inicializar MWAN store (static, sin State de axum)
    handlers::mwan::init_store();
    // Paso 1 (2026-09-11): medir el estado REAL de cada WAN ANTES de aplicar
    // reglas — una WAN que nace caida no entra al reparto desde el minuto 0
    // (antes el watchdog la adoptaba DOWN sin marcar cambio y el numgen seguia
    // mandandole trafico). Luego se aplican nft+ip rules y se ancla el tunel.
    let state = handlers::mwan::seed_statuses().await;
    if !state.wans.is_empty() {
        // Paso 3: asegurar (y deduplicar) las entradas de rt_tables ANTES de
        // aplicar las ip rules, que referencian la tabla POR NOMBRE.
        for (name, wan) in &state.wans {
            if wan.table > 0 { handlers::mwan::ensure_rt_table(name, wan.table); }
        }
        handlers::mwan::apply_nft_rules(&state).await;
        handlers::mwan::set_tunnel_fwmark(&state);
        println!("  MWAN: {} WANs configuradas, nft+ip rules aplicadas", state.wans.len());
    }

    // Reconstruir sesiones hotspot desde disco (FIX 2026-08-02)
    restore_hotspot_sessions();
    // FIX-8 (BUG-6): UN SOLO task interim global (barre todas las sesiones c/60s)
    handlers::hotspot::spawn_interim_global();
    // Velocidad en TIEMPO REAL (Hotspot > Activos): sampler que SOLO muestrea
    // mientras la UI mira esa pestaña (latido por peticion al API).
    handlers::hotspot::spawn_rt_sampler();
    println!("  🔄 Hotspot tiempo real: sampler condicionado al latido de la UI");
    // FIX 2026-08-04 (caso G4RP): CoA/Disconnect — listener UDP 3799 (modo
    // udp) o polling HTTP al RADIUS (modo poll). Cada uno se auto-desactiva
    // segun coa_enabled/coa_mode de la config.
    handlers::hotspot::spawn_coa_listener();
    handlers::hotspot::spawn_coa_polling();

    // 2026-12-16: retirado el watchdog PPP (ppp_watchdog.rs, D1). La limpieza
    // de interfaces PPP la hace /etc/ppp/ip-down (`ip link delete dev pppN`).

    // Sync periodico de clientes PPP: syslog + kernel -> /ppp/secrets
    // (auto-registro sin depender del ip-up; cada 60s, primero inmediato)
    handlers::ppp::spawn_ppp_sync_task();
    println!("  🔄 PPP sync task: auto-registro cada 60s (syslog+kernel)");

    // Sync dnsmasq con la iface del hotspot (2026-08-24): reemplaza el
    // script Risp-sync-dnsmasq.sh que llamaba Risp-red.start al boot.
    match handlers::dns::sync_dnsmasq_iface() {
        Ok(()) => println!("  ✅ dnsmasq sync: interfaz OK"),
        Err(e) => println!("  ⚠️ dnsmasq sync: {}", e),
    }

    // AdFiltro (2026-09-27): si el estado guardado es "forzado", reponer las reglas
    // nft (53 -> gateway y 853 bloqueado en br0/ppp*). nft no persiste entre reinicios.
    handlers::adfiltro::nft_boot();
    handlers::adfiltro::spawn_colector();   // F6: metricas de dominios bloqueados (log de unbound)
    handlers::adfiltro::spawn_auto_update(); // F7: auto-actualizacion de listas (cada update_interval_h)
    println!("  🛡️ AdFiltro: estado aplicado ({} zonas, nft revisado)", "ver /api/adfiltro/status");

    // Hotspot: detectar clientes desconectados por ARP cada 30s (FIX-7).
    // FIX (2026-08-04): task DEDICADO — antes la llamada estaba DESPUES del
    // loop infinito del watchdog MWAN (codigo muerto, nunca se ejecutaba).
    tokio::spawn(async {
        use tokio::time::{interval, Duration};
        let mut tick = interval(Duration::from_secs(30));
        loop {
            tick.tick().await;
            hotspot_arp_cleanup().await;
        }
    });

    // Watchdog MWAN — sonda + maquina de estados (Paso 1, 2026-09-11).
    // Reemplaza el bloque duplicado prev_carrier/fail_counts: reconcile() sondea
    // TODAS las WANs con la misma funcion que usa la UI (wan_health), aplica la
    // histeresis de mwan.json (fail_n/ok_n), re-aplica nft+ip rules SOLO si el
    // estado cambio, persiste el estado real y re-ancla el fwmark del tunel WG
    // a la WAN activa. El primer ciclo ya no existe: el arranque lo cubre
    // seed_statuses() antes de aplicar las reglas.
    tokio::spawn(async {
        loop {
            tokio::time::sleep(tokio::time::Duration::from_secs(
                handlers::mwan::probe_interval_s())).await;
            handlers::mwan::reconcile().await;
        }
    });

    // Construir ambas apps
    let hotspot_app = build_hotspot_app();
    let admin_app = build_admin_app(static_dir.clone());

    let hs_addr = SocketAddr::from(([0, 0, 0, 0], 80));
    let admin_addr = SocketAddr::from(([0, 0, 0, 0], 8081));

    println!("═══════════════════════════════════════════");
    println!("  Risp — dos puertos separados");
    println!("  🔥 Hotspot (login/status):  http://0.0.0.0:80");
    println!("  🖥️  Admin (SPA + API):      http://0.0.0.0:8081");
    println!("═══════════════════════════════════════════");

    let hs_listener = tokio::net::TcpListener::bind(hs_addr).await.unwrap();
    let admin_listener = tokio::net::TcpListener::bind(admin_addr).await.unwrap();

    // Correr ambos servidores concurrentemente
    // FIX (2026-08-14): axum::serve usa hyper con keep-alive INDEFINIDO —
    // el portal :80 acumuló ~1004 conexiones ESTAB idle (1 FD c/u) y agotó
    // el ulimit soft 1024 → accept() EMFILE silencioso → backlog lleno →
    // admin :8081 y portal inaccesibles. Servimos con http1::Builder
    // keep_alive(false): cada request cierra su conexión → no se acumulan
    // FDs por clientes ociosos (login/status del portal son requests cortos).
    let _ = tokio::join!(
        serve_http(hs_listener, hotspot_app, true),
        serve_http(admin_listener, admin_app, false),
    );
    // Uno de los dos siempre corre — si ambos terminan, error
}

/// Sirve un listener HTTP/1 SIN keep-alive: cada request cierra su conexión
/// (evita acumular FDs por clientes idle; hyper 1.x no expone idle-timeout).
/// Preserva ConnectInfo<SocketAddr> cuando with_connect_info=true — equivale
/// a into_make_service_with_connect_info de axum, que no se puede combinar
/// con un http1::Builder custom vía axum::serve.
async fn serve_http(
    listener: tokio::net::TcpListener,
    app: Router,
    with_connect_info: bool,
) -> Result<(), std::io::Error> {
    loop {
        let (stream, addr) = listener.accept().await?;
        let app = app.clone();
        tokio::task::spawn(async move {
            let svc = hyper::service::service_fn(
                move |mut req: axum::http::Request<hyper::body::Incoming>| {
                    let app = app.clone();
                    async move {
                        if with_connect_info {
                            req.extensions_mut().insert(ConnectInfo(addr));
                        }
                        app.oneshot(req).await
                    }
                },
            );
            if let Err(err) = hyper::server::conn::http1::Builder::new()
                .keep_alive(false)
                .serve_connection(hyper_util::rt::TokioIo::new(stream), svc)
                .await
            {
                eprintln!("[SERVE] error conexion: {err}");
            }
        });
    }
}

fn init_hotspot_nft() -> Result<(), Box<dyn std::error::Error>> {
    use std::process::Command;

    // FIX (2026-08-04): parametrizar con cfg.iface/gw — ANTES todo hardcodeaba
    // eth3/192.168.10.0/24; cambiar la config dejaba el firewall apuntando a
    // la iface vieja (roto o abierto).
    let cfg = handlers::hotspot::get_hs_config_pub();
    let iface = if cfg.iface.is_empty() { "br0".to_string() } else { cfg.iface.clone() };
    let gw = if cfg.gw.is_empty() { "192.168.10.1".to_string() } else { cfg.gw.clone() };
    let gw_prefix = gw.rsplit_once('.').map(|(p, _)| p.to_string()).unwrap_or_else(|| "192.168.10".to_string());
    let hs_net = format!("{}.0/24", gw_prefix);

    // Esperar que nft esté disponible
    for attempt in 1..=5 {
        let check = Command::new("nft").arg("list").arg("tables").output();
        if check.is_ok() { break; }
        if attempt < 5 { std::thread::sleep(std::time::Duration::from_secs(2)); }
    }

    // Flush+crear en lugar de add repetido (evita duplicados post-reboot)
    let _ = Command::new("nft").args(["delete", "table", "inet", "hotspot"]).output();
    let _ = Command::new("nft").args(["add", "table", "inet", "hotspot"]).output();
    // FIX 2026-09-11 (fragilidad fail-silent): verificar que la tabla EXISTE.
    // Antes todas las reglas usaban `let _ =` — si el add fallaba, cada regla
    // siguiente fallaba en silencio y el firewall del hotspot quedaba
    // fail-open (clientes sin portal ni bloqueo) sin rastro en el log.
    let tabla_ok = Command::new("nft")
        .args(["list", "table", "inet", "hotspot"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !tabla_ok {
        return Err("nft: la tabla inet hotspot no existe tras crearla — firewall del hotspot NO aplicado".into());
    }

    // Chain prerouting NAT: redirect HTTP 80 al portal, saltar si autenticado
    let _ = Command::new("nft").args(["add", "chain", "inet", "hotspot", "prerouting",
        "{ type nat hook prerouting priority dstnat; policy accept; }"]).output();

    // Chain postrouting: masquerade salida a WAN
    let _ = Command::new("nft").args(["add", "chain", "inet", "hotspot", "postrouting",
        "{ type nat hook postrouting priority srcnat; policy accept; }"]).output();

    // Chain forward: bloquear trafico no autenticado desde eth3 (policy accept)
    // NOTA: policy accept — las reglas restrictivas se evaluan antes del default accept
    // Se borra y recrea para asegurar la politica correcta
    let _ = Command::new("nft").args(["delete", "chain", "inet", "hotspot", "forward"]).output();
    let _ = Command::new("nft").args(["add", "chain", "inet", "hotspot", "forward",
        "{ type filter hook forward priority filter; policy accept; }"]).output();

    // FIX-9 (BUG-19): proteger admin 8081 — SOLO WG y LAN pueden acceder.
    // policy accept (no toca SSH/DNS/otros); solo 8081 se restringe.
    let _ = Command::new("nft").args(["add", "chain", "inet", "hotspot", "input",
        "{ type filter hook input priority filter; policy accept; }"]).output();
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "input",
        "iif", "lo", "accept"]).output();
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "input",
        "tcp", "dport", "8081", "ip", "saddr", "{ 10.7.0.0/24, 192.168.2.0/24, 192.168.3.0/24 }", "accept"]).output();
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "input",
        "tcp", "dport", "8081", "drop"]).output();
    // FIX (2026-08-04): el portal :80 SOLO para el hotspot (iface), lo y wg0 —
    // ANTES cualquier host de WAN/ppp* que tocara la IP del router:80 veia el
    // login del hotspot (y podia brute-forcear RADIUS distribuido). El admin
    // usa :8081 (restringido arriba).
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "input",
        "iifname", "{", &iface, ",", "lo", ",", "wg0", "}", "tcp", "dport", "80", "accept"]).output();
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "input",
        "tcp", "dport", "80", "drop"]).output();

    // Set de IPs autenticadas (bypass redirect + bypass filter)
    let _ = Command::new("nft").args(["add", "set", "inet", "hotspot", "hotspot_auth",
        "{ type ipv4_addr . ether_addr; flags timeout; timeout 24h; }"]).output();

    // NOTA (2026-08-20): no hay sets nft por tipo de destino. La gestion de
    // IPs/puertos de controladores UniFi/Omada y del walled garden es UNA lista
    // configurable /etc/Risp/bypass-ips.json aplicada por apply_bypass()
    // (reglas comment "Risp-bypass"), ver abajo.

    // === REGLAS PREROUTING (NAT) ===
    // BLOQUEAR puerto admin (8081) para TODOS los clientes hotspot (incluso auth)
    let _ = Command::new("nft").args(["insert", "rule", "inet", "hotspot", "prerouting",
        "iif", &iface, "tcp", "dport", "8081", "drop"]).output();
    // BLOQUEAR puerto admin (8081) para clientes PPPoE (ppp*) — simetria con eth3.
    // El input chain ya dropea 8081 (solo acepta 10.7.0.0/24 + LANs), esto corta
    // ANTES del DNAT/routing por si el 8081 se usa como destino de un forward.
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "prerouting",
        "iifname", "ppp*", "tcp", "dport", "8081", "drop"]).output();
    // PRIMERO: autenticados saltan todo (sin redirect)
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "prerouting",
        "iif", &iface, "ip", "saddr", ".", "ether", "saddr", "@hotspot_auth", "return"]).output();
    // SOLO no-autenticados: HTTP 80 redirect al portal
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "prerouting",
        "iif", &iface, "tcp", "dport", "80", "redirect"]).output();

    // === REGLAS FORWARD (FILTRO) ===
    // Permitir DHCP (cliente→servidor udp 67/68)
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "forward",
        "iif", &iface, "udp", "dport", "{ 67, 68 }", "accept"]).output();
    // Permitir DNS (udp/tcp 53)
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "forward",
        "iif", &iface, "udp", "dport", "53", "accept"]).output();
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "forward",
        "iif", &iface, "tcp", "dport", "53", "accept"]).output();
    // Permitir HTTP 80 (captive portal)
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "forward",
        "iif", &iface, "tcp", "dport", "80", "accept"]).output();
    // === WALLED-GARDEN / BYPASS IPs ===
    // FIX 2026-08-20: las reglas de acceso sin autenticar (controladores
    // UniFi/Omada, walled-garden, cualquier IP/puerto) ya NO se hardcodean
    // aqui — las genera apply_bypass() desde /etc/Risp/bypass-ips.json
    // (reglas con comment "Risp-bypass"). Se re-aplica al boot abajo.
    // RESPUESTAS de flujos YA establecidos (FIX 2026-08-04): el DNAT remoto
    // (8082 -> AP:80) o la ruta VPN (10.7.0.x -> 192.168.10.x) hacen que el AP
    // responda por eth3 hacia 10.7.0.1 — el aislamiento "hotspot -> mgmt" de
    // abajo lo dropeaba y el admin nunca recibia el SYN-ACK. Aceptar
    // established/related ANTES de los drops, PERO SOLO respuestas que NO van
    // a la propia subred hotspot (daddr != 192.168.10.0/24) — asi el
    // port-isolation eth3->eth3 se mantiene y un cliente no puede inyectar en
    // las sesiones del admin↔AP suplantando la IP del AP dentro de eth3.
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "forward",
        "iif", &iface, "ct", "state", "established,related", "ip", "daddr", "!=", &hs_net, "accept"]).output();
    // AISLAMIENTO: clientes hotspot no se comunican entre si (port isolation)
    // Solo gateway (192.168.10.1) e internet
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "forward",
        "iif", &iface, "oif", &iface, "drop"]).output();
    // AISLAMIENTO: bloquear hotspot -> mgmt y ppp (incluso auth)
    // eth0/eth1 son WANs (balanceo) — no se bloquean
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "forward",
        "iif", &iface, "ip", "daddr", "{ 10.7.0.0/24, 192.168.20.0/24 }", "drop"]).output();
    // Si la IP esta autenticada, permitir todo lo demas (internet)
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "forward",
        "iif", &iface, "ip", "saddr", ".", "ether", "saddr", "@hotspot_auth", "accept"]).output();
    // DROP: todo trafico no-autenticado desde eth3
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "forward",
        "iif", &iface, "drop"]).output();
    // AISLAMIENTO: clientes PPP no se comunican entre si (private VLAN)
    // Solo gateway (192.168.20.1) e internet
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "forward",
        "iifname", "ppp*", "oifname", "ppp*", "drop"]).output();
    // AISLAMIENTO: bloquear PPPoE -> mgmt y hotspot (evita que PPP acceda a redes internas)
    let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "forward",
        "iifname", "ppp*", "ip", "daddr", "{", "10.7.0.0/24", ",", &hs_net, "}", "drop"]).output();

    // === POSTROUTING — masquerade a todas las WANs ===
    // NOTA (2026-08-08): el ORDEN REAL de boot es init_hotspot_nft() PRIMERO
    // (L403) y apply_nft_rules() DESPUÉS (L413) — el comentario anterior
    // ("apply_nft_rules corre ANTES que init_hotspot_nft") quedó obsoleto
    // tras el fix 9d7958b. Por eso el masquerade se agrega AQUI siempre,
    // independiente de MWAN: cubre el caso de que la tabla hotspot exista.
    // Si MWAN esta activo, sync_hotspot_wans() tambien agregara reglas
    // cuando se re-configure — pero al arranque estas reglas son necesarias.
    // === POSTROUTING — masquerade de las WANs configuradas (Paso 3: nada hardcodeado) ===
    // Antes eran SIEMPRE eth0/eth1 fijos. Ahora se derivan de /etc/Risp/mwan.json;
    // si aun no hay WANs configuradas (primer arranque) se usa eth0/eth1 como red
    // de seguridad. El comment permite a sync_hotspot_wans reconciliar despues.
    let mwan_state = handlers::mwan::read_state();
    let mut wan_ifaces: Vec<String> = mwan_state.wans.values()
        .filter(|w| !w.iface.is_empty()).map(|w| w.iface.clone()).collect();
    wan_ifaces.sort();
    wan_ifaces.dedup();
    if wan_ifaces.is_empty() {
        wan_ifaces = vec!["eth0".to_string(), "eth1".to_string()];
        println!("  ⚠️ MWAN sin WANs configuradas — masquerade de respaldo eth0/eth1");
    }
    for it in &wan_ifaces {
        let _ = Command::new("nft").args(["add", "rule", "inet", "hotspot", "postrouting",
            "oif", it, "masquerade", "comment", "Risp-wan-nat"]).output();
    }

    // === RE-APLICAR estado persistido (FIX 2026-08-02) ===
    // Cookies server-side: recargar desde disco (sobreviven reinicios)
    handlers::hotspot::load_cookies_from_disk();
    // BYPASS IPs (lista unificada desde 2026-08-20) e IP-bindings:
    // re-insertar reglas nft desde disco — nada hardcodeado,
    // se re-aplica al boot igual que antes wg/ib.
    let bypass_entries = handlers::hotspot::load_bypass();
    handlers::hotspot::apply_bypass(&bypass_entries);
    let ib_entries = handlers::hotspot::load_ib();
    handlers::hotspot::apply_ib_rules(&ib_entries);

    println!("  🔥 hotspot nft ok — bloqueo no-autenticados activo");
    Ok(())
}

/// Reconstruye sesiones hotspot desde disco y respawnea los interim tasks.
/// Se llama DESPUES de init_hotspot_nft (necesita el set nft para validar).
fn restore_hotspot_sessions() {
    let n = handlers::hotspot::restore_and_spawn_interims();
    if n > 0 {
        println!("  🔄 {} sesiones hotspot reconstruidas (interim respawneado)", n);
    }
}

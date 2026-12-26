use axum::{http::StatusCode, Json};
use serde::Deserialize;
use tokio::process::Command;

#[derive(Deserialize)]
pub struct NatRuleCreate {
    pub chain: String,
    pub action: Option<String>,
    pub out_interface: Option<String>,
    pub in_interface: Option<String>,
    pub src_address: Option<String>,
    pub dst_address: Option<String>,
    pub protocol: Option<String>,
    pub dport: Option<String>,
    pub to_src: Option<String>,
    pub to_dst: Option<String>,
    pub comment: Option<String>,
    pub action_suffix: Option<String>,
}

fn nft_val_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        _ => v.to_string(),
    }
}

/// GET /api/firewall/nat — lista reglas NAT (incluye hotspot/prerouting y hotspot/postrouting)
pub async fn list_nat_rules() -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut all_chains: Vec<String> = Vec::new();
    let mut all_rules = Vec::new();

    // Reglas de tabla nat nativa
    if let Ok(result) = list_nft_table_rules("nat").await {
        if let Some(chains) = result.get(0).and_then(|v| v.get("chains")).and_then(|a| a.as_array()) {
            for c in chains {
                if let Some(name) = c.as_str() { all_chains.push(name.to_string()); }
            }
        }
        if let Some(rules) = result.get(1).and_then(|v| v.get("rules")).and_then(|a| a.as_array()) {
            all_rules.extend_from_slice(rules);
        }
    }

    // Reglas de hotspot (prerouting NAT, postrouting NAT)
    if let Ok(result) = list_nft_table_rules("hotspot").await {
        if let Some(rules) = result.get(1).and_then(|v| v.get("rules")).and_then(|a| a.as_array()) {
            for r in rules {
                let chain = r.get("chain").and_then(|c| c.as_str()).unwrap_or("");
                if chain == "prerouting" || chain == "postrouting" {
                    let mut r2 = r.clone();
                    r2["chain"] = serde_json::json!(format!("hotspot/{}", chain));
                    let cname = format!("hotspot/{}", chain);
                    if !all_chains.contains(&cname) { all_chains.push(cname); }
                    all_rules.push(r2);
                }
            }
        }
    }

    Ok(Json(serde_json::json!({
        "rules": all_rules,
        "chains": all_chains,
    })))
}


/// POST /api/firewall/nat — crear regla NAT
pub async fn create_nat_rule(body: Json<NatRuleCreate>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let chain = &body.chain;
    if chain != "prerouting" && chain != "postrouting" && chain != "input" && chain != "output" {
        return Err((StatusCode::BAD_REQUEST, "chain debe ser: prerouting, postrouting, input, output".into()));
    }

    let _ = Command::new("nft").args(["add", "table", "inet", "nat"]).output().await;
    let _ = Command::new("nft")
        .args(["add", "chain", "inet", "nat", "prerouting", "{ type nat hook prerouting priority 0; policy accept; }"])
        .output().await;
    let _ = Command::new("nft")
        .args(["add", "chain", "inet", "nat", "postrouting", "{ type nat hook postrouting priority 100; policy accept; }"])
        .output().await;

    let action = body.action.as_deref().unwrap_or("");
    let suffix = body.action_suffix.as_deref();
    let action_verb = if action.is_empty() { None } else { Some(action) };

    // BUG-2 FIX: construir Vec<String> directamente en vez de
    // string + split_whitespace. split_whitespace rompe comentarios
    // con espacios (ej: "comment \"mi regla\"" -> args rotos).
    let mut args: Vec<String> = vec!["add".into(), "rule".into(), "inet".into(), "nat".into(), chain.into()];
    if let Some(verb) = action_verb {
        args.push(verb.into());
    }
    if let Some(ref oif) = body.out_interface {
        args.push("oif".into()); args.push(oif.clone());
    }
    if let Some(ref iif) = body.in_interface {
        args.push("iif".into()); args.push(iif.clone());
    }
    if let Some(ref src) = body.src_address {
        args.push("ip".into()); args.push("saddr".into()); args.push(src.clone());
    }
    if let Some(ref dst) = body.dst_address {
        args.push("ip".into()); args.push("daddr".into()); args.push(dst.clone());
    }
    if let Some(ref proto) = body.protocol {
        args.push(proto.clone());
    }
    if let Some(ref dport) = body.dport {
        args.push("dport".into()); args.push(dport.clone());
    }
    if let Some(ref to_src) = body.to_src {
        args.push("snat".into()); args.push("to".into()); args.push(to_src.clone());
    }
    if let Some(ref to_dst) = body.to_dst {
        args.push("dnat".into()); args.push("to".into()); args.push(to_dst.clone());
    }
    if let Some(s) = suffix {
        args.push(s.into());
    }
    if let Some(ref comment) = body.comment {
        args.push("comment".into()); args.push(comment.clone());
    }

    let args_ref: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let output = Command::new("nft")
        .args(&args_ref)
        .output().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Error ejecutando nft: {}", e)))?;

    if !output.status.success() {
        return Err((StatusCode::BAD_REQUEST, format!("nft error: {}", String::from_utf8_lossy(&output.stderr))));
    }

    Ok(Json(serde_json::json!({"success": true, "rule": args.join(" ")})))
}

/// Helper: lista reglas de cualquier tabla nftables
async fn list_nft_table_rules(table: &str) -> Result<Vec<serde_json::Value>, String> {
    let output = Command::new("nft")
        .args(["-j", "list", "table", "inet", table])
        .output().await
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Ok(Vec::new());
    }
    let data: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Error parseando nft: {}", e))?;

    let mut chains = Vec::new();
    let mut rules = Vec::new();

    if let Some(nftables) = data.get("nftables").and_then(|a| a.as_array()) {
        for entry in nftables {
            if let Some(ch) = entry.get("chain") {
                if let Some(name) = ch.get("name").and_then(|v| v.as_str()) {
                    chains.push(name.to_string());
                }
            }
            if let Some(r) = entry.get("rule") {
                let chain = r.get("chain").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let handle = r.get("handle").and_then(|v| v.as_u64()).unwrap_or(0);
                // Obtener expr_text simplificado del expr
                let expr_text = if let Some(expr) = r.get("expr").and_then(|a| a.as_array()) {
                    let parts: Vec<String> = expr.iter().filter_map(|e| {
                        let eobj = e.as_object()?;
                        // match
                        if let Some(m_) = eobj.get("match") {
                            let right = m_.get("right").map(|v| nft_val_to_string(v)).unwrap_or_default();
                            let left = m_.get("left").and_then(|l| l.as_object());
                            let payload = left.and_then(|l| l.get("payload")).and_then(|p| p.as_object());
                            let proto = payload.and_then(|p| p.get("protocol")).and_then(|v| v.as_str()).unwrap_or("");
                            let field = payload.and_then(|p| p.get("field")).and_then(|v| v.as_str()).unwrap_or("");
                            if !proto.is_empty() && right.is_empty() {
                                return Some(format!("{} {}", proto, field));
                            } else if !proto.is_empty() {
                                return Some(format!("{} {} {}", proto, field, right));
                            }
                            return Some(right);
                        }
                        if let Some(oif) = eobj.get("oif") {
                            return Some(format!("oif \"{}\"", oif.get("name").and_then(|v| v.as_str()).unwrap_or("")));
                        }
                        if let Some(iif) = eobj.get("iif") {
                            return Some(format!("iif \"{}\"", iif.get("name").and_then(|v| v.as_str()).unwrap_or("")));
                        }
                        if eobj.contains_key("accept") { return Some("accept".into()); }
                        if eobj.contains_key("drop") { return Some("drop".into()); }
                        if eobj.contains_key("reject") { return Some("reject".into()); }
                        if eobj.contains_key("log") { return Some("log".into()); }
                        if let Some(v) = eobj.get("counter") {
                            let pkts = v.get("packets").and_then(|p| p.as_u64()).unwrap_or(0);
                            let bytes = v.get("bytes").and_then(|p| p.as_u64()).unwrap_or(0);
                            return Some(format!("counter {} pkts {} bytes", pkts, bytes));
                        }
                        if let Some(v) = eobj.get("limit") {
                            let rate = v.get("rate").and_then(|p| p.as_str()).unwrap_or("");
                            return Some(format!("limit {}", rate));
                        }
                        None
                    }).collect();
                    parts.join(" ")
                } else {
                    String::new()
                };
                rules.push(serde_json::json!({
                    "chain": chain,
                    "handle": handle,
                    "expr_text": expr_text,
                }));
            }
        }
    }

    // Formato con chains + rules
    Ok(vec![
        serde_json::json!({"chains": chains}),
        serde_json::json!({"rules": rules}),
    ])
}

/// GET /api/firewall/filter — reglas de filter + hotspot/forward
pub async fn list_filter_rules() -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut all_rules = Vec::new();
    let mut all_chains: Vec<String> = Vec::new();

    // Obtener reglas de tabla filter nativa (si existe)
    if let Ok(result) = list_nft_table_rules("filter").await {
        if let Some(chains) = result.get(0).and_then(|v| v.get("chains")).and_then(|a| a.as_array()) {
            for c in chains {
                if let Some(name) = c.as_str() { all_chains.push(name.to_string()); }
            }
        }
        if let Some(rules) = result.get(1).and_then(|v| v.get("rules")).and_then(|a| a.as_array()) {
            all_rules.extend_from_slice(rules);
        }
    }

    // Obtener reglas de hotspot/forward (aislamiento real)
    if let Ok(result) = list_nft_table_rules("hotspot").await {
        if let Some(chains) = result.get(0).and_then(|v| v.get("chains")).and_then(|a| a.as_array()) {
            for c in chains {
                if let Some(name) = c.as_str() {
                    let full = format!("hotspot/{}", name);
                    if !all_chains.contains(&full) { all_chains.push(full); }
                }
            }
        }
        if let Some(rules) = result.get(1).and_then(|v| v.get("rules")).and_then(|a| a.as_array()) {
            let hotspot_rules: Vec<serde_json::Value> = rules.iter().map(|r| {
                let mut r2 = r.clone();
                if let Some(chain) = r2.get("chain").and_then(|c| c.as_str()) {
                    r2["chain"] = serde_json::json!(format!("hotspot/{}", chain));
                }
                r2
            }).collect();
            all_rules.extend(hotspot_rules);
        }
    }

    Ok(Json(serde_json::json!({"chains": all_chains, "rules": all_rules})))
}

/// P2: tokeniza respetando comillas dobles — split_whitespace rompia
/// reglas con comentarios ("comment \"mi regla\"") en 3 args invalidos.
fn tokenize_nft_rule(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if in_quote {
                    in_quote = false;
                } else {
                    in_quote = true;
                    if !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
                }
            }
            ' ' | '\t' if !in_quote => {
                if !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

/// POST /api/firewall/rule — crear regla en cualquier tabla nftables
pub async fn create_nft_rule(Json(body): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let table = body["table"].as_str().ok_or((StatusCode::BAD_REQUEST, "table required".to_string()))?;
    let chain = body["chain"].as_str().ok_or((StatusCode::BAD_REQUEST, "chain required".to_string()))?;
    let rule_str = body["rule"].as_str().ok_or((StatusCode::BAD_REQUEST, "rule required".to_string()))?;
    // P2: validar table/chain — antes cualquier string iba a `nft add rule inet
    // <table> <chain>` (tabla inexistente = error tonto; nombres con ; o \n =
    // confusión). Solo se permiten las tablas/estilos conocidos.
    if !["hotspot", "mwan", "filter"].contains(&table) {
        return Err((StatusCode::BAD_REQUEST, format!("table invalida: {} (solo hotspot/mwan/filter)", table)));
    }
    if chain.is_empty() || !chain.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
        return Err((StatusCode::BAD_REQUEST, format!("chain invalida: {}", chain)));
    }
    if rule_str.is_empty() || rule_str.chars().any(|c| c.is_control()) {
        return Err((StatusCode::BAD_REQUEST, "rule invalida (vacía o con caracteres de control)".into()));
    }
    let position = body.get("position").and_then(|v| v.as_str()).unwrap_or("add");
    // P2: tokenizer respeta comillas (comentarios con espacios) — antes
    // split_whitespace rompia la regla en args invalidos
    let mut args = vec!["nft".to_string()];
    args.push(if position == "insert" { "insert".into() } else { "add".into() });
    args.push("rule".into());
    args.push("inet".into());
    args.push(table.to_string());
    args.push(chain.to_string());
    args.extend(tokenize_nft_rule(rule_str));
    let args_ref: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let output = Command::new("nft")
        .args(&args_ref[1..]) // saltar "nft" (Command ya lo añade)
        .output().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Error: {}", e)))?;
    if !output.status.success() {
        return Err((StatusCode::BAD_REQUEST, String::from_utf8_lossy(&output.stderr).to_string()));
    }
    Ok(Json(serde_json::json!({"success": true})))
}

/// POST /api/firewall/filter/delete — eliminar regla filter
pub async fn delete_filter_rule(Json(body): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let chain_raw = body["chain"].as_str().ok_or((StatusCode::BAD_REQUEST, "chain required".to_string()))?;
    let handle = body["handle"].as_u64().ok_or((StatusCode::BAD_REQUEST, "handle required".to_string()))?;
    let (table, chain) = if let Some(stripped) = chain_raw.strip_prefix("hotspot/") {
        ("hotspot", stripped)
    } else {
        ("filter", chain_raw)
    };
    // P0: proteger reglas CRITICAS del hotspot (drop 8081, redirect 80,
    // aislamiento, masquerade, drop final) — obtener el texto de la regla
    // por su handle y negar el borrado si es critica
    let list_output = Command::new("nft").args(["-a", "list", "chain", "inet", table, chain]).output().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let txt = String::from_utf8_lossy(&list_output.stdout);
    let critical = ["8081", "redirect", "masquerade", "drop", "accept", "return"];
    // P2: handle en la MISMA linea (misma proteccion que el borrado NAT)
    let is_critical = txt.lines()
        .find(|l| l.contains(&format!("# handle {}", handle)))
        .map(|rule| critical.iter().any(|c| rule.contains(c)))
        .unwrap_or(true); // si no se puede leer la regla, negar por seguridad
    if is_critical {
        return Err((StatusCode::BAD_REQUEST,
            "regla protegida (critica del firewall) — borrado negado".into()));
    }
    let output = Command::new("nft")
        .args(["delete", "rule", "inet", table, chain, "handle", &handle.to_string()])
        .output().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Error: {}", e)))?;
    if !output.status.success() {
        return Err((StatusCode::BAD_REQUEST, String::from_utf8_lossy(&output.stderr).to_string()));
    }
    Ok(Json(serde_json::json!({"success": true})))
}

/// POST /api/firewall/rule/move-to — mover regla a posicion exacta (multi-paso)
pub async fn move_nft_rule_to(Json(body): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let table = body["table"].as_str().ok_or((StatusCode::BAD_REQUEST, "table required".to_string()))?;
    let chain = body["chain"].as_str().ok_or((StatusCode::BAD_REQUEST, "chain required".to_string()))?;
    let handle = body["handle"].as_u64().ok_or((StatusCode::BAD_REQUEST, "handle required".to_string()))?;
    let target_idx = body["target_index"].as_u64().ok_or((StatusCode::BAD_REQUEST, "target_index required".to_string()))?;

    let out = Command::new("nft").args(["-j", "list", "chain", "inet", table, chain]).output().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if !out.status.success() { return Err((StatusCode::BAD_REQUEST, "chain not found".to_string())); }
    let data: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("parse: {}", e)))?;
    let mut handles: Vec<u64> = Vec::new();
    if let Some(arr) = data.get("nftables").and_then(|a| a.as_array()) {
        for entry in arr {
            if let Some(r) = entry.get("rule") {
                if let Some(h) = r.get("handle").and_then(|v| v.as_u64()) { handles.push(h); }
            }
        }
    }
    let from_idx = handles.iter().position(|h| *h == handle)
        .ok_or((StatusCode::NOT_FOUND, "handle not found".to_string()))?;
    let to_idx = target_idx as usize;
    if to_idx >= handles.len() { return Err((StatusCode::BAD_REQUEST, "target_index out of range".to_string())); }
    if from_idx == to_idx { return Ok(Json(serde_json::json!({"success":true,"message":"same position"}))); }

    // Extraer texto de la regla (misma linea que "# handle N", ver move_nft_rule)
    let list_out = Command::new("nft").args(["-a","list","chain","inet",table,chain]).output().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let txt = String::from_utf8_lossy(&list_out.stdout);
    let rule_text = txt.lines()
        .find(|l| l.contains(&format!("# handle {}", handle)))
        .map(|l| l.trim().trim_end_matches(&format!("# handle {}", handle)).trim().to_string())
        .unwrap_or_default();
    if rule_text.is_empty() { return Err((StatusCode::INTERNAL_SERVER_ERROR, "could not extract rule".to_string())); }

    // Eliminar original (P1: verificar status — antes `let _` y si el
    // re-add fallaba la regla se PERDIA silenciosamente)
    let del_out = Command::new("nft").args(["delete","rule","inet",table,chain,"handle",&handle.to_string()]).output().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if !del_out.status.success() {
        return Err((StatusCode::BAD_REQUEST, format!("delete fallo: {}", String::from_utf8_lossy(&del_out.stderr).trim())));
    }

    // Insertar en posicion destino (verificar status)
    let add_out = if to_idx == 0 {
        Command::new("nft").args(["insert","rule","inet",table,chain,&rule_text]).output().await
    } else {
        let prev_handle = if to_idx <= from_idx { handles[to_idx - 1] } else { handles[to_idx] };
        Command::new("nft").args(["add","rule","inet",table,chain,"position",&prev_handle.to_string(),&rule_text]).output().await
    }.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if !add_out.status.success() {
        return Err((StatusCode::INTERNAL_SERVER_ERROR,
            format!("re-add fallo — regla {} ELIMINADA y NO restaurada: {}", handle, String::from_utf8_lossy(&add_out.stderr).trim())));
    }
    Ok(Json(serde_json::json!({"success": true})))
}

/// GET /api/firewall/mangle — reglas de mangle table (incluye mwan/prerouting)
pub async fn list_mangle_rules() -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut all_rules = Vec::new();
    let mut all_chains: Vec<String> = Vec::new();

    if let Ok(result) = list_nft_table_rules("mangle").await {
        if let Some(chains) = result.get(0).and_then(|v| v.get("chains")).and_then(|a| a.as_array()) {
            for c in chains { if let Some(name) = c.as_str() { all_chains.push(name.to_string()); } }
        }
        if let Some(rules) = result.get(1).and_then(|v| v.get("rules")).and_then(|a| a.as_array()) {
            all_rules.extend_from_slice(rules);
        }
    }

    // Reglas de mwan (balanceo)
    if let Ok(result) = list_nft_table_rules("mwan").await {
        if let Some(rules) = result.get(1).and_then(|v| v.get("rules")).and_then(|a| a.as_array()) {
            for r in rules {
                let mut r2 = r.clone();
                r2["chain"] = serde_json::json!(format!("mwan/{}", r.get("chain").and_then(|c| c.as_str()).unwrap_or("")));
                let cname = format!("mwan/{}", r.get("chain").and_then(|c| c.as_str()).unwrap_or(""));
                if !all_chains.contains(&cname) { all_chains.push(cname); }
                all_rules.push(r2);
            }
        }
    }

    Ok(Json(serde_json::json!({"chains": all_chains, "rules": all_rules})))
}

/// GET /api/firewall/sets — lista sets de nftables
pub async fn list_nft_sets() -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let output = Command::new("nft")
        .args(["-j", "list", "sets", "inet"])
        .output().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if !output.status.success() {
        return Ok(Json(serde_json::json!({"sets": []})));
    }
    let data: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Error parseando nft: {}", e)))?;

    let mut sets = Vec::new();
    if let Some(nftables) = data.get("nftables").and_then(|a| a.as_array()) {
        for entry in nftables {
            if let Some(s) = entry.get("set") {
                sets.push(serde_json::json!({
                    "name": s.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                    "type": s.get("type").and_then(|v| v.as_str()).unwrap_or(""),
                    "elements": s.get("elem").or_else(|| s.get("elements")),
                }));
            }
        }
    }
    Ok(Json(serde_json::json!({"sets": sets})))
}

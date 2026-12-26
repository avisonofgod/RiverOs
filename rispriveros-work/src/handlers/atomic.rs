//! Escritura atomica de JSON con permisos 0600 (R6 2026-08-24).
//! Los fs::write creaban 644 y exponian secrets de /etc/Risp/*.json
//! (radius, cookies, sessions, wg-peers) a cualquier usuario local.
//! tmp + chmod + rename: atomico (corte no deja JSON corrupto) y el
//! archivo final queda 0600 (rename preserva el inode del tmp).
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Escribe JSON a disco con mode 0600 de forma atomica.
/// path: ruta destino (ej. /etc/Risp/hotspot-server.json)
pub fn write_json_0600(path: &str, json: &str) -> std::io::Result<()> {
    if let Some(parent) = Path::new(path).parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = format!("{}.{}.tmp", path, std::process::id());
    // FIX 2026-09-13 (#1): antes se usaba fs::write sin fsync — un corte de
    // energia tras el rename dejaba el JSON vacio/truncado (dato perdido sin
    // aviso). Ahora: write + sync_all del fichero temporal (contenido en
    // disco) + rename + sync_all del DIRECTORIO (la entrada de rename queda
    // en disco). Sin esto el orden de escritura no esta garantizado.
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    std::fs::rename(&tmp, path)?;
    if let Some(parent) = Path::new(path).parent() {
        if let Ok(dir) = std::fs::File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}

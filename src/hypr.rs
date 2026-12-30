//! Lo que se le pregunta a Hyprland.

use serde_json::Value;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// Donde dejan sus cosas las aplicaciones: primero la del usuario.
pub fn carpeta_de_datos() -> impl Iterator<Item = PathBuf> {
    let var = |k: &str, si_no: &str| std::env::var(k).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| si_no.into());
    let suya = var("XDG_DATA_HOME", &format!("{}/.local/share", var("HOME", "/")));
    let demas = var("XDG_DATA_DIRS", "/usr/local/share:/usr/share");
    std::iter::once(suya).chain(demas.split(':').map(str::to_owned).collect::<Vec<_>>()).map(PathBuf::from)
}

/// Donde van los sockets de la sesión.
pub fn carpeta() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from)
}

fn preguntar(que: &str) -> Option<String> {
    let sesion = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let mut s = UnixStream::connect(carpeta().join("hypr").join(sesion).join(".socket.sock")).ok()?;
    s.set_read_timeout(Some(Duration::from_millis(400))).ok()?;
    s.write_all(que.as_bytes()).ok()?;
    let mut r = String::new();
    s.read_to_string(&mut r).ok()?;
    Some(r)
}

/// Monitores, espacios y ventanas, de una vez.
pub fn todo() -> Option<[Value; 3]> {
    let r = preguntar("[[BATCH]]j/monitors;j/workspaces;j/clients")?;
    let v: Vec<Value> = serde_json::Deserializer::from_str(&r).into_iter().collect::<Result<_, _>>().ok()?;
    v.try_into().ok()
}

/// Por donde cuenta lo que va pasando, una cosa por línea.
pub fn sucesos() -> Option<UnixStream> {
    let sesion = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let s = UnixStream::connect(carpeta().join("hypr").join(sesion).join(".socket2.sock")).ok()?;
    s.set_nonblocking(true).ok()?;
    Some(s)
}

/// Le pide que haga algo. Con los ajustes en Lua se dice de una manera, y sin ellos, de otra.
pub fn hacer(lua: &str, clasica: &str) {
    if preguntar(&format!("dispatch {lua}")).is_none_or(|r| r.trim() != "ok") {
        _ = preguntar(&format!("dispatch {clasica}"));
    }
}

/// El monitor en el que se está.
pub fn enfocado() -> Option<String> {
    leer_enfocado(&preguntar("j/monitors")?)
}

/// Hay algo a pantalla completa en ese monitor.
pub fn llena(monitor: &str) -> bool {
    let leer = |que| preguntar(que).and_then(|r| serde_json::from_str(&r).ok());
    match (leer("j/monitors"), leer("j/workspaces")) {
        (Some(m), Some(e)) => esta_llena(&m, &e, monitor),
        _ => false,
    }
}

fn esta_llena(monitores: &Value, espacios: &Value, monitor: &str) -> bool {
    let buscar = |v: &Value, k: &str, x: &Value| v.as_array()?.iter().find(|m| m[k] == *x).cloned();
    buscar(monitores, "name", &monitor.into())
        .and_then(|m| buscar(espacios, "id", &m["activeWorkspace"]["id"]))
        .is_some_and(|e| e["hasfullscreen"] == true)
}

fn leer_enfocado(json: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json).ok()?;
    v.as_array()?.iter().find(|m| m["focused"] == true)?["name"].as_str().map(str::to_owned)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    #[test]
    fn sabe_donde_se_esta() {
        let j = r#"[{"name": "DP-1", "focused": false}, {"name": "DP-3", "focused": true}]"#;
        assert_eq!(leer_enfocado(j).as_deref(), Some("DP-3"));
        assert!(leer_enfocado("[]").is_none() && leer_enfocado("nada").is_none());
    }

    #[test]
    fn sabe_si_hay_algo_a_pantalla_completa() {
        let m = json!([{"name": "DP-1", "activeWorkspace": {"id": 4}}, {"name": "DP-3", "activeWorkspace": {"id": 1}}]);
        let e = json!([{"id": 1, "hasfullscreen": true}, {"id": 4, "hasfullscreen": false}]);
        assert!(esta_llena(&m, &e, "DP-3") && !esta_llena(&m, &e, "DP-1") && !esta_llena(&m, &e, "DP-9"));
    }
}

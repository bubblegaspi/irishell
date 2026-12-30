//! Lo que se lee y se escribe de `osd-settings.json`, y los nombres de lo que se puede poner.

use serde_json::{Map, Value, json};

/// Los elementos de la barra, en el orden en que salen los ocultos.
pub const CHIPS: [(&str, &str); 19] = [
    ("clock", "Hora"),
    ("media", "Música"),
    ("dock", "Atajos"),
    ("workspaces", "Escritorios"),
    ("jobs", "Trabajos"),
    ("recorder", "Grabación"),
    ("timer", "Temporizador"),
    ("claude", "Claude"),
    ("caps", "Bloq Mayús"),
    ("battery", "Baterías"),
    ("mic", "Micrófono"),
    ("notifications", "Campana"),
    ("volume", "Volumen"),
    ("network", "Red"),
    ("cpu", "CPU"),
    ("gpu", "Gráfica"),
    ("memory", "Memoria"),
    ("updates", "Novedades"),
    ("tray", "Bandeja"),
];
pub const ZONAS: [(&str, &str); 3] = [("left", "Izquierda"), ("center", "Centro"), ("right", "Derecha")];

/// De quién es cada aviso, cómo se llama y el estilo con el que se prueba.
pub const FUENTES: [(&str, &str, &str); 17] = [
    ("volume", "Volumen", "volume"),
    ("brightness", "Brillo", "brightness"),
    ("mic", "Micrófono", "toggle"),
    ("audio_output", "Salida", "toggle"),
    ("locks", "Bloqueos", "locks"),
    ("media", "Música", "media"),
    ("usb", "USB", "general"),
    ("bluetooth", "Bluetooth", "general"),
    ("bt_battery", "Batería BT", "battery"),
    ("mouse_battery", "Ratón", "battery"),
    ("capture", "Capturas", "capture"),
    ("downloads", "Descargas", "download"),
    ("system", "Uso", "load"),
    ("temperature", "Temperatura", "temp"),
    ("theme", "Tema", "theme"),
    ("timer", "Temporizador", "timer"),
    ("claude", "Claude", "claude"),
];
/// Los que se ven en pequeño encima de algo a pantalla completa si no se dice otra cosa.
const EN_PEQUENO: [&str; 9] =
    ["volume", "brightness", "mic", "locks", "audio_output", "timer", "gamemode", "clips", "power"];

pub const SITIOS: [&str; 6] = ["top-left", "top", "top-right", "bottom-left", "bottom", "bottom-right"];

pub fn sitio(v: &Value) -> &'static str {
    let s = v.as_str().unwrap_or("");
    SITIOS.into_iter().find(|x| *x == s).unwrap_or("bottom")
}

pub fn a_pantalla_completa(ajustes: &Value, fuente: &str) -> &'static str {
    let osd = &ajustes["osd"];
    let si_no = if EN_PEQUENO.contains(&fuente) { "mini" } else { osd["fullscreenDefault"].as_str().unwrap_or("off") };
    match osd["sources"][fuente]["fullscreen"].as_str().filter(|s| !s.is_empty()).unwrap_or(si_no) {
        "mini" => "mini",
        "same" => "same",
        _ => "off",
    }
}

/// Un aviso de muestra de esa fuente, para ver cómo y dónde sale.
pub fn muestra(fuente: &str) -> Value {
    let (_, nombre, estilo) = FUENTES.into_iter().find(|f| f.0 == fuente).unwrap_or(("", "Aviso", "general"));
    json!({"id": "probar", "source": fuente, "style": estilo, "text": nombre, "subtitle": "Así se ve este aviso",
        "value": 0.6, "timeout": 2500})
}

/// Pone `nuevo` en esa ruta, o la quita. Lo demás se queda como está.
pub fn cambiar(v: &mut Value, ruta: &[String], nuevo: Option<Value>) {
    let Some((ultima, antes)) = ruta.split_last() else { return };
    let mut v = v;
    for k in antes {
        if !v[k.as_str()].is_object() {
            if nuevo.is_none() {
                return;
            }
            v[k.as_str()] = Value::Object(Map::new());
        }
        v = &mut v[k.as_str()];
    }
    match (nuevo, v.as_object_mut()) {
        (Some(n), Some(o)) => _ = o.insert(ultima.clone(), n),
        (None, Some(o)) => _ = o.remove(ultima),
        _ => {}
    }
}

pub type Reparto = [Vec<String>; 3];

/// Pone `chip` en la zona `zona` en el puesto `donde`; sin zona, lo oculta.
pub fn mover(reparto: &mut Reparto, chip: &str, zona: Option<usize>, mut donde: usize) {
    for (i, z) in reparto.iter_mut().enumerate() {
        if let Some(p) = z.iter().position(|c| c == chip) {
            z.remove(p);
            if zona == Some(i) && p < donde {
                donde -= 1;
            }
        }
    }
    if let Some(z) = zona.and_then(|z| reparto.get_mut(z)) {
        z.insert(donde.min(z.len()), chip.to_owned());
    }
}

pub fn a_json(r: &Reparto) -> Value {
    json!({"left": r[0], "center": r[1], "right": r[2]})
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ruta(s: &str) -> Vec<String> {
        s.split('.').map(str::to_owned).collect()
    }

    #[test]
    fn cambia_solo_lo_suyo() {
        let mut v = json!({"bar": {"style": "float"}, "otro": 1});
        cambiar(&mut v, &ruta("osd.sources.mic.mode"), Some("mini".into()));
        cambiar(&mut v, &ruta("bar.style"), None);
        cambiar(&mut v, &ruta("no.esta"), None);
        assert_eq!(v, json!({"bar": {}, "otro": 1, "osd": {"sources": {"mic": {"mode": "mini"}}}}));
    }

    #[test]
    fn mueve_sin_perder_ninguno() {
        let s = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let mut r = [s(&["a", "b", "c"]), s(&[]), s(&["d"])];
        mover(&mut r, "a", Some(0), 2);
        assert_eq!(r[0], s(&["b", "a", "c"]));
        mover(&mut r, "c", Some(2), 0);
        assert_eq!(r[2], s(&["c", "d"]));
        mover(&mut r, "b", None, 0);
        mover(&mut r, "z", Some(1), 9);
        assert_eq!((r[0].clone(), r[1].clone()), (s(&["a"]), s(&["z"])));
    }

    #[test]
    fn la_pantalla_completa_como_los_avisos() {
        let v = json!({"osd": {"fullscreenDefault": "same", "sources": {"usb": {"fullscreen": "off"}}}});
        assert_eq!(a_pantalla_completa(&v, "volume"), "mini");
        assert_eq!(a_pantalla_completa(&v, "media"), "same");
        assert_eq!(a_pantalla_completa(&v, "usb"), "off");
        assert_eq!(sitio(&json!("raro")), "bottom");
    }
}

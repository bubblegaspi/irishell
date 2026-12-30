//! Cómo está el escritorio: qué espacio tiene cada monitor, qué ventanas hay en ellos y cuáles piden que se las mire.
//! Se pregunta a Hyprland solo cuando avisa de que algo ha cambiado.

use serde_json::Value;

#[derive(Clone, PartialEq, Debug)]
pub struct Monitor {
    pub nombre: String,
    pub activo: i64,
    /// El espacio especial que tiene abierto, o nada.
    pub especial: String,
    /// Algo lo ocupa entero y tapa la barra.
    pub lleno: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Ventana {
    pub direccion: u64,
    pub clase: String,
    pub titulo: String,
    pub pid: i64,
    pub espacio: i64,
    pub nombre_espacio: String,
    pub mide: [f32; 2],
}

#[derive(Default)]
pub struct Escritorio {
    pub monitores: Vec<Monitor>,
    /// Los que existen, con el monitor en el que están.
    pub espacios: Vec<(i64, String)>,
    pub ventanas: Vec<Ventana>,
    enfocada: u64,
    urgentes: Vec<u64>,
}

/// Qué hay que hacer con lo que ha contado Hyprland.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cambio {
    Nada,
    /// Basta con volver a pintar.
    Pintar,
    /// Hay que preguntarle.
    Preguntar,
}

fn direccion(s: &str) -> u64 {
    u64::from_str_radix(s.trim().trim_start_matches("0x"), 16).unwrap_or(0)
}

impl Escritorio {
    pub fn leer(&mut self, [monitores, espacios, ventanas]: &[Value; 3]) {
        let lista = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let texto = |v: &Value| v.as_str().unwrap_or("").to_owned();
        let llenos: Vec<i64> =
            lista(espacios).iter().filter(|e| e["hasfullscreen"] == true).filter_map(|e| e["id"].as_i64()).collect();
        self.monitores = lista(monitores)
            .iter()
            .map(|m| {
                let activo = m["activeWorkspace"]["id"].as_i64().unwrap_or(-1);
                let especial = texto(&m["specialWorkspace"]["name"]);
                Monitor { nombre: texto(&m["name"]), activo, especial, lleno: llenos.contains(&activo) }
            })
            .collect();
        self.espacios = lista(espacios).iter().map(|e| (e["id"].as_i64().unwrap_or(0), texto(&e["monitor"]))).collect();
        if self.enfocada == 0 {
            // Hasta que se cambia de ventana no dice en cuál se está.
            let suya = lista(ventanas).into_iter().find(|v| v["focusHistoryID"] == 0);
            self.enfocada = suya.map_or(0, |v| direccion(v["address"].as_str().unwrap_or("")));
        }
        let nuevas = lista(ventanas).into_iter().filter(|v| v["mapped"] != false).map(|v| Ventana {
            direccion: direccion(v["address"].as_str().unwrap_or("")),
            clase: texto(&v["class"]),
            titulo: texto(&v["title"]),
            pid: v["pid"].as_i64().unwrap_or(0),
            espacio: v["workspace"]["id"].as_i64().unwrap_or(0),
            nombre_espacio: texto(&v["workspace"]["name"]),
            mide: [0, 1].map(|i| v["size"][i].as_f64().unwrap_or(0.0) as f32),
        });
        // En el orden en el que se abrieron: el de Hyprland cambia al pasar de una a otra, y los iconos bailarían.
        let antes: Vec<u64> = self.ventanas.iter().map(|v| v.direccion).collect();
        self.ventanas = nuevas.collect();
        self.ventanas.sort_by_key(|v| antes.iter().position(|d| *d == v.direccion).unwrap_or(usize::MAX));
        self.urgentes.retain(|u| self.ventanas.iter().any(|v| v.direccion == *u));
    }

    /// La ventana en la que se está, o 0.
    pub fn enfocada(&self) -> u64 {
        self.enfocada
    }

    /// Una línea de lo que va contando: `suceso>>datos`.
    pub fn suceso(&mut self, linea: &str) -> Cambio {
        let Some((que, datos)) = linea.split_once(">>") else { return Cambio::Nada };
        match que {
            "windowtitlev2" => {
                let Some((d, titulo)) = datos.split_once(',') else { return Cambio::Nada };
                if let Some(v) = self.ventanas.iter_mut().find(|v| v.direccion == direccion(d)) {
                    v.titulo = titulo.to_owned();
                }
                Cambio::Nada
            }
            "urgent" => {
                let d = direccion(datos);
                // Hyprland también lo dice de la que ya se está mirando.
                if d == self.enfocada || self.urgentes.contains(&d) {
                    return Cambio::Nada;
                }
                self.urgentes.push(d);
                Cambio::Pintar
            }
            "activewindowv2" => {
                self.enfocada = direccion(datos);
                self.vista(|v| v.direccion == direccion(datos))
            }
            "workspacev2" => {
                let id = datos.split(',').next().and_then(|n| n.parse().ok()).unwrap_or(0);
                self.vista(|v| v.espacio == id);
                Cambio::Preguntar
            }
            "openwindow" | "closewindow" | "movewindowv2" | "focusedmonv2" | "activespecialv2" | "fullscreen"
            | "createworkspacev2" | "destroyworkspacev2" | "moveworkspacev2" | "renameworkspace" | "monitoraddedv2"
            | "monitorremovedv2" | "configreloaded" | "changefloatingmode" => Cambio::Preguntar,
            _ => Cambio::Nada,
        }
    }

    /// Ya se han mirado.
    fn vista(&mut self, cual: impl Fn(&Ventana) -> bool) -> Cambio {
        let antes = self.urgentes.len();
        let miradas: Vec<u64> = self.ventanas.iter().filter(|v| cual(v)).map(|v| v.direccion).collect();
        self.urgentes.retain(|u| !miradas.contains(u));
        if antes == self.urgentes.len() { Cambio::Nada } else { Cambio::Pintar }
    }

    pub fn urgente(&self, v: &Ventana) -> bool {
        self.urgentes.contains(&v.direccion)
    }

    pub fn monitor(&self, nombre: &str) -> Option<&Monitor> {
        self.monitores.iter().find(|m| m.nombre == nombre)
    }

    /// Los números que enseña la barra de un monitor: los suyos según los ajustes, y si no los dicen, los que haya en él.
    /// Con los de un monitor apagado, que están en este.
    pub fn numeros(&self, monitor: &str, ajustes: &Value) -> Vec<i64> {
        let suyos = |m: &str| -> Option<Vec<i64>> {
            let v = &ajustes["bar"]["workspaces"][m];
            v.as_array().map(|v| v.iter().filter_map(Value::as_i64).collect())
        };
        let aqui = self.espacios.iter().filter(|e| e.0 > 0 && e.1 == monitor).map(|e| e.0);
        if let Some(mut v) = suyos(monitor) {
            let de_alguien: Vec<i64> = self.monitores.iter().filter_map(|m| suyos(&m.nombre)).flatten().collect();
            let mut mas: Vec<i64> = aqui.filter(|n| !de_alguien.contains(n)).collect();
            mas.sort_unstable();
            v.extend(mas);
            return v;
        }
        let mut v: Vec<i64> = aqui.collect();
        v.extend(self.monitor(monitor).map(|m| m.activo).filter(|a| *a > 0));
        v.sort_unstable();
        v.dedup();
        v
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    fn uno() -> Escritorio {
        let mut e = Escritorio::default();
        e.leer(&[
            json!([{"name": "DP-3", "activeWorkspace": {"id": 1}, "specialWorkspace": {"name": "special:magic"}},
                   {"name": "HDMI-A-1", "activeWorkspace": {"id": 7}, "specialWorkspace": {"name": ""}}]),
            json!([{"id": 1, "monitor": "DP-3", "hasfullscreen": true}, {"id": 2, "monitor": "DP-3"}, {"id": 4, "monitor": "DP-3"}, {"id": -98, "monitor": "DP-3"}]),
            json!([{"address": "0xa", "class": "kitty", "title": "a", "workspace": {"id": 1, "name": "1"}, "size": [800, 600], "pid": 5},
                   {"address": "0xb", "class": "discord", "title": "b", "workspace": {"id": 4, "name": "4"}, "size": [800, 600], "pid": 6}]),
        ]);
        e
    }

    #[test]
    fn sabe_que_hay_en_cada_sitio() {
        let e = uno();
        let m = e.monitor("DP-3").unwrap();
        assert_eq!((m.activo, m.especial.as_str(), m.lleno), (1, "special:magic", true));
        // Sin ajustes, los que hay en él. Con ellos, los suyos y los que no son de nadie.
        assert_eq!(e.numeros("DP-3", &json!({"bar": {"workspaces": {"DP-3": [4, 1]}}})), [4, 1, 2]);
        assert_eq!(e.numeros("HDMI-A-1", &Value::Null), [7]);
    }

    #[test]
    fn las_que_piden_atencion_dejan_de_hacerlo_al_mirarlas() {
        let mut e = uno();
        assert_eq!(e.suceso("activewindowv2>>a"), Cambio::Nada);
        assert_eq!(e.suceso("urgent>>a"), Cambio::Nada);
        assert_eq!(e.suceso("urgent>>b"), Cambio::Pintar);
        assert!(e.urgente(&e.ventanas[1]) && !e.urgente(&e.ventanas[0]));
        assert_eq!(e.suceso("workspacev2>>4,4"), Cambio::Preguntar);
        assert!(!e.urgente(&e.ventanas[1]));
        assert_eq!(e.suceso("windowtitlev2>>b,uno, dos"), Cambio::Nada);
        assert_eq!(e.ventanas[1].titulo, "uno, dos");
    }

    #[test]
    fn los_iconos_no_cambian_de_orden() {
        let mut e = uno();
        let v = |d: &str| json!({"address": d, "class": "x", "workspace": {"id": 1, "name": "1"}});
        e.leer(&[json!([]), json!([]), json!([v("0xc"), v("0xb"), v("0xa")])]);
        assert_eq!(e.ventanas.iter().map(|v| v.direccion).collect::<Vec<_>>(), [0xa, 0xb, 0xc]);
    }
}

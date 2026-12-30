//! Los colores del escritorio (`~/.cache/osd-theme/colors.json`), que cambian en vivo, y los que salen de ellos.

use crate::animar::Curva;
use crate::color::{con_alfa, leer, mezcla};
use egui::Color32;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Base {
    pub barra: Color32,
    pub panel: Color32,
    pub texto: Color32,
    pub tenue: Color32,
    pub acento: Color32,
    pub en_acento: Color32,
    pub error: Color32,
}

impl Default for Base {
    fn default() -> Self {
        let g = Color32::from_gray;
        let error = Color32::from_rgb(0xff, 0x6b, 0x6b);
        Self { barra: g(0), panel: g(20), texto: g(255), tenue: g(140), acento: g(255), en_acento: g(0), error }
    }
}

impl Base {
    /// Lo que falte se queda con el color de siempre.
    fn de(v: &Value) -> Self {
        let b = Self::default();
        let c = |k: &str, si_no| v[k].as_str().map_or(si_no, leer);
        Self {
            barra: c("bar", b.barra),
            panel: c("panel", b.panel),
            texto: c("fg", b.texto),
            tenue: c("dim", b.tenue),
            acento: c("accent", b.acento),
            en_acento: c("onAccent", b.en_acento),
            error: c("error", b.error),
        }
    }

    fn entre(a: Self, b: Self, t: f32) -> Self {
        let m = |x, y| if x == y { y } else { mezcla(x, y, t) };
        Self {
            barra: m(a.barra, b.barra),
            panel: m(a.panel, b.panel),
            texto: m(a.texto, b.texto),
            tenue: m(a.tenue, b.tenue),
            acento: m(a.acento, b.acento),
            en_acento: m(a.en_acento, b.en_acento),
            error: m(a.error, b.error),
        }
    }
}

/// Los de ahora. Las opacidades son las de `Theme.qml`, la shell de Quickshell.
#[derive(Clone, Copy)]
pub struct Tinta {
    base: Base,
    pub claro: bool,
    /// Hyprland pone cristal debajo (hyprglass), así que los rellenos tapan algo distinto.
    pub cristal: bool,
    /// La carátula de lo que suena va de fondo en su aviso.
    pub caratulas: bool,
}

impl std::ops::Deref for Tinta {
    type Target = Base;
    fn deref(&self) -> &Base {
        &self.base
    }
}

impl Tinta {
    fn velo(&self, claro: f32, oscuro: f32) -> Color32 {
        con_alfa(self.texto, if self.claro { claro } else { oscuro })
    }
    /// El texto que acompaña.
    pub fn medio(&self) -> Color32 {
        mezcla(self.texto, self.barra, 0.23)
    }
    pub fn sutil(&self) -> Color32 {
        self.velo(0.07, 0.12)
    }
    /// El relleno de las tarjetas que flotan.
    pub fn flotante(&self) -> Color32 {
        let cuanto = match (self.claro, self.cristal) {
            (true, _) => 0.86,
            (_, true) => 0.65,
            _ => 0.55,
        };
        con_alfa(self.panel, cuanto)
    }
    /// El de los paneles que cuelgan de la barra.
    pub fn colgante(&self) -> Color32 {
        con_alfa(self.panel, if self.claro { 0.92 } else { 0.84 })
    }
    /// Lo principal que se puede pulsar, con el ratón encima.
    pub fn acento_encima(&self) -> Color32 {
        // Se aleja de su texto, para que se lea mejor y nunca peor.
        let hacia = if self.en_acento.intensity() < 0.5 { Color32::WHITE } else { Color32::BLACK };
        mezcla(self.acento, hacia, 0.16)
    }
    /// El relleno de las notificaciones: hay más de una a la vez y dejan ver más lo de detrás.
    pub fn vidrio(&self) -> Color32 {
        let cuanto = match (self.claro, self.cristal) {
            (true, _) => 0.84,
            (_, true) => 0.5,
            _ => 0.55,
        };
        con_alfa(self.panel, cuanto)
    }
    /// El relleno de la barra que flota, y el de la que va pegada al borde.
    pub fn barra_flota(&self) -> Color32 {
        let cuanto = match (self.claro, self.cristal) {
            (true, _) => 0.84,
            (_, true) => 0.3,
            _ => 0.6,
        };
        con_alfa(self.barra, cuanto)
    }
    pub fn barra_pegada(&self) -> Color32 {
        con_alfa(self.barra, if self.claro { 0.88 } else { 0.8 })
    }
    /// El texto de una notificación, y el fondo de lo que se pulsa con el ratón encima y al apretarlo.
    pub fn cuerpo(&self) -> Color32 {
        self.velo(0.88, 0.81)
    }
    pub fn encima(&self) -> Color32 {
        self.velo(0.13, 0.2)
    }
    pub fn apretado(&self) -> Color32 {
        self.velo(0.2, 0.3)
    }
    pub fn filo(&self) -> Color32 {
        con_alfa(self.texto, 0.16)
    }
    /// Lo que separa, y lo que falta por llenar.
    pub fn linea(&self) -> Color32 {
        self.velo(0.16, 0.15)
    }
    pub fn bien(&self) -> Color32 {
        leer(if self.claro { "#15713a" } else { "#4ade80" })
    }
    /// Más suave que `error`.
    pub fn ojo(&self) -> Color32 {
        if self.claro { leer("#8f5a00") } else { mezcla(self.error, self.texto, 0.45) }
    }
    /// Lo que oscurece la pantalla entera.
    pub fn telon(&self) -> Color32 {
        con_alfa(self.barra, if self.claro { 0.72 } else { 0.6 })
    }
}

/// Lo que tarda en cambiar de colores.
const CAMBIO: f64 = 0.7;

pub struct Tema {
    de: Base,
    a: Base,
    desde: f64,
    claro: bool,
    cristal: bool,
    caratulas: bool,
    /// `osd-settings.json` entero: cada pieza mira lo suyo.
    pub ajustes: Value,
}

fn casa() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| "/".into(), PathBuf::from)
}

/// Las carpetas donde se escriben los colores y los ajustes.
pub fn carpetas() -> [PathBuf; 2] {
    [casa().join(".cache/osd-theme"), casa().join(".config")]
}

/// Los colores, los ajustes y a qué horas no molestar.
pub const ARCHIVOS: [&str; 3] = ["colors.json", "osd-settings.json", "osd-dnd.json"];

/// `None` si no está o está a medio escribir.
fn abrir(donde: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(donde).ok()?).ok()
}

impl Tema {
    pub fn nuevo() -> Self {
        let b = Base::default();
        let mut t =
            Self { de: b, a: b, desde: -9.0, claro: false, cristal: false, caratulas: false, ajustes: Value::Null };
        t.releer(-9.0);
        t.de = t.a;
        t
    }

    pub fn releer(&mut self, ahora: f64) {
        let [colores, ajustes] = carpetas();
        if let Some(v) = abrir(&colores.join(ARCHIVOS[0])) {
            self.cambiar(&v, ahora);
        }
        if let Some(v) = abrir(&ajustes.join(ARCHIVOS[1])) {
            self.cristal = v["glass"]["plugin"] == true;
            self.ajustes = v;
        }
    }

    fn cambiar(&mut self, v: &Value, ahora: f64) {
        let a = Base::de(v);
        if a != self.a {
            (self.de, self.a, self.desde) = (self.puestos(ahora), a, ahora);
        }
        self.claro = v["mode"] == "light";
        self.caratulas = v["mediaArt"] == true;
    }

    /// La barra va pegada al borde, y no flotando.
    pub fn pegada(&self) -> bool {
        self.ajustes["bar"]["style"].as_str().is_none_or(|s| s != "float" && s != "islands")
    }

    /// Están cambiando.
    pub fn sigue(&self, ahora: f64) -> bool {
        ahora < self.desde + CAMBIO
    }

    pub fn ahora(&self, ahora: f64) -> Tinta {
        Tinta { base: self.puestos(ahora), claro: self.claro, cristal: self.cristal, caratulas: self.caratulas }
    }

    fn puestos(&self, ahora: f64) -> Base {
        let p = ((ahora - self.desde) / CAMBIO) as f32;
        if p >= 1.0 { self.a } else { Base::entre(self.de, self.a, Curva::Suave.en(p)) }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    #[test]
    fn cambia_poco_a_poco() {
        let b = Base::default();
        let mut t =
            Tema { de: b, a: b, desde: -9.0, claro: false, cristal: false, caratulas: false, ajustes: Value::Null };
        t.cambiar(&json!({"accent": "#ff0000", "mode": "light"}), 1.0);
        assert!(t.sigue(1.1) && t.claro);
        assert_eq!(t.ahora(1.0).acento, Color32::WHITE);
        let medio = t.ahora(1.35).acento;
        assert!(medio.g() > 60 && medio.g() < 200);
        assert_eq!(t.ahora(1.7).acento, Color32::RED);
        assert!(!t.sigue(1.7));
        // Otro cambio a medias sale de donde iba.
        t.cambiar(&json!({}), 1.7);
        let medio = t.ahora(2.0).acento;
        t.cambiar(&json!({"accent": "#ff0000"}), 2.0);
        assert_eq!(t.ahora(2.0).acento, medio);
    }
}

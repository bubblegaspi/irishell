//! El menú de energía: el telón que oscurece la pantalla y, encima, una tarjeta por acción y lo que lleva encendido el
//! equipo. Menos bloquear, todo pide una segunda pulsación. Se cierra solo si no se toca.

use crate::animar::{Animar, Curva, MEDIO};
use crate::entrada::{Entrada, Tecla};
use crate::tema::Tinta;
use crate::zona::{Zona, caja, letra};
use egui::{Align, Color32, Rect, pos2, vec2};

pub struct Accion {
    pub clave: &'static str,
    icono: char,
    nombre: &'static str,
    segura: bool,
    pub orden: &'static str,
}

pub const ACCIONES: [Accion; 5] = [
    Accion {
        clave: "lock",
        icono: '\u{f033e}',
        nombre: "Bloquear",
        segura: false,
        orden: "\"$HOME/.local/bin/lockles\" || hyprlock",
    },
    Accion {
        clave: "logout",
        icono: '\u{f0343}',
        nombre: "Cerrar sesión",
        segura: true,
        orden: "command -v hyprshutdown >/dev/null 2>&1 && hyprshutdown || hyprctl dispatch 'hl.dsp.exit()'",
    },
    Accion { clave: "suspend", icono: '\u{f04b2}', nombre: "Suspender", segura: true, orden: "systemctl suspend" },
    Accion { clave: "reboot", icono: '\u{f0709}', nombre: "Reiniciar", segura: true, orden: "systemctl reboot" },
    Accion { clave: "off", icono: '\u{f0425}', nombre: "Apagar", segura: true, orden: "systemctl poweroff" },
];

/// Lo que se espera la segunda pulsación, y lo que aguanta abierto sin que se toque. En segundos.
const SEGURO: f64 = 3.0;
const PACIENCIA: f64 = 15.0;
/// Al abrirlo aparece todo a la vez, sin moverse. Al cerrarlo desaparece sin más.
const FUNDIDO: f64 = 0.35;

const ANCHO: f32 = 140.0;
const ALTO: f32 = 156.0;
const HUECO: f32 = 16.0;

#[derive(Default)]
pub struct Energia {
    /// El monitor en el que ha salido. Sin él, no se ve.
    pub monitor: Option<String>,
    /// Las tarjetas esperan a que el telón esté puesto: así quedan por encima de él.
    con_telon: bool,
    /// Desde cuándo está apareciendo.
    desde: Option<f64>,
    elegida: usize,
    armada: Option<f64>,
    toque: f64,
    pendiente: Option<&'static Accion>,
    an: Animar,
}

impl Energia {
    pub fn abierta(&self) -> bool {
        self.monitor.is_some()
    }

    /// Las tarjetas ya pueden salir.
    pub fn con_tarjetas(&self) -> bool {
        self.monitor.is_some() && self.con_telon
    }

    pub fn telon_puesto(&mut self) {
        self.con_telon = self.monitor.is_some();
    }

    pub fn abrir(&mut self, monitor: String, ahora: f64) {
        if self.monitor.is_none() {
            *self = Self { monitor: Some(monitor), ..Self::default() };
            self.an.empezar(ahora);
        }
        (self.elegida, self.armada, self.toque) = (0, None, ahora);
    }

    pub fn cerrar(&mut self) {
        (self.monitor, self.armada) = (None, None);
    }

    /// Lo que pasa solo con el tiempo. Devuelve la acción que se ha confirmado, que es para cuando ya no se vea el menú.
    pub fn tic(&mut self, ahora: f64) -> Option<&'static Accion> {
        if self.armada.is_some_and(|a| ahora >= a + SEGURO) {
            self.armada = None;
        }
        if self.abierta() && ahora >= self.toque + PACIENCIA {
            self.cerrar();
        }
        self.pendiente.take()
    }

    /// Cuándo hay que volver a mirar.
    pub fn proximo(&self) -> f64 {
        let nunca = f64::INFINITY;
        let armada = self.armada.map_or(nunca, |a| a + SEGURO);
        let fin = if self.abierta() { self.toque + PACIENCIA } else { nunca };
        armada.min(fin)
    }

    fn elegir(&mut self, i: usize) {
        if i != self.elegida {
            (self.elegida, self.armada) = (i, None);
        }
    }

    fn pulsar(&mut self, i: usize, ahora: f64) {
        self.elegir(i);
        if ACCIONES[i].segura && self.armada.is_none() {
            self.armada = Some(ahora);
            return;
        }
        self.pendiente = Some(&ACCIONES[i]);
        self.cerrar();
    }

    pub fn estado(&self) -> serde_json::Value {
        serde_json::json!({
            "open": self.abierta(),
            "monitor": self.monitor,
            "selected": ACCIONES[self.elegida].clave,
            "armed": self.armada.is_some(),
        })
    }

    fn teclas(&mut self, e: &Entrada, ahora: f64) {
        let n = ACCIONES.len();
        for t in &e.teclas {
            if !self.abierta() {
                return;
            }
            self.toque = ahora;
            match t.cual {
                Tecla::Escape => self.cerrar(),
                Tecla::Derecha => self.elegir((self.elegida + 1) % n),
                Tecla::Izquierda => self.elegir((self.elegida + n - 1) % n),
                // Dejarla pulsada no es la segunda pulsación.
                _ if t.repetida => {}
                Tecla::Aceptar => self.pulsar(self.elegida, ahora),
                Tecla::Letra(c) => {
                    if let Some(i) = c.to_digit(10).map(|d| d as usize).filter(|d| (1..=n).contains(d)) {
                        self.pulsar(i - 1, ahora);
                    }
                }
                _ => {}
            }
        }
    }

    fn raton(&mut self, e: &Entrada, sitios: &[Rect], ahora: f64) {
        if !self.abierta() {
            return;
        }
        let en = |p| sitios.iter().position(|r| r.contains(p));
        // Con el ratón quieto manda el teclado, aunque una tarjeta salga justo debajo.
        if e.movido {
            self.toque = ahora;
            if let Some(i) = e.raton.and_then(en) {
                self.elegir(i);
            }
        }
        for p in &e.clics {
            self.toque = ahora;
            match en(*p) {
                Some(i) => self.pulsar(i, ahora),
                None => self.cerrar(),
            }
        }
    }

    /// Cuánto se ve ya, de 0 a 1. Es lo mismo para el telón y para las tarjetas.
    pub fn fundido(&mut self, ahora: f64) -> f32 {
        let desde = *self.desde.get_or_insert(ahora);
        Curva::Pareja.en(((ahora - desde) / FUNDIDO) as f32)
    }

    /// Devuelve cuándo hace falta otro cuadro, si hace falta, y si el ratón está sobre algo que se pulsa.
    pub fn pintar(&mut self, z: &Zona, t: &Tinta, e: &Entrada, ahora: f64) -> (Option<f64>, bool) {
        let centro = z.todo.center();
        let ancho = ACCIONES.len() as f32 * (ANCHO + HUECO) - HUECO;
        let (x, y) = (centro.x - ancho / 2.0, centro.y - ALTO / 2.0);
        let sitios: Vec<Rect> =
            (0..ACCIONES.len()).map(|i| caja(x + i as f32 * (ANCHO + HUECO), y, ANCHO, ALTO)).collect();
        self.teclas(e, ahora);
        self.raton(e, &sitios, ahora);

        self.an.empezar(ahora);

        let (cuanto, faltan) = encendido();
        let en = |y, alto| caja(0.0, y, z.todo.width(), alto);
        z.texto(en(y - 90.0, 34.0), Align::Center, &cuanto, letra(28.0, t.texto).fuerte());
        z.texto(en(y - 52.0, 18.0), Align::Center, "lleva encendido el equipo", letra(12.0, t.medio()));
        for (i, (a, sitio)) in ACCIONES.iter().zip(&sitios).enumerate() {
            self.tarjeta(z, t, a, i, *sitio);
        }
        let pista = if self.armada.is_some() {
            "Pulsa otra vez para confirmar"
        } else {
            "← →  elegir    ·    Enter  confirmar    ·    Esc  cerrar"
        };
        z.texto(en(y + ALTO + 30.0, 20.0), Align::Center, pista, letra(12.0, t.medio()));

        let seguido = self.an.sigue || self.armada.is_some();
        let encima = self.abierta() && e.raton.is_some_and(|p| sitios.iter().any(|r| r.contains(p)));
        (Some(if seguido { ahora } else { ahora + faltan }), encima)
    }

    fn tarjeta(&mut self, z: &Zona, t: &Tinta, a: &Accion, i: usize, r: Rect) {
        let armada = self.armada.filter(|_| self.elegida == i);
        let elegida = self.elegida == i;
        let sube = self.an.hacia(("sube", i), elegida as u8 as f32, 0.22, Curva::Rebote);
        let crece = self.an.hacia(("crece", i), elegida as u8 as f32, 0.26, Curva::Rebote);
        let e = self.an.si(("elegida", i), elegida, MEDIO);
        let p = self.an.si(("armada", i), armada.is_some(), MEDIO);
        let tono = |quieta: Color32, elegida, armada| quieta.lerp_to_gamma(elegida, e).lerp_to_gamma(armada, p);
        let alfa = crate::color::con_alfa;

        let r = r.translate(vec2(0.0, -6.0 * sube));
        let relleno = tono(t.flotante(), alfa(t.acento, 0.22), alfa(t.error, 0.32));
        z.superficie(r, 26.0, relleno, tono(t.filo(), alfa(t.acento, 0.75), t.error));

        let disco = pos2(r.center().x, r.top() + 24.0 + 34.0);
        z.circulo(disco, 34.0, tono(t.sutil(), t.acento, alfa(t.error, 0.25)));
        z.icono_escalado(disco, a.icono, 32.0, tono(t.texto, t.en_acento, t.texto), 1.0 + 0.08 * crece, crece == 1.0);
        if let Some(desde) = armada {
            let queda = 1.0 - ((self.an.ahora - desde) / SEGURO).clamp(0.0, 1.0) as f32;
            z.opaca(p).arco(disco, 37.5, 3.0, queda, t.error);
        }
        let texto = if armada.is_some() { "¿Seguro?" } else { a.nombre };
        z.texto(caja(r.left(), r.top() + 106.0, ANCHO, 20.0), Align::Center, texto, letra(13.0, t.texto).fuerte());
    }
}

/// Lo que lleva encendido el equipo, y los segundos que faltan para que cambie.
fn encendido() -> (String, f64) {
    let s = std::fs::read_to_string("/proc/uptime").unwrap_or_default();
    let s: f64 = s.split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    (duracion(s as u64), 60.0 - s % 60.0)
}

fn duracion(s: u64) -> String {
    let (d, h, m) = (s / 86400, s / 3600 % 24, s / 60 % 60);
    match (d, h) {
        (0, 0) => format!("{m} min"),
        (0, _) => format!("{h} h {m} min"),
        (1, _) => format!("1 día {h} h"),
        _ => format!("{d} días {h} h"),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::entrada::Pulsada;

    fn con(cual: Tecla, repetida: bool) -> Entrada {
        Entrada { teclas: vec![Pulsada { cual, repetida, ..Default::default() }], ..Default::default() }
    }

    fn abierto() -> Energia {
        let mut m = Energia::default();
        m.abrir("DP-3".into(), 10.0);
        m
    }

    #[test]
    fn apagar_pide_dos_pulsaciones() {
        let mut m = abierto();
        m.teclas(&con(Tecla::Izquierda, false), 10.0);
        m.teclas(&con(Tecla::Aceptar, false), 11.0);
        assert!(m.abierta() && m.armada.is_some());
        // Dejarla pulsada no cuenta.
        m.teclas(&con(Tecla::Aceptar, true), 11.5);
        assert!(m.abierta());
        m.teclas(&con(Tecla::Aceptar, false), 12.0);
        assert!(!m.abierta());
        assert_eq!(m.tic(12.0).map(|a| a.clave), Some("off"));
        assert!(m.tic(13.0).is_none(), "una sola vez");
    }

    #[test]
    fn la_primera_pulsacion_caduca() {
        let mut m = abierto();
        m.teclas(&con(Tecla::Letra('5'), false), 10.0);
        assert_eq!(m.proximo(), 13.0);
        assert!(m.tic(13.0).is_none() && m.armada.is_none());
        m.teclas(&con(Tecla::Letra('5'), false), 13.5);
        assert!(m.abierta());
        // Ni cuenta para otra.
        m.teclas(&con(Tecla::Letra('4'), false), 14.0);
        assert!(m.abierta() && m.elegida == 3);
    }

    #[test]
    fn bloquear_va_a_la_primera() {
        let mut m = abierto();
        m.teclas(&con(Tecla::Aceptar, false), 10.0);
        assert_eq!(m.tic(10.5).map(|a| a.clave), Some("lock"));
    }

    #[test]
    fn se_cierra_solo_y_sin_hacer_nada() {
        let mut m = abierto();
        m.teclas(&con(Tecla::Derecha, false), 20.0);
        assert!(m.tic(25.0).is_none() && m.abierta());
        assert!(m.tic(35.0).is_none() && !m.abierta());
        assert!(m.tic(36.0).is_none() && m.monitor.is_none() && m.proximo() == f64::INFINITY);
    }

    #[test]
    fn el_raton_solo_elige_si_se_mueve() {
        let mut m = abierto();
        let sitios = [caja(0.0, 0.0, 10.0, 10.0), caja(20.0, 0.0, 10.0, 10.0)];
        let mut e = Entrada { raton: Some(pos2(25.0, 5.0)), ..Default::default() };
        m.raton(&e, &sitios, 11.0);
        assert_eq!(m.elegida, 0);
        e.movido = true;
        m.raton(&e, &sitios, 11.0);
        assert_eq!(m.elegida, 1);
        // Un clic fuera lo cierra.
        e.clics.push(pos2(15.0, 5.0));
        m.raton(&e, &sitios, 11.0);
        assert!(!m.abierta() && m.pendiente.is_none());
    }

    #[test]
    fn aparece_poco_a_poco() {
        let mut m = abierto();
        assert_eq!(m.fundido(10.0), 0.0);
        let medio = m.fundido(10.0 + FUNDIDO / 2.0);
        assert!((medio - 0.5).abs() < 0.01);
        assert_eq!(m.fundido(11.0), 1.0);
        // Volver a abrirlo empieza otra vez.
        m.cerrar();
        m.abrir("DP-3".into(), 12.0);
        assert_eq!(m.fundido(12.0), 0.0);
    }

    #[test]
    fn dice_lo_que_lleva_encendido() {
        let v = [59, 3700, 90000, 200000].map(duracion);
        assert_eq!(v, ["0 min", "1 h 1 min", "1 día 1 h", "2 días 7 h"]);
    }
}

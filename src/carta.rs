//! La tarjeta de los avisos: entra, sale, cambia de tamaño y se convierte en otra. Lo de dentro es de `estilos.rs`.

use crate::animar::{Curva, MEDIO, Paso};
use crate::aviso::{Aviso, Cola, Sitio};
use crate::color::{con_alfa, entre};
use crate::entrada::Entrada;
use crate::espectro::Espectro;
use crate::estilos::{Cara, Medida, Vista};
use crate::fotos::Fotos;
use crate::tema::Tinta;
use crate::zona::{Zona, caja, cubrir};
use egui::epaint::RectShape;
use egui::{Color32, Rect, Stroke, StrokeKind, Vec2, vec2};

/// La ventana: la tarjeta más grande, lo que Claude dibuja encima y sitio para la sombra.
pub const ANCHO: u32 = 440 + 2 * 24;
pub const ALTO: u32 = 134 + 24;
/// Hasta el borde de la pantalla.
const HUECO: f32 = 12.0;
/// Lo que se esconde de más por abajo, por lo que asoma encima.
const MAS: f32 = 32.0;

const ENTRAR: f32 = 0.42;
const SALIR: f32 = 0.32;
/// Un aviso se convierte en otro: el viejo se va deprisa mientras llega el nuevo y la tarjeta cambia de forma.
const CAMBIO: f64 = 0.42;
const LLEGA: f32 = 0.3;
const SE_VA: f32 = 0.19;

struct Vieja {
    cara: Cara,
    /// Se queda como estaba.
    vida: f32,
    medida: Vec2,
}

pub struct Carta {
    pub cola: Cola,
    /// Donde ha salido. Sin él, no hay nada que ver.
    pub monitor: Option<String>,
    cara: Option<Cara>,
    vieja: Option<Vieja>,
    cambio: f64,
    /// Entra en cuanto se pinte por primera vez: abrir la ventana tarda un poco.
    entra: bool,
    /// Cuándo acaba de salir.
    fuera: f64,
    /// De escondida (0) a en su sitio (1), y lo mismo con el tamaño y la opacidad.
    viene: Paso,
    crece: Paso,
    visto: Paso,
    ancho: Paso,
    alto: Paso,
    redondeo: Paso,
    cabeza: Paso,
    encima: Paso,
    /// La última carátula que ha ido de fondo.
    fondo: Option<String>,
    con_fondo: Paso,
    /// Por dónde se puede pulsar.
    pub pulsable: Option<Rect>,
    /// La salida y el último volumen que se han visto, para saber si el siguiente sube o baja.
    volumen: Option<(String, i32)>,
}

impl Default for Carta {
    fn default() -> Self {
        let cero = Paso::fijo(0.0);
        Self {
            cola: Cola::default(),
            monitor: None,
            cara: None,
            vieja: None,
            cambio: f64::NEG_INFINITY,
            entra: false,
            fuera: 0.0,
            viene: cero,
            crece: Paso::fijo(0.94),
            visto: cero,
            ancho: cero,
            alto: cero,
            redondeo: cero,
            cabeza: cero,
            encima: cero,
            fondo: None,
            con_fondo: cero,
            pulsable: None,
            volumen: None,
        }
    }
}

/// Lo que sale de pintar un cuadro.
pub struct Pintada {
    pub sigue: bool,
    pub encima: bool,
    pub pulsada: Option<Aviso>,
}

impl Carta {
    /// `true` si hay que volver a pintar.
    pub fn llega(&mut self, a: Aviso, monitor: impl FnOnce() -> Option<String>, ahora: f64) -> bool {
        if self.monitor.is_none() {
            self.monitor = monitor();
        }
        let estaba = self.cola.puesto;
        self.monitor.is_some() && self.cola.llega(a, ahora) && self.presentar(estaba, ahora)
    }

    fn presentar(&mut self, estaba: bool, ahora: f64) -> bool {
        let Some(a) = self.cola.actual.clone() else { return false };
        let fresco = !estaba || self.cara.as_ref().is_none_or(|c| !a.mismo(&c.a));
        match self.cara.take() {
            Some(cara) if estaba && fresco => {
                let medida = vec2(self.ancho.en(ahora), self.alto.en(ahora));
                self.vieja = Some(Vieja { vida: cara.vida(ahora), cara, medida });
                self.cambio = ahora;
                self.cara = Some(Cara::nueva(a, ahora));
            }
            Some(mut cara) if cara.a.estilo == a.estilo => {
                cara.poner(a, fresco, ahora);
                self.cara = Some(cara);
            }
            _ => self.cara = Some(Cara::nueva(a, ahora)),
        }
        if let Some(cara) = &mut self.cara {
            // Una cara recién hecha no sabe de dónde viene; la que ya estaba, sí.
            if let Some((salida, pct)) = self.volumen.as_ref().filter(|_| fresco) {
                cara.viene_de(salida, *pct, ahora);
            }
            self.volumen = cara.volumen().or(self.volumen.take());
        }
        if !estaba {
            (self.vieja, self.cambio, self.entra) = (None, f64::NEG_INFINITY, true);
        }
        true
    }

    fn salir(&mut self, ahora: f64) {
        // Si no llegó a pintarse no hay nada que esconder.
        self.fuera = if self.entra { ahora } else { ahora + SALIR as f64 };
        self.entra = false;
        self.pulsable = None;
        self.viene.ir(0.0, ahora, SALIR, Curva::Llegar);
        self.crece.ir(0.94, ahora, SALIR, Curva::Salir);
        self.visto.ir(0.0, ahora, SALIR, Curva::Salir);
    }

    /// Se ha quedado sin monitor.
    pub fn perder(&mut self) {
        self.cola.quitar();
        self.salir(0.0);
        self.monitor = None;
    }

    pub fn proximo(&self) -> f64 {
        let fuera = if self.monitor.is_some() && !self.cola.puesto { self.fuera } else { f64::INFINITY };
        self.cola.proximo().min(fuera)
    }

    /// `true` si hay que volver a pintar.
    pub fn tic(&mut self, ahora: f64) -> bool {
        if self.cola.tic(ahora) {
            if self.cola.puesto {
                return self.presentar(true, ahora);
            }
            self.salir(ahora);
            return true;
        }
        if self.monitor.is_some() && !self.cola.puesto && ahora >= self.fuera {
            self.monitor = None;
        }
        false
    }

    /// Dónde va la ventana.
    pub fn sitio(&self) -> Sitio {
        self.cola.actual.as_ref().map(|a| a.sitio).unwrap_or_default()
    }

    /// Hay que medir lo que suena.
    pub fn oye(&self) -> bool {
        self.monitor.is_some() && self.cara.as_ref().is_some_and(Cara::oye)
    }

    /// La imagen que le hace falta.
    pub fn foto(&self) -> Option<&str> {
        self.monitor.as_ref()?;
        self.cara.as_ref()?.a.foto.as_deref()
    }

    pub fn pintar(
        &mut self,
        z: &Zona,
        t: &Tinta,
        entrada: &Entrada,
        (fotos, espectro, con_color): (&Fotos, &Espectro, bool),
        ahora: f64,
    ) -> Pintada {
        let mut sale = Pintada { sigue: false, encima: false, pulsada: None };
        let Some(mut cara) = self.cara.take() else { return sale };
        let primera = std::mem::take(&mut self.entra);
        if primera {
            cara.estrenar(ahora);
            self.viene.ir(1.0, ahora, ENTRAR, Curva::Pasarse(1.1));
            self.crece.ir(1.0, ahora, ENTRAR, Curva::Salir);
            self.visto.ir(1.0, ahora, MEDIO, Curva::Salir);
        }
        let cambia = ahora < self.cambio + CAMBIO;

        // La carátula de fondo.
        let suya = cara.a.foto.as_ref().filter(|_| t.caratulas && cara.a.estilo == crate::aviso::Estilo::Musica);
        if let Some(f) = suya {
            self.fondo = Some(f.clone());
        }
        let fondo = self.fondo.clone().and_then(|f| fotos.ver(&f));
        let hay = suya.is_some() && fondo.is_some();
        self.con_fondo.ir(hay as u8 as f32, ahora, MEDIO, Curva::Salir);
        let con_fondo = self.con_fondo.en(ahora);

        let base = Vista {
            z,
            t,
            c: &cara,
            ahora,
            vida: 0.0,
            tono: Color32::PLACEHOLDER,
            fotos,
            espectro,
            con_fondo: con_fondo > 0.5,
            con_color,
        };
        let vista = base.con(z, &cara, cara.vida(ahora));
        let m = vista.medir();
        self.medir(&m, primera, cambia, ahora);
        let (w, h) = (self.ancho.en(ahora), self.alto.en(ahora));
        let redondeo = self.redondeo.en(ahora).min(h / 2.0);
        let Sitio { arriba, lado } = self.sitio();
        let en = |w: f32, h: f32, viene: f32| {
            let x = match lado {
                -1 => HUECO,
                0 => (z.todo.width() - w) / 2.0,
                _ => z.todo.width() - w - HUECO,
            };
            let y = if arriba {
                -h + (h + HUECO + self.cabeza.en(ahora)) * viene
            } else {
                z.todo.height() + MAS - (h + HUECO + MAS) * viene
            };
            caja(x, y, w, h)
        };
        let r = en(w, h, self.viene.en(ahora));
        self.pulsable = (self.cola.puesto && cara.a.pulsable).then(|| en(m.ancho, m.alto, 1.0));

        sale.encima = self.pulsable.is_some() && entrada.raton.is_some_and(|p| r.contains(p));
        self.encima.ir(sale.encima as u8 as f32, ahora, 0.1, Curva::Salir);
        let alerta = cara.a.nivel != crate::aviso::Nivel::Normal;
        let filo = if alerta { m.filo } else { entre(m.filo, t.tenue, self.encima.en(ahora)) };

        // Desde aquí, todo se mide desde la esquina de la tarjeta.
        let zt = z
            .movida(vista.temblor())
            .escalada(r.center(), self.crece.en(ahora))
            .movida(r.min.to_vec2())
            .opaca(self.visto.en(ahora));
        let entera = Rect::from_min_size(egui::Pos2::ZERO, r.size());
        if !t.cristal {
            zt.sombra(entera, redondeo, 1.0);
        }
        let relleno = entre(t.aviso(), con_alfa(t.panel, 0.4), con_fondo);
        zt.poner(RectShape::new(entera, redondeo, relleno, Stroke::new(m.grosor, filo), StrokeKind::Inside));
        if let Some(f) = fondo.filter(|_| con_fondo > 0.0) {
            let (dentro, redondeo) = (entera.shrink(m.grosor), redondeo - m.grosor);
            let trozo = cubrir(f.nitida.aspect_ratio(), w / h);
            if let Some(b) = &f.borrosa {
                zt.imagen(dentro, redondeo, b.id(), trozo, 0.55 * con_fondo);
            }
            zt.rect(dentro, redondeo, con_alfa(t.panel, 0.22 * con_fondo));
        }
        zt.brillo(entera, redondeo, relleno, filo);

        if let Some(v) = &self.vieja {
            let p = Curva::Salir.en((ahora - self.cambio) as f32 / SE_VA);
            if p < 1.0 {
                let suya = Rect::from_center_size(entera.center(), v.medida);
                empanar(&zt, suya, p, |z| {
                    base.con(z, &v.cara, v.vida).pintar(Rect::from_min_size(egui::Pos2::ZERO, v.medida), redondeo)
                });
            }
        }
        // Mientras cambia de forma, cada uno conserva su medida.
        let mide = if cambia { vec2(m.ancho, m.alto) } else { r.size() };
        let suya = Rect::from_center_size(entera.center(), mide);
        let p = if cambia { 1.0 - Curva::Salir.en((ahora - self.cambio) as f32 / LLEGA) } else { 0.0 };
        empanar(&zt, suya, p, |z| {
            base.con(z, &cara, cara.vida(ahora)).pintar(Rect::from_min_size(egui::Pos2::ZERO, mide), redondeo)
        });

        let pasos = [&self.viene, &self.crece, &self.visto, &self.ancho, &self.alto, &self.redondeo, &self.cabeza];
        sale.sigue = cambia
            || pasos.iter().any(|p| p.sigue(ahora))
            || self.encima.sigue(ahora)
            || self.con_fondo.sigue(ahora)
            || cara.sigue(ahora)
            || cara.a.foto.as_deref().and_then(|f| fotos.ver(f)).is_some_and(|f| ahora < f.desde + 0.4);
        self.cara = Some(cara);
        if !cambia {
            self.vieja = None;
        }
        if self.pulsable.is_some() && entrada.clics.iter().any(|c| r.contains(*c)) {
            sale.pulsada = self.cola.actual.clone();
            self.cola.quitar();
            self.salir(ahora);
            sale.sigue = true;
        }
        sale
    }

    /// Las medidas van hacia las del aviso; si acaba de salir, ya las tiene.
    fn medir(&mut self, m: &Medida, primera: bool, cambia: bool, ahora: f64) {
        let quien = [(&mut self.ancho, m.ancho), (&mut self.alto, m.alto)];
        let (dura, curva) = if cambia { (0.38, Curva::Pasarse(0.9)) } else { (0.1, Curva::Salir) };
        for (p, a) in quien {
            if primera {
                *p = Paso::fijo(a);
            }
            p.ir(a, ahora, dura, curva);
        }
        for (p, a, dura, curva) in
            [(&mut self.redondeo, m.redondeo, dura, curva), (&mut self.cabeza, m.cabeza, LLEGA, Curva::Salir)]
        {
            if !cambia {
                *p = Paso::fijo(a);
            }
            p.ir(a, ahora, dura, curva);
        }
    }
}

impl Tinta {
    /// El relleno de los avisos.
    fn aviso(&self) -> Color32 {
        con_alfa(
            self.panel,
            if self.claro {
                0.86
            } else if self.cristal {
                0.65
            } else {
                0.55
            },
        )
    }
}

/// Dibuja algo en su caja; cuanto más cerca de 1, más transparente, pequeño y borroso. Lo borroso son varias copias
/// alrededor: dura tan poco que no se distingue de un desenfoque.
fn empanar(z: &Zona, r: Rect, cuanto: f32, pintar: impl Fn(&Zona)) {
    let z = z.escalada(r.center(), 1.0 - 0.1 * cuanto).movida(r.min.to_vec2());
    if cuanto <= 0.0 {
        return pintar(&z);
    }
    const COPIAS: usize = 12;
    // Todas juntas tapan lo mismo que una sola. Al final las de alrededor se apagan antes: si no, engordan las letras.
    let queda = cuanto.powf(1.0 / (COPIAS + 1) as f32);
    let cada = (1.0 - queda) * (cuanto * 3.0).min(1.0);
    pintar(&z.opaca(1.0 - cuanto / (1.0 - cada).powi(COPIAS as i32)));
    let cada = z.opaca(cada);
    for i in 0..COPIAS {
        let lejos = 9.0 * cuanto * if i % 2 == 0 { 1.0 } else { 0.55 };
        pintar(&cada.movida(lejos * Vec2::angled(std::f32::consts::TAU * i as f32 / COPIAS as f32)));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn a(id: &str) -> Aviso {
        Aviso::leer(&format!("{{\"id\": \"{id}\", \"text\": \"x\", \"timeout\": 1000}}"), None).unwrap()
    }

    #[test]
    fn sale_y_se_va_aunque_no_se_pinte() {
        let mut c = Carta::default();
        assert!(!c.llega(a("a"), || None, 0.0) && c.proximo() == f64::INFINITY);
        assert!(c.llega(a("a"), || Some("DP-3".into()), 0.0));
        assert_eq!(c.proximo(), 1.0);
        assert!(c.tic(1.0) && c.proximo() == 1.0);
        c.tic(1.0);
        assert!(c.monitor.is_none() && c.proximo() == f64::INFINITY);
    }

    /// Todos los estilos, grandes y pequeños, convirtiéndose unos en otros y con valores que no deberían llegar.
    #[test]
    fn ninguno_se_cae() {
        const ESTILOS: [&str; 14] = [
            "",
            "volume",
            "brightness",
            "timer",
            "media",
            "temp",
            "load",
            "battery",
            "capture",
            "locks",
            "download",
            "claude",
            "toggle",
            "theme",
        ];
        const RAROS: [&str; 5] = [
            r#""value": 0.4, "hist": [0.5, 0.9, 0.7], "limit": 0.8, "len": 90, "at": 30, "open": "/tmp", "ext": "PDF""#,
            r#""value": 7, "level": "critical", "hist": [], "len": 0, "pixels": ["XXe.", "", "ñX"], "timeout": 0"#,
            r#""value": -3, "level": "warning", "hist": [1, 1], "num": -40, "colors": ["x"], "muted": true, "subtitle": "b""#,
            r#""value": 1.5, "hist": [0], "limit": -1, "at": 99, "len": 5, "playing": false, "subtitle": "bbbbbbbbbbbbb""#,
            r#""value": null, "subtitle": "", "ask": true, "pixels": ["XX"], "icon": """#,
        ];
        let ctx = egui::Context::default();
        crate::zona::letras(&ctx);
        let (manda, _recibe) = calloop::channel::channel();
        let (fotos, espectro) = (Fotos::nuevas(crate::fotos::Clase::Caratulas, manda), Espectro::default());
        let tinta = crate::tema::Tema::nuevo().ahora(0.0);
        let todo = Rect::from_min_size(egui::Pos2::ZERO, vec2(ANCHO as f32, ALTO as f32));
        let (mut carta, mut ahora, mut n) = (Carta::default(), 0.0, 0);
        for (i, raro) in RAROS.iter().cycle().take(20).enumerate() {
            for (j, estilo) in ESTILOS.iter().enumerate() {
                n += 1;
                let crudo = format!(r#"{{"id": "{n}", "text": "aviso", "icon": "x", "style": "{estilo}", {raro}}}"#);
                let mut a = Aviso::leer(&crudo, None).unwrap();
                (a.mini, a.sitio.arriba) = ((i + j) % 3 == 0, i % 4 == 0);
                carta.llega(a, || Some("DP-3".into()), ahora);
                for _ in 0..6 {
                    ahora += 0.13;
                    carta.tic(ahora);
                    let mut c = ctx.run_ui(egui::RawInput { screen_rect: Some(todo), ..Default::default() }, |ui| {
                        let p = ui.ctx().layer_painter(egui::LayerId::background());
                        let z = Zona { todo, p, tf: egui::emath::TSTransform::IDENTITY };
                        carta.pintar(&z, &tinta, &Entrada::default(), (&fotos, &espectro, true), ahora);
                    });
                    c.textures_delta.clear();
                }
            }
        }
        assert!(n == 280 && carta.cola.puesto);
    }

    #[test]
    fn el_monitor_no_cambia_a_medias() {
        let mut c = Carta::default();
        c.llega(a("a"), || Some("DP-3".into()), 0.0);
        c.llega(a("a"), || Some("DP-1".into()), 0.5);
        assert_eq!(c.monitor.as_deref(), Some("DP-3"));
        c.perder();
        c.tic(0.6);
        assert!(c.monitor.is_none());
        c.llega(a("a"), || Some("DP-1".into()), 0.7);
        assert_eq!(c.monitor.as_deref(), Some("DP-1"));
    }
}

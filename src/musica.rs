//! La tarjeta de la música: la carátula, la canción, lo que suena en una onda que también es la barra de avance, y los mandos.

use crate::animar::{Curva, Paso};
use crate::color::{con_alfa, entre, legible, mezcla};
use crate::espectro::BARRAS;
use crate::reloj::ms;
use crate::tarjeta::Pinta;
use crate::zona::{Peso, Zona, caja, cubrir, letra};
use egui::{Align, Color32, Rect, pos2, vec2};
use serde_json::json;

pub const MIDE: [f32; 2] = [460.0, 290.0];
const MARGEN: f32 = 22.0;
/// Lo que se cree que la canción está donde se ha soltado, hasta que se diga dónde está de verdad.
const SOLTADO: f64 = 0.8;
/// Lo que tarda una carátula en tapar a la otra, y lo que se espera a la nueva antes de quitar la vieja.
const FUNDE: f64 = 0.32;
const PACIENCIA: f64 = 1.5;

/// Un texto que al cambiar se apaga y vuelve a encenderse.
#[derive(Default)]
struct Cambia {
    visto: Option<String>,
    antes: String,
    desde: f64,
}

impl Cambia {
    /// El que toca, cuánto se ve y si sigue cambiando.
    fn en(&mut self, s: &str, ahora: f64) -> (String, f32, bool) {
        match &self.visto {
            None => (self.visto, self.desde) = (Some(s.to_owned()), f64::NEG_INFINITY),
            Some(v) if v != s => {
                self.antes = self.visto.replace(s.to_owned()).unwrap_or_default();
                self.desde = ahora;
            }
            _ => {}
        }
        let t = (ahora - self.desde) as f32;
        if t < 0.11 {
            return (self.antes.clone(), 1.0 - Curva::Salir.en(t / 0.11), true);
        }
        (s.to_owned(), Curva::Pareja.en((t - 0.11) / 0.22), t < 0.33)
    }
}

#[derive(Default)]
pub struct Musica {
    titulo: Cambia,
    artista: Cambia,
    /// La carátula de ahora, la que tapa, y desde cuándo.
    arte: Option<String>,
    tapa: Option<String>,
    cambio: f64,
    /// El color más vivo de la que se ve.
    viva: Option<[f32; 3]>,
    /// Por dónde iba en el cuadro anterior, y lo que le falta por recorrer al color tras un salto.
    iba: Option<f32>,
    salto: Option<Paso>,
    /// Por dónde se está arrastrando.
    arrastra: Option<f32>,
    /// Dónde se ha soltado, qué decía entonces y hasta cuándo se cree.
    soltado: Option<(f32, f64, f64)>,
}

fn duracion(s: f64) -> String {
    let s = if s.is_finite() { s.max(0.0) as u64 } else { 0 };
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// Lo que se lee encima de ese color.
fn encima_de(c: Color32) -> Color32 {
    let lineal = |v: u8| (v as f32 / 255.0).powf(2.2);
    let luz = 0.21 * lineal(c.r()) + 0.72 * lineal(c.g()) + 0.07 * lineal(c.b());
    if luz < 0.2 { Color32::WHITE } else { Color32::from_rgb(0x0c, 0x0c, 0x0e) }
}

impl Musica {
    pub fn agarra(&self) -> bool {
        self.arrastra.is_some()
    }

    /// `reloj`: los milisegundos que lleva abierta.
    pub fn pintar(&mut self, p: &mut Pinta, r: Rect, reloj: f32) {
        let c = p.c;
        let (z, t, d, ahora) = (c.z, c.t, c.d, c.ahora);
        let m = d.de("media");
        let s = |k: &str| m[k].as_str().unwrap_or("");
        let suena = m["playing"] == true && d.hay("media");
        // Cada parte entra a su hora.
        let parte = |espera: f32, dura: f32| 1.0 - (1.0 - ((reloj - espera) / dura).clamp(0.0, 1.0)).powi(4);
        p.an.sigue |= reloj < 1000.0;

        let arte = s("art");
        // Mientras llega la carátula nueva se queda el color de la vieja.
        let espera = self.arte.is_some() && !arte.is_empty() && ahora < self.cambio + PACIENCIA;
        let nueva = c.fotos.ver(arte);
        if nueva.is_some() || (self.arte.as_deref() == Some(arte) && !espera) {
            self.viva = nueva.and_then(|f| f.viva);
        }
        let viva = self.viva.filter(|_| d.ajustes["media"]["coverColors"] != false);
        let acento = p.an.color("acento", viva.map_or(t.acento, |v| legible(v, t.claro)), 0.5);
        let (en_acento, acento_encima) = match viva {
            None => (t.en_acento, t.acento_encima()),
            Some(_) => {
                let hacia = if t.claro { Color32::BLACK } else { Color32::WHITE };
                (encima_de(acento), mezcla(acento, hacia, 0.14))
            }
        };

        z.superficie(r, 26.0, t.flotante(), t.filo());
        let tinte = p.an.hacia("tinte", viva.is_some() as u8 as f32, 0.5, Curva::Salir);
        if tinte > 0.0 {
            z.velo(r.shrink(1.0), 25.0, |y| con_alfa(acento, tinte * (0.16 - 0.14 * (y / 0.75).min(1.0))));
        }

        // La carátula, la canción y quién la toca.
        let entra = parte(40.0, 380.0);
        let hueco = caja(r.left() + MARGEN, r.top() + MARGEN, 64.0, 64.0);
        let e = p.an.hacia("pausa", if suena { 1.0 } else { 0.94 }, 0.32, Curva::Llegar);
        let zc = z.opaca(entra).movida(vec2(0.0, (1.0 - entra) * 12.0)).escalada(hueco.center(), e);
        zc.rect(hueco, 14.0, t.sutil());
        self.caratula(p, &zc, hueco, arte);

        let entra = parte(110.0, 380.0);
        let zt = z.opaca(entra).movida(vec2(0.0, (1.0 - entra) * 12.0));
        let (x, ancho) = (r.left() + MARGEN + 80.0, r.width() - 2.0 * MARGEN - 80.0);
        let (titulo, se_ve, a) = self.titulo.en(s("title"), ahora);
        let (artista, se_ve_el, b) = self.artista.en(s("artist"), ahora);
        p.an.sigue |= a || b;
        // Uno largo se hace más pequeño antes de cortarse.
        let l = letra(21.0, t.texto).de(Peso::Grueso);
        let mide = (20.4 * (ancho - 4.0) / z.mide(&titulo, l).max(1.0)).floor().clamp(16.0, 21.0);
        let (alto, bajo) = ((mide * 1.21).ceil(), if artista.is_empty() { 0.0 } else { 20.0 });
        let y = r.top() + MARGEN + 32.0 - (alto + bajo) / 2.0;
        zt.opaca(se_ve).texto(caja(x, y, ancho, alto), Align::Min, &titulo, letra(mide, t.texto).de(Peso::Grueso));
        zt.opaca(se_ve_el).texto(caja(x, y + alto + 3.0, ancho, 17.0), Align::Min, &artista, letra(14.0, t.cuerpo()));

        self.onda(p, r, &parte, (acento, en_acento), suena);
        mandos(p, r, &parte, (acento, acento_encima, en_acento), suena);
        let largo = m["len"].as_f64().unwrap_or(0.0);
        if largo > 0.0 {
            let en = caja(r.left(), r.bottom() - 53.0, r.width() - MARGEN, 16.0);
            z.opaca(parte(530.0, 300.0)).cifras(en, Align::Max, &duracion(largo), letra(12.0, t.cuerpo()));
        }
    }

    fn caratula(&mut self, p: &mut Pinta, z: &Zona, r: Rect, arte: &str) {
        let (c, ahora) = (p.c, p.c.ahora);
        if self.arte.as_deref() != Some(arte) {
            self.tapa = self.arte.replace(arte.to_owned());
            self.cambio = if self.tapa.is_some() { ahora } else { f64::NEG_INFINITY };
        }
        let foto = c.fotos.ver(arte);
        let desde = foto.map_or(f64::INFINITY, |f| f.desde.max(self.cambio));
        let sale = Curva::Pareja.en(((ahora - desde) / FUNDE) as f32);
        let espera = self.tapa.is_some() && !arte.is_empty() && ahora < self.cambio + PACIENCIA;
        if foto.is_some() {
            p.an.sigue |= sale < 1.0;
        } else if espera {
            p.no_mas_tarde(self.cambio + PACIENCIA);
        }
        if sale >= 1.0 || (foto.is_none() && !espera) {
            self.tapa = None;
        }
        let vieja = self.tapa.as_ref().and_then(|a| c.fotos.ver(a));
        if sale < 1.0 && vieja.is_none() {
            z.opaca(1.0 - sale).icono(r, '\u{f075a}', 28.0, c.t.tenue);
        }
        for (f, a) in [(vieja, 1.0), (foto, sale)] {
            if let Some(f) = f.filter(|_| a > 0.0) {
                let [w, h] = f.nitida.resolution();
                z.imagen(r, 14.0, f.nitida.id(), cubrir(w as f32 / h.max(1) as f32, 1.0), a);
            }
        }
    }

    /// Por dónde va, de 0 a 1. Sigue al ratón si se arrastra.
    fn avance(&mut self, p: &mut Pinta, franja: Rect, suena: bool) -> f32 {
        let (c, ahora) = (p.c, p.c.ahora);
        let m = c.d.de("media");
        let n = |k: &str| m[k].as_f64().unwrap_or(0.0);
        let (largo, dicho) = (n("len"), n("at"));
        if largo <= 0.0 {
            self.arrastra = None;
            return 1.0;
        }
        let en = |x: f32| ((x - franja.left()) / franja.width()).clamp(0.0, 1.0);
        if m["seek"] == true {
            let agarrado = c.e.abajo.filter(|a| franja.contains(*a));
            if let Some((_, b)) = c.e.sueltas.iter().rfind(|(a, _)| franja.contains(*a)) {
                self.arrastra = None;
                let va = en(b.x);
                self.soltado = Some((va, dicho, ahora + SOLTADO));
                p.decir(json!({"do": "seek", "to": va as f64 * largo}));
            } else if agarrado.is_some() {
                self.arrastra = c.e.raton.map(|m| en(m.x)).or(self.arrastra);
            } else {
                self.arrastra = None;
            }
        }
        if let Some(a) = self.arrastra {
            return a;
        }
        self.soltado = self.soltado.filter(|s| s.1 == dicho && ahora < s.2);
        if let Some(s) = self.soltado {
            p.no_mas_tarde(s.2);
            return s.0;
        }
        let pasado = if suena { (ms() - dicho).max(0.0) / 1000.0 } else { 0.0 };
        ((n("pos") + pasado) / largo).clamp(0.0, 1.0) as f32
    }

    fn onda(
        &mut self,
        p: &mut Pinta,
        r: Rect,
        parte: &dyn Fn(f32, f32) -> f32,
        (acento, en_acento): (Color32, Color32),
        suena: bool,
    ) {
        let c = p.c;
        let (z, t, ahora) = (c.z, c.t, c.ahora);
        let franja = caja(r.left() + MARGEN, r.top() + 98.0, r.width() - 2.0 * MARGEN, 112.0);
        let largo = c.d.de("media")["len"].as_f64().unwrap_or(0.0);
        let va = self.avance(p, franja, suena);
        // Tras un salto (otra canción, otro sitio), el color se desliza hasta donde toca.
        let quieto = self.arrastra.is_some() || self.soltado.is_some();
        let falta = self.salto.map_or(0.0, |s| s.en(ahora));
        if let Some(iba) = self.iba.filter(|iba| (iba - va).abs() >= 0.01 && !quieto) {
            let mut s = Paso::fijo(iba + falta - va);
            s.ir(0.0, ahora, 0.28, Curva::Salir);
            self.salto = Some(s);
        }
        self.salto = self.salto.filter(|s| s.sigue(ahora) && !quieto);
        self.iba = Some(va);
        let cabeza = va + self.salto.map_or(0.0, |s| s.en(ahora));
        p.an.sigue |= self.salto.is_some() || (suena && c.espectro.sigue(ahora));
        if suena {
            p.no_mas_tarde(ahora + 0.25);
        }

        // Al pararse, las barras se posan.
        let viva = p.an.hacia("suena", suena as u8 as f32, 0.32, Curva::Salir);
        let (fria, tibia) = (con_alfa(t.texto, 0.36), con_alfa(acento, 0.78));
        let caliente = mezcla(acento, Color32::WHITE, 0.22);
        let (cada, medio) = (franja.width() / BARRAS as f32, franja.top() + 24.0 + 42.0);
        for i in 0..BARRAS {
            let x01 = (i as f32 + 0.5) / BARRAS as f32;
            let sonado = (cabeza * BARRAS as f32 - i as f32).clamp(0.0, 1.0);
            let color = fria.blend(entre(tibia, caliente, x01 * 1.4).gamma_multiply(sonado));
            let crece = parte(180.0 + x01 * 420.0, 400.0) * (84.0 - 10.0 - 3.4);
            let alto = 3.4 + c.espectro.en(i, BARRAS, ahora) * viva * crece;
            let centro = pos2(franja.left() + (i as f32 + 0.5) * cada, medio);
            // Sin ajustar a píxeles enteros: si no, unas salen más gordas que otras.
            let s = egui::epaint::RectShape::filled(Rect::from_center_size(centro, vec2(3.4, alto)), 1.7, color);
            z.opaca(parte(140.0 + x01 * 360.0, 260.0)).poner(s.with_round_to_pixels(false));
        }
        let puede = c.d.si("media", "seek") && largo > 0.0;
        let sobre = puede && p.sobre(franja);
        if largo <= 0.0 {
            return;
        }
        // El tiempo, montado en el borde del color.
        let (l, dice) = (letra(11.0, en_acento).fuerte(), duracion(va as f64 * largo));
        let ancho = z.mide_cifras(&dice, l) + 16.0;
        let x = (franja.width() * cabeza - ancho / 2.0).clamp(0.0, franja.width() - ancho);
        let b = caja(franja.left() + x, franja.top(), ancho, 19.0);
        let quiere = if self.arrastra.is_some() { 1.16 } else { 1.0 + 0.06 * sobre as u8 as f32 };
        let e = p.an.hacia("bocadillo", quiere, 0.15, Curva::Rebote);
        let entra = parte(560.0, 300.0);
        let zb = z.opaca(entra).movida(vec2(0.0, (1.0 - entra) * 6.0)).escalada(b.center_bottom(), e);
        zb.rect(b, 9.5, acento);
        zb.cifras(b, Align::Center, &dice, l);
    }
}

/// Al azar, anterior, pausa, siguiente y repetir.
fn mandos(
    p: &mut Pinta,
    r: Rect,
    parte: &dyn Fn(f32, f32) -> f32,
    (acento, acento_encima, en_acento): (Color32, Color32, Color32),
    suena: bool,
) {
    struct Mando {
        dibujo: char,
        que: &'static str,
        espera: f32,
        puede: bool,
        puesto: bool,
    }
    let c = p.c;
    let (z, t, m) = (c.z, c.t, c.d.de("media"));
    let uno = |dibujo, que, espera, puede, puesto| Mando { dibujo, que, espera, puede, puesto };
    let mut v = vec![
        uno('\u{f04ae}', "previous", 370.0, m["previous"] == true, false),
        uno(if suena { '\u{f03e4}' } else { '\u{f040a}' }, "play", 410.0, m["toggle"] == true, false),
        uno('\u{f04ad}', "next", 450.0, m["next"] == true, false),
    ];
    if let Some(si) = m["shuffle"].as_bool() {
        v.insert(0, uno('\u{f049f}', "shuffle", 330.0, true, si));
    }
    if let Some(como) = m["loop"].as_str() {
        let g = if como == "track" { '\u{f0458}' } else { '\u{f0456}' };
        v.push(uno(g, "loop", 490.0, true, como != "none"));
    }
    let lado = |m: &Mando| if m.que == "play" { 52.0 } else { 38.0 };
    let mut x = r.center().x - (v.iter().map(lado).sum::<f32>() + 12.0 * (v.len() - 1) as f32) / 2.0;
    for m in v {
        let (lado, grande) = (lado(&m), m.que == "play");
        let b = Rect::from_center_size(pos2(x + lado / 2.0, r.bottom() - 44.0), vec2(lado, lado));
        x += lado + 12.0;
        let sobre = m.puede && p.sobre(b);
        let quiere = if m.puede && p.apretado(b) { 0.9 } else { 1.0 + 0.06 * sobre as u8 as f32 };
        let e = p.an.hacia((m.que, "crece"), quiere, 0.13, Curva::Rebote);
        let quieto = !p.an.sigue;
        let caliente = p.an.si((m.que, "sobre"), sobre, 0.1);
        let entra = parte(m.espera, 340.0);
        let zm = z.opaca(entra * if m.puede { 1.0 } else { 0.3 }).movida(vec2(0.0, (1.0 - entra) * 12.0));
        let fondo = if grande {
            entre(acento, acento_encima, caliente)
        } else {
            entre(Color32::TRANSPARENT, t.encima(), caliente)
        };
        zm.escalada(b.center(), e).circulo(b.center(), lado / 2.0, fondo);
        let puesto = p.an.si((m.que, "puesto"), m.puesto, 0.1);
        let color = if grande { en_acento } else { entre(t.texto, acento, puesto) };
        // El triángulo de seguir parece torcido si se centra por su caja.
        let corre = if m.dibujo == '\u{f040a}' { 1.0 } else { 0.0 };
        let centro = b.center() + vec2(corre, 0.0);
        zm.icono_escalado(centro, m.dibujo, if grande { 28.0 } else { 21.0 }, color, e, quieto);
        if m.puede && p.pulsado(b) {
            p.decir(json!({"do": m.que}));
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn escribe_lo_que_dura() {
        assert_eq!([0.0, 65.9, 3661.0, f64::NAN].map(duracion), ["0:00", "1:05", "1:01:01", "0:00"]);
    }

    #[test]
    fn el_texto_se_apaga_y_vuelve() {
        let mut c = Cambia::default();
        assert_eq!(c.en("a", 1.0), ("a".into(), 1.0, false)); // el primero ya está
        let (s, se_ve, sigue) = c.en("b", 2.0);
        assert!(s == "a" && se_ve == 1.0 && sigue);
        let (s, se_ve, _) = c.en("b", 2.12);
        assert!(s == "b" && se_ve < 0.1);
        assert_eq!(c.en("b", 2.5), ("b".into(), 1.0, false));
    }

    #[test]
    fn se_lee_encima_del_color() {
        assert_eq!(encima_de(Color32::from_rgb(20, 20, 90)), Color32::WHITE);
        assert_ne!(encima_de(Color32::from_rgb(240, 210, 120)), Color32::WHITE);
    }
}

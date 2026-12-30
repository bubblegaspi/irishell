//! Los botones de la tarjeta de la música, dibujados aquí para que sean redondos y se muevan: seguir se convierte en pausa,
//! anterior y siguiente se asoman hacia su lado al pulsarlos y los que se quedan puestos se encienden poco a poco.

use crate::animar::Curva;
use crate::color::{con_alfa, entre};
use crate::tarjeta::Pinta;
use crate::zona::Zona;
use egui::{Color32, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};
use serde_json::json;

const GRANDE: f32 = 44.0;
const CHICO: f32 = 30.0;
const HUECO: f32 = 2.0;
/// Lo que dura el empujón de anterior y siguiente, el giro de al azar y el de repetir.
const EMPUJON: f64 = 0.34;

#[derive(Clone, Copy, PartialEq)]
enum Cual {
    Azar,
    Anterior,
    Seguir,
    Siguiente,
    Repetir,
}

impl Cual {
    fn orden(self) -> &'static str {
        match self {
            Self::Azar => "shuffle",
            Self::Anterior => "previous",
            Self::Seguir => "play",
            Self::Siguiente => "next",
            Self::Repetir => "loop",
        }
    }
}

/// Cuándo se ha pulsado cada uno por última vez.
#[derive(Default)]
pub struct Mandos([Option<f64>; 5]);

impl Mandos {
    /// Al azar, anterior, pausa, siguiente y repetir, acabando en `fin`. Devuelve dónde empiezan.
    pub fn pintar(
        &mut self,
        p: &mut Pinta,
        fin: Pos2,
        parte: &dyn Fn(f32, f32) -> f32,
        (acento, acento_encima, en_acento): (Color32, Color32, Color32),
        suena: bool,
    ) -> f32 {
        let c = p.c;
        let (z, t, m, ahora) = (c.z, c.t, c.d.de("media"), c.ahora);
        let repite = m["loop"].as_str();
        let azar = m["shuffle"].as_bool();
        let mut v = Vec::with_capacity(5);
        if let Some(si) = azar {
            v.push((Cual::Azar, true, si));
        }
        v.push((Cual::Anterior, m["previous"] == true, false));
        v.push((Cual::Seguir, m["toggle"] == true, false));
        v.push((Cual::Siguiente, m["next"] == true, false));
        if let Some(como) = repite {
            v.push((Cual::Repetir, true, como != "none"));
        }
        let lado = |q: Cual| if q == Cual::Seguir { GRANDE } else { CHICO };
        let desde = fin.x - (v.iter().map(|u| lado(u.0)).sum::<f32>() + HUECO * (v.len() - 1) as f32);
        let mut x = desde;
        for (cual, puede, puesto) in v {
            let (lado, que, i) = (lado(cual), cual.orden(), cual as usize);
            let b = Rect::from_center_size(pos2(x + lado / 2.0, fin.y), vec2(lado, lado));
            x += lado + HUECO;
            let sobre = puede && p.sobre(b);
            let apretado = puede && p.apretado(b);
            // Se hunde deprisa y vuelve pasándose un poco.
            let (quiere, dura, curva) = match (apretado, sobre) {
                (true, _) => (0.86, 0.09, Curva::Salir),
                (_, true) => (1.08, 0.28, Curva::Rebote),
                _ => (1.0, 0.28, Curva::Rebote),
            };
            let e = p.an.hacia((que, "crece"), quiere, dura, curva);
            let caliente = p.an.si((que, "sobre"), sobre, 0.18);
            let encendido = p.an.si((que, "puesto"), puesto, 0.22);
            if puede && p.pulsado(b) {
                self.0[i] = Some(ahora);
                p.decir(json!({"do": que}));
            }
            let va = self.0[i].map_or(1.0, |d| ((ahora - d) / EMPUJON).clamp(0.0, 1.0) as f32);
            p.an.sigue |= va < 1.0;
            // Sale y vuelve.
            let empuje = (va * std::f32::consts::PI).sin();

            let entra = parte(330.0 + 40.0 * i as f32, 340.0);
            let z = z.opaca(entra * if puede { 1.0 } else { 0.3 }).movida(vec2(0.0, (1.0 - entra) * 12.0));
            let z = z.escalada(b.center(), e);
            if cual == Cual::Seguir {
                // Redondo parado, y un cuadrado muy redondeado mientras suena.
                let morfo = p.an.hacia("morfo", suena as u8 as f32, 0.3, Curva::Suave);
                z.rect(b, lado / 2.0 - 7.0 * morfo, entre(acento, acento_encima, caliente));
                seguir(&z, b.center(), morfo, en_acento);
                continue;
            }
            let fondo = entre(con_alfa(acento, 0.0), con_alfa(acento, 0.18), encendido);
            z.rect(b, 12.0, fondo);
            z.rect(b, 12.0, con_alfa(t.texto, 0.12 * caliente));
            let color = entre(t.texto, acento, encendido);
            match cual {
                Cual::Anterior => saltar(&z, b.center() - vec2(3.0 * empuje, 0.0), -1.0, color),
                Cual::Siguiente => saltar(&z, b.center() + vec2(3.0 * empuje, 0.0), 1.0, color),
                Cual::Azar => al_azar(&z, b.center() + vec2(1.5 * empuje, 0.0), color),
                Cual::Repetir => repetir(&z, b.center(), repite == Some("track"), va, color),
                Cual::Seguir => {}
            }
        }
        desde
    }
}

/// Un polígono convexo, en el sentido de las agujas del reloj, con cada esquina redondeada con su radio.
fn redondo(v: &[(Pos2, f32)]) -> Vec<Pos2> {
    let mut o: Vec<Pos2> = Vec::new();
    for (i, &(p, r)) in v.iter().enumerate() {
        let (antes, luego) = (v[(i + v.len() - 1) % v.len()].0, v[(i + 1) % v.len()].0);
        let hacia = |q: Pos2| p + (q - p).normalized() * r.min((q - p).length() / 2.0);
        let (a, b) = (hacia(antes), hacia(luego));
        for n in 0..=6 {
            let s = n as f32 / 6.0;
            let q = a.lerp(p, s).lerp(p.lerp(b, s), s);
            if o.last().is_none_or(|u| u.distance(q) > 0.05) {
                o.push(q);
            }
        }
    }
    o
}

fn poligono(z: &Zona, v: &[(Pos2, f32)], color: Color32) {
    z.poner(Shape::convex_polygon(redondo(v), color, Stroke::NONE));
}

/// El triángulo de seguir (`t` = 0) y las dos barras de pausa (`t` = 1), y todo lo de en medio.
fn seguir(z: &Zona, c: Pos2, t: f32, color: Color32) {
    let en = |a: (f32, f32), b: (f32, f32)| c + vec2(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    if t <= 0.001 {
        let v = [(c + vec2(-5.0, -9.0), 3.0), (c + vec2(10.0, 0.0), 3.0), (c + vec2(-5.0, 9.0), 3.0)];
        return poligono(z, &v, color);
    }
    // Cada mitad del triángulo se abre en una barra; las esquinas del corte se redondean según se separan.
    let r = 2.4;
    poligono(
        z,
        &[
            (en((-5.0, -9.0), (-7.0, -9.0)), r + 0.6 * (1.0 - t)),
            (en((2.0, -4.8), (-2.0, -9.0)), r * t),
            (en((2.0, 4.8), (-2.0, 9.0)), r * t),
            (en((-5.0, 9.0), (-7.0, 9.0)), r + 0.6 * (1.0 - t)),
        ],
        color,
    );
    poligono(
        z,
        &[
            (en((1.6, -5.04), (2.0, -9.0)), r * t),
            (en((10.0, -0.6), (7.0, -9.0)), r),
            (en((10.0, 0.6), (7.0, 9.0)), r),
            (en((1.6, 5.04), (2.0, 9.0)), r * t),
        ],
        color,
    );
}

/// Anterior (`hacia` = -1) o siguiente (1): un triángulo y su tope.
fn saltar(z: &Zona, c: Pos2, hacia: f32, color: Color32) {
    let en = |x: f32, y: f32| c + vec2(x * hacia, y);
    let mut v = [(en(-6.0, -6.5), 2.4), (en(4.0, 0.0), 2.4), (en(-6.0, 6.5), 2.4)];
    if hacia < 0.0 {
        v.reverse(); // al darle la vuelta cambia el sentido
    }
    poligono(z, &v, color);
    z.rect(Rect::from_center_size(en(5.4, 0.0), vec2(2.8, 12.5)), 1.4, color);
}

fn curva(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> impl Iterator<Item = Pos2> {
    (0..=14).map(move |i| {
        let t = i as f32 / 14.0;
        let (p, q, r) = (a.lerp(b, t), b.lerp(c, t), c.lerp(d, t));
        p.lerp(q, t).lerp(q.lerp(r, t), t)
    })
}

/// La punta de una flecha que mira a `hacia`.
fn punta(z: &Zona, en: Pos2, hacia: Vec2, color: Color32) {
    let lado = hacia.rot90() * 3.0;
    z.trazo(&[en - hacia * 3.0 + lado, en, en - hacia * 3.0 - lado], 1.8, color);
}

/// Dos flechas que se cruzan.
fn al_azar(z: &Zona, c: Pos2, color: Color32) {
    for s in [1.0, -1.0] {
        let en = |x: f32, y: f32| c + vec2(x, y * s);
        let mut v = vec![en(-7.5, 4.5)];
        v.extend(curva(en(-4.5, 4.5), en(0.0, 4.5), en(0.0, -4.5), en(4.5, -4.5)));
        v.push(en(7.0, -4.5));
        z.trazo(&v, 1.8, color);
        punta(z, en(7.5, -4.5), vec2(1.0, 0.0), color);
    }
}

/// Dos flechas en redondo; al pulsarlo dan media vuelta. `una`: solo esta canción.
fn repetir(z: &Zona, c: Pos2, una: bool, va: f32, color: Color32) {
    let giro = egui::emath::Rot2::from_angle(std::f32::consts::PI * Curva::Suave.en(va));
    for s in [1.0, -1.0] {
        let en = |x: f32, y: f32| c + giro * (vec2(x, y) * s);
        let mut v = vec![en(-7.0, 1.0)];
        v.extend(curva(en(-7.0, -2.0), en(-7.0, -4.0), en(-5.5, -5.5), en(-2.5, -5.5)));
        v.push(en(5.0, -5.5));
        z.trazo(&v, 1.8, color);
        punta(z, en(6.0, -5.5), giro * vec2(s, 0.0), color);
    }
    if una {
        z.trazo(&[c + vec2(-1.2, -1.6), c + vec2(0.6, -2.8), c + vec2(0.6, 2.8)], 1.6, color);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn redondea_sin_salirse() {
        let v = redondo(&[(pos2(0.0, 0.0), 3.0), (pos2(10.0, 5.0), 3.0), (pos2(0.0, 10.0), 30.0)]);
        assert!(v.len() > 9 && v.iter().all(|p| (0.0..=10.0).contains(&p.x) && (0.0..=10.0).contains(&p.y)));
    }
}

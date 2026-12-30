//! Los espacios de un monitor en la barra: sus números con los iconos de sus ventanas, la píldora que va de uno a otro y el
//! espacio especial, que asoma mientras está abierto.

use crate::animar::Curva;
use crate::barra::{ALTO, C, Quien, Vista};
use crate::chips::{Lugar, Pieza, dibujar, respira};
use crate::color::{con_alfa, mezcla};
use crate::globo::Dibujo;
use crate::zona::{Peso, Zona, caja, letra};
use egui::{Align, Color32, Rect, pos2, vec2};
use std::collections::HashMap;

/// Entre un espacio y el siguiente, y lo que sobresale la píldora.
const ENTRE: f32 = 20.0;
const VUELO: f32 = 9.0;
/// Un icono con su hueco.
const PASO: f32 = 22.0;
/// Lo que tarda uno en crecer o encoger, y cuánto más despacio va todo con el especial.
const CRECER: f32 = 0.13;
const ESPECIAL: f32 = 1.4;
/// Lo que se puede estirar la píldora de más.
const ESTIRON: f32 = 12.0;

/// Los iconos de un espacio. Los que se van se quedan un momento.
#[derive(Default)]
struct Iconos {
    puestos: Vec<(Dibujo, f64)>,
    idos: Vec<(usize, Dibujo, f64)>,
}

impl Iconos {
    fn poner(&mut self, nuevos: &[Dibujo], ahora: f64, quieto: bool) {
        let nacen = if quieto { f64::NEG_INFINITY } else { ahora };
        for (i, d) in nuevos.iter().enumerate() {
            match self.puestos.get_mut(i) {
                Some(p) if p.0 == *d => {}
                Some(p) => p.0 = d.clone(),
                None => self.puestos.push((d.clone(), nacen)),
            }
        }
        while self.puestos.len() > nuevos.len() {
            if let Some((d, _)) = self.puestos.pop() {
                self.idos.push((self.puestos.len(), d, ahora));
            }
        }
        self.idos.retain(|i| ahora < i.2 + 0.1);
    }

    /// `[opacidad, escala]` de cada uno, su sitio y si aún se mueve alguno.
    fn verlos(&self, ahora: f64, lento: f32) -> (Vec<(usize, Dibujo, f32, f32)>, bool) {
        let mut sigue = false;
        let mut v = Vec::new();
        for (i, (d, desde)) in self.puestos.iter().enumerate() {
            let t = (ahora - desde) as f32 / lento - CRECER * 0.45;
            sigue |= t < 0.13;
            v.push((i, d.clone(), Curva::Salir.en(t / 0.07), 0.6 + 0.4 * Curva::Pasarse(1.1).en(t / 0.13)));
        }
        for (i, d, desde) in &self.idos {
            let t = Curva::Entrar.en((ahora - desde) as f32 / (0.05 * lento));
            sigue = true;
            v.push((*i, d.clone(), 1.0 - t, 1.0 - 0.5 * t));
        }
        (v, sigue)
    }
}

/// La píldora: cada borde es un muelle que persigue al de su espacio. El que va delante tira más, así que se estira un poco.
#[derive(Default)]
struct Pildora {
    en: Option<i64>,
    bordes: [f32; 2],
    prisa: [f32; 2],
    viaja: bool,
    mayor: f32,
    cuando: f64,
}

impl Pildora {
    fn seguir(&mut self, cual: i64, [a, b]: [f32; 2], ahora: f64, quieta: bool, lento: f32) -> ([f32; 2], bool) {
        let mide = b - a;
        if self.en != Some(cual) {
            if self.en.is_some() && !quieta {
                self.mayor = mide.max(self.bordes[1] - self.bordes[0]);
                if !self.viaja {
                    self.cuando = ahora;
                }
                self.viaja = true;
            }
            self.en = Some(cual);
        }
        if !self.viaja || quieta {
            // Solo ha cambiado de tamaño: pegada a él.
            (self.bordes, self.prisa, self.viaja) = ([a, b], [0.0; 2], false);
            return ([a, b], false);
        }
        let derecha = a + b >= self.bordes[0] + self.bordes[1];
        let pasa = ((ahora - self.cuando) as f32).clamp(0.0, 0.05) / 4.0;
        self.cuando = ahora;
        let (delante, detras) = (30.0 / lento, 22.0 / lento);
        let tira = if derecha { [detras, delante] } else { [delante, detras] };
        for _ in 0..4 {
            for i in 0..2 {
                let w = tira[i];
                self.prisa[i] += (w * w * ([a, b][i] - self.bordes[i]) - 2.0 * w * self.prisa[i]) * pasa;
                self.bordes[i] += self.prisa[i] * pasa;
            }
        }
        let [x, y] = self.bordes;
        let llego = (x - a).abs() < 0.05 && (y - b).abs() < 0.05 && self.prisa[0].abs() + self.prisa[1].abs() < 1.0;
        if llego {
            (self.bordes, self.prisa, self.viaja) = ([a, b], [0.0; 2], false);
            return ([a, b], false);
        }
        let tope = self.mayor.max(mide) + ESTIRON;
        (if derecha { [x.max(y - tope), y] } else { [x, y.min(x + tope)] }, true)
    }
}

#[derive(Default)]
pub struct Espacios {
    iconos: HashMap<i64, Iconos>,
    pildora: Pildora,
    nacida: Option<f64>,
    /// El último especial que se abrió: mientras se recoge, su nombre no cambia.
    especial: String,
}

/// `special:discord` es «Discord», y el de siempre, «S».
pub fn nombre(especial: &str) -> String {
    let n = especial.trim_start_matches("special:");
    let mut c = n.chars();
    match c.next() {
        None => "S".into(),
        _ if n == "magic" || n == "special" => "S".into(),
        Some(p) => p.to_uppercase().chain(c).collect(),
    }
}

/// Uno ya medido.
struct Uno {
    n: i64,
    x: f32,
    ancho: f32,
    texto: String,
    peso: Peso,
    color: Color32,
    iconos: Vec<(usize, Dibujo, f32, f32)>,
    /// Dónde empiezan los iconos, y cuánto hueco tienen ahora.
    desde: f32,
    hueco: f32,
    entero: bool,
    alfa: f32,
    /// De los que no se están mirando: apagados, con un punto debajo.
    apagado: f32,
    punto: f32,
    brilla: f32,
    tinta: Color32,
}

pub fn hacer<'a>(c: &C<'a>, v: &mut Vista) -> Pieza<'a> {
    let (z, t, d, ahora) = (c.z, c.t, c.d, c.ahora);
    let e = &d.escritorio;
    let nacida = *v.espacios.nacida.get_or_insert(ahora);
    let quieto = ahora < nacida + 0.4;
    let monitor = e.monitor(c.monitor);
    let especial = monitor.map_or("", |m| m.especial.as_str());
    let activo = monitor.map_or(-1, |m| m.activo);
    if !especial.is_empty() {
        v.espacios.especial = especial.to_owned();
    }
    // `barMid` y `barFaint` de Quickshell: transparentes, para que se lean sobre un fondo claro.
    let ocupado = con_alfa(t.texto, if t.claro { 0.82 } else { 0.72 });
    let vacio = con_alfa(t.texto, if t.claro { 0.62 } else { 0.42 });
    let mut todos = Vec::new();
    let mut x = 0.0;
    let mut objetivo = None;
    for n in e.numeros(c.monitor, &d.ajustes) {
        let ventanas: Vec<_> = e.ventanas.iter().filter(|w| w.espacio == n).collect();
        let dibujos: Vec<Dibujo> = ventanas.iter().map(|w| d.dibujo(w)).collect();
        let mio = n == activo && especial.is_empty();
        let urgente = !mio && ventanas.iter().any(|w| e.urgente(w));
        let hay = !dibujos.is_empty();
        let color = match () {
            _ if urgente => t.acento,
            _ if mio => t.en_acento,
            _ if hay => ocupado,
            _ => vacio,
        };
        let color = v.color(&format!("espacio {n}"), color, 0.18);
        let peso = if mio { Peso::Grueso } else { Peso::Normal };
        let texto = n.to_string();
        let ancho =
            v.anim.hacia(("numero", n), z.mide_cifras(&texto, letra(13.0, color).de(peso)), CRECER, Curva::Llegar);
        let quiere = dibujos.len() as f32 * PASO;
        let hueco = v.anim.hacia(("hueco", n), quiere, if quieto { 0.0 } else { CRECER }, Curva::Llegar);
        let suyos = v.espacios.iconos.entry(n).or_default();
        suyos.poner(&dibujos, ahora, quieto);
        let (iconos, sigue) = suyos.verlos(ahora, 1.0);
        v.anim.sigue |= sigue;
        let brilla = respira(c, v, &format!("espacio {n}"), urgente);
        let uno = Uno {
            n,
            x,
            ancho: ancho + hueco,
            texto,
            peso,
            color,
            iconos,
            desde: ancho + 6.0,
            hueco,
            entero: (hueco - quiere).abs() < 0.5,
            alfa: 1.0,
            apagado: v.anim.hacia(("apagado", n), !mio as u8 as f32, 0.1, Curva::Salir),
            punto: v.anim.hacia(("punto", n), (hay && !mio) as u8 as f32, 0.18, Curva::Salir),
            brilla,
            tinta: if mio { t.en_acento } else { mezcla(t.acento, t.barra, 0.55) },
        };
        if mio {
            objetivo = Some((n, [x - VUELO, x + uno.ancho + VUELO]));
        }
        x += uno.ancho + ENTRE;
        todos.push(uno);
    }

    // El especial.
    let abierto = !especial.is_empty();
    let texto = nombre(&v.espacios.especial);
    let corto = texto == "S";
    let nombre = v.espacios.especial.clone();
    let suyas: Vec<Dibujo> = e.ventanas.iter().filter(|w| w.nombre_espacio == nombre).map(|w| d.dibujo(w)).collect();
    let peso = if corto { Peso::Grueso } else { Peso::Medio };
    let aire = if corto || suyas.is_empty() { 0.0 } else { 3.0 };
    let hueco = v.anim.hacia("hueco especial", suyas.len() as f32 * PASO + aire, CRECER * ESPECIAL, Curva::Llegar);
    let letras = z.mide(&texto, letra(13.0, t.en_acento).de(peso));
    let entero = letras + hueco;
    let abre = v.anim.hacia("especial", abierto as u8 as f32, if quieto { 0.0 } else { 0.2 }, Curva::Llegar);
    let ancho = entero * abre;
    let asoma = ancho > 0.5;
    if asoma {
        let suyos = v.espacios.iconos.entry(0).or_default();
        suyos.poner(&suyas, ahora, quieto);
        let (iconos, sigue) = suyos.verlos(ahora, ESPECIAL);
        v.anim.sigue |= sigue;
        todos.push(Uno {
            n: 0,
            x,
            ancho,
            texto,
            peso,
            color: t.en_acento,
            iconos,
            desde: letras + 6.0 + aire,
            hueco,
            entero: (ancho - entero).abs() < 0.5,
            alfa: abre,
            apagado: 0.0,
            punto: 0.0,
            brilla: 0.0,
            tinta: t.en_acento,
        });
        if abierto {
            objetivo = Some((0, [x - VUELO, x + ancho + VUELO]));
        }
        x += ancho + ENTRE;
    }
    let total = (x - ENTRE).max(0.0);
    let lento = if abierto || asoma { ESPECIAL } else { 1.0 };
    let pildora = objetivo.map(|(n, bordes)| {
        let (r, sigue) = v.espacios.pildora.seguir(n, bordes, ahora, quieto, lento);
        v.anim.sigue |= sigue;
        r
    });
    for u in &todos {
        v.fotos.extend(u.iconos.iter().filter_map(|i| i.1.foto()));
    }

    let mut p = Pieza::nueva("workspaces", total, move |c, z, x0, sitios| {
        for u in &todos {
            if u.brilla > 0.01 {
                let r = Rect::from_center_size(pos2(x0 + u.x + u.ancho / 2.0, ALTO / 2.0), vec2(u.ancho + 18.0, 22.0));
                z.rect(r, 8.0, c.t.acento.gamma_multiply(u.brilla));
            }
        }
        if let Some([a, b]) = pildora {
            z.rect(caja(x0 + a, (ALTO - 22.0) / 2.0, b - a, 22.0), 8.0, c.t.acento);
        }
        for u in &todos {
            uno(c, z, x0, u);
            let quien = if u.n == 0 { Quien::Especial } else { Quien::Espacio(u.n) };
            let ancla = caja(x0 + u.x, 0.0, u.ancho, ALTO);
            sitios.push(Lugar { quien, r: ancla.expand2(vec2(ENTRE / 2.0, 0.0)), ancla });
        }
    });
    p.con_fondo = false;
    p
}

fn uno(c: &C, z: &Zona, x0: f32, u: &Uno) {
    let x = x0 + u.x;
    let z = z.opaca(u.alfa);
    let z = if u.n == 0 && !u.entero { z.recortada(caja(x, 0.0, u.ancho, ALTO)) } else { z };
    z.cifras(caja(x, 0.0, 200.0, ALTO), Align::Min, &u.texto, letra(13.0, u.color).de(u.peso));
    // Mientras crece o encoge no asoman; quietos sí, que alguna letra se sale un poco de su sitio.
    let zi = if u.entero { z.clone() } else { z.recortada(caja(x + u.desde - 6.0, 0.0, u.hueco, ALTO)) };
    for (i, d, alfa, escala) in &u.iconos {
        let centro = pos2((x + u.desde + *i as f32 * PASO).round() + 8.0, ALTO / 2.0);
        let zi = zi.opaca(alfa * if matches!(d, Dibujo::Foto(_)) { 1.0 - 0.5 * u.apagado } else { 1.0 });
        dibujar(c, &zi, d, centro, 16.0 * escala, u.tinta, false);
    }
    if u.punto > 0.01 {
        z.circulo(pos2(x + u.ancho / 2.0, ALTO - 3.5), 1.5, c.t.medio().gamma_multiply(0.9 * u.punto));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_pildora_llega_sin_estirarse_de_mas() {
        let mut p = Pildora::default();
        assert_eq!(p.seguir(1, [0.0, 40.0], 0.0, false, 1.0), ([0.0, 40.0], false));
        assert_eq!(p.seguir(1, [0.0, 60.0], 0.1, false, 1.0).0, [0.0, 60.0]);
        let (mut t, mut antes) = (0.2, 0.0);
        loop {
            let ([a, b], sigue) = p.seguir(3, [300.0, 330.0], t, false, 1.0);
            assert!(b - a <= 60.0 + ESTIRON + 0.01 && a >= antes - 0.01, "{a} {b}");
            antes = a;
            if !sigue {
                assert_eq!([a, b], [300.0, 330.0]);
                break;
            }
            t += 1.0 / 60.0;
            assert!(t < 1.5);
        }
    }

    #[test]
    fn los_iconos_que_se_van_se_quedan_un_momento() {
        let d = |s: &str| Dibujo::Foto(s.into());
        let mut i = Iconos::default();
        i.poner(&[d("a"), d("b")], 1.0, true);
        assert!(!i.verlos(1.0, 1.0).1);
        i.poner(&[d("a")], 2.0, false);
        let (v, sigue) = i.verlos(2.0, 1.0);
        assert!(v.len() == 2 && sigue);
        i.poner(&[d("a")], 2.2, false);
        assert_eq!(i.verlos(2.2, 1.0).0.len(), 1);
    }

    #[test]
    fn los_especiales_tienen_nombre() {
        assert_eq!(["special:magic", "special:discord", ""].map(nombre), ["S", "Discord", "S"]);
    }
}

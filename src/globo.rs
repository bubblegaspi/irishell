//! Los globos que cuelgan de la barra con el ratón encima: un título y unas líneas, o las ventanas de un espacio en pequeño.

use crate::animar::{Curva, Paso};
use crate::barra::Quien;
use crate::fotos::Fotos;
use crate::tema::Tinta;
use crate::zona::{Zona, caja, cubrir, letra};
use egui::{Align, TextureHandle, pos2, vec2};
use std::collections::HashMap;

/// Lo que queda libre entre la barra y el globo.
const HUECO: f32 = 6.0;
const LADO: f32 = 160.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Dibujo {
    /// Dónde está la imagen.
    Foto(String),
    Letra(char),
}

impl Dibujo {
    pub fn foto(&self) -> Option<String> {
        if let Self::Foto(f) = self { Some(f.clone()) } else { None }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Fila {
    pub dibujo: Option<Dibujo>,
    pub texto: String,
}

/// Una ventana en pequeño.
#[derive(Clone, PartialEq, Debug)]
pub struct Previa {
    pub direccion: u64,
    /// Ancho entre alto.
    pub aspecto: f32,
    pub fila: Fila,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Globo {
    pub monitor: String,
    pub quien: Quien,
    pub cabeza: String,
    pub filas: Vec<Fila>,
    pub previas: Vec<Previa>,
    /// Lo que se dice si no hay nada.
    pub vacio: &'static str,
    /// De dónde cuelga, en el monitor.
    pub centro: f32,
    pub bajo: f32,
    pub mide: [f32; 2],
}

impl Default for Globo {
    fn default() -> Self {
        Self {
            monitor: String::new(),
            quien: Quien::Reloj,
            cabeza: String::new(),
            filas: Vec::new(),
            previas: Vec::new(),
            vacio: "",
            centro: 0.0,
            bajo: 0.0,
            mide: [0.0; 2],
        }
    }
}

impl Globo {
    fn columnas(&self) -> usize {
        self.previas.len().min(3)
    }

    /// Dónde va cada ventana en pequeño: `[x, y, alto]`. Al final, lo que ocupan todas.
    fn rejilla(&self) -> (Vec<[f32; 3]>, f32) {
        let (mut v, mut y) = (Vec::new(), 0.0);
        for fila in self.previas.chunks(3) {
            let altos = fila.iter().map(|p| (LADO / p.aspecto).round());
            let mayor = altos.clone().fold(0.0, f32::max);
            v.extend(altos.enumerate().map(|(i, a)| [i as f32 * (LADO + 12.0), y, a]));
            y += mayor + 5.0 + 16.0 + 12.0;
        }
        (v, (y - 12.0).max(0.0))
    }

    pub fn medir(&mut self, z: &Zona) {
        let l = |mide: f32| letra(mide, egui::Color32::WHITE);
        let cabeza = z.mide(&self.cabeza, l(11.0));
        if !self.previas.is_empty() {
            let ancho = self.columnas() as f32 * (LADO + 12.0) - 12.0;
            self.mide = [ancho.max(cabeza) + 24.0, 16.0 + 8.0 + self.rejilla().1 + 20.0 + HUECO];
            return;
        }
        let de = |f: &Fila| z.mide(&f.texto, l(13.0)).min(360.0) + if f.dibujo.is_some() { 24.0 } else { 0.0 };
        let filas = self.filas.iter().map(de).fold(0.0, f32::max);
        let filas = if self.filas.is_empty() { z.mide(self.vacio, l(13.0)) } else { filas };
        self.mide = [filas.max(cabeza).ceil() + 24.0, 16.0 + self.filas.len().max(1) as f32 * 22.0 + 20.0 + HUECO];
    }
}

/// El que se ve o el que se está yendo.
pub struct Puesto {
    pub globo: Globo,
    /// Cuál de las dos ventanas usa: mientras uno se va, el siguiente sale en la otra.
    pub par: bool,
    alfa: Paso,
    fuera: bool,
}

impl Puesto {
    /// `[x, y, ancho, alto]` en un monitor de ese ancho.
    pub fn sitio(&self, monitor: f32, margen: f32) -> [i32; 4] {
        let [ancho, alto] = self.globo.mide;
        let x = (self.globo.centro - ancho / 2.0).min(monitor - margen - ancho).max(margen);
        [x, self.globo.bajo, ancho, alto].map(|n| n.round() as i32)
    }
}

#[derive(Default)]
pub struct Globos {
    pub puestos: Vec<Puesto>,
}

impl Globos {
    /// El que tiene que verse ahora. Devuelve si hay que volver a pintar.
    pub fn poner(&mut self, g: Option<&Globo>, ahora: f64) -> bool {
        self.puestos.retain(|p| !p.fuera || p.alfa.sigue(ahora));
        let es = |p: &Puesto, g: &Globo| !p.fuera && p.globo.quien == g.quien && p.globo.monitor == g.monitor;
        if let Some(g) = g
            && let Some(p) = self.puestos.iter_mut().find(|p| es(p, g))
        {
            let cambia = p.globo != *g;
            p.globo = g.clone();
            return cambia;
        }
        let mut cambia = false;
        for p in self.puestos.iter_mut().filter(|p| !p.fuera) {
            p.fuera = true;
            p.alfa.ir(0.0, ahora, 0.09, Curva::Salir);
            cambia = true;
        }
        if let Some(g) = g {
            // Si el que se está yendo es el mismo, vuelve.
            let otra = |p: &Puesto| p.fuera && p.globo.quien == g.quien && p.globo.monitor == g.monitor;
            if let Some(p) = self.puestos.iter_mut().find(|p| otra(p)) {
                (p.globo, p.fuera) = (g.clone(), false);
                p.alfa.ir(1.0, ahora, 0.15, Curva::Salir);
                return true;
            }
            let par = !self.puestos.last().is_some_and(|p| p.par);
            self.puestos.retain(|p| p.par != par);
            let mut alfa = Paso::fijo(0.0);
            alfa.ir(1.0, ahora, 0.15, Curva::Salir);
            self.puestos.push(Puesto { globo: g.clone(), par, alfa, fuera: false });
            cambia = true;
        }
        cambia
    }

    pub fn proximo(&self) -> f64 {
        // Al acabar de irse hay que cerrar su ventana, aunque no llegue nada.
        let fin = |p: &Puesto| if p.fuera { p.alfa.fin() } else { f64::INFINITY };
        self.puestos.iter().map(fin).fold(f64::INFINITY, f64::min)
    }

    /// Las ventanas que se ven en pequeño; `todas`, también las del que se está yendo.
    pub fn mira(&self, todas: bool) -> Vec<u64> {
        let p = self.puestos.iter().filter(|p| todas || !p.fuera);
        p.flat_map(|p| p.globo.previas.iter().map(|p| p.direccion)).collect()
    }

    pub fn fotos(&self) -> Vec<String> {
        let g = self.puestos.iter().map(|p| &p.globo);
        let filas = g.flat_map(|g| g.filas.iter().chain(g.previas.iter().map(|p| &p.fila)));
        filas.filter_map(|f| f.dibujo.as_ref()?.foto()).collect()
    }

    /// Devuelve si se sigue moviendo.
    pub fn pintar(
        &self,
        z: &Zona,
        t: &Tinta,
        par: bool,
        (fotos, miniaturas): (&Fotos, &HashMap<u64, TextureHandle>),
        ahora: f64,
    ) -> bool {
        let Some(p) = self.puestos.iter().find(|p| p.par == par) else { return false };
        let g = &p.globo;
        let z = &z.opaca(p.alfa.en(ahora));
        let [ancho, alto] = g.mide;
        let r = caja(0.0, HUECO, ancho.round(), alto.round() - HUECO);
        z.superficie(r, 10.0, t.flotante(), t.filo());
        let (x, y) = (12.0, HUECO + 10.0);
        let ancho = r.width() - 24.0;
        z.texto(caja(x, y, ancho, 16.0), Align::Min, &g.cabeza, letra(11.0, t.tenue));
        if !g.previas.is_empty() {
            for (p, [px, py, alto]) in g.previas.iter().zip(g.rejilla().0) {
                let r = caja(x + px, y + 24.0 + py, LADO, alto);
                z.rect(r, 6.0, t.sutil());
                if let Some(m) = miniaturas.get(&p.direccion) {
                    let [a, b] = m.resolution();
                    z.imagen(r, 6.0, m.id(), cubrir(a as f32 / b.max(1) as f32, LADO / alto), 1.0);
                }
                z.borde(r, 6.0, 1.0, t.linea());
                fila(z, t, fotos, &p.fila, [r.left(), r.bottom() + 5.0, LADO, 16.0], 11.0);
            }
            return p.alfa.sigue(ahora);
        }
        for (i, f) in g.filas.iter().enumerate() {
            fila(z, t, fotos, f, [x, y + 20.0 + 22.0 * i as f32, ancho, 18.0], 13.0);
        }
        if g.filas.is_empty() {
            z.texto(caja(x, y + 20.0, ancho, 18.0), Align::Min, g.vacio, letra(13.0, t.tenue));
        }
        p.alfa.sigue(ahora)
    }
}

fn fila(z: &Zona, t: &Tinta, fotos: &Fotos, f: &Fila, [x, y, ancho, alto]: [f32; 4], mide: f32) {
    let come = if f.dibujo.is_some() { if mide < 12.0 { 22.0 } else { 24.0 } } else { 0.0 };
    match &f.dibujo {
        Some(Dibujo::Letra(c)) => z.icono(caja(x, y, 16.0, alto), *c, 15.0, t.texto),
        Some(Dibujo::Foto(d)) => {
            if let Some(foto) = fotos.ver(d) {
                let [a, b] = foto.nitida.resolution();
                let r = caja(x, y + (alto - 16.0) / 2.0, 16.0, 16.0);
                z.imagen(r, 0.0, foto.nitida.id(), cubrir(a as f32 / b.max(1) as f32, 1.0), 1.0);
            }
        }
        None => {}
    }
    z.texto(
        egui::Rect::from_min_size(pos2(x + come, y), vec2(ancho - come, alto)),
        Align::Min,
        &f.texto,
        letra(mide, t.texto),
    );
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn uno(q: Quien) -> Globo {
        Globo { monitor: "A".into(), quien: q, centro: 100.0, bajo: 37.0, mide: [80.0, 60.0], ..Default::default() }
    }

    #[test]
    fn sale_uno_mientras_se_va_el_otro() {
        let mut g = Globos::default();
        assert!(g.poner(Some(&uno(Quien::Memoria)), 1.0));
        assert!(!g.poner(Some(&uno(Quien::Memoria)), 1.05));
        assert!(g.poner(Some(&uno(Quien::Procesador)), 1.2));
        assert!(g.puestos.len() == 2 && g.puestos[0].par != g.puestos[1].par);
        assert!(!g.poner(Some(&uno(Quien::Procesador)), 1.4) && g.puestos.len() == 1);
        g.poner(None, 2.0);
        assert!(g.proximo() < 2.2 && g.puestos.len() == 1);
        g.poner(None, 2.2);
        assert!(g.puestos.is_empty());
    }

    #[test]
    fn no_se_sale_de_la_pantalla() {
        let mut g = uno(Quien::Memoria);
        let mut en = |centro| {
            g.centro = centro;
            Puesto { globo: g.clone(), par: true, alfa: Paso::fijo(1.0), fuera: false }.sitio(1920.0, 4.0)[0]
        };
        assert_eq!((en(10.0), en(500.0), en(1915.0)), (4, 460, 1836));
    }

    #[test]
    fn las_ventanas_van_de_tres_en_tres() {
        let p = Previa { direccion: 1, aspecto: 1.6, fila: Fila { dibujo: None, texto: String::new() } };
        let g = Globo { previas: vec![p; 4], ..Default::default() };
        let (v, alto) = g.rejilla();
        assert_eq!((v[2], v[3], alto), ([344.0, 0.0, 100.0], [0.0, 133.0, 100.0], 254.0));
    }
}

//! Un hueco en el que se escribe: el texto, el cursor y las teclas.

use crate::entrada::{Pulsada, Tecla};
use crate::zona::{Letra, Zona, caja};
use egui::{Align, Color32, Rect, vec2};

const PARPADEO: f64 = 0.53;

#[derive(Default)]
pub struct Campo {
    pub texto: String,
    /// En qué byte está el cursor.
    cursor: usize,
    /// Cuándo se tocó por última vez: recién tocado, el cursor se ve.
    toque: f64,
}

impl Campo {
    pub fn nuevo(ahora: f64) -> Self {
        Self { toque: ahora, ..Default::default() }
    }

    pub fn poner(&mut self, s: &str) {
        let s: String = s.chars().map(|c| if c == '\n' { ' ' } else { c }).filter(|c| !c.is_control()).collect();
        self.texto.insert_str(self.cursor, &s);
        self.cursor += s.len();
    }

    pub fn vaciar(&mut self) {
        (self.texto, self.cursor) = (String::new(), 0);
    }

    fn antes(&self) -> usize {
        self.texto[..self.cursor].char_indices().next_back().map_or(0, |c| c.0)
    }

    fn despues(&self) -> usize {
        self.texto[self.cursor..].chars().next().map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }

    pub fn tecla(&mut self, t: &Pulsada, ahora: f64) {
        self.toque = ahora;
        match t.cual {
            Tecla::Borrar if t.control => {
                let antes = self.texto[..self.cursor].trim_end();
                let hasta = antes.rfind(' ').map_or(0, |i| i + 1);
                self.texto.replace_range(hasta..self.cursor, "");
                self.cursor = hasta;
            }
            Tecla::Borrar => {
                let a = self.antes();
                self.texto.replace_range(a..self.cursor, "");
                self.cursor = a;
            }
            Tecla::Suprimir => self.texto.replace_range(self.cursor..self.despues(), ""),
            Tecla::Izquierda => self.cursor = self.antes(),
            Tecla::Derecha if t.texto != "\t" => self.cursor = self.despues(),
            Tecla::Inicio => self.cursor = 0,
            Tecla::Fin => self.cursor = self.texto.len(),
            _ if !t.control => self.poner(&t.texto),
            _ => {}
        }
    }

    /// Cuándo cambia el cursor.
    pub fn parpadea(&self, ahora: f64) -> f64 {
        ahora + PARPADEO - (ahora - self.toque) % PARPADEO
    }

    /// Solo lo de dentro: el texto o, si no hay, la pista. Si no cabe, se corre para que se vea el cursor.
    pub fn pintar(&self, z: &Zona, r: Rect, l: Letra, (pista, tenue): (&str, Color32), escribe: bool, ahora: f64) {
        if self.texto.is_empty() {
            z.texto(r, Align::Min, pista, Letra { color: tenue, ..l });
        }
        let hasta = z.mide(&self.texto[..self.cursor], l);
        let corre = (hasta - r.width() + 2.0).max(0.0);
        let z = z.recortada(r.expand2(vec2(2.0, 0.0)));
        z.texto(caja(r.left() - corre, r.top(), f32::INFINITY, r.height()), Align::Min, &self.texto, l);
        if escribe && ((ahora - self.toque) / PARPADEO) as i64 % 2 == 0 {
            z.rect(caja(r.left() + hasta - corre, r.center().y - 7.5, 1.0, 15.0), 0.0, l.color);
        }
    }
}

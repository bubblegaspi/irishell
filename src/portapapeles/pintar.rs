//! El dibujo: la tira de abajo, con lo que se busca y los tipos arriba, las tarjetas en medio y lo que hace cada tecla.

use super::{Clase, De, FILTROS, Fila, Filtro, Portapapeles, datos};
use crate::animar::Curva;
use crate::apps::App as Conocida;
use crate::entrada::Entrada;
use crate::entradas::Entradas;
use crate::fotos::Fotos;
use crate::lista::hace;
use crate::tema::Tinta;
use crate::zona::{Peso, Zona, caja, letra};
use egui::{Align, Color32, Rect, pos2, vec2};

const MARGEN: f32 = 14.0;
const ALTO: f32 = 344.0;
/// La tarjeta: lo que mide de ancho, de alto y lo que se separa de las otras.
const ANCHO: f32 = 236.0;
const CARTA: f32 = 230.0;
const HUECO: f32 = 14.0;
const BORDE: f32 = 17.0;
const REDONDEO: f32 = 14.0;
/// Lo de abajo de cada tarjeta, con la app y la hora.
const PIE: f32 = 34.0;

pub struct Pintada {
    pub espera: Option<f64>,
    pub encima: bool,
}

pub struct Con<'a> {
    pub t: &'a Tinta,
    pub entradas: &'a Entradas,
    pub miniaturas: &'a Fotos,
    pub iconos: &'a Fotos,
    /// En milisegundos.
    pub ya: f64,
}

/// Lo que mide de ancho: la elegida crece cuando tiene más que enseñar.
fn ancho(f: &Fila, elegida: bool) -> f32 {
    if !elegida {
        return ANCHO;
    }
    match f.clase {
        Clase::Imagen => (192.0 * f.proporcion).clamp(ANCHO, 560.0),
        Clase::Texto if f.texto.chars().count() > 90 => 440.0,
        Clase::Enlace => 320.0,
        _ => ANCHO,
    }
}

fn es_de_codigo(clase: &str) -> bool {
    let c = clase.to_lowercase();
    ["kitty", "foot", "alacritty", "zed", "code"].iter().any(|t| c.contains(t))
}

/// Un botón de la cabecera. Devuelve dónde ha quedado.
fn boton(
    z: &Zona,
    t: &Tinta,
    e: &Entrada,
    x: f32,
    y: f32,
    (glifo, texto): (Option<char>, &str),
    (puesto, armado): (bool, bool),
) -> Rect {
    let l = letra(13.0, if puesto { t.en_acento } else { t.texto });
    let icono = if glifo.is_some() { 20.0 } else { 0.0 };
    let largo = z.mide(texto, l);
    let r = caja(x, y, largo + icono + 20.0, 32.0);
    let sobre = e.raton.is_some_and(|p| r.contains(p));
    let fondo = match (puesto, armado, sobre) {
        (true, _, false) => t.acento,
        (true, _, true) => t.acento_encima(),
        (_, true, _) => t.error.gamma_multiply(0.45),
        (_, _, true) => t.encima(),
        _ => t.sutil(),
    };
    z.rect(r, 8.0, fondo);
    if let Some(g) = glifo {
        z.icono(caja(x + 10.0, y, 14.0, 32.0), g, 14.0, l.color);
    }
    z.texto(caja(x + 10.0 + icono, y, largo, 32.0), Align::Min, texto, l);
    r
}

impl Portapapeles {
    pub fn pintar(&mut self, z: &Zona, e: &Entrada, con: &Con, ahora: f64) -> Pintada {
        let t = con.t;
        self.an.empezar(ahora);
        if self.abierto() {
            self.atender(e, ahora);
        }
        if self.armado.is_some_and(|hasta| ahora >= hasta) {
            self.armado = None;
        }
        if let Some((que, hasta)) = self.dice {
            self.dice = match hasta {
                h if h.is_nan() => Some((que, ahora + super::DICE)),
                h if ahora >= h => None,
                h => Some((que, h)),
            };
        }

        let panel = caja(MARGEN, z.todo.height() - ALTO - MARGEN, z.todo.width() - 2.0 * MARGEN, ALTO);
        self.panel = Some(panel);
        z.sombra(panel, 24.0, 1.0);
        z.superficie(panel, 24.0, t.colgante(), t.filo());
        self.botones.clear();
        self.cabecera(z, e, con, panel, ahora);

        let lista = caja(panel.left() + 1.0, panel.top() + 14.0 + 38.0 + 14.0, panel.width() - 2.0, CARTA + 4.0);
        let encima = self.tira(z, e, con, lista);

        if self.filas.is_empty() && self.leido {
            let vacio = self.cosas.is_empty() && self.fijados.textos.is_empty();
            let que = if vacio { "El historial está vacío" } else { "Nada con ese filtro" };
            z.texto(lista, Align::Center, que, letra(15.0, t.tenue));
        }

        let elegida = self.filas.get(self.elegida);
        let fijada = elegida.is_some_and(|f| matches!(f.de, De::Fijada(_)));
        let pistas = format!(
            "← → elegir   ·   Enter pegar   ·   Mayús+Enter copiar   ·   Tab tipo   ·   Ctrl+F {}{}   ·   Supr borrar",
            if fijada { "soltar" } else { "fijar" },
            if elegida.is_some_and(|f| f.clase == Clase::Enlace) { "   ·   Ctrl+O abrir" } else { "" },
        );
        let pie = caja(panel.left(), panel.bottom() - 28.0, panel.width(), 18.0);
        let dice = self.dice.map_or(pistas.as_str(), |d| d.0);
        z.texto(pie, Align::Center, dice, letra(11.0, t.tenue));

        let mut espera = if self.an.sigue { ahora } else { self.campo.parpadea(ahora) };
        for cuando in [self.armado, self.dice.map(|d| d.1)].into_iter().flatten() {
            espera = espera.min(cuando);
        }
        let encima = encima || self.botones.iter().any(|b| e.raton.is_some_and(|p| b.0.contains(p)));
        Pintada { espera: Some(espera), encima }
    }

    fn cabecera(&mut self, z: &Zona, e: &Entrada, con: &Con, panel: Rect, ahora: f64) {
        let t = con.t;
        let (x, y) = (panel.left() + 18.0, panel.top() + 14.0);
        let hueco = caja(x, y, 340.0, 38.0);
        z.rect(hueco, 19.0, t.sutil());
        z.icono(caja(x + 14.0, y, 16.0, 38.0), '\u{f0349}', 16.0, t.acento);
        let donde = caja(x + 40.0, y, 340.0 - 54.0, 38.0);
        let pista = ("Buscar en el portapapeles…", t.tenue);
        self.campo.pintar(z, donde, letra(14.0, t.texto), pista, true, ahora);

        let mut x = hueco.right() + 14.0;
        for (filtro, nombre, glifo, _) in FILTROS {
            let n = self.fijados.textos.len();
            let nombre = match filtro {
                Filtro::Fijados if n > 0 => format!("{nombre} {n}"),
                _ => nombre.to_owned(),
            };
            let r = boton(z, t, e, x, y + 3.0, (glifo, &nombre), (self.filtro == filtro, false));
            self.botones.push((r, Some(filtro)));
            x = r.right() + 7.0;
        }
        let armado = self.armado.is_some();
        let texto = if armado { "¿Seguro? Otra vez" } else { "Limpiar todo" };
        let largo = z.mide(texto, letra(13.0, t.texto)) + 20.0;
        let r = boton(z, t, e, panel.right() - 18.0 - largo, y + 3.0, (None, texto), (false, armado));
        self.botones.push((r, None));
    }

    /// Las tarjetas. La elegida va en el centro mientras se pueda. Devuelve si el ratón está sobre una.
    fn tira(&mut self, z: &Zona, e: &Entrada, con: &Con, lista: Rect) -> bool {
        self.zonas.clear();
        self.miniaturas.clear();
        self.iconos.clear();
        // Dónde acabará cada una, para apuntar allí aunque aún estén creciendo.
        let mut x = BORDE;
        let mut meta = 0.0;
        for (i, f) in self.filas.iter().enumerate() {
            let a = ancho(f, i == self.elegida);
            if i == self.elegida {
                meta = x + a / 2.0 - lista.width() / 2.0;
            }
            x += a + HUECO;
        }
        let meta = meta.clamp(0.0, (x - HUECO + BORDE - lista.width()).max(0.0));
        // Hasta que llega el historial no hay a dónde ir: la primera vez se salta, no se desliza.
        let corrido = if self.leido { self.an.hacia("tira", meta, 0.3, Curva::Salir) } else { 0.0 };

        let dentro = z.recortada(lista);
        let mut x = lista.left() + BORDE - corrido;
        let mut encima = false;
        let filas = std::mem::take(&mut self.filas);
        for (i, f) in filas.iter().enumerate() {
            let elegida = i == self.elegida;
            let a = self.an.hacia(("ancho", f.de), ancho(f, elegida), 0.3, Curva::Salir);
            let r = caja(x, lista.top() + 2.0, a, CARTA);
            x += a + HUECO;
            if r.right() < lista.left() - ANCHO || r.left() > lista.right() + ANCHO {
                continue;
            }
            if let (De::Historial(id), Clase::Imagen) = (f.de, f.clase)
                && self.en_disco.contains(&id)
            {
                self.miniaturas.push(datos::imagen(id).to_string_lossy().into_owned());
            }
            if !r.intersects(lista) {
                continue;
            }
            self.zonas.push((r.intersect(lista), i));
            let sobre = e.raton.is_some_and(|p| r.intersect(lista).contains(p));
            encima |= sobre;
            self.carta(&dentro.recortada(r.intersect(lista).expand(1.0)), r, f, con, (elegida, sobre));
        }
        self.filas = filas;
        encima
    }

    fn carta(&mut self, z: &Zona, r: Rect, f: &Fila, con: &Con, (elegida, sobre): (bool, bool)) {
        let t = con.t;
        let origen = match f.de {
            De::Historial(id) => self.origenes.get(&id),
            De::Fijada(_) => None,
        };
        let arriba = caja(r.left(), r.top(), r.width(), r.height() - PIE);
        z.rect(r, REDONDEO, t.sutil());
        match f.clase {
            Clase::Imagen => {
                if let De::Historial(id) = f.de
                    && let Some(foto) = con.miniaturas.ver(&datos::imagen(id).to_string_lossy())
                {
                    let [a, b] = foto.nitida.resolution();
                    let (foto_p, hueco_p) = (a as f32 / b.max(1) as f32, arriba.width() / arriba.height());
                    // Llena el hueco; lo que sobre de alto se corta por abajo.
                    let trozo = if foto_p > hueco_p {
                        let v = hueco_p / foto_p;
                        Rect::from_min_max(pos2((1.0 - v) / 2.0, 0.0), pos2((1.0 + v) / 2.0, 1.0))
                    } else {
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, foto_p / hueco_p))
                    };
                    z.arriba(arriba, REDONDEO, Color32::WHITE, Some((foto.nitida.id(), trozo)));
                } else {
                    z.icono(arriba, '\u{f02e9}', 34.0, t.tenue);
                }
            }
            Clase::Color(c) => {
                z.arriba(arriba, REDONDEO, c, None);
                let [cr, cg, cb, _] = c.to_srgba_unmultiplied();
                let oscuro = cr as f32 * 0.299 + cg as f32 * 0.587 + (cb as f32) * 0.114 < 0.6 * 255.0;
                let l = letra(21.0, if oscuro { Color32::WHITE } else { Color32::BLACK }).de(Peso::Grueso);
                z.texto(arriba.shrink2(vec2(12.0, 0.0)), Align::Center, &f.texto, l);
            }
            Clase::Enlace => {
                let (sitio, detras) = datos::partes(&f.texto);
                let conocida = Conocida::de("", Some(&sitio));
                let centro = r.min + vec2(16.0 + 19.0, 16.0 + 19.0);
                z.circulo(centro, 19.0, conocida.map_or(t.encima(), |a| a.color()));
                let (glifo, color) = conocida.map_or(('\u{f059f}', t.texto), |a| (a.logo, Color32::WHITE));
                z.icono(Rect::from_center_size(centro, vec2(38.0, 38.0)), glifo, 20.0, color);
                let nombre = caja(r.left() + 16.0, r.top() + 63.0, r.width() - 32.0, 24.0);
                z.texto(nombre, Align::Min, &sitio, letra(17.0, t.texto).fuerte());
                let resto = caja(r.left() + 16.0, r.top() + 96.0, r.width() - 32.0, 74.0);
                z.parrafo(resto, detras, letra(12.0, t.medio()), 1.25, false);
            }
            Clase::Texto => {
                let entero = match (&self.entero, f.de) {
                    (Some((de, s)), De::Historial(id)) if elegida && *de == id => Some(s.trim_end()),
                    (_, De::Fijada(i)) if elegida => self.fijados.textos.get(i).map(|s| s.trim_end()),
                    _ => None,
                };
                let texto = entero.unwrap_or(&f.texto);
                let texto: String = texto.chars().take(3000).collect();
                let codigo = origen.is_some_and(|o| es_de_codigo(&o.clase));
                let l = letra(if codigo { 13.0 } else { 14.0 }, t.texto);
                let dentro = Rect::from_min_max(r.min + vec2(15.0, 15.0), r.max - vec2(15.0, 42.0));
                z.parrafo(dentro, &texto, l, 1.3, codigo);
            }
        }

        // De dónde vino y cuándo.
        if !matches!(f.clase, Clase::Imagen | Clase::Color(_)) {
            z.rect(caja(r.left(), r.bottom() - 33.0, r.width(), 1.0), 0.0, t.linea());
        }
        let fijada = matches!(f.de, De::Fijada(_));
        let renglon = r.bottom() - 26.0;
        let mut x = r.left() + 13.0;
        let app = origen.and_then(|o| con.entradas.de_ventana(&o.clase));
        if let Some(ruta) = app.and_then(|a| con.entradas.icono(&a.icono)) {
            if let Some(foto) = con.iconos.ver(&ruta) {
                let sitio = caja(r.left() + 11.0, r.bottom() - 25.0, 16.0, 16.0);
                z.imagen(sitio, 3.0, foto.nitida.id(), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), 1.0);
                x = sitio.right() + 7.0;
            }
            self.iconos.push(ruta);
        }
        let l = letra(11.0, if fijada { t.acento } else { t.tenue });
        let cuando = if fijada {
            String::new()
        } else {
            origen.map_or_else(String::new, |o| hace(o.cuando, con.ya).replace("hace ", ""))
        };
        let largo = if fijada { 14.0 } else { z.mide(&cuando, l) };
        let derecha = caja(r.right() - 12.0 - largo, renglon, largo, 18.0);
        match fijada {
            true => z.icono(derecha, '\u{f0403}', 12.0, t.acento),
            false => z.texto(derecha, Align::Max, &cuando, l),
        }
        let de = if fijada {
            "Fijado".to_owned()
        } else if f.clase == Clase::Imagen && (elegida || origen.is_none()) {
            f.info.clone()
        } else if let Some(o) = origen.filter(|o| !o.clase.is_empty()) {
            app.map_or_else(|| o.clase.clone(), |a| a.nombre.clone())
        } else {
            match f.clase {
                Clase::Enlace => "Enlace",
                Clase::Color(_) => "Color",
                Clase::Imagen => "Imagen",
                Clase::Texto => "Texto",
            }
            .to_owned()
        };
        let nombre = Rect::from_min_max(pos2(x, renglon), pos2(derecha.left() - 8.0, renglon + 18.0));
        z.texto(nombre, Align::Min, &de, letra(11.0, t.medio()));

        if sobre && !elegida {
            z.rect(r, REDONDEO, t.texto.gamma_multiply(0.05));
        }
        let (grosor, color) = match (elegida, sobre) {
            (true, _) => (2.0, t.acento),
            (_, true) => (1.0, t.texto.gamma_multiply(0.4)),
            _ => (1.0, t.filo()),
        };
        z.borde(r, REDONDEO, grosor, color);
    }
}

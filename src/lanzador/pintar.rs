//! El dibujo: una tarjeta en el centro, con lo que se escribe arriba, las filas y abajo lo que hace cada tecla.

use super::vista::Para;
use super::{Con, Dibujo, Fila, Lanzador, Que};
use crate::animar::Curva;
use crate::entrada::Entrada;
use crate::fotos::Fotos;
use crate::tema::Tinta;
use crate::zona::{Zona, caja, cubrir, letra};
use egui::{Align, Color32, Rect, pos2};

const ANCHO: f32 = 700.0;
/// Con la vista previa al lado.
const ANCHO_CON_VISTA: f32 = 1000.0;
const LISTA_CON_VISTA: f32 = 500.0;
const CAMPO: f32 = 62.0;
const FILA: f32 = 48.0;
const SECCION: f32 = 28.0;
const REJILLA: f32 = 104.0;
const PIE: f32 = 34.0;
/// Lo que mide como mucho lo de en medio.
const LISTA: f32 = 440.0;
const DENTRO: f32 = 10.0;

pub struct Pintada {
    pub espera: Option<f64>,
    pub encima: bool,
}

/// Dónde va cada fila, contando desde arriba de la lista, y los rótulos de las secciones.
fn colocar(filas: &[Fila], rejilla: usize, columnas: usize, ancho: f32) -> (Vec<Rect>, Vec<(f32, &'static str)>, f32) {
    let rejilla = rejilla.min(filas.len());
    let mut sitios = Vec::with_capacity(filas.len());
    let mut rotulos = Vec::new();
    let celda = ancho / columnas as f32;
    for i in 0..rejilla {
        sitios.push(caja((i % columnas) as f32 * celda, (i / columnas) as f32 * REJILLA, celda, REJILLA));
    }
    let mut y = rejilla.div_ceil(columnas) as f32 * REJILLA;
    let mut antes = "";
    for f in &filas[rejilla..] {
        if f.seccion != antes {
            antes = f.seccion;
            rotulos.push((y, antes));
            y += SECCION;
        }
        sitios.push(caja(0.0, y, ancho, FILA));
        y += FILA;
    }
    (sitios, rotulos, y)
}

/// Lo que hacen las teclas con la fila elegida.
fn pista(f: Option<&Fila>, dentro: bool) -> &'static str {
    if dentro {
        return "Enter  elegir     Esc  volver";
    }
    match f.map(|f| &f.que) {
        Some(Que::App(_)) => "Enter  abrir     Tab  más     Ctrl+F  barra",
        Some(Que::Archivo(..)) => "Enter  abrir     Ctrl+Enter  carpeta     Mayús+Enter  copiar ruta     Tab  más",
        Some(Que::Emoji(_)) => "Enter  pegar     Mayús+Enter  copiar",
        Some(Que::Copiar(_)) => "Enter  copiar",
        _ => "Enter  elegir     Esc  cerrar",
    }
}

impl Lanzador {
    #[allow(clippy::too_many_arguments)]
    pub fn pintar(
        &mut self,
        z: &Zona,
        t: &Tinta,
        e: &Entrada,
        con: &Con,
        fotos: &Fotos,
        grandes: &Fotos,
        ahora: f64,
    ) -> Pintada {
        self.an.empezar(ahora);
        if self.abierto() {
            self.atender(e, ahora, con);
        }

        // Sin nada escrito, la rejilla; con resultados, la lista y a su derecha la vista previa.
        let con_vista = self.dentro.is_some() || !self.campo.texto.is_empty();
        let v = self.an.hacia(("vista",), con_vista as u8 as f32, 0.16, Curva::Salir);
        let tope = z.todo.width() - 40.0;
        let ancho = (ANCHO + (ANCHO_CON_VISTA - ANCHO) * v).min(tope);
        let de_la_vista = ((ANCHO_CON_VISTA.min(tope) - 42.0) * 0.46).round();
        let ancho_de_lista = ancho - (de_la_vista + 14.0) * v;
        let columnas = self.columnas();
        let (sitios, rotulos, alto) = colocar(&self.filas, self.rejilla, columnas, ancho_de_lista - 2.0 * DENTRO);
        let cabe = z.todo.height() - 200.0;
        // Con la vista previa, la tarjeta no cambia de alto según cuántos resultados haya.
        let ve = if con_vista { LISTA_CON_VISTA.min(cabe) } else { alto.min(LISTA).min(cabe) }.max(0.0);
        // Arriba no se mueve: al escribir solo cambia por abajo.
        let arriba = ((z.todo.height() - CAMPO - LISTA - PIE) / 2.0).max(40.0).round();
        let x = ((z.todo.width() - ancho) / 2.0).round();
        let lleno = if ve > 0.0 { ve + 6.0 } else { 0.0 };
        let tarjeta = caja(x, arriba, ancho, CAMPO + lleno + PIE);
        self.tarjeta = Some(tarjeta);
        z.sombra(tarjeta, 20.0, 1.0);
        z.superficie(tarjeta, 20.0, t.colgante(), t.filo());

        // Lo que se escribe.
        let hueco = caja(x + 56.0, arriba + 6.0, ancho - 76.0, CAMPO - 12.0);
        let lupa = match self.campo.texto.trim().chars().next() {
            Some('>') => '\u{f018d}',
            Some('=') => '\u{f00ec}',
            Some(':') => '\u{f01f5}',
            Some('?') => '\u{f059f}',
            Some('/') => '\u{f0214}',
            Some('+') => '\u{f0415}',
            _ if self.dentro.is_some() => '\u{f004d}',
            _ => '\u{f0349}',
        };
        z.icono(caja(x + 16.0, arriba, 30.0, CAMPO), lupa, 22.0, t.acento);
        let de = self.dentro.as_ref().map(|f| format!("Qué hacer con {}", f.titulo));
        let pide = de.as_deref().unwrap_or("Buscar apps, archivos, cuentas…");
        self.campo.pintar(z, hueco, letra(19.0, t.texto), (pide, t.tenue), true, ahora);
        if ve > 0.0 {
            z.rect(caja(x + 14.0, arriba + CAMPO - 1.0, ancho - 28.0, 1.0), 0.0, t.linea());
        }

        // Que la elegida se vea, con su rótulo.
        if self.ver
            && let Some(s) = sitios.get(self.elegida)
        {
            let primera = self.elegida == 0;
            let desde = if primera { 0.0 } else { s.top() - SECCION };
            self.desplaza = self.desplaza.min(desde.max(0.0)).max(s.bottom() - ve);
            self.ver = false;
        }
        self.desplaza = self.desplaza.clamp(0.0, (alto - ve).max(0.0));

        let vista = caja(x + DENTRO, arriba + CAMPO + 2.0, ancho_de_lista - 2.0 * DENTRO, ve);
        let dentro = z.recortada(vista);
        let origen = vista.min.to_vec2() - egui::vec2(0.0, self.desplaza);
        for (y, r) in rotulos {
            let caja_del_rotulo = caja(8.0, y + 4.0, 300.0, SECCION - 4.0).translate(origen);
            if caja_del_rotulo.intersects(vista) && !r.is_empty() {
                dentro.texto(caja_del_rotulo, Align::Min, r, letra(12.0, t.tenue).fuerte());
            }
        }
        self.zonas.clear();
        self.fotos.clear();
        self.fotos_grandes.clear();
        self.botones.clear();
        let mut encima = false;
        for (i, (f, s)) in self.filas.iter().zip(&sitios).enumerate() {
            let s = s.translate(origen);
            if !s.intersects(vista) {
                continue;
            }
            self.zonas.push((s.intersect(vista), i));
            encima |= e.raton.is_some_and(|p| s.intersect(vista).contains(p));
            let elegida = i == self.elegida;
            let v = self.an.hacia(("fila", &f.titulo, &f.sub, i), elegida as u8 as f32, 0.12, Curva::Salir);
            let fondo = s.shrink2(egui::vec2(2.0, 1.0));
            if v > 0.0 {
                dentro.rect(fondo, 12.0, t.acento.gamma_multiply(v));
            }
            let tono = |a: Color32, b: Color32| a.lerp_to_gamma(b, v);
            let (texto, tenue) = (tono(t.texto, t.en_acento), tono(t.tenue, t.en_acento.gamma_multiply(0.75)));
            let rejilla = i < self.rejilla;
            let icono = if rejilla {
                Rect::from_center_size(pos2(s.center().x, s.top() + 40.0), egui::Vec2::splat(52.0))
            } else {
                caja(s.left() + 12.0, s.center().y - 16.0, 32.0, 32.0)
            };
            let marca = tono(t.acento, t.en_acento);
            match &f.dibujo {
                Dibujo::Foto(nombre) => {
                    let ruta = if nombre.starts_with('/') { Some(nombre.clone()) } else { con.entradas.icono(nombre) };
                    let foto = ruta.as_deref().and_then(|r| fotos.ver(r));
                    match foto {
                        Some(foto) => {
                            let [a, b] = foto.nitida.resolution();
                            let proporcion = a as f32 / b.max(1) as f32;
                            // Un icono entero; una imagen, recortada a su hueco.
                            dentro.imagen(icono, 6.0, foto.nitida.id(), cubrir(proporcion, 1.0), 1.0);
                        }
                        None => dentro.icono(icono, '\u{f08c6}', icono.width() * 0.8, marca),
                    }
                    self.fotos.extend(ruta);
                }
                Dibujo::Letra(c) => dentro.icono(icono, *c, 22.0, marca),
                Dibujo::Emoji(c) => dentro.emoji(icono, c, 24.0),
                Dibujo::Color([r, g, b]) => {
                    let c = icono.shrink(3.0);
                    dentro.rect(c, 8.0, Color32::from_rgb(*r, *g, *b));
                    dentro.borde(c, 8.0, 1.0, t.filo());
                }
            }
            if rejilla {
                let nombre = caja(s.left() + 6.0, s.top() + 72.0, s.width() - 12.0, 20.0);
                dentro.texto(nombre, Align::Center, &f.titulo, letra(12.5, texto).fuerte());
                // Con una ventana abierta.
                if f.sub == "Abierta" {
                    dentro.circulo(pos2(s.center().x, s.bottom() - 8.0), 2.0, marca);
                }
                continue;
            }
            let derecha = if f.sub.is_empty() { 0.0 } else { dentro.mide(&f.sub, letra(12.0, tenue)).min(260.0) };
            let titulo = caja(s.left() + 56.0, s.top(), s.width() - 56.0 - derecha - 28.0, FILA);
            dentro.texto(titulo, Align::Min, &f.titulo, letra(15.0, texto));
            if derecha > 0.0 {
                let sub = caja(s.right() - 14.0 - derecha, s.top(), derecha, FILA);
                dentro.texto(sub, Align::Max, &f.sub, letra(12.0, tenue));
            }
        }
        if self.filas.is_empty() && !self.campo.texto.is_empty() {
            self.desplaza = 0.0;
        }

        if con_vista {
            let fila = self.filas.get(self.elegida);
            let que = fila.map_or_else(String::new, |f| match f.que {
                // La cuenta cambia al escribir: es la misma vista.
                Que::Copiar(_) | Que::Web(_) | Que::Orden(_) | Que::Tarea(_) => String::new(),
                _ => format!("{}\n{}", f.titulo, f.sub),
            });
            if que != self.ensenada.0 {
                self.ensenada = (que, ahora);
            }
            let entra = Curva::Salir.en(((ahora - self.ensenada.1) / 0.16) as f32);
            let marco = Rect::from_min_max(
                pos2(x + ancho_de_lista + 4.0, arriba + CAMPO + 8.0),
                pos2(x + ancho_de_lista + 4.0 + de_la_vista, tarjeta.bottom() - PIE),
            );
            let para = Para { t, con, sellos: fotos, grandes, raton: e.raton };
            self.vista(&z.recortada(tarjeta), marco, &para, (0.25 + 0.75 * entra) * v);
            encima |= self.botones.iter().any(|b| e.raton.is_some_and(|p| b.0.contains(p)));
            self.an.sigue |= entra < 1.0;
        }

        let pie = caja(x + 20.0, tarjeta.bottom() - PIE, ancho - 40.0, PIE - 4.0);
        let pistas = pista(self.filas.get(self.elegida), self.dentro.is_some());
        z.texto(pie, Align::Center, pistas, letra(11.5, t.tenue));

        let parpadea = self.campo.parpadea(ahora);
        let espera = if self.an.sigue { ahora } else { parpadea };
        Pintada { espera: Some(espera), encima }
    }
}

//! El dibujo y lo que hace cada clic. Se dibuja en sus medidas y, si el monitor es pequeño, se encoge entero.

use super::datos::{self, CHIPS, FUENTES, Reparto, SITIOS, ZONAS};
use super::{Ajustes, Haz, SECCIONES, Seccion};
use crate::animar::Curva;
use crate::color::{con_alfa, entre};
use crate::entrada::{Entrada, Tecla};
use crate::entradas::Entradas;
use crate::escritorio::Escritorio;
use crate::fotos::Fotos;
use crate::lanzador::plano;
use crate::tema::Tinta;
use crate::zona::{Letra, Peso, Zona, caja, cubrir, letra};
use egui::{Align, Color32, Pos2, Rect, Vec2, pos2, vec2};
use serde_json::{Value, json};

const ANCHO: f32 = 1180.0;
const ALTO: f32 = 700.0;
const RATO: f32 = 0.16;

pub struct Con<'a> {
    pub t: &'a Tinta,
    pub ajustes: &'a Value,
    pub monitores: &'a [String],
    pub escritorio: &'a Escritorio,
    pub entradas: &'a Entradas,
    pub iconos: &'a Fotos,
    pub reparto: &'a dyn Fn(&str) -> Reparto,
    /// Las conversaciones y apps silenciadas: clave y nombre.
    pub muda: Vec<(String, String)>,
    pub callada: bool,
    pub horario: (bool, i64, i64),
    pub quickshell: bool,
}

pub struct Pintada {
    pub espera: Option<f64>,
    pub encima: bool,
}

/// Lo de un cuadro: dónde se dibuja y lo que ha hecho el ratón, ya en las medidas del dibujo.
struct Cuadro<'a> {
    z: Zona,
    t: &'a Tinta,
    raton: Option<Pos2>,
    clic: Option<Pos2>,
    abajo: Option<Pos2>,
    suelta: Option<(Pos2, Pos2)>,
    encima: bool,
}

fn ruta(s: &str) -> Vec<String> {
    s.split('.').map(str::to_owned).collect()
}

fn hora(m: i64) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn nombre_de(chip: &str) -> &str {
    CHIPS.iter().find(|c| c.0 == chip).map_or(chip, |c| c.1)
}

impl Cuadro<'_> {
    fn sobre(&self, r: Rect) -> bool {
        self.raton.is_some_and(|p| r.contains(p))
    }

    /// Si se ha pulsado ahí; y con el ratón encima, el cursor es la mano.
    fn pulsado(&mut self, r: Rect) -> bool {
        self.encima |= self.sobre(r);
        let si = self.clic.is_some_and(|p| r.contains(p));
        if si {
            self.clic = None;
        }
        si
    }

    fn txt(&self, r: Rect, s: &str, mide: f32, c: Color32) {
        self.z.texto(r, Align::Min, s, letra(mide, c));
    }
    fn fuerte(&self, r: Rect, s: &str, mide: f32, c: Color32) {
        self.z.texto(r, Align::Min, s, letra(mide, c).fuerte());
    }
    fn centro(&self, r: Rect, s: &str, mide: f32, c: Color32) {
        self.z.texto(r, Align::Center, s, letra(mide, c).de(Peso::Medio));
    }
    fn medio(&self, mide: f32) -> Letra {
        letra(mide, self.t.texto).de(Peso::Medio)
    }
}

impl Ajustes {
    /// Un botón redondeado que se enciende poco a poco. Devuelve si se ha pulsado.
    fn boton(&mut self, c: &mut Cuadro, id: &str, r: Rect, puesto: bool, redondeo: f32) -> (bool, Color32) {
        let sobre = self.an.si((id, "sobre"), c.sobre(r), RATO);
        let si = self.an.si((id, "puesto"), puesto, RATO);
        let fondo = entre(entre(c.t.sutil(), c.t.encima(), sobre), entre(c.t.acento, c.t.acento_encima(), sobre), si);
        let hundido = c.abajo.is_some_and(|p| r.contains(p)) && c.sobre(r);
        let e = self.an.hacia((id, "hunde"), if hundido { 0.95 } else { 1.0 }, 0.1, Curva::Salir);
        let z = c.z.escalada(r.center(), e);
        z.rect(r, redondeo, fondo);
        (c.pulsado(r), entre(c.t.texto, c.t.en_acento, si))
    }

    fn ficha(
        &mut self,
        c: &mut Cuadro,
        id: &str,
        Pos2 { x, y }: Pos2,
        s: &str,
        g: Option<char>,
        puesta: bool,
    ) -> (bool, f32) {
        let ic = if g.is_some() { 20.0 } else { 0.0 };
        let w = c.z.mide(s, c.medio(13.0)) + ic + 24.0;
        let r = caja(x, y, w, 32.0);
        let (si, color) = self.boton(c, id, r, puesta, 16.0);
        if let Some(g) = g {
            c.z.icono(caja(x + 11.0, y + 9.0, 14.0, 14.0), g, 14.0, color);
        }
        c.centro(caja(x + 12.0 + ic, y, w - 24.0 - ic, 32.0), s, 13.0, color);
        (si, w)
    }

    /// Fichas en filas dentro de `ancho`. Devuelve la pulsada y dónde acaban.
    fn fichas(
        &mut self,
        c: &mut Cuadro,
        id: &str,
        en: Pos2,
        ancho: f32,
        v: &[(String, String, bool)],
    ) -> (Option<String>, f32) {
        let (mut x, mut y, mut pulsada) = (en.x, en.y, None);
        for (clave, texto, puesta) in v {
            let w = c.z.mide(texto, c.medio(13.0)) + 24.0;
            if x + w > en.x + ancho && x > en.x {
                (x, y) = (en.x, y + 38.0);
            }
            if self.ficha(c, &format!("{id}.{clave}"), pos2(x, y), texto, None, *puesta).0 {
                pulsada = Some(clave.clone());
            }
            x += w + 6.0;
        }
        (pulsada, y + 32.0)
    }

    /// Opciones juntas, una puesta. Devuelve la que se pulse.
    fn segmentos(&mut self, c: &mut Cuadro, id: &str, r: Rect, op: &[&str], puesta: Option<usize>) -> Option<usize> {
        c.z.rect(r, 10.0, c.t.sutil());
        let w = (r.width() - 6.0) / op.len() as f32;
        let mut pulsada = None;
        for (i, s) in op.iter().enumerate() {
            let b = caja(r.left() + 3.0 + w * i as f32, r.top() + 3.0, w, r.height() - 6.0);
            let si = self.an.si((id, i, "puesto"), puesta == Some(i), RATO);
            let sobre = self.an.si((id, i, "sobre"), c.sobre(b), RATO);
            c.z.rect(b, 8.0, con_alfa(c.t.texto, 0.1 * sobre));
            c.z.rect(b, 8.0, c.t.acento.gamma_multiply(si));
            c.centro(b, s, 12.5, entre(c.t.texto, c.t.en_acento, si));
            if c.pulsado(b) {
                pulsada = Some(i);
            }
        }
        pulsada
    }

    /// Una línea con su interruptor. Devuelve si se ha pulsado.
    fn interruptor(&mut self, c: &mut Cuadro, id: &str, r: Rect, texto: &str, si: bool) -> bool {
        c.txt(caja(r.left(), r.top(), r.width() - 50.0, r.height()), texto, 13.5, c.t.texto);
        let k = self.an.si((id, "interruptor"), si, RATO);
        let b = caja(r.right() - 40.0, r.center().y - 11.0, 40.0, 22.0);
        c.z.rect(b, 11.0, entre(c.t.linea(), c.t.acento, k));
        c.z.circulo(pos2(b.left() + 11.0 + 18.0 * k, b.center().y), 8.0, entre(c.t.texto, c.t.en_acento, k));
        c.pulsado(r)
    }

    /// Un botón con un icono.
    fn redondo(&mut self, c: &mut Cuadro, id: &str, r: Rect, g: char) -> bool {
        let (si, color) = self.boton(c, id, r, false, 9.0);
        c.z.icono(r, g, 15.0, color);
        si
    }

    fn hueco(&mut self, c: &mut Cuadro, n: u8, r: Rect, pista: &str, ahora: f64) {
        let escribe = self.foco == n;
        c.z.rect(r, 10.0, c.t.sutil());
        let borde = self.an.si(("hueco", n), escribe, RATO);
        c.z.borde(r, 10.0, 1.0, c.t.acento.gamma_multiply(0.6 * borde));
        let dentro = caja(r.left() + 12.0, r.top(), r.width() - 24.0, r.height());
        let campo = match n {
            1 => &self.apps,
            2 => &self.motor,
            3 => &self.galeria,
            _ => &self.busca,
        };
        campo.pintar(&c.z, dentro, letra(13.0, c.t.texto), (pista, c.t.tenue), escribe, ahora);
        if c.pulsado(r) {
            self.foco = n;
        }
    }

    fn poner(&mut self, r: &str, v: Value) {
        self.haz.push(Haz::Poner(ruta(r), Some(v)));
    }

    fn a_seccion(&mut self, s: Seccion, ahora: f64) {
        if self.seccion != s {
            (self.seccion, self.cambio, self.foco, self.chip) = (s, ahora, 0, None);
        }
    }

    fn teclas(&mut self, e: &Entrada, con: &Con, ahora: f64) {
        for t in &e.teclas {
            match t.cual {
                Tecla::Escape if !self.busca.texto.is_empty() => self.busca.vaciar(),
                Tecla::Escape if self.chip.is_some() || self.fuente.is_some() => {
                    (self.chip, self.fuente) = (None, None)
                }
                Tecla::Escape => self.cerrar(),
                Tecla::Aceptar if t.texto != " " && self.foco >= 2 => {
                    let (clave, v) = if self.foco == 2 {
                        ("commands.themes", self.motor.texto.trim())
                    } else {
                        ("commands.gallery", self.galeria.texto.trim())
                    };
                    self.haz.push(Haz::Poner(ruta(clave), (!v.is_empty()).then(|| v.into())));
                    self.foco = 0;
                }
                Tecla::Aceptar if t.texto != " " && !self.busca.texto.is_empty() => {
                    if let Some(s) = self.encontrados(con).first().map(|f| f.0) {
                        self.busca.vaciar();
                        self.a_seccion(s, ahora);
                    }
                }
                _ if t.texto == "\t"
                    || matches!(t.cual, Tecla::Derecha | Tecla::Izquierda)
                        && self.busca.texto.is_empty()
                        && self.foco == 0 =>
                {
                    let i = SECCIONES.iter().position(|s| s.0 == self.seccion).unwrap_or(0);
                    let paso = if t.cual == Tecla::Izquierda || t.mayus { SECCIONES.len() - 1 } else { 1 };
                    self.a_seccion(SECCIONES[(i + paso) % SECCIONES.len()].0, ahora);
                }
                _ => self.campo().tecla(t, ahora),
            }
        }
    }

    /// Los ajustes que casan con lo que se busca: dónde están y cómo se llaman.
    fn encontrados(&self, con: &Con) -> Vec<(Seccion, String)> {
        use Seccion::*;
        const TODOS: [(Seccion, &str, &str); 17] = [
            (Barra, "Forma de la barra", "borde flotante islas"),
            (Barra, "Agrupar indicadores", "juntos panel"),
            (Barra, "Onda junto a la canción", "musica"),
            (Barra, "Colores de la portada", "musica caratula"),
            (Barra, "Qué muestra cada barra", "izquierda centro derecha ocultos"),
            (Barra, "Escritorios de cada monitor", "espacios workspaces"),
            (Avisos, "Posición de los avisos", "arriba abajo esquina"),
            (Avisos, "Tamaño de los avisos", "compacto normal"),
            (Avisos, "Avisos a pantalla completa", "mini ocultar juego"),
            (Avisos, "Cada aviso por separado", "apagar probar"),
            (Notificaciones, "No molestar", "silencio horario noche"),
            (Notificaciones, "Notificaciones a pantalla completa", "criticas ocultar"),
            (Notificaciones, "Agrupar notificaciones", "tiempo segundos"),
            (Notificaciones, "Silenciados", "silencio conversacion app"),
            (Atajos, "Atajos de aplicaciones", "dock anadir apps"),
            (Temas, "Tema siguiente o anterior", "colores"),
            (Temas, "Programas de temas y fondos", "galeria motor"),
        ];
        let q = plano(self.busca.texto.trim());
        let casa = |s: &str| plano(s).contains(&q);
        let mut v: Vec<(Seccion, String)> =
            TODOS.iter().filter(|a| casa(a.1) || casa(a.2)).map(|a| (a.0, a.1.to_owned())).collect();
        v.extend(FUENTES.iter().filter(|f| casa(f.1)).map(|f| (Avisos, format!("Aviso: {}", f.1))));
        v.extend(CHIPS.iter().filter(|c| casa(c.1)).map(|c| (Barra, format!("Barra: {}", c.1))));
        v.extend(con.muda.iter().filter(|m| casa(&m.1)).map(|m| (Notificaciones, m.1.clone())));
        v
    }

    pub fn pintar(&mut self, z: &Zona, e: &Entrada, con: &Con, ahora: f64) -> Pintada {
        self.an.empezar(ahora);
        if self.desde.is_none_or(|d| ahora == d) && self.motor.texto.is_empty() && self.galeria.texto.is_empty() {
            self.motor.poner(con.ajustes["commands"]["themes"].as_str().unwrap_or(""));
            self.galeria.poner(con.ajustes["commands"]["gallery"].as_str().unwrap_or(""));
        }
        self.girada = e.rueda;
        if self.abierto() {
            self.teclas(e, con, ahora);
        }
        let t = con.t;
        z.rect(z.todo, 0.0, t.telon().gamma_multiply(0.45));
        let escala = ((z.todo.width() - 32.0) / ANCHO).min((z.todo.height() - 32.0) / ALTO).min(1.0);
        let centro = z.todo.center();
        let en = |p: Pos2| centro + (p - centro) / escala;
        let atiende = self.abierto();
        let r = Rect::from_center_size(centro, vec2(ANCHO, ALTO));
        let mut c = Cuadro {
            z: z.escalada(centro, escala),
            t,
            raton: e.raton.map(en),
            clic: e.clics.first().copied().map(en).filter(|_| atiende),
            abajo: e.abajo.map(en),
            suelta: e.sueltas.first().map(|&(a, b)| (en(a), en(b))).filter(|_| atiende),
            encima: false,
        };
        if c.clic.is_some_and(|p| !r.contains(p)) {
            self.cerrar();
        }
        c.z.sombra(r, 24.0, 1.0);
        c.z.superficie(r, 24.0, t.colgante(), t.filo());
        self.cabecera(&mut c, con, r, ahora);
        self.pestanas(&mut c, r, ahora);

        let entra = Curva::Salir.en(((ahora - self.cambio) / 0.18) as f32);
        let entera = c.z.clone();
        c.z = entera.opaca(entra);
        let mini = caja(r.left() + 24.0, r.top() + 124.0, 752.0, 423.0);
        let lado = caja(r.left() + 800.0, r.top() + 72.0, ANCHO - 824.0, ALTO - 96.0);
        c.z.rect(lado, 16.0, t.sutil().gamma_multiply(0.75));
        let debajo = caja(mini.left(), mini.bottom() + 16.0, mini.width(), r.bottom() - mini.bottom() - 34.0);
        self.miniatura(&mut c, con, mini, debajo);
        let lado = lado.shrink2(vec2(16.0, 14.0));
        if self.busca.texto.trim().is_empty() {
            match self.seccion {
                Seccion::Barra => self.de_la_barra(&mut c, con, lado),
                Seccion::Avisos => self.de_los_avisos(&mut c, con, lado),
                Seccion::Notificaciones => self.de_las_notas(&mut c, con, lado),
                Seccion::Atajos => self.de_los_atajos(&mut c, con, lado, debajo, ahora),
                Seccion::Temas => self.de_los_temas(&mut c, con, lado, ahora),
            }
        } else {
            self.resultados(&mut c, con, lado, ahora);
        }

        let mut espera = self.campo().parpadea(ahora);
        if self.an.sigue || entra < 1.0 || !self.haz.is_empty() {
            espera = ahora;
        }
        Pintada { espera: Some(espera), encima: c.encima }
    }

    fn cabecera(&mut self, c: &mut Cuadro, con: &Con, r: Rect, ahora: f64) {
        let t = con.t;
        c.z.icono(caja(r.left() + 24.0, r.top() + 22.0, 24.0, 24.0), '\u{f0493}', 20.0, t.texto);
        c.fuerte(caja(r.left() + 58.0, r.top() + 20.0, 140.0, 28.0), "Ajustes", 19.0, t.texto);
        self.hueco(c, 0, caja(r.right() - 350.0, r.top() + 18.0, 290.0, 34.0), "Buscar un ajuste", ahora);
        if self.redondo(c, "cerrar", caja(r.right() - 48.0, r.top() + 19.0, 32.0, 32.0), '\u{f0156}') {
            self.cerrar();
        }
        // Los monitores: cuál se ve en la miniatura y de quién es la barra que se cambia.
        let mut nombres: Vec<&str> = con.monitores.iter().map(String::as_str).take(4).collect();
        nombres.push("Los demás");
        let puesto = match &self.barra_de {
            Some(m) => con.monitores.iter().position(|n| n == m),
            None => Some(nombres.len() - 1),
        };
        let ancho = 104.0 * nombres.len() as f32;
        let seg = caja(r.left() + 200.0, r.top() + 19.0, ancho.min(520.0), 32.0);
        if let Some(i) = self.segmentos(c, "monitor", seg, &nombres, puesto) {
            self.barra_de = con.monitores.get(i).filter(|_| i < nombres.len() - 1).cloned();
            self.chip = None;
        }
    }

    fn pestanas(&mut self, c: &mut Cuadro, r: Rect, ahora: f64) {
        let mut x = r.left() + 24.0;
        for (s, nombre, g, clave) in SECCIONES {
            let (si, w) = self.ficha(c, clave, pos2(x, r.top() + 76.0), nombre, Some(g), self.seccion == s);
            if si {
                self.busca.vaciar();
                self.a_seccion(s, ahora);
            }
            x += w + 8.0;
        }
    }

    // ---------- la miniatura ----------

    fn miniatura(&mut self, c: &mut Cuadro, con: &Con, m: Rect, debajo: Rect) {
        let t = con.t;
        c.z.rect(m, 16.0, con_alfa(t.barra, 0.7));
        c.z.borde(m, 16.0, 1.0, t.filo());
        let ahora = self.an.ahora;
        self.barra_en_pequeno(c, con, m, debajo);

        // La notificación, arriba a la derecha.
        let n = caja(m.right() - 208.0, m.top() + 52.0, 196.0, 64.0);
        let elegida = self.an.si("mini.nota", self.seccion == Seccion::Notificaciones, RATO);
        c.z.rect(n, 10.0, entre(t.sutil(), t.encima(), self.an.si("mini.nota.sobre", c.sobre(n), RATO)));
        c.z.borde(n.expand(3.0), 13.0, 2.0, t.acento.gamma_multiply(elegida));
        c.z.icono(caja(n.left() + 10.0, n.top() + 12.0, 16.0, 16.0), '\u{f009a}', 15.0, t.medio());
        c.fuerte(
            caja(n.left() + 34.0, n.top() + 10.0, 150.0, 20.0),
            if con.callada { "No molestar" } else { "Notificación" },
            12.0,
            t.texto,
        );
        c.z.rect(caja(n.left() + 34.0, n.top() + 38.0, 140.0, 6.0), 3.0, t.linea());
        if c.pulsado(n) {
            self.a_seccion(Seccion::Notificaciones, ahora);
        }

        // El aviso, en su sitio; en su sección, también los demás.
        let fuente = self.fuente.clone().filter(|_| self.seccion == Seccion::Avisos);
        let general = datos::sitio(&con.ajustes["osd"]["position"]);
        let suya = fuente.as_deref().and_then(|f| con.ajustes["osd"]["sources"][f]["position"].as_str());
        let puesto = suya.map_or(general, |s| datos::sitio(&json!(s)));
        let chico = con.ajustes["osd"]["size"] == "compact";
        let tam = if chico { vec2(120.0, 32.0) } else { vec2(196.0, 48.0) };
        let caja_de = |sitio: &str| {
            let x = if sitio.ends_with("left") {
                m.left() + 12.0
            } else if sitio.ends_with("right") {
                m.right() - 12.0 - tam.x
            } else {
                m.center().x - tam.x / 2.0
            };
            let arriba = if sitio == "top-right" { m.top() + 128.0 } else { m.top() + 52.0 };
            let y = if sitio.starts_with("top") { arriba } else { m.bottom() - 14.0 - tam.y };
            Rect::from_min_size(pos2(x, y), tam)
        };
        let o = caja_de(puesto);
        let arrastrado = c.abajo.filter(|p| o.contains(*p)).and_then(|de| c.raton.map(|a| a - de));
        let en_avisos = self.an.si("mini.aviso", self.seccion == Seccion::Avisos, RATO);
        let mut nuevo = None;
        for s in SITIOS {
            let h = caja_de(s);
            if s != puesto && en_avisos > 0.0 {
                let sobre = self.an.si(("mini.sitio", s), c.sobre(h), RATO);
                let z = c.z.opaca(en_avisos);
                z.rect(h, 12.0, con_alfa(t.texto, 0.1 * sobre));
                z.borde(h, 12.0, 1.0, t.linea());
                z.icono(h, '\u{f0415}', 13.0, t.tenue);
                if c.pulsado(h) {
                    nuevo = Some(s);
                }
            }
        }
        if let Some((de, a)) = c.suelta
            && o.contains(de)
            && de.distance(a) > 8.0
        {
            nuevo = SITIOS
                .into_iter()
                .min_by(|x, y| caja_de(x).center().distance(a).total_cmp(&caja_de(y).center().distance(a)));
        }
        let va = arrastrado.filter(|d| d.length() > 8.0).unwrap_or(Vec2::ZERO);
        let ov = o.translate(va);
        c.z.rect(ov, 14.0, entre(t.sutil(), t.encima(), self.an.si("mini.aviso.sobre", c.sobre(o), RATO)));
        c.z.borde(ov.expand(3.0), 17.0, 2.0, t.acento.gamma_multiply(en_avisos));
        c.z.icono(caja(ov.left() + 12.0, ov.center().y - 8.0, 16.0, 16.0), '\u{f02fc}', 15.0, t.medio());
        let raya = caja(ov.left() + 40.0, ov.center().y - 2.5, ov.width() - 56.0, 5.0);
        c.z.rect(raya, 2.5, t.linea());
        c.z.rect(caja(raya.left(), raya.top(), raya.width() * 0.6, 5.0), 2.5, t.texto);
        if c.pulsado(o) {
            self.a_seccion(Seccion::Avisos, ahora);
        }
        if let Some(s) = nuevo {
            match &fuente {
                Some(f) => self.poner(&format!("osd.sources.{f}.position"), s.into()),
                None => self.poner("osd.position", s.into()),
            }
            self.a_seccion(Seccion::Avisos, ahora);
        }
        let pista = match self.seccion {
            Seccion::Barra => "Pulsa o arrastra los elementos de la barra",
            Seccion::Avisos => "Pulsa un sitio o arrastra el aviso",
            _ => "Pulsa una parte para cambiarla",
        };
        c.z.texto(caja(m.left(), m.center().y - 12.0, m.width(), 24.0), Align::Center, pista, letra(13.0, t.tenue));
    }

    /// La barra del monitor elegido, con sus tres zonas. En su sección se arrastran los elementos, también a los ocultos.
    fn barra_en_pequeno(&mut self, c: &mut Cuadro, con: &Con, m: Rect, debajo: Rect) {
        let t = con.t;
        let en_barra = self.seccion == Seccion::Barra;
        let monitor = self.barra_de.clone().unwrap_or_else(|| "default".to_owned());
        let mut reparto = (con.reparto)(&monitor);
        let estilo = con.ajustes["bar"]["style"].as_str().unwrap_or("edge");
        let margen = if estilo == "float" || estilo == "islands" { 8.0 } else { 0.0 };
        let b = caja(m.left() + margen, m.top() + margen, m.width() - 2.0 * margen, 28.0);
        let fondo = t.sutil();
        match estilo {
            "islands" => {}
            "float" => c.z.rect(b, 9.0, fondo),
            _ => c.z.rect(caja(b.left() + 1.0, b.top() + 1.0, b.width() - 2.0, b.height()), 4.0, fondo),
        }
        let elegida = self.an.si("mini.barra", en_barra, RATO);
        c.z.borde(b.expand(3.0), 12.0, 2.0, t.acento.gamma_multiply(elegida));

        // Cuánto ocupa cada uno, y de ahí dónde va.
        let chica = letra(11.0, t.texto);
        let anchos: Vec<Vec<f32>> =
            reparto.iter().map(|z| z.iter().map(|s| c.z.mide(nombre_de(s), chica) + 12.0).collect()).collect();
        let total: f32 = anchos.iter().flatten().map(|a| a + 3.0).sum();
        let aprieta = ((b.width() - 36.0) / total).min(1.0);
        let largo = |i: usize| anchos[i].iter().map(|a| a * aprieta + 3.0).sum::<f32>();
        // El del centro se aparta si un lado es muy largo.
        let (izquierda, derecha) = (b.left() + 5.0, b.right() - 5.0 - largo(2));
        let medio = (b.center().x - largo(1) / 2.0).min(derecha - largo(1) - 8.0).max(izquierda + largo(0) + 8.0);
        let inicios = [izquierda, medio, derecha];
        let mut sitios: Vec<(String, usize, usize, Rect)> = Vec::new();
        for (i, zona) in reparto.iter().enumerate() {
            let mut x = inicios[i];
            if estilo == "islands" && !zona.is_empty() {
                c.z.rect(caja(x - 4.0, b.top(), largo(i) + 5.0, b.height()), 9.0, fondo);
            }
            for (j, s) in zona.iter().enumerate() {
                let w = anchos[i][j] * aprieta;
                sitios.push((s.clone(), i, j, caja(x, b.top() + 4.0, w, 20.0)));
                x += w + 3.0;
            }
        }
        // Los ocultos, debajo de la miniatura.
        let visibles = |s: &str| reparto.iter().any(|z| z.iter().any(|c| c == s));
        let mut ocultos: Vec<(String, Rect)> = Vec::new();
        if en_barra {
            c.txt(caja(debajo.left(), debajo.top(), 100.0, 20.0), "Ocultos", 12.0, t.tenue);
            let (mut x, mut y) = (debajo.left(), debajo.top() + 26.0);
            for (s, nombre) in CHIPS.into_iter().filter(|(s, _)| !visibles(s)) {
                let w = c.z.mide(nombre, c.medio(13.0)) + 24.0;
                if x + w > debajo.right() {
                    (x, y) = (debajo.left(), y + 36.0);
                }
                ocultos.push((s.to_owned(), caja(x, y, w, 32.0)));
                x += w + 6.0;
            }
        }
        let cogido = c.abajo.filter(|_| en_barra).and_then(|p| {
            let de_la_barra = sitios.iter().find(|s| s.3.contains(p)).map(|s| (s.0.clone(), s.3));
            de_la_barra.or_else(|| ocultos.iter().find(|o| o.1.contains(p)).cloned()).map(|x| (x, p))
        });
        let arrastrando = cogido.as_ref().filter(|(_, de)| c.raton.is_some_and(|a| a.distance(*de) > 6.0));

        for (s, _, _, r) in &sitios {
            let puesto = self.an.si(("mini.chip", s), self.chip.as_deref() == Some(s) && en_barra, RATO);
            let sobre = self.an.si(("mini.chip.sobre", s), en_barra && c.sobre(*r), RATO);
            let ido = arrastrando.is_some_and(|a| a.0.0 == *s);
            let z = c.z.opaca(if ido { 0.3 } else { 1.0 });
            z.rect(*r, 6.0, entre(entre(t.sutil(), t.encima(), sobre), t.acento, puesto));
            z.texto(
                r.shrink2(vec2(4.0, 0.0)),
                Align::Center,
                nombre_de(s),
                letra(11.0, entre(t.texto, t.en_acento, puesto)),
            );
            c.encima |= en_barra && c.sobre(*r);
        }
        for (s, r) in &ocultos {
            let puesto = self.chip.as_deref() == Some(s);
            let (_, color) = self.boton(c, &format!("oculto.{s}"), *r, puesto, 16.0);
            c.centro(*r, nombre_de(s), 13.0, color);
        }

        // Dónde caería lo que se lleva.
        let destino = |p: Pos2| -> Option<(Option<usize>, usize)> {
            if debajo.expand(8.0).contains(p) {
                return Some((None, 0));
            }
            if !b.expand(14.0).contains(p) {
                return None;
            }
            let zona = if p.x < b.left() + b.width() / 3.0 {
                0
            } else if p.x < b.right() - b.width() / 3.0 {
                1
            } else {
                2
            };
            let antes = sitios.iter().filter(|s| s.1 == zona && s.3.center().x < p.x).count();
            Some((Some(zona), antes))
        };
        if let (Some(((s, r), de)), Some(p)) = (arrastrando.cloned(), c.raton) {
            if let Some((Some(zona), j)) = destino(p) {
                let x = sitios.iter().find(|x| x.1 == zona && x.2 == j).map_or_else(
                    || sitios.iter().rfind(|x| x.1 == zona).map_or(inicios[zona], |x| x.3.right() + 1.5),
                    |x| x.3.left() - 1.5,
                );
                c.z.rect(caja(x - 1.0, b.top() + 3.0, 2.0, 22.0), 1.0, t.acento);
            }
            let v = r.translate(p - de);
            c.z.rect(v, 6.0, t.acento);
            c.z.texto(v, Align::Center, nombre_de(&s), letra(11.0, t.en_acento));
        }
        let mut nuevo = None;
        if let Some((de, a)) = c.suelta.filter(|_| en_barra) {
            let cual = sitios.iter().find(|s| s.3.contains(de)).map(|s| s.0.clone());
            if let Some(s) = cual.or_else(|| ocultos.iter().find(|o| o.1.contains(de)).map(|o| o.0.clone())) {
                if de.distance(a) <= 6.0 {
                    self.chip = Some(s);
                } else if let Some((zona, j)) = destino(a) {
                    datos::mover(&mut reparto, &s, zona, j);
                    nuevo = Some(reparto.clone());
                    self.chip = Some(s);
                }
            }
        }
        if let Some(r) = nuevo {
            self.poner(&format!("bar.layout.{monitor}"), datos::a_json(&r));
        }
        if !en_barra && c.pulsado(b.expand(3.0)) {
            self.a_seccion(Seccion::Barra, self.an.ahora);
        }
        if en_barra {
            // Que el clic de un elemento no llegue a nada más.
            c.clic = c.clic.filter(|p| !b.contains(*p));
        }
    }

    // ---------- lo de la derecha ----------

    fn de_la_barra(&mut self, c: &mut Cuadro, con: &Con, r: Rect) {
        let t = con.t;
        let a = con.ajustes;
        let monitor = self.barra_de.clone().unwrap_or_else(|| "default".to_owned());
        let (x, w, mut y) = (r.left(), r.width(), r.top());
        let titulo =
            self.barra_de.as_ref().map_or("Barra de los demás monitores".to_owned(), |m| format!("Barra de {m}"));
        c.fuerte(caja(x, y, w, 24.0), &titulo, 16.0, t.texto);
        y += 34.0;
        c.txt(caja(x, y, w, 18.0), "Forma, en todos los monitores", 12.0, t.tenue);
        y += 22.0;
        let estilos = ["edge", "float", "islands"];
        let puesto = estilos.iter().position(|e| *e == a["bar"]["style"].as_str().unwrap_or("edge")).or(Some(0));
        if let Some(i) = self.segmentos(c, "forma", caja(x, y, w, 34.0), &["Borde", "Flotante", "Islas"], puesto) {
            self.poner("bar.style", estilos[i].into());
        }
        y += 44.0;
        for (clave, texto, si) in [
            ("bar.groupChips", "Agrupar indicadores", a["bar"]["groupChips"] != false),
            ("media.barWave", "Onda junto a la canción", a["media"]["barWave"] != false),
            ("media.coverColors", "Colores de la portada", a["media"]["coverColors"] != false),
        ] {
            if self.interruptor(c, clave, caja(x, y, w, 38.0), texto, si) {
                self.poner(clave, (!si).into());
            }
            y += 38.0;
        }
        y += 10.0;
        if let Some(m) = self.barra_de.clone() {
            c.txt(caja(x, y, w, 18.0), "Escritorios de este monitor", 12.0, t.tenue);
            y += 24.0;
            let propios = a["bar"]["workspaces"][&m].is_array();
            let numeros = con.escritorio.numeros(&m, a);
            let mut fichas: Vec<(String, String, bool)> =
                numeros.iter().map(|n| (n.to_string(), format!("{n}  ×"), false)).collect();
            fichas.push(("+".to_owned(), "+".to_owned(), false));
            let (pulsada, fin) = self.fichas(c, "ws", pos2(x, y), w, &fichas);
            if let Some(p) = pulsada {
                let mut v = numeros.clone();
                match p.parse::<i64>() {
                    Ok(n) => v.retain(|x| *x != n),
                    Err(_) => v.push((1..).find(|n| !v.contains(n)).unwrap_or(1)),
                }
                v.sort_unstable();
                self.poner(&format!("bar.workspaces.{m}"), json!(v));
            }
            y = fin + 8.0;
            if propios && self.ficha(c, "ws.auto", pos2(x, y), "Automáticos", None, false).0 {
                self.haz.push(Haz::Poner(ruta(&format!("bar.workspaces.{m}")), None));
            }
            y += 40.0;
        }
        if let Some(chip) = self.chip.clone() {
            let reparto = (con.reparto)(&monitor);
            let donde = reparto.iter().enumerate().find_map(|(i, z)| Some((i, z.iter().position(|s| *s == chip)?)));
            c.fuerte(caja(x, y, w, 20.0), nombre_de(&chip), 13.0, t.texto);
            y += 26.0;
            let zonas: Vec<&str> = ZONAS.iter().map(|z| z.1).chain(["Oculto"]).collect();
            let puesta = Some(donde.map_or(3, |d| d.0));
            let mut nuevo = reparto.clone();
            let mut cambia = false;
            if let Some(i) = self.segmentos(c, "zona", caja(x, y, w, 32.0), &zonas, puesta)
                && Some(i) != puesta
            {
                datos::mover(&mut nuevo, &chip, (i < 3).then_some(i), usize::MAX);
                cambia = true;
            }
            y += 40.0;
            if let Some((z, j)) = donde {
                if self.redondo(c, "antes", caja(x, y, 40.0, 30.0), '\u{f0141}') && j > 0 {
                    datos::mover(&mut nuevo, &chip, Some(z), j - 1);
                    cambia = true;
                }
                if self.redondo(c, "despues", caja(x + 46.0, y, 40.0, 30.0), '\u{f0142}') && j + 1 < reparto[z].len() {
                    datos::mover(&mut nuevo, &chip, Some(z), j + 2);
                    cambia = true;
                }
            }
            if cambia {
                self.poner(&format!("bar.layout.{monitor}"), datos::a_json(&nuevo));
            }
        } else if self.barra_de.is_some()
            && a["bar"]["layout"][&monitor].is_object()
            && self.ficha(c, "comun", pos2(x, y), "Usar el reparto común", None, false).0
        {
            self.haz.push(Haz::Poner(ruta(&format!("bar.layout.{monitor}")), None));
        }
    }

    fn de_los_avisos(&mut self, c: &mut Cuadro, con: &Con, r: Rect) {
        let t = con.t;
        let osd = &con.ajustes["osd"];
        let (x, w, mut y) = (r.left(), r.width(), r.top());
        c.fuerte(caja(x, y, w, 24.0), "Avisos", 16.0, t.texto);
        y += 32.0;
        let tam = usize::from(osd["size"] == "compact");
        if let Some(i) = self.segmentos(c, "tam", caja(x, y, w, 32.0), &["Normales", "Compactos"], Some(tam)) {
            self.poner("osd.size", ["normal", "compact"][i].into());
        }
        y += 42.0;
        c.txt(caja(x, y, w, 18.0), "Con algo a pantalla completa", 12.0, t.tenue);
        y += 22.0;
        let modos = ["off", "mini", "same"];
        let general = modos.iter().position(|m| *m == osd["fullscreenDefault"].as_str().unwrap_or("off")).or(Some(0));
        if let Some(i) = self.segmentos(c, "completa", caja(x, y, w, 32.0), &["Ocultar", "Mini", "Igual"], general) {
            self.poner("osd.fullscreenDefault", modos[i].into());
        }
        y += 44.0;
        c.txt(caja(x, y, w, 18.0), "Cada aviso por separado", 12.0, t.tenue);
        y += 22.0;
        let fichas: Vec<(String, String, bool)> = FUENTES
            .iter()
            .map(|f| {
                let apagado = if osd["sources"][f.0]["mode"] == "off" { " · no" } else { "" };
                (f.0.to_owned(), format!("{}{apagado}", f.1), self.fuente.as_deref() == Some(f.0))
            })
            .collect();
        let (pulsada, fin) = self.fichas(c, "fuente", pos2(x, y), w, &fichas);
        if let Some(f) = pulsada {
            self.fuente = (self.fuente.as_ref() != Some(&f)).then_some(f);
        }
        y = fin + 12.0;
        let Some(f) = self.fuente.clone() else { return };
        let suyo = &osd["sources"][&f];
        let modos_de = ["normal", "mini", "off"];
        let modo = modos_de.iter().position(|m| *m == suyo["mode"].as_str().unwrap_or("normal")).or(Some(0));
        if let Some(i) = self.segmentos(c, "modo", caja(x, y, w, 32.0), &["Normal", "Mini", "Apagado"], modo) {
            self.poner(&format!("osd.sources.{f}.mode"), modos_de[i].into());
        }
        y += 38.0;
        let ahora = modos.iter().position(|m| *m == datos::a_pantalla_completa(con.ajustes, &f));
        if let Some(i) = self.segmentos(c, "completa.una", caja(x, y, w, 32.0), &["Ocultar", "Mini", "Igual"], ahora) {
            self.poner(&format!("osd.sources.{f}.fullscreen"), modos[i].into());
        }
        y += 40.0;
        let (probar, ancho) = self.ficha(c, "probar", pos2(x, y), "Probar", Some('\u{f040a}'), false);
        if probar {
            self.haz.push(Haz::Probar(f.clone()));
        }
        if !suyo.is_null() && self.ficha(c, "quitar", pos2(x + ancho + 6.0, y), "Como los demás", None, false).0 {
            self.haz.push(Haz::Poner(ruta(&format!("osd.sources.{f}")), None));
        }
    }

    fn de_las_notas(&mut self, c: &mut Cuadro, con: &Con, r: Rect) {
        let t = con.t;
        let n = &con.ajustes["notifications"];
        let (x, w, mut y) = (r.left(), r.width(), r.top());
        c.fuerte(caja(x, y, w, 24.0), "Notificaciones", 16.0, t.texto);
        y += 32.0;
        if self.interruptor(c, "nomolestar", caja(x, y, w, 38.0), "No molestar", con.callada) {
            self.haz.push(Haz::NoMolestar);
        }
        y += 38.0;
        let (puesto, de, a) = con.horario;
        if self.interruptor(c, "horario", caja(x, y, w, 38.0), "No molestar a unas horas", puesto) {
            self.haz.push(Haz::Horario(!puesto, de, a));
        }
        y += 40.0;
        for (i, (nombre, m)) in [("Desde", de), ("Hasta", a)].into_iter().enumerate() {
            let z = c.z.clone();
            c.z = z.opaca(if puesto { 1.0 } else { 0.4 });
            c.txt(caja(x, y, 80.0, 30.0), nombre, 13.0, t.texto);
            c.centro(caja(x + w - 100.0, y, 60.0, 30.0), &hora(m), 14.0, t.texto);
            for (dx, g, paso) in [(136.0, '\u{f0374}', -30), (34.0, '\u{f0415}', 30)] {
                if self.redondo(c, &format!("hora{i}{paso}"), caja(x + w - dx, y, 34.0, 30.0), g) {
                    let nuevo = (m + paso).rem_euclid(1440);
                    let (de, a) = if i == 0 { (nuevo, a) } else { (de, nuevo) };
                    self.haz.push(Haz::Horario(puesto, de, a));
                }
            }
            c.z = z;
            y += 36.0;
        }
        y += 8.0;
        c.txt(caja(x, y, w, 18.0), "Con algo a pantalla completa", 12.0, t.tenue);
        y += 22.0;
        let modos = ["show", "critical", "hide"];
        let puesta = modos.iter().position(|m| *m == n["fullscreen"].as_str().unwrap_or("hide")).or(Some(2));
        if let Some(i) =
            self.segmentos(c, "nota.completa", caja(x, y, w, 32.0), &["Todas", "Críticas", "Ninguna"], puesta)
        {
            self.poner("notifications.fullscreen", modos[i].into());
        }
        y += 42.0;
        let junta = n["group"] != false;
        if self.interruptor(c, "agrupar", caja(x, y, w, 38.0), "Agrupar las de una app", junta) {
            self.poner("notifications.group", (!junta).into());
        }
        y += 40.0;
        let segundos = n["groupSeconds"].as_i64().unwrap_or(10);
        let z = c.z.clone();
        c.z = z.opaca(if junta { 1.0 } else { 0.4 });
        c.txt(caja(x, y, 160.0, 30.0), "Durante", 13.0, t.texto);
        c.centro(caja(x + w - 100.0, y, 60.0, 30.0), &format!("{segundos} s"), 14.0, t.texto);
        for (dx, g, paso) in [(136.0, '\u{f0374}', -5), (34.0, '\u{f0415}', 5)] {
            if self.redondo(c, &format!("seg{paso}"), caja(x + w - dx, y, 34.0, 30.0), g) {
                self.poner("notifications.groupSeconds", (segundos + paso).clamp(5, 120).into());
            }
        }
        c.z = z;
        y += 42.0;
        c.txt(caja(x, y, w, 18.0), "Silenciados (pulsa para que vuelvan a avisar)", 12.0, t.tenue);
        y += 22.0;
        if con.muda.is_empty() {
            c.txt(caja(x, y, w, 20.0), "Nada", 13.0, t.tenue);
        }
        for (clave, nombre) in &con.muda {
            if y + 32.0 > r.bottom() {
                break;
            }
            let b = caja(x, y, w, 30.0);
            let (si, color) = self.boton(c, &format!("muda.{clave}"), b, false, 10.0);
            c.txt(caja(x + 10.0, y, w - 40.0, 30.0), nombre, 12.5, color);
            c.z.icono(caja(x + w - 26.0, y + 7.0, 16.0, 16.0), '\u{f0156}', 14.0, t.tenue);
            if si {
                self.haz.push(Haz::Sonar(clave.clone()));
            }
            y += 34.0;
        }
    }

    fn icono_de(&mut self, c: &mut Cuadro, con: &Con, id: &str, r: Rect) {
        let e = con.entradas.de(id);
        let donde = e.and_then(|e| con.entradas.icono(&e.icono));
        match donde.as_ref().and_then(|d| con.iconos.ver(d)) {
            Some(f) => c.z.imagen(r, 5.0, f.nitida.id(), cubrir(1.0, 1.0), 1.0),
            None => {
                c.z.icono(r, '\u{f003b}', r.width() * 0.8, con.t.tenue);
                self.iconos.extend(donde);
            }
        }
    }

    fn de_los_atajos(&mut self, c: &mut Cuadro, con: &Con, r: Rect, debajo: Rect, ahora: f64) {
        let t = con.t;
        let (x, w, mut y) = (r.left(), r.width(), r.top());
        let lista: Vec<Value> = con.ajustes["bar"]["dock"].as_array().cloned().unwrap_or_default();
        c.fuerte(caja(x, y, w, 24.0), "Atajos de la barra", 16.0, t.texto);
        y += 34.0;
        if lista.is_empty() {
            c.txt(caja(x, y, w, 20.0), "Ninguno: añade uno debajo de la miniatura", 13.0, t.tenue);
        }
        let mut nueva = lista.clone();
        for (i, a) in lista.iter().enumerate() {
            if y + 34.0 > r.bottom() {
                break;
            }
            let id = a["id"].as_str().unwrap_or("");
            self.icono_de(c, con, id, caja(x, y + 6.0, 22.0, 22.0));
            c.txt(caja(x + 30.0, y, w - 150.0, 34.0), a["name"].as_str().unwrap_or(id), 13.5, t.texto);
            if self.redondo(c, &format!("sube.{id}"), caja(x + w - 100.0, y + 3.0, 30.0, 28.0), '\u{f0143}') && i > 0 {
                nueva.swap(i, i - 1);
            }
            if self.redondo(c, &format!("baja.{id}"), caja(x + w - 66.0, y + 3.0, 30.0, 28.0), '\u{f0140}')
                && i + 1 < lista.len()
            {
                nueva.swap(i, i + 1);
            }
            if self.redondo(c, &format!("fuera.{id}"), caja(x + w - 30.0, y + 3.0, 30.0, 28.0), '\u{f0156}') {
                nueva.remove(i.min(nueva.len().saturating_sub(1)));
            }
            y += 36.0;
        }

        // Debajo de la miniatura, las apps que se pueden añadir.
        self.hueco(c, 1, caja(debajo.left(), debajo.top(), 240.0, 32.0), "Añadir una app…", ahora);
        let q = plano(self.apps.texto.trim());
        let esta = |id: &str| lista.iter().any(|a| a["id"] == id);
        let mut apps: Vec<(&str, &str, &str)> = con
            .entradas
            .visibles()
            .filter(|e| !esta(&e.id) && (q.is_empty() || plano(e.titulo()).contains(&q)))
            .map(|e| (e.id.as_str(), e.titulo(), e.clase.as_str()))
            .collect();
        apps.sort_by_key(|a| plano(a.1));
        let filas = 3;
        let caben = 3 * filas;
        if c.sobre(debajo) {
            self.rueda += std::mem::take(&mut self.girada);
        }
        let saltos = (apps.len().saturating_sub(caben)).div_ceil(3);
        self.rueda = self.rueda.clamp(-(saltos as f32), 0.0);
        let desde = (-self.rueda).round() as usize * 3;
        for (i, (id, nombre, clase)) in apps.into_iter().skip(desde).take(caben).enumerate() {
            let (col, fila) = (i % 3, i / 3);
            let b = caja(debajo.left() + 252.0 * col as f32, debajo.top() + 38.0 + 28.0 * fila as f32, 246.0, 25.0);
            let (si, color) = self.boton(c, &format!("app.{id}"), b, false, 8.0);
            self.icono_de(c, con, id, caja(b.left() + 6.0, b.top() + 4.0, 16.0, 16.0));
            c.txt(caja(b.left() + 30.0, b.top(), b.width() - 36.0, 24.0), nombre, 12.0, color);
            if si {
                let clase = if clase.is_empty() { id.rsplit('.').next().unwrap_or(id) } else { clase };
                nueva.push(json!({"id": id, "name": nombre, "classes": [clase.to_lowercase()]}));
            }
        }
        if nueva != lista {
            self.poner("bar.dock", nueva.into());
        }
    }

    fn de_los_temas(&mut self, c: &mut Cuadro, con: &Con, r: Rect, ahora: f64) {
        let t = con.t;
        let (x, w, mut y) = (r.left(), r.width(), r.top());
        c.fuerte(caja(x, y, w, 24.0), "Temas", 16.0, t.texto);
        y += 34.0;
        let hay = con.ajustes["commands"]["themes"].as_str().is_some_and(|s| !s.is_empty());
        let z = c.z.clone();
        c.z = z.opaca(if hay { 1.0 } else { 0.4 });
        let (antes, ancho) = self.ficha(c, "tema.antes", pos2(x, y), "Anterior", Some('\u{f0141}'), false);
        let (luego, _) = self.ficha(c, "tema.luego", pos2(x + ancho + 6.0, y), "Siguiente", Some('\u{f0142}'), false);
        if hay && (antes || luego) {
            self.haz.push(Haz::Tema(if antes { -1 } else { 1 }));
        }
        c.z = z;
        y += 46.0;
        for (n, texto, pista) in [(2, "Programa que pone los temas", "Ninguno"), (3, "Galería de fondos", "Ninguna")] {
            c.txt(caja(x, y, w, 18.0), texto, 12.0, t.tenue);
            y += 22.0;
            self.hueco(c, n, caja(x, y, w, 34.0), pista, ahora);
            y += 44.0;
        }
        c.txt(caja(x, y, w, 18.0), "Enter guarda lo escrito", 12.0, t.tenue);
        y += 36.0;
        if con.quickshell && self.ficha(c, "quickshell", pos2(x, y), "Más en Quickshell", Some('\u{f0493}'), false).0 {
            self.haz.push(Haz::Quickshell);
            self.cerrar();
        }
    }

    fn resultados(&mut self, c: &mut Cuadro, con: &Con, r: Rect, ahora: f64) {
        let t = con.t;
        let v = self.encontrados(con);
        c.fuerte(caja(r.left(), r.top(), r.width(), 24.0), "Resultados", 16.0, t.texto);
        if v.is_empty() {
            c.txt(caja(r.left(), r.top() + 34.0, r.width(), 20.0), "Nada con eso", 13.0, t.tenue);
        }
        let mut y = r.top() + 34.0;
        for (i, (s, nombre)) in v.iter().enumerate() {
            if y + 34.0 > r.bottom() {
                break;
            }
            let b = caja(r.left(), y, r.width(), 32.0);
            let (si, color) = self.boton(c, &format!("res.{nombre}"), b, i == 0, 10.0);
            let g = SECCIONES.iter().find(|x| x.0 == *s).map_or(' ', |x| x.2);
            c.z.icono(caja(b.left() + 10.0, y + 8.0, 16.0, 16.0), g, 14.0, color);
            c.txt(caja(b.left() + 34.0, y, b.width() - 40.0, 32.0), nombre, 13.0, color);
            if si {
                self.busca.vaciar();
                self.fuente = FUENTES.iter().find(|f| *nombre == format!("Aviso: {}", f.1)).map(|f| f.0.to_owned());
                self.a_seccion(*s, ahora);
                self.chip = CHIPS.iter().find(|c| *nombre == format!("Barra: {}", c.1)).map(|c| c.0.to_owned());
            }
            y += 36.0;
        }
    }
}

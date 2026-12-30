//! El aspecto de cada clase de aviso: lo que mide su tarjeta y lo que lleva dentro. Son los de `Osd*.qml`, la shell de
//! Quickshell. La tarjeta la pone `carta.rs`.

use crate::animar::{Curva, MEDIO, Paso};
use crate::aviso::{Aviso, Estilo, Nivel};
use crate::color::{con_alfa, entre, hsl, leer, legible, mezcla};
use crate::espectro::Espectro;
use crate::fotos::Fotos;
use crate::rueda::{CIFRAS, Numero};
use crate::tema::Tinta;
use crate::zona::{Letra, Peso, Zona, caja, contorno, cubrir, letra};
use egui::{Align, Color32, Mesh, Pos2, Rect, Shape, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

/// El redondeo de lo que flota.
const REDONDEO: f32 = 16.0;
/// Lo que se tarda en quedarse como está.
const LENTO: f32 = 0.3;

pub struct Medida {
    pub ancho: f32,
    pub alto: f32,
    pub redondeo: f32,
    pub filo: Color32,
    pub grosor: f32,
    /// Lo que dibuja por encima de la tarjeta.
    pub cabeza: f32,
}

/// Un aviso en la tarjeta, con lo que se le está moviendo.
pub struct Cara {
    pub a: Aviso,
    /// Desde cuándo está, y desde cuándo como ahora.
    nacio: f64,
    puesto: f64,
    /// El valor, que va hacia el nuevo; y lo que pasa del 100 % del volumen.
    nivel: Paso,
    vuelta: Paso,
    /// De apagado (0) a encendido (1).
    llave: Paso,
    calor: Paso,
    golpe: f64,
    onda: f64,
    antes: (bool, i32),
    /// El icono anterior, y cuándo cambió.
    icono: (Option<char>, f64),
    /// Se oye: las barras de la música se mueven.
    oido: Paso,
    /// El número del volumen.
    rueda: Numero,
}

const NUNCA: f64 = -1e6;

impl Cara {
    pub fn nueva(a: Aviso, ahora: f64) -> Self {
        let cero = Paso::fijo(0.0);
        let mut c = Self {
            a: a.clone(),
            nacio: ahora,
            puesto: ahora,
            nivel: cero,
            vuelta: cero,
            llave: cero,
            calor: cero,
            golpe: NUNCA,
            onda: NUNCA,
            antes: (false, 0),
            icono: (None, NUNCA),
            oido: cero,
            rueda: Numero::quieto(0),
        };
        c.rueda = Numero::quieto(c.pct());
        c.poner(a, true, ahora);
        c
    }

    /// Lo pone al día; `fresco`: es otro aviso con el mismo aspecto.
    pub fn poner(&mut self, a: Aviso, fresco: bool, ahora: f64) {
        if a.icono != self.a.icono {
            self.icono = (self.a.icono, ahora);
        }
        let otra_salida = a.sub != self.a.sub;
        self.a = a;
        let pct = self.pct();
        self.rueda.ir(pct, ahora);
        // Con otra salida no se ha subido ni bajado nada; y al volver a salir no se repite el cambio anterior.
        if otra_salida || fresco && !self.rueda.sigue(ahora) {
            self.rueda = Numero::quieto(pct);
        }
        self.puesto = ahora;
        if fresco {
            self.nacio = ahora;
        }
        let a = &self.a;
        self.nivel.ir(a.v(), ahora, if a.estilo == Estilo::General { 0.1 } else { MEDIO }, Curva::Salir);
        let on = !a.callado as u8 as f32;
        if fresco {
            self.llave = Paso::fijo(1.0 - on);
        }
        let curva = if a.estilo == Estilo::Bloqueos { Curva::Pasarse(1.2) } else { Curva::Suave };
        self.llave.ir(on, ahora, LENTO, curva);
        self.oido.ir((a.estilo == Estilo::Musica && a.suena) as u8 as f32, ahora, 0.26, Curva::Salir);

        let (caliente, pct) = (self.caliente(), self.pct());
        let (antes, pct_antes) = self.antes;
        let volumen = a.estilo == Estilo::Volumen;
        if caliente && (fresco || !antes || !volumen) {
            self.onda = ahora;
        }
        if caliente && (fresco || pct > pct_antes || !volumen) {
            self.golpe = ahora;
        }
        self.calor.ir(caliente as u8 as f32, ahora, 0.22, Curva::Salir);
        self.vuelta.ir(if volumen { self.de_mas() } else { 0.0 }, ahora, MEDIO, Curva::Salir);
        self.antes = (caliente, pct);
    }

    /// Acaba de salir: su número viene del último que se vio de esa salida.
    pub fn viene_de(&mut self, salida: &str, pct: i32, ahora: f64) {
        if salida == self.a.sub {
            self.rueda = Numero::quieto(pct);
            self.rueda.ir(self.pct(), ahora);
        }
    }

    /// La salida y el número de un aviso de volumen.
    pub fn volumen(&self) -> Option<(String, i32)> {
        (self.a.estilo == Estilo::Volumen).then(|| (self.a.sub.clone(), self.pct()))
    }

    pub fn estrenar(&mut self, ahora: f64) {
        self.rueda.estrenar(ahora);
    }

    fn pct(&self) -> i32 {
        (100.0 * self.a.valor.unwrap_or(0.0).max(0.0)).round() as i32
    }

    /// Se ha pasado del límite: todo se pone al rojo y tiembla.
    fn caliente(&self) -> bool {
        match self.a.estilo {
            Estilo::Volumen => self.pct() > 100 && !self.a.callado,
            Estilo::Temperatura | Estilo::Carga => self.a.critico(),
            _ => false,
        }
    }

    /// Cuánto se ha pasado, de 0 a 1.
    fn de_mas(&self) -> f32 {
        let v = self.a.valor.unwrap_or(0.0);
        match self.a.estilo {
            Estilo::Volumen => (v - 1.0).clamp(0.0, 1.0),
            Estilo::Temperatura => ((self.grados() - 85.0) / 15.0).clamp(0.35, 1.0),
            Estilo::Carga => ((v - 0.95) / 0.05).clamp(0.35, 1.0),
            _ => 0.0,
        }
    }

    fn grados(&self) -> f32 {
        self.a.num.unwrap_or(100.0 * self.a.v()).round()
    }

    /// Lo que le queda, de 1 a 0.
    pub fn vida(&self, ahora: f64) -> f32 {
        if self.a.dura <= 0.0 { 0.0 } else { (1.0 - (ahora - self.puesto) / self.a.dura).clamp(0.0, 1.0) as f32 }
    }

    /// Lo que tarda en enseñarse del todo.
    fn estreno(&self) -> f64 {
        match self.a.estilo {
            Estilo::Temporizador => 2.6,
            Estilo::Descarga => 1.1,
            Estilo::Tema | Estilo::Carga => 0.45,
            _ => 0.0,
        }
    }

    /// Hace falta otro cuadro.
    pub fn sigue(&self, ahora: f64) -> bool {
        let siempre = match self.a.estilo {
            Estilo::General | Estilo::Bateria | Estilo::Temporizador | Estilo::Claude => true,
            Estilo::Musica => self.a.suena,
            _ => self.caliente(),
        };
        siempre
            || [self.nivel, self.vuelta, self.llave, self.calor, self.oido].iter().any(|p| p.sigue(ahora))
            || self.rueda.sigue(ahora)
            || ahora < self.nacio + self.estreno()
            || ahora < self.icono.1 + MEDIO as f64
            || ahora < self.onda + 0.65
    }

    /// Está sonando algo y hay que medirlo.
    pub fn oye(&self) -> bool {
        self.a.estilo == Estilo::Musica && self.a.suena
    }
}

fn rojo(t: &Tinta) -> Color32 {
    leer(if t.claro { "#d8120a" } else { "#ff3427" })
}

fn brasa(t: &Tinta) -> Color32 {
    leer(if t.claro { "#ff6a00" } else { "#ffc27a" })
}

/// El color de un aviso: el del tema, gris si lo que cuenta se ha apagado, o el de su gravedad. Cuando el del tema ya es
/// un rojo, los de las alertas son otros más vivos.
fn tono(t: &Tinta, a: &Aviso) -> Color32 {
    let ([h, s, _], [e, ..]) = (hsl(t.acento), hsl(t.error));
    let d = (h - e).abs();
    let rojizo = s > 0.25 && d.min(1.0 - d) < 0.06;
    let c = |claro, oscuro| leer(if t.claro { claro } else { oscuro });
    match (a.nivel, rojizo) {
        (Nivel::Critico, true) => c("#c4170c", "#ff4d42"),
        (Nivel::Critico, false) => t.error,
        (Nivel::Ojo, true) => c("#8f5a00", "#ffc04d"),
        (Nivel::Ojo, false) => t.ojo(),
        _ if a.callado => t.tenue,
        _ => t.acento,
    }
}

/// Todo lo que hace falta para dibujar uno. Las medidas son desde la esquina de la tarjeta.
pub struct Vista<'a> {
    pub z: &'a Zona,
    pub t: &'a Tinta,
    pub c: &'a Cara,
    pub ahora: f64,
    pub vida: f32,
    pub tono: Color32,
    pub fotos: &'a Fotos,
    pub espectro: &'a Espectro,
    /// La carátula va de fondo.
    pub con_fondo: bool,
    /// Se toma el color de la carátula.
    pub con_color: bool,
}

impl<'a> Vista<'a> {
    /// La misma con otro aviso, o en otro sitio.
    pub fn con<'b>(&self, z: &'b Zona, c: &'b Cara, vida: f32) -> Vista<'b>
    where
        'a: 'b,
    {
        Vista { z, c, vida, tono: tono(self.t, &c.a), ..*self }
    }
}

/// Lo que ocupa una línea.
fn linea(mide: f32) -> f32 {
    (mide * 1.21).round()
}

fn ondula(reloj: f32, vueltas: f32, fase: f32) -> f32 {
    (TAU * (reloj * vueltas / 3.0 + fase)).sin()
}

impl Vista<'_> {
    /// De 0 a 3 segundos, y vuelta a empezar. Lo que se mueve da vueltas enteras en ese tiempo, para que no salte.
    fn reloj(&self) -> f32 {
        ((self.ahora - self.c.nacio) % 3.0) as f32
    }

    fn onda(&self, vueltas: f32, fase: f32) -> f32 {
        ondula(self.reloj(), vueltas, fase)
    }

    fn estreno(&self, dura: f64) -> f32 {
        ((self.ahora - self.c.nacio) / dura).clamp(0.0, 1.0) as f32
    }

    fn calor(&self) -> f32 {
        self.c.calor.en(self.ahora)
    }

    fn golpe(&self) -> f32 {
        let mut pasa = self.ahora - self.c.golpe;
        // Los que no cambian de valor dan uno cada poco.
        if self.c.a.estilo != Estilo::Volumen && self.c.caliente() {
            pasa %= 0.95;
        }
        1.0 - Curva::Salir.en((pasa / 0.42) as f32)
    }

    fn fuerza(&self) -> f32 {
        self.calor() * (0.35 + 0.65 * self.c.de_mas() + 1.2 * self.golpe())
    }

    /// Lo que se mueve la tarjeta entera.
    pub fn temblor(&self) -> Vec2 {
        if !self.c.caliente() {
            return Vec2::ZERO;
        }
        let x = 1.3 * self.onda(41.0, 0.0) + 0.7 * self.onda(67.0, 0.3);
        let y = self.onda(53.0, 0.2) + 0.5 * self.onda(31.0, 0.6);
        self.fuerza() * vec2(x, y)
    }

    fn mini(&self) -> bool {
        self.c.a.mini
    }

    fn filo_caliente(&self) -> Color32 {
        entre(self.t.filo(), rojo(self.t), self.calor())
    }

    fn tono_caliente(&self) -> Color32 {
        mezcla(self.tono, rojo(self.t), self.calor())
    }

    fn numero_caliente(&self) -> Color32 {
        let r = rojo(self.t);
        if self.t.claro { r } else { mezcla(r, leer("#ffe9d2"), 0.3 + 0.5 * self.c.de_mas()) }
    }

    fn palabra(&self) -> &'static str {
        match self.c.a.estilo {
            Estilo::Temperatura => "¡ARDIENDO!",
            Estilo::Carga => "¡AL LÍMITE!",
            _ if self.c.de_mas() > 0.99 => "¡AL MÁXIMO!",
            _ => "¡SOBRECARGA!",
        }
    }

    /// Lo que ocupa un texto, como mucho `tope`.
    fn hasta(&self, s: &str, l: Letra, tope: f32) -> f32 {
        (self.z.mide(s, l).ceil() + 1.0).min(tope)
    }

    fn normal(&self, mide: f32) -> Letra {
        letra(mide, self.t.texto)
    }

    fn corto(&self) -> Letra {
        self.normal(12.0).de(Peso::Medio)
    }

    fn poco(&self) -> Letra {
        letra(11.0, self.t.tenue)
    }

    /// Lo que ocupan un título y su segunda línea.
    fn ancho_titulo(&self, a: &str, b: &str, tope: f32) -> f32 {
        let titulo = self.hasta(a, self.normal(13.0).fuerte(), tope);
        if b.is_empty() { titulo } else { titulo.max(self.hasta(b, self.poco(), tope)) }
    }

    fn titulo_en(&self, x: f32, y: f32, a: &str, b: &str, tope: f32) {
        self.z.texto(caja(x, y, tope, linea(13.0)), Align::Min, a, self.normal(13.0).fuerte());
        if !b.is_empty() {
            self.z.texto(caja(x, y + linea(13.0) + 4.0, tope, linea(11.0)), Align::Min, b, self.poco());
        }
    }

    fn titulo(&self, x: f32, alto: f32, a: &str, b: &str, tope: f32) {
        self.titulo_en(x, (alto - alto_titulo(b)) / 2.0, a, b, tope);
    }

    /// El icono del aviso; si acaba de cambiar, uno se va mientras llega el otro.
    fn icono(&self, centro: Pos2, mide: f32, color: Color32) {
        let (antes, desde) = self.c.icono;
        let p = ((self.ahora - desde) / MEDIO as f64) as f32;
        if p >= 1.0 {
            if let Some(i) = self.c.a.icono {
                self.z.icono(Rect::from_center_size(centro, Vec2::ZERO), i, mide, color);
            }
            return;
        }
        let (visto, crece) = (Curva::Salir.en(p), Curva::Rebote.en(p));
        for (i, visto, e) in [(antes, 1.0 - visto, 1.0 - 0.3 * crece), (self.c.a.icono, visto, 0.7 + 0.3 * crece)] {
            if let Some(i) = i {
                self.z.opaca(visto).icono_escalado(centro, i, mide, color, e, false);
            }
        }
    }

    fn glifo(&self, centro: Pos2, s: char, mide: f32, color: Color32) {
        self.z.icono(Rect::from_center_size(centro, Vec2::ZERO), s, mide, color);
    }

    fn ancho_palabra(&self, mide: f32) -> f32 {
        let l = self.normal(mide).de(Peso::Mucho);
        self.palabra().chars().map(|c| self.z.mide(&c.to_string(), l) + 1.0).sum::<f32>() - 1.0
    }

    /// La palabra de lo que se ha pasado: una llama la recorre y cada letra tiembla por su cuenta.
    fn dibujar_palabra(&self, mut x: f32, y: f32, mide: f32) {
        for (i, c) in self.palabra().chars().enumerate() {
            let i = i as f32;
            let color = mezcla(rojo(self.t), brasa(self.t), 0.4 + 0.4 * self.onda(6.0, -i / 12.0));
            let l = letra(mide, color).de(Peso::Mucho);
            let (s, salto) = (c.to_string(), self.fuerza() * 0.8 * self.onda(37.0 + 5.0 * (i % 4.0), i * 0.27));
            let ancho = self.z.mide(&s, l);
            self.z.texto(caja(x, y + salto, ancho, linea(mide)), Align::Min, &s, l);
            x += ancho + 1.0;
        }
    }

    // ---- medidas

    pub fn medir(&self) -> Medida {
        let (a, mini) = (&self.c.a, self.mini());
        let alerta = a.nivel != Nivel::Normal;
        let mut filo = if alerta { self.tono } else { self.t.filo() };
        let (mut grosor, mut cabeza, mut redondeo) = (1.0, 0.0, None);
        let caliente = self.c.caliente();
        let corto = |s: &str, tope| self.hasta(s, self.corto(), tope);
        let (ancho, alto) = match a.estilo {
            Estilo::General => {
                filo = Color32::TRANSPARENT;
                if mini { (self.fila_general() + 34.0, 40.0) } else { self.medida_general() }
            }
            Estilo::Volumen => {
                filo = self.filo_caliente();
                if mini {
                    let palabra = if caliente { self.ancho_palabra(11.0) + 6.0 } else { 0.0 };
                    (48.0 + 40.0 + palabra + 16.0, 44.0)
                } else {
                    let abajo =
                        if caliente { self.ancho_palabra(13.0) } else { self.hasta(self.salida(), self.poco(), 190.0) };
                    (92.0 + abajo.max(if caliente { 118.0 } else { 108.0 }) + 22.0, 84.0)
                }
            }
            Estilo::Brillo if mini => (104.0, 40.0),
            Estilo::Brillo => (92.0 + self.hasta(&a.sub, self.poco(), 190.0).max(78.0) + 22.0, 84.0),
            Estilo::Temporizador => {
                let brilla = 0.35 + 0.3 * (PI * self.reloj()).sin().abs();
                filo = con_alfa(self.t.acento, brilla);
                if mini {
                    (44.0 + corto(&self.en_una(), 230.0) + 18.0, 40.0)
                } else {
                    (92.0 + self.ancho_titulo(&a.texto, &a.sub, 270.0) + 28.0, 84.0)
                }
            }
            Estilo::Musica if mini => {
                (44.0 + self.hasta(&a.texto, self.corto().fuerte(), 150.0) + 12.0 + 83.0 + 18.0, 40.0)
            }
            Estilo::Musica => (330.0, 80.0),
            Estilo::Temperatura | Estilo::Carga => {
                if caliente {
                    filo = self.filo_caliente();
                }
                match (a.estilo, mini) {
                    (Estilo::Temperatura, true) => (172.0, 40.0),
                    (Estilo::Temperatura, false) => (300.0, 84.0),
                    (_, true) => (158.0, 40.0),
                    _ => (172.0 + self.ancho_carga() + 20.0, if caliente { 88.0 } else { 80.0 }),
                }
            }
            Estilo::Bateria => {
                (filo, grosor, redondeo) = (self.tono, 1.5, Some(if mini { 10.0 } else { 16.0 }));
                let ancho = (72.0 + self.ancho_titulo(&a.texto, &a.sub, 230.0) + 76.0).max(250.0);
                if mini { (150.0, 36.0) } else { (ancho, 60.0) }
            }
            Estilo::Captura if mini => (72.0 + self.hasta(&a.texto, self.corto(), 300.0) + 20.0, 40.0),
            Estilo::Captura => (133.0 + self.ancho_titulo(&a.texto, &a.sub, 230.0) + 22.0, 80.0),
            Estilo::Bloqueos if mini => (62.0 + corto(self.dice_bloqueo().0, 300.0) + 20.0, 40.0),
            Estilo::Bloqueos => {
                let (_, titulo, sub) = self.dice_bloqueo();
                (102.0 + self.ancho_titulo(titulo, sub, 280.0) + 24.0, 68.0)
            }
            Estilo::Descarga if mini => (42.0 + corto(&a.archivo, 190.0) + 20.0, 40.0),
            Estilo::Descarga => {
                let ficha = if a.extension.is_empty() { 24.0 } else { self.ancho_ficha() + 32.0 };
                (74.0 + self.ancho_titulo(&a.archivo, &a.sub, 230.0) + ficha, 72.0)
            }
            Estilo::Claude => {
                filo = con_alfa(self.naranja(), if a.pide { 0.9 } else { 0.4 });
                if mini {
                    (corto(&a.texto, 240.0) + 72.0, 40.0)
                } else {
                    cabeza = 32.0;
                    ((18.0 + self.ancho_titulo(&a.texto, &a.sub, 320.0) + 24.0).max(210.0), 60.0)
                }
            }
            Estilo::Interruptor if mini => (60.0 + corto(&a.texto, 220.0) + 20.0, 40.0),
            Estilo::Interruptor => (92.0 + self.ancho_titulo(&a.texto, &a.sub, 270.0) + 24.0, 64.0),
            Estilo::Tema if mini => (82.0 + corto(&a.texto, 220.0) + 20.0, 40.0),
            Estilo::Tema => (142.0 + self.ancho_titulo(&a.texto, &a.sub, 240.0) + 24.0, 68.0),
        };
        let redondeo = redondeo.unwrap_or(if mini { alto / 2.0 } else { REDONDEO });
        Medida { ancho, alto, redondeo, filo, grosor, cabeza }
    }

    /// `r`: la tarjeta, que puede estar creciendo o encogiendo.
    pub fn pintar(&self, r: Rect, redondeo: f32) {
        match self.c.a.estilo {
            Estilo::General => self.general(r, redondeo),
            Estilo::Volumen => self.volumen(r, redondeo),
            Estilo::Brillo => self.brillo(r, redondeo),
            Estilo::Temporizador => self.temporizador(r, redondeo),
            Estilo::Musica => self.musica(r),
            Estilo::Temperatura => self.temperatura(r, redondeo),
            Estilo::Carga => self.carga(r, redondeo),
            Estilo::Bateria => self.bateria(r, redondeo),
            Estilo::Captura => self.captura(r),
            Estilo::Bloqueos => self.bloqueos(r),
            Estilo::Descarga => self.descarga(r),
            Estilo::Claude => self.claude(r),
            Estilo::Interruptor => self.interruptor(r),
            Estilo::Tema => self.tema(r),
        }
    }

    fn texto_mini(&self, x: f32, r: Rect, s: &str, color: Color32) {
        let l = Letra { color, ..self.corto() };
        self.z.texto(caja(x, 0.0, r.width() - x - 12.0, r.height()), Align::Min, s, l);
    }

    // ---- general: el borde es el tiempo que le queda

    fn fila_general(&self) -> f32 {
        let a = &self.c.a;
        let medio = if a.valor.is_some() { 96.0 + 10.0 + 32.0 } else { self.hasta(&a.texto, self.corto(), 240.0) };
        20.0 + 10.0 + medio + if a.carpeta.is_some() { 28.0 } else { 0.0 }
    }

    fn medida_general(&self) -> (f32, f32) {
        let a = &self.c.a;
        let texto = self.ancho_titulo(&a.texto, &a.sub, 300.0);
        let (ancho, barra) = if a.valor.is_some() { (texto.max(150.0), 11.0) } else { (texto, 0.0) };
        let carpeta = if a.carpeta.is_some() { 30.0 } else { 0.0 };
        ((56.0 + ancho + 26.0 + carpeta).max(180.0), (alto_titulo(&a.sub) + barra + 26.0).max(60.0))
    }

    fn general(&self, r: Rect, redondeo: f32) {
        let (a, z, t) = (&self.c.a, self.z, self.t);
        let dentro = r.shrink(1.0);
        let mut borde = contorno(dentro, redondeo - 1.0);
        // Empieza a la izquierda, al acabar la esquina de arriba, y sigue como las agujas del reloj.
        let sale = pos2(dentro.left(), dentro.top() + redondeo - 1.0);
        let primero = (0..borde.len()).min_by(|a, b| borde[*a].distance(sale).total_cmp(&borde[*b].distance(sale)));
        borde.rotate_left(primero.unwrap_or(0));
        borde.push(borde[0]);
        z.poner(Shape::closed_line(borde[1..].to_vec(), egui::Stroke::new(1.5, t.linea())));
        z.trazo(&trozo(&borde, self.vida), 2.0, self.tono);

        let medio = r.height() / 2.0;
        let barra = |x: f32, y: f32, ancho: f32| {
            z.rect(caja(x, y, ancho, 4.0), 2.0, t.linea());
            let lleno = ancho * self.c.nivel.en(self.ahora);
            if lleno > 0.5 {
                z.rect(caja(x, y, lleno, 4.0), 2.0, self.tono);
            }
        };
        let carpeta = '\u{f024b}';
        if a.mini {
            let mut x = (r.width() - self.fila_general()) / 2.0;
            self.dibujo(pos2(x + 10.0, medio), 17.0, 1.4);
            x += 30.0;
            if a.valor.is_some() {
                barra(x, medio - 2.0, 96.0);
                let pct = format!("{}%", (100.0 * a.v()).round());
                z.cifras(caja(x + 106.0, 0.0, 32.0, r.height()), Align::Max, &pct, self.poco());
                x += 138.0;
            } else {
                let ancho = self.hasta(&a.texto, self.corto(), 240.0);
                z.texto(caja(x, 0.0, ancho, r.height()), Align::Min, &a.texto, self.corto());
                x += ancho;
            }
            if a.carpeta.is_some() {
                self.glifo(pos2(x + 19.0, medio), carpeta, 14.0, t.tenue);
            }
            return;
        }
        self.dibujo(pos2(30.0, medio), 22.0, 2.0);
        let (ancho, barras) = (self.ancho_titulo(&a.texto, &a.sub, 300.0), if a.valor.is_some() { 11.0 } else { 0.0 });
        let alto = alto_titulo(&a.sub);
        let y = medio - (alto + barras) / 2.0;
        self.titulo_en(56.0, y, &a.texto, &a.sub, 300.0);
        if a.valor.is_some() {
            barra(56.0, y + alto + 7.0, ancho.max(150.0));
        }
        if a.carpeta.is_some() {
            self.glifo(pos2(r.width() - 25.0, medio), carpeta, 18.0, t.tenue);
        }
    }

    /// El icono, o lo que venga dibujado en píxeles.
    fn dibujo(&self, centro: Pos2, mide: f32, pixel: f32) {
        if self.c.a.pixeles.is_empty() {
            return self.icono(centro, mide, self.tono);
        }
        let color = self.c.a.color_pixel.unwrap_or(self.tono);
        let ancho = self.c.a.pixeles.iter().map(String::len).max().unwrap_or(0) as f32 * pixel;
        let alto = self.c.a.pixeles.len() as f32 * pixel;
        self.pixeles(centro - vec2(ancho, alto) / 2.0, pixel, color, None, false);
    }

    /// `X` es del color y `e` un ojo.
    fn pixeles(&self, esquina: Pos2, mide: f32, color: Color32, ojo: Option<Color32>, parpadea: bool) {
        for (j, fila) in self.c.a.pixeles.iter().enumerate() {
            let y = esquina.y + j as f32 * mide;
            let mut x = 0;
            // Los seguidos, de una vez: así no se ven las juntas.
            for junto in fila.as_bytes().chunk_by(|a, b| a == b) {
                let c = match junto[0] {
                    b'X' => Some(color),
                    b'e' if parpadea => Some(color),
                    b'e' => ojo,
                    _ => None,
                };
                if let Some(c) = c {
                    let sitio = caja(esquina.x + x as f32 * mide, y, junto.len() as f32 * mide, mide);
                    self.z.rect(sitio, 0.0, c);
                }
                x += junto.len();
            }
        }
    }

    // ---- lo que se pasa del límite

    /// El calor que sale de un punto a media altura, la onda del principio y las chispas.
    fn fuego(&self, r: Rect, redondeo: f32, x: f32, mide: f32) {
        let (h, mas, z) = (self.calor(), self.c.de_mas(), self.z);
        if h <= 0.01 {
            return;
        }
        let (rojo, brasa) = (rojo(self.t), brasa(self.t));
        let (dentro, centro) = (r.shrink(1.0), pos2(x, r.center().y));
        let late = self.onda(5.0, 0.0);
        z.luz(
            dentro,
            redondeo - 1.0,
            centro,
            mide * (1.5 + 1.1 * mas + 0.5 * self.golpe()) + 3.0 * late,
            &[
                (0.0, con_alfa(rojo, h * (0.42 + 0.2 * mas + 0.1 * late))),
                (0.5, con_alfa(rojo, h * (0.16 + 0.12 * mas))),
                (1.0, con_alfa(rojo, h * 0.07 * mas)),
            ],
        );
        let onda = Curva::Salir.en(((self.ahora - self.c.onda) / 0.65) as f32);
        if onda < 1.0 {
            let queda = 1.0 - onda;
            z.luz(
                dentro,
                redondeo - 1.0,
                centro,
                (r.width() * 1.15 * onda).max(1.0),
                &[
                    (0.0, con_alfa(brasa, 0.25 * queda)),
                    (0.72, con_alfa(rojo, 0.1 * queda)),
                    (0.9, con_alfa(brasa, 0.85 * queda)),
                    (1.0, con_alfa(brasa, 0.0)),
                ],
            );
        }
        if !self.c.caliente() {
            return;
        }
        for i in 0..if self.mini() { 8 } else { 20 } {
            let i = i as f32;
            let p = (self.reloj() * (3.0 + i % 3.0) / 3.0 + i * 0.381) % 1.0;
            let lejos = mide / 2.0 + p * mide * (0.5 + 0.9 * mas);
            let d = Vec2::angled(i * 2.399); // el ángulo áureo: se reparten solas
            let ancho = if self.mini() { 2.5 } else { 4.0 } * (1.0 - 0.5 * p);
            let c = centro + vec2(lejos * d.x * 1.5, lejos * d.y);
            let e = c - Vec2::splat(ancho / 2.0);
            if e.x > 5.0 && e.y > 3.0 && e.y < r.height() - 5.0 && e.x < r.width() - 8.0 {
                let visto = h * (1.0 - p * p) * (0.6 + 0.4 * mas);
                z.opaca(visto).circulo(c, ancho / 2.0, mezcla(brasa, rojo, p));
            }
        }
    }

    // ---- volumen: un mando con sus marcas. Pasado el 100 % sale de su escala por el hueco de abajo.

    fn salida(&self) -> &str {
        if self.c.a.callado { "Silenciado" } else { &self.c.a.sub }
    }

    fn volumen(&self, r: Rect, redondeo: f32) {
        let (a, z, t) = (&self.c.a, self.z, self.t);
        let (mini, caliente, calor) = (a.mini, self.c.caliente(), self.calor());
        let d = if mini { 32.0 } else { 64.0 };
        let centro = pos2(if mini { 7.0 } else { 12.0 } + d / 2.0, r.height() / 2.0);
        self.fuego(r, redondeo, centro.x, d);

        let (nivel, vuelta) = (self.c.nivel.en(self.ahora), self.c.vuelta.en(self.ahora));
        let mas = self.c.de_mas();
        let gira = if caliente { (self.fuerza() * 2.2 * self.onda(47.0, 0.1)).to_radians() } else { 0.0 };
        let m = z.escalada(centro, 1.0 + 0.07 * self.golpe() * calor);
        let (tono, brasa, rojo) = (self.tono_caliente(), brasa(t), rojo(t));
        let numero = if a.callado { t.tenue } else { mezcla(t.texto, self.numero_caliente(), calor) };
        let peso = if caliente { Peso::Grueso } else { Peso::Fuerte };
        if mini {
            m.arco_desde(centro, 14.5, 3.0, 135.0, 270.0 + 90.0 * calor, t.linea());
            if nivel > 0.004 {
                m.arco_desde(centro, 14.5, 3.0 + self.golpe() * calor, 135.0, 270.0 * nivel + 90.0 * vuelta, tono);
            }
            self.icono(centro, 14.0, tono);
            self.rodar(z, caja(48.0, 0.0, 40.0, r.height()), letra(14.0, numero).de(peso));
            if caliente {
                self.dibujar_palabra(94.0, (r.height() - linea(11.0)) / 2.0, 11.0);
            }
            return;
        }
        // 23 marcas en su escala y 6 en el hueco, que solo se ven al pasarse.
        for i in 0..29 {
            let extra = i > 22;
            let k = i as f32;
            let puesta =
                if extra { vuelta >= (k - 22.0) / 7.0 - 0.01 } else { k / 22.0 <= nivel + 0.01 && self.c.pct() > 0 };
            let llama = if puesta { calor * (0.5 + 0.5 * self.onda(6.0, -k / 14.5)) } else { 0.0 };
            let angulo: f32 = if extra { 135.0 + (k - 22.0) * 90.0 / 7.0 } else { -135.0 + k * 270.0 / 22.0 };
            let (ancho, alto) = (2.0 + 0.6 * llama, 6.0 + (1.0 + 2.5 * mas) * llama);
            let color = if puesta { mezcla(tono, brasa, 0.75 * llama) } else { t.linea() };
            let sitio = caja(centro.x - ancho / 2.0, centro.y - 26.0 - alto, ancho, alto);
            m.opaca(if extra { calor } else { 1.0 }).girado(sitio, 1.0, angulo.to_radians() + gira, centro, color);
        }
        let capa = |claro: f32, arde: f32| mezcla(mezcla(t.panel, t.texto, claro), rojo, calor * arde);
        m.disco(centro, 22.0, capa(0.26, 0.3 + 0.35 * mas), capa(0.07, 0.12 + 0.2 * mas));
        m.aro(centro, 22.0, 1.0, self.filo_caliente());
        let angulo = (-135.0 + 270.0 * nivel + 90.0 * vuelta).to_radians() + gira;
        let aguja = mezcla(self.tono, if t.claro { rojo } else { brasa }, calor);
        m.girado(caja(centro.x - 1.5, centro.y - 17.0, 3.0, 11.0), 1.5, angulo, centro, aguja);

        let y = (r.height() - linea(28.0) - 1.0 - linea(11.0)) / 2.0;
        let sitio = caja(92.0, y, 90.0, linea(28.0));
        let crece = z.escalada(sitio.left_center(), 1.0 + 0.1 * self.golpe() * calor);
        self.rodar(&crece, sitio, letra(28.0, numero).de(peso));
        self.icono(pos2(if caliente { 198.0 } else { 188.0 }, sitio.center().y), 20.0, tono);
        let y = y + linea(28.0) + 1.0;
        if caliente {
            self.dibujar_palabra(92.0, y, 13.0);
        } else {
            z.texto(caja(92.0, y, 190.0, linea(11.0)), Align::Min, self.salida(), self.poco());
        }
    }

    /// El porcentaje; las cifras que acaban de cambiar, rodando.
    fn rodar(&self, z: &Zona, sitio: Rect, l: Letra) {
        let (rueda, ancho, viaje) = (&self.c.rueda, z.mide("0", l), 0.4 * linea(l.mide));
        let largo = rueda.largo();
        for i in 0..CIFRAS {
            // La que sobra al perder una cifra queda un momento a la izquierda.
            let x = sitio.left() + (largo as f32 - 1.0 - i as f32) * ancho;
            for (n, abajo) in rueda.ver(i, self.ahora) {
                let visto = (1.0 - abajo.abs()).max(0.0).powf(1.5);
                if visto > 0.0 {
                    let donde = caja(x, sitio.top() + abajo * viaje, ancho, sitio.height());
                    z.opaca(visto).cifras(donde, Align::Min, &n.to_string(), l);
                }
            }
        }
        let signo = sitio.left() + largo as f32 * ancho;
        z.cifras(caja(signo, sitio.top(), sitio.right() - signo, sitio.height()), Align::Min, "%", l);
    }

    // ---- brillo: un sol que se abre

    fn brillo(&self, r: Rect, redondeo: f32) {
        let (a, z, t) = (&self.c.a, self.z, self.t);
        let (mini, nivel) = (a.mini, self.c.nivel.en(self.ahora));
        let d = if mini { 28.0 } else { 60.0 };
        let centro = pos2(if mini { 8.0 } else { 14.0 } + d / 2.0, r.height() / 2.0);
        let luz = |a: f32| con_alfa(self.tono, a);
        let colores = [(0.0, luz(0.05 + 0.4 * nivel)), (0.4, luz(0.16 * nivel)), (1.0, luz(0.0))];
        z.luz(r.shrink(1.0), redondeo - 1.0, centro, d * (0.6 + 2.2 * nivel), &colores);

        let color = mezcla(t.tenue, self.tono, 0.2 + 0.8 * nivel);
        let rayos = if mini { 8 } else { 12 };
        let (ancho, sale, largo) = if mini { (2.0, 8.5, 2.0 + 3.0 * nivel) } else { (3.0, 18.0, 3.0 + 8.0 * nivel) };
        for i in 0..rayos {
            let angulo = (i as f32 * 360.0 / rayos as f32 + 60.0 * nivel).to_radians();
            let sitio = caja(centro.x - ancho / 2.0, centro.y - sale - largo, ancho, largo);
            z.girado(sitio, ancho / 2.0, angulo, centro, color);
        }
        let (radio, borde) = if mini { (6.0, 1.5) } else { (13.0, 2.0) };
        z.circulo(centro, radio, luz(0.12));
        z.aro(centro, radio, borde, color);
        z.circulo(centro, (radio - 1.0) * nivel.sqrt(), self.tono);

        let pct = format!("{}%", (100.0 * a.v()).round());
        if mini {
            z.cifras(caja(46.0, 0.0, 44.0, r.height()), Align::Min, &pct, self.normal(14.0).fuerte());
            return;
        }
        let y = (r.height() - linea(28.0) - 1.0 - linea(11.0)) / 2.0;
        z.cifras(caja(92.0, y, 90.0, linea(28.0)), Align::Min, &pct, self.normal(28.0).fuerte());
        z.texto(caja(92.0, y + linea(28.0) + 1.0, 190.0, linea(11.0)), Align::Min, &a.sub, self.poco());
    }

    // ---- temporizador: la campana, sus ondas y el confeti

    fn en_una(&self) -> String {
        let a = &self.c.a;
        if a.sub.is_empty() { a.texto.clone() } else { format!("{}  ·  {}", a.texto, a.sub) }
    }

    fn temporizador(&self, r: Rect, redondeo: f32) {
        let (a, z, t, reloj) = (&self.c.a, self.z, self.t, self.reloj());
        let mini = a.mini;
        let d = if mini { 28.0 } else { 56.0 };
        let centro = pos2(if mini { 7.0 } else { 16.0 } + d / 2.0, r.height() / 2.0);
        let colores = [(0.0, con_alfa(t.acento, 0.4)), (1.0, con_alfa(t.acento, 0.0))];
        z.luz(r.shrink(1.0), redondeo - 1.0, centro, d * (1.9 + 0.25 * (TAU * reloj).sin()), &colores);

        let estreno = self.estreno(2.6);
        if estreno < 1.0 {
            let papel = [t.acento, t.texto, t.bien(), t.ojo(), mezcla(t.acento, t.texto, 0.5)];
            let dentro = r.shrink(2.0);
            let zc = z.recortada(dentro);
            for i in 0..if mini { 14 } else { 38 } {
                let k = i as f32;
                let p = (estreno * 1.6 - (k * 0.618) % 1.0 * 0.6).clamp(0.0, 1.0);
                if p <= 0.0 || p >= 1.0 {
                    continue;
                }
                let x = (k * 0.381 + 0.13) % 1.0 * dentro.width() + 14.0 * (6.0 * p + k).sin();
                let sitio = caja(2.0 + x, 2.0 - 8.0 + p * (dentro.height() + 16.0), 3.0 + k % 3.0, 5.0 + k % 4.0);
                let angulo = 540.0 * p * if i % 2 == 1 { 1.0 } else { -1.0 } + k * 40.0;
                zc.opaca(1.0 - p * p).girado(sitio, 1.0, angulo.to_radians(), sitio.center(), papel[i % 5]);
            }
        }
        for i in 0..2 {
            let p = (reloj + i as f32 / 2.0) % 1.0;
            let color = con_alfa(t.acento, 0.6 * (1.0 - p));
            z.aro(centro, d * (0.7 + 0.55 * p) / 2.0, if mini { 1.0 } else { 1.5 }, color);
        }
        z.circulo(centro, d * 0.36, t.acento);
        if let Some(i) = a.icono {
            // Tres vaivenes por segundo, descansando uno de cada dos.
            let angulo = 18.0 * (TAU * 3.0 * reloj).sin() * (PI * ((reloj * 2.0 / 3.0) % 2.0)).sin().max(0.0);
            let mide = if mini { 12.0 } else { 22.0 };
            z.icono_girado(centro, i, mide, t.en_acento, angulo.to_radians(), centro - vec2(0.0, mide * 0.6));
        }
        if mini {
            self.texto_mini(42.0, r, &self.en_una(), t.texto);
        } else {
            self.titulo(92.0, r.height(), &a.texto, &a.sub, 270.0);
        }
    }

    // ---- música: lo que suena, con el color hasta por donde va

    fn acento(&self) -> Color32 {
        let viva = self.c.a.foto.as_deref().filter(|_| self.con_color).and_then(|f| self.fotos.ver(f)?.viva);
        viva.map_or(self.t.acento, |v| legible(v, self.t.claro))
    }

    fn musica(&self, r: Rect) {
        let (a, z, t) = (&self.c.a, self.z, self.t);
        let mini = a.mini;
        let borde = if mini { 5.0 } else { 10.0 };
        let lado = r.height() - 2.0 * borde;
        let foto = caja(borde, borde, lado, lado);
        let redondeo = if mini { lado / 2.0 } else { 9.0 };
        let suena = self.c.oido.en(self.ahora);
        let mide = if mini { 14.0 } else { 26.0 };
        z.rect(foto, redondeo, mezcla(t.panel, t.texto, 0.14));
        let hay = a.foto.as_deref().and_then(|f| self.fotos.ver(f));
        let visto = hay.map_or(0.0, |f| ((self.ahora - f.desde) / 0.32).clamp(0.0, 1.0) as f32);
        if visto < 1.0 {
            self.glifo(foto.center(), '\u{f0386}', mide, t.tenue);
        }
        if let Some(f) = hay {
            z.imagen(foto, redondeo, f.nitida.id(), cubrir(f.nitida.aspect_ratio(), 1.0), Curva::Pareja.en(visto));
        }
        if suena < 1.0 {
            z.rect(foto, redondeo, Color32::from_black_alpha((127.0 * (1.0 - suena)) as u8));
            self.glifo(foto.center(), '\u{f03e4}', mide, Color32::WHITE.gamma_multiply(1.0 - suena));
        }

        let va = if a.suena { a.va + (1.0 - self.vida) as f64 * a.dura } else { a.va }.min(a.largo);
        let (x, barras);
        if mini {
            let l = self.corto().fuerte();
            let ancho = self.hasta(&a.texto, l, 150.0);
            z.texto(caja(44.0, 0.0, ancho, r.height()), Align::Min, &a.texto, l);
            (x, barras) = (44.0 + ancho + 12.0, 17);
        } else {
            let lado = if a.suena {
                a.sub.clone()
            } else if a.largo > 0.0 {
                format!("{} / {}", minutos(va), minutos(a.largo))
            } else {
                "En pausa".into()
            };
            let l = letra(11.0, if self.con_fondo { con_alfa(t.texto, 0.8) } else { t.tenue });
            let ancho = self.hasta(&lado, l, 105.0);
            z.texto(caja(r.width() - 16.0 - ancho, 15.0, ancho, linea(11.0)), Align::Min, &lado, l);
            let sitio = caja(82.0, 13.0, 232.0 - ancho - 12.0, linea(14.0));
            z.texto(sitio, Align::Min, &a.texto, self.normal(14.0).fuerte());
            (x, barras) = (82.0, 47);
        }
        let medio = if mini { r.height() / 2.0 } else { 54.0 };
        let parte = if a.largo > 0.0 { (va / a.largo) as f32 } else { 0.0 };
        let (sonada, falta) = (if a.suena { self.acento() } else { t.texto }, con_alfa(t.texto, 0.24));
        for i in 0..barras {
            let alto = 3.0 + if mini { 19.0 } else { 25.0 } * self.espectro.en(i, barras, self.ahora) * suena;
            let ya = parte > 0.0 && (i as f32 + 0.5) / barras as f32 <= parte.max(0.6 / barras as f32);
            let sitio = caja(x + 5.0 * i as f32, medio - alto / 2.0, 3.0, alto);
            z.poner(
                egui::epaint::RectShape::filled(sitio, 1.5, if ya { sonada } else { falta })
                    .with_round_to_pixels(false),
            );
        }
    }

    // ---- temperatura: el último minuto, y el límite

    fn temperatura(&self, r: Rect, redondeo: f32) {
        let (a, z) = (&self.c.a, self.z);
        let (mini, caliente) = (a.mini, self.c.caliente());
        self.fuego(r, redondeo, if mini { 142.0 } else { 46.0 }, if mini { 30.0 } else { 54.0 });
        let grados = format!("{}°", self.c.grados());
        let color = mezcla(self.tono, self.numero_caliente(), self.calor());
        if mini {
            self.texto_mini(16.0, r, &a.que, self.t.tenue);
            z.cifras(caja(0.0, 0.0, r.width() - 16.0, r.height()), Align::Max, &grados, letra(14.0, color).fuerte());
            return self.grafica(caja(48.0, 9.0, 74.0, 22.0));
        }
        let palabra = if caliente { linea(13.0) + 1.0 } else { 0.0 };
        let mut y = (r.height() - linea(28.0) - 1.0 - palabra - linea(12.0)) / 2.0;
        let sitio = caja(18.0, y, 90.0, linea(28.0));
        let crece = z.escalada(sitio.left_center(), 1.0 + 0.12 * self.golpe() * self.calor());
        let peso = if caliente { Peso::Grueso } else { Peso::Fuerte };
        crece.cifras(sitio, Align::Min, &grados, letra(28.0, color).de(peso));
        y += linea(28.0) + 1.0;
        if caliente {
            self.dibujar_palabra(18.0, y, 13.0);
            y += palabra;
        }
        let debajo = if caliente { &a.que } else { &a.texto };
        z.texto(caja(18.0, y, 114.0, linea(12.0)), Align::Min, debajo, self.corto());
        self.grafica(caja(138.0, 14.0, 144.0, 56.0));
    }

    fn grafica(&self, r: Rect) {
        let (a, t) = (&self.c.a, self.t);
        let z = self.z.movida(r.min.to_vec2());
        let (ancho, alto) = (r.width() - 4.0, r.height() - 4.0);
        let limite = a.limite.unwrap_or(0.75);
        let quieto = [a.v(); 2];
        let puntos = if a.historia.len() > 1 { &a.historia[..] } else { &quieto[..] };
        let bajo = puntos.iter().copied().fold(limite - 0.1, f32::min) - 0.05;
        let tope = puntos.iter().copied().fold(limite + 0.05, f32::max);
        let y = |p: f32| 2.0 + alto - (p - bajo) / (tope - bajo) * alto;
        let v: Vec<Pos2> =
            puntos.iter().enumerate().map(|(i, p)| pos2(i as f32 * ancho / (puntos.len() - 1) as f32, y(*p))).collect();
        let tono = if self.c.caliente() { rojo(t) } else { self.tono };
        let raya = y(limite);
        if !a.mini {
            let color = |y: f32| con_alfa(tono, 0.45 * (1.0 - y / alto).max(0.0));
            let mut m = Mesh::default();
            for (i, p) in v.iter().enumerate() {
                m.colored_vertex(*p, color(p.y));
                m.colored_vertex(pos2(p.x, alto), color(alto));
                if i > 0 {
                    let k = 2 * i as u32;
                    m.add_triangle(k - 2, k - 1, k);
                    m.add_triangle(k, k - 1, k + 1);
                }
            }
            z.poner(Shape::mesh(m));
        }
        let mut x = 0.0;
        while x < ancho {
            z.rect(caja(x, raya - 0.5, (ancho - x).min(3.0), 1.0), 0.0, con_alfa(t.texto, 0.35));
            x += 6.0;
        }
        // Lo que pasa del límite, del color de la alerta.
        let (arriba, abajo) = (caja(-4.0, -4.0, r.width() + 8.0, raya + 4.0), r.height() + 4.0 - raya);
        z.recortada(caja(-4.0, raya, r.width() + 8.0, abajo)).trazo(&v, 2.0, con_alfa(t.texto, 0.6));
        z.recortada(arriba).trazo(&v, 2.0, tono);
        z.circulo(v[v.len() - 1], 2.6, tono);
    }

    // ---- carga: bloques que se llenan

    fn dice_carga(&self) -> String {
        format!("{} {}%", self.c.a.que, (100.0 * self.c.a.v()).round())
    }

    fn debajo_carga(&self) -> Option<&str> {
        let sub = self.c.a.sub.as_str();
        match (sub.is_empty(), self.c.caliente()) {
            (false, _) => Some(sub),
            (true, false) => Some("Uso alto"),
            _ => None,
        }
    }

    fn ancho_carga(&self) -> f32 {
        let l = self.normal(19.0).de(if self.c.caliente() { Peso::Grueso } else { Peso::Fuerte });
        let cero = self.z.mide("0", l);
        let dice: f32 = self
            .dice_carga()
            .chars()
            .map(|c| if c.is_ascii_digit() { cero } else { self.z.mide(&c.to_string(), l) })
            .sum();
        let palabra = if self.c.caliente() { self.ancho_palabra(13.0) } else { 0.0 };
        dice.max(palabra).max(self.debajo_carga().map_or(0.0, |s| self.hasta(s, self.poco(), 200.0))).ceil()
    }

    fn carga(&self, r: Rect, redondeo: f32) {
        let (a, z, t) = (&self.c.a, self.z, self.t);
        let (mini, caliente) = (a.mini, self.c.caliente());
        self.fuego(r, redondeo, if mini { 60.0 } else { 124.0 }, if mini { 32.0 } else { 60.0 });
        let (columnas, filas, alto) = if mini { (10, 3, 5.0) } else { (20, 5, 8.0) };
        let arriba = (r.height() - filas as f32 * (alto + 2.0) + 2.0) / 2.0;
        let lleno = a.v() * self.estreno(0.45);
        for i in 0..columnas * filas {
            let (x, y) = (i % columnas, i / columnas);
            // Se llenan por columnas, desde abajo.
            let en = (x * filas + filas - 1 - y) as f32 / (columnas * filas) as f32;
            let puesto = en < lleno;
            let llama = if caliente && puesto { 0.5 + 0.5 * self.onda(5.0, -en * 1.5) } else { 0.0 };
            let color = if !puesto {
                con_alfa(t.texto, 0.13)
            } else if caliente {
                mezcla(mezcla(t.texto, rojo(t), (0.25 + en).min(1.0)), brasa(t), 0.8 * llama)
            } else if en >= 0.75 {
                self.tono
            } else {
                con_alfa(t.texto, 0.62)
            };
            let k = i as f32;
            let salta = llama * en * self.fuerza() * 1.6 * self.onda(43.0 + 4.0 * (k % 3.0), k * 0.37);
            let sitio = caja(16.0 + 7.0 * x as f32, arriba + y as f32 * (alto + 2.0) + salta, 5.0, alto);
            z.poner(egui::epaint::RectShape::filled(sitio, 1.0, color).with_round_to_pixels(!caliente));
        }
        let color = mezcla(self.tono, self.numero_caliente(), self.calor());
        if mini {
            let pct = format!("{}%", (100.0 * a.v()).round());
            z.cifras(caja(96.0, 0.0, 46.0, r.height()), Align::Max, &pct, letra(13.0, color).fuerte());
            return;
        }
        let debajo = self.debajo_carga();
        let palabra = if caliente { linea(13.0) + 1.0 } else { 0.0 };
        let mas = if debajo.is_some() { linea(11.0) + 1.0 } else { 0.0 };
        let mut y = (r.height() - linea(19.0) - palabra - mas) / 2.0;
        let sitio = caja(172.0, y, 220.0, linea(19.0));
        let crece = z.escalada(sitio.left_center(), 1.0 + 0.08 * self.golpe() * self.calor());
        let peso = if caliente { Peso::Grueso } else { Peso::Fuerte };
        crece.cifras(sitio, Align::Min, &self.dice_carga(), letra(19.0, color).de(peso));
        y += linea(19.0) + 1.0;
        if caliente {
            self.dibujar_palabra(172.0, y, 13.0);
            y += palabra;
        }
        if let Some(s) = debajo {
            z.texto(caja(172.0, y, 200.0, linea(11.0)), Align::Min, s, self.poco());
        }
    }

    // ---- batería: la tarjeta entera es la pila

    fn bateria(&self, r: Rect, redondeo: f32) {
        let (a, z) = (&self.c.a, self.z);
        let mini = a.mini;
        let (borde, ancho, alto) = if mini { (4.0, 4.0, 14.0) } else { (5.0, 6.0, 22.0) };
        z.rect(caja(r.width() + 3.0, (r.height() - alto) / 2.0, ancho, alto), 2.0, self.tono);
        let lleno = ((r.width() - 2.0 * borde) * a.v()).max(12.0);
        let late = 0.72 + 0.28 * (4.0 * PI * self.reloj() / 3.0).cos();
        let sitio = caja(borde, borde, lleno, r.height() - 2.0 * borde);
        z.opaca(late).rect(sitio, (lleno / 2.0).min(redondeo - borde), self.tono);
        let pct = format!("{}%", (100.0 * a.v()).round());
        let (margen, mide) = if mini { (14.0, 13.0) } else { (18.0, 20.0) };
        let sitio = caja(0.0, 0.0, r.width() - margen, r.height());
        z.cifras(sitio, Align::Max, &pct, self.normal(mide).fuerte());
        if !mini {
            self.titulo(72.0, r.height(), &a.texto, &a.sub, 230.0);
        } else if let Some(i) = a.icono {
            self.glifo(pos2(54.0, r.height() / 2.0), i, 15.0, self.t.texto);
        }
    }

    // ---- captura: la imagen, junto al texto

    fn captura(&self, r: Rect) {
        let (a, z, t) = (&self.c.a, self.z, self.t);
        let mini = a.mini;
        let (x, ancho, alto, redondeo) = if mini { (12.0, 50.0, 28.0, 6.0) } else { (10.0, 107.0, 60.0, 8.0) };
        let sitio = caja(x, (r.height() - alto) / 2.0, ancho, alto);
        z.rect(sitio, redondeo, mezcla(t.panel, t.texto, 0.14));
        match a.foto.as_deref().and_then(|f| self.fotos.ver(f)) {
            Some(f) => {
                let visto = Curva::Salir.en(((self.ahora - f.desde) / MEDIO as f64) as f32);
                z.imagen(sitio, redondeo, f.nitida.id(), cubrir(f.nitida.aspect_ratio(), ancho / alto), visto);
            }
            None if !a.video => {
                if let Some(i) = a.icono {
                    self.glifo(sitio.center(), i, if mini { 14.0 } else { 26.0 }, t.tenue);
                }
            }
            None => {}
        }
        if a.video {
            let d = if mini { 16.0 } else { 28.0 };
            z.circulo(sitio.center(), d / 2.0, Color32::from_black_alpha(0xb0));
            self.glifo(sitio.center(), '\u{f040a}', d * 0.6, Color32::WHITE);
        }
        if mini {
            self.texto_mini(72.0, r, &a.texto, t.texto);
        } else {
            self.titulo(133.0, r.height(), &a.texto, &a.sub, 230.0);
        }
    }

    // ---- bloqueos: lo que se va a escribir ahora

    fn dice_bloqueo(&self) -> (&'static str, &'static str, &'static str) {
        match (self.c.a.numeros, !self.c.a.callado) {
            (true, true) => ("Números", "Bloq Num", "Escribes números"),
            (true, false) => ("Flechas", "Bloq Num", "Usas las flechas"),
            (false, true) => ("Mayúsculas", "Bloq Mayús", "Escribes en mayúsculas"),
            (false, false) => ("Minúsculas", "Bloq Mayús", "Escribes en minúsculas"),
        }
    }

    fn bloqueos(&self, r: Rect) {
        let (a, z, t) = (&self.c.a, self.z, self.t);
        let (mini, k) = (a.mini, self.c.llave.en(self.ahora));
        let quieto = !self.c.llave.sigue(self.ahora);
        let (mide, medio) = (if mini { 23.0 } else { 42.0 }, r.height() / 2.0);
        let apagada = con_alfa(t.texto, 0.35);
        let (no, si) = if a.numeros { ("↑", "1") } else { ("a", "A") };
        let xs = if mini { (22.0, 41.0) } else { (34.0, 68.0) };
        for (x, s, grande, color) in [(xs.0, no, 1.0 - k, t.texto), (xs.1, si, k, t.acento)] {
            let color = entre(apagada, color, ((grande - 0.35) / 0.3).clamp(0.0, 1.0));
            let l = letra(mide, color).de(Peso::Grueso);
            z.letra_escalada(pos2(x, medio), s, l, 0.55 + 0.45 * grande, quieto);
        }
        let (corto, titulo, sub) = self.dice_bloqueo();
        if mini {
            self.texto_mini(62.0, r, corto, if a.callado { t.tenue } else { t.texto });
        } else {
            self.titulo(102.0, r.height(), titulo, sub, 280.0);
        }
    }

    // ---- descarga: un aro que se cierra y su visto

    fn ancho_ficha(&self) -> f32 {
        self.z.mide(&self.c.a.extension, self.normal(11.0).fuerte()).ceil() + 16.0
    }

    fn descarga(&self, r: Rect) {
        let (a, z, t) = (&self.c.a, self.z, self.t);
        let mini = a.mini;
        let k = if mini { 0.56 } else { 1.0 };
        let estreno = self.estreno(1.1);
        let (aro, visto) = ((estreno / 0.7).min(1.0), ((estreno - 0.68) / 0.32).clamp(0.0, 1.0));
        let radio = 23.0 * k;
        let centro = pos2(if mini { 8.0 } else { 13.0 } + radio, r.height() / 2.0);
        z.circulo(centro, radio, con_alfa(t.acento, visto));
        z.arco_desde(centro, radio - 2.0 * k, 4.0 * k, 0.0, 360.0, t.linea());
        z.arco(centro, radio - 2.0 * k, 4.0 * k, aro, t.acento);
        if visto > 0.0 {
            let marca = [vec2(-9.0, 1.0), vec2(-2.0, 8.0), vec2(10.0, -6.0)].map(|d| centro + d * k);
            let v = trozo(&marca, visto);
            z.trazo(&v, 4.5 * k, t.en_acento);
            if v.len() > 2 {
                z.circulo(v[1], 2.25 * k, t.en_acento);
            }
        }
        if mini {
            return self.texto_mini(42.0, r, &a.archivo, t.texto);
        }
        self.titulo(74.0, r.height(), &a.archivo, &a.sub, 230.0);
        if !a.extension.is_empty() {
            let ancho = self.ancho_ficha();
            let ficha = caja(r.width() - 16.0 - ancho, r.height() / 2.0 - 12.0, ancho, 24.0);
            z.rect(ficha, 6.0, t.sutil());
            z.texto(ficha, Align::Center, &a.extension, self.normal(11.0).fuerte());
        }
    }

    // ---- Claude: su muñeco, de pie sobre la tarjeta

    fn naranja(&self) -> Color32 {
        self.c.a.color_pixel.unwrap_or(Color32::from_rgb(0xd9, 0x77, 0x57))
    }

    fn claude(&self, r: Rect) {
        let (a, reloj) = (&self.c.a, self.reloj());
        let mini = a.mini;
        let salto = if a.pide { (4.0 * PI * reloj / 3.0).sin().max(0.0) * if mini { 2.0 } else { 5.0 } } else { 0.0 };
        let (esquina, mide) =
            if mini { (pos2(14.0, 13.0 - salto), 2.0) } else { (pos2(r.width() - 70.0, -27.0 - salto), 4.0) };
        let ojo = Some(Color32::from_rgb(0x1a, 0x12, 0x10));
        self.pixeles(esquina, mide, self.naranja(), ojo, reloj > 2.2 && reloj < 2.35);
        if mini {
            self.texto_mini(50.0, r, &a.texto, self.t.texto);
        } else {
            self.titulo(18.0, r.height(), &a.texto, &a.sub, 320.0);
        }
    }

    // ---- interruptor

    fn interruptor(&self, r: Rect) {
        let (a, z, t) = (&self.c.a, self.z, self.t);
        let (mini, k) = (a.mini, self.c.llave.en(self.ahora));
        let alto = if mini { 24.0 } else { 36.0 };
        let sitio = caja(if mini { 8.0 } else { 14.0 }, (r.height() - alto) / 2.0, alto * 1.75, alto);
        let (lleno, encima) = a.tinte.map_or((t.acento, t.en_acento), |c| (c, t.panel));
        z.rect(sitio, alto / 2.0, con_alfa(t.texto, 0.14));
        z.opaca(k).rect(sitio, alto / 2.0, lleno);
        z.borde(sitio, alto / 2.0, 1.0, t.linea());
        let d = alto - 6.0;
        let centro = pos2(sitio.left() + 3.0 + (sitio.width() - d - 6.0) * k + d / 2.0, sitio.center().y);
        z.circulo(centro, d / 2.0, mezcla(t.tenue, encima, k));
        if let Some(i) = a.icono {
            self.glifo(centro, i, if mini { 12.0 } else { 18.0 }, if k > 0.5 { lleno } else { t.panel });
        }
        if mini {
            self.texto_mini(60.0, r, &a.texto, if a.callado { t.tenue } else { t.texto });
        } else {
            self.titulo(92.0, r.height(), &a.texto, &a.sub, 270.0);
        }
    }

    // ---- tema: sus colores, en abanico

    fn tema(&self, r: Rect) {
        let (a, z, t) = (&self.c.a, self.z, self.t);
        let mini = a.mini;
        let suyos = [t.acento, t.texto, t.tenue, mezcla(t.panel, t.texto, 0.12), t.barra];
        let colores = if a.colores.len() == 5 { &a.colores[..] } else { &suyos[..] };
        let (x, d, paso) = if mini { (12.0, 18.0, 10.0) } else { (16.0, 32.0, 19.0) };
        let abre = Curva::Salir.en(self.estreno(0.45));
        for i in (0..5).rev() {
            let centro = pos2(x + i as f32 * paso * abre + d / 2.0, r.height() / 2.0);
            z.circulo(centro, d / 2.0, colores[i]);
            z.aro(centro, d / 2.0, 1.5, mezcla(t.panel, t.texto, 0.3));
        }
        if mini {
            self.texto_mini(82.0, r, &a.texto, t.texto);
        } else {
            self.titulo(142.0, r.height(), &a.texto, &a.sub, 240.0);
        }
    }
}

fn alto_titulo(sub: &str) -> f32 {
    linea(13.0) + if sub.is_empty() { 0.0 } else { 4.0 + linea(11.0) }
}

/// El principio de una línea: la parte `cuanto` de lo que mide.
fn trozo(v: &[Pos2], cuanto: f32) -> Vec<Pos2> {
    let largo: f32 = v.windows(2).map(|p| p[0].distance(p[1])).sum();
    let mut queda = largo * cuanto.clamp(0.0, 1.0);
    let mut sale = vec![v[0]];
    for p in v.windows(2) {
        let d = p[0].distance(p[1]);
        if d >= queda {
            if queda > 0.0 {
                sale.push(p[0] + (p[1] - p[0]) * (queda / d));
            }
            break;
        }
        sale.push(p[1]);
        queda -= d;
    }
    sale
}

fn minutos(segundos: f64) -> String {
    let t = segundos as u64;
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn corta_una_linea() {
        let v = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0)];
        assert_eq!(trozo(&v, 0.75), [v[0], v[1], pos2(10.0, 5.0)]);
        assert_eq!(trozo(&v, 1.0), v);
        assert_eq!(trozo(&v, 0.0), [v[0]]);
    }

    #[test]
    fn dice_los_minutos() {
        assert_eq!((minutos(65.9), minutos(3725.0)), ("1:05".into(), "1:02:05".into()));
    }
}

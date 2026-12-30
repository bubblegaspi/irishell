//! Un trozo de la interfaz con su opacidad y su escala. Las medidas son las del escritorio, no píxeles.

use crate::color::{con_alfa, entre, mezcla};
use crate::marcas::Tramo;
use egui::emath::{Rot2, TSTransform};
use egui::epaint::text::VariationCoords;
use egui::epaint::{RectShape, RoundedRect, Shadow, TextShape, tessellator::path::rounded_rectangle};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Galley, Margin, Mesh, Painter,
    Pos2, Rect, Shape, Stroke, StrokeKind, TextureId, Vec2, pos2, vec2,
};
use std::sync::Arc;

/// Lo gruesa que es una letra. Con el número con el que lo dice la fuente.
#[derive(Clone, Copy, PartialEq)]
pub enum Peso {
    Normal = 400,
    Medio = 500,
    Fuerte = 600,
    Grueso = 700,
    Mucho = 800,
}

impl Peso {
    fn familia(self) -> FontFamily {
        match self {
            Self::Normal => FontFamily::Proportional,
            _ => FontFamily::Name(format!("inter{}", self as u16).into()),
        }
    }
}

fn iconos() -> FontFamily {
    FontFamily::Name("iconos".into())
}

pub fn letras(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    static INTER: &[u8] = include_bytes!("../assets/Inter.ttf");
    for peso in [Peso::Normal, Peso::Medio, Peso::Fuerte, Peso::Grueso, Peso::Mucho] {
        let (mut fuente, nombre) = (FontData::from_static(INTER), format!("{}", peso as u16));
        fuente.tweak.coords = VariationCoords::new([(b"wght", peso as u16 as f32)]);
        f.font_data.insert(nombre.clone(), fuente.into());
        f.families.insert(peso.familia(), vec![nombre]);
    }
    f.font_data.insert("iconos".into(), FontData::from_static(include_bytes!("../assets/Iconos.ttf")).into());
    // La de ancho fijo, del equipo si está: proyectada en memoria, solo ocupa lo que se use de ella.
    let fijo = std::fs::File::open("/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf").ok();
    // SAFETY: es una fuente del sistema y se deja proyectada hasta el final.
    let fijo = fijo.and_then(|a| unsafe { memmap2::Mmap::map(&a) }.ok()).map(|m| {
        f.font_data.insert("fijo".into(), FontData::from_static(Box::leak(Box::new(m))).into());
        "fijo".to_owned()
    });
    f.families.insert(FontFamily::Monospace, fijo.into_iter().chain(["400".to_owned()]).collect());
    f.families.insert(iconos(), vec!["iconos".into()]);
    // Aparte, para que los emojis salgan en color aunque Inter tenga esa letra («❤»).
    let emojis = crate::fuentes::de_emojis().map(|d| {
        f.font_data.insert("emojis".into(), d.into());
        "emojis".to_owned()
    });
    f.families.insert(FontFamily::Name("emojis".into()), emojis.into_iter().chain(["400".to_owned()]).collect());
    ctx.set_fonts(f);
    crate::fuentes::poner(ctx);
}

/// Cómo es un texto.
#[derive(Clone, Copy)]
pub struct Letra {
    pub mide: f32,
    pub peso: Peso,
    pub color: Color32,
}

pub fn letra(mide: f32, color: Color32) -> Letra {
    Letra { mide, peso: Peso::Normal, color }
}

impl Letra {
    pub fn fuerte(self) -> Self {
        self.de(Peso::Fuerte)
    }
    pub fn de(self, peso: Peso) -> Self {
        Self { peso, ..self }
    }
    fn formato(&self) -> TextFormat {
        TextFormat { font_id: FontId::new(self.mide, self.peso.familia()), color: self.color, ..Default::default() }
    }
}

/// Cómo se escribe un texto con formato.
pub struct Rico {
    pub l: Letra,
    pub enlace: Color32,
    pub mencion: Color32,
    pub tenue: Color32,
    /// Detrás del código.
    pub fondo: Color32,
    /// Lo que tapa el texto oculto; `None`, ya se puede leer.
    pub tapado: Option<Color32>,
}

impl Rico {
    /// `e`: cuánto se agranda.
    fn formato(&self, t: &Tramo, e: f32) -> TextFormat {
        let s = t.e;
        let mide = self.l.mide * e * if s.titulo { 1.15 } else { 1.0 };
        let peso = match () {
            _ if s.negrita => Peso::Grueso,
            _ if s.titulo || s.mencion => Peso::Fuerte,
            _ => self.l.peso,
        };
        let color = match () {
            _ if s.oculto && self.tapado.is_some() => Color32::TRANSPARENT,
            _ if s.mencion => self.mencion,
            _ if s.enlace => self.enlace,
            _ if s.tenue => self.tenue,
            _ => self.l.color,
        };
        let raya = |si: bool| if si { Stroke::new(e, color) } else { Stroke::NONE };
        let mut f = Letra { mide, peso, color }.formato();
        (f.italics, f.underline, f.strikethrough) = (s.cursiva, raya(s.subrayado), raya(s.tachado));
        let fondo = match () {
            _ if s.oculto => self.tapado.unwrap_or(self.fondo),
            _ if s.mencion => con_alfa(self.mencion, 0.16),
            _ if s.codigo => self.fondo,
            _ => return f,
        };
        (f.background, f.expand_bg) = (fondo, 0.0);
        f.background_margin = Margin::symmetric((3.0 * e).round() as i8, 0);
        f.background_corner_radius = CornerRadius::same((4.0 * e).round() as u8);
        f
    }
}

#[derive(Clone)]
pub struct Zona {
    /// La ventana entera.
    pub todo: Rect,
    pub p: Painter,
    pub tf: TSTransform,
}

/// `[x, y, ancho, alto]`.
pub fn caja(x: f32, y: f32, ancho: f32, alto: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(ancho, alto))
}

impl Zona {
    pub fn opaca(&self, cuanto: f32) -> Self {
        let mut z = self.clone();
        z.p.multiply_opacity(cuanto.clamp(0.0, 1.0));
        z
    }

    /// Más grande o más pequeña, sin mover `centro`.
    pub fn escalada(&self, centro: Pos2, e: f32) -> Self {
        let t = TSTransform::from_translation(centro.to_vec2())
            * TSTransform::from_scaling(e)
            * TSTransform::from_translation(-centro.to_vec2());
        Self { tf: self.tf * t, ..self.clone() }
    }

    pub fn movida(&self, d: Vec2) -> Self {
        Self { tf: self.tf * TSTransform::from_translation(d), ..self.clone() }
    }

    pub fn recortada(&self, r: Rect) -> Self {
        let mut z = self.clone();
        z.p.set_clip_rect((self.tf * r).intersect(self.p.clip_rect()));
        z
    }

    pub fn poner(&self, s: impl Into<Shape>) {
        let mut s = s.into();
        s.transform(self.tf);
        self.p.add(s);
    }

    pub fn circulo(&self, centro: Pos2, radio: f32, color: Color32) {
        self.poner(Shape::circle_filled(centro, radio, color));
    }

    pub fn aro(&self, centro: Pos2, radio: f32, grosor: f32, color: Color32) {
        self.poner(Shape::circle_stroke(centro, radio - grosor / 2.0, Stroke::new(grosor, color)));
    }

    pub fn rect(&self, r: Rect, redondeo: f32, color: Color32) {
        self.poner(RectShape::filled(r, redondeo, color));
    }

    pub fn borde(&self, r: Rect, redondeo: f32, grosor: f32, color: Color32) {
        self.poner(RectShape::stroke(r, redondeo, Stroke::new(grosor, color), StrokeKind::Inside));
    }

    /// Un rectángulo que ha dado `angulo` (en radianes, como las agujas del reloj) alrededor de `eje`.
    pub fn girado(&self, r: Rect, redondeo: f32, angulo: f32, eje: Pos2, color: Color32) {
        let s = RectShape::filled(r, redondeo, color).with_round_to_pixels(false);
        self.poner(s.with_angle_and_pivot(angulo, eje));
    }

    pub fn imagen(&self, r: Rect, redondeo: f32, t: TextureId, trozo: Rect, opacidad: f32) {
        let blanco = Color32::WHITE.gamma_multiply(opacidad);
        self.poner(RectShape::filled(r, redondeo, blanco).with_texture(t, trozo));
    }

    /// Un color, o una imagen, en la parte de arriba de una tarjeta: solo se redondean las esquinas de arriba.
    pub fn arriba(&self, r: Rect, redondeo: f32, color: Color32, imagen: Option<(TextureId, Rect)>) {
        let n = redondeo.round() as u8;
        let mut forma = RectShape::filled(r, CornerRadius { nw: n, ne: n, sw: 0, se: 0 }, color);
        if let Some((t, trozo)) = imagen {
            forma = forma.with_texture(t, trozo);
        }
        self.poner(forma);
    }

    /// Lo que mide un píxel de la pantalla: con lo que se suaviza un borde.
    fn pixel(&self) -> f32 {
        1.0 / (self.p.pixels_per_point() * self.tf.scaling)
    }

    fn componer(&self, s: &str, l: Letra, ancho: f32, filas: usize) -> Arc<Galley> {
        let mut j = LayoutJob::single_section(s.to_owned(), l.formato());
        // Ni un pelo de menos: la medida propia redondeada no puede cortar el texto.
        j.wrap =
            TextWrapping { max_width: ancho + 0.5, max_rows: filas, break_anywhere: filas == 1, ..Default::default() };
        self.p.layout_job(j)
    }

    pub fn mide(&self, s: &str, l: Letra) -> f32 {
        self.componer(s, l, f32::INFINITY, 1).size().x
    }

    /// Con qué tamaño se hace la letra en una zona ampliada o encogida: del que se va a ver, que estirada sale borrosa.
    /// De octavo en octavo de píxel, para no hacer una letra nueva en cada cuadro de una animación.
    fn a_su_medida(&self, mide: f32) -> (f32, f32) {
        let nueva = (mide * self.tf.scaling * 8.0).round().max(8.0) / 8.0;
        (nueva, nueva / mide)
    }

    /// En una línea, centrado de arriba abajo en la caja; si no cabe, acaba en puntos suspensivos.
    pub fn texto(&self, r: Rect, donde: Align, s: &str, l: Letra) {
        let (mide, e) = self.a_su_medida(l.mide);
        let g = self.componer(s, Letra { mide, ..l }, r.width() * e, 1);
        let mide = g.size();
        let a = match donde {
            Align::Min => Align2::LEFT_CENTER,
            Align::Center => Align2::CENTER_CENTER,
            Align::Max => Align2::RIGHT_CENTER,
        };
        self.p.add(TextShape::new(a.align_size_within_rect(mide, self.tf * r).min, g, l.color));
    }

    /// Varias líneas desde arriba de la caja, con sus saltos; lo que no quepa acaba en puntos suspensivos. `interlinea`:
    /// lo que mide cada línea, por lo que mide la letra. `fijo`: con la letra de ancho fijo.
    pub fn parrafo(&self, r: Rect, s: &str, l: Letra, interlinea: f32, fijo: bool) {
        let (mide, e) = self.a_su_medida(l.mide);
        let mut f = Letra { mide, ..l }.formato();
        if fijo {
            f.font_id = FontId::new(mide, FontFamily::Monospace);
        }
        let alto = (mide * interlinea).round();
        f.line_height = Some(alto);
        let mut j = LayoutJob::single_section(s.to_owned(), f);
        let filas = ((r.height() * e / alto) as usize).max(1);
        j.wrap = TextWrapping { max_width: r.width() * e, max_rows: filas, ..Default::default() };
        let g = self.p.layout_job(j);
        self.p.add(TextShape::new(self.tf * r.min, g, l.color));
    }

    /// Un texto con formato, desde esa esquina. Devuelve lo que mide; sin `pinta`, solo lo mide.
    pub fn rico(&self, en: Pos2, v: &[Tramo], como: &Rico, ancho: f32, filas: usize, pinta: bool) -> Vec2 {
        let (_, e) = self.a_su_medida(como.l.mide);
        let mut j = LayoutJob::default();
        for t in v {
            let f = como.formato(t, e);
            // Un emoji tiene sus propios colores: tapado, se le ve igual.
            let tapado = t.e.oculto && como.tapado.is_some();
            let ciego: String;
            let texto = if tapado && !t.texto.is_ascii() {
                ciego = t.texto.chars().map(|c| if c.is_alphanumeric() || c == ' ' { c } else { '\u{2002}' }).collect();
                &ciego
            } else {
                &t.texto
            };
            j.append(texto, 0.0, f);
        }
        let max_width = ancho * e + 0.5;
        j.wrap = TextWrapping { max_width, max_rows: filas, break_anywhere: filas == 1, ..Default::default() };
        let g = self.p.layout_job(j);
        let mide = g.size() / e;
        if pinta {
            self.p.add(TextShape::new(self.tf * en, g, como.l.color));
        }
        mide
    }

    /// Un emoji, en color, centrado en la caja.
    pub fn emoji(&self, r: Rect, s: &str, mide: f32) {
        let (mide, _) = self.a_su_medida(mide);
        let letra = FontId::new(mide, FontFamily::Name("emojis".into()));
        let g = self.p.layout_no_wrap(s.to_string(), letra, Color32::WHITE);
        self.p.add(TextShape::new(self.tf * r.center() - g.size() / 2.0, g, Color32::WHITE));
    }

    pub fn icono(&self, r: Rect, s: char, mide: f32, color: Color32) {
        let (mide, _) = self.a_su_medida(mide);
        let g = self.p.layout_no_wrap(s.to_string(), FontId::new(mide, iconos()), color);
        // Por lo dibujado y no por la caja de la letra: así quedan centrados de verdad.
        self.p.add(TextShape::new(self.tf * r.center() - g.mesh_bounds.center().to_vec2(), g, color));
    }

    /// Para los que crecen: mientras se mueve se estira la misma letra, y al quedarse quieto se hace una de su tamaño.
    pub fn icono_escalado(&self, centro: Pos2, s: char, mide: f32, color: Color32, e: f32, quieto: bool) {
        if quieto || (e - 1.0).abs() < 0.001 {
            return self.icono(Rect::from_center_size(centro, Vec2::ZERO), s, mide * e, color);
        }
        let g = self.p.layout_no_wrap(s.to_string(), FontId::new(mide, iconos()), color);
        let d = g.mesh_bounds.center().to_vec2();
        self.escalada(centro, e).poner(TextShape::new(centro - d, g, color));
    }

    /// Lo que ocupa con `cifras`.
    pub fn mide_cifras(&self, s: &str, l: Letra) -> f32 {
        self.trozos(s, l).iter().map(|t| t.1).sum()
    }

    /// Las cifras de una en una, todas del mismo ancho; lo demás, seguido.
    fn trozos<'s>(&self, s: &'s str, l: Letra) -> Vec<(&'s str, f32)> {
        let cero = self.mide("0", l);
        let mut v = Vec::new();
        let mut resto = s;
        while let Some(c) = resto.chars().next() {
            let n =
                if c.is_ascii_digit() { 1 } else { resto.find(|c: char| c.is_ascii_digit()).unwrap_or(resto.len()) };
            let (uno, sigue) = resto.split_at(n);
            v.push((uno, if c.is_ascii_digit() { cero } else { self.mide(uno, l) }));
            resto = sigue;
        }
        v
    }

    /// Un texto en el que todas las cifras ocupan lo mismo, para que no baile al cambiar. Devuelve lo que ocupa.
    pub fn cifras(&self, r: Rect, donde: Align, s: &str, l: Letra) -> f32 {
        let trozos = self.trozos(s, l);
        let ancho: f32 = trozos.iter().map(|t| t.1).sum();
        let mut x = match donde {
            Align::Min => r.left(),
            Align::Center => r.center().x - ancho / 2.0,
            Align::Max => r.right() - ancho,
        };
        for (s, a) in trozos {
            self.texto(caja(x, r.top(), a, r.height()), Align::Center, s, l);
            x += a;
        }
        ancho
    }

    /// Lo ancho que es un icono por lo dibujado, en píxeles enteros.
    pub fn tinta(&self, s: char, mide: f32) -> f32 {
        let g = self.p.layout_no_wrap(s.to_string(), FontId::new(mide, iconos()), Color32::WHITE);
        g.mesh_bounds.width().ceil()
    }

    /// Una imagen sumada a lo que hay: aclara lo que tiene debajo.
    pub fn imagen_sumada(&self, r: Rect, t: TextureId, trozo: Rect, cuanto: f32) {
        let luz = Color32::from_additive_luminance((255.0 * cuanto) as u8);
        self.poner(RectShape::filled(r, 0.0, luz).with_texture(t, trozo));
    }

    /// Una letra que crece o encoge. Como con `icono_escalado`, solo se hace de su tamaño al quedarse quieta.
    pub fn letra_escalada(&self, centro: Pos2, s: &str, l: Letra, e: f32, quieta: bool) {
        let mide = if quieta { l.mide * e } else { l.mide };
        let g = self.componer(s, Letra { mide, ..l }, f32::INFINITY, 1);
        let z = if quieta { self.clone() } else { self.escalada(centro, e) };
        z.poner(TextShape::new(centro - g.size() / 2.0, g, l.color));
    }

    /// Un icono que ha dado `angulo` alrededor de `eje`.
    pub fn icono_girado(&self, centro: Pos2, s: char, mide: f32, color: Color32, angulo: f32, eje: Pos2) {
        let g = self.p.layout_no_wrap(s.to_string(), FontId::new(mide, iconos()), color);
        let esquina = centro - g.mesh_bounds.center().to_vec2();
        let esquina = eje + Rot2::from_angle(angulo) * (esquina - eje);
        self.poner(TextShape::new(esquina, g, color).with_angle(angulo));
    }

    /// Un trozo de aro con los extremos redondos, desde arriba y como las agujas del reloj. `cuanto` va de 0 a 1.
    pub fn arco(&self, centro: Pos2, radio: f32, grosor: f32, cuanto: f32, color: Color32) {
        self.arco_desde(centro, radio, grosor, -90.0, 360.0 * cuanto, color);
    }

    /// Lo mismo en grados, desde donde se diga: 0 es la derecha.
    pub fn arco_desde(&self, centro: Pos2, radio: f32, grosor: f32, desde: f32, abre: f32, color: Color32) {
        if abre <= 0.0 {
            return;
        }
        let entero = abre >= 359.9;
        let pasos = (abre / 5.0).ceil().max(2.0) as usize;
        let en = |i: usize| centro + radio * Vec2::angled((desde + abre * i as f32 / pasos as f32).to_radians());
        let v: Vec<Pos2> = (0..=pasos).map(en).collect();
        if entero {
            return self.aro(centro, radio + grosor / 2.0, grosor, color);
        }
        self.trazo(&v, grosor, color);
    }

    /// Una línea por esos puntos, con los extremos redondos. En una sola pieza: transparente, no se le notan las juntas.
    pub fn trazo(&self, v: &[Pos2], grosor: f32, color: Color32) {
        if v.len() < 2 || color.a() == 0 {
            return;
        }
        let px = self.pixel();
        let (dentro, fuera) = (((grosor - px) / 2.0).max(0.0), (grosor + px) / 2.0);
        let hacia = |i: usize| (v[i + 1] - v[i]).normalized();
        let mut m = Mesh::default();
        for (i, p) in v.iter().enumerate() {
            let (a, b) = (hacia(i.saturating_sub(1)), hacia(i.min(v.len() - 2)));
            let medio = (a + b).normalized().rot90();
            // En una esquina hay que alejarse más, sin que se dispare en las muy cerradas.
            let n = medio / medio.dot(b.rot90()).max(0.5);
            for (d, c) in
                [(-fuera, Color32::TRANSPARENT), (-dentro, color), (dentro, color), (fuera, Color32::TRANSPARENT)]
            {
                m.colored_vertex(*p + n * d, c);
            }
            if i > 0 {
                let k = 4 * i as u32;
                for j in 0..3 {
                    m.add_triangle(k - 4 + j, k - 3 + j, k + j);
                    m.add_triangle(k + j, k - 3 + j, k + 1 + j);
                }
            }
        }
        for (p, sale) in [(v[0], -hacia(0)), (v[v.len() - 1], hacia(v.len() - 2))] {
            let centro = m.vertices.len() as u32;
            m.colored_vertex(p, color);
            const PASOS: u32 = 8;
            for i in 0..=PASOS {
                let d = Rot2::from_angle(std::f32::consts::PI * (i as f32 / PASOS as f32 - 0.5)) * sale;
                m.colored_vertex(p + d * dentro, color);
                m.colored_vertex(p + d * fuera, Color32::TRANSPARENT);
                if i > 0 {
                    let k = centro + 1 + 2 * i;
                    m.add_triangle(centro, k - 2, k);
                    m.add_triangle(k - 2, k - 1, k);
                    m.add_triangle(k, k - 1, k + 1);
                }
            }
        }
        self.poner(Shape::mesh(m));
    }

    /// Un disco con un color arriba y otro abajo.
    pub fn disco(&self, centro: Pos2, radio: f32, arriba: Color32, abajo: Color32) {
        let px = self.pixel();
        let mut m = Mesh::default();
        m.colored_vertex(centro, entre(arriba, abajo, 0.5));
        const PASOS: u32 = 64;
        for i in 0..PASOS {
            let d = Vec2::angled(std::f32::consts::TAU * i as f32 / PASOS as f32);
            m.colored_vertex(centro + d * (radio - px / 2.0), entre(arriba, abajo, (d.y + 1.0) / 2.0));
            m.colored_vertex(centro + d * (radio + px / 2.0), Color32::TRANSPARENT);
            let (a, b) = (1 + 2 * i, 1 + 2 * ((i + 1) % PASOS));
            m.add_triangle(0, a, b);
            m.add_triangle(a, a + 1, b);
            m.add_triangle(b, a + 1, b + 1);
        }
        self.poner(Shape::mesh(m));
    }

    /// Una luz que sale de `centro`, recortada a una caja redondeada. `colores`: a qué parte del `radio` va cada uno,
    /// de dentro afuera; más allá sigue el último.
    pub fn luz(&self, r: Rect, redondeo: f32, centro: Pos2, radio: f32, colores: &[(f32, Color32)]) {
        let redondeo = redondeo.clamp(0.0, r.size().min_elem().max(0.0) / 2.0);
        let color = |d: f32| {
            let p = d / radio;
            let i = colores.partition_point(|c| c.0 <= p);
            match (i.checked_sub(1).map(|i| colores[i]), colores.get(i)) {
                (Some(a), Some(b)) => entre(a.1, b.1, (p - a.0) / (b.0 - a.0)),
                (Some(a), None) => a.1,
                (None, _) => colores[0].1,
            }
        };
        // Hacia cada punto del borde, y además cada pocos grados: si no, en los lados rectos saldría con esquinas.
        let mut hacia: Vec<Vec2> = contorno(r, redondeo).into_iter().map(|p| p - centro).collect();
        hacia.extend((0..90).map(|i| {
            let d = Vec2::angled(std::f32::consts::TAU * i as f32 / 90.0);
            d * hasta_el_borde(r, redondeo, centro, d)
        }));
        hacia.sort_by(|a, b| a.angle().total_cmp(&b.angle()));
        let px = self.pixel();
        let aros = colores.len() as u32 + 1;
        let mut m = Mesh::default();
        for h in &hacia {
            let (borde, d) = (h.length(), h.normalized());
            let lleno = (borde - px).max(0.0);
            for (parte, _) in colores {
                let l = (parte * radio).min(lleno);
                m.colored_vertex(centro + d * l, color(l));
            }
            m.colored_vertex(centro + d * lleno, color(lleno));
            m.colored_vertex(centro + d * borde, Color32::TRANSPARENT);
        }
        let (n, ancho) = (hacia.len() as u32, aros + 1);
        for i in 0..n {
            let (a, b) = (i * ancho, (i + 1) % n * ancho);
            for j in 0..aros {
                m.add_triangle(a + j, a + j + 1, b + j);
                m.add_triangle(b + j, a + j + 1, b + j + 1);
            }
        }
        self.poner(Shape::mesh(m));
    }

    /// Un color que cambia de izquierda a derecha en una caja redondeada, solo en los primeros `hasta`.
    pub fn degradado(&self, r: Rect, redondeo: f32, hasta: f32, color: impl Fn(f32) -> Color32) {
        let mut m = Mesh::default();
        let esquina = (0..=12).map(|i| redondeo * (1.0 - (i as f32 / 12.0 * std::f32::consts::FRAC_PI_2).cos()));
        for (i, x) in esquina.chain([hasta]).enumerate() {
            // Lo que se come la esquina a esa altura.
            let d = (redondeo - x).max(0.0);
            let come = redondeo - (redondeo * redondeo - d * d).max(0.0).sqrt();
            m.colored_vertex(pos2(r.left() + x, r.top() + come), color(x));
            m.colored_vertex(pos2(r.left() + x, r.bottom() - come), color(x));
            if i > 0 {
                let k = 2 * i as u32;
                m.add_triangle(k - 2, k - 1, k);
                m.add_triangle(k, k - 1, k + 1);
            }
        }
        self.poner(Shape::mesh(m));
    }

    /// Un color que cambia de arriba abajo en una caja redondeada. `color`: de 0, arriba, a 1.
    pub fn velo(&self, r: Rect, redondeo: f32, color: impl Fn(f32) -> Color32) {
        let paso = |i: usize| redondeo * (1.0 - (i as f32 / 12.0 * std::f32::consts::FRAC_PI_2).cos());
        let (alto, medio) = (r.height(), (1..8).map(|i| i as f32 / 8.0));
        let altos = (0..=12).map(paso).chain(medio.map(|p| redondeo + (alto - 2.0 * redondeo) * p));
        let mut m = Mesh::default();
        for (i, y) in altos.chain((0..=12).rev().map(|i| alto - paso(i))).enumerate() {
            // Lo que se come la esquina a esa altura.
            let d = (redondeo - y.min(alto - y)).max(0.0);
            let come = redondeo - (redondeo * redondeo - d * d).max(0.0).sqrt();
            m.colored_vertex(pos2(r.left() + come, r.top() + y), color(y / alto));
            m.colored_vertex(pos2(r.right() - come, r.top() + y), color(y / alto));
            if i > 0 {
                let k = 2 * i as u32;
                m.add_triangle(k - 2, k - 1, k);
                m.add_triangle(k, k - 1, k + 1);
            }
        }
        self.poner(Shape::mesh(m));
    }

    /// Lo que asoma por debajo de una superficie que flota.
    pub fn sombra(&self, r: Rect, redondeo: f32, cuanto: f32) {
        let s = Shadow { offset: [0, 4], blur: 18, spread: 0, color: Color32::from_black_alpha((82.0 * cuanto) as u8) };
        self.poner(s.as_shape(r.shrink(3.0), (redondeo - 3.0).max(0.0)));
    }

    pub fn brillo(&self, r: Rect, redondeo: f32, relleno: Color32, filo: Color32) {
        self.poner(Shape::Vec(brillo(r, redondeo, relleno, filo)));
    }

    /// Una superficie: relleno, borde y brillo.
    pub fn superficie(&self, r: Rect, redondeo: f32, relleno: Color32, filo: Color32) {
        self.poner(Shape::Vec(superficie(r, redondeo, relleno, filo)));
    }
}

/// La parte de una imagen de proporción `imagen` que llena un hueco de proporción `hueco` sin deformarse.
pub fn cubrir(imagen: f32, hueco: f32) -> Rect {
    let v = if imagen > hueco { vec2(hueco / imagen, 1.0) } else { vec2(1.0, imagen / hueco) };
    Rect::from_center_size(pos2(0.5, 0.5), v)
}

/// Cuánto hay en esa dirección desde un punto de dentro.
fn hasta_el_borde(r: Rect, redondeo: f32, desde: Pos2, d: Vec2) -> f32 {
    let nucleo = r.shrink(redondeo);
    let (mut a, mut b) = (0.0, r.width() + r.height());
    for _ in 0..20 {
        let m = (a + b) / 2.0;
        let p = desde + d * m;
        if (p - nucleo.clamp(p)).length() <= redondeo { a = m } else { b = m }
    }
    a
}

/// La luz de arriba de las superficies: un velo que se apaga hacia la mitad y un filo más claro.
fn brillo(r: Rect, redondeo: f32, relleno: Color32, filo: Color32) -> Vec<Shape> {
    let mut formas = Vec::new();
    let luz = |c: Color32, cuanto: f32, a: f32| {
        let [cr, cg, cb, _] = c.to_srgba_unmultiplied();
        con_alfa(mezcla(Color32::from_rgb(cr, cg, cb), Color32::WHITE, cuanto), a)
    };
    let fin = r.top() + r.height() * 0.55;
    let mut v: Vec<Pos2> = contorno(r.shrink(0.5), redondeo).into_iter().filter(|p| p.y < fin).collect();
    if v.len() < 3 {
        return formas;
    }
    v.extend([pos2(r.right() - 0.5, fin), pos2(r.left() + 0.5, fin)]);
    let medio = r.center().x;
    // En el orden de las agujas del reloj, para que el abanico no se cruce.
    let centro = pos2(medio, (r.top() + fin) / 2.0);
    v.sort_by(|a, b| (a.y - centro.y).atan2(a.x - centro.x).total_cmp(&(b.y - centro.y).atan2(b.x - centro.x)));
    let mut m = Mesh::default();
    let arriba = |y: f32| 1.0 - ((y - r.top()) / (fin - r.top())).clamp(0.0, 1.0);
    let claro = luz(relleno, 0.6, 1.0);
    for p in &v {
        m.colored_vertex(*p, con_alfa(claro, 0.16 * arriba(p.y) * relleno.a() as f32 / 255.0));
    }
    for i in 1..v.len() as u32 - 1 {
        m.add_triangle(0, i, i + 1);
    }
    formas.push(Shape::mesh(m));

    let (fuera, dentro) = (contorno(r, redondeo), contorno(r.shrink(1.0), (redondeo - 1.0).max(0.0)));
    if fuera.len() != dentro.len() {
        return formas;
    }
    let claro = luz(filo, 0.7, 1.0);
    let mut m = Mesh::default();
    for (a, b) in fuera.iter().zip(&dentro) {
        for p in [a, b] {
            let alto = 1.0 - ((p.y - r.top()) / (r.height() * 0.8)).clamp(0.0, 1.0);
            m.colored_vertex(*p, con_alfa(claro, 0.35 * alto * filo.a() as f32 / 255.0));
        }
    }
    let n = fuera.len() as u32;
    for i in 0..n {
        let (a, b) = (2 * i, 2 * ((i + 1) % n));
        m.add_triangle(a, a + 1, b);
        m.add_triangle(b, a + 1, b + 1);
    }
    formas.push(Shape::mesh(m));
    formas
}

pub fn superficie(r: Rect, redondeo: f32, relleno: Color32, filo: Color32) -> Vec<Shape> {
    let mut v = vec![RectShape::new(r, redondeo, relleno, Stroke::new(1.0, filo), StrokeKind::Inside).into()];
    v.extend(brillo(r, redondeo, relleno, filo));
    v
}

pub fn contorno(r: Rect, redondeo: f32) -> Vec<Pos2> {
    let mut v = Vec::new();
    rounded_rectangle(&mut v, RoundedRect::new(r, redondeo));
    v
}

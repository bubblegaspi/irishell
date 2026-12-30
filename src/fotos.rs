//! Las imágenes de los avisos: se leen en un hilo aparte y se guardan las últimas.

use crate::color::hsl;
use calloop::channel::Sender;
use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use image::{DynamicImage, RgbImage, RgbaImage};
use resvg::{tiny_skia, usvg};
use std::path::PathBuf;
use std::process::{Command, Stdio};

const TOPE: u64 = 64 << 20;

/// Para qué son.
#[derive(Clone, Copy, PartialEq)]
pub enum Clase {
    /// Pocas y grandes, con su fondo borroso.
    Caratulas,
    /// Las caras y los iconos de las notificaciones: muchas y pequeñas, y pueden ser transparentes.
    Caras,
    /// Lo que enseña la vista previa del lanzador: imágenes y carátulas.
    Vista,
    /// Las imágenes copiadas, en sus tarjetas del portapapeles.
    Tira,
    /// Los iconos de la barra y las carátulas en pequeño, de las que hace falta el color.
    Barra,
}

impl Clase {
    /// Lo que se ve de una imagen, como mucho.
    fn lado(self) -> u32 {
        match self {
            Self::Caratulas => 320,
            Self::Caras => 96,
            Self::Barra => 32,
            Self::Vista => 640,
            Self::Tira => 560,
        }
    }
    fn guardadas(self) -> usize {
        match self {
            Self::Caratulas => 3,
            Self::Caras => 64,
            Self::Barra => 96,
            Self::Vista => 8,
            Self::Tira => 24,
        }
    }
}

/// Lo que sale del hilo.
pub struct Hecha {
    nitida: ColorImage,
    borrosa: Option<ColorImage>,
    viva: Option<[f32; 3]>,
}

pub struct Foto {
    pub nitida: TextureHandle,
    /// Solo las carátulas.
    pub borrosa: Option<TextureHandle>,
    /// Su color más vivo, en tono, saturación y luz. Las grises no tienen.
    pub viva: Option<[f32; 3]>,
    /// Desde cuándo se puede ver.
    pub desde: f64,
}

pub type Recado = (String, Option<Hecha>);

pub struct Fotos {
    clase: Clase,
    manda: Sender<Recado>,
    /// Las que se han pedido, la última al final. Sin foto: aún no está, o no se pudo leer.
    todas: Vec<(String, Option<Foto>)>,
}

impl Fotos {
    pub fn nuevas(clase: Clase, manda: Sender<Recado>) -> Self {
        Self { clase, manda, todas: Vec::new() }
    }

    /// `claro`: el tema lo es, y el fondo borroso tiene que serlo también.
    pub fn pedir(&mut self, donde: &str, claro: bool) {
        if let Some(i) = self.todas.iter().position(|f| f.0 == donde) {
            let f = self.todas.remove(i);
            return self.todas.push(f);
        }
        if self.todas.len() >= self.clase.guardadas() {
            self.todas.remove(0);
        }
        self.todas.push((donde.to_owned(), None));
        let (clase, manda, donde) = (self.clase, self.manda.clone(), donde.to_owned());
        std::thread::spawn(move || {
            let hecha = leer(&donde).and_then(|b| abrir(&b, clase.lado())).map(|d| hacer(d, clase, claro));
            _ = manda.send((donde, hecha));
        });
    }

    pub fn llega(&mut self, ctx: &Context, (donde, hecha): Recado, ahora: f64) {
        let Some(f) = self.todas.iter_mut().find(|f| f.0 == donde) else { return };
        f.1 = hecha.map(|h| Foto {
            nitida: ctx.load_texture("foto", h.nitida, TextureOptions::LINEAR),
            borrosa: h.borrosa.map(|b| ctx.load_texture("fondo", b, TextureOptions::LINEAR)),
            viva: h.viva,
            desde: ahora,
        });
    }

    /// Las suelta todas.
    pub fn vaciar(&mut self) {
        self.todas = Vec::new();
    }

    pub fn ver(&self, donde: &str) -> Option<&Foto> {
        self.todas.iter().find(|f| f.0 == donde)?.1.as_ref()
    }
}

fn leer(donde: &str) -> Option<Vec<u8>> {
    if donde == crate::apps::LOGO_DE_CLAUDE {
        return Some(include_bytes!("../assets/claude.svg").to_vec());
    }
    if donde.starts_with("http://") || donde.starts_with("https://") {
        let o = Command::new("curl")
            .args(["-sfL", "-m", "8", "--max-filesize", "10M", "--proto", "=http,https", "--", donde])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        return o.ok().filter(|o| o.status.success()).map(|o| o.stdout);
    }
    let sitio = match donde.strip_prefix("file://") {
        Some(s) => PathBuf::from(descifrar(s)),
        None => PathBuf::from(donde),
    };
    let m = std::fs::metadata(&sitio).ok()?;
    (m.is_file() && m.len() <= TOPE).then(|| std::fs::read(sitio).ok())?
}

/// Los `%20` de las direcciones.
pub fn descifrar(s: &str) -> String {
    let b = s.as_bytes();
    let (mut v, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let cifra = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        v.push(cifra.unwrap_or(b[i]));
        i += if cifra.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// Los dibujos se hacen ya del tamaño con el que se van a ver.
fn abrir(b: &[u8], lado: u32) -> Option<DynamicImage> {
    if let Ok(d) = image::load_from_memory(b) {
        return Some(d);
    }
    let t = usvg::Tree::from_data(b, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let e = lado as f32 / t.size().width().max(t.size().height());
    let mut p = tiny_skia::Pixmap::new(lado, lado)?;
    let centrar = |n: f32| (lado as f32 - n * e) / 2.0;
    let [x, y] = [centrar(t.size().width()), centrar(t.size().height())];
    resvg::render(&t, tiny_skia::Transform::from_scale(e, e).post_translate(x, y), &mut p.as_mut());
    let sueltos = p.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    RgbaImage::from_raw(lado, lado, sueltos.collect()).map(DynamicImage::from)
}

fn hacer(d: DynamicImage, clase: Clase, claro: bool) -> Hecha {
    let lado = clase.lado();
    let color = (clase == Clase::Barra).then(|| viva(&d.thumbnail_exact(64, 64).to_rgb8())).flatten();
    let d = if d.width().max(d.height()) > lado { d.thumbnail(lado, lado) } else { d };
    if clase != Clase::Caratulas {
        let d = d.to_rgba8();
        let nitida = ColorImage::from_rgba_unmultiplied([d.width() as usize, d.height() as usize], &d);
        return Hecha { nitida, borrosa: None, viva: color };
    }
    let pequena = d.thumbnail_exact(64, 64);
    // Más viva y muy borrosa: de ella solo queda el color.
    let fondo = pequena.blur(7.0).to_rgb8();
    Hecha {
        nitida: a_egui(&d.to_rgb8()),
        viva: viva(&pequena.to_rgb8()),
        borrosa: Some(a_egui(&avivar(fondo, if claro { 38.0 } else { -77.0 }))),
    }
}

fn a_egui(d: &RgbImage) -> ColorImage {
    ColorImage::from_rgb([d.width() as usize, d.height() as usize], d)
}

fn avivar(mut d: RgbImage, luz: f32) -> RgbImage {
    for p in d.pixels_mut() {
        let gris = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        p.0 = p.0.map(|c| (gris + (c as f32 - gris) * 1.35 + luz).clamp(0.0, 255.0) as u8);
    }
    d
}

/// Se reparten los colores en 16 grupos de la misma medida y se elige el más vivo que no sea casi negro ni casi blanco.
fn viva(d: &RgbImage) -> Option<[f32; 3]> {
    let mut grupos = vec![d.pixels().map(|p| p.0).collect::<Vec<_>>()];
    for _ in 0..4 {
        grupos = grupos.into_iter().flat_map(partir).collect();
    }
    let nota = |[_, s, l]: [f32; 3]| s * (1.0 - (2.0 * l - 1.0).abs()) * (1.0 - (l - 0.55).abs() * 0.6);
    let colores = grupos.iter().filter(|g| !g.is_empty()).map(|g| {
        let m = |i: usize| (g.iter().map(|p| p[i] as u32).sum::<u32>() / g.len() as u32) as u8;
        hsl(Color32::from_rgb(m(0), m(1), m(2)))
    });
    colores.max_by(|a, b| nota(*a).total_cmp(&nota(*b))).filter(|c| nota(*c) > 0.14)
}

/// Por la mitad, a lo largo del color que más cambia.
fn partir(mut g: Vec<[u8; 3]>) -> [Vec<[u8; 3]>; 2] {
    let cambia = |i: usize| {
        let (a, b) = g.iter().fold((255, 0), |(a, b), p| (p[i].min(a), p[i].max(b)));
        b as i32 - a as i32
    };
    let i = (0..3).max_by_key(|i| cambia(*i)).unwrap_or(0);
    g.sort_unstable_by_key(|p| p[i]);
    let otra = g.split_off(g.len() / 2);
    [g, otra]
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use image::Rgb;

    #[test]
    fn el_color_mas_vivo() {
        let d = RgbImage::from_fn(64, 64, |x, _| if x < 50 { Rgb([20, 20, 22]) } else { Rgb([220, 40, 60]) });
        let [h, s, _] = viva(&d).unwrap();
        assert!(!(0.05..0.9).contains(&h) && s > 0.6);
        assert!(viva(&RgbImage::from_pixel(64, 64, Rgb([90, 90, 90]))).is_none());
    }

    #[test]
    fn abre_los_dibujos() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="#f00"/></svg>"##;
        let d = abrir(svg.as_bytes(), 40).unwrap().to_rgba8();
        assert_eq!((d.dimensions(), d.get_pixel(20, 20).0, d.get_pixel(20, 2).0[3]), ((40, 40), [255, 0, 0, 255], 0));
        assert!(abrir(b"<svg", 40).is_none() && abrir(b"", 40).is_none());
    }

    #[test]
    fn entiende_las_direcciones() {
        assert_eq!(descifrar("/a%20b/%C3%B1.png"), "/a b/ñ.png");
        assert_eq!(descifrar("/100%/%zz%2"), "/100%/%zz%2");
        assert!(leer("/no/existe").is_none() && leer("/dev/zero").is_none());
    }
}

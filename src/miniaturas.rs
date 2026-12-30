//! Las ventanas en pequeño de los globos de la barra, vivas mientras se miran. Cada foto la hace Hyprland en memoria
//! compartida, aunque la ventana esté en un espacio que no se ve; aquí se encoge y se le pasa a egui.

use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::shm::slot::{Buffer, SlotPool};
use std::collections::HashMap;
use wayland_client::protocol::wl_shm::Format;
use wayland_client::{Dispatch, QueueHandle, WEnum};
use wayland_protocols_hyprland::toplevel_export::v1::client::{
    hyprland_toplevel_export_frame_v1::{Event, Flags, HyprlandToplevelExportFrameV1 as Cuadro},
    hyprland_toplevel_export_manager_v1::HyprlandToplevelExportManagerV1 as Gestor,
};

/// Entre una foto y la siguiente de la misma ventana. Si no cambia nada en ella, no llega otra. Cada una es la ventana
/// entera y pasa por la memoria: a los 240 Hz del monitor costaría casi un núcleo por ventana.
const CADA: f64 = 1.0 / 60.0;
const TRAS_FALLAR: f64 = 1.0;
/// El doble de lo que se ve, que se nota en el texto.
const ANCHO: usize = 320;

/// De qué ventana es una foto.
pub struct De(pub u64);

struct Captura {
    cuadro: Cuadro,
    forma: Option<(Format, [i32; 3])>,
    hueco: Option<Buffer>,
    del_reves: bool,
}

pub struct Miniaturas {
    gestor: Option<Gestor>,
    shm: Option<Shm>,
    memoria: Option<SlotPool>,
    en_marcha: HashMap<u64, Captura>,
    /// Cuándo toca la próxima de cada una.
    toca: HashMap<u64, f64>,
    pub hechas: HashMap<u64, TextureHandle>,
}

impl Miniaturas {
    pub fn nuevas(gestor: Option<Gestor>, shm: Option<Shm>) -> Self {
        let (en_marcha, toca, hechas) = Default::default();
        Self { gestor, shm, memoria: None, en_marcha, toca, hechas }
    }

    pub fn shm(&mut self) -> &mut Shm {
        self.shm.as_mut().expect("solo se llama si existe")
    }

    /// Las que se miran ahora. Las demás se olvidan; las de `quedan`, solo dejan de cambiar.
    pub fn mirar<D>(&mut self, cuales: &[u64], quedan: &[u64], qh: &QueueHandle<D>, ahora: f64)
    where
        D: Dispatch<Cuadro, De> + 'static,
    {
        self.en_marcha.retain(|d, c| {
            let sigue = cuales.contains(d);
            if !sigue {
                c.cuadro.destroy();
            }
            sigue
        });
        self.toca.retain(|d, _| cuales.contains(d));
        self.hechas.retain(|d, _| quedan.contains(d));
        if cuales.is_empty() {
            self.memoria = None;
            return;
        }
        let Some(g) = &self.gestor else { return };
        for d in cuales {
            if self.en_marcha.contains_key(d) || self.toca.get(d).is_some_and(|t| *t > ahora) {
                continue;
            }
            // Hyprland las reconoce por la parte baja de su dirección.
            let cuadro = g.capture_toplevel(0, *d as u32, qh, De(*d));
            self.en_marcha.insert(*d, Captura { cuadro, forma: None, hueco: None, del_reves: false });
            self.toca.insert(*d, f64::INFINITY);
        }
    }

    pub fn proximo(&self) -> f64 {
        self.toca.values().copied().fold(f64::INFINITY, f64::min)
    }

    /// Devuelve si hay una foto nueva.
    pub fn llega(&mut self, ctx: &Context, d: u64, e: Event, ahora: f64) -> bool {
        let Some(c) = self.en_marcha.get_mut(&d) else { return false };
        match e {
            Event::Buffer { format: WEnum::Value(f), width, height, stride } => {
                if c.forma.is_none() && canales(f).is_some() {
                    c.forma = Some((f, [width as i32, height as i32, stride as i32]));
                }
            }
            Event::Flags { flags: WEnum::Value(f) } => c.del_reves = f.contains(Flags::YInvert),
            Event::BufferDone => {
                // La primera, ya; las demás, cuando cambie algo.
                let ya = !self.hechas.contains_key(&d);
                if !Self::copiar(c, &mut self.memoria, self.shm.as_ref(), ya) {
                    self.acabar(d, ahora + TRAS_FALLAR);
                }
            }
            Event::Ready { .. } => {
                let foto = (|| {
                    let (f, [ancho, alto, paso]) = c.forma?;
                    let crudo = c.hueco.as_ref()?.canvas(self.memoria.as_mut()?)?;
                    encoger(crudo, [ancho, alto, paso].map(|n| n as usize), canales(f)?, c.del_reves)
                })();
                self.acabar(d, ahora + CADA);
                if let Some(foto) = foto {
                    match self.hechas.get_mut(&d) {
                        Some(t) => t.set(foto, TextureOptions::LINEAR),
                        None => _ = self.hechas.insert(d, ctx.load_texture("ventana", foto, TextureOptions::LINEAR)),
                    }
                    return true;
                }
            }
            Event::Failed => self.acabar(d, ahora + TRAS_FALLAR),
            _ => {}
        }
        false
    }

    fn copiar(c: &mut Captura, memoria: &mut Option<SlotPool>, shm: Option<&Shm>, ya: bool) -> bool {
        let (Some((formato, [ancho, alto, paso])), Some(shm)) = (c.forma, shm) else { return false };
        if memoria.is_none() {
            *memoria = SlotPool::new((paso * alto).max(1) as usize, shm).ok();
        }
        let Some(m) = memoria else { return false };
        let Ok((hueco, _)) = m.create_buffer(ancho, alto, paso, formato) else { return false };
        c.cuadro.copy(hueco.wl_buffer(), ya as i32);
        c.hueco = Some(hueco);
        true
    }

    fn acabar(&mut self, d: u64, otra: f64) {
        if let Some(c) = self.en_marcha.remove(&d) {
            c.cuadro.destroy();
            self.toca.insert(d, otra);
        }
    }
}

/// En qué byte está cada color.
fn canales(f: Format) -> Option<[usize; 3]> {
    match f {
        Format::Argb8888 | Format::Xrgb8888 => Some([2, 1, 0]),
        Format::Abgr8888 | Format::Xbgr8888 => Some([0, 1, 2]),
        _ => None,
    }
}

/// Cada punto es la media de unos cuantos de los que le tocan.
fn encoger(
    crudo: &[u8],
    [ancho, alto, paso]: [usize; 3],
    [r, g, b]: [usize; 3],
    del_reves: bool,
) -> Option<ColorImage> {
    if ancho == 0 || alto == 0 || paso < ancho * 4 || crudo.len() < paso * alto {
        return None;
    }
    let w = ancho.min(ANCHO);
    let h = (alto * w / ancho).clamp(1, 2 * ANCHO);
    const MUESTRAS: usize = 4;
    // Los puntos de los que sale cada uno, a lo largo y a lo alto.
    let de = |n: usize, total: usize| -> Vec<[usize; MUESTRAS]> {
        let en = |i: usize, j: usize| ((i * MUESTRAS + j) * total / (n * MUESTRAS)).min(total - 1);
        (0..n).map(|i| std::array::from_fn(|j| en(i, j))).collect()
    };
    let (xs, ys) = (de(w, ancho), de(h, alto));
    let mut puntos = Vec::with_capacity(w * h);
    for filas in &ys {
        let filas = filas.map(|y| &crudo[if del_reves { alto - 1 - y } else { y } * paso..][..ancho * 4]);
        for x in &xs {
            let mut suma = [0u32; 3];
            for f in filas {
                for x in x {
                    let p = &f[x * 4..x * 4 + 4];
                    suma = [suma[0] + p[r] as u32, suma[1] + p[g] as u32, suma[2] + p[b] as u32];
                }
            }
            let [r, g, b] = suma.map(|n| (n / (MUESTRAS * MUESTRAS) as u32) as u8);
            puntos.push(Color32::from_rgb(r, g, b));
        }
    }
    Some(ColorImage::new([w, h], puntos))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn encoge_y_endereza() {
        // 640 × 4, con dos filas azules y dos rojas, y 8 bytes de relleno al final de cada una.
        let fila = |c: [u8; 4]| [c.repeat(640), vec![9; 8]].concat();
        let crudo = [fila([255, 0, 0, 0]), fila([255, 0, 0, 0]), fila([0, 0, 255, 0]), fila([0, 0, 255, 0])].concat();
        let bgr = canales(Format::Xrgb8888).unwrap();
        let d = encoger(&crudo, [640, 4, 2568], bgr, false).unwrap();
        assert_eq!((d.resolution(), d.pixels()[0], d.pixels()[320]), ([320, 2], Color32::BLUE, Color32::RED));
        let d = encoger(&crudo, [640, 4, 2568], bgr, true).unwrap();
        assert_eq!(d.pixels()[0], Color32::RED);
        assert!(encoger(&crudo[..100], [640, 4, 2568], bgr, false).is_none());
        assert!(canales(Format::Xrgb2101010).is_none());
    }
}

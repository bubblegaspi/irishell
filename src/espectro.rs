//! Lo que suena ahora mismo, en 64 barras de graves a agudos. Lo mide `cava`, que solo está en marcha mientras se mira.
//! Mide 60 veces por segundo; en medio las barras van de una medida a la siguiente, y así se mueven en cada cuadro del
//! monitor, tenga los hercios que tenga.

use crate::gl;
use crate::hypr::carpeta;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, OwnedFd};
use std::process::{Child, Command, Stdio};

pub const BARRAS: usize = 64;

const AJUSTES: &str = "\
[general]
bars = 64
framerate = 60
autosens = 1
lower_cutoff_freq = 40
higher_cutoff_freq = 12000

[output]
method = raw
raw_target = /dev/stdout
data_format = ascii
ascii_max_value = 1000
bar_delimiter = 59
frame_delimiter = 10
channels = mono

[smoothing]
noise_reduction = 66
";

/// Lo que hay entre dos medidas.
const CADA: f64 = 1.0 / 60.0;
/// Menos que esto no se ve.
const NADA: f32 = 0.002;

/// Lo que se espera para volver a intentarlo si se cierra solo.
const PAUSA: f64 = 2.0;

pub struct Espectro {
    hijo: Option<Child>,
    /// Cuál de los que se han abierto es: lo que diga uno viejo ya no vale.
    turno: u64,
    a_medias: Vec<u8>,
    pub niveles: [f32; BARRAS],
    /// De dónde vienen las barras, y cuándo llegó la última medida.
    antes: [f32; BARRAS],
    llego: f64,
    descansa: f64,
}

impl Default for Espectro {
    fn default() -> Self {
        Self {
            hijo: None,
            turno: 0,
            a_medias: Vec::new(),
            niveles: [0.0; BARRAS],
            antes: [0.0; BARRAS],
            llego: 0.0,
            descansa: 0.0,
        }
    }
}

impl Espectro {
    /// Lo pone en marcha o lo para. Si acaba de arrancar, por dónde va a hablar.
    pub fn oir(&mut self, si: bool, ahora: f64) -> Option<(u64, File)> {
        if !si {
            self.parar();
            return None;
        }
        if self.hijo.is_some() || ahora < self.descansa {
            return None;
        }
        self.descansa = ahora + PAUSA;
        let sitio = carpeta().join("irishell-cava.conf");
        std::fs::write(&sitio, AJUSTES).ok()?;
        let mut o = Command::new("cava");
        o.arg("-p").arg(sitio).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut hijo = gl::sin_heredar(&mut o).spawn().ok()?;
        let salida = File::from(OwnedFd::from(hijo.stdout.take()?));
        // SAFETY: el descriptor es del hijo recién abierto; solo se le quita la espera.
        unsafe { libc::fcntl(salida.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) };
        self.hijo = Some(hijo);
        self.turno += 1;
        self.a_medias.clear();
        (self.niveles, self.antes) = ([0.0; BARRAS], [0.0; BARRAS]);
        Some((self.turno, salida))
    }

    pub fn parar(&mut self) {
        if let Some(mut h) = self.hijo.take() {
            _ = h.kill();
            _ = h.wait();
        }
    }

    /// Lo que ha dicho. `false`: ha terminado.
    pub fn leer(&mut self, turno: u64, mut salida: &File, ahora: f64) -> bool {
        let mut b = [0u8; 4096];
        loop {
            match salida.read(&mut b) {
                Ok(0) => break,
                Ok(n) if turno == self.turno => self.a_medias.extend_from_slice(&b[..n]),
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    self.entender(ahora);
                    return true;
                }
                Err(_) => break,
            }
        }
        if turno == self.turno {
            self.parar();
        }
        false
    }

    /// Solo importa la última línea entera.
    fn entender(&mut self, ahora: f64) {
        let Some(fin) = self.a_medias.iter().rposition(|c| *c == b'\n') else { return };
        let ultima = self.a_medias[..fin].rsplit(|c| *c == b'\n').next().unwrap_or_default();
        let v: Vec<f32> = ultima
            .split(|c| *c == b';')
            .filter_map(|n| std::str::from_utf8(n).ok()?.trim().parse().ok())
            .map(|n: f32| (1.05 * (n / 1000.0).powf(0.75)).min(1.0)) // lo flojo también se ve
            .collect();
        if v.len() >= BARRAS {
            self.antes = std::array::from_fn(|i| self.barra(i, ahora));
            self.niveles.copy_from_slice(&v[..BARRAS]);
            self.llego = ahora;
        }
        self.a_medias.drain(..=fin);
    }

    /// El nivel de la barra `i` de `n`: la más alta de las que le tocan.
    pub fn en(&self, i: usize, n: usize, ahora: f64) -> f32 {
        let a = i * BARRAS / n;
        let b = ((i + 1) * BARRAS / n).max(a + 1);
        (a..b).map(|i| self.barra(i, ahora)).fold(0.0, f32::max)
    }

    fn barra(&self, i: usize, ahora: f64) -> f32 {
        let t = ((ahora - self.llego) / CADA).clamp(0.0, 1.0) as f32;
        self.antes[i] + (self.niveles[i] - self.antes[i]) * t
    }

    /// Las barras aún van de camino.
    pub fn sigue(&self, ahora: f64) -> bool {
        ahora < self.llego + CADA && self.antes.iter().zip(&self.niveles).any(|(a, b)| (a - b).abs() > NADA)
    }
}

impl Drop for Espectro {
    fn drop(&mut self) {
        self.parar();
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn entiende_a_cava() {
        let linea = |n: u32| format!("{}\n", vec![n.to_string(); BARRAS].join(";"));
        let mut e = Espectro::default();
        e.a_medias = format!("{}{}5;", linea(0), linea(1000)).into_bytes();
        e.entender(1.0);
        assert!(e.en(0, 47, 1.0) == 0.0 && e.sigue(1.0));
        assert!((e.en(0, 47, 1.0 + CADA / 2.0) - 0.5).abs() < 1e-3);
        assert!(!e.sigue(1.1));
        assert_eq!((e.en(0, 47, 1.1), e.en(46, 47, 1.1), e.a_medias.as_slice()), (1.0, 1.0, &b"5;"[..]));
        e.a_medias = b"1;2\n".to_vec(); // una línea rota no cambia nada
        e.entender(2.0);
        assert_eq!(e.niveles[0], 1.0);
    }
}

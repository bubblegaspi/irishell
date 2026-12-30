//! La hora de la barra y cómo se escribe. El modo elegido se recuerda en `~/.cache/osd-clock-mode`.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// La fecha y la hora de cada modo. `d` es la fecha con letras, y el `y` detrás, con el año.
const MODOS: [(&str, &str); 8] = [
    ("letras", "HMS"),
    ("dmy", ""),
    ("", "HMS"),
    ("dmy", "HMS"),
    ("dm", "HMS"),
    ("letras", ""),
    ("letras y", ""),
    ("", "HM"),
];

const MESES: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];

#[derive(Default)]
pub struct Reloj {
    modo: usize,
}

fn archivo() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache/osd-clock-mode"))
}

/// Lo que falta para el próximo segundo, o para el próximo minuto.
pub fn falta(cada: f64) -> f64 {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    cada - t % cada + 0.002
}

/// Los milisegundos desde 1970: así van las fechas en los archivos.
pub fn ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

/// Esa fecha, en la hora de aquí.
pub fn local(ms: f64) -> libc::tm {
    // SAFETY: `tm` son solo números, y las dos direcciones son de aquí.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let t = (ms / 1000.0) as libc::time_t;
        libc::localtime_r(&t, &mut tm);
        tm
    }
}

fn ahora() -> libc::tm {
    local(ms())
}

/// Cuándo empezó el día de hoy.
pub fn hoy() -> f64 {
    let (m, t) = (ms(), ahora());
    let dentro = (t.tm_hour * 3600 + t.tm_min * 60 + t.tm_sec) as f64 * 1000.0;
    m - dentro - m % 1000.0
}

impl Reloj {
    pub fn nuevo() -> Self {
        let modo = archivo().and_then(|a| std::fs::read_to_string(a).ok()?.trim().parse().ok());
        Self { modo: modo.filter(|m| *m < MODOS.len()).unwrap_or(0) }
    }

    pub fn otro(&mut self, n: i64) {
        self.modo = (self.modo as i64 + n).rem_euclid(MODOS.len() as i64) as usize;
        if let Some(a) = archivo() {
            _ = std::fs::write(a, self.modo.to_string());
        }
    }

    pub fn con_segundos(&self) -> bool {
        MODOS[self.modo].1 == "HMS"
    }

    /// La fecha y la hora; puede faltar una de las dos.
    pub fn textos(&self) -> [String; 2] {
        self.escribir(&ahora())
    }

    fn escribir(&self, t: &libc::tm) -> [String; 2] {
        let (fecha, hora) = MODOS[self.modo];
        let (d, m, a) = (t.tm_mday, t.tm_mon + 1, t.tm_year + 1900);
        let mes = MESES[t.tm_mon.clamp(0, 11) as usize];
        let fecha = match fecha {
            "letras" => format!("{d:02} de {mes}"),
            "letras y" => format!("{d:02} de {mes} {a}"),
            "dmy" => format!("{d:02}/{m:02}/{a}"),
            "dm" => format!("{d:02}/{m:02}"),
            _ => String::new(),
        };
        let hora = match hora {
            "HMS" => format!("{:02}:{:02}:{:02}", t.tm_hour, t.tm_min, t.tm_sec),
            "HM" => format!("{:02}:{:02}", t.tm_hour, t.tm_min),
            _ => String::new(),
        };
        [fecha, hora]
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn escribe_la_hora() {
        let mut t = ahora();
        (t.tm_mday, t.tm_mon, t.tm_year, t.tm_hour, t.tm_min, t.tm_sec) = (5, 11, 126, 1, 2, 3);
        let de = |modo| Reloj { modo }.escribir(&t);
        assert_eq!(de(0), ["05 de diciembre", "01:02:03"]);
        assert_eq!(de(3), ["05/12/2026", "01:02:03"]);
        assert_eq!(de(6), ["05 de diciembre 2026", ""]);
        assert_eq!(de(7), ["", "01:02"]);
        assert!((0.0..=1.01).contains(&falta(1.0)));
    }
}

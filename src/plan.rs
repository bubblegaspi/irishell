//! Los límites del plan de Claude: cuánto se ha gastado, cuánto tiempo ha pasado y a dónde se va a este ritmo.

use crate::reloj::local;
use serde_json::Value;
use std::path::PathBuf;

const HORA: f64 = 3600.0;
const DIA: f64 = 24.0 * HORA;
pub const SEMANA: f64 = 7.0 * DIA;
pub const CINCO: f64 = 5.0 * HORA;
const DIAS: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
const LETRAS: [&str; 7] = ["D", "L", "M", "X", "J", "V", "S"];

/// Uno de los dos límites. Los tiempos van en segundos.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Limite {
    /// De 0 a 100.
    pub usado: f64,
    pub acaba: f64,
    pub dura: f64,
}

/// Cuándo empezó el día de esa fecha, en la hora de aquí.
fn medianoche(s: f64) -> f64 {
    let t = local(s * 1000.0);
    s.floor() - (t.tm_hour * 3600 + t.tm_min * 60 + t.tm_sec) as f64
}

fn a_las(s: f64) -> String {
    let t = local(s * 1000.0);
    format!("a las {:02}:{:02}", t.tm_hour, t.tm_min)
}

fn dia(s: f64) -> usize {
    local(s * 1000.0).tm_wday.rem_euclid(7) as usize
}

impl Limite {
    /// `None` si no se sabe o si ya se ha renovado.
    pub fn leer(v: &Value, dura: f64, ahora: f64) -> Option<Self> {
        let l = Self { usado: v["used"].as_f64()?, acaba: v["reset"].as_f64()?, dura };
        (l.acaba > ahora).then_some(l)
    }

    /// Qué parte de su tiempo ha pasado, de 0 a 1.
    pub fn pasado(&self, ahora: f64) -> f64 {
        (1.0 - (self.acaba - ahora) / self.dura).clamp(0.0, 1.0)
    }

    /// «a las 00:30», «mañana a las 09:00», «el jueves a las 13:00».
    pub fn cuando(&self, ahora: f64) -> String {
        let n = ((medianoche(self.acaba) - medianoche(ahora)) / DIA).round();
        let que_dia = match n {
            n if n <= 0.0 => String::new(),
            1.0 => "mañana ".into(),
            _ => format!("el {} ", DIAS[dia(self.acaba)]),
        };
        que_dia + &a_las(self.acaba)
    }

    pub fn falta(&self, ahora: f64) -> String {
        let m = ((self.acaba - ahora) / 60.0).ceil().max(1.0) as u64;
        let (h, d) = (m / 60, m / 60 / 24);
        let con = |n: u64, s: &str| if n > 0 { format!(" {n} {s}") } else { String::new() };
        match () {
            _ if d > 0 => format!("{d} d{}", con(h % 24, "h")),
            _ if h > 0 => format!("{h} h{}", con(m % 60, "min")),
            _ => format!("{m} min"),
        }
    }

    /// A dónde llega si sigue igual. Al principio es pronto para saberlo.
    pub fn pronostico(&self, ahora: f64) -> Option<String> {
        let pasado = self.pasado(ahora);
        if pasado < 0.1 || self.usado <= 0.0 || self.usado >= 100.0 {
            return None;
        }
        let fin = self.usado / pasado;
        if fin <= 100.0 {
            return Some(format!("A este ritmo acabas la semana con el {fin:.0} %"));
        }
        let empezo = self.acaba - self.dura;
        let d = empezo + (ahora - empezo) * 100.0 / self.usado;
        Some(format!("A este ritmo se acaba el {} {}", DIAS[dia(d)], a_las(d)))
    }

    /// Cómo ha ido subiendo: `[parte del tiempo, parte gastada]`. A escalones, que es como se sabe.
    pub fn curva(&self, historia: &[[f64; 2]], ahora: f64) -> Vec<[f32; 2]> {
        let empezo = self.acaba - self.dura;
        let mut v = Vec::new();
        let mut y = -1.0;
        let mut poner = |x: f64, y: f64| v.push([x as f32, (y / 100.0) as f32]);
        for [cuando, usado] in historia {
            if *cuando < empezo || *cuando > ahora || usado.is_nan() || *usado < 0.0 || *usado == y {
                continue;
            }
            let x = (cuando - empezo) / self.dura;
            if y >= 0.0 {
                poner(x, y);
            }
            poner(x, *usado);
            y = *usado;
        }
        let x = self.pasado(ahora);
        if y >= 0.0 {
            poner(x, y);
        }
        poner(x, self.usado);
        v
    }

    /// Los días que coge: dónde empieza y acaba cada uno, de 0 a 1, y su letra. Los que apenas asoman no van.
    pub fn dias(&self) -> Vec<([f32; 2], &'static str)> {
        let empezo = self.acaba - self.dura;
        let parte = |s: f64| ((s - empezo) / self.dura).clamp(0.0, 1.0) as f32;
        let mut v = Vec::new();
        let mut a = medianoche(empezo);
        while a < self.acaba {
            let b = medianoche(a + 30.0 * HORA); // un día puede tener 23 o 25 horas
            let r = [parte(a), parte(b)];
            if r[1] - r[0] > 0.06 {
                v.push((r, LETRAS[dia(a)]));
            }
            a = b;
        }
        v
    }
}

/// Lo que se fue apuntando del límite de la semana: cuándo y cuánto. Lo escribe `claude-usage`, el de Quickshell.
pub fn historia() -> Vec<[f64; 2]> {
    let casa = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let s = std::fs::read_to_string(casa.join(".local/share/quickshell-claude-usage.log")).unwrap_or_default();
    entender(&s)
}

/// Cada línea: cuándo, el de 5 horas y cuándo acaba, el de la semana y cuándo acaba.
fn entender(s: &str) -> Vec<[f64; 2]> {
    let linea = |l: &str| {
        let v: Vec<f64> = l.split(' ').map(|n| n.parse().unwrap_or(f64::NAN)).collect();
        (v.len() == 5 && v[0] > 0.0).then(|| [v[0], v[3]])
    };
    s.lines().filter_map(linea).collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    const AHORA: f64 = 1_798_524_000.0;

    fn semana(usado: f64, parte: f64) -> Limite {
        Limite { usado, acaba: AHORA + SEMANA * (1.0 - parte), dura: SEMANA }
    }

    #[test]
    fn lee_los_limites() {
        let de = |v: Value| Limite::leer(&v, CINCO, AHORA);
        let l = de(json!({"used": 48.0, "reset": AHORA + 2.5 * HORA})).unwrap();
        assert!((l.pasado(AHORA) - 0.5).abs() < 1e-9 && l.falta(AHORA) == "2 h 30 min");
        assert!(de(json!({"used": 48.0, "reset": AHORA - 1.0})).is_none() && de(Value::Null).is_none());
    }

    #[test]
    fn dice_lo_que_falta() {
        let en = |s: f64| Limite { usado: 1.0, acaba: AHORA + s, dura: SEMANA }.falta(AHORA);
        assert_eq!([en(5.0), en(3600.0), en(2.0 * DIA), en(DIA + HORA)], ["1 min", "1 h", "2 d", "1 d 1 h"]);
    }

    #[test]
    fn dice_cuando_se_renueva() {
        let hoy = medianoche(AHORA);
        let en = |s: f64| Limite { usado: 1.0, acaba: hoy + s, dura: SEMANA }.cuando(hoy + HORA);
        assert_eq!([en(2.0 * HORA), en(DIA + 9.5 * HORA)], ["a las 02:00", "mañana a las 09:30"]);
        assert!(en(3.0 * DIA + HORA).starts_with("el ") && en(3.0 * DIA + HORA).ends_with(" a las 01:00"));
    }

    #[test]
    fn dice_a_donde_se_va() {
        assert_eq!(semana(30.0, 0.5).pronostico(AHORA).unwrap(), "A este ritmo acabas la semana con el 60 %");
        assert!(semana(80.0, 0.5).pronostico(AHORA).unwrap().starts_with("A este ritmo se acaba el "));
        assert!(semana(5.0, 0.05).pronostico(AHORA).is_none() && semana(100.0, 0.5).pronostico(AHORA).is_none());
    }

    #[test]
    fn la_curva_va_a_escalones() {
        let h = entender(&format!(
            "{} 1 9 10 9\n{} nan nan nan nan\nrota\n{} 1 9 20 9\n",
            AHORA - 200.0,
            AHORA - 150.0,
            AHORA - 100.0
        ));
        assert_eq!(h.len(), 3);
        let v = semana(20.0, 0.5).curva(&h, AHORA);
        assert_eq!(v.iter().map(|p| p[1]).collect::<Vec<_>>(), [0.1, 0.1, 0.2, 0.2, 0.2]);
        assert!(v.windows(2).all(|p| p[0][0] <= p[1][0]) && v[4][0] == 0.5);
        assert_eq!(semana(20.0, 0.5).curva(&[], AHORA), [[0.5, 0.2]]);
    }

    #[test]
    fn reparte_los_dias() {
        let v = semana(1.0, 0.3).dias();
        assert!((7..=8).contains(&v.len()) && v.windows(2).all(|p| p[0].0[1] == p[1].0[0]));
    }
}

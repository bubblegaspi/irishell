//! Valores que van solos hacia donde se les dice. Cada uno se reconoce por su nombre y vive mientras se use.

use egui::Color32;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, PartialEq)]
pub enum Curva {
    Salir,
    /// Al revés: empieza despacio.
    Entrar,
    /// Se pasa un poco y vuelve.
    Rebote,
    /// Lenta en los dos extremos.
    Suave,
    /// Como `Suave`, pero más repartida: para los fundidos.
    Pareja,
    /// Como `Rebote`, diciendo cuánto se pasa.
    Pasarse(f32),
    /// Sale deprisa y llega muy despacio.
    Llegar,
    /// Casi todo al principio.
    Pronto,
}

impl Curva {
    pub fn en(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Salir => 1.0 - (1.0 - t).powi(3),
            Self::Entrar => t.powi(3),
            Self::Rebote => Self::Pasarse(1.70158).en(t),
            Self::Pasarse(s) => 1.0 + (s + 1.0) * (t - 1.0).powi(3) + s * (t - 1.0).powi(2),
            Self::Llegar => bezier(t),
            Self::Pronto if t < 1.0 => 1.0 - (-10.0 * t).exp2(),
            Self::Pronto => 1.0,
            Self::Pareja => t * t * (3.0 - 2.0 * t),
            Self::Suave => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
        }
    }
}

/// La curva de Bézier (0.2, 0) (0, 1): se busca a mano el punto que cae en `x`.
fn bezier(x: f32) -> f32 {
    let (mut a, mut b) = (0.0f32, 1.0f32);
    for _ in 0..16 {
        let u = (a + b) / 2.0;
        let en_x = 3.0 * (1.0 - u).powi(2) * u * 0.2 + u.powi(3);
        if en_x < x { a = u } else { b = u }
    }
    let u = (a + b) / 2.0;
    3.0 * (1.0 - u) * u * u + u.powi(3)
}

/// Un valor que va de un sitio a otro.
#[derive(Clone, Copy)]
pub struct Paso {
    de: f32,
    a: f32,
    desde: f64,
    dura: f32,
    curva: Curva,
}

impl Paso {
    pub fn fijo(a: f32) -> Self {
        Self { de: a, a, desde: 0.0, dura: 0.0, curva: Curva::Salir }
    }

    /// Hacia `a`, desde donde esté. Si ya iba hacia allí, sigue como iba.
    pub fn ir(&mut self, a: f32, ahora: f64, dura: f32, curva: Curva) {
        if self.a != a {
            *self = Self { de: self.en(ahora), a, desde: ahora, dura, curva };
        }
    }

    pub fn sigue(&self, ahora: f64) -> bool {
        ahora < self.desde + self.dura as f64
    }

    pub fn fin(&self) -> f64 {
        self.desde + self.dura as f64
    }

    pub fn en(&self, ahora: f64) -> f32 {
        if !self.sigue(ahora) {
            return self.a;
        }
        self.de + (self.a - self.de) * self.curva.en(((ahora - self.desde) as f32) / self.dura)
    }
}

struct Uno {
    paso: Paso,
    cuadro: u64,
}

pub type Nombre = u64;

pub fn nombre(de: impl Hash) -> Nombre {
    let mut h = DefaultHasher::new();
    de.hash(&mut h);
    h.finish()
}

#[derive(Default)]
pub struct Animar {
    todos: HashMap<Nombre, Uno>,
    pub ahora: f64,
    cuadro: u64,
    /// Algo sigue moviéndose: hace falta otro cuadro.
    pub sigue: bool,
}

impl Animar {
    pub fn empezar(&mut self, ahora: f64) {
        self.ahora = ahora;
        self.cuadro += 1;
        self.sigue = false;
        if self.cuadro.is_multiple_of(600) {
            let viejo = self.cuadro - 300;
            self.todos.retain(|_, u| u.cuadro > viejo);
        }
    }

    /// El valor de ahora. La primera vez ya está en `a`.
    pub fn hacia(&mut self, quien: impl Hash, a: f32, dura: f32, curva: Curva) -> f32 {
        let (ahora, cuadro) = (self.ahora, self.cuadro);
        let u = self.todos.entry(nombre(quien)).or_insert(Uno { paso: Paso::fijo(a), cuadro });
        u.cuadro = cuadro;
        u.paso.ir(a, ahora, dura, curva);
        self.sigue |= u.paso.sigue(ahora);
        u.paso.en(ahora)
    }

    /// Un color que va poco a poco hacia otro.
    pub fn color(&mut self, quien: &str, c: Color32, dura: f32) -> Color32 {
        let v = [0, 1, 2, 3].map(|i| self.hacia((quien, "color", i), c[i] as f32, dura, Curva::Salir));
        let [r, g, b, a] = v.map(|n| n.round() as u8);
        Color32::from_rgba_premultiplied(r.min(a), g.min(a), b.min(a), a)
    }

    pub fn si(&mut self, quien: impl Hash, encendido: bool, dura: f32) -> f32 {
        self.hacia(quien, encendido as u8 as f32, dura, Curva::Salir)
    }
}

/// Lo que duran los cambios de color y los fundidos, en segundos.
pub const MEDIO: f32 = 0.18;

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn va_y_se_para() {
        let mut a = Animar::default();
        a.empezar(1.0);
        assert_eq!(a.hacia("x", 5.0, 1.0, Curva::Salir), 5.0);
        a.hacia("x", 10.0, 1.0, Curva::Salir);
        a.empezar(1.5);
        let medio = a.hacia("x", 10.0, 1.0, Curva::Salir);
        assert!(medio > 5.0 && medio < 10.0 && a.sigue);
        // Cambiar de idea a medias no salta.
        assert_eq!(a.hacia("x", 0.0, 1.0, Curva::Salir), medio);
        a.empezar(3.0);
        assert_eq!(a.hacia("x", 0.0, 1.0, Curva::Salir), 0.0);
        assert!(!a.sigue);
    }

    #[test]
    fn las_curvas_empiezan_y_acaban_en_su_sitio() {
        use Curva::*;
        for c in [Salir, Entrar, Rebote, Suave, Pareja, Pasarse(0.9), Llegar, Pronto] {
            assert!(c.en(0.0).abs() < 1e-3 && (c.en(1.0) - 1.0).abs() < 1e-3);
        }
    }
}

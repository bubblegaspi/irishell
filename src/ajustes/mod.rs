//! La ventana de ajustes: en el centro, con las secciones encima de una miniatura del monitor en la que se pulsa o se
//! arrastra lo que se quiere cambiar, y a la derecha lo de esa parte. Todo se guarda y se ve al momento.

mod datos;
mod pintar;

use crate::animar::{Animar, Curva};
use crate::campo::Campo;
use serde_json::{Value, json};

pub use datos::{cambiar, muestra};
pub use pintar::Con;

/// Como el portapapeles: al irse, algo más deprisa que al venir.
const FUNDIDO: f64 = 0.2;
const SALIDA: f64 = 0.15;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
enum Seccion {
    #[default]
    Barra,
    Avisos,
    Notificaciones,
    Atajos,
    Temas,
}

/// Cada una con su icono y cómo se llama en la orden y en `status`.
const SECCIONES: [(Seccion, &str, char, &str); 5] = [
    (Seccion::Barra, "Barra", '\u{f056e}', "bar"),
    (Seccion::Avisos, "Avisos", '\u{f02fc}', "osd"),
    (Seccion::Notificaciones, "Notificaciones", '\u{f009a}', "notifications"),
    (Seccion::Atajos, "Atajos", '\u{f003b}', "dock"),
    (Seccion::Temas, "Temas", '\u{f03d8}', "themes"),
];

/// Lo que la ventana pide que haga la shell.
#[derive(Clone, Debug)]
pub enum Haz {
    /// En `osd-settings.json`, en esa ruta; sin valor, se quita.
    Poner(Vec<String>, Option<Value>),
    /// Enseñar un aviso de muestra de esa fuente.
    Probar(String),
    Tema(i32),
    /// Dejar de tener algo silenciado, por su clave.
    Sonar(String),
    NoMolestar,
    /// El horario de no molestar: si está puesto y de qué minuto a qué minuto.
    Horario(bool, i64, i64),
    Quickshell,
}

#[derive(Default)]
pub struct Ajustes {
    /// El monitor en el que ha salido. Sin él, no se ve.
    pub monitor: Option<String>,
    seccion: Seccion,
    /// El monitor cuya barra se cambia; `None`, la de los que no tienen una propia.
    barra_de: Option<String>,
    /// El elemento de la barra elegido.
    chip: Option<String>,
    fuente: Option<String>,
    busca: Campo,
    /// El de las apps que se pueden añadir y los de los programas de temas.
    apps: Campo,
    motor: Campo,
    galeria: Campo,
    /// En cuál se escribe: 0, el de buscar.
    foco: u8,
    haz: Vec<Haz>,
    desde: Option<f64>,
    saliendo: bool,
    hasta: Option<f64>,
    visto: f32,
    /// Cuándo se cambió de sección, para que lo nuevo entre con un fundido.
    cambio: f64,
    rueda: f32,
    /// Lo que ha girado la rueda en este cuadro.
    girada: f32,
    an: Animar,
    /// Los iconos que hay que leer.
    pub iconos: Vec<String>,
}

impl Ajustes {
    pub fn abierto(&self) -> bool {
        self.monitor.is_some() && !self.saliendo
    }

    pub fn abrir(&mut self, monitor: String, ahora: f64) {
        *self = Self {
            monitor: Some(monitor.clone()),
            barra_de: Some(monitor),
            busca: Campo::nuevo(ahora),
            cambio: -1.0,
            ..Self::default()
        };
    }

    /// Por su nombre en la orden; `false` si no hay ninguna que se llame así.
    pub fn ir(&mut self, nombre: &str) -> bool {
        let s = SECCIONES.iter().find(|s| s.3 == nombre);
        if let Some(s) = s {
            self.seccion = s.0;
        }
        s.is_some()
    }

    pub fn cerrar(&mut self) {
        self.saliendo = self.monitor.is_some();
    }

    pub fn soltar(&mut self) {
        (self.monitor, self.saliendo) = (None, false);
    }

    /// Cuánto se ve, de 0 a 1.
    pub fn fundido(&mut self, ahora: f64) -> f32 {
        if self.saliendo {
            let va = ((ahora - *self.hasta.get_or_insert(ahora)) / SALIDA) as f32;
            if va >= 1.0 {
                self.soltar();
                return 0.0;
            }
            return self.visto * (1.0 - va * va);
        }
        let desde = *self.desde.get_or_insert(ahora);
        self.visto = Curva::Salir.en(((ahora - desde) / FUNDIDO) as f32);
        self.visto
    }

    pub fn haz(&mut self) -> Vec<Haz> {
        std::mem::take(&mut self.haz)
    }

    pub fn pegar(&mut self, s: &str) {
        self.campo().poner(s);
    }

    fn campo(&mut self) -> &mut Campo {
        match self.foco {
            1 => &mut self.apps,
            2 => &mut self.motor,
            3 => &mut self.galeria,
            _ => &mut self.busca,
        }
    }

    pub fn estado(&self) -> Value {
        let seccion = SECCIONES.iter().find(|s| s.0 == self.seccion).map_or("", |s| s.3);
        json!({"open": self.abierto(), "monitor": self.monitor, "section": seccion, "editing": self.barra_de,
            "selected": self.chip, "source": self.fuente, "search": self.busca.texto})
    }
}

//! Lo que se abre y cuándo, para poner delante lo que más se usa; y qué se eligió al escribir cada cosa, para que la
//! próxima vez salga lo primero. En `~/.cache/irishell-lanzador.json`.

use crate::campana::escribir;
use serde_json::{Map, Value, json};
use std::path::PathBuf;

const HORA: f64 = 3_600_000.0;
/// Las búsquedas que se recuerdan.
const RECUERDOS: usize = 300;

#[derive(Default)]
pub struct Uso {
    /// Por app: cuántas veces y la última.
    apps: Map<String, Value>,
    /// Lo que se escribió y lo que se eligió, lo último al final.
    elegido: Map<String, Value>,
    archivo: Option<PathBuf>,
}

impl Uso {
    /// La primera vez, con lo que ya sabía el lanzador de Quickshell.
    pub fn leer() -> Self {
        let cache = crate::saber::cache();
        let archivo = cache.join("irishell-lanzador.json");
        let abrir = |p: &PathBuf| {
            std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or_default()
        };
        let mio = abrir(&archivo);
        let apps = match &mio["apps"] {
            Value::Object(m) => m.clone(),
            _ => abrir(&cache.join("osd-launcher-history.json")).as_object().cloned().unwrap_or_default(),
        };
        let elegido = mio["chosen"].as_object().cloned().unwrap_or_default();
        Self { apps, elegido, archivo: Some(archivo) }
    }

    fn guardar(&self) {
        if let Some(a) = &self.archivo {
            escribir(a, &format!("{}\n", json!({"apps": self.apps, "chosen": self.elegido})));
        }
    }

    pub fn abierta(&mut self, id: &str, ya: f64) {
        let n = self.apps.get(id).and_then(|e| e["n"].as_u64()).unwrap_or(0);
        self.apps.insert(id.to_owned(), json!({"n": (n + 1).min(500), "t": ya as i64}));
        self.guardar();
    }

    pub fn elegida(&mut self, consulta: &str, id: &str) {
        if consulta.is_empty() {
            return;
        }
        self.elegido.shift_remove(consulta);
        self.elegido.insert(consulta.to_owned(), id.into());
        while self.elegido.len() > RECUERDOS {
            let Some(k) = self.elegido.keys().next().cloned() else { break };
            self.elegido.shift_remove(&k);
        }
        self.guardar();
    }

    /// Las veces que se ha abierto, contando más las recientes.
    fn frecuencia(&self, id: &str, ya: f64) -> f64 {
        let Some(e) = self.apps.get(id) else { return 0.0 };
        let horas = (ya - e["t"].as_f64().unwrap_or(0.0)) / HORA;
        let peso = match () {
            _ if horas < 4.0 => 100.0,
            _ if horas < 24.0 => 80.0,
            _ if horas < 72.0 => 60.0,
            _ if horas < 168.0 => 40.0,
            _ if horas < 720.0 => 20.0,
            _ => 8.0,
        };
        e["n"].as_f64().unwrap_or(0.0) * peso
    }

    /// Lo que suma a su nota: levanta lo que se usa sin pasar por delante de algo que casa mucho mejor.
    pub fn premio(&self, id: &str, consulta: &str, ya: f64) -> i32 {
        let uso = (20.0 * (1.0 + self.frecuencia(id, ya) / 10.0).log2()).min(150.0) as i32;
        if consulta.is_empty() {
            return uso;
        }
        let era = |k: &str| self.elegido.get(k).and_then(Value::as_str) == Some(id);
        let sabido = if era(consulta) {
            600
        } else if self.elegido.keys().any(|k| k.starts_with(consulta) && era(k)) {
            250
        } else {
            0
        };
        uso + sabido
    }

    /// Para la pantalla de sin escribir nada: primero lo que más.
    pub fn orden(&self, id: &str, ya: f64) -> f64 {
        self.frecuencia(id, ya)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_reciente_cuenta_mas() {
        let mut u = Uso::default();
        let ya = 1e12;
        for _ in 0..10 {
            u.abierta("vieja", ya - 800.0 * HORA);
        }
        u.abierta("nueva", ya);
        assert!(u.orden("nueva", ya) > u.orden("vieja", ya));
        assert!(u.premio("nueva", "", ya) > 0 && u.premio("nunca", "", ya) == 0);
    }

    #[test]
    fn recuerda_lo_que_se_eligio() {
        let mut u = Uso::default();
        u.elegida("st", "steam");
        u.elegida("stu", "obs");
        assert!(u.premio("steam", "st", 0.0) > u.premio("obs", "st", 0.0));
        assert!(u.premio("steam", "s", 0.0) > 0);
        assert_eq!(u.premio("steam", "stx", 0.0), 0);
        for i in 0..RECUERDOS + 5 {
            u.elegida(&format!("c{i}"), "x");
        }
        assert_eq!(u.elegido.len(), RECUERDOS);
        assert!(!u.elegido.contains_key("st"));
    }
}

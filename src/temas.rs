//! Pasar al tema siguiente o al anterior sin abrir la galería. El aviso sale al momento, con los colores del tema al que se
//! va; ponerlo lo hace el programa que diga `commands.themes` en los ajustes, que con `gallery` cuenta los que hay
//! (`{"current": "id", "themes": [{"id", "name", "palette"}]}`) y con `cycle next` o `cycle prev` pone el de al lado.

use crate::gl;
use crate::saber::{Noticia, casa};
use calloop::channel::Sender;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Mientras tanto se sigue desde el último al que se ha ido, aunque aún no esté puesto, y no se dice «Tema aplicado».
const SEGUIDO: f64 = 4.5;
/// El que se pone con un fondo suelto: no es de la lista.
const SUELTO: &str = "quick";

#[derive(Default)]
pub struct Temas {
    motor: PathBuf,
    galeria: Value,
    /// El último al que se ha ido.
    en: String,
    hasta: f64,
    /// Los pasos dados mientras se pregunta cuáles hay.
    pendientes: Vec<i32>,
}

/// El programa de `commands.<cual>` en los ajustes, si lo hay. `~/` es la casa.
pub fn orden(ajustes: &Value, cual: &str) -> Option<PathBuf> {
    let s = ajustes["commands"][cual].as_str().filter(|s| !s.is_empty())?;
    Some(s.strip_prefix("~/").map_or_else(|| s.into(), |resto| casa().join(resto)))
}

fn preguntar(motor: PathBuf, manda: Sender<Noticia>) {
    std::thread::spawn(move || {
        let mut o = Command::new(motor);
        let r = gl::sin_heredar(&mut o).arg("gallery").stdin(Stdio::null()).stderr(Stdio::null()).output();
        let v = r.ok().and_then(|r| serde_json::from_slice(&r.stdout).ok());
        _ = manda.send(Noticia::Temas(v.unwrap_or_default()));
    });
}

impl Temas {
    /// La orden que lo pone de verdad.
    pub fn poner(&self, paso: i32) -> Option<Command> {
        if self.motor.as_os_str().is_empty() {
            return None;
        }
        let mut o = Command::new(&self.motor);
        o.args(["cycle", if paso > 0 { "next" } else { "prev" }]);
        Some(o)
    }

    /// Se está pasando de uno a otro.
    pub fn pasando(&self, ahora: f64) -> bool {
        ahora < self.hasta
    }

    /// Los avisos de los pasos que ya se pueden dar: si hace rato del último, antes hay que preguntar cuáles hay.
    pub fn pasar(&mut self, paso: i32, motor: PathBuf, manda: &Sender<Noticia>, ahora: f64) -> Option<Value> {
        self.motor = motor;
        if self.pasando(ahora) && self.pendientes.is_empty() {
            return self.dar(paso, ahora);
        }
        self.pendientes.push(paso);
        if self.pendientes.len() == 1 {
            preguntar(self.motor.clone(), manda.clone());
        }
        None
    }

    /// Ya se sabe cuáles hay: los pasos que esperaban, con su aviso.
    pub fn llegan(&mut self, galeria: Value, ahora: f64) -> Vec<(i32, Value)> {
        self.en = galeria["current"].as_str().unwrap_or("").to_owned();
        self.galeria = galeria;
        let pasos = std::mem::take(&mut self.pendientes);
        pasos.into_iter().filter_map(|p| Some((p, self.dar(p, ahora)?))).collect()
    }

    fn dar(&mut self, paso: i32, ahora: f64) -> Option<Value> {
        let todos = self.galeria["themes"].as_array()?;
        let lista: Vec<&Value> = todos.iter().filter(|t| t["id"] != SUELTO || self.en == SUELTO).collect();
        if lista.is_empty() {
            return None;
        }
        let son = lista.len() as i32;
        let i = match lista.iter().position(|t| t["id"] == self.en.as_str()) {
            Some(i) => (i as i32 + paso).rem_euclid(son),
            None if paso > 0 => 0,
            None => son - 1,
        };
        let t = lista[i as usize];
        // Los suyos: los que se ven aún están cambiando.
        let p = &t["palette"];
        let colores: Vec<&str> = ["accent", "fg", "dim", "panel", "bar"].iter().filter_map(|k| p[k].as_str()).collect();
        let mut v = json!({"id": "theme", "source": "theme-cycle", "style": "theme", "icon": "\u{f03d8}", "text": t["name"],
            "subtitle": format!("Tema {} de {son}", i + 1), "timeout": 1500});
        if colores.len() == 5 {
            v["colors"] = colores.into();
        }
        self.en = t["id"].as_str().unwrap_or("").to_owned();
        self.hasta = ahora + SEGUIDO;
        Some(v)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn da_la_vuelta_y_se_salta_el_suelto() {
        let g = json!({"current": "b", "themes": [{"id": "a", "name": "A"}, {"id": "quick", "name": "Q"},
            {"id": "b", "name": "B", "palette": {"accent": "#1", "fg": "#2", "dim": "#3", "panel": "#4", "bar": "#5"}}]});
        let (manda, _oye) = calloop::channel::channel();
        let mut t = Temas { pendientes: vec![1, 1], ..Temas::default() };
        let v = t.llegan(g.clone(), 0.0);
        assert_eq!((v.len(), &v[0].1["text"], &v[0].1["subtitle"]), (2, &json!("A"), &json!("Tema 1 de 2")));
        assert_eq!((&v[1].1["text"], v[1].1["colors"].as_array().map(Vec::len)), (&json!("B"), Some(5)));
        assert!(v[0].1["colors"].is_null());
        // Seguido, sin volver a preguntar y desde el último.
        assert_eq!(t.pasar(-1, "motor".into(), &manda, 1.0).unwrap()["text"], "A");
        assert!(t.pasando(5.0) && !t.pasando(6.0));
        // Uno suelto puesto sí cuenta, y desde él se sale.
        let mut s = Temas { pendientes: vec![1], ..Temas::default() };
        let mut g = g;
        g["current"] = "quick".into();
        assert_eq!(s.llegan(g, 0.0)[0].1["text"], "B");
        // Sin el motor no hay nada que decir.
        let mut n = Temas { pendientes: vec![1], ..Temas::default() };
        assert!(n.llegan(Value::Null, 0.0).is_empty() && !n.pasando(0.0));
    }
}

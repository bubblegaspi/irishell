//! Las aplicaciones instaladas (sus archivos `.desktop`) y el icono de cada una.

use crate::hypr::carpeta_de_datos;
use crate::iconos;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Entrada {
    pub id: String,
    pub nombre: String,
    pub icono: String,
    pub clase: String,
    orden: Vec<String>,
    carpeta: String,
    /// El nombre en español, si lo trae.
    pub local: String,
    pub generico: String,
    pub claves: String,
    pub comentario: String,
    /// No sale en los menús de aplicaciones.
    pub oculta: bool,
    pub terminal: bool,
    /// Sus otras maneras de abrirse: el nombre y la orden.
    pub acciones: Vec<(String, Vec<String>)>,
}

impl Entrada {
    fn leer(id: &str, texto: &str) -> Option<Self> {
        let mut e = Self { id: id.to_owned(), ..Default::default() };
        // La sección en la que se está: la de la app, la de una de sus acciones u otra.
        let (mut dentro, mut accion) = (false, false);
        for l in texto.lines() {
            if l.starts_with('[') {
                dentro = l.trim() == "[Desktop Entry]";
                accion = l.starts_with("[Desktop Action ");
                if accion {
                    e.acciones.push(Default::default());
                }
                continue;
            }
            let Some((k, v)) = l.split_once('=').filter(|_| dentro || accion) else { continue };
            let (k, v) = (k.trim(), v.trim());
            if accion {
                let Some(a) = e.acciones.last_mut() else { continue };
                match k {
                    "Name[es]" => a.0 = v.to_owned(),
                    "Name" if a.0.is_empty() => a.0 = v.to_owned(),
                    "Exec" => a.1 = partir(v),
                    _ => {}
                }
                continue;
            }
            match k {
                "Name" => e.nombre = v.to_owned(),
                "Name[es]" => e.local = v.to_owned(),
                "GenericName" if e.generico.is_empty() => e.generico = v.to_owned(),
                "GenericName[es]" => e.generico = v.to_owned(),
                "Keywords" => e.claves = format!("{v};{}", e.claves),
                "Keywords[es]" => e.claves = format!("{}{v}", e.claves),
                "Comment" if e.comentario.is_empty() => e.comentario = v.to_owned(),
                "Comment[es]" => e.comentario = v.to_owned(),
                "Icon" => e.icono = v.to_owned(),
                "StartupWMClass" => e.clase = v.to_owned(),
                "Path" => e.carpeta = v.to_owned(),
                "Exec" => e.orden = partir(v),
                "Terminal" => e.terminal = v == "true",
                "NoDisplay" => e.oculta |= v == "true",
                "OnlyShowIn" => e.oculta |= !v.split(';').any(|d| d == "Hyprland"),
                "NotShowIn" => e.oculta |= v.split(';').any(|d| d == "Hyprland"),
                "Type" if v != "Application" => return None,
                "Hidden" if v == "true" => return None,
                _ => {}
            }
        }
        e.acciones.retain(|a| !a.0.is_empty() && !a.1.is_empty());
        (!e.nombre.is_empty()).then_some(e)
    }

    /// Como se enseña.
    pub fn titulo(&self) -> &str {
        if self.local.is_empty() { &self.nombre } else { &self.local }
    }

    /// La orden tal cual, y desde dónde.
    pub fn partes(&self) -> (&[String], &str) {
        (&self.orden, &self.carpeta)
    }

    pub fn abrir(&self) -> Option<Command> {
        let (que, con) = self.orden.split_first()?;
        let mut o = Command::new(que);
        o.args(con);
        if !self.carpeta.is_empty() {
            o.current_dir(&self.carpeta);
        }
        Some(o)
    }
}

/// La orden de un `.desktop`, sin los `%U` y compañía, que son para abrir archivos.
fn partir(s: &str) -> Vec<String> {
    let (mut v, mut una, mut hay, mut comillas) = (Vec::new(), String::new(), false, false);
    let mut c = s.chars();
    while let Some(x) = c.next() {
        match x {
            '"' => (comillas, hay) = (!comillas, true),
            '\\' => una.extend(c.next()),
            '%' => match c.next() {
                Some('%') => una.push('%'),
                _ => continue,
            },
            ' ' if !comillas => {
                if hay || !una.is_empty() {
                    v.push(std::mem::take(&mut una));
                }
                hay = false;
            }
            _ => una.push(x),
        }
    }
    if hay || !una.is_empty() {
        v.push(una);
    }
    v
}

#[derive(Default)]
pub struct Entradas {
    todas: Vec<Entrada>,
    /// Lo que ya se ha buscado: por el nombre del icono y por la clase de la ventana.
    iconos: RefCell<HashMap<String, Option<String>>>,
    clases: RefCell<HashMap<String, Option<String>>>,
    leidas: Option<Instant>,
}

impl Entradas {
    pub fn nuevas() -> Self {
        let mut e = Self::default();
        e.releer();
        e
    }

    /// Unas puestas a mano, para las pruebas: el nombre de cada archivo y lo que dice.
    #[cfg(test)]
    pub fn de_textos(v: &[(String, String)]) -> Self {
        Self { todas: v.iter().filter_map(|(id, t)| Entrada::leer(id, t)).collect(), ..Self::default() }
    }

    pub fn releer(&mut self) {
        let mut todas: Vec<Entrada> = Vec::new();
        for d in carpeta_de_datos() {
            let raiz = d.join("applications");
            mirar(&raiz, &raiz, &mut |id, texto| {
                // La primera manda: la del usuario tapa a la del sistema.
                if !todas.iter().any(|e| e.id == id) {
                    todas.extend(Entrada::leer(id, texto));
                }
            });
        }
        self.todas = todas;
        self.leidas = Some(Instant::now());
        self.iconos.take();
        self.clases.take();
    }

    /// Hace un rato que se leyeron.
    pub fn vieja(&self) -> bool {
        self.leidas.is_none_or(|l| l.elapsed() > Duration::from_secs(10))
    }

    /// Las que salen en los menús y se pueden abrir.
    pub fn visibles(&self) -> impl Iterator<Item = &Entrada> {
        self.todas.iter().filter(|e| !e.oculta && !e.orden.is_empty())
    }

    /// La de una ventana, por su clase.
    pub fn de_ventana(&self, clase: &str) -> Option<&Entrada> {
        self.buscar(clase).filter(|_| !clase.is_empty())
    }

    pub fn de(&self, id: &str) -> Option<&Entrada> {
        self.todas.iter().find(|e| e.id == id)
    }

    /// El que trae la propia aplicación, y si no trae, el del tema.
    pub fn icono(&self, nombre: &str) -> Option<String> {
        if nombre.is_empty() {
            return None;
        }
        if let Some(i) = self.iconos.borrow().get(nombre) {
            return i.clone();
        }
        let i = iconos::propio(nombre).or_else(|| iconos::archivo(nombre));
        self.iconos.borrow_mut().insert(nombre.to_owned(), i.clone());
        i
    }

    /// El de una ventana, por su clase.
    pub fn de_clase(&self, clase: &str) -> Option<String> {
        if let Some(i) = self.clases.borrow().get(clase) {
            return i.clone();
        }
        let i = self.buscar(clase).and_then(|e| self.icono(&e.icono)).or_else(|| self.icono(&clase.to_lowercase()));
        self.clases.borrow_mut().insert(clase.to_owned(), i.clone());
        i
    }

    /// La que se llama así: su archivo y su nombre.
    pub fn se_llama(&self, app: &str) -> Option<(String, String)> {
        let e = self.buscar(app).filter(|_| !app.is_empty())?;
        Some((e.id.clone(), e.nombre.clone()))
    }

    fn buscar(&self, clase: &str) -> Option<&Entrada> {
        let igual = |a: &str| a.eq_ignore_ascii_case(clase);
        let por = |f: &dyn Fn(&Entrada) -> bool| self.todas.iter().find(|e| f(e));
        por(&|e| e.id == clase)
            .or_else(|| por(&|e| igual(&e.clase)))
            .or_else(|| por(&|e| igual(&e.id)))
            .or_else(|| por(&|e| e.id.rsplit('.').next().is_some_and(igual)))
            .or_else(|| por(&|e| igual(&e.nombre)))
    }
}

/// Los `.desktop` de una carpeta y de las de dentro, que en su nombre van con guiones.
fn mirar(raiz: &Path, d: &Path, ver: &mut dyn FnMut(&str, &str)) {
    let Ok(dentro) = std::fs::read_dir(d) else { return };
    let mut dentro: Vec<_> = dentro.flatten().map(|e| e.path()).collect();
    dentro.sort();
    for p in dentro {
        if p.is_dir() {
            mirar(raiz, &p, ver);
        } else if p.extension().is_some_and(|e| e == "desktop")
            && let Ok(id) = p.with_extension("").strip_prefix(raiz)
            && let Ok(texto) = std::fs::read_to_string(&p)
        {
            ver(&id.to_string_lossy().replace('/', "-"), &texto);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn entiende_una_entrada() {
        let e = "[Desktop Entry]\nType=Application\nName=Uno\nName[es]=Otro\nIcon=uno\nExec=\"/opt/mi app/uno\" --a=b %U 100%% \"\"\nStartupWMClass=Uno1\n[Desktop Action x]\nName=No\nExec=no\n";
        let e = Entrada::leer("uno", e).unwrap();
        assert_eq!((e.nombre.as_str(), e.icono.as_str(), e.clase.as_str()), ("Uno", "uno", "Uno1"));
        assert_eq!(e.orden, ["/opt/mi app/uno", "--a=b", "100%", ""]);
        assert!(Entrada::leer("x", "[Desktop Entry]\nType=Link\nName=X\n").is_none());
        assert!(Entrada::leer("x", "[Desktop Entry]\nName=X\nHidden=true\n").is_none());
    }

    #[test]
    fn encuentra_la_de_una_ventana() {
        let e = |id: &str, clase: &str| Entrada {
            id: id.into(),
            clase: clase.into(),
            nombre: id.into(),
            ..Default::default()
        };
        let v = Entradas {
            todas: vec![e("org.kde.dolphin", ""), e("code-url", "Code"), e("discord", "")],
            ..Default::default()
        };
        let id = |c: &str| v.buscar(c).map(|e| e.id.as_str());
        assert_eq!(
            (id("dolphin"), id("code"), id("Discord"), id("nada")),
            (Some("org.kde.dolphin"), Some("code-url"), Some("discord"), None)
        );
    }
}

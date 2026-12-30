//! Los iconos de las apps, que se dan por su nombre: en qué archivo están.

use crate::hypr::carpeta_de_datos;
use std::path::{Path, PathBuf};

/// El que usa toda la shell.
const TEMA: &str = "kora";

/// Una ruta, una dirección o un nombre, con o sin el `image://icon/` que le pone Quickshell.
pub fn archivo(cual: &str) -> Option<String> {
    let nombre = cual.strip_prefix("image://icon/").unwrap_or(cual);
    let nombre = nombre.split('?').next().unwrap_or(nombre);
    if nombre.is_empty() || nombre.contains("://") || nombre.starts_with('/') {
        return (!nombre.is_empty()).then(|| nombre.to_owned());
    }
    buscar(&carpetas(), TEMA, nombre).map(|p| p.to_string_lossy().into_owned())
}

fn carpetas() -> Vec<PathBuf> {
    carpeta_de_datos().map(|d| d.join("icons")).collect()
}

/// El que trae la propia aplicación, que no pasa por ningún tema: el dibujo, y si no hay, la imagen más grande.
pub fn propio(nombre: &str) -> Option<String> {
    if nombre.contains('/') {
        return None;
    }
    let en = |d: PathBuf| {
        let medidas = std::fs::read_dir(d.join("icons/hicolor")).into_iter().flatten().flatten();
        let hay = medidas.flat_map(|m| {
            let mide = m.file_name().to_string_lossy().split(['x', '@']).next().and_then(|n| n.parse().ok());
            let mide: u32 = mide.unwrap_or(if m.file_name() == "scalable" { 10_000 } else { 0 });
            ["svg", "png"].map(|e| (mide, m.path().join("apps").join(format!("{nombre}.{e}"))))
        });
        let suelto = ["svg", "png"].map(|e| d.join("pixmaps").join(format!("{nombre}.{e}")));
        hay.filter(|p| p.1.is_file()).max_by_key(|p| p.0).map(|p| p.1).or(suelto.into_iter().find(|p| p.is_file()))
    };
    carpeta_de_datos().find_map(en).map(|p| p.to_string_lossy().into_owned())
}

/// En el tema y en los que hereda; al final, donde los dejan las apps sueltas.
fn buscar(raices: &[PathBuf], tema: &str, nombre: &str) -> Option<PathBuf> {
    if nombre.contains('/') {
        return None;
    }
    let mut temas = vec![tema.to_owned()];
    let mut i = 0;
    while let Some(t) = temas.get(i).cloned() {
        i += 1;
        for r in raices.iter().map(|r| r.join(&t)) {
            let Ok(indice) = std::fs::read_to_string(r.join("index.theme")) else { continue };
            if let Some(p) = en_tema(&r, &indice, nombre) {
                return Some(p);
            }
            let hereda = linea(&indice, "Inherits=").split(',').map(|h| h.trim().to_owned());
            hereda.for_each(|h| {
                if !h.is_empty() && !temas.contains(&h) {
                    temas.push(h)
                }
            });
        }
        if i == temas.len() && !temas.iter().any(|t| t == "hicolor") {
            temas.push("hicolor".into());
        }
    }
    let sueltos = raices.iter().filter_map(|r| r.parent()).map(|r| r.join("pixmaps"));
    sueltos.flat_map(|d| ["svg", "png"].map(|e| d.join(format!("{nombre}.{e}")))).find(|p| p.is_file())
}

fn linea<'a>(indice: &'a str, cual: &str) -> &'a str {
    indice.lines().find_map(|l| l.strip_prefix(cual)).unwrap_or("")
}

/// El dibujo, y si no hay, la imagen más grande.
fn en_tema(raiz: &Path, indice: &str, nombre: &str) -> Option<PathBuf> {
    let mide = |d: &str| -> u32 {
        let cifras = d.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok());
        if d.contains("scalable") { 1000 } else { cifras.max().unwrap_or(0) }
    };
    let todas = linea(indice, "Directories=").split(',').chain(linea(indice, "ScaledDirectories=").split(','));
    let todas = todas.map(str::trim).filter(|d| !d.is_empty() && !d.contains("symbolic"));
    let hay = todas.flat_map(|d| {
        ["svg", "png"].map(|e| (mide(d) + if e == "svg" { 500 } else { 0 }, raiz.join(d).join(format!("{nombre}.{e}"))))
    });
    hay.filter(|p| p.1.is_file()).max_by_key(|p| p.0).map(|p| p.1)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn busca_en_el_tema_y_en_los_que_hereda() {
        let d = std::env::temp_dir().join(format!("irishell-iconos-{}", std::process::id()));
        let poner = |donde: &str, que: &str| {
            let p = d.join(donde);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, que).unwrap();
        };
        poner("a/index.theme", "[Icon Theme]\nInherits=b\nDirectories=16x16/apps,48x48/apps\n");
        poner("b/index.theme", "Inherits=a\nDirectories=scalable/apps\n");
        poner("a/16x16/apps/x.png", "");
        poner("a/48x48/apps/x.png", "");
        poner("b/scalable/apps/x.svg", "");
        poner("b/scalable/apps/y.svg", "");
        let raices = [d.clone()];
        let en = |n| buscar(&raices, "a", n).map(|p| p.strip_prefix(&d).unwrap().to_owned());
        assert_eq!(en("x"), Some("a/48x48/apps/x.png".into()));
        assert_eq!(en("y"), Some("b/scalable/apps/y.svg".into()));
        assert!(en("z").is_none() && en("../a/index").is_none());
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(archivo("file:///a.png").as_deref(), Some("file:///a.png"));
        assert!(archivo("").is_none());
    }
}

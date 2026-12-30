use super::datos::{Cosa, apuntar, color_de, es_enlace, leer_lista, partes};
use super::{Clase, De, Filtro, filas};
use egui::Color32;
use std::collections::HashMap;

fn texto(id: u64, t: &str) -> Cosa {
    Cosa { id, texto: t.into(), imagen: None }
}

#[test]
fn lee_la_lista() {
    let v = leer_lista("12\thola   que\ttal\n11\t[[ binary data 12 KiB png 800x400 ]]\nbasura\nx\ty\n");
    assert_eq!(v[0], texto(12, "hola que tal"));
    assert_eq!(v[1].imagen, Some(("800 × 400  ·  12 KB".into(), 2.0)));
    assert_eq!(v.len(), 2);
}

#[test]
fn sabe_que_es_cada_cosa() {
    assert!(es_enlace("https://a.com") && es_enlace("HTTP://www.b.org/x?y=1"));
    assert!(!es_enlace("https://a") && !es_enlace("https://a.com y más") && !es_enlace("a.com") && !es_enlace("ñ"));
    assert_eq!(partes("https://www.GitHub.com:443/a/b"), ("github.com".into(), "/a/b"));
    assert_eq!(partes("https://a.com/"), ("a.com".into(), ""));
    assert_eq!(color_de("#fff"), Some(Color32::WHITE));
    assert_eq!(color_de("rgb(255, 0, 0)"), Some(Color32::RED));
    assert_eq!(color_de("hsl(120deg 100% 50%)"), Some(Color32::GREEN));
    assert!(color_de("#12345").is_none() && color_de("#ggg").is_none() && color_de("rgb(1,2)").is_none());
}

#[test]
fn filtra_y_pone_lo_fijado_delante() {
    let cosas = [
        texto(3, "Canción nueva"),
        texto(2, "https://a.com/x"),
        texto(1, "#ff0000"),
        Cosa { id: 0, texto: String::new(), imagen: Some(("10 × 10  ·  1 KB".into(), 1.0)) },
    ];
    let fijados = ["https://a.com/x".to_owned()];
    let de = |q: &str, f| filas(&cosas, &fijados, q, f).iter().map(|f| f.de).collect::<Vec<_>>();
    use De::{Fijada, Historial};
    assert_eq!(de("", Filtro::Todo), [Fijada(0), Historial(3), Historial(1), Historial(0)]);
    assert_eq!(de("cancion", Filtro::Todo), [Historial(3)]);
    assert_eq!(de("", Filtro::Enlaces), [Fijada(0)]);
    assert_eq!(de("", Filtro::Fijados), [Fijada(0)]);
    assert_eq!(de("", Filtro::Imagenes), [Historial(0)]);
    assert_eq!(de("imagen", Filtro::Todo), [Historial(0)]);
    assert!(matches!(filas(&cosas, &[], "", Filtro::Colores)[0].clase, Clase::Color(_)));
}

#[test]
fn apunta_solo_lo_nuevo() {
    let mut v = HashMap::new();
    apuntar(&mut v, &[5, 4, 3], 3, "kitty", 10.0);
    assert_eq!(v.len(), 2);
    assert_eq!(v[&5].clase, "kitty");
    apuntar(&mut v, &[6, 5], 5, "helium", 20.0);
    assert_eq!((v[&5].clase.as_str(), v[&6].clase.as_str()), ("kitty", "helium"));
}

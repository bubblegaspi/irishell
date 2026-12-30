use super::*;

fn entradas() -> Entradas {
    let app = |id: &str, nombre: &str, mas: &str| {
        let texto = format!("[Desktop Entry]\nType=Application\nName={nombre}\nExec={id} %U\nIcon={id}\n{mas}");
        (id.to_owned(), texto)
    };
    Entradas::de_textos(&[
        app("steam", "Steam", "GenericName[es]=Juegos"),
        app("org.gnome.Nautilus", "Files", "Name[es]=Archivos\nKeywords[es]=carpeta;explorador;"),
        app(
            "firefox",
            "Firefox",
            "[Desktop Action privada]\nName[es]=Nueva ventana privada\nExec=firefox --private-window",
        ),
        app("oculta", "Stereo oculta", "NoDisplay=true"),
        app("htop", "Htop", "Terminal=true"),
    ])
}

fn con<'a>(entradas: &'a Entradas, escritorio: &'a Escritorio) -> Con<'a> {
    Con { entradas, escritorio, fijadas: &[], quickshell: true, ya: 1e12 }
}

fn escribir(l: &mut Lanzador, s: &str, c: &Con) {
    for letra in s.chars() {
        let t = Pulsada { cual: Tecla::Letra(letra), texto: letra.into(), ..Default::default() };
        l.tecla(&t, 1.0, c);
    }
}

fn enter(l: &mut Lanzador, c: &Con) -> Vec<Haz> {
    l.tecla(&Pulsada { cual: Tecla::Aceptar, texto: "\r".into(), ..Default::default() }, 1.0, c);
    l.haz()
}

fn abierto(c: &Con) -> Lanzador {
    let mut l = Lanzador::default();
    l.empezar("DP-3".into(), 1.0, c);
    l.rehacer(c);
    l
}

fn correr(orden: &[&str]) -> Haz {
    Haz::Correr(orden.iter().map(|s| (*s).to_owned()).collect(), String::new())
}

fn titulos(l: &Lanzador) -> Vec<&str> {
    l.filas.iter().map(|f| f.titulo.as_str()).collect()
}

#[test]
fn encuentra_y_abre() {
    let (e, w) = (entradas(), Escritorio::default());
    let c = con(&e, &w);
    let mut l = abierto(&c);
    assert_eq!(l.rejilla, 4, "las que salen en el menú");
    escribir(&mut l, "ste", &c);
    assert_eq!(titulos(&l)[0], "Steam");
    assert!(!titulos(&l).contains(&"Stereo oculta"));
    assert_eq!(enter(&mut l, &c), [correr(&["steam"]), Haz::Cerrar]);
}

#[test]
fn busca_en_espanol_y_por_palabras_clave() {
    let (e, w) = (entradas(), Escritorio::default());
    let c = con(&e, &w);
    for q in ["archivos", "files", "explorador", "nautilus"] {
        let mut l = abierto(&c);
        escribir(&mut l, q, &c);
        assert_eq!(titulos(&l)[0], "Archivos", "{q}");
    }
}

#[test]
fn ofrece_las_acciones_de_la_app() {
    let (e, w) = (entradas(), Escritorio::default());
    let c = con(&e, &w);
    let mut l = abierto(&c);
    escribir(&mut l, "privada", &c);
    assert_eq!(titulos(&l)[0], "Nueva ventana privada");
    assert_eq!(enter(&mut l, &c), [correr(&["firefox", "--private-window"]), Haz::Cerrar]);

    let mut l = abierto(&c);
    escribir(&mut l, "firef", &c);
    l.tecla(&Pulsada { cual: Tecla::Derecha, texto: "\t".into(), ..Default::default() }, 1.0, &c);
    assert_eq!(titulos(&l), ["Abrir", "Nueva ventana privada", "Abrir sin foco", "Fijar en la barra"]);
    l.tecla(&Pulsada { cual: Tecla::Escape, ..Default::default() }, 1.0, &c);
    assert_eq!(l.campo.texto, "firef");
    assert!(l.haz().is_empty(), "Esc vuelve, no cierra");
}

#[test]
fn las_de_terminal_se_abren_en_una() {
    let (e, w) = (entradas(), Escritorio::default());
    let c = con(&e, &w);
    let mut l = abierto(&c);
    escribir(&mut l, "htop", &c);
    assert_eq!(enter(&mut l, &c), [correr(&["kitty", "htop"]), Haz::Cerrar]);
}

#[test]
fn va_a_la_ventana_si_ya_esta_abierta() {
    let e = entradas();
    let mut w = Escritorio::default();
    w.leer(&[
        json!([]),
        json!([]),
        json!([{"address": "0xa", "class": "steam", "title": "Biblioteca", "workspace": {"id": 2, "name": "2"}}]),
    ]);
    let c = con(&e, &w);
    let mut l = abierto(&c);
    escribir(&mut l, "stea", &c);
    assert_eq!(enter(&mut l, &c), [Haz::Enfocar(0xa), Haz::Cerrar]);
    let mut l = abierto(&c);
    escribir(&mut l, "bibliot", &c);
    assert_eq!(titulos(&l)[0], "Biblioteca");
}

#[test]
fn cuentas_tiempos_y_prefijos() {
    let (e, w) = (entradas(), Escritorio::default());
    let c = con(&e, &w);
    let mut l = abierto(&c);
    escribir(&mut l, "2+3", &c);
    assert_eq!(l.por_calcular().as_deref(), Some("2+3"));
    assert_eq!(titulos(&l)[0], "…");
    assert!(enter(&mut l, &c).is_empty(), "todavía no hay nada que copiar");
    l.llega_cuenta(("2+3".into(), Some("5".into())));
    l.rehacer(&c);
    assert_eq!(enter(&mut l, &c), [correr(&["wl-copy", "--", "5"]), Haz::Cerrar]);

    let mut l = abierto(&c);
    escribir(&mut l, "10m pizza", &c);
    let t = Haz::Temporizador { segundos: 600, rotulo: "pizza".into(), pomodoro: false };
    assert_eq!(enter(&mut l, &c), [t, Haz::Cerrar]);

    let mut l = abierto(&c);
    escribir(&mut l, "> ls -l", &c);
    assert_eq!(enter(&mut l, &c), [correr(&["sh", "-c", "ls -l"]), Haz::Cerrar]);

    let mut l = abierto(&c);
    escribir(&mut l, "?yt lo-fi & más", &c);
    let url = "https://www.youtube.com/results?search_query=lo-fi%20%26%20m%C3%A1s";
    assert_eq!(enter(&mut l, &c), [correr(&["xdg-open", url]), Haz::Cerrar]);

    let mut l = abierto(&c);
    escribir(&mut l, ":cohete", &c);
    assert_eq!(l.filas[0].dibujo, Dibujo::Emoji("🚀".into()));

    let mut l = abierto(&c);
    escribir(&mut l, "#58f", &c);
    assert_eq!(titulos(&l), ["#5588ff", "rgb(85, 136, 255)"]);
}

#[test]
fn los_archivos_van_delante_si_casan_mejor() {
    let (e, w) = (entradas(), Escritorio::default());
    let c = con(&e, &w);
    let mut l = abierto(&c);
    escribir(&mut l, "informe", &c);
    let a = Archivo { ruta: "/x/Documentos/informe.pdf".into(), carpeta: false };
    l.llegan_archivos((l.vez, "informe".into(), vec![a.clone()]));
    l.rehacer(&c);
    assert_eq!(titulos(&l)[0], "informe.pdf");
    // Los de una apertura anterior no valen.
    let mut l = abierto(&c);
    l.llegan_archivos((l.vez + 7, "x".into(), vec![a]));
    assert!(!l.rehacer);
}

#[test]
fn las_flechas_recorren_la_rejilla_y_la_lista() {
    let (e, w) = (entradas(), Escritorio::default());
    let c = con(&e, &w);
    let mut l = abierto(&c);
    l.recientes = vec![Archivo { ruta: "/x/a".into(), carpeta: false }];
    l.rehacer(&c);
    l.mover(1, 0);
    l.mover(1, 0);
    assert_eq!(l.elegida, 2);
    l.mover(0, 1);
    assert_eq!(l.elegida, 4, "de la rejilla a los recientes");
    l.mover(0, -1);
    assert_eq!(l.elegida, 0);
}

#[test]
fn al_cerrar_deja_de_atender_y_se_quita_al_acabar_el_fundido() {
    let (e, w) = (entradas(), Escritorio::default());
    let c = con(&e, &w);
    let mut l = abierto(&c);
    assert!(l.fundido(0.0) < 1.0);
    l.fundido(1.0);
    l.cerrar();
    assert!(!l.abierto() && l.monitor.is_some() && !l.filas.is_empty());
    assert_eq!(l.fundido(2.0), 1.0);
    assert_eq!(l.fundido(3.0), 0.0);
    assert!(l.monitor.is_none() && l.filas.is_empty());
    assert_eq!(l.rejilla, 0);
}

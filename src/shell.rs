//! El cliente de Wayland. Cada pieza dice qué ventanas quiere tener y aquí se abren, se cierran y se pintan.

use crate::ajustes::{self, Ajustes};
use crate::animar::{Curva, Paso};
use crate::apps::{App as Conocida, LOGO_DE_CLAUDE};
use crate::aviso::{self, Aviso, Sitio};
use crate::bandeja::{self, Bandeja};
use crate::barra::{self, Barra, Pide};
use crate::bus::{self, Bus, Porque, Suceso};
use crate::campana::{self, Campana};
use crate::carta::{self, Carta};
use crate::chips::CLARO;
use crate::color::mezcla;
use crate::energia::{Accion, Energia};
use crate::entrada::{Entrada, Pulsada, Tecla};
use crate::escritorio::Cambio;
use crate::espectro::Espectro;
use crate::fotos::{Clase, Fotos};
use crate::gl::{self, Gl, Lienzo};
use crate::globo::Globos;
use crate::hypr;
use crate::lanzador::{self, Lanzador};
use crate::lista::{self, Lista};
use crate::miniaturas::{self, Miniaturas};
use crate::nota::{Nota, Recado};
use crate::notas::{self, Notas};
use crate::orden::{Cliente, Orden, Turno};
use crate::portapapeles::{self, Portapapeles};
use crate::saber::{self, Noticia, Saber};
use crate::tarjeta::{self, Cosa, Tarjetas};
use crate::tema::{self, Tema};
use crate::temas::{self, Temas};
use crate::zona::{self, Zona};
use crate::{novedades, reloj};
use egui::emath::TSTransform;
use egui::{Id, LayerId, RawInput, Rect, ViewportId, pos2, vec2};
use serde_json::{Value, json};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputInfo, OutputState};
use smithay_client_toolkit::reexports::calloop::channel::{Event as ChannelEvent, Sender, channel};
use smithay_client_toolkit::reexports::calloop::generic::{Generic, NoIoDrop};
use smithay_client_toolkit::reexports::calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState, SimpleGlobal};
use smithay_client_toolkit::registry_handlers;
use smithay_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers};
use smithay_client_toolkit::seat::pointer::cursor_shape::CursorShapeManager;
use smithay_client_toolkit::seat::pointer::{
    BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler,
};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use std::collections::HashMap;
use std::ffi::CString;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::alpha_modifier::v1::client::{
    wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1, wp_alpha_modifier_v1::WpAlphaModifierV1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols_hyprland::focus_grab::v1::client::{
    hyprland_focus_grab_manager_v1::HyprlandFocusGrabManagerV1,
    hyprland_focus_grab_v1::{self, HyprlandFocusGrabV1},
};
use wayland_protocols_hyprland::toplevel_export::v1::client::{
    hyprland_toplevel_export_frame_v1::{self, HyprlandToplevelExportFrameV1},
    hyprland_toplevel_export_manager_v1::HyprlandToplevelExportManagerV1,
};

/// Lo que se espera a que Quickshell vuelva (o llegue, al empezar) antes de vigilar lo que vigila él.
const RELEVO: f64 = 2.5;

/// Lo más grande que puede ser una textura. La de las letras es así de ancha y crece por filas: con lo que admite una
/// NVIDIA (32768) se quedaba en 16384, y cada vez que crecía eran megas y megas.
const LADO_DE_TEXTURA: usize = 4096;

#[derive(Clone, Copy, PartialEq, Hash, Debug)]
enum Papel {
    /// Lo que oscurece la pantalla debajo del menú de energía.
    Telon,
    Energia,
    Lanzador,
    Portapapeles,
    Ajustes,
    Aviso,
    Notas,
    Barra,
    /// Lo que cuelga de la barra. Hay dos: mientras uno se va, el siguiente ya sale.
    Globo(bool),
    /// Lo mismo, pero que se maneja: la música, los trabajos y Claude.
    Tarjeta(Cosa),
    Panel(Cual),
}

/// Los paneles que se abren desde la barra. Solo hay uno a la vez.
#[derive(Clone, Copy, PartialEq, Hash, Debug)]
enum Cual {
    Campana,
    Bandeja,
}

impl Cual {
    fn leer(s: &str) -> Option<Self> {
        match s {
            "notif" => Some(Self::Campana),
            "tray" => Some(Self::Bandeja),
            _ => None,
        }
    }
    fn nombre(self) -> &'static str {
        match self {
            Self::Campana => "notif",
            Self::Bandeja => "tray",
        }
    }
}

struct Panel {
    cual: Cual,
    monitor: String,
    /// Dónde acaba la barra, y lo que se separa de ella.
    bajo: i32,
    sobre: f32,
    /// El centro del chip del que cuelga.
    centro: f32,
    sale: Paso,
    fuera: bool,
}

/// Lo que bajan los paneles al salir, lo que tardan, y lo que tardan en irse.
const BAJA: f32 = 22.0;
const SALE: f32 = 0.34;
const SE_VA: f32 = 0.2;

/// De quién son las notificaciones que llegan aquí directamente. Los clientes del socket empiezan en 1.
const PROPIO: Option<u64> = Some(0);

/// Qué parte del monitor ocupa.
#[derive(Clone, Copy, PartialEq)]
enum Hueco {
    Entero,
    /// Una caja pegada a un borde. Si es el de arriba, a esa distancia, que puede ser negativa.
    Caja(u32, u32, Sitio, i32),
    /// Todo lo ancho, arriba, separado eso de los bordes.
    Barra(i32),
    /// `[x, y, ancho, alto]`.
    En([i32; 4]),
}

/// De qué se entera.
#[derive(Clone, Copy, PartialEq)]
enum Atiende {
    /// Se queda con el teclado y el ratón.
    Todo,
    /// Del ratón, en toda ella.
    Pulsa,
    /// Del ratón, y solo en esa parte: `[x, y, ancho, alto]`.
    Raton([i32; 4]),
    /// Lo mismo, y con el teclado.
    Escribe([i32; 4]),
    /// Como `Raton`, y con el teclado mientras se esté en ella.
    Panel([i32; 4]),
    Nada,
}

/// Una ventana que tiene que estar abierta. Todas van por encima de lo demás, menos la barra, que se aparta a lo que
/// está a pantalla completa.
struct Deseo {
    papel: Papel,
    monitor: String,
    /// Por él la reconocen las reglas de `hyprland.lua` (desenfoque y cristal).
    espacio: &'static str,
    hueco: Hueco,
    atiende: Atiende,
    /// Es de un solo color: basta con unos pocos píxeles estirados.
    liso: bool,
}

struct Ventana {
    papel: Papel,
    monitor: String,
    capa: LayerSurface,
    vista: Option<wp_viewport::WpViewport>,
    /// La opacidad de la ventana entera. Solo así Hyprland funde también el desenfoque de detrás: con lo que se pinta
    /// transparente, el desenfoque aparece de golpe.
    opacidad: Option<WpAlphaModifierSurfaceV1>,
    lienzo: Option<Lienzo>,
    hueco: Hueco,
    atiende: Atiende,
    liso: bool,
    logica: (u32, u32),
    entrada: Entrada,
    esperando_cuadro: bool,
    sucia: bool,
    /// Cuándo hay que volver a pintarla aunque no llegue nada.
    espera: Option<f64>,
    encima: bool,
    /// Los cuadros que se han pintado.
    cuadros: u64,
}

struct App {
    inicio: Instant,
    qh: QueueHandle<Self>,
    bucle: LoopHandle<'static, Self>,
    registro: RegistryState,
    asientos: SeatState,
    salidas: OutputState,
    compositor: CompositorState,
    capas: LayerShell,
    viewporter: SimpleGlobal<wp_viewporter::WpViewporter, 1>,
    opacidades: SimpleGlobal<WpAlphaModifierV1, 1>,
    cursores: Option<CursorShapeManager>,
    teclado: Option<wl_keyboard::WlKeyboard>,
    puntero: Option<wl_pointer::WlPointer>,
    forma: Option<WpCursorShapeDeviceV1>,
    entrada_puntero: u32,
    cursor: Option<Shape>,
    /// La ventana que tiene el teclado.
    con_teclado: Option<WlSurface>,

    gl: Gl,
    egui: egui::Context,
    ventanas: Vec<Ventana>,
    tema: Tema,
    energia: Energia,
    lanzador: Lanzador,
    /// Los iconos del lanzador.
    sellos: Fotos,
    /// Las imágenes de su vista previa, y lo que lee para ella.
    grandes: Fotos,
    vistas: Sender<lanzador::Visto>,
    /// Para lo que busca y calcula en otro hilo.
    encontrados: Sender<lanzador::Respuesta>,
    cuentas: Sender<(String, Option<String>)>,
    portapapeles: Portapapeles,
    ajustes: Ajustes,
    /// Las imágenes copiadas que se ven.
    copiadas: Fotos,
    /// Para lo que lee del historial en otro hilo.
    historial: Sender<portapapeles::Recado>,
    carta: Carta,
    /// Lo que se bajan los avisos que salen arriba.
    bajo_la_barra: i32,
    /// Lo mismo, para las notificaciones.
    sobre_las_notas: i32,
    notas: Notas,
    fotos: Fotos,
    caras: Fotos,
    /// Para lo que se pide en otro hilo.
    pegado: Sender<String>,
    control: bool,
    mayus: bool,
    espectro: Espectro,
    barra: Barra,
    saber: Saber,
    /// Cuándo cambia solo algo de lo que se sabe.
    toca: f64,
    globos: Globos,
    tarjetas: Tarjetas,
    iconos: Fotos,
    miniaturas: Miniaturas,
    /// Para los iconos de los juegos, que se buscan en otro hilo.
    juegos: Sender<(String, String)>,
    /// `None`: no hay D-Bus.
    bus: Option<Bus>,
    /// Las notificaciones llegan aquí. Si no, las recibe Quickshell y las va pasando.
    manda: bool,
    campana: Campana,
    lista: Lista,
    bandeja: Bandeja,
    /// El abierto, y el que se está yendo.
    paneles: Vec<Panel>,
    /// Con esto, al pulsar fuera del panel se cierra.
    agarres: Option<HyprlandFocusGrabManagerV1>,
    agarre: Option<HyprlandFocusGrabV1>,
    /// Lo último que se le contó a Quickshell de las notificaciones.
    contado: Option<(bool, bool)>,
    /// Quien le cuenta las cosas a la barra.
    informa: Option<u64>,
    /// Cuándo pasan a darse aquí los avisos que daba él, si no ha vuelto.
    avisa_en: f64,
    temas: Temas,
    clientes: HashMap<u64, Cliente>,
    turno: u64,
    en_seco: bool,
    ultima: Option<&'static str>,
    fin: bool,
}

pub fn correr(turno: Turno, en_seco: bool) -> Result<(), String> {
    let texto = |e: &dyn std::fmt::Display| e.to_string();
    let conexion = Connection::connect_to_env().map_err(|_| "no hay una sesión de Wayland")?;
    let (globales, mut cola) = registry_queue_init(&conexion).map_err(|e| texto(&e))?;
    let qh: QueueHandle<App> = cola.handle();
    let mut bucle: EventLoop<App> = EventLoop::try_new().map_err(|e| texto(&e))?;

    let egui = egui::Context::default();
    zona::letras(&egui);
    egui.options_mut(|o| {
        o.zoom_with_keyboard = false;
        o.max_passes = std::num::NonZeroUsize::MIN;
    });
    let (manda, recibe) = channel();
    let (manda_caras, recibe_caras) = channel();
    let (pegado, recibe_pegado) = channel();
    let (manda_iconos, recibe_iconos) = channel();
    let (juegos, recibe_juegos) = channel();
    let (sucesos, recibe_sucesos) = channel();
    let (noticias, recibe_noticias) = channel();
    let (sellos, recibe_sellos) = channel();
    let (grandes, recibe_grandes) = channel();
    let (vistas, recibe_vistas) = channel();
    let (encontrados, recibe_archivos) = channel();
    let (cuentas, recibe_cuentas) = channel();
    let (historial, recibe_historial) = channel();
    let (copiadas, recibe_copiadas) = channel();
    let mut app = App {
        inicio: Instant::now(),
        bucle: bucle.handle(),
        registro: RegistryState::new(&globales),
        asientos: SeatState::new(&globales, &qh),
        salidas: OutputState::new(&globales, &qh),
        compositor: CompositorState::bind(&globales, &qh).map_err(|e| texto(&e))?,
        capas: LayerShell::bind(&globales, &qh)
            .map_err(|_| "este compositor no deja poner nada encima (wlr-layer-shell)")?,
        viewporter: SimpleGlobal::bind(&globales, &qh).map_err(|e| texto(&e))?,
        opacidades: SimpleGlobal::bind(&globales, &qh).map_err(|e| texto(&e))?,
        cursores: CursorShapeManager::bind(&globales, &qh).ok(),
        teclado: None,
        puntero: None,
        forma: None,
        entrada_puntero: 0,
        cursor: None,
        con_teclado: None,
        gl: Gl::nuevo(&conexion)?,
        egui,
        ventanas: Vec::new(),
        tema: Tema::nuevo(),
        energia: Energia::default(),
        lanzador: Lanzador::nuevo(),
        sellos: Fotos::nuevas(Clase::Caras, sellos),
        grandes: Fotos::nuevas(Clase::Vista, grandes),
        vistas,
        encontrados,
        cuentas,
        portapapeles: Portapapeles::default(),
        ajustes: Ajustes::default(),
        copiadas: Fotos::nuevas(Clase::Tira, copiadas),
        historial,
        carta: Carta::default(),
        bajo_la_barra: 0,
        sobre_las_notas: 0,
        notas: Notas::default(),
        fotos: Fotos::nuevas(Clase::Caratulas, manda),
        caras: Fotos::nuevas(Clase::Caras, manda_caras),
        pegado,
        control: false,
        mayus: false,
        espectro: Espectro::default(),
        barra: Barra::nueva(),
        saber: Saber::nuevo(noticias),
        toca: 0.0,
        globos: Globos::default(),
        tarjetas: Tarjetas::default(),
        iconos: Fotos::nuevas(Clase::Barra, manda_iconos),
        miniaturas: Miniaturas::nuevas(globales.bind(&qh, 1..=2, ()).ok(), Shm::bind(&globales, &qh).ok()),
        juegos,
        bus: bus::abrir(sucesos),
        manda: false,
        campana: Campana::nueva(),
        lista: Lista::default(),
        bandeja: Bandeja::default(),
        paneles: Vec::new(),
        agarres: globales.bind(&qh, 1..=1, ()).ok(),
        agarre: None,
        contado: None,
        informa: None,
        avisa_en: RELEVO,
        temas: Temas::default(),
        clientes: HashMap::new(),
        turno: 0,
        en_seco,
        ultima: None,
        fin: false,
        qh,
    };

    let h = bucle.handle();
    cola.roundtrip(&mut app).map_err(|e| texto(&e))?;
    WaylandSource::new(conexion.clone(), cola).insert(h.clone()).map_err(|e| texto(&e.error))?;
    let escucha = turno.escucha.try_clone().map_err(|e| texto(&e))?;
    h.insert_source(Generic::new(escucha, Interest::READ, Mode::Level), |_, escucha, app: &mut App| {
        while let Ok((s, _)) = escucha.accept() {
            app.conectar(s);
        }
        Ok(PostAction::Continue)
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(r) = r {
            let ahora = app.ahora();
            app.fotos.llega(&app.egui, r, ahora);
            app.ensuciar(Papel::Aviso);
            app.ensuciar(Papel::Tarjeta(Cosa::Musica));
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_caras, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(r) = r {
            let ahora = app.ahora();
            app.caras.llega(&app.egui, r, ahora);
            app.ensuciar(Papel::Notas);
            app.ensuciar(Papel::Panel(Cual::Campana));
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_pegado, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(s) = r {
            if app.portapapeles.abierto() {
                app.portapapeles.pegar(&s);
                app.ensuciar(Papel::Portapapeles);
            } else if app.ajustes.abierto() {
                app.ajustes.pegar(&s);
                app.ensuciar(Papel::Ajustes);
            } else if app.lanzador.abierto() {
                app.lanzador.pegar(&s);
                app.ensuciar(Papel::Lanzador);
            } else if app.notas.escribe() {
                app.notas.pegar(&s);
            } else {
                app.lista.pegar(&s);
            }
            app.ensuciar(Papel::Notas);
            app.ensuciar(Papel::Panel(Cual::Campana));
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_iconos, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(r) = r {
            let ahora = app.ahora();
            app.iconos.llega(&app.egui, r, ahora);
            app.ensuciar_barra();
            app.ensuciar(Papel::Panel(Cual::Bandeja));
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_juegos, |r, _, app: &mut App| {
        if let ChannelEvent::Msg((cual, foto)) = r {
            app.barra.icono_de_juego(cual, foto);
            app.ensuciar_barra();
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_sellos, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(r) = r {
            let ahora = app.ahora();
            app.sellos.llega(&app.egui, r, ahora);
            app.ensuciar(Papel::Ajustes);
            app.ensuciar(Papel::Lanzador);
            app.ensuciar(Papel::Portapapeles);
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_grandes, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(r) = r {
            let ahora = app.ahora();
            app.grandes.llega(&app.egui, r, ahora);
            app.ensuciar(Papel::Lanzador);
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_vistas, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(r) = r {
            app.lanzador.llega_vista(r);
            app.ensuciar(Papel::Lanzador);
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_archivos, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(r) = r {
            app.lanzador.llegan_archivos(r);
            app.ensuciar(Papel::Lanzador);
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_cuentas, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(r) = r {
            app.lanzador.llega_cuenta(r);
            app.ensuciar(Papel::Lanzador);
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_copiadas, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(r) = r {
            let ahora = app.ahora();
            app.copiadas.llega(&app.egui, r, ahora);
            app.ensuciar(Papel::Portapapeles);
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_historial, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(r) = r {
            app.del_historial(r);
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_sucesos, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(s) = r {
            app.del_bus(s);
        }
    })
    .map_err(|e| texto(&e.error))?;
    h.insert_source(recibe_noticias, |r, _, app: &mut App| {
        if let ChannelEvent::Msg(n) = r {
            app.noticia(n);
        }
    })
    .map_err(|e| texto(&e.error))?;
    if let Some(s) = hypr::sucesos() {
        let mut a_medias = Vec::new();
        h.insert_source(Generic::new(s, Interest::READ, Mode::Level), move |_, s, app: &mut App| {
            Ok(if app.sucesos(s, &mut a_medias) { PostAction::Continue } else { PostAction::Remove })
        })
        .map_err(|e| texto(&e.error))?;
    }
    app.barra.datos.ajustes = app.tema.ajustes.clone();
    // Los iconos de las que más se usan, para que estén al abrirlo.
    for e in app.lanzador.primeras(&app.barra.datos.entradas, reloj::ms()) {
        if let Some(i) = app.barra.datos.entradas.icono(&e.icono) {
            app.sellos.pedir(&i, false);
        }
    }
    app.poner_campana();
    app.poner_lo_que_se_sabe();
    portapapeles::mirar_lo_nuevo(String::new(), app.historial.clone());
    // Que Quickshell se conecte, si ya estaba en marcha.
    app.lanzar(Command::new("qs").args(["ipc", "call", "irishell", "here"]).stderr(Stdio::null()));
    if let Some(v) = vigilar() {
        h.insert_source(Generic::new(v, Interest::READ, Mode::Level), |_, v, app: &mut App| {
            let cambios = han_cambiado(v);
            let suyos: Vec<&String> = cambios.iter().filter(|c| saber::ARCHIVOS.contains(&c.as_str())).collect();
            if !suyos.is_empty() {
                let avisos: Vec<Value> = suyos.iter().flat_map(|c| app.saber.releer(c)).collect();
                if app.informa.is_none() {
                    avisos.iter().for_each(|a| _ = app.avisar(&a.to_string(), None));
                }
                app.poner_lo_que_se_sabe();
            }
            if cambios.iter().any(|c| tema::ARCHIVOS.contains(&c.as_str())) {
                let ahora = app.ahora();
                app.tema.releer(ahora);
                app.barra.datos.ajustes = app.tema.ajustes.clone();
                app.campana.releer_horario();
                app.ventanas.iter_mut().for_each(|v| v.sucia = true);
            }
            Ok(PostAction::Continue)
        })
        .map_err(|e| texto(&e.error))?;
    }
    if let Some(v) = vigilar_historial() {
        h.insert_source(Generic::new(v, Interest::READ, Mode::Level), |_, v, app: &mut App| {
            if ha_escrito(v) {
                let delante = app.barra.datos.escritorio.enfocada();
                let ventana = app.barra.datos.escritorio.ventanas.iter().find(|v| v.direccion == delante);
                let clase = ventana.map_or_else(String::new, |v| v.clase.clone());
                portapapeles::mirar_lo_nuevo(clase, app.historial.clone());
            }
            Ok(PostAction::Continue)
        })
        .map_err(|e| texto(&e.error))?;
    }

    while !app.fin {
        app.seguir();
        let espera = app.proximo();
        let espera = espera.is_finite().then(|| Duration::from_secs_f64((espera - app.ahora()).max(0.0)));
        bucle.dispatch(espera, &mut app).map_err(|e| format!("se perdió la conexión con el compositor: {e}"))?;
        gl::atender_cola(&conexion);
    }
    for v in std::mem::take(&mut app.ventanas) {
        app.quitar(v);
    }
    app.campana.acabar();
    app.gl.acabar();
    Ok(())
}

/// Avisa cuando `cliphist` escribe en su base: algo se ha copiado.
fn vigilar_historial() -> Option<OwnedFd> {
    // SAFETY: como en `vigilar`.
    unsafe {
        let v = libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC);
        let v = (v >= 0).then(|| OwnedFd::from_raw_fd(v))?;
        let c = CString::new(portapapeles::carpeta_del_historial().as_os_str().as_bytes()).ok()?;
        (libc::inotify_add_watch(v.as_raw_fd(), c.as_ptr(), libc::IN_CLOSE_WRITE) >= 0).then_some(v)
    }
}

fn ha_escrito(v: &OwnedFd) -> bool {
    let mut b = [0u8; 4096];
    let mut algo = false;
    // SAFETY: se lee en un hueco propio, con su medida.
    while unsafe { libc::read(v.as_raw_fd(), b.as_mut_ptr().cast(), b.len()) } > 0 {
        algo = true;
    }
    algo
}

/// Avisa de lo que se escribe donde están los colores, los ajustes y lo que se comparte con Quickshell.
fn vigilar() -> Option<OwnedFd> {
    // SAFETY: el descriptor es nuevo y solo lo tiene este `OwnedFd`; las rutas acaban en cero.
    unsafe {
        let v = libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC);
        let v = (v >= 0).then(|| OwnedFd::from_raw_fd(v))?;
        for c in tema::carpetas().into_iter().chain([saber::cache()]) {
            let c = CString::new(c.as_os_str().as_bytes()).ok()?;
            libc::inotify_add_watch(v.as_raw_fd(), c.as_ptr(), libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO);
        }
        Some(v)
    }
}

/// Recoge los avisos y dice qué archivos de los que interesan han cambiado, cada uno una vez.
fn han_cambiado(v: &OwnedFd) -> Vec<String> {
    let mut b = [0u8; 4096];
    let mut cuales: Vec<String> = Vec::new();
    loop {
        // SAFETY: se lee en un hueco propio, con su medida.
        let n = unsafe { libc::read(v.as_raw_fd(), b.as_mut_ptr().cast(), b.len()) };
        if n <= 0 {
            return cuales;
        }
        // Cada nombre viene relleno de ceros.
        for p in b[..n as usize].split(|c| *c == 0) {
            let cual = tema::ARCHIVOS.iter().chain(&saber::ARCHIVOS).find(|a| a.as_bytes() == p);
            cuales.extend(cual.filter(|c| !cuales.iter().any(|v| v == *c)).map(|c| (*c).to_owned()));
        }
    }
}

/// Los píxeles de verdad por cada uno del escritorio, también con escala fraccionaria o girado.
fn escala(info: Option<&OutputInfo>) -> f32 {
    let Some(info) = info else { return 1.0 };
    let modo = info.modes.iter().find(|m| m.current).map(|m| m.dimensions);
    if let (Some((a, b)), Some((x, y))) = (modo, info.logical_size)
        && a > 0
        && x > 0
        && y > 0
    {
        // Girado o no, el lado largo es el largo.
        return a.max(b) as f32 / x.max(y) as f32;
    }
    info.scale_factor.max(1) as f32
}

fn colocar(capa: &LayerSurface, hueco: Hueco) {
    let (ancho, alto, sitio, bajo) = match hueco {
        Hueco::Entero => return capa.set_anchor(Anchor::all()),
        Hueco::Caja(ancho, alto, sitio, bajo) => (ancho, alto, sitio, bajo),
        Hueco::Barra(m) => {
            capa.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
            capa.set_size(0, barra::ALTO as u32);
            return capa.set_margin(m, m, 0, m);
        }
        Hueco::En([x, y, ancho, alto]) => {
            capa.set_anchor(Anchor::TOP | Anchor::LEFT);
            capa.set_size(ancho.max(1) as u32, alto.max(1) as u32);
            return capa.set_margin(y, 0, 0, x);
        }
    };
    let vertical = if sitio.arriba { Anchor::TOP } else { Anchor::BOTTOM };
    capa.set_anchor(match sitio.lado {
        -1 => vertical | Anchor::LEFT,
        0 => vertical,
        _ => vertical | Anchor::RIGHT,
    });
    capa.set_size(ancho, alto);
    capa.set_margin(if sitio.arriba { bajo } else { 0 }, 0, 0, 0);
}

impl App {
    fn ahora(&self) -> f64 {
        self.inicio.elapsed().as_secs_f64()
    }

    fn conectar(&mut self, s: UnixStream) {
        let (Ok(oido), Ok(c)) = (s.try_clone(), Cliente::nuevo(s)) else { return };
        self.turno += 1;
        let quien = self.turno;
        self.clientes.insert(quien, c);
        let oir = move |_, _: &mut _, app: &mut Self| {
            Ok(if app.oir(quien) { PostAction::Continue } else { PostAction::Remove })
        };
        if self.bucle.insert_source(Generic::new(oido, Interest::READ, Mode::Level), oir).is_err() {
            self.clientes.remove(&quien);
        }
    }

    /// Lo que dice alguien conectado. `false`: ya se ha ido.
    fn oir(&mut self, quien: u64) -> bool {
        let Some(c) = self.clientes.get_mut(&quien) else { return false };
        let (lineas, fin) = c.leer();
        for l in lineas {
            let avisa = self.clientes.get(&quien).is_some_and(|c| c.avisa);
            if avisa {
                if (l.starts_with("{\"bar") && self.contar(&l)) || self.pedir(&l) {
                    continue;
                }
                if !self.notificar(&l, Some(quien)) && !self.avisar(&l, Some(quien)) {
                    eprintln!("irishell: no es un aviso ni una notificación: {l}");
                }
                continue;
            }
            let r = match Orden::leer(&l) {
                Some(Orden::Avisos) => {
                    if let Some(c) = self.clientes.get_mut(&quien) {
                        c.avisa = true;
                    }
                    self.informa = Some(quien);
                    self.avisa_en = f64::INFINITY;
                    self.saber.avisar(false);
                    self.barra.con_el();
                    let como = (self.manda, self.campana.callada());
                    self.contado = Some(como);
                    // Con esto quita la suya y cuenta cómo está todo.
                    format!("ok\n{{\"bar\": \"up\"}}\n{}\n", como_estan(como))
                }
                Some(o) => self.ordenar(o),
                None => "orden desconocida\n".into(),
            };
            if let Some(c) = self.clientes.get_mut(&quien) {
                c.decir(&r);
            }
        }
        if fin && self.clientes.remove(&quien).is_some() {
            let ahora = self.ahora();
            self.notas.perder(quien, ahora);
            if self.informa == Some(quien) {
                self.informa = None;
                self.avisa_en = ahora + RELEVO;
                self.barra.sin_el(ahora);
                self.saber.trabajos.de_quickshell(&Value::Null);
                self.poner_lo_que_se_sabe();
            }
            self.ensuciar(Papel::Notas);
        }
        !fin
    }

    /// Lo que pide Quickshell de lo que lleva esta. `false` si no es nada de eso.
    fn pedir(&mut self, crudo: &str) -> bool {
        let Ok(m) = serde_json::from_str::<Value>(crudo) else { return false };
        if let Some(si) = m["dnd"].as_bool() {
            if si != self.campana.callada() {
                self.campana.callar(si);
                self.poner_campana();
            }
            return true;
        }
        let Some(cual) = m["panel"].as_str().and_then(Cual::leer) else { return false };
        self.abrir_panel(cual, None, Some(true));
        true
    }

    /// Lo que se le cuenta a la barra. `false` si no era para ella.
    fn contar(&mut self, crudo: &str) -> bool {
        let ahora = self.ahora();
        let m: Value = serde_json::from_str(crudo).unwrap_or_default();
        let si = self.barra.llega(&m, ahora);
        if let Some(v) = m["bar"].get("jobs") {
            self.saber.trabajos.de_quickshell(v);
            self.poner_lo_que_se_sabe();
        }
        if si {
            self.ensuciar_barra();
        }
        si
    }

    /// Lo que ha pasado en Hyprland. `false`: se ha ido.
    fn sucesos(&mut self, mut s: &UnixStream, a_medias: &mut Vec<u8>) -> bool {
        let mut b = [0u8; 4096];
        let sigue = loop {
            match s.read(&mut b) {
                Ok(0) => break false,
                Ok(n) => a_medias.extend_from_slice(&b[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => break e.kind() == std::io::ErrorKind::WouldBlock,
            }
        };
        let hasta = a_medias.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
        let enteras: Vec<u8> = a_medias.drain(..hasta).collect();
        let cambios = String::from_utf8_lossy(&enteras);
        for l in cambios.lines() {
            // `openwindow>>dirección,espacio,clase,título`
            if let Some(clase) = l.strip_prefix("openwindow>>").and_then(|d| d.split(',').nth(2)) {
                self.lanzador.ventana_nueva(clase, &self.barra.datos.entradas, reloj::ms());
            }
        }
        let cambios: Vec<Cambio> = cambios.lines().map(|l| self.barra.datos.escritorio.suceso(l)).collect();
        if cambios.contains(&Cambio::Preguntar) {
            self.barra.preguntar(); // una vez, por muchos que sean
        }
        if self.saber.mirar(&self.barra.datos.escritorio) {
            self.poner_lo_que_se_sabe();
        }
        if cambios.iter().any(|c| *c != Cambio::Nada) {
            self.ensuciar_barra();
        }
        sigue
    }

    /// Lo que se ha pedido desde la barra.
    fn atender_barra(&mut self, ahora: f64) {
        for p in self.barra.pedidos() {
            match p {
                Pide::Decir(que) => {
                    self.pulsado_en_la_barra(&que);
                }
                Pide::Panel(cual, monitor) => {
                    if let Some(c) = Cual::leer(cual) {
                        self.abrir_panel(c, Some(monitor), None);
                    }
                }
                Pide::NoMolestar => self.no_molestar(),
                Pide::Hypr(lua, clasica) => _ = std::thread::spawn(move || hypr::hacer(&lua, &clasica)),
                Pide::Lanzar(mut o) => _ = self.lanzar(&mut o),
                Pide::Juego(cual, numero, pid) => {
                    let juegos = self.juegos.clone();
                    std::thread::spawn(move || {
                        let casa = std::env::var("HOME").unwrap_or_default();
                        let busca = format!("{casa}/.config/quickshell/bin/game-icon");
                        let o = Command::new(busca).args([numero, pid.to_string()]).stdin(Stdio::null()).output();
                        let foto = o.map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
                        _ = juegos.send((cual, foto));
                    });
                }
            }
        }
        for que in self.tarjetas.pedidos() {
            self.pulsado_en_la_barra(&que);
        }
        let abierta = self.tarjetas.abierta();
        let (chip, estorba) = (self.barra.cuelga(ahora), self.barra.globo().is_some());
        if self.tarjetas.tic(chip, estorba, &self.barra.datos, ahora) {
            self.repartir();
            self.ensuciar_tarjetas();
            if let (false, Some(b)) = (abierta, &self.bus) {
                b.otra_vez_suena(&self.saber.suenan);
            }
        }
        self.barra.con_tarjeta(self.tarjetas.abierta(), ahora);
        if self.globos.poner(self.barra.globo(), ahora) {
            self.repartir();
            self.ensuciar(Papel::Globo(true));
            self.ensuciar(Papel::Globo(false));
        }
        self.miniaturas.mirar(&self.globos.mira(false), &self.globos.mira(true), &self.qh, ahora);
        for f in self.barra.fotos().into_iter().chain(self.globos.fotos()) {
            self.iconos.pedir(&f, false);
        }
    }

    /// Lo que ha llegado de otro hilo.
    fn noticia(&mut self, n: Noticia) {
        let ahora = self.ahora();
        match n {
            Noticia::Dice(que, datos) => {
                if let Some((que, v)) = self.saber.dice(&que, &datos, &self.barra.datos.escritorio) {
                    if self.barra.sabe(que, &v, ahora) {
                        self.ensuciar_barra();
                    }
                    return;
                }
            }
            Noticia::Avisa(v) => {
                // Los últimos de antes de que llegara Quickshell, que ya los da él.
                if self.informa.is_none() && !self.avisar(&v.to_string(), None) {
                    eprintln!("irishell: watchles: eso no es un aviso: {v}");
                }
                return;
            }
            Noticia::Temas(v) => {
                let pasos = self.temas.llegan(v, ahora);
                if pasos.is_empty() {
                    eprintln!("irishell: el programa de temas no dice cuáles hay");
                }
                return pasos.into_iter().for_each(|(p, a)| self.pasar_de_tema(p, &a));
            }
            Noticia::Instala(van) => {
                let son = self.saber.trabajos.instala.map_or(self.saber.novedades.cuantas(), |i| i.1);
                self.saber.trabajos.instala = van.map(|n| (n, son));
                if van.is_none() {
                    self.saber.novedades.preguntar(); // ya no serán las mismas
                }
            }
        }
        self.poner_lo_que_se_sabe();
    }

    fn pasar_de_tema(&mut self, paso: i32, aviso: &Value) {
        self.avisar(&aviso.to_string(), None);
        if let Some(mut o) = self.temas.poner(paso) {
            self.lanzar(&mut o);
        }
    }

    fn poner_lo_que_se_sabe(&mut self) {
        let ahora = self.ahora();
        let mut cambia = false;
        for (que, v) in self.saber.cosas() {
            cambia |= self.barra.sabe(que, &v, ahora);
        }
        self.toca = ahora + self.saber.proximo(reloj::ms(), self.informa.is_none()).max(20.0) / 1000.0;
        if cambia {
            self.ensuciar_barra();
        }
    }

    /// Lo que cambia solo con el tiempo.
    fn atender_lo_que_se_sabe(&mut self, ahora: f64) {
        if ahora >= self.avisa_en {
            self.avisa_en = f64::INFINITY;
            self.saber.avisar(true);
        }
        if ahora < self.toca {
            return;
        }
        let (ya, sin_el) = (reloj::ms(), self.informa.is_none());
        if sin_el {
            for (aviso, pomodoro) in self.saber.trabajos.acaban(ya) {
                self.avisar(&aviso.to_string(), None);
                let cual = if pomodoro { "complete" } else { "alarm-clock-elapsed" };
                self.lanzar(Command::new("pw-play").arg(format!("/usr/share/sounds/freedesktop/stereo/{cual}.oga")));
            }
            if ya >= self.saber.novedades.toca() {
                self.saber.novedades.preguntar();
            }
        }
        self.poner_lo_que_se_sabe();
    }

    /// Lo que se hace al pulsar un chip o una tarjeta. A Quickshell solo se le pide lo que lleva él.
    fn pulsado_en_la_barra(&mut self, que: &Value) {
        let ahora = self.ahora();
        let con_el = self.informa.is_some();
        if self.saber.hacer(que, ahora) || self.saber.suenan.hacer(que, self.bus.as_ref()) {
            return self.poner_lo_que_se_sabe();
        }
        let clase = que["kind"].as_str().unwrap_or("");
        match (que["do"].as_str().unwrap_or(""), clase) {
            ("claude", _) => {
                if let Some(v) = self.saber.visitar(&self.barra.datos.escritorio) {
                    enfocar(v);
                }
            }
            ("job", "recorder") => self.saber.trabajos.parar_de_grabar(),
            ("job", "download") => {
                let carpeta = std::env::var_os("OSD_DOWNLOAD_DIR")
                    .map_or_else(|| saber::carpeta_de("DOWNLOAD", "Downloads"), Into::into);
                self.lanzar(Command::new("xdg-open").arg(carpeta));
            }
            ("job", "updates") => {
                let suya = self.barra.datos.escritorio.ventanas.iter().find(|v| v.clase == novedades::VENTANA);
                if let Some(v) = suya {
                    enfocar(v.direccion);
                }
            }
            ("updates", _) if !con_el => {
                if self.saber.trabajos.instala.is_none() {
                    novedades::instalar(self.saber.manda.clone());
                }
            }
            (cual, "timer") if !con_el => {
                let (clave, pasos) = (que["key"].as_str().unwrap_or(""), que["steps"].as_f64().unwrap_or(0.0));
                self.saber.trabajos.tocar(cual, clave, pasos, reloj::ms());
            }
            (cual, _) => {
                if cual == "panel" && con_el {
                    self.cerrar_panel(); // se abre uno de los suyos
                }
                self.decir_a_quickshell(que);
            }
        }
        self.poner_lo_que_se_sabe();
    }

    fn ensuciar_barra(&mut self) {
        self.ensuciar(Papel::Barra);
        self.ensuciar_tarjetas();
    }

    fn ensuciar_tarjetas(&mut self) {
        // Se cambian después de pintar: sin decir que ya toca, el bucle se dormiría hasta que las despertase otra cosa, y
        // en pausa eso es cuando la que se cierra ya ha acabado.
        for v in self.ventanas.iter_mut().filter(|v| matches!(v.papel, Papel::Tarjeta(_))) {
            (v.sucia, v.espera) = (true, Some(0.0));
        }
    }

    /// Lo que ocupa la barra, que a pantalla completa no se ve.
    fn barra(&self, monitor: &str) -> i32 {
        if hypr::llena(monitor) { 0 } else { 33 + if self.tema.pegada() { 0 } else { 4 } }
    }

    /// `false` si no habla de notificaciones.
    fn notificar(&mut self, crudo: &str, de: Option<u64>) -> bool {
        let Some(r) = Recado::leer(crudo, de) else { return false };
        let ahora = self.ahora();
        match r {
            Recado::Sale(n) => self.sale(*n),
            Recado::Cierra(id) => self.notas.cierra(de, id, ahora),
            Recado::Cara(id, cara) => {
                self.campana.cara(de, id, &cara, ahora);
                self.notas.cara(de, id, cara);
                self.ensuciar(Papel::Panel(Cual::Campana));
            }
        }
        self.ensuciar(Papel::Notas);
        true
    }

    /// Una notificación: se guarda, se dice en la campana y sale, salvo que no toque.
    fn sale(&mut self, n: Nota) {
        let ahora = self.ahora();
        let ajustes = &self.tema.ajustes["notifications"];
        let muda = !n.critica && esta_muda(ajustes, &n);
        let claude = n.conocida.is_some_and(Conocida::es_claude);
        if !n.repetida {
            if self.campana.llega(&n, muda, ahora) {
                let partes = [n.cruda.app.as_str(), n.titulo.as_str()];
                let partes: Vec<&str> = partes.into_iter().filter(|s| !s.is_empty()).collect();
                let (texto, icono) = match partes.join("  ·  ") {
                    _ if claude => ("Claude Code".into(), Some(LOGO_DE_CLAUDE.to_owned())),
                    s if s.is_empty() => ("Notificación".into(), n.icono.clone()),
                    s => (s, n.icono.clone()),
                };
                self.barra.dice_la_campana(texto, icono, claude, ahora);
            }
            if self.panel().is_some_and(|p| p.cual == Cual::Campana) {
                self.campana.leidas(ahora); // se está viendo llegar
            }
            self.poner_campana();
        }
        let monitor = self.enfocado();
        let ajustes = &self.tema.ajustes["notifications"];
        let tapa = || match ajustes["fullscreen"].as_str().unwrap_or("hide") {
            "show" => false,
            "critical" if n.critica => false,
            _ => monitor.as_ref().is_some_and(|m| hypr::llena(m)),
        };
        // De las de Claude Code ya sale un aviso.
        if claude || muda || (self.campana.callada() && !n.critica) || (!n.repetida && tapa()) {
            return self.contestar_a(n.de, &json!({"notif": n.id, "do": "expire"}));
        }
        self.notas.llega(n, &self.tema.ajustes["notifications"], monitor, ahora);
        if let Some(m) = &self.notas.monitor {
            self.sobre_las_notas = self.barra(m);
        }
        self.ensuciar(Papel::Notas);
    }

    /// Lo que pasa en D-Bus.
    fn del_bus(&mut self, s: Suceso) {
        let ahora = self.ahora();
        match s {
            Suceso::Nota(v) => self.sale(Nota::leer(&v, PROPIO)),
            Suceso::Cierra(id) => {
                self.notas.cierra(PROPIO, id, ahora);
                if let Some(b) = &self.bus {
                    b.cerrada(id, Porque::LaApp);
                }
                self.ensuciar(Papel::Notas);
            }
            Suceso::Manda(si) => {
                self.manda = si;
                self.contar_como_estan();
            }
            Suceso::Icono(i) => {
                if let (Some(quien), Some(b)) = (self.bandeja.llega(i), &self.bus) {
                    b.otra_vez(&quien);
                }
            }
            Suceso::SinIcono(quien) => self.bandeja.se_va(&quien),
            Suceso::Vacia => self.bandeja.vaciar(),
            Suceso::Lista(v) => self.bandeja.lista(v),
            Suceso::Menu(quien, v) => self.bandeja.menu(&quien, v),
            Suceso::MenuViejo(cual) => self.bandeja.menu_viejo(&cual),
            Suceso::Suena(e) => {
                let quien = e.quien.clone();
                if let (true, Some(b)) = (self.saber.suenan.llega(e), &self.bus) {
                    b.preguntar_luego(quien);
                }
                return self.poner_lo_que_se_sabe();
            }
            Suceso::Calla(quien) => {
                self.saber.suenan.se_va(&quien);
                return self.poner_lo_que_se_sabe();
            }
        }
        if self.barra.sabe("tray", &self.bandeja.hay().into(), ahora) {
            self.ensuciar_barra();
        }
        for f in self.bandeja.fotos() {
            self.iconos.pedir(f, false);
        }
        self.ensuciar(Papel::Panel(Cual::Bandeja));
    }

    /// Cómo está la campana, para la barra, el panel y Quickshell.
    fn poner_campana(&mut self) {
        let v = json!({"unread": self.campana.sin_leer, "dnd": self.campana.callada()});
        if self.barra.sabe("bell", &v, self.ahora()) {
            self.ensuciar_barra();
        }
        self.ensuciar(Papel::Panel(Cual::Campana));
        self.contar_como_estan();
    }

    fn contar_como_estan(&mut self) {
        let como = (self.manda, self.campana.callada());
        if self.informa.is_some() && self.contado.replace(como) != Some(como) {
            self.decir_a_quickshell(&como_estan(como));
        }
    }

    fn decir_a_quickshell(&mut self, que: &Value) {
        if let Some(c) = self.informa.and_then(|i| self.clientes.get_mut(&i)) {
            c.decir(&format!("{que}\n"));
        }
    }

    fn no_molestar(&mut self) {
        let si = !self.campana.callada();
        self.campana.callar(si);
        self.poner_campana();
        if self.informa.is_some() {
            return; // lo dice él
        }
        let [r, g, b, _] = mezcla(self.tema.ahora(self.ahora()).tenue, CLARO, 0.4).to_array();
        let (icono, texto, sub) = if si {
            ("\u{f009b}", "No molestar activado", "Las notificaciones se guardan sin avisar")
        } else {
            ("\u{f009a}", "No molestar desactivado", "Las notificaciones vuelven a avisar")
        };
        let v = json!({"id": "dnd", "source": "dnd", "style": "toggle", "tint": format!("#{r:02x}{g:02x}{b:02x}"),
            "muted": !si, "icon": icono, "text": texto, "subtitle": sub, "timeout": 1500});
        self.avisar(&v.to_string(), None);
    }

    /// Silencia una app o una conversación, o deja de hacerlo. Los ajustes los escribe Quickshell, si está.
    fn callar(&mut self, clave: &str, nombre: &str, si: bool) {
        if self.informa.is_some() {
            let que = json!({"notif": 0, "do": "mute", "key": clave, "name": nombre, "on": si});
            return self.decir_a_quickshell(&que);
        }
        let mut todos = self.tema.ajustes.clone();
        let callados = todos["notifications"]["muted"].as_array().into_iter().flatten();
        let mut v: Vec<Value> = callados.filter(|m| m["key"] != clave).cloned().collect();
        if si {
            v.push(json!({"key": clave, "name": nombre}));
        }
        if !todos.is_object() {
            return; // no se han podido leer: mejor no pisarlos
        }
        todos["notifications"]["muted"] = v.into();
        if let Ok(s) = serde_json::to_string_pretty(&todos) {
            campana::escribir(&tema::carpetas()[1].join("osd-settings.json"), &s);
        }
    }

    /// Lo que se ha hecho con una notificación, a quien la mandó.
    fn contestar_a(&mut self, de: Option<u64>, que: &Value) {
        if de != PROPIO {
            if let Some(c) = de.and_then(|de| self.clientes.get_mut(&de)) {
                c.decir(&format!("{que}\n"));
            }
            return;
        }
        // Las que vuelven más tarde ya no son de ninguna app.
        let (Some(b), Some(id @ 1..)) = (&self.bus, que["notif"].as_u64()) else { return };
        match que["do"].as_str().unwrap_or("") {
            "expire" => b.cerrada(id, Porque::Tiempo),
            "dismiss" => b.cerrada(id, Porque::Quitada),
            "reply" => b.responder(id, que["text"].as_str().unwrap_or("")),
            "action" => {
                let cual = que["action"].as_str().unwrap_or("");
                b.accion(id, cual);
                // Un chat va él solo a la conversación, pero Hyprland no le deja ponerse delante.
                let suya = self.campana.guardadas.iter().map(|g| &g.nota).find(|n| n.id == id && n.de == de);
                let suya = suya.filter(|n| n.es_chat() && cual == "default");
                if let Some(v) = suya.and_then(|n| lista::ventana(&self.barra.datos.escritorio, n)) {
                    enfocar(v.direccion);
                }
            }
            _ => {}
        }
    }

    // ---- los paneles

    fn panel(&self) -> Option<&Panel> {
        self.paneles.iter().find(|p| !p.fuera)
    }

    /// `quiere`: abrirlo, cerrarlo o, sin decir cuál, lo contrario de como esté.
    fn abrir_panel(&mut self, cual: Cual, monitor: Option<String>, quiere: Option<bool>) {
        let Some(monitor) = monitor.or_else(|| self.enfocado()) else { return };
        let esta = self.panel().is_some_and(|p| p.cual == cual && p.monitor == monitor);
        if quiere == Some(esta) {
            return;
        }
        self.cerrar_panel();
        if esta || quiere == Some(false) {
            return;
        }
        let ahora = self.ahora();
        let (bajo, sobre) = match self.barra(&monitor) {
            0 => (0, 12.0), // la tapa lo que hay a pantalla completa
            b => (b, 6.0),
        };
        // Si aún se estaba yendo, sigue desde donde iba.
        let iba = self.paneles.iter().find(|p| p.cual == cual && p.monitor == monitor);
        let mut sale = Paso::fijo(iba.map_or(0.0, |p| p.sale.en(ahora)));
        sale.ir(1.0, ahora, SALE, Curva::Pronto);
        self.paneles.retain(|p| p.cual != cual);
        let centro = self.barra.centro(cual.nombre(), &monitor).unwrap_or(f32::INFINITY);
        match cual {
            Cual::Campana => {
                self.lista.empezar();
                self.campana.leidas(self.ahora());
                self.poner_campana();
            }
            Cual::Bandeja => self.bandeja.empezar(),
        }
        self.barra.datos.mio = Some((monitor.clone(), cual.nombre()));
        self.paneles.push(Panel { cual, monitor, bajo, sobre, centro, sale, fuera: false });
        self.ensuciar_barra();
    }

    fn cerrar_panel(&mut self) {
        let ahora = self.ahora();
        let Some(p) = self.paneles.iter_mut().find(|p| !p.fuera) else { return };
        p.fuera = true;
        p.sale.ir(0.0, ahora, SE_VA, Curva::Entrar);
        let papel = Papel::Panel(p.cual);
        self.ensuciar(papel);
        if let Some(a) = self.agarre.take() {
            a.destroy();
        }
        self.barra.datos.mio = None;
        self.ensuciar_barra();
    }

    /// Con el panel ya en la pantalla, lo que se pulse fuera de él y de la barra lo cierra.
    fn agarrar(&mut self) {
        let (Some(p), None, Some(de)) = (self.panel(), &self.agarre, &self.agarres) else { return };
        let es = |v: &&Ventana| v.papel == Papel::Panel(p.cual) && v.monitor == p.monitor && v.esperando_cuadro;
        let suya = self.ventanas.iter().find(es);
        let Some(suya) = suya else { return };
        let a = de.create_grab(&self.qh, ());
        a.add_surface(suya.capa.wl_surface());
        for v in self.ventanas.iter().filter(|v| v.papel == Papel::Barra) {
            a.add_surface(v.capa.wl_surface());
        }
        a.commit();
        self.agarre = Some(a);
    }

    /// Lo que se ha pulsado en el panel.
    fn atender_panel(&mut self) {
        for h in self.lista.haz() {
            match h {
                lista::Haz::Foco(v) => enfocar(v),
                lista::Haz::Abrir(id) => {
                    if let Some(mut o) = self.barra.datos.entradas.de(&id).and_then(|e| e.abrir()) {
                        self.lanzar(&mut o);
                    }
                }
                lista::Haz::Callar(clave, nombre, si) => self.callar(&clave, &nombre, si),
                lista::Haz::NoMolestar => self.no_molestar(),
                lista::Haz::Cerrar => self.cerrar_panel(),
            }
        }
        for h in self.bandeja.haz() {
            match (h, &self.bus) {
                (bandeja::Haz::Cerrar, _) => self.cerrar_panel(),
                (bandeja::Haz::Activar(quien, medio), Some(b)) => b.activar(&quien, medio),
                (bandeja::Haz::Menu(quien, sitio, dentro), Some(b)) => b.pedir_menu(&quien, &sitio, dentro),
                (bandeja::Haz::Elegir(quien, sitio, cual), Some(b)) => b.elegir(&quien, &sitio, cual),
                (_, None) => {}
            }
        }
        for f in &self.lista.fotos {
            self.caras.pedir(f, false);
        }
        if std::mem::take(&mut self.lista.pega) {
            self.pegar();
        }
    }

    fn abrir_portapapeles(&mut self) {
        let Some(monitor) = self.enfocado() else { return };
        if self.barra.datos.entradas.vieja() {
            self.barra.datos.entradas.releer();
        }
        self.cerrar_panel();
        self.energia.cerrar();
        self.lanzador.cerrar();
        self.ajustes.cerrar();
        let e = &self.barra.datos.escritorio;
        let delante = e.enfocada();
        let terminal = e.ventanas.iter().any(|v| v.direccion == delante && lanzador::es_terminal(&v.clase));
        let ahora = self.ahora();
        self.portapapeles.abrir(monitor, ahora, terminal, self.historial.clone());
        self.ensuciar(Papel::Portapapeles);
    }

    fn del_historial(&mut self, r: portapapeles::Recado) {
        match r {
            // Con Quickshell en marcha, de dónde vino cada cosa lo apunta él.
            portapapeles::Recado::Nuevas(clase, ids) => {
                self.portapapeles.nuevas(&clase, &ids, self.informa.is_none(), reloj::ms());
            }
            r => {
                self.portapapeles.llega(r);
                self.ensuciar(Papel::Portapapeles);
            }
        }
    }

    /// Lo que se ha elegido en el portapapeles, y lo que necesita de fuera.
    fn atender_portapapeles(&mut self) {
        for f in std::mem::take(&mut self.portapapeles.miniaturas) {
            self.copiadas.pedir(&f, false);
        }
        for f in std::mem::take(&mut self.portapapeles.iconos) {
            self.sellos.pedir(&f, false);
        }
        if let Some((vez, id)) = self.portapapeles.por_leer() {
            portapapeles::pedir_entero(vez, id, self.historial.clone());
        }
        if let Some(id) = self.portapapeles.por_fijar() {
            portapapeles::pedir_para_fijar(id, self.historial.clone());
        }
        if std::mem::take(&mut self.portapapeles.pega) {
            self.pegar();
        }
        for h in self.portapapeles.haz() {
            // En las pruebas se apunta, pero no se hace.
            if self.en_seco {
                self.portapapeles.hecho(&h);
            } else {
                portapapeles::hacer(h, self.portapapeles.terminal);
            }
        }
    }

    fn abrir_ajustes(&mut self) {
        let Some(monitor) = self.enfocado() else { return };
        if self.barra.datos.entradas.vieja() {
            self.barra.datos.entradas.releer();
        }
        self.cerrar_panel();
        self.energia.cerrar();
        self.lanzador.cerrar();
        self.portapapeles.cerrar();
        let ahora = self.ahora();
        self.ajustes.abrir(monitor, ahora);
        self.ensuciar(Papel::Ajustes);
    }

    /// Lo que se ha tocado en los ajustes.
    fn atender_ajustes(&mut self) {
        for f in std::mem::take(&mut self.ajustes.iconos) {
            self.sellos.pedir(&f, false);
        }
        for h in self.ajustes.haz() {
            match h {
                ajustes::Haz::Poner(ruta, v) => self.cambiar_ajustes(&ruta, v),
                ajustes::Haz::Probar(f) => _ = self.avisar(&ajustes::muestra(&f).to_string(), None),
                ajustes::Haz::Tema(paso) => _ = self.ordenar(Orden::Tema(paso)),
                ajustes::Haz::Sonar(clave) => self.callar(&clave, "", false),
                ajustes::Haz::NoMolestar => self.no_molestar(),
                ajustes::Haz::Horario(puesto, de, a) => {
                    self.campana.poner_horario(puesto, de, a);
                    self.poner_campana();
                }
                ajustes::Haz::Quickshell => {
                    if !self.en_seco {
                        self.lanzar(
                            Command::new("qs").args(["ipc", "call", "settings", "open", ""]).stderr(Stdio::null()),
                        );
                    }
                }
            }
            self.ensuciar(Papel::Ajustes);
        }
    }

    /// Cambia algo de `osd-settings.json` sin tocar lo demás, y vale ya, sin esperar a que se vea escrito.
    fn cambiar_ajustes(&mut self, ruta: &[String], v: Option<Value>) {
        let donde = tema::carpetas()[1].join("osd-settings.json");
        // Si no se entiende lo que hay, no se toca.
        let todos = match std::fs::read_to_string(&donde) {
            Ok(s) => serde_json::from_str::<Value>(&s).ok().filter(Value::is_object),
            Err(e) => (e.kind() == std::io::ErrorKind::NotFound).then(|| json!({})),
        };
        let Some(mut todos) = todos else { return eprintln!("irishell: {} no se entiende", donde.display()) };
        ajustes::cambiar(&mut todos, ruta, v);
        campana::escribir(&donde, &format!("{todos:#}\n"));
        self.tema.ajustes = todos;
        self.barra.datos.ajustes = self.tema.ajustes.clone();
        self.ventanas.iter_mut().for_each(|v| v.sucia = true);
    }

    fn abrir_lanzador(&mut self) {
        let Some(monitor) = self.enfocado() else { return };
        if self.barra.datos.entradas.vieja() {
            self.barra.datos.entradas.releer();
        }
        self.cerrar_panel();
        self.energia.cerrar();
        self.portapapeles.cerrar();
        self.ajustes.cerrar();
        let ahora = self.ahora();
        let fijadas: Vec<String> = self.barra.datos.accesos().into_iter().map(|a| a.0).collect();
        let con = lanzador::Con {
            entradas: &self.barra.datos.entradas,
            escritorio: &self.barra.datos.escritorio,
            fijadas: &fijadas,
            quickshell: self.informa.is_some(),
            ya: reloj::ms(),
        };
        self.lanzador.abrir(monitor, ahora, self.encontrados.clone(), &con);
        self.ensuciar(Papel::Lanzador);
    }

    /// Lo que se ha elegido en el lanzador, y lo que necesita de fuera.
    fn atender_lanzador(&mut self) {
        if let Some(cuenta) = self.lanzador.por_calcular() {
            let manda = self.cuentas.clone();
            std::thread::spawn(move || {
                let r = lanzador::calcular(&cuenta);
                _ = manda.send((cuenta, r));
            });
        }
        for f in std::mem::take(&mut self.lanzador.fotos) {
            self.sellos.pedir(&f, false);
        }
        for f in std::mem::take(&mut self.lanzador.fotos_grandes) {
            self.grandes.pedir(&f, false);
        }
        if let Some(pide) = self.lanzador.por_ver() {
            let manda = self.vistas.clone();
            std::thread::spawn(move || _ = manda.send(lanzador::mirar(pide)));
        }
        if std::mem::take(&mut self.lanzador.pega) {
            self.pegar();
        }
        for h in self.lanzador.haz() {
            if h == lanzador::Haz::Cerrar {
                self.lanzador.cerrar();
                continue;
            }
            // En las pruebas se apunta, pero no se hace.
            if self.en_seco {
                self.lanzador.hecho(&h);
                continue;
            }
            match h {
                lanzador::Haz::Correr(orden, carpeta) => {
                    let Some((que, con)) = orden.split_first() else { continue };
                    let mut o = Command::new(que);
                    o.args(con);
                    if !carpeta.is_empty() {
                        o.current_dir(carpeta);
                    }
                    self.lanzar(&mut o);
                }
                lanzador::Haz::Enfocar(v) => enfocar(v),
                lanzador::Haz::Temporizador { segundos, rotulo, pomodoro } => {
                    if self.informa.is_some() {
                        let (que, mas) = match pomodoro {
                            true => ("pomodoro", vec![]),
                            false => ("add", vec![segundos.to_string(), rotulo]),
                        };
                        self.lanzar(Command::new("qs").args(["ipc", "call", "timer", que]).args(mas));
                    } else {
                        self.saber.trabajos.poner(segundos as f64 * 1000.0, &rotulo, pomodoro, reloj::ms());
                        self.poner_lo_que_se_sabe();
                    }
                }
                lanzador::Haz::Fijar(id) => self.fijar(&id),
                lanzador::Haz::Cerrar => {}
            }
        }
    }

    /// Pone una app en la barra, o la quita. La barra lo lee de los ajustes, como lo demás.
    fn fijar(&mut self, id: &str) {
        let mut accesos = self.barra.datos.accesos();
        match accesos.iter().position(|a| a.0 == id) {
            Some(i) => _ = accesos.remove(i),
            None => {
                let Some(e) = self.barra.datos.entradas.de(id) else { return };
                let clase = if e.clase.is_empty() { id.rsplit('.').next().unwrap_or(id) } else { &e.clase };
                accesos.push((id.to_owned(), e.nombre.clone(), vec![clase.to_lowercase()]));
            }
        }
        let v: Vec<Value> = accesos.iter().map(|a| json!({"id": a.0, "name": a.1, "classes": a.2})).collect();
        self.cambiar_ajustes(&["bar".to_owned(), "dock".to_owned()], Some(v.into()));
    }

    /// El portapapeles, que lo lee otro programa.
    fn pegar(&self) {
        let pegado = self.pegado.clone();
        std::thread::spawn(move || {
            let o = Command::new("wl-paste").args(["-n", "-t", "text"]).stdin(Stdio::null()).output();
            if let Ok(o) = o {
                _ = pegado.send(String::from_utf8_lossy(&o.stdout).chars().take(4000).collect());
            }
        });
    }

    /// Cuenta lo que se ha hecho con las notificaciones a quien las mandó.
    fn contestar(&mut self) {
        for (de, que) in self.notas.vueltas() {
            if que["do"] == "mute" {
                self.callar(que["key"].as_str().unwrap_or(""), que["name"].as_str().unwrap_or(""), true);
            } else {
                self.contestar_a(de, &que);
            }
        }
        if std::mem::take(&mut self.notas.pega) {
            self.pegar();
        }
    }

    /// `false` si no se entiende.
    fn avisar(&mut self, crudo: &str, de: Option<u64>) -> bool {
        let Some(a) = Aviso::leer(crudo, de) else { return false };
        if a.id.as_deref() == Some("theme") && a.fuente == "theme" && self.temas.pasando(self.ahora()) {
            return true; // ya se dice cuál al pulsar
        }
        // En el que ya se ve, o donde se esté.
        let Some(monitor) = self.carta.monitor.clone().or_else(|| self.enfocado()) else { return true };
        if let Some(a) = a.resolver(&self.tema.ajustes, || hypr::llena(&monitor)) {
            if a.sitio.arriba {
                self.bajo_la_barra = self.barra(&monitor);
            }
            let ahora = self.ahora();
            if self.carta.llega(a, || Some(monitor), ahora) {
                self.ensuciar(Papel::Aviso);
            }
        }
        true
    }

    /// Han pulsado un aviso: lo hace quien lo mandó. Los de aquí abren lo que enseñan.
    fn pulsado(&mut self, a: Aviso) {
        let v: Value = serde_json::from_str(&a.crudo).unwrap_or_default();
        let de = a.de.filter(|_| !aviso::se_edita(&v));
        if let Some(c) = de.and_then(|de| self.clientes.get_mut(&de)) {
            c.decir(&format!("{}\n", a.crudo));
        } else if let Some((programa, con)) = aviso::abre(&v) {
            let mut o = match programa {
                // La galería de fondos es la que digan los ajustes; sin ninguna, se abre la imagen.
                aviso::GALERIA => match temas::orden(&self.tema.ajustes, "gallery") {
                    Some(galeria) => {
                        let mut o = Command::new(galeria);
                        o.args(con);
                        o
                    }
                    None => {
                        let mut o = Command::new("xdg-open");
                        o.args(con.last());
                        o
                    }
                },
                _ => {
                    let mut o = Command::new(saber::programa(programa));
                    o.args(con);
                    o
                }
            };
            self.lanzar(&mut o);
        }
    }

    fn ensuciar(&mut self, papel: Papel) {
        self.ventanas.iter_mut().filter(|v| v.papel == papel).for_each(|v| v.sucia = true);
    }

    fn ordenar(&mut self, o: Orden) -> String {
        let ahora = self.ahora();
        match o {
            Orden::Energia(quiere) => {
                if quiere.unwrap_or(!self.energia.abierta()) {
                    let Some(monitor) = self.enfocado() else { return "no hay ningún monitor\n".into() };
                    self.lanzador.cerrar();
                    self.ajustes.cerrar();
                    self.portapapeles.cerrar();
                    self.energia.abrir(monitor, ahora);
                } else {
                    self.energia.cerrar();
                }
                self.ventanas.iter_mut().for_each(|v| v.sucia = true);
            }
            Orden::Lanzador(quiere) => {
                if quiere.unwrap_or(!self.lanzador.abierto()) {
                    if !self.lanzador.abierto() {
                        self.abrir_lanzador();
                    }
                } else {
                    self.lanzador.cerrar();
                }
            }
            Orden::Ajustes(quiere, seccion) => {
                if quiere.unwrap_or(!self.ajustes.abierto()) {
                    if !self.ajustes.abierto() {
                        self.abrir_ajustes();
                    }
                    if let Some(s) = seccion {
                        self.ajustes.ir(s);
                    }
                } else {
                    self.ajustes.cerrar();
                }
                self.ensuciar(Papel::Ajustes);
            }
            Orden::Portapapeles(quiere) => {
                if quiere.unwrap_or(!self.portapapeles.abierto()) {
                    if !self.portapapeles.abierto() {
                        self.abrir_portapapeles();
                    }
                } else {
                    self.portapapeles.cerrar();
                }
                self.ensuciar(Papel::Portapapeles);
            }
            Orden::Captura(que) => {
                // Las capturas son cosa de `irishot`: aquí solo se le llama.
                let mut o = Command::new(saber::programa("irishot"));
                o.args(que).args(self.en_seco.then_some("--dry"));
                if !self.lanzar(&mut o) {
                    return "no se ha podido abrir irishot\n".into();
                }
            }
            Orden::Aviso(ev) => {
                if !self.avisar(&ev, None) {
                    return "eso no es un aviso: le falta «text»\n".into();
                }
            }
            Orden::Nota(n) => {
                if !self.notificar(&format!("{{\"notif\": {n}}}"), None) {
                    return "eso no es una notificación\n".into();
                }
            }
            Orden::Tema(paso) => {
                let Some(motor) = temas::orden(&self.tema.ajustes, "themes") else {
                    return "no hay programa de temas: se pone en `commands.themes`, en ~/.config/osd-settings.json\n"
                        .into();
                };
                if let Some(a) = self.temas.pasar(paso, motor, &self.saber.manda, ahora) {
                    self.pasar_de_tema(paso, &a);
                }
            }
            Orden::Avisos => {}
            Orden::Panel(cual, quiere) => match Cual::leer(cual) {
                Some(c) => self.abrir_panel(c, None, quiere),
                None => return "no hay ningún panel que se llame así\n".into(),
            },
            Orden::Estado => {
                let abiertas: Vec<String> =
                    self.ventanas.iter().map(|v| format!("{:?}@{}", v.papel, v.monitor)).collect();
                let cuadros: serde_json::Map<_, _> =
                    self.ventanas.iter().map(|v| (format!("{:?}@{}", v.papel, v.monitor), v.cuadros.into())).collect();
                let osd = serde_json::json!({
                    "text": self.carta.cola.actual.as_ref().filter(|_| self.carta.cola.puesto).map(|a| &a.texto),
                    "waiting": self.carta.cola.cuantos(), "monitor": self.carta.monitor
                });
                let v = serde_json::json!({
                    "power": self.energia.estado(), "launcher": self.lanzador.estado(), "clipboard": self.portapapeles.estado(), "settings": self.ajustes.estado(), "osd": osd, "notifications": self.notas.estado(),
                    "bell": self.campana.estado(), "tray": self.bandeja.estado(), "owner": self.manda,
                    "panel": self.panel().map(|p| [p.cual.nombre(), &p.monitor]), "bar": self.barra.estado(), "cards": self.tarjetas.estado(), "windows": abiertas, "frames": cuadros, "time": ahora, "last": self.ultima, "dry": self.en_seco
                });
                return format!("{v}\n");
            }
            Orden::Salir => self.fin = true,
        }
        "ok\n".into()
    }

    fn salida(&self, monitor: &str) -> Option<(wl_output::WlOutput, OutputInfo)> {
        self.salidas.outputs().find_map(|o| {
            let i = self.salidas.info(&o).filter(|i| i.name.as_deref() == Some(monitor))?;
            Some((o, i))
        })
    }

    fn enfocado(&self) -> Option<String> {
        hypr::enfocado()
            .filter(|m| self.salida(m).is_some())
            .or_else(|| self.salidas.outputs().find_map(|o| self.salidas.info(&o)?.name))
    }

    /// Lo que separa a lo que sale por la derecha del borde de la pantalla.
    fn lado(&self) -> f32 {
        if self.tema.pegada() { 12.0 } else { 4.0 }
    }

    fn deseos(&self) -> Vec<Deseo> {
        let mut v = Vec::new();
        let nombres = self.salidas.outputs().filter_map(|o| self.salidas.info(&o)?.name);
        v.extend(nombres.filter(|_| self.barra.puesta()).map(|monitor| Deseo {
            papel: Papel::Barra,
            monitor,
            espacio: "bar",
            hueco: Hueco::Barra(self.barra.margen()),
            atiende: Atiende::Pulsa,
            liso: false,
        }));
        for p in &self.globos.puestos {
            let ancho = self.salida(&p.globo.monitor).and_then(|s| s.1.logical_size).map_or(1920, |l| l.0);
            v.push(Deseo {
                papel: Papel::Globo(p.par),
                monitor: p.globo.monitor.clone(),
                espacio: "bar-pop",
                hueco: Hueco::En(p.sitio(ancho as f32, self.barra.margen() as f32)),
                atiende: Atiende::Nada,
                liso: false,
            });
        }
        for p in &self.tarjetas.puestas {
            let ancho = self.salida(&p.monitor).and_then(|s| s.1.logical_size).map_or(1920, |l| l.0);
            v.push(Deseo {
                papel: Papel::Tarjeta(p.cosa),
                monitor: p.monitor.clone(),
                espacio: "bar-pop",
                hueco: Hueco::En(p.sitio(ancho as f32, self.barra.margen() as f32)),
                atiende: Atiende::Raton(p.atiende()),
                liso: false,
            });
        }
        for p in &self.paneles {
            let (largo, mide) = self.salida(&p.monitor).and_then(|s| s.1.logical_size).unwrap_or((1920, 1080));
            let mide = mide as f32;
            let (sitio, ancho, alto) = match p.cual {
                Cual::Campana => (self.lista.sitio, lista::ANCHO, mide * lista::PARTE + lista::FUERA),
                Cual::Bandeja => (self.bandeja.sitio, bandeja::ANCHO, mide * 0.8),
            };
            let alto = (alto + p.sobre).min(mide - p.bajo as f32) as i32;
            let r = sitio.unwrap_or(Rect::ZERO).translate(vec2(0.0, p.sobre));
            let x = (p.centro - ancho / 2.0).min(largo as f32 - self.lado() - ancho).max(self.lado()) as i32;
            v.push(Deseo {
                papel: Papel::Panel(p.cual),
                monitor: p.monitor.clone(),
                espacio: "bar-pop",
                hueco: Hueco::En([x, p.bajo, ancho as i32, alto]),
                atiende: if p.fuera {
                    Atiende::Nada
                } else {
                    Atiende::Panel([r.left(), r.top(), r.width(), r.height()].map(|n| n as i32))
                },
                liso: false,
            });
        }
        if let Some(monitor) = &self.energia.monitor {
            v.push(Deseo {
                papel: Papel::Telon,
                monitor: monitor.clone(),
                espacio: "irishell-telon",
                hueco: Hueco::Entero,
                atiende: Atiende::Nada,
                liso: true,
            });
        }
        if let Some(monitor) = self.energia.monitor.as_ref().filter(|_| self.energia.con_tarjetas()) {
            v.push(Deseo {
                papel: Papel::Energia,
                monitor: monitor.clone(),
                espacio: "irishell-energia",
                hueco: Hueco::Entero,
                atiende: if self.energia.abierta() { Atiende::Todo } else { Atiende::Nada },
                liso: false,
            });
        }
        if let Some(monitor) = &self.lanzador.monitor {
            v.push(Deseo {
                papel: Papel::Lanzador,
                monitor: monitor.clone(),
                espacio: "launcher",
                hueco: Hueco::Entero,
                atiende: if self.lanzador.abierto() { Atiende::Todo } else { Atiende::Nada },
                liso: false,
            });
        }
        if let Some(monitor) = &self.portapapeles.monitor {
            v.push(Deseo {
                papel: Papel::Portapapeles,
                monitor: monitor.clone(),
                espacio: "irishell-portapapeles",
                hueco: Hueco::Entero,
                atiende: if self.portapapeles.abierto() { Atiende::Todo } else { Atiende::Nada },
                liso: false,
            });
        }
        if let Some(monitor) = &self.ajustes.monitor {
            v.push(Deseo {
                papel: Papel::Ajustes,
                monitor: monitor.clone(),
                espacio: "irishell-ajustes",
                hueco: Hueco::Entero,
                atiende: if self.ajustes.abierto() { Atiende::Todo } else { Atiende::Nada },
                liso: false,
            });
        }
        if let Some(monitor) = &self.carta.monitor {
            let pulsable = self.carta.pulsable.map(|r| Rect::from_min_max(r.min.floor(), r.max.ceil()));
            let [ancho, alto] = [carta::ANCHO, carta::ALTO];
            v.push(Deseo {
                papel: Papel::Aviso,
                monitor: monitor.clone(),
                espacio: "osd-popup",
                hueco: Hueco::Caja(ancho, alto, self.carta.sitio(), self.bajo_la_barra),
                atiende: pulsable.map_or(Atiende::Nada, |r| {
                    Atiende::Raton([r.left(), r.top(), r.width(), r.height()].map(|n| n as i32))
                }),
                liso: false,
            });
        }
        if let Some(monitor) = &self.notas.monitor {
            // Hasta que no se pinta la primera no se sabe dónde está.
            let r = self.notas.pulsable().unwrap_or(Rect::ZERO);
            let r = [r.left(), r.top(), r.width(), r.height()].map(|n| n as i32);
            v.push(Deseo {
                papel: Papel::Notas,
                monitor: monitor.clone(),
                espacio: "osd",
                hueco: Hueco::Caja(
                    notas::ANCHO,
                    notas::ALTO,
                    Sitio { arriba: true, lado: 1 },
                    self.sobre_las_notas + notas::SOBRE,
                ),
                atiende: if self.notas.escribe() { Atiende::Escribe(r) } else { Atiende::Raton(r) },
                liso: false,
            });
        }
        v
    }

    fn proximo(&self) -> f64 {
        let piezas = self.energia.proximo().min(self.carta.proximo()).min(self.notas.proximo());
        let piezas = piezas
            .min(self.barra.proximo())
            .min(self.globos.proximo())
            .min(self.tarjetas.proximo())
            .min(self.toca)
            .min(self.avisa_en);
        let piezas = piezas.min(self.miniaturas.proximo()).min(self.campana.proximo(self.ahora()));
        let piezas = self.paneles.iter().filter(|p| p.fuera).map(|p| p.sale.fin()).fold(piezas, f64::min);
        // Con un cuadro en camino no se puede pintar otro: su aviso despierta el bucle.
        let ventanas = self.ventanas.iter().filter(|v| !v.esperando_cuadro && v.lienzo.is_some());
        ventanas.filter_map(|v| v.espera).fold(piezas, f64::min)
    }

    /// Lo que toca hacer ahora, haya llegado algo o no.
    fn seguir(&mut self) {
        let ahora = self.ahora();
        if self.energia.monitor.as_ref().is_some_and(|m| self.salida(m).is_none()) {
            self.energia.cerrar(); // se ha quitado el monitor
        }
        if self.lanzador.monitor.as_ref().is_some_and(|m| self.salida(m).is_none()) {
            self.lanzador.soltar();
        }
        if self.portapapeles.monitor.as_ref().is_some_and(|m| self.salida(m).is_none()) {
            self.portapapeles.soltar();
        }
        if self.ajustes.monitor.as_ref().is_some_and(|m| self.salida(m).is_none()) {
            self.ajustes.soltar();
        }
        // Al cerrarse no se queda con nada de lo copiado.
        if self.portapapeles.monitor.is_none() {
            self.copiadas.vaciar();
        }
        if self.carta.monitor.as_ref().is_some_and(|m| self.salida(m).is_none()) {
            self.carta.perder();
        }
        let hacer = self.energia.tic(ahora);
        if self.carta.tic(ahora) {
            self.ensuciar(Papel::Aviso);
        }
        if self.notas.monitor.as_ref().is_some_and(|m| self.salida(m).is_none()) {
            self.notas.sin_monitor();
        }
        if self.notas.tic(ahora) {
            self.ensuciar(Papel::Notas);
        }
        if self.barra.tic(ahora) {
            self.ensuciar_barra();
        }
        self.atender_lo_que_se_sabe(ahora);
        if self.panel().is_some_and(|p| self.salida(&p.monitor).is_none()) {
            self.cerrar_panel();
        }
        self.paneles.retain(|p| !p.fuera || p.sale.sigue(ahora));
        let (vuelven, cambia) = self.campana.tic(ahora);
        if cambia {
            self.poner_campana();
        }
        for v in vuelven {
            self.sale(Nota::leer(&v, PROPIO));
        }
        self.atender_carta(ahora);
        for f in self.notas.fotos() {
            self.caras.pedir(f, false);
        }
        self.contestar();
        self.repartir();
        if let Some(a) = hacer {
            self.hacer(a);
        }
        let abierta = self.energia.abierta();
        for i in 0..self.ventanas.len() {
            let v = &mut self.ventanas[i];
            v.sucia |= v.espera.is_some_and(|e| e <= ahora);
            if v.sucia && !v.esperando_cuadro && v.lienzo.is_some() {
                self.dibujar(i);
            }
        }
        self.contestar();
        self.agarrar();
        self.atender_panel();
        self.atender_lanzador();
        self.atender_portapapeles();
        self.atender_ajustes();
        self.atender_barra(ahora);
        self.repartir(); // lo que se haya abierto o cerrado al pulsar
        if abierta && !self.energia.abierta() {
            self.seguir(); // lo ha cerrado lo que se acaba de pulsar
        }
    }

    /// La imagen y el sonido que le hacen falta al aviso que se ve.
    fn atender_carta(&mut self, ahora: f64) {
        if let Some(f) = self.carta.foto() {
            self.fotos.pedir(f, self.tema.ahora(ahora).claro);
        }
        // La de la tarjeta de la música, ya antes de abrirla: así sale entera de una vez.
        let arte = self.barra.datos.texto("media", "art");
        if !arte.is_empty() {
            self.fotos.pedir(arte, self.tema.ahora(ahora).claro);
        }
        let oye = self.carta.oye() || self.barra.oye() || self.tarjetas.oye(&self.barra.datos);
        let Some((turno, salida)) = self.espectro.oir(oye, ahora) else { return };
        let fuente = Generic::new(salida, Interest::READ, Mode::Level);
        let leer = move |_, salida: &mut NoIoDrop<File>, app: &mut Self| {
            let ahora = app.ahora();
            let sigue = app.espectro.leer(turno, salida, ahora);
            if app.espectro.sigue(ahora) {
                let barra = app.barra.oye();
                for v in &mut app.ventanas {
                    // Debajo de algo a pantalla completa no se ve.
                    v.sucia |= v.papel == Papel::Tarjeta(Cosa::Musica)
                        || (barra && v.papel == Papel::Barra && app.barra.se_ve(&v.monitor));
                }
            }
            Ok(if sigue { PostAction::Continue } else { PostAction::Remove })
        };
        if self.bucle.insert_source(fuente, leer).is_err() {
            self.espectro.parar();
        }
    }

    /// En su propio grupo, para que no dependa de esta.
    /// `false`: no se ha podido arrancar.
    fn lanzar(&self, orden: &mut Command) -> bool {
        let orden = gl::sin_heredar(orden).stdin(Stdio::null()).stdout(Stdio::null()).process_group(0);
        match orden.spawn() {
            Ok(mut h) => {
                _ = std::thread::spawn(move || h.wait());
                true
            }
            Err(e) => {
                eprintln!("irishell: {}: {e}", orden.get_program().display());
                false
            }
        }
    }

    fn hacer(&mut self, a: &'static Accion) {
        self.ultima = Some(a.clave);
        if self.en_seco {
            return;
        }
        // Un momento para que el menú no salga en lo que venga después.
        self.lanzar(Command::new("sh").args(["-c", &format!("sleep 0.1; {}", a.orden)]));
    }

    // ---- ventanas

    /// Abre las que faltan, cierra las que sobran y pone al día las demás.
    fn repartir(&mut self) {
        let nombres: Vec<String> = self.salidas.outputs().filter_map(|o| self.salidas.info(&o)?.name).collect();
        self.barra.solo(&nombres);
        self.tarjetas.solo(&nombres);
        let deseos = self.deseos();
        let es = |v: &Ventana, d: &Deseo| v.papel == d.papel && v.monitor == d.monitor;
        let sobran: Vec<Ventana> = self.ventanas.extract_if(.., |v| !deseos.iter().any(|d| es(v, d))).collect();
        sobran.into_iter().for_each(|v| self.quitar(v));
        for d in deseos {
            match self.ventanas.iter().position(|v| es(v, &d)) {
                Some(i) => {
                    let v = &mut self.ventanas[i];
                    if v.hueco != d.hueco {
                        v.hueco = d.hueco;
                        colocar(&v.capa, d.hueco);
                        v.sucia = true;
                    }
                    // Si cambia por dónde se puede pulsar, Hyprland da por soltado el botón que se esté apretando.
                    let quieta = v.entrada.abajo.is_some()
                        && matches!(
                            (v.atiende, d.atiende),
                            (Atiende::Raton(_), Atiende::Raton(_)) | (Atiende::Panel(_), Atiende::Panel(_))
                        );
                    if v.atiende != d.atiende && !quieta {
                        v.atiende = d.atiende;
                        v.sucia = true;
                        self.atender(&self.ventanas[i]);
                    }
                }
                None => self.abrir(d),
            }
        }
    }

    /// Le da o le quita el teclado y el ratón. Vale desde su próximo cuadro.
    fn atender(&self, v: &Ventana) {
        v.capa.set_keyboard_interactivity(match v.atiende {
            Atiende::Todo | Atiende::Escribe(_) => KeyboardInteractivity::Exclusive,
            Atiende::Panel(_) => KeyboardInteractivity::OnDemand,
            _ => KeyboardInteractivity::None,
        });
        let parte = match v.atiende {
            Atiende::Todo | Atiende::Pulsa => return v.capa.set_input_region(None),
            Atiende::Raton(r) | Atiende::Escribe(r) | Atiende::Panel(r) => r,
            Atiende::Nada => [0; 4],
        };
        if let Ok(r) = Region::new(&self.compositor) {
            r.add(parte[0], parte[1], parte[2], parte[3]);
            v.capa.set_input_region(Some(r.wl_region()));
        }
    }

    fn abrir(&mut self, d: Deseo) {
        let Some((salida, _)) = self.salida(&d.monitor) else { return };
        let superficie = self.compositor.create_surface(&self.qh);
        let vista = self.viewporter.get().ok().map(|v| v.get_viewport(&superficie, &self.qh, ()));
        let opacidad = self.opacidades.get().ok().map(|o| o.get_surface(&superficie, &self.qh, ()));
        // La barra aparta a las ventanas; lo demás va por encima de todo.
        let es_barra = d.papel == Papel::Barra;
        let nivel = if es_barra { Layer::Top } else { Layer::Overlay };
        let capa = self.capas.create_layer_surface(&self.qh, superficie, nivel, Some(d.espacio), Some(&salida));
        colocar(&capa, d.hueco);
        capa.set_exclusive_zone(if es_barra { barra::ALTO as i32 } else { -1 });
        let v = Ventana {
            papel: d.papel,
            monitor: d.monitor,
            capa,
            vista,
            opacidad,
            lienzo: None,
            hueco: d.hueco,
            atiende: d.atiende,
            liso: d.liso,
            logica: (0, 0),
            entrada: Entrada::default(),
            esperando_cuadro: false,
            sucia: true,
            espera: None,
            encima: false,
            cuadros: 0,
        };
        self.atender(&v);
        v.capa.commit();
        self.ventanas.push(v);
    }

    fn quitar(&mut self, v: Ventana) {
        if let Some(l) = v.lienzo {
            self.gl.soltar(l);
        }
        if let Some(o) = v.opacidad {
            // Al cerrarla, Hyprland funde una foto de lo último que se vio. Aquí todo se va solo: sin nada que ver,
            // desaparece al momento.
            o.set_multiplier(0);
            v.capa.commit();
            o.destroy();
        }
        if let Some(v) = v.vista {
            v.destroy();
        }
    }

    fn de(&mut self, s: &WlSurface) -> Option<&mut Ventana> {
        self.ventanas.iter_mut().find(|v| v.capa.wl_surface() == s)
    }

    fn dibujar(&mut self, i: usize) {
        let (ahora, margen) = (self.ahora(), self.lado());
        let v = &mut self.ventanas[i];
        let Some(l) = &v.lienzo else { return };
        if let Err(e) = self.gl.usar(l) {
            return eprintln!("irishell: {e}");
        }
        v.sucia = false;
        let mut entrada = v.entrada.sacar();
        let real = [l.ancho, l.alto];
        let escala = real[0] as f32 / v.logica.0 as f32;
        let todo = Rect::from_min_size(pos2(0.0, 0.0), vec2(v.logica.0 as f32, v.logica.1 as f32));
        let tinta = self.tema.ahora(ahora);
        let (papel, energia, carta, notas) = (v.papel, &mut self.energia, &mut self.carta, &mut self.notas);
        let (barra, globos, tarjetas) = (&mut self.barra, &self.globos, &mut self.tarjetas);
        let (lista, bandeja, campana) = (&mut self.lista, &mut self.bandeja, &mut self.campana);
        let ajustes = &self.tema.ajustes["notifications"];
        let antes = (campana.sin_leer, campana.guardadas.len());
        let (mut espera, mut encima, mut pulsado) = (None, false, None);
        let fundido = match papel {
            Papel::Telon | Papel::Energia => energia.fundido(ahora),
            Papel::Lanzador => self.lanzador.fundido(ahora),
            Papel::Portapapeles => self.portapapeles.fundido(ahora),
            Papel::Ajustes => self.ajustes.fundido(ahora),
            _ => 1.0,
        };
        let con_color = self.tema.ajustes["media"]["coverColors"] != false;
        // Sin ese protocolo, se pinta transparente.
        let dentro = match &v.opacidad {
            Some(o) => {
                o.set_multiplier((fundido as f64 * u32::MAX as f64) as u32);
                1.0
            }
            None => fundido,
        };
        if papel == Papel::Telon {
            self.gl.llenar(real, tinta.telon().gamma_multiply(dentro));
        } else {
            // Cada ventana es para egui un `viewport` del mismo contexto: comparten las letras.
            let id = ViewportId(Id::unique((v.papel, &v.monitor)));
            let mut cruda = RawInput {
                viewport_id: id,
                screen_rect: Some(todo),
                time: Some(ahora),
                max_texture_side: Some(self.gl.lado_mayor().min(LADO_DE_TEXTURA)),
                focused: true,
                ..Default::default()
            };
            cruda.viewports = std::iter::once((
                id,
                egui::ViewportInfo { native_pixels_per_point: Some(escala), ..Default::default() },
            ))
            .collect();
            // Un panel sale de detrás de la barra: se pinta más abajo, y se mueve mientras sale.
            let es = |p: &&Panel| papel == Papel::Panel(p.cual) && p.monitor == v.monitor;
            let suyo = self.paneles.iter().find(es).map(|p| (p.sobre, p.sale.en(ahora), p.sale.sigue(ahora)));
            if let Some((sobre, ..)) = suyo {
                entrada = entrada.desde(vec2(0.0, sobre));
            }
            let mut c = self.egui.run_ui(cruda, |ui| {
                let mut z = Zona { todo, p: ui.ctx().layer_painter(LayerId::background()), tf: TSTransform::IDENTITY }
                    .opaca(dentro);
                if let Some((sobre, va, _)) = suyo {
                    z.todo.max.y -= sobre;
                    z = z.opaca(va).movida(vec2(0.0, sobre + (va - 1.0) * BAJA));
                }
                match papel {
                    Papel::Telon => {}
                    Papel::Lanzador => {
                        let fijadas: Vec<String> = barra.datos.accesos().into_iter().map(|a| a.0).collect();
                        let con = lanzador::Con {
                            entradas: &barra.datos.entradas,
                            escritorio: &barra.datos.escritorio,
                            fijadas: &fijadas,
                            quickshell: self.informa.is_some(),
                            ya: reloj::ms(),
                        };
                        let p = self.lanzador.pintar(&z, &tinta, &entrada, &con, &self.sellos, &self.grandes, ahora);
                        (espera, encima) = (p.espera, p.encima);
                    }
                    Papel::Portapapeles => {
                        let con = portapapeles::Con {
                            t: &tinta,
                            entradas: &barra.datos.entradas,
                            miniaturas: &self.copiadas,
                            iconos: &self.sellos,
                            ya: reloj::ms(),
                        };
                        let p = self.portapapeles.pintar(&z, &entrada, &con, ahora);
                        (espera, encima) = (p.espera, p.encima);
                    }
                    Papel::Ajustes => {
                        let d = &barra.datos;
                        let monitores: Vec<String> =
                            self.salidas.outputs().filter_map(|o| self.salidas.info(&o)?.name).collect();
                        let reparto = |m: &str| ["left", "center", "right"].map(|z| d.zona(m, z));
                        let callados = self.tema.ajustes["notifications"]["muted"].as_array().into_iter().flatten();
                        let muda = callados
                            .filter_map(|m| {
                                let clave = m["key"].as_str()?;
                                Some((clave.to_owned(), m["name"].as_str().unwrap_or(clave).to_owned()))
                            })
                            .collect();
                        let con = ajustes::Con {
                            t: &tinta,
                            ajustes: &self.tema.ajustes,
                            monitores: &monitores,
                            escritorio: &d.escritorio,
                            entradas: &d.entradas,
                            iconos: &self.sellos,
                            reparto: &reparto,
                            muda,
                            callada: campana.callada(),
                            horario: campana.horario(),
                            quickshell: self.informa.is_some(),
                        };
                        let p = self.ajustes.pintar(&z, &entrada, &con, ahora);
                        (espera, encima) = (p.espera, p.encima);
                    }
                    Papel::Energia => (espera, encima) = energia.pintar(&z, &tinta, &entrada, ahora),
                    Papel::Notas => {
                        let p = notas.pintar(&z, &tinta, &entrada, &self.caras, margen, ahora);
                        (espera, encima) = (p.espera, p.encima);
                    }
                    Papel::Barra => {
                        let con = (v.monitor.as_str(), &self.iconos, &self.espectro);
                        let p = barra.pintar(&z, &tinta, &entrada, con, ahora);
                        (espera, encima) = (Some(p.espera), p.encima);
                    }
                    Papel::Globo(par) => {
                        let con = (&self.iconos, &self.miniaturas.hechas);
                        espera = globos.pintar(&z, &tinta, par, con, ahora).then_some(ahora);
                    }
                    Papel::Tarjeta(cosa) => {
                        let con = tarjeta::Con {
                            z: &z,
                            t: &tinta,
                            e: &entrada,
                            d: &barra.datos,
                            fotos: &self.fotos,
                            espectro: &self.espectro,
                            ahora,
                        };
                        let p = tarjetas.pintar(cosa, &v.monitor, &con);
                        (espera, encima) = (p.espera, p.encima);
                    }
                    Papel::Panel(Cual::Campana) => {
                        let d = &barra.datos;
                        let con = lista::Con {
                            caras: &self.caras,
                            escritorio: &d.escritorio,
                            instalada: &|app| d.entradas.se_llama(app),
                            muda: &|clave| es_muda(ajustes, clave),
                        };
                        let p = lista.pintar(&z, &tinta, &entrada, (campana, &con), ahora);
                        (espera, encima) = (p.espera, p.encima);
                    }
                    Papel::Panel(Cual::Bandeja) => {
                        let p = bandeja.pintar(&z, &tinta, &entrada, &self.iconos, ahora);
                        (espera, encima) = (p.espera, p.encima);
                    }
                    Papel::Aviso => {
                        let p = carta.pintar(&z, &tinta, &entrada, (&self.fotos, &self.espectro, con_color), ahora);
                        (espera, encima, pulsado) = (p.sigue.then_some(ahora), p.encima, p.pulsada);
                    }
                }
            });
            if suyo.is_some_and(|s| s.2) {
                espera = Some(ahora);
            }
            let formas = self.egui.tessellate(std::mem::take(&mut c.shapes), c.pixels_per_point);
            self.gl.pintar(real, c.pixels_per_point, &formas, &mut c.textures_delta);
        }
        // Al cerrarse, el primer cuadro aún se ve entero: hay que pedir el siguiente igual, o no lo hay hasta que
        // parpadee el cursor, y para entonces ya ha acabado.
        let yendose = (papel == Papel::Lanzador && !self.lanzador.abierto())
            || (papel == Papel::Portapapeles && !self.portapapeles.abierto())
            || (papel == Papel::Ajustes && !self.ajustes.abierto());
        if self.tema.sigue(ahora) || fundido < 1.0 || yendose {
            espera = Some(ahora);
        }
        let s = v.capa.wl_surface();
        s.frame(&self.qh, FrameCallbackData(s.clone()));
        if let Err(e) = self.gl.mostrar(l) {
            return eprintln!("irishell: {e}");
        }
        (v.esperando_cuadro, v.espera, v.encima) = (true, espera, encima);
        v.cuadros += 1;
        self.poner_cursor();
        if antes != (self.campana.sin_leer, self.campana.guardadas.len()) {
            self.poner_campana();
        }
        if let Some(a) = pulsado {
            self.pulsado(a);
        }
    }

    fn poner_cursor(&mut self) {
        let encima = self.ventanas.iter().any(|v| v.entrada.raton.is_some() && v.encima);
        let forma = if encima { Shape::Pointer } else { Shape::Default };
        if self.cursor != Some(forma)
            && let Some(d) = &self.forma
        {
            d.set_shape(self.entrada_puntero, forma);
            self.cursor = Some(forma);
        }
    }

    fn tecla(&mut self, e: &KeyEvent, repetida: bool) {
        let Some(s) = self.con_teclado.clone() else { return };
        let (control, mayus) = (self.control, self.mayus);
        if let Some(v) = self.de(&s) {
            let texto = e.utf8.clone().unwrap_or_default();
            v.entrada.teclas.push(Pulsada { cual: Tecla::de(e), repetida, texto, control, mayus });
            v.sucia = true;
        }
    }
}

fn enfocar(ventana: u64) {
    let lua = format!("hl.dsp.focus({{ window = \"address:0x{ventana:x}\" }})");
    std::thread::spawn(move || hypr::hacer(&lua, &format!("focuswindow address:0x{ventana:x}")));
}

/// Si las notificaciones llegan aquí, y si no hay que molestar.
fn como_estan((manda, callada): (bool, bool)) -> Value {
    json!({"notifs": {"own": manda, "dnd": callada}})
}

fn es_muda(ajustes: &Value, clave: &str) -> bool {
    ajustes["muted"].as_array().is_some_and(|v| v.iter().any(|m| m["key"] == clave))
}

/// Su app entera, o solo esa conversación.
fn esta_muda(ajustes: &Value, n: &Nota) -> bool {
    es_muda(ajustes, n.clave()) || es_muda(ajustes, &n.grupo)
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, capa: &LayerSurface) {
        if let Some(i) = self.ventanas.iter().position(|v| v.capa.wl_surface() == capa.wl_surface()) {
            let v = self.ventanas.remove(i);
            self.quitar(v);
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        capa: &LayerSurface,
        c: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some(i) = self.ventanas.iter().position(|v| v.capa.wl_surface() == capa.wl_surface()) else { return };
        let escala = escala(self.salida(&self.ventanas[i].monitor).map(|s| s.1).as_ref());
        let v = &mut self.ventanas[i];
        v.sucia = true;
        let logica = (c.new_size.0.max(1), c.new_size.1.max(1));
        let px = |n: u32| (n as f32 * escala).round().max(1.0) as u32;
        let real = match (&v.vista, v.liso) {
            (Some(_), true) => (16, 16),
            (Some(_), false) => (px(logica.0), px(logica.1)),
            (None, _) => logica,
        };
        if logica == v.logica && v.lienzo.as_ref().is_some_and(|l| (l.ancho, l.alto) == real) {
            return;
        }
        v.logica = logica;
        if let Some(v) = &v.vista {
            v.set_destination(logica.0 as i32, logica.1 as i32);
        }
        match &mut v.lienzo {
            Some(l) => l.medir(real.0, real.1),
            None => match self.gl.lienzo(v.capa.wl_surface(), real.0, real.1) {
                Ok(l) => v.lienzo = Some(l),
                Err(e) => {
                    eprintln!("irishell: {e}");
                    self.fin = true;
                }
            },
        }
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, s: &WlSurface, _: u32) {
        let Some(v) = self.de(s) else { return };
        v.esperando_cuadro = false;
        if v.papel == Papel::Telon {
            self.energia.telon_puesto();
        }
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.salidas
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.asientos
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, asiento: wl_seat::WlSeat, c: Capability) {
        match c {
            Capability::Keyboard if self.teclado.is_none() => {
                let repetir = Box::new(|app: &mut App, _: &wl_keyboard::WlKeyboard, e: KeyEvent| app.tecla(&e, true));
                match self.asientos.get_keyboard_with_repeat(qh, &asiento, None, self.bucle.clone(), repetir) {
                    Ok(t) => self.teclado = Some(t),
                    Err(e) => eprintln!("irishell: teclado: {e}"),
                }
            }
            Capability::Pointer if self.puntero.is_none() => {
                if let Ok(p) = self.asientos.get_pointer(qh, &asiento) {
                    self.forma = self.cursores.as_ref().map(|c| c.get_shape_device(&p, qh));
                    self.puntero = Some(p);
                }
            }
            _ => {}
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, c: Capability) {
        match c {
            Capability::Keyboard => {
                if let Some(t) = self.teclado.take() {
                    t.release();
                }
                self.con_teclado = None;
            }
            Capability::Pointer => {
                if let Some(f) = self.forma.take() {
                    f.destroy();
                }
                if let Some(p) = self.puntero.take() {
                    p.release();
                }
                self.ventanas.iter_mut().for_each(|v| v.entrada.raton = None);
            }
            _ => {}
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

type Teclado = wl_keyboard::WlKeyboard;

impl KeyboardHandler for App {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &Teclado,
        s: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        self.con_teclado = Some(s.clone());
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Teclado, _: &WlSurface, _: u32) {
        self.con_teclado = None;
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Teclado, _: u32, e: KeyEvent) {
        self.tecla(&e, false);
    }
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Teclado, _: u32, e: KeyEvent) {
        self.tecla(&e, true);
    }
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Teclado, _: u32, _: KeyEvent) {}
    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &Teclado,
        _: u32,
        m: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        (self.control, self.mayus) = (m.ctrl, m.shift);
    }
}

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        eventos: &[PointerEvent],
    ) {
        for ev in eventos {
            if let PointerEventKind::Enter { serial } = ev.kind {
                (self.entrada_puntero, self.cursor) = (serial, None);
            }
            let Some(v) = self.de(&ev.surface) else { continue };
            let donde = pos2(ev.position.0 as f32, ev.position.1 as f32);
            v.entrada.raton = Some(donde);
            match ev.kind {
                PointerEventKind::Leave { .. } => v.entrada.raton = None,
                PointerEventKind::Motion { .. } => v.entrada.movido = true,
                PointerEventKind::Press { button: BTN_LEFT, .. } => {
                    v.entrada.clics.push(donde);
                    v.entrada.abajo = Some(donde);
                }
                PointerEventKind::Release { button: BTN_LEFT, .. } => {
                    let de = v.entrada.abajo.take();
                    v.entrada.sueltas.extend(de.map(|de| (de, donde)));
                }
                PointerEventKind::Press { button: BTN_RIGHT, .. } => v.entrada.derechos.push(donde),
                PointerEventKind::Press { button: BTN_MIDDLE, .. } => v.entrada.medios.push(donde),
                PointerEventKind::Axis { vertical: a, .. } => {
                    // Hacia abajo es positivo. Los paneles táctiles no dan pasos: unos 15 px son uno.
                    let pasos = match (a.value120, a.discrete) {
                        (0, 0) => a.absolute as f32 / 15.0,
                        (0, n) => n as f32,
                        (n, _) => n as f32 / 120.0,
                    };
                    v.entrada.rueda -= pasos;
                }
                PointerEventKind::Enter { .. } => {}
                _ => continue,
            }
            v.sucia = true;
        }
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registro
    }
    registry_handlers![OutputState, SeatState];
}

impl AsMut<SimpleGlobal<wp_viewporter::WpViewporter, 1>> for App {
    fn as_mut(&mut self) -> &mut SimpleGlobal<wp_viewporter::WpViewporter, 1> {
        &mut self.viewporter
    }
}

impl AsMut<SimpleGlobal<WpAlphaModifierV1, 1>> for App {
    fn as_mut(&mut self) -> &mut SimpleGlobal<WpAlphaModifierV1, 1> {
        &mut self.opacidades
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        self.miniaturas.shm()
    }
}

impl Dispatch<HyprlandToplevelExportFrameV1, miniaturas::De> for App {
    fn event(
        app: &mut Self,
        _: &HyprlandToplevelExportFrameV1,
        e: hyprland_toplevel_export_frame_v1::Event,
        de: &miniaturas::De,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let ahora = app.ahora();
        if app.miniaturas.llega(&app.egui, de.0, e, ahora) {
            app.ensuciar(Papel::Globo(true));
            app.ensuciar(Papel::Globo(false));
        }
    }
}

impl Dispatch<HyprlandFocusGrabV1, ()> for App {
    fn event(
        app: &mut Self,
        a: &HyprlandFocusGrabV1,
        e: hyprland_focus_grab_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(e, hyprland_focus_grab_v1::Event::Cleared) && app.agarre.as_ref() == Some(a) {
            app.cerrar_panel();
        }
    }
}

wayland_client::delegate_noop!(App: ignore HyprlandFocusGrabManagerV1);
wayland_client::delegate_noop!(App: ignore HyprlandToplevelExportManagerV1);
wayland_client::delegate_noop!(App: ignore WpAlphaModifierV1);
wayland_client::delegate_noop!(App: ignore WpAlphaModifierSurfaceV1);
wayland_client::delegate_noop!(App: ignore wp_viewport::WpViewport);
wayland_client::delegate_noop!(App: ignore wp_viewporter::WpViewporter);
smithay_client_toolkit::delegate_registry!(App);
smithay_client_toolkit::delegate_dispatch2!(App);

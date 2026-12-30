//! Una sola shell a la vez, y lo que se le dice desde fuera por el socket: una orden por línea, y otra de respuesta.
//! Quien dice `notices` se queda conectado: cada línea suya es un aviso o una notificación, y se le devuelve lo que se
//! haga con ellos.

use crate::hypr::carpeta;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

#[derive(PartialEq, Debug)]
pub enum Orden {
    /// `None`: abrirlo, o cerrarlo si está abierto.
    Energia(Option<bool>),
    /// Como `Energia`.
    Lanzador(Option<bool>),
    /// Como `Energia`.
    Portapapeles(Option<bool>),
    /// Como `Energia`; con sección, abre por ella.
    Ajustes(Option<bool>, Option<&'static str>),
    /// El menú de capturas, que es `irishot`: en ese modo, o `close`.
    Captura(Option<&'static str>),
    /// Uno suelto, en JSON.
    Aviso(String),
    /// Una notificación suelta, en JSON.
    Nota(String),
    /// Uno de los paneles, por su nombre. `None`: abrirlo, o cerrarlo si está abierto.
    Panel(&'static str, Option<bool>),
    /// 1, el tema siguiente; -1, el anterior.
    Tema(i32),
    /// Los que vengan después por la misma conexión.
    Avisos,
    Estado,
    Salir,
}

impl Orden {
    pub fn leer(linea: &str) -> Option<Self> {
        if let Some(ev) = linea.strip_prefix("osd ") {
            return Some(Self::Aviso(ev.into()));
        }
        if let Some(n) = linea.strip_prefix("notify ") {
            return Some(Self::Nota(n.into()));
        }
        Some(match linea.split_whitespace().collect::<Vec<_>>()[..] {
            ["power"] => Self::Energia(None),
            ["power", "open"] => Self::Energia(Some(true)),
            ["power", "close"] => Self::Energia(Some(false)),
            ["launcher"] => Self::Lanzador(None),
            ["launcher", "open"] => Self::Lanzador(Some(true)),
            ["launcher", "close"] => Self::Lanzador(Some(false)),
            ["clipboard"] => Self::Portapapeles(None),
            ["clipboard", "open"] => Self::Portapapeles(Some(true)),
            ["clipboard", "close"] => Self::Portapapeles(Some(false)),
            ["settings"] => Self::Ajustes(None, None),
            ["settings", "open"] => Self::Ajustes(Some(true), None),
            ["settings", "close"] => Self::Ajustes(Some(false), None),
            ["settings", que] => {
                const VALEN: [&str; 5] = ["bar", "osd", "notifications", "dock", "themes"];
                Self::Ajustes(Some(true), Some(VALEN.into_iter().find(|v| *v == que)?))
            }
            ["capture"] => Self::Captura(None),
            ["capture", que] => {
                const VALEN: [&str; 7] = ["shot", "video", "text", "qr", "lens", "color", "close"];
                Self::Captura(Some(VALEN.into_iter().find(|v| *v == que)?))
            }
            [que @ ("notifications" | "tray"), ref como @ ..] => {
                let quiere = match como {
                    [] => None,
                    ["open"] => Some(true),
                    ["close"] => Some(false),
                    _ => return None,
                };
                Self::Panel(if que == "tray" { "tray" } else { "notif" }, quiere)
            }
            ["theme", "next"] => Self::Tema(1),
            ["theme", "prev"] => Self::Tema(-1),
            ["notices"] => Self::Avisos,
            ["status"] => Self::Estado,
            ["quit"] => Self::Salir,
            _ => return None,
        })
    }
}

/// Se la dice a la shell que está en marcha. `None` si no hay ninguna o no contesta.
pub fn decir(linea: &str) -> Option<String> {
    let mut s = UnixStream::connect(carpeta().join("irishell.sock")).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    s.write_all(linea.as_bytes()).ok()?;
    s.shutdown(Shutdown::Write).ok()?;
    let mut r = String::new();
    s.read_to_string(&mut r).ok()?;
    (!r.is_empty()).then_some(r)
}

/// Mientras exista, es esta la que está en marcha.
pub struct Turno {
    pub escucha: UnixListener,
    _candado: File,
}

/// `None` si ya hay otra.
pub fn turno() -> std::io::Result<Option<Turno>> {
    let candado = OpenOptions::new().create(true).truncate(false).write(true).open(carpeta().join("irishell.lock"))?;
    if candado.try_lock().is_err() {
        return Ok(None);
    }
    let sitio = carpeta().join("irishell.sock");
    _ = std::fs::remove_file(&sitio);
    let escucha = UnixListener::bind(sitio)?;
    escucha.set_nonblocking(true)?;
    Ok(Some(Turno { escucha, _candado: candado }))
}

/// Una línea no puede ser más larga.
const TOPE: usize = 1 << 20;

/// Alguien conectado.
pub struct Cliente {
    s: UnixStream,
    a_medias: Vec<u8>,
    /// Ya dijo `notices`.
    pub avisa: bool,
}

impl Cliente {
    pub fn nuevo(s: UnixStream) -> std::io::Result<Self> {
        s.set_nonblocking(true)?;
        Ok(Self { s, a_medias: Vec::new(), avisa: false })
    }

    /// Las líneas que han llegado enteras, y si ya no va a mandar más.
    pub fn leer(&mut self) -> (Vec<String>, bool) {
        let mut b = [0u8; 4096];
        let fin = loop {
            match self.s.read(&mut b) {
                Ok(0) => break true,
                Ok(n) => self.a_medias.extend_from_slice(&b[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => break false,
                Err(_) => break true,
            }
            if self.a_medias.len() > TOPE {
                return (Vec::new(), true);
            }
        };
        // Quien cierra ha acabado de escribir, aunque no ponga el salto de línea.
        let hasta = if fin {
            self.a_medias.len()
        } else {
            self.a_medias.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1)
        };
        let enteras: Vec<u8> = self.a_medias.drain(..hasta).collect();
        let lineas = String::from_utf8_lossy(&enteras);
        (lineas.lines().filter(|l| !l.trim().is_empty()).map(str::to_owned).collect(), fin)
    }

    pub fn decir(&mut self, que: &str) {
        _ = self.s.write_all(que.as_bytes());
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn entiende_las_ordenes() {
        assert_eq!(Orden::leer("power"), Some(Orden::Energia(None)));
        assert_eq!(Orden::leer("power close"), Some(Orden::Energia(Some(false))));
        assert_eq!(Orden::leer("osd {\"text\": \"a  b\"}"), Some(Orden::Aviso("{\"text\": \"a  b\"}".into())));
        assert_eq!(Orden::leer("capture"), Some(Orden::Captura(None)));
        assert_eq!(Orden::leer("capture text"), Some(Orden::Captura(Some("text"))));
        assert!(Orden::leer("capture translate").is_none());
        assert!(Orden::leer("power off").is_none() && Orden::leer("").is_none() && Orden::leer("osd").is_none());
    }

    #[test]
    fn junta_las_lineas_partidas() {
        let (mut fuera, dentro) = UnixStream::pair().unwrap();
        let mut c = Cliente::nuevo(dentro).unwrap();
        assert_eq!(c.leer(), (vec![], false));
        fuera.write_all(b"notices\n{\"a\"").unwrap();
        assert_eq!(c.leer(), (vec!["notices".into()], false));
        fuera.write_all(b": 1}\n\nresto").unwrap();
        assert_eq!(c.leer(), (vec!["{\"a\": 1}".into()], false));
        drop(fuera);
        assert_eq!(c.leer(), (vec!["resto".into()], true));
    }
}

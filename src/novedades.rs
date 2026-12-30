//! Las actualizaciones pendientes: se preguntan cada hora (`checkupdates` y `yay`) y se guardan en
//! `~/.cache/osd-updates.json`, que comparte con Quickshell. Con él en marcha, pregunta él.

use crate::campana::escribir;
use crate::reloj::ms;
use crate::saber::{Noticia, cache};
use calloop::channel::Sender;
use serde_json::{Value, json};
use std::io::{Read, Seek, SeekFrom};
use std::process::{Command, Stdio};
use std::time::Duration;

pub const ARCHIVO: &str = "osd-updates.json";
/// La clase de la ventana en la que se instalan.
pub const VENTANA: &str = "osd-updates";
const REGISTRO: &str = "/var/log/pacman.log";
const CADA: f64 = 3_600_000.0;
/// Lo que se espera si no se ha podido preguntar, y al empezar.
const OTRA_VEZ: f64 = 600_000.0;
const AL_EMPEZAR: f64 = 60_000.0;

/// «ok repo» y «ok aur» solo si se ha podido leer esa lista.
const PREGUNTA: &str = r#"export LC_ALL=C.UTF-8
if command -v checkupdates >/dev/null; then o=$(timeout 120 checkupdates --nocolor 2>/dev/null); c=$?
  if [ $c = 0 ] || [ $c = 2 ]; then echo 'ok repo'; [ -n "$o" ] && printf '%s\n' "$o" | sed 's/^/r /'; fi; fi
if command -v yay >/dev/null; then o=$(timeout 60 yay -Qua --color never 2>/dev/null); c=$?
  if [ $c = 0 ] || { [ $c = 1 ] && [ -z "$o" ]; }; then echo 'ok aur'; [ -n "$o" ] && printf '%s\n' "$o" | sed 's/^/a /'; fi; fi; true"#;
const INSTALA: &str = "yay -Syu; echo; printf 'Listo. Pulsa Enter para cerrar. '; read -r _";

pub struct Novedades {
    /// «linux 6.1 -> 6.2»: las del sistema y las de AUR.
    repo: Vec<String>,
    aur: Vec<String>,
    miradas: f64,
    probado: f64,
}

/// Tras estas hay que reiniciar.
fn es_grande(paquete: &str) -> bool {
    let de = |que: &str| paquete.strip_prefix(que).is_some_and(|r| r.is_empty() || r.starts_with('-'));
    let del_nucleo = || !["-firmware", "-api", "-headers"].iter().any(|n| paquete["linux".len()..].starts_with(n));
    ["hyprland", "mesa", "systemd", "glibc", "qt6-base"].contains(&paquete)
        || de("nvidia")
        || de("quickshell")
        || (de("linux") && del_nucleo())
}

impl Novedades {
    pub fn nuevas() -> Self {
        Self { repo: Vec::new(), aur: Vec::new(), miradas: 0.0, probado: ms() - OTRA_VEZ + AL_EMPEZAR }
    }

    pub fn leer(&mut self) {
        let s = std::fs::read_to_string(cache().join(ARCHIVO)).unwrap_or_default();
        self.poner(&serde_json::from_str(&s).unwrap_or_default());
    }

    fn poner(&mut self, v: &Value) {
        let (Some(repo), Some(aur)) = (v["repo"].as_array(), v["aur"].as_array()) else { return };
        let lista = |v: &[Value]| v.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect();
        (self.repo, self.aur) = (lista(repo), lista(aur));
        self.miradas = v["at"].as_f64().unwrap_or(0.0);
    }

    pub fn cuantas(&self) -> u32 {
        (self.repo.len() + self.aur.len()) as u32
    }

    pub fn valor(&self, instalando: bool) -> Value {
        if self.cuantas() == 0 {
            return Value::Null;
        }
        let nombre = |s: &String| s.split(' ').next().unwrap_or("").to_owned();
        let (grandes, demas): (Vec<_>, Vec<_>) =
            self.repo.iter().chain(&self.aur).map(nombre).partition(|n| es_grande(n));
        let mut lineas = vec![format!("{} del sistema  ·  {} de AUR", self.repo.len(), self.aur.len())];
        let mut di = |antes: &str, v: &[String], caben: usize| {
            if !v.is_empty() {
                let mas = if v.len() > caben { "…" } else { "" };
                lineas.push(format!("{antes}{}{mas}", v[..v.len().min(caben)].join(", ")));
            }
        };
        di("Piden reiniciar: ", &grandes, 4);
        di("", &demas, 6);
        lineas.push(if instalando { "Instalando en la terminal" } else { "Clic para instalarlas" }.into());
        json!({"count": self.cuantas(), "big": !grandes.is_empty(), "lines": lineas})
    }

    /// Cuándo toca preguntar, en milisegundos.
    pub fn toca(&self) -> f64 {
        (self.miradas + CADA).max(self.probado + OTRA_VEZ)
    }

    /// Pregunta en otro hilo. Lo que se sepa llega por el archivo.
    pub fn preguntar(&mut self) {
        self.probado = ms();
        let antes = self.aur.clone();
        std::thread::spawn(move || {
            let o = Command::new("sh").args(["-c", PREGUNTA]).stdin(Stdio::null()).output();
            let dicho = o.map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned());
            if let Some((repo, aur)) = entender(&dicho, antes) {
                escribir(
                    &cache().join(ARCHIVO),
                    &format!("{}\n", json!({"at": ms() as i64, "repo": repo, "aur": aur})),
                );
            }
        });
    }
}

/// `None` si no se ha podido saber nada de las del sistema: sin red, `yay` dice que no hay ninguna.
fn entender(dicho: &str, antes: Vec<String>) -> Option<(Vec<String>, Vec<String>)> {
    let de = |que: &str| dicho.lines().filter_map(|l| l.strip_prefix(que)).map(|l| l.trim().to_owned()).collect();
    let hay = |que: &str| dicho.lines().any(|l| l == que);
    hay("ok repo").then(|| (de("r "), if hay("ok aur") { de("a ") } else { antes }))
}

/// Las instala en una terminal, y cuenta por dónde va: `pacman` apunta cada paquete en su registro.
pub fn instalar(manda: Sender<Noticia>) {
    std::thread::spawn(move || {
        let mut registro = std::fs::File::open(REGISTRO).ok();
        if let Some(r) = &mut registro {
            _ = r.seek(SeekFrom::End(0));
        }
        let mut orden = Command::new("kitty");
        orden.args(["--class", VENTANA, "--title", "Actualizar el sistema", "sh", "-c", INSTALA]);
        match crate::gl::sin_heredar(&mut orden).stdin(Stdio::null()).spawn() {
            Ok(mut h) => {
                let mut van = 0;
                _ = manda.send(Noticia::Instala(Some(0)));
                while matches!(h.try_wait(), Ok(None)) {
                    std::thread::sleep(Duration::from_secs(1));
                    let mut mas = Vec::new();
                    _ = registro.as_mut().map(|r| r.read_to_end(&mut mas));
                    let nuevos = String::from_utf8_lossy(&mas).lines().filter(|l| puesto(l)).count() as u32;
                    if nuevos > 0 {
                        van += nuevos;
                        _ = manda.send(Noticia::Instala(Some(van)));
                    }
                }
            }
            Err(e) => eprintln!("irishell: kitty: {e}"),
        }
        _ = manda.send(Noticia::Instala(None));
    });
}

fn puesto(linea: &str) -> bool {
    let que = linea.split_once("] [ALPM] ").map_or("", |p| p.1);
    ["upgraded ", "installed ", "reinstalled ", "downgraded "].iter().any(|q| que.starts_with(q))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sabe_cuales_piden_reiniciar() {
        for si in ["linux", "linux-cachyos", "nvidia-utils", "mesa", "quickshell-git", "linux-cachyos-headers"] {
            assert!(es_grande(si), "{si}");
        }
        for no in
            ["linux-firmware", "linux-api-headers", "linux-headers", "linuxqq", "mesa-utils", "hyprland-protocols"]
        {
            assert!(!es_grande(no), "{no}");
        }
    }

    #[test]
    fn dice_lo_que_hay() {
        let mut n = Novedades { repo: Vec::new(), aur: Vec::new(), miradas: 0.0, probado: 0.0 };
        assert!(n.valor(false).is_null());
        n.poner(&json!({"at": 5, "repo": ["mesa 1 -> 2", "vim 1 -> 2"], "aur": ["yay 1 -> 2"]}));
        let v = n.valor(false);
        assert_eq!((&v["count"], &v["big"]), (&json!(3), &json!(true)));
        let lineas =
            json!(["2 del sistema  ·  1 de AUR", "Piden reiniciar: mesa", "vim, yay", "Clic para instalarlas"]);
        assert_eq!(v["lines"], lineas);
        assert_eq!(n.toca(), CADA + 5.0);
    }

    #[test]
    fn sin_red_no_se_olvida_nada() {
        let antes = vec!["yay 1 -> 2".to_owned()];
        assert_eq!(entender("ok aur\n", antes.clone()), None);
        assert_eq!(entender("ok repo\nr vim 1 -> 2\n", antes.clone()), Some((vec!["vim 1 -> 2".into()], antes)));
        assert!(puesto("[2026-12-29T03:00:00-0300] [ALPM] upgraded vim (1 -> 2)") && !puesto("[x] [PACMAN] upgraded"));
    }
}

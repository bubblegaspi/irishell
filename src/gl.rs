//! OpenGL ES sobre Wayland. El contexto y el pintor de egui son uno solo para todas las ventanas: abrir una no vuelve a
//! cargar ni las letras ni los sombreadores.

use egui::Color32;
use egui::epaint::{ClippedPrimitive, textures::TexturesDelta};
use egui_glow::{Painter, glow};
use khronos_egl as egl;
use std::ffi::c_void;
use std::process::Command;
use std::sync::Arc;
use wayland_client::{Connection, Proxy, protocol::wl_surface::WlSurface};
use wayland_egl::WlEglSurface;

const EGL_PLATFORM_WAYLAND: egl::Enum = 0x31D8;

type Egl = egl::Instance<egl::Static>;

pub struct Gl {
    egl: Egl,
    pantalla: egl::Display,
    config: egl::Config,
    contexto: egl::Context,
    pintor: Option<Painter>,
}

pub struct Lienzo {
    superficie: egl::Surface,
    ventana: WlEglSurface,
    pub ancho: u32,
    pub alto: u32,
}

#[link(name = "wayland-client")]
unsafe extern "C" {
    fn wl_display_dispatch_pending(pantalla: *mut c_void) -> i32;
}

/// El controlador de NVIDIA deja un aviso por cuadro en la cola por defecto de Wayland. wayland-client usa otra y no
/// la mira nunca, así que se quedaban en memoria hasta cerrar: hay que atenderla aparte.
pub fn atender_cola(conexion: &Connection) {
    // SAFETY: el puntero es el wl_display de la conexión, que sigue viva. No lee del compositor: solo reparte lo que ya
    // llegó, y si la conexión se rompió lo dice la fuente de Wayland del bucle.
    unsafe { wl_display_dispatch_pending(conexion.backend().display_ptr() as *mut c_void) };
}

const SOLO_NVIDIA: &str = "/usr/share/glvnd/egl_vendor.d/10_nvidia.json";
const CONTROLADORES: &str = "__EGL_VENDOR_LIBRARY_FILENAMES";

/// Todas las tarjetas gráficas son de NVIDIA. EGL carga todos los controladores que encuentra, y el de Mesa ocupa unos
/// 17 MB que ahí no sirven de nada.
fn todo_nvidia() -> bool {
    let Ok(tarjetas) = std::fs::read_dir("/sys/class/drm") else { return false };
    let marcas: Vec<String> =
        tarjetas.flatten().filter_map(|t| std::fs::read_to_string(t.path().join("device/vendor")).ok()).collect();
    !marcas.is_empty()
        && marcas.iter().all(|m| m.trim() == "0x10de")
        && std::path::Path::new(SOLO_NVIDIA).exists()
        && std::env::var_os(CONTROLADORES).is_none()
}

/// Los programas que se abran desde aquí no tienen que heredar lo del controlador.
pub fn sin_heredar(orden: &mut Command) -> &mut Command {
    if std::env::var_os(CONTROLADORES).is_some_and(|v| v == SOLO_NVIDIA) {
        orden.env_remove(CONTROLADORES);
    }
    orden
}

impl Gl {
    /// Hay que llamarla antes de crear ningún hilo.
    pub fn nuevo(conexion: &Connection) -> Result<Self, String> {
        if todo_nvidia() {
            // SAFETY: todavía no hay más hilos que lean las variables.
            unsafe { std::env::set_var(CONTROLADORES, SOLO_NVIDIA) };
        }
        let egl = egl::Instance::new(egl::Static);
        let puntero = conexion.backend().display_ptr() as *mut c_void;
        let error = |que: &str, e: egl::Error| format!("{que}: {e}");
        // SAFETY: el puntero es el wl_display de la conexión, que vive tanto como el programa.
        let pantalla = unsafe { egl.get_platform_display(EGL_PLATFORM_WAYLAND, puntero, &[egl::ATTRIB_NONE]) }
            .map_err(|e| error("eglGetPlatformDisplay", e))?;
        egl.initialize(pantalla).map_err(|e| error("eglInitialize", e))?;
        egl.bind_api(egl::OPENGL_ES_API).map_err(|e| error("eglBindAPI", e))?;
        let atributos = [
            egl::SURFACE_TYPE,
            egl::WINDOW_BIT,
            egl::RENDERABLE_TYPE,
            egl::OPENGL_ES3_BIT,
            egl::RED_SIZE,
            8,
            egl::GREEN_SIZE,
            8,
            egl::BLUE_SIZE,
            8,
            egl::ALPHA_SIZE,
            8,
            egl::NONE,
        ];
        let config = egl
            .choose_first_config(pantalla, &atributos)
            .map_err(|e| error("eglChooseConfig", e))?
            .ok_or("no hay una configuración de EGL que sirva")?;
        let contexto = egl
            .create_context(pantalla, config, None, &[egl::CONTEXT_CLIENT_VERSION, 3, egl::NONE])
            .map_err(|e| error("eglCreateContext", e))?;
        let mut gl = Self { egl, pantalla, config, contexto, pintor: None };
        // Sin ventana todavía, para que la primera no tenga que esperar. Si el controlador no deja, se hace con ella.
        if gl.egl.make_current(pantalla, None, None, Some(contexto)).is_ok() {
            gl.preparar()?;
        }
        Ok(gl)
    }

    pub fn lienzo(&mut self, superficie: &WlSurface, ancho: u32, alto: u32) -> Result<Lienzo, String> {
        let ventana = WlEglSurface::new(superficie.id(), ancho as i32, alto as i32).map_err(|e| e.to_string())?;
        // SAFETY: `ventana` se guarda junto a la superficie y se suelta después de ella.
        let superficie = unsafe {
            self.egl.create_platform_window_surface(
                self.pantalla,
                self.config,
                ventana.ptr() as *mut c_void,
                &[egl::ATTRIB_NONE],
            )
        }
        .map_err(|e| format!("eglCreatePlatformWindowSurface: {e}"))?;
        self.activar(superficie)?;
        // El ritmo lo marcan los avisos de cuadro de Wayland, no la espera del controlador.
        let _ = self.egl.swap_interval(self.pantalla, 0);
        self.preparar()?;
        Ok(Lienzo { superficie, ventana, ancho, alto })
    }

    fn preparar(&mut self) -> Result<(), String> {
        if self.pintor.is_some() {
            return Ok(());
        }
        // SAFETY: el contexto acaba de quedar activo en este hilo.
        let gl = unsafe {
            glow::Context::from_loader_function(|n| {
                self.egl.get_proc_address(n).map_or(std::ptr::null(), |f| f as *const c_void)
            })
        };
        self.pintor = Some(Painter::new(Arc::new(gl), "", None, true).map_err(|e| e.to_string())?);
        Ok(())
    }

    pub fn lado_mayor(&self) -> usize {
        self.pintor.as_ref().map_or(2048, Painter::max_texture_side)
    }

    /// Deja la ventana activa entera de un color.
    pub fn llenar(&self, medida: [u32; 2], color: Color32) {
        if let Some(p) = &self.pintor {
            p.clear(medida, color.to_array().map(|c| c as f32 / 255.0));
        }
    }

    /// Pinta en la ventana activa.
    pub fn pintar(&mut self, medida: [u32; 2], escala: f32, formas: &[ClippedPrimitive], letras: &mut TexturesDelta) {
        if let Some(p) = &mut self.pintor {
            p.clear(medida, [0.0; 4]);
            p.paint_and_update_textures(medida, escala, formas, letras);
        }
    }

    fn activar(&self, superficie: egl::Surface) -> Result<(), String> {
        self.egl
            .make_current(self.pantalla, Some(superficie), Some(superficie), Some(self.contexto))
            .map_err(|e| format!("eglMakeCurrent: {e}"))
    }

    pub fn usar(&self, lienzo: &Lienzo) -> Result<(), String> {
        self.activar(lienzo.superficie)
    }

    pub fn mostrar(&self, lienzo: &Lienzo) -> Result<(), String> {
        self.egl.swap_buffers(self.pantalla, lienzo.superficie).map_err(|e| format!("eglSwapBuffers: {e}"))
    }

    /// El contexto y el pintor siguen para las demás.
    pub fn soltar(&self, lienzo: Lienzo) {
        _ = self.egl.make_current(self.pantalla, None, None, None);
        _ = self.egl.destroy_surface(self.pantalla, lienzo.superficie);
    }

    pub fn acabar(mut self) {
        if self.egl.make_current(self.pantalla, None, None, Some(self.contexto)).is_ok()
            && let Some(mut p) = self.pintor.take()
        {
            p.destroy();
        }
    }
}

impl Lienzo {
    pub fn medir(&mut self, ancho: u32, alto: u32) {
        (self.ancho, self.alto) = (ancho, alto);
        self.ventana.resize(ancho as i32, alto as i32, 0, 0);
    }
}

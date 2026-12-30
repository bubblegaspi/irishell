//! Lo que ha llegado del teclado y del ratón a una ventana desde su último cuadro.

use egui::{Pos2, Vec2};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym as K};

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Tecla {
    Escape,
    Aceptar,
    Izquierda,
    Derecha,
    Arriba,
    Abajo,
    Borrar,
    Suprimir,
    Inicio,
    Fin,
    RePag,
    AvPag,
    Letra(char),
    #[default]
    Otra,
}

impl Tecla {
    pub fn de(e: &KeyEvent) -> Self {
        match e.keysym {
            K::Escape => Self::Escape,
            K::Return | K::KP_Enter | K::space => Self::Aceptar,
            K::Left | K::ISO_Left_Tab => Self::Izquierda,
            K::Right | K::Tab => Self::Derecha,
            K::Up => Self::Arriba,
            K::Down => Self::Abajo,
            K::BackSpace => Self::Borrar,
            K::Delete => Self::Suprimir,
            K::Home => Self::Inicio,
            K::End => Self::Fin,
            K::Page_Up => Self::RePag,
            K::Page_Down => Self::AvPag,
            _ => match e.utf8.as_deref().and_then(|s| s.chars().next()) {
                Some(c) if !c.is_control() => Self::Letra(c),
                _ => Self::Otra,
            },
        }
    }
}

#[derive(Default)]
pub struct Pulsada {
    pub cual: Tecla,
    pub repetida: bool,
    /// Lo que escribe, también con tildes de dos pulsaciones.
    pub texto: String,
    pub control: bool,
    pub mayus: bool,
}

#[derive(Default)]
pub struct Entrada {
    pub raton: Option<Pos2>,
    /// Se ha movido de verdad: no vale que la ventana haya salido debajo de él.
    pub movido: bool,
    pub clics: Vec<Pos2>,
    pub derechos: Vec<Pos2>,
    /// Con el botón de en medio.
    pub medios: Vec<Pos2>,
    /// Los pasos que ha dado la rueda; hacia arriba, positivos. Los paneles táctiles dan trozos.
    pub rueda: f32,
    /// Donde se apretó, mientras no se suelte.
    pub abajo: Option<Pos2>,
    /// Lo que se ha soltado: dónde se apretó y dónde se ha soltado.
    pub sueltas: Vec<(Pos2, Pos2)>,
    pub teclas: Vec<Pulsada>,
}

impl Entrada {
    /// Lo de este cuadro. El ratón sigue donde y como está.
    pub fn sacar(&mut self) -> Self {
        let (raton, abajo) = (self.raton, self.abajo);
        std::mem::replace(self, Self { raton, abajo, ..Self::default() })
    }

    /// Lo mismo, visto desde ese punto.
    pub fn desde(mut self, d: Vec2) -> Self {
        self.raton.iter_mut().chain(&mut self.abajo).for_each(|p| *p -= d);
        self.clics.iter_mut().chain(&mut self.derechos).chain(&mut self.medios).for_each(|p| *p -= d);
        self.sueltas.iter_mut().for_each(|(a, b)| (*a, *b) = (*a - d, *b - d));
        self
    }
}

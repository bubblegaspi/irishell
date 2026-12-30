//! Las letras que no tiene Inter (emojis, chino, árabe…): se buscan entre las del equipo cuando hace falta una.

use egui::epaint::text::{FallbackRequest, FontInsert};
use egui::{Context, FontData};
use std::fs::File;
use std::process::{Command, Stdio};
use std::sync::Arc;

pub fn poner(ctx: &Context) {
    ctx.add_font_provider(Arc::new(|p: &FallbackRequest<'_>| buscar(p.cluster)));
}

/// La de los emojis del equipo.
pub fn de_emojis() -> Option<FontData> {
    leer("emoji").map(|f| f.1)
}

fn buscar(cual: &str) -> Option<FontInsert> {
    let c = cual.chars().next()?;
    let familia = if emojis::get(cual).is_some() { "emoji" } else { "Noto Sans" };
    let (nombre, datos) = leer(&format!("{familia}:charset={:x}", c as u32))?;
    Some(FontInsert::new(&nombre, datos, Vec::new()))
}

/// La que dé `fc-match` para eso, con un nombre para reconocerla.
fn leer(cual: &str) -> Option<(String, FontData)> {
    let o = Command::new("fc-match")
        .args(["-f", "%{index}\t%{file}", cual])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let o = String::from_utf8(o.ok()?.stdout).ok()?;
    let (cara, archivo) = o.split_once('\t')?;
    // Lo de arriba del número es qué variante de una fuente variable, que no hace falta.
    let cara = cara.parse::<u32>().ok()? & 0xffff;
    // SAFETY: las fuentes del equipo no se escriben encima: al actualizarse, se cambia el archivo por otro.
    let m = unsafe { memmap2::Mmap::map(&File::open(archivo).ok()?) }.ok()?;
    Some((format!("{archivo}#{cara}"), FontData::from_blob(Arc::new(m), cara)))
}

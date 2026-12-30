//! Colores escritos `#rrggbb`.

use egui::Color32;

/// Uno que no se entienda sale gris.
pub fn leer(s: &str) -> Color32 {
    Color32::from_hex(s).unwrap_or(Color32::from_gray(128))
}

pub fn mezcla(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

pub fn con_alfa(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Como `mezcla`, pero también con la transparencia.
pub fn entre(a: Color32, b: Color32, t: f32) -> Color32 {
    if t <= 0.0 { a } else { a.lerp_to_gamma(b, t.min(1.0)) }
}

/// Tono, saturación y luz, de 0 a 1.
pub fn hsl(c: Color32) -> [f32; 3] {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0);
    let (alto, bajo) = (r.max(g).max(b), r.min(g).min(b));
    let (d, l) = (alto - bajo, (alto + bajo) / 2.0);
    if d < 1e-6 {
        return [0.0, 0.0, l];
    }
    let h = if alto == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if alto == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h / 6.0, d / (1.0 - (2.0 * l - 1.0).abs()), l]
}

pub fn de_hsl([h, s, l]: [f32; 3]) -> Color32 {
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h * 12.0) % 12.0;
        ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    };
    Color32::from_rgb(f(0.0), f(8.0), f(4.0))
}

/// El color de una carátula, movido hasta donde se lee sobre el cristal.
pub fn legible([h, s, l]: [f32; 3], claro: bool) -> Color32 {
    de_hsl([h, s.clamp(0.45, 0.9), if claro { l.min(0.42) } else { l.clamp(0.68, 0.8) }])
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn va_y_vuelve_de_hsl() {
        for c in [[255, 0, 0], [12, 200, 90], [30, 60, 240], [128, 128, 128], [0, 0, 0], [255, 255, 255]] {
            let c = Color32::from_rgb(c[0], c[1], c[2]);
            assert_eq!(de_hsl(hsl(c)), c);
        }
    }
}

//! Las cuentas y conversiones, que las hace `qalc`, y los tiempos de un temporizador.

use std::process::{Command, Stdio};

/// Lo que se ha escrito parece una cuenta o una conversión, aunque no lleve `=` delante.
pub fn es_cuenta(q: &str) -> bool {
    let q = q.trim().to_lowercase();
    if !q.chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    let c: Vec<char> = q.chars().filter(|c| *c != ' ').collect();
    let numero = |c: &char| c.is_ascii_digit() || matches!(c, ')' | '%');
    let entre_numeros = c
        .windows(3)
        .any(|v| numero(&v[0]) && "+-*/^x×÷".contains(v[1]) && (v[2].is_ascii_digit() || v[2] == '(' || v[2] == '-'));
    // `2026-12-29` es una fecha, y `1/2` de un nombre, una cuenta.
    let fecha = c.iter().filter(|c| **c == '-').count() > 1 && c.iter().all(|c| c.is_ascii_digit() || *c == '-');
    let empieza = q.starts_with(|c: char| c.is_ascii_digit() || c == '(' || c == '-');
    let palabras: Vec<&str> = q.split_whitespace().collect();
    let convierte = palabras.len() >= 3 && matches!(palabras[palabras.len() - 2], "en" | "a" | "to");
    let porciento = q.contains("% de ") || q.contains("% of ");
    let funcion = ["sqrt(", "raiz(", "sin(", "cos(", "log(", "ln("].iter().any(|f| q.starts_with(f));
    funcion || (empieza && !fecha && (entre_numeros || convierte || porciento))
}

/// Como lo entiende `qalc`: «15% de 45990» y «20 usd en clp».
pub fn para_qalc(q: &str) -> String {
    let mut v: Vec<String> = q.split_whitespace().map(str::to_owned).collect();
    let n = v.len();
    if n >= 3 && matches!(v[n - 2].to_lowercase().as_str(), "en" | "a") {
        v[n - 2] = "to".into();
    }
    let mut s = v.join(" ");
    for de in ["% de ", "% of "] {
        if let Some(i) = s.find(de) {
            let desde = s[..i].rfind(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).map_or(0, |j| j + 1);
            s = format!("{}({}/100)*{}", &s[..desde], &s[desde..i], &s[i + de.len()..]);
        }
    }
    s.replace('×', "*").replace('÷', "/").replace("raiz(", "sqrt(")
}

/// Tarda unas décimas: se llama desde otro hilo.
pub fn calcular(q: &str) -> Option<String> {
    let o = Command::new("qalc")
        .args(["-t", "-m", "1500", "--", &para_qalc(q)])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let r = String::from_utf8_lossy(&o.stdout);
    // Antes del resultado puede poner avisos.
    let r = r.lines().rfind(|l| !l.trim().is_empty())?.trim();
    (o.status.success() && !r.starts_with("error") && !r.starts_with("warning")).then(|| r.to_owned())
}

/// «10m pizza», «1h30m», «90 s té»: los segundos y el rótulo.
pub fn temporizador(q: &str) -> Option<(u64, String)> {
    let mut resto = q.trim();
    let mut segundos = 0u64;
    let mut ultima = u64::MAX;
    loop {
        let cifras = resto.len() - resto.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if cifras == 0 {
            break;
        }
        let Ok(n) = resto[..cifras].parse::<u64>() else { return None };
        let tras = resto[cifras..].trim_start();
        let letras = tras.len() - tras.trim_start_matches(|c: char| c.is_ascii_alphabetic()).len();
        let vale = match tras[..letras].to_ascii_lowercase().as_str() {
            "h" | "hora" | "horas" => 3600,
            "m" | "min" | "mins" | "minuto" | "minutos" => 60,
            "s" | "seg" | "segundo" | "segundos" => 1,
            _ => break,
        };
        // De mayor a menor, y cada una una vez.
        if vale >= ultima {
            return None;
        }
        ultima = vale;
        segundos = segundos.saturating_add(n.saturating_mul(vale));
        resto = tras[letras..].trim_start();
    }
    (1..=24 * 3600).contains(&segundos).then(|| (segundos, resto.to_owned()))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn distingue_una_cuenta() {
        for q in ["2+2", "15% de 45990", "3 * (4+1)", "20 usd en clp", "1024/8", "sqrt(16)", "5 km a millas"] {
            assert!(es_cuenta(q), "{q}");
        }
        for q in ["steam", "7zip", "2026-12-29", "portal 2", "gta-5", "10m pizza", "mp4 a gif"] {
            assert!(!es_cuenta(q), "{q}");
        }
    }

    #[test]
    fn se_la_dice_a_qalc() {
        assert_eq!(para_qalc("15% de 45990"), "(15/100)*45990");
        assert_eq!(para_qalc("20 usd en clp"), "20 usd to clp");
        assert_eq!(para_qalc("2×3"), "2*3");
    }

    #[test]
    fn entiende_un_tiempo() {
        assert_eq!(temporizador("10m pizza"), Some((600, "pizza".into())));
        assert_eq!(temporizador("1h30m"), Some((5400, String::new())));
        assert_eq!(temporizador("90 s té verde"), Some((90, "té verde".into())));
        for q in ["10", "pizza", "30m 1h", "0m", "100h", "7zip"] {
            assert_eq!(temporizador(q), None, "{q}");
        }
    }
}

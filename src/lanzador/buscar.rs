//! Cuánto se parece un nombre a lo que se escribe. Sin mayúsculas ni tildes, y perdonando una letra mal.

/// En minúsculas y sin tildes: cada letra sigue siendo una, así las posiciones valen en los dos.
pub fn plano(s: &str) -> String {
    s.chars().map(letra).collect()
}

fn letra(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        c => c,
    }
}

/// Un nombre preparado para buscar en él.
#[derive(Clone, Default, Debug)]
pub struct Texto {
    letras: Vec<char>,
    plano: String,
    /// Dónde empieza cada palabra, contando letras. También en `LibreOffice` o `VSCode`.
    palabras: Vec<usize>,
}

impl Texto {
    pub fn de(s: &str) -> Self {
        let original: Vec<char> = s.chars().collect();
        let letras: Vec<char> = original.iter().map(|c| letra(*c)).collect();
        let palabras = (0..original.len())
            .filter(|&i| {
                let c = original[i];
                if !c.is_alphanumeric() {
                    return false;
                }
                let Some(&a) = i.checked_sub(1).and_then(|a| original.get(a)) else { return true };
                !a.is_alphanumeric()
                    || (c.is_uppercase() && a.is_lowercase())
                    || (c.is_uppercase() && a.is_uppercase() && original.get(i + 1).is_some_and(|s| s.is_lowercase()))
                    || (c.is_ascii_digit() != a.is_ascii_digit())
            })
            .collect();
        Self { plano: letras.iter().collect(), letras, palabras }
    }

    pub fn vacio(&self) -> bool {
        self.letras.is_empty()
    }

    /// Lo bien que casa todo lo escrito (ya en plano). Con varias palabras, tienen que estar todas.
    pub fn nota(&self, consulta: &str) -> Option<i32> {
        if consulta.is_empty() || self.vacio() {
            return None;
        }
        if let Some(n) = self.una(consulta) {
            return Some(n);
        }
        let mut peor = i32::MAX;
        let mut cuantas = 0;
        for p in consulta.split_whitespace() {
            peor = peor.min(self.una(p)?);
            cuantas += 1;
        }
        (cuantas > 1).then_some(peor - 20)
    }

    fn una(&self, q: &str) -> Option<i32> {
        let largo = q.chars().count() as i32;
        let sobra = (self.letras.len() as i32 - largo).clamp(0, 60);
        if self.plano == q {
            return Some(1000);
        }
        if self.plano.starts_with(q) {
            return Some(900 - sobra);
        }
        let desde = |i: usize| self.letras[i..].iter().copied();
        let empieza = |i: usize, q: &str| {
            let mut l = desde(i);
            q.chars().all(|c| l.next() == Some(c))
        };
        if let Some(n) = self.palabras.iter().position(|&i| empieza(i, q)) {
            return Some(800 - sobra - n as i32 * 4);
        }
        // Las iniciales: «vsc», «obs».
        if largo >= 2 {
            let iniciales: String = self.palabras.iter().map(|&i| self.letras[i]).collect();
            if iniciales.starts_with(q) {
                return Some(720 - sobra);
            }
            if let Some(i) = self.plano.find(q) {
                return Some(600 - (i as i32).min(80) - sobra / 4);
            }
            if let Some(n) = self.salteadas(q) {
                return Some(n);
            }
        }
        (largo >= 4 && self.palabras.iter().any(|&i| casi(q, desde(i)))).then_some(300 - sobra)
    }

    /// Letras en orden, cada una pegada a la anterior o al principio de una palabra: «libwri», «gchrome».
    fn salteadas(&self, q: &str) -> Option<i32> {
        let q: Vec<char> = q.chars().filter(|c| *c != ' ').collect();
        fn seguir(t: &Texto, q: &[char], desde: usize, saltos: i32) -> Option<i32> {
            let Some((&c, resto)) = q.split_first() else { return Some(saltos) };
            let pegada = (desde > 0 && t.letras.get(desde) == Some(&c)).then_some((desde, 0));
            let inicios = t.palabras.iter().filter(|&&i| i >= desde && t.letras[i] == c).map(|&i| (i, 1));
            pegada.into_iter().chain(inicios).find_map(|(i, salto)| seguir(t, resto, i + 1, saltos + salto))
        }
        let saltos = seguir(self, &q, 0, 0)?;
        Some(500 - saltos * 25 - (self.letras.len() as i32).min(60))
    }
}

/// `q` es el principio de `t` salvo por una letra cambiada, de más, de menos o dos en el orden contrario.
fn casi(q: &str, t: impl Iterator<Item = char>) -> bool {
    let q: Vec<char> = q.chars().collect();
    let t: Vec<char> = t.take(q.len() + 1).collect();
    let i = q.iter().zip(&t).take_while(|(a, b)| a == b).count();
    // La primera letra casi nunca se falla, y sin ella casaría cualquier cosa.
    if i == 0 {
        return false;
    }
    if i == q.len() {
        return true;
    }
    let sigue = |a: usize, b: usize| a <= q.len() && b <= t.len() && t[b..].starts_with(&q[a..]);
    sigue(i + 1, i + 1)
        || sigue(i + 1, i)
        || sigue(i, i + 1)
        || (i + 1 < q.len() && i + 1 < t.len() && q[i] == t[i + 1] && q[i + 1] == t[i] && sigue(i + 2, i + 2))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn nota(nombre: &str, q: &str) -> Option<i32> {
        Texto::de(nombre).nota(&plano(q))
    }

    #[test]
    fn ordena_de_mejor_a_peor() {
        let n = |nombre, q| nota(nombre, q).unwrap();
        assert!(n("Steam", "steam") > n("Steam", "ste"));
        assert!(n("Steam", "ste") > n("Heroic Stereo", "ste"));
        assert!(n("Heroic Stereo", "ste") > n("Kvantum System Test", "ste"));
        assert!(n("Visual Studio Code", "vsc") > n("Visual Studio Code", "isual"));
        assert!(n("OBS Studio", "obs") > n("Jobs", "obs"));
    }

    #[test]
    fn entiende_como_se_escribe_de_verdad() {
        for (nombre, q) in [
            ("Configuración", "configuracion"),
            ("Firefox", "fierfox"),
            ("Firefox", "firefix"),
            ("Discord", "disord"),
            ("LibreOffice Writer", "libwri"),
            ("LibreOffice Writer", "writer libre"),
            ("Google Chrome", "gchrome"),
            ("VSCode", "code"),
        ] {
            assert!(nota(nombre, q).is_some(), "{nombre} con {q}");
        }
    }

    #[test]
    fn no_casa_con_cualquier_cosa() {
        for (nombre, q) in [("Steam", "x"), ("Steam", "zz"), ("Files", "steam"), ("Kitty", "kde"), ("Dolphin", "lpn")] {
            assert_eq!(nota(nombre, q), None, "{nombre} con {q}");
        }
    }
}

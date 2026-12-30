//! El número del volumen, que rueda al cambiar: sube si el volumen sube y baja si baja. Cada cifra va por su cuenta, y
//! la que no cambia no se mueve.

use crate::animar::{Curva, Paso};

/// Lo que tarda un número en llegar a su sitio.
const DURA: f32 = 0.3;
/// Al salir el aviso espera a que la tarjeta se vea.
const ESPERA: f64 = 0.1;

/// Las que caben: hasta 9999.
pub const CIFRAS: usize = 4;
/// Donde el número no llega.
const HUECO: i32 = -1;

/// La cifra de `n` en ese sitio: 0 las unidades, 1 las decenas…
fn cifra(n: i32, sitio: usize) -> i32 {
    let peso = 10_i32.pow(sitio as u32);
    if sitio > 0 && n < peso { HUECO } else { n / peso % 10 }
}

/// Un número, con una rueda por cifra.
#[derive(Clone, Copy)]
pub struct Numero {
    n: i32,
    ruedas: [Rueda; CIFRAS],
}

impl Numero {
    pub fn quieto(n: i32) -> Self {
        let n = n.clamp(0, 9999);
        Self { n, ruedas: std::array::from_fn(|i| Rueda::quieta(cifra(n, i))) }
    }

    /// El sentido lo pone el número entero: de 58 a 60 el 8 sube hasta el 0.
    pub fn ir(&mut self, n: i32, ahora: f64) {
        let n = n.clamp(0, 9999);
        if n == self.n {
            return;
        }
        let sentido = if n > self.n { 1.0 } else { -1.0 };
        self.n = n;
        for (i, r) in self.ruedas.iter_mut().enumerate() {
            r.ir(cifra(n, i), sentido, ahora);
        }
    }

    pub fn estrenar(&mut self, ahora: f64) {
        self.ruedas.iter_mut().for_each(|r| r.estrenar(ahora));
    }

    pub fn sigue(&self, ahora: f64) -> bool {
        self.ruedas.iter().any(|r| r.sigue(ahora))
    }

    /// Cuántas cifras tiene.
    pub fn largo(&self) -> usize {
        (0..CIFRAS).take_while(|i| cifra(self.n, *i) != HUECO).count()
    }

    /// Lo que se ve en ese sitio, cada cifra con cuánto está más abajo (en huecos; negativo, más arriba).
    pub fn ver(&self, sitio: usize, ahora: f64) -> impl Iterator<Item = (i32, f32)> + use<> {
        self.ruedas[sitio].ver(ahora).into_iter().flatten().filter(|v| v.0 != HUECO)
    }
}

/// Una cifra: la que se va y la que llega. Con los cambios seguidos no se forma cola: la que llega es siempre la última.
#[derive(Clone, Copy)]
struct Rueda {
    sale: i32,
    entra: i32,
    /// 1 si el número sube, -1 si baja.
    sentido: f32,
    /// Lo que le falta a la que llega, en huecos: 1 es una cifra entera de distancia.
    resto: Paso,
}

impl Rueda {
    fn quieta(n: i32) -> Self {
        Self { sale: n, entra: n, sentido: 1.0, resto: Paso::fijo(0.0) }
    }

    fn ir(&mut self, n: i32, sentido: f32, ahora: f64) {
        if n == self.entra {
            return;
        }
        let resto = self.resto.en(ahora);
        let desde = if n == self.sale && resto > 0.0 && sentido != self.sentido {
            // Se da la vuelta: las dos siguen donde estaban.
            (self.sale, self.entra) = (self.entra, n);
            (1.0 - resto).max(0.0)
        } else if resto >= 0.5 && sentido == self.sentido {
            // La que llegaba casi no se veía: cambia sin volver a empezar.
            self.entra = n;
            return;
        } else {
            let desde = if sentido == self.sentido { 1.0 + resto } else { (1.0 - resto).max(0.0) };
            (self.sale, self.entra) = (self.entra, n);
            desde
        };
        self.sentido = sentido;
        self.lanzar(desde, ahora);
    }

    fn lanzar(&mut self, desde: f32, ahora: f64) {
        self.resto = Paso::fijo(desde);
        self.resto.ir(0.0, ahora, DURA, Curva::Llegar);
    }

    /// La tarjeta se empieza a ver ahora: el cambio se enseña desde el principio.
    fn estrenar(&mut self, ahora: f64) {
        if self.sale != self.entra {
            self.lanzar(1.0, ahora + ESPERA);
        }
    }

    fn sigue(&self, ahora: f64) -> bool {
        self.resto.sigue(ahora)
    }

    fn ver(&self, ahora: f64) -> [Option<(i32, f32)>; 2] {
        let resto = self.resto.en(ahora);
        if resto <= 0.0 {
            return [Some((self.entra, 0.0)), None];
        }
        [Some((self.sale, (resto - 1.0) * self.sentido)), Some((self.entra, resto * self.sentido))]
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Lo que se ve en cada sitio, de las unidades en adelante.
    fn ve(r: &Numero, ahora: f64) -> Vec<Vec<(i32, f32)>> {
        (0..CIFRAS).map(|i| r.ver(i, ahora).collect()).collect()
    }

    #[test]
    fn solo_ruedan_las_que_cambian() {
        let mut r = Numero::quieto(50);
        r.ir(52, 1.0);
        assert_eq!(ve(&r, 1.0)[..2], [vec![(0, 0.0), (2, 1.0)], vec![(5, 0.0)]]);
        let mut r = Numero::quieto(58);
        r.ir(60, 1.0);
        assert_eq!(ve(&r, 1.0)[..2], [vec![(8, 0.0), (0, 1.0)], vec![(5, 0.0), (6, 1.0)]]);
        r.ir(58, 3.0);
        assert_eq!(ve(&r, 3.0)[..2], [vec![(0, 0.0), (8, -1.0)], vec![(6, 0.0), (5, -1.0)]]);
    }

    #[test]
    fn las_cifras_que_aparecen_y_se_van() {
        let mut r = Numero::quieto(95);
        r.ir(100, 1.0);
        assert_eq!((r.largo(), ve(&r, 1.0)[2].clone()), (3, vec![(1, 1.0)]));
        r.ir(95, 3.0);
        assert_eq!((r.largo(), ve(&r, 3.0)[2].clone()), (2, vec![(1, 0.0)]));
        assert!(ve(&r, 4.0)[2].is_empty());
    }

    #[test]
    fn los_cambios_seguidos_no_saltan_ni_se_atrasan() {
        let mut r = Numero::quieto(0);
        // Cada 40 ms, como al dejar la tecla pulsada: lo que se ve sigue donde estaba, salvo una cifra que aún casi no
        // se veía, que deja su sitio a la nueva.
        let mut ahora = 1.0;
        for n in 1..=30 {
            let antes = ve(&r, ahora);
            r.ir(n * 5, ahora);
            for (sitio, antes) in antes.into_iter().enumerate() {
                for (c, abajo) in antes {
                    // La misma cifra puede volver a entrar por el otro lado: se busca la que siga en su sitio.
                    let sigue = r.ver(sitio, ahora).any(|v| v.0 == c && (v.1 - abajo).abs() < 1e-5);
                    assert!(sigue || abajo.abs() >= 0.5, "{n}: {c} estaba en {abajo}");
                }
            }
            ahora += 0.04;
        }
        assert_eq!(ve(&r, ahora + 1.0)[..3], [vec![(0, 0.0)], vec![(5, 0.0)], vec![(1, 0.0)]]);
    }

    #[test]
    fn darse_la_vuelta_no_salta() {
        let mut r = Numero::quieto(50);
        r.ir(55, 1.0);
        let antes = ve(&r, 1.03);
        r.ir(50, 1.03);
        let despues = ve(&r, 1.03);
        for (c, abajo) in antes[0].iter() {
            assert!(despues[0].iter().any(|v| v.0 == *c && (v.1 - abajo).abs() < 1e-5));
        }
    }
}

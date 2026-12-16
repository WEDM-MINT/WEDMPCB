//! Bezstratny odczyt S-wyrazen KiCada: kazdy wezel pamieta swoje miejsce (bajty) w tekscie pliku.
//! Dzieki temu zmiana (np. przesuniecie czesci) podmienia tylko ten kawalek tekstu, a reszta pliku zostaje
//! co do znaku - KiCad otwiera plik dokladnie taki, jaki zapisal (zasada 1 w docs/BUDOWA.md).

#[derive(Clone, Debug)]
pub enum Wezel {
    Lista { od: usize, do_: usize, dzieci: Vec<Wezel> },
    Atom { od: usize, do_: usize, tekst: String, cytat: bool },
}

impl Wezel {
    pub fn zakres(&self) -> (usize, usize) {
        match self { Wezel::Lista { od, do_, .. } | Wezel::Atom { od, do_, .. } => (*od, *do_) }
    }
    pub fn dzieci(&self) -> &[Wezel] {
        match self { Wezel::Lista { dzieci, .. } => dzieci, _ => &[] }
    }
    /// Nazwa listy (pierwszy atom), np. "footprint".
    pub fn nazwa(&self) -> &str {
        match self.dzieci().first() { Some(Wezel::Atom { tekst, .. }) => tekst, _ => "" }
    }
    pub fn jest_atom(&self) -> bool { matches!(self, Wezel::Atom { .. }) }
    pub fn tekst(&self) -> Option<&str> {
        match self { Wezel::Atom { tekst, .. } => Some(tekst), _ => None }
    }
    /// i-ty element listy jako tekst (0 = nazwa).
    pub fn atom(&self, i: usize) -> Option<&str> { self.dzieci().get(i).and_then(|w| w.tekst()) }
    pub fn liczba(&self, i: usize) -> Option<f64> { self.atom(i).and_then(|t| t.parse().ok()) }
    /// Pierwsze dziecko-lista o nazwie.
    pub fn dziecko(&self, nazwa: &str) -> Option<&Wezel> {
        self.dzieci().iter().find(|d| !d.jest_atom() && d.nazwa() == nazwa)
    }
    pub fn wszystkie<'a>(&'a self, nazwa: &'a str) -> impl Iterator<Item = &'a Wezel> + 'a {
        self.dzieci().iter().filter(move |d| !d.jest_atom() && d.nazwa() == nazwa)
    }
    /// Czy lista zawiera atom (np. `(layers "F.Cu" ...)`, `(justify left mirror)`).
    pub fn ma_atom(&self, t: &str) -> bool { self.dzieci().iter().skip(1).any(|d| d.tekst() == Some(t)) }
    /// Wartosc `(nazwa X)` jako tekst.
    pub fn wartosc(&self, nazwa: &str) -> Option<&str> { self.dziecko(nazwa).and_then(|d| d.atom(1)) }
    /// `(nazwa x y)` jako punkt.
    pub fn punkt(&self, nazwa: &str) -> Option<[f64; 2]> {
        let d = self.dziecko(nazwa)?;
        Some([d.liczba(1)?, d.liczba(2)?])
    }
    /// Odwiedza wszystkie wezly-listy (w glab), z rodzicem.
    pub fn odwiedz<'a>(&'a self, f: &mut dyn FnMut(&'a Wezel, Option<&'a Wezel>)) {
        fn idz<'a>(w: &'a Wezel, r: Option<&'a Wezel>, f: &mut dyn FnMut(&'a Wezel, Option<&'a Wezel>)) {
            if w.jest_atom() { return; }
            f(w, r);
            for d in w.dzieci() { idz(d, Some(w), f); }
        }
        idz(self, None, f);
    }
}

/// Czyta caly plik. Blad zawiera numer linii.
pub fn czytaj(t: &str) -> Result<Wezel, String> {
    let b = t.as_bytes();
    let mut i = 0;
    let mut stos: Vec<(usize, Vec<Wezel>)> = vec![];
    let mut korzen = None;
    let linia = |i: usize| t[..i.min(t.len())].matches('\n').count() + 1;
    while i < b.len() {
        let c = b[i];
        match c {
            b' ' | b'\t' | b'\n' | b'\r' => i += 1,
            b'(' => { stos.push((i, vec![])); i += 1; }
            b')' => {
                let (od, dzieci) = stos.pop().ok_or_else(|| format!("linia {}: nadmiarowy nawias ')'", linia(i)))?;
                let w = Wezel::Lista { od, do_: i + 1, dzieci };
                i += 1;
                match stos.last_mut() {
                    Some((_, d)) => d.push(w),
                    None => {
                        if korzen.is_some() { return Err(format!("linia {}: drugi wezel glowny", linia(od))); }
                        korzen = Some(w);
                    }
                }
            }
            b'"' => {
                let od = i;
                i += 1;
                let mut s = Vec::new();
                loop {
                    if i >= b.len() { return Err(format!("linia {}: niezamkniety cudzyslow", linia(od))); }
                    match b[i] {
                        b'\\' if i + 1 < b.len() => {
                            let n = b[i + 1];
                            s.push(match n { b'n' => b'\n', b't' => b'\t', b'r' => b'\r', x => x });
                            i += 2;
                        }
                        b'"' => { i += 1; break; }
                        x => { s.push(x); i += 1; }
                    }
                }
                let w = Wezel::Atom { od, do_: i, tekst: String::from_utf8_lossy(&s).into_owned(), cytat: true };
                stos.last_mut().ok_or_else(|| format!("linia {}: tekst poza nawiasem", linia(od)))?.1.push(w);
            }
            _ => {
                let od = i;
                while i < b.len() && !matches!(b[i], b' ' | b'\t' | b'\n' | b'\r' | b'(' | b')' | b'"') { i += 1; }
                let w = Wezel::Atom { od, do_: i, tekst: t[od..i].to_string(), cytat: false };
                stos.last_mut().ok_or_else(|| format!("linia {}: tekst poza nawiasem", linia(od)))?.1.push(w);
            }
        }
    }
    if let Some((od, _)) = stos.last() { return Err(format!("linia {}: niezamkniety nawias", linia(*od))); }
    korzen.ok_or_else(|| "pusty plik".to_string())
}

/// Tekst w cudzyslowie wg zasad KiCada.
pub fn cytuj(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '\n' => o.push_str("\\n"), x => o.push(x) }
    }
    o.push('"');
    o
}

/// Liczba tak, jak pisze ja KiCad: bez zbednych zer, najwyzej 6 miejsc po przecinku.
pub fn liczba(v: f64) -> String {
    let v = if v.abs() < 5e-7 { 0.0 } else { v };
    let mut s = format!("{:.6}", v);
    while s.contains('.') && (s.ends_with('0') || s.ends_with('.')) { s.pop(); }
    if s == "-0" { s = "0".into(); }
    s
}

/// Podmiany tekstu: (od, do, nowy). Stosowane od konca, zakresy nie moga na siebie nachodzic.
pub fn podmien(t: &str, mut p: Vec<(usize, usize, String)>) -> Result<String, String> {
    p.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    for w in p.windows(2) {
        if w[1].0 < w[0].1 { return Err("wewnetrzny blad: nachodzace zmiany w pliku".into()); }
    }
    let mut o = String::with_capacity(t.len() + 1024);
    let mut poz = 0;
    for (od, do_, nowy) in p {
        o.push_str(&t[poz..od]);
        o.push_str(&nowy);
        poz = do_;
    }
    o.push_str(&t[poz..]);
    Ok(o)
}

/// Poczatek linii (z wcieciem) zawierajacej bajt `i` - do usuwania calych wezlow razem z wcieciem.
pub fn poczatek_linii(t: &str, i: usize) -> usize {
    let p = t[..i].rfind('\n').map(|x| x + 1).unwrap_or(0);
    if t[p..i].chars().all(|c| c == ' ' || c == '\t') { p } else { i }
}

/// Wciecie linii, w ktorej lezy bajt `i`.
pub fn wciecie(t: &str, i: usize) -> String {
    let p = t[..i].rfind('\n').map(|x| x + 1).unwrap_or(0);
    t[p..i].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn czyta_zagniezdzone_i_cudzyslowy() {
        let t = "(a (b 1 2) (c \"x \\\"y\\\"\") d)";
        let w = czytaj(t).unwrap();
        assert_eq!(w.nazwa(), "a");
        assert_eq!(w.punkt("b"), Some([1.0, 2.0]));
        assert_eq!(w.wartosc("c"), Some("x \"y\""));
        let (od, do_) = w.dziecko("b").unwrap().zakres();
        assert_eq!(&t[od..do_], "(b 1 2)");
    }

    #[test]
    fn podmiana_zostawia_reszte() {
        let t = "(a\n\t(at 1 2)\n\t(x 5)\n)";
        let w = czytaj(t).unwrap();
        let (od, do_) = w.dziecko("at").unwrap().zakres();
        let n = podmien(t, vec![(od, do_, "(at 3 4)".into())]).unwrap();
        assert_eq!(n, "(a\n\t(at 3 4)\n\t(x 5)\n)");
    }

    #[test]
    fn liczby_jak_kicad() {
        assert_eq!(liczba(1.5), "1.5");
        assert_eq!(liczba(2.0), "2");
        assert_eq!(liczba(-0.0000001), "0");
        assert_eq!(liczba(28.289999), "28.289999");
    }

    #[test]
    fn bledy_z_numerem_linii() {
        assert!(czytaj("(a\n(b)").unwrap_err().contains("linia 1"));
        assert!(czytaj("(a))").is_err());
    }
}

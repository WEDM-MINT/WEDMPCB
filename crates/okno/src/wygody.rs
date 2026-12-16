//! (#46, #49, #51, #53, #56, 2026-12-14) Logika wygod okna, osobno od rysowania, zeby dalo sie ja sprawdzic testami:
//! nastepne brakujace polaczenie, kolejna warstwa, szukanie czesci i sieci, obrot i odwrocenie kilku czesci,
//! przyciaganie punktu pomiaru do padu albo przelotki.
use kicad::geometria::{obroc, odl};
use kicad::polaczenia::Brak;
use kicad::{Plytka, Zmiana};

/// (#49) Brakujace polaczenie najblizej punktu (srodkiem linii). `pomin` = to, ktore jest juz zaznaczone,
/// zeby kolejne N szlo dalej. Najblizsze, a nie najkrotsze: prowadzi sie po kolei w jednej okolicy plytki,
/// bez skakania kamera po calej plytce.
pub fn najblizszy_brak(braki: &[Brak], punkt: [f64; 2], pomin: Option<usize>) -> Option<usize> {
    let mut naj: Option<(f64, usize)> = None;
    for (i, b) in braki.iter().enumerate() {
        if Some(i) == pomin { continue; }
        let s = [(b.a.poz[0] + b.b.poz[0]) / 2.0, (b.a.poz[1] + b.b.poz[1]) / 2.0];
        let d = odl(s, punkt);
        if naj.map(|(x, _)| d < x).unwrap_or(true) { naj = Some((d, i)); }
    }
    naj.map(|x| x.1)
}

/// (#51) Nastepna (+1) albo poprzednia (-1) warstwa miedzi, w kolejnosci z pliku (F.Cu, In1.Cu, ..., B.Cu), w kolko.
pub fn kolejna_warstwa(miedz: &[String], akt: &str, krok: i32) -> Option<String> {
    if miedz.is_empty() { return None; }
    let i = miedz.iter().position(|w| w == akt).unwrap_or(0) as i32;
    let n = miedz.len() as i32;
    Some(miedz[((i + krok) % n + n) as usize % n as usize].clone())
}

/// (#53) Trafienie szukania: czesc albo siec (wtedy pierwszy pad sieci, zeby zaznaczyc ja w oknie).
#[derive(Clone, Debug, PartialEq)]
pub enum Trafienie {
    Czesc { oznaczenie: String, opis: String },
    Siec { nazwa: String, pad: (String, String), padow: usize },
}

/// (#53) Szukanie po fragmencie nazwy, bez wielkosci liter. Najpierw dokladne oznaczenie, potem czesci
/// (oznaczenie, wartosc, opis ze schematu), potem sieci. Najwyzej `ile` wynikow.
pub fn szukaj(p: &Plytka, schemat: Option<&kicad::schemat::Schemat>, tekst: &str, ile: usize) -> Vec<Trafienie> {
    let t = tekst.trim().to_lowercase();
    if t.is_empty() { return vec![]; }
    let mut czesci: Vec<(u8, Trafienie)> = vec![];
    for c in &p.czesci {
        let opis = schemat.and_then(|s| s.czesci.get(&c.oznaczenie)).map(|o| o.opis.clone()).unwrap_or_default();
        let oz = c.oznaczenie.to_lowercase();
        let ranga = if oz == t { 0 } else if oz.starts_with(&t) { 1 } else if oz.contains(&t) || c.wartosc.to_lowercase().contains(&t) { 2 } else if opis.to_lowercase().contains(&t) { 3 } else { continue };
        let o = if opis.is_empty() { c.wartosc.clone() } else { format!("{}  {}", c.wartosc, opis) };
        czesci.push((ranga, Trafienie::Czesc { oznaczenie: c.oznaczenie.clone(), opis: o }));
    }
    czesci.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| match (&a.1, &b.1) {
        (Trafienie::Czesc { oznaczenie: x, .. }, Trafienie::Czesc { oznaczenie: y, .. }) => naturalnie(x, y),
        _ => std::cmp::Ordering::Equal,
    }));
    let mut sieci: std::collections::BTreeMap<String, ((String, String), usize)> = Default::default();
    for c in &p.czesci {
        for d in &c.pady {
            // sieci "unconnected-..." to pojedyncze wolne nozki - w szukaniu tylko przeszkadzaja
            if d.siec.is_empty() || d.siec.starts_with("unconnected-") || !d.siec.to_lowercase().contains(&t) { continue; }
            let e = sieci.entry(d.siec.clone()).or_insert(((c.oznaczenie.clone(), d.numer.clone()), 0));
            e.1 += 1;
        }
    }
    let mut sieci: Vec<(u8, Trafienie)> = sieci.into_iter().map(|(n, (pad, padow))| {
        let r = if n.to_lowercase() == t { 0 } else if n.to_lowercase().trim_start_matches('/').starts_with(&t) { 1 } else { 2 };
        (r, Trafienie::Siec { nazwa: n, pad, padow })
    }).collect();
    sieci.sort_by(|a, b| a.0.cmp(&b.0));
    // dokladna nazwa sieci (np. "GND") przed czesciami, ktore ja tylko zawieraja
    let mut o: Vec<Trafienie> = vec![];
    let (dokl_c, reszta_c): (Vec<_>, Vec<_>) = czesci.into_iter().partition(|x| x.0 == 0);
    let (dokl_s, reszta_s): (Vec<_>, Vec<_>) = sieci.into_iter().partition(|x| x.0 == 0);
    for x in dokl_c.into_iter().chain(dokl_s).chain(reszta_c).chain(reszta_s) { o.push(x.1); }
    o.truncate(ile);
    o
}

fn naturalnie(a: &str, b: &str) -> std::cmp::Ordering {
    let rozbij = |s: &str| -> (String, u64) {
        let i = s.find(|c: char| c.is_ascii_digit()).unwrap_or(s.len());
        (s[..i].to_string(), s[i..].parse().unwrap_or(0))
    };
    rozbij(a).cmp(&rozbij(b)).then(a.cmp(b))
}

/// (#46) Obrot kilku czesci o kat wokol wspolnego srodka (jak w KiCadzie: zaznaczenie obraca sie jako calosc).
/// Jedna czesc obraca sie w miejscu. Zablokowane pomijane - zwracane osobno, zeby okno moglo o nich powiedziec.
pub fn obroc_czesci(p: &Plytka, oznaczenia: &[String], kat: f64) -> (Vec<Zmiana>, Vec<String>) {
    let mut zabl = vec![];
    let cz: Vec<&kicad::plytka::Czesc> = oznaczenia.iter().filter_map(|o| p.czesc(o)).filter(|c| if c.zablokowana { zabl.push(c.oznaczenie.clone()); false } else { true }).collect();
    if cz.is_empty() { return (vec![], zabl); }
    let (mut mn, mut mx) = ([f64::MAX; 2], [f64::MIN; 2]);
    for c in &cz { for i in 0..2 { mn[i] = mn[i].min(c.poz[i]); mx[i] = mx[i].max(c.poz[i]); } }
    let sr = [(mn[0] + mx[0]) / 2.0, (mn[1] + mx[1]) / 2.0];
    let z = cz.iter().map(|c| {
        let v = obroc([c.poz[0] - sr[0], c.poz[1] - sr[1]], kat);
        let r = |x: f64| (x * 1e4).round() / 1e4;
        let k = c.kat + kat;
        // kat czesci w pliku -180..180
        let k = ((k + 180.0).rem_euclid(360.0)) - 180.0;
        Zmiana::Czesc { oznaczenie: c.oznaczenie.clone(), x: Some(r(sr[0] + v[0])), y: Some(r(sr[1] + v[1])), kat: Some(k), spod: None }
    }).collect();
    (z, zabl)
}

/// (#46) Przeniesienie kilku czesci na druga strone - kazda w swoim miejscu (polozenie zostaje, zeby
/// nie trzeba bylo szukac ich po plytce; KiCad odbija zaznaczenie lustrzanie wzgledem srodka).
pub fn odwroc_czesci(p: &Plytka, oznaczenia: &[String]) -> (Vec<Zmiana>, Vec<String>) {
    let mut zabl = vec![];
    let z = oznaczenia.iter().filter_map(|o| p.czesc(o)).filter(|c| if c.zablokowana { zabl.push(c.oznaczenie.clone()); false } else { true })
        .map(|c| Zmiana::Czesc { oznaczenie: c.oznaczenie.clone(), x: None, y: None, kat: None, spod: Some(!c.spod) }).collect();
    (z, zabl)
}

/// (#56) Punkt pomiaru przyciagniety do srodka padu albo przelotki pod nim (na widocznej stronie);
/// zwraca punkt i opis ("U1.5", "przelotka GND"), inaczej punkt bez zmian.
pub fn przyciagnij_pomiar(p: &Plytka, q: [f64; 2], spod: bool) -> ([f64; 2], Option<String>) {
    for v in &p.przelotki {
        if odl(v.poz, q) <= v.srednica / 2.0 { return (v.poz, Some(format!("przelotka {}", v.siec))); }
    }
    let strona = if spod { "B.Cu" } else { "F.Cu" };
    for c in &p.czesci {
        for d in &c.pady {
            if !d.warstwy.iter().any(|w| w == strona) && d.otwor.is_none() { continue; }
            if kicad::polaczenia::w_padzie(q, d, 0.0) { return (d.poz, Some(format!("{}.{}", c.oznaczenie, d.numer))); }
        }
    }
    (q, None)
}

#[cfg(test)]
mod testy {
    use super::*;
    use kicad::polaczenia::Koniec;

    fn brak(a: [f64; 2], b: [f64; 2]) -> Brak {
        let k = |p| Koniec { poz: p, opis: String::new(), warstwy: vec!["F.Cu".into()] };
        Brak { siec: "X".into(), a: k(a), b: k(b), dlugosc: odl(a, b) }
    }

    #[test]
    fn najblizszy_pomija_zaznaczony() {
        let b = vec![brak([0.0, 0.0], [2.0, 0.0]), brak([10.0, 0.0], [12.0, 0.0]), brak([5.0, 0.0], [6.0, 0.0])];
        assert_eq!(najblizszy_brak(&b, [0.0, 0.0], None), Some(0));
        assert_eq!(najblizszy_brak(&b, [0.0, 0.0], Some(0)), Some(2));
        assert_eq!(najblizszy_brak(&[], [0.0, 0.0], None), None);
    }

    #[test]
    fn warstwy_w_kolko() {
        let m: Vec<String> = ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"].iter().map(|s| s.to_string()).collect();
        assert_eq!(kolejna_warstwa(&m, "F.Cu", 1).as_deref(), Some("In1.Cu"));
        assert_eq!(kolejna_warstwa(&m, "F.Cu", -1).as_deref(), Some("B.Cu"));
        assert_eq!(kolejna_warstwa(&m, "B.Cu", 1).as_deref(), Some("F.Cu"));
        assert_eq!(kolejna_warstwa(&[], "F.Cu", 1), None);
    }
}

//! (#63, 2026-12-16) Co sie zmienilo miedzy dwiema wersjami plytki: przestawione czesci, nowe, zmienione i usuniete
//! sciezki oraz przelotki. Okno pokazuje to przy propozycji agenta, zanim uzytkownik ja zatwierdzi albo odrzuci.
use crate::plytka::{Plytka, Przelotka, Sciezka};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Roznice {
    /// oznaczenia czesci o innym polozeniu, kacie albo stronie
    pub czesci: Vec<String>,
    /// uuid sciezek i przelotek, ktorych wczesniej nie bylo, albo sa inne (polozenie, szerokosc, warstwa)
    pub nowe: Vec<String>,
    pub zmienione: Vec<String>,
    /// uuid (z poprzedniej wersji) elementow, ktorych juz nie ma
    pub usuniete: Vec<String>,
}

impl Roznice {
    pub fn puste(&self) -> bool { self.czesci.is_empty() && self.nowe.is_empty() && self.zmienione.is_empty() && self.usuniete.is_empty() }

    /// Krotki opis dla uzytkownika, np. "przestawione części: 2 (C1, C5); ścieżki i przelotki: 3 nowe, 1 usunięta".
    pub fn opis(&self) -> String {
        let mut o = vec![];
        if !self.czesci.is_empty() {
            let mut l = self.czesci.iter().take(8).cloned().collect::<Vec<_>>().join(", ");
            if self.czesci.len() > 8 { l.push_str(", ..."); }
            o.push(format!("przestawione części: {} ({l})", self.czesci.len()));
        }
        let s: Vec<String> = [("nowe", self.nowe.len()), ("zmienione", self.zmienione.len()), ("usunięte", self.usuniete.len())].iter()
            .filter(|x| x.1 > 0).map(|(n, i)| format!("{n} {i}")).collect();
        if !s.is_empty() { o.push(format!("ścieżki i przelotki: {}", s.join(", "))); }
        if o.is_empty() { "inne zmiany (wylewki, obrys)".into() } else { o.join("; ") }
    }
}

fn rowne(a: [f64; 2], b: [f64; 2]) -> bool { (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6 }
fn ta_sama_sciezka(a: &Sciezka, b: &Sciezka) -> bool {
    rowne(a.a, b.a) && rowne(a.b, b.b) && (a.szer - b.szer).abs() < 1e-6 && a.warstwa == b.warstwa && a.siec == b.siec && a.srodek == b.srodek
}
fn ta_sama_przelotka(a: &Przelotka, b: &Przelotka) -> bool {
    rowne(a.poz, b.poz) && (a.srednica - b.srednica).abs() < 1e-6 && (a.otwor - b.otwor).abs() < 1e-6 && a.siec == b.siec
}

pub fn roznice(przed: &Plytka, po: &Plytka) -> Roznice {
    let mut r = Roznice::default();
    for c in &po.czesci {
        if let Some(s) = przed.czesc(&c.oznaczenie) {
            if !rowne(s.poz, c.poz) || (s.kat - c.kat).abs() > 1e-6 || s.spod != c.spod { r.czesci.push(c.oznaczenie.clone()); }
        }
    }
    fn porownaj<T>(przed: &[T], po: &[T], id: fn(&T) -> &str, taki_sam: fn(&T, &T) -> bool, r: &mut Roznice) {
        let stare: HashMap<&str, &T> = przed.iter().map(|x| (id(x), x)).collect();
        let nowe: HashMap<&str, &T> = po.iter().map(|x| (id(x), x)).collect();
        for x in po {
            match stare.get(id(x)) {
                None => r.nowe.push(id(x).into()),
                Some(s) if !taki_sam(s, x) => r.zmienione.push(id(x).into()),
                _ => {}
            }
        }
        r.usuniete.extend(przed.iter().filter(|x| !nowe.contains_key(id(x))).map(|x| id(x).to_string()));
    }
    porownaj(&przed.sciezki, &po.sciezki, |s| &s.uuid, ta_sama_sciezka, &mut r);
    porownaj(&przed.przelotki, &po.przelotki, |v| &v.uuid, ta_sama_przelotka, &mut r);
    r
}

//! (#22, 2026-12-14) Wygaszanie niepolaczonych: po wybraniu czesci, pinu, sciezki albo przelotki
//! wszystko, co nie ma z wyborem polaczenia, rysuje sie polprzezroczyste, a polaczone zostaje normalne.
//! Prosba uzytkownika: wyrozniac polaczenia bez dodatkowego kolorowania.
use crate::scena::Kawalek;
use crate::wskazywanie::Wybor;
use kicad::polaczenia::Brak;
use kicad::sieci::RodzajSieci;
use kicad::Plytka;
use std::collections::{HashMap, HashSet};

/// Krycie wygaszonych czesci i miedzi.
pub const KRYCIE: f32 = 0.4;

/// Co zostaje normalne: sieci (cala ich miedz i czesci z padem w tej sieci) i czesci.
#[derive(Debug, Default, PartialEq)]
pub struct Aktywne { pub sieci: HashSet<String>, pub czesci: HashSet<String> }

fn prawdziwa(s: &str) -> bool { !s.is_empty() && !s.starts_with("unconnected-") }

/// Sieci czesci, po ktorych szukamy polaczonych. Masa laczy prawie wszystko, wiec jej nie liczymy;
/// zasilanie tez nie, jesli czesc ma jakies sygnaly (procesor przez 3V3 zapalilby pol plytki).
/// Czesc tylko na zasilaniu (kondensator odsprzegajacy) pokazuje swoje zasilanie.
fn sieci_czesci(p: &Plytka, rodzaje: &HashMap<String, RodzajSieci>, oz: &str) -> Vec<String> {
    let c = match p.czesc(oz) { Some(c) => c, None => return vec![] };
    let mut wszystkie: Vec<String> = c.pady.iter().map(|d| d.siec.clone()).filter(|s| prawdziwa(s)).collect();
    wszystkie.sort();
    wszystkie.dedup();
    let rodzaj = |s: &String| rodzaje.get(s).cloned().unwrap_or(RodzajSieci::Sygnal);
    let bez_masy: Vec<String> = wszystkie.into_iter().filter(|s| rodzaj(s) != RodzajSieci::Masa).collect();
    let sygnaly: Vec<String> = bez_masy.iter().filter(|s| rodzaj(s) != RodzajSieci::Zasilanie).cloned().collect();
    if sygnaly.is_empty() { bez_masy } else { sygnaly }
}

/// None = nic nie wygaszamy (brak wyboru albo wybrane miejsce na plytce).
pub fn aktywne(p: &Plytka, rodzaje: &HashMap<String, RodzajSieci>, wybory: &[Wybor], braki: &[Brak]) -> Option<Aktywne> {
    let mut a = Aktywne::default();
    let mut jest = false;
    for w in wybory {
        match w {
            Wybor::Czesc(oz) => { jest = true; a.czesci.insert(oz.clone()); a.sieci.extend(sieci_czesci(p, rodzaje, oz)); }
            Wybor::Pad(oz, nr) => {
                jest = true;
                a.czesci.insert(oz.clone());
                if let Some(d) = p.czesc(oz).and_then(|c| c.pady.iter().find(|d| &d.numer == nr)) {
                    if prawdziwa(&d.siec) { a.sieci.insert(d.siec.clone()); }
                }
            }
            Wybor::Sciezka(u) => {
                if let Some(s) = p.sciezki.iter().find(|s| &s.uuid == u) { jest = true; if prawdziwa(&s.siec) { a.sieci.insert(s.siec.clone()); } }
            }
            Wybor::Przelotka(u) => {
                if let Some(v) = p.przelotki.iter().find(|v| &v.uuid == u) { jest = true; if prawdziwa(&v.siec) { a.sieci.insert(v.siec.clone()); } }
            }
            Wybor::Brak(i) => { if let Some(b) = braki.get(*i) { jest = true; a.sieci.insert(b.siec.clone()); } }
            Wybor::Miejsce(..) => {}
        }
    }
    if !jest { return None; }
    for c in &p.czesci {
        if c.pady.iter().any(|d| a.sieci.contains(&d.siec)) { a.czesci.insert(c.oznaczenie.clone()); }
    }
    Some(a)
}

impl Aktywne {
    /// Kawalek miedzi zostaje normalny: jego siec aktywna albo to pad wybranej czesci.
    /// Pady czesci polaczonych tylko przez mase wygaszamy - liczy sie siec, nie czesc.
    pub fn kawalek(&self, k: &Kawalek, wybrane: &HashSet<String>) -> bool {
        self.sieci.contains(&k.siec) || (!k.czesc.is_empty() && wybrane.contains(&k.czesc))
    }
}

/// Kawalki zlozone w ciagle zakresy (od, ile, wygaszony) - malo wywolan rysowania.
pub fn zakresy(kawalki: &[Kawalek], czy_normalny: impl Fn(&Kawalek) -> bool) -> Vec<(i32, i32, bool)> {
    let mut o: Vec<(i32, i32, bool)> = vec![];
    for k in kawalki {
        let wyg = !czy_normalny(k);
        match o.last_mut() {
            Some(z) if z.2 == wyg && z.0 + z.1 == k.od => z.1 += k.ile,
            _ => o.push((k.od, k.ile, wyg)),
        }
    }
    o
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn zakresy_sklejone() {
        let k = |s: &str, od, ile| Kawalek { siec: s.into(), czesc: String::new(), od, ile };
        let ks = [k("A", 0, 3), k("A", 3, 3), k("B", 6, 3), k("A", 9, 3)];
        assert_eq!(zakresy(&ks, |x| x.siec == "A"), vec![(0, 6, false), (6, 3, true), (9, 3, false)]);
    }
}

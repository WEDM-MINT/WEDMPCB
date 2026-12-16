//! Edycja istniejacych sciezek i przelotek dla agenta (#59, 2026-12-14): agent wskazuje element uuid-em albo punktem
//! (x, y, warstwa), a tu powstaje lista `Zmiana` z tych samych funkcji `sciezki`, z ktorych korzysta okno
//! (zasada 3 w docs/BUDOWA.md). Wskazanie punktem istnieje, bo agent nie zawsze ma uuid pod reka, a okno pokazuje
//! uzytkownikowi miejsca, nie numery.
use crate::edycja::Zmiana;
use crate::geometria::{luk_punkty, odl, odl_od_odcinka, P};
use crate::plytka::{Plytka, Przelotka, Sciezka};
use crate::sciezki;

/// Najwieksza odleglosc punktu wskazania od osi sciezki (poza polowa jej szerokosci), mm.
const TOLERANCJA: f64 = 0.3;

#[derive(Clone, Debug)]
pub enum Cel {
    Uuid(String),
    Punkt { poz: P, warstwa: Option<String> },
}

pub struct Wynik { pub zmiany: Vec<Zmiana>, pub opis: String }

fn odleglosc(s: &Sciezka, q: P) -> f64 {
    match s.srodek {
        Some(m) => luk_punkty(s.a, m, s.b, 5.0).windows(2).map(|w| odl_od_odcinka(q, w[0], w[1])).fold(f64::MAX, f64::min),
        None => odl_od_odcinka(q, s.a, s.b),
    }
}

/// Sciezka (odcinek albo luk) wskazana uuid-em albo najblizsza punktowi (w polowie szerokosci + tolerancji).
pub fn znajdz_sciezke<'a>(p: &'a Plytka, cel: &Cel) -> Result<&'a Sciezka, String> {
    match cel {
        Cel::Uuid(u) => p.sciezki.iter().find(|s| &s.uuid == u).ok_or_else(|| format!("nie ma ścieżki o uuid {u}")),
        Cel::Punkt { poz, warstwa } => p.sciezki.iter()
            .filter(|s| warstwa.as_deref().map(|w| w == s.warstwa).unwrap_or(true))
            .map(|s| (odleglosc(s, *poz) - s.szer / 2.0, s))
            .filter(|(d, _)| *d <= TOLERANCJA)
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
            .map(|(_, s)| s)
            .ok_or_else(|| format!("w punkcie ({:.3}, {:.3}) nie ma ścieżki{} (tolerancja {TOLERANCJA} mm)", poz[0], poz[1], warstwa.as_ref().map(|w| format!(" na {w}")).unwrap_or_default())),
    }
}

pub fn znajdz_przelotke<'a>(p: &'a Plytka, cel: &Cel) -> Result<&'a Przelotka, String> {
    match cel {
        Cel::Uuid(u) => p.przelotki.iter().find(|v| &v.uuid == u).ok_or_else(|| format!("nie ma przelotki o uuid {u}")),
        Cel::Punkt { poz, .. } => p.przelotki.iter()
            .map(|v| (odl(v.poz, *poz) - v.srednica / 2.0, v))
            .filter(|(d, _)| *d <= TOLERANCJA)
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
            .map(|(_, v)| v)
            .ok_or_else(|| format!("w punkcie ({:.3}, {:.3}) nie ma przelotki", poz[0], poz[1])),
    }
}

/// Koniec odcinka `s` najblizszy punktowi `q` (max 0,5 mm).
fn koniec(s: &Sciezka, q: P) -> Result<P, String> {
    let k = if odl(s.a, q) <= odl(s.b, q) { s.a } else { s.b };
    if odl(k, q) > 0.5 { return Err(format!("({:.3}, {:.3}) nie jest wierzchołkiem tego odcinka (końce: ({:.3}, {:.3}) i ({:.3}, {:.3}))", q[0], q[1], s.a[0], s.a[1], s.b[0], s.b[1])); }
    Ok(k)
}

fn ile(n: usize, o: &str) -> String { format!("{n} {o}") }

/// Przesuwa wierzcholek (wspolny koniec odcinkow sieci i warstwy) w miejsce `do`. `wierzcholek` = punkt przy koncu;
/// bez niego: koniec odcinka wskazanego celem najblizszy punktowi celu.
pub fn przesun_wierzcholek(p: &Plytka, cel: &Cel, wierzcholek: Option<P>, dokad: P) -> Result<Wynik, String> {
    let s = znajdz_sciezke(p, cel)?;
    if s.srodek.is_some() { return Err("wskazano łuk - wskaż odcinek przy łuku".into()); }
    let q = match (wierzcholek, cel) {
        (Some(w), _) => koniec(s, w)?,
        (None, Cel::Punkt { poz, .. }) => koniec(s, *poz)?,
        (None, Cel::Uuid(_)) => return Err("przy uuid podaj też wierzcholek [x,y]".into()),
    };
    let zm = sciezki::przesun_wierzcholek(p, &s.warstwa, &s.siec, q, dokad);
    if zm.is_empty() { return Err("nic do przesunięcia".into()); }
    Ok(Wynik { opis: format!("Wierzchołek ({:.3}, {:.3}) -> ({:.3}, {:.3}), sieć {}, {} ({}). ", q[0], q[1], dokad[0], dokad[1], s.siec, s.warstwa, ile(zm.len(), "odcinków")), zmiany: zm })
}

/// Przesuwa caly odcinek o `d` (sasiedzi rozciagaja sie, koniec na padzie zostaje - patrz `sciezki::przesun_odcinek`).
pub fn przesun_odcinek(p: &Plytka, cel: &Cel, d: P) -> Result<Wynik, String> {
    let s = znajdz_sciezke(p, cel)?;
    let zm = sciezki::przesun_odcinek(p, &s.uuid, d)?;
    Ok(Wynik { opis: format!("Odcinek {} przesunięty o ({:.3}, {:.3}). ", s.uuid, d[0], d[1]), zmiany: zm })
}

/// Zaokragla (`faza` = false, promien) albo fazuje (`faza` = true, dlugosc) narozniki sciezki: wskazany `naroznik`
/// (najblizszy z narozy drzewa) albo wszystkie narozniki calej sciezki (drzewa).
pub fn naroznik(p: &Plytka, cel: &Cel, naroznik: Option<P>, wartosc: f64, faza: bool) -> Result<Wynik, String> {
    if wartosc <= 0.0 { return Err(format!("{} musi być większy od 0", if faza { "wymiar fazy" } else { "promień" })); }
    let s = znajdz_sciezke(p, cel)?;
    let drzewo = sciezki::drzewo(p, &s.uuid);
    let wszystkie = sciezki::narozniki_drzewa(p, &drzewo);
    if wszystkie.is_empty() { return Err("ta ścieżka nie ma narożników (same proste odcinki w linii albo jeden odcinek)".into()); }
    let wybrane: Vec<P> = match naroznik {
        Some(q) => {
            let n = wszystkie.iter().copied().min_by(|a, b| odl(*a, q).partial_cmp(&odl(*b, q)).unwrap()).unwrap();
            if odl(n, q) > 0.5 { return Err(format!("({:.3}, {:.3}) nie jest narożnikiem; narożniki tej ścieżki: {}", q[0], q[1], wszystkie.iter().map(|n| format!("({:.3}, {:.3})", n[0], n[1])).collect::<Vec<_>>().join(", "))); }
            vec![n]
        }
        None => wszystkie,
    };
    let (zm, bledy) = sciezki::narozniki_razem(p, &s.warstwa, &s.siec, &wybrane, if faza { -wartosc } else { wartosc });
    if zm.is_empty() { return Err(format!("nic nie zrobiono: {}", bledy.join("; "))); }
    let mut opis = format!("{} {} narożników wartością {wartosc} mm. ", if faza { "Sfazowano" } else { "Zaokrąglono" }, wybrane.len() - bledy.len());
    if !bledy.is_empty() { opis.push_str(&format!("Pominięto: {}. ", bledy.join("; "))); }
    Ok(Wynik { zmiany: zm, opis })
}

/// Zmienia szerokosc calej sciezki (wszystkie odcinki i luki drzewa); `uuid` odcinka albo punkt.
pub fn szerokosc(p: &Plytka, cel: &Cel, szer: f64) -> Result<Wynik, String> {
    if !(szer > 0.0) { return Err("szerokość musi być większa od 0".into()); }
    let s = znajdz_sciezke(p, cel)?;
    let drzewo = sciezki::drzewo(p, &s.uuid);
    let zm: Vec<Zmiana> = drzewo.iter().map(|u| Zmiana::Odcinek { uuid: u.clone(), a: None, b: None, szer: Some(szer) }).collect();
    Ok(Wynik { opis: format!("Szerokość {szer} mm dla {} elementów ścieżki sieci {} ({}). ", zm.len(), s.siec, s.warstwa), zmiany: zm })
}

/// Upraszcza sciezke: usuwa wierzcholki, w ktorych dwa odcinki leza w jednej linii (i da sie je scalic).
pub fn uprosc(p: &Plytka, cel: &Cel) -> Result<Wynik, String> {
    let s = znajdz_sciezke(p, cel)?;
    let drzewo = sciezki::drzewo(p, &s.uuid);
    let w = sciezki::wierzcholki_w_linii(p, &drzewo);
    if w.is_empty() { return Err("nie ma wierzchołków do usunięcia (żadne dwa odcinki nie leżą w jednej linii)".into()); }
    let (zm, bledy) = sciezki::usun_wierzcholki(p, &s.warstwa, &s.siec, &w);
    if zm.is_empty() { return Err(format!("nic nie zrobiono: {}", bledy.join("; "))); }
    let mut opis = format!("Usunięto wierzchołków: {}. ", w.len() - bledy.len());
    if !bledy.is_empty() { opis.push_str(&format!("Pominięto: {}. ", bledy.join("; "))); }
    Ok(Wynik { zmiany: zm, opis })
}

/// Przesuwa przelotke (uuid albo punkt); konce sciezek na niej ida razem z nia.
pub fn przesun_przelotke(p: &Plytka, cel: &Cel, dokad: P) -> Result<Wynik, String> {
    let v = znajdz_przelotke(p, cel)?;
    let zm = sciezki::przesun_przelotke(p, &v.uuid, dokad)?;
    Ok(Wynik { opis: format!("Przelotka {} ({}) z ({:.3}, {:.3}) -> ({:.3}, {:.3}), razem z nią {} końców ścieżek. ", v.uuid, v.siec, v.poz[0], v.poz[1], dokad[0], dokad[1], zm.len() - 1), zmiany: zm })
}

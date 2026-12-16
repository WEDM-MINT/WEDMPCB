//! Szybkie sprawdzenie, czy nowa miedz (sciezki, przelotki) nie dotyka cudzej sieci.
//! Dlaczego (2026-12-13): "Poprowadz" i agent kladą sciezke prosto, bez omijania przeszkod;
//! zwarcie z padem innej sieci wychodzilo dopiero w DRC KiCada. To nie zastepuje DRC
//! (nie zna wylewek, maski ani wszystkich regul), tylko od razu ostrzega.

use crate::geometria::{odl, odl_od_odcinka, P};
use crate::plytka::Plytka;
use crate::polaczenia::odl_od_padu;
use std::collections::HashSet;

/// Kawalek miedzi do sprawdzenia: odcinek (dla przelotki a == b) z polowa szerokosci.
struct Kawalek<'a> { uuid: &'a str, a: P, b: P, r: f64, siec: &'a str, warstwy: Vec<String>, opis: String }

/// Prostokat (x0, y0, x1, y1) wokol odcinka a-b powiekszony o r.
type Ramka = [f64; 4];
fn ramka(a: P, b: P, r: f64) -> Ramka { [a[0].min(b[0]) - r, a[1].min(b[1]) - r, a[0].max(b[0]) + r, a[1].max(b[1]) + r] }
fn rozlaczne(a: &Ramka, b: &Ramka) -> bool { a[2] < b[0] || b[2] < a[0] || a[3] < b[1] || b[3] < a[1] }

fn kawalki(p: &Plytka) -> Vec<Kawalek<'_>> {
    let mut o = vec![];
    for s in &p.sciezki {
        o.push(Kawalek { uuid: &s.uuid, a: s.a, b: s.b, r: s.szer / 2.0, siec: &s.siec, warstwy: vec![s.warstwa.clone()], opis: format!("ścieżka {} na {}", s.siec, s.warstwa) });
    }
    for v in &p.przelotki {
        let w = crate::polaczenia::warstwy_przelotki(p, &v.warstwy[0], &v.warstwy[1]);
        o.push(Kawalek { uuid: &v.uuid, a: v.poz, b: v.poz, r: v.srednica / 2.0, siec: &v.siec, warstwy: w, opis: format!("przelotka {}", v.siec) });
    }
    o
}

fn punkty(a: P, b: P) -> Vec<P> {
    let n = ((odl(a, b) / 0.05).ceil() as usize).max(1);
    (0..=n).map(|i| { let t = i as f64 / n as f64; [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t] }).collect()
}

/// Opisy kolizji, w ktorych bierze udzial miedz o podanych uuid (nowa albo przesunieta).
/// `przeswit` - najmniejsza odleglosc miedzy roznymi sieciami (mm).
pub fn kolizje(p: &Plytka, nowe: &HashSet<String>, przeswit: f64) -> Vec<(String, P)> {
    kolizje_z_uuid(p, nowe, przeswit).into_iter().filter(|(u, _, _, _)| !u.starts_with('~')).map(|(_, t, q, _)| (t, q)).collect()
}

/// #21 (2026-12-14): kolizje wszystkich sciezek i przelotek plytki - okno zaznacza je na czerwono,
/// zeby od razu bylo widac, ktore prowadzenie poprawic. (uuid, opis, miejsce).
pub fn kolizje_wszystkich(p: &Plytka, przeswit: f64) -> Vec<(String, String, P)> {
    kolizje_wszystkich_zakresy(p, przeswit).into_iter().map(|(u, t, q, _)| (u, t, q)).collect()
}

/// (#33, 2026-12-14) jak `kolizje_wszystkich`, ale z zakresem: pierwszy i ostatni punkt ścieżki w kolizji.
/// Okno zaznacza tylko ten kawałek, nie całą ścieżkę (prośba użytkownika: "wystarczy wskazać miejsca kolizji").
pub fn kolizje_wszystkich_zakresy(p: &Plytka, przeswit: f64) -> Vec<(String, String, P, P)> {
    let wszystkie: HashSet<String> = p.sciezki.iter().map(|s| s.uuid.clone()).chain(p.przelotki.iter().map(|v| v.uuid.clone())).collect();
    kolizje_z_uuid(p, &wszystkie, przeswit).into_iter().map(|(u, t, a, b)| (u.trim_start_matches('~').to_string(), t, a, b)).collect()
}

/// Pierwszy i ostatni punkt spelniajacy warunek.
fn zakres(pts: &[P], f: impl Fn(&P) -> bool) -> Option<(P, P)> {
    let mut it = pts.iter().filter(|q| f(q));
    let a = *it.next()?;
    Some((a, it.last().copied().unwrap_or(a)))
}

thread_local! {
    /// Tylko test wylacza odsiew (#45), zeby porownac wynik.
    static ODSIEW: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

fn kolizje_z_uuid(p: &Plytka, nowe: &HashSet<String>, przeswit: f64) -> Vec<(String, String, P, P)> {
    let wszystkie = kawalki(p);
    // (#45, 2026-12-16) Odsiew po obwiedni: dokladna odleglosc (punkty co 0,05 mm) liczymy tylko dla elementow obok siebie.
    // Wczesniej kazda sciezka z kazda i z kazdym padem: 162 ms na zmiane przy 1000 odcinkow. Ramki sa z zapasem
    // (pad: polowa przekatnej, czyli dowolny obrot), wiec odsiew nie gubi kolizji - test porownuje z liczeniem bez niego.
    let ramki: Vec<Ramka> = wszystkie.iter().map(|k| ramka(k.a, k.b, k.r)).collect();
    let ramki_padow: Vec<Vec<Ramka>> = p.czesci.iter().map(|c| c.pady.iter().map(|d| ramka(d.poz, d.poz, d.rozmiar[0].hypot(d.rozmiar[1]) / 2.0)).collect()).collect();
    let mut o: Vec<(String, String, P, P)> = vec![];
    for k in wszystkie.iter().filter(|k| nowe.contains(k.uuid)) {
        let zasieg = if ODSIEW.with(|o| o.get()) { ramka(k.a, k.b, k.r + przeswit) } else { [f64::MIN, f64::MIN, f64::MAX, f64::MAX] };
        let pts = punkty(k.a, k.b);
        // pady innych sieci
        for (c, rp) in p.czesci.iter().zip(&ramki_padow) {
            for (pad, rr) in c.pady.iter().zip(rp) {
                if rozlaczne(&zasieg, rr) { continue; }
                if pad.siec == k.siec || !pad.warstwy.iter().any(|w| k.warstwy.contains(w)) { continue; }
                if let Some((q, q2)) = zakres(&pts, |q| odl_od_padu(*q, pad) < k.r + przeswit - 1e-6) {
                    let siec = if pad.siec.is_empty() { "bez sieci".to_string() } else { pad.siec.clone() };
                    o.push((k.uuid.to_string(), format!("{} za blisko padu {}.{} ({siec})", k.opis, c.oznaczenie, pad.numer), q, q2));
                }
            }
        }
        // sciezki i przelotki innych sieci
        for (m, rr) in wszystkie.iter().zip(&ramki) {
            if rozlaczne(&zasieg, rr) { continue; }
            if m.siec == k.siec || m.uuid == k.uuid || !m.warstwy.iter().any(|w| k.warstwy.contains(w)) { continue; }
            // para nowa-nowa tylko raz
            if nowe.contains(m.uuid) && m.uuid < k.uuid { continue; }
            let gr = k.r + m.r + przeswit - 1e-6;
            if let Some((q, q2)) = zakres(&pts, |q| odl_od_odcinka(*q, m.a, m.b) < gr) {
                o.push((k.uuid.to_string(), format!("{} za blisko: {}", k.opis, m.opis), q, q2));
                // druga strona tez jest w kolizji (okno zaznacza obie); `kolizje` jej nie zwraca - opis juz jest wyzej
                let (r, r2) = zakres(&punkty(m.a, m.b), |x| odl_od_odcinka(*x, k.a, k.b) < gr).unwrap_or((q, q2));
                o.push((format!("~{}", m.uuid), format!("{} za blisko: {}", m.opis, k.opis), r, r2));
            }
        }
    }
    o
}

/// Kolizje miedzy, ktorej nie bylo w `p0` (nowe sciezki i przelotki) - krotkie opisy, max 10.
pub fn po_zmianie(p0: &Plytka, p: &Plytka, przeswit: f64) -> Vec<String> {
    let stare: HashSet<&str> = p0.sciezki.iter().map(|s| s.uuid.as_str()).chain(p0.przelotki.iter().map(|v| v.uuid.as_str())).collect();
    let nowe: HashSet<String> = p.sciezki.iter().map(|s| s.uuid.as_str()).chain(p.przelotki.iter().map(|v| v.uuid.as_str()))
        .filter(|u| !stare.contains(u)).map(String::from).collect();
    if nowe.is_empty() { return vec![]; }
    let mut o: Vec<String> = kolizje(p, &nowe, przeswit).into_iter().map(|(t, q)| format!("{t} @({:.2},{:.2})", q[0], q[1])).collect();
    o.dedup();
    o.truncate(10);
    o
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn odleglosc_od_rogu_padu_po_okregu() {
        // (2026-12-14) prostokatny pad 1x1 w (0,0): punkt na przekatnej 0.1 mm od rogu w kazdej osi
        // jest 0.141 mm od miedzi - przy przeswicie 0.12 to nie kolizja (wczesniej kwadratowe powiekszenie mowilo "tak")
        let pad = crate::plytka::Pad { ksztalt: "rect".into(), rozmiar: [1.0, 1.0], ..Default::default() };
        let d = odl_od_padu([0.6, 0.6], &pad);
        assert!((d - 0.02f64.sqrt()).abs() < 1e-9, "{d}");
        assert_eq!(odl_od_padu([0.2, -0.3], &pad), 0.0);
        let kolo = crate::plytka::Pad { ksztalt: "circle".into(), rozmiar: [1.0, 1.0], ..Default::default() };
        assert!((odl_od_padu([1.0, 0.0], &kolo) - 0.5).abs() < 1e-9);
        let rr = crate::plytka::Pad { ksztalt: "roundrect".into(), rozmiar: [1.0, 1.0], zaokr: 0.25, ..Default::default() };
        assert!(odl_od_padu([0.6, 0.6], &rr) > d);
        assert!((odl_od_padu([0.7, 0.0], &rr) - 0.2).abs() < 1e-9);
    }
}

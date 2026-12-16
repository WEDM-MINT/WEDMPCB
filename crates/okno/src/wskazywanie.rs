//! Wskazywanie mysza: co lezy pod kursorem (czesc, pad, sciezka, przelotka, miejsce na plytce).
//! Promien z kamery w ukladzie okna (y w gore = -y KiCada); punkty zwracane w ukladzie KiCada.
use crate::scena::{z_warstwy, Polozenie};
use crate::wektor::V3;
use kicad::geometria::{odl, odl_od_odcinka, w_wielokacie, P};
use kicad::polaczenia::{w_padzie, warstwy_przelotki};
use kicad::Plytka;

#[derive(Clone, Debug, PartialEq)]
pub enum Wybor {
    Czesc(String),
    /// oznaczenie czesci, numer padu
    Pad(String, String),
    Sciezka(String),
    Przelotka(String),
    /// numer brakujacego polaczenia (z listy `braki`)
    Brak(usize),
    /// punkt KiCada + strona (true = spod)
    Miejsce(P, bool),
}

/// Punkt promienia na plaszczyznie z = z0 (t, punkt w ukladzie KiCada).
pub fn na_plaszczyznie(o: V3, d: V3, z0: f64) -> Option<(f64, P)> {
    if d[2].abs() < 1e-12 { return None; }
    let t = (z0 - o[2]) / d[2];
    if t <= 0.0 { return None; }
    Some((t, [o[0] + d[0] * t, -(o[1] + d[1] * t)]))
}

/// Promien a prostopadloscian w ukladzie czesci.
fn w_pudle(o: V3, d: V3, mn: [f64; 3], mx: [f64; 3]) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, f64::MAX);
    for i in 0..3 {
        if d[i].abs() < 1e-12 {
            if o[i] < mn[i] || o[i] > mx[i] { return None; }
        } else {
            let (a, b) = ((mn[i] - o[i]) / d[i], (mx[i] - o[i]) / d[i]);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
            if t0 > t1 { return None; }
        }
    }
    Some(t0)
}

pub struct Widocznosc<'a> {
    pub warstwa: &'a dyn Fn(&str) -> bool,
    pub czesc: &'a dyn Fn(&str, bool) -> bool,
    /// Pady klikane przez obudowe (oznaczenie, numer): pady zaznaczonej czesci i pady do polaczenia (#13, 2026-12-14).
    /// Uzytkownik chce trafiac w pady schowane pod korpusem (QFN, moduly); zwykly klik w korpus nadal zaznacza czesc,
    /// a dopiero gdy czesc jest zaznaczona, jej pady "przebijaja" korpus.
    pub przez: &'a dyn Fn(&str, &str) -> bool,
}

/// Najblizszy element pod promieniem. `zakresy`: (oznaczenie, obwiednia min, max w ukladzie czesci).
pub fn wskaz(p: &Plytka, zakresy: &[(String, [f64; 3], [f64; 3])], wid: &Widocznosc, o: V3, d: V3) -> Option<(Wybor, f64)> {
    let mut naj: Option<(Wybor, f64)> = None;
    // pad wybrany przez korpus: najblizszy, ale nie glebiej niz plytka (nie przez laminat na druga strone)
    let mut przez: Option<(Wybor, f64)> = None;
    let mut lam = f64::MAX;
    let mut dodaj = |w: Wybor, t: f64| { if naj.as_ref().map(|x| t < x.1 - 1e-9).unwrap_or(true) { naj = Some((w, t)); } };
    // czesci
    for (oz, mn, mx) in zakresy {
        let c = match p.czesc(oz) { Some(c) => c, None => continue };
        if !(wid.czesc)(oz, c.spod) { continue; }
        let pol = Polozenie::z_czesci(c);
        let lo = pol.z_okna(o);
        let ld = pol.kierunek_z_okna(d);
        if let Some(t) = w_pudle(lo, ld, *mn, *mx) { dodaj(Wybor::Czesc(oz.clone()), t); }
    }
    // miedz: pady, sciezki, przelotki na widocznych warstwach
    for wl in &p.miedz {
        if !(wid.warstwa)(wl) { continue; }
        let (t, q) = match na_plaszczyznie(o, d, z_warstwy(p, wl)) { Some(x) => x, None => continue };
        for c in &p.czesci {
            for pad in &c.pady {
                if pad.warstwy.contains(wl) && w_padzie(q, pad, 0.0) {
                    let w = Wybor::Pad(c.oznaczenie.clone(), pad.numer.clone());
                    if (wid.przez)(&c.oznaczenie, &pad.numer) && przez.as_ref().map(|x| t < x.1).unwrap_or(true) { przez = Some((w.clone(), t)); }
                    dodaj(w, t - 1e-4);
                }
            }
        }
        for s in &p.sciezki {
            if &s.warstwa == wl && odl_od_odcinka(q, s.a, s.b) <= s.szer / 2.0 { dodaj(Wybor::Sciezka(s.uuid.clone()), t); }
        }
        for v in &p.przelotki {
            if warstwy_przelotki(p, &v.warstwy[0], &v.warstwy[1]).contains(wl) && odl(q, v.poz) <= v.srednica / 2.0 { dodaj(Wybor::Przelotka(v.uuid.clone()), t - 2e-4); }
        }
    }
    // laminat
    if let Some(obr) = p.obrys.first() {
        for (z, spod) in [(p.grubosc / 2.0, false), (-p.grubosc / 2.0, true)] {
            if let Some((t, q)) = na_plaszczyznie(o, d, z) {
                if w_wielokacie(q, obr) { lam = lam.min(t); dodaj(Wybor::Miejsce(q, spod), t + 1e-3); }
            }
        }
    }
    if let (Some((w, t)), Some((Wybor::Czesc(_), _))) = (&przez, &naj) {
        if *t <= lam + 1e-6 { return Some((w.clone(), *t)); }
    }
    naj
}

/// Kierunek co 45 stopni: punkt `b` dosuniety do najblizszej prostej przez `a` (poziomej, pionowej albo ukosnej).
pub fn kat_45(a: P, b: P) -> P {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let kat = dy.atan2(dx);
    let k = (kat / std::f64::consts::FRAC_PI_4).round() * std::f64::consts::FRAC_PI_4;
    let (s, c) = k.sin_cos();
    let l = dx * c + dy * s;
    [a[0] + l * c, a[1] + l * s]
}

/// Dwa odcinki od `a` do `b`: najpierw prosty (poziomo/pionowo), potem ukos 45 stopni - jak w KiCadzie.
pub fn zalamanie(a: P, b: P) -> Vec<P> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let (ax, ay) = (dx.abs(), dy.abs());
    if ax < 1e-9 || ay < 1e-9 || (ax - ay).abs() < 1e-9 { return vec![a, b]; }
    let m = ax.min(ay);
    let rog = if ax > ay { [b[0] - dx.signum() * m, a[1]] } else { [a[0], b[1] - dy.signum() * m] };
    vec![a, rog, b]
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn zalamanie_45() {
        let z = zalamanie([0.0, 0.0], [5.0, 2.0]);
        assert_eq!(z, vec![[0.0, 0.0], [3.0, 0.0], [5.0, 2.0]]);
        let k = kat_45([0.0, 0.0], [3.0, 2.9]);
        assert!((k[0] - k[1]).abs() < 1e-9);
    }
}

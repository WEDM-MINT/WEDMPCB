//! (#39, 2026-12-14) Ksztalt plytki jak polilinia: zewnetrzny obrys Edge.Cuts jako wielokat, w ktorym kazdy
//! naroznik ma promien zaokraglenia (0 = ostry). Prosba uzytkownika: "latwa zmiana ksztaltu plytki - jakby byla polilinia".
//! Okno przesuwa narozniki i boki, dodaje i usuwa narozniki; po zmianie odcinki i luki liczone sa od nowa
//! (`elementy`), a w pliku podmieniane sa tylko elementy tego obrysu (`Zmiana::Obrys`).

use crate::geometria::{luk_punkty, odl, P};
use crate::plytka::Plytka;

#[derive(Clone, Debug, PartialEq)]
pub struct Obrys {
    pub wierz: Vec<P>,
    /// promien zaokraglenia kazdego naroznika (mm), 0 = ostry
    pub r: Vec<f64>,
}

/// Odcinek albo luk (poczatek, punkt na luku, koniec) obrysu.
#[derive(Clone, Debug, PartialEq)]
pub enum El { Odcinek(P, P), Luk(P, P, P) }

fn sub(a: P, b: P) -> P { [a[0] - b[0], a[1] - b[1]] }
fn dl(a: P) -> f64 { (a[0] * a[0] + a[1] * a[1]).sqrt() }
fn nrm(a: P) -> P { let l = dl(a).max(1e-12); [a[0] / l, a[1] / l] }

/// Przeciecie prostych p1 + t*d1 i p2 + u*d2.
fn przeciecie(p1: P, d1: P, p2: P, d2: P) -> Option<P> {
    let w = d1[0] * d2[1] - d1[1] * d2[0];
    if w.abs() < 1e-9 * dl(d1).max(1e-12) * dl(d2).max(1e-12) { return None; }
    let t = ((p2[0] - p1[0]) * d2[1] - (p2[1] - p1[1]) * d2[0]) / w;
    Some([p1[0] + d1[0] * t, p1[1] + d1[1] * t])
}

fn srodek_okregu(a: P, m: P, b: P) -> Option<P> {
    let d = 2.0 * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]));
    if d.abs() < 1e-12 { return None; }
    let sq = |p: P| p[0] * p[0] + p[1] * p[1];
    Some([
        (sq(a) * (m[1] - b[1]) + sq(m) * (b[1] - a[1]) + sq(b) * (a[1] - m[1])) / d,
        (sq(a) * (b[0] - m[0]) + sq(m) * (a[0] - b[0]) + sq(b) * (m[0] - a[0])) / d,
    ])
}

fn zaokr(q: P) -> P { [(q[0] * 1e6).round() / 1e6, (q[1] * 1e6).round() / 1e6] }

/// Zewnetrzny obrys plytki jako wielokat z promieniami, razem z miejscami jego elementow w pliku i grubosc linii.
pub fn odczytaj(p: &Plytka) -> Result<(Obrys, Vec<(usize, usize)>, f64), String> {
    let szer = p.krawedzie.first().map(|k| k.szer).unwrap_or(0.1);
    // prostokat narysowany jednym elementem - (#43, przeglad kodu) bierzemy go tylko wtedy, gdy jest wiekszy
    // od kazdej petli z linii i lukow; inaczej to wyciecie w plytce, a nie jej obrys
    let prost = p.krawedzie.iter().filter(|k| k.prostokat).max_by(|x, y| pole_bb(x.a, x.b).partial_cmp(&pole_bb(y.a, y.b)).unwrap_or(std::cmp::Ordering::Equal));
    // petle z odcinkow i lukow
    let el: Vec<(El, (usize, usize))> = p.krawedzie.iter().filter(|k| !k.prostokat).map(|k| (match k.srodek {
        Some(m) => El::Luk(k.a, m, k.b), None => El::Odcinek(k.a, k.b) }, k.zakres)).collect();
    let konce = |e: &El| match e { El::Odcinek(a, b) | El::Luk(a, _, b) => (*a, *b) };
    let odwroc = |e: &El| match e { El::Odcinek(a, b) => El::Odcinek(*b, *a), El::Luk(a, m, b) => El::Luk(*b, *m, *a) };
    let mut uzyte = vec![false; el.len()];
    let mut petle: Vec<Vec<(El, (usize, usize))>> = vec![];
    for i in 0..el.len() {
        if uzyte[i] { continue; }
        uzyte[i] = true;
        let mut petla = vec![el[i].clone()];
        let start = konce(&el[i].0).0;
        loop {
            let kon = konce(&petla.last().unwrap().0).1;
            if odl(kon, start) < 1e-3 && petla.len() > 1 { break; }
            let nast = (0..el.len()).find(|&j| !uzyte[j] && { let (a, b) = konce(&el[j].0); odl(a, kon) < 1e-3 || odl(b, kon) < 1e-3 });
            match nast {
                Some(j) => {
                    uzyte[j] = true;
                    let e = if odl(konce(&el[j].0).0, kon) < 1e-3 { el[j].0.clone() } else { odwroc(&el[j].0) };
                    petla.push((e, el[j].1));
                }
                None => break,
            }
        }
        if odl(konce(&petla.last().unwrap().0).1, start) < 1e-3 { petle.push(petla); }
    }
    let bb = |pt: &Vec<(El, (usize, usize))>| {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for (e, _) in pt { let (a, c) = konce(e); for q in [a, c] { b[0] = b[0].min(q[0]); b[1] = b[1].min(q[1]); b[2] = b[2].max(q[0]); b[3] = b[3].max(q[1]); } }
        (b[2] - b[0]) * (b[3] - b[1])
    };
    let petla = petle.into_iter().max_by(|a, b| bb(a).partial_cmp(&bb(b)).unwrap_or(std::cmp::Ordering::Equal));
    if let Some(k) = prost {
        if petla.as_ref().map(|pt| pole_bb(k.a, k.b) > bb(pt)).unwrap_or(true) {
            let (a, b) = (k.a, k.b);
            return Ok((Obrys { wierz: vec![a, [b[0], a[1]], b, [a[0], b[1]]], r: vec![0.0; 4] }, vec![k.zakres], k.szer));
        }
    }
    let petla = petla.ok_or("płytka nie ma zamkniętego obrysu (Edge.Cuts)")?;
    let n = petla.len();
    let mut o = Obrys { wierz: vec![], r: vec![] };
    for i in 0..n {
        match &petla[i].0 {
            El::Luk(a, m, b) => {
                let c = srodek_okregu(*a, *m, *b).ok_or("łuk obrysu bez środka")?;
                let (ra, rb) = (sub(*a, c), sub(*b, c));
                let w = przeciecie(*a, [-ra[1], ra[0]], *b, [-rb[1], rb[0]]).ok_or("obrys ma półokrąg - takiego kształtu nie edytuję jak polilinii")?;
                // (#43, przeglad kodu) luk musi byc zaokragleniem naroznika: styczny do sasiednich prostych boków.
                // Wybrzuszony bok zamieniony na "naroznik z promieniem" po cichu zmienilby ksztalt plytki.
                let styczny = |sasiad: &El, koniec: P| match sasiad {
                    El::Odcinek(p0, p1) => {
                        let inny = if odl(*p0, koniec) < 1e-3 { *p1 } else { *p0 };
                        let (u, v) = (sub(koniec, inny), sub(w, koniec));
                        let (lu, lv) = (dl(u), dl(v));
                        lu < 1e-9 || lv < 1e-9 || ((u[0] * v[1] - u[1] * v[0]) / (lu * lv)).abs() < 0.02 && (u[0] * v[0] + u[1] * v[1]) > 0.0
                    }
                    El::Luk(..) => true,
                };
                if !styczny(&petla[(i + n - 1) % n].0, *a) || !styczny(&petla[(i + 1) % n].0, *b) {
                    return Err("obrys ma łuk, który nie jest zaokrągleniem narożnika - takiego kształtu nie edytuję jak polilinii".into());
                }
                // plik trzyma punkt na luku z 6 miejscami - naroznik i promien zaokraglone do 0,0001 mm
                let z4 = |v: f64| (v * 1e4).round() / 1e4;
                o.wierz.push([z4(w[0]), z4(w[1])]);
                o.r.push(z4(dl(ra)));
            }
            El::Odcinek(_, b) => {
                if let El::Odcinek(..) = petla[(i + 1) % n].0 { o.wierz.push(*b); o.r.push(0.0); }
            }
        }
    }
    if o.wierz.len() < 3 { return Err("obrys ma mniej niż 3 narożniki".into()); }
    Ok((o, petla.iter().map(|x| x.1).collect(), szer))
}

fn pole_bb(a: P, b: P) -> f64 { ((b[0] - a[0]) * (b[1] - a[1])).abs() }

/// Odcinki i luki obrysu (zaokraglenia narozników). Blad, gdy promien nie miesci sie na bokach.
pub fn elementy(o: &Obrys) -> Result<Vec<El>, String> {
    // (#43) NaN po cichu gubil naroznik (porownania z NaN sa falszywe) - odrzucamy od razu
    if o.wierz.iter().flatten().chain(o.r.iter()).any(|v| !v.is_finite()) { return Err("obrys: niepoprawna liczba (NaN)".into()); }
    if o.r.iter().any(|r| *r < 0.0) { return Err("obrys: ujemny promień".into()); }
    let n = o.wierz.len();
    if n < 3 { return Err("obrys potrzebuje co najmniej 3 narożników".into()); }
    // dla kazdego naroznika: (punkt na boku do poprzedniego, luk?, punkt na boku do nastepnego), odleglosc stycznej
    let mut rogi = vec![];
    for i in 0..n {
        let (pp, v, nn) = (o.wierz[(i + n - 1) % n], o.wierz[i], o.wierz[(i + 1) % n]);
        let (u1, u2) = (nrm(sub(pp, v)), nrm(sub(nn, v)));
        let cos = (u1[0] * u2[0] + u1[1] * u2[1]).clamp(-1.0, 1.0);
        let fi = cos.acos();
        let r = o.r[i].max(0.0);
        if r < 1e-9 || fi < 1e-3 || fi > std::f64::consts::PI - 1e-3 { rogi.push((v, None, v, 0.0)); continue; }
        let t = r / (fi / 2.0).tan();
        let s = [v[0] + u1[0] * t, v[1] + u1[1] * t];
        let e = [v[0] + u2[0] * t, v[1] + u2[1] * t];
        let bis = nrm([u1[0] + u2[0], u1[1] + u2[1]]);
        let h = r / (fi / 2.0).sin();
        let c = [v[0] + bis[0] * h, v[1] + bis[1] * h];
        let m = [c[0] - bis[0] * r, c[1] - bis[1] * r];
        rogi.push((s, Some(m), e, t));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        if rogi[i].3 + rogi[j].3 > odl(o.wierz[i], o.wierz[j]) + 1e-6 {
            return Err(format!("promień zaokrąglenia za duży na boku między narożnikami {} i {}", i + 1, j + 1));
        }
    }
    let mut el = vec![];
    for i in 0..n {
        let (s, m, e, _) = rogi[i];
        if let Some(m) = m { el.push(El::Luk(zaokr(s), zaokr(m), zaokr(e))); }
        let s2 = rogi[(i + 1) % n].0;
        if odl(e, s2) > 1e-6 { el.push(El::Odcinek(zaokr(e), zaokr(s2))); }
    }
    Ok(el)
}

/// Lamana obrysu do rysowania (luki rozbite).
pub fn punkty(o: &Obrys) -> Vec<P> {
    let el = match elementy(o) { Ok(e) => e, Err(_) => { let mut v = o.wierz.clone(); v.push(o.wierz[0]); return v; } };
    let mut v = vec![];
    for e in &el {
        match e { El::Odcinek(a, b) => { v.push(*a); v.push(*b); } El::Luk(a, m, b) => v.extend(luk_punkty(*a, *m, *b, 5.0)) }
    }
    if let Some(f) = v.first().copied() { v.push(f); }
    v
}

pub fn przesun_wierzcholek(o: &Obrys, i: usize, q: P) -> Obrys {
    let mut x = o.clone();
    if i < x.wierz.len() { x.wierz[i] = zaokr(q); }
    x
}

/// Bok i -> i+1 przesuniety o `d`; sasiednie boki zachowuja kierunek (jak przeciaganie odcinka sciezki, #32).
pub fn przesun_bok(o: &Obrys, i: usize, d: P) -> Obrys {
    let n = o.wierz.len();
    let mut x = o.clone();
    let (a, b) = (o.wierz[i], o.wierz[(i + 1) % n]);
    let kier = sub(b, a);
    let a2 = [a[0] + d[0], a[1] + d[1]];
    let pp = o.wierz[(i + n - 1) % n];
    let nn = o.wierz[(i + 2) % n];
    x.wierz[i] = zaokr(przeciecie(a2, kier, pp, sub(a, pp)).unwrap_or(a2));
    x.wierz[(i + 1) % n] = zaokr(przeciecie(a2, kier, nn, sub(b, nn)).unwrap_or([b[0] + d[0], b[1] + d[1]]));
    x
}

/// (#69) Promien naroznika `i` po przeciagnieciu o `d`: w glab plytki = wiekszy, na zewnatrz = mniejszy. Srodek luku
/// jedzie za kursorem. Skok 0,1 mm; nie wiecej, niz miesci sie na bokach. `wszystkie` = ten sam promien wszedzie.
pub fn zmien_promien(o: &Obrys, i: usize, d: P, wszystkie: bool) -> Obrys {
    let n = o.wierz.len();
    if i >= n { return o.clone(); }
    let v = o.wierz[i];
    let (u1, u2) = (nrm(sub(o.wierz[(i + n - 1) % n], v)), nrm(sub(o.wierz[(i + 1) % n], v)));
    let bis = nrm([u1[0] + u2[0], u1[1] + u2[1]]);
    let fi = (u1[0] * u2[0] + u1[1] * u2[1]).clamp(-1.0, 1.0).acos();
    let r = (o.r[i] + (d[0] * bis[0] + d[1] * bis[1]) * (fi / 2.0).sin()).max(0.0);
    let z = |r: f64| {
        let mut x = o.clone();
        if wszystkie { x.r.iter_mut().for_each(|q| *q = r); } else { x.r[i] = r; }
        x
    };
    let x = z((r * 10.0).round() / 10.0);
    if elementy(&x).is_ok() { return x; }
    let (mut a, mut b) = (0.0, r + 0.1);
    for _ in 0..40 { let m = (a + b) / 2.0; if elementy(&z(m)).is_ok() { a = m; } else { b = m; } }
    // zapas 1e-6 zjada zaokraglenie do setnych w dol
    z(((a + 1e-6) * 100.0).floor() / 100.0)
}

/// (#69) Wymiary calej plytki: (xmin, ymin, xmax, ymax).
pub fn gabaryt(o: &Obrys) -> [f64; 4] {
    punkty(o).iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |g, q| [g[0].min(q[0]), g[1].min(q[1]), g[2].max(q[0]), g[3].max(q[1])])
}

/// Nowy naroznik (ostry) w punkcie `q` na boku i -> i+1.
pub fn dodaj(o: &Obrys, i: usize, q: P) -> Obrys {
    let mut x = o.clone();
    x.wierz.insert(i + 1, zaokr(q));
    x.r.insert(i + 1, 0.0);
    x
}

pub fn usun(o: &Obrys, i: usize) -> Result<Obrys, String> {
    if o.wierz.len() <= 3 { return Err("obrys musi mieć co najmniej 3 narożniki".into()); }
    let mut x = o.clone();
    x.wierz.remove(i);
    x.r.remove(i);
    Ok(x)
}

/// Najblizszy bok (numer, punkt na nim, odleglosc).
pub fn najblizszy_bok(o: &Obrys, q: P) -> Option<(usize, P, f64)> {
    let n = o.wierz.len();
    (0..n).map(|i| {
        let (a, b) = (o.wierz[i], o.wierz[(i + 1) % n]);
        let ab = sub(b, a);
        let t = (((q[0] - a[0]) * ab[0] + (q[1] - a[1]) * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-12)).clamp(0.0, 1.0);
        let pt = [a[0] + ab[0] * t, a[1] + ab[1] * t];
        (i, pt, odl(pt, q))
    }).min_by(|x, y| x.2.partial_cmp(&y.2).unwrap())
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn promien_ciagniety_naroznikiem() {
        let o = Obrys { wierz: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 60.0], [0.0, 60.0]], r: vec![2.0; 4] };
        // w glab = wiekszy, tylko ten naroznik; na zewnatrz = mniejszy, nie ponizej zera
        assert_eq!(zmien_promien(&o, 0, [1.0, 1.0], false).r, vec![3.0, 2.0, 2.0, 2.0]);
        assert_eq!(zmien_promien(&o, 2, [-1.0, -1.0], true).r, vec![3.0; 4]);
        assert_eq!(zmien_promien(&o, 0, [-9.0, -9.0], false).r[0], 0.0);
        // ogranicznik: wszystkie najwyzej pol krotszego boku, jeden tyle, ile zostawia sasiad
        assert_eq!(zmien_promien(&o, 0, [90.0, 90.0], true).r, vec![20.0; 4]);
        assert_eq!(zmien_promien(&o, 0, [90.0, 90.0], false).r[0], 38.0);
        let g = gabaryt(&zmien_promien(&o, 0, [90.0, 90.0], true));
        assert!(g.iter().zip([0.0, 0.0, 40.0, 60.0]).all(|(a, b)| (a - b).abs() < 1e-9), "{g:?}");
    }

    #[test]
    fn bok_przesuwany_rownolegle() {
        let o = Obrys { wierz: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], r: vec![0.0; 4] };
        let x = przesun_bok(&o, 1, [2.0, 0.5]);
        assert_eq!(x.wierz[1], [12.0, 0.0]);
        assert_eq!(x.wierz[2], [12.0, 10.0]);
    }
}

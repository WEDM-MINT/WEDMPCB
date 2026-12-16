//! Geometria 2D na plytce (uklad KiCada: y w dol): obrot, luki, laczenie krawedzi w petle,
//! punkt w wielokacie, odleglosci, triangulacja wielokata (do rysowania plytki i wylewek).
pub type P = [f64; 2];

/// Obrot punktu o kat w stopniach tak jak w KiCadzie (dodatni = w lewo na ekranie, przy osi y w dol).
pub fn obroc(p: P, kat: f64) -> P {
    if kat == 0.0 { return p; }
    let (s, c) = kat.to_radians().sin_cos();
    [p[0] * c + p[1] * s, -p[0] * s + p[1] * c]
}

pub fn odl(a: P, b: P) -> f64 { ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt() }

/// Odleglosc punktu od odcinka.
pub fn odl_od_odcinka(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    if l2 < 1e-18 { return odl(p, a); }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
    odl(p, [a[0] + t * dx, a[1] + t * dy])
}

/// Luk przez trzy punkty jako lamana (krok w stopniach).
pub fn luk_punkty(a: P, m: P, b: P, krok: f64) -> Vec<P> {
    let d = 2.0 * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]));
    if d.abs() < 1e-12 { return vec![a, b]; }
    let sq = |p: P| p[0] * p[0] + p[1] * p[1];
    let c = [
        (sq(a) * (m[1] - b[1]) + sq(m) * (b[1] - a[1]) + sq(b) * (a[1] - m[1])) / d,
        (sq(a) * (b[0] - m[0]) + sq(m) * (a[0] - b[0]) + sq(b) * (m[0] - a[0])) / d,
    ];
    let r = odl(a, c);
    let ka = (a[1] - c[1]).atan2(a[0] - c[0]);
    let km = (m[1] - c[1]).atan2(m[0] - c[0]);
    let kb = (b[1] - c[1]).atan2(b[0] - c[0]);
    let tau = std::f64::consts::TAU;
    let norm = |x: f64| ((x % tau) + tau) % tau;
    // kierunek: przez m
    let (dm, db) = (norm(km - ka), norm(kb - ka));
    let zakres = if dm <= db { db } else { db - tau };
    let n = ((zakres.abs().to_degrees() / krok).ceil() as usize).max(2);
    (0..=n).map(|i| { let t = ka + zakres * i as f64 / n as f64; [c[0] + r * t.cos(), c[1] + r * t.sin()] }).collect()
}

/// Laczy kawalki krawedzi (lamane) w zamkniete petle po wspolnych koncach.
pub fn zlacz_w_petle(mut kawalki: Vec<Vec<P>>) -> Vec<Vec<P>> {
    kawalki.retain(|k| k.len() >= 2);
    let tol = 0.01;
    let mut petle = vec![];
    while let Some(mut biezaca) = kawalki.pop() {
        loop {
            let koniec = *biezaca.last().unwrap();
            if odl(koniec, biezaca[0]) < tol && biezaca.len() > 2 { break; }
            let nast = kawalki.iter().position(|k| odl(k[0], koniec) < tol || odl(*k.last().unwrap(), koniec) < tol);
            match nast {
                Some(i) => {
                    let mut k = kawalki.remove(i);
                    if odl(k[0], koniec) >= tol { k.reverse(); }
                    biezaca.extend(k.into_iter().skip(1));
                }
                None => break,
            }
        }
        if biezaca.len() > 2 && odl(*biezaca.last().unwrap(), biezaca[0]) < tol { biezaca.pop(); }
        if biezaca.len() >= 3 { petle.push(biezaca); }
    }
    petle
}

/// Pole ze znakiem (dodatnie = przeciwnie do zegara w ukladzie x w prawo, y w gore).
pub fn pole(w: &[P]) -> f64 {
    let n = w.len();
    (0..n).map(|i| { let (a, b) = (w[i], w[(i + 1) % n]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() / 2.0
}

pub fn w_wielokacie(p: P, w: &[P]) -> bool {
    let mut wew = false;
    let n = w.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (w[i], w[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] { wew = !wew; }
        j = i;
    }
    wew
}

/// Triangulacja wielokata prostego metoda obcinania uszu. Zwraca trojki indeksow.
/// Wypelnienia KiCada bywaja "rozciete" (wspolne krawedzie mostkow) - takie miejsca przechodza dzieki tolerancji.
pub fn trojkaty(w: &[P]) -> Vec<[usize; 3]> {
    let n = w.len();
    if n < 3 { return vec![]; }
    let mut idx: Vec<usize> = (0..n).collect();
    if pole(w) < 0.0 { idx.reverse(); }
    let mut o = Vec::with_capacity(n);
    let krzyz = |a: P, b: P, c: P| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let mut proby = 0;
    let mut i = 0;
    while idx.len() > 3 && proby < idx.len() * 2 + 10 {
        let m = idx.len();
        let (ia, ib, ic) = (idx[(i + m - 1) % m], idx[i % m], idx[(i + 1) % m]);
        let (a, b, c) = (w[ia], w[ib], w[ic]);
        let k = krzyz(a, b, c);
        let mut ucho = k > 1e-12;
        if ucho {
            for &j in &idx {
                if j == ia || j == ib || j == ic { continue; }
                let p = w[j];
                if (p == a) || (p == b) || (p == c) { continue; }
                if krzyz(a, b, p) > 0.0 && krzyz(b, c, p) > 0.0 && krzyz(c, a, p) > 0.0 { ucho = false; break; }
            }
        } else if k.abs() <= 1e-12 {
            // punkt na prostej - usun bez trojkata
            idx.remove(i % m);
            proby = 0;
            continue;
        }
        if ucho {
            o.push([ia, ib, ic]);
            idx.remove(i % m);
            proby = 0;
        } else {
            i += 1;
            proby += 1;
        }
        if !idx.is_empty() { i %= idx.len(); }
    }
    if idx.len() == 3 { o.push([idx[0], idx[1], idx[2]]); }
    o
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn obrot_jak_kicad() {
        // +x obrocony o 90 stopni w lewo wskazuje w gore ekranu, czyli -y
        let p = obroc([1.0, 0.0], 90.0);
        assert!((p[0]).abs() < 1e-12 && (p[1] + 1.0).abs() < 1e-12);
    }

    #[test]
    fn prostokat_z_czterech_linii() {
        let k = vec![vec![[0.0, 0.0], [10.0, 0.0]], vec![[10.0, 5.0], [10.0, 0.0]], vec![[10.0, 5.0], [0.0, 5.0]], vec![[0.0, 5.0], [0.0, 0.0]]];
        let p = zlacz_w_petle(k);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].len(), 4);
        assert!((pole(&p[0]).abs() - 50.0).abs() < 1e-9);
    }

    #[test]
    fn triangulacja_litery_l() {
        let w = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 1.0], [1.0, 1.0], [1.0, 4.0], [0.0, 4.0]];
        let t = trojkaty(&w);
        assert_eq!(t.len(), 4);
        let suma: f64 = t.iter().map(|t| pole(&[w[t[0]], w[t[1]], w[t[2]]]).abs()).sum();
        assert!((suma - 7.0).abs() < 1e-9);
    }

    #[test]
    fn luk_cwiartka() {
        let l = luk_punkty([1.0, 0.0], [0.70710678, 0.70710678], [0.0, 1.0], 5.0);
        assert!(l.len() >= 19);
        for p in &l { assert!((odl(*p, [0.0, 0.0]) - 1.0).abs() < 1e-6); }
    }

    #[test]
    fn punkt_w_wielokacie() {
        let w = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]];
        assert!(w_wielokacie([2.0, 2.0], &w));
        assert!(!w_wielokacie([5.0, 2.0], &w));
    }
}

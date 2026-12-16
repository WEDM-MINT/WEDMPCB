//! Polaczenia elektryczne na plytce: ktore pady, sciezki, przelotki i wylewki tej samej sieci stykaja sie ze soba,
//! i jakich polaczen jeszcze brakuje (linie "powietrzne" jak w KiCadzie - najkrotsze drzewo miedzy wyspami sieci).
use crate::geometria::{obroc, odl, odl_od_odcinka, w_wielokacie, P};
use crate::plytka::{Pad, Plytka};
use std::collections::HashMap;

/// Brakujace polaczenie miedzy dwoma punktami sieci.
#[derive(Clone, Debug)]
pub struct Brak {
    pub siec: String,
    pub a: Koniec,
    pub b: Koniec,
    pub dlugosc: f64,
}

/// Koniec polaczenia: pad czesci, przelotka albo koniec sciezki.
#[derive(Clone, Debug)]
pub struct Koniec {
    pub poz: P,
    /// np. "U1.5", "przelotka", "ścieżka"
    pub opis: String,
    /// warstwy miedzi, na ktorych lezy
    pub warstwy: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum El { Pad(usize, usize), Sc(usize), Prz(usize), Str(usize, usize) }

struct Uf(Vec<usize>);
impl Uf {
    fn nowy(n: usize) -> Uf { Uf((0..n).collect()) }
    fn szukaj(&mut self, mut x: usize) -> usize {
        while self.0[x] != x { self.0[x] = self.0[self.0[x]]; x = self.0[x]; }
        x
    }
    fn polacz(&mut self, a: usize, b: usize) { let (a, b) = (self.szukaj(a), self.szukaj(b)); if a != b { self.0[a] = b; } }
}

/// Czy punkt lezy w padzie (prostokat/owal obrocony, z mala tolerancja).
pub fn w_padzie(p: P, pad: &Pad, tol: f64) -> bool {
    let l = obroc([p[0] - pad.poz[0], p[1] - pad.poz[1]], -pad.kat);
    let (hx, hy) = (pad.rozmiar[0] / 2.0 + tol, pad.rozmiar[1] / 2.0 + tol);
    match pad.ksztalt.as_str() {
        "circle" => odl(l, [0.0, 0.0]) <= pad.rozmiar[0] / 2.0 + tol,
        _ => l[0].abs() <= hx && l[1].abs() <= hy,
    }
}

/// (2026-12-14) Odleglosc punktu od miedzi padu (0 w srodku): prostokat, kolo, owal i prostokat z zaokragleniem
/// liczone dokladnie. Dlaczego: `w_padzie` z tolerancja powieksza pad jak prostokat z ostrymi rogami, wiec ukosna
/// sciezka obok rogu padu wychodzila "za blisko", choc KiCad (DRC) liczy prawdziwa odleglosc - falszywe kolizje
/// po Freeroutingu (#4). Trapez i custom jak prostokat obwiedni (ostroznie, moze zawyzac).
pub fn odl_od_padu(p: P, pad: &Pad) -> f64 {
    let l = obroc([p[0] - pad.poz[0], p[1] - pad.poz[1]], -pad.kat);
    let (hx, hy) = (pad.rozmiar[0] / 2.0, pad.rozmiar[1] / 2.0);
    // promien zaokraglenia rogow: kolo i owal = polowa krotszego boku, roundrect = rratio x krotszy bok
    let r = match pad.ksztalt.as_str() {
        "circle" => return (odl(l, [0.0, 0.0]) - hx).max(0.0),
        "oval" => hx.min(hy),
        "roundrect" => (pad.zaokr * 2.0 * hx.min(hy)).min(hx.min(hy)),
        _ => 0.0,
    };
    // prostokat zmniejszony o r, potem odleglosc minus r (suma Minkowskiego z kolem)
    let dx = (l[0].abs() - (hx - r)).max(0.0);
    let dy = (l[1].abs() - (hy - r)).max(0.0);
    ((dx * dx + dy * dy).sqrt() - r).max(0.0)
}

fn wspolna(a: &[String], b: &[String]) -> bool { a.iter().any(|x| b.contains(x)) }

/// Warstwy miedzy dwiema warstwami przelotki (wlacznie).
pub fn warstwy_przelotki(p: &Plytka, a: &str, b: &str) -> Vec<String> {
    let ia = p.miedz.iter().position(|x| x == a).unwrap_or(0);
    let ib = p.miedz.iter().position(|x| x == b).unwrap_or(p.miedz.len().saturating_sub(1));
    let (o, d) = (ia.min(ib), ia.max(ib));
    p.miedz[o..=d.min(p.miedz.len().saturating_sub(1))].to_vec()
}

/// Brakujace polaczenia calej plytki (albo jednej sieci).
pub fn braki(p: &Plytka, tylko: Option<&str>) -> Vec<Brak> {
    // elementy pogrupowane wg sieci
    let mut sieci: HashMap<&str, Vec<El>> = HashMap::new();
    for (ci, c) in p.czesci.iter().enumerate() {
        for (pi, pad) in c.pady.iter().enumerate() {
            if !pad.siec.is_empty() && !pad.warstwy.is_empty() { sieci.entry(pad.siec.as_str()).or_default().push(El::Pad(ci, pi)); }
        }
    }
    for (i, s) in p.sciezki.iter().enumerate() { if !s.siec.is_empty() { sieci.entry(s.siec.as_str()).or_default().push(El::Sc(i)); } }
    for (i, v) in p.przelotki.iter().enumerate() { if !v.siec.is_empty() { sieci.entry(v.siec.as_str()).or_default().push(El::Prz(i)); } }
    for (i, z) in p.strefy.iter().enumerate() {
        if z.zakaz || z.siec.is_empty() { continue; }
        for j in 0..z.wypelnienia.len() { sieci.entry(z.siec.as_str()).or_default().push(El::Str(i, j)); }
    }
    let warstwy_prz: Vec<Vec<String>> = p.przelotki.iter().map(|v| warstwy_przelotki(p, &v.warstwy[0], &v.warstwy[1])).collect();
    let mut wynik = vec![];
    let mut nazwy: Vec<&&str> = sieci.keys().collect();
    nazwy.sort();
    for siec in nazwy {
        if let Some(t) = tylko { if t != *siec { continue; } }
        let el = &sieci[*siec];
        if el.iter().filter(|e| matches!(e, El::Pad(..))).count() < 2 { continue; }
        let mut uf = Uf::nowy(el.len());
        // punkty styku kazdego elementu: (punkt, warstwy)
        for i in 0..el.len() {
            for j in i + 1..el.len() {
                if styka(p, &warstwy_prz, el[i], el[j]) { uf.polacz(i, j); }
            }
        }
        // kotwice wysp: pady, przelotki, konce sciezek
        let mut wyspy: HashMap<usize, Vec<Koniec>> = HashMap::new();
        for (i, e) in el.iter().enumerate() {
            let r = uf.szukaj(i);
            let k: Vec<Koniec> = match *e {
                El::Pad(c, q) => {
                    let pad = &p.czesci[c].pady[q];
                    vec![Koniec { poz: pad.poz, opis: format!("{}.{}", p.czesci[c].oznaczenie, pad.numer), warstwy: pad.warstwy.clone() }]
                }
                El::Prz(v) => vec![Koniec { poz: p.przelotki[v].poz, opis: "przelotka".into(), warstwy: warstwy_prz[v].clone() }],
                El::Sc(s) => {
                    let s = &p.sciezki[s];
                    vec![Koniec { poz: s.a, opis: "ścieżka".into(), warstwy: vec![s.warstwa.clone()] }, Koniec { poz: s.b, opis: "ścieżka".into(), warstwy: vec![s.warstwa.clone()] }]
                }
                El::Str(..) => vec![],
            };
            wyspy.entry(r).or_default().extend(k);
        }
        let mut wyspy: Vec<Vec<Koniec>> = wyspy.into_values().filter(|v| !v.is_empty()).collect();
        wyspy.sort_by(|a, b| a[0].opis.cmp(&b[0].opis));
        if wyspy.len() < 2 { continue; }
        // najkrotsze drzewo (Prim) miedzy wyspami; odleglosc wysp = najblizsza para kotwic
        let n = wyspy.len();
        let mut w_drzewie = vec![false; n];
        w_drzewie[0] = true;
        for _ in 1..n {
            let mut naj: Option<(f64, usize, usize, usize, usize)> = None;
            for a in (0..n).filter(|&a| w_drzewie[a]) {
                for b in (0..n).filter(|&b| !w_drzewie[b]) {
                    for (ia, ka) in wyspy[a].iter().enumerate() {
                        for (ib, kb) in wyspy[b].iter().enumerate() {
                            let d = odl(ka.poz, kb.poz);
                            if naj.map(|x| d < x.0).unwrap_or(true) { naj = Some((d, a, ia, b, ib)); }
                        }
                    }
                }
            }
            let (d, a, ia, b, ib) = match naj { Some(x) => x, None => break };
            w_drzewie[b] = true;
            wynik.push(Brak { siec: siec.to_string(), a: wyspy[a][ia].clone(), b: wyspy[b][ib].clone(), dlugosc: d });
        }
    }
    wynik
}

/// Pady kazdej sieci: siec -> [(oznaczenie, numer padu)], bez powtorzen (pole masy rozbite na kilka padow
/// o tym samym numerze liczy sie raz). Do podswietlania padow, z ktorymi laczy sie zaznaczona czesc albo pad (#6).
pub fn pady_wg_sieci(p: &Plytka) -> HashMap<String, Vec<(String, String)>> {
    let mut m: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for c in &p.czesci {
        for pad in &c.pady {
            if pad.siec.is_empty() { continue; }
            let v = m.entry(pad.siec.clone()).or_default();
            let k = (c.oznaczenie.clone(), pad.numer.clone());
            if !v.contains(&k) { v.push(k); }
        }
    }
    m
}

fn styka(p: &Plytka, wprz: &[Vec<String>], a: El, b: El) -> bool {
    use El::*;
    match (a, b) {
        (Pad(c1, p1), Pad(c2, p2)) => {
            // pady tej samej czesci o tym samym numerze (np. pole masy rozbite na kilka) albo nachodzace na siebie
            let (x, y) = (&p.czesci[c1].pady[p1], &p.czesci[c2].pady[p2]);
            wspolna(&x.warstwy, &y.warstwy) && (w_padzie(x.poz, y, 0.0) || w_padzie(y.poz, x, 0.0))
        }
        (Pad(c, q), Sc(s)) | (Sc(s), Pad(c, q)) => {
            let (pad, s) = (&p.czesci[c].pady[q], &p.sciezki[s]);
            pad.warstwy.contains(&s.warstwa) && (w_padzie(s.a, pad, s.szer / 2.0) || w_padzie(s.b, pad, s.szer / 2.0) || odl_od_odcinka(pad.poz, s.a, s.b) <= s.szer / 2.0)
        }
        (Pad(c, q), Prz(v)) | (Prz(v), Pad(c, q)) => {
            let (pad, v2) = (&p.czesci[c].pady[q], &p.przelotki[v]);
            wspolna(&pad.warstwy, &wprz[v]) && w_padzie(v2.poz, pad, v2.srednica / 2.0)
        }
        (Sc(i), Sc(j)) => {
            let (s, t) = (&p.sciezki[i], &p.sciezki[j]);
            if s.warstwa != t.warstwa { return false; }
            let r = s.szer.max(t.szer) / 2.0;
            odl_od_odcinka(s.a, t.a, t.b) <= r || odl_od_odcinka(s.b, t.a, t.b) <= r || odl_od_odcinka(t.a, s.a, s.b) <= r || odl_od_odcinka(t.b, s.a, s.b) <= r
        }
        (Sc(s), Prz(v)) | (Prz(v), Sc(s)) => {
            let (s, v2) = (&p.sciezki[s], &p.przelotki[v]);
            wprz[v].contains(&s.warstwa) && odl_od_odcinka(v2.poz, s.a, s.b) <= v2.srednica / 2.0 + s.szer / 2.0 - 1e-6
        }
        (Prz(i), Prz(j)) => odl(p.przelotki[i].poz, p.przelotki[j].poz) <= (p.przelotki[i].srednica + p.przelotki[j].srednica) / 2.0,
        (Str(z, f), e) | (e, Str(z, f)) => {
            let (warstwa, wiel) = &p.strefy[z].wypelnienia[f];
            match e {
                Pad(c, q) => { let pad = &p.czesci[c].pady[q]; pad.warstwy.contains(warstwa) && w_wielokacie(pad.poz, wiel) }
                Sc(s) => { let s = &p.sciezki[s]; &s.warstwa == warstwa && (w_wielokacie(s.a, wiel) || w_wielokacie(s.b, wiel)) }
                Prz(v) => wprz[v].contains(warstwa) && w_wielokacie(p.przelotki[v].poz, wiel),
                Str(z2, f2) => {
                    // dwie wylewki: ta sama warstwa i wspolny punkt (rzadkie) - polaczone przez przelotki, nie tutaj
                    let (w2, wiel2) = &p.strefy[z2].wypelnienia[f2];
                    w2 == warstwa && wiel2.iter().take(50).any(|q| w_wielokacie(*q, wiel))
                }
            }
        }
    }
}

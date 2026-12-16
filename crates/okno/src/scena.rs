//! Scena 3D z plytki: laminat, miedz kazdej warstwy (pady, sciezki, przelotki, wylewki), otwory, czesci
//! (modele z KiCada albo bryly z obrysu korpusu) i linie brakujacych polaczen.
//! Uklad okna: mm, x w prawo, y w GORE (= -y KiCada), z w gore od srodka grubosci plytki.
use crate::glb::Model;
use kicad::geometria::{luk_punkty, obroc, trojkaty, P};
use kicad::{Czesc, Pad, Plytka};
use std::collections::{BTreeMap, HashMap};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Wierz { pub p: [f32; 3], pub n: [f32; 3], pub k: [u8; 4] }

#[derive(Clone, Debug, Default)]
pub struct Grupa { pub wierz: Vec<Wierz>, pub linie: bool }

/// Polozenie czesci w oknie: przesuniecie, obrot wokol z (stopnie), odbicie na spod.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Polozenie { pub poz: P, pub kat: f64, pub spod: bool }

impl Polozenie {
    pub fn z_czesci(c: &Czesc) -> Polozenie { Polozenie { poz: c.poz, kat: c.kat, spod: c.spod } }
    /// punkt z ukladu czesci (okno, przed obrotem) do okna
    pub fn do_okna(&self, v: [f64; 3]) -> [f64; 3] {
        let v = if self.spod { [v[0], -v[1], -v[2]] } else { v };
        let (s, c) = self.kat.to_radians().sin_cos();
        [self.poz[0] + v[0] * c - v[1] * s, -self.poz[1] + v[0] * s + v[1] * c, v[2]]
    }
    pub fn kierunek_do_okna(&self, v: [f64; 3]) -> [f64; 3] {
        let v = if self.spod { [v[0], -v[1], -v[2]] } else { v };
        let (s, c) = self.kat.to_radians().sin_cos();
        [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
    }
    pub fn z_okna(&self, w: [f64; 3]) -> [f64; 3] {
        let d = [w[0] - self.poz[0], w[1] + self.poz[1], w[2]];
        let (s, c) = (-self.kat).to_radians().sin_cos();
        let v = [d[0] * c - d[1] * s, d[0] * s + d[1] * c, d[2]];
        if self.spod { [v[0], -v[1], -v[2]] } else { v }
    }
    pub fn kierunek_z_okna(&self, w: [f64; 3]) -> [f64; 3] {
        let (s, c) = (-self.kat).to_radians().sin_cos();
        let v = [w[0] * c - w[1] * s, w[0] * s + w[1] * c, w[2]];
        if self.spod { [v[0], -v[1], -v[2]] } else { v }
    }
}

/// Model czesci w jej wlasnym ukladzie (przed polozeniem) + obwiednia.
#[derive(Clone, Debug, Default)]
pub struct ModelLokalny { pub wierz: Vec<Wierz>, pub min: [f64; 3], pub max: [f64; 3] }

/// Przelicza model z GLB (lezacy tak, jak w chwili eksportu) do ukladu czesci.
pub fn do_lokalnego(m: &Model, przy_eksporcie: Polozenie) -> ModelLokalny {
    let mut o = ModelLokalny { wierz: Vec::with_capacity(m.wierz.len()), min: [f64::MAX; 3], max: [f64::MIN; 3] };
    for (p, n, k) in &m.wierz {
        let l = przy_eksporcie.z_okna([p[0] as f64, p[1] as f64, p[2] as f64]);
        let ln = przy_eksporcie.kierunek_z_okna([n[0] as f64, n[1] as f64, n[2] as f64]);
        for i in 0..3 { o.min[i] = o.min[i].min(l[i]); o.max[i] = o.max[i].max(l[i]); }
        o.wierz.push(Wierz { p: [l[0] as f32, l[1] as f32, l[2] as f32], n: [ln[0] as f32, ln[1] as f32, ln[2] as f32], k: *k });
    }
    o
}

pub fn kolor_warstwy(nazwa: &str) -> [u8; 4] {
    match nazwa {
        "F.Cu" => [200, 60, 55, 255],
        "B.Cu" => [70, 120, 210, 255],
        "In1.Cu" => [200, 170, 40, 255],
        "In2.Cu" => [60, 170, 90, 255],
        _ => [170, 90, 190, 255],
    }
}
const ZLOTO: [u8; 4] = [215, 175, 80, 255];
/// #16: pady masy i zasilania - te same barwy co etykiety w schemacie (masa szara, zasilanie czerwone)
pub const MASA: [u8; 4] = [150, 158, 172, 255];
pub const ZASILANIE: [u8; 4] = [235, 90, 65, 255];
/// #17: linie wrazliwe (zegary, RF, szybkie) - fiolet, nie myli sie z kolorami warstw
pub const WRAZLIWA: [u8; 4] = [200, 100, 255, 255];

/// Kolor padu wg rodzaju sieci (zloto = zwykly sygnal).
pub fn kolor_rodzaju(r: Option<&kicad::sieci::RodzajSieci>) -> [u8; 4] {
    match r {
        Some(kicad::sieci::RodzajSieci::Masa) => MASA,
        Some(kicad::sieci::RodzajSieci::Zasilanie) => ZASILANIE,
        Some(kicad::sieci::RodzajSieci::Wrazliwa) => WRAZLIWA,
        _ => ZLOTO,
    }
}
const OTWOR: [u8; 4] = [25, 25, 25, 255];
const LAMINAT: [u8; 4] = [40, 110, 60, 255];

/// Wysokosc z warstwy miedzi.
pub fn z_warstwy(p: &Plytka, w: &str) -> f64 {
    let t = p.grubosc;
    let n = p.miedz.len().max(2);
    let i = p.miedz.iter().position(|x| x == w).unwrap_or(0);
    if i == 0 { t / 2.0 + 0.02 } else if i == n - 1 { -t / 2.0 - 0.02 } else { t / 2.0 - t * i as f64 / (n - 1) as f64 }
}

fn w(p: P, z: f64) -> [f32; 3] { [p[0] as f32, -p[1] as f32, z as f32] }

/// Wielokat wypukly (wachlarz) albo dowolny (uszy) na wysokosci z.
fn plaski(o: &mut Vec<Wierz>, pkt: &[P], z: f64, k: [u8; 4], wypukly: bool) {
    let n = [0.0, 0.0, if z >= 0.0 { 1.0 } else { -1.0 }];
    if pkt.len() < 3 { return; }
    if wypukly {
        for i in 1..pkt.len() - 1 {
            for q in [pkt[0], pkt[i], pkt[i + 1]] { o.push(Wierz { p: w(q, z), n, k }); }
        }
    } else {
        for t in trojkaty(pkt) {
            for i in t { o.push(Wierz { p: w(pkt[i], z), n, k }); }
        }
    }
}

fn okrag(c: P, r: f64, n: usize) -> Vec<P> {
    (0..n).map(|i| { let a = i as f64 * std::f64::consts::TAU / n as f64; [c[0] + r * a.cos(), c[1] + r * a.sin()] }).collect()
}

/// Odcinek o zaokraglonych koncach (wypukly).
pub fn odcinek(a: P, b: P, szer: f64) -> Vec<P> {
    let r = szer / 2.0;
    let kat = (b[1] - a[1]).atan2(b[0] - a[0]);
    let mut o = vec![];
    let n = 8;
    for i in 0..=n {
        let t = kat + std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / n as f64;
        o.push([a[0] + r * t.cos(), a[1] + r * t.sin()]);
    }
    for i in 0..=n {
        let t = kat - std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / n as f64;
        o.push([b[0] + r * t.cos(), b[1] + r * t.sin()]);
    }
    o
}

/// Obrys padu na plytce (wypukly).
pub fn obrys_padu(p: &Pad) -> Vec<P> {
    let (hx, hy) = (p.rozmiar[0] / 2.0, p.rozmiar[1] / 2.0);
    let lok: Vec<P> = match p.ksztalt.as_str() {
        "circle" => okrag([0.0, 0.0], hx, 20),
        "oval" => {
            if hx >= hy { odcinek([-(hx - hy), 0.0], [hx - hy, 0.0], 2.0 * hy) } else { odcinek([0.0, -(hy - hx)], [0.0, hy - hx], 2.0 * hx) }
        }
        "roundrect" if p.zaokr > 0.0 => {
            let r = hx.min(hy) * 2.0 * p.zaokr.min(0.5);
            let mut o = vec![];
            for (cx, cy, a0) in [(hx - r, hy - r, 0.0), (-(hx - r), hy - r, 90.0), (-(hx - r), -(hy - r), 180.0), (hx - r, -(hy - r), 270.0)] {
                for i in 0..=4 { let a = (a0 + i as f64 * 22.5f64).to_radians(); o.push([cx + r * a.cos(), cy + r * a.sin()]); }
            }
            o
        }
        _ => vec![[-hx, -hy], [hx, -hy], [hx, hy], [-hx, hy]],
    };
    lok.into_iter().map(|q| { let r = obroc(q, p.kat); [p.poz[0] + r[0], p.poz[1] + r[1]] }).collect()
}

/// Walec (otwor metalizowany) od z0 do z1.
fn walec(o: &mut Vec<Wierz>, c: P, r: f64, z0: f64, z1: f64, k: [u8; 4]) {
    let n = 16;
    let pk = okrag(c, r, n);
    for i in 0..n {
        let (a, b) = (pk[i], pk[(i + 1) % n]);
        let na = [(a[0] - c[0]) / r, -(a[1] - c[1]) / r, 0.0];
        let nb = [(b[0] - c[0]) / r, -(b[1] - c[1]) / r, 0.0];
        let na = [na[0] as f32, na[1] as f32, 0.0];
        let nb = [nb[0] as f32, nb[1] as f32, 0.0];
        for (q, z, n) in [(a, z0, na), (b, z0, nb), (b, z1, nb), (a, z0, na), (b, z1, nb), (a, z1, na)] { o.push(Wierz { p: w(q, z), n, k }); }
    }
}

pub struct Ustawienia<'a> {
    pub wylewki: bool,
    pub bryly: bool,
    pub modele: &'a HashMap<String, ModelLokalny>,
    /// pady masy i zasilania w kolorach (#16)
    pub zasilanie: bool,
}

/// Gotowa scena (dane na GPU) + zakresy czesci do ukrywania i wskazywania.
#[derive(Default)]
pub struct Scena {
    pub laminat: Grupa,
    /// (warstwa, geometria miedzi)
    pub miedz: Vec<(String, Grupa)>,
    pub otwory: Grupa,
    pub czesci: Grupa,
    /// oznaczenie -> (pierwszy wierzcholek, liczba, obwiednia w ukladzie czesci min, max)
    pub zakresy: Vec<(String, i32, i32, [f64; 3], [f64; 3])>,
    pub obw: ([f64; 3], [f64; 3]),
    /// kawalki miedzi kazdej warstwy (kolejnosc jak `miedz`) i otworow - do wygaszania niepolaczonych (#22)
    pub kawalki_miedzi: Vec<Vec<Kawalek>>,
    pub kawalki_otworow: Vec<Kawalek>,
}

/// Ciagly zakres wierzcholkow jednej sieci (i czesci - dla padow; pusta dla sciezek, przelotek, wylewek).
#[derive(Clone, Debug, Default)]
pub struct Kawalek { pub siec: String, pub czesc: String, pub od: i32, pub ile: i32 }

/// Klucz (siec, czesc) -> wierzcholki; po zbudowaniu skladane w jedna grupe z kawalkami (#22).
type PoSieci = BTreeMap<(String, String), Vec<Wierz>>;

fn sklej(m: PoSieci) -> (Vec<Wierz>, Vec<Kawalek>) {
    let (mut w, mut k) = (vec![], vec![]);
    for ((siec, czesc), v) in m {
        k.push(Kawalek { siec, czesc, od: w.len() as i32, ile: v.len() as i32 });
        w.extend(v);
    }
    (w, k)
}

pub fn zbuduj(p: &Plytka, u: &Ustawienia) -> Scena {
    let mut s = Scena::default();
    let rodzaje = if u.zasilanie { kicad::sieci::rodzaje(p) } else { Default::default() };
    let t = p.grubosc;
    // laminat: obrys zewnetrzny, gora + dol + boki
    if let Some(o) = p.obrys.first() {
        plaski(&mut s.laminat.wierz, o, t / 2.0, LAMINAT, false);
        plaski(&mut s.laminat.wierz, o, -t / 2.0, LAMINAT, false);
        let n = o.len();
        for i in 0..n {
            let (a, b) = (o[i], o[(i + 1) % n]);
            let d = [b[0] - a[0], -(b[1] - a[1])];
            let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-12);
            let nn = [(d[1] / l) as f32, (-d[0] / l) as f32, 0.0];
            for (q, z) in [(a, -t / 2.0), (b, -t / 2.0), (b, t / 2.0), (a, -t / 2.0), (b, t / 2.0), (a, t / 2.0)] {
                s.laminat.wierz.push(Wierz { p: w(q, z), n: nn, k: LAMINAT });
            }
        }
    }
    // (#22) miedz i otwory pogrupowane po sieci i czesci, zeby dalo sie wygasic niepolaczone;
    // kolejnosc rysowania w warstwie nie ma znaczenia - wylewki, sciezki, pady i przelotki maja rozne z
    let mut warstwy: HashMap<String, PoSieci> = HashMap::new();
    let mut otwory: PoSieci = BTreeMap::new();
    let klucz = |s: &str, c: &str| (s.to_string(), c.to_string());
    // wylewki pod spodem (najpierw - sciezki i pady na nich)
    if u.wylewki {
        for z in &p.strefy {
            if z.zakaz { continue; }
            for (wl, wiel) in &z.wypelnienia {
                let mut k = kolor_warstwy(wl);
                for c in 0..3 { k[c] = (k[c] as f32 * 0.55) as u8; }
                let zz = z_warstwy(p, wl);
                plaski(warstwy.entry(wl.clone()).or_default().entry(klucz(&z.siec, "")).or_default(), wiel, zz - zz.signum() * 0.004, k, false);
            }
        }
    }
    for sc in &p.sciezki {
        let k = kolor_warstwy(&sc.warstwa);
        let zz = z_warstwy(p, &sc.warstwa);
        let o = warstwy.entry(sc.warstwa.clone()).or_default().entry(klucz(&sc.siec, "")).or_default();
        match sc.srodek {
            Some(m) => {
                let pk = luk_punkty(sc.a, m, sc.b, 10.0);
                for w2 in pk.windows(2) { plaski(o, &odcinek(w2[0], w2[1], sc.szer), zz, k, true); }
            }
            None => plaski(o, &odcinek(sc.a, sc.b, sc.szer), zz, k, true),
        }
    }
    for c in &p.czesci {
        for pad in &c.pady {
            let obr = obrys_padu(pad);
            let kp = kolor_rodzaju(rodzaje.get(&pad.siec));
            for wl in &pad.warstwy {
                let zz = z_warstwy(p, wl) + if z_warstwy(p, wl) > 0.0 { 0.003 } else { -0.003 };
                plaski(warstwy.entry(wl.clone()).or_default().entry(klucz(&pad.siec, &c.oznaczenie)).or_default(), &obr, zz, kp, true);
            }
            if let Some(d) = pad.otwor {
                let o = otwory.entry(klucz(&pad.siec, &c.oznaczenie)).or_default();
                walec(o, pad.poz, d / 2.0, -t / 2.0, t / 2.0, if pad.typ == "np_thru_hole" { OTWOR } else { kp });
                for zz in [t / 2.0 + 0.03, -t / 2.0 - 0.03] { plaski(o, &okrag(pad.poz, d / 2.0, 16), zz, OTWOR, true); }
            }
        }
    }
    for v in &p.przelotki {
        let zakres = kicad::polaczenia::warstwy_przelotki(p, &v.warstwy[0], &v.warstwy[1]);
        for wl in &zakres {
            let zz = z_warstwy(p, wl) + if z_warstwy(p, wl) > 0.0 { 0.004 } else { -0.004 };
            plaski(warstwy.entry(wl.clone()).or_default().entry(klucz(&v.siec, "")).or_default(), &okrag(v.poz, v.srednica / 2.0, 16), zz, ZLOTO, true);
        }
        let o = otwory.entry(klucz(&v.siec, "")).or_default();
        walec(o, v.poz, v.otwor / 2.0, -t / 2.0, t / 2.0, ZLOTO);
        for zz in [t / 2.0 + 0.03, -t / 2.0 - 0.03] { plaski(o, &okrag(v.poz, v.otwor / 2.0, 12), zz, OTWOR, true); }
    }
    for nazwa in &p.miedz {
        let (g, k) = sklej(warstwy.remove(nazwa).unwrap_or_default());
        s.miedz.push((nazwa.clone(), Grupa { wierz: g, linie: false }));
        s.kawalki_miedzi.push(k);
    }
    let (g, k) = sklej(otwory);
    s.otwory.wierz = g;
    s.kawalki_otworow = k;
    // czesci
    for c in &p.czesci {
        let od = s.czesci.wierz.len() as i32;
        let pol = Polozenie::z_czesci(c);
        let (mn, mx) = match u.modele.get(&c.oznaczenie).filter(|m| !u.bryly && !m.wierz.is_empty()) {
            Some(m) => {
                for v in &m.wierz {
                    let q = pol.do_okna([v.p[0] as f64, v.p[1] as f64, v.p[2] as f64]);
                    let n = pol.kierunek_do_okna([v.n[0] as f64, v.n[1] as f64, v.n[2] as f64]);
                    s.czesci.wierz.push(Wierz { p: [q[0] as f32, q[1] as f32, q[2] as f32], n: [n[0] as f32, n[1] as f32, n[2] as f32], k: v.k });
                }
                (m.min, m.max)
            }
            None => bryla(&mut s.czesci.wierz, c, t),
        };
        if let Some(q) = kropka_nozki_1(c) {
            // na wierzchu obudowy (dla spodu: zewnetrzna strona, w oknie z ujemne), w zakresie czesci - znika i jedzie z nia
            let z = if c.spod { -mx[2] - 0.02 } else { mx[2] + 0.02 };
            plaski(&mut s.czesci.wierz, &okrag(q.0, q.1, 16), z, [245, 245, 245, 255], true);
        }
        s.zakresy.push((c.oznaczenie.clone(), od, s.czesci.wierz.len() as i32 - od, mn, mx));
    }
    let b = p.obwiednia();
    s.obw = ([b[0], -b[3], -t / 2.0 - 1.0], [b[2], -b[1], t / 2.0 + 1.0]);
    s
}

/// Kropka przy nozce 1 na obudowie wiekszych ukladow, zeby bylo widac, jak sa obrocone (#11, 2026-12-14):
/// w rogu korpusu najblizszym nozce 1. Uklady = oznaczenie "U..." albo co najmniej 6 nozek. Zwraca (srodek KiCada, promien).
pub fn kropka_nozki_1(c: &Czesc) -> Option<(P, f64)> {
    let mut numery: Vec<&str> = c.pady.iter().map(|p| p.numer.as_str()).filter(|n| !n.is_empty()).collect();
    numery.sort();
    numery.dedup();
    if !(c.oznaczenie.starts_with('U') || numery.len() >= 6) { return None; }
    let pad = c.pady.iter().find(|p| p.numer == "1").or_else(|| c.pady.iter().find(|p| p.numer == "A1"))?;
    // pad w ukladzie czesci z pliku (ten sam co korpus)
    let l = obroc([pad.poz[0] - c.poz[0], pad.poz[1] - c.poz[1]], -c.kat);
    let [x0, y0, x1, y1] = c.korpus;
    let (w, h) = (x1 - x0, y1 - y0);
    if w <= 0.0 || h <= 0.0 { return None; }
    let r = (w.min(h) * 0.07).clamp(0.12, 0.45);
    let (sx, sy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let wx = if l[0] < sx { x0 + 2.2 * r } else { x1 - 2.2 * r };
    let wy = if l[1] < sy { y0 + 2.2 * r } else { y1 - 2.2 * r };
    // nozka 1 na srodku boku (np. symetryczne obudowy) - kropka tylko przy tym boku, nie w rogu
    let wx = if (l[0] - sx).abs() < w * 0.1 { sx } else { wx };
    let wy = if (l[1] - sy).abs() < h * 0.1 { sy } else { wy };
    let q = obroc([wx, wy], c.kat);
    Some(([c.poz[0] + q[0], c.poz[1] + q[1]], r))
}

/// Wysokosc korpusu, gdy nie ma modelu 3D - z nazwy obudowy.
pub fn wysokosc(c: &Czesc) -> f64 {
    let n = c.obudowa.to_lowercase();
    for (k, h) in [("0201", 0.3), ("0402", 0.4), ("0603", 0.5), ("0805", 0.6), ("1206", 0.7), ("sot", 1.1), ("sod", 1.0), ("qfn", 0.9), ("dfn", 0.8), ("lga", 1.0), ("bga", 1.2), ("wlcsp", 0.6), ("conn", 2.5), ("usb", 3.2), ("crystal", 0.8), ("_l_", 1.2), ("inductor", 1.2)] {
        if n.contains(k) { return h; }
    }
    1.0
}

/// Prosta bryla z obrysu korpusu (uklad czesci z pliku: dla spodu juz odbity, wiec bez odbicia).
fn bryla(o: &mut Vec<Wierz>, c: &Czesc, t: f64) -> ([f64; 3], [f64; 3]) {
    let h = wysokosc(c);
    let [x0, y0, x1, y1] = c.korpus;
    let k = if c.oznaczenie.starts_with('U') { [45, 45, 50, 255] } else if c.oznaczenie.starts_with('C') { [175, 150, 110, 255] } else if c.oznaczenie.starts_with('R') { [40, 40, 40, 255] } else { [120, 120, 130, 255] };
    // w ukladzie okna (y w gore): lokalne y KiCada odwrocone
    let (z0, z1) = if c.spod { (-t / 2.0 - h, -t / 2.0) } else { (t / 2.0, t / 2.0 + h) };
    let pol = Polozenie { poz: c.poz, kat: c.kat, spod: false };
    let rog = |x: f64, y: f64, z: f64| { let q = pol.do_okna([x, -y, z]); [q[0] as f32, q[1] as f32, q[2] as f32] };
    let sciany: [([f64; 3], [[f64; 3]; 4]); 6] = [
        ([0., 0., 1.], [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]]),
        ([0., 0., -1.], [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]]),
        ([1., 0., 0.], [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]]),
        ([-1., 0., 0.], [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]]),
        ([0., 1., 0.], [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]]),
        ([0., -1., 0.], [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]]),
    ];
    for (n, r) in sciany {
        let nn = pol.kierunek_do_okna([n[0], -n[1], n[2]]);
        let nn = [nn[0] as f32, nn[1] as f32, nn[2] as f32];
        for i in [0, 1, 2, 0, 2, 3] { o.push(Wierz { p: rog(r[i][0], r[i][1], r[i][2]), n: nn, k }); }
    }
    // obwiednia w ukladzie czesci okna (z odbiciem dla spodu, jak modele)
    let (ya, yb) = (-y1, -y0);
    if c.spod { ([x0, -yb, -z1], [x1, -ya, -z0]) } else { ([x0, ya, z0], [x1, yb, z1]) }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn polozenie_tam_i_z_powrotem() {
        for spod in [false, true] {
            let p = Polozenie { poz: [12.0, 7.0], kat: 37.0, spod };
            let v = [1.0, 2.0, 3.0];
            let w = p.do_okna(v);
            let z = p.z_okna(w);
            for i in 0..3 { assert!((z[i] - v[i]).abs() < 1e-9); }
        }
    }
}

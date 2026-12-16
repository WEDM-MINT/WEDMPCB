//! Kamera orbitalna (os Z do gory), rzut perspektywiczny lub rownolegly.
pub use crate::wektor::V3;
use crate::wektor::{cross, dot, nrm, sub};

const T: f64 = 0.36397023426620234; // tan(20 stopni): pionowe pole widzenia 40 stopni


#[derive(Clone, Debug)]
pub struct Kamera {
    // pitch: kat nad plytka, dowolny (-180..180); |pitch| > 90 = widok przez biegun, "do gory nogami" (#38)
    pub cel: V3,
    pub odl: f64,
    /// radiany; 0 = oko po stronie +X, -90 stopni = po stronie -Y (widok z przodu)
    pub yaw: f64,
    pub pitch: f64,
    pub persp: bool,
    /// promien calej sceny - do plaszczyzn odciecia
    pub promien_sceny: f64,
}

impl Kamera {
    pub fn nowa() -> Self {
        let mut k = Kamera { cel: [0.0; 3], odl: 100.0, yaw: 0.0, pitch: 0.0, persp: true, promien_sceny: 100.0 };
        k.widok_izo();
        k
    }
    pub fn widok_izo(&mut self) { self.yaw = (-50f64).to_radians(); self.pitch = 30f64.to_radians(); }
    pub fn widok(&mut self, nazwa: &str) {
        let (y, p) = match nazwa {
            "gora" => (-90.0, 90.0),
            "dol" => (90.0, -90.0), // jak "odwroc widok" w KiCadzie: gora zostaje u gory, lewo-prawo w lustrze
            "przod" => (-90.0, 0.0),
            "tyl" => (90.0, 0.0),
            "lewy" => (180.0, 0.0),
            "prawy" => (0.0, 0.0),
            _ => { self.widok_izo(); return; }
        };
        self.yaw = f64::to_radians(y);
        self.pitch = f64::to_radians(p);
    }
    /// (prawo, gora, przod) - przod to kierunek patrzenia.
    /// (#38, 2026-12-14) Baza liczona wprost z katow, bez osi Z jako "gory": obrot przez biegun idzie dalej
    /// (plytka przewraca sie na spod), a nie zatrzymuje sie na 90 stopniach. Prosba uzytkownika:
    /// "swobodne obracanie plytki, abym mogl pracowac na spodniej warstwie tak jak na gornej".
    pub fn baza(&self) -> (V3, V3, V3) {
        let (p, y) = (self.pitch, self.yaw);
        let d = [p.cos() * y.cos(), p.cos() * y.sin(), p.sin()]; // od celu do oka
        let przod = [-d[0], -d[1], -d[2]];
        let prawo = [-y.sin(), y.cos(), 0.0];
        let gora = [-p.sin() * y.cos(), -p.sin() * y.sin(), p.cos()];
        let _ = (cross, nrm);
        (prawo, gora, przod)
    }
    pub fn oko(&self) -> V3 {
        let (_, _, f) = self.baza();
        [self.cel[0] - f[0] * self.odl, self.cel[1] - f[1] * self.odl, self.cel[2] - f[2] * self.odl]
    }
    fn zakres(&self) -> (f64, f64) {
        let blisko = (self.odl * 0.01).max(1e-9);
        let daleko = self.odl * 10.0 + (2.0 * self.promien_sceny).min(self.odl * 1000.0);
        (blisko, daleko)
    }

    /// Macierz rzutu * obrotu widoku (kolumnowa, dla GL; bez przesuniecia - oko w poczatku) i macierz obrotu 3x3 dla normalnych.
    pub fn macierze(&self, aspekt: f64) -> ([f32; 16], [f32; 9]) {
        let (r, u, f) = self.baza();
        // widok: wiersze = prawo, gora, -przod
        let w = [[r[0], r[1], r[2]], [u[0], u[1], u[2]], [-f[0], -f[1], -f[2]]];
        let (n, fa) = self.zakres();
        let mut p = [[0.0f64; 4]; 4];
        if self.persp {
            let (sy, sx) = (1.0 / T, 1.0 / (T * aspekt));
            p[0][0] = sx; p[1][1] = sy;
            p[2][2] = -(fa + n) / (fa - n); p[2][3] = -2.0 * fa * n / (fa - n);
            p[3][2] = -1.0;
        } else {
            let (hh, hw) = (self.odl * T, self.odl * T * aspekt);
            let dal = fa;
            p[0][0] = 1.0 / hw; p[1][1] = 1.0 / hh;
            p[2][2] = -1.0 / dal; p[3][3] = 1.0;
        }
        // vp = p * [w 0; 0 1]
        let mut vp = [[0.0f64; 4]; 4];
        for i in 0..4 { for j in 0..3 { for k in 0..3 { vp[i][j] += p[i][k] * w[k][j]; } } vp[i][3] = p[i][3]; }
        let mut gl = [0f32; 16];
        for c in 0..4 { for rr in 0..4 { gl[c * 4 + rr] = vp[rr][c] as f32; } }
        let mut rot = [0f32; 9];
        for c in 0..3 { for rr in 0..3 { rot[c * 3 + rr] = w[rr][c] as f32; } }
        (gl, rot)
    }

    /// Promien przez punkt ekranu (ndc: x w prawo, y w gore, -1..1): (poczatek, kierunek).
    pub fn promien(&self, ndc: (f64, f64), aspekt: f64) -> (V3, V3) {
        let (r, u, f) = self.baza();
        let o = self.oko();
        if self.persp {
            let d = [
                f[0] + ndc.0 * T * aspekt * r[0] + ndc.1 * T * u[0],
                f[1] + ndc.0 * T * aspekt * r[1] + ndc.1 * T * u[1],
                f[2] + ndc.0 * T * aspekt * r[2] + ndc.1 * T * u[2],
            ];
            (o, nrm(d))
        } else {
            let (hw, hh) = (self.odl * T * aspekt, self.odl * T);
            ([o[0] + ndc.0 * hw * r[0] + ndc.1 * hh * u[0], o[1] + ndc.0 * hw * r[1] + ndc.1 * hh * u[1], o[2] + ndc.0 * hw * r[2] + ndc.1 * hh * u[2]], f)
        }
    }

    /// Rzutuje punkt swiata na ndc (x,y) i glebokosc wzdluz kierunku patrzenia; None gdy za kamera.
    pub fn rzutuj(&self, p: V3, aspekt: f64) -> Option<(f64, f64, f64)> {
        let (r, u, f) = self.baza();
        let d = sub(p, self.oko());
        let (x, y, z) = (dot(d, r), dot(d, u), dot(d, f));
        if self.persp {
            if z <= self.odl * 0.005 { return None; }
            Some((x / (z * T * aspekt), y / (z * T), z))
        } else {
            Some((x / (self.odl * T * aspekt), y / (self.odl * T), z))
        }
    }

    /// Piksele ekranu na jednostke swiata w punkcie o glebokosci z.
    pub fn px_na_jedn(&self, z: f64, wys_px: f64) -> f64 {
        let h = if self.persp { z.max(1e-12) * T * 2.0 } else { self.odl * T * 2.0 };
        wys_px / h
    }

    /// Wysokosc widoku w jednostkach swiata (rzut rownolegly).
    pub fn wys_widoku(&self) -> f64 { 2.0 * self.odl * T }

    /// Do gory nogami (za biegunem) poziomy ruch myszy obraca w druga strone, zeby plytka szla za kursorem.
    /// (#62, 2026-12-16) Znak bierze sie raz, na poczatku ciagniecia: liczony co klatke odwracal kierunek
    /// w polowie ruchu, gdy widok mijal biegun ("przy przejsciach widoku przez plaszczyzny dzieja sie dziwne skoki").
    pub fn znak_obrotu(&self) -> f64 { if self.pitch.cos() < 0.0 { -1.0 } else { 1.0 } }

    pub fn obroc(&mut self, dx_px: f64, dy_px: f64, znak: f64) {
        self.yaw -= dx_px * 0.008 * znak;
        let pi = std::f64::consts::PI;
        self.pitch = (self.pitch + dy_px * 0.008 + pi).rem_euclid(2.0 * pi) - pi;
    }

    /// (#29, 2026-12-14) Obrot wokol punktu `p`: punkt zostaje w tym samym miejscu ekranu, oko krazy wokol niego.
    /// Prosba uzytkownika: obracac wokol wybranego elementu, a bez wyboru wokol punktu na srodku ekranu.
    pub fn obroc_wokol(&mut self, dx_px: f64, dy_px: f64, znak: f64, p: V3) {
        let (r, u, f) = self.baza();
        let oko = self.oko();
        let w = sub(p, oko);
        let pc = [dot(w, r), dot(w, u), dot(w, f)];
        self.obroc(dx_px, dy_px, znak);
        let (r2, u2, f2) = self.baza();
        let oko2 = [0, 1, 2].map(|i| p[i] - (pc[0] * r2[i] + pc[1] * u2[i] + pc[2] * f2[i]));
        self.cel = [0, 1, 2].map(|i| oko2[i] + f2[i] * self.odl);
    }

    /// Punkt plaszczyzny z = `z` na promieniu, tylko gdy lezy w obrysie `obw` powiekszonym o `zapas` jego boku.
    /// (#62) Patrzac prawie wzdluz plytki promien trafia w jej plaszczyzne bardzo daleko albo za kamera.
    fn trafienie(&self, ndc: (f64, f64), aspekt: f64, z: f64, obw: (V3, V3), zapas: f64) -> Option<V3> {
        let (o, d) = self.promien(ndc, aspekt);
        if d[2].abs() < 1e-9 { return None; }
        let t = (z - o[2]) / d[2];
        if t <= 0.0 { return None; }
        let h = [o[0] + d[0] * t, o[1] + d[1] * t, z];
        let m = zapas * (obw.1[0] - obw.0[0]).max(obw.1[1] - obw.0[1]);
        (0..2).all(|i| h[i] >= obw.0[i] - m && h[i] <= obw.1[i] + m).then_some(h)
    }

    /// (#29, #62) Os obrotu bez zaznaczenia: plytka na srodku ekranu, a gdy srodek ekranu w nia nie trafia -
    /// jej punkt najblizszy celu kamery. Zawsze na plytce, wiec widok nie odlatuje. Wolac raz, na poczatku ciagniecia.
    pub fn os_na_plytce(&self, aspekt: f64, z: f64, obw: (V3, V3)) -> V3 {
        self.trafienie((0.0, 0.0), aspekt, z, obw, 0.0)
            .unwrap_or_else(|| [0, 1, 2].map(|i| self.cel[i].max(obw.0[i]).min(obw.1[i])))
    }

    pub fn przesun(&mut self, dx_px: f64, dy_px: f64, wys_px: f64) {
        let (r, u, _) = self.baza();
        let w = 2.0 * self.odl * T / wys_px.max(1.0);
        for i in 0..3 { self.cel[i] += (-dx_px * r[i] + dy_px * u[i]) * w; }
    }

    /// (#28, 2026-12-14) Przenosi cel na plaszczyzne z = `z` pod kursorem, bez zmiany obrazu (oko i kierunek te same).
    /// Potem przesuwanie idzie 1:1 z kursorem, a przyblizanie dochodzi do samej powierzchni plytki.
    /// Prosba uzytkownika: przy duzym przyblizeniu przesuwanie bylo wolniejsze od myszy. Tylko perspektywa.
    /// (#62) Punkt daleko poza plytka (widok wzdluz krawedzi) pomijamy: cel uciekal i jeden ruch kolka przerzucal widok.
    pub fn cel_na_plaszczyzne(&mut self, ndc: (f64, f64), aspekt: f64, z: f64, obw: (V3, V3)) {
        if !self.persp { return; }
        let h = match self.trafienie(ndc, aspekt, z, obw, 1.0) { Some(h) => h, None => return };
        let (_, _, f) = self.baza();
        let oko = self.oko();
        let gl = dot(sub(h, oko), f);
        if gl <= 1e-6 { return; }
        self.cel = [oko[0] + f[0] * gl, oko[1] + f[1] * gl, oko[2] + f[2] * gl];
        self.odl = gl;
    }

    /// Zoom do kursora: punkt pod kursorem na plaszczyznie przechodzacej przez cel zostaje w miejscu.
    pub fn zoom(&mut self, ndc: (f64, f64), aspekt: f64, wsp: f64) {
        let (r, u, f) = self.baza();
        let (hw, hh) = (self.odl * T * aspekt, self.odl * T);
        let (px, py) = (ndc.0 * hw, ndc.1 * hh); // przesuniecie na plaszczyznie celu (dla perspektywy dokladnie, bo plaszczyzna celu)
        let _ = f;
        // (#28) najblizej 0,3 mm od celu - po przeniesieniu celu na powierzchnie to bardzo duze przyblizenie
        let nowa = (self.odl * wsp).clamp(if self.persp { 0.3 } else { 0.05 }, 1e14);
        let k = 1.0 - nowa / self.odl;
        for i in 0..3 { self.cel[i] += (px * r[i] + py * u[i]) * k; }
        self.odl = nowa;
    }

    /// Dopasowuje widok do prostopadloscianu.
    pub fn dopasuj(&mut self, mn: V3, mx: V3, aspekt: f64) {
        let c = [(mn[0] + mx[0]) / 2.0, (mn[1] + mx[1]) / 2.0, (mn[2] + mx[2]) / 2.0];
        let (r, u, f) = self.baza();
        let (mut hx, mut hy, mut hz) = (0.0f64, 0.0f64, 0.0f64);
        for i in 0..8 {
            let p = [if i & 1 == 0 { mn[0] } else { mx[0] }, if i & 2 == 0 { mn[1] } else { mx[1] }, if i & 4 == 0 { mn[2] } else { mx[2] }];
            let d = sub(p, c);
            hx = hx.max(dot(d, r).abs());
            hy = hy.max(dot(d, u).abs());
            hz = hz.max(dot(d, f).abs());
        }
        let rozmiar = hx.max(hy).max(hz).max(1e-6);
        let (hx, hy) = (hx.max(rozmiar * 1e-3), hy.max(rozmiar * 1e-3));
        let mut odl = (hy / T).max(hx / (T * aspekt)) * 1.2;
        if self.persp { odl += hz; } // najblizsza sciana obwiedni tez musi sie zmiescic
        self.cel = c;
        self.odl = odl.max(1e-9);
        self.promien_sceny = (hx * hx + hy * hy + hz * hz).sqrt();
    }
}

/// (#62) Kat rownowazny `kat` (co pelny obrot), najblizszy `od` - animacja idzie krotsza droga.
pub fn najblizszy_kat(od: f64, kat: f64) -> f64 {
    let o = 2.0 * std::f64::consts::PI;
    kat + ((od - kat) / o).round() * o
}

#[cfg(test)]
mod testy {
    use super::*;

    const OBW: (V3, V3) = ([-20.0, -30.0, -1.5], [20.0, 30.0, 2.5]);

    /// Najwiekszy ruch na ekranie (ndc) dowolnego naroznika plytki na 1 px myszy, przy ciagnieciu w pionie o 400 px.
    /// Druga liczba: najwieksza zmiana tego ruchu miedzy kolejnymi pikselami (plynny ruch zmienia sie po trochu, skok nagle).
    /// `stary` = os liczona co klatke bez ograniczen (do #62), dla porownania.
    fn najwiekszy_skok(pitch0: f64, dy: f64, cel: V3, stary: bool) -> (f64, f64) {
        let mut k = Kamera::nowa();
        k.pitch = pitch0.to_radians(); k.odl = 120.0; k.cel = cel;
        let pow = |k: &Kamera| if k.oko()[2] >= 0.0 { 0.8 } else { -0.8 };
        let os = k.os_na_plytce(1.6, pow(&k), OBW);
        let znak = k.znak_obrotu();
        let rogi = |k: &Kamera| -> Vec<Option<(f64, f64, f64)>> {
            [[-20.0, -30.0, 0.0], [20.0, -30.0, 0.0], [-20.0, 30.0, 0.0], [20.0, 30.0, 0.0]].iter().map(|p| k.rzutuj(*p, 1.6)).collect()
        };
        let (mut naj, mut szarp, mut a) = (0.0f64, 0.0f64, rogi(&k));
        let mut pop: Option<Vec<(f64, f64)>> = None;
        for _ in 0..400 {
            if stary {
                let (o, d) = k.promien((0.0, 0.0), 1.6);
                let z = pow(&k);
                let t = (z - o[2]) / d[2];
                let s = k.znak_obrotu();
                if d[2].abs() < 1e-9 || t <= 0.0 { k.obroc(0.0, dy, s) } else { k.obroc_wokol(0.0, dy, s, [o[0] + d[0] * t, o[1] + d[1] * t, z]) }
            } else { k.obroc_wokol(0.0, dy, znak, os); }
            let b = rogi(&k);
            let v: Vec<(f64, f64)> = a.iter().zip(&b).map(|(x, y)| match (x, y) { (Some(x), Some(y)) => (y.0 - x.0, y.1 - x.1), _ => (1e9, 1e9) }).collect();
            for (i, w) in v.iter().enumerate() {
                naj = naj.max(w.0.hypot(w.1));
                if let Some(p) = &pop { szarp = szarp.max((w.0 - p[i].0).hypot(w.1 - p[i].1)); }
            }
            pop = Some(v);
            a = b;
        }
        (naj, szarp)
    }

    #[test]
    fn obrot_przez_plaszczyzne_plytki_bez_skoku() {
        // #62: start z gory, ze skosu i prawie wzdluz krawedzi; w obie strony; widok wysrodkowany i przesuniety
        let (mut stary, mut nowy) = ((0.0f64, 0.0f64), (0.0f64, 0.0f64));
        let max = |a: (f64, f64), b: (f64, f64)| (a.0.max(b.0), a.1.max(b.1));
        for p in [-60.0, -30.0, -2.0, 1.0, 5.0, 30.0, 80.0, 120.0, 178.0] {
            for dy in [1.0, -1.0] {
                for cel in [[0.0, 0.0, 0.0], [5.0, -8.0, 6.0], [0.0, 25.0, -4.0]] {
                    nowy = max(nowy, najwiekszy_skok(p, dy, cel, false));
                    stary = max(stary, najwiekszy_skok(p, dy, cel, true));
                }
            }
        }
        println!("ruch na 1 px i jego nagla zmiana: stary sposob {stary:?}, nowy {nowy:?}");
        // naroznik 60 mm od osi, 60 mm od oka: 0,008 rad daje ok. 0,02-0,04 ekranu; nagla zmiana to ulamek tego
        assert!(nowy.0 < 0.05 && nowy.1 < 0.002, "skok {nowy:?}");
        assert!(stary.1 > 100.0 * nowy.1, "stary sposob powinien skakac, inaczej test nic nie sprawdza: {stary:?}");
    }

    #[test]
    fn poziomy_ruch_nie_odwraca_sie_za_biegunem() {
        let mut k = Kamera::nowa();
        k.pitch = 85f64.to_radians();
        let znak = k.znak_obrotu();
        for _ in 0..60 {
            let y = k.yaw;
            k.obroc(1.0, 1.0, znak);
            assert!(k.yaw < y, "kierunek odwrocony przy pitch {}", k.pitch.to_degrees());
        }
        assert!(k.pitch.to_degrees() > 90.0 && k.znak_obrotu() < 0.0);
    }

    #[test]
    fn zoom_wzdluz_krawedzi_nie_przenosi_celu_daleko() {
        let mut k = Kamera::nowa();
        k.pitch = 0.6f64.to_radians(); k.odl = 120.0;
        k.cel_na_plaszczyzne((0.0, 0.01), 1.6, 0.8, OBW);
        assert!(k.odl < 250.0, "odl {}", k.odl);
    }

    #[test]
    fn animacja_krotsza_droga() {
        assert!(bliski(najblizszy_kat(3.0, -3.0), 2.0 * std::f64::consts::PI - 3.0));
        assert!(bliski(najblizszy_kat(0.2, 0.1), 0.1));
        assert!((najblizszy_kat(40.0, 1.0) - 40.0).abs() <= std::f64::consts::PI);
    }

    fn bliski(a: f64, b: f64) -> bool { (a - b).abs() < 1e-6 }

    #[test]
    fn widok_z_gory_x_w_prawo_y_do_gory() {
        let mut k = Kamera::nowa();
        k.widok("gora");
        let (r, u, f) = k.baza();
        assert!(bliski(r[0], 1.0) && bliski(u[1], 1.0) && f[2] < -0.99, "{r:?} {u:?} {f:?}");
    }

    #[test]
    fn obrot_przez_biegun_bez_skoku() {
        // #38: obrot w gore przez 90 stopni idzie plynnie dalej, az do widoku od spodu
        let mut k = Kamera::nowa();
        k.widok("przod");
        let mut poprz = k.baza();
        // 230 krokow x 2 px x 0,008 rad = ok. 210 stopni: przez gore i dalej pod plytke
        for _ in 0..230 {
            k.obroc(0.0, 2.0, 1.0);
            let b = k.baza();
            for (x, y) in [(b.0, poprz.0), (b.1, poprz.1), (b.2, poprz.2)] {
                assert!(dot(x, y) > 0.99, "skok bazy przy pitch {}", k.pitch.to_degrees());
            }
            poprz = b;
        }
        assert!(k.oko()[2] < 0.0, "po pol obrotu oko pod plytka");
    }

    #[test]
    fn widok_z_przodu_x_w_prawo_z_do_gory() {
        let mut k = Kamera::nowa();
        k.widok("przod");
        let (r, u, f) = k.baza();
        assert!(bliski(r[0], 1.0) && bliski(u[2], 1.0) && f[1] > 0.99, "{r:?} {u:?} {f:?}");
    }

    #[test]
    fn promien_i_rzutowanie_zgodne() {
        for persp in [true, false] {
            let mut k = Kamera::nowa();
            k.persp = persp;
            k.cel = [10.0, -5.0, 3.0];
            k.odl = 40.0;
            let asp = 1.6;
            let (o, d) = k.promien((0.3, -0.4), asp);
            let p = [o[0] + d[0] * 55.0, o[1] + d[1] * 55.0, o[2] + d[2] * 55.0];
            let (x, y, _) = k.rzutuj(p, asp).unwrap();
            assert!(bliski(x, 0.3) && bliski(y, -0.4), "{persp} {x} {y}");
        }
    }

    #[test]
    fn zoom_do_kursora_zostawia_punkt_w_miejscu() {
        for persp in [true, false] {
            let mut k = Kamera::nowa();
            k.persp = persp;
            k.cel = [1000.0, 2000.0, 0.0];
            k.odl = 300.0;
            let asp = 1.5;
            let ndc = (0.5, 0.25);
            // punkt na plaszczyznie celu (prostopadlej do kierunku patrzenia) pod kursorem
            let (r, u, _) = k.baza();
            let (hw, hh) = (k.odl * T * asp, k.odl * T);
            let p = [k.cel[0] + ndc.0 * hw * r[0] + ndc.1 * hh * u[0], k.cel[1] + ndc.0 * hw * r[1] + ndc.1 * hh * u[1], k.cel[2] + ndc.0 * hw * r[2] + ndc.1 * hh * u[2]];
            let (x0, y0, _) = k.rzutuj(p, asp).unwrap();
            assert!(bliski(x0, ndc.0) && bliski(y0, ndc.1));
            k.zoom(ndc, asp, 0.5);
            let (x1, y1, _) = k.rzutuj(p, asp).unwrap();
            assert!(bliski(x1, ndc.0) && bliski(y1, ndc.1), "{persp}: {x1} {y1}");
            assert!(bliski(k.odl, 150.0));
        }
    }

    #[test]
    fn dopasuj_mieści_cale_pudelko() {
        for persp in [true, false] {
            let mut k = Kamera::nowa();
            k.persp = persp;
            let (mn, mx) = ([0.0, 0.0, 0.0], [4000.0, 1500.0, 3000.0]);
            k.dopasuj(mn, mx, 1.6);
            for i in 0..8 {
                let p = [if i & 1 == 0 { mn[0] } else { mx[0] }, if i & 2 == 0 { mn[1] } else { mx[1] }, if i & 4 == 0 { mn[2] } else { mx[2] }];
                let (x, y, _) = k.rzutuj(p, 1.6).unwrap();
                assert!(x.abs() <= 1.0 && y.abs() <= 1.0, "{persp}: {x} {y}");
            }
        }
    }
}

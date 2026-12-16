//! (#39, 2026-12-14) Edycja ksztaltu plytki w oknie - jak polilinia. (#68, 2026-12-16) Klik w krawedz plytki wlacza tryb,
//! klik w inne miejsce, zaznaczenie czegos innego albo Esc wylacza - bez przycisku na pasku (zyczenie uzytkownika):
//! kwadraty w naroznikach (przeciagnij = przesun, klik = zaznacz, Delete = usun), kolka na bokach
//! (przeciagnij = przesun bok, sasiednie boki zachowuja kierunek), dwuklik na krawedzi = nowy naroznik,
//! promien zaokraglenia w panelu. Logika w `kicad::obrys`, zapis jedna zmiana `Zmiana::Obrys`.
use super::*;
use super::edycja_sciezek::{blokada_osi, przyciagnij};
use crate::wskazywanie::na_plaszczyznie;
use egui::{Color32, Pos2, RichText, Stroke};
use kicad::obrys::{self as ob, Obrys};

const ZOLTY: Color32 = Color32::from_rgb(255, 215, 0);

#[derive(Clone, Debug, PartialEq)]
pub(super) enum UchwytObrysu { Naroznik(usize), Bok(usize), /* (#69) Ctrl + naroznik */ Promien(usize) }

pub(super) struct EdObrysu { pub uchwyt: UchwytObrysu, pub start: [f64; 2], pub przes: [f64; 2], pub z: f64, pub wszystkie: bool }

impl App {
    /// Wysokosc plaszczyzny edycji: strona plytki od kamery.
    fn z_obrysu(&self) -> f64 {
        let t = self.plytka.as_ref().map(|p| p.grubosc).unwrap_or(1.6) / 2.0;
        if self.kamera.oko()[2] >= 0.0 { t } else { -t }
    }

    pub(super) fn obrys_teraz(&self) -> Option<Obrys> { ob::odczytaj(self.plytka.as_ref()?).ok().map(|x| x.0) }

    pub(super) fn wylacz_obrys(&mut self) { self.tryb_obrysu = false; self.obrys_zazn = None; self.ed_obrysu = None; }

    /// (#68) Czy kursor jest na krawedzi plytki: gorna albo dolna linia obrysu blizej niz 7 px. Czesci, pady
    /// i sciezki przy krawedzi maja pierwszenstwo, zeby dalo sie je normalnie zaznaczac.
    pub(super) fn na_krawedzi(&self, rect: egui::Rect, pos: Pos2) -> bool {
        let p = match &self.plytka { Some(p) => p, None => return false };
        // obrysu, ktorego nie umiemy edytowac, tez da sie kliknac: panel powie wtedy dlaczego
        let odc: Vec<[[f64; 2]; 2]> = match ob::odczytaj(p) {
            Ok((o, _, _)) => ob::punkty(&o).windows(2).map(|w| [w[0], w[1]]).collect(),
            Err(_) => p.krawedzie.iter().map(|k| [k.a, k.b]).collect(),
        };
        let t = p.grubosc / 2.0;
        let blisko = odc.iter().any(|[a, b]| [t, -t].iter().any(|&z| {
            match (self.na_ekran(rect, [a[0], -a[1], z]), self.na_ekran(rect, [b[0], -b[1], z])) {
                (Some(a), Some(b)) => kicad::geometria::odl_od_odcinka([pos.x as f64, pos.y as f64], [a.x as f64, a.y as f64], [b.x as f64, b.y as f64]) < 7.0,
                _ => false,
            }
        }));
        blisko && matches!(self.pod_kursorem(rect, pos), None | Some((Wybor::Miejsce(..), _)))
    }

    fn plan_obrysu(&self, o: &Obrys, ed: &EdObrysu) -> Obrys {
        // (#43, przeglad kodu) obrys czytany co klatke moze miec mniej naroznikow (Ctrl+Z, agent) - bez panic
        let n = o.wierz.len();
        if matches!(ed.uchwyt, UchwytObrysu::Naroznik(i) | UchwytObrysu::Bok(i) | UchwytObrysu::Promien(i) if i >= n) { return o.clone(); }
        match ed.uchwyt {
            UchwytObrysu::Naroznik(i) => ob::przesun_wierzcholek(o, i, [o.wierz[i][0] + ed.przes[0], o.wierz[i][1] + ed.przes[1]]),
            UchwytObrysu::Bok(i) => ob::przesun_bok(o, i, ed.przes),
            UchwytObrysu::Promien(i) => ob::zmien_promien(o, i, ed.przes, ed.wszystkie),
        }
    }

    fn uchwyty_obrysu(&self, rect: egui::Rect, o: &Obrys) -> Vec<(UchwytObrysu, Pos2)> {
        let z = self.z_obrysu();
        let n = o.wierz.len();
        let mut v = vec![];
        for i in 0..n {
            if let Some(e) = self.na_ekran(rect, [o.wierz[i][0], -o.wierz[i][1], z]) { v.push((UchwytObrysu::Naroznik(i), e)); }
        }
        for i in 0..n {
            let (a, b) = (o.wierz[i], o.wierz[(i + 1) % n]);
            if let Some(e) = self.na_ekran(rect, [(a[0] + b[0]) / 2.0, -(a[1] + b[1]) / 2.0, z]) { v.push((UchwytObrysu::Bok(i), e)); }
        }
        v
    }

    /// Wcisniecie na uchwycie obrysu (tylko w trybie ksztaltu).
    pub(super) fn zacznij_obrys(&mut self, rect: egui::Rect, pos: Pos2, ctrl: bool) -> bool {
        if !self.tryb_obrysu { return false; }
        let o = match self.obrys_teraz() { Some(o) => o, None => return false };
        let z = self.z_obrysu();
        let traf = self.uchwyty_obrysu(rect, &o).into_iter().filter(|(_, e)| e.distance(pos) < 9.0).min_by(|a, b| a.1.distance(pos).partial_cmp(&b.1.distance(pos)).unwrap());
        let (u, _) = match traf { Some(x) => x, None => return false };
        let u = match u { UchwytObrysu::Naroznik(i) if ctrl => UchwytObrysu::Promien(i), u => u };
        let (o_, d) = self.kamera.promien(Self::ndc(rect, pos), self.aspekt);
        let start = match na_plaszczyznie(o_, d, z) { Some((_, q)) => q, None => return false };
        self.ed_obrysu = Some(EdObrysu { uchwyt: u, start, przes: [0.0, 0.0], z, wszystkie: false });
        true
    }

    pub(super) fn prowadz_obrys(&mut self, ui: &egui::Ui, rect: egui::Rect, resp: &egui::Response) -> bool {
        let o = match (&self.ed_obrysu, self.obrys_teraz()) { (Some(_), Some(o)) => o, (Some(_), None) => { self.ed_obrysu = None; return false; } _ => return false };
        let siatka = self.widok.siatka;
        let p0 = match self.ed_obrysu.as_ref().map(|e| e.uchwyt.clone()) {
            Some(UchwytObrysu::Naroznik(i)) | Some(UchwytObrysu::Bok(i)) | Some(UchwytObrysu::Promien(i)) if i >= o.wierz.len() => { self.ed_obrysu = None; return false; }
            Some(UchwytObrysu::Naroznik(i)) => Some(o.wierz[i]),
            _ => None,
        };
        if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
            let (oo, d) = self.kamera.promien(Self::ndc(rect, pos), self.aspekt);
            let ed = self.ed_obrysu.as_mut().unwrap();
            if let Some((_, q)) = na_plaszczyznie(oo, d, ed.z) {
                let d = [q[0] - ed.start[0], q[1] - ed.start[1]];
                if let UchwytObrysu::Promien(_) = ed.uchwyt {
                    // (#69) Shift znaczy tu "wszystkie narozniki", nie blokade osi; skok promienia robi zmien_promien
                    // Tylko przy wcisnietej myszy: klawisze puszczone razem z mysza zapisywaly jeden naroznik (proba 16.12).
                    if ui.input(|i| i.pointer.primary_down()) { ed.wszystkie = ui.input(|i| i.modifiers.shift); }
                    ed.przes = d;
                } else {
                    ed.przes = przyciagnij(p0, blokada_osi(ui, d), siatka);
                }
            }
        }
        if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            let ed = self.ed_obrysu.take().unwrap();
            if ed.przes != [0.0, 0.0] {
                let n = self.plan_obrysu(&o, &ed);
                if let UchwytObrysu::Promien(i) = ed.uchwyt { self.promien_obrysu = n.r[i]; }
                if n != o { self.zapisz_obrys(n); }
            }
        }
        ui.ctx().request_repaint();
        true
    }

    fn zapisz_obrys(&mut self, n: Obrys) {
        if let Err(e) = ob::elementy(&n) { self.pokaz(e); return; }
        self.zmien(vec![kicad::Zmiana::Obrys { wierz: n.wierz, r: n.r }]);
    }

    /// Klik: na krawedzi wlacza tryb ksztaltu, w trybie kwadrat zaznacza / odznacza naroznik, klik gdzie indziej
    /// wylacza tryb i dziala dalej jak zwykly klik. Zwraca true, gdy klik zuzyty.
    pub(super) fn klik_obrysu(&mut self, rect: egui::Rect, pos: Pos2) -> bool {
        if !self.tryb_obrysu {
            if !self.na_krawedzi(rect, pos) { return false; }
            self.zazn = None;
            self.zazn_wiele.clear();
            self.odswiez_podswietlenie();
            self.obrys_zazn = None;
            self.tryb_obrysu = true;
            return true;
        }
        for (u, e) in self.obrys_teraz().map(|o| self.uchwyty_obrysu(rect, &o)).unwrap_or_default() {
            if e.distance(pos) < 9.0 {
                if let UchwytObrysu::Naroznik(i) = u {
                    self.obrys_zazn = if self.obrys_zazn == Some(i) { None } else { Some(i) };
                    if let (Some(i), Some(o)) = (self.obrys_zazn, self.obrys_teraz()) { self.promien_obrysu = o.r[i]; }
                }
                return true;
            }
        }
        if self.na_krawedzi(rect, pos) { return true; }
        self.wylacz_obrys();
        false
    }

    /// Dwuklik na krawedzi w trybie ksztaltu: nowy naroznik w tym miejscu.
    pub(super) fn dwuklik_obrysu(&mut self, rect: egui::Rect, pos: Pos2) -> bool {
        if !self.tryb_obrysu { return false; }
        let o = match self.obrys_teraz() { Some(o) => o, None => return false };
        let (oo, d) = self.kamera.promien(Self::ndc(rect, pos), self.aspekt);
        let q = match na_plaszczyznie(oo, d, self.z_obrysu()) { Some((_, q)) => q, None => return false };
        let px_mm = self.kamera.px_na_jedn(self.kamera.odl, rect.height() as f64);
        match ob::najblizszy_bok(&o, q) {
            Some((i, pt, dist)) if dist * px_mm < 10.0 => {
                let s = self.widok.siatka;
                let pt = przyciagnij(Some([0.0, 0.0]), pt, s);
                self.obrys_zazn = Some(i + 1);
                self.zapisz_obrys(ob::dodaj(&o, i, pt));
                true
            }
            _ => false,
        }
    }

    /// Delete w trybie ksztaltu: usuwa zaznaczony naroznik.
    pub(super) fn usun_naroznik(&mut self) -> bool {
        if !self.tryb_obrysu { return false; }
        let (o, i) = match (self.obrys_teraz(), self.obrys_zazn) { (Some(o), Some(i)) if i < o.wierz.len() => (o, i), _ => return false };
        match ob::usun(&o, i) {
            Ok(n) => { self.obrys_zazn = None; self.zapisz_obrys(n); }
            Err(e) => self.pokaz(e),
        }
        true
    }

    fn podpis(painter: &egui::Painter, sr: Pos2, t: String) {
        let g = painter.layout_no_wrap(t, egui::FontId::proportional(14.0), Color32::WHITE);
        let r = egui::Rect::from_center_size(sr, g.size()).expand2(egui::vec2(5.0, 2.0));
        painter.rect_filled(r, 3.0, Color32::from_black_alpha(215));
        painter.galley(sr - g.size() / 2.0, g, Color32::WHITE);
    }

    /// (#69) Szerokosc i wysokosc plytki jak na rysunku technicznym: linia wymiarowa obok obrysu.
    fn wymiary_obrysu(&self, painter: &egui::Painter, rect: egui::Rect, o: &Obrys, z: f64) {
        let g = ob::gabaryt(o);
        let px = self.kamera.px_na_jedn(self.kamera.odl, rect.height() as f64).max(1e-6);
        let (d, k) = (26.0 / px, 5.0 / px);
        let kr = Stroke::new(1.0_f32, Color32::from_gray(210));
        let linia = |a: [f64; 2], b: [f64; 2]| {
            let e = (self.na_ekran(rect, [a[0], -a[1], z]), self.na_ekran(rect, [b[0], -b[1], z]));
            if let (Some(a), Some(b)) = e { painter.line_segment([a, b], kr); Some(a + (b - a) / 2.0) } else { None }
        };
        // z lewej dalej od obrysu: liczba jest szeroka i zaslaniala kolko na srodku boku
        let (x, y) = (g[0] - 46.0 / px, g[1] - d);
        for q in [g[0], g[2]] { linia([q, g[1]], [q, y - k]); }
        for q in [g[1], g[3]] { linia([g[0], q], [x - k, q]); }
        // przy duzym przyblizeniu srodek linii jest poza oknem - liczba zostaje przy brzegu widoku
        let pole = rect.shrink2(egui::vec2(45.0, 16.0));
        if let Some(s) = linia([g[0], y], [g[2], y]) { Self::podpis(painter, pole.clamp(s), format!("{:.2} mm", g[2] - g[0])); }
        if let Some(s) = linia([x, g[1]], [x, g[3]]) { Self::podpis(painter, pole.clamp(s), format!("{:.2} mm", g[3] - g[1])); }
    }

    pub(super) fn rysuj_obrys(&self, painter: &egui::Painter, rect: egui::Rect) {
        if !self.tryb_obrysu { return; }
        let o = match self.obrys_teraz() { Some(o) => o, None => return };
        let z = self.z_obrysu();
        let ekran = |q: [f64; 2]| self.na_ekran(rect, [q[0], -q[1], z]);
        let rysuj = |ob_: &Obrys, k: Color32, w: f32| {
            let pk: Vec<Pos2> = ob::punkty(ob_).iter().filter_map(|q| ekran(*q)).collect();
            if pk.len() >= 2 { painter.add(egui::Shape::line(pk, Stroke::new(w, k))); }
        };
        match &self.ed_obrysu {
            Some(ed) => {
                let n = self.plan_obrysu(&o, ed);
                rysuj(&o, Color32::from_rgba_unmultiplied(255, 215, 0, 90), 1.5);
                let blad = ob::elementy(&n).err();
                rysuj(&n, if blad.is_some() { Color32::from_rgb(255, 80, 80) } else { ZOLTY }, 2.5);
                if let UchwytObrysu::Naroznik(i) = ed.uchwyt {
                    if let Some(e) = n.wierz.get(i).and_then(|q| ekran(*q)) {
                        let t = blad.unwrap_or_else(|| format!("x={:.2} y={:.2}", n.wierz[i][0], n.wierz[i][1]));
                        painter.text(e + egui::vec2(12.0, -12.0), egui::Align2::LEFT_BOTTOM, t, egui::FontId::proportional(13.0), Color32::WHITE);
                    }
                }
                if let UchwytObrysu::Promien(i) = ed.uchwyt {
                    if let Some(e) = n.wierz.get(i).and_then(|q| ekran(*q)) {
                        let t = if ed.wszystkie { format!("R {:.2} mm (wszystkie)", n.r[i]) } else { format!("R {:.2} mm", n.r[i]) };
                        // w strone srodka plytki, zeby nie zachodzil na linie wymiarowe
                        let g = ob::gabaryt(&n);
                        let s = ekran([(g[0] + g[2]) / 2.0, (g[1] + g[3]) / 2.0]).unwrap_or(e);
                        Self::podpis(painter, e + egui::vec2(95.0 * (s.x - e.x).signum(), 45.0 * (s.y - e.y).signum()), t);
                    }
                }
                self.wymiary_obrysu(painter, rect, &n, z);
            }
            None => { rysuj(&o, ZOLTY, 2.0); self.wymiary_obrysu(painter, rect, &o, z); }
        }
        if self.ed_obrysu.is_none() {
            for (u, e) in self.uchwyty_obrysu(rect, &o) {
                match u {
                    UchwytObrysu::Naroznik(i) => {
                        let wyb = self.obrys_zazn == Some(i);
                        let r = egui::Rect::from_center_size(e, egui::vec2(if wyb { 12.0 } else { 10.0 }, if wyb { 12.0 } else { 10.0 }));
                        painter.rect_filled(r, 1.0, if wyb { ZOLTY } else { Color32::WHITE });
                        painter.rect_stroke(r, 1.0, Stroke::new(1.5_f32, Color32::BLACK));
                    }
                    UchwytObrysu::Bok(_) | UchwytObrysu::Promien(_) => { painter.circle_filled(e, 4.5, Color32::WHITE); painter.circle_stroke(e, 4.5, Stroke::new(1.5_f32, Color32::BLACK)); }
                }
            }
        }
    }

    /// Panel trybu ksztaltu: wymiary, promien zaokraglenia naroznika (zaznaczonego albo wszystkich).
    pub(super) fn panel_obrysu(&mut self, ui: &mut egui::Ui) {
        if !self.tryb_obrysu { return; }
        ui.label(RichText::new("Kształt płytki").strong().color(ZOLTY));
        let o = match self.plytka.as_ref().map(|p| ob::odczytaj(p)) {
            Some(Ok((o, _, _))) => o,
            Some(Err(e)) => { ui.label(RichText::new(e).color(Color32::from_rgb(255, 120, 100))); return; }
            None => return,
        };
        let [x0, y0, x1, y1] = ob::gabaryt(&o);
        ui.label(format!("{} narożników, {:.2} x {:.2} mm", o.wierz.len(), x1 - x0, y1 - y0));
        let wyb = self.obrys_zazn.filter(|i| *i < o.wierz.len());
        let mut nowy = None;
        ui.horizontal(|ui| {
            ui.label("promień narożnika");
            ui.add(egui::DragValue::new(&mut self.promien_obrysu).speed(0.05).range(0.0..=50.0).suffix(" mm"));
            if let Some(i) = wyb {
                if ui.button(format!("Ustaw dla narożnika {}", i + 1)).clicked() { let mut n = o.clone(); n.r[i] = self.promien_obrysu; nowy = Some(n); }
            }
            if ui.button("Ustaw dla wszystkich").clicked() { let mut n = o.clone(); for r in &mut n.r { *r = self.promien_obrysu; } nowy = Some(n); }
        });
        if let Some(i) = wyb {
            ui.horizontal(|ui| {
                ui.label(format!("narożnik {}: x={:.2} y={:.2}, R {:.2} mm", i + 1, o.wierz[i][0], o.wierz[i][1], o.r[i]));
                if ui.button("Usuń narożnik").on_hover_text("Delete").clicked() {
                    match ob::usun(&o, i) { Ok(n) => { self.obrys_zazn = None; nowy = Some(n); } Err(e) => self.pokaz(e) }
                }
            });
        }
        ui.label(RichText::new("Kwadrat: przeciągnij = przesuń narożnik, klik = zaznacz, Ctrl + przeciągnij = promień (Ctrl+Shift = wszystkie narożniki). Kółko: przeciągnij = przesuń bok. Dwuklik na krawędzi = nowy narożnik. Shift = jedna oś.").small());
        if let Some(n) = nowy { self.zapisz_obrys(n); }
        ui.separator();
    }
}

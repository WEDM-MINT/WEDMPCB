//! Rysowanie sciezki w oknie (klawisz T albo przycisk "Ścieżka"): klik na padzie zaczyna (siec z padu),
//! kolejne kliki dodaja zalamania co 45 stopni, V = przelotka i zmiana strony, klik na padzie tej samej sieci
//! albo dwuklik konczy, Backspace cofa punkt, Esc przerywa. Zapis ta sama droga co agent (`Zmiana::Sciezka`).
use super::*;
use crate::wskazywanie::{kat_45, na_plaszczyznie, zalamanie};
use egui::{Color32, Pos2, Stroke};
use kicad::geometria::P;

pub(crate) struct Trasa {
    pub siec: String,
    pub warstwa: String,
    /// gotowe kawalki: (warstwa, punkty)
    pub kawalki: Vec<(String, Vec<P>)>,
    pub punkty: Vec<P>,
    pub przelotki: Vec<P>,
}

impl App {
    pub(super) fn trasa_zacznij(&mut self) {
        if self.plytka.is_none() { return; }
        self.trasa = Some(Trasa { siec: String::new(), warstwa: self.warstwa_robocza.clone(), kawalki: vec![], punkty: vec![], przelotki: vec![] });
        self.pokaz("Ścieżka: kliknij pad, od którego zacząć (V = przelotka, Backspace = cofnij punkt, Esc = koniec)");
    }

    fn punkt_na_warstwie(&self, rect: egui::Rect, pos: Pos2, warstwa: &str) -> Option<P> {
        let p = self.plytka.as_ref()?;
        let (o, d) = self.kamera.promien(App::ndc(rect, pos), self.aspekt);
        na_plaszczyznie(o, d, crate::scena::z_warstwy(p, warstwa)).map(|x| x.1)
    }

    pub(super) fn trasa_klik(&mut self, rect: egui::Rect, pos: Pos2, dwuklik: bool) {
        let p = match &self.plytka { Some(p) => p.clone(), None => return };
        let pod = self.pod_kursorem(rect, pos).map(|x| x.0);
        let tr = match &mut self.trasa { Some(t) => t, None => return };
        // pad pod kursorem (albo pad czesci pod kursorem)
        let pad = match &pod {
            Some(Wybor::Pad(oz, nr)) => p.czesc(oz).and_then(|c| c.pady.iter().find(|x| &x.numer == nr)).cloned(),
            _ => None,
        };
        if tr.siec.is_empty() {
            let (siec, start, wl) = match (&pad, &pod) {
                (Some(pd), _) => (pd.siec.clone(), pd.poz, if pd.warstwy.contains(&tr.warstwa) { tr.warstwa.clone() } else { pd.warstwy.first().cloned().unwrap_or("F.Cu".into()) }),
                (None, Some(Wybor::Sciezka(u))) => match p.sciezki.iter().find(|s| &s.uuid == u) { Some(s) => (s.siec.clone(), s.b, s.warstwa.clone()), None => return },
                (None, Some(Wybor::Przelotka(u))) => match p.przelotki.iter().find(|v| &v.uuid == u) { Some(v) => (v.siec.clone(), v.poz, tr.warstwa.clone()), None => return },
                _ => { self.pokaz("Zacznij od padu, ścieżki albo przelotki"); return; }
            };
            if siec.is_empty() { self.pokaz("Ten pad nie należy do żadnej sieci"); return; }
            tr.siec = siec;
            tr.warstwa = wl;
            tr.punkty = vec![start];
            return;
        }
        let ost = *tr.punkty.last().unwrap();
        // koniec na padzie tej samej sieci
        if let Some(pd) = pad.filter(|pd| pd.siec == tr.siec && pd.warstwy.contains(&tr.warstwa)) {
            let z = zalamanie(ost, pd.poz);
            tr.punkty.extend(z.into_iter().skip(1));
            self.trasa_zakoncz();
            return;
        }
        let wl = tr.warstwa.clone();
        if let Some(q) = self.punkt_na_warstwie(rect, pos, &wl) {
            let tr = self.trasa.as_mut().unwrap();
            let q = kat_45(ost, q);
            if kicad::geometria::odl(q, ost) > 1e-4 { tr.punkty.push(q); }
        }
        if dwuklik { self.trasa_zakoncz(); }
    }

    /// Przelotka w ostatnim punkcie i dalej na drugiej stronie.
    pub(super) fn trasa_przelotka(&mut self) { self.trasa_przelotka_na(None); }

    /// Przelotka w ostatnim punkcie i dalej na warstwie `cel` (#51, PgUp/PgDn); None = F <-> B (klawisz V).
    pub(super) fn trasa_przelotka_na(&mut self, cel: Option<String>) {
        let p = match &self.plytka { Some(p) => p, None => return };
        let (f, b) = (p.miedz.first().cloned().unwrap_or("F.Cu".into()), p.miedz.last().cloned().unwrap_or("B.Cu".into()));
        if let Some(tr) = &mut self.trasa {
            if tr.punkty.is_empty() { return; }
            if cel.as_ref() == Some(&tr.warstwa) { return; }
            let q = *tr.punkty.last().unwrap();
            if tr.punkty.len() > 1 { tr.kawalki.push((tr.warstwa.clone(), std::mem::take(&mut tr.punkty))); }
            tr.przelotki.push(q);
            tr.warstwa = cel.unwrap_or_else(|| if tr.warstwa == f { b } else { f });
            tr.punkty = vec![q];
            self.warstwa_robocza = tr.warstwa.clone();
        }
    }

    pub(super) fn trasa_cofnij_punkt(&mut self) {
        if let Some(tr) = &mut self.trasa {
            if tr.punkty.len() > 1 { tr.punkty.pop(); } else if let Some(v) = tr.przelotki.pop() {
                if let Some((w, pk)) = tr.kawalki.pop() { tr.warstwa = w; tr.punkty = pk; } else { tr.punkty = vec![v]; }
            } else { tr.punkty.clear(); tr.siec.clear(); }
        }
    }

    pub(super) fn trasa_zakoncz(&mut self) {
        let tr = match self.trasa.take() { Some(t) => t, None => return };
        let k = self.reguly.klasa(&tr.siec).clone();
        let mut z = vec![];
        let mut kaw = tr.kawalki;
        if tr.punkty.len() > 1 { kaw.push((tr.warstwa.clone(), tr.punkty)); }
        for (w, pk) in kaw { z.push(kicad::Zmiana::Sciezka { siec: tr.siec.clone(), warstwa: w, szer: k.szerokosc, punkty: pk }); }
        for v in tr.przelotki { z.push(kicad::Zmiana::Przelotka { siec: tr.siec.clone(), poz: v, srednica: k.przelotka, otwor: k.otwor }); }
        if z.is_empty() { return; }
        if self.zmien(z) { self.pokaz(format!("Ścieżka sieci {} zapisana (szerokość {} mm, klasa {})", tr.siec, k.szerokosc, k.nazwa)); }
    }

    pub(super) fn trasa_nakladka(&self, painter: &egui::Painter, rect: egui::Rect, kursor: Option<Pos2>) {
        let (tr, p) = match (&self.trasa, &self.plytka) { (Some(t), Some(p)) => (t, p), _ => return };
        let kol = |w: &str| { let k = crate::scena::kolor_warstwy(w); Color32::from_rgb(k[0], k[1], k[2]) };
        let linia = |pk: &[P], w: &str, kolor: Color32| {
            let z = crate::scena::z_warstwy(p, w);
            let pts: Vec<Pos2> = pk.iter().filter_map(|q| self.na_ekran(rect, [q[0], -q[1], z])).collect();
            for s in pts.windows(2) { painter.line_segment([s[0], s[1]], Stroke::new(3.0_f32, kolor)); }
        };
        for (w, pk) in &tr.kawalki { linia(pk, w, kol(w)); }
        linia(&tr.punkty, &tr.warstwa, kol(&tr.warstwa));
        if let (Some(ost), Some(k)) = (tr.punkty.last(), kursor) {
            if let Some(q) = self.punkt_na_warstwie(rect, k, &tr.warstwa) {
                linia(&[*ost, kat_45(*ost, q)], &tr.warstwa, Color32::from_rgba_unmultiplied(255, 255, 255, 160));
            }
        }
        for v in &tr.przelotki {
            if let Some(s) = self.na_ekran(rect, [v[0], -v[1], p.grubosc / 2.0]) { painter.circle_stroke(s, 5.0, Stroke::new(2.0_f32, Color32::WHITE)); }
        }
        let opis = if tr.siec.is_empty() { "Ścieżka: kliknij pad startowy".to_string() } else { format!("Ścieżka: sieć {}, warstwa {} (V = przelotka, dwuklik = koniec, Esc = przerwij)", tr.siec, tr.warstwa) };
        painter.text(rect.left_bottom() + egui::vec2(10.0, -30.0), egui::Align2::LEFT_BOTTOM, opis, egui::FontId::proportional(14.0), Color32::from_rgb(255, 220, 120));
    }
}

//! Edycja sciezek myszą (#20, 2026-12-14) i kolizje sciezek na czerwono (#21).
//! Zaznaczona sciezka ma uchwyty: kwadraty na koncach (przeciagniecie = wierzcholek, sasiednie odcinki ida za nim)
//! i kolko w srodku (przeciagniecie = caly odcinek). Dwuklik na zaznaczonej sciezce = nowy wierzcholek.
//! Zaokraglanie, fazowanie i szerokosc - w panelu po prawej. Planowanie zmian: `kicad::sciezki`.
//! (#24) Klik zaznacza cala sciezke (drzewko odcinkow i lukow), uchwyty na wszystkich wierzcholkach i odcinkach.
//! Klik w kwadrat zaznacza wierzcholek (zolty); przy zaznaczonych naroznikach zolta kropka na zewnatrz narozu:
//! ciagniecie od narozu = zaokraglenie, do srodka = faza, jak krawedzie w WEDMCAD (Plasticity). Shift = drobniej.
//! (#25) Usun wierzcholki (Delete) scala sasiednie odcinki w jeden; "Uprosc" scala odcinki lezace w linii.
use super::*;
use crate::wskazywanie::na_plaszczyznie;
use egui::{Color32, Pos2, RichText, Stroke};

/// Typowe szerokosci sciezek [mm] do klikniecia (#27).
const SZEROKOSCI: [f64; 8] = [0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.6, 1.0];
const CZERWONY: Color32 = Color32::from_rgb(255, 60, 60);

// (#33, 2026-12-14) podglad przeciagania wyglada jak miedz po puszczeniu: kolor warstwy, zaokraglone konce,
// przelotka jako pierscien z otworem. Wczesniej: prosty pomaranczowy pasek i samo kolko - "mało dopracowane".
/// Kolor warstwy, troche rozjasniony, zeby podglad odroznial sie od miedzi pod spodem.
pub(super) fn kolor_podgladu(warstwa: &str) -> Color32 {
    let k = crate::scena::kolor_warstwy(warstwa);
    let j = |c: u8| (c as f32 * 0.75 + 255.0 * 0.25) as u8;
    Color32::from_rgb(j(k[0]), j(k[1]), j(k[2]))
}

/// (#41) Otoczka wypukla punktow ekranu (lancuch monotoniczny) - obrys walca przelotki w perspektywie.
pub(super) fn otoczka(mut p: Vec<Pos2>) -> Vec<Pos2> {
    p.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal).then(a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal)));
    if p.len() < 3 { return p; }
    let kr = |o: Pos2, a: Pos2, b: Pos2| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut h: Vec<Pos2> = vec![];
    let mut dol: Vec<Pos2> = vec![];
    for &q in &p { while dol.len() >= 2 && kr(dol[dol.len() - 2], dol[dol.len() - 1], q) <= 0.0 { dol.pop(); } dol.push(q); }
    let mut gor: Vec<Pos2> = vec![];
    for &q in p.iter().rev() { while gor.len() >= 2 && kr(gor[gor.len() - 2], gor[gor.len() - 1], q) <= 0.0 { gor.pop(); } gor.push(q); }
    dol.pop(); gor.pop();
    h.extend(dol); h.extend(gor);
    h
}

/// (#40, 2026-12-14) Przyciaganie do siatki w mm: punkt `p0` przesuniety o `d` laduje w oczku siatki `s`
/// (bezwzglednie, jak w KiCadzie). Bez punktu odniesienia (odcinek) - przesuniecie o wielokrotnosc oczka.
/// Os zablokowana Shiftem (0) zostaje 0.
pub(super) fn przyciagnij(p0: Option<[f64; 2]>, d: [f64; 2], s: f64) -> [f64; 2] {
    let s = s.max(1e-4);
    let z = |v: f64| ((v / s).round() * s * 1e6).round() / 1e6;
    let mut o = [0.0; 2];
    for i in 0..2 {
        if d[i] == 0.0 { continue; }
        o[i] = match p0 { Some(p) => z(p[i] + d[i]) - p[i], None => z(d[i]) };
    }
    o
}

/// (#33) Shift w trakcie przeciagania: ruch tylko w osi, w ktorej mysz przeszla wiecej.
pub(super) fn blokada_osi(ui: &egui::Ui, p: [f64; 2]) -> [f64; 2] {
    if !ui.input(|i| i.modifiers.shift) { return p; }
    if p[0].abs() >= p[1].abs() { [p[0], 0.0] } else { [0.0, p[1]] }
}

#[derive(Clone, Debug)]
pub(crate) enum Uchwyt { Wierzcholek([f64; 2]), Odcinek(String), Przelotka }

/// Ciagniecie zoltej kropki naroznikow: start myszy i wartosc (+ promien, - faza).
pub(crate) struct CiagNaroz { start: Pos2, pub(crate) wartosc: f64 }

const ZOLTY: Color32 = Color32::from_rgb(255, 215, 0);
/// Odstep kropki od narozu [px], zeby nie zaslaniala kwadratu.
const ODSTEP_PX: f32 = 28.0;

pub(crate) struct EdSciezki { uuid: String, uchwyt: Uchwyt, start: [f64; 2], przes: [f64; 2], z: f64 }

impl App {
    /// Zaznaczony odcinek (nie luk).
    fn zaznaczony_odcinek(&self) -> Option<kicad::Sciezka> {
        let u = match &self.zazn { Some(Wybor::Sciezka(u)) => u, _ => return None };
        self.plytka.as_ref()?.sciezki.iter().find(|s| &s.uuid == u && s.srodek.is_none()).cloned()
    }

    /// Cala sciezka zaznaczonego odcinka albo luku (#24).
    pub(super) fn drzewo_zazn(&self) -> Vec<kicad::Sciezka> {
        let u = match &self.zazn { Some(Wybor::Sciezka(u)) => u, _ => return vec![] };
        let p = match &self.plytka { Some(p) => p, None => return vec![] };
        let d = kicad::sciezki::drzewo(p, u);
        p.sciezki.iter().filter(|s| d.contains(&s.uuid)).cloned().collect()
    }

    /// Zaznaczone wierzcholki, ktore nadal sa wierzcholkami tej sciezki.
    pub(super) fn wybrane_wierzcholki(&self) -> Vec<[f64; 2]> {
        let p = match &self.plytka { Some(p) => p, None => return vec![] };
        let d: Vec<String> = self.drzewo_zazn().into_iter().map(|s| s.uuid).collect();
        let w = kicad::sciezki::wierzcholki_drzewa(p, &d);
        self.wierz_zazn.iter().filter(|q| w.iter().any(|x| kicad::geometria::odl(*x, **q) < 1e-4)).cloned().collect()
    }

    /// Wybrane wierzcholki bedace naroznikami (do zaokraglania); bez wyboru - wszystkie narozniki sciezki.
    fn narozniki_do_obrobki(&self, wszystkie_gdy_brak: bool) -> Vec<[f64; 2]> {
        let p = match &self.plytka { Some(p) => p, None => return vec![] };
        let d: Vec<String> = self.drzewo_zazn().into_iter().map(|s| s.uuid).collect();
        let n = kicad::sciezki::narozniki_drzewa(p, &d);
        let w = self.wybrane_wierzcholki();
        if w.is_empty() { return if wszystkie_gdy_brak { n } else { vec![] }; }
        n.into_iter().filter(|q| w.iter().any(|x| kicad::geometria::odl(*x, *q) < 1e-4)).collect()
    }

    fn uchwyty(&self) -> Vec<(Uchwyt, [f64; 2])> {
        let d = self.drzewo_zazn();
        let mut o: Vec<(Uchwyt, [f64; 2])> = vec![];
        let przy_luku = |q: [f64; 2]| d.iter().any(|s| s.srodek.is_some() && (kicad::geometria::odl(s.a, q) < 1e-4 || kicad::geometria::odl(s.b, q) < 1e-4));
        for s in d.iter().filter(|s| s.srodek.is_none()) {
            for q in [s.a, s.b] {
                if przy_luku(q) || o.iter().any(|(u, x)| matches!(u, Uchwyt::Wierzcholek(_)) && kicad::geometria::odl(*x, q) < 1e-4) { continue; }
                o.push((Uchwyt::Wierzcholek(q), q));
            }
            o.push((Uchwyt::Odcinek(s.uuid.clone()), [(s.a[0] + s.b[0]) / 2.0, (s.a[1] + s.b[1]) / 2.0]));
        }
        o
    }

    /// Klik (bez ciagniecia) w kwadrat wierzcholka: zaznacza / odznacza go (#24).
    pub(super) fn klik_wierzcholka(&mut self, rect: egui::Rect, pos: Pos2) -> bool {
        let p = match &self.plytka { Some(p) => p, None => return false };
        let s = match self.zaznaczony_odcinek().or_else(|| self.drzewo_zazn().into_iter().next()) { Some(s) => s, None => return false };
        let z = crate::scena::z_warstwy(p, &s.warstwa);
        for (u, q) in self.uchwyty() {
            if let Uchwyt::Wierzcholek(_) = u {
                if self.na_ekran(rect, [q[0], -q[1], z]).map(|e| e.distance(pos) < 9.0).unwrap_or(false) {
                    let mut w = self.wybrane_wierzcholki();
                    match w.iter().position(|x| kicad::geometria::odl(*x, q) < 1e-4) { Some(i) => { w.remove(i); } None => w.push(q) }
                    self.wierz_zazn = w;
                    return true;
                }
            }
        }
        false
    }

    /// Zolta kropka naroznikow: (kropka, naroze na ekranie, kierunek na zewnatrz narozu, piksele na mm).
    fn kropka_naroznikow(&self, rect: egui::Rect) -> Option<(Pos2, Pos2, egui::Vec2, f32)> {
        let p = self.plytka.as_ref()?;
        let n = self.narozniki_do_obrobki(false);
        let q = *n.last()?;
        let d = self.drzewo_zazn();
        let z = crate::scena::z_warstwy(p, &d.first()?.warstwa);
        // kierunek na zewnatrz: przeciwnie do sumy kierunkow obu odcinkow od narozu
        let mut w = [0.0, 0.0];
        for s in d.iter().filter(|s| s.srodek.is_none()) {
            let dalej = if kicad::geometria::odl(s.a, q) < 1e-4 { s.b } else if kicad::geometria::odl(s.b, q) < 1e-4 { s.a } else { continue };
            let l = kicad::geometria::odl(q, dalej).max(1e-9);
            w[0] -= (dalej[0] - q[0]) / l;
            w[1] -= (dalej[1] - q[1]) / l;
        }
        let l = (w[0] * w[0] + w[1] * w[1]).sqrt().max(1e-9);
        let (e0, e1) = (self.na_ekran(rect, [q[0], -q[1], z])?, self.na_ekran(rect, [q[0] + w[0] / l, -(q[1] + w[1] / l), z])?);
        let px_mm = (e1 - e0).length().max(1e-3);
        let kier = (e1 - e0) / px_mm;
        let v = self.ciag_naroz.as_ref().map(|c| c.wartosc).unwrap_or(0.0) as f32;
        Some((e0 + kier * (ODSTEP_PX + v * px_mm), e0, kier, px_mm))
    }

    /// Poczatek ciagniecia zoltej kropki.
    pub(super) fn zacznij_ciag_naroznikow(&mut self, rect: egui::Rect, pos: Pos2) -> bool {
        match self.kropka_naroznikow(rect) {
            Some((k, ..)) if k.distance(pos) < 11.0 => { self.ciag_naroz = Some(CiagNaroz { start: pos, wartosc: 0.0 }); true }
            _ => false,
        }
    }

    /// Trwajace ciagniecie kropki; po puszczeniu zaokragla albo fazuje zaznaczone narozniki.
    pub(super) fn prowadz_ciag_naroznikow(&mut self, ui: &egui::Ui, rect: egui::Rect) -> bool {
        if self.ciag_naroz.is_none() { return false; }
        let (wcisniety, mysz, shift) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos(), i.modifiers.shift));
        if let (Some(m), Some((_, _, kier, px_mm))) = (mysz, self.kropka_naroznikow(rect)) {
            let start = self.ciag_naroz.as_ref().unwrap().start;
            let krok = if shift { 0.01 } else { 0.05 };
            let mut v = (((m - start).dot(kier) / px_mm) as f64 / krok).round() * krok;
            // nie dalej niz najwieksza wartosc mieszczaca sie we wszystkich zaznaczonych naroznikach
            if let (Some(p), Some(s0)) = (self.plytka.as_ref(), self.drzewo_zazn().into_iter().next()) {
                let maks = self.narozniki_do_obrobki(false).iter()
                    .filter_map(|q| kicad::sciezki::maks_w_narozniku(p, &s0.warstwa, &s0.siec, *q, v < 0.0))
                    .fold(f64::INFINITY, f64::min);
                if maks.is_finite() { let m = (maks / 0.01).floor() * 0.01; v = v.clamp(-m, m); }
            }
            if let Some(c) = &mut self.ciag_naroz { c.wartosc = v; }
        }
        ui.ctx().request_repaint();
        if wcisniety { return true; }
        let c = self.ciag_naroz.take().unwrap();
        if c.wartosc.abs() > 1e-9 { self.obrob_narozniki(c.wartosc, false); }
        true
    }

    /// Zaokraglenie (v > 0) albo faza (v < 0) naroznikow jedna zmiana; bledy w pasku.
    pub(super) fn obrob_narozniki(&mut self, v: f64, wszystkie_gdy_brak: bool) {
        let p = match self.plytka.clone() { Some(p) => p, None => return };
        let d = self.drzewo_zazn();
        let s0 = match d.first() { Some(s) => s.clone(), None => return };
        let n = self.narozniki_do_obrobki(wszystkie_gdy_brak);
        if n.is_empty() { self.pokaz("Zaznacz narożnik (klik w kwadrat) albo użyj przycisku dla wszystkich".to_string()); return; }
        let (z, bl) = kicad::sciezki::narozniki_razem(&p, &s0.warstwa, &s0.siec, &n, v);
        if !z.is_empty() && self.zmien(z) { self.wierz_zazn.clear(); }
        if !bl.is_empty() { self.pokaz(format!("Pominięte narożniki: {}", bl.join("; "))); }
    }

    /// Usuwa zaznaczone wierzcholki - sasiednie odcinki scalone w jeden (#25).
    pub(super) fn usun_wierzcholki(&mut self, punkty: Vec<[f64; 2]>) {
        let p = match self.plytka.clone() { Some(p) => p, None => return };
        let s0 = match self.drzewo_zazn().into_iter().next() { Some(s) => s, None => return };
        if punkty.is_empty() { return; }
        let (z, bl) = kicad::sciezki::usun_wierzcholki(&p, &s0.warstwa, &s0.siec, &punkty);
        // zaznaczony odcinek mogl zniknac przy scalaniu - zaznaczenie przechodzi na odcinek, ktory zostal
        let usuniete: Vec<String> = z.iter().filter_map(|x| if let kicad::Zmiana::Usun { uuid } = x { Some(uuid.clone()) } else { None }).collect();
        let zostaje = self.drzewo_zazn().into_iter().map(|s| s.uuid).find(|u| !usuniete.contains(u));
        if !z.is_empty() && self.zmien(z) {
            self.wierz_zazn.clear();
            if let Some(u) = zostaje { self.zazn = Some(Wybor::Sciezka(u)); self.odswiez_podswietlenie(); }
        }
        if !bl.is_empty() { self.pokaz(format!("Pominięte wierzchołki: {}", bl.join("; "))); }
    }

    /// Poczatek przeciagania: czy kursor jest na uchwycie zaznaczonej sciezki.
    pub(super) fn zacznij_edycje_sciezki(&mut self, rect: egui::Rect, pos: Pos2) -> bool {
        if self.zacznij_ciag_naroznikow(rect, pos) { return true; }
        let s = match self.drzewo_zazn().into_iter().find(|s| s.srodek.is_none()) { Some(s) => s, None => return false };
        let p = match &self.plytka { Some(p) => p, None => return false };
        let z = crate::scena::z_warstwy(p, &s.warstwa);
        for (u, q) in self.uchwyty() {
            if let Some(e) = self.na_ekran(rect, [q[0], -q[1], z]) {
                if e.distance(pos) < 9.0 {
                    let (o, d) = self.kamera.promien(Self::ndc(rect, pos), self.aspekt);
                    if let Some((_, start)) = na_plaszczyznie(o, d, z) {
                        self.ed_sciezki = Some(EdSciezki { uuid: s.uuid.clone(), uchwyt: u, start, przes: [0.0, 0.0], z });
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Trwajace przeciaganie uchwytu; zwraca true, gdy jest w toku (reszta obslugi myszy pomijana).
    pub(super) fn prowadz_edycje_sciezki(&mut self, ui: &egui::Ui, rect: egui::Rect, resp: &egui::Response) -> bool {
        if self.prowadz_ciag_naroznikow(ui, rect) { return true; }
        let siatka = self.widok.siatka;
        let p0 = match self.ed_sciezki.as_ref().map(|e| &e.uchwyt) {
            Some(Uchwyt::Wierzcholek(q)) => Some(*q),
            Some(Uchwyt::Przelotka) => self.ed_sciezki.as_ref().and_then(|e| self.plytka.as_ref()?.przelotki.iter().find(|v| v.uuid == e.uuid).map(|v| v.poz)),
            _ => None,
        };
        let ed = match &mut self.ed_sciezki { Some(e) => e, None => return false };
        if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
            let (o, d) = self.kamera.promien(Self::ndc(rect, pos), self.aspekt);
            if let Some((_, q)) = na_plaszczyznie(o, d, ed.z) {
                ed.przes = przyciagnij(p0, blokada_osi(ui, [q[0] - ed.start[0], q[1] - ed.start[1]]), siatka);
            }
        }
        if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            let ed = self.ed_sciezki.take().unwrap();
            if ed.przes != [0.0, 0.0] {
                self.wierz_zazn.clear();
                if let Some(z) = self.plan_edycji(&ed) {
                    match z {
                        Ok(z) if !z.is_empty() => { self.zmien(z); }
                        Ok(_) => {}
                        Err(e) => self.pokaz(e),
                    }
                }
            }
        }
        ui.ctx().request_repaint();
        true
    }

    /// (#26) Poczatek przeciagania przelotki pod kursorem; sciezki na niej ida za nia.
    pub(super) fn zacznij_przelotke(&mut self, rect: egui::Rect, pos: Pos2) -> bool {
        let u = match self.pod_kursorem(rect, pos) { Some((Wybor::Przelotka(u), _)) => u, _ => return false };
        let p = match &self.plytka { Some(p) => p, None => return false };
        let v = match p.przelotki.iter().find(|v| v.uuid == u) { Some(v) => v.clone(), None => return false };
        let z = p.grubosc / 2.0;
        let (o, d) = self.kamera.promien(Self::ndc(rect, pos), self.aspekt);
        let start = match na_plaszczyznie(o, d, z) { Some((_, q)) => q, None => return false };
        let _ = v;
        self.ed_sciezki = Some(EdSciezki { uuid: u.clone(), uchwyt: Uchwyt::Przelotka, start, przes: [0.0, 0.0], z });
        self.zazn = Some(Wybor::Przelotka(u));
        self.zazn_wiele.clear();
        self.odswiez_podswietlenie();
        true
    }

    fn plan_edycji(&self, ed: &EdSciezki) -> Option<Result<Vec<kicad::Zmiana>, String>> {
        let p = self.plytka.as_ref()?;
        if let Uchwyt::Przelotka = ed.uchwyt {
            let v = p.przelotki.iter().find(|v| v.uuid == ed.uuid)?;
            return Some(kicad::sciezki::przesun_przelotke(p, &ed.uuid, [v.poz[0] + ed.przes[0], v.poz[1] + ed.przes[1]]));
        }
        let s = p.sciezki.iter().find(|s| s.uuid == ed.uuid)?;
        Some(match ed.uchwyt {
            Uchwyt::Wierzcholek(q) => Ok(kicad::sciezki::przesun_wierzcholek(p, &s.warstwa, &s.siec, q, [q[0] + ed.przes[0], q[1] + ed.przes[1]])),
            Uchwyt::Odcinek(ref u) => kicad::sciezki::przesun_odcinek(p, u, ed.przes),
            Uchwyt::Przelotka => return None,
        })
    }

    /// Dwuklik na zaznaczonej sciezce: nowy wierzcholek w miejscu klikniecia.
    pub(super) fn dodaj_wierzcholek_tu(&mut self, rect: egui::Rect, pos: Pos2, uuid: &str) {
        let s = match self.drzewo_zazn().into_iter().find(|s| s.uuid == uuid && s.srodek.is_none()) { Some(s) => s, None => return };
        let p = match &self.plytka { Some(p) => p, None => return };
        let (o, d) = self.kamera.promien(Self::ndc(rect, pos), self.aspekt);
        let q = match na_plaszczyznie(o, d, crate::scena::z_warstwy(p, &s.warstwa)) { Some((_, q)) => q, None => return };
        match kicad::sciezki::dodaj_wierzcholek(p, &s.uuid, q) {
            Ok(z) => { self.zmien(z); }
            Err(e) => self.pokaz(e),
        }
    }

    /// Kolizje (czerwone obwódki sciezek), uchwyty zaznaczonej sciezki i podglad przeciagania.
    pub(super) fn rysuj_edycje_sciezek(&self, painter: &egui::Painter, rect: egui::Rect) {
        let p = match &self.plytka { Some(p) => p, None => return };
        let px_mm = self.kamera.px_na_jedn(self.kamera.odl, rect.height() as f64) as f32;
        let ekran = |q: [f64; 2], z: f64| self.na_ekran(rect, [q[0], -q[1], z]);
        // #21, #33: tylko kawalki w kolizji - czerwona obwodka wokol tego odcinka sciezki (albo przelotki)
        for (u, a, b) in &self.kolizje_zakresy {
            if let Some(s) = p.sciezki.iter().find(|s| &s.uuid == u) {
                let z = crate::scena::z_warstwy(p, &s.warstwa);
                if let (Some(x), Some(y)) = (ekran(*a, z), ekran(*b, z)) {
                    let szer = s.szer as f32 * px_mm + 6.0;
                    // #41: czerwony kawalek lezy na plytce (perspektywa), szerszy od sciezki o 0,15 mm z kazdej strony
                    self.miedz_3d(painter, rect, *a, *b, s.szer + 0.3, z, Color32::from_rgba_unmultiplied(255, 40, 40, 140));
                    let st = Stroke::new(1.5_f32, CZERWONY);
                    painter.circle_stroke(x, szer / 2.0 + 2.0, st);
                    if x.distance(y) > 1.0 { painter.circle_stroke(y, szer / 2.0 + 2.0, st); }
                }
            } else if let Some(v) = p.przelotki.iter().find(|v| &v.uuid == u) {
                if let Some(e) = ekran(v.poz, p.grubosc / 2.0) {
                    painter.circle_stroke(e, v.srednica as f32 * px_mm / 2.0 + 4.0, Stroke::new(2.5_f32, CZERWONY));
                }
            }
        }
        // uchwyty calej zaznaczonej sciezki (#24); zaznaczone wierzcholki zolte
        if let Some(s) = self.drzewo_zazn().into_iter().next() {
            let z = crate::scena::z_warstwy(p, &s.warstwa);
            let wybrane = self.wybrane_wierzcholki();
            for (u, q) in self.uchwyty() {
                if let Some(e) = ekran(q, z) {
                    match u {
                        Uchwyt::Wierzcholek(_) => {
                            let wyb = wybrane.iter().any(|x| kicad::geometria::odl(*x, q) < 1e-4);
                            let r = egui::Rect::from_center_size(e, egui::vec2(if wyb { 11.0 } else { 9.0 }, if wyb { 11.0 } else { 9.0 }));
                            painter.rect_filled(r, 1.0, if wyb { ZOLTY } else { Color32::WHITE });
                            painter.rect_stroke(r, 1.0, Stroke::new(1.5_f32, Color32::BLACK));
                        }
                        Uchwyt::Przelotka => {}
                        Uchwyt::Odcinek(_) => { painter.circle_filled(e, 4.0, Color32::WHITE); painter.circle_stroke(e, 4.0, Stroke::new(1.5_f32, Color32::BLACK)); }
                    }
                }
            }
            // zolta kropka naroznikow i podglad zaokraglenia / fazy
            if let Some((k, e0, _, _)) = self.kropka_naroznikow(rect) {
                let akt = self.ciag_naroz.is_some();
                painter.line_segment([e0, k], Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 215, 0, 170)));
                painter.circle(k, if akt { 7.0 } else { 5.5 }, ZOLTY, Stroke::new(1.0_f32, Color32::from_rgb(40, 44, 54)));
                if let Some(c) = &self.ciag_naroz {
                    let v = c.wartosc;
                    let mut bledy = 0;
                    if v.abs() > 1e-9 {
                        let (zm, bl) = kicad::sciezki::narozniki_razem(p, &s.warstwa, &s.siec, &self.narozniki_do_obrobki(false), v);
                        bledy = bl.len();
                        let st = Stroke::new((s.szer as f32 * px_mm).max(2.0), Color32::from_rgba_unmultiplied(255, 170, 60, 230));
                        for x in &zm {
                            let pk: Vec<[f64; 2]> = match x {
                                kicad::Zmiana::Odcinek { uuid, a, b, .. } => match p.sciezki.iter().find(|s| &s.uuid == uuid) { Some(s) => vec![a.unwrap_or(s.a), b.unwrap_or(s.b)], None => vec![] },
                                kicad::Zmiana::Luk { a, srodek, b, .. } => kicad::geometria::luk_punkty(*a, *srodek, *b, 10.0),
                                kicad::Zmiana::Sciezka { punkty, .. } => punkty.clone(),
                                _ => vec![],
                            };
                            let e: Vec<Pos2> = pk.iter().filter_map(|q| ekran(*q, z)).collect();
                            if e.len() >= 2 { painter.add(egui::Shape::line(e, st)); }
                        }
                    }
                    let t = if v > 0.0 { format!("R {v:.2} mm") } else if v < 0.0 { format!("faza {:.2} mm", -v) } else { "0".into() };
                    let t = if bledy > 0 { format!("{t}  (za duże w {bledy})") } else { t };
                    let poz = k + egui::vec2(14.0, -20.0);
                    let g = painter.layout_no_wrap(t, egui::FontId::proportional(13.0), if bledy > 0 { CZERWONY } else { Color32::WHITE });
                    painter.rect_filled(egui::Rect::from_min_size(poz - egui::vec2(4.0, 2.0), g.size() + egui::vec2(8.0, 4.0)), 3.0, Color32::from_rgba_unmultiplied(20, 22, 28, 220));
                    painter.galley(poz, g, Color32::WHITE);
                }
            }
        }
        // podglad: odcinki po zmianie
        if let Some(ed) = &self.ed_sciezki {
            if let Some(Ok(zm)) = self.plan_edycji(ed) { self.rysuj_podglad_zmian(painter, rect, &zm, true); }
        }
    }

    /// (#33, #37) Podglad zmian miedzi jak po puszczeniu: odcinki, luki, przelotki (z polozeniem, gdy `opis`).
    /// (#41, 2026-12-14) Odcinek miedzi lezacy na plaszczyznie z (mm, uklad KiCada): ksztalt "stadionu"
    /// (okragle konce) rzutowany w perspektywie - jak w widoku 3D, a nie plaski symbol na ekranie.
    pub(super) fn miedz_3d(&self, painter: &egui::Painter, rect: egui::Rect, a: [f64; 2], b: [f64; 2], szer: f64, z: f64, k: Color32) {
        let r = szer / 2.0;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt();
        let (d, n) = if l < 1e-9 { ([1.0, 0.0], [0.0, 1.0]) } else { ([dx / l, dy / l], [-dy / l, dx / l]) };
        let mut pk = vec![];
        let kroki = 10;
        for i in 0..=kroki {
            let f = std::f64::consts::PI * i as f64 / kroki as f64;
            let (c, s) = (f.cos(), f.sin());
            pk.push([b[0] + r * (n[0] * c + d[0] * s), b[1] + r * (n[1] * c + d[1] * s)]);
        }
        for i in 0..=kroki {
            let f = std::f64::consts::PI * i as f64 / kroki as f64;
            let (c, s) = (f.cos(), f.sin());
            pk.push([a[0] - r * (n[0] * c + d[0] * s), a[1] - r * (n[1] * c + d[1] * s)]);
        }
        let e: Option<Vec<Pos2>> = pk.iter().map(|q| self.na_ekran(rect, [q[0], -q[1], z])).collect();
        if let Some(e) = e { painter.add(egui::Shape::convex_polygon(e, k, Stroke::NONE)); }
    }

    /// (#41) Kolo na plaszczyznie z w perspektywie (elipsa na ekranie).
    fn kolo_3d(&self, painter: &egui::Painter, rect: egui::Rect, c: [f64; 2], r: f64, z: f64, k: Color32) {
        let e: Option<Vec<Pos2>> = (0..32).map(|i| {
            let f = std::f64::consts::TAU * i as f64 / 32.0;
            self.na_ekran(rect, [c[0] + r * f.cos(), -(c[1] + r * f.sin()), z])
        }).collect();
        if let Some(e) = e { painter.add(egui::Shape::convex_polygon(e, k, Stroke::NONE)); }
    }

    /// (#41) Przelotka w perspektywie: pierscien na drugiej stronie (przygaszony), otwor przez plytke,
    /// pierscien na stronie od kamery. Prosba uzytkownika: "aksonometria otworu, a nie symbol z widoku z gory".
    pub(super) fn przelotka_3d(&self, painter: &egui::Painter, rect: egui::Rect, poz: [f64; 2], srednica: f64, otwor: f64) {
        let t = self.plytka.as_ref().map(|p| p.grubosc).unwrap_or(1.6) / 2.0 + 0.02;
        let (blizej, dalej) = if self.kamera.oko()[2] >= 0.0 { (t, -t) } else { (-t, t) };
        let miedz = Color32::from_rgb(215, 180, 90);
        self.kolo_3d(painter, rect, poz, srednica / 2.0, dalej, Color32::from_rgb(150, 125, 60));
        // walec przez plytke: obwiednia obu pierscieni (rzut walca jest wypukly) - jak lufa przelotki w widoku 3D
        let pk: Vec<Pos2> = [dalej, blizej].iter().flat_map(|z| (0..32).filter_map(move |i| {
            let f = std::f64::consts::TAU * i as f64 / 32.0;
            Some([poz[0] + otwor / 2.0 * 1.15 * f.cos(), -(poz[1] + otwor / 2.0 * 1.15 * f.sin()), *z])
        })).filter_map(|q| self.na_ekran(rect, q)).collect();
        let h = otoczka(pk);
        if h.len() >= 3 { painter.add(egui::Shape::convex_polygon(h, Color32::from_rgb(170, 140, 70), Stroke::new(1.0_f32, Color32::from_rgb(110, 90, 45)))); }
        self.kolo_3d(painter, rect, poz, srednica / 2.0, blizej, miedz);
        // otwor: ciemny wylot od strony kamery i miedziana scianka widoczna w glebi
        self.kolo_3d(painter, rect, poz, otwor / 2.0, blizej, Color32::from_rgb(25, 25, 28));
        let e: Option<Vec<Pos2>> = (0..32).map(|i| {
            let f = std::f64::consts::TAU * i as f64 / 32.0;
            self.na_ekran(rect, [poz[0] + otwor / 2.0 * f.cos(), -(poz[1] + otwor / 2.0 * f.sin()), dalej])
        }).collect();
        if let Some(e) = e { painter.add(egui::Shape::closed_line(e, Stroke::new(1.0_f32, Color32::from_rgb(120, 100, 50)))); }
    }

    pub(super) fn rysuj_podglad_zmian(&self, painter: &egui::Painter, rect: egui::Rect, zm: &[kicad::Zmiana], opis: bool) {
        let p = match &self.plytka { Some(p) => p, None => return };
        let ekran = |q: [f64; 2], z: f64| self.na_ekran(rect, [q[0], -q[1], z]);
        {
            {
                for z in zm {
                    if let kicad::Zmiana::Luk { warstwa, szer, a, srodek, b, .. } = z {
                        let zz = crate::scena::z_warstwy(p, warstwa);
                        let pk = kicad::geometria::luk_punkty(*a, *srodek, *b, 10.0);
                        for w in pk.windows(2) { self.miedz_3d(painter, rect, w[0], w[1], *szer, zz, kolor_podgladu(warstwa)); }
                    }
                    if let kicad::Zmiana::Odcinek { uuid, a, b, .. } = z {
                        if let Some(s) = p.sciezki.iter().find(|s| &s.uuid == uuid) {
                            let zz = crate::scena::z_warstwy(p, &s.warstwa);
                            self.miedz_3d(painter, rect, a.unwrap_or(s.a), b.unwrap_or(s.b), s.szer, zz, kolor_podgladu(&s.warstwa));
                        }
                    }
                }
                // przelotka na wierzchu ścieżek, jak w KiCadzie
                for z in zm {
                    if let kicad::Zmiana::PrzesunPrzelotke { uuid, poz } = z {
                        if let (Some(v), Some(e)) = (p.przelotki.iter().find(|v| &v.uuid == uuid), ekran(*poz, p.grubosc / 2.0)) {
                            self.przelotka_3d(painter, rect, *poz, v.srednica, v.otwor);
                            if opis { painter.text(e + egui::vec2(12.0, -12.0), egui::Align2::LEFT_BOTTOM, format!("x={:.2} y={:.2}", poz[0], poz[1]), egui::FontId::proportional(13.0), Color32::WHITE); }
                        }
                    }
                }
            }
        }
    }

    /// Panel zaznaczonej sciezki (#24: cala sciezka): szerokosc, wierzcholki (zaokraglij/fazuj/usun), uproszczenie.
    pub(super) fn panel_sciezki(&mut self, ui: &mut egui::Ui, s: &kicad::Sciezka) {
        let p = match self.plytka.clone() { Some(p) => p, None => return };
        let d = self.drzewo_zazn();
        let uuidy: Vec<String> = d.iter().map(|x| x.uuid.clone()).collect();
        let mut zmiany: Option<Vec<kicad::Zmiana>> = None;
        for (_, opis, _) in self.kolizje.iter().filter(|k| uuidy.contains(&k.0)).take(5) {
            ui.label(RichText::new(opis).color(CZERWONY).small());
        }
        // (#27) szerokosc graficznie: klikalne wzory linii, aktualna podswietlona; klik = cala sciezka
        let teraz = s.szer;
        let mut nowa = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for w in SZEROKOSCI {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(46.0, 34.0), egui::Sense::click());
                let akt = (w - teraz).abs() < 1e-6;
                let tlo = if akt { Color32::from_rgb(70, 90, 140) } else if resp.hovered() { Color32::from_rgb(60, 64, 74) } else { Color32::from_rgb(40, 43, 50) };
                let pt = ui.painter();
                pt.rect_filled(r, 3.0, tlo);
                // grubosc kreski rosnie z szerokoscia (1 mm = 14 px), zeby bylo widac roznice
                let gr = (w as f32 * 14.0).clamp(1.0, 14.0);
                let y = r.top() + 12.0;
                pt.line_segment([egui::pos2(r.left() + 6.0, y), egui::pos2(r.right() - 6.0, y)], Stroke::new(gr, Color32::from_rgb(230, 110, 90)));
                pt.text(egui::pos2(r.center().x, r.bottom() - 2.0), egui::Align2::CENTER_BOTTOM, format!("{w}"), egui::FontId::proportional(11.0), Color32::WHITE);
                if resp.on_hover_text(format!("szerokość {w} mm - cała ścieżka")).clicked() && !akt { nowa = Some(w); }
            }
        });
        ui.horizontal(|ui| {
            ui.label("inna szerokość");
            ui.add(egui::DragValue::new(&mut self.szer_sciezki).speed(0.01).range(0.05..=5.0).suffix(" mm"));
            if ui.button("Ustaw").on_hover_text("cała ścieżka").clicked() { nowa = Some(self.szer_sciezki); }
        });
        if let Some(w) = nowa {
            self.szer_sciezki = w;
            zmiany = Some(uuidy.iter().map(|u| kicad::Zmiana::Odcinek { uuid: u.clone(), a: None, b: None, szer: Some(w) }).collect());
        }
        let wybrane = self.wybrane_wierzcholki();
        let narozniki = kicad::sciezki::narozniki_drzewa(&p, &uuidy);
        ui.horizontal(|ui| {
            ui.label(format!("wierzchołki: zaznaczone {}", wybrane.len()));
            if ui.small_button("wszystkie narożniki").clicked() { self.wierz_zazn = narozniki.clone(); }
            if !wybrane.is_empty() && ui.small_button("odznacz").clicked() { self.wierz_zazn.clear(); }
        });
        let mut obrob = None;
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut self.wartosc_naroznika).speed(0.02).range(0.01..=20.0).suffix(" mm"));
            let gdzie = if wybrane.is_empty() { "wszystkie narożniki" } else { "zaznaczone narożniki" };
            if ui.add_enabled(!narozniki.is_empty(), egui::Button::new("Zaokrąglij")).on_hover_text(gdzie).clicked() { obrob = Some(self.wartosc_naroznika); }
            if ui.add_enabled(!narozniki.is_empty(), egui::Button::new("Fazuj")).on_hover_text(gdzie).clicked() { obrob = Some(-self.wartosc_naroznika); }
        });
        let mut usun = None;
        ui.horizontal(|ui| {
            if ui.add_enabled(!wybrane.is_empty(), egui::Button::new(format!("Usuń wierzchołki ({})", wybrane.len()))).on_hover_text("Delete - sąsiednie odcinki łączą się w jeden").clicked() { usun = Some(wybrane.clone()); }
            let w_linii = kicad::sciezki::wierzcholki_w_linii(&p, &uuidy);
            if ui.add_enabled(!w_linii.is_empty(), egui::Button::new("Uprość")).on_hover_text("scala odcinki leżące w jednej linii").clicked() { usun = Some(w_linii); }
            if s.srodek.is_none() && ui.button("Dodaj wierzchołek").on_hover_text("w środku klikniętego odcinka; albo dwuklik na ścieżce").clicked() {
                zmiany = kicad::sciezki::dodaj_wierzcholek(&p, &s.uuid, [(s.a[0] + s.b[0]) / 2.0, (s.a[1] + s.b[1]) / 2.0]).map_err(|e| self.pokaz(e)).ok();
            }
        });
        ui.label(RichText::new("Kwadrat: przeciągnij = przesuń, klik = zaznacz. Kółko = przesuń odcinek. Żółta kropka: od narożnika = zaokrąglenie, do środka = faza (Shift drobniej)").small().weak());
        if let Some(z) = zmiany { if !z.is_empty() && self.zmien(z) { self.wierz_zazn.clear(); } }
        if let Some(v) = obrob { self.obrob_narozniki(v, true); }
        if let Some(w) = usun { self.usun_wierzcholki(w); }
    }

    /// Lista kolizji sciezek (#21) - klik zaznacza sciezke i pokazuje miejsce.
    pub(super) fn panel_kolizji(&mut self, ui: &mut egui::Ui) {
        if self.kolizje.is_empty() { return; }
        let mut wybor = None;
        egui::CollapsingHeader::new(RichText::new(format!("Kolizje ścieżek: {}", self.kolizyjne.len())).color(CZERWONY).strong()).default_open(false).show(ui, |ui| {
            for (u, opis, q) in self.kolizje.iter().take(200) {
                if ui.selectable_label(self.zazn == Some(Wybor::Sciezka(u.clone())), RichText::new(opis).small()).clicked() { wybor = Some((u.clone(), *q)); }
            }
        });
        if let Some((u, q)) = wybor {
            let jest_sciezka = self.plytka.as_ref().map(|p| p.sciezki.iter().any(|s| s.uuid == u)).unwrap_or(false);
            self.zazn = Some(if jest_sciezka { Wybor::Sciezka(u) } else { Wybor::Przelotka(u) });
            self.zazn_wiele.clear();
            self.kamera.cel = [q[0], -q[1], 0.0];
            self.kamera.odl = self.kamera.odl.min(25.0);
            self.odswiez_podswietlenie();
        }
    }
}

#[cfg(test)]
mod testy_siatki {
    use super::{otoczka, przyciagnij};
    use super::egui::pos2;

    #[test]
    fn otoczka_kwadratu_bez_srodka() {
        // (#41) punkt w srodku odpada, zostaja 4 rogi
        let h = otoczka(vec![pos2(0.0, 0.0), pos2(2.0, 0.0), pos2(1.0, 1.0), pos2(2.0, 2.0), pos2(0.0, 2.0)]);
        assert_eq!(h.len(), 4, "{h:?}");
        assert!(!h.contains(&pos2(1.0, 1.0)));
    }

    #[test]
    fn siatka_w_milimetrach() {
        // czesc w 1.03 przesunieta o ok. 0.5 laduje w 1.6 (oczko 0.2); os bez ruchu zostaje
        let d = przyciagnij(Some([1.03, 2.0]), [0.52, 0.0], 0.2);
        assert!((1.03 + d[0] - 1.6).abs() < 1e-9 && d[1] == 0.0, "{d:?}");
        // bez punktu odniesienia: wielokrotnosc oczka
        assert_eq!(przyciagnij(None, [0.33, -0.29], 0.2), [0.4, -0.2]);
    }
}

//! (#63, 2026-12-16) Propozycja agenta z okna: co zmienil, zaznaczone na plytce, i przyciski Zatwierdz / Odrzuc.
//! Prosba uzytkownika: widziec zmiane agenta na probe, zanim zostanie na plytce. Zapis i powrot: `praca::pliki::propozycja_*`.
use super::*;
use egui::{Color32, RichText, Shape, Stroke, Vec2};

const NOWE: Color32 = Color32::from_rgb(80, 230, 120);
const DAWNE: Color32 = Color32::from_rgb(225, 225, 225);

pub(crate) struct Propozycja { przed: Plytka, r: kicad::roznice::Roznice }

impl App {
    /// Po kazdym wczytaniu plytki: czy czeka propozycja agenta i czym sie rozni od plytki sprzed niej.
    pub(super) fn odswiez_propozycje(&mut self) {
        self.propozycja = match (&self.sciezka, &self.plytka) {
            (Some(s), Some(p)) => praca::pliki::propozycja_baza(s).and_then(|t| Plytka::z_tekstu(&t).ok())
                .map(|przed| { let r = kicad::roznice::roznice(&przed, p); Propozycja { przed, r } }),
            _ => None,
        };
    }

    /// Przyciski nad polem wiadomosci; tylko gdy propozycja czeka, a agent skonczyl.
    pub(super) fn panel_propozycji(&mut self, ui: &mut egui::Ui) {
        let opis = match &self.propozycja { Some(p) => p.r.opis(), None => return };
        let (mut tak, mut nie) = (false, false);
        ui.label(RichText::new("Propozycja agenta").strong().color(NOWE));
        ui.label(opis);
        ui.horizontal(|ui| {
            let w = Vec2::new((ui.available_width() - ui.spacing().item_spacing.x) / 2.0, 28.0);
            tak = ui.add(egui::Button::new(RichText::new("Zatwierdź").strong().color(Color32::from_rgb(10, 40, 20))).fill(NOWE).min_size(w))
                .on_hover_text("zmiany zostają na płytce (Ctrl+Z cofa je wszystkie naraz)").clicked();
            nie = ui.add(egui::Button::new(RichText::new("Odrzuć").strong()).min_size(w))
                .on_hover_text("płytka wraca do stanu sprzed pracy agenta (Ctrl+Y przywraca propozycję)").clicked();
        });
        ui.add_space(4.0);
        let s = match (&self.sciezka, tak || nie) { (Some(s), true) => s.clone(), _ => return };
        let w = if tak { praca::pliki::propozycja_zatwierdz(&s) } else { praca::pliki::propozycja_odrzuc(&s) };
        match w {
            Ok(()) => {
                let t = if tak { "Propozycja zatwierdzona" } else { "Propozycja odrzucona" };
                let mut a = self.agent.lock().unwrap_or_else(|e| e.into_inner());
                a.dziennik.push(format!("Ty: {t}"));
                if nie { a.odrzucona = true; }
                drop(a);
                self.wczytaj_plytke();
                self.pokaz(t);
            }
            Err(e) => self.pokaz(e),
        }
    }

    /// Biala przerywana = jak bylo (dawne miejsce czesci, usuniete i zmienione sciezki), zielone = jak jest teraz.
    /// Czerwony dla usunietych odpadl w probie: zlewal sie z miedzia F.Cu, ktora w kolorach KiCada tez jest czerwona.
    pub(super) fn rysuj_propozycje(&self, painter: &egui::Painter, rect: egui::Rect) {
        // obraz dla agenta (widok bez paneli) zostaje czysty
        if self.opcje.zrzut.is_some() && !self.opcje.panele { return; }
        let (pr, p) = match (&self.propozycja, &self.plytka) { (Some(a), Some(b)) => (a, b), _ => return };
        let t = p.grubosc / 2.0 + 0.05;
        let obrys = |c: &kicad::Czesc| -> Option<Vec<egui::Pos2>> {
            let [x0, y0, x1, y1] = c.korpus;
            let z = if c.spod { -t } else { t };
            [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]].iter()
                .map(|q| { let s = kicad::geometria::obroc(*q, c.kat); self.na_ekran(rect, [c.poz[0] + s[0], -(c.poz[1] + s[1]), z]) }).collect()
        };
        for o in &pr.r.czesci {
            let (a, b) = match (pr.przed.czesc(o), p.czesc(o)) { (Some(a), Some(b)) => (a, b), _ => continue };
            if let Some(w) = obrys(a) { painter.extend(Shape::dashed_line(&w, Stroke::new(1.5_f32, DAWNE), 5.0, 4.0)); }
            if let Some(w) = obrys(b) { painter.add(Shape::line(w, Stroke::new(2.0_f32, NOWE))); }
            let sr = |c: &kicad::Czesc| self.na_ekran(rect, [c.poz[0], -c.poz[1], if c.spod { -t } else { t }]);
            if let (Some(x), Some(y)) = (sr(a), sr(b)) { if x.distance(y) > 4.0 { painter.arrow(x, y - x, Stroke::new(1.5_f32, NOWE)); } }
        }
        let miedz = |q: &Plytka, uuidy: &[String], dawne: bool| {
            let u: std::collections::HashSet<&str> = uuidy.iter().map(|s| s.as_str()).collect();
            if u.is_empty() { return; }
            for s in q.sciezki.iter().filter(|s| u.contains(s.uuid.as_str())) {
                let z = crate::scena::z_warstwy(q, &s.warstwa);
                // luk: przez punkt srodkowy wystarczy do pokazania miejsca
                let pk: Option<Vec<egui::Pos2>> = std::iter::once(s.a).chain(s.srodek).chain(std::iter::once(s.b)).map(|e| self.na_ekran(rect, [e[0], -e[1], z])).collect();
                let pk = match pk { Some(pk) => pk, None => continue };
                // ciemny podklad, zeby bylo widac na kazdej miedzi
                painter.add(Shape::line(pk.clone(), Stroke::new(4.5_f32, Color32::from_black_alpha(200))));
                if dawne { painter.extend(Shape::dashed_line(&pk, Stroke::new(2.5_f32, DAWNE), 5.0, 4.0)); } else { painter.add(Shape::line(pk, Stroke::new(2.5_f32, NOWE))); }
            }
            for v in q.przelotki.iter().filter(|v| u.contains(v.uuid.as_str())) {
                let z = if self.kamera.oko()[2] >= 0.0 { t } else { -t };
                if let (Some(a), Some(b)) = (self.na_ekran(rect, [v.poz[0], -v.poz[1], z]), self.na_ekran(rect, [v.poz[0] + v.srednica / 2.0, -v.poz[1], z])) {
                    painter.circle_stroke(a, a.distance(b).max(4.0), Stroke::new(2.0_f32, if dawne { DAWNE } else { NOWE }));
                }
            }
        };
        miedz(&pr.przed, &pr.r.usuniete, true);
        miedz(&pr.przed, &pr.r.zmienione, true);
        miedz(p, &pr.r.zmienione, false);
        miedz(p, &pr.r.nowe, false);
    }
}

//! (2026-12-14, #46 #49 #50 #51 #53 #55 #56 #57) Wygody okna: N = nastepne brakujace polaczenie, PgUp/PgDn = warstwa,
//! Ctrl+F = szukaj, dymek pod kursorem, M = pomiar, R/F/Delete na cale zaznaczenie, F1 = sciaga klawiszy.
//! Logika (co wybrac, gdzie przyciagnac) jest w `crate::wygody` z testami; tu tylko okno.
use super::*;
use crate::wskazywanie::na_plaszczyznie;
use crate::wygody::{self, Trafienie};
use egui::{Color32, FontId, Pos2, RichText, Stroke};

/// (#56) Pomiar: pierwszy punkt (z opisem padu, gdy przyciagniety) i drugi po kliknieciu.
#[derive(Clone, Default)]
pub(crate) struct Pomiar {
    pub a: Option<([f64; 2], Option<String>)>,
    pub b: Option<([f64; 2], Option<String>)>,
}

/// Klawisze do sciagi (F1) - jedno miejsce, zeby sciaga i podpowiedzi nie rozjechaly sie z kodem.
pub(crate) const KLAWISZE: &[(&str, &str)] = &[
    ("lewy klik", "zaznacz (część, pad, ścieżkę, przelotkę, brakujące połączenie)"),
    ("Ctrl/Shift + klik", "dodaj albo zdejmij z zaznaczenia"),
    ("klik w krawędź płytki", "zmiana kształtu i wielkości: ciągnij kółka i kwadraty; klik obok = koniec"),
    ("Ctrl + narożnik płytki", "ciągnij = promień zaokrąglenia (Ctrl+Shift = wszystkie narożniki)"),
    ("lewy po pustym", "ramka: w prawo = całe w środku, w lewo = też przecięte"),
    ("środkowy", "przesuwanie widoku; dwuklik = cała płytka albo wyśrodkuj zaznaczenie"),
    ("prawy / Shift+środkowy", "obrót widoku"),
    ("kółko", "przybliżenie do kursora"),
    ("Home", "cała płytka"),
    ("Esc", "odznacz / przerwij rysowanie albo pomiar"),
    ("strzałki", "przesuń zaznaczenie o oczko siatki (Shift = 10)"),
    ("R / Shift+R", "obrót zaznaczonych części o 90 stopni"),
    ("F", "zaznaczone części na drugą stronę"),
    ("H", "ukryj zaznaczoną część"),
    ("Delete", "usuń zaznaczone ścieżki, przelotki albo wierzchołki"),
    ("T", "rysuj ścieżkę (klik w pad, Enter/dwuklik = koniec)"),
    ("V (w trakcie ścieżki)", "przelotka i zmiana warstwy F/B"),
    ("PgUp / PgDn", "warstwa robocza; w trakcie ścieżki przelotka na tę warstwę"),
    ("Backspace (ścieżka)", "cofnij ostatni punkt"),
    ("N", "następne brakujące połączenie (najbliższe)"),
    ("M", "pomiar odległości (przyciąga do środka padu)"),
    ("Ctrl+F", "szukaj części albo sieci"),
    ("Ctrl+Z", "cofnij"),
    ("Ctrl+Y / Ctrl+Shift+Z", "ponów cofniętą zmianę"),
    ("F1", "ta ściąga"),
];

impl App {
    /// Kamera plynnie na punkt KiCada (wysrodkowanie jak #30); `odl` = nowe oddalenie albo bez zmian.
    pub(super) fn wysrodkuj_na(&mut self, q: [f64; 2], z: f64, odl: Option<f64>) {
        let k = &self.kamera;
        let a = [k.yaw, k.pitch, k.cel[0], k.cel[1], k.cel[2], k.odl];
        let mut b = a;
        b[2] = q[0]; b[3] = -q[1]; b[4] = z;
        if let Some(o) = odl { b[5] = o; }
        self.anim = Some((a, b, Instant::now()));
    }

    /// (#49) N: najblizsze brakujace polaczenie od srodka widoku (albo od zaznaczonego), zaznaczone i wysrodkowane.
    pub(super) fn nastepny_brak(&mut self) {
        let teraz = match &self.zazn { Some(Wybor::Brak(i)) => Some(*i), _ => None };
        let od = match teraz.and_then(|i| self.braki.get(i)) {
            Some(b) => [(b.a.poz[0] + b.b.poz[0]) / 2.0, (b.a.poz[1] + b.b.poz[1]) / 2.0],
            None => [self.kamera.cel[0], -self.kamera.cel[1]],
        };
        let i = match wygody::najblizszy_brak(&self.braki, od, teraz) { Some(i) => i, None => { self.pokaz("Wszystko połączone"); return; } };
        let b = self.braki[i].clone();
        self.zazn = Some(Wybor::Brak(i));
        self.zazn_wiele.clear();
        self.odswiez_podswietlenie();
        let t = self.plytka.as_ref().map(|p| p.grubosc / 2.0).unwrap_or(0.8);
        // oddalenie: polaczenie wypelnia ok. polowe widoku, ale nie blizej niz 12 mm (widac sasiednie czesci) i nie dalej niz teraz
        let odl = (b.dlugosc * 2.5).max(12.0).min(self.kamera.odl.max(12.0));
        self.wysrodkuj_na([(b.a.poz[0] + b.b.poz[0]) / 2.0, (b.a.poz[1] + b.b.poz[1]) / 2.0], t, Some(odl));
        self.pokaz(format!("{}: {} - {} ({:.2} mm), zostało {}", b.siec, b.a.opis, b.b.opis, b.dlugosc, self.braki.len()));
    }

    /// (#51) PgUp/PgDn: warstwa robocza. W trakcie rysowania sciezki - przelotka i dalej na nowej warstwie (jak KiCad).
    pub(super) fn zmien_warstwe(&mut self, krok: i32) {
        let miedz = self.plytka.as_ref().map(|p| p.miedz.clone()).unwrap_or_default();
        let w = match wygody::kolejna_warstwa(&miedz, &self.warstwa_robocza, krok) { Some(w) => w, None => return };
        let w_trakcie = self.trasa.as_ref().map(|t| !t.punkty.is_empty()).unwrap_or(false);
        if w_trakcie { self.trasa_przelotka_na(Some(w.clone())); }
        else if let Some(t) = &mut self.trasa { t.warstwa = w.clone(); }
        self.warstwa_robocza = w.clone();
        self.pokaz(format!("Warstwa robocza: {w}"));
    }

    /// Czesci w zaznaczeniu (czesc albo jej pad).
    fn czesci_zaznaczone(&self) -> Vec<String> {
        let mut o: Vec<String> = vec![];
        for w in self.zazn_wiele.iter().chain(self.zazn.iter()) {
            if let Wybor::Czesc(oz) | Wybor::Pad(oz, _) = w { if !o.contains(oz) { o.push(oz.clone()); } }
        }
        o
    }

    /// (#46) R: obrot wszystkich zaznaczonych czesci (jedna = w miejscu, kilka = wokol wspolnego srodka).
    pub(super) fn obroc_zaznaczone(&mut self, kat: f64) {
        let cz = self.czesci_zaznaczone();
        if cz.len() <= 1 && matches!(self.zazn, Some(Wybor::Czesc(_))) { self.obroc_zaznaczona(kat); return; }
        let (z, zabl) = match &self.plytka { Some(p) => wygody::obroc_czesci(p, &cz, kat), None => return };
        if !z.is_empty() { self.zmien(z); }
        if !zabl.is_empty() { self.pokaz(format!("Zablokowane w KiCadzie, nie obrócone: {}", zabl.join(", "))); }
    }

    /// (#46) F: wszystkie zaznaczone czesci na druga strone.
    pub(super) fn odwroc_zaznaczone(&mut self) {
        let cz = self.czesci_zaznaczone();
        if cz.len() <= 1 && matches!(self.zazn, Some(Wybor::Czesc(_))) { self.odwroc_zaznaczona(); return; }
        let (z, zabl) = match &self.plytka { Some(p) => wygody::odwroc_czesci(p, &cz), None => return };
        let n = z.len();
        if !z.is_empty() && self.zmien(z) { self.pokaz(format!("{n} części na drugą stronę")); }
        if !zabl.is_empty() { self.pokaz(format!("Zablokowane w KiCadzie, bez zmian: {}", zabl.join(", "))); }
    }

    /// (#46) Delete przy kilku zaznaczonych: cale sciezki (drzewa) i przelotki. Czesci nie - usuwa sie je w schemacie,
    /// inaczej KiCad przy "Aktualizuj PCB" dolozylby je z powrotem.
    pub(super) fn usun_wiele(&mut self) -> bool {
        if self.zazn_wiele.is_empty() { return false; }
        let p = match &self.plytka { Some(p) => p, None => return true };
        let mut uuid: Vec<String> = vec![];
        let mut czesci = 0;
        for w in self.zazn_wiele.iter().chain(self.zazn.iter()) {
            match w {
                Wybor::Sciezka(u) => for x in kicad::sciezki::drzewo(p, u) { if !uuid.contains(&x) { uuid.push(x); } },
                Wybor::Przelotka(u) => if !uuid.contains(u) { uuid.push(u.clone()) },
                Wybor::Czesc(_) | Wybor::Pad(..) => czesci += 1,
                _ => {}
            }
        }
        if !uuid.is_empty() {
            let n = uuid.len();
            if self.zmien(uuid.into_iter().map(|u| kicad::Zmiana::Usun { uuid: u }).collect()) {
                self.zazn = None; self.zazn_wiele.clear(); self.odswiez_podswietlenie();
                self.pokaz(format!("Usunięto {n} elementów miedzi"));
            }
        }
        if czesci > 0 { self.pokaz("Części usuwa się w schemacie KiCada (inaczej wrócą przy aktualizacji płytki)"); }
        true
    }

    /// (#53) Okienko szukania (Ctrl+F): czesci i sieci, Enter = pierwsze trafienie.
    pub(super) fn okno_szukaj(&mut self, ctx: &egui::Context) {
        if !self.szukaj_otwarte { return; }
        let p = match &self.plytka { Some(p) => p.clone(), None => return };
        let mut wybor = None;
        let mut zamknij = false;
        egui::Window::new("Szukaj").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_TOP, [0.0, 50.0]).show(ctx, |ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.szukaj_tekst).hint_text("część, wartość albo sieć (np. U3, 100nF, GPIO5)").desired_width(360.0));
            if self.szukaj_fokus { r.request_focus(); self.szukaj_fokus = false; }
            let wyn = wygody::szukaj(&p, self.schemat.as_ref(), &self.szukaj_tekst, 30);
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) { zamknij = true; }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { wybor = wyn.first().cloned(); }
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for t in &wyn {
                    let napis = match t {
                        Trafienie::Czesc { oznaczenie, opis } => RichText::new(format!("{oznaczenie}   {opis}")),
                        Trafienie::Siec { nazwa, padow, .. } => RichText::new(format!("sieć {nazwa}   ({padow} padów)")).color(Color32::from_rgb(120, 210, 255)),
                    };
                    if ui.selectable_label(false, napis).clicked() { wybor = Some(t.clone()); }
                }
                if wyn.is_empty() && !self.szukaj_tekst.trim().is_empty() { ui.label(RichText::new("nic nie znaleziono").weak()); }
            });
        });
        if let Some(t) = wybor { self.wybierz_trafienie(&t); zamknij = true; }
        if zamknij { self.szukaj_otwarte = false; }
    }

    fn wybierz_trafienie(&mut self, t: &Trafienie) {
        let p = match &self.plytka { Some(p) => p.clone(), None => return };
        let th = p.grubosc / 2.0;
        let (w, q, z) = match t {
            Trafienie::Czesc { oznaczenie, .. } => {
                let c = match p.czesc(oznaczenie) { Some(c) => c, None => return };
                // ukryta czesc albo strona - pokazujemy, bo uzytkownik jej wlasnie szuka
                if !self.widok.widoczna(oznaczenie) { self.widok.przelacz(oznaczenie); }
                if c.spod { self.widok.czesci_spod = true; } else { self.widok.czesci_gora = true; }
                self.zapisz_widok();
                (Wybor::Czesc(oznaczenie.clone()), c.poz, if c.spod { -th } else { th })
            }
            Trafienie::Siec { pad, nazwa, .. } => {
                let d = match p.czesc(&pad.0).and_then(|c| c.pady.iter().find(|x| x.numer == pad.1)) { Some(d) => d, None => return };
                self.pokaz(format!("Sieć {nazwa}: wszystkie jej pady turkusowe"));
                (Wybor::Pad(pad.0.clone(), pad.1.clone()), d.poz, th)
            }
        };
        self.zazn = Some(w);
        self.zazn_wiele.clear();
        self.odswiez_podswietlenie();
        // znaleziona rzecz z okolica (ok. 20 mm), niezaleznie od tego, jak blisko bylo wczesniej
        let odl = 20.0;
        self.wysrodkuj_na(q, z, Some(odl));
    }

    /// (#56) Klik w trybie pomiaru: pierwszy punkt, drugi punkt, trzeci zaczyna nowy pomiar.
    pub(super) fn pomiar_klik(&mut self, rect: egui::Rect, pos: Pos2) {
        let q = match self.punkt_na_plytce(rect, pos) { Some(q) => q, None => return };
        let pm = self.pomiar.get_or_insert_with(Default::default);
        if pm.a.is_none() || pm.b.is_some() { pm.a = Some(q); pm.b = None; } else { pm.b = Some(q); }
    }

    /// Punkt KiCada pod kursorem na widocznej powierzchni plytki, przyciagniety do padu/przelotki (#56).
    fn punkt_na_plytce(&self, rect: egui::Rect, pos: Pos2) -> Option<([f64; 2], Option<String>)> {
        let p = self.plytka.as_ref()?;
        let spod = self.kamera.oko()[2] < 0.0;
        let z = if spod { -p.grubosc / 2.0 } else { p.grubosc / 2.0 };
        let (o, d) = self.kamera.promien(Self::ndc(rect, pos), self.aspekt);
        let (_, q) = na_plaszczyznie(o, d, z)?;
        Some(wygody::przyciagnij_pomiar(p, q, spod))
    }

    pub(super) fn pomiar_nakladka(&self, painter: &egui::Painter, rect: egui::Rect, kursor: Option<Pos2>) {
        let pm = match &self.pomiar { Some(p) => p, None => return };
        let p = match &self.plytka { Some(p) => p, None => return };
        let z = if self.kamera.oko()[2] < 0.0 { -p.grubosc / 2.0 } else { p.grubosc / 2.0 };
        let k = Color32::from_rgb(255, 235, 90);
        let tekst = |painter: &egui::Painter, at: Pos2, t: String| {
            let g = painter.layout_no_wrap(t, FontId::monospace(13.0), k);
            let r = egui::Rect::from_min_size(at + egui::vec2(14.0, -24.0), g.size()).expand(4.0);
            painter.rect_filled(r, 3.0, Color32::from_black_alpha(200));
            painter.galley(r.min + egui::vec2(4.0, 4.0), g, k);
        };
        let a = match pm.a.clone() { Some(a) => a, None => {
            if let Some(c) = kursor { tekst(painter, c, "Pomiar: kliknij pierwszy punkt (Esc = koniec)".into()); }
            return;
        } };
        // drugi punkt: klikniety albo za kursorem (na zywo)
        let b = pm.b.clone().or_else(|| kursor.and_then(|c| self.punkt_na_plytce(rect, c)));
        let ea = self.na_ekran(rect, [a.0[0], -a.0[1], z]);
        if let Some(ea) = ea { painter.circle_stroke(ea, 4.0, Stroke::new(2.0_f32, k)); }
        if let (Some(ea), Some(b)) = (ea, b) {
            if let Some(eb) = self.na_ekran(rect, [b.0[0], -b.0[1], z]) {
                painter.line_segment([ea, eb], Stroke::new(2.0_f32, k));
                painter.circle_stroke(eb, 4.0, Stroke::new(2.0_f32, k));
                let (dx, dy) = (b.0[0] - a.0[0], b.0[1] - a.0[1]);
                let opis = |x: &Option<String>| x.clone().map(|s| format!("{s} ")).unwrap_or_default();
                let skad = if a.1.is_some() || b.1.is_some() { format!("\n{}-> {}", opis(&a.1), opis(&b.1)) } else { String::new() };
                tekst(painter, eb, format!("{:.3} mm\ndx {:.3}  dy {:.3}{skad}", (dx * dx + dy * dy).sqrt(), dx, dy));
            }
        }
    }

    /// (#55) Dymek: co jest pod nieruchomym kursorem - bez klikania (sieć, nazwa nozki, szerokosc).
    pub(super) fn dymek(&mut self, painter: &egui::Painter, rect: egui::Rect, kursor: Option<Pos2>, ruch: bool) {
        let c = match kursor { Some(c) if !ruch && self.trasa.is_none() && self.pomiar.is_none() && self.przeciaganie.is_none() => c, _ => { self.dymek_od = None; return; } };
        match self.dymek_od {
            Some((p, _)) if p.distance(c) < 2.0 => {}
            _ => { self.dymek_od = Some((c, Instant::now())); }
        }
        let t0 = self.dymek_od.map(|x| x.1).unwrap_or_else(Instant::now);
        if t0.elapsed() < Duration::from_millis(450) { painter.ctx().request_repaint_after(Duration::from_millis(460)); return; }
        let p = match &self.plytka { Some(p) => p, None => return };
        let w = self.pod_kursorem(rect, c).map(|x| x.0);
        let t = match &w {
            Some(Wybor::Pad(oz, nr)) => {
                let d = p.czesc(oz).and_then(|x| x.pady.iter().find(|d| &d.numer == nr));
                let n = self.schemat.as_ref().and_then(|s| s.nozka(oz, nr)).map(|n| format!(" {}", n.nazwa)).unwrap_or_default();
                d.map(|d| format!("{oz}.{nr}{n}\nsieć {}", if d.siec.is_empty() { "-" } else { &d.siec }))
            }
            Some(Wybor::Czesc(oz)) => p.czesc(oz).map(|x| {
                let o = self.schemat.as_ref().and_then(|s| s.czesci.get(oz)).map(|o| o.opis.clone()).filter(|o| !o.is_empty()).map(|o| format!("\n{o}")).unwrap_or_default();
                format!("{oz}  {}{o}", x.wartosc)
            }),
            Some(Wybor::Sciezka(u)) => p.sciezki.iter().find(|s| &s.uuid == u).map(|s| format!("ścieżka {}\n{}  {} mm", s.siec, s.warstwa, s.szer)),
            Some(Wybor::Przelotka(u)) => p.przelotki.iter().find(|v| &v.uuid == u).map(|v| format!("przelotka {}\n{} / {} mm", v.siec, v.srednica, v.otwor)),
            _ => None,
        };
        if let Some(t) = t {
            let g = painter.layout_no_wrap(t, FontId::proportional(13.0), Color32::WHITE);
            let mut r = egui::Rect::from_min_size(c + egui::vec2(16.0, 16.0), g.size()).expand(5.0);
            // przy prawej/dolnej krawedzi dymek po drugiej stronie kursora
            if r.max.x > rect.max.x { r = r.translate(egui::vec2(-r.width() - 32.0, 0.0)); }
            if r.max.y > rect.max.y { r = r.translate(egui::vec2(0.0, -r.height() - 32.0)); }
            painter.rect_filled(r, 4.0, Color32::from_black_alpha(215));
            painter.galley(r.min + egui::vec2(5.0, 5.0), g, Color32::WHITE);
        }
    }

    /// (#57) Sciaga klawiszy (F1 albo "?" na pasku).
    pub(super) fn okno_sciagi(&mut self, ctx: &egui::Context) {
        if !self.sciaga { return; }
        let mut otwarte = true;
        egui::Window::new("Klawisze i mysz").open(&mut otwarte).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            egui::Grid::new("klawisze").striped(true).num_columns(2).show(ui, |ui| {
                for (k, co) in KLAWISZE { ui.label(RichText::new(*k).strong().monospace()); ui.label(*co); ui.end_row(); }
            });
        });
        if !otwarte || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.sciaga = false; }
    }

    /// (#58) Kilka zaznaczonych czesci: wyrownaj, rozstaw rowno, uloz w siatke (logika w kicad::rozstaw, ta sama co u agenta).
    pub(super) fn panel_rozstawu(&mut self, ui: &mut egui::Ui) {
        let cz = self.czesci_zaznaczone();
        if cz.len() < 2 { return; }
        use kicad::rozstaw::{Os, Wyrownanie as W};
        let mut plan: Option<Result<Vec<kicad::Zmiana>, String>> = None;
        ui.label(RichText::new(format!("Zaznaczone części ({})", cz.len())).strong());
        let p = match &self.plytka { Some(p) => p.clone(), None => return };
        ui.horizontal_wrapped(|ui| {
            ui.label("Wyrównaj:");
            for (n, w, pod) in [("lewo", W::Lewo, "lewe krawędzie padów w jednej linii"), ("prawo", W::Prawo, "prawe krawędzie"), ("góra", W::Gora, "górne krawędzie"), ("dół", W::Dol, "dolne krawędzie"), ("środek |", W::SrodekX, "środki w jednej pionowej linii"), ("środek -", W::SrodekY, "środki w jednej poziomej linii")] {
                if ui.button(n).on_hover_text(pod).clicked() { plan = Some(kicad::rozstaw::wyrownaj(&p, &cz, w)); }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Rozstaw równo:");
            if ui.button("poziomo").on_hover_text("równe przerwy między częściami, skrajne zostają (od 3 części)").clicked() { plan = Some(kicad::rozstaw::rozstaw_rowno(&p, &cz, Os::Poziomo, false)); }
            if ui.button("pionowo").on_hover_text("równe przerwy między częściami, skrajne zostają (od 3 części)").clicked() { plan = Some(kicad::rozstaw::rozstaw_rowno(&p, &cz, Os::Pionowo, false)); }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Siatka:");
            ui.add(egui::DragValue::new(&mut self.rozstaw_kolumny).range(1..=50).suffix(" kol."));
            ui.add(egui::DragValue::new(&mut self.rozstaw_odstep).speed(0.05).range(0.0..=20.0).max_decimals(2).suffix(" mm"));
            if ui.button("Ułóż").on_hover_text("w rzędach po tyle kolumn, z taką przerwą między częściami; pierwsza część zostaje na miejscu").clicked() {
                plan = Some(kicad::rozstaw::uloz_siatka(&p, &cz, self.rozstaw_kolumny, self.rozstaw_odstep, self.rozstaw_odstep));
            }
            if ui.button("Do siatki").on_hover_text("każda część w najbliższe oczko siatki przyciągania z paska").clicked() {
                plan = Some(kicad::rozstaw::do_siatki(&p, &cz, self.widok.siatka));
            }
        });
        match plan {
            Some(Ok(z)) if z.is_empty() => self.pokaz("Części już stoją na miejscu"),
            Some(Ok(z)) => { self.zmien(z); }
            Some(Err(e)) => self.pokaz(e),
            None => {}
        }
        ui.separator();
    }
}

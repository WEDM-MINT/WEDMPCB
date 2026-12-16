//! Rozmowa z agentem w oknie (jak w WEDMCAD): na stale na dole prawej kolumny (#15, 2026-12-14).
//! Uzytkownik zaznacza elementy (Ctrl+klik = kilka) i pisze, co zmienic; zaznaczenie idzie razem z wiadomoscia.
//! Pole czynne takze, gdy agent pracuje: wiadomosc czeka w kolejce i idzie po skonczeniu biezacej pracy.
//! "Wprowadz zmiany" = agent robi notatki do poprawy.
use super::*;
use egui::{Color32, RichText, Vec2};

const ZOLTY: Color32 = Color32::from_rgb(255, 215, 0);
const NIEBIESKI: Color32 = Color32::from_rgb(150, 190, 240);
const POMAR: Color32 = Color32::from_rgb(240, 170, 100);

impl App {
    pub(super) fn panel_agenta(&mut self, ui: &mut egui::Ui) {
        let s = match &self.sciezka { Some(s) => s.clone(), None => return };
        let program = praca::agent::program();
        let (pracuje, czeka) = {
            let a = self.agent.lock().unwrap_or_else(|e| e.into_inner());
            (a.pracuje, a.czeka_na_odpowiedz())
        };
        // agent wolny: wiadomosci z kolejki ida razem jako jedna
        if !pracuje && !self.kolejka.is_empty() {
            let w = std::mem::take(&mut self.kolejka).join("\n");
            let z = self.kolejka_zazn.take();
            praca::agent::uruchom_z(&self.agent, &s, &program, Some(w), z);
        }
        let pracuje = self.agent.lock().unwrap_or_else(|e| e.into_inner()).pracuje;
        let do_zrobienia = self.notatki.do_zrobienia().count();
        let mut wyslij: Option<String> = None;
        // dol: pole wiadomosci i przyciski
        egui::TopBottomPanel::bottom("rozmowa_dol").frame(egui::Frame::none()).show_inside(ui, |ui| {
            ui.add_space(4.0);
            if !pracuje { self.panel_propozycji(ui); }
            if czeka { ui.label(RichText::new("Agent czeka na Twoją odpowiedź").strong().color(ZOLTY)); }
            match self.opis_zaznaczenia() {
                // (#31, 2026-12-14) opisy w zwyklym kolorze jak w innych panelach - wczesniej "weak/small" prawie nie bylo ich widac
                Some((k, _)) => { ui.label(RichText::new(format!("Zaznaczone (idzie z wiadomością): {k}")).color(Color32::from_rgb(255, 170, 60))); }
                None => { ui.label("Kliknij element na płytce, Ctrl+klik = kilka"); }
            }
            self.panel_grup(ui, &s);
            self.wybor_agenta(ui);
            let id_pola = egui::Id::new("pole_agenta");
            let enter = ui.memory(|m| m.has_focus(id_pola)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            ui.add(egui::TextEdit::multiline(&mut self.pole_agenta).id(id_pola).desired_rows(5).desired_width(f32::INFINITY).hint_text("Napisz, co zmienić (Enter = wyślij)"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                let jest = !self.pole_agenta.trim().is_empty();
                if (ui.add(egui::Button::new(RichText::new("Wyślij").strong())).clicked() || enter) && jest {
                    wyslij = Some(self.pole_agenta.trim().to_string());
                }
            });
            ui.add_space(4.0);
            if pracuje { self.postep_agenta(ui); }
            let napis = if pracuje { "Agent pracuje...".to_string() } else { format!("Wprowadź zmiany z notatek ({do_zrobienia})") };
            let aktywny = do_zrobienia > 0 && !pracuje;
            // nieaktywny przycisk w zwyklym kolorze tekstu (nie wygaszony), zeby bylo widac, ze jest
            let kolor = if aktywny { Color32::from_rgb(40, 20, 60) } else { ui.visuals().text_color() };
            let mut przycisk = egui::Button::new(RichText::new(napis).strong().color(kolor)).min_size(Vec2::new(ui.available_width(), 28.0));
            if aktywny { przycisk = przycisk.fill(ZOLTY); }
            if ui.add(przycisk).clicked() && aktywny { praca::agent::uruchom(&self.agent, &s, &program, None); }
            ui.add_space(4.0);
        });
        // gora: naglowek jak "Notatki" i rozmowa
        ui.separator();
        ui.label(RichText::new("Agent AI").strong().color(ui.visuals().strong_text_color()));
        let a = self.agent.lock().unwrap_or_else(|e| e.into_inner());
        let (dziennik, blad) = (a.dziennik.clone(), a.blad.clone());
        drop(a);
        egui::ScrollArea::vertical().id_salt("dziennik").auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            if dziennik.is_empty() && self.kolejka.is_empty() {
                ui.label("Zaznacz element na płytce i napisz, co zmienić.");
            }
            for w in dziennik.iter().rev().take(200).rev() {
                if w.starts_with('·') { ui.label(RichText::new(w).small()); }
                else if w.starts_with("Ty:") { ui.label(RichText::new(w).color(POMAR)); }
                else { ui.label(RichText::new(w).color(NIEBIESKI)); }
                ui.add_space(2.0);
            }
            // (#74) pod rozmowa, nie nad nia: lista stoi na dole, wiec blad na gorze przy dluzszej rozmowie byl niewidoczny
            if let Some(b) = &blad { ui.colored_label(Color32::from_rgb(255, 120, 100), b); }
            for w in &self.kolejka { ui.label(RichText::new(format!("Ty: {w}")).color(POMAR).italics()); }
        });
        if let Some(w) = wyslij {
            self.pole_agenta.clear();
            // (#35) grupy ida z kazda wiadomoscia, tez gdy nic nie jest zaznaczone
            let z = match (self.opis_zaznaczenia(), self.opis_grup()) {
                (Some((k, t)), Some(g)) => Some((k, format!("{t}\n\n{g}"))),
                (Some(z), None) => Some(z),
                (None, Some(g)) => Some((String::new(), g)),
                (None, None) => None,
            };
            if pracuje {
                // zaznaczenie z chwili wpisania
                if z.is_some() { self.kolejka_zazn = z; }
                self.kolejka.push(w);
            } else {
                praca::agent::uruchom_z(&self.agent, &s, &program, Some(w), z);
            }
        }
        if pracuje { ui.ctx().request_repaint_after(Duration::from_millis(300)); }
    }

    /// (#35) Grupy zaznaczen: klik = zaznacz grupe, prawy klik = dopisz zaznaczone / usun; zapis zaznaczenia jako grupy.
    fn panel_grup(&mut self, ui: &mut egui::Ui, s: &std::path::Path) {
        let plik = praca::pliki::folder(s).join("grupy.json");
        if self.grupy_dla.as_deref() != Some(plik.as_path()) {
            self.grupy = crate::grupy::wczytaj(&plik);
            self.grupy_dla = Some(plik.clone());
        }
        let zaznaczone: Vec<Wybor> = self.zazn_wiele.iter().chain(self.zazn.iter()).filter(|w| !matches!(w, Wybor::Brak(_))).cloned().collect();
        let mut zmiana = false;
        let mut wybierz = None;
        let mut usun = None;
        if !self.grupy.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label("Grupy:");
                for (i, g) in self.grupy.iter_mut().enumerate() {
                    let r = ui.button(format!("{} ({})", g.nazwa, g.elementy.len())).on_hover_text("klik = zaznacz grupę; prawy klik = więcej");
                    if r.clicked() { wybierz = Some(i); }
                    r.context_menu(|ui| {
                        if ui.add_enabled(!zaznaczone.is_empty(), egui::Button::new("Dopisz zaznaczone")).clicked() {
                            for w in &zaznaczone { if !g.elementy.contains(w) { g.elementy.push(w.clone()); } }
                            zmiana = true; ui.close_menu();
                        }
                        if ui.add_enabled(!zaznaczone.is_empty(), egui::Button::new("Zastąp zaznaczonymi")).clicked() {
                            g.elementy = zaznaczone.clone(); zmiana = true; ui.close_menu();
                        }
                        if ui.button("Usuń grupę").clicked() { usun = Some(i); ui.close_menu(); }
                    });
                }
            });
        }
        if zaznaczone.len() >= 1 {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.nazwa_grupy).desired_width(140.0).hint_text("nazwa grupy"));
                if ui.button(format!("Zapisz zaznaczone jako grupę ({})", zaznaczone.len())).clicked() {
                    let n = crate::grupy::nowa_nazwa(&self.grupy, &self.nazwa_grupy);
                    self.grupy.push(crate::grupy::Grupa { nazwa: n, elementy: zaznaczone.clone() });
                    self.nazwa_grupy.clear();
                    zmiana = true;
                }
            });
        }
        if let Some(i) = usun { self.grupy.remove(i); zmiana = true; }
        if zmiana { if let Err(e) = crate::grupy::zapisz(&plik, &self.grupy) { self.pokaz(e); } }
        if let Some(i) = wybierz { self.zaznacz_grupe(i); }
    }

    fn postep_agenta(&self, ui: &mut egui::Ui) {
        let a = self.agent.lock().unwrap_or_else(|e| e.into_inner());
        let czas = a.start.map(|s| s.elapsed().as_secs()).unwrap_or(0);
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(16.0).color(ZOLTY));
            ui.label(RichText::new(format!("{}:{:02}  -  wykonane kroki: {}", czas / 60, czas % 60, a.kroki)).strong());
        });
        let mut t = format!("teraz: {}", a.czynnosc);
        if a.znaki > 0 { t.push_str(&format!(" ({} znaków)", a.znaki)); }
        ui.label(RichText::new(t).color(NIEBIESKI));
        let cisza = a.sygnal.map(|s| s.elapsed().as_secs()).unwrap_or(0);
        if cisza >= 30 {
            ui.label(RichText::new(format!("{cisza} s bez nowego sygnału od agenta - zwykle to dłuższy krok")).color(Color32::from_rgb(255, 200, 90)));
        }
        ui.add_space(4.0);
    }
}

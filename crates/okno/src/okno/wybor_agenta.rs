//! Wybor agenta i modelu nad polem wiadomosci, instalacja i logowanie (#74, przeniesione z WEDMCAD 2026-12-16).
use super::*;
use eframe::egui::{Color32, Vec2};
use praca::agenci::{self, WyborAgenta, ZnanyAgent};

/// Modele z konta uzytkownika, pytane w tle.
#[derive(Default)]
pub(super) struct Modele {
    lista: Vec<(String, String)>,
    blad: Option<String>,
    trwa: bool,
    kiedy: Option<Instant>,
}
pub(super) type ModeleAgenta = Arc<Mutex<std::collections::HashMap<&'static str, Modele>>>;

/// Lista jest pytana ponownie przy otwarciu menu, gdy jest starsza - dzieki temu po zalogowaniu na nowe konto
/// jego modele pojawiaja sie same.
const WAZNOSC: Duration = Duration::from_secs(10);

fn krotka(a: &ZnanyAgent) -> &str { a.nazwa.split(" (").next().unwrap_or(a.nazwa) }

impl App {
    pub(super) fn wybor_agenta(&mut self, ui: &mut egui::Ui) {
        let teraz = self.agent.lock().unwrap_or_else(|e| e.into_inner()).wybor.clone();
        let Some(a) = agenci::do_okna().find(|a| a.polecenie == teraz.program).or_else(|| agenci::do_okna().next()) else { return };
        let model = self.nazwa_modelu(a, &teraz.model);
        let napis = if model.is_empty() { krotka(a).to_string() } else { format!("{} / {model}", krotka(a)) };
        let r = ui.add(egui::Button::new(format!("{napis}  ⏷")).truncate().min_size(Vec2::new(ui.available_width(), 22.0)));
        let id = ui.make_persistent_id("wybor_agenta");
        if r.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
            for x in agenci::do_okna() { self.pobierz_modele(x); }
        }
        let mut w = teraz.clone();
        let (mut zaloguj, mut instaluj) = (None, None);
        // lista otwiera sie tam, gdzie jest wiecej miejsca
        let strona = if r.rect.center().y > ui.ctx().screen_rect().center().y { egui::AboveOrBelow::Above } else { egui::AboveOrBelow::Below };
        egui::popup_above_or_below_widget(ui, id, &r, strona, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            egui::ScrollArea::vertical().max_height(420.0).min_scrolled_height(420.0).show(ui, |ui| {
                for x in agenci::do_okna() {
                    let jest = agenci::zainstalowany(x).is_some();
                    // konto przy nazwie, nie pod lista: lista modeli bywa dluga i przycisk znikal na jej koncu
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(krotka(x)).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if jest && ui.button("Dodaj konto...").clicked() { zaloguj = Some(x); ui.memory_mut(|p| p.close_popup()); }
                        });
                    });
                    if !jest {
                        ui.weak(agenci::jakie_konto(x));
                        if !cfg!(windows) { ui.weak("nie zainstalowany"); }
                        else if ui.button("Zainstaluj i zaloguj").clicked() { instaluj = Some(x); ui.memory_mut(|p| p.close_popup()); }
                        ui.add_space(8.0);
                        continue;
                    }
                    let mut wiersz = |ui: &mut egui::Ui, m: &str, n: &str| {
                        if ui.selectable_label(teraz.program == x.polecenie && teraz.model == m, n).clicked() { w = WyborAgenta { program: x.polecenie.into(), model: m.into() }; ui.memory_mut(|p| p.close_popup()); }
                    };
                    wiersz(ui, "", "Domyślny");
                    for (m, n) in x.modele { wiersz(ui, m, n); }
                    if x.acp.is_some() {
                        let s = self.modele_agenta.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(s) = s.get(x.polecenie) {
                            for (m, n) in &s.lista { wiersz(ui, m, n); }
                            if let Some(b) = &s.blad { ui.colored_label(Color32::from_rgb(255, 120, 100), b); }
                            if s.trwa { ui.spinner(); ui.ctx().request_repaint_after(Duration::from_millis(200)); }
                        }
                    }
                    ui.add_space(8.0);
                }
            });
        });
        if let Some(x) = instaluj { if let Err(e) = agenci::zainstaluj_i_zaloguj(x) { self.blad_agenta(e); } }
        if let Some(x) = zaloguj { if let Err(e) = agenci::zaloguj(x) { self.blad_agenta(e); } }
        if w != teraz {
            let mut s = self.agent.lock().unwrap_or_else(|e| e.into_inner());
            // "Domyslny" po innym modelu: wznowiona rozmowa trzymalaby poprzedni model, wiec zaczynamy nowa
            if w.model.is_empty() { s.sesja = None; }
            s.wybor = w.clone();
            drop(s);
            if let Err(e) = w.zapisz() { self.blad_agenta(e); }
        }
    }

    fn blad_agenta(&self, e: String) { self.agent.lock().unwrap_or_else(|e| e.into_inner()).blad = Some(e); }

    /// Nazwa modelu do napisu na przycisku; lista z konta moze jeszcze nie byc znana - wtedy sam identyfikator.
    fn nazwa_modelu(&self, a: &ZnanyAgent, model: &str) -> String {
        if let Some(m) = a.modele.iter().find(|m| m.0 == model) { return m.1.into(); }
        let s = self.modele_agenta.lock().unwrap_or_else(|e| e.into_inner());
        let n = s.get(a.polecenie).and_then(|s| s.lista.iter().find(|m| m.0 == model)).map(|m| m.1.as_str()).unwrap_or(model);
        // "OpenCode / Big Pickle" -> "Big Pickle": dostawca jest w liscie, na przycisku liczy sie model
        n.rsplit('/').next().unwrap_or(n).trim().to_string()
    }

    /// Lista modeli w tle: agent startuje kilka sekund, a okno ma dzialac dalej. Poprzednia lista zostaje na ekranie.
    fn pobierz_modele(&self, a: &'static ZnanyAgent) {
        if a.acp.is_none() || agenci::zainstalowany(a).is_none() { return; }
        let m = self.modele_agenta.clone();
        {
            let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
            let s = s.entry(a.polecenie).or_default();
            if s.trwa || s.kiedy.is_some_and(|k| k.elapsed() < WAZNOSC) { return; }
            s.trwa = true;
        }
        std::thread::spawn(move || {
            let k = praca::system::podreczne();
            let w = std::fs::create_dir_all(&k).map_err(|e| e.to_string()).and_then(|_| agenci::polecenie_acp(a.polecenie)).and_then(|c| praca::acp::modele(c, &k));
            let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
            let s = s.entry(a.polecenie).or_default();
            s.trwa = false;
            s.kiedy = Some(Instant::now());
            match w { Ok(l) => { s.lista = l; s.blad = None; } Err(e) => s.blad = Some(e) }
        });
    }
}

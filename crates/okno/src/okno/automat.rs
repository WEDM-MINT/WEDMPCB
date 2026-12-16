//! (#4, #52, 2026-12-14) Prace w tle uruchamiane z okna: przeliczenie wylewek (pcbnew) i prowadzenie
//! zaznaczonych sieci Freeroutingiem. Trwaja sekundy do minut, wiec ida w watku, a okno pokazuje postep.
//! Logika i zapis (z historia, jeden krok cofania) sa w `praca::kicad_cli::wypelnij_wylewki` i `praca::freerouting`.
use super::*;
use egui::RichText;

pub(crate) enum Tlo {
    Postep(String),
    Wylewki(Result<praca::kicad_cli::RaportWylewek, String>),
    Trasa(Result<praca::freerouting::Raport, String>),
}

impl App {
    pub(super) fn tlo_trwa(&self) -> bool { self.rx_tlo.is_some() }

    /// Przelicz wylewki teraz (przycisk w panelu Widok).
    pub(super) fn uruchom_wylewki(&mut self) {
        let s = match &self.sciezka { Some(s) => s.clone(), None => return };
        if self.tlo_trwa() { return; }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(Tlo::Wylewki(praca::kicad_cli::wypelnij_wylewki(&s))); });
        self.rx_tlo = Some(rx);
        self.tlo_opis = "przeliczam wylewki...".into();
    }

    /// Sieci do prowadzenia z zaznaczenia: te same co przy wygaszaniu (#22) - czesc bez masy, pad/sciezka/brak = jego siec.
    pub(super) fn sieci_zaznaczenia(&self) -> Vec<String> {
        let p = match &self.plytka { Some(p) => p, None => return vec![] };
        let wybory: Vec<Wybor> = self.zazn.iter().chain(self.zazn_wiele.iter()).cloned().collect();
        let mut s: Vec<String> = crate::wygaszanie::aktywne(p, &self.rodzaje_sieci, &wybory, &self.braki)
            .map(|a| a.sieci.into_iter().collect()).unwrap_or_default();
        // tylko sieci, ktorym cos brakuje - reszta nic by nie dala, a wydluza prace automatu
        s.retain(|n| self.braki.iter().any(|b| &b.siec == n));
        s.sort();
        s
    }

    /// Freerouting dla sieci zaznaczenia; po nim od razu przeliczenie wylewek (inaczej widac stare).
    pub(super) fn uruchom_freerouting(&mut self, sieci: Vec<String>) {
        let s = match &self.sciezka { Some(s) => s.clone(), None => return };
        if self.tlo_trwa() || sieci.is_empty() { return; }
        let warstwy: Vec<String> = if self.fr_wewnetrzne { self.plytka.as_ref().map(|p| p.miedz.clone()).unwrap_or_default() } else { vec![] };
        let opt = self.fr_optymalizacja;
        let (tx, rx) = mpsc::channel();
        let n = sieci.len();
        std::thread::spawn(move || {
            let txp = tx.clone();
            let postep = move |t: &str| { let _ = txp.send(Tlo::Postep(t.to_string())); };
            let w = praca::freerouting::prowadz_z(&s, &sieci, &warstwy, 120, opt, &postep);
            let ok = w.is_ok();
            let _ = tx.send(Tlo::Trasa(w));
            if ok {
                let _ = tx.send(Tlo::Postep("przeliczam wylewki...".into()));
                let _ = tx.send(Tlo::Wylewki(praca::kicad_cli::wypelnij_wylewki(&s)));
            }
        });
        self.rx_tlo = Some(rx);
        self.tlo_opis = format!("Freerouting: {n} sieci...");
    }

    /// Co klatke: odbior postepu i wynikow z watku.
    pub(super) fn odbierz_tlo(&mut self, ctx: &egui::Context) {
        let rx = match self.rx_tlo.take() { Some(r) => r, None => return };
        let mut koniec = false;
        loop {
            match rx.try_recv() {
                Ok(Tlo::Postep(t)) => self.tlo_opis = t,
                Ok(Tlo::Trasa(Ok(r))) => { self.wczytaj_plytke(); self.pokaz(r.tekst().lines().next().unwrap_or("Freerouting gotowy").to_string()); self.tlo_raport = Some(r.tekst()); }
                Ok(Tlo::Trasa(Err(e))) => { self.pokaz(format!("Freerouting: {e}")); koniec = true; }
                Ok(Tlo::Wylewki(w)) => {
                    match w {
                        Ok(r) => { self.wczytaj_plytke(); if r.zmienione == 0 { self.pokaz("Wylewki aktualne"); } else { self.pokaz(format!("Wylewki przeliczone ({} z {}, {:.1} s)", r.zmienione, r.strefy, r.czas_s)); } }
                        Err(e) => self.pokaz(format!("Wylewki: {e}")),
                    }
                    koniec = true;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => { koniec = true; break; }
            }
        }
        if !koniec { self.rx_tlo = Some(rx); ctx.request_repaint_after(Duration::from_millis(200)); }
    }

    /// Przycisk Freeroutingu w panelu zaznaczenia (dowolny wybor z sieciami, ktorym cos brakuje).
    pub(super) fn panel_automatu(&mut self, ui: &mut egui::Ui) {
        let sieci = self.sieci_zaznaczenia();
        if sieci.is_empty() { return; }
        let opis = if sieci.len() <= 4 { sieci.join(", ") } else { format!("{} i {} innych", sieci[..3].join(", "), sieci.len() - 3) };
        ui.horizontal_wrapped(|ui| {
            let b = ui.add_enabled(!self.tlo_trwa(), egui::Button::new(format!("Poprowadź automatem: {opis}")))
                .on_hover_text("Freerouting prowadzi brakujące połączenia tych sieci (do 2 min); istniejące ścieżki zostają, całość cofa się jednym Ctrl+Z");
            if b.clicked() { self.uruchom_freerouting(sieci.clone()); }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.fr_wewnetrzne, "też warstwy wewnętrzne").on_hover_text("zwykle nie: In1/In2 trzymają masę i zasilanie (pod RF ma być ciągła masa)");
            ui.checkbox(&mut self.fr_optymalizacja, "optymalizuj").on_hover_text("krótsze ścieżki, ale wielokrotnie dłużej");
        });
        if let Some(r) = &self.tlo_raport {
            ui.label(RichText::new(r).small().weak());
        }
    }
}

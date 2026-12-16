//! Panele okna: pasek gorny (plik, cofnij, DRC, KiCad), lewy (warstwy, czesci z wlaczaniem/wylaczaniem),
//! prawy (zaznaczony element z uwaga do poprawy, notatki, DRC, agent), ekran startowy i skroty klawiszowe.
use super::*;
use egui::{Color32, RichText};

impl App {
    pub(super) fn pasek_gorny(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("gora").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Otwórz...").clicked() { self.wybierz_plik(); }
                if let Some(s) = self.sciezka.clone() {
                    ui.label(RichText::new(s.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()).strong());
                    ui.separator();
                    if ui.add_enabled(praca::pliki::liczba_wersji(&s) > 0, egui::Button::new("Cofnij")).on_hover_text("Ctrl+Z").clicked() { self.cofnij(); }
                    if ui.add_enabled(praca::pliki::liczba_ponowien(&s) > 0, egui::Button::new("Ponów")).on_hover_text("Ctrl+Y albo Ctrl+Shift+Z").clicked() { self.ponow(); }
                    if ui.button(if self.trasa.is_some() { "Ścieżka (rysujesz)" } else { "Ścieżka" }).on_hover_text("T").clicked() { self.trasa_zacznij(); }
                    ui.label("warstwa:");
                    let miedz = self.plytka.as_ref().map(|p| p.miedz.clone()).unwrap_or_default();
                    for w in miedz {
                        let k = crate::scena::kolor_warstwy(&w);
                        if ui.selectable_label(self.warstwa_robocza == w, RichText::new(&w).color(Color32::from_rgb(k[0], k[1], k[2]))).on_hover_text("warstwa nowych ścieżek; PgUp / PgDn").clicked() {
                            self.warstwa_robocza = w.clone();
                            if let Some(t) = &mut self.trasa { if t.punkty.len() <= 1 { t.warstwa = w; } }
                        }
                    }
                    ui.separator();
                    // (#40) oczko siatki przyciagania w mm
                    ui.label("siatka:");
                    let sz = ui.add(egui::DragValue::new(&mut self.widok.siatka).speed(0.01).range(0.01..=5.0).max_decimals(2).suffix(" mm"))
                        .on_hover_text("części, przelotki i wierzchołki ścieżek wskakują w oczka tej siatki");
                    if sz.changed() { self.widok.zapisz(&s); }
                    ui.separator();
                    let drc_trwa = self.rx_drc.is_some();
                    if ui.add_enabled(!drc_trwa, egui::Button::new(if drc_trwa { "DRC trwa..." } else { "Sprawdź (DRC)" })).on_hover_text("sprawdzenie reguł KiCada w tle, błędy na liście po prawej i kółkami na płytce").clicked() { self.uruchom_drc(); }
                    if ui.selectable_label(self.pomiar.is_some(), "Pomiar").on_hover_text("M: odległość między dwoma punktami, przyciąga do środka padu i przelotki; Esc = koniec").clicked() {
                        self.pomiar = if self.pomiar.is_some() { None } else { Some(Default::default()) };
                    }
                    if ui.button("Szukaj").on_hover_text("Ctrl+F: część, wartość albo sieć").clicked() { self.szukaj_otwarte = true; self.szukaj_fokus = true; self.szukaj_tekst.clear(); }
                    if ui.button("Otwórz w KiCadzie").clicked() {
                        if let Err(e) = praca::kicad_cli::otworz_w_kicadzie(&s) { self.pokaz(e); }
                    }
                    ui.separator();
                    let n = self.braki.len();
                    ui.label(if n == 0 { RichText::new("Wszystko połączone").color(Color32::from_rgb(110, 200, 110)) } else { RichText::new(format!("Brakujące połączenia: {n}")).color(Color32::from_rgb(235, 220, 120)) });
                    if n > 0 && ui.button("Następne").on_hover_text("N: najbliższe brakujące połączenie - zaznaczone i na środku widoku").clicked() { self.nastepny_brak(); }
                    if ui.button("?").on_hover_text("F1: klawisze i mysz").clicked() { self.sciaga = !self.sciaga; }
                    if praca::pliki::otwarty_w_kicadzie(&s) {
                        ui.label(RichText::new("KiCad ma ten plik otwarty - po zmianach tutaj wczytaj go tam ponownie").color(Color32::from_rgb(240, 150, 60)));
                    }
                    if self.rx_modele.is_some() { ui.label(RichText::new("wczytuję modele 3D...").weak()); }
                    if self.tlo_trwa() { ui.spinner(); ui.label(RichText::new(self.tlo_opis.clone()).color(Color32::from_rgb(150, 200, 255))); }
                }
                if let Some(e) = &self.blad { ui.label(RichText::new(e).color(Color32::RED)); }
                if let Some((k, t)) = &self.komunikat {
                    if t.elapsed() < Duration::from_secs(8) { ui.label(RichText::new(k).color(Color32::from_rgb(255, 210, 120))); }
                }
            });
        });
    }

    fn wybierz_plik(&mut self) {
        let o = std::process::Command::new("zenity").args(["--file-selection", "--title=Płytka KiCad", "--file-filter=Płytka KiCad | *.kicad_pcb"]).output();
        if let Ok(o) = o {
            let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !t.is_empty() { self.otworz(PathBuf::from(t)); }
        }
    }

    fn uruchom_drc(&mut self) {
        let s = match &self.sciezka { Some(s) => s.clone(), None => return };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(praca::kicad_cli::drc(&s, false)); });
        self.rx_drc = Some(rx);
    }

    pub(super) fn panel_lewy(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("lewy").default_width(210.0).show(ctx, |ui| {
            let mut zmiana = false;
            let mut przebuduj = false;
            ui.label(RichText::new("Widok").strong());
            zmiana |= ui.checkbox(&mut self.widok.czesci_gora, "Części na górze (F)").changed();
            zmiana |= ui.checkbox(&mut self.widok.czesci_spod, "Części na spodzie (B)").changed();
            let miedz = self.plytka.as_ref().map(|p| p.miedz.clone()).unwrap_or_default();
            for w in &miedz {
                let mut wid = !self.widok.ukryte_warstwy.contains(w);
                let k = crate::scena::kolor_warstwy(w);
                if ui.checkbox(&mut wid, RichText::new(format!("Miedź {w}")).color(Color32::from_rgb(k[0], k[1], k[2]))).changed() {
                    if wid { self.widok.ukryte_warstwy.retain(|x| x != w); } else { self.widok.ukryte_warstwy.push(w.clone()); }
                    zmiana = true;
                }
            }
            ui.horizontal(|ui| {
                if ui.checkbox(&mut self.widok.wylewki, "Wylewki").changed() { zmiana = true; przebuduj = true; }
                // (#52) wylewki w pliku licza sie tylko w KiCadzie - po przesunieciach widac stare, wiec przycisk tutaj
                if ui.add_enabled(!self.tlo_trwa(), egui::Button::new("przelicz").small()).on_hover_text("przelicza wylewki tak jak KiCad (klawisz B w KiCadzie); Ctrl+Z cofa").clicked() { self.uruchom_wylewki(); }
            });
            // #16: masa szara, zasilanie czerwone (jak etykiety w schemacie)
            ui.horizontal(|ui| {
                if ui.checkbox(&mut self.widok.zasilanie, "Kolory:").changed() { zmiana = true; przebuduj = true; }
                let k = |c: [u8; 4]| Color32::from_rgb(c[0], c[1], c[2]);
                ui.label(RichText::new("masa").color(k(crate::scena::MASA)));
                ui.label(RichText::new("zasilanie").color(k(crate::scena::ZASILANIE)));
                ui.label(RichText::new("wrażliwe").color(k(crate::scena::WRAZLIWA))).on_hover_text("zegary, kwarc, antena i RF, szybkie linie (USB, karta SD, flash, ekran)");
            });
            zmiana |= ui.checkbox(&mut self.widok.polaczenia, "Brakujące połączenia").changed();
            ui.indent("braki", |ui| {
                zmiana |= ui.checkbox(&mut self.widok.braki_tylko_zazn, "tylko zaznaczonych").on_hover_text("linie tylko dla zaznaczonej części, padu albo sieci; bez zaznaczenia widać wszystkie").changed();
            });
            zmiana |= ui.checkbox(&mut self.widok.tylko_warstwa, format!("Tylko warstwa {}", self.warstwa_robocza)).on_hover_text("inne warstwy miedzi prawie przezroczyste; PgUp / PgDn zmienia warstwę").changed();
            zmiana |= ui.checkbox(&mut self.widok.opisy, "Oznaczenia części").changed();
            if ui.checkbox(&mut self.widok.bryly, "Części jako bryły").changed() { zmiana = true; przebuduj = true; }
            ui.horizontal(|ui| {
                ui.label("Płytka");
                zmiana |= ui.add(egui::Slider::new(&mut self.widok.krycie_plytki, 0.0..=1.0).show_value(false)).changed();
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new("Części").strong());
                if ui.small_button("pokaż wszystkie").clicked() { self.widok.ukryte.clear(); zmiana = true; }
            });
            ui.text_edit_singleline(&mut self.filtr_czesci);
            let filtr = self.filtr_czesci.to_lowercase();
            let mut wybrana = None;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let mut czesci: Vec<(String, String, bool)> = self.plytka.as_ref().map(|p| p.czesci.iter().map(|c| (c.oznaczenie.clone(), c.wartosc.clone(), c.spod)).collect()).unwrap_or_default();
                czesci.sort_by(|a, b| naturalnie(&a.0, &b.0));
                for (oz, wart, spod) in czesci {
                    if !filtr.is_empty() && !oz.to_lowercase().contains(&filtr) && !wart.to_lowercase().contains(&filtr) { continue; }
                    ui.horizontal(|ui| {
                        let mut wid = self.widok.widoczna(&oz);
                        if ui.checkbox(&mut wid, "").changed() { self.widok.przelacz(&oz); zmiana = true; }
                        let zazn = self.zazn == Some(Wybor::Czesc(oz.clone()));
                        let t = format!("{oz}  {wart}{}", if spod { "  (B)" } else { "" });
                        if ui.selectable_label(zazn, t).clicked() { wybrana = Some(oz.clone()); }
                    });
                }
            });
            if let Some(oz) = wybrana { self.zazn = Some(Wybor::Czesc(oz)); self.odswiez_podswietlenie(); }
            if zmiana { self.zapisz_widok(); }
            if przebuduj { self.przebuduj(); }
        });
    }

    pub(super) fn panel_prawy(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("prawy").default_width(420.0).show(ctx, |ui| {
            // #15: rozmowa z agentem na stale na dole kolumny (jak w WEDMCAD), granice da sie przesunac
            if self.sciezka.is_some() {
                egui::TopBottomPanel::bottom("rozmowa").resizable(true).frame(egui::Frame::none()).default_height(ui.available_height() * 0.4).min_height(200.0).show_inside(ui, |ui| {
                    self.panel_agenta(ui);
                });
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                self.panel_obrysu(ui);
                self.panel_rozstawu(ui);
                self.panel_automatu(ui);
                self.panel_zaznaczenia(ui);
                ui.separator();
                self.panel_notatek(ui);
                ui.separator();
                self.panel_drc(ui);
                self.panel_kolizji(ui);
            });
        });
    }

    fn panel_zaznaczenia(&mut self, ui: &mut egui::Ui) {
        let p = match &self.plytka { Some(p) => p.clone(), None => return };
        let z = match &self.zazn { Some(z) => z.clone(), None => { ui.label(RichText::new("Kliknij część, ścieżkę albo miejsce na płytce").weak()); return; } };
        match &z {
            Wybor::Czesc(oz) => {
                if let Some(c) = p.czesc(oz) {
                    ui.label(RichText::new(format!("{}  {}", c.oznaczenie, c.wartosc)).strong().size(16.0));
                    // co to za czesc - z listy polaczen schematu (#9)
                    if let Some(o) = self.schemat.as_ref().and_then(|s| s.czesci.get(oz)) {
                        if !o.opis.is_empty() { ui.label(RichText::new(&o.opis).color(egui::Color32::from_rgb(220, 220, 180))); }
                        let mut d = vec![];
                        if !o.symbol.is_empty() { d.push(format!("symbol {}", o.symbol)); }
                        if !o.arkusz.is_empty() { d.push(format!("arkusz {}", o.arkusz)); }
                        if !o.lcsc.is_empty() { d.push(format!("LCSC {}", o.lcsc)); }
                        if !d.is_empty() { ui.label(RichText::new(d.join("   ")).small().weak()); }
                    }
                    ui.label(&c.obudowa);
                    ui.label(format!("x {:.3}  y {:.3}  kąt {}°  strona {}{}", c.poz[0], c.poz[1], c.kat, if c.spod { "B (spód)" } else { "F (góra)" }, if c.zablokowana { "  zablokowana" } else { "" }));
                    let mut sieci: Vec<String> = c.pady.iter().filter(|x| !x.siec.is_empty()).map(|x| format!("{}:{}", x.numer, x.siec)).collect();
                    sieci.truncate(12);
                    // przy wlaczonym schemacie lista sieci tylko by go powtarzala (#12)
                    if !self.pip { ui.label(RichText::new(sieci.join("  ")).small()); }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Obróć 90°").on_hover_text("R").clicked() { self.obroc_zaznaczona(90.0); }
                        if ui.button("Na drugą stronę").on_hover_text("F").clicked() { self.odwroc_zaznaczona(); }
                        if ui.button("Ukryj").on_hover_text("H").clicked() { self.ukryj_zaznaczona(); }
                    });
                }
            }
            Wybor::Pad(oz, nr) => {
                if let Some(pd) = p.czesc(oz).and_then(|c| c.pady.iter().find(|x| &x.numer == nr)) {
                    ui.label(RichText::new(format!("Pad {oz}.{nr}")).strong().size(16.0));
                    if let Some(n) = self.schemat.as_ref().and_then(|s| s.nozka(oz, nr)) {
                        if !n.nazwa.is_empty() { ui.label(format!("nóżka {} ({})", n.nazwa, n.typ)); }
                    }
                    ui.label(format!("sieć {}  warstwy {}", if pd.siec.is_empty() { "-" } else { &pd.siec }, pd.warstwy.join(", ")));
                    if ui.button("Zaznacz część").clicked() { self.zazn = Some(Wybor::Czesc(oz.clone())); self.odswiez_podswietlenie(); }
                }
            }
            Wybor::Sciezka(u) => {
                if let Some(s) = p.sciezki.iter().find(|s| &s.uuid == u) {
                    ui.label(RichText::new(format!("Ścieżka {}", s.siec)).strong().size(16.0));
                    let d = self.drzewo_zazn();
                    let dl: f64 = d.iter().map(|x| match x.srodek { Some(m) => kicad::geometria::luk_punkty(x.a, m, x.b, 10.0).windows(2).map(|w| kicad::geometria::odl(w[0], w[1])).sum(), None => kicad::geometria::odl(x.a, x.b) }).sum();
                    ui.label(format!("{}  szerokość {} mm  {} odcinków  długość {:.2} mm{}", s.warstwa, s.szer, d.len(), dl, if s.zablokowana { "  zablokowana" } else { "" }));
                    if ui.button("Usuń ścieżkę").on_hover_text("cała ścieżka; Delete przy zaznaczonych wierzchołkach usuwa tylko je").clicked() {
                        self.wierz_zazn.clear();
                        self.usun_zaznaczone();
                    }
                    let s = s.clone();
                    // pole szerokosci startuje od szerokosci zaznaczonej sciezki
                    if self.szer_dla != s.uuid { self.szer_dla = s.uuid.clone(); self.szer_sciezki = s.szer; }
                    self.panel_sciezki(ui, &s);
                }
            }
            Wybor::Przelotka(u) => {
                if let Some(v) = p.przelotki.iter().find(|v| &v.uuid == u) {
                    ui.label(RichText::new(format!("Przelotka {}", v.siec)).strong().size(16.0));
                    ui.label(format!("średnica {} / otwór {} mm", v.srednica, v.otwor));
                    if ui.button("Usuń przelotkę").on_hover_text("Delete").clicked() { self.usun_zaznaczone(); }
                }
            }
            Wybor::Brak(i) => {
                if let Some(b) = self.braki.get(*i).cloned() {
                    ui.label(RichText::new(format!("Brakujące połączenie {}", b.siec)).strong().size(16.0));
                    ui.label(format!("{} - {}  ({:.2} mm)", b.a.opis, b.b.opis, b.dlugosc));
                    let wspolna = b.a.warstwy.iter().find(|w| b.b.warstwy.contains(w)).cloned();
                    if let Some(w) = wspolna {
                        if ui.button(format!("Poprowadź na {w}")).on_hover_text("ścieżka z załamaniem 45°, szerokość z klasy sieci").clicked() {
                            let k = self.reguly.klasa(&b.siec).clone();
                            let pk = crate::wskazywanie::zalamanie(b.a.poz, b.b.poz);
                            self.zmien(vec![kicad::Zmiana::Sciezka { siec: b.siec.clone(), warstwa: w, szer: k.szerokosc, punkty: pk }]);
                        }
                    }
                }
            }
            Wybor::Miejsce(q, spod) => { ui.label(format!("Miejsce x {:.2}  y {:.2}  strona {}", q[0], q[1], if *spod { "B" } else { "F" })); }
        }
        if matches!(z, Wybor::Czesc(_) | Wybor::Pad(..)) {
            ui.checkbox(&mut self.pip, "Schemat połączeń (poniżej)");
            self.schemat_w_panelu(ui);
            ui.separator();
        }
        ui.add_space(4.0);
        ui.label("Uwaga do poprawy:");
        let r = ui.add(egui::TextEdit::multiline(&mut self.pole_uwagi).desired_rows(2).desired_width(f32::INFINITY));
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
        if enter { self.pole_uwagi = self.pole_uwagi.trim_end_matches('\n').to_string(); }
        if ui.button("Dodaj notatkę").clicked() || enter { self.dodaj_notatke(); }
    }

    fn panel_notatek(&mut self, ui: &mut egui::Ui) {
        let otwarte = self.notatki.do_zrobienia().count();
        ui.label(RichText::new(format!("Notatki ({otwarte} do zrobienia)")).strong());
        let mut usun = None;
        let mut pokaz = None;
        for n in self.notatki.notatki.iter().rev().take(30) {
            let k = match n.stan.as_str() { "zrobione" => Color32::from_rgb(80, 170, 90), "pytanie" => Color32::from_rgb(90, 150, 230), _ => Color32::from_rgb(240, 150, 60) };
            ui.horizontal(|ui| {
                if ui.label(RichText::new(format!("{}.", n.nr)).color(k).strong()).clicked() { pokaz = Some(n.nr); }
                ui.vertical(|ui| {
                    ui.label(format!("{} - {}", n.cel.opis(), n.tekst));
                    if !n.odpowiedz.is_empty() { ui.label(RichText::new(format!("agent: {}", n.odpowiedz)).italics().color(k)); }
                });
                if ui.small_button("x").on_hover_text("usuń notatkę").clicked() { usun = Some(n.nr); }
            });
        }
        if let (Some(nr), Some(s)) = (usun, self.sciezka.clone()) {
            self.notatki.notatki.retain(|n| n.nr != nr);
            let _ = self.notatki.zapisz(&s);
        }
        if let Some(nr) = pokaz {
            if let Some(k) = self.notatki.notatki.iter().find(|n| n.nr == nr).and_then(|n| n.kamera) {
                self.kamera.yaw = k[0]; self.kamera.pitch = k[1]; self.kamera.cel = [k[2], k[3], k[4]]; self.kamera.odl = k[5];
            }
        }
    }

    fn panel_drc(&mut self, ui: &mut egui::Ui) {
        let d = match &self.drc { Some(d) => d.clone(), None => { ui.label(RichText::new("DRC jeszcze nie sprawdzane").weak()); return; } };
        ui.label(RichText::new(format!("DRC: {} naruszeń, {} niepołączonych ({})", d.naruszenia.len(), d.niepolaczone, d.data.replace('T', " "))).strong());
        egui::CollapsingHeader::new("lista naruszeń").default_open(false).show(ui, |ui| {
            for (i, n) in d.naruszenia.iter().enumerate().take(200) {
                let k = if n.waga == "error" { Color32::from_rgb(230, 90, 90) } else { Color32::from_rgb(230, 200, 90) };
                if ui.selectable_label(self.zazn_drc == Some(i), RichText::new(&n.opis).color(k).small()).clicked() {
                    self.zazn_drc = Some(i);
                    if let Some(e) = n.elementy.first() {
                        self.kamera.cel = [e.x, -e.y, 0.0];
                        self.kamera.odl = self.kamera.odl.min(25.0);
                    }
                }
            }
        });
    }

    pub(super) fn ekran_startowy(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.heading("WEDMPCB");
                ui.add_space(10.0);
                if ui.button("Otwórz płytkę KiCad (.kicad_pcb)").clicked() { self.wybierz_plik(); }
                ui.add_space(20.0);
                for p in praca::pliki::ostatnie() {
                    if ui.link(p.to_string_lossy().to_string()).clicked() { self.otworz(p); }
                }
            });
        });
    }

    pub(super) fn skroty(&mut self, ctx: &egui::Context) {
        // (#42, 2026-12-14) strzalki (zebrane w raw_input_hook) przesuwaja zaznaczenie o oczko siatki,
        // Shift = 10 oczek, jak w KiCadzie. Kilka nacisniec w jednej klatce = jeden krok cofania.
        if !self.strzalki.is_empty() {
            let mut d = [0.0, 0.0];
            for (k, s) in self.strzalki.drain(..) { let m = if s { 10.0 } else { 1.0 }; d[0] += k[0] * m; d[1] += k[1] * m; }
            self.przesun_zaznaczenie_o(d, false);
        }
        if self.opcje.zrzut.is_some() { return; }
        // (#53) Ctrl+F dziala tez z pola tekstowego - szukanie jest wazniejsze niz pisanie "f" z Ctrl
        // (2026-12-14) skroty z Ctrl czytane z samego zdarzenia klawisza (consume_key), nie ze stanu Ctrl na koniec
        // klatki - przy szybkim nacisnieciu Ctrl puszczony w tej samej klatce gubil Ctrl+Z/Ctrl+Y
        let sk = |m: egui::Modifiers, k: egui::Key| ctx.input_mut(|i| i.consume_key(m, k));
        if sk(egui::Modifiers::COMMAND, egui::Key::F) && self.plytka.is_some() {
            self.szukaj_otwarte = true; self.szukaj_fokus = true; self.szukaj_tekst.clear(); return;
        }
        if ctx.memory(|m| m.focused().is_some()) || self.szukaj_otwarte { return; }
        let k = |key: egui::Key| ctx.input(|i| i.key_pressed(key));
        let (shift, ctrl) = ctx.input(|i| (i.modifiers.shift, i.modifiers.command));
        // (#54) Ctrl+Y albo Ctrl+Shift+Z = ponow (jak w KiCadzie); Shift sprawdzany przed samym Ctrl+Z
        if sk(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z) || sk(egui::Modifiers::COMMAND, egui::Key::Y) { self.ponow(); return; }
        if sk(egui::Modifiers::COMMAND, egui::Key::Z) { self.cofnij(); return; }
        if k(egui::Key::F1) { self.sciaga = !self.sciaga; }
        if self.sciaga { return; }
        if k(egui::Key::PageUp) { self.zmien_warstwe(-1); }
        if k(egui::Key::PageDown) { self.zmien_warstwe(1); }
        if self.pomiar.is_some() {
            if k(egui::Key::Escape) || k(egui::Key::M) { self.pomiar = None; }
            return;
        }
        if self.trasa.is_some() {
            if k(egui::Key::Escape) { self.trasa = None; }
            if k(egui::Key::V) { self.trasa_przelotka(); }
            if k(egui::Key::Backspace) { self.trasa_cofnij_punkt(); }
            if k(egui::Key::Enter) { self.trasa_zakoncz(); }
            return;
        }
        if k(egui::Key::T) { self.trasa_zacznij(); }
        if k(egui::Key::N) { self.nastepny_brak(); }
        if k(egui::Key::M) { self.pomiar = Some(Default::default()); }
        if k(egui::Key::R) { self.obroc_zaznaczone(if shift { -90.0 } else { 90.0 }); }
        if k(egui::Key::F) && !ctrl { self.odwroc_zaznaczone(); }
        if k(egui::Key::H) { self.ukryj_zaznaczona(); }
        if k(egui::Key::Delete) && !self.usun_naroznik() && !self.usun_wiele() { self.usun_zaznaczone(); }
        if k(egui::Key::Escape) { self.wylacz_obrys(); self.zazn = None; self.zazn_wiele.clear(); self.odswiez_podswietlenie(); }
        if k(egui::Key::Home) { self.dopasuj(); }
    }
}

/// Kolejnosc oznaczen jak u ludzi: C2 przed C10.
pub(super) fn naturalnie(a: &str, b: &str) -> std::cmp::Ordering {
    let rozbij = |s: &str| -> (String, u64) {
        let i = s.find(|c: char| c.is_ascii_digit()).unwrap_or(s.len());
        (s[..i].to_string(), s[i..].parse().unwrap_or(0))
    };
    rozbij(a).cmp(&rozbij(b)).then(a.cmp(b))
}

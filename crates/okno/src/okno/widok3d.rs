//! Widok 3D plytki. Mysz jak w WEDMCAD: kolko = zoom do kursora, srodkowy = przesuw, prawy (albo Shift+srodkowy) = obrot,
//! dwuklik srodkowym = cala plytka; lewy = zaznaczenie, przeciagniecie czesci lewym = przesuniecie.
//! Do tego manipulator 3D, kostka widoku, rysowanie GL i nakladki (oznaczenia, notatki, DRC, rysowana sciezka).
use super::*;
use crate::gl::Styl;
use crate::kostka::{kostka, Akcja, Kierunek};
use crate::wskazywanie::{na_plaszczyznie, wskaz, Widocznosc};
use egui::{Color32, FontId, Pos2, Sense, Stroke};

const TLUMIENIE_OBROTU: f64 = 0.22;

impl App {
    fn animuj_do(&mut self, yaw: f64, pitch: f64) {
        let k = &self.kamera;
        let a = [k.yaw, k.pitch, k.cel[0], k.cel[1], k.cel[2], k.odl];
        let mut b = a;
        b[0] = crate::kamera::najblizszy_kat(a[0], yaw); // #62: krotsza droga, bez pelnego obrotu
        b[1] = crate::kamera::najblizszy_kat(a[1], pitch);
        self.obrot_zalegly = (0.0, 0.0);
        self.anim = Some((a, b, Instant::now()));
    }

    pub(super) fn dopasuj(&mut self) {
        let (mn, mx) = self.obw;
        self.kamera.dopasuj(mn, mx, self.aspekt);
    }

    /// Punkt ekranu -> ndc
    pub(super) fn ndc(rect: egui::Rect, p: Pos2) -> (f64, f64) {
        ((p.x - rect.center().x) as f64 / (rect.width() as f64 / 2.0), -((p.y - rect.center().y) as f64) / (rect.height() as f64 / 2.0))
    }
    pub(super) fn na_ekran(&self, rect: egui::Rect, w: [f64; 3]) -> Option<Pos2> {
        let (nx, ny, _) = self.kamera.rzutuj(w, self.aspekt)?;
        Some(Pos2::new(rect.center().x + (nx * rect.width() as f64 / 2.0) as f32, rect.center().y - (ny * rect.height() as f64 / 2.0) as f32))
    }

    fn czesc_widoczna(&self, oz: &str, spod: bool) -> bool {
        self.widok.widoczna(oz) && if spod { self.widok.czesci_spod } else { self.widok.czesci_gora }
    }

    /// Co jest pod kursorem (bez brakujacych polaczen).
    pub(super) fn pod_kursorem(&self, rect: egui::Rect, pos: Pos2) -> Option<(Wybor, f64)> {
        let p = self.plytka.as_ref()?;
        let (o, d) = self.kamera.promien(Self::ndc(rect, pos), self.aspekt);
        let zak: Vec<(String, [f64; 3], [f64; 3])> = self.zakresy.iter().map(|z| (z.0.clone(), z.3, z.4)).collect();
        let wl = |w: &str| !self.widok.ukryte_warstwy.iter().any(|x| x == w);
        let cz = |oz: &str, spod: bool| self.czesc_widoczna(oz, spod);
        // #13: pady zaznaczonej czesci i pady do polaczenia (turkusowe) klikamy przez korpusy
        let wybrana = match &self.zazn { Some(Wybor::Czesc(o)) | Some(Wybor::Pad(o, _)) => Some(o.clone()), _ => None };
        let turkus = self.polaczone_pady();
        let pr = |oz: &str, nr: &str| wybrana.as_deref() == Some(oz) || turkus.iter().any(|k| k.0 == oz && k.1 == nr);
        wskaz(p, &zak, &Widocznosc { warstwa: &wl, czesc: &cz, przez: &pr }, o, d)
    }

    /// Brakujace polaczenie blisko kursora (w pikselach).
    fn brak_pod_kursorem(&self, rect: egui::Rect, pos: Pos2) -> Option<usize> {
        if !self.widok.polaczenia { return None; }
        let p = self.plytka.as_ref()?;
        let mut naj = None;
        // (#50) przy "tylko zaznaczone" niewidoczne linie nie lapia klikniec
        let akt = if self.widok.braki_tylko_zazn {
            let wybory: Vec<Wybor> = self.zazn.iter().chain(self.zazn_wiele.iter()).cloned().collect();
            crate::wygaszanie::aktywne(p, &self.rodzaje_sieci, &wybory, &self.braki)
        } else { None };
        for (i, b) in self.braki.iter().enumerate() {
            if let Some(a) = &akt { if !a.sieci.contains(&b.siec) { continue; } }
            let za = crate::scena::z_warstwy(p, b.a.warstwy.first().map(|s| s.as_str()).unwrap_or("F.Cu"));
            let zb = crate::scena::z_warstwy(p, b.b.warstwy.first().map(|s| s.as_str()).unwrap_or("F.Cu"));
            let (a, c) = match (self.na_ekran(rect, [b.a.poz[0], -b.a.poz[1], za]), self.na_ekran(rect, [b.b.poz[0], -b.b.poz[1], zb])) { (Some(a), Some(c)) => (a, c), _ => continue };
            let d = kicad::geometria::odl_od_odcinka([pos.x as f64, pos.y as f64], [a.x as f64, a.y as f64], [c.x as f64, c.y as f64]);
            if d < 5.0 && naj.map(|(x, _)| d < x).unwrap_or(true) { naj = Some((d, i)); }
        }
        naj.map(|x| x.1)
    }

    pub(super) fn widok_3d(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(egui::Frame::none().fill(TLO)).show(ctx, |ui| {
            let rect = ui.available_rect_before_wrap();
            let resp = ui.allocate_rect(rect, Sense::click_and_drag());
            self.aspekt = (rect.width() / rect.height().max(1.0)) as f64;
            let wys = rect.height() as f64;
            let shift = ui.input(|i| i.modifiers.shift);
            // (#28) powierzchnia plytki od strony kamery - tam przenosimy cel przed przesuwaniem i przyblizaniem
            let pow = { let t = self.plytka.as_ref().map(|p| p.grubosc).unwrap_or(1.6) / 2.0; if self.kamera.oko()[2] >= 0.0 { t } else { -t } };
            // (#62) nowe nacisniecie = nowa os i kierunek obrotu; ruch reka przerywa animacje (inaczej szarpala widok z powrotem)
            if ui.input(|i| i.pointer.any_pressed()) { self.obrot_start = None; }
            if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) { self.anim = None; }
            if resp.drag_started_by(egui::PointerButton::Middle) && !shift {
                if let Some(p0) = ui.input(|i| i.pointer.press_origin()) { self.kamera.cel_na_plaszczyzne(Self::ndc(rect, p0), self.aspekt, pow, self.obw); }
            }
            if resp.dragged_by(egui::PointerButton::Middle) {
                let d = resp.drag_delta();
                if shift { self.obrot_zalegly.0 += d.x as f64; self.obrot_zalegly.1 += d.y as f64; } else { self.kamera.przesun(d.x as f64, d.y as f64, wys); }
            } else if resp.dragged_by(egui::PointerButton::Secondary) {
                let d = resp.drag_delta();
                self.obrot_zalegly.0 += d.x as f64;
                self.obrot_zalegly.1 += d.y as f64;
            }
            let mut dopasuj = resp.double_clicked_by(egui::PointerButton::Middle);
            // (#30, 2026-12-14) przy zaznaczeniu dwuklik srodkowym tylko wysrodkowuje element, bez zmiany przyblizenia
            if dopasuj {
                if let Some(c) = self.zazn.as_ref().and_then(|w| self.cel_wyboru(w)) {
                    dopasuj = false;
                    let k = &self.kamera;
                    let a = [k.yaw, k.pitch, k.cel[0], k.cel[1], k.cel[2], k.odl];
                    // cel w punkcie elementu; oko przesuwa sie rownolegle, wiec widok i przyblizenie zostaja
                    let mut b = a;
                    b[2] = c.punkt[0]; b[3] = -c.punkt[1]; b[4] = c.punkt[2];
                    self.anim = Some((a, b, Instant::now()));
                }
            }
            // manipulator 3D
            if let Some(m) = self.manip.clone() {
                let fokus = ui.input(|i| i.focused);
                let (ruch, nowe) = {
                    let mut st = m.lock().unwrap_or_else(|e| e.into_inner());
                    (crate::manipulator::ruch(&st), std::mem::take(&mut st.nowe))
                };
                if fokus && !nowe.is_empty() { dopasuj = true; }
                match ruch {
                    Some(v) if fokus => {
                        self.anim = None;
                        let obw = Some(self.obw);
                        let r = self.ruch_m.get_or_insert_with(|| crate::manipulator::Ruch::nowy(&self.kamera, obw, self.aspekt));
                        let h = self.kamera.wys_widoku();
                        r.krok(&mut self.kamera, v, h);
                        ui.ctx().request_repaint();
                    }
                    _ => self.ruch_m = None,
                }
            }
            if let Some(pos) = resp.hover_pos() {
                let scroll = ui.input(|i| i.raw_scroll_delta.y);
                if scroll != 0.0 {
                    self.anim = None; // #62
                    self.kamera.cel_na_plaszczyzne(Self::ndc(rect, pos), self.aspekt, pow, self.obw);
                    let wsp = (-(scroll as f64) * 0.0015).exp();
                    self.kamera.zoom(Self::ndc(rect, pos), self.aspekt, wsp);
                }
            }
            // pierwsze dopasowanie
            if !self.dopasowano && self.plytka.is_some() && self.ramki > 2 {
                self.dopasowano = true;
                if let Some(k) = &self.opcje.widok.clone() { self.kamera.widok(k); } else { self.kamera.widok("izo"); }
                dopasuj = true;
                self.opcje_startowe();
            }
            if dopasuj {
                self.dopasuj();
                if let Some(nr) = self.opcje.notatka.take() {
                    if let Some(k) = self.notatki.notatki.iter().find(|n| n.nr == nr).and_then(|n| n.kamera) {
                        self.kamera.yaw = k[0]; self.kamera.pitch = k[1]; self.kamera.cel = [k[2], k[3], k[4]]; self.kamera.odl = k[5];
                    }
                }
            }

            self.mysz_lewa(ui, &resp, rect);

            // GL
            let (vp, rot) = self.kamera.macierze(self.aspekt);
            let oko = self.kamera.oko();
            let rysuj = self.co_rysowac();
            let gpu = self.gpu.clone();
            let dw = self.do_wgrania.clone();
            let blad = self.blad_gl.clone();
            let cb = egui_glow::CallbackFn::new(move |_info, painter| {
                let gl = painter.gl();
                let mut g = gpu.lock().unwrap_or_else(|e| e.into_inner());
                if g.gpu.is_none() {
                    match Gpu::nowy(gl) { Ok(x) => g.gpu = Some(x), Err(e) => { *blad.lock().unwrap_or_else(|e| e.into_inner()) = Some(e); return; } }
                }
                wgraj(gl, &mut g, &mut dw.lock().unwrap_or_else(|e| e.into_inner()));
                rysuj_klatke(gl, &g, &vp, &rot, oko, &rysuj);
            });
            ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(cb) });

            let painter = ui.painter_at(rect);
            self.nakladki(&painter, rect);
            self.numery_nozek(&painter, rect);
            self.trasa_nakladka(&painter, rect, resp.hover_pos());
            self.pomiar_nakladka(&painter, rect, resp.hover_pos());
            let ruch = ui.input(|i| i.pointer.any_down() || i.raw_scroll_delta != egui::Vec2::ZERO) || self.anim.is_some();
            if self.opcje.zrzut.is_none() { self.dymek(&painter, rect, resp.hover_pos(), ruch); }
            // kostka widoku
            if self.opcje.zrzut.is_none() || self.opcje.panele {
                match kostka(ui, rect, &self.kamera) {
                    Some(Akcja::Obrot(d)) => { self.anim = None; self.obrot_zalegly.0 += d.x as f64; self.obrot_zalegly.1 += d.y as f64; }
                    Some(Akcja::Widok(k)) => {
                        let d = [k[0] as f64, k[1] as f64, k[2] as f64];
                        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                        let pitch = (d[2] / l).asin();
                        let c = std::f64::consts::FRAC_PI_2;
                        let yaw = if d[0] == 0.0 && d[1] == 0.0 { (self.kamera.yaw / c).round() * c } else { d[1].atan2(d[0]) };
                        self.animuj_do(yaw, pitch);
                    }
                    Some(Akcja::Strzalka(s)) => {
                        let c = std::f64::consts::FRAC_PI_2;
                        let (mut yaw, mut pitch) = ((self.kamera.yaw / c).round() * c, (self.kamera.pitch / c).round() * c);
                        match s { Kierunek::Lewo => yaw -= c, Kierunek::Prawo => yaw += c, Kierunek::Gora => pitch += c, Kierunek::Dol => pitch -= c }
                        if pitch > c + 1e-9 { pitch = std::f64::consts::PI - pitch; yaw += std::f64::consts::PI; }
                        if pitch < -c - 1e-9 { pitch = -std::f64::consts::PI - pitch; yaw += std::f64::consts::PI; }
                        self.animuj_do(yaw, pitch);
                    }
                    Some(Akcja::Dom) => self.animuj_do((-50f64).to_radians(), 30f64.to_radians()),
                    None => {}
                }
            }
            // obrot wygladzony (jak w WEDMCAD)
            let (zx, zy) = self.obrot_zalegly;
            // (#29) os obrotu: zaznaczony element, a bez zaznaczenia punkt plytki na srodku ekranu
            // (#62) os i kierunek ustalone raz na ciagniecie, nie co klatke - inaczej widok skakal przy mijaniu plaszczyzny plytki
            if self.obrot_start.is_none() && (zx != 0.0 || zy != 0.0) { self.obrot_start = Some((self.os_obrotu(), self.kamera.znak_obrotu())); }
            let (os, znak) = self.obrot_start.unwrap_or((None, 1.0));
            if zx.abs() > 0.05 || zy.abs() > 0.05 {
                let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.1) as f64;
                let czesc = 1.0 - (1.0 - TLUMIENIE_OBROTU).powf(dt * 60.0);
                match os { Some(p) => self.kamera.obroc_wokol(zx * czesc, zy * czesc, znak, p), None => self.kamera.obroc(zx * czesc, zy * czesc, znak) }
                self.obrot_zalegly = (zx * (1.0 - czesc), zy * (1.0 - czesc));
                ui.ctx().request_repaint();
            } else if zx != 0.0 || zy != 0.0 {
                match os { Some(p) => self.kamera.obroc_wokol(zx, zy, znak, p), None => self.kamera.obroc(zx, zy, znak) }
                self.obrot_zalegly = (0.0, 0.0);
            }
            if let Some((a, b, t0)) = self.anim {
                let x = (t0.elapsed().as_secs_f64() / 0.35).min(1.0);
                let e = x * x * (3.0 - 2.0 * x);
                let v: Vec<f64> = (0..6).map(|i| a[i] + (b[i] - a[i]) * e).collect();
                self.kamera.yaw = v[0]; self.kamera.pitch = v[1]; self.kamera.cel = [v[2], v[3], v[4]]; self.kamera.odl = v[5];
                if x >= 1.0 { self.anim = None; } else { ui.ctx().request_repaint(); }
            }
            if let Some(e) = self.blad_gl.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                painter.text(rect.center(), egui::Align2::CENTER_CENTER, format!("OpenGL: {e}"), FontId::proportional(14.0), Color32::RED);
            }
        });
    }

    /// Zaznaczenie z opcji --zaznacz (zrzut dla agenta).
    fn opcje_startowe(&mut self) {
        if let Some(oz) = self.opcje.zaznacz.clone() {
            let p = match &self.plytka { Some(p) => p, None => return };
            if p.czesc(&oz).is_some() { self.zazn = Some(Wybor::Czesc(oz)); }
            else if let Some((c, nr)) = oz.rsplit_once('.') {
                // "U1.5" = pad 5 czesci U1 (#6)
                if p.czesc(c).map(|c| c.pady.iter().any(|x| x.numer == nr)).unwrap_or(false) { self.zazn = Some(Wybor::Pad(c.into(), nr.into())); }
            }
            self.odswiez_podswietlenie();
        }
    }

    fn mysz_lewa(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: egui::Rect) {
        if self.opcje.zrzut.is_some() { return; }
        // (#68) zaznaczenie czegokolwiek (klik, lista, ramka) albo inne narzedzie konczy edycje ksztaltu
        if self.tryb_obrysu && (self.zazn.is_some() || !self.zazn_wiele.is_empty() || self.pomiar.is_some() || self.trasa.is_some()) { self.wylacz_obrys(); }
        // (#68) bez przycisku na pasku krawedz musi sama pokazac, ze da sie ja kliknac: kursor raczki
        if !self.tryb_obrysu && self.pomiar.is_none() && self.trasa.is_none() && self.przeciaganie.is_none() && self.ramka.is_none() {
            if let Some(c) = resp.hover_pos() { if self.na_krawedzi(rect, c) { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); } }
        }
        // (#56) pomiar: kliki ida do pomiaru
        if self.pomiar.is_some() {
            if resp.clicked_by(egui::PointerButton::Primary) {
                if let Some(pos) = resp.interact_pointer_pos() { self.pomiar_klik(rect, pos); }
            }
            ui.ctx().request_repaint();
            return;
        }
        // rysowanie sciezki ma pierwszenstwo
        if self.trasa.is_some() {
            if resp.clicked_by(egui::PointerButton::Primary) {
                if let Some(pos) = resp.interact_pointer_pos() { self.trasa_klik(rect, pos, resp.double_clicked()); }
            }
            return;
        }
        // (#39) tryb ksztaltu plytki: uchwyty obrysu przed wszystkim innym
        if self.prowadz_obrys(ui, rect, &resp) { return; }
        if resp.double_clicked_by(egui::PointerButton::Primary) {
            if let Some(pos) = resp.interact_pointer_pos() { if self.dwuklik_obrysu(rect, pos) { return; } }
        }
        if resp.clicked_by(egui::PointerButton::Primary) {
            if let Some(pos) = resp.interact_pointer_pos() { if self.klik_obrysu(rect, pos) { return; } }
        }
        // #20: uchwyty zaznaczonej sciezki maja pierwszenstwo przed przeciaganiem czesci
        if self.prowadz_edycje_sciezki(ui, rect, &resp) { return; }
        if resp.double_clicked_by(egui::PointerButton::Primary) && matches!(self.zazn, Some(Wybor::Sciezka(_))) {
            if let Some(pos) = resp.interact_pointer_pos() {
                if let Some((Wybor::Sciezka(u), _)) = self.pod_kursorem(rect, pos) {
                    if self.drzewo_zazn().iter().any(|s| s.uuid == u) { self.dodaj_wierzcholek_tu(rect, pos, &u); return; }
                }
            }
        }
        // #24: klik w kwadrat zaznaczonej sciezki zaznacza wierzcholek (zamiast zmieniac zaznaczenie)
        if resp.clicked_by(egui::PointerButton::Primary) && matches!(self.zazn, Some(Wybor::Sciezka(_))) {
            if let Some(pos) = resp.interact_pointer_pos() { if self.klik_wierzcholka(rect, pos) { return; } }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            // (#24) miejsce wcisniecia, nie biezace: przy szybkim ruchu kursor zdazy zjechac z uchwytu
            if let Some(pos) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
                if self.zacznij_obrys(rect, pos, ui.input(|i| i.modifiers.command)) { ui.ctx().request_repaint(); return; }
                if self.zacznij_edycje_sciezki(rect, pos) { ui.ctx().request_repaint(); return; }
                if self.zacznij_przelotke(rect, pos) { ui.ctx().request_repaint(); return; }
                // (#37) nozka czesci = czesc: przy zaznaczonej czesci kursor trafia w jej pady, a przeciagac ma cala czesc
                let pod = self.pod_kursorem(rect, pos).map(|(w, x)| match w { Wybor::Pad(o, _) => (Wybor::Czesc(o), x), w => (w, x) });
                // (#35) przeciagniecie poza czescia = ramka zaznaczenia (jak w KiCadzie); Ctrl = dodaj do zaznaczenia
                if !matches!(pod, Some((Wybor::Czesc(_), _))) {
                    self.ramka = Some((pos, ui.input(|i| i.modifiers.command)));
                }
                if let Some((Wybor::Czesc(oz), _)) = pod {
                    let c = self.plytka.as_ref().and_then(|p| p.czesc(&oz)).cloned();
                    if let Some(c) = c {
                        let z = if c.spod { -self.plytka.as_ref().map(|p| p.grubosc).unwrap_or(1.6) / 2.0 } else { self.plytka.as_ref().map(|p| p.grubosc).unwrap_or(1.6) / 2.0 };
                        let (o, d) = self.kamera.promien(Self::ndc(rect, pos), self.aspekt);
                        if let Some((_, q)) = na_plaszczyznie(o, d, z) {
                            if c.zablokowana { self.pokaz(format!("{oz} jest zablokowana w KiCadzie")); } else {
                                // (#37) czesc w wiekszym zaznaczeniu: jedzie cale zaznaczenie
                                let wszystkie: Vec<Wybor> = self.zazn_wiele.iter().chain(self.zazn.iter()).cloned().collect();
                                let grupa = if wszystkie.len() > 1 && wszystkie.contains(&Wybor::Czesc(oz.clone())) {
                                    let mut g = (vec![], vec![], vec![]);
                                    for w in &wszystkie { match w {
                                        Wybor::Czesc(o) => g.0.push(o.clone()),
                                        Wybor::Sciezka(u) => g.1.push(u.clone()),
                                        Wybor::Przelotka(u) => g.2.push(u.clone()),
                                        _ => {}
                                    } }
                                    Some(g)
                                } else { None };
                                let jest_grupa = grupa.is_some();
                                self.przeciaganie = Some(Przeciaganie { oznaczenie: oz.clone(), start: q, przes: [0.0, 0.0], z, grupa });
                                if !jest_grupa {
                                    self.zazn = Some(Wybor::Czesc(oz));
                                    self.zazn_wiele.clear();
                                    self.odswiez_podswietlenie();
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some((a, dodaj)) = self.ramka {
            if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                self.ramka = None;
                if let Some(b) = ui.input(|i| i.pointer.latest_pos()) {
                    if a.distance(b) > 4.0 { self.zaznacz_ramka(rect, a, b, dodaj); }
                }
            }
            ui.ctx().request_repaint();
            return;
        }
        let siatka = self.widok.siatka;
        let p0 = self.przeciaganie.as_ref().and_then(|pr| self.plytka.as_ref()?.czesc(&pr.oznaczenie).map(|c| c.poz));
        if let Some(pr) = &mut self.przeciaganie {
            if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
                let (o, d) = self.kamera.promien(Self::ndc(rect, pos), self.aspekt);
                if let Some((_, q)) = na_plaszczyznie(o, d, pr.z) {
                    // (#40) chwycona czesc laduje srodkiem w oczku siatki; grupa jedzie o to samo
                    pr.przes = edycja_sciezek::przyciagnij(p0, edycja_sciezek::blokada_osi(ui, [q[0] - pr.start[0], q[1] - pr.start[1]]), siatka);
                }
            }
            if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                let pr = self.przeciaganie.take().unwrap();
                if let (Some(g), true) = (&pr.grupa, pr.przes != [0.0, 0.0]) {
                    let plan = self.plytka.as_ref().map(|p| kicad::sciezki::przesun_grupe(p, &g.0, &g.1, &g.2, pr.przes));
                    match plan {
                        Some(Ok(z)) => { self.zmien(z); }
                        Some(Err(e)) => self.pokaz(e),
                        None => {}
                    }
                } else if pr.przes != [0.0, 0.0] {
                    if let Some(c) = self.plytka.as_ref().and_then(|p| p.czesc(&pr.oznaczenie)).cloned() {
                        let x = ((c.poz[0] + pr.przes[0]) * 1e4).round() / 1e4;
                        let y = ((c.poz[1] + pr.przes[1]) * 1e4).round() / 1e4;
                        self.zmien(vec![kicad::Zmiana::Czesc { oznaczenie: pr.oznaczenie, x: Some(x), y: Some(y), kat: None, spod: None }]);
                    }
                }
            }
            ui.ctx().request_repaint();
            return;
        }
        if resp.clicked_by(egui::PointerButton::Primary) {
            if let Some(pos) = resp.interact_pointer_pos() {
                // #13: pad pod kursorem wygrywa z linia brakujacego polaczenia - linie zaczynaja sie na padach,
                // wiec klik w pad lapal linie zamiast padu; linie lapiemy klikiem poza padem
                let pod = self.pod_kursorem(rect, pos).map(|x| x.0);
                let w = match (&pod, self.brak_pod_kursorem(rect, pos)) {
                    (Some(Wybor::Pad(..)), _) | (_, None) => pod,
                    (_, Some(i)) => Some(Wybor::Brak(i)),
                };
                // #15: Ctrl (albo Shift) + klik = dodaj/zdejmij element z zaznaczenia, zwykly klik = tylko ten
                let wiele = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                if wiele {
                    if let Some(w) = w.filter(|w| !matches!(w, Wybor::Miejsce(..))) { self.przelacz_w_zaznaczeniu(w); }
                } else {
                    self.zazn = w;
                    self.zazn_wiele.clear();
                }
                self.pole_uwagi.clear();
                self.odswiez_podswietlenie();
            }
        }
    }

    /// (#29) Punkt, wokol ktorego obracamy (uklad okna): srodek zaznaczenia albo plytka na srodku ekranu.
    fn os_obrotu(&mut self) -> Option<[f64; 3]> {
        if let Some(c) = self.zazn.as_ref().and_then(|w| self.cel_wyboru(w)) {
            return Some([c.punkt[0], -c.punkt[1], c.punkt[2]]);
        }
        let t = self.plytka.as_ref()?.grubosc / 2.0;
        let pow = if self.kamera.oko()[2] >= 0.0 { t } else { -t };
        Some(self.kamera.os_na_plytce(self.aspekt, pow, self.obw))
    }

    /// Lista rysowania dla watku GL (bez pozyczania App).
    fn co_rysowac(&self) -> Rysuj {
        let wl: Vec<bool> = self.plytka.as_ref().map(|p| p.miedz.iter().map(|w| !self.widok.ukryte_warstwy.contains(w)).collect()).unwrap_or_default();
        let mut czesci = vec![];
        let mut zazn_cz = vec![];
        // (#22) wybor -> co zostaje normalne; reszta polprzezroczysta
        let wybory: Vec<Wybor> = self.zazn.iter().chain(self.zazn_wiele.iter()).cloned().collect();
        let akt = self.plytka.as_ref().and_then(|p| crate::wygaszanie::aktywne(p, &self.rodzaje_sieci, &wybory, &self.braki));
        let wybrane: std::collections::HashSet<String> = wybory.iter().filter_map(|w| match w { Wybor::Czesc(o) | Wybor::Pad(o, _) => Some(o.clone()), _ => None }).collect();
        let (miedz, otwory) = match &akt {
            Some(a) => (
                self.kawalki_miedzi.iter().map(|k| crate::wygaszanie::zakresy(k, |x| a.kawalek(x, &wybrane))).collect(),
                Some(crate::wygaszanie::zakresy(&self.kawalki_otworow, |x| a.kawalek(x, &wybrane))),
            ),
            None => (vec![], None),
        };
        // linie brakow: kazdy brak to 2 wierzcholki w kolejnosci listy
        let linie_z = akt.as_ref().map(|a| {
            let k: Vec<crate::scena::Kawalek> = self.braki.iter().enumerate().map(|(i, b)| crate::scena::Kawalek { siec: b.siec.clone(), czesc: String::new(), od: 2 * i as i32, ile: 2 }).collect();
            crate::wygaszanie::zakresy(&k, |x| a.sieci.contains(&x.siec))
        });
        if let Some(p) = &self.plytka {
            for (oz, od, ile, _, _) in &self.zakresy {
                let spod = p.czesc(oz).map(|c| c.spod).unwrap_or(false);
                if !self.czesc_widoczna(oz, spod) { continue; }
                let przes = { let q = self.przes_czesci(oz); [q[0] as f32, -q[1] as f32, 0.0] };
                let wyg = akt.as_ref().map(|a| !a.czesci.contains(oz)).unwrap_or(false);
                czesci.push((*od, *ile, przes, wyg));
                let w = Wybor::Czesc(oz.clone());
                if self.zazn.as_ref() == Some(&w) || self.zazn_wiele.contains(&w) { zazn_cz.push((*od, *ile, przes)); }
            }
        }
        let przes_podsw = self.przeciaganie.as_ref().map(|pr| [pr.przes[0] as f32, -pr.przes[1] as f32, 0.0]).unwrap_or([0.0; 3]);
        // (#51) tylko warstwa robocza: inne warstwy miedzi prawie przezroczyste
        let warstwa_wyg: Vec<bool> = self.plytka.as_ref().map(|p| p.miedz.iter().map(|w| self.widok.tylko_warstwa && *w != self.warstwa_robocza).collect()).unwrap_or_default();
        Rysuj { warstwy: wl, czesci, zazn_cz, miedz, otwory, linie_z, krycie: self.widok.krycie_plytki, linie: self.widok.polaczenia, przes_podsw, warstwa_wyg, braki_tylko: self.widok.braki_tylko_zazn }
    }

    /// (#36) Nadruki: tekst ukladany przez egui (siatka glifow), kazdy wierzcholek rzutowany z plaszczyzny
    /// wierzchu obudowy na ekran - napis obraca sie z czescia i ma perspektywe jak prawdziwy nadruk.
    fn rysuj_nadruki(&mut self, painter: &egui::Painter, rect: egui::Rect) {
        if self.nadruki_czas.map(|t| t.elapsed().as_secs() >= 2).unwrap_or(true) {
            self.nadruki_czas = Some(Instant::now());
            self.nadruki_popr = self.sciezka.as_ref().and_then(|s| std::fs::read_to_string(praca::pliki::folder(s).join("nadruki.txt")).ok())
                .map(|t| crate::nadruki::poprawki(&t)).unwrap_or_default();
        }
        let p = match &self.plytka { Some(p) => p, None => return };
        let t = p.grubosc / 2.0;
        let px_mm = self.kamera.px_na_jedn(self.kamera.odl, rect.height() as f64);
        let od_spodu = self.kamera.oko()[2] < 0.0;
        let tex = painter.ctx().fonts(|f| f.font_image_size());
        let uvn = egui::vec2(1.0 / tex[0] as f32, 1.0 / tex[1] as f32);
        for c in &p.czesci {
            if c.spod != od_spodu || !self.czesc_widoczna(&c.oznaczenie, c.spod) { continue; }
            let nd = match crate::nadruki::nadruk(c, &self.nadruki_popr) { Some(n) => n, None => continue };
            let [x0, y0, x1, y1] = c.korpus;
            let (bw, bh) = (x1 - x0, y1 - y0);
            // wierzch obudowy: z modelu 3D, inaczej z nazwy obudowy
            let gora = match self.modele.get(&c.oznaczenie).filter(|m| !self.widok.bryly && !m.wierz.is_empty()) {
                Some(m) => m.max[2], None => t + crate::scena::wysokosc(c),
            } + 0.01;
            let z = if c.spod { -gora } else { gora };
            // napis wzdluz dluzszego boku; od spodu odbity, zeby czytal sie patrzac od spodu
            let (dl, kr, wzdluz_x) = if bw >= bh { (bw, bh, true) } else { (bh, bw, false) };
            let (mut ux, uy) = if wzdluz_x { ([1.0, 0.0], [0.0, 1.0]) } else { ([0.0, -1.0], [1.0, 0.0]) };
            if c.spod { ux = [-ux[0], -ux[1]]; }
            let (ux, uy) = (kicad::geometria::obroc(ux, c.kat), kicad::geometria::obroc(uy, c.kat));
            let sr = kicad::geometria::obroc([(x0 + x1) / 2.0, (y0 + y1) / 2.0], c.kat);
            let prz = self.przes_czesci(&c.oznaczenie);
            let sr = [c.poz[0] + sr[0] + prz[0], c.poz[1] + sr[1] + prz[1]];
            // wysokosc liter (mm): miesci sie w obudowie, jak nadruk fabryczny
            let n = nd.linie.len() as f64;
            let najd = nd.linie.iter().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f64;
            let h = (kr * 0.7 / (n * 1.25)).min(dl * 0.8 / (najd * 0.62)).min(1.2);
            if h * px_mm < 5.0 { continue; }
            let kolor = if nd.ciemny { Color32::from_rgb(40, 40, 44) } else { Color32::from_rgba_unmultiplied(215, 215, 220, 235) };
            for (i, l) in nd.linie.iter().enumerate() {
                let g = painter.layout_no_wrap(l.clone(), FontId::proportional(48.0), Color32::WHITE);
                let s = h / g.size().y as f64;
                let dy = (i as f64 - (n - 1.0) / 2.0) * h * 1.25;
                let mut m = egui::Mesh::default();
                let mut ok = true;
                for row in &g.rows {
                    let rm = &row.visuals.mesh;
                    let baza = m.vertices.len() as u32;
                    for v in &rm.vertices {
                        let a = (v.pos.x - g.size().x / 2.0) as f64 * s;
                        let b = (v.pos.y - g.size().y / 2.0) as f64 * s + dy;
                        let q = [sr[0] + ux[0] * a + uy[0] * b, sr[1] + ux[1] * a + uy[1] * b];
                        match self.na_ekran(rect, [q[0], -q[1], z]) {
                            Some(e) => m.vertices.push(egui::epaint::Vertex { pos: e, uv: egui::pos2(v.uv.x * uvn.x, v.uv.y * uvn.y), color: kolor }),
                            None => { ok = false; break; }
                        }
                    }
                    m.indices.extend(rm.indices.iter().map(|x| x + baza));
                }
                if ok { painter.add(egui::Shape::mesh(m)); }
            }
        }
    }

    /// (#37) Przesuniecie czesci w trakcie przeciagania (pojedynczej albo w grupie).
    pub(super) fn przes_czesci(&self, oz: &str) -> [f64; 2] {
        match &self.przeciaganie {
            Some(pr) if pr.oznaczenie == oz || pr.grupa.as_ref().map(|g| g.0.iter().any(|x| x == oz)).unwrap_or(false) => pr.przes,
            _ => [0.0, 0.0],
        }
    }

    fn nakladki(&mut self, painter: &egui::Painter, rect: egui::Rect) {
        self.rysuj_edycje_sciezek(painter, rect);
        self.rysuj_obrys(painter, rect);
        // (#34, #36) nadruki na obudowach: napis z prawdziwej czesci, lezacy plasko na wierzchu korpusu
        self.rysuj_nadruki(painter, rect);
        self.rysuj_propozycje(painter, rect);
        // (#35) ramka: w prawo = tylko cale w srodku (niebieska), w lewo = tez przeciete (zielona, jak w KiCadzie)
        if let (Some((a, _)), Some(b)) = (self.ramka, painter.ctx().input(|i| i.pointer.latest_pos())) {
            let r = egui::Rect::from_two_pos(a, b);
            let k = if b.x >= a.x { Color32::from_rgb(90, 150, 255) } else { Color32::from_rgb(90, 220, 120) };
            painter.rect_filled(r, 0.0, k.gamma_multiply(0.15));
            painter.rect_stroke(r, 0.0, Stroke::new(1.5_f32, k));
        }
        let p = match &self.plytka { Some(p) => p, None => return };
        let t = p.grubosc;
        // oznaczenia czesci
        if self.widok.opisy {
            let px_mm = self.kamera.px_na_jedn(self.kamera.odl, rect.height() as f64);
            if px_mm > 4.0 {
                for c in &p.czesci {
                    if !self.czesc_widoczna(&c.oznaczenie, c.spod) { continue; }
                    let z = if c.spod { -t / 2.0 - 0.5 } else { t / 2.0 + 0.5 };
                    if let Some(s) = self.na_ekran(rect, [c.poz[0], -c.poz[1], z]) {
                        painter.text(s, egui::Align2::CENTER_CENTER, &c.oznaczenie, FontId::proportional(11.0), Color32::WHITE);
                    }
                }
            }
        }
        // zaznaczone brakujace polaczenie i miejsce
        // #15: wszystkie zaznaczone (Ctrl+klik)
        for w in self.zazn.iter().chain(self.zazn_wiele.iter()) {
        match w {
            Wybor::Brak(i) => {
                if let Some(b) = self.braki.get(*i) {
                    if let (Some(a), Some(c)) = (self.na_ekran(rect, [b.a.poz[0], -b.a.poz[1], t / 2.0]), self.na_ekran(rect, [b.b.poz[0], -b.b.poz[1], t / 2.0])) {
                        painter.line_segment([a, c], Stroke::new(3.0_f32, Color32::from_rgb(255, 140, 40)));
                    }
                }
            }
            Wybor::Miejsce(q, spod) => {
                if let Some(s) = self.na_ekran(rect, [q[0], -q[1], if *spod { -t / 2.0 } else { t / 2.0 }]) {
                    painter.circle_stroke(s, 6.0, Stroke::new(2.0_f32, Color32::from_rgb(255, 140, 40)));
                }
            }
            _ => {}
        }
        }
        // notatki
        for n in &self.notatki.notatki {
            if n.stan == "zrobione" && !self.opcje.zrzut.is_some() && self.opcje.notatka.is_none() { continue; }
            if let Some(s) = self.na_ekran(rect, [n.cel.punkt[0], -n.cel.punkt[1], n.cel.punkt[2]]) {
                let k = match n.stan.as_str() { "zrobione" => Color32::from_rgb(80, 170, 90), "pytanie" => Color32::from_rgb(90, 150, 230), _ => Color32::from_rgb(240, 150, 60) };
                painter.circle_filled(s, 9.0, k);
                painter.text(s, egui::Align2::CENTER_CENTER, n.nr.to_string(), FontId::proportional(11.0), Color32::BLACK);
            }
        }
        // DRC
        if let Some(d) = &self.drc {
            for (i, n) in d.naruszenia.iter().enumerate() {
                if let Some(e) = n.elementy.first() {
                    if let Some(s) = self.na_ekran(rect, [e.x, -e.y, t / 2.0 + 0.05]) {
                        let k = if n.waga == "error" { Color32::from_rgb(230, 60, 60) } else { Color32::from_rgb(230, 200, 60) };
                        painter.circle_stroke(s, 5.0, Stroke::new(1.5_f32, k));
                        if self.zazn_drc == Some(i) { painter.circle_stroke(s, 10.0, Stroke::new(2.5_f32, k)); }
                    }
                }
            }
        }
        // przeciagana czesc: przesuniecie
        if let Some((g, d)) = self.przeciaganie.as_ref().and_then(|pr| pr.grupa.as_ref().map(|g| (g, pr.przes))) {
            if let Ok(zm) = kicad::sciezki::przesun_grupe(p, &g.0, &g.1, &g.2, d) { self.rysuj_podglad_zmian(painter, rect, &zm, false); }
            if let Some(pr) = &self.przeciaganie {
                if let Some(c) = p.czesc(&pr.oznaczenie) {
                    if let Some(s) = self.na_ekran(rect, [c.poz[0] + d[0], -(c.poz[1] + d[1]), pr.z]) {
                        painter.text(s + egui::vec2(12.0, -12.0), egui::Align2::LEFT_BOTTOM, format!("grupa ({})  dx={:.2} dy={:.2}", g.0.len() + g.1.len() + g.2.len(), d[0], d[1]), FontId::proportional(13.0), Color32::WHITE);
                    }
                }
            }
        } else if let Some(pr) = &self.przeciaganie {
            if let Some(c) = p.czesc(&pr.oznaczenie) {
                // podglad sciezek, ktore pojda za czescia (#10): od stalego konca do przesunietego padu
                // #19: tak samo jak w kicad::edycja - zablokowane tez, koniec stykajacy sie z padem tez
                for s in p.sciezki.iter().filter(|s| s.srodek.is_none()) {
                    let na_padzie = |e: [f64; 2]| c.pady.iter().any(|pd| pd.warstwy.contains(&s.warstwa) && kicad::polaczenia::w_padzie(e, pd, s.szer / 2.0 + 1e-4));
                    let (ra, rb) = (na_padzie(s.a), na_padzie(s.b));
                    if !ra && !rb { continue; }
                    let m = |e: [f64; 2], rusz: bool| if rusz { [e[0] + pr.przes[0], e[1] + pr.przes[1]] } else { e };
                    let (a, b) = (m(s.a, ra), m(s.b, rb));
                    let z = crate::scena::z_warstwy(p, &s.warstwa);
                    // #33, #41: jak prawdziwa sciezka po puszczeniu (kolor warstwy, okragle konce, perspektywa)
                    self.miedz_3d(&painter, rect, a, b, s.szer, z, edycja_sciezek::kolor_podgladu(&s.warstwa));
                }
                if let Some(s) = self.na_ekran(rect, [c.poz[0] + pr.przes[0], -(c.poz[1] + pr.przes[1]), pr.z]) {
                    painter.text(s + egui::vec2(12.0, -12.0), egui::Align2::LEFT_BOTTOM,
                        format!("{}  x={:.2} y={:.2}", pr.oznaczenie, c.poz[0] + pr.przes[0], c.poz[1] + pr.przes[1]), FontId::proportional(13.0), Color32::WHITE);
                }
            }
        }
    }
}

/// Co narysowac w klatce (kopia dla watku GL).
pub(super) struct Rysuj {
    warstwy: Vec<bool>,
    /// (od, ile, przesuniecie, wygaszona)
    czesci: Vec<(i32, i32, [f32; 3], bool)>,
    /// zakresy miedzi kazdej warstwy i otworow (od, ile, wygaszony); puste = calosc normalnie (#22)
    miedz: Vec<Vec<(i32, i32, bool)>>,
    otwory: Option<Vec<(i32, i32, bool)>>,
    linie_z: Option<Vec<(i32, i32, bool)>>,
    zazn_cz: Vec<(i32, i32, [f32; 3])>,
    krycie: f32,
    linie: bool,
    przes_podsw: [f32; 3],
    /// (#51) warstwy miedzi wygaszone w calosci (tryb "tylko warstwa robocza")
    warstwa_wyg: Vec<bool>,
    /// (#50) linie brakow spoza zaznaczenia ukryte zamiast wygaszonych
    braki_tylko: bool,
}

fn wgraj(gl: &eframe::glow::Context, g: &mut NaGpu, d: &mut DoWgrania) {
    let gpu = match g.gpu.take() { Some(x) => x, None => return };
    if let Some(sc) = d.scena.take() {
        for b in [g.laminat.take(), g.otwory.take(), g.czesci.take()].into_iter().flatten() { gpu.usun(gl, b); }
        for (_, b) in g.miedz.drain(..) { if let Some(b) = b { gpu.usun(gl, b); } }
        g.laminat = gpu.wgraj(gl, &sc.laminat);
        g.otwory = gpu.wgraj(gl, &sc.otwory);
        g.czesci = gpu.wgraj(gl, &sc.czesci);
        g.miedz = sc.miedz.iter().map(|(n, gr)| (n.clone(), gpu.wgraj(gl, gr))).collect();
    }
    if let Some(l) = d.linie.take() {
        if let Some(b) = g.linie.take() { gpu.usun(gl, b); }
        g.linie = gpu.wgraj(gl, &l);
    }
    if let Some(l) = d.podsw.take() {
        if let Some(b) = g.podsw.take() { gpu.usun(gl, b); }
        g.podsw = gpu.wgraj(gl, &l);
    }
    if let Some(l) = d.polacz.take() {
        if let Some(b) = g.polacz.take() { gpu.usun(gl, b); }
        g.polacz = gpu.wgraj(gl, &l);
    }
    g.gpu = Some(gpu);
}

fn rysuj_klatke(gl: &eframe::glow::Context, g: &NaGpu, vp: &[f32; 16], rot: &[f32; 9], oko: [f64; 3], r: &Rysuj) {
    let gpu = match &g.gpu { Some(x) => x, None => return };
    gpu.poczatek(gl, vp, rot, oko);
    // od dolu do gory: B.Cu ... F.Cu, otwory, czesci; potem przezroczysty laminat.
    // (#22) dwa przejscia: najpierw wszystko normalne, potem wygaszone bez zapisu glebi (prawidlowe przenikanie)
    let wyg = move |s: Styl| Styl { alfa: crate::wygaszanie::KRYCIE, zapis_glebi: false, ..s };
    for wygaszone in [false, true] {
        for (i, (_, b)) in g.miedz.iter().enumerate() {
            if !r.warstwy.get(i).copied().unwrap_or(true) { continue; }
            let b = match b { Some(b) => b, None => continue };
            let st = Styl { swiatlo: false, ..Default::default() };
            if r.warstwa_wyg.get(i).copied().unwrap_or(false) {
                if wygaszone { gpu.rysuj(gl, b, None, Styl { alfa: 0.12, zapis_glebi: false, ..st }); }
                continue;
            }
            match r.miedz.get(i) {
                Some(z) => for &(od, ile, w) in z { if w == wygaszone { gpu.rysuj(gl, b, Some((od, ile)), if w { wyg(st) } else { st }); } },
                None => if !wygaszone { gpu.rysuj(gl, b, None, st); },
            }
        }
        if let Some(b) = &g.otwory {
            match &r.otwory {
                Some(z) => for &(od, ile, w) in z { if w == wygaszone { gpu.rysuj(gl, b, Some((od, ile)), if w { wyg(Styl::default()) } else { Styl::default() }); } },
                None => if !wygaszone { gpu.rysuj(gl, b, None, Styl::default()); },
            }
        }
        if let Some(b) = &g.czesci {
            for &(od, ile, przes, w) in &r.czesci {
                if w != wygaszone { continue; }
                let st = Styl { przes, ..Default::default() };
                gpu.rysuj(gl, b, Some((od, ile)), if w { wyg(st) } else { st });
            }
            if !wygaszone {
                for &(od, ile, przes) in &r.zazn_cz {
                    gpu.rysuj(gl, b, Some((od, ile)), Styl { przes, barwa: [1.0, 0.65, 0.15, 0.45], ..Default::default() });
                }
            }
        }
    }
    if let Some(b) = &g.laminat { gpu.rysuj(gl, b, None, Styl { alfa: r.krycie, zapis_glebi: false, ..Default::default() }); }
    if let Some(b) = &g.polacz { gpu.rysuj(gl, b, None, Styl { glebia: false, swiatlo: false, alfa: 0.85, ..Default::default() }); }
    if let Some(b) = &g.podsw { gpu.rysuj(gl, b, None, Styl { glebia: false, swiatlo: false, alfa: 0.8, przes: r.przes_podsw, ..Default::default() }); }
    if r.linie {
        if let Some(b) = &g.linie {
            let st = Styl { glebia: false, swiatlo: false, ..Default::default() };
            match &r.linie_z {
                Some(z) => for &(od, ile, w) in z { if w && r.braki_tylko { continue; } gpu.rysuj(gl, b, Some((od, ile)), if w { Styl { alfa: crate::wygaszanie::KRYCIE, ..st } } else { st }); },
                None => gpu.rysuj(gl, b, None, st),
            }
        }
    }
}

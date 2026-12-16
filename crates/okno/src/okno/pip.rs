//! Schemat polaczen zaznaczonej czesci w prawej kolumnie (#7, od #12 w panelu zamiast okienka przy czesci) i numery nozek na plytce (#8).
//! Schemat jest rysowany z polaczen plytki, nie wycinany z arkusza KiCada: w tym projekcie arkusze lacza sie
//! wylacznie etykietami globalnymi (0 przewodow, 2026-12-14), wiec wycinek arkusza nie pokazalby, z czym czesc sie laczy.
//! Tu kazda nozka ma przewod do etykiety sieci, a za nia czesci po drugiej stronie (R, C, L, D... symbolem, uklady jako nozka).
use super::zaznaczenie::{DUZA_SIEC, TURKUS};
use super::*;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};

const WIERSZ: f32 = 20.0;
/// najwezszy schemat: ponizej tego panel przewija sie w bok
const SZER_MIN: f32 = 300.0;
const LINIA: Color32 = Color32::from_rgb(200, 205, 215);
const ZIELONY: Color32 = Color32::from_rgb(120, 200, 120);

/// Symbol czesci dwunozkowej po prefiksie oznaczenia (R, C, L, D, Y, FB).
fn rodzaj(oz: &str) -> &'static str {
    let lit: String = oz.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    match lit.as_str() { "R" => "R", "C" => "C", "L" => "L", "D" | "LED" => "D", "Y" | "X" => "Y", "FB" => "FB", _ => "" }
}

/// Maly symbol szerokosci 24 px, srodek w `s`, przewody na boki.
fn glyf(p: &egui::Painter, rodz: &str, s: Pos2, k: Color32) {
    let st = Stroke::new(1.3_f32, k);
    let l = |a: (f32, f32), b: (f32, f32)| p.line_segment([s + Vec2::new(a.0, a.1), s + Vec2::new(b.0, b.1)], st);
    match rodz {
        "R" => { l((-12.0, 0.0), (-7.0, 0.0)); l((7.0, 0.0), (12.0, 0.0)); p.rect_stroke(Rect::from_center_size(s, Vec2::new(14.0, 6.0)), 0.0, st); }
        "C" => { l((-12.0, 0.0), (-2.0, 0.0)); l((2.0, 0.0), (12.0, 0.0)); l((-2.0, -5.0), (-2.0, 5.0)); l((2.0, -5.0), (2.0, 5.0)); }
        "L" => {
            l((-12.0, 0.0), (-9.0, 0.0)); l((9.0, 0.0), (12.0, 0.0));
            for i in 0..3 {
                let c = -6.0 + i as f32 * 6.0;
                let pk: Vec<Pos2> = (0..=8).map(|j| { let a = std::f32::consts::PI * j as f32 / 8.0; s + Vec2::new(c - 3.0 * a.cos(), -3.0 * a.sin()) }).collect();
                p.add(egui::Shape::line(pk, st));
            }
        }
        "D" => {
            l((-12.0, 0.0), (12.0, 0.0));
            p.add(egui::Shape::convex_polygon(vec![s + Vec2::new(-4.0, -4.0), s + Vec2::new(-4.0, 4.0), s + Vec2::new(3.0, 0.0)], Color32::TRANSPARENT, st));
            l((3.0, -4.0), (3.0, 4.0));
        }
        "Y" => { l((-12.0, 0.0), (-5.0, 0.0)); l((5.0, 0.0), (12.0, 0.0)); l((-5.0, -5.0), (-5.0, 5.0)); l((5.0, -5.0), (5.0, 5.0)); p.rect_stroke(Rect::from_center_size(s, Vec2::new(5.0, 9.0)), 0.0, st); }
        "FB" => { l((-12.0, 0.0), (-6.0, 0.0)); l((6.0, 0.0), (12.0, 0.0)); p.rect_filled(Rect::from_center_size(s, Vec2::new(12.0, 6.0)), 1.0, k); }
        _ => { l((-12.0, 0.0), (-5.0, 0.0)); l((5.0, 0.0), (12.0, 0.0)); p.rect_stroke(Rect::from_center_size(s, Vec2::new(10.0, 10.0)), 0.0, st); }
    }
}

/// Symbol masy: kreska w dol i trzy poziome coraz krotsze.
fn masa(p: &egui::Painter, s: Pos2, k: Color32) {
    let st = Stroke::new(1.3_f32, k);
    p.line_segment([s, s + Vec2::new(0.0, 4.0)], st);
    for (i, w) in [8.0f32, 5.0, 2.0].iter().enumerate() {
        let y = 4.0 + i as f32 * 2.5;
        p.line_segment([s + Vec2::new(-w / 2.0 * 1.4, y), s + Vec2::new(w / 2.0 * 1.4, y)], st);
    }
}

/// Wiersz okienka: nozka z numerem, siec i to, co po drugiej stronie.
struct Nozka { nr: String, nazwa: String, typ: String, siec: String }

impl App {
    fn nozki_czesci(&self, c: &kicad::Czesc) -> Vec<Nozka> {
        let mut v: Vec<Nozka> = vec![];
        for pd in &c.pady {
            if pd.numer.is_empty() || v.iter().any(|x| x.nr == pd.numer) { continue; }
            let n = self.schemat.as_ref().and_then(|s| s.nozka(&c.oznaczenie, &pd.numer));
            // KiCad nadaje wolnym nozkom wlasna siec "unconnected-(U1-FB3-Pad4)" - w schemacie to krzyzyk, nie etykieta
            let siec = if pd.siec.starts_with("unconnected-") { String::new() } else { pd.siec.clone() };
            v.push(Nozka { nr: pd.numer.clone(), nazwa: n.map(|x| x.nazwa.clone()).unwrap_or_default(), typ: n.map(|x| x.typ.clone()).unwrap_or_default(), siec });
        }
        v.sort_by(|a, b| super::panele::naturalnie(&a.nr, &b.nr));
        v
    }

    /// Krotki opis czesci po drugiej stronie: "R5 10k" albo "U3.12 GPIO5".
    fn opis_sasiada(&self, oz: &str, nr: &str) -> (String, Option<String>) {
        let p = match &self.plytka { Some(p) => p, None => return (oz.into(), None) };
        let c = match p.czesc(oz) { Some(c) => c, None => return (oz.into(), None) };
        let mut numery: Vec<&str> = c.pady.iter().map(|x| x.numer.as_str()).collect();
        numery.sort();
        numery.dedup();
        if numery.len() == 2 && !rodzaj(oz).is_empty() {
            // dwunozkowa: wartosc i siec po drugiej stronie
            let druga = c.pady.iter().find(|x| x.numer != nr).map(|x| x.siec.clone());
            (format!("{oz} {}", c.wartosc), druga)
        } else {
            let naz = self.schemat.as_ref().and_then(|s| s.nozka(oz, nr)).map(|x| x.nazwa.clone()).unwrap_or_default();
            (if naz.is_empty() || naz == nr { format!("{oz}.{nr}") } else { format!("{oz}.{nr} {naz}") }, None)
        }
    }

    /// Schemat polaczen w prawej kolumnie pod opisem zaznaczonej czesci albo padu.
    /// Do 2026-12-14 bylo to okienko przyklejone do czesci na plytce; uzytkownik chce je w kolumnie po prawej (#12),
    /// bo okienko przy czesci zaslanialo plytke.
    /// Kolor etykiety sieci - ten sam podzial co kolory padow na plytce (#16, #17).
    fn kolor_sieci(&self, s: &str) -> Color32 {
        use kicad::sieci::RodzajSieci::*;
        match self.rodzaje_sieci.get(s).copied().unwrap_or_else(|| kicad::sieci::rodzaj_sieci(s)) {
            Masa => Color32::from_rgb(150, 150, 160),
            Zasilanie => Color32::from_rgb(240, 120, 90),
            Wrazliwa => Color32::from_rgb(200, 110, 255),
            Sygnal => Color32::from_rgb(110, 180, 250),
        }
    }

    pub(super) fn schemat_w_panelu(&mut self, ui: &mut egui::Ui) {
        if !self.pip { return; }
        let (oz, nr_zazn) = match &self.zazn { Some(Wybor::Czesc(o)) => (o.clone(), None), Some(Wybor::Pad(o, n)) => (o.clone(), Some(n.clone())), _ => return };
        let c = match self.plytka.as_ref().and_then(|p| p.czesc(&oz)) { Some(c) => c.clone(), None => return };
        let nozki = self.nozki_czesci(&c);
        let mut wybor: Option<Wybor> = None;
        let przewin = self.pip_przewiniete.as_ref() != self.zazn.as_ref();
        ui.separator();
        ui.label(RichText::new(format!("Schemat połączeń {}", c.oznaczenie)).strong());
        if self.schemat.is_none() {
            ui.label(RichText::new("Brak listy połączeń schematu - bez nazw nóżek i opisu").small().weak());
        }
        // zaznaczony pad: cala jego siec, wszystkie pady do polaczenia
        if let Some(nr) = &nr_zazn {
            let siec = c.pady.iter().find(|x| &x.numer == nr).map(|x| x.siec.clone()).filter(|s| !s.starts_with("unconnected-")).unwrap_or_default();
            let inne: Vec<(String, String)> = self.pady_sieci.get(&siec).map(|v| v.iter().filter(|k| !(k.0 == oz && &k.1 == nr)).cloned().collect()).unwrap_or_default();
            if siec.is_empty() {
                ui.label(RichText::new(format!("Nóżka {nr} nie jest podłączona")).weak());
            } else {
                ui.label(RichText::new(format!("Nóżka {nr} -> sieć {siec}: {} do połączenia (turkusowe na płytce)", inne.len())).color(Color32::from_rgb(TURKUS[0], TURKUS[1], TURKUS[2])));
                egui::ScrollArea::vertical().id_salt("pip_siec").max_height(70.0).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (o2, n2) in &inne {
                            let (t, _) = self.opis_sasiada(o2, n2);
                            if ui.small_button(t).on_hover_text("Pokaż tę nóżkę").clicked() { wybor = Some(Wybor::Pad(o2.clone(), n2.clone())); }
                        }
                    });
                });
            }
        }
        // schemat ma wlasne przewijanie, zeby notatki i DRC pod nim byly w zasiegu
        let wys = (ui.ctx().screen_rect().height() * 0.55).max(220.0);
        egui::Frame::none().fill(Color32::from_rgb(28, 30, 36)).inner_margin(4.0).show(ui, |ui| {
            egui::ScrollArea::both().id_salt("pip_nozki").max_height(wys).auto_shrink([false, true]).show(ui, |ui| {
                if let Some(w) = self.rysuj_schemat(ui, &c, &nozki, nr_zazn.as_deref(), przewin) { wybor = Some(w); }
            });
        });
        if przewin { self.pip_przewiniete = self.zazn.clone(); }
        if let Some(w) = wybor { self.zazn = Some(w); self.odswiez_podswietlenie(); }
    }

    /// Prostokat czesci z nozkami po prawej; kazda nozka: numer, przewod, etykieta sieci, czesci po drugiej stronie.
    fn rysuj_schemat(&self, ui: &mut egui::Ui, c: &kicad::Czesc, nozki: &[Nozka], nr_zazn: Option<&str>, przewin: bool) -> Option<Wybor> {
        let maks_nazwa = nozki.iter().map(|n| n.nazwa.chars().count()).max().unwrap_or(0) as f32;
        let szer_pud = (maks_nazwa * 6.6 + 14.0).clamp(36.0, 130.0);
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(SZER_MIN), nozki.len() as f32 * WIERSZ + 12.0), Sense::hover());
        let p = ui.painter_at(r);
        let pud = Rect::from_min_size(r.min + Vec2::new(4.0, 2.0), Vec2::new(szer_pud, nozki.len() as f32 * WIERSZ + 8.0));
        p.rect_filled(pud, 2.0, Color32::from_rgb(60, 55, 40));
        p.rect_stroke(pud, 2.0, Stroke::new(1.5_f32, Color32::from_rgb(200, 170, 90)));
        if nozki.len() == 2 && !rodzaj(&c.oznaczenie).is_empty() {
            glyf(&p, rodzaj(&c.oznaczenie), pud.center(), Color32::from_rgb(230, 200, 120));
        }
        let mala = FontId::proportional(11.0);
        let mut wybor = None;
        for (i, n) in nozki.iter().enumerate() {
            let y = pud.top() + 4.0 + WIERSZ * (i as f32 + 0.5);
            let wiersz = Rect::from_min_max(Pos2::new(r.left(), y - WIERSZ / 2.0), Pos2::new(r.right(), y + WIERSZ / 2.0));
            let zazn = nr_zazn == Some(n.nr.as_str());
            if zazn {
                p.rect_filled(wiersz, 2.0, Color32::from_rgba_unmultiplied(255, 150, 40, 50));
                if przewin { ui.scroll_to_rect(wiersz, Some(egui::Align::Center)); }
            }
            if !n.nazwa.is_empty() && n.nazwa != n.nr {
                p.text(Pos2::new(pud.right() - 4.0, y), Align2::RIGHT_CENTER, &n.nazwa, mala.clone(), Color32::from_rgb(235, 225, 200));
            }
            // nozka: kreska z numerem nad nia
            let x0 = pud.right();
            let x1 = x0 + 34.0;
            p.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(1.5_f32, LINIA));
            p.text(Pos2::new(x0 + 4.0, y - 1.0), Align2::LEFT_BOTTOM, &n.nr, FontId::proportional(10.0), ZIELONY);
            let mut x = x1;
            if n.siec.is_empty() {
                // niepodlaczona: krzyzyk jak w KiCadzie
                let k = Stroke::new(1.5_f32, Color32::from_rgb(220, 80, 80));
                p.line_segment([Pos2::new(x - 4.0, y - 4.0), Pos2::new(x + 4.0, y + 4.0)], k);
                p.line_segment([Pos2::new(x - 4.0, y + 4.0), Pos2::new(x + 4.0, y - 4.0)], k);
            } else {
                // etykieta sieci
                let ks = self.kolor_sieci(&n.siec);
                let g = p.layout_no_wrap(n.siec.clone(), mala.clone(), ks);
                let et = Rect::from_min_size(Pos2::new(x + 2.0, y - g.size().y / 2.0 - 2.0), g.size() + Vec2::new(8.0, 4.0));
                p.rect_stroke(et, 3.0, Stroke::new(1.0_f32, ks));
                p.galley(et.min + Vec2::new(4.0, 2.0), g, ks);
                x = et.right() + 4.0;
                let inne: Vec<(String, String)> = self.pady_sieci.get(&n.siec).map(|v| v.iter().filter(|k| k.0 != c.oznaczenie).cloned().collect()).unwrap_or_default();
                if inne.len() > DUZA_SIEC {
                    if n.siec.to_uppercase().contains("GND") { masa(&p, Pos2::new(x + 6.0, y - 5.0), ks); x += 14.0; }
                    p.text(Pos2::new(x + 2.0, y), Align2::LEFT_CENTER, format!("+{} padów", inne.len()), mala.clone(), Color32::GRAY);
                } else {
                    for (j, (o2, n2)) in inne.iter().enumerate() {
                        if x > r.right() - 70.0 {
                            p.text(Pos2::new(x + 2.0, y), Align2::LEFT_CENTER, format!("+{}", inne.len() - j), mala.clone(), Color32::GRAY);
                            break;
                        }
                        let (tekst, druga) = self.opis_sasiada(o2, n2);
                        let x_start = x;
                        p.line_segment([Pos2::new(x, y), Pos2::new(x + 6.0, y)], Stroke::new(1.0_f32, LINIA));
                        x += 6.0;
                        let dwu = druga.is_some();
                        if dwu { glyf(&p, rodzaj(o2), Pos2::new(x + 12.0, y), LINIA); x += 26.0; }
                        let rr = p.text(Pos2::new(x, y), Align2::LEFT_CENTER, &tekst, mala.clone(), Color32::from_rgb(TURKUS[0], TURKUS[1], TURKUS[2]));
                        x = rr.right() + 3.0;
                        if let Some(d) = druga {
                            // druga nozka R/C: dokad prowadzi (masa jako symbol)
                            if d.to_uppercase().contains("GND") { masa(&p, Pos2::new(x + 4.0, y - 5.0), self.kolor_sieci(&d)); x += 12.0; }
                            else if !d.is_empty() { let rr = p.text(Pos2::new(x, y), Align2::LEFT_CENTER, format!("-> {d}"), FontId::proportional(10.0), self.kolor_sieci(&d)); x = rr.right() + 3.0; }
                        }
                        let obszar = Rect::from_min_max(Pos2::new(x_start, y - WIERSZ / 2.0), Pos2::new(x, y + WIERSZ / 2.0));
                        if ui.interact(obszar, ui.id().with(("sasiad", i, j)), Sense::click()).on_hover_text("Pokaż tę nóżkę na płytce").clicked() {
                            wybor = Some(Wybor::Pad(o2.clone(), n2.clone()));
                        }
                        x += 8.0;
                    }
                }
            }
            // klik w nozke (prostokat, numer, etykieta) = zaznacz ten pad
            let lewa = Rect::from_min_max(Pos2::new(r.left(), y - WIERSZ / 2.0), Pos2::new(x1 + 60.0, y + WIERSZ / 2.0));
            let mut odp = ui.interact(lewa, ui.id().with(("nozka", i)), Sense::click());
            if !n.typ.is_empty() { odp = odp.on_hover_text(format!("nóżka {} {} ({})", n.nr, n.nazwa, n.typ)); }
            if odp.clicked() { wybor = Some(Wybor::Pad(c.oznaczenie.clone(), n.nr.clone())); }
        }
        wybor
    }

    /// Numery nozek na plytce przy zaznaczonej czesci albo padzie (#8); przy padzie tez opisy padow do polaczenia.
    /// Numer pokazujemy, gdy miesci sie miedzy sasiednimi padami (przy QFN dopiero po przyblizeniu).
    pub(super) fn numery_nozek(&self, painter: &egui::Painter, rect: Rect) {
        let p = match &self.plytka { Some(p) => p, None => return };
        let oz = match &self.zazn { Some(Wybor::Czesc(o)) | Some(Wybor::Pad(o, _)) => o.clone(), _ => return };
        let c = match p.czesc(&oz) { Some(c) => c, None => return };
        let px_mm = self.kamera.px_na_jedn(self.kamera.odl, rect.height() as f64);
        let przes = self.przes_czesci(&oz);
        let napis = |q: Pos2, t: &str, rozm: f32, k: Color32| {
            let g = painter.layout_no_wrap(t.to_string(), FontId::proportional(rozm), k);
            let r = Rect::from_center_size(q, g.size() + Vec2::new(4.0, 0.0));
            painter.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(0, 0, 0, 170));
            painter.galley(r.min + Vec2::new(2.0, 0.0), g, k);
        };
        // #14 (2026-12-14): przy numerze nazwa nozki ze schematu. Poziomy napis przy gestym QFN zaslanialby sasiednie
        // numery, wiec nazwa idzie jak w KiCadzie: obrocona wzdluz kierunku od srodka czesci do padu, na zewnatrz.
        // Pad w srodku (EP) ma nazwe obok numeru.
        let srodek = self.na_ekran(rect, [c.poz[0] + przes[0], -(c.poz[1] + przes[1]), crate::scena::z_warstwy(p, if c.spod { "B.Cu" } else { "F.Cu" })]);
        let mut byly: Vec<&str> = vec![];
        for (i, pd) in c.pady.iter().enumerate() {
            if byly.contains(&pd.numer.as_str()) { continue; }
            byly.push(&pd.numer);
            // odstep do najblizszego innego padu tej czesci
            let rozstaw = c.pady.iter().enumerate().filter(|(j, x)| *j != i && x.numer != pd.numer).map(|(_, x)| kicad::geometria::odl(x.poz, pd.poz)).fold(f64::MAX, f64::min);
            let miejsce = (rozstaw.min(3.0) * px_mm) as f32;
            let rozm = (miejsce * 0.75).min(13.0);
            if rozm < 7.0 { continue; }
            let z = crate::scena::z_warstwy(p, pd.warstwy.first().map(|s| s.as_str()).unwrap_or("F.Cu"));
            let q = match self.na_ekran(rect, [pd.poz[0] + przes[0], -(pd.poz[1] + przes[1]), z]) { Some(q) => q, None => continue };
            let zaz = matches!(&self.zazn, Some(Wybor::Pad(_, n)) if n == &pd.numer);
            let k = if zaz { Color32::from_rgb(255, 170, 60) } else { Color32::WHITE };
            let nazwa = self.schemat.as_ref().and_then(|s| s.nozka(&oz, &pd.numer)).map(|n| n.nazwa.clone())
                .filter(|n| !n.is_empty() && n != &pd.numer && n != "~").unwrap_or_default();
            let kn = Color32::from_rgb(235, 225, 170);
            let fn_ = FontId::proportional((rozm * 0.85).max(8.0));
            let kier = srodek.map(|s| q - s).filter(|v| v.length() > 6.0).map(|v| v.normalized());
            match (nazwa.is_empty(), kier) {
                (false, None) => {
                    // pad w srodku: "41 EP" poziomo
                    let mut job = egui::text::LayoutJob::default();
                    job.append(&pd.numer, 0.0, egui::TextFormat::simple(FontId::proportional(rozm), k));
                    job.append(&nazwa, 4.0, egui::TextFormat::simple(fn_, kn));
                    let g = painter.layout_job(job);
                    let r = Rect::from_center_size(q, g.size() + Vec2::new(4.0, 0.0));
                    painter.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(0, 0, 0, 170));
                    painter.galley(r.min + Vec2::new(2.0, 0.0), g, k);
                }
                (false, Some(d)) => {
                    napis(q, &pd.numer, rozm, k);
                    let g = painter.layout_no_wrap(nazwa.clone(), fn_, kn);
                    let (w, h) = (g.size().x, g.size().y);
                    let start = q + d * (rozm * 0.9 + 4.0);
                    let mut kat = d.y.atan2(d.x);
                    // napis zawsze czytelny (nie do gory nogami): w lewo piszemy od konca
                    let poz0 = if d.x < 0.0 { kat += std::f32::consts::PI; start + d * w } else { start };
                    let dol = Vec2::new(-kat.sin(), kat.cos());
                    let poz = poz0 - dol * (h / 2.0);
                    let tlo = [poz, poz + Vec2::angled(kat) * w, poz + Vec2::angled(kat) * w + dol * h, poz + dol * h];
                    painter.add(egui::Shape::convex_polygon(tlo.to_vec(), Color32::from_rgba_unmultiplied(0, 0, 0, 150), Stroke::NONE));
                    painter.add(egui::epaint::TextShape::new(poz, g, kn).with_angle(kat));
                }
                _ => napis(q, &pd.numer, rozm, k),
            }
        }
        // zaznaczony pad: opisy padow, z ktorymi ma sie polaczyc
        if matches!(self.zazn, Some(Wybor::Pad(..))) {
            let inne = self.polaczone_pady();
            if inne.len() > 40 || px_mm < 3.0 { return; }
            for (o2, n2) in inne {
                if let Some(pd) = p.czesc(&o2).and_then(|x| x.pady.iter().find(|x| x.numer == n2)) {
                    let z = crate::scena::z_warstwy(p, pd.warstwy.first().map(|s| s.as_str()).unwrap_or("F.Cu"));
                    if let Some(q) = self.na_ekran(rect, [pd.poz[0], -pd.poz[1], z]) {
                        napis(q + Vec2::new(0.0, -12.0), &format!("{o2}.{n2}"), 11.0, Color32::from_rgb(TURKUS[0], TURKUS[1], TURKUS[2]));
                    }
                }
            }
        }
    }
}

//! Zaznaczony element: podswietlenie, opis (dla czlowieka i agenta), dzialania (obrot, strona, ukrycie, usuniecie)
//! i cel notatki "do poprawy".
use super::*;
use crate::scena::{obrys_padu, odcinek, z_warstwy, Wierz};
use praca::notatki::Cel;

const POMARANCZ: [u8; 4] = [255, 150, 40, 255];
/// Pady, z ktorymi laczy sie zaznaczenie (#6): turkus, zeby odroznic je od samej zaznaczonej czesci.
pub(super) const TURKUS: [u8; 4] = [40, 210, 255, 255];
/// Sieci z wieksza liczba padow (masa, zasilanie) przy zaznaczonej CZESCI nie swieca, bo zapalilyby pol plytki;
/// przy zaznaczonym PADZIE swieca zawsze - wtedy chodzi wlasnie o to, dokad poprowadzic sciezke (#6, 2026-12-14).
pub(super) const DUZA_SIEC: usize = 12;

impl App {
    /// Pady innych miejsc, z ktorymi bezposrednio laczy sie zaznaczona czesc albo pad (ta sama siec) (#6).
    pub(super) fn polaczone_pady(&self) -> Vec<(String, String)> {
        let p = match &self.plytka { Some(p) => p, None => return vec![] };
        let mut o: Vec<(String, String)> = vec![];
        let mut dodaj = |siec: &str, bez_duzych: bool, pomin: &dyn Fn(&(String, String)) -> bool| {
            if siec.is_empty() { return; }
            if let Some(v) = self.pady_sieci.get(siec) {
                if bez_duzych && v.len() > DUZA_SIEC { return; }
                for k in v { if !pomin(k) && !o.contains(k) { o.push(k.clone()); } }
            }
        };
        match &self.zazn {
            Some(Wybor::Czesc(oz)) => {
                if let Some(c) = p.czesc(oz) {
                    for pd in &c.pady { dodaj(&pd.siec, true, &|k| &k.0 == oz); }
                }
            }
            Some(Wybor::Pad(oz, nr)) => {
                if let Some(pd) = p.czesc(oz).and_then(|c| c.pady.iter().find(|x| &x.numer == nr)) {
                    dodaj(&pd.siec, false, &|k| &k.0 == oz && &k.1 == nr);
                }
            }
            _ => {}
        }
        o
    }

    /// Podswietlenie padow polaczonych z zaznaczeniem - osobna grupa, bo nie jedzie razem z przeciagana czescia.
    pub(super) fn grupa_polaczonych(&self) -> Grupa {
        let mut g = Grupa::default();
        let p = match &self.plytka { Some(p) => p, None => return g };
        for (oz, nr) in self.polaczone_pady() {
            let c = match p.czesc(&oz) { Some(c) => c, None => continue };
            for pd in c.pady.iter().filter(|x| x.numer == nr) {
                for w in &pd.warstwy {
                    let (pk, z) = (obrys_padu(pd), z_warstwy(p, w));
                    let n = [0.0, 0.0, 1.0];
                    for i in 1..pk.len().saturating_sub(1) {
                        for q in [pk[0], pk[i], pk[i + 1]] { g.wierz.push(Wierz { p: [q[0] as f32, -q[1] as f32, z as f32], n, k: TURKUS }); }
                    }
                }
            }
        }
        g
    }

    pub(super) fn grupa_podswietlenia(&self) -> Grupa {
        let mut g = Grupa::default();
        let p = match &self.plytka { Some(p) => p, None => return g };
        let mut plaski = |pk: Vec<[f64; 2]>, z: f64| {
            let n = [0.0, 0.0, 1.0];
            for i in 1..pk.len().saturating_sub(1) {
                for q in [pk[0], pk[i], pk[i + 1]] { g.wierz.push(Wierz { p: [q[0] as f32, -q[1] as f32, z as f32], n, k: POMARANCZ }); }
            }
        };
        // #15: wszystkie zaznaczone (Ctrl+klik), nie tylko ostatni
        for w in self.zazn.iter().chain(self.zazn_wiele.iter()) {
        match w {
            Wybor::Sciezka(u) => {
                // #24: cala sciezka (drzewko odcinkow i lukow), nie tylko klikniety segment
                let d = kicad::sciezki::drzewo(p, u);
                for s in p.sciezki.iter().filter(|s| d.contains(&s.uuid)) {
                    let z = z_warstwy(p, &s.warstwa);
                    let pk = match s.srodek { Some(m) => kicad::geometria::luk_punkty(s.a, m, s.b, 10.0), None => vec![s.a, s.b] };
                    for w in pk.windows(2) { plaski(odcinek(w[0], w[1], s.szer + 0.06), z); }
                }
            }
            Wybor::Przelotka(u) => {
                if let Some(v) = p.przelotki.iter().find(|v| &v.uuid == u) {
                    let pk: Vec<[f64; 2]> = (0..20).map(|i| { let a = i as f64 * std::f64::consts::TAU / 20.0; [v.poz[0] + (v.srednica / 2.0 + 0.05) * a.cos(), v.poz[1] + (v.srednica / 2.0 + 0.05) * a.sin()] }).collect();
                    plaski(pk.clone(), p.grubosc / 2.0 + 0.03);
                    plaski(pk, -p.grubosc / 2.0 - 0.03);
                }
            }
            Wybor::Czesc(oz) => {
                if let Some(c) = p.czesc(oz) {
                    for pd in &c.pady { for w in &pd.warstwy { plaski(obrys_padu(pd), z_warstwy(p, w)); } }
                }
            }
            Wybor::Pad(oz, nr) => {
                if let Some(pd) = p.czesc(oz).and_then(|c| c.pady.iter().find(|x| &x.numer == nr)) {
                    for w in &pd.warstwy { plaski(obrys_padu(pd), z_warstwy(p, w)); }
                }
            }
            _ => {}
        }
        }
        g
    }

    /// Cel notatki z zaznaczenia.
    pub(super) fn cel_zaznaczenia(&self) -> Option<Cel> { self.cel_wyboru(self.zazn.as_ref()?) }

    pub(super) fn cel_wyboru(&self, w: &Wybor) -> Option<Cel> {
        let p = self.plytka.as_ref()?;
        let t = p.grubosc;
        Some(match w {
            Wybor::Czesc(oz) => {
                let c = p.czesc(oz)?;
                Cel { rodzaj: "czesc".into(), oznaczenie: oz.clone(), uuid: c.uuid.clone(), punkt: [c.poz[0], c.poz[1], if c.spod { -t / 2.0 - 1.0 } else { t / 2.0 + 1.0 }], warstwa: if c.spod { "B".into() } else { "F".into() }, ..Default::default() }
            }
            Wybor::Pad(oz, nr) => {
                let pd = p.czesc(oz)?.pady.iter().find(|x| &x.numer == nr)?;
                Cel { rodzaj: "pad".into(), oznaczenie: format!("{oz}.{nr}"), siec: pd.siec.clone(), punkt: [pd.poz[0], pd.poz[1], z_warstwy(p, pd.warstwy.first()?)], warstwa: pd.warstwy.join(","), ..Default::default() }
            }
            Wybor::Sciezka(u) => {
                let s = p.sciezki.iter().find(|s| &s.uuid == u)?;
                Cel { rodzaj: "sciezka".into(), uuid: u.clone(), siec: s.siec.clone(), warstwa: s.warstwa.clone(), punkt: [(s.a[0] + s.b[0]) / 2.0, (s.a[1] + s.b[1]) / 2.0, z_warstwy(p, &s.warstwa)], ..Default::default() }
            }
            Wybor::Przelotka(u) => {
                let v = p.przelotki.iter().find(|v| &v.uuid == u)?;
                Cel { rodzaj: "przelotka".into(), uuid: u.clone(), siec: v.siec.clone(), punkt: [v.poz[0], v.poz[1], t / 2.0], ..Default::default() }
            }
            Wybor::Brak(i) => {
                let b = self.braki.get(*i)?;
                Cel { rodzaj: "polaczenie".into(), siec: b.siec.clone(), oznaczenie: format!("{} - {}", b.a.opis, b.b.opis), punkt: [(b.a.poz[0] + b.b.poz[0]) / 2.0, (b.a.poz[1] + b.b.poz[1]) / 2.0, t / 2.0], ..Default::default() }
            }
            Wybor::Miejsce(q, spod) => Cel { rodzaj: "miejsce".into(), warstwa: if *spod { "B".into() } else { "F".into() }, punkt: [q[0], q[1], if *spod { -t / 2.0 } else { t / 2.0 }], ..Default::default() },
        })
    }

    /// Dodaje notatke do zaznaczonego elementu.
    pub(super) fn dodaj_notatke(&mut self) {
        let tekst = self.pole_uwagi.trim().to_string();
        let (s, cel) = match (&self.sciezka, self.cel_zaznaczenia()) { (Some(s), Some(c)) => (s.clone(), c), _ => return };
        if tekst.is_empty() { return; }
        let k = &self.kamera;
        let n = praca::notatki::Notatka { nr: self.notatki.nastepny_nr(), tekst, stan: "otwarta".into(), odpowiedz: String::new(), cel, kamera: Some([k.yaw, k.pitch, k.cel[0], k.cel[1], k.cel[2], k.odl]) };
        self.notatki.notatki.push(n);
        match self.notatki.zapisz(&s) {
            Ok(()) => { self.notatki_mtime = App::mtime(&praca::notatki::sciezka(&s)); self.pole_uwagi.clear(); }
            Err(e) => self.pokaz(e),
        }
    }

    /// Obrot zaznaczonej czesci o kat (stopnie).
    pub(super) fn obroc_zaznaczona(&mut self, o: f64) {
        if let Some(Wybor::Czesc(oz)) = self.zazn.clone() {
            if let Some(c) = self.plytka.as_ref().and_then(|p| p.czesc(&oz)) {
                let kat = c.kat + o;
                self.zmien(vec![kicad::Zmiana::Czesc { oznaczenie: oz, x: None, y: None, kat: Some(kat), spod: None }]);
            }
        }
    }

    pub(super) fn odwroc_zaznaczona(&mut self) {
        if let Some(Wybor::Czesc(oz)) = self.zazn.clone() {
            if let Some(c) = self.plytka.as_ref().and_then(|p| p.czesc(&oz)) {
                let spod = !c.spod;
                if self.zmien(vec![kicad::Zmiana::Czesc { oznaczenie: oz.clone(), x: None, y: None, kat: None, spod: Some(spod) }]) {
                    self.pokaz(format!("{oz} przeniesiona na {}", if spod { "spód (B)" } else { "górę (F)" }));
                }
            }
        }
    }

    pub(super) fn usun_zaznaczone(&mut self) {
        // #24/#25: zaznaczone wierzcholki - scalenie odcinkow; inaczej cala sciezka
        if matches!(self.zazn, Some(Wybor::Sciezka(_))) {
            let w = self.wybrane_wierzcholki();
            if !w.is_empty() { self.usun_wierzcholki(w); return; }
            let z: Vec<kicad::Zmiana> = self.drzewo_zazn().into_iter().map(|s| kicad::Zmiana::Usun { uuid: s.uuid }).collect();
            if self.zmien(z) { self.zazn = None; self.odswiez_podswietlenie(); }
            return;
        }
        let u = match &self.zazn { Some(Wybor::Przelotka(u)) => u.clone(), _ => return };
        if self.zmien(vec![kicad::Zmiana::Usun { uuid: u }]) { self.zazn = None; self.odswiez_podswietlenie(); }
    }

    pub(super) fn ukryj_zaznaczona(&mut self) {
        if let Some(Wybor::Czesc(oz)) = self.zazn.clone() {
            self.widok.przelacz(&oz);
            self.zapisz_widok();
            self.zazn = None;
        }
    }

    /// Opis zaznaczenia: (krotki do rozmowy, pelny dla agenta). Wszystkie zaznaczone elementy (#15).
    pub(super) fn opis_zaznaczenia(&self) -> Option<(String, String)> {
        let mut krotkie = vec![];
        let mut pelne = vec![];
        for w in self.zazn_wiele.iter().chain(self.zazn.iter()) {
            let c = match self.cel_wyboru(w) { Some(c) => c, None => continue };
            krotkie.push(match w {
                Wybor::Czesc(oz) => oz.clone(),
                Wybor::Pad(oz, nr) => format!("{oz}.{nr}"),
                Wybor::Sciezka(_) => format!("ścieżka {}", c.siec),
                Wybor::Przelotka(_) => format!("przelotka {}", c.siec),
                Wybor::Brak(_) => format!("połączenie {}", c.siec),
                Wybor::Miejsce(..) => "miejsce".into(),
            });
            pelne.push(c.opis());
        }
        if krotkie.is_empty() { return None; }
        Some((krotkie.join(", "), format!("W oknie zaznaczone ({}): {}.", pelne.len(), pelne.join("; "))))
    }

    /// (#35) Elementy w ramce na ekranie. W prawo: tylko te w calosci w srodku; w lewo: tez przeciete.
    /// Czesci tylko ze strony widocznej z kamery; sciezka liczy sie raz (cale drzewo, jak przy kliknieciu).
    pub(super) fn elementy_w_ramce(&self, rect: egui::Rect, a: egui::Pos2, b: egui::Pos2) -> Vec<Wybor> {
        let p = match &self.plytka { Some(p) => p, None => return vec![] };
        let r = egui::Rect::from_two_pos(a, b);
        let cale = b.x >= a.x;
        let t = p.grubosc / 2.0;
        let od_spodu = self.kamera.oko()[2] < 0.0;
        // punkty obiektu na ekranie -> czy lapie sie do ramki
        let lapie = |pk: &[[f64; 3]]| {
            let e: Vec<Option<egui::Pos2>> = pk.iter().map(|q| self.na_ekran(rect, [q[0], -q[1], q[2]])).collect();
            if cale { e.iter().all(|x| x.map(|x| r.contains(x)).unwrap_or(false)) } else { e.iter().any(|x| x.map(|x| r.contains(x)).unwrap_or(false)) }
        };
        let mut o = vec![];
        for c in &p.czesci {
            if c.spod != od_spodu || !self.widok.widoczna(&c.oznaczenie) { continue; }
            let z = if c.spod { -t } else { t };
            let [x0, y0, x1, y1] = c.korpus;
            let mut pk: Vec<[f64; 3]> = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [(x0 + x1) / 2.0, (y0 + y1) / 2.0]].iter()
                .map(|q| { let s = kicad::geometria::obroc(*q, c.kat); [c.poz[0] + s[0], c.poz[1] + s[1], z] }).collect();
            if !cale { pk = vec![pk[4]]; }
            if lapie(&pk) { o.push(Wybor::Czesc(c.oznaczenie.clone())); }
        }
        let mut drzewa: std::collections::HashSet<String> = Default::default();
        for s in &p.sciezki {
            if drzewa.contains(&s.uuid) { continue; }
            let z = crate::scena::z_warstwy(p, &s.warstwa);
            let mut pk = vec![[s.a[0], s.a[1], z], [s.b[0], s.b[1], z]];
            if let Some(m) = s.srodek { pk.push([m[0], m[1], z]); }
            if !cale { for i in 1..8 { let f = i as f64 / 8.0; pk.push([s.a[0] + (s.b[0] - s.a[0]) * f, s.a[1] + (s.b[1] - s.a[1]) * f, z]); } }
            if lapie(&pk) {
                for u in kicad::sciezki::drzewo(p, &s.uuid) { drzewa.insert(u); }
                o.push(Wybor::Sciezka(s.uuid.clone()));
            }
        }
        for v in &p.przelotki {
            if lapie(&[[v.poz[0], v.poz[1], if od_spodu { -t } else { t }]]) { o.push(Wybor::Przelotka(v.uuid.clone())); }
        }
        o
    }

    /// (#35) Zaznacza elementy z ramki; z Ctrl dokłada do tego, co juz zaznaczone.
    pub(super) fn zaznacz_ramka(&mut self, rect: egui::Rect, a: egui::Pos2, b: egui::Pos2, dodaj: bool) {
        let nowe = self.elementy_w_ramce(rect, a, b);
        let mut wszystkie: Vec<Wybor> = if dodaj { self.zazn_wiele.iter().chain(self.zazn.iter()).cloned().collect() } else { vec![] };
        for w in nowe { if !wszystkie.contains(&w) { wszystkie.push(w); } }
        self.zazn = wszystkie.pop();
        self.zazn_wiele = wszystkie;
        self.wierz_zazn.clear();
        self.odswiez_podswietlenie();
    }

    /// (#35) Zaznacza elementy grupy (pomija te, ktorych juz nie ma na plytce).
    pub(super) fn zaznacz_grupe(&mut self, i: usize) {
        let mut w: Vec<Wybor> = match self.grupy.get(i) { Some(g) => g.elementy.iter().filter(|w| self.cel_wyboru(w).is_some()).cloned().collect(), None => return };
        self.zazn = w.pop();
        self.zazn_wiele = w;
        self.wierz_zazn.clear();
        self.odswiez_podswietlenie();
    }

    /// (#35) Grupy dla agenta: nazwa i opisy elementow, zeby uzytkownik mogl pisac "przesun grupe antena".
    pub(super) fn opis_grup(&self) -> Option<String> {
        if self.grupy.is_empty() { return None; }
        let linie: Vec<String> = self.grupy.iter().map(|g| {
            let el: Vec<String> = g.elementy.iter().filter_map(|w| self.cel_wyboru(w)).take(80).map(|c| c.opis()).collect();
            format!("- \"{}\" ({}): {}", g.nazwa, el.len(), el.join("; "))
        }).collect();
        Some(format!("Grupy zaznaczeń zapisane przez użytkownika w oknie (może się do nich odwoływać nazwą):\n{}", linie.join("\n")))
    }

    /// (#42) Przesuniecie zaznaczenia strzalka: kierunek ekranu (prawo / gora), krok = oczko siatki, Shift x10.
    /// Patrzac od spodu lewo-prawo jest w lustrze, wiec x odwrocony - strzalka w prawo idzie w prawo na ekranie.
    pub(super) fn przesun_zaznaczenie_o(&mut self, kier: [f64; 2], duzy: bool) {
        let p = match &self.plytka { Some(p) => p, None => return };
        let mut g: (Vec<String>, Vec<String>, Vec<String>) = (vec![], vec![], vec![]);
        for w in self.zazn_wiele.iter().chain(self.zazn.iter()) {
            match w {
                Wybor::Czesc(o) | Wybor::Pad(o, _) => if !g.0.contains(o) { g.0.push(o.clone()) },
                Wybor::Sciezka(u) => g.1.push(u.clone()),
                Wybor::Przelotka(u) => g.2.push(u.clone()),
                _ => {}
            }
        }
        if g.0.is_empty() && g.1.is_empty() && g.2.is_empty() { return; }
        let krok = self.widok.siatka * if duzy { 10.0 } else { 1.0 };
        let sx = if self.kamera.oko()[2] < 0.0 { -1.0 } else { 1.0 };
        let d = [kier[0] * krok * sx, kier[1] * krok];
        match kicad::sciezki::przesun_grupe(p, &g.0, &g.1, &g.2, d) {
            Ok(z) => { self.zmien(z); }
            Err(e) => self.pokaz(e),
        }
    }

    /// Ctrl+klik: dodaje element do zaznaczenia albo go z niego zdejmuje (#15).
    pub(super) fn przelacz_w_zaznaczeniu(&mut self, w: Wybor) {
        if self.zazn.as_ref() == Some(&w) {
            self.zazn = self.zazn_wiele.pop();
        } else if let Some(i) = self.zazn_wiele.iter().position(|x| x == &w) {
            self.zazn_wiele.remove(i);
        } else {
            if let Some(stary) = self.zazn.take() { self.zazn_wiele.push(stary); }
            self.zazn = Some(w);
        }
    }
}

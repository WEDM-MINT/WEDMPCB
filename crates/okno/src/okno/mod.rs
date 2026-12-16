//! Okno WEDMPCB: stan programu i kolejnosc rysowania w klatce. Plik plytki jest jedynym zrodlem prawdy -
//! okno czyta go po kazdej zmianie (swojej, agenta albo KiCada) i nic nie trzyma poza nim (poza widokiem).
//! Czesci okna: `widok3d` (mysz, GL, nakladki), `panele` (warstwy, czesci, zaznaczenie, notatki, DRC),
//! `trasa` (rysowanie sciezek), `agent` (rozmowa z agentem), `modele` (modele 3D w tle).
mod agent;
mod automat;
mod edycja_sciezek;
mod modele;
mod obrys;
mod panele;
mod pip;
mod propozycja;
mod trasa;
mod widok3d;
mod wybor_agenta;
mod wygody_ui;
mod zaznaczenie;

use crate::gl::{Bufor, Gpu};
use crate::kamera::Kamera;
use crate::scena::{Grupa, ModelLokalny, Scena};
use crate::wskazywanie::Wybor;
use eframe::egui;
use eframe::egui_glow;
use kicad::polaczenia::Brak;
use kicad::Plytka;
use praca::kicad_cli::Drc;
use praca::notatki::Notatki;
use praca::reguly::Reguly;
use praca::widok::Widok;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Opcje z wiersza polecen (zrzut dla agenta, sprawdzanie).
#[derive(Clone, Debug, Default)]
pub struct Opcje {
    pub zrzut: Option<PathBuf>,
    pub ukryte: bool,
    pub panele: bool,
    /// izo, gora, dol, przod, tyl, lewy, prawy
    pub widok: Option<String>,
    pub zaznacz: Option<String>,
    pub notatka: Option<u32>,
    /// przy zrzucie: czesci jako bryly (szybciej, bez KiCada)
    pub bez_modeli: bool,
}

/// Bufory na GPU (zyja w watku rysowania).
#[derive(Default)]
pub(crate) struct NaGpu {
    gpu: Option<Gpu>,
    laminat: Option<Bufor>,
    miedz: Vec<(String, Option<Bufor>)>,
    otwory: Option<Bufor>,
    czesci: Option<Bufor>,
    linie: Option<Bufor>,
    podsw: Option<Bufor>,
    /// pady polaczone z zaznaczeniem (#6)
    polacz: Option<Bufor>,
}

/// Dane czekajace na wgranie w nastepnej klatce.
#[derive(Default)]
pub(crate) struct DoWgrania {
    scena: Option<Scena>,
    linie: Option<Grupa>,
    podsw: Option<Grupa>,
    polacz: Option<Grupa>,
}

/// Przeciaganie czesci mysza.
pub(crate) struct Przeciaganie {
    oznaczenie: String, start: [f64; 2], przes: [f64; 2], z: f64,
    /// (#37) przesuwana cala grupa: czesci, sciezki, przelotki (puste = tylko `oznaczenie`)
    grupa: Option<(Vec<String>, Vec<String>, Vec<String>)>,
}

pub struct App {
    sciezka: Option<PathBuf>,
    /// (#45, 2026-12-16) Arc: panele biora `clone()` co klatke, a kopia calej plytki kosztowala czas przy kazdym odrysowaniu
    plytka: Option<Arc<Plytka>>,
    blad: Option<String>,
    mtime: Option<SystemTime>,
    braki: Vec<Brak>,
    modele: HashMap<String, ModelLokalny>,
    rx_modele: Option<mpsc::Receiver<modele::Wynik>>,
    /// czesci, ktore byly na plytce przy eksporcie modeli (nowa czesc = nowy eksport)
    znane_modele: std::collections::HashSet<String>,
    modele_uwagi: Vec<String>,
    widok: Widok,
    widok_mtime: Option<SystemTime>,
    notatki: Notatki,
    notatki_mtime: Option<SystemTime>,
    drc: Option<Drc>,
    rx_drc: Option<mpsc::Receiver<Result<Drc, String>>>,
    reguly: Reguly,
    /// obwiednie czesci do wskazywania: (oznaczenie, pierwszy wierzcholek, liczba, min, max)
    zakresy: Vec<(String, i32, i32, [f64; 3], [f64; 3])>,
    /// kawalki miedzi i otworow po sieciach - do wygaszania niepolaczonych (#22)
    kawalki_miedzi: Vec<Vec<crate::scena::Kawalek>>,
    kawalki_otworow: Vec<crate::scena::Kawalek>,
    obw: ([f64; 3], [f64; 3]),
    gpu: Arc<Mutex<NaGpu>>,
    do_wgrania: Arc<Mutex<DoWgrania>>,
    blad_gl: Arc<Mutex<Option<String>>>,
    kamera: Kamera,
    obrot_zalegly: (f64, f64),
    /// (#62) os i znak kierunku obrotu ustalone na poczatku ciagniecia
    obrot_start: Option<(Option<[f64; 3]>, f64)>,
    anim: Option<([f64; 6], [f64; 6], Instant)>,
    manip: Option<crate::manipulator::Wspolny>,
    ruch_m: Option<crate::manipulator::Ruch>,
    dopasowano: bool,
    aspekt: f64,
    zazn: Option<Wybor>,
    zazn_drc: Option<usize>,
    przeciaganie: Option<Przeciaganie>,
    trasa: Option<trasa::Trasa>,
    /// warstwa, na ktorej rysujemy nowe sciezki
    warstwa_robocza: String,
    pole_uwagi: String,
    filtr_czesci: String,
    agent: praca::agent::Wspolny,
    /// (#74) modele z kont uzytkownika, pytane w tle
    modele_agenta: wybor_agenta::ModeleAgenta,
    pole_agenta: String,
    /// (#63) propozycja agenta czekajaca na zatwierdzenie
    propozycja: Option<propozycja::Propozycja>,
    /// #15: dodatkowe elementy zaznaczone Ctrl+klik (zazn = ostatnio klikniety); ida razem z wiadomoscia do agenta
    zazn_wiele: Vec<Wybor>,
    /// (#35) zaznaczanie ramka: miejsce wcisniecia i czy dodawac do zaznaczenia (Ctrl)
    ramka: Option<(egui::Pos2, bool)>,
    /// (#35) nazwane grupy zaznaczen plytki (plik grupy.json obok plytki) i nazwa wpisana dla nowej
    grupy: Vec<crate::grupy::Grupa>,
    grupy_dla: Option<PathBuf>,
    nazwa_grupy: String,
    /// (#39) tryb edycji ksztaltu plytki, zaznaczony naroznik, przeciaganie uchwytu, promien w panelu
    tryb_obrysu: bool,
    obrys_zazn: Option<usize>,
    ed_obrysu: Option<obrys::EdObrysu>,
    promien_obrysu: f64,
    /// (#42) strzalki zabrane z wejscia egui: (kierunek, Shift)
    strzalki: Vec<([f64; 2], bool)>,
    /// (#36) poprawki nadrukow z pliku nadruki.txt (czytane co 2 s)
    nadruki_popr: HashMap<String, Option<crate::nadruki::Nadruk>>,
    nadruki_czas: Option<Instant>,
    /// #15: wiadomosci wpisane, gdy agent pracuje - ida razem po jego skonczeniu (jak w WEDMCAD)
    kolejka: Vec<String>,
    kolejka_zazn: Option<(String, String)>,
    komunikat: Option<(String, Instant)>,
    opcje: Opcje,
    start: Instant,
    ramki: u32,
    zrzut_zazadany: bool,
    _znacznik: Option<praca::pliki::ZnacznikOkna>,
    ostatnie_sprawdzenie: Instant,
    /// opisy czesci i nazwy nozek ze schematu (#9); None = brak listy polaczen
    schemat: Option<kicad::schemat::Schemat>,
    rx_schemat: Option<mpsc::Receiver<Result<kicad::schemat::Schemat, String>>>,
    sprawdzenie_schematu: Instant,
    /// siec -> pady (oznaczenie, numer), liczone przy kazdym wczytaniu plytki (#6)
    pady_sieci: HashMap<String, Vec<(String, String)>>,
    /// #16/#17: masa, zasilanie, wrazliwa, sygnal - kolory padow, linii i etykiet schematu
    rodzaje_sieci: HashMap<String, kicad::sieci::RodzajSieci>,
    /// #21: kolizje sciezek i przelotek z cudza miedzia (uuid, opis, miejsce) i zbior uuid w kolizji
    kolizje: Vec<(String, String, [f64; 2])>,
    /// (#33) kawalki w kolizji: (uuid, od, do) - na plytce zaznaczane tylko one
    kolizje_zakresy: Vec<(String, [f64; 2], [f64; 2])>,
    kolizyjne: std::collections::HashSet<String>,
    /// #20: przeciaganie uchwytu sciezki, wartosci z panelu sciezki
    ed_sciezki: Option<edycja_sciezek::EdSciezki>,
    /// zaznaczone wierzcholki calej sciezki (#24) i ciagniecie zoltej kropki naroznikow
    wierz_zazn: Vec<[f64; 2]>,
    ciag_naroz: Option<edycja_sciezek::CiagNaroz>,
    szer_sciezki: f64,
    szer_dla: String,
    wartosc_naroznika: f64,
    /// (#53) okienko szukania Ctrl+F
    szukaj_otwarte: bool,
    szukaj_tekst: String,
    szukaj_fokus: bool,
    /// (#56) tryb pomiaru (M)
    pomiar: Option<wygody_ui::Pomiar>,
    /// (#57) sciaga klawiszy F1
    sciaga: bool,
    /// (#4, #52) praca w tle (wylewki, Freerouting): kanal, opis postepu, ostatni raport, opcje
    rx_tlo: Option<mpsc::Receiver<automat::Tlo>>,
    tlo_opis: String,
    tlo_raport: Option<String>,
    fr_wewnetrzne: bool,
    fr_optymalizacja: bool,
    /// (#58) ukladanie w siatke: kolumny i przerwa (mm)
    rozstaw_kolumny: usize,
    rozstaw_odstep: f64,
    /// (#55) gdzie i od kiedy kursor stoi - dymek po chwili
    dymek_od: Option<(egui::Pos2, Instant)>,
    /// schemat w okienku obok zaznaczonej czesci (#7)
    pip: bool,
    /// zaznaczenie, dla ktorego okienko juz przewinelo sie do wybranej nozki
    pip_przewiniete: Option<Wybor>,
}

const TLO: egui::Color32 = egui::Color32::from_rgb(38, 40, 46);

impl App {
    pub fn nowy(sciezka: Option<PathBuf>, opcje: Opcje) -> App {
        let mut a = App {
            sciezka: None, plytka: None, blad: None, mtime: None, braki: vec![], modele: HashMap::new(), rx_modele: None, znane_modele: Default::default(), modele_uwagi: vec![],
            widok: Widok::default(), widok_mtime: None, notatki: Notatki::default(), notatki_mtime: None, drc: None, rx_drc: None, reguly: Reguly::default(),
            zakresy: vec![], kawalki_miedzi: vec![], kawalki_otworow: vec![], obw: ([0.0; 3], [10.0; 3]), gpu: Default::default(), do_wgrania: Default::default(), blad_gl: Default::default(),
            kamera: Kamera::nowa(), obrot_zalegly: (0.0, 0.0), obrot_start: None, anim: None, manip: None, ruch_m: None, dopasowano: false, aspekt: 1.6,
            zazn: None, zazn_drc: None, przeciaganie: None, trasa: None, warstwa_robocza: "F.Cu".into(), pole_uwagi: String::new(), filtr_czesci: String::new(),
            agent: Arc::new(Mutex::new(praca::agent::Przebieg { wybor: praca::agenci::WyborAgenta::wczytaj(), ..Default::default() })), modele_agenta: Default::default(), pole_agenta: String::new(), propozycja: None, zazn_wiele: vec![], ramka: None, grupy: vec![], grupy_dla: None, nazwa_grupy: String::new(), tryb_obrysu: false, obrys_zazn: None, ed_obrysu: None, promien_obrysu: 2.0, strzalki: vec![], nadruki_popr: HashMap::new(), nadruki_czas: None, kolejka: vec![], kolejka_zazn: None, komunikat: None, opcje, start: Instant::now(), ramki: 0, zrzut_zazadany: false,
            _znacznik: None, ostatnie_sprawdzenie: Instant::now(),
            schemat: None, rx_schemat: None, sprawdzenie_schematu: Instant::now(), pady_sieci: HashMap::new(), rodzaje_sieci: HashMap::new(), kolizje: vec![], kolizje_zakresy: vec![], kolizyjne: Default::default(), ed_sciezki: None, wierz_zazn: vec![], ciag_naroz: None, szer_sciezki: 0.2, szer_dla: String::new(), wartosc_naroznika: 0.5, pip: true, pip_przewiniete: None,
            szukaj_otwarte: false, szukaj_tekst: String::new(), szukaj_fokus: false, pomiar: None, sciaga: false, dymek_od: None, rozstaw_kolumny: 4, rozstaw_odstep: 0.5, rx_tlo: None, tlo_opis: String::new(), tlo_raport: None, fr_wewnetrzne: false, fr_optymalizacja: false,
        };
        if let Some(s) = sciezka { a.otworz(s); }
        a
    }

    fn otworz(&mut self, s: PathBuf) {
        let s = praca::system::pelna(&s);
        if self.opcje.zrzut.is_none() {
            praca::pliki::zapamietaj(&s);
            self._znacznik = Some(praca::pliki::ZnacznikOkna::zaloz(&s));
        }
        self.sciezka = Some(s.clone());
        self.widok = Widok::wczytaj(&s);
        self.notatki = Notatki::wczytaj(&s);
        self.drc = praca::kicad_cli::wczytaj_drc(&s);
        self.reguly = Reguly::wczytaj(&s);
        self.modele.clear();
        self.dopasowano = false;
        self.zazn = None;
        self.zazn_wiele.clear();
        self.schemat = praca::schemat::wczytaj(&s);
        self.odswiez_schemat_gdy_trzeba();
        // (#63) okno zamkniete w trakcie pracy agenta moglo zostawic odlozona kopie bez zmian
        if self.opcje.zrzut.is_none() { praca::pliki::propozycja_posprzataj(&s); }
        self.wczytaj_plytke();
        if !self.opcje.bez_modeli { self.rx_modele = Some(modele::wczytaj_w_tle(&s, false)); }
    }

    /// Schemat nowszy niz lista polaczen -> nowa lista w tle (kicad-cli), zeby nazwy nozek byly aktualne (#9).
    fn odswiez_schemat_gdy_trzeba(&mut self) {
        let s = match &self.sciezka { Some(s) => s.clone(), None => return };
        if self.rx_schemat.is_some() || self.opcje.zrzut.is_some() || !praca::schemat::nieaktualna(&s) { return; }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(praca::schemat::odswiez(&s)); });
        self.rx_schemat = Some(rx);
    }

    fn mtime(p: &std::path::Path) -> Option<SystemTime> { std::fs::metadata(p).and_then(|m| m.modified()).ok() }

    /// Czyta plik plytki i przebudowuje scene.
    fn wczytaj_plytke(&mut self) {
        let s = match &self.sciezka { Some(s) => s.clone(), None => return };
        self.mtime = Self::mtime(&s);
        match std::fs::read_to_string(&s).map_err(|e| e.to_string()).and_then(|t| Plytka::z_tekstu(&t)) {
            Ok(p) => {
                self.braki = kicad::polaczenia::braki(&p, None);
                let kz = kicad::kolizje::kolizje_wszystkich_zakresy(&p, self.reguly.min_przeswit);
                self.kolizje_zakresy = kz.iter().map(|(u, _, a, b)| (u.clone(), *a, *b)).collect();
                self.kolizje = kz.into_iter().map(|(u, t, a, _)| (u, t, a)).collect();
                self.kolizyjne = self.kolizje.iter().map(|k| k.0.clone()).collect();
                self.pady_sieci = kicad::polaczenia::pady_wg_sieci(&p);
                self.rodzaje_sieci = kicad::sieci::rodzaje(&p);
                self.plytka = Some(Arc::new(p));
                self.blad = None;
                // zaznaczenie znika, gdy elementu juz nie ma
                if let Some(p) = &self.plytka {
                    let jest = |z: &Wybor| match z {
                        Wybor::Czesc(o) | Wybor::Pad(o, _) => p.czesc(o).is_some(),
                        Wybor::Sciezka(u) => p.sciezki.iter().any(|x| &x.uuid == u),
                        Wybor::Przelotka(u) => p.przelotki.iter().any(|x| &x.uuid == u),
                        Wybor::Brak(_) => false,
                        Wybor::Miejsce(..) => true,
                    };
                    if self.zazn.as_ref().map(|z| !jest(z)).unwrap_or(false) { self.zazn = None; }
                    self.zazn_wiele.retain(|z| jest(z));
                }
                // nowe czesci (po zmianie schematu) - modele od nowa; czesci bez pliku modelu nie wymuszaja eksportu
                if let Some(p) = &self.plytka {
                    let nowa = !self.znane_modele.is_empty() && p.czesci.iter().any(|c| !self.znane_modele.contains(&c.oznaczenie));
                    if nowa && self.rx_modele.is_none() && !self.opcje.bez_modeli {
                        self.rx_modele = Some(modele::wczytaj_w_tle(&s, true));
                    }
                }
                self.odswiez_propozycje();
                self.przebuduj();
            }
            Err(e) => self.blad = Some(e),
        }
    }

    fn przebuduj(&mut self) {
        let p = match &self.plytka { Some(p) => p, None => return };
        let sc = crate::scena::zbuduj(p, &crate::scena::Ustawienia { wylewki: self.widok.wylewki, bryly: self.widok.bryly, modele: &self.modele, zasilanie: self.widok.zasilanie });
        self.zakresy = sc.zakresy.clone();
        self.kawalki_miedzi = sc.kawalki_miedzi.clone();
        self.kawalki_otworow = sc.kawalki_otworow.clone();
        self.obw = sc.obw;
        let linie = self.linie_brakow();
        let mut d = self.do_wgrania.lock().unwrap_or_else(|e| e.into_inner());
        d.scena = Some(sc);
        d.linie = Some(linie);
        drop(d);
        self.odswiez_podswietlenie();
    }

    fn linie_brakow(&self) -> Grupa {
        let mut g = Grupa { wierz: vec![], linie: true };
        let p = match &self.plytka { Some(p) => p, None => return g };
        for b in &self.braki {
            let z = |k: &kicad::polaczenia::Koniec| crate::scena::z_warstwy(p, k.warstwy.first().map(|s| s.as_str()).unwrap_or("F.Cu"));
            // #17: linia wrazliwej sieci (zegar, RF, szybka) fioletowa - widac ja, zanim zacznie sie prowadzenie
            let k = if self.widok.zasilanie && self.rodzaje_sieci.get(&b.siec) == Some(&kicad::sieci::RodzajSieci::Wrazliwa) { [200, 100, 255, 230] } else { [225, 225, 200, 150] };
            for (q, zz) in [(b.a.poz, z(&b.a)), (b.b.poz, z(&b.b))] {
                g.wierz.push(crate::scena::Wierz { p: [q[0] as f32, -q[1] as f32, zz as f32], n: [0.0, 0.0, 1.0], k });
            }
        }
        g
    }

    /// Co pol sekundy: czy plik plytki, notatek albo widoku zmienil sie na dysku (agent, KiCad).
    fn sprawdz_pliki(&mut self) {
        if self.ostatnie_sprawdzenie.elapsed() < Duration::from_millis(400) { return; }
        self.ostatnie_sprawdzenie = Instant::now();
        let s = match &self.sciezka { Some(s) => s.clone(), None => return };
        if Self::mtime(&s) != self.mtime { self.wczytaj_plytke(); }
        if self.sprawdzenie_schematu.elapsed() > Duration::from_secs(5) {
            self.sprawdzenie_schematu = Instant::now();
            self.odswiez_schemat_gdy_trzeba();
        }
        let n = Self::mtime(&praca::notatki::sciezka(&s));
        if n != self.notatki_mtime { self.notatki_mtime = n; self.notatki = Notatki::wczytaj(&s); }
        let w = Self::mtime(&praca::widok::sciezka(&s));
        if w != self.widok_mtime {
            self.widok_mtime = w;
            let nowy = Widok::wczytaj(&s);
            if nowy != self.widok {
                let przebuduj = nowy.wylewki != self.widok.wylewki || nowy.bryly != self.widok.bryly;
                self.widok = nowy;
                if przebuduj { self.przebuduj(); }
            }
        }
    }

    fn zapisz_widok(&mut self) {
        if let Some(s) = &self.sciezka {
            self.widok.zapisz(s);
            self.widok_mtime = Self::mtime(&praca::widok::sciezka(s));
        }
    }

    /// Zmiana plytki z okna: ta sama droga co agent (`praca::pliki::zmien`).
    fn zmien(&mut self, z: Vec<kicad::Zmiana>) -> bool {
        let s = match &self.sciezka { Some(s) => s.clone(), None => return false };
        match praca::pliki::zmien(&s, &z) {
            Ok(()) => {
                let p0 = self.plytka.clone();
                self.wczytaj_plytke();
                // nowa miedz dotyka cudzej sieci -> od razu ostrzezenie (2026-12-13, nie czekac na DRC)
                if let (Some(p0), Some(p)) = (&p0, &self.plytka) {
                    let k = kicad::kolizje::po_zmianie(p0, p, self.reguly.min_przeswit);
                    if !k.is_empty() { self.pokaz(format!("Uwaga, możliwe zwarcie: {}", k.join("; "))); }
                }
                true
            }
            Err(e) => { self.pokaz(e); false }
        }
    }

    fn pokaz(&mut self, t: impl Into<String>) { self.komunikat = Some((t.into(), Instant::now())); }

    fn cofnij(&mut self) {
        if let Some(s) = self.sciezka.clone() {
            match praca::pliki::cofnij(&s) {
                Ok(_) => { self.wczytaj_plytke(); self.pokaz("Cofnięto ostatnią zmianę"); }
                Err(e) => self.pokaz(e),
            }
        }
    }

    /// (#54) Ponow cofnieta zmiane (stos w praca::pliki; nowa zmiana go kasuje).
    pub(super) fn ponow(&mut self) {
        if let Some(s) = self.sciezka.clone() {
            match praca::pliki::ponow(&s) {
                Ok(_) => { self.wczytaj_plytke(); self.pokaz("Ponowiono cofniętą zmianę"); }
                Err(e) => self.pokaz(e),
            }
        }
    }

    pub(crate) fn odswiez_podswietlenie(&mut self) {
        let g = self.grupa_podswietlenia();
        let pol = self.grupa_polaczonych();
        let mut d = self.do_wgrania.lock().unwrap_or_else(|e| e.into_inner());
        d.podsw = Some(g);
        d.polacz = Some(pol);
    }

    fn zrzut_do_pliku(&mut self, ctx: &egui::Context) {
        let sciezka = match &self.opcje.zrzut { Some(s) => s.clone(), None => return };
        let gotowe = self.rx_modele.is_none() && self.plytka.is_some() && self.ramki > 4;
        if gotowe && !self.zrzut_zazadany { self.zrzut_zazadany = true; ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot); }
        let obrazy: Vec<Arc<egui::ColorImage>> = ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }).collect());
        if let Some(img) = obrazy.first() {
            let (w, h) = (img.size[0] as u32, img.size[1] as u32);
            let mut b = Vec::with_capacity((w * h * 4) as usize);
            for p in &img.pixels { b.extend_from_slice(&[p.r(), p.g(), p.b(), p.a()]); }
            match image::RgbaImage::from_raw(w, h, b).map(|im| im.save(&sciezka)) {
                Some(Ok(_)) => eprintln!("zrzut: {}", sciezka.display()),
                _ => eprintln!("zrzut nie zapisany"),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.start.elapsed() > Duration::from_secs(60) {
            eprintln!("zrzut: przekroczono czas");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

impl eframe::App for App {
    /// (#42, 2026-12-14) Strzalki przy zaznaczeniu przesuwaja element. egui uzywa ich do przechodzenia
    /// fokusem po przyciskach (wtedy skroty() milkna), wiec zabieram je z wejscia, zanim egui je zobaczy -
    /// tylko gdy cos jest zaznaczone i nie piszesz w polu tekstowym.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if (self.zazn.is_none() && self.zazn_wiele.is_empty()) || ctx.wants_keyboard_input() || self.trasa.is_some() { return; }
        let mut kolejka = vec![];
        raw.events.retain(|e| match e {
            egui::Event::Key { key, pressed, modifiers, .. } if matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowRight | egui::Key::ArrowUp | egui::Key::ArrowDown) => {
                if *pressed {
                    let d = match key { egui::Key::ArrowLeft => [-1.0, 0.0], egui::Key::ArrowRight => [1.0, 0.0], egui::Key::ArrowUp => [0.0, -1.0], _ => [0.0, 1.0] };
                    kolejka.push((d, modifiers.shift));
                }
                false
            }
            _ => true,
        });
        self.strzalki.extend(kolejka);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ramki += 1;
        if self.manip.is_none() && self.opcje.zrzut.is_none() { self.manip = Some(crate::manipulator::uruchom(ctx.clone())); }
        // modele 3D z KiCada gotowe
        if let Some(rx) = &self.rx_modele {
            match rx.try_recv() {
                Ok(Ok((m, uwagi, znane))) => { self.modele = m; self.modele_uwagi = uwagi; self.znane_modele = znane; self.rx_modele = None; self.przebuduj(); }
                Ok(Err(e)) => { self.rx_modele = None; self.pokaz(format!("Modele 3D: {e}")); }
                Err(mpsc::TryRecvError::Disconnected) => self.rx_modele = None,
                Err(_) => ctx.request_repaint_after(Duration::from_millis(100)),
            }
        }
        if let Some(rx) = &self.rx_schemat {
            match rx.try_recv() {
                Ok(Ok(s)) => { self.schemat = Some(s); self.rx_schemat = None; }
                Ok(Err(e)) => { self.rx_schemat = None; self.pokaz(e); }
                Err(mpsc::TryRecvError::Disconnected) => self.rx_schemat = None,
                Err(_) => ctx.request_repaint_after(Duration::from_millis(200)),
            }
        }
        if let Some(rx) = &self.rx_drc {
            if let Ok(w) = rx.try_recv() {
                self.rx_drc = None;
                match w {
                    Ok(d) => { let n = d.naruszenia.len(); self.drc = Some(d); self.pokaz(format!("DRC: {n} naruszeń")); }
                    Err(e) => self.pokaz(e),
                }
            } else { ctx.request_repaint_after(Duration::from_millis(200)); }
        }
        self.odbierz_tlo(ctx);
        self.sprawdz_pliki();
        if self.opcje.zrzut.is_none() { ctx.request_repaint_after(Duration::from_millis(500)); }
        let pelne = self.opcje.zrzut.is_none() || self.opcje.panele;
        if pelne {
            self.pasek_gorny(ctx);
            if self.sciezka.is_some() {
                self.panel_lewy(ctx);
                self.panel_prawy(ctx);
            }
        }
        if self.sciezka.is_none() && self.opcje.zrzut.is_none() {
            self.ekran_startowy(ctx);
        } else {
            self.widok_3d(ctx);
        }
        if self.opcje.zrzut.is_none() { self.okno_szukaj(ctx); self.okno_sciagi(ctx); }
        self.skroty(ctx);
        self.zrzut_do_pliku(ctx);
    }
}

pub fn uruchom(sciezka: Option<PathBuf>, opcje: Opcje) -> Result<(), String> {
    let mut vp = egui::ViewportBuilder::default().with_inner_size([1400.0, 860.0]).with_title("WEDMPCB").with_app_id("wedmpcb");
    if let Ok(img) = image::load_from_memory(include_bytes!("../../assets/ikona.png")) {
        let img = img.to_rgba8();
        let (w, h) = img.dimensions();
        vp = vp.with_icon(Arc::new(egui::IconData { rgba: img.into_raw(), width: w, height: h }));
    }
    if opcje.ukryte {
        vp = vp.with_inner_size([1000.0, 760.0]).with_position([-6000.0, -6000.0]).with_decorations(false).with_taskbar(false);
    }
    let natywne = eframe::NativeOptions { viewport: vp, depth_buffer: 24, multisampling: 4, renderer: eframe::Renderer::Glow, ..Default::default() };
    eframe::run_native("WEDMPCB", natywne, Box::new(move |cc| {
        // (#73) kolory napisow dobrane do ciemnego tla; Windows z jasnym motywem dawal zolte napisy na bialym
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        Ok(Box::new(App::nowy(sciezka, opcje)))
    })).map_err(|e| format!("okno: {e}"))
}

#[allow(unused)]
fn _uzyj(_: egui_glow::CallbackFn) {}

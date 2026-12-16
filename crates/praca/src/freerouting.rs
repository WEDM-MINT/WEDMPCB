//! #4 (2026-12-14): prowadzenie wybranych sieci autorouterem Freerouting (lokalnie, `freerouting-cli`).
//! Droga: kopia robocza plytki -> eksport DSN z pcbnew (Flatpak) -> DSN przerobiony tak, ze router widzi tylko wybrane
//! sieci i dozwolone warstwy -> Freerouting z limitem czasu -> wlasny parser SES -> nowe sciezki i przelotki przez
//! `pliki::zmien` (historia, cofanie jednym krokiem, reszta pliku bajt w bajt - zasady 1 i 3 z docs/BUDOWA.md).
//! Dlaczego przerabiamy DSN, a nie opcje Freeroutingu: CLI nie ma "trasuj tylko te sieci"; sieci niewybrane traca
//! przynaleznosc do sieci (ich pady i sciezki staja sie przeszkodami), wiec router ich nie rusza ani nie laczy.
use crate::kicad_cli::{bezwzgl, kopia_robocza, python_pcbnew};
use kicad::{Plytka, Zmiana};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Gdzie jest `freerouting-cli`: zmienna WEDMPCB_FREEROUTING, potem PATH, potem `~/.local/bin` i dysk WEDM
/// (#70: u innych osob nie ma folderu WEDM).
fn program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("WEDMPCB_FREEROUTING") { return Some(PathBuf::from(p)).filter(|p| p.is_file()); }
    let h = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join("freerouting-cli"))
        .chain([h.join(".local/bin/freerouting-cli"), h.join("WEDM/APLIKACJE/freerouting/cli/freerouting-cli")])
        .find(|p| p.is_file())
}

#[derive(Clone, Debug, Default)]
pub struct Raport {
    /// (siec, brakujace polaczenia przed, po)
    pub sieci: Vec<(String, usize, usize)>,
    /// ile polaczen przybylo (suma przed - suma po)
    pub poprowadzone: usize,
    /// ile brakujacych polaczen zostalo w wybranych sieciach
    pub pozostalo: usize,
    pub odcinkow: usize,
    pub przelotek: usize,
    pub czas_s: f64,
    pub uwagi: Vec<String>,
}

impl Raport {
    pub fn tekst(&self) -> String {
        let mut o = format!("Freerouting: poprowadzono {} połączeń, zostało {} (odcinków {}, przelotek {}), {:.0} s.\n", self.poprowadzone, self.pozostalo, self.odcinkow, self.przelotek, self.czas_s);
        for (s, a, b) in &self.sieci { o.push_str(&format!("  {s}: braki {a} -> {b}\n")); }
        for u in &self.uwagi { o.push_str(&format!("UWAGA: {u}\n")); }
        o
    }
}

// ---------------------------------------------------------------- DSN

/// Nazwa sieci jak w DSN KiCada ("/" -> "{slash}").
fn nazwa_dsn(n: &str) -> String { n.replace('/', "{slash}") }
fn nazwa_z_dsn(n: &str) -> String { n.replace("{slash}", "/") }

/// Zmiana nawiasow w linii (nawiasy w cudzyslowie nie licza sie - nazwy w rodzaju "unconnected-(U13-NC-Pad8)").
fn balans(l: &str) -> i32 {
    let (mut b, mut w) = (0, false);
    for c in l.chars() { match c { '"' => w = !w, '(' if !w => b += 1, ')' if !w => b -= 1, _ => {} } }
    b
}

/// Pierwszy token tekstu: (surowy, bez cudzyslowu, reszta). None gdy zaczyna sie od nawiasu albo koniec.
fn token(s: &str) -> Option<(&str, String, &str)> {
    let s = s.trim_start();
    let c = s.chars().next()?;
    if c == '(' || c == ')' { return None; }
    if c == '"' {
        let k = s[1..].find('"').map(|i| i + 1)?;
        return Some((&s[..=k], s[1..k].to_string(), &s[k + 1..]));
    }
    let k = s.find(|c: char| c.is_whitespace() || c == '(' || c == ')').unwrap_or(s.len());
    Some((&s[..k], s[..k].to_string(), &s[k..]))
}

fn dsn_cytuj(n: &str) -> String { if n.chars().any(|c| c.is_whitespace() || c == '(' || c == ')' || c == '"') { format!("\"{n}\"") } else { n.to_string() } }

/// Prostokat obejmujacy `(boundary (path pcb 0 x y ...))` z DSN: (xmin, ymin, xmax, ymax) w jednostkach DSN.
fn obrys_dsn(dsn: &str) -> Option<(f64, f64, f64, f64)> {
    let b = dsn.find("(boundary")?;
    let p = b + dsn[b..].find("(path")?;
    let koniec = p + dsn[p..].find(')')?;
    let l: Vec<f64> = dsn[p + 5..koniec].split_whitespace().skip(2).filter_map(|x| x.parse().ok()).collect();
    if l.len() < 4 { return None; }
    let xs = l.iter().step_by(2).copied();
    let ys = l.iter().skip(1).step_by(2).copied();
    Some((xs.clone().fold(f64::MAX, f64::min), ys.clone().fold(f64::MAX, f64::min), xs.fold(f64::MIN, f64::max), ys.fold(f64::MIN, f64::max)))
}

/// DSN dla Freeroutingu: tylko wybrane sieci (reszta = przeszkody), tylko dozwolone warstwy, istniejace sciezki chronione.
/// Warstwy niedozwolone dostaja typ `power` (router ich nie uzywa) - jak w generatorze plytki (2026-12-13: sygnaly
/// puszczone po In1 ciely mase pod torem RF).
pub fn przygotuj_dsn(dsn: &str, sieci: &[String], dozwolone: &[String]) -> Result<String, String> {
    let wybrane: Vec<String> = sieci.iter().map(|s| nazwa_dsn(s)).collect();
    let wybrana = |n: &str| wybrane.iter().any(|w| w == n);
    let linie: Vec<&str> = dsn.lines().collect();
    let mut o: Vec<String> = Vec::with_capacity(linie.len());
    let mut sekcja = String::new();
    let mut i = 0;
    let blok = |i: usize| -> usize { let mut b = 0; let mut j = i; loop { b += balans(linie[j]); if b <= 0 || j + 1 >= linie.len() { return j; } j += 1; } };
    let mut widziane_sieci = 0;
    // (2026-12-14, #4) Freerouting traktuje warstwe "power" bez planu jak sygnalowa (ostrzezenie w dzienniku), a keepout
    // na calej warstwie zabija tez przelotki. Dziala: warstwa power + plan zbudowany z pustej sieci-zaslepki.
    let (mut zablokowane, mut z_planem): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let (mut gdzie_plany, mut gdzie_siec) = (None, None);
    while i < linie.len() {
        let l = linie[i];
        let t = l.trim_start();
        let wc = l.len() - t.len();
        if wc == 2 && t.starts_with('(') {
            sekcja = t[1..].split(|c: char| c.is_whitespace() || c == '(' || c == ')').next().unwrap_or("").to_string();
        }
        if wc == 4 && sekcja == "structure" && t.starts_with("(layer ") {
            let nazwa = token(&t[7..]).map(|x| x.1).unwrap_or_default();
            o.push(l.to_string());
            if let Some(n) = linie.get(i + 1) {
                if n.trim() == "(type signal)" && !dozwolone.iter().any(|d| *d == nazwa) { zablokowane.push(nazwa); o.push(n.replace("signal", "power")); i += 2; continue; }
            }
            i += 1; continue;
        }
        if wc == 4 && sekcja == "structure" && t.starts_with("(plane ") {
            let n = token(&t[7..]).map(|x| x.1).unwrap_or_default();
            let k = blok(i);
            if wybrana(&n) {
                if let Some(w) = t.find("(polygon ").and_then(|p| token(&t[p + 9..])) { z_planem.push(w.1); }
                for j in i..=k { o.push(linie[j].to_string()); }
            }
            i = k + 1; continue;
        }
        if wc == 4 && sekcja == "structure" && gdzie_plany.is_none() && (t.starts_with("(via ") || t.starts_with("(rule")) { gdzie_plany = Some(o.len()); }
        if wc == 2 && sekcja == "network" && t.starts_with("(network") { o.push(l.to_string()); gdzie_siec = Some(o.len()); i += 1; continue; }
        if wc == 4 && sekcja == "network" && t.starts_with("(net ") {
            let n = token(&t[5..]).map(|x| x.1).unwrap_or_default();
            let k = blok(i);
            if wybrana(&n) { widziane_sieci += 1; for j in i..=k { o.push(linie[j].to_string()); } }
            i = k + 1; continue;
        }
        if wc == 4 && sekcja == "network" && t.starts_with("(class ") {
            let k = blok(i);
            let tekst = linie[i..=k].join("\n");
            let mut reszta = &tekst[tekst.find("(class ").unwrap() + 7..];
            let (_, nazwa_klasy, r) = token(reszta).ok_or("DSN: klasa bez nazwy")?;
            reszta = r;
            let mut zostaje: Vec<&str> = vec![];
            while let Some((surowy, n, r)) = token(reszta) { if wybrana(&n) { zostaje.push(surowy); } reszta = r; }
            if !zostaje.is_empty() { o.push(format!("    (class {} {}{}", dsn_cytuj(&nazwa_klasy), zostaje.join(" "), reszta)); }
            i = k + 1; continue;
        }
        if wc == 4 && sekcja == "wiring" && (t.starts_with("(wire") || t.starts_with("(via")) {
            // szczegol: (net X) i (type route|fix|protect) na koncu linii
            let mut nowa = l.to_string();
            let siec = nowa.find("(net ").and_then(|p| token(&nowa[p + 5..]).map(|x| (p, x.1)));
            let wybrany = siec.as_ref().map(|(_, n)| wybrana(n)).unwrap_or(false);
            if let Some((p, _)) = &siec {
                if !wybrany { let k = nowa[*p..].find(')').map(|x| x + p + 1).unwrap_or(nowa.len()); nowa.replace_range(*p..k, ""); }
            }
            nowa = nowa.replace("(type route)", if wybrany { "(type protect)" } else { "(type fix)" });
            o.push(nowa);
            i += 1; continue;
        }
        o.push(l.to_string());
        i += 1;
    }
    if widziane_sieci == 0 { return Err("żadna z wybranych sieci nie występuje w eksporcie DSN".into()); }
    // plany-zaslepki: najpierw plany (pozniejszy indeks), potem siec (wczesniejszy), zeby indeksy sie nie przesunely
    let brak_planu: Vec<&String> = zablokowane.iter().filter(|w| !z_planem.contains(w)).collect();
    if !brak_planu.is_empty() {
        let (gp, gs) = (gdzie_plany.ok_or("DSN: brak miejsca na plany")?, gdzie_siec.ok_or("DSN: brak sekcji network")?);
        // prostokat obejmujacy obrys plytki (z zapasem 1 mm)
        let (x0, y0, x1, y1) = obrys_dsn(dsn).ok_or("DSN: brak obrysu płytki")?;
        let (x0, y0, x1, y1) = (x0 - 1000.0, y0 - 1000.0, x1 + 1000.0, y1 + 1000.0);
        let plany: Vec<String> = brak_planu.iter().map(|w| format!("    (plane WEDMPCB_BLOK (polygon {w} 0  {x0} {y1}  {x1} {y1}  {x1} {y0}  {x0} {y0}  {x0} {y1}))")).collect();
        o.splice(gp..gp, plany);
        o.splice(gs..gs, ["    (net WEDMPCB_BLOK".to_string(), "      (pins )".to_string(), "    )".to_string()]);
    }
    let mut w = o.join("\n");
    w.push('\n');
    Ok(w)
}

// ---------------------------------------------------------------- SES

#[derive(Debug, Clone, PartialEq)]
pub enum S { L(Vec<S>), A(String) }

impl S {
    fn nazwa(&self) -> &str { match self { S::L(v) => match v.first() { Some(S::A(a)) => a, _ => "" }, _ => "" } }
    fn dzieci(&self) -> &[S] { match self { S::L(v) => v, _ => &[] } }
    fn atom(&self, i: usize) -> Option<&str> { match self.dzieci().get(i) { Some(S::A(a)) => Some(a), _ => None } }
    fn dziecko(&self, n: &str) -> Option<&S> { self.dzieci().iter().find(|d| d.nazwa() == n) }
    fn wszystkie<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a S> + 'a { self.dzieci().iter().filter(move |d| d.nazwa() == n) }
}

pub fn czytaj_s(t: &str) -> Result<S, String> {
    let mut stos: Vec<Vec<S>> = vec![];
    let mut wynik: Option<S> = None;
    let b: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            '(' => { stos.push(vec![]); i += 1; }
            ')' => {
                let v = stos.pop().ok_or("SES: nadmiarowy nawias")?;
                let s = S::L(v);
                match stos.last_mut() { Some(p) => p.push(s), None => wynik = Some(s) }
                i += 1;
            }
            '"' => {
                let mut j = i + 1;
                while j < b.len() && b[j] != '"' { j += 1; }
                let a: String = b[i + 1..j.min(b.len())].iter().collect();
                stos.last_mut().ok_or("SES: tekst poza nawiasem")?.push(S::A(a));
                i = j + 1;
            }
            c if c.is_whitespace() => i += 1,
            _ => {
                let mut j = i;
                while j < b.len() && !b[j].is_whitespace() && b[j] != '(' && b[j] != ')' { j += 1; }
                let a: String = b[i..j].iter().collect();
                stos.last_mut().ok_or("SES: tekst poza nawiasem")?.push(S::A(a));
                i = j;
            }
        }
    }
    if !stos.is_empty() { return Err("SES: brakuje nawiasu zamykającego".into()); }
    wynik.ok_or_else(|| "SES: pusty plik".into())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drut { pub warstwa: String, pub szer: f64, pub punkty: Vec<[f64; 2]> }
#[derive(Clone, Debug, PartialEq)]
pub struct Via { pub nazwa: String, pub poz: [f64; 2] }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SiecSes { pub siec: String, pub druty: Vec<Drut>, pub via: Vec<Via> }

fn mm_na_jednostke(wymiar: &str, n: f64) -> Result<f64, String> {
    let w = match wymiar { "um" => 1e-3, "mm" => 1.0, "cm" => 10.0, "mil" => 0.0254, "inch" => 25.4, x => return Err(format!("SES: nieznana jednostka {x}")) };
    if n <= 0.0 { return Err("SES: zła rozdzielczość".into()); }
    Ok(w / n)
}

/// Odczyt SES: wspolrzedne juz w mm KiCada (x w prawo, y w dol: w DSN/SES oś y idzie w gore, wiec znak y odwrocony).
/// `(resolution um 10)` oznacza 10 jednostek na mikrometr, czyli jednostka = 0,0001 mm.
pub fn czytaj_ses(t: &str) -> Result<Vec<SiecSes>, String> {
    let k = czytaj_s(t)?;
    let routes = k.dziecko("routes").ok_or("SES: brak sekcji routes")?;
    let r = routes.dziecko("resolution").ok_or("SES: brak resolution")?;
    let f = mm_na_jednostke(r.atom(1).unwrap_or("um"), r.atom(2).and_then(|x| x.parse().ok()).unwrap_or(1.0))?;
    let siec_wyj = routes.dziecko("network_out").ok_or("SES: brak network_out")?;
    let liczby = |s: &S, od: usize| -> Vec<f64> { s.dzieci().iter().skip(od).filter_map(|x| match x { S::A(a) => a.parse().ok(), _ => None }).collect() };
    let mut wynik = vec![];
    for n in siec_wyj.wszystkie("net") {
        let mut s = SiecSes { siec: nazwa_z_dsn(n.atom(1).unwrap_or("")), ..Default::default() };
        for w in n.wszystkie("wire") {
            if let Some(p) = w.dziecko("path") {
                let l = liczby(p, 3);
                let punkty: Vec<[f64; 2]> = l.chunks(2).filter(|c| c.len() == 2).map(|c| [c[0] * f, -c[1] * f]).collect();
                if punkty.len() >= 2 {
                    s.druty.push(Drut { warstwa: p.atom(1).unwrap_or("").to_string(), szer: p.atom(2).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0) * f, punkty });
                }
            }
        }
        for v in n.wszystkie("via") {
            let l = liczby(v, 2);
            if l.len() >= 2 { s.via.push(Via { nazwa: v.atom(1).unwrap_or("").to_string(), poz: [l[0] * f, -l[1] * f] }); }
        }
        wynik.push(s);
    }
    Ok(wynik)
}

/// Srednica i otwor przelotki z nazwy padstacku KiCada: "Via[0-3]_450:300_um" -> (0.45, 0.3); gdy sie nie da, None.
fn przelotka_z_nazwy(n: &str, warstw: usize) -> Option<(f64, f64)> {
    let (zakres, reszta) = n.strip_prefix("Via[")?.split_once("]_")?;
    let (a, b) = zakres.split_once('-')?;
    if a != "0" || b.parse::<usize>().ok()? + 1 != warstw { return None; } // tylko przelotki na wskros
    let (rozm, jedn) = reszta.rsplit_once('_')?;
    let (d, o) = rozm.split_once(':')?;
    let k = match jedn { "um" => 1e-3, "mm" => 1.0, _ => return None };
    Some((d.parse::<f64>().ok()? * k, o.parse::<f64>().ok()? * k))
}

/// Z SES robi zmiany plytki: tylko wybrane sieci, bez tego, co juz jest na plytce (Freerouting oddaje tez chronione
/// sciezki). Zwraca (zmiany, odcinkow, przelotek, uwagi).
pub fn zmiany_z_ses(ses: &[SiecSes], p: &Plytka, sieci: &[String], reg: &crate::reguly::Reguly) -> (Vec<Zmiana>, usize, usize, Vec<String>) {
    let (mut z, mut odc, mut prz, mut uwagi) = (vec![], 0, 0, vec![]);
    let bliskie = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 0.002 && (a[1] - b[1]).abs() < 0.002;
    for s in ses.iter().filter(|s| sieci.contains(&s.siec)) {
        let k = reg.klasa(&s.siec).clone();
        let istnieje = |w: &str, a: [f64; 2], b: [f64; 2]| p.sciezki.iter().any(|e| e.siec == s.siec && e.warstwa == w && e.srodek.is_none()
            && ((bliskie(e.a, a) && bliskie(e.b, b)) || (bliskie(e.a, b) && bliskie(e.b, a))));
        for d in &s.druty {
            let mut bieg: Vec<[f64; 2]> = vec![];
            let wypusc = |bieg: &mut Vec<[f64; 2]>, z: &mut Vec<Zmiana>, odc: &mut usize| {
                if bieg.len() >= 2 {
                    *odc += bieg.len() - 1;
                    let punkty = bieg.iter().map(|q| [(q[0] * 1e4).round() / 1e4, (q[1] * 1e4).round() / 1e4]).collect();
                    z.push(Zmiana::Sciezka { siec: s.siec.clone(), warstwa: d.warstwa.clone(), szer: d.szer, punkty });
                }
                bieg.clear();
            };
            for w in d.punkty.windows(2) {
                if istnieje(&d.warstwa, w[0], w[1]) { wypusc(&mut bieg, &mut z, &mut odc); continue; }
                if bieg.is_empty() { bieg.push(w[0]); }
                bieg.push(w[1]);
            }
            wypusc(&mut bieg, &mut z, &mut odc);
        }
        for v in &s.via {
            if p.przelotki.iter().any(|e| e.siec == s.siec && bliskie(e.poz, v.poz)) { continue; }
            let (srednica, otwor) = match przelotka_z_nazwy(&v.nazwa, p.miedz.len()) {
                Some(x) => x,
                None => { uwagi.push(format!("przelotka {} w sieci {} pominięta (nie na wskroś)", v.nazwa, s.siec)); continue; }
            };
            let _ = &k;
            prz += 1;
            z.push(Zmiana::Przelotka { siec: s.siec.clone(), poz: [(v.poz[0] * 1e4).round() / 1e4, (v.poz[1] * 1e4).round() / 1e4], srednica, otwor });
        }
    }
    (z, odc, prz, uwagi)
}

// ---------------------------------------------------------------- uruchomienie

const PY_DSN: &str = "import pcbnew, sys\nb = pcbnew.LoadBoard(sys.argv[1])\nprint('DSN', pcbnew.ExportSpecctraDSN(b, sys.argv[2]))\n";

/// Skraca wiersz dziennika Freeroutingu do tego, co interesuje uzytkownika (przebiegi, fanout, wynik).
fn wazny_wiersz(l: &str) -> Option<String> {
    let cz = l.split_once("INFO").map(|x| x.1).unwrap_or(l).trim();
    // "[E39FAF\4C547A] tekst" -> "tekst"
    let cz = if cz.starts_with('[') { cz.split_once("] ").map(|x| x.1).unwrap_or(cz) } else { cz };
    if cz.contains("pass #") || cz.contains("stage") || cz.contains("unrouted") || cz.contains("Optimi") { Some(cz.to_string()) } else { None }
}

/// `min_hole_clearance` (mm) z `.kicad_pro`; brak pliku albo pola = 0 (wtedy nic nie dodajemy).
fn min_hole_clearance(plytka: &Path) -> f64 {
    std::fs::read_to_string(plytka.with_extension("kicad_pro")).ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["board"]["design_settings"]["rules"]["min_hole_clearance"].as_f64()).unwrap_or(0.0)
}

/// Prowadzi wybrane sieci Freeroutingiem. `warstwy` puste = tylko zewnetrzne (pierwsza i ostatnia warstwa miedzi);
/// wewnetrzne tylko na wyrazne zyczenie (ciagla masa pod RF). `limit_s` = twardy limit czasu Freeroutingu (po nim proces
/// jest zabijany i nic nie trafia do plytki). `postep` dostaje krotkie wiersze z przebiegu. Trwa od kilku sekund do
/// limitu - okno wola to w watku. Zapis jak kazda zmiana (jeden krok cofania `pliki::cofnij`).
pub fn prowadz(plytka: &Path, sieci: &[String], warstwy: &[String], limit_s: u64, postep: &dyn Fn(&str)) -> Result<Raport, String> {
    prowadz_z(plytka, sieci, warstwy, limit_s, true, postep)
}

/// Jak `prowadz`, z wyborem `optymalizacja`: etap optymalizacji Freeroutingu (krotsze ścieżki, mniej przelotek) potrafi
/// trwac wielokrotnie dluzej niz samo trasowanie (testowa plytka: 6 s trasowania i 22 s optymalizacji bez zysku),
/// a po przekroczeniu limitu nic nie wchodzi do plytki - bez optymalizacji czas jest przewidywalny.
pub fn prowadz_z(plytka: &Path, sieci: &[String], warstwy: &[String], limit_s: u64, optymalizacja: bool, postep: &dyn Fn(&str)) -> Result<Raport, String> {
    let start = Instant::now();
    if sieci.is_empty() { return Err("podaj sieci do poprowadzenia".into()); }
    let fr = program().ok_or("brak Freeroutingu: pobierz freerouting-cli (github.com/freerouting/freerouting) i połóż w folderze z PATH albo podaj ścieżkę w zmiennej WEDMPCB_FREEROUTING")?;
    let tekst = std::fs::read_to_string(plytka).map_err(|e| format!("{}: {e}", plytka.display()))?;
    let p0 = Plytka::z_tekstu(&tekst)?;
    let znane = p0.sieci();
    if let Some(n) = sieci.iter().find(|s| !znane.contains(s)) { return Err(format!("nie ma sieci {n}")); }
    let dozwolone: Vec<String> = if warstwy.is_empty() { vec![p0.miedz.first().cloned().unwrap_or("F.Cu".into()), p0.miedz.last().cloned().unwrap_or("B.Cu".into())] } else { warstwy.to_vec() };
    if let Some(w) = dozwolone.iter().find(|w| !p0.miedz.contains(w)) { return Err(format!("płytka nie ma warstwy {w} (są: {})", p0.miedz.join(", "))); }
    let reg = crate::reguly::Reguly::wczytaj(plytka);
    let przed: Vec<usize> = sieci.iter().map(|s| kicad::polaczenia::braki(&p0, Some(s)).len()).collect();
    if przed.iter().all(|&n| n == 0) { return Err("wybrane sieci nie mają brakujących połączeń".into()); }

    // 1. eksport DSN z kopii
    postep("eksport DSN z KiCada");
    let kopia = kopia_robocza(plytka)?;
    let r = kopia.parent().unwrap_or(Path::new(".")).to_path_buf();
    let skrypt = r.join("dsn.py");
    std::fs::write(&skrypt, PY_DSN).map_err(|e| format!("skrypt: {e}"))?;
    let dsn_kicad = r.join("eksport.dsn");
    let _ = std::fs::remove_file(&dsn_kicad);
    python_pcbnew(&skrypt, &[&kopia, &dsn_kicad])?;
    let dsn = std::fs::read_to_string(&dsn_kicad).map_err(|_| "KiCad nie zapisał pliku DSN".to_string())?;
    // (2026-12-14, #4) KiCad liczy prześwit od krawedzi OTWORU przelotki do cudzej miedzi (min_hole_clearance), a DSN zna
    // tylko prześwit miedz-miedz - bez tego wychodza bledy hole_clearance w DRC. Freerouting ma na to wlasna opcje.
    let otwor = min_hole_clearance(plytka);
    let otwor_arg: Option<String> = if otwor > 0.0 { Some(format!("--router.hole_clearance_um={}", (otwor * 1000.0).round())) } else { None };
    let dsn_wej = r.join("trasa.dsn");
    std::fs::write(&dsn_wej, przygotuj_dsn(&dsn, sieci, &dozwolone)?).map_err(|e| format!("DSN: {e}"))?;
    let ses = r.join("trasa.ses");
    let _ = std::fs::remove_file(&ses);

    // 2. Freerouting z limitem czasu
    postep(&format!("Freerouting: {} sieci, warstwy {}", sieci.len(), dozwolone.join(", ")));
    let mut dziecko = Command::new(&fr)
        .arg("-de").arg(bezwzgl(&dsn_wej)).arg("-do").arg(bezwzgl(&ses)).args(["--router.autorouter.max_passes=10", "-l", "en"]).args(otwor_arg).args(if optymalizacja { None } else { Some("--router.optimizer.enabled=false") })
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|e| format!("Freerouting: {e}"))?;
    let (tx, rx) = mpsc::channel::<String>();
    let wyj = dziecko.stdout.take().ok_or("Freerouting: brak wyjścia")?;
    let watek = std::thread::spawn(move || { for l in BufReader::new(wyj).lines().map_while(Result::ok) { if tx.send(l).is_err() { break; } } });
    let mut dziennik: Vec<String> = vec![];
    let limit = Duration::from_secs(limit_s);
    let mut przekroczony = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(l) => { if let Some(w) = wazny_wiersz(&l) { postep(&w); } dziennik.push(l); }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if start.elapsed() > limit { przekroczony = true; let _ = dziecko.kill(); break; }
    }
    let status = dziecko.wait().map_err(|e| format!("Freerouting: {e}"))?;
    let _ = watek.join();
    let _ = std::fs::write(r.join("freerouting.log"), dziennik.join("\n"));
    if przekroczony { return Err(format!("Freerouting przekroczył limit {limit_s} s - przerwany, płytka bez zmian")); }
    if !status.success() || !ses.exists() {
        return Err(format!("Freerouting nie zwrócił wyniku: {}", dziennik.iter().rev().find(|l| l.contains("ERROR") || l.contains("WARN")).or(dziennik.last()).cloned().unwrap_or_default()));
    }

    // 3. SES -> zmiany plytki (plytka mogla sie zmienic w trakcie: czytamy ja jeszcze raz)
    postep("wczytuję wynik");
    let ses_t = czytaj_ses(&std::fs::read_to_string(&ses).map_err(|e| e.to_string())?)?;
    let p1 = Plytka::z_tekstu(&std::fs::read_to_string(plytka).map_err(|e| e.to_string())?)?;
    let (zmiany, odcinkow, przelotek, uwagi) = zmiany_z_ses(&ses_t, &p1, sieci, &reg);
    if !zmiany.is_empty() { crate::pliki::zmien(plytka, &zmiany)?; }
    let p2 = Plytka::z_tekstu(&std::fs::read_to_string(plytka).map_err(|e| e.to_string())?)?;
    let po: Vec<usize> = sieci.iter().map(|s| kicad::polaczenia::braki(&p2, Some(s)).len()).collect();
    let (a, b): (usize, usize) = (przed.iter().sum(), po.iter().sum());
    Ok(Raport {
        sieci: sieci.iter().cloned().zip(przed.iter().zip(&po)).map(|(s, (a, b))| (s, *a, *b)).collect(),
        poprowadzone: a.saturating_sub(b), pozostalo: b, odcinkow, przelotek, czas_s: start.elapsed().as_secs_f64(), uwagi,
    })
}

#[cfg(test)]
mod testy {
    use super::*;

    const DSN: &str = r#"(pcb x
  (resolution um 10)
  (structure
    (boundary
      (path pcb 0  0 0  40000 0  40000 -60000  0 -60000  0 0)
    )
    (layer F.Cu
      (type signal)
    )
    (layer In1.Cu
      (type signal)
    )
    (plane GND (polygon In1.Cu 0  0 0  1 0  1 1))
    (via V)
  )
  (network
    (net A
      (pins C1-1 U1-2)
    )
    (net "unconnected-(U13-NC-Pad8)"
      (pins U13-8)
    )
    (net B
      (pins C1-2
        U1-3)
    )
    (class kicad_default A "unconnected-(U13-NC-Pad8)" B
      (circuit
        (use_via V)
      )
      (rule
        (width 150)
      )
    )
    (class RF B
      (circuit
        (use_via V)
      )
    )
  )
  (wiring
    (wire (path F.Cu 150  1 -1  2 -2)(net A)(type route))
    (wire (path F.Cu 150  1 -1  2 -2)(net B)(type fix))
    (via V  22000 -37000 (net GND)(type route))
  )
)
"#;

    #[test]
    fn dsn_tylko_wybrane_sieci_i_warstwy() {
        let w = przygotuj_dsn(DSN, &["A".to_string()], &["F.Cu".to_string()]).unwrap();
        assert!(w.contains("(net A\n") && !w.contains("(net B") && !w.contains("unconnected"), "{w}");
        assert!(w.contains("(layer In1.Cu\n      (type power)") && w.contains("(layer F.Cu\n      (type signal)"), "{w}");
        assert!(!w.contains("(plane GND"), "plane niewybranej sieci znika");
        assert!(w.contains("(plane WEDMPCB_BLOK (polygon In1.Cu") && w.contains("(net WEDMPCB_BLOK"), "zablokowana warstwa dostaje plan-zaslepke: {w}");
        assert!(w.contains("(class kicad_default A\n") && !w.contains("(class RF"), "{w}");
        assert!(w.contains("(wire (path F.Cu 150  1 -1  2 -2)(net A)(type protect))"), "{w}");
        assert!(w.contains("(wire (path F.Cu 150  1 -1  2 -2)(type fix))"), "{w}");
        assert!(w.contains("(via V  22000 -37000 (type fix))"), "{w}");
        // sieci z nawiasem w nazwie
        let w2 = przygotuj_dsn(DSN, &["unconnected-(U13-NC-Pad8)".to_string()], &["F.Cu".into(), "In1.Cu".into()]).unwrap();
        assert!(w2.contains("(net \"unconnected-(U13-NC-Pad8)\"") && !w2.contains("(net A") && w2.contains("(layer In1.Cu\n      (type signal)"), "{w2}");
        assert!(przygotuj_dsn(DSN, &["NIE_MA".to_string()], &[]).is_err());
    }

    #[test]
    fn ses_jednostki_i_os_y() {
        let ses = r#"(session x (base_design x) (routes (resolution um 10) (parser (host_cad "KiCad")) (library_out (padstack V))
          (network_out
            (net "I2C{slash}X" (wire (path F.Cu 1500 100000 -200000 100000 -300000 150000 -350000)) (via "Via[0-3]_450:300_um" 150000 -350000))
          )))"#;
        let s = czytaj_ses(ses).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].siec, "I2C/X");
        let d = &s[0].druty[0];
        assert!((d.szer - 0.15).abs() < 1e-9, "{d:?}");
        assert!((d.punkty[0][0] - 10.0).abs() < 1e-9 && (d.punkty[0][1] - 20.0).abs() < 1e-9, "y odwrocone: {d:?}");
        assert!((s[0].via[0].poz[1] - 35.0).abs() < 1e-9);
        assert_eq!(przelotka_z_nazwy("Via[0-3]_450:300_um", 4), Some((0.45, 0.3)));
        assert_eq!(przelotka_z_nazwy("Via[0-1]_450:300_um", 4), None);
    }
}

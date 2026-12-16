//! Pliki obok plytki: folder `.wedmpcb/<nazwa>/` (notatki, widok, historia, modele 3D, wynik DRC)
//! oraz bezpieczny zapis plytki: tylko poprawny tekst, poprzednia wersja do historii (do cofania).
use std::path::{Path, PathBuf};

/// Folder roboczy programu dla danej plytki (tworzony przy pierwszym uzyciu).
pub fn folder(plytka: &Path) -> PathBuf {
    let nazwa = plytka.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "plytka".into());
    let f = plytka.parent().unwrap_or(Path::new(".")).join(".wedmpcb").join(nazwa);
    let _ = std::fs::create_dir_all(&f);
    f
}

pub fn historia(plytka: &Path) -> PathBuf {
    let h = folder(plytka).join("historia");
    let _ = std::fs::create_dir_all(&h);
    h
}

fn wersje(plytka: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(historia(plytka)).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "kicad_pcb").unwrap_or(false)).collect()).unwrap_or_default();
    v.sort();
    v
}

pub fn liczba_wersji(plytka: &Path) -> usize { wersje(plytka).len() }

/// Czy plik jest otwarty w KiCadzie (KiCad zostawia plik blokady `~nazwa.kicad_pcb.lck`).
pub fn otwarty_w_kicadzie(plytka: &Path) -> bool {
    let n = plytka.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    plytka.with_file_name(format!("~{n}.lck")).exists()
}

/// (#47, 2026-12-14, przeglad kodu) Blokada pliku (flock) w `.wedmpcb/<nazwa>/blokada`: okno i agent (osobny proces MCP)
/// zmieniaja ta sama plytke. Bez blokady oba czytaly stary tekst i drugi zapis gubil zmiane pierwszego.
/// Blokada trzyma od odczytu tekstu do podmiany pliku, wiec druga zmiana czyta juz swiezy plik. Zdejmuje ja Drop
/// (takze przy bledzie i przy zabiciu procesu - flock znika razem z deskryptorem). Dziala tez miedzy watkami,
/// bo kazde otwarcie pliku ma wlasny deskryptor.
struct Blokada(std::fs::File);
impl Blokada {
    fn zaloz(plytka: &Path) -> Result<Blokada, String> {
        let f = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(folder(plytka).join("blokada")).map_err(|e| format!("blokada: {e}"))?;
        f.lock().map_err(|e| format!("blokada: {e}"))?;
        Ok(Blokada(f))
    }
}
impl Drop for Blokada {
    fn drop(&mut self) { let _ = self.0.unlock(); }
}

fn historia_ponowien(plytka: &Path) -> PathBuf {
    let h = folder(plytka).join("ponow");
    let _ = std::fs::create_dir_all(&h);
    h
}

fn wersje_ponowien(plytka: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(historia_ponowien(plytka)).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "kicad_pcb").unwrap_or(false)).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Ile razy mozna jeszcze ponowic (#54).
pub fn liczba_ponowien(plytka: &Path) -> usize { wersje_ponowien(plytka).len() }

fn nastepny_numer(w: &[PathBuf]) -> u32 { w.last().and_then(|p| p.file_stem()?.to_str()?.parse::<u32>().ok()).unwrap_or(0) + 1 }

fn podmien_plik(plytka: &Path, tekst: &str) -> Result<(), String> {
    let tmp = plytka.with_extension("kicad_pcb.zapis");
    std::fs::write(&tmp, tekst).map_err(|e| format!("zapis: {e}"))?;
    // (#73) Windows: antywirus albo KiCad potrafi na chwile trzymac plik - kilka prob zamiast bledu od razu
    let mut proba = 0;
    loop {
        match std::fs::rename(&tmp, plytka) {
            Err(_) if cfg!(windows) && proba < 10 => { proba += 1; std::thread::sleep(std::time::Duration::from_millis(50)); }
            w => return w.map_err(|e| format!("zapis: {e}")),
        }
    }
}

/// Zapis bez blokady (wolajacy ja trzyma). `nowa_zmiana`: zwykla zmiana kasuje mozliwosc ponowienia (#54),
/// ponowienie samo ja zachowuje.
fn zapisz_wew(plytka: &Path, nowy: &str, nowa_zmiana: bool) -> Result<(), String> {
    kicad::Plytka::z_tekstu(nowy).map_err(|e| format!("nie zapisuję - plik byłby niepoprawny: {e}"))?;
    let stary = std::fs::read_to_string(plytka).unwrap_or_default();
    if stary == nowy { return Ok(()); }
    if !stary.is_empty() {
        let nr = nastepny_numer(&wersje(plytka));
        std::fs::write(historia(plytka).join(format!("{nr:05}.kicad_pcb")), &stary).map_err(|e| format!("historia: {e}"))?;
        // najwyzej 200 wersji
        let w = wersje(plytka);
        if w.len() > 200 { for p in &w[..w.len() - 200] { let _ = std::fs::remove_file(p); } }
    }
    podmien_plik(plytka, nowy)?;
    if nowa_zmiana { for p in wersje_ponowien(plytka) { let _ = std::fs::remove_file(p); } }
    Ok(())
}

/// Zapisuje nowy tekst plytki: najpierw sprawdzenie, potem stara wersja do historii, potem zapis przez plik tymczasowy.
pub fn zapisz(plytka: &Path, nowy: &str) -> Result<(), String> {
    let _b = Blokada::zaloz(plytka)?;
    zapisz_wew(plytka, nowy, true)
}

/// Przywraca ostatnia wersje z historii. Zwraca liczbe pozostalych wersji. Cofnieta wersja idzie na stos "ponow" (#54).
pub fn cofnij(plytka: &Path) -> Result<usize, String> {
    let _b = Blokada::zaloz(plytka)?;
    let w = wersje(plytka);
    let ost = w.last().ok_or("nie ma czego cofać")?;
    let t = std::fs::read_to_string(ost).map_err(|e| e.to_string())?;
    // (#54, 2026-12-14) wersja sprzed cofniecia zostaje na stosie, zeby Ponow ja przywrocil
    if let Ok(biezaca) = std::fs::read_to_string(plytka) {
        let nr = nastepny_numer(&wersje_ponowien(plytka));
        std::fs::write(historia_ponowien(plytka).join(format!("{nr:05}.kicad_pcb")), biezaca).map_err(|e| format!("ponów: {e}"))?;
    }
    podmien_plik(plytka, &t)?;
    let _ = std::fs::remove_file(ost);
    Ok(w.len() - 1)
}

/// (#54, 2026-12-14) Ponow: przywraca wersje, ktora zabral ostatni `cofnij`. Zwraca liczbe pozostalych ponowien.
/// Wersja sprzed ponowienia trafia do historii, wiec "cofnij" dziala dalej. Zwykla zmiana (`zmien`, `zapisz`)
/// kasuje stos ponowien - po nowej zmianie dawna "przyszlosc" nie ma sensu (jak w kazdym edytorze).
pub fn ponow(plytka: &Path) -> Result<usize, String> {
    let _b = Blokada::zaloz(plytka)?;
    let w = wersje_ponowien(plytka);
    let ost = w.last().ok_or("nie ma czego ponowić")?;
    let t = std::fs::read_to_string(ost).map_err(|e| e.to_string())?;
    zapisz_wew(plytka, &t, false)?;
    let _ = std::fs::remove_file(ost);
    Ok(w.len() - 1)
}

/// Zmienia plytke: wczytuje, stosuje zmiany, zapisuje. Jedna droga dla okna i agenta.
/// Blokada (#47) obejmuje odczyt i zapis, wiec dwie zmiany naraz wykonuja sie jedna po drugiej na swiezym pliku.
pub fn zmien(plytka: &Path, zmiany: &[kicad::Zmiana]) -> Result<(), String> {
    let _b = Blokada::zaloz(plytka)?;
    let t = std::fs::read_to_string(plytka).map_err(|e| format!("{}: {e}", plytka.display()))?;
    let n = kicad::zastosuj(&t, zmiany)?;
    zapisz_wew(plytka, &n, true)
}

// --- (#63, 2026-12-16) Propozycja agenta: zatwierdz / odrzuc ---
// Agent z okna zmienia plik plytki jak dotad (wszystkie jego narzedzia, DRC i Freerouting dzialaja bez przerobek),
// ale przed jego praca odkladamy dokladny tekst plytki. Zatwierdz = cala praca agenta staje sie jednym krokiem cofania,
// odrzuc = tekst wraca co do znaku. Stan lezy na dysku, wiec propozycja przetrwa zamkniecie okna.

/// Odlozona plytka sprzed propozycji: `propozycja_NNNNN.kicad_pcb`, NNNNN = pierwszy numer historii nalezacy do propozycji.
fn plik_bazy(plytka: &Path) -> Option<(PathBuf, u32)> {
    std::fs::read_dir(folder(plytka)).ok()?.flatten().find_map(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        let nr = n.strip_prefix("propozycja_")?.strip_suffix(".kicad_pcb")?.parse().ok()?;
        Some((e.path(), nr))
    })
}

/// Przed praca agenta. Gdy propozycja juz czeka, nic nie robi - agent poprawia te sama propozycje.
pub fn propozycja_zacznij(plytka: &Path) -> Result<(), String> {
    let _b = Blokada::zaloz(plytka)?;
    if plik_bazy(plytka).is_some() { return Ok(()); }
    let nr = nastepny_numer(&wersje(plytka));
    let cel = folder(plytka).join(format!("propozycja_{nr:05}.kicad_pcb"));
    let tmp = cel.with_extension("zapis");
    std::fs::copy(plytka, &tmp).map_err(|e| format!("propozycja: {e}"))?;
    std::fs::rename(&tmp, &cel).map_err(|e| format!("propozycja: {e}"))
}

/// Tekst plytki sprzed propozycji, gdy plytka sie od niego rozni (czyli jest co zatwierdzac).
pub fn propozycja_baza(plytka: &Path) -> Option<String> {
    let b = std::fs::read_to_string(plik_bazy(plytka)?.0).ok()?;
    (std::fs::read_to_string(plytka).ok()? != b).then_some(b)
}

/// Po pracy agenta: gdy nic nie zmienil, odlozona kopia znika (nie ma czego zatwierdzac).
pub fn propozycja_posprzataj(plytka: &Path) {
    if let Ok(_b) = Blokada::zaloz(plytka) {
        if propozycja_baza(plytka).is_none() { if let Some((p, _)) = plik_bazy(plytka) { let _ = std::fs::remove_file(p); } }
    }
}

fn usun_wersje_od(plytka: &Path, nr: u32) {
    for p in wersje(plytka) {
        if p.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<u32>().ok()).map(|n| n >= nr).unwrap_or(false) { let _ = std::fs::remove_file(p); }
    }
}

/// Zatwierdzenie: plytka zostaje, a kroki agenta w historii zastepuje jeden (jedno Ctrl+Z wraca przed propozycje).
pub fn propozycja_zatwierdz(plytka: &Path) -> Result<(), String> {
    let _b = Blokada::zaloz(plytka)?;
    let (p, nr) = plik_bazy(plytka).ok_or("nie ma propozycji")?;
    usun_wersje_od(plytka, nr);
    std::fs::rename(&p, historia(plytka).join(format!("{nr:05}.kicad_pcb"))).map_err(|e| format!("propozycja: {e}"))
}

/// Odrzucenie: plytka wraca co do znaku. Odrzucona wersja idzie na stos "ponow" - pomylkowe klikniecie da sie cofnac Ctrl+Y.
pub fn propozycja_odrzuc(plytka: &Path) -> Result<(), String> {
    let _b = Blokada::zaloz(plytka)?;
    let (p, nr) = plik_bazy(plytka).ok_or("nie ma propozycji")?;
    let t = std::fs::read_to_string(&p).map_err(|e| format!("propozycja: {e}"))?;
    let biezaca = std::fs::read_to_string(plytka).map_err(|e| format!("propozycja: {e}"))?;
    for w in wersje_ponowien(plytka) { let _ = std::fs::remove_file(w); }
    std::fs::write(historia_ponowien(plytka).join("00001.kicad_pcb"), biezaca).map_err(|e| format!("ponów: {e}"))?;
    podmien_plik(plytka, &t)?;
    usun_wersje_od(plytka, nr);
    std::fs::remove_file(&p).map_err(|e| format!("propozycja: {e}"))
}

/// Znacznik otwartego okna (PID), zeby serwer MCP nie otwieral drugiego okna tej samej plytki.
pub struct ZnacznikOkna(PathBuf);
impl ZnacznikOkna {
    pub fn zaloz(plytka: &Path) -> ZnacznikOkna {
        let p = folder(plytka).join("okno.pid");
        let _ = std::fs::write(&p, std::process::id().to_string());
        ZnacznikOkna(p)
    }
}
impl Drop for ZnacznikOkna {
    fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
}
pub fn okno_otwarte(plytka: &Path) -> bool {
    std::fs::read_to_string(folder(plytka).join("okno.pid")).ok().and_then(|s| s.trim().parse::<u32>().ok())
        .map(crate::system::proces_dziala).unwrap_or(false)
}

/// Ostatnio otwierane plytki (do ekranu startowego).
fn plik_ostatnich() -> PathBuf {
    let d = crate::system::ustawienia();
    let _ = std::fs::create_dir_all(&d);
    d.join("ostatnie.txt")
}
pub fn zapamietaj(plytka: &Path) {
    let p = crate::system::pelna(plytka);
    let mut l: Vec<String> = ostatnie().into_iter().map(|x| x.to_string_lossy().to_string()).filter(|x| Path::new(x) != p).collect();
    l.insert(0, p.to_string_lossy().to_string());
    l.truncate(15);
    let _ = std::fs::write(plik_ostatnich(), l.join("\n"));
}
pub fn ostatnie() -> Vec<PathBuf> {
    std::fs::read_to_string(plik_ostatnich()).unwrap_or_default().lines().map(PathBuf::from).filter(|p| p.exists()).collect()
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn zapis_historia_cofniecie() {
        let d = std::env::temp_dir().join(format!("wedmpcb_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.kicad_pcb");
        let t0 = "(kicad_pcb (version 20240108))\n";
        std::fs::write(&p, t0).unwrap();
        assert!(zapisz(&p, "(zle").is_err());
        zapisz(&p, "(kicad_pcb (version 20240109))\n").unwrap();
        assert_eq!(liczba_wersji(&p), 1);
        cofnij(&p).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), t0);
        assert_eq!(liczba_wersji(&p), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn tmp(nazwa: &str) -> (PathBuf, PathBuf) {
        let d = std::env::temp_dir().join(format!("wedmpcb_{nazwa}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        (d.clone(), d.join("a.kicad_pcb"))
    }

    #[test]
    fn ponow_po_cofnieciu_i_kasowanie_przy_nowej_zmianie() {
        let (d, p) = tmp("ponow");
        let (t0, t1, t2) = ("(kicad_pcb (version 1))\n", "(kicad_pcb (version 2))\n", "(kicad_pcb (version 3))\n");
        std::fs::write(&p, t0).unwrap();
        assert!(ponow(&p).is_err(), "nic do ponowienia na starcie");
        zapisz(&p, t1).unwrap();
        zapisz(&p, t2).unwrap();
        cofnij(&p).unwrap();
        cofnij(&p).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), t0);
        assert_eq!(liczba_ponowien(&p), 2);
        assert_eq!(ponow(&p).unwrap(), 1);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), t1);
        assert_eq!(liczba_wersji(&p), 1, "ponowienie zostawia wersje w historii, wiec da sie cofnac");
        assert_eq!(ponow(&p).unwrap(), 0);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), t2);
        assert!(ponow(&p).is_err());
        // cofnij, ponow, cofnij, ponow - bez gubienia wersji
        cofnij(&p).unwrap();
        ponow(&p).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), t2);
        // nowa zmiana po cofnieciu kasuje ponowienia
        cofnij(&p).unwrap();
        assert_eq!(liczba_ponowien(&p), 1);
        zapisz(&p, "(kicad_pcb (version 9))\n").unwrap();
        assert_eq!(liczba_ponowien(&p), 0);
        assert!(ponow(&p).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn propozycja_zatwierdz_i_odrzuc() {
        let (d, p) = tmp("propozycja");
        let w = |n: u32| format!("(kicad_pcb (version {n}))\n");
        let czytaj = || std::fs::read_to_string(&p).unwrap();
        std::fs::write(&p, w(1)).unwrap();
        zapisz(&p, &w(2)).unwrap(); // zmiana uzytkownika
        // agent nic nie zmienil
        propozycja_zacznij(&p).unwrap();
        assert!(propozycja_baza(&p).is_none());
        propozycja_posprzataj(&p);
        assert!(propozycja_zatwierdz(&p).is_err(), "nie ma propozycji");
        // trzy kroki agenta w dwoch turach, odrzucone
        propozycja_zacznij(&p).unwrap();
        zapisz(&p, &w(3)).unwrap();
        propozycja_posprzataj(&p);
        propozycja_zacznij(&p).unwrap(); // druga tura: ta sama propozycja
        zapisz(&p, &w(4)).unwrap();
        zapisz(&p, &w(5)).unwrap();
        assert_eq!(propozycja_baza(&p).unwrap(), w(2));
        propozycja_odrzuc(&p).unwrap();
        assert_eq!(czytaj(), w(2));
        assert_eq!(liczba_wersji(&p), 1, "zostaje tylko krok uzytkownika");
        assert!(propozycja_baza(&p).is_none());
        ponow(&p).unwrap();
        assert_eq!(czytaj(), w(5), "pomylkowe odrzucenie da sie cofnac");
        cofnij(&p).unwrap();
        // zatwierdzone: jeden krok cofania
        propozycja_zacznij(&p).unwrap();
        zapisz(&p, &w(6)).unwrap();
        zapisz(&p, &w(7)).unwrap();
        propozycja_zatwierdz(&p).unwrap();
        assert_eq!(czytaj(), w(7));
        assert_eq!(liczba_wersji(&p), 2);
        cofnij(&p).unwrap();
        assert_eq!(czytaj(), w(2));
        cofnij(&p).unwrap();
        assert_eq!(czytaj(), w(1));
        let _ = std::fs::remove_dir_all(&d);
    }
}

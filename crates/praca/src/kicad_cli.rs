//! Wywolania KiCada bez okna (`kicad-cli` z Flatpaka): modele 3D czesci (GLB), sprawdzenie DRC,
//! otwarcie plytki w edytorze KiCada. KiCad w Flatpaku nie widzi /tmp - pliki wynikowe zawsze w `.wedmpcb/`.
use serde::{Deserialize, Serialize};
use crate::system::polecenie;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn kicad_cli() -> Command {
    // wlasny kicad-cli w PATH ma pierwszenstwo, inaczej Flatpak (KiCad 10 na tym komputerze)
    if polecenie("kicad-cli").arg("version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false) {
        return polecenie("kicad-cli");
    }
    #[cfg(windows)]
    return polecenie(crate::system::z_kicada("kicad-cli").unwrap_or_else(|| "kicad-cli".into()));
    #[cfg(not(windows))]
    {
    let mut c = Command::new("flatpak");
    c.args(["run", "--command=kicad-cli", "org.kicad.KiCad"]);
    c
    }
}

fn blad_kicada(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound { "nie znaleziono KiCada - zainstaluj KiCada 10".into() } else { format!("kicad-cli: {e}") }
}

pub(crate) fn bezwzgl(p: &Path) -> PathBuf { crate::system::pelna(p) }

/// Modele 3D czesci (bez plytki) do `.wedmpcb/<nazwa>/czesci.glb`. Trwa ok. 1 s.
/// `wyjscie` = gdzie zapisac (np. inny plik przy eksporcie w tle).
pub fn eksport_glb(plytka: &Path, wyjscie: &Path) -> Result<Vec<String>, String> {
    let o = kicad_cli()
        .args(["pcb", "export", "glb", "--subst-models", "--no-board-body", "-f", "-o"])
        .arg(bezwzgl(wyjscie.parent().unwrap_or(Path::new("."))).join(wyjscie.file_name().unwrap_or_default()))
        .arg(bezwzgl(plytka))
        .stdin(Stdio::null())
        .output()
        .map_err(blad_kicada)?;
    let tekst = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
    if !wyjscie.exists() { return Err(format!("eksport modeli 3D nie powiódł się: {}", tekst.lines().last().unwrap_or(""))); }
    // czesci bez modelu (np. brak pliku .wrl) - okno pokaze je jako bryly
    Ok(tekst.lines().filter(|l| l.contains("Nie można dodać modelu") || l.contains("Cannot add")).map(String::from).collect())
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Element {
    pub opis: String,
    pub x: f64,
    pub y: f64,
    pub uuid: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Naruszenie {
    pub typ: String,
    pub opis: String,
    /// error / warning
    pub waga: String,
    pub elementy: Vec<Element>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Drc {
    pub naruszenia: Vec<Naruszenie>,
    pub niepolaczone: usize,
    pub data: String,
}

/// Sprawdzenie regul (DRC) KiCada. Wynik zapisany tez w `.wedmpcb/<nazwa>/drc.json` (okno pokazuje znaczniki).
pub fn drc(plytka: &Path, wypelnij_strefy: bool) -> Result<Drc, String> {
    let f = crate::pliki::folder(plytka);
    let raport = bezwzgl(&f).join("drc_kicad.json");
    let mut c = kicad_cli();
    c.args(["pcb", "drc", "--format", "json", "--severity-error", "--severity-warning", "-o"]).arg(&raport);
    if wypelnij_strefy { c.arg("--refill-zones"); }
    let o = c.arg(bezwzgl(plytka)).stdin(Stdio::null()).output().map_err(blad_kicada)?;
    let t = std::fs::read_to_string(&raport).map_err(|_| format!("DRC nie zadziałało: {}", String::from_utf8_lossy(&o.stderr).trim()))?;
    let v: serde_json::Value = serde_json::from_str(&t).map_err(|e| format!("raport DRC: {e}"))?;
    let elementy = |x: &serde_json::Value| -> Vec<Element> {
        x["items"].as_array().map(|a| a.iter().map(|i| Element {
            opis: i["description"].as_str().unwrap_or("").to_string(),
            x: i["pos"]["x"].as_f64().unwrap_or(0.0),
            y: i["pos"]["y"].as_f64().unwrap_or(0.0),
            uuid: i["uuid"].as_str().unwrap_or("").to_string(),
        }).collect()).unwrap_or_default()
    };
    let naruszenia = v["violations"].as_array().map(|a| a.iter().map(|x| Naruszenie {
        typ: x["type"].as_str().unwrap_or("").to_string(),
        opis: x["description"].as_str().unwrap_or("").to_string(),
        waga: x["severity"].as_str().unwrap_or("").to_string(),
        elementy: elementy(x),
    }).collect()).unwrap_or_default();
    let d = Drc { naruszenia, niepolaczone: v["unconnected_items"].as_array().map(|a| a.len()).unwrap_or(0), data: v["date"].as_str().unwrap_or("").to_string() };
    let _ = std::fs::write(f.join("drc.json"), serde_json::to_string_pretty(&d).unwrap_or_default());
    Ok(d)
}

pub fn wczytaj_drc(plytka: &Path) -> Option<Drc> {
    std::fs::read_to_string(crate::pliki::folder(plytka).join("drc.json")).ok().and_then(|t| serde_json::from_str(&t).ok())
}

/// Otwiera plytke w edytorze plytek KiCada (osobny proces, nie czekamy).
pub fn otworz_w_kicadzie(plytka: &Path) -> Result<(), String> {
    let p = bezwzgl(plytka);
    #[cfg(windows)]
    let mut c = Command::new(crate::system::z_kicada("pcbnew").ok_or("nie znaleziono KiCada (folder bin można podać w zmiennej WEDMPCB_KICAD)")?);
    #[cfg(not(windows))]
    let mut c = if Command::new("pcbnew").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok() {
        Command::new("pcbnew")
    } else {
        let mut c = Command::new("flatpak");
        c.args(["run", "--command=pcbnew", "org.kicad.KiCad"]);
        c
    };
    c.arg(p).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|e| format!("KiCad: {e}"))
}

/// Lista polaczen schematu w XML (z nazwami nozek i opisami czesci) - dla okna (#9).
pub fn eksport_listy_polaczen(schemat: &Path, wyjscie: &Path) -> Result<(), String> {
    let o = kicad_cli()
        .args(["sch", "export", "netlist", "--format", "kicadxml", "-o"])
        .arg(bezwzgl(wyjscie.parent().unwrap_or(Path::new("."))).join(wyjscie.file_name().unwrap_or_default()))
        .arg(bezwzgl(schemat))
        .stdin(Stdio::null())
        .output()
        .map_err(blad_kicada)?;
    if !o.status.success() || !wyjscie.exists() {
        return Err(format!("lista połączeń ze schematu: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("")));
    }
    Ok(())
}

/// #52/#4 (2026-12-14): python z modulem `pcbnew` (KiCad 10 z Flatpaka; wlasny python z pcbnew ma pierwszenstwo).
/// Skrypt i pliki musza lezec w katalogu domowym (Flatpak nie widzi /tmp). Zwraca polaczone stdout i stderr.
pub(crate) fn python_pcbnew(skrypt: &Path, argumenty: &[&Path]) -> Result<String, String> {
    #[cfg(windows)]
    let mut c = { let mut c = polecenie(crate::system::z_kicada("python").ok_or("nie znaleziono KiCada (folder bin można podać w zmiennej WEDMPCB_KICAD)")?); c.arg(bezwzgl(skrypt)); c };
    #[cfg(not(windows))]
    let mut c = {
    use std::sync::OnceLock;
    static WLASNY: OnceLock<bool> = OnceLock::new();
    let wlasny = *WLASNY.get_or_init(|| Command::new("python3").args(["-c", "import pcbnew"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false));
    if wlasny { let mut c = Command::new("python3"); c.arg(bezwzgl(skrypt)); c } else {
        let mut c = Command::new("flatpak");
        c.args(["run", "--command=python3", "org.kicad.KiCad"]).arg(bezwzgl(skrypt));
        c
    }
    };
    for a in argumenty { c.arg(bezwzgl(a)); }
    let o = c.stdin(Stdio::null()).output().map_err(|e| format!("python KiCada: {e}"))?;
    let t = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
    if !o.status.success() { return Err(format!("python KiCada: {}", t.lines().last().unwrap_or("błąd"))); }
    Ok(t)
}

/// Kopia robocza plytki w `.wedmpcb/<nazwa>/robocze/` razem z `.kicad_pro` (reguly stref i klas licza sie przy wypelnianiu
/// i eksporcie). Zwraca sciezke kopii `<nazwa>.kicad_pcb`.
pub(crate) fn kopia_robocza(plytka: &Path) -> Result<PathBuf, String> {
    let r = crate::pliki::folder(plytka).join("robocze");
    std::fs::create_dir_all(&r).map_err(|e| format!("folder roboczy: {e}"))?;
    let nazwa = plytka.file_name().ok_or("zła nazwa pliku")?;
    let k = r.join(nazwa);
    std::fs::copy(plytka, &k).map_err(|e| format!("kopia płytki: {e}"))?;
    let pro = plytka.with_extension("kicad_pro");
    if pro.exists() { let _ = std::fs::copy(&pro, k.with_extension("kicad_pro")); }
    Ok(k)
}

#[derive(Clone, Debug, Default)]
pub struct RaportWylewek {
    /// strefy z wypelnieniem (bez stref zakazu) i ile z nich zmienilo wypelnienie
    pub strefy: usize,
    pub zmienione: usize,
    pub czas_s: f64,
}

const PY_WYPELNIJ: &str = "import pcbnew, sys\nb = pcbnew.LoadBoard(sys.argv[1])\npcbnew.ZONE_FILLER(b).Fill(b.Zones())\nb.Save(sys.argv[2])\n";

/// #52 (2026-12-14): przelicza wylewki (wypelnienia stref) pcbnew-owym ZONE_FILLER na kopii roboczej, potem do pliku
/// plytki wchodza TYLKO bloki `filled_polygon` (zasada 1 - reszta pliku bajt w bajt, bo KiCad przy zapisie np. zmienia
/// kolejnosc czesci). Zapis jak kazda zmiana: `pliki::zmien` (historia, cofanie jednym krokiem). Trwa ok. 1-5 s - okno
/// wola to w watku. Zmiany zrobione w trakcie liczenia (po wczytaniu kopii) nie sa tracone, bo bloki wchodza przez uuid strefy.
pub fn wypelnij_wylewki(plytka: &Path) -> Result<RaportWylewek, String> {
    let start = std::time::Instant::now();
    let kopia = kopia_robocza(plytka)?;
    let wynik = kopia.with_file_name(format!("{}_wyp.kicad_pcb", kopia.file_stem().unwrap_or_default().to_string_lossy()));
    let skrypt = kopia.with_file_name("wypelnij.py");
    std::fs::write(&skrypt, PY_WYPELNIJ).map_err(|e| format!("skrypt: {e}"))?;
    let _ = std::fs::remove_file(&wynik);
    python_pcbnew(&skrypt, &[&kopia, &wynik])?;
    let t = std::fs::read_to_string(&wynik).map_err(|_| "KiCad nie zapisał płytki z wylewkami".to_string())?;
    let nowe = kicad::edycja::bloki_wypelnien(&t)?;
    let obecne = kicad::edycja::bloki_wypelnien(&std::fs::read_to_string(plytka).map_err(|e| e.to_string())?)?;
    // strefy zakazu (keepout) KiCad zostawia bez wypelnienia - bez bloku po obu stronach nic sie nie zmienia
    let zmienione: Vec<(String, Vec<String>)> = nowe.iter().filter(|(u, b)| obecne.iter().find(|(o, _)| o == u).map(|(_, ob)| ob != b).unwrap_or(false)).cloned().collect();
    let r = RaportWylewek { strefy: nowe.iter().filter(|(_, b)| !b.is_empty()).count(), zmienione: zmienione.len(), czas_s: 0.0 };
    if !zmienione.is_empty() { crate::pliki::zmien(plytka, &[kicad::Zmiana::Wypelnienia { strefy: zmienione }])?; }
    Ok(RaportWylewek { czas_s: start.elapsed().as_secs_f64(), ..r })
}

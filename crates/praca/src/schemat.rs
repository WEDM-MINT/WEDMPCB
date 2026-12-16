//! Opisy czesci i nazwy nozek ze schematu (#9). Zrodlo: lista polaczen XML obok plytki (`<nazwa>.net.xml`)
//! albo nasz eksport do `.wedmpcb/<nazwa>/schemat.net.xml`. Gdy schemat jest nowszy niz lista, okno robi
//! nowy eksport w tle (kicad-cli), zeby nazwy nozek zgadzaly sie z aktualnym schematem.
use kicad::schemat::Schemat;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn mtime(p: &Path) -> Option<SystemTime> { std::fs::metadata(p).and_then(|m| m.modified()).ok() }

/// Nasz eksport listy polaczen.
pub fn sciezka_eksportu(plytka: &Path) -> PathBuf { crate::pliki::folder(plytka).join("schemat.net.xml") }

/// Glowny plik schematu obok plytki (`<nazwa>.kicad_sch`).
pub fn plik_schematu(plytka: &Path) -> Option<PathBuf> {
    let s = plytka.with_extension("kicad_sch");
    s.exists().then_some(s)
}

/// Najnowsza istniejaca lista polaczen.
pub fn znajdz(plytka: &Path) -> Option<PathBuf> {
    let stem = plytka.file_stem()?.to_string_lossy().to_string();
    let obok = plytka.parent().unwrap_or(Path::new("."));
    [sciezka_eksportu(plytka), obok.join(format!("{stem}.net.xml")), obok.join(format!("{stem}.xml"))]
        .into_iter()
        .filter(|p| p.exists())
        .max_by_key(|p| mtime(p))
}

/// Czy ktorys arkusz schematu (`*.kicad_sch` obok plytki) jest nowszy niz lista polaczen.
pub fn nieaktualna(plytka: &Path) -> bool {
    if plik_schematu(plytka).is_none() { return false; }
    let lista = match znajdz(plytka).and_then(|p| mtime(&p)) { Some(t) => t, None => return true };
    let obok = plytka.parent().unwrap_or(Path::new("."));
    std::fs::read_dir(obok).map(|d| d.flatten().any(|e| {
        e.path().extension().map(|x| x == "kicad_sch").unwrap_or(false) && mtime(&e.path()).map(|t| t > lista).unwrap_or(false)
    })).unwrap_or(false)
}

pub fn wczytaj(plytka: &Path) -> Option<Schemat> {
    let t = std::fs::read_to_string(znajdz(plytka)?).ok()?;
    Schemat::z_xml(&t).ok()
}

/// Nowa lista ze schematu (kicad-cli, ok. 1-2 s).
pub fn odswiez(plytka: &Path) -> Result<Schemat, String> {
    let sch = plik_schematu(plytka).ok_or("brak schematu obok płytki")?;
    let cel = sciezka_eksportu(plytka);
    crate::kicad_cli::eksport_listy_polaczen(&sch, &cel)?;
    Schemat::z_xml(&std::fs::read_to_string(&cel).map_err(|e| e.to_string())?)
}

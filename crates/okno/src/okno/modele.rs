//! Modele 3D czesci w tle: KiCad eksportuje je raz do `.wedmpcb/<nazwa>/czesci.glb` (ok. 1 s), razem z kopia
//! plytki z chwili eksportu. Z kopii wiemy, jak lezala kazda czesc, wiec model przeliczamy do ukladu czesci
//! i potem stawiamy go tam, gdzie czesc jest teraz - przesuniecie czy obrot nie wymaga nowego eksportu.
use crate::scena::{do_lokalnego, ModelLokalny, Polozenie};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

/// (modele, uwagi KiCada, oznaczenia wszystkich czesci z chwili eksportu)
pub type Wynik = Result<(HashMap<String, ModelLokalny>, Vec<String>, std::collections::HashSet<String>), String>;

pub fn wczytaj_w_tle(plytka: &Path, wymus: bool) -> mpsc::Receiver<Wynik> {
    let (tx, rx) = mpsc::channel();
    let p: PathBuf = plytka.to_path_buf();
    std::thread::spawn(move || { let _ = tx.send(wczytaj(&p, wymus)); });
    rx
}

pub fn wczytaj(plytka: &Path, wymus: bool) -> Wynik {
    let f = praca::pliki::folder(plytka);
    let glb = f.join("czesci.glb");
    let kopia = f.join("czesci.kicad_pcb");
    let mut uwagi = vec![];
    if wymus || !glb.exists() || !kopia.exists() {
        let t = std::fs::read_to_string(plytka).map_err(|e| e.to_string())?;
        let tmp = f.join("czesci_nowe.glb");
        uwagi = praca::kicad_cli::eksport_glb(plytka, &tmp)?;
        std::fs::rename(&tmp, &glb).map_err(|e| e.to_string())?;
        std::fs::write(&kopia, t).map_err(|e| e.to_string())?;
    }
    let p = kicad::Plytka::z_tekstu(&std::fs::read_to_string(&kopia).map_err(|e| e.to_string())?)?;
    let m = crate::glb::wczytaj(&glb, p.grubosc)?;
    let mut o = HashMap::new();
    let znane = p.czesci.iter().map(|c| c.oznaczenie.clone()).collect();
    for (oz, model) in m {
        if let Some(c) = p.czesc(&oz) { o.insert(oz, do_lokalnego(&model, Polozenie::z_czesci(c))); }
    }
    Ok((o, uwagi, znane))
}

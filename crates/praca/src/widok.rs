//! Ustawienia widoku plytki (tylko okno, plik KiCada bez zmian): ukryte czesci i warstwy.
//! Plik `.wedmpcb/<nazwa>/widok.json` - zmienia go okno i agent (narzedzie `pokaz`), okno odswieza sie samo.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Widok {
    /// oznaczenia ukrytych czesci
    #[serde(default)]
    pub ukryte: Vec<String>,
    /// ukryte warstwy miedzi (np. "In1.Cu")
    #[serde(default)]
    pub ukryte_warstwy: Vec<String>,
    #[serde(default = "tak")]
    pub czesci_gora: bool,
    #[serde(default = "tak")]
    pub czesci_spod: bool,
    #[serde(default = "tak")]
    pub polaczenia: bool,
    #[serde(default = "tak")]
    pub wylewki: bool,
    #[serde(default)]
    pub opisy: bool,
    /// krycie laminatu 0..1 (mniej = widac druga strone)
    #[serde(default = "krycie")]
    pub krycie_plytki: f32,
    /// czesci jako proste bryly zamiast modeli 3D
    #[serde(default)]
    pub bryly: bool,
    /// pady masy i zasilania w osobnych kolorach (#16)
    #[serde(default = "tak")]
    pub zasilanie: bool,
    /// (#40, 2026-12-14) oczko siatki przyciagania w mm (prosba: "w milimetrach, domyslnie 0,2 mm")
    #[serde(default = "siatka")]
    pub siatka: f64,
    /// (#50, 2026-12-14) linie brakujacych polaczen tylko dla zaznaczenia (przy 500 brakach reszta to platanina)
    #[serde(default)]
    pub braki_tylko_zazn: bool,
    /// (#51) inne warstwy miedzi niz robocza prawie przezroczyste
    #[serde(default)]
    pub tylko_warstwa: bool,
}
fn tak() -> bool { true }
fn siatka() -> f64 { 0.2 }
fn krycie() -> f32 { 0.55 }

impl Default for Widok {
    fn default() -> Self {
        Widok { ukryte: vec![], ukryte_warstwy: vec![], czesci_gora: true, czesci_spod: true, polaczenia: true, wylewki: true, opisy: false, krycie_plytki: krycie(), bryly: false, zasilanie: true, siatka: siatka(), braki_tylko_zazn: false, tylko_warstwa: false }
    }
}

pub fn sciezka(plytka: &Path) -> PathBuf { crate::pliki::folder(plytka).join("widok.json") }

impl Widok {
    pub fn wczytaj(plytka: &Path) -> Widok {
        std::fs::read_to_string(sciezka(plytka)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn zapisz(&self, plytka: &Path) {
        if let Ok(t) = serde_json::to_string_pretty(self) { let _ = std::fs::write(sciezka(plytka), t); }
    }
    pub fn widoczna(&self, oznaczenie: &str) -> bool { !self.ukryte.iter().any(|u| u == oznaczenie) }
    pub fn przelacz(&mut self, oznaczenie: &str) {
        if let Some(i) = self.ukryte.iter().position(|u| u == oznaczenie) { self.ukryte.remove(i); } else { self.ukryte.push(oznaczenie.to_string()); }
    }
}

//! Notatki uzytkownika "do poprawy" wskazane na plytce (czesc, sciezka, przelotka, siec albo miejsce)
//! - plik `.wedmpcb/<nazwa>/notatki.json`. Okno je zaklada, agent czyta i zamyka odpowiedzia.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Cel {
    /// czesc, sciezka, przelotka, pad, miejsce
    pub rodzaj: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub oznaczenie: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub uuid: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub siec: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub warstwa: String,
    /// punkt na plytce w mm (uklad KiCada: x w prawo, y w dol) + wysokosc z
    pub punkt: [f64; 3],
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Notatka {
    pub nr: u32,
    pub tekst: String,
    /// otwarta, w_toku, zrobione, pytanie
    pub stan: String,
    #[serde(default)]
    pub odpowiedz: String,
    pub cel: Cel,
    /// kamera w chwili pisania: yaw, pitch (radiany), cel x, y, z, odleglosc
    #[serde(default)]
    pub kamera: Option<[f64; 6]>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Notatki {
    pub notatki: Vec<Notatka>,
}

pub fn sciezka(plytka: &Path) -> PathBuf { crate::pliki::folder(plytka).join("notatki.json") }

impl Notatki {
    pub fn wczytaj(plytka: &Path) -> Notatki {
        std::fs::read_to_string(sciezka(plytka)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn zapisz(&self, plytka: &Path) -> Result<(), String> {
        let t = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let p = sciezka(plytka);
        let tmp = p.with_extension("json.zapis");
        std::fs::write(&tmp, t).map_err(|e| e.to_string())?;
        std::fs::rename(tmp, p).map_err(|e| e.to_string())
    }
    pub fn nastepny_nr(&self) -> u32 { self.notatki.iter().map(|n| n.nr).max().unwrap_or(0) + 1 }
    pub fn do_zrobienia(&self) -> impl Iterator<Item = &Notatka> { self.notatki.iter().filter(|n| n.stan == "otwarta" || n.stan == "w_toku") }
}

impl Cel {
    /// Opis dla czlowieka i agenta, np. "część U3 (ESP32-S31)", "ścieżka sieci GND na F.Cu".
    pub fn opis(&self) -> String {
        let m = format!("x={:.2} y={:.2}", self.punkt[0], self.punkt[1]);
        match self.rodzaj.as_str() {
            "czesc" => format!("część {} ({m})", self.oznaczenie),
            "pad" => format!("pad {} sieci {} ({m})", self.oznaczenie, self.siec),
            "sciezka" => format!("ścieżka sieci {} na {} (uuid {}, {m})", self.siec, self.warstwa, self.uuid),
            "przelotka" => format!("przelotka sieci {} (uuid {}, {m})", self.siec, self.uuid),
            "polaczenie" => format!("brakujące połączenie sieci {} ({m})", self.siec),
            _ => format!("miejsce na płytce {m}{}", if self.warstwa.is_empty() { String::new() } else { format!(", strona {}", self.warstwa) }),
        }
    }
}

//! Klasy sieci z projektu KiCada (`.kicad_pro` obok plytki): szerokosc sciezki i przelotka dla sieci.
//! Dzieki temu sciezka narysowana w oknie albo przez agenta ma te same wymiary, jakie ustawiono w KiCadzie.
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Klasa {
    pub nazwa: String,
    pub szerokosc: f64,
    pub przelotka: f64,
    pub otwor: f64,
    pub przeswit: f64,
}

#[derive(Clone, Debug)]
pub struct Reguly {
    pub klasy: Vec<Klasa>,
    /// (wzorzec z * i ?, klasa)
    pub wzorce: Vec<(String, String)>,
    pub min_szerokosc: f64,
    pub min_przeswit: f64,
}

impl Default for Reguly {
    fn default() -> Self {
        Reguly { klasy: vec![Klasa { nazwa: "Default".into(), szerokosc: 0.2, przelotka: 0.6, otwor: 0.3, przeswit: 0.2 }], wzorce: vec![], min_szerokosc: 0.1, min_przeswit: 0.1 }
    }
}

fn pasuje(wzor: &str, t: &str) -> bool {
    fn idz(w: &[u8], t: &[u8]) -> bool {
        match (w.first(), t.first()) {
            (None, None) => true,
            (Some(b'*'), _) => idz(&w[1..], t) || (!t.is_empty() && idz(w, &t[1..])),
            (Some(b'?'), Some(_)) => idz(&w[1..], &t[1..]),
            (Some(a), Some(b)) if a == b => idz(&w[1..], &t[1..]),
            _ => false,
        }
    }
    idz(wzor.as_bytes(), t.as_bytes())
}

impl Reguly {
    pub fn wczytaj(plytka: &Path) -> Reguly {
        let mut r = Reguly::default();
        let t = match std::fs::read_to_string(plytka.with_extension("kicad_pro")) { Ok(t) => t, Err(_) => return r };
        let v: serde_json::Value = match serde_json::from_str(&t) { Ok(v) => v, Err(_) => return r };
        let ns = &v["net_settings"];
        let klasy: Vec<Klasa> = ns["classes"].as_array().map(|a| a.iter().map(|c| Klasa {
            nazwa: c["name"].as_str().unwrap_or("").to_string(),
            szerokosc: c["track_width"].as_f64().unwrap_or(0.2),
            przelotka: c["via_diameter"].as_f64().unwrap_or(0.6),
            otwor: c["via_drill"].as_f64().unwrap_or(0.3),
            przeswit: c["clearance"].as_f64().unwrap_or(0.2),
        }).collect()).unwrap_or_default();
        if !klasy.is_empty() { r.klasy = klasy; }
        if let Some(a) = ns["netclass_patterns"].as_array() {
            r.wzorce = a.iter().filter_map(|p| Some((p["pattern"].as_str()?.to_string(), p["netclass"].as_str()?.to_string()))).collect();
        }
        if let Some(m) = ns["netclass_assignments"].as_object() {
            for (siec, k) in m {
                let k = k.as_str().map(String::from).or_else(|| k.as_array().and_then(|a| a.first()).and_then(|x| x.as_str()).map(String::from));
                if let Some(k) = k { r.wzorce.insert(0, (siec.clone(), k)); }
            }
        }
        let ds = &v["board"]["design_settings"]["rules"];
        r.min_szerokosc = ds["min_track_width"].as_f64().unwrap_or(0.1);
        r.min_przeswit = ds["min_clearance"].as_f64().unwrap_or(0.1);
        r
    }

    pub fn klasa(&self, siec: &str) -> &Klasa {
        let nazwa = self.wzorce.iter().find(|(w, _)| pasuje(w, siec)).map(|(_, k)| k.as_str()).unwrap_or("Default");
        self.klasy.iter().find(|k| k.nazwa == nazwa).or_else(|| self.klasy.iter().find(|k| k.nazwa == "Default")).unwrap_or(&self.klasy[0])
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    #[test]
    fn wzorce_z_gwiazdka() {
        assert!(pasuje("RF_*", "RF_ANT"));
        assert!(!pasuje("RF_*", "GPS_RF"));
        assert!(pasuje("GPS_RF*", "GPS_RF"));
        let mut r = Reguly::default();
        r.klasy.push(Klasa { nazwa: "RF".into(), szerokosc: 0.33, przelotka: 0.45, otwor: 0.3, przeswit: 0.15 });
        r.wzorce.push(("RF_*".into(), "RF".into()));
        assert_eq!(r.klasa("RF_CHIP").szerokosc, 0.33);
        assert_eq!(r.klasa("GND").nazwa, "Default");
    }
}

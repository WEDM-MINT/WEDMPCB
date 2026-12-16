//! (#35, 2026-12-14) Nazwane grupy zaznaczen. Uzytkownik zaznacza ramka kilka elementow, zapisuje je jako grupe
//! ("zasilanie", "antena") i potem odwoluje sie do nich w rozmowie z agentem - lista grup idzie z kazda wiadomoscia.
//! Plik: `.wedmpcb/<plytka>/grupy.json`. Logika osobno od okna, zeby dalo sie ja sprawdzic testem.

use crate::wskazywanie::Wybor;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Grupa {
    pub nazwa: String,
    pub elementy: Vec<Wybor>,
}

/// Element jako tekst do pliku; brakujace polaczenie (numer z biezacej listy) nie przetrwa zmian, wiec pomijane.
fn do_tekstu(w: &Wybor) -> Option<String> {
    Some(match w {
        Wybor::Czesc(o) => format!("czesc:{o}"),
        Wybor::Pad(o, n) => format!("pad:{o}:{n}"),
        Wybor::Sciezka(u) => format!("sciezka:{u}"),
        Wybor::Przelotka(u) => format!("przelotka:{u}"),
        Wybor::Miejsce(q, spod) => format!("miejsce:{}:{}:{}", q[0], q[1], spod),
        Wybor::Brak(_) => return None,
    })
}

fn z_tekstu(t: &str) -> Option<Wybor> {
    let c: Vec<&str> = t.split(':').collect();
    Some(match c.as_slice() {
        ["czesc", o] => Wybor::Czesc(o.to_string()),
        ["pad", o, n] => Wybor::Pad(o.to_string(), n.to_string()),
        ["sciezka", u] => Wybor::Sciezka(u.to_string()),
        ["przelotka", u] => Wybor::Przelotka(u.to_string()),
        ["miejsce", x, y, s] => Wybor::Miejsce([x.parse().ok()?, y.parse().ok()?], *s == "true"),
        _ => return None,
    })
}

pub fn do_json(g: &[Grupa]) -> String {
    let v: Vec<serde_json::Value> = g.iter().map(|g| serde_json::json!({
        "nazwa": g.nazwa,
        "elementy": g.elementy.iter().filter_map(do_tekstu).collect::<Vec<_>>(),
    })).collect();
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

pub fn z_json(t: &str) -> Vec<Grupa> {
    let v: Vec<serde_json::Value> = serde_json::from_str(t).unwrap_or_default();
    v.iter().filter_map(|g| Some(Grupa {
        nazwa: g["nazwa"].as_str()?.to_string(),
        elementy: g["elementy"].as_array()?.iter().filter_map(|e| z_tekstu(e.as_str()?)).collect(),
    })).collect()
}

pub fn wczytaj(plik: &Path) -> Vec<Grupa> {
    std::fs::read_to_string(plik).map(|t| z_json(&t)).unwrap_or_default()
}

pub fn zapisz(plik: &Path, g: &[Grupa]) -> Result<(), String> {
    std::fs::write(plik, do_json(g)).map_err(|e| format!("grupy: {e}"))
}

/// Nazwa dla nowej grupy: podana (bez spacji na brzegach) albo "grupa N"; powtorzona dostaje numer.
pub fn nowa_nazwa(g: &[Grupa], chciana: &str) -> String {
    let baza = chciana.trim();
    let jest = |n: &str| g.iter().any(|x| x.nazwa.eq_ignore_ascii_case(n));
    if !baza.is_empty() && !jest(baza) { return baza.to_string(); }
    let baza = if baza.is_empty() { "grupa" } else { baza };
    (1..).map(|i| format!("{baza} {i}")).find(|n| !jest(n)).unwrap()
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn zapis_i_odczyt_grup() {
        let g = vec![
            Grupa { nazwa: "zasilanie".into(), elementy: vec![Wybor::Czesc("U1".into()), Wybor::Pad("U3".into(), "5".into()), Wybor::Sciezka("ab-12".into()), Wybor::Brak(3)] },
            Grupa { nazwa: "antena".into(), elementy: vec![Wybor::Przelotka("v1".into()), Wybor::Miejsce([1.5, -2.25], true)] },
        ];
        let w = z_json(&do_json(&g));
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].elementy, vec![Wybor::Czesc("U1".into()), Wybor::Pad("U3".into(), "5".into()), Wybor::Sciezka("ab-12".into())]);
        assert_eq!(w[1], g[1]);
        assert!(z_json("zepsuty").is_empty());
    }

    #[test]
    fn nazwy_sie_nie_powtarzaja() {
        let g = vec![Grupa { nazwa: "grupa 1".into(), elementy: vec![] }, Grupa { nazwa: "Antena".into(), elementy: vec![] }];
        assert_eq!(nowa_nazwa(&g, ""), "grupa 2");
        assert_eq!(nowa_nazwa(&g, " zasilanie "), "zasilanie");
        assert_eq!(nowa_nazwa(&g, "antena"), "antena 1");
    }
}

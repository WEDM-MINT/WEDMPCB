//! (#36, 2026-12-14) Nadruki na obudowach - to, co fabrycznie jest napisane na prawdziwej czesci
//! (prosba uzytkownika: "opisy maja byc takie jak na komponentach w rzeczywistosci, a nie te ze schematu").
//! Nadruk czesto rozni sie od numeru katalogowego (GD25Q128EWIGR -> "25Q128EWIG", cewka 1 uH -> "1R0"),
//! dlatego jest tabela. Czesci bez znanego nadruku zostaja bez napisu (jak np. kondensatory w rzeczywistosci).
//! Poprawki uzytkownika: plik `.wedmpcb/<plytka>/nadruki.txt`, linie `OZNACZENIE = linia 1 | linia 2`
//! (pusta prawa strona = bez napisu, `ciemny:` na poczatku = ciemny napis na jasnej obudowie).

use kicad::Czesc;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Nadruk {
    pub linie: Vec<String>,
    /// ciemny napis (metalowa pokrywka, naklejka modulu); inaczej jasny, jak grawer laserem na czarnym plastiku
    pub ciemny: bool,
}

fn n(linie: &[&str], ciemny: bool) -> Option<Nadruk> {
    Some(Nadruk { linie: linie.iter().map(|s| s.to_string()).collect(), ciemny })
}

/// Nadruk z tabeli (po wartosci czesci). Pewne: wg not katalogowych producentow; reszta - patrz nadruki.txt.
pub fn z_tabeli(c: &Czesc) -> Option<Nadruk> {
    let w = c.wartosc.to_uppercase();
    let zaczyna = |p: &str| w.starts_with(p);
    // uklady scalone: nadruk = nazwa ukladu (bez koncowek opakowania)
    if zaczyna("ESP32-S31") { return n(&["ESP32-S31", "NRV16"], false); }
    if zaczyna("ESP32-S3") { return n(&["ESP32-S3"], false); }
    if zaczyna("AXP2101") { return n(&["AXP2101"], false); }
    if zaczyna("ES8311") { return n(&["ES8311"], false); }
    if zaczyna("ES7210") { return n(&["ES7210"], false); }
    if zaczyna("NS4150B") { return n(&["NS4150B"], false); }
    if zaczyna("GD25Q128E") { return n(&["GD", "25Q128EWIG"], false); }
    if zaczyna("GD5F1GM7") { return n(&["GD", "5F1GM7UEYIG"], false); }
    if zaczyna("MAX-F10S") { return n(&["u-blox", "MAX-F10S"], true); }
    if zaczyna("USBLC6-2") { return n(&["UL26"], false); }
    if zaczyna("BSS138") { return n(&["SS"], false); }
    if zaczyna("B5819WS") { return n(&["SL"], false); }
    // kwarc: czestotliwosc na metalowej pokrywce
    if c.oznaczenie.starts_with('Y') {
        let f = w.split_whitespace().next().unwrap_or("");
        if let Some(m) = f.strip_suffix("MHZ") { return n(&[&format!("{:.3}", m.parse::<f64>().ok()?)], true); }
        if let Some(k) = f.strip_suffix("KHZ") { return n(&[&format!("{:.3}", k.parse::<f64>().ok()?)], true); }
    }
    // cewki mocy 1008 i wieksze: kod indukcyjnosci (1uH -> 1R0, 10uH -> 100); male cewki RF bez napisu
    if c.oznaczenie.starts_with('L') && (c.korpus[2] - c.korpus[0]).max(c.korpus[3] - c.korpus[1]) >= 2.0 {
        let v: f64 = w.strip_suffix("UH")?.replace(',', ".").parse().ok()?;
        return n(&[&kod_uh(v)], false);
    }
    None
}

/// Kod indukcyjnosci w uH jak na obudowie: 1.0 -> "1R0", 2.2 -> "2R2", 10 -> "100", 47 -> "470", 0.47 -> "R47".
pub fn kod_uh(v: f64) -> String {
    if v < 1.0 { return format!("R{:02}", (v * 100.0).round() as u32); }
    if v < 10.0 { let t = (v * 10.0).round() as u32; return format!("{}R{}", t / 10, t % 10); }
    let mut m = v; let mut e = 0;
    while m >= 100.0 { m /= 10.0; e += 1; }
    format!("{}{}", m.round() as u32, e)
}

/// Poprawki z pliku: oznaczenie -> nadruk (None = bez napisu).
pub fn poprawki(tekst: &str) -> HashMap<String, Option<Nadruk>> {
    let mut o = HashMap::new();
    for l in tekst.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') { continue; }
        let (k, w) = match l.split_once('=') { Some(x) => x, None => continue };
        let mut w = w.trim();
        let ciemny = w.starts_with("ciemny:");
        if ciemny { w = w["ciemny:".len()..].trim(); }
        let linie: Vec<String> = w.split('|').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        o.insert(k.trim().to_string(), if linie.is_empty() { None } else { Some(Nadruk { linie, ciemny }) });
    }
    o
}

pub fn nadruk(c: &Czesc, popr: &HashMap<String, Option<Nadruk>>) -> Option<Nadruk> {
    match popr.get(&c.oznaczenie) { Some(x) => x.clone(), None => z_tabeli(c) }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn kody_cewek() {
        assert_eq!(kod_uh(1.0), "1R0");
        assert_eq!(kod_uh(2.2), "2R2");
        assert_eq!(kod_uh(10.0), "100");
        assert_eq!(kod_uh(47.0), "470");
        assert_eq!(kod_uh(220.0), "221");
        assert_eq!(kod_uh(0.47), "R47");
    }
}

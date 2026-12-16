//! Rodzaj sieci po nazwie: masa, zasilanie, wrazliwa albo sygnal (#16, #17, 2026-12-14).
//! Uzytkownik chce od razu widziec na plytce pady masy i zasilania. Schemat czesto nie oznacza nozek jako
//! zasilajacych (wszystkie "passive"), wiec rozpoznajemy po nazwie sieci: slowa (czesci nazwy miedzy _ - / + .)
//! typu 3V3, 1V8, 1P8, 5V, VDD.., VCC.., VBUS, VSYS, BAT, ALDO1, DCDC2. Slowo sterujace (EN, ADC, SENSE...)
//! robi z sieci sygnal: "LCD_PWR_EN" i "BAT_ADC" to nie zasilanie.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RodzajSieci { Masa, Zasilanie, Wrazliwa, Sygnal }

/// #17: linie, na ktore trzeba uwazac od poczatku prowadzenia (prosba uzytkownika): zegary, kwarc, RF i antena,
/// szybkie magistrale (USB, karta SD, flash/PSRAM QSPI, dane ekranu). Po nazwie, a do tego (`rodzaje`)
/// kazda siec dotykajaca kwarcu (Y.., X..) albo anteny (AE.., ANT..), nawet z nijaka nazwa.
const ZEGARY: &[&str] = &["CLK", "SCLK", "SCK", "BCK", "BCLK", "MCLK", "PCLK", "XCLK", "XTAL", "XTAL32", "OSC", "OSCI", "OSCO", "XIN", "XOUT", "XI", "XO", "32K", "32KHZ"];
const RF: &[&str] = &["RF", "ANT", "ANTENNA", "LNA"];
const MAGISTRALE: &[&str] = &["USB", "USJ", "SD", "SDC", "SDIO", "EMMC", "FL", "FLASH", "PSRAM", "QSPI", "OSPI", "SPIRAM", "LCD", "MIPI", "DSI", "CSI", "HDMI", "ETH", "RMII", "NAND"];

fn linia_magistrali(s: &str) -> bool {
    let b = s.as_bytes();
    let po = |p: &str| s.len() > p.len() && s.starts_with(p) && b[p.len()..].iter().all(|c| c.is_ascii_digit());
    ["DP", "DM", "DN", "CMD", "SI", "SO", "HD", "WP", "MOSI", "MISO"].contains(&s) || po("D") || po("IO") || po("DQ") || po("DAT")
}

fn wrazliwa_po_nazwie(slowa: &[&str]) -> bool {
    if slowa.iter().any(|s| ZEGARY.contains(s) || RF.contains(s)) { return true; }
    slowa.first().map(|p| MAGISTRALE.contains(p)).unwrap_or(false) && slowa.iter().skip(1).any(|s| linia_magistrali(s))
}

const STERUJACE: &[&str] = &["EN", "ADC", "SENSE", "SNS", "DET", "INT", "IRQ", "OK", "PG", "CTRL", "ON", "OFF", "STAT", "CHG", "CHGLED", "LED", "PU", "TS"];

fn slowo_zasilania(s: &str) -> bool {
    let b = s.as_bytes();
    let cyfry = |x: &[u8]| !x.is_empty() && x.iter().all(|c| c.is_ascii_digit());
    // 3V3, 1V8, 5V, 12V, 5V0, 1P8
    if let Some(i) = s.find(['V', 'P']) {
        if cyfry(&b[..i]) && (i + 1 == b.len() || cyfry(&b[i + 1..])) { return true; }
    }
    if ["VBUS", "VSYS", "VBAT", "BAT", "VIN", "VSYS_L", "VBACKUP", "VRTC"].contains(&s) { return true; }
    if s.starts_with("VDD") || s.starts_with("VCC") || s.starts_with("AVDD") || s.starts_with("DVDD") { return true; }
    // V3, V5 (np. V3_3)
    if b.len() >= 2 && b[0] == b'V' && cyfry(&b[1..]) { return true; }
    // wyjscia stabilizatorow PMU: ALDO1, BLDO2, DLDO1, CPULDO, DCDC1
    let bez_cyfr = s.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(bez_cyfr, "LDO" | "ALDO" | "BLDO" | "CLDO" | "DLDO" | "CPULDO" | "CPUSLDO" | "DCDC" | "BUCK")
}

pub fn rodzaj_sieci(nazwa: &str) -> RodzajSieci {
    if nazwa.is_empty() || nazwa.starts_with("unconnected-") || nazwa.starts_with("Net-(") { return RodzajSieci::Sygnal; }
    let u = nazwa.to_uppercase();
    let slowa: Vec<&str> = u.split(|c: char| !c.is_ascii_alphanumeric()).filter(|s| !s.is_empty()).collect();
    if slowa.iter().any(|s| s.contains("GND") || *s == "VSS" || *s == "AVSS" || *s == "DVSS") { return RodzajSieci::Masa; }
    if slowa.iter().any(|s| STERUJACE.contains(s)) { return RodzajSieci::Sygnal; }
    if u.starts_with('+') || slowa.iter().any(|s| slowo_zasilania(s)) { return RodzajSieci::Zasilanie; }
    if wrazliwa_po_nazwie(&slowa) { return RodzajSieci::Wrazliwa; }
    RodzajSieci::Sygnal
}

/// Rodzaj kazdej sieci plytki: po nazwie, a sygnal dotykajacy kwarcu albo anteny -> wrazliwa (#17).
pub fn rodzaje(p: &crate::Plytka) -> std::collections::HashMap<String, RodzajSieci> {
    let mut m = std::collections::HashMap::new();
    for c in &p.czesci {
        let oz = c.oznaczenie.to_uppercase();
        let litery: String = oz.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        let kwarc_antena = matches!(litery.as_str(), "Y" | "X" | "XTAL" | "AE" | "ANT");
        for pd in &c.pady {
            if pd.siec.is_empty() { continue; }
            let r = m.entry(pd.siec.clone()).or_insert_with(|| rodzaj_sieci(&pd.siec));
            if kwarc_antena && *r == RodzajSieci::Sygnal && !pd.siec.starts_with("unconnected-") { *r = RodzajSieci::Wrazliwa; }
        }
    }
    m
}

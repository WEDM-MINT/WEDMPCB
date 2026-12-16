//! Opisy plytki tekstem dla agenta (narzedzia stan, czesci, siec, polaczenia) - krotko, zeby nie puchla rozmowa.
use kicad::polaczenia::braki;
use kicad::Plytka;
use std::fmt::Write;
use std::path::Path;

pub fn stan(sciezka: &Path, p: &Plytka) -> String {
    let b = p.obwiednia();
    let mut o = String::new();
    let _ = writeln!(o, "Płytka: {}", sciezka.display());
    let _ = writeln!(o, "Wymiar {:.2} x {:.2} mm (x {:.2}..{:.2}, y {:.2}..{:.2}), grubość {} mm, warstwy miedzi: {}", b[2] - b[0], b[3] - b[1], b[0], b[2], b[1], b[3], p.grubosc, p.miedz.join(", "));
    let gora = p.czesci.iter().filter(|c| !c.spod).count();
    let _ = writeln!(o, "Części: {} (góra F: {gora}, spód B: {}), ścieżki: {}, przelotki: {}, strefy: {}, sieci: {}", p.czesci.len(), p.czesci.len() - gora, p.sciezki.len(), p.przelotki.len(), p.strefy.len(), p.sieci().len());
    let br = braki(p, None);
    let _ = writeln!(o, "Brakujące połączenia: {}", br.len());
    let mut wg: std::collections::BTreeMap<&str, usize> = Default::default();
    for x in &br { *wg.entry(x.siec.as_str()).or_default() += 1; }
    let mut wg: Vec<_> = wg.into_iter().collect();
    wg.sort_by(|a, b| b.1.cmp(&a.1));
    if !wg.is_empty() {
        let _ = writeln!(o, "  wg sieci: {}", wg.iter().take(40).map(|(s, n)| format!("{s} {n}")).collect::<Vec<_>>().join(", "));
    }
    if praca::pliki::otwarty_w_kicadzie(sciezka) { let _ = writeln!(o, "Uwaga: plik jest otwarty w KiCadzie - użytkownik musi go tam wczytać ponownie po zmianach."); }
    if let Some(d) = praca::kicad_cli::wczytaj_drc(sciezka) { let _ = writeln!(o, "Ostatni DRC ({}): {} naruszeń, {} niepołączonych", d.data, d.naruszenia.len(), d.niepolaczone); }
    let n = praca::notatki::Notatki::wczytaj(sciezka);
    let _ = writeln!(o, "Notatki do zrobienia: {}", n.do_zrobienia().count());
    let r = praca::reguly::Reguly::wczytaj(sciezka);
    let _ = writeln!(o, "Klasy sieci: {}", r.klasy.iter().map(|k| format!("{} (ścieżka {} mm, przelotka {}/{} mm, prześwit {} mm)", k.nazwa, k.szerokosc, k.przelotka, k.otwor, k.przeswit)).collect::<Vec<_>>().join("; "));
    o
}

pub fn czesci(p: &Plytka, filtr: &str, szczegoly: bool, ukryte: &[String]) -> String {
    let mut o = String::new();
    let f = filtr.to_lowercase();
    let mut n = 0;
    for c in &p.czesci {
        if !f.is_empty() && !c.oznaczenie.to_lowercase().contains(&f) && !c.wartosc.to_lowercase().contains(&f) && !c.obudowa.to_lowercase().contains(&f) { continue; }
        n += 1;
        let _ = writeln!(o, "{} {} [{}] x={} y={} kąt={} strona={}{}{}{} korpus {:.2}x{:.2}",
            c.oznaczenie, c.wartosc, c.obudowa.rsplit(':').next().unwrap_or(""), c.poz[0], c.poz[1], c.kat, if c.spod { "B" } else { "F" },
            if c.zablokowana { " zablokowana" } else { "" }, if c.dnp { " nie_montowana" } else { "" }, if ukryte.contains(&c.oznaczenie) { " ukryta_w_oknie" } else { "" },
            c.korpus[2] - c.korpus[0], c.korpus[3] - c.korpus[1]);
        if szczegoly {
            for pd in &c.pady {
                let _ = writeln!(o, "    pad {} {} x={:.3} y={:.3} {:.2}x{:.2} {}", pd.numer, if pd.siec.is_empty() { "-" } else { &pd.siec }, pd.poz[0], pd.poz[1], pd.rozmiar[0], pd.rozmiar[1], pd.warstwy.join(","));
            }
        }
    }
    if n == 0 { o.push_str("brak części pasujących do filtra\n"); }
    o
}

pub fn siec(p: &Plytka, nazwa: &str, sciezka: &Path) -> String {
    let mut o = String::new();
    let k = praca::reguly::Reguly::wczytaj(sciezka);
    let k = k.klasa(nazwa);
    let _ = writeln!(o, "Sieć {nazwa}: klasa {} (ścieżka {} mm, przelotka {}/{} mm)", k.nazwa, k.szerokosc, k.przelotka, k.otwor);
    for c in &p.czesci {
        for pd in c.pady.iter().filter(|x| x.siec == nazwa) {
            let _ = writeln!(o, "  pad {}.{} x={:.3} y={:.3} {}", c.oznaczenie, pd.numer, pd.poz[0], pd.poz[1], pd.warstwy.join(","));
        }
    }
    for s in p.sciezki.iter().filter(|s| s.siec == nazwa) {
        // (#59, 2026-12-14) luk oznaczony, zeby agent wiedzial, ze to zaokraglenie (narzedzie edytuj_sciezke), a nie prosty odcinek
        let luk = s.srodek.map(|m| format!(" łuk przez ({:.3},{:.3})", m[0], m[1])).unwrap_or_default();
        let _ = writeln!(o, "  ścieżka {} {} szer {} ({:.3},{:.3})-({:.3},{:.3}){}{}", s.uuid, s.warstwa, s.szer, s.a[0], s.a[1], s.b[0], s.b[1], luk, if s.zablokowana { " zablokowana" } else { "" });
    }
    for v in p.przelotki.iter().filter(|v| v.siec == nazwa) {
        let _ = writeln!(o, "  przelotka {} x={:.3} y={:.3} {}/{}", v.uuid, v.poz[0], v.poz[1], v.srednica, v.otwor);
    }
    for z in p.strefy.iter().filter(|z| z.siec == nazwa) {
        let _ = writeln!(o, "  wylewka {} na {} ({} wypełnień)", z.uuid, z.warstwy.join(","), z.wypelnienia.len());
    }
    o.push_str(&polaczenia(p, Some(nazwa)));
    o
}

pub fn polaczenia(p: &Plytka, siec: Option<&str>) -> String {
    let b = braki(p, siec);
    let mut o = format!("Brakujące połączenia{}: {}\n", siec.map(|s| format!(" sieci {s}")).unwrap_or_default(), b.len());
    for x in b.iter().take(300) {
        let _ = writeln!(o, "  {}: {} ({:.3},{:.3} {}) -> {} ({:.3},{:.3} {}) {:.2} mm", x.siec, x.a.opis, x.a.poz[0], x.a.poz[1], x.a.warstwy.join(","), x.b.opis, x.b.poz[0], x.b.poz[1], x.b.warstwy.join(","), x.dlugosc);
    }
    if b.len() > 300 { let _ = writeln!(o, "  ... i {} więcej (podaj siec)", b.len() - 300); }
    o
}

pub fn notatki(sciezka: &Path, wszystkie: bool) -> String {
    let n = praca::notatki::Notatki::wczytaj(sciezka);
    let mut o = String::new();
    for x in &n.notatki {
        if !wszystkie && !(x.stan == "otwarta" || x.stan == "w_toku") { continue; }
        let _ = writeln!(o, "Notatka {} [{}]: {} -> \"{}\"{}", x.nr, x.stan, x.cel.opis(), x.tekst, if x.odpowiedz.is_empty() { String::new() } else { format!(" (odpowiedź: {})", x.odpowiedz) });
    }
    if o.is_empty() { o = "Brak notatek do zrobienia.\n".into(); }
    o
}

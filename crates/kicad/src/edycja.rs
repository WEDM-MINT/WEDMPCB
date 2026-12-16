//! Zmiany plytki zapisywane prosto w tekscie `.kicad_pcb`: przesuniecie, obrot i przeniesienie czesci na druga strone,
//! nowe sciezki i przelotki, usuwanie. Zmieniane sa tylko potrzebne fragmenty - reszta pliku zostaje co do znaku.
//! Jedno miejsce dla okna i dla serwera MCP (zasada 3 w docs/BUDOWA.md).
use crate::plytka::Plytka;
use crate::sexpr::{czytaj, cytuj, liczba, podmien, poczatek_linii, Wezel};

#[derive(Clone, Debug, PartialEq)]
pub enum Zmiana {
    /// Polozenie (mm), kat (stopnie, bezwzglednie) i strona czesci; None = bez zmian.
    Czesc { oznaczenie: String, x: Option<f64>, y: Option<f64>, kat: Option<f64>, spod: Option<bool> },
    /// Sciezka z lamanej: kolejne punkty na jednej warstwie.
    Sciezka { siec: String, warstwa: String, szer: f64, punkty: Vec<[f64; 2]> },
    Przelotka { siec: String, poz: [f64; 2], srednica: f64, otwor: f64 },
    /// Usuwa sciezke, luk, przelotke albo strefe o tym uuid.
    Usun { uuid: String },
    /// Usuwa wszystkie niezablokowane sciezki i przelotki sieci.
    UsunSiec { siec: String },
    /// #20: zmiana istniejacego odcinka (uuid): nowy poczatek, koniec, szerokosc; None = bez zmian.
    Odcinek { uuid: String, a: Option<[f64; 2]>, b: Option<[f64; 2]>, szer: Option<f64> },
    /// #20: luk sciezki przez trzy punkty (poczatek, punkt na luku, koniec) - zaokraglenie naroznika.
    Luk { siec: String, warstwa: String, szer: f64, a: [f64; 2], srodek: [f64; 2], b: [f64; 2] },
    /// #26: nowe polozenie istniejacej przelotki (uuid).
    PrzesunPrzelotke { uuid: String, poz: [f64; 2] },
    /// #39: nowy zewnetrzny obrys plytki - narozniki i promienie zaokraglen (`crate::obrys`).
    Obrys { wierz: Vec<[f64; 2]>, r: Vec<f64> },
    /// #52: nowe wypelnienia stref (bloki `filled_polygon` policzone przez KiCada): (uuid strefy, teksty blokow).
    /// Zmienia tylko te bloki - reszta pliku zostaje bajt w bajt (zasada 1). Strefa bez uuid w pliku = blad.
    Wypelnienia { strefy: Vec<(String, Vec<String>)> },
}

/// #52 (2026-12-14): bloki `filled_polygon` kazdej strefy z pliku zapisanego przez KiCada: (uuid strefy, teksty blokow).
/// Teksty sa gotowe do wstawienia (z wewnetrznymi wcieciami KiCada), bez wciecia przed pierwszym nawiasem.
pub fn bloki_wypelnien(tekst: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let k = czytaj(tekst)?;
    Ok(k.wszystkie("zone").map(|z| {
        let id = z.wartosc("uuid").or_else(|| z.wartosc("tstamp")).unwrap_or("").to_string();
        let b = z.wszystkie("filled_polygon").map(|f| { let (a, b) = f.zakres(); tekst[a..b].to_string() }).collect();
        (id, b)
    }).collect())
}

/// Zablokowane elementy (locked, #47 2026-12-14 - jedna zasada): CZESC zablokowana w KiCadzie nie jest ruszana
/// (Czesc zwraca blad, przesun_grupe tez) - to wola uzytkownika w KiCadzie. SCIEZKI zablokowane edytujemy
/// (Odcinek, Usun, ciagniecie za czescia), bo generator plytki zablokowal wszystkie a uzytkownik je poprawia (#19, #20);
/// jedynie hurtowe `UsunSiec` pomija zablokowane sciezki, zeby jednym poleceniem nie skasowac czegos swiadomie zamrozonego.
/// Przelotki nie maja w naszym modelu znacznika locked.
///
/// Stosuje zmiany po kolei; zwraca nowy tekst (sprawdzony: da sie go odczytac jako plytke).
pub fn zastosuj(tekst: &str, zmiany: &[Zmiana]) -> Result<String, String> {
    // (#73) KiCad w Windowsie konczy linie znakami CR LF. Zmieniamy tekst z samym LF i oddajemy z CR LF, zeby plik
    // nie mial mieszanych koncow linii. Plik juz mieszany zostaje, jaki byl (zasada 1).
    let crlf = tekst.matches("\r\n").count();
    if crlf > 0 && crlf == tekst.matches('\n').count() {
        return zastosuj_lf(&tekst.replace("\r\n", "\n"), zmiany).map(|n| n.replace('\n', "\r\n"));
    }
    zastosuj_lf(tekst, zmiany)
}

fn zastosuj_lf(tekst: &str, zmiany: &[Zmiana]) -> Result<String, String> {
    let mut t = tekst.to_string();
    // (#45, 2026-12-14) Parsowanie raz na zmiane zamiast 2-4: drzewo sprawdzone po ciagnieciu sciezek jest
    // tym samym tekstem, ktory zobaczy nastepna zmiana, wiec zostaje w `cache`.
    let mut cache: Option<(Wezel, Plytka)> = None;
    let mut od = 0;
    while od < zmiany.len() {
        // (#45, 2026-12-16) Kolejne niezalezne zmiany ida razem z jednego parsowania: przesuniecie 40 czesci
        // czytalo caly plik 40 razy (0,6 s w watku okna).
        let ile = niezalezne(&zmiany[od..]);
        let grupa = &zmiany[od..od + ile];
        od += ile;
        let (k, p) = match cache.take() { Some(x) => x, None => { let k = czytaj(&t)?; let p = Plytka::z_wezla(&k)?; (k, p) } };
        let mut lt = vec![];
        for z in grupa { lt.extend(latki(&t, &k, &p, z)?); }
        // (#43, 2026-12-14, przeglad kodu) liczba nieskonczona albo NaN (np. odcinek dlugosci 0 przy zaokraglaniu)
        // przechodzi przez parser Rusta jako liczba - KiCad takiego pliku nie otworzy, wiec zmiana odpada w calosci
        if lt.iter().any(|(_, _, s)| s.split(|c: char| c.is_whitespace() || c == '(' || c == ')').any(|w| { let w = w.trim_start_matches(['-', '+']).to_ascii_lowercase(); w == "nan" || w == "inf" || w == "infinity" })) {
            return Err("zmiana dała niepoprawną liczbę (NaN/nieskończoność) - nic nie zapisano".into());
        }
        t = podmien(&t, lt)?;
        // sciezki doprowadzone do padow ida za czescia (#10); przy zmianie strony pady zmieniaja warstwe,
        // wiec sciezki zostaja na miejscu (jak w KiCadzie - polaczenie i tak trzeba poprowadzic od nowa)
        let przesuniete: Vec<&str> = grupa.iter().filter_map(|z| match z {
            Zmiana::Czesc { oznaczenie, spod, .. } if !p.czesc(oznaczenie).map(|c| spod.map(|s| s != c.spod).unwrap_or(false)).unwrap_or(false) => Some(oznaczenie.as_str()),
            _ => None,
        }).collect();
        if !przesuniete.is_empty() {
            let k2 = czytaj(&t)?;
            let p2 = Plytka::z_wezla(&k2)?;
            match ciagnij_sciezki(&p, &p2, &k2, &t, &przesuniete)? {
                Some(nowy) => t = nowy,
                None => cache = Some((k2, p2)),
            }
        }
    }
    // tekst z `cache` jest juz odczytany jako plytka, wiec sprawdzony
    if cache.is_none() { Plytka::z_tekstu(&t).map_err(|e| format!("po zmianie plik byłby niepoprawny: {e}"))?; }
    Ok(t)
}

/// Ile zmian od poczatku listy mozna zastosowac razem z jednego odczytu pliku (#45, 2026-12-16):
/// - rozne czesci (kazda zmienia tylko swoj fragment pliku),
/// - rozne istniejace sciezki/przelotki: odcinek, przesuniecie, usuniecie.
/// Ta sama czesc albo ten sam element drugi raz zaczyna nowa grupe (druga zmiana ma widziec wynik pierwszej).
/// Nowe elementy i reszta ida pojedynczo.
fn niezalezne(zmiany: &[Zmiana]) -> usize {
    fn klucz(z: &Zmiana) -> Option<(u8, &str)> {
        match z {
            Zmiana::Czesc { oznaczenie, .. } => Some((0, oznaczenie)),
            Zmiana::Odcinek { uuid, .. } | Zmiana::PrzesunPrzelotke { uuid, .. } | Zmiana::Usun { uuid } => Some((1, uuid)),
            _ => None,
        }
    }
    let rodzaj = match zmiany.first().and_then(klucz) { Some(k) => k.0, None => return 1 };
    let mut byly = std::collections::HashSet::new();
    zmiany.iter().take_while(|z| klucz(z).map(|(r, u)| r == rodzaj && byly.insert(u)).unwrap_or(false)).count().max(1)
}

fn latki(t: &str, k: &Wezel, p: &Plytka, z: &Zmiana) -> Result<Vec<(usize, usize, String)>, String> {
    match z {
        Zmiana::Czesc { oznaczenie, x, y, kat, spod } => {
            let c = p.czesc(oznaczenie).ok_or_else(|| format!("nie ma części {oznaczenie}"))?;
            if c.zablokowana { return Err(format!("{oznaczenie} jest zablokowana w KiCadzie (locked) - najpierw odblokuj")); }
            let w = k.dzieci().iter().find(|w| w.zakres() == c.zakres).ok_or("wewnętrzny błąd: brak części w drzewie")?;
            // przeniesienie na druga strone bez podanego kata: jak KiCad (odbicie lewo-prawo, kat -> 180 - kat)
            let odwroc = spod.map(|s| s != c.spod).unwrap_or(false);
            let kat = kat.unwrap_or(if odwroc { kat_norm(180.0 - c.kat) } else { c.kat });
            Ok(przeksztalc_czesc(t, w, x.unwrap_or(c.poz[0]), y.unwrap_or(c.poz[1]), kat, spod.unwrap_or(c.spod), c.kat, c.spod))
        }
        Zmiana::Sciezka { siec, warstwa, szer, punkty } => {
            if punkty.len() < 2 { return Err("ścieżka potrzebuje co najmniej 2 punktów".into()); }
            // (#47, 2026-12-14, przeglad kodu) szerokosc <= 0 dawala plik, ktorego KiCad nie narysuje
            if !(*szer > 0.0 && szer.is_finite()) { return Err("szerokość musi być dodatnia".into()); }
            if !p.miedz.contains(warstwa) { return Err(format!("płytka nie ma warstwy {warstwa} (są: {})", p.miedz.join(", "))); }
            let n = zapis_sieci(p, siec)?;
            let mut s = String::new();
            for w in punkty.windows(2) {
                if w[0] == w[1] { continue; }
                s.push_str(&format!(
                    "\t(segment\n\t\t(start {} {})\n\t\t(end {} {})\n\t\t(width {})\n\t\t(layer {})\n\t\t{}\n\t\t(uuid {})\n\t)\n",
                    liczba(w[0][0]), liczba(w[0][1]), liczba(w[1][0]), liczba(w[1][1]), liczba(*szer), cytuj(warstwa), n, cytuj(&nowy_uuid())
                ));
            }
            let i = miejsce_wstawienia(t, k);
            Ok(vec![(i, i, s)])
        }
        Zmiana::Odcinek { uuid, a, b, szer } => {
            let s = p.sciezki.iter().find(|s| &s.uuid == uuid).ok_or_else(|| format!("nie ma ścieżki o uuid {uuid}"))?;
            if s.srodek.is_some() && (a.is_some() || b.is_some()) { return Err("końców łuku nie przesuwam".into()); }
            // (#47) odcinek dlugosci 0 nie powstaje: planisci (sciezki.rs) w takim razie zlecaja Usun; tu ostatnia zapora
            if (a.is_some() || b.is_some()) && crate::geometria::odl(a.unwrap_or(s.a), b.unwrap_or(s.b)) < 1e-6 { return Err("odcinek miałby długość 0".into()); }
            let w = k.dzieci().iter().find(|w| w.zakres() == s.zakres).ok_or("wewnętrzny błąd: brak ścieżki w drzewie")?;
            let mut o = vec![];
            for (nazwa, q) in [("start", a), ("end", b)] {
                if let (Some(q), Some(n)) = (q, w.dziecko(nazwa)) {
                    let (x, y) = n.zakres();
                    o.push((x, y, format!("({nazwa} {} {})", liczba(q[0]), liczba(q[1]))));
                }
            }
            if let (Some(sz), Some(n)) = (szer, w.dziecko("width")) {
                if *sz <= 0.0 { return Err("szerokość musi być dodatnia".into()); }
                let (x, y) = n.zakres();
                o.push((x, y, format!("(width {})", liczba(*sz))));
            }
            Ok(o)
        }
        Zmiana::PrzesunPrzelotke { uuid, poz } => {
            let v = p.przelotki.iter().find(|v| &v.uuid == uuid).ok_or_else(|| format!("nie ma przelotki o uuid {uuid}"))?;
            let w = k.dzieci().iter().find(|w| w.zakres() == v.zakres).ok_or("wewnętrzny błąd: brak przelotki w drzewie")?;
            let n = w.dziecko("at").ok_or("przelotka bez (at)")?;
            let (x, y) = n.zakres();
            Ok(vec![(x, y, format!("(at {} {})", liczba(poz[0]), liczba(poz[1])))])
        }
        Zmiana::Luk { siec, warstwa, szer, a, srodek, b } => {
            if !(*szer > 0.0 && szer.is_finite()) { return Err("szerokość musi być dodatnia".into()); }
            if !p.miedz.contains(warstwa) { return Err(format!("płytka nie ma warstwy {warstwa}")); }
            let n = zapis_sieci(p, siec)?;
            let s = format!(
                "\t(arc\n\t\t(start {} {})\n\t\t(mid {} {})\n\t\t(end {} {})\n\t\t(width {})\n\t\t(layer {})\n\t\t{}\n\t\t(uuid {})\n\t)\n",
                liczba(a[0]), liczba(a[1]), liczba(srodek[0]), liczba(srodek[1]), liczba(b[0]), liczba(b[1]), liczba(*szer), cytuj(warstwa), n, cytuj(&nowy_uuid())
            );
            let i = miejsce_wstawienia(t, k);
            Ok(vec![(i, i, s)])
        }
        Zmiana::Przelotka { siec, poz, srednica, otwor } => {
            // (#47) otwor wiekszy od przelotki (albo zerowy) to plik niewykonalny w produkcji
            if !(*srednica > 0.0 && *otwor > 0.0 && *otwor < *srednica && srednica.is_finite()) { return Err("przelotka: średnica i otwór muszą być dodatnie, otwór mniejszy od średnicy".into()); }
            let n = zapis_sieci(p, siec)?;
            let (f, b) = (p.miedz.first().cloned().unwrap_or("F.Cu".into()), p.miedz.last().cloned().unwrap_or("B.Cu".into()));
            let s = format!(
                "\t(via\n\t\t(at {} {})\n\t\t(size {})\n\t\t(drill {})\n\t\t(layers {} {})\n\t\t{}\n\t\t(uuid {})\n\t)\n",
                liczba(poz[0]), liczba(poz[1]), liczba(*srednica), liczba(*otwor), cytuj(&f), cytuj(&b), n, cytuj(&nowy_uuid())
            );
            let i = miejsce_wstawienia(t, k);
            Ok(vec![(i, i, s)])
        }
        Zmiana::Usun { uuid } => {
            let w = k.dzieci().iter().find(|w| w.wartosc("uuid") == Some(uuid.as_str()) || w.wartosc("tstamp") == Some(uuid.as_str()))
                .ok_or_else(|| format!("nie ma elementu o uuid {uuid}"))?;
            if w.nazwa() == "footprint" { return Err("części nie usuwam (to robi się w schemacie KiCada)".into()); }
            Ok(vec![usun_wezel(t, w)])
        }
        Zmiana::Obrys { wierz, r } => {
            if wierz.len() != r.len() { return Err("obrys: liczba promieni inna niż narożników".into()); }
            let (_, zakresy, szer) = crate::obrys::odczytaj(p)?;
            let el = crate::obrys::elementy(&crate::obrys::Obrys { wierz: wierz.clone(), r: r.clone() })?;
            let mut nowy = String::new();
            let st = |sz: f64| format!("\t\t(stroke\n\t\t\t(width {})\n\t\t\t(type default)\n\t\t)\n\t\t(layer \"Edge.Cuts\")\n\t\t(uuid {})\n\t)\n", liczba(sz), cytuj(&nowy_uuid()));
            for e in &el {
                match e {
                    crate::obrys::El::Odcinek(a, b) => nowy.push_str(&format!("\t(gr_line\n\t\t(start {} {})\n\t\t(end {} {})\n{}", liczba(a[0]), liczba(a[1]), liczba(b[0]), liczba(b[1]), st(szer))),
                    crate::obrys::El::Luk(a, m, b) => nowy.push_str(&format!("\t(gr_arc\n\t\t(start {} {})\n\t\t(mid {} {})\n\t\t(end {} {})\n{}", liczba(a[0]), liczba(a[1]), liczba(m[0]), liczba(m[1]), liczba(b[0]), liczba(b[1]), st(szer))),
                }
            }
            // stare elementy obrysu znikaja, nowe wchodza w miejsce pierwszego z nich
            let mut o: Vec<(usize, usize, String)> = zakresy.iter().map(|z| usun_zakres(t, *z)).collect();
            o.sort_by_key(|x| x.0);
            o[0].2 = nowy;
            Ok(o)
        }
        Zmiana::Wypelnienia { strefy } => {
            let mut o: Vec<(usize, usize, String)> = vec![];
            for (uuid, nowe) in strefy {
                let z = k.wszystkie("zone").find(|z| z.wartosc("uuid").or_else(|| z.wartosc("tstamp")) == Some(uuid.as_str()))
                    .ok_or_else(|| format!("nie ma strefy o uuid {uuid}"))?;
                let stare: Vec<&Wezel> = z.wszystkie("filled_polygon").collect();
                let teksty: Vec<&str> = stare.iter().map(|f| { let (a, b) = f.zakres(); &t[a..b] }).collect();
                if teksty.len() == nowe.len() && teksty.iter().zip(nowe).all(|(a, b)| *a == b.as_str()) { continue; }
                let wstaw: String = nowe.iter().map(|b| format!("\n\t\t{b}")).collect();
                // wciecie przed blokiem idzie razem z blokiem, zeby nie zostawalo puste miejsce
                let przed = |i: usize| t[..i].trim_end_matches([' ', '\t', '\n', '\r']).len();
                if stare.is_empty() {
                    if !nowe.is_empty() { let i = przed(z.zakres().1 - 1); o.push((i, i, wstaw)); }
                } else {
                    for (n, f) in stare.iter().enumerate() {
                        let (a, b) = f.zakres();
                        o.push((przed(a), b, if n == 0 { wstaw.clone() } else { String::new() }));
                    }
                }
                // strefa dotad niewypelniona ma `(fill ...)` bez `yes` - KiCad po wypelnieniu pisze `(fill yes`
                if !nowe.is_empty() {
                    if let Some(f) = z.dziecko("fill") {
                        if f.atom(1) != Some("yes") { let (a, b) = f.dzieci()[0].zakres(); o.push((a, b, "fill yes".into())); }
                    }
                }
            }
            Ok(o)
        }
        Zmiana::UsunSiec { siec } => {
            let mut o = vec![];
            for s in &p.sciezki { if &s.siec == siec && !s.zablokowana { o.push(usun_zakres(t, s.zakres)); } }
            for v in &p.przelotki { if &v.siec == siec { o.push(usun_zakres(t, v.zakres)); } }
            if o.is_empty() { return Err(format!("sieć {siec} nie ma ścieżek do usunięcia")); }
            Ok(o)
        }
    }
}

/// Konce sciezek (odcinkow) lezace na padach przesunietej albo obroconej czesci przesuwa razem z padem:
/// nowy koniec = nowe polozenie padu + to samo przesuniecie wzgledem padu, obrocone o zmiane kata czesci.
/// Drugi koniec odcinka zostaje, wiec odcinek moze przestac byc pod katem 45 stopni - jak "przeciaganie" w KiCadzie
/// bez zachowania katow (#10, 2026-12-14). Luki (`arc`) zostaja bez zmian, bo przesuniecie jednego konca psuje luk.
/// (#45, 2026-12-16) `oznaczenia`: wszystkie czesci przesuniete w jednej grupie. Koniec sciezki idzie za jedna czescia -
/// ta, na ktorej padzie lezal PRZED zmiana. Pojedynczo, po kolei, koniec przeniesiony na dawne miejsce padu sasiada
/// szedl potem drugi raz, za sasiadem (rzad czesci przesuniety o swoj rozstaw).
fn ciagnij_sciezki(przed: &Plytka, po: &Plytka, k: &Wezel, t: &str, oznaczenia: &[&str]) -> Result<Option<String>, String> {
    let pary: Vec<(&crate::plytka::Czesc, &crate::plytka::Czesc)> = oznaczenia.iter()
        .filter_map(|o| Some((przed.czesc(o)?, po.czesc(o)?)))
        .filter(|(c0, c1)| c0.poz != c1.poz || c0.kat != c1.kat).collect();
    if pary.is_empty() { return Ok(None); }
    // #19 (2026-12-14): koniec "na padzie" = sciezka dotyka padu (srodek konca w padzie poszerzonym o pol szerokosci).
    // generator plytki konczyl sciezki XTAL 0,075 mm przed padem (styk brzegiem) - takie tez maja isc za czescia.
    let nowy = |e: [f64; 2], warstwa: &str, szer: f64| -> Option<[f64; 2]> {
        pary.iter().find_map(|(c0, c1)| {
            let i = c0.pady.iter().position(|pd| pd.warstwy.iter().any(|w| w == warstwa) && crate::polaczenia::w_padzie(e, pd, szer / 2.0 + 1e-4))?;
            let (a, b) = (c0.pady[i].poz, c1.pady.get(i)?.poz);
            let o = crate::geometria::obroc([e[0] - a[0], e[1] - a[1]], c1.kat - c0.kat);
            Some([((b[0] + o[0]) * 1e6).round() / 1e6, ((b[1] + o[1]) * 1e6).round() / 1e6])
        })
    };
    let mut o = vec![];
    // #19: zablokowane tez - generator plytki zablokowal wszystkie sciezki i przez to nie szly za czescia
    for s in po.sciezki.iter().filter(|s| s.srodek.is_none()) {
        let w = match k.dzieci().iter().find(|w| w.zakres() == s.zakres) { Some(w) => w, None => continue };
        for (nazwa, e) in [("start", s.a), ("end", s.b)] {
            if let (Some(q), Some(n)) = (nowy(e, &s.warstwa, s.szer), w.dziecko(nazwa)) {
                let (a, b) = n.zakres();
                o.push((a, b, format!("({nazwa} {} {})", liczba(q[0]), liczba(q[1]))));
            }
        }
    }
    if o.is_empty() { return Ok(None); }
    podmien(t, o).map(Some)
}

fn zapis_sieci(p: &Plytka, siec: &str) -> Result<String, String> {
    if siec.is_empty() { return Ok("(net \"\")".into()); }
    if !p.sieci().iter().any(|s| s == siec) { return Err(format!("nie ma sieci {siec}")); }
    Ok(match p.sieci_numery.get(siec) { Some(n) => format!("(net {n})"), None => format!("(net {})", cytuj(siec)) })
}

/// Nowe sciezki i przelotki: za ostatnia istniejaca, inaczej przed pierwsza strefa, inaczej przed koncem pliku.
fn miejsce_wstawienia(t: &str, k: &Wezel) -> usize {
    let d = k.dzieci();
    if let Some(w) = d.iter().rev().find(|w| matches!(w.nazwa(), "segment" | "via" | "arc")) {
        let e = w.zakres().1;
        return t[e..].find('\n').map(|x| e + x + 1).unwrap_or(e);
    }
    if let Some(w) = d.iter().find(|w| matches!(w.nazwa(), "zone" | "group" | "embedded_fonts")) {
        return poczatek_linii(t, w.zakres().0);
    }
    poczatek_linii(t, k.zakres().1 - 1)
}

fn usun_zakres(t: &str, z: (usize, usize)) -> (usize, usize, String) {
    let od = poczatek_linii(t, z.0);
    let do_ = if t[z.1..].starts_with('\n') { z.1 + 1 } else { z.1 };
    (od, do_, String::new())
}
fn usun_wezel(t: &str, w: &Wezel) -> (usize, usize, String) { usun_zakres(t, w.zakres()) }

fn kat_norm(a: f64) -> f64 {
    let mut a = a % 360.0;
    if a <= -180.0 { a += 360.0; }
    if a > 180.0 { a -= 360.0; }
    if (a - a.round()).abs() < 1e-9 { a.round() } else { a }
}

fn kat_360(a: f64) -> f64 { let k = kat_norm(a); if k < 0.0 { k + 360.0 } else { k } }

fn zamien_strone(l: &str) -> String {
    if let Some(r) = l.strip_prefix("F.") { format!("B.{r}") } else if let Some(r) = l.strip_prefix("B.") { format!("F.{r}") } else { l.to_string() }
}

/// Przeksztalcenie czesci. Przeniesienie na druga strone jak w KiCadzie (odbicie wzgledem osi X czesci):
/// kat -> -kat, w ukladzie czesci y -> -y, katy padow i tekstow (w pliku zapisane bezwzglednie) -> -kat, warstwy F <-> B,
/// teksty lustrzane. Potem obrot: katy padow i tekstow rosna o te sama roznice co kat czesci.
pub fn przeksztalc_czesc(t: &str, w: &Wezel, x: f64, y: f64, kat: f64, spod: bool, kat0: f64, spod0: bool) -> Vec<(usize, usize, String)> {
    let odwroc = spod != spod0;
    let po_odbiciu = if odwroc { -kat0 } else { kat0 };
    let d = kat - po_odbiciu;
    let mut o = vec![];
    // wlasne (at) czesci
    if let Some(at) = w.dziecko("at") {
        let (a, b) = at.zakres();
        let k = kat_norm(kat);
        o.push((a, b, if k == 0.0 { format!("(at {} {})", liczba(x), liczba(y)) } else { format!("(at {} {} {})", liczba(x), liczba(y), liczba(k)) }));
    }
    if !odwroc && d.abs() < 1e-12 { return o; }
    let wlasne_at = w.dziecko("at").map(|a| a.zakres());
    let mut zbierz = |n: &Wezel, rodzic: Option<&Wezel>| {
        let r = rodzic.map(|r| r.nazwa()).unwrap_or("");
        match n.nazwa() {
            "at" if Some(n.zakres()) != wlasne_at && n.liczba(1).is_some() => {
                let (px, mut py) = (n.liczba(1).unwrap_or(0.0), n.liczba(2).unwrap_or(0.0));
                let ma_kat = n.liczba(3).is_some();
                let mut k = n.liczba(3).unwrap_or(0.0);
                if odwroc { py = -py; k = -k; }
                let katowy = matches!(r, "pad" | "property" | "fp_text");
                if katowy { k += d; }
                // KiCad zapisuje katy padow i tekstow w zakresie 0..360 (czesci: -180..180)
                let mut k = kat_360(k);
                // po przeniesieniu na druga strone KiCad stawia teksty "prosto" (porownanie z pcbnew 2026-12-13)
                if odwroc && matches!(r, "property" | "fp_text") && k > 90.0 && k <= 270.0 { k -= 180.0; }
                // ten sam kat co w pliku (np. 270 zamiast -90) - zostaw zapis KiCada
                let kt = match n.atom(3) { Some(a) if kat_360(n.liczba(3).unwrap_or(0.0)) == k => a.to_string(), _ => liczba(k) };
                // KiCad: pad pod katem 0 bez trzeciej liczby, teksty zawsze z katem
                let z_katem = if r == "pad" { k != 0.0 } else { ma_kat || k != 0.0 };
                let s = if z_katem { format!("(at {} {} {})", liczba(px), liczba(py), kt) } else { format!("(at {} {})", liczba(px), liczba(py)) };
                // zachowaj ewentualne dalsze atomy (np. "unlocked")
                let reszta: Vec<&str> = n.dzieci().iter().skip(4).filter_map(|x| x.tekst()).collect();
                let s = if reszta.is_empty() { s } else { format!("{} {})", &s[..s.len() - 1], reszta.join(" ")) };
                let (a, b) = n.zakres();
                o.push((a, b, s));
            }
            "start" | "end" | "mid" | "center" | "xy" if odwroc && n.liczba(2).is_some() && r != "model" => {
                let (a, b) = n.zakres();
                o.push((a, b, format!("({} {} {})", n.nazwa(), liczba(n.liczba(1).unwrap()), liczba(-n.liczba(2).unwrap()))));
            }
            "layer" | "layers" if odwroc => {
                for at in n.dzieci().iter().skip(1) {
                    if let Wezel::Atom { od, do_, tekst, cytat } = at {
                        let z = zamien_strone(tekst);
                        if &z != tekst { o.push((*od, *do_, if *cytat { cytuj(&z) } else { z })); }
                    }
                }
            }
            "effects" if odwroc && matches!(r, "property" | "fp_text") => {
                match n.dziecko("justify") {
                    Some(j) => {
                        let lustro = j.ma_atom("mirror");
                        let atomy: Vec<&str> = j.dzieci().iter().skip(1).filter_map(|x| x.tekst()).filter(|t| *t != "mirror").collect();
                        let mut nowe = atomy.clone();
                        if !lustro { nowe.push("mirror"); }
                        let (a, b) = j.zakres();
                        if nowe.is_empty() {
                            // usun caly wezel razem ze spacja albo wcieciem przed nim
                            let od = if t[..a].ends_with(' ') { a - 1 } else { { let p = poczatek_linii(t, a); if p != a && p > 0 { p - 1 } else { a } } };
                            o.push((od, b, String::new()));
                        } else {
                            o.push((a, b, format!("(justify {})", nowe.join(" "))));
                        }
                    }
                    None => {
                        // jak KiCad: osobna linia przed nawiasem zamykajacym "effects"
                        let (a, b) = n.zakres();
                        let wc = crate::sexpr::wciecie(t, a);
                        let zamk = poczatek_linii(t, b - 1);
                        if zamk != b - 1 { o.push((zamk, zamk, format!("{wc}\t(justify mirror)\n"))); } else { o.push((b - 1, b - 1, " (justify mirror)".into())); }
                    }
                }
            }
            _ => {}
        }
    };
    w.odwiedz(&mut zbierz);
    o.sort_by_key(|x| x.0);
    o.dedup_by_key(|x| x.0);
    o
}

/// UUID v4 z /dev/urandom (bez dodatkowych bibliotek).
pub fn nowy_uuid() -> String {
    let mut b = [0u8; 16];
    let ok = std::fs::File::open("/dev/urandom").and_then(|mut f| { use std::io::Read; f.read_exact(&mut b) }).is_ok();
    if !ok {
        // (#73) Windows nie ma /dev/urandom, a sam zegar dawal powtorki przy kilku sciezkach naraz.
        // RandomState ma losowe klucze od systemu i za kazdym razem inne.
        use std::hash::{BuildHasher, Hasher};
        for k in b.chunks_mut(8) { k.copy_from_slice(&std::collections::hash_map::RandomState::new().build_hasher().finish().to_le_bytes()); }
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

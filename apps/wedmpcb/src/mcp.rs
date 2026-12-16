//! Serwer MCP (stdio, JSON-RPC) dla agenta: te same zmiany co w oknie (praca::pliki::zmien), opis plytki tekstem,
//! obraz z ukrytego okna, DRC KiCada, notatki uzytkownika. Plik zmienia sie tylko na poprawny, poprzednia wersja do historii.
use crate::{mcp_trasa, opis};
use kicad::{Plytka, Zmiana};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

// #58/#59 (2026-12-14): narzedzia rozstaw i edytuj_sciezke w osobnym pliku (prostsze scalanie z innymi galeziami)
#[path = "mcp_edycja.rs"]
mod edycja_mcp;

fn tekst(t: impl Into<String>) -> Value { json!({"content": [{"type": "text", "text": t.into()}]}) }
fn blad(t: impl Into<String>) -> Value { json!({"content": [{"type": "text", "text": t.into()}], "isError": true}) }

pub fn narzedzia() -> Value {
    let pusty = json!({"type": "object", "properties": {}});
    let mut lista = json!([
        {"name": "otworz", "description": "Otwiera plik płytki KiCad (.kicad_pcb) i pokazuje go w oknie WEDMPCB. Zwraca opis płytki.",
         "inputSchema": {"type": "object", "properties": {"plik": {"type": "string", "description": "ścieżka do .kicad_pcb"}}, "required": ["plik"]}},
        {"name": "stan", "description": "Opis płytki: wymiar, warstwy, liczby części/ścieżek, brakujące połączenia wg sieci, klasy sieci (szerokości), notatki, ostatni DRC.", "inputSchema": pusty},
        {"name": "czesci", "description": "Lista części: oznaczenie, wartość, obudowa, x, y (mm, y w dół jak w KiCadzie), kąt, strona F/B, wymiar korpusu. szczegoly=true dodaje pady z sieciami i położeniem. filtr = fragment oznaczenia, wartości albo obudowy.",
         "inputSchema": {"type": "object", "properties": {"filtr": {"type": "string"}, "szczegoly": {"type": "boolean"}}}},
        {"name": "siec", "description": "Jedna sieć: pady, ścieżki (z uuid), przelotki, wylewki, klasa (szerokość ścieżki) i brakujące połączenia tej sieci.",
         "inputSchema": {"type": "object", "properties": {"nazwa": {"type": "string"}}, "required": ["nazwa"]}},
        {"name": "polaczenia", "description": "Brakujące połączenia (linie powietrzne): sieć, skąd dokąd (pad, położenie, warstwy), długość. Bez siec - cała płytka.",
         "inputSchema": {"type": "object", "properties": {"siec": {"type": "string"}}}},
        {"name": "przesun", "description": "Rozmieszczenie części: kilka naraz. Każda zmiana: oznaczenie + dowolne z: x, y (bezwzględnie, mm), dx, dy (przesunięcie), kat (bezwzględny, stopnie, dodatni = w lewo), obrot (o ile stopni), strona (F = góra, B = spód; przeniesienie odbija część jak w KiCadzie). Końce odcinków ścieżek dotykające padów przesuwanej części idą za nią (także zablokowane); drugi koniec zostaje, więc sprawdź potem kolizje (drc). Przy przeniesieniu na drugą stronę ścieżki zostają.",
         "inputSchema": {"type": "object", "properties": {"zmiany": {"type": "array", "items": {"type": "object", "properties": {
            "oznaczenie": {"type": "string"}, "x": {"type": "number"}, "y": {"type": "number"}, "dx": {"type": "number"}, "dy": {"type": "number"},
            "kat": {"type": "number"}, "obrot": {"type": "number"}, "strona": {"type": "string", "enum": ["F", "B"]}}, "required": ["oznaczenie"]}}}, "required": ["zmiany"]}},
        {"name": "prowadz", "description": "Nowe ścieżki i przelotki. Ścieżka: siec, warstwa (F.Cu, B.Cu, In1.Cu...), punkty [[x,y],...] łamanej (zaczynaj i kończ w środku padu; najlepiej kąty 45/90 stopni), szerokosc (domyślnie z klasy sieci). Przelotka: siec, x, y, srednica i otwor (domyślnie z klasy). Zmiana warstwy = przelotka w punkcie styku.",
         "inputSchema": {"type": "object", "properties": {
            "sciezki": {"type": "array", "items": {"type": "object", "properties": {"siec": {"type": "string"}, "warstwa": {"type": "string"}, "punkty": {"type": "array", "items": {"type": "array", "items": {"type": "number"}}}, "szerokosc": {"type": "number"}}, "required": ["siec", "warstwa", "punkty"]}},
            "przelotki": {"type": "array", "items": {"type": "object", "properties": {"siec": {"type": "string"}, "x": {"type": "number"}, "y": {"type": "number"}, "srednica": {"type": "number"}, "otwor": {"type": "number"}}, "required": ["siec", "x", "y"]}}}}},
        {"name": "usun", "description": "Usuwa ścieżki/przelotki po uuid (lista) albo wszystkie niezablokowane ścieżki i przelotki jednej sieci (siec).",
         "inputSchema": {"type": "object", "properties": {"uuid": {"type": "array", "items": {"type": "string"}}, "siec": {"type": "string"}}}},
        {"name": "widok", "description": "Obraz PNG płytki w 3D z oknem jak u użytkownika. kierunek: izo (domyślnie), gora, dol, przod, tyl, lewy, prawy; albo notatka=NR - tak, jak patrzył użytkownik; zaznacz=oznaczenie części do podświetlenia.",
         "inputSchema": {"type": "object", "properties": {"kierunek": {"type": "string"}, "notatka": {"type": "integer"}, "zaznacz": {"type": "string"}}}},
        {"name": "drc", "description": "Sprawdzenie reguł KiCada (DRC, kicad-cli): naruszenia z opisem i położeniem. wypelnij_strefy=true przelicza najpierw wylewki (w pliku tymczasowym zostają stare).",
         "inputSchema": {"type": "object", "properties": {"wypelnij_strefy": {"type": "boolean"}}}},
        {"name": "notatki", "description": "Notatki użytkownika z okna: wskazany element (część, pad, ścieżka, przelotka, połączenie, miejsce) i opis poprawki. wszystkie=true pokazuje też zamknięte.",
         "inputSchema": {"type": "object", "properties": {"wszystkie": {"type": "boolean"}}}},
        {"name": "notatka", "description": "Zamyka notatkę: stan=zrobione + jedno zdanie, co zmieniono; albo stan=pytanie + krótkie pytanie. Odpowiedź widać w oknie.",
         "inputSchema": {"type": "object", "properties": {"nr": {"type": "integer"}, "stan": {"type": "string", "enum": ["zrobione", "pytanie", "w_toku"]}, "odpowiedz": {"type": "string"}}, "required": ["nr", "stan"]}},
        {"name": "pokaz", "description": "Widok w oknie użytkownika (plik KiCada bez zmian): ukryj / pokaz = listy oznaczeń części; wszystkie=true pokazuje wszystkie części.",
         "inputSchema": {"type": "object", "properties": {"ukryj": {"type": "array", "items": {"type": "string"}}, "pokaz": {"type": "array", "items": {"type": "string"}}, "wszystkie": {"type": "boolean"}}}},
        {"name": "cofnij", "description": "Przywraca poprzednią wersję pliku płytki (jeden krok wstecz).", "inputSchema": pusty},
        {"name": "ponow", "description": "Przywraca zmianę wycofaną przez cofnij (jeden krok do przodu). Nowa zmiana po cofnięciu kasuje możliwość ponowienia.", "inputSchema": pusty}
    ]);
    // #4, #52: wylewki i freerouting - osobny plik mcp_trasa.rs
    if let Some(w) = lista.as_array_mut() { w.extend(mcp_trasa::narzedzia()); }
    lista
}

pub struct Serwer { pub plik: Option<PathBuf> }

fn program() -> PathBuf { praca::agent::program() }

impl Serwer {
    fn plik(&self) -> Result<PathBuf, String> { self.plik.clone().ok_or_else(|| "najpierw otworz(plik)".into()) }
    fn plytka(&self) -> Result<(PathBuf, Plytka), String> {
        let s = self.plik()?;
        let t = std::fs::read_to_string(&s).map_err(|e| format!("{}: {e}", s.display()))?;
        Ok((s, Plytka::z_tekstu(&t)?))
    }

    fn pokaz_okno(&self, p: &Path) {
        if praca::pliki::okno_otwarte(p) { return; }
        #[cfg(windows)]
        let mut c = praca::system::polecenie(program());
        #[cfg(not(windows))]
        let mut c = { let mut c = std::process::Command::new("setsid"); c.arg(program()); c };
        let _ = c.arg("okno").arg(p).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }

    /// Zmiana + krotki raport (ile brakujacych polaczen przed i po).
    fn zmien(&self, z: Vec<Zmiana>, opis_zmiany: String) -> Value {
        let (s, p0) = match self.plytka() { Ok(x) => x, Err(e) => return blad(e) };
        let przed = kicad::polaczenia::braki(&p0, None).len();
        if let Err(e) = praca::pliki::zmien(&s, &z) { return blad(e); }
        let p = match self.plytka() { Ok(x) => x.1, Err(e) => return blad(e) };
        let po = kicad::polaczenia::braki(&p, None).len();
        let mut o = format!("{opis_zmiany}Brakujące połączenia: {przed} -> {po}.");
        let k = kicad::kolizje::po_zmianie(&p0, &p, praca::reguly::Reguly::wczytaj(&s).min_przeswit);
        if !k.is_empty() { o.push_str(&format!("\nUWAGA, nowa miedz za blisko innej sieci (możliwe zwarcie, popraw):\n- {}", k.join("\n- "))); }
        if praca::pliki::otwarty_w_kicadzie(&s) { o.push_str(" Plik jest otwarty w KiCadzie - użytkownik musi go tam wczytać ponownie."); }
        tekst(o)
    }

    fn przesun(&self, a: &Value) -> Value {
        let (_, p) = match self.plytka() { Ok(x) => x, Err(e) => return blad(e) };
        let mut z = vec![];
        let mut opis = String::new();
        for m in a["zmiany"].as_array().cloned().unwrap_or_default() {
            let oz = m["oznaczenie"].as_str().unwrap_or("").to_string();
            let c = match p.czesc(&oz) { Some(c) => c, None => return blad(format!("nie ma części {oz}")) };
            let x = m["x"].as_f64().or(m["dx"].as_f64().map(|d| c.poz[0] + d));
            let y = m["y"].as_f64().or(m["dy"].as_f64().map(|d| c.poz[1] + d));
            let kat = m["kat"].as_f64().or(m["obrot"].as_f64().map(|d| c.kat + d));
            let spod = m["strona"].as_str().map(|s| s.eq_ignore_ascii_case("B"));
            let r = |v: f64| (v * 1e4).round() / 1e4;
            opis.push_str(&format!("{oz}: x={} y={} kąt={} strona={}\n", r(x.unwrap_or(c.poz[0])), r(y.unwrap_or(c.poz[1])), kat.unwrap_or(c.kat), if spod.unwrap_or(c.spod) { "B" } else { "F" }));
            z.push(Zmiana::Czesc { oznaczenie: oz, x: x.map(r), y: y.map(r), kat, spod });
        }
        if z.is_empty() { return blad("podaj zmiany"); }
        self.zmien(z, opis)
    }

    fn prowadz(&self, a: &Value) -> Value {
        let s = match self.plik() { Ok(s) => s, Err(e) => return blad(e) };
        let reg = praca::reguly::Reguly::wczytaj(&s);
        let mut z = vec![];
        let mut n = (0, 0);
        for t in a["sciezki"].as_array().cloned().unwrap_or_default() {
            let siec = t["siec"].as_str().unwrap_or("").to_string();
            let punkty: Vec<[f64; 2]> = t["punkty"].as_array().map(|v| v.iter().filter_map(|q| Some([q[0].as_f64()?, q[1].as_f64()?])).collect()).unwrap_or_default();
            let szer = t["szerokosc"].as_f64().unwrap_or(reg.klasa(&siec).szerokosc);
            n.0 += punkty.len().saturating_sub(1);
            z.push(Zmiana::Sciezka { siec, warstwa: t["warstwa"].as_str().unwrap_or("F.Cu").to_string(), szer, punkty });
        }
        for v in a["przelotki"].as_array().cloned().unwrap_or_default() {
            let siec = v["siec"].as_str().unwrap_or("").to_string();
            let k = reg.klasa(&siec).clone();
            n.1 += 1;
            z.push(Zmiana::Przelotka { poz: [v["x"].as_f64().unwrap_or(0.0), v["y"].as_f64().unwrap_or(0.0)], srednica: v["srednica"].as_f64().unwrap_or(k.przelotka), otwor: v["otwor"].as_f64().unwrap_or(k.otwor), siec });
        }
        if z.is_empty() { return blad("podaj sciezki albo przelotki"); }
        self.zmien(z, format!("Dodano odcinków: {}, przelotek: {}. ", n.0, n.1))
    }

    fn usun(&self, a: &Value) -> Value {
        let mut z: Vec<Zmiana> = a["uuid"].as_array().map(|v| v.iter().filter_map(|u| u.as_str()).map(|u| Zmiana::Usun { uuid: u.to_string() }).collect()).unwrap_or_default();
        if let Some(s) = a["siec"].as_str() { z.push(Zmiana::UsunSiec { siec: s.to_string() }); }
        if z.is_empty() { return blad("podaj uuid albo siec"); }
        let n = z.len();
        self.zmien(z, format!("Usunięto ({n} poleceń). "))
    }

    pub fn widok_png(&self, p: &Path, kier: Option<&str>, notatka: Option<u64>, zaznacz: Option<&str>) -> Result<Vec<u8>, String> {
        let png = praca::pliki::folder(p).join(format!("widok_{}.png", std::process::id()));
        let _ = std::fs::remove_file(&png);
        let mut c = praca::system::polecenie(program());
        c.arg("okno").arg(p).arg("--zrzut").arg(&png).arg("--ukryte");
        if let Some(k) = kier { c.args(["--widok", k]); }
        if let Some(n) = notatka { c.args(["--notatka", &n.to_string()]); }
        if let Some(z) = zaznacz { c.args(["--zaznacz", z]); }
        let o = c.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
        let b = std::fs::read(&png).map_err(|_| format!("obraz nie powstał: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("")))?;
        let _ = std::fs::remove_file(&png);
        Ok(b)
    }

    fn widok(&self, a: &Value) -> Value {
        let s = match self.plik() { Ok(s) => s, Err(e) => return blad(e) };
        match self.widok_png(&s, a["kierunek"].as_str(), a["notatka"].as_u64(), a["zaznacz"].as_str()) {
            Ok(b) => json!({"content": [{"type": "image", "data": base64(&b), "mimeType": "image/png"}]}),
            Err(e) => blad(e),
        }
    }

    fn drc(&self, a: &Value) -> Value {
        let s = match self.plik() { Ok(s) => s, Err(e) => return blad(e) };
        let d = match praca::kicad_cli::drc(&s, a["wypelnij_strefy"].as_bool().unwrap_or(false)) { Ok(d) => d, Err(e) => return blad(e) };
        let mut o = format!("DRC: {} naruszeń, {} niepołączonych elementów.\n", d.naruszenia.len(), d.niepolaczone);
        let mut typy: std::collections::BTreeMap<&str, usize> = Default::default();
        for n in &d.naruszenia { *typy.entry(n.typ.as_str()).or_default() += 1; }
        o.push_str(&format!("Rodzaje: {}\n", typy.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")));
        for n in d.naruszenia.iter().take(60) {
            let el: Vec<String> = n.elementy.iter().map(|e| format!("{} @({:.3},{:.3})", e.opis, e.x, e.y)).collect();
            o.push_str(&format!("- [{}] {}: {}\n", n.waga, n.opis, el.join(" | ")));
        }
        if d.naruszenia.len() > 60 { o.push_str(&format!("... i {} więcej\n", d.naruszenia.len() - 60)); }
        tekst(o)
    }

    fn notatka(&self, a: &Value) -> Value {
        let s = match self.plik() { Ok(s) => s, Err(e) => return blad(e) };
        let mut n = praca::notatki::Notatki::wczytaj(&s);
        let nr = a["nr"].as_u64().unwrap_or(0) as u32;
        let x = match n.notatki.iter_mut().find(|x| x.nr == nr) { Some(x) => x, None => return blad(format!("nie ma notatki {nr}")) };
        x.stan = a["stan"].as_str().unwrap_or("zrobione").to_string();
        x.odpowiedz = a["odpowiedz"].as_str().unwrap_or("").to_string();
        match n.zapisz(&s) { Ok(()) => tekst(format!("Notatka {nr}: {}", x_stan(a))), Err(e) => blad(e) }
    }

    fn pokaz(&self, a: &Value) -> Value {
        let s = match self.plik() { Ok(s) => s, Err(e) => return blad(e) };
        let mut w = praca::widok::Widok::wczytaj(&s);
        if a["wszystkie"].as_bool().unwrap_or(false) { w.ukryte.clear(); }
        for u in a["ukryj"].as_array().cloned().unwrap_or_default() { if let Some(u) = u.as_str() { if w.widoczna(u) { w.ukryte.push(u.into()); } } }
        for u in a["pokaz"].as_array().cloned().unwrap_or_default() { if let Some(u) = u.as_str() { w.ukryte.retain(|x| x != u); } }
        w.zapisz(&s);
        tekst(format!("Ukryte części: {}", if w.ukryte.is_empty() { "brak".into() } else { w.ukryte.join(", ") }))
    }

    pub fn wywolaj(&mut self, nazwa: &str, a: &Value) -> Value {
        if let Some(w) = mcp_trasa::wywolaj(nazwa, self.plik().map(|p| p.clone()).as_deref().map_err(|e| e.clone()), a) { return w; }
        if let Some(w) = self.wywolaj_edycji(nazwa, a) { return w; }
        match nazwa {
            "otworz" => {
                let p = PathBuf::from(a["plik"].as_str().unwrap_or(""));
                let p = praca::system::pelna(&p);
                if !p.exists() { return blad(format!("nie ma pliku {}", p.display())); }
                self.plik = Some(p.clone());
                praca::pliki::zapamietaj(&p);
                self.pokaz_okno(&p);
                match self.plytka() { Ok((s, pl)) => tekst(opis::stan(&s, &pl)), Err(e) => blad(e) }
            }
            "stan" => match self.plytka() { Ok((s, p)) => tekst(opis::stan(&s, &p)), Err(e) => blad(e) },
            "czesci" => match self.plytka() {
                Ok((s, p)) => tekst(opis::czesci(&p, a["filtr"].as_str().unwrap_or(""), a["szczegoly"].as_bool().unwrap_or(false), &praca::widok::Widok::wczytaj(&s).ukryte)),
                Err(e) => blad(e),
            },
            "siec" => match self.plytka() { Ok((s, p)) => tekst(opis::siec(&p, a["nazwa"].as_str().unwrap_or(""), &s)), Err(e) => blad(e) },
            "polaczenia" => match self.plytka() { Ok((_, p)) => tekst(opis::polaczenia(&p, a["siec"].as_str())), Err(e) => blad(e) },
            "przesun" => self.przesun(a),
            "prowadz" => self.prowadz(a),
            "usun" => self.usun(a),
            "widok" => self.widok(a),
            "drc" => self.drc(a),
            "notatki" => match self.plik() { Ok(s) => tekst(opis::notatki(&s, a["wszystkie"].as_bool().unwrap_or(false))), Err(e) => blad(e) },
            "notatka" => self.notatka(a),
            "pokaz" => self.pokaz(a),
            "cofnij" => match self.plik().and_then(|s| praca::pliki::cofnij(&s)) { Ok(n) => tekst(format!("Cofnięto. Zostało wersji w historii: {n}")), Err(e) => blad(e) },
            "ponow" => match self.plik().and_then(|s| praca::pliki::ponow(&s)) { Ok(n) => tekst(format!("Ponowiono. Zostało ponowień: {n}")), Err(e) => blad(e) },
            x => blad(format!("nieznane narzędzie {x}")),
        }
    }
}

fn x_stan(a: &Value) -> String { a["stan"].as_str().unwrap_or("").to_string() }

pub fn base64(b: &[u8]) -> String {
    const Z: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        o.push(Z[(n >> 18) as usize & 63] as char);
        o.push(Z[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { Z[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if c.len() > 2 { Z[n as usize & 63] as char } else { '=' });
    }
    o
}

/// Petla serwera: JSON-RPC po linii na stdin/stdout.
pub fn uruchom(plik: Option<PathBuf>) {
    let mut s = Serwer { plik: plik.map(|p| praca::system::pelna(&p)).or_else(|| praca::pliki::ostatnie().into_iter().next()) };
    let wej = std::io::stdin();
    let mut wyj = std::io::stdout();
    for linia in wej.lock().lines().map_while(Result::ok) {
        let msg: Value = match serde_json::from_str(&linia) { Ok(v) => v, Err(_) => continue };
        let id = msg.get("id").cloned();
        let wynik: Result<Value, String> = match msg["method"].as_str().unwrap_or("") {
            "initialize" => Ok(json!({"protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2024-11-05"), "capabilities": {"tools": {}},
                "serverInfo": {"name": "wedmpcb", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "WEDMPCB - rozmieszczanie części i ścieżek na płytce PCB w pliku KiCad (.kicad_pcb), widok 3D u użytkownika. Zacznij od otworz albo stan. Zmiany: przesun (części), rozstaw (wyrównanie, rząd, siatka), prowadz (ścieżki, przelotki), edytuj_sciezke (przesunięcie wierzchołka, zaokrąglenie, szerokość), usun. Sprawdzaj: polaczenia, widok, drc. Notatki użytkownika z okna: notatki, zamykaj narzędziem notatka. Układ jak w KiCadzie: mm, y w dół."})),
            "tools/list" => Ok(json!({"tools": edycja_mcp::dopisz(narzedzia())})),
            "tools/call" => {
                let n = msg["params"]["name"].as_str().unwrap_or("").to_string();
                Ok(s.wywolaj(&n, &msg["params"]["arguments"]))
            }
            "ping" => Ok(json!({})),
            m if m.starts_with("notifications/") => continue,
            m => Err(format!("nieznana metoda {m}")),
        };
        let odp = match (id, wynik) {
            (Some(id), Ok(r)) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            (Some(id), Err(e)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": e}}),
            (None, _) => continue,
        };
        let _ = writeln!(wyj, "{odp}");
        let _ = wyj.flush();
    }
}

#[cfg(test)]
mod testy {
    #[test]
    fn base64_jak_wzor() {
        assert_eq!(super::base64(b"Man"), "TWFu");
        assert_eq!(super::base64(b"Ma"), "TWE=");
        assert_eq!(super::base64(b"M"), "TQ==");
    }
}

//! Narzedzia MCP: "rozstaw" (#58) i "edytuj_sciezke" (#59, 2026-12-14). Osobny plik, zeby dopisywanie narzedzi w mcp.rs
//! przez inne galezie nie robilo konfliktow; cala logika jest w crates/kicad (rozstaw.rs, edytuj.rs) z testami,
//! tu tylko JSON -> wywolanie -> `Serwer::zmien` (ta sama droga co okno: praca::pliki::zmien).
use super::Serwer;
use kicad::edytuj::{self, Cel};
use kicad::rozstaw::{self, Os, Wyrownanie};
use serde_json::{json, Value};

fn tekst_bledu(t: impl Into<String>) -> Value { json!({"content": [{"type": "text", "text": t.into()}], "isError": true}) }

pub fn narzedzia() -> Vec<Value> {
    let punkt = json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2});
    vec![
        json!({"name": "rozstaw", "description": "Rozmieszczenie kilku części naraz (jak Align/Distribute w KiCadzie), po obwiedni padów. jak=wyrownaj: strona = lewo|prawo|gora|dol (wspólna krawędź skrajnej części) albo srodek_x (wspólny x środków) | srodek_y (wspólny y środków). jak=rozstaw: os = poziomo|pionowo, skrajne części stoją, reszta ma równe szpary między obwiedniami (po_srodkach=true: równe odstępy środków); min. 3 części. jak=siatka: kolumny, odstep_x, odstep_y (mm, wolne miejsce między obwiedniami; kolumny = liczba części daje rząd); części w kolejności listy, pierwsza zostaje, jej lewy górny róg obwiedni to początek. jak=do_siatki: siatka (mm) - przyciąga punkt wstawienia każdej części. Ścieżki na padach idą za częściami. Zablokowana część = błąd.",
         "inputSchema": {"type": "object", "properties": {
            "jak": {"type": "string", "enum": ["wyrownaj", "rozstaw", "siatka", "do_siatki"]},
            "czesci": {"type": "array", "items": {"type": "string"}, "description": "oznaczenia, w tej kolejności"},
            "strona": {"type": "string", "enum": ["lewo", "prawo", "gora", "dol", "srodek_x", "srodek_y"]},
            "os": {"type": "string", "enum": ["poziomo", "pionowo"]}, "po_srodkach": {"type": "boolean"},
            "kolumny": {"type": "integer"}, "odstep_x": {"type": "number"}, "odstep_y": {"type": "number"}, "siatka": {"type": "number"}},
          "required": ["jak", "czesci"]}}),
        json!({"name": "edytuj_sciezke", "description": "Zmiana istniejącej ścieżki albo przelotki (te same funkcje co edycja w oknie). Element wskazujesz uuid (z narzędzia siec) albo punktem: punkt=[x,y] (+ warstwa), tolerancja 0,3 mm od osi. akcja: przesun_wierzcholek (wierzcholek=[x,y] - koniec odcinka przy tym punkcie, dokad=[x,y]; wszystkie końce w tym wierzchołku jadą razem), przesun_odcinek (przesuniecie=[dx,dy]; sąsiedzi się rozciągają, koniec na padzie zostaje i dochodzi krótki odcinek), zaokraglij (promien mm; naroznik=[x,y] albo bez - wszystkie narożniki całej ścieżki), fazuj (faza mm, jak zaokraglij), szerokosc (szerokosc mm dla CAŁEJ ścieżki z odgałęzieniami), uprosc (usuwa wierzchołki leżące w linii), przesun_przelotke (uuid albo punkt przelotki, dokad=[x,y]; końce ścieżek na niej jadą razem). Po zmianie sprawdź drc.",
         "inputSchema": {"type": "object", "properties": {
            "akcja": {"type": "string", "enum": ["przesun_wierzcholek", "przesun_odcinek", "zaokraglij", "fazuj", "szerokosc", "uprosc", "przesun_przelotke"]},
            "uuid": {"type": "string"}, "punkt": punkt.clone(), "warstwa": {"type": "string"},
            "wierzcholek": punkt.clone(), "dokad": punkt.clone(), "przesuniecie": punkt.clone(), "naroznik": punkt,
            "promien": {"type": "number"}, "faza": {"type": "number"}, "szerokosc": {"type": "number"}},
          "required": ["akcja"]}}),
    ]
}

/// Lista narzedzi z mcp.rs + nasze.
pub fn dopisz(mut lista: Value) -> Value {
    if let Some(l) = lista.as_array_mut() { l.extend(narzedzia()); }
    lista
}

fn punkt(v: &Value) -> Option<[f64; 2]> { Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]) }

fn cel(a: &Value) -> Result<Cel, String> {
    if let Some(u) = a["uuid"].as_str() { return Ok(Cel::Uuid(u.to_string())); }
    match punkt(&a["punkt"]) {
        Some(poz) => Ok(Cel::Punkt { poz, warstwa: a["warstwa"].as_str().map(|s| s.to_string()) }),
        None => Err("wskaż element: uuid albo punkt=[x,y] (+ warstwa)".into()),
    }
}

impl Serwer {
    /// Wywolywane na poczatku `wywolaj`: None = to nie nasze narzedzie.
    pub(super) fn wywolaj_edycji(&self, nazwa: &str, a: &Value) -> Option<Value> {
        match nazwa {
            "rozstaw" => Some(self.rozstaw(a)),
            "edytuj_sciezke" => Some(self.edytuj_sciezke(a)),
            _ => None,
        }
    }

    fn rozstaw(&self, a: &Value) -> Value {
        let (_, p) = match self.plytka() { Ok(x) => x, Err(e) => return tekst_bledu(e) };
        let oz: Vec<String> = a["czesci"].as_array().map(|v| v.iter().filter_map(|x| x.as_str()).map(String::from).collect()).unwrap_or_default();
        let liczba = |k: &str, domyslnie: f64| a[k].as_f64().unwrap_or(domyslnie);
        let wynik = match a["jak"].as_str().unwrap_or("") {
            "wyrownaj" => match Wyrownanie::z_nazwy(a["strona"].as_str().unwrap_or("")) {
                Some(w) => rozstaw::wyrownaj(&p, &oz, w),
                None => Err("podaj strona: lewo, prawo, gora, dol, srodek_x albo srodek_y".into()),
            },
            "rozstaw" => match Os::z_nazwy(a["os"].as_str().unwrap_or("")) {
                Some(o) => rozstaw::rozstaw_rowno(&p, &oz, o, a["po_srodkach"].as_bool().unwrap_or(false)),
                None => Err("podaj os: poziomo albo pionowo".into()),
            },
            "siatka" => rozstaw::uloz_siatka(&p, &oz, a["kolumny"].as_u64().unwrap_or(0) as usize, liczba("odstep_x", 1.0), liczba("odstep_y", 1.0)),
            "do_siatki" => rozstaw::do_siatki(&p, &oz, liczba("siatka", 0.0)),
            x => Err(format!("nieznane jak={x}: wyrownaj, rozstaw, siatka, do_siatki")),
        };
        match wynik {
            Ok(z) if z.is_empty() => json!({"content": [{"type": "text", "text": "Części już stoją tak, jak trzeba - nic nie zmieniono."}]}),
            Ok(z) => {
                let opis: String = z.iter().filter_map(|m| match m {
                    kicad::Zmiana::Czesc { oznaczenie, x: Some(x), y: Some(y), .. } => Some(format!("{oznaczenie}: x={x} y={y}\n")),
                    _ => None,
                }).collect();
                self.zmien(z, opis)
            }
            Err(e) => tekst_bledu(e),
        }
    }

    fn edytuj_sciezke(&self, a: &Value) -> Value {
        let (_, p) = match self.plytka() { Ok(x) => x, Err(e) => return tekst_bledu(e) };
        let c = match cel(a) { Ok(c) => c, Err(e) => return tekst_bledu(e) };
        let wym = |k: &str| punkt(&a[k]).ok_or_else(|| format!("podaj {k}=[x,y]"));
        let liczba = |k: &str| a[k].as_f64().ok_or_else(|| format!("podaj {k} (mm)"));
        let w = match a["akcja"].as_str().unwrap_or("") {
            "przesun_wierzcholek" => wym("dokad").and_then(|d| edytuj::przesun_wierzcholek(&p, &c, punkt(&a["wierzcholek"]), d)),
            "przesun_odcinek" => wym("przesuniecie").and_then(|d| edytuj::przesun_odcinek(&p, &c, d)),
            "zaokraglij" => liczba("promien").and_then(|r| edytuj::naroznik(&p, &c, punkt(&a["naroznik"]), r, false)),
            "fazuj" => liczba("faza").and_then(|r| edytuj::naroznik(&p, &c, punkt(&a["naroznik"]), r, true)),
            "szerokosc" => liczba("szerokosc").and_then(|s| edytuj::szerokosc(&p, &c, s)),
            "uprosc" => edytuj::uprosc(&p, &c),
            "przesun_przelotke" => wym("dokad").and_then(|d| edytuj::przesun_przelotke(&p, &c, d)),
            x => Err(format!("nieznana akcja {x}")),
        };
        match w { Ok(w) => self.zmien(w.zmiany, w.opis), Err(e) => tekst_bledu(e) }
    }
}

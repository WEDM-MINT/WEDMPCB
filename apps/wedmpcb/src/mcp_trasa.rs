//! Narzedzia MCP "wylewki" (#52) i "freerouting" (#4) - osobny plik, zeby nie mieszac z reszta narzedzi (2026-12-14).
//! Obie operacje trwaja (wylewki ok. 2 s, Freerouting do limitu) i zmieniaja plytke przez `praca::pliki::zmien`
//! (historia, `cofnij` cofa jednym krokiem).
use serde_json::{json, Value};
use std::path::Path;

pub fn narzedzia() -> Vec<Value> {
    vec![
        json!({"name": "wylewki", "description": "Przelicza wylewki (wypełnienia stref) KiCada po zmianach części i ścieżek, żeby nie było widać starych. Zmienia tylko bloki wypełnień w pliku (reszta bez zmian), da się cofnąć narzędziem cofnij. Trwa kilka sekund.",
         "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "freerouting", "description": "Automatyczne prowadzenie WYBRANYCH sieci autorouterem Freerouting (lokalnie). Dodaje tylko nowe ścieżki i przelotki tych sieci, istniejące zostają; inne sieci są dla routera przeszkodami. Domyślnie tylko warstwy zewnętrzne (F.Cu i B.Cu) - warstwy wewnętrzne dopiero na wyraźne życzenie (ciągła masa pod RF). Limit czasu domyślnie 120 s (po nim nic nie jest zmieniane). Po wszystkim sprawdź polaczenia i drc. Cofnięcie jednym krokiem: cofnij.",
         "inputSchema": {"type": "object", "properties": {
            "sieci": {"type": "array", "items": {"type": "string"}, "description": "nazwy sieci do poprowadzenia"},
            "warstwy": {"type": "array", "items": {"type": "string"}, "description": "dozwolone warstwy miedzi, domyślnie F.Cu i B.Cu"},
            "limit_s": {"type": "integer", "description": "twardy limit czasu w sekundach (domyślnie 120)"},
            "optymalizacja": {"type": "boolean", "description": "etap optymalizacji Freeroutingu (domyślnie tak; potrafi trwać dłużej niż samo trasowanie - przy limicie wyłącz)"}}, "required": ["sieci"]}}),
    ]
}

/// None = to nie moje narzedzie.
pub fn wywolaj(nazwa: &str, plik: Result<&Path, String>, a: &Value) -> Option<Value> {
    let tekst = |t: String| json!({"content": [{"type": "text", "text": t}]});
    let blad = |t: String| json!({"content": [{"type": "text", "text": t}], "isError": true});
    match nazwa {
        "wylewki" => Some(match plik.and_then(praca::kicad_cli::wypelnij_wylewki) {
            Ok(r) => tekst(format!("Wylewki przeliczone: stref z wypełnieniem {}, zmienionych {}, {:.1} s.", r.strefy, r.zmienione, r.czas_s)),
            Err(e) => blad(e),
        }),
        "freerouting" => {
            let p = match plik { Ok(p) => p, Err(e) => return Some(blad(e)) };
            let lista = |k: &str| -> Vec<String> { a[k].as_array().map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
            let (sieci, warstwy) = (lista("sieci"), lista("warstwy"));
            let limit = a["limit_s"].as_u64().unwrap_or(120);
            Some(match praca::freerouting::prowadz_z(p, &sieci, &warstwy, limit, a["optymalizacja"].as_bool().unwrap_or(true), &|_| {}) {
                Ok(r) => tekst(r.tekst()),
                Err(e) => blad(e),
            })
        }
        _ => None,
    }
}

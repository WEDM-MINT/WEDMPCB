//! WEDMPCB - rozmieszczanie czesci i sciezek na plytce PCB w pliku KiCad, widok 3D, praca z agentem AI.
//! Polecenia: `wedmpcb [plik]` (okno), `wedmpcb okno plik [--zrzut P --ukryte --widok K --zaznacz REF --notatka N --bez-modeli]`,
//! `wedmpcb mcp [plik]` (serwer dla agenta), `wedmpcb zadanie plik` (pakiet startowy agenta z okna), `wedmpcb stan plik`.
// (#73) Windows: program okienkowy, bez czarnego okna konsoli obok
#![cfg_attr(windows, windows_subsystem = "windows")]
mod mcp;
mod mcp_trasa;
mod opis;

use std::path::PathBuf;

fn opcja(a: &[String], n: &str) -> Option<String> { a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned() }

/// Pakiet startowy dla agenta uruchamianego z okna: opis plytki, brakujace polaczenia, notatki i ich obrazy (JSON na stdout).
fn zadanie(a: &[String]) {
    let p = match a.iter().find(|x| x.ends_with(".kicad_pcb")) { Some(p) => PathBuf::from(p), None => { eprintln!("podaj plik"); std::process::exit(2) } };
    let t = std::fs::read_to_string(&p).unwrap_or_default();
    let pl = match kicad::Plytka::z_tekstu(&t) { Ok(x) => x, Err(e) => { eprintln!("{e}"); std::process::exit(1) } };
    let mut bloki = vec![];
    let mut tx = opis::stan(&p, &pl);
    tx.push('\n');
    tx.push_str(&opis::notatki(&p, false));
    bloki.push(serde_json::json!({"type": "text", "text": tx}));
    let s = mcp::Serwer { plik: Some(p.clone()) };
    for n in praca::notatki::Notatki::wczytaj(&p).do_zrobienia().take(4) {
        if let Ok(b) = s.widok_png(&p, None, Some(n.nr as u64), None) {
            bloki.push(serde_json::json!({"type": "text", "text": format!("Obraz notatki {} (tak patrzył użytkownik):", n.nr)}));
            bloki.push(serde_json::json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": mcp::base64(&b)}}));
        }
    }
    println!("{}", serde_json::Value::Array(bloki));
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(|s| s.as_str()) {
        Some("mcp") => mcp::uruchom(a.get(1).map(PathBuf::from)),
        Some("zadanie") => zadanie(&a[1..]),
        Some("stan") => {
            praca::system::podlacz_konsole();
            let p = PathBuf::from(a.get(1).cloned().unwrap_or_default());
            match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| kicad::Plytka::z_tekstu(&t)) {
                Ok(pl) => { print!("{}", opis::stan(&p, &pl)); print!("{}", opis::polaczenia(&pl, a.get(2).map(|s| s.as_str()))); }
                Err(e) => { eprintln!("{e}"); std::process::exit(1) }
            }
        }
        Some("okno") | Some(_) | None => {
            let reszta: &[String] = if a.first().map(|s| s == "okno").unwrap_or(false) { &a[1..] } else { &a[..] };
            let plik = reszta.iter().find(|x| x.ends_with(".kicad_pcb")).map(PathBuf::from).or_else(|| if reszta.is_empty() { praca::pliki::ostatnie().into_iter().next() } else { None });
            let opcje = okno::Opcje {
                zrzut: opcja(reszta, "--zrzut").map(PathBuf::from),
                ukryte: reszta.iter().any(|x| x == "--ukryte"),
                panele: reszta.iter().any(|x| x == "--panele"),
                widok: opcja(reszta, "--widok"),
                zaznacz: opcja(reszta, "--zaznacz"),
                notatka: opcja(reszta, "--notatka").and_then(|s| s.parse().ok()),
                bez_modeli: reszta.iter().any(|x| x == "--bez-modeli"),
            };
            let ukryte = opcje.ukryte;
            if let Err(e) = okno::uruchom(plik, opcje) {
                if ukryte { eprintln!("{e}") } else { praca::system::pokaz_blad(&e) }
                std::process::exit(1);
            }
        }
    }
}

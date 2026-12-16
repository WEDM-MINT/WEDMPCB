//! Agenci przez ACP (Agent Client Protocol, https://agentclientprotocol.com): jeden sposob rozmowy z dowolnym agentem
//! AI, nie tylko z Claude Code (#74, przeniesione z WEDMCAD 2026-12-16, prosba: "aby kazdy uzytkownik mogl dodac ten model, na ktory ma
//! wykupiony dostep"). Program agenta dziala jako podproces, JSON-RPC po jednej wiadomosci w wierszu. Logowanie robi
//! uzytkownik w programie agenta - WEDMPCB nie widzi hasel ani kluczy.
use crate::agent::{opis_narzedzia, Przebieg, Wspolny};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Start agenta, lista modeli, wznowienie rozmowy. Samo zadanie jest bez limitu (trwa, ile trzeba; okno pokazuje cisze).
const LIMIT_STARTU: Duration = Duration::from_secs(60);
/// Kod bledu ACP "wymagane logowanie".
const WYMAGANE_LOGOWANIE: i64 = -32000;

/// Zmienne srodowiska odcinajace agentowi wszystko poza narzedziami WEDMPCB.
/// OpenCode domyslnie wykonuje polecenia systemowe bez pytania (#74, sprawdzone modelem, ktory probowal `touch`),
/// wiec zakaz musi isc razem z uruchomieniem; pliku konfiguracji uzytkownika nie zmieniamy.
pub fn srodowisko(program: &str) -> Vec<(&'static str, String)> {
    match program {
        "opencode" => vec![("OPENCODE_CONFIG_CONTENT", json!({"permissions": [
            {"action": "*", "resource": "*", "effect": "deny"},
            {"action": "wedmpcb_*", "resource": "*", "effect": "allow"},
        ]}).to_string())],
        _ => vec![],
    }
}

pub struct Klient {
    dz: Child,
    we: Option<ChildStdin>,
    rx: Receiver<Value>,
    bledy: Option<std::thread::JoinHandle<String>>,
    nr: u64,
    /// odpowiedz na `initialize` (mozliwosci agenta)
    pub mozliwosci: Value,
}

impl Klient {
    pub fn start(mut c: Command) -> Result<Klient, String> {
        let nazwa = c.get_program().to_string_lossy().to_string();
        let mut dz = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
            .map_err(|e| format!("nie można uruchomić agenta {nazwa}: {e}"))?;
        let wy = dz.stdout.take().ok_or("brak wyjścia agenta")?;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(wy).lines().map_while(Result::ok) {
                // wiersze, ktore nie sa JSON (np. komunikat startowy), pomijamy
                if let Ok(v) = serde_json::from_str::<Value>(&l) { if tx.send(v).is_err() { break; } }
            }
        });
        // bledy czytane rownolegle, zeby pelny bufor stderr nie zatrzymal agenta
        let bledy = dz.stderr.take().map(|mut e| std::thread::spawn(move || { let mut t = vec![]; let _ = e.read_to_end(&mut t); String::from_utf8_lossy(&t).to_string() }));
        let mut k = Klient { we: dz.stdin.take(), dz, rx, bledy, nr: 0, mozliwosci: Value::Null };
        let m = k.zapytaj("initialize", json!({"protocolVersion": 1, "clientCapabilities": {}, "clientInfo": {"name": "wedmpcb", "title": "WEDMPCB", "version": env!("CARGO_PKG_VERSION")}}), Some(LIMIT_STARTU), |_| {})?;
        if m["protocolVersion"].as_u64() != Some(1) { return Err(format!("agent używa innej wersji ACP ({})", m["protocolVersion"])); }
        k.mozliwosci = m["agentCapabilities"].clone();
        Ok(k)
    }

    fn wyslij(&mut self, v: &Value) -> Result<(), String> {
        let we = self.we.as_mut().ok_or("rozmowa z agentem zamknięta")?;
        writeln!(we, "{v}").and_then(|_| we.flush()).map_err(|e| format!("agent przestał odbierać wiadomości: {e}"))
    }

    /// Pytanie i czekanie na odpowiedz; powiadomienia agenta po drodze ida do `slucha`.
    pub fn zapytaj(&mut self, metoda: &str, params: Value, limit: Option<Duration>, mut slucha: impl FnMut(&Value)) -> Result<Value, String> {
        self.nr += 1;
        let nr = self.nr;
        let koniec = limit.map(|l| Instant::now() + l);
        self.wyslij(&json!({"jsonrpc": "2.0", "id": nr, "method": metoda, "params": params}))?;
        loop {
            let v = match self.rx.recv_timeout(Duration::from_millis(500)) {
                Ok(v) => v,
                Err(RecvTimeoutError::Timeout) => {
                    if koniec.is_some_and(|k| Instant::now() > k) { return Err(format!("agent nie odpowiada ({metoda})")); }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return Err(self.opis_konca()),
            };
            match (v["method"].as_str(), v.get("id")) {
                (Some(m), Some(id)) => { let o = odpowiedz_agentowi(m, id, &v["params"]); self.wyslij(&o)?; }
                (Some(_), None) => slucha(&v),
                (None, Some(id)) if id.as_u64() == Some(nr) => {
                    if let Some(e) = v.get("error").filter(|e| !e.is_null()) { return Err(opis_bledu(e)); }
                    return Ok(v["result"].clone());
                }
                _ => {}
            }
        }
    }

    fn opis_konca(&mut self) -> String {
        let _ = self.dz.kill();
        let _ = self.dz.wait();
        let t = self.bledy.take().and_then(|w| w.join().ok()).unwrap_or_default();
        format!("agent przerwany. {}", t.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(""))
    }
}

impl Drop for Klient {
    fn drop(&mut self) {
        // zamkniecie wejscia = koniec rozmowy; chwila na zapis sesji, potem zamykamy sami
        self.we = None;
        if czekaj(&mut self.dz, Duration::from_secs(3)).is_err() { let _ = self.dz.wait(); }
    }
}

/// Czeka na podproces najwyzej `limit`; po nim zabija go i zwraca blad.
fn czekaj(dz: &mut Child, limit: Duration) -> Result<(), String> {
    let koniec = Instant::now() + limit;
    loop {
        match dz.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) => {}
            Err(e) => return Err(e.to_string()),
        }
        if Instant::now() >= koniec { let _ = dz.kill(); let _ = dz.wait(); return Err("przekroczony limit czasu".into()); }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn opis_bledu(e: &Value) -> String {
    let t = e["message"].as_str().unwrap_or("nieznany błąd").trim_start_matches("Internal error: ");
    if e["code"].as_i64() == Some(WYMAGANE_LOGOWANIE) { return format!("Agent wymaga zalogowania: kliknij nazwę agenta nad polem wiadomości i wybierz Dodaj konto. ({t})"); }
    format!("Agent zgłosił błąd: {t}")
}

/// Prosby agenta do programu. Zgode dostaja tylko narzedzia WEDMPCB; reszta (polecenia systemowe, pliki, siec)
/// jest odrzucana - tak jak przy Claude Code (`--disallowedTools`).
fn odpowiedz_agentowi(metoda: &str, id: &Value, p: &Value) -> Value {
    if metoda != "session/request_permission" {
        return json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "WEDMPCB: brak takiej funkcji"}});
    }
    // Nazwa narzedzia MUSI zaczynac sie od naszej: samo "wedmpcb" gdziekolwiek w tytule ma tez np. polecenie `rm wedmpcb.txt`.
    let t = &p["toolCall"];
    let nasze = t["name"].as_str().or(t["title"].as_str()).is_some_and(|n| ["wedmpcb_", "mcp__wedmpcb__"].iter().any(|p| n.starts_with(p)) && !n.contains(char::is_whitespace))
        && !matches!(t["kind"].as_str(), Some("execute" | "edit" | "delete" | "move" | "fetch"));
    let rodzaje: &[&str] = if nasze { &["allow_once", "allow_always"] } else { &["reject_once", "reject_always"] };
    let opcja = rodzaje.iter().find_map(|r| p["options"].as_array()?.iter().find(|o| o["kind"] == **r)?["optionId"].as_str());
    let wynik = match opcja { Some(o) => json!({"outcome": "selected", "optionId": o}), None => json!({"outcome": "cancelled"}) };
    json!({"jsonrpc": "2.0", "id": id, "result": {"outcome": wynik}})
}

/// Modele z ustawien sesji: (wartosc, nazwa) oraz biezacy. Lista bywa plaska albo w grupach.
pub fn modele_z(sesja: &Value) -> (Vec<(String, String)>, String) {
    let Some(m) = sesja["configOptions"].as_array().and_then(|o| o.iter().find(|x| x["category"] == "model" || x["id"] == "model")) else { return Default::default() };
    let mut v = vec![];
    fn zbierz(o: &Value, v: &mut Vec<(String, String)>) {
        for x in o.as_array().into_iter().flatten() {
            match x["value"].as_str() {
                Some(w) => v.push((w.to_string(), x["name"].as_str().unwrap_or(w).to_string())),
                None => zbierz(&x["options"], v),
            }
        }
    }
    zbierz(&m["options"], &mut v);
    (v, m["currentValue"].as_str().unwrap_or("").to_string())
}

/// Lista modeli dostepnych na koncie uzytkownika (do listy w oknie).
pub fn modele(c: Command, katalog: &Path) -> Result<Vec<(String, String)>, String> {
    let mut k = Klient::start(c)?;
    let s = k.zapytaj("session/new", json!({"cwd": katalog, "mcpServers": []}), Some(LIMIT_STARTU), |_| {})?;
    // pusta rozmowa nie ma zostawac w historii agenta
    if !k.mozliwosci["sessionCapabilities"]["delete"].is_null() {
        let _ = k.zapytaj("session/delete", json!({"sessionId": s["sessionId"]}), Some(Duration::from_secs(10)), |_| {});
    }
    Ok(modele_z(&s).0)
}

/// Bloki wiadomosci z postaci Claude na ACP. Agent bez obslugi obrazow dostaje zamiast nich zdanie wyjasnienia.
pub fn bloki(tresc: &[Value], obrazy: bool) -> Vec<Value> {
    tresc.iter().map(|b| match b["type"].as_str() {
        Some("image") if obrazy => json!({"type": "image", "mimeType": b["source"]["media_type"], "data": b["source"]["data"]}),
        Some("image") => json!({"type": "text", "text": "(tu był obraz, ale nie przyjmujesz obrazów - korzystaj z opisu i współrzędnych)"}),
        _ => b.clone(),
    }).collect()
}

/// Sklada fragmenty odpowiedzi i przepisuje postep agenta do okna.
#[derive(Default)]
pub struct Postep { tekst: String, }

impl Postep {
    pub fn zdarzenie(&mut self, s: &mut Przebieg, u: &Value) {
        s.sygnal = Some(Instant::now());
        let fragment = u["content"]["text"].as_str().unwrap_or("");
        let nazwa = u["name"].as_str().or(u["title"].as_str()).unwrap_or("");
        match u["sessionUpdate"].as_str() {
            Some("agent_message_chunk") => {
                if self.tekst.is_empty() { s.znaki = 0; }
                self.tekst.push_str(fragment);
                s.czynnosc = "pisze wiadomość".into();
                s.znaki += fragment.chars().count();
            }
            Some("agent_thought_chunk") => {
                if s.czynnosc != "myśli" { s.czynnosc = "myśli".into(); s.znaki = 0; }
                s.znaki += fragment.chars().count();
            }
            Some("tool_call") => {
                self.zamknij(s);
                let o = opis_narzedzia(nazwa).to_string();
                s.dziennik.push(format!("· {o}"));
                s.kroki += 1;
                s.czynnosc = format!("{o} - czeka na wynik");
                s.znaki = 0;
            }
            Some("tool_call_update") if matches!(u["status"].as_str(), Some("completed" | "failed")) => { s.czynnosc = "sprawdza wynik".into(); s.znaki = 0; }
            _ => {}
        }
    }
    /// Koniec wiadomosci: caly tekst jako jeden wpis rozmowy.
    pub fn zamknij(&mut self, s: &mut Przebieg) {
        let t = std::mem::take(&mut self.tekst).replace("**", "").replace("__", "").trim().to_string();
        if !t.is_empty() { s.dziennik.push(t); }
    }
}

/// Start albo wznowienie rozmowy. Wznowienie jest w ACP opcjonalne: `resume` (bez powtarzania historii) albo `load`.
/// None = agent nie umie wrocic do rozmowy, trzeba zaczac nowa z pelnym pakietem.
pub fn wznow(k: &mut Klient, sesja: &str, katalog: &Path, mcp: &Value) -> Option<Value> {
    let metoda = if !k.mozliwosci["sessionCapabilities"]["resume"].is_null() { "session/resume" }
        else if k.mozliwosci["loadSession"] == true { "session/load" } else { return None };
    k.zapytaj(metoda, json!({"sessionId": sesja, "cwd": katalog, "mcpServers": mcp}), Some(LIMIT_STARTU), |_| {}).ok()
}

/// Jedno zadanie: rozmowa (nowa albo wznowiona), model, wiadomosc, postep do okna. `tresc(nowa)` sklada wiadomosc:
/// nowa rozmowa potrzebuje opisu plytki, wznowiona tylko odpowiedzi uzytkownika.
pub fn pracuj(stan: &Wspolny, c: Command, model_ai: &str, sesja: Option<String>, katalog: &Path, program: &Path, plik: &Path,
              tresc: impl Fn(bool) -> Result<Vec<Value>, String>) -> Result<(), String> {
    let blokada = || stan.lock().unwrap_or_else(|e| e.into_inner());
    let mut k = Klient::start(c)?;
    let mcp = json!([{"name": "wedmpcb", "command": program, "args": ["mcp", plik], "env": []}]);
    let wznowiona = sesja.and_then(|s| wznow(&mut k, &s, katalog, &mcp).map(|o| (s, o)));
    let nowa = wznowiona.is_none();
    let (id, ust) = match wznowiona {
        Some(x) => x,
        None => {
            let o = k.zapytaj("session/new", json!({"cwd": katalog, "mcpServers": mcp}), Some(LIMIT_STARTU), |_| {})?;
            (o["sessionId"].as_str().ok_or("agent nie rozpoczął rozmowy")?.to_string(), o)
        }
    };
    blokada().sesja = Some(id.clone());
    if !model_ai.is_empty() && modele_z(&ust).1 != model_ai {
        k.zapytaj("session/set_config_option", json!({"sessionId": id, "configId": id_modelu(&ust), "value": model_ai}), Some(LIMIT_STARTU), |_| {})
            .map_err(|e| format!("nie można ustawić modelu {model_ai} (wybierz inny nad polem wiadomości): {e}"))?;
    }
    let obrazy = k.mozliwosci["promptCapabilities"]["image"] == true;
    let wiadomosc = bloki(&tresc(nowa)?, obrazy);
    let mut postep = Postep::default();
    let wynik = k.zapytaj("session/prompt", json!({"sessionId": id, "prompt": wiadomosc}), None, |v| {
        if v["method"] == "session/update" { postep.zdarzenie(&mut blokada(), &v["params"]["update"]); }
    });
    postep.zamknij(&mut blokada());
    match wynik?["stopReason"].as_str() {
        Some("max_tokens" | "max_turn_requests") => Err("agent przerwał: osiągnął limit długości pracy. Napisz \"dokończ\".".into()),
        Some("refusal") => Err("agent odmówił wykonania zadania".into()),
        _ => Ok(()),
    }
}

fn id_modelu(ust: &Value) -> String {
    ust["configOptions"].as_array().and_then(|o| o.iter().find(|x| x["category"] == "model")).and_then(|x| x["id"].as_str()).unwrap_or("model").to_string()
}

#[cfg(test)]
#[path = "acp_testy.rs"]
mod testy;

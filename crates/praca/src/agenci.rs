//! Agenci AI do rozmowy w oknie (#74, przeniesione z WEDMCAD 2026-12-16): ktore programy agentow znamy, czy sa zainstalowane,
//! ktory z nich i jaki model wybral uzytkownik, instalacja i logowanie. Hasla i klucze widzi tylko program agenta.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Agent i model do rozmowy w oknie.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WyborAgenta {
    /// polecenie z `ZNANI`
    pub program: String,
    /// model wedlug nazw agenta; pusty = domyslny agenta
    pub model: String,
}

impl Default for WyborAgenta {
    fn default() -> Self { WyborAgenta { program: CLAUDE.into(), model: String::new() } }
}

fn plik_wyboru() -> PathBuf { crate::system::ustawienia().join("agent.json") }

impl WyborAgenta {
    /// Zapamietany wybor; brak pliku albo nieczytelny = Claude Code.
    pub fn wczytaj() -> WyborAgenta { std::fs::read_to_string(plik_wyboru()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
    pub fn zapisz(&self) -> Result<(), String> {
        let t = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(crate::system::ustawienia()).and_then(|_| std::fs::write(plik_wyboru(), t)).map_err(|e| format!("nie można zapamiętać wyboru agenta: {e}"))
    }
}

pub struct ZnanyAgent {
    pub nazwa: &'static str,
    /// polecenie w PATH
    pub polecenie: &'static str,
    /// argumenty uruchamiajace rozmowe ACP; None = nie w oknie rozmowy (Claude ma wlasna droge, `agent.rs`)
    pub acp: Option<&'static [&'static str]>,
    /// argumenty logowania w terminalu
    pub logowanie: &'static [&'static str],
    /// modele znane z gory (identyfikator, nazwa); agenci ACP podaja swoje sami
    pub modele: &'static [(&'static str, &'static str)],
}

/// Agent domyslny, obslugiwany bez ACP.
pub const CLAUDE: &str = "claude";

pub const ZNANI: &[ZnanyAgent] = &[
    ZnanyAgent { nazwa: "Claude Code", polecenie: "claude", acp: None, logowanie: &["auth", "login"],
        // skroty Claude Code: zawsze najnowsza wersja, wiec lista sie nie starzeje
        modele: &[("fable", "Fable"), ("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku")] },
    // Gemini CLI celowo tu nie ma: warunki Google zabraniaja uzywania logowania Gemini CLI w obcych programach (grozi blokada konta)
    ZnanyAgent { nazwa: "OpenCode (dowolny model, też lokalny)", polecenie: "opencode", acp: Some(&["acp"]), logowanie: &["auth", "login"], modele: &[] },
];

use crate::system::{dom, polecenie};

/// Pelna sciezka programu agenta (PATH oraz `~/.local/bin`), None = niezainstalowany.
pub fn zainstalowany(a: &ZnanyAgent) -> Option<PathBuf> {
    let mut katalogi: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    katalogi.push(dom().join(".local/bin"));
    if cfg!(windows) { katalogi.push(folder_opencode()); }
    // Windows: instalator daje .exe, npm skrypt .cmd (plik bez rozszerzenia obok niego to skrypt dla Linuksa)
    let nazwy = if cfg!(windows) { vec![format!("{}.exe", a.polecenie), format!("{}.cmd", a.polecenie)] } else { vec![a.polecenie.to_string()] };
    katalogi.into_iter().flat_map(|k| nazwy.iter().map(move |n| k.join(n)).collect::<Vec<_>>()).find(|p| p.is_file())
}

/// Windows: OpenCode nie ma instalatora wiersza polecen, wiec program rozpakowuje go sam. Folder wspolny dla WEDMPCB i WEDMPCB
/// (%LOCALAPPDATA%\WEDM), zeby nie pobierac go dwa razy.
fn folder_opencode() -> PathBuf { crate::system::podreczne().with_file_name("WEDM").join("opencode") }

/// Jakim kontem mozna sie zalogowac (podpowiedz przy agencie, ktorego jeszcze nie ma).
pub fn jakie_konto(a: &ZnanyAgent) -> &'static str {
    match a.polecenie {
        CLAUDE => "konto Claude, także przez Google lub e-mail",
        "opencode" => "ChatGPT, GitHub Copilot, Google AI Ultra, klucze API",
        _ => "",
    }
}

/// Skrypt PowerShell: pobranie agenta od producenta i od razu logowanie (#25, 2026-12-16; uzytkownik: "powinienem moc wskazac
/// llm do ktorego sie loguje"). Bez cudzyslowow podwojnych - caly tekst idzie jako jeden argument polecenia.
#[cfg_attr(not(windows), allow(dead_code))]
fn skrypt_instalacji(a: &ZnanyAgent) -> Option<String> {
    let srodek = match a.polecenie {
        CLAUDE => "irm https://claude.ai/install.ps1 | iex; $p = Join-Path $env:USERPROFILE '.local\\bin\\claude.exe'".to_string(),
        // tar i .NET zamiast Expand-Archive i Get-FileHash: tamte sa skryptami, a Windows domyslnie blokuje skrypty
        // suma kontrolna z GitHuba: uszkodzony albo podmieniony plik nie zostanie uruchomiony
        "opencode" => format!("$k = '{}'; $z = Join-Path $env:TEMP 'opencode-wedmpcb.zip'; \
$w = irm https://api.github.com/repos/anomalyco/opencode/releases/latest; \
$n = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') {{ 'opencode-windows-arm64.zip' }} else {{ 'opencode-windows-x64-baseline.zip' }}; \
$f = $w.assets | Where-Object {{ $_.name -eq $n }}; if (-not $f) {{ throw 'Nie znaleziono pliku OpenCode dla Windowsa' }}; \
iwr $f.browser_download_url -OutFile $z -UseBasicParsing; \
if (('sha256:' + [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($z))).Replace('-', '')) -ne $f.digest) {{ throw 'Pobrany plik jest uszkodzony' }}; \
New-Item -ItemType Directory -Force $k | Out-Null; tar.exe -xf $z -C $k; Remove-Item $z; $p = Join-Path $k 'opencode.exe'", folder_opencode().display().to_string().replace('\'', "''")),
        _ => return None,
    };
    let logowanie = a.logowanie.join(" ");
    Some(format!("$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; \
try {{ Write-Host 'Pobieram {n}, to moze potrwac kilka minut...'; {srodek}; if (-not (Test-Path $p)) {{ throw 'Instalacja sie nie udala' }}; \
Write-Host 'Teraz zaloguj sie na swoje konto.'; & $p {logowanie}; Write-Host 'Mozesz wrocic do WEDMPCB.' }} \
catch {{ Write-Host $_ -ForegroundColor Red }}; Read-Host 'Nacisnij Enter, aby zamknac'", n = a.nazwa.split(" (").next().unwrap_or(a.nazwa)))
}

/// Instaluje agenta i otwiera logowanie w osobnym oknie konsoli. Tylko Windows; na Linuksie instaluje uzytkownik.
#[cfg(windows)]
pub fn zainstaluj_i_zaloguj(a: &ZnanyAgent) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let s = skrypt_instalacji(a).ok_or_else(|| format!("{}: brak instalatora", a.nazwa))?;
    std::process::Command::new("powershell.exe").args(["-NoProfile", "-Command", &s]).creation_flags(0x10).spawn().map(|_| ())
        .map_err(|e| format!("nie można uruchomić instalacji: {e}"))
}
#[cfg(not(windows))]
pub fn zainstaluj_i_zaloguj(a: &ZnanyAgent) -> Result<(), String> { Err(format!("zainstaluj {} według instrukcji na stronie programu", a.nazwa)) }

/// Agenci do wyboru w oknie rozmowy. Tylko tacy, ktorych blokada polecen systemowych jest sprawdzona (#74).
pub fn do_okna() -> impl Iterator<Item = &'static ZnanyAgent> { ZNANI.iter().filter(|a| a.polecenie == CLAUDE || a.acp.is_some()) }

/// Uruchomienie agenta w trybie ACP, z ograniczeniem do narzedzi WEDMPCB.
pub fn polecenie_acp(program: &str) -> Result<std::process::Command, String> {
    let a = ZNANI.iter().find(|a| a.polecenie == program).ok_or_else(|| format!("nieznany agent: {program} (wybierz innego nad polem wiadomości)"))?;
    let arg = a.acp.ok_or_else(|| format!("{} nie działa w oknie rozmowy", a.nazwa))?;
    let exe = zainstalowany(a).ok_or_else(|| format!("{} nie jest zainstalowany", a.nazwa))?;
    let mut c = polecenie(exe);
    c.args(arg).envs(crate::acp::srodowisko(program));
    Ok(c)
}

/// Logowanie w terminalu - hasla i klucze widzi tylko program agenta.
pub fn zaloguj(a: &ZnanyAgent) -> Result<(), String> {
    let exe = zainstalowany(a).ok_or_else(|| format!("{} nie jest zainstalowany", a.nazwa))?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NEW_CONSOLE: logowanie w osobnym oknie konsoli
        return std::process::Command::new(&exe).args(a.logowanie).creation_flags(0x10).spawn().map(|_| ())
            .map_err(|e| format!("nie można otworzyć logowania: {e}; zaloguj się poleceniem: {} {}", a.polecenie, a.logowanie.join(" ")));
    }
    #[cfg(not(windows))]
    for t in ["x-terminal-emulator", "gnome-terminal", "konsole", "xterm"] {
        let mut c = std::process::Command::new(t);
        c.arg(if t == "gnome-terminal" { "--" } else { "-e" });
        // xfce4-terminal (pod x-terminal-emulator na Mint) bierze po -e jedno polecenie, reszta - osobne argumenty; wrapper Debiana przyjmuje osobne
        if c.arg(&exe).args(a.logowanie).stdin(std::process::Stdio::null()).spawn().is_ok() { return Ok(()); }
    }
    #[cfg(not(windows))]
    Err(format!("nie znaleziono terminala; zaloguj się poleceniem: {} {}", a.polecenie, a.logowanie.join(" ")))
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn skrypt_instalacji_dla_agentow_okna() {
        for a in do_okna() {
            let s = skrypt_instalacji(a).expect(a.nazwa);
            assert!(!s.contains('"') && !s.contains('\n'), "{s}");
            assert!(s.contains(&format!("& $p {}", a.logowanie.join(" "))) && !jakie_konto(a).is_empty());
            assert_eq!(s.matches('{').count(), s.matches('}').count());
        }
    }
}

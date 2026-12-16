//! (#73, 2026-12-16) Wszystko, co zalezy od systemu: foldery uzytkownika, gdzie jest KiCad, czy proces dziala,
//! okno wyboru pliku. Reszta programu nie pyta, czy to Linux, czy Windows - jedno miejsce do poprawiania.
use std::path::{Path, PathBuf};
use std::process::Command;

/// Folder domowy uzytkownika. Windows: USERPROFILE (HOME bywa tam ustawione przez Gita na inny folder).
pub fn dom() -> PathBuf {
    let zmienna = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    PathBuf::from(std::env::var_os(zmienna).unwrap_or_default())
}

/// Folder ustawien programu (lista ostatnich plytek).
pub fn ustawienia() -> PathBuf {
    if cfg!(windows) {
        if let Some(a) = std::env::var_os("APPDATA") { return PathBuf::from(a).join("WEDMPCB"); }
    }
    dom().join(".config/wedmpcb")
}

/// Folder plikow podrecznych - mozna go skasowac bez szkody.
pub fn podreczne() -> PathBuf {
    if cfg!(windows) {
        if let Some(a) = std::env::var_os("LOCALAPPDATA") { return PathBuf::from(a).join("WEDMPCB"); }
    }
    dom().join(".cache/wedmpcb")
}

/// Pelna sciezka. Windows dokleja przy tym `\\?\`, a KiCad, cmd i Claude Code takich sciezek nie rozumieja.
pub fn pelna(p: &Path) -> PathBuf {
    match p.canonicalize() { Ok(c) => bez_przedrostka(c), Err(_) => p.to_path_buf() }
}

fn bez_przedrostka(p: PathBuf) -> PathBuf {
    let t = p.to_string_lossy();
    if let Some(r) = t.strip_prefix(r"\\?\UNC\") { return PathBuf::from(format!(r"\\{r}")); }
    match t.strip_prefix(r"\\?\") { Some(r) => PathBuf::from(r), None => p }
}

/// Polecenie w tle. Windows: bez migajacego czarnego okna konsoli.
pub fn polecenie(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

/// Szuka programu w PATH (pierwsza pasujaca nazwa z listy).
pub fn w_path(nazwy: &[&str]) -> Option<PathBuf> {
    let sciezki = std::env::var_os("PATH").unwrap_or_default();
    nazwy.iter().find_map(|n| std::env::split_paths(&sciezki).map(|d| d.join(n)).find(|p| p.is_file()))
}

/// Numer wersji z nazwy folderu KiCada ("10.0" -> [10, 0]); bez tego "9.0" byloby nowsze niz "10.0".
#[cfg_attr(not(windows), allow(dead_code))]
fn wersja(p: &Path) -> Vec<u32> {
    p.file_name().map(|n| n.to_string_lossy().split('.').map(|x| x.parse().unwrap_or(0)).collect()).unwrap_or_default()
}

/// Windows: program z najnowszego zainstalowanego KiCada (instalator nie dopisuje go do PATH).
/// Zmienna WEDMPCB_KICAD = folder `bin` KiCada, gdy stoi gdzie indziej.
#[cfg(windows)]
pub fn z_kicada(nazwa: &str) -> Option<PathBuf> {
    let plik = format!("{nazwa}.exe");
    if let Some(d) = std::env::var_os("WEDMPCB_KICAD") { return Some(PathBuf::from(d).join(&plik)).filter(|p| p.is_file()); }
    let mut f: Vec<PathBuf> = ["ProgramFiles", "LOCALAPPDATA"].iter()
        .filter_map(|z| std::env::var_os(z).map(|v| (z, PathBuf::from(v))))
        .map(|(z, v)| if *z == "LOCALAPPDATA" { v.join("Programs").join("KiCad") } else { v.join("KiCad") })
        .filter_map(|d| std::fs::read_dir(d).ok()).flat_map(|r| r.flatten().map(|e| e.path()))
        .filter(|d| d.join("bin").join(&plik).is_file()).collect();
    f.sort_by_key(|d| wersja(d));
    f.pop().map(|d| d.join("bin").join(&plik))
}

/// Czy proces o tym numerze jeszcze dziala.
#[cfg(not(windows))]
pub fn proces_dziala(pid: u32) -> bool { Path::new(&format!("/proc/{pid}")).exists() }
#[cfg(windows)]
pub fn proces_dziala(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: uchwyt sprawdzony przed uzyciem i zamkniety; kod wyjscia trafia do lokalnej zmiennej
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() { return false; }
        let mut kod = 0u32;
        let ok = GetExitCodeProcess(h, &mut kod) != 0;
        CloseHandle(h);
        ok && kod == STILL_ACTIVE as u32
    }
}

/// Systemowe okno wyboru plytki. None = uzytkownik zrezygnowal.
#[cfg(not(windows))]
pub fn wybierz_plytke() -> Option<PathBuf> {
    let o = Command::new("zenity").args(["--file-selection", "--title=Płytka KiCad", "--file-filter=Płytka KiCad | *.kicad_pcb"]).output().ok()?;
    let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
    (!t.is_empty()).then(|| PathBuf::from(t))
}
#[cfg(windows)]
pub fn wybierz_plytke() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW};
    let filtr = szeroki("Płytka KiCad (*.kicad_pcb)\0*.kicad_pcb\0");
    let tytul = szeroki("Płytka KiCad");
    let mut bufor = vec![0u16; 4096];
    // SAFETY: struktura wyzerowana, wszystkie wskazniki zyja do konca wywolania, dlugosc bufora podana
    let ok = unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow();
        o.lpstrFilter = filtr.as_ptr();
        o.lpstrTitle = tytul.as_ptr();
        o.lpstrFile = bufor.as_mut_ptr();
        o.nMaxFile = bufor.len() as u32;
        o.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
        GetOpenFileNameW(&mut o) != 0
    };
    let n = bufor.iter().position(|c| *c == 0)?;
    (ok && n > 0).then(|| PathBuf::from(std::ffi::OsString::from_wide(&bufor[..n])))
}

#[cfg(windows)]
fn szeroki(t: &str) -> Vec<u16> { t.encode_utf16().chain(std::iter::once(0)).collect() }

/// Blad startu okna. Windows: program okienkowy nie ma konsoli, wiec bez tego zniknalby bez slowa.
pub fn pokaz_blad(t: &str) {
    eprintln!("{t}");
    #[cfg(windows)]
    // SAFETY: oba teksty zakonczone zerem i zyja do konca wywolania
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
        MessageBoxW(std::ptr::null_mut(), szeroki(t).as_ptr(), szeroki("WEDMPCB").as_ptr(), MB_ICONERROR);
    }
}

/// Windows: program okienkowy uruchomiony z cmd pisze do tej konsoli (dla polecenia `stan`). Gdzie indziej nic nie robi.
pub fn podlacz_konsole() {
    #[cfg(windows)]
    // SAFETY: wywolania bez wskaznikow; przy wyjsciu przekierowanym do pliku lub potoku uchwyt jest i nic nie ruszamy
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE};
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() { AttachConsole(ATTACH_PARENT_PROCESS); }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn sciezka_bez_przedrostka_windows() {
        assert_eq!(bez_przedrostka(PathBuf::from(r"\\?\C:\plytki\a.kicad_pcb")), PathBuf::from(r"C:\plytki\a.kicad_pcb"));
        assert_eq!(bez_przedrostka(PathBuf::from(r"\\?\UNC\serwer\p\a.kicad_pcb")), PathBuf::from(r"\\serwer\p\a.kicad_pcb"));
        assert_eq!(bez_przedrostka(PathBuf::from("/a/b")), PathBuf::from("/a/b"));
    }

    #[test]
    fn nowszy_kicad_wygrywa_liczbowo() {
        assert!(wersja(Path::new("KiCad/10.0")) > wersja(Path::new("KiCad/9.0")));
    }

    #[test]
    fn wlasny_proces_dziala() {
        assert!(proces_dziala(std::process::id()));
        assert!(!proces_dziala(u32::MAX - 7));
    }
}

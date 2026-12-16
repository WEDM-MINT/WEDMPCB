//! Manipulator 3D (3Dconnexion SpaceMouse) - czytany wprost z /dev/hidraw*, bez spacenavd.
//! Dostep do urzadzenia daje regula udev `/etc/udev/rules.d/70-3dconnexion-hidraw.rules`.
//! Zamiana wychylen na ruch kamery jest osobno, w `manipulator_ruch.rs`.
pub use crate::manipulator_ruch::{ruch, Ruch};
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
pub struct Stan {
    pub t: [f64; 3],
    pub r: [f64; 3],
    pub podlaczony: bool,
    /// przyciski wcisniete od ostatniego odczytu (numery od 0) - dzialanie wg ustawien
    pub nowe: Vec<usize>,
    /// przyciski trzymane teraz (bit n = przycisk n) - podglad w ustawieniach
    pub wcisniete: u64,
}

pub type Wspolny = Arc<Mutex<Stan>>;

fn jest_manipulatorem(h: &std::path::Path) -> bool {
    let ue = std::fs::read_to_string(h.join("device/uevent")).unwrap_or_default().to_uppercase();
    if !(ue.contains(":0000256F:") || ue.contains(":0000046D:")) {
        return false;
    }
    // kolekcja Generic Desktop / Multi-axis Controller (05 01 09 08)
    let d = std::fs::read(h.join("device/report_descriptor")).unwrap_or_default();
    d.windows(4).any(|w| w == [0x05, 0x01, 0x09, 0x08])
}

fn znajdz() -> Option<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir("/sys/class/hidraw").ok()?.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    v.sort();
    v.into_iter().find(|h| jest_manipulatorem(h)).map(|h| std::path::Path::new("/dev").join(h.file_name().unwrap()))
}

/// Watek czytajacy urzadzenie; po odlaczeniu szuka go ponownie co 2 s.
pub fn uruchom(ctx: eframe::egui::Context) -> Wspolny {
    let stan: Wspolny = Default::default();
    let s = stan.clone();
    std::thread::spawn(move || loop {
        if let Some(p) = znajdz() {
            if let Ok(mut f) = std::fs::File::open(&p) {
                s.lock().unwrap_or_else(|e| e.into_inner()).podlaczony = true;
                let mut buf = [0u8; 64];
                while let Ok(n) = f.read(&mut buf) {
                    if n == 0 { break; }
                    raport(&s, &buf[..n]);
                    ctx.request_repaint();
                }
                let mut st = s.lock().unwrap_or_else(|e| e.into_inner());
                st.podlaczony = false;
                st.t = [0.0; 3];
                st.r = [0.0; 3];
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    });
    stan
}

fn i16le(b: &[u8], i: usize) -> f64 { i16::from_le_bytes([b[i], b[i + 1]]) as f64 }

fn raport(s: &Wspolny, b: &[u8]) {
    let mut st = s.lock().unwrap_or_else(|e| e.into_inner());
    let d = &b[1..];
    match b[0] {
        1 if d.len() >= 12 => { st.t = [i16le(d, 0), i16le(d, 2), i16le(d, 4)]; st.r = [i16le(d, 6), i16le(d, 8), i16le(d, 10)]; }
        1 if d.len() >= 6 => st.t = [i16le(d, 0), i16le(d, 2), i16le(d, 4)],
        2 if d.len() >= 6 => st.r = [i16le(d, 0), i16le(d, 2), i16le(d, 4)],
        3 => {
            let mut m = 0u64;
            for (i, x) in d.iter().take(6).enumerate() { m |= (*x as u64) << (8 * i); }
            let nowe = m & !st.wcisniete;
            for n in 0..48 { if nowe & (1 << n) != 0 { st.nowe.push(n); } }
            st.wcisniete = m;
        }
        _ => {}
    }
}

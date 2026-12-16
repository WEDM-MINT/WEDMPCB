//! Ruch kamery z manipulatora 3D: wychylenia galki -> predkosci przesuwu, przyblizenia i obrotu widoku.
//! Obrot jak na stole obrotowym (os Z zawsze pionowo), wokol srodka modelu, gdy jest na ekranie.
use crate::kamera::Kamera;
use crate::manipulator::Stan;
use crate::wektor::obroc_wokol;
use std::time::{Duration, Instant};

/// Pelne wychylenie osi podawane przez urzadzenie.
const PELNE: f64 = 350.0;
/// Czesc wychylenia bez reakcji (galka nigdy nie stoi idealnie w zerze).
const LUZ: f64 = 0.05;
/// Wykladnik czulosci: male wychylenia ruszaja widokiem wolno, duze szybko.
const CZULOSC: f64 = 1.6;
/// Predkosci przy pelnym wychyleniu: przesuw [wysokosc widoku / s], przyblizenie [podwojenia / s], obrot [stopnie / s].
const PRZESUW: f64 = 0.9;
const PRZYBLIZENIE: f64 = 2.0;
const OBROT: f64 = 150.0;

/// Ruch w toku (od pierwszego wychylenia do puszczenia).
pub struct Ruch { zegar: Instant, srodek: Option<[f64; 3]> }

fn wychylenie(surowe: f64) -> f64 {
    let a = (surowe.abs() / PELNE).min(1.0);
    if a < LUZ { 0.0 } else { ((a - LUZ) / (1.0 - LUZ)).powf(CZULOSC).copysign(surowe) }
}

/// Wychylenia [w prawo, do siebie, w dol, pochylenie, przechyl, skret] po odjeciu luzu; None = galka puszczona.
/// Przechyl nie rusza widokiem (os Z stoi pionowo), wiec sam przechyl tez daje None.
pub fn ruch(st: &Stan) -> Option<[f64; 6]> {
    let w = [st.t[0], st.t[1], st.t[2], st.r[0], 0.0, st.r[2]].map(wychylenie);
    w.iter().any(|x| *x != 0.0).then_some(w)
}

impl Ruch {
    pub fn nowy(k: &Kamera, obw: Option<([f64; 3], [f64; 3])>, aspekt: f64) -> Ruch {
        let srodek = obw.map(|(a, b)| [0, 1, 2].map(|i| 0.5 * (a[i] + b[i])))
            .filter(|s| k.rzutuj(*s, aspekt).is_some_and(|(x, y, _)| x.abs() < 1.0 && y.abs() < 1.0));
        Ruch { zegar: Instant::now() - Duration::from_millis(16), srodek }
    }

    /// Jeden krok: przesuwa kamere o ruch za czas od poprzedniego kroku.
    pub fn krok(&mut self, k: &mut Kamera, w: [f64; 6], wys_widoku: f64) {
        // po przestoju (np. dluga przebudowa) widok nie moze skoczyc
        let dt = self.zegar.elapsed().as_secs_f64().min(0.1);
        self.zegar = Instant::now();
        let [prawo, siebie, dol, pochyl, _, skret] = w.map(|x| x * dt);
        let (os_x, os_y, _) = k.baza();

        // model idzie za galka, czyli kamera w przeciwna strone
        let mm = PRZESUW * wys_widoku;
        for i in 0..3 { k.cel[i] += mm * (dol * os_y[i] - prawo * os_x[i]); }
        k.odl = (k.odl * 2f64.powf(-PRZYBLIZENIE * siebie)).clamp(1e-9, 1e14);

        // bez zatrzymania na biegunie: plytke mozna przewrocic na spod
        let pochylenie = (pochyl * OBROT).to_radians();
        let pi = std::f64::consts::PI;
        k.pitch = (k.pitch + pochylenie + pi).rem_euclid(2.0 * pi) - pi;
        let yaw = (skret * OBROT).to_radians();
        k.yaw += yaw;
        if let Some(s) = self.srodek {
            // srodek modelu zostaje w tym samym miejscu ekranu: cel kamery okraza go razem z nia
            let ramie = [0, 1, 2].map(|i| k.cel[i] - s[i]);
            let ramie = obroc_wokol(obroc_wokol(ramie, os_x, -pochylenie), [0.0, 0.0, 1.0], yaw);
            k.cel = [0, 1, 2].map(|i| s[i] + ramie[i]);
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn luz_i_pelne_wychylenie() {
        assert_eq!(wychylenie(10.0), 0.0);
        assert!((wychylenie(350.0) - 1.0).abs() < 1e-12);
        assert!((wychylenie(-400.0) + 1.0).abs() < 1e-12);
        assert!(wychylenie(175.0) < 0.5);
    }

    #[test]
    fn srodek_modelu_stoi_na_ekranie_przy_obrocie() {
        let mut k = Kamera::nowa();
        k.cel = [10.0, 5.0, 0.0];
        let s = [2.0, 3.0, 4.0];
        let przed = k.rzutuj(s, 1.5).unwrap();
        let mut r = Ruch { zegar: Instant::now() - Duration::from_millis(90), srodek: Some(s) };
        r.krok(&mut k, [0.0, 0.0, 0.0, 0.4, 0.0, 0.6], 100.0);
        let po = k.rzutuj(s, 1.5).unwrap();
        assert!((przed.0 - po.0).abs() < 1e-6 && (przed.1 - po.1).abs() < 1e-6, "{przed:?} {po:?}");
    }

    #[test]
    fn za_biegunem_bez_skoku() {
        let mut k = Kamera::nowa();
        k.pitch = 150f64.to_radians();
        let mut r = Ruch { zegar: Instant::now() - Duration::from_millis(16), srodek: None };
        r.krok(&mut k, [0.0, 0.0, 0.0, 0.1, 0.0, 0.0], 100.0);
        assert!((k.pitch.to_degrees() - 150.0).abs() < 5.0, "{}", k.pitch.to_degrees());
    }
}

//! Testy na plytce przykladowej `przyklady/swiatelko.kicad_pcb` (biegnace swiatelko: 555, 4017, 10 diod).
use kicad::{edycja, kolizje, obrys, polaczenia, roznice, zastosuj, Plytka, Zmiana};

fn tekst() -> String { std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../przyklady/swiatelko.kicad_pcb")).unwrap() }
fn plytka(t: &str) -> Plytka { Plytka::z_tekstu(t).unwrap() }
fn przesun(oz: &str, x: Option<f64>, y: Option<f64>, spod: Option<bool>) -> Zmiana { Zmiana::Czesc { oznaczenie: oz.into(), x, y, kat: None, spod } }

#[test]
fn czyta_plytke() {
    let p = plytka(&tekst());
    assert_eq!(p.miedz, vec!["F.Cu", "B.Cu"]);
    assert_eq!(p.czesci.iter().filter(|c| c.oznaczenie.starts_with('D')).count(), 10);
    let u2 = p.czesc("U2").unwrap();
    assert_eq!((u2.wartosc.as_str(), u2.pady.len()), ("CD4017", 16));
    assert_eq!(u2.pady.iter().find(|x| x.numer == "16").unwrap().siec, "VCC");
}

#[test]
fn przesuniecie_na_spod_i_z_powrotem_wraca_do_pliku() {
    let t = tekst();
    let c = plytka(&t).czesc("C4").unwrap().clone();
    let a = zastosuj(&t, &[przesun("C4", None, None, Some(true))]).unwrap();
    assert!(plytka(&a).czesc("C4").unwrap().spod);
    let b = zastosuj(&a, &[przesun("C4", None, None, Some(false))]).unwrap();
    let p = plytka(&b);
    let d = p.czesc("C4").unwrap();
    assert!(!d.spod && (d.poz[0] - c.poz[0]).abs() < 1e-6 && (d.poz[1] - c.poz[1]).abs() < 1e-6);
    for (x, y) in c.pady.iter().zip(&d.pady) { assert!((x.poz[0] - y.poz[0]).abs() < 1e-3 && (x.poz[1] - y.poz[1]).abs() < 1e-3); }
}

#[test]
fn sciezka_usuwa_brakujace_polaczenie() {
    let t = tekst();
    let p = plytka(&t);
    let brak = polaczenia::braki(&p, Some("CLK"));
    assert_eq!(brak.len(), 1, "CLK zostawiony w przykladzie do poprowadzenia");
    let z = Zmiana::Sciezka { siec: "CLK".into(), warstwa: "F.Cu".into(), szer: 0.2, punkty: vec![brak[0].a.poz, brak[0].b.poz] };
    let t2 = zastosuj(&t, &[z]).unwrap();
    let p2 = plytka(&t2);
    assert!(polaczenia::braki(&p2, Some("CLK")).is_empty());
    let r = roznice::roznice(&p, &p2);
    assert_eq!((r.nowe.len(), r.usuniete.len(), r.czesci.len()), (1, 0, 0));
}

#[test]
fn sciezka_przez_cudzy_pad_to_kolizja() {
    let t = tekst();
    let p = plytka(&t);
    let pad = p.czesc("C3").unwrap().pady.iter().find(|x| x.siec == "VCC").unwrap().poz;
    let z = Zmiana::Sciezka { siec: "CLK".into(), warstwa: "F.Cu".into(), szer: 0.2, punkty: vec![[pad[0] - 1.0, pad[1]], [pad[0] + 1.0, pad[1]]] };
    let p2 = plytka(&zastosuj(&t, &[z]).unwrap());
    assert!(!kolizje::po_zmianie(&p, &p2, 0.2).is_empty());
}

#[test]
fn obrys_szerszy_o_5_mm() {
    let t = tekst();
    let (o, _, _) = obrys::odczytaj(&plytka(&t)).unwrap();
    assert_eq!((o.wierz.len(), o.r.clone()), (4, vec![3.0; 4]));
    let g = obrys::gabaryt(&o);
    let bok = (0..4).find(|&i| o.wierz[i][0] > g[2] - 0.01 && o.wierz[(i + 1) % 4][0] > g[2] - 0.01).unwrap();
    let n = obrys::przesun_bok(&o, bok, [5.0, 0.0]);
    let t2 = zastosuj(&t, &[Zmiana::Obrys { wierz: n.wierz, r: n.r }]).unwrap();
    let h = obrys::gabaryt(&obrys::odczytaj(&plytka(&t2)).unwrap().0);
    assert!((h[2] - g[2] - 5.0).abs() < 1e-3 && (h[3] - g[3]).abs() < 1e-3);
}

#[test]
fn wypelnienia_maja_strefe_masy() {
    let b = edycja::bloki_wypelnien(&tekst()).unwrap();
    assert!(b.iter().any(|(_, x)| !x.is_empty()));
}

#[test]
fn plik_z_windowsa_zmienia_sie_tak_samo() {
    let t = tekst().replace("\r\n", "\n");
    let w = t.replace('\n', "\r\n");
    let uuid = plytka(&t).sciezki[0].uuid.clone();
    // przesuniecie i usuniecie daja dokladnie ten sam plik, tylko z koncami linii Windowsa
    let z = [przesun("C4", Some(30.0), Some(20.0), Some(true)), Zmiana::Usun { uuid }];
    assert_eq!(zastosuj(&w, &z).unwrap(), zastosuj(&t, &z).unwrap().replace('\n', "\r\n"));
}

#[test]
fn nowe_sciezki_maja_rozne_uuid() {
    let mut v: Vec<String> = (0..2000).map(|_| edycja::nowy_uuid()).collect();
    v.sort();
    v.dedup();
    assert_eq!(v.len(), 2000);
}

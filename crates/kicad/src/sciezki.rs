//! Edycja poprowadzonych sciezek (#20, 2026-12-14, prosba uzytkownika: "przesuwac, wyginac, dodawac wierzcholki,
//! zaokraglac, fazowac"). Tu tylko planowanie: z plytki i polecenia powstaje lista `Zmiana`, ktora okno i agent
//! stosuja ta sama droga (`edycja::zastosuj`). Dotyczy odcinkow (`segment`); luki tylko powstaja przy zaokraglaniu.
//! Zablokowane sciezki tez edytujemy: generator plytki zablokowal wszystkie, a uzytkownik je poprawia.
use crate::edycja::Zmiana;
use crate::geometria::{odl, P};
use crate::plytka::{Plytka, Sciezka};
use std::collections::BTreeMap;

const TOL: f64 = 1e-4;

fn zaokr(q: P) -> P { [(q[0] * 1e6).round() / 1e6, (q[1] * 1e6).round() / 1e6] }

fn odcinki<'a>(p: &'a Plytka, warstwa: &'a str, siec: &'a str) -> impl Iterator<Item = &'a Sciezka> {
    p.sciezki.iter().filter(move |s| s.srodek.is_none() && s.warstwa == warstwa && s.siec == siec)
}

/// Zbiera zmiany koncow odcinkow (uuid -> nowy poczatek, nowy koniec) w jedna zmiane na odcinek.
#[derive(Default)]
struct Konce(BTreeMap<String, (P, P, Option<P>, Option<P>)>);
impl Konce {
    fn ustaw(&mut self, s: &Sciezka, q: P, nowy: P) {
        let e = self.0.entry(s.uuid.clone()).or_insert((s.a, s.b, None, None));
        if odl(s.a, q) < TOL { e.2 = Some(zaokr(nowy)); }
        if odl(s.b, q) < TOL { e.3 = Some(zaokr(nowy)); }
    }
    /// (#47, 2026-12-14) Odcinek, ktory po zmianie ma dlugosc 0 (wierzcholek wciagniety na sasiedni), jest usuwany:
    /// taki segment KiCad czyta, ale DRC i eksport go nie lubia, a przy zaokraglaniu dawal NaN (#43).
    fn zmiany(self) -> Vec<Zmiana> {
        self.0.into_iter().map(|(uuid, (a0, b0, a, b))| {
            if odl(a.unwrap_or(a0), b.unwrap_or(b0)) < TOL { Zmiana::Usun { uuid } } else { Zmiana::Odcinek { uuid, a, b, szer: None } }
        }).collect()
    }
}

/// Przesuwa wierzcholek: wszystkie konce odcinkow tej sieci i warstwy w punkcie `q` ida do `nowy`.
pub fn przesun_wierzcholek(p: &Plytka, warstwa: &str, siec: &str, q: P, nowy: P) -> Vec<Zmiana> {
    let mut k = Konce::default();
    for s in odcinki(p, warstwa, siec) { if odl(s.a, q) < TOL || odl(s.b, q) < TOL { k.ustaw(s, q, nowy); } }
    k.zmiany()
}

/// Przesuwa caly odcinek o `d`. Koniec z sasiednim odcinkiem - sasiad sie rozciaga; koniec bez sasiada
/// (na padzie, przelotce, wolny) zostaje, a do nowego polozenia dochodzi nowy krotki odcinek - polaczenie nie peka
/// (jak przeciaganie odcinka w KiCadzie).
pub fn przesun_odcinek(p: &Plytka, uuid: &str, d: P) -> Result<Vec<Zmiana>, String> {
    let s = p.sciezki.iter().find(|s| s.uuid == uuid).ok_or("nie ma tej ścieżki")?;
    if s.srodek.is_some() { return Err("łuku nie przesuwam - przesuń sąsiednie odcinki".into()); }
    let mut k = Konce::default();
    let mut nowe = vec![];
    for q in [s.a, s.b] {
        let nowy = [q[0] + d[0], q[1] + d[1]];
        k.ustaw(s, q, nowy);
        let sasiedzi: Vec<&Sciezka> = odcinki(p, &s.warstwa, &s.siec).filter(|x| x.uuid != s.uuid && (odl(x.a, q) < TOL || odl(x.b, q) < TOL)).collect();
        // koniec na padzie albo przelotce zostaje na miejscu (z sasiadami), inaczej pad tracilby polaczenie
        let kotwica = p.czesci.iter().any(|c| c.pady.iter().any(|pd| pd.warstwy.contains(&s.warstwa) && crate::polaczenia::w_padzie(q, pd, s.szer / 2.0)))
            || p.przelotki.iter().any(|v| odl(v.poz, q) < v.srednica / 2.0);
        if sasiedzi.is_empty() || kotwica {
            nowe.push(Zmiana::Sciezka { siec: s.siec.clone(), warstwa: s.warstwa.clone(), szer: s.szer, punkty: vec![q, zaokr(nowy)] });
        }
        if kotwica { continue; }
        // (#32, 2026-12-14) jak przeciaganie odcinka w KiCadzie: jeden sasiad zachowuje swoj kierunek, a nowy
        // naroznik to przeciecie przesunietej linii z linia sasiada. Prosba uzytkownika: wczesniej sasiad jechal
        // za kursorem i zmienial kierunek. Rozgalezienie, luk albo sasiad rownolegly - jak dawniej (koniec o d).
        if let [x] = sasiedzi.as_slice() {
            let dalej = if odl(x.a, q) < TOL { x.b } else { x.a };
            if let Some(pk) = przeciecie(nowy, [s.b[0] - s.a[0], s.b[1] - s.a[1]], q, [dalej[0] - q[0], dalej[1] - q[1]]) {
                // punkt nie moze przejsc za drugi koniec sasiada (sasiad zniknalby albo odwrocil sie)
                let (dn, dp) = ([dalej[0] - q[0], dalej[1] - q[1]], [pk[0] - q[0], pk[1] - q[1]]);
                let t = (dp[0] * dn[0] + dp[1] * dn[1]) / (dn[0] * dn[0] + dn[1] * dn[1]).max(1e-18);
                if t < 0.98 {
                    k.ustaw(s, q, pk);
                    k.ustaw(x, q, pk);
                    continue;
                }
            }
        }
        for x in sasiedzi { k.ustaw(x, q, nowy); }
    }
    let mut z = k.zmiany();
    z.extend(nowe);
    Ok(z)
}

/// Przeciecie prostych p1 + t*d1 i p2 + u*d2; None, gdy prawie rownolegle.
fn przeciecie(p1: P, d1: P, p2: P, d2: P) -> Option<P> {
    let w = d1[0] * d2[1] - d1[1] * d2[0];
    let n = (d1[0] * d1[0] + d1[1] * d1[1]).sqrt() * (d2[0] * d2[0] + d2[1] * d2[1]).sqrt();
    if n < 1e-12 || (w / n).abs() < 0.05 { return None; }
    let t = ((p2[0] - p1[0]) * d2[1] - (p2[1] - p1[1]) * d2[0]) / w;
    Some([p1[0] + d1[0] * t, p1[1] + d1[1] * t])
}

/// Dzieli odcinek w punkcie najblizszym `q` - nowy wierzcholek do przeciagania.
pub fn dodaj_wierzcholek(p: &Plytka, uuid: &str, q: P) -> Result<Vec<Zmiana>, String> {
    let s = p.sciezki.iter().find(|s| s.uuid == uuid).ok_or("nie ma tej ścieżki")?;
    if s.srodek.is_some() { return Err("w łuku nie dodaję wierzchołka".into()); }
    let (dx, dy) = (s.b[0] - s.a[0], s.b[1] - s.a[1]);
    let l2 = dx * dx + dy * dy;
    if l2 < 1e-12 { return Err("odcinek ma zerową długość".into()); }
    let t = (((q[0] - s.a[0]) * dx + (q[1] - s.a[1]) * dy) / l2).clamp(0.05, 0.95);
    let m = zaokr([s.a[0] + dx * t, s.a[1] + dy * t]);
    Ok(vec![
        Zmiana::Odcinek { uuid: s.uuid.clone(), a: None, b: Some(m), szer: None },
        Zmiana::Sciezka { siec: s.siec.clone(), warstwa: s.warstwa.clone(), szer: s.szer, punkty: vec![m, s.b] },
    ])
}

/// Narozniki odcinka: konce, w ktorych styka sie dokladnie z jednym innym odcinkiem tej sieci i warstwy.
pub fn narozniki(p: &Plytka, uuid: &str) -> Vec<P> {
    let s = match p.sciezki.iter().find(|s| s.uuid == uuid && s.srodek.is_none()) { Some(s) => s, None => return vec![] };
    [s.a, s.b].into_iter().filter(|q| {
        odcinki(p, &s.warstwa, &s.siec).filter(|x| x.uuid != s.uuid && (odl(x.a, *q) < TOL || odl(x.b, *q) < TOL)).count() == 1
    }).collect()
}

/// Dwa odcinki w narozniku `q` i kierunki od narozniku do ich drugich koncow.
fn naroznik<'a>(p: &'a Plytka, uuid: &str, q: P) -> Result<[(&'a Sciezka, P, f64); 2], String> {
    let s = p.sciezki.iter().find(|s| s.uuid == uuid).ok_or("nie ma tej ścieżki")?;
    let inne: Vec<&Sciezka> = odcinki(p, &s.warstwa, &s.siec).filter(|x| x.uuid != s.uuid && (odl(x.a, q) < TOL || odl(x.b, q) < TOL)).collect();
    if inne.len() != 1 { return Err("w tym punkcie nie ma narożnika dwóch odcinków".into()); }
    let kier = |x: &'a Sciezka| -> (&'a Sciezka, P, f64) {
        let dalej = if odl(x.a, q) < TOL { x.b } else { x.a };
        let l = odl(q, dalej);
        (x, [(dalej[0] - q[0]) / l, (dalej[1] - q[1]) / l], l)
    };
    Ok([kier(s), kier(inne[0])])
}

fn kat_miedzy(u1: P, u2: P) -> f64 { (u1[0] * u2[0] + u1[1] * u2[1]).clamp(-1.0, 1.0).acos() }

/// Zaokragla naroznik `q` lukiem o promieniu `r` (os luku styczna do obu odcinkow).
pub fn zaokraglij(p: &Plytka, uuid: &str, q: P, r: f64) -> Result<Vec<Zmiana>, String> {
    let [(s1, u1, l1), (s2, u2, l2)] = naroznik(p, uuid, q)?;
    let th = kat_miedzy(u1, u2);
    if th > std::f64::consts::PI - 1e-3 { return Err("odcinki leżą w linii - nie ma czego zaokrąglać".into()); }
    let t = r / (th / 2.0).tan();
    let maks = l1.min(l2) * 0.98;
    if t > maks { return Err(format!("promień za duży - przy tych odcinkach najwyżej {:.3} mm", maks * (th / 2.0).tan())); }
    let t1 = [q[0] + u1[0] * t, q[1] + u1[1] * t];
    let t2 = [q[0] + u2[0] * t, q[1] + u2[1] * t];
    let dw = [u1[0] + u2[0], u1[1] + u2[1]];
    let ld = (dw[0] * dw[0] + dw[1] * dw[1]).sqrt();
    let dw = [dw[0] / ld, dw[1] / ld];
    let do_srodka = r / (th / 2.0).sin();
    let c = [q[0] + dw[0] * do_srodka, q[1] + dw[1] * do_srodka];
    let m = [c[0] - dw[0] * r, c[1] - dw[1] * r];
    let mut k = Konce::default();
    k.ustaw(s1, q, t1);
    k.ustaw(s2, q, t2);
    let mut z = k.zmiany();
    z.push(Zmiana::Luk { siec: s1.siec.clone(), warstwa: s1.warstwa.clone(), szer: s1.szer, a: zaokr(t1), srodek: zaokr(m), b: zaokr(t2) });
    Ok(z)
}

/// Fazuje naroznik `q`: oba odcinki skrocone o `d`, miedzy nimi prosty odcinek.
pub fn fazuj(p: &Plytka, uuid: &str, q: P, d: f64) -> Result<Vec<Zmiana>, String> {
    let [(s1, u1, l1), (s2, u2, l2)] = naroznik(p, uuid, q)?;
    if kat_miedzy(u1, u2) > std::f64::consts::PI - 1e-3 { return Err("odcinki leżą w linii - nie ma czego fazować".into()); }
    let maks = l1.min(l2) * 0.98;
    if d > maks { return Err(format!("faza za duża - przy tych odcinkach najwyżej {maks:.3} mm")); }
    let t1 = zaokr([q[0] + u1[0] * d, q[1] + u1[1] * d]);
    let t2 = zaokr([q[0] + u2[0] * d, q[1] + u2[1] * d]);
    let mut k = Konce::default();
    k.ustaw(s1, q, t1);
    k.ustaw(s2, q, t2);
    let mut z = k.zmiany();
    z.push(Zmiana::Sciezka { siec: s1.siec.clone(), warstwa: s1.warstwa.clone(), szer: s1.szer, punkty: vec![t1, t2] });
    Ok(z)
}

/// (#24, 2026-12-14) Cala sciezka jak polilinia z galeziami ("drzewko"): odcinki i luki tej samej sieci i warstwy
/// polaczone koncami z wybranym. Prosba uzytkownika: zaznaczenie ma obejmowac cala sciezke, nie klikniety segment.
pub fn drzewo(p: &Plytka, uuid: &str) -> Vec<String> {
    let s = match p.sciezki.iter().find(|s| s.uuid == uuid) { Some(s) => s, None => return vec![] };
    let rodzina: Vec<&Sciezka> = p.sciezki.iter().filter(|x| x.warstwa == s.warstwa && x.siec == s.siec).collect();
    let mut w = vec![false; rodzina.len()];
    let mut stos: Vec<usize> = rodzina.iter().position(|x| x.uuid == uuid).into_iter().collect();
    while let Some(i) = stos.pop() {
        if w[i] { continue; }
        w[i] = true;
        let (a, b) = (rodzina[i].a, rodzina[i].b);
        for (j, x) in rodzina.iter().enumerate() {
            if !w[j] && [x.a, x.b].iter().any(|q| odl(*q, a) < TOL || odl(*q, b) < TOL) { stos.push(j); }
        }
    }
    rodzina.iter().zip(w).filter(|(_, b)| *b).map(|(x, _)| x.uuid.clone()).collect()
}

/// Narozniki calej sciezki: punkty, w ktorych stykaja sie dokladnie dwa odcinki (bez lukow) nie lezace w linii.
pub fn narozniki_drzewa(p: &Plytka, uuidy: &[String]) -> Vec<P> {
    let nasze: Vec<&Sciezka> = p.sciezki.iter().filter(|s| uuidy.contains(&s.uuid)).collect();
    let mut o: Vec<P> = vec![];
    for s in nasze.iter().filter(|s| s.srodek.is_none()) {
        for q in [s.a, s.b] {
            if o.iter().any(|x| odl(*x, q) < TOL) { continue; }
            let tu: Vec<&&Sciezka> = nasze.iter().filter(|x| odl(x.a, q) < TOL || odl(x.b, q) < TOL).collect();
            if tu.len() != 2 || tu.iter().any(|x| x.srodek.is_some()) { continue; }
            if let Ok([(_, u1, _), (_, u2, _)]) = naroznik(p, &s.uuid, q) {
                if kat_miedzy(u1, u2) < std::f64::consts::PI - 1e-3 { o.push(q); }
            }
        }
    }
    o
}

/// Najwiekszy promien zaokraglenia (wartosc > 0) albo faza (< 0) mozliwa w narozniku - do ograniczenia ciagniecia.
pub fn maks_w_narozniku(p: &Plytka, warstwa: &str, siec: &str, q: P, faza: bool) -> Option<f64> {
    let s = odcinki(p, warstwa, siec).find(|s| odl(s.a, q) < TOL || odl(s.b, q) < TOL)?;
    let [(_, u1, l1), (_, u2, l2)] = naroznik(p, &s.uuid, q).ok()?;
    let m = l1.min(l2) * 0.98;
    Some(if faza { m } else { m * (kat_miedzy(u1, u2) / 2.0).tan() })
}

/// Zmiany zastosowane na kopii plytki w pamieci (bez tekstu) - do kolejnych naroznikow jednej operacji.
fn symuluj(p: &mut Plytka, zm: &[Zmiana]) {
    for z in zm {
        match z {
            Zmiana::Odcinek { uuid, a, b, szer } => if let Some(s) = p.sciezki.iter_mut().find(|s| &s.uuid == uuid) {
                if let Some(a) = a { s.a = *a; }
                if let Some(b) = b { s.b = *b; }
                if let Some(w) = szer { s.szer = *w; }
            },
            Zmiana::Sciezka { siec, warstwa, szer, punkty } => for w in punkty.windows(2) {
                let n = p.sciezki.len();
                p.sciezki.push(Sciezka { uuid: format!("symulacja-{n}"), a: w[0], b: w[1], szer: *szer, warstwa: warstwa.clone(), siec: siec.clone(), ..Default::default() });
            },
            Zmiana::Luk { siec, warstwa, szer, a, srodek, b } => {
                let n = p.sciezki.len();
                p.sciezki.push(Sciezka { uuid: format!("symulacja-{n}"), a: *a, b: *b, srodek: Some(*srodek), szer: *szer, warstwa: warstwa.clone(), siec: siec.clone(), ..Default::default() });
            }
            Zmiana::Usun { uuid } => p.sciezki.retain(|s| &s.uuid != uuid),
            _ => {}
        }
    }
}

/// Wierzcholki calej sciezki: punkty, gdzie stykaja sie dokladnie dwa odcinki (tez w linii) - do zaznaczania
/// (zaokraglanie, fazowanie, usuwanie wierzcholka).
pub fn wierzcholki_drzewa(p: &Plytka, uuidy: &[String]) -> Vec<P> {
    let nasze: Vec<&Sciezka> = p.sciezki.iter().filter(|s| uuidy.contains(&s.uuid)).collect();
    let mut o: Vec<P> = vec![];
    for s in nasze.iter().filter(|s| s.srodek.is_none()) {
        for q in [s.a, s.b] {
            if o.iter().any(|x| odl(*x, q) < TOL) { continue; }
            let tu: Vec<&&Sciezka> = nasze.iter().filter(|x| odl(x.a, q) < TOL || odl(x.b, q) < TOL).collect();
            if tu.len() == 2 && tu.iter().all(|x| x.srodek.is_none()) { o.push(q); }
        }
    }
    o
}

/// (#25, 2026-12-14) Usuwa wierzcholki: dwa odcinki stykajace sie w punkcie staja sie jednym prostym, ciaglosc zostaje.
/// Prosba uzytkownika: scalanie segmentow i upraszczanie sciezki. Wierzcholek na padzie albo przelotce zostaje.
pub fn usun_wierzcholki(p: &Plytka, warstwa: &str, siec: &str, punkty: &[P]) -> (Vec<Zmiana>, Vec<String>) {
    let mut kopia = p.clone();
    let (mut zm, mut bledy) = (vec![], vec![]);
    for q in punkty {
        let tu: Vec<Sciezka> = kopia.sciezki.iter().filter(|s| s.warstwa == warstwa && s.siec == siec && (odl(s.a, *q) < TOL || odl(s.b, *q) < TOL)).cloned().collect();
        let blad = |t: &str| format!("({:.2}, {:.2}): {t}", q[0], q[1]);
        if tu.len() != 2 || tu.iter().any(|s| s.srodek.is_some()) { bledy.push(blad("tu nie łączą się dokładnie dwa proste odcinki")); continue; }
        let na_padzie = kopia.czesci.iter().any(|c| c.pady.iter().any(|pd| pd.warstwy.iter().any(|w| w == warstwa) && crate::polaczenia::w_padzie(*q, pd, tu[0].szer / 2.0)))
            || kopia.przelotki.iter().any(|v| odl(v.poz, *q) < v.srednica / 2.0);
        if na_padzie { bledy.push(blad("wierzchołek na padzie albo przelotce zostaje")); continue; }
        let dalej = if odl(tu[1].a, *q) < TOL { tu[1].b } else { tu[1].a };
        let mut k = Konce::default();
        k.ustaw(&tu[0], *q, dalej);
        let mut z = k.zmiany();
        z.push(Zmiana::Usun { uuid: tu[1].uuid.clone() });
        symuluj(&mut kopia, &z);
        zm.extend(z);
    }
    (zm, bledy)
}

/// Wierzcholki, w ktorych odcinki leza w jednej linii (do "Uprosc").
pub fn wierzcholki_w_linii(p: &Plytka, uuidy: &[String]) -> Vec<P> {
    wierzcholki_drzewa(p, uuidy).into_iter().filter(|q| {
        let tu: Vec<&Sciezka> = p.sciezki.iter().filter(|s| uuidy.contains(&s.uuid) && (odl(s.a, *q) < TOL || odl(s.b, *q) < TOL)).collect();
        if tu.len() != 2 { return false; }
        let kier = |s: &Sciezka| { let d = if odl(s.a, *q) < TOL { s.b } else { s.a }; let l = odl(*q, d).max(1e-12); [(d[0] - q[0]) / l, (d[1] - q[1]) / l] };
        let (u1, u2) = (kier(tu[0]), kier(tu[1]));
        u1[0] * u2[0] + u1[1] * u2[1] < -0.99995
    }).collect()
}

/// Zaokragla (wartosc > 0, promien) albo fazuje (wartosc < 0, wymiar) kilka naroznikow naraz - jedna zmiana do cofniecia,
/// jak zaokraglanie krawedzi w WEDMCAD. Narozniki, w ktorych sie nie da (za krotkie odcinki), wraca jako bledy.
pub fn narozniki_razem(p: &Plytka, warstwa: &str, siec: &str, punkty: &[P], wartosc: f64) -> (Vec<Zmiana>, Vec<String>) {
    let mut kopia = p.clone();
    let (mut zm, mut bledy) = (vec![], vec![]);
    for q in punkty {
        let u = match odcinki(&kopia, warstwa, siec).find(|s| odl(s.a, *q) < TOL || odl(s.b, *q) < TOL) { Some(s) => s.uuid.clone(), None => continue };
        let r = if wartosc > 0.0 { zaokraglij(&kopia, &u, *q, wartosc) } else { fazuj(&kopia, &u, *q, -wartosc) };
        match r {
            Ok(z) => { symuluj(&mut kopia, &z); zm.extend(z); }
            Err(e) => bledy.push(format!("({:.2}, {:.2}): {e}", q[0], q[1])),
        }
    }
    (zm, bledy)
}

/// (#26, 2026-12-14) Przesuwa przelotke; konce odcinkow jej sieci lezace na niej (kazda warstwa) ida razem z nia,
/// z tym samym odsunieciem od srodka. Prosba uzytkownika: przesuwanie otworow w plytce.
pub fn przesun_przelotke(p: &Plytka, uuid: &str, nowa: P) -> Result<Vec<Zmiana>, String> {
    let v = p.przelotki.iter().find(|v| v.uuid == uuid).ok_or("nie ma tej przelotki")?;
    let d = [nowa[0] - v.poz[0], nowa[1] - v.poz[1]];
    let na = |q: P, szer: f64| odl(q, v.poz) <= v.srednica / 2.0 + szer / 2.0 + 1e-4;
    let mut z = vec![Zmiana::PrzesunPrzelotke { uuid: uuid.into(), poz: zaokr(nowa) }];
    for s in p.sciezki.iter().filter(|s| s.siec == v.siec) {
        let (ra, rb) = (na(s.a, s.szer), na(s.b, s.szer));
        if !ra && !rb { continue; }
        if s.srodek.is_some() { return Err("do przelotki dochodzi łuk - najpierw usuń zaokrąglenie przy niej".into()); }
        let m = |q: P, r: bool| if r { Some(zaokr([q[0] + d[0], q[1] + d[1]])) } else { None };
        z.push(Zmiana::Odcinek { uuid: s.uuid.clone(), a: m(s.a, ra), b: m(s.b, rb), szer: None });
    }
    Ok(z)
}

/// (#37, 2026-12-14) Przesuniecie calej zaznaczonej grupy o `d`: czesci, sciezki (cale drzewa) i przelotki.
/// Koniec sciezki jedzie, gdy nalezy ona do grupy, lezy na padzie przesuwanej czesci albo na przesuwanej przelotce;
/// sciezka miedzy dwiema przesuwanymi czesciami jedzie cala, do czesci spoza grupy - rozciaga sie.
pub fn przesun_grupe(p: &Plytka, czesci: &[String], sciezki: &[String], przelotki: &[String], d: P) -> Result<Vec<Zmiana>, String> {
    let mut z = vec![];
    let mut pady = vec![];
    for oz in czesci {
        let c = p.czesc(oz).ok_or_else(|| format!("nie ma części {oz}"))?;
        if c.zablokowana { return Err(format!("{oz} jest zablokowana w KiCadzie")); }
        z.push(Zmiana::Czesc { oznaczenie: oz.clone(), x: Some(((c.poz[0] + d[0]) * 1e4).round() / 1e4), y: Some(((c.poz[1] + d[1]) * 1e4).round() / 1e4), kat: None, spod: None });
        pady.extend(c.pady.iter());
    }
    let mut drzewa: std::collections::HashSet<String> = Default::default();
    for u in sciezki { drzewa.extend(drzewo(p, u)); }
    let vias: Vec<&crate::plytka::Przelotka> = p.przelotki.iter().filter(|v| przelotki.contains(&v.uuid)).collect();
    for v in &vias { z.push(Zmiana::PrzesunPrzelotke { uuid: v.uuid.clone(), poz: zaokr([v.poz[0] + d[0], v.poz[1] + d[1]]) }); }
    // (#44, 2026-12-14) Koniec drzewa lezacy na padzie czesci spoza grupy albo na niezaznaczonej przelotce zostaje
    // (odcinek sie rozciaga, jak przy przeciaganiu czesci #10/#19) - inaczej zaznaczenie calego drzewa odrywalo
    // sciezke od cudzych elementow. Pad lub przelotka z grupy wygrywa, gdy leza w tym samym punkcie.
    let obce_pady: Vec<&crate::plytka::Pad> = p.czesci.iter().filter(|c| !czesci.contains(&c.oznaczenie)).flat_map(|c| c.pady.iter()).collect();
    let obce_vias: Vec<&crate::plytka::Przelotka> = p.przelotki.iter().filter(|v| !przelotki.contains(&v.uuid)).collect();
    let jedzie = |e: P, s: &crate::plytka::Sciezka| {
        if pady.iter().any(|pd| pd.warstwy.contains(&s.warstwa) && crate::polaczenia::w_padzie(e, pd, s.szer / 2.0 + 1e-4))
            || vias.iter().any(|v| v.siec == s.siec && odl(e, v.poz) <= v.srednica / 2.0 + s.szer / 2.0 + 1e-4) { return true; }
        if !drzewa.contains(&s.uuid) { return false; }
        let na_obcym = obce_pady.iter().any(|pd| pd.warstwy.contains(&s.warstwa) && crate::polaczenia::w_padzie(e, pd, s.szer / 2.0 + 1e-4))
            || obce_vias.iter().any(|v| v.siec == s.siec && odl(e, v.poz) <= v.srednica / 2.0 + s.szer / 2.0 + 1e-4);
        !na_obcym
    };
    let m = |q: P| zaokr([q[0] + d[0], q[1] + d[1]]);
    for s in &p.sciezki {
        let (ra, rb) = (jedzie(s.a, s), jedzie(s.b, s));
        if !ra && !rb { continue; }
        match s.srodek {
            Some(sr) if ra && rb => {
                z.push(Zmiana::Usun { uuid: s.uuid.clone() });
                z.push(Zmiana::Luk { siec: s.siec.clone(), warstwa: s.warstwa.clone(), szer: s.szer, a: m(s.a), srodek: m(sr), b: m(s.b) });
            }
            Some(_) => return Err(format!("łuk ścieżki {} wychodzi poza grupę - dołącz całą ścieżkę albo usuń zaokrąglenie", s.siec)),
            None => z.push(Zmiana::Odcinek { uuid: s.uuid.clone(), a: if ra { Some(m(s.a)) } else { None }, b: if rb { Some(m(s.b)) } else { None }, szer: None }),
        }
    }
    Ok(z)
}

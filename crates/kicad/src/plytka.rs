//! Plytka odczytana z pliku `.kicad_pcb`: czesci z padami, sciezki, przelotki, strefy (wylewki), obrys.
//! Uklad wspolrzednych jak w KiCadzie: mm, x w prawo, y w DOL, kat dodatni = w lewo (przeciwnie do zegara na ekranie).
//! Kazdy element pamieta swoj zakres w tekscie (`zakres`) - z niego korzysta `edycja`.
use crate::geometria::{luk_punkty, obroc};
use crate::sexpr::{czytaj, Wezel};
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Pad {
    pub numer: String,
    /// rect, roundrect, circle, oval, trapezoid, custom
    pub ksztalt: String,
    /// smd, thru_hole, np_thru_hole, connect
    pub typ: String,
    /// polozenie na plytce
    pub poz: [f64; 2],
    /// kat bezwzgledny (stopnie) - w pliku KiCad zapisuje kat padu razem z obrotem czesci
    pub kat: f64,
    pub rozmiar: [f64; 2],
    /// warstwy miedzi (rozwiniete z "*.Cu")
    pub warstwy: Vec<String>,
    pub siec: String,
    pub otwor: Option<f64>,
    pub zaokr: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Czesc {
    pub oznaczenie: String,
    pub wartosc: String,
    pub obudowa: String,
    pub uuid: String,
    pub poz: [f64; 2],
    pub kat: f64,
    /// strona B (spod)
    pub spod: bool,
    pub smd: bool,
    pub dnp: bool,
    pub zablokowana: bool,
    pub pady: Vec<Pad>,
    /// obrys korpusu w ukladzie czesci (x0, y0, x1, y1): z warstwy Fab, inaczej Courtyard, inaczej z padow
    pub korpus: [f64; 4],
    pub model: Option<String>,
    pub zakres: (usize, usize),
}

#[derive(Clone, Debug, Default)]
pub struct Sciezka {
    pub uuid: String,
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// punkt srodkowy dla luku (`arc`)
    pub srodek: Option<[f64; 2]>,
    pub szer: f64,
    pub warstwa: String,
    pub siec: String,
    pub zablokowana: bool,
    pub zakres: (usize, usize),
}

#[derive(Clone, Debug, Default)]
pub struct Przelotka {
    pub uuid: String,
    pub poz: [f64; 2],
    pub srednica: f64,
    pub otwor: f64,
    /// warstwy skrajne (zwykle F.Cu i B.Cu)
    pub warstwy: [String; 2],
    pub siec: String,
    pub zakres: (usize, usize),
}

#[derive(Clone, Debug, Default)]
pub struct Strefa {
    pub uuid: String,
    pub siec: String,
    pub nazwa: String,
    pub warstwy: Vec<String>,
    pub obrys: Vec<[f64; 2]>,
    /// wypelnienie policzone przez KiCada: (warstwa, wielokat)
    pub wypelnienia: Vec<(String, Vec<[f64; 2]>)>,
    /// strefa zakazu (keepout)
    pub zakaz: bool,
    pub zakres: (usize, usize),
}

/// (#39) Odcinek (srodek None), luk (srodek = punkt na luku) albo prostokat (a, b = rogi) z warstwy Edge.Cuts.
#[derive(Clone, Debug, Default)]
pub struct Krawedz {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub srodek: Option<[f64; 2]>,
    pub prostokat: bool,
    pub szer: f64,
    pub zakres: (usize, usize),
}

#[derive(Clone, Debug, Default)]
pub struct Plytka {
    pub grubosc: f64,
    /// warstwy miedzi od gory: F.Cu, In1.Cu, ..., B.Cu
    pub miedz: Vec<String>,
    pub czesci: Vec<Czesc>,
    pub sciezki: Vec<Sciezka>,
    pub przelotki: Vec<Przelotka>,
    pub strefy: Vec<Strefa>,
    /// zamkniete obrysy z Edge.Cuts (pierwszy = zewnetrzny, najwiekszy)
    pub obrys: Vec<Vec<[f64; 2]>>,
    /// (#39) elementy Edge.Cuts z miejscem w pliku - do edycji ksztaltu plytki (`crate::obrys`)
    pub krawedzie: Vec<Krawedz>,
    /// stary zapis sieci numerami `(net 3)` (KiCad do 9) - nowe elementy zapisujemy tak samo
    pub sieci_numery: HashMap<String, i64>,
}

fn kolejnosc_warstwy(n: &str) -> i32 {
    match n {
        "F.Cu" => 0,
        "B.Cu" => 1000,
        _ => n.trim_start_matches("In").trim_end_matches(".Cu").parse().unwrap_or(500),
    }
}

impl Plytka {
    pub fn z_tekstu(t: &str) -> Result<Plytka, String> {
        let k = czytaj(t)?;
        Plytka::z_wezla(&k)
    }

    /// (#45, 2026-12-14) To samo z juz sparsowanego drzewa - `edycja::zastosuj` parsowala ten sam tekst 2-4 razy na zmiane.
    pub fn z_wezla(k: &Wezel) -> Result<Plytka, String> {
        if k.nazwa() != "kicad_pcb" { return Err("to nie jest plik płytki KiCad (.kicad_pcb)".into()); }
        let mut p = Plytka { grubosc: 1.6, ..Default::default() };
        if let Some(g) = k.dziecko("general").and_then(|g| g.dziecko("thickness")).and_then(|t| t.liczba(1)) { p.grubosc = g; }
        if let Some(l) = k.dziecko("layers") {
            for w in l.dzieci().iter().skip(1) {
                if let Some(n) = w.atom(1) {
                    if n.ends_with(".Cu") { p.miedz.push(n.to_string()); }
                }
            }
        }
        if p.miedz.is_empty() { p.miedz = vec!["F.Cu".into(), "B.Cu".into()]; }
        p.miedz.sort_by_key(|n| kolejnosc_warstwy(n));
        // tabela sieci (stary zapis)
        let mut nazwy: HashMap<i64, String> = HashMap::new();
        for n in k.wszystkie("net") {
            if let (Some(nr), Some(naz)) = (n.atom(1).and_then(|x| x.parse::<i64>().ok()), n.atom(2)) {
                nazwy.insert(nr, naz.to_string());
                p.sieci_numery.insert(naz.to_string(), nr);
            }
        }
        let siec = |w: &Wezel| -> String {
            let n = match w.dziecko("net") { Some(n) => n, None => return String::new() };
            match (n.atom(1), n.atom(2)) {
                (_, Some(naz)) => naz.to_string(),
                (Some(a), None) => match (n.dzieci()[1].clone(), a.parse::<i64>()) {
                    (Wezel::Atom { cytat: false, .. }, Ok(nr)) => nazwy.get(&nr).cloned().unwrap_or_default(),
                    _ => a.to_string(),
                },
                _ => String::new(),
            }
        };
        let mut krawedzie: Vec<Vec<[f64; 2]>> = vec![];
        for w in k.dzieci() {
            match w.nazwa() {
                "footprint" | "module" => p.czesci.push(czesc(w, &p.miedz, &siec)),
                "segment" | "arc" => p.sciezki.push(Sciezka {
                    uuid: uuid(w),
                    a: w.punkt("start").unwrap_or_default(),
                    b: w.punkt("end").unwrap_or_default(),
                    srodek: if w.nazwa() == "arc" { w.punkt("mid") } else { None },
                    szer: w.dziecko("width").and_then(|x| x.liczba(1)).unwrap_or(0.2),
                    warstwa: w.wartosc("layer").unwrap_or("F.Cu").to_string(),
                    siec: siec(w),
                    zablokowana: zablokowany(w),
                    zakres: w.zakres(),
                }),
                "via" => {
                    let wl: Vec<String> = w.dziecko("layers").map(|l| l.dzieci().iter().skip(1).filter_map(|x| x.tekst().map(String::from)).collect()).unwrap_or_default();
                    p.przelotki.push(Przelotka {
                        uuid: uuid(w),
                        poz: w.punkt("at").unwrap_or_default(),
                        srednica: w.dziecko("size").and_then(|x| x.liczba(1)).unwrap_or(0.6),
                        otwor: w.dziecko("drill").and_then(|x| x.liczba(1)).unwrap_or(0.3),
                        warstwy: [wl.first().cloned().unwrap_or("F.Cu".into()), wl.get(1).cloned().unwrap_or("B.Cu".into())],
                        siec: siec(w),
                        zakres: w.zakres(),
                    })
                }
                "zone" => p.strefy.push(strefa(w, &p.miedz, &siec)),
                "gr_line" | "gr_arc" | "gr_rect" | "gr_circle" | "gr_poly" if w.wartosc("layer") == Some("Edge.Cuts") => {
                    krawedzie.extend(ksztalt_krawedzi(w));
                    if matches!(w.nazwa(), "gr_line" | "gr_arc" | "gr_rect") {
                        p.krawedzie.push(Krawedz {
                            a: w.punkt("start").unwrap_or_default(), b: w.punkt("end").unwrap_or_default(),
                            srodek: if w.nazwa() == "gr_arc" { w.punkt("mid") } else { None }, prostokat: w.nazwa() == "gr_rect",
                            szer: w.dziecko("stroke").and_then(|s| s.dziecko("width")).and_then(|x| x.liczba(1)).or_else(|| w.dziecko("width").and_then(|x| x.liczba(1))).unwrap_or(0.1),
                            zakres: w.zakres(),
                        });
                    }
                }
                _ => {}
            }
        }
        p.obrys = crate::geometria::zlacz_w_petle(krawedzie);
        p.obrys.sort_by(|a, b| crate::geometria::pole(b).abs().partial_cmp(&crate::geometria::pole(a).abs()).unwrap_or(std::cmp::Ordering::Equal));
        Ok(p)
    }

    pub fn czesc(&self, oznaczenie: &str) -> Option<&Czesc> { self.czesci.iter().find(|c| c.oznaczenie == oznaczenie) }

    /// Obwiednia plytki (x0, y0, x1, y1); bez obrysu - z czesci.
    pub fn obwiednia(&self) -> [f64; 4] {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut dodaj = |q: [f64; 2]| { b[0] = b[0].min(q[0]); b[1] = b[1].min(q[1]); b[2] = b[2].max(q[0]); b[3] = b[3].max(q[1]); };
        for o in &self.obrys { for q in o { dodaj(*q); } }
        if self.obrys.is_empty() { for c in &self.czesci { dodaj(c.poz); } }
        if b[0] > b[2] { [0.0, 0.0, 10.0, 10.0] } else { b }
    }

    /// Wszystkie nazwy sieci (bez pustej), posortowane.
    pub fn sieci(&self) -> Vec<String> {
        let mut s: Vec<String> = self.czesci.iter().flat_map(|c| c.pady.iter().map(|p| p.siec.clone())).filter(|s| !s.is_empty()).collect();
        s.sort();
        s.dedup();
        s
    }
}

fn uuid(w: &Wezel) -> String { w.wartosc("uuid").or_else(|| w.wartosc("tstamp")).unwrap_or("").to_string() }

fn zablokowany(w: &Wezel) -> bool {
    w.wartosc("locked") == Some("yes") || w.dzieci().iter().skip(1).take(3).any(|d| d.tekst() == Some("locked"))
}

pub fn rozwin_warstwy(lista: &[&str], miedz: &[String]) -> Vec<String> {
    let mut o = vec![];
    for l in lista {
        match *l {
            "*.Cu" => o.extend(miedz.iter().cloned()),
            "F&B.Cu" => { o.push("F.Cu".into()); o.push("B.Cu".into()); }
            x if x.ends_with(".Cu") => o.push(x.to_string()),
            _ => {}
        }
    }
    o.dedup();
    o
}

fn czesc(w: &Wezel, miedz: &[String], siec: &dyn Fn(&Wezel) -> String) -> Czesc {
    let at = w.dziecko("at");
    let poz = [at.and_then(|a| a.liczba(1)).unwrap_or(0.0), at.and_then(|a| a.liczba(2)).unwrap_or(0.0)];
    let kat = at.and_then(|a| a.liczba(3)).unwrap_or(0.0);
    let mut c = Czesc {
        obudowa: w.atom(1).unwrap_or("").to_string(),
        uuid: uuid(w),
        poz,
        kat,
        spod: w.wartosc("layer") == Some("B.Cu"),
        zablokowana: zablokowany(w),
        zakres: w.zakres(),
        ..Default::default()
    };
    for pr in w.wszystkie("property") {
        match pr.atom(1) {
            Some("Reference") => c.oznaczenie = pr.atom(2).unwrap_or("").to_string(),
            Some("Value") => c.wartosc = pr.atom(2).unwrap_or("").to_string(),
            _ => {}
        }
    }
    // KiCad 6-7: fp_text reference / value
    for t in w.wszystkie("fp_text") {
        match t.atom(1) {
            Some("reference") if c.oznaczenie.is_empty() => c.oznaczenie = t.atom(2).unwrap_or("").to_string(),
            Some("value") if c.wartosc.is_empty() => c.wartosc = t.atom(2).unwrap_or("").to_string(),
            _ => {}
        }
    }
    if let Some(a) = w.dziecko("attr") {
        c.smd = a.ma_atom("smd");
        c.dnp = a.ma_atom("dnp");
    }
    c.model = w.dziecko("model").and_then(|m| m.atom(1)).map(String::from);
    for pd in w.wszystkie("pad") {
        let pat = pd.dziecko("at");
        let lok = [pat.and_then(|a| a.liczba(1)).unwrap_or(0.0), pat.and_then(|a| a.liczba(2)).unwrap_or(0.0)];
        let o = obroc(lok, kat);
        let warstwy: Vec<&str> = pd.dziecko("layers").map(|l| l.dzieci().iter().skip(1).filter_map(|x| x.tekst()).collect()).unwrap_or_default();
        c.pady.push(Pad {
            numer: pd.atom(1).unwrap_or("").to_string(),
            typ: pd.atom(2).unwrap_or("").to_string(),
            ksztalt: pd.atom(3).unwrap_or("").to_string(),
            poz: [poz[0] + o[0], poz[1] + o[1]],
            kat: pat.and_then(|a| a.liczba(3)).unwrap_or(0.0),
            rozmiar: pd.punkt("size").unwrap_or([0.5, 0.5]),
            warstwy: rozwin_warstwy(&warstwy, miedz),
            siec: siec(pd),
            otwor: pd.dziecko("drill").and_then(|d| d.liczba(1).or_else(|| d.liczba(2))),
            zaokr: pd.dziecko("roundrect_rratio").and_then(|r| r.liczba(1)).unwrap_or(0.0),
        });
    }
    c.korpus = korpus(w, &c);
    c
}

/// Obrys korpusu w ukladzie czesci: warstwa Fab, potem Courtyard, potem pady.
fn korpus(w: &Wezel, c: &Czesc) -> [f64; 4] {
    for warstwy in [["F.Fab", "B.Fab"], ["F.CrtYd", "B.CrtYd"]] {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for d in w.dzieci() {
            if !matches!(d.nazwa(), "fp_line" | "fp_rect" | "fp_poly" | "fp_circle" | "fp_arc") { continue; }
            if !d.wartosc("layer").map(|l| warstwy.contains(&l)).unwrap_or(false) { continue; }
            let mut pkt: Vec<[f64; 2]> = ["start", "end", "mid"].iter().filter_map(|n| d.punkt(n)).collect();
            if d.nazwa() == "fp_circle" {
                if let (Some(s), Some(e)) = (d.punkt("center"), d.punkt("end")) {
                    let r = ((e[0] - s[0]).powi(2) + (e[1] - s[1]).powi(2)).sqrt();
                    pkt = vec![[s[0] - r, s[1] - r], [s[0] + r, s[1] + r]];
                }
            }
            if let Some(pts) = d.dziecko("pts") {
                pkt.extend(pts.wszystkie("xy").filter_map(|x| Some([x.liczba(1)?, x.liczba(2)?])));
            }
            for q in pkt { b[0] = b[0].min(q[0]); b[1] = b[1].min(q[1]); b[2] = b[2].max(q[0]); b[3] = b[3].max(q[1]); }
        }
        if b[0] < b[2] && b[1] < b[3] { return b; }
    }
    // z padow (w ukladzie czesci)
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in &c.pady {
        let l = obroc([p.poz[0] - c.poz[0], p.poz[1] - c.poz[1]], -c.kat);
        let r = p.rozmiar[0].max(p.rozmiar[1]) / 2.0;
        b[0] = b[0].min(l[0] - r); b[1] = b[1].min(l[1] - r); b[2] = b[2].max(l[0] + r); b[3] = b[3].max(l[1] + r);
    }
    if b[0] < b[2] { b } else { [-0.5, -0.5, 0.5, 0.5] }
}

fn strefa(w: &Wezel, miedz: &[String], siec: &dyn Fn(&Wezel) -> String) -> Strefa {
    let mut warstwy: Vec<&str> = vec![];
    if let Some(l) = w.wartosc("layer") { warstwy.push(l); }
    if let Some(l) = w.dziecko("layers") { warstwy.extend(l.dzieci().iter().skip(1).filter_map(|x| x.tekst())); }
    let pts = |n: &Wezel| -> Vec<[f64; 2]> {
        n.dziecko("pts").map(|p| p.wszystkie("xy").filter_map(|x| Some([x.liczba(1)?, x.liczba(2)?])).collect()).unwrap_or_default()
    };
    Strefa {
        uuid: uuid(w),
        siec: siec(w),
        nazwa: w.wartosc("name").unwrap_or("").to_string(),
        warstwy: rozwin_warstwy(&warstwy, miedz),
        obrys: w.dziecko("polygon").map(pts).unwrap_or_default(),
        wypelnienia: w.wszystkie("filled_polygon").map(|f| (f.wartosc("layer").unwrap_or("").to_string(), pts(f))).collect(),
        zakaz: w.dziecko("keepout").is_some(),
        zakres: w.zakres(),
    }
}

/// Elementy Edge.Cuts jako lancuchy punktow (luki i okregi rozbite na odcinki).
fn ksztalt_krawedzi(w: &Wezel) -> Vec<Vec<[f64; 2]>> {
    match w.nazwa() {
        "gr_line" => vec![vec![w.punkt("start").unwrap_or_default(), w.punkt("end").unwrap_or_default()]],
        "gr_arc" => match (w.punkt("start"), w.punkt("mid"), w.punkt("end")) {
            (Some(a), Some(m), Some(b)) => vec![luk_punkty(a, m, b, 5.0)],
            _ => vec![],
        },
        "gr_rect" => {
            let (a, b) = (w.punkt("start").unwrap_or_default(), w.punkt("end").unwrap_or_default());
            vec![vec![a, [b[0], a[1]], b, [a[0], b[1]], a]]
        }
        "gr_circle" => {
            let (c, e) = (w.punkt("center").unwrap_or_default(), w.punkt("end").unwrap_or_default());
            let r = ((e[0] - c[0]).powi(2) + (e[1] - c[1]).powi(2)).sqrt();
            vec![(0..=72).map(|i| { let t = i as f64 * std::f64::consts::TAU / 72.0; [c[0] + r * t.cos(), c[1] + r * t.sin()] }).collect()]
        }
        "gr_poly" => {
            let mut v: Vec<[f64; 2]> = w.dziecko("pts").map(|p| p.wszystkie("xy").filter_map(|x| Some([x.liczba(1)?, x.liczba(2)?])).collect()).unwrap_or_default();
            if let Some(f) = v.first().copied() { v.push(f); }
            vec![v]
        }
        _ => vec![],
    }
}

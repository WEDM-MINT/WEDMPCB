//! Rozmieszczanie wielu czesci naraz (#58, 2026-12-14, wzor: Align / Distribute / Place Footprints w KiCadzie):
//! wyrownanie do krawedzi i srodka, rozstaw rowny, rzad / siatka z odstepem, przyciagniecie do siatki.
//! Tu tylko planowanie: wynik to `Vec<Zmiana::Czesc>`, ktory okno i agent (MCP) stosuja ta sama droga
//! (`praca::pliki::zmien`), wiec koncowki sciezek na padach ida za czescia (#10) jak przy zwyklym przesunieciu.
//!
//! Dlaczego po obwiedni padow, a nie po polozeniu (punkcie wstawienia) czesci: punkt wstawienia lezy raz w srodku,
//! raz przy nozce 1, wiec wyrownanie "do lewej" po punktach ustawialoby czesci krzywo; KiCad tez wyrownuje po obwiedni.
//! Obwiednia to miedz padow (pady po obrocie), a nie korpus - korpus z Fab/Courtyard bywa wiekszy o margines,
//! ktory dla ukladu miedzi nie ma znaczenia, a pady sa zawsze (korpus tylko jako zapas, gdy czesc nie ma padow).
use crate::edycja::Zmiana;
use crate::geometria::obroc;
use crate::plytka::{Czesc, Plytka};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wyrownanie { Lewo, Prawo, Gora, Dol, SrodekX, SrodekY }

impl Wyrownanie {
    /// Nazwy po polsku (MCP): lewo, prawo, gora, dol, srodek_x (wspolny x srodkow), srodek_y (wspolny y srodkow).
    pub fn z_nazwy(s: &str) -> Option<Self> {
        Some(match s.to_lowercase().as_str() {
            "lewo" => Self::Lewo, "prawo" => Self::Prawo, "gora" | "góra" => Self::Gora, "dol" | "dół" => Self::Dol,
            "srodek_x" | "środek_x" => Self::SrodekX, "srodek_y" | "środek_y" => Self::SrodekY,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Os { Poziomo, Pionowo }

impl Os {
    pub fn z_nazwy(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() { "poziomo" | "x" => Some(Self::Poziomo), "pionowo" | "y" => Some(Self::Pionowo), _ => None }
    }
}

/// Obwiednia czesci na plytce (x0, y0, x1, y1) po obwiedni padow z ich obrotem; bez padow - korpus przeniesiony na plytke.
pub fn obwiednia(c: &Czesc) -> [f64; 4] {
    let mut o = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for pd in &c.pady {
        let r = pd.kat.to_radians();
        let (hw, hh) = (pd.rozmiar[0] / 2.0, pd.rozmiar[1] / 2.0);
        let (ex, ey) = (hw * r.cos().abs() + hh * r.sin().abs(), hw * r.sin().abs() + hh * r.cos().abs());
        o = [o[0].min(pd.poz[0] - ex), o[1].min(pd.poz[1] - ey), o[2].max(pd.poz[0] + ex), o[3].max(pd.poz[1] + ey)];
    }
    if o[0] > o[2] {
        // korpus jest w ukladzie czesci; spod: odbicie lewo-prawo, potem obrot (jak w przeksztalc_czesc)
        let k = c.korpus;
        for (x, y) in [(k[0], k[1]), (k[2], k[1]), (k[0], k[3]), (k[2], k[3])] {
            let x = if c.spod { -x } else { x };
            let q = obroc([x, y], c.kat);
            let (px, py) = (c.poz[0] + q[0], c.poz[1] + q[1]);
            o = [o[0].min(px), o[1].min(py), o[2].max(px), o[3].max(py)];
        }
    }
    o
}

fn zbierz<'a>(p: &'a Plytka, oz: &[String], minimum: usize) -> Result<Vec<&'a Czesc>, String> {
    let mut v: Vec<&Czesc> = vec![];
    for o in oz {
        let c = p.czesc(o).ok_or_else(|| format!("nie ma części {o}"))?;
        if v.iter().any(|x| x.oznaczenie == c.oznaczenie) { continue; }
        v.push(c);
    }
    if v.len() < minimum { return Err(format!("trzeba co najmniej {minimum} części (podano {})", v.len())); }
    Ok(v)
}

fn r4(v: f64) -> f64 { (v * 1e4).round() / 1e4 }

/// Zmiany przesuwajace czesci o `d[i]`; zerowe pomijane. Zablokowana czesc z niezerowym ruchem = blad (jak przy przesun).
fn ruchy(v: &[&Czesc], d: &[[f64; 2]]) -> Result<Vec<Zmiana>, String> {
    let mut z = vec![];
    for (c, d) in v.iter().zip(d) {
        if d[0].abs() < 5e-5 && d[1].abs() < 5e-5 { continue; }
        if c.zablokowana { return Err(format!("{} jest zablokowana w KiCadzie (locked) - najpierw odblokuj", c.oznaczenie)); }
        z.push(Zmiana::Czesc { oznaczenie: c.oznaczenie.clone(), x: Some(r4(c.poz[0] + d[0])), y: Some(r4(c.poz[1] + d[1])), kat: None, spod: None });
    }
    Ok(z)
}

/// Wyrownanie do wspolnej krawedzi (lewo = skrajnie lewa krawedz zaznaczenia itd.) albo wspolnego srodka
/// (srodek calego zaznaczenia). Ruch tylko wzdluz jednej osi.
pub fn wyrownaj(p: &Plytka, oz: &[String], jak: Wyrownanie) -> Result<Vec<Zmiana>, String> {
    let v = zbierz(p, oz, 2)?;
    let ob: Vec<[f64; 4]> = v.iter().map(|c| obwiednia(c)).collect();
    let min = |i: usize| ob.iter().map(|b| b[i]).fold(f64::MAX, f64::min);
    let max = |i: usize| ob.iter().map(|b| b[i]).fold(f64::MIN, f64::max);
    let d: Vec<[f64; 2]> = ob.iter().map(|b| match jak {
        Wyrownanie::Lewo => [min(0) - b[0], 0.0],
        Wyrownanie::Prawo => [max(2) - b[2], 0.0],
        Wyrownanie::Gora => [0.0, min(1) - b[1]],
        Wyrownanie::Dol => [0.0, max(3) - b[3]],
        Wyrownanie::SrodekX => [(min(0) + max(2)) / 2.0 - (b[0] + b[2]) / 2.0, 0.0],
        Wyrownanie::SrodekY => [0.0, (min(1) + max(3)) / 2.0 - (b[1] + b[3]) / 2.0],
    }).collect();
    ruchy(&v, &d)
}

/// Rozstaw rowny wzdluz osi; dwie skrajne czesci (wg polozenia srodka) zostaja. `po_srodkach` = rowne odstepy
/// miedzy srodkami; inaczej rowne szpary miedzy obwiedniami (domyslnie jak "Distribute" w KiCadzie - rozne wielkosci
/// czesci daja wtedy rowne wolne miejsce, a nie rowne rozstawy srodkow).
pub fn rozstaw_rowno(p: &Plytka, oz: &[String], os: Os, po_srodkach: bool) -> Result<Vec<Zmiana>, String> {
    let v = zbierz(p, oz, 3)?;
    let (i0, i1) = if os == Os::Poziomo { (0, 2) } else { (1, 3) };
    let mut idx: Vec<usize> = (0..v.len()).collect();
    let ob: Vec<[f64; 4]> = v.iter().map(|c| obwiednia(c)).collect();
    let sr = |i: usize| (ob[i][i0] + ob[i][i1]) / 2.0;
    idx.sort_by(|a, b| sr(*a).partial_cmp(&sr(*b)).unwrap());
    let mut d = vec![[0.0; 2]; v.len()];
    let n = idx.len();
    let o = if os == Os::Poziomo { 0 } else { 1 };
    if po_srodkach {
        let (a, b) = (sr(idx[0]), sr(idx[n - 1]));
        for (k, &i) in idx.iter().enumerate() { d[i][o] = a + (b - a) * k as f64 / (n - 1) as f64 - sr(i); }
    } else {
        let (pierwszy, ostatni) = (ob[idx[0]], ob[idx[n - 1]]);
        let szer: f64 = idx.iter().map(|&i| ob[i][i1] - ob[i][i0]).sum();
        // wolne miejsce miedzy lewa krawedzia pierwszej a prawa ostatniej, bez szerokosci czesci
        let szpara = (ostatni[i1] - pierwszy[i0] - szer) / (n - 1) as f64;
        let mut x = pierwszy[i0];
        for &i in &idx {
            d[i][o] = x - ob[i][i0];
            x += ob[i][i1] - ob[i][i0] + szpara;
        }
    }
    ruchy(&v, &d)
}

/// Uklada czesci w kolejnosci podanej listy w siatce o `kolumny` kolumnach (rzad = kolumny rowne liczbie czesci).
/// Pierwsza czesc zostaje na miejscu - jej lewy gorny rog obwiedni to poczatek siatki. Odstepy to wolne miejsce
/// MIEDZY obwiedniami (nie rozstaw srodkow), bo przy roznych czesciach tylko tak wiadomo, ze sie nie zetkna;
/// szerokosc kolumny i wysokosc wiersza = najwieksza obwiednia w nich, czesc stoi w swojej komorce lewym gornym rogiem.
pub fn uloz_siatka(p: &Plytka, oz: &[String], kolumny: usize, odstep_x: f64, odstep_y: f64) -> Result<Vec<Zmiana>, String> {
    let v = zbierz(p, oz, 2)?;
    if kolumny == 0 { return Err("kolumny musi być większe od 0".into()); }
    if odstep_x < 0.0 || odstep_y < 0.0 { return Err("odstępy nie mogą być ujemne".into()); }
    let kol = kolumny.min(v.len());
    let ob: Vec<[f64; 4]> = v.iter().map(|c| obwiednia(c)).collect();
    let wiersze = v.len().div_ceil(kol);
    let mut szer = vec![0.0f64; kol];
    let mut wys = vec![0.0f64; wiersze];
    for (i, b) in ob.iter().enumerate() {
        szer[i % kol] = szer[i % kol].max(b[2] - b[0]);
        wys[i / kol] = wys[i / kol].max(b[3] - b[1]);
    }
    let (x0, y0) = (ob[0][0], ob[0][1]);
    let mut d = vec![];
    for (i, b) in ob.iter().enumerate() {
        let x = x0 + szer[..i % kol].iter().map(|s| s + odstep_x).sum::<f64>();
        let y = y0 + wys[..i / kol].iter().map(|s| s + odstep_y).sum::<f64>();
        d.push([x - b[0], y - b[1]]);
    }
    ruchy(&v, &d)
}

/// Przyciaga punkt wstawienia kazdej czesci do siatki `siatka` mm (jak przeciaganie w oknie). Uwaga: psuje wczesniejsze
/// wyrownanie krawedzi, jesli obwiednie nie leza na siatce - uzywac osobno.
pub fn do_siatki(p: &Plytka, oz: &[String], siatka: f64) -> Result<Vec<Zmiana>, String> {
    if siatka <= 0.0 { return Err("siatka musi być większa od 0".into()); }
    let v = zbierz(p, oz, 1)?;
    let d: Vec<[f64; 2]> = v.iter().map(|c| [(c.poz[0] / siatka).round() * siatka - c.poz[0], (c.poz[1] / siatka).round() * siatka - c.poz[1]]).collect();
    ruchy(&v, &d)
}

//! Opisy ze schematu: lista polaczen KiCada w XML (`.net.xml`, "kicadxml").
//! Plik plytki nie ma nazw nozek ani opisow czesci (2026-12-14, #9), wiec okno bierze je stad:
//! co to za czesc (opis, symbol, arkusz schematu, LCSC) i jak nazywa sie kazda nozka (ANT, VDDA3, GPIO5...).
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpisCzesci {
    pub wartosc: String,
    /// opis z symbolu albo z pola "Description" czesci
    pub opis: String,
    /// symbol w bibliotece, np. "Device:C"
    pub symbol: String,
    /// arkusz schematu, np. "zasilanie"
    pub arkusz: String,
    pub lcsc: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nozka {
    pub nazwa: String,
    /// passive, input, output, power_in...
    pub typ: String,
}

fn dziecko<'a, 'i>(n: roxmltree::Node<'a, 'i>, nazwa: &str) -> Option<roxmltree::Node<'a, 'i>> {
    n.children().find(|c| c.tag_name().name() == nazwa)
}
fn tekst(n: roxmltree::Node, nazwa: &str) -> String { dziecko(n, nazwa).and_then(|c| c.text()).unwrap_or("").trim().to_string() }

#[derive(Clone, Debug, Default)]
pub struct Schemat {
    pub czesci: HashMap<String, OpisCzesci>,
    /// (oznaczenie, numer nozki) -> nazwa i typ
    pub nozki: HashMap<(String, String), Nozka>,
}

impl Schemat {
    pub fn z_xml(t: &str) -> Result<Schemat, String> {
        let d = roxmltree::Document::parse(t).map_err(|e| format!("lista połączeń: {e}"))?;
        let k = d.root_element();
        if k.tag_name().name() != "export" { return Err("to nie jest lista połączeń KiCada (kicadxml)".into()); }
        // nozki symboli z bibliotek: (biblioteka, symbol) -> numer -> nozka
        let mut symbole: HashMap<(String, String), (String, HashMap<String, Nozka>)> = HashMap::new();
        if let Some(lp) = dziecko(k, "libparts") {
            for p in lp.children().filter(|c| c.tag_name().name() == "libpart") {
                let mut n = HashMap::new();
                if let Some(pins) = dziecko(p, "pins") {
                    for q in pins.children().filter(|c| c.tag_name().name() == "pin") {
                        n.insert(q.attribute("num").unwrap_or("").to_string(), Nozka { nazwa: q.attribute("name").unwrap_or("").to_string(), typ: q.attribute("type").unwrap_or("").to_string() });
                    }
                }
                symbole.insert((p.attribute("lib").unwrap_or("").into(), p.attribute("part").unwrap_or("").into()), (tekst(p, "description"), n));
            }
        }
        let mut s = Schemat::default();
        if let Some(cs) = dziecko(k, "components") {
            for c in cs.children().filter(|c| c.tag_name().name() == "comp") {
                let oz = c.attribute("ref").unwrap_or("").to_string();
                let zr = dziecko(c, "libsource");
                let (lib, part) = (zr.and_then(|z| z.attribute("lib")).unwrap_or(""), zr.and_then(|z| z.attribute("part")).unwrap_or(""));
                let wlasc = |nazwa: &str| c.children().find(|x| x.tag_name().name() == "property" && x.attribute("name") == Some(nazwa)).and_then(|x| x.attribute("value")).unwrap_or("").to_string();
                let sym = symbole.get(&(lib.to_string(), part.to_string()));
                // opis czesci ma pierwszenstwo (np. "PMU: ladowanie..."), potem opis symbolu ("Unpolarized capacitor")
                let mut opis = tekst(c, "description");
                if opis.is_empty() { opis = zr.and_then(|z| z.attribute("description")).unwrap_or("").to_string(); }
                if opis.is_empty() { opis = sym.map(|x| x.0.clone()).unwrap_or_default(); }
                let mut lcsc = wlasc("LCSC");
                if lcsc.is_empty() { lcsc = wlasc("LCSC Part"); }
                if let Some((_, n)) = sym {
                    for (nr, x) in n { s.nozki.insert((oz.clone(), nr.clone()), x.clone()); }
                }
                s.czesci.insert(oz, OpisCzesci {
                    wartosc: tekst(c, "value"), opis, symbol: if lib.is_empty() { part.to_string() } else { format!("{lib}:{part}") },
                    arkusz: wlasc("Sheetname"), lcsc,
                });
            }
        }
        // nozki bez symbolu w libparts: nazwa z sieci (KiCad dopisuje "_2" przy powtorzonych nazwach, wiec tylko jako zapas)
        if let Some(ns) = dziecko(k, "nets") {
            for n in ns.children().filter(|c| c.tag_name().name() == "net") {
                for q in n.children().filter(|c| c.tag_name().name() == "node") {
                    let klucz = (q.attribute("ref").unwrap_or("").to_string(), q.attribute("pin").unwrap_or("").to_string());
                    let e = s.nozki.entry(klucz).or_default();
                    if e.nazwa.is_empty() { e.nazwa = q.attribute("pinfunction").unwrap_or("").to_string(); }
                    if e.typ.is_empty() { e.typ = q.attribute("pintype").unwrap_or("").to_string(); }
                }
            }
        }
        Ok(s)
    }

    pub fn nozka(&self, oz: &str, nr: &str) -> Option<&Nozka> { self.nozki.get(&(oz.to_string(), nr.to_string())) }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn zly_plik() {
        assert!(Schemat::z_xml("<a/>").is_err());
        assert!(Schemat::z_xml("nie xml").is_err());
    }
}

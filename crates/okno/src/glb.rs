//! Modele 3D czesci z pliku GLB, ktory robi KiCad (`kicad-cli pcb export glb --no-board-body`).
//! Kazda czesc to wezel nazwany oznaczeniem (C56, U3...). Wierzcholki przeliczamy na uklad okna:
//! mm, x w prawo, y w gore ekranu (= -y KiCada), z w gore od srodka grubosci plytki.
//! GLB: metry, os Y w gore, Z = y KiCada, spod plytki na Y = 0.
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Model {
    /// trojkaty: (punkt, normalna, kolor rgba)
    pub wierz: Vec<([f32; 3], [f32; 3], [u8; 4])>,
}

type M4 = [[f64; 4]; 4];

fn mnoz(a: &M4, b: &M4) -> M4 {
    let mut o = [[0.0; 4]; 4];
    for i in 0..4 { for j in 0..4 { for k in 0..4 { o[i][j] += a[i][k] * b[k][j]; } } }
    o
}
fn jednostkowa() -> M4 { [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]] }

fn macierz_wezla(n: &serde_json::Value) -> M4 {
    if let Some(m) = n["matrix"].as_array() {
        let v: Vec<f64> = m.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect();
        if v.len() == 16 {
            let mut o = [[0.0; 4]; 4];
            for c in 0..4 { for r in 0..4 { o[r][c] = v[c * 4 + r]; } }
            return o;
        }
    }
    let t: Vec<f64> = n["translation"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or(vec![0.0; 3]);
    let q: Vec<f64> = n["rotation"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or(vec![0.0, 0.0, 0.0, 1.0]);
    let s: Vec<f64> = n["scale"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(1.0)).collect()).unwrap_or(vec![1.0; 3]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut o = jednostkowa();
    for i in 0..3 { for j in 0..3 { o[i][j] = r[i][j] * s[j]; } o[i][3] = t[i]; }
    o
}

struct Plik<'a> { j: serde_json::Value, bin: &'a [u8] }

impl<'a> Plik<'a> {
    /// Dane akcesora jako liczby f64 (po `n` skladowych).
    fn akcesor(&self, i: usize) -> Option<(Vec<f64>, usize)> {
        let a = &self.j["accessors"][i];
        let bv = &self.j["bufferViews"][a["bufferView"].as_u64()? as usize];
        let poczatek = bv["byteOffset"].as_u64().unwrap_or(0) as usize + a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let ile = a["count"].as_u64()? as usize;
        let n = match a["type"].as_str()? { "SCALAR" => 1, "VEC2" => 2, "VEC3" => 3, "VEC4" => 4, _ => return None };
        let typ = a["componentType"].as_u64()?;
        let rozm = match typ { 5120 | 5121 => 1, 5122 | 5123 => 2, 5125 | 5126 => 4, _ => return None };
        let krok = bv["byteStride"].as_u64().map(|x| x as usize).unwrap_or(n * rozm);
        let mut o = Vec::with_capacity(ile * n);
        for k in 0..ile {
            for c in 0..n {
                let p = poczatek + k * krok + c * rozm;
                let b = self.bin.get(p..p + rozm)?;
                o.push(match typ {
                    5126 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                    5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                    5123 => u16::from_le_bytes([b[0], b[1]]) as f64,
                    5122 => i16::from_le_bytes([b[0], b[1]]) as f64,
                    5121 => b[0] as f64,
                    _ => b[0] as i8 as f64,
                });
            }
        }
        Some((o, n))
    }

    fn siatka(&self, m: usize, mac: &M4, wy: &mut Model, grubosc: f64) {
        let mesh = &self.j["meshes"][m];
        for pr in mesh["primitives"].as_array().cloned().unwrap_or_default() {
            if pr["mode"].as_u64().unwrap_or(4) != 4 { continue; }
            let poz = match pr["attributes"]["POSITION"].as_u64().and_then(|i| self.akcesor(i as usize)) { Some(x) => x.0, None => continue };
            let nrm = pr["attributes"]["NORMAL"].as_u64().and_then(|i| self.akcesor(i as usize)).map(|x| x.0);
            let ind: Vec<usize> = match pr["indices"].as_u64().and_then(|i| self.akcesor(i as usize)) {
                Some((v, _)) => v.into_iter().map(|x| x as usize).collect(),
                None => (0..poz.len() / 3).collect(),
            };
            let kol = match pr["material"].as_u64() {
                Some(mi) => {
                    let mat = &self.j["materials"][mi as usize];
                    let c: Vec<f64> = mat["pbrMetallicRoughness"]["baseColorFactor"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(1.0)).collect()).unwrap_or(vec![0.6, 0.6, 0.6, 1.0]);
                    // KiCad podaje kolory liniowe - do sRGB, inaczej czesci sa za ciemne
                    let s = |x: f64| (x.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
                    [s(c[0]), s(c[1]), s(c[2]), (c.get(3).copied().unwrap_or(1.0) * 255.0) as u8]
                }
                None => [160, 160, 160, 255],
            };
            let do_okna = |p: [f64; 3]| -> [f32; 3] {
                let x = mac[0][0] * p[0] + mac[0][1] * p[1] + mac[0][2] * p[2] + mac[0][3];
                let y = mac[1][0] * p[0] + mac[1][1] * p[1] + mac[1][2] * p[2] + mac[1][3];
                let z = mac[2][0] * p[0] + mac[2][1] * p[1] + mac[2][2] * p[2] + mac[2][3];
                [(x * 1000.0) as f32, (-z * 1000.0) as f32, (y * 1000.0 - grubosc / 2.0) as f32]
            };
            let nrm_do_okna = |n: [f64; 3]| -> [f32; 3] {
                let x = mac[0][0] * n[0] + mac[0][1] * n[1] + mac[0][2] * n[2];
                let y = mac[1][0] * n[0] + mac[1][1] * n[1] + mac[1][2] * n[2];
                let z = mac[2][0] * n[0] + mac[2][1] * n[1] + mac[2][2] * n[2];
                let l = (x * x + y * y + z * z).sqrt().max(1e-12);
                [(x / l) as f32, (-z / l) as f32, (y / l) as f32]
            };
            for t in ind.chunks(3) {
                if t.len() < 3 { break; }
                let p: Vec<[f64; 3]> = t.iter().map(|&i| [poz[i * 3], poz[i * 3 + 1], poz[i * 3 + 2]]).collect();
                let pw: Vec<[f32; 3]> = p.iter().map(|q| do_okna(*q)).collect();
                // normalna sciany, gdy plik jej nie ma
                let ns = {
                    let (a, b, c) = (pw[0], pw[1], pw[2]);
                    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
                    [n[0] / l, n[1] / l, n[2] / l]
                };
                for (k, &i) in t.iter().enumerate() {
                    let n = match &nrm { Some(n) if n.len() >= i * 3 + 3 => nrm_do_okna([n[i * 3], n[i * 3 + 1], n[i * 3 + 2]]), _ => ns };
                    wy.wierz.push((pw[k], n, kol));
                }
            }
        }
    }

    fn wezel(&self, i: usize, rodzic: &M4, wy: &mut Model, grubosc: f64) {
        let n = &self.j["nodes"][i];
        let m = mnoz(rodzic, &macierz_wezla(n));
        if let Some(mi) = n["mesh"].as_u64() { self.siatka(mi as usize, &m, wy, grubosc); }
        for c in n["children"].as_array().cloned().unwrap_or_default() {
            if let Some(c) = c.as_u64() { self.wezel(c as usize, &m, wy, grubosc); }
        }
    }
}

/// Wczytuje modele: oznaczenie czesci -> trojkaty w ukladzie okna (tak, jak lezala czesc w chwili eksportu).
pub fn wczytaj(sciezka: &Path, grubosc: f64) -> Result<HashMap<String, Model>, String> {
    let d = std::fs::read(sciezka).map_err(|e| format!("{}: {e}", sciezka.display()))?;
    if d.len() < 20 || &d[0..4] != b"glTF" { return Err("to nie jest plik GLB".into()); }
    let dl = u32::from_le_bytes([d[12], d[13], d[14], d[15]]) as usize;
    let j: serde_json::Value = serde_json::from_slice(&d[20..20 + dl]).map_err(|e| format!("GLB: {e}"))?;
    let bin_od = 20 + dl;
    let bin: &[u8] = if d.len() > bin_od + 8 { &d[bin_od + 8..] } else { &[] };
    let plik = Plik { j, bin };
    let mut wynik: HashMap<String, Model> = HashMap::new();
    // wezly nazwane oznaczeniem czesci; idziemy od korzeni sceny, zeby zlozyc macierze rodzicow
    fn szukaj(p: &Plik, i: usize, rodzic: &M4, wynik: &mut HashMap<String, Model>, g: f64) {
        let n = &p.j["nodes"][i];
        let m = mnoz(rodzic, &macierz_wezla(n));
        let nazwa = n["name"].as_str().unwrap_or("");
        if !nazwa.is_empty() && !nazwa.starts_with("=>") && n["mesh"].is_null() {
            let mut model = Model::default();
            for c in n["children"].as_array().cloned().unwrap_or_default() {
                if let Some(c) = c.as_u64() { p.wezel(c as usize, &m, &mut model, g); }
            }
            wynik.entry(nazwa.to_string()).or_default().wierz.extend(model.wierz);
            return;
        }
        for c in n["children"].as_array().cloned().unwrap_or_default() {
            if let Some(c) = c.as_u64() { szukaj(p, c as usize, &m, wynik, g); }
        }
    }
    let sc = plik.j["scene"].as_u64().unwrap_or(0) as usize;
    let korzenie: Vec<usize> = plik.j["scenes"][sc]["nodes"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as usize)).collect()).unwrap_or_default();
    for k in korzenie { szukaj(&plik, k, &jednostkowa(), &mut wynik, grubosc); }
    Ok(wynik)
}

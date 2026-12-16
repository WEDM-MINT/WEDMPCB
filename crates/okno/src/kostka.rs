//! Kostka widoku (ViewCube) w prawym gornym rogu, jak w programach CAD:
//! sciana = widok prostopadly, krawedz = widok miedzy dwiema scianami, naroznik = widok izometryczny z naroznika,
//! przeciagniecie po kostce = obrot, strzalki przy widoku na sciane = obrot o 90 stopni, domek = widok poczatkowy.
use crate::kamera::Kamera;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};

pub enum Akcja {
    /// Kierunek od celu do oka (suma normalnych scian), skladowe -1/0/1.
    Widok([i8; 3]),
    Obrot(Vec2),
    Strzalka(Kierunek),
    Dom,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kierunek { Lewo, Prawo, Gora, Dol }

const S: f32 = 34.0; // polowa boku kostki w pikselach
const PAS: f32 = 0.62;
/// rozmiar czcionki, w ktorej uklada sie napisy scian przed przeniesieniem na sciane (wieksza = ostrzejsze litery)
const ROZMIAR_NAPISU: f32 = 22.0; // granica srodka sciany (reszta to pasy krawedzi i narozniki)

use crate::wektor::dot;

fn w_wielokacie(p: Pos2, w: &[Pos2]) -> bool {
    let mut znak = 0.0f32;
    for i in 0..w.len() {
        let (a, b) = (w[i], w[(i + 1) % w.len()]);
        let c = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        if c.abs() < 1e-6 { continue; }
        if znak == 0.0 { znak = c.signum(); } else if c.signum() != znak { return false; }
    }
    true
}

struct Sciana {
    n: [f64; 3],
    a: [f64; 3], // os w prawo na etykiecie
    b: [f64; 3], // os w gore na etykiecie
    nazwa: &'static str,
}

fn sciany() -> [Sciana; 6] {
    [
        Sciana { n: [0., -1., 0.], a: [1., 0., 0.], b: [0., 0., 1.], nazwa: "PRZÓD" },
        Sciana { n: [0., 1., 0.], a: [-1., 0., 0.], b: [0., 0., 1.], nazwa: "TYŁ" },
        Sciana { n: [-1., 0., 0.], a: [0., -1., 0.], b: [0., 0., 1.], nazwa: "LEWO" },
        Sciana { n: [1., 0., 0.], a: [0., 1., 0.], b: [0., 0., 1.], nazwa: "PRAWO" },
        Sciana { n: [0., 0., 1.], a: [1., 0., 0.], b: [0., 1., 0.], nazwa: "GÓRA" },
        Sciana { n: [0., 0., -1.], a: [1., 0., 0.], b: [0., -1., 0.], nazwa: "DÓŁ" },
    ]
}

/// Osie X, Y, Z z naroznika (-1,-1,-1) wzdluz krawedzi. Krawedz osi jest widoczna, gdy widac ktoras z dwoch
/// scian, ktore ja tworza (np. os Y: lewa -X i dolna -Z). `widoczne` - ktore osie rysowac w tym przebiegu.
fn rysuj_osie(painter: &egui::Painter, rzut: &dyn Fn([f64; 3]) -> Pos2, oko: [f64; 3], widoczne: bool) {
    let o = rzut([-1.0, -1.0, -1.0]);
    for (i, (kol, nazwa)) in [(Color32::from_rgb(240, 90, 90), "X"), (Color32::from_rgb(110, 220, 110), "Y"), (Color32::from_rgb(110, 150, 255), "Z")].into_iter().enumerate() {
        let widac = (0..3).filter(|&j| j != i).any(|j| -oko[j] > 1e-3);
        if widac != widoczne { continue; }
        let mut kon = [-1.0; 3];
        kon[i] = 1.6;
        let k = rzut(kon);
        painter.line_segment([o, k], Stroke::new(2.0f32, kol));
        let d = (k - o).normalized();
        painter.text(k + d * 7.0, egui::Align2::CENTER_CENTER, nazwa, FontId::proportional(12.0), kol);
    }
}

/// Rysuje kostke w rogu `rect` i zwraca akcje uzytkownika.
pub fn kostka(ui: &mut egui::Ui, rect: Rect, k: &Kamera) -> Option<Akcja> {
    let srodek = Pos2::new(rect.right() - 80.0, rect.top() + 78.0);
    let obszar = Rect::from_center_size(srodek, Vec2::splat(150.0));
    let resp = ui.interact(obszar, ui.id().with("kostka"), Sense::click_and_drag());
    let mysz = resp.hover_pos();
    let (r, u, f) = k.baza();
    let oko = [-f[0], -f[1], -f[2]];
    let rzut = |v: [f64; 3]| srodek + Vec2::new(dot(v, r) as f32, -dot(v, u) as f32) * S;
    let painter = ui.painter_at(obszar);

    // podzial widocznych scian na 9 pol: (wielokat, kierunek)
    let t = [-1.0, -PAS as f64, PAS as f64, 1.0];
    let mut pola: Vec<(Vec<Pos2>, [i8; 3], f64)> = vec![];
    for s in sciany().iter() {
        let jasn = dot(s.n, oko);
        if jasn <= 1e-3 { continue; }
        for i in 0..3 {
            for j in 0..3 {
                let p = |x: f64, y: f64| rzut([s.n[0] + x * s.a[0] + y * s.b[0], s.n[1] + x * s.a[1] + y * s.b[1], s.n[2] + x * s.a[2] + y * s.b[2]]);
                let w = vec![p(t[i], t[j]), p(t[i + 1], t[j]), p(t[i + 1], t[j + 1]), p(t[i], t[j + 1])];
                let (di, dj) = (i as f64 - 1.0, j as f64 - 1.0);
                let kier = [0, 1, 2].map(|q| (s.n[q] + di * s.a[q] + dj * s.b[q]).round() as i8);
                pola.push((w, kier, jasn));
            }
        }
    }
    let pod_mysza = mysz.and_then(|m| pola.iter().find(|(w, _, _)| w_wielokacie(m, w)).map(|p| p.1));

    // strzalki, gdy patrzymy prosto na sciane
    let na_sciane = (0..3).any(|q| oko[q].abs() > 0.999);
    let mut strzalki: Vec<(Vec<Pos2>, Kierunek)> = vec![];
    if na_sciane {
        let d = S * 1.62;
        for (kier, v) in [(Kierunek::Gora, Vec2::new(0.0, -1.0)), (Kierunek::Dol, Vec2::new(0.0, 1.0)), (Kierunek::Lewo, Vec2::new(-1.0, 0.0)), (Kierunek::Prawo, Vec2::new(1.0, 0.0))] {
            let c = srodek + v * d;
            let bok = Vec2::new(-v.y, v.x);
            strzalki.push((vec![c + v * 7.0, c - v * 4.0 + bok * 8.0, c - v * 4.0 - bok * 8.0], kier));
        }
    }
    let strzalka_pod = mysz.and_then(|m| strzalki.iter().find(|(w, _)| w_wielokacie(m, w)).map(|s| s.1));
    let dom = Rect::from_center_size(Pos2::new(srodek.x - S * 1.75, srodek.y - S * 1.75), Vec2::splat(18.0));
    let dom_pod = mysz.map(|m| dom.contains(m)).unwrap_or(false);

    // osie zasloniete kostka rysowane przed scianami - prześwituja przez polprzezroczysta kostke
    rysuj_osie(&painter, &rzut, oko, false);
    // rysowanie scian
    let podsw = Color32::from_rgba_unmultiplied(96, 156, 235, 200);
    for (w, kier, jasn) in &pola {
        let kol = if Some(*kier) == pod_mysza {
            podsw
        } else {
            let l = (150.0 + 70.0 * *jasn) as u8;
            Color32::from_rgba_unmultiplied(l, l, (l as f32 * 1.04).min(255.0) as u8, 140)
        };
        // (#62, 2026-12-16) sciana widziana z boku ma bardzo ostre rogi, a egui wygladza wielokat przedluzajac rogi -
        // przy przejsciu przez plaszczyzne strzelala dluga kreska. Waskie pola rysujemy zwyklymi trojkatami.
        if *jasn > 0.2 { painter.add(Shape::convex_polygon(w.clone(), kol, Stroke::NONE)); } else {
            let mut m = egui::Mesh::default();
            for q in w { m.colored_vertex(*q, kol); }
            m.add_triangle(0, 1, 2);
            m.add_triangle(0, 2, 3);
            painter.add(Shape::mesh(m));
        }
    }
    // obrys scian i etykiety; wspolna skala napisow: najdluzszy zajmuje 66% szerokosci sciany
    let szer_maks = sciany().iter().map(|s| painter.layout_no_wrap(s.nazwa.to_string(), FontId::proportional(ROZMIAR_NAPISU), Color32::WHITE).size().x).fold(1.0f32, f32::max);
    let skala = 1.32 / szer_maks;
    let (tex, dyski) = ui.ctx().fonts(|f| (f.font_image_size(), f.texture_atlas().lock().prepared_discs()));
    let mut tess = egui::epaint::Tessellator::new(ui.ctx().pixels_per_point(), Default::default(), tex, dyski);
    for s in sciany().iter() {
        let jasn = dot(s.n, oko);
        if jasn <= 1e-3 { continue; }
        let p = |x: f64, y: f64| rzut([s.n[0] + x * s.a[0] + y * s.b[0], s.n[1] + x * s.a[1] + y * s.b[1], s.n[2] + x * s.a[2] + y * s.b[2]]);
        // #62: cztery osobne odcinki zamiast zamknietej linii (ta sama przyczyna: przedluzane ostre rogi)
        let rogi = [p(-1., -1.), p(1., -1.), p(1., 1.), p(-1., 1.)];
        for i in 0..4 { painter.line_segment([rogi[i], rogi[(i + 1) % 4]], Stroke::new(1.0f32, Color32::from_rgb(60, 64, 74))); }
        if jasn > 0.2 {
            // napis jak naklejka na scianie (jak w Tinkercadzie): litery jako siatka trojkatow, kazdy wierzcholek
            // przeniesiony z ukladu napisu na plaszczyzne sciany - pochyla sie i skraca razem ze sciana
            let kol = Color32::from_rgba_unmultiplied(30, 34, 44, (255.0 * ((jasn - 0.2) / 0.3).min(1.0)) as u8);
            let galley = painter.layout_no_wrap(s.nazwa.to_string(), FontId::proportional(ROZMIAR_NAPISU), kol);
            let sz = galley.size();
            let mut mesh = egui::Mesh::default();
            tess.tessellate_text(&egui::epaint::TextShape::new(Pos2::ZERO, galley, kol), &mut mesh);
            for v in &mut mesh.vertices {
                let (x, y) = ((v.pos.x - sz.x / 2.0) * skala, -(v.pos.y - sz.y / 2.0) * skala);
                v.pos = p(x as f64, y as f64);
            }
            painter.add(Shape::mesh(mesh));
        }
    }
    // osie widoczne (na krawedzi przy widocznej scianie) na wierzchu
    rysuj_osie(&painter, &rzut, oko, true);
    for (w, kier) in &strzalki {
        let kol = if Some(*kier) == strzalka_pod { podsw } else { Color32::from_rgb(170, 176, 190) };
        painter.add(Shape::convex_polygon(w.clone(), kol, Stroke::NONE));
    }
    // domek
    let kd = if dom_pod { podsw } else { Color32::from_rgb(170, 176, 190) };
    let (c, h) = (dom.center(), 7.0);
    painter.add(Shape::convex_polygon(vec![c + Vec2::new(0.0, -h), c + Vec2::new(h + 1.0, 0.0), c + Vec2::new(-h - 1.0, 0.0)], kd, Stroke::NONE));
    painter.rect_filled(Rect::from_min_max(c + Vec2::new(-h + 2.0, 0.0), c + Vec2::new(h - 2.0, h)), 0.0, kd);

    if resp.dragged_by(egui::PointerButton::Primary) {
        return Some(Akcja::Obrot(resp.drag_delta()));
    }
    if resp.clicked() {
        if dom_pod { return Some(Akcja::Dom); }
        if let Some(s) = strzalka_pod { return Some(Akcja::Strzalka(s)); }
        if let Some(k) = pod_mysza { return Some(Akcja::Widok(k)); }
    }
    None
}

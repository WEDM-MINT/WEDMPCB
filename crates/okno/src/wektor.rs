//! Rachunek na wektorach 3D (f64) dla kamery, kostki, manipulatora i wskazywania. Siatka GPU ma swoje (f32) w `siatka.rs`.
pub type V3 = [f64; 3];

pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
/// Wektor jednostkowy (zerowy -> +Z).
pub fn nrm(a: V3) -> V3 { let l = dot(a, a).sqrt(); if l > 0.0 { [a[0] / l, a[1] / l, a[2] / l] } else { [0., 0., 1.] } }
/// Obrot wektora wokol osi jednostkowej o kat (wzor Rodriguesa).
pub fn obroc_wokol(v: V3, os: V3, kat: f64) -> V3 {
    let (s, c) = kat.sin_cos();
    let d = os[0] * v[0] + os[1] * v[1] + os[2] * v[2];
    let x = [os[1] * v[2] - os[2] * v[1], os[2] * v[0] - os[0] * v[2], os[0] * v[1] - os[1] * v[0]];
    [0, 1, 2].map(|i| v[i] * c + x[i] * s + os[i] * d * (1.0 - c))
}

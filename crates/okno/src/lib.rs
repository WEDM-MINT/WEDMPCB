//! Okno WEDMPCB (egui + OpenGL): widok 3D plytki, zaznaczanie, przesuwanie czesci, rysowanie sciezek,
//! notatki do poprawy, DRC, rozmowa z agentem. Kamera, kostka i manipulator przeniesione z WEDMCAD.
mod gl;
pub mod glb;
pub mod grupy;
pub mod nadruki;
mod kamera;
mod kostka;
mod manipulator;
mod manipulator_ruch;
mod okno;
pub mod scena;
mod wektor;
pub mod wskazywanie;
pub mod wygaszanie;
pub mod wygody;

pub use okno::{uruchom, Opcje};

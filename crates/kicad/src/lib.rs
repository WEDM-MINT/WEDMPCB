//! Plik plytki KiCad (`.kicad_pcb`): bezstratny odczyt (`sexpr`), plytka jako dane (`plytka`), zmiany w tekscie (`edycja`),
//! polaczenia elektryczne i brakujace polaczenia (`polaczenia`), geometria 2D (`geometria`),
//! opisy czesci i nozek z listy polaczen schematu (`schemat`), masa i zasilanie po nazwie sieci (`sieci`).
pub mod edycja;
pub mod edytuj;
pub mod geometria;
pub mod kolizje;
pub mod obrys;
pub mod plytka;
pub mod polaczenia;
pub mod roznice;
pub mod rozstaw;
pub mod schemat;
pub mod sciezki;
pub mod sexpr;
pub mod sieci;

pub use edycja::{zastosuj, Zmiana};
pub use plytka::{Czesc, Pad, Plytka, Przelotka, Sciezka, Strefa};

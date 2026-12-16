# WEDMPCB - budowa programu i zasady rozbudowy

WEDMPCB to dodatek do KiCada: układanie części i łączenie ich ścieżkami na płytce w widoku 3D, razem z agentem AI.
Gerbery, BOM, schemat i biblioteki zostają w KiCadzie.

## Zasady (dlaczego tak)
1. **Plik `.kicad_pcb` jest jedynym źródłem prawdy i zmieniamy go tylko w miejscach zmiany.** Parser trzyma położenie
   każdego nawiasu w tekście (`kicad/sexpr.rs`), a zmiana to podmiana kawałka tekstu. Reszta pliku zostaje bajt w bajt,
   więc KiCad dostaje plik, który zna (nic nie ginie z rzeczy, których WEDMPCB nie rozumie).
2. **Zapis tylko poprawnej płytki.** Po każdej zmianie tekst czytany jest od nowa; błąd = brak zapisu. Zapis przez plik
   tymczasowy i podmianę, poprzednia wersja do `.wedmpcb/<nazwa>/historia/` (cofanie, max 200).
3. **Jedna operacja w jednym miejscu.** Okno i agent (MCP) zmieniają płytkę tą samą drogą: `kicad::Zmiana` ->
   `praca::pliki::zmien`. Nowa operacja = nowy wariant `Zmiana` + test.
4. **Zgodność z KiCadem sprawdzana na KiCadzie.** Obrót, przeniesienie na drugą stronę i przesunięcie porównane
   z `pcbnew` (Flip, SetOrientation, SetPosition) - wynik identyczny bez uuid (2026-12-13). Przy zmianie `edycja.rs`
   powtórz porównanie z `pcbnew`.
5. **Proste okno.** Funkcje włącza się kliknięciem elementu na płytce, a nie kolejnymi przyciskami na paskach.

## Części
| Crate | Co | Testy |
|---|---|---|
| `crates/kicad` | czytanie i zmiany pliku KiCad: `sexpr` (parser z pozycjami), `plytka` (części, pady, ścieżki, przelotki, wylewki, obrys), `edycja` (zmiany), `polaczenia` (brakujące połączenia: łączność + najkrótsze drzewo), `kolizje` (nowa miedź przy cudzej sieci), `geometria` | tak, na `przyklady/swiatelko.kicad_pcb` |
| `crates/praca` | pliki obok płytki (`.wedmpcb/<nazwa>/`: historia, notatki.json, widok.json, drc.json, modele), reguły z `.kicad_pro`, `kicad-cli` (DRC, modele 3D GLB, przeliczanie wylewek `wypelnij_wylewki` #52), `freerouting` (autorouter wybranych sieci #4: DSN z pcbnew -> Freerouting -> własny parser SES -> `Zmiana`), uruchamianie agenta z okna | tak |
| `crates/okno` | okno egui + OpenGL: scena 3D (laminat, miedź warstw, otwory, modele części z KiCada), kamera i kostka jak w WEDMCAD, zaznaczanie, przeciąganie, narzędzie ścieżki, panele, notatki, agent | tak (geometria sceny, wskazywanie) |
| `apps/wedmpcb` | polecenia: `okno`, `mcp`, `stan`, `zadanie` | tak |

## Układ współrzędnych
- KiCad: mm, x w prawo, **y w dół**, kąt dodatni = przeciwnie do wskazówek zegara na ekranie.
  W pliku kąty padów i tekstów są bezwzględne (z obrotem części), zapis 0..360; kąt części -180..180.
- Okno: x w prawo, y w górę (= -y KiCada), z w górę od środka grubości płytki.
- Modele 3D: `kicad-cli pcb export glb --subst-models --no-board-body` (ok. 1 s), węzły po oznaczeniu części;
  przeliczane do układu części, więc przesunięcie nie wymaga ponownego eksportu.

## KiCad
KiCad 10 z Flatpaka (`org.kicad.KiCad`). `kicad-cli`: `flatpak run --command=kicad-cli org.kicad.KiCad`.
Flatpak nie widzi `/tmp` - pliki robocze trzymać w katalogu domowym.

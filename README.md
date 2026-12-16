# WEDMPCB

Układanie części i ścieżek na płytce PCB w widoku 3D, myszą albo słowami przez agenta AI. Pracuje wprost na pliku KiCada (`.kicad_pcb`). Program i opis powstają z pomocą agenta AI.

![Okno programu](docs/zrzuty/okno.png)

## Co to jest

- Dodatek do KiCada, a nie jego zamiennik. Schemat, biblioteki i pliki do produkcji (gerbery, BOM) zostają w KiCadzie.
- Program zmienia w pliku tylko to, co przesuniesz lub narysujesz. Reszta zostaje bajt w bajt, a KiCad otwiera plik bez przeróbek.
- Okno i agent AI pracują na tym samym pliku. Poprzednie wersje są w folderze `.wedmpcb` obok płytki, a Ctrl+Z cofa też pracę agenta.

## Co potrafi

- obie strony płytki naraz w 3D, z modelami części z KiCada, miedzią warstw i wylewkami;
- przesuwanie, obracanie i przenoszenie części na drugą stronę, ścieżki idą za częścią;
- wyrównywanie, równe rozstawianie i układanie w siatkę;
- rysowanie ścieżek i przelotek, zmiana wierzchołków, szerokości, zaokrąglenia i fazy;
- lista i linie brakujących połączeń, kolizje pokazywane od razu, DRC z KiCada;
- zmiana kształtu płytki: kliknij jej krawędź i ciągnij boki albo narożniki, z Ctrl zmieniasz promień;
- prowadzenie wybranych sieci przez Freerouting i przeliczanie wylewek;
- notatki przy elementach dla agenta oraz podgląd jego zmian z przyciskami Zatwierdź i Odrzuć;
- manipulator 3Dconnexion SpaceMouse.

| Zmiana kształtu płytki | Zaznaczona część |
| --- | --- |
| ![Kształt płytki](docs/zrzuty/ksztalt.png) | ![Zaznaczona część](docs/zrzuty/czesc.png) |

## Ograniczenia

- Program powstał i jest używany na Linux Mint 22 (baza Ubuntu 24.04). Wersja dla Windowsa jest nowa i mniej sprawdzona.
- Okno i komunikaty są tylko po polsku.
- To wczesna wersja, rozwijana dla własnych potrzeb. Zanim zamówisz płytkę, otwórz ją w KiCadzie i uruchom tam DRC.
- Sprawdzany z KiCadem 10 z Flatpaka. KiCad zainstalowany inaczej powinien działać, ale nie był sprawdzany.
- Płytki 2- i 4-warstwowe. Nowej płytki nie da się jeszcze założyć, zaczyna się od pliku z KiCada.
- Manipulator SpaceMouse działa tylko w Linuksie. Ruch widoku z niego jest w tej publicznej wersji napisany od nowa i nie był jeszcze sprawdzony na urządzeniu.

## Gotowy program dla Windowsa (bez budowania)

1. Pobierz `WEDMPCB_0.1.1_windows_x86_64.zip` z działu [Releases](https://github.com/WEDM-MINT/WEDMPCB/releases) i rozpakuj cały folder.
2. Zainstaluj [KiCada 10](https://www.kicad.org/download/windows/). Program sam go znajdzie. Bez niego nie ma modeli 3D części, DRC ani przeliczania wylewek.
3. Uruchom `wedmpcb.exe`, kliknij **Otwórz...** i wybierz `przyklady\swiatelko.kicad_pcb`.

Program nie ma podpisu cyfrowego, więc Windows może pokazać ostrzeżenie SmartScreen. Gdy KiCad stoi w nietypowym miejscu, podaj jego folder `bin` w zmiennej `WEDMPCB_KICAD`.

## Gotowy program dla Linuksa (bez budowania)

1. Pobierz `WEDMPCB_0.1.1_linux_x86_64.tar.gz` z działu [Releases](https://github.com/WEDM-MINT/WEDMPCB/releases) i rozpakuj.
2. Doinstaluj okno wyboru pliku:

   ```bash
   sudo apt install zenity
   ```

3. Zainstaluj [KiCada 10](https://www.kicad.org/download/linux/), najlepiej z Flatpaka. Bez niego płytkę można oglądać i zmieniać, ale nie ma modeli 3D części, DRC ani przeliczania wylewek.
4. Uruchom przykład:

   ```bash
   ./wedmpcb przyklady/swiatelko.kicad_pcb
   ```

Paczka działa na Ubuntu 24.04, Linux Mint 22 i nowszych systemach (glibc 2.39 lub nowsza).

## Pierwsze kroki

Przykład `swiatelko.kicad_pcb` to biegnące światełko (555, 4017 i 10 diod) z kilkoma połączeniami zostawionymi do poprowadzenia. To płytka do ćwiczeń, nie sprawdzony projekt.

| Co | Jak |
| --- | --- |
| zaznaczenie | lewy klik, Ctrl + klik dodaje |
| przesunięcie części | ciągnij lewym przyciskiem |
| obrót części, druga strona | R, F |
| nowa ścieżka, przelotka | T, potem V |
| następne brakujące połączenie | N |
| kształt płytki | klik w krawędź |
| obrót i przesuwanie widoku | prawy i środkowy przycisk, kółko przybliża |
| cofnij | Ctrl+Z |

Pełną listę pokazuje F1.

## Budowanie ze źródeł (Ubuntu 24.04, Linux Mint 22)

1. Pakiety systemowe: `sudo apt install build-essential git zenity`
2. Rust ze strony [rustup.rs](https://rustup.rs).
3. Pobranie i budowanie (pierwszy raz wymaga internetu):

   ```bash
   git clone https://github.com/WEDM-MINT/WEDMPCB.git
   cd WEDMPCB
   ./buduj.sh
   ./target/release/wedmpcb przyklady/swiatelko.kicad_pcb
   ```

Wersję dla Windowsa buduje się w Linuksie poleceniem `./buduj.sh windows` (potrzebny pakiet `mingw-w64` i `rustup target add x86_64-pc-windows-gnu`).

## Agent AI

WEDMPCB nie ma własnego modelu AI i nie pyta o hasła ani klucze. Uruchamia program agenta, w którym sam się logujesz. Bez agenta cała reszta programu działa.

Nad polem wiadomości, po prawej stronie okna, jest przycisk z nazwą agenta:

| Agent | Konto |
| --- | --- |
| [Claude Code](https://code.claude.com/docs) | Claude (domyślny) |
| [OpenCode](https://opencode.ai) | wielu dostawców, między innymi ChatGPT, GitHub Copilot, klucze API, oraz modele lokalne |

Windows: "Zainstaluj i zaloguj" pobiera agenta od producenta i otwiera logowanie. Linux: zainstaluj agenta według instrukcji na jego stronie, potem kliknij "Dodaj konto...". Każdy dostawca ma własne zasady używania konta w innych programach, sprawdź je przed zalogowaniem.

Napisz w polu po prawej, co zmienić, na przykład "przesuń C3 bliżej U2". Zaznaczone elementy idą razem z wiadomością. Zmiany agenta są od razu w pliku płytki, a okno pokazuje je na płytce: **Zatwierdź** je zostawia, **Odrzuć** przywraca płytkę sprzed jego pracy.

Agent z okna zmienia płytkę narzędziami WEDMPCB, a polecenia systemowe, zapis plików i internet ma wyłączone. Treść rozmowy, opis płytki i obrazy z notatek trafiają do dostawcy modelu. [Zasady Anthropic](https://code.claude.com/docs/en/legal-and-compliance) sprawdź przed użyciem swojej subskrypcji.

Z własnej konsoli można podłączyć serwer MCP:

```bash
claude mcp add wedmpcb -- /pelna/sciezka/wedmpcb mcp
```

## Freerouting

Do automatycznego prowadzenia sieci potrzebny jest `freerouting-cli` ze strony [Freerouting](https://github.com/freerouting/freerouting/releases). Połóż go w folderze z PATH albo podaj pełną ścieżkę w zmiennej `WEDMPCB_FREEROUTING`. Sprawdzana była wersja 2.6.0 w Linuksie, w Windowsie jeszcze nie.

## Co jest w środku

| Folder | Zawartość |
| --- | --- |
| `apps/wedmpcb` | program: polecenia terminala i serwer MCP |
| `crates/kicad` | odczyt i zmiany pliku KiCada, połączenia, kolizje |
| `crates/praca` | historia, notatki, KiCad, Freerouting, agent |
| `crates/okno` | okno 3D (egui) |
| `przyklady` | płytka przykładowa |
| `docs/BUDOWA.md` | budowa programu i zasady |

Testy: `./testy.sh`. Testy z KiCadem i pełną płytką autora nie są w tej kopii.

## Licencja

Kod WEDMPCB jest na licencji MIT, plik [LICENSE](LICENSE). Biblioteki mają własne licencje. Obudowy części w płytce przykładowej pochodzą z bibliotek KiCada (CC BY-SA 4.0 z wyjątkiem dla projektów).

KiCad i inne nazwy należą do ich właścicieli. WEDMPCB nie jest z nimi związany.

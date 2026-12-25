<p align="center"><img src="core/viewer/assets/icon.png" width="128" alt="Logo von ForzaCreator"></p>
<h1 align="center">ForzaCreator</h1>
<p align="center">Werkzeuge für Dateien aus Forza Horizon und Forza Motorsport, für Mac und Linux.<br><a href="README.md">English</a> · <a href="https://github.com/Justyyin/ForzaCreator/releases">Download</a> · <a href="docs/WINDOWS-PLAN.de.md">Plan für Windows</a></p>

![Neon Light](docs/pictures/neon-light.png)

ForzaCreator öffnet Autos, Modelle, Texturen, Lichter, Liveries und Auto-Datenbanken der Forza-Spiele, zeigt sie in 3D, ändert sie und schreibt sie zurück. Es ist der Neubau von ForzaTech Studio EXT in Rust. Die Oberfläche ist Englisch.

> [!IMPORTANT]
> Dies ist ein inoffizielles Fanprojekt ohne Verbindung zu Playground Games, Turn 10 Studios, Xbox Game Studios oder Microsoft. Es enthält keine Spieldateien und keine Schlüssel und entschlüsselt nichts. Du brauchst dein eigenes Spiel. Mods können gegen die Nutzungsbedingungen verstoßen; du nutzt sie auf eigene Gefahr.

## Installieren

| System | Ordner | Paket |
| --- | --- | --- |
| Mac, ab macOS 12, Apple und Intel | [MacOS ForzaCreator](MacOS%20ForzaCreator) | `ForzaCreator-macos.zip` |
| Linux, x86_64 | [Linux ForzaCreator](Linux%20ForzaCreator) | `forzacreator-linux-x86_64.tar.gz` |
| Linux, ARM64 | [Linux ForzaCreator](Linux%20ForzaCreator) | `forzacreator-linux-aarch64.tar.gz` |

In jedem Ordner liegt eine eigene Anleitung.

## Was es kann

### 3D Viewer
![3D Viewer](docs/pictures/3d-viewer.png)

- Öffnet Auto-ZIPs, entpackte Ordner, `.modelbin`, `.carbin`, FBX, OBJ und GLB.
- Acht Szenen: Dark, Sunset, Day, Overcast, Night, Studio, Winter und Neon. Himmel, Horizont, Boden, Raster, Spiegelung, Sonne, Schatten und Bildton lassen sich einzeln einstellen.
- Nebel, Regen, fallender Schnee und Schnee auf dem Boden. Auf dem Auto liegt nie Schnee.
- Verschiebt, dreht und skaliert Teile und speichert das in den Dateien, mit Rückgängig. Explosionsansicht, UV-Maps, Drahtgitter, Normalen, LODs, Skelett, Locators, Lichter und Kollisionsformen.
- Spielt Animationen ab (`.clipd`, `.skeld`, `.gr2`) und zeigt die beschädigte Form von Teilen.
- Exportiert FBX, GLB, OBJ und PNG.

![Winterszene](docs/pictures/winter.png)

### Neon Light
Unterbodenlicht mit einem Klick, Streifen entlang der Karosserie, einzelne Lichter, Verläufe und Muster. Ändert auch die Farben der eigenen Lampen des Autos. Speichert eine Kopie des Auto-ZIP, das Original bleibt unberührt.

![Star dots](docs/pictures/star-dots.png)

Sternpunkte bedecken ein Dach oder jede andere Fläche mit kleinen Punkten, als Muster oder als Logo. Eigene Scheinwerfer- und Rücklichtmodelle bekommen funktionierende Lichter, die vom Auto kopiert werden.

### Livery
![Livery](docs/pictures/livery.png)

Öffnet und speichert Vinylgruppen (`C_group`), Lackierungen ganzer Autos (`C_livery`) und `.3so`-Projekte, mit Ebenen, Gruppen, Masken und Transformationen. Eine 3D-Vorschau zeigt die Lackierung beim Zeichnen auf einem Auto. Seiten, die du nicht änderst, bleiben Byte für Byte gleich. Wandelt Bilder in Formen um.

### Wheel Maker
![Wheel Maker](docs/pictures/wheel-maker.png)

Macht aus einem Felgenmodell (FBX, OBJ oder GLB) einen Ersatz für eine Serienfelge aus Forza Horizon 6: findet die Achse, teilt in Zonen, ergänzt Oberflächen, Logos, Gravuren und gebackene Schatten und zeichnet das Menübild.

### Weitere Werkzeuge

| Werkzeug | Zweck |
| --- | --- |
| Carbin Editor | Teile, Modelle, Pfade und Wetter-Schalter eines Autos |
| Lights Editor | Scheinwerfer, Rück- und Bremslichter mit ihren Einstellungen |
| Manufacturer Colors | Werksfarben |
| Physics Definition Creator | Kollisionsformen |
| Modelbin Editor | Meshes, Materialien und LOD-Schalter |
| Modelbin Creator | Baut Modelbins aus FBX, OBJ und GLB |
| Conversion Tool | Wandelt Autos und Modelle zwischen Spielen um |
| Swatchbin Editor | Zeigt, erstellt und ersetzt Texturen (BC1, BC3, BC4, BC5, BC7) |
| Material Extractor, Materials & Shaders, FXB Editor | Materialien, Shader-Werte und Effekte |
| Mod Validator | Findet Fehler, bevor das Spiel es tut |
| Zip Viewer | Öffnet, entpackt und baut die ZIPs des Spiels |
| Car Editor, DB Browser, Merge Database | Die Auto-Datenbank: Preise, Motorumbauten, Leistung, Räder, SQL und das Übertragen von Mods auf eine neue Spielversion |
| BXML Editor, Car Scene XML, String Tables | XML- und Textdateien |

### Updates
Einmal am Tag fragt die App bei GitHub nach der Versionsnummer des neuesten Releases. Gibt es eine neuere, fragt sie dich, lädt das Paket, prüft die SHA-256-Summe und ersetzt sich selbst. Auf der Seite Update lässt sich das abschalten. Über dich oder deine Dateien wird nichts gesendet.

## Bekannte Grenzen

- Getestet mit Dateien, die das ursprüngliche C#-Programm für neun Spiele erzeugt hat, noch nicht mit vielen echten Spieldateien.
- Verschlüsselte Dateien direkt aus dem Spielordner lassen sich nicht lesen.
- ZIPs mit LZX (Methode 21) lassen sich lesen, aber nicht schreiben; Methode 22 ist unbekannt.
- Xbox-Texturen lassen sich nicht lesen.
- Autolackierungen, Animationen, Schäden und die Lichter eigener Lampenmodelle sind nur mit selbst gebauten Dateien getestet, nicht mit Dateien aus dem Spiel oder im Spiel.
- Lackierungen aus FH2, FH3 und Motorsport 5 bis 7 lassen sich ansehen, aber nicht zurückschreiben.
- `.gr2`-Animationen mit Granny-Kompression oder von Konsolen lassen sich nicht lesen.
- Die Linux-Pakete wurden auf einem Mac gebaut und liefen noch nie auf einem echten Linux-Rechner.
- Die Mac-App hat kein Apple-Zertifikat, deshalb fragt macOS vor dem ersten Start nach.

## Selbst bauen

Du brauchst [Rust](https://rustup.rs), auf dem Mac dazu die Xcode Command Line Tools, unter Linux einen C-Compiler.

```bash
git clone https://github.com/Justyyin/ForzaCreator.git
```

```bash
cd ForzaCreator
```

Mac:

```bash
./mac/build.sh
```

Linux:

```bash
./linux/build.sh
```

Das Ergebnis liegt in `dist`. Tests: `cargo test`. Ohne Fenster: `forzacreator --help`.

| Ordner | Inhalt |
| --- | --- |
| `core/formats` | Dateiformate, ohne Fenster |
| `core/gamedb` | Die Auto-Datenbank |
| `core/livery` | Lackierungen und Vinylgruppen (AGPL-3.0) |
| `core/acl` | Liest komprimierte Animationen (C++, MIT) |
| `core/viewer` | Fenster, Seiten, 3D-Ansicht, Kommandozeile |
| `mac`, `linux` | Startprogramme und Pakete |
| `tools/reference` | Erzeugt die Testdateien mit dem ursprünglichen C#-Code |

## Mitwirkende und Lizenzen

ForzaCreator wird von [Justyn](https://github.com/Justyyin) entwickelt · [justyin-dev.de](https://justyin-dev.de/)

Es baut auf der Arbeit anderer auf: ForzaTech Studio von D3FEKT, ForzaTools von Nenkai, Forschung von Doliman100, Tests von DYXiCZ, das [Forza Mod Tool](https://github.com/HTTPJXRDN/Forza-Mod-Tool) von JXRDN und Draff (mit Erlaubnis) und [Forza Livery Studio](https://github.com/Arstz/ForzaLiveryStudio) von Arstz. Einzelheiten stehen in [third-party.txt](core/viewer/assets/third-party.txt).

- Der Code steht unter der [MIT-Lizenz](LICENSE), außer `core/livery` und `livery_page.rs` und `livery_car.rs` in `core/viewer/src`; diese stehen unter der [AGPL-3.0](core/livery/LICENSE).
- Die fertige App enthält beides und wird deshalb unter der AGPL-3.0 weitergegeben.

Forza, Forza Horizon und Forza Motorsport sind Marken von Microsoft.

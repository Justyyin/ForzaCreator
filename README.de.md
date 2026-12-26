<p align="center"><img src="core/viewer/assets/icon.png" width="128" alt="Logo von ForzaCreator"></p>
<h1 align="center">ForzaCreator</h1>
<p align="center">Werkzeuge für Dateien aus Forza Horizon und Forza Motorsport, für Mac und Linux.<br><a href="README.md">English</a> · <a href="https://github.com/Justyyin/ForzaCreator/releases">Download</a></p>

![Neon Light](docs/pictures/neon-light.png)

ForzaCreator öffnet Autos, Modelle, Texturen, Lichter, Liveries und Auto-Datenbanken der Forza-Spiele, zeigt sie in 3D, ändert sie und schreibt sie zurück. Es ist der Neubau von ForzaTech Studio EXT in Rust. Die Oberfläche ist Englisch.

> [!IMPORTANT]
> Dies ist ein inoffizielles Fanprojekt ohne Verbindung zu Playground Games, Turn 10 Studios, Xbox Game Studios oder Microsoft. Es enthält keine Spieldateien und keine Schlüssel und entschlüsselt nichts. Du brauchst dein eigenes Spiel. Mods können gegen die Nutzungsbedingungen verstoßen; du nutzt sie auf eigene Gefahr.

**Inhalt:** [Installieren](#installieren) · [Was es kann](#was-es-kann) · [Spiele und Dateien](#spiele-und-dateien) · [Deine Dateien sind sicher](#deine-dateien-sind-sicher) · [Tastenkürzel und Befehlszeile](#tastenkürzel-und-befehlszeile) · [Bekannte Grenzen](#bekannte-grenzen) · [Selbst bauen](#selbst-bauen) · [Der Quellcode](#der-quellcode) · [Fragen](#fragen) · [Mitwirkende und Lizenzen](#mitwirkende-und-lizenzen)

## Installieren

| System | Ordner | Paket |
| --- | --- | --- |
| Mac, ab macOS 12, Apple und Intel | [MacOS ForzaCreator](MacOS%20ForzaCreator) | `ForzaCreator-macos.zip` |
| Linux, x86_64 | [Linux ForzaCreator](Linux%20ForzaCreator) | `forzacreator-linux-x86_64.tar.gz` |
| Linux, ARM64 | [Linux ForzaCreator](Linux%20ForzaCreator) | `forzacreator-linux-aarch64.tar.gz` |

In jedem Ordner liegt eine eigene Anleitung.

## Was es kann

Alles hier steckt in einer App. Zieh eine Datei irgendwo auf das Fenster, dann öffnet sie sich im passenden Werkzeug. Die Oberfläche ist Englisch.

### 3D Viewer
![3D Viewer](docs/pictures/3d-viewer.png)

- Öffnet Auto-ZIPs, entpackte Ordner, `.modelbin`, `.carbin`, FBX, OBJ und GLB.
- Acht Szenen: Dark, Sunset, Day, Overcast, Night, Studio, Winter und Neon. Himmel, Horizont, Boden, Raster, Spiegelung, Sonne, Schatten und Bildton lassen sich einzeln einstellen.
- Nebel, Regen, fallender Schnee und Schnee auf dem Boden. Auf dem Auto liegt nie Schnee.
- Verschiebt, dreht und skaliert Teile und speichert das in den Dateien, mit Rückgängig. Explosionsansicht, UV-Maps, Drahtgitter, Normalen, LODs, Skelett, Locators, Lichter und Kollisionsformen.
- Zeigt die beschädigte Form von Teilen, die Reifen und die Werksfarben eines Autos.
- Teilt die Ansicht: Original neben deinen Änderungen oder oben, vorne und Seite zugleich.
- Exportiert FBX, GLB, OBJ und PNG.

![Winterszene](docs/pictures/winter.png)

**So geht es:** Klicke auf *Open* und wähle ein Auto-ZIP. Ziehen dreht die Ansicht, Umschalt und Ziehen verschiebt sie, Scrollen zoomt. Klicke ein Teil an und ändere es mit den Knöpfen oben links. Rechts unter *Settings* findest du Szene, Licht, Wetter und Animation. *Save* schreibt deine Änderungen in die Dateien.

#### Animationen
![Animation](docs/pictures/animation.png)

Öffne zuerst ein Auto, dann *Settings > Animation > Open animation*. `.clipd` und `.gr2` enthalten die Bewegung, `.skeld` das Skelett. Die Seite zeigt, wie viele Spuren einen Knochen des Autos gefunden haben. Du kannst abspielen, anhalten, wiederholen und verlangsamen.

### Neon Light
![Neon Light](docs/pictures/neon-light.png)

Unterbodenlicht mit einem Klick, Streifen entlang der Karosserie, einzelne Lichter, Verläufe und Muster. Ändert auch die Farben der eigenen Lampen des Autos.

1. Klicke auf *Open car* und wähle ein Auto-ZIP, das `Lights.bin` und `LightPresets.bin` enthält.
2. Klicke auf *Underglow*. Vier Streifen erscheinen und sind ausgewählt.
3. Stelle rechts Farbe, Helligkeit und Leuchten ein.
4. Klicke auf *Save car*. Du bekommst ein neues ZIP, das Original bleibt unberührt.

#### Star dots (Sternpunkte)
![Star dots](docs/pictures/star-dots.png)

Bedeckt ein Dach oder jede andere Fläche mit kleinen Punkten: als Sternenhimmel, als Logo oder beides. Das Ergebnis ist eine OBJ. Mach daraus mit dem Modelbin Creator eine Modelbin, füge sie mit dem Carbin Editor ins Auto ein und gib ihr ein leuchtendes Material.

#### Lamps (eigene Lampen)
![Lamps](docs/pictures/lamps.png)

Gibt einem selbst gebauten Scheinwerfer- oder Rücklichtmodell funktionierendes Licht. Die Lichter sind Kopien der eigenen Lampen des Autos und schalten mit ihnen. Wähle die Lampe, von der kopiert wird, wähle dein Modell, klicke auf die Außenseite der Lampe und stelle die Richtung ein.

### Livery
![Livery](docs/pictures/livery.png)

Öffnet und speichert Vinylgruppen (`C_group`), Lackierungen ganzer Autos (`C_livery`) und `.3so`-Projekte, mit Ebenen, Gruppen, Masken und Transformationen. Wandelt Bilder in Formen um, füllt Umrisse und Flächen, ändert den Lack und beginnt neue Lackierungen für acht Spiele.

1. Klicke auf *Open* und wähle die Datei `C_livery` oder `C_group` des Spiels oder ein `.3so`-Projekt.
2. Bei einem ganzen Auto wählst du unter *Side* die Seite.
3. Klicke auf *3D preview on the car*, dann auf *Open car*. Das Auto zeigt jede Änderung beim Zeichnen.
4. Klicke auf *Export for the game* und wähle einen leeren Ordner. Mit *Save of the game* kommt die Lackierung direkt in einen Spielstand der Microsoft-Store-Version (FH3, FH4, FH5, FM7) oder des Emulators Azimuth (FH2, FH3, FM5, FM6). Das Verzeichnis des Spielstands sichert die App vorher daneben.

Seiten, die du nicht änderst, bleiben Byte für Byte gleich. Vor dem Schreiben liest die App die neue Datei zur Kontrolle wieder ein und vergleicht sie. Passt etwas nicht, wird nichts gespeichert. Vom Ersteller gesperrte Lackierungen werden nicht geöffnet.

### Wheel Maker
![Wheel Maker](docs/pictures/wheel-maker.png)

Macht aus einem Felgenmodell (FBX, OBJ oder GLB) einen Ersatz für eine Serienfelge aus Forza Horizon 6: findet die Achse, teilt in Zonen, ergänzt Oberflächen, Logos, Gravuren und gebackene Schatten und zeichnet das Menübild.

1. Füge deine Felge hinzu und prüfe in der Vorschau, dass sie nach außen zeigt.
2. Wähle die Serienfelge, die sie ersetzt.
3. Sieh die Zonen durch: Felge, Lippe, Nabe, Muttern und so weiter.
4. Wandle um. Du bekommst ein ZIP mit dem Namen der Serienfelge.

### Editoren
![Carbin Editor](docs/pictures/carbin-editor.png)
![Modelbin Editor](docs/pictures/modelbin-editor.png)
![Lights Editor](docs/pictures/lights-editor.png)

| Werkzeug | Zweck |
| --- | --- |
| Carbin Editor | Teile, Modelle, Pfade und Wetter-Schalter eines Autos |
| Lights Editor | Scheinwerfer, Rück- und Bremslichter mit ihren Einstellungen |
| Manufacturer Colors | Werksfarben |
| Physics Definition Creator | Kollisionsformen |
| Modelbin Editor | Meshes, Materialien und LOD-Schalter |
| Modelbin Creator | Baut Modelbins aus FBX, OBJ und GLB |
| Conversion Tool | Wandelt Autos und Modelle zwischen Spielen um, kopiert fehlende Materialien mit und ergänzt Vertexdaten, die die Shader brauchen |
| Swatchbin Editor | Zeigt, erstellt und ersetzt Texturen (BC1, BC3, BC4, BC5, BC7) |
| Material Extractor, Materials & Shaders, FXB Editor | Materialien, Shader-Werte und Effekte |
| Mod Validator | Findet Fehler, bevor das Spiel es tut |
| Zip Viewer | Öffnet, entpackt und baut die ZIPs des Spiels, auch mit LZX |
| Car Editor, DB Browser, Merge Database | Die Auto-Datenbank: Preise, Motorumbauten, Leistung, Räder, Reifen, Fahrwerk, Widebody-Kits, SQL und das Übertragen von Mods auf eine neue Spielversion |
| Save Editor | Credits, Skillpunkte, Wheelspins, Einstellungen und Garage eines entschlüsselten FH6-Spielstands oder eines FH2-Spielstands von Azimuth |
| BXML Editor, Car Scene XML, String Tables | XML- und Textdateien |

### Save Editor
![Save Editor](docs/pictures/save-editor.png)

Öffne ein entschlüsseltes `C_ProfileData` aus FH6 oder den Ordner `User_` eines FH2-Spielstands, ändere die Werte und klicke auf *Save a copy*. Das Original bleibt unberührt. Mit geänderten Spielständen online zu spielen kann zu einer Sperre führen.

### Updates
Einmal am Tag fragt die App bei GitHub nach der Versionsnummer des neuesten Releases. Gibt es eine neuere, fragt sie dich, lädt das Paket, prüft die SHA-256-Summe und ersetzt sich selbst. Auf der Seite Update lässt sich das abschalten. Über dich oder deine Dateien wird nichts gesendet.

## Spiele und Dateien

Die Modellformate sind für Forza Motorsport 5, 6, 7 und 2023 sowie Forza Horizon 2, 3, 4, 5 und 6 getestet.

| Datei | Inhalt | Lesen | Schreiben |
| --- | --- | --- | --- |
| Auto-`.zip` | Ein ganzes Auto | ja, auch LZX | ja, auch LZX |
| `.minizip` | Archive der offenen Welt | ja | nein |
| `.modelbin` | Meshes, Materialien, Knochen | ja | ja |
| `.carbin` | Aus welchen Teilen ein Auto besteht | ja | ja |
| `.swatchbin`, `.dds` | Texturen | ja, PC und Xbox One | ja, PC und Xbox One |
| `.materialbin`, `.fxb` | Materialien und Effekte | ja | ja |
| `lights.bin`, `lightpresets.bin` | Lampen eines Autos | ja | ja |
| `manufacturercolors.bin` | Werksfarben | ja | ja |
| `physicsdefinition.bin` | Kollisionsformen | ja | ja |
| `.bxml`, `.xml`, `.str` | Einstellungen und Texte | ja | ja |
| `C_group`, `.3so` | Vinylgruppen | ja | ja |
| `C_livery` | Lackierung eines ganzen Autos | ja | ja |
| `.clipd`, `.skeld`, `.gr2` | Animationen | ja, siehe Grenzen | nein |
| `.slt`, `.sqlite`, `.db` | Auto-Datenbank, entschlüsselt | ja | ja |
| `C_ProfileData` | Spielstand aus FH6, entschlüsselt | ja | ja |
| `commit` mit `data` | Spielstand aus FH2 (Azimuth) | ja | ja |
| `.fbx`, `.obj`, `.glb` | Modelle aus 3D-Programmen | ja | ja |

## Deine Dateien sind sicher

- Bevor die App eine Datei überschreibt, legt sie ein Backup in ihrem Einstellungsordner an. Klappt das Backup nicht, wird nichts geschrieben.
- Neon Light und der Wheel Maker erzeugen immer eine neue Datei.
- Alles passiert auf deinem Computer. Ins Internet geht die App nur für die Updateprüfung.

## Tastenkürzel und Befehlszeile

Cmd+K (Strg+K unter Linux) sucht Werkzeuge und Dateien, F1 zeigt alle Tastenkürzel.

```text
forzacreator [DATEI]                          Fenster öffnen
forzacreator --info DATEI                     Modelle, Meshes und Texturen auflisten
forzacreator --export-obj ZIEL.obj DATEI      sichtbares Modell exportieren
forzacreator --render ZIEL.png DATEI [SZENE]  Bild der 3D-Ansicht speichern
forzacreator --extract ORDNER DATEI.zip       Auto-Archiv entpacken
```

## Bekannte Grenzen

- Getestet mit Dateien, die das ursprüngliche C#-Programm für neun Spiele erzeugt hat, noch nicht mit vielen echten Spieldateien.
- Verschlüsselte Dateien direkt aus dem Spielordner lassen sich nicht lesen.
- Verschlüsselte Spielstände und Datenbanken müssen zuerst mit dem originalen Forza Mod Tool unter Windows entschlüsselt und dort wieder verschlüsselt werden.
- ZIPs mit Methode 22 lassen sich nicht lesen; das Format hat noch niemand beschrieben.
- Xbox-Texturen: Cube-Maps, Volumen und Texturen mit mehreren Ebenen lassen sich nicht lesen. Ein neues Bild braucht eine vorhandene Xbox-Textur, deren Größe und Format es übernimmt.
- Autolackierungen, Animationen, Schäden und die Lichter eigener Lampenmodelle sind nur mit selbst gebauten Dateien getestet, nicht mit Dateien aus dem Spiel oder im Spiel.
- Lackierungen lassen sich direkt in Spielstände der Microsoft-Store-Version und von Azimuth speichern. Die Spielstände von FH6 und der Steam-Versionen sind nicht öffentlich beschrieben; nimm dort *Export for the game*.
- Bei gepackten `.gr2` von Konsolen probiert die App alle bekannten Byte-Reihenfolgen. Ergibt keine lesbare Daten, sagt sie es.
- Der Save Editor, das Speichern in einen Spielstand, das Mitkopieren von Materialien, gepackte `.gr2` und Xbox-Texturen sind nur mit selbst gebauten Dateien getestet.
- Shader kann das Conversion Tool nicht umwandeln. Fehlt der Shader eines Materials im Zielspiel, nimmt es dort das ähnlichste Material und schreibt das ins Protokoll.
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

## Der Quellcode

Der komplette Quellcode ist offen und liegt in diesem Repository: rund 41.000 Zeilen Rust und eine kleine C++-Brücke für Animationen. Zur Laufzeit wird nichts von anderswo nachgeladen, und es gibt keine geschlossenen Teile.

### Aufbau

| Ordner | Inhalt |
| --- | --- |
| `core/formats` | Dateiformate: lesen, schreiben, umwandeln, prüfen. Kennt weder Fenster noch Grafikkarte |
| `core/gamedb` | Die Auto-Datenbank: ansehen, ändern, zusammenführen |
| `core/livery` | Lackierungen und Vinylgruppen (AGPL-3.0) |
| `core/acl` | Liest komprimierte Animationen (C++, MIT) |
| `core/viewer` | Fenster, Seiten, 3D-Ansicht, Befehlszeile, Hilfetexte |
| `mac`, `linux` | Kleine Startprogramme mit dem, was sich je System unterscheidet, und das Packen |
| `tools/reference` | Erzeugt die Testdateien mit dem ursprünglichen C#-Code |

`mac` und `linux` benutzen `core/viewer`, und das benutzt die anderen Teile. Nie umgekehrt. Deshalb lassen sich die Formate auch in anderen Programmen verwenden.

### Der Weg eines Autos durch das Programm

1. `formats/zip.rs` öffnet das Archiv und entpackt einzelne Dateien, auch LZX.
2. `formats/scene.rs` sucht die `.carbin` und liest, welche Modelle zum Auto gehören (`carbin.rs`) und wo sie sitzen.
3. `formats/bundle.rs` öffnet den Container jeder `.modelbin`; `model.rs` liest Meshes und Knochen, `material.rs` die Oberflächen.
4. `viewer/loader.rs` lädt die Texturen auf mehreren Threads, damit das Fenster bedienbar bleibt.
5. `viewer/view.rs` entscheidet, was sichtbar ist, `render.rs` zeichnet es mit wgpu, `shader.wgsl` macht Licht, Spiegelung und Wetter.
6. Beim Speichern ändern `edit.rs` und `formats/transform.rs` nur die Bytes, die zur Änderung gehören.

### Was liegt wo

| Du willst ändern | Hier nachsehen |
| --- | --- |
| Aussehen der App, Farben, Knöpfe | `viewer/src/theme.rs` |
| Rückgängig, Dialoge, Eingabefelder für alle Seiten | `viewer/src/kit.rs` |
| Menü, Suchwörter, welches Werkzeug welche Datei öffnet | `viewer/src/data.rs` |
| Szenen und Wetter | `viewer/src/view.rs`, `shader.wgsl` |
| Neon Light | `viewer/src/neon_page.rs` und Ordner `neon_page`, `formats/src/neon.rs`, `stardots.rs`, `lamps.rs` |
| Dateien der Lackierungen | `livery/src/game.rs` (Vinylgruppe), `car.rs` (ganzes Auto), `project.rs` (`.3so`) |
| Lackierung auf dem Auto | `livery/src/sides.rs`, `viewer/src/livery_car.rs` |
| Animationen | `formats/src/animation.rs`, `viewer/src/motion_panel.rs` |
| Umwandeln zwischen Spielen | `formats/src/convert.rs` |
| Updates | `viewer/src/update.rs` |

### Regeln, denen der Code folgt

- **Eine Beschreibung für beide Richtungen.** `formats/codec.rs` beschreibt viele Formate nur einmal und nutzt das zum Lesen und Schreiben. So können beide nicht auseinanderlaufen.
- **Unbekanntes bleibt erhalten.** Was das Programm nicht versteht, wird aufbewahrt und unverändert zurückgeschrieben.
- **Kaputte Dateien ergeben eine Fehlermeldung, keinen Absturz.** Vor jedem Lesen wird die Länge geprüft.
- **Nichts vortäuschen.** Funktionen, die es noch nicht gibt, sind sichtbar, aber abgeschaltet.

### Eine Seite hinzufügen

1. Schreibe einen Typ, der `ToolPage` aus `kit.rs` umsetzt: `show` zeichnet die Seite, `open` nimmt eine Datei an.
2. Trage ihn in `tool` in `app.rs` und in `TOOLS` in `data.rs` ein.
3. `page_tests.rs` zeichnet sie dann ohne Fenster. Mit `FORZACREATOR_PICTURES=ordner` bekommst du ein Bild jeder Seite.

### Tests

```bash
cargo test --workspace
```

Mehr als 100 Tests laufen ohne das Spiel. Die Beispieldateien in `core/formats/tests/data` enthalten keine Spieldaten; das ursprüngliche C#-Programm hat sie geschrieben, und die Tests vergleichen beide Programme miteinander.

## Fragen

**Wird es eine Windows-Version geben?** Nein. ForzaCreator gibt es nur für Mac und Linux, eine Windows-Version ist nicht geplant.

**macOS sagt, der Entwickler lasse sich nicht prüfen.** Öffne *Systemeinstellungen > Datenschutz & Sicherheit* und klicke auf *Dennoch öffnen*. Das ist nur einmal nötig.

**Eine Datei wird als verschlüsselt gemeldet.** Dateien direkt aus dem Spielordner sind das oft. ForzaCreator entschlüsselt nichts.

**Die Lackierung liegt falsch auf dem Auto.** Nimm das Auto-ZIP des Spiels: Dessen Ordner `LiveryMasks` sagt, wohin jede Seite gehört. Andere Modelle werden nur grob bedeckt.

**Ein gespeichertes Auto erscheint nicht im Spiel.** Prüfe es mit dem *Mod Validator* und behalte den Namen der Originaldatei.

**Etwas ist kaputt oder fehlt.** Öffne bitte ein [Issue](https://github.com/Justyyin/ForzaCreator/issues) mit Spiel, Dateiname und dem, was du getan hast. Bitte keine Spieldateien anhängen.

## Mitwirkende und Lizenzen

ForzaCreator wird von [Justyn](https://github.com/Justyyin) entwickelt · [justyin-dev.de](https://justyin-dev.de/)

Es baut auf der Arbeit anderer auf: ForzaTech Studio von D3FEKT, ForzaTools von Nenkai, Forschung von Doliman100, Tests von DYXiCZ, das [Forza Mod Tool](https://github.com/HTTPJXRDN/Forza-Mod-Tool) von JXRDN und Draff (mit Erlaubnis) und [Forza Livery Studio](https://github.com/Arstz/ForzaLiveryStudio) von Arstz. Einzelheiten stehen in [third-party.txt](core/viewer/assets/third-party.txt).

- Der Code steht unter der [MIT-Lizenz](LICENSE), außer `core/livery` und `livery_page.rs` und `livery_car.rs` in `core/viewer/src`; diese stehen unter der [AGPL-3.0](core/livery/LICENSE).
- Die fertige App enthält beides und wird deshalb unter der AGPL-3.0 weitergegeben.

Forza, Forza Horizon und Forza Motorsport sind Marken von Microsoft.

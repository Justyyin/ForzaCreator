<p align="center"><img src="docs/pictures/banner.png" alt="Torqsmith" width="100%"></p>

<p align="center"><a href="README.md">English</a> &nbsp;·&nbsp; <b>Deutsch</b></p>

<p align="center">
<img src="https://img.shields.io/badge/Version-0.10.0-0a84ff?style=flat-square" alt="Version 0.10.0">
<img src="https://img.shields.io/badge/macOS-12%2B-48484c?style=flat-square&logo=apple&logoColor=white" alt="macOS 12%2B">
<img src="https://img.shields.io/badge/Windows-10%20%7C%2011-48484c?style=flat-square" alt="Windows 10 und 11">
<img src="https://img.shields.io/badge/Linux-x86__64%20%7C%20ARM64-48484c?style=flat-square&logo=linux&logoColor=white" alt="Linux x86__64 %7C ARM64">
<img src="https://img.shields.io/badge/Rust-open%20source-48484c?style=flat-square&logo=rust&logoColor=white" alt="Rust open source">
<a href="#credits-und-lizenzen"><img src="https://img.shields.io/badge/license-MIT%20%2B%20GPL%20%2B%20AGPL--48484c?style=flat-square" alt="license MIT %2B AGPL--3.0"></a>
</p>

<p align="center"><b><a href="https://github.com/Justyyin/Torqsmith/raw/main/MacOS%20Torqsmith/Torqsmith-macos.zip">Für Mac laden</a></b> &nbsp;·&nbsp; <b><a href="https://github.com/Justyyin/Torqsmith/raw/main/Windows%20Torqsmith/torqsmith-windows-x86_64.zip">Windows</a></b> &nbsp;·&nbsp; <b><a href="https://github.com/Justyyin/Torqsmith/raw/main/Linux%20Torqsmith/torqsmith-linux-x86_64.tar.gz">Linux x86_64</a></b> &nbsp;·&nbsp; <b><a href="https://github.com/Justyyin/Torqsmith/raw/main/Linux%20Torqsmith/torqsmith-linux-aarch64.tar.gz">Linux ARM64</a></b> &nbsp;·&nbsp; <a href="https://github.com/Justyyin/Torqsmith/releases">Alle Versionen</a></p>

Torqsmith ist eine App, um Mods anzusehen, zu ändern und zu bauen. Angefangen hat sie als Neubau von ForzaTech Studio EXT in Rust für die Forza-Spiele. Jetzt gibt es eigene Menüs für **GTA 6, GTA 5 und FiveM, GTA 4, GTA San Andreas und MTA, Assetto Corsa, Assetto Corsa Rally, Assetto Corsa EVO, BeamNG.drive, ETS 2 und ATS, Minecraft, Garry's Mod, Arma 3, DayZ und Cyberpunk 2077**.

Sie zeigt Autos in 3D, lackiert sie, setzt eigene Bilder, Felgen, Scheinwerfer und Neon darauf, stellt ein, wie sie fahren, klingen und kaputtgehen, und schreibt sie im Format des Spiels. Aus einem Forza-Auto kann ein Mod für die anderen Spiele werden. Die Oberfläche der App ist Englisch.

**Auf dieser Seite:** was für welches Spiel geht, wie du die App installierst, jedes Werkzeug mit Bildern, und offen, was noch nicht getestet ist.

> [!IMPORTANT]
> Dies ist ein inoffizielles Fanprojekt ohne Verbindung zu Playground Games, Turn 10 Studios, Xbox Game Studios oder Microsoft. Es enthält keine Spieldateien und keine geheimen Schlüssel. Verschlüsselte Archive bleiben zu, mit einer Ausnahme: Für GTA VI liest die App den Schlüssel zur Laufzeit aus dem Programm deines eigenen Spiels. Die Pakete von Assetto Corsa EVO sind nur mit einem öffentlich dokumentierten Muster verwürfelt. Du brauchst jedes Spiel selbst. Mods können gegen die Nutzungsbedingungen verstoßen; du verwendest sie auf eigenes Risiko.

## Inhalt

| Start | Andere Spiele | Forza | Details |
| :-- | :-- | :-- | :-- |
| [Unterstützte Spiele](#unterstützte-spiele) | [Überblick](#mods-für-andere-spiele) | [Forza Mods](#forza-mods) · [Game Tuner](#game-tuner) · [Projekte und Notizen](#projekte-und-notizen) | [Spiele und Dateien](#spiele-und-dateien) |
| [Neu in 0.10.0](#neu-in-0100) | [Car Studios](#car-studios) | [3D Viewer](#3d-viewer) | [Deine Dateien sind sicher](#deine-dateien-sind-sicher) |
| [Installieren](#installieren) | [Von Forza in andere Spiele](#von-forza-in-andere-spiele) | [Light Editor](#light-editor) · [Lampen und Lacke](#lampen-displays-und-lacke) | [Tastenkürzel und Befehlszeile](#tastenkürzel-und-befehlszeile) |
| [Dein erster Mod](#dein-erster-mod) | [Mod-Seiten](#mod-seiten) · [Neue Werkzeuge](#neue-werkzeuge-für-alle-spiele) | [Livery](#livery) · [Wheel Maker](#wheel-maker) | [Bekannte Grenzen](#bekannte-grenzen) |
| [Fragen](#fragen) | [Jedes Spiel im Einzelnen](#jedes-spiel-im-einzelnen) | [Assistant](#assistant) · [Auto-Datenbank](#auto-datenbank-und-spielstände) · [Alle Werkzeuge](#alle-werkzeuge) | [Für Entwickler](#für-entwickler) · [Credits](#credits-und-lizenzen) |

## Unterstützte Spiele

| Spiel | 3D Viewer | Car Studio | Auto aus Forza | Außerdem |
| :-- | :-- | :-- | :-- | :-- |
| **Forza Horizon** 2 bis 6, **Forza Motorsport** 5, 6, 7, 2023 | ja | ja | ja | alle Forza-Werkzeuge weiter unten |
| **GTA 6** | ja | ja | ja | Archive, Fahrzeuge, Figuren, Kleidung, Bewegungen, Sounds, Skripte, Mod Manager |
| **GTA 5 und FiveM** | ja | ja | ja | Texturen, Handling, fertige FiveM-Ressourcen |
| **GTA 4** (PC) | ja | ja | ja | Archive, Texturen, Handling |
| **GTA San Andreas und MTA** | ja | ja | ja | Figuren, Animationen, Karten, Archive, Texturen, Handling, MTA-Ressourcen, Mod Manager |
| **Assetto Corsa** | ja | ja | ja | Autos, Skins, Strecken, Anzüge, Apps, Wetter |
| **Assetto Corsa Rally** | nein | nur Liveries | nein | das Spiel nimmt noch keine neuen Autos an |
| **Assetto Corsa EVO** | ja | ja | braucht das SDK | Pakete öffnen, ändern und packen |
| **BeamNG.drive** | ja | ja | ja | Autos, Skins, Objekte, Skripte, Bildschirm-Apps |
| **ETS 2 und ATS** | ja | ja | nur das Modell | Lackierungen, Motoren, Getriebe, Zubehör |
| **Minecraft** Java und Bedrock | ja | ja | ja | Datenpakete, Ressourcenpakete, Add-ons, Skins |
| **Garry's Mod** | ja | ja | ja | Waffen, Objekte, Skripte, Materialien |
| **Arma 3** | ja | ja | ja | Uniformen, Helme, Westen, Flaggen, Skripte |
| **DayZ** | ja | ja | stehendes Objekt | Aussehen, Kleidung, Objekte, Skripte |
| **Cyberpunk 2077** | ja | ja | vorbereitet | Tweaks, Skripte, Konsolen-Mods, Kleidung |

## Neu in 0.10.0

| | |
| :-- | :-- |
| **Game Tuner** | Effekte, Kameras, Lampen, Menüs und Geräusche deiner eigenen Spieldateien mit Reglern, vorher und nachher in 3D. |
| **Mod Maker** | Mehr als 50 Arten von Mods aus einem Formular, für zwölf Spiele. |
| **Map Maker** | Objekte von oben setzen und die Karte für sieben Spiele speichern. |
| **Figuren und Bewegung** | Eigene Personen für Forza Horizon 6, Animationen für San Andreas sowie Kleidung, Bewegungen und Sounds für GTA 6. |
| **Menu Creator** | Eigene Startmenüs, Menüs im Spiel und Ladebildschirme. |
| **Plate Designer** | Eigene Kennzeichen mit geprägten Zeichen, für ein Auto oder viele. |
| **Telemetry & Setup** | Live-Daten, Aufzeichnungen mit Ratschlägen und ein Setup-Rechner. |
| **Graphics Files** | Versionen der Bibliotheken für Hochskalierung und Zwischenbilder, tauschen und zurücksetzen. |
| **Upgrade-IDs einfach** | Namen wie Stock und Level 3 zum Anhaken statt Zahlen zum Eintippen. |

Die Seiten für alle Spiele stehen unter [Neue Werkzeuge für alle Spiele](#neue-werkzeuge-für-alle-spiele), die für Forza unter [Game Tuner](#game-tuner).

**Du kommst von ForzaCreator 0.7.0 oder älter:** Lade diese Version einmal von Hand, die alte App findet sie unter dem neuen Namen nicht. Einstellungen und Backups werden übernommen.

Die ganze Liste steht im [Änderungsprotokoll](core/viewer/assets/docs/changelogs.md) (Englisch).

## Installieren

<table>
<tr>
<td width="50%" valign="top">

**Mac** · ab macOS 12, Apple und Intel

1. Lade [Torqsmith-macos.zip](https://github.com/Justyyin/Torqsmith/raw/main/MacOS%20Torqsmith/Torqsmith-macos.zip) und öffne es.
2. Lege die App in den Ordner *Programme*.
3. Öffne sie einmal und erlaube sie unter *Systemeinstellungen > Datenschutz & Sicherheit > Dennoch öffnen*. Die App hat kein kostenpflichtiges Apple-Zertifikat.

[Mehr zur Mac-Version](MacOS%20Torqsmith)

</td>
<td width="50%" valign="top">

**Linux** · ab glibc 2.28, Vulkan oder OpenGL

1. Lade das Paket für [x86_64](https://github.com/Justyyin/Torqsmith/raw/main/Linux%20Torqsmith/torqsmith-linux-x86_64.tar.gz) oder [ARM64](https://github.com/Justyyin/Torqsmith/raw/main/Linux%20Torqsmith/torqsmith-linux-aarch64.tar.gz).
2. Entpacke es.
3. Starte im Ordner `./install.sh`. Root ist nicht nötig.

[Mehr zur Linux-Version](Linux%20Torqsmith)

</td>
</tr>
<tr>
<td width="50%" valign="top">

**Windows** · Windows 10 und 11, 64 Bit

1. Lade [torqsmith-windows-x86_64.zip](https://github.com/Justyyin/Torqsmith/raw/main/Windows%20Torqsmith/torqsmith-windows-x86_64.zip) und entpacke es.
2. Lege den Ordner hin, wo du willst, und starte `Torqsmith.exe`.
3. Warnt SmartScreen, klicke auf *Weitere Informationen* und *Trotzdem ausführen*. Das Programm hat kein kostenpflichtiges Zertifikat.

[Mehr zur Windows-Version](Windows%20Torqsmith)

</td>
</tr>
</table>

Einmal am Tag fragt die App bei GitHub nach der neuesten Versionsnummer. Gibt es eine neuere, fragt sie dich, prüft die SHA-256-Summe des Pakets und ersetzt sich selbst. Das lässt sich abschalten.

## Dein erster Mod

![Startseite](docs/pictures/home.png)

1. **Game Setup:** Wähle den Ordner deines Spiels. Von dort kommen Texturen und Reifen.
2. **3D Viewer:** Öffne ein Auto-ZIP, klicke ein Teil an und exportiere es als FBX.
3. **Blender:** Ändere es und exportiere es als FBX mit Maßstab 1.00.
4. **Projects:** Wähle das Auto-ZIP, ziehe FBX und Texturen auf die Seite, klicke auf *Build Mod*.
5. **Error.md:** Lies, was die Prüfung gefunden hat und wie du es löst.

*Settings > Help* erklärt jedes Werkzeug (Englisch).

> [!TIP]
> Ziehe eine beliebige Datei auf das Fenster, und sie öffnet sich im passenden Werkzeug. Cmd+K (Strg+K unter Windows und Linux) findet jedes Werkzeug und die letzten Dateien.

## Mods für andere Spiele

> [!NOTE]
> Die Dateien werden geschrieben, wieder gelesen und geprüft, und ein echtes Auto, ein Porsche 911 Turbo S, lief für zehn Spiele durch den Umwandler. **In diesen Spielen selbst ist noch nichts ausprobiert**, weil keines davon auf dem Rechner läuft, auf dem Torqsmith entsteht. Schreib bitte ein [Issue](https://github.com/Justyyin/Torqsmith/issues/new/choose), wenn etwas nicht geht.

### Car Studios

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/studio-livery.png" alt="Livery"><br><b>Livery</b><br>Eigene Bilder links, rechts, oben, vorn und hinten, hier für BeamNG.drive</td>
<td width="50%" valign="top"><img src="docs/pictures/studio-lights.png" alt="Scheinwerfer und Neon"><br><b>Scheinwerfer und Neon</b><br>Farbe und Helligkeit, sofort zu sehen, hier für Garry's Mod</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/studio-physics.png" alt="Physik, Schaden und Sound"><br><b>Physik, Schaden und Sound</b><br>Motorkurve, Gänge, Antrieb, Gewicht, Haftung und Schaden, hier für Arma 3</td>
<td width="50%" valign="top"><img src="docs/pictures/studio-san-andreas.png" alt="San Andreas und MTA"><br><b>San Andreas und MTA</b><br>Ein umgewandeltes Auto mit Neon. Das Spiel selbst bekommt ein Skript, MTA eine fertige Ressource</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/studio-gta6.png" alt="GTA 6"><br><b>GTA 6</b><br>Lack und Livery auf jedem Auto; der Mod entsteht daraus mit deinem eigenen Spiel</td>
<td width="50%" valign="top"><img src="docs/pictures/sa-mods.png" alt="Mod Manager für San Andreas und MTA"><br><b>Mod Manager für San Andreas und MTA</b><br>Prüfen, installieren, ordnen, abschalten und entfernen, ohne Dateien des Spiels zu ändern</td>
</tr>
</table>

Beim Lack gibt es matt, seidenmatt, glänzend, metallic, Perl, Chrom, gebürstetes Metall, Carbon, Forged Carbon, Holz, Leder, Alcantara, Gummi und Camouflage, dazu rund 1000 Lacke aus Forza. Felgen aus Forza oder jedes andere Felgenmodell passen sich dem Auto an.

Was jedes Spiel annimmt:

| Spiel | Fahren und Schaden | Motorsound | Rauch | Scheinwerfer | Neon |
| :-- | :-- | :-- | :-- | :-- | :-- |
| GTA 5, FiveM | ja | der ähnlichste des Spiels | Basisauto | ja | ja |
| GTA 4 | Zeile für `handling.dat` | Basisauto | Basisauto | nein | nein |
| San Andreas | Zeile für `handling.cfg` | ja, folgt der Drehzahl ** | Spiel | nein | ja ** |
| MTA | ja | ja, folgt der Drehzahl | Spiel | ja | ja |
| Assetto Corsa | ja | von einem Auto deiner Wahl | Auspuffflammen | ja * | ja * |
| BeamNG.drive | ja | ja, Klänge des Spiels | ja | ja | ja |
| Garry's Mod | ja | ja, folgt der Drehzahl | ja | ja | ja |
| Arma 3 | ja | ja, folgt der Drehzahl | ja | ja | ja |
| Minecraft Bedrock | Tempo, Leben | ja | ja | nein | nein |
| Cyberpunk 2077 | Fahren, kein Schaden | Basisauto | Basisauto | Basisauto | nein |
| ETS 2, ATS, DayZ | Auto steht still | nein | nein | nein | nein |

\* mit der Grafik-Erweiterung, die die meisten Spieler nutzen. GTA 6: Lack, Livery, Teile und Lampen; Fahrverhalten, Klang und Räder bleiben die des Basisautos.

\*\* mit einem Skript, das einen Lader für Lua-Skripte im Spiel braucht. Der Motor des Spiels ist darunter weiter zu hören.

### Von Forza in andere Spiele

![Forza Car Converter](docs/pictures/car-converter.png)

Wähle ein Auto und ein Spiel. Torqsmith findet Räder, Türen, Haube, Kofferraum, Stoßstangen und Glas, nimmt Dreiecke weg, bis das Spiel das Auto zeichnen kann, macht aus Carbon ein Bild, schreibt Modelle, Texturen und alle Dateien, die das Spiel braucht, prüft das Ergebnis und packt es. Der Porsche geht in wenigen Sekunden von rund 700.000 auf 150.000 Dreiecke.

GTA 6, GTA 5 und GTA 4 brauchen ein Auto des Spiels als Basis. Es gibt Skelett, Kollision, Türen und Schaden.

> [!WARNING]
> Wandle nur Autos um, die du gemacht hast oder verwenden darfst. Inhalte eines Spiels gehören ohne Erlaubnis nicht in ein anderes.

### Mod-Seiten

![Mod-Seite](docs/pictures/mods-page.png)

Eine Seite je Spiel: Vorlagen, ein umgewandeltes Auto, Modelle, Figuren, Kleidung und Gegenstände, Liveries, alle Dateien mit Editor, Prüfung mit einer Lösung für jedes Problem und Packen als `.zip`, `.scs`, `.gma`, `.pbo`, `.kspkg` oder `.mcaddon`. *Modding Tools* listet nach Funktion auf, was eingebaut ist und welcher Schritt ein anderes Programm braucht.

### Der Viewer für jedes Spiel

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/viewer-assetto-corsa.png" alt="Assetto Corsa"><br><b>Assetto Corsa</b><br>Das umgewandelte Auto als `.kn5`, mit Szenen, Licht und Wetter</td>
<td width="50%" valign="top"><img src="docs/pictures/viewer-minecraft.png" alt="Minecraft"><br><b>Minecraft</b><br>Dasselbe Auto aus kleinen Würfeln</td>
</tr>
</table>

Er öffnet `.kn5`, `.dae`, `.pim`, `.p3d`, `.smd`, Bedrock-Geometrie, `.yft`, `.ydr`, `.ydd`, `.wft`, `.wdr`, `.wdd`, `.dff`, `.col`, `.glb`, `.fbx` und `.obj`.

### Neue Werkzeuge für alle Spiele

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/mod-maker.png" alt="Mod Maker"><br><b>Mod Maker</b><br>Spiel und Art des Mods wählen, Formular ausfüllen und einen fertigen Mod mit allen Dateien und einer Anleitung zum Einbauen speichern</td>
<td width="50%" valign="top"><img src="docs/pictures/map-maker.png" alt="Map Maker"><br><b>Map Maker</b><br>Objekte setzen, drehen und kopieren, in Reihen, Kurven und Ringen</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/menu-creator.png" alt="Menu Creator"><br><b>Menu Creator</b><br>Farben, Schrift, Einträge und Reihenfolge deines Menüs, sofort zu sehen</td>
<td width="50%" valign="top"><img src="docs/pictures/sa-animations.png" alt="San Andreas Animations"><br><b>San Andreas Animations</b><br>Animationen schneiden und ändern oder aus .glb und .fbx machen, für das Spiel und MTA</td>
</tr>
</table>

| Seite | Spiele |
| :-- | :-- |
| **Mod Maker** | FiveM, MTA, San Andreas, GTA 4, Assetto Corsa, BeamNG.drive, ETS 2 und ATS, Minecraft, Garry's Mod, Arma 3, DayZ, Cyberpunk 2077. Waffen, Kleidung, Tattoos, Personen, Emotes, Sirenen, Radio, Fracht, Server, Beute, Verzauberungen, Missionen, Spielmodi und mehr |
| **Map Maker** | Speichert für sieben Spiele und öffnet Karten von MTA, San Andreas, GTA 5 und DayZ |
| **GTA 6 Clothes, Motion & Sounds** | Andere Kleidung und Farben für die Personen des Spiels, eigene Bewegungen aus .glb und .fbx, eigene oder lautere und leisere Aufnahmen, alles in einem Mod |
| **Game Tuner** | Wetter, Blickfeld, Physik, Geräusche und andere Werte aus den Dateien des jeweiligen Spiels |
| **Graphics Files** | Jedes Spiel, das diese Bibliotheken mitbringt. Torqsmith enthält keine davon, du wählst die Datei |

### Jedes Spiel im Einzelnen

<details>
<summary><b>GTA 6</b></summary>

*3D Viewer*, *Car Studio*, *Auto Car*, *Part Editor*, *Archive Browser*, *Vehicle Browser*, *Character Browser*, *File & Texture Editor*, *Scripts*, *Model Swap*, *Mod Manager* und *Setup*. Sie brauchen dein eigenes Spiel, das nur gelesen wird. Im Car Studio lackierst du ein beliebiges Auto und gibst ihm eine Livery; der Mod entsteht daraus auf dem ähnlichsten Auto des Spiels.

</details>

<details>
<summary><b>GTA 5 und FiveM</b></summary>

*3D Viewer*, *Auto Car*, *Car Studio*, *Files* für Mods und offene Archive, *YTD Textures*, *Handling & Data* und *FiveM Resource*. Auto Car schreibt eine Ressource, die fertig für einen Server ist, mit einem Befehl, der das Auto neben dich stellt. Verschlüsselte Archive des Spiels und von ihrem Ersteller gesperrte Dateien bleiben zu.

</details>

<details>
<summary><b>GTA 4</b></summary>

*3D Viewer*, *Auto Car*, *Car Studio*, *Archives*, *WTD Textures* und *Handling & Data* für die PC-Version. Die Archive des Spiels müssen vorher ohne Verschlüsselung gespeichert werden.

</details>

<details>
<summary><b>GTA San Andreas und MTA</b></summary>

*3D Viewer*, *Car Studio*, *Model Converter* für Autos, Objekte, Waffen und Räder, *IMG Archives*, *TXD Textures*, *Handling & Vehicles*, *Characters*, *MTA Resource* und *Mod Manager*. Der Figuren-Browser zeigt jede Person des Spiels in 3D und speichert einen neuen Skin als Mod oder MTA-Ressource. Der Mod Manager arbeitet mit dem Ordner `modloader` des Spiels und mit den Ressourcen eines MTA-Servers; Entferntes wird aufgehoben.

</details>

<details>
<summary><b>Assetto Corsa, Rally und EVO</b></summary>

Autos mit Physik, Skins, Strecken, Fahreranzüge, Helme, Python-Apps und Wetter für Assetto Corsa. Liveries für Rally. Pakete von EVO werden geöffnet, geändert und gepackt; ein neues Auto für EVO geht durch das SDK des Spiels.

</details>

<details>
<summary><b>BeamNG.drive</b></summary>

Ein Auto mit einem Rahmen aus Knoten und Streben, Motor, Getriebe, Lenkung, Bremsen, Licht und Auspuff. Skins, Gegenstände, Objekte für Karten, Lua-Erweiterungen und Bildschirm-Apps.

</details>

<details>
<summary><b>ETS 2 und ATS</b></summary>

Lackierungen, Motoren, Getriebe, Zubehör für die Kabine und Anbauteile. Neue 3D-Modelle gehen einmal durch die kostenlosen Werkzeuge des Herstellers, die unter Windows laufen.

</details>

<details>
<summary><b>Minecraft</b></summary>

Java: Datenpakete, Ressourcenpakete, Spieler-Skins, Gegenstände und Gebäude, auch das Auto als Gebäude. Bedrock: Add-ons mit einem Auto zum Fahren, Wesen und Skin-Pakete. Mods in Java-Code entstehen hier nicht.

</details>

<details>
<summary><b>Garry's Mod</b></summary>

Ein Auto im Spawnmenü mit Schaden, Drehzahlanzeige, Motorsound, Rauch, Scheinwerfern und Neon, ohne Modell-Compiler. Waffen, Objekte, Figuren, Aussehen für Spieler und Materialien.

</details>

<details>
<summary><b>Arma 3 und DayZ</b></summary>

Arma 3: ein Auto mit Schaden für jedes Teil, Sound, Rauch, Licht und Neon, dazu Uniformen, Helme, Westen, Flaggen und Skripte. Drehende Räder brauchen den Addon-Builder des Spiels. DayZ: Aussehen, Kleidung, Objekte und Skripte; ein neues Auto steht dort still.

</details>

<details>
<summary><b>Cyberpunk 2077</b></summary>

Tweaks, Skripte, Konsolen-Mods, Kleidung, Varianten von Waffen sowie Teile und Einträge eines Autos. Die Modelle müssen noch mit einem anderen Programm in ein `.archive`; eine Liste der Schritte liegt im Mod.

</details>

## Forza Mods

![Forza Mods](docs/pictures/forza-mods.png)

Der Einstieg für alles rund um Forza: 21 Arten von Mods, jede mit ihren Schritten und den passenden Werkzeugen. Auch ein fertiger Mod lässt sich hier öffnen. Neben dem Originalauto siehst du, welche Dateien neu, geändert oder nicht mehr da sind, die Prüfung nennt Probleme mit Lösung, und beides kommt in `Update.md` und `Error.md`.

![Dateien eines Mods im Vergleich mit dem Original](docs/pictures/forza-mods-files.png)

## Game Tuner

![Game Tuner mit Regen vorher und nachher](docs/pictures/game-tuner.png)

Findet Forza Horizon 6 auf deinem Computer, öffnet die Dateien, die sich ändern lassen, und gibt jedem Effekt einen Regler mit Erklärung. Beide Bilder bewegen sich, während du etwas änderst: links wie im Spiel, rechts mit deinen Werten. Sie sind eine Skizze der Änderung, nicht das Bild des Spiels. Darin kann ein Auto aus deinem eigenen Spiel stehen.

- **Effekte:** Regen, Schnee, Rauch, Dreck, Wasser, Feuer, Nebel und wie lange Wasser auf dem Auto bleibt
- **Kameras, Lampen, Himmel, Menüs und Startvideos**, Blinker mit eigenem Rhythmus und eine Notbremsleuchte
- **Geräusche:** Turbo, Pfeifen, Fehlzündungen, Getriebe und andere lauter, leiser oder stumm
- **Ins Spiel:** Die Änderungen kommen in den Ordner `mediapc`. Fehlt er, wird er angelegt. Ein Klick nimmt alles wieder heraus

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/game-tuner-lamps.png" alt="Lampen"><br><b>Lampen</b><br>Notbremsleuchte und Warnblinker, für alle Autos auf einmal</td>
<td width="50%" valign="top"><img src="docs/pictures/plate-designer.png" alt="Plate Designer"><br><b>Plate Designer</b><br>Eigene Kennzeichen mit geprägten Zeichen. Hake die Autos an, die sie bekommen</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/forza-characters.png" alt="Forza Characters"><br><b>Forza Characters</b><br>Deine eigene Person aus einer .glb als Fahrer oder Outfit, hier mit einer einfachen Testfigur</td>
<td width="50%" valign="top"><img src="docs/pictures/telemetry.png" alt="Telemetry & Setup"><br><b>Telemetry & Setup</b><br>Live-Daten des Spiels, Aufzeichnungen mit Ratschlägen und ein Setup-Rechner</td>
</tr>
</table>

> [!WARNING]
> Forza erlaubt keine geänderten Spieldateien: Der [Verhaltenskodex](https://support.forza.net/hc/en-us/articles/360035563914-Forza-Code-of-Conduct) nennt sie ausdrücklich, und der Schutz des Spiels verwarnt und sperrt Konten. Du nutzt das auf eigenes Risiko und nicht online. Torqsmith ändert nur Dateien und greift nicht in das laufende Spiel ein.

## Projekte und Notizen

Ein Projekt hält Modelle, Texturen, ihre Einstellungen und das zugehörige Auto in einer Datei zusammen. *Build Mod* macht aus FBX, OBJ und GLB Modelbins und aus Bildern Texturen, schreibt den Mod und prüft ihn. Auf Wunsch baut die App neu, sobald dein 3D-Programm speichert.

**Neben jedem Mod liegen zwei Dateien, die die App selbst schreibt.** Das gilt auch für die einzelnen Editoren, ohne Projekt:

```markdown
# Update.md                                # Error.md
- Added `scene/hood_a.modelbin`            - Datei, Datum und was nicht stimmt
- Changed `scene/car.carbin`               - Cause: warum es passiert
- Removed `textures/old.swatchbin`         - Solution: was zu tun ist
```

Erledigte Probleme wandern zu *solved*. Die Dateien liegen neben dem ZIP, nie darin. Ihr Text ist Englisch.

### Auto Carbin

Ein Auto zeigt nur Modelle, die in seiner `.carbin` stehen. Auto Carbin trägt sie für dich ein: Es liest alle Modelbins eines Autos, ordnet neue dem passenden Teil zu, übernimmt Knochen und Wetter-Schalter von verwandten Modellen ergänzt fehlende Materialien und berichtigt falsche Pfade. Es entfernt nie etwas, und deine übrigen Einstellungen bleiben.

## 3D Viewer

![3D Viewer](docs/pictures/3d-viewer.png)

### Woraus ein Teil besteht

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/forged-carbon.jpg" alt="Forged Carbon"><br><b>Forged Carbon</b><br>Gepresste Fasern, anhand der Textur des Autos von gewebtem Carbon unterschieden</td>
<td width="50%" valign="top"><img src="docs/pictures/wheel-close.jpg" alt="Felgen, Reifen und Bremsen"><br><b>Felgen, Reifen und Bremsen</b><br>Bremssättel, Scheiben, Profil und Flanke</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/interior.jpg" alt="Innenraum"><br><b>Innenraum</b><br>Leder, gewebtes und geschmiedetes Carbon, Instrumente und Embleme</td>
<td width="50%" valign="top"><img src="docs/pictures/back.jpg" alt="Von jeder Seite"><br><b>Von jeder Seite</b><br>Lichter, Auspuff, Spoiler und Diffusor</td>
</tr>
</table>

Klicke ein Teil an, und *Model Properties* nennt seine Oberfläche, zum Beispiel *Forged carbon* oder *Carbon fiber (woven)*, und listet seine Texturen auf.

> [!TIP]
> Viele Materialien benutzen Texturen, die in der gemeinsamen Bibliothek des Spiels liegen und nicht im Auto: Leder, Carbon, Reifen, manche Embleme. Wähle unter *Settings > Game folders* den Ordner des Spiels, dann lädt der Viewer die echten. Ohne ihn zeichnet er diese Oberflächen selbst und markiert die Texturen mit *only in the game*.

### Was du tun kannst

| Ansehen | Ändern | Exportieren |
| :-- | :-- | :-- |
| Auto-ZIPs, Ordner, `.modelbin`, `.carbin`, FBX, OBJ, GLB | Teile verschieben, drehen, skalieren | FBX, GLB, OBJ, PNG |
| Nebel, Regen, Schneefall, Schnee am Boden | UVs bearbeiten | UV-Kanäle, Farben, Texturen und LODs wählbar |
| Reifen, Werksfarben, Schäden | Materialien zuweisen | Nur die Auswahl oder alles |
| Skelett, Locators, Lichter, Kollisionsformen | Rückgängig und Wiederholen | Live-Vorschau mit Blender |
| Geteilte Ansicht: Original neben deinen Änderungen | Eine Datei oder alle speichern | |

![Die acht Szenen](docs/pictures/scenes.png)

Acht Szenen, in denen sich alles einzeln einstellen lässt: Himmel, Horizont, Boden, Raster, Spiegelung, Sonne, Schatten und Bildton.

<details>
<summary><b>Animationen</b></summary>

Öffne zuerst ein Auto, dann *Settings > Animation > Open animation*. `.clipd` und `.gr2` enthalten die Bewegung, `.skeld` das Skelett. Die Seite zeigt, wie viele Spuren einen Knochen des Autos gefunden haben und welche Knochen der Clip bewegt. Du kannst abspielen, anhalten, wiederholen und verlangsamen. Das Bild zeigt den Drehzahlmesser des Autos mit seiner eigenen Animation.

</details>

## Light Editor

![Light Editor](docs/pictures/light-editor.png)

Cockpit-Licht, einzelne Lichter und Streifen am Auto, mit Farben, Verläufen und Mustern. Auch die Farben der eigenen Lampen des Autos lassen sich ändern. Du bekommst immer ein neues ZIP, das Original bleibt unberührt.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/lamps.png" alt="Lamps: eigene Lampen"><br><b>Lamps: eigene Lampen</b><br>Funktionierendes Licht für selbst gebaute Scheinwerfer und Rücklichter. Es sind Kopien der eigenen Lichter des Autos, und sie schalten mit ihnen.</td>
</tr>
</table>

## Lampen, Displays und Lacke

Jede Seite ändert eine Sache am Auto, zeigt sie in 3D und speichert sie ins Auto. Die Dateien werden richtig geschrieben und wieder gelesen, im Spiel sind sie noch nicht ausprobiert.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/lamp-glass.png" alt="Lamp Glass"><br><b>Lamp Glass</b><br>Farbe des Glases und der Lampe dahinter, für Scheinwerfer, Rückfahrlicht, Rücklichter und mehr.</td>
<td width="50%" valign="top"><img src="docs/pictures/license-plate.png" alt="License Plate"><br><b>License Plate</b><br>Lichter ums Nummernschild: Anordnung, Farben, Helligkeit und Reichweite.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/display-lights.png" alt="Display Lights"><br><b>Display Lights</b><br>Schaltblitze, Ziffern und Bilder in den Displays und am Lenkrad.</td>
<td width="50%" valign="top"><img src="docs/pictures/interior-paint.png" alt="Interior Paint"><br><b>Interior Paint</b><br>Der Innenraum folgt dem Lack der Haube oder bekommt Leder, Alcantara, Stoff, Carbon, Holz oder jeden Lack des Spiels.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/rim-paint.png" alt="Rim Paint"><br><b>Rim Paint</b><br>Jeder Lack des Spiels für die Felgen, von matt bis Chrom und Camouflage.</td>
</tr>
</table>

## Livery

![Livery](docs/pictures/livery.png)

Öffnet und speichert Vinylgruppen (`C_group`), Lackierungen ganzer Autos (`C_livery`) und `.3so`-Projekte.

- **Zeichnen:** Formen, Stift, Linien, Kurven, gefüllte Flächen, Bilder als Formen
- **Eigene Bilder:** jedes Bild aufs Auto setzen und in 3D mit einem Klick verschieben. Fürs Spiel wird es aus Formen gebaut
- **Anordnen:** Ebenen, Gruppen, Masken, Ausrichten, Verteilen, Einrasten, Kopieren zwischen den Seiten
- **Ansehen:** jede Änderung sofort auf einem 3D-Auto
- **Exportieren:** für das Spiel, als SVG oder direkt in Spielstände der Microsoft-Store-Version (FH3, FH4, FH5, FM7) und von Azimuth (FH2, FH3, FM5, FM6)

Seiten, die du nicht änderst, bleiben Byte für Byte gleich. Vor dem Schreiben liest die App die neue Datei zur Kontrolle wieder ein und vergleicht sie. Vom Ersteller gesperrte Lackierungen werden nicht geöffnet.

## Wheel Maker

![Wheel Maker](docs/pictures/wheel-maker.png)

Macht aus einem Felgenmodell (FBX, OBJ oder GLB) einen Ersatz für eine Serienfelge aus Forza Horizon 6. Er findet die Achse, teilt die Felge in Zonen, ergänzt Oberflächen, Logos, Gravuren und gebackene Schatten und gestaltet das Menübild mit deinem eigenen Text.

Die Liste nennt alle 527 Felgen von Forza Horizon 6. Sind die Spielordner eingestellt, öffnen sich die Felgen von Forza Horizon 5 und 6 in 3D, und aus einer von Forza Horizon 5 lässt sich eine neue Felge für 6 machen.

## Assistant

![Assistant](docs/pictures/assistant.png)

Chatte mit Claude, Codex oder Gemini oder gib ihnen eine Liste von Aufgaben für deinen Mod. Die Seite startet das Kommandozeilenprogramm des Anbieters mit deinem eigenen Konto; Torqsmith speichert keine Schlüssel. Verbindest du einen Obsidian-Vault, landen Chats, Aufgaben und gespeicherte Dateien dort als Notizen. Das Bild zeigt ein Beispiel.

> [!NOTE]
> Was du schreibst und die Dateien, die der Assistent liest, gehen an diesen Anbieter. Dateien ändert er nur, wenn du es erlaubst.

## Auto-Datenbank und Spielstände

| Werkzeug | Zweck |
| :-- | :-- |
| Car Editor | Preise, Motorumbauten, Leistung, Felgen, Reifen, Fahrwerk, Widebody-Kits |
| DB Browser | Alle Tabellen, mit Suche, Filtern und SQL |
| Merge Database | Überträgt deine Änderungen auf eine neue Spielversion |
| Save Editor | Credits, Skillpunkte, Wheelspins, Einstellungen und Garage eines entschlüsselten FH6-Spielstands oder eines FH2-Spielstands von Azimuth |
| Animation Swap | Tür-, Hauben-, Flügel- und Fahrwerksanimationen aus einem anderen Auto |

> [!WARNING]
> Mit geänderten Spielständen oder Datenbanken online zu spielen kann zu einer Sperre führen. Behalte Kopien deiner Originale.

## Alle Werkzeuge

<table>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/carbin-editor.png" alt="Carbin Editor"><br><b>Carbin Editor</b><br>Teile, Modelle, Pfade und Wetter-Schalter eines Autos</td>
<td width="50%" valign="top"><img src="docs/pictures/modelbin-editor.png" alt="Modelbin Editor"><br><b>Modelbin Editor</b><br>Meshes, Materialien und LOD-Schalter</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/pictures/lights-editor.png" alt="Lights Editor"><br><b>Lights Editor</b><br>Die Lampen eines Autos und ihre Einstellungen, Wert für Wert</td>
<td width="50%" valign="top"><img src="docs/pictures/home.png" alt="Alles in einer App"><br><b>Alles in einer App</b><br>Suche, letzte Dateien und deine angehefteten Werkzeuge</td>
</tr>
</table>

| Werkzeug | Zweck |
| :-- | :-- |
| Manufacturer Colors | Werksfarben |
| Physics Definition Creator | Kollisionsformen |
| Modelbin Creator | Baut Modelbins aus FBX, OBJ und GLB und berechnet die niedrigeren Detailstufen |
| Conversion Tool | Wandelt Autos und Modelle zwischen Spielen um, kopiert fehlende Materialien mit und ergänzt Vertexdaten, die die Shader brauchen |
| Swatchbin Editor | Zeigt, erstellt und ersetzt Texturen (BC1, BC3, BC4, BC5, BC7), auch einzelne Seiten einer Cube-Map oder Schichten eines Volumens |
| Material Extractor, Materials & Shaders, FXB Editor | Materialien, Shader-Werte und Effekte |
| Mod Validator | Findet Fehler, bevor das Spiel es tut, mit einer Lösung für jeden |
| Zip Viewer | Öffnet, entpackt und baut die ZIPs des Spiels, auch mit LZX |
| Texture Baker, Batch Tool, Backups | Normal Maps aus feinen Modellen, viele Dateien auf einmal und jede Kopie, die die App gemacht hat |
| BXML Editor, Car Scene XML, String Tables | XML- und Textdateien |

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
| `.clipd`, `.skeld` | Animationen und Skelette | ja, siehe Grenzen | ja, siehe Grenzen |
| `.gr2` | Animationen | ja, siehe Grenzen | nein |
| `.slt`, `.sqlite`, `.db` | Auto-Datenbank, entschlüsselt | ja | ja |
| `C_ProfileData` | Spielstand aus FH6, entschlüsselt | ja | ja |
| `commit` mit `data` | Spielstand aus FH2 (Azimuth) | ja | ja |
| `.fbx`, `.obj`, `.glb` | Modelle aus 3D-Programmen | ja | ja |

## Deine Dateien sind sicher

- Bevor die App eine Datei überschreibt, legt sie ein Backup in ihrem Einstellungsordner an. Klappt das Backup nicht, wird nichts geschrieben.
- Der Light Editor und der Wheel Maker erzeugen immer eine neue Datei.
- Alles passiert auf deinem Computer. Ins Internet geht die App nur für die Updateprüfung. Der Assistant startet ein Programm seines Anbieters, das deine Fragen und die gelesenen Dateien dorthin sendet.

## Tastenkürzel und Befehlszeile

Cmd+K (Strg+K unter Windows und Linux) sucht Werkzeuge und Dateien, F1 zeigt alle Tastenkürzel.

```text
torqsmith [DATEI]                          Fenster öffnen
torqsmith --info DATEI                     Modelle, Meshes und Texturen auflisten
torqsmith --export-obj ZIEL.obj DATEI      sichtbares Modell exportieren
torqsmith --render ZIEL.png DATEI [SZENE]  Bild der 3D-Ansicht speichern
torqsmith --extract ORDNER DATEI.zip       Auto-Archiv entpacken
```

`TORQSMITH_CAMERA=yaw,pitch,distance,x,y,z` und `TORQSMITH_SIZE=width,height` bestimmen die Ansicht von `--render`. So sind die Nahaufnahmen auf dieser Seite entstanden.

## Bekannte Grenzen

> [!NOTE]
> Dies ist eine Beta. Was nicht getestet ist, steht hier offen.

- **Andere Spiele:** In GTA, Assetto Corsa, BeamNG.drive, ETS 2, ATS, Minecraft, Garry's Mod, Arma 3, DayZ und Cyberpunk 2077 ist noch nichts ausprobiert. Fahrwerte werden nach Erfahrung umgerechnet und brauchen Feinabstimmung.
- **Neu in 0.10.0:** Game Tuner, Forza Characters, Mod Maker, Map Maker, die Animationen und die GTA-6-Seite für Kleidung, Bewegungen und Sounds sind nicht in den Spielen ausprobiert. Die GTA-6-Seite lief noch nie mit einer Kopie des Spiels. Forza Characters ist nicht mit einer Figurendatei des Spiels geprüft.
- Karten von GTA 5 werden als Text (`.ymap.xml`) geöffnet und gespeichert, nicht als binäre `.ymap`. Animationen für GTA 5 (`.ycd`), Karten für GTA 4 und Archive für Cyberpunk 2077 lassen sich noch nicht schreiben.
- Motorsounds sind einfache Schleifen aus der App, keine Aufnahmen.

- Getestet mit einem vollständigen Auto-Mod für Forza Horizon 6 und mit Dateien, die das ursprüngliche C#-Programm für neun Spiele erzeugt hat, noch nicht mit vielen echten Spieldateien.
- Der 3D Viewer führt die Shader des Spiels nicht aus. Er zeichnet Oberflächen aus ihren Texturen und Werten; das Bild kommt dem Spiel nahe, ist aber nicht identisch.
- Verschlüsselte Dateien direkt aus dem Spielordner lassen sich nicht lesen.
- Verschlüsselte Spielstände und Datenbanken müssen zuerst mit dem originalen Forza Mod Tool unter Windows entschlüsselt und dort wieder verschlüsselt werden.
- ZIPs mit Methode 22 sind mit Schlüsseln des Spiels verschlüsselt. Torqsmith enthält keine Schlüssel und kann sie deshalb nicht öffnen.
- Xbox-Texturen: Ein neues Bild braucht eine vorhandene Xbox-Textur, deren Größe und Format es übernimmt.
- Autolackierungen, Schäden und die Lichter eigener Lampenmodelle sind nur mit selbst gebauten Dateien getestet, nicht mit Dateien aus dem Spiel oder im Spiel.
- Lackierungen lassen sich direkt in Spielstände der Microsoft-Store-Version und von Azimuth speichern. Die Spielstände von FH6 und der Steam-Versionen sind nicht öffentlich beschrieben; nimm dort *Export for the game*.
- Bei gepackten `.gr2` von Konsolen probiert die App alle bekannten Byte-Reihenfolgen. Ergibt keine lesbare Daten, sagt sie es.
- Der Save Editor, das Speichern in einen Spielstand, das Mitkopieren von Materialien, gepackte `.gr2` und Xbox-Texturen sind nur mit selbst gebauten Dateien getestet.
- Auto Carbin wählt das Teil eines neuen Modells nach dem Dateinamen, prüfe es also.
- Der Assistant folgt den Anleitungen der drei Programme, wurde aber noch nicht mit einem echten Konto ausprobiert.
- Shader kann das Conversion Tool nicht umwandeln. Fehlt der Shader eines Materials im Zielspiel, nimmt es dort das ähnlichste Material und schreibt das ins Protokoll.
- Die Pakete für Linux und Windows entstehen auf einem Mac. Die Tests laufen auch auf Linux- und Windows-Rechnern von GitHub, aber das Fenster hat noch niemand auf einem echten PC mit diesen Systemen benutzt. Schreib bitte, wie es läuft.
- Das Windows-Programm hat kein Zertifikat, deshalb warnt SmartScreen vor dem ersten Start. Das Fenster ist dort nicht durchsichtig.
- Die Skripte für San Andreas liefen in einem Test mit nachgebauten Spielfunktionen, nicht im Spiel. Der Figuren-Browser wurde mit eigens gemachten Dateien getestet.
- Die Mac-App hat kein Apple-Zertifikat, deshalb fragt macOS vor dem ersten Start nach.

## Für Entwickler

Der komplette Quelltext liegt in diesem Repository: rund 155.000 eigene Zeilen Rust und eine kleine C++-Brücke für Animationen. Zur Laufzeit wird nichts nachgeladen, und es gibt keine geschlossenen Teile.

### Selbst bauen

Du brauchst [Rust](https://rustup.rs), auf dem Mac dazu die Xcode Command Line Tools, unter Linux einen C-Compiler, unter Windows die C++-Werkzeuge von Visual Studio.

```bash
git clone https://github.com/Justyyin/Torqsmith.git
```

```bash
cd Torqsmith
```

Mac:

```bash
./mac/build.sh
```

Linux:

```bash
./linux/build.sh
```

Windows:

```bash
powershell -ExecutionPolicy Bypass -File windows/build.ps1
```

Das Ergebnis liegt in `dist`. Tests: `cargo test`. Ohne Fenster: `torqsmith --help`.

### Wie es zusammenhängt

```mermaid
flowchart LR
    mac["mac"] --> viewer
    windows["windows"] --> viewer
    linux["linux"] --> viewer["core/viewer<br>Fenster, Seiten, 3D-Ansicht"]
    viewer --> formats["core/formats<br>Dateiformate"]
    viewer --> gamedb["core/gamedb<br>Auto-Datenbank"]
    viewer --> livery["core/livery<br>Lackierungen"]
    viewer --> gta6["core/gta6<br>GTA VI"]
    viewer --> acl["core/acl<br>Animationen"]
```

<details>
<summary><b>Aufbau</b></summary>

| Ordner | Inhalt |
| --- | --- |
| `core/formats` | Dateiformate: lesen, schreiben, umwandeln, prüfen. Kennt weder Fenster noch Grafikkarte |
| `core/gamedb` | Die Auto-Datenbank: ansehen, ändern, zusammenführen |
| `core/livery` | Lackierungen und Vinylgruppen (AGPL-3.0) |
| `core/gta6` | Der Motor für GTA VI, mit Code anderer Projekte in `vendor` (GPL-3.0) |
| `core/acl` | Liest komprimierte Animationen (C++, MIT) |
| `core/viewer` | Fenster, Seiten, 3D-Ansicht, Befehlszeile, Hilfetexte |
| `mac`, `linux`, `windows` | Kleine Startprogramme mit dem, was sich je System unterscheidet, und das Packen |
| `tools/reference` | Erzeugt die Testdateien mit dem ursprünglichen C#-Code |

`mac`, `linux` und `windows` benutzen `core/viewer`, und das benutzt die anderen Teile. Nie umgekehrt. Deshalb lassen sich die Formate auch in anderen Programmen verwenden.

</details>

<details>
<summary><b>Der Weg eines Autos durch das Programm</b></summary>

1. `formats/zip.rs` öffnet das Archiv und entpackt einzelne Dateien, auch LZX.
2. `formats/scene.rs` sucht die `.carbin` und liest, welche Modelle zum Auto gehören (`carbin.rs`) und wo sie sitzen.
3. `formats/bundle.rs` öffnet den Container jeder `.modelbin`; `model.rs` liest Meshes und Knochen, `material.rs` die Oberflächen.
4. `viewer/loader.rs` lädt die Texturen auf mehreren Threads, damit das Fenster bedienbar bleibt.
5. `viewer/view.rs` entscheidet, was sichtbar ist, `render.rs` zeichnet es mit wgpu, `shader.wgsl` macht Licht, Spiegelung und Wetter.
6. Beim Speichern ändern `edit.rs` und `formats/transform.rs` nur die Bytes, die zur Änderung gehören.

</details>

<details>
<summary><b>Was liegt wo</b></summary>

| Du willst ändern | Hier nachsehen |
| --- | --- |
| Aussehen der App, Farben, Knöpfe | `viewer/src/theme.rs` |
| Rückgängig, Dialoge, Eingabefelder für alle Seiten | `viewer/src/kit.rs` |
| Menü, Suchwörter, welches Werkzeug welche Datei öffnet | `viewer/src/data.rs` |
| Szenen und Wetter | `viewer/src/view.rs`, `shader.wgsl` |
| Update.md und Error.md | `viewer/src/journal.rs` |
| Auto Carbin | `formats/src/autocarbin.rs`, `viewer/src/carbin_auto.rs` |
| Assistant und Obsidian | `viewer/src/assistant.rs`, `assistant_page.rs`, `vault.rs` |
| Light Editor | `viewer/src/neon_page.rs` und Ordner `neon_page`, `formats/src/neon.rs`, `stardots.rs`, `lamps.rs` |
| Dateien der Lackierungen | `livery/src/game.rs` (Vinylgruppe), `car.rs` (ganzes Auto), `project.rs` (`.3so`) |
| Lackierung auf dem Auto | `livery/src/sides.rs`, `viewer/src/livery_car.rs` |
| Animationen | `formats/src/animation.rs`, `viewer/src/motion_panel.rs` |
| Umwandeln zwischen Spielen | `formats/src/convert.rs` |
| Mods für andere Spiele | `formats/src/games`, `gtav`, `gtaiv`, `gtasa`, `viewer/src/games` |
| Car Studios, Physik und Licht | `viewer/src/studio`, `formats/src/games/drive.rs`, `sound.rs` |
| Updates | `viewer/src/update.rs` |

</details>

<details>
<summary><b>Regeln, denen der Code folgt</b></summary>

- **Eine Beschreibung für beide Richtungen.** `formats/codec.rs` beschreibt viele Formate nur einmal und nutzt das zum Lesen und Schreiben. So können beide nicht auseinanderlaufen.
- **Unbekanntes bleibt erhalten.** Was das Programm nicht versteht, wird aufbewahrt und unverändert zurückgeschrieben.
- **Kaputte Dateien ergeben eine Fehlermeldung, keinen Absturz.** Vor jedem Lesen wird die Länge geprüft.
- **Nichts vortäuschen.** Funktionen, die es noch nicht gibt, sind sichtbar, aber abgeschaltet.

</details>

<details>
<summary><b>Eine Seite hinzufügen</b></summary>

1. Schreibe einen Typ, der `ToolPage` aus `kit.rs` umsetzt: `show` zeichnet die Seite, `open` nimmt eine Datei an.
2. Trage ihn in `tool` in `app.rs` und in `TOOLS` in `data.rs` ein.
3. `page_tests.rs` zeichnet sie dann ohne Fenster. Mit `TORQSMITH_PICTURES=ordner` bekommst du ein Bild jeder Seite.

</details>

<details>
<summary><b>Tests</b></summary>

```bash
cargo test --workspace
```

Mehr als 1000 Tests laufen ohne das Spiel. Die Beispieldateien in `core/formats/tests/data` enthalten keine Spieldaten; das ursprüngliche C#-Programm hat sie geschrieben, und die Tests vergleichen beide Programme miteinander.

</details>

## Fragen

<details>
<summary><b>Windows warnt vor einem unbekannten Herausgeber.</b></summary>

Das Programm hat kein kostenpflichtiges Zertifikat. Klicke auf *Weitere Informationen* und *Trotzdem ausführen*. Das ist nur einmal nötig.

</details>

<details>
<summary><b>macOS sagt, der Entwickler lasse sich nicht prüfen.</b></summary>

Öffne *Systemeinstellungen > Datenschutz & Sicherheit* und klicke auf *Dennoch öffnen*. Das ist nur einmal nötig.

</details>

<details>
<summary><b>Eine Datei wird als verschlüsselt gemeldet.</b></summary>

Dateien direkt aus dem Spielordner sind das oft und bleiben zu. Nimm die Dateien eines Mods.

</details>

<details>
<summary><b>Die Lackierung liegt falsch auf dem Auto.</b></summary>

Nimm das Auto-ZIP des Spiels: Dessen Ordner `LiveryMasks` sagt, wohin jede Seite gehört. Andere Modelle werden nur grob bedeckt.

</details>

<details>
<summary><b>Ein gespeichertes Auto erscheint nicht im Spiel.</b></summary>

Prüfe es mit dem *Mod Validator* und behalte den Namen der Originaldatei.

</details>

<details>
<summary><b>Etwas ist kaputt oder fehlt.</b></summary>

Öffne bitte ein [Issue](https://github.com/Justyyin/Torqsmith/issues/new/choose) mit Spiel, Dateiname und dem, was du getan hast. Bitte keine Spieldateien anhängen.

</details>

## Credits und Lizenzen

Torqsmith wird von [Justyn](https://github.com/Justyyin) entwickelt · [justyin-dev.de](https://justyin-dev.de/)

Es baut auf der Arbeit anderer auf: ForzaTech Studio von D3FEKT, ForzaTools von Nenkai, Forschung von Doliman100, Tests von DYXiCZ, das [Forza Mod Tool](https://github.com/HTTPJXRDN/Forza-Mod-Tool) von JXRDN und Draff (mit Erlaubnis) und [Forza Livery Studio](https://github.com/Arstz/ForzaLiveryStudio) von Arstz. Einzelheiten stehen in [third-party.txt](core/viewer/assets/third-party.txt).

- `core/gta6` steht unter der GPL-3.0. Die Lizenzdateien des verwendeten Codes liegen in [core/gta6/vendor](core/gta6/vendor) und in jedem Paket.
- Der übrige Code steht unter der [MIT-Lizenz](LICENSE), außer `core/livery` und `livery_page.rs` und `livery_car.rs` in `core/viewer/src`; diese stehen unter der [AGPL-3.0](core/livery/LICENSE).
- Die fertige App enthält alles davon und wird deshalb unter der AGPL-3.0 weitergegeben.

Forza, Forza Horizon und Forza Motorsport sind Marken von Microsoft. Alle anderen Spielnamen gehören ihren Inhabern. Torqsmith steht mit keinem von ihnen in Verbindung.

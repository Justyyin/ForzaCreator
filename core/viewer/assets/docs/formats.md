# File formats

What ForzaCreator can read and write, and how far that has been tested.

| Format | Read | Write | Notes |
|---|---|---|---|
| `.zip` | yes | yes | Methods 0, 8 and 21 (LZX). Method 22 is unknown |
| MiniZip | yes | no | Tracks and world data |
| `.modelbin`, `.carbin` | yes | yes | FM5 to FM2023, FH2 to FH6 |
| `.swatchbin`, `.dds` | yes | yes | PC and Xbox One |
| `.materialbin`, `.fxb` | yes | in part | Values, but no new shaders |
| Lights, colors, physics | yes | yes | |
| `.bxml`, `.xml`, `.str` | yes | yes | |
| `.gr2` | yes | no | Animations for the preview |
| `.clipd`, `.skeld` | yes | yes | Reading tested with a real FH6 car, writing with files made for the test only |
| `gamedb.slt` | yes | yes | FH2, FH5 and FH6, decrypted |
| `C_group`, `C_livery`, `.3so` | yes | yes | |

Encrypted files and the containers of the Steam version of FH6 cannot be opened.

The tests use files that were made for them. Files of the games are not part of the project, and not every car and track has been tried. If one does not open, send a bug report from the Support page.

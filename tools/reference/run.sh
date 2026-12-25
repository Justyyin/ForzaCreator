#!/bin/bash
# Writes the test files in core/formats/tests/data anew with the original C# code.
# Usage: tools/reference/run.sh SOURCE [OUTPUT]
#   SOURCE  folder that contains ForzaTechStudio.sln
#   OUTPUT  default: core/formats/tests/data
# Needs the .NET 9 SDK (dotnet) and python3. SOURCE is only read; the work happens in a temporary copy.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
source_folder="$(cd "$1" && pwd)"
output="${2:-$here/../../core/formats/tests/data}"
mkdir -p "$output"
output="$(cd "$output" && pwd)"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

for project in DurangoTypes ForzaTools.Bundles ForzaTools.Shared; do
    rsync -a --exclude bin --exclude obj "$source_folder/$project" "$work/"
done
mkdir -p "$work/ForzaTechStudio" "$work/gen"
for folder in Services Models Interop ViewModels; do
    rsync -a "$source_folder/ForzaTechStudio/$folder" "$work/ForzaTechStudio/"
done
# The Windows projects ask for .NET 10; version 9 is enough for this.
find "$work" -name '*.csproj' -exec sed -i.bak 's/net10\.0/net9.0/g' {} +
cp "$here/gen.csproj" "$here/Program.cs" "$work/gen/"

# Two places need Windows and are not used here.
python3 - "$work/ForzaTechStudio/Services" <<'PYTHON'
import re, sys
folder = sys.argv[1]
path = folder + "/SettingsService.cs"
text = open(path, encoding="utf-8-sig").read()
start = text.index("        public async Task MigrateFromUwpSettingsAsync")
depth = 0
for end in range(text.index("{", start), len(text)):
    depth += (text[end] == "{") - (text[end] == "}")
    if depth == 0:
        break
open(path, "w", encoding="utf-8").write(text[:start] + text[end + 1:])
path = folder + "/SwatchbinService.cs"
text = open(path, encoding="utf-8-sig").read()
text = re.sub(r"using var fileStream = File\.OpenRead\(imagePath\);.*?AsBuffer\(pixelData\)\);",
              "uint width = 0, height = 0; byte[] pixelData = new byte[0];", text, flags=re.S)
open(path, "w", encoding="utf-8").write(text)

# Some formats live inside view models, which need WinUI. Only the plain classes are taken out.
def extract(view_model, start, target):
    text = open(folder + "/../ViewModels/" + view_model, encoding="utf-8-sig").read()
    body = text[text.index(start):]
    usings = "using System; using System.Collections.Generic; using System.IO; using System.Linq; using System.Text;\n"
    open(folder + "/" + target, "w", encoding="utf-8").write(usings + "namespace ForzaTechStudio.ViewModels {\n" + body)
extract("StringTablesViewModel.cs", "internal static class StrFileParser", "StrFile.cs")
PYTHON

rm -rf "$work/ForzaTechStudio/ViewModels"
cd "$work/gen"
dotnet run -- "$output" 2>&1 | grep -v warning

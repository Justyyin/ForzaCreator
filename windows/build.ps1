# Builds dist\torqsmith-windows-x86_64.zip on Windows. It needs Rust (https://rustup.rs) with the C++ build tools.
# Start it with: powershell -ExecutionPolicy Bypass -File windows\build.ps1
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked -p torqsmith-windows
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$out = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
$name = "torqsmith-windows-x86_64"
$folder = "dist\$name"
if (Test-Path $folder) { Remove-Item -Recurse $folder }
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item "$out\release\Torqsmith.exe", "LICENSE", "core\viewer\assets\third-party.txt" $folder
Copy-Item "core\livery\LICENSE" "$folder\LICENSE-AGPL.txt"
Copy-Item "core\viewer\assets\fonts\Inter-LICENSE.txt" "$folder\LICENSE-Inter.txt"
Get-ChildItem "core\gta6\vendor\*\LICENSE", "core\gta6\vendor\*\THIRD_PARTY_NOTICES.md" | ForEach-Object { "`n===== $($_.Directory.Name)/$($_.Name) =====`n"; Get-Content $_ } | Set-Content -Encoding utf8 "$folder\LICENSE-GTA6.txt"
Compress-Archive -Force -Path $folder -DestinationPath "dist\$name.zip"
Write-Host "Done: dist\$name.zip"

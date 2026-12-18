$ErrorActionPreference = 'Stop'
$dirs = @(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR }; "$PWD/candidate/target"; "$PWD/candidate/apps/desktop/src-tauri/target")
$bins = @(foreach ($d in $dirs) { foreach ($n in @('tomo-desktop.exe','TOMO3D.exe')) { $p = Join-Path $d "release/$n"; if (Test-Path $p) { (Resolve-Path $p).Path } } }) | Sort-Object -Unique
if (@($bins).Count -ne 1) { throw "Expected one release exe: $bins" }
$exe = @($bins)[0]
Get-FileHash -Algorithm SHA256 $exe | ConvertTo-Json | Set-Content evidence/executable.json
node "$PSScriptRoot/run-windows-ipc.mjs" $exe "$env:RUNNER_TEMP/portable.json" evidence/session.json
if ($LASTEXITCODE -ne 0) { throw 'Session IPC via direct WebView failed' }
node "$PSScriptRoot/run-windows-legacy-ipc.mjs" $exe $PSScriptRoot evidence/archive.json
if ($LASTEXITCODE -ne 0) { throw 'Archive IPC via direct WebView failed' }

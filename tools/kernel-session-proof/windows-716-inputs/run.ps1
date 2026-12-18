$ErrorActionPreference = 'Stop'
$dirs = @(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR }; "$PWD/candidate/target"; "$PWD/candidate/apps/desktop/src-tauri/target")
$bins = @(foreach ($d in $dirs) { foreach ($n in @('tomo-desktop.exe','TOMO3D.exe')) { $p = Join-Path $d "release/$n"; if (Test-Path $p) { (Resolve-Path $p).Path } } }) | Sort-Object -Unique
if (@($bins).Count -ne 1) { throw "Expected one release exe: $bins" }
$exe = @($bins)[0]
Get-FileHash -Algorithm SHA256 $exe | ConvertTo-Json | Set-Content evidence/executable.json
if (-not $env:TOMO_NATIVE_DRIVER -or -not (Test-Path -LiteralPath $env:TOMO_NATIVE_DRIVER -PathType Leaf)) { throw 'Verified EdgeDriver path is missing' }
$driver = Start-Process 'tauri-driver' -ArgumentList @('--port','4444','--native-driver',('"' + $env:TOMO_NATIVE_DRIVER + '"')) -RedirectStandardOutput evidence/driver.out -RedirectStandardError evidence/driver.err -PassThru
try {
  $ready = $false
  for ($i=0; $i -lt 40; $i++) {
    if ($driver.HasExited) { throw 'tauri-driver terminated' }
    try { $c = [Net.Sockets.TcpClient]::new('127.0.0.1',4444); $c.Dispose(); $ready=$true; break } catch { Start-Sleep -Milliseconds 250 }
  }
  if (-not $ready) { throw 'tauri-driver not ready' }
  node "$PSScriptRoot/run-windows-ipc.mjs" $exe "$env:RUNNER_TEMP/portable.json" evidence/session.json
  if ($LASTEXITCODE -ne 0) { throw 'Session IPC failed' }
  node "$PSScriptRoot/run-windows-legacy-ipc.mjs" $exe $PSScriptRoot evidence/archive.json
  if ($LASTEXITCODE -ne 0) { throw 'Archive IPC failed' }
} finally { Stop-Process -Id $driver.Id -ErrorAction SilentlyContinue }

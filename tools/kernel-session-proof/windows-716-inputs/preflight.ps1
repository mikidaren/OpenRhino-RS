$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Path evidence -Force | Out-Null
$repo = (Resolve-Path candidate).Path
$src = git -C $repo rev-parse HEAD
if ($LASTEXITCODE -ne 0 -or $src -ne '453544b19fa99fd0a8f95cdadb1e3efdf9791f7b') { throw "Unexpected product commit: $src" }
$tree = git -C $repo rev-parse 'HEAD^{tree}'
if ($LASTEXITCODE -ne 0 -or $tree -ne $env:TOMO_PROOF_TREE) { throw "Unexpected product tree: $tree" }
function Assert-Sha($path,$sha) { if ((Get-FileHash -Algorithm SHA256 $path).Hash.ToLowerInvariant() -ne $sha) { throw "Invalid SHA: $path" } }
$dir = $PSScriptRoot
Assert-Sha "$dir/run-windows-ipc.mjs" '8f4aeac1a4af953878cae96a12e262b30736df7d76d8731d7427cfd30606caee'
Assert-Sha "$dir/replay.mjs" '90896817516475e0d394d5d8a86c8df223af5e0bd1f95f44ebc44caa9cda815f'
Assert-Sha "$dir/run-windows-legacy-ipc.mjs" 'ac402ad9c7c03a96c68857a9a8e873359c47ed8a35847c3fbaeaa1d5d9f024df'
Assert-Sha "$dir/archive-cases.json" '8dc72bc32578e8c2ca7ef578065a2f9f699f81a0ac674afe2cd3d58eac95a3e8'
Assert-Sha "$dir/legacy-prism-records.json" '97514cdfce0ca6c90a795f4d4eb2e284171070b94277b59cc1a93781d8dd69ea'
$packed = [Convert]::FromBase64String((Get-Content "$dir/portable.json.gz.b64" -Raw))
$gz = [IO.Compression.GZipStream]::new([IO.MemoryStream]::new($packed),[IO.Compression.CompressionMode]::Decompress)
$f = [IO.File]::Create("$env:RUNNER_TEMP/portable.json")
try { $gz.CopyTo($f) } finally { $f.Dispose(); $gz.Dispose() }
Assert-Sha "$env:RUNNER_TEMP/portable.json" 'be5c8169d29866152e88a359cdb875920eca4d151ac13918e2a7c194a969abb3'
$apps = @(Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\*','HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\*' -ErrorAction SilentlyContinue | Where-Object { $_.name -match 'WebView2' -and $_.pv -match '^\d+\.\d+\.\d+\.\d+$' })
$versions = @($apps.pv | Sort-Object -Unique)
if ($versions.Count -ne 1 -or $versions[0] -eq '0.0.0.0') { throw "Unclear WebView2 versions: $versions" }
$path = Join-Path $env:EDGEWEBDRIVER 'msedgedriver.exe'
if (-not (Test-Path $path)) { throw "No bundled EdgeDriver: $path" }
$reported = & $path --version
if ($LASTEXITCODE -ne 0 -or $reported -notmatch '(\d+\.\d+\.\d+)\.\d+') { throw "Unknown EdgeDriver version: $reported" }
if (-not $versions[0].StartsWith($Matches[1]+'.')) { throw "EdgeDriver/WebView2 mismatch: $reported vs $versions" }
@{ product=$src; tree=$tree; driver=$reported; runtime=$versions[0]; image=$env:ImageVersion } | ConvertTo-Json | Set-Content evidence/runner.json
Split-Path $path | Out-File -Append -FilePath $env:GITHUB_PATH -Encoding utf8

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
$guid = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$keys = @(
  "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$guid",
  "HKCU:\Software\Microsoft\EdgeUpdate\Clients\$guid",
  "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$guid"
)
$diag = [ordered]@{ product=$src; tree=$tree; image=$env:ImageVersion }
function Read-WebViewKeys {
  foreach ($key in $keys) {
    $entry = Get-ItemProperty -LiteralPath $key -Name pv -ErrorAction SilentlyContinue
    $value = if ($null -ne $entry) { [string]$entry.pv } else { $null }
    [pscustomobject]@{ key=$key; pv=$value }
  }
}
function Read-Versions($entries) {
  $entries | ForEach-Object { $_.pv } | Where-Object { $_ -match '^\d+\.\d+\.\d+\.\d+$' -and $_ -ne '0.0.0.0' } | Sort-Object -Unique
}
function Save-Diag {
  $diag | ConvertTo-Json -Depth 6 | Set-Content evidence/runner.json
}
try {
  $diag.before = @(Read-WebViewKeys)
  $versions = @(Read-Versions $diag.before)
  Save-Diag
  if ($versions.Count -eq 0) {
    if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:GITHUB_REF -ne 'refs/heads/validation/716-windows-ipc-453544b19fa9') { throw 'Runtime bootstrap is restricted to the isolated GitHub-hosted Windows validation branch' }
    $dir = Join-Path $env:RUNNER_TEMP ('tomo-webview2-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $dir | Out-Null
    $bootstrap = Join-Path $dir 'MicrosoftEdgeWebview2Setup.exe'
    $uri = 'https://go.microsoft.com/fwlink/p/?LinkId=2124703'
    Invoke-WebRequest -Uri $uri -OutFile $bootstrap -TimeoutSec 90
    $signature = Get-AuthenticodeSignature -LiteralPath $bootstrap
    $signer = $signature.SignerCertificate
    $diag.bootstrap = [ordered]@{ uri=$uri; fileSha256=(Get-FileHash -Algorithm SHA256 $bootstrap).Hash; signatureStatus=[string]$signature.Status; signer=[string]$signer.Subject }
    Save-Diag
    if ($signature.Status -ne 'Valid' -or -not $signer -or $signer.Subject -notmatch '(^|,\s*)O=Microsoft Corporation(,|$)') { throw 'WebView2 bootstrapper signature is not valid Microsoft Authenticode' }
    $installer = Start-Process -FilePath $bootstrap -ArgumentList @('/silent','/install') -Wait -PassThru
    $diag.bootstrap.exitCode = $installer.ExitCode
    if ($installer.ExitCode -ne 0) { throw "Microsoft WebView2 bootstrapper failed: $($installer.ExitCode)" }
    for ($i = 0; $i -lt 15; $i++) {
      $diag.after = @(Read-WebViewKeys)
      $versions = @(Read-Versions $diag.after)
      if ($versions.Count -gt 0) { break }
      Start-Sleep -Seconds 2
    }
  }
  if ($versions.Count -ne 1) { throw "Expected one exact WebView2 version; found: $versions" }
  $diag.runtime = $versions[0]
  if (-not $env:EDGEWEBDRIVER) { throw 'EDGEWEBDRIVER is not set on hosted image' }
  $path = Join-Path $env:EDGEWEBDRIVER 'msedgedriver.exe'
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "No bundled EdgeDriver: $path" }
  $reported = (& $path --version | Out-String).Trim()
  $diag.driver = $reported
  if ($LASTEXITCODE -ne 0 -or $reported -notmatch '(\d+\.\d+\.\d+)\.\d+') { throw "Unknown EdgeDriver version: $reported" }
  if (-not $versions[0].StartsWith($Matches[1]+'.')) {
    if ($versions[0] -ne '158.0.4370.61') { throw "Unreviewed EdgeDriver/WebView2 mismatch: $reported vs $versions" }
    if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:GITHUB_REF -ne 'refs/heads/validation/716-windows-ipc-453544b19fa9') { throw 'Driver download is restricted to the isolated hosted Windows validation branch' }
    $driverDir = Join-Path $env:RUNNER_TEMP ('tomo-edgedriver-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $driverDir | Out-Null
    $zip = Join-Path $driverDir 'edgedriver_win64.zip'
    $driverUri = 'https://msedgedriver.microsoft.com/158.0.4370.61/edgedriver_win64.zip'
    Invoke-WebRequest -Uri $driverUri -OutFile $zip -TimeoutSec 90
    $diag.fallbackDriver = [ordered]@{ uri=$driverUri; zipSha256=(Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant() }
    Assert-Sha $zip '97ef03912a1308fe860711490bf71a03cb0c03e3aefc51c59f938f9b74677ed2'
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    $path = Join-Path $driverDir 'msedgedriver.exe'
    try {
      $entries = @($archive.Entries | Where-Object FullName -CEQ 'msedgedriver.exe')
      if ($entries.Count -ne 1 -or $entries[0].Length -ne 25269632) { throw 'Pinned driver archive does not contain its exact executable entry' }
      $source = $entries[0].Open()
      try {
        $dest = [IO.File]::Open($path,[IO.FileMode]::CreateNew)
        try { $source.CopyTo($dest) } finally { $dest.Dispose() }
      } finally { $source.Dispose() }
    } finally { $archive.Dispose() }
    Assert-Sha $path '09cd6c6d566746efbe2b32413d22a499c9811095b687e71010f37a993fbaf60b'
    $signature = Get-AuthenticodeSignature -LiteralPath $path
    $signer = $signature.SignerCertificate
    $diag.fallbackDriver.signatureStatus = [string]$signature.Status
    $diag.fallbackDriver.signer = [string]$signer.Subject
    if ($signature.Status -ne 'Valid' -or -not $signer -or $signer.Subject -notmatch '(^|,\s*)O=Microsoft Corporation(,|$)') { throw 'Pinned EdgeDriver does not have a valid Microsoft Authenticode signature' }
    $actual = (& $path --version | Out-String).Trim()
    $diag.fallbackDriver.version = $actual
    if ($LASTEXITCODE -ne 0 -or $actual -notmatch '^Microsoft Edge WebDriver 158\.0\.4370\.61(?:\s|$)') { throw "Pinned EdgeDriver version unavailable: $actual" }
    $diag.driver = $actual
  }
  "TOMO_NATIVE_DRIVER=$path" | Out-File -Append -FilePath $env:GITHUB_ENV -Encoding utf8
} finally {
  Save-Diag
}

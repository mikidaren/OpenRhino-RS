$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Path evidence -Force | Out-Null
$repo = (Resolve-Path candidate).Path
$src = git -C $repo rev-parse HEAD
if ($LASTEXITCODE -ne 0 -or $src -ne 'e844ace1511c5be7f65571ddb17384addb39ba95') { throw "Unexpected product commit: $src" }
$tree = git -C $repo rev-parse 'HEAD^{tree}'
if ($LASTEXITCODE -ne 0 -or $tree -ne $env:TOMO_PROOF_TREE) { throw "Unexpected product tree: $tree" }
function Assert-Sha($path,$sha) { if ((Get-FileHash -Algorithm SHA256 $path).Hash.ToLowerInvariant() -ne $sha) { throw "Invalid SHA: $path" } }
$dir = $PSScriptRoot
Assert-Sha "$dir/run-windows-ipc.mjs" '752c5b9f551615e3b43858e04c7dd09e88b104c3bd538916efad6393f9fd7c50'
Assert-Sha "$dir/local-webview-cdp.mjs" 'ac59a666a56d7b618be6b985bbf72398495ab7083bc31c619e04cf4ae6f08850'
Assert-Sha "$dir/replay.mjs" '90896817516475e0d394d5d8a86c8df223af5e0bd1f95f44ebc44caa9cda815f'
Assert-Sha "$dir/run-windows-legacy-ipc.mjs" '35c7b142931e33a96559cdcff042372ef818a2b9caba9644aa2e90e7599ebbaf'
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
  $diag.transport = 'windows-webview-registered-ipc-via-cdp'
} finally {
  Save-Diag
}

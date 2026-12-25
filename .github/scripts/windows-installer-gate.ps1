# Run only on an isolated Windows release runner. Never install onto a developer machine.
[CmdletBinding()]
param(
  [Parameter(Mandatory)][ValidateSet('Collect','Install','Uninstall')][string] $Mode,
  [Parameter(Mandatory)][string] $PackageDir,
  [ValidateSet('nsis','msi')][string] $Format,
  [string] $EvidenceDir
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
  throw 'This gate requires an ephemeral GitHub-hosted Windows runner.'
}
$config = Get-Content -LiteralPath 'apps/desktop/src-tauri/tauri.conf.json' -Raw | ConvertFrom-Json
$product = $config.productName
$version = $config.version
$commit = (git rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0 -or $commit -notmatch '^[a-f0-9]{40}$') { throw 'Invalid checkout identity' }
$expected = @{
  nsis = "${product}_${version}_x64-setup.exe"
  msi = "${product}_${version}_x64_en-US.msi"
}
function Get-Digest([string] $Path) {
  return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}
function Assert-PEVersion([string] $Path) {
  $v = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($Path).ProductVersion
  if ($v -cne $version -and -not ($version -match '^\d+\.\d+\.\d+$' -and $v -ceq "$version.0")) {
    throw "Wrong PE ProductVersion '$v'; wanted '$version': $Path"
  }
  return $v
}
function Read-MsiProduct([string] $Path) {
  $wi = New-Object -ComObject WindowsInstaller.Installer
  $db = $null; $view = $null; $properties = @{}
  try {
    $db = $wi.GetType().InvokeMember('OpenDatabase','InvokeMethod',$null,$wi,@($Path,0))
    $view = $db.GetType().InvokeMember('OpenView','InvokeMethod',$null,$db,@('SELECT `Property`, `Value` FROM `Property`'))
    [void]$view.GetType().InvokeMember('Execute','InvokeMethod',$null,$view,$null)
    while ($null -ne ($row = $view.GetType().InvokeMember('Fetch','InvokeMethod',$null,$view,$null))) {
      try {
        $key = $row.GetType().InvokeMember('StringData','GetProperty',$null,$row,@(1))
        $properties[$key] = $row.GetType().InvokeMember('StringData','GetProperty',$null,$row,@(2))
      } finally { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($row) }
    }
  } finally {
    if ($view) { [void]$view.GetType().InvokeMember('Close','InvokeMethod',$null,$view,$null); [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($view) }
    if ($db) { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($db) }
    [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($wi)
  }
  if ($properties.ProductName -cne $product -or -not $properties.ProductCode) {
    throw 'The MSI Product table does not identify the expected application.'
  }
  $msiVersion = $config.bundle.windows.wix.version
  if (-not $msiVersion) {
    # The WiX MSI version is numeric, even for a numeric build/prerelease.
    if ($version -notmatch '^(\d+\.\d+\.\d+)(?:[-+](\d+))?$') {
      throw "An explicit numeric bundle.windows.wix.version is required for $version"
    }
    $msiVersion = $Matches[1]
    if ($Matches[2]) { $msiVersion += '.' + $Matches[2] }
  }
  if ($properties.ProductVersion -cne $msiVersion) {
    throw "Wrong MSI ProductVersion '$($properties.ProductVersion)'; expected '$msiVersion'."
  }
  return $properties.ProductVersion
}
# Tauri CLI patches (and can sign) the main PE separately for NSS/MSI.
# Observe the executable INSIDE each real package; do not synthesize marker
# hashes or compare the installed image against the restored unsigned Cargo PE.
function Read-PackagedExe([string]$Kind,[System.IO.FileInfo]$File,[string]$Name,[int]$MarkerOffset) {
  $extract = Join-Path $env:RUNNER_TEMP "tomo3d-$Kind-payload"
  New-Item -ItemType Directory -Path $extract -ErrorAction Stop | Out-Null
  if ($Kind -eq 'nsis') {
    $seven = (Get-Command 7z.exe -ErrorAction Stop).Source
    & $seven x -y "-o$extract" "-ir!$Name" $File.FullName | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "Cannot extract the NSIS payload for $Name" }
  } else {
    $msi = Start-Process -FilePath (Join-Path $env:SystemRoot 'System32/msiexec.exe') -PassThru -ArgumentList "/a `"$($File.FullName)`" /qn /norestart TARGETDIR=`"$extract`""
    if (-not $msi.WaitForExit(300000)) { $msi.Kill($true); throw 'MSI administrative extraction timed out' }
    if ($msi.ExitCode -ne 0) { throw "MSI administrative extraction exit $($msi.ExitCode)" }
  }
  $items = @(Get-ChildItem -LiteralPath $extract -Filter $Name -File -Recurse)
  if ($items.Count -ne 1) { throw "Expected one $Name inside ${Kind}: found $($items.Count)" }
  $path = $items[0].FullName
  $type = if ($Kind -eq 'nsis') {'NSS'} else {'MSI'}
  $token = "__TAURI_BUNDLE_TYPE_VAR_$type"
  $stream = [IO.File]::OpenRead($path)
  try {
    [void]$stream.Seek($MarkerOffset, [IO.SeekOrigin]::Begin)
    $marker = [byte[]]::new($token.Length)
    $stream.ReadExactly($marker,0,$marker.Length)
    if ([Text.Encoding]::ASCII.GetString($marker) -cne $token) { throw "Incorrect Tauri bundle marker at build offset $MarkerOffset." }
  } finally { $stream.Dispose() }
  return @{name=$Name; productVersion=(Assert-PEVersion $path); bytes=$items[0].Length; sha256=(Get-Digest $path); marker=$token; offset=$MarkerOffset}
}
function Write-Json([object] $Value,[string] $Path) {
  $Value | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $Path -Encoding utf8NoBOM
}
if ($Mode -eq 'Collect') {
  $release = Join-Path $env:GITHUB_WORKSPACE 'target/release'
  $exe = (Get-Item -LiteralPath (Join-Path $release 'tomo-desktop.exe')).FullName
  # tauri-bundler 2.13.0 patches the first UNK occurrence, then restores
  # this unbundled PE. Read that exact offset in each independent package.
  $markerOffset = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe)).IndexOf('__TAURI_BUNDLE_TYPE_VAR_UNK',[StringComparison]::Ordinal)
  if ($markerOffset -lt 0) { throw 'Source Tauri PE has no expected bundle-type marker.' }
  $payload = @{ name='tomo-desktop.exe'; productVersion=(Assert-PEVersion $exe); sha256=(Get-Digest $exe) }
  $started = [DateTimeOffset]::Parse($env:TOMO_BUNDLE_STARTED).UtcDateTime
  New-Item -ItemType Directory -Path $PackageDir -ErrorAction Stop | Out-Null
  $packages = [ordered]@{}
  foreach ($kind in @('nsis','msi')) {
    $file = Get-Item -LiteralPath (Join-Path $release "bundle/$kind/$($expected[$kind])")
    if ($file.PSIsContainer -or $file.Length -le 1MB -or $file.LastWriteTimeUtc -lt $started.AddSeconds(-2)) {
      throw "Absent, stale, or undersized $kind installer: $file"
    }
    $v = if ($kind -eq 'nsis') { Assert-PEVersion $file.FullName } else { Read-MsiProduct $file.FullName }
    $packages[$kind] = @{ name=$file.Name; bytes=$file.Length; sha256=(Get-Digest $file.FullName); embeddedVersion=$v; payload=(Read-PackagedExe $kind $file $payload.name $markerOffset) }
    Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $PackageDir $file.Name)
  }
  Write-Json ([ordered]@{schema=1; commit=$commit; version=$version; product=$product; unbundledPayload=$payload; packages=$packages}) (Join-Path $PackageDir 'manifest.json')
  return
}
if (-not $Format -or -not $EvidenceDir) { throw 'A format and evidence directory are required.' }
if ($Mode -eq 'Install') {
  New-Item -ItemType Directory -Path $EvidenceDir -ErrorAction Stop | Out-Null
  Write-Json @{format=$Format; commit=$commit; runner=$env:RUNNER_NAME; event=$env:GITHUB_EVENT_NAME; os=[Environment]::OSVersion.VersionString; run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT} (Join-Path $EvidenceDir 'runner.json')
}
$manifest = Get-Content -LiteralPath (Join-Path $PackageDir 'manifest.json') -Raw | ConvertFrom-Json
if ($manifest.schema -ne 1 -or $manifest.commit -cne $commit -or $manifest.version -cne $version -or $manifest.product -cne $product) {
  throw 'Downloaded candidate does not match this checkout/version.'
}
$item = $manifest.packages.$Format
if ($item.name -cne $expected[$Format]) { throw 'Unexpected package name' }
$file = Get-Item -LiteralPath (Join-Path $PackageDir $expected[$Format])
if ($item.bytes -ne $file.Length -or $file.Length -le 1MB -or (Get-Digest $file.FullName) -cne $item.sha256) {
  throw "Wrong downloaded $Format installer bytes."
}
$embedded = if ($Format -eq 'nsis') { Assert-PEVersion $file.FullName } else { Read-MsiProduct $file.FullName }
if ($embedded -cne $item.embeddedVersion) { throw 'Downloaded package version changed.' }
$installRoot = Join-Path $env:RUNNER_TEMP "tomo3d-installed-$Format"
if ($Mode -eq 'Uninstall') {
  $previous = Get-Content -Raw -LiteralPath (Join-Path $EvidenceDir 'install.json') | ConvertFrom-Json
  if ($previous.status -cne 'installed-and-verified' -or $previous.installRoot -ine $installRoot -or $previous.installerSha256 -cne $item.sha256) {
    throw 'Cannot confirm this job owns the installation.'
  }
  $cleanup = [ordered]@{format=$Format; commit=$commit; status='failed'}
  try {
    if ($Format -eq 'msi') {
      $logPath = Join-Path $EvidenceDir 'uninstall-msi.log'
      $proc = Start-Process -FilePath (Join-Path $env:SystemRoot 'System32/msiexec.exe') -PassThru -ArgumentList "/x `"$($file.FullName)`" /qn /norestart /l*v `"$logPath`""
    } else {
      $uninstall = (Get-Item -LiteralPath (Join-Path $installRoot 'uninstall.exe')).FullName
      $proc = Start-Process -FilePath $uninstall -PassThru -ArgumentList "/S _?=$installRoot"
    }
    if (-not $proc.WaitForExit(120000)) { $proc.Kill($true); throw 'Uninstall timed out.' }
    $cleanup.exit = $proc.ExitCode
    if ($proc.ExitCode -ne 0 -or (Test-Path -LiteralPath $previous.installedExe)) { throw 'Uninstall did not remove the installed application.' }
    $cleanup.status='uninstalled-application-absent'
  } catch { $cleanup.error = $_.Exception.Message; throw }
  finally { Write-Json $cleanup (Join-Path $EvidenceDir 'uninstall.json') }
  return
}
if (Test-Path -LiteralPath $installRoot) { throw 'Install destination is not fresh.' }
$receipt = [ordered]@{ format=$Format; commit=$commit; version=$version; installer=$item.name; installerSha256=$item.sha256; installRoot=$installRoot; status='not-installed' }
try {
  if ($Format -eq 'nsis') {
    # NSIS requires /D= to be the final argument and its value is NOT quoted.
    $process = Start-Process -FilePath $file.FullName -ArgumentList "/S /D=$installRoot" -PassThru
  } else {
    $msiLog = Join-Path $EvidenceDir 'msiexec.log'
    $process = Start-Process -FilePath (Join-Path $env:SystemRoot 'System32/msiexec.exe') -ArgumentList "/i `"$($file.FullName)`" /qn /norestart INSTALLDIR=`"$installRoot`" /l*v `"$msiLog`"" -PassThru
  }
  if (-not $process.WaitForExit(300000)) {
    $process.Kill($true)
    throw "$Format installer did not exit within five minutes."
  }
  $receipt.installExit = $process.ExitCode
  if ($process.ExitCode -ne 0) { throw "$Format installer exit $($process.ExitCode); cold-launch verification requires a completed install." }
  # Verify the installed payload, not a binary in target/release or a cached app.
  $matchesHash = @(Get-ChildItem -LiteralPath $installRoot -Filter '*.exe' -File -Recurse | Where-Object { ($_.Name -ieq $item.payload.name) -and ($_.Length -eq $item.payload.bytes) -and ((Get-Digest $_.FullName) -ceq $item.payload.sha256) })
  if ($matchesHash.Count -ne 1) { throw "Expected one installed executable matching the built payload; got $($matchesHash.Count)." }
  $installed = $matchesHash[0].FullName
  $receipt.installedExe = $installed
  $receipt.packagedSha256 = $item.payload.sha256
  $receipt.installedSha256 = Get-Digest $installed
  $receipt.installedProductVersion = Assert-PEVersion $installed
  $receipt.status = 'installed-and-verified'
  "exe=$installed" >> $env:GITHUB_OUTPUT
  "commit=$commit" >> $env:GITHUB_OUTPUT
  "version=$version" >> $env:GITHUB_OUTPUT
} catch {
  $receipt.status = 'failed'
  $receipt.error = $_.Exception.Message
  throw
} finally {
  Write-Json $receipt (Join-Path $EvidenceDir 'install.json')
}

param([Parameter(Mandatory=$true)][string]$Candidate)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:GITHUB_REPOSITORY -ne 'mikidaren/OpenRhino-RS' -or
    $env:GITHUB_REF -ne 'refs/heads/validation/716-windows-ipc-453544b19fa9') {
  throw 'Only the isolated GitHub-hosted Windows validation job may send UI input.'
}
if (-not [Environment]::UserInteractive -or [Threading.Thread]::CurrentThread.GetApartmentState() -ne 'STA') {
  throw 'Windows UI proof requires an interactive STA runner.'
}
$exact = '38fa8e6749a68c0c4d7e9fafe117d52effb39b70'
$tree = '386f604ad6e2b59dfe55f01b4f7c7a0409e6668d'
if ((git -C $Candidate rev-parse HEAD) -ne $exact -or (git -C $Candidate rev-parse 'HEAD^{tree}') -ne $tree) {
  throw 'Unexpected candidate checkout.'
}
$exe = (Resolve-Path (Join-Path $Candidate 'target/release/tomo-desktop.exe')).Path
$evidence = (New-Item -ItemType Directory -Force (Join-Path $env:GITHUB_WORKSPACE 'evidence')).FullName
$receiptPath = Join-Path $evidence 'stock-ui.json'
$receipt = [ordered]@{ status = 'pending'; boundary = 'stock-windows-ui-keyboard-save'; commit = $exact; tree = $tree;
  exeSha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $exe).Hash.ToLowerInvariant();
  command = 'Box Width=4 Depth=3 Height=2'; stage = 'preflight' }
function Publish { $receipt | ConvertTo-Json -Depth 10 | Set-Content -Encoding UTF8 $receiptPath }
Publish
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class StockUiNative {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
  [DllImport("shell32.dll")] private static extern int SHGetKnownFolderPath(ref Guid id, uint flags, IntPtr token, out IntPtr path);
  public static string Downloads() {
    var id=new Guid("374DE290-123F-4565-9164-39C4925E467B");
    IntPtr path; int code=SHGetKnownFolderPath(ref id,0,IntPtr.Zero,out path);
    if(code<0) Marshal.ThrowExceptionForHR(code);
    try { return Marshal.PtrToStringUni(path); } finally { Marshal.FreeCoTaskMem(path); }
  }
}
'@
function Retry([int]$seconds,[ScriptBlock]$read,[string]$errorText) {
  $timer = [Diagnostics.Stopwatch]::StartNew()
  do {
    $v = & $read
    if ($null -ne $v -and $v -ne $false) { return $v }
    Start-Sleep -Milliseconds 250
  } while ($timer.Elapsed.TotalSeconds -lt $seconds)
  throw $errorText
}
function AssertAppForeground {
  $window = [StockUiNative]::GetForegroundWindow()
  [uint32]$owner=0
  [void][StockUiNative]::GetWindowThreadProcessId($window,[ref]$owner)
  if ($window -eq [IntPtr]::Zero -or $owner -ne $proc.Id) { throw 'Foreground HWND does not belong to the launched TOMO3D PID; no keys sent.' }
}
function SendOwnedKeys([string]$keys) {
  AssertAppForeground
  [Windows.Forms.SendKeys]::SendWait($keys)
}
function ReadCommandValue {
  $v=$null
  if (-not $command.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern,[ref]$v)) { throw 'Real command field lacks accessible ValuePattern' }
  return [string]$v.Current.Value
}
$downloads = [StockUiNative]::Downloads()
$null = New-Item -ItemType Directory -Force -Path $downloads
$before = @{}
Get-ChildItem -LiteralPath $downloads -File -Filter '*.tomo3d.json' | ForEach-Object { $before[$_.FullName]=$_.LastWriteTimeUtc.Ticks }
$proc = $null
$previousClipboard = $null
$clipboardTouched = $false
try {
  foreach ($key in 'WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS','WEBVIEW2_USER_DATA_FOLDER','WEBVIEW2_BROWSER_EXECUTABLE_FOLDER') {
    if ([Environment]::GetEnvironmentVariable($key,'Process')) { throw "Stock proof cannot inherit override $key." }
  }
  $receipt.stage='launch'; Publish
  $proc = Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe) -PassThru
  $hwnd = Retry 45 {
    $proc.Refresh()
    if ($proc.HasExited) { throw "Stock TOMO3D exited early: $($proc.ExitCode)" }
    if ($proc.MainWindowHandle -ne [IntPtr]::Zero -and $proc.MainWindowTitle -match '^TOMO3D') { $proc.MainWindowHandle }
  } 'Stock package did not expose the TOMO3D main HWND.'
  [uint32]$owner=0
  [void][StockUiNative]::GetWindowThreadProcessId($hwnd,[ref]$owner)
  if ($owner -ne $proc.Id) { throw 'Main HWND is not owned by launched executable.' }
  $receipt.pid=$proc.Id; $receipt.hwnd=$hwnd.ToInt64(); $receipt.stage='command-accessibility'; Publish
  $root=[Windows.Automation.AutomationElement]::FromHandle($hwnd)
  $edit = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Edit)
  $zhName = 'Rhino ' + [char]0x547D + [char]0x4EE4 + [char]0x8F93 + [char]0x5165
  $command = Retry 45 {
    $matches=@($root.FindAll([Windows.Automation.TreeScope]::Descendants,$edit) |
      Where-Object { $_.Current.Name -in @('Rhino command input',$zhName) -and -not $_.Current.IsOffscreen -and $_.Current.IsEnabled })
    if ($matches.Count -gt 1) { throw 'Ambiguous real Rhino command input.' }
    if ($matches.Count -eq 1) { $matches[0] }
  } 'No accessible Rhino command input under the product HWND.'
  $shell=New-Object -ComObject WScript.Shell
  if (-not $shell.AppActivate($proc.Id)) { throw 'Cannot activate the product PID.' }
  $command.SetFocus()
  $null = Retry 8 {
    $focused = [Windows.Automation.AutomationElement]::FocusedElement
    if ($focused -and [Windows.Automation.Automation]::Compare($focused,$command)) { $true }
  } 'Product command field did not get actual UI focus.'
  if ((ReadCommandValue) -ne '') { throw 'Expected empty command input on fresh startup.' }
  $previousClipboard=[Windows.Forms.Clipboard]::GetDataObject()
  [Windows.Forms.Clipboard]::SetText($receipt.command)
  $clipboardTouched=$true
  SendOwnedKeys '^v'
  $null = Retry 12 { if ((ReadCommandValue) -ceq $receipt.command) { $true } } 'Stock command field did not accept the pasted command; no Enter sent.'
  SendOwnedKeys '{ENTER}'
  $receipt.stage='wait-for-rust-box'; Publish
  $ack = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,'Created Rust Box.')
  $null = Retry 20 {
    if ($root.FindFirst([Windows.Automation.TreeScope]::Descendants,$ack) -and (ReadCommandValue) -eq '') { $true }
  } 'Stock UI did not report Created Rust Box; no Save sent.'
  $receipt.stage='save'; Publish
  SendOwnedKeys '^s'
  $file = Retry 35 {
    $new=@(Get-ChildItem -LiteralPath $downloads -File -Filter '*.tomo3d.json' | Where-Object {
      $_.Length -gt 0 -and (-not $before.ContainsKey($_.FullName) -or $before[$_.FullName] -ne $_.LastWriteTimeUtc.Ticks)
    })
    if ($new.Count -gt 1) { throw 'Multiple Downloads files changed; no unambiguous Save witness.' }
    if ($new.Count -eq 1) {
      try { $null=Get-Content -Raw -LiteralPath $new[0].FullName | ConvertFrom-Json -ErrorAction Stop; $new[0] } catch { }
    }
  } 'Stock Save did not yield a fresh JSON download in the known Downloads folder.'
  $receipt.stage='validate'; Publish
  $project=Get-Content -Raw -LiteralPath $file.FullName | ConvertFrom-Json
  $checkpoint=$project.kernelCheckpoint
  if ($project.app -cne 'TOMO3D' -or $project.schemaVersion -cne 'tomo3d.project.kernel-session/1' -or
      $checkpoint.format -cne 'tomo.kernel.session/1' -or [string]::IsNullOrWhiteSpace($checkpoint.documentId) -or $checkpoint.revision -ne 1 -or
      @($checkpoint.bodies).Count -ne 1 -or $checkpoint.undo.Count -ne 1 -or $checkpoint.undo[0].Count -ne 0 -or
      $checkpoint.redo.Count -ne 0 -or $project.projectMetadata.meshes.Count -ne 0 -or $project.projectMetadata.curves.Count -ne 0) {
    throw 'Stock Save lacks a standalone one-operation Rust checkpoint.'
  }
  $body=$checkpoint.bodies[0]
  if ($body.format -cne 'tomo.brep/1' -or $body.vertices.Count -ne 8 -or $body.edges.Count -ne 12 -or $body.faces.Count -ne 6 -or
      @($body.vertices.id | Sort-Object -Unique).Count -ne 8 -or @($body.edges.id | Sort-Object -Unique).Count -ne 12 -or
      @($body.faces.id | Sort-Object -Unique).Count -ne 6 -or $body.shell.faces.Count -ne 6) {
    throw 'Stock Save does not contain one canonical Box topology.'
  }
  $extents=@(); $coords=@()
  foreach($axis in 0..2) {
    $unique = @($body.vertices | ForEach-Object {[double]$_.point[$axis]} | Sort-Object -Unique)
    if ($unique.Count -ne 2) { throw 'Canonical vertices are not a rectangular Box.' }
    $coords += ,$unique
    $extents += $unique[1] - $unique[0]
  }
  $triples=@($body.vertices | ForEach-Object { '{0:R},{1:R},{2:R}' -f [double]$_.point[0],[double]$_.point[1],[double]$_.point[2] } | Sort-Object -Unique)
  if ($triples.Count -ne 8 -or [Math]::Abs($extents[0]-4) -gt 1e-9 -or [Math]::Abs($extents[1]-3) -gt 1e-9 -or [Math]::Abs($extents[2]-2) -gt 1e-9) {
    throw 'Canonical Box extents do not agree with exact 4 x 3 x 2 witness.'
  }
  $receipt.revision=1; $receipt.bodyCount=1; $receipt.undoFrames=1; $receipt.extents=$extents
  $receipt.volume=$extents[0]*$extents[1]*$extents[2]; $receipt.topology=@{ vertices=8; edges=12; faces=6 }
  $receipt.savedArchiveSha256=(Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
  Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $evidence 'stock-box.tomo3d.json')
  $receipt.status='pass'; $receipt.stage='complete'
  Publish
}
catch {
  $receipt.status='fail'; $receipt.error=$_.Exception.Message
  Publish
  throw
}
finally {
  if ($clipboardTouched) {
    if ($previousClipboard) { [Windows.Forms.Clipboard]::SetDataObject($previousClipboard) } else { [Windows.Forms.Clipboard]::Clear() }
  }
  if ($proc -and -not $proc.HasExited) { & "$env:SystemRoot/System32/taskkill.exe" /PID "$($proc.Id)" /T /F | Out-Null }
}

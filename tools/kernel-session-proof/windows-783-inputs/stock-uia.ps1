param([Parameter(Mandatory=$true)][string]$Candidate)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:GITHUB_REPOSITORY -ne 'mikidaren/OpenRhino-RS' -or
    $env:GITHUB_REF -ne 'refs/heads/validation/783-stock-windows-50031c1f5c51-witness2') {
  throw 'Only the isolated GitHub-hosted Windows validation job may send UI input.'
}
if (-not [Environment]::UserInteractive -or [Threading.Thread]::CurrentThread.GetApartmentState() -ne 'STA') {
  throw 'Windows UI proof requires an interactive STA runner.'
}
$exact = '50031c1f5c51475e831fe4032b36214ffbeed6ec'
$tree = '864efb255216b92057707b6d6a666a1a9f8117aa'
if ((git -C $Candidate rev-parse HEAD) -ne $exact -or (git -C $Candidate rev-parse 'HEAD^{tree}') -ne $tree) {
  throw 'Unexpected candidate checkout.'
}
$exe = (Resolve-Path (Join-Path $Candidate 'target/release/tomo-desktop.exe')).Path
$evidence = (New-Item -ItemType Directory -Force (Join-Path $env:GITHUB_WORKSPACE 'evidence')).FullName
$receiptPath = Join-Path $evidence 'stock-ui.json'
$receipt = [ordered]@{ status = 'pending'; boundary = 'stock-windows-uia-v2-box-cold-save-open-save'; commit = $exact; tree = $tree;
  exeSha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $exe).Hash.ToLowerInvariant();
  command = 'Box Width=4m Depth=3m Height=2m'; stage = 'preflight' }
function Publish { $receipt | ConvertTo-Json -Depth 10 | Set-Content -Encoding UTF8 $receiptPath }
Publish
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class StockUiNative {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr w, uint flags);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr w, System.Text.StringBuilder b, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr w, System.Text.StringBuilder b, int n);
  [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr w);
  [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr w);
  public delegate bool ChildCallback(IntPtr child, IntPtr data);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr w, ChildCallback callback, IntPtr data);
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left, top, right, bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct GuiThreadInfo {
    public uint Size, Flags;
    public IntPtr Active, Focus, Capture, MenuOwner, MoveSize, Caret;
    public Rect CaretBounds;
  }
  [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint id, ref GuiThreadInfo details);
  public static IntPtr NativeFocus(IntPtr dialog) {
    uint owner;
    uint thread=GetWindowThreadProcessId(dialog,out owner);
    var details=new GuiThreadInfo();
    details.Size=(uint)Marshal.SizeOf(typeof(GuiThreadInfo));
    return thread!=0 && GetGUIThreadInfo(thread,ref details) ? details.Focus : IntPtr.Zero;
  }
  public static IntPtr[] Children(IntPtr dialog, int max) {
    var result=new System.Collections.Generic.List<IntPtr>();
    EnumChildWindows(dialog,delegate(IntPtr child,IntPtr data) { result.Add(child); return result.Count<max; },IntPtr.Zero);
    return result.ToArray();
  }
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
    if ($null -ne $v -and ($v -isnot [bool] -or $v)) { return $v }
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
function SnapshotDownloads {
  $list=@{}
  Get-ChildItem -LiteralPath $downloads -File -Filter '*.tomo3d.json' | ForEach-Object {
    $list[$_.FullName]=[string]$_.LastWriteTimeUtc.Ticks+':'+$_.Length
  }
  return ,$list
}
function SaveStockProject {
  $previous=SnapshotDownloads
  SendOwnedKeys '^s'
  Retry 35 {
    $new=@(Get-ChildItem -LiteralPath $downloads -File -Filter '*.tomo3d.json' | Where-Object {
      $_.Length -gt 0 -and (-not $previous.ContainsKey($_.FullName) -or
        $previous[$_.FullName] -ne ([string]$_.LastWriteTimeUtc.Ticks+':'+$_.Length))
    })
    if ($new.Count -gt 1) { throw 'Multiple Downloads files changed; no unambiguous Save witness.' }
    if ($new.Count -eq 1) {
      try { $null=Get-Content -Raw -LiteralPath $new[0].FullName | ConvertFrom-Json -ErrorAction Stop; $new[0] } catch { }
    }
  } 'Stock Save did not yield a fresh JSON download.'
}
function StartStockApp {
  $script:proc=Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe) -PassThru
  $script:hwnd=Retry 45 {
    $proc.Refresh()
    if ($proc.HasExited) { throw "Stock TOMO3D exited early: $($proc.ExitCode)" }
    if ($proc.MainWindowHandle -ne [IntPtr]::Zero -and $proc.MainWindowTitle -match '^TOMO3D') { $proc.MainWindowHandle }
  } 'Stock executable did not expose the TOMO3D main HWND.'
  [uint32]$owner=0
  [void][StockUiNative]::GetWindowThreadProcessId($hwnd,[ref]$owner)
  if ($owner -ne $proc.Id) { throw 'Main HWND is not owned by launched executable.' }
  $script:root=[Windows.Automation.AutomationElement]::FromHandle($hwnd)
  $edit=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Edit)
  $zhName='Rhino '+[char]0x547D+[char]0x4EE4+[char]0x8F93+[char]0x5165
  $script:command=Retry 45 {
    $matches=@($root.FindAll([Windows.Automation.TreeScope]::Descendants,$edit) |
      Where-Object { $_.Current.Name -in @('Rhino command input',$zhName) -and -not $_.Current.IsOffscreen -and $_.Current.IsEnabled })
    if ($matches.Count -gt 1) { throw 'Ambiguous Rhino command input.' }
    if ($matches.Count -eq 1) { $matches[0] }
  } 'No Rhino command input under the owned HWND.'
  $shell=New-Object -ComObject WScript.Shell
  if (-not $shell.AppActivate($proc.Id)) { throw 'Cannot activate the product PID.' }
  $command.SetFocus()
  $null=Retry 8 {
    $f=[Windows.Automation.AutomationElement]::FocusedElement
    if ($f -and [Windows.Automation.Automation]::Compare($f,$command)) { $true }
  } 'Product command field did not get actual UI focus.'
  if ((ReadCommandValue) -ne '') { throw 'Expected an empty stock command input.' }
}
function WaitForAppMessage([string]$pattern) {
  $null=Retry 35 {
    $found=@($root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition) |
      Where-Object { $_.Current.Name -cmatch $pattern })
    if ($found.Count -gt 0 -and (ReadCommandValue) -eq '') { $true }
  } "UI did not report expected application result: $pattern"
}
function AssertOwnedCommonDialog {
  $window=[StockUiNative]::GetForegroundWindow()
  if ($window -eq [IntPtr]::Zero -or $window -eq $hwnd -or [StockUiNative]::GetAncestor($window,3) -ne $hwnd) { return }
  $class=[System.Text.StringBuilder]::new(256)
  [void][StockUiNative]::GetClassName($window,$class,$class.Capacity)
  if ($class.ToString() -ceq '#32770') { $window }
}
function AssertSameOpenDialog([IntPtr]$expected) {
  if ((AssertOwnedCommonDialog) -ne $expected) {
    throw 'Owned Open dialog is no longer the exact foreground HWND; no input sent.'
  }
}
function IsOwnedDialogElement($node,$dialogRoot) {
  for ($depth=0;$node -and $depth -lt 24;$depth++) {
    if ([Windows.Automation.Automation]::Compare($node,$dialogRoot)) { return $true }
    $node=[Windows.Automation.TreeWalker]::RawViewWalker.GetParent($node)
  }
  return $false
}
function AssertOwnedFocusedEdit($widget,$dialogRoot,[IntPtr]$dialog) {
  AssertSameOpenDialog $dialog
  $focused=[Windows.Automation.AutomationElement]::FocusedElement
  if (-not $focused -or -not [Windows.Automation.Automation]::Compare($focused,$widget) -or
      $focused.Current.ControlType -ne [Windows.Automation.ControlType]::Edit -or
      -not $focused.Current.HasKeyboardFocus -or -not $focused.Current.IsEnabled -or $focused.Current.IsOffscreen -or
      -not (IsOwnedDialogElement $focused $dialogRoot)) {
    throw 'No verified focused edit inside the owned Open dialog; no path input or submission.'
  }
}
function DescribeNative([IntPtr]$target) {
  if ($target -eq [IntPtr]::Zero) { return }
  [uint32]$owner=0
  $tid=[StockUiNative]::GetWindowThreadProcessId($target,[ref]$owner)
  $classBuffer=[System.Text.StringBuilder]::new(256)
  [void][StockUiNative]::GetClassName($target,$classBuffer,$classBuffer.Capacity)
  return [ordered]@{ hwnd=$target.ToInt64(); parent=([StockUiNative]::GetParent($target)).ToInt64()
    rootOwner=([StockUiNative]::GetAncestor($target,3)).ToInt64(); pid=$owner; tid=$tid
    class=$classBuffer.ToString(); controlId=[StockUiNative]::GetDlgCtrlID($target) }
}
function DescribeElement($node) {
  if (-not $node) { return }
  try {
    $label=$node.GetCurrentPropertyValue([Windows.Automation.AutomationElement]::LabeledByProperty,$true)
    $labelName=if ($label -is [Windows.Automation.AutomationElement]) { [string]$label.Current.Name } else { '' }
    $current=$node.Current
    return [ordered]@{ controlType=[string]$current.ControlType.ProgrammaticName; class=[string]$current.ClassName
      automationId=[string]$current.AutomationId; name=[string]$current.Name; accessKey=[string]$current.AccessKey
      label=$labelName; hasKeyboardFocus=[bool]$current.HasKeyboardFocus; enabled=[bool]$current.IsEnabled
      offscreen=[bool]$current.IsOffscreen; pid=[int]$current.ProcessId; nativeHwnd=[int]$current.NativeWindowHandle }
  } catch { return }
}
function IsFilenameLabel([string]$text) {
  return $text.Replace('&','').Trim() -match '^(?i:file\s*name)\s*:?\s*$'
}
function ReadOwnedChooser($root,[IntPtr]$dialog,[string]$stage) {
  AssertSameOpenDialog $dialog
  $raw=[Windows.Automation.TreeWalker]::RawViewWalker
  $title=[System.Text.StringBuilder]::new(256)
  [void][StockUiNative]::GetWindowText($dialog,$title,$title.Capacity)
  $nativeFocus=DescribeNative ([StockUiNative]::NativeFocus($dialog))
  $uiaFocus=DescribeElement ([Windows.Automation.AutomationElement]::FocusedElement)
  $children=@([StockUiNative]::Children($dialog,160) | ForEach-Object { DescribeNative $_ })
  $rows=[Collections.Generic.List[object]]::new()
  $logicalFields=[Collections.Generic.List[object]]::new()
  $queue=[Collections.Generic.Queue[object]]::new()
  $queue.Enqueue(@{node=$root;level=0;filenameParent=$false})
  $visited=0
  $inputTypes='ControlType.Edit','ControlType.ComboBox'
  while ($queue.Count -gt 0 -and $visited -lt 180) {
    $entry=$queue.Dequeue()
    $node=$entry.node
    $visited++
    $info=DescribeElement $node
    $filenameParent=$entry.filenameParent
    if ($info) {
      $info.level=$entry.level
      $rows.Add($info)
      $positive=($info.automationId -eq '1148' -or (IsFilenameLabel $info.name) -or (IsFilenameLabel $info.label))
      $notSearch=($info.name+' '+$info.label) -notmatch '(?i)\b(search|address|location)\b'
      if ($info.controlType -eq 'ControlType.Edit' -and $info.enabled -and -not $info.offscreen -and $notSearch -and
          ($positive -or $filenameParent) -and $entry.level -gt 0) {
        $logicalFields.Add(@{ node=$node; info=$info })
      }
      $filenameParent=$filenameParent -or ($positive -and $notSearch -and $info.controlType -in $inputTypes)
    }
    if ($entry.level -lt 16) {
      try {
        $child=$raw.GetFirstChild($node)
        for ($siblings=0;$child -and $siblings -lt 60;$siblings++) {
          $queue.Enqueue(@{node=$child;level=$entry.level+1;filenameParent=$filenameParent})
          $child=$raw.GetNextSibling($child)
        }
      } catch { }
    }
  }
  $diagnostic=[ordered]@{stage=$stage;dialogTitle=$title.ToString();dialog=(DescribeNative $dialog)
    foreground=(DescribeNative ([StockUiNative]::GetForegroundWindow())); nativeFocus=$nativeFocus
    uiaFocus=$uiaFocus; nativeChildren=$children; rawDescendants=$rows.ToArray()
    rawTruncated=($queue.Count -gt 0); filenameCandidateCount=$logicalFields.Count}
  $diagFile=Join-Path $evidence ("open-chooser-"+$stage+".json")
  $diagnostic | ConvertTo-Json -Depth 9 | Set-Content -Encoding UTF8 -LiteralPath $diagFile
  AssertSameOpenDialog $dialog
  return ,$logicalFields.ToArray()
}
function OpenStockProject([string]$path) {
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw 'Exact first-save evidence does not exist.' }
  # Exercise the real command bar for Open; the path never goes through the clipboard.
  if ((ReadCommandValue) -ne '') { throw 'Expected an empty real command input before Open.' }
  [Windows.Forms.Clipboard]::SetText('Open')
  SendOwnedKeys '^v'
  $null=Retry 12 { if ((ReadCommandValue) -ceq 'Open') { $true } } 'Real command field did not accept Open.'
  SendOwnedKeys '{ENTER}'
  $dialog=Retry 25 { AssertOwnedCommonDialog } 'No common file dialog owned by the exact TOMO3D window; no dialog input sent.'
  $tree=[Windows.Automation.AutomationElement]::FromHandle($dialog)
  [uint32]$dialogPid=0
  [void][StockUiNative]::GetWindowThreadProcessId($dialog,[ref]$dialogPid)
  if ($dialogPid -ne $proc.Id) { throw 'Owned chooser PID differs from the tested Tauri process; no speculative input.' }
  $receipt.openUi=[ordered]@{hwnd=$dialog.ToInt64();rootOwnerHwnd=$hwnd.ToInt64();pid=$dialogPid;class='#32770';fieldRoute='locating'}
  Publish
  $fields=ReadOwnedChooser $tree $dialog 'pre-focus'
  $receipt.openUi.firstInventoryCandidateCount=$fields.Count
  $receipt.openUi.fieldRoute='raw-confirmed-filename'
  if ($fields.Count -eq 0) {
    # The mnemonic itself may focus a control; it never submits a path. Still require an independently identified filename control.
    AssertSameOpenDialog $dialog
    [Windows.Forms.SendKeys]::SendWait('%n')
    Start-Sleep -Milliseconds 400
    $fields=ReadOwnedChooser $tree $dialog 'post-mnemonic'
    $receipt.openUi.fieldRoute='raw-confirmed-filename-after-mnemonic'
  }
  if ($fields.Count -ne 1) {
    $receipt.openUi.finalCandidateCount=$fields.Count
    Publish
    throw 'Owned chooser lacks one positively identified filename edit; no path input sent.'
  }
  $field=$fields[0]
  $widget=$field.node
  $receipt.openUi.editName=$field.info.name
  $receipt.openUi.editAutomationId=$field.info.automationId
  $receipt.openUi.editClass=$field.info.class
  $receipt.openUi.editLabel=$field.info.label
  Publish
  AssertSameOpenDialog $dialog
  $widget.SetFocus()
  AssertOwnedFocusedEdit $widget $tree $dialog
  $value=$null
  if (-not $widget.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern,[ref]$value) -or $value.Current.IsReadOnly) {
    throw 'Positively identified owned file-name edit has no writable ValuePattern; no path input sent.'
  }
  AssertOwnedFocusedEdit $widget $tree $dialog
  $value.SetValue($path)
  AssertOwnedFocusedEdit $widget $tree $dialog
  if ($value.Current.Value -cne $path) { throw 'Owned filename edit did not echo the exact saved archive path; no submission.' }
  $receipt.openUi.exactPathEcho=$true
  $receipt.openUi.submitRoute='enter-in-owned-focused-filename-edit'
  Publish
  AssertOwnedFocusedEdit $widget $tree $dialog
  [Windows.Forms.SendKeys]::SendWait('{ENTER}')
}
function VerifyOneExactBox([string]$path) {
  $project=Get-Content -Raw -LiteralPath $path | ConvertFrom-Json
  if ($project.app -cne 'TOMO3D' -or $project.schemaVersion -cne 'tomo3d.project.kernel-session/2' -or
      $project.kernelRevision -ne 1 -or $project.kernelCheckpoint -isnot [string] -or
      $null -eq $project.projectMetadata -or $project.projectMetadata.meshes.Count -ne 0 -or $project.projectMetadata.curves.Count -ne 0) {
    throw 'Save did not produce a v2 exact project envelope without editable ordinary geometry.'
  }
  $journal=$project.kernelCheckpoint | ConvertFrom-Json
  if ($journal.schema -cne 'tomo.session-replay/1' -or $journal.revision -ne 1 -or $journal.entries.Count -ne 1) {
    throw 'Kernel checkpoint is not a one-operation exact replay archive at revision 1.'
  }
  $entry=$journal.entries[0]
  $op=$entry.command | ConvertFrom-Json
  # Wrap the Rust tuple to avoid PowerShell-version-specific root-array pipeline enumeration.
  $w=(ConvertFrom-Json -InputObject ('{"witness":'+$entry.witness+'}')).witness
  if ($op.type -cne 'box' -or [string]::IsNullOrWhiteSpace($op.id) -or $op.width -ne 4 -or $op.depth -ne 3 -or $op.height -ne 2 -or
      $w.Count -ne 3 -or $w[0].base_revision -ne 0 -or $w[0].revision -ne 1 -or $w[0].output.kind -cne 'edited' -or
      $w[0].output.change.upserted.Count -ne 1 -or $w[0].output.change.upserted[0] -cne $op.id -or $w[0].output.change.removed.Count -ne 0 -or
      $w[1].Count -ne 2 -or $w[1][0] -ne 1 -or $w[1][1] -ne 0 -or
      $w[2].Count -ne 1 -or $w[2][0].Count -ne 2 -or $w[2][0][0] -cne $op.id -or $w[2][0][1].kind -cne 'body') {
    throw 'Journal command/receipt does not independently prove current body ownership or a single Rust edit and undo frame.'
  }
  $body=$w[2][0][1].body
  if ($body.id -cne $op.id -or $body.schema -cne 'tomo.brep/2' -or
      $body.vertices.Count -ne 8 -or $body.edges.Count -ne 12 -or $body.coedges.Count -ne 24 -or
      $body.loops.Count -ne 6 -or $body.faces.Count -ne 6 -or $body.shells.Count -ne 1 -or
      $body.shells[0].kind -cne 'outer' -or $body.shells[0].faces.Count -ne 6 -or
      @($body.faces | Where-Object { $_.surface.kind -cne 'plane' }).Count -ne 0) {
    throw 'Rust witness lacks a closed analytic B-Rep v2 Box.'
  }
  foreach ($key in 'vertices','edges','coedges','loops','faces','shells') {
    if (@($body.$key.id | Sort-Object -Unique).Count -ne $body.$key.Count) { throw "Duplicate $key topology IDs." }
  }
  $axes=@{x=4;y=3;z=2}
  foreach ($axis in $axes.Keys) {
    $levels=@($body.vertices | ForEach-Object { [double]$_.position.$axis } | Sort-Object -Unique)
    if ($levels.Count -ne 2 -or [Math]::Abs($levels[0]) -gt 1e-10 -or [Math]::Abs($levels[1]-$axes[$axis]) -gt 1e-10) {
      throw "Wrong body-local Box extent for $axis."
    }
  }
  $triples=@($body.vertices | ForEach-Object { '{0:R},{1:R},{2:R}' -f [double]$_.position.x,[double]$_.position.y,[double]$_.position.z } | Sort-Object -Unique)
  if ($triples.Count -ne 8) { throw 'Box did not contain all eight corners.' }
  return @{ checkpoint=$project.kernelCheckpoint; bodyId=$op.id; extents=@(4,3,2); volumeByDimensions=24; history=@(1,0) }
}
$proc=$null
$previousClipboard=$null
$clipboardTouched=$false
try {
  foreach ($key in 'WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS','WEBVIEW2_USER_DATA_FOLDER','WEBVIEW2_BROWSER_EXECUTABLE_FOLDER') {
    if ([Environment]::GetEnvironmentVariable($key,'Process')) { throw "Stock proof cannot inherit override $key." }
  }
  $receipt.stage='first-launch'; Publish
  StartStockApp
  $firstPid=$proc.Id
  $receipt.firstPid=$firstPid; $receipt.firstHwnd=$hwnd.ToInt64(); $receipt.stage='box'; Publish
  $previousClipboard=[Windows.Forms.Clipboard]::GetDataObject()
  [Windows.Forms.Clipboard]::SetText($receipt.command)
  $clipboardTouched=$true
  SendOwnedKeys '^v'
  $null=Retry 12 { if ((ReadCommandValue) -ceq $receipt.command) { $true } } 'Real command field did not accept the exact Box command.'
  SendOwnedKeys '{ENTER}'
  WaitForAppMessage '^Created exact Box\.$'
  $receipt.stage='save-first'; Publish
  $file=SaveStockProject
  $archive=Join-Path $evidence 'stock-box-v2.tomo3d.json'
  $first=VerifyOneExactBox $file.FullName
  Copy-Item -LiteralPath $file.FullName -Destination $archive
  $receipt.firstSaveSha256=(Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
  $receipt.nativeTransport='stock Tauri kernel_session_command_v2 (pinned source route)'
  $receipt.bodyId=$first.bodyId; $receipt.revision=1; $receipt.extentsMetres=$first.extents
  $receipt.volumeByDimensionsM3=$first.volumeByDimensions; $receipt.history=$first.history
  $receipt.stage='close-first'; Publish
  if (-not $proc.CloseMainWindow()) { throw 'Could not close the first TOMO3D window.' }
  if (-not $proc.WaitForExit(15000)) { throw 'First TOMO3D PID did not exit; no cold-open attempted.' }
  $receipt.stage='second-launch'; Publish
  StartStockApp
  if ($proc.Id -eq $firstPid) { throw 'Cold-open requires a fresh process.' }
  $receipt.secondPid=$proc.Id; $receipt.secondHwnd=$hwnd.ToInt64()
  $receipt.stage='open'; Publish
  OpenStockProject $archive
  WaitForAppMessage '^Opened project .*\(stock-box-v2\.tomo3d\.json\)'
  $null=Retry 8 {
    try { AssertAppForeground; $true } catch { }
  } 'The stock app did not regain foreground after Open.'
  $receipt.stage='save-reopened'; Publish
  $file=SaveStockProject
  $second=VerifyOneExactBox $file.FullName
  if ($second.checkpoint -cne $first.checkpoint -or $second.bodyId -cne $first.bodyId) {
    throw 'Cold Open/Save changed the exact replay data or persistent body ID.'
  }
  $archive2=Join-Path $evidence 'stock-box-v2-reopened.tomo3d.json'
  Copy-Item -LiteralPath $file.FullName -Destination $archive2
  $receipt.secondSaveSha256=(Get-FileHash -LiteralPath $archive2 -Algorithm SHA256).Hash.ToLowerInvariant()
  $receipt.coldReplayIdentical=$true
  $receipt.status='pass'; $receipt.stage='complete'; Publish
} catch {
  $receipt.status='fail'; $receipt.error=$_.Exception.Message; Publish; throw
} finally {
  if ($clipboardTouched) {
    if ($previousClipboard) { [Windows.Forms.Clipboard]::SetDataObject($previousClipboard) } else { [Windows.Forms.Clipboard]::Clear() }
  }
  if ($proc -and -not $proc.HasExited) { & "$env:SystemRoot/System32/taskkill.exe" /PID "$($proc.Id)" /T /F | Out-Null }
}

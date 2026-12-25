# Windows PowerShell 5.1 STA, private ephemeral hosted runner. No controller/renderer
# injection: feed normal pasted commands to the installed application's accessible input.
param([Parameter(Mandatory)][string]$Exe,[Parameter(Mandatory)][string]$Evidence,[Parameter(Mandatory)][string]$Version)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms,WindowsBase
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class SmokeWindow{
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h,uint cmd);
}
'@
$enc=New-Object System.Text.UTF8Encoding($false)
$script:sessions=@()
$script:proc=$null
$script:eventPath=Join-Path $Evidence 'events.jsonl'
if(Test-Path $eventPath){throw 'Refuse to overwrite previous smoke evidence'}
function EventRow($name,$detail){
 $r=@{at=[DateTime]::UtcNow.ToString('o');stage=$name;detail=$detail}
 [IO.File]::AppendAllText($script:eventPath,(ConvertTo-Json $r -Compress -Depth 5)+[Environment]::NewLine,$enc)
}
function Until([string]$what,[int]$seconds,[scriptblock]$f){
 $sw=[Diagnostics.Stopwatch]::StartNew()
 do {if($script:proc -and $script:proc.HasExited){throw "Real app exited while waiting: $what"};$v=&$f;if($v){return $v};Start-Sleep -Milliseconds 250}while($sw.Elapsed.TotalSeconds -lt $seconds)
 throw "Timed out: $what"
}
function NamedInput {
 $el=[Windows.Automation.AutomationElement]::FromHandle($script:hwnd)
 $cond=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Edit)
 $ed=$el.FindAll([Windows.Automation.TreeScope]::Descendants,$cond)
 $found=@($ed|Where-Object {$_.Current.Name -match '^(Rhino command input|Measurements and command input|Rhino \u547d\u4ee4\u8f93\u5165|\u6d4b\u91cf\u4e0e\u547d\u4ee4\u8f93\u5165)$' -and $_.Current.IsEnabled -and !$_.Current.IsOffscreen})
 if($found.Count -gt 1){throw 'Ambiguous visible command input'}
 if($found.Count -eq 1){return $found[0]}
}
function FocusMain {
 $null=[SmokeWindow]::SetForegroundWindow($script:hwnd)
 $null=Until 'installed window in foreground' 7 {if([SmokeWindow]::GetForegroundWindow() -eq $script:hwnd){$true}}
}
function Command([string]$s){
 FocusMain
 $inputEl=Until 'editable command control in this HWND' 20 {NamedInput}
 $inputEl.SetFocus();$null=Until 'command input owns focus' 7 {$inputEl.Current.HasKeyboardFocus}
 [Windows.Forms.Clipboard]::SetText($s);[Windows.Forms.SendKeys]::SendWait('^v')
 $null=Until 'visible command before Enter' 8 {
   $pat=$inputEl.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
   if($pat.Current.Value -ceq $s){$true}
 }
 if([SmokeWindow]::GetForegroundWindow() -ne $script:hwnd -or !$inputEl.Current.HasKeyboardFocus){throw 'Lost original window/command focus'}
 [Windows.Forms.SendKeys]::SendWait('{ENTER}');EventRow 'command' $s
}
function WaitStatus([string]$title,[string]$pattern){
 $null=Until $title 30 {
  $el=[Windows.Automation.AutomationElement]::FromHandle($script:hwnd)
  $texts=$el.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
  foreach($x in $texts){if($x.Current.Name -match $pattern){EventRow 'ui-status' $x.Current.Name;return $true}}
 }
}
function Launch {
 $script:proc=Start-Process -FilePath $Exe -PassThru
 $current=[Diagnostics.Process]::GetCurrentProcess()
 if($script:proc.SessionId -ne $current.SessionId -or !$current.SessionId){throw 'No same interactive Windows session'}
 $script:hwnd=Until 'TOMO3D main window' 40 {$script:proc.Refresh();if($script:proc.MainWindowHandle -ne [IntPtr]::Zero -and $script:proc.MainWindowTitle -match 'TOMO3D'){return $script:proc.MainWindowHandle}}
 if(![string]::Equals($script:proc.MainModule.FileName,$Exe,[StringComparison]::OrdinalIgnoreCase)){throw 'Unexpected process executable path'}
 $script:sessions+=@{pid=$script:proc.Id;hwnd=$script:hwnd.ToInt64();title=$script:proc.MainWindowTitle;session=$script:proc.SessionId;closed=$false}
 EventRow 'window' $script:sessions[-1]
 $null=Until 'real named Rhino WebView input' 35 {NamedInput}
}
function CloseReal {
 if(!$script:proc.CloseMainWindow()){throw 'Could not request normal app close'}
 if(!$script:proc.WaitForExit(12000)){throw 'Application did not exit normally'}
 if($script:proc.ExitCode -ne 0){throw "Application exit code $($script:proc.ExitCode)"}
 $script:sessions[-1].closed=$true;EventRow 'closed' $script:proc.Id;$script:proc=$null
}
function OurDialog($handle) {
 if($handle -eq $script:hwnd -or $handle -eq [IntPtr]::Zero){return $false}
 $p=$handle
 for($i=0;$i -lt 12;$i++){$p=[SmokeWindow]::GetWindow($p,4);if($p -eq $script:hwnd){return $true};if($p -eq [IntPtr]::Zero){return $false}}
 return $false
}
function OpenFile([string]$source){
 Command 'Open'
 $h=Until 'native owned file picker after actual Open command' 20 {
  $win=[SmokeWindow]::GetForegroundWindow()
  if(OurDialog $win){
   $d=[Windows.Automation.AutomationElement]::FromHandle($win)
   if($d.Current.ClassName -eq '#32770' -and $d.Current.Name -match '^(Open|\u6253\u5f00)$'){return $win}
  }
 }
 $dlg=[Windows.Automation.AutomationElement]::FromHandle($h)
 $id=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::AutomationIdProperty,'1001')
 $edit=$dlg.FindFirst([Windows.Automation.TreeScope]::Descendants,$id)
 if(!$edit -or $edit.Current.ControlType -ne [Windows.Automation.ControlType]::Edit){throw 'No recognized file name in owned Open dialog'}
 $edit.SetFocus();$pat=$edit.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern);$pat.SetValue($source)
 if($pat.Current.Value -cne $source -or [SmokeWindow]::GetForegroundWindow() -ne $h){throw 'Open path not confirmed'}
 [Windows.Forms.SendKeys]::SendWait('{ENTER}');EventRow 'open-dialog' $source
}
function SaveFile([string]$tag){
 $unique='tomo-smoke-'+[Guid]::NewGuid().ToString('N')+'.tomo'
 $external=Join-Path $script:downloads $unique
 $dest=Join-Path $Evidence ($tag+'.tomo')
 if((Test-Path $external) -or (Test-Path $dest)){throw 'Save destination exists'}
 Command ('Save File='+$unique)
 $script:handled=$false
 $from=Until 'new actual downloaded .tomo or a Save As dialog owned by installed window' 30 {
  foreach($path in @($external,$dest)){
   if((Test-Path -LiteralPath $path) -and ((Get-Item -LiteralPath $path).Length -gt 0)){
    try{$null=ConvertFrom-Json ([IO.File]::ReadAllText($path));return $path}catch [System.ArgumentException]{}
   }
  }
  $h=[SmokeWindow]::GetForegroundWindow()
  if(!$script:handled -and (OurDialog $h)){
   $dlg=[Windows.Automation.AutomationElement]::FromHandle($h)
   if($dlg.Current.ClassName -ne '#32770' -or $dlg.Current.Name -notmatch 'Save As|\u53e6\u5b58\u4e3a'){return}
   $id=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::AutomationIdProperty,'1001')
   $edit=$dlg.FindFirst([Windows.Automation.TreeScope]::Descendants,$id)
   if(!$edit -or $edit.Current.ControlType -ne [Windows.Automation.ControlType]::Edit){throw 'No recognized filename control in owned Save As'}
   $edit.SetFocus();$pat=$edit.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern);$pat.SetValue($dest)
   if($pat.Current.Value -cne $dest -or [SmokeWindow]::GetForegroundWindow() -ne $h){throw 'Save As target not confirmed'}
   [Windows.Forms.SendKeys]::SendWait('{ENTER}');$script:handled=$true;EventRow 'save-dialog' $tag
  }
 }
 if($from -ne $dest){Copy-Item -LiteralPath $from -Destination $dest}
 EventRow 'saved-file' @{name=$tag;file=$dest;size=(Get-Item -LiteralPath $dest).Length;sha256=(Get-FileHash -LiteralPath $dest).Hash}
}
try{
 if(![Environment]::UserInteractive){throw 'Runner lacks an interactive desktop'}
 $procFile=Get-Item -LiteralPath $Exe
 $fv=$procFile.VersionInfo
 if(($fv.FileVersion -notmatch ('^'+[regex]::Escape($Version)+'(?:$|[. -])')) -and ($fv.ProductVersion -notmatch ('^'+[regex]::Escape($Version)+'(?:$|[. -])'))){throw 'Installed executable PE version mismatch'}
 $dl=(New-Object -ComObject Shell.Application).NameSpace('shell:Downloads')
 if(!$dl -or !(Test-Path -LiteralPath $dl.Self.Path)){throw 'Downloads known folder missing'}
 $script:downloads=$dl.Self.Path
 EventRow 'runner' @{host=$env:RUNNER_NAME;os=[Environment]::OSVersion.VersionString;version=$fv.ProductVersion;exe=$Exe;exeSha256=(Get-FileHash -LiteralPath $Exe).Hash}
 Launch;Command 'Box Width=4m Depth=3m Height=2m'
 WaitStatus 'Box committed in app history' 'Created exact Box\.'
 SaveFile 'created';CloseReal
 Launch;OpenFile (Join-Path $Evidence 'created.tomo')
 # Ordinary file reader is asynchronous. Wait for the real document-open status, never synthesize a second box.
 WaitStatus 'genuine cold-open history names the file opened by the new PID' 'Opened project.*\(created\.tomo\)'
 SaveFile 'reopened';CloseReal
}catch{EventRow 'failed' $_.Exception.Message;throw}
finally{
 [IO.File]::WriteAllText((Join-Path $Evidence 'sessions.json'),(ConvertTo-Json @($script:sessions) -Depth 3),$enc)
 if($script:proc -and !$script:proc.HasExited){$null=$script:proc.CloseMainWindow()}
}

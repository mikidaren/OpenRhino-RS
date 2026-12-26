# Windows PowerShell 5.1 STA, private ephemeral hosted runner. No controller/renderer
# injection: feed normal pasted commands to the installed application's accessible input.
param([Parameter(Mandatory)][string]$Exe,[Parameter(Mandatory)][string]$Evidence,[Parameter(Mandatory)][string]$Version)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms,WindowsBase,System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Collections.Generic;
public static class SmokeWindow{
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h,uint cmd);
 [DllImport("user32.dll")] public static extern bool IsChild(IntPtr parent,IntPtr child);
 [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr h);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,ExactSpelling=true)] static extern int GetClassNameW(IntPtr h,StringBuilder cls,int count);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [StructLayout(LayoutKind.Sequential)] struct GuiThreadInfo {
  public uint size,flags;
  public IntPtr active,focus,capture,menuOwner,moveSize,caret;
  public int left,top,right,bottom;
 }
 [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread,ref GuiThreadInfo info);
 [StructLayout(LayoutKind.Sequential)] struct Rect {public int left,top,right,bottom;}
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out Rect rect);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,ExactSpelling=true)]
 static extern IntPtr SendMessageTimeoutW(IntPtr h,uint msg,UIntPtr size,StringBuilder buf,uint flags,uint timeout,out UIntPtr result);
 delegate bool EnumChildProc(IntPtr h,IntPtr data);
 [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h,EnumChildProc callback,IntPtr data);
 public static IntPtr FocusedControl(IntPtr dialog){
  uint pid,thread=GetWindowThreadProcessId(dialog,out pid);
  GuiThreadInfo info=new GuiThreadInfo();info.size=(uint)Marshal.SizeOf(typeof(GuiThreadInfo));
  if(thread!=0&&GetGUIThreadInfo(thread,ref info)&&info.focus!=IntPtr.Zero&&IsChild(dialog,info.focus))return info.focus;
  // An attached input queue may expose the shell focus on the foreground thread.
  return GetForegroundWindow()==dialog&&GetGUIThreadInfo(0,ref info)?info.focus:IntPtr.Zero;
 }
 public static int[] Bounds(IntPtr h){
  Rect r;return GetWindowRect(h,out r)?new int[]{r.left,r.top,r.right-r.left,r.bottom-r.top}:new int[0];
 }
 public static string ClassName(IntPtr h){
  StringBuilder cls=new StringBuilder(256);GetClassNameW(h,cls,cls.Capacity);return cls.ToString();
 }
 public static string ReadEdit(IntPtr h){
  StringBuilder text=new StringBuilder(4096);UIntPtr count;
  // WM_GETTEXT is a system message and reads the normal edit's displayed value,
  // unlike GetWindowText which cannot read this child control across processes.
  if(SendMessageTimeoutW(h,0x000D,(UIntPtr)(uint)text.Capacity,text,3,2000,out count)==IntPtr.Zero)
   throw new InvalidOperationException("Cannot read the focused file name control");
  return text.ToString();
 }
 public static IntPtr[] ChildWindows(IntPtr dialog){
  List<IntPtr> result=new List<IntPtr>();
  EnumChildWindows(dialog,delegate(IntPtr h,IntPtr data){result.Add(h);return result.Count<256;},IntPtr.Zero);
  return result.ToArray();
 }

}
'@
$enc=New-Object System.Text.UTF8Encoding($false)
$script:sessions=@()
$script:proc=$null
$script:eventPath=Join-Path $Evidence 'events.jsonl'
if(Test-Path $eventPath){throw 'Refuse to overwrite previous smoke evidence'}
# Windows PowerShell 5.1 may lack the Get-FileHash cmdlet on hosted runners.
function FileSha256([string]$Path) {
 $sha=[System.Security.Cryptography.SHA256]::Create()
 try {
  $stream=[System.IO.File]::OpenRead($Path)
  try { return [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-','').ToLowerInvariant() }
  finally { $stream.Dispose() }
 } finally { $sha.Dispose() }
}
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
# The native file picker may expose only its Explorer list/search through UIA.
# Alt+N is the standard Open / Save As File name mnemonic. Authenticate the
# resulting real focus and its dialog ancestry before typing anything.
function NativeControlInfo([IntPtr]$handle){
 return @{hwnd=$handle.ToInt64();id=[SmokeWindow]::GetDlgCtrlID($handle);class=[SmokeWindow]::ClassName($handle);
  enabled=[SmokeWindow]::IsWindowEnabled($handle);visible=[SmokeWindow]::IsWindowVisible($handle);bounds=[SmokeWindow]::Bounds($handle)}
}
function NativeFocusChain([IntPtr]$dialog,[IntPtr]$focus){
 if($focus -eq [IntPtr]::Zero -or ![SmokeWindow]::IsChild($dialog,$focus)){return}
 $p=$focus
 for($i=0;$i -lt 12 -and $p -ne $dialog -and $p -ne [IntPtr]::Zero;$i++){
  NativeControlInfo $p
  $p=[SmokeWindow]::GetParent($p)
 }
}
function IsFilenameNativeChain($chain){
 if(!$chain.Count -or $chain[0].class -ne 'Edit' -or !$chain[0].enabled -or !$chain[0].visible){return $false}
 # SDK dlgs.h: cmb13 = 1148, edt1 = 1152. A modern filename edit
 # may have ID 1001 nested in the filename combo; 1001 alone is insufficient.
 if($chain[0].id -in @(1148,1152)){return $true}
 return @($chain|Where-Object {$_.id -eq 1148 -and $_.class -in @('ComboBox','ComboBoxEx32')}).Count -gt 0
}
# The shell sometimes places keyboard focus on the filename combo instead
# of its edit child. It is still a normal editable combo, not an arbitrary
# Explorer search/list control. Authenticate its unique descendant edit.
function IsFilenameNativeWrapperChain($chain){
 if(!$chain.Count -or $chain[0].class -notin @('ComboBox','ComboBoxEx32') -or !$chain[0].enabled -or !$chain[0].visible){return $false}
 return @($chain|Where-Object {$_.id -eq 1148 -and $_.class -in @('ComboBox','ComboBoxEx32')}).Count -gt 0
}
function IsNativeFilenameFieldFocused([IntPtr]$dialog,$field){
 if(!(IsFilenameNativeChain @(NativeFocusChain $dialog $field.hwnd))){return $false}
 $focus=[SmokeWindow]::FocusedControl($dialog)
 if($focus -eq $field.hwnd){return $true}
 return $field.wrapper -and $focus -eq $field.wrapper -and [SmokeWindow]::IsChild($focus,$field.hwnd) -and
   (IsFilenameNativeWrapperChain @(NativeFocusChain $dialog $focus))
}
function FocusedFilenameField([IntPtr]$dialog,$detail){
 $focus=[SmokeWindow]::FocusedControl($dialog)
 $chain=@(NativeFocusChain $dialog $focus)
 $detail.focus=$focus.ToInt64();$detail.chain=$chain
 if(IsFilenameNativeChain $chain){return @{hwnd=$focus;kind='native'}}
 if(IsFilenameNativeWrapperChain $chain){
  $children=@([SmokeWindow]::ChildWindows($focus)|Where-Object {
    [SmokeWindow]::IsChild($focus,$_) -and (IsFilenameNativeChain @(NativeFocusChain $dialog $_))
  })
  $detail.wrapperEdits=@($children|ForEach-Object {NativeControlInfo $_})
  if($children.Count -eq 1){return @{hwnd=$children[0];wrapper=$focus;kind='native'}}
 }
 # Some shell providers virtualize even the focused edit. Only a focused
 # writable Edit explicitly labelled File name and descending from this same
 # dialog can serve as a second way to authenticate the mnemonic.
 $f=[Windows.Automation.AutomationElement]::FocusedElement
 if(!$f){return}
 $c=$f.Current;$label=$c.LabeledBy
 $labelName=if($label){$label.Current.Name}else{''}
 $detail.focusedUia=@{name=$c.Name;id=$c.AutomationId;type=$c.ControlType.ProgrammaticName;label=$labelName}
 $namePattern='^(?:file\s*name|\u6587\u4ef6\u540d)(?:\s*\([A-Za-z]\))?\s*[:\uFF1A]?\s*$'
 if($c.ControlType -ne [Windows.Automation.ControlType]::Edit -or !$c.HasKeyboardFocus -or
    !$c.IsEnabled -or $c.IsOffscreen -or ($c.Name -notmatch $namePattern -and $labelName -notmatch $namePattern)){return}
 $root=[Windows.Automation.AutomationElement]::FromHandle($dialog)
 $walker=[Windows.Automation.TreeWalker]::RawViewWalker
 $p=$f;$owned=$false
 for($i=0;$i -lt 12 -and $p;$i++){
  if($p -eq $root){$owned=$true;break}
  $p=$walker.GetParent($p)
 }
 $pat=$null
 if($owned -and $f.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern,[ref]$pat) -and !$pat.Current.IsReadOnly){
  return @{element=$f;pattern=$pat;kind='uia'}
 }
}
function EnterFileDialogPath([IntPtr]$h,[string]$path){
 $dlg=[Windows.Automation.AutomationElement]::FromHandle($h)
 $detail=@{title=$dlg.Current.Name;hwnd=$h.ToInt64()}
 function SameDialog {
  return [SmokeWindow]::GetForegroundWindow() -eq $h -and (OurDialog $h) -and [SmokeWindow]::ClassName($h) -eq '#32770'
 }
 function SameField($field){
  if(!(SameDialog)){return $false}
  if($field.kind -eq 'native'){
   return IsNativeFilenameFieldFocused $h $field
  }
  return $field.element.Current.HasKeyboardFocus -and [Windows.Automation.AutomationElement]::FocusedElement -eq $field.element
 }
 try{
  if(!(SameDialog)){throw 'Lost owned native file dialog before filename mnemonic'}
  [Windows.Forms.SendKeys]::SendWait('%n')
  $field=Until 'authenticated File name focus after Alt+N' 12 {
   if(!(SameDialog)){throw 'Lost the owned native file dialog'}
   try{FocusedFilenameField $h $detail}catch [Windows.Automation.ElementNotAvailableException]{}
  }
  if(!(SameField $field)){throw 'File name field lost keyboard focus'}
  [Windows.Forms.Clipboard]::SetText($path)
  [Windows.Forms.SendKeys]::SendWait('^a')
  if(!(SameField $field)){throw 'File name field lost keyboard focus before paste'}
  [Windows.Forms.SendKeys]::SendWait('^v')
  $null=Until 'actual focused filename text equals requested path' 8 {
   if(!(SameField $field)){throw 'File name field lost focus before verification'}
   $actual=if($field.kind -eq 'native'){[SmokeWindow]::ReadEdit($field.hwnd)}else{$field.pattern.Current.Value}
   $detail.actual=$actual
   if($actual -ceq $path){$true}
  }
  if(!(SameField $field)){throw 'File name field lost keyboard focus before confirmation'}
  EventRow 'file-dialog-path' @{title=$detail.title;hwnd=$detail.hwnd;focus=$detail.focus;chain=$detail.chain;wrapperEdits=$detail.wrapperEdits;kind=$field.kind;path=$path;actual=$detail.actual}
  [Windows.Forms.SendKeys]::SendWait('{ENTER}')
 }catch{
  $detail.controls=@([SmokeWindow]::ChildWindows($h)|ForEach-Object {NativeControlInfo $_}|
   Where-Object {$_.class -match 'Edit|ComboBox|Button|Static'}|Select-Object -First 40)
  if(SameDialog){
   try{
    $bounds=[SmokeWindow]::Bounds($h)
    if($bounds.Length -eq 4 -and $bounds[2] -gt 0 -and $bounds[3] -gt 0 -and $bounds[2] -le 4096 -and $bounds[3] -le 4096){
     $bmp=New-Object System.Drawing.Bitmap($bounds[2],$bounds[3])
     try{
      $graphics=[Drawing.Graphics]::FromImage($bmp)
      try{$graphics.CopyFromScreen($bounds[0],$bounds[1],0,0,$bmp.Size)}
      finally{$graphics.Dispose()}
      $bmp.Save((Join-Path $Evidence 'file-dialog-failure.png'),[Drawing.Imaging.ImageFormat]::Png)
     }finally{$bmp.Dispose()}
    }
   }catch{EventRow 'file-dialog-screenshot-unavailable' $_.Exception.Message}
  }
  EventRow 'file-dialog-controls' $detail
  throw
 }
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
 EnterFileDialogPath $h $source
 EventRow 'open-dialog' $source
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
   EnterFileDialogPath $h $dest
   $script:handled=$true;EventRow 'save-dialog' $tag
  }
 }
 if($from -ne $dest){Copy-Item -LiteralPath $from -Destination $dest}
 EventRow 'saved-file' @{name=$tag;file=$dest;size=(Get-Item -LiteralPath $dest).Length;sha256=(FileSha256 $dest)}
}
try{
 if(![Environment]::UserInteractive){throw 'Runner lacks an interactive desktop'}
 $procFile=Get-Item -LiteralPath $Exe
 $fv=$procFile.VersionInfo
 if(($fv.FileVersion -notmatch ('^'+[regex]::Escape($Version)+'(?:$|[. -])')) -and ($fv.ProductVersion -notmatch ('^'+[regex]::Escape($Version)+'(?:$|[. -])'))){throw 'Installed executable PE version mismatch'}
 $dl=(New-Object -ComObject Shell.Application).NameSpace('shell:Downloads')
 if(!$dl -or !(Test-Path -LiteralPath $dl.Self.Path)){throw 'Downloads known folder missing'}
 $script:downloads=$dl.Self.Path
 EventRow 'runner' @{host=$env:RUNNER_NAME;os=[Environment]::OSVersion.VersionString;version=$fv.ProductVersion;exe=$Exe;exeSha256=(FileSha256 $Exe)}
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

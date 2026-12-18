$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows' -or
    $env:GITHUB_REF -ne 'refs/heads/validation/716-windows-ipc-453544b19fa9') { throw 'Isolated hosted Windows branch only' }
$ev = (Resolve-Path 'evidence').Path
$results = Join-Path $ev 'tauri-launch.ndjson'
function Write-Proof($obj) { $obj | ConvertTo-Json -Compress -Depth 8 | Add-Content $results }
if (-not (Select-String -Path (Join-Path $ev 'webview-control.ndjson') -SimpleMatch '"step":"complete","result":0' -Quiet)) {
  throw 'Same-VM WinForms control has not passed'
}
$src = git -C candidate rev-parse HEAD
$tree = git -C candidate rev-parse 'HEAD^{tree}'
if ($LASTEXITCODE -ne 0 -or $src -ne 'e844ace1511c5be7f65571ddb17384addb39ba95' -or
    $tree -ne '165bce723f4b64af2dfba9e398111fc21516a62e') { throw 'Packaged app source pin mismatch' }
$dirs = @(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR }; "$PWD/candidate/target"; "$PWD/candidate/apps/desktop/src-tauri/target")
$bins = @(foreach ($d in $dirs) { foreach ($n in @('tomo-desktop.exe','TOMO3D.exe')) { $p = Join-Path $d "release/$n"; if (Test-Path $p) { (Resolve-Path $p).Path } } }) | Sort-Object -Unique
if (@($bins).Count -ne 1) { throw "Expected one release exe: $bins" }
$exe = @($bins)[0]
$profile = Join-Path $env:RUNNER_TEMP ('tomo-observe-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $profile | Out-Null
$server = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
$server.Start()
$port = $server.LocalEndpoint.Port
$server.Stop()
$started = Get-Date
$proc = Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe) -Environment @{
  WEBVIEW2_USER_DATA_FOLDER=$profile
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-address=127.0.0.1 --remote-debugging-port=$port"
} -RedirectStandardOutput (Join-Path $ev 'tauri.out') -RedirectStandardError (Join-Path $ev 'tauri.err') -PassThru
Write-Proof @{phase='spawn'; product=$src; tree=$tree; pid=$proc.Id; session=(Get-Process -Id $PID).SessionId; exeSHA256=(Get-FileHash $exe -Algorithm SHA256).Hash; port=$port}
function Child-Proof([int]$owner) {
  $todo = [System.Collections.Generic.Queue[int]]::new()
  $found = [System.Collections.Generic.HashSet[int]]::new()
  $todo.Enqueue($owner)
  [void]$found.Add($owner)
  while ($todo.Count -gt 0 -and $found.Count -lt 32) {
    $parent = $todo.Dequeue()
    $children = Get-CimInstance Win32_Process -Filter "ParentProcessId=$parent" -OperationTimeoutSec 3 -ErrorAction SilentlyContinue
    foreach ($child in $children) {
      $id = [int]$child.ProcessId
      if (-not $found.Add($id)) { continue }
      $todo.Enqueue($id)
      $line = [string]$child.CommandLine
      [pscustomobject]@{ pid=$id; parent=$parent; name=[string]$child.Name; session=$child.SessionId;
        expectedPortFlag=($line -match ('--remote-debugging-port=' + $port + '(?:\s|$|")'));
        webviewExecutable=($child.Name -eq 'msedgewebview2.exe');
        isolatedProfile=($line -match [regex]::Escape((Split-Path $profile -Leaf))) }
    }
  }
}
$http = [System.Net.Http.HttpClient]::new([System.Net.Http.HttpClientHandler]@{AllowAutoRedirect=$false;UseProxy=$false})
$http.Timeout = [TimeSpan]::FromSeconds(2)
$appPage = $false
try {
  foreach ($at in @(1,4,9,16,26,39)) {
    $wait = $at - ((Get-Date) - $started).TotalSeconds
    if ($wait -gt 0) { Start-Sleep -Milliseconds ([int]($wait*1000)) }
    $proc.Refresh()
    if ($proc.HasExited) { Write-Proof @{phase='exited'; pid=$proc.Id; exit=$proc.ExitCode; at=$at}; break }
    $children = @(Child-Proof $proc.Id)
    $allowed = @($proc.Id) + @($children | ForEach-Object {$_.pid})
    $sockets = @(Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction SilentlyContinue | ForEach-Object {
      @{addr=$_.LocalAddress; pid=$_.OwningProcess; owned=($allowed -contains $_.OwningProcess)} })
    $scope = @{phase='sample'; at=$at; pid=$proc.Id; responding=$proc.Responding; session=$proc.SessionId;
      hwnd=$proc.MainWindowHandle.ToInt64(); windowTitleMatches=($proc.MainWindowTitle -match 'TOMO3D'); children=$children; sockets=$sockets}
    if (@($sockets | Where-Object { $_.owned -and $_.addr -in @('127.0.0.1','::1') }).Count -gt 0 -and
        @($sockets | Where-Object { -not $_.owned -or $_.addr -notin @('127.0.0.1','::1') }).Count -eq 0) {
      try {
        $base = "http://127.0.0.1:$port"
        $version = $http.GetStringAsync("$base/json/version").GetAwaiter().GetResult() | ConvertFrom-Json
        $pages = $http.GetStringAsync("$base/json/list").GetAwaiter().GetResult() | ConvertFrom-Json
        $scope.browser = $version.Browser
        $scope.targets = @($pages | ForEach-Object {
          $uri = [Uri]$_.url
          @{ type=$_.type; scheme=$uri.Scheme; host=$uri.Host;
            packaged=($_.type -eq 'page' -and (($uri.Scheme -eq 'tauri' -and $uri.Host -eq 'localhost') -or ($uri.Scheme -in @('http','https') -and $uri.Host -eq 'tauri.localhost'))) } })
        $appPage = @($scope.targets | Where-Object packaged).Count -eq 1
      } catch { $scope.httpError=$_.Exception.GetBaseException().Message; $scope.httpErrorType=$_.Exception.GetBaseException().GetType().FullName }
    } elseif ($sockets.Count -eq 0) {
      try { $null=$http.GetStringAsync("http://127.0.0.1:$port/json/version").GetAwaiter().GetResult(); $scope.httpError='Loopback listener appeared during sample; ownership not yet established' }
      catch { $scope.httpError=$_.Exception.GetBaseException().Message; $scope.httpErrorType=$_.Exception.GetBaseException().GetType().FullName }
    }
    Write-Proof $scope
    if ($appPage) { break }
  }
  $wer = @(Get-WinEvent -FilterHashtable @{LogName='Application'; ID=@(1000,1001); StartTime=$started} -MaxEvents 30 -ErrorAction SilentlyContinue |
    Where-Object { $_.Message -match [regex]::Escape((Split-Path $exe -Leaf)) } |
    ForEach-Object { @{ id=$_.Id; provider=$_.ProviderName; time=$_.TimeCreated; exception=([regex]::Match($_.Message,'(?i)exception code:\s*(0x[0-9a-f]+)').Groups[1].Value) } })
  Write-Proof @{phase='summary'; observedPackagedPage=$appPage; ipcInvoked=$false; wer=$wer}
  if (-not $appPage) { throw 'Packaged Tauri page was not observed; see scoped launch diagnostics' }
} finally {
  $http.Dispose()
  $proc.Refresh()
  if (-not $proc.HasExited) { & taskkill.exe /PID $proc.Id /T /F | Out-Null }
}

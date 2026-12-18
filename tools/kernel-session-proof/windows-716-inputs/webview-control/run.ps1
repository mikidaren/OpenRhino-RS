$ErrorActionPreference = 'Stop'
$evidence = Join-Path $PWD 'evidence'
New-Item -ItemType Directory -Path $evidence -Force | Out-Null
@{ image=$env:ImageVersion; environment=$env:RUNNER_ENVIRONMENT; os=$env:RUNNER_OS; ref=$env:GITHUB_REF; shellPid=$PID; shellSession=(Get-Process -Id $PID).SessionId } | ConvertTo-Json | Set-Content (Join-Path $evidence 'host.json')
$project = Join-Path $PSScriptRoot 'WebViewControl.csproj'
dotnet restore $project --source 'https://api.nuget.org/v3/index.json'
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
dotnet build $project --configuration Release --no-restore
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$exe = Join-Path $PSScriptRoot 'bin/Release/net8.0-windows/WebViewControl.exe'
& $exe | Tee-Object -FilePath (Join-Path $evidence 'webview-control.ndjson')
exit $LASTEXITCODE

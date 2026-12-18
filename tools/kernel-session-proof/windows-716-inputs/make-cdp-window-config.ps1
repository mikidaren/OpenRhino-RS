$ErrorActionPreference='Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:GITHUB_REF -ne 'refs/heads/validation/716-windows-ipc-453544b19fa9') { throw 'Validation override restricted to hosted Windows branch' }
if ($env:TOMO_PROOF_CDP_PORT -ne '49231') { throw 'Unexpected validation port' }
$file = 'src-tauri/tauri.conf.json'
$app = Get-Content $file -Raw | ConvertFrom-Json -AsHashtable
if (@($app.app.windows).Count -ne 1 -or $app.app.windows[0].Contains('additionalBrowserArgs') -or $app.app.windows[0].Contains('proxyUrl')) { throw 'Stock windows do not match verified override case' }
$hash = (Get-FileHash -Algorithm SHA256 $file).Hash
$windows = @($app.app.windows)
$windows[0]['additionalBrowserArgs'] = '--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required --remote-debugging-address=127.0.0.1 --remote-debugging-port=49231'
$override = [ordered]@{app=[ordered]@{windows=$windows}}
$path = "$env:RUNNER_TEMP/tomo-validation-config.json"
$override | ConvertTo-Json -Depth 20 -Compress | Set-Content $path -Encoding utf8NoBOM
if ((Get-FileHash -Algorithm SHA256 $file).Hash -ne $hash) { throw 'Stock product config changed' }
$relativeEvidence = '../../../evidence'
New-Item -ItemType Directory -Path $relativeEvidence -Force | Out-Null
@{ product='e844ace1511c5be7f65571ddb17384addb39ba95'; tree='165bce723f4b64af2dfba9e398111fc21516a62e'; configMode='validation-only-window-browser-args'; stockConfig=$hash; overrideSha256=(Get-FileHash $path -Algorithm SHA256).Hash; override=$override} | ConvertTo-Json -Depth 24 | Set-Content "$relativeEvidence/tauri-config-override.json"

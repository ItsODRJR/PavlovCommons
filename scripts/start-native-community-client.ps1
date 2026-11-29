param([switch]$RestartClient)
# Local endpoint-modified protocol test; not a multiplayer-ready release.
$ErrorActionPreference='Stop'
$taskProject=Split-Path -Parent $PSScriptRoot
$taskReceipt=Get-Content -LiteralPath (Join-Path $taskProject '.local\native-client-probe.json') -Raw | ConvertFrom-Json
$taskBin='C:\Program Files (x86)\Steam\steamapps\content\app_555160\depot_555161\Pavlov\Binaries\Win64'
$taskFile=Join-Path $taskBin $taskReceipt.outputName
if($taskReceipt.outputName -notmatch '^Pavlov-Community-Probe-[a-f0-9]{8}\.exe$'){throw 'Unknown community probe name'}
if($taskReceipt.masterUrl -ne 'http://127.0.0.1:3107'){throw 'This diagnostic requires the local loopback service'}
if(-not (Get-NetTCPConnection -LocalAddress 127.0.0.1 -LocalPort 3107 -State Listen -ErrorAction SilentlyContinue)){throw 'Start node scripts/native-directory-probe.mjs first'}
if(-not (Get-Process steam -ErrorAction SilentlyContinue)){throw 'Start Steam and sign into the Pavlov-owning account first'}
if((Get-FileHash -LiteralPath $taskFile -Algorithm SHA256).Hash -ne $taskReceipt.probeSha256){throw 'Community probe differs from its local receipt'}
if((Get-FileHash -LiteralPath (Join-Path $taskBin 'Pavlov-Win64-Shipping.exe') -Algorithm SHA256).Hash -ne $taskReceipt.originalSha256){throw 'Original client changed'}
if((Get-FileHash -LiteralPath (Join-Path $taskBin 'steam_api64.dll') -Algorithm SHA256).Hash -ne 'A178F19A516023EFC3CC30B1E90FBEDA838D08D4F1FA006B895608D67FA60EAC'){throw 'Original Steam API DLL changed'}
$taskClients=@(Get-CimInstance Win32_Process | Where-Object { $_.Name -match '^Pavlov-(Win64-Shipping|Community-Probe(?:-[a-f0-9]{8})?)\.exe$' })
foreach($taskClient in $taskClients){
    if(-not $RestartClient){throw 'A Pavlov client is already running. Close it or explicitly use -RestartClient.'}
    if([IO.Path]::GetDirectoryName($taskClient.ExecutablePath) -ne $taskBin){throw 'Client outside this test installation; refusing to stop it'}
}
foreach($taskClient in $taskClients){Stop-Process -Id $taskClient.ProcessId;Wait-Process -Id $taskClient.ProcessId -Timeout 10 -ErrorAction SilentlyContinue}
$taskInfo=[Diagnostics.ProcessStartInfo]::new()
$taskInfo.FileName=$taskFile;$taskInfo.WorkingDirectory=$taskBin;$taskInfo.UseShellExecute=$false
foreach($taskName in @('SteamAppId','SteamGameId','SteamOverlayGameId')){$taskInfo.EnvironmentVariables[$taskName]='555160'}
$taskProcess=[Diagnostics.Process]::Start($taskInfo)
Write-Output "COMMUNITY PROTOCOL TEST: $($taskReceipt.outputName), PID $($taskProcess.Id)"
Write-Output 'Backend: http://127.0.0.1:3107. Original executable and Steam DLL preserved. List rendering is experimental; joining remains unverified.'

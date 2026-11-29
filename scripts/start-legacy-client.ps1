param([string]$ClientDirectory = 'C:\Program Files (x86)\Steam\steamapps\content\app_555160\depot_555161')
# Local diagnostic for the owner-downloaded original client. This is not a
# verified protected multiplayer launch or a replacement for Steam authentication.
$ErrorActionPreference = 'Stop'
if (-not (Get-Process steam -ErrorAction SilentlyContinue)) { throw 'Start Steam and sign into the account which owns Pavlov first.' }
if (Get-Process Pavlov-Win64-Shipping -ErrorAction SilentlyContinue) { throw 'Pavlov is already running.' }
$taskBinaryDirectory = Join-Path $ClientDirectory 'Pavlov\Binaries\Win64'
$taskExpectedFiles = @{
    'Pavlov-Win64-Shipping.exe' = '46C115F1B065F34E11A3EDBC9B966FE4A3092D60ED6BD04AFC48389DD51E8B9C'
    'steam_api64.dll' = 'A178F19A516023EFC3CC30B1E90FBEDA838D08D4F1FA006B895608D67FA60EAC'
}
foreach ($taskName in $taskExpectedFiles.Keys) {
    $taskFile = Join-Path $taskBinaryDirectory $taskName
    if ((Get-FileHash -LiteralPath $taskFile -Algorithm SHA256).Hash -ne $taskExpectedFiles[$taskName]) {
        throw "Original Update 28 file differs: $taskName. No file will be replaced."
    }
}
$taskStartInfo = [Diagnostics.ProcessStartInfo]::new()
$taskStartInfo.FileName = Join-Path $taskBinaryDirectory 'Pavlov-Win64-Shipping.exe'
$taskStartInfo.WorkingDirectory = $taskBinaryDirectory
$taskStartInfo.UseShellExecute = $false
foreach ($taskName in @('SteamAppId','SteamGameId','SteamOverlayGameId')) {
    $taskStartInfo.EnvironmentVariables[$taskName] = '555160'
}
$taskProcess = [Diagnostics.Process]::Start($taskStartInfo)
Write-Output "Started original Update 28 diagnostic client, PID $($taskProcess.Id), using real Steam and its original API DLL."
Write-Output 'Main-menu startup was live-tested. EAC protection, server joining and Workshop player loading are not verified by this command.'

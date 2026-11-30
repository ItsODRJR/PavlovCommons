param([string]$OutputDirectory = 'dist/player')
$ErrorActionPreference = 'Stop'
$taskProject = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$taskCompiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path -LiteralPath $taskCompiler)) { throw 'Install the official .NET Framework 4.x developer tools; csc.exe is missing.' }
$taskOutput = [System.IO.Path]::GetFullPath((Join-Path $taskProject $OutputDirectory))
New-Item -ItemType Directory -Path $taskOutput -Force | Out-Null
$taskExe = Join-Path $taskOutput 'PavlovCommonsSetup.exe'
$taskConfig = Join-Path $taskProject 'config\legacy-build.json'
& $taskCompiler /nologo /target:winexe /optimize+ /platform:anycpu "/win32icon:$(Join-Path $taskProject 'public/brand/app.ico')" "/out:$taskExe" "/win32manifest:$(Join-Path $PSScriptRoot 'app.manifest')" /reference:System.Windows.Forms.dll /reference:System.Drawing.dll /reference:System.Web.Extensions.dll /reference:System.Net.Http.dll "/resource:$taskConfig,legacy-build.json" "/resource:$(Join-Path $taskProject 'config\update22-client-manifest.json'),update22-client-manifest.json" "/resource:$(Join-Path $taskProject 'config\update21-client-manifest.json'),update21-client-manifest.json" (Join-Path $PSScriptRoot 'Setup.cs') (Join-Path $PSScriptRoot 'PlayerApp.cs') (Join-Path $PSScriptRoot 'GameBuilds.cs') (Join-Path $PSScriptRoot 'WorkshopBrowser.cs') (Join-Path $PSScriptRoot 'WorkshopSearch.cs') (Join-Path $PSScriptRoot 'WorkshopHistoryClient.cs')
if ($LASTEXITCODE -ne 0) { throw 'Installer compilation failed' }
$taskHistoryOutput=Join-Path $taskOutput 'WorkshopHistory'
& dotnet publish (Join-Path $taskProject 'scripts\workshop-history\WorkshopHistory.csproj') -c Release -r win-x64 --self-contained true -o $taskHistoryOutput --nologo
if ($LASTEXITCODE -ne 0) { throw 'Workshop history helper compilation failed' }
$taskPackageRoot=Join-Path $env:USERPROFILE '.nuget\packages'
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'steamkit2\3.5.0\lib\net8.0\SteamKit2.dll') -Destination $taskHistoryOutput
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'steamkit2\3.5.0\license.txt') -Destination (Join-Path $taskHistoryOutput 'SteamKit2-LICENSE.txt')
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'steamkit2\3.5.0\3rd party.txt') -Destination (Join-Path $taskHistoryOutput 'SteamKit2-THIRD-PARTY.txt')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'HISTORY-NOTICES.txt') -Destination $taskHistoryOutput
Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'history-licenses') -File | ForEach-Object {Copy-Item -LiteralPath $_.FullName -Destination $taskHistoryOutput}
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'microsoft.netcore.app.runtime.win-x64\8.0.34\LICENSE.TXT') -Destination (Join-Path $taskHistoryOutput 'dotnet-LICENSE.txt')
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'microsoft.netcore.app.runtime.win-x64\8.0.34\THIRD-PARTY-NOTICES.TXT') -Destination (Join-Path $taskHistoryOutput 'dotnet-THIRD-PARTY-NOTICES.txt')
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'system.io.hashing\10.0.12\THIRD-PARTY-NOTICES.TXT') -Destination (Join-Path $taskHistoryOutput 'System.IO.Hashing-NOTICES.txt')
$taskBundleHashes=@{}
Get-ChildItem -LiteralPath $taskHistoryOutput -File | ForEach-Object {$taskBundleHashes[$_.Name]=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()}
$taskBundleHashes | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $taskOutput 'WorkshopHistory-files.json') -Encoding utf8
Get-FileHash -LiteralPath $taskExe -Algorithm SHA256 | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $taskOutput 'SHA256.json') -Encoding utf8
Write-Output "Built unsigned, locally testable setup wizard: $taskExe"

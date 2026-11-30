param([string]$OutputDirectory = 'dist/workshop-history')
$ErrorActionPreference = 'Stop'
$taskProject = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$taskOutput = [IO.Path]::GetFullPath((Join-Path $taskProject $OutputDirectory))
New-Item -ItemType Directory -Path $taskOutput -Force | Out-Null
$taskHistoryOutput = Join-Path $taskOutput 'WorkshopHistory'
& dotnet publish (Join-Path $PSScriptRoot 'WorkshopHistory.csproj') -c Release -r win-x64 --self-contained true -o $taskHistoryOutput --nologo
if ($LASTEXITCODE -ne 0) { throw 'Workshop history helper compilation failed' }
$taskPackageRoot = if ($env:NUGET_PACKAGES) { $env:NUGET_PACKAGES } else { Join-Path $env:USERPROFILE '.nuget\packages' }
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'steamkit2\3.5.0\lib\net8.0\SteamKit2.dll') -Destination $taskHistoryOutput
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'steamkit2\3.5.0\license.txt') -Destination (Join-Path $taskHistoryOutput 'SteamKit2-LICENSE.txt')
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'steamkit2\3.5.0\3rd party.txt') -Destination (Join-Path $taskHistoryOutput 'SteamKit2-THIRD-PARTY.txt')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'HISTORY-NOTICES.txt') -Destination $taskHistoryOutput
Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'licenses') -File | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $taskHistoryOutput }
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'microsoft.netcore.app.runtime.win-x64\8.0.34\LICENSE.TXT') -Destination (Join-Path $taskHistoryOutput 'dotnet-LICENSE.txt')
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'microsoft.netcore.app.runtime.win-x64\8.0.34\THIRD-PARTY-NOTICES.TXT') -Destination (Join-Path $taskHistoryOutput 'dotnet-THIRD-PARTY-NOTICES.txt')
Copy-Item -LiteralPath (Join-Path $taskPackageRoot 'system.io.hashing\10.0.12\THIRD-PARTY-NOTICES.TXT') -Destination (Join-Path $taskHistoryOutput 'System.IO.Hashing-NOTICES.txt')
$taskBundleHashes = [ordered]@{}
Get-ChildItem -LiteralPath $taskHistoryOutput -File | Sort-Object Name | ForEach-Object { $taskBundleHashes[$_.Name]=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() }
[IO.File]::WriteAllText((Join-Path $taskOutput 'WorkshopHistory-files.json'),($taskBundleHashes | ConvertTo-Json)+[Environment]::NewLine,(New-Object Text.UTF8Encoding($false)))
Write-Output "Built Workshop history helper with required notices: $taskHistoryOutput"

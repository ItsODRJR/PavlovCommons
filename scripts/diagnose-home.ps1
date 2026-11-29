# Read-only topology snapshot. Does not alter VPN, router, WSL or firewall state.
param([string]$OutputPath = '.local/home-network.json')
$ErrorActionPreference = 'Stop'
$taskInterfaces = @(Get-NetIPConfiguration | Where-Object { $_.IPv4DefaultGateway } | ForEach-Object {
    [ordered]@{ interface = $_.InterfaceAlias; addresses = @($_.IPv4Address.IPAddress); gateways = @($_.IPv4DefaultGateway.NextHop) }
})
$taskRoute = @(Find-NetRoute -RemoteIPAddress 1.1.1.1 | Select-Object InterfaceAlias,IPAddress,NextHop,DestinationPrefix)
$taskMode = ((& wsl.exe -d Ubuntu-22.04 -- wslinfo --networking-mode | Out-String) -replace "`0",'').Trim()
$taskReport = [ordered]@{
    capturedAtUtc = [DateTime]::UtcNow.ToString('o')
    interfaces = $taskInterfaces
    outboundRoute = $taskRoute
    wslNetworkingMode = $taskMode
    notes = @(
        'No public UDP reachability or router forwarding has been verified.'
        'A VPN outbound route is not evidence of an inbound VPN port mapping.'
        'A TCP portproxy rule does not forward the observed UDP game sockets.'
        'RCON must remain host-only; do not forward port 19100.'
    )
}
$taskParent = Split-Path -Parent $OutputPath
if ($taskParent) { New-Item -ItemType Directory -Path $taskParent -Force | Out-Null }
$taskReport | ConvertTo-Json -Depth 7 | Set-Content -LiteralPath $OutputPath -Encoding utf8
Write-Output "Read-only network snapshot saved to $OutputPath"

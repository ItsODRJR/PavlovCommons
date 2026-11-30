param([string]$Source)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
$brandRoot = Join-Path $projectRoot 'public\brand'
New-Item -ItemType Directory -Path $brandRoot -Force | Out-Null
$original = Join-Path $brandRoot 'artwork.png'
if ($Source -and [IO.Path]::GetFullPath($Source) -ne $original) { Copy-Item -LiteralPath $Source -Destination $original }
Add-Type -AssemblyName System.Drawing
$artwork = [Drawing.Image]::FromFile($original)
try {
    foreach ($size in @(16,32,48,64,128,180,256,512)) {
        $bitmap = New-Object Drawing.Bitmap($size,$size)
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        try {
            $graphics.CompositingQuality = [Drawing.Drawing2D.CompositingQuality]::HighQuality
            $graphics.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $graphics.PixelOffsetMode = [Drawing.Drawing2D.PixelOffsetMode]::HighQuality
            $graphics.DrawImage($artwork,0,0,$size,$size)
            $bitmap.Save((Join-Path $brandRoot "icon-$size.png"),[Drawing.Imaging.ImageFormat]::Png)
        } finally { $graphics.Dispose();$bitmap.Dispose() }
    }
} finally { $artwork.Dispose() }
function Write-Icon([string]$Name,[int[]]$Sizes) {
    $parts = @($Sizes | ForEach-Object { ,([IO.File]::ReadAllBytes((Join-Path $brandRoot "icon-$_.png"))) })
    $stream = [IO.File]::Create((Join-Path $brandRoot $Name))
    $writer = New-Object IO.BinaryWriter($stream)
    try {
        $writer.Write([uint16]0);$writer.Write([uint16]1);$writer.Write([uint16]$Sizes.Count)
        $offset = 6 + 16 * $Sizes.Count
        for ($i=0;$i -lt $Sizes.Count;$i++) {
            $dimension = if ($Sizes[$i] -eq 256) { 0 } else { $Sizes[$i] }
            $writer.Write([byte]$dimension);$writer.Write([byte]$dimension);$writer.Write([byte]0);$writer.Write([byte]0)
            $writer.Write([uint16]1);$writer.Write([uint16]32)
            $writer.Write([uint32]$parts[$i].Length);$writer.Write([uint32]$offset)
            $offset += $parts[$i].Length
        }
        foreach ($part in $parts) { $writer.Write([byte[]]$part) }
    } finally { $writer.Dispose();$stream.Dispose() }
}
Write-Icon 'app.ico' @(16,32,48,64,128,256)
Write-Icon 'favicon.ico' @(16,32,48)
$hashes = [ordered]@{}
Get-ChildItem -LiteralPath $brandRoot -File | Where-Object Extension -In @('.png','.ico') | Sort-Object Name | ForEach-Object { $hashes[$_.Name]=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() }
[IO.File]::WriteAllText((Join-Path $brandRoot 'files.json'),($hashes | ConvertTo-Json)+[Environment]::NewLine,(New-Object Text.UTF8Encoding($false)))
Get-ChildItem -LiteralPath $brandRoot -File | Select-Object Name,Length

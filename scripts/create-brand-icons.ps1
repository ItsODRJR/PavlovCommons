# Rasterize the original code-drawn Commons mark for Windows and web icons.
Add-Type -AssemblyName System.Drawing
$brandRoot = Join-Path $PSScriptRoot '../public/brand'
foreach ($iconSize in @(16,32,48,64,128,180,256,512)) {
    $canvas = [System.Drawing.Bitmap]::new($iconSize,$iconSize)
    $drawing = [System.Drawing.Graphics]::FromImage($canvas)
    $drawing.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $drawing.Clear([System.Drawing.Color]::Transparent)
    $brush = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(42,213,225))
    $scale = $iconSize / 100.0
    foreach ($shape in @('6,88 46,12 66,12 26,88','40,88 80,12 99,12 59,88','34,56 45,35 75,35 64,56')) {
        $points = [System.Drawing.PointF[]]@($shape.Split(' ') | ForEach-Object { $pair=$_.Split(','); [System.Drawing.PointF]::new([single]([double]$pair[0]*$scale),[single]([double]$pair[1]*$scale)) })
        $drawing.FillPolygon($brush,$points)
    }
    $canvas.Save((Join-Path $brandRoot "icon-$iconSize.png"),[System.Drawing.Imaging.ImageFormat]::Png)
    $brush.Dispose(); $drawing.Dispose(); $canvas.Dispose()
}
foreach ($name in @('app.ico','favicon.ico')) {
    $sizes = if ($name -eq 'app.ico') { @(16,32,48,256) } else { @(16,32,48) }
    $stream = [System.IO.MemoryStream]::new(); $writer=[System.IO.BinaryWriter]::new($stream)
    $writer.Write([uint16]0);$writer.Write([uint16]1);$writer.Write([uint16]$sizes.Count)
    $offset=6+16*$sizes.Count
    foreach($iconSize in $sizes) {
        $data=[System.IO.File]::ReadAllBytes((Join-Path $brandRoot "icon-$iconSize.png"))
        $side=if($iconSize -eq 256){0}else{$iconSize}
        $writer.Write([byte]$side);$writer.Write([byte]$side);$writer.Write([byte]0);$writer.Write([byte]0)
        $writer.Write([uint16]1);$writer.Write([uint16]32);$writer.Write([uint32]$data.Length);$writer.Write([uint32]$offset);$offset+=$data.Length
    }
    foreach($iconSize in $sizes){$writer.Write([System.IO.File]::ReadAllBytes((Join-Path $brandRoot "icon-$iconSize.png")))}
    [System.IO.File]::WriteAllBytes((Join-Path $brandRoot $name),$stream.ToArray());$writer.Dispose();$stream.Dispose()
}

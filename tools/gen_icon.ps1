# Dibuja el icono (un rayo sobre naranja) y lo deja en ui/icon.png y ui/zas.ico.
#   pwsh tools/gen_icon.ps1
Add-Type -AssemblyName System.Drawing
$ui = Join-Path $PSScriptRoot '..\ui'

function New-IconPng([int]$side) {
    $bmp = New-Object System.Drawing.Bitmap($side, $side)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.ScaleTransform($side / 120.0, $side / 120.0)
    $square = New-Object System.Drawing.Drawing2D.GraphicsPath
    $r = 52
    $square.AddArc(0, 0, $r, $r, 180, 90); $square.AddArc(120 - $r, 0, $r, $r, 270, 90)
    $square.AddArc(120 - $r, 120 - $r, $r, $r, 0, 90); $square.AddArc(0, 120 - $r, $r, $r, 90, 90)
    $square.CloseFigure()
    $orange = New-Object System.Drawing.SolidBrush([System.Drawing.ColorTranslator]::FromHtml('#e8920c'))
    $g.FillPath($orange, $square)
    $bolt = [System.Drawing.PointF[]]@(
        [System.Drawing.PointF]::new(70, 14), [System.Drawing.PointF]::new(28, 68), [System.Drawing.PointF]::new(56, 68),
        [System.Drawing.PointF]::new(47, 107), [System.Drawing.PointF]::new(93, 50), [System.Drawing.PointF]::new(64, 50))
    $g.FillPolygon([System.Drawing.Brushes]::White, $bolt)
    $g.Dispose()
    $stream = New-Object System.IO.MemoryStream
    $bmp.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    , $stream.ToArray()
}

[IO.File]::WriteAllBytes("$ui\icon.png", (New-IconPng 64))

# Un .ico es una cabecera, un índice y las imágenes (aquí en PNG), una por tamaño.
$sizes = 16, 20, 24, 32, 40, 48, 64, 256
$images = $sizes | ForEach-Object { , (New-IconPng $_) }
$out = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter($out)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $w.Write([byte]($sizes[$i] % 256)); $w.Write([byte]($sizes[$i] % 256)); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($image in $images) { $w.Write([byte[]]$image) }
[IO.File]::WriteAllBytes("$ui\zas.ico", $out.ToArray())

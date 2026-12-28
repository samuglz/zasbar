# Dibuja el icono (una barra de búsqueda con un rayo, sobre naranja) en ui/icon.png y ui/zasbar.ico.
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
    function Box($x, $y, $w, $h, $radius, $color) {
        $d = 2 * $radius
        $path = New-Object System.Drawing.Drawing2D.GraphicsPath
        $path.AddArc($x, $y, $d, $d, 180, 90); $path.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
        $path.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90); $path.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
        $path.CloseFigure()
        $g.FillPath((New-Object System.Drawing.SolidBrush([System.Drawing.ColorTranslator]::FromHtml($color))), $path)
    }
    # Barra ancha y alta para que se reconozca también a 16 px.
    Box 8 32 104 56 15 '#ffffff'
    $bolt = [System.Drawing.PointF[]]@(
        [System.Drawing.PointF]::new(37, 37), [System.Drawing.PointF]::new(20, 64), [System.Drawing.PointF]::new(32, 64),
        [System.Drawing.PointF]::new(27, 83), [System.Drawing.PointF]::new(50, 55), [System.Drawing.PointF]::new(38, 55))
    $g.FillPolygon($orange, $bolt)
    Box 59 46 7 28 3 '#23242a'
    if ($side -ge 32) { Box 73 55 29 10 5 '#c4c6ce' }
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
[IO.File]::WriteAllBytes("$ui\zasbar.ico", $out.ToArray())

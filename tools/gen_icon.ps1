# Dibuja el icono (un trazo diagonal sobre una barra azul) en ui/icon.png y ui/zasbar.ico.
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
    function Brush($color) { New-Object System.Drawing.SolidBrush([System.Drawing.ColorTranslator]::FromHtml($color)) }
    function Stroke($color, $width, $x1, $y1, $x2, $y2) {
        $pen = New-Object System.Drawing.Pen((Brush $color), $width)
        $pen.StartCap = 'Round'; $pen.EndCap = 'Round'
        $g.DrawLine($pen, [single]$x1, [single]$y1, [single]$x2, [single]$y2)
    }
    $g.FillPath((Brush '#1c1d21'), $square)
    Stroke '#ffffff' 14 78 30 46 74   # el golpe
    Stroke '#6b7bff' 12 36 94 84 94   # la barra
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

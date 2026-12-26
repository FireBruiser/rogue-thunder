# Original 2D vector artwork for the clickable controls. No external graphics dependencies.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$art = Join-Path $PSScriptRoot '../game/art'
$white = [Drawing.Brushes]::White
function New-Canvas([int]$width, [int]$height) {
    $script:canvas = [Drawing.Bitmap]::new($width,$height)
    $script:g = [Drawing.Graphics]::FromImage($canvas)
    $g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
}
function Write-Sprite([string]$name) {
    $g.Dispose()
    $canvas.Save((Join-Path $art "$name.png"),[Drawing.Imaging.ImageFormat]::Png)
    $canvas.Dispose()
}
function Add-Shape([string]$points, [switch]$cut) {
    $pts = [Drawing.PointF[]]@($points.Split(' ',[StringSplitOptions]::RemoveEmptyEntries) | ForEach-Object {
        $x,$y=$_.Split(',')
        [Drawing.PointF]::new([float]$x,[float]$y)
    })
    if ($cut) { $g.CompositingMode = [Drawing.Drawing2D.CompositingMode]::SourceCopy }
    $fill = if ($cut) { [Drawing.Brushes]::Transparent } else { $white }
    $g.FillPolygon($fill,$pts)
    $g.CompositingMode = [Drawing.Drawing2D.CompositingMode]::SourceOver
}
foreach ($name in 'tab','outline') {
    New-Canvas 512 216
    Add-Shape '41,1 511,1 471,215 1,215'
    if ($name -eq 'outline') {
        Add-Shape '46,7 504,7 466,209 8,209' -cut
    }
    Write-Sprite $name
}
New-Canvas 144 84
Add-Shape '0,38 68,30 25,2 140,42 25,82 68,52'
Write-Sprite 'bolt'
New-Canvas 100 80
$pen = [Drawing.Pen]::new([Drawing.Color]::White,8)
$g.DrawLine($pen,50,16,50,44)
$g.DrawLine($pen,13,44,87,44)
foreach ($x in 17,83) {
    $g.DrawLine($pen,$x,44,$x,63)
    $g.FillEllipse($white,($x-16),47,32,32)
}
$pen.Dispose()
$g.FillEllipse($white,34,1,32,32)
Write-Sprite 'tree'
New-Canvas 100 80
Add-Shape '3,14 31,2 31,65 3,77'
Add-Shape '36,2 64,14 64,77 36,65'
Add-Shape '69,14 97,2 97,65 69,77'
Write-Sprite 'map'
# Dry-brush accent. Long broken ends leave the middle solid behind labels.
New-Canvas 960 168
$random = [Random]::new(1940)
for ($i=0; $i -lt 420; $i++) {
    $y = $random.Next(9,160)
    $x = (160-$y)*0.67
    $start = $x+$random.Next(4,64)
    $end = $x+$random.Next(781,850)
    $pen = [Drawing.Pen]::new([Drawing.Color]::White,$random.Next(1,6))
    $g.DrawLine($pen, [float]$start, [float]$y, [float]$end, [float]($y-5))
    $pen.Dispose()
}
Add-Shape '129,11 894,7 801,156 39,160'
for ($i=0; $i -lt 140; $i++) {
    $y = $random.Next(12,155)
    $x = (160-$y)*0.69
    if ($i % 2) { $x += 747 } else { $x -= 21 }
    $x += $random.Next(0,57)
    $pen = [Drawing.Pen]::new([Drawing.Color]::White,$random.Next(1,5))
    $g.DrawLine($pen,[float]$x,[float]$y,[float]($x+$random.Next(52,101)),[float]($y-$random.Next(6,27)))
    $pen.Dispose()
}
Write-Sprite 'brush'
# A feathered edge for legibility over a busy painted backdrop.
New-Canvas 1024 16
$g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::None
for ($x=0; $x -lt 1024; $x++) {
    $a = [math]::Min(1.0,(1024-$x)/330)
    $fill = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb([int](255*$a*$a*(3-2*$a)),255,255,255))
    $g.FillRectangle($fill,$x,0,1,16)
    $fill.Dispose()
}
Write-Sprite 'veil'
New-Canvas 32 512
$brush = [Drawing.Drawing2D.LinearGradientBrush]::new([Drawing.Rectangle]::new(0,0,32,512),[Drawing.Color]::FromArgb(0,7,29,40),[Drawing.Color]::FromArgb(255,7,29,40),90.0)
$g.FillRectangle($brush,0,0,32,512)
$brush.Dispose()
Write-Sprite 'wash'
# Individual airframes in profile, nose to the left.
foreach ($name in 'hawk','he112','ki27','hurricane','chaika') {
    New-Canvas 600 190
    $g.ScaleTransform(2,2)
    $g.FillEllipse($white, 14,3,5,86)
    $g.FillEllipse($white, 3,41,24,11)
    switch ($name) {
        'hawk' {
            Add-Shape '24,29 36,23 90,22 106,10 137,10 154,21 173,24 228,36 245,35 258,11 268,4 279,6 286,16 287,44 283,50 224,54 150,67 115,72 48,72 25,65'
            Add-Shape '94,23 107,13 109,23' -cut
            Add-Shape '112,13 132,13 133,23 112,23' -cut
            Add-Shape '135,13 148,22 136,23' -cut
            Add-Shape '49,24 51,24 51,71 49,71' -cut
        }
        'he112' {
            Add-Shape '17,38 37,31 92,28 110,15 124,13 145,17 164,29 236,37 249,13 263,8 273,10 284,26 287,44 281,51 155,62 133,70 89,70 70,65 61,69 41,67 34,58 16,52'
            Add-Shape '98,28 111,18 114,28' -cut
            Add-Shape '114,17 126,16 139,19 142,28 117,28' -cut
            Add-Shape '143,20 158,28 145,28' -cut
        }
        'ki27' {
            $g.TranslateTransform(0,-4)
            Add-Shape '24,26 39,23 87,23 101,11 124,11 145,16 158,24 225,34 237,33 252,12 267,8 278,14 286,32 285,45 237,50 148,61 94,66 39,64 24,61'
            Add-Shape '95,23 102,14 105,23' -cut
            Add-Shape '105,14 121,14 122,23 108,23' -cut
            Add-Shape '124,14 141,19 149,24 125,23' -cut
            Add-Shape '50,24 52,24 52,64 50,64' -cut
            Add-Shape '83,63 99,63 87,77 102,84 68,90 63,85'
            $g.FillEllipse($white,68,83,14,12)
        }
        'hurricane' {
            Add-Shape '16,37 30,31 85,28 107,27 117,15 149,15 165,19 173,19 174,5 176,19 235,33 246,31 264,7 275,7 283,16 290,44 284,51 191,62 165,68 156,76 122,76 115,68 56,66 30,57 16,53'
            Add-Shape '111,27 118,18 119,27' -cut
            Add-Shape '122,18 137,18 137,27 122,27' -cut
            Add-Shape '140,18 149,18 162,25 140,27' -cut
            Add-Shape '43,38 85,38 81,41 43,41' -cut
        }
        'chaika' {
            $g.TranslateTransform(21,0)
            $g.ScaleTransform(0.84,1)
            $g.FillEllipse($white,8,39,23,13)
            Add-Shape '9,26 23,22 76,23 112,30 123,36 138,27 218,35 233,32 244,14 256,8 269,11 281,25 286,46 279,54 139,73 45,76 9,67'
            Add-Shape '23,9 38,5 149,7 167,12 34,16 33,12'
            Add-Shape '35,14 41,14 66,65 61,65'
            Add-Shape '115,12 120,12 79,67 74,67'
            Add-Shape '82,14 87,14 99,34 94,34'
            Add-Shape '30,23 32,23 32,71 30,71' -cut
            $g.FillEllipse($white,121,21,12,13)
        }
    }
    $g.FillEllipse($white,219,38,80,7)
    $g.FillEllipse($white,250,51,9,8)
    Add-Shape '53,58 63,53 90,50 134,52 180,57 109,55 71,56' -cut
    Add-Shape '47,62 58,57 111,56 179,62 137,64 65,66'
    Write-Sprite $name
}

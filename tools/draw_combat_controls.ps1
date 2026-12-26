# Vector masters for the live cockpit instruments. Run with PowerShell on Windows.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$art = Join-Path $PSScriptRoot '../game/art/hud'
New-Item -Path $art -ItemType Directory -Force | Out-Null
$ivory = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(255,235,193))
$ink = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(244,6,29,40))
$red = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(201,45,24))
$white = [Drawing.Brushes]::White
function Start-Plate([int]$width,[int]$height){
    $script:sheet = [Drawing.Bitmap]::new($width,$height)
    $script:g = [Drawing.Graphics]::FromImage($sheet)
    $g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
}
function Save-Plate([string]$name) {
    $g.Dispose()
    $sheet.Save((Join-Path $art "$name.png"),[Drawing.Imaging.ImageFormat]::Png)
    $sheet.Dispose()
}
function Add-Contour([string]$coords,$fill=$ink,$stroke=$ivory,[float]$weight=5){
    $pts=[Drawing.PointF[]]@($coords.Split(' ') | ForEach-Object {
        $x,$y=$_.Split(',')
        [Drawing.PointF]::new([float]$x,[float]$y)
    })
    if($fill){$g.FillPolygon($fill,$pts)}
    if($stroke) {
        $pen=[Drawing.Pen]::new($stroke,$weight)
        $pen.LineJoin=[Drawing.Drawing2D.LineJoin]::Round
        $g.DrawPolygon($pen,$pts)
        $pen.Dispose()
    }
}
Start-Plate 920 652
Add-Contour '59,4 900,4 915,20 849,576 805,647 5,647 49,21' $ink $ivory 6
Save-Plate 'flight'
Start-Plate 840 390
Add-Contour '78,4 821,4 835,16 796,344 764,385 5,385 42,62' $ink $ivory 6
Save-Plate 'damage'
Start-Plate 2048 172
Add-Contour '84,4 2043,4 1966,168 5,168 52,45' $ink $ivory 7
Save-Plate 'coach'
Start-Plate 1440 112
Add-Contour '58,4 1434,4 1382,108 6,108' $ink $ivory 7
Save-Plate 'tape'
Start-Plate 76 300
Add-Contour '58,1 74,1 18,299 2,299' $white $null
Save-Plate 'slash'
Start-Plate 820 216
Add-Contour '86,4 815,4 738,212 5,212' $ink $ivory 6
Add-Contour '787,1 819,1 740,215 708,215' $red $null
Save-Plate 'target'
foreach ($kind in 'tag','leader'){
    Start-Plate 720 166
    $fill=if($kind -eq 'leader'){[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(218,95,65,19))}else{[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(218,179,44,23))}
    $border=if($kind -eq 'leader'){[Drawing.Brushes]::Gold}else{$ivory}
    Add-Contour '59,3 715,3 661,111 5,111' $fill $border 5
    Add-Contour '360,114 384,138 360,162 336,138' $fill $border 5
    $fill.Dispose()
    Save-Plate $kind
}
Start-Plate 92 78
Add-Contour '46,4 88,74 4,74' $red $ivory 4
Save-Plate 'pointer'
Start-Plate 120 92
foreach($x in 4,44,84) {
    $g.TranslateTransform($x,0)
    Add-Contour '1,41 5,17 11,4 15,1 20,4 26,17 30,41' $white $null
    $g.FillRectangle($white,1,45,29,38)
    $g.FillRectangle($white,0,86,31,6)
    $g.ResetTransform()
}
Save-Plate 'ammo'
foreach ($kind in 'track','fill'){
    Start-Plate 600 54
    for($i=0;$i -lt 10;$i++) {
        $g.TranslateTransform(($i*57),0)
        $fill = if ($kind -eq 'fill') { $white } else { $null }
        Add-Contour '33,3 81,3 52,51 4,51' $fill $white 3
        $g.ResetTransform()
    }
    Save-Plate $kind
}
# Circular head-up radar and player silhouette.
Start-Plate 600 600
$g.FillEllipse($ink,1,1,598,598)
$pen=[Drawing.Pen]::new($ivory,7)
$g.DrawEllipse($pen,16,16,568,568)
$pen.Width=2.4
foreach($radius in 94,188){
    $g.DrawEllipse($pen,(300-$radius),(300-$radius),($radius*2),($radius*2))
}
$g.DrawLine($pen,16,300,584,300)
$g.DrawLine($pen,300,16,300,584)
$g.TranslateTransform(300,300)
for($i=0;$i -lt 36;$i++){
    $pen.Width=if($i%9 -eq 0){10}else{3}
    $end=if($i%9 -eq 0){238}elseif($i%3 -eq 0){263}else{273}
    $g.DrawLine($pen,0,284,0,$end)
    $g.RotateTransform(10)
}
$pen.Dispose()
$g.ResetTransform()
Add-Contour '300,2 327,45 273,45' $ivory $ink 6
$mint=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(152,220,175))
Add-Contour '300,267 307,276 308,290 334,297 334,306 307,304 304,318 315,322 315,327 285,327 285,322 296,318 293,304 266,306 266,297 292,290 293,276' $mint $ivory 2
$mint.Dispose()
Save-Plate 'scope'
# Boresight has a thin dark keyline so it remains visible against bright cloud.
Start-Plate 300 300
$g.TranslateTransform(150,150)
foreach($pass in 0,1) {
    $pen=if(!$pass){[Drawing.Pen]::new([Drawing.Color]::FromArgb(110,5,25,36),12)}else{[Drawing.Pen]::new($ivory,6)}
    $g.DrawEllipse($pen,-106,-106,212,212)
    for($i=0;$i -lt 8;$i++){
        if($i%2){$g.DrawLine($pen,0,91,0,110)}else{$g.DrawLine($pen,0,78,0,146)}
        $g.RotateTransform(45)
    }
    $pen.Dispose()
}
$g.FillEllipse($ivory,-13,-13,26,26)
$g.FillEllipse($red,-10,-10,20,20)
Save-Plate 'sight'
# One transparent overlay per independently damageable aircraft section.
$parts=[ordered]@{
    'body'='173,86 227,86 230,158 223,219 216,261 209,340 199,365 190,340 184,261 177,219 170,158'
    'left'='175,118 176,202 22,185 6,172 8,145 19,137'
    'right'='225,118 224,202 378,185 394,172 392,145 381,137'
    'engine'='174,90 174,45 180,20 192,6 208,6 220,20 226,45 226,90'
    'tail'='187,301 196,292 204,292 213,301 275,313 282,323 281,340 203,348 200,363 197,348 119,340 118,323 125,313'
    'pilot'='186,125 191,112 200,107 209,112 214,125 214,164 204,187 196,187 186,164'
}
foreach ($part in $parts.Keys){
    Start-Plate 400 370
    Add-Contour $parts[$part] $white $null
    Save-Plate $part
}
Start-Plate 400 370
foreach ($part in $parts.Keys){Add-Contour $parts[$part] $null $ink 4}
Add-Contour '199,5 190,8 180,20 174,45 174,118 19,137 8,145 6,172 22,185 176,202 184,261 187,301 125,313 118,323 119,340 197,348 200,363 203,348 281,340 282,323 275,313 213,301 216,261 224,202 378,185 394,172 392,145 381,137 226,118 226,45 220,20 210,8' $null $ivory 6
Add-Contour '188,38 200,19 212,38' $ink $null
Save-Plate 'outline'
$ink.Dispose()
$red.Dispose()
$ivory.Dispose()

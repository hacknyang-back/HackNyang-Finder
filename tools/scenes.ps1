# 08 합성 자료만 새 폴더에 생성. 평가 결과나 제품 구현은 읽지 않는다.
param([switch]$Final)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Join-Path (Resolve-Path lab) ("scenes-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
$seed = if ($Final) { 162000 } else { 12000 }
$rng = [Random]::new($seed)
$jpg = [Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq image/jpeg
function Save-Scene($b,$name,[long]$quality=90) {
    $params=[Drawing.Imaging.EncoderParameters]::new(1)
    $params.Param[0]=[Drawing.Imaging.EncoderParameter]::new([Drawing.Imaging.Encoder]::Quality,$quality)
    $b.Save((Join-Path $root "$name.jpg"),$jpg,$params)
    $params.Dispose()
}
foreach($n in 1..100) {
    $b=[Drawing.Bitmap]::new(384,256)
    $g=[Drawing.Graphics]::FromImage($b)
    $g.Clear([Drawing.Color]::AliceBlue)
    foreach($i in 1..20) {
        $brush=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb($rng.Next(256),$rng.Next(256),$rng.Next(256)))
        $g.FillEllipse($brush,$rng.Next(-40,320),$rng.Next(-50,210),$rng.Next(38,210),$rng.Next(30,190))
        $brush.Dispose()
    }
    Save-Scene $b "$n-a"
    Copy-Item -LiteralPath "$root\$n-a.jpg" -Destination "$root\$n-copy.jpg"
    Save-Scene $b "$n-q" 48
    $s=[Drawing.Bitmap]::new($b,144,96)
    Save-Scene $s "$n-small"
    $s.Dispose()
    $g.FillRectangle([Drawing.Brushes]::Snow,24,40,12,8)
    Save-Scene $b "$n-edit"
    $g.FillEllipse([Drawing.Brushes]::DarkGreen,120,130,38,50)
    Save-Scene $b "$n-next"
    $g.Dispose()
    $b.RotateFlip([Drawing.RotateFlipType]::Rotate90FlipNone)
    Save-Scene $b "$n-turn"
    $b.Dispose()
    $b=[Drawing.Bitmap]::new(256,384)
    $g=[Drawing.Graphics]::FromImage($b)
    $g.Clear([Drawing.Color]::Black)
    Save-Scene $b "$n-blank"
    $check=[Drawing.Bitmap]::new((Join-Path $root "$n-blank.jpg"))
    try {
        if ($check.GetPixel(128,192).R -ne 0 -or $check.GetPixel(255,383).R -ne 0) {throw 'blank fixture mismatch'}
    } finally { $check.Dispose() }
    $g.DrawString("terminal 10.24.0.$n",[Drawing.SystemFonts]::DefaultFont,[Drawing.Brushes]::White,10,12)
    Save-Scene $b "$n-screen"
    $g.FillRectangle([Drawing.Brushes]::Orange,50,60,$n,45)
    Save-Scene $b "$n-other"
    $g.Dispose()
    $b.Dispose()
    if($n -le 30) {
        $id=$seed+$n
        $lesson=@("Linux $id","lab $id network","docker run -p 8080:80","ip 10.24.0.$n","volume /srv/$id")
        $lesson | Set-Content -Encoding utf8 "$root\$n-a.txt"
        $lesson[0,1,3,2,4] | Set-Content -Encoding utf8 "$root\$n-shuffle.md"
        ($lesson -replace '8080','8081' -replace ' -p ',' -P ') | Set-Content -Encoding utf8 "$root\$n-change.md"
        $lesson | Set-Content -Encoding utf8 "$root\$n-renamed.md"
    }
}
foreach($width in 4032,5664,8000) {
    $b=[Drawing.Bitmap]::new($width,($width*3/4))
    $g=[Drawing.Graphics]::FromImage($b)
    $g.Clear([Drawing.Color]::Beige)
    $g.FillEllipse([Drawing.Brushes]::Teal,0,0,$width,($width/2))
    Save-Scene $b "large-$width"
    $g.Dispose()
    $b.Dispose()
}
$root

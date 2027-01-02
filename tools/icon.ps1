# finder-cat.png를 줄여 아이콘을 만든다. 그림을 새로 그리지 않는다. 가장 작은 크기는 서류철 부분만 쓴다.
param([string]$Preview)
Add-Type -AssemblyName System.Drawing
$root = Split-Path $PSScriptRoot
$cat = [Drawing.Bitmap]::new("$root\assets\finder-cat.png")
function Shrink($size, $area) {
    $b = [Drawing.Bitmap]::new($size, $size, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($b)
    $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'; $g.CompositingQuality = 'HighQuality'
    $k = [Math]::Min($size / $area.Width, $size / $area.Height)
    $w = $area.Width * $k; $h = $area.Height * $k
    if ($area -eq $files) {
        # 서류철의 바깥선만 남기고 고양이 몸은 비운다.
        $line = [Drawing.PointF[]]@(foreach ($p in @(243,446),@(262,436),@(386,436),@(404,431),@(486,446),@(480,690),@(432,718),@(408,718),@(254,672)) {
            [Drawing.PointF]::new(($size - $w) / 2 + ($p[0] - $area.X) * $k, ($size - $h) / 2 + ($p[1] - $area.Y) * $k) })
        $path = [Drawing.Drawing2D.GraphicsPath]::new(); $path.AddPolygon($line); $g.SetClip($path)
    }
    $g.DrawImage($cat, [Drawing.RectangleF]::new(($size - $w) / 2, ($size - $h) / 2, $w, $h), $area, 'Pixel')
    $g.Dispose(); $b
}
$whole = [Drawing.RectangleF]::new(0, 0, $cat.Width, $cat.Height)
$face = [Drawing.RectangleF]::new(56, 0, 536, 424)
$files = [Drawing.RectangleF]::new(238, 430, 248, 290)
$images = foreach ($s in 16, 20, 24, 32, 48, 64, 256) {
    $area = if ($s -le 16) { $files } elseif ($s -le 48) { $face } else { $whole }
    $b = Shrink $s $area
    if ($Preview) { $b.Save("$Preview\icon-$s.png") }
    $m = [IO.MemoryStream]::new(); $b.Save($m, [Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
    , @($s, $m.ToArray())
}
$out = [IO.MemoryStream]::new(); $w = [IO.BinaryWriter]::new($out)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$images.Count)
$at = 6 + 16 * $images.Count
foreach ($i in $images) {
    $n = [byte]($i[0] % 256)
    $w.Write($n); $w.Write($n); $w.Write([byte]0); $w.Write([byte]0); $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$i[1].Length); $w.Write([uint32]$at); $at += $i[1].Length
}
foreach ($i in $images) { $w.Write([byte[]]$i[1]) }
[IO.File]::WriteAllBytes("$root\assets\finder.ico", $out.ToArray())
"finder.ico $($out.Length) B"

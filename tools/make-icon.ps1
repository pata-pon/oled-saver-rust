# Generates the Bauhaus-style OLED Saver application icon:
#   assets/OledSaverPixIcon.ico  (multi-size, DIB/BMP entries + 256px PNG entry)
#   assets/OledSaverPixIcon.png  (512px preview)
# Original project artwork; requires Windows PowerShell 5.1+ (System.Drawing).
param(
    [string]$AssetsDir = (Join-Path $PSScriptRoot '..\assets')
)

Add-Type -AssemblyName System.Drawing
$ErrorActionPreference = 'Stop'

function New-IconBitmap([int]$size) {
    $ss = if ($size -le 48) { 8 } else { 4 }
    $big = $size * $ss
    $bmp = New-Object System.Drawing.Bitmap $big, $big, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    $s = [single]$big
    # Rounded-square ink background.
    $r = 0.20 * $s
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $path.AddArc(0, 0, $d, $d, 180, 90)
    $path.AddArc($s - $d, 0, $d, $d, 270, 90)
    $path.AddArc($s - $d, $s - $d, $d, $d, 0, 90)
    $path.AddArc(0, $s - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    $bg = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 26, 29, 34))
    $g.FillPath($bg, $path)
    # Subtle warm frame so the tile reads on dark taskbars too.
    $frameW = [Math]::Max(1.0, 0.028 * $s)
    $framePen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255, 58, 64, 75)), $frameW
    $inset = $frameW / 2 + 0.012 * $s
    $framePath = New-Object System.Drawing.Drawing2D.GraphicsPath
    $fr = 0.18 * $s
    $fd = 2 * $fr
    $fs = $s - 2 * $inset
    $framePath.AddArc($inset, $inset, $fd, $fd, 180, 90)
    $framePath.AddArc($inset + $fs - $fd, $inset, $fd, $fd, 270, 90)
    $framePath.AddArc($inset + $fs - $fd, $inset + $fs - $fd, $fd, $fd, 0, 90)
    $framePath.AddArc($inset, $inset + $fs - $fd, $fd, $fd, 90, 90)
    $framePath.CloseFigure()
    $g.DrawPath($framePen, $framePath)

    function Brush([int]$r, [int]$gy, [int]$b) {
        New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, $r, $gy, $b))
    }
    # Yellow dome (half-disc) rising from the baseline.
    $cx = 0.385 * $s; $cy = 0.735 * $s; $rad = 0.285 * $s
    $dome = Brush 224 166 62
    $g.FillPie($dome, [single]($cx - $rad), [single]($cy - $rad), [single](2 * $rad), [single](2 * $rad), 180, 180)
    # Red square (upper right).
    $red = Brush 199 74 62
    $rx = 0.595 * $s; $ry = 0.225 * $s; $rs = 0.26 * $s
    $g.FillRectangle($red, [single]$rx, [single]$ry, [single]$rs, [single]$rs)
    # Blue square (lower right, overlaps the dome edge).
    $blue = Brush 63 111 143
    $bx = 0.60 * $s; $by = 0.545 * $s; $bs = 0.245 * $s
    $g.FillRectangle($blue, [single]$bx, [single]$by, [single]$bs, [single]$bs)
    # Cream dot (upper left).
    $cream = Brush 233 226 213
    $dot = 0.105 * $s
    $g.FillEllipse($cream, [single](0.165 * $s), [single](0.20 * $s), [single]$dot, [single]$dot)

    $g.Dispose(); $path.Dispose(); $framePath.Dispose()
    $bg.Dispose(); $framePen.Dispose(); $dome.Dispose(); $red.Dispose(); $blue.Dispose(); $cream.Dispose()

    $out = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $og = [System.Drawing.Graphics]::FromImage($out)
    $og.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $og.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $og.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $og.Clear([System.Drawing.Color]::Transparent)
    $og.DrawImage($bmp, (New-Object System.Drawing.Rectangle 0, 0, $size, $size), 0, 0, $big, $big, [System.Drawing.GraphicsUnit]::Pixel)
    $og.Dispose(); $bmp.Dispose()
    return $out
}

function Get-PngBytes([System.Drawing.Bitmap]$bmp) {
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    return $ms.ToArray()
}

# DIB (BITMAPINFOHEADER + bottom-up BGRA pixels + empty AND mask) for maximum
# CreateIconFromResourceEx / shell compatibility.
function Get-IconDibBytes([System.Drawing.Bitmap]$bmp) {
    $w = $bmp.Width; $h = $bmp.Height
    $ms = New-Object System.IO.MemoryStream
    $bw = New-Object System.IO.BinaryWriter $ms
    $bw.Write([uint32]40)            # biSize
    $bw.Write([int32]$w)             # biWidth
    $bw.Write([int32]($h * 2))       # biHeight (XOR + AND)
    $bw.Write([uint16]1)             # biPlanes
    $bw.Write([uint16]32)            # biBitCount
    $bw.Write([uint32]0)             # biCompression BI_RGB
    $bw.Write([uint32]($w * $h * 4)) # biSizeImage
    $bw.Write([int32]0); $bw.Write([int32]0)
    $bw.Write([uint32]0); $bw.Write([uint32]0)
    $rect = New-Object System.Drawing.Rectangle 0, 0, $w, $h
    $data = $bmp.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $row = New-Object byte[] ($w * 4)
    for ($y = $h - 1; $y -ge 0; $y--) {
        $ptr = [IntPtr]($data.Scan0.ToInt64() + $y * $data.Stride)
        [System.Runtime.InteropServices.Marshal]::Copy($ptr, $row, 0, $w * 4)
        $bw.Write($row)
    }
    $bmp.UnlockBits($data)
    # AND mask: 1 bit per pixel, rows padded to 32 bits; all zero (alpha channel defines transparency).
    $maskRow = [int]([Math]::Ceiling($w / 32.0) * 4)
    $zero = New-Object byte[] $maskRow
    for ($y = 0; $y -lt $h; $y++) { $bw.Write($zero) }
    $bw.Flush()
    return $ms.ToArray()
}

$sizes = @(16, 20, 24, 32, 48, 64)
$entries = @()
foreach ($sz in $sizes) {
    $bmp = New-IconBitmap $sz
    [byte[]]$dib = Get-IconDibBytes $bmp
    $entries += [pscustomobject]@{ Size = $sz; Bytes = $dib; IsPng = $false }
    $bmp.Dispose()
}
# 256px PNG entry for modern shells.
$bmp256 = New-IconBitmap 256
[byte[]]$png = Get-PngBytes $bmp256
$entries += [pscustomobject]@{ Size = 256; Bytes = $png; IsPng = $true }
$bmp256.Dispose()

$icoPath = Join-Path $AssetsDir 'OledSaverPixIcon.ico'
$fs = [System.IO.File]::Create($icoPath)
$w = New-Object System.IO.BinaryWriter $fs
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$entries.Count)
$offset = 6 + 16 * $entries.Count
foreach ($e in $entries) {
    $dim = if ($e.Size -ge 256) { 0 } else { $e.Size }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$e.Bytes.Length); $w.Write([uint32]$offset)
    $offset += $e.Bytes.Length
}
foreach ($e in $entries) { $w.Write([byte[]]$e.Bytes) }
$w.Flush(); $w.Dispose(); $fs.Dispose()

# 512px PNG preview for README / repository rendering.
$preview = New-IconBitmap 512
$preview.Save((Join-Path $AssetsDir 'OledSaverPixIcon.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$preview.Dispose()

Get-Item $icoPath, (Join-Path $AssetsDir 'OledSaverPixIcon.png') | ForEach-Object {
    '{0}: {1} bytes' -f $_.Name, $_.Length
}

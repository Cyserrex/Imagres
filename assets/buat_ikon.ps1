# Membuat ikon Imagres secara reprodusibel: assets/imagres.png (512x512) dan
# assets/imagres.ico (16, 24, 32, 48, 64, 128, 256).
#
# Jalankan dari folder mana pun (Windows PowerShell 5.1 atau PowerShell 7 di Windows):
#   powershell -NoProfile -ExecutionPolicy Bypass -File assets\buat_ikon.ps1
#
# Desain: kotak membulat dengan gradien teal -> indigo, glyph foto (gunung + matahari)
# berwarna putih yang "dijepit" dua chevron dari kiri dan kanan (= kompresi).
# Setiap ukuran digambar langsung (bukan diperkecil dari 512) dan ukuran kecil
# memakai glyph yang disederhanakan supaya tetap terbaca di 16 px.
#
# Entri ICO < 256 disimpan sebagai DIB 32-bit (paling kompatibel: rc/windres, Inno
# Setup, Explorer); entri 256 disimpan sebagai PNG.

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$folder = $PSScriptRoot
if (-not $folder) { $folder = Split-Path -Parent $MyInvocation.MyCommand.Path }

$warnaAtas = [System.Drawing.Color]::FromArgb(255, 20, 184, 166)   # teal  #14B8A6
$warnaBawah = [System.Drawing.Color]::FromArgb(255, 79, 70, 229)   # indigo #4F46E5

function New-JalurBulat([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return $p
}

# Gambar ikon pada ukuran $n x $n. Koordinat desain dalam ruang 512.
function New-Ikon([int]$n) {
    $bmp = New-Object System.Drawing.Bitmap($n, $n, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)
    $s = [single]($n / 512.0)
    $g.ScaleTransform($s, $s)

    $kecil = $n -le 24
    $sedang = $n -le 48

    # Latar: kotak membulat bergradien diagonal. Ukuran kecil memakai margin lebih
    # tipis supaya glyph mendapat piksel sebanyak mungkin.
    if ($kecil) { $m = 0 } else { $m = 16 }
    $latar = New-JalurBulat $m $m (512 - 2 * $m) (512 - 2 * $m) 112
    $kuas = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        (New-Object System.Drawing.PointF(0, 0)), (New-Object System.Drawing.PointF(512, 512)), $warnaAtas, $warnaBawah)
    $g.FillPath($kuas, $latar)

    $putih = [System.Drawing.Color]::White
    $kuasPutih = New-Object System.Drawing.SolidBrush($putih)

    if ($kecil) {
        # Glyph sederhana: gunung besar + matahari, tanpa chevron.
        $gunung = [System.Drawing.PointF[]]@(
            (New-Object System.Drawing.PointF(72, 420)),
            (New-Object System.Drawing.PointF(210, 190)),
            (New-Object System.Drawing.PointF(290, 310)),
            (New-Object System.Drawing.PointF(345, 240)),
            (New-Object System.Drawing.PointF(440, 420)))
        $g.FillPolygon($kuasPutih, $gunung)
        $g.FillEllipse($kuasPutih, 318, 72, 112, 112)
    }
    else {
        # Glyph foto: gunung + matahari di tengah.
        $gunung = [System.Drawing.PointF[]]@(
            (New-Object System.Drawing.PointF(146, 386)),
            (New-Object System.Drawing.PointF(232, 222)),
            (New-Object System.Drawing.PointF(284, 300)),
            (New-Object System.Drawing.PointF(322, 252)),
            (New-Object System.Drawing.PointF(366, 386)))
        $jalurGunung = New-Object System.Drawing.Drawing2D.GraphicsPath
        $jalurGunung.AddPolygon($gunung)
        $g.FillPath($kuasPutih, $jalurGunung)
        $penSudut = New-Object System.Drawing.Pen($putih, 22)
        $penSudut.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
        $g.DrawPath($penSudut, $jalurGunung)
        $g.FillEllipse($kuasPutih, 292, 128, 72, 72)

        # Chevron penjepit kiri dan kanan.
        if ($sedang) { $tebal = 46 } else { $tebal = 38 }
        $penChevron = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(235, 255, 255, 255), $tebal)
        $penChevron.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
        $penChevron.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
        $penChevron.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
        $kiri = [System.Drawing.PointF[]]@(
            (New-Object System.Drawing.PointF(66, 196)),
            (New-Object System.Drawing.PointF(110, 274)),
            (New-Object System.Drawing.PointF(66, 352)))
        $kanan = [System.Drawing.PointF[]]@(
            (New-Object System.Drawing.PointF(446, 196)),
            (New-Object System.Drawing.PointF(402, 274)),
            (New-Object System.Drawing.PointF(446, 352)))
        $g.DrawLines($penChevron, $kiri)
        $g.DrawLines($penChevron, $kanan)
    }

    $g.Dispose()
    return $bmp
}

function Get-BitaPng([System.Drawing.Bitmap]$bmp) {
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    return , $ms.ToArray()
}

# DIB 32-bit untuk entri ICO: BITMAPINFOHEADER + piksel BGRA bawah-ke-atas + mask AND.
function Get-BitaDib([System.Drawing.Bitmap]$bmp) {
    $n = $bmp.Width
    $ms = New-Object System.IO.MemoryStream
    $w = New-Object System.IO.BinaryWriter($ms)
    $w.Write([int32]40); $w.Write([int32]$n); $w.Write([int32]($n * 2))
    $w.Write([int16]1); $w.Write([int16]32); $w.Write([int32]0)
    $w.Write([int32]($n * $n * 4)); $w.Write([int32]0); $w.Write([int32]0)
    $w.Write([int32]0); $w.Write([int32]0)
    $kotak = New-Object System.Drawing.Rectangle(0, 0, $n, $n)
    $data = $bmp.LockBits($kotak, [System.Drawing.Imaging.ImageLockMode]::ReadOnly,
        [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $baris = New-Object byte[] ($n * 4)
    for ($y = $n - 1; $y -ge 0; $y--) {
        [System.Runtime.InteropServices.Marshal]::Copy([IntPtr]($data.Scan0.ToInt64() + $y * $data.Stride), $baris, 0, $n * 4)
        $w.Write($baris)
    }
    $bmp.UnlockBits($data)
    # Mask AND: semua 0 (transparansi diambil dari kanal alfa), baris dibulatkan ke 32 bit.
    $lebarMask = [int]([math]::Ceiling($n / 32.0) * 4)
    $w.Write((New-Object byte[] ($lebarMask * $n)))
    $w.Flush()
    return , $ms.ToArray()
}

# PNG 512.
$besar = New-Ikon 512
$besar.Save((Join-Path $folder 'imagres.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$besar.Dispose()

# ICO.
$ukuran = 16, 24, 32, 48, 64, 128, 256
$isi = @()
foreach ($n in $ukuran) {
    $bmp = New-Ikon $n
    if ($n -ge 256) { $isi += , (Get-BitaPng $bmp) } else { $isi += , (Get-BitaDib $bmp) }
    $bmp.Dispose()
}
$ms = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter($ms)
$w.Write([int16]0); $w.Write([int16]1); $w.Write([int16]$ukuran.Count)
$offset = 6 + 16 * $ukuran.Count
for ($i = 0; $i -lt $ukuran.Count; $i++) {
    $n = $ukuran[$i]
    $b = if ($n -ge 256) { 0 } else { $n }
    $w.Write([byte]$b); $w.Write([byte]$b); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([int16]1); $w.Write([int16]32)
    $w.Write([int32]$isi[$i].Length); $w.Write([int32]$offset)
    $offset += $isi[$i].Length
}
foreach ($b in $isi) { $w.Write($b) }
$w.Flush()
[System.IO.File]::WriteAllBytes((Join-Path $folder 'imagres.ico'), $ms.ToArray())

# Pratinjau ukuran kecil (tidak di-commit) bila diminta: -Pratinjau <folder>.
if ($args.Count -ge 2 -and $args[0] -eq '-Pratinjau') {
    $tujuan = $args[1]
    New-Item -ItemType Directory -Force $tujuan | Out-Null
    $lembar = New-Object System.Drawing.Bitmap(900, 300)
    $gl = [System.Drawing.Graphics]::FromImage($lembar)
    $gl.Clear([System.Drawing.Color]::FromArgb(255, 245, 245, 245))
    $gl.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
    $gl.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
    $x = 10
    foreach ($n in 16, 24, 32, 48, 64) {
        $bmp = New-Ikon $n
        $gl.DrawImage($bmp, $x, 10, $n, $n)
        $gl.DrawImage($bmp, $x, 90, $n * 3, $n * 3)
        $bmp.Dispose()
        $x += [math]::Max($n * 3, 40) + 20
    }
    $gl.Dispose()
    $lembar.Save((Join-Path $tujuan 'pratinjau.png'), [System.Drawing.Imaging.ImageFormat]::Png)
    $lembar.Dispose()
}

Write-Output "Selesai: $(Join-Path $folder 'imagres.png'), $(Join-Path $folder 'imagres.ico')"

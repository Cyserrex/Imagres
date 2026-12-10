# Membuat ikon Imagres secara reprodusibel: assets/imagres.png (512x512) dan
# assets/imagres.ico (16, 24, 32, 48, 64, 128, 256).
#
# Jalankan dari folder mana pun (Windows PowerShell 5.1 atau PowerShell 7 di Windows):
#   powershell -NoProfile -ExecutionPolicy Bypass -File assets\buat_ikon.ps1
#
# Desain (logo pilihan Adny, 10-12-2026): bingkai teal terbuka di belakang kartu foto
# hijau tua dengan gunung dan matahari krem; latar transparan. Digambar ulang sebagai
# vektor dalam ruang koordinat gambar aslinya (1254 px), jadi tajam di setiap ukuran.
#
# Entri ICO < 256 disimpan sebagai DIB 32-bit (paling kompatibel: rc/windres, Inno
# Setup, Explorer); entri 256 disimpan sebagai PNG.

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$folder = $PSScriptRoot
if (-not $folder) { $folder = Split-Path -Parent $MyInvocation.MyCommand.Path }

$teal = [System.Drawing.Color]::FromArgb(255, 0, 167, 158)      # #00A79E
$hijauTua = [System.Drawing.Color]::FromArgb(255, 0, 92, 96)    # #005C60
$krem = [System.Drawing.Color]::FromArgb(255, 253, 240, 223)    # #FDF0DF

# Jalur ala SVG (perintah M, L, C, Z dengan koordinat absolut).
function New-Jalur([string]$perintah) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $t = $perintah -split '\s+' | Where-Object { $_ }
    $i = 0; $x = 0.0; $y = 0.0
    while ($i -lt $t.Count) {
        switch ($t[$i]) {
            'M' { $p.StartFigure(); $x = [single]$t[$i + 1]; $y = [single]$t[$i + 2]; $i += 3 }
            'L' {
                $x2 = [single]$t[$i + 1]; $y2 = [single]$t[$i + 2]
                $p.AddLine([single]$x, [single]$y, $x2, $y2); $x = $x2; $y = $y2; $i += 3
            }
            'C' {
                $k = 1..6 | ForEach-Object { [single]$t[$i + $_] }
                $p.AddBezier([single]$x, [single]$y, $k[0], $k[1], $k[2], $k[3], $k[4], $k[5])
                $x = $k[4]; $y = $k[5]; $i += 7
            }
            'Z' { $p.CloseFigure(); $i += 1 }
            default { throw "Perintah jalur tidak dikenal: $($t[$i])" }
        }
    }
    return $p
}

$jalurBingkai = 'M 403 271 L 847 271 C 912 271 965 324 965 390 L 965 426 C 965 443 951 457 934 457 L 895 457 C 878 457 864 443 864 425 L 864 406 C 864 391 853 380 838 380 L 427 380 C 386 380 352 415 352 458 L 352 872 C 352 886 361 896 373 899 C 384 902 390 911 390 922 L 390 968 C 390 983 379 994 364 994 L 355 994 C 294 994 246 938 246 868 L 246 428 C 246 341 316 271 403 271 Z'
$jalurKartu = 'M 512 490 L 896 490 C 955 490 1002 537 1002 596 L 1002 917 C 1002 976 955 1023 896 1023 L 512 1023 C 453 1023 406 976 406 917 L 406 596 C 406 537 453 490 512 490 Z'
$jalurGunung = 'M 483 942 C 467 942 454 930 454 914 C 454 906 457 898 462 890 L 599 711 C 617 686 651 686 670 711 L 757 823 C 760 828 767 829 771 825 L 809 789 C 824 774 847 775 860 792 L 935 889 C 941 897 945 905 945 914 C 945 930 932 942 917 942 Z'

# Gambar ikon pada ukuran $n x $n. Isi logo (246..1002 x 271..1023) memenuhi kanvas
# dengan margin tipis; ukuran kecil tanpa margin supaya detail mendapat piksel.
function New-Ikon([int]$n) {
    $bmp = New-Object System.Drawing.Bitmap($n, $n, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    if ($n -le 48) { $margin = 0.0 } else { $margin = 0.03 }
    $s = [single]($n * (1 - 2 * $margin) / 756.0)
    $g.TranslateTransform([single]($n / 2.0), [single]($n / 2.0))
    $g.ScaleTransform($s, $s)
    $g.TranslateTransform(-624, -647)

    $g.FillPath((New-Object System.Drawing.SolidBrush($teal)), (New-Jalur $jalurBingkai))
    $g.FillPath((New-Object System.Drawing.SolidBrush($hijauTua)), (New-Jalur $jalurKartu))
    $kuasKrem = New-Object System.Drawing.SolidBrush($krem)
    $g.FillPath($kuasKrem, (New-Jalur $jalurGunung))
    $g.FillEllipse($kuasKrem, 763, 580, 134, 135)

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

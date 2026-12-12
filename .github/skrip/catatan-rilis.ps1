# Ambil bagian "## <versi>" dari CHANGELOG.md sebagai catatan rilis GitHub
# (juga tampil di dialog pembaruan aplikasi). Dipakai rilis.yml; bisa
# dijalankan lokal untuk memeriksa sebelum menaikkan versi:
#   powershell -File .github/skrip/catatan-rilis.ps1 -Versi 0.1.6
# Keluar dengan kode 1 bila bagiannya tidak ada atau kosong.
param(
    [Parameter(Mandatory = $true)][string]$Versi,
    [string]$Changelog = 'CHANGELOG.md',
    [string]$Keluar
)
# Galat apa pun menghentikan skrip dengan kode bukan 0 (rilis tidak lanjut).
$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $Changelog)) {
    Write-Output "::error::$Changelog tidak ditemukan."
    exit 1
}
$baris = [System.IO.File]::ReadAllLines((Resolve-Path -LiteralPath $Changelog).Path, [System.Text.Encoding]::UTF8)

# "## 0.1.6", "## 0.1.6 - 2026-12-20", "## [0.1.6]", "## v0.1.6"; bukan "## 0.1.60".
$judul = '^##\s+\[?v?' + [regex]::Escape($Versi) + '\]?(\s|$)'
$mulai = -1
for ($i = 0; $i -lt $baris.Count; $i++) {
    if ($baris[$i] -match $judul) { $mulai = $i + 1; break }
}
if ($mulai -lt 0) {
    Write-Output "::error::CHANGELOG.md belum punya bagian '## $Versi'. Tulis catatan rilisnya (bahasa Inggris) lalu push lagi."
    exit 1
}
$akhir = $baris.Count
for ($i = $mulai; $i -lt $baris.Count; $i++) {
    if ($baris[$i] -match '^##\s') { $akhir = $i; break }
}
# Rentang terbalik (5..4) di PowerShell tidak kosong: periksa dulu.
$isi = ''
if ($akhir -gt $mulai) { $isi = ($baris[$mulai..($akhir - 1)] -join "`n").Trim() }
if (-not $isi) {
    Write-Output "::error::Bagian '## $Versi' di CHANGELOG.md kosong."
    exit 1
}

if ($Keluar) {
    # Combine: jalur absolut dipakai apa adanya, jalur relatif terhadap folder kerja.
    $Keluar = [System.IO.Path]::Combine((Get-Location).Path, $Keluar)
    # UTF-8 tanpa BOM (Set-Content di PowerShell 5.1 selalu menulis BOM).
    [System.IO.File]::WriteAllText($Keluar, $isi + "`n", (New-Object System.Text.UTF8Encoding $false))
} else {
    Write-Output $isi
}
exit 0

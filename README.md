<img src="assets/imagres.png" width="96" alt="Imagres logo">

# Imagres

Imagres is a Windows image compressor for JPEG, PNG, WebP and TIFF. It reduces file size (and,
optionally, resolution) while keeping the visual quality of your pictures. It ships as a desktop
app (`Imagres.exe`) and a command-line tool (`imagres-cli.exe`), both built on the same engine.

> [!NOTE]
> Imagres is young (0.x versions). Please report problems in
> [Issues](https://github.com/Cyserrex/Imagres/issues).

## Download

Get the latest build from [Releases](https://github.com/Cyserrex/Imagres/releases):

- `Imagres-<version>-Setup.exe`: installer (per user by default, no admin rights needed)
- `Imagres.exe`, `imagres-cli.exe`: portable executables
- `SHA256SUMS.txt`: checksums of all the files above

Requires Windows 10 (1809) or later, 64-bit. Other platforms are not planned.

## Features

- Lossy and lossless compression for JPEG, PNG, WebP and TIFF (via libcaesium: mozjpeg, oxipng,
  libimagequant, libwebp)
- **Visually lossless** mode: for each image, finds the smallest file that still looks identical.
  Candidates from mozjpeg, jpegli and lossless compression compete, and the winner is checked on
  the full image with the [SSIMULACRA2](https://github.com/cloudinary/ssimulacra2) metric (score
  of at least 90 in every part of the image)
- Choice of JPEG encoder (mozjpeg or Google's jpegli) and optional Zopfli compression for PNG
- **Max output size** mode: the best quality under a size limit (bytes, KB, MB or % of the original)
- Convert between formats; resize by dimensions, percentage, long/short edge or fixed width/height
- **Preview** with zoom, side by side or with a draggable compare slider, computed in memory with
  exactly the same settings as the real run
- **Explorer right-click menu**: *Imagres > Compress now* or *Open in Imagres* on images and folders
  (optional in the installer; on Windows 11 it is under *Show more options*)
- Quality presets, from *Best quality* to *Smallest size*
- Output to another folder (optionally keeping the folder structure), a filename suffix, or in place
- Keep metadata but **remove the GPS location** (EXIF and XMP), in place, without rewriting the
  other metadata
- Keep original file dates; move originals to the Recycle Bin or delete them afterwards
- Import whole folders with filters (subfolders, file size, filename regex); drag and drop from Explorer
- Parallel compression with cancellation; actions when finished (open folder, close, sleep, shut down)
- English and Indonesian user interface, light and dark theme
- Built-in updater that verifies the installer's SHA-256 before running it
- **No telemetry**: the only network request is the optional update check to the GitHub API

## Command line

```powershell
imagres-cli -o out photos\ -r --long-edge 1920 --max-size 500KB
imagres-cli --same-folder --suffix _small -q 75 photos\ --include-regex "\.jpe?g$"
imagres-cli -o out --format webp --dry-run --json image.png
imagres-cli -o out --strip-gps photos\
imagres-cli -o out --visually-lossless --zopfli photos\
```

Run `imagres-cli --help` for all options. Exit codes: `0` everything compressed or skipped,
`1` a file failed or the run was cancelled, `2` usage error. Writing over the originals
(`--same-folder` without `--suffix`) requires an explicit `--overwrite`.

## Origin and license

Imagres is a fork of [Caesium Image Compressor](https://github.com/Lymphatus/caesium-image-compressor)
v2.8.5, Copyright © Matteo Paonessa, released under the GNU General Public License v3.0, rewritten
from C++/Qt to Rust. Compression itself is done by [libcaesium](https://github.com/Lymphatus/libcaesium)
(Apache-2.0), by the same author, and [jpegli](https://github.com/google/jpegli) (BSD-3-Clause), by
Google.

Imagres is distributed under the same license: **GPL-3.0**, see [LICENSE](LICENSE). Imagres is not
affiliated with or endorsed by the Caesium project. Please report Imagres issues here, not upstream.
The original C++/Qt code is available in this repository's history before the Rust rewrite.

## Behavior notes

Imagres follows Caesium 2.8.5 closely. Intentional differences:

- **Safer overwrite.** The compressed result is written to a temporary file in the output folder
  and then moved over the target in a single rename. Caesium deleted the target first and then
  copied, which could lose the file if the copy failed.
- **Moving the original.** "Move original to Recycle Bin / delete" now also applies when an older
  output file already exists next to the input. Caesium skipped it in that case.
- **No hidden quality loss when converting or resizing to JPEG.** libcaesium stores its
  intermediate image as a quality 75 JPEG in these cases, which caps the result at any quality
  setting. Imagres prepares the pixels itself and compresses them once.
- **Resizing portrait photos.** All sizes refer to the image as you see it, after the EXIF
  rotation. Removing metadata keeps the orientation, so photos do not end up sideways.
- **Transparency** becomes white when converting to JPEG.
- **Progressive JPEG fallback.** When mozjpeg is compiled with GCC (the `windows-gnu` toolchain),
  it rejects some real-world JPEGs in progressive mode (`Internal JPEG error: 40`, 3 of 40 stock
  Windows JPEGs in our tests). Imagres then retries the file as baseline JPEG and reports a
  warning instead of failing. Release builds use MSVC, where this was not observed.
- **Updates** come from this repository's GitHub Releases and use the Windows certificate store
  and proxy settings, so they also work behind corporate proxies.

Known gap compared to Caesium: there is no system tray icon.

## Repository layout

```
Cargo.toml             Rust workspace (version in [workspace.package])
crates/inti/           imagres_inti: compression engine, no UI
  src/mesin.rs         in-memory pipeline shared by compression and preview
  src/visual.rs        visually lossless mode: search, scoring, verification
  src/jpegli_enc.rs    jpegli encoder with metadata handling
  src/kompres.rs       compress one file (temp file, overwrite, trash, file dates)
  src/pratinjau.rs     in-memory preview with the same parameters
  src/impor.rs         collect files from folders, with filters
  src/gps.rs           remove the GPS location from EXIF/XMP in place
  src/resize.rs        target size calculation (port of Caesium's cResize)
  src/batch.rs         parallel batch compression with cancellation
crates/cli/            imagres-cli.exe
crates/app/            Imagres.exe: Slint desktop app (translations in lang/)
crates/pembaruan/      updater: GitHub Releases check, download, SHA-256 verification
installer/             Inno Setup 6 script
assets/                icon and the script that generates it
```

Identifiers and comments in the Rust code are in Indonesian; user-facing text is English with an
Indonesian translation.

## Building

### Requirements

- [Rust](https://rustup.rs/) 1.90 or newer. CI and releases use the default MSVC toolchain
  (Visual Studio Build Tools). The GNU toolchain (`x86_64-pc-windows-gnu`) also works locally.
- For the GNU toolchain: a MinGW-w64 toolchain such as [WinLibs](https://winlibs.com/)
  (`winget install BrechtSanders.WinLibs.POSIX.MSVCRT`), with its `mingw64\bin` folder at the
  **front** of `PATH` while building, otherwise the build fails inside `dlltool`:

  ```powershell
  $env:PATH = "C:\path\to\winlibs\mingw64\bin;$env:PATH"
  ```
- For MSVC: C code must be compiled as C11, as CI does: `$env:CFLAGS_x86_64_pc_windows_msvc = "/std:c11"`.
- CMake, plus Ninja on MSVC (`$env:CMAKE_GENERATOR = "Ninja"`): jpegli is built from its C++ source.
- Optional: `nasm` on `PATH` enables mozjpeg's SIMD code.

### Build and test

```powershell
cargo build --release
cargo test --workspace
```

The first build compiles libcaesium, its C dependencies and Slint, and takes several minutes.
Outputs: `target\release\Imagres.exe` and `target\release\imagres-cli.exe`.

The tests write real images into temporary folders. They never use the Recycle Bin, and they
never trigger sleep or shutdown (those paths are tested with a mock).

### Releases

The [Rust workflow](.github/workflows/rilis.yml) runs the tests on every push and pull request
(Windows, MSVC toolchain). On a push to `main` it publishes a GitHub Release `v<version>` when the
version in `Cargo.toml` (`[workspace.package] version`) has no tag yet. **To release, bump the
version in `Cargo.toml` and push to `main`.** The release is marked as Latest; a version with a
pre-release label (e.g. `0.2.0-beta.1`) is published as a pre-release instead.

The release contains `Imagres.exe`, `imagres-cli.exe`, the installer `Imagres-<version>-Setup.exe`
built with [Inno Setup 6](https://jrsoftware.org/isinfo.php) from
[`installer/imagres.iss`](installer/imagres.iss), and `SHA256SUMS.txt`. The checksums cover the
installer too: the built-in updater refuses any installer whose checksum is missing or does not
match. To build the installer locally:

```powershell
cargo build --release
ISCC.exe /DVersi=0.1.0 installer\imagres.iss   # output in installer\Output\
```

The icon is generated by [`assets/buat_ikon.ps1`](assets/buat_ikon.ps1)
(`powershell -File assets\buat_ikon.ps1`), which rewrites `assets/imagres.png` and
`assets/imagres.ico`.

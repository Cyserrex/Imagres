<img src="assets/imagres.png" width="96" alt="Imagres logo">

# Imagres

Make JPEG, PNG, WebP and TIFF images smaller without visible quality loss. Imagres is a free and
open source image compressor for Windows, available as a desktop app and a command-line tool.
Everything runs on your computer: nothing is uploaded and nothing is tracked.

**[Download](https://github.com/Cyserrex/Imagres/releases/latest)** ·
[Website](https://www.cyserrex.com/imagres) ·
[Report a problem](https://github.com/Cyserrex/Imagres/issues)

![Imagres main window: file list, side-by-side preview and compression options](assets/screenshot.png)

## Download

Get the latest version from [Releases](https://github.com/Cyserrex/Imagres/releases/latest):

| File | Use it for |
|---|---|
| `Imagres-<version>-Setup.exe` | Installer. No admin rights needed; adds the right-click menu |
| `Imagres.exe` | Desktop app without installing |
| `imagres-cli.exe` | Command line, scripts and automation |
| `SHA256SUMS.txt` | Checksums of the files above |

Requires Windows 10 (1809) or later, 64-bit. The files are not code-signed yet, so Windows
SmartScreen may ask for confirmation the first time you run them.

## Which mode should I use?

| You want | Mode | What to expect |
|---|---|---|
| The smallest file that still looks the same | **Visually lossless (automatic)** | About 25% smaller JPEGs and 54% smaller PNGs in our test*. Slower: a few seconds per photo |
| Not a single pixel changed | **Lossless** | Large savings on PNG, only a few percent on JPEG |
| Fast, predictable results | **High quality** (default) or another preset | Much smaller files; differences may be visible when you zoom in |
| A size limit, such as 500 KB for a form | **Maximum output size** | The best quality that fits |

<sub>* 40 JPEG and 26 PNG files that ship with Windows and common apps. Your results will vary.</sub>

**How the automatic mode works.** For each image, Imagres tries two JPEG encoders (mozjpeg and
Google's jpegli) or the matching PNG/WebP encoder at different qualities, plus lossless
compression, and keeps the smallest result that passes. To pass, every part of the full image
must score at least 90 on [SSIMULACRA2](https://github.com/cloudinary/ssimulacra2), the level its
authors describe as visually lossless. It is a model of human vision, not a guarantee; use the
preview to judge for yourself.

## Features

**Compression**
- JPEG, PNG, WebP and TIFF, with conversion between them
- Quality presets, separate settings per format, choice of JPEG encoder, optional Zopfli for PNG
- Resize by dimensions, percentage, long or short edge, or fixed width or height

**Preview**
- Original and result side by side, or under a draggable compare slider, with zoom
- Uses the same settings as the real run, so the size you see is the size you get (Zopfli, if
  enabled, makes the real file a little smaller)

**Privacy and metadata**
- No telemetry. The only network request is the optional update check on GitHub
- Remove the GPS location and keep the rest of the metadata, or remove it all
- Keep the original file dates

**Everyday use**
- Right-click images or folders in Explorer: *Imagres > Compress now* or *Open in Imagres*
  (under *Show more options* on Windows 11)
- Drag and drop, whole folders, filters by size or file name
- Save next to the original with a suffix, to another folder, or in place
- Originals can go to the Recycle Bin. Files are replaced only after the new one is complete
- English and Indonesian, light and dark theme, built-in updater with checksum verification

## Command line

```powershell
# Smallest files that still look the same
imagres-cli -o out --visually-lossless photos\

# Every photo in a folder tree: at most 1920 px and 500 KB
imagres-cli -o out -r --long-edge 1920 --max-size 500KB photos\

# Convert to WebP and remove the location
imagres-cli -o out --format webp --strip-gps photo.jpg

# Show what would happen, as JSON, without writing anything
imagres-cli -o out --dry-run --json image.png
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

## Differences from Caesium

Imagres started as a port of Caesium 2.8.5. Where it behaves differently on purpose:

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
- **Animated PNG** files stay animated; if an animation cannot be kept, Imagres says so.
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

The first build compiles libcaesium, jpegli and Slint, and takes several minutes (up to half an
hour on a small machine).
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
match. CI also refuses to publish an executable that needs a separate C++ runtime. Running the
workflow manually (`workflow_dispatch`) tests the release build without publishing. To build the installer locally:

```powershell
cargo build --release
ISCC.exe /DVersi=0.1.4 installer\imagres.iss   # output in installer\Output\
```

The icon is generated by [`assets/buat_ikon.ps1`](assets/buat_ikon.ps1)
(`powershell -File assets\buat_ikon.ps1`), which rewrites `assets/imagres.png` and
`assets/imagres.ico`.

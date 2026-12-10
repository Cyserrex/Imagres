# Imagres

Imagres is a Windows image compressor for JPEG, PNG, WebP and TIFF. It reduces file size (and,
optionally, resolution) while keeping the visual quality of your pictures.

> [!IMPORTANT]
> Imagres is being rewritten in Rust. There is **no release yet**. The compression core is done
> and tested; the desktop UI is not built yet. Until it is, the original C++/Qt code stays in this
> repository for reference.

## Origin and license

Imagres is a fork of [Caesium Image Compressor](https://github.com/Lymphatus/caesium-image-compressor)
v2.8.5, Copyright © Matteo Paonessa, released under the GNU General Public License v3.0.
Compression itself is done by [libcaesium](https://github.com/Lymphatus/libcaesium) (Apache-2.0),
by the same author.

Imagres is distributed under the same license: **GPL-3.0**, see [LICENSE](LICENSE). Imagres is not
affiliated with or endorsed by the Caesium project. Please report Imagres issues here, not upstream.

## Platform

Windows 10 (1809) or later, 64-bit. Other platforms are not planned.

## Roadmap

| Phase | Scope | Status |
|---|---|---|
| 1 | `inti` crate: compression pipeline ported from Caesium, with tests | Done |
| 2 | Thin command-line tool on top of `inti` | Planned |
| 3 | Desktop UI (Slint), minimum feature set | Planned |
| 4 | Feature parity with Caesium 2.8.5 (preview, resize, max size, tray, translations) | Planned |
| 5 | Remove the C++/Qt code, installer, updater via GitHub Releases | Planned |

Imagres sends no telemetry. The usage reporting and the Caesium update feed in the old C++ code
will not be carried over.

## Repository layout

```
Cargo.toml          Rust workspace
crates/inti/        imagres_inti: compression pipeline, no UI
  src/kompres.rs    compress one file (temp file, overwrite, trash, file dates)
  src/resize.rs     target size calculation (port of Caesium's cResize)
  src/batch.rs      parallel batch compression with cancellation
  tests/alur.rs     integration tests on real files
src/, views/, ...   original Caesium C++/Qt code (legacy, to be removed)
```

Identifiers and comments in the Rust code are in Indonesian.

## Building (Rust)

### Requirements

- [Rust](https://rustup.rs/) 1.90 or newer with the `x86_64-pc-windows-gnu` toolchain
- A MinGW-w64 toolchain, e.g. [WinLibs](https://winlibs.com/) (`winget install BrechtSanders.WinLibs.POSIX.MSVCRT`).
  libcaesium builds C code (mozjpeg and others) and needs `gcc`, `as` and `dlltool`. `nasm`
  is optional and enables mozjpeg's SIMD code.

The WinLibs `mingw64\bin` folder must be at the **front** of `PATH` while building, otherwise the
build fails inside `dlltool`:

```powershell
$env:PATH = "C:\path\to\winlibs\mingw64\bin;$env:PATH"
```

### Build and test

```powershell
cargo build --release
cargo test -p imagres_inti
```

The first build compiles libcaesium and its C dependencies and takes a few minutes.

The tests write real images into temporary folders. They never use the Recycle Bin: the
"move original to Recycle Bin" path is not covered by automated tests.

### Releases

The [Rust workflow](.github/workflows/rilis.yml) runs the tests on every push and pull request
(Windows, MSVC toolchain). On a push to `main` it also publishes a GitHub Release when:

- the version in `Cargo.toml` (`[workspace.package] version`) has no `v<version>` tag yet, and
- the workspace contains at least one binary target to attach.

To release, bump the version in `Cargo.toml` and push to `main`. The release contains every
`.exe` built from the workspace plus `SHA256SUMS.txt`; 0.x versions are marked as pre-release.
Until the first binary exists (phase 2), the workflow only runs the tests.

## Behavior notes

Imagres follows Caesium 2.8.5 closely. Intentional differences:

- **Safer overwrite.** The compressed result is written to a temporary file in the output folder
  and then moved over the target in a single rename. Caesium deleted the target first and then
  copied, which could lose the file if the copy failed.
- **Moving the original.** "Move original to Recycle Bin / delete" now also applies when an older
  output file already exists next to the input. Caesium skipped it in that case.
- **One-step format conversion.** Conversion is done by libcaesium directly instead of saving an
  intermediate copy at quality 100 first.
- **Progressive JPEG fallback.** With progressive encoding (the default), mozjpeg rejects some
  real-world JPEGs (`Internal JPEG error: 40`, 3 of 40 stock Windows JPEGs in our tests). Imagres
  retries those files as baseline JPEG and reports a warning instead of failing.

## Legacy C++/Qt build

The original Caesium code is still buildable with Qt 6.8 (MinGW), CMake and Rust, as described in
the [upstream README](https://github.com/Lymphatus/caesium-image-compressor#build-from-source).
It is kept only as a reference during the rewrite and is not maintained.

# Changelog

User-facing changes in each Imagres release. When a version is released, its
section below becomes the release notes on GitHub and in the in-app update
dialog, so write it for users, in English.

## 0.1.5 - 2026-12-12

### Safety
- Files that would be written to the same output path (for example two `photo.jpg` from different folders, or `a.png` and `a.jpg` converted to WebP) are no longer processed. Previously one result overwrote the other and both originals could be deleted.
- The "overwrite originals" check now recognises the same folder written differently (`D:/photos`, mapped drives, junctions).
- "Keep folder structure" with inputs from several drives no longer writes results next to the originals.
- An existing file in the input folder is moved to the Recycle Bin before it is replaced.

### Privacy
- "Remove metadata" and "Remove GPS location" now also apply when the original file is kept because the result was not smaller, or because it was already under the size limit.
- Settings saved by 0.1.1–0.1.2 now turn on "Remove GPS location" by default.

### Fixes
- A previous result in the output folder is no longer reported as the new result.
- Starting a new compression cancels a pending sleep or shut down countdown.
- The updater skips releases that have no installer.
- `imagres-cli --json` no longer crashes on file names with invalid characters.

## 0.1.4 - 2026-12-10

- New "Visually lossless" mode: for each image, finds the smallest result that still looks identical to the original (SSIMULACRA2 score of at least 90).
- New JPEG encoder option: jpegli, next to mozjpeg.
- Optional Zopfli step for PNG: a few percent smaller, same pixels, much slower.
- Better JPEG quality when resizing or converting to JPEG.

## 0.1.3 - 2026-12-10

- "Imagres" in the Explorer right-click menu, with "Compress now" and "Open in Imagres"; selected files are collected in one window.
- Remove the GPS location from metadata while keeping the rest of EXIF.
- Compare slider in the preview.
- Quality presets in the compression mode.
- Format column in the file list, options grouped by output format, and safer output defaults (results next to the originals with a `_compressed` suffix).
- New logo.

## 0.1.2 - 2026-12-10

- Select several files in the list with Ctrl and Shift.

## 0.1.1 - 2026-12-10

- First release: Imagres desktop app, `imagres-cli` command-line tool, installer and built-in updater.

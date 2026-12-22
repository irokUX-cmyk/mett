# Mett

**Mett** is a privacy-first Android **Metadata Inspector & Editor** built with a **Rust Core (`mett-core`)** and a **Kotlin + Jetpack Compose (Material 3)** UI.

## Features
- **Local-only inspection & editing** for **JPEG**, **PNG**, **WebP**, **MP4**, and **MOV** (no uploads, originals are never overwritten)
- **EXIF** viewer, inline editor, tag add/delete, and GPS removal
- **IPTC-IIM** (`APP13 / 8BIM 0x0404`) viewer & editor with repeatable keywords
- **MP4 / QuickTime Video** (`udta`/`©xyz`, iTunes `mdir`/`ilst`, QuickTime `mdta` keys+ilst) viewer, inline editor, GPS removal, and streaming chunk-offset (`stco`/`co64`) updates
- **XMP** structured field editor + raw XML editor (including MP4/MOV Adobe XMP `uuid` boxes)
- **Read-only C2PA / Content Credentials badge** (checks JPEG `APP11`, PNG `caBX`, WebP `C2PA`/`JUMB`, MP4/MOV `uuid`/`jumb`, and XMP `DigitalSourceType`)
- **Selective Privacy Clean** bottom sheet
- **Batch Clean & Export** — select multiple images & videos at once, apply shared clean options, and export all copies in one pass
- **Save Copy** exports images to `Pictures/Mett/` and videos to `Movies/Mett/` via Android `MediaStore` (or to the Photos library on iOS)

## Download
Download the latest universal APK (`arm64-v8a` + `x86_64`) from the [Releases](https://github.com/irokUX-cmyk/mett/releases) page.

## Architecture
- `mett-core/` — Pure Rust metadata engine compiled via `cargo-ndk` (Android `libmett_core.so`) and C-FFI (iOS `MettCore.xcframework`)
- `android/` — Native Android app (Kotlin, Jetpack Compose, Material 3, Android Photo Picker)
- `ios/` — Native iOS app (SwiftUI, `PhotosPicker`, `PHPhotoLibrary`, XcodeGen spec)
- `.github/workflows/ios.yml` — Automated macOS build producing `Mett-unsigned.ipa` (for AltStore / Sideloadly / Xcode)

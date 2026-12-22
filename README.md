# Mett

**Mett** is a privacy-first Android **Metadata Inspector & Editor** built with a **Rust Core (`mett-core`)** and a **Kotlin + Jetpack Compose (Material 3)** UI.

## Features
- **Local-only inspection & editing** for **JPEG**, **PNG**, and **WebP** (no uploads, originals are never overwritten)
- **EXIF** viewer, inline editor, tag add/delete, and GPS removal
- **IPTC-IIM** (`APP13 / 8BIM 0x0404`) viewer & editor with repeatable keywords
- **XMP** structured field editor + raw XML editor
- **Read-only C2PA / Content Credentials badge** (checks JPEG `APP11`, PNG `caBX`, WebP `C2PA`/`JUMB`, and XMP `DigitalSourceType`)
- **Selective Privacy Clean** bottom sheet
- **Save Copy** exports to `Pictures/Mett/` via Android `MediaStore`

## Download
Download the latest universal APK (`arm64-v8a` + `x86_64`) from the [Releases](https://github.com/irokUX-cmyk/mett/releases) page.

## Architecture
- `mett-core/` — Pure Rust metadata engine compiled via `cargo-ndk` into `libmett_core.so`
- `android/` — Native Android app (Kotlin, Jetpack Compose, Material 3, Android Photo Picker)

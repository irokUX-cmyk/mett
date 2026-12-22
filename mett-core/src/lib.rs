pub mod c2pa;
pub mod containers;
pub mod exif;
pub mod ffi;
pub mod iptc;
pub mod jni_bridge;
pub mod models;
pub mod xmp;

use containers::{
    build_jpeg, build_png, build_webp, detect_format, extract_png_xmp, is_png_xmp_chunk,
    jpeg_dimensions, make_png_xmp_chunk, parse_jpeg, parse_png, parse_webp, png_dimensions,
    sync_webp_vp8x_flags, webp_dimensions, ContainerError, JpegSegment, PngChunk, WebpChunk,
    JPEG_EXIF_PREFIX, JPEG_PS_PREFIX, JPEG_XMP_PREFIX,
};
use models::{EditRequest, FileInfo, ImageFormat, ImageReport};

/// Inspects EXIF, IPTC, XMP, and read-only C2PA markers from raw JPEG, PNG, or WebP bytes.
pub fn inspect_bytes(data: &[u8]) -> Result<ImageReport, ContainerError> {
    let format = detect_format(data);
    match format {
        ImageFormat::Jpeg => inspect_jpeg(data),
        ImageFormat::Png => inspect_png(data),
        ImageFormat::Webp => inspect_webp(data),
        ImageFormat::Unknown => Err(ContainerError::UnsupportedFormat),
    }
}

/// Applies EXIF, IPTC, and XMP edits/strips losslessly to a new byte buffer.
/// C2PA / Content Credentials segments (APP11, caBX, C2PA/JUMB) are strictly read-only
/// and are preserved untouched.
pub fn apply_edits(data: &[u8], req: &EditRequest) -> Result<Vec<u8>, ContainerError> {
    let format = detect_format(data);
    match format {
        ImageFormat::Jpeg => edit_jpeg(data, req),
        ImageFormat::Png => edit_png(data, req),
        ImageFormat::Webp => edit_webp(data, req),
        ImageFormat::Unknown => Err(ContainerError::UnsupportedFormat),
    }
}

// ---------------------------------------------------------------------------
// JPEG
// ---------------------------------------------------------------------------

fn inspect_jpeg(data: &[u8]) -> Result<ImageReport, ContainerError> {
    let (segments, _) = parse_jpeg(data)?;
    let (width, height) = jpeg_dimensions(&segments);

    let mut exif_data = None;
    let mut ps_data = None;
    let mut raw_xmp = None;
    let mut warnings = Vec::new();

    for seg in &segments {
        if seg.marker == 0xE1 && seg.payload.starts_with(JPEG_EXIF_PREFIX) && exif_data.is_none() {
            exif_data = exif::parse_exif(&seg.payload);
            if exif_data.is_none() {
                warnings.push("Found EXIF segment but failed to decode TIFF structure.".to_string());
            }
        } else if seg.marker == 0xED && seg.payload.starts_with(JPEG_PS_PREFIX) && ps_data.is_none() {
            ps_data = iptc::parse_app13(&seg.payload);
        } else if seg.marker == 0xE1 && seg.payload.starts_with(JPEG_XMP_PREFIX) && raw_xmp.is_none() {
            let xml_bytes = &seg.payload[JPEG_XMP_PREFIX.len()..];
            raw_xmp = std::str::from_utf8(xml_bytes).ok().map(|s| s.to_string());
        }
    }

    let has_gps = exif_data.as_ref().map(|e| e.has_gps()).unwrap_or(false);
    let exif_tags = exif_data.as_ref().map(exif::to_metadata_tags).unwrap_or_default();
    let iptc_tags = ps_data.as_ref().map(iptc::to_metadata_tags).unwrap_or_default();
    let xmp_tags = raw_xmp.as_deref().map(xmp::parse_xmp_tags).unwrap_or_default();
    let c2pa_report = c2pa::scan_jpeg(&segments, raw_xmp.as_deref());

    Ok(ImageReport {
        file_info: FileInfo {
            format: ImageFormat::Jpeg,
            mime_type: ImageFormat::Jpeg.mime_type().to_string(),
            file_size_bytes: data.len() as u64,
            width,
            height,
            has_exif: !exif_tags.is_empty(),
            has_iptc: !iptc_tags.is_empty(),
            has_xmp: raw_xmp.is_some(),
            has_gps,
        },
        exif_tags,
        iptc_tags,
        xmp_tags,
        raw_xmp,
        c2pa: c2pa_report,
        warnings,
    })
}

fn edit_jpeg(data: &[u8], req: &EditRequest) -> Result<Vec<u8>, ContainerError> {
    let (segments, sos_and_rest) = parse_jpeg(data)?;

    let mut exif_data = exif::ExifData::default();
    let mut ps_data = iptc::PhotoshopApp13::default();
    let mut xmp_xml: Option<String> = None;
    let mut kept_segments: Vec<JpegSegment> = Vec::new();

    for seg in segments {
        if seg.marker == 0xE1 && seg.payload.starts_with(JPEG_EXIF_PREFIX) {
            if let Some(parsed) = exif::parse_exif(&seg.payload) {
                exif_data = parsed;
            }
            continue;
        }
        if seg.marker == 0xED && seg.payload.starts_with(JPEG_PS_PREFIX) {
            if let Some(parsed) = iptc::parse_app13(&seg.payload) {
                ps_data = parsed;
            }
            continue;
        }
        if seg.marker == 0xE1 && seg.payload.starts_with(JPEG_XMP_PREFIX) {
            if xmp_xml.is_none() {
                let xml_bytes = &seg.payload[JPEG_XMP_PREFIX.len()..];
                xmp_xml = std::str::from_utf8(xml_bytes).ok().map(|s| s.to_string());
            }
            continue;
        }
        // Keep JFIF/APP0, ICC/APP2, APP11 (C2PA read-only), SOF, DQT, DHT, etc.
        kept_segments.push(seg);
    }

    // Apply EXIF strips & edits
    if req.strip.remove_all_exif {
        exif_data = exif::ExifData::default();
    } else if req.strip.remove_gps {
        exif_data.gps.clear();
    }
    exif::apply_edits(&mut exif_data, &req.exif_edits);

    // Apply IPTC strips & edits
    if req.strip.remove_all_iptc {
        ps_data.records.clear();
    }
    iptc::apply_edits(&mut ps_data, &req.iptc_edits);

    // Apply XMP strips & edits
    if req.strip.remove_all_xmp {
        xmp_xml = None;
    } else if let Some(override_xml) = &req.raw_xmp_override {
        let trimmed = override_xml.trim();
        xmp_xml = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    xmp_xml = xmp::apply_xmp_edits(xmp_xml, &req.xmp_edits);

    // Insert rebuilt metadata right after APP0 (if present) so standard readers find it immediately
    let insert_idx = kept_segments
        .iter()
        .position(|s| s.marker != 0xE0)
        .unwrap_or(kept_segments.len());

    let mut new_meta_segs = Vec::new();
    if !exif_data.is_empty() {
        let payload = exif::build_jpeg_exif_payload(&exif_data);
        if !payload.is_empty() && payload.len() <= u16::MAX as usize - 2 {
            new_meta_segs.push(JpegSegment {
                marker: 0xE1,
                payload,
            });
        }
    }
    if let Some(xml) = xmp_xml {
        let mut payload = Vec::with_capacity(JPEG_XMP_PREFIX.len() + xml.len());
        payload.extend_from_slice(JPEG_XMP_PREFIX);
        payload.extend_from_slice(xml.as_bytes());
        if payload.len() <= u16::MAX as usize - 2 {
            new_meta_segs.push(JpegSegment {
                marker: 0xE1,
                payload,
            });
        }
    }
    if !ps_data.is_empty() {
        let payload = iptc::build_app13(&ps_data);
        if !payload.is_empty() && payload.len() <= u16::MAX as usize - 2 {
            new_meta_segs.push(JpegSegment {
                marker: 0xED,
                payload,
            });
        }
    }

    kept_segments.splice(insert_idx..insert_idx, new_meta_segs);
    Ok(build_jpeg(&kept_segments, &sos_and_rest))
}

// ---------------------------------------------------------------------------
// PNG
// ---------------------------------------------------------------------------

fn inspect_png(data: &[u8]) -> Result<ImageReport, ContainerError> {
    let chunks = parse_png(data)?;
    let (width, height) = png_dimensions(&chunks);

    let mut exif_data = None;
    let mut raw_xmp = None;
    let mut warnings = Vec::new();

    for c in &chunks {
        if &c.chunk_type == b"eXIf" && exif_data.is_none() {
            exif_data = exif::parse_exif(&c.data);
            if exif_data.is_none() {
                warnings.push("Found PNG eXIf chunk but failed to decode TIFF structure.".to_string());
            }
        } else if is_png_xmp_chunk(c) && raw_xmp.is_none() {
            raw_xmp = extract_png_xmp(c);
        }
    }

    let has_gps = exif_data.as_ref().map(|e| e.has_gps()).unwrap_or(false);
    let exif_tags = exif_data.as_ref().map(exif::to_metadata_tags).unwrap_or_default();
    let xmp_tags = raw_xmp.as_deref().map(xmp::parse_xmp_tags).unwrap_or_default();
    let c2pa_report = c2pa::scan_png(&chunks, raw_xmp.as_deref());

    Ok(ImageReport {
        file_info: FileInfo {
            format: ImageFormat::Png,
            mime_type: ImageFormat::Png.mime_type().to_string(),
            file_size_bytes: data.len() as u64,
            width,
            height,
            has_exif: !exif_tags.is_empty(),
            has_iptc: false,
            has_xmp: raw_xmp.is_some(),
            has_gps,
        },
        exif_tags,
        iptc_tags: Vec::new(),
        xmp_tags,
        raw_xmp,
        c2pa: c2pa_report,
        warnings,
    })
}

fn edit_png(data: &[u8], req: &EditRequest) -> Result<Vec<u8>, ContainerError> {
    let chunks = parse_png(data)?;
    let mut exif_data = exif::ExifData::default();
    let mut xmp_xml: Option<String> = None;
    let mut kept: Vec<PngChunk> = Vec::new();

    for c in chunks {
        if &c.chunk_type == b"eXIf" {
            if let Some(parsed) = exif::parse_exif(&c.data) {
                exif_data = parsed;
            }
            continue;
        }
        if is_png_xmp_chunk(&c) {
            if xmp_xml.is_none() {
                xmp_xml = extract_png_xmp(&c);
            }
            continue;
        }
        // Keep IHDR, caBX (C2PA read-only), IDAT, IEND, etc.
        kept.push(c);
    }

    if req.strip.remove_all_exif {
        exif_data = exif::ExifData::default();
    } else if req.strip.remove_gps {
        exif_data.gps.clear();
    }
    exif::apply_edits(&mut exif_data, &req.exif_edits);

    if req.strip.remove_all_xmp {
        xmp_xml = None;
    } else if let Some(override_xml) = &req.raw_xmp_override {
        let trimmed = override_xml.trim();
        xmp_xml = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    xmp_xml = xmp::apply_xmp_edits(xmp_xml, &req.xmp_edits);

    let insert_idx = kept
        .iter()
        .position(|c| &c.chunk_type == b"IHDR")
        .map(|i| i + 1)
        .unwrap_or(0);

    let mut new_chunks = Vec::new();
    if !exif_data.is_empty() {
        let tiff = exif::build_tiff(&exif_data);
        if !tiff.is_empty() {
            new_chunks.push(PngChunk {
                chunk_type: *b"eXIf",
                data: tiff,
            });
        }
    }
    if let Some(xml) = xmp_xml {
        new_chunks.push(make_png_xmp_chunk(&xml));
    }
    kept.splice(insert_idx..insert_idx, new_chunks);

    Ok(build_png(&kept))
}

// ---------------------------------------------------------------------------
// WebP
// ---------------------------------------------------------------------------

fn inspect_webp(data: &[u8]) -> Result<ImageReport, ContainerError> {
    let chunks = parse_webp(data)?;
    let (width, height) = webp_dimensions(&chunks);

    let mut exif_data = None;
    let mut raw_xmp = None;
    let mut warnings = Vec::new();

    for c in &chunks {
        if &c.fourcc == b"EXIF" && exif_data.is_none() {
            exif_data = exif::parse_exif(&c.data);
            if exif_data.is_none() {
                warnings.push("Found WebP EXIF chunk but failed to decode TIFF structure.".to_string());
            }
        } else if &c.fourcc == b"XMP " && raw_xmp.is_none() {
            raw_xmp = std::str::from_utf8(&c.data).ok().map(|s| s.to_string());
        }
    }

    let has_gps = exif_data.as_ref().map(|e| e.has_gps()).unwrap_or(false);
    let exif_tags = exif_data.as_ref().map(exif::to_metadata_tags).unwrap_or_default();
    let xmp_tags = raw_xmp.as_deref().map(xmp::parse_xmp_tags).unwrap_or_default();
    let c2pa_report = c2pa::scan_webp(&chunks, raw_xmp.as_deref());

    Ok(ImageReport {
        file_info: FileInfo {
            format: ImageFormat::Webp,
            mime_type: ImageFormat::Webp.mime_type().to_string(),
            file_size_bytes: data.len() as u64,
            width,
            height,
            has_exif: !exif_tags.is_empty(),
            has_iptc: false,
            has_xmp: raw_xmp.is_some(),
            has_gps,
        },
        exif_tags,
        iptc_tags: Vec::new(),
        xmp_tags,
        raw_xmp,
        c2pa: c2pa_report,
        warnings,
    })
}

fn edit_webp(data: &[u8], req: &EditRequest) -> Result<Vec<u8>, ContainerError> {
    let chunks = parse_webp(data)?;
    let mut exif_data = exif::ExifData::default();
    let mut xmp_xml: Option<String> = None;
    let mut kept: Vec<WebpChunk> = Vec::new();

    for c in chunks {
        if &c.fourcc == b"EXIF" {
            if let Some(parsed) = exif::parse_exif(&c.data) {
                exif_data = parsed;
            }
            continue;
        }
        if &c.fourcc == b"XMP " {
            if xmp_xml.is_none() {
                xmp_xml = std::str::from_utf8(&c.data).ok().map(|s| s.to_string());
            }
            continue;
        }
        // Keep VP8X, VP8/VP8L, ICCP, C2PA/JUMB (read-only), etc.
        kept.push(c);
    }

    if req.strip.remove_all_exif {
        exif_data = exif::ExifData::default();
    } else if req.strip.remove_gps {
        exif_data.gps.clear();
    }
    exif::apply_edits(&mut exif_data, &req.exif_edits);

    if req.strip.remove_all_xmp {
        xmp_xml = None;
    } else if let Some(override_xml) = &req.raw_xmp_override {
        let trimmed = override_xml.trim();
        xmp_xml = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    xmp_xml = xmp::apply_xmp_edits(xmp_xml, &req.xmp_edits);

    if !exif_data.is_empty() {
        let tiff = exif::build_tiff(&exif_data);
        if !tiff.is_empty() {
            kept.push(WebpChunk {
                fourcc: *b"EXIF",
                data: tiff,
            });
        }
    }
    if let Some(xml) = xmp_xml {
        kept.push(WebpChunk {
            fourcc: *b"XMP ",
            data: xml.into_bytes(),
        });
    }

    sync_webp_vp8x_flags(&mut kept);
    Ok(build_webp(&kept))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{StripOptions, TagEdit};

    fn sample_jpeg_with_metadata() -> Vec<u8> {
        let mut exif = exif::ExifData::default();
        exif.ifd0
            .insert(0x010F, exif::make_ascii_entry(0x010F, "TestCam"));
        exif.ifd0
            .insert(0x013B, exif::make_ascii_entry(0x013B, "Jane Doe"));
        exif.gps
            .insert(0x0001, exif::make_ascii_entry(0x0001, "N"));

        let mut ps = iptc::PhotoshopApp13::default();
        ps.records.push(iptc::IptcRecord {
            record: 2,
            dataset: 80,
            value: "Jane Doe".to_string(),
        });
        ps.records.push(iptc::IptcRecord {
            record: 2,
            dataset: 25,
            value: "street".to_string(),
        });

        let xmp_xml = xmp::apply_xmp_edits(
            None,
            &[
                TagEdit {
                    key: "xmp:dc:creator".to_string(),
                    value: Some("Jane Doe".to_string()),
                },
                TagEdit {
                    key: "xmp:Iptc4xmpExt:DigitalSourceType".to_string(),
                    value: Some("http://cv.iptc.org/newscodes/digitalsourcetype/trainedAlgorithmicMedia".to_string()),
                },
            ],
        )
        .unwrap();

        let mut xmp_payload = JPEG_XMP_PREFIX.to_vec();
        xmp_payload.extend_from_slice(xmp_xml.as_bytes());

        let app11_payload = b"jumb\0\0\0\x10c2pa.manifest".to_vec();

        let segments = vec![
            JpegSegment {
                marker: 0xE1,
                payload: exif::build_jpeg_exif_payload(&exif),
            },
            JpegSegment {
                marker: 0xE1,
                payload: xmp_payload,
            },
            JpegSegment {
                marker: 0xED,
                payload: iptc::build_app13(&ps),
            },
            JpegSegment {
                marker: 0xEB,
                payload: app11_payload,
            },
        ];
        // Minimal SOS + EOI
        let sos = vec![0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0xAA, 0xFF, 0xD9];
        build_jpeg(&segments, &sos)
    }

    #[test]
    fn test_jpeg_inspect_edit_and_read_only_c2pa() {
        let jpeg = sample_jpeg_with_metadata();
        let report = inspect_bytes(&jpeg).expect("inspect failed");

        assert_eq!(report.file_info.format, ImageFormat::Jpeg);
        assert!(report.file_info.has_exif);
        assert!(report.file_info.has_iptc);
        assert!(report.file_info.has_xmp);
        assert!(report.file_info.has_gps);
        assert!(report.c2pa.detected);
        assert!(report.c2pa.read_only);
        assert!(report
            .c2pa
            .sources
            .iter()
            .any(|s| s.contains("APP11")));

        // Strip GPS, edit Author in EXIF & IPTC, update XMP title
        let req = EditRequest {
            strip: StripOptions {
                remove_gps: true,
                ..Default::default()
            },
            exif_edits: vec![TagEdit {
                key: "ifd0:0x013b".to_string(),
                value: Some("Mett User".to_string()),
            }],
            iptc_edits: vec![TagEdit {
                key: "iptc:2:25".to_string(),
                value: Some("travel, sunset".to_string()),
            }],
            xmp_edits: vec![TagEdit {
                key: "xmp:dc:title".to_string(),
                value: Some("Golden Hour".to_string()),
            }],
            raw_xmp_override: None,
        };

        let edited = apply_edits(&jpeg, &req).expect("apply_edits failed");
        let after = inspect_bytes(&edited).expect("re-inspect failed");

        assert!(!after.file_info.has_gps, "GPS should be removed");
        assert!(after
            .exif_tags
            .iter()
            .any(|t| t.key == "ifd0:0x013b" && t.value == "Mett User"));
        let kw_count = after
            .iptc_tags
            .iter()
            .filter(|t| t.key == "iptc:2:25")
            .count();
        assert_eq!(kw_count, 2, "Repeatable IPTC keywords should be saved");
        assert!(after
            .xmp_tags
            .iter()
            .any(|t| t.key == "xmp:dc:title" && t.value == "Golden Hour"));
        // C2PA APP11 remains intact (read-only)
        assert!(after.c2pa.detected);
        assert!(after.c2pa.sources.iter().any(|s| s.contains("APP11")));
    }

    #[test]
    fn test_png_roundtrip_and_cabx() {
        let mut ihdr = vec![0u8; 13];
        ihdr[0..4].copy_from_slice(&640u32.to_be_bytes());
        ihdr[4..8].copy_from_slice(&480u32.to_be_bytes());
        let chunks = vec![
            PngChunk {
                chunk_type: *b"IHDR",
                data: ihdr,
            },
            PngChunk {
                chunk_type: *b"caBX",
                data: b"c2pa-stub".to_vec(),
            },
            PngChunk {
                chunk_type: *b"IDAT",
                data: vec![1, 2, 3, 4],
            },
            PngChunk {
                chunk_type: *b"IEND",
                data: vec![],
            },
        ];
        let png = build_png(&chunks);
        let report = inspect_bytes(&png).expect("png inspect failed");
        assert_eq!(report.file_info.width, Some(640));
        assert_eq!(report.file_info.height, Some(480));
        assert!(report.c2pa.detected);
        assert!(report.c2pa.sources.iter().any(|s| s.contains("caBX")));

        let edited = apply_edits(
            &png,
            &EditRequest {
                exif_edits: vec![TagEdit {
                    key: "ifd0:0x013b".to_string(),
                    value: Some("PNG Author".to_string()),
                }],
                xmp_edits: vec![TagEdit {
                    key: "xmp:dc:rights".to_string(),
                    value: Some("CC BY 4.0".to_string()),
                }],
                ..Default::default()
            },
        )
        .expect("png edit failed");

        let after = inspect_bytes(&edited).expect("png re-inspect failed");
        assert!(after
            .exif_tags
            .iter()
            .any(|t| t.key == "ifd0:0x013b" && t.value == "PNG Author"));
        assert!(after
            .xmp_tags
            .iter()
            .any(|t| t.key == "xmp:dc:rights" && t.value == "CC BY 4.0"));
        assert!(after.c2pa.detected, "caBX must remain intact (read-only)");
    }

    #[test]
    fn test_webp_roundtrip() {
        let vp8x = vec![0x00, 0, 0, 0, 99, 0, 0, 199, 0, 0]; // 100x200
        let chunks = vec![
            WebpChunk {
                fourcc: *b"VP8X",
                data: vp8x,
            },
            WebpChunk {
                fourcc: *b"VP8L",
                data: vec![0x2F, 0, 0, 0, 0],
            },
        ];
        let webp = build_webp(&chunks);
        let edited = apply_edits(
            &webp,
            &EditRequest {
                exif_edits: vec![TagEdit {
                    key: "ifd0:0x010e".to_string(),
                    value: Some("Hello WebP".to_string()),
                }],
                ..Default::default()
            },
        )
        .expect("webp edit failed");

        let after = inspect_bytes(&edited).expect("webp re-inspect failed");
        assert_eq!(after.file_info.width, Some(100));
        assert_eq!(after.file_info.height, Some(200));
        assert!(after.file_info.has_exif);
        assert!(after
            .exif_tags
            .iter()
            .any(|t| t.key == "ifd0:0x010e" && t.value == "Hello WebP"));
    }
}

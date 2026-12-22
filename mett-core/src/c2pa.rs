use crate::containers::{JpegSegment, PngChunk, WebpChunk};
use crate::models::C2paReport;

/// Strictly read-only C2PA / Content Credentials scanner for JPEG.
pub fn scan_jpeg(segments: &[JpegSegment], xmp: Option<&str>) -> C2paReport {
    let mut sources = Vec::new();
    let mut details = Vec::new();

    for seg in segments {
        // JPEG APP11 (0xEB) carries JUMBF boxes (used by C2PA Content Credentials)
        if seg.marker == 0xEB {
            let is_jumb = contains_ascii_ci(&seg.payload, b"jumb")
                || contains_ascii_ci(&seg.payload, b"c2pa")
                || contains_ascii_ci(&seg.payload, b"c2ma");
            if is_jumb {
                push_unique(&mut sources, "JPEG APP11 (JUMBF / C2PA)");
                details.push(format!(
                    "Found APP11 JUMBF segment ({} bytes) referencing Content Credentials.",
                    seg.payload.len()
                ));
            }
        }
    }

    check_xmp_provenance(xmp, &mut sources, &mut details);
    build_report(sources, details)
}

/// Strictly read-only C2PA / Content Credentials scanner for PNG.
pub fn scan_png(chunks: &[PngChunk], xmp: Option<&str>) -> C2paReport {
    let mut sources = Vec::new();
    let mut details = Vec::new();

    for chunk in chunks {
        if &chunk.chunk_type == b"caBX" {
            push_unique(&mut sources, "PNG caBX chunk");
            details.push(format!(
                "Found official C2PA PNG chunk `caBX` ({} bytes).",
                chunk.data.len()
            ));
        }
    }

    check_xmp_provenance(xmp, &mut sources, &mut details);
    build_report(sources, details)
}

/// Strictly read-only C2PA / Content Credentials scanner for WebP.
pub fn scan_webp(chunks: &[WebpChunk], xmp: Option<&str>) -> C2paReport {
    let mut sources = Vec::new();
    let mut details = Vec::new();

    for chunk in chunks {
        if &chunk.fourcc == b"C2PA" || &chunk.fourcc == b"JUMB" {
            push_unique(&mut sources, "WebP C2PA/JUMB chunk");
            details.push(format!(
                "Found WebP `{}` chunk ({} bytes).",
                String::from_utf8_lossy(&chunk.fourcc),
                chunk.data.len()
            ));
        }
    }

    check_xmp_provenance(xmp, &mut sources, &mut details);
    build_report(sources, details)
}

/// Strictly read-only C2PA / Content Credentials scanner for MP4 / MOV (ISOBMFF).
pub fn scan_mp4(c2pa_box_findings: &[(String, u64)], xmp: Option<&str>) -> C2paReport {
    let mut sources = Vec::new();
    let mut details = Vec::new();

    for (label, size) in c2pa_box_findings {
        push_unique(&mut sources, label);
        details.push(format!("Found `{label}` ({size} bytes) referencing Content Credentials."));
    }

    check_xmp_provenance(xmp, &mut sources, &mut details);
    build_report(sources, details)
}

fn check_xmp_provenance(xmp: Option<&str>, sources: &mut Vec<String>, details: &mut Vec<String>) {
    let Some(xml) = xmp else {
        return;
    };
    let lower = xml.to_ascii_lowercase();
    if lower.contains("c2pa") || lower.contains("contentcredentials") || lower.contains("c2pa:manifest") {
        push_unique(sources, "XMP provenance reference");
        details.push("XMP packet contains references to C2PA / Content Credentials.".to_string());
    }
    if lower.contains("trainedalgorithmicmedia") {
        push_unique(sources, "XMP DigitalSourceType");
        details.push(
            "XMP DigitalSourceType indicates `trainedAlgorithmicMedia` (AI-generated media)."
                .to_string(),
        );
    } else if lower.contains("compositewithtrainedalgorithmicmedia") {
        push_unique(sources, "XMP DigitalSourceType");
        details.push(
            "XMP DigitalSourceType indicates `compositeWithTrainedAlgorithmicMedia`.".to_string(),
        );
    } else if lower.contains("algorithmicmedia") {
        push_unique(sources, "XMP DigitalSourceType");
        details.push("XMP DigitalSourceType indicates algorithmic media.".to_string());
    }
}

fn build_report(sources: Vec<String>, details: Vec<String>) -> C2paReport {
    let detected = !sources.is_empty();
    let status_label = if detected {
        "Content Credentials Detected".to_string()
    } else {
        "No C2PA Markers Found".to_string()
    };
    let final_details = if details.is_empty() {
        vec!["No C2PA JUMBF, caBX, or DigitalSourceType provenance tags were detected in this file. (Read-only check — does not inspect pixel-level watermarks.)".to_string()]
    } else {
        details
    };
    C2paReport {
        detected,
        read_only: true,
        status_label,
        sources,
        details: final_details,
    }
}

fn contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

fn push_unique(list: &mut Vec<String>, value: &str) {
    if !list.iter().any(|s| s == value) {
        list.push(value.to_string());
    }
}

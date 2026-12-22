use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::c2pa;
use crate::containers::{detect_format, ContainerError};
use crate::models::{EditRequest, FileInfo, ImageFormat, ImageReport, MetadataTag, TagEdit};
use crate::xmp;

/// Adobe XMP UUID for ISOBMFF `uuid` box.
pub const XMP_UUID: [u8; 16] = [
    0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF,
    0xAC,
];

/// C2PA JUMBF UUID for ISOBMFF `uuid` box (read-only).
pub const C2PA_UUID: [u8; 16] = [
    0xD8, 0xFE, 0xC3, 0xD6, 0x1B, 0x0E, 0x48, 0x3C, 0x92, 0x97, 0x58, 0x28, 0x87, 0x7E, 0xC4,
    0x81,
];

/// MP4 epoch (1904-01-01) to Unix epoch (1970-01-01) in seconds.
const MP4_TO_UNIX_EPOCH: u64 = 2_082_844_800;

/// Safety cap for loading a single `moov` / `uuid` metadata box into RAM (128 MiB).
const MAX_META_BOX_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
struct BoxHeader {
    start: u64,
    header_len: u64,
    total_len: u64,
    box_type: [u8; 4],
}

impl BoxHeader {
    fn payload_start(&self) -> u64 {
        self.start + self.header_len
    }
    fn payload_len(&self) -> u64 {
        self.total_len.saturating_sub(self.header_len)
    }
    fn end(&self) -> u64 {
        self.start + self.total_len
    }
}

// ---------------------------------------------------------------------------
// Public entry points (bytes + streaming file)
// ---------------------------------------------------------------------------

pub fn inspect_bytes(data: &[u8]) -> Result<ImageReport, ContainerError> {
    let format = detect_format(data);
    if !format.is_video() {
        return Err(ContainerError::UnsupportedFormat);
    }
    let boxes = scan_boxes_slice(data);
    let mut moov_bytes: Option<&[u8]> = None;
    let mut raw_xmp: Option<String> = None;
    let mut c2pa_findings: Vec<(String, u64)> = Vec::new();

    for b in &boxes {
        let payload = &data[b.payload_start() as usize..b.end() as usize];
        if &b.box_type == b"moov" && moov_bytes.is_none() {
            moov_bytes = Some(payload);
        } else if &b.box_type == b"uuid" && payload.len() >= 16 {
            if payload[..16] == XMP_UUID && raw_xmp.is_none() {
                raw_xmp = std::str::from_utf8(&payload[16..])
                    .ok()
                    .map(|s| s.trim_matches('\0').to_string());
            } else if payload[..16] == C2PA_UUID {
                c2pa_findings.push(("MP4 C2PA UUID box".to_string(), b.total_len));
            }
        } else if &b.box_type == b"jumb" {
            c2pa_findings.push(("MP4 JUMBF box".to_string(), b.total_len));
        }
    }

    let Some(moov) = moov_bytes else {
        return Err(ContainerError::InvalidData("Missing MP4 moov atom"));
    };

    build_report(format, data.len() as u64, moov, raw_xmp, c2pa_findings)
}

pub fn inspect_file(path: &Path) -> Result<ImageReport, ContainerError> {
    let file = File::open(path).map_err(|e| ContainerError::Io(e.to_string()))?;
    let file_len = file
        .metadata()
        .map_err(|e| ContainerError::Io(e.to_string()))?
        .len();
    let mut reader = BufReader::new(file);

    let mut head = vec![0u8; file_len.min(64) as usize];
    reader
        .read_exact(&mut head)
        .map_err(|e| ContainerError::Io(e.to_string()))?;
    let format = detect_format(&head);
    if !format.is_video() {
        return Err(ContainerError::UnsupportedFormat);
    }

    let boxes = scan_top_level_boxes_reader(&mut reader, file_len)?;
    let mut moov_buf: Option<Vec<u8>> = None;
    let mut raw_xmp: Option<String> = None;
    let mut c2pa_findings: Vec<(String, u64)> = Vec::new();

    for b in &boxes {
        if &b.box_type == b"moov" && moov_buf.is_none() {
            if b.payload_len() > MAX_META_BOX_BYTES {
                return Err(ContainerError::InvalidData("moov atom exceeds 128 MB limit"));
            }
            moov_buf = Some(read_range(&mut reader, b.payload_start(), b.payload_len())?);
        } else if &b.box_type == b"uuid" && b.payload_len() >= 16 {
            let uuid = read_range(&mut reader, b.payload_start(), 16)?;
            if uuid == XMP_UUID && raw_xmp.is_none() && b.payload_len() <= MAX_META_BOX_BYTES {
                let xmp_bytes = read_range(&mut reader, b.payload_start() + 16, b.payload_len() - 16)?;
                raw_xmp = std::str::from_utf8(&xmp_bytes)
                    .ok()
                    .map(|s| s.trim_matches('\0').to_string());
            } else if uuid == C2PA_UUID {
                c2pa_findings.push(("MP4 C2PA UUID box".to_string(), b.total_len));
            }
        } else if &b.box_type == b"jumb" {
            c2pa_findings.push(("MP4 JUMBF box".to_string(), b.total_len));
        }
    }

    let Some(moov) = moov_buf else {
        return Err(ContainerError::InvalidData("Missing MP4 moov atom"));
    };

    build_report(format, file_len, &moov, raw_xmp, c2pa_findings)
}

pub fn apply_edits_bytes(data: &[u8], req: &EditRequest) -> Result<Vec<u8>, ContainerError> {
    let format = detect_format(data);
    if !format.is_video() {
        return Err(ContainerError::UnsupportedFormat);
    }
    let boxes = scan_boxes_slice(data);
    let moov_box = boxes
        .iter()
        .find(|b| &b.box_type == b"moov")
        .copied()
        .ok_or(ContainerError::InvalidData("Missing MP4 moov atom"))?;

    let moov_payload = &data[moov_box.payload_start() as usize..moov_box.end() as usize];
    let existing_top_xmp = find_top_level_xmp_slice(data, &boxes);
    let (mut new_moov_payload, final_xmp) =
        rewrite_moov_and_xmp(moov_payload, existing_top_xmp, req)?;

    // Fixed-point offset adjustment if moov size changed and there is data after moov
    let old_moov_total = moov_box.total_len;
    let old_moov_end = moov_box.end();
    let has_data_after_moov = boxes
        .iter()
        .any(|b| b.start >= old_moov_end && &b.box_type != b"uuid");
    if has_data_after_moov {
        new_moov_payload =
            adjust_moov_offsets_fixed_point(&new_moov_payload, old_moov_total, old_moov_end)?;
    }
    let new_moov_box = make_box(*b"moov", &new_moov_payload);

    let mut out = Vec::with_capacity(data.len() + new_moov_box.len());
    for b in &boxes {
        if &b.box_type == b"moov" {
            out.extend_from_slice(&new_moov_box);
        } else if is_xmp_uuid_slice(data, b) {
            // Drop old top-level XMP box; we append the updated XMP box at EOF if present.
            continue;
        } else {
            out.extend_from_slice(&data[b.start as usize..b.end() as usize]);
        }
    }
    if let Some(xml) = final_xmp {
        out.extend_from_slice(&make_xmp_uuid_box(&xml));
    }
    Ok(out)
}

pub fn apply_edits_file(
    input_path: &Path,
    output_path: &Path,
    req: &EditRequest,
) -> Result<(), ContainerError> {
    let in_file = File::open(input_path).map_err(|e| ContainerError::Io(e.to_string()))?;
    let file_len = in_file
        .metadata()
        .map_err(|e| ContainerError::Io(e.to_string()))?
        .len();
    let mut reader = BufReader::new(in_file);

    let mut head = vec![0u8; file_len.min(64) as usize];
    reader
        .read_exact(&mut head)
        .map_err(|e| ContainerError::Io(e.to_string()))?;
    let format = detect_format(&head);
    if !format.is_video() {
        return Err(ContainerError::UnsupportedFormat);
    }

    let boxes = scan_top_level_boxes_reader(&mut reader, file_len)?;
    let moov_box = boxes
        .iter()
        .find(|b| &b.box_type == b"moov")
        .copied()
        .ok_or(ContainerError::InvalidData("Missing MP4 moov atom"))?;
    if moov_box.payload_len() > MAX_META_BOX_BYTES {
        return Err(ContainerError::InvalidData("moov atom exceeds 128 MB limit"));
    }

    let moov_payload = read_range(&mut reader, moov_box.payload_start(), moov_box.payload_len())?;

    let mut existing_top_xmp: Option<String> = None;
    let mut xmp_starts: Vec<u64> = Vec::new();
    for b in &boxes {
        if &b.box_type == b"uuid" && b.payload_len() >= 16 {
            let uuid = read_range(&mut reader, b.payload_start(), 16)?;
            if uuid == XMP_UUID {
                xmp_starts.push(b.start);
                if existing_top_xmp.is_none() && b.payload_len() <= MAX_META_BOX_BYTES {
                    let bytes =
                        read_range(&mut reader, b.payload_start() + 16, b.payload_len() - 16)?;
                    existing_top_xmp = std::str::from_utf8(&bytes)
                        .ok()
                        .map(|s| s.trim_matches('\0').to_string());
                }
            }
        }
    }

    let (mut new_moov_payload, final_xmp) =
        rewrite_moov_and_xmp(&moov_payload, existing_top_xmp, req)?;

    let old_moov_total = moov_box.total_len;
    let old_moov_end = moov_box.end();
    let has_data_after_moov = boxes
        .iter()
        .any(|b| b.start >= old_moov_end && &b.box_type != b"uuid");
    if has_data_after_moov {
        new_moov_payload =
            adjust_moov_offsets_fixed_point(&new_moov_payload, old_moov_total, old_moov_end)?;
    }
    let new_moov_box = make_box(*b"moov", &new_moov_payload);

    let out_file = File::create(output_path).map_err(|e| ContainerError::Io(e.to_string()))?;
    let mut writer = BufWriter::new(out_file);

    for b in &boxes {
        if b.start == moov_box.start {
            writer
                .write_all(&new_moov_box)
                .map_err(|e| ContainerError::Io(e.to_string()))?;
        } else if xmp_starts.contains(&b.start) {
            continue;
        } else {
            copy_range_stream(&mut reader, &mut writer, b.start, b.total_len)?;
        }
    }
    if let Some(xml) = final_xmp {
        writer
            .write_all(&make_xmp_uuid_box(&xml))
            .map_err(|e| ContainerError::Io(e.to_string()))?;
    }
    writer.flush().map_err(|e| ContainerError::Io(e.to_string()))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Inspection report builder
// ---------------------------------------------------------------------------

fn build_report(
    format: ImageFormat,
    file_size_bytes: u64,
    moov_payload: &[u8],
    top_level_xmp: Option<String>,
    mut c2pa_findings: Vec<(String, u64)>,
) -> Result<ImageReport, ContainerError> {
    let mut video_tags = Vec::new();
    let mut raw_xmp = top_level_xmp;
    let mut duration_seconds: Option<f64> = None;
    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut warnings = Vec::new();

    for b in scan_boxes_slice(moov_payload) {
        let payload = &moov_payload[b.payload_start() as usize..b.end() as usize];
        match &b.box_type {
            b"mvhd" => {
                if let Some(info) = parse_mvhd(payload) {
                    duration_seconds = info.duration_seconds;
                    if let Some(dur) = info.duration_seconds {
                        video_tags.push(MetadataTag {
                            key: "video:duration".to_string(),
                            label: "Duration".to_string(),
                            group: "Video".to_string(),
                            value: format_duration(dur),
                            editable: false,
                            privacy_flag: None,
                        });
                    }
                    if let Some(ts) = info.creation_time {
                        if ts > 0 {
                            video_tags.push(MetadataTag {
                                key: "video:creation_time".to_string(),
                                label: "Container Created".to_string(),
                                group: "Video".to_string(),
                                value: format_mp4_timestamp(ts),
                                editable: false,
                                privacy_flag: Some("datetime".to_string()),
                            });
                        }
                    }
                    if let Some(ts) = info.modification_time {
                        if ts > 0 {
                            video_tags.push(MetadataTag {
                                key: "video:modification_time".to_string(),
                                label: "Container Modified".to_string(),
                                group: "Video".to_string(),
                                value: format_mp4_timestamp(ts),
                                editable: false,
                                privacy_flag: Some("datetime".to_string()),
                            });
                        }
                    }
                }
            }
            b"trak" => {
                if width.is_none() {
                    if let Some((w, h)) = parse_video_track_dimensions(payload) {
                        width = Some(w);
                        height = Some(h);
                    }
                }
            }
            b"udta" => {
                parse_udta_tags(payload, &mut video_tags, &mut raw_xmp, &mut c2pa_findings);
            }
            b"meta" => {
                // QuickTime `mdta` keys+ilst metadata (iOS MOV/MP4) OR iTunes `mdir`
                parse_meta_tags(payload, &mut video_tags, &mut c2pa_findings);
            }
            b"uuid" if payload.len() >= 16 => {
                if payload[..16] == XMP_UUID && raw_xmp.is_none() {
                    raw_xmp = std::str::from_utf8(&payload[16..])
                        .ok()
                        .map(|s| s.trim_matches('\0').to_string());
                } else if payload[..16] == C2PA_UUID {
                    c2pa_findings.push(("MP4 C2PA UUID box (in moov)".to_string(), b.total_len));
                }
            }
            b"jumb" => {
                c2pa_findings.push(("MP4 JUMBF box (in moov)".to_string(), b.total_len));
            }
            _ => {}
        }
    }

    let has_gps = video_tags
        .iter()
        .any(|t| t.privacy_flag.as_deref() == Some("gps"));
    let has_video_meta = video_tags.iter().any(|t| t.editable);

    let xmp_tags = raw_xmp.as_deref().map(xmp::parse_xmp_tags).unwrap_or_default();
    let c2pa_report = c2pa::scan_mp4(&c2pa_findings, raw_xmp.as_deref());

    if let Some((w, h)) = width.zip(height) {
        if w == 0 || h == 0 {
            warnings.push("Video track reported zero dimensions.".to_string());
        }
    }

    Ok(ImageReport {
        file_info: FileInfo {
            format,
            mime_type: format.mime_type().to_string(),
            media_kind: "video".to_string(),
            file_size_bytes,
            width,
            height,
            duration_seconds,
            has_exif: false,
            has_iptc: false,
            has_xmp: raw_xmp.is_some(),
            has_video_meta,
            has_gps,
        },
        exif_tags: Vec::new(),
        iptc_tags: Vec::new(),
        xmp_tags,
        video_tags,
        raw_xmp,
        c2pa: c2pa_report,
        warnings,
    })
}

// ---------------------------------------------------------------------------
// Metadata parsing helpers
// ---------------------------------------------------------------------------

struct MvhdInfo {
    duration_seconds: Option<f64>,
    creation_time: Option<u64>,
    modification_time: Option<u64>,
}

fn parse_mvhd(payload: &[u8]) -> Option<MvhdInfo> {
    let version = *payload.first()?;
    if version == 0 && payload.len() >= 20 {
        let creation = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]) as u64;
        let modification =
            u32::from_be_bytes([payload[8], payload[9], payload[10], payload[11]]) as u64;
        let timescale = u32::from_be_bytes([payload[12], payload[13], payload[14], payload[15]]) as f64;
        let duration = u32::from_be_bytes([payload[16], payload[17], payload[18], payload[19]]) as f64;
        let dur_s = if timescale > 0.0 {
            Some(duration / timescale)
        } else {
            None
        };
        Some(MvhdInfo {
            duration_seconds: dur_s,
            creation_time: Some(creation),
            modification_time: Some(modification),
        })
    } else if version == 1 && payload.len() >= 32 {
        let creation = u64::from_be_bytes(payload[4..12].try_into().ok()?);
        let modification = u64::from_be_bytes(payload[12..20].try_into().ok()?);
        let timescale = u32::from_be_bytes(payload[20..24].try_into().ok()?) as f64;
        let duration = u64::from_be_bytes(payload[24..32].try_into().ok()?) as f64;
        let dur_s = if timescale > 0.0 {
            Some(duration / timescale)
        } else {
            None
        };
        Some(MvhdInfo {
            duration_seconds: dur_s,
            creation_time: Some(creation),
            modification_time: Some(modification),
        })
    } else {
        None
    }
}

fn parse_video_track_dimensions(trak_payload: &[u8]) -> Option<(u32, u32)> {
    let mut is_video = false;
    let mut dims: Option<(u32, u32)> = None;

    for b in scan_boxes_slice(trak_payload) {
        let p = &trak_payload[b.payload_start() as usize..b.end() as usize];
        if &b.box_type == b"mdia" {
            for mb in scan_boxes_slice(p) {
                if &mb.box_type == b"hdlr" {
                    let hp = &p[mb.payload_start() as usize..mb.end() as usize];
                    if hp.len() >= 12 && &hp[8..12] == b"vide" {
                        is_video = true;
                    }
                }
            }
        } else if &b.box_type == b"tkhd" {
            dims = parse_tkhd_dimensions(p);
        }
    }

    if is_video {
        dims
    } else {
        None
    }
}

fn parse_tkhd_dimensions(payload: &[u8]) -> Option<(u32, u32)> {
    let version = *payload.first()?;
    let (matrix_off, wh_off) = if version == 0 {
        (40, 76)
    } else if version == 1 {
        (52, 88)
    } else {
        return None;
    };
    if payload.len() < wh_off + 8 {
        return None;
    }
    let w = (u32::from_be_bytes(payload[wh_off..wh_off + 4].try_into().ok()?) >> 16) as u32;
    let h = (u32::from_be_bytes(payload[wh_off + 4..wh_off + 8].try_into().ok()?) >> 16) as u32;
    if w == 0 || h == 0 {
        return None;
    }
    // Check 3x3 matrix for 90°/270° rotation (a==0, d==0, b!=0, c!=0)
    let a = i32::from_be_bytes(payload[matrix_off..matrix_off + 4].try_into().ok()?);
    let b = i32::from_be_bytes(payload[matrix_off + 4..matrix_off + 8].try_into().ok()?);
    let c = i32::from_be_bytes(payload[matrix_off + 12..matrix_off + 16].try_into().ok()?);
    let d = i32::from_be_bytes(payload[matrix_off + 16..matrix_off + 20].try_into().ok()?);
    if a == 0 && d == 0 && b != 0 && c != 0 {
        Some((h, w))
    } else {
        Some((w, h))
    }
}

fn parse_udta_tags(
    udta_payload: &[u8],
    tags: &mut Vec<MetadataTag>,
    raw_xmp: &mut Option<String>,
    c2pa_findings: &mut Vec<(String, u64)>,
) {
    for b in scan_boxes_slice(udta_payload) {
        let p = &udta_payload[b.payload_start() as usize..b.end() as usize];
        match &b.box_type {
            b"meta" => parse_meta_tags(p, tags, c2pa_findings),
            b"uuid" if p.len() >= 16 => {
                if p[..16] == XMP_UUID && raw_xmp.is_none() {
                    *raw_xmp = std::str::from_utf8(&p[16..])
                        .ok()
                        .map(|s| s.trim_matches('\0').to_string());
                } else if p[..16] == C2PA_UUID {
                    c2pa_findings.push(("MP4 C2PA UUID box (in udta)".to_string(), b.total_len));
                }
            }
            b"jumb" => {
                c2pa_findings.push(("MP4 JUMBF box (in udta)".to_string(), b.total_len));
            }
            bt if is_udta_text_atom(bt) => {
                if let Some(val) = decode_udta_text(p) {
                    let (key, label, privacy) = udta_atom_info(bt);
                    tags.push(MetadataTag {
                        key: key.to_string(),
                        label: label.to_string(),
                        group: "QuickTime".to_string(),
                        value: val,
                        editable: true,
                        privacy_flag: privacy.map(|s| s.to_string()),
                    });
                }
            }
            _ => {}
        }
    }
}

fn meta_children_offset(meta_payload: &[u8]) -> usize {
    if meta_payload.len() >= 12 {
        let maybe_type = &meta_payload[8..12];
        if matches!(maybe_type, b"hdlr" | b"keys" | b"ilst" | b"free" | b"bxml") {
            return 4;
        }
    }
    if meta_payload.len() >= 8 {
        let maybe_type = &meta_payload[4..8];
        if matches!(maybe_type, b"hdlr" | b"keys" | b"ilst" | b"free" | b"bxml") {
            return 0;
        }
    }
    4
}

fn parse_meta_tags(
    meta_payload: &[u8],
    tags: &mut Vec<MetadataTag>,
    c2pa_findings: &mut Vec<(String, u64)>,
) {
    let offset = meta_children_offset(meta_payload);
    if offset >= meta_payload.len() {
        return;
    }
    let children = scan_boxes_slice(&meta_payload[offset..]);
    let mut keys: Vec<String> = Vec::new();
    let mut ilst_payload: Option<&[u8]> = None;

    for b in &children {
        let p = &meta_payload[offset + b.payload_start() as usize..offset + b.end() as usize];
        match &b.box_type {
            b"keys" => {
                keys = parse_keys_box(p);
            }
            b"ilst" => {
                ilst_payload = Some(p);
            }
            b"uuid" if p.len() >= 16 && p[..16] == C2PA_UUID => {
                c2pa_findings.push(("MP4 C2PA UUID box (in meta)".to_string(), b.total_len));
            }
            b"jumb" => {
                c2pa_findings.push(("MP4 JUMBF box (in meta)".to_string(), b.total_len));
            }
            _ => {}
        }
    }

    let Some(ilst) = ilst_payload else {
        return;
    };

    if !keys.is_empty() {
        // QuickTime `mdta` keys+ilst format (1-based index as box_type)
        for item in scan_boxes_slice(ilst) {
            let idx = u32::from_be_bytes(item.box_type) as usize;
            if idx == 0 || idx > keys.len() {
                continue;
            }
            let key_name = &keys[idx - 1];
            let item_p = &ilst[item.payload_start() as usize..item.end() as usize];
            if let Some(val) = extract_ilst_data_string(item_p) {
                tags.push(MetadataTag {
                    key: format!("qt:{key_name}"),
                    label: pretty_qt_key(key_name),
                    group: "QuickTime".to_string(),
                    value: val,
                    editable: true,
                    privacy_flag: privacy_flag_for_qt_key(key_name).map(|s| s.to_string()),
                });
            }
        }
    } else {
        // Standard iTunes `mdir` ilst format
        for item in scan_boxes_slice(ilst) {
            let item_p = &ilst[item.payload_start() as usize..item.end() as usize];
            if let Some(val) = extract_ilst_data_string(item_p) {
                let (key, label, privacy) = itunes_atom_info(&item.box_type);
                tags.push(MetadataTag {
                    key,
                    label,
                    group: "iTunes".to_string(),
                    value: val,
                    editable: true,
                    privacy_flag: privacy.map(|s| s.to_string()),
                });
            }
        }
    }
}

fn parse_keys_box(payload: &[u8]) -> Vec<String> {
    if payload.len() < 8 {
        return Vec::new();
    }
    let count = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]) as usize;
    let mut pos = 8;
    let mut keys = Vec::with_capacity(count.min(256));
    for _ in 0..count {
        if pos + 8 > payload.len() {
            break;
        }
        let ksize = u32::from_be_bytes([
            payload[pos],
            payload[pos + 1],
            payload[pos + 2],
            payload[pos + 3],
        ]) as usize;
        if ksize < 8 || pos + ksize > payload.len() {
            break;
        }
        let name = String::from_utf8_lossy(&payload[pos + 8..pos + ksize]).to_string();
        keys.push(name);
        pos += ksize;
    }
    keys
}

fn extract_ilst_data_string(item_payload: &[u8]) -> Option<String> {
    for b in scan_boxes_slice(item_payload) {
        if &b.box_type == b"data" {
            let p = &item_payload[b.payload_start() as usize..b.end() as usize];
            if p.len() < 8 {
                continue;
            }
            let type_ind = u32::from_be_bytes([p[0], p[1], p[2], p[3]]);
            let raw = &p[8..];
            if type_ind == 1 {
                return Some(String::from_utf8_lossy(raw).to_string());
            } else if type_ind == 2 && raw.len() % 2 == 0 {
                let u16s: Vec<u16> = raw
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                return Some(String::from_utf16_lossy(&u16s));
            } else if type_ind == 0 {
                if let Ok(s) = std::str::from_utf8(raw) {
                    return Some(s.to_string());
                }
            }
        }
    }
    None
}

fn decode_udta_text(payload: &[u8]) -> Option<String> {
    if payload.len() < 4 {
        return None;
    }
    let len = u16::from_be_bytes([payload[0], payload[1]]) as usize;
    if 4 + len > payload.len() {
        return None;
    }
    std::str::from_utf8(&payload[4..4 + len])
        .ok()
        .map(|s| s.to_string())
}

fn encode_udta_text(value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let len = bytes.len().min(u16::MAX as usize) as u16;
    let mut out = Vec::with_capacity(4 + len as usize);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&0x55C4u16.to_be_bytes()); // "und" language
    out.extend_from_slice(&bytes[..len as usize]);
    out
}

fn is_udta_text_atom(bt: &[u8; 4]) -> bool {
    matches!(
        bt,
        b"\xa9xyz" | b"\xa9nam" | b"\xa9ART" | b"\xa9day" | b"\xa9too" | b"\xa9cpy" | b"\xa9cmt" | b"\xa9des"
    )
}

fn udta_atom_info(bt: &[u8; 4]) -> (&'static str, &'static str, Option<&'static str>) {
    match bt {
        b"\xa9xyz" => ("mp4:location", "GPS Location (ISO 6709)", Some("gps")),
        b"\xa9nam" => ("mp4:title", "Title", None),
        b"\xa9ART" => ("mp4:artist", "Artist / Author", Some("author")),
        b"\xa9day" => ("mp4:date", "Creation Date", Some("datetime")),
        b"\xa9too" => ("mp4:encoder", "Encoder / Software", Some("software")),
        b"\xa9cpy" => ("mp4:copyright", "Copyright", None),
        b"\xa9cmt" => ("mp4:comment", "Comment", None),
        b"\xa9des" => ("mp4:description", "Description", None),
        _ => ("mp4:unknown", "Unknown Tag", None),
    }
}

fn itunes_atom_info(bt: &[u8; 4]) -> (String, String, Option<&'static str>) {
    match bt {
        b"\xa9nam" => ("mp4:title".into(), "Title".into(), None),
        b"\xa9ART" => ("mp4:artist".into(), "Artist / Author".into(), Some("author")),
        b"aART" => ("mp4:album_artist".into(), "Album Artist".into(), Some("author")),
        b"\xa9alb" => ("mp4:album".into(), "Album".into(), None),
        b"\xa9day" => ("mp4:date".into(), "Creation Date".into(), Some("datetime")),
        b"\xa9too" => ("mp4:encoder".into(), "Encoder / Software".into(), Some("software")),
        b"\xa9gen" => ("mp4:genre".into(), "Genre".into(), None),
        b"\xa9cmt" => ("mp4:comment".into(), "Comment".into(), None),
        b"cprt" | b"\xa9cpy" => ("mp4:copyright".into(), "Copyright".into(), None),
        b"desc" => ("mp4:description".into(), "Description".into(), None),
        b"ldes" => ("mp4:long_description".into(), "Long Description".into(), None),
        b"\xa9xyz" => ("mp4:location".into(), "GPS Location (ISO 6709)".into(), Some("gps")),
        other => (
            format!("mp4:ilst:{}", hex_encode(other)),
            format!("Tag {}", String::from_utf8_lossy(other)),
            None,
        ),
    }
}

fn key_to_itunes_fourcc(key: &str) -> Option<[u8; 4]> {
    match key {
        "mp4:title" => Some(*b"\xa9nam"),
        "mp4:artist" => Some(*b"\xa9ART"),
        "mp4:album_artist" => Some(*b"aART"),
        "mp4:album" => Some(*b"\xa9alb"),
        "mp4:date" => Some(*b"\xa9day"),
        "mp4:encoder" => Some(*b"\xa9too"),
        "mp4:genre" => Some(*b"\xa9gen"),
        "mp4:comment" => Some(*b"\xa9cmt"),
        "mp4:copyright" => Some(*b"\xa9cpy"),
        "mp4:description" => Some(*b"desc"),
        "mp4:long_description" => Some(*b"ldes"),
        "mp4:location" => Some(*b"\xa9xyz"),
        k if k.starts_with("mp4:ilst:") => hex_decode_4(&k["mp4:ilst:".len()..]),
        _ => None,
    }
}

fn pretty_qt_key(key: &str) -> String {
    let short = key
        .strip_prefix("com.apple.quicktime.")
        .unwrap_or(key);
    let mut out = String::new();
    for (i, part) in short.split('.').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

fn privacy_flag_for_qt_key(key: &str) -> Option<&'static str> {
    let lower = key.to_ascii_lowercase();
    if lower.contains("location") || lower.contains("gps") || lower.contains("iso6709") {
        Some("gps")
    } else if lower.contains("make") || lower.contains("model") || lower.contains("device") {
        Some("device")
    } else if lower.contains("software") || lower.contains("encoder") || lower.contains("tool") {
        Some("software")
    } else if lower.contains("date") || lower.contains("time") {
        Some("datetime")
    } else if lower.contains("author") || lower.contains("artist") || lower.contains("creator") {
        Some("author")
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Rewriting `moov` and XMP
// ---------------------------------------------------------------------------

fn rewrite_moov_and_xmp(
    moov_payload: &[u8],
    existing_top_xmp: Option<String>,
    req: &EditRequest,
) -> Result<(Vec<u8>, Option<String>), ContainerError> {
    let mut xmp_xml = existing_top_xmp;
    let mut udta_other: Vec<Vec<u8>> = Vec::new();
    let mut udta_text: BTreeMap<[u8; 4], String> = BTreeMap::new();
    let mut itunes_other: Vec<Vec<u8>> = Vec::new();
    let mut itunes_items: BTreeMap<[u8; 4], String> = BTreeMap::new();
    let mut had_udta_meta = false;

    let mut qt_other: Vec<Vec<u8>> = Vec::new();
    let mut qt_items: BTreeMap<String, String> = BTreeMap::new();
    let mut qt_hdlr: Option<Vec<u8>> = None;
    let mut had_moov_meta = false;

    let mut moov_children_out: Vec<Vec<u8>> = Vec::new();

    for b in scan_boxes_slice(moov_payload) {
        let p = &moov_payload[b.payload_start() as usize..b.end() as usize];
        match &b.box_type {
            b"udta" => {
                for ub in scan_boxes_slice(p) {
                    let up = &p[ub.payload_start() as usize..ub.end() as usize];
                    if &ub.box_type == b"meta" {
                        had_udta_meta = true;
                        extract_itunes_meta(up, &mut itunes_items, &mut itunes_other);
                    } else if &ub.box_type == b"uuid" && up.len() >= 16 && up[..16] == XMP_UUID {
                        if xmp_xml.is_none() {
                            xmp_xml = std::str::from_utf8(&up[16..])
                                .ok()
                                .map(|s| s.trim_matches('\0').to_string());
                        }
                    } else if is_udta_text_atom(&ub.box_type) {
                        if let Some(val) = decode_udta_text(up) {
                            udta_text.insert(ub.box_type, val);
                        }
                    } else {
                        udta_other.push(p[ub.start as usize..ub.end() as usize].to_vec());
                    }
                }
            }
            b"meta" => {
                had_moov_meta = true;
                extract_qt_meta(p, &mut qt_hdlr, &mut qt_items, &mut qt_other);
            }
            b"uuid" if p.len() >= 16 && p[..16] == XMP_UUID => {
                if xmp_xml.is_none() {
                    xmp_xml = std::str::from_utf8(&p[16..])
                        .ok()
                        .map(|s| s.trim_matches('\0').to_string());
                }
            }
            _ => {
                // Keep mvhd, trak, mvex, jumb, C2PA uuid, etc. untouched
                moov_children_out.push(moov_payload[b.start as usize..b.end() as usize].to_vec());
            }
        }
    }

    // Apply strips
    if req.strip.remove_all_video_meta {
        udta_text.clear();
        itunes_items.clear();
        qt_items.clear();
    } else if req.strip.remove_gps {
        udta_text.remove(b"\xa9xyz");
        itunes_items.remove(b"\xa9xyz");
        qt_items.retain(|k, _| privacy_flag_for_qt_key(k) != Some("gps"));
    }

    // Apply video_edits
    for edit in &req.video_edits {
        apply_video_edit(edit, &mut udta_text, &mut itunes_items, &mut qt_items);
    }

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

    // Rebuild `moov -> meta` (QuickTime mdta keys+ilst)
    if !qt_items.is_empty() || !qt_other.is_empty() {
        let meta_box = build_qt_meta_box(qt_hdlr.as_deref(), &qt_items, &qt_other);
        moov_children_out.push(meta_box);
    } else if had_moov_meta && !req.strip.remove_all_video_meta {
        // Keep nothing if all qt_items were deleted; avoids empty stale box
    }

    // Rebuild `moov -> udta`
    let mut udta_children: Vec<Vec<u8>> = udta_other;
    for (bt, val) in &udta_text {
        udta_children.push(make_box(*bt, &encode_udta_text(val)));
    }
    if !itunes_items.is_empty() || !itunes_other.is_empty() {
        udta_children.push(build_itunes_meta_box(&itunes_items, &itunes_other));
    } else if had_udta_meta && !req.strip.remove_all_video_meta {
        // All items removed, drop empty meta
    }
    if !udta_children.is_empty() {
        let mut udta_payload = Vec::new();
        for c in udta_children {
            udta_payload.extend_from_slice(&c);
        }
        moov_children_out.push(make_box(*b"udta", &udta_payload));
    }

    let mut new_moov_payload = Vec::new();
    for c in moov_children_out {
        new_moov_payload.extend_from_slice(&c);
    }
    Ok((new_moov_payload, xmp_xml))
}

fn apply_video_edit(
    edit: &TagEdit,
    udta_text: &mut BTreeMap<[u8; 4], String>,
    itunes_items: &mut BTreeMap<[u8; 4], String>,
    qt_items: &mut BTreeMap<String, String>,
) {
    if let Some(qt_key) = edit.key.strip_prefix("qt:") {
        match &edit.value {
            Some(v) if !v.is_empty() => {
                qt_items.insert(qt_key.to_string(), v.clone());
            }
            _ => {
                qt_items.remove(qt_key);
            }
        }
        return;
    }

    if let Some(fourcc) = key_to_itunes_fourcc(&edit.key) {
        match &edit.value {
            Some(v) if !v.is_empty() => {
                itunes_items.insert(fourcc, v.clone());
                if udta_text.contains_key(&fourcc) {
                    udta_text.insert(fourcc, v.clone());
                }
            }
            _ => {
                itunes_items.remove(&fourcc);
                udta_text.remove(&fourcc);
            }
        }
    }
}

fn extract_itunes_meta(
    meta_payload: &[u8],
    items: &mut BTreeMap<[u8; 4], String>,
    other_children: &mut Vec<Vec<u8>>,
) {
    let offset = meta_children_offset(meta_payload);
    if offset >= meta_payload.len() {
        return;
    }
    for b in scan_boxes_slice(&meta_payload[offset..]) {
        let p = &meta_payload[offset + b.payload_start() as usize..offset + b.end() as usize];
        if &b.box_type == b"ilst" {
            for item in scan_boxes_slice(p) {
                let ip = &p[item.payload_start() as usize..item.end() as usize];
                if let Some(val) = extract_ilst_data_string(ip) {
                    items.insert(item.box_type, val);
                }
            }
        } else if &b.box_type != b"hdlr" {
            other_children
                .push(meta_payload[offset + b.start as usize..offset + b.end() as usize].to_vec());
        }
    }
}

fn build_itunes_meta_box(
    items: &BTreeMap<[u8; 4], String>,
    other_children: &[Vec<u8>],
) -> Vec<u8> {
    let mut meta_payload = Vec::new();
    meta_payload.extend_from_slice(&0u32.to_be_bytes()); // FullBox version + flags

    // hdlr box for mdir
    let mut hdlr = vec![0u8; 25];
    hdlr[8..12].copy_from_slice(b"mdir");
    meta_payload.extend_from_slice(&make_box(*b"hdlr", &hdlr));

    for c in other_children {
        meta_payload.extend_from_slice(c);
    }

    if !items.is_empty() {
        let mut ilst = Vec::new();
        for (fourcc, val) in items {
            let data_box = make_ilst_data_box(val);
            ilst.extend_from_slice(&make_box(*fourcc, &data_box));
        }
        meta_payload.extend_from_slice(&make_box(*b"ilst", &ilst));
    }

    make_box(*b"meta", &meta_payload)
}

fn extract_qt_meta(
    meta_payload: &[u8],
    hdlr_out: &mut Option<Vec<u8>>,
    items_out: &mut BTreeMap<String, String>,
    other_out: &mut Vec<Vec<u8>>,
) {
    let offset = meta_children_offset(meta_payload);
    if offset >= meta_payload.len() {
        return;
    }
    let mut keys: Vec<String> = Vec::new();
    let mut ilst_slice: Option<&[u8]> = None;

    for b in scan_boxes_slice(&meta_payload[offset..]) {
        let p = &meta_payload[offset + b.payload_start() as usize..offset + b.end() as usize];
        match &b.box_type {
            b"hdlr" => {
                *hdlr_out = Some(
                    meta_payload[offset + b.start as usize..offset + b.end() as usize].to_vec(),
                );
            }
            b"keys" => {
                keys = parse_keys_box(p);
            }
            b"ilst" => {
                ilst_slice = Some(p);
            }
            _ => {
                other_out.push(
                    meta_payload[offset + b.start as usize..offset + b.end() as usize].to_vec(),
                );
            }
        }
    }

    if let Some(ilst) = ilst_slice {
        for item in scan_boxes_slice(ilst) {
            let idx = u32::from_be_bytes(item.box_type) as usize;
            if idx == 0 || idx > keys.len() {
                continue;
            }
            let ip = &ilst[item.payload_start() as usize..item.end() as usize];
            if let Some(val) = extract_ilst_data_string(ip) {
                items_out.insert(keys[idx - 1].clone(), val);
            }
        }
    }
}

fn build_qt_meta_box(
    hdlr: Option<&[u8]>,
    items: &BTreeMap<String, String>,
    other_children: &[Vec<u8>],
) -> Vec<u8> {
    let mut meta_payload = Vec::new();
    meta_payload.extend_from_slice(&0u32.to_be_bytes()); // version + flags

    if let Some(h) = hdlr {
        meta_payload.extend_from_slice(h);
    } else {
        let mut h = vec![0u8; 25];
        h[8..12].copy_from_slice(b"mdta");
        meta_payload.extend_from_slice(&make_box(*b"hdlr", &h));
    }

    if !items.is_empty() {
        let mut keys_payload = Vec::new();
        keys_payload.extend_from_slice(&0u32.to_be_bytes()); // version + flags
        keys_payload.extend_from_slice(&(items.len() as u32).to_be_bytes());

        let mut ilst_payload = Vec::new();
        for (i, (k, v)) in items.iter().enumerate() {
            let key_size = (8 + k.len()) as u32;
            keys_payload.extend_from_slice(&key_size.to_be_bytes());
            keys_payload.extend_from_slice(b"mdta");
            keys_payload.extend_from_slice(k.as_bytes());

            let idx_fourcc = ((i + 1) as u32).to_be_bytes();
            let data_box = make_ilst_data_box(v);
            ilst_payload.extend_from_slice(&make_box(idx_fourcc, &data_box));
        }

        meta_payload.extend_from_slice(&make_box(*b"keys", &keys_payload));
        meta_payload.extend_from_slice(&make_box(*b"ilst", &ilst_payload));
    }

    for c in other_children {
        meta_payload.extend_from_slice(c);
    }

    make_box(*b"meta", &meta_payload)
}

fn make_ilst_data_box(value: &str) -> Vec<u8> {
    let mut payload = Vec::with_capacity(8 + value.len());
    payload.extend_from_slice(&1u32.to_be_bytes()); // type = UTF-8
    payload.extend_from_slice(&0u32.to_be_bytes()); // locale
    payload.extend_from_slice(value.as_bytes());
    make_box(*b"data", &payload)
}

fn make_xmp_uuid_box(xml: &str) -> Vec<u8> {
    let mut payload = Vec::with_capacity(16 + xml.len());
    payload.extend_from_slice(&XMP_UUID);
    payload.extend_from_slice(xml.as_bytes());
    make_box(*b"uuid", &payload)
}

fn make_box(box_type: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let total = 8u64 + payload.len() as u64;
    if total <= u32::MAX as u64 {
        let mut out = Vec::with_capacity(total as usize);
        out.extend_from_slice(&(total as u32).to_be_bytes());
        out.extend_from_slice(&box_type);
        out.extend_from_slice(payload);
        out
    } else {
        let total64 = 16u64 + payload.len() as u64;
        let mut out = Vec::with_capacity(total64 as usize);
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&box_type);
        out.extend_from_slice(&total64.to_be_bytes());
        out.extend_from_slice(payload);
        out
    }
}

// ---------------------------------------------------------------------------
// Chunk offset shifting (`stco` / `co64`)
// ---------------------------------------------------------------------------

fn adjust_moov_offsets_fixed_point(
    initial_moov_payload: &[u8],
    old_moov_total: u64,
    old_moov_end: u64,
) -> Result<Vec<u8>, ContainerError> {
    let mut current = initial_moov_payload.to_vec();
    for _ in 0..4 {
        let new_moov_total = 8u64 + current.len() as u64;
        let delta = new_moov_total as i128 - old_moov_total as i128;
        if delta == 0 {
            return Ok(current);
        }
        let (updated, grew) = shift_container_offsets(&current, delta, old_moov_end)?;
        if !grew {
            return Ok(updated);
        }
        current = updated;
    }
    Ok(current)
}

/// Shifts `stco` / `co64` offsets `>= threshold` by `delta`.
/// Returns `(new_bytes, upgraded_stco_to_co64)`.
fn shift_container_offsets(
    data: &[u8],
    delta: i128,
    threshold: u64,
) -> Result<(Vec<u8>, bool), ContainerError> {
    let mut out = Vec::with_capacity(data.len());
    let mut any_upgraded = false;

    for b in scan_boxes_slice(data) {
        let payload = &data[b.payload_start() as usize..b.end() as usize];
        match &b.box_type {
            b"trak" | b"mdia" | b"minf" | b"stbl" => {
                let (new_child, upgraded) = shift_container_offsets(payload, delta, threshold)?;
                any_upgraded |= upgraded;
                out.extend_from_slice(&make_box(b.box_type, &new_child));
            }
            b"stco" if payload.len() >= 8 => {
                let count = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]])
                    as usize;
                let needed = 8 + count * 4;
                if payload.len() < needed {
                    out.extend_from_slice(&data[b.start as usize..b.end() as usize]);
                    continue;
                }
                let mut new_offsets: Vec<u64> = Vec::with_capacity(count);
                let mut needs_64 = false;
                for i in 0..count {
                    let off = 8 + i * 4;
                    let old = u32::from_be_bytes([
                        payload[off],
                        payload[off + 1],
                        payload[off + 2],
                        payload[off + 3],
                    ]) as u64;
                    let shifted = if old >= threshold {
                        let s = old as i128 + delta;
                        if s < 0 {
                            return Err(ContainerError::InvalidData("Negative chunk offset"));
                        }
                        s as u64
                    } else {
                        old
                    };
                    if shifted > u32::MAX as u64 {
                        needs_64 = true;
                    }
                    new_offsets.push(shifted);
                }
                if needs_64 {
                    any_upgraded = true;
                    let mut p = Vec::with_capacity(8 + count * 8);
                    p.extend_from_slice(&payload[..4]); // version + flags
                    p.extend_from_slice(&(count as u32).to_be_bytes());
                    for o in new_offsets {
                        p.extend_from_slice(&o.to_be_bytes());
                    }
                    out.extend_from_slice(&make_box(*b"co64", &p));
                } else {
                    let mut p = Vec::with_capacity(8 + count * 4);
                    p.extend_from_slice(&payload[..4]);
                    p.extend_from_slice(&(count as u32).to_be_bytes());
                    for o in new_offsets {
                        p.extend_from_slice(&(o as u32).to_be_bytes());
                    }
                    out.extend_from_slice(&make_box(*b"stco", &p));
                }
            }
            b"co64" if payload.len() >= 8 => {
                let count = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]])
                    as usize;
                let needed = 8 + count * 8;
                if payload.len() < needed {
                    out.extend_from_slice(&data[b.start as usize..b.end() as usize]);
                    continue;
                }
                let mut p = Vec::with_capacity(needed);
                p.extend_from_slice(&payload[..8]);
                for i in 0..count {
                    let off = 8 + i * 8;
                    let old = u64::from_be_bytes(payload[off..off + 8].try_into().unwrap());
                    let shifted = if old >= threshold {
                        let s = old as i128 + delta;
                        if s < 0 {
                            return Err(ContainerError::InvalidData("Negative co64 offset"));
                        }
                        s as u64
                    } else {
                        old
                    };
                    p.extend_from_slice(&shifted.to_be_bytes());
                }
                out.extend_from_slice(&make_box(*b"co64", &p));
            }
            _ => {
                out.extend_from_slice(&data[b.start as usize..b.end() as usize]);
            }
        }
    }

    Ok((out, any_upgraded))
}

// ---------------------------------------------------------------------------
// Low-level scanning & I/O helpers
// ---------------------------------------------------------------------------

fn scan_boxes_slice(data: &[u8]) -> Vec<BoxHeader> {
    let mut boxes = Vec::new();
    let mut pos: u64 = 0;
    let total = data.len() as u64;
    while pos + 8 <= total {
        let p = pos as usize;
        let size32 = u32::from_be_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]) as u64;
        let box_type = [data[p + 4], data[p + 5], data[p + 6], data[p + 7]];
        let (header_len, total_len) = if size32 == 1 {
            if pos + 16 > total {
                break;
            }
            let sz64 = u64::from_be_bytes(data[p + 8..p + 16].try_into().unwrap());
            (16u64, sz64)
        } else if size32 == 0 {
            (8u64, total - pos)
        } else {
            (8u64, size32)
        };
        if total_len < header_len || pos + total_len > total {
            break;
        }
        boxes.push(BoxHeader {
            start: pos,
            header_len,
            total_len,
            box_type,
        });
        pos += total_len;
    }
    boxes
}

fn scan_top_level_boxes_reader<R: Read + Seek>(
    reader: &mut R,
    file_len: u64,
) -> Result<Vec<BoxHeader>, ContainerError> {
    let mut boxes = Vec::new();
    let mut pos: u64 = 0;
    let mut hdr = [0u8; 8];
    let mut ext = [0u8; 8];
    while pos + 8 <= file_len {
        reader
            .seek(SeekFrom::Start(pos))
            .map_err(|e| ContainerError::Io(e.to_string()))?;
        reader
            .read_exact(&mut hdr)
            .map_err(|e| ContainerError::Io(e.to_string()))?;
        let size32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
        let box_type = [hdr[4], hdr[5], hdr[6], hdr[7]];
        let (header_len, total_len) = if size32 == 1 {
            if pos + 16 > file_len {
                break;
            }
            reader
                .read_exact(&mut ext)
                .map_err(|e| ContainerError::Io(e.to_string()))?;
            (16u64, u64::from_be_bytes(ext))
        } else if size32 == 0 {
            (8u64, file_len - pos)
        } else {
            (8u64, size32)
        };
        if total_len < header_len || pos + total_len > file_len {
            break;
        }
        boxes.push(BoxHeader {
            start: pos,
            header_len,
            total_len,
            box_type,
        });
        pos += total_len;
    }
    Ok(boxes)
}

fn read_range<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    len: u64,
) -> Result<Vec<u8>, ContainerError> {
    let mut buf = vec![0u8; len as usize];
    reader
        .seek(SeekFrom::Start(start))
        .map_err(|e| ContainerError::Io(e.to_string()))?;
    reader
        .read_exact(&mut buf)
        .map_err(|e| ContainerError::Io(e.to_string()))?;
    Ok(buf)
}

fn copy_range_stream<R: Read + Seek, W: Write>(
    reader: &mut R,
    writer: &mut W,
    start: u64,
    mut remaining: u64,
) -> Result<(), ContainerError> {
    reader
        .seek(SeekFrom::Start(start))
        .map_err(|e| ContainerError::Io(e.to_string()))?;
    let mut buf = vec![0u8; 1024 * 1024]; // 1 MiB streaming buffer
    while remaining > 0 {
        let to_read = remaining.min(buf.len() as u64) as usize;
        let n = reader
            .read(&mut buf[..to_read])
            .map_err(|e| ContainerError::Io(e.to_string()))?;
        if n == 0 {
            return Err(ContainerError::InvalidData("Unexpected EOF while copying video"));
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| ContainerError::Io(e.to_string()))?;
        remaining -= n as u64;
    }
    Ok(())
}

fn find_top_level_xmp_slice(data: &[u8], boxes: &[BoxHeader]) -> Option<String> {
    for b in boxes {
        if is_xmp_uuid_slice(data, b) {
            let p = &data[b.payload_start() as usize + 16..b.end() as usize];
            return std::str::from_utf8(p)
                .ok()
                .map(|s| s.trim_matches('\0').to_string());
        }
    }
    None
}

fn is_xmp_uuid_slice(data: &[u8], b: &BoxHeader) -> bool {
    if &b.box_type != b"uuid" || b.payload_len() < 16 {
        return false;
    }
    let start = b.payload_start() as usize;
    data[start..start + 16] == XMP_UUID
}

fn format_duration(seconds: f64) -> String {
    let total = seconds.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02} ({seconds:.1}s)")
    } else {
        format!("{m}:{s:02} ({seconds:.1}s)")
    }
}

fn format_mp4_timestamp(mp4_secs: u64) -> String {
    if mp4_secs < MP4_TO_UNIX_EPOCH {
        return format!("MP4+{mp4_secs}s");
    }
    let unix = mp4_secs - MP4_TO_UNIX_EPOCH;
    let days = (unix / 86400) as i64;
    let rem = unix % 86400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{min:02}:{sec:02} UTC")
}

/// Howard Hinnant's civil_from_days algorithm (pure Rust, zero deps).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn hex_decode_4(s: &str) -> Option<[u8; 4]> {
    if s.len() != 8 {
        return None;
    }
    let mut out = [0u8; 4];
    for i in 0..4 {
        out[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

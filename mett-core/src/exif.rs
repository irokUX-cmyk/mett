use crate::models::{MetadataTag, TagEdit};
use std::collections::BTreeMap;

// TIFF types
const TYPE_BYTE: u16 = 1;
const TYPE_ASCII: u16 = 2;
const TYPE_SHORT: u16 = 3;
const TYPE_LONG: u16 = 4;
const TYPE_RATIONAL: u16 = 5;
const TYPE_UNDEFINED: u16 = 7;
const TYPE_SLONG: u16 = 9;
const TYPE_SRATIONAL: u16 = 10;

const TAG_EXIF_IFD_POINTER: u16 = 0x8769;
const TAG_GPS_IFD_POINTER: u16 = 0x8825;

#[derive(Debug, Clone)]
pub struct RawIfdEntry {
    pub tag: u16,
    pub field_type: u16,
    pub count: u32,
    pub value_bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct ExifData {
    pub ifd0: BTreeMap<u16, RawIfdEntry>,
    pub exif: BTreeMap<u16, RawIfdEntry>,
    pub gps: BTreeMap<u16, RawIfdEntry>,
}

impl ExifData {
    pub fn is_empty(&self) -> bool {
        self.ifd0.is_empty() && self.exif.is_empty() && self.gps.is_empty()
    }

    pub fn has_gps(&self) -> bool {
        !self.gps.is_empty()
    }
}

#[derive(Clone, Copy)]
enum Endian {
    Little,
    Big,
}

impl Endian {
    fn u16(self, b: &[u8]) -> u16 {
        match self {
            Endian::Little => u16::from_le_bytes([b[0], b[1]]),
            Endian::Big => u16::from_be_bytes([b[0], b[1]]),
        }
    }
    fn u32(self, b: &[u8]) -> u32 {
        match self {
            Endian::Little => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            Endian::Big => u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
        }
    }
    fn i32(self, b: &[u8]) -> i32 {
        match self {
            Endian::Little => i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            Endian::Big => i32::from_be_bytes([b[0], b[1], b[2], b[3]]),
        }
    }
}

fn type_size(field_type: u16) -> usize {
    match field_type {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        _ => 1,
    }
}

/// Parses TIFF bytes (with or without leading "Exif\0\0").
pub fn parse_exif(raw: &[u8]) -> Option<ExifData> {
    let tiff = if raw.starts_with(b"Exif\0\0") {
        &raw[6..]
    } else {
        raw
    };
    if tiff.len() < 8 {
        return None;
    }
    let endian = match &tiff[0..2] {
        b"II" => Endian::Little,
        b"MM" => Endian::Big,
        _ => return None,
    };
    if endian.u16(&tiff[2..4]) != 0x002A {
        return None;
    }
    let ifd0_offset = endian.u32(&tiff[4..8]) as usize;
    let mut out = ExifData::default();
    let ifd0_raw = parse_ifd(tiff, ifd0_offset, endian)?;

    let mut exif_offset = None;
    let mut gps_offset = None;

    for (tag, entry) in ifd0_raw {
        if tag == TAG_EXIF_IFD_POINTER && entry.value_bytes.len() >= 4 {
            exif_offset = Some(endian.u32(&entry.value_bytes[0..4]) as usize);
        } else if tag == TAG_GPS_IFD_POINTER && entry.value_bytes.len() >= 4 {
            gps_offset = Some(endian.u32(&entry.value_bytes[0..4]) as usize);
        } else {
            out.ifd0.insert(tag, entry);
        }
    }

    if let Some(off) = exif_offset {
        if let Some(sub) = parse_ifd(tiff, off, endian) {
            out.exif = sub;
        }
    }
    if let Some(off) = gps_offset {
        if let Some(sub) = parse_ifd(tiff, off, endian) {
            out.gps = sub;
        }
    }

    // Store normalized little-endian value bytes so rebuilding is lossless
    if matches!(endian, Endian::Big) {
        normalize_endian(&mut out.ifd0, endian);
        normalize_endian(&mut out.exif, endian);
        normalize_endian(&mut out.gps, endian);
    }

    Some(out)
}

fn parse_ifd(tiff: &[u8], offset: usize, endian: Endian) -> Option<BTreeMap<u16, RawIfdEntry>> {
    if offset + 2 > tiff.len() {
        return None;
    }
    let count = endian.u16(&tiff[offset..offset + 2]) as usize;
    if count > 512 {
        return None;
    }
    let mut entries = BTreeMap::new();
    let mut pos = offset + 2;
    for _ in 0..count {
        if pos + 12 > tiff.len() {
            break;
        }
        let tag = endian.u16(&tiff[pos..pos + 2]);
        let field_type = endian.u16(&tiff[pos + 2..pos + 4]);
        let val_count = endian.u32(&tiff[pos + 4..pos + 8]);
        let byte_len = (val_count as usize).saturating_mul(type_size(field_type));
        let value_bytes = if byte_len <= 4 {
            tiff[pos + 8..pos + 8 + byte_len].to_vec()
        } else {
            let val_off = endian.u32(&tiff[pos + 8..pos + 12]) as usize;
            if val_off + byte_len > tiff.len() {
                pos += 12;
                continue;
            }
            tiff[val_off..val_off + byte_len].to_vec()
        };
        entries.insert(
            tag,
            RawIfdEntry {
                tag,
                field_type,
                count: val_count,
                value_bytes,
            },
        );
        pos += 12;
    }
    Some(entries)
}

fn normalize_endian(map: &mut BTreeMap<u16, RawIfdEntry>, src: Endian) {
    for entry in map.values_mut() {
        let mut out = Vec::with_capacity(entry.value_bytes.len());
        match entry.field_type {
            TYPE_SHORT => {
                for chunk in entry.value_bytes.chunks_exact(2) {
                    out.extend_from_slice(&src.u16(chunk).to_le_bytes());
                }
                entry.value_bytes = out;
            }
            TYPE_LONG => {
                for chunk in entry.value_bytes.chunks_exact(4) {
                    out.extend_from_slice(&src.u32(chunk).to_le_bytes());
                }
                entry.value_bytes = out;
            }
            TYPE_SLONG => {
                for chunk in entry.value_bytes.chunks_exact(4) {
                    out.extend_from_slice(&src.i32(chunk).to_le_bytes());
                }
                entry.value_bytes = out;
            }
            TYPE_RATIONAL => {
                for chunk in entry.value_bytes.chunks_exact(8) {
                    out.extend_from_slice(&src.u32(&chunk[0..4]).to_le_bytes());
                    out.extend_from_slice(&src.u32(&chunk[4..8]).to_le_bytes());
                }
                entry.value_bytes = out;
            }
            TYPE_SRATIONAL => {
                for chunk in entry.value_bytes.chunks_exact(8) {
                    out.extend_from_slice(&src.i32(&chunk[0..4]).to_le_bytes());
                    out.extend_from_slice(&src.i32(&chunk[4..8]).to_le_bytes());
                }
                entry.value_bytes = out;
            }
            _ => {}
        }
    }
}

/// Converts normalized `ExifData` into UI-friendly `MetadataTag` list.
pub fn to_metadata_tags(data: &ExifData) -> Vec<MetadataTag> {
    let mut tags = Vec::new();
    for (tag, entry) in &data.ifd0 {
        let (label, privacy_flag) = ifd0_tag_meta(*tag);
        let value = format_entry(entry);
        let editable = entry.field_type == TYPE_ASCII || is_ascii_editable_ifd0(*tag);
        tags.push(MetadataTag {
            key: format!("ifd0:0x{:04x}", tag),
            label: label.to_string(),
            group: "IFD0".to_string(),
            value,
            editable,
            privacy_flag: privacy_flag.map(|s| s.to_string()),
        });
    }
    for (tag, entry) in &data.exif {
        let (label, privacy_flag) = exif_tag_meta(*tag);
        let value = format_entry(entry);
        let editable = entry.field_type == TYPE_ASCII || is_ascii_editable_exif(*tag);
        tags.push(MetadataTag {
            key: format!("exif:0x{:04x}", tag),
            label: label.to_string(),
            group: "EXIF".to_string(),
            value,
            editable,
            privacy_flag: privacy_flag.map(|s| s.to_string()),
        });
    }
    for (tag, entry) in &data.gps {
        let label = gps_tag_label(*tag);
        let value = format_gps_entry(*tag, entry);
        tags.push(MetadataTag {
            key: format!("gps:0x{:04x}", tag),
            label: label.to_string(),
            group: "GPS".to_string(),
            value,
            editable: entry.field_type == TYPE_ASCII,
            privacy_flag: Some("gps".to_string()),
        });
    }
    tags
}

fn format_entry(entry: &RawIfdEntry) -> String {
    match entry.field_type {
        TYPE_ASCII => String::from_utf8_lossy(&entry.value_bytes)
            .trim_end_matches('\0')
            .to_string(),
        TYPE_SHORT => entry
            .value_bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]).to_string())
            .collect::<Vec<_>>()
            .join(", "),
        TYPE_LONG => entry
            .value_bytes
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]).to_string())
            .collect::<Vec<_>>()
            .join(", "),
        TYPE_SLONG => entry
            .value_bytes
            .chunks_exact(4)
            .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]).to_string())
            .collect::<Vec<_>>()
            .join(", "),
        TYPE_RATIONAL => entry
            .value_bytes
            .chunks_exact(8)
            .map(|c| {
                let n = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                let d = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
                if d == 0 {
                    format!("{}/0", n)
                } else if d == 1 {
                    n.to_string()
                } else {
                    format!("{:.4}", n as f64 / d as f64)
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(", "),
        TYPE_SRATIONAL => entry
            .value_bytes
            .chunks_exact(8)
            .map(|c| {
                let n = i32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                let d = i32::from_le_bytes([c[4], c[5], c[6], c[7]]);
                if d == 0 {
                    format!("{}/0", n)
                } else if d == 1 {
                    n.to_string()
                } else {
                    format!("{:.4}", n as f64 / d as f64)
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(", "),
        TYPE_BYTE => {
            if entry.value_bytes.len() <= 8 {
                entry
                    .value_bytes
                    .iter()
                    .map(|b| b.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            } else {
                format!("[{} bytes]", entry.value_bytes.len())
            }
        }
        TYPE_UNDEFINED => {
            if entry.tag == 0x9286 && entry.value_bytes.len() > 8 {
                // UserComment
                let prefix = &entry.value_bytes[0..8];
                if prefix.starts_with(b"ASCII") {
                    return String::from_utf8_lossy(&entry.value_bytes[8..])
                        .trim_end_matches('\0')
                        .to_string();
                }
            }
            if entry.value_bytes.len() <= 16
                && entry
                    .value_bytes
                    .iter()
                    .all(|&b| b.is_ascii_graphic() || b == b' ')
            {
                String::from_utf8_lossy(&entry.value_bytes).to_string()
            } else {
                format!("[{} bytes]", entry.value_bytes.len())
            }
        }
        _ => format!("[{} bytes]", entry.value_bytes.len()),
    }
}

fn format_gps_entry(tag: u16, entry: &RawIfdEntry) -> String {
    if (tag == 0x0002 || tag == 0x0004)
        && entry.field_type == TYPE_RATIONAL
        && entry.value_bytes.len() >= 24
    {
        let deg = read_rat(&entry.value_bytes[0..8]);
        let min = read_rat(&entry.value_bytes[8..16]);
        let sec = read_rat(&entry.value_bytes[16..24]);
        let decimal = deg + min / 60.0 + sec / 3600.0;
        return format!("{:.0}° {:.0}' {:.2}\" ({:.6})", deg, min, sec, decimal);
    }
    format_entry(entry)
}

fn read_rat(b: &[u8]) -> f64 {
    let n = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64;
    let d = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as f64;
    if d == 0.0 {
        0.0
    } else {
        n / d
    }
}

fn is_ascii_editable_ifd0(tag: u16) -> bool {
    matches!(
        tag,
        0x010E | 0x010F | 0x0110 | 0x0131 | 0x0132 | 0x013B | 0x8298
    )
}

fn is_ascii_editable_exif(tag: u16) -> bool {
    matches!(
        tag,
        0x9003 | 0x9004 | 0xA420 | 0xA430 | 0xA431 | 0xA433 | 0xA434 | 0xA435
    )
}

fn ifd0_tag_meta(tag: u16) -> (&'static str, Option<&'static str>) {
    match tag {
        0x010E => ("Image Description", None),
        0x010F => ("Camera Make", Some("device")),
        0x0110 => ("Camera Model", Some("device")),
        0x0112 => ("Orientation", None),
        0x011A => ("X Resolution", None),
        0x011B => ("Y Resolution", None),
        0x0128 => ("Resolution Unit", None),
        0x0131 => ("Software", Some("software")),
        0x0132 => ("Date/Time Modified", Some("datetime")),
        0x013B => ("Artist / Author", Some("author")),
        0x0213 => ("YCbCr Positioning", None),
        0x8298 => ("Copyright", Some("author")),
        _ => ("IFD0 Tag", None),
    }
}

fn exif_tag_meta(tag: u16) -> (&'static str, Option<&'static str>) {
    match tag {
        0x829A => ("Exposure Time", None),
        0x829D => ("F-Number (Aperture)", None),
        0x8822 => ("Exposure Program", None),
        0x8827 => ("ISO Speed", None),
        0x9000 => ("EXIF Version", None),
        0x9003 => ("Date/Time Original", Some("datetime")),
        0x9004 => ("Date/Time Digitized", Some("datetime")),
        0x9201 => ("Shutter Speed", None),
        0x9202 => ("Aperture Value", None),
        0x9204 => ("Exposure Bias", None),
        0x9207 => ("Metering Mode", None),
        0x9209 => ("Flash", None),
        0x920A => ("Focal Length", None),
        0x9286 => ("User Comment", None),
        0xA001 => ("Color Space", None),
        0xA002 => ("Pixel X Dimension", None),
        0xA003 => ("Pixel Y Dimension", None),
        0xA420 => ("Image Unique ID", Some("device")),
        0xA430 => ("Camera Owner Name", Some("author")),
        0xA431 => ("Body Serial Number", Some("device")),
        0xA433 => ("Lens Make", Some("device")),
        0xA434 => ("Lens Model", Some("device")),
        0xA435 => ("Lens Serial Number", Some("device")),
        _ => ("EXIF Tag", None),
    }
}

fn gps_tag_label(tag: u16) -> &'static str {
    match tag {
        0x0000 => "GPS Version",
        0x0001 => "Latitude Ref",
        0x0002 => "Latitude",
        0x0003 => "Longitude Ref",
        0x0004 => "Longitude",
        0x0005 => "Altitude Ref",
        0x0006 => "Altitude",
        0x0007 => "GPS Timestamp",
        0x001D => "GPS Date Stamp",
        _ => "GPS Tag",
    }
}

pub fn make_ascii_entry(tag: u16, value: &str) -> RawIfdEntry {
    let mut bytes = value.as_bytes().to_vec();
    bytes.push(0); // null-terminated ASCII per TIFF spec
    let count = bytes.len() as u32;
    RawIfdEntry {
        tag,
        field_type: TYPE_ASCII,
        count,
        value_bytes: bytes,
    }
}

/// Applies edits to `ExifData` using keys like `"ifd0:0x010f"`, `"exif:0x9003"`, `"gps:0x0002"`.
pub fn apply_edits(data: &mut ExifData, edits: &[TagEdit]) {
    for edit in edits {
        let Some((group, hex_str)) = edit.key.split_once(':') else {
            continue;
        };
        let cleaned = hex_str.trim_start_matches("0x").trim_start_matches("0X");
        let Ok(tag) = u16::from_str_radix(cleaned, 16) else {
            continue;
        };
        let map = match group {
            "ifd0" => &mut data.ifd0,
            "exif" => &mut data.exif,
            "gps" => &mut data.gps,
            _ => continue,
        };
        match &edit.value {
            None => {
                map.remove(&tag);
            }
            Some(val) => {
                map.insert(tag, make_ascii_entry(tag, val));
            }
        }
    }
}

/// Serializes `ExifData` into a valid little-endian TIFF block (without `"Exif\0\0"` prefix).
pub fn build_tiff(data: &ExifData) -> Vec<u8> {
    if data.is_empty() {
        return Vec::new();
    }
    let mut ifd0 = data.ifd0.clone();
    // Remove stale pointers before recomputing
    ifd0.remove(&TAG_EXIF_IFD_POINTER);
    ifd0.remove(&TAG_GPS_IFD_POINTER);

    let has_exif = !data.exif.is_empty();
    let has_gps = !data.gps.is_empty();

    if has_exif {
        ifd0.insert(
            TAG_EXIF_IFD_POINTER,
            RawIfdEntry {
                tag: TAG_EXIF_IFD_POINTER,
                field_type: TYPE_LONG,
                count: 1,
                value_bytes: vec![0, 0, 0, 0],
            },
        );
    }
    if has_gps {
        ifd0.insert(
            TAG_GPS_IFD_POINTER,
            RawIfdEntry {
                tag: TAG_GPS_IFD_POINTER,
                field_type: TYPE_LONG,
                count: 1,
                value_bytes: vec![0, 0, 0, 0],
            },
        );
    }

    // Reserve TIFF header (8 bytes)
    let mut buf = Vec::new();
    buf.extend_from_slice(b"II");
    buf.extend_from_slice(&0x002Au16.to_le_bytes());
    buf.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset = 8

    let ifd0_size = 2 + ifd0.len() * 12 + 4;
    let ifd0_data_start = 8 + ifd0_size;

    // Collect out-of-line data for IFD0
    let (ifd0_table, ifd0_extra) = encode_ifd(&ifd0, ifd0_data_start);
    buf.extend_from_slice(&ifd0_table);
    buf.extend_from_slice(&ifd0_extra);

    let mut exif_ptr_val = 0u32;
    if has_exif {
        exif_ptr_val = buf.len() as u32;
        let exif_size = 2 + data.exif.len() * 12 + 4;
        let (exif_table, exif_extra) = encode_ifd(&data.exif, buf.len() + exif_size);
        buf.extend_from_slice(&exif_table);
        buf.extend_from_slice(&exif_extra);
    }

    let mut gps_ptr_val = 0u32;
    if has_gps {
        gps_ptr_val = buf.len() as u32;
        let gps_size = 2 + data.gps.len() * 12 + 4;
        let (gps_table, gps_extra) = encode_ifd(&data.gps, buf.len() + gps_size);
        buf.extend_from_slice(&gps_table);
        buf.extend_from_slice(&gps_extra);
    }

    // Patch IFD0 pointers in-place
    let mut pos = 8 + 2;
    for tag in ifd0.keys() {
        if *tag == TAG_EXIF_IFD_POINTER {
            buf[pos + 8..pos + 12].copy_from_slice(&exif_ptr_val.to_le_bytes());
        } else if *tag == TAG_GPS_IFD_POINTER {
            buf[pos + 8..pos + 12].copy_from_slice(&gps_ptr_val.to_le_bytes());
        }
        pos += 12;
    }

    buf
}

fn encode_ifd(entries: &BTreeMap<u16, RawIfdEntry>, data_start: usize) -> (Vec<u8>, Vec<u8>) {
    let mut table = Vec::with_capacity(2 + entries.len() * 12 + 4);
    let mut extra = Vec::new();
    table.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for entry in entries.values() {
        table.extend_from_slice(&entry.tag.to_le_bytes());
        table.extend_from_slice(&entry.field_type.to_le_bytes());
        table.extend_from_slice(&entry.count.to_le_bytes());
        if entry.value_bytes.len() <= 4 {
            let mut inline = [0u8; 4];
            inline[..entry.value_bytes.len()].copy_from_slice(&entry.value_bytes);
            table.extend_from_slice(&inline);
        } else {
            let off = (data_start + extra.len()) as u32;
            table.extend_from_slice(&off.to_le_bytes());
            extra.extend_from_slice(&entry.value_bytes);
            if extra.len() % 2 == 1 {
                extra.push(0); // word-align next entry
            }
        }
    }
    table.extend_from_slice(&0u32.to_le_bytes()); // next IFD offset = 0
    (table, extra)
}

/// Builds a JPEG APP1 EXIF payload (`"Exif\0\0"` + TIFF).
pub fn build_jpeg_exif_payload(data: &ExifData) -> Vec<u8> {
    let tiff = build_tiff(data);
    if tiff.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(6 + tiff.len());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(&tiff);
    out
}

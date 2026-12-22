use crate::models::ImageFormat;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ContainerError {
    #[error("Unsupported or unrecognized media format")]
    UnsupportedFormat,
    #[error("Corrupted or truncated media data: {0}")]
    InvalidData(&'static str),
    #[error("I/O error: {0}")]
    Io(String),
}

pub fn detect_format(data: &[u8]) -> ImageFormat {
    if data.len() >= 3 && data[0] == 0xFF && data[1] == 0xD8 && data[2] == 0xFF {
        ImageFormat::Jpeg
    } else if data.len() >= 8 && data[0..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        ImageFormat::Png
    } else if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        ImageFormat::Webp
    } else {
        detect_isobmff_video(data)
    }
}

fn detect_isobmff_video(data: &[u8]) -> ImageFormat {
    if data.len() < 12 || &data[4..8] != b"ftyp" {
        return ImageFormat::Unknown;
    }
    let box_size = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
    let ftyp_end = if box_size == 0 || box_size > data.len() {
        data.len()
    } else {
        box_size
    };
    let major = &data[8..12];

    // Never misclassify HEIF/HEIC/AVIF still images as videos
    if is_image_brand(major) {
        return ImageFormat::Unknown;
    }
    if major == b"qt  " {
        return ImageFormat::Mov;
    }
    if is_mp4_brand(major) {
        return ImageFormat::Mp4;
    }

    // Check compatible brands if major brand was unrecognized
    let mut pos = 16;
    let mut saw_qt = false;
    let mut saw_mp4 = false;
    while pos + 4 <= ftyp_end {
        let brand = &data[pos..pos + 4];
        if is_image_brand(brand) {
            return ImageFormat::Unknown;
        }
        if brand == b"qt  " {
            saw_qt = true;
        } else if is_mp4_brand(brand) {
            saw_mp4 = true;
        }
        pos += 4;
    }
    if saw_mp4 {
        ImageFormat::Mp4
    } else if saw_qt {
        ImageFormat::Mov
    } else {
        ImageFormat::Unknown
    }
}

fn is_image_brand(b: &[u8]) -> bool {
    matches!(
        b,
        b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"hevm" | b"hevs"
            | b"mif1" | b"msf1" | b"avif" | b"avis" | b"avio"
    )
}

fn is_mp4_brand(b: &[u8]) -> bool {
    matches!(
        b,
        b"mp41" | b"mp42" | b"isom" | b"iso2" | b"iso3" | b"iso4" | b"iso5" | b"iso6"
            | b"avc1" | b"M4V " | b"M4VP" | b"M4A " | b"M4B " | b"mmp4" | b"f4v "
            | b"3gp4" | b"3gp5" | b"3gp6" | b"3gp7" | b"3g2a" | b"3g2b" | b"3g2c"
            | b"dash" | b"MSNV" | b"NDXC"
    )
}

// ---------------------------------------------------------------------------
// JPEG Segments
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct JpegSegment {
    pub marker: u8,
    pub payload: Vec<u8>,
}

/// Parses a JPEG into header segments before SOS and returns `(segments, sos_and_rest)`.
pub fn parse_jpeg(data: &[u8]) -> Result<(Vec<JpegSegment>, Vec<u8>), ContainerError> {
    if detect_format(data) != ImageFormat::Jpeg {
        return Err(ContainerError::InvalidData("Not a JPEG"));
    }
    let mut pos = 2;
    let mut segments = Vec::new();
    while pos < data.len() {
        if data[pos] != 0xFF {
            return Err(ContainerError::InvalidData("Expected 0xFF marker prefix"));
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            break;
        }
        let marker = data[pos];
        pos += 1;

        if marker == 0xDA {
            // SOS: keep marker + remaining scan data untouched
            let mut rest = Vec::with_capacity(data.len() - pos + 2);
            rest.push(0xFF);
            rest.push(0xDA);
            rest.extend_from_slice(&data[pos..]);
            return Ok((segments, rest));
        }
        if marker == 0xD9 {
            return Ok((segments, vec![0xFF, 0xD9]));
        }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            segments.push(JpegSegment {
                marker,
                payload: Vec::new(),
            });
            continue;
        }
        if pos + 2 > data.len() {
            return Err(ContainerError::InvalidData("Truncated segment length"));
        }
        let len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if len < 2 || pos + len > data.len() {
            return Err(ContainerError::InvalidData("Invalid segment length"));
        }
        let payload = data[pos + 2..pos + len].to_vec();
        segments.push(JpegSegment { marker, payload });
        pos += len;
    }
    Err(ContainerError::InvalidData("Missing JPEG SOS marker"))
}

pub fn build_jpeg(segments: &[JpegSegment], sos_and_rest: &[u8]) -> Vec<u8> {
    let total_payload: usize = segments.iter().map(|s| s.payload.len() + 4).sum();
    let mut out = Vec::with_capacity(2 + total_payload + sos_and_rest.len());
    out.push(0xFF);
    out.push(0xD8);
    for seg in segments {
        out.push(0xFF);
        out.push(seg.marker);
        if seg.marker == 0x01 || (0xD0..=0xD7).contains(&seg.marker) {
            continue;
        }
        let len = (seg.payload.len() + 2) as u16;
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&seg.payload);
    }
    out.extend_from_slice(sos_and_rest);
    out
}

pub fn jpeg_dimensions(segments: &[JpegSegment]) -> (Option<u32>, Option<u32>) {
    for seg in segments {
        if matches!(
            seg.marker,
            0xC0 | 0xC1 | 0xC2 | 0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC9 | 0xCA | 0xCB | 0xCD | 0xCE | 0xCF
        ) && seg.payload.len() >= 5
        {
            let h = u16::from_be_bytes([seg.payload[1], seg.payload[2]]) as u32;
            let w = u16::from_be_bytes([seg.payload[3], seg.payload[4]]) as u32;
            return (Some(w), Some(h));
        }
    }
    (None, None)
}

pub const JPEG_EXIF_PREFIX: &[u8] = b"Exif\0\0";
pub const JPEG_XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
pub const JPEG_PS_PREFIX: &[u8] = b"Photoshop 3.0\0";

// ---------------------------------------------------------------------------
// PNG Chunks
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct PngChunk {
    pub chunk_type: [u8; 4],
    pub data: Vec<u8>,
}

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
pub const PNG_XMP_KEYWORD: &[u8] = b"XML:com.adobe.xmp";

pub fn parse_png(data: &[u8]) -> Result<Vec<PngChunk>, ContainerError> {
    if detect_format(data) != ImageFormat::Png {
        return Err(ContainerError::InvalidData("Not a PNG"));
    }
    let mut pos = 8;
    let mut chunks = Vec::new();
    while pos + 8 <= data.len() {
        let len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let chunk_type = [data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]];
        pos += 8;
        if pos + len + 4 > data.len() {
            return Err(ContainerError::InvalidData("Truncated PNG chunk"));
        }
        let chunk_data = data[pos..pos + len].to_vec();
        pos += len + 4; // skip CRC
        chunks.push(PngChunk {
            chunk_type,
            data: chunk_data,
        });
        if &chunk_type == b"IEND" {
            break;
        }
    }
    Ok(chunks)
}

pub fn build_png(chunks: &[PngChunk]) -> Vec<u8> {
    let cap: usize = 8 + chunks.iter().map(|c| 12 + c.data.len()).sum::<usize>();
    let mut out = Vec::with_capacity(cap);
    out.extend_from_slice(&PNG_SIGNATURE);
    for c in chunks {
        out.extend_from_slice(&(c.data.len() as u32).to_be_bytes());
        out.extend_from_slice(&c.chunk_type);
        out.extend_from_slice(&c.data);
        let mut crc_input = Vec::with_capacity(4 + c.data.len());
        crc_input.extend_from_slice(&c.chunk_type);
        crc_input.extend_from_slice(&c.data);
        let crc = crc32(&crc_input);
        out.extend_from_slice(&crc.to_be_bytes());
    }
    out
}

pub fn png_dimensions(chunks: &[PngChunk]) -> (Option<u32>, Option<u32>) {
    for c in chunks {
        if &c.chunk_type == b"IHDR" && c.data.len() >= 8 {
            let w = u32::from_be_bytes([c.data[0], c.data[1], c.data[2], c.data[3]]);
            let h = u32::from_be_bytes([c.data[4], c.data[5], c.data[6], c.data[7]]);
            return (Some(w), Some(h));
        }
    }
    (None, None)
}

pub fn is_png_xmp_chunk(chunk: &PngChunk) -> bool {
    if &chunk.chunk_type != b"iTXt" {
        return false;
    }
    chunk.data.starts_with(PNG_XMP_KEYWORD)
        && chunk.data.get(PNG_XMP_KEYWORD.len()) == Some(&0)
}

pub fn extract_png_xmp(chunk: &PngChunk) -> Option<String> {
    if !is_png_xmp_chunk(chunk) {
        return None;
    }
    // Format: keyword\0 + compression_flag(1) + compression_method(1) + lang\0 + translated\0 + text
    let mut i = PNG_XMP_KEYWORD.len() + 1;
    let compression_flag = *chunk.data.get(i)?;
    if compression_flag != 0 {
        return None;
    }
    i += 2; // skip compression flag + method
    // skip language tag
    while i < chunk.data.len() && chunk.data[i] != 0 {
        i += 1;
    }
    i += 1;
    // skip translated keyword
    while i < chunk.data.len() && chunk.data[i] != 0 {
        i += 1;
    }
    i += 1;
    if i > chunk.data.len() {
        return None;
    }
    std::str::from_utf8(&chunk.data[i..]).ok().map(|s| s.to_string())
}

pub fn make_png_xmp_chunk(xmp_xml: &str) -> PngChunk {
    let mut data = Vec::with_capacity(PNG_XMP_KEYWORD.len() + 5 + xmp_xml.len());
    data.extend_from_slice(PNG_XMP_KEYWORD);
    data.push(0); // null terminator
    data.push(0); // uncompressed
    data.push(0); // compression method
    data.push(0); // empty language tag
    data.push(0); // empty translated keyword
    data.extend_from_slice(xmp_xml.as_bytes());
    PngChunk {
        chunk_type: *b"iTXt",
        data,
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

// ---------------------------------------------------------------------------
// WebP RIFF Chunks
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct WebpChunk {
    pub fourcc: [u8; 4],
    pub data: Vec<u8>,
}

pub fn parse_webp(data: &[u8]) -> Result<Vec<WebpChunk>, ContainerError> {
    if detect_format(data) != ImageFormat::Webp {
        return Err(ContainerError::InvalidData("Not a WebP"));
    }
    let mut pos = 12;
    let mut chunks = Vec::new();
    while pos + 8 <= data.len() {
        let fourcc = [data[pos], data[pos + 1], data[pos + 2], data[pos + 3]];
        let size = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]) as usize;
        pos += 8;
        if pos + size > data.len() {
            return Err(ContainerError::InvalidData("Truncated WebP chunk"));
        }
        let chunk_data = data[pos..pos + size].to_vec();
        pos += size;
        if size % 2 == 1 && pos < data.len() {
            pos += 1; // RIFF padding byte
        }
        chunks.push(WebpChunk {
            fourcc,
            data: chunk_data,
        });
    }
    Ok(chunks)
}

pub fn build_webp(chunks: &[WebpChunk]) -> Vec<u8> {
    let body_len: usize = chunks
        .iter()
        .map(|c| 8 + c.data.len() + (c.data.len() % 2))
        .sum();
    let mut out = Vec::with_capacity(12 + body_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((4 + body_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    for c in chunks {
        out.extend_from_slice(&c.fourcc);
        out.extend_from_slice(&(c.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&c.data);
        if c.data.len() % 2 == 1 {
            out.push(0);
        }
    }
    out
}

pub fn webp_dimensions(chunks: &[WebpChunk]) -> (Option<u32>, Option<u32>) {
    for c in chunks {
        if &c.fourcc == b"VP8X" && c.data.len() >= 10 {
            let w = (c.data[4] as u32) | ((c.data[5] as u32) << 8) | ((c.data[6] as u32) << 16);
            let h = (c.data[7] as u32) | ((c.data[8] as u32) << 8) | ((c.data[9] as u32) << 16);
            return (Some(w + 1), Some(h + 1));
        }
        if &c.fourcc == b"VP8 " && c.data.len() >= 10 {
            if c.data[3] == 0x9D && c.data[4] == 0x01 && c.data[5] == 0x2A {
                let w = u16::from_le_bytes([c.data[6], c.data[7]]) & 0x3FFF;
                let h = u16::from_le_bytes([c.data[8], c.data[9]]) & 0x3FFF;
                return (Some(w as u32), Some(h as u32));
            }
        }
        if &c.fourcc == b"VP8L" && c.data.len() >= 5 && c.data[0] == 0x2F {
            let bits = u32::from_le_bytes([c.data[1], c.data[2], c.data[3], c.data[4]]);
            let w = (bits & 0x3FFF) + 1;
            let h = ((bits >> 14) & 0x3FFF) + 1;
            return (Some(w), Some(h));
        }
    }
    (None, None)
}

/// Keeps the WebP VP8X flags (EXIF bit 0x08, XMP bit 0x04) in sync with present chunks.
pub fn sync_webp_vp8x_flags(chunks: &mut Vec<WebpChunk>) {
    let has_exif = chunks.iter().any(|c| &c.fourcc == b"EXIF");
    let has_xmp = chunks.iter().any(|c| &c.fourcc == b"XMP ");
    if let Some(vp8x) = chunks.iter_mut().find(|c| &c.fourcc == b"VP8X") {
        if !vp8x.data.is_empty() {
            if has_exif {
                vp8x.data[0] |= 0x08;
            } else {
                vp8x.data[0] &= !0x08;
            }
            if has_xmp {
                vp8x.data[0] |= 0x04;
            } else {
                vp8x.data[0] &= !0x04;
            }
        }
    }
}

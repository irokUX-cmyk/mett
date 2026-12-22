use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ImageFormat {
    Jpeg,
    Png,
    Webp,
    Unknown,
}

impl ImageFormat {
    pub fn mime_type(self) -> &'static str {
        match self {
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::Png => "image/png",
            ImageFormat::Webp => "image/webp",
            ImageFormat::Unknown => "application/octet-stream",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Png => "png",
            ImageFormat::Webp => "webp",
            ImageFormat::Unknown => "bin",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileInfo {
    pub format: ImageFormat,
    pub mime_type: String,
    pub file_size_bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub has_exif: bool,
    pub has_iptc: bool,
    pub has_xmp: bool,
    pub has_gps: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataTag {
    /// Stable identifier (e.g. "ifd0:0x010f", "exif:0x9003", "iptc:2:80", "xmp:dc:creator")
    pub key: String,
    /// Human-readable label (e.g. "Camera Make", "Author (By-line)")
    pub label: String,
    /// Group name ("IFD0", "EXIF", "GPS", "IPTC", "XMP", "PNG Text")
    pub group: String,
    /// Display & editable value
    pub value: String,
    /// Whether this tag can be safely edited inline
    pub editable: bool,
    /// Optional privacy hint ("gps", "device", "datetime", "author", "software")
    pub privacy_flag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct C2paReport {
    /// True if C2PA / Content Credentials / JUMBF provenance markers were found
    pub detected: bool,
    /// Always true — C2PA inspection is strictly read-only
    pub read_only: bool,
    /// Short summary label ("Content Credentials detected", "No C2PA found", etc.)
    pub status_label: String,
    /// Sources checked/matched (e.g. "JPEG APP11 (JUMBF)", "PNG caBX chunk", "XMP DigitalSourceType")
    pub sources: Vec<String>,
    /// Human-readable findings for display
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageReport {
    pub file_info: FileInfo,
    pub exif_tags: Vec<MetadataTag>,
    pub iptc_tags: Vec<MetadataTag>,
    pub xmp_tags: Vec<MetadataTag>,
    pub raw_xmp: Option<String>,
    pub c2pa: C2paReport,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StripOptions {
    #[serde(default)]
    pub remove_gps: bool,
    #[serde(default)]
    pub remove_all_exif: bool,
    #[serde(default)]
    pub remove_all_iptc: bool,
    #[serde(default)]
    pub remove_all_xmp: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagEdit {
    pub key: String,
    /// If None, the tag is deleted
    pub value: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EditRequest {
    #[serde(default)]
    pub strip: StripOptions,
    #[serde(default)]
    pub exif_edits: Vec<TagEdit>,
    #[serde(default)]
    pub iptc_edits: Vec<TagEdit>,
    #[serde(default)]
    pub xmp_edits: Vec<TagEdit>,
    /// Optional replacement for raw XMP XML packet (when user edits raw XMP tab)
    pub raw_xmp_override: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditResult {
    pub ok: bool,
    pub output_size_bytes: u64,
    pub message: String,
    pub report: Option<ImageReport>,
}

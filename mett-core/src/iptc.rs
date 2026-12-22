use crate::containers::JPEG_PS_PREFIX;
use crate::models::{MetadataTag, TagEdit};

const IPTC_RESOURCE_ID: u16 = 0x0404;

#[derive(Debug, Clone)]
pub struct IptcRecord {
    pub record: u8,
    pub dataset: u8,
    pub value: String,
}

#[derive(Debug, Clone, Default)]
pub struct PhotoshopApp13 {
    pub records: Vec<IptcRecord>,
    /// Preserved non-0x0404 8BIM resource blocks (raw bytes)
    pub other_resources: Vec<Vec<u8>>,
}

impl PhotoshopApp13 {
    pub fn is_empty(&self) -> bool {
        self.records.is_empty() && self.other_resources.is_empty()
    }
}

pub fn parse_app13(payload: &[u8]) -> Option<PhotoshopApp13> {
    if !payload.starts_with(JPEG_PS_PREFIX) {
        return None;
    }
    let mut pos = JPEG_PS_PREFIX.len();
    let mut out = PhotoshopApp13::default();

    while pos + 12 <= payload.len() {
        if &payload[pos..pos + 4] != b"8BIM" {
            break;
        }
        let block_start = pos;
        let res_id = u16::from_be_bytes([payload[pos + 4], payload[pos + 5]]);
        let name_len = payload[pos + 6] as usize;
        // Pascal string padded to even total length (1 + name_len)
        let name_total = if (name_len + 1) % 2 == 1 {
            name_len + 2
        } else {
            name_len + 1
        };
        pos += 6 + name_total;
        if pos + 4 > payload.len() {
            break;
        }
        let data_len = u32::from_be_bytes([
            payload[pos],
            payload[pos + 1],
            payload[pos + 2],
            payload[pos + 3],
        ]) as usize;
        pos += 4;
        if pos + data_len > payload.len() {
            break;
        }
        let block_data = &payload[pos..pos + data_len];
        let padded_len = if data_len % 2 == 1 {
            data_len + 1
        } else {
            data_len
        };
        let block_end = (pos + padded_len).min(payload.len());

        if res_id == IPTC_RESOURCE_ID {
            out.records.extend(parse_iptc_iim(block_data));
        } else {
            out.other_resources
                .push(payload[block_start..block_end].to_vec());
        }
        pos = block_end;
    }

    Some(out)
}

fn parse_iptc_iim(data: &[u8]) -> Vec<IptcRecord> {
    let mut pos = 0;
    let mut records = Vec::new();
    while pos + 5 <= data.len() {
        if data[pos] != 0x1C {
            pos += 1;
            continue;
        }
        let record = data[pos + 1];
        let dataset = data[pos + 2];
        let len_raw = u16::from_be_bytes([data[pos + 3], data[pos + 4]]) as usize;
        pos += 5;
        if (len_raw & 0x8000) != 0 {
            // Extended dataset tag not common for basic strings; skip safely
            let ext_len_bytes = len_raw & 0x7FFF;
            if pos + ext_len_bytes > data.len() {
                break;
            }
            let mut ext_len = 0usize;
            for &b in &data[pos..pos + ext_len_bytes] {
                ext_len = (ext_len << 8) | (b as usize);
            }
            pos += ext_len_bytes + ext_len;
            continue;
        }
        if pos + len_raw > data.len() {
            break;
        }
        if record == 2 {
            let val = String::from_utf8_lossy(&data[pos..pos + len_raw]).to_string();
            records.push(IptcRecord {
                record,
                dataset,
                value: val,
            });
        }
        pos += len_raw;
    }
    records
}

pub fn to_metadata_tags(ps: &PhotoshopApp13) -> Vec<MetadataTag> {
    ps.records
        .iter()
        .map(|rec| {
            let (label, privacy_flag) = iptc_dataset_meta(rec.dataset);
            MetadataTag {
                key: format!("iptc:{}:{}", rec.record, rec.dataset),
                label: label.to_string(),
                group: "IPTC".to_string(),
                value: rec.value.clone(),
                editable: true,
                privacy_flag: privacy_flag.map(|s| s.to_string()),
            }
        })
        .collect()
}

pub fn iptc_dataset_meta(dataset: u8) -> (&'static str, Option<&'static str>) {
    match dataset {
        5 => ("Object Name / Title", None),
        25 => ("Keywords", None),
        40 => ("Special Instructions", None),
        55 => ("Date Created", Some("datetime")),
        60 => ("Time Created", Some("datetime")),
        80 => ("By-line / Author", Some("author")),
        85 => ("By-line Title", Some("author")),
        90 => ("City", Some("gps")),
        92 => ("Sub-location", Some("gps")),
        95 => ("Province / State", Some("gps")),
        100 => ("Country Code", Some("gps")),
        101 => ("Country", Some("gps")),
        105 => ("Headline", None),
        110 => ("Credit", Some("author")),
        115 => ("Source", None),
        116 => ("Copyright Notice", Some("author")),
        118 => ("Contact", Some("author")),
        120 => ("Caption / Abstract", None),
        122 => ("Writer / Editor", Some("author")),
        _ => ("IPTC Dataset", None),
    }
}

pub fn apply_edits(ps: &mut PhotoshopApp13, edits: &[TagEdit]) {
    for edit in edits {
        let parts: Vec<&str> = edit.key.split(':').collect();
        if parts.len() != 3 || parts[0] != "iptc" {
            continue;
        }
        let Ok(record) = parts[1].parse::<u8>() else {
            continue;
        };
        let Ok(dataset) = parts[2].parse::<u8>() else {
            continue;
        };
        // Remove existing occurrences for this dataset
        ps.records
            .retain(|r| !(r.record == record && r.dataset == dataset));

        if let Some(val) = &edit.value {
            if dataset == 25 {
                // Keywords: split comma-separated entries into repeatable 2:25 records
                for kw in val.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    ps.records.push(IptcRecord {
                        record,
                        dataset,
                        value: kw.to_string(),
                    });
                }
            } else if !val.is_empty() {
                ps.records.push(IptcRecord {
                    record,
                    dataset,
                    value: val.clone(),
                });
            }
        }
    }
}

pub fn build_app13(ps: &PhotoshopApp13) -> Vec<u8> {
    if ps.records.is_empty() && ps.other_resources.is_empty() {
        return Vec::new();
    }
    let mut payload = Vec::new();
    payload.extend_from_slice(JPEG_PS_PREFIX);

    if !ps.records.is_empty() {
        let mut iim = Vec::new();
        for rec in &ps.records {
            let bytes = rec.value.as_bytes();
            let len = bytes.len().min(u16::MAX as usize - 1) as u16;
            iim.push(0x1C);
            iim.push(rec.record);
            iim.push(rec.dataset);
            iim.extend_from_slice(&len.to_be_bytes());
            iim.extend_from_slice(&bytes[..len as usize]);
        }
        payload.extend_from_slice(b"8BIM");
        payload.extend_from_slice(&IPTC_RESOURCE_ID.to_be_bytes());
        payload.extend_from_slice(&[0x00, 0x00]); // empty Pascal name padded to even
        payload.extend_from_slice(&(iim.len() as u32).to_be_bytes());
        payload.extend_from_slice(&iim);
        if iim.len() % 2 == 1 {
            payload.push(0x00);
        }
    }

    for block in &ps.other_resources {
        payload.extend_from_slice(block);
    }

    payload
}

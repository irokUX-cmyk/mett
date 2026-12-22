use crate::models::{MetadataTag, TagEdit};

/// Known XMP properties we surface and allow inline editing for.
const KNOWN_XMP_FIELDS: &[(&str, &str, Option<&str>)] = &[
    ("dc:title", "Title (dc:title)", None),
    ("dc:creator", "Creator (dc:creator)", Some("author")),
    ("dc:description", "Description (dc:description)", None),
    ("dc:rights", "Rights / Copyright (dc:rights)", Some("author")),
    ("dc:subject", "Keywords (dc:subject)", None),
    ("xmp:CreatorTool", "Creator Tool", Some("software")),
    ("xmp:CreateDate", "Create Date", Some("datetime")),
    ("xmp:ModifyDate", "Modify Date", Some("datetime")),
    ("xmp:Label", "Label", None),
    ("xmp:Rating", "Rating", None),
    ("photoshop:AuthorsPosition", "Author Position", Some("author")),
    ("photoshop:City", "City", Some("gps")),
    ("photoshop:Country", "Country", Some("gps")),
    ("photoshop:Credit", "Credit", Some("author")),
    ("photoshop:Source", "Source", None),
    ("photoshop:DateCreated", "Date Created", Some("datetime")),
    ("Iptc4xmpCore:CreatorContactInfo", "Contact Info", Some("author")),
    ("Iptc4xmpExt:DigitalSourceType", "Digital Source Type", Some("software")),
];

pub fn parse_xmp_tags(xml: &str) -> Vec<MetadataTag> {
    let mut tags = Vec::new();
    for &(prop, label, privacy_flag) in KNOWN_XMP_FIELDS {
        if let Some(val) = extract_property(xml, prop) {
            if !val.trim().is_empty() {
                tags.push(MetadataTag {
                    key: format!("xmp:{}", prop),
                    label: label.to_string(),
                    group: "XMP".to_string(),
                    value: xml_unescape(&val),
                    editable: true,
                    privacy_flag: privacy_flag.map(|s| s.to_string()),
                });
            }
        }
    }
    tags
}

pub fn extract_property(xml: &str, prop: &str) -> Option<String> {
    // 1. Check attribute form: prop="value"
    let attr_needle = format!("{}=\"", prop);
    if let Some(idx) = xml.find(&attr_needle) {
        let start = idx + attr_needle.len();
        if let Some(end) = xml[start..].find('"') {
            return Some(xml[start..start + end].to_string());
        }
    }

    // 2. Check element form: <prop>...</prop> or <prop ...>...</prop>
    let open_prefix = format!("<{}", prop);
    let close_tag = format!("</{}>", prop);
    if let Some(start_tag) = xml.find(&open_prefix) {
        let after_name = start_tag + open_prefix.len();
        let next_char = xml.as_bytes().get(after_name).copied();
        if next_char == Some(b'>') || next_char == Some(b' ') || next_char == Some(b'\n') || next_char == Some(b'\r') {
            if let Some(gt) = xml[after_name..].find('>') {
                let content_start = after_name + gt + 1;
                if xml[after_name..after_name + gt].ends_with('/') {
                    return None;
                }
                if let Some(end_rel) = xml[content_start..].find(&close_tag) {
                    let inner = &xml[content_start..content_start + end_rel];
                    // If rdf:li items exist, join them with commas
                    let li_items = extract_rdf_li_items(inner);
                    if !li_items.is_empty() {
                        return Some(li_items.join(", "));
                    }
                    let stripped = strip_xml_tags(inner).trim().to_string();
                    if !stripped.is_empty() {
                        return Some(stripped);
                    }
                }
            }
        }
    }
    None
}

fn extract_rdf_li_items(inner: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut rest = inner;
    while let Some(pos) = rest.find("<rdf:li") {
        let after = &rest[pos + 7..];
        if let Some(gt) = after.find('>') {
            let val_start = &after[gt + 1..];
            if let Some(end) = val_start.find("</rdf:li>") {
                let val = strip_xml_tags(&val_start[..end]).trim().to_string();
                if !val.is_empty() {
                    items.push(val);
                }
                rest = &val_start[end + 9..];
                continue;
            }
        }
        break;
    }
    items
}

fn strip_xml_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

pub fn apply_xmp_edits(existing: Option<String>, edits: &[TagEdit]) -> Option<String> {
    if edits.is_empty() {
        return existing;
    }
    let mut xml = existing.unwrap_or_else(empty_xmp_packet);
    let mut modified = false;

    for edit in edits {
        let Some(prop) = edit.key.strip_prefix("xmp:") else {
            continue;
        };
        // Remove existing attribute or element form first
        xml = remove_attribute(&xml, prop);
        xml = remove_element(&xml, prop);

        if let Some(val) = &edit.value {
            if !val.trim().is_empty() {
                let escaped = xml_escape(val.trim());
                let insert_snippet = format!("   <{}>{}</{}>\n", prop, escaped, prop);
                if let Some(desc_end) = xml.find("</rdf:Description>") {
                    xml.insert_str(desc_end, &insert_snippet);
                } else {
                    // Wrap inside minimal packet if custom XML lacked rdf:Description
                    xml = empty_xmp_packet();
                    if let Some(desc_end) = xml.find("</rdf:Description>") {
                        xml.insert_str(desc_end, &insert_snippet);
                    }
                }
                modified = true;
            }
        } else {
            modified = true;
        }
    }

    if modified && parse_xmp_tags(&xml).is_empty() && is_effectively_empty(&xml) {
        None
    } else {
        Some(xml)
    }
}

fn remove_attribute(xml: &str, prop: &str) -> String {
    let needle = format!("{}=\"", prop);
    let mut out = xml.to_string();
    while let Some(idx) = out.find(&needle) {
        let start = idx + needle.len();
        let Some(end_rel) = out[start..].find('"') else {
            break;
        };
        let end = start + end_rel + 1;
        // Also trim single preceding space if present
        let cut_start = if idx > 0 && out.as_bytes()[idx - 1] == b' ' {
            idx - 1
        } else {
            idx
        };
        out.replace_range(cut_start..end, "");
    }
    out
}

fn remove_element(xml: &str, prop: &str) -> String {
    let open_prefix = format!("<{}", prop);
    let close_tag = format!("</{}>", prop);
    let mut out = xml.to_string();
    loop {
        let Some(start) = out.find(&open_prefix) else {
            break;
        };
        let after = start + open_prefix.len();
        let next = out.as_bytes().get(after).copied();
        if next != Some(b'>') && next != Some(b' ') && next != Some(b'\n') && next != Some(b'\r') {
            break;
        }
        let Some(end_rel) = out[start..].find(&close_tag) else {
            break;
        };
        let end = start + end_rel + close_tag.len();
        out.replace_range(start..end, "");
    }
    out
}

fn is_effectively_empty(xml: &str) -> bool {
    !xml.contains(":title")
        && !xml.contains(":creator")
        && !xml.contains(":description")
        && !xml.contains(":rights")
        && !xml.contains(":subject")
        && !xml.contains("CreatorTool")
        && !xml.contains("CreateDate")
        && !xml.contains("ModifyDate")
        && !xml.contains("photoshop:")
        && !xml.contains("Iptc4xmp")
}

pub fn empty_xmp_packet() -> String {
    r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:dc="http://purl.org/dc/elements/1.1/"
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
    xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/"
    xmlns:Iptc4xmpCore="http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/"
    xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/">
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#
        .to_string()
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

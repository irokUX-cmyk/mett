use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::slice;

use base64::Engine;

use crate::models::EditRequest;
use crate::{apply_edits, inspect_bytes};

/// Inspects EXIF, IPTC, XMP, and read-only C2PA markers from raw JPEG/PNG/WebP bytes.
/// Returns a heap-allocated UTF-8 JSON C string that the caller must free with `mett_free_string`.
#[no_mangle]
pub extern "C" fn mett_inspect_image(ptr: *const u8, len: usize) -> *mut c_char {
    if ptr.is_null() || len == 0 {
        return to_c_string(serde_json::json!({ "error": "Empty image buffer." }).to_string());
    }
    let data = unsafe { slice::from_raw_parts(ptr, len) };
    let json = match inspect_bytes(data) {
        Ok(report) => serde_json::to_string(&report)
            .unwrap_or_else(|e| serde_json::json!({ "error": format!("Serialize error: {e}") }).to_string()),
        Err(e) => serde_json::json!({ "error": e.to_string() }).to_string(),
    };
    to_c_string(json)
}

/// Applies EXIF, IPTC, and XMP edits/strips losslessly and returns a JSON object containing
/// `ok`, `output_size_bytes`, `bytes_base64`, `message`, and `report` (or `error`).
/// Caller must free the returned string with `mett_free_string`.
#[no_mangle]
pub extern "C" fn mett_apply_edits(
    ptr: *const u8,
    len: usize,
    edits_json: *const c_char,
) -> *mut c_char {
    if ptr.is_null() || len == 0 || edits_json.is_null() {
        return to_c_string(
            serde_json::json!({ "ok": false, "error": "Invalid arguments." }).to_string(),
        );
    }
    let data = unsafe { slice::from_raw_parts(ptr, len) };
    let edits_str = match unsafe { CStr::from_ptr(edits_json) }.to_str() {
        Ok(s) => s,
        Err(_) => {
            return to_c_string(
                serde_json::json!({ "ok": false, "error": "Invalid UTF-8 in edits JSON." })
                    .to_string(),
            )
        }
    };
    let req: EditRequest = match serde_json::from_str(edits_str) {
        Ok(r) => r,
        Err(e) => {
            return to_c_string(
                serde_json::json!({ "ok": false, "error": format!("Invalid edit request: {e}") })
                    .to_string(),
            )
        }
    };

    let json = match apply_edits(data, &req) {
        Ok(out_bytes) => {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&out_bytes);
            let report = inspect_bytes(&out_bytes).ok();
            serde_json::json!({
                "ok": true,
                "output_size_bytes": out_bytes.len(),
                "bytes_base64": b64,
                "message": "Saved metadata changes to a new copy.",
                "report": report,
            })
            .to_string()
        }
        Err(e) => serde_json::json!({
            "ok": false,
            "error": e.to_string(),
        })
        .to_string(),
    };
    to_c_string(json)
}

/// Frees a C string previously returned by `mett_inspect_image` or `mett_apply_edits`.
#[no_mangle]
pub extern "C" fn mett_free_string(s: *mut c_char) {
    if !s.is_null() {
        unsafe {
            let _ = CString::from_raw(s);
        }
    }
}

fn to_c_string(s: String) -> *mut c_char {
    CString::new(s)
        .unwrap_or_else(|_| CString::new(r#"{"error":"NUL byte in JSON output"}"#).unwrap())
        .into_raw()
}

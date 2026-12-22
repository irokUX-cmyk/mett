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

/// Inspects any supported image or video file by path (streams MP4/MOV without loading mdat into RAM).
/// Caller must free the returned string with `mett_free_string`.
#[no_mangle]
pub extern "C" fn mett_inspect_file(path: *const c_char) -> *mut c_char {
    if path.is_null() {
        return to_c_string(serde_json::json!({ "error": "Null file path." }).to_string());
    }
    let path_str = match unsafe { CStr::from_ptr(path) }.to_str() {
        Ok(s) => s,
        Err(_) => {
            return to_c_string(serde_json::json!({ "error": "Invalid UTF-8 file path." }).to_string())
        }
    };
    let json = match crate::inspect_file(std::path::Path::new(path_str)) {
        Ok(report) => serde_json::to_string(&report)
            .unwrap_or_else(|e| serde_json::json!({ "error": format!("Serialize error: {e}") }).to_string()),
        Err(e) => serde_json::json!({ "error": e.to_string() }).to_string(),
    };
    to_c_string(json)
}

/// Applies metadata edits/strips from `input_path` to `output_path`.
/// Returns JSON with `ok`, `output_size_bytes`, `message`, and `report` (or `error`).
/// Caller must free the returned string with `mett_free_string`.
#[no_mangle]
pub extern "C" fn mett_apply_edits_file(
    input_path: *const c_char,
    output_path: *const c_char,
    edits_json: *const c_char,
) -> *mut c_char {
    if input_path.is_null() || output_path.is_null() || edits_json.is_null() {
        return to_c_string(
            serde_json::json!({ "ok": false, "error": "Invalid arguments." }).to_string(),
        );
    }
    let in_str = match unsafe { CStr::from_ptr(input_path) }.to_str() {
        Ok(s) => s,
        Err(_) => {
            return to_c_string(
                serde_json::json!({ "ok": false, "error": "Invalid UTF-8 in input path." })
                    .to_string(),
            )
        }
    };
    let out_str = match unsafe { CStr::from_ptr(output_path) }.to_str() {
        Ok(s) => s,
        Err(_) => {
            return to_c_string(
                serde_json::json!({ "ok": false, "error": "Invalid UTF-8 in output path." })
                    .to_string(),
            )
        }
    };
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

    let out_p = std::path::Path::new(out_str);
    let json = match crate::apply_edits_file(std::path::Path::new(in_str), out_p, &req) {
        Ok(()) => {
            let out_size = std::fs::metadata(out_p).map(|m| m.len()).unwrap_or(0);
            let report = crate::inspect_file(out_p).ok();
            serde_json::json!({
                "ok": true,
                "output_size_bytes": out_size,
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

/// Frees a C string previously returned by `mett_inspect_image`, `mett_apply_edits`,
/// `mett_inspect_file`, or `mett_apply_edits_file`.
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

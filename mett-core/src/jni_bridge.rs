#[cfg(target_os = "android")]
use jni::objects::{JByteArray, JClass, JString};
#[cfg(target_os = "android")]
use jni::sys::jstring;
#[cfg(target_os = "android")]
use jni::JNIEnv;

#[cfg(target_os = "android")]
use crate::{apply_edits, inspect_bytes, models::EditRequest};

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_mett_app_RustBridge_nativeInspectImage<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    bytes: JByteArray<'local>,
) -> jstring {
    let data = match env.convert_byte_array(&bytes) {
        Ok(b) => b,
        Err(e) => return error_json(&mut env, &format!("Failed to read byte array: {e}")),
    };
    let json = match inspect_bytes(&data) {
        Ok(report) => serde_json::to_string(&report)
            .unwrap_or_else(|e| format!(r#"{{"error":"Serialize error: {e}"}}"#)),
        Err(e) => format!(r#"{{"error":{}}}"#, serde_json::json!(e.to_string())),
    };
    env.new_string(json)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_mett_app_RustBridge_nativeApplyEdits<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    bytes: JByteArray<'local>,
    edits_json: JString<'local>,
) -> jstring {
    let data = match env.convert_byte_array(&bytes) {
        Ok(b) => b,
        Err(e) => return error_json(&mut env, &format!("Failed to read byte array: {e}")),
    };
    let edits_str: String = match env.get_string(&edits_json) {
        Ok(s) => s.into(),
        Err(e) => return error_json(&mut env, &format!("Failed to read edits JSON: {e}")),
    };
    let req: EditRequest = match serde_json::from_str(&edits_str) {
        Ok(r) => r,
        Err(e) => return error_json(&mut env, &format!("Invalid edit request JSON: {e}")),
    };

    let json = match apply_edits(&data, &req) {
        Ok(out_bytes) => {
            use base64::Engine;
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

    env.new_string(json)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[cfg(target_os = "android")]
fn error_json(env: &mut JNIEnv<'_>, msg: &str) -> jstring {
    let s = serde_json::json!({ "ok": false, "error": msg }).to_string();
    env.new_string(s)
        .map(|js| js.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

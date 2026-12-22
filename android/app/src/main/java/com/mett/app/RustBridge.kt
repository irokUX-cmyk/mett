package com.mett.app

import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject

data class FileInfo(
    val format: String,
    val mimeType: String,
    val mediaKind: String = "image",
    val fileSizeBytes: Long,
    val width: Int?,
    val height: Int?,
    val durationSeconds: Double? = null,
    val hasExif: Boolean,
    val hasIptc: Boolean,
    val hasXmp: Boolean,
    val hasVideoMeta: Boolean = false,
    val hasGps: Boolean,
) {
    val isVideo: Boolean get() = mediaKind == "video" || format == "MP4" || format == "MOV"
}

data class MetadataTag(
    val key: String,
    val label: String,
    val group: String,
    val value: String,
    val editable: Boolean,
    val privacyFlag: String?,
)

data class C2paReport(
    val detected: Boolean,
    val readOnly: Boolean,
    val statusLabel: String,
    val sources: List<String>,
    val details: List<String>,
)

data class ImageReport(
    val fileInfo: FileInfo,
    val exifTags: List<MetadataTag>,
    val iptcTags: List<MetadataTag>,
    val xmpTags: List<MetadataTag>,
    val videoTags: List<MetadataTag> = emptyList(),
    val rawXmp: String?,
    val c2pa: C2paReport,
    val warnings: List<String>,
)

data class StripOptions(
    val removeGps: Boolean = false,
    val removeAllExif: Boolean = false,
    val removeAllIptc: Boolean = false,
    val removeAllXmp: Boolean = false,
    val removeAllVideoMeta: Boolean = false,
)

data class TagEdit(
    val key: String,
    /** null means delete the tag */
    val value: String?,
)

data class EditRequest(
    val strip: StripOptions = StripOptions(),
    val exifEdits: List<TagEdit> = emptyList(),
    val iptcEdits: List<TagEdit> = emptyList(),
    val xmpEdits: List<TagEdit> = emptyList(),
    val videoEdits: List<TagEdit> = emptyList(),
    val rawXmpOverride: String? = null,
) {
    fun toJsonString(): String {
        val obj = JSONObject()
        obj.put(
            "strip",
            JSONObject()
                .put("remove_gps", strip.removeGps)
                .put("remove_all_exif", strip.removeAllExif)
                .put("remove_all_iptc", strip.removeAllIptc)
                .put("remove_all_xmp", strip.removeAllXmp)
                .put("remove_all_video_meta", strip.removeAllVideoMeta)
        )
        obj.put("exif_edits", editsToJson(exifEdits))
        obj.put("iptc_edits", editsToJson(iptcEdits))
        obj.put("xmp_edits", editsToJson(xmpEdits))
        obj.put("video_edits", editsToJson(videoEdits))
        if (rawXmpOverride != null) {
            obj.put("raw_xmp_override", rawXmpOverride)
        }
        return obj.toString()
    }

    private fun editsToJson(list: List<TagEdit>): JSONArray {
        val arr = JSONArray()
        for (edit in list) {
            val item = JSONObject().put("key", edit.key)
            if (edit.value == null) {
                item.put("value", JSONObject.NULL)
            } else {
                item.put("value", edit.value)
            }
            arr.put(item)
        }
        return arr
    }
}

sealed class ApplyEditsOutcome {
    data class Success(
        val bytes: ByteArray? = null,
        val outputPath: String? = null,
        val message: String,
        val report: ImageReport?,
    ) : ApplyEditsOutcome()

    data class Failure(val error: String) : ApplyEditsOutcome()
}

object RustBridge {
    init {
        System.loadLibrary("mett_core")
    }

    private external fun nativeInspectImage(bytes: ByteArray): String
    private external fun nativeApplyEdits(bytes: ByteArray, editsJson: String): String
    private external fun nativeInspectFile(path: String): String
    private external fun nativeApplyEditsFile(inputPath: String, outputPath: String, editsJson: String): String

    fun inspectImage(bytes: ByteArray): Result<ImageReport> = runCatching {
        val raw = nativeInspectImage(bytes)
        val obj = JSONObject(raw)
        if (obj.has("error")) {
            throw IllegalStateException(obj.optString("error", "Unknown inspect error"))
        }
        parseReport(obj)
    }

    fun inspectFile(path: String): Result<ImageReport> = runCatching {
        val raw = nativeInspectFile(path)
        val obj = JSONObject(raw)
        if (obj.has("error")) {
            throw IllegalStateException(obj.optString("error", "Unknown inspect error"))
        }
        parseReport(obj)
    }

    fun applyEdits(bytes: ByteArray, request: EditRequest): ApplyEditsOutcome {
        return try {
            val raw = nativeApplyEdits(bytes, request.toJsonString())
            val obj = JSONObject(raw)
            if (!obj.optBoolean("ok", false)) {
                return ApplyEditsOutcome.Failure(obj.optString("error", "Edit failed"))
            }
            val b64 = obj.getString("bytes_base64")
            val outBytes = Base64.decode(b64, Base64.DEFAULT)
            val reportObj = obj.optJSONObject("report")
            val report = reportObj?.let { parseReport(it) }
            ApplyEditsOutcome.Success(
                bytes = outBytes,
                message = obj.optString("message", "Saved copy."),
                report = report,
            )
        } catch (t: Throwable) {
            ApplyEditsOutcome.Failure(t.message ?: "Unexpected error")
        }
    }

    fun applyEditsFile(inputPath: String, outputPath: String, request: EditRequest): ApplyEditsOutcome {
        return try {
            val raw = nativeApplyEditsFile(inputPath, outputPath, request.toJsonString())
            val obj = JSONObject(raw)
            if (!obj.optBoolean("ok", false)) {
                return ApplyEditsOutcome.Failure(obj.optString("error", "Edit failed"))
            }
            val reportObj = obj.optJSONObject("report")
            val report = reportObj?.let { parseReport(it) }
            ApplyEditsOutcome.Success(
                outputPath = outputPath,
                message = obj.optString("message", "Saved copy."),
                report = report,
            )
        } catch (t: Throwable) {
            ApplyEditsOutcome.Failure(t.message ?: "Unexpected error")
        }
    }

    private fun parseReport(obj: JSONObject): ImageReport {
        val fi = obj.getJSONObject("file_info")
        val fileInfo = FileInfo(
            format = fi.optString("format", "UNKNOWN"),
            mimeType = fi.optString("mime_type", "application/octet-stream"),
            mediaKind = fi.optString("media_kind", "image"),
            fileSizeBytes = fi.optLong("file_size_bytes", 0L),
            width = if (fi.isNull("width")) null else fi.optInt("width"),
            height = if (fi.isNull("height")) null else fi.optInt("height"),
            durationSeconds = if (fi.isNull("duration_seconds")) null else fi.optDouble("duration_seconds"),
            hasExif = fi.optBoolean("has_exif", false),
            hasIptc = fi.optBoolean("has_iptc", false),
            hasXmp = fi.optBoolean("has_xmp", false),
            hasVideoMeta = fi.optBoolean("has_video_meta", false),
            hasGps = fi.optBoolean("has_gps", false),
        )

        val c = obj.getJSONObject("c2pa")
        val c2pa = C2paReport(
            detected = c.optBoolean("detected", false),
            readOnly = c.optBoolean("read_only", true),
            statusLabel = c.optString("status_label", "Unknown"),
            sources = parseStringArray(c.optJSONArray("sources")),
            details = parseStringArray(c.optJSONArray("details")),
        )

        return ImageReport(
            fileInfo = fileInfo,
            exifTags = parseTags(obj.optJSONArray("exif_tags")),
            iptcTags = parseTags(obj.optJSONArray("iptc_tags")),
            xmpTags = parseTags(obj.optJSONArray("xmp_tags")),
            videoTags = parseTags(obj.optJSONArray("video_tags")),
            rawXmp = if (obj.isNull("raw_xmp")) null else obj.optString("raw_xmp"),
            c2pa = c2pa,
            warnings = parseStringArray(obj.optJSONArray("warnings")),
        )
    }

    private fun parseTags(arr: JSONArray?): List<MetadataTag> {
        if (arr == null) return emptyList()
        val out = ArrayList<MetadataTag>(arr.length())
        for (i in 0 until arr.length()) {
            val t = arr.getJSONObject(i)
            out.add(
                MetadataTag(
                    key = t.getString("key"),
                    label = t.getString("label"),
                    group = t.getString("group"),
                    value = t.optString("value", ""),
                    editable = t.optBoolean("editable", false),
                    privacyFlag = if (t.isNull("privacy_flag")) null else t.optString("privacy_flag"),
                )
            )
        }
        return out
    }

    private fun parseStringArray(arr: JSONArray?): List<String> {
        if (arr == null) return emptyList()
        val out = ArrayList<String>(arr.length())
        for (i in 0 until arr.length()) {
            out.add(arr.optString(i, ""))
        }
        return out
    }
}

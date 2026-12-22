import Foundation

struct FileInfo: Codable {
    let format: String
    let mimeType: String
    let mediaKind: String
    let fileSizeBytes: UInt64
    let width: Int?
    let height: Int?
    let durationSeconds: Double?
    let hasExif: Bool
    let hasIptc: Bool
    let hasXmp: Bool
    let hasVideoMeta: Bool
    let hasGps: Bool

    var isVideo: Bool {
        mediaKind == "video" || format == "MP4" || format == "MOV"
    }

    enum CodingKeys: String, CodingKey {
        case format
        case mimeType = "mime_type"
        case mediaKind = "media_kind"
        case fileSizeBytes = "file_size_bytes"
        case width
        case height
        case durationSeconds = "duration_seconds"
        case hasExif = "has_exif"
        case hasIptc = "has_iptc"
        case hasXmp = "has_xmp"
        case hasVideoMeta = "has_video_meta"
        case hasGps = "has_gps"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        format = try c.decode(String.self, forKey: .format)
        mimeType = try c.decode(String.self, forKey: .mimeType)
        mediaKind = try c.decodeIfPresent(String.self, forKey: .mediaKind) ?? "image"
        fileSizeBytes = try c.decode(UInt64.self, forKey: .fileSizeBytes)
        width = try c.decodeIfPresent(Int.self, forKey: .width)
        height = try c.decodeIfPresent(Int.self, forKey: .height)
        durationSeconds = try c.decodeIfPresent(Double.self, forKey: .durationSeconds)
        hasExif = try c.decode(Bool.self, forKey: .hasExif)
        hasIptc = try c.decode(Bool.self, forKey: .hasIptc)
        hasXmp = try c.decode(Bool.self, forKey: .hasXmp)
        hasVideoMeta = try c.decodeIfPresent(Bool.self, forKey: .hasVideoMeta) ?? false
        hasGps = try c.decode(Bool.self, forKey: .hasGps)
    }
}

struct MetadataTag: Codable, Identifiable {
    var id: String { "\(key):\(value.hashValue)" }
    let key: String
    let label: String
    let group: String
    let value: String
    let editable: Bool
    let privacyFlag: String?

    enum CodingKeys: String, CodingKey {
        case key, label, group, value, editable
        case privacyFlag = "privacy_flag"
    }
}

struct C2paReport: Codable {
    let detected: Bool
    let readOnly: Bool
    let statusLabel: String
    let sources: [String]
    let details: [String]

    enum CodingKeys: String, CodingKey {
        case detected
        case readOnly = "read_only"
        case statusLabel = "status_label"
        case sources, details
    }
}

struct ImageReport: Codable {
    let fileInfo: FileInfo
    let exifTags: [MetadataTag]
    let iptcTags: [MetadataTag]
    let xmpTags: [MetadataTag]
    let videoTags: [MetadataTag]
    let rawXmp: String?
    let c2pa: C2paReport
    let warnings: [String]

    enum CodingKeys: String, CodingKey {
        case fileInfo = "file_info"
        case exifTags = "exif_tags"
        case iptcTags = "iptc_tags"
        case xmpTags = "xmp_tags"
        case videoTags = "video_tags"
        case rawXmp = "raw_xmp"
        case c2pa, warnings
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        fileInfo = try c.decode(FileInfo.self, forKey: .fileInfo)
        exifTags = try c.decodeIfPresent([MetadataTag].self, forKey: .exifTags) ?? []
        iptcTags = try c.decodeIfPresent([MetadataTag].self, forKey: .iptcTags) ?? []
        xmpTags = try c.decodeIfPresent([MetadataTag].self, forKey: .xmpTags) ?? []
        videoTags = try c.decodeIfPresent([MetadataTag].self, forKey: .videoTags) ?? []
        rawXmp = try c.decodeIfPresent(String.self, forKey: .rawXmp)
        c2pa = try c.decode(C2paReport.self, forKey: .c2pa)
        warnings = try c.decodeIfPresent([String].self, forKey: .warnings) ?? []
    }
}

struct StripOptions: Codable {
    var removeGps: Bool = false
    var removeAllExif: Bool = false
    var removeAllIptc: Bool = false
    var removeAllXmp: Bool = false
    var removeAllVideoMeta: Bool = false

    enum CodingKeys: String, CodingKey {
        case removeGps = "remove_gps"
        case removeAllExif = "remove_all_exif"
        case removeAllIptc = "remove_all_iptc"
        case removeAllXmp = "remove_all_xmp"
        case removeAllVideoMeta = "remove_all_video_meta"
    }
}

struct TagEdit: Codable {
    let key: String
    let value: String?
}

struct EditRequest: Codable {
    var strip: StripOptions = StripOptions()
    var exifEdits: [TagEdit] = []
    var iptcEdits: [TagEdit] = []
    var xmpEdits: [TagEdit] = []
    var videoEdits: [TagEdit] = []
    var rawXmpOverride: String? = nil

    enum CodingKeys: String, CodingKey {
        case strip
        case exifEdits = "exif_edits"
        case iptcEdits = "iptc_edits"
        case xmpEdits = "xmp_edits"
        case videoEdits = "video_edits"
        case rawXmpOverride = "raw_xmp_override"
    }
}

private struct EditResponse: Codable {
    let ok: Bool
    let error: String?
    let bytesBase64: String?
    let message: String?
    let report: ImageReport?

    enum CodingKeys: String, CodingKey {
        case ok, error, message, report
        case bytesBase64 = "bytes_base64"
    }
}

private struct ErrorEnvelope: Codable {
    let error: String
}

enum RustBridgeError: LocalizedError {
    case message(String)
    var errorDescription: String? {
        switch self {
        case .message(let m): return m
        }
    }
}

enum RustBridge {
    static func inspectImage(_ data: Data) throws -> ImageReport {
        let jsonString: String = data.withUnsafeBytes { rawBuf in
            guard let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress else {
                return "{\"error\":\"Empty media buffer.\"}"
            }
            guard let cStr = mett_inspect_image(ptr, data.count) else {
                return "{\"error\":\"Null response from Rust core.\"}"
            }
            defer { mett_free_string(cStr) }
            return String(cString: cStr)
        }

        return try decodeReport(from: jsonString)
    }

    static func inspectFile(_ url: URL) throws -> ImageReport {
        let jsonString: String = url.path.withCString { cPath in
            guard let cStr = mett_inspect_file(cPath) else {
                return "{\"error\":\"Null response from Rust core.\"}"
            }
            defer { mett_free_string(cStr) }
            return String(cString: cStr)
        }
        return try decodeReport(from: jsonString)
    }

    static func applyEdits(_ data: Data, request: EditRequest) throws -> (Data, ImageReport?, String) {
        let reqData = try JSONEncoder().encode(request)
        guard let reqJson = String(data: reqData, encoding: .utf8) else {
            throw RustBridgeError.message("Failed to encode edit request.")
        }

        let jsonString: String = data.withUnsafeBytes { rawBuf in
            guard let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress else {
                return "{\"ok\":false,\"error\":\"Empty media buffer.\"}"
            }
            return reqJson.withCString { cJson in
                guard let cStr = mett_apply_edits(ptr, data.count, cJson) else {
                    return "{\"ok\":false,\"error\":\"Null response from Rust core.\"}"
                }
                defer { mett_free_string(cStr) }
                return String(cString: cStr)
            }
        }

        let resp = try JSONDecoder().decode(EditResponse.self, from: Data(jsonString.utf8))
        guard resp.ok, let b64 = resp.bytesBase64, let outData = Data(base64Encoded: b64) else {
            throw RustBridgeError.message(resp.error ?? "Failed to apply edits.")
        }
        return (outData, resp.report, resp.message ?? "Saved copy.")
    }

    static func applyEditsFile(inputURL: URL, outputURL: URL, request: EditRequest) throws -> (ImageReport?, String) {
        let reqData = try JSONEncoder().encode(request)
        guard let reqJson = String(data: reqData, encoding: .utf8) else {
            throw RustBridgeError.message("Failed to encode edit request.")
        }

        let jsonString: String = inputURL.path.withCString { cIn in
            outputURL.path.withCString { cOut in
                reqJson.withCString { cJson in
                    guard let cStr = mett_apply_edits_file(cIn, cOut, cJson) else {
                        return "{\"ok\":false,\"error\":\"Null response from Rust core.\"}"
                    }
                    defer { mett_free_string(cStr) }
                    return String(cString: cStr)
                }
            }
        }

        let resp = try JSONDecoder().decode(EditResponse.self, from: Data(jsonString.utf8))
        guard resp.ok else {
            throw RustBridgeError.message(resp.error ?? "Failed to apply edits.")
        }
        return (resp.report, resp.message ?? "Saved copy.")
    }

    private static func decodeReport(from jsonString: String) throws -> ImageReport {
        let jsonData = Data(jsonString.utf8)
        let decoder = JSONDecoder()
        if let err = try? decoder.decode(ErrorEnvelope.self, from: jsonData) {
            throw RustBridgeError.message(err.error)
        }
        return try decoder.decode(ImageReport.self, from: jsonData)
    }
}

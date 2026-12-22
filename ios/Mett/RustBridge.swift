import Foundation

struct FileInfo: Codable {
    let format: String
    let mimeType: String
    let fileSizeBytes: UInt64
    let width: Int?
    let height: Int?
    let hasExif: Bool
    let hasIptc: Bool
    let hasXmp: Bool
    let hasGps: Bool

    enum CodingKeys: String, CodingKey {
        case format
        case mimeType = "mime_type"
        case fileSizeBytes = "file_size_bytes"
        case width
        case height
        case hasExif = "has_exif"
        case hasIptc = "has_iptc"
        case hasXmp = "has_xmp"
        case hasGps = "has_gps"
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
    let rawXmp: String?
    let c2pa: C2paReport
    let warnings: [String]

    enum CodingKeys: String, CodingKey {
        case fileInfo = "file_info"
        case exifTags = "exif_tags"
        case iptcTags = "iptc_tags"
        case xmpTags = "xmp_tags"
        case rawXmp = "raw_xmp"
        case c2pa, warnings
    }
}

struct StripOptions: Codable {
    var removeGps: Bool = false
    var removeAllExif: Bool = false
    var removeAllIptc: Bool = false
    var removeAllXmp: Bool = false

    enum CodingKeys: String, CodingKey {
        case removeGps = "remove_gps"
        case removeAllExif = "remove_all_exif"
        case removeAllIptc = "remove_all_iptc"
        case removeAllXmp = "remove_all_xmp"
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
    var rawXmpOverride: String? = nil

    enum CodingKeys: String, CodingKey {
        case strip
        case exifEdits = "exif_edits"
        case iptcEdits = "iptc_edits"
        case xmpEdits = "xmp_edits"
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
                return "{\"error\":\"Empty image buffer.\"}"
            }
            guard let cStr = mett_inspect_image(ptr, data.count) else {
                return "{\"error\":\"Null response from Rust core.\"}"
            }
            defer { mett_free_string(cStr) }
            return String(cString: cStr)
        }

        let jsonData = Data(jsonString.utf8)
        let decoder = JSONDecoder()
        if let err = try? decoder.decode(ErrorEnvelope.self, from: jsonData) {
            throw RustBridgeError.message(err.error)
        }
        return try decoder.decode(ImageReport.self, from: jsonData)
    }

    static func applyEdits(_ data: Data, request: EditRequest) throws -> (Data, ImageReport?, String) {
        let reqData = try JSONEncoder().encode(request)
        guard let reqJson = String(data: reqData, encoding: .utf8) else {
            throw RustBridgeError.message("Failed to encode edit request.")
        }

        let jsonString: String = data.withUnsafeBytes { rawBuf in
            guard let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress else {
                return "{\"ok\":false,\"error\":\"Empty image buffer.\"}"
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
}

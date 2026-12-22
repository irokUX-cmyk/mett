import AVFoundation
import Photos
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

private struct MediaFileTransferable: Transferable {
    let url: URL
    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(contentType: .movie) { movie in
            SentTransferredFile(movie.url)
        } importing: { received in
            let ext = received.file.pathExtension.isEmpty ? "mov" : received.file.pathExtension
            let dest = FileManager.default.temporaryDirectory
                .appendingPathComponent("mett_in_\(UUID().uuidString).\(ext)")
            try FileManager.default.copyItem(at: received.file, to: dest)
            return Self(url: dest)
        }
    }
}

private enum InspectorTab: String, CaseIterable, Identifiable {
    case overview = "Overview"
    case exif = "EXIF"
    case iptc = "IPTC"
    case video = "Video"
    case xmp = "XMP"
    var id: String { rawValue }
}

private let commonVideoFields: [(String, String)] = [
    ("mp4:title", "Title (iTunes ©nam)"),
    ("mp4:artist", "Artist / Author (©ART)"),
    ("mp4:album", "Album (©alb)"),
    ("mp4:date", "Creation Date (©day)"),
    ("mp4:encoder", "Encoder / Software (©too)"),
    ("mp4:copyright", "Copyright (©cpy)"),
    ("mp4:description", "Description (desc)"),
    ("mp4:comment", "Comment (©cmt)"),
    ("qt:com.apple.quicktime.title", "QuickTime Title"),
    ("qt:com.apple.quicktime.author", "QuickTime Author"),
    ("qt:com.apple.quicktime.copyright", "QuickTime Copyright"),
    ("qt:com.apple.quicktime.description", "QuickTime Description"),
    ("qt:com.apple.quicktime.make", "QuickTime Make"),
    ("qt:com.apple.quicktime.model", "QuickTime Model"),
    ("qt:com.apple.quicktime.software", "QuickTime Software"),
    ("qt:com.apple.quicktime.creationdate", "QuickTime Creation Date"),
]

private let commonExifFields: [(String, String)] = [
    ("ifd0:0x013b", "Artist / Author"),
    ("ifd0:0x8298", "Copyright"),
    ("ifd0:0x010e", "Image Description"),
    ("ifd0:0x0131", "Software"),
    ("ifd0:0x010f", "Camera Make"),
    ("ifd0:0x0110", "Camera Model"),
    ("exif:0x9003", "Date/Time Original"),
    ("exif:0xa434", "Lens Model"),
]

private let commonIptcFields: [(String, String)] = [
    ("iptc:2:5", "Object Name / Title"),
    ("iptc:2:80", "By-line / Author"),
    ("iptc:2:25", "Keywords (comma-separated)"),
    ("iptc:2:116", "Copyright Notice"),
    ("iptc:2:110", "Credit"),
    ("iptc:2:115", "Source"),
    ("iptc:2:90", "City"),
    ("iptc:2:101", "Country"),
    ("iptc:2:120", "Caption / Abstract"),
]

private let commonXmpFields: [(String, String)] = [
    ("xmp:dc:title", "Title (dc:title)"),
    ("xmp:dc:creator", "Creator (dc:creator)"),
    ("xmp:dc:description", "Description (dc:description)"),
    ("xmp:dc:rights", "Rights / Copyright (dc:rights)"),
    ("xmp:dc:subject", "Keywords (dc:subject)"),
    ("xmp:xmp:CreatorTool", "Creator Tool"),
    ("xmp:photoshop:Credit", "Credit"),
    ("xmp:photoshop:City", "City"),
    ("xmp:photoshop:Country", "Country"),
]

private struct BatchItemState: Identifiable {
    let id: Int
    let pickerItem: PhotosPickerItem
    let label: String
    let isVideo: Bool
    var status: String = "Ready"
    var isDone: Bool = false
    var isError: Bool = false
}

struct ContentView: View {
    @State private var pickerItem: PhotosPickerItem?
    @State private var batchPickerItems: [PhotosPickerItem] = []
    @State private var batchItems: [BatchItemState] = []
    @State private var batchStripOptions = StripOptions(removeGps: true)
    @State private var isBatchRunning = false
    @State private var batchCompleted = 0
    @State private var batchFailed = 0
    @State private var batchFinished = false

    @State private var mediaFileURL: URL?
    @State private var previewImage: UIImage?
    @State private var report: ImageReport?
    @State private var isLoading = false
    @State private var selectedTab: InspectorTab = .overview
    @State private var searchQuery = ""
    @State private var statusMessage: String?
    @State private var errorMessage: String?

    @State private var pendingExifEdits: [String: String?] = [:]
    @State private var pendingIptcEdits: [String: String?] = [:]
    @State private var pendingXmpEdits: [String: String?] = [:]
    @State private var pendingVideoEdits: [String: String?] = [:]
    @State private var rawXmpOverride: String?
    @State private var stripOptions = StripOptions()

    @State private var showCleanSheet = false
    @State private var showRawXmpSheet = false
    @State private var editingTag: MetadataTag?
    @State private var addingForTab: InspectorTab?

    private let bg = Color(red: 0.043, green: 0.055, blue: 0.078)
    private let surface = Color(red: 0.075, green: 0.094, blue: 0.133)
    private let accent = Color(red: 0.220, green: 0.741, blue: 0.973)

    private var pendingCount: Int {
        pendingExifEdits.count
            + pendingIptcEdits.count
            + pendingXmpEdits.count
            + pendingVideoEdits.count
            + (rawXmpOverride != nil ? 1 : 0)
            + (stripOptions.removeGps ? 1 : 0)
            + (stripOptions.removeAllExif ? 1 : 0)
            + (stripOptions.removeAllIptc ? 1 : 0)
            + (stripOptions.removeAllXmp ? 1 : 0)
            + (stripOptions.removeAllVideoMeta ? 1 : 0)
    }

    private func visibleTabs(for report: ImageReport) -> [InspectorTab] {
        if report.fileInfo.isVideo {
            return [.overview, .video, .xmp]
        } else {
            return [.overview, .exif, .iptc, .xmp]
        }
    }

    var body: some View {
        NavigationStack {
            ZStack {
                bg.ignoresSafeArea()

                if !batchItems.isEmpty {
                    batchExportView
                } else if let report {
                    VStack(spacing: 0) {
                        headerCard(report)
                        Picker("Section", selection: $selectedTab) {
                            ForEach(visibleTabs(for: report)) { tab in
                                Text(tab.rawValue).tag(tab)
                            }
                        }
                        .pickerStyle(.segmented)
                        .padding(.horizontal)
                        .padding(.vertical, 8)

                        tabBody(report)

                        if pendingCount > 0 {
                            saveBar
                        }
                    }
                } else {
                    emptyHome
                }

                if isLoading {
                    Color.black.opacity(0.45).ignoresSafeArea()
                    ProgressView()
                        .tint(accent)
                        .scaleEffect(1.2)
                }
            }
            .navigationTitle("Mett")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if !batchItems.isEmpty {
                    if !isBatchRunning {
                        ToolbarItem(placement: .topBarTrailing) {
                            Button {
                                clearBatch()
                            } label: {
                                Image(systemName: "xmark")
                                    .foregroundStyle(.white)
                            }
                        }
                    }
                } else if report != nil {
                    ToolbarItem(placement: .topBarTrailing) {
                        PhotosPicker(
                            selection: $batchPickerItems,
                            matching: .any(of: [.images, .videos]),
                            photoLibrary: .shared()
                        ) {
                            Image(systemName: "square.stack.3d.up")
                                .foregroundStyle(.white)
                        }
                    }
                    ToolbarItem(placement: .topBarTrailing) {
                        Button {
                            showCleanSheet = true
                        } label: {
                            Image(systemName: "sparkles")
                                .foregroundStyle(.white)
                        }
                    }
                    ToolbarItem(placement: .topBarTrailing) {
                        PhotosPicker(selection: $pickerItem, matching: .any(of: [.images, .videos])) {
                            Image(systemName: "photo.badge.plus")
                                .foregroundStyle(accent)
                        }
                    }
                }
            }
            .onChange(of: pickerItem) { newItem in
                guard let newItem else { return }
                loadSelectedMedia(newItem)
            }
            .onChange(of: batchPickerItems) { newItems in
                guard !newItems.isEmpty else { return }
                loadBatchSelection(newItems)
            }
            .sheet(isPresented: $showCleanSheet) {
                if let report {
                    cleanSheet(report)
                }
            }
            .sheet(item: $editingTag) { tag in
                EditTagSheet(tag: tag) { newVal in
                    if tag.key.hasPrefix("iptc:") {
                        pendingIptcEdits[tag.key] = newVal
                    } else if tag.key.hasPrefix("xmp:") {
                        pendingXmpEdits[tag.key] = newVal
                    } else if tag.key.hasPrefix("mp4:") || tag.key.hasPrefix("qt:") {
                        pendingVideoEdits[tag.key] = newVal
                    } else {
                        pendingExifEdits[tag.key] = newVal
                    }
                }
            }
            .sheet(item: $addingForTab) { tab in
                let options: [(String, String)] = switch tab {
                case .exif: commonExifFields
                case .iptc: commonIptcFields
                case .video: commonVideoFields
                case .xmp: commonXmpFields
                case .overview: []
                }
                AddTagSheet(title: "Add \(tab.rawValue) Tag", options: options) { key, value in
                    switch tab {
                    case .exif: pendingExifEdits[key] = value
                    case .iptc: pendingIptcEdits[key] = value
                    case .video: pendingVideoEdits[key] = value
                    case .xmp: pendingXmpEdits[key] = value
                    case .overview: break
                    }
                }
            }
            .sheet(isPresented: $showRawXmpSheet) {
                RawXmpSheet(initialXml: rawXmpOverride ?? report?.rawXmp ?? "") { xml in
                    rawXmpOverride = xml
                }
            }
            .alert("Notice", isPresented: Binding(
                get: { statusMessage != nil || errorMessage != nil },
                set: { if !$0 { statusMessage = nil; errorMessage = nil } }
            )) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(errorMessage ?? statusMessage ?? "")
            }
        }
    }

    private var emptyHome: some View {
        VStack(spacing: 20) {
            RoundedRectangle(cornerRadius: 24)
                .fill(accent.opacity(0.14))
                .frame(width: 84, height: 84)
                .overlay(
                    RoundedRectangle(cornerRadius: 24)
                        .stroke(accent.opacity(0.4), lineWidth: 1)
                )
                .overlay(
                    Image(systemName: "photo.badge.magnifyingglass")
                        .font(.system(size: 36))
                        .foregroundStyle(accent)
                )

            Text("Inspect before you share")
                .font(.title.bold())
                .foregroundStyle(.white)

            Text("View and edit EXIF, IPTC, XMP, and MP4/MOV video tags locally on your iPhone—with a read-only C2PA check powered by Rust.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 28)

            HStack(spacing: 8) {
                ForEach(["JPEG", "PNG", "WebP", "MP4", "MOV"], id: \.self) { label in
                    Text(label)
                        .font(.caption.weight(.medium))
                        .foregroundStyle(.secondary)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(surface)
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                }
            }

            VStack(spacing: 10) {
                PhotosPicker(selection: $pickerItem, matching: .any(of: [.images, .videos])) {
                    Label("Pick Image or Video", systemImage: "photo.on.rectangle")
                        .font(.headline)
                        .foregroundStyle(Color.black)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 15)
                        .background(accent)
                        .clipShape(RoundedRectangle(cornerRadius: 14))
                }

                PhotosPicker(
                    selection: $batchPickerItems,
                    matching: .any(of: [.images, .videos]),
                    photoLibrary: .shared()
                ) {
                    Label("Batch Clean & Export", systemImage: "square.stack.3d.up")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(accent)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 13)
                        .background(surface)
                        .overlay(
                            RoundedRectangle(cornerRadius: 14)
                                .stroke(accent.opacity(0.55), lineWidth: 1)
                        )
                        .clipShape(RoundedRectangle(cornerRadius: 14))
                }
            }
            .padding(.horizontal, 28)
            .padding(.top, 12)

            Text("No uploads • Originals are never overwritten")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    private var batchExportView: some View {
        let total = batchItems.count
        let done = batchCompleted + batchFailed
        let progress = total > 0 ? Double(done) / Double(total) : 0.0

        return VStack(spacing: 0) {
            List {
                Section {
                    Text("Applies the selected clean options to every selected image and video and saves new copies to your Photos library. C2PA remains untouched.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    if isBatchRunning || batchFinished {
                        VStack(alignment: .leading, spacing: 6) {
                            ProgressView(value: progress)
                                .tint(accent)
                            Text(isBatchRunning
                                 ? "Processing \(done) of \(total)..."
                                 : "Done: \(batchCompleted) exported" + (batchFailed > 0 ? ", \(batchFailed) failed" : ""))
                                .font(.caption.weight(.semibold))
                                .foregroundStyle(batchFailed > 0 && batchFinished ? .yellow : .green)
                        }
                        .padding(.vertical, 4)
                    }
                } header: {
                    Text("Batch Clean & Export (\(total))")
                }
                .listRowBackground(surface)

                Section("Clean Options") {
                    Toggle("Remove GPS Location", isOn: $batchStripOptions.removeGps)
                    Toggle("Remove All EXIF (Images)", isOn: $batchStripOptions.removeAllExif)
                    Toggle("Remove All IPTC (JPEG)", isOn: $batchStripOptions.removeAllIptc)
                    Toggle("Remove All Video Metadata (MP4/MOV)", isOn: $batchStripOptions.removeAllVideoMeta)
                    Toggle("Remove All XMP (All Media)", isOn: $batchStripOptions.removeAllXmp)
                }
                .disabled(isBatchRunning)
                .listRowBackground(surface)

                Section {
                    ForEach(batchItems) { item in
                        HStack(spacing: 10) {
                            Image(systemName: item.isVideo ? "video.fill" : "photo.fill")
                                .foregroundStyle(accent)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.label)
                                    .font(.subheadline.weight(.medium))
                                Text(item.status)
                                    .font(.caption)
                                    .foregroundStyle(item.isError ? .red : (item.isDone ? .green : .secondary))
                            }
                            Spacer()
                            if item.isError {
                                Image(systemName: "exclamationmark.circle.fill")
                                    .foregroundStyle(.red)
                            } else if item.isDone {
                                Image(systemName: "checkmark.circle.fill")
                                    .foregroundStyle(.green)
                            }
                        }
                    }
                } header: {
                    HStack {
                        Text("Selected Media")
                        Spacer()
                        if !isBatchRunning {
                            PhotosPicker(
                                selection: $batchPickerItems,
                                matching: .any(of: [.images, .videos]),
                                photoLibrary: .shared()
                            ) {
                                Text("Reselect")
                                    .font(.caption.weight(.semibold))
                                    .foregroundStyle(accent)
                            }
                        }
                    }
                }
                .listRowBackground(surface)
            }
            .scrollContentBackground(.hidden)

            HStack(spacing: 12) {
                Button(batchFinished ? "Done" : "Cancel") {
                    clearBatch()
                }
                .foregroundStyle(.secondary)
                .disabled(isBatchRunning)

                Button {
                    runBatchExport()
                } label: {
                    Text(isBatchRunning
                         ? "Exporting..."
                         : (batchFinished ? "Export Again (\(total))" : "Clean & Export All (\(total))"))
                        .font(.headline)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 12)
                }
                .buttonStyle(.borderedProminent)
                .tint(accent)
                .foregroundStyle(.black)
                .disabled(isBatchRunning || total == 0)
            }
            .padding()
            .background(surface)
        }
    }

    private func loadBatchSelection(_ items: [PhotosPickerItem]) {
        batchItems = items.enumerated().map { idx, item in
            let isVideo = item.supportedContentTypes.contains { $0.conforms(to: .movie) }
            return BatchItemState(
                id: idx,
                pickerItem: item,
                label: isVideo ? "Video \(idx + 1)" : "Image \(idx + 1)",
                isVideo: isVideo
            )
        }
        batchCompleted = 0
        batchFailed = 0
        batchFinished = false
        isBatchRunning = false
    }

    private func runBatchExport() {
        guard !batchItems.isEmpty, !isBatchRunning else { return }
        let itemsSnapshot = batchItems
        let req = EditRequest(strip: batchStripOptions)

        isBatchRunning = true
        batchCompleted = 0
        batchFailed = 0
        batchFinished = false
        for idx in batchItems.indices {
            batchItems[idx].status = "Waiting..."
            batchItems[idx].isDone = false
            batchItems[idx].isError = false
        }

        Task {
            for (idx, entry) in itemsSnapshot.enumerated() {
                await MainActor.run {
                    if idx < batchItems.count { batchItems[idx].status = "Processing..." }
                }

                var inURL: URL?
                var outURL: URL?
                do {
                    if entry.isVideo {
                        guard let movie = try await entry.pickerItem.loadTransferable(type: MediaFileTransferable.self) else {
                            throw RustBridgeError.message("Could not read video.")
                        }
                        inURL = movie.url
                    } else {
                        guard let data = try await entry.pickerItem.loadTransferable(type: Data.self) else {
                            throw RustBridgeError.message("Could not read image.")
                        }
                        let tmp = FileManager.default.temporaryDirectory
                            .appendingPathComponent("mett_bin_\(UUID().uuidString).bin")
                        try data.write(to: tmp)
                        inURL = tmp
                    }

                    guard let src = inURL else { continue }
                    let parsed = try RustBridge.inspectFile(src)
                    let ext = switch parsed.fileInfo.mimeType {
                    case "image/png": "png"
                    case "image/webp": "webp"
                    case "video/mp4": "mp4"
                    case "video/quicktime": "mov"
                    default: "jpg"
                    }
                    let dst = FileManager.default.temporaryDirectory
                        .appendingPathComponent("mett_bout_\(UUID().uuidString).\(ext)")
                    outURL = dst

                    _ = try RustBridge.applyEditsFile(inputURL: src, outputURL: dst, request: req)
                    try await saveToPhotos(fileURL: dst, isVideo: parsed.fileInfo.isVideo)

                    await MainActor.run {
                        batchCompleted += 1
                        if idx < batchItems.count {
                            batchItems[idx].status = "Saved (\(parsed.fileInfo.format))"
                            batchItems[idx].isDone = true
                            batchItems[idx].isError = false
                        }
                    }
                } catch {
                    await MainActor.run {
                        batchFailed += 1
                        if idx < batchItems.count {
                            batchItems[idx].status = error.localizedDescription
                            batchItems[idx].isDone = true
                            batchItems[idx].isError = true
                        }
                    }
                }

                if let inURL { try? FileManager.default.removeItem(at: inURL) }
                if let outURL { try? FileManager.default.removeItem(at: outURL) }
            }

            await MainActor.run {
                isBatchRunning = false
                batchFinished = true
                statusMessage = "Batch complete: \(batchCompleted) exported"
                    + (batchFailed > 0 ? ", \(batchFailed) failed" : "")
            }
        }
    }

    private func clearBatch() {
        batchItems = []
        batchPickerItems = []
        batchCompleted = 0
        batchFailed = 0
        batchFinished = false
        isBatchRunning = false
    }

    private func headerCard(_ report: ImageReport) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 12) {
                if let previewImage {
                    ZStack {
                        Image(uiImage: previewImage)
                            .resizable()
                            .scaledToFill()
                            .frame(width: 52, height: 52)
                            .clipShape(RoundedRectangle(cornerRadius: 10))
                        if report.fileInfo.isVideo {
                            Image(systemName: "play.circle.fill")
                                .font(.title3)
                                .foregroundStyle(.white.opacity(0.9))
                        }
                    }
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(report.fileInfo.format)
                        .font(.headline)
                    let dims = (report.fileInfo.width != nil && report.fileInfo.height != nil)
                        ? "\(report.fileInfo.width!)×\(report.fileInfo.height!) • " : ""
                    let dur = report.fileInfo.durationSeconds.map { "\(formatDuration($0)) • " } ?? ""
                    Text("\(dims)\(dur)\(formatBytes(report.fileInfo.fileSizeBytes))")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    if report.fileInfo.isVideo {
                        badge("VIDEO", active: report.fileInfo.hasVideoMeta, color: accent)
                    } else {
                        badge("EXIF", active: report.fileInfo.hasExif, color: accent)
                        badge("IPTC", active: report.fileInfo.hasIptc, color: accent)
                    }
                    badge("XMP", active: report.fileInfo.hasXmp, color: accent)
                    if report.fileInfo.hasGps {
                        badge("GPS", active: true, color: .yellow)
                    }
                    badge(
                        report.c2pa.detected ? "C2PA Detected (Read-Only)" : "No C2PA",
                        active: report.c2pa.detected,
                        color: report.c2pa.detected ? .green : .secondary
                    )
                }
            }
        }
        .padding(12)
        .background(surface)
        .clipShape(RoundedRectangle(cornerRadius: 14))
        .padding(.horizontal)
        .padding(.top, 8)
    }

    private func badge(_ text: String, active: Bool, color: Color) -> some View {
        Text(text)
            .font(.caption2.weight(.semibold))
            .foregroundStyle(active ? color : .secondary)
            .padding(.horizontal, 10)
            .padding(.vertical, 4)
            .background(active ? color.opacity(0.15) : Color.white.opacity(0.06))
            .clipShape(Capsule())
    }

    @ViewBuilder
    private func tabBody(_ report: ImageReport) -> some View {
        switch selectedTab {
        case .overview:
            ScrollView {
                VStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Image(systemName: report.c2pa.detected ? "checkmark.seal.fill" : "shield")
                                .foregroundStyle(report.c2pa.detected ? .green : .secondary)
                            Text(report.c2pa.statusLabel)
                                .font(.headline)
                            Spacer()
                            badge("Read-Only", active: true, color: .secondary)
                        }
                        if !report.c2pa.sources.isEmpty {
                            Text("Sources: \(report.c2pa.sources.joined(separator: ", "))")
                                .font(.caption)
                                .foregroundStyle(.green)
                        }
                        ForEach(report.c2pa.details, id: \.self) { line in
                            Text(line)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                    .padding()
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(surface)
                    .clipShape(RoundedRectangle(cornerRadius: 14))

                    HStack(spacing: 10) {
                        if report.fileInfo.isVideo {
                            summaryTile("VIDEO", count: stripOptions.removeAllVideoMeta ? "Cleared" : "\(report.videoTags.count) tags") {
                                selectedTab = .video
                            }
                        } else {
                            summaryTile("EXIF", count: stripOptions.removeAllExif ? "Cleared" : "\(report.exifTags.count) tags") {
                                selectedTab = .exif
                            }
                            summaryTile("IPTC", count: stripOptions.removeAllIptc ? "Cleared" : "\(report.iptcTags.count) tags") {
                                selectedTab = .iptc
                            }
                        }
                        summaryTile("XMP", count: stripOptions.removeAllXmp ? "Cleared" : "\(report.xmpTags.count) tags") {
                            selectedTab = .xmp
                        }
                    }

                    Button {
                        showCleanSheet = true
                    } label: {
                        HStack {
                            Image(systemName: "sparkles")
                                .foregroundStyle(accent)
                            VStack(alignment: .leading) {
                                Text("Selective Privacy Clean")
                                    .font(.headline)
                                    .foregroundStyle(.white)
                                Text(report.fileInfo.isVideo ? "Strip GPS, video metadata, or XMP and save a clean copy" : "Strip GPS, EXIF, IPTC, or XMP and save a clean copy")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                            Spacer()
                            Image(systemName: "chevron.right")
                                .foregroundStyle(.secondary)
                        }
                        .padding()
                        .background(surface)
                        .clipShape(RoundedRectangle(cornerRadius: 14))
                    }
                }
                .padding()
            }

        case .exif:
            tagList(
                tab: .exif,
                tags: mergedTags(report.exifTags, pending: pendingExifEdits),
                canAdd: true
            )

        case .iptc:
            tagList(
                tab: .iptc,
                tags: mergedTags(report.iptcTags, pending: pendingIptcEdits),
                canAdd: report.fileInfo.format == "JPEG"
            )

        case .video:
            tagList(
                tab: .video,
                tags: mergedTags(report.videoTags, pending: pendingVideoEdits),
                canAdd: true
            )

        case .xmp:
            tagList(
                tab: .xmp,
                tags: mergedTags(report.xmpTags, pending: pendingXmpEdits),
                canAdd: true,
                showRawXmpButton: true
            )
        }
    }

    private func summaryTile(_ title: String, count: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(.caption).foregroundStyle(.secondary)
                Text(count).font(.subheadline.bold()).foregroundStyle(.white)
            }
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(surface)
            .clipShape(RoundedRectangle(cornerRadius: 12))
        }
    }

    private func tagList(
        tab: InspectorTab,
        tags: [MetadataTag],
        canAdd: Bool,
        showRawXmpButton: Bool = false
    ) -> some View {
        let filtered = searchQuery.isEmpty ? tags : tags.filter {
            $0.label.localizedCaseInsensitiveContains(searchQuery) ||
            $0.value.localizedCaseInsensitiveContains(searchQuery) ||
            $0.key.localizedCaseInsensitiveContains(searchQuery)
        }

        return List {
            HStack {
                TextField("Filter \(tab.rawValue) tags...", text: $searchQuery)
                    .textFieldStyle(.roundedBorder)
                if canAdd {
                    Button {
                        addingForTab = tab
                    } label: {
                        Image(systemName: "plus.circle.fill")
                            .font(.title2)
                            .foregroundStyle(accent)
                    }
                }
            }
            .listRowBackground(Color.clear)

            if showRawXmpButton {
                Button {
                    showRawXmpSheet = true
                } label: {
                    Label("View / Edit Raw XMP XML", systemImage: "curlybraces")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
                .listRowBackground(Color.clear)
            }

            if filtered.isEmpty {
                Text("No \(tab.rawValue) tags found.")
                    .foregroundStyle(.secondary)
                    .listRowBackground(Color.clear)
            } else {
                ForEach(filtered) { tag in
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(tag.label).font(.subheadline.weight(.semibold))
                            Text(tag.value.isEmpty ? "(empty)" : tag.value)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            Text("\(tag.group) • \(tag.key)")
                                .font(.caption2.monospaced())
                                .foregroundStyle(.tertiary)
                        }
                        Spacer()
                        if tag.editable {
                            Button { editingTag = tag } label: {
                                Image(systemName: "pencil").foregroundStyle(accent)
                            }
                            .buttonStyle(.plain)
                            Button {
                                if tag.key.hasPrefix("iptc:") {
                                    pendingIptcEdits[tag.key] = nil
                                } else if tag.key.hasPrefix("xmp:") {
                                    pendingXmpEdits[tag.key] = nil
                                } else if tag.key.hasPrefix("mp4:") || tag.key.hasPrefix("qt:") {
                                    pendingVideoEdits[tag.key] = nil
                                } else {
                                    pendingExifEdits[tag.key] = nil
                                }
                            } label: {
                                Image(systemName: "trash").foregroundStyle(.red)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .listRowBackground(surface)
                }
            }
        }
        .scrollContentBackground(.hidden)
    }

    private var saveBar: some View {
        HStack {
            VStack(alignment: .leading) {
                Text("\(pendingCount) pending change\(pendingCount == 1 ? "" : "s")")
                    .font(.subheadline.bold())
                    .foregroundStyle(accent)
                Text("Saves to a new Photo Library copy")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Button("Reset") { resetEdits() }
                .foregroundStyle(.secondary)
            Button("Save Copy") { saveCopy() }
                .buttonStyle(.borderedProminent)
                .tint(accent)
                .foregroundStyle(.black)
        }
        .padding()
        .background(surface)
    }

    private func cleanSheet(_ report: ImageReport) -> some View {
        NavigationStack {
            Form {
                Section {
                    Toggle("Remove GPS Location", isOn: $stripOptions.removeGps)
                    if report.fileInfo.isVideo {
                        Toggle(
                            "Remove All Video Metadata (\(report.videoTags.filter(\.editable).count))",
                            isOn: $stripOptions.removeAllVideoMeta
                        )
                    } else {
                        Toggle("Remove All EXIF (\(report.exifTags.count))", isOn: $stripOptions.removeAllExif)
                        Toggle("Remove All IPTC (\(report.iptcTags.count))", isOn: $stripOptions.removeAllIptc)
                    }
                    Toggle("Remove All XMP (\(report.xmpTags.count))", isOn: $stripOptions.removeAllXmp)
                } footer: {
                    Text("C2PA Content Credentials are read-only and remain untouched.")
                }
            }
            .navigationTitle("Quick Clean")
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { showCleanSheet = false }
                }
            }
        }
    }

    private func loadSelectedMedia(_ item: PhotosPickerItem) {
        isLoading = true
        Task {
            do {
                let isVideoItem = item.supportedContentTypes.contains { $0.conforms(to: .movie) }
                let destURL: URL
                let thumb: UIImage?

                if isVideoItem {
                    guard let movie = try await item.loadTransferable(type: MediaFileTransferable.self) else {
                        throw RustBridgeError.message("Could not read selected video.")
                    }
                    destURL = movie.url
                    thumb = generateVideoThumbnail(url: destURL)
                } else {
                    guard let data = try await item.loadTransferable(type: Data.self) else {
                        throw RustBridgeError.message("Could not read selected image.")
                    }
                    destURL = FileManager.default.temporaryDirectory
                        .appendingPathComponent("mett_in_\(UUID().uuidString).bin")
                    try data.write(to: destURL)
                    thumb = UIImage(data: data)
                }

                let parsed = try RustBridge.inspectFile(destURL)
                await MainActor.run {
                    if let old = mediaFileURL { try? FileManager.default.removeItem(at: old) }
                    mediaFileURL = destURL
                    previewImage = thumb
                    report = parsed
                    if parsed.fileInfo.isVideo && (selectedTab == .exif || selectedTab == .iptc) {
                        selectedTab = .overview
                    } else if !parsed.fileInfo.isVideo && selectedTab == .video {
                        selectedTab = .overview
                    }
                    resetEdits()
                    isLoading = false
                }
            } catch {
                await MainActor.run {
                    errorMessage = error.localizedDescription
                    isLoading = false
                }
            }
        }
    }

    private func saveCopy() {
        guard let sourceURL = mediaFileURL, let currentReport = report else { return }
        let req = EditRequest(
            strip: stripOptions,
            exifEdits: pendingExifEdits.map { TagEdit(key: $0.key, value: $0.value) },
            iptcEdits: pendingIptcEdits.map { TagEdit(key: $0.key, value: $0.value) },
            xmpEdits: pendingXmpEdits.map { TagEdit(key: $0.key, value: $0.value) },
            videoEdits: pendingVideoEdits.map { TagEdit(key: $0.key, value: $0.value) },
            rawXmpOverride: rawXmpOverride
        )
        let ext = switch currentReport.fileInfo.mimeType {
        case "image/png": "png"
        case "image/webp": "webp"
        case "video/mp4": "mp4"
        case "video/quicktime": "mov"
        default: "jpg"
        }
        let outURL = FileManager.default.temporaryDirectory
            .appendingPathComponent("mett_out_\(UUID().uuidString).\(ext)")

        isLoading = true
        Task {
            do {
                let (newReport, _) = try RustBridge.applyEditsFile(
                    inputURL: sourceURL,
                    outputURL: outURL,
                    request: req
                )
                try await saveToPhotos(fileURL: outURL, isVideo: currentReport.fileInfo.isVideo)
                await MainActor.run {
                    if let old = mediaFileURL { try? FileManager.default.removeItem(at: old) }
                    mediaFileURL = outURL
                    if let newReport { report = newReport }
                    resetEdits()
                    isLoading = false
                    statusMessage = "Saved a clean copy to your Photos library."
                }
            } catch {
                try? FileManager.default.removeItem(at: outURL)
                await MainActor.run {
                    errorMessage = error.localizedDescription
                    isLoading = false
                }
            }
        }
    }

    private func saveToPhotos(fileURL: URL, isVideo: Bool) async throws {
        let status = await PHPhotoLibrary.requestAuthorization(for: .addOnly)
        guard status == .authorized || status == .limited else {
            throw RustBridgeError.message("Photo Library add permission is required to save a copy.")
        }
        try await PHPhotoLibrary.shared().performChanges {
            let req = PHAssetCreationRequest.forAsset()
            let resourceType: PHAssetResourceType = isVideo ? .video : .photo
            req.addResource(with: resourceType, fileURL: fileURL, options: nil)
        }
    }

    private func generateVideoThumbnail(url: URL) -> UIImage? {
        let asset = AVURLAsset(url: url)
        let generator = AVAssetImageGenerator(asset: asset)
        generator.appliesPreferredTrackTransform = true
        generator.maximumSize = CGSize(width: 256, height: 256)
        guard let cgImage = try? generator.copyCGImage(at: .zero, actualTime: nil) else {
            return nil
        }
        return UIImage(cgImage: cgImage)
    }

    private func resetEdits() {
        pendingExifEdits = [:]
        pendingIptcEdits = [:]
        pendingXmpEdits = [:]
        pendingVideoEdits = [:]
        rawXmpOverride = nil
        stripOptions = StripOptions()
    }

    private func mergedTags(_ base: [MetadataTag], pending: [String: String?]) -> [MetadataTag] {
        var out = base
        for (key, value) in pending {
            if let value {
                if let idx = out.firstIndex(where: { $0.key == key }) {
                    let old = out[idx]
                    out[idx] = MetadataTag(
                        key: old.key,
                        label: old.label,
                        group: old.group,
                        value: value,
                        editable: true,
                        privacyFlag: old.privacyFlag
                    )
                } else {
                    out.append(MetadataTag(
                        key: key,
                        label: key,
                        group: key.components(separatedBy: ":").first?.uppercased() ?? "",
                        value: value,
                        editable: true,
                        privacyFlag: nil
                    ))
                }
            } else {
                out.removeAll { $0.key == key }
            }
        }
        return out
    }

    private func formatBytes(_ bytes: UInt64) -> String {
        if bytes >= 1_048_576 {
            return String(format: "%.1f MB", Double(bytes) / 1_048_576.0)
        } else if bytes >= 1_024 {
            return String(format: "%.1f KB", Double(bytes) / 1_024.0)
        }
        return "\(bytes) B"
    }

    private func formatDuration(_ seconds: Double) -> String {
        let total = max(0, Int(seconds.rounded()))
        let h = total / 3600
        let m = (total % 3600) / 60
        let s = total % 60
        if h > 0 {
            return String(format: "%d:%02d:%02d", h, m, s)
        }
        return String(format: "%d:%02d", m, s)
    }
}

private struct EditTagSheet: View {
    let tag: MetadataTag
    let onSave: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var text: String

    init(tag: MetadataTag, onSave: @escaping (String) -> Void) {
        self.tag = tag
        self.onSave = onSave
        _text = State(initialValue: tag.value)
    }

    var body: some View {
        NavigationStack {
            Form {
                Section(tag.key) {
                    TextEditor(text: $text)
                        .frame(minHeight: 120)
                }
            }
            .navigationTitle("Edit \(tag.label)")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Apply") { onSave(text); dismiss() }
                }
            }
        }
    }
}

private struct AddTagSheet: View {
    let title: String
    let options: [(String, String)]
    let onAdd: (String, String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var selectedKey: String
    @State private var value = ""

    init(title: String, options: [(String, String)], onAdd: @escaping (String, String) -> Void) {
        self.title = title
        self.options = options
        self.onAdd = onAdd
        _selectedKey = State(initialValue: options.first?.0 ?? "")
    }

    var body: some View {
        NavigationStack {
            Form {
                Picker("Field", selection: $selectedKey) {
                    ForEach(options, id: \.0) { opt in
                        Text(opt.1).tag(opt.0)
                    }
                }
                TextField("Value", text: $value)
            }
            .navigationTitle(title)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Add") { onAdd(selectedKey, value); dismiss() }
                        .disabled(selectedKey.isEmpty || value.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
        }
    }
}

private struct RawXmpSheet: View {
    let onSave: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var xml: String

    init(initialXml: String, onSave: @escaping (String) -> Void) {
        self.onSave = onSave
        _xml = State(initialValue: initialXml)
    }

    var body: some View {
        NavigationStack {
            TextEditor(text: $xml)
                .font(.caption.monospaced())
                .padding()
                .navigationTitle("Raw XMP XML")
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Apply") { onSave(xml); dismiss() }
                    }
                }
        }
    }
}

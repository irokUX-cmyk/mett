import Photos
import PhotosUI
import SwiftUI

private enum InspectorTab: String, CaseIterable, Identifiable {
    case overview = "Overview"
    case exif = "EXIF"
    case iptc = "IPTC"
    case xmp = "XMP"
    var id: String { rawValue }
}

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

struct ContentView: View {
    @State private var pickerItem: PhotosPickerItem?
    @State private var imageData: Data?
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
            + (rawXmpOverride != nil ? 1 : 0)
            + (stripOptions.removeGps ? 1 : 0)
            + (stripOptions.removeAllExif ? 1 : 0)
            + (stripOptions.removeAllIptc ? 1 : 0)
            + (stripOptions.removeAllXmp ? 1 : 0)
    }

    var body: some View {
        NavigationStack {
            ZStack {
                bg.ignoresSafeArea()

                if let report {
                    VStack(spacing: 0) {
                        headerCard(report)
                        Picker("Section", selection: $selectedTab) {
                            ForEach(InspectorTab.allCases) { tab in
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
                if report != nil {
                    ToolbarItem(placement: .topBarTrailing) {
                        Button {
                            showCleanSheet = true
                        } label: {
                            Image(systemName: "sparkles")
                                .foregroundStyle(.white)
                        }
                    }
                    ToolbarItem(placement: .topBarTrailing) {
                        PhotosPicker(selection: $pickerItem, matching: .images) {
                            Image(systemName: "photo.badge.plus")
                                .foregroundStyle(accent)
                        }
                    }
                }
            }
            .onChange(of: pickerItem) { newItem in
                guard let newItem else { return }
                loadSelectedPhoto(newItem)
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
                    } else {
                        pendingExifEdits[tag.key] = newVal
                    }
                }
            }
            .sheet(item: $addingForTab) { tab in
                let options: [(String, String)] = switch tab {
                case .exif: commonExifFields
                case .iptc: commonIptcFields
                case .xmp: commonXmpFields
                case .overview: []
                }
                AddTagSheet(title: "Add \(tab.rawValue) Tag", options: options) { key, value in
                    switch tab {
                    case .exif: pendingExifEdits[key] = value
                    case .iptc: pendingIptcEdits[key] = value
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

            Text("View and edit EXIF, IPTC, and XMP tags locally on your iPhone—with a read-only C2PA / Content Credentials check powered by Rust.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 28)

            HStack(spacing: 8) {
                ForEach(["JPEG", "PNG", "WebP", "Rust Core"], id: \.self) { label in
                    Text(label)
                        .font(.caption.weight(.medium))
                        .foregroundStyle(.secondary)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(surface)
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                }
            }

            PhotosPicker(selection: $pickerItem, matching: .images) {
                Label("Pick an Image", systemImage: "photo.on.rectangle")
                    .font(.headline)
                    .foregroundStyle(Color.black)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 15)
                    .background(accent)
                    .clipShape(RoundedRectangle(cornerRadius: 14))
            }
            .padding(.horizontal, 28)
            .padding(.top, 12)

            Text("No uploads • Originals are never overwritten")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    private func headerCard(_ report: ImageReport) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 12) {
                if let previewImage {
                    Image(uiImage: previewImage)
                        .resizable()
                        .scaledToFill()
                        .frame(width: 52, height: 52)
                        .clipShape(RoundedRectangle(cornerRadius: 10))
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(report.fileInfo.format)
                        .font(.headline)
                    let dims = (report.fileInfo.width != nil && report.fileInfo.height != nil)
                        ? "\(report.fileInfo.width!)×\(report.fileInfo.height!) • " : ""
                    Text("\(dims)\(formatBytes(report.fileInfo.fileSizeBytes))")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    badge("EXIF", active: report.fileInfo.hasExif, color: accent)
                    badge("IPTC", active: report.fileInfo.hasIptc, color: accent)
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
                        summaryTile("EXIF", count: stripOptions.removeAllExif ? "Cleared" : "\(report.exifTags.count) tags") {
                            selectedTab = .exif
                        }
                        summaryTile("IPTC", count: stripOptions.removeAllIptc ? "Cleared" : "\(report.iptcTags.count) tags") {
                            selectedTab = .iptc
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
                                Text("Strip GPS, EXIF, IPTC, or XMP and save a clean copy")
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
                        }
                        Button {
                            if tag.key.hasPrefix("iptc:") {
                                pendingIptcEdits[tag.key] = nil
                            } else if tag.key.hasPrefix("xmp:") {
                                pendingXmpEdits[tag.key] = nil
                            } else {
                                pendingExifEdits[tag.key] = nil
                            }
                        } label: {
                            Image(systemName: "trash").foregroundStyle(.red)
                        }
                        .buttonStyle(.plain)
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
                    Toggle("Remove All EXIF (\(report.exifTags.count))", isOn: $stripOptions.removeAllExif)
                    Toggle("Remove All IPTC (\(report.iptcTags.count))", isOn: $stripOptions.removeAllIptc)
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

    private func loadSelectedPhoto(_ item: PhotosPickerItem) {
        isLoading = true
        Task {
            do {
                guard let data = try await item.loadTransferable(type: Data.self) else {
                    throw RustBridgeError.message("Could not read selected image.")
                }
                let parsed = try RustBridge.inspectImage(data)
                await MainActor.run {
                    imageData = data
                    previewImage = UIImage(data: data)
                    report = parsed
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
        guard let source = imageData else { return }
        let req = EditRequest(
            strip: stripOptions,
            exifEdits: pendingExifEdits.map { TagEdit(key: $0.key, value: $0.value) },
            iptcEdits: pendingIptcEdits.map { TagEdit(key: $0.key, value: $0.value) },
            xmpEdits: pendingXmpEdits.map { TagEdit(key: $0.key, value: $0.value) },
            rawXmpOverride: rawXmpOverride
        )
        isLoading = true
        Task {
            do {
                let (outBytes, newReport, _) = try RustBridge.applyEdits(source, request: req)
                try await saveToPhotos(outBytes)
                await MainActor.run {
                    imageData = outBytes
                    if let newReport { report = newReport }
                    resetEdits()
                    isLoading = false
                    statusMessage = "Saved a clean copy to your Photos library."
                }
            } catch {
                await MainActor.run {
                    errorMessage = error.localizedDescription
                    isLoading = false
                }
            }
        }
    }

    private func saveToPhotos(_ data: Data) async throws {
        let status = await PHPhotoLibrary.requestAuthorization(for: .addOnly)
        guard status == .authorized || status == .limited else {
            throw RustBridgeError.message("Photo Library add permission is required to save a copy.")
        }
        try await PHPhotoLibrary.shared().performChanges {
            let req = PHAssetCreationRequest.forAsset()
            req.addResource(with: .photo, data: data, options: nil)
        }
    }

    private func resetEdits() {
        pendingExifEdits = [:]
        pendingIptcEdits = [:]
        pendingXmpEdits = [:]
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

package com.mett.app.ui

import android.graphics.Bitmap
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.mett.app.*

data class BatchItemState(
    val id: String,
    val fileName: String,
    val isVideo: Boolean,
    val status: String = "Ready",
    val isDone: Boolean = false,
    val isError: Boolean = false,
)

data class BatchUiState(
    val items: List<BatchItemState> = emptyList(),
    val stripOptions: StripOptions = StripOptions(removeGps = true),
    val isRunning: Boolean = false,
    val completedCount: Int = 0,
    val failedCount: Int = 0,
    val finished: Boolean = false,
) {
    val active: Boolean get() = items.isNotEmpty()
}

data class MettUiState(
    val fileName: String? = null,
    val previewBitmap: Bitmap? = null,
    val report: ImageReport? = null,
    val isLoading: Boolean = false,
    val statusMessage: String? = null,
    val errorMessage: String? = null,
    val pendingExifEdits: Map<String, String?> = emptyMap(),
    val pendingIptcEdits: Map<String, String?> = emptyMap(),
    val pendingXmpEdits: Map<String, String?> = emptyMap(),
    val pendingVideoEdits: Map<String, String?> = emptyMap(),
    val rawXmpOverride: String? = null,
    val stripOptions: StripOptions = StripOptions(),
    val batch: BatchUiState = BatchUiState(),
) {
    val pendingChangeCount: Int
        get() = pendingExifEdits.size +
            pendingIptcEdits.size +
            pendingXmpEdits.size +
            pendingVideoEdits.size +
            (if (rawXmpOverride != null) 1 else 0) +
            (if (stripOptions.removeGps) 1 else 0) +
            (if (stripOptions.removeAllExif) 1 else 0) +
            (if (stripOptions.removeAllIptc) 1 else 0) +
            (if (stripOptions.removeAllXmp) 1 else 0) +
            (if (stripOptions.removeAllVideoMeta) 1 else 0)
}

private enum class InspectorTab(val label: String) {
    OVERVIEW("Overview"),
    EXIF("EXIF"),
    IPTC("IPTC"),
    VIDEO("Video"),
    XMP("XMP"),
}

private val COMMON_VIDEO_FIELDS = listOf(
    "mp4:title" to "Title (iTunes ©nam)",
    "mp4:artist" to "Artist / Author (©ART)",
    "mp4:album" to "Album (©alb)",
    "mp4:date" to "Creation Date (©day)",
    "mp4:encoder" to "Encoder / Software (©too)",
    "mp4:copyright" to "Copyright (©cpy)",
    "mp4:description" to "Description (desc)",
    "mp4:comment" to "Comment (©cmt)",
    "qt:com.apple.quicktime.title" to "QuickTime Title",
    "qt:com.apple.quicktime.author" to "QuickTime Author",
    "qt:com.apple.quicktime.copyright" to "QuickTime Copyright",
    "qt:com.apple.quicktime.description" to "QuickTime Description",
    "qt:com.apple.quicktime.make" to "QuickTime Make",
    "qt:com.apple.quicktime.model" to "QuickTime Model",
    "qt:com.apple.quicktime.software" to "QuickTime Software",
    "qt:com.apple.quicktime.creationdate" to "QuickTime Creation Date",
)

private val COMMON_EXIF_FIELDS = listOf(
    "ifd0:0x013b" to "Artist / Author",
    "ifd0:0x8298" to "Copyright",
    "ifd0:0x010e" to "Image Description",
    "ifd0:0x0131" to "Software",
    "ifd0:0x010f" to "Camera Make",
    "ifd0:0x0110" to "Camera Model",
    "exif:0x9003" to "Date/Time Original",
    "exif:0xa434" to "Lens Model",
)

private val COMMON_IPTC_FIELDS = listOf(
    "iptc:2:5" to "Object Name / Title",
    "iptc:2:80" to "By-line / Author",
    "iptc:2:25" to "Keywords (comma-separated)",
    "iptc:2:116" to "Copyright Notice",
    "iptc:2:110" to "Credit",
    "iptc:2:115" to "Source",
    "iptc:2:90" to "City",
    "iptc:2:101" to "Country",
    "iptc:2:120" to "Caption / Abstract",
)

private val COMMON_XMP_FIELDS = listOf(
    "xmp:dc:title" to "Title (dc:title)",
    "xmp:dc:creator" to "Creator (dc:creator)",
    "xmp:dc:description" to "Description (dc:description)",
    "xmp:dc:rights" to "Rights / Copyright (dc:rights)",
    "xmp:dc:subject" to "Keywords (dc:subject)",
    "xmp:xmp:CreatorTool" to "Creator Tool",
    "xmp:photoshop:Credit" to "Credit",
    "xmp:photoshop:City" to "City",
    "xmp:photoshop:Country" to "Country",
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MettScreen(
    state: MettUiState,
    onPickMedia: () -> Unit,
    onPickMultiple: () -> Unit,
    onEditExif: (key: String, value: String?) -> Unit,
    onEditIptc: (key: String, value: String?) -> Unit,
    onEditXmp: (key: String, value: String?) -> Unit,
    onEditVideo: (key: String, value: String?) -> Unit,
    onRawXmpChange: (String?) -> Unit,
    onStripChange: (StripOptions) -> Unit,
    onResetEdits: () -> Unit,
    onSaveCopy: () -> Unit,
    onBatchStripChange: (StripOptions) -> Unit,
    onRunBatchExport: () -> Unit,
    onClearBatch: () -> Unit,
    onDismissBanner: () -> Unit,
) {
    var selectedTab by remember { mutableStateOf(InspectorTab.OVERVIEW) }
    var searchQuery by remember { mutableStateOf("") }
    var showCleanSheet by remember { mutableStateOf(false) }
    var showAddDialogFor by remember { mutableStateOf<InspectorTab?>(null) }
    var editingTag by remember { mutableStateOf<MetadataTag?>(null) }
    var showRawXmpEditor by remember { mutableStateOf(false) }

    LaunchedEffect(state.report?.fileInfo?.isVideo) {
        val isVideo = state.report?.fileInfo?.isVideo == true
        if (isVideo && (selectedTab == InspectorTab.EXIF || selectedTab == InspectorTab.IPTC)) {
            selectedTab = InspectorTab.OVERVIEW
        } else if (!isVideo && selectedTab == InspectorTab.VIDEO) {
            selectedTab = InspectorTab.OVERVIEW
        }
    }

    val snackbarHostState = remember { SnackbarHostState() }

    LaunchedEffect(state.statusMessage, state.errorMessage) {
        val msg = state.errorMessage ?: state.statusMessage
        if (msg != null) {
            snackbarHostState.showSnackbar(msg)
            onDismissBanner()
        }
    }

    Scaffold(
        containerColor = MettColors.Bg,
        snackbarHost = { SnackbarHost(snackbarHostState) },
        topBar = {
            TopAppBar(
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = MettColors.Bg,
                    titleContentColor = MettColors.TextPrimary,
                ),
                title = {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(
                            modifier = Modifier
                                .size(30.dp)
                                .clip(RoundedCornerShape(8.dp))
                                .background(MettColors.AccentSoft)
                                .border(1.dp, MettColors.Accent.copy(alpha = 0.4f), RoundedCornerShape(8.dp)),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                "M",
                                color = MettColors.Accent,
                                fontWeight = FontWeight.ExtraBold,
                                fontSize = 16.sp
                            )
                        }
                        Spacer(Modifier.width(10.dp))
                        Text("Mett", fontWeight = FontWeight.Bold, fontSize = 20.sp)
                    }
                },
                actions = {
                    if (state.batch.active) {
                        if (!state.batch.isRunning) {
                            IconButton(onClick = onClearBatch) {
                                Icon(
                                    Icons.Rounded.Close,
                                    contentDescription = "Close batch",
                                    tint = MettColors.TextPrimary,
                                )
                            }
                        }
                    } else if (state.report != null) {
                        IconButton(onClick = onPickMultiple) {
                            Icon(
                                Icons.Rounded.Collections,
                                contentDescription = "Batch clean & export",
                                tint = MettColors.TextPrimary,
                            )
                        }
                        IconButton(onClick = { showCleanSheet = true }) {
                            Icon(
                                Icons.Rounded.CleaningServices,
                                contentDescription = "Quick clean",
                                tint = MettColors.TextPrimary,
                            )
                        }
                        IconButton(onClick = onPickMedia) {
                            Icon(
                                Icons.Rounded.AddPhotoAlternate,
                                contentDescription = "Pick another image or video",
                                tint = MettColors.Accent,
                            )
                        }
                    }
                }
            )
        },
        bottomBar = {
            if (!state.batch.active && state.report != null && state.pendingChangeCount > 0) {
                Surface(
                    color = MettColors.Surface,
                    tonalElevation = 8.dp,
                    border = BorderStroke(1.dp, MettColors.Border),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .navigationBarsPadding()
                            .padding(horizontal = 16.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp)
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                "${state.pendingChangeCount} pending change${if (state.pendingChangeCount == 1) "" else "s"}",
                                style = MaterialTheme.typography.titleMedium,
                                color = MettColors.Accent,
                            )
                            Text(
                                "Exports to a new copy",
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                        TextButton(onClick = onResetEdits) {
                            Text("Reset", color = MettColors.TextSecondary)
                        }
                        Button(
                            onClick = onSaveCopy,
                            enabled = !state.isLoading,
                            colors = ButtonDefaults.buttonColors(
                                containerColor = MettColors.Accent,
                                contentColor = Color(0xFF04131D),
                            ),
                            shape = RoundedCornerShape(10.dp),
                        ) {
                            Icon(Icons.Rounded.Save, contentDescription = null, modifier = Modifier.size(18.dp))
                            Spacer(Modifier.width(6.dp))
                            Text("Save Copy", fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
            }
        }
    ) { innerPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
        ) {
            if (state.batch.active) {
                BatchExportView(
                    batch = state.batch,
                    onStripChange = onBatchStripChange,
                    onRunExport = onRunBatchExport,
                    onAddMore = onPickMultiple,
                    onClose = onClearBatch,
                )
            } else if (state.isLoading && state.report == null) {
                CircularProgressIndicator(
                    modifier = Modifier.align(Alignment.Center),
                    color = MettColors.Accent,
                )
            } else if (state.report == null) {
                EmptyHomeScreen(
                    onPickMedia = onPickMedia,
                    onPickMultiple = onPickMultiple,
                )
            } else {
                val report = state.report
                val visibleTabs = if (report.fileInfo.isVideo) {
                    listOf(InspectorTab.OVERVIEW, InspectorTab.VIDEO, InspectorTab.XMP)
                } else {
                    listOf(InspectorTab.OVERVIEW, InspectorTab.EXIF, InspectorTab.IPTC, InspectorTab.XMP)
                }
                val activeTabIndex = visibleTabs.indexOf(selectedTab).coerceAtLeast(0)
                Column(modifier = Modifier.fillMaxSize()) {
                    // Compact media header
                    ImageHeaderCard(
                        fileName = state.fileName ?: if (report.fileInfo.isVideo) "Selected video" else "Selected image",
                        bitmap = state.previewBitmap,
                        fileInfo = report.fileInfo,
                        c2pa = report.c2pa,
                    )

                    // Tabs
                    ScrollableTabRow(
                        selectedTabIndex = activeTabIndex,
                        containerColor = MettColors.Bg,
                        contentColor = MettColors.Accent,
                        edgePadding = 16.dp,
                        divider = { HorizontalDivider(color = MettColors.Border) },
                    ) {
                        visibleTabs.forEach { tab ->
                            val count = when (tab) {
                                InspectorTab.OVERVIEW -> null
                                InspectorTab.EXIF -> report.exifTags.size
                                InspectorTab.IPTC -> report.iptcTags.size
                                InspectorTab.VIDEO -> report.videoTags.size
                                InspectorTab.XMP -> report.xmpTags.size
                            }
                            Tab(
                                selected = selectedTab == tab,
                                onClick = { selectedTab = tab },
                                text = {
                                    Text(
                                        if (count != null) "${tab.label} ($count)" else tab.label,
                                        fontWeight = if (selectedTab == tab) FontWeight.SemiBold else FontWeight.Normal,
                                    )
                                },
                                selectedContentColor = MettColors.Accent,
                                unselectedContentColor = MettColors.TextSecondary,
                            )
                        }
                    }

                    // Tab body
                    when (selectedTab) {
                        InspectorTab.OVERVIEW -> OverviewTabContent(
                            report = report,
                            stripOptions = state.stripOptions,
                            onOpenClean = { showCleanSheet = true },
                            onJumpToTab = { selectedTab = it },
                        )
                        InspectorTab.EXIF -> TagListTabContent(
                            tab = InspectorTab.EXIF,
                            tags = mergePending(report.exifTags, state.pendingExifEdits),
                            removedAll = state.stripOptions.removeAllExif,
                            searchQuery = searchQuery,
                            onSearchChange = { searchQuery = it },
                            onEditClick = { editingTag = it },
                            onDeleteClick = { onEditExif(it.key, null) },
                            onAddClick = { showAddDialogFor = InspectorTab.EXIF },
                            emptyHint = "No EXIF metadata found in this image.",
                        )
                        InspectorTab.IPTC -> TagListTabContent(
                            tab = InspectorTab.IPTC,
                            tags = mergePending(report.iptcTags, state.pendingIptcEdits),
                            removedAll = state.stripOptions.removeAllIptc,
                            searchQuery = searchQuery,
                            onSearchChange = { searchQuery = it },
                            onEditClick = { editingTag = it },
                            onDeleteClick = { onEditIptc(it.key, null) },
                            onAddClick = { showAddDialogFor = InspectorTab.IPTC },
                            emptyHint = if (report.fileInfo.format == "JPEG") {
                                "No IPTC-IIM records found in this JPEG."
                            } else {
                                "IPTC-IIM is primarily stored inside JPEG APP13 segments."
                            },
                            canAdd = report.fileInfo.format == "JPEG",
                        )
                        InspectorTab.VIDEO -> TagListTabContent(
                            tab = InspectorTab.VIDEO,
                            tags = mergePending(report.videoTags, state.pendingVideoEdits),
                            removedAll = state.stripOptions.removeAllVideoMeta,
                            searchQuery = searchQuery,
                            onSearchChange = { searchQuery = it },
                            onEditClick = { editingTag = it },
                            onDeleteClick = { onEditVideo(it.key, null) },
                            onAddClick = { showAddDialogFor = InspectorTab.VIDEO },
                            emptyHint = "No QuickTime or iTunes metadata tags found in this video.",
                        )
                        InspectorTab.XMP -> TagListTabContent(
                            tab = InspectorTab.XMP,
                            tags = mergePending(report.xmpTags, state.pendingXmpEdits),
                            removedAll = state.stripOptions.removeAllXmp,
                            searchQuery = searchQuery,
                            onSearchChange = { searchQuery = it },
                            onEditClick = { editingTag = it },
                            onDeleteClick = { onEditXmp(it.key, null) },
                            onAddClick = { showAddDialogFor = InspectorTab.XMP },
                            emptyHint = "No structured XMP tags found.",
                            extraHeader = {
                                OutlinedButton(
                                    onClick = { showRawXmpEditor = true },
                                    modifier = Modifier.fillMaxWidth(),
                                    shape = RoundedCornerShape(10.dp),
                                    border = BorderStroke(1.dp, MettColors.Border),
                                ) {
                                    Icon(Icons.Rounded.Code, contentDescription = null, modifier = Modifier.size(16.dp))
                                    Spacer(Modifier.width(6.dp))
                                    Text(if (report.rawXmp != null) "View / Edit Raw XMP XML" else "Add Raw XMP XML")
                                }
                            }
                        )
                    }
                }

                if (state.isLoading) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(Color.Black.copy(alpha = 0.45f)),
                        contentAlignment = Alignment.Center,
                    ) {
                        CircularProgressIndicator(color = MettColors.Accent)
                    }
                }
            }
        }
    }

    // Inline Edit Tag Dialog
    editingTag?.let { tag ->
        EditTagDialog(
            tag = tag,
            onDismiss = { editingTag = null },
            onSave = { newValue ->
                when {
                    tag.key.startsWith("iptc:") -> onEditIptc(tag.key, newValue)
                    tag.key.startsWith("xmp:") -> onEditXmp(tag.key, newValue)
                    tag.key.startsWith("mp4:") || tag.key.startsWith("qt:") -> onEditVideo(tag.key, newValue)
                    else -> onEditExif(tag.key, newValue)
                }
                editingTag = null
            }
        )
    }

    // Add Standard Tag Dialog
    showAddDialogFor?.let { tab ->
        val options = when (tab) {
            InspectorTab.EXIF -> COMMON_EXIF_FIELDS
            InspectorTab.IPTC -> COMMON_IPTC_FIELDS
            InspectorTab.VIDEO -> COMMON_VIDEO_FIELDS
            InspectorTab.XMP -> COMMON_XMP_FIELDS
            InspectorTab.OVERVIEW -> emptyList()
        }
        AddTagDialog(
            title = "Add ${tab.label} Tag",
            options = options,
            onDismiss = { showAddDialogFor = null },
            onAdd = { key, value ->
                when (tab) {
                    InspectorTab.EXIF -> onEditExif(key, value)
                    InspectorTab.IPTC -> onEditIptc(key, value)
                    InspectorTab.VIDEO -> onEditVideo(key, value)
                    InspectorTab.XMP -> onEditXmp(key, value)
                    InspectorTab.OVERVIEW -> {}
                }
                showAddDialogFor = null
            }
        )
    }

    // Raw XMP XML Dialog
    if (showRawXmpEditor && state.report != null) {
        RawXmpDialog(
            initialXml = state.rawXmpOverride ?: state.report.rawXmp ?: "",
            onDismiss = { showRawXmpEditor = false },
            onSave = { xml ->
                onRawXmpChange(xml)
                showRawXmpEditor = false
            }
        )
    }

    // Quick Clean Bottom Sheet
    if (showCleanSheet && state.report != null) {
        QuickCleanSheet(
            report = state.report,
            options = state.stripOptions,
            onChange = onStripChange,
            onDismiss = { showCleanSheet = false },
        )
    }
}

@Composable
private fun EmptyHomeScreen(
    onPickMedia: () -> Unit,
    onPickMultiple: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .size(84.dp)
                .clip(RoundedCornerShape(24.dp))
                .background(MettColors.AccentSoft)
                .border(1.dp, MettColors.Accent.copy(alpha = 0.4f), RoundedCornerShape(24.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                Icons.Rounded.ImageSearch,
                contentDescription = null,
                tint = MettColors.Accent,
                modifier = Modifier.size(42.dp),
            )
        }
        Spacer(Modifier.height(24.dp))
        Text("Inspect before you share", style = MaterialTheme.typography.headlineLarge)
        Spacer(Modifier.height(10.dp))
        Text(
            "View and edit EXIF, IPTC, XMP, and MP4/MOV video tags locally on your device—with a read-only C2PA check powered by Rust.",
            style = MaterialTheme.typography.bodyMedium,
            color = MettColors.TextSecondary,
            modifier = Modifier.padding(horizontal = 8.dp),
        )
        Spacer(Modifier.height(24.dp))
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            FormatChip("JPEG")
            FormatChip("PNG")
            FormatChip("WebP")
            FormatChip("MP4")
            FormatChip("MOV")
        }
        Spacer(Modifier.height(32.dp))
        Button(
            onClick = onPickMedia,
            modifier = Modifier
                .fillMaxWidth()
                .height(54.dp),
            shape = RoundedCornerShape(14.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = MettColors.Accent,
                contentColor = Color(0xFF04131D),
            ),
        ) {
            Icon(Icons.Rounded.PhotoLibrary, contentDescription = null)
            Spacer(Modifier.width(10.dp))
            Text("Pick Image or Video", fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
        }
        Spacer(Modifier.height(10.dp))
        OutlinedButton(
            onClick = onPickMultiple,
            modifier = Modifier
                .fillMaxWidth()
                .height(50.dp),
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(1.dp, MettColors.Accent.copy(alpha = 0.55f)),
            colors = ButtonDefaults.outlinedButtonColors(contentColor = MettColors.Accent),
        ) {
            Icon(Icons.Rounded.Collections, contentDescription = null, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(10.dp))
            Text("Batch Clean & Export", fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
        }
        Spacer(Modifier.height(12.dp))
        Text(
            "No uploads • Originals are never overwritten",
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

@Composable
private fun BatchExportView(
    batch: BatchUiState,
    onStripChange: (StripOptions) -> Unit,
    onRunExport: () -> Unit,
    onAddMore: () -> Unit,
    onClose: () -> Unit,
) {
    val total = batch.items.size
    val done = batch.completedCount + batch.failedCount
    val progress = if (total > 0) done.toFloat() / total.toFloat() else 0f

    Column(modifier = Modifier.fillMaxSize()) {
        LazyColumn(
            modifier = Modifier.weight(1f),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            item {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(
                        "Batch Clean & Export ($total)",
                        style = MaterialTheme.typography.titleLarge,
                    )
                    Text(
                        "Applies the selected privacy clean options to every image and video and saves new copies. C2PA remains untouched.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MettColors.TextSecondary,
                    )
                }
            }

            if (batch.isRunning || batch.finished) {
                item {
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        LinearProgressIndicator(
                            progress = { progress },
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(6.dp)
                                .clip(CircleShape),
                            color = MettColors.Accent,
                            trackColor = MettColors.SurfaceElevated,
                        )
                        Text(
                            if (batch.isRunning) {
                                "Processing $done of $total..."
                            } else {
                                "Done: ${batch.completedCount} exported" +
                                    if (batch.failedCount > 0) ", ${batch.failedCount} failed" else ""
                            },
                            style = MaterialTheme.typography.bodySmall,
                            color = if (batch.failedCount > 0 && batch.finished) MettColors.Warning else MettColors.Success,
                        )
                    }
                }
            }

            item {
                Text("Clean Options", style = MaterialTheme.typography.titleMedium)
            }
            item {
                CleanToggleRow(
                    title = "Remove GPS Location",
                    subtitle = "Strips EXIF GPS and MP4/MOV location tags",
                    checked = batch.stripOptions.removeGps,
                    onCheckedChange = { if (!batch.isRunning) onStripChange(batch.stripOptions.copy(removeGps = it)) },
                )
            }
            item {
                CleanToggleRow(
                    title = "Remove All EXIF (Images)",
                    subtitle = "Camera, lens, and device info in JPEG/PNG/WebP",
                    checked = batch.stripOptions.removeAllExif,
                    onCheckedChange = { if (!batch.isRunning) onStripChange(batch.stripOptions.copy(removeAllExif = it)) },
                )
            }
            item {
                CleanToggleRow(
                    title = "Remove All IPTC (JPEG)",
                    subtitle = "Author, captions, keywords, and copyright",
                    checked = batch.stripOptions.removeAllIptc,
                    onCheckedChange = { if (!batch.isRunning) onStripChange(batch.stripOptions.copy(removeAllIptc = it)) },
                )
            }
            item {
                CleanToggleRow(
                    title = "Remove All Video Metadata (MP4/MOV)",
                    subtitle = "QuickTime and iTunes metadata tags",
                    checked = batch.stripOptions.removeAllVideoMeta,
                    onCheckedChange = { if (!batch.isRunning) onStripChange(batch.stripOptions.copy(removeAllVideoMeta = it)) },
                )
            }
            item {
                CleanToggleRow(
                    title = "Remove All XMP (All Media)",
                    subtitle = "Structured XMP and embedded XML packets",
                    checked = batch.stripOptions.removeAllXmp,
                    onCheckedChange = { if (!batch.isRunning) onStripChange(batch.stripOptions.copy(removeAllXmp = it)) },
                )
            }

            item {
                Spacer(Modifier.height(4.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text("Selected Media", style = MaterialTheme.typography.titleMedium)
                    if (!batch.isRunning) {
                        TextButton(onClick = onAddMore) {
                            Text("Reselect", color = MettColors.Accent)
                        }
                    }
                }
            }

            items(batch.items, key = { it.id }) { item ->
                Surface(
                    color = MettColors.Surface,
                    shape = RoundedCornerShape(12.dp),
                    border = BorderStroke(1.dp, MettColors.Border),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Icon(
                            if (item.isVideo) Icons.Rounded.Videocam else Icons.Rounded.Image,
                            contentDescription = null,
                            tint = MettColors.Accent,
                            modifier = Modifier.size(20.dp),
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                item.fileName,
                                style = MaterialTheme.typography.bodyMedium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                item.status,
                                style = MaterialTheme.typography.bodySmall,
                                color = when {
                                    item.isError -> MettColors.Danger
                                    item.isDone -> MettColors.Success
                                    else -> MettColors.TextSecondary
                                },
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        when {
                            item.isError -> Icon(Icons.Rounded.ErrorOutline, contentDescription = null, tint = MettColors.Danger, modifier = Modifier.size(18.dp))
                            item.isDone -> Icon(Icons.Rounded.CheckCircle, contentDescription = null, tint = MettColors.Success, modifier = Modifier.size(18.dp))
                        }
                    }
                }
            }
        }

        Surface(
            color = MettColors.Surface,
            border = BorderStroke(1.dp, MettColors.Border),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .navigationBarsPadding()
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TextButton(
                    onClick = onClose,
                    enabled = !batch.isRunning,
                ) {
                    Text(if (batch.finished) "Done" else "Cancel", color = MettColors.TextSecondary)
                }
                Button(
                    onClick = onRunExport,
                    enabled = !batch.isRunning && total > 0,
                    modifier = Modifier
                        .weight(1f)
                        .height(48.dp),
                    shape = RoundedCornerShape(12.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = MettColors.Accent,
                        contentColor = Color(0xFF04131D),
                    ),
                ) {
                    Icon(Icons.Rounded.Save, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(
                        if (batch.isRunning) "Exporting..." else if (batch.finished) "Export Again ($total)" else "Clean & Export All ($total)",
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }
        }
    }
}

@Composable
private fun FormatChip(label: String) {
    Surface(
        color = MettColors.SurfaceElevated,
        shape = RoundedCornerShape(8.dp),
        border = BorderStroke(1.dp, MettColors.Border),
    ) {
        Text(
            label,
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
            style = MaterialTheme.typography.labelMedium,
            color = MettColors.TextSecondary,
        )
    }
}

@Composable
private fun ImageHeaderCard(
    fileName: String,
    bitmap: Bitmap?,
    fileInfo: FileInfo,
    c2pa: C2paReport,
) {
    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 8.dp),
        color = MettColors.Surface,
        shape = RoundedCornerShape(14.dp),
        border = BorderStroke(1.dp, MettColors.Border),
    ) {
        Column(modifier = Modifier.padding(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (bitmap != null) {
                    Box(contentAlignment = Alignment.Center) {
                        Image(
                            bitmap = bitmap.asImageBitmap(),
                            contentDescription = null,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier
                                .size(56.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(MettColors.SurfaceElevated),
                        )
                        if (fileInfo.isVideo) {
                            Icon(
                                Icons.Rounded.PlayCircleFilled,
                                contentDescription = null,
                                tint = Color.White.copy(alpha = 0.88f),
                                modifier = Modifier.size(22.dp),
                            )
                        }
                    }
                } else {
                    Box(
                        modifier = Modifier
                            .size(56.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(MettColors.SurfaceElevated),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            if (fileInfo.isVideo) Icons.Rounded.Videocam else Icons.Rounded.Image,
                            contentDescription = null,
                            tint = MettColors.TextSecondary,
                        )
                    }
                }
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        fileName,
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Spacer(Modifier.height(2.dp))
                    val dims = if (fileInfo.width != null && fileInfo.height != null) {
                        "${fileInfo.width}×${fileInfo.height} • "
                    } else ""
                    val dur = fileInfo.durationSeconds?.let { "${formatDuration(it)} • " } ?: ""
                    Text(
                        "${fileInfo.format} • $dims$dur${formatBytes(fileInfo.fileSizeBytes)}",
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
            Spacer(Modifier.height(10.dp))
            Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                if (fileInfo.isVideo) {
                    StatusBadge("VIDEO", active = fileInfo.hasVideoMeta, color = MettColors.Accent)
                } else {
                    StatusBadge("EXIF", active = fileInfo.hasExif, color = MettColors.Accent)
                    StatusBadge("IPTC", active = fileInfo.hasIptc, color = MettColors.Accent)
                }
                StatusBadge("XMP", active = fileInfo.hasXmp, color = MettColors.Accent)
                if (fileInfo.hasGps) {
                    StatusBadge("GPS", active = true, color = MettColors.Warning)
                }
                StatusBadge(
                    if (c2pa.detected) "C2PA Detected (Read-Only)" else "No C2PA",
                    active = c2pa.detected,
                    color = if (c2pa.detected) MettColors.Success else MettColors.TextSecondary,
                )
            }
        }
    }
}

@Composable
private fun StatusBadge(text: String, active: Boolean, color: Color) {
    val bg = if (active) color.copy(alpha = 0.14f) else MettColors.SurfaceElevated
    val fg = if (active) color else MettColors.TextSecondary.copy(alpha = 0.7f)
    Box(
        modifier = Modifier
            .clip(CircleShape)
            .background(bg)
            .border(1.dp, if (active) color.copy(alpha = 0.4f) else MettColors.Border, CircleShape)
            .padding(horizontal = 10.dp, vertical = 4.dp)
    ) {
        Text(text, fontSize = 11.sp, fontWeight = FontWeight.Medium, color = fg)
    }
}

@Composable
private fun OverviewTabContent(
    report: ImageReport,
    stripOptions: StripOptions,
    onOpenClean: () -> Unit,
    onJumpToTab: (InspectorTab) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // Read-Only C2PA / Content Credentials Card
        Surface(
            color = MettColors.Surface,
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(
                1.dp,
                if (report.c2pa.detected) MettColors.Success.copy(alpha = 0.45f) else MettColors.Border,
            ),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(modifier = Modifier.padding(16.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(
                        if (report.c2pa.detected) Icons.Rounded.Verified else Icons.Rounded.Shield,
                        contentDescription = null,
                        tint = if (report.c2pa.detected) MettColors.Success else MettColors.TextSecondary,
                    )
                    Spacer(Modifier.width(8.dp))
                    Text(
                        report.c2pa.statusLabel,
                        style = MaterialTheme.typography.titleMedium,
                        modifier = Modifier.weight(1f),
                    )
                    StatusBadge("Read-Only", active = true, color = MettColors.TextSecondary)
                }
                if (report.c2pa.sources.isNotEmpty()) {
                    Spacer(Modifier.height(8.dp))
                    Text(
                        "Sources: ${report.c2pa.sources.joinToString(", ")}",
                        style = MaterialTheme.typography.bodySmall,
                        color = MettColors.Success,
                    )
                }
                Spacer(Modifier.height(6.dp))
                report.c2pa.details.forEach { line ->
                    Text(line, style = MaterialTheme.typography.bodySmall, color = MettColors.TextSecondary)
                }
            }
        }

        // Metadata Summary Grid
        Text("Metadata Summary", style = MaterialTheme.typography.titleMedium)
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (report.fileInfo.isVideo) {
                SummaryTile(
                    modifier = Modifier.weight(1f),
                    title = "VIDEO",
                    count = if (stripOptions.removeAllVideoMeta) "Cleared" else "${report.videoTags.size} tags",
                    highlight = report.fileInfo.hasGps && !stripOptions.removeGps,
                    sub = if (report.fileInfo.hasGps) "Includes GPS" else "QuickTime & iTunes",
                    onClick = { onJumpToTab(InspectorTab.VIDEO) },
                )
            } else {
                SummaryTile(
                    modifier = Modifier.weight(1f),
                    title = "EXIF",
                    count = if (stripOptions.removeAllExif) "Cleared" else "${report.exifTags.size} tags",
                    highlight = report.fileInfo.hasGps && !stripOptions.removeGps,
                    sub = if (report.fileInfo.hasGps) "Includes GPS" else "Camera & device",
                    onClick = { onJumpToTab(InspectorTab.EXIF) },
                )
                SummaryTile(
                    modifier = Modifier.weight(1f),
                    title = "IPTC",
                    count = if (stripOptions.removeAllIptc) "Cleared" else "${report.iptcTags.size} tags",
                    highlight = false,
                    sub = "Author & rights",
                    onClick = { onJumpToTab(InspectorTab.IPTC) },
                )
            }
            SummaryTile(
                modifier = Modifier.weight(1f),
                title = "XMP",
                count = if (stripOptions.removeAllXmp) "Cleared" else "${report.xmpTags.size} tags",
                highlight = false,
                sub = "Adobe / XML",
                onClick = { onJumpToTab(InspectorTab.XMP) },
            )
        }

        // Quick Clean Card
        Surface(
            color = MettColors.Surface,
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(1.dp, MettColors.Border),
            modifier = Modifier
                .fillMaxWidth()
                .clickable(onClick = onOpenClean),
        ) {
            Row(
                modifier = Modifier.padding(16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.CleaningServices, contentDescription = null, tint = MettColors.Accent)
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text("Selective Privacy Clean", style = MaterialTheme.typography.titleMedium)
                    Text(
                        "Strip GPS, camera EXIF, IPTC, or XMP and save a clean copy",
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
                Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = MettColors.TextSecondary)
            }
        }
    }
}

@Composable
private fun SummaryTile(
    modifier: Modifier,
    title: String,
    count: String,
    highlight: Boolean,
    sub: String,
    onClick: () -> Unit,
) {
    Surface(
        modifier = modifier.clickable(onClick = onClick),
        color = MettColors.Surface,
        shape = RoundedCornerShape(12.dp),
        border = BorderStroke(1.dp, if (highlight) MettColors.Warning.copy(alpha = 0.5f) else MettColors.Border),
    ) {
        Column(modifier = Modifier.padding(12.dp)) {
            Text(title, style = MaterialTheme.typography.labelMedium, color = MettColors.TextSecondary)
            Spacer(Modifier.height(4.dp))
            Text(count, style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.height(2.dp))
            Text(
                sub,
                fontSize = 11.sp,
                color = if (highlight) MettColors.Warning else MettColors.TextSecondary,
                maxLines = 1,
            )
        }
    }
}

@Composable
private fun TagListTabContent(
    tab: InspectorTab,
    tags: List<MetadataTag>,
    removedAll: Boolean,
    searchQuery: String,
    onSearchChange: (String) -> Unit,
    onEditClick: (MetadataTag) -> Unit,
    onDeleteClick: (MetadataTag) -> Unit,
    onAddClick: () -> Unit,
    emptyHint: String,
    canAdd: Boolean = true,
    extraHeader: (@Composable () -> Unit)? = null,
) {
    val filtered = remember(tags, searchQuery) {
        if (searchQuery.isBlank()) tags
        else tags.filter {
            it.label.contains(searchQuery, ignoreCase = true) ||
                it.value.contains(searchQuery, ignoreCase = true) ||
                it.key.contains(searchQuery, ignoreCase = true)
        }
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedTextField(
                    value = searchQuery,
                    onValueChange = onSearchChange,
                    modifier = Modifier.weight(1f),
                    placeholder = { Text("Filter ${tab.label} tags...") },
                    leadingIcon = { Icon(Icons.Rounded.Search, contentDescription = null, modifier = Modifier.size(18.dp)) },
                    singleLine = true,
                    shape = RoundedCornerShape(10.dp),
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = MettColors.Accent,
                        unfocusedBorderColor = MettColors.Border,
                        focusedContainerColor = MettColors.Surface,
                        unfocusedContainerColor = MettColors.Surface,
                    ),
                )
                if (canAdd) {
                    FilledTonalIconButton(
                        onClick = onAddClick,
                        colors = IconButtonDefaults.filledTonalIconButtonColors(
                            containerColor = MettColors.AccentSoft,
                            contentColor = MettColors.Accent,
                        ),
                    ) {
                        Icon(Icons.Rounded.Add, contentDescription = "Add tag")
                    }
                }
            }
        }

        if (extraHeader != null) {
            item { extraHeader() }
        }

        if (removedAll) {
            item {
                Text(
                    "All ${tab.label} tags are marked for removal when you save a copy.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MettColors.Warning,
                )
            }
        }

        if (filtered.isEmpty()) {
            item {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 32.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(emptyHint, style = MaterialTheme.typography.bodyMedium, color = MettColors.TextSecondary)
                }
            }
        } else {
            items(filtered, key = { "${it.key}:${it.value.hashCode()}" }) { tag ->
                TagRowCard(
                    tag = tag,
                    onEdit = { onEditClick(tag) },
                    onDelete = { onDeleteClick(tag) },
                )
            }
        }
    }
}

@Composable
private fun TagRowCard(
    tag: MetadataTag,
    onEdit: () -> Unit,
    onDelete: () -> Unit,
) {
    Surface(
        color = MettColors.Surface,
        shape = RoundedCornerShape(12.dp),
        border = BorderStroke(1.dp, MettColors.Border),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = Modifier.padding(start = 14.dp, end = 6.dp, top = 12.dp, bottom = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(tag.label, style = MaterialTheme.typography.titleMedium, fontSize = 14.sp)
                    if (tag.privacyFlag == "gps") {
                        StatusBadge("GPS", active = true, color = MettColors.Warning)
                    }
                }
                Spacer(Modifier.height(2.dp))
                Text(
                    tag.value.ifEmpty { "(empty)" },
                    style = MaterialTheme.typography.bodyMedium,
                    color = MettColors.TextSecondary,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    "${tag.group} • ${tag.key}",
                    fontSize = 11.sp,
                    fontFamily = FontFamily.Monospace,
                    color = MettColors.TextSecondary.copy(alpha = 0.65f),
                )
            }
            if (tag.editable) {
                IconButton(onClick = onEdit) {
                    Icon(Icons.Rounded.Edit, contentDescription = "Edit", tint = MettColors.Accent, modifier = Modifier.size(18.dp))
                }
                IconButton(onClick = onDelete) {
                    Icon(Icons.Rounded.DeleteOutline, contentDescription = "Remove", tint = MettColors.Danger, modifier = Modifier.size(18.dp))
                }
            }
        }
    }
}

@Composable
private fun EditTagDialog(
    tag: MetadataTag,
    onDismiss: () -> Unit,
    onSave: (String) -> Unit,
) {
    var text by remember(tag) { mutableStateOf(tag.value) }
    AlertDialog(
        containerColor = MettColors.SurfaceElevated,
        onDismissRequest = onDismiss,
        title = { Text("Edit ${tag.label}") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(tag.key, style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace)
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it },
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = false,
                    maxLines = 4,
                )
            }
        },
        confirmButton = {
            Button(onClick = { onSave(text) }) { Text("Apply") }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("Cancel") }
        }
    )
}

@Composable
private fun AddTagDialog(
    title: String,
    options: List<Pair<String, String>>,
    onDismiss: () -> Unit,
    onAdd: (key: String, value: String) -> Unit,
) {
    var selected by remember { mutableStateOf(options.firstOrNull()) }
    var value by remember { mutableStateOf("") }
    AlertDialog(
        containerColor = MettColors.SurfaceElevated,
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 180.dp)
                        .verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    options.forEach { opt ->
                        val isSel = selected?.first == opt.first
                        Surface(
                            color = if (isSel) MettColors.AccentSoft else MettColors.Surface,
                            shape = RoundedCornerShape(8.dp),
                            border = BorderStroke(1.dp, if (isSel) MettColors.Accent else MettColors.Border),
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { selected = opt },
                        ) {
                            Text(
                                opt.second,
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                                color = if (isSel) MettColors.Accent else MettColors.TextPrimary,
                                fontSize = 13.sp,
                            )
                        }
                    }
                }
                OutlinedTextField(
                    value = value,
                    onValueChange = { value = it },
                    label = { Text("Value") },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    val key = selected?.first ?: return@Button
                    onAdd(key, value)
                },
                enabled = selected != null && value.isNotBlank(),
            ) { Text("Add") }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("Cancel") }
        }
    )
}

@Composable
private fun RawXmpDialog(
    initialXml: String,
    onDismiss: () -> Unit,
    onSave: (String) -> Unit,
) {
    var xml by remember { mutableStateOf(initialXml) }
    AlertDialog(
        containerColor = MettColors.SurfaceElevated,
        onDismissRequest = onDismiss,
        title = { Text("Raw XMP XML") },
        text = {
            OutlinedTextField(
                value = xml,
                onValueChange = { xml = it },
                modifier = Modifier
                    .fillMaxWidth()
                    .height(260.dp),
                textStyle = LocalTextStyle.current.copy(
                    fontFamily = FontFamily.Monospace,
                    fontSize = 11.sp,
                ),
                placeholder = { Text("Paste or edit XMP XML packet...") },
            )
        },
        confirmButton = {
            Button(onClick = { onSave(xml) }) { Text("Apply XML") }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("Cancel") }
        }
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun QuickCleanSheet(
    report: ImageReport,
    options: StripOptions,
    onChange: (StripOptions) -> Unit,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = MettColors.Surface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp)
                .padding(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Selective Metadata Clean", style = MaterialTheme.typography.titleLarge)
            Text(
                "Choose which sections to strip when saving a new copy. C2PA Content Credentials are read-only and untouched.",
                style = MaterialTheme.typography.bodySmall,
            )
            Spacer(Modifier.height(6.dp))
            CleanToggleRow(
                title = "Remove GPS Location",
                subtitle = if (report.fileInfo.hasGps) "Coordinates detected" else "No GPS tags found",
                checked = options.removeGps,
                onCheckedChange = { onChange(options.copy(removeGps = it)) },
            )
            if (report.fileInfo.isVideo) {
                CleanToggleRow(
                    title = "Remove All Video Metadata",
                    subtitle = "${report.videoTags.count { it.editable }} QuickTime / iTunes tags",
                    checked = options.removeAllVideoMeta,
                    onCheckedChange = { onChange(options.copy(removeAllVideoMeta = it)) },
                )
            } else {
                CleanToggleRow(
                    title = "Remove All EXIF",
                    subtitle = "${report.exifTags.size} camera / device tags",
                    checked = options.removeAllExif,
                    onCheckedChange = { onChange(options.copy(removeAllExif = it)) },
                )
                CleanToggleRow(
                    title = "Remove All IPTC",
                    subtitle = "${report.iptcTags.size} author / caption / keyword records",
                    checked = options.removeAllIptc,
                    onCheckedChange = { onChange(options.copy(removeAllIptc = it)) },
                )
            }
            CleanToggleRow(
                title = "Remove All XMP",
                subtitle = "${report.xmpTags.size} structured XMP fields",
                checked = options.removeAllXmp,
                onCheckedChange = { onChange(options.copy(removeAllXmp = it)) },
            )
            Spacer(Modifier.height(8.dp))
            Button(
                onClick = onDismiss,
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(10.dp),
            ) {
                Text("Done")
            }
        }
    }
}

@Composable
private fun CleanToggleRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Surface(
        color = MettColors.SurfaceElevated,
        shape = RoundedCornerShape(12.dp),
        modifier = Modifier
            .fillMaxWidth()
            .clickable { onCheckedChange(!checked) },
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.titleMedium, fontSize = 14.sp)
                Text(subtitle, style = MaterialTheme.typography.bodySmall)
            }
            Switch(checked = checked, onCheckedChange = onCheckedChange)
        }
    }
}

private fun mergePending(base: List<MetadataTag>, pending: Map<String, String?>): List<MetadataTag> {
    if (pending.isEmpty()) return base
    val out = base.toMutableList()
    for ((key, value) in pending) {
        if (value == null) {
            out.removeAll { it.key == key }
        } else {
            val idx = out.indexOfFirst { it.key == key }
            if (idx >= 0) {
                out[idx] = out[idx].copy(value = value)
            } else {
                val group = key.substringBefore(":").uppercase()
                out.add(
                    MetadataTag(
                        key = key,
                        label = key,
                        group = group,
                        value = value,
                        editable = true,
                        privacyFlag = null,
                    )
                )
            }
        }
    }
    return out
}

private fun formatBytes(bytes: Long): String = when {
    bytes >= 1_048_576 -> String.format("%.1f MB", bytes / 1_048_576.0)
    bytes >= 1_024 -> String.format("%.1f KB", bytes / 1_024.0)
    else -> "$bytes B"
}

private fun formatDuration(seconds: Double): String {
    val total = seconds.toLong().coerceAtLeast(0L)
    val h = total / 3600
    val m = (total % 3600) / 60
    val s = total % 60
    return if (h > 0) String.format("%d:%02d:%02d", h, m, s) else String.format("%d:%02d", m, s)
}

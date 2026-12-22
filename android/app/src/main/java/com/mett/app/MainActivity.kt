package com.mett.app

import android.content.ContentValues
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.lifecycleScope
import com.mett.app.ui.BatchItemState
import com.mett.app.ui.BatchUiState
import com.mett.app.ui.MettScreen
import com.mett.app.ui.MettTheme
import com.mett.app.ui.MettUiState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException

class MainActivity : ComponentActivity() {
    private var uiState by mutableStateOf(MettUiState())
    private var currentMediaFile: File? = null
    private var batchUris: List<Uri> = emptyList()

    private val pickMedia = registerForActivityResult(
        ActivityResultContracts.PickVisualMedia()
    ) { uri ->
        if (uri != null) {
            loadMedia(uri)
        }
    }

    private val pickMultipleMedia = registerForActivityResult(
        ActivityResultContracts.PickMultipleVisualMedia()
    ) { uris ->
        if (uris.isNotEmpty()) {
            loadBatchSelection(uris)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        handleIncomingIntent(intent)

        setContent {
            MettTheme {
                MettScreen(
                    state = uiState,
                    onPickMedia = {
                        pickMedia.launch(
                            PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)
                        )
                    },
                    onPickMultiple = {
                        pickMultipleMedia.launch(
                            PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)
                        )
                    },
                    onEditExif = { key, value ->
                        uiState = uiState.copy(
                            pendingExifEdits = uiState.pendingExifEdits + (key to value)
                        )
                    },
                    onEditIptc = { key, value ->
                        uiState = uiState.copy(
                            pendingIptcEdits = uiState.pendingIptcEdits + (key to value)
                        )
                    },
                    onEditXmp = { key, value ->
                        uiState = uiState.copy(
                            pendingXmpEdits = uiState.pendingXmpEdits + (key to value)
                        )
                    },
                    onEditVideo = { key, value ->
                        uiState = uiState.copy(
                            pendingVideoEdits = uiState.pendingVideoEdits + (key to value)
                        )
                    },
                    onRawXmpChange = { xml ->
                        uiState = uiState.copy(rawXmpOverride = xml)
                    },
                    onStripChange = { strip ->
                        uiState = uiState.copy(stripOptions = strip)
                    },
                    onResetEdits = {
                        uiState = uiState.copy(
                            pendingExifEdits = emptyMap(),
                            pendingIptcEdits = emptyMap(),
                            pendingXmpEdits = emptyMap(),
                            pendingVideoEdits = emptyMap(),
                            rawXmpOverride = null,
                            stripOptions = StripOptions(),
                        )
                    },
                    onSaveCopy = { saveEditedCopy() },
                    onBatchStripChange = { strip ->
                        uiState = uiState.copy(batch = uiState.batch.copy(stripOptions = strip))
                    },
                    onRunBatchExport = { runBatchExport() },
                    onClearBatch = {
                        batchUris = emptyList()
                        uiState = uiState.copy(batch = BatchUiState())
                    },
                    onDismissBanner = {
                        uiState = uiState.copy(statusMessage = null, errorMessage = null)
                    },
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIncomingIntent(intent)
    }

    override fun onDestroy() {
        super.onDestroy()
        currentMediaFile?.delete()
    }

    private fun handleIncomingIntent(intent: Intent?) {
        if (intent == null) return
        when (intent.action) {
            Intent.ACTION_SEND -> {
                val uri: Uri? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_STREAM)
                }
                if (uri != null) loadMedia(uri)
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                val uris: List<Uri> = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM).orEmpty()
                }
                if (uris.size == 1) loadMedia(uris.first())
                else if (uris.isNotEmpty()) loadBatchSelection(uris)
            }
            Intent.ACTION_VIEW -> {
                val uri = intent.data
                if (uri != null) loadMedia(uri)
            }
        }
    }

    private fun loadBatchSelection(uris: List<Uri>) {
        batchUris = uris
        val items = uris.mapIndexed { idx, uri ->
            val name = queryFileName(uri) ?: "media_${idx + 1}"
            val mime = contentResolver.getType(uri).orEmpty()
            BatchItemState(
                id = "${idx}_${uri}",
                fileName = name,
                isVideo = mime.startsWith("video/"),
            )
        }
        uiState = uiState.copy(
            batch = BatchUiState(
                items = items,
                stripOptions = StripOptions(removeGps = true),
            )
        )
    }

    private fun runBatchExport() {
        val uris = batchUris
        if (uris.isEmpty() || uiState.batch.isRunning) return
        val strip = uiState.batch.stripOptions
        val req = EditRequest(strip = strip)

        val resetItems = uiState.batch.items.map {
            it.copy(status = "Waiting...", isDone = false, isError = false)
        }
        uiState = uiState.copy(
            batch = uiState.batch.copy(
                items = resetItems,
                isRunning = true,
                completedCount = 0,
                failedCount = 0,
                finished = false,
            )
        )

        lifecycleScope.launch {
            var completed = 0
            var failed = 0

            for (i in uris.indices) {
                val uri = uris[i]
                updateBatchItem(i) { it.copy(status = "Processing...") }

                val outcome = withContext(Dispatchers.IO) {
                    var inTemp: File? = null
                    var outTemp: File? = null
                    try {
                        val name = queryFileName(uri) ?: "media_${i + 1}"
                        val extGuess = name.substringAfterLast('.', "bin").take(8)
                        inTemp = File.createTempFile("mett_bin_", ".$extGuess", cacheDir)
                        contentResolver.openInputStream(uri)?.use { input ->
                            inTemp.outputStream().use { output ->
                                input.copyTo(output, bufferSize = 256 * 1024)
                            }
                        } ?: throw IOException("Unable to read file.")

                        val report = RustBridge.inspectFile(inTemp.absolutePath).getOrThrow()
                        val outExt = extensionForMime(report.fileInfo.mimeType)
                        outTemp = File.createTempFile("mett_bout_", ".$outExt", cacheDir)

                        when (val editRes = RustBridge.applyEditsFile(inTemp.absolutePath, outTemp.absolutePath, req)) {
                            is ApplyEditsOutcome.Failure -> Result.failure(IllegalStateException(editRes.error))
                            is ApplyEditsOutcome.Success -> {
                                val savedLabel = saveFileToMediaStore(
                                    file = outTemp,
                                    originalName = name,
                                    mimeType = report.fileInfo.mimeType,
                                    isVideo = report.fileInfo.isVideo,
                                )
                                if (savedLabel != null) {
                                    Result.success(Pair(savedLabel, report.fileInfo.isVideo))
                                } else {
                                    Result.failure(IOException("Could not save to gallery."))
                                }
                            }
                        }
                    } catch (t: Throwable) {
                        Result.failure(t)
                    } finally {
                        inTemp?.delete()
                        outTemp?.delete()
                    }
                }

                outcome.onSuccess { (savedLabel, isVideo) ->
                    completed += 1
                    updateBatchItem(i) {
                        it.copy(
                            isVideo = isVideo,
                            status = "Saved to $savedLabel",
                            isDone = true,
                            isError = false,
                        )
                    }
                }.onFailure { err ->
                    failed += 1
                    updateBatchItem(i) {
                        it.copy(
                            status = err.message ?: "Export failed",
                            isDone = true,
                            isError = true,
                        )
                    }
                }

                uiState = uiState.copy(
                    batch = uiState.batch.copy(
                        completedCount = completed,
                        failedCount = failed,
                    )
                )
            }

            uiState = uiState.copy(
                batch = uiState.batch.copy(
                    isRunning = false,
                    finished = true,
                ),
                statusMessage = "Batch complete: $completed exported" +
                    if (failed > 0) ", $failed failed" else "",
            )
        }
    }

    private fun updateBatchItem(index: Int, transform: (BatchItemState) -> BatchItemState) {
        val current = uiState.batch.items.toMutableList()
        if (index in current.indices) {
            current[index] = transform(current[index])
            uiState = uiState.copy(batch = uiState.batch.copy(items = current))
        }
    }

    private fun loadMedia(uri: Uri) {
        uiState = MettUiState(isLoading = true)
        lifecycleScope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val name = queryFileName(uri) ?: "media"
                    val ext = name.substringAfterLast('.', "bin").take(8)
                    val tempFile = File.createTempFile("mett_in_", ".$ext", cacheDir)
                    contentResolver.openInputStream(uri)?.use { input ->
                        tempFile.outputStream().use { output ->
                            input.copyTo(output, bufferSize = 256 * 1024)
                        }
                    } ?: run {
                        tempFile.delete()
                        throw IOException("Unable to read selected file.")
                    }

                    val report = try {
                        RustBridge.inspectFile(tempFile.absolutePath).getOrThrow()
                    } catch (e: Throwable) {
                        tempFile.delete()
                        throw e
                    }

                    val bitmap = if (report.fileInfo.isVideo) {
                        decodeVideoThumbnail(tempFile.absolutePath, 256)
                    } else {
                        decodeImageThumbnail(tempFile.absolutePath, 256)
                    }
                    Triple(tempFile, name, Pair(bitmap, report))
                }
            }
            result.onSuccess { (tempFile, name, pair) ->
                currentMediaFile?.delete()
                currentMediaFile = tempFile
                uiState = MettUiState(
                    fileName = name,
                    previewBitmap = pair.first,
                    report = pair.second,
                )
            }.onFailure { err ->
                uiState = MettUiState(
                    errorMessage = err.message ?: "Failed to inspect file.",
                )
            }
        }
    }

    private fun saveEditedCopy() {
        val sourceFile = currentMediaFile ?: return
        val currentReport = uiState.report ?: return
        val req = EditRequest(
            strip = uiState.stripOptions,
            exifEdits = uiState.pendingExifEdits.map { TagEdit(it.key, it.value) },
            iptcEdits = uiState.pendingIptcEdits.map { TagEdit(it.key, it.value) },
            xmpEdits = uiState.pendingXmpEdits.map { TagEdit(it.key, it.value) },
            videoEdits = uiState.pendingVideoEdits.map { TagEdit(it.key, it.value) },
            rawXmpOverride = uiState.rawXmpOverride,
        )

        uiState = uiState.copy(isLoading = true)
        lifecycleScope.launch {
            val ext = extensionForMime(currentReport.fileInfo.mimeType)
            val outTemp = withContext(Dispatchers.IO) {
                File.createTempFile("mett_out_", ".$ext", cacheDir)
            }
            val outcome = withContext(Dispatchers.IO) {
                RustBridge.applyEditsFile(sourceFile.absolutePath, outTemp.absolutePath, req)
            }
            when (outcome) {
                is ApplyEditsOutcome.Failure -> {
                    outTemp.delete()
                    uiState = uiState.copy(
                        isLoading = false,
                        errorMessage = outcome.error,
                    )
                }
                is ApplyEditsOutcome.Success -> {
                    val savedLabel = withContext(Dispatchers.IO) {
                        saveFileToMediaStore(
                            file = outTemp,
                            originalName = uiState.fileName ?: "media",
                            mimeType = currentReport.fileInfo.mimeType,
                            isVideo = currentReport.fileInfo.isVideo,
                        )
                    }
                    if (savedLabel != null) {
                        currentMediaFile?.delete()
                        currentMediaFile = outTemp
                        uiState = uiState.copy(
                            isLoading = false,
                            report = outcome.report ?: uiState.report,
                            pendingExifEdits = emptyMap(),
                            pendingIptcEdits = emptyMap(),
                            pendingXmpEdits = emptyMap(),
                            pendingVideoEdits = emptyMap(),
                            rawXmpOverride = null,
                            stripOptions = StripOptions(),
                            statusMessage = "Saved to $savedLabel",
                        )
                    } else {
                        outTemp.delete()
                        uiState = uiState.copy(
                            isLoading = false,
                            errorMessage = "Could not save copy to gallery.",
                        )
                    }
                }
            }
        }
    }

    private fun saveFileToMediaStore(
        file: File,
        originalName: String,
        mimeType: String,
        isVideo: Boolean,
    ): String? {
        val base = originalName.substringBeforeLast('.')
        val ext = extensionForMime(mimeType)
        val outName = "${base}_mett_${System.currentTimeMillis() % 100000}.$ext"
        val collection = if (isVideo) {
            MediaStore.Video.Media.EXTERNAL_CONTENT_URI
        } else {
            MediaStore.Images.Media.EXTERNAL_CONTENT_URI
        }
        val relDir = if (isVideo) {
            "${Environment.DIRECTORY_MOVIES}/Mett"
        } else {
            "${Environment.DIRECTORY_PICTURES}/Mett"
        }
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, outName)
            put(MediaStore.MediaColumns.MIME_TYPE, mimeType)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(MediaStore.MediaColumns.RELATIVE_PATH, relDir)
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }
        }
        val uri = contentResolver.insert(collection, values) ?: return null
        return try {
            contentResolver.openOutputStream(uri)?.use { out ->
                file.inputStream().use { input ->
                    input.copyTo(out, bufferSize = 256 * 1024)
                }
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                values.clear()
                values.put(MediaStore.MediaColumns.IS_PENDING, 0)
                contentResolver.update(uri, values, null, null)
            }
            val folderLabel = if (isVideo) "Movies/Mett" else "Pictures/Mett"
            "$folderLabel/$outName"
        } catch (e: IOException) {
            contentResolver.delete(uri, null, null)
            null
        }
    }

    private fun extensionForMime(mimeType: String): String = when (mimeType) {
        "image/png" -> "png"
        "image/webp" -> "webp"
        "video/mp4" -> "mp4"
        "video/quicktime" -> "mov"
        else -> "jpg"
    }

    private fun queryFileName(uri: Uri): String? {
        return contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { cursor ->
                if (cursor.moveToFirst()) cursor.getString(0) else null
            }
    }

    private fun decodeImageThumbnail(path: String, targetSize: Int): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        var sample = 1
        while (bounds.outWidth / sample > targetSize * 2 || bounds.outHeight / sample > targetSize * 2) {
            sample *= 2
        }
        val opts = BitmapFactory.Options().apply { inSampleSize = sample }
        return BitmapFactory.decodeFile(path, opts)
    }

    private fun decodeVideoThumbnail(path: String, targetSize: Int): Bitmap? {
        val retriever = MediaMetadataRetriever()
        return try {
            retriever.setDataSource(path)
            val frame = retriever.getFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                ?: return null
            val scale = targetSize.toFloat() / maxOf(frame.width, frame.height).coerceAtLeast(1)
            if (scale < 1f) {
                Bitmap.createScaledBitmap(
                    frame,
                    (frame.width * scale).toInt().coerceAtLeast(1),
                    (frame.height * scale).toInt().coerceAtLeast(1),
                    true,
                )
            } else {
                frame
            }
        } catch (_: Throwable) {
            null
        } finally {
            try {
                retriever.release()
            } catch (_: Throwable) {
            }
        }
    }
}

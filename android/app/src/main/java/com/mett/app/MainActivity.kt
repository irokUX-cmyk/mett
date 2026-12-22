package com.mett.app

import android.content.ContentValues
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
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
import com.mett.app.ui.MettScreen
import com.mett.app.ui.MettTheme
import com.mett.app.ui.MettUiState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.IOException

class MainActivity : ComponentActivity() {
    private var uiState by mutableStateOf(MettUiState())
    private var currentImageBytes: ByteArray? = null

    private val pickMedia = registerForActivityResult(
        ActivityResultContracts.PickVisualMedia()
    ) { uri ->
        if (uri != null) {
            loadImage(uri)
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
                    onPickImage = {
                        pickMedia.launch(
                            PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)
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
                            rawXmpOverride = null,
                            stripOptions = StripOptions(),
                        )
                    },
                    onSaveCopy = { saveEditedCopy() },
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

    private fun handleIncomingIntent(intent: Intent?) {
        if (intent == null) return
        val uri: Uri? = when (intent.action) {
            Intent.ACTION_SEND -> {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_STREAM)
                }
            }
            Intent.ACTION_VIEW -> intent.data
            else -> null
        }
        if (uri != null) {
            loadImage(uri)
        }
    }

    private fun loadImage(uri: Uri) {
        uiState = MettUiState(isLoading = true)
        lifecycleScope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val bytes = contentResolver.openInputStream(uri)?.use { it.readBytes() }
                        ?: throw IOException("Unable to read selected file.")
                    val name = queryFileName(uri) ?: "image"
                    val bitmap = decodeThumbnail(bytes, 256)
                    val report = RustBridge.inspectImage(bytes).getOrThrow()
                    Triple(bytes, name, Pair(bitmap, report))
                }
            }
            result.onSuccess { (bytes, name, pair) ->
                currentImageBytes = bytes
                uiState = MettUiState(
                    fileName = name,
                    previewBitmap = pair.first,
                    report = pair.second,
                )
            }.onFailure { err ->
                uiState = MettUiState(
                    errorMessage = err.message ?: "Failed to inspect image.",
                )
            }
        }
    }

    private fun saveEditedCopy() {
        val sourceBytes = currentImageBytes ?: return
        val currentReport = uiState.report ?: return
        val req = EditRequest(
            strip = uiState.stripOptions,
            exifEdits = uiState.pendingExifEdits.map { TagEdit(it.key, it.value) },
            iptcEdits = uiState.pendingIptcEdits.map { TagEdit(it.key, it.value) },
            xmpEdits = uiState.pendingXmpEdits.map { TagEdit(it.key, it.value) },
            rawXmpOverride = uiState.rawXmpOverride,
        )

        uiState = uiState.copy(isLoading = true)
        lifecycleScope.launch {
            val outcome = withContext(Dispatchers.IO) {
                RustBridge.applyEdits(sourceBytes, req)
            }
            when (outcome) {
                is ApplyEditsOutcome.Failure -> {
                    uiState = uiState.copy(
                        isLoading = false,
                        errorMessage = outcome.error,
                    )
                }
                is ApplyEditsOutcome.Success -> {
                    val savedName = withContext(Dispatchers.IO) {
                        saveToMediaStore(
                            bytes = outcome.bytes,
                            originalName = uiState.fileName ?: "image",
                            mimeType = currentReport.fileInfo.mimeType,
                        )
                    }
                    if (savedName != null) {
                        currentImageBytes = outcome.bytes
                        uiState = uiState.copy(
                            isLoading = false,
                            report = outcome.report ?: uiState.report,
                            pendingExifEdits = emptyMap(),
                            pendingIptcEdits = emptyMap(),
                            pendingXmpEdits = emptyMap(),
                            rawXmpOverride = null,
                            stripOptions = StripOptions(),
                            statusMessage = "Saved to Pictures/Mett/$savedName",
                        )
                    } else {
                        uiState = uiState.copy(
                            isLoading = false,
                            errorMessage = "Could not save copy to gallery.",
                        )
                    }
                }
            }
        }
    }

    private fun saveToMediaStore(bytes: ByteArray, originalName: String, mimeType: String): String? {
        val base = originalName.substringBeforeLast('.')
        val ext = when (mimeType) {
            "image/png" -> "png"
            "image/webp" -> "webp"
            else -> "jpg"
        }
        val outName = "${base}_mett_${System.currentTimeMillis() % 100000}.$ext"
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, outName)
            put(MediaStore.Images.Media.MIME_TYPE, mimeType)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/Mett")
                put(MediaStore.Images.Media.IS_PENDING, 1)
            }
        }
        val uri = contentResolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
            ?: return null
        return try {
            contentResolver.openOutputStream(uri)?.use { it.write(bytes) }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                values.clear()
                values.put(MediaStore.Images.Media.IS_PENDING, 0)
                contentResolver.update(uri, values, null, null)
            }
            outName
        } catch (e: IOException) {
            contentResolver.delete(uri, null, null)
            null
        }
    }

    private fun queryFileName(uri: Uri): String? {
        return contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { cursor ->
                if (cursor.moveToFirst()) cursor.getString(0) else null
            }
    }

    private fun decodeThumbnail(bytes: ByteArray, targetSize: Int): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        var sample = 1
        while (bounds.outWidth / sample > targetSize * 2 || bounds.outHeight / sample > targetSize * 2) {
            sample *= 2
        }
        val opts = BitmapFactory.Options().apply { inSampleSize = sample }
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
    }
}

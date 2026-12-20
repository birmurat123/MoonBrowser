package com.moonbrowser.android.storage

import android.content.Context
import com.google.gson.Gson
import com.moonbrowser.android.model.SavedTab
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption

data class SessionAutosaveData(
    val savedAtEpochSec: Long = 0L,
    val activeTabIndex: Int = 0,
    val tabs: List<SavedTab> = emptyList()
)

data class CrashRecoveryPrompt(
    val savedAtEpochSec: Long,
    val tabCount: Int,
    val previewTitles: List<String>,
    val session: SessionAutosaveData
)

/**
 * 100% local atomic session autosave & crash recovery store for Android.
 * Zero telemetry — never uploads crash logs or session data anywhere.
 */
class CrashRecoveryStore(context: Context) {
    private val gson = Gson()
    private val autosaveFile = File(context.filesDir, "session_autosave.json")
    private val activeMarker = File(context.filesDir, "session.active")
    private var lastHash: Int = 0

    fun detectUncleanExitAndMarkActive(): CrashRecoveryPrompt? {
        val wasUnclean = activeMarker.exists()
        val prompt = if (wasUnclean) {
            loadAutosave()?.let { saved ->
                val webTabs = saved.tabs.filter { it.url.isNotBlank() && it.url != "moon://newtab" }
                if (webTabs.isNotEmpty()) {
                    CrashRecoveryPrompt(
                        savedAtEpochSec = saved.savedAtEpochSec,
                        tabCount = webTabs.size,
                        previewTitles = webTabs.take(4).map { it.title.ifBlank { it.url } },
                        session = saved
                    )
                } else null
            }
        } else null

        try {
            activeMarker.writeText("ts=${System.currentTimeMillis() / 1000L}\n")
        } catch (_: Exception) {
        }
        return prompt
    }

    fun markCleanExit() {
        try {
            if (activeMarker.exists()) activeMarker.delete()
        } catch (_: Exception) {
        }
    }

    fun autosaveIfDirty(tabs: List<SavedTab>, activeTabIndex: Int, force: Boolean = false): Boolean {
        val hash = computeHash(tabs, activeTabIndex)
        if (!force && hash == lastHash && autosaveFile.exists()) return false
        return try {
            val payload = SessionAutosaveData(
                savedAtEpochSec = System.currentTimeMillis() / 1000L,
                activeTabIndex = activeTabIndex,
                tabs = tabs
            )
            val tmp = File(autosaveFile.parentFile, "session_autosave.json.tmp")
            tmp.writeText(gson.toJson(payload))
            Files.move(tmp.toPath(), autosaveFile.toPath(), StandardCopyOption.REPLACE_EXISTING)
            lastHash = hash
            true
        } catch (_: Exception) {
            false
        }
    }

    private fun loadAutosave(): SessionAutosaveData? {
        if (!autosaveFile.exists()) return null
        return try {
            gson.fromJson(autosaveFile.readText(), SessionAutosaveData::class.java)
        } catch (_: Exception) {
            null
        }
    }

    private fun computeHash(tabs: List<SavedTab>, activeIdx: Int): Int {
        var h = activeIdx
        for (t in tabs) {
            h = 31 * h + t.url.hashCode()
            h = 31 * h + t.title.hashCode()
            h = 31 * h + if (t.pinned) 1 else 0
            h = 31 * h + (t.groupId?.hashCode() ?: 0)
        }
        return h
    }
}

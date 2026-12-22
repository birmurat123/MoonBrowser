package com.moonbrowser.android.storage

import android.content.Context
import com.google.gson.Gson
import com.google.gson.JsonElement
import com.google.gson.JsonObject
import com.google.gson.JsonParser
import com.moonbrowser.android.model.SavedTab
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption

data class SessionAutosaveData(
    @com.google.gson.annotations.SerializedName("savedAtEpochSec")
    val savedAtEpochSec: Long = 0L,
    @com.google.gson.annotations.SerializedName("activeTabIndex")
    val activeTabIndex: Int = 0,
    @com.google.gson.annotations.SerializedName("tabs")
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
class CrashRecoveryStore internal constructor(filesDir: File) {
    constructor(context: Context) : this(context.filesDir)

    private val gson = Gson()
    private val autosaveFile = File(filesDir, "session_autosave.json")
    private val activeMarker = File(filesDir, "session.active")
    private var lastHash: Int = 0

    fun detectUncleanExitAndMarkActive(): CrashRecoveryPrompt? {
        val prompt = try {
            val wasUnclean = activeMarker.exists()
            if (wasUnclean) {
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
        } catch (_: Throwable) {
            // A corrupt or unreadable autosave must never block startup.
            discardAutosave()
            null
        }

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

    /**
     * Reads the autosave defensively. Fields are read by name from the JSON tree, so the
     * result never depends on generic type signatures, and both the current keys and the
     * shortened keys written by an older obfuscated release ("a"/"b"/"c") are accepted.
     * Anything unreadable is deleted and treated as "no saved session".
     */
    private fun loadAutosave(): SessionAutosaveData? {
        if (!autosaveFile.exists()) return null
        return try {
            val root = JsonParser.parseString(autosaveFile.readText())
            if (!root.isJsonObject) {
                discardAutosave()
                return null
            }
            val obj = root.asJsonObject
            val tabsEl = pick(obj, "tabs", "c")
            val tabs = ArrayList<SavedTab>()
            if (tabsEl != null && tabsEl.isJsonArray) {
                for (el in tabsEl.asJsonArray) {
                    parseTab(el)?.let { tabs.add(it) }
                }
            }
            SessionAutosaveData(
                savedAtEpochSec = longOf(pick(obj, "savedAtEpochSec", "a")),
                activeTabIndex = longOf(pick(obj, "activeTabIndex", "b")).toInt(),
                tabs = tabs
            )
        } catch (_: Throwable) {
            discardAutosave()
            null
        }
    }

    private fun discardAutosave() {
        try {
            if (autosaveFile.exists()) autosaveFile.delete()
        } catch (_: Throwable) {
        }
    }

    private fun pick(obj: JsonObject, primary: String, legacy: String): JsonElement? {
        val p = obj.get(primary)
        if (p != null && !p.isJsonNull) return p
        val l = obj.get(legacy)
        return if (l != null && !l.isJsonNull) l else null
    }

    private fun longOf(el: JsonElement?): Long {
        if (el == null || !el.isJsonPrimitive) return 0L
        return try {
            el.asLong
        } catch (_: Throwable) {
            0L
        }
    }

    private fun strOf(obj: JsonObject, key: String): String? {
        val el = obj.get(key) ?: return null
        if (!el.isJsonPrimitive) return null
        return try {
            el.asString
        } catch (_: Throwable) {
            null
        }
    }

    private fun parseTab(el: JsonElement): SavedTab? {
        if (!el.isJsonObject) return null
        val o = el.asJsonObject
        val url = strOf(o, "url") ?: return null
        val title = strOf(o, "title") ?: ""
        val pinned = try {
            o.get("pinned")?.takeIf { it.isJsonPrimitive }?.asBoolean ?: false
        } catch (_: Throwable) {
            false
        }
        val groupId = strOf(o, "groupId")
        val groupName = strOf(o, "groupName") ?: ""
        return SavedTab(url = url, title = title, pinned = pinned, groupId = groupId, groupName = groupName)
    }

    private fun computeHash(tabs: List<SavedTab>, activeIdx: Int): Int {
        var h = activeIdx
        for (t in tabs) {
            h = 31 * h + t.url.hashCode()
            h = 31 * h + t.title.hashCode()
            h = 31 * h + if (t.pinned) 1 else 0
            h = 31 * h + (t.groupId?.hashCode() ?: 0)
            h = 31 * h + ((t.groupName as String?)?.hashCode() ?: 0)
        }
        return h
    }
}

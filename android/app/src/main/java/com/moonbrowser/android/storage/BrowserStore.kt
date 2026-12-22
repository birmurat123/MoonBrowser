package com.moonbrowser.android.storage

import android.content.Context
import com.google.gson.Gson
import com.google.gson.GsonBuilder
import com.moonbrowser.android.model.Bookmark
import com.moonbrowser.android.model.HistoryEntry
import com.moonbrowser.android.model.PersistedBrowserState
import com.moonbrowser.android.model.SavedTab
import com.moonbrowser.android.model.SpeedDialItem
import com.moonbrowser.android.model.SupportedLanguages
import java.io.File

class BrowserStore internal constructor(
    private val filesDir: File,
    private val stateFile: File = File(filesDir, "browser_state.json")
) {
    constructor(context: Context) : this(context.filesDir)
    constructor(filesDir: File, profileId: String) : this(filesDir, ProfileManager(filesDir).stateFileFor(profileId))
    constructor(context: Context, profileId: String) : this(context.filesDir, profileId)

    private val gson: Gson = GsonBuilder().setPrettyPrinting().create()

    fun load(): PersistedBrowserState {
        return try {
            if (stateFile.exists()) {
                val raw = stateFile.readText()
                val parsed = gson.fromJson(raw, PersistedBrowserState::class.java)
                    ?: PersistedBrowserState()
                val safeSpeedDial = parsed.speedDial.orEmpty().ifEmpty { SpeedDialItem.defaults() }
                val safeForceDark = parsed.forceDarkDomains.orEmpty()
                val safeWebRtc = parsed.webrtcAllowedDomains.orEmpty()
                val safeZoom = parsed.siteZoom.orEmpty()
                val safeSettings = parsed.settings.copy(
                    proxyMode = parsed.settings.proxyMode.orEmpty().ifBlank { "off" },
                    proxyHost = parsed.settings.proxyHost.orEmpty(),
                    skippedUpdateVersion = parsed.settings.skippedUpdateVersion.orEmpty(),
                    toolbarButtons = com.moonbrowser.android.ui.ToolbarConfig.sanitize(parsed.settings.toolbarButtons),
                    readerTheme = com.moonbrowser.android.web.ReaderMode.sanitizeTheme(parsed.settings.readerTheme),
                    readerFontSizeSp = com.moonbrowser.android.web.ReaderMode.sanitizeFontSize(
                        if (parsed.settings.readerFontSizeSp == 0) com.moonbrowser.android.web.ReaderMode.DEFAULT_FONT_SP
                        else parsed.settings.readerFontSizeSp
                    ),
                    siteZoomLevels = com.moonbrowser.android.web.SiteControls.sanitizeZoomLevels(parsed.settings.siteZoomLevels),
                    onboardingCompleted = if (raw.contains("\"onboardingCompleted\"")) {
                        parsed.settings.onboardingCompleted
                    } else {
                        true
                    }
                )
                val base = parsed.copy(
                    settings = safeSettings,
                    speedDial = safeSpeedDial,
                    forceDarkDomains = safeForceDark,
                    webrtcAllowedDomains = safeWebRtc,
                    siteZoom = safeZoom,
                    bookmarks = sanitizeBookmarks(parsed.bookmarks),
                    history = sanitizeHistory(parsed.history),
                    adblockDisabledDomains = sanitizeStrings(parsed.adblockDisabledDomains),
                    savedTabs = sanitizeTabs(parsed.savedTabs),
                    jsDisabledDomains = sanitizeStrings(parsed.jsDisabledDomains),
                    autoplayBlockedDomains = sanitizeStrings(parsed.autoplayBlockedDomains),
                    autoplayAllowedDomains = sanitizeStrings(parsed.autoplayAllowedDomains),
                    notificationsAllowedDomains = sanitizeStrings(parsed.notificationsAllowedDomains),
                    notificationsBlockedDomains = sanitizeStrings(parsed.notificationsBlockedDomains),
                    downloads = (parsed.downloads as List<com.moonbrowser.android.model.DownloadEntry>?).orEmpty()
                        .filter { it.filename != null && it.url != null && !it.ephemeral }
                        .take(com.moonbrowser.android.model.DownloadHistory.MAX)
                )
                // Upgrade older v1.0 state files so v1.1 full tracker protection is ON by default
                if (!raw.contains("\"v11Migrated\": true")) {
                    base.copy(
                        settings = base.settings.copy(
                            annoyancesEnabled = true,
                            easyPrivacyEnabled = true,
                            privacyListsEnabled = true,
                            cookieBannersEnabled = true,
                            fingerprintingProtection = true,
                            stripTrackingParams = true,
                            redirectAmp = true,
                            blockAutoplaySound = true,
                            themePreset = base.settings.themePreset.orEmpty().ifBlank { "moon_purple" },
                            accentHex = base.settings.accentHex.orEmpty().ifBlank { "#7C8CFF" },
                            translateTargetLang = SupportedLanguages.sanitize(base.settings.translateTargetLang),
                            v11Migrated = true
                        )
                    )
                } else {
                    base
                }
            } else {
                PersistedBrowserState()
            }
        } catch (_: Exception) {
            PersistedBrowserState()
        }
    }

    fun save(state: PersistedBrowserState) {
        try {
            stateFile.parentFile?.let { if (!it.exists()) it.mkdirs() }
            val tmp = File(stateFile.parentFile, "browser_state.json.tmp")
            tmp.writeText(gson.toJson(state))
            java.nio.file.Files.move(
                tmp.toPath(),
                stateFile.toPath(),
                java.nio.file.StandardCopyOption.REPLACE_EXISTING
            )
        } catch (_: Exception) {
            // ignore disk errors
        }
    }

    companion object {
        // Gson can leave Kotlin non-null fields/lists as null (missing or explicit null in JSON),
        // and untyped list elements would surface as maps. Read through nullable views and keep
        // only well-formed entries so startup never hits a NullPointerException or ClassCastException.

        @Suppress("SENSELESS_COMPARISON", "UNCHECKED_CAST")
        private fun sanitizeTabs(list: List<SavedTab>?): List<SavedTab> {
            val raw = (list as List<Any?>?) ?: return emptyList()
            val out = ArrayList<SavedTab>(raw.size)
            for (item in raw) {
                val t = item as? SavedTab ?: continue
                val url = (t.url as String?) ?: continue
                val title = (t.title as String?) ?: ""
                val group = (t.groupName as String?) ?: ""
                out.add(
                    if (title !== t.title || group !== t.groupName) t.copy(url = url, title = title, groupName = group) else t
                )
            }
            return out
        }

        @Suppress("SENSELESS_COMPARISON", "UNCHECKED_CAST")
        private fun sanitizeBookmarks(list: List<Bookmark>?): List<Bookmark> {
            val raw = (list as List<Any?>?) ?: return emptyList()
            val out = ArrayList<Bookmark>(raw.size)
            for (item in raw) {
                val b = item as? Bookmark ?: continue
                val url = (b.url as String?) ?: continue
                val title = (b.title as String?) ?: ""
                out.add(if (title !== b.title) b.copy(url = url, title = title) else b)
            }
            return out
        }

        @Suppress("SENSELESS_COMPARISON", "UNCHECKED_CAST")
        private fun sanitizeHistory(list: List<HistoryEntry>?): List<HistoryEntry> {
            val raw = (list as List<Any?>?) ?: return emptyList()
            val out = ArrayList<HistoryEntry>(raw.size)
            for (item in raw) {
                val h = item as? HistoryEntry ?: continue
                val url = (h.url as String?) ?: continue
                val title = (h.title as String?) ?: ""
                out.add(if (title !== h.title) h.copy(url = url, title = title) else h)
            }
            return out
        }

        @Suppress("UNCHECKED_CAST")
        private fun sanitizeStrings(set: Set<String>?): Set<String> {
            val raw = (set as Set<Any?>?) ?: return emptySet()
            return raw.filterIsInstance<String>().toSet()
        }
    }
}

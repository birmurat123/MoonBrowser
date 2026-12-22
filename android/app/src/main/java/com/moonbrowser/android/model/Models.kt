package com.moonbrowser.android.model

import com.google.gson.annotations.SerializedName
import java.util.UUID

data class TabState(
    val id: String = UUID.randomUUID().toString(),
    val url: String = "moon://newtab",
    val title: String = "New Tab",
    val incognito: Boolean = false,
    val isGhost: Boolean = false,
    val sleeping: Boolean = false,
    val loading: Boolean = false,
    val progress: Int = 0,
    val canGoBack: Boolean = false,
    val canGoForward: Boolean = false,
    val blockedCount: Int = 0,
    val adsBlocked: Int = 0,
    val trackersBlocked: Int = 0,
    val fingerprintersBlocked: Int = 0,
    val cookieBannersBlocked: Int = 0,
    val pinned: Boolean = false,
    val muted: Boolean = false,
    val groupId: String? = null,
    /** Wave 2 opt-in named tab group ("" = none). */
    val groupName: String = "",
    val lastActiveMs: Long = System.currentTimeMillis()
)

data class TabGroup(
    val id: String,
    val name: String,
    val colorHex: Long
)

data class ClosedTab(
    val url: String,
    val title: String,
    val pinned: Boolean = false,
    val groupId: String? = null,
    val groupName: String = ""
)

data class SpeedDialItem(
    val id: String = UUID.randomUUID().toString(),
    val title: String,
    val url: String
) {
    companion object {
        fun defaults(): List<SpeedDialItem> = listOf(
            SpeedDialItem("sd-google", "Google", "https://www.google.com"),
            SpeedDialItem("sd-youtube", "YouTube", "https://www.youtube.com"),
            SpeedDialItem("sd-wiki", "Wikipedia", "https://en.wikipedia.org"),
            SpeedDialItem("sd-github", "GitHub", "https://github.com"),
            SpeedDialItem("sd-reddit", "Reddit", "https://www.reddit.com"),
            SpeedDialItem("sd-hn", "Hacker News", "https://news.ycombinator.com")
        )
    }
}

data class Bookmark(
    val id: String = UUID.randomUUID().toString(),
    val title: String,
    val url: String,
    val createdAt: Long = System.currentTimeMillis() / 1000L
)

data class HistoryEntry(
    val id: String = UUID.randomUUID().toString(),
    val title: String,
    val url: String,
    val visitedAt: Long = System.currentTimeMillis() / 1000L
)

data class DownloadEntry(
    val id: String = UUID.randomUUID().toString(),
    val downloadManagerId: Long = -1L,
    val filename: String,
    val url: String,
    val status: String = "downloading", // downloading | completed | failed | cancelled | missing
    val startedAt: Long = System.currentTimeMillis() / 1000L,
    val receivedBytes: Long = 0L,
    val totalBytes: Long = -1L,
    /** Ghost/private downloads stay in memory only. */
    val ephemeral: Boolean = false
)

object DownloadHistory {
    const val MAX = 50
    /** What may be written to disk: never Ghost/private items, newest first, capped. */
    fun forPersist(list: List<DownloadEntry>): List<DownloadEntry> =
        list.filterNot { it.ephemeral }.sortedByDescending { it.startedAt }.take(MAX)
    /** Only a completed item that MoonBrowser itself recorded (by DownloadManager id) may be opened. */
    fun canOpen(list: List<DownloadEntry>, id: String): DownloadEntry? =
        list.firstOrNull { it.id == id && it.downloadManagerId > 0 && it.status == "completed" }
}

data class BrowserSettings(
    val searchEngine: String = "google", // google | duckduckgo | bing | startpage | custom
    val customSearchUrl: String = "https://www.google.com/search?q=%s",
    val homepage: String = "moon://newtab",
    val httpsOnly: Boolean = true,
    val adblockEnabled: Boolean = true,
    val annoyancesEnabled: Boolean = true,
    val easyPrivacyEnabled: Boolean = true,
    val privacyListsEnabled: Boolean = true,
    val cookieBannersEnabled: Boolean = true,
    val fingerprintingProtection: Boolean = true,
    val stripTrackingParams: Boolean = true,
    val redirectAmp: Boolean = true,
    val blockAutoplaySound: Boolean = true,
    val sleepTimeoutMinutes: Int = 5, // 0 = never
    val restoreTabsOnStartup: Boolean = true,
    val themePreset: String = "moon_purple", // moon_purple | eclipse_red | nebula_teal | custom
    val accentHex: String = "#7C8CFF",
    val uiSoundsEnabled: Boolean = false,
    val hoverConverterEnabled: Boolean = false,
    val translateTargetLang: String = "en",
    val proxyMode: String = "off", // off | socks5 | http
    val proxyHost: String = "",
    val proxyPort: Int = 0,
    val onboardingCompleted: Boolean = false,
    val defaultBrowserPromptDismissed: Boolean = false,
    val skippedUpdateVersion: String = "",
    val highContrast: Boolean = false,
    val v11Migrated: Boolean = true,
    // Wave 1 opt-in features (all OFF by default)
    val backgroundPlaybackEnabled: Boolean = false,
    val keepLinksInBrowser: Boolean = false,
    val hideOpenInAppBanners: Boolean = false,
    val bottomToolbarEnabled: Boolean = false,
    val toolbarButtons: List<String> = com.moonbrowser.android.ui.ToolbarConfig.DEFAULT,
    // Wave 2 opt-in features (all OFF by default)
    val tabGroupsEnabled: Boolean = false,
    val pageTranslateEnabled: Boolean = false,
    val perSiteControlsEnabled: Boolean = false,
    val blockSiteNotificationsByDefault: Boolean = false,
    // Wave 3 opt-in features (all OFF by default)
    val userscriptsEnabled: Boolean = false,
    val mediaSaverEnabled: Boolean = false,
    val readerTheme: String = "dark",
    val readerFontSizeSp: Int = 18,
    val multiProfilesEnabled: Boolean = false,
    val mobileDevToolsEnabled: Boolean = false,
    // Wave 4 opt-in features (all OFF by default)
    val lanSyncEnabled: Boolean = false,
    val siteZoomLevels: Map<String, Int> = emptyMap()
)

data class SavedTab(
    val url: String,
    val title: String,
    val pinned: Boolean = false,
    val groupId: String? = null,
    @SerializedName("groupName")
    val groupName: String = ""
)

data class PersistedBrowserState(
    val settings: BrowserSettings = BrowserSettings(),
    val bookmarks: List<Bookmark> = emptyList(),
    val history: List<HistoryEntry> = emptyList(),
    val adblockDisabledDomains: Set<String> = emptySet(),
    val forceDarkDomains: Set<String> = emptySet(),
    val webrtcAllowedDomains: Set<String> = emptySet(),
    val siteZoom: Map<String, Int> = emptyMap(),
    val speedDial: List<SpeedDialItem> = SpeedDialItem.defaults(),
    val savedTabs: List<SavedTab> = emptyList(),
    val activeTabIndex: Int = 0,
    val downloads: List<DownloadEntry> = emptyList(),
    // Wave 2 per-site controls (empty by default)
    val jsDisabledDomains: Set<String> = emptySet(),
    val autoplayBlockedDomains: Set<String> = emptySet(),
    val autoplayAllowedDomains: Set<String> = emptySet(),
    val notificationsAllowedDomains: Set<String> = emptySet(),
    val notificationsBlockedDomains: Set<String> = emptySet()
)

// --- Cross-Platform .moonvault Schema (100% compatible with Windows MoonBrowser) ---

data class VaultEntry(
    @SerializedName("id") val id: String = UUID.randomUUID().toString(),
    @SerializedName("origin") val origin: String,
    @SerializedName("domain") val domain: String,
    @SerializedName("username") val username: String,
    @SerializedName("password") val password: String,
    @SerializedName("notes") val notes: String = "",
    @SerializedName("totp_secret") val totpSecret: String? = null,
    @SerializedName("breached_count") val breachedCount: Long? = null,
    @SerializedName("breach_checked_at") val breachCheckedAt: Long? = null,
    @SerializedName("created_at") val createdAt: Long = System.currentTimeMillis() / 1000L,
    @SerializedName("updated_at") val updatedAt: Long = System.currentTimeMillis() / 1000L
)

data class TotpCode(
    val code: String,
    val remainingSecs: Long,
    val period: Long
)

data class VaultPayload(
    @SerializedName("version") val version: Int = 1,
    @SerializedName("entries") val entries: List<VaultEntry> = emptyList()
)

data class KdfMetadata(
    @SerializedName("algorithm") val algorithm: String = "argon2id",
    @SerializedName("memory_kib") val memoryKib: Int = 65536,
    @SerializedName("iterations") val iterations: Int = 3,
    @SerializedName("parallelism") val parallelism: Int = 1,
    @SerializedName("salt_b64") val saltB64: String
)

data class VaultFileEnvelope(
    @SerializedName("format") val format: String = "moonbrowser-vault",
    @SerializedName("version") val version: Int = 1,
    @SerializedName("kdf") val kdf: KdfMetadata,
    @SerializedName("cipher") val cipher: String = "aes-256-gcm",
    @SerializedName("nonce_b64") val nonceB64: String,
    @SerializedName("ciphertext_b64") val ciphertextB64: String
)

data class HttpsWarningPrompt(
    val tabId: String,
    val url: String,
    val host: String
)

data class SafeGuardWarningPrompt(
    val tabId: String,
    val url: String,
    val host: String,
    val kind: String,
    val title: String,
    val detail: String,
    val code: String
)

data class TabHangPrompt(
    val tabId: String,
    val url: String,
    val title: String,
    val kind: String // "hung" | "crashed"
)

data class PendingSavePassword(
    val origin: String,
    val domain: String,
    val username: String,
    val password: String
)

data class AdBlockMeta(
    val lastUpdatedEpochSec: Long = 0,
    val totalRules: Int = 0,
    val loadedLists: List<String> = listOf("bundled-starter")
)

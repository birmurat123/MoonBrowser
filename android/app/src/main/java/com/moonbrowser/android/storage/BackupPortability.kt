package com.moonbrowser.android.storage

import com.google.gson.Gson
import com.google.gson.GsonBuilder
import com.google.gson.JsonObject
import com.google.gson.JsonParser
import com.moonbrowser.android.model.Bookmark
import com.moonbrowser.android.model.BrowserSettings
import java.io.InputStream
import java.net.URI

/** Result of parsing an imported backup. */
sealed class BackupImportResult {
    data class Success(
        val bookmarks: List<Pair<String, String>>,
        val settings: BrowserSettings?,
        val rejected: Int
    ) : BackupImportResult()

    enum class Reason { TOO_LARGE, EMPTY, INVALID }
    data class Failure(val reason: Reason) : BackupImportResult()
}

/**
 * Account-free, fully local export / import of bookmarks and settings.
 * Export: Netscape bookmark HTML or a MoonBrowser JSON backup (bookmarks + settings).
 * Vault secrets, passwords, history and local file paths are never exported.
 * Import: strict validation (size / entry limits, safe URL schemes only).
 * On-demand only: no background work.
 */
object BackupPortability {
    const val MAX_BYTES = 2 * 1024 * 1024
    const val MAX_BOOKMARKS = 5000
    const val MAX_URL_LENGTH = 4096
    const val MAX_TITLE_LENGTH = 500
    const val FORMAT = "moonbrowser-backup"
    const val VERSION = 1

    private val gson: Gson = GsonBuilder().setPrettyPrinting().create()

    /** Only http(s) bookmark URLs are accepted; javascript:, file:, data:, content:, intent: etc. are rejected. */
    fun isSafeBookmarkUrl(url: String?): Boolean {
        if (url.isNullOrBlank() || url.length > MAX_URL_LENGTH) return false
        val u = url.trim()
        if (u.any { it.isISOControl() }) return false
        val lower = u.lowercase()
        if (!lower.startsWith("http://") && !lower.startsWith("https://")) return false
        return try {
            val uri = URI(u)
            val scheme = uri.scheme?.lowercase()
            (scheme == "http" || scheme == "https") && !uri.host.isNullOrBlank()
        } catch (_: Exception) {
            false
        }
    }

    private fun cleanTitle(title: String?, url: String): String {
        val t = title.orEmpty().filterNot { it.isISOControl() }.trim().take(MAX_TITLE_LENGTH)
        return t.ifEmpty { url }
    }

    private fun dedupeKey(url: String): String = url.trim().trimEnd('#').removeSuffix("/")

    // ---------------- Export ----------------

    private fun esc(s: String): String = s
        .replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
        .replace("\"", "&quot;")

    fun exportBookmarksHtml(bookmarks: List<Bookmark>): String {
        val sb = StringBuilder()
        sb.append("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n")
        sb.append("<!-- This is an automatically generated file.\n     It will be read and overwritten.\n     DO NOT EDIT! -->\n")
        sb.append("<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n")
        sb.append("<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n")
        for (b in bookmarks) {
            val url = (b.url as String?) ?: continue
            if (!isSafeBookmarkUrl(url)) continue
            val title = cleanTitle(b.title as String?, url)
            sb.append("    <DT><A HREF=\"").append(esc(url.trim())).append("\" ADD_DATE=\"")
                .append(b.createdAt).append("\">").append(esc(title)).append("</A>\n")
        }
        sb.append("</DL><p>\n")
        return sb.toString()
    }

    private data class BackupBookmark(val title: String, val url: String, val createdAt: Long)
    private data class BackupFile(
        val format: String,
        val version: Int,
        val exportedAt: Long,
        val bookmarks: List<BackupBookmark>,
        val settings: BrowserSettings?
    )

    fun exportBackupJson(bookmarks: List<Bookmark>, settings: BrowserSettings): String {
        val list = bookmarks.mapNotNull { b ->
            val url = (b.url as String?) ?: return@mapNotNull null
            if (!isSafeBookmarkUrl(url)) null else BackupBookmark(cleanTitle(b.title as String?, url), url.trim(), b.createdAt)
        }
        return gson.toJson(BackupFile(FORMAT, VERSION, System.currentTimeMillis() / 1000L, list, settings))
    }

    // ---------------- Import ----------------

    /** Reads at most [MAX_BYTES] + 1 bytes; returns null if the stream exceeds the limit. */
    fun readLimited(input: InputStream): ByteArray? {
        val out = java.io.ByteArrayOutputStream()
        val buf = ByteArray(16 * 1024)
        var total = 0
        while (true) {
            val n = input.read(buf)
            if (n < 0) break
            total += n
            if (total > MAX_BYTES) return null
            out.write(buf, 0, n)
        }
        return out.toByteArray()
    }

    fun importBytes(bytes: ByteArray?): BackupImportResult {
        if (bytes == null) return BackupImportResult.Failure(BackupImportResult.Reason.TOO_LARGE)
        if (bytes.size > MAX_BYTES) return BackupImportResult.Failure(BackupImportResult.Reason.TOO_LARGE)
        return importText(String(bytes, Charsets.UTF_8))
    }

    /** Accepts Netscape HTML, a MoonBrowser JSON backup, or a plain JSON bookmark array. */
    fun importText(raw: String?): BackupImportResult {
        if (raw == null) return BackupImportResult.Failure(BackupImportResult.Reason.EMPTY)
        if (raw.toByteArray(Charsets.UTF_8).size > MAX_BYTES) return BackupImportResult.Failure(BackupImportResult.Reason.TOO_LARGE)
        val text = raw.removePrefix("\uFEFF").trim()
        if (text.isEmpty()) return BackupImportResult.Failure(BackupImportResult.Reason.EMPTY)
        return try {
            if (text.startsWith("{") || text.startsWith("[")) importJson(text) else importHtml(text)
        } catch (_: Throwable) {
            BackupImportResult.Failure(BackupImportResult.Reason.INVALID)
        }
    }

    private fun finish(rawPairs: List<Pair<String?, String?>>, settings: BrowserSettings?): BackupImportResult {
        val seen = HashSet<String>()
        val out = ArrayList<Pair<String, String>>()
        var rejected = 0
        for ((title, url) in rawPairs) {
            if (out.size >= MAX_BOOKMARKS) { rejected++; continue }
            if (!isSafeBookmarkUrl(url)) { rejected++; continue }
            val u = url!!.trim()
            if (!seen.add(dedupeKey(u))) continue
            out.add(cleanTitle(title, u) to u)
        }
        if (out.isEmpty() && settings == null && rawPairs.isNotEmpty()) {
            return BackupImportResult.Failure(BackupImportResult.Reason.INVALID)
        }
        return BackupImportResult.Success(out, settings, rejected)
    }

    private val LINK = Regex(
        """<a\b[^>]*?\bhref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))[^>]*>(.*?)</a>""",
        setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL)
    )

    private fun importHtml(html: String): BackupImportResult {
        if (!html.contains("<a", ignoreCase = true)) return BackupImportResult.Failure(BackupImportResult.Reason.INVALID)
        val pairs = LINK.findAll(html).take(MAX_BOOKMARKS * 4).map { m ->
            val href = m.groupValues[1].ifEmpty { m.groupValues[2].ifEmpty { m.groupValues[3] } }
            val title = decodeEntities(m.groupValues[4].replace(Regex("<[^>]+>"), ""))
            title to decodeEntities(href).trim()
        }.toList()
        return finish(pairs, null)
    }

    private fun importJson(json: String): BackupImportResult {
        val root = JsonParser.parseString(json)
        val pairs = ArrayList<Pair<String?, String?>>()
        var settings: BrowserSettings? = null
        val arr = when {
            root.isJsonArray -> root.asJsonArray
            root.isJsonObject -> {
                val o = root.asJsonObject
                o.get("settings")?.takeIf { it.isJsonObject }?.let { settings = safeSettings(it.asJsonObject) }
                (o.get("bookmarks") ?: o.get("items"))?.takeIf { it.isJsonArray }?.asJsonArray
            }
            else -> null
        }
        if (arr != null) {
            for (el in arr) {
                if (pairs.size >= MAX_BOOKMARKS * 4) break
                if (!el.isJsonObject) continue
                val o = el.asJsonObject
                pairs.add(str(o, "title", "name") to str(o, "url", "href"))
            }
        } else if (settings == null) {
            return BackupImportResult.Failure(BackupImportResult.Reason.INVALID)
        }
        return finish(pairs, settings)
    }

    private fun str(o: JsonObject, vararg keys: String): String? {
        for (k in keys) {
            val el = o.get(k) ?: continue
            if (el.isJsonPrimitive && el.asJsonPrimitive.isString) return el.asString
        }
        return null
    }

    /**
     * Settings from a backup are untrusted: parse them, then keep only sane values and
     * drop anything that points at local files or uses unsafe schemes.
     */
    private fun safeSettings(obj: JsonObject): BrowserSettings? {
        val parsed = try {
            gson.fromJson(obj, BrowserSettings::class.java) ?: return null
        } catch (_: Throwable) {
            return null
        }
        val d = BrowserSettings()
        fun safePage(v: String?, fallback: String): String {
            val s = (v as String?)?.trim() ?: return fallback
            return if (s == "moon://newtab" || isSafeBookmarkUrl(s)) s else fallback
        }
        val engine = (parsed.searchEngine as String?)?.takeIf { it in setOf("google", "duckduckgo", "bing", "startpage", "custom") } ?: d.searchEngine
        val custom = (parsed.customSearchUrl as String?)?.trim()?.takeIf {
            isSafeBookmarkUrl(it.replace("%s", "q")) && it.contains("%s")
        } ?: d.customSearchUrl
        val theme = (parsed.themePreset as String?)?.takeIf { it in setOf("moon_purple", "eclipse_red", "nebula_teal", "custom") } ?: d.themePreset
        val accent = (parsed.accentHex as String?)?.takeIf { Regex("^#[0-9a-fA-F]{6}$").matches(it) } ?: d.accentHex
        val proxyMode = (parsed.proxyMode as String?)?.takeIf { it in setOf("off", "socks5", "http") } ?: "off"
        val proxyHost = (parsed.proxyHost as String?)?.takeIf { Regex("^[A-Za-z0-9.:\\-]*$").matches(it) && it.length <= 253 } ?: ""
        return parsed.copy(
            searchEngine = engine,
            customSearchUrl = custom,
            homepage = safePage(parsed.homepage, d.homepage),
            themePreset = theme,
            accentHex = accent,
            translateTargetLang = com.moonbrowser.android.model.SupportedLanguages.sanitize(parsed.translateTargetLang),
            proxyMode = proxyMode,
            proxyHost = proxyHost,
            proxyPort = parsed.proxyPort.coerceIn(0, 65535),
            sleepTimeoutMinutes = parsed.sleepTimeoutMinutes.coerceIn(0, 240),
            skippedUpdateVersion = "",
            toolbarButtons = com.moonbrowser.android.ui.ToolbarConfig.sanitize(parsed.toolbarButtons),
            v11Migrated = true,
            onboardingCompleted = true,
            defaultBrowserPromptDismissed = true
        )
    }

    private fun decodeEntities(s: String): String = s
        .replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"")
        .replace("&#39;", "'").replace("&apos;", "'")
        .replace(Regex("&#(\\d{1,7});")) { m -> m.groupValues[1].toIntOrNull()?.takeIf { it in 1..0x10FFFF }?.let { String(Character.toChars(it)) } ?: m.value }
        .replace("&amp;", "&")

    /** Merges imported bookmarks into [existing], skipping duplicates by URL. Returns (merged, added). */
    fun mergeBookmarks(existing: List<Bookmark>, imported: List<Pair<String, String>>): Pair<List<Bookmark>, Int> {
        val seen = existing.mapNotNull { (it.url as String?)?.let(::dedupeKey) }.toHashSet()
        val out = ArrayList(existing)
        var added = 0
        for ((title, url) in imported) {
            if (!isSafeBookmarkUrl(url)) continue
            if (seen.add(dedupeKey(url))) {
                out.add(Bookmark(title = title, url = url))
                added++
            }
        }
        return out to added
    }
}

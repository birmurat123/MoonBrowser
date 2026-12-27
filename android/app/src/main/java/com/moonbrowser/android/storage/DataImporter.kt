package com.moonbrowser.android.storage

import com.google.gson.JsonElement
import com.google.gson.JsonParser
import java.net.URI

data class ImportedPasswordRow(
    val origin: String,
    val username: String,
    val password: String,
    val notes: String,
    val totpSecret: String = ""
)

/**
 * Pure Kotlin local importer for browser bookmarks (.html / .json / .csv) and passwords (.csv).
 * Runs 100% on-device via Android Storage Access Framework (zero storage permissions required).
 */
object DataImporter {
    private const val MAX_BOOKMARKS_IMPORT_CHARS = 25 * 1024 * 1024
    private const val MAX_BOOKMARKS_COUNT = 50_000
    private const val MAX_JSON_DEPTH = 32

    fun parseBookmarks(rawText: String): List<Pair<String, String>> {
        if (rawText.length > MAX_BOOKMARKS_IMPORT_CHARS) return emptyList()
        val trimmed = rawText.trimStart('\uFEFF').trim()
        if (trimmed.isEmpty()) return emptyList()
        if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
            val fromJson = parseJsonBookmarks(trimmed)
            if (fromJson.isNotEmpty()) return fromJson.take(MAX_BOOKMARKS_COUNT)
        }
        val fromHtml = parseNetscapeHtmlBookmarks(trimmed)
        if (fromHtml.isNotEmpty()) return fromHtml.take(MAX_BOOKMARKS_COUNT)
        return parseCsvBookmarks(trimmed).take(MAX_BOOKMARKS_COUNT)
    }

    private fun parseCsvBookmarks(rawCsv: String): List<Pair<String, String>> {
        val rows = parseRfc4180Csv(rawCsv)
        if (rows.isEmpty()) return emptyList()
        val header = rows[0].map { it.trim().lowercase() }
        val urlIdx = header.indexOfFirst { it in setOf("url", "uri", "link", "href", "website", "address") }
        val titleIdx = header.indexOfFirst { it in setOf("title", "name", "label", "bookmark") }
        val folderIdx = header.indexOfFirst { it in setOf("folder", "category", "path", "group") }

        val out = ArrayList<Pair<String, String>>()
        if (urlIdx >= 0) {
            for (i in 1 until rows.size) {
                val r = rows[i]
                val url = r.getOrNull(urlIdx)?.trim().orEmpty()
                if (!url.startsWith("http://") && !url.startsWith("https://")) continue
                val baseTitle = (if (titleIdx >= 0) r.getOrNull(titleIdx)?.trim().orEmpty() else "").ifBlank { url }
                val folder = if (folderIdx >= 0) r.getOrNull(folderIdx)?.trim().orEmpty() else ""
                val title = if (folder.isNotEmpty()) "[$folder] $baseTitle" else baseTitle
                out.add(title to url)
            }
            return out
        }
        // Fallback: headerless CSV where each row has a URL in any column (e.g., title,url or url)
        for (r in rows) {
            val foundUrlIdx = r.indexOfFirst {
                val t = it.trim()
                t.startsWith("http://") || t.startsWith("https://")
            }
            if (foundUrlIdx < 0) continue
            val url = r[foundUrlIdx].trim()
            val title = r.withIndex()
                .firstOrNull { (idx, v) -> idx != foundUrlIdx && v.isNotBlank() }
                ?.value?.trim().orEmpty()
                .ifBlank { url }
            out.add(title to url)
        }
        return out
    }

    private fun parseJsonBookmarks(rawJson: String): List<Pair<String, String>> {
        val out = ArrayList<Pair<String, String>>()
        try {
            val root = JsonParser.parseString(rawJson)
            collectJsonBookmarks(root, out)
        } catch (_: Exception) {
        }
        return out
    }

    private fun collectJsonBookmarks(el: JsonElement?, out: MutableList<Pair<String, String>>, depth: Int = 0) {
        if (el == null || el.isJsonNull || depth > MAX_JSON_DEPTH || out.size >= MAX_BOOKMARKS_COUNT) return
        if (el.isJsonArray) {
            el.asJsonArray.forEach { collectJsonBookmarks(it, out, depth + 1) }
            return
        }
        if (!el.isJsonObject) return
        val obj = el.asJsonObject
        val url = obj.get("url")?.takeIf { it.isJsonPrimitive }?.asString
            ?: obj.get("uri")?.takeIf { it.isJsonPrimitive }?.asString
        if (url != null && (url.startsWith("http://") || url.startsWith("https://"))) {
            val title = obj.get("name")?.takeIf { it.isJsonPrimitive }?.asString?.trim()
                ?: obj.get("title")?.takeIf { it.isJsonPrimitive }?.asString?.trim()
                ?: url
            out.add((title.ifBlank { url }) to url)
        }
        obj.get("roots")?.let { collectJsonBookmarks(it, out, depth + 1) }
        obj.get("children")?.let { collectJsonBookmarks(it, out, depth + 1) }
        for ((k, v) in obj.entrySet()) {
            if (k != "roots" && k != "children" && (v.isJsonObject || v.isJsonArray)) {
                collectJsonBookmarks(v, out, depth + 1)
            }
        }
    }

    private val HTML_LINK_REGEX = Regex(
        """<a\b[^>]*\bhref\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s>]+))[^>]*>(.*?)</a>""",
        setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL)
    )

    private fun parseNetscapeHtmlBookmarks(html: String): List<Pair<String, String>> {
        val out = ArrayList<Pair<String, String>>()
        for (m in HTML_LINK_REGEX.findAll(html)) {
            val rawUrl = (m.groupValues[1].ifEmpty { m.groupValues[2].ifEmpty { m.groupValues[3] } }).trim()
            val url = decodeHtml(rawUrl)
            if (url.startsWith("http://") || url.startsWith("https://")) {
                val title = decodeHtml(m.groupValues[4].replace(Regex("<[^>]+>"), "").trim())
                out.add((title.ifBlank { url }) to url)
            }
        }
        return out
    }

    internal fun decodeHtml(s: String): String =
        s.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&apos;", "'")
            .replace("&amp;", "&")

    fun parsePasswordsCsv(rawText: String): List<ImportedPasswordRow> {
        val rows = parseRfc4180Csv(rawText.trimStart('\uFEFF'))
        if (rows.size < 2) return emptyList()
        val header = rows[0].map { it.trim().lowercase() }
        val urlIdx = header.indexOfFirst { it in setOf("url", "origin", "hostname", "website", "web site", "login_uri", "site") }
        val userIdx = header.indexOfFirst { it in setOf("username", "user", "login", "login_username", "email") }
        val passIdx = header.indexOfFirst { it in setOf("password", "pass", "login_password") }
        val noteIdx = header.indexOfFirst { it in setOf("note", "notes", "comment", "comments") }
        val nameIdx = header.indexOfFirst { it in setOf("name", "title") }
        val totpIdx = header.indexOfFirst { it in setOf("totp", "otp", "login_totp", "2fa", "totp_secret", "otpauth", "authenticator") }
        if (urlIdx < 0 || passIdx < 0) return emptyList()

        val out = ArrayList<ImportedPasswordRow>()
        for (i in 1 until rows.size) {
            val r = rows[i]
            val rawUrl = r.getOrNull(urlIdx)?.trim().orEmpty()
            val pass = r.getOrNull(passIdx).orEmpty()
            if (rawUrl.isEmpty() || pass.isEmpty()) continue
            val user = if (userIdx >= 0) r.getOrNull(userIdx)?.trim().orEmpty() else ""
            val note = (if (noteIdx >= 0) r.getOrNull(noteIdx)?.trim().orEmpty() else "")
                .ifBlank { if (nameIdx >= 0) r.getOrNull(nameIdx)?.trim().orEmpty() else "" }
            val totp = if (totpIdx >= 0) r.getOrNull(totpIdx)?.trim().orEmpty() else ""
            val origin = normalizeOrigin(rawUrl)
            out.add(ImportedPasswordRow(origin, user, pass, note, totp))
        }
        return out
    }

    private fun normalizeOrigin(rawUrl: String): String {
        return try {
            val uri = URI(if (rawUrl.contains("://")) rawUrl else "https://$rawUrl")
            val scheme = uri.scheme?.lowercase() ?: "https"
            val host = uri.host ?: return rawUrl
            val portPart = if (uri.port > 0 && uri.port != 80 && uri.port != 443) ":${uri.port}" else ""
            "$scheme://$host$portPart"
        } catch (_: Exception) {
            rawUrl
        }
    }

    private fun parseRfc4180Csv(input: String): List<List<String>> {
        val rows = ArrayList<List<String>>()
        var row = ArrayList<String>()
        val field = StringBuilder()
        var inQuotes = false
        var i = 0
        while (i < input.length) {
            val c = input[i]
            if (inQuotes) {
                if (c == '"') {
                    if (i + 1 < input.length && input[i + 1] == '"') {
                        field.append('"')
                        i += 2
                        continue
                    } else {
                        inQuotes = false
                    }
                } else {
                    field.append(c)
                }
            } else {
                when {
                    c == '"' && field.isEmpty() -> inQuotes = true
                    c == ',' -> {
                        row.add(field.toString())
                        field.setLength(0)
                    }
                    c == '\r' || c == '\n' -> {
                        if (c == '\r' && i + 1 < input.length && input[i + 1] == '\n') i++
                        row.add(field.toString())
                        field.setLength(0)
                        if (row.any { it.isNotBlank() }) rows.add(row)
                        row = ArrayList()
                    }
                    else -> field.append(c)
                }
            }
            i++
        }
        if (field.isNotEmpty() || row.isNotEmpty()) {
            row.add(field.toString())
            if (row.any { it.isNotBlank() }) rows.add(row)
        }
        return rows
    }
}

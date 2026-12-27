package com.moonbrowser.android.web

import com.google.gson.Gson
import com.google.gson.GsonBuilder
import com.google.gson.annotations.SerializedName
import com.google.gson.reflect.TypeToken
import java.io.File
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.nio.charset.StandardCharsets
import java.util.UUID

data class UserscriptMeta(
    @SerializedName("id") val id: String = "",
    @SerializedName("name") val name: String = "Untitled Userscript",
    @SerializedName("version") val version: String = "1.0",
    @SerializedName("description") val description: String = "",
    @SerializedName("matches") val matches: List<String> = emptyList(),
    @SerializedName("excludes") val excludes: List<String> = emptyList(),
    @SerializedName("runAt") val runAt: String = "document-end",
    @SerializedName("enabled") val enabled: Boolean = true,
    @SerializedName("filename") val filename: String = ""
)

data class UserscriptPreset(
    val id: String,
    val name: String,
    val description: String,
    val source: String
)

data class ParsedUserscriptHeader(
    val name: String? = null,
    val version: String? = null,
    val description: String? = null,
    val matches: List<String> = emptyList(),
    val excludes: List<String> = emptyList(),
    val runAt: String = "document-end"
)

class UserscriptManager(private val baseDir: File) {
    private val lock = Any()
    private val gson: Gson = GsonBuilder().create()
    private val sourceCache = HashMap<String, String>()

    private fun isSafeFilename(name: String): Boolean =
        name.isNotEmpty() && name.length <= 160 && !name.contains('/') && !name.contains('\\') && !name.contains("..")

    private val indexFile = File(baseDir, "index.json")
    private var scripts: MutableList<UserscriptMeta> = loadIndex()

    @Suppress("SENSELESS_COMPARISON")
    private fun loadIndex(): MutableList<UserscriptMeta> {
        if (!indexFile.isFile) return mutableListOf()
        return try {
            val type = object : TypeToken<List<UserscriptMeta>>() {}.type
            val parsed: List<UserscriptMeta> = gson.fromJson(indexFile.readText(), type) ?: return mutableListOf()
            parsed.mapNotNull { item ->
                val id = (item.id as String?).orEmpty()
                val fn = (item.filename as String?).orEmpty()
                if (id.isEmpty() || !isSafeFilename(fn)) return@mapNotNull null
                item.copy(
                    id = id,
                    name = (item.name as String?).orEmpty().ifBlank { "Untitled Userscript" },
                    version = (item.version as String?).orEmpty().ifBlank { "1.0" },
                    description = (item.description as String?).orEmpty(),
                    matches = (item.matches as List<String>?).orEmpty().filterNotNull(),
                    excludes = (item.excludes as List<String>?).orEmpty().filterNotNull(),
                    runAt = (item.runAt as String?).orEmpty().ifBlank { "document-end" },
                    filename = fn
                )
            }.toMutableList()
        } catch (_: Exception) {
            mutableListOf()
        }
    }

    private fun saveIndex() {
        try {
            if (!baseDir.exists()) baseDir.mkdirs()
            com.moonbrowser.android.storage.AtomicFiles.writeText(indexFile, gson.toJson(scripts))
        } catch (_: Exception) {}
    }

    fun hasEnabledScripts(): Boolean = synchronized(lock) { scripts.any { it.enabled } }

    fun list(): List<UserscriptMeta> = synchronized(lock) { scripts.toList() }

    fun getScriptSource(id: String): String? = synchronized(lock) {
        val meta = scripts.find { it.id == id } ?: return@synchronized null
        if (!isSafeFilename(meta.filename)) return@synchronized null
        sourceCache[meta.filename] ?: run {
            val f = File(baseDir, meta.filename)
            if (!f.isFile) return@synchronized null
            val text = f.readText()
            sourceCache[meta.filename] = text
            text
        }
    }

    fun saveScript(source: String, filenameHint: String? = null): UserscriptMeta {
        val trimmed = source.trim()
        require(trimmed.isNotEmpty()) { "Userscript source is empty" }
        require(trimmed.length <= 2 * 1024 * 1024) { "Userscript exceeds 2 MB limit" }
        val h = parseHeader(trimmed)
        val id = "us-" + UUID.randomUUID().toString().take(8)
        val name = h.name ?: filenameHint?.removeSuffix(".user.js")?.removeSuffix(".js")?.ifBlank { null } ?: "Untitled Userscript"
        val safeName = name.replace(Regex("[^A-Za-z0-9._-]"), "_").ifBlank { "script" }
        val filename = "$id-$safeName.user.js"
        if (!baseDir.exists()) baseDir.mkdirs()
        File(baseDir, filename).writeText(source)
        val meta = UserscriptMeta(
            id = id,
            name = name,
            version = h.version ?: "1.0",
            description = h.description ?: "",
            matches = h.matches.ifEmpty { listOf("*://*/*") },
            excludes = h.excludes,
            runAt = h.runAt,
            enabled = true,
            filename = filename
        )
        synchronized(lock) {
            scripts.add(meta)
            sourceCache[filename] = source
            saveIndex()
        }
        return meta
    }

    fun updateScript(id: String, source: String): UserscriptMeta {
        val trimmed = source.trim()
        require(trimmed.isNotEmpty()) { "Userscript source is empty" }
        require(trimmed.length <= 2 * 1024 * 1024) { "Userscript exceeds 2 MB limit" }
        val h = parseHeader(trimmed)
        return synchronized(lock) {
            val idx = scripts.indexOfFirst { it.id == id }
            require(idx >= 0) { "Userscript not found" }
            val existing = scripts[idx]
            require(isSafeFilename(existing.filename)) { "Invalid userscript filename" }
            if (!baseDir.exists()) baseDir.mkdirs()
            File(baseDir, existing.filename).writeText(source)
            sourceCache[existing.filename] = source
            val updated = existing.copy(
                name = h.name ?: existing.name,
                version = h.version ?: existing.version,
                description = h.description ?: "",
                matches = h.matches.ifEmpty { listOf("*://*/*") },
                excludes = h.excludes,
                runAt = h.runAt
            )
            scripts[idx] = updated
            saveIndex()
            updated
        }
    }

    fun toggleScript(id: String, enabled: Boolean): List<UserscriptMeta> = synchronized(lock) {
        val idx = scripts.indexOfFirst { it.id == id }
        if (idx >= 0) {
            scripts[idx] = scripts[idx].copy(enabled = enabled)
            saveIndex()
        }
        scripts.toList()
    }

    fun deleteScript(id: String): List<UserscriptMeta> = synchronized(lock) {
        val idx = scripts.indexOfFirst { it.id == id }
        if (idx >= 0) {
            val removed = scripts.removeAt(idx)
            if (isSafeFilename(removed.filename)) File(baseDir, removed.filename).delete()
            sourceCache.remove(removed.filename)
            saveIndex()
        }
        scripts.toList()
    }

    fun installPreset(presetId: String): UserscriptMeta {
        val preset = PRESETS.firstOrNull { it.id == presetId }
            ?: throw IllegalArgumentException("Unknown preset: $presetId")
        val existing = synchronized(lock) {
            scripts.firstOrNull { it.name.equals(preset.name, ignoreCase = true) }
        }
        if (existing != null) return existing
        return saveScript(preset.source, preset.id)
    }

    fun removePreset(presetId: String): List<UserscriptMeta> {
        val preset = PRESETS.firstOrNull { it.id == presetId } ?: return list()
        val id = synchronized(lock) {
            scripts.firstOrNull { it.name.equals(preset.name, ignoreCase = true) }?.id
        } ?: return list()
        return deleteScript(id)
    }

    /** Returns IIFE-wrapped scripts matching url; always empty when disabled, in Private/Ghost tabs, or on non-http(s) URLs. */
    fun scriptsForUrl(url: String, isGhostOrPrivate: Boolean, globallyEnabled: Boolean = true): List<String> {
        if (!globallyEnabled || isGhostOrPrivate) return emptyList()
        if (!isInjectableUrl(url)) return emptyList()
        val matched = synchronized(lock) {
            scripts.filter { scriptMatchesUrl(it, url) }
        }
        if (matched.isEmpty()) return emptyList()
        return matched.mapNotNull { meta ->
            if (!isSafeFilename(meta.filename)) return@mapNotNull null
            val cached = synchronized(lock) { sourceCache[meta.filename] }
            val code = cached ?: run {
                val f = File(baseDir, meta.filename)
                if (!f.isFile) return@mapNotNull null
                val text = f.readText()
                synchronized(lock) { sourceCache[meta.filename] = text }
                text
            }
            wrapIife(meta.name, code)
        }
    }

    companion object {
        private val quoteGson = Gson()
        const val MAX_URL_SCRIPT_BYTES = 256 * 1024

        val PRESETS: List<UserscriptPreset> = listOf(
            UserscriptPreset(
                id = "preset-shorts-redirect",
                name = "Redirect Shorts to Watch",
                description = "Opens vertical short video links in the standard video player.",
                source = """
// ==UserScript==
// @name Redirect Shorts to Watch
// @version 1.0
// @description Redirects /shorts/ URLs to /watch?v= player.
// @match *://*.youtube.com/shorts/*
// @match *://youtube.com/shorts/*
// ==/UserScript==
(function() {
  var m = location.pathname.match(/^\/shorts\/([A-Za-z0-9_-]+)/);
  if (m && m[1]) {
    location.replace('/watch?v=' + encodeURIComponent(m[1]));
  }
})();
                """.trimIndent()
            ),
            UserscriptPreset(
                id = "preset-enable-copy",
                name = "Enable Text Selection & Copy",
                description = "Restores text selection and copy on pages that block them.",
                source = """
// ==UserScript==
// @name Enable Text Selection & Copy
// @version 1.0
// @description Re-enables text selection, copy, and context menu.
// @match *://*/*
// ==/UserScript==
(function() {
  var st = document.createElement('style');
  st.textContent = '* { -webkit-user-select: text !important; user-select: text !important; }';
  (document.head || document.documentElement).appendChild(st);
  ['copy', 'cut', 'selectstart', 'contextmenu'].forEach(function(ev) {
    document.addEventListener(ev, function(e) { e.stopPropagation(); }, true);
  });
})();
                """.trimIndent()
            ),
            UserscriptPreset(
                id = "preset-expand-comments",
                name = "Auto-Expand Long Comments",
                description = "Automatically expands truncated 'Read more' comment blocks.",
                source = """
// ==UserScript==
// @name Auto-Expand Long Comments
// @version 1.0
// @description Clicks visible Read more / Show more buttons in comment sections.
// @match *://*/*
// ==/UserScript==
(function() {
  function expand() {
    var btns = document.querySelectorAll('button, a[role="button"]');
    var count = 0;
    for (var i = 0; i < btns.length && count < 15; i++) {
      var t = (btns[i].textContent || '').trim().toLowerCase();
      if (t === 'read more' || t === 'show more' || t === 'more replies') {
        btns[i].click();
        count++;
      }
    }
  }
  setTimeout(expand, 1200);
})();
                """.trimIndent()
            ),
            UserscriptPreset(
                id = "preset-clean-reader",
                name = "Clean Reader Typography",
                description = "Improves line spacing and readable width inside article elements.",
                source = """
// ==UserScript==
// @name Clean Reader Typography
// @version 1.0
// @description Comfortable line-height and paragraph spacing for articles.
// @match *://*/*
// ==/UserScript==
(function() {
  var st = document.createElement('style');
  st.textContent = 'article p, main article p { line-height: 1.7 !important; letter-spacing: 0.01em; max-width: 68ch; }';
  (document.head || document.documentElement).appendChild(st);
})();
                """.trimIndent()
            )
        )

        /** Strict HTTPS-only validation for remote .user.js URL installs. */
        fun isValidInstallUrl(url: String?): Boolean {
            val u = url?.trim().orEmpty()
            if (u.isEmpty() || u.length > 2048 || u.any { it.isWhitespace() || it.isISOControl() }) return false
            if (!u.startsWith("https://", ignoreCase = true)) return false
            val uri = try { URI(u) } catch (_: Exception) { return false }
            val scheme = uri.scheme?.lowercase() ?: return false
            return scheme == "https" && !uri.host.isNullOrBlank()
        }

        /** Downloads a userscript over HTTPS only, enforcing the 256 KB size cap. */
        fun fetchScriptFromUrl(url: String): String {
            val trimmed = url.trim()
            require(isValidInstallUrl(trimmed)) { "Only https:// URLs are allowed for userscript install" }
            val conn = (URL(trimmed).openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 10_000
                readTimeout = 10_000
                instanceFollowRedirects = true
                setRequestProperty("Accept", "application/javascript, text/javascript, text/plain, */*")
            }
            try {
                val code = conn.responseCode
                if (code !in 200..299) throw IOException("Server returned HTTP $code")
                val finalUrl = conn.url?.toString()
                if (!isValidInstallUrl(finalUrl)) throw IOException("Redirected to non-HTTPS URL")
                val out = ByteArrayOutputStream()
                val buf = ByteArray(4096)
                conn.inputStream.use { input ->
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        if (out.size() + n > MAX_URL_SCRIPT_BYTES) {
                            throw IllegalArgumentException("Userscript exceeds 256 KB limit")
                        }
                        out.write(buf, 0, n)
                    }
                }
                val text = out.toString(StandardCharsets.UTF_8.name()).trim()
                require(text.isNotEmpty()) { "Downloaded userscript is empty" }
                return text
            } finally {
                conn.disconnect()
            }
        }

        fun isInjectableUrl(url: String?): Boolean {
            val u = url?.trim().orEmpty()
            if (u.isEmpty()) return false
            val lower = u.lowercase()
            if (!lower.startsWith("http://") && !lower.startsWith("https://")) return false
            val uri = try { URI(u) } catch (_: Exception) { return false }
            val scheme = uri.scheme?.lowercase() ?: return false
            return (scheme == "http" || scheme == "https") && !uri.host.isNullOrBlank()
        }

        fun parseHeader(source: String): ParsedUserscriptHeader {
            var name: String? = null
            var version: String? = null
            var description: String? = null
            val matches = mutableListOf<String>()
            val excludes = mutableListOf<String>()
            var runAt = "document-end"
            var inHeader = false
            for (raw in source.lineSequence()) {
                val line = raw.trim()
                if (line.startsWith("//")) {
                    val body = line.trimStart('/').trim()
                    if (body == "==UserScript==") { inHeader = true; continue }
                    if (body == "==/UserScript==") break
                    if (!inHeader) continue
                    if (body.startsWith("@")) {
                        val parts = body.substring(1).split(Regex("\\s+"), limit = 2)
                        val key = parts.getOrNull(0)?.trim().orEmpty()
                        val value = parts.getOrNull(1)?.trim().orEmpty()
                        if (value.isEmpty()) continue
                        when (key) {
                            "name" -> if (name == null) name = value
                            "version" -> if (version == null) version = value
                            "description" -> if (description == null) description = value
                            "match", "include" -> if (!matches.contains(value)) matches.add(value)
                            "exclude" -> if (!excludes.contains(value)) excludes.add(value)
                            "run-at" -> runAt = when (value) {
                                "document-start" -> "document-start"
                                "document-idle" -> "document-idle"
                                else -> "document-end"
                            }
                        }
                    }
                } else if (inHeader && line.isNotEmpty()) {
                    break
                }
            }
            return ParsedUserscriptHeader(name, version, description, matches, excludes, runAt)
        }

        private fun globMatch(pattern: String, text: String): Boolean {
            var pi = 0
            var ti = 0
            var starPi = -1
            var starTi = 0
            while (ti < text.length) {
                when {
                    pi < pattern.length && pattern[pi] == text[ti] -> { pi++; ti++ }
                    pi < pattern.length && pattern[pi] == '*' -> { starPi = pi; starTi = ti; pi++ }
                    starPi != -1 -> { pi = starPi + 1; starTi++; ti = starTi }
                    else -> return false
                }
            }
            while (pi < pattern.length && pattern[pi] == '*') pi++
            return pi == pattern.length
        }

        fun urlMatchesPattern(url: String, pattern: String): Boolean {
            val pat = pattern.trim()
            if (pat.isEmpty() || !isInjectableUrl(url)) return false
            val uri = try { URI(url) } catch (_: Exception) { return false }
            val scheme = uri.scheme?.lowercase() ?: return false
            if (scheme != "http" && scheme != "https") return false
            if (pat == "<all_urls>" || pat == "*" || pat == "*://*/*") return true
            val idx = pat.indexOf("://")
            if (idx >= 0) {
                val patScheme = pat.substring(0, idx)
                if (patScheme != "*" && !patScheme.equals(scheme, ignoreCase = true)) return false
                val rest = pat.substring(idx + 3)
                val slash = rest.indexOf('/')
                val patHost = if (slash >= 0) rest.substring(0, slash) else rest
                val patPath = if (slash >= 0) rest.substring(slash) else "/*"
                val urlHost = uri.host?.lowercase().orEmpty()
                val hostOk = when {
                    patHost == "*" -> true
                    patHost.startsWith("*.") -> {
                        val suffix = patHost.substring(2).lowercase()
                        urlHost == suffix || urlHost.endsWith(".$suffix")
                    }
                    else -> globMatch(patHost.lowercase(), urlHost)
                }
                if (!hostOk) return false
                val pathWithQuery = buildString {
                    append(uri.rawPath?.ifEmpty { "/" } ?: "/")
                    uri.rawQuery?.let { append("?"); append(it) }
                }
                return globMatch(patPath, pathWithQuery)
            }
            return globMatch(pat, url)
        }

        fun scriptMatchesUrl(meta: UserscriptMeta, url: String): Boolean {
            if (!meta.enabled || meta.matches.isEmpty()) return false
            if (!isInjectableUrl(url)) return false
            if (meta.matches.none { urlMatchesPattern(url, it) }) return false
            return meta.excludes.none { urlMatchesPattern(url, it) }
        }

        fun wrapIife(name: String, source: String): String {
            val safeName = quoteGson.toJson(name)
            return "(function(){\"use strict\";try{\n$source\n}catch(e){console.error('[MoonBrowser Userscript ' + $safeName + ']', e);}})();"
        }
    }
}

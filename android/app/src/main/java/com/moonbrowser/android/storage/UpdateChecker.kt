package com.moonbrowser.android.storage

import com.google.gson.JsonObject
import com.google.gson.JsonParser
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.OutputStream
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

data class AppUpdateCheckResult(
    val status: String, // "up_to_date" | "update_available" | "skipped" | "blocked_in_proxy" | "error"
    val currentVersion: String,
    val latestVersion: String? = null,
    val notes: String? = null,
    val apkUrl: String? = null,
    val sumsUrl: String? = null,
    val sumsSigUrl: String? = null,
    val message: String
)

/**
 * Checks the public GitHub release once per launch (or on demand), downloads the APK only from
 * allowlisted GitHub hosts and refuses to install anything whose SHA-256 does not match SHA256SUMS.txt.
 */
object UpdateChecker {
    private const val REPO = "birmurat123/MoonBrowser"
    const val API_LATEST = "https://api.github.com/repos/$REPO/releases/latest"
    const val RELEASES_PAGE = "https://github.com/$REPO/releases/latest"
    const val DOWNLOAD_PREFIX = "https://github.com/$REPO/releases/download/"
    const val SUMS_NAME = "SHA256SUMS.txt"
    const val SUMS_SIG_NAME = "SHA256SUMS.txt.sig"
    private const val MAX_SIG_BYTES = 4L * 1024
    const val MAX_APK_BYTES = 250L * 1024 * 1024
    private const val MAX_SMALL_BYTES = 1L * 1024 * 1024
    private const val MAX_REDIRECTS = 6
    private val CDN_HOSTS = setOf("objects.githubusercontent.com", "release-assets.githubusercontent.com")

    fun expectedApkName(ver: String) = "MoonBrowser-$ver-android.apk"

    /** Strict MAJOR.MINOR.PATCH with an optional leading "v"; anything else is malformed. */
    fun parseSemver(tag: String): IntArray? {
        val parts = tag.trim().removePrefix("v").split('.')
        if (parts.size != 3) return null
        val out = IntArray(3)
        for (i in 0 until 3) {
            val p = parts[i]
            if (p.isEmpty() || p.length > 9 || !p.all { it in '0'..'9' }) return null
            if (p.length > 1 && p[0] == '0') return null
            out[i] = p.toInt()
        }
        return out
    }

    fun isNewer(latestTag: String, current: String): Boolean {
        val l = parseSemver(latestTag) ?: return false
        val c = parseSemver(current) ?: return false
        for (i in 0 until 3) {
            if (l[i] != c[i]) return l[i] > c[i]
        }
        return false
    }

    /** The automatic launch check never runs in Ghost mode or through a user proxy. */
    fun shouldAutoCheck(ghostActive: Boolean, proxyMode: Boolean) = !ghostActive && !proxyMode

    fun isAllowedInitialUrl(raw: String): Boolean {
        if (!raw.startsWith(DOWNLOAD_PREFIX)) return false
        val u = raw.toHttpUrlOrNull() ?: return false
        return u.isHttps && u.host == "github.com" && u.port == 443 && u.username.isEmpty() && u.password.isEmpty()
    }

    fun isAllowedRedirect(u: HttpUrl): Boolean {
        if (!u.isHttps || u.port != 443 || u.username.isNotEmpty() || u.password.isNotEmpty()) return false
        return when (u.host) {
            "github.com" -> u.encodedPath.startsWith("/$REPO/")
            in CDN_HOSTS -> true
            else -> false
        }
    }

    fun parseSha256Sums(text: String, filename: String): String? {
        for (line in text.lineSequence()) {
            val t = line.trim()
            val sp = t.indexOfFirst { it == ' ' || it == '\t' }
            if (sp != 64) continue
            val hash = t.substring(0, 64)
            val name = t.substring(64).trim().removePrefix("*")
            if (name == filename && hash.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }) {
                return hash.lowercase()
            }
        }
        return null
    }

    fun sha256File(f: File): String {
        val md = MessageDigest.getInstance("SHA-256")
        f.inputStream().use { input ->
            val buf = ByteArray(64 * 1024)
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                md.update(buf, 0, n)
            }
        }
        return md.digest().joinToString("") { "%02x".format(it) }
    }

    /** Fail closed: a missing entry or mismatch deletes the file. */
    fun verifyOrDelete(f: File, expected: String?): Boolean {
        val ok = expected != null && f.isFile && sha256File(f).equals(expected, ignoreCase = true)
        if (!ok) f.delete()
        return ok
    }

    fun sanitizeNotes(raw: String?): String =
        raw.orEmpty().filter { it == '\n' || it == '\t' || !it.isISOControl() }.trim().take(1500)

    private fun str(o: JsonObject, k: String): String? = o.get(k)?.takeIf { it.isJsonPrimitive }?.asString

    fun evaluateRelease(json: String, current: String, skipped: String, manual: Boolean): AppUpdateCheckResult {
        val upToDate = AppUpdateCheckResult("up_to_date", current, message = "You're up to date (v$current).")
        val obj = try {
            JsonParser.parseString(json).asJsonObject
        } catch (_: Exception) {
            return AppUpdateCheckResult("error", current, message = "Could not read the update information.")
        }
        if (obj.get("draft")?.asBoolean == true || obj.get("prerelease")?.asBoolean == true) return upToDate
        val tag = str(obj, "tag_name") ?: return upToDate
        if (parseSemver(tag) == null || !isNewer(tag, current)) return upToDate
        val ver = tag.trim().removePrefix("v")
        if (!manual && ver == skipped) return AppUpdateCheckResult("skipped", current, ver, message = "v$ver was skipped.")
        var apk: String? = null
        var sums: String? = null
        var sumsSig: String? = null
        obj.get("assets")?.takeIf { it.isJsonArray }?.asJsonArray?.forEach { el ->
            val a = el.takeIf { it.isJsonObject }?.asJsonObject ?: return@forEach
            val url = str(a, "browser_download_url") ?: return@forEach
            when (str(a, "name")) {
                expectedApkName(ver) -> if (isAllowedInitialUrl(url)) apk = url
                SUMS_NAME -> if (isAllowedInitialUrl(url)) sums = url
                SUMS_SIG_NAME -> if (isAllowedInitialUrl(url)) sumsSig = url
            }
        }
        return AppUpdateCheckResult(
            "update_available", current, ver, sanitizeNotes(str(obj, "body")), apk, sums, sumsSig,
            message = "MoonBrowser v$ver is available."
        )
    }

    private fun client(readSecs: Long) = OkHttpClient.Builder()
        .connectTimeout(10, TimeUnit.SECONDS)
        .readTimeout(readSecs, TimeUnit.SECONDS)
        .followRedirects(false)
        .followSslRedirects(false)
        .build()

    suspend fun checkForUpdate(
        currentVersion: String,
        skipped: String,
        manual: Boolean,
        isProxyMode: Boolean
    ): AppUpdateCheckResult = withContext(Dispatchers.IO) {
        if (isProxyMode) {
            return@withContext AppUpdateCheckResult(
                "blocked_in_proxy", currentVersion,
                message = "Update check is turned off while a proxy is active."
            )
        }
        try {
            val req = Request.Builder().url(API_LATEST)
                .header("User-Agent", "MoonBrowser-Android/$currentVersion")
                .header("Accept", "application/vnd.github+json")
                .build()
            client(10).newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) {
                    return@withContext AppUpdateCheckResult(
                        "error", currentVersion,
                        message = "Couldn't check for updates right now (HTTP ${resp.code}). Try again later."
                    )
                }
                val body = resp.body ?: return@withContext AppUpdateCheckResult("error", currentVersion, message = "Empty reply.")
                if (body.contentLength() > MAX_SMALL_BYTES) {
                    return@withContext AppUpdateCheckResult("error", currentVersion, message = "Reply too large.")
                }
                evaluateRelease(body.string(), currentVersion, skipped, manual)
            }
        } catch (_: Exception) {
            AppUpdateCheckResult("error", currentVersion, message = "Couldn't check for updates. Check your connection and try again.")
        }
    }

    /** GET with manual redirect handling: every hop must pass the allowlist. */
    private fun fetchTo(
        startUrl: String,
        maxBytes: Long,
        out: OutputStream,
        onProgress: (Long, Long) -> Unit,
        isCancelled: () -> Boolean
    ) {
        require(isAllowedInitialUrl(startUrl)) { "Download address is not allowed." }
        var url = startUrl.toHttpUrlOrNull()!!
        val http = client(30)
        repeat(MAX_REDIRECTS + 1) {
            val req = Request.Builder().url(url).header("User-Agent", "MoonBrowser-Android").build()
            http.newCall(req).execute().use { resp ->
                if (resp.isRedirect) {
                    val next = resp.header("Location")?.let { url.resolve(it) }
                        ?: throw IllegalStateException("Bad redirect.")
                    if (!isAllowedRedirect(next)) throw IllegalStateException("Blocked redirect to an untrusted host.")
                    url = next
                    return@repeat
                }
                if (!resp.isSuccessful) throw IllegalStateException("Download failed (HTTP ${resp.code}).")
                val body = resp.body ?: throw IllegalStateException("Empty download.")
                val total = body.contentLength()
                if (total > maxBytes) throw IllegalStateException("Download is larger than allowed.")
                var done = 0L
                body.byteStream().use { input ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        if (isCancelled()) throw InterruptedException("Cancelled.")
                        val n = input.read(buf)
                        if (n < 0) break
                        done += n
                        if (done > maxBytes) throw IllegalStateException("Download is larger than allowed.")
                        out.write(buf, 0, n)
                        onProgress(done, total)
                    }
                }
                return
            }
        }
        throw IllegalStateException("Too many redirects.")
    }

    /** Downloads APK + SHA256SUMS.txt into [dir] and returns the verified APK; throws with a friendly message otherwise. */
    suspend fun downloadVerified(
        res: AppUpdateCheckResult,
        dir: File,
        onProgress: (Long, Long) -> Unit,
        isCancelled: () -> Boolean
    ): File = withContext(Dispatchers.IO) {
        val ver = res.latestVersion ?: throw IllegalStateException("No version.")
        val apkUrl = res.apkUrl ?: throw IllegalStateException("The Android download is missing from this release.")
        val sumsUrl = res.sumsUrl ?: throw IllegalStateException("$SUMS_NAME is missing from this release.")
        val sumsSigUrl = res.sumsSigUrl ?: throw IllegalStateException("$SUMS_SIG_NAME is missing from this release.")
        dir.mkdirs()
        dir.listFiles()?.forEach { it.delete() }
        val sumsBuf = java.io.ByteArrayOutputStream()
        fetchTo(sumsUrl, MAX_SMALL_BYTES, sumsBuf, { _, _ -> }, isCancelled)
        val sigBuf = java.io.ByteArrayOutputStream()
        fetchTo(sumsSigUrl, MAX_SIG_BYTES, sigBuf, { _, _ -> }, isCancelled)
        val sumsBytes = sumsBuf.toByteArray()
        if (!ReleaseSignatureVerifier.verifyManifestSignature(sumsBytes, sigBuf.toByteArray())) {
            throw IllegalStateException("Release manifest signature verification failed. Update stopped for safety.")
        }
        val expected = parseSha256Sums(String(sumsBytes, Charsets.UTF_8), expectedApkName(ver))
            ?: throw IllegalStateException("No checksum for this download. Update stopped for safety.")
        val apk = File(dir, expectedApkName(ver))
        try {
            apk.outputStream().use { fetchTo(apkUrl, MAX_APK_BYTES, it, onProgress, isCancelled) }
        } catch (e: Exception) {
            apk.delete()
            throw e
        }
        if (!verifyOrDelete(apk, expected)) {
            throw IllegalStateException("Checksum mismatch. The download was deleted and nothing was installed.")
        }
        apk
    }
}

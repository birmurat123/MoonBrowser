package com.moonbrowser.android.privacy

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import java.net.URI
import java.net.URLDecoder
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

enum class BlockCategory {
    AD,
    TRACKER,
    FINGERPRINTER,
    COOKIE_BANNER
}

object PrivacyUtils {

    private val TRACKING_PARAMS = setOf(
        "utm_source", "utm_medium", "utm_campaign", "utm_term", "utm_content", "utm_id", "utm_cid",
        "utm_reader", "utm_name", "utm_social", "utm_social-type",
        "fbclid", "fb_action_ids", "fb_action_types", "fb_ref", "fb_source",
        "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "ymclid",
        "mc_eid", "mc_cid", "igshid", "igsh", "si", "spm", "vero_id",
        "hsctatracking", "_hsenc", "_hsmi", "mkt_tok", "oly_enc_id", "oly_anon_id",
        "wickedid", "twclid", "ttclid", "li_fat_id", "epik", "s_kwcid",
        "_ga", "_gl", "rb_clickid", "s_cid", "icid", "ncid", "cmpid", "zanpid",
        "awc", "cjevent", "irclickid", "ref_src", "ref_url", "srsltid"
    )

    private val FINGERPRINTER_SIGS = listOf(
        "fingerprintjs", "fpjs", "fpcdn.io", "fpnpmcdn.net", "clientjs", "evercookie",
        "device-fingerprint", "online-metrix.net", "px-cdn.net", "siftscience.com",
        "cdn.sift.com", "id5-sync.com", "rlcdn.com", "pippio.com", "tapad.com", "bluecava.com"
    )

    private val COOKIE_BANNER_SIGS = listOf(
        "cookielaw.org", "onetrust.com", "cookiebot.com", "trustarc.com", "consensu.org",
        "didomi.io", "usercentrics.eu", "osano.com", "cookieyes.com", "consentmanager.net",
        "fundingchoicesmessages.google.com", "cookieconsent", "cookie-banner"
    )

    private val TRACKER_SIGS = listOf(
        "google-analytics.com", "analytics.google.com", "googletagmanager.com",
        "connect.facebook.net", "pixel.facebook.com", "facebook.com/tr",
        "analytics.tiktok.com", "ads-twitter.com", "analytics.twitter.com",
        "bat.bing.com", "clarity.ms", "hotjar.com", "hotjar.io", "mixpanel.com",
        "segment.io", "segment.com", "amplitude.com", "heapanalytics.com",
        "fullstory.com", "mouseflow.com", "crazyegg.com", "luckyorange.com",
        "chartbeat.com", "parsely.com", "omtrdc.net", "2o7.net", "demdex.net",
        "scorecardresearch.com", "quantserve.com", "hs-analytics.net", "mktoresp.com",
        "pardot.com", "mc.yandex.ru", "eulerian.net", "at-o.net", "branch.io",
        "adjust.com", "appsflyer.com", "sentry-cdn.com", "nr-data.net",
        "/tracking-pixel", "/tracker/", "/analytics/", "/telemetry/"
    )

    fun classifyBlocked(url: String): BlockCategory {
        val lower = url.lowercase()
        if (FINGERPRINTER_SIGS.any { lower.contains(it) }) return BlockCategory.FINGERPRINTER
        if (COOKIE_BANNER_SIGS.any { lower.contains(it) }) return BlockCategory.COOKIE_BANNER
        if (TRACKER_SIGS.any { lower.contains(it) }) return BlockCategory.TRACKER
        return BlockCategory.AD
    }

    fun unwrapRedirectUrl(rawUrl: String): String? {
        return try {
            val uri = URI(rawUrl)
            val host = uri.host?.lowercase() ?: return null
            val path = uri.path?.lowercase() ?: ""
            val query = uri.rawQuery ?: return null

            fun findParam(keys: List<String>): String? {
                for (pair in query.split('&')) {
                    val idx = pair.indexOf('=')
                    if (idx <= 0) continue
                    val k = pair.substring(0, idx).lowercase()
                    if (k in keys) {
                        val v = URLDecoder.decode(pair.substring(idx + 1), "UTF-8").trim()
                        if (v.startsWith("https://") || v.startsWith("http://")) return v
                    }
                }
                return null
            }

            when {
                (host.contains(".google.") || host.startsWith("google.")) && path == "/url" ->
                    findParam(listOf("q", "url"))
                host in setOf("l.facebook.com", "lm.facebook.com", "l.messenger.com", "l.instagram.com") ->
                    findParam(listOf("u"))
                host in setOf("www.youtube.com", "youtube.com", "m.youtube.com") && path == "/redirect" ->
                    findParam(listOf("q"))
                host == "out.reddit.com" || host.endsWith(".safelinks.protection.outlook.com") ||
                    (host == "slack-redir.net" && path == "/link") ->
                    findParam(listOf("url"))
                host == "steamcommunity.com" && path.startsWith("/linkfilter") ->
                    findParam(listOf("u", "url"))
                host == "vk.com" && path == "/away.php" ->
                    findParam(listOf("to"))
                else -> null
            }
        } catch (_: Exception) {
            null
        }
    }

    fun rewriteAmpUrl(rawUrl: String): String? {
        return try {
            val uri = URI(rawUrl)
            val host = uri.host?.lowercase() ?: return null
            val path = uri.path ?: return null
            if ((host.contains(".google.") || host.startsWith("google.")) && path.startsWith("/amp/")) {
                val rest = path.removePrefix("/amp/")
                val target = if (rest.startsWith("s/")) {
                    "https://${rest.removePrefix("s/")}"
                } else if (rest.contains('.')) {
                    "https://$rest"
                } else {
                    return null
                }
                val q = uri.rawQuery?.let { "?$it" } ?: ""
                return target + q
            }
            if (host.endsWith(".cdn.ampproject.org")) {
                for (pref in listOf("/c/s/", "/v/s/", "/c/", "/v/")) {
                    if (path.startsWith(pref)) {
                        return "https://${path.removePrefix(pref)}"
                    }
                }
            }
            null
        } catch (_: Exception) {
            null
        }
    }

    fun stripTrackingParams(rawUrl: String): String {
        return try {
            val uri = URI(rawUrl)
            val scheme = uri.scheme?.lowercase() ?: return rawUrl
            if (scheme != "http" && scheme != "https") return rawUrl
            val rawQuery = uri.rawQuery ?: return rawUrl
            val host = uri.host?.lowercase() ?: ""
            val path = uri.path?.lowercase() ?: ""
            if (host.startsWith("accounts.") || host.startsWith("login.") || host.startsWith("auth.") ||
                path.contains("/oauth") || path.contains("/signin") || path.contains("/login")
            ) {
                return rawUrl
            }

            val kept = ArrayList<String>()
            var removed = 0
            for (pair in rawQuery.split('&')) {
                if (pair.isEmpty()) continue
                val eq = pair.indexOf('=')
                val key = (if (eq >= 0) pair.substring(0, eq) else pair).lowercase()
                val isTrack = key in TRACKING_PARAMS ||
                    key.startsWith("utm_") ||
                    key.startsWith("hsa_") ||
                    key.startsWith("pk_") ||
                    key.startsWith("mtm_")
                if (isTrack) removed++ else kept.add(pair)
            }
            if (removed == 0) return rawUrl

            val base = buildString {
                append(uri.scheme).append("://").append(uri.rawAuthority)
                append(uri.rawPath ?: "")
                if (kept.isNotEmpty()) append('?').append(kept.joinToString("&"))
                if (uri.rawFragment != null) append('#').append(uri.rawFragment)
            }
            base
        } catch (_: Exception) {
            rawUrl
        }
    }

    fun sanitizeNavigationUrl(rawUrl: String, stripParams: Boolean, redirectAmp: Boolean): String {
        var cur = unwrapRedirectUrl(rawUrl) ?: rawUrl
        if (redirectAmp) {
            cur = rewriteAmpUrl(cur) ?: cur
        }
        if (stripParams) {
            cur = stripTrackingParams(cur)
        }
        return cur
    }

    fun sha1HexUpper(input: String): String {
        val digest = MessageDigest.getInstance("SHA-1").digest(input.toByteArray(Charsets.UTF_8))
        return digest.joinToString("") { "%02X".format(it) }
    }

    /**
     * On-demand Have I Been Pwned k-anonymity check.
     * Sends ONLY the first 5 SHA-1 hex chars with Add-Padding: true.
     */
    suspend fun checkPasswordBreachHibp(password: String): Int = withContext(Dispatchers.IO) {
        val hash = sha1HexUpper(password)
        val prefix = hash.substring(0, 5)
        val suffix = hash.substring(5)
        val client = OkHttpClient.Builder()
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(12, TimeUnit.SECONDS)
            .build()
        val req = Request.Builder()
            .url("https://api.pwnedpasswords.com/range/$prefix")
            .header("User-Agent", "MoonBrowser/1.1 (Android)")
            .header("Add-Padding", "true")
            .build()
        client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) throw IllegalStateException("HIBP HTTP ${resp.code}")
            val body = resp.body?.string().orEmpty()
            for (line in body.lineSequence()) {
                val parts = line.trim().split(':')
                if (parts.size == 2 && parts[0].equals(suffix, ignoreCase = true)) {
                    return@withContext parts[1].trim().toIntOrNull() ?: 0
                }
            }
            0
        }
    }

    /**
     * Minimal self-contained ISO/IEC 18004 QR Code matrix generator (Byte mode, ECC-L, V1-V10)
     * for crisp 100% local QR code rendering on Android Compose Canvas (zero external libs).
     */
    fun generateQrMatrix(text: String): Array<BooleanArray> {
        val gfExp = IntArray(512)
        val gfLog = IntArray(256)
        var x = 1
        for (i in 0 until 255) {
            gfExp[i] = x
            gfLog[x] = i
            x = x shl 1
            if ((x and 0x100) != 0) x = x xor 0x11d
        }
        for (i in 255 until 512) gfExp[i] = gfExp[i - 255]

        fun gfMul(a: Int, b: Int) = if (a == 0 || b == 0) 0 else gfExp[gfLog[a] + gfLog[b]]
        fun rsEncode(data: ByteArray, ecCount: Int): ByteArray {
            var poly = intArrayOf(1)
            for (i in 0 until ecCount) {
                val next = IntArray(poly.size + 1)
                for (j in poly.indices) {
                    next[j] = next[j] xor poly[j]
                    next[j + 1] = next[j + 1] xor gfMul(poly[j], gfExp[i])
                }
                poly = next
            }
            val rem = IntArray(ecCount)
            for (b in data) {
                val factor = (b.toInt() and 0xFF) xor rem[0]
                for (j in 0 until ecCount - 1) rem[j] = rem[j + 1]
                rem[ecCount - 1] = 0
                if (factor != 0) {
                    for (j in 0 until ecCount) rem[j] = rem[j] xor gfMul(poly[j + 1], factor)
                }
            }
            return ByteArray(ecCount) { rem[it].toByte() }
        }

        data class Spec(
            val ver: Int,
            val ec: Int,
            val g1: Int,
            val d1: Int,
            val g2: Int,
            val d2: Int,
            val align: IntArray
        )
        val specs = listOf(
            Spec(1, 7, 1, 19, 0, 0, intArrayOf()),
            Spec(2, 10, 1, 34, 0, 0, intArrayOf(6, 18)),
            Spec(3, 15, 1, 55, 0, 0, intArrayOf(6, 22)),
            Spec(4, 20, 1, 80, 0, 0, intArrayOf(6, 26)),
            Spec(5, 26, 1, 108, 0, 0, intArrayOf(6, 30)),
            Spec(6, 18, 2, 68, 0, 0, intArrayOf(6, 34)),
            Spec(7, 20, 2, 78, 0, 0, intArrayOf(6, 22, 38)),
            Spec(8, 24, 2, 97, 0, 0, intArrayOf(6, 24, 42)),
            Spec(9, 30, 2, 116, 0, 0, intArrayOf(6, 26, 46)),
            Spec(10, 18, 2, 68, 2, 69, intArrayOf(6, 28, 50))
        )

        val rawBytes = text.take(250).toByteArray(Charsets.UTF_8)
        val spec = specs.firstOrNull { rawBytes.size + (if (it.ver < 10) 2 else 3) <= it.g1 * it.d1 + it.g2 * it.d2 }
            ?: specs.last()
        val totalData = spec.g1 * spec.d1 + spec.g2 * spec.d2
        val payload = rawBytes.copyOf(minOf(rawBytes.size, totalData - if (spec.ver < 10) 2 else 3))

        val bits = ArrayList<Int>(totalData * 8)
        fun push(v: Int, len: Int) {
            for (i in len - 1 downTo 0) bits.add((v ushr i) and 1)
        }
        push(0b0100, 4)
        push(payload.size, if (spec.ver < 10) 8 else 16)
        for (b in payload) push(b.toInt() and 0xFF, 8)
        val maxBits = totalData * 8
        repeat(minOf(4, maxBits - bits.size)) { bits.add(0) }
        while (bits.size % 8 != 0) bits.add(0)
        var tog = 0
        while (bits.size < maxBits) {
            push(if (tog == 0) 0xEC else 0x11, 8)
            tog = tog xor 1
        }

        val cw = ByteArray(totalData) { idx ->
            var v = 0
            for (j in 0 until 8) v = (v shl 1) or bits[idx * 8 + j]
            v.toByte()
        }
        val blocks = ArrayList<ByteArray>()
        val ecs = ArrayList<ByteArray>()
        var off = 0
        repeat(spec.g1) {
            val d = cw.copyOfRange(off, off + spec.d1); off += spec.d1
            blocks.add(d); ecs.add(rsEncode(d, spec.ec))
        }
        repeat(spec.g2) {
            val d = cw.copyOfRange(off, off + spec.d2); off += spec.d2
            blocks.add(d); ecs.add(rsEncode(d, spec.ec))
        }
        val finalBytes = ArrayList<Int>()
        for (i in 0 until maxOf(spec.d1, spec.d2)) {
            for (b in blocks) if (i < b.size) finalBytes.add(b[i].toInt() and 0xFF)
        }
        for (i in 0 until spec.ec) {
            for (e in ecs) finalBytes.add(e[i].toInt() and 0xFF)
        }

        val size = spec.ver * 4 + 17
        val mat = Array(size) { BooleanArray(size) }
        val fn = Array(size) { BooleanArray(size) }
        fun setMod(r: Int, c: Int, v: Boolean) {
            if (r in 0 until size && c in 0 until size) {
                mat[r][c] = v
                fn[r][c] = true
            }
        }
        fun drawFinder(r0: Int, c0: Int) {
            for (dr in -1..7) for (dc in -1..7) {
                val r = r0 + dr; val c = c0 + dc
                if (r !in 0 until size || c !in 0 until size) continue
                val dark = dr in 0..6 && dc in 0..6 &&
                    (dr == 0 || dr == 6 || dc == 0 || dc == 6 || (dr in 2..4 && dc in 2..4))
                setMod(r, c, dark)
            }
        }
        drawFinder(0, 0); drawFinder(0, size - 7); drawFinder(size - 7, 0)
        for (i in 8 until size - 8) {
            setMod(6, i, i % 2 == 0)
            setMod(i, 6, i % 2 == 0)
        }
        for (r0 in spec.align) for (c0 in spec.align) {
            if (fn[r0][c0]) continue
            for (dr in -2..2) for (dc in -2..2) {
                setMod(r0 + dr, c0 + dc, maxOf(kotlin.math.abs(dr), kotlin.math.abs(dc)) != 1)
            }
        }
        for (i in 0..8) if (i != 6) { fn[8][i] = true; fn[i][8] = true }
        for (i in 0 until 8) { fn[8][size - 1 - i] = true; fn[size - 1 - i][8] = true }
        setMod(size - 8, 8, true)

        if (spec.ver >= 7) {
            val vb = when (spec.ver) {
                7 -> 0x07c94
                8 -> 0x085bc
                9 -> 0x09a99
                else -> 0x0a4d3
            }
            for (i in 0 until 18) {
                val bit = ((vb ushr i) and 1) == 1
                val r = i / 3; val c = size - 11 + (i % 3)
                setMod(r, c, bit); setMod(c, r, bit)
            }
        }

        var bitIdx = 0
        val totalBits = finalBytes.size * 8
        var right = size - 1
        while (right >= 1) {
            if (right == 6) right = 5
            val up = ((right + 1) and 2) == 0
            for (v in 0 until size) {
                val r = if (up) size - 1 - v else v
                for (j in 0 until 2) {
                    val c = right - j
                    if (fn[r][c]) continue
                    var bit = 0
                    if (bitIdx < totalBits) {
                        bit = (finalBytes[bitIdx ushr 3] ushr (7 - (bitIdx and 7))) and 1
                        bitIdx++
                    }
                    if ((r + c) % 2 == 0) bit = bit xor 1
                    mat[r][c] = bit == 1
                }
            }
            right -= 2
        }

        val fmt = 0x77c4
        for (i in 0 until 15) {
            val bit = ((fmt ushr i) and 1) == 1
            if (i < 6) mat[i][8] = bit
            else if (i < 8) mat[i + 1][8] = bit
            else mat[size - 15 + i][8] = bit

            if (i < 8) mat[8][size - 1 - i] = bit
            else if (i < 9) mat[8][15 - i] = bit
            else mat[8][14 - i] = bit
        }
        return mat
    }
}

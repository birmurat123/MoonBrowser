package com.moonbrowser.android.sync

import com.google.gson.Gson
import com.google.gson.GsonBuilder
import com.moonbrowser.android.model.Bookmark
import com.moonbrowser.android.model.BrowserSettings
import com.moonbrowser.android.model.SavedTab
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.Inet4Address
import java.net.NetworkInterface
import java.net.ServerSocket
import java.net.Socket
import java.net.URL
import java.nio.charset.StandardCharsets
import java.security.GeneralSecurityException
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import javax.crypto.Cipher
import javax.crypto.Mac
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec

/**
 * Non-secret settings synced over local Wi-Fi.
 * Passwords, vault entries, cookies, and proxy credentials are NEVER included.
 */
data class LanSyncSettings(
    val searchEngine: String = "google",
    val homepage: String = "moon://newtab",
    val themePreset: String = "moon_purple",
    val accentHex: String = "#7C8CFF",
    val httpsOnly: Boolean = true,
    val adblockEnabled: Boolean = true,
    val translateTargetLang: String = "en",
    val readerTheme: String = "dark",
    val readerFontSizeSp: Int = 18
) {
    companion object {
        fun fromBrowserSettings(s: BrowserSettings): LanSyncSettings = LanSyncSettings(
            searchEngine = s.searchEngine,
            homepage = s.homepage,
            themePreset = s.themePreset,
            accentHex = s.accentHex,
            httpsOnly = s.httpsOnly,
            adblockEnabled = s.adblockEnabled,
            translateTargetLang = s.translateTargetLang,
            readerTheme = s.readerTheme,
            readerFontSizeSp = s.readerFontSizeSp
        )
    }

    fun applyTo(base: BrowserSettings): BrowserSettings = base.copy(
        searchEngine = searchEngine.ifBlank { base.searchEngine },
        homepage = homepage.ifBlank { base.homepage },
        themePreset = themePreset.ifBlank { base.themePreset },
        accentHex = accentHex.ifBlank { base.accentHex },
        httpsOnly = httpsOnly,
        adblockEnabled = adblockEnabled,
        translateTargetLang = translateTargetLang.ifBlank { base.translateTargetLang },
        readerTheme = readerTheme.ifBlank { base.readerTheme },
        readerFontSizeSp = readerFontSizeSp.coerceIn(14, 28)
    )
}

data class LanSyncPayload(
    val bookmarks: List<Bookmark> = emptyList(),
    val tabs: List<SavedTab> = emptyList(),
    val settings: LanSyncSettings = LanSyncSettings(),
    val updatedAt: Long = System.currentTimeMillis()
)

private data class EncryptedEnvelope(
    val v: Int = 1,
    val salt: String = "",
    val iv: String = "",
    val ct: String = ""
)

private data class ChallengeResponse(val serverNonce: String? = "", val salt: String? = "", val serverProof: String? = "")

/** Authenticated sync request: HMAC-SHA256 proof over a single-use challenge nonce. payload is set for push only. */
private data class AuthRequest(val nonce: String? = "", val mac: String? = "", val payload: String? = null, val clientNonce: String? = "")

/**
 * Account-free, opt-in local Wi-Fi sync using AES-256-GCM keyed from a random 256-bit pairing key.
 * Strictly restricted to private LAN IPv4 addresses; zero listeners run unless explicitly started.
 */
class LanSyncManager {
    private val running = AtomicBoolean(false)
    @Volatile
    private var serverSocket: ServerSocket? = null
    @Volatile
    private var serverThread: Thread? = null

    // Challenge-response state: outstanding single-use nonces and per-IP failure counters.
    private val pendingChallenges = ConcurrentHashMap<String, PendingChallenge>()
    private val authFailures = ConcurrentHashMap<String, FailureWindow>()

    private data class PendingChallenge(val salt: ByteArray, val clientNonceHex: String, val expiresAtMs: Long)
    private class FailureWindow(@Volatile var windowStartMs: Long, val count: AtomicInteger = AtomicInteger(0))

    val isHosting: Boolean get() = running.get()

    fun startHost(
        port: Int = DEFAULT_PORT,
        pinProvider: () -> String,
        localPayloadProvider: () -> LanSyncPayload,
        onMergedRemote: (LanSyncPayload) -> Unit
    ): Int {
        stopHost()
        // Port 0 asks the OS for a free ephemeral port. Tests use that so they do not
        // collide with the default LAN Sync port. Other out-of-range values still fall back.
        val bindPort = when {
            port == 0 -> 0
            port in 1024..65535 -> port
            else -> DEFAULT_PORT
        }
        val ss = ServerSocket(bindPort)
        ss.reuseAddress = true
        serverSocket = ss
        running.set(true)
        val t = Thread({
            while (running.get() && !ss.isClosed) {
                try {
                    val client = ss.accept()
                    handleClient(client, pinProvider, localPayloadProvider, onMergedRemote)
                } catch (_: IOException) {
                    if (!running.get()) break
                } catch (_: Throwable) {
                    // ignore malformed client
                }
            }
        }, "MoonLanSyncHost").apply {
            isDaemon = true
            start()
        }
        serverThread = t
        return ss.localPort
    }

    fun stopHost() {
        running.set(false)
        try { serverSocket?.close() } catch (_: Exception) {}
        serverSocket = null
        serverThread = null
    }

    private fun handleClient(
        socket: Socket,
        pinProvider: () -> String,
        localPayloadProvider: () -> LanSyncPayload,
        onMergedRemote: (LanSyncPayload) -> Unit
    ) {
        socket.use { s ->
            s.soTimeout = SOCKET_TIMEOUT_MS
            val remoteIp = s.inetAddress?.hostAddress.orEmpty()
            if (!isPrivateLanHost(remoteIp)) {
                writeHttpResponse(s, 403, "Forbidden")
                return
            }
            val input = BufferedInputStream(s.getInputStream())
            val req = readHttpRequest(input) ?: run {
                writeHttpResponse(s, 400, "Bad Request")
                return
            }
            val pin = pinProvider().trim()
            if (!isStrongPairingKey(pin)) {
                writeHttpResponse(s, 403, "PIN not configured")
                return
            }
            // Brute-force guard: too many failed PIN proofs from one IP -> temporarily refuse.
            if (isRateLimited(remoteIp)) {
                writeHttpResponse(s, 429, "Too Many Requests")
                return
            }
            when {
                req.method == "GET" && req.path == CHALLENGE_PATH -> {
                    pruneChallenges()
                    if (pendingChallenges.size >= MAX_PENDING_CHALLENGES) {
                        writeHttpResponse(s, 429, "Too Many Requests")
                        return
                    }
                    // Mutual authentication: the client sends its own nonce and the host must prove
                    // it knows the PIN (serverProof) before the client reveals its own proof.
                    val clientNonceHex = queryParam(req.query, "cn")?.trim()?.lowercase().orEmpty()
                    if (!isValidClientNonce(clientNonceHex)) {
                        writeHttpResponse(s, 400, "Missing or invalid client nonce")
                        return
                    }
                    val nonce = ByteArray(NONCE_BYTES).also { rng.nextBytes(it) }
                    val salt = ByteArray(SALT_BYTES).also { rng.nextBytes(it) }
                    val nonceHex = toHex(nonce)
                    pendingChallenges[nonceHex] = PendingChallenge(salt, clientNonceHex, System.currentTimeMillis() + CHALLENGE_TTL_MS)
                    val serverProof = toHex(proofMac(pin, salt, "server:$clientNonceHex:$nonceHex"))
                    val body = "{\"serverNonce\":\"$nonceHex\",\"salt\":\"${Base64.getEncoder().encodeToString(salt)}\",\"serverProof\":\"$serverProof\"}"
                    writeHttpResponse(s, 200, body, "application/json")
                }
                // Security: never serve sync ciphertext to an unauthenticated GET. Clients must
                // prove knowledge of the PIN via POST /moon-sync with a challenge HMAC.
                req.method == "GET" && req.path == SYNC_PATH -> {
                    writeHttpResponse(s, 403, "Authentication required: use challenge-response")
                }
                req.method == "POST" && req.path == SYNC_PATH -> {
                    val auth = try {
                        gson.fromJson(req.body, AuthRequest::class.java)
                    } catch (_: Exception) {
                        null
                    }
                    if (auth == null || !verifyChallenge(auth, pin)) {
                        recordAuthFailure(remoteIp)
                        writeHttpResponse(s, 403, "Invalid PIN or challenge")
                        return
                    }
                    val remotePayload = auth.payload
                    if (remotePayload.isNullOrBlank()) {
                        // Pull: authenticated read of the host payload.
                        val enc = encryptPayload(localPayloadProvider(), pin)
                        writeHttpResponse(s, 200, enc, "application/json")
                        return
                    }
                    val remote = try {
                        decryptPayload(remotePayload, pin)
                    } catch (_: Exception) {
                        writeHttpResponse(s, 403, "Invalid PIN or payload")
                        return
                    }
                    val merged = mergePayloads(localPayloadProvider(), remote)
                    onMergedRemote(merged)
                    val enc = encryptPayload(merged, pin)
                    writeHttpResponse(s, 200, enc, "application/json")
                }
                req.path != SYNC_PATH && req.path != CHALLENGE_PATH -> writeHttpResponse(s, 404, "Not Found")
                else -> writeHttpResponse(s, 405, "Method Not Allowed")
            }
        }
    }

    /**
     * Consumes the server nonce (single use) and checks the client proof
     * HMAC-SHA256(PBKDF2(pin, salt), "client:" + serverNonce + ":" + clientNonce) in constant time.
     */
    private fun verifyChallenge(auth: AuthRequest, pin: String): Boolean {
        val nonceHex = auth.nonce?.trim()?.lowercase().orEmpty()
        val macHex = auth.mac?.trim()?.lowercase().orEmpty()
        val clientNonceHex = auth.clientNonce?.trim()?.lowercase().orEmpty()
        if (nonceHex.length != NONCE_BYTES * 2 || macHex.length != 64) return false
        val pending = pendingChallenges.remove(nonceHex) ?: return false
        if (System.currentTimeMillis() > pending.expiresAtMs) return false
        if (clientNonceHex != pending.clientNonceHex) return false
        val given = fromHex(macHex) ?: return false
        val expected = proofMac(pin, pending.salt, "client:$nonceHex:$clientNonceHex")
        return MessageDigest.isEqual(expected, given)
    }

    private fun pruneChallenges() {
        val now = System.currentTimeMillis()
        pendingChallenges.entries.removeIf { now > it.value.expiresAtMs }
    }

    private fun isRateLimited(ip: String): Boolean {
        val w = authFailures[ip] ?: return false
        if (System.currentTimeMillis() - w.windowStartMs > AUTH_FAILURE_WINDOW_MS) {
            authFailures.remove(ip)
            return false
        }
        return w.count.get() >= MAX_AUTH_FAILURES
    }

    private fun recordAuthFailure(ip: String) {
        val now = System.currentTimeMillis()
        val w = authFailures.compute(ip) { _, old ->
            if (old == null || now - old.windowStartMs > AUTH_FAILURE_WINDOW_MS) FailureWindow(now) else old
        }!!
        w.count.incrementAndGet()
    }

    private data class SimpleHttpRequest(val method: String, val path: String, val body: String, val query: String = "")

    private fun readHttpRequest(input: BufferedInputStream): SimpleHttpRequest? {
        val headerBuf = ByteArrayOutputStream()
        var prev = 0
        var crlfCount = 0
        var total = 0
        while (total < 16_384) {
            val b = input.read()
            if (b == -1) return null
            headerBuf.write(b)
            total++
            if (b == '\n'.code && prev == '\r'.code) {
                crlfCount++
                if (crlfCount == 2) break
            } else if (b != '\r'.code) {
                crlfCount = 0
            }
            prev = b
        }
        val headerText = headerBuf.toString(StandardCharsets.UTF_8.name())
        val lines = headerText.split("\r\n")
        val reqLine = lines.firstOrNull()?.split(" ") ?: return null
        if (reqLine.size < 2) return null
        val method = reqLine[0].uppercase()
        val path = reqLine[1].substringBefore('?')
        val query = reqLine[1].substringAfter('?', "")
        var contentLength = 0
        for (line in lines.drop(1)) {
            val idx = line.indexOf(':')
            if (idx > 0 && line.substring(0, idx).trim().equals("Content-Length", ignoreCase = true)) {
                contentLength = line.substring(idx + 1).trim().toIntOrNull() ?: 0
            }
        }
        if (contentLength < 0 || contentLength > MAX_PAYLOAD_BYTES) return null
        val bodyBytes = ByteArray(contentLength)
        var read = 0
        while (read < contentLength) {
            val n = input.read(bodyBytes, read, contentLength - read)
            if (n <= 0) break
            read += n
        }
        return SimpleHttpRequest(method, path, String(bodyBytes, 0, read, StandardCharsets.UTF_8), query)
    }

    private fun writeHttpResponse(socket: Socket, code: Int, body: String, contentType: String = "text/plain") {
        val reason = when (code) {
            200 -> "OK"
            400 -> "Bad Request"
            403 -> "Forbidden"
            404 -> "Not Found"
            405 -> "Method Not Allowed"
            429 -> "Too Many Requests"
            else -> "Error"
        }
        val bytes = body.toByteArray(StandardCharsets.UTF_8)
        val headers = "HTTP/1.1 $code $reason\r\n" +
            "Content-Type: $contentType; charset=utf-8\r\n" +
            "Content-Length: ${bytes.size}\r\n" +
            "Connection: close\r\n\r\n"
        val out = socket.getOutputStream()
        out.write(headers.toByteArray(StandardCharsets.US_ASCII))
        out.write(bytes)
        out.flush()
    }

    companion object {
        const val DEFAULT_PORT = 48291
        /** Minimum decoded pairing-key size: 32 bytes (64 hex chars or 43+ base64url chars). */
        const val MIN_KEY_BYTES = 32
        const val PAIRING_KEY_HEX_LENGTH = 64
        const val SYNC_PATH = "/moon-sync"
        const val CHALLENGE_PATH = "/moon-sync/challenge"
        private const val NONCE_BYTES = 32
        private const val CLIENT_NONCE_MIN_BYTES = 16
        private const val CLIENT_NONCE_MAX_BYTES = 32
        private const val CHALLENGE_TTL_MS = 30_000L
        private const val MAX_PENDING_CHALLENGES = 64
        private const val MAX_AUTH_FAILURES = 5
        private const val AUTH_FAILURE_WINDOW_MS = 60_000L
        private const val SOCKET_TIMEOUT_MS = 5000
        private const val MAX_PAYLOAD_BYTES = 2 * 1024 * 1024
        private const val PBKDF2_ITERATIONS = 100_000
        private const val KEY_BITS = 256
        private const val SALT_BYTES = 16
        private const val IV_BYTES = 12
        private const val GCM_TAG_BITS = 128

        private val gson: Gson = GsonBuilder().create()
        private val rng = SecureRandom()

        /**
         * Strictly allows private IPv4 LAN hosts only:
         * 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, and 127.0.0.1.
         */
        fun isPrivateLanHost(host: String?): Boolean {
            val h = host?.trim().orEmpty()
            if (h.isEmpty()) return false
            val parts = h.split('.')
            if (parts.size != 4) return false
            val octets = IntArray(4)
            for (i in 0 until 4) {
                val p = parts[i]
                if (p.isEmpty() || p.length > 3 || !p.all { it.isDigit() }) return false
                val v = p.toIntOrNull() ?: return false
                if (v !in 0..255) return false
                octets[i] = v
            }
            val a = octets[0]
            val b = octets[1]
            return when {
                a == 10 -> true
                a == 192 && b == 168 -> true
                a == 172 && b in 16..31 -> true
                a == 127 && b == 0 && octets[2] == 0 && octets[3] == 1 -> true
                else -> false
            }
        }

        /** Parses "192.168.1.10:48291" or "192.168.1.10" into a validated (host, port) pair. */
        fun parsePeerAddress(raw: String?): Pair<String, Int>? {
            val s = raw?.trim()?.removePrefix("http://")?.removePrefix("https://")?.substringBefore('/') ?: return null
            if (s.isEmpty()) return null
            val colon = s.lastIndexOf(':')
            val host: String
            val port: Int
            if (colon >= 0) {
                host = s.substring(0, colon).trim()
                port = s.substring(colon + 1).trim().toIntOrNull() ?: return null
                if (port !in 1024..65535) return null
            } else {
                host = s
                port = DEFAULT_PORT
            }
            return if (isPrivateLanHost(host)) host to port else null
        }

        /** Generates a fresh cryptographically random 256-bit pairing key as 64 lowercase hex chars. */
        fun generatePairingKey(): String {
            val bytes = ByteArray(MIN_KEY_BYTES).also { rng.nextBytes(it) }
            return toHex(bytes)
        }

        /**
         * Decodes a pairing key: exactly 64 hex chars, or base64url/base64 decoding to >= 32 bytes
         * (43+ chars). Returns null for short or malformed keys.
         */
        fun decodePairingKey(raw: String?): ByteArray? {
            val k = raw?.trim().orEmpty()
            if (k.isEmpty()) return null
            if (k.length == PAIRING_KEY_HEX_LENGTH && k.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }) {
                return fromHex(k)
            }
            if (k.length < 43 || !k.all { it.isLetterOrDigit() || it == '-' || it == '_' || it == '+' || it == '/' || it == '=' }) return null
            val decoded = try {
                if (k.contains('-') || k.contains('_')) Base64.getUrlDecoder().decode(k) else Base64.getDecoder().decode(k)
            } catch (_: Exception) {
                try { Base64.getUrlDecoder().decode(k) } catch (_: Exception) { return null }
            }
            return if (decoded.size >= MIN_KEY_BYTES) decoded else null
        }

        fun isStrongPairingKey(raw: String?): Boolean = decodePairingKey(raw) != null

        private fun hmac(key: ByteArray, vararg parts: ByteArray): ByteArray {
            val mac = Mac.getInstance("HmacSHA256")
            mac.init(SecretKeySpec(if (key.isEmpty()) ByteArray(32) else key, "HmacSHA256"))
            for (p in parts) mac.update(p)
            return mac.doFinal()
        }

        /** HKDF-SHA256 (extract + expand, 32-byte output) of the 256-bit pairing key with the given salt and label. */
        private fun hkdfSubkey(pairingKey: String, salt: ByteArray, info: String): ByteArray {
            val ikm = decodePairingKey(pairingKey) ?: throw GeneralSecurityException("Pairing key must be a random 256-bit key")
            val prk = hmac(salt, ikm)
            return hmac(prk, info.toByteArray(StandardCharsets.UTF_8), byteArrayOf(1))
        }

        private fun deriveEncKey(pairingKey: String, salt: ByteArray): SecretKeySpec =
            SecretKeySpec(hkdfSubkey(pairingKey, salt, "moon-lan-sync-enc"), "AES")

        private fun deriveAuthKey(pairingKey: String, salt: ByteArray): ByteArray =
            hkdfSubkey(pairingKey, salt, "moon-lan-sync-auth")

        fun encryptPayload(payload: LanSyncPayload, pin: String): String {
            val cleanPin = pin.trim()
            require(isStrongPairingKey(cleanPin)) { "Pairing key must be a random 256-bit key (64 hex characters)" }
            val salt = ByteArray(SALT_BYTES).also { rng.nextBytes(it) }
            val iv = ByteArray(IV_BYTES).also { rng.nextBytes(it) }
            val key = deriveEncKey(cleanPin, salt)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, key, GCMParameterSpec(GCM_TAG_BITS, iv))
            val plain = gson.toJson(payload).toByteArray(StandardCharsets.UTF_8)
            val ct = cipher.doFinal(plain)
            val env = EncryptedEnvelope(
                v = 1,
                salt = Base64.getEncoder().encodeToString(salt),
                iv = Base64.getEncoder().encodeToString(iv),
                ct = Base64.getEncoder().encodeToString(ct)
            )
            return gson.toJson(env)
        }

        fun decryptPayload(encryptedJson: String, pin: String): LanSyncPayload {
            val cleanPin = pin.trim()
            if (!isStrongPairingKey(cleanPin)) throw GeneralSecurityException("Pairing key too short or weak")
            val env = gson.fromJson(encryptedJson, EncryptedEnvelope::class.java)
                ?: throw GeneralSecurityException("Malformed sync envelope")
            if (env.v != 1 || env.salt.isBlank() || env.iv.isBlank() || env.ct.isBlank()) {
                throw GeneralSecurityException("Invalid sync envelope")
            }
            val salt = Base64.getDecoder().decode(env.salt)
            val iv = Base64.getDecoder().decode(env.iv)
            val ct = Base64.getDecoder().decode(env.ct)
            val key = deriveEncKey(cleanPin, salt)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(GCM_TAG_BITS, iv))
            val plain = cipher.doFinal(ct)
            val parsed = gson.fromJson(String(plain, StandardCharsets.UTF_8), LanSyncPayload::class.java)
                ?: throw GeneralSecurityException("Malformed sync payload")
            @Suppress("SENSELESS_COMPARISON")
            return parsed.copy(
                bookmarks = (parsed.bookmarks as List<Bookmark>?).orEmpty().filter { !it.url.isNullOrBlank() },
                tabs = (parsed.tabs as List<SavedTab>?).orEmpty().filter { !it.url.isNullOrBlank() },
                settings = parsed.settings ?: LanSyncSettings()
            )
        }

        /**
         * Conflict-safe merge:
         * - Bookmarks: deduped by normalized URL; keeps newer createdAt / non-blank title.
         * - Tabs: deduped by URL; preserves pinned status and groupName.
         * - Settings: newer updatedAt timestamp wins.
         */
        fun mergePayloads(local: LanSyncPayload, remote: LanSyncPayload): LanSyncPayload {
            val bookmarkByUrl = LinkedHashMap<String, Bookmark>()
            fun addBookmark(b: Bookmark) {
                val key = b.url.trim().lowercase()
                if (key.isEmpty()) return
                val existing = bookmarkByUrl[key]
                if (existing == null) {
                    bookmarkByUrl[key] = b
                } else if (b.createdAt > existing.createdAt) {
                    bookmarkByUrl[key] = b.copy(
                        title = b.title.ifBlank { existing.title }
                    )
                }
            }
            local.bookmarks.forEach(::addBookmark)
            remote.bookmarks.forEach(::addBookmark)

            val tabByUrl = LinkedHashMap<String, SavedTab>()
            fun addTab(t: SavedTab) {
                val key = t.url.trim()
                if (key.isEmpty()) return
                if (key.equals("moon://newtab", ignoreCase = true) && tabByUrl.isNotEmpty()) return
                val existing = tabByUrl[key]
                if (existing == null) {
                    tabByUrl[key] = t
                } else {
                    tabByUrl[key] = existing.copy(
                        title = existing.title.ifBlank { t.title },
                        pinned = existing.pinned || t.pinned,
                        groupName = existing.groupName.ifBlank { t.groupName }
                    )
                }
            }
            local.tabs.forEach(::addTab)
            remote.tabs.forEach(::addTab)

            val winningSettings = if (remote.updatedAt > local.updatedAt) remote.settings else local.settings
            return LanSyncPayload(
                bookmarks = bookmarkByUrl.values.toList(),
                tabs = tabByUrl.values.toList(),
                settings = winningSettings,
                updatedAt = maxOf(local.updatedAt, remote.updatedAt, System.currentTimeMillis())
            )
        }

        private fun proofMac(pin: String, salt: ByteArray, message: String): ByteArray {
            return hmac(deriveAuthKey(pin.trim(), salt), message.toByteArray(StandardCharsets.UTF_8))
        }

        private fun queryParam(query: String, name: String): String? {
            for (part in query.split('&')) {
                val idx = part.indexOf('=')
                if (idx > 0 && part.substring(0, idx) == name) return part.substring(idx + 1)
            }
            return null
        }

        /** Client nonces are 16..32 random bytes, hex encoded. */
        private fun isValidClientNonce(hex: String): Boolean =
            hex.length in (CLIENT_NONCE_MIN_BYTES * 2)..(CLIENT_NONCE_MAX_BYTES * 2) && fromHex(hex) != null

        private fun toHex(bytes: ByteArray): String = bytes.joinToString("") { "%02x".format(it) }

        private fun fromHex(s: String): ByteArray? {
            if (s.length % 2 != 0 || !s.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }) return null
            return ByteArray(s.length / 2) { i -> s.substring(i * 2, i * 2 + 2).toInt(16).toByte() }
        }

        private data class VerifiedChallenge(val serverNonceHex: String, val clientNonceHex: String, val salt: ByteArray)

        /** Requests a challenge and verifies the host's serverProof before the client reveals anything PIN-derived. */
        private fun fetchChallenge(host: String, port: Int, pin: String): VerifiedChallenge {
            val clientNonceHex = toHex(ByteArray(CLIENT_NONCE_MAX_BYTES).also { rng.nextBytes(it) })
            val conn = (URL("http://$host:$port$CHALLENGE_PATH?cn=$clientNonceHex").openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = SOCKET_TIMEOUT_MS
                readTimeout = SOCKET_TIMEOUT_MS
                instanceFollowRedirects = false
            }
            try {
                val code = conn.responseCode
                if (code != 200) throw IOException("Peer returned HTTP $code for challenge")
                val body = conn.inputStream.bufferedReader(StandardCharsets.UTF_8).use { it.readText() }
                val ch = gson.fromJson(body, ChallengeResponse::class.java)
                    ?: throw IOException("Malformed challenge")
                val nonce = ch.serverNonce?.trim()?.lowercase().orEmpty()
                val proofHex = ch.serverProof?.trim()?.lowercase().orEmpty()
                if (nonce.length != NONCE_BYTES * 2 || fromHex(nonce) == null || ch.salt.isNullOrBlank() ||
                    proofHex.length != 64
                ) {
                    throw IOException("Malformed challenge")
                }
                val salt = Base64.getDecoder().decode(ch.salt)
                val given = fromHex(proofHex) ?: throw IOException("Malformed challenge")
                val expected = proofMac(pin, salt, "server:$clientNonceHex:$nonce")
                if (!MessageDigest.isEqual(expected, given)) {
                    // Host could not prove it knows the PIN (possible fake host): abort without sending a proof.
                    throw IOException("Host failed PIN verification (wrong PIN or untrusted peer)")
                }
                return VerifiedChallenge(nonce, clientNonceHex, salt)
            } finally {
                conn.disconnect()
            }
        }

        /** Builds the authenticated POST body: fresh challenge nonce + HMAC proof (+ optional encrypted payload for push). */
        private fun buildAuthRequest(host: String, port: Int, pin: String, encryptedPayload: String?): String {
            val cleanPin = pin.trim()
            require(isStrongPairingKey(cleanPin)) { "Pairing key must be a random 256-bit key (64 hex characters)" }
            val ch = fetchChallenge(host, port, cleanPin)
            val mac = proofMac(cleanPin, ch.salt, "client:${ch.serverNonceHex}:${ch.clientNonceHex}")
            return gson.toJson(AuthRequest(nonce = ch.serverNonceHex, mac = toHex(mac), payload = encryptedPayload, clientNonce = ch.clientNonceHex))
        }

        private fun postAuth(host: String, port: Int, body: String): String {
            val bytes = body.toByteArray(StandardCharsets.UTF_8)
            val conn = (URL("http://$host:$port$SYNC_PATH").openConnection() as HttpURLConnection).apply {
                requestMethod = "POST"
                doOutput = true
                connectTimeout = SOCKET_TIMEOUT_MS
                readTimeout = SOCKET_TIMEOUT_MS
                instanceFollowRedirects = false
                setRequestProperty("Content-Type", "application/json; charset=utf-8")
                setFixedLengthStreamingMode(bytes.size)
            }
            try {
                conn.outputStream.use { it.write(bytes) }
                val code = conn.responseCode
                if (code != 200) throw IOException("Peer returned HTTP $code")
                return conn.inputStream.bufferedReader(StandardCharsets.UTF_8).use { it.readText() }
            } finally {
                conn.disconnect()
            }
        }

        fun pullFromPeer(peerAddress: String, pin: String): LanSyncPayload {
            val (host, port) = parsePeerAddress(peerAddress)
                ?: throw IllegalArgumentException("Peer must be a private LAN IP (e.g. 192.168.1.20:48291)")
            val body = postAuth(host, port, buildAuthRequest(host, port, pin, null))
            return decryptPayload(body, pin)
        }

        fun pushToPeer(peerAddress: String, pin: String, payload: LanSyncPayload): LanSyncPayload {
            val (host, port) = parsePeerAddress(peerAddress)
                ?: throw IllegalArgumentException("Peer must be a private LAN IP (e.g. 192.168.1.20:48291)")
            val encrypted = encryptPayload(payload, pin)
            val body = postAuth(host, port, buildAuthRequest(host, port, pin, encrypted))
            return decryptPayload(body, pin)
        }

        fun localWifiIpAddress(): String? {
            return try {
                val ifaces = NetworkInterface.getNetworkInterfaces() ?: return null
                for (iface in ifaces) {
                    if (!iface.isUp || iface.isLoopback) continue
                    val addrs = iface.inetAddresses
                    while (addrs.hasMoreElements()) {
                        val addr = addrs.nextElement()
                        if (addr is Inet4Address && !addr.isLoopbackAddress) {
                            val ip = addr.hostAddress ?: continue
                            if (isPrivateLanHost(ip)) return ip
                        }
                    }
                }
                null
            } catch (_: Exception) {
                null
            }
        }
    }
}

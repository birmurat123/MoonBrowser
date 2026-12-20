package com.moonbrowser.android.storage

import android.content.Context
import android.graphics.BitmapFactory
import android.net.Uri
import com.google.gson.Gson
import com.google.gson.annotations.SerializedName
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.moonbrowser.android.model.VaultEntry
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.File
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.Proxy
import java.net.SocketTimeoutException
import java.security.MessageDigest
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import javax.crypto.Mac
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.TimeUnit
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

data class SyncBookmarkDto(
    @SerializedName("title") val title: String,
    @SerializedName("url") val url: String,
    @SerializedName("created_at") val createdAt: Long = 0L
)

data class SyncTabDto(
    @SerializedName("title") val title: String,
    @SerializedName("url") val url: String
)

data class SyncBundleDto(
    @SerializedName("version") val version: Int = 1,
    @SerializedName("device_id") val deviceId: String = "",
    @SerializedName("device_name") val deviceName: String = "MoonBrowser Android",
    @SerializedName("bookmarks") val bookmarks: List<SyncBookmarkDto> = emptyList(),
    @SerializedName("passwords") val passwords: List<VaultEntry> = emptyList(),
    @SerializedName("tabs") val tabs: List<SyncTabDto> = emptyList()
)

data class SyncRequestEnvelopeDto(
    @SerializedName("token") val token: String,
    @SerializedName("nonce_b64") val nonceB64: String,
    @SerializedName("ciphertext_b64") val ciphertextB64: String
)

data class SyncResponseEnvelopeDto(
    @SerializedName("nonce_b64") val nonceB64: String,
    @SerializedName("ciphertext_b64") val ciphertextB64: String
)

data class ParsedPairingTarget(
    val ip: String,
    val port: Int,
    val keyBytes: ByteArray,
    val token: String
)

/**
 * End-to-end encrypted local Wi-Fi sync client compatible with Windows MoonBrowser `sync_mgr.rs`.
 * - Strictly refuses non-private/non-LAN IPv4 targets so data can NEVER leave your local Wi-Fi.
 * - Uses AES-256-GCM with one-time 256-bit key from the QR code and distinct AAD tags.
 * - Zero cloud servers, zero background daemons, zero telemetry.
 */
object LocalWifiSync {
    private val REQ_AAD = "moonsync-v1-req".toByteArray(Charsets.UTF_8)
    private val RESP_AAD = "moonsync-v1-resp".toByteArray(Charsets.UTF_8)
    private val gson = Gson()
    private val rng = SecureRandom()
    private val jsonMedia = "application/json; charset=utf-8".toMediaType()

    private val client = OkHttpClient.Builder()
        .proxy(Proxy.NO_PROXY)
        .connectTimeout(10, TimeUnit.SECONDS)
        .readTimeout(15, TimeUnit.SECONDS)
        .writeTimeout(15, TimeUnit.SECONDS)
        .build()

    fun isLocalLanIpv4(ip: String): Boolean {
        val parts = ip.trim().split(".")
        if (parts.size != 4) return false
        val nums = parts.map { it.toIntOrNull() ?: return false }
        if (nums.any { it !in 0..255 }) return false
        val a = nums[0]
        val b = nums[1]
        return a == 10 ||
            a == 127 ||
            (a == 192 && b == 168) ||
            (a == 172 && b in 16..31)
    }

    /** Parse either `moonsync://v1?ip=...&port=...&key=...&token=...` OR `ip:port#key#token`. */
    fun parsePairingInput(raw: String): Result<ParsedPairingTarget> {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return Result.failure(IllegalArgumentException("Pairing code is empty."))
        return try {
            var ip: String? = null
            var port = 0
            var keyStr: String? = null
            var token: String? = null

            if (trimmed.startsWith("moonsync://", ignoreCase = true)) {
                val u = Uri.parse(trimmed)
                ip = u.getQueryParameter("ip")
                port = u.getQueryParameter("port")?.toIntOrNull() ?: 0
                keyStr = u.getQueryParameter("key")
                token = u.getQueryParameter("token")
            } else if (trimmed.contains("#")) {
                val parts = trimmed.split("#")
                if (parts.size == 3) {
                    val hostPort = parts[0].split(":")
                    if (hostPort.size == 2) {
                        ip = hostPort[0]
                        port = hostPort[1].toIntOrNull() ?: 0
                    }
                    keyStr = parts[1]
                    token = parts[2]
                }
            }

            val cleanIp = ip?.trim().orEmpty()
            if (!isLocalLanIpv4(cleanIp)) {
                return Result.failure(IllegalArgumentException("Blocked: target '$cleanIp' is not a local Wi-Fi IPv4 address."))
            }
            if (port !in 1024..65535) {
                return Result.failure(IllegalArgumentException("Invalid local sync port."))
            }
            val keyBytes = Base64.getUrlDecoder().decode(keyStr?.trim().orEmpty())
            if (keyBytes.size != 32) {
                return Result.failure(IllegalArgumentException("Invalid 256-bit sync key."))
            }
            val cleanToken = token?.trim().orEmpty()
            if (cleanToken.length < 8) {
                return Result.failure(IllegalArgumentException("Invalid pairing token."))
            }
            Result.success(ParsedPairingTarget(cleanIp, port, keyBytes, cleanToken))
        } catch (e: Exception) {
            Result.failure(IllegalArgumentException("Could not parse pairing QR or code: ${e.message}"))
        }
    }

    fun exchangeEncrypted(target: ParsedPairingTarget, outgoing: SyncBundleDto): Result<SyncBundleDto> {
        return try {
            val plaintext = gson.toJson(outgoing).toByteArray(Charsets.UTF_8)
            val nonce = ByteArray(12).also { rng.nextBytes(it) }
            val encCipher = Cipher.getInstance("AES/GCM/NoPadding")
            encCipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(target.keyBytes, "AES"), GCMParameterSpec(128, nonce))
            encCipher.updateAAD(REQ_AAD)
            val ciphertext = encCipher.doFinal(plaintext)
            plaintext.fill(0)

            val reqEnv = SyncRequestEnvelopeDto(
                token = target.token,
                nonceB64 = Base64.getEncoder().encodeToString(nonce),
                ciphertextB64 = Base64.getEncoder().encodeToString(ciphertext)
            )
            val req = Request.Builder()
                .url("http://${target.ip}:${target.port}/sync")
                .post(gson.toJson(reqEnv).toRequestBody(jsonMedia))
                .build()

            client.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) {
                    return Result.failure(IllegalStateException("PC rejected sync (HTTP ${resp.code}). Make sure the pairing session is still active."))
                }
                val body = resp.body?.string().orEmpty()
                val respEnv = gson.fromJson(body, SyncResponseEnvelopeDto::class.java)
                    ?: return Result.failure(IllegalStateException("Invalid sync response from PC."))

                val rNonce = Base64.getDecoder().decode(respEnv.nonceB64)
                val rCt = Base64.getDecoder().decode(respEnv.ciphertextB64)
                val decCipher = Cipher.getInstance("AES/GCM/NoPadding")
                decCipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(target.keyBytes, "AES"), GCMParameterSpec(128, rNonce))
                decCipher.updateAAD(RESP_AAD)
                val decBytes = decCipher.doFinal(rCt)
                val bundle = try {
                    gson.fromJson(String(decBytes, Charsets.UTF_8), SyncBundleDto::class.java)
                        ?: SyncBundleDto()
                } finally {
                    decBytes.fill(0)
                }
                Result.success(bundle)
            }
        } catch (e: Exception) {
            Result.failure(IllegalStateException("Local Wi-Fi sync failed: ${e.message ?: "check both devices are on the same Wi-Fi"}"))
        } finally {
            target.keyBytes.fill(0)
        }
    }

    /** Decode a QR code from a captured camera photo file and delete the temp file immediately. */
    fun decodeQrFromPhotoFile(file: File): String? {
        return try {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeFile(file.absolutePath, bounds)
            var sample = 1
            while (bounds.outWidth / sample > 1280 || bounds.outHeight / sample > 1280) {
                sample *= 2
            }
            val opts = BitmapFactory.Options().apply { inSampleSize = sample }
            val bmp = BitmapFactory.decodeFile(file.absolutePath, opts) ?: return null
            try {
                val w = bmp.width
                val h = bmp.height
                val pixels = IntArray(w * h)
                bmp.getPixels(pixels, 0, w, 0, 0, w, h)
                val source = RGBLuminanceSource(w, h, pixels)
                val binary = BinaryBitmap(HybridBinarizer(source))
                val hints = mapOf(DecodeHintType.TRY_HARDER to true)
                MultiFormatReader().decode(binary, hints).text
            } finally {
                bmp.recycle()
            }
        } catch (_: Exception) {
            null
        } finally {
            try { file.delete() } catch (_: Exception) {}
        }
    }
}

data class PairedSyncPeer(
    @SerializedName("device_id") val deviceId: String,
    @SerializedName("device_name") val deviceName: String,
    @SerializedName("shared_key_b64") val sharedKeyB64: String,
    @SerializedName("last_synced_at") val lastSyncedAt: Long
)

data class DiscoveredLanPeer(
    val deviceId: String,
    val deviceName: String,
    val lanIp: String,
    val syncPort: Int,
    val lastSeenAt: Long
)

data class SyncBeaconDto(
    @SerializedName("v") val v: Int = 1,
    @SerializedName("device_id") val deviceId: String = "",
    @SerializedName("device_name") val deviceName: String = "",
    @SerializedName("sync_port") val syncPort: Int = 0,
    @SerializedName("ts") val ts: Long = 0L,
    @SerializedName("mac_b64") val macB64: String = ""
)

data class SyncPeerStoreData(
    @SerializedName("local_device_id") val localDeviceId: String = UUID.randomUUID().toString(),
    @SerializedName("lan_discovery_enabled") val lanDiscoveryEnabled: Boolean = false,
    @SerializedName("peers") val peers: List<PairedSyncPeer> = emptyList()
)

object LocalSyncPeerStore {
    private const val PREFS = "moonbrowser_sync_peers"
    private const val KEY_JSON = "store_json"
    private val gson = Gson()

    fun load(context: Context): SyncPeerStoreData {
        val raw = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY_JSON, null)
        if (!raw.isNullOrBlank()) {
            try {
                val parsed = gson.fromJson(raw, SyncPeerStoreData::class.java)
                if (parsed != null && parsed.localDeviceId.isNotBlank()) return parsed
            } catch (_: Exception) {}
        }
        val fresh = SyncPeerStoreData()
        save(context, fresh)
        return fresh
    }

    fun save(context: Context, data: SyncPeerStoreData) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_JSON, gson.toJson(data))
            .apply()
    }

    fun upsertPeer(context: Context, deviceId: String, deviceName: String, sharedKey: ByteArray): SyncPeerStoreData {
        val cur = load(context)
        val cleanId = deviceId.trim().ifBlank { UUID.randomUUID().toString() }
        val cleanName = deviceName.trim().ifBlank { "MoonBrowser PC" }.take(64)
        val keyB64 = Base64.getUrlEncoder().withoutPadding().encodeToString(sharedKey)
        val now = System.currentTimeMillis() / 1000L
        val updated = cur.peers.filterNot { it.deviceId == cleanId } + PairedSyncPeer(cleanId, cleanName, keyB64, now)
        val next = cur.copy(peers = updated)
        save(context, next)
        return next
    }

    fun forgetPeer(context: Context, deviceId: String): SyncPeerStoreData {
        val cur = load(context)
        val next = cur.copy(peers = cur.peers.filterNot { it.deviceId == deviceId })
        save(context, next)
        return next
    }

    fun setLanDiscoveryEnabled(context: Context, enabled: Boolean): SyncPeerStoreData {
        val cur = load(context)
        val next = cur.copy(lanDiscoveryEnabled = enabled)
        save(context, next)
        return next
    }
}

/**
 * Ephemeral opt-in UDP LAN discovery session (port 47921).
 * Runs ONLY while the Local Wi-Fi Sync sheet is open and shuts down its UDP socket immediately on stop().
 */
class LanDiscoverySession(
    private val localDeviceId: String,
    private val peers: List<PairedSyncPeer>,
    private val onPeersChanged: (Map<String, DiscoveredLanPeer>) -> Unit
) {
    companion object {
        const val LAN_DISCOVERY_PORT = 47921
        private const val BEACON_MAX_SKEW_SECS = 120L
        private const val BROADCAST_INTERVAL_MS = 2000L
        private const val PEER_STALE_SECS = 8L
        private val gson = Gson()

        fun hmacSha256(key: ByteArray, msg: ByteArray): ByteArray {
            val mac = Mac.getInstance("HmacSHA256")
            mac.init(SecretKeySpec(key, "HmacSHA256"))
            return mac.doFinal(msg)
        }

        private fun beaconPayload(v: Int, deviceId: String, deviceName: String, syncPort: Int, ts: Long): ByteArray {
            return "moonsync-beacon-v$v|$deviceId|$deviceName|$syncPort|$ts".toByteArray(Charsets.UTF_8)
        }

        fun signBeacon(deviceId: String, deviceName: String, syncPort: Int, ts: Long, sharedKey: ByteArray): SyncBeaconDto {
            val tag = hmacSha256(sharedKey, beaconPayload(1, deviceId, deviceName, syncPort, ts))
            return SyncBeaconDto(
                v = 1,
                deviceId = deviceId,
                deviceName = deviceName,
                syncPort = syncPort,
                ts = ts,
                macB64 = Base64.getUrlEncoder().withoutPadding().encodeToString(tag)
            )
        }

        fun verifyBeacon(beacon: SyncBeaconDto, sharedKey: ByteArray, nowTs: Long): Boolean {
            if (beacon.v != 1 || beacon.deviceId.isBlank() || beacon.deviceName.length > 128) return false
            if (beacon.ts <= 0L || kotlin.math.abs(nowTs - beacon.ts) > BEACON_MAX_SKEW_SECS) return false
            val provided = try { Base64.getUrlDecoder().decode(beacon.macB64) } catch (_: Exception) { return false }
            if (provided.size != 32) return false
            val expected = hmacSha256(sharedKey, beaconPayload(beacon.v, beacon.deviceId, beacon.deviceName, beacon.syncPort, beacon.ts))
            return MessageDigest.isEqual(provided, expected)
        }
    }

    private val running = AtomicBoolean(false)
    @Volatile private var socket: DatagramSocket? = null
    private var worker: Thread? = null

    fun start() {
        if (!running.compareAndSet(false, true)) return
        worker = Thread({
            val discovered = LinkedHashMap<String, DiscoveredLanPeer>()
            val sock = try {
                DatagramSocket(LAN_DISCOVERY_PORT).apply {
                    broadcast = true
                    soTimeout = 350
                }
            } catch (_: Exception) {
                try {
                    DatagramSocket().apply {
                        broadcast = true
                        soTimeout = 350
                    }
                } catch (_: Exception) {
                    running.set(false)
                    return@Thread
                }
            }
            socket = sock
            val broadcastAddr = try { InetAddress.getByName("255.255.255.255") } catch (_: Exception) { null }
            val buf = ByteArray(2048)
            var lastBroadcast = 0L

            try {
                while (running.get()) {
                    val nowMs = System.currentTimeMillis()
                    val nowTs = nowMs / 1000L
                    if (broadcastAddr != null && nowMs - lastBroadcast >= BROADCAST_INTERVAL_MS) {
                        lastBroadcast = nowMs
                        for (p in peers) {
                            val keyBytes = try { Base64.getUrlDecoder().decode(p.sharedKeyB64) } catch (_: Exception) { continue }
                            if (keyBytes.size != 32) continue
                            try {
                                val beacon = signBeacon(localDeviceId, "MoonBrowser Android", 0, nowTs, keyBytes)
                                val bytes = gson.toJson(beacon).toByteArray(Charsets.UTF_8)
                                sock.send(DatagramPacket(bytes, bytes.size, broadcastAddr, LAN_DISCOVERY_PORT))
                            } catch (_: Exception) {
                            } finally {
                                keyBytes.fill(0)
                            }
                        }
                    }

                    var changed = false
                    try {
                        val pkt = DatagramPacket(buf, buf.size)
                        sock.receive(pkt)
                        val senderIp = pkt.address?.hostAddress.orEmpty()
                        if (LocalWifiSync.isLocalLanIpv4(senderIp)) {
                            val json = String(pkt.data, 0, pkt.length, Charsets.UTF_8)
                            val beacon = try { gson.fromJson(json, SyncBeaconDto::class.java) } catch (_: Exception) { null }
                            if (beacon != null && beacon.deviceId != localDeviceId) {
                                val match = peers.firstOrNull { p ->
                                    if (p.deviceId != beacon.deviceId) return@firstOrNull false
                                    val kb = try { Base64.getUrlDecoder().decode(p.sharedKeyB64) } catch (_: Exception) { return@firstOrNull false }
                                    val ok = kb.size == 32 && verifyBeacon(beacon, kb, nowTs)
                                    kb.fill(0)
                                    ok
                                }
                                if (match != null) {
                                    discovered[beacon.deviceId] = DiscoveredLanPeer(
                                        deviceId = beacon.deviceId,
                                        deviceName = beacon.deviceName.ifBlank { match.deviceName },
                                        lanIp = senderIp,
                                        syncPort = beacon.syncPort,
                                        lastSeenAt = nowTs
                                    )
                                    changed = true
                                }
                            }
                        }
                    } catch (_: SocketTimeoutException) {
                    } catch (_: Exception) {
                        if (!running.get()) break
                    }

                    val before = discovered.size
                    discovered.entries.removeIf { nowTs - it.value.lastSeenAt > PEER_STALE_SECS }
                    if (discovered.size != before) changed = true
                    if (changed) onPeersChanged(HashMap(discovered))
                }
            } finally {
                try { sock.close() } catch (_: Exception) {}
                socket = null
                running.set(false)
            }
        }, "moon-lan-sync-discovery").apply {
            isDaemon = true
            start()
        }
    }

    fun stop() {
        running.set(false)
        try { socket?.close() } catch (_: Exception) {}
        socket = null
        worker = null
    }
}

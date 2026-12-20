package com.moonbrowser.android.vault

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import com.google.gson.Gson
import com.google.gson.GsonBuilder
import com.moonbrowser.android.model.KdfMetadata
import com.moonbrowser.android.model.TotpCode
import com.moonbrowser.android.model.VaultEntry
import com.moonbrowser.android.model.VaultFileEnvelope
import com.moonbrowser.android.model.VaultPayload
import org.bouncycastle.crypto.generators.Argon2BytesGenerator
import org.bouncycastle.crypto.params.Argon2Parameters
import java.io.File
import java.net.URI
import java.security.KeyStore
import java.security.SecureRandom
import java.util.Arrays
import java.util.Base64
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.Mac
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec
import kotlin.math.log2
import kotlin.math.pow
import kotlin.math.roundToInt

/**
 * Local-only encrypted password vault for MoonBrowser Android.
 * Format is 100% interoperable with Windows MoonBrowser (.moonvault):
 *   - KDF: Argon2id (m=65536 KiB, t=3, p=1, 16-byte random salt, 32-byte key)
 *   - Cipher: AES-256-GCM (12-byte random nonce, 128-bit auth tag)
 *   - Biometric unlock: wraps the 32-byte master key using an Android Keystore AES-256-GCM key
 *     requiring BIOMETRIC_STRONG authentication via BiometricPrompt.CryptoObject.
 * Vault contents and keys are never logged or transmitted.
 */
class VaultManager(
    private val vaultFile: File,
    private val bioKeyFile: File
) {
    companion object {
        const val KDF_MEMORY_KIB = 65536
        const val KDF_ITERATIONS = 3
        const val KDF_PARALLELISM = 1
        private const val KEYSTORE_ALIAS = "moonbrowser_vault_biometric_wrap_v1"
        private const val ANDROID_KEYSTORE = "AndroidKeyStore"

        private val rng = SecureRandom()

        fun deriveKeyArgon2id(
            password: String,
            salt: ByteArray,
            memoryKib: Int = KDF_MEMORY_KIB,
            iterations: Int = KDF_ITERATIONS,
            parallelism: Int = KDF_PARALLELISM
        ): ByteArray {
            val params = Argon2Parameters.Builder(Argon2Parameters.ARGON2_id)
                .withVersion(Argon2Parameters.ARGON2_VERSION_13)
                .withSalt(salt)
                .withMemoryAsKB(memoryKib)
                .withIterations(iterations)
                .withParallelism(parallelism)
                .build()
            val gen = Argon2BytesGenerator()
            gen.init(params)
            val key = ByteArray(32)
            val pwBytes = password.toByteArray(Charsets.UTF_8)
            try {
                gen.generateBytes(pwBytes, key, 0, key.size)
            } finally {
                Arrays.fill(pwBytes, 0.toByte())
            }
            return key
        }

        fun generatePassword(
            length: Int = 20,
            uppercase: Boolean = true,
            lowercase: Boolean = true,
            digits: Boolean = true,
            symbols: Boolean = true
        ): String {
            val len = length.coerceIn(8, 64)
            val pools = mutableListOf<String>()
            if (uppercase) pools.add("ABCDEFGHJKLMNPQRSTUVWXYZ")
            if (lowercase) pools.add("abcdefghijkmnopqrstuvwxyz")
            if (digits) pools.add("23456789")
            if (symbols) pools.add("!@#\$%^&*-_=+?")
            if (pools.isEmpty()) pools.add("abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789")

            val combined = pools.joinToString("")
            val chars = CharArray(len)
            var idx = 0
            for (p in pools) {
                if (idx < len) chars[idx++] = p[rng.nextInt(p.length)]
            }
            while (idx < len) {
                chars[idx++] = combined[rng.nextInt(combined.length)]
            }
            for (i in len - 1 downTo 1) {
                val j = rng.nextInt(i + 1)
                val tmp = chars[i]
                chars[i] = chars[j]
                chars[j] = tmp
            }
            return try {
                String(chars)
            } finally {
                Arrays.fill(chars, '\u0000')
            }
        }

        private val PASSPHRASE_WORDS = listOf(
            "amber", "anchor", "apollo", "arctic", "aspen", "atlas", "aurora", "autumn",
            "bamboo", "beacon", "birch", "breeze", "bronze", "canyon", "carbon", "cedar",
            "cipher", "cobalt", "comet", "copper", "coral", "cosmos", "crater", "crystal",
            "cypress", "delta", "desert", "drift", "eclipse", "ember", "emerald", "falcon",
            "fjord", "flint", "forest", "fossil", "galaxy", "garnet", "glacier", "granite",
            "harbor", "hazel", "helium", "horizon", "indigo", "island", "ivory", "jasper",
            "juniper", "kelvin", "kernel", "lagoon", "lantern", "laurel", "lotus", "lunar",
            "magnet", "maple", "marble", "meadow", "meteor", "mirage", "monsoon", "nebula",
            "nectar", "nickel", "nimbus", "nordic", "obsidian", "ocean", "olive", "onyx",
            "opal", "orbit", "orchid", "osprey", "otter", "oxygen", "pacific", "panther",
            "pebble", "phoenix", "pine", "planet", "plasma", "polaris", "prism", "pulsar",
            "quartz", "quasar", "raven", "redwood", "reef", "ridge", "river", "ruby",
            "saffron", "sage", "sapphire", "saturn", "sequoia", "shadow", "sierra", "silver",
            "slate", "solstice", "spruce", "starlight", "summit", "sunset", "timber", "titan",
            "topaz", "tundra", "umbra", "valley", "velvet", "verdict", "vertex", "voyage",
            "walnut", "willow", "winter", "xenon", "yarrow", "zenith", "zephyr", "zircon"
        )

        fun generatePassphrase(
            wordCount: Int = 4,
            separator: String = "-",
            capitalize: Boolean = true,
            includeNumber: Boolean = true
        ): String {
            val count = wordCount.coerceIn(3, 8)
            val words = MutableList(count) {
                val w = PASSPHRASE_WORDS[rng.nextInt(PASSPHRASE_WORDS.size)]
                if (capitalize) w.replaceFirstChar { it.uppercaseChar() } else w
            }
            if (includeNumber) {
                val idx = rng.nextInt(words.size)
                val num = 10 + rng.nextInt(90)
                words[idx] = words[idx] + num
            }
            return words.joinToString(separator.ifEmpty { "-" })
        }

        fun estimatePasswordStrength(pw: String): Triple<String, Float, Int> {
            if (pw.isEmpty()) return Triple("Empty", 0f, 0)
            var pool = 0
            if (pw.any { it in 'a'..'z' }) pool += 26
            if (pw.any { it in 'A'..'Z' }) pool += 26
            if (pw.any { it in '0'..'9' }) pool += 10
            if (pw.any { !it.isLetterOrDigit() }) pool += 28
            val bits = (pw.length * log2(pool.coerceAtLeast(10).toDouble())).roundToInt()
            return when {
                pw.length < 8 || bits < 40 -> Triple("Weak", 0.25f, bits)
                bits < 60 -> Triple("Fair", 0.50f, bits)
                bits < 85 -> Triple("Strong", 0.78f, bits)
                else -> Triple("Very Strong", 1.0f, bits)
            }
        }

        private fun decodeBase32(raw: String): ByteArray? {
            var buffer = 0
            var bitsLeft = 0
            val out = java.io.ByteArrayOutputStream()
            for (ch in raw) {
                if (ch.isWhitespace() || ch == '-' || ch == '=') continue
                val up = ch.uppercaseChar()
                val v = when (up) {
                    in 'A'..'Z' -> up.code - 'A'.code
                    in '2'..'7' -> up.code - '2'.code + 26
                    else -> return null
                }
                buffer = (buffer shl 5) or v
                bitsLeft += 5
                if (bitsLeft >= 8) {
                    bitsLeft -= 8
                    out.write((buffer shr bitsLeft) and 0xFF)
                }
            }
            val bytes = out.toByteArray()
            return if (bytes.isEmpty()) null else bytes
        }

        /** RFC 6238 TOTP generator supporting raw Base32 secrets and otpauth://totp/... URIs. */
        fun generateTotp(secretOrUri: String, unixSecs: Long = System.currentTimeMillis() / 1000L): TotpCode? {
            val trimmed = secretOrUri.trim()
            if (trimmed.isEmpty()) return null
            var secretB32 = trimmed
            var digits = 6
            var period = 30L
            if (trimmed.startsWith("otpauth://", ignoreCase = true)) {
                val uri = try { URI(trimmed) } catch (_: Exception) { return null }
                val query = uri.rawQuery ?: return null
                var foundSecret: String? = null
                for (pair in query.split("&")) {
                    val eq = pair.indexOf('=')
                    if (eq <= 0) continue
                    val k = pair.substring(0, eq).lowercase()
                    val v = java.net.URLDecoder.decode(pair.substring(eq + 1), "UTF-8")
                    when (k) {
                        "secret" -> foundSecret = v
                        "digits" -> v.toIntOrNull()?.let { if (it in 6..8) digits = it }
                        "period" -> v.toLongOrNull()?.let { if (it in 10L..300L) period = it }
                    }
                }
                secretB32 = foundSecret ?: return null
            }
            val key = decodeBase32(secretB32) ?: return null
            val counter = unixSecs / period
            val remaining = period - (unixSecs % period)
            val data = ByteArray(8)
            var c = counter
            for (i in 7 downTo 0) {
                data[i] = (c and 0xFFL).toByte()
                c = c ushr 8
            }
            var hash: ByteArray? = null
            return try {
                val mac = Mac.getInstance("HmacSHA1")
                mac.init(SecretKeySpec(key, "HmacSHA1"))
                hash = mac.doFinal(data)
                val offset = hash[hash.size - 1].toInt() and 0x0f
                val binCode = ((hash[offset].toInt() and 0x7f) shl 24) or
                    ((hash[offset + 1].toInt() and 0xff) shl 16) or
                    ((hash[offset + 2].toInt() and 0xff) shl 8) or
                    (hash[offset + 3].toInt() and 0xff)
                val mod = 10.0.pow(digits.toDouble()).toInt()
                val code = (binCode % mod).toString().padStart(digits, '0')
                TotpCode(code = code, remainingSecs = remaining, period = period)
            } catch (_: Exception) {
                null
            } finally {
                Arrays.fill(key, 0.toByte())
                hash?.let { Arrays.fill(it, 0.toByte()) }
            }
        }

        fun normalizeDomain(originOrUrl: String): String {
            return try {
                val host = URI(originOrUrl).host
                if (!host.isNullOrBlank()) {
                    host.lowercase().removePrefix("www.")
                } else {
                    fallbackDomain(originOrUrl)
                }
            } catch (_: Exception) {
                fallbackDomain(originOrUrl)
            }
        }

        private fun fallbackDomain(raw: String): String {
            return raw.trim()
                .removePrefix("https://")
                .removePrefix("http://")
                .substringBefore('/')
                .substringBefore(':')
                .lowercase()
                .removePrefix("www.")
        }
    }

    private val gson: Gson = GsonBuilder().setPrettyPrinting().create()
    private var masterKey: ByteArray? = null
    private var salt: ByteArray? = null
    private var entries: MutableList<VaultEntry> = mutableListOf()

    val isInitialized: Boolean get() = vaultFile.exists()
    val isUnlocked: Boolean get() = masterKey != null
    val isBiometricEnabled: Boolean get() = bioKeyFile.exists()

    fun lock() {
        masterKey?.let { Arrays.fill(it, 0.toByte()) }
        masterKey = null
        salt?.let { Arrays.fill(it, 0.toByte()) }
        salt = null
        entries.clear()
    }

    fun create(masterPassword: String) {
        require(masterPassword.length >= 8) { "Master password must be at least 8 characters." }
        lock()
        val newSalt = ByteArray(16).also { rng.nextBytes(it) }
        val key = deriveKeyArgon2id(masterPassword, newSalt)
        masterKey = key
        salt = newSalt
        entries = mutableListOf()
        if (bioKeyFile.exists()) bioKeyFile.delete()
        saveToDisk()
    }

    fun unlock(masterPassword: String) {
        val env = readEnvelope(vaultFile)
        val envSalt = Base64.getDecoder().decode(env.kdf.saltB64)
        require(envSalt.size == 16) { "Invalid vault salt." }
        val key = deriveKeyArgon2id(
            masterPassword,
            envSalt,
            env.kdf.memoryKib,
            env.kdf.iterations,
            env.kdf.parallelism
        )
        val payload = try {
            decryptEnvelope(env, key)
        } catch (t: Throwable) {
            Arrays.fill(key, 0.toByte())
            Arrays.fill(envSalt, 0.toByte())
            throw t
        }
        lock()
        masterKey = key
        salt = envSalt
        entries = payload.entries.toMutableList()
    }

    // --- Android Keystore + BiometricPrompt CryptoObject support ---

    private fun getOrCreateKeystoreKey(): SecretKey {
        val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        if (ks.containsAlias(KEYSTORE_ALIAS)) {
            return (ks.getEntry(KEYSTORE_ALIAS, null) as KeyStore.SecretKeyEntry).secretKey
        }
        val keyGen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        val spec = KeyGenParameterSpec.Builder(
            KEYSTORE_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setUserAuthenticationRequired(true)
            .setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
            .build()
        keyGen.init(spec)
        return keyGen.generateKey()
    }

    fun createBiometricEncryptCipher(): Cipher {
        val key = getOrCreateKeystoreKey()
        return Cipher.getInstance("AES/GCM/NoPadding").apply {
            init(Cipher.ENCRYPT_MODE, key)
        }
    }

    fun finalizeEnableBiometric(authenticatedCipher: Cipher) {
        val mk = masterKey ?: error("Vault must be unlocked first.")
        val wrapped = authenticatedCipher.doFinal(mk)
        val iv = authenticatedCipher.iv
        val payload = mapOf(
            "iv" to Base64.getEncoder().encodeToString(iv),
            "wrapped" to Base64.getEncoder().encodeToString(wrapped)
        )
        bioKeyFile.writeText(gson.toJson(payload))
    }

    fun disableBiometric() {
        if (bioKeyFile.exists()) bioKeyFile.delete()
        try {
            val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
            if (ks.containsAlias(KEYSTORE_ALIAS)) ks.deleteEntry(KEYSTORE_ALIAS)
        } catch (_: Exception) {
        }
    }

    fun createBiometricDecryptCipher(): Cipher {
        require(bioKeyFile.exists()) { "Biometric unlock not enabled." }
        val map = gson.fromJson(bioKeyFile.readText(), Map::class.java)
        val iv = Base64.getDecoder().decode(map["iv"] as String)
        val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        val key = (ks.getEntry(KEYSTORE_ALIAS, null) as KeyStore.SecretKeyEntry).secretKey
        return Cipher.getInstance("AES/GCM/NoPadding").apply {
            init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, iv))
        }
    }

    fun finalizeBiometricUnlock(authenticatedCipher: Cipher) {
        val map = gson.fromJson(bioKeyFile.readText(), Map::class.java)
        val wrapped = Base64.getDecoder().decode(map["wrapped"] as String)
        val key = authenticatedCipher.doFinal(wrapped)
        if (key.size != 32) {
            Arrays.fill(key, 0.toByte())
            throw IllegalArgumentException("Invalid biometric key.")
        }
        val env = readEnvelope(vaultFile)
        val envSalt = Base64.getDecoder().decode(env.kdf.saltB64)
        val payload = try {
            decryptEnvelope(env, key)
        } catch (t: Throwable) {
            Arrays.fill(key, 0.toByte())
            Arrays.fill(envSalt, 0.toByte())
            throw t
        }
        lock()
        masterKey = key
        salt = envSalt
        entries = payload.entries.toMutableList()
    }

    // --- Entry CRUD ---

    fun listEntries(): List<VaultEntry> {
        check(isUnlocked) { "Vault is locked." }
        return entries.toList()
    }

    fun findForOrigin(origin: String): List<VaultEntry> {
        if (!isUnlocked) return emptyList()
        val dom = normalizeDomain(origin)
        if (dom.isEmpty()) return emptyList()
        return entries.filter {
            it.origin.equals(origin, ignoreCase = true) ||
                it.domain.equals(dom, ignoreCase = true) ||
                dom.endsWith(".${it.domain}")
        }
    }

    fun hasExactCredential(origin: String, username: String, password: String): Boolean {
        if (!isUnlocked) return false
        val dom = normalizeDomain(origin)
        return entries.any {
            (it.origin.equals(origin, ignoreCase = true) || it.domain.equals(dom, ignoreCase = true)) &&
                it.username == username && it.password == password
        }
    }

    fun upsertEntry(
        id: String?,
        origin: String,
        username: String,
        password: String,
        notes: String = "",
        totpSecret: String = ""
    ): VaultEntry {
        check(isUnlocked) { "Vault is locked." }
        val now = System.currentTimeMillis() / 1000L
        val dom = normalizeDomain(origin)
        val cleanTotp = totpSecret.trim().ifEmpty { null }

        val existingIdx = if (id != null) {
            entries.indexOfFirst { it.id == id }
        } else {
            entries.indexOfFirst { it.domain.equals(dom, ignoreCase = true) && it.username == username }
        }

        val entry = if (existingIdx >= 0) {
            val prev = entries[existingIdx]
            val pwdChanged = prev.password != password
            prev.copy(
                origin = origin,
                domain = dom,
                username = username,
                password = password,
                notes = notes.ifEmpty { prev.notes },
                totpSecret = if (id != null) cleanTotp else (cleanTotp ?: prev.totpSecret),
                breachedCount = if (pwdChanged) null else prev.breachedCount,
                breachCheckedAt = if (pwdChanged) null else prev.breachCheckedAt,
                updatedAt = now
            ).also { entries[existingIdx] = it }
        } else {
            VaultEntry(
                id = UUID.randomUUID().toString(),
                origin = origin,
                domain = dom,
                username = username,
                password = password,
                notes = notes,
                totpSecret = cleanTotp,
                createdAt = now,
                updatedAt = now
            ).also { entries.add(it) }
        }
        saveToDisk()
        return entry
    }

    fun setEntryBreach(id: String, count: Long) {
        check(isUnlocked) { "Vault is locked." }
        val idx = entries.indexOfFirst { it.id == id }
        if (idx < 0) return
        val now = System.currentTimeMillis() / 1000L
        entries[idx] = entries[idx].copy(breachedCount = count, breachCheckedAt = now)
        saveToDisk()
    }

    fun deleteEntry(id: String) {
        check(isUnlocked) { "Vault is locked." }
        entries.removeAll { it.id == id }
        saveToDisk()
    }

    // --- Cross-platform encrypted .moonvault export/import ---

    fun exportEncryptedJson(exportPassword: String): String {
        check(isUnlocked) { "Vault is locked." }
        require(exportPassword.length >= 8) { "Export password must be at least 8 characters." }
        val expSalt = ByteArray(16).also { rng.nextBytes(it) }
        val expKey = deriveKeyArgon2id(exportPassword, expSalt)
        return try {
            val env = encryptPayload(VaultPayload(version = 1, entries = entries.toList()), expKey, expSalt)
            gson.toJson(env)
        } finally {
            Arrays.fill(expKey, 0.toByte())
            Arrays.fill(expSalt, 0.toByte())
        }
    }

    fun importEncryptedJson(rawJson: String, importPassword: String): Int {
        check(isUnlocked) { "Unlock your local vault before importing." }
        val env = gson.fromJson(rawJson, VaultFileEnvelope::class.java)
            ?: error("Invalid vault export file.")
        val envSalt = Base64.getDecoder().decode(env.kdf.saltB64)
        val impKey = deriveKeyArgon2id(
            importPassword,
            envSalt,
            env.kdf.memoryKib,
            env.kdf.iterations,
            env.kdf.parallelism
        )
        val imported = try {
            decryptEnvelope(env, impKey)
        } finally {
            Arrays.fill(impKey, 0.toByte())
            Arrays.fill(envSalt, 0.toByte())
        }
        return mergeEntries(imported.entries)
    }

    fun mergeEntries(incoming: List<VaultEntry>): Int {
        check(isUnlocked) { "Vault is locked." }
        var count = 0
        for (item in incoming) {
            val idx = entries.indexOfFirst {
                it.domain.equals(item.domain, ignoreCase = true) && it.username == item.username
            }
            if (idx >= 0) {
                val prev = entries[idx]
                if (item.updatedAt >= prev.updatedAt &&
                    (prev.password != item.password || prev.totpSecret != item.totpSecret || prev.notes != item.notes)
                ) {
                    entries[idx] = item.copy(
                        totpSecret = item.totpSecret?.takeIf { it.isNotBlank() } ?: prev.totpSecret,
                        breachedCount = item.breachedCount ?: prev.breachedCount,
                        breachCheckedAt = item.breachCheckedAt ?: prev.breachCheckedAt
                    )
                    count++
                }
            } else {
                entries.add(item)
                count++
            }
        }
        if (count > 0) saveToDisk()
        return count
    }

    private fun saveToDisk() {
        val mk = masterKey ?: error("Vault is locked.")
        val s = salt ?: error("Vault salt missing.")
        val env = encryptPayload(VaultPayload(version = 1, entries = entries.toList()), mk, s)
        vaultFile.parentFile?.mkdirs()
        val tmp = File(vaultFile.parentFile, vaultFile.name + ".tmp")
        tmp.writeText(gson.toJson(env))
        java.nio.file.Files.move(
            tmp.toPath(),
            vaultFile.toPath(),
            java.nio.file.StandardCopyOption.REPLACE_EXISTING
        )
    }

    private fun encryptPayload(payload: VaultPayload, key: ByteArray, saltBytes: ByteArray): VaultFileEnvelope {
        val plaintext = gson.toJson(payload).toByteArray(Charsets.UTF_8)
        val nonce = ByteArray(12).also { rng.nextBytes(it) }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
        val ciphertext = try {
            cipher.doFinal(plaintext)
        } finally {
            Arrays.fill(plaintext, 0.toByte())
        }

        return VaultFileEnvelope(
            format = "moonbrowser-vault",
            version = 1,
            kdf = KdfMetadata(
                algorithm = "argon2id",
                memoryKib = KDF_MEMORY_KIB,
                iterations = KDF_ITERATIONS,
                parallelism = KDF_PARALLELISM,
                saltB64 = Base64.getEncoder().encodeToString(saltBytes)
            ),
            cipher = "aes-256-gcm",
            nonceB64 = Base64.getEncoder().encodeToString(nonce),
            ciphertextB64 = Base64.getEncoder().encodeToString(ciphertext)
        )
    }

    private fun decryptEnvelope(env: VaultFileEnvelope, key: ByteArray): VaultPayload {
        require(env.format == "moonbrowser-vault" && env.version == 1) {
            "Unsupported vault file format."
        }
        val nonce = Base64.getDecoder().decode(env.nonceB64)
        val ciphertext = Base64.getDecoder().decode(env.ciphertextB64)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
        val plaintext = try {
            cipher.doFinal(ciphertext)
        } catch (_: Exception) {
            error("Incorrect master password or corrupted vault.")
        }
        return try {
            gson.fromJson(String(plaintext, Charsets.UTF_8), VaultPayload::class.java)
                ?: error("Corrupted vault payload.")
        } finally {
            Arrays.fill(plaintext, 0.toByte())
        }
    }

    private fun readEnvelope(file: File): VaultFileEnvelope {
        require(file.exists()) { "Vault file not found." }
        return gson.fromJson(file.readText(), VaultFileEnvelope::class.java)
            ?: error("Invalid vault JSON.")
    }
}

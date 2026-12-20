package com.moonbrowser.android.storage

import org.bouncycastle.crypto.params.Ed25519PublicKeyParameters
import org.bouncycastle.crypto.signers.Ed25519Signer
import java.security.MessageDigest
import java.util.Base64

/**
 * Ed25519 signature verification for MoonBrowser release manifests (SHA256SUMS.txt).
 *
 * The updater downloads SHA256SUMS.txt.sig alongside SHA256SUMS.txt and refuses to trust any
 * checksum in the manifest unless the detached Ed25519 signature verifies against the embedded
 * public key below (fail closed).
 */
object ReleaseSignatureVerifier {
    /** Embedded Ed25519 release-signing public key (32 raw bytes). */
    val RELEASE_PUBLIC_KEY: ByteArray = byteArrayOf(
        0x3b, 0x63, 0x5f, 0xb3.toByte(), 0x91.toByte(), 0x71, 0x4b, 0x1f,
        0xd6.toByte(), 0x20, 0x96.toByte(), 0x8d.toByte(), 0x1f, 0x63, 0xc7.toByte(), 0x42,
        0x84.toByte(), 0xc6.toByte(), 0x05, 0x89.toByte(), 0x91.toByte(), 0xf4.toByte(), 0x76, 0x45,
        0xc6.toByte(), 0x4c, 0xee.toByte(), 0x29, 0x45, 0xdd.toByte(), 0x7a, 0xa9.toByte()
    )

    /** Lowercase SHA-256 fingerprint of RELEASE_PUBLIC_KEY. */
    const val RELEASE_PUBLIC_KEY_SHA256 =
        "bbb4af0b2ca8d3403f78407a9b20294c5fd64bf9c020f29fa0cc5ff984976e99"

    fun publicKeySha256Hex(keyBytes: ByteArray = RELEASE_PUBLIC_KEY): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(keyBytes)
        return digest.joinToString("") { "%02x".format(it) }
    }

    /** Decode a detached signature: accepts raw 64 bytes or trimmed standard Base64. */
    private fun decodeSignature(sigBytes: ByteArray): ByteArray? {
        if (sigBytes.isEmpty()) return null
        if (sigBytes.size == 64) return sigBytes
        val text = try {
            String(sigBytes, Charsets.UTF_8).trim()
        } catch (_: Exception) {
            return null
        }
        if (text.isEmpty()) return null
        val decoded = try {
            Base64.getDecoder().decode(text)
        } catch (_: IllegalArgumentException) {
            return null
        }
        return if (decoded.size == 64) decoded else null
    }

    fun verifyManifestSignatureWithKey(
        manifestBytes: ByteArray,
        signatureBytes: ByteArray,
        publicKeyBytes: ByteArray
    ): Boolean {
        if (manifestBytes.isEmpty() || publicKeyBytes.size != 32) return false
        val rawSig = decodeSignature(signatureBytes) ?: return false
        return try {
            val signer = Ed25519Signer()
            signer.init(false, Ed25519PublicKeyParameters(publicKeyBytes, 0))
            signer.update(manifestBytes, 0, manifestBytes.size)
            signer.verifySignature(rawSig)
        } catch (_: Exception) {
            false
        }
    }

    fun verifyManifestSignature(manifestBytes: ByteArray, signatureBytes: ByteArray): Boolean =
        verifyManifestSignatureWithKey(manifestBytes, signatureBytes, RELEASE_PUBLIC_KEY)
}

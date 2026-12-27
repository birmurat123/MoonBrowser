package com.moonbrowser.android

import com.moonbrowser.android.model.DownloadEntry
import com.moonbrowser.android.model.DownloadHistory
import com.moonbrowser.android.storage.UpdateChecker
import com.moonbrowser.android.web.TabWebViewPool
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.nio.file.Files

class UpdateAndDownloadsTest {
    private fun release(tag: String, draft: Boolean = false, pre: Boolean = false, withApk: Boolean = true): String {
        val v = tag.removePrefix("v")
        val apk = if (withApk) """{"name":"MoonBrowser-$v-android.apk","browser_download_url":"https://github.com/birmurat123/MoonBrowser/releases/download/$tag/MoonBrowser-$v-android.apk"},""" else ""
        return """{"tag_name":"$tag","draft":$draft,"prerelease":$pre,"body":"<b>notes</b>","assets":[$apk
            {"name":"SHA256SUMS.txt","browser_download_url":"https://github.com/birmurat123/MoonBrowser/releases/download/$tag/SHA256SUMS.txt"}]}"""
    }

    @Test
    fun semverIsStrict() {
        assertArrayEquals(intArrayOf(1, 1, 23), UpdateChecker.parseSemver("v1.1.23"))
        assertArrayEquals(intArrayOf(1, 1, 23), UpdateChecker.parseSemver("1.1.23"))
        for (bad in listOf("1.1", "1.1.23-beta", "v1.1.x", "", "01.1.1", "1.1.1.1", "vv1.1.1")) {
            assertNull(bad, UpdateChecker.parseSemver(bad))
        }
        assertTrue(UpdateChecker.isNewer("v1.1.23", "1.1.22"))
        assertTrue(UpdateChecker.isNewer("1.2.0", "1.1.99"))
        assertFalse(UpdateChecker.isNewer("1.1.22", "1.1.22"))
        assertFalse(UpdateChecker.isNewer("1.1.21", "1.1.22"))
        assertFalse(UpdateChecker.isNewer("garbage", "1.1.22"))
    }

    @Test
    fun releaseEvaluationAndSkipLogic() {
        assertEquals("update_available", UpdateChecker.evaluateRelease(release("v1.1.23"), "1.1.22", "", false).status)
        assertEquals("up_to_date", UpdateChecker.evaluateRelease(release("v1.1.23", draft = true), "1.1.22", "", false).status)
        assertEquals("up_to_date", UpdateChecker.evaluateRelease(release("v1.1.23", pre = true), "1.1.22", "", false).status)
        assertEquals("up_to_date", UpdateChecker.evaluateRelease(release("v1.1.22"), "1.1.22", "", false).status)
        assertEquals("up_to_date", UpdateChecker.evaluateRelease(release("v1.x"), "1.1.22", "", false).status)
        // Skipped version: auto check is silent, manual check still shows it, newer versions prompt again.
        assertEquals("skipped", UpdateChecker.evaluateRelease(release("v1.1.23"), "1.1.22", "1.1.23", false).status)
        assertEquals("update_available", UpdateChecker.evaluateRelease(release("v1.1.23"), "1.1.22", "1.1.23", true).status)
        assertEquals("update_available", UpdateChecker.evaluateRelease(release("v1.1.24"), "1.1.22", "1.1.23", false).status)
        val r = UpdateChecker.evaluateRelease(release("v1.1.23"), "1.1.22", "", false)
        assertNotNull(r.apkUrl); assertNotNull(r.sumsUrl)
        assertNull(UpdateChecker.evaluateRelease(release("v1.1.23", withApk = false), "1.1.22", "", false).apkUrl)
        assertEquals("error", UpdateChecker.evaluateRelease("not json", "1.1.22", "", false).status)
    }

    @Test
    fun ghostAndProxyNeverAutoCheck() {
        assertTrue(UpdateChecker.shouldAutoCheck(ghostActive = false, proxyMode = false))
        assertFalse(UpdateChecker.shouldAutoCheck(ghostActive = true, proxyMode = false))
        assertFalse(UpdateChecker.shouldAutoCheck(ghostActive = false, proxyMode = true))
    }

    @Test
    fun urlAllowlistAndRedirects() {
        assertTrue(UpdateChecker.isAllowedInitialUrl("https://github.com/birmurat123/MoonBrowser/releases/download/v1.1.23/a.apk"))
        assertFalse(UpdateChecker.isAllowedInitialUrl("http://github.com/birmurat123/MoonBrowser/releases/download/v1.1.23/a.apk"))
        assertFalse(UpdateChecker.isAllowedInitialUrl("https://github.com/evil/MoonBrowser/releases/download/v1/a.apk"))
        assertFalse(UpdateChecker.isAllowedInitialUrl("https://github.com.evil.com/birmurat123/MoonBrowser/releases/download/a"))
        assertTrue(UpdateChecker.isAllowedRedirect("https://objects.githubusercontent.com/x".toHttpUrl()))
        assertTrue(UpdateChecker.isAllowedRedirect("https://release-assets.githubusercontent.com/x".toHttpUrl()))
        assertTrue(UpdateChecker.isAllowedRedirect("https://github.com/birmurat123/MoonBrowser/releases/x".toHttpUrl()))
        assertFalse(UpdateChecker.isAllowedRedirect("https://github.com/other/repo".toHttpUrl()))
        assertFalse(UpdateChecker.isAllowedRedirect("http://objects.githubusercontent.com/x".toHttpUrl()))
        assertFalse(UpdateChecker.isAllowedRedirect("https://evil.example/x".toHttpUrl()))
        assertFalse(UpdateChecker.isAllowedRedirect("https://objects.githubusercontent.com.evil.example/x".toHttpUrl()))
    }

    @Test
    fun sha256VerificationFailsClosed() {
        val dir = Files.createTempDirectory("upd").toFile()
        val f = File(dir, "MoonBrowser-1.1.23-android.apk").apply { writeText("hello") }
        val good = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        val sums = "$good  MoonBrowser-1.1.23-android.apk\n${"0".repeat(64)}  other.exe\n"
        assertEquals(good, UpdateChecker.parseSha256Sums(sums, f.name))
        assertNull(UpdateChecker.parseSha256Sums(sums, "missing.apk"))
        assertTrue(UpdateChecker.verifyOrDelete(f, good))
        assertTrue(f.exists())
        assertFalse(UpdateChecker.verifyOrDelete(f, "0".repeat(64)))
        assertFalse("mismatch must delete the file", f.exists())
        val g = File(dir, "x.apk").apply { writeText("x") }
        assertFalse(UpdateChecker.verifyOrDelete(g, null))
        assertFalse("missing entry must delete the file", g.exists())
        dir.deleteRecursively()
    }

    @Test
    fun notesArePlainTextAndCapped() {
        val n = UpdateChecker.sanitizeNotes("a\u0000b\nc" + "x".repeat(5000))
        assertFalse(n.contains('\u0000'))
        assertTrue(n.length <= 1500)
    }

    @Test
    fun downloadHistoryPersistsOnlyNormalItemsAndOpensOnlyRecorded() {
        val list = (0 until 60).map { DownloadEntry(downloadManagerId = it + 1L, filename = "f$it", url = "https://x/$it", startedAt = it.toLong(), status = "completed") } +
            DownloadEntry(downloadManagerId = 99, filename = "ghost", url = "https://g", ephemeral = true, startedAt = 1000)
        val saved = DownloadHistory.forPersist(list)
        assertEquals(DownloadHistory.MAX, saved.size)
        assertTrue(saved.none { it.ephemeral })
        assertEquals("f59", saved.first().filename)
        val done = list.first()
        assertNotNull(DownloadHistory.canOpen(list, done.id))
        assertNull(DownloadHistory.canOpen(list, "not-recorded"))
        val inProgress = listOf(done.copy(status = "downloading"))
        assertNull(DownloadHistory.canOpen(inProgress, done.id))
        assertNull(DownloadHistory.canOpen(listOf(done.copy(downloadManagerId = -1)), done.id))
    }

    @Test
    fun releaseSignatureVerificationFailsClosed() {
        assertEquals(
            com.moonbrowser.android.storage.ReleaseSignatureVerifier.RELEASE_PUBLIC_KEY_SHA256,
            com.moonbrowser.android.storage.ReleaseSignatureVerifier.publicKeySha256Hex()
        )
        // RFC 8032 Section 7.1 TEST 2
        val rfcPub = byteArrayOf(
            0x3d, 0x40, 0x17, 0xc3.toByte(), 0xe8.toByte(), 0x43, 0x89.toByte(), 0x5a,
            0x92.toByte(), 0xb7.toByte(), 0x0a, 0xa7.toByte(), 0x4d, 0x1b, 0x7e, 0xbc.toByte(),
            0x9c.toByte(), 0x98.toByte(), 0x2c, 0xcf.toByte(), 0x2e, 0xc4.toByte(), 0x96.toByte(), 0x8c.toByte(),
            0xc0.toByte(), 0xcd.toByte(), 0x55, 0xf1.toByte(), 0x2a, 0xf4.toByte(), 0x66, 0x0c
        )
        val rfcMsg = byteArrayOf(0x72)
        val rfcSig = byteArrayOf(
            0x92.toByte(), 0xa0.toByte(), 0x09, 0xa9.toByte(), 0xf0.toByte(), 0xd4.toByte(), 0xca.toByte(), 0xb8.toByte(),
            0x72, 0x0e, 0x82.toByte(), 0x0b, 0x5f, 0x64, 0x25, 0x40,
            0xa2.toByte(), 0xb2.toByte(), 0x7b, 0x54, 0x16, 0x50, 0x3f, 0x8f.toByte(),
            0xb3.toByte(), 0x76, 0x22, 0x23, 0xeb.toByte(), 0xdb.toByte(), 0x69, 0xda.toByte(),
            0x08, 0x5a, 0xc1.toByte(), 0xe4.toByte(), 0x3e, 0x15, 0x99.toByte(), 0x6e,
            0x45, 0x8f.toByte(), 0x36, 0x13, 0xd0.toByte(), 0xf1.toByte(), 0x1d, 0x8c.toByte(),
            0x38, 0x7b, 0x2e, 0xae.toByte(), 0xb4.toByte(), 0x30, 0x2a, 0xee.toByte(),
            0xb0.toByte(), 0x0d, 0x29, 0x16, 0x12, 0xbb.toByte(), 0x0c, 0x00
        )
        assertTrue(com.moonbrowser.android.storage.ReleaseSignatureVerifier.verifyManifestSignatureWithKey(rfcMsg, rfcSig, rfcPub))
        val b64Sig = (java.util.Base64.getEncoder().encodeToString(rfcSig) + "\n").toByteArray()
        assertTrue(com.moonbrowser.android.storage.ReleaseSignatureVerifier.verifyManifestSignatureWithKey(rfcMsg, b64Sig, rfcPub))
        // Tampered manifest fails
        assertFalse(com.moonbrowser.android.storage.ReleaseSignatureVerifier.verifyManifestSignatureWithKey(byteArrayOf(0x73), rfcSig, rfcPub))
        // Wrong key fails
        assertFalse(com.moonbrowser.android.storage.ReleaseSignatureVerifier.verifyManifestSignature(rfcMsg, rfcSig))
        // Empty / malformed / truncated signatures fail
        assertFalse(com.moonbrowser.android.storage.ReleaseSignatureVerifier.verifyManifestSignatureWithKey(rfcMsg, ByteArray(0), rfcPub))
        assertFalse(com.moonbrowser.android.storage.ReleaseSignatureVerifier.verifyManifestSignatureWithKey(rfcMsg, "not-base64!!!".toByteArray(), rfcPub))
        assertFalse(com.moonbrowser.android.storage.ReleaseSignatureVerifier.verifyManifestSignatureWithKey(rfcMsg, rfcSig.copyOf(32), rfcPub))
    }

    @Test
    fun downloadFilenameSanitizerMatchesDesktopStrictParity() {
        assertEquals("evil.pdf", TabWebViewPool.sanitizeDownloadFilename("../../evil.pdf"))
        assertEquals("cmd.exe", TabWebViewPool.sanitizeDownloadFilename("..\\..\\Windows\\System32\\cmd.exe"))
        assertEquals("secret.txt", TabWebViewPool.sanitizeDownloadFilename("C:secret.txt"))
        assertEquals("_CON", TabWebViewPool.sanitizeDownloadFilename("CON"))
        assertEquals("_CON .txt", TabWebViewPool.sanitizeDownloadFilename("CON .txt"))
        assertEquals("_nul.pdf", TabWebViewPool.sanitizeDownloadFilename("nul.pdf"))
        assertEquals("report", TabWebViewPool.sanitizeDownloadFilename("report . .  "))
        assertEquals("download", TabWebViewPool.sanitizeDownloadFilename("..."))
        assertEquals("invoicefdp.exe", TabWebViewPool.sanitizeDownloadFilename("invoice\u202Efdp.exe"))
        val longName = "a".repeat(250) + ".pdf"
        val safeLong = TabWebViewPool.sanitizeDownloadFilename(longName)
        assertTrue(safeLong.length <= 180)
        assertTrue(safeLong.endsWith(".pdf"))
    }

    @Test
    fun blockedUrlSchemesRejectDangerousAndSmuggledInputs() {
        assertTrue(TabWebViewPool.isBlockedScheme("javascript:alert(1)"))
        assertTrue(TabWebViewPool.isBlockedScheme("  \tJaVaScRiPt:alert(1)"))
        assertTrue(TabWebViewPool.isBlockedScheme("file:///etc/passwd"))
        assertTrue(TabWebViewPool.isBlockedScheme("content://com.example/secret"))
        assertTrue(TabWebViewPool.isBlockedScheme("intent://scan/#Intent;end"))
        assertTrue(TabWebViewPool.isBlockedScheme("data:text/html,<script>alert(1)</script>"))
        assertTrue(TabWebViewPool.isBlockedScheme("data:image/svg+xml,<svg></svg>"))
        assertFalse(TabWebViewPool.isBlockedScheme("https://example.com/page"))
        assertFalse(TabWebViewPool.isBlockedScheme("http://localhost:8080/"))
    }
}

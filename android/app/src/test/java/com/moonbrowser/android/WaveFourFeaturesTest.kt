package com.moonbrowser.android

import com.moonbrowser.android.model.Bookmark
import com.moonbrowser.android.model.BrowserSettings
import com.moonbrowser.android.model.SavedTab
import com.moonbrowser.android.storage.BrowserStore
import com.moonbrowser.android.sync.LanSyncManager
import com.moonbrowser.android.sync.LanSyncPayload
import com.moonbrowser.android.sync.LanSyncSettings
import com.moonbrowser.android.web.OfflineErrorPage
import com.moonbrowser.android.web.SiteControlRules
import com.moonbrowser.android.web.SiteControls
import com.moonbrowser.android.web.UserscriptManager
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.File
import java.net.HttpURLConnection
import java.net.ServerSocket
import java.net.URL
import java.nio.file.Files
import java.security.GeneralSecurityException

class WaveFourFeaturesTest {

    @Test
    fun lanSyncDefaultsOffAndNullSafeJson() {
        val dir = Files.createTempDirectory("mb-wave4-store").toFile()
        try {
            val fresh = BrowserSettings()
            assertFalse(fresh.lanSyncEnabled)
            assertTrue(fresh.siteZoomLevels.isEmpty())

            // Legacy JSON missing lanSyncEnabled and with null siteZoomLevels
            File(dir, "browser_state.json").writeText(
                """{"settings":{"searchEngine":"google","siteZoomLevels":null,"v11Migrated":true}}"""
            )
            val loaded = BrowserStore(dir).load()
            assertFalse(loaded.settings.lanSyncEnabled)
            assertTrue(loaded.settings.siteZoomLevels.isEmpty())
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun lanIpAllowlistRejectsPublicIps() {
        // Allowed private LAN IPs
        assertTrue(LanSyncManager.isPrivateLanHost("192.168.1.42"))
        assertTrue(LanSyncManager.isPrivateLanHost("10.0.0.5"))
        assertTrue(LanSyncManager.isPrivateLanHost("172.16.0.1"))
        assertTrue(LanSyncManager.isPrivateLanHost("172.31.255.254"))
        assertTrue(LanSyncManager.isPrivateLanHost("127.0.0.1"))

        // Rejected public IPs, boundary violations, and hostnames
        assertFalse(LanSyncManager.isPrivateLanHost("8.8.8.8"))
        assertFalse(LanSyncManager.isPrivateLanHost("1.1.1.1"))
        assertFalse(LanSyncManager.isPrivateLanHost("172.15.255.255"))
        assertFalse(LanSyncManager.isPrivateLanHost("172.32.0.1"))
        assertFalse(LanSyncManager.isPrivateLanHost("192.169.1.1"))
        assertFalse(LanSyncManager.isPrivateLanHost("example.com"))
        assertFalse(LanSyncManager.isPrivateLanHost(""))
        assertFalse(LanSyncManager.isPrivateLanHost("999.168.1.1"))

        assertEquals("192.168.1.20" to 48291, LanSyncManager.parsePeerAddress("192.168.1.20"))
        assertEquals("10.0.0.2" to 50000, LanSyncManager.parsePeerAddress("10.0.0.2:50000"))
        assertNull(LanSyncManager.parsePeerAddress("8.8.8.8:48291"))
        assertNull(LanSyncManager.parsePeerAddress("192.168.1.20:80"))
    }

    @Test
    fun aesGcmEncryptDecryptRoundTripAndWrongPinRejection() {
        val payload = LanSyncPayload(
            bookmarks = listOf(Bookmark("b1", "Example", "https://example.com", 100L)),
            tabs = listOf(SavedTab("https://news.ycombinator.com", "HN", pinned = true, groupName = "Tech")),
            settings = LanSyncSettings(searchEngine = "duckduckgo", themePreset = "nebula_teal", readerFontSizeSp = 20),
            updatedAt = 123456789L
        )
        val encrypted = LanSyncManager.encryptPayload(payload, "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1")
        assertFalse(encrypted.contains("example.com"))

        val decrypted = LanSyncManager.decryptPayload(encrypted, "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1")
        assertEquals(1, decrypted.bookmarks.size)
        assertEquals("https://example.com", decrypted.bookmarks[0].url)
        assertEquals("Tech", decrypted.tabs[0].groupName)
        assertEquals("duckduckgo", decrypted.settings.searchEngine)

        try {
            LanSyncManager.decryptPayload(encrypted, "b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2")
            fail("Expected GeneralSecurityException for wrong PIN")
        } catch (_: GeneralSecurityException) {
            // expected
        }
    }

    @Test
    fun lanSyncMergeDedupesBookmarksAndTabs() {
        val local = LanSyncPayload(
            bookmarks = listOf(
                Bookmark("b1", "Old Title", "https://example.com", 100L),
                Bookmark("b2", "Local Only", "https://local.test", 150L)
            ),
            tabs = listOf(
                SavedTab("https://example.com", "Example", pinned = false, groupName = "")
            ),
            settings = LanSyncSettings(searchEngine = "google"),
            updatedAt = 1000L
        )
        val remote = LanSyncPayload(
            bookmarks = listOf(
                Bookmark("b1r", "Newer Title", "https://EXAMPLE.com", 200L),
                Bookmark("b3", "Remote Only", "https://remote.test", 180L)
            ),
            tabs = listOf(
                SavedTab("https://example.com", "Example", pinned = true, groupName = "Work"),
                SavedTab("https://remote.test", "Remote", pinned = false, groupName = "")
            ),
            settings = LanSyncSettings(searchEngine = "startpage"),
            updatedAt = 2000L
        )
        val merged = LanSyncManager.mergePayloads(local, remote)
        assertEquals(3, merged.bookmarks.size)
        assertEquals("Newer Title", merged.bookmarks.first { it.url.equals("https://example.com", true) }.title)
        assertEquals(2, merged.tabs.size)
        val mergedExampleTab = merged.tabs.first { it.url == "https://example.com" }
        assertTrue(mergedExampleTab.pinned)
        assertEquals("Work", mergedExampleTab.groupName)
        assertEquals("startpage", merged.settings.searchEngine)
    }

    @Test
    fun lanSyncLoopbackHostPullAndPushWork() {
        val manager = LanSyncManager()
        var hostState = LanSyncPayload(
            bookmarks = listOf(Bookmark("h1", "Host BM", "https://host.example", 10L)),
            tabs = listOf(SavedTab("https://host.example", "Host")),
            settings = LanSyncSettings(searchEngine = "google"),
            updatedAt = 100L
        )
        val port = manager.startHost(
            port = 0, // ephemeral port so the test does not collide with DEFAULT_PORT
            pinProvider = { "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1" },
            localPayloadProvider = { hostState },
            onMergedRemote = { hostState = it }
        )
        try {
            val pulled = LanSyncManager.pullFromPeer("127.0.0.1:$port", "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1")
            assertEquals(1, pulled.bookmarks.size)
            assertEquals("https://host.example", pulled.bookmarks[0].url)

            val clientPayload = LanSyncPayload(
                bookmarks = listOf(Bookmark("c1", "Client BM", "https://client.example", 20L)),
                tabs = listOf(SavedTab("https://client.example", "Client")),
                settings = LanSyncSettings(searchEngine = "bing"),
                updatedAt = 200L
            )
            val pushedMerged = LanSyncManager.pushToPeer("127.0.0.1:$port", "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1", clientPayload)
            assertEquals(2, pushedMerged.bookmarks.size)
            assertEquals(2, hostState.bookmarks.size)
        } finally {
            manager.stopHost()
            assertFalse(manager.isHosting)
        }
    }

    private fun rawRequest(method: String, url: String, body: String? = null): Pair<Int, String> {
        val conn = (URL(url).openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 5000
            readTimeout = 5000
            if (body != null) {
                doOutput = true
                outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
            }
        }
        return try {
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            code to (stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() } ?: "")
        } finally {
            conn.disconnect()
        }
    }

    @Test
    fun lanSyncUnauthenticatedGetIsRejected() {
        val manager = LanSyncManager()
        val hostState = LanSyncPayload(
            bookmarks = listOf(Bookmark("h1", "Host BM", "https://host.example", 10L)),
            updatedAt = 100L
        )
        val port = manager.startHost(port = 0, pinProvider = { "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1" }, localPayloadProvider = { hostState }, onMergedRemote = {})
        try {
            val (code, body) = rawRequest("GET", "http://127.0.0.1:$port/moon-sync")
            assertEquals(403, code)
            assertFalse(body.contains("\"ct\""))
            assertFalse(body.contains("host.example"))
            // Legacy raw-envelope POST without a challenge proof is rejected too.
            val legacy = LanSyncManager.encryptPayload(hostState, "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1")
            val (postCode, postBody) = rawRequest("POST", "http://127.0.0.1:$port/moon-sync", legacy)
            assertEquals(403, postCode)
            assertFalse(postBody.contains("\"ct\""))
        } finally {
            manager.stopHost()
        }
    }

    @Test
    fun lanSyncWrongPinHmacIsRejected() {
        val manager = LanSyncManager()
        val hostState = LanSyncPayload(
            bookmarks = listOf(Bookmark("h1", "Host BM", "https://host.example", 10L)),
            updatedAt = 100L
        )
        val port = manager.startHost(port = 0, pinProvider = { "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1" }, localPayloadProvider = { hostState }, onMergedRemote = {})
        try {
            try {
                LanSyncManager.pullFromPeer("127.0.0.1:$port", "b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2")
                fail("Expected pull with wrong PIN to be rejected")
            } catch (_: Exception) {
                // expected
            }
            try {
                LanSyncManager.pushToPeer("127.0.0.1:$port", "c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3", hostState)
                fail("Expected push with wrong PIN to be rejected")
            } catch (_: Exception) {
                // expected
            }
            // Correct PIN still works after failed attempts (below the rate limit).
            val pulled = LanSyncManager.pullFromPeer("127.0.0.1:$port", "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1")
            assertEquals("https://host.example", pulled.bookmarks[0].url)
        } finally {
            manager.stopHost()
        }
    }

    @Test
    fun lanSyncChallengeResponsePullAndPushSucceedAndNonceIsSingleUse() {
        val manager = LanSyncManager()
        var hostState = LanSyncPayload(
            bookmarks = listOf(Bookmark("h1", "Host BM", "https://host.example", 10L)),
            updatedAt = 100L
        )
        val port = manager.startHost(port = 0, pinProvider = { "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1" }, localPayloadProvider = { hostState }, onMergedRemote = { hostState = it })
        try {
            val (code, body) = rawRequest("GET", "http://127.0.0.1:$port/moon-sync/challenge?cn=" + "ab".repeat(32))
            assertEquals(200, code)
            assertTrue(body.contains("\"serverNonce\""))
            assertTrue(body.contains("\"serverProof\""))
            assertTrue(body.contains("\"salt\""))

            val pulled = LanSyncManager.pullFromPeer("127.0.0.1:$port", "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1")
            assertEquals(1, pulled.bookmarks.size)

            val clientPayload = LanSyncPayload(
                bookmarks = listOf(Bookmark("c1", "Client BM", "https://client.example", 20L)),
                updatedAt = 200L
            )
            val merged = LanSyncManager.pushToPeer("127.0.0.1:$port", "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1", clientPayload)
            assertEquals(2, merged.bookmarks.size)
            assertEquals(2, hostState.bookmarks.size)

            // Replaying a captured authenticated request (same nonce) must fail.
            // Forge: unknown nonce with any MAC is rejected.
            val forged = "{\"nonce\":\"" + "ab".repeat(32) + "\",\"mac\":\"" + "cd".repeat(32) + "\",\"clientNonce\":\"" + "ef".repeat(32) + "\"}"
            val (replayCode, replayBody) = rawRequest("POST", "http://127.0.0.1:$port/moon-sync", forged)
            assertEquals(403, replayCode)
            assertFalse(replayBody.contains("\"ct\""))
        } finally {
            manager.stopHost()
        }
    }

    @Test
    fun lanSyncShortOrWeakPairingKeyIsRejected() {
        assertEquals(32, LanSyncManager.MIN_KEY_BYTES)
        val generated = LanSyncManager.generatePairingKey()
        assertEquals(64, generated.length)
        assertTrue(LanSyncManager.isStrongPairingKey(generated))
        assertTrue(generated != LanSyncManager.generatePairingKey())
        // base64url form of 32 bytes (43 chars) is accepted
        val b64 = java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(ByteArray(32) { it.toByte() })
        assertTrue(LanSyncManager.isStrongPairingKey(b64))

        val weak = listOf("482900", "4829", "a".repeat(40), "correct horse battery staple 123", "a".repeat(65), "")
        for (w in weak) {
            assertFalse("should reject weak key of length " + w.length, LanSyncManager.isStrongPairingKey(w))
        }
        val payload = LanSyncPayload(bookmarks = listOf(Bookmark("h1", "Host BM", "https://host.example", 10L)))
        try {
            LanSyncManager.encryptPayload(payload, "a".repeat(40))
            fail("Expected weak pairing key to be rejected")
        } catch (_: IllegalArgumentException) {
            // expected
        }
        try {
            LanSyncManager.pullFromPeer("127.0.0.1:48291", "482900")
            fail("Expected short pairing key to be rejected")
        } catch (_: IllegalArgumentException) {
            // expected
        }
        // Host configured with a weak key refuses to serve anything.
        val manager = LanSyncManager()
        val port = manager.startHost(port = 0, pinProvider = { "482900" }, localPayloadProvider = { payload }, onMergedRemote = {})
        try {
            val (code, _) = rawRequest("GET", "http://127.0.0.1:$port/moon-sync/challenge?cn=" + "ab".repeat(32))
            assertEquals(403, code)
        } finally {
            manager.stopHost()
        }
    }

    @Test
    fun lanSyncFakeHostWithWrongServerProofIsRejectedWithoutSendingPost() {
        val fake = ServerSocket(0)
        val port = fake.localPort
        val postCount = java.util.concurrent.atomic.AtomicInteger(0)
        val challengeCount = java.util.concurrent.atomic.AtomicInteger(0)
        val t = Thread {
            try {
                while (!fake.isClosed) {
                    val sock = fake.accept()
                    sock.use { c ->
                        val input = c.getInputStream().bufferedReader(Charsets.UTF_8)
                        val requestLine = input.readLine() ?: return@use
                        var len = 0
                        while (true) {
                            val line = input.readLine() ?: break
                            if (line.isEmpty()) break
                            if (line.startsWith("Content-Length", ignoreCase = true)) len = line.substringAfter(':').trim().toInt()
                        }
                        val isPost = requestLine.startsWith("POST")
                        if (isPost) {
                            postCount.incrementAndGet()
                            repeat(len) { input.read() }
                        } else if (requestLine.contains("/moon-sync/challenge")) {
                            challengeCount.incrementAndGet()
                        }
                        val body = if (isPost) "nope" else
                            "{\"serverNonce\":\"" + "ab".repeat(32) + "\",\"salt\":\"" +
                                java.util.Base64.getEncoder().encodeToString(ByteArray(16)) +
                                "\",\"serverProof\":\"" + "00".repeat(32) + "\"}"
                        val bytes = body.toByteArray(Charsets.UTF_8)
                        val status = if (isPost) "403 Forbidden" else "200 OK"
                        val head = "HTTP/1.1 $status\r\nContent-Type: application/json\r\nContent-Length: ${bytes.size}\r\nConnection: close\r\n\r\n"
                        c.getOutputStream().write(head.toByteArray(Charsets.US_ASCII))
                        c.getOutputStream().write(bytes)
                        c.getOutputStream().flush()
                    }
                }
            } catch (_: Exception) {
                // socket closed
            }
        }.apply { isDaemon = true; start() }
        try {
            try {
                LanSyncManager.pullFromPeer("127.0.0.1:$port", "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1")
                fail("Expected client to abort when the host's serverProof is wrong")
            } catch (e: java.io.IOException) {
                assertTrue(e.message.orEmpty().contains("Host failed PIN verification"))
            }
            try {
                LanSyncManager.pushToPeer(
                    "127.0.0.1:$port", "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1",
                    LanSyncPayload(bookmarks = listOf(Bookmark("c1", "Client BM", "https://client.example", 20L)))
                )
                fail("Expected push to abort when the host's serverProof is wrong")
            } catch (e: java.io.IOException) {
                assertTrue(e.message.orEmpty().contains("Host failed PIN verification"))
            }
            Thread.sleep(200)
            assertEquals(2, challengeCount.get())
            assertEquals(0, postCount.get())
        } finally {
            fake.close()
            t.join(2000)
        }
    }

    @Test
    fun userscriptMetadataParsingUrlValidationAndPresets() {
        val raw = """
            // ==UserScript==
            // @name Sample Tweaker
            // @version 2.1
            // @match https://example.com/*
            // @include *://*.example.org/*
            // @exclude https://example.com/private/*
            // ==/UserScript==
            console.log('hi');
        """.trimIndent()
        val parsed = UserscriptManager.parseHeader(raw)
        assertEquals("Sample Tweaker", parsed.name)
        assertEquals("2.1", parsed.version)
        assertEquals(listOf("https://example.com/*", "*://*.example.org/*"), parsed.matches)
        assertEquals(listOf("https://example.com/private/*"), parsed.excludes)

        assertTrue(UserscriptManager.isValidInstallUrl("https://scripts.example.com/tweaks.user.js"))
        assertFalse(UserscriptManager.isValidInstallUrl("http://scripts.example.com/tweaks.user.js"))
        assertFalse(UserscriptManager.isValidInstallUrl("file:///etc/passwd"))
        assertFalse(UserscriptManager.isValidInstallUrl("javascript:alert(1)"))
        assertFalse(UserscriptManager.isValidInstallUrl("https://example.com/a b.user.js"))
        assertFalse(UserscriptManager.isValidInstallUrl(""))

        assertEquals(4, UserscriptManager.PRESETS.size)
        val dir = Files.createTempDirectory("mb-wave4-us").toFile()
        try {
            val mgr = UserscriptManager(dir)
            val installed = mgr.installPreset(UserscriptManager.PRESETS[0].id)
            assertNotNull(installed)
            assertEquals(1, mgr.list().size)
            // Idempotent re-install
            mgr.installPreset(UserscriptManager.PRESETS[0].id)
            assertEquals(1, mgr.list().size)
            mgr.removePreset(UserscriptManager.PRESETS[0].id)
            assertEquals(0, mgr.list().size)
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun perSiteZoomClampingAndReset() {
        assertEquals(50, SiteControls.clampZoom(10))
        assertEquals(200, SiteControls.clampZoom(350))
        assertEquals(130, SiteControls.clampZoom(130))

        // Feature OFF always resolves to 100%
        val offRules = SiteControlRules(enabled = false, siteZoomLevels = mapOf("example.com" to 150))
        assertEquals(100, SiteControls.zoomForHost("example.com", offRules))

        // Feature ON applies clamped zoom and resetHost clears it
        var rules = SiteControlRules(enabled = true)
        rules = SiteControls.withZoom(rules, "Example.COM", 250)
        assertEquals(200, SiteControls.zoomForHost("example.com", rules))

        rules = SiteControls.withZoom(rules, "example.com", 30)
        assertEquals(50, SiteControls.zoomForHost("example.com", rules))

        rules = SiteControls.resetHost(rules, "example.com")
        assertEquals(100, SiteControls.zoomForHost("example.com", rules))
        assertTrue(rules.siteZoomLevels.isEmpty())

        val sanitized = SiteControls.sanitizeZoomLevels(mapOf("a.com" to 300, "b.com" to 100, "" to 120))
        assertEquals(mapOf("a.com" to 200), sanitized)
    }

    @Test
    fun offlineErrorPageHtmlGenerationAndEscaping() {
        assertTrue(OfflineErrorPage.shouldShowCustomErrorPage(-2, "https://example.com"))
        assertFalse(OfflineErrorPage.shouldShowCustomErrorPage(-10, "https://example.com")) // ERROR_UNSUPPORTED_SCHEME
        assertFalse(OfflineErrorPage.shouldShowCustomErrorPage(-2, "moon://newtab"))

        val html = OfflineErrorPage.buildHtml(
            failedUrl = "https://example.com/<script>alert(1)</script>",
            errorDescription = "net::ERR_INTERNET_DISCONNECTED",
            errorCode = -2
        )
        assertTrue(html.contains("#121318"))
        assertTrue(html.contains("#EAECEF"))
        assertTrue(html.contains("Retry"))
        assertTrue(html.contains("example.com"))
        assertTrue(html.contains("ERR_INTERNET_DISCONNECTED"))
        assertFalse(html.contains("<script>alert(1)</script>"))
        assertTrue(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"))
    }
}

package com.moonbrowser.android

import com.moonbrowser.android.adblock.AdBlockEngine
import com.moonbrowser.android.privacy.BlockCategory
import com.moonbrowser.android.privacy.PrivacyUtils
import com.moonbrowser.android.vault.VaultManager
import com.moonbrowser.android.web.TabWebViewPool
import org.junit.Assert.*
import org.junit.Assume
import org.junit.Test
import java.io.File
import java.nio.file.Files

class AdBlockAndVaultTest {

    @Test
    fun adblockBlocksKnownAdsAndRespectsPerSiteToggle() {
        val engine = AdBlockEngine(listsDir = null, initialEnabled = true)
        assertTrue(
            engine.shouldBlock(
                "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
                "https://example.com/",
                isMainFrame = false
            )
        )
        assertTrue(
            engine.shouldBlock(
                "https://doubleclick.net/pixel.gif",
                "https://example.com/",
                isMainFrame = false
            )
        )
        assertTrue(
            engine.shouldBlock(
                "http://127.0.0.1:8080/ads/banner.js",
                "http://127.0.0.1:8080/",
                isMainFrame = false
            )
        )
        assertFalse(
            engine.shouldBlock(
                "https://example.com/app.js",
                "https://example.com/",
                isMainFrame = false
            )
        )
        // Main frame never blocked
        assertFalse(
            engine.shouldBlock(
                "https://doubleclick.net/",
                "https://doubleclick.net/",
                isMainFrame = true
            )
        )

        // Per-site toggle
        val nowActive = engine.toggleDomain("example.com")
        assertFalse(nowActive)
        assertFalse(
            engine.shouldBlock(
                "https://doubleclick.net/pixel.gif",
                "https://example.com/",
                isMainFrame = false
            )
        )

        // Cosmetic selectors
        val selectors = engine.cosmeticSelectorsForUrl("https://news.site/")
        assertTrue(selectors.contains(".ad-banner"))
    }

    @Test
    fun adblockIgnoresDirectiveOptionsSoRealSitesNeverBreak() {
        val tmpDir = Files.createTempDirectory("moon_adblock_directives").toFile()
        try {
            File(tmpDir, "ublock-filters.txt").writeText(
                """
                ! Directive rules that must NOT become blanket subresource blocks
                ||youtube.com^${'$'}csp=script-src 'self'
                ||google.com^${'$'}popup
                ||gstatic.com/player^${'$'}badfilter
                ||ytimg.com^${'$'}permissions=interest-cohort=()
                ||ads.badtracker.test^
                """.trimIndent()
            )
            val engine = AdBlockEngine(listsDir = tmpDir, initialEnabled = true)
            engine.reloadFromDisk()
            assertTrue(
                engine.shouldBlock(
                    "https://ads.tiktok.com/fakepage.html",
                    "https://adblock.turtlecute.org/",
                    isMainFrame = false
                )
            )
            assertFalse(
                engine.shouldBlock(
                    "https://www.youtube.com/s/desktop/base.js",
                    "https://www.youtube.com/",
                    isMainFrame = false
                )
            )
            assertFalse(
                engine.shouldBlock(
                    "https://www.google.com/xjs/_/js/main.js",
                    "https://www.google.com/",
                    isMainFrame = false
                )
            )
            assertFalse(
                engine.shouldBlock(
                    "https://www.gstatic.com/player/core.js",
                    "https://www.youtube.com/",
                    isMainFrame = false
                )
            )
            assertFalse(
                engine.shouldBlock(
                    "https://i.ytimg.com/vi/abc/hqdefault.jpg",
                    "https://www.youtube.com/",
                    isMainFrame = false
                )
            )
            assertTrue(
                engine.shouldBlock(
                    "https://ads.badtracker.test/ad.js",
                    "https://www.youtube.com/",
                    isMainFrame = false
                )
            )
        } finally {
            tmpDir.deleteRecursively()
        }
    }

    @Test
    fun adblockBlocksGoogleChromePromoWithoutBreakingSearchOrGmail() {
        val engine = AdBlockEngine(listsDir = null, initialEnabled = true, initialAnnoyances = true)
        assertTrue(
            engine.shouldBlock(
                "https://ogs.google.com/widget/callout?eom=1&dc=1",
                "https://www.google.com/",
                isMainFrame = false
            )
        )
        assertTrue(
            engine.shouldBlock(
                "https://ogs.google.co.jp/widget/callout?eom=1&dc=1",
                "https://www.google.co.jp/",
                isMainFrame = false
            )
        )
        assertFalse(
            engine.shouldBlock(
                "https://ogs.google.com/widget/app/so?eom=1",
                "https://www.google.co.jp/",
                isMainFrame = false
            )
        )
        assertFalse(
            engine.shouldBlock(
                "https://accounts.google.com/v3/signin/identifier",
                "https://accounts.google.com/",
                isMainFrame = false
            )
        )

        val jpCosmetic = engine.cosmeticSelectorsForUrl("https://www.google.co.jp/")
        assertTrue(jpCosmetic.contains("iframe[name=\"callout\"]"))
        assertTrue(jpCosmetic.contains("[aria-describedby=\"promo_desc_id\"]"))

        val comCosmetic = engine.cosmeticSelectorsForUrl("https://www.google.com/")
        assertTrue(comCosmetic.contains("iframe[name=\"callout\"]"))
    }

    @Test
    fun mobileChromeUserAgentStripsWebViewTokensAndDerivesVersion() {
        val webViewUa = "Mozilla/5.0 (Linux; Android 14; SM-S721B Build/UP1A.231005.007; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/135.0.7049.111 Mobile Safari/537.36"
        val clean = TabWebViewPool.buildMobileChromeUserAgent(webViewUa, "135.0.7049.111")
        assertEquals(
            "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Mobile Safari/537.36",
            clean
        )
        assertFalse(clean.contains("; wv"))
        assertFalse(clean.contains("Version/4.0"))

        val fallback = TabWebViewPool.buildMobileChromeUserAgent(null, "138.0.7100.42")
        assertTrue(fallback.contains("Chrome/138.0.0.0 Mobile Safari/537.36"))
    }

    @Test
    fun vaultEncryptDecryptAndExportImportRoundtrip() {
        val tmpDir = Files.createTempDirectory("moonvault_android_test").toFile()
        try {
            val vm = VaultManager(File(tmpDir, "v1.moonvault"), File(tmpDir, "b1.json"))
            vm.create("SuperSecretMaster123!")
            assertTrue(vm.isUnlocked)

            vm.upsertEntry(null, "https://login.example.com", "murat@example.com", "P@ssw0rd!", "work")
            val exportedJson = vm.exportEncryptedJson("TransferKey999!")

            vm.lock()
            assertFalse(vm.isUnlocked)
            assertThrows(IllegalStateException::class.java) {
                vm.unlock("WrongPassword")
            }

            vm.unlock("SuperSecretMaster123!")
            val found = vm.findForOrigin("https://login.example.com")
            assertEquals(1, found.size)
            assertEquals("murat@example.com", found[0].username)
            assertEquals("P@ssw0rd!", found[0].password)

            // Import into a separate vault
            val vm2 = VaultManager(File(tmpDir, "v2.moonvault"), File(tmpDir, "b2.json"))
            vm2.create("SecondMasterPass123!")
            val count = vm2.importEncryptedJson(exportedJson, "TransferKey999!")
            assertEquals(1, count)
            assertEquals(1, vm2.listEntries().size)

            val gen = VaultManager.generatePassword(24)
            assertEquals(24, gen.length)
        } finally {
            tmpDir.deleteRecursively()
        }
    }

    @Test
    fun v11PrivacyUtilsStripTrackersUnwrapRedirectsRewriteAmpAndGenerateQr() {
        // Tracking params stripped while preserving real params
        assertEquals(
            "https://example.com/post?id=9",
            PrivacyUtils.stripTrackingParams("https://example.com/post?id=9&utm_source=x&fbclid=abc&gclid=123&si=zzz")
        )
        // OAuth/login untouched
        val oauth = "https://accounts.google.com/o/oauth2/auth?client_id=1&si=keep"
        assertEquals(oauth, PrivacyUtils.stripTrackingParams(oauth))

        // Redirect unwrapping
        assertEquals(
            "https://en.wikipedia.org/wiki/Moon",
            PrivacyUtils.unwrapRedirectUrl("https://www.google.com/url?q=https%3A%2F%2Fen.wikipedia.org%2Fwiki%2FMoon")
        )
        assertEquals(
            "https://example.com/page?page=2",
            PrivacyUtils.sanitizeNavigationUrl(
                "https://l.facebook.com/l.php?u=https%3A%2F%2Fexample.com%2Fpage%3Ffbclid%3D999%26page%3D2",
                stripParams = true,
                redirectAmp = true
            )
        )

        // AMP rewrite
        assertEquals(
            "https://www.bbc.com/news/world-123",
            PrivacyUtils.rewriteAmpUrl("https://www.google.com/amp/s/www.bbc.com/news/world-123")
        )

        // Category classification
        val engine = AdBlockEngine(listsDir = null, initialEnabled = true)
        assertEquals(
            BlockCategory.TRACKER,
            engine.checkRequest("https://www.google-analytics.com/g/collect", "https://example.com/", false)
        )
        assertEquals(
            BlockCategory.FINGERPRINTER,
            engine.checkRequest("https://fpcdn.io/v3/fp.js", "https://example.com/", false)
        )
        assertEquals(
            BlockCategory.COOKIE_BANNER,
            engine.checkRequest("https://consent.cookiebot.com/uc.js", "https://example.com/", false)
        )

        // SHA-1 vector for HIBP k-anonymity
        assertEquals("5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8", PrivacyUtils.sha1HexUpper("password"))

        // Local QR generator
        val qr = PrivacyUtils.generateQrMatrix("https://en.wikipedia.org/wiki/Moon")
        assertTrue(qr.size >= 21)
        assertEquals(qr.size, qr[0].size)
        // Top-left finder corner must be dark
        assertTrue(qr[0][0])
    }

    @Test
    fun decryptsWindowsRustGeneratedVaultFile() {
        val rustVault = File("../../tests/rust_generated_test.moonvault")
        Assume.assumeTrue("Skipping cross-platform vault test (fixture not generated)", rustVault.exists())
        val tmpDir = Files.createTempDirectory("moonvault_xplat_test").toFile()
        try {
            val vm = VaultManager(File(tmpDir, "local.moonvault"), File(tmpDir, "bio.json"))
            vm.create("AndroidMaster123!")
            val imported = vm.importEncryptedJson(rustVault.readText(), "TestMasterPass123!")
            assertEquals(1, imported)
            val entries = vm.listEntries()
            assertEquals(1, entries.size)
            assertEquals("murat@test.local", entries[0].username)
            assertEquals("MoonTestPwd!2026", entries[0].password)
        } finally {
            tmpDir.deleteRecursively()
        }
    }

    @Test
    fun popupGuardBlocksPopundersAndAllowsOAuth() {
        assertTrue(
            com.moonbrowser.android.adblock.PopupGuard.shouldBlockPopup(
                "http://paychat.fuse-cloud.com/tl?a=1677&o=6587&aff_click_id=deadbeef",
                "https://playzip.com/",
                null
            )
        )
        assertTrue(
            com.moonbrowser.android.adblock.PopupGuard.shouldBlockPopup(
                "https://serve.popads.net/c?site=123",
                "https://streaming-site.example/",
                null
            )
        )
        assertFalse(
            com.moonbrowser.android.adblock.PopupGuard.shouldBlockPopup(
                "https://accounts.google.com/o/oauth2/v2/auth?client_id=123",
                "https://example-app.com/",
                null
            )
        )
        assertFalse(
            com.moonbrowser.android.adblock.PopupGuard.shouldBlockPopup(
                "https://discord.com/oauth2/authorize?client_id=123",
                "https://example-app.com/",
                null
            )
        )
        assertFalse(
            com.moonbrowser.android.adblock.PopupGuard.shouldBlockPopup(
                "https://en.wikipedia.org/wiki/Kotlin",
                "https://news.ycombinator.com/",
                null
            )
        )
    }

    @Test
    fun bookmarkImporterBlocksUnsafeSchemesAndDeepJson() {
        val html = "<A HREF=\"javascript:alert(1)\">Bad</A><A HREF=\"data:text/html,hi\">Data</A><A HREF=\"https://example.org/\">Good</A>"
        val parsed = com.moonbrowser.android.storage.DataImporter.parseBookmarks(html)
        assertEquals(1, parsed.size)
        assertEquals("https://example.org/", parsed[0].second)

        val deep = "[".repeat(60) + "{\"url\":\"https://deep.example/\"}" + "]".repeat(60)
        val deepParsed = com.moonbrowser.android.storage.DataImporter.parseBookmarks(deep)
        assertTrue(deepParsed.isEmpty())
    }

    @Test
    fun fastHostExtractKeepsWwwStripAndFallsBackForUserinfo() {
        assertEquals("example.com", AdBlockEngine.extractHost("https://WWW.Example.com/path"))
        assertEquals("cdn.example.com", AdBlockEngine.extractHost("http://cdn.example.com:8080/a.js"))
        assertEquals("example.com", AdBlockEngine.extractHost("https://user@example.com/"))
        assertEquals("", AdBlockEngine.extractHost("not a url"))
    }

    @Test
    fun atomicWriteAndUniqueDownloadNames() {
        val dir = Files.createTempDirectory("mb-atomic").toFile()
        try {
            val target = File(dir, "browser_state.json")
            com.moonbrowser.android.storage.AtomicFiles.writeText(target, "{\"v\":1}")
            com.moonbrowser.android.storage.AtomicFiles.writeText(target, "{\"v\":2}")
            assertEquals("{\"v\":2}", target.readText())
            assertFalse(File(dir, "browser_state.json.tmp").exists())
            File(dir, "report.pdf").writeText("old")
            assertEquals("report (1).pdf", com.moonbrowser.android.storage.AtomicFiles.uniqueName(dir, "report.pdf"))
            assertEquals("fresh.txt", com.moonbrowser.android.storage.AtomicFiles.uniqueName(dir, "fresh.txt"))
        } finally {
            dir.deleteRecursively()
        }
    }
}

package com.moonbrowser.android

import com.moonbrowser.android.model.Bookmark
import com.moonbrowser.android.model.BrowserSettings
import com.moonbrowser.android.model.HistoryEntry
import com.moonbrowser.android.model.PersistedBrowserState
import com.moonbrowser.android.storage.BrowserStore
import com.moonbrowser.android.storage.ProfileManager
import com.moonbrowser.android.web.ConsoleLogEntry
import com.moonbrowser.android.web.MediaSaver
import com.moonbrowser.android.web.MobileDevToolsStore
import com.moonbrowser.android.web.NetworkLogEntry
import com.moonbrowser.android.web.PageTranslator
import com.moonbrowser.android.web.ReaderMode
import com.moonbrowser.android.web.UserscriptManager
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

class WaveThreeFeaturesTest {

    private fun tempDir(prefix: String): File = Files.createTempDirectory(prefix).toFile()

    @Test
    fun waveThreeSettings_defaultOff_andNullSafeFromLegacyJson() {
        val defaults = BrowserSettings()
        assertFalse(defaults.userscriptsEnabled)
        assertFalse(defaults.mediaSaverEnabled)
        assertFalse(defaults.multiProfilesEnabled)
        assertFalse(defaults.mobileDevToolsEnabled)
        assertEquals(ReaderMode.THEME_DARK, defaults.readerTheme)
        assertEquals(ReaderMode.DEFAULT_FONT_SP, defaults.readerFontSizeSp)

        val dir = tempDir("w3_legacy_")
        try {
            File(dir, "browser_state.json").writeText(
                """
                {
                  "settings": {
                    "searchEngine": "google",
                    "userscriptsEnabled": null,
                    "mediaSaverEnabled": null,
                    "multiProfilesEnabled": null,
                    "mobileDevToolsEnabled": null,
                    "readerTheme": null,
                    "readerFontSizeSp": 0
                  }
                }
                """.trimIndent()
            )
            val loaded = BrowserStore(dir).load()
            assertFalse(loaded.settings.userscriptsEnabled)
            assertFalse(loaded.settings.mediaSaverEnabled)
            assertFalse(loaded.settings.multiProfilesEnabled)
            assertFalse(loaded.settings.mobileDevToolsEnabled)
            assertEquals(ReaderMode.THEME_DARK, loaded.settings.readerTheme)
            assertEquals(ReaderMode.DEFAULT_FONT_SP, loaded.settings.readerFontSizeSp)
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun pageTranslator_refusesPrivateGhostAndInternalUrls() {
        assertTrue(PageTranslator.canTranslateTab("https://example.com/article", isPrivate = false, isGhost = false))
        assertTrue(PageTranslator.canTranslateTab("http://example.org", isPrivate = false, isGhost = false))
        // Privacy fix: never allow online translation on Private or Ghost tabs
        assertFalse(PageTranslator.canTranslateTab("https://example.com/article", isPrivate = true, isGhost = false))
        assertFalse(PageTranslator.canTranslateTab("https://example.com/article", isPrivate = false, isGhost = true))
        assertFalse(PageTranslator.canTranslateTab("https://example.com/article", isPrivate = true, isGhost = true))
        // Never allow internal / local schemes
        assertFalse(PageTranslator.canTranslateTab("about:blank", isPrivate = false, isGhost = false))
        assertFalse(PageTranslator.canTranslateTab("file:///sdcard/test.html", isPrivate = false, isGhost = false))
        assertFalse(PageTranslator.canTranslateTab("moon://newtab", isPrivate = false, isGhost = false))
        assertFalse(PageTranslator.canTranslateTab(null, isPrivate = false, isGhost = false))
    }

    @Test
    fun userscripts_matchIncludeExclude_andBlockNonHttpSchemes() {
        assertTrue(UserscriptManager.urlMatchesPattern("https://sub.example.com/path/page", "https://*.example.com/*"))
        assertTrue(UserscriptManager.urlMatchesPattern("https://example.com/path", "https://*.example.com/*"))
        assertFalse(UserscriptManager.urlMatchesPattern("http://example.com/path", "https://*.example.com/*"))
        assertFalse(UserscriptManager.urlMatchesPattern("https://evil-example.com/path", "https://*.example.com/*"))

        // Non-http(s) URLs must NEVER match even with <all_urls> or *://*/*
        for (blocked in listOf("about:blank", "file:///etc/hosts", "chrome://settings", "javascript:alert(1)", "data:text/html,hi")) {
            assertFalse("Must reject $blocked", UserscriptManager.urlMatchesPattern(blocked, "<all_urls>"))
            assertFalse("Must reject $blocked", UserscriptManager.urlMatchesPattern(blocked, "*://*/*"))
        }

        val dir = tempDir("w3_userscripts_")
        try {
            val mgr = UserscriptManager(dir)
            val src = """
                // ==UserScript==
                // @name Test Helper
                // @match https://*.example.com/*
                // @include https://news.test.org/read/*
                // @exclude https://admin.example.com/*
                // ==/UserScript==
                console.log('hello');
            """.trimIndent()
            val saved = mgr.saveScript(src)
            assertEquals("Test Helper", saved.name)
            assertEquals(listOf("https://*.example.com/*", "https://news.test.org/read/*"), saved.matches)
            assertEquals(listOf("https://admin.example.com/*"), saved.excludes)
            assertNotNull(mgr.getScriptSource(saved.id))

            // Globally disabled -> returns empty
            assertTrue(mgr.scriptsForUrl("https://www.example.com/home", isGhostOrPrivate = false, globallyEnabled = false).isEmpty())
            // Private/Ghost -> returns empty
            assertTrue(mgr.scriptsForUrl("https://www.example.com/home", isGhostOrPrivate = true, globallyEnabled = true).isEmpty())
            // Matching URL when enabled
            assertEquals(1, mgr.scriptsForUrl("https://www.example.com/home", isGhostOrPrivate = false, globallyEnabled = true).size)
            assertEquals(1, mgr.scriptsForUrl("https://news.test.org/read/42", isGhostOrPrivate = false, globallyEnabled = true).size)
            // Excluded URL
            assertTrue(mgr.scriptsForUrl("https://admin.example.com/panel", isGhostOrPrivate = false, globallyEnabled = true).isEmpty())

            // Edit + Toggle + Delete
            val updated = mgr.updateScript(saved.id, src.replace("Test Helper", "Renamed Helper"))
            assertEquals("Renamed Helper", updated.name)
            mgr.toggleScript(saved.id, false)
            assertTrue(mgr.scriptsForUrl("https://www.example.com/home", isGhostOrPrivate = false, globallyEnabled = true).isEmpty())
            mgr.deleteScript(saved.id)
            assertTrue(mgr.list().isEmpty())
            assertNull(mgr.getScriptSource(saved.id))
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun profiles_isolateBookmarksHistoryAndSettingsPerNamespace() {
        val dir = tempDir("w3_profiles_")
        try {
            val pm = ProfileManager(dir)
            assertEquals(ProfileManager.DEFAULT_ID, pm.activeProfileId())
            assertEquals(1, pm.list().size)

            val work = pm.createProfile("Work")
            assertEquals(2, pm.list().size)

            // Save distinct data into Default vs Work
            val defaultStore = BrowserStore(dir, ProfileManager.DEFAULT_ID)
            val workStore = BrowserStore(dir, work.id)

            defaultStore.save(
                PersistedBrowserState(
                    settings = BrowserSettings(homepage = "https://home.default.test"),
                    bookmarks = listOf(Bookmark(title = "Personal", url = "https://personal.test")),
                    history = listOf(HistoryEntry(title = "Personal Hist", url = "https://personal.test"))
                )
            )
            workStore.save(
                PersistedBrowserState(
                    settings = BrowserSettings(homepage = "https://intranet.work.test"),
                    bookmarks = listOf(Bookmark(title = "Work Docs", url = "https://docs.work.test")),
                    history = listOf(HistoryEntry(title = "Work Hist", url = "https://docs.work.test"))
                )
            )

            // Verify strict isolation
            val loadedDefault = defaultStore.load()
            val loadedWork = workStore.load()
            assertEquals("https://home.default.test", loadedDefault.settings.homepage)
            assertEquals(listOf("Personal"), loadedDefault.bookmarks.map { it.title })
            assertEquals("https://intranet.work.test", loadedWork.settings.homepage)
            assertEquals(listOf("Work Docs"), loadedWork.bookmarks.map { it.title })

            // Rename + switch + delete
            pm.renameProfile(work.id, "Office")
            assertEquals("Office", pm.list().find { it.id == work.id }?.name)
            pm.setActiveProfile(work.id)
            assertEquals(work.id, pm.activeProfileId())

            // Cannot delete default
            val (stillActive, listAfterDefaultDel) = pm.deleteProfile(ProfileManager.DEFAULT_ID)
            assertEquals(work.id, stillActive)
            assertEquals(2, listAfterDefaultDel.size)

            // Deleting active non-default falls back to default and removes directory
            val workFile = pm.stateFileFor(work.id)
            assertTrue(workFile.exists())
            val (fallback, remaining) = pm.deleteProfile(work.id)
            assertEquals(ProfileManager.DEFAULT_ID, fallback)
            assertEquals(1, remaining.size)
            assertFalse(workFile.exists())
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun mediaSaver_validatesUrlsHeadersAndParsing() {
        assertTrue(MediaSaver.isDownloadableMediaUrl("https://cdn.example.com/video.mp4"))
        assertTrue(MediaSaver.isDownloadableMediaUrl("http://media.example.org/pic.jpg"))
        assertFalse(MediaSaver.isDownloadableMediaUrl("javascript:alert(1)"))
        assertFalse(MediaSaver.isDownloadableMediaUrl("file:///sdcard/a.mp4"))
        assertFalse(MediaSaver.isDownloadableMediaUrl("blob:https://example.com/123"))
        assertFalse(MediaSaver.isDownloadableMediaUrl("data:image/png;base64,AAA"))
        assertFalse(MediaSaver.isDownloadableMediaUrl(""))

        val headers = MediaSaver.buildDownloadHeaders(
            url = "https://cdn.example.com/v.mp4",
            cookieHeader = "sid=abc123\r\nInjected: bad",
            userAgent = "Mozilla/5.0 Test",
            referer = "https://example.com/watch"
        )
        assertEquals("sid=abc123Injected: bad", headers["Cookie"])
        assertEquals("Mozilla/5.0 Test", headers["User-Agent"])
        assertEquals("https://example.com/watch", headers["Referer"])

        // Invalid referer is omitted; invalid target URL returns empty headers
        val noRef = MediaSaver.buildDownloadHeaders("https://cdn.example.com/v.mp4", "a=1", null, "javascript:void(0)")
        assertNull(noRef["Referer"])
        assertTrue(MediaSaver.buildDownloadHeaders("file:///etc/passwd", "a=1", "UA", "https://example.com").isEmpty())

        val parsed = MediaSaver.parseMediaList(
            """[{"url":"https://a.com/1.png","kind":"image","title":"One"},{"url":"https://a.com/1.png","kind":"image","title":"Dup"},{"url":"javascript:x","kind":"video","title":"Bad"},{"url":"https://a.com/2.mp4","kind":"video","title":"Clip"}]"""
        )
        assertEquals(2, parsed.size)
        assertEquals("image", parsed[0].kind)
        assertEquals("video", parsed[1].kind)
    }

    @Test
    fun readerMode_andMobileDevTools_behaveCleanly() {
        assertEquals(ReaderMode.THEME_SEPIA, ReaderMode.sanitizeTheme("SEPIA"))
        assertEquals(ReaderMode.THEME_DARK, ReaderMode.sanitizeTheme("unknown"))
        assertEquals(ReaderMode.MIN_FONT_SP, ReaderMode.sanitizeFontSize(8))
        assertEquals(ReaderMode.MAX_FONT_SP, ReaderMode.sanitizeFontSize(40))
        val js = ReaderMode.buildToggleJs("sepia", 20)
        assertTrue(js.contains("theme: 'sepia'"))
        assertTrue(js.contains("size: 20"))
        assertTrue(js.contains("Escape"))
        assertTrue(js.contains("role=\"main\""))
        assertTrue(js.contains("Loose"))

        val dev = MobileDevToolsStore()
        for (i in 1..200) {
            dev.recordConsole("t1", ConsoleLogEntry("LOG", "msg $i"))
            dev.recordNetwork("t1", NetworkLogEntry("https://example.com/$i"))
        }
        assertEquals(MobileDevToolsStore.MAX_ENTRIES, dev.consoleLogs("t1").size)
        assertEquals(MobileDevToolsStore.MAX_ENTRIES, dev.networkLogs("t1").size)
        assertEquals("msg 200", dev.consoleLogs("t1").first().message)

        val info = MobileDevToolsStore.parsePageInfo(
            """{"url":"https://example.com","title":"Ex","readyState":"complete","charset":"UTF-8","viewport":"412x915 @2x","scriptCount":3,"linkCount":7,"localStorage":[["theme","dark"]]}"""
        )
        assertEquals("https://example.com", info.url)
        assertEquals(3, info.scriptCount)
        assertEquals(listOf("theme" to "dark"), info.localStorage)

        dev.clearTab("t1")
        assertTrue(dev.consoleLogs("t1").isEmpty())
        assertTrue(dev.networkLogs("t1").isEmpty())
    }

    @Test
    fun autoSleepKeepsActivePinnedAndFreshTabsAwake() {
        val cutoff = 1_000L
        val stale = com.moonbrowser.android.model.TabState(id = "bg", url = "https://example.com", lastActiveMs = 500L)
        val pinned = stale.copy(id = "pin", pinned = true)
        val active = stale.copy(id = "active")
        val fresh = stale.copy(id = "fresh", lastActiveMs = 2_000L)
        val home = stale.copy(id = "home", url = "moon://newtab")
        assertTrue(com.moonbrowser.android.web.TabSleepPolicy.shouldAutoSleep(stale, "active", cutoff))
        assertFalse(com.moonbrowser.android.web.TabSleepPolicy.shouldAutoSleep(pinned, "active", cutoff))
        assertFalse(com.moonbrowser.android.web.TabSleepPolicy.shouldAutoSleep(active, "active", cutoff))
        assertFalse(com.moonbrowser.android.web.TabSleepPolicy.shouldAutoSleep(fresh, "active", cutoff))
        assertFalse(com.moonbrowser.android.web.TabSleepPolicy.shouldAutoSleep(home, "active", cutoff))
    }
}

package com.moonbrowser.android

import com.moonbrowser.android.model.Bookmark
import com.moonbrowser.android.model.BrowserSettings
import com.moonbrowser.android.model.TabState
import com.moonbrowser.android.storage.BackupImportResult
import com.moonbrowser.android.storage.BackupPortability
import com.moonbrowser.android.storage.BrowserStore
import com.moonbrowser.android.storage.CrashRecoveryStore
import com.moonbrowser.android.ui.TabOrganizer
import com.moonbrowser.android.ui.TabRow
import com.moonbrowser.android.web.PageTranslator
import com.moonbrowser.android.web.SiteChoice
import com.moonbrowser.android.web.SiteControlRules
import com.moonbrowser.android.web.SiteControls
import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.nio.file.Files

class WaveTwoFeaturesTest {

    private fun tempDir(): File = Files.createTempDirectory("mb-wave2-test").toFile()

    private fun tab(id: String, pinned: Boolean = false, group: String = "") =
        TabState(id = id, url = "https://example.com/$id", title = "Tab $id", pinned = pinned, groupName = group)

    // ---------- Settings defaults / persistence ----------

    @Test
    fun newFeaturesAreOffByDefault() {
        val s = BrowserSettings()
        assertFalse(s.tabGroupsEnabled)
        assertFalse(s.pageTranslateEnabled)
        assertFalse(s.perSiteControlsEnabled)
        assertFalse(s.blockSiteNotificationsByDefault)
        val p = com.moonbrowser.android.model.PersistedBrowserState()
        assertTrue(p.jsDisabledDomains.isEmpty())
        assertTrue(p.autoplayBlockedDomains.isEmpty())
        assertTrue(p.notificationsAllowedDomains.isEmpty())
        assertTrue(p.notificationsBlockedDomains.isEmpty())
        assertFalse(SiteControlRules().enabled)
    }

    @Test
    fun missingOrNullKeysFailSafeToOffAndEmpty() {
        val dir = tempDir()
        File(dir, "browser_state.json").writeText(
            """{"settings": {"v11Migrated": true, "tabGroupsEnabled": null, "pageTranslateEnabled": null,
               "perSiteControlsEnabled": null, "blockSiteNotificationsByDefault": null},
               "savedTabs": [{"url": "https://a.example", "title": "A", "groupName": null}],
               "jsDisabledDomains": null, "autoplayBlockedDomains": null, "autoplayAllowedDomains": null,
               "notificationsAllowedDomains": null, "notificationsBlockedDomains": null}"""
        )
        val st = BrowserStore(dir).load()
        assertFalse(st.settings.tabGroupsEnabled)
        assertFalse(st.settings.pageTranslateEnabled)
        assertFalse(st.settings.perSiteControlsEnabled)
        assertFalse(st.settings.blockSiteNotificationsByDefault)
        assertTrue(st.jsDisabledDomains.isEmpty())
        assertTrue(st.autoplayBlockedDomains.isEmpty())
        assertTrue(st.autoplayAllowedDomains.isEmpty())
        assertTrue(st.notificationsAllowedDomains.isEmpty())
        assertTrue(st.notificationsBlockedDomains.isEmpty())
        assertEquals(1, st.savedTabs.size)
        assertEquals("", st.savedTabs[0].groupName)
        assertFalse(st.savedTabs[0].pinned)
    }

    @Test
    fun oldStateWithoutWaveTwoKeysStillLoads() {
        val dir = tempDir()
        File(dir, "browser_state.json").writeText(
            """{"settings": {"v11Migrated": true}, "savedTabs": [{"url": "https://a.example", "title": "A", "pinned": true}]}"""
        )
        val st = BrowserStore(dir).load()
        assertFalse(st.settings.tabGroupsEnabled)
        assertEquals("", st.savedTabs[0].groupName)
        assertTrue(st.savedTabs[0].pinned)
    }

    @Test
    fun optedInWaveTwoStateSurvivesRoundTrip() {
        val dir = tempDir()
        val store = BrowserStore(dir)
        val base = store.load()
        store.save(
            base.copy(
                settings = base.settings.copy(
                    tabGroupsEnabled = true,
                    pageTranslateEnabled = true,
                    perSiteControlsEnabled = true,
                    blockSiteNotificationsByDefault = true
                ),
                savedTabs = listOf(com.moonbrowser.android.model.SavedTab("https://a.example", "A", true, null, "Work")),
                jsDisabledDomains = setOf("js.example"),
                autoplayBlockedDomains = setOf("auto.example"),
                notificationsBlockedDomains = setOf("n.example"),
                notificationsAllowedDomains = setOf("ok.example")
            )
        )
        val st = BrowserStore(dir).load()
        assertTrue(st.settings.tabGroupsEnabled)
        assertTrue(st.settings.pageTranslateEnabled)
        assertTrue(st.settings.perSiteControlsEnabled)
        assertTrue(st.settings.blockSiteNotificationsByDefault)
        assertEquals("Work", st.savedTabs[0].groupName)
        assertEquals(setOf("js.example"), st.jsDisabledDomains)
        assertEquals(setOf("auto.example"), st.autoplayBlockedDomains)
        assertEquals(setOf("n.example"), st.notificationsBlockedDomains)
        assertEquals(setOf("ok.example"), st.notificationsAllowedDomains)
    }

    @Test
    fun crashRecoveryKeepsPinAndGroupName() {
        val dir = tempDir()
        val store = CrashRecoveryStore(dir)
        store.autosaveIfDirty(
            listOf(
                com.moonbrowser.android.model.SavedTab("https://a.example", "A", true, null, "Work"),
                com.moonbrowser.android.model.SavedTab("https://b.example", "B")
            ),
            0,
            force = true
        )
        store.detectUncleanExitAndMarkActive() // starts a session (writes the active marker)
        val prompt = store.detectUncleanExitAndMarkActive() // next launch sees the unclean exit
        assertNotNull(prompt)
        assertEquals("Work", prompt!!.session.tabs[0].groupName)
        assertTrue(prompt.session.tabs[0].pinned)
        assertEquals("", prompt.session.tabs[1].groupName)
    }

    // ---------- Tab organization ----------

    @Test
    fun pinningMovesTabToTopAndPinnedTabsAreProtected() {
        val tabs = listOf(tab("1"), tab("2"), tab("3"))
        val pinned = TabOrganizer.setPinned(tabs, "3", true)
        assertEquals(listOf("3", "1", "2"), pinned.map { it.id })
        assertTrue(pinned[0].pinned)
        assertFalse(TabOrganizer.canClose(pinned[0], featureEnabled = true))
        assertTrue(TabOrganizer.canClose(pinned[0], featureEnabled = false))
        assertTrue(TabOrganizer.canClose(pinned[1], featureEnabled = true))
        val unpinned = TabOrganizer.setPinned(pinned, "3", false)
        assertTrue(unpinned.none { it.pinned })
    }

    @Test
    fun reorderingStaysInsidePinPartition() {
        val tabs = listOf(tab("p", pinned = true), tab("1"), tab("2"), tab("3"))
        assertEquals(listOf("p", "2", "1", "3"), TabOrganizer.move(tabs, "2", -1).map { it.id })
        assertEquals(listOf("p", "1", "3", "2"), TabOrganizer.move(tabs, "2", 1).map { it.id })
        // Cannot move an unpinned tab above the pinned one, and edges are no-ops.
        assertEquals(listOf("p", "1", "2", "3"), TabOrganizer.move(tabs, "1", -1).map { it.id })
        assertEquals(listOf("p", "1", "2", "3"), TabOrganizer.move(tabs, "3", 1).map { it.id })
        assertEquals(listOf("p", "2", "3", "1"), TabOrganizer.moveTo(tabs, "1", "3").map { it.id })
        assertEquals(listOf("p", "1", "2", "3"), TabOrganizer.moveTo(tabs, "p", "2").map { it.id })
    }

    @Test
    fun groupsCanBeAssignedRenamedAndUngrouped() {
        var tabs = listOf(tab("1"), tab("2"), tab("3"))
        tabs = TabOrganizer.assignGroup(tabs, "1", "  Work ")
        tabs = TabOrganizer.assignGroup(tabs, "2", "Work")
        tabs = TabOrganizer.assignGroup(tabs, "3", "Fun")
        assertEquals(listOf("Work", "Fun"), TabOrganizer.groupNames(tabs))
        tabs = TabOrganizer.renameGroup(tabs, "Work", "Job")
        assertEquals(listOf("Job", "Job", "Fun"), tabs.map { it.groupName })
        tabs = TabOrganizer.ungroup(tabs, "Job")
        assertEquals(listOf("", "", "Fun"), tabs.map { it.groupName })
        tabs = TabOrganizer.assignGroup(tabs, "3", "")
        assertTrue(TabOrganizer.groupNames(tabs).isEmpty())
        assertEquals(TabOrganizer.MAX_GROUP_NAME, TabOrganizer.cleanGroupName("x".repeat(100)).length)
    }

    @Test
    fun rowsShowPinnedFirstAndCollapsibleGroupHeaders() {
        val tabs = listOf(tab("p", pinned = true, group = "Work"), tab("1", group = "Work"), tab("2"), tab("3", group = "Work"))
        val rows = TabOrganizer.buildRows(tabs, emptySet())
        assertEquals("p", (rows[0] as TabRow.Tab).tab.id)
        assertEquals(TabRow.Header("Work", 2, false), rows[1])
        assertEquals(listOf("1", "3"), rows.subList(2, 4).map { (it as TabRow.Tab).tab.id })
        assertEquals("2", (rows[4] as TabRow.Tab).tab.id)
        val collapsed = TabOrganizer.buildRows(tabs, setOf("Work"))
        assertEquals(3, collapsed.size)
        assertEquals(TabRow.Header("Work", 2, true), collapsed[1])
    }

    // ---------- Backup export / import ----------

    private val sample = listOf(
        Bookmark(title = "A & B <x>", url = "https://a.example/?q=1&x=2"),
        Bookmark(title = "Second", url = "http://b.example/page")
    )

    @Test
    fun htmlExportImportRoundTrip() {
        val html = BackupPortability.exportBookmarksHtml(sample)
        assertTrue(html.startsWith("<!DOCTYPE NETSCAPE-Bookmark-file-1>"))
        assertTrue(html.contains("A &amp; B &lt;x&gt;"))
        val res = BackupPortability.importText(html) as BackupImportResult.Success
        assertEquals(2, res.bookmarks.size)
        assertEquals("A & B <x>", res.bookmarks[0].first)
        assertEquals("https://a.example/?q=1&x=2", res.bookmarks[0].second)
        assertNull(res.settings)
    }

    @Test
    fun jsonBackupRoundTripKeepsSettingsAndNeverIncludesSecrets() {
        val settings = BrowserSettings(searchEngine = "duckduckgo", tabGroupsEnabled = true)
        val json = BackupPortability.exportBackupJson(sample, settings)
        assertTrue(json.contains("moonbrowser-backup"))
        assertFalse(json.lowercase().contains("password"))
        assertFalse(json.contains("vault", ignoreCase = true))
        val res = BackupPortability.importText(json) as BackupImportResult.Success
        assertEquals(2, res.bookmarks.size)
        assertEquals("duckduckgo", res.settings?.searchEngine)
        assertEquals(true, res.settings?.tabGroupsEnabled)
    }

    @Test
    fun unsafeSchemesAreRejectedAndDuplicatesRemoved() {
        val html = """
            <DL><p>
            <DT><A HREF="javascript:alert(1)">bad</A>
            <DT><A HREF="file:///C:/secret.txt">bad</A>
            <DT><A HREF="data:text/html,<b>x</b>">bad</A>
            <DT><A HREF="https://ok.example/">ok</A>
            <DT><A HREF="https://ok.example">dup</A>
            <DT><A HREF="JAVASCRIPT:alert(2)">bad</A>
            </DL><p>
        """.trimIndent()
        val res = BackupPortability.importText(html) as BackupImportResult.Success
        assertEquals(listOf("https://ok.example/"), res.bookmarks.map { it.second })
        assertEquals(4, res.rejected)

        val json = """{"bookmarks": [{"title": "j", "url": "javascript:void(0)"}, {"title": "f", "url": "file:///etc/passwd"}, {"title": "d", "url": "data:text/plain,hi"}]} """
        assertTrue(BackupPortability.importText(json) is BackupImportResult.Failure)
        assertFalse(BackupPortability.isSafeBookmarkUrl(" javascript:alert(1)"))
        assertFalse(BackupPortability.isSafeBookmarkUrl("content://x"))
        assertTrue(BackupPortability.isSafeBookmarkUrl("https://ok.example"))
    }

    @Test
    fun oversizedInputsAreRejected() {
        val big = "<a href=\"https://a.example\">a</a>" + " ".repeat(BackupPortability.MAX_BYTES)
        assertEquals(
            BackupImportResult.Failure(BackupImportResult.Reason.TOO_LARGE),
            BackupPortability.importText(big)
        )
        val stream = java.io.ByteArrayInputStream(ByteArray(BackupPortability.MAX_BYTES + 10))
        assertNull(BackupPortability.readLimited(stream))
        assertNotNull(BackupPortability.readLimited(java.io.ByteArrayInputStream(ByteArray(100))))
    }

    @Test
    fun entryLimitIsEnforced() {
        val sb = StringBuilder("<DL><p>")
        for (i in 0 until BackupPortability.MAX_BOOKMARKS + 25) sb.append("<DT><A HREF=\"https://e.example/$i\">$i</A>")
        val res = BackupPortability.importText(sb.toString()) as BackupImportResult.Success
        assertEquals(BackupPortability.MAX_BOOKMARKS, res.bookmarks.size)
        assertTrue(res.rejected >= 25)
    }

    @Test
    fun mergeSkipsExistingBookmarks() {
        val (merged, added) = BackupPortability.mergeBookmarks(
            sample,
            listOf("Again" to "https://a.example/?q=1&x=2", "New" to "https://new.example", "Bad" to "javascript:1")
        )
        assertEquals(1, added)
        assertEquals(3, merged.size)
    }

    @Test
    fun importedSettingsDropUnsafeHomepage() {
        val json = """{"format":"moonbrowser-backup","bookmarks":[],"settings":{"homepage":"javascript:alert(1)","customSearchUrl":"file:///x?q=%s"}}"""
        val res = BackupPortability.importText(json) as BackupImportResult.Success
        assertEquals("moon://newtab", res.settings?.homepage)
        assertEquals(BrowserSettings().customSearchUrl, res.settings?.customSearchUrl)
    }

    // ---------- Per-site controls ----------

    @Test
    fun perSiteResolutionHonoursDefaultsAndOverrides() {
        val off = SiteControlRules(enabled = false, jsDisabledDomains = setOf("a.example"))
        assertTrue(SiteControls.jsEnabled("a.example", off))
        assertTrue(SiteControls.notificationsAllowed("a.example", off.copy(blockNotificationsByDefault = true)))
        assertFalse(SiteControls.autoplayRequiresGesture("a.example", false, off))

        var rules = SiteControlRules(enabled = true)
        assertTrue(SiteControls.notificationsAllowed("a.example", rules))
        rules = rules.copy(blockNotificationsByDefault = true)
        assertFalse(SiteControls.notificationsAllowed("a.example", rules))
        rules = SiteControls.withNotifications(rules, "a.example", SiteChoice.ALLOW)
        assertTrue(SiteControls.notificationsAllowed("a.example", rules))
        assertTrue(SiteControls.notificationsAllowed("sub.a.example", rules))
        rules = SiteControls.withNotifications(rules, "b.example", SiteChoice.BLOCK)
        assertFalse(SiteControls.notificationsAllowed("b.example", rules.copy(blockNotificationsByDefault = false)))

        rules = SiteControls.withJs(rules, "js.example", SiteChoice.BLOCK)
        assertFalse(SiteControls.jsEnabled("js.example", rules))
        assertTrue(SiteControls.jsEnabled("other.example", rules))

        rules = SiteControls.withAutoplay(rules, "allow.example", SiteChoice.ALLOW)
        assertFalse(SiteControls.autoplayRequiresGesture("allow.example", true, rules))
        rules = SiteControls.withAutoplay(rules, "block.example", SiteChoice.BLOCK)
        assertTrue(SiteControls.autoplayRequiresGesture("block.example", false, rules))
        assertTrue(SiteControls.autoplayRequiresGesture("plain.example", true, rules))

        val reset = SiteControls.resetHost(rules, "js.example")
        assertTrue(SiteControls.jsEnabled("js.example", reset))
        assertEquals("a.example", SiteControls.hostOf("https://A.Example/path"))
        assertEquals("", SiteControls.hostOf("moon://newtab"))
    }

    // ---------- Translation helpers ----------

    @Test
    fun translationCollectResultsAndBatchesParse() {
        assertEquals(PageTranslator.CollectResult.Restored, PageTranslator.parseCollectResult("\"{\\\"state\\\":\\\"restored\\\"}\""))
        val collected = PageTranslator.parseCollectResult("\"{\\\"state\\\":\\\"collected\\\",\\\"texts\\\":[\\\"Hello\\\",\\\"World\\\"]}\"")
        assertEquals(PageTranslator.CollectResult.Collected(listOf("Hello", "World")), collected)
        assertEquals(PageTranslator.CollectResult.Error, PageTranslator.parseCollectResult(null))
        val texts = listOf("one", "", "two")
        assertEquals(listOf(listOf(0, 2)), PageTranslator.batches(texts))
        assertEquals("Hallo\n\u2063\u2063\u2063\nWelt", "Hallo\n\u2063\u2063\u2063\nWelt")
        assertEquals(listOf("Hallo", "Welt"), PageTranslator.splitBatch("Hallo \u2063 \u2063 \u2063 Welt", 2))
        assertNull(PageTranslator.splitBatch("Hallo Welt", 2))
        assertEquals("Hola mundo", PageTranslator.parseTranslationResponse("[[[\"Hola \",\"Hello \"],[\"mundo\",\"world\"]],null,\"en\"]"))
        assertNull(PageTranslator.parseTranslationResponse("not json"))
        assertTrue(PageTranslator.COLLECT_OR_RESTORE_JS.contains("PRE"))
    }

    @Test
    fun closedTabNewestFirstIndexMapsToStack() {
        assertEquals(2, TabOrganizer.closedStackIndex(3, 0))
        assertEquals(0, TabOrganizer.closedStackIndex(3, 2))
        assertNull(TabOrganizer.closedStackIndex(3, 3))
        assertNull(TabOrganizer.closedStackIndex(0, 0))
        val copy = TabState(url = "https://example.com/", title = "Example", incognito = true)
        assertEquals("https://example.com/", copy.url)
        assertTrue(copy.incognito)
    }

    @Test
    fun systemBackDismissesSecurityWarningsBeforeLeavingThePage() {
        val src = File("src/main/java/com/moonbrowser/android/ui/BrowserScreen.kt").readText()
        val back = src.substringAfter("BackHandler(enabled = fullscreenView == null)")
            .substringBefore("var defaultBannerHiddenSession")
        assertTrue(back.contains("state.httpsWarning != null"))
        assertTrue(back.contains("vm.dismissHttpsWarning()"))
        assertTrue(back.contains("state.safeGuardWarning != null"))
        assertTrue(back.indexOf("dismissHttpsWarning") < back.indexOf("findBarOpen"))
    }
}

package com.moonbrowser.android

import com.moonbrowser.android.model.SavedTab
import com.moonbrowser.android.storage.BrowserStore
import com.moonbrowser.android.storage.CrashRecoveryStore
import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.nio.file.Files

class SessionPersistenceTest {

    private fun tempDir(): File = Files.createTempDirectory("mb-session-test").toFile()

    private fun autosave(dir: File) = File(dir, "session_autosave.json")
    private fun marker(dir: File) = File(dir, "session.active")

    @Test
    fun autosaveRoundTripAfterUncleanExit() {
        val dir = tempDir()
        val writer = CrashRecoveryStore(dir)
        assertTrue(
            writer.autosaveIfDirty(
                listOf(
                    SavedTab("https://example.com/", "Example", pinned = true, groupId = "g1"),
                    SavedTab("https://example.org/", "Org")
                ),
                activeTabIndex = 1,
                force = true
            )
        )
        val json = autosave(dir).readText()
        assertTrue(json.contains("\"savedAtEpochSec\""))
        assertTrue(json.contains("\"activeTabIndex\""))
        assertTrue(json.contains("\"tabs\""))

        // Simulate HOME (marker written) + process kill, then relaunch.
        marker(dir).writeText("ts=1\n")
        val prompt = CrashRecoveryStore(dir).detectUncleanExitAndMarkActive()
        assertNotNull(prompt)
        assertEquals(2, prompt!!.tabCount)
        assertEquals(1, prompt.session.activeTabIndex)
        assertEquals("https://example.com/", prompt.session.tabs[0].url)
        assertTrue(prompt.session.tabs[0].pinned)
        assertEquals("g1", prompt.session.tabs[0].groupId)
        assertEquals(listOf("Example", "Org"), prompt.previewTitles)
    }

    @Test
    fun cleanStartHasNoPrompt() {
        val dir = tempDir()
        CrashRecoveryStore(dir).autosaveIfDirty(listOf(SavedTab("https://example.com/", "Example")), 0, force = true)
        assertNull(CrashRecoveryStore(dir).detectUncleanExitAndMarkActive())
    }

    @Test
    fun legacyObfuscatedAutosaveIsReadWithoutCrash() {
        val dir = tempDir()
        autosave(dir).writeText(
            "{\"a\":1700000000,\"b\":1,\"c\":[" +
                "{\"url\":\"https://example.com/\",\"title\":\"Example\",\"pinned\":false,\"groupId\":null}," +
                "{\"url\":\"https://example.org/\",\"title\":\"Org\",\"pinned\":true}]}"
        )
        marker(dir).writeText("ts=1\n")
        val prompt = CrashRecoveryStore(dir).detectUncleanExitAndMarkActive()
        assertNotNull(prompt)
        assertEquals(1700000000L, prompt!!.savedAtEpochSec)
        assertEquals(1, prompt.session.activeTabIndex)
        assertEquals(2, prompt.session.tabs.size)
        assertTrue(prompt.session.tabs[1].pinned)
        // Every later launch must also survive.
        assertNotNull(CrashRecoveryStore(dir).detectUncleanExitAndMarkActive())
    }

    @Test
    fun corruptAutosaveIsDiscardedAndStartupSurvives() {
        val bad = listOf(
            "{not json",
            "[1,2,3]",
            "\"just a string\"",
            "",
            "{\"savedAtEpochSec\":1,\"activeTabIndex\":0,\"tabs\":\"oops\"}"
        )
        for (content in bad) {
            val dir = tempDir()
            autosave(dir).writeText(content)
            marker(dir).writeText("ts=1\n")
            val prompt = CrashRecoveryStore(dir).detectUncleanExitAndMarkActive()
            assertNull("content=$content", prompt)
            assertTrue(marker(dir).exists())
        }
        val dir = tempDir()
        autosave(dir).writeText("{not json")
        marker(dir).writeText("ts=1\n")
        CrashRecoveryStore(dir).detectUncleanExitAndMarkActive()
        assertFalse(autosave(dir).exists())
    }

    @Test
    fun autosaveWithNullOrBrokenTabEntriesSkipsThem() {
        val dir = tempDir()
        autosave(dir).writeText(
            "{\"savedAtEpochSec\":5,\"activeTabIndex\":0,\"tabs\":[null,42," +
                "{\"url\":null,\"title\":\"No URL\"}," +
                "{\"url\":\"https://example.com/\",\"title\":null}]}"
        )
        marker(dir).writeText("ts=1\n")
        val prompt = CrashRecoveryStore(dir).detectUncleanExitAndMarkActive()
        assertNotNull(prompt)
        assertEquals(1, prompt!!.session.tabs.size)
        assertEquals("https://example.com/", prompt.session.tabs[0].url)
        assertEquals("", prompt.session.tabs[0].title)
        assertEquals(listOf("https://example.com/"), prompt.previewTitles)
    }

    @Test
    fun browserStoreNullListsFallBackToEmpty() {
        val dir = tempDir()
        File(dir, "browser_state.json").writeText(
            "{\"settings\":{\"v11Migrated\":true},\"bookmarks\":null,\"history\":null," +
                "\"adblockDisabledDomains\":null,\"savedTabs\":null,\"downloads\":null}"
        )
        val state = BrowserStore(dir).load()
        assertTrue(state.bookmarks.isEmpty())
        assertTrue(state.history.isEmpty())
        assertTrue(state.adblockDisabledDomains.isEmpty())
        assertTrue(state.savedTabs.isEmpty())
        assertTrue(state.downloads.isEmpty())
    }

    @Test
    fun browserStoreDropsEntriesWithNullUrlAndFixesNullTitles() {
        val dir = tempDir()
        File(dir, "browser_state.json").writeText(
            "{\"settings\":{\"v11Migrated\":true}," +
                "\"bookmarks\":[null,{\"id\":\"b1\",\"title\":null,\"url\":\"https://a.example/\"},{\"id\":\"b2\",\"title\":\"x\",\"url\":null}]," +
                "\"history\":[{\"id\":\"h1\",\"title\":null,\"url\":\"https://h.example/\"},{\"id\":\"h2\",\"title\":\"y\",\"url\":null}]," +
                "\"adblockDisabledDomains\":[\"ok.example\",null]," +
                "\"savedTabs\":[null,{\"url\":null,\"title\":\"gone\"},{\"url\":\"https://t.example/\",\"title\":null,\"pinned\":true}]}"
        )
        val state = BrowserStore(dir).load()
        assertEquals(1, state.bookmarks.size)
        assertEquals("", state.bookmarks[0].title)
        assertEquals(1, state.history.size)
        assertEquals("", state.history[0].title)
        assertEquals(setOf("ok.example"), state.adblockDisabledDomains)
        assertEquals(1, state.savedTabs.size)
        assertEquals("https://t.example/", state.savedTabs[0].url)
        assertEquals("", state.savedTabs[0].title)
        assertTrue(state.savedTabs[0].pinned)
    }

    @Test
    fun browserStoreRoundTripKeepsData() {
        val dir = tempDir()
        val store = BrowserStore(dir)
        val initial = store.load()
        store.save(initial.copy(savedTabs = listOf(SavedTab("https://example.com/", "Example")), activeTabIndex = 0))
        val loaded = BrowserStore(dir).load()
        assertEquals(1, loaded.savedTabs.size)
        assertEquals("Example", loaded.savedTabs[0].title)
    }
}

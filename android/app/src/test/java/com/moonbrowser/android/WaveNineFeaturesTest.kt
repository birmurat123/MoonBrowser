package com.moonbrowser.android

import com.moonbrowser.android.model.TabState
import com.moonbrowser.android.storage.DataImporter
import com.moonbrowser.android.ui.TabOrganizer
import com.moonbrowser.android.web.TabWebViewPool
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WaveNineFeaturesTest {

    @Test
    fun closeOthersAndCloseToTheRightKeepPinnedTabs() {
        val tabs = listOf(
            TabState(id = "pin", url = "https://pin.example/", title = "Pin", pinned = true),
            TabState(id = "a", url = "https://a.example/", title = "A"),
            TabState(id = "b", url = "https://b.example/", title = "B"),
            TabState(id = "c", url = "https://c.example/", title = "C")
        )
        assertEquals(listOf("a", "c"), TabOrganizer.idsToClose(tabs, "b", others = true))
        assertEquals(listOf("b", "c"), TabOrganizer.idsToClose(tabs, "a", others = false))
        assertTrue(TabOrganizer.idsToClose(tabs, "missing", others = true).isEmpty())
    }

    @Test
    fun failedDownloadsCanRetryOnlyHttpUrls() {
        assertTrue(TabOrganizer.canRetryDownload("failed", "https://files.example/a.pdf"))
        assertTrue(TabOrganizer.canRetryDownload("cancelled", "http://files.example/a.pdf"))
        assertFalse(TabOrganizer.canRetryDownload("completed", "https://files.example/a.pdf"))
        assertFalse(TabOrganizer.canRetryDownload("failed", "javascript:alert(1)"))
        assertEquals("_CLOCK$", TabWebViewPool.sanitizeDownloadFilename("CLOCK$"))
        assertEquals("_com1.log", TabWebViewPool.sanitizeDownloadFilename("com1.log"))
    }

    @Test
    fun waveTenStringsExistInEnglishAndTurkish() {
        val root = java.io.File("src/main/res")
        val keys = listOf("tab_close_others", "tab_close_right", "download_retry", "download_retrying", "download_retry_failed")
        for (dir in listOf("values", "values-tr", "values-de", "values-ja")) {
            val text = java.io.File(root, "$dir/strings.xml").readText()
            for (key in keys) {
                assertTrue("$dir missing $key", text.contains("name=\"$key\""))
            }
        }
        val tr = java.io.File(root, "values-tr/strings.xml").readText()
        assertTrue(tr.contains("Diğer sekmeleri kapat"))
        assertFalse(tr.contains(">Close other tabs<"))
    }

    @Test
    fun bookmarkHtmlDecodeDoesNotTurnEscapedLtIntoATag() {
        assertEquals("A &lt; B", DataImporter.decodeHtml("A &amp;lt; B"))
        assertEquals("https://example.com/?a=1&b=2", DataImporter.decodeHtml("https://example.com/?a=1&amp;b=2"))
    }
}

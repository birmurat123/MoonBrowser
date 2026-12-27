package com.moonbrowser.android

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WaveTwelveFeaturesTest {
    @Test
    fun tabSwitcherAndDownloadStringsExistInEveryLocale() {
        val root = java.io.File("src/main/res")
        val keys = listOf(
            "tabs_title",
            "tabs_sleep",
            "tabs_private",
            "tabs_new",
            "tabs_search",
            "downloads_title",
            "downloads_empty",
            "downloads_folder",
            "downloads_clear_completed",
            "downloads_open",
            "downloads_cancel",
            "tabs_memory",
            "tabs_sleeping",
            "tabs_cluster",
            "downloads_items",
            "downloads_progress",
            "downloads_completed",
            "downloads_missing",
            "downloads_failed",
            "downloads_cancelled",
            "settings_search",
            "settings_clear_search",
            "settings_no_match"
        )
        val dirs = listOf(
            "values", "values-tr", "values-es", "values-ja", "values-zh-rCN",
            "values-hi", "values-de", "values-fr", "values-pt", "values-ru",
            "values-ko", "values-it"
        )
        for (dir in dirs) {
            val text = java.io.File(root, "$dir/strings.xml").readText()
            for (key in keys) {
                assertTrue("$dir missing $key", text.contains("name=\"$key\""))
            }
        }
        val tr = java.io.File(root, "values-tr/strings.xml").readText()
        assertTrue(tr.contains("İndirmeler"))
        assertFalse(tr.contains(">Downloads<"))
    }
}

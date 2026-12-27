package com.moonbrowser.android

import com.moonbrowser.android.ui.TabOrganizer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WaveElevenFeaturesTest {

    @Test
    fun bookmarkAndHistoryFiltersMatchTitleUrlAndFolder() {
        assertTrue(TabOrganizer.libraryMatches("Moon docs", "https://docs.example/moon", "Work", "work"))
        assertTrue(TabOrganizer.libraryMatches("News", "https://news.example/", "", "NEWS"))
        assertFalse(TabOrganizer.libraryMatches("News", "https://news.example/", "", "moon"))
        assertTrue(TabOrganizer.libraryMatches(null, "https://news.example/", null, ""))
        assertEquals(
            listOf("https://docs.example/moon"),
            TabOrganizer.filterLibrary(
                listOf(
                    Triple("Moon docs", "https://docs.example/moon", "Work"),
                    Triple("News", "https://news.example/", "")
                ),
                "docs"
            )
        )
    }

    @Test
    fun waveElevenStringsExistInEveryLocale() {
        val root = java.io.File("src/main/res")
        val keys = listOf(
            "bookmarks_title",
            "bookmarks_empty",
            "bookmarks_search",
            "bookmarks_no_match",
            "history_title",
            "history_empty",
            "history_search",
            "history_no_match",
            "history_clear",
            "open_in_new_tab",
            "tabs_no_match"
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
        assertTrue(tr.contains("Yer imleri"))
        assertFalse(tr.contains(">Bookmarks<"))
    }
}

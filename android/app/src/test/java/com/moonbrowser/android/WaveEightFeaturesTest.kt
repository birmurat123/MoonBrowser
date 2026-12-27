package com.moonbrowser.android

import com.moonbrowser.android.web.OmniboxSuggest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class WaveEightFeaturesTest {


    @Test
    fun omniboxRanksPrefixBookmarkAheadOfLaterHistoryAndDedupesUrls() {
        val hits = OmniboxSuggest.rank(
            query = "moon",
            tabs = listOf(Triple("t1", "Moon docs", "https://docs.example/moon")),
            bookmarks = listOf("Moon home" to "https://moon.example/"),
            history = listOf(
                "Other" to "https://moon.example/",
                "Late moon note" to "https://notes.example/late"
            )
        )
        assertEquals("tab", hits.first().kind)
        assertEquals("t1", hits.first().tabId)
        assertEquals(1, hits.count { it.url == "https://moon.example/" })
        assertTrue(hits.any { it.kind == "bookmark" && it.url == "https://moon.example/" })
    }

    @Test
    fun omniboxHidesHistoryWhenAskedAndIgnoresBlankQueries() {
        assertTrue(OmniboxSuggest.rank("  ", emptyList(), emptyList(), listOf("A" to "https://a.example")).isEmpty())
        val hits = OmniboxSuggest.rank(
            query = "news",
            tabs = emptyList(),
            bookmarks = emptyList(),
            history = listOf("News" to "https://news.example"),
            includeHistory = false
        )
        assertTrue(hits.isEmpty())
        assertEquals(80, OmniboxSuggest.score("ex", "Example", "https://other.example"))
        assertEquals(0, OmniboxSuggest.score("zzz", "Example", "https://other.example"))
    }
}

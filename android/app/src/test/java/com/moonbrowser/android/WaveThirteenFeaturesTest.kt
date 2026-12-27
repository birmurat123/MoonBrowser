package com.moonbrowser.android

import com.moonbrowser.android.web.ReaderMode
import org.junit.Assert.assertTrue
import org.junit.Test

class WaveThirteenFeaturesTest {
    @Test
    fun readerOverlaySupportsEscapeFontsAndCleanerExtraction() {
        val js = ReaderMode.buildToggleJs("light", 18)
        assertTrue(js.contains("Escape"))
        assertTrue(js.contains("Serif"))
        assertTrue(js.contains("Sans"))
        assertTrue(js.contains("Loose"))
        assertTrue(js.contains("nav, header, footer, aside"))
    }

    @Test
    fun vaultGhostAndProfileStringsExistInEveryLocale() {
        val root = java.io.File("src/main/res")
        val keys = listOf(
            "vault_title",
            "vault_search",
            "vault_empty",
            "vault_no_match",
            "vault_copied",
            "vault_delete_confirm",
            "ghost_retry",
            "ghost_fail_closed",
            "profile_delete_confirm"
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
    }
}

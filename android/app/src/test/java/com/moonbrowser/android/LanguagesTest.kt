package com.moonbrowser.android

import com.moonbrowser.android.model.SupportedLanguages
import org.junit.Assert.*
import org.junit.Test

class LanguagesTest {
    private val expected = listOf("en", "tr", "es", "ja", "zh", "hi", "de", "fr", "pt", "ru", "ko", "it")

    @Test
    fun allTwelveLanguagesAreSupported() {
        assertEquals(expected, SupportedLanguages.CODES)
        for (code in expected) {
            assertTrue(code, SupportedLanguages.isSupported(code))
            assertEquals(code, SupportedLanguages.sanitize(code))
        }
    }

    @Test
    fun labelsUseNativeNames() {
        val labels = SupportedLanguages.ALL.toMap()
        assertEquals("Español (Spanish)", labels["es"])
        assertEquals("日本語 (Japanese)", labels["ja"])
        assertEquals("简体中文 (Chinese)", labels["zh"])
        assertEquals("हिन्दी (Hindi)", labels["hi"])
        assertEquals(12, labels.size)
    }

    @Test
    fun invalidOrMaliciousCodesFallBackToEnglish() {
        for (bad in listOf(null, "", "zz", "EN", "ja-JP", "zh-CN", " es", "../tr", "en';alert(1);//", "<script>", "de\n", "ko%00")) {
            assertEquals(bad.toString(), "en", SupportedLanguages.sanitize(bad))
            assertFalse(bad.toString(), SupportedLanguages.isSupported(bad))
        }
    }

    @Test
    fun translateTargetMapsChineseAndSanitizes() {
        assertEquals("zh-CN", SupportedLanguages.translateTarget("zh"))
        assertEquals("ja", SupportedLanguages.translateTarget("ja"))
        assertEquals("hi", SupportedLanguages.translateTarget("hi"))
        assertEquals("en", SupportedLanguages.translateTarget("x&u=https://evil.example"))
    }
}

package com.moonbrowser.android.model

/** The 12 supported languages (interface + page translation), labelled with native names. */
object SupportedLanguages {
    val ALL: List<Pair<String, String>> = listOf(
        "en" to "English",
        "tr" to "Türkçe (Turkish)",
        "es" to "Español (Spanish)",
        "ja" to "日本語 (Japanese)",
        "zh" to "简体中文 (Chinese)",
        "hi" to "हिन्दी (Hindi)",
        "de" to "Deutsch (German)",
        "fr" to "Français (French)",
        "pt" to "Português (Portuguese)",
        "ru" to "Русский (Russian)",
        "ko" to "한국어 (Korean)",
        "it" to "Italiano (Italian)",
    )

    val CODES: List<String> = ALL.map { it.first }

    fun isSupported(code: String?): Boolean = code != null && code in CODES

    /** Exact allowlist match, otherwise "en". */
    fun sanitize(code: String?): String = if (isSupported(code)) code!! else "en"

    /** Target code for the online page translator (Simplified Chinese is "zh-CN" there). */
    fun translateTarget(code: String?): String = when (val c = sanitize(code)) {
        "zh" -> "zh-CN"
        else -> c
    }
}

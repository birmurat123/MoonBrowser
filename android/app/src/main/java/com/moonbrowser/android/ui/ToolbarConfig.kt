package com.moonbrowser.android.ui

/** Configurable action buttons for the opt-in one-handed bottom toolbar. */
object ToolbarConfig {
    const val BACK = "back"
    const val FORWARD = "forward"
    const val RELOAD = "reload"
    const val HOME = "home"
    const val NEW_TAB = "new_tab"
    const val TABS = "tabs"
    const val SHARE = "share"
    const val BOOKMARKS = "bookmarks"
    const val FIND = "find"
    const val READER = "reader"
    const val FORCE_DARK = "force_dark"
    const val SETTINGS = "settings"
    /** Wave 2: only offered while one-tap translation is ON. */
    const val TRANSLATE = "translate"

    /** Every button a user can place on the toolbar, in display order. */
    val ALL: List<String> = listOf(
        BACK, FORWARD, RELOAD, HOME, NEW_TAB, TABS, SHARE, BOOKMARKS, FIND, READER, FORCE_DARK, TRANSLATE, SETTINGS
    )

    val DEFAULT: List<String> = listOf(BACK, FORWARD, RELOAD, HOME, TABS, SETTINGS)

    /**
     * Drops unknown / duplicate ids and restores display order. Null (missing or null JSON)
     * falls back to defaults; an explicit empty list is respected (address bar only).
     */
    @Suppress("UNCHECKED_CAST")
    fun sanitize(list: List<String>?): List<String> {
        val raw = (list as List<Any?>?) ?: return DEFAULT
        val set = raw.filterIsInstance<String>().map { it.trim().lowercase() }.filter { it in ALL }.toSet()
        return ALL.filter { it in set }
    }
}

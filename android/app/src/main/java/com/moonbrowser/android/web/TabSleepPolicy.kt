package com.moonbrowser.android.web

import com.moonbrowser.android.model.TabState

/** Auto-sleep rules shared by the background timer. Pinned tabs stay awake, matching desktop. */
object TabSleepPolicy {
    fun shouldAutoSleep(tab: TabState, activeTabId: String, cutoffMs: Long): Boolean {
        if (tab.sleeping || tab.pinned) return false
        if (tab.id == activeTabId) return false
        if (tab.url == "moon://newtab") return false
        return tab.lastActiveMs <= cutoffMs
    }
}

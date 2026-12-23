package com.moonbrowser.android.web

/**
 * Pure state machine for Private/Ghost cookie fallback on WebViews without multi-profile support.
 * Tracks whether a fallback private session is active so the shared cookie store can be snapshotted
 * before the first private tab and wiped + restored after the last one closes.
 */
class FallbackPrivateCookieState {
    var dirty: Boolean = false
        private set
    private val openPrivate = HashSet<String>()

    val openPrivateCount: Int get() = openPrivate.size

    /** Returns true when the caller must snapshot normal cookies (first fallback private tab). */
    fun onPrivateOpened(tabId: String): Boolean {
        val snapshot = openPrivate.isEmpty() && !dirty
        openPrivate.add(tabId)
        dirty = true
        return snapshot
    }

    /** Returns true when the caller must wipe all cookies and restore the snapshot. */
    fun onTabClosed(tabId: String): Boolean {
        openPrivate.remove(tabId)
        if (dirty && openPrivate.isEmpty()) {
            dirty = false
            return true
        }
        return false
    }
}

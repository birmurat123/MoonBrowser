package com.moonbrowser.android.ui

import com.moonbrowser.android.model.TabState

/** A rendered row of the organized tab switcher: either a group header or a tab. */
sealed class TabRow {
    data class Header(val groupName: String, val count: Int, val collapsed: Boolean) : TabRow()
    data class Tab(val tab: TabState) : TabRow()
}

/**
 * Pure tab-organization rules for the opt-in "Tab groups & pinned tabs" feature.
 * Nothing here runs while the feature is OFF.
 */
object TabOrganizer {
    const val MAX_GROUP_NAME = 40

    /** Trims, strips control characters and caps length. Blank -> "" (no group). */
    @Suppress("SENSELESS_COMPARISON")
    fun cleanGroupName(name: String?): String {
        if (name == null) return ""
        return name.filterNot { it.isISOControl() }.trim().take(MAX_GROUP_NAME).trim()
    }

    /** Pinned tabs first, original relative order preserved (stable). */
    fun pinnedFirst(tabs: List<TabState>): List<TabState> =
        tabs.filter { it.pinned } + tabs.filterNot { it.pinned }

    fun setPinned(tabs: List<TabState>, tabId: String, pinned: Boolean): List<TabState> =
        pinnedFirst(tabs.map { if (it.id == tabId) it.copy(pinned = pinned) else it })

    /** Pinned tabs cannot be closed while the feature is ON (protects against accidental close). */
    fun canClose(tab: TabState?, featureEnabled: Boolean): Boolean =
        !(featureEnabled && tab != null && tab.pinned)

    /** Maps a newest-first UI index onto the closed-tab stack (oldest at 0). */
    fun idsToClose(tabs: List<TabState>, anchorId: String, others: Boolean): List<String> {
        val anchor = tabs.indexOfFirst { it.id == anchorId }
        if (anchor < 0) return emptyList()
        return tabs.mapIndexedNotNull { idx, tab ->
            if (tab.id == anchorId || tab.pinned) null
            else if (others || idx > anchor) tab.id
            else null
        }
    }

    fun canRetryDownload(status: String, url: String): Boolean {
        if (status != "failed" && status != "cancelled" && status != "missing") return false
        val u = url.trim()
        return (u.startsWith("http://") || u.startsWith("https://")) && u.none { it.isISOControl() }
    }

    fun closedStackIndex(stackSize: Int, indexFromNewest: Int): Int? {
        if (stackSize <= 0 || indexFromNewest < 0 || indexFromNewest >= stackSize) return null
        return stackSize - 1 - indexFromNewest
    }

    /**
     * Moves [tabId] by [delta] positions (-1 = up, +1 = down) within its own pin partition,
     * so pinned tabs always stay above unpinned ones. No-op at the edges.
     */
    fun move(tabs: List<TabState>, tabId: String, delta: Int): List<TabState> {
        if (delta == 0) return tabs
        val ordered = pinnedFirst(tabs).toMutableList()
        val from = ordered.indexOfFirst { it.id == tabId }
        if (from < 0) return tabs
        val pinned = ordered[from].pinned
        val to = from + delta
        if (to < 0 || to > ordered.lastIndex || ordered[to].pinned != pinned) return ordered
        val item = ordered.removeAt(from)
        ordered.add(to, item)
        return ordered
    }

    /** Moves [tabId] to the position of [targetId] if both share the same pin state. */
    fun moveTo(tabs: List<TabState>, tabId: String, targetId: String): List<TabState> {
        val ordered = pinnedFirst(tabs).toMutableList()
        val from = ordered.indexOfFirst { it.id == tabId }
        val to = ordered.indexOfFirst { it.id == targetId }
        if (from < 0 || to < 0 || from == to || ordered[from].pinned != ordered[to].pinned) return ordered
        val item = ordered.removeAt(from)
        ordered.add(to, item)
        return ordered
    }

    fun assignGroup(tabs: List<TabState>, tabId: String, groupName: String?): List<TabState> {
        val clean = cleanGroupName(groupName)
        return tabs.map { if (it.id == tabId) it.copy(groupName = clean) else it }
    }

    /** Renames [oldName] everywhere; renaming onto an existing name merges the two groups. */
    fun renameGroup(tabs: List<TabState>, oldName: String, newName: String?): List<TabState> {
        val from = cleanGroupName(oldName)
        val to = cleanGroupName(newName)
        if (from.isEmpty() || to.isEmpty()) return tabs
        return tabs.map { if (cleanGroupName(it.groupName) == from) it.copy(groupName = to) else it }
    }

    /** Removes the group label from all its tabs (tabs themselves are kept). */
    fun ungroup(tabs: List<TabState>, groupName: String): List<TabState> {
        val from = cleanGroupName(groupName)
        if (from.isEmpty()) return tabs
        return tabs.map { if (cleanGroupName(it.groupName) == from) it.copy(groupName = "") else it }
    }

    fun groupNames(tabs: List<TabState>): List<String> =
        tabs.map { cleanGroupName(it.groupName) }.filter { it.isNotEmpty() }.distinct()

    /**
     * Builds switcher rows: pinned tabs first (never grouped away), then unpinned tabs with a
     * collapsible header before each named group. Ungrouped tabs keep their relative order.
     */
    fun buildRows(tabs: List<TabState>, collapsed: Set<String>, query: String = ""): List<TabRow> {
        val q = query.trim()
        val visible = pinnedFirst(tabs).filter {
            q.isEmpty() || it.title.contains(q, true) || it.url.contains(q, true) ||
                cleanGroupName(it.groupName).contains(q, true)
        }
        val rows = ArrayList<TabRow>()
        visible.filter { it.pinned }.forEach { rows.add(TabRow.Tab(it)) }
        val unpinned = visible.filterNot { it.pinned }
        val emitted = HashSet<String>()
        for (tab in unpinned) {
            val g = cleanGroupName(tab.groupName)
            if (g.isEmpty()) {
                rows.add(TabRow.Tab(tab))
                continue
            }
            if (!emitted.add(g)) continue
            val members = unpinned.filter { cleanGroupName(it.groupName) == g }
            val isCollapsed = g in collapsed && q.isEmpty()
            rows.add(TabRow.Header(g, members.size, isCollapsed))
            if (!isCollapsed) members.forEach { rows.add(TabRow.Tab(it)) }
        }
        return rows
    }

    fun libraryMatches(title: String?, url: String?, folder: String?, query: String): Boolean {
        val q = query.trim()
        if (q.isEmpty()) return true
        return (title ?: "").contains(q, true) ||
            (url ?: "").contains(q, true) ||
            (folder ?: "").contains(q, true)
    }

    fun filterLibrary(rows: List<Triple<String, String, String>>, query: String): List<String> =
        rows.filter { libraryMatches(it.first, it.second, it.third, query) }.map { it.second }
}

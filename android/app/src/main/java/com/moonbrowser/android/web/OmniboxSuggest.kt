package com.moonbrowser.android.web

data class OmniboxHit(
    val kind: String,
    val title: String,
    val url: String,
    val tabId: String? = null,
    val score: Int = 0
)

object OmniboxSuggest {
    fun score(query: String, title: String?, url: String?): Int {
        val q = query.trim().lowercase()
        if (q.isEmpty()) return 0
        val t = title.orEmpty().lowercase()
        val u = url.orEmpty().lowercase()
        if (t.isEmpty() && u.isEmpty()) return 0
        if (u == q || t == q) return 100
        if (t.startsWith(q) || u.startsWith(q)) return 80
        val host = u.removePrefix("https://").removePrefix("http://")
        if (host.startsWith(q) || host.startsWith("www.$q")) return 75
        if (t.contains(q) || u.contains(q)) return 40
        return 0
    }

    fun rank(
        query: String,
        tabs: List<Triple<String, String, String>>,
        bookmarks: List<Pair<String, String>>,
        history: List<Pair<String, String>>,
        includeHistory: Boolean = true,
        limit: Int = 6
    ): List<OmniboxHit> {
        val q = query.trim()
        if (q.isEmpty()) return emptyList()
        val seen = HashSet<String>()
        val hits = ArrayList<OmniboxHit>()
        fun push(kind: String, title: String, url: String, tabId: String?, bonus: Int) {
            val s = score(q, title, url)
            if (s == 0) return
            val key = url.lowercase()
            if (key.isEmpty() || !seen.add(key)) return
            hits.add(OmniboxHit(kind, title.ifBlank { url }, url, tabId, s + bonus))
        }
        for ((id, title, url) in tabs) {
            if (url == "moon://newtab") continue
            push("tab", title, url, id, 12)
        }
        for ((title, url) in bookmarks) push("bookmark", title, url, null, 6)
        if (includeHistory) {
            for ((title, url) in history) push("history", title, url, null, 0)
        }
        return hits.sortedWith(compareByDescending<OmniboxHit> { it.score }.thenBy { it.title }).take(limit)
    }
}

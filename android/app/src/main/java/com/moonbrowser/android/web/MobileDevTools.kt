package com.moonbrowser.android.web

import com.google.gson.JsonParser
import java.util.concurrent.ConcurrentHashMap

data class ConsoleLogEntry(
    val level: String,
    val message: String,
    val sourceId: String = "",
    val lineNumber: Int = 0,
    val timestampMs: Long = System.currentTimeMillis()
)

data class NetworkLogEntry(
    val url: String,
    val method: String = "GET",
    val isMainFrame: Boolean = false,
    val timestampMs: Long = System.currentTimeMillis()
)

data class DevToolsPageInfo(
    val url: String = "",
    val title: String = "",
    val readyState: String = "",
    val charset: String = "",
    val viewport: String = "",
    val scriptCount: Int = 0,
    val linkCount: Int = 0,
    val localStorage: List<Pair<String, String>> = emptyList()
)

/**
 * Lightweight opt-in mobile DevTools collector.
 * Stores capped in-memory console & network logs per tab ONLY when mobileDevToolsEnabled is true.
 */
class MobileDevToolsStore {
    private val consoleByTab = ConcurrentHashMap<String, ArrayDeque<ConsoleLogEntry>>()
    private val networkByTab = ConcurrentHashMap<String, ArrayDeque<NetworkLogEntry>>()

    fun recordConsole(tabId: String, entry: ConsoleLogEntry) {
        val q = consoleByTab.computeIfAbsent(tabId) { ArrayDeque(MAX_ENTRIES) }
        synchronized(q) {
            if (q.size >= MAX_ENTRIES) q.removeFirst()
            q.addLast(entry)
        }
    }

    fun recordNetwork(tabId: String, entry: NetworkLogEntry) {
        val q = networkByTab.computeIfAbsent(tabId) { ArrayDeque(MAX_ENTRIES) }
        synchronized(q) {
            if (q.size >= MAX_ENTRIES) q.removeFirst()
            q.addLast(entry)
        }
    }

    fun consoleLogs(tabId: String): List<ConsoleLogEntry> {
        val q = consoleByTab[tabId] ?: return emptyList()
        return synchronized(q) { q.toList().asReversed() }
    }

    fun networkLogs(tabId: String): List<NetworkLogEntry> {
        val q = networkByTab[tabId] ?: return emptyList()
        return synchronized(q) { q.toList().asReversed() }
    }

    fun clearTab(tabId: String) {
        consoleByTab.remove(tabId)
        networkByTab.remove(tabId)
    }

    fun clearAll() {
        consoleByTab.clear()
        networkByTab.clear()
    }

    companion object {
        const val MAX_ENTRIES = 150

        const val COLLECT_PAGE_INFO_JS = """
(function(){
  try {
    var ls = [];
    try {
      for (var i = 0; i < Math.min(localStorage.length, 60); i++) {
        var k = localStorage.key(i);
        if (k != null) ls.push([k, String(localStorage.getItem(k) || '').slice(0, 300)]);
      }
    } catch(e) {}
    return JSON.stringify({
      url: location.href || '',
      title: document.title || '',
      readyState: document.readyState || '',
      charset: document.characterSet || '',
      viewport: window.innerWidth + 'x' + window.innerHeight + ' @' + (window.devicePixelRatio || 1) + 'x',
      scriptCount: document.scripts ? document.scripts.length : 0,
      linkCount: document.links ? document.links.length : 0,
      localStorage: ls
    });
  } catch(e) {
    return '{}';
  }
})();
"""

        const val CLEAR_LOCAL_STORAGE_JS = "(function(){try{localStorage.clear();return 'ok';}catch(e){return 'err';}})();"

        fun parsePageInfo(rawEvalResult: String?): DevToolsPageInfo {
            if (rawEvalResult.isNullOrBlank() || rawEvalResult == "null") return DevToolsPageInfo()
            return try {
                val outer = JsonParser.parseString(rawEvalResult)
                val jsonText = if (outer.isJsonPrimitive && outer.asJsonPrimitive.isString) outer.asString else rawEvalResult
                val obj = JsonParser.parseString(jsonText).asJsonObject
                val storage = ArrayList<Pair<String, String>>()
                val arr = obj.getAsJsonArray("localStorage")
                if (arr != null) {
                    for (el in arr) {
                        if (!el.isJsonArray) continue
                        val pair = el.asJsonArray
                        if (pair.size() >= 2) {
                            storage.add(pair[0].asString to pair[1].asString)
                        }
                    }
                }
                DevToolsPageInfo(
                    url = obj.get("url")?.takeIf { it.isJsonPrimitive }?.asString.orEmpty(),
                    title = obj.get("title")?.takeIf { it.isJsonPrimitive }?.asString.orEmpty(),
                    readyState = obj.get("readyState")?.takeIf { it.isJsonPrimitive }?.asString.orEmpty(),
                    charset = obj.get("charset")?.takeIf { it.isJsonPrimitive }?.asString.orEmpty(),
                    viewport = obj.get("viewport")?.takeIf { it.isJsonPrimitive }?.asString.orEmpty(),
                    scriptCount = obj.get("scriptCount")?.takeIf { it.isJsonPrimitive }?.asInt ?: 0,
                    linkCount = obj.get("linkCount")?.takeIf { it.isJsonPrimitive }?.asInt ?: 0,
                    localStorage = storage
                )
            } catch (_: Exception) {
                DevToolsPageInfo()
            }
        }
    }
}

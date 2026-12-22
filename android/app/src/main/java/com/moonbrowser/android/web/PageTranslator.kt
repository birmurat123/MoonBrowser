package com.moonbrowser.android.web

import com.google.gson.JsonParser
import okhttp3.FormBody
import okhttp3.OkHttpClient
import okhttp3.Request
import java.util.concurrent.TimeUnit

/**
 * Opt-in one-tap in-place page translation.
 * Text nodes are collected from the live page (skipping script/style/code/pre and editable areas),
 * translated in small batches, and written back in place so the DOM structure is preserved.
 * Originals stay on the page, so a second tap restores it exactly. Nothing runs while OFF.
 */
object PageTranslator {
    const val MAX_NODES = 1500

    /** Refuses online translation on Private / Ghost tabs or non-http(s) URLs. */
    fun canTranslateTab(url: String?, isPrivate: Boolean, isGhost: Boolean): Boolean {
        if (isPrivate || isGhost) return false
        val u = url?.trim().orEmpty()
        return u.startsWith("http://", ignoreCase = true) || u.startsWith("https://", ignoreCase = true)
    }
    const val MAX_CHARS_PER_BATCH = 3500
    private const val SEP = "\n\u2063\u2063\u2063\n"

    /** Returns JSON: {"state":"restored"} or {"state":"collected","texts":[...]} */
    const val COLLECT_OR_RESTORE_JS = """
(function(){
  try {
    var st = window.__moonTranslate;
    if (st && st.done) {
      for (var i = 0; i < st.nodes.length; i++) { try { st.nodes[i].nodeValue = st.orig[i]; } catch(e){} }
      window.__moonTranslate = null;
      return JSON.stringify({state:'restored'});
    }
    var skip = {SCRIPT:1,STYLE:1,NOSCRIPT:1,CODE:1,PRE:1,TEXTAREA:1,KBD:1,SAMP:1,SVG:1,svg:1,CANVAS:1,IFRAME:1,OBJECT:1};
    var nodes = [], texts = [];
    var root = document.body || document.documentElement;
    if (!root) return JSON.stringify({state:'collected',texts:[]});
    var walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode: function(n){
        var v = n.nodeValue;
        if (!v || !/\\S/.test(v) || !/[\\p{L}]/u.test(v)) return NodeFilter.FILTER_REJECT;
        var p = n.parentNode;
        while (p && p.nodeType === 1) {
          if (skip[p.nodeName] || p.isContentEditable) return NodeFilter.FILTER_REJECT;
          if (p.getAttribute && p.getAttribute('translate') === 'no') return NodeFilter.FILTER_REJECT;
          p = p.parentNode;
        }
        return NodeFilter.FILTER_ACCEPT;
      }
    });
    var n;
    while ((n = walker.nextNode()) && nodes.length < 1500) { nodes.push(n); texts.push(n.nodeValue); }
    window.__moonTranslate = {nodes: nodes, orig: texts.slice(), done: false};
    return JSON.stringify({state:'collected',texts:texts});
  } catch (e) { return JSON.stringify({state:'error'}); }
})();
"""

    const val CLEAR_JS = "(function(){ try { window.__moonTranslate = null; } catch(e){} })();"

    /** Writes translated strings back by index. */
    fun buildApplyJs(translated: List<String?>): String {
        val arr = com.google.gson.Gson().toJson(translated)
        return """
(function(list){
  try {
    var st = window.__moonTranslate;
    if (!st) return;
    for (var i = 0; i < list.length && i < st.nodes.length; i++) {
      if (typeof list[i] === 'string' && list[i].length) {
        var o = st.orig[i];
        var lead = (o.match(/^\\s*/) || [''])[0];
        var tail = (o.match(/\\s*${'$'}/) || [''])[0];
        st.nodes[i].nodeValue = lead + list[i].trim() + tail;
      }
    }
    st.done = true;
  } catch(e){}
})($arr);
"""
    }

    sealed class CollectResult {
        object Restored : CollectResult()
        object Error : CollectResult()
        data class Collected(val texts: List<String>) : CollectResult()
    }

    /** Decodes the evaluateJavascript result (a JSON string literal wrapping our JSON). */
    fun parseCollectResult(raw: String?): CollectResult {
        if (raw.isNullOrBlank() || raw == "null") return CollectResult.Error
        return try {
            val outer = JsonParser.parseString(raw)
            val inner = if (outer.isJsonPrimitive) outer.asString else outer.toString()
            val obj = JsonParser.parseString(inner).asJsonObject
            when (obj.get("state")?.asString) {
                "restored" -> CollectResult.Restored
                "collected" -> {
                    val arr = obj.getAsJsonArray("texts")
                    CollectResult.Collected(arr.map { if (it.isJsonPrimitive) it.asString else "" })
                }
                else -> CollectResult.Error
            }
        } catch (_: Throwable) {
            CollectResult.Error
        }
    }

    /** Splits indexes of non-blank texts into batches under the size limit. */
    fun batches(texts: List<String>): List<List<Int>> {
        val out = ArrayList<List<Int>>()
        var cur = ArrayList<Int>()
        var size = 0
        texts.forEachIndexed { i, t ->
            if (t.isBlank()) return@forEachIndexed
            val len = t.length + SEP.length
            if (cur.isNotEmpty() && size + len > MAX_CHARS_PER_BATCH) {
                out.add(cur); cur = ArrayList(); size = 0
            }
            cur.add(i); size += len
        }
        if (cur.isNotEmpty()) out.add(cur)
        return out
    }

    fun joinBatch(texts: List<String>, idx: List<Int>): String =
        idx.joinToString(SEP) { texts[it].replace(Regex("\\s+"), " ").trim() }

    /** Splits a translated batch back; null if the separator count changed (caller falls back). */
    fun splitBatch(translated: String, expected: Int): List<String>? {
        val parts = translated.split(Regex("\\s*\u2063\\s*\u2063\\s*\u2063\\s*"))
        return if (parts.size == expected) parts.map { it.trim() } else null
    }

    /** Extracts translated text from the translate endpoint response. */
    fun parseTranslationResponse(body: String): String? {
        return try {
            val root = JsonParser.parseString(body)
            if (!root.isJsonArray) return null
            val sentences = root.asJsonArray[0]
            if (sentences == null || !sentences.isJsonArray) return null
            val sb = StringBuilder()
            for (s in sentences.asJsonArray) {
                if (s.isJsonArray && s.asJsonArray.size() > 0 && s.asJsonArray[0].isJsonPrimitive) {
                    sb.append(s.asJsonArray[0].asString)
                }
            }
            sb.toString().ifEmpty { null }
        } catch (_: Throwable) {
            null
        }
    }

    private val client: OkHttpClient by lazy {
        OkHttpClient.Builder()
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(20, TimeUnit.SECONDS)
            .build()
    }

    /** Translates one chunk. Returns null on any failure. Blocking: call off the main thread. */
    fun translateChunk(text: String, targetLang: String): String? {
        return try {
            val body = FormBody.Builder().add("q", text).build()
            val url = "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&dt=t&tl=" +
                java.net.URLEncoder.encode(targetLang, "UTF-8")
            val req = Request.Builder().url(url).post(body).header("User-Agent", "Mozilla/5.0").build()
            client.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) return null
                parseTranslationResponse(resp.body?.string() ?: return null)
            }
        } catch (_: Throwable) {
            null
        }
    }

    /**
     * Translates all collected texts. Returns a list aligned with [texts] (null = unchanged),
     * or null if the translation service could not be reached at all.
     */
    fun translateAll(texts: List<String>, targetLang: String): List<String?>? {
        val out = arrayOfNulls<String>(texts.size)
        var anyOk = false
        for (batch in batches(texts)) {
            val joined = joinBatch(texts, batch)
            val translated = translateChunk(joined, targetLang)
            val parts = translated?.let { splitBatch(it, batch.size) }
            if (parts != null) {
                batch.forEachIndexed { k, i -> out[i] = parts[k] }
                anyOk = true
            } else {
                // Separator lost or batch failed: translate each entry on its own.
                for (i in batch) {
                    val single = translateChunk(texts[i].replace(Regex("\\s+"), " ").trim(), targetLang)
                    if (single != null) { out[i] = single.trim(); anyOk = true }
                }
            }
        }
        return if (anyOk || texts.none { it.isNotBlank() }) out.toList() else null
    }
}

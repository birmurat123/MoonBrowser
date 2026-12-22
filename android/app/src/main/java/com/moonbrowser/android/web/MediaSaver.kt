package com.moonbrowser.android.web

import android.app.DownloadManager
import android.content.Context
import android.net.Uri
import android.os.Environment
import android.webkit.CookieManager
import android.webkit.URLUtil
import com.google.gson.JsonParser
import java.net.URI

data class MediaItem(
    val url: String,
    val kind: String, // "image" | "video" | "audio"
    val title: String = ""
)

/**
 * Opt-in cookie-aware media saver.
 * Scans the active page for downloadable http(s) images, videos, and audio on demand,
 * and hands off downloads to Android DownloadManager with the active WebView cookies,
 * User-Agent, and Referer header so login-gated media downloads cleanly.
 */
object MediaSaver {
    const val MAX_ITEMS = 40

    const val COLLECT_MEDIA_JS = """
(function(){
  try {
    var seen = Object.create(null);
    var out = [];
    function add(url, kind, title) {
      if (!url || out.length >= 40) return;
      try { url = new URL(url, document.baseURI).href; } catch(e) { return; }
      if (!/^https?:\/\//i.test(url)) return;
      if (seen[url]) return;
      seen[url] = 1;
      out.push({url: url, kind: kind, title: (title || '').trim().slice(0, 120)});
    }
    document.querySelectorAll('video').forEach(function(v){
      add(v.currentSrc || v.src, 'video', v.getAttribute('title') || v.getAttribute('aria-label') || '');
      v.querySelectorAll('source').forEach(function(s){ add(s.src, 'video', v.getAttribute('title') || ''); });
    });
    document.querySelectorAll('audio').forEach(function(a){
      add(a.currentSrc || a.src, 'audio', a.getAttribute('title') || a.getAttribute('aria-label') || '');
      a.querySelectorAll('source').forEach(function(s){ add(s.src, 'audio', a.getAttribute('title') || ''); });
    });
    document.querySelectorAll('img').forEach(function(im){
      var w = im.naturalWidth || im.width || 0;
      var h = im.naturalHeight || im.height || 0;
      if (w >= 64 && h >= 64) {
        add(im.currentSrc || im.src, 'image', im.alt || im.title || '');
      }
    });
    return JSON.stringify(out);
  } catch(e) {
    return '[]';
  }
})();
"""

    fun isDownloadableMediaUrl(url: String?): Boolean {
        val trimmed = url?.trim().orEmpty()
        if (trimmed.isEmpty()) return false
        val uri = try { URI(trimmed) } catch (_: Exception) { return false }
        val scheme = uri.scheme?.lowercase() ?: return false
        if (scheme != "http" && scheme != "https") return false
        return !uri.host.isNullOrBlank()
    }

    fun sanitizeKind(kind: String?): String = when (kind?.lowercase()?.trim()) {
        "video" -> "video"
        "audio" -> "audio"
        else -> "image"
    }

    fun buildDownloadHeaders(
        url: String,
        cookieHeader: String?,
        userAgent: String?,
        referer: String?
    ): Map<String, String> {
        if (!isDownloadableMediaUrl(url)) return emptyMap()
        val headers = LinkedHashMap<String, String>()
        val cleanCookie = cookieHeader?.replace("\r", "")?.replace("\n", "")?.trim().orEmpty()
        if (cleanCookie.isNotEmpty()) headers["Cookie"] = cleanCookie
        val cleanUa = userAgent?.replace("\r", "")?.replace("\n", "")?.trim().orEmpty()
        if (cleanUa.isNotEmpty()) headers["User-Agent"] = cleanUa
        val cleanRef = referer?.replace("\r", "")?.replace("\n", "")?.trim().orEmpty()
        if (isDownloadableMediaUrl(cleanRef)) headers["Referer"] = cleanRef
        return headers
    }

    fun parseMediaList(rawEvalResult: String?): List<MediaItem> {
        if (rawEvalResult.isNullOrBlank() || rawEvalResult == "null") return emptyList()
        return try {
            val outer = JsonParser.parseString(rawEvalResult)
            val jsonText = if (outer.isJsonPrimitive && outer.asJsonPrimitive.isString) outer.asString else rawEvalResult
            val arr = JsonParser.parseString(jsonText).asJsonArray
            val seen = HashSet<String>()
            val out = ArrayList<MediaItem>(arr.size().coerceAtMost(MAX_ITEMS))
            for (el in arr) {
                if (out.size >= MAX_ITEMS) break
                if (!el.isJsonObject) continue
                val obj = el.asJsonObject
                val url = obj.get("url")?.takeIf { it.isJsonPrimitive }?.asString?.trim().orEmpty()
                if (!isDownloadableMediaUrl(url) || !seen.add(url)) continue
                val kind = sanitizeKind(obj.get("kind")?.takeIf { it.isJsonPrimitive }?.asString)
                val title = obj.get("title")?.takeIf { it.isJsonPrimitive }?.asString?.trim().orEmpty()
                out.add(MediaItem(url = url, kind = kind, title = title))
            }
            out
        } catch (_: Exception) {
            emptyList()
        }
    }

    fun enqueueDownload(
        context: Context,
        item: MediaItem,
        referer: String?,
        userAgent: String?
    ): Pair<Long, String>? {
        if (!isDownloadableMediaUrl(item.url)) return null
        val dm = context.getSystemService(Context.DOWNLOAD_SERVICE) as? DownloadManager ?: return null
        val cookie = try { CookieManager.getInstance().getCookie(item.url) } catch (_: Exception) { null }
        val headers = buildDownloadHeaders(item.url, cookie, userAgent, referer)
        val mime = when (item.kind) {
            "video" -> "video/*"
            "audio" -> "audio/*"
            else -> "image/*"
        }
        val guessed = URLUtil.guessFileName(item.url, null, mime).ifBlank { "media_${System.currentTimeMillis()}" }
        val req = DownloadManager.Request(Uri.parse(item.url))
            .setTitle(item.title.ifBlank { guessed })
            .setDescription("MoonBrowser")
            .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
            .setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, guessed)
        for ((k, v) in headers) {
            req.addRequestHeader(k, v)
        }
        val id = dm.enqueue(req)
        return id to guessed
    }
}

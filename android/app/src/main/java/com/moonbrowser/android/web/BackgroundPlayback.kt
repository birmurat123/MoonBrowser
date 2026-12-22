package com.moonbrowser.android.web

/**
 * Opt-in background audio / video playback helpers.
 *
 * Nothing here runs unless the user turns "Background playback" on: the page shim is only
 * injected when the setting is enabled, and the foreground service is only started while the
 * app is in the background with the setting enabled.
 */
object BackgroundPlayback {

    /**
     * Makes the page believe it is always visible, so media sites do not auto-pause when the
     * app goes to the background or the screen locks. Idempotent and reversible through
     * [REMOVE_SHIM_JS].
     */
    val VISIBILITY_SHIM_JS = """
        (function(){
          try {
            if (window.__moonBgPlay) { window.__moonBgPlay.on = true; return; }
            var st = { on: true };
            window.__moonBgPlay = st;
            function define(name, value) {
              try {
                var desc = Object.getOwnPropertyDescriptor(document, name) || Object.getOwnPropertyDescriptor(Document.prototype, name);
                Object.defineProperty(document, name, { configurable: true, enumerable: true, get: function(){
                  if (st.on) return value;
                  return desc && desc.get ? desc.get.call(this) : value;
                } });
              } catch (e) {}
            }
            define('hidden', false);
            define('visibilityState', 'visible');
            define('webkitHidden', false);
            define('webkitVisibilityState', 'visible');
            st.block = function(e) {
              if (!st.on) return;
              try { e.stopImmediatePropagation(); } catch (x) {}
            };
            ['visibilitychange', 'webkitvisibilitychange'].forEach(function(t) {
              document.addEventListener(t, st.block, true);
              window.addEventListener(t, st.block, true);
            });
            try {
              var hadFocus = document.hasFocus;
              document.hasFocus = function(){ return st.on ? true : hadFocus.call(document); };
            } catch (e) {}
          } catch (e) {}
        })();
    """.trimIndent()

    /** Restores normal Page Visibility behaviour (used when the user taps Stop or turns the feature off). */
    val REMOVE_SHIM_JS = """
        (function(){
          try {
            var st = window.__moonBgPlay;
            if (!st || !st.on) return;
            st.on = false;
            ['visibilitychange', 'webkitvisibilitychange'].forEach(function(t) {
              try { document.dispatchEvent(new Event(t)); } catch (x) {}
            });
          } catch (e) {}
        })();
    """.trimIndent()

    /** Pauses every playing media element in the page. */
    val PAUSE_MEDIA_JS = """
        (function(){
          try { document.querySelectorAll('video, audio').forEach(function(m){ try { if (!m.paused) m.pause(); } catch (e) {} }); } catch (e) {}
        })();
    """.trimIndent()

    /** A tab qualifies for background playback only if it shows a real web page. */
    fun isPlayableTabUrl(url: String?): Boolean {
        if (url.isNullOrBlank()) return false
        val u = url.trim().lowercase()
        if (u == "moon://newtab" || u == "about:blank") return false
        return u.startsWith("http://") || u.startsWith("https://")
    }

    /** Service runs only when opted in, the app is in the background, and the active tab is a web page. */
    fun shouldRunService(enabled: Boolean, appInBackground: Boolean, activeTabUrl: String?): Boolean =
        enabled && appInBackground && isPlayableTabUrl(activeTabUrl)
}

/** Small bridge so the notification's Stop action can reach the live screen without binding. */
object BackgroundPlaybackController {
    @Volatile
    var onStopRequested: (() -> Unit)? = null
}

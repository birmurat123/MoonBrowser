package com.moonbrowser.android.web

/**
 * Smarter Force Dark injection (Force Dark itself stays a per-site, opt-in toggle).
 *
 * - Skips pages that already render in a native dark theme (declared "color-scheme: dark"
 *   or a dark computed html/body background), so they are not inverted twice.
 * - Re-inverts images, video, pictures, svg, canvas, iframes, embeds and CSS background
 *   images (including lazily added ones) so media keeps its real colours.
 */
object SmartForceDark {

    fun buildJs(enable: Boolean): String {
        if (!enable) {
            return """
                (function(){
                  var s = document.getElementById('moon-force-dark-css'); if (s) s.remove();
                  var m = window.__moonForceDarkMo; if (m) { m.disconnect(); window.__moonForceDarkMo = null; }
                  try { document.querySelectorAll('[data-moon-bgimg]').forEach(function(e){ e.removeAttribute('data-moon-bgimg'); }); } catch (e) {}
                })();
            """.trimIndent()
        }
        return """
            (function(){
              if (document.getElementById('moon-force-dark-css')) return;
              function parse(c) {
                if (!c) return null;
                var m = c.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,\s\/]+([\d.]+%?))?\s*\)/);
                if (!m) return null;
                var a = m[4] === undefined ? 1 : (m[4].indexOf('%') > 0 ? parseFloat(m[4]) / 100 : parseFloat(m[4]));
                if (a < 0.5) return null;
                return (0.2126 * +m[1] + 0.7152 * +m[2] + 0.0722 * +m[3]) / 255;
              }
              function declaredDark() {
                try {
                  var metas = document.querySelectorAll('meta[name="color-scheme" i], meta[name="supported-color-schemes" i]');
                  for (var i = 0; i < metas.length; i++) {
                    var v = (metas[i].getAttribute('content') || '').toLowerCase().trim();
                    if (v === 'dark' || v === 'only dark') return true;
                  }
                  var els = [document.documentElement, document.body];
                  for (var j = 0; j < els.length; j++) {
                    if (!els[j]) continue;
                    var cs = (getComputedStyle(els[j]).colorScheme || '').toLowerCase().trim();
                    if (cs === 'dark' || cs === 'only dark') return true;
                  }
                } catch (e) {}
                return false;
              }
              function darkBackground() {
                try {
                  var bl = document.body ? parse(getComputedStyle(document.body).backgroundColor) : null;
                  var hl = parse(getComputedStyle(document.documentElement).backgroundColor);
                  var l = bl !== null ? bl : hl;
                  return l !== null && l < 0.4;
                } catch (e) { return false; }
              }
              function apply() {
                if (document.getElementById('moon-force-dark-css')) return;
                if (declaredDark() || darkBackground()) return;
                var s = document.createElement('style');
                s.id = 'moon-force-dark-css';
                s.textContent = [
                  'html { filter: invert(0.92) hue-rotate(180deg) !important; background: #11131a !important; color-scheme: dark !important; }',
                  'img, video, picture, canvas, svg, iframe, embed, object, [style*="background-image"], [data-moon-bgimg] { filter: invert(1) hue-rotate(180deg) !important; }',
                  '[data-moon-bgimg] img, [data-moon-bgimg] video, [data-moon-bgimg] svg, [data-moon-bgimg] canvas, picture img, svg image { filter: none !important; }'
                ].join('\n');
                (document.head || document.documentElement).appendChild(s);
                function markBg(el) {
                  try {
                    if (!el || el.nodeType !== 1 || el.hasAttribute('data-moon-bgimg')) return;
                    var bi = getComputedStyle(el).backgroundImage;
                    if (bi && bi !== 'none' && bi.indexOf('url(') >= 0) el.setAttribute('data-moon-bgimg', '');
                  } catch (e) {}
                }
                function scan(root) {
                  if (!root || root.nodeType !== 1) return;
                  markBg(root);
                  var list = root.querySelectorAll('*');
                  var max = Math.min(list.length, 4000);
                  for (var i = 0; i < max; i++) markBg(list[i]);
                }
                scan(document.documentElement);
                try {
                  if (window.__moonForceDarkMo) window.__moonForceDarkMo.disconnect();
                  var pending = false;
                  var queue = [];
                  var mo = new MutationObserver(function(muts){
                    muts.forEach(function(mu){
                      if (mu.type === 'attributes') queue.push(mu.target);
                      if (mu.addedNodes) mu.addedNodes.forEach(function(n){ queue.push(n); });
                    });
                    if (pending) return;
                    pending = true;
                    setTimeout(function(){
                      pending = false;
                      var q = queue; queue = [];
                      q.forEach(function(n){ if (n.nodeType === 1) { if (n.hasAttribute && n.getAttribute('style') !== null) markBg(n); scan(n); } });
                    }, 250);
                  });
                  mo.observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['style', 'class'] });
                  window.__moonForceDarkMo = mo;
                } catch (e) {}
              }
              if (document.readyState === 'loading' && !document.body) {
                document.addEventListener('DOMContentLoaded', apply, { once: true });
              } else {
                apply();
              }
            })();
        """.trimIndent()
    }
}

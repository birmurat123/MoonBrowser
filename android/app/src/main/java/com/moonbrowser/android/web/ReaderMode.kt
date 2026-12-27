package com.moonbrowser.android.web

/**
 * Polished Reader Mode overlay with configurable theme (dark | sepia | light)
 * and font size (14..26 sp), plus an inline typography toolbar inside the overlay.
 */
object ReaderMode {
    const val THEME_DARK = "dark"
    const val THEME_SEPIA = "sepia"
    const val THEME_LIGHT = "light"
    const val DEFAULT_FONT_SP = 18
    const val MIN_FONT_SP = 14
    const val MAX_FONT_SP = 26

    fun sanitizeTheme(theme: String?): String = when (theme?.lowercase()?.trim()) {
        THEME_SEPIA -> THEME_SEPIA
        THEME_LIGHT -> THEME_LIGHT
        else -> THEME_DARK
    }

    fun sanitizeFontSize(sizeSp: Int): Int = sizeSp.coerceIn(MIN_FONT_SP, MAX_FONT_SP)

    fun buildToggleJs(theme: String?, fontSizeSp: Int): String {
        val safeTheme = sanitizeTheme(theme)
        val safeSize = sanitizeFontSize(fontSizeSp)
        return """
(function(){
  var ex = document.getElementById('moon-reader-overlay');
  if (ex) { ex.remove(); document.documentElement.style.overflow = ''; return; }
  var THEMES = {
    dark:  { bg: '#111420', fg: '#E6EBFF', muted: '#9BA5C9', bar: '#1B2034', border: '#2D3554' },
    sepia: { bg: '#F4ECD8', fg: '#3B2F22', muted: '#6E5A44', bar: '#E8DEC6', border: '#D3C3A3' },
    light: { bg: '#FAFAFA', fg: '#1C1E26', muted: '#5A6070', bar: '#ECEEF3', border: '#D5D9E2' }
  };
  var state = { theme: '$safeTheme', size: $safeSize, font: 'serif', space: 'normal' };
  var FONTS = { serif: 'Georgia, ui-serif, serif', sans: 'system-ui, sans-serif', mono: 'ui-monospace, monospace' };
  var SPACES = { compact: '1.45', normal: '1.75', relaxed: '2.05' };
  var root = document.querySelector('article') || document.querySelector('main') || document.querySelector('[role="main"]') || document.body;
  if (root && root !== document.body && ((root.innerText || '').trim().length < 180)) root = document.body;
  var ov = document.createElement('div');
  ov.id = 'moon-reader-overlay';
  ov.style.cssText = 'position:fixed;inset:0;z-index:2147483647;overflow-y:auto;padding:16px 20px 64px;font-family:Georgia,ui-serif,serif;-webkit-font-smoothing:antialiased;';
  var bar = document.createElement('div');
  bar.style.cssText = 'position:sticky;top:0;display:flex;align-items:center;justify-content:space-between;gap:8px;padding:8px 12px;border-radius:12px;margin:0 auto 20px;max-width:680px;font-family:system-ui,-apple-system,sans-serif;font-size:13px;';
  var left = document.createElement('div');
  left.style.cssText = 'display:flex;gap:6px;align-items:center;flex-wrap:wrap;';
  function mkBtn(lbl, fn) {
    var b = document.createElement('button');
    b.textContent = lbl;
    b.style.cssText = 'border:1px solid transparent;border-radius:8px;padding:5px 10px;font-weight:600;font-size:12px;cursor:pointer;';
    b.onclick = fn;
    return b;
  }
  var wrap = document.createElement('div');
  wrap.style.cssText = 'max-width:680px;margin:0 auto;line-height:1.75;letter-spacing:0.01em;';
  function applyStyle() {
    var t = THEMES[state.theme] || THEMES.dark;
    ov.style.background = t.bg;
    ov.style.color = t.fg;
    bar.style.background = t.bar;
    bar.style.border = '1px solid ' + t.border;
    wrap.style.fontSize = state.size + 'px';
    wrap.style.fontFamily = FONTS[state.font] || FONTS.serif;
    wrap.style.lineHeight = SPACES[state.space] || SPACES.normal;
    ov.style.fontFamily = FONTS[state.font] || FONTS.serif;
    bar.querySelectorAll('button').forEach(function(b){
      b.style.background = t.bg;
      b.style.color = t.fg;
      b.style.borderColor = t.border;
    });
  }
  left.appendChild(mkBtn('A-', function(){ state.size = Math.max($MIN_FONT_SP, state.size - 2); applyStyle(); }));
  left.appendChild(mkBtn('A+', function(){ state.size = Math.min($MAX_FONT_SP, state.size + 2); applyStyle(); }));
  left.appendChild(mkBtn('Dark', function(){ state.theme = 'dark'; applyStyle(); }));
  left.appendChild(mkBtn('Sepia', function(){ state.theme = 'sepia'; applyStyle(); }));
  left.appendChild(mkBtn('Light', function(){ state.theme = 'light'; applyStyle(); }));
  left.appendChild(mkBtn('Serif', function(){ state.font = 'serif'; applyStyle(); }));
  left.appendChild(mkBtn('Sans', function(){ state.font = 'sans'; applyStyle(); }));
  left.appendChild(mkBtn('Loose', function(){ state.space = state.space === 'relaxed' ? 'normal' : 'relaxed'; applyStyle(); }));
  var close = mkBtn('✕', function(){ ov.remove(); document.documentElement.style.overflow = ''; });
  document.addEventListener('keydown', function(e){
    if (!document.getElementById('moon-reader-overlay')) return;
    if (e.key === 'Escape') { e.preventDefault(); ov.remove(); document.documentElement.style.overflow = ''; }
  }, true);
  bar.appendChild(left);
  bar.appendChild(close);
  var h = document.createElement('h1');
  h.textContent = document.title || location.hostname;
  h.style.cssText = 'font-size:1.5em;line-height:1.3;margin:0 0 18px;font-weight:700;';
  wrap.appendChild(h);
  var paras = root ? root.querySelectorAll('p,h1,h2,h3,blockquote,li') : [];
  var added = 0;
  paras.forEach(function(el){
    if (el.closest('nav, header, footer, aside, form, [role="navigation"], [aria-hidden="true"]')) return;
    var txt = (el.innerText || '').trim();
    if (txt.length < 2) return;
    var tag = el.tagName;
    var c = document.createElement(tag === 'LI' ? 'p' : tag);
    c.textContent = tag === 'LI' ? '• ' + txt : txt;
    c.style.marginBottom = '15px';
    if (tag === 'BLOCKQUOTE') c.style.cssText = 'margin:14px 0;padding:8px 14px;border-left:3px solid currentColor;opacity:0.85;font-style:italic;';
    wrap.appendChild(c);
    added++;
  });
  if (added === 0 && root) {
    var p = document.createElement('p');
    p.textContent = (root.innerText || '').slice(0, 60000);
    wrap.appendChild(p);
  }
  ov.appendChild(bar);
  ov.appendChild(wrap);
  applyStyle();
  document.documentElement.style.overflow = 'hidden';
  document.body.appendChild(ov);
})();
        """.trimIndent()
    }
}
